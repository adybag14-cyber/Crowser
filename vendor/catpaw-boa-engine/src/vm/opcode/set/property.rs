use crate::JsExpect;
use crate::value::JsVariant;
use crate::vm::opcode::{IndexOperand, RegisterOperand};
use crate::{
    Context, JsNativeError, JsResult,
    builtins::function::set_function_name,
    object::{internal_methods::InternalMethodPropertyContext, shape::slot::SlotAttributes},
    property::{PropertyDescriptor, PropertyKey},
    vm::opcode::Operation,
};
use boa_macros::js_str;

/// Call produce only after verifying that a direct write will succeed.
/// No object loan may outlive this non-reentrant part of a store.
#[inline]
fn direct_store(
    context: &Context,
    base: RegisterOperand,
    index: IndexOperand,
    produce: impl FnOnce() -> crate::JsValue,
) -> bool {
    let base_value = context.vm.get_register(base.into());
    base_value.with_object(|object| {
        if !object.is_ordinary() {
            return false;
        }
        let ic = &context.vm.frame().code_block().ic[usize::from(index)];
        let borrowed = object.borrow();
        let shape = borrowed.shape();
        if let Some((_, slot)) = ic.get(shape) {
            if slot.attributes.is_accessor_descriptor()
                || slot.attributes.contains(SlotAttributes::PROTOTYPE)
                || !slot.attributes.contains(SlotAttributes::WRITABLE)
            {
                return false;
            }
            drop(borrowed);
            object.borrow_mut().properties_mut().storage[slot.index as usize] = produce();
            return true;
        }
        if borrowed.extensible
            && let Some(shape) = ic.append_shape(shape)
        {
            drop(borrowed);
            let mut data = object.borrow_mut();
            let properties = data.properties_mut();
            properties.shape = shape;
            properties.storage.push(produce());
            return true;
        }
        false
    }) == Some(true)
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CopyNamedField;
impl CopyNamedField {
    pub(crate) fn operation(
        (source, target, scratch, read, write): (
            RegisterOperand,
            RegisterOperand,
            RegisterOperand,
            IndexOperand,
            IndexOperand,
        ),
        context: &mut Context,
    ) -> JsResult<()> {
        use crate::vm::opcode::get::property::read_by_name;
        use boa_string::StaticJsStrings;
        let length =
            context.vm.frame().code_block.ic[usize::from(read)].name == StaticJsStrings::LENGTH;
        let mut value = Some(if length {
            read_by_name::<true>(source, source, read, context)?
        } else {
            read_by_name::<false>(source, source, read, context)?
        });
        if direct_store(context, target, write, || {
            value.take().expect("one direct write")
        }) {
            return Ok(());
        }
        // The getter has already run. Use its value for setters, proxies,
        // strict errors and new properties without looking up the source again.
        context
            .vm
            .set_register(scratch.into(), value.expect("write missed"));
        set_by_name(scratch, target, target, write, context)
    }
}
impl Operation for CopyNamedField {
    const NAME: &'static str = "CopyNamedField";
    const INSTRUCTION: &'static str = "INST - CopyNamedField";
    const COST: u8 = 8;
}

fn set_by_name(
    value: RegisterOperand,
    base: RegisterOperand,
    receiver: RegisterOperand,
    index: IndexOperand,
    context: &mut Context,
) -> JsResult<()> {
    if u32::from(base) == u32::from(receiver)
        && direct_store(context, base, index, || {
            context.vm.get_register(value.into()).clone()
        })
    {
        return Ok(());
    }
    let base_value = context.vm.get_register(base.into());
    let object = if let Some(object) = base_value.as_object() {
        object
    } else {
        base_value.clone().to_object(context)?
    };
    let ic = &context.vm.frame().code_block().ic[usize::from(index)];
    let object_borrowed = object.borrow();
    if let Some((shape, slot)) = ic.get(object_borrowed.shape()) {
        let slot_index = slot.index as usize;
        if slot.attributes.has_set() {
            let setter = if slot.attributes.contains(SlotAttributes::PROTOTYPE) {
                let prototype = shape.prototype().expect("cached prototype");
                prototype.borrow().properties().storage[slot_index + 1].as_object()
            } else {
                object_borrowed.properties().storage[slot_index + 1].as_object()
            };
            if let Some(setter) = setter {
                drop(object_borrowed);
                let this = context.vm.get_register(receiver.into()).clone();
                let arg = context.vm.get_register(value.into()).clone();
                setter.call_owned(&this, [arg], context)?;
                return Ok(());
            }
        }
    }
    if let Some(setter) = ic.inherited_setter(&object, object_borrowed.shape()) {
        drop(object_borrowed);
        let this = context.vm.get_register(receiver.into()).clone();
        let arg = context.vm.get_register(value.into()).clone();
        setter.call_owned(&this, [arg], context)?;
        return Ok(());
    }
    drop(object_borrowed);
    let name: PropertyKey = ic.name.clone().into();
    let receiver = context.vm.get_register(receiver.into()).clone();
    let value = context.vm.get_register(value.into()).clone();
    let context = &mut InternalMethodPropertyContext::new(context);
    let succeeded = object.__set__(name.clone(), value, receiver, context)?;
    if !succeeded && context.vm.frame().code_block.strict() {
        return Err(JsNativeError::typ()
            .with_message(format!("cannot set non-writable property: {name}"))
            .into());
    }

    // Cache the property.
    let slot = *context.slot();
    if succeeded && slot.is_cacheable() {
        let ic = &context.vm.frame().code_block.ic[usize::from(index)];
        let object_borrowed = object.borrow();
        let shape = object_borrowed.shape();
        ic.set(shape, slot);
    } else if succeeded
        && slot
            .attributes
            .contains(SlotAttributes::PROTOTYPE | SlotAttributes::FOUND | SlotAttributes::SET)
    {
        // Recompute the guard after an author setter has returned. It may
        // have installed an own property or changed the prototype chain.
        context.vm.frame().code_block.ic[usize::from(index)].remember_path(&object, &name);
    }

    Ok(())
}

/// `SetPropertyByName` implements the Opcode Operation for `Opcode::SetPropertyByName`
///
/// Operation:
///  - Sets a property by name of an object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SetPropertyByName;

impl SetPropertyByName {
    #[inline(always)]
    pub(crate) fn operation(
        (value, object, index): (RegisterOperand, RegisterOperand, IndexOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        set_by_name(value, object, object, index, context)
    }
}

impl Operation for SetPropertyByNameWithThis {
    const NAME: &'static str = "SetPropertyByNameWithThis";
    const INSTRUCTION: &'static str = "INST - SetPropertyByNameWithThis";
    const COST: u8 = 4;
}

/// `SetPropertyByNameWithThis` implements the Opcode Operation for `Opcode::SetPropertyByNameWithThis`
///
/// Operation:
///  - Sets a property by name of an object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SetPropertyByNameWithThis;

impl SetPropertyByNameWithThis {
    #[inline(always)]
    pub(crate) fn operation(
        (value, receiver, object, index): (
            RegisterOperand,
            RegisterOperand,
            RegisterOperand,
            IndexOperand,
        ),
        context: &mut Context,
    ) -> JsResult<()> {
        set_by_name(value, object, receiver, index, context)
    }
}

impl Operation for SetPropertyByName {
    const NAME: &'static str = "SetPropertyByName";
    const INSTRUCTION: &'static str = "INST - SetPropertyByName";
    const COST: u8 = 4;
}

/// Call only when the receiver is the base object. A hole, a read-only
/// element or a value requiring conversion must use ordinary assignment.
#[inline(always)]
pub(crate) fn write_indexed(
    base: &crate::JsValue,
    key: &crate::JsValue,
    input: &crate::JsValue,
) -> bool {
    let Some(index) = key.as_i32().and_then(|n| u32::try_from(n).ok()) else {
        return false;
    };
    base.with_object(|array| {
        if array.is_array() {
            let Ok(mut data) = array.try_borrow_mut() else {
                return false;
            };
            return data.extensible && data.properties_mut().set_dense_property(index, input);
        }
        input.as_i32().is_some_and(|number| {
            crate::builtins::typed_array::TypedArray::register_write(array, index, number)
        })
    }) == Some(true)
}

#[inline]
fn indexed_is_empty(indexed: &crate::object::IndexedProperties) -> bool {
    match indexed {
        crate::object::IndexedProperties::DenseI32(v) => v.is_empty(),
        crate::object::IndexedProperties::DenseF64(v) => v.is_empty(),
        crate::object::IndexedProperties::DenseElement(v) => v.is_empty(),
        crate::object::IndexedProperties::SparseElement(m) => m.is_empty(),
        crate::object::IndexedProperties::SparseProperty(m) => m.is_empty(),
    }
}

/// Fast path for appending `arr[arr.length] = value` on an extensible dense
/// Array whose prototype chain has no indexed properties and writable `length`.
#[inline]
pub(crate) fn append_indexed_dense(
    base: &crate::JsValue,
    key: &crate::JsValue,
    input: &crate::JsValue,
    realm: &crate::realm::Realm,
) -> bool {
    let Some(index) = key.as_i32().and_then(|n| u32::try_from(n).ok()) else {
        return false;
    };
    if index >= i32::MAX as u32 {
        return false;
    }
    base.with_object(|array| {
        if !array.is_array() {
            return false;
        }
        let array_proto = realm.intrinsics().constructors().array().prototype();
        let object_proto = realm.intrinsics().constructors().object().prototype();
        let mut data = match array.try_borrow_mut() {
            Ok(d) => d,
            Err(_) => return false,
        };
        if !data.extensible {
            return false;
        }
        // Verify canonical prototype chain Array.prototype -> Object.prototype -> null
        // with no indexed properties on either prototype.
        let Some(p1) = data.shape().prototype() else {
            return false;
        };
        if !crate::JsObject::equals(&p1, &array_proto) {
            return false;
        }
        {
            let Ok(b1) = p1.try_borrow() else {
                return false;
            };
            if !indexed_is_empty(&b1.properties().indexed_properties) {
                return false;
            }
            let Some(p2) = b1.shape().prototype() else {
                return false;
            };
            if !crate::JsObject::equals(&p2, &object_proto) {
                return false;
            }
            let Ok(b2) = p2.try_borrow() else {
                return false;
            };
            if !indexed_is_empty(&b2.properties().indexed_properties)
                || b2.shape().prototype().is_some()
            {
                return false;
            }
        }
        let props = data.properties_mut();
        let Some(len_slot) = props.shape.lookup(&crate::string::StaticJsStrings::LENGTH.into())
        else {
            return false;
        };
        if len_slot.index != 0 || !len_slot.attributes.contains(SlotAttributes::WRITABLE) {
            return false;
        }
        let cur_len = match props.storage[0].as_i32().and_then(|n| u32::try_from(n).ok()) {
            Some(n) => n,
            None => return false,
        };
        if cur_len != index {
            return false;
        }
        match &mut props.indexed_properties {
            crate::object::IndexedProperties::DenseI32(v) if v.len() as u32 == index => {
                if let Some(n) = input.as_i32() {
                    v.push(n);
                } else {
                    let mut elems = thin_vec::ThinVec::with_capacity(v.len() + 1);
                    for &x in v.iter() {
                        elems.push(crate::JsValue::from(x));
                    }
                    elems.push(input.clone());
                    props.indexed_properties =
                        crate::object::IndexedProperties::DenseElement(elems);
                }
            }
            crate::object::IndexedProperties::DenseElement(v) if v.len() as u32 == index => {
                v.push(input.clone());
            }
            crate::object::IndexedProperties::DenseF64(v) if v.len() as u32 == index => {
                if let Some(n) = input.as_number() {
                    v.push(n);
                } else {
                    let mut elems = thin_vec::ThinVec::with_capacity(v.len() + 1);
                    for &x in v.iter() {
                        elems.push(crate::JsValue::from(x));
                    }
                    elems.push(input.clone());
                    props.indexed_properties =
                        crate::object::IndexedProperties::DenseElement(elems);
                }
            }
            _ => return false,
        }
        props.storage[0] = ((index + 1) as i32).into();
        true
    }) == Some(true)
}

/// Fast path for `arr.push(value)` on an extensible dense Array with clean
/// prototypes and writable `length`. Returns the new length on success.
#[inline]
pub(crate) fn push_indexed_dense(
    base: &crate::JsValue,
    input: &crate::JsValue,
    realm: &crate::realm::Realm,
) -> Option<crate::JsValue> {
    base.with_object(|array| {
        if !array.is_array() {
            return None;
        }
        let array_proto = realm.intrinsics().constructors().array().prototype();
        let object_proto = realm.intrinsics().constructors().object().prototype();
        let mut data = array.try_borrow_mut().ok()?;
        if !data.extensible {
            return None;
        }
        let p1 = data.shape().prototype()?;
        if !crate::JsObject::equals(&p1, &array_proto) {
            return None;
        }
        {
            let b1 = p1.try_borrow().ok()?;
            if !indexed_is_empty(&b1.properties().indexed_properties) {
                return None;
            }
            let p2 = b1.shape().prototype()?;
            if !crate::JsObject::equals(&p2, &object_proto) {
                return None;
            }
            let b2 = p2.try_borrow().ok()?;
            if !indexed_is_empty(&b2.properties().indexed_properties)
                || b2.shape().prototype().is_some()
            {
                return None;
            }
        }
        let props = data.properties_mut();
        let len_slot = props
            .shape
            .lookup(&crate::string::StaticJsStrings::LENGTH.into())?;
        if len_slot.index != 0 || !len_slot.attributes.contains(SlotAttributes::WRITABLE) {
            return None;
        }
        let cur_len = props.storage[0].as_i32().and_then(|n| u32::try_from(n).ok())?;
        if cur_len >= i32::MAX as u32 {
            return None;
        }
        match &mut props.indexed_properties {
            crate::object::IndexedProperties::DenseI32(v) if v.len() as u32 == cur_len => {
                if let Some(n) = input.as_i32() {
                    v.push(n);
                } else {
                    let mut elems = thin_vec::ThinVec::with_capacity(v.len() + 1);
                    for &x in v.iter() {
                        elems.push(crate::JsValue::from(x));
                    }
                    elems.push(input.clone());
                    props.indexed_properties =
                        crate::object::IndexedProperties::DenseElement(elems);
                }
            }
            crate::object::IndexedProperties::DenseElement(v) if v.len() as u32 == cur_len => {
                v.push(input.clone());
            }
            crate::object::IndexedProperties::DenseF64(v) if v.len() as u32 == cur_len => {
                if let Some(n) = input.as_number() {
                    v.push(n);
                } else {
                    let mut elems = thin_vec::ThinVec::with_capacity(v.len() + 1);
                    for &x in v.iter() {
                        elems.push(crate::JsValue::from(x));
                    }
                    elems.push(input.clone());
                    props.indexed_properties =
                        crate::object::IndexedProperties::DenseElement(elems);
                }
            }
            _ => return None,
        }
        let new_len: crate::JsValue = ((cur_len + 1) as i32).into();
        props.storage[0] = new_len.clone();
        Some(new_len)
    })?
}

/// `SetPropertyByValue` implements the Opcode Operation for `Opcode::SetPropertyByValue`
///
/// Operation:
///  - Sets a property by value of an object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SetPropertyByValue;

impl SetPropertyByValue {
    #[inline(always)]
    pub(crate) fn operation(
        (value, key, receiver, object): (
            RegisterOperand,
            RegisterOperand,
            RegisterOperand,
            RegisterOperand,
        ),
        context: &mut Context,
    ) -> JsResult<()> {
        // A direct write to an existing dense element never calls user code.
        // A hole, a non-writable descriptor or a distinct receiver (super)
        // still needs the complete ordinary assignment algorithm.
        let direct = u32::from(object) == u32::from(receiver);
        if direct
            && write_indexed(
                context.vm.get_register(object.into()),
                context.vm.get_register(key.into()),
                context.vm.get_register(value.into()),
            )
        {
            return Ok(());
        }
        let value = context.vm.get_register(value.into()).clone();
        let key = context.vm.get_register(key.into()).clone();
        let receiver = context.vm.get_register(receiver.into()).clone();
        let object = context.vm.get_register(object.into()).clone();
        let object = object.to_object(context)?;

        let key = key.to_property_key(context)?;

        // Fast Path:
        'fast_path: {
            if direct
                && object.is_array()
                && let PropertyKey::Index(index) = &key
            {
                let mut object_borrowed = object.borrow_mut();

                // Cannot modify if not extensible.
                if !object_borrowed.extensible {
                    break 'fast_path;
                }

                if object_borrowed
                    .properties_mut()
                    .set_dense_property(index.get(), &value)
                {
                    return Ok(());
                }
            }
        }

        // Slow path:
        let succeeded = object.__set__(
            key.clone(),
            value.clone(),
            receiver.clone(),
            &mut context.into(),
        )?;
        if !succeeded && context.vm.frame().code_block.strict() {
            return Err(JsNativeError::typ()
                .with_message(format!("cannot set non-writable property: {key}"))
                .into());
        }

        Ok(())
    }
}

impl Operation for SetPropertyByValue {
    const NAME: &'static str = "SetPropertyByValue";
    const INSTRUCTION: &'static str = "INST - SetPropertyByValue";
    const COST: u8 = 4;
}

/// `SetPropertyGetterByName` implements the Opcode Operation for `Opcode::SetPropertyGetterByName`
///
/// Operation:
///  - Sets a getter property by name of an object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SetPropertyGetterByName;

impl SetPropertyGetterByName {
    #[inline(always)]
    pub(crate) fn operation(
        (object, value, index): (RegisterOperand, RegisterOperand, IndexOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let object = context.vm.get_register(object.into()).clone();
        let value = context.vm.get_register(value.into()).clone();
        let name = context
            .vm
            .frame()
            .code_block()
            .constant_string(index.into())
            .into();

        let object = object.to_object(context)?;
        let set = object
            .__get_own_property__(&name, &mut InternalMethodPropertyContext::new(context))?
            .as_ref()
            .and_then(PropertyDescriptor::set)
            .cloned();
        object.__define_own_property__(
            &name,
            PropertyDescriptor::builder()
                .maybe_get(Some(value.clone()))
                .maybe_set(set)
                .enumerable(true)
                .configurable(true)
                .build(),
            &mut InternalMethodPropertyContext::new(context),
        )?;
        Ok(())
    }
}

impl Operation for SetPropertyGetterByName {
    const NAME: &'static str = "SetPropertyGetterByName";
    const INSTRUCTION: &'static str = "INST - SetPropertyGetterByName";
    const COST: u8 = 4;
}

/// `SetPropertyGetterByValue` implements the Opcode Operation for `Opcode::SetPropertyGetterByValue`
///
/// Operation:
///  - Sets a getter property by value of an object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SetPropertyGetterByValue;

impl SetPropertyGetterByValue {
    #[inline(always)]
    pub(crate) fn operation(
        (value, key, object): (RegisterOperand, RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let value = context.vm.get_register(value.into()).clone();
        let key = context.vm.get_register(key.into()).clone();
        let object = context.vm.get_register(object.into()).clone();
        let object = object.to_object(context)?;
        let name = key.to_property_key(context)?;

        let set = object
            .__get_own_property__(&name, &mut InternalMethodPropertyContext::new(context))?
            .as_ref()
            .and_then(PropertyDescriptor::set)
            .cloned();
        object.__define_own_property__(
            &name,
            PropertyDescriptor::builder()
                .maybe_get(Some(value.clone()))
                .maybe_set(set)
                .enumerable(true)
                .configurable(true)
                .build(),
            &mut InternalMethodPropertyContext::new(context),
        )?;
        Ok(())
    }
}

impl Operation for SetPropertyGetterByValue {
    const NAME: &'static str = "SetPropertyGetterByValue";
    const INSTRUCTION: &'static str = "INST - SetPropertyGetterByValue";
    const COST: u8 = 4;
}

/// `SetPropertySetterByName` implements the Opcode Operation for `Opcode::SetPropertySetterByName`
///
/// Operation:
///  - Sets a setter property by name of an object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SetPropertySetterByName;

impl SetPropertySetterByName {
    #[inline(always)]
    pub(crate) fn operation(
        (object, value, index): (RegisterOperand, RegisterOperand, IndexOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let object = context.vm.get_register(object.into()).clone();
        let value = context.vm.get_register(value.into()).clone();
        let name = context
            .vm
            .frame()
            .code_block()
            .constant_string(index.into())
            .into();

        let object = object.to_object(context)?;

        let get = object
            .__get_own_property__(&name, &mut InternalMethodPropertyContext::new(context))?
            .as_ref()
            .and_then(PropertyDescriptor::get)
            .cloned();
        object.__define_own_property__(
            &name,
            PropertyDescriptor::builder()
                .maybe_set(Some(value.clone()))
                .maybe_get(get)
                .enumerable(true)
                .configurable(true)
                .build(),
            &mut InternalMethodPropertyContext::new(context),
        )?;
        Ok(())
    }
}

impl Operation for SetPropertySetterByName {
    const NAME: &'static str = "SetPropertySetterByName";
    const INSTRUCTION: &'static str = "INST - SetPropertySetterByName";
    const COST: u8 = 4;
}

/// `SetPropertySetterByValue` implements the Opcode Operation for `Opcode::SetPropertySetterByValue`
///
/// Operation:
///  - Sets a setter property by value of an object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SetPropertySetterByValue;

impl SetPropertySetterByValue {
    #[inline(always)]
    pub(crate) fn operation(
        (value, key, object): (RegisterOperand, RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let value = context.vm.get_register(value.into()).clone();
        let key = context.vm.get_register(key.into()).clone();
        let object = context.vm.get_register(object.into()).clone();

        let object = object.to_object(context)?;
        let name = key.to_property_key(context)?;

        let get = object
            .__get_own_property__(&name, &mut InternalMethodPropertyContext::new(context))?
            .as_ref()
            .and_then(PropertyDescriptor::get)
            .cloned();
        object.__define_own_property__(
            &name,
            PropertyDescriptor::builder()
                .maybe_set(Some(value.clone()))
                .maybe_get(get)
                .enumerable(true)
                .configurable(true)
                .build(),
            &mut InternalMethodPropertyContext::new(context),
        )?;
        Ok(())
    }
}

impl Operation for SetPropertySetterByValue {
    const NAME: &'static str = "SetPropertySetterByValue";
    const INSTRUCTION: &'static str = "INST - SetPropertySetterByValue";
    const COST: u8 = 4;
}

/// `SetFunctionName` implements the Opcode Operation for `Opcode::SetFunctionName`
///
/// Operation:
///  - Sets the name of a function object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SetFunctionName;

impl SetFunctionName {
    #[inline(always)]
    pub(crate) fn operation(
        (function, name, prefix): (RegisterOperand, RegisterOperand, IndexOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let function = context.vm.get_register(function.into()).clone();
        let name = context.vm.get_register(name.into()).clone();
        let name = match name.variant() {
            JsVariant::String(name) => PropertyKey::from(name.clone()),
            JsVariant::Symbol(name) => PropertyKey::from(name.clone()),
            _ => unreachable!(),
        };

        let prefix = match u32::from(prefix) {
            1 => Some(js_str!("get")),
            2 => Some(js_str!("set")),
            _ => None,
        };

        set_function_name(
            &function
                .as_object()
                .js_expect("function is not an object")?,
            &name,
            prefix,
            context,
        )?;
        Ok(())
    }
}

impl Operation for SetFunctionName {
    const NAME: &'static str = "SetFunctionName";
    const INSTRUCTION: &'static str = "INST - SetFunctionName";
    const COST: u8 = 4;
}
