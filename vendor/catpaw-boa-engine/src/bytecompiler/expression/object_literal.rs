use crate::{
    bytecompiler::{Access, ByteCompiler, FunctionSpec, MethodKind, Register, ToJsString},
    property::PropertyKey,
    vm::{
        Constant,
        opcode::{RecordLayout, RecordValue},
    },
};
use boa_ast::{
    Expression,
    expression::literal::{ObjectLiteral, PropertyDefinition},
    property::{MethodDefinitionKind, PropertyName},
};
use boa_interner::Sym;
use thin_vec::ThinVec;

impl ByteCompiler<'_> {
    /// For a list of immutable property names with ordinary data values,
    /// the partial object cannot be observed. Preserve the evaluation order
    /// across calls, writes, throws and suspensions. Only constants and the
    /// final series of plain local reads may wait until object creation.
    fn compile_record(&mut self, literal: &ObjectLiteral, dst: &Register) -> bool {
        let props = literal.properties();
        use boa_ast::expression::literal::LiteralKind;
        if !(2..=48).contains(&props.len()) {
            return false;
        }
        let mut fields = Vec::with_capacity(props.len());
        // Validate the entire literal before emitting any instructions.
        for prop in props {
            let name = match prop {
                PropertyDefinition::IdentifierReference(ident) => ident.sym(),
                PropertyDefinition::Property(PropertyName::Literal(ident), _) => ident.sym(),
                _ => return false,
            };
            if name == Sym::__PROTO__ {
                return false;
            }
            let PropertyKey::String(key) = PropertyKey::from(name.to_js_string(self.interner()))
            else {
                return false;
            };
            if fields.iter().any(|(old, _)| old == &key) {
                return false;
            }
            fields.push((key, RecordValue::Temporary(0)));
        }
        let mut tail = !self.in_with;
        let mut needed = 0;
        for (prop, (_, source)) in props.iter().zip(&mut fields).rev() {
            if let PropertyDefinition::Property(_, expr) = prop
                && let Expression::Literal(lit) = expr.flatten()
            {
                let literal = match lit.kind() {
                    LiteralKind::Null => Some(RecordValue::Null),
                    LiteralKind::Undefined => Some(RecordValue::Undefined),
                    LiteralKind::Bool(v) => Some(RecordValue::Bool(*v)),
                    LiteralKind::Int(v) => Some(RecordValue::Integer(*v)),
                    LiteralKind::String(v) => Some(RecordValue::String(
                        self.get_or_insert_string(v.to_js_string(self.interner())),
                    )),
                    _ => None,
                };
                if let Some(value) = literal {
                    *source = value;
                    continue;
                }
            }
            if tail {
                let local = match prop {
                    PropertyDefinition::IdentifierReference(ident) => {
                        self.local_operand(&Expression::Identifier(*ident))
                    }
                    PropertyDefinition::Property(_, expr) => self.local_operand(expr),
                    _ => None,
                };
                if let Some(reg) = local {
                    *source = RecordValue::Local(reg.into());
                    continue;
                }
            }
            tail = false;
            needed += 1;
        }
        let mut values = Vec::with_capacity(needed);
        for (prop, (_, source)) in props.iter().zip(&mut fields) {
            if !matches!(source, RecordValue::Temporary(_)) {
                continue;
            }
            let value = self.register_allocator.alloc();
            match prop {
                PropertyDefinition::IdentifierReference(ident) => {
                    self.access_get(Access::Variable { name: *ident }, &value);
                }
                PropertyDefinition::Property(_, expr) => self.compile_expr(expr, &value),
                _ => unreachable!("validated literal property"),
            }
            *source = RecordValue::Temporary(value.index());
            values.push(value);
        }
        let index = self.constants.len() as u32;
        self.constants
            .push(Constant::Record(Box::new(RecordLayout::new(fields))));
        self.bytecode
            .emit_store_record(dst.variable(), index.into());
        for reg in values.into_iter().rev() {
            self.register_allocator.dealloc(reg);
        }
        true
    }

    pub(crate) fn compile_object_literal(&mut self, literal: &ObjectLiteral, dst: &Register) {
        if self.compile_record(literal, dst) {
            return;
        }
        self.bytecode.emit_store_empty_object(dst.variable());

        for property in literal.properties() {
            match property {
                PropertyDefinition::IdentifierReference(ident) => {
                    let value = self.register_allocator.alloc();
                    self.access_get(Access::Variable { name: *ident }, &value);
                    let index = self.get_or_insert_name(ident.sym());
                    self.bytecode.emit_define_own_property_by_name(
                        dst.variable(),
                        value.variable(),
                        index.into(),
                    );
                    self.register_allocator.dealloc(value);
                }
                PropertyDefinition::Property(name, expr) => match name {
                    PropertyName::Literal(name) => {
                        let value = self.register_allocator.alloc();
                        self.compile_expr(expr, &value);
                        if *name == Sym::__PROTO__ && !self.json_parse {
                            self.bytecode
                                .emit_set_prototype(dst.variable(), value.variable());
                        } else {
                            let index = self.get_or_insert_name(name.sym());
                            self.bytecode.emit_define_own_property_by_name(
                                dst.variable(),
                                value.variable(),
                                index.into(),
                            );
                        }
                        self.register_allocator.dealloc(value);
                    }
                    PropertyName::Computed(name_node) => {
                        let key = self.register_allocator.alloc();
                        self.compile_expr(name_node, &key);
                        self.bytecode
                            .emit_to_property_key(key.variable(), key.variable());
                        let function = self.register_allocator.alloc();
                        self.compile_expr(expr, &function);
                        if expr.is_anonymous_function_definition() {
                            self.bytecode.emit_set_function_name(
                                function.variable(),
                                key.variable(),
                                0u32.into(),
                            );
                        }
                        self.bytecode.emit_define_own_property_by_value(
                            function.variable(),
                            key.variable(),
                            dst.variable(),
                        );
                        self.register_allocator.dealloc(key);
                        self.register_allocator.dealloc(function);
                    }
                },
                PropertyDefinition::MethodDefinition(m) => {
                    let kind = match m.kind() {
                        MethodDefinitionKind::Get => MethodKind::Get,
                        MethodDefinitionKind::Set => MethodKind::Set,
                        _ => MethodKind::Ordinary,
                    };
                    match m.name() {
                        PropertyName::Literal(name) => {
                            let method = self.object_method(m.as_ref().into(), kind);
                            self.bytecode
                                .emit_set_home_object(method.variable(), dst.variable());
                            let index = self.get_or_insert_name(name.sym());
                            match kind {
                                MethodKind::Get => self.bytecode.emit_set_property_getter_by_name(
                                    dst.variable(),
                                    method.variable(),
                                    index.into(),
                                ),
                                MethodKind::Set => self.bytecode.emit_set_property_setter_by_name(
                                    dst.variable(),
                                    method.variable(),
                                    index.into(),
                                ),
                                MethodKind::Ordinary => {
                                    self.bytecode.emit_define_own_property_by_name(
                                        dst.variable(),
                                        method.variable(),
                                        index.into(),
                                    );
                                }
                            }
                            self.register_allocator.dealloc(method);
                        }
                        PropertyName::Computed(name_node) => {
                            self.compile_object_literal_computed_method(
                                name_node,
                                m.as_ref().into(),
                                kind,
                                dst,
                            );
                        }
                    }
                }
                PropertyDefinition::SpreadObject(expr) => {
                    let source = self.register_allocator.alloc();
                    self.compile_expr(expr, &source);
                    self.bytecode.emit_copy_data_properties(
                        dst.variable(),
                        source.variable(),
                        ThinVec::new(),
                    );
                    self.register_allocator.dealloc(source);
                }
                PropertyDefinition::CoverInitializedName(_, _) => {
                    unreachable!("invalid assignment pattern in object literal")
                }
            }
        }
    }

    fn compile_object_literal_computed_method(
        &mut self,
        expr: &Expression,
        function: FunctionSpec<'_>,
        kind: MethodKind,
        object: &Register,
    ) {
        let key = self.register_allocator.alloc();
        self.compile_expr(expr, &key);

        self.bytecode
            .emit_to_property_key(key.variable(), key.variable());

        let method = self.object_method(function, kind);
        let value: u32 = match kind {
            MethodKind::Get => 1,
            MethodKind::Set => 2,
            MethodKind::Ordinary => 0,
        };

        self.bytecode
            .emit_set_function_name(method.variable(), key.variable(), value.into());
        self.bytecode
            .emit_set_home_object(method.variable(), object.variable());

        match kind {
            MethodKind::Get => self.bytecode.emit_set_property_getter_by_value(
                method.variable(),
                key.variable(),
                object.variable(),
            ),
            MethodKind::Set => self.bytecode.emit_set_property_setter_by_value(
                method.variable(),
                key.variable(),
                object.variable(),
            ),
            MethodKind::Ordinary => self.bytecode.emit_define_own_property_by_value(
                method.variable(),
                key.variable(),
                object.variable(),
            ),
        }

        self.register_allocator.dealloc(key);
        self.register_allocator.dealloc(method);
    }
}
