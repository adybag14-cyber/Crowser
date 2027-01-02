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
struct LayoutGuard(u32);

impl LayoutGuard {
    fn capture(shape: &Shape) -> Self {
        Self(shape.layout_id())
    }

    #[inline]
    fn matches(&self, shape: &Shape) -> bool {
        // Exhausting the stamp space disables these paths, never reuses IDs.
        self.0 != 0 && self.0 == shape.layout_id()
    }
}

#[derive(Clone, Debug, Trace, Finalize)]
struct PrototypePath {
    // A weak handle cannot prolong the lifetime of a removed accessor.
    getter: Option<crate::object::WeakJsObject>,
    #[unsafe_ignore_trace]
    epoch: Cell<u64>,
    base: LayoutGuard,
    parents: Vec<LayoutGuard>,
    // None means a complete, verified chain ending at a null prototype.
    #[unsafe_ignore_trace]
    slot: Option<Slot>,
}

impl PrototypePath {
    /// Follow at most eight loans, copying only the final value. No JS
    /// can run here, including when the slot holds an accessor.
    fn read_owner<const SET: bool>(
        &self,
        shape: &Shape,
        guards: &[LayoutGuard],
    ) -> Option<(JsValue, bool)> {
        let (guard, rest) = guards.split_first()?;
        shape.with_prototype(|obj| {
            let obj = obj?;
            let ordinary = if SET {
                obj.ordinary_set_path()
            } else {
                obj.ordinary_name_lookup()
            };
            if !ordinary {
                return None;
            }
            let owner = obj.try_borrow().ok()?;
            if !guard.matches(owner.shape()) {
                return None;
            }
            if !rest.is_empty() {
                return self.read_owner::<SET>(owner.shape(), rest);
            }
            let Some(slot) = self.slot else {
                return owner
                    .shape()
                    .prototype_is(None)
                    .then(|| (JsValue::undefined(), false));
            };
            if !SET && slot.attributes.is_accessor_descriptor() && !slot.attributes.has_get() {
                return Some((JsValue::undefined(), false));
            }
            let index = slot.index as usize + usize::from(SET);
            let value = owner.properties().storage.get(index)?.clone();
            Some((value, slot.attributes.has_get()))
        })
    }
}

/// A repeated field initialization may reuse a shape transition, never
/// the value being stored. Neither source nor destination roots an object.
#[derive(Clone, Debug, Trace, Finalize)]
struct Addition {
    epoch: u64,
    slot: u32,
    source: LayoutGuard,
    parents: Vec<LayoutGuard>,
    destination: WeakShape,
}
impl Addition {
    #[inline]
    fn parents_match(&self, shape: &Shape) -> bool {
        // The captured path is bounded at six hops. Don't clone a GC
        // handle for every ancestor on each field initialization.
        fn matches(shape: &Shape, guards: &[LayoutGuard]) -> bool {
            let Some((guard, rest)) = guards.split_first() else {
                return shape.prototype_is(None);
            };
            shape.with_prototype(|parent| {
                let Some(parent) = parent else {
                    return false;
                };
                if !parent.ordinary_set_path() {
                    return false;
                }
                let Ok(owner) = parent.try_borrow() else {
                    return false;
                };
                guard.matches(owner.shape()) && matches(owner.shape(), rest)
            })
        }
        matches(shape, &self.parents)
    }
}

/// Own data layouts are immutable and have non-recycled, nonzero IDs.
/// A direct hit needs no address hint, object, or weak reference. If the
/// slot cannot be represented exactly, the ordinary weak cache handles it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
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
        .then_some(Self::pack(layout, slot))
    }
    fn pack(layout: u32, slot: Slot) -> Self {
        Self {
            layout,
            packed: slot.index | (u32::from(slot.attributes.bits()) << 24),
        }
    }
    #[inline(always)]
    fn unpack(self) -> Slot {
        Slot {
            index: self.packed & (Self::LIMIT - 1),
            attributes: SlotAttributes::from_bits_retain((self.packed >> 24) as u8),
        }
    }
}

/// Stable feedback storage owned and traced by the code block. Layout zero
/// disables the native path. Publish only after a typed ordinary-object
/// check, so LTO copies of the allocation vtable cannot cause false misses.
#[derive(Clone, Debug, Default, Trace, Finalize)]
#[repr(C)]
pub(super) struct NativeAddition {
    pub(super) layout: u32,
    pub(super) slot: u32,
    pub(super) vtable: usize,
    pub(super) epoch: u64,
    pub(super) target: Option<Box<Shape>>,
}

/// Nothing in a direct data slot needs tracing. A site with only those
/// hits never has to allocate a weak shape record or a prototype path.
#[derive(Clone, Debug, Trace, Finalize, Default)]
struct Extra {
    entries: ThinVec<CacheEntry>,
    path: Option<Box<PrototypePath>>,
    addition: Option<Box<Addition>>,
    // A mapping embeds the address of this box, never its current target.
    pinned: Option<Box<NativeAddition>>,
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
    // The last packed slot can instead describe a prototype read.
    // Its owner stamp fits in the padding, keeping the IC within 64 bytes.
    #[unsafe_ignore_trace]
    proto_owner: Cell<u32>,
    extra: GcRefCell<Option<Box<Extra>>>,
    #[unsafe_ignore_trace]
    megamorphic: Cell<bool>,
    #[unsafe_ignore_trace]
    path_changes: Cell<u8>,
    #[unsafe_ignore_trace]
    pub(crate) has_getter: Cell<bool>,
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
            proto_owner: Cell::new(0),
            extra: GcRefCell::new(None),
            megamorphic: Cell::new(false),
            path_changes: Cell::new(0),
            has_getter: Cell::new(false),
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
        // Keep the existing own data slots. They use non-recycled
        // layout stamps without GC edges even at a megamorphic site.
    }

    /// A previously verified constructor wrote all of these data fields
    /// into a fresh receiver. Recheck the live prototype and every parent
    /// before allocating directly with the final layout.
    pub(super) fn constructor_template(
        &self,
        prototype: &JsObject,
    ) -> Option<crate::object::shape::shared_shape::template::ObjectTemplate> {
        let extra = self.extra.borrow();
        let guard = extra.as_ref()?.record.as_ref()?;
        let shape = guard.destination.upgrade()?;
        if !shape.prototype_is(Some(prototype)) || !guard.parents_match(&shape) {
            return None;
        }
        Some(crate::object::shape::shared_shape::template::ObjectTemplate::new(shape.shared()?))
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
            epoch: u64::MAX,
            slot: u32::MAX,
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

    pub(crate) fn define_data(&self, receiver: &JsValue, value: &JsValue) -> bool {
        receiver.with_object(|obj| {
            if !obj.is_ordinary() {
                return None;
            }
            let mut data = obj.try_borrow_mut().ok()?;
            if !data.extensible || data.pending_intrinsic {
                return None;
            }
            let shape = self.append_shape::<true>(data.shape(), obj)?;
            let props = data.properties_mut();
            props.storage.push(value.clone());
            props.shape = shape;
            Some(())
        }) == Some(Some(()))
    }

    /// Return the shared shape for adding this name to an extensible
    /// ordinary receiver. Its *whole* prototype chain must still agree
    /// that the name is absent. Even a late non-writable property or
    /// inherited setter must go through the regular Set algorithm.
    pub(crate) fn append_shape<const DEFINE: bool>(
        &self,
        shape: &Shape,
        object: &JsObject,
    ) -> Option<Shape> {
        let target = self.resolve_addition::<DEFINE>(shape)?;
        if target.is_shared()
            && let Some(extra) = self.extra.borrow_mut().as_mut()
            && let (Some(pin), Some(guard)) = (&mut extra.pinned, &extra.addition)
        {
            let epoch = crate::object::PROTOTYPE_EPOCH.get();
            if epoch != u64::MAX && guard.source.matches(shape) {
                pin.vtable = object.inner().allocation_vtable();
                pin.epoch = epoch;
                pin.slot = guard.slot;
                if let Some(old) = pin.target.as_mut() {
                    **old = target.clone();
                } else {
                    pin.target = Some(Box::new(target.clone()));
                }
                pin.layout = guard.source.0;
            }
        }
        Some(target)
    }

    // DefineOwnProperty has independent IC sites. It ignores inherited
    // setters, but still needs a new own name and an extensible receiver.
    fn resolve_addition<const DEFINE: bool>(&self, shape: &Shape) -> Option<Shape> {
        if !shape.is_shared() {
            return None;
        }
        if let Some(guard) = self
            .extra
            .borrow()
            .as_ref()
            .and_then(|e| e.addition.as_deref())
            && guard.source.matches(shape)
            && (DEFINE
                || (guard.epoch != u64::MAX && guard.epoch == crate::object::PROTOTYPE_EPOCH.get())
                || guard.parents_match(shape))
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
        let epoch = crate::object::PROTOTYPE_EPOCH.get();
        let mut parent = if DEFINE { None } else { shape.prototype() };
        let mut parents = Vec::new();
        while let Some(obj) = parent {
            if parents.len() >= 6 || !obj.ordinary_set_path() {
                return None;
            }
            let obj = obj.try_borrow().ok()?;
            obj.watched.set(true);
            let ancestor = obj.shape();
            if ancestor.lookup(&key).is_some() {
                return None;
            }
            parents.push(LayoutGuard::capture(ancestor));
            parent = ancestor.prototype();
        }
        let target =
            shape.insert_property_transition(crate::object::shape::shared_shape::TransitionKey {
                property_key: key.clone(),
                attributes: SlotAttributes::WRITABLE
                    | SlotAttributes::CONFIGURABLE
                    | SlotAttributes::ENUMERABLE,
            });
        if target.is_shared() {
            self.extra
                .borrow_mut()
                .get_or_insert_with(Default::default)
                .addition = Some(Box::new(Addition {
                epoch,
                slot: target.lookup(&key)?.index,
                source: LayoutGuard::capture(shape),
                parents,
                destination: (&target).into(),
            }));
        }
        Some(target)
    }

    #[allow(dead_code)]
    pub(super) fn native_transition(&self) -> *const NativeAddition {
        let mut extra = self.extra.borrow_mut();
        let e = extra.get_or_insert_with(Default::default);
        std::ptr::from_ref(e.pinned.get_or_insert_with(Default::default).as_ref())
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
        let epoch = crate::object::PROTOTYPE_EPOCH.get();
        let mut getter = None;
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
            parent.watched.set(true);
            parents.push(LayoutGuard::capture(shape));
            if let Some(slot) = shape.lookup(key) {
                if slot.attributes.has_get()
                    && let Some(value) = parent.properties().storage.get(slot.index as usize)
                    && let Some(function) = value.as_object()
                    && function.is::<crate::native_function::NativeFunctionObject>()
                {
                    getter = Some(crate::object::WeakJsObject(boa_gc::WeakGc::new(
                        function.inner(),
                    )));
                }
                break Some(slot);
            }
            current = shape.prototype();
        };
        self.extra
            .borrow_mut()
            .get_or_insert_with(Default::default)
            .path = Some(Box::new(PrototypePath {
            epoch: Cell::new(epoch),
            getter,
            base: LayoutGuard::capture(base),
            parents,
            slot,
        }));
        self.has_getter
            .set(slot.is_some_and(|s| s.attributes.has_get()));
    }

    /// Return a short-lived rooted native accessor. Its receiver must
    /// match the layout and epoch before *each* call, including reentry.
    pub(crate) fn native_getter(&self) -> Option<(u32, u64, JsObject)> {
        let extra = self.extra.borrow();
        let path = extra.as_ref()?.path.as_ref()?;
        let epoch = path.epoch.get();
        if epoch == u64::MAX || epoch != crate::object::PROTOTYPE_EPOCH.get() || path.base.0 == 0 {
            return None;
        }
        let target = JsObject::from_inner(path.getter.as_ref()?.0.upgrade()?);
        Some((path.base.0, epoch, target))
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
        path.read_owner::<true>(shape, &path.parents)?
            .0
            .as_callable()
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
            return (path.slot.is_none() && shape.prototype_is(None))
                .then(|| (JsValue::undefined(), false));
        }
        if let Some(crate::object::WeakJsObject(weak)) = &path.getter {
            let epoch = crate::object::PROTOTYPE_EPOCH.get();
            if epoch != u64::MAX
                && path.epoch.get() == epoch
                && let Some(target) = weak.upgrade()
            {
                return Some((JsObject::from_inner(target).into(), true));
            }
            let hit = path.read_owner::<false>(shape, &path.parents)?;
            if hit.1
                && let Some(old) = weak.upgrade()
                && hit
                    .0
                    .with_object(|obj| boa_gc::Gc::ptr_eq(obj.inner(), &old))
                    == Some(true)
            {
                path.epoch.set(epoch);
            }
            return Some(hit);
        }
        path.read_owner::<false>(shape, &path.parents)
    }

    /// A shared receiver pins a particular prototype. Check both layouts
    /// after the slow Get, since a getter can redefine itself or the chain.
    pub(crate) fn set_read(&self, shape: &Shape, slot: Slot) {
        if !slot.attributes.contains(SlotAttributes::PROTOTYPE) {
            self.set(shape, slot);
            return;
        }
        let receiver = shape.shared_layout_id();
        let last = &self.data[PIC_CAPACITY - 1];
        let previous = last.get();
        if receiver == 0
            || slot.index >= DataSlot::LIMIT
            || (previous.layout != 0
                && !previous
                    .unpack()
                    .attributes
                    .contains(SlotAttributes::PROTOTYPE))
        {
            self.set(shape, slot);
            return;
        }
        let Some(parent) = shape.shared_prototype() else {
            return;
        };
        if shape.lookup(&self.name.clone().into()).is_some() || !self.valid_slot(shape, slot) {
            return;
        }
        let owner = parent.borrow().shape().layout_id();
        if owner != 0 {
            last.set(DataSlot::pack(receiver, slot));
            self.proto_owner.set(owner);
        }
    }

    /// Borrow the prototype through the pinned receiver shape. No weak
    /// upgrade, property hash or extra-cache borrow on a monomorphic hit.
    #[inline]
    pub(crate) fn read_prototype(&self, shape: &Shape) -> Option<(JsValue, bool)> {
        let entry = self.data[PIC_CAPACITY - 1].get();
        let slot = entry.unpack();
        if !slot.attributes.contains(SlotAttributes::PROTOTYPE)
            || entry.layout != shape.shared_layout_id()
        {
            return None;
        }
        let parent = shape.shared_prototype()?.try_borrow().ok()?;
        if self.proto_owner.get() != parent.shape().layout_id() {
            return None;
        }
        if slot.attributes.is_accessor_descriptor() && !slot.attributes.has_get() {
            return Some((JsValue::undefined(), false));
        }
        let value = parent
            .properties()
            .storage
            .get(slot.index as usize)?
            .clone();
        Some((value, slot.attributes.has_get()))
    }

    /// For ordinary name lookup only. All object borrows must be released
    /// before invoking the returned getter.
    #[inline]
    pub(crate) fn read(
        &self,
        object: &JsObject,
        properties: &crate::object::PropertyMap,
    ) -> Option<(JsValue, bool)> {
        let shape = &properties.shape;
        if let Some(slot) = self.own_data(shape) {
            return Some((properties.storage.get(slot.index as usize)?.clone(), false));
        }
        if let Some(hit) = self.read_prototype(shape) {
            return Some(hit);
        }
        if let Some((_, slot)) = self.lookup_other_layout(shape) {
            if slot.attributes.is_accessor_descriptor() && !slot.attributes.has_get() {
                return Some((JsValue::undefined(), false));
            }
            let value = if slot.attributes.contains(SlotAttributes::PROTOTYPE) {
                let proto = shape.prototype()?;
                proto
                    .try_borrow()
                    .ok()?
                    .properties()
                    .storage
                    .get(slot.index as usize)?
                    .clone()
            } else {
                properties.storage.get(slot.index as usize)?.clone()
            };
            return Some((value, slot.attributes.has_get()));
        }
        self.read_path(object, shape)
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
                old.layout == data.layout
                    || old.layout == 0
                    || old.unpack().attributes.contains(SlotAttributes::PROTOTYPE)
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
            index = index.min(PIC_CAPACITY - 1);
        }
        for i in (1..=index).rev() {
            self.data[i].set(self.data[i - 1].get());
        }
        self.data[0].set(data);
        true
    }

    pub(crate) fn set(&self, shape: &Shape, slot: Slot) {
        if self.megamorphic.get() {
            // Immutable stamps hold no heap references. Continue
            // using the full fixed array for later stable phases.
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
            shape.with_prototype(|parent| {
                let parent = parent?;
                if !parent.ordinary_name_lookup() {
                    return None;
                }
                parent.try_borrow().ok()?.shape().lookup(&key)
            })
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

    /// The boxed IC array has the same lifetime as the generated program.
    /// Only the two u32 fields of each Cell are read by native code.
    #[allow(dead_code)]
    pub(super) fn native_slots(&self) -> *const u32 {
        const { assert!(size_of::<Cell<DataSlot>>() == 8) }
        self.data.as_ptr().cast()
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
                let slot = entry.unpack();
                return (!slot.attributes.contains(SlotAttributes::PROTOTYPE)).then_some(slot);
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
