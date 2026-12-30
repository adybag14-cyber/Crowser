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

/// Own data layouts are immutable and have non-recycled, nonzero IDs.
/// A direct hit needs no address hint, object, or weak reference. If the
/// slot cannot be represented exactly, the ordinary weak cache handles it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct DataSlot {
    layout: u32,
    packed: u32,
}
impl DataSlot {
    const LIMIT: u32 = 1 << 24;
    fn new(layout: u32, slot: Slot) -> Option<Self> {
        (layout != 0
            && slot.index < Self::LIMIT
            && !slot.attributes.contains(SlotAttributes::PROTOTYPE)
            && !slot.attributes.is_accessor_descriptor())
        .then_some(Self {
            layout,
            packed: slot.index | (u32::from(slot.attributes.bits()) << 24),
        })
    }
    #[inline(always)]
    fn unpack(self) -> Slot {
        Slot {
            index: self.packed & (Self::LIMIT - 1),
            attributes: SlotAttributes::from_bits_retain((self.packed >> 24) as u8),
        }
    }
}

/// Nothing in a direct data slot needs tracing. A site with only those
/// hits never has to allocate a weak shape record or a prototype path.
#[derive(Clone, Debug, Trace, Finalize, Default)]
struct Extra {
    entries: ThinVec<CacheEntry>,
    path: Option<Box<PrototypePath>>,
    addition: Option<Box<Addition>>,
    record: Option<Box<Addition>>,
}

/// An inline cache entry for a property access.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct InlineCache {
    /// The property that is accessed.
    pub(crate) name: JsString,

    /// Most sites read or write a single unchanging data-property layout.
    #[unsafe_ignore_trace]
    data: [Cell<DataSlot>; PIC_CAPACITY],
    extra: GcRefCell<Option<Box<Extra>>>,
    #[unsafe_ignore_trace]
    megamorphic: Cell<bool>,
    #[unsafe_ignore_trace]
    path_changes: Cell<u8>,
}

impl fmt::Display for InlineCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "(name:{} entries:", self.name.display_escaped())?;
        if self.megamorphic.get() {
            return write!(f, "(megamorphic))");
        }
        let extra = self.extra.borrow();
        let weak = extra
            .iter()
            .flat_map(|e| e.entries.iter().map(|e| e.shape.to_addr_usize()));
        let ids = self
            .data
            .iter()
            .map(|v| v.get().layout)
            .filter(|&id| id != 0);
        write!(
            f,
            "(layouts [{}] weak [{:#x}]))",
            ids.format(", "),
            weak.format(", ")
        )
    }
}
impl InlineCache {
    pub(crate) fn new(name: JsString) -> Self {
        Self {
            name,
            data: Default::default(),
            extra: GcRefCell::new(None),
            megamorphic: Cell::new(false),
            path_changes: Cell::new(0),
        }
    }
    #[inline]
    fn weak_count(&self) -> usize {
        self.extra.borrow().as_ref().map_or(0, |e| e.entries.len())
    }
    #[inline]
    fn direct_count(&self) -> usize {
        self.data.iter().take_while(|s| s.get().layout != 0).count()
    }
    fn become_megamorphic(&self) {
        self.megamorphic.set(true);
        if let Some(extra) = self.extra.borrow_mut().as_mut() {
            extra.entries = ThinVec::new();
        }
        // Keep two direct slots for a subsequent stable phase.
        for item in &self.data[2..] {
            item.set(DataSlot::default());
        }
    }

    /// Commit a whole sequence of plain own data fields only when the
    /// original receiver and every prototype still agree on all names.
    /// A changed prototype can install a setter or a read-only property.
    pub(crate) fn record_shape(
        &self,
        shape: &Shape,
        caches: &[Self],
        fields: &[usize],
    ) -> Option<Shape> {
        if !shape.is_shared() {
            return None;
        }
        if let Some(guard) = self
            .extra
            .borrow()
            .as_ref()
            .and_then(|e| e.record.as_deref())
            && guard.source.matches(shape)
            && guard.parents_match(shape)
            && let Some(final_shape) = guard.destination.upgrade()
        {
            return Some(final_shape);
        }
        self.prepare_record(shape, caches, fields)
    }
    #[inline(never)]
    fn prepare_record(&self, shape: &Shape, caches: &[Self], fields: &[usize]) -> Option<Shape> {
        if self.path_changes.get() >= 8 {
            return None;
        }
        self.path_changes.set(self.path_changes.get() + 1);
        let mut names = Vec::with_capacity(fields.len());
        for &site in fields {
            let key: PropertyKey = caches[site].name.clone().into();
            if !matches!(key, PropertyKey::String(_)) {
                return None;
            }
            names.push(key);
        }
        let mut parents = Vec::with_capacity(2);
        let mut proto = shape.prototype();
        while let Some(obj) = proto {
            if parents.len() >= 6 || !obj.ordinary_set_path() {
                return None;
            }
            let data = obj.try_borrow().ok()?;
            let parent = data.shape();
            if names.iter().any(|name| parent.lookup(name).is_some()) {
                return None;
            }
            parents.push(LayoutGuard::capture(parent));
            proto = parent.prototype();
        }
        let mut target = shape.clone();
        for (i, key) in names.into_iter().enumerate() {
            if target.lookup(&key).is_some() {
                return None;
            }
            let entry = crate::object::shape::shared_shape::TransitionKey {
                property_key: key.clone(),
                attributes: SlotAttributes::WRITABLE
                    | SlotAttributes::CONFIGURABLE
                    | SlotAttributes::ENUMERABLE,
            };
            target = target.insert_property_transition(entry);
            if !target.is_shared() || target.lookup(&key)?.index as usize != i {
                return None;
            }
        }
        let guard = Addition {
            source: LayoutGuard::capture(shape),
            parents,
            destination: (&target).into(),
        };
        self.extra
            .borrow_mut()
            .get_or_insert_with(Default::default)
            .record = Some(Box::new(guard));
        Some(target)
    }

    /// Return the shared shape for adding this name to an extensible
    /// ordinary receiver. Its *whole* prototype chain must still agree
    /// that the name is absent. Even a late non-writable property or
    /// inherited setter must go through the regular Set algorithm.
    pub(crate) fn append_shape(&self, shape: &Shape) -> Option<Shape> {
        if !shape.is_shared() {
            return None;
        }
        if let Some(guard) = self
            .extra
            .borrow()
            .as_ref()
            .and_then(|e| e.addition.as_deref())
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
            self.extra
                .borrow_mut()
                .get_or_insert_with(Default::default)
                .addition = Some(Box::new(Addition {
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
        self.extra
            .borrow_mut()
            .get_or_insert_with(Default::default)
            .path = Some(Box::new(PrototypePath {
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
        let cache = self.extra.borrow();
        let path = cache.as_ref()?.path.as_deref()?;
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
        let cached = self.extra.borrow();
        let path = cached.as_ref()?.path.as_deref()?;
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

    fn remember_data(&self, shape: &Shape, slot: Slot) -> bool {
        let Some(data) = DataSlot::new(shape.shared_layout_id(), slot) else {
            return false;
        };
        // Do not charge repeated calls for the same layout against capacity.
        let mut index = self
            .data
            .iter()
            .position(|x| {
                let old = x.get();
                old.layout == data.layout || old.layout == 0
            })
            .unwrap_or(PIC_CAPACITY);
        if !self.megamorphic.get()
            && (index == PIC_CAPACITY
                || (self.data[index].get().layout == 0
                    && index + self.weak_count() >= PIC_CAPACITY))
        {
            self.become_megamorphic();
        }
        if self.megamorphic.get() {
            index = index.min(1);
        }
        for i in (1..=index).rev() {
            self.data[i].set(self.data[i - 1].get());
        }
        self.data[0].set(data);
        true
    }

    pub(crate) fn set(&self, shape: &Shape, slot: Slot) {
        if self.megamorphic.get() {
            // Immutable stamps hold no heap references. Two can
            // still cover a later stable phase.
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
        if self.remember_data(shape, slot) {
            return;
        }
        let mut extra = self.extra.borrow_mut();
        let entries = &mut extra.get_or_insert_with(Default::default).entries;
        let address = shape.to_addr_usize();
        entries.retain(|entry| entry.address != address && entry.shape.is_live());

        // Add a new entry if there's space.
        if entries.len() + self.direct_count() >= PIC_CAPACITY {
            drop(extra);
            self.become_megamorphic();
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

    /// The zero ID denotes unversioned layouts, never a hit.
    #[inline(always)]
    pub(crate) fn own_data(&self, shape: &Shape) -> Option<Slot> {
        let id = shape.shared_layout_id();
        if id == 0 {
            return None;
        }
        for item in &self.data {
            let entry = item.get();
            if entry.layout == id {
                return Some(entry.unpack());
            }
            if entry.layout == 0 {
                return None;
            }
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
        let extra = self.extra.borrow();
        let entry = extra
            .as_ref()?
            .entries
            .iter()
            .find(|e| e.address == address && e.shape.is_live())?;
        let slot = entry.slot;
        if (shape.is_unique() || slot.attributes.contains(SlotAttributes::PROTOTYPE))
            && !self.valid_slot(shape, slot)
        {
            return None;
        }
        // These are accessors, inherited or unversioned slots, or data
        // slots whose indices exceed the compact representation.
        Some((shape, slot))
    }
}
