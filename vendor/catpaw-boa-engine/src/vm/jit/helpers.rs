//! Leaf callouts. Const specialization removes opcode dispatch. The
//! packed operands are validated by the emitter, never read from JS.
//! Failure (zero) always leaves the instruction restartable.
use crate::{
    Context, JsString, JsValue,
    vm::{Constant, Opcode as O, Vm, leaf, local, opcode},
};

pub(super) type Helper = extern "C" fn(&mut Vm, u64, u32) -> usize;

/// The emitter has proven these are distinct VM registers. Neither
/// cloning a handle nor releasing its previous owner can grow the stack.
pub(super) extern "C" fn assign(dst: &mut JsValue, src: &JsValue) {
    *dst = src.clone();
}

#[inline]
fn run<const OP: u8>(vm: &mut Vm, operands: u64, pc: u32) -> Option<usize> {
    let op = O::decode(OP);
    let frame = vm.frames.last_mut()?;
    frame.pc = pc;
    let code = &frame.code_block;
    let stack = &mut vm.stack.stack;
    let rp = frame.rp as usize;
    let [a, b, c, d, e, ..] = operands.to_le_bytes().map(usize::from);
    let (x, y, z) = (rp + a, rp + b, rp + c);
    match op {
        O::StoreLiteral => {
            stack[x] = match &code.constants[b] {
                Constant::String(s) => s.clone().into(),
                Constant::BigInt(v) => v.clone().into(),
                _ => return None,
            }
        }
        O::This if frame.has_this_value_cached() => stack[x] = stack[frame.this_index()].clone(),
        O::GetArgument | O::GetArgumentPair if !frame.construct() => {
            let args = frame.arguments_range();
            let mut load = |i| {
                if args.start + i < args.end {
                    std::mem::take(&mut stack[args.start + i])
                } else {
                    JsValue::undefined()
                }
            };
            let first = load(a);
            if op == O::GetArgumentPair {
                let second = load(a + 1);
                stack[y] = first;
                stack[z] = second;
            } else {
                stack[y] = first;
            }
        }
        O::GetArgumentRange | O::GetArgumentDefaults => {
            opcode::GetArgumentRange::transfer(
                stack,
                rp,
                frame.arguments_range(),
                frame.construct(),
                a,
                b,
                c as u8,
            );
            if op == O::GetArgumentDefaults {
                opcode::GetArgumentDefaults::apply(&mut stack[y..y + c], (operands >> 24) as u32);
            }
        }
        O::GetPropertyByName | O::GetLengthProperty => {
            let layout = (operands >> 32) as u32;
            let direct = if layout != 0 {
                stack[y]
                    .with_object(|obj| {
                        if !obj.ordinary_name_lookup() {
                            return None;
                        }
                        let data = obj.try_borrow().ok()?;
                        if data.shape().shared_layout_id() != layout {
                            return None;
                        }
                        data.properties().storage.get(d).cloned()
                    })
                    .flatten()
            } else {
                None
            };
            stack[x] = direct
                .or_else(|| local::load(&stack[y], &code.ic[c], op == O::GetLengthProperty))?;
        }
        O::SetPropertyByName => {
            let layout = (operands >> 32) as u32;
            let direct = layout != 0
                && stack[y]
                    .with_object(|obj| {
                        if !obj.is_ordinary() {
                            return None;
                        }
                        let mut data = obj.try_borrow_mut().ok()?;
                        if data.shape().shared_layout_id() != layout {
                            return None;
                        }
                        *data.properties_mut().storage.get_mut(d)? = stack[x].clone();
                        Some(())
                    })
                    .flatten()
                    .is_some();
            if !direct {
                local::store(&stack[y], &stack[x], &code.ic[c]).then_some(())?;
            }
        }
        O::CopyNamedField => {
            let ic = &code.ic[d];
            let value = local::load(
                &stack[x],
                ic,
                ic.name == boa_string::StaticJsStrings::LENGTH,
            )?;
            local::store(&stack[y], &value, &code.ic[e]).then_some(())?;
        }
        O::GetPropertyByValue | O::GetPropertyByValuePush => {
            stack[x] = leaf::Program::read_index(&stack[rp + d], &stack[y])?;
        }
        O::SetPropertyByValue if c == d => {
            opcode::write_indexed(&stack[z], &stack[y], &stack[x]).then_some(())?;
        }
        O::GetName | O::GetNameAndLocator => {
            let value = Context::frame_binding(frame, &code.bindings[b])?;
            if op == O::GetNameAndLocator {
                frame.binding_stack.push(code.bindings[b].clone());
            }
            stack[x] = value;
        }
        O::GetLocator => {
            Context::frame_environment(frame, &code.bindings[a])?;
            frame.binding_stack.push(code.bindings[a].clone());
        }
        O::SetNameByLocator | O::SetName | O::DefInitVar => {
            let locator = if op == O::SetNameByLocator {
                frame.binding_stack.last()?
            } else {
                &code.bindings[b]
            };
            let env = Context::frame_environment(frame, locator)?;
            let slot = locator.binding_index();
            if op != O::DefInitVar {
                env.get(slot)?;
            }
            env.set(slot, stack[x].clone());
            if op == O::SetNameByLocator {
                frame.binding_stack.pop();
            }
        }
        O::PutLexicalValue => opcode::PutLexicalValue::initialize(frame, b, stack[x].clone()),
        O::PushBinding => {
            let value = Context::frame_binding(frame, &code.bindings[a])?;
            if b == 0 {
                stack.push(value);
            } else {
                stack.extend([JsValue::undefined(), value]);
            }
        }
        O::PushFromRegister => stack.push(stack[x].clone()),
        O::TakeToStack => {
            let v = std::mem::take(&mut stack[x]);
            stack.push(v);
        }
        O::TakeCallTarget | O::PushRegisterPair => {
            let pair = if op == O::TakeCallTarget {
                [std::mem::take(&mut stack[x]), std::mem::take(&mut stack[y])]
            } else {
                [stack[x].clone(), stack[y].clone()]
            };
            stack.extend(pair);
        }
        O::PrepareNamedCall => {
            let method = local::load(&stack[x], &code.ic[b], false)?;
            stack.extend([stack[x].clone(), method]);
        }
        O::Pop | O::PopIntoRegister => {
            if stack.len() <= rp + code.register_count as usize {
                return None;
            }
            let v = stack.pop()?;
            if op == O::PopIntoRegister {
                stack[x] = v;
            }
        }
        O::StoreRecord => {
            let Constant::Record(layout) = &code.constants[b] else {
                return None;
            };
            let proto = frame
                .realm
                .intrinsics()
                .constructors()
                .object()
                .prototype_ref();
            stack[x] = layout
                .create_cached(proto, stack, rp, &code.constants)?
                .into();
        }
        O::StoreEmptyObject => {
            stack[x] = frame
                .realm
                .intrinsics()
                .templates()
                .ordinary_object()
                .create(
                    crate::builtins::OrdinaryObject,
                    crate::object::ObjectStorage::new(),
                )
                .into();
        }
        O::StoreNewArray => {
            stack[x] = opcode::StoreNewArray::create(&frame.realm);
        }
        O::Eq | O::StrictEq | O::NotEq | O::StrictNotEq => {
            let eq = if matches!(op, O::StrictEq | O::StrictNotEq) {
                stack[y].strict_equals(&stack[z])
            } else {
                stack[y].equal_without_conversion(&stack[z])?
            };
            stack[x] = (eq == matches!(op, O::Eq | O::StrictEq)).into();
        }
        O::LogicalNot => stack[x] = (!stack[x].to_boolean()).into(),
        O::TypeOf => stack[x] = JsString::from(stack[x].type_of()).into(),
        O::TestType => stack[x] = opcode::type_test(&stack[y], c as u8).into(),
        O::Neg => stack[x] = (-stack[x].as_number()?).into(),
        O::Inc | O::Dec => {
            stack[x] = (stack[y].as_number()? + if op == O::Inc { 1. } else { -1. }).into()
        }
        O::BitwiseLiteral => {
            stack[x] = opcode::BitwiseLiteral::integer(
                stack[y].as_i32()?,
                O::decode(c as u8),
                (operands >> 24) as i32,
            )
        }
        O::JumpIfTrue | O::JumpIfFalse | O::LogicalAnd | O::LogicalOr => {
            let yes = stack[x].to_boolean() == matches!(op, O::LogicalOr | O::JumpIfTrue);
            return Some(1 + usize::from(yes));
        }
        O::JumpIfType => return Some(1 + usize::from(opcode::type_test(&stack[x], b as u8))),
        O::JumpIfLooseNull | O::JumpIfNotLooseNull => {
            let null = stack[x].equal_without_conversion(&JsValue::null()) == Some(true);
            return Some(1 + usize::from(null == (op == O::JumpIfLooseNull)));
        }
        O::Case | O::JumpIfStrictDifferent | O::JumpIfLooseEqual | O::JumpIfLooseDifferent => {
            let eq = if matches!(op, O::Case | O::JumpIfStrictDifferent) {
                stack[x].strict_equals(&stack[y])
            } else {
                stack[x].equal_without_conversion(&stack[y])?
            };
            return Some(1 + usize::from(eq == matches!(op, O::Case | O::JumpIfLooseEqual)));
        }
        O::Add
        | O::Sub
        | O::Mul
        | O::Div
        | O::Mod
        | O::BitAnd
        | O::BitOr
        | O::BitXor
        | O::ShiftLeft
        | O::ShiftRight
        | O::UnsignedShiftRight
        | O::LessThan
        | O::LessThanOrEq
        | O::GreaterThan
        | O::GreaterThanOrEq => {
            stack[x] = local::binary(op, &stack[y], &stack[z])?;
        }
        _ => return None,
    }
    Some(stack.as_mut_ptr().wrapping_add(rp).addr())
}

pub(super) extern "C" fn step<const OP: u8>(vm: &mut Vm, operands: u64, pc: u32) -> usize {
    run::<OP>(vm, operands, pc).unwrap_or(0)
}
/// SysV returns fuel in rax and the next executable address in rdx.
/// A null address means stay in this frame (zero fuel means a miss).
#[repr(C)]
pub(super) struct Transfer {
    fuel: u64,
    next: *const u8,
}

const MISS: Transfer = Transfer {
    fuel: 0,
    next: std::ptr::null(),
};

fn compiled(code: &crate::vm::CodeBlock) -> Option<&super::Program> {
    code.native.compiled.get()?.as_ref()
}

fn resume(vm: &mut Vm, left: u32, base: &mut std::mem::MaybeUninit<*mut JsValue>) -> Transfer {
    let frame = vm.frames.last().expect("transferred frame");
    let program = compiled(&frame.code_block).expect("verified compiled target");
    let offset = program.entries[frame.pc as usize] & !super::EXIT;
    assert_ne!(offset, 0, "VM must transfer to an instruction boundary");
    let rp = frame.rp as usize;
    let count = frame.code_block.register_count as usize;
    base.write(vm.stack.stack[rp..rp + count].as_mut_ptr());
    if let Some(mut s) = super::STATS.get() {
        s.transfers += 1;
        super::STATS.set(Some(s));
    }
    Transfer {
        fuel: u64::from(left),
        next: program.code.address(offset),
    }
}

/// Do not recurse on the machine stack. Transfer only through Boa's
/// existing checked argument-reuse prologue and fused return path.
pub(super) extern "C" fn leave(
    vm: &mut Vm,
    acc: u32,
    left: u32,
    pc: u32,
    base: &mut std::mem::MaybeUninit<*mut JsValue>,
) -> Transfer {
    let depth = vm.frames.len();
    if depth < 2 || compiled(&vm.frames[depth - 2].code_block).is_none() {
        return MISS;
    }
    let mut fuel = left - 1;
    vm.frame_mut().pc = pc;
    if !opcode::transfer_return(vm, pc as usize, acc != 0, &mut fuel) {
        return MISS;
    }
    // Truncation only releases handles. No allocation/GC between popping
    // this frame and tail-jumping into the caller's mapping.
    resume(vm, fuel, base)
}

/// A leaf or branded call pops at least two values and pushes one, so
/// the base is stable. An ordinary call may move both VM vectors.
pub(super) extern "C" fn call(
    vm: &mut Vm,
    argc: u32,
    left: u32,
    pc: u32,
    base: &mut std::mem::MaybeUninit<*mut JsValue>,
) -> Transfer {
    if left <= leaf::MAX_LEAF_STEPS + 2
        || (vm.frames.len() - 1).saturating_add(vm.host_call_depth)
            >= vm.runtime_limits.recursion_limit()
        || vm.stack.stack.len() >= vm.runtime_limits.stack_size_limit()
    {
        return MISS;
    }
    let frame = vm.frames.last_mut().expect("running frame");
    let stack = &mut vm.stack.stack;
    let Some(start) = stack.len().checked_sub(argc as usize + 2) else {
        return MISS;
    };
    if start < frame.rp as usize + frame.code_block.register_count as usize {
        return MISS;
    }
    frame.pc = pc;
    if let Some((result, cost)) = local::try_local_call(
        &stack[start + 1],
        &stack[start],
        &stack[start + 2..],
        &frame.realm,
    ) {
        stack.truncate(start);
        stack.push(result);
        return Transfer {
            fuel: u64::from(left - cost - 1),
            next: std::ptr::null(),
        };
    }
    let ready = stack[start + 1].with_object(|obj| {
        obj.downcast_ref::<crate::builtins::function::OrdinaryFunction>()
            .is_some_and(|func| compiled(func.codeblock()).is_some())
    });
    let mut fuel = left - 1;
    if ready != Some(true) || !opcode::enter_stacked_call(vm, argc as usize, pc + 2, &mut fuel) {
        return MISS;
    }
    resume(vm, fuel, base)
}

/// Count backedges that have no batched reduction. Leave an exhausted
/// limit to the throwing handler with the entire increment intact.
pub(super) extern "C" fn advance(vm: &mut Vm, _pc: u32, left: u32) -> u32 {
    let limit = vm.runtime_limits.loop_iteration_limit();
    let frame = vm.frames.last_mut().expect("running frame");
    if frame.loop_iteration_count > limit {
        return 0;
    }
    frame.loop_iteration_count = frame.loop_iteration_count.wrapping_add(1);
    left
}
