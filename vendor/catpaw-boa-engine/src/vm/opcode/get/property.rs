use boa_string::StaticJsStrings;

use crate::{
    Context, JsResult, JsValue, js_string,
    object::{internal_methods::InternalMethodPropertyContext, shape::slot::SlotAttributes},
    property::PropertyKey,
    vm::opcode::{IndexOperand, Operation, RegisterOperand},
};

fn get_by_name<const LENGTH: bool>(
    (dst, object, receiver, index): (
        RegisterOperand,
        RegisterOperand,
        RegisterOperand,
        IndexOperand,
    ),
    context: &mut Context,
) -> JsResult<()> {
    let value = read_by_name::<LENGTH>(object, receiver, index, context)?;
    context.vm.set_register(dst.into(), value);
    Ok(())
}

pub(in crate::vm::opcode) fn read_by_name<const LENGTH: bool>(
    object: RegisterOperand,
    receiver: RegisterOperand,
    index: IndexOperand,
    context: &mut Context,
) -> JsResult<JsValue> {
    let base = context.vm.get_register(object.into());
    let ic = &context.vm.frame().code_block.ic[usize::from(index)];
    let cached = |object: &crate::JsObject| -> Option<(JsValue, bool)> {
        let borrowed = object.borrow();
        if LENGTH && object.is_array() {
            return Some((borrowed.properties().storage[0].clone(), false));
        }
        if !object.ordinary_name_lookup() {
            return None;
        }
        ic.read(object, borrowed.properties())
    };

    // On a data hit the stack register keeps the receiver alive. A
    // getter or ordinary slow lookup executes only after this loan ends.
    let primitive;
    let hit = if let Some(value) = base.with_object(cached) {
        primitive = None;
        value
    } else {
        if LENGTH && let Some(text) = base.as_string() {
            return Ok((text.len() as u32).into());
        }
        let proto = base.base_class(context)?;
        let value = cached(&proto);
        primitive = Some(proto);
        value
    };
    if let Some((mut value, is_getter)) = hit {
        if is_getter && let Some(getter) = value.as_object() {
            let this = context.vm.get_register(receiver.into()).clone();
            value = getter.call(&this, &[], context)?;
        }
        return Ok(value);
    }
    let object = primitive.unwrap_or_else(|| base.as_object().expect("checked object receiver"));
    let key: PropertyKey = ic.name.clone().into();

    let receiver = context.vm.get_register(receiver.into()).clone();
    let context = &mut InternalMethodPropertyContext::new(context);
    let result = object.__get__(&key, receiver, context)?;

    // Cache the property.
    let slot = *context.slot();
    if slot.is_cacheable() {
        let ic = &context.vm.frame().code_block.ic[usize::from(index)];
        let object_borrowed = object.borrow();
        let shape = object_borrowed.shape();
        ic.set_read(shape, slot);
    } else if result.is_undefined()
        || slot
            .attributes
            .contains(SlotAttributes::PROTOTYPE | SlotAttributes::FOUND)
    {
        context.vm.frame().code_block.ic[usize::from(index)].remember_path(&object, &key);
    }

    Ok(result)
}

/// Save the live receiver before the lookup. A getter can call user code
/// and change an outer binding. The argument, if any, is read afterwards.
fn prepare_method(
    receiver: RegisterOperand,
    index: IndexOperand,
    context: &mut Context,
) -> JsResult<()> {
    let this = context.vm.get_register(receiver.into()).clone();
    let method = read_by_name::<false>(receiver, receiver, index, context)?;
    context.vm.stack.push(this);
    context.vm.stack.push(method);
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PrepareNamedCall;

impl PrepareNamedCall {
    #[inline(always)]
    pub(crate) fn operation(
        (receiver, index): (RegisterOperand, IndexOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        prepare_method(receiver, index, context)
    }
}

impl Operation for PrepareNamedCall {
    const NAME: &'static str = "PrepareNamedCall";
    const INSTRUCTION: &'static str = "INST - PrepareNamedCall";
    const COST: u8 = 8;
}

fn invoke_method_fast(
    this: JsValue,
    method: JsValue,
    arg: Option<JsValue>,
    context: &mut Context,
) -> JsResult<()> {
    if let Some(object) = method.as_object() {
        if !cfg!(any(
            feature = "trace",
            feature = "fuzz",
            feature = "native-backtrace"
        )) && context.vm.journal.is_none()
            && (context.deadline.is_none()
                || context.deadline_countdown >= crate::vm::leaf::MAX_LEAF_STEPS)
            && let Some(func) = object.downcast_ref::<crate::builtins::function::OrdinaryFunction>()
            && let Some(program) = func
                .codeblock()
                .leaf
                .get_or_init(|| crate::vm::leaf::Program::decode(func.codeblock()))
                .as_ref()
        {
            context.check_runtime_limits()?;
            let slice: &[JsValue] = match &arg {
                Some(a) => std::slice::from_ref(a),
                None => &[],
            };
            if let Some((result, used)) =
                program.evaluate_fast(func.codeblock(), func.realm(), slice)
            {
                if context.deadline.is_some() {
                    context.deadline_countdown -= used;
                }
                context.vm.stack.push(result);
                context.vm.set_return_value(JsValue::undefined());
                return Ok(());
            }
        }
        if let Some(native_fn) =
            object.downcast_ref::<crate::native_function::NativeFunctionObject>()
            && native_fn.constructor.is_none()
            && native_fn
                .realm
                .as_ref()
                .is_none_or(|r| r == context.realm())
        {
            let f = native_fn.f.clone();
            drop(native_fn);
            context.check_runtime_limits()?;
            let slice: &[JsValue] = match &arg {
                Some(a) => std::slice::from_ref(a),
                None => &[],
            };
            let result = f.call(&this, slice, context)?;
            context.vm.stack.push(result);
            return Ok(());
        }
    }
    context.vm.stack.push(this);
    context.vm.stack.push(method);
    let argc = if let Some(a) = arg {
        context.vm.stack.push(a);
        1u8
    } else {
        0u8
    };
    #[cfg(not(any(feature = "trace", feature = "fuzz", feature = "native-backtrace")))]
    {
        let next_pc = context.vm.frame().pc;
        let mut left = if context.deadline.is_some() {
            context.deadline_countdown
        } else {
            u32::MAX
        };
        if crate::vm::opcode::enter_stacked_call(
            &mut context.vm,
            usize::from(argc),
            next_pc,
            &mut left,
        ) {
            if context.deadline.is_some() {
                context.deadline_countdown = left;
            }
            return Ok(());
        }
    }
    crate::vm::opcode::Call::operation(argc.into(), context)
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct InvokeNamed;

impl InvokeNamed {
    #[inline(always)]
    pub(crate) fn operation(
        (receiver, index): (RegisterOperand, IndexOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let this = context.vm.get_register(receiver.into()).clone();
        let method = read_by_name::<false>(receiver, receiver, index, context)?;
        invoke_method_fast(this, method, None, context)
    }
}
impl Operation for InvokeNamed {
    const NAME: &'static str = "InvokeNamed";
    const INSTRUCTION: &'static str = "INST - InvokeNamed";
    const COST: u8 = 11;
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct InvokeNamedArg;

impl InvokeNamedArg {
    #[inline(always)]
    pub(crate) fn operation(
        (receiver, index, arg): (RegisterOperand, IndexOperand, RegisterOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let this = context.vm.get_register(receiver.into()).clone();
        let method = read_by_name::<false>(receiver, receiver, index, context)?;
        let value = context.vm.get_register(arg.into()).clone();
        invoke_method_fast(this, method, Some(value), context)
    }
}
impl Operation for InvokeNamedArg {
    const NAME: &'static str = "InvokeNamedArg";
    const INSTRUCTION: &'static str = "INST - InvokeNamedArg";
    const COST: u8 = 13;
}

/// A nonnegative integer is already a property key. No accessors,
/// conversions or prototype queries are permitted in this routine.
#[inline(always)]
pub(crate) fn read_indexed(base: &JsValue, key: &JsValue) -> Option<JsValue> {
    let index = u32::try_from(key.as_i32()?).ok()?;
    base.with_object(|array| {
        if array.is_array() {
            array
                .try_borrow()
                .ok()?
                .properties()
                .get_dense_property(index)
        } else {
            crate::builtins::typed_array::TypedArray::register_read(array, index)
        }
    })?
}

fn get_by_value<const PUSH_KEY: bool>(
    (dst, key, receiver, object): (
        RegisterOperand,
        RegisterOperand,
        RegisterOperand,
        RegisterOperand,
    ),
    context: &mut Context,
) -> JsResult<()> {
    // A nonnegative int32 already is an array index. Borrow the receiver
    // in its register instead of cloning a key and two object handles.
    // A hole or sparse descriptor must still search the prototype chain.
    // For compound updates and object-rest exclusions the key lives in a
    // private temporary until SetPropertyByValue or CopyDataProperties.
    // Both consume a property key. An already integral index can stay there
    // as a number. Keys requiring user conversion take the ordinary path.
    if let Some(value) = read_indexed(
        context.vm.get_register(object.into()),
        context.vm.get_register(key.into()),
    ) {
        context.vm.set_register(dst.into(), value);
        return Ok(());
    }
    let key_value = context.vm.get_register(key.into()).clone();
    let base = context.vm.get_register(object.into()).clone();
    let object = base.base_class(context)?;
    let key_value = key_value.to_property_key(context)?;

    // Fast Path
    //
    // NOTE: Since we’re using the prototype returned directly by `base_class()`,
    //       we need to handle string primitives separately due to the
    //       string exotic internal methods.
    match &key_value {
        PropertyKey::Index(index) => {
            if object.is_array() {
                let object_borrowed = object.borrow();
                if let Some(element) = object_borrowed.properties().get_dense_property(index.get())
                {
                    if PUSH_KEY {
                        context.vm.set_register(key.into(), key_value.into());
                    }

                    context.vm.set_register(dst.into(), element);
                    return Ok(());
                }
            } else if let Some(string) = base.as_string()
                && let Some(unit) = string.code_unit_at(index.get() as usize)
            {
                // Out-of-range string indexes can still be inherited.
                let value = js_string!([unit].as_slice()).into();

                if PUSH_KEY {
                    context.vm.set_register(key.into(), key_value.into());
                }
                context.vm.set_register(dst.into(), value);
                return Ok(());
            }
        }
        PropertyKey::String(string) if *string == StaticJsStrings::LENGTH => {
            if let Some(string) = base.as_string() {
                let value = string.len().into();

                if PUSH_KEY {
                    context.vm.set_register(key.into(), key_value.into());
                }
                context.vm.set_register(dst.into(), value);
                return Ok(());
            }
        }
        _ => {}
    }

    let receiver = context.vm.get_register(receiver.into());

    // Slow path:
    let result = object.__get__(
        &key_value,
        receiver.clone(),
        &mut InternalMethodPropertyContext::new(context),
    )?;

    if PUSH_KEY {
        context.vm.set_register(key.into(), key_value.into());
    }
    context.vm.set_register(dst.into(), result);
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct GetLengthProperty;

impl GetLengthProperty {
    #[inline(always)]
    pub(crate) fn operation(
        (dst, object, index): (RegisterOperand, RegisterOperand, IndexOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        // Array length is a mandatory own field. The register roots the
        // instance, so this path needs no temporary object or inline cache.
        if let Some(Some(length)) = context.vm.get_register(object.into()).with_object(|array| {
            array
                .is_array()
                .then(|| array.borrow().properties().storage[0].clone())
        }) {
            context.vm.set_register(dst.into(), length);
            return Ok(());
        }
        get_by_name::<true>((dst, object, object, index), context)
    }
}

impl Operation for GetLengthProperty {
    const NAME: &'static str = "GetLengthProperty";
    const INSTRUCTION: &'static str = "INST - GetLengthProperty";
    const COST: u8 = 4;
}

/// `GetPropertyByName` implements the Opcode Operation for `Opcode::GetPropertyByName`
///
/// Operation:
///  - Get a property by name from an object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GetPropertyByName;

impl GetPropertyByName {
    #[inline(always)]
    pub(crate) fn operation(
        (dst, object, index): (RegisterOperand, RegisterOperand, IndexOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        get_by_name::<false>((dst, object, object, index), context)
    }
}

/// Fuse a counted traversal of a native link. The frame PC already
/// points just past GetPropertyByName, which is also the correct stack
/// trace location on every subsequent call. A miss resumes at the jump.
/// Never keep a register reference, object loan or IC loan across a call.
pub(in crate::vm::opcode) fn follow_native_link(
    ctx: &mut Context,
    reg: usize,
    index: usize,
) -> JsResult<()> {
    use crate::{native_function::NativeFunctionObject, object::PROTOTYPE_EPOCH, vm::Opcode as O};
    let frame = ctx.vm.frame();
    let pc = frame.pc as usize;
    let code = &frame.code_block;
    let Some(start) = pc.checked_sub(14) else {
        return Ok(());
    };
    let Some(
        &[
            tick,
            test,
            _,
            _,
            _,
            _,
            cond,
            inc,
            d,
            s,
            get,
            out,
            base,
            site,
            jump,
            a,
            b,
            c,
            d3,
        ],
    ) = code
        .bytecode
        .bytes
        .get(start..)
        .and_then(|b| b.first_chunk::<19>())
    else {
        return Ok(());
    };
    if tick != O::IncrementLoopIteration as u8
        || test != O::JumpIfFalse as u8
        || inc != O::Inc as u8
        || get != O::GetPropertyByName as u8
        || jump != O::Jump as u8
        || cond != out
        || out != base
        || reg != usize::from(out)
        || index != usize::from(site)
        || d != s
        || d == out
        || u32::from(d) >= code.register_count
        || u32::from(out) >= code.register_count
        || d >= 254
        || out >= 254
        || site >= 254
        || u32::from_le_bytes([a, b, c, d3]) as usize != start
    {
        return Ok(());
    }
    let Some((layout, epoch, getter)) = code.ic[index].native_getter() else {
        return Ok(());
    };
    let Some(f) = getter.downcast_ref::<NativeFunctionObject>().and_then(|n| {
        if n.constructor.is_some() || n.realm.as_ref().is_some_and(|realm| realm != ctx.realm()) {
            return None;
        }
        n.f.pointer()
    }) else {
        return Ok(());
    };
    getter.borrow().watched.set(true);
    let count = usize::from(d);
    loop {
        if ctx.vm.frame().pc as usize != pc
            || ctx.vm.journal.is_some()
            || PROTOTYPE_EPOCH.get() != epoch
            || (ctx.deadline.is_some() && ctx.deadline_countdown < 5)
            || ctx.vm.frame().loop_iteration_count > ctx.vm.runtime_limits.loop_iteration_limit()
        {
            break;
        }
        let value = ctx.vm.get_register(reg);
        if !value.to_boolean()
            || value.with_object(|obj| {
                obj.ordinary_name_lookup()
                    && obj
                        .try_borrow()
                        .is_ok_and(|o| o.shape().layout_id() == layout)
            }) != Some(true)
            || PROTOTYPE_EPOCH.get() != epoch
        {
            break;
        }
        let Some(next) = ctx
            .vm
            .get_register(count)
            .as_i32()
            .and_then(|n| n.checked_add(1))
        else {
            break;
        };
        let this = value.clone();
        if ctx.deadline.is_some() {
            ctx.deadline_countdown -= 5;
        }
        let frame = ctx.vm.frame_mut();
        frame.loop_iteration_count = frame.loop_iteration_count.wrapping_add(1);
        ctx.vm.set_register(count, next.into());
        ctx.check_runtime_limits()?;
        let outer = ctx.vm.native_active_function.replace(getter.clone());
        let result = f(&this, &[], ctx).map_err(|err| err.inject_realm(ctx.realm().clone()));
        ctx.vm.native_active_function = outer;
        ctx.vm.set_register(reg, result?);
    }
    Ok(())
}

impl Operation for GetPropertyByName {
    const NAME: &'static str = "GetPropertyByName";
    const INSTRUCTION: &'static str = "INST - GetPropertyByName";
    const COST: u8 = 4;
}

/// `GetPropertyByNameWithThis` implements the Opcode Operation for `Opcode::GetPropertyByNameWithThis`
///
/// Operation:
///  - Get a property by name from an object with this.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GetPropertyByNameWithThis;

impl GetPropertyByNameWithThis {
    #[inline(always)]
    pub(crate) fn operation(
        (dst, receiver, value, index): (
            RegisterOperand,
            RegisterOperand,
            RegisterOperand,
            IndexOperand,
        ),
        context: &mut Context,
    ) -> JsResult<()> {
        get_by_name::<false>((dst, value, receiver, index), context)
    }
}

impl Operation for GetPropertyByNameWithThis {
    const NAME: &'static str = "GetPropertyByNameWithThis";
    const INSTRUCTION: &'static str = "INST - GetPropertyByNameWithThis";
    const COST: u8 = 4;
}

/// `GetPropertyByValue` implements the Opcode Operation for `Opcode::GetPropertyByValue`
///
/// Operation:
///  - Get a property by value from an object and store it in dst.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GetPropertyByValue;

impl GetPropertyByValue {
    #[inline(always)]
    pub(crate) fn operation(
        args: (
            RegisterOperand,
            RegisterOperand,
            RegisterOperand,
            RegisterOperand,
        ),
        context: &mut Context,
    ) -> JsResult<()> {
        get_by_value::<false>(args, context)
    }
}

impl Operation for GetPropertyByValue {
    const NAME: &'static str = "GetPropertyByValue";
    const INSTRUCTION: &'static str = "INST - GetPropertyByValue";
    const COST: u8 = 4;
}

/// `GetPropertyByValuePush` implements the Opcode Operation for `Opcode::GetPropertyByValuePush`
///
/// Operation:
///  - Get a property by value from an object and store the key and value in registers.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GetPropertyByValuePush;

impl GetPropertyByValuePush {
    #[inline(always)]
    pub(crate) fn operation(
        args: (
            RegisterOperand,
            RegisterOperand,
            RegisterOperand,
            RegisterOperand,
        ),
        context: &mut Context,
    ) -> JsResult<()> {
        get_by_value::<true>(args, context)
    }
}

impl Operation for GetPropertyByValuePush {
    const NAME: &'static str = "GetPropertyByValuePush";
    const INSTRUCTION: &'static str = "INST - GetPropertyByValuePush";
    const COST: u8 = 4;
}
