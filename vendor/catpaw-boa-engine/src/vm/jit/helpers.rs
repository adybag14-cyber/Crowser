//! Leaf callouts. Const specialization removes opcode dispatch. The
//! packed operands are validated by the emitter, never read from JS.
//! Failure (zero) always leaves the instruction restartable.
use super::direct::Run;
use crate::{
    Context, JsString, JsValue,
    vm::{Constant, Opcode as O, Vm, leaf, local, opcode},
};

pub(super) type Helper = extern "C" fn(&mut Run<'_>, u64, u32) -> usize;

/// The emitter has proven these are distinct VM registers. Neither
/// cloning a handle nor releasing its previous owner can grow the stack.
pub(super) extern "C" fn assign(dst: &mut JsValue, src: &JsValue) {
    *dst = src.clone();
}

#[inline]
fn run<const OP: u8>(run: &mut Run<'_>, operands: u64, pc: u32) -> Option<usize> {
    let op = O::decode(OP);
    let probe_room = op == O::PrepareNamedCall && run.room() && run.len < run.limit;
    if op == O::IteratorNext
        && (!run.room() || run.vm.stack.stack.len() >= run.vm.runtime_limits.stack_size_limit())
    {
        return None;
    }
    let vm = &mut *run.vm;
    let frame = vm.frames.last_mut()?;
    let stack = &mut vm.stack.stack;
    if let Some(top) = run.stack.last_mut()
        && matches!(op, O::PutLexicalValue | O::DefVar | O::DefInitVar)
    {
        let scope = top.scope.as_mut()?;
        let [a, b, ..] = operands.to_le_bytes().map(usize::from);
        let rp = top.rp as usize;
        let binding = &top.code.bindings[if op == O::DefVar { a } else { b }];
        let global = frame.realm.environment();
        match op {
            O::PutLexicalValue => scope.put_lexical_value(
                binding.scope(),
                binding.binding_index(),
                stack[rp + a].clone(),
                global,
            ),
            O::DefVar => scope.put_value_if_uninitialized(
                binding.scope(),
                binding.binding_index(),
                JsValue::undefined(),
                global,
            ),
            _ => Context::resolve_environment(scope, global, binding)?
                .set(binding.binding_index(), stack[rp + a].clone()),
        }
        return Some(stack.as_mut_ptr().wrapping_add(rp).addr());
    }
    if let Some(top) = run.stack.last_mut()
        && matches!(
            op,
            O::GetName
                | O::GetNameOrUndefined
                | O::GetNameAndLocator
                | O::GetLocator
                | O::SetNameByLocator
                | O::SetName
                | O::PushBinding
        )
        && !(op == O::GetNameOrUndefined
            && top.code.bindings[operands.to_le_bytes()[1] as usize].is_global())
    {
        let [a, b, ..] = operands.to_le_bytes().map(usize::from);
        let rp = top.rp as usize;
        let save = matches!(op, O::GetNameAndLocator | O::GetLocator);
        if save && top.locator != 0 {
            return None;
        }
        let index = match op {
            O::PushBinding | O::GetLocator => a,
            O::SetNameByLocator => top.locator.checked_sub(1)? as usize,
            _ => b,
        };
        let locator = &top.code.bindings[index];
        let value = stack[top.fp as usize + 1].with_object(|obj| {
            let fun = obj.downcast_ref::<crate::builtins::function::OrdinaryFunction>()?;
            let env = Context::resolve_environment(
                top.scope.as_deref().unwrap_or(&fun.environments),
                frame.realm.environment(),
                locator,
            )?;
            let slot = locator.binding_index();
            if op == O::GetLocator {
                return Some(JsValue::undefined());
            }
            let value = env.get(slot)?;
            if matches!(op, O::SetName | O::SetNameByLocator) {
                env.set(slot, stack[rp + a].clone());
            }
            Some(value)
        })??;
        if save {
            top.locator = index as u32 + 1;
        }
        match op {
            O::GetName | O::GetNameOrUndefined | O::GetNameAndLocator => stack[rp + a] = value,
            O::PushBinding => {
                if b != 0 {
                    stack.push(JsValue::undefined());
                }
                stack.push(value);
            }
            O::SetNameByLocator => top.locator = 0,
            _ => {}
        }
        return Some(stack.as_mut_ptr().wrapping_add(rp).addr());
    }
    let (code, rp, fp, construct, cached_this) = if let Some(a) = run.stack.last() {
        // These operations need the actual frame's environment or locator
        // stack. On a miss, leave the instruction uncharged and materialize.
        if matches!(
            op,
            O::DefInitVar | O::DefVar | O::PutLexicalValue | O::PushBinding
        ) {
            return None;
        }
        (
            &a.code,
            a.rp as usize,
            a.fp as usize,
            false,
            !a.code.this_mode.is_lexical(),
        )
    } else {
        frame.pc = pc;
        (
            &frame.code_block,
            frame.rp as usize,
            frame.this_index(),
            frame.construct(),
            frame.has_this_value_cached(),
        )
    };
    let [a, b, c, d, e, ..] = operands.to_le_bytes().map(usize::from);
    let (x, y, z) = (rp + a, rp + b, rp + c);
    match op {
        O::CreateForInIterator
        | O::IteratorNext
        | O::IteratorDone
        | O::IteratorValue
        | O::IteratorReturn => {
            use crate::builtins::iterable::IteratorRecord;
            let (iterators, current) = match run.stack.last_mut() {
                Some(a) => (&mut a.iterators, &a.code),
                None => (&mut frame.iterators, &frame.code_block),
            };
            match op {
                O::CreateForInIterator => {
                    let object = stack[x].as_object()?;
                    if iterators.capacity() == 0 {
                        *iterators = std::mem::take(&mut run.spare);
                    }
                    let mut record = IteratorRecord::for_in(object);
                    if let Some(site) = (operands >> 8).checked_sub(1)
                        && let Some(cache) = compiled(current)?.enumerations.get(site as usize)
                    {
                        cache.borrow_mut().prepare(&mut record);
                    }
                    iterators.push(record)
                }
                O::IteratorNext => iterators
                    .last_mut()?
                    .step_local(&frame.realm, run.host_data)?,
                O::IteratorDone => stack[x] = iterators.last()?.done().into(),
                O::IteratorValue => stack[x] = iterators.last()?.direct_value()?.clone(),
                _ => {
                    if let Some(it) = iterators.last()
                        && !it.done()
                        && !it.is_for_in()
                    {
                        return None;
                    }
                    iterators.pop();
                    if iterators.is_empty() {
                        run.spare = std::mem::take(iterators);
                    }
                    stack[y] = false.into();
                }
            }
        }
        O::CreateUnmappedArgumentsObject
        | O::CreateMappedArgumentsObject
        | O::RealizeMappedArguments
            if !construct =>
        {
            use crate::builtins::function::arguments::{MappedArguments, UnmappedArguments};
            let args = if run.stack.is_empty() {
                frame.arguments_range()
            } else {
                fp + 2..rp
            };
            let obj = if op != O::CreateUnmappedArgumentsObject {
                let env = match run.stack.last() {
                    None => &frame.environments,
                    Some(a) => a.scope.as_deref()?,
                }
                .current_declarative_ref(frame.realm.environment())?;
                // A nested lexical environment must not become the
                // owner of aliased formal parameters.
                if op == O::RealizeMappedArguments
                    && (!env.is_function() || !code.has_function_scope())
                {
                    return None;
                }
                MappedArguments::new(
                    &stack[fp + 1].as_object()?,
                    &code.mapped_arguments_binding_indices,
                    &stack[args],
                    env,
                    &frame.realm,
                )
            } else {
                UnmappedArguments::new(&stack[args], &frame.realm)
            };
            stack[x] = obj.into();
        }
        O::DefVar => {
            let binding = &code.bindings[a];
            frame.environments.put_value_if_uninitialized(
                binding.scope(),
                binding.binding_index(),
                JsValue::undefined(),
                frame.realm.environment(),
            );
        }
        O::SetRegisterFromAccumulator => stack[x] = vm.return_value.clone(),
        O::SetAccumulator => vm.return_value = stack[x].clone(),
        O::PushValueToArray => {
            opcode::push_indexed_dense(&stack[y], &stack[x], &frame.realm)?;
        }
        O::SwitchLiteral => {
            let Constant::Cases(table) = &code.constants[b] else {
                return None;
            };
            let target = table.target(&stack[x]);
            let program = compiled(code)?;
            let label = *program.entries.get(target as usize)? & !super::EXIT;
            return (label != 0).then(|| program.code.address(label).addr());
        }
        O::StoreLiteral => {
            stack[x] = match &code.constants[b] {
                Constant::String(s) => s.clone().into(),
                Constant::BigInt(v) => v.clone().into(),
                _ => return None,
            }
        }
        O::This if cached_this => stack[x] = stack[fp].clone(),
        O::GetArgument | O::GetArgumentPair if !construct => {
            let args = if run.stack.is_empty() {
                frame.arguments_range()
            } else {
                fp + 2..rp
            };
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
                if run.stack.is_empty() {
                    frame.arguments_range()
                } else {
                    fp + 2..rp
                },
                construct,
                a,
                b,
                c as u8,
            );
            if op == O::GetArgumentDefaults {
                opcode::GetArgumentDefaults::apply(&mut stack[y..y + c], (operands >> 24) as u32);
            }
        }
        O::GetPrivateField => {
            use crate::object::PrivateElement;
            let name = code.constant_string(c);
            let name = if let Some(top) = run.stack.last() {
                stack[fp + 1].with_object(|obj| {
                    let fun = obj.downcast_ref::<crate::builtins::function::OrdinaryFunction>()?;
                    top.scope
                        .as_deref()
                        .unwrap_or(&fun.environments)
                        .resolve_private_identifier(name)
                })??
            } else {
                frame.environments.resolve_private_identifier(name)?
            };
            stack[x] = match &stack[y]
                .as_object()?
                .private_element_find(&name, true, true)?
            {
                PrivateElement::Field(v) => v.clone(),
                PrivateElement::Method(f) => f.clone().into(),
                PrivateElement::Accessor { .. } => return None,
            };
        }
        O::ArgumentsLength if stack[y].is_undefined() => {
            let argc = if run.stack.is_empty() {
                frame.argument_count
            } else {
                u32::try_from(rp - fp - 2).ok()?
            };
            stack[x] = argc.into();
        }
        O::GetLengthProperty if stack[y].is_string() => {
            stack[x] = stack[y].with_string(|s| JsValue::from(s.len() as u32))?;
        }
        O::GetPropertyByName | O::GetLengthProperty | O::ArgumentsLength => {
            let ic = &code.ic[c];
            let base = &stack[y];
            let value = local::load(base, ic, op == O::GetLengthProperty).or_else(|| {
                if base.is_string() {
                    // Primitive string indices and length have exotic own semantics.
                    let key = crate::property::PropertyKey::from(ic.name.clone());
                    if !matches!(key, crate::property::PropertyKey::String(_))
                        || ic.name == boa_string::StaticJsStrings::LENGTH
                    {
                        return None;
                    }
                    let proto = frame
                        .realm
                        .intrinsics()
                        .constructors()
                        .string()
                        .prototype_ref();
                    return read_data(frame.realm.global_object(), proto, &key, false);
                }
                let receiver = base.as_object()?;
                let key = crate::property::PropertyKey::from(ic.name.clone());
                let global = frame.realm.global_object();
                lookup_data(global, &receiver, &key, false, Some(ic))
            })?;
            // The interpreter may have warmed the prototype path before
            // this site became hot. Learn misses from either lookup path.
            if value.is_undefined()
                && op == O::GetPropertyByName
                && let Some(receiver) = base.as_object()
                && let Some(miss) = compiled(code)?.missing.get(c)
            {
                miss.remember(
                    frame.realm.global_object(),
                    &receiver,
                    &ic.name.clone().into(),
                );
            }
            stack[x] = value;
        }
        O::DefineOwnPropertyByName => {
            code.ic[c].define_data(&stack[x], &stack[y]).then_some(())?;
        }
        O::SetPropertyByName => {
            (local::store(&stack[y], &stack[x], &code.ic[c])
                || store_key(
                    frame.realm.global_object(),
                    &stack[y],
                    &code.ic[c].name.clone().into(),
                    &stack[x],
                    None,
                ))
            .then_some(())?;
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
            let base = &stack[rp + d];
            stack[x] = opcode::read_indexed(base, &stack[y]).or_else(|| {
                let key = data_key(&stack[y])?;
                if op == O::GetPropertyByValuePush
                    && matches!(key, crate::property::PropertyKey::Index(_))
                {
                    return None;
                }
                let obj = base.as_object()?;
                if !matches!(key, crate::property::PropertyKey::Index(_)) && obj.is_ordinary() {
                    let data = obj.try_borrow().ok()?;
                    if let Some(slot) = data.shape().lookup(&key) {
                        if slot.attributes.is_accessor_descriptor() {
                            return None;
                        }
                        let layout = data.shape().shared_layout_id();
                        if layout != 0 {
                            compiled(code)?
                                .keys
                                .get((operands >> 32) as usize)?
                                .borrow_mut()
                                .record(super::KeySlot {
                                    key: stack[y].clone(),
                                    layout,
                                    index: slot.index,
                                });
                        }
                        return data.properties().storage.get(slot.index as usize).cloned();
                    }
                }
                read_data(frame.realm.global_object(), &obj, &key, false)
            })?;
        }
        O::In => {
            stack[x] = read_data(
                frame.realm.global_object(),
                &stack[z].as_object()?,
                &data_key(&stack[y])?,
                true,
            )?;
        }
        O::CopyDataProperties => {
            opcode::CopyDataProperties::copy_record(&stack[x], &stack[y]).then_some(())?;
        }
        O::SetPropertyByValue if c == d => {
            (opcode::write_indexed(&stack[z], &stack[y], &stack[x])
                || store_key(
                    frame.realm.global_object(),
                    &stack[z],
                    &stack[y],
                    &stack[x],
                    compiled(code)?.keys.get((operands >> 32) as usize),
                )
                || opcode::append_indexed_dense(&stack[z], &stack[y], &stack[x], &frame.realm))
            .then_some(())?;
        }
        O::GetNameGlobal | O::GetNameOrUndefined if code.bindings[b].is_global() => {
            let realm = &frame.realm;
            let clean = |envs: &crate::environments::EnvironmentStack| {
                envs.current_declarative_ref(realm.environment())
                    .is_some_and(|env| !env.with() && !env.poisoned())
            };
            let valid = if run.stack.is_empty() {
                clean(&frame.environments)
            } else if let Some(scope) = run.stack.last()?.scope.as_deref() {
                clean(scope)
            } else {
                stack[fp + 1].with_object(|obj| {
                    obj.downcast_ref::<crate::builtins::function::OrdinaryFunction>()
                        .is_some_and(|fun| clean(&fun.environments))
                })?
            };
            let global = realm.global_object();
            if !valid || !global.ordinary_name_lookup() {
                return None;
            }
            if op == O::GetNameOrUndefined {
                stack[x] = read_data(
                    frame.realm.global_object(),
                    global,
                    &crate::property::PropertyKey::from(code.bindings[b].name().clone()),
                    false,
                )?;
                return Some(stack.as_mut_ptr().wrapping_add(rp).addr());
            }
            let object = global.try_borrow().ok()?;
            let (_, slot) = code.ic[c].get(object.shape())?;
            if slot.attributes.is_accessor_descriptor()
                || slot
                    .attributes
                    .contains(crate::object::shape::slot::SlotAttributes::PROTOTYPE)
                || object.pending_intrinsic
            {
                return None;
            }
            // Unique globals mutate in place. Their layout stamp is
            // cleared on every structural change, including deletion.
            if let Some(cache) = compiled(code)?.globals.get(c) {
                cache.set(u64::from(object.shape().layout_id()) | (u64::from(slot.index) << 32));
            }
            stack[x] = object
                .properties()
                .storage
                .get(slot.index as usize)?
                .clone();
        }
        O::GetName | O::GetNameOrUndefined | O::GetNameAndLocator => {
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
            let method = local::load(&stack[x], &code.ic[b], false).or_else(|| {
                if stack[x].is_string() {
                    return string_method(&frame.realm, &code.ic[b].name);
                }
                let obj = stack[x].as_object()?;
                let key = crate::property::PropertyKey::from(code.ic[b].name.clone());
                if probe_room
                    && matches!(key, crate::property::PropertyKey::String(_))
                    && let Some(Some(value)) = crate::builtins::proxy::Proxy::probe(
                        &obj,
                        &key,
                        &frame.realm,
                        run.host_data,
                    )
                {
                    return Some(value);
                }
                lookup_data(
                    frame.realm.global_object(),
                    &obj,
                    &key,
                    false,
                    Some(&code.ic[b]),
                )
            })?;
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
            if let Some(mut s) = super::STATS.get() {
                s.records += 1;
                super::STATS.set(Some(s));
            }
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
        O::JumpIfProperty => {
            let ic = &code.ic[b];
            let object = &stack[x];
            let global = frame.realm.global_object();
            let value = local::load(object, ic, false).or_else(|| {
                lookup_data(
                    global,
                    &object.as_object()?,
                    &ic.name.clone().into(),
                    false,
                    Some(ic),
                )
            })?;
            if value.is_undefined()
                && let Some(receiver) = object.as_object()
                && let Some(miss) = compiled(code)?.missing.get(b)
            {
                miss.remember(global, &receiver, &ic.name.clone().into());
            }
            return Some(1 + usize::from(value.to_boolean() == (c != 0)));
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

fn data_key(key: &JsValue) -> Option<crate::property::PropertyKey> {
    use crate::property::PropertyKey;
    if let Some(s) = key.as_symbol() {
        return Some(PropertyKey::Symbol(s));
    }
    if let Some(i) = key.as_i32()
        && i >= 0
    {
        return Some(PropertyKey::from(i));
    }
    Some(PropertyKey::from(key.as_string()?))
}

// Walk only objects with ordinary HasProperty/Get. An existence check
// need not invoke accessors. A read must leave them to full dispatch.
fn string_method(realm: &crate::realm::Realm, name: &JsString) -> Option<JsValue> {
    let key = crate::property::PropertyKey::from(name.clone());
    if !matches!(key, crate::property::PropertyKey::String(_))
        || name == &boa_string::StaticJsStrings::LENGTH
    {
        return None;
    }
    read_data(
        realm.global_object(),
        realm.intrinsics().constructors().string().prototype_ref(),
        &key,
        false,
    )
}

fn read_data(
    global: &crate::JsObject,
    base: &crate::JsObject,
    key: &crate::property::PropertyKey,
    has: bool,
) -> Option<JsValue> {
    lookup_data(global, base, key, has, None)
}

fn lookup_data(
    global: &crate::JsObject,
    base: &crate::JsObject,
    key: &crate::property::PropertyKey,
    has: bool,
    cache: Option<&crate::vm::InlineCache>,
) -> Option<JsValue> {
    use crate::property::PropertyKey;
    let mut parent;
    let mut obj = base;
    for depth in 0..8 {
        let named = !matches!(key, PropertyKey::Index(_));
        if !(obj.is_ordinary()
            || obj.is_array()
            || (named
                && (obj.is::<JsString>()
                    || obj.is::<crate::builtins::function::arguments::MappedArguments>()
                    || (!has && obj.ordinary_name_lookup()))))
        {
            return None;
        }
        let data = obj.try_borrow().ok()?;
        if data.pending_intrinsic {
            return None;
        }
        let props = data.properties();
        if let PropertyKey::Index(index) = key {
            if props.contains_key(key) {
                return if has {
                    Some(true.into())
                } else {
                    props.get_dense_property(index.get())
                };
            }
        } else if let Some(slot) = data.shape().lookup(key) {
            if has {
                return Some(true.into());
            }
            if slot.attributes.is_accessor_descriptor() {
                return None;
            }
            // Keep populating the shared-layout PIC when a cold miss
            // completes here rather than going through the interpreter.
            if depth == 0
                && let Some(ic) = cache
                && data.shape().shared_layout_id() != 0
                && obj.ordinary_name_lookup()
            {
                ic.set(data.shape(), slot);
            }
            return props.storage.get(slot.index as usize).cloned();
        }
        // A missing string on the global object can invoke
        // HostHooks::resolve_lazy_global before prototype lookup.
        if matches!(key, PropertyKey::String(_)) && crate::JsObject::equals(obj, global) {
            return None;
        }
        let Some(next) = data.shape().prototype() else {
            return Some(if has {
                false.into()
            } else {
                JsValue::undefined()
            });
        };
        drop(data);
        parent = next;
        obj = &parent;
    }
    None
}

// Symbols and non-index strings are already canonical. Only write a
// writable own data property, leaving conversions and inherited setters
// to the ordinary [[Set]] implementation.
fn store_key(
    global: &crate::JsObject,
    receiver: &JsValue,
    key: &JsValue,
    value: &JsValue,
    feedback: Option<&std::cell::RefCell<super::KeyCache>>,
) -> bool {
    use crate::{
        object::{
            PROTOTYPE_EPOCH,
            shape::{shared_shape::TransitionKey, slot::SlotAttributes},
        },
        property::PropertyKey,
    };
    let raw = key;
    let key = if let Some(s) = key.as_symbol() {
        PropertyKey::Symbol(s)
    } else if let Some(s) = key.as_string() {
        let k = PropertyKey::from(s);
        if !matches!(k, PropertyKey::String(_)) {
            return false;
        }
        k
    } else {
        return false;
    };
    receiver.with_object(|obj| {
        if !obj.is_ordinary() {
            return None;
        }
        let mut data = obj.try_borrow_mut().ok()?;
        if data.pending_intrinsic {
            return None;
        }
        // This site accepts only ordinary writes of non-indexed keys.
        // Keep the shape transition in the normal weak transition table.
        // A hit proves a writable own slot, or an absent name for which
        // all inherited descriptors permitted creation at this epoch.
        let layout = data.shape().shared_layout_id();
        let feedback = feedback.filter(|_| layout != 0);
        const APPEND: u32 = u32::MAX;
        let epoch = PROTOTYPE_EPOCH.get();
        if let Some(cache) = feedback {
            let cache = cache.borrow();
            if let Some(entry) = cache
                .entries
                .iter()
                .find(|e| e.layout == layout && e.key.strict_equals(raw))
            {
                if entry.index != APPEND {
                    *data
                        .properties_mut()
                        .storage
                        .get_mut(entry.index as usize)? = value.clone();
                    return Some(());
                }
                if cache.epoch == epoch
                    && epoch != u64::MAX
                    && data.extensible
                    && !crate::JsObject::equals(obj, global)
                {
                    let shape = data.shape().insert_property_transition(TransitionKey {
                        property_key: key,
                        attributes: SlotAttributes::WRITABLE
                            | SlotAttributes::ENUMERABLE
                            | SlotAttributes::CONFIGURABLE,
                    });
                    let properties = data.properties_mut();
                    properties.shape = shape;
                    properties.storage.push(value.clone());
                    return Some(());
                }
            }
        }
        let remember = |index| {
            if let Some(cache) = feedback {
                let mut cache = cache.borrow_mut();
                if index == APPEND && cache.epoch != epoch {
                    // Older addition guards can never inherit this stamp.
                    for slot in &mut cache.entries {
                        if slot.index == APPEND {
                            slot.layout = 0;
                        }
                    }
                    cache.epoch = epoch;
                }
                cache.record(super::KeySlot {
                    key: raw.clone(),
                    layout,
                    index,
                });
            }
        };
        let Some(slot) = data.shape().lookup(&key) else {
            if !data.extensible || crate::JsObject::equals(obj, global) {
                return None;
            }
            // OrdinarySet can append only if inherited properties permit
            // it. In particular, never shadow an inherited setter.
            let mut parent = data.shape().prototype();
            for _ in 0..8 {
                let Some(proto) = parent else {
                    remember(APPEND);
                    data.properties_mut().insert(
                        &key,
                        crate::property::PropertyDescriptor::builder()
                            .value(value.clone())
                            .writable(true)
                            .enumerable(true)
                            .configurable(true)
                            .build(),
                    );
                    return Some(());
                };
                if !proto.is_ordinary() || crate::JsObject::equals(&proto, global) {
                    return None;
                }
                let p = proto.try_borrow().ok()?;
                if p.pending_intrinsic {
                    return None;
                }
                if feedback.is_some() {
                    p.watched.set(true);
                }
                if let Some(slot) = p.shape().lookup(&key) {
                    if slot.attributes.is_accessor_descriptor()
                        || !slot.attributes.contains(SlotAttributes::WRITABLE)
                    {
                        return None;
                    }
                    parent = None;
                } else {
                    parent = p.shape().prototype();
                }
            }
            return None;
        };
        if !slot.attributes.contains(SlotAttributes::WRITABLE)
            || slot.attributes.is_accessor_descriptor()
        {
            return None;
        }
        remember(slot.index);
        *data.properties_mut().storage.get_mut(slot.index as usize)? = value.clone();
        Some(())
    }) == Some(Some(()))
}

pub(super) extern "C" fn step<const OP: u8>(vm: &mut Run<'_>, operands: u64, pc: u32) -> usize {
    if super::STATS.get().is_some() {
        super::STEPS.with(|v| v[OP as usize].set(v[OP as usize].get() + 1));
    }
    vm.publish();
    let result = run::<OP>(vm, operands, pc).unwrap_or(0);
    vm.refresh_values();
    result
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

pub(super) fn compiled(code: &crate::vm::CodeBlock) -> Option<&super::Program> {
    code.native.compiled.get()?.as_ref()
}

#[repr(C)]
pub(super) struct Bases {
    regs: *mut JsValue,
    env: super::Env,
}

// Block scopes must update the environment register as well as the
// owning chain. Restrict this path to frames that own a mutable chain.
pub(super) extern "C" fn scope(run: &mut Run<'_>, index: u32) -> Bases {
    run.publish();
    let frame = run.vm.frames.last_mut().expect("native frame");
    let (envs, code) = if let Some(a) = run.stack.last_mut() {
        let Some(scopes) = a.scope.as_mut() else {
            return Bases {
                regs: std::ptr::null_mut(),
                env: std::ptr::null(),
            };
        };
        (&mut **scopes, &a.code)
    } else {
        (&mut frame.environments, &frame.code_block)
    };
    if index == u32::MAX {
        envs.pop();
    } else {
        let scope = code.constant_scope(index as usize);
        envs.push_lexical(scope.num_bindings_non_local(), frame.realm.environment());
    }
    let env = super::outer(envs);
    if let Some(a) = run.stack.last_mut() {
        a.env = env;
    }
    Bases {
        regs: run.base,
        env,
    }
}

fn resume(vm: &mut Vm, left: u32, base: &mut std::mem::MaybeUninit<Bases>) -> Transfer {
    let frame = vm.frames.last().expect("transferred frame");
    let program = compiled(&frame.code_block).expect("verified compiled target");
    let offset = program.entries[frame.pc as usize] & !super::EXIT;
    assert_ne!(offset, 0, "VM must transfer to an instruction boundary");
    let rp = frame.rp as usize;
    let count = frame.code_block.register_count as usize;
    base.write(Bases {
        regs: vm.stack.stack[rp..rp + count].as_mut_ptr(),
        env: super::environment(frame),
    });
    if let Some(mut s) = super::STATS.get() {
        s.transfers += 1;
        super::STATS.set(Some(s));
    }
    Transfer {
        fuel: u64::from(left) | (u64::from(super::leaf_room(vm)) << 32),
        next: program.code.address(offset),
    }
}

/// Return by jumping to the caller's mapping. A fully materialized caller
/// retains Boa's normal checked return path.
pub(super) extern "C" fn leave(
    run: &mut Run<'_>,
    acc: u32,
    left: u32,
    pc: u32,
    base: &mut std::mem::MaybeUninit<Bases>,
) -> Transfer {
    run.publish();
    let result = leave_inner(run, acc, left, pc, base);
    run.refresh();
    result
}

#[inline]
fn leave_inner(
    run: &mut Run<'_>,
    acc: u32,
    left: u32,
    pc: u32,
    base: &mut std::mem::MaybeUninit<Bases>,
) -> Transfer {
    if !run.stack.is_empty() {
        return direct_return(run, acc != 0, left, pc as usize, base).unwrap_or(MISS);
    }
    let vm = &mut *run.vm;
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

/// The callee's argument slots and registers are contiguous. A result
/// can replace the receiver without growing the operand stack.
fn direct_return(
    run: &mut Run<'_>,
    acc: bool,
    left: u32,
    pc: usize,
    base: &mut std::mem::MaybeUninit<Bases>,
) -> Option<Transfer> {
    let a = run.stack.last()?;
    if a.native != 0 {
        return None;
    }
    let caller_pc = a.caller_pc;
    let bytes = &a.code.bytecode.bytes;
    let check = pc + if acc { 2 } else { 0 };
    let cost = if acc { 3 } else { 2 };
    if left < cost || bytes.get(check..check + 2)? != [O::CheckReturn as u8, O::Return as u8] {
        return None;
    }
    let vm = &mut *run.vm;
    let result = if acc {
        let r = bytes[pc + 1];
        if r >= 254 {
            return None;
        }
        vm.return_value = JsValue::undefined();
        std::mem::take(&mut vm.stack.stack[a.rp as usize + r as usize])
    } else {
        vm.take_return_value()
    };
    vm.stack.stack.truncate(a.fp as usize);
    run.stack.pop();
    let frame = vm.frames.last().expect("native frame");
    let (code, rp, pc, env) = if let Some(parent) = run.stack.last() {
        (&parent.code, parent.rp as usize, caller_pc, parent.env)
    } else {
        (
            &frame.code_block,
            frame.rp as usize,
            caller_pc,
            super::environment(frame),
        )
    };
    let mut left = left - cost;
    let mut next = pc as usize;
    let bytes = &code.bytecode.bytes;
    let program = compiled(code).expect("native caller");
    match bytes.get(next..) {
        Some([pop, dst, ..]) if left != 0 && *pop == O::PopIntoRegister as u8 && *dst < 254 => {
            vm.stack.stack[rp + usize::from(*dst)] = result;
            next += 2;
            left -= 1;
        }
        Some([pop, ..]) if left != 0 && *pop == O::Pop as u8 => {
            next += 1;
            left -= 1;
        }
        _ => vm.stack.stack.push(result),
    }
    let target = program.code.address(program.entries[next] & !super::EXIT);
    Some(transfer(run, left, rp, env, target, base))
}

fn transfer(
    run: &mut Run<'_>,
    left: u32,
    rp: usize,
    env: super::Env,
    target: *const u8,
    base: &mut std::mem::MaybeUninit<Bases>,
) -> Transfer {
    let room = run.room()
        && run.vm.stack.stack.len().saturating_add(4) < run.vm.runtime_limits.stack_size_limit();
    base.write(Bases {
        regs: run.vm.stack.stack[rp..].as_mut_ptr(),
        env,
    });
    Transfer {
        fuel: u64::from(left) | (u64::from(room) << 32),
        next: target,
    }
}

/// New pushes new.target before the usual limit checks. Keep that extra
/// slot in the budget even though a hit never pushes it.
pub(super) extern "C" fn construct(run: &mut Run<'_>, argc: u32, left: u32) -> u32 {
    run.publish();
    let result = construct_inner(run, argc, left);
    run.refresh_values();
    result
}

#[inline]
fn construct_inner(run: &mut Run<'_>, argc: u32, left: u32) -> u32 {
    use crate::{
        builtins::{Array, function::OrdinaryFunction},
        object::PROTOTYPE,
        property::PropertyKey,
    };
    if !run.room()
        || run.vm.stack.stack.len().saturating_add(1) >= run.vm.runtime_limits.stack_size_limit()
    {
        return 0;
    }
    let vm = &mut *run.vm;
    let frame = vm.frames.last().expect("running frame");
    let stack = &mut vm.stack.stack;
    let Some(fp) = stack.len().checked_sub(argc as usize + 2) else {
        return 0;
    };
    let end = run.stack.last().map_or_else(
        || frame.rp + frame.code_block.register_count,
        |a| a.rp + a.code.register_count,
    );
    if fp < end as usize {
        return 0;
    }
    let Some((result, fuel)) = stack[fp + 1]
        .with_object(|ctor| {
            let args = &stack[fp + 2..];
            if let [len] = args
                && let Some(n) = len.as_i32()
                && n >= 0
                && ctor
                    == &frame
                        .realm
                        .intrinsics()
                        .constructors()
                        .array()
                        .constructor()
            {
                let array = frame
                    .realm
                    .intrinsics()
                    .templates()
                    .array()
                    .create(Array, [JsValue::new(n)]);
                return Some((array.into(), left - 1));
            }
            if !ctor.is_constructor() {
                return None;
            }
            let (code, prototype) = {
                let fun = ctor.downcast_ref::<OrdinaryFunction>()?;
                if fun.realm != frame.realm || fun.has_instance_elements() {
                    return None;
                }
                let code = fun.code.clone();
                code.initializers.get()?.as_ref()?;
                let data = ctor.try_borrow().ok()?;
                let slot = data.shape().lookup(&PropertyKey::String(PROTOTYPE))?;
                if slot.attributes.is_accessor_descriptor() {
                    return None;
                }
                let proto = data
                    .properties()
                    .storage
                    .get(slot.index as usize)?
                    .as_object()?;
                (code, proto)
            };
            code.initializers
                .get()?
                .as_ref()?
                .cached_instance(&code, &prototype, args, left - 1)
        })
        .flatten()
    else {
        return 0;
    };
    stack.truncate(fp);
    stack.push(result);
    vm.return_value = JsValue::undefined();
    if let Some(mut s) = super::STATS.get() {
        s.constructed += 1;
        super::STATS.set(Some(s));
    }
    fuel + 1
}

/// An InvokeNamed lookup is restartable only for data properties. Re-read
/// the method on every call, even when the receiver layout is unchanged.
pub(super) extern "C" fn invoke(
    run: &mut Run<'_>,
    packed: u32,
    left: u32,
    pc: u32,
    base: &mut std::mem::MaybeUninit<Bases>,
    site: u32,
) -> Transfer {
    run.publish();
    let result = invoke_inner(run, packed, left, pc, base, site);
    run.refresh_values();
    result
}

#[inline]
fn invoke_inner(
    run: &mut Run<'_>,
    packed: u32,
    left: u32,
    pc: u32,
    base: &mut std::mem::MaybeUninit<Bases>,
    site: u32,
) -> Transfer {
    if left <= leaf::MAX_LEAF_STEPS + 2 || !run.room() {
        return MISS;
    }
    if let Some(mut s) = super::STATS.get() {
        s.invokes += 1;
        super::STATS.set(Some(s));
    }
    let [receiver, index, arg, argc] = packed.to_le_bytes().map(usize::from);
    let frame = run.vm.frames.last().expect("native frame");
    let (code, rp, env) = match run.stack.last() {
        Some(a) => (&a.code, a.rp as usize, a.env),
        None => (
            &frame.code_block,
            frame.rp as usize,
            super::environment(frame),
        ),
    };
    let stack = &mut run.vm.stack.stack;
    let fp = stack.len();
    if fp.saturating_add(2 + argc) >= run.vm.runtime_limits.stack_size_limit() {
        return MISS;
    }
    let this = &stack[rp + receiver];
    let ic = &code.ic[index];
    let Some(method) = local::load(this, ic, false).or_else(|| {
        if this.is_string() {
            return string_method(&frame.realm, &ic.name);
        }
        lookup_data(
            frame.realm.global_object(),
            &this.as_object()?,
            &crate::property::PropertyKey::from(ic.name.clone()),
            false,
            Some(ic),
        )
    }) else {
        return MISS;
    };
    let next_pc = pc + 3 + argc as u32;
    let args = if argc == 1 {
        std::slice::from_ref(&stack[rp + arg])
    } else {
        &[]
    };
    if let Some((result, cost)) = local::try_local_call(&method, this, args, &frame.realm) {
        let program = compiled(code).expect("native caller");
        let target = program
            .code
            .address(program.entries[next_pc as usize] & !super::EXIT);
        record_local(&method);
        stack.push(result);
        return transfer(run, left - cost - 1, rp, env, target, base);
    }
    if !method
        .with_object(|obj| obj.is::<crate::builtins::function::OrdinaryFunction>())
        .unwrap_or(false)
    {
        return MISS;
    }
    stack.extend([this.clone(), method]);
    if argc == 1 {
        stack.push(stack[rp + arg].clone());
    }
    let mut fuel = left - 1;
    if let Some(target) = run.enter(site as usize, fp, argc, next_pc, &mut fuel) {
        let a = run.stack.last().expect("new activation");
        return transfer(run, fuel, a.rp as usize, a.env, target, base);
    }
    // Even if this grew the stack, MISS exits before the next register use.
    run.vm.stack.stack.truncate(fp);
    MISS
}

fn record_local(method: &JsValue) {
    if let Some(mut s) = super::STATS.get() {
        if method.with_object(|o| o.is::<crate::builtins::function::OrdinaryFunction>())
            == Some(true)
        {
            s.leaves += 1;
        } else {
            s.builtins += 1;
        }
        super::STATS.set(Some(s));
    }
}

/// A leaf or branded call pops at least two values and pushes one, so
/// the base is stable. An ordinary call may move both VM vectors.
pub(super) extern "C" fn call(
    run: &mut Run<'_>,
    argc: u32,
    left: u32,
    pc: u32,
    base: &mut std::mem::MaybeUninit<Bases>,
    site: u32,
) -> Transfer {
    run.publish();
    let result = call_inner(run, argc, left, pc, base, site);
    run.refresh();
    result
}

#[inline]
fn call_inner(
    run: &mut Run<'_>,
    argc: u32,
    left: u32,
    pc: u32,
    base: &mut std::mem::MaybeUninit<Bases>,
    site: u32,
) -> Transfer {
    if left <= 2
        || !run.room()
        || run.vm.stack.stack.len() >= run.vm.runtime_limits.stack_size_limit()
    {
        return MISS;
    }
    let Some(start) = run.vm.stack.stack.len().checked_sub(argc as usize + 2) else {
        return MISS;
    };
    let frame = run.vm.frame();
    let end = run.stack.last().map_or_else(
        || frame.rp + frame.code_block.register_count,
        |a| a.rp + a.code.register_count,
    );
    if start < end as usize {
        return MISS;
    }
    if let Some(mut s) = super::STATS.get() {
        s.calls += 1;
        super::STATS.set(Some(s));
    }
    let mut fuel = left - 1;
    if let Some(target) = run.enter(site as usize, start, argc as usize, pc + 2, &mut fuel) {
        let a = run.stack.last().expect("new activation");
        return transfer(run, fuel, a.rp as usize, a.env, target, base);
    }
    if left <= leaf::MAX_LEAF_STEPS + 2 {
        return MISS;
    }
    let vm = &mut *run.vm;
    let frame = vm.frames.last().expect("running frame");
    let stack = &mut vm.stack.stack;
    if argc == 2 {
        stack[start + 1].with_object(|obj| {
            if let Some(func) = obj.downcast_ref::<crate::builtins::function::OrdinaryFunction>() {
                let code = func.codeblock();
                if code.native.scalar.get().is_none()
                    && let Some(Some(plan)) = code.leaf.get()
                    && let Some((op, cost)) = plan.binary_reducer()
                {
                    code.native.scalar.get_or_init(|| {
                        let mapping = super::emit::scalar(op, cost)?;
                        code.native.scalar_entry.set(mapping.address(0));
                        Some(mapping)
                    });
                }
                if !code.native.scalar_entry.get().is_null() {
                    super::SCALAR_VTABLE.set(obj.inner().allocation_vtable());
                }
            }
        });
    }
    if let Some((result, cost)) = local::try_local_call(
        &stack[start + 1],
        &stack[start],
        &stack[start + 2..],
        &frame.realm,
    ) {
        record_local(&stack[start + 1]);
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
    if ready != Some(true) {
        return MISS;
    }
    if run.nesting != 0 {
        return MISS;
    }
    if !run.stack.is_empty() {
        if super::STATS.get().is_some() {
            super::REBUILT.with(|v| v[257].set(v[257].get() + run.stack.len() as u64));
        }
        run.materialize();
    }
    let vm = &mut *run.vm;
    if !opcode::enter_stacked_call(vm, argc as usize, pc + 2, &mut fuel) {
        return MISS;
    }
    resume(vm, fuel, base)
}

/// Count backedges that have no batched reduction. Leave an exhausted
/// limit to the throwing handler with the entire increment intact.
pub(super) extern "C" fn advance(run: &mut Run<'_>, _pc: u32, left: u32) -> u32 {
    let limit = run.vm.runtime_limits.loop_iteration_limit();
    let count = match run.stack.last_mut() {
        Some(top) => &mut top.loops,
        None => &mut run.vm.frame_mut().loop_iteration_count,
    };
    if *count > limit {
        return 0;
    }
    *count = count.wrapping_add(1);
    left
}
