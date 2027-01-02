//! Execute runs of small operands that cannot reenter JS, suspend or
//! throw. Guarded frame transfers happen between single-frame runs.
//! The full handler sees the first instruction that did not run, including
//! a failed property guard or a wide operand. The limit ends at the next
//! interrupt poll. Traced and asynchronous execution stay single-step.
mod append;
mod reduction;

use super::{Constant, InlineCache, Opcode, Vm, opcode};
use crate::{
    Context, JsValue,
    builtins::{
        Array, function::OrdinaryFunction, map::ordered_map::OrderedMap,
        set::ordered_set::OrderedSet,
    },
    native_function::{BuiltinFastTag, NativeFunctionObject},
    object::shape::slot::SlotAttributes,
};

#[inline(always)]
pub(super) fn load(receiver: &JsValue, cache: &InlineCache, length: bool) -> Option<JsValue> {
    receiver.with_object(
        #[inline(always)]
        |obj| {
            let data = obj.try_borrow().ok()?;
            if length && obj.is_array() {
                return data.properties().storage.first().cloned();
            }
            if !obj.ordinary_name_lookup() {
                return None;
            }
            if let Some(slot) = cache.own_data(data.shape()) {
                return data.properties().storage.get(slot.index as usize).cloned();
            }
            // A missing property is common in feature and options checks.
            // Revalidate every link, including the null terminator.
            let (value, getter) = cache
                .read_prototype(data.shape())
                .or_else(|| cache.read_path(obj, data.shape()))?;
            (!getter).then_some(value)
        },
    )?
}

/// Specialize a proxy get only when the live trap is the validated leaf
/// `(target, key) => target[key]`. Both reads must be own data properties.
/// No JS can run between them, so even for a frozen target the result is
/// necessarily SameValue to its current value. Never cache the handler,
/// trap or target, since a write can replace any data value in place.
#[inline(never)]
fn forwarding_get(receiver: &JsValue, cache: &InlineCache) -> Option<(JsValue, u32)> {
    use crate::{builtins::proxy::Proxy, property::PropertyKey};
    receiver.with_object(|object| {
        let proxy = object.downcast_ref::<Proxy>()?;
        let (target, handler) = proxy.script_parts()?;
        if !target.is_ordinary() || !handler.is_ordinary() {
            return None;
        }
        let handler = handler.try_borrow().ok()?;
        let slot = handler
            .shape()
            .lookup(&PropertyKey::String(crate::js_string!("get")))?;
        if slot.attributes.is_accessor_descriptor() {
            return None;
        }
        let trap = handler.properties().storage.get(slot.index as usize)?;
        let steps = trap.with_object(|trap| {
            trap.downcast_ref::<OrdinaryFunction>()?
                .codeblock()
                .leaf
                .get()?
                .as_ref()?
                .forwarding_get()
        })??;
        let target = target.try_borrow().ok()?;
        let slot = if let Some(slot) = cache.own_data(target.shape()) {
            slot
        } else {
            let key = PropertyKey::from(cache.name.clone());
            if !matches!(key, PropertyKey::String(_)) {
                return None;
            }
            let slot = target.shape().lookup(&key)?;
            if slot.attributes.is_accessor_descriptor() {
                return None;
            }
            cache.set(target.shape(), slot);
            slot
        };
        Some((
            target
                .properties()
                .storage
                .get(slot.index as usize)?
                .clone(),
            steps,
        ))
    })?
}

/// The cache stamp is available only for an immutable layout with
/// a direct data property, or an extensible object with a cached
/// property-addition transition. A rejected store leaves the object alone.
#[inline(always)]
pub(super) fn store(receiver: &JsValue, value: &JsValue, cache: &InlineCache) -> bool {
    receiver.with_object(
        #[inline(always)]
        |obj| {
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
                && let Some(shape) = cache.append_shape::<false>(data.shape(), obj)
            {
                let props = data.properties_mut();
                props.shape = shape;
                props.storage.push(value.clone());
                return true;
            }
            false
        },
    ) == Some(true)
}

// Share numeric behavior with the ordinary opcode handlers. Coercions
// and all BigInt operations stay on the reentrant path.
#[inline(always)]
pub(super) fn binary(op: Opcode, a: &JsValue, b: &JsValue) -> Option<JsValue> {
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
fn number<T: opcode::Argument + Into<JsValue>>(bytes: &[u8], pc: usize) -> (JsValue, usize) {
    let (value, next) = T::decode(bytes, pc);
    (value.into(), next)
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

/// Only non-reentrant operations with the exact intrinsic and receiver
/// brand may complete here. A miss must leave both stack and object intact.
#[inline]
fn invoke_builtin(
    tag: BuiltinFastTag,
    this: &JsValue,
    args: &[JsValue],
    realm: &crate::realm::Realm,
) -> Option<JsValue> {
    use BuiltinFastTag as Tag;
    match (tag, args) {
        (
            Tag::StringIndexOf | Tag::StringIncludes | Tag::StringStartsWith | Tag::StringEndsWith,
            [probe] | [probe, _],
        ) => {
            // Primitive strings only. An object can run a match getter or
            // either conversion. Use UTF-16 positions even for lone surrogates.
            let string = this.as_string()?;
            let probe = probe.as_string()?;
            let len = string.len();
            let at = match args.get(1) {
                None => {
                    if tag == Tag::StringEndsWith {
                        len
                    } else {
                        0
                    }
                }
                Some(v) if v.is_undefined() => {
                    if tag == Tag::StringEndsWith {
                        len
                    } else {
                        0
                    }
                }
                Some(v) => (v.as_number()? as usize).min(len),
            };
            return Some(match tag {
                Tag::StringStartsWith => string
                    .as_str()
                    .get(at..)?
                    .starts_with(probe.as_str())
                    .into(),
                Tag::StringEndsWith => string.as_str().get(..at)?.ends_with(probe.as_str()).into(),
                Tag::StringIncludes => string.index_of(probe.as_str(), at).is_some().into(),
                _ => string
                    .index_of(probe.as_str(), at)
                    .map_or(-1, |n| n as i64)
                    .into(),
            });
        }
        (Tag::ArrayIsArray, [arg]) => {
            // Revoked and nested proxies must use the full abstract operation.
            return arg
                .with_object(|obj| {
                    (!obj.is::<crate::builtins::proxy::Proxy>()).then(|| obj.is_array().into())
                })
                .unwrap_or_else(|| Some(false.into()));
        }
        (Tag::ObjectIs, [x, y]) => return Some(JsValue::same_value(x, y).into()),
        (Tag::ObjectGetPrototypeOf, [arg]) => {
            return arg.with_object(|obj| {
                if !obj.ordinary_name_lookup() {
                    return None;
                }
                Some(
                    obj.try_borrow()
                        .ok()?
                        .shape()
                        .prototype()
                        .map_or_else(JsValue::null, JsValue::from),
                )
            })?;
        }
        (Tag::HasOwnProperty, [key]) => {
            let key = crate::property::PropertyKey::from(key.as_string()?);
            return this.with_object(|obj| {
                if !obj.is_ordinary() {
                    return None;
                }
                Some(
                    obj.try_borrow()
                        .ok()?
                        .properties()
                        .contains_key(&key)
                        .into(),
                )
            })?;
        }
        (Tag::ArrayPop, []) => return Array::pop_dense(this),
        (Tag::ArrayPush, [value]) => return opcode::push_indexed_dense(this, value, realm),
        (Tag::MapSet, [_, _])
        | (Tag::MapGet | Tag::MapHas | Tag::MapDelete | Tag::SetAdd | Tag::SetHas, [_]) => {}
        _ => return None,
    }
    let zero = JsValue::new(0);
    let key = &args[0];
    let key = if key.as_number().is_some_and(|n| n == 0.0) {
        &zero
    } else {
        key
    };
    this.with_object(|obj| match tag {
        Tag::MapGet => Some(
            obj.downcast_ref::<OrderedMap<JsValue>>()?
                .get(key)
                .cloned()
                .unwrap_or_default(),
        ),
        Tag::MapHas => Some(
            obj.downcast_ref::<OrderedMap<JsValue>>()?
                .contains_key(key)
                .into(),
        ),
        Tag::MapDelete => Some(
            obj.downcast_mut::<OrderedMap<JsValue>>()?
                .remove(key)
                .is_some()
                .into(),
        ),
        Tag::MapSet => {
            obj.downcast_mut::<OrderedMap<JsValue>>()?
                .insert(key.clone(), args[1].clone());
            Some(this.clone())
        }
        Tag::SetHas => Some(obj.downcast_ref::<OrderedSet>()?.contains(key).into()),
        Tag::SetAdd => {
            obj.downcast_mut::<OrderedSet>()?.add(key.clone());
            Some(this.clone())
        }
        _ => None,
    })?
}

#[inline]
pub(super) fn try_local_call(
    method: &JsValue,
    this: &JsValue,
    args: &[JsValue],
    realm: &crate::realm::Realm,
) -> Option<(JsValue, u32)> {
    method.with_object(|obj| {
        if let Some(func) = obj.downcast_ref::<OrdinaryFunction>() {
            let code = func.codeblock();
            let program = code.leaf.get()?.as_ref()?;
            let (value, cost) = program.evaluate_fast(code, func.realm(), args)?;
            return Some((value, cost + 1));
        }
        let tag = obj.downcast_ref::<NativeFunctionObject>()?.fast_tag;
        // Both call targets must still be the original native functions.
        // Only handle a pure, non-reentrant intrinsic behind call(). Do
        // not recursively unwrap calls, proxies or bound functions.
        if tag == BuiltinFastTag::FunctionCall
            && let [receiver, key] = args
        {
            let target = this.with_object(|function| {
                function
                    .downcast_ref::<NativeFunctionObject>()
                    .map(|f| f.fast_tag)
            })??;
            if target == BuiltinFastTag::HasOwnProperty {
                return invoke_builtin(target, receiver, std::slice::from_ref(key), realm)
                    .map(|v| (v, 2));
            }
            return None;
        }
        if tag == BuiltinFastTag::None
            && let [arg] = args
            && obj == &realm.intrinsics().constructors().number().constructor()
        {
            return arg.with_string(|s| (JsValue::from(s.to_number()), 1));
        }
        // Only primitive arguments on the exact realm intrinsic. Object
        // conversion and Symbol descriptive strings use full dispatch.
        if matches!(tag, BuiltinFastTag::None)
            && let [arg] = args
            && obj == &realm.intrinsics().constructors().string().constructor()
        {
            let string = if let Some(n) = arg.as_i32() {
                crate::JsString::from(n)
            } else if let Some(n) = arg.as_number() {
                crate::JsString::from(n)
            } else {
                arg.as_string()?
            };
            return Some((string.into(), 1));
        }
        invoke_builtin(tag, this, args, realm).map(|v| (v, 1))
    })?
}

impl Vm {
    /// Keep ordinary calls and returns inside the same interrupt budget.
    /// A frame change ends all loans of its code, registers and arguments.
    /// On a miss the caller still owns the uncharged instruction at pc.
    #[inline]
    pub(super) fn local_steps(
        &mut self,
        limit: u32,
        _host_data: &crate::HostDefined<dyn std::any::Any>,
    ) -> (usize, Option<Opcode>, u32) {
        let mut left = limit;
        loop {
            #[cfg(all(
                target_arch = "x86_64",
                target_os = "linux",
                target_pointer_width = "64",
                not(any(
                    feature = "jsvalue-enum",
                    feature = "trace",
                    feature = "fuzz",
                    feature = "native-backtrace",
                    miri
                ))
            ))]
            let native = super::jit::execute(self, left, _host_data);
            #[cfg(not(all(
                target_arch = "x86_64",
                target_os = "linux",
                target_pointer_width = "64",
                not(any(
                    feature = "jsvalue-enum",
                    feature = "trace",
                    feature = "fuzz",
                    feature = "native-backtrace",
                    miri
                ))
            )))]
            let native: Option<(usize, Option<Opcode>, u32)> = None;
            let (pc, next, charged) = native.unwrap_or_else(|| self.local_frame(left));
            left -= charged;
            #[cfg(not(feature = "native-backtrace"))]
            if left != 0 {
                let mut after = left - 1;
                let changed = match next {
                    Some(Opcode::Call) => {
                        let argc = self.frame().code_block.bytecode.bytes[pc + 1];
                        argc < 254
                            && opcode::enter_stacked_call(
                                self,
                                usize::from(argc),
                                (pc + 2) as u32,
                                &mut after,
                            )
                    }
                    Some(op @ (Opcode::SetAccumulator | Opcode::CheckReturn)) => {
                        opcode::transfer_return(self, pc, op == Opcode::SetAccumulator, &mut after)
                    }
                    _ => false,
                };
                if changed {
                    left = after;
                    continue;
                }
            }
            return (pc, next, limit - left);
        }
    }

    #[inline(never)]
    pub(super) fn local_frame(&mut self, limit: u32) -> (usize, Option<Opcode>, u32) {
        // Neither frame depth nor the journal changes during a local run.
        // Leave over-limit calls to the normal throwing handler.
        let can_call = !cfg!(any(
            feature = "trace",
            feature = "fuzz",
            feature = "native-backtrace"
        )) && self.journal.is_none()
            && (self.frames.len() - 1).saturating_add(self.host_call_depth)
                < self.runtime_limits.recursion_limit();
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
            // Check the bytecode extent once for a group of narrow
            // operands. Reject the entire group before reading a register.
            macro_rules! operands {
                ($count:literal) => {{
                    let Some(group) = bytes.get(pc + 1..pc + 1 + $count) else {
                        break Some(op);
                    };
                    let group: &[u8; $count] = group.try_into().expect("operand count");
                    if group.iter().any(|&v| v >= 254) {
                        break Some(op);
                    }
                    group.map(usize::from)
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
                O::StoreInt8 | O::StoreInt16 | O::StoreInt32 | O::StoreFloat | O::StoreDouble => {
                    // Only the destination is variable-width. Decode the
                    // immediate with the same reader as ordinary dispatch.
                    let dst = reg!(1);
                    let (value, next) = match op {
                        O::StoreInt8 => number::<i8>(bytes, pc + 2),
                        O::StoreInt16 => number::<i16>(bytes, pc + 2),
                        O::StoreInt32 => number::<i32>(bytes, pc + 2),
                        O::StoreFloat => number::<f32>(bytes, pc + 2),
                        _ => number::<f64>(bytes, pc + 2),
                    };
                    stack[dst] = value;
                    pc = next;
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
                    let [dst, obj, ic] = operands!(3);
                    let (dst, obj) = (rp + dst, rp + obj);
                    let cache = &code.ic[ic];
                    let v = if let Some(value) =
                        load(&stack[obj], cache, op == O::GetLengthProperty)
                    {
                        value
                    } else if can_call
                        && left > super::leaf::MAX_LEAF_STEPS
                        && stack.len().saturating_add(5) < self.runtime_limits.stack_size_limit()
                        && let Some((value, steps)) = forwarding_get(&stack[obj], cache)
                    {
                        left -= steps;
                        self.return_value = JsValue::undefined();
                        value
                    } else {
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
                    let [value, obj, ic] = operands!(3);
                    let (value, obj) = (rp + value, rp + obj);
                    if !store(&stack[obj], &stack[value], &code.ic[ic]) {
                        break Some(op);
                    }
                    pc += 4;
                }
                O::DefVar => {
                    let binding = &code.bindings[narrow!(1)];
                    frame.environments.put_value_if_uninitialized(
                        binding.scope(),
                        binding.binding_index(),
                        JsValue::undefined(),
                        frame.realm.environment(),
                    );
                    pc += 2;
                }
                O::GetLocator => {
                    let binding = &code.bindings[narrow!(1)];
                    if Context::frame_environment(frame, binding).is_none() {
                        break Some(op);
                    }
                    frame.binding_stack.push(binding.clone());
                    pc += 2;
                }
                O::SetNameByLocator => {
                    let src = reg!(1);
                    // The RHS may have run arbitrary JS after resolution.
                    // Keep the locator intact on every failed guard.
                    let Some(binding) = frame.binding_stack.last() else {
                        break Some(op);
                    };
                    let Some(env) = Context::frame_environment(frame, binding) else {
                        break Some(op);
                    };
                    let slot = binding.binding_index();
                    if env.get(slot).is_none() {
                        break Some(op);
                    }
                    env.set(slot, stack[src].clone());
                    frame.binding_stack.pop();
                    pc += 2;
                }
                O::SetName | O::DefInitVar => {
                    let [src, index] = operands!(2);
                    let locator = &code.bindings[index];
                    let Some(env) = Context::frame_environment(frame, locator) else {
                        break Some(op);
                    };
                    let slot = locator.binding_index();
                    if op == O::SetName && env.get(slot).is_none() {
                        break Some(op);
                    }
                    env.set(slot, stack[rp + src].clone());
                    pc += 3;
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
                O::IteratorNext
                    if can_call && stack.len() < self.runtime_limits.stack_size_limit() =>
                {
                    if frame
                        .iterators
                        .last_mut()
                        .and_then(|it| it.step_for_in())
                        .is_none()
                    {
                        break Some(op);
                    }
                    pc += 1;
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
                O::GetName | O::GetNameAndLocator => {
                    let (dst, index) = (reg!(1), narrow!(2));
                    let Some(value) = Context::frame_binding(frame, &code.bindings[index]) else {
                        break Some(op);
                    };
                    if op == O::GetNameAndLocator {
                        frame.binding_stack.push(code.bindings[index].clone());
                    }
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
                    if op == O::PushFromRegister
                        && left >= 3
                        && let Some(&[p1, b, p2, c]) = bytes.get(pc + 2..pc + 6)
                        && p1 == O::PushFromRegister as u8
                        && p2 == p1
                        && b < 254
                        && c < 254
                    {
                        let values = [
                            stack[src].clone(),
                            stack[rp + usize::from(b)].clone(),
                            stack[rp + usize::from(c)].clone(),
                        ];
                        stack.extend(values);
                        left -= 3;
                        pc += 6;
                        continue;
                    }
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
                    let [dst, key, _, obj] = operands!(4).map(|reg| rp + reg);
                    // Integral indices and own string data slots already have
                    // canonical keys. A hole can have an inherited getter.
                    let Some(v) = super::leaf::Program::read_index(&stack[obj], &stack[key]) else {
                        break Some(op);
                    };
                    stack[dst] = v;
                    pc += 5;
                }
                O::SetPropertyByValue => {
                    let [input, key, receiver, obj] = operands!(4).map(|reg| rp + reg);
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
                    let [dst, a, b] = operands!(3);
                    let (dst, a, b) = (rp + dst, &stack[rp + a], &stack[rp + b]);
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
                    let [dst, a, b] = operands!(3);
                    let (dst, a, b) = (rp + dst, &stack[rp + a], &stack[rp + b]);
                    let Some(value) = a.add_fast(b) else {
                        break Some(op);
                    };
                    stack[dst] = value;
                    pc += 4;
                }
                O::StoreNewArray => {
                    let dst = reg!(1);
                    stack[dst] = opcode::StoreNewArray::create(&frame.realm);
                    pc += 2;
                }
                O::CopyDataProperties => {
                    let [target, source] = operands!(2);
                    // The exclusion list starts with a fixed-width u32 length.
                    if bytes.get(pc + 3..pc + 7) != Some(&[0; 4][..])
                        || !opcode::CopyDataProperties::copy_record(
                            &stack[rp + target],
                            &stack[rp + source],
                        )
                    {
                        break Some(op);
                    }
                    pc += 7;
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
                    let prototype = frame
                        .realm
                        .intrinsics()
                        .constructors()
                        .object()
                        .prototype_ref();
                    let Some(obj) = layout.create_cached(prototype, stack, rp, &code.constants)
                    else {
                        break Some(op);
                    };
                    stack[dst] = obj.into();
                    pc += 3;
                }
                O::PrepareNamedCall => {
                    let (receiver, ic) = (reg!(1), narrow!(2));
                    let Some(method) = load(&stack[receiver], &code.ic[ic], false) else {
                        break Some(op);
                    };
                    let this = stack[receiver].clone();
                    stack.extend([this, method]);
                    pc += 3;
                }
                O::InvokeNamed | O::InvokeNamedArg | O::Call
                    if can_call
                        && left > super::leaf::MAX_LEAF_STEPS
                        && stack.len() < self.runtime_limits.stack_size_limit() =>
                {
                    let (result, cost) = if op == O::Call {
                        let argc = narrow!(1);
                        let Some(start) = stack.len().checked_sub(argc + 2) else {
                            break Some(op);
                        };
                        let [this, method, args @ ..] = &stack[start..] else {
                            unreachable!("call operands")
                        };
                        let Some(hit) = try_local_call(method, this, args, &frame.realm) else {
                            break Some(op);
                        };
                        stack.truncate(start);
                        pc += 2;
                        hit
                    } else {
                        let [receiver, ic] = operands!(2);
                        let this = &stack[rp + receiver];
                        let args = if op == O::InvokeNamedArg {
                            std::slice::from_ref(&stack[reg!(3)])
                        } else {
                            &[]
                        };
                        let Some(method) = load(this, &code.ic[ic], false) else {
                            break Some(op);
                        };
                        let Some(hit) = try_local_call(&method, this, args, &frame.realm) else {
                            break Some(op);
                        };
                        pc += 3 + args.len();
                        hit
                    };
                    left -= cost.min(left);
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
                    let [dst, a, b] = operands!(3);
                    let (dst, a, b) = (rp + dst, &stack[rp + a], &stack[rp + b]);
                    let Some(value) = binary(op, a, b) else {
                        break Some(op);
                    };
                    stack[dst] = value;
                    pc += 4;
                }
                O::IncrementLoopIteration => {
                    let loop_limit = self.runtime_limits.loop_iteration_limit();
                    if frame.loop_iteration_count > loop_limit {
                        break Some(op);
                    }
                    // Probe infrequently on ordinary loops and once on
                    // resuming a long reduction after an interrupt poll.
                    if left >= 32
                        && (frame.loop_iteration_count & 63 == 0 || limit - left < 32)
                        && let Some((cost, iterations)) = reduction::run(
                            frame,
                            pc,
                            left,
                            loop_limit,
                            can_call
                                && stack.len().saturating_add(5)
                                    < self.runtime_limits.stack_size_limit(),
                            &mut stack[rp..],
                        )
                    {
                        frame.loop_iteration_count =
                            frame.loop_iteration_count.wrapping_add(iterations);
                        left -= cost;
                        continue;
                    }
                    frame.loop_iteration_count = frame.loop_iteration_count.wrapping_add(1);
                    pc += 1;
                    // Consume the in-place integer update and comparison
                    // together. On overflow or coercion resume at Inc.
                    if left >= 3
                        && let Some(&[step, dst, src, cmp, a, b, c, d, lhs, rhs]) =
                            bytes.get(pc..pc + 10)
                        && step == O::Inc as u8
                        && dst == src
                        && src == lhs
                        && src < 254
                        && cmp == O::JumpIfNotLessThan as u8
                        && rhs < 254
                        && rhs != src
                        && let Some(n) = stack[rp + usize::from(src)]
                            .as_i32()
                            .and_then(|x| x.checked_add(1))
                        && let Some(end) = stack[rp + usize::from(rhs)].as_i32()
                    {
                        stack[rp + usize::from(dst)] = n.into();
                        pc = if n < end {
                            pc + 10
                        } else {
                            u32::from_le_bytes([a, b, c, d]) as usize
                        };
                        left -= 2;
                    }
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
                O::SwitchLiteral => {
                    let (src, index) = (reg!(1), narrow!(2));
                    let Constant::Cases(table) = &code.constants[index] else {
                        break Some(op);
                    };
                    pc = table.target(&stack[src]) as usize;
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

#[cfg(test)]
mod tests;
