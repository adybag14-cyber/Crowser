use boa_gc::Gc;
use boa_parser::Source;

use crate::{
    Context, JsObject, JsResult, JsValue,
    builtins::{OrdinaryObject, function::OrdinaryFunction},
    js_string,
    object::{
        ObjectInitializer, internal_methods::InternalMethodPropertyContext,
        shape::slot::SlotAttributes,
    },
    property::{Attribute, PropertyDescriptor, PropertyKey},
    vm::CodeBlock,
};

#[test]
fn get_own_property_internal_method() {
    let context = &mut Context::default();

    let o = context
        .intrinsics()
        .templates()
        .ordinary_object()
        .create(OrdinaryObject, Vec::default());

    let property: PropertyKey = js_string!("prop").into();
    let value = 100;

    o.set(property.clone(), value, true, context)
        .expect("should not fail");

    let context = &mut InternalMethodPropertyContext::new(context);

    assert_eq!(context.slot().index, 0);
    assert_eq!(context.slot().attributes, SlotAttributes::empty());

    o.__get_own_property__(&property, context)
        .expect("should not fail");

    assert!(
        !context.slot().in_prototype(),
        "Since it's an owned property, the prototype bit should not be set"
    );

    assert!(
        context.slot().is_cacheable(),
        "Since it's an owned property, this should be cacheable"
    );

    let shape = o.borrow().shape().clone();

    let slot = shape.lookup(&property);

    assert!(slot.is_some(), "the property should be found in the object");

    let slot = slot.expect("the property should be found in the object");

    assert_eq!(context.slot().index, slot.index);
}

#[test]
fn get_internal_method() {
    let context = &mut Context::default();

    let o = context
        .intrinsics()
        .templates()
        .ordinary_object()
        .create(OrdinaryObject, Vec::default());

    let property: PropertyKey = js_string!("prop").into();
    let value = 100;

    o.set(property.clone(), value, true, context)
        .expect("should not fail");

    let context = &mut InternalMethodPropertyContext::new(context);

    assert_eq!(context.slot().index, 0);
    assert_eq!(context.slot().attributes, SlotAttributes::empty());

    o.__get__(&property, o.clone().into(), context)
        .expect("should not fail");

    assert!(
        !context.slot().in_prototype(),
        "Since it's an owned property, the prototype bit should not be set"
    );

    assert!(
        context.slot().is_cacheable(),
        "Since it's an owned property, this should be cacheable"
    );

    let shape = o.borrow().shape().clone();

    let slot = shape.lookup(&property);

    assert!(slot.is_some(), "the property should be found in the object");

    let slot = slot.expect("the property should be found in the object");

    assert_eq!(context.slot().index, slot.index);
}

#[test]
fn get_internal_method_in_prototype() {
    let context = &mut Context::default();

    let o = context
        .intrinsics()
        .templates()
        .ordinary_object()
        .create(OrdinaryObject, Vec::default());

    let property: PropertyKey = js_string!("prop").into();
    let value = 100;

    let prototype = context.intrinsics().constructors().object().prototype();

    prototype
        .set(property.clone(), value, true, context)
        .expect("should not fail");

    let context = &mut InternalMethodPropertyContext::new(context);

    assert_eq!(context.slot().index, 0);
    assert_eq!(context.slot().attributes, SlotAttributes::empty());

    o.__get__(&property, o.clone().into(), context)
        .expect("should not fail");

    assert!(
        context.slot().in_prototype(),
        "Since it's an prototype property, the prototype bit should not be set"
    );

    assert!(
        context.slot().is_cacheable(),
        "Since it's an prototype property, this should be cacheable"
    );

    let shape = prototype.borrow().shape().clone();

    let slot = shape.lookup(&property);

    assert!(slot.is_some(), "the property should be found in the object");

    let slot = slot.expect("the property should be found in the object");

    assert_eq!(context.slot().index, slot.index);
}

#[test]
fn define_own_property_internal_method_non_existent_property() {
    let context = &mut Context::default();

    let o = context
        .intrinsics()
        .templates()
        .ordinary_object()
        .create(OrdinaryObject, Vec::default());

    let property: PropertyKey = js_string!("prop").into();
    let value = 100;

    o.set(property.clone(), value, true, context)
        .expect("should not fail");

    let context = &mut InternalMethodPropertyContext::new(context);

    assert_eq!(context.slot().index, 0);
    assert_eq!(context.slot().attributes, SlotAttributes::empty());

    o.__define_own_property__(
        &property,
        PropertyDescriptor::builder()
            .value(value)
            .writable(true)
            .configurable(true)
            .enumerable(true)
            .build(),
        context,
    )
    .expect("should not fail");

    assert!(
        !context.slot().in_prototype(),
        "Since it's an owned property, the prototype bit should not be set"
    );

    assert!(
        context.slot().is_cacheable(),
        "Since it's an owned property, this should be cacheable"
    );

    let shape = o.borrow().shape().clone();

    let slot = shape.lookup(&property);

    assert!(slot.is_some(), "the property should be found in the object");

    let slot = slot.expect("the property should be found in the object");

    assert_eq!(context.slot().index, slot.index);
}

#[test]
fn define_own_property_internal_method_existing_property_property() {
    let context = &mut Context::default();

    let o = context
        .intrinsics()
        .templates()
        .ordinary_object()
        .create(OrdinaryObject, Vec::default());

    let property: PropertyKey = js_string!("prop").into();
    let value = 100;

    o.set(property.clone(), value, true, context)
        .expect("should not fail");

    o.__define_own_property__(
        &property,
        PropertyDescriptor::builder()
            .value(value)
            .writable(true)
            .configurable(true)
            .enumerable(true)
            .build(),
        &mut context.into(),
    )
    .expect("should not fail");

    let context = &mut InternalMethodPropertyContext::new(context);

    assert_eq!(context.slot().index, 0);
    assert_eq!(context.slot().attributes, SlotAttributes::empty());

    o.__define_own_property__(
        &property,
        PropertyDescriptor::builder()
            .value(value + 100)
            .writable(true)
            .configurable(true)
            .enumerable(true)
            .build(),
        context,
    )
    .expect("should not fail");

    assert!(
        !context.slot().in_prototype(),
        "Since it's an owned property, the prototype bit should not be set"
    );

    assert!(
        context.slot().is_cacheable(),
        "Since it's an owned property, this should be cacheable"
    );

    let shape = o.borrow().shape().clone();

    let slot = shape.lookup(&property);

    assert!(slot.is_some(), "the property should be found in the object");

    let slot = slot.expect("the property should be found in the object");

    assert_eq!(context.slot().index, slot.index);
}

#[test]
fn set_internal_method() {
    let context = &mut Context::default();

    let o = context
        .intrinsics()
        .templates()
        .ordinary_object()
        .create(OrdinaryObject, Vec::default());

    let property: PropertyKey = js_string!("prop").into();
    let value = 100;

    o.set(property.clone(), value, true, context)
        .expect("should not fail");

    let context = &mut InternalMethodPropertyContext::new(context);

    assert_eq!(context.slot().index, 0);
    assert_eq!(context.slot().attributes, SlotAttributes::empty());

    o.__set__(property.clone(), value.into(), o.clone().into(), context)
        .expect("should not fail");

    assert!(
        !context.slot().in_prototype(),
        "Since it's an owned property, the prototype bit should not be set"
    );

    assert!(
        context.slot().is_cacheable(),
        "Since it's an owned property, this should be cacheable"
    );

    let shape = o.borrow().shape().clone();

    let slot = shape.lookup(&property);

    assert!(slot.is_some(), "the property should be found in the object");

    let slot = slot.expect("the property should be found in the object");

    assert_eq!(context.slot().index, slot.index);
}

fn get_codeblock(value: &JsValue) -> Option<(JsObject, Gc<CodeBlock>)> {
    let object = value.as_object()?.clone();
    let code = object.downcast_ref::<OrdinaryFunction>()?.code.clone();

    Some((object, code))
}

#[test]
fn set_property_by_name_set_inline_cache_on_property_load() -> JsResult<()> {
    let context = &mut Context::default();
    let function = context.eval(Source::from_bytes("(function (o) { return o.test; })"))?;
    let (function, code) = get_codeblock(&function).unwrap();

    assert_eq!(code.ic.len(), 1);
    assert_eq!(code.ic[0].weak_count(), 0);

    let o = ObjectInitializer::new(context)
        .property(js_string!("test"), 0, Attribute::all())
        .build();
    let o_shape = o.borrow().shape().clone();

    function.call(&JsValue::undefined(), &[o.clone().into()], context)?;

    assert_eq!(code.ic[0].weak_count(), 1);
    assert_eq!(
        code.ic[0]
            .extra
            .borrow()
            .as_ref()
            .expect("weak shape cache")
            .entries[0]
            .shape
            .upgrade()
            .unwrap()
            .to_addr_usize(),
        o_shape.to_addr_usize()
    );

    Ok(())
}

#[test]
fn get_property_by_name_set_inline_cache_on_property_load() -> JsResult<()> {
    let context = &mut Context::default();
    let function = context.eval(Source::from_bytes("(function (o) { o.test = 30; })"))?;
    let (function, code) = get_codeblock(&function).unwrap();

    assert_eq!(code.ic.len(), 1);
    assert_eq!(code.ic[0].weak_count(), 0);

    let o = ObjectInitializer::new(context)
        .property(js_string!("test"), 0, Attribute::all())
        .build();
    let o_shape = o.borrow().shape().clone();

    function.call(&JsValue::undefined(), &[o.clone().into()], context)?;

    assert_eq!(code.ic[0].weak_count(), 1);
    assert_eq!(
        code.ic[0]
            .extra
            .borrow()
            .as_ref()
            .expect("weak shape cache")
            .entries[0]
            .shape
            .upgrade()
            .unwrap()
            .to_addr_usize(),
        o_shape.to_addr_usize()
    );

    Ok(())
}

#[test]
fn test_polymorphic_inline_cache() -> JsResult<()> {
    let context = &mut Context::default();
    let function = context.eval(Source::from_bytes("(function (o) { return o.test; })"))?;
    let (function, code) = get_codeblock(&function).unwrap();

    assert_eq!(code.ic.len(), 1);
    assert_eq!(code.ic[0].weak_count(), 0);
    assert!(!code.ic[0].megamorphic.get());

    let shapes = vec![
        ObjectInitializer::new(context)
            .property(js_string!("test"), 1, Attribute::all())
            .build(),
        ObjectInitializer::new(context)
            .property(js_string!("a"), 2, Attribute::all())
            .property(js_string!("test"), 3, Attribute::all())
            .build(),
        ObjectInitializer::new(context)
            .property(js_string!("b"), 4, Attribute::all())
            .property(js_string!("test"), 5, Attribute::all())
            .build(),
        ObjectInitializer::new(context)
            .property(js_string!("c"), 6, Attribute::all())
            .property(js_string!("test"), 7, Attribute::all())
            .build(),
    ];

    for o in &shapes {
        function.call(&JsValue::undefined(), &[o.clone().into()], context)?;
    }

    assert_eq!(code.ic[0].weak_count(), 4);
    assert!(!code.ic[0].megamorphic.get());

    Ok(())
}

#[test]
fn test_megamorphic_inline_cache() -> JsResult<()> {
    let context = &mut Context::default();
    let function = context.eval(Source::from_bytes("(function (o) { return o.test; })"))?;
    let (function, code) = get_codeblock(&function).unwrap();

    let shapes = vec![
        ObjectInitializer::new(context)
            .property(js_string!("test"), 1, Attribute::all())
            .build(),
        ObjectInitializer::new(context)
            .property(js_string!("a"), 1, Attribute::all())
            .property(js_string!("test"), 1, Attribute::all())
            .build(),
        ObjectInitializer::new(context)
            .property(js_string!("b"), 1, Attribute::all())
            .property(js_string!("test"), 1, Attribute::all())
            .build(),
        ObjectInitializer::new(context)
            .property(js_string!("c"), 1, Attribute::all())
            .property(js_string!("test"), 1, Attribute::all())
            .build(),
        ObjectInitializer::new(context)
            .property(js_string!("d"), 1, Attribute::all())
            .property(js_string!("test"), 1, Attribute::all())
            .build(),
    ];

    for o in &shapes {
        function.call(&JsValue::undefined(), &[o.clone().into()], context)?;
    }

    assert_eq!(code.ic[0].weak_count(), 0);
    assert!(code.ic[0].megamorphic.get());

    // Regression check: repeated miss should remain empty
    let o6 = ObjectInitializer::new(context)
        .property(js_string!("e"), 1, Attribute::all())
        .property(js_string!("test"), 1, Attribute::all())
        .build();
    function.call(&JsValue::undefined(), &[o6.clone().into()], context)?;
    assert_eq!(code.ic[0].weak_count(), 0);
    assert!(code.ic[0].megamorphic.get());

    Ok(())
}

#[test]
fn packed_data_slot_is_lossless_and_declines_unsupported_entries() {
    use super::{DataSlot, Slot};
    let mut slot = Slot {
        index: DataSlot::LIMIT - 1,
        attributes: SlotAttributes::WRITABLE | SlotAttributes::ENUMERABLE | SlotAttributes::FOUND,
    };
    let packed = DataSlot::new(u32::MAX, slot).unwrap();
    assert_eq!(packed.layout, u32::MAX);
    assert_eq!(packed.unpack(), slot);
    assert!(DataSlot::new(0, slot).is_none());
    slot.index += 1;
    assert!(DataSlot::new(1, slot).is_none());
    slot.index = 3;
    for flag in [
        SlotAttributes::GET,
        SlotAttributes::SET,
        SlotAttributes::PROTOTYPE,
    ] {
        let special = Slot {
            attributes: flag,
            ..slot
        };
        assert!(DataSlot::new(1, special).is_none());
    }
    assert_eq!(size_of::<DataSlot>(), 8);
    assert!(size_of::<super::InlineCache>() <= 64);
}

#[test]
fn immutable_receivers_do_not_allocate_weak_records() -> JsResult<()> {
    let context = &mut Context::default();
    let read = context.eval(Source::from_bytes("(o => o.test)"))?;
    let (read, code) = get_codeblock(&read).unwrap();
    let ic = &code.ic[0];
    for (index, src) in [
        "({test:1})",
        "({a:0,test:2})",
        "({b:0,test:3})",
        "({d:0,e:0,test:4})",
    ]
    .into_iter()
    .enumerate()
    {
        let o = context.eval(Source::from_bytes(src))?;
        let v = read.call(&JsValue::undefined(), std::slice::from_ref(&o), context)?;
        assert_eq!(v.as_number(), Some((index + 1) as f64));
        let obj = o.as_object().unwrap();
        let object = obj.borrow();
        let shape = object.shape();
        assert_ne!(shape.shared_layout_id(), 0);
        let cached = ic.own_data(shape).expect("immutable data slot");
        let actual = shape.lookup(&js_string!("test").into()).unwrap();
        assert_eq!(cached.index, actual.index);
        assert_eq!(
            cached
                .attributes
                .difference(SlotAttributes::INLINE_CACHE_BITS),
            actual
                .attributes
                .difference(SlotAttributes::INLINE_CACHE_BITS)
        );
        assert_eq!(ic.direct_count(), index + 1);
        assert!(ic.extra.borrow().is_none());
        assert!(!ic.megamorphic.get());
    }
    Ok(())
}

#[test]
fn prototype_slot_reads_live_values_and_invalidates_on_redefinition() -> JsResult<()> {
    let context = &mut Context::default();
    let read = context.eval(Source::from_bytes("(o => o.test)"))?;
    let (read, code) = get_codeblock(&read).unwrap();
    let receiver = context.eval(Source::from_bytes("[]"))?;
    let prototype = context.intrinsics().constructors().array().prototype();
    let key = js_string!("test");
    prototype.set(key.clone(), 1, true, context)?;
    let lookup =
        |ctx: &mut Context| read.call(&JsValue::undefined(), std::slice::from_ref(&receiver), ctx);
    assert_eq!(lookup(context)?.as_number(), Some(1.0));
    let cache = &code.ic[0];
    let obj = receiver.as_object().unwrap();
    let shape = obj.borrow().shape().clone();
    assert!(cache.extra.borrow().is_none());
    assert!(cache.own_data(&shape).is_none());
    assert_eq!(
        cache.read_prototype(&shape).unwrap().0.as_number(),
        Some(1.0)
    );

    prototype.set(key.clone(), 2, true, context)?;
    assert_eq!(
        cache.read_prototype(&shape).unwrap().0.as_number(),
        Some(2.0)
    );
    prototype.set(js_string!("other"), 3, true, context)?;
    assert!(cache.read_prototype(&shape).is_none());
    assert_eq!(lookup(context)?.as_number(), Some(2.0));
    context.eval(Source::from_bytes(
        "Object.defineProperty(Array.prototype,'test',{get(){return this.length + 4}, configurable:true})",
    ))?;
    assert!(cache.read_prototype(&shape).is_none());
    assert_eq!(lookup(context)?.as_number(), Some(4.0));
    assert!(cache.read_prototype(&shape).unwrap().1);
    prototype.delete_property_or_throw(key, context)?;
    assert!(lookup(context)?.is_undefined());
    Ok(())
}

#[test]
fn intrinsic_tags_are_attached_to_function_objects() -> JsResult<()> {
    use crate::native_function::{BuiltinFastTag as Tag, NativeFunctionObject};
    let ctx = &mut Context::default();
    assert_eq!(size_of::<Tag>(), 1);
    for (source, expected) in [
        ("Array.prototype.push", Tag::ArrayPush),
        ("Array.prototype.pop", Tag::ArrayPop),
        ("Map.prototype.get", Tag::MapGet),
        ("Map.prototype.set", Tag::MapSet),
        ("Map.prototype.has", Tag::MapHas),
        ("Map.prototype.delete", Tag::MapDelete),
        ("Set.prototype.add", Tag::SetAdd),
        ("Set.prototype.has", Tag::SetHas),
        ("Array.prototype.shift", Tag::None),
        (
            "Object.defineProperty(Math.abs, 'name', {value:'push'})",
            Tag::None,
        ),
    ] {
        let func = ctx.eval(Source::from_bytes(source))?.as_object().unwrap();
        assert_eq!(
            func.downcast_ref::<NativeFunctionObject>()
                .unwrap()
                .fast_tag,
            expected
        );
    }
    Ok(())
}
