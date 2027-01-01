//! This module implements the `ForInIterator` object.
//!
//! More information:
//!  - [ECMAScript reference][spec]
//!
//! [spec]: https://tc39.es/ecma262/#sec-for-in-iterator-objects

use crate::{
    Context, JsResult, JsValue,
    object::{
        JsObject, internal_methods::InternalMethodPropertyContext, shape::slot::SlotAttributes,
    },
    property::PropertyKey,
};
use boa_gc::{Finalize, Trace};
use rustc_hash::FxHashSet;

/// The `ForInIterator` object represents an iteration over some specific object.
/// It implements the iterator protocol.
///
/// More information:
///  - [ECMAScript reference][spec]
///
/// [spec]: https://tc39.es/ecma262/#sec-for-in-iterator-objects
#[derive(Debug, Default, Clone, Finalize, Trace)]
pub(crate) struct ForInIterator {
    slow: Option<Box<Snapshot>>,
    // The initial shared shape is also an immutable snapshot of the
    // original named properties. A cursor avoids building both a key
    // vector and a visited set on the common, single-object path.
    pub(crate) first: Option<crate::object::shape::SharedShape>,
    pub(crate) cursor: usize,
    pub(crate) native_layout: u32,
}

#[derive(Debug, Default, Clone, Finalize, Trace)]
struct Snapshot {
    // PropertyKey holds only a ref-counted string, symbol or integer.
    // The receiver and its prototypes below are GC-managed and traced.
    #[unsafe_ignore_trace]
    visited_keys: FxHashSet<PropertyKey>,
    #[unsafe_ignore_trace]
    remaining_keys: Vec<PropertyKey>,
    snapshot: bool,
    prototypes: FxHashSet<JsObject>,
}

impl ForInIterator {
    /// No JS callbacks. A miss leaves the exact next key for advance().
    pub(crate) fn advance_ordinary(&mut self, object: &JsObject) -> Result<Option<JsValue>, ()> {
        if self.slow.is_some() || !object.is_ordinary() {
            return Err(());
        }
        let data = object.try_borrow().map_err(|_| ())?;
        let shape = data.shape().shared().ok_or(())?;
        if shape.layout_id() == 0 {
            return Err(());
        }
        if self.first.is_none() {
            if data.properties().index_property_keys().next().is_some() {
                return Err(());
            }
            self.first = Some(shape.clone());
        }
        let original = self.first.as_mut().expect("initialized above");
        if original.layout_id() != shape.layout_id() {
            return Err(());
        }
        if let Some(name) = original.next_string(&mut self.cursor)? {
            return Ok(Some(name.into()));
        }
        // Prototype properties can change even when the receiver does not.
        if let Some(proto) = data.shape().shared_prototype() {
            if !proto.is_ordinary() {
                return Err(());
            }
            let proto = proto.try_borrow().map_err(|_| ())?;
            if proto.shape().prototype().is_some()
                || proto.properties().index_property_keys().next().is_some()
                || proto.shape().has_enumerable_string()
            {
                return Err(());
            }
        }
        Ok(None)
    }

    /// Enumerate the keys of each object once, but reread whether each
    /// property exists and is enumerable as the loop advances. This keeps
    /// deletions, non-enumerable shadows and proxy traps observable.
    pub(crate) fn advance(
        &mut self,
        object: &mut JsObject,
        context: &mut Context,
    ) -> JsResult<Option<JsValue>> {
        // The ordinary path needs only a shape and cursor. Allocate the
        // descriptor snapshot and visited sets only after a guard fails.
        self.native_layout = 0;
        let slow = self.slow.get_or_insert_default();
        if let Some(original) = self.first.take() {
            slow.remaining_keys = original.keys();
            slow.visited_keys
                .extend(slow.remaining_keys.drain(..self.cursor));
            slow.remaining_keys.reverse();
            slow.snapshot = true;
        }
        loop {
            if !slow.snapshot {
                let keys = if object.is_ordinary()
                    && object
                        .borrow()
                        .properties()
                        .index_property_keys()
                        .next()
                        .is_none()
                {
                    object.borrow().shape().keys()
                } else {
                    object
                        .__own_property_keys__(&mut InternalMethodPropertyContext::new(context))?
                };
                slow.remaining_keys = keys;
                slow.remaining_keys.reverse();
                slow.snapshot = true;
            }
            while let Some(key) = slow.remaining_keys.pop() {
                if matches!(key, PropertyKey::Symbol(_)) || slow.visited_keys.contains(&key) {
                    continue;
                }
                let enumerable = if object.is_ordinary() && matches!(key, PropertyKey::String(_)) {
                    object
                        .borrow()
                        .shape()
                        .lookup(&key)
                        .map(|s| s.attributes.contains(SlotAttributes::ENUMERABLE))
                } else {
                    object
                        .__get_own_property__(
                            &key,
                            &mut InternalMethodPropertyContext::new(context),
                        )?
                        .map(|d| d.expect_enumerable())
                };
                if let Some(enumerable) = enumerable {
                    slow.visited_keys.insert(key.clone());
                    if enumerable {
                        return Ok(Some(key.into()));
                    }
                }
            }
            let Some(proto) = object.__get_prototype_of__(context)? else {
                return Ok(None);
            };
            // A plain terminal prototype often has only non-enumerable
            // built-ins. There is no ancestor for these properties to hide.
            if proto.is_ordinary() && proto.prototype().is_none() {
                let object = proto.borrow();
                if object.properties().index_property_keys().next().is_none()
                    && !object.shape().has_enumerable_string()
                {
                    return Ok(None);
                }
            }
            if JsObject::equals(&proto, object) || slow.prototypes.contains(&proto) {
                return Ok(None);
            }
            // A proxy may keep supplying a different prototype even when
            // none of them has a single enumerable key.
            if slow.prototypes.len() as u64 >= context.runtime_limits().loop_iteration_limit() {
                return Err(crate::error::RuntimeLimitError::LoopIteration.into());
            }
            let previous = std::mem::replace(object, proto);
            slow.prototypes.insert(previous);
            slow.snapshot = false;
        }
    }
}
