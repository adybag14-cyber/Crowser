//! This module implements the `ArrayIterator` object.
//!
//! More information:
//!  - [ECMAScript reference][spec]
//!
//! [spec]: https://tc39.es/ecma262/#sec-array-iterator-objects

use crate::{
    Context, JsData, JsResult,
    builtins::{
        Array, BuiltInBuilder, IntrinsicObject, JsValue, iterable::create_iter_result_object,
        typed_array::TypedArray,
    },
    context::intrinsics::Intrinsics,
    error::JsNativeError,
    js_string,
    object::JsObject,
    property::{Attribute, PropertyNameKind},
    realm::Realm,
    symbol::JsSymbol,
};
use boa_gc::{Finalize, Trace};

/// The Array Iterator object represents an iteration over an array. It implements the iterator protocol.
///
/// More information:
///  - [ECMAScript reference][spec]
///
/// [spec]: https://tc39.es/ecma262/#sec-array-iterator-objects
#[derive(Debug, Clone, Finalize, Trace, JsData)]
pub(crate) struct ArrayIterator {
    pub(crate) array: JsObject,
    pub(crate) next_index: u64,
    #[unsafe_ignore_trace]
    pub(crate) kind: PropertyNameKind,
    pub(crate) done: bool,
}

impl IntrinsicObject for ArrayIterator {
    fn init(realm: &Realm) {
        let next = BuiltInBuilder::callable_with_object(
            realm,
            realm
                .intrinsics()
                .objects()
                .array_iterator_next()
                .clone()
                .into(),
            Self::next,
        )
        .name(js_string!("next"))
        .length(0)
        .build();
        BuiltInBuilder::with_intrinsic::<Self>(realm)
            .prototype(realm.intrinsics().constructors().iterator().prototype())
            .static_property(
                js_string!("next"),
                next,
                Attribute::WRITABLE | Attribute::CONFIGURABLE | Attribute::NON_ENUMERABLE,
            )
            .static_property(
                JsSymbol::to_string_tag(),
                js_string!("Array Iterator"),
                Attribute::CONFIGURABLE,
            )
            .build();
    }

    fn get(intrinsics: &Intrinsics) -> JsObject {
        intrinsics.objects().iterator_prototypes().array()
    }
}

impl ArrayIterator {
    fn new(array: JsObject, kind: PropertyNameKind) -> Self {
        Self {
            array,
            kind,
            next_index: 0,
            done: false,
        }
    }

    /// `CreateArrayIterator( array, kind )`
    ///
    /// Creates a new iterator over the given array.
    ///
    /// More information:
    ///  - [ECMA reference][spec]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-createarrayiterator
    pub(crate) fn create_array_iterator(
        array: JsObject,
        kind: PropertyNameKind,
        context: &Context,
    ) -> JsValue {
        let array_iterator = JsObject::from_proto_and_data_with_shared_shape(
            context.root_shape(),
            context.intrinsics().objects().iterator_prototypes().array(),
            Self::new(array, kind),
        );
        array_iterator.into()
    }

    /// %ArrayIteratorPrototype%.next( )
    ///
    /// Gets the next result in the array.
    ///
    /// More information:
    ///  - [ECMA reference][spec]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-%arrayiteratorprototype%.next
    pub(crate) fn next(this: &JsValue, _: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        let object = this
            .as_object()
            .ok_or_else(|| JsNativeError::typ().with_message("Expected an array iterator"))?;
        let next = Self::advance(&object, context)?;
        let done = next.is_none();
        Ok(create_iter_result_object(
            next.unwrap_or_default(),
            done,
            context,
        ))
    }

    /// A hole must not advance the cursor before a getter is consulted.
    #[cfg(not(any(feature = "trace", feature = "fuzz")))]
    pub(crate) fn advance_dense(
        object: &JsObject,
        realm: &Realm,
        host: &crate::HostDefined<dyn std::any::Any>,
    ) -> Option<Option<JsValue>> {
        let mut iter = object.downcast_mut::<Self>()?;
        if iter.done {
            return Some(None);
        }
        if !iter.array.is_array() {
            // The private host probe verifies the live length getter,
            // index and existing wrapper. Do not advance on a miss.
            if !matches!(iter.kind, PropertyNameKind::Value)
                || iter.next_index >= u64::from(u32::MAX)
            {
                return None;
            }
            let value = crate::builtins::proxy::Proxy::probe(
                &iter.array,
                &(iter.next_index as u32).into(),
                realm,
                host,
            )?;
            if value.is_some() {
                iter.next_index += 1;
            } else {
                iter.done = true;
            }
            return Some(value);
        }
        if matches!(iter.kind, PropertyNameKind::KeyAndValue) {
            return None;
        }
        let array = iter.array.try_borrow().ok()?;
        let props = array.properties();
        let length = u64::try_from(props.storage.first()?.as_i32()?).ok()?;
        if iter.next_index >= length {
            drop(array);
            iter.done = true;
            return Some(None);
        }
        let value = if matches!(iter.kind, PropertyNameKind::Key) {
            iter.next_index.into()
        } else {
            props.get_dense_property(iter.next_index as u32)?
        };
        drop(array);
        iter.next_index += 1;
        Some(Some(value))
    }

    /// Read the next value without creating an observable result object.
    /// A length accessor can run arbitrary JS, as can an indexed getter.
    /// Keep no borrow of the iterator across either operation.
    pub(crate) fn advance(object: &JsObject, context: &mut Context) -> JsResult<Option<JsValue>> {
        let (array, index, kind) = {
            let iterator = object
                .downcast_ref::<Self>()
                .ok_or_else(|| JsNativeError::typ().with_message("Expected an array iterator"))?;
            if iterator.done {
                return Ok(None);
            }
            (iterator.array.clone(), iterator.next_index, iterator.kind)
        };
        if !array.is_array()
            && !matches!(kind, PropertyNameKind::Key)
            && index < u64::from(u32::MAX)
            && let Some(next) =
                crate::builtins::proxy::Proxy::try_host_next(&array, index as u32, context)
        {
            context.check_runtime_limits()?;
            let mut it = object.downcast_mut::<Self>().expect("checked iterator");
            let Some(value) = next else {
                it.done = true;
                return Ok(None);
            };
            it.next_index = index + 1;
            drop(it);
            return Ok(Some(if matches!(kind, PropertyNameKind::KeyAndValue) {
                Array::create_array_from_list([index.into(), value], context).into()
            } else {
                value
            }));
        }
        let len = if let Some(f) = array.downcast_ref::<TypedArray>() {
            let buf = f.viewed_array_buffer().as_buffer();
            let Some(buf) = buf
                .bytes(std::sync::atomic::Ordering::SeqCst)
                .filter(|buf| !f.is_out_of_bounds(buf.len()))
            else {
                return Err(JsNativeError::typ()
                    .with_message("Cannot get value from out of bounds typed array")
                    .into());
            };

            f.array_length(buf.len())
        } else {
            array.length_of_array_like(context)?
        };

        {
            let mut iterator = object
                .downcast_mut::<Self>()
                .expect("array iterator brand was checked");
            if index >= len {
                iterator.done = true;
                return Ok(None);
            }
            iterator.next_index = index + 1;
        }
        if matches!(kind, PropertyNameKind::Key) {
            return Ok(Some(index.into()));
        }
        // Sparse and missing entries need ordinary prototype/accessor lookup.
        let own = if array.is_array() && index < u64::from(u32::MAX) {
            array.borrow().properties().get_dense_property(index as u32)
        } else {
            None
        };
        let value = match own {
            Some(value) => value,
            None => array.get(index, context)?,
        };
        if matches!(kind, PropertyNameKind::KeyAndValue) {
            return Ok(Some(
                Array::create_array_from_list([index.into(), value], context).into(),
            ));
        }
        Ok(Some(value))
    }
}
