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

// A compact address stores a live index or a page position. Retain a
// full-width fallback for exceptionally large arenas instead of truncating
// the generation or imposing a smaller limit on the author-visible IDs.
const COLD: u32 = 1 << 31;
const WIDE: u32 = u32::MAX;
const SMALL_TEXT: usize = 4096;
const _: () = assert!(PAGE * SMALL_TEXT < u32::MAX as usize);

#[inline]
fn small_address(slot: usize) -> u32 {
    let index = slot & !PACKED;
    if index >= (COLD - 1) as usize {
        return WIDE;
    }
    if slot >= PACKED {
        COLD | index as u32
    } else {
        index as u32
    }
}

#[derive(Clone, Copy, Debug)]
enum Content {
    Element,
    Text,
    Comment,
    LongText,
    LongComment,
}
#[derive(Debug)]
struct Record {
    id: NodeId,
    // Element or large string index, or the exclusive UTF-8 end
    // offset in the page's shared text allocation.
    payload: u32,
    content: Content,
    parent: u8,
    cdata: bool,
}
#[derive(Debug)]
struct Page {
    owner: NodeId,
    records: Box<[Record]>,
    elements: Box<[Arc<ElementData>]>,
    strings: Box<str>,
    long: Box<[Box<str>]>,
    // Shared reads must yield ordinary &Node references until the next
    // mutable borrow. Initialization cannot execute script or touch the DOM.
    decoded: OnceLock<Vec<Node>>,
}
impl Page {
    fn expand(&self) -> Vec<Node> {
        let mut out: Vec<Node> = Vec::with_capacity(self.records.len());
        let mut previous = [ROOT; PAGE];
        let mut begin = 0;
        for (i, r) in self.records.iter().enumerate() {
            let pos = r.payload as usize;
            let mut node = Node::new(match r.content {
                Content::Element => NodeKind::Element((*self.elements[pos]).clone()),
                Content::LongText => NodeKind::Text(self.long[pos].to_string()),
                Content::LongComment => NodeKind::Comment(self.long[pos].to_string()),
                Content::Text | Content::Comment => {
                    let text = self.strings[begin..pos].to_owned();
                    begin = pos;
                    if matches!(r.content, Content::Text) {
                        NodeKind::Text(text)
                    } else {
                        NodeKind::Comment(text)
                    }
                }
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
    fn get(&self, i: usize, count: &std::sync::atomic::AtomicUsize) -> &Node {
        &self.decoded.get_or_init(|| {
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.expand()
        })[i]
    }
}

/// The address of a live node can change while its key remains fixed.
/// Retired hot slots are reused for future insertions, not removed from
/// the identity table. A mutation of a packed entry restores its page.
#[derive(Debug)]
pub(super) struct NodeStore {
    index: SlotMap<NodeId, u32>,
    wide: Option<Box<HashMap<NodeId, usize>>>,
    decoded_pages: std::sync::atomic::AtomicUsize,
    live: Vec<Node>,
    available: Vec<usize>,
    pages: Vec<Option<Page>>,
    vacancies: Vec<usize>,
    pending: Vec<NodeId>,
    pool: HashMap<u64, Weak<ElementData>>,
}
enum InspectError {
    Full,
    Ineligible,
}

impl NodeStore {
    pub(super) fn new() -> Self {
        Self {
            index: SlotMap::with_key(),
            wide: None,
            decoded_pages: Default::default(),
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
    #[inline]
    fn allocate(&mut self, node: Node) -> usize {
        if let Some(i) = self.available.pop() {
            self.live[i] = node;
            i
        } else {
            self.live.push(node);
            self.live.len() - 1
        }
    }
    #[inline(always)]
    fn address(&self, id: NodeId) -> Option<usize> {
        let raw = *self.index.get(id)?;
        if raw < COLD {
            return Some(raw as usize);
        }
        self.cold_address(id, raw)
    }
    #[cold]
    fn cold_address(&self, id: NodeId, raw: u32) -> Option<usize> {
        if raw == WIDE {
            return self.wide.as_ref()?.get(&id).copied();
        }
        Some(PACKED | ((raw & !COLD) as usize))
    }
    fn assign(&mut self, id: NodeId, slot: usize) {
        let raw = small_address(slot);
        let old = std::mem::replace(&mut self.index[id], raw);
        if raw == WIDE {
            self.wide
                .get_or_insert_with(Default::default)
                .insert(id, slot);
        } else if old == WIDE {
            self.wide.as_mut().expect("full-width entry").remove(&id);
        }
    }
    #[inline]
    pub(super) fn insert(&mut self, node: Node) -> NodeId {
        let slot = self.allocate(node);
        let raw = small_address(slot);
        let id = self.index.insert(raw);
        if raw == WIDE {
            self.wide
                .get_or_insert_with(Default::default)
                .insert(id, slot);
        }
        id
    }
    #[inline(always)]
    pub(super) fn get(&self, id: NodeId) -> Option<&Node> {
        let slot = self.address(id)?;
        Some(if slot < PACKED {
            &self.live[slot]
        } else {
            self.packed(slot)
        })
    }
    #[inline]
    pub(super) fn is_packed(&self, id: NodeId) -> bool {
        self.address(id).is_some_and(|slot| slot >= PACKED)
    }
    #[inline]
    pub(super) fn element(&self, id: NodeId) -> Option<&ElementData> {
        let slot = self.address(id)?;
        if slot < PACKED {
            return self.live[slot].as_element();
        }
        self.packed_element(slot)
    }
    #[cold]
    fn packed_element(&self, slot: usize) -> Option<&ElementData> {
        let pos = slot - PACKED;
        let page = self.pages[pos / PAGE].as_ref()?;
        let record = &page.records[pos % PAGE];
        match record.content {
            Content::Element => Some(&page.elements[record.payload as usize]),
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
            .get(pos % PAGE, &self.decoded_pages)
    }
    #[inline(always)]
    pub(super) fn get_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        let mut slot = self.address(id)?;
        if slot >= PACKED {
            self.restore((slot - PACKED) / PAGE);
            slot = self.address(id)?;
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
            self.assign(r.id, slot);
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
        let slot = self.address(id)?;
        if slot >= PACKED {
            self.restore((slot - PACKED) / PAGE);
        }
        let i = self.address(id)?;
        if self.index.remove(id)? == WIDE {
            self.wide.as_mut().expect("full address").remove(&id);
        }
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
    ) -> Result<(), InspectError> {
        use InspectError::{Full, Ineligible};
        pending.clear();
        let mut next = Some((root, ROOT));
        while let Some((id, parent)) = next {
            if items.len() == PAGE {
                return Err(Full);
            }
            let Some(slot) = self.address(id) else {
                return Err(Ineligible);
            };
            if slot >= PACKED {
                return Err(Ineligible);
            }
            let node = &self.live[slot];
            if node.owner != owner
                || node.tree_root != (id != root).then_some(root)
                || !matches!(
                    &node.kind,
                    NodeKind::Text(_) | NodeKind::Comment(_) | NodeKind::Element(_)
                )
            {
                return Err(Ineligible);
            }
            if parent == ROOT
                && (node.parent.is_some()
                    || node.next_sibling.is_some()
                    || node.prev_sibling.is_some())
            {
                return Err(Ineligible);
            }
            if let NodeKind::Element(el) = &node.kind
                && (el.extras.is_some()
                    || el.attrs.len() > 16
                    || el.attrs.iter().any(|a| a.value.len() > 1024))
            {
                return Err(Ineligible);
            }
            let next_parent = items.len();
            items.push((id, parent));
            // Descend a single-child chain without touching the stack.
            if node.first_child == node.last_child {
                next = node
                    .first_child
                    .map(|c| (c, next_parent as u8))
                    .or_else(|| pending.pop());
                continue;
            }
            let mut child = node.last_child;
            while let Some(c) = child {
                if pending.len() + items.len() >= PAGE {
                    return Err(Full);
                }
                pending.push((c, next_parent as u8));
                let Some(child_slot) = self.address(c) else {
                    return Err(Ineligible);
                };
                if child_slot >= PACKED {
                    return Err(Ineligible);
                }
                child = self.live[child_slot].prev_sibling;
            }
            next = pending.pop();
        }
        Ok(())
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
        let mut elements: Vec<Arc<ElementData>> = Vec::new();
        // Records can address the same immutable element within this page.
        // A direct-mapped hint avoids hashing and upgrading a Weak for every
        // repeated tag. Verify the entire element on hits, even for collisions.
        let mut recent = [ROOT; 32];
        let mut strings = String::new();
        let mut long = Vec::new();
        for (i, (id, parent)) in items.drain(..).enumerate() {
            let slot = self.address(id).expect("validated live record");
            self.assign(id, PACKED + page * PAGE + i);
            // The original links are unreachable after assign. Move only
            // the payload out of the retired slot. allocate replaces the
            // whole node, including its links, before publishing the slot.
            self.available.push(slot);
            let node = &mut self.live[slot];
            let cdata = node.cdata;
            let kind = std::mem::replace(&mut node.kind, NodeKind::Text(String::new()));
            let comment = matches!(kind, NodeKind::Comment(_));
            let (content, payload) = match kind {
                NodeKind::Text(text) | NodeKind::Comment(text) => {
                    if text.len() > SMALL_TEXT {
                        let index = long.len();
                        long.push(text.into_boxed_str());
                        (
                            if comment {
                                Content::LongComment
                            } else {
                                Content::LongText
                            },
                            index,
                        )
                    } else {
                        strings.push_str(&text);
                        (
                            if comment {
                                Content::Comment
                            } else {
                                Content::Text
                            },
                            strings.len(),
                        )
                    }
                }
                NodeKind::Element(el) => {
                    let hint = el.name.local.as_bytes().first().copied().unwrap_or(0) & 31;
                    let pos = &mut recent[hint as usize];
                    let index = *pos as usize;
                    if elements.get(index).is_some_and(|old| **old == el) {
                        (Content::Element, index)
                    } else {
                        let index = elements.len();
                        *pos = index as u8;
                        elements.push(self.share(el));
                        (Content::Element, index)
                    }
                }
                _ => unreachable!("only simple light trees were selected"),
            };
            records.push(Record {
                id,
                content,
                payload: payload as u32,
                parent,
                cdata,
            });
        }
        self.pages[page] = Some(Page {
            owner,
            records: records.into_boxed_slice(),
            elements: elements.into_boxed_slice(),
            strings: strings.into_boxed_str(),
            long: long.into_boxed_slice(),
            decoded: OnceLock::new(),
        });
    }

    pub(super) fn compaction_pending(&self) -> bool {
        self.pending.len() >= PENDING
    }

    pub(super) fn compact(&mut self, owner: NodeId) -> usize {
        // A read can materialize a whole page. Only a mutable borrow can
        // discard its decoded copy. A write always restores the full page
        // before exposing a mutable node, so these copies are immutable.
        // Count page fills to avoid rescanning every page after every task.
        if *self.decoded_pages.get_mut() >= 16 {
            for page in self.pages.iter_mut().flatten() {
                page.decoded.take();
            }
            *self.decoded_pages.get_mut() = 0;
        }
        if !self.compaction_pending() {
            return 0;
        }
        let mut pending = std::mem::take(&mut self.pending);
        // Child lists are often detached in allocation order. Repeated
        // candidates need no deduplication in a strictly increasing run.
        if !pending.windows(2).all(|pair| pair[0] < pair[1]) {
            pending.sort_unstable();
            pending.dedup();
        }
        if self.pool.len() >= POOL {
            self.pool.retain(|_, v| v.strong_count() > 0);
        }
        let mut items = Vec::with_capacity(PAGE);
        let start = self.available.len();
        let mut stack = Vec::with_capacity(PAGE);
        for root in pending.drain(..) {
            // Write page-relative parent indices directly. Roll back a
            // rejected subtree as a unit. Only a tree spanning a page
            // boundary needs a second walk on an empty page.
            if items.len() == PAGE {
                self.store(&mut items, owner);
            }
            let start = items.len();
            if let Err(error) = self.inspect(root, owner, &mut items, &mut stack) {
                items.truncate(start);
                if start != 0 && matches!(error, InspectError::Full) {
                    self.store(&mut items, owner);
                    if self.inspect(root, owner, &mut items, &mut stack).is_err() {
                        items.clear();
                    }
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_only_complete_subtrees_across_page_boundaries() {
        let mut dom = crate::Dom::new();
        let mut rows = Vec::new();
        for i in 0..PENDING {
            let row = dom.create_html_element("div", Vec::new());
            // Cross page boundaries with siblings, a single-child chain,
            // and an oversized tree that must remain fully materialized.
            let n = if i == PAGE + 2 { PAGE } else { 2 };
            for _ in 0..n {
                let child = dom.create_html_element("span", Vec::new());
                dom.append_child(row, child);
                dom.append_new_text(child, "a".into());
            }
            dom.nodes.detached(row);
            rows.push((row, n));
        }
        assert_eq!(dom.nodes.compact(dom.document()), (PENDING - 1) * 5);
        for (row, n) in rows {
            assert_eq!(dom.nodes.is_packed(row), n == 2);
            assert_eq!(dom.text_content(row), "a".repeat(n));
            assert_eq!(dom.traverse(row).count(), 2 * n + 1);
            for id in dom.descendants(row) {
                assert_eq!(dom.nodes.is_packed(id), n == 2);
                assert_eq!(dom.root_of(id), row);
            }
        }
    }

    #[test]
    fn packed_elements_reuse_equal_records_and_restore_independent_nodes() {
        use crate::{Attr, Dom};
        let mut dom = Dom::new();
        let mut ids = Vec::new();
        for value in ["a", "a", "b", "b"] {
            let id = dom.create_html_element("div", vec![Attr::html("class", value)]);
            ids.push(id);
        }
        let mut items = ids.iter().map(|&id| (id, ROOT)).collect();
        dom.nodes.store(&mut items, dom.document());
        assert_eq!(dom.nodes.pages[0].as_ref().unwrap().elements.len(), 2);
        dom.element_mut(ids[0]).unwrap().remove_attr("class");
        assert_eq!(dom.attr(ids[0], "class"), None);
        assert_eq!(dom.attr(ids[1], "class"), Some("a"));
        assert_eq!(dom.attr(ids[2], "class"), Some("b"));
        assert_eq!(dom.attr(ids[3], "class"), Some("b"));
    }

    #[test]
    fn packed_offsets_and_full_width_addresses_survive_slot_reuse() {
        assert!(std::mem::size_of::<Record>() <= 16);
        let mut store = NodeStore::new();
        let id = store.insert(Node::new(NodeKind::Text("a".into())));
        let normal = store.address(id).unwrap();
        for address in [
            17,
            PACKED + 12,
            (COLD - 1) as usize,
            usize::MAX,
            PACKED,
            normal,
        ] {
            store.assign(id, address);
            assert_eq!(store.address(id), Some(address));
        }
        assert!(store.wide.as_ref().is_none_or(|items| items.is_empty()));
        store.remove(id).unwrap();
        let fresh = store.insert(Node::new(NodeKind::Text("b".into())));
        assert_ne!(id, fresh);
        assert!(store.get(id).is_none());
        assert_eq!(store[fresh].as_text(), Some("b"));
    }

    #[test]
    fn packed_pages_roundtrip_unicode_comments_empty_data_and_read_cache_eviction() {
        let mut store = NodeStore::new();
        let owner = NodeId::default();
        let mut kept = Vec::new();
        let long = "🚲".repeat(1280);
        for _ in 0..20 {
            let mut items = Vec::new();
            for kind in [
                NodeKind::Text("é🐈".into()),
                NodeKind::Text(String::new()),
                NodeKind::Comment(long.clone()),
                NodeKind::Text(long.clone()),
                NodeKind::Comment("頑張れ".into()),
                NodeKind::Text("end".into()),
            ] {
                let key = store.insert(Node::new(kind));
                items.push((key, ROOT));
            }
            kept.push(items.iter().map(|&(id, _)| id).collect::<Vec<_>>());
            store.store(&mut items, owner);
        }
        for row in &kept {
            assert_eq!(store[row[0]].as_text(), Some("é🐈"));
            assert_eq!(store[row[1]].as_text(), Some(""));
            assert!(matches!(&store[row[2]].kind,NodeKind::Comment(s)if s==&long));
            assert_eq!(store[row[3]].as_text(), Some(long.as_str()));
            assert!(matches!(&store[row[4]].kind,NodeKind::Comment(s)if s=="頑張れ"));
            assert_eq!(store[row[5]].as_text(), Some("end"));
        }
        assert_eq!(store.counts().2, 120);
        store.compact(owner);
        assert_eq!(store.counts().2, 0);
        let row = &kept[8];
        store[row[0]].kind = NodeKind::Text("edited".into());
        assert_eq!(store[row[0]].as_text(), Some("edited"));
        assert_eq!(store[row[3]].as_text(), Some(long.as_str()));
        assert_eq!(store[kept[7][0]].as_text(), Some("é🐈"));
    }
}
