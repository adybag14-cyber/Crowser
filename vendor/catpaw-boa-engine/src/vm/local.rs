//! Execute runs of small operands that cannot invoke JS, change the
//! active frame, suspend, or throw. There is no second bytecode format.
//! The full handler sees the first instruction that did not run, including
//! a failed property guard or a wide operand. The limit ends at the next
//! interrupt poll. Traced and asynchronous execution stay single-step.
use super::{Constant, InlineCache, Opcode, Vm, opcode};
use crate::{Context, JsValue, object::shape::slot::SlotAttributes};

#[inline(always)]
fn load(receiver: &JsValue, cache: &InlineCache, length: bool) -> Option<JsValue> {
    receiver.with_object(|obj| {
        let data = obj.try_borrow().ok()?;
        if length && obj.is_array() {
            return data.properties().storage.first().cloned();
        }
        if !obj.is_ordinary() {
            return None;
        }
        let slot = cache.own_data(data.shape())?;
        data.properties().storage.get(slot.index as usize).cloned()
    })?
}

/// Method lookup for `InvokeNamed`/`InvokeNamedArg`/`PrepareNamedCall` that also
/// checks 1-hop prototype slots and cached prototype paths (skipping accessors).
#[inline]
fn load_method(receiver: &JsValue, cache: &InlineCache) -> Option<JsValue> {
    receiver.with_object(|obj| {
        let data = obj.try_borrow().ok()?;
        if !obj.ordinary_name_lookup() {
            return None;
        }
        if let Some(slot) = cache.own_data(data.shape()) {
            return data.properties().storage.get(slot.index as usize).cloned();
        }
        if let Some((shape, slot)) = cache.get(data.shape())
            && !slot.attributes.is_accessor_descriptor()
        {
            let val = if slot.attributes.contains(SlotAttributes::PROTOTYPE) {
                let proto = shape.prototype()?;
                proto
                    .try_borrow()
                    .ok()?
                    .properties()
                    .storage
                    .get(slot.index as usize)?
                    .clone()
            } else {
                data.properties().storage.get(slot.index as usize)?.clone()
            };
            return Some(val);
        }
        let (val, is_getter) = cache.read_path(obj, data.shape())?;
        (!is_getter).then_some(val)
    })?
}

/// The cache stamp is available only for an immutable layout with
/// a direct data property, or an extensible object with a cached
/// property-addition transition. A rejected store leaves the object alone.
#[inline(always)]
fn store(receiver: &JsValue, value: &JsValue, cache: &InlineCache) -> bool {
    receiver.with_object(|obj| {
        if !obj.is_ordinary() {
            return false;
        }
        let Ok(mut data) = obj.try_borrow_mut() else {
            return false;
        };
        if let Some(slot) = cache.own_data(data.shape()) {
            if !slot.attributes.contains(SlotAttributes::WRITABLE) {
                return false;
            }
            let Some(place) = data.properties_mut().storage.get_mut(slot.index as usize) else {
                return false;
            };
            *place = value.clone();
            return true;
        }
        if data.extensible
            && let Some(shape) = cache.append_shape(data.shape())
        {
            let props = data.properties_mut();
            props.shape = shape;
            props.storage.push(value.clone());
            return true;
        }
        false
    }) == Some(true)
}

// Share numeric behavior with the ordinary opcode handlers. Coercions
// and all BigInt operations stay on the reentrant path.
#[inline(always)]
fn binary(op: Opcode, a: &JsValue, b: &JsValue) -> Option<JsValue> {
    use Opcode as O;
    match op {
        O::Add => a.add_fast(b),
        O::Sub => a.sub_fast(b),
        O::Mul => a.mul_fast(b),
        O::Div => a.div_fast(b),
        O::Mod => a.rem_fast(b),
        O::BitAnd => a.bitand_fast(b),
        O::BitOr => a.bitor_fast(b),
        O::BitXor => a.bitxor_fast(b),
        O::ShiftLeft => a.shl_fast(b),
        O::ShiftRight => a.shr_fast(b),
        O::UnsignedShiftRight => a.ushr_fast(b),
        O::LessThan => a.lt_fast(b).map(JsValue::from),
        O::LessThanOrEq => a.le_fast(b).map(JsValue::from),
        O::GreaterThan => a.gt_fast(b).map(JsValue::from),
        O::GreaterThanOrEq => a.ge_fast(b).map(JsValue::from),
        _ => None,
    }
}

#[inline(always)]
fn immediate_arguments(bytes: &[u8]) -> Option<(u8, Option<u8>)> {
    use Opcode as O;
    match bytes {
        [op, a, ..] if *op == O::PushFromRegister as u8 && *a < 254 => Some((*a, None)),
        [op, a, b, ..] if *op == O::PushRegisterPair as u8 && *a < 254 && *b < 254 => {
            Some((*a, Some(*b)))
        }
        _ => None,
    }
}

impl Vm {
    /// Return the next PC, the opcode to dispatch normally, and the
    /// number of original instructions already executed. Every branch is
    /// charged. No borrowed value escapes a register or stack mutation.
    #[inline(never)]
    pub(super) fn local_steps(&mut self, limit: u32) -> (usize, Option<Opcode>, u32) {
        let frame = self.frames.last_mut().expect("running frame");
        let code = &frame.code_block;
        let bytes = &code.bytecode.bytes;
        let stack = &mut self.stack.stack;
        let rp = frame.rp as usize;
        let mut pc = frame.pc as usize;
        let mut left = limit;
        let next = loop {
            let Some(&byte) = bytes.get(pc) else {
                break None;
            };
            let op = Opcode::decode(byte);
            if left == 0 {
                break Some(op);
            }
            // Wide encodings start with 254 or 255. Check this before
            // consuming a value or making any observable change.
            macro_rules! narrow {
                ($i:expr) => {{
                    let Some(&v) = bytes.get(pc + $i) else {
                        break Some(op);
                    };
                    if v >= 254 {
                        break Some(op);
                    }
                    usize::from(v)
                }};
            }
            macro_rules! reg {
                ($i:expr) => {
                    rp + narrow!($i)
                };
            }
            macro_rules! target {
                () => {{
                    let Some(addr) = bytes.get(pc + 1..pc + 5) else {
                        break Some(op);
                    };
                    u32::from_le_bytes([addr[0], addr[1], addr[2], addr[3]]) as usize
                }};
            }
            use Opcode as O;
            match op {
                O::This if frame.has_this_value_cached() => {
                    let dst = reg!(1);
                    stack[dst] = stack[frame.this_index()].clone();
                    pc += 2;
                }
                // The compiler reads each positional argument once. All
                // operands must be narrow *before* moving the first value.
                // Constructor forwarding retains the original arguments.
                O::GetArgument | O::GetArgumentPair if !frame.construct() => {
                    let index = narrow!(1);
                    let dst = reg!(2);
                    let pair = op == O::GetArgumentPair;
                    let second = if pair { reg!(3) } else { dst };
                    let args = frame.arguments_range();
                    let mut load = |offset: usize| {
                        let slot = args.start + offset;
                        if slot < args.end {
                            std::mem::take(&mut stack[slot])
                        } else {
                            JsValue::undefined()
                        }
                    };
                    let first = load(index);
                    if pair {
                        let rest = load(index + 1);
                        stack[dst] = first;
                        stack[second] = rest;
                        pc += 4;
                    } else {
                        stack[dst] = first;
                        pc += 3;
                    }
                }
                O::GetArgumentRange | O::GetArgumentDefaults => {
                    let (index, first) = (narrow!(1), narrow!(2));
                    let count = bytes[pc + 3];
                    opcode::GetArgumentRange::transfer(
                        stack,
                        rp,
                        frame.arguments_range(),
                        frame.construct(),
                        index,
                        first,
                        count,
                    );
                    if op == O::GetArgumentDefaults {
                        let defaults = u32::from_le_bytes(
                            bytes[pc + 4..pc + 8].try_into().expect("initializer bits"),
                        );
                        opcode::GetArgumentDefaults::apply(
                            &mut stack[rp + first..][..usize::from(count)],
                            defaults,
                        );
                        pc += 8;
                    } else {
                        pc += 4;
                    }
                }
                O::Pop => {
                    stack.pop().expect("value on the operand stack");
                    pc += 1;
                }
                O::PopIntoRegister => {
                    let dst = reg!(1);
                    let v = stack.pop().expect("value on the operand stack");
                    stack[dst] = v;
                    pc += 2;
                }
                O::Move => {
                    let (dst, src) = (reg!(1), reg!(2));
                    stack[dst] = stack[src].clone();
                    pc += 3;
                    // Preserve sequential dependencies between moves.
                    while left > 1
                        && bytes.get(pc) == Some(&(O::Move as u8))
                        && let Some(&[d, s]) = bytes.get(pc + 1..pc + 3)
                        && d < 254
                        && s < 254
                    {
                        stack[rp + usize::from(d)] = stack[rp + usize::from(s)].clone();
                        pc += 3;
                        left -= 1;
                    }
                }
                O::StoreNull
                | O::StoreUndefined
                | O::StoreTrue
                | O::StoreFalse
                | O::StoreZero
                | O::StoreOne => {
                    let dst = reg!(1);
                    stack[dst] = match op {
                        O::StoreNull => JsValue::null(),
                        O::StoreTrue => true.into(),
                        O::StoreFalse => false.into(),
                        O::StoreZero => 0.into(),
                        O::StoreOne => 1.into(),
                        _ => JsValue::undefined(),
                    };
                    pc += 2;
                }
                O::StoreInt8 => {
                    let dst = reg!(1);
                    stack[dst] = i32::from(bytes[pc + 2] as i8).into();
                    pc += 3;
                }
                O::StoreLiteral => {
                    let (dst, index) = (reg!(1), narrow!(2));
                    stack[dst] = match &code.constants[index] {
                        Constant::String(s) => s.clone().into(),
                        Constant::BigInt(b) => b.clone().into(),
                        _ => break Some(op),
                    };
                    pc += 3;
                }
                O::GetPropertyByName | O::GetLengthProperty => {
                    let (dst, obj, ic) = (reg!(1), reg!(2), narrow!(3));
                    let Some(v) = load(&stack[obj], &code.ic[ic], op == O::GetLengthProperty)
                    else {
                        break Some(op);
                    };
                    // A temporary consumed by the next stack transfer has
                    // no observable intermediate value. Clear the original
                    // destination even when it was also the receiver.
                    if left > 1
                        && bytes.get(pc + 4) == Some(&(O::TakeToStack as u8))
                        && bytes.get(pc + 5) == Some(&bytes[pc + 1])
                    {
                        stack[dst] = JsValue::undefined();
                        stack.push(v);
                        left -= 1;
                        pc += 6;
                    } else {
                        stack[dst] = v;
                        pc += 4;
                    }
                }
                O::CopyNamedField => {
                    let (from, to) = (reg!(1), reg!(2));
                    let _scratch = narrow!(3);
                    let (read, write) = (narrow!(4), narrow!(5));
                    let cache = &code.ic[read];
                    let length = cache.name == boa_string::StaticJsStrings::LENGTH;
                    // Only snapshot direct data here. A store miss may restart
                    // this instruction, so the read must have no observable effect.
                    let Some(v) = load(&stack[from], cache, length) else {
                        break Some(op);
                    };
                    if !store(&stack[to], &v, &code.ic[write]) {
                        break Some(op);
                    }
                    pc += 6;
                }
                O::SetPropertyByName => {
                    let (value, obj, ic) = (reg!(1), reg!(2), narrow!(3));
                    if !store(&stack[obj], &stack[value], &code.ic[ic]) {
                        break Some(op);
                    }
                    pc += 4;
                }
                O::PutLexicalValue => {
                    let (src, binding) = (reg!(1), narrow!(2));
                    opcode::PutLexicalValue::initialize(frame, binding, stack[src].clone());
                    pc += 3;
                }
                O::ValueNotNullOrUndefined => {
                    if stack[reg!(1)].is_null_or_undefined() {
                        break Some(op);
                    }
                    pc += 2;
                }
                O::IteratorDone | O::IteratorValue => {
                    let dst = reg!(1);
                    let Some(iter) = frame.iterators.last() else {
                        break Some(op);
                    };
                    stack[dst] = if op == O::IteratorDone {
                        iter.done().into()
                    } else {
                        // A JS-provided result might have a 'value' getter.
                        // Only consume the private, unexposed cached value.
                        let Some(v) = iter.direct_value() else {
                            break Some(op);
                        };
                        v.clone()
                    };
                    pc += 2;
                }
                O::GetName => {
                    let (dst, index) = (reg!(1), narrow!(2));
                    let Some(value) = Context::frame_binding(frame, &code.bindings[index]) else {
                        break Some(op);
                    };
                    stack[dst] = value;
                    pc += 3;
                }
                O::PushBinding => {
                    let index = narrow!(1);
                    let Some(value) = Context::frame_binding(frame, &code.bindings[index]) else {
                        break Some(op);
                    };
                    // A captured callee followed by one or two local
                    // arguments is common. Grow the operand stack once
                    // for the complete group. Neither binding lookup nor
                    // a local read can call JS here. A wide register or
                    // imminent poll leaves the next instruction intact.
                    if bytes[pc + 2] == 0 {
                        stack.push(value);
                    } else if left > 1
                        && let Some(args) = immediate_arguments(&bytes[pc + 3..])
                    {
                        let a = stack[rp + usize::from(args.0)].clone();
                        if let Some(b) = args.1 {
                            let b = stack[rp + usize::from(b)].clone();
                            stack.extend([JsValue::undefined(), value, a, b]);
                            pc += 3;
                        } else {
                            stack.extend([JsValue::undefined(), value, a]);
                            pc += 2;
                        }
                        left -= 1;
                    } else {
                        stack.extend([JsValue::undefined(), value]);
                    }
                    pc += 3;
                }
                O::PushFromRegister | O::TakeToStack => {
                    let src = reg!(1);
                    let v = if op == O::TakeToStack {
                        std::mem::take(&mut stack[src])
                    } else {
                        stack[src].clone()
                    };
                    stack.push(v);
                    pc += 2;
                }
                O::PushRegisterPair | O::TakeCallTarget => {
                    let (a, b) = (reg!(1), reg!(2));
                    let pair = if op == O::TakeCallTarget {
                        [std::mem::take(&mut stack[a]), std::mem::take(&mut stack[b])]
                    } else {
                        [stack[a].clone(), stack[b].clone()]
                    };
                    // Consecutive argument pairs are common in long
                    // calls. Decode both source registers before copying.
                    if left > 1
                        && bytes.get(pc + 3) == Some(&(O::PushRegisterPair as u8))
                        && let Some(&[c, d]) = bytes.get(pc + 4..pc + 6)
                        && c < 254
                        && d < 254
                    {
                        let [first, second] = pair;
                        let third = stack[rp + usize::from(c)].clone();
                        let fourth = stack[rp + usize::from(d)].clone();
                        stack.extend([first, second, third, fourth]);
                        left -= 1;
                        pc += 6;
                    } else {
                        stack.extend(pair);
                        pc += 3;
                    }
                }
                O::GetPropertyByValue | O::GetPropertyByValuePush => {
                    let (dst, key, _receiver, obj) = (reg!(1), reg!(2), reg!(3), reg!(4));
                    // Only canonical integral keys and genuine dense
                    // elements get here. A hole can have an inherited getter.
                    let Some(v) = opcode::read_indexed(&stack[obj], &stack[key]) else {
                        break Some(op);
                    };
                    stack[dst] = v;
                    pc += 5;
                }
                O::SetPropertyByValue => {
                    let (input, key, receiver, obj) = (reg!(1), reg!(2), reg!(3), reg!(4));
                    if receiver != obj
                        || (!opcode::write_indexed(&stack[obj], &stack[key], &stack[input])
                            && !opcode::append_indexed_dense(
                                &stack[obj],
                                &stack[key],
                                &stack[input],
                                &frame.realm,
                            ))
                    {
                        break Some(op);
                    }
                    pc += 5;
                }
                O::LogicalNot => {
                    let reg = reg!(1);
                    stack[reg] = (!stack[reg].to_boolean()).into();
                    pc += 2;
                }
                O::Inc | O::Dec => {
                    let (dst, src) = (reg!(1), reg!(2));
                    let step = if op == O::Inc { 1 } else { -1 };
                    // No prior ToNumeric operation is needed on an int.
                    // Keep the input intact for postfix expressions.
                    let Some(v) = stack[src].as_i32().and_then(|x| x.checked_add(step)) else {
                        break Some(op);
                    };
                    stack[dst] = v.into();
                    pc += 3;
                }
                O::StrictEq | O::StrictNotEq | O::Eq | O::NotEq => {
                    let (dst, a, b) = (reg!(1), &stack[reg!(2)], &stack[reg!(3)]);
                    let eq = if matches!(op, O::StrictEq | O::StrictNotEq) {
                        a.strict_equals(b)
                    } else {
                        let Some(eq) = a.equal_without_conversion(b) else {
                            break Some(op);
                        };
                        eq
                    };
                    stack[dst] = (eq == matches!(op, O::StrictEq | O::Eq)).into();
                    pc += 4;
                }
                O::Add => {
                    let (dst, a, b) = (reg!(1), &stack[reg!(2)], &stack[reg!(3)]);
                    let Some(value) = a.add_fast(b) else {
                        break Some(op);
                    };
                    stack[dst] = value;
                    pc += 4;
                }
                O::StoreEmptyObject => {
                    let dst = reg!(1);
                    let obj = frame
                        .realm
                        .intrinsics()
                        .templates()
                        .ordinary_object()
                        .create(
                            crate::builtins::OrdinaryObject,
                            crate::object::ObjectStorage::new(),
                        );
                    stack[dst] = obj.into();
                    pc += 2;
                }
                O::StoreRecord => {
                    let (dst, index) = (reg!(1), narrow!(2));
                    let Constant::Record(layout) = &code.constants[index] else {
                        break Some(op);
                    };
                    let prototype = frame.realm.intrinsics().constructors().object().prototype();
                    let Some(obj) = layout.create_cached(&prototype, stack, rp, &code.constants)
                    else {
                        break Some(op);
                    };
                    stack[dst] = obj.into();
                    pc += 3;
                }
                O::PrepareNamedCall => {
                    let (receiver, ic) = (reg!(1), narrow!(2));
                    let Some(method) = load_method(&stack[receiver], &code.ic[ic]) else {
                        break Some(op);
                    };
                    let this = stack[receiver].clone();
                    stack.extend([this, method]);
                    pc += 3;
                }
                O::InvokeNamed | O::InvokeNamedArg
                    if !cfg!(any(
                        feature = "trace",
                        feature = "fuzz",
                        feature = "native-backtrace"
                    )) && self.journal.is_none()
                        && left >= super::leaf::MAX_LEAF_STEPS =>
                {
                    let is_arg = op == O::InvokeNamedArg;
                    let receiver = reg!(1);
                    let ic_idx = narrow!(2);
                    let arg_reg = if is_arg { reg!(3) } else { 0 };
                    let Some(method) = load_method(&stack[receiver], &code.ic[ic_idx]) else {
                        break Some(op);
                    };
                    let hit = method.with_object(|obj| {
                        if let Some(func) =
                            obj.downcast_ref::<crate::builtins::function::OrdinaryFunction>()
                        {
                            let callee_code = func.codeblock();
                            let program = callee_code.leaf.get()?.as_ref()?;
                            let slice: &[JsValue] = if is_arg {
                                std::slice::from_ref(&stack[arg_reg])
                            } else {
                                &[]
                            };
                            return program.evaluate_fast(callee_code, func.realm(), slice);
                        }
                        if is_arg
                            && let Some(native) =
                                obj.downcast_ref::<crate::native_function::NativeFunctionObject>()
                            && let Some(ptr) = native.f.as_fn_ptr()
                        {
                            use crate::native_function::NativeFunctionPointer as FnPtr;
                            let arr_push: FnPtr = crate::builtins::Array::push;
                            let map_get: FnPtr = crate::builtins::Map::get;
                            let map_has: FnPtr = crate::builtins::Map::has;
                            let set_has: FnPtr = crate::builtins::Set::has;
                            if std::ptr::fn_addr_eq(ptr, arr_push) {
                                return opcode::push_indexed_dense(
                                    &stack[receiver],
                                    &stack[arg_reg],
                                    &frame.realm,
                                )
                                .map(|v| (v, 1));
                            }
                            if std::ptr::fn_addr_eq(ptr, map_get) {
                                let arg_v = &stack[arg_reg];
                                let zero = JsValue::new(0);
                                let key = if arg_v.as_number().is_some_and(|n| n == 0.0) {
                                    &zero
                                } else {
                                    arg_v
                                };
                                return stack[receiver]
                                    .with_object(|m| {
                                        let map = m.downcast_ref::<crate::builtins::map::ordered_map::OrderedMap<JsValue>>()?;
                                        Some(map.get(key).cloned().unwrap_or_default())
                                    })
                                    .flatten()
                                    .map(|v| (v, 1));
                            }
                            if std::ptr::fn_addr_eq(ptr, map_has) {
                                let arg_v = &stack[arg_reg];
                                let zero = JsValue::new(0);
                                let key = if arg_v.as_number().is_some_and(|n| n == 0.0) {
                                    &zero
                                } else {
                                    arg_v
                                };
                                return stack[receiver]
                                    .with_object(|m| {
                                        let map = m.downcast_ref::<crate::builtins::map::ordered_map::OrderedMap<JsValue>>()?;
                                        Some(JsValue::from(map.contains_key(key)))
                                    })
                                    .flatten()
                                    .map(|v| (v, 1));
                            }
                            if std::ptr::fn_addr_eq(ptr, set_has) {
                                let arg_v = &stack[arg_reg];
                                let zero = JsValue::new(0);
                                let key = if arg_v.as_number().is_some_and(|n| n == 0.0) {
                                    &zero
                                } else {
                                    arg_v
                                };
                                return stack[receiver]
                                    .with_object(|s| {
                                        let set = s.downcast_ref::<crate::builtins::set::ordered_set::OrderedSet>()?;
                                        Some(JsValue::from(set.contains(key)))
                                    })
                                    .flatten()
                                    .map(|v| (v, 1));
                            }
                        }
                        None
                    });
                    let Some(Some((result, cost))) = hit else {
                        break Some(op);
                    };
                    let charge = cost.min(left);
                    left -= charge;
                    pc += if is_arg { 4 } else { 3 };
                    if left > 0
                        && bytes.get(pc) == Some(&(O::PopIntoRegister as u8))
                        && let Some(&d) = bytes.get(pc + 1)
                        && d < 254
                    {
                        stack[rp + usize::from(d)] = result;
                        pc += 2;
                        left -= 1;
                    } else if left > 0 && bytes.get(pc) == Some(&(O::Pop as u8)) {
                        pc += 1;
                        left -= 1;
                    } else {
                        stack.push(result);
                    }
                    continue;
                }
                O::Call
                    if !cfg!(any(
                        feature = "trace",
                        feature = "fuzz",
                        feature = "native-backtrace"
                    )) && self.journal.is_none()
                        && left >= super::leaf::MAX_LEAF_STEPS =>
                {
                    let argc = narrow!(1);
                    let stack_len = stack.len();
                    if stack_len < argc + 2 {
                        break Some(op);
                    }
                    let first = stack_len - argc;
                    let func_idx = first - 1;
                    let hit = stack[func_idx].with_object(|obj| {
                        if let Some(func) =
                            obj.downcast_ref::<crate::builtins::function::OrdinaryFunction>()
                        {
                            let callee_code = func.codeblock();
                            let program = callee_code.leaf.get()?.as_ref()?;
                            return program.evaluate_fast(callee_code, func.realm(), &stack[first..]);
                        }
                        if argc == 2
                            && let Some(native) =
                                obj.downcast_ref::<crate::native_function::NativeFunctionObject>()
                            && let Some(ptr) = native.f.as_fn_ptr()
                        {
                            let map_set: crate::native_function::NativeFunctionPointer =
                                crate::builtins::Map::set;
                            if std::ptr::fn_addr_eq(ptr, map_set) {
                                let this_idx = first - 2;
                                let key_arg = &stack[first];
                                let val_arg = &stack[first + 1];
                                let ok = stack[this_idx].with_object(|m| {
                                    let mut map = m.downcast_mut::<crate::builtins::map::ordered_map::OrderedMap<JsValue>>()?;
                                    let key = if key_arg.as_i32().is_some() {
                                        key_arg.clone()
                                    } else if key_arg.as_number().is_some_and(|n| n == 0.0) {
                                        JsValue::new(0)
                                    } else {
                                        key_arg.clone()
                                    };
                                    map.insert(key, val_arg.clone());
                                    Some(())
                                });
                                if ok.flatten().is_some() {
                                    return Some((stack[this_idx].clone(), 1));
                                }
                            }
                        }
                        None
                    });
                    let Some(Some((result, cost))) = hit else {
                        break Some(op);
                    };
                    stack.truncate(first - 2);
                    let charge = cost.min(left);
                    left -= charge;
                    pc += 2;
                    if left > 0
                        && bytes.get(pc) == Some(&(O::PopIntoRegister as u8))
                        && let Some(&d) = bytes.get(pc + 1)
                        && d < 254
                    {
                        stack[rp + usize::from(d)] = result;
                        pc += 2;
                        left -= 1;
                    } else if left > 0 && bytes.get(pc) == Some(&(O::Pop as u8)) {
                        pc += 1;
                        left -= 1;
                    } else {
                        stack.push(result);
                    }
                    continue;
                }
                O::Sub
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
                    let (dst, a, b) = (reg!(1), &stack[reg!(2)], &stack[reg!(3)]);
                    let Some(value) = binary(op, a, b) else {
                        break Some(op);
                    };
                    stack[dst] = value;
                    pc += 4;
                }
                O::IncrementLoopIteration => {
                    if frame.loop_iteration_count > self.runtime_limits.loop_iteration_limit() {
                        break Some(op);
                    }
                    frame.loop_iteration_count = frame.loop_iteration_count.wrapping_add(1);
                    pc += 1;
                }
                O::TestType => {
                    let (dst, src) = (reg!(1), reg!(2));
                    stack[dst] = opcode::type_test(&stack[src], bytes[pc + 3]).into();
                    pc += 4;
                }
                O::BitwiseLiteral => {
                    let (dst, src) = (reg!(1), reg!(2));
                    let Some(n) = stack[src].as_i32() else {
                        break Some(op);
                    };
                    let literal = i32::from_le_bytes(
                        bytes[pc + 4..pc + 8].try_into().expect("integer literal"),
                    );
                    stack[dst] =
                        opcode::BitwiseLiteral::integer(n, O::decode(bytes[pc + 3]), literal);
                    pc += 8;
                }
                O::JumpIfNotLessThan
                | O::JumpIfNotGreaterThan
                | O::JumpIfNotLessThanOrEqual
                | O::JumpIfNotGreaterThanOrEqual => {
                    let (a, b) = (&stack[reg!(5)], &stack[reg!(6)]);
                    let result = match op {
                        O::JumpIfNotLessThan => a.lt_fast(b),
                        O::JumpIfNotGreaterThan => a.gt_fast(b),
                        O::JumpIfNotLessThanOrEqual => a.le_fast(b),
                        _ => a.ge_fast(b),
                    };
                    let Some(value) = result else { break Some(op) };
                    pc = if value { pc + 7 } else { target!() };
                }
                O::Jump => pc = target!(),
                O::JumpIfTrue
                | O::JumpIfFalse
                | O::JumpIfNotUndefined
                | O::LogicalOr
                | O::LogicalAnd
                | O::Coalesce
                | O::JumpIfNullOrUndefined
                | O::JumpIfNull
                | O::JumpIfNotNull
                | O::JumpIfLooseNull
                | O::JumpIfNotLooseNull => {
                    let value = &stack[reg!(5)];
                    let take = match op {
                        O::LogicalOr | O::JumpIfTrue => value.to_boolean(),
                        O::LogicalAnd | O::JumpIfFalse => !value.to_boolean(),
                        O::Coalesce => !value.is_null_or_undefined(),
                        O::JumpIfNotUndefined => !value.is_undefined(),
                        O::JumpIfNullOrUndefined => value.is_null_or_undefined(),
                        O::JumpIfNull => value.is_null(),
                        O::JumpIfNotNull => !value.is_null(),
                        _ => {
                            (value.equal_without_conversion(&JsValue::null()) == Some(true))
                                == (op == O::JumpIfLooseNull)
                        }
                    };
                    pc = if take { target!() } else { pc + 6 };
                }
                O::Case
                | O::JumpIfStrictDifferent
                | O::JumpIfLooseEqual
                | O::JumpIfLooseDifferent => {
                    let (a, b) = (&stack[reg!(5)], &stack[reg!(6)]);
                    let eq = if matches!(op, O::Case | O::JumpIfStrictDifferent) {
                        a.strict_equals(b)
                    } else {
                        let Some(result) = a.equal_without_conversion(b) else {
                            break Some(op);
                        };
                        result
                    };
                    pc = if eq == matches!(op, O::Case | O::JumpIfLooseEqual) {
                        target!()
                    } else {
                        pc + 7
                    };
                }
                O::JumpIfMask => {
                    let Some(n) = stack[reg!(5)].as_i32() else {
                        break Some(op);
                    };
                    let mask = i32::from_le_bytes([
                        bytes[pc + 6],
                        bytes[pc + 7],
                        bytes[pc + 8],
                        bytes[pc + 9],
                    ]);
                    pc = if (n & mask != 0) == (bytes[pc + 10] != 0) {
                        target!()
                    } else {
                        pc + 11
                    };
                }
                O::JumpIfInteger => {
                    let Some(n) = stack[reg!(5)].as_i32() else {
                        break Some(op);
                    };
                    let k = i32::from(bytes[pc + 7] as i8);
                    let yes = match O::decode(bytes[pc + 6]) {
                        O::StrictEq | O::Eq => n == k,
                        O::LessThan => n < k,
                        O::LessThanOrEq => n <= k,
                        O::GreaterThan => n > k,
                        O::GreaterThanOrEq => n >= k,
                        _ => break Some(op),
                    };
                    pc = if yes == (bytes[pc + 8] != 0) {
                        target!()
                    } else {
                        pc + 9
                    };
                }
                O::JumpIfType => {
                    let src = reg!(5);
                    pc = if opcode::type_test(&stack[src], bytes[pc + 6]) {
                        target!()
                    } else {
                        pc + 7
                    };
                }
                _ => break Some(op),
            }
            left -= 1;
        };
        frame.pc = pc as u32;
        (pc, next, limit - left)
    }
}
