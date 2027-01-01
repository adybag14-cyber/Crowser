//! The `Node` tree: mutation algorithms with their validity checks
//! (<https://dom.spec.whatwg.org/#mutation-algorithms>) and the `Node`,
//! `CharacterData`, `Text`, `Comment`, `DocumentFragment` and `DocumentType`
//! interfaces plus the child/parent node mixins.

use std::collections::HashMap;
use std::time::Instant;

use catpaw_dom::{Change, Dom, ElementData, FragmentKind, NodeId, NodeKind};
use catpaw_js::{Exception, Fallible, ObjectId};
use catpaw_style::Selectors;

use crate::collections::{self, ListSource};
use crate::generated::{self as web, NodeOrString};
use crate::page::Cx;
use crate::{Web, mutation_observer, scripting};

pub const ELEMENT_NODE: u16 = 1;
pub const ATTRIBUTE_NODE: u16 = 2;
pub const TEXT_NODE: u16 = 3;
pub const CDATA_SECTION_NODE: u16 = 4;
pub const PROCESSING_INSTRUCTION_NODE: u16 = 7;
pub const COMMENT_NODE: u16 = 8;
pub const DOCUMENT_NODE: u16 = 9;
pub const DOCUMENT_TYPE_NODE: u16 = 10;
pub const DOCUMENT_FRAGMENT_NODE: u16 = 11;

const DOCUMENT_POSITION_DISCONNECTED: u16 = 0x01;
const DOCUMENT_POSITION_PRECEDING: u16 = 0x02;
const DOCUMENT_POSITION_FOLLOWING: u16 = 0x04;
const DOCUMENT_POSITION_CONTAINS: u16 = 0x08;
const DOCUMENT_POSITION_CONTAINED_BY: u16 = 0x10;
const DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC: u16 = 0x20;

/// The qualified name of an element (`prefix:local`).
/// The URL that relative URLs in `node` are resolved against: the base URL
/// of its document. `None` for a document without a URL.
pub(crate) fn base_url(cx: &Cx<'_>, node: NodeId) -> Option<url::Url> {
    let dom = cx.dom();
    let document = dom.owner_document(node);
    if document == dom.document() {
        return Some(cx.page.base_url());
    }
    let data = dom.document_data_of(document)?;
    let address = data
        .url
        .clone()
        .or_else(|| url::Url::parse("about:blank").ok())?;
    let base = if address.scheme() == "about" && matches!(address.path(), "blank" | "srcdoc") {
        data.about_base.as_ref().unwrap_or(&address)
    } else {
        &address
    };
    let href = dom.descendants(document).find_map(|id| {
        if dom.is_html_element(id, "base") {
            dom.attr(id, "href")
        } else {
            None
        }
    });
    let encoding = crate::frames::peer_page(cx.page, document).map_or_else(
        || cx.page.document_encoding(),
        |peer| peer.document_encoding(),
    );
    Some(
        href.and_then(|value| crate::hyperlink::resolve(base, value, encoding))
            .filter(|u| !matches!(u.scheme(), "data" | "javascript"))
            .unwrap_or_else(|| base.clone()),
    )
}

/// Whether `node`'s document is an HTML document (rather than an XML one).
pub(crate) fn in_html_document(dom: &Dom, node: NodeId) -> bool {
    crate::document::is_html_document(dom, dom.owner_document(node))
}

pub fn qualified_name(el: &ElementData) -> String {
    match &el.name.prefix {
        Some(prefix) => format!("{}:{}", prefix, el.name.local),
        None => el.name.local.to_string(),
    }
}

/// The error for an id that no longer names a node.
fn stale() -> Exception {
    Exception::type_error("Illegal invocation")
}

/// Fails if `id` is not a live node.
pub(crate) fn check(cx: &Cx<'_>, id: NodeId) -> Fallible<()> {
    if cx.dom().contains(id) {
        Ok(())
    } else {
        Err(stale())
    }
}

// ---- UTF-16 helpers: DOM offsets count UTF-16 code units -----------------

pub(crate) fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

/// Replaces `count` code units of `data` at `offset` with `replacement`.
pub(crate) fn replace_utf16(
    data: &str,
    offset: u32,
    count: u32,
    replacement: &str,
) -> Fallible<String> {
    let units: Vec<u16> = data.encode_utf16().collect();
    let length = units.len() as u32;
    if offset > length {
        return Err(Exception::index_size(
            "The offset is larger than the data's length",
        ));
    }
    let end = offset.saturating_add(count).min(length);
    let mut out: Vec<u16> = Vec::with_capacity(units.len() + replacement.len());
    out.extend_from_slice(&units[..offset as usize]);
    out.extend(replacement.encode_utf16());
    out.extend_from_slice(&units[end as usize..]);
    Ok(String::from_utf16_lossy(&out))
}

pub(crate) fn substring_utf16(data: &str, offset: u32, count: u32) -> Fallible<String> {
    let units: Vec<u16> = data.encode_utf16().collect();
    let length = units.len() as u32;
    if offset > length {
        return Err(Exception::index_size(
            "The offset is larger than the data's length",
        ));
    }
    let end = offset.saturating_add(count).min(length);
    Ok(String::from_utf16_lossy(
        &units[offset as usize..end as usize],
    ))
}

// ---- character data -------------------------------------------------------

pub(crate) fn char_data(dom: &Dom, id: NodeId) -> Option<&str> {
    match dom.get(id).map(|n| &n.kind) {
        Some(NodeKind::Text(s) | NodeKind::Comment(s)) => Some(s),
        Some(NodeKind::ProcessingInstruction { data, .. }) => Some(data),
        _ => None,
    }
}

pub(crate) fn set_char_data(cx: &Cx<'_>, id: NodeId, value: String) -> Fallible<()> {
    let old_len = char_data(&cx.dom(), id).map(utf16_len).unwrap_or(0);
    set_char_data_span(cx, id, value, 0, old_len)
}

/// Replaces a node's data with `value`, which differs from the old data in
/// the `count` code units at `offset`: live ranges follow that span.
pub(crate) fn set_char_data_span(
    cx: &Cx<'_>,
    id: NodeId,
    value: String,
    offset: u32,
    count: u32,
) -> Fallible<()> {
    let new_len = utf16_len(&value);
    let mut dom = cx.dom_mut();
    let old = match dom.get_mut(id).map(|n| &mut n.kind) {
        Some(NodeKind::Text(s) | NodeKind::Comment(s)) => std::mem::replace(s, value),
        Some(NodeKind::ProcessingInstruction { data, .. }) => std::mem::replace(data, value),
        _ => return Err(stale()),
    };
    drop(dom);
    let old_len = utf16_len(&old);
    let data_len = (new_len + count).saturating_sub(old_len);
    crate::range::data_replaced(cx.page, id, offset, count, data_len);
    crate::mutation_observer::queue_character_data(cx.page, id, &old);
    scripting::character_data_changed(cx, id);
    Ok(())
}

fn data_of(cx: &Cx<'_>, id: NodeId) -> Fallible<String> {
    char_data(&cx.dom(), id)
        .map(str::to_string)
        .ok_or_else(stale)
}

// ---- validity -------------------------------------------------------------

fn hierarchy(message: &str) -> Exception {
    Exception::hierarchy_request(message)
}

/// Whether `node` is `other` or one of its ancestors, crossing from a
/// template's contents (or a shadow root) to its host.
fn is_host_including_inclusive_ancestor(dom: &Dom, node: NodeId, other: NodeId) -> bool {
    // A newly created leaf cannot contain the proposed parent. Keep
    // the host check for elements with otherwise invisible descendants.
    if dom.first_child(node).is_none()
        && dom
            .element(node)
            .is_none_or(|e| e.template_contents.is_none() && e.shadow_root.is_none())
    {
        return node == other;
    }
    let mut cur = other;
    loop {
        if cur == node {
            return true;
        }
        match dom.parent(cur) {
            Some(p) => cur = p,
            None => match dom.kind(cur) {
                NodeKind::DocumentFragment(
                    FragmentKind::TemplateContents { host } | FragmentKind::ShadowRoot { host, .. },
                ) if dom.contains(*host) => cur = *host,
                _ => return false,
            },
        }
    }
}

fn is_doctype(dom: &Dom, id: NodeId) -> bool {
    matches!(dom.kind(id), NodeKind::Doctype(_))
}

fn following_siblings(dom: &Dom, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    std::iter::successors(dom.next_sibling(id), move |&n| dom.next_sibling(n))
}

fn preceding_siblings(dom: &Dom, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    std::iter::successors(dom.prev_sibling(id), move |&n| dom.prev_sibling(n))
}

/// The checks shared by insertion and replacement. `child` is the reference
/// child (insert) or the child being replaced (`replacing`).
pub(crate) fn ensure_validity(
    dom: &Dom,
    node: NodeId,
    parent: NodeId,
    child: Option<NodeId>,
    replacing: bool,
) -> Fallible<()> {
    if !dom.contains(node) || !dom.contains(parent) || child.is_some_and(|c| !dom.contains(c)) {
        return Err(stale());
    }
    let parent_is_document = matches!(dom.kind(parent), NodeKind::Document(_));
    if !matches!(
        dom.kind(parent),
        NodeKind::Document(_) | NodeKind::DocumentFragment(_) | NodeKind::Element(_)
    ) {
        return Err(hierarchy("This node type does not support children"));
    }
    if is_host_including_inclusive_ancestor(dom, node, parent) {
        return Err(hierarchy("The new child element contains the parent"));
    }
    if let Some(child) = child
        && dom.parent(child) != Some(parent)
    {
        return Err(Exception::not_found(
            "The reference node is not a child of this node",
        ));
    }
    match dom.kind(node) {
        NodeKind::Document(_) => {
            return Err(hierarchy("A document cannot be inserted into another node"));
        }
        NodeKind::Text(_) if parent_is_document => {
            return Err(hierarchy("A text node cannot be a child of a document"));
        }
        NodeKind::Doctype(_) if !parent_is_document => {
            return Err(hierarchy("A doctype can only be a child of a document"));
        }
        _ => {}
    }
    if !parent_is_document {
        return Ok(());
    }

    let other_element_child = dom
        .child_elements(parent)
        .any(|e| !(replacing && Some(e) == child));
    let doctype_follows =
        child.is_some_and(|c| following_siblings(dom, c).any(|s| is_doctype(dom, s)));
    let element_error = || hierarchy("A document can have only one element child");
    match dom.kind(node) {
        NodeKind::DocumentFragment(_) => {
            let elements = dom.child_elements(node).count();
            let has_text = dom.children(node).any(|c| dom.node(c).is_text());
            if elements > 1 || has_text {
                return Err(element_error());
            }
            if elements == 1
                && (other_element_child
                    || (!replacing && child.is_some_and(|c| is_doctype(dom, c)))
                    || doctype_follows)
            {
                return Err(element_error());
            }
        }
        NodeKind::Element(_) => {
            if other_element_child
                || (!replacing && child.is_some_and(|c| is_doctype(dom, c)))
                || doctype_follows
            {
                return Err(element_error());
            }
        }
        NodeKind::Doctype(_) => {
            let other_doctype = dom
                .children(parent)
                .any(|c| is_doctype(dom, c) && !(replacing && Some(c) == child));
            let element_precedes =
                child.is_some_and(|c| preceding_siblings(dom, c).any(|s| dom.is_element(s)));
            let no_child_but_element =
                !replacing && child.is_none() && dom.child_elements(parent).next().is_some();
            if other_doctype || element_precedes || no_child_but_element {
                return Err(hierarchy(
                    "A document can have only one doctype, before its element",
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

// ---- mutation -------------------------------------------------------------

/// The nodes inserting `node` puts in the tree: a fragment stands for its
/// children.
fn nodes_of<'a>(dom: &Dom, node: &'a NodeId) -> std::borrow::Cow<'a, [NodeId]> {
    use std::borrow::Cow;
    if matches!(dom.kind(*node), NodeKind::DocumentFragment(_)) {
        Cow::Owned(dom.children(*node).collect())
    } else {
        Cow::Borrowed(std::slice::from_ref(node))
    }
}

/// <https://dom.spec.whatwg.org/#concept-node-insert>, without the validity
/// checks: inserts `node` into `parent` before `child`. With
/// `suppress_observers` the caller reports the insertion to mutation
/// observers itself.
pub(crate) fn insert(
    cx: &mut Cx<'_>,
    node: NodeId,
    parent: NodeId,
    child: Option<NodeId>,
    suppress_observers: bool,
) {
    let nodes = nodes_of(&cx.dom(), &node);
    insert_nodes(cx, node, parent, child, suppress_observers, &nodes);
}

fn insert_nodes(
    cx: &mut Cx<'_>,
    node: NodeId,
    parent: NodeId,
    child: Option<NodeId>,
    suppress_observers: bool,
    nodes: &[NodeId],
) {
    let (is_fragment, attached) = {
        let dom = cx.dom();
        (
            matches!(dom.kind(node), NodeKind::DocumentFragment(_)),
            dom.parent(node).is_some(),
        )
    };
    // A detached, same-document fragment with no removal observers or
    // resource hooks can transfer directly. insert_before unlinks each
    // child, recording both changes but rewriting descendant roots once.
    // Keep iterator pre-removal steps immediately before each unlink.
    let transfer = is_fragment && !nodes.is_empty() && child.is_none() && {
        let dom = cx.dom();
        matches!(
            dom.kind(node),
            NodeKind::DocumentFragment(FragmentKind::Plain)
        ) && dom.owner_document(node) == dom.owner_document(parent)
            && !dom.has_control_state()
            && !dom.has_frames()
            && !dom.has_media()
            && !cx.page.has_live_ranges()
            && !cx.page.has_mutation_observers()
            && !crate::custom_elements::has_definitions(cx.page)
            && !crate::stylesheets::needs_removal_steps(cx.page)
            && nodes
                .iter()
                .all(|&n| dom.owner_document(n) == dom.owner_document(parent))
    };
    if transfer {
        for &n in nodes {
            crate::traversal::before_removal(cx.page, n);
            cx.dom_mut().append_child(parent, n);
        }
    } else if is_fragment {
        for &n in nodes.iter() {
            remove(cx, n, true);
        }
        // Adopt the fragment too, even when it was empty. Its detached
        // children are adopted individually below with their callbacks.
        let document = cx.dom().owner_document(parent);
        if cx.dom().owner_document(node) != document {
            cx.dom_mut().adopt_subtree(node, document);
        }
        if nodes.is_empty() {
            return;
        }
        mutation_observer::queue_child_list(cx.page, node, &[], nodes, None, None);
    } else if attached {
        // The node leaves the tree it was in.
        remove(cx, node, false);
    }
    if child.is_some() {
        let dom = cx.dom();
        crate::range::nodes_inserting(cx.page, &dom, parent, child, nodes.len() as u32);
    }
    let previous = if transfer {
        cx.dom().prev_sibling(nodes[0])
    } else {
        let mut dom = cx.dom_mut();
        let previous = match child {
            Some(child) => dom.prev_sibling(child),
            None => dom.last_child(parent),
        };
        let document = dom.owner_document(parent);
        let mut adopted = Vec::new();
        for &n in nodes.iter() {
            dom.insert_before(parent, n, child);
            let old = dom.owner_document(n);
            if old != document {
                dom.adopt_subtree(n, document);
                adopted.push((n, old));
            }
        }
        drop(dom);
        for (n, old) in adopted {
            crate::custom_elements::subtree_adopted(cx.page, n, old, document);
        }
        previous
    };
    if !suppress_observers {
        mutation_observer::queue_child_list(cx.page, parent, nodes, &[], previous, child);
    }
    if cx.dom().has_control_state() {
        for &child in nodes.iter().rev() {
            crate::element::control_moved(cx, child);
        }
    }
    scripting::nodes_inserted(cx, parent, nodes);
}

/// Move an existing node without running insertion/removal steps which tear
/// down its focus, frames, resource loads and script state. Live ranges and
/// mutation observers still see the removal and insertion.
pub fn move_before(
    cx: &mut Cx<'_>,
    parent: NodeId,
    node: NodeId,
    child: Option<NodeId>,
) -> Fallible<()> {
    let (old, previous, next, reference, connected) = {
        let dom = cx.dom();
        if !dom.contains(node) || !dom.contains(parent) {
            return Err(stale());
        }
        if !matches!(
            dom.kind(node),
            NodeKind::Element(_)
                | NodeKind::Text(_)
                | NodeKind::Comment(_)
                | NodeKind::ProcessingInstruction { .. }
        ) || dom.shadow_including_root(node) != dom.shadow_including_root(parent)
        {
            return Err(hierarchy(
                "Moving requires an element or character data in the same tree",
            ));
        }
        ensure_validity(&dom, node, parent, child, false)?;
        let old = dom
            .parent(node)
            .ok_or_else(|| hierarchy("The moved node needs a parent"))?;
        let next = dom.next_sibling(node);
        (
            old,
            dom.prev_sibling(node),
            next,
            if child == Some(node) { next } else { child },
            dom.is_connected(node),
        )
    };
    let focused = cx.page.document_state.borrow().focused.filter(|&f| {
        let d = cx.dom();
        d.contains(f) && (f == node || d.ancestors(f).any(|a| a == node))
    });
    if let Some(f) = focused {
        crate::element::mark_focus(&mut cx.dom_mut(), f, false);
    }
    crate::forms::leaving_options(cx, node);
    crate::traversal::before_removal(cx.page, node);
    {
        let mut dom = cx.dom_mut();
        crate::range::node_removing(cx.page, &dom, node, old);
        dom.detach(node);
    }
    if mutation_observer::active(cx.page) {
        mutation_observer::node_removed(cx.page, node, old);
        mutation_observer::queue_child_list(cx.page, old, &[], &[node], previous, next);
    }
    let left = {
        let mut dom = cx.dom_mut();
        let left = match reference {
            Some(n) => dom.prev_sibling(n),
            None => dom.last_child(parent),
        };
        crate::range::nodes_inserting(cx.page, &dom, parent, reference, 1);
        dom.insert_before(parent, node, reference);
        left
    };
    if let Some(f) = focused {
        crate::element::mark_focus(&mut cx.dom_mut(), f, true);
    }
    crate::element::control_moved(cx, node);
    mutation_observer::queue_child_list(cx.page, parent, &[node], &[], left, reference);
    if connected {
        crate::custom_elements::subtree_moved(cx.page, node);
        crate::forms::options_changed(cx.page, &[node]);
        let related = {
            let d = cx.dom();
            d.traverse(node)
                .filter(|&n| {
                    d.is_html_element(n, "option") || d.is_html_element(n, "selectedcontent")
                })
                .collect::<Vec<_>>()
        };
        crate::forms::connected_options(cx, &related, true);
        if crate::document::has_nameable(&cx.dom(), node) {
            cx.page.document_names.changed();
        }
    }
    Ok(())
}

/// <https://dom.spec.whatwg.org/#concept-node-pre-insert>
pub(crate) fn pre_insert(
    cx: &mut Cx<'_>,
    node: NodeId,
    parent: NodeId,
    child: Option<NodeId>,
) -> Fallible<NodeId> {
    let reference = {
        let dom = cx.dom();
        ensure_validity(&dom, node, parent, child, false)?;
        if child == Some(node) {
            dom.next_sibling(node)
        } else {
            child
        }
    };
    insert(cx, node, parent, reference, false);
    Ok(node)
}

pub(crate) fn append(cx: &mut Cx<'_>, node: NodeId, parent: NodeId) -> Fallible<NodeId> {
    pre_insert(cx, node, parent, None)
}

impl crate::PageState {
    /// Deep element clones in a document without form state or custom
    /// element definitions need only copy the arena and registry bindings.
    #[inline]
    pub fn clone_element_subtree(&self, node: NodeId) -> Option<NodeId> {
        let mut dom = self.dom.borrow_mut();
        if dom.has_control_state()
            || crate::custom_elements::has_definitions(self)
            || !dom.get(node)?.as_element()?.is_html()
        {
            return None;
        }
        let copy = dom.clone_subtree(node);
        drop(dom);
        crate::custom_elements::copy_associations(self, node, copy, None);
        Some(copy)
    }

    /// Complete the adoption of a detached, ordinary tree inserted from
    /// the inert template document. Scoped registries survive adoption.
    #[inline]
    pub fn finish_template_adoption(&self, child: NodeId, old: NodeId, document: NodeId) {
        debug_assert_eq!(self.dom.borrow().owner_document(child), document);
        crate::custom_elements::subtree_adopted(self, child, old, document);
    }

    // A negative document-wide test also covers otherwise invisible hooks
    // such as non-modal dialogs, stylesheets and CSS animation sets.
    #[inline]
    fn simple_removal(&self, dom: &Dom, parent: NodeId) -> bool {
        !dom.has_control_state()
            && !dom.has_frames()
            && !dom.has_media()
            && !dom.may_have_named_elements()
            && !dom.has_shadow_roots()
            && !dom.has_dialog()
            && dom.top_layer().is_empty()
            && !self.has_mutation_observers()
            && !self.has_live_ranges()
            && !crate::custom_elements::has_definitions(self)
            && self.document_state.borrow().focused.is_none()
            && !dom.is_html_element(parent, "style")
            && !crate::stylesheets::needs_removal_steps(self)
    }

    /// Remove a verified child without entering a script context. Iterators
    /// observe every unlink, even in documents without ranges or observers.
    #[inline]
    pub fn remove_light_child(&self, parent: NodeId, child: NodeId) -> bool {
        {
            let dom = self.dom.borrow();
            if dom.get(child).and_then(|n| n.parent()) != Some(parent)
                || !self.simple_removal(&dom, parent)
            {
                return false;
            }
        }
        self.detach_light_child(child);
        true
    }

    #[inline]
    fn detach_light_child(&self, child: NodeId) {
        crate::frames::embedding_removed(self, child);
        crate::traversal::before_removal(self, child);
        self.dom.borrow_mut().detach(child);
    }

    /// In a hook-free tree no removal can run script, so the decision stays
    /// valid throughout replacement and we need no old child snapshot.
    pub fn clear_light_children(&self, parent: NodeId) -> bool {
        let mut next = {
            let dom = self.dom.borrow();
            if !self.simple_removal(&dom, parent) {
                return false;
            }
            dom.first_child(parent)
        };
        while let Some(child) = next {
            next = self.dom.borrow().next_sibling(child);
            self.detach_light_child(child);
        }
        true
    }

    /// A caller that has ruled out hooks on the subtree can move it
    /// within a single light parent without resetting descendant roots.
    /// NodeIterator pre-removal is observable even without live ranges.
    #[inline]
    pub fn reorder_plain_child(
        &self,
        parent: NodeId,
        child: NodeId,
        reference: Option<NodeId>,
    ) -> bool {
        {
            let dom = self.dom.borrow();
            if dom.parent(child) != Some(parent)
                || dom.has_shadow_roots()
                || dom.has_frames()
                || dom.has_control_state()
                || dom.has_media()
                || !dom.top_layer().is_empty()
                || self.document_state.borrow().focused.is_some()
                || self.has_mutation_observers()
                || self.has_live_ranges()
                || crate::custom_elements::has_definitions(self)
                || crate::stylesheets::needs_removal_steps(self)
            {
                return false;
            }
        }
        crate::traversal::before_removal(self, child);
        let mut dom = self.dom.borrow_mut();
        let before = if reference == Some(child) {
            dom.next_sibling(child)
        } else {
            reference
        };
        dom.insert_before(parent, child, before);
        true
    }
}

/// <https://dom.spec.whatwg.org/#concept-node-remove>: removes `node` from
/// its parent, if it has one, keeping it (and its subtree) alive. With
/// `suppress_observers` the caller reports the removal to mutation
/// observers itself.
pub(crate) fn remove(cx: &mut Cx<'_>, node: NodeId, suppress_observers: bool) {
    let (connected, has_forms, has_select, has_frames, has_media, has_sheets) = {
        let dom = cx.dom();
        let Some(parent) = dom.get(node).and_then(|n| n.parent()) else {
            return;
        };
        if !dom.has_control_state()
            && !dom.has_frames()
            && !dom.has_media()
            && !dom.may_have_named_elements()
            && !dom.has_shadow_roots()
            && !cx.page.has_mutation_observers()
            && !cx.page.has_live_ranges()
            && !crate::custom_elements::has_definitions(cx.page)
            && cx.page.document_state.borrow().focused.is_none()
            && (!dom.has_sheets()
                || (!dom.is_html_element(parent, "style")
                    && !crate::stylesheets::needs_removal_steps(cx.page)))
        {
            let connected = dom.is_connected(node);
            drop(dom);
            crate::frames::embedding_removed(cx.page, node);
            crate::traversal::before_removal(cx.page, node);
            if connected {
                crate::overlays::disconnected(cx, node);
            }
            cx.dom_mut().detach(node);
            return;
        }
        (
            dom.is_connected(node),
            dom.has_control_state(),
            dom.has_select(),
            dom.has_frames(),
            dom.has_media(),
            dom.has_sheets(),
        )
    };
    {
        crate::frames::embedding_removed(cx.page, node);
        crate::traversal::before_removal(cx.page, node);
        if has_select {
            crate::forms::leaving_options(cx, node);
            crate::forms::options_changed(cx.page, &[node]);
        }
        if connected {
            let active = cx.page.document_state.borrow().focused.filter(|&f| {
                let d = cx.dom();
                d.contains(f) && (f == node || d.ancestors(f).any(|a| a == node))
            });
            if let Some(f) = active {
                crate::element::mark_focus(&mut cx.dom_mut(), f, false);
                cx.page.document_state.borrow_mut().focused = None;
            }
            crate::overlays::disconnected(cx, node);
            if crate::custom_elements::has_definitions(cx.page) {
                crate::custom_elements::subtree_removed(cx.page, node);
            }
            if has_frames {
                crate::frames::subtree_removed(cx.page, node);
            }
            if crate::document::has_nameable(&cx.dom(), node) {
                cx.page.document_names.changed();
            }
        }
    }
    let (parent, previous, next) = {
        let mut dom = cx.dom_mut();
        if !dom.contains(node) {
            return;
        }
        let Some(parent) = dom.parent(node) else {
            return;
        };
        let siblings = (dom.prev_sibling(node), dom.next_sibling(node));
        if !cx.page.ranges.is_empty() {
            crate::range::node_removing(cx.page, &dom, node, parent);
        }
        dom.detach(node);
        (parent, siblings.0, siblings.1)
    };
    if has_forms {
        crate::element::control_moved(cx, node);
    }
    if crate::custom_elements::has_definitions(cx.page) {
        crate::custom_elements::forms_detached(cx.page, node);
    }
    if has_sheets {
        crate::stylesheets::subtree_removed(cx.page, node);
    }
    if has_media {
        if cx.dom().is_html_element(node, "track") {
            crate::media_elements::tracks_changed(cx, parent);
        }
        if cx.dom().is_html_element(node, "source") {
            crate::canvas::update_picture(cx.page, parent);
        }
    }
    if has_sheets && !suppress_observers && cx.dom().is_html_element(parent, "style") {
        crate::stylesheets::style_text_changed(cx.page, parent);
    }
    if mutation_observer::active(cx.page) {
        mutation_observer::node_removed(cx.page, node, parent);
        if !suppress_observers {
            mutation_observer::queue_child_list(cx.page, parent, &[], &[node], previous, next);
        }
    }
}

/// <https://dom.spec.whatwg.org/#concept-node-replace>
pub(crate) fn replace(
    cx: &mut Cx<'_>,
    child: NodeId,
    node: NodeId,
    parent: NodeId,
) -> Fallible<NodeId> {
    let (reference, previous, nodes) = {
        let dom = cx.dom();
        ensure_validity(&dom, node, parent, Some(child), true)?;
        // `node` itself is on its way out of where it is.
        let next = dom.next_sibling(child);
        let reference = if next == Some(node) {
            dom.next_sibling(node)
        } else {
            next
        };
        let previous = dom.prev_sibling(child);
        let previous = if previous == Some(node) {
            dom.prev_sibling(node)
        } else {
            previous
        };
        (reference, previous, nodes_of(&dom, &node))
    };
    // An existing replacement is removed first. Observers of its source
    // must see both original neighbors, including the child being replaced.
    // With self-replacement this is the sole removal, followed by a
    // separate insertion at the original position.
    if cx.dom().parent(node).is_some() {
        remove(cx, node, false);
    }
    let removed = if child == node {
        &[][..]
    } else {
        remove(cx, child, true);
        std::slice::from_ref(&child)
    };
    insert(cx, node, parent, reference, true);
    mutation_observer::queue_child_list(cx.page, parent, &nodes, removed, previous, reference);
    Ok(child)
}

/// The parser has never exposed these new nodes or their temporary
/// parent to script. Only the *old* children can have observers, range
/// endpoints, focus, CSS effects, iterators or other removal state.
pub(crate) fn replace_with_plain_fragment(cx: &mut Cx<'_>, fragment: NodeId, parent: NodeId) {
    let removed: Vec<_> = cx.dom().children(parent).collect();
    for &child in &removed {
        remove(cx, child, true);
    }
    let added = {
        let mut dom = cx.dom_mut();
        let added: Vec<_> = dom.children(fragment).collect();
        for &child in &added {
            dom.append_child(parent, child);
        }
        added
    };
    if !added.is_empty() {
        mutation_observer::queue_child_list(cx.page, fragment, &[], &added, None, None);
        // The scanner excludes controls and all element insertion
        // hooks. A select ancestor can still need selectedness reset.
        if cx.dom().has_select() {
            crate::forms::options_changed(cx.page, &added);
        }
    }
    mutation_observer::queue_child_list(cx.page, parent, &added, &removed, None, None);
}

/// <https://dom.spec.whatwg.org/#concept-node-replace-all>
pub(crate) fn replace_all(cx: &mut Cx<'_>, node: Option<NodeId>, parent: NodeId) {
    if cx.page.clear_light_children(parent) {
        if let Some(node) = node {
            insert(cx, node, parent, None, true);
        }
        return;
    }
    let (removed, added) = {
        let dom = cx.dom();
        let removed: Vec<NodeId> = dom.children(parent).collect();
        let added = node.as_ref().map(|n| nodes_of(&dom, n)).unwrap_or_default();
        (removed, added)
    };
    let before = cx.dom().structure_version();
    for &child in &removed {
        remove(cx, child, true);
    }
    if let Some(node) = node {
        // Reuse the snapshot unless removal steps made further edits.
        if cx.dom().structure_version() == before + removed.len() as u64 {
            insert_nodes(cx, node, parent, None, true, &added);
        } else {
            insert(cx, node, parent, None, true);
        }
    }
    mutation_observer::queue_child_list(cx.page, parent, &added, &removed, None, None);
}

/// <https://dom.spec.whatwg.org/#string-replace-all>
pub(crate) fn string_replace_all(cx: &mut Cx<'_>, text: String, parent: NodeId) {
    let (first, single_text) = {
        let dom = cx.dom();
        let first = dom.first_child(parent);
        (
            first,
            first.is_none_or(|id| dom.node(id).is_text() && dom.last_child(parent) == first),
        )
    };
    let node = (!text.is_empty()).then(|| cx.dom_mut().create_text(text));
    if !single_text {
        replace_all(cx, node, parent);
        return;
    }
    // Always detach the old node and keep its identity and data intact.
    // Only the newly created text is known to have no previous parent,
    // descendants, form control, script, or live endpoints of its own.
    if let Some(old) = first {
        remove(cx, old, true);
    }
    if let Some(new) = node {
        let notify = {
            let mut dom = cx.dom_mut();
            let document = dom.owner_document(parent);
            dom.append_child(parent, new);
            if dom.owner_document(new) != document {
                dom.adopt_subtree(new, document);
            }
            dom.is_connected(parent) || dom.is_html_element(parent, "picture")
        };
        // Appending at the end leaves preexisting range offsets intact.
        // Connected parents may themselves be scripts or form controls.
        if notify {
            scripting::nodes_inserted(cx, parent, &[new]);
        }
    }
    if node.is_none() && first.is_some() && cx.dom().is_html_element(parent, "style") {
        crate::stylesheets::style_text_changed(cx.page, parent);
    }
    mutation_observer::queue_child_list(
        cx.page,
        parent,
        node.as_slice(),
        first.as_slice(),
        None,
        None,
    );
}

/// <https://dom.spec.whatwg.org/#converting-nodes-into-a-node>
pub(crate) fn convert_nodes(cx: &mut Cx<'_>, nodes: Vec<NodeOrString>) -> Fallible<NodeId> {
    let (ids, fragment) = {
        let mut dom = cx.dom_mut();
        let mut ids = Vec::with_capacity(nodes.len());
        for n in nodes {
            ids.push(match n {
                NodeOrString::Node(id) => {
                    if !dom.contains(id) {
                        return Err(stale());
                    }
                    id
                }
                NodeOrString::String(s) => dom.create_text(s),
            });
        }
        if ids.len() == 1 {
            return Ok(ids[0]);
        }
        (ids, dom.create_fragment(FragmentKind::Plain))
    };
    for id in ids {
        // Moving a node into the fragment takes it from its old parent.
        remove(cx, id, false);
        cx.dom_mut().append_child(fragment, id);
    }
    Ok(fragment)
}

/// Creates an element node, with the contents fragment a `<template>` needs.
pub(crate) fn create_element_node(dom: &mut Dom, name: catpaw_dom::QualName) -> NodeId {
    let is_template = name.ns == catpaw_dom::ns!(html) && &*name.local == "template";
    let id = dom.create_element(name, Vec::new());
    if is_template {
        let contents = dom.create_fragment(FragmentKind::TemplateContents { host: id });
        if let Some(el) = dom.element_mut(id) {
            el.template_contents = Some(contents);
        }
    }
    id
}

/// <https://dom.spec.whatwg.org/#concept-node-clone>
pub(crate) fn clone_node(cx: &Cx<'_>, node: NodeId, deep: bool) -> Fallible<NodeId> {
    clone_with_registry(cx, node, deep, None)
}

fn copy_control_values(cx: &Cx<'_>, source: NodeId, target: NodeId, deep: bool) {
    if !cx.dom().has_control_state() {
        return;
    }
    let pairs = {
        let d = cx.dom();
        d.traverse(source)
            .zip(d.traverse(target))
            .take(if deep { usize::MAX } else { 1 })
            .filter(|&(a, b)| {
                ["input", "textarea", "option"]
                    .iter()
                    .any(|tag| d.is_html_element(a, tag) && d.is_html_element(b, tag))
            })
            .collect::<Vec<_>>()
    };
    for (a, b) in pairs {
        let mut states = cx.page.form_state.borrow_mut();
        if let Some(old) = states.get(&a).cloned() {
            states.insert(
                b,
                crate::page::FormControlState {
                    value: old.value,
                    checked: old.checked,
                    selected: old.selected,
                    initial_selection: old.initial_selection,
                    ..Default::default()
                },
            );
        }
        let mut d = cx.dom_mut();
        let Some(old) = d.element(a) else { continue };
        let values = (
            old.checked,
            old.indeterminate,
            old.value_empty,
            old.value_rtl,
        );
        if let Some(new) = d.element_mut(b) {
            (
                new.checked,
                new.indeterminate,
                new.value_empty,
                new.value_rtl,
            ) = values;
        }
    }
}

pub(crate) fn clone_with_registry(
    cx: &Cx<'_>,
    node: NodeId,
    deep: bool,
    registry: Option<crate::custom_elements::Scope>,
) -> Fallible<NodeId> {
    let mut dom = cx.dom_mut();
    if !dom.contains(node) {
        return Err(stale());
    }
    if deep {
        let copy = dom.clone_subtree(node);
        drop(dom);
        copy_control_values(cx, node, copy, true);
        crate::custom_elements::copy_associations(cx.page, node, copy, registry);
        crate::custom_elements::subtree_created(cx.page, copy);
        return Ok(copy);
    }
    if let NodeKind::Document(data) = dom.kind(node) {
        let data = data.as_ref().clone();
        return Ok(dom.create_document(data));
    }
    let kind = match dom.kind(node) {
        NodeKind::Element(el) => {
            let mut cloned = ElementData::new(el.name.clone(), el.attrs.to_vec());
            cloned.script_already_started = el.script_already_started;
            cloned.mathml_annotation_xml_integration_point =
                el.mathml_annotation_xml_integration_point;
            NodeKind::Element(cloned)
        }
        NodeKind::DocumentFragment(_) => NodeKind::DocumentFragment(FragmentKind::Plain),
        other => other.clone(),
    };
    let is_template = matches!(&kind, NodeKind::Element(el)
        if el.is_html() && &*el.name.local == "template");
    let cdata = dom.node(node).cdata;
    let new = dom.create(kind);
    dom.node_mut(new).cdata = cdata;
    // Clonable shadow roots include their own subtree independently of
    // the light-DOM children (e.g. a partially selected range host).
    dom.clone_shadow_tree(node, new, true);
    if is_template {
        let contents = dom.create_fragment(FragmentKind::TemplateContents { host: new });
        if let Some(el) = dom.element_mut(new) {
            el.template_contents = Some(contents);
        }
    }
    // A clone belongs to the document of its original.
    let document = dom.owner_document(node);
    dom.adopt_subtree(new, document);
    drop(dom);
    copy_control_values(cx, node, new, false);
    crate::custom_elements::copy_associations(cx.page, node, new, registry);
    crate::custom_elements::subtree_created(cx.page, new);
    Ok(new)
}

/// Compare tree structure across independent document arenas. Node IDs
/// are meaningful only together with their original document.
pub fn nodes_equal(dom: &Dom, a: NodeId, other: &Dom, b: NodeId) -> bool {
    let mut pending = vec![(a, b)];
    while let Some((a, b)) = pending.pop() {
        if dom.node(a).cdata != other.node(b).cdata {
            return false;
        }
        let same = match (dom.kind(a), other.kind(b)) {
            (NodeKind::Doctype(x), NodeKind::Doctype(y)) => x == y,
            (NodeKind::Element(x), NodeKind::Element(y)) => {
                x.name.ns == y.name.ns
                    && x.name.prefix == y.name.prefix
                    && x.name.local == y.name.local
                    && x.attrs.len() == y.attrs.len()
                    && x.attrs.iter().all(|attr| {
                        y.attrs.iter().any(|other| {
                            other.name.ns == attr.name.ns
                                && other.name.local == attr.name.local
                                && other.value == attr.value
                        })
                    })
            }
            (NodeKind::Text(x), NodeKind::Text(y))
            | (NodeKind::Comment(x), NodeKind::Comment(y)) => x == y,
            (
                NodeKind::ProcessingInstruction {
                    target: t1,
                    data: d1,
                },
                NodeKind::ProcessingInstruction {
                    target: t2,
                    data: d2,
                },
            ) => t1 == t2 && d1 == d2,
            (NodeKind::Document(_), NodeKind::Document(_))
            | (NodeKind::DocumentFragment(_), NodeKind::DocumentFragment(_)) => true,
            _ => false,
        };
        if !same {
            return false;
        }
        let mut x = dom.children(a);
        let mut y = other.children(b);
        loop {
            match (x.next(), y.next()) {
                (None, None) => break,
                (Some(a), Some(b)) => pending.push((a, b)),
                _ => return false,
            }
        }
    }
    true
}

/// Whether `a` precedes `b` in tree order; both must be in the same tree
/// and neither an ancestor of the other.
fn precedes(dom: &Dom, a: NodeId, b: NodeId) -> bool {
    let chain = |n: NodeId| {
        let mut v: Vec<NodeId> = std::iter::once(n).chain(dom.ancestors(n)).collect();
        v.reverse();
        v
    };
    let (ca, cb) = (chain(a), chain(b));
    let common = ca.iter().zip(&cb).take_while(|(x, y)| x == y).count();
    let (Some(&x), Some(&y)) = (ca.get(common), cb.get(common)) else {
        return ca.len() < cb.len();
    };
    following_siblings(dom, x).any(|s| s == y)
}

/// The parent to parse and insert relative to for `before`/`after`/
/// `replaceWith`: the first sibling in the given direction not in `nodes`.
fn viable_sibling(
    dom: &Dom,
    node: NodeId,
    nodes: &[NodeOrString],
    forward: bool,
) -> Option<NodeId> {
    let excluded = |id: NodeId| {
        nodes
            .iter()
            .any(|n| matches!(n, NodeOrString::Node(x) if *x == id))
    };
    let step = |n: NodeId| {
        if forward {
            dom.next_sibling(n)
        } else {
            dom.prev_sibling(n)
        }
    };
    let mut cur = step(node);
    while let Some(n) = cur {
        if !excluded(n) {
            return Some(n);
        }
        cur = step(n);
    }
    None
}

// ---------------------------------------------------------------- bindings

/// <https://dom.spec.whatwg.org/#locate-a-namespace>
fn locate_namespace(dom: &Dom, node: NodeId, prefix: Option<&str>) -> Option<String> {
    match dom.kind(node) {
        NodeKind::Element(el) => {
            match prefix {
                Some("xml") => return Some(catpaw_dom::ns!(xml).to_string()),
                Some("xmlns") => return Some(catpaw_dom::ns!(xmlns).to_string()),
                _ => {}
            }
            if !el.name.ns.is_empty() && el.name.prefix.as_deref() == prefix {
                return Some(el.name.ns.to_string());
            }
            let declared = el.attrs.iter().find(|a| {
                a.name.ns == catpaw_dom::ns!(xmlns)
                    && match prefix {
                        Some(p) => a.name.prefix.as_deref() == Some("xmlns") && &*a.name.local == p,
                        None => a.name.prefix.is_none() && &*a.name.local == "xmlns",
                    }
            });
            if let Some(attr) = declared {
                return (!attr.value.is_empty()).then(|| attr.value.clone());
            }
            dom.parent_element(node)
                .and_then(|p| locate_namespace(dom, p, prefix))
        }
        NodeKind::Document(_) => dom
            .child_elements(node)
            .next()
            .and_then(|e| locate_namespace(dom, e, prefix)),
        NodeKind::Doctype(_) | NodeKind::DocumentFragment(_) => None,
        _ => dom
            .parent_element(node)
            .and_then(|p| locate_namespace(dom, p, prefix)),
    }
}

/// <https://dom.spec.whatwg.org/#locate-a-namespace-prefix>
fn locate_namespace_prefix(dom: &Dom, element: NodeId, namespace: &str) -> Option<String> {
    let el = dom.element(element)?;
    if &*el.name.ns == namespace
        && let Some(prefix) = &el.name.prefix
    {
        return Some(prefix.to_string());
    }
    if let Some(attr) = el.attrs.iter().find(|a| {
        a.name.ns == catpaw_dom::ns!(xmlns)
            && a.name.prefix.as_deref() == Some("xmlns")
            && a.value == namespace
    }) {
        return Some(attr.name.local.to_string());
    }
    dom.parent_element(element)
        .and_then(|p| locate_namespace_prefix(dom, p, namespace))
}

impl web::NodeImpl for Web {
    fn node_type(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u16> {
        check(cx, this)?;
        Ok(match cx.dom().kind(this) {
            NodeKind::Element(_) => ELEMENT_NODE,
            NodeKind::Text(_) if cx.dom().node(this).cdata => CDATA_SECTION_NODE,
            NodeKind::Text(_) => TEXT_NODE,
            NodeKind::ProcessingInstruction { .. } => PROCESSING_INSTRUCTION_NODE,
            NodeKind::Comment(_) => COMMENT_NODE,
            NodeKind::Document(_) => DOCUMENT_NODE,
            NodeKind::Doctype(_) => DOCUMENT_TYPE_NODE,
            NodeKind::DocumentFragment(_) => DOCUMENT_FRAGMENT_NODE,
        })
    }

    fn node_name(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        check(cx, this)?;
        let dom = cx.dom();
        Ok(match dom.kind(this) {
            NodeKind::Element(el) => {
                let name = qualified_name(el);
                if el.is_html() && in_html_document(&dom, this) {
                    name.to_ascii_uppercase()
                } else {
                    name
                }
            }
            NodeKind::Text(_) if dom.node(this).cdata => "#cdata-section".to_string(),
            NodeKind::Text(_) => "#text".to_string(),
            NodeKind::ProcessingInstruction { target, .. } => target.clone(),
            NodeKind::Comment(_) => "#comment".to_string(),
            NodeKind::Document(_) => "#document".to_string(),
            NodeKind::Doctype(d) => d.name.clone(),
            NodeKind::DocumentFragment(_) => "#document-fragment".to_string(),
        })
    }

    fn base_uri(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        check(cx, this)?;
        Ok(base_url(cx, this).map_or_else(|| "about:blank".to_string(), |url| url.to_string()))
    }

    fn is_connected(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        check(cx, this)?;
        Ok(cx.dom().in_document_tree(this))
    }

    fn owner_document(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        let document = cx.dom().owner_document(this);
        Ok((this != document).then_some(document))
    }

    fn get_root_node(
        cx: &mut Cx<'_>,
        this: NodeId,
        options: web::GetRootNodeOptions,
    ) -> Fallible<NodeId> {
        check(cx, this)?;
        let dom = cx.dom();
        Ok(if options.composed {
            dom.shadow_including_root(this)
        } else {
            dom.root_of(this)
        })
    }

    fn parent_node(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        Ok(cx.dom().parent(this))
    }

    fn parent_element(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        Ok(cx.dom().parent_element(this))
    }

    fn has_child_nodes(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        check(cx, this)?;
        Ok(cx.dom().has_children(this))
    }

    fn child_nodes(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        Ok(collections::node_list(
            cx.page,
            ListSource::ChildNodes(this),
        ))
    }

    fn first_child(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        Ok(cx.dom().first_child(this))
    }

    fn last_child(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        Ok(cx.dom().last_child(this))
    }

    fn previous_sibling(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        Ok(cx.dom().prev_sibling(this))
    }

    fn next_sibling(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        Ok(cx.dom().next_sibling(this))
    }

    fn node_value(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<String>> {
        Ok(char_data(&cx.dom(), this).map(str::to_string))
    }

    fn set_node_value(cx: &mut Cx<'_>, this: NodeId, value: Option<String>) -> Fallible<()> {
        if char_data(&cx.dom(), this).is_some() {
            set_char_data(cx, this, value.unwrap_or_default())?;
        }
        Ok(())
    }

    fn text_content(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<String>> {
        check(cx, this)?;
        let dom = cx.dom();
        Ok(match dom.kind(this) {
            NodeKind::Document(_) | NodeKind::Doctype(_) => None,
            _ => Some(dom.text_content(this)),
        })
    }

    fn set_text_content(cx: &mut Cx<'_>, this: NodeId, value: Option<String>) -> Fallible<()> {
        check(cx, this)?;
        let value = value.unwrap_or_default();
        let is_container = matches!(
            cx.dom().kind(this),
            NodeKind::Element(_) | NodeKind::DocumentFragment(_)
        );
        if is_container {
            string_replace_all(cx, value, this);
            Ok(())
        } else if char_data(&cx.dom(), this).is_some() {
            set_char_data(cx, this, value)
        } else {
            Ok(())
        }
    }

    fn normalize(cx: &mut Cx<'_>, this: NodeId) -> Fallible<()> {
        check(cx, this)?;
        let texts: Vec<NodeId> = {
            let dom = cx.dom();
            dom.descendants(this)
                .filter(|&n| dom.node(n).is_text() && !dom.node(n).cdata)
                .collect()
        };
        for text in texts {
            let (parent, mut prefix) = {
                let dom = cx.dom();
                // An earlier sibling can already have absorbed this node.
                let Some(parent) = dom.parent(text) else {
                    continue;
                };
                (
                    parent,
                    utf16_len(dom.node(text).as_text().unwrap_or_default()),
                )
            };
            if prefix == 0 {
                remove(cx, text, false);
                continue;
            }
            let mut at = None;
            loop {
                let next = {
                    let dom = cx.dom();
                    dom.next_sibling(text)
                        .filter(|&n| dom.node(n).is_text() && !dom.node(n).cdata)
                };
                let Some(next) = next else {
                    break;
                };
                let suffix = data_of(cx, next)?;
                // Empty siblings have endpoints too. Relocate them before
                // removal even when there is no character data to append.
                let index = *at.get_or_insert_with(|| {
                    cx.dom()
                        .children(parent)
                        .position(|n| n == text)
                        .unwrap_or_default() as u32
                        + 1
                });
                let length = utf16_len(&suffix);
                if !suffix.is_empty() {
                    // Append one sibling, publish its old value and relocate
                    // UTF-16 endpoints before queuing that sibling's removal.
                    // Keep the growing string in the arena so a long run with
                    // no old-value observer does not copy every prefix.
                    let old_len = {
                        let mut dom = cx.dom_mut();
                        let Some(NodeKind::Text(body)) = dom.get_mut(text).map(|n| &mut n.kind)
                        else {
                            return Err(stale());
                        };
                        let len = body.len();
                        body.push_str(&suffix);
                        len
                    };
                    crate::range::data_replaced(cx.page, text, prefix, 0, length);
                    {
                        let dom = cx.dom();
                        let body = dom.node(text).as_text().ok_or_else(stale)?;
                        mutation_observer::queue_character_data(cx.page, text, &body[..old_len]);
                    }
                    scripting::character_data_changed(cx, text);
                }
                crate::range::merge_text(cx.page, parent, index, next, text, prefix);
                prefix = prefix.saturating_add(length);
                remove(cx, next, false);
            }
        }
        Ok(())
    }

    fn clone_node(cx: &mut Cx<'_>, this: NodeId, subtree: bool) -> Fallible<NodeId> {
        clone_node(cx, this, subtree)
    }

    fn is_equal_node(cx: &mut Cx<'_>, this: NodeId, other_node: Option<NodeId>) -> Fallible<bool> {
        check(cx, this)?;
        let dom = cx.dom();
        Ok(other_node.is_some_and(|o| dom.contains(o) && nodes_equal(&dom, this, &dom, o)))
    }

    fn is_same_node(_cx: &mut Cx<'_>, this: NodeId, other_node: Option<NodeId>) -> Fallible<bool> {
        Ok(other_node == Some(this))
    }

    fn lookup_prefix(
        cx: &mut Cx<'_>,
        this: NodeId,
        namespace: Option<String>,
    ) -> Fallible<Option<String>> {
        let Some(namespace) = namespace.filter(|n| !n.is_empty()) else {
            return Ok(None);
        };
        let dom = cx.dom();
        let element = match dom.kind(this) {
            NodeKind::Element(_) => Some(this),
            NodeKind::Document(_) => dom.child_elements(this).next(),
            NodeKind::Doctype(_) | NodeKind::DocumentFragment(_) => None,
            _ => dom.parent_element(this),
        };
        Ok(element.and_then(|e| locate_namespace_prefix(&dom, e, &namespace)))
    }

    fn lookup_namespace_uri(
        cx: &mut Cx<'_>,
        this: NodeId,
        prefix: Option<String>,
    ) -> Fallible<Option<String>> {
        let prefix = prefix.filter(|p| !p.is_empty());
        Ok(locate_namespace(&cx.dom(), this, prefix.as_deref()))
    }

    fn is_default_namespace(
        cx: &mut Cx<'_>,
        this: NodeId,
        namespace: Option<String>,
    ) -> Fallible<bool> {
        let namespace = namespace.filter(|n| !n.is_empty());
        Ok(locate_namespace(&cx.dom(), this, None) == namespace)
    }

    fn compare_document_position(cx: &mut Cx<'_>, this: NodeId, other: NodeId) -> Fallible<u16> {
        check(cx, this)?;
        check(cx, other)?;
        if this == other {
            return Ok(0);
        }
        let dom = cx.dom();
        if dom.root_of(this) != dom.root_of(other) {
            // Any consistent order will do for nodes in different trees.
            let order = if other < this {
                DOCUMENT_POSITION_PRECEDING
            } else {
                DOCUMENT_POSITION_FOLLOWING
            };
            return Ok(DOCUMENT_POSITION_DISCONNECTED
                | DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC
                | order);
        }
        if dom.ancestors(this).any(|a| a == other) {
            return Ok(DOCUMENT_POSITION_CONTAINS | DOCUMENT_POSITION_PRECEDING);
        }
        if dom.ancestors(other).any(|a| a == this) {
            return Ok(DOCUMENT_POSITION_CONTAINED_BY | DOCUMENT_POSITION_FOLLOWING);
        }
        Ok(if precedes(&dom, other, this) {
            DOCUMENT_POSITION_PRECEDING
        } else {
            DOCUMENT_POSITION_FOLLOWING
        })
    }

    fn contains(cx: &mut Cx<'_>, this: NodeId, other: Option<NodeId>) -> Fallible<bool> {
        let dom = cx.dom();
        Ok(other
            .is_some_and(|o| dom.contains(o) && (o == this || dom.ancestors(o).any(|a| a == this))))
    }

    fn insert_before(
        cx: &mut Cx<'_>,
        this: NodeId,
        node: NodeId,
        child: Option<NodeId>,
    ) -> Fallible<NodeId> {
        pre_insert(cx, node, this, child)
    }

    fn append_child(cx: &mut Cx<'_>, this: NodeId, node: NodeId) -> Fallible<NodeId> {
        append(cx, node, this)
    }

    fn replace_child(
        cx: &mut Cx<'_>,
        this: NodeId,
        node: NodeId,
        child: NodeId,
    ) -> Fallible<NodeId> {
        replace(cx, child, node, this)
    }

    fn remove_child(cx: &mut Cx<'_>, this: NodeId, child: NodeId) -> Fallible<NodeId> {
        check(cx, this)?;
        check(cx, child)?;
        if cx.dom().parent(child) != Some(this) {
            return Err(Exception::not_found(
                "The node to be removed is not a child of this node",
            ));
        }
        remove(cx, child, false);
        Ok(child)
    }
}

impl web::ParentNodeImpl for Web {
    fn children(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        Ok(collections::html_collection(
            cx.page,
            ListSource::ChildElements(this),
        ))
    }

    fn first_element_child(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        Ok(cx.dom().child_elements(this).next())
    }

    fn last_element_child(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        let dom = cx.dom();
        let mut child = dom.last_child(this);
        while let Some(id) = child {
            if dom.is_element(id) {
                return Ok(child);
            }
            child = dom.prev_sibling(id);
        }
        Ok(None)
    }

    fn child_element_count(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u32> {
        check(cx, this)?;
        Ok(cx.dom().child_elements(this).count() as u32)
    }

    fn prepend(cx: &mut Cx<'_>, this: NodeId, nodes: Vec<NodeOrString>) -> Fallible<()> {
        check(cx, this)?;
        let node = convert_nodes(cx, nodes)?;
        let first = cx.dom().first_child(this);
        pre_insert(cx, node, this, first).map(drop)
    }

    fn append(cx: &mut Cx<'_>, this: NodeId, nodes: Vec<NodeOrString>) -> Fallible<()> {
        check(cx, this)?;
        let node = convert_nodes(cx, nodes)?;
        append(cx, node, this).map(drop)
    }

    fn replace_children(cx: &mut Cx<'_>, this: NodeId, nodes: Vec<NodeOrString>) -> Fallible<()> {
        check(cx, this)?;
        let node = convert_nodes(cx, nodes)?;
        ensure_validity(&cx.dom(), node, this, None, false)?;
        replace_all(cx, Some(node), this);
        Ok(())
    }

    fn query_selector(
        cx: &mut Cx<'_>,
        this: NodeId,
        selectors: String,
    ) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        crate::frames::refresh_query(cx.page, this);
        if let Some(list) = cx
            .page
            .query_cache
            .borrow()
            .get(&cx.dom(), this, &selectors)
        {
            return Ok(list.first().copied());
        }
        if let Some(first) = catpaw_style::query::query_simple_first(&cx.dom(), this, &selectors) {
            return Ok(first);
        }
        let parsed = parse_selectors(&selectors)?;
        crate::validation::before_selector(cx, this, &selectors);
        Ok(catpaw_style::query::query_first(&cx.dom(), this, &parsed))
    }

    fn query_selector_all(cx: &mut Cx<'_>, this: NodeId, selectors: String) -> Fallible<ObjectId> {
        check(cx, this)?;
        crate::frames::refresh_query(cx.page, this);
        let cached = cx
            .page
            .query_cache
            .borrow()
            .get(&cx.dom(), this, &selectors)
            .cloned();
        if let Some(items) = cached {
            return Ok(collections::snapshot_node_list(cx.page, items));
        }
        let simple = catpaw_style::query::query_simple(&cx.dom(), this, &selectors);
        let items = if let Some(items) = simple {
            items
        } else {
            let parsed = parse_selectors(&selectors)?;
            crate::validation::before_selector(cx, this, &selectors);
            catpaw_style::query::query_all(&cx.dom(), this, &parsed)
        };
        if !QueryCache::eligible(&selectors, items.len()) {
            return Ok(collections::static_node_list(cx.page, items));
        }
        let snapshot: std::rc::Rc<[NodeId]> = items.into();
        cx.page
            .query_cache
            .borrow_mut()
            .record(&cx.dom(), this, selectors, snapshot.clone());
        Ok(collections::snapshot_node_list(cx.page, snapshot))
    }
}

/// Static selector snapshots share IDs only within the current DOM revision.
/// The platform still allocates a distinct NodeList for each call. Skip all
/// pseudo-classes, escapes and dynamic validation states. A colon inside a
/// quoted attribute can also conservatively take the full path.
#[derive(Default)]
pub(crate) struct QueryCache {
    revision: Option<(u64, catpaw_dom::QuirksMode)>,
    entries: Vec<QuerySnapshot>,
    nodes: usize,
}

struct QuerySnapshot {
    root: NodeId,
    selector: String,
    matches: std::rc::Rc<[NodeId]>,
}

impl QueryCache {
    const MAX_NODES: usize = 8192;
    const MAX_ENTRIES: usize = 12;

    fn get(&self, dom: &Dom, root: NodeId, selector: &str) -> Option<&std::rc::Rc<[NodeId]>> {
        if self.revision != Some((dom.version(), dom.quirks_mode())) {
            return None;
        }
        self.entries
            .iter()
            .rev()
            .find(|s| s.root == root && s.selector == selector)
            .map(|s| &s.matches)
    }

    fn eligible(selector: &str, len: usize) -> bool {
        selector.len() <= 512 && !selector.contains([':', '\\']) && len <= Self::MAX_NODES / 2
    }

    fn record(
        &mut self,
        dom: &Dom,
        root: NodeId,
        selector: String,
        matches: std::rc::Rc<[NodeId]>,
    ) {
        debug_assert!(Self::eligible(&selector, matches.len()));
        let revision = Some((dom.version(), dom.quirks_mode()));
        if self.revision != revision {
            self.revision = revision;
            self.nodes = 0;
            self.entries.clear();
        }
        while self.entries.len() >= Self::MAX_ENTRIES
            || self.nodes + matches.len() > Self::MAX_NODES
        {
            self.nodes -= self.entries.remove(0).matches.len();
        }
        self.nodes += matches.len();
        self.entries.push(QuerySnapshot {
            root,
            selector,
            matches,
        });
    }
}

pub(crate) fn parse_selectors(selectors: &str) -> Fallible<Selectors> {
    Selectors::parse(selectors)
        .ok_or_else(|| Exception::syntax(format!("'{selectors}' is not a valid selector")))
}

impl web::ChildNodeImpl for Web {
    fn before(cx: &mut Cx<'_>, this: NodeId, nodes: Vec<NodeOrString>) -> Fallible<()> {
        check(cx, this)?;
        let Some(parent) = cx.dom().parent(this) else {
            return Ok(());
        };
        let viable_previous = viable_sibling(&cx.dom(), this, &nodes, false);
        let node = convert_nodes(cx, nodes)?;
        let reference = match viable_previous {
            Some(p) => cx.dom().next_sibling(p),
            None => cx.dom().first_child(parent),
        };
        pre_insert(cx, node, parent, reference).map(drop)
    }

    fn after(cx: &mut Cx<'_>, this: NodeId, nodes: Vec<NodeOrString>) -> Fallible<()> {
        check(cx, this)?;
        let Some(parent) = cx.dom().parent(this) else {
            return Ok(());
        };
        let viable_next = viable_sibling(&cx.dom(), this, &nodes, true);
        let node = convert_nodes(cx, nodes)?;
        pre_insert(cx, node, parent, viable_next).map(drop)
    }

    fn replace_with(cx: &mut Cx<'_>, this: NodeId, nodes: Vec<NodeOrString>) -> Fallible<()> {
        check(cx, this)?;
        let Some(parent) = cx.dom().parent(this) else {
            return Ok(());
        };
        let viable_next = viable_sibling(&cx.dom(), this, &nodes, true);
        let node = convert_nodes(cx, nodes)?;
        if cx.dom().parent(this) == Some(parent) {
            replace(cx, this, node, parent).map(drop)
        } else {
            pre_insert(cx, node, parent, viable_next).map(drop)
        }
    }

    fn remove(cx: &mut Cx<'_>, this: NodeId) -> Fallible<()> {
        remove(cx, this, false);
        Ok(())
    }
}

impl web::NonDocumentTypeChildNodeImpl for Web {
    fn previous_element_sibling(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        let dom = cx.dom();
        Ok(preceding_siblings(&dom, this).find(|&s| dom.is_element(s)))
    }

    fn next_element_sibling(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        let dom = cx.dom();
        Ok(following_siblings(&dom, this).find(|&s| dom.is_element(s)))
    }
}

impl web::NonElementParentNodeImpl for Web {
    fn get_element_by_id(
        cx: &mut Cx<'_>,
        this: NodeId,
        element_id: String,
    ) -> Fallible<Option<NodeId>> {
        check(cx, this)?;
        if element_id.is_empty() {
            return Ok(None);
        }
        crate::frames::refresh_query(cx.page, this);
        let dom = cx.dom();
        if this != dom.document() {
            return Ok(dom
                .descendants(this)
                .find(|&n| dom.element(n).is_some_and(|e| e.id() == Some(&element_id))));
        }
        Ok(cx.page.id_index.borrow_mut().by_id(&dom, &element_id))
    }
}

/// Which elements the document can name: its elements by `id` (for
/// `getElementById`), and the embed, form, iframe, img and object elements
/// by `name` too (for the window's named properties). The index follows
/// the arena's journal: only the elements a change touched are looked at
/// again, and a change that touches no id or name leaves it as it is.
/// Entries are not taken out when an element leaves or is renamed; they
/// are checked on lookup.
#[derive(Default)]
pub(crate) struct NameIndex {
    /// The DOM version the index has seen.
    synced: Option<u64>,
    /// Elements by `id`, in no particular order.
    ids: HashMap<String, Vec<NodeId>>,
    /// Elements that a `name` names, by name.
    names: HashMap<String, Vec<NodeId>>,
    /// How many times the index was built from the whole document.
    builds: u64,
}

/// Elements whose `name` gives the window a named property.
fn named_by_name(el: &ElementData) -> bool {
    el.is_html()
        && matches!(
            &*el.name.local,
            "embed" | "form" | "img" | "object" | "iframe"
        )
}

impl NameIndex {
    /// Brings the index up to date with the document.
    fn sync(&mut self, dom: &Dom) {
        let version = dom.version();
        if self.synced == Some(version) {
            return;
        }
        let document = dom.document();
        let in_document = |n: NodeId| dom.contains(n) && dom.root_of(n) == document;
        match self.synced.and_then(|synced| dom.changes_since(synced)) {
            Some(changes) => {
                for change in changes {
                    match *change {
                        Change::Inserted { node, .. } if in_document(node) => {
                            for n in dom.traverse(node) {
                                self.add(dom, n);
                            }
                        }
                        Change::Data(node) if in_document(node) => self.add(dom, node),
                        // Whoever left is found out on lookup.
                        _ => {}
                    }
                }
            }
            None => {
                let started = Instant::now();
                self.ids.clear();
                self.names.clear();
                for n in dom.descendants(document) {
                    self.add(dom, n);
                }
                self.builds += 1;
                crate::layout::log_step("name-index", started);
            }
        }
        self.synced = Some(version);
    }

    /// Notes the id and name an element has now.
    fn add(&mut self, dom: &Dom, n: NodeId) {
        let Some(el) = dom.element(n) else {
            return;
        };
        let note = |map: &mut HashMap<String, Vec<NodeId>>, key: &str| {
            if key.is_empty() {
                return;
            }
            let list = map.entry(key.to_string()).or_default();
            if !list.contains(&n) {
                list.push(n);
            }
        };
        if let Some(id) = el.id() {
            note(&mut self.ids, id);
        }
        if named_by_name(el)
            && let Some(name) = el.attr("name")
        {
            note(&mut self.names, name);
        }
    }

    /// The elements of the document filed under `key` that still answer
    /// to it (`valid`), in tree order. Those that do not are dropped.
    fn lookup(
        map: &mut HashMap<String, Vec<NodeId>>,
        dom: &Dom,
        key: &str,
        valid: impl Fn(&ElementData) -> bool,
    ) -> Vec<NodeId> {
        let Some(list) = map.get_mut(key) else {
            return Vec::new();
        };
        let document = dom.document();
        list.retain(|&n| dom.element(n).is_some_and(&valid) && dom.root_of(n) == document);
        if list.is_empty() {
            map.remove(key);
            return Vec::new();
        }
        let mut found = list.clone();
        if found.len() > 1 {
            found.sort_by(|&a, &b| {
                if precedes(dom, a, b) {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                }
            });
        }
        found
    }

    /// The first element of the document with this `id`.
    pub(crate) fn by_id(&mut self, dom: &Dom, id: &str) -> Option<NodeId> {
        if id.is_empty() {
            return None;
        }
        self.sync(dom);
        Self::lookup(&mut self.ids, dom, id, |el| el.id() == Some(id))
            .first()
            .copied()
    }

    /// The elements of the document a window named property `name`
    /// refers to, in tree order: those with that `id`, and the embed,
    /// form, iframe, img and object elements with that `name`.
    pub(crate) fn named(&mut self, dom: &Dom, name: &str) -> Vec<NodeId> {
        if name.is_empty() {
            return Vec::new();
        }
        self.sync(dom);
        let mut found = Self::lookup(&mut self.ids, dom, name, |el| el.id() == Some(name));
        let by_name = Self::lookup(&mut self.names, dom, name, |el| {
            named_by_name(el) && el.attr("name") == Some(name)
        });
        if by_name.is_empty() {
            return found;
        }
        for n in by_name {
            if !found.contains(&n) {
                found.push(n);
            }
        }
        found.sort_by(|&a, &b| {
            if a == b {
                std::cmp::Ordering::Equal
            } else if precedes(dom, a, b) {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            }
        });
        found
    }
}

impl web::CharacterDataImpl for Web {
    fn data(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        data_of(cx, this)
    }

    fn set_data(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        set_char_data(cx, this, value)
    }

    fn length(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u32> {
        Ok(utf16_len(&data_of(cx, this)?))
    }

    fn substring_data(cx: &mut Cx<'_>, this: NodeId, offset: u32, count: u32) -> Fallible<String> {
        substring_utf16(&data_of(cx, this)?, offset, count)
    }

    fn append_data(cx: &mut Cx<'_>, this: NodeId, data: String) -> Fallible<()> {
        let mut current = data_of(cx, this)?;
        let at = utf16_len(&current);
        current.push_str(&data);
        set_char_data_span(cx, this, current, at, 0)
    }

    fn insert_data(cx: &mut Cx<'_>, this: NodeId, offset: u32, data: String) -> Fallible<()> {
        let new = replace_utf16(&data_of(cx, this)?, offset, 0, &data)?;
        set_char_data_span(cx, this, new, offset, 0)
    }

    fn delete_data(cx: &mut Cx<'_>, this: NodeId, offset: u32, count: u32) -> Fallible<()> {
        let old = data_of(cx, this)?;
        let count = count.min(utf16_len(&old).saturating_sub(offset));
        let new = replace_utf16(&old, offset, count, "")?;
        set_char_data_span(cx, this, new, offset, count)
    }

    fn replace_data(
        cx: &mut Cx<'_>,
        this: NodeId,
        offset: u32,
        count: u32,
        data: String,
    ) -> Fallible<()> {
        let old = data_of(cx, this)?;
        let count = count.min(utf16_len(&old).saturating_sub(offset));
        let new = replace_utf16(&old, offset, count, &data)?;
        set_char_data_span(cx, this, new, offset, count)
    }
}

impl web::TextImpl for Web {
    fn split_text(cx: &mut Cx<'_>, this: NodeId, offset: u32) -> Fallible<NodeId> {
        let data = data_of(cx, this)?;
        let length = utf16_len(&data);
        if offset > length {
            return Err(Exception::index_size(
                "The offset is larger than the text's length",
            ));
        }
        let tail = substring_utf16(&data, offset, length - offset)?;
        let head = substring_utf16(&data, 0, offset)?;
        let new = {
            let mut dom = cx.dom_mut();
            let owner = dom.owner_document(this);
            let new = dom.create_text(tail);
            dom.adopt_subtree(new, owner);
            new
        };
        let position = {
            let dom = cx.dom();
            dom.parent(this).map(|p| (p, dom.next_sibling(this)))
        };
        if let Some((parent, next)) = position {
            insert(cx, new, parent, next, false);
        }
        let index = position
            .map(|(parent, _)| {
                cx.dom()
                    .children(parent)
                    .position(|c| c == this)
                    .unwrap_or(0) as u32
            })
            .unwrap_or(0);
        crate::range::text_split(
            cx.page,
            this,
            new,
            offset,
            position.map(|(parent, _)| parent),
            index,
        );
        set_char_data_span(cx, this, head, offset, length - offset)?;
        Ok(new)
    }

    fn whole_text(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        check(cx, this)?;
        let dom = cx.dom();
        let is_text = |n: &NodeId| dom.node(*n).is_text();
        let mut first = this;
        while let Some(prev) = dom.prev_sibling(first).filter(is_text) {
            first = prev;
        }
        let mut out = String::new();
        let mut cur = Some(first);
        while let Some(n) = cur.filter(is_text) {
            out.push_str(dom.node(n).as_text().unwrap_or_default());
            cur = dom.next_sibling(n);
        }
        Ok(out)
    }

    fn constructor(cx: &mut Cx<'_>, data: String) -> Fallible<NodeId> {
        Ok(cx.dom_mut().create_text(data))
    }
}

impl web::ProcessingInstructionImpl for Web {
    fn target(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        check(cx, this)?;
        Ok(match cx.dom().kind(this) {
            NodeKind::ProcessingInstruction { target, .. } => target.clone(),
            _ => String::new(),
        })
    }
}

impl web::CommentImpl for Web {
    fn constructor(cx: &mut Cx<'_>, data: String) -> Fallible<NodeId> {
        Ok(cx.dom_mut().create_comment(data))
    }
}

impl web::DocumentFragmentImpl for Web {
    fn constructor(cx: &mut Cx<'_>) -> Fallible<NodeId> {
        Ok(cx.dom_mut().create_fragment(FragmentKind::Plain))
    }
}

fn doctype<R>(
    cx: &Cx<'_>,
    this: NodeId,
    f: impl FnOnce(&catpaw_dom::DoctypeData) -> R,
) -> Fallible<R> {
    let dom = cx.dom();
    match dom.get(this).map(|n| &n.kind) {
        Some(NodeKind::Doctype(d)) => Ok(f(d)),
        _ => Err(stale()),
    }
}

impl web::DocumentTypeImpl for Web {
    fn name(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        doctype(cx, this, |d| d.name.clone())
    }

    fn public_id(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        doctype(cx, this, |d| d.public_id.clone())
    }

    fn system_id(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        doctype(cx, this, |d| d.system_id.clone())
    }
}

#[cfg(test)]
mod tests {
    use catpaw_dom::Attr;

    use super::*;
    use crate::layout::tests::{find, page_with, set_attr};

    #[test]
    fn the_name_index_follows_the_document() {
        let page = page_with(
            r#"<body><div id=a></div><form name=f id=g></form><img name=pic>
            <span id=dup>1</span><p id=dup>2</p><i name=pic></i>"#,
        );
        let by_id = |id: &str| page.id_index.borrow_mut().by_id(&page.dom.borrow(), id);
        let named = |name: &str| page.id_index.borrow_mut().named(&page.dom.borrow(), name);
        let first = |local: &str| {
            let dom = page.dom.borrow();
            dom.descendants(dom.document())
                .find(|&n| dom.is_html_element(n, local))
                .unwrap()
        };
        let (a, form, img, span, p) = (
            find(&page, "a"),
            first("form"),
            first("img"),
            first("span"),
            first("p"),
        );
        assert_eq!(by_id("a"), Some(a));
        assert_eq!(by_id("dup"), Some(span), "the first in tree order");
        assert_eq!(by_id(""), None);
        assert_eq!(named("f"), [form]);
        assert_eq!(named("g"), [form]);
        assert_eq!(named("pic"), [img], "only some elements are named by name");
        assert_eq!(named("dup"), [span, p]);
        let builds = || page.id_index.borrow().builds;
        assert_eq!(builds(), 1);

        // Writes that touch no id or name change nothing.
        set_attr(&page, a, "class", "x");
        set_attr(&page, a, "id", "a");
        assert_eq!(by_id("a"), Some(a));

        // A new first `dup`, then the old ones go.
        let body = first("body");
        let new = {
            let mut dom = page.dom.borrow_mut();
            let new = dom.create_html_element("b", vec![Attr::html("id", "dup")]);
            dom.insert_before(body, new, Some(a));
            new
        };
        assert_eq!(by_id("dup"), Some(new));
        assert_eq!(named("dup"), [new, span, p]);
        page.dom.borrow_mut().detach(new);
        page.dom.borrow_mut().remove_subtree(span);
        assert_eq!(by_id("dup"), Some(p));

        // Renamed: found under the new id only.
        set_attr(&page, p, "id", "q");
        assert_eq!(by_id("dup"), None);
        assert_eq!(by_id("q"), Some(p));
        set_attr(&page, form, "name", "h");
        assert_eq!(named("f"), Vec::<NodeId>::new());
        assert_eq!(named("h"), [form]);

        // Built apart from the document, then inserted.
        let (outer, inner) = {
            let mut dom = page.dom.borrow_mut();
            let outer = dom.create_html_element("div", Vec::new());
            let inner = dom.create_html_element("embed", vec![Attr::html("name", "e")]);
            dom.append_child(outer, inner);
            (outer, inner)
        };
        assert_eq!(named("e"), Vec::<NodeId>::new());
        page.dom.borrow_mut().append_child(body, outer);
        assert_eq!(named("e"), [inner]);
        page.dom.borrow_mut().detach(outer);
        assert_eq!(named("e"), Vec::<NodeId>::new());
        assert_eq!(builds(), 1, "kept up to date without rebuilding");
    }
}
