//! Preserve identity and links of detached subtrees without keeping their
//! full live-node allocations indefinitely. The generational table never
//! relinquishes a key on detachment. Any native API can keep a NodeId,
//! including an unwrapped list entry or a pending mutation record.
use super::{ElementData, Node, NodeId, NodeKind};
use slotmap::SlotMap;
use std::{
    collections::HashMap,
    hash::BuildHasher,
    ops::{Index, IndexMut},
    sync::{Arc, OnceLock, Weak},
};

// The high bit distinguishes page and live indices. Neither a vector of
// Nodes nor one of Records can approach isize::MAX items.
const PACKED: usize = 1 << (usize::BITS - 1);
const PAGE: usize = 128;
const ROOT: u8 = u8::MAX;
const PENDING: usize = 512;
const MAX_PENDING: usize = 32_768;
const POOL: usize = 8192;

#[derive(Debug)]
enum Content {
    Element(Arc<ElementData>),
    Text(Box<str>),
    Comment(Box<str>),
}
#[derive(Debug)]
struct Record {
    id: NodeId,
    parent: u8,
    cdata: bool,
    content: Content,
}
#[derive(Debug)]
struct Page {
    owner: NodeId,
    records: Box<[Record]>,
    // Shared reads must yield ordinary &Node references until the next
    // mutable borrow. Initialization cannot execute script or touch the DOM.
    decoded: OnceLock<Vec<Node>>,
}
impl Page {
    fn expand(&self) -> Vec<Node> {
        let mut out: Vec<Node> = Vec::with_capacity(self.records.len());
        let mut previous = [ROOT; PAGE];
        for (i, r) in self.records.iter().enumerate() {
            let mut node = Node::new(match &r.content {
                Content::Text(text) => NodeKind::Text(text.to_string()),
                Content::Comment(text) => NodeKind::Comment(text.to_string()),
                Content::Element(element) => NodeKind::Element((**element).clone()),
            });
            node.owner = self.owner;
            node.cdata = r.cdata;
            if r.parent != ROOT {
                let parent = r.parent as usize;
                let parent_id = self.records[parent].id;
                node.parent = Some(parent_id);
                node.tree_root = Some(out[parent].tree_root.unwrap_or(parent_id));
                let prev = std::mem::replace(&mut previous[parent], i as u8);
                if prev == ROOT {
                    out[parent].first_child = Some(r.id);
                } else {
                    node.prev_sibling = Some(self.records[prev as usize].id);
                    out[prev as usize].next_sibling = Some(r.id);
                }
                out[parent].last_child = Some(r.id);
            }
            out.push(node);
        }
        out
    }
    fn get(&self, i: usize) -> &Node {
        &self.decoded.get_or_init(|| self.expand())[i]
    }
}

/// The address of a live node can change while its key remains fixed.
/// Retired hot slots are reused for future insertions, not removed from
/// the identity table. A mutation of a packed entry restores its page.
#[derive(Debug)]
pub(super) struct NodeStore {
    index: SlotMap<NodeId, usize>,
    live: Vec<Node>,
    available: Vec<usize>,
    pages: Vec<Option<Page>>,
    vacancies: Vec<usize>,
    pending: Vec<NodeId>,
    pool: HashMap<u64, Weak<ElementData>>,
}
impl NodeStore {
    pub(super) fn new() -> Self {
        Self {
            index: SlotMap::with_key(),
            live: Vec::new(),
            available: Vec::new(),
            pages: Vec::new(),
            vacancies: Vec::new(),
            pending: Vec::new(),
            pool: HashMap::new(),
        }
    }
    pub(super) fn reserve(&mut self, additional: usize) {
        self.index.reserve(additional);
        self.live
            .reserve(additional.saturating_sub(self.available.len()));
    }
    pub(super) fn len(&self) -> usize {
        self.index.len()
    }
    pub(super) fn is_empty(&self) -> bool {
        self.index.is_empty()
    }
    pub(super) fn contains_key(&self, id: NodeId) -> bool {
        self.index.contains_key(id)
    }
    fn allocate(&mut self, node: Node) -> usize {
        if let Some(i) = self.available.pop() {
            self.live[i] = node;
            i
        } else {
            self.live.push(node);
            self.live.len() - 1
        }
    }
    pub(super) fn insert(&mut self, node: Node) -> NodeId {
        let slot = self.allocate(node);
        self.index.insert(slot)
    }
    #[inline]
    pub(super) fn get(&self, id: NodeId) -> Option<&Node> {
        let slot = *self.index.get(id)?;
        Some(if slot < PACKED {
            &self.live[slot]
        } else {
            self.packed(slot)
        })
    }
    #[inline]
    pub(super) fn is_packed(&self, id: NodeId) -> bool {
        self.index.get(id).is_some_and(|&slot| slot >= PACKED)
    }
    #[inline]
    pub(super) fn element(&self, id: NodeId) -> Option<&ElementData> {
        let slot = *self.index.get(id)?;
        if slot < PACKED {
            return self.live[slot].as_element();
        }
        let pos = slot - PACKED;
        let record = &self.pages[pos / PAGE].as_ref()?.records[pos % PAGE];
        match &record.content {
            Content::Element(el) => Some(el),
            _ => None,
        }
    }
    pub(super) fn counts(&self) -> (usize, usize, usize, usize) {
        let mut stored = 0;
        let mut read = 0;
        for p in self.pages.iter().flatten() {
            stored += p.records.len();
            if p.decoded.get().is_some() {
                read += p.records.len();
            }
        }
        (
            self.live.len() - self.available.len(),
            stored,
            read,
            self.pool.len(),
        )
    }
    #[cold]
    fn packed(&self, slot: usize) -> &Node {
        let pos = slot - PACKED;
        self.pages[pos / PAGE]
            .as_ref()
            .expect("live page")
            .get(pos % PAGE)
    }
    #[inline]
    pub(super) fn get_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        let mut slot = *self.index.get(id)?;
        if slot >= PACKED {
            self.restore((slot - PACKED) / PAGE);
            slot = self.index[id];
        }
        Some(&mut self.live[slot])
    }
    #[cold]
    fn restore(&mut self, page: usize) {
        let mut p = self.pages[page].take().expect("live page");
        self.vacancies.push(page);
        let nodes = p.decoded.take().unwrap_or_else(|| p.expand());
        for (r, node) in p.records.iter().zip(nodes) {
            let slot = self.allocate(node);
            self.index[r.id] = slot;
        }
    }
    fn take(&mut self, slot: usize) -> Node {
        self.available.push(slot);
        std::mem::replace(
            &mut self.live[slot],
            Node::new(NodeKind::Text(String::new())),
        )
    }
    pub(super) fn remove(&mut self, id: NodeId) -> Option<Node> {
        let slot = *self.index.get(id)?;
        if slot >= PACKED {
            self.restore((slot - PACKED) / PAGE);
        }
        let i = self.index.remove(id)?;
        Some(self.take(i))
    }
    pub(super) fn detached(&mut self, id: NodeId) {
        if self.pending.len() < MAX_PENDING {
            self.pending.push(id);
        }
    }
    fn share(&mut self, el: ElementData) -> Arc<ElementData> {
        let key = self.pool.hasher().hash_one((&el.name, el.attrs.as_slice()));
        if let Some(old) = self.pool.get(&key).and_then(Weak::upgrade)
            && *old == el
        {
            return old;
        }
        let data = Arc::new(el);
        if self.pool.len() < POOL {
            self.pool.insert(key, Arc::downgrade(&data));
        }
        data
    }
    // Preorder plus a local parent index determines parent, child, root and
    // sibling links. Accept only complete light trees with a common owner.
    // The explicit stack bounds both memory and work on deep subtrees.
    fn inspect(
        &self,
        root: NodeId,
        owner: NodeId,
        items: &mut Vec<(NodeId, u8)>,
        pending: &mut Vec<(NodeId, u8)>,
    ) -> bool {
        pending.clear();
        pending.push((root, ROOT));
        items.clear();
        while let Some((id, parent)) = pending.pop() {
            let Some(&slot) = self.index.get(id) else {
                return false;
            };
            if slot >= PACKED {
                return false;
            }
            let node = &self.live[slot];
            if node.owner != owner
                || node.tree_root != (id != root).then_some(root)
                || !matches!(
                    &node.kind,
                    NodeKind::Text(_) | NodeKind::Comment(_) | NodeKind::Element(_)
                )
            {
                return false;
            }
            if parent == ROOT
                && (node.parent.is_some()
                    || node.next_sibling.is_some()
                    || node.prev_sibling.is_some())
            {
                return false;
            }
            if let NodeKind::Element(el) = &node.kind
                && (el.extras.is_some()
                    || el.attrs.len() > 16
                    || el.attrs.iter().any(|a| a.value.len() > 1024))
            {
                return false;
            }
            let next_parent = items.len();
            if next_parent >= PAGE {
                return false;
            }
            items.push((id, parent));
            let mut child = node.last_child;
            while let Some(c) = child {
                if pending.len() + items.len() >= PAGE {
                    return false;
                }
                pending.push((c, next_parent as u8));
                let Some(&child_slot) = self.index.get(c) else {
                    return false;
                };
                if child_slot >= PACKED {
                    return false;
                }
                child = self.live[child_slot].prev_sibling;
            }
        }
        true
    }

    fn store(&mut self, items: &mut Vec<(NodeId, u8)>, owner: NodeId) {
        if items.is_empty() {
            return;
        }
        let page = self.vacancies.pop().unwrap_or_else(|| {
            self.pages.push(None);
            self.pages.len() - 1
        });
        let mut records = Vec::with_capacity(items.len());
        for (i, (id, parent)) in items.drain(..).enumerate() {
            let slot = std::mem::replace(&mut self.index[id], PACKED + page * PAGE + i);
            let node = self.take(slot);
            let content = match node.kind {
                NodeKind::Text(text) => Content::Text(text.into_boxed_str()),
                NodeKind::Comment(text) => Content::Comment(text.into_boxed_str()),
                NodeKind::Element(el) => Content::Element(self.share(el)),
                _ => unreachable!("only simple light trees were selected"),
            };
            records.push(Record {
                id,
                content,
                parent,
                cdata: node.cdata,
            });
        }
        self.pages[page] = Some(Page {
            owner,
            records: records.into_boxed_slice(),
            decoded: OnceLock::new(),
        });
    }

    pub(super) fn compact(&mut self, owner: NodeId) -> usize {
        if self.pending.len() < PENDING {
            return 0;
        }
        let mut pending = std::mem::take(&mut self.pending);
        pending.sort_unstable();
        pending.dedup();
        if self.pool.len() >= POOL {
            self.pool.retain(|_, v| v.strong_count() > 0);
        }
        let mut items = Vec::with_capacity(PAGE);
        let start = self.available.len();
        let mut group = Vec::with_capacity(PAGE);
        let mut stack = Vec::with_capacity(PAGE);
        for root in pending.drain(..) {
            if !self.inspect(root, owner, &mut group, &mut stack) {
                continue;
            }
            if items.len() + group.len() > PAGE {
                self.store(&mut items, owner);
            }
            let offset = items.len() as u8;
            items.extend(
                group
                    .drain(..)
                    .map(|(id, p)| (id, if p == ROOT { ROOT } else { p + offset })),
            );
        }
        self.store(&mut items, owner);
        self.pending = pending;
        self.available.len() - start
    }
}
impl Index<NodeId> for NodeStore {
    type Output = Node;
    #[inline]
    fn index(&self, id: NodeId) -> &Node {
        self.get(id).expect("stale node")
    }
}
impl IndexMut<NodeId> for NodeStore {
    #[inline]
    fn index_mut(&mut self, id: NodeId) -> &mut Node {
        self.get_mut(id).expect("stale node")
    }
}
