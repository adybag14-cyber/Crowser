use itertools::Itertools;
use std::{cell::Cell, fmt};
use thin_vec::ThinVec;

use boa_gc::GcRefCell;
use boa_macros::{Finalize, Trace};

use crate::{
    JsObject, JsString, JsValue,
    object::shape::{
        Shape, WeakShape,
        slot::{Slot, SlotAttributes},
    },
    property::PropertyKey,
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

/// A prototype path contains no live property values. Every shape must
/// still match, including in-place changes of otherwise unique shapes.
#[derive(Clone, Debug, Trace, Finalize)]
struct LayoutGuard {
    shape: WeakShape,
    shared_id: u32,
    #[unsafe_ignore_trace]
    address: usize,
    revision: u64,
}

impl LayoutGuard {
    fn capture(shape: &Shape) -> Self {
        Self {
            shape: shape.into(),
            shared_id: shape.shared_layout_id(),
            address: shape.to_addr_usize(),
            revision: shape.revision(),
        }
    }

    #[inline]
    fn matches(&self, shape: &Shape) -> bool {
        if self.shared_id != 0 {
            return self.shared_id == shape.shared_layout_id();
        }
        self.address == shape.to_addr_usize()
            && self.revision != u64::MAX
            && self.revision == shape.revision()
            && self.shape.is_live()
    }
}

#[derive(Clone, Debug, Trace, Finalize)]
struct PrototypePath {
    base: LayoutGuard,
    parents: Vec<LayoutGuard>,
    // None means a complete, verified chain ending at a null prototype.
    #[unsafe_ignore_trace]
    slot: Option<Slot>,
}

/// A repeated field initialization may reuse a shape transition, never
/// the value being stored. Neither source nor destination roots an object.
#[derive(Clone, Debug, Trace, Finalize)]
struct Addition {
    source: LayoutGuard,
    parents: Vec<LayoutGuard>,
    destination: WeakShape,
}
impl Addition {
    fn parents_match(&self, shape: &Shape) -> bool {
        let mut parent = shape.prototype();
        for guard in &self.parents {
            let Some(obj) = parent else {
                return false;
            };
            if !obj.ordinary_set_path() {
                return false;
            }
            let Ok(obj) = obj.try_borrow() else {
                return false;
            };
            if !guard.matches(obj.shape()) {
                return false;
            }
            parent = obj.shape().prototype();
        }
        parent.is_none()
    }
}

/// An inline cache entry for a property access.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct InlineCache {
    /// The property that is accessed.
    pub(crate) name: JsString,

    /// Last ordinary own data slot. The stamp contains no pointer or value.
    #[unsafe_ignore_trace]
    direct: Cell<Option<(std::num::NonZeroU32, Slot)>>,

    /// Keep a second immutable layout local for alternating receivers.
    #[unsafe_ignore_trace]
    alternate: Cell<Option<(std::num::NonZeroU32, Slot)>>,

    /// Cold sites have no entries. Grow the weak guards on demand rather
    /// than embedding space for four guards in every compiled access site.
    pub(crate) entries: GcRefCell<ThinVec<CacheEntry>>,

    /// Stop adding weak entries after this access site becomes megamorphic.
    #[unsafe_ignore_trace]
    pub(crate) megamorphic: Cell<bool>,
    path: GcRefCell<Option<Box<PrototypePath>>>,
    addition: GcRefCell<Option<Box<Addition>>>,
    #[unsafe_ignore_trace]
    path_changes: Cell<u8>,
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
            direct: Cell::new(None),
            alternate: Cell::new(None),
            entries: GcRefCell::new(ThinVec::new()),
            megamorphic: Cell::new(false),
            path: GcRefCell::new(None),
            addition: GcRefCell::new(None),
            path_changes: Cell::new(0),
        }
    }

    /// Return the shared shape for adding this name to an extensible
    /// ordinary receiver. Its *whole* prototype chain must still agree
    /// that the name is absent. Even a late non-writable property or
    /// inherited setter must go through the regular Set algorithm.
    pub(crate) fn append_shape(&self, shape: &Shape) -> Option<Shape> {
        if !shape.is_shared() {
            return None;
        }
        if let Some(guard) = self.addition.borrow().as_ref()
            && guard.source.matches(shape)
            && guard.parents_match(shape)
            && let Some(result) = guard.destination.upgrade()
        {
            return Some(result);
        }
        if self.path_changes.get() >= 8 {
            return None;
        }
        self.path_changes.set(self.path_changes.get() + 1);
        let key: PropertyKey = self.name.clone().into();
        if !matches!(key, PropertyKey::String(_)) || shape.lookup(&key).is_some() {
            return None;
        }
        let mut parent = shape.prototype();
        let mut parents = Vec::with_capacity(2);
        while let Some(obj) = parent {
            if parents.len() >= 6 || !obj.ordinary_set_path() {
                return None;
            }
            let obj = obj.try_borrow().ok()?;
            let ancestor = obj.shape();
            if ancestor.lookup(&key).is_some() {
                return None;
            }
            parents.push(LayoutGuard::capture(ancestor));
            parent = ancestor.prototype();
        }
        let target =
            shape.insert_property_transition(crate::object::shape::shared_shape::TransitionKey {
                property_key: key,
                attributes: SlotAttributes::WRITABLE
                    | SlotAttributes::CONFIGURABLE
                    | SlotAttributes::ENUMERABLE,
            });
        if target.is_shared() {
            *self.addition.borrow_mut() = Some(Box::new(Addition {
                source: LayoutGuard::capture(shape),
                parents,
                destination: (&target).into(),
            }));
        }
        Some(target)
    }

    /// Capture a short ordinary chain after a slow lookup. Reread the
    /// chain because the getter may have mutated it before returning.
    /// Stop specializing sites that keep changing owners.
    pub(crate) fn remember_path(&self, object: &JsObject, key: &PropertyKey) {
        if self.path_changes.get() >= 8
            || !matches!(key, PropertyKey::String(_))
            || !object.ordinary_name_lookup()
        {
            return;
        }
        self.path_changes.set(self.path_changes.get() + 1);
        let borrowed = object.borrow();
        let base = borrowed.shape();
        if base.lookup(key).is_some() {
            return;
        }
        let mut parents = Vec::new();
        let mut current = base.prototype();
        let slot = loop {
            let Some(object) = current else { break None };
            if parents.len() == 8 || !object.ordinary_name_lookup() {
                return;
            }
            let Ok(parent) = object.try_borrow() else {
                return;
            };
            let shape = parent.shape();
            if parents.is_empty() {
                parents.reserve_exact(1);
            }
            parents.push(LayoutGuard::capture(shape));
            if let Some(slot) = shape.lookup(key) {
                break Some(slot);
            }
            current = shape.prototype();
        };
        *self.path.borrow_mut() = Some(Box::new(PrototypePath {
            base: LayoutGuard::capture(base),
            parents,
            slot,
        }));
    }

    /// Read the current setter from the guarded owner. Every object on a
    /// cached write path must still use OrdinarySet. A changed receiver,
    /// accessor, missing setter or exotic parent needs the full operation.
    /// No object borrow is held while invoking the returned function.
    pub(crate) fn inherited_setter(&self, object: &JsObject, shape: &Shape) -> Option<JsObject> {
        let cache = self.path.borrow();
        let path = cache.as_ref()?;
        let slot = path.slot?;
        if !slot.attributes.has_set() || !path.base.matches(shape) || !object.ordinary_set_path() {
            return None;
        }
        let mut current = shape.prototype()?;
        for (i, guard) in path.parents.iter().enumerate() {
            if !current.ordinary_set_path() {
                return None;
            }
            let next = {
                let owner = current.try_borrow().ok()?;
                if !guard.matches(owner.shape()) {
                    return None;
                }
                if i + 1 == path.parents.len() {
                    return owner
                        .properties()
                        .storage
                        .get(slot.index as usize + 1)?
                        .as_callable();
                }
                owner.shape().prototype()?
            };
            current = next;
        }
        None
    }

    /// Return a fresh data value or getter, never invoke JS with a live
    /// borrow. The receiver can share its shape with an exotic object.
    pub(crate) fn read_path(&self, object: &JsObject, shape: &Shape) -> Option<(JsValue, bool)> {
        let cached = self.path.borrow();
        let path = cached.as_ref()?;
        if !path.base.matches(shape) || !object.ordinary_name_lookup() {
            return None;
        }
        if path.parents.is_empty() {
            return (path.slot.is_none() && shape.prototype().is_none())
                .then(|| (JsValue::undefined(), false));
        }
        let mut current = shape.prototype()?;
        for (i, guard) in path.parents.iter().enumerate() {
            if !current.ordinary_name_lookup() {
                return None;
            }
            let next = {
                let parent = current.try_borrow().ok()?;
                if !guard.matches(parent.shape()) {
                    return None;
                }
                if i + 1 == path.parents.len() {
                    let Some(slot) = path.slot else {
                        return parent
                            .shape()
                            .prototype()
                            .is_none()
                            .then(|| (JsValue::undefined(), false));
                    };
                    let attrs = slot.attributes;
                    if attrs.is_accessor_descriptor() && !attrs.has_get() {
                        return Some((JsValue::undefined(), false));
                    }
                    let value = parent
                        .properties()
                        .storage
                        .get(slot.index as usize)?
                        .clone();
                    return Some((value, attrs.has_get()));
                }
                parent.shape().prototype()?
            };
            current = next;
        }
        None
    }

    #[inline]
    fn remember_data(&self, shape: &Shape, slot: Slot) {
        if !slot.attributes.contains(SlotAttributes::PROTOTYPE)
            && !slot.attributes.is_accessor_descriptor()
            && let Some(id) = std::num::NonZeroU32::new(shape.shared_layout_id())
        {
            if self.direct.get().is_some_and(|(saved, _)| saved != id) {
                self.alternate.set(self.direct.get());
            }
            self.direct.set(Some((id, slot)));
        }
    }

    pub(crate) fn set(&self, shape: &Shape, slot: Slot) {
        if self.megamorphic.get() {
            // Shared own-data layouts are immutable. The two stamps hold
            // no heap references and can still cover a later stable phase.
            // Prototype, unique and accessor cases keep using full lookup.
            self.remember_data(shape, slot);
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
        self.remember_data(shape, slot);
        let mut entries = self.entries.borrow_mut();
        let address = shape.to_addr_usize();
        entries.retain(|entry| entry.address != address && entry.shape.is_live());

        // Add a new entry if there's space.
        if entries.len() == PIC_CAPACITY {
            self.megamorphic.set(true);
            *entries = ThinVec::new();
        } else {
            entries.reserve_exact(1);
            entries.push(CacheEntry {
                shape: shape.into(),
                address,
                slot,
            });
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

    /// Only the two immutable own-data stamps can be used without a
    /// prototype walk or getter call. Zero never matches a saved layout.
    #[inline(always)]
    pub(crate) fn own_data(&self, shape: &Shape) -> Option<Slot> {
        let layout = shape.shared_layout_id();
        if let Some((id, slot)) = self.direct.get()
            && id.get() == layout
        {
            return Some(slot);
        }
        if let Some((id, slot)) = self.alternate.get()
            && id.get() == layout
        {
            return Some(slot);
        }
        None
    }

    /// Reuse the receiver's rooted shape while its object is borrowed.
    #[inline]
    pub(crate) fn get<'a>(&self, shape: &'a Shape) -> Option<(&'a Shape, Slot)> {
        if let Some(slot) = self.own_data(shape) {
            return Some((shape, slot));
        }
        self.lookup_other_layout(shape)
    }

    // Keep weak upgrades, scans and prototype revalidation out of the
    // single-layout hit. The slow path can promote a new own data slot.
    #[inline(never)]
    fn lookup_other_layout<'a>(&self, shape: &'a Shape) -> Option<(&'a Shape, Slot)> {
        if self.megamorphic.get() {
            return None;
        }
        let address = shape.to_addr_usize();
        let entries = self.entries.borrow();
        let entry = entries
            .iter()
            .find(|e| e.address == address && e.shape.is_live())?;
        let slot = entry.slot;
        if (shape.is_unique() || slot.attributes.contains(SlotAttributes::PROTOTYPE))
            && !self.valid_slot(shape, slot)
        {
            return None;
        }
        self.remember_data(shape, slot);
        Some((shape, slot))
    }
}
