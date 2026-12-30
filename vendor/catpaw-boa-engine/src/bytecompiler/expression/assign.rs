use crate::{
    bytecompiler::{Access, BindingAccessOpcode, ByteCompiler, Label, Register, ToJsString},
    vm::opcode::BindingOpcode,
};
use boa_ast::{
    Expression,
    expression::{
        access::{PropertyAccess, PropertyAccessField},
        operator::{Assign, assign::AssignOp},
    },
    scope::BindingLocatorError,
};

impl ByteCompiler<'_> {
    /// A mutable local can be the destination of an expression that
    /// commits its result in one final operation. In particular, a getter
    /// may read the old binding, throw, or change it before the write.
    /// Expressions that use dst as scratch (arrays, short circuits, etc.)
    /// must keep the temporary until evaluation succeeds.
    pub(crate) fn direct_local_value(&mut self, index: u32, expr: &Expression) -> bool {
        use boa_ast::expression::operator::binary::BinaryOp;
        let value = expr.flatten();
        let direct = match value {
            Expression::Literal(_)
            | Expression::Identifier(_)
            | Expression::Call(_)
            | Expression::New(_)
            | Expression::This(_)
            | Expression::PropertyAccess(PropertyAccess::Simple(_)) => true,
            Expression::Binary(binary) => {
                matches!(binary.op(), BinaryOp::Arithmetic(_) | BinaryOp::Bitwise(_))
            }
            _ => false,
        };
        if !direct || self.in_with {
            return false;
        }
        if !self
            .local_operand(value)
            .is_some_and(|v| u32::from(v) == index)
        {
            self.compile_expr(value, &Register::persistent(index));
        }
        true
    }

    /// Register-only operands cannot assign a different value to a local
    /// while evaluating the RHS. Keep conversion inside the original
    /// arithmetic operation so BigInt, throwing objects and NaN are handled
    /// exactly as in a store through a temporary.
    fn register_expression(&self, expr: &Expression) -> bool {
        use boa_ast::expression::operator::binary::BinaryOp;
        let simple = |e: &Expression| {
            matches!(e.flatten(), Expression::Literal(_)) || self.local_operand(e).is_some()
        };
        simple(expr)
            || matches!(expr.flatten(),Expression::Binary(op)
            if matches!(op.op(),BinaryOp::Arithmetic(_)|BinaryOp::Bitwise(_))
            && simple(op.lhs()) && simple(op.rhs()))
    }

    fn local_update(&mut self, index: u32, assign: &Assign) -> bool {
        use crate::vm::opcode::{BytecodeEmitter, RegisterOperand};
        if !self.register_expression(assign.rhs()) {
            return false;
        }
        let emit: fn(&mut BytecodeEmitter, RegisterOperand, RegisterOperand, RegisterOperand) =
            match assign.op() {
                AssignOp::Add => BytecodeEmitter::emit_add,
                AssignOp::Sub => BytecodeEmitter::emit_sub,
                AssignOp::Mul => BytecodeEmitter::emit_mul,
                AssignOp::Div => BytecodeEmitter::emit_div,
                AssignOp::Mod => BytecodeEmitter::emit_mod,
                AssignOp::Exp => BytecodeEmitter::emit_pow,
                AssignOp::And => BytecodeEmitter::emit_bit_and,
                AssignOp::Or => BytecodeEmitter::emit_bit_or,
                AssignOp::Xor => BytecodeEmitter::emit_bit_xor,
                AssignOp::Shl => BytecodeEmitter::emit_shift_left,
                AssignOp::Shr => BytecodeEmitter::emit_shift_right,
                AssignOp::Ushr => BytecodeEmitter::emit_unsigned_shift_right,
                _ => return false,
            };
        let mut compiler = self.position_guard(assign);
        compiler.compile_expr_operand(assign.rhs(), |compiler, right| {
            emit(&mut compiler.bytecode, index.into(), index.into(), right)
        });
        true
    }

    /// In a discarded simple store neither the result nor the base needs
    /// a copy when the RHS only reads non-escaping locals or literals.
    /// Arbitrary expressions must preserve the base before they
    /// run, including assignments, computed keys and calls into JS.
    pub(crate) fn try_discarded_store(&mut self, assign: &Assign) -> bool {
        if self.in_with {
            return false;
        }
        if let Ok(Access::Variable { name }) = Access::from_assign_target(assign.lhs()) {
            let name = self.resolve_identifier_expect(name);
            let binding = self.lexical_scope.get_identifier_reference(name.clone());
            if binding.local()
                && let Some(&index) = self.local_binding_registers.get(&binding)
                && self.lexical_scope.set_mutable_binding(name).is_ok()
            {
                if assign.op() != AssignOp::Assign {
                    return self.local_update(index, assign);
                }
                return self.direct_local_value(index, assign.rhs());
            }
            return false;
        }
        if assign.op() != AssignOp::Assign {
            return false;
        }
        let Ok(Access::Property {
            access: PropertyAccess::Simple(access),
        }) = Access::from_assign_target(assign.lhs())
        else {
            return false;
        };
        let PropertyAccessField::Const(name) = access.field() else {
            if let PropertyAccessField::Expr(expr) = access.field()
                && let Some(key) = self.local_operand(expr)
                && let Some(base) = self.local_operand(access.target())
                && self.register_expression(assign.rhs())
            {
                let mut compiler = self.position_guard(assign);
                compiler.compile_expr_operand(assign.rhs(), |compiler, value| {
                    compiler
                        .bytecode
                        .emit_set_property_by_value(value, key, base, base);
                });
                return true;
            }
            return false;
        };
        let rhs = assign.rhs().flatten();
        // Both bases are initialized, non-escaping locals. An accessor
        // can still change arbitrary object properties, so perform the
        // original read before consulting the current write-side cache.
        if let Expression::PropertyAccess(PropertyAccess::Simple(read)) = rhs
            && let PropertyAccessField::Const(property) = read.field()
            && let Some(source) = self.local_operand(read.target())
            && let Some(target) = self.local_operand(access.target())
        {
            let mut compiler = self.position_guard(assign);
            let read_site = compiler.field_site(property.sym());
            let write_site = compiler.field_site(name.sym());
            let scratch = compiler.register_allocator.alloc();
            compiler.bytecode.emit_copy_named_field(
                source,
                target,
                scratch.variable(),
                read_site,
                write_site,
            );
            compiler.register_allocator.dealloc(scratch);
            return true;
        }
        let plain = matches!(rhs, Expression::Literal(_)) || self.local_operand(rhs).is_some();
        if !plain
            && !(self.local_operand(access.target()).is_some() && self.register_expression(rhs))
        {
            return false;
        }
        let mut compiler = self.position_guard(assign);
        compiler.compile_expr_operand(access.target().flatten(), |compiler, object| {
            compiler.compile_expr_operand(rhs, |compiler, value| {
                compiler.emit_set_named_operand(value, None, object, name.sym());
            });
        });
        true
    }

    pub(crate) fn compile_assign(&mut self, assign: &Assign, dst: &Register) {
        let mut compiler = self.position_guard(assign);

        if assign.op() == AssignOp::Assign {
            match Access::from_assign_target(assign.lhs()) {
                Ok(access) => {
                    compiler.access_set(access, |compiler| {
                        compiler.compile_expr(assign.rhs(), dst);
                        dst
                    });
                }
                Err(pattern) => {
                    compiler.compile_expr(assign.rhs(), dst);
                    compiler.compile_declaration_pattern(pattern, BindingOpcode::SetName, dst);
                }
            }
        } else {
            let access = Access::from_assign_target(assign.lhs())
                .expect("patterns should throw early errors on complex assignment operators");

            let short_circuit = matches!(
                assign.op(),
                AssignOp::BoolAnd | AssignOp::BoolOr | AssignOp::Coalesce
            );

            let emit = |compiler: &mut Self,
                        dst: &Register,
                        expr: &Expression,
                        op: AssignOp|
             -> Option<Label> {
                if short_circuit {
                    let next = compiler.next_opcode_location();
                    match op {
                        AssignOp::BoolAnd => compiler
                            .bytecode
                            .emit_logical_and(Self::DUMMY_ADDRESS, dst.variable()),
                        AssignOp::BoolOr => compiler
                            .bytecode
                            .emit_logical_or(Self::DUMMY_ADDRESS, dst.variable()),
                        AssignOp::Coalesce => compiler
                            .bytecode
                            .emit_coalesce(Self::DUMMY_ADDRESS, dst.variable()),
                        _ => unreachable!(),
                    }
                    compiler.compile_expr(expr, dst);
                    Some(Label { index: next })
                } else {
                    let rhs = compiler.register_allocator.alloc();
                    compiler.compile_expr(expr, &rhs);
                    match op {
                        AssignOp::Add => compiler.bytecode.emit_add(
                            dst.variable(),
                            dst.variable(),
                            rhs.variable(),
                        ),
                        AssignOp::Sub => compiler.bytecode.emit_sub(
                            dst.variable(),
                            dst.variable(),
                            rhs.variable(),
                        ),
                        AssignOp::Mul => compiler.bytecode.emit_mul(
                            dst.variable(),
                            dst.variable(),
                            rhs.variable(),
                        ),
                        AssignOp::Div => compiler.bytecode.emit_div(
                            dst.variable(),
                            dst.variable(),
                            rhs.variable(),
                        ),
                        AssignOp::Mod => compiler.bytecode.emit_mod(
                            dst.variable(),
                            dst.variable(),
                            rhs.variable(),
                        ),
                        AssignOp::Exp => compiler.bytecode.emit_pow(
                            dst.variable(),
                            dst.variable(),
                            rhs.variable(),
                        ),
                        AssignOp::And => compiler.bytecode.emit_bit_and(
                            dst.variable(),
                            dst.variable(),
                            rhs.variable(),
                        ),
                        AssignOp::Or => compiler.bytecode.emit_bit_or(
                            dst.variable(),
                            dst.variable(),
                            rhs.variable(),
                        ),
                        AssignOp::Xor => compiler.bytecode.emit_bit_xor(
                            dst.variable(),
                            dst.variable(),
                            rhs.variable(),
                        ),
                        AssignOp::Shl => compiler.bytecode.emit_shift_left(
                            dst.variable(),
                            dst.variable(),
                            rhs.variable(),
                        ),
                        AssignOp::Shr => compiler.bytecode.emit_shift_right(
                            dst.variable(),
                            dst.variable(),
                            rhs.variable(),
                        ),
                        AssignOp::Ushr => compiler.bytecode.emit_unsigned_shift_right(
                            dst.variable(),
                            dst.variable(),
                            rhs.variable(),
                        ),
                        _ => unreachable!(),
                    }
                    compiler.register_allocator.dealloc(rhs);
                    None
                }
            };

            let early_exit;

            match access {
                Access::Variable { name } => {
                    let name = name.to_js_string(compiler.interner());

                    let binding = compiler
                        .lexical_scope
                        .get_identifier_reference(name.clone());
                    let is_lexical = binding.is_lexical();
                    let index = compiler.get_binding(&binding);

                    if is_lexical {
                        compiler.emit_binding_access(BindingAccessOpcode::GetName, &index, dst);
                    } else {
                        compiler.emit_binding_access(
                            BindingAccessOpcode::GetNameAndLocator,
                            &index,
                            dst,
                        );
                    }

                    early_exit = emit(&mut compiler, dst, assign.rhs(), assign.op());

                    if is_lexical {
                        match compiler.lexical_scope.set_mutable_binding(name.clone()) {
                            Ok(binding) => {
                                let index = compiler.insert_binding(binding);
                                compiler.emit_binding_access(
                                    BindingAccessOpcode::SetName,
                                    &index,
                                    dst,
                                );
                            }
                            Err(BindingLocatorError::MutateImmutable) => {
                                let index = compiler.get_or_insert_string(name);
                                compiler.bytecode.emit_throw_mutate_immutable(index.into());
                            }
                            Err(BindingLocatorError::Silent) => {}
                        }
                    } else {
                        compiler.emit_binding_access(
                            BindingAccessOpcode::SetNameByLocator,
                            &index,
                            dst,
                        );
                    }
                }
                Access::Property { access } => match access {
                    PropertyAccess::Simple(access) => match access.field() {
                        PropertyAccessField::Const(name) => {
                            let object = compiler.register_allocator.alloc();
                            compiler.compile_expr(access.target(), &object);

                            compiler.emit_get_property_by_name(dst, None, &object, name.sym());

                            early_exit = emit(&mut compiler, dst, assign.rhs(), assign.op());

                            compiler.emit_set_property_by_name(dst, None, &object, name.sym());

                            compiler.register_allocator.dealloc(object);
                        }
                        PropertyAccessField::Expr(expr) => {
                            let object = compiler.register_allocator.alloc();
                            compiler.compile_expr(access.target(), &object);

                            let key = compiler.register_allocator.alloc();
                            compiler.compile_expr(expr, &key);

                            compiler.bytecode.emit_get_property_by_value_push(
                                dst.variable(),
                                key.variable(),
                                object.variable(),
                                object.variable(),
                            );

                            early_exit = emit(&mut compiler, dst, assign.rhs(), assign.op());

                            compiler.bytecode.emit_set_property_by_value(
                                dst.variable(),
                                key.variable(),
                                object.variable(),
                                object.variable(),
                            );

                            compiler.register_allocator.dealloc(key);
                            compiler.register_allocator.dealloc(object);
                        }
                    },
                    PropertyAccess::Private(access) => {
                        let index = compiler.get_or_insert_private_name(access.field());

                        let object = compiler.register_allocator.alloc();
                        compiler.compile_expr(access.target(), &object);

                        compiler.bytecode.emit_get_private_field(
                            dst.variable(),
                            object.variable(),
                            index.into(),
                        );

                        early_exit = emit(&mut compiler, dst, assign.rhs(), assign.op());

                        compiler.bytecode.emit_set_private_field(
                            dst.variable(),
                            object.variable(),
                            index.into(),
                        );

                        compiler.register_allocator.dealloc(object);
                    }
                    PropertyAccess::Super(access) => match access.field() {
                        PropertyAccessField::Const(name) => {
                            let object = compiler.register_allocator.alloc();
                            let receiver = compiler.register_allocator.alloc();
                            compiler.super_(&receiver, &object);

                            compiler.emit_get_property_by_name(
                                dst,
                                Some(&receiver),
                                &object,
                                name.sym(),
                            );

                            early_exit = emit(&mut compiler, dst, assign.rhs(), assign.op());

                            compiler.emit_set_property_by_name(
                                dst,
                                Some(&receiver),
                                &object,
                                name.sym(),
                            );

                            compiler.register_allocator.dealloc(receiver);
                            compiler.register_allocator.dealloc(object);
                        }
                        PropertyAccessField::Expr(expr) => {
                            let object = compiler.register_allocator.alloc();
                            let receiver = compiler.register_allocator.alloc();
                            compiler.super_(&receiver, &object);

                            let key = compiler.register_allocator.alloc();
                            compiler.compile_expr(expr, &key);

                            compiler.bytecode.emit_get_property_by_value_push(
                                dst.variable(),
                                key.variable(),
                                receiver.variable(),
                                object.variable(),
                            );

                            early_exit = emit(&mut compiler, dst, assign.rhs(), assign.op());

                            compiler.bytecode.emit_set_property_by_value(
                                dst.variable(),
                                key.variable(),
                                receiver.variable(),
                                object.variable(),
                            );

                            compiler.register_allocator.dealloc(key);
                            compiler.register_allocator.dealloc(receiver);
                            compiler.register_allocator.dealloc(object);
                        }
                    },
                },
                Access::This => unreachable!(),
            }

            if let Some(early_exit) = early_exit {
                let skip = compiler.jump();
                compiler.patch_jump(early_exit);
                compiler.patch_jump(skip);
            }
        }
    }
}
