use arrayvec::ArrayVec;
use itertools::Itertools;
use std::{cell::Cell, fmt};

use boa_gc::GcRefCell;
use boa_macros::{Finalize, Trace};

use crate::{
    JsString,
    object::shape::{
        Shape, WeakShape,
        slot::{Slot, SlotAttributes},
    },
};

#[cfg(test)]
mod tests;

pub(crate) const PIC_CAPACITY: usize = 4;

/// A cached shape-to-slot mapping for a polymorphic inline cache.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct CacheEntry {
    /// A weak reference is kept to the shape to avoid the shape preventing deallocation.
    pub(crate) shape: WeakShape,
    /// Identity hint only. Never dereferenced and never trusted on its own.
    #[unsafe_ignore_trace]
    address: usize,
    #[unsafe_ignore_trace]
    pub(crate) slot: Slot,
}

/// An inline cache entry for a property access.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct InlineCache {
    /// The property that is accessed.
    pub(crate) name: JsString,

    /// Multiple cached shape-to-slot entries.
    pub(crate) entries: GcRefCell<ArrayVec<CacheEntry, PIC_CAPACITY>>,

    /// Whether this access site has seen too many shapes and should no longer be cached.
    #[unsafe_ignore_trace]
    pub(crate) megamorphic: Cell<bool>,
}

impl fmt::Display for InlineCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "(name:{} entries:", self.name.display_escaped())?;

        if self.megamorphic.get() {
            return write!(f, "(megamorphic))");
        }

        let entries = self.entries.borrow();
        let entries = entries.iter().map(|e| e.shape.to_addr_usize()).format(", ");

        write!(f, "({entries:#x}))")
    }
}

impl InlineCache {
    pub(crate) fn new(name: JsString) -> Self {
        Self {
            name,
            entries: GcRefCell::new(ArrayVec::new()),
            megamorphic: Cell::new(false),
        }
    }

    pub(crate) fn set(&self, shape: &Shape, slot: Slot) {
        if self.megamorphic.get() {
            return;
        }

        // An accessor can reenter JS and replace or remove itself before
        // the slow lookup returns. Check the slot against the post-call shape.
        if slot.attributes.contains(SlotAttributes::PROTOTYPE)
            && shape.lookup(&self.name.clone().into()).is_some()
        {
            return;
        }
        if slot.attributes.is_accessor_descriptor() && !self.valid_slot(shape, slot) {
            return;
        }
        let mut entries = self.entries.borrow_mut();
        let address = shape.to_addr_usize();
        entries.retain(|entry| entry.address != address && entry.shape.is_live());

        // Add a new entry if there's space.
        if entries
            .try_push(CacheEntry {
                shape: shape.into(),
                address,
                slot,
            })
            .is_err()
        {
            // Polymorphic cache is full, transition to megamorphic.
            self.megamorphic.set(true);
            entries.clear();
        }
    }

    fn valid_slot(&self, shape: &Shape, slot: Slot) -> bool {
        let key = self.name.clone().into();
        let local = if slot.attributes.contains(SlotAttributes::PROTOTYPE) {
            // Unique shapes can acquire a new own property in place.
            if shape.is_unique() && shape.lookup(&key).is_some() {
                return false;
            }
            shape
                .prototype()
                .and_then(|p| p.borrow().shape().lookup(&key))
        } else {
            shape.lookup(&key)
        };
        local.is_some_and(|s| {
            s.index == slot.index
                && s.attributes.difference(SlotAttributes::INLINE_CACHE_BITS)
                    == slot
                        .attributes
                        .difference(SlotAttributes::INLINE_CACHE_BITS)
        })
    }

    /// Borrow the receiver's already-rooted shape. Boa's collector does
    /// not relocate live objects, so equality plus liveness identifies it
    /// without cloning an upgraded GC handle on every property access.
    #[inline]
    pub(crate) fn get<'a>(&self, shape: &'a Shape) -> Option<(&'a Shape, Slot)> {
        if self.megamorphic.get() {
            return None;
        }
        let address = shape.to_addr_usize();
        let entries = self.entries.borrow();
        let entry = entries
            .iter()
            .find(|e| e.address == address && e.shape.is_live())?;
        let slot = entry.slot;
        if slot.attributes.contains(SlotAttributes::PROTOTYPE) && !self.valid_slot(shape, slot) {
            return None;
        }
        Some((shape, slot))
    }
}
