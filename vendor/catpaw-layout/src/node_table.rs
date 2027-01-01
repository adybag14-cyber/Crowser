//! A layout indexes the nodes that contribute boxes to the current tree.
//! A long-lived document can hold many generations of detached lists. A
//! contiguous secondary map allocates and clears space for all of them on
//! every layout. Allocate small pages only where the tree has entries.

use catpaw_dom::NodeId;
use slotmap::Key;

const WIDTH: usize = 64;

struct Page<T> {
    slots: [Option<(NodeId, T)>; WIDTH],
    used: usize,
}

pub(crate) struct NodeTable<T> {
    pages: Vec<Option<Box<Page<T>>>>,
    len: usize,
}

impl<T> Default for NodeTable<T> {
    fn default() -> Self {
        Self {
            pages: Vec::new(),
            len: 0,
        }
    }
}

// Slotmap 1.x packs the arena index into the low word. The full key,
// including the generation, is always checked before accessing a value.
#[inline]
fn position(key: NodeId) -> (usize, usize) {
    let slot = key.data().as_ffi() as u32 as usize;
    (slot / WIDTH, slot % WIDTH)
}

impl<T> NodeTable<T> {
    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub(crate) fn get(&self, key: NodeId) -> Option<&T> {
        let (page, offset) = position(key);
        let (saved, value) = self.pages.get(page)?.as_ref()?.slots[offset].as_ref()?;
        (*saved == key).then_some(value)
    }

    pub(crate) fn contains_key(&self, key: NodeId) -> bool {
        self.get(key).is_some()
    }

    pub(crate) fn insert(&mut self, key: NodeId, value: T) {
        let (page, offset) = position(key);
        if page >= self.pages.len() {
            self.pages.resize_with(page + 1, || None);
        }
        let bucket = self.pages[page].get_or_insert_with(|| {
            Box::new(Page {
                slots: std::array::from_fn(|_| None),
                used: 0,
            })
        });
        if bucket.slots[offset].replace((key, value)).is_none() {
            bucket.used += 1;
            self.len += 1;
        }
    }

    /// Visit the old keys even when a detached DOM subtree has been
    /// dismantled or its arena indices have already been recycled.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(NodeId, &T) -> bool) {
        for page in &mut self.pages {
            let Some(bucket) = page else { continue };
            for slot in &mut bucket.slots {
                if slot.as_ref().is_some_and(|(key, value)| !keep(*key, value)) {
                    *slot = None;
                    bucket.used -= 1;
                    self.len -= 1;
                }
            }
            if bucket.used == 0 {
                *page = None;
            }
        }
    }

    pub(crate) fn remove(&mut self, key: NodeId) {
        let (page, offset) = position(key);
        let Some(Some(bucket)) = self.pages.get_mut(page) else {
            return;
        };
        if bucket.slots[offset]
            .as_ref()
            .is_some_and(|(k, _)| *k == key)
        {
            bucket.slots[offset] = None;
            bucket.used -= 1;
            self.len -= 1;
            if bucket.used == 0 {
                self.pages[page] = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slotmap::SlotMap;

    #[test]
    fn a_recycled_arena_slot_cannot_alias_an_old_generation() {
        let mut arena = SlotMap::<NodeId, ()>::with_key();
        let mut table = NodeTable::default();
        let first = arena.insert(());
        for _ in 0..1024 {
            arena.insert(());
        }
        let last = arena.insert(());
        table.insert(first, 1);
        table.insert(last, 2);
        assert_eq!(table.pages.iter().flatten().count(), 2);
        arena.remove(first);
        let fresh = arena.insert(());
        assert_eq!(position(first), position(fresh));
        assert!(table.get(fresh).is_none());
        table.insert(fresh, 3);
        table.remove(first);
        assert_eq!(table.get(first), None);
        assert_eq!(table.get(fresh), Some(&3));
        assert_eq!(table.get(last), Some(&2));
        table.remove(last);
        table.remove(fresh);
        assert!(table.is_empty());
        assert!(table.pages.iter().all(Option::is_none));
    }
}
