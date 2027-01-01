//! Per-element style data kept beside the arena.

use std::cell::Cell;
use std::sync::atomic::AtomicBool;

use catpaw_dom::{Attr, NodeId};
use selectors::matching::ElementSelectorFlags;
use slotmap::SecondaryMap;
use style::Atom;
use style::data::ElementDataWrapper;
use style::properties::PropertyDeclarationBlock;
use style::servo_arc::Arc;
use style::shared_lock::{Locked, SharedRwLock};
use style::stylist::CascadeData;
use style_dom::ElementState;

/// Everything Stylo wants to read or write on an element.
pub struct StyleSlot {
    pub data: ElementDataWrapper,
    pub has_data: AtomicBool,
    pub selector_flags: Cell<ElementSelectorFlags>,
    /// A child can match :has() depending on this subtree or its siblings.
    pub has_relative_children: Cell<bool>,
    pub dirty_descendants: AtomicBool,
    pub has_snapshot: AtomicBool,
    pub snapshot_handled: AtomicBool,
    /// The parsed `style` attribute.
    pub style_attribute: Option<Arc<Locked<PropertyDeclarationBlock>>>,
    pub hint: Option<(String, Arc<Locked<PropertyDeclarationBlock>>)>,
    /// The `id` attribute interned for `:id` matching.
    pub id_atom: Option<Atom>,
    /// Pseudo-class state derived from attributes (and later, from the
    /// engine's live state: hover, focus, checkedness...).
    pub state: ElementState,
    /// The element's attributes as the slot last saw them: what the
    /// parsed `style` attribute and `id_atom` come from, and what a
    /// restyle compares against to tell what changed.
    pub attrs: Vec<Attr>,
    /// Content box from the preceding layout pass for size container queries.
    /// A fresh cascade must retain the measurements that triggered it.
    pub query_size: euclid::default::Size2D<Option<app_units::Au>>,
    pub scroll_state: [u8; 4],
    pub scroll_writing: Option<style::logical_geometry::WritingMode>,
}

impl StyleSlot {
    /// Forgets the computed style, so that the element is styled afresh.
    pub fn clear_data(&mut self) {
        self.data = ElementDataWrapper::default();
        *self.has_data.get_mut() = false;
        *self.dirty_descendants.get_mut() = false;
        *self.has_snapshot.get_mut() = false;
        *self.snapshot_handled.get_mut() = false;
    }
}

impl Default for StyleSlot {
    fn default() -> Self {
        Self {
            data: ElementDataWrapper::default(),
            has_data: AtomicBool::new(false),
            selector_flags: Cell::new(ElementSelectorFlags::empty()),
            has_relative_children: Cell::new(false),
            dirty_descendants: AtomicBool::new(false),
            has_snapshot: AtomicBool::new(false),
            snapshot_handled: AtomicBool::new(false),
            style_attribute: None,
            hint: None,
            id_atom: None,
            state: ElementState::empty(),
            attrs: Vec::new(),
            query_size: Default::default(),
            scroll_state: [0; 4],
            scroll_writing: None,
        }
    }
}

/// The side table: one [`StyleSlot`] per element node, the rules of the
/// shadow roots that have style sheets of their own, and the document's
/// shared lock for stylesheet data.
pub struct StyleTable {
    // Keep large Stylo records packed by current element count. A page
    // that repeatedly replaces its children can have many old node IDs.
    // A generational map translates these IDs to compact live offsets.
    indices: SecondaryMap<NodeId, u32>,
    slots: Vec<(NodeId, StyleSlot)>,
    shadows: SecondaryMap<NodeId, Arc<CascadeData>>,
    lock: SharedRwLock,
}

impl StyleTable {
    pub fn new(lock: SharedRwLock) -> Self {
        Self {
            indices: SecondaryMap::new(),
            slots: Vec::new(),
            shadows: SecondaryMap::new(),
            lock,
        }
    }

    /// The rules of a shadow root's own style sheets, if it has any.
    pub fn shadow_rules(&self, shadow_root: NodeId) -> Option<&CascadeData> {
        self.shadows.get(shadow_root).map(|data| &**data)
    }

    /// Sets (or with `None`, drops) a shadow root's rules.
    pub fn set_shadow_rules(&mut self, shadow_root: NodeId, rules: Option<Arc<CascadeData>>) {
        match rules {
            Some(rules) => {
                self.shadows.insert(shadow_root, rules);
            }
            None => {
                self.shadows.remove(shadow_root);
            }
        }
    }

    /// The shadow roots that have rules of their own.
    pub fn shadow_roots(&self) -> Vec<NodeId> {
        self.shadows.keys().collect()
    }

    pub fn lock(&self) -> &SharedRwLock {
        &self.lock
    }

    #[inline]
    pub fn slot(&self, id: NodeId) -> Option<&StyleSlot> {
        self.slots
            .get(*self.indices.get(id)? as usize)
            .map(|(_, slot)| slot)
    }

    #[inline]
    pub fn slot_mut(&mut self, id: NodeId) -> Option<&mut StyleSlot> {
        self.slots
            .get_mut(*self.indices.get(id)? as usize)
            .map(|(_, slot)| slot)
    }

    pub(crate) fn element_ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.slots.iter().map(|&(id, _)| id)
    }

    pub fn contains(&self, id: NodeId) -> bool {
        self.indices.contains_key(id)
    }

    /// Ensure the element has one dense record. A recycled DOM index
    /// can have a newer generation if the change journal rolled over.
    pub fn ensure(&mut self, id: NodeId) -> (&mut StyleSlot, bool) {
        let (index, fresh) = self.ensure_index(id);
        (&mut self.slots[index].1, fresh)
    }

    /// Borrow the lock alongside the slot so ordinary elements need no
    /// reference counting on the shared stylesheet lock.
    pub(crate) fn ensure_with_lock(&mut self, id: NodeId) -> (&mut StyleSlot, &SharedRwLock) {
        let (index, _) = self.ensure_index(id);
        (&mut self.slots[index].1, &self.lock)
    }

    fn ensure_index(&mut self, id: NodeId) -> (usize, bool) {
        if let Some(&pos) = self.indices.get(id) {
            return (pos as usize, false);
        }
        let pos = self.slots.len();
        self.indices.insert(id, pos as u32);
        self.slots.push((id, StyleSlot::default()));
        if self.indices.len() != self.slots.len() {
            // A generation was replaced before we saw its removal.
            self.slots
                .retain(|(key, _)| self.indices.contains_key(*key));
            self.reindex();
            return (self.indices[id] as usize, true);
        }
        (pos, true)
    }

    fn reindex(&mut self) {
        for (i, (id, _)) in self.slots.iter().enumerate() {
            self.indices[*id] = i as u32;
        }
    }

    pub fn remove(&mut self, id: NodeId) {
        if let Some(pos) = self.indices.remove(id) {
            self.slots.swap_remove(pos as usize);
            if let Some((moved, _)) = self.slots.get(pos as usize) {
                self.indices[*moved] = pos;
            }
        }
    }

    /// When mutations exceed the journal, reconcile with the current
    /// document before clearing styles. Keep live slots and their measured
    /// query sizes. Detached DOM wrappers retain their own DOM identity.
    pub(crate) fn retain_connected(&mut self, dom: &catpaw_dom::Dom) {
        let length = self.slots.len();
        self.slots.retain(|(id, _)| {
            if dom.contains(*id) && dom.is_connected(*id) {
                true
            } else {
                self.indices.remove(*id);
                false
            }
        });
        if self.slots.len() != length {
            self.reindex();
        }
    }

    /// Forget computed style without visiting unused arena indices.
    pub fn clear_data(&mut self) {
        for (_, slot) in &mut self.slots {
            if *slot.has_data.get_mut()
                || *slot.dirty_descendants.get_mut()
                || *slot.has_snapshot.get_mut()
                || *slot.snapshot_handled.get_mut()
            {
                slot.clear_data();
            }
        }
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}
