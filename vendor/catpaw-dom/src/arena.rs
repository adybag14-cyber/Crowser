//! The node arena.
//!
//! One [`Dom`] holds every node of an engine thread in a single `SlotMap`.
//! Handles are generational ([`NodeId`]), so a stale handle fails safely
//! instead of aliasing a reused slot. Tree structure is stored as explicit
//! parent / sibling / child links on each node, which keeps insertion and
//! removal O(1) and lets traversals run without allocation.

use markup5ever::interface::QuirksMode;
use markup5ever::{LocalName, Namespace, QualName, local_name, ns};
use slotmap::new_key_type;
#[path = "node_store.rs"]
mod node_store;
use node_store::NodeStore;
use url::Url;

new_key_type! {
    /// Generational handle to a node in a [`Dom`].
    pub struct NodeId;
}

/// A content attribute. Values are stored as owned `String`s.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Attr {
    pub name: QualName,
    pub value: String,
}

impl Attr {
    pub fn new(name: QualName, value: impl Into<String>) -> Self {
        Self {
            name,
            value: value.into(),
        }
    }

    /// An attribute in the null namespace, as written in HTML markup.
    pub fn html(local: &str, value: impl Into<String>) -> Self {
        Self::new(QualName::new(None, ns!(), LocalName::from(local)), value)
    }

    pub fn local(&self) -> &LocalName {
        &self.name.local
    }
}

/// Element attributes are mutable during parsing. Detached elements can
/// share an identical ordered list without sharing mutable DOM state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attributes(AttributeStorage);

#[derive(Clone, Debug, PartialEq, Eq)]
enum AttributeStorage {
    Local(Vec<Attr>),
    Shared(std::sync::Arc<Vec<Attr>>),
}

impl From<Vec<Attr>> for Attributes {
    fn from(value: Vec<Attr>) -> Self {
        Self(AttributeStorage::Local(value))
    }
}

impl Default for Attributes {
    fn default() -> Self {
        Vec::new().into()
    }
}

impl std::ops::Deref for Attributes {
    type Target = Vec<Attr>;
    #[inline]
    fn deref(&self) -> &Self::Target {
        match &self.0 {
            AttributeStorage::Local(values) => values,
            AttributeStorage::Shared(values) => values,
        }
    }
}

impl std::ops::DerefMut for Attributes {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        match &mut self.0 {
            AttributeStorage::Local(values) => values,
            AttributeStorage::Shared(values) => std::sync::Arc::make_mut(values),
        }
    }
}

impl<'a> IntoIterator for &'a Attributes {
    type Item = &'a Attr;
    type IntoIter = std::slice::Iter<'a, Attr>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<'a> IntoIterator for &'a mut Attributes {
    type Item = &'a mut Attr;
    type IntoIter = std::slice::IterMut<'a, Attr>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}
impl IntoIterator for Attributes {
    type Item = Attr;
    type IntoIter = std::vec::IntoIter<Attr>;
    fn into_iter(self) -> Self::IntoIter {
        match self.0 {
            AttributeStorage::Local(values) => values,
            AttributeStorage::Shared(values) => std::sync::Arc::unwrap_or_clone(values),
        }
        .into_iter()
    }
}

#[derive(Default, Debug)]
struct AttributePool {
    entries: std::collections::HashMap<u64, std::sync::Weak<Vec<Attr>>>,
    since_sweep: usize,
}

impl AttributePool {
    fn share(&mut self, attrs: &mut Attributes) {
        use std::hash::BuildHasher;
        use std::sync::{Arc, Weak};
        const CAP: usize = 4096;
        if !matches!(attrs.0, AttributeStorage::Local(_))
            || attrs.is_empty()
            || attrs.len() > 8
            || attrs.iter().any(|attr| attr.value.len() > 128)
        {
            return;
        }
        let key = self.entries.hasher().hash_one(attrs.as_slice());
        if let Some(values) = self.entries.get(&key).and_then(Weak::upgrade) {
            // A hash collision must never change element identity or content.
            if values.as_slice() == attrs.as_slice() {
                attrs.0 = AttributeStorage::Shared(values);
            }
            return;
        }
        if self.entries.len() >= CAP {
            self.since_sweep += 1;
            if self.since_sweep < 512 {
                return;
            }
            self.since_sweep = 0;
            self.entries.retain(|_, value| value.strong_count() > 0);
            if self.entries.len() >= CAP {
                return;
            }
        }
        let AttributeStorage::Local(original) = &mut attrs.0 else {
            return;
        };
        let values = Arc::new(std::mem::take(original));
        self.entries.insert(key, Arc::downgrade(&values));
        attrs.0 = AttributeStorage::Shared(values);
    }
}

/// Optional relationships and custom element data. Text nodes share the
/// arena stride with elements, so none of these fields belongs in every
/// slot. Ordinary elements read the default without allocating a box.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElementExtras {
    /// For `<template>`: the DocumentFragment holding the template contents.
    pub template_contents: Option<NodeId>,
    /// Form owner assigned by the parser's form element pointer.
    pub form_owner: Option<NodeId>,
    /// What became of the element as a custom element.
    pub custom_element_state: CustomElementState,
    /// The `is` value of a customized built-in element.
    pub is_value: Option<Box<str>>,
    /// The shadow root attached to the element, if any.
    pub shadow_root: Option<NodeId>,
}

static NO_ELEMENT_EXTRAS: ElementExtras = ElementExtras {
    template_contents: None,
    form_owner: None,
    custom_element_state: CustomElementState::Undefined,
    is_value: None,
    shadow_root: None,
};

impl std::ops::Deref for ElementData {
    type Target = ElementExtras;
    #[inline]
    fn deref(&self) -> &Self::Target {
        self.extras.as_deref().unwrap_or(&NO_ELEMENT_EXTRAS)
    }
}
impl std::ops::DerefMut for ElementData {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.extras.get_or_insert_with(Box::default)
    }
}

/// Element-specific node data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementData {
    pub name: QualName,
    pub attrs: Attributes,
    extras: Option<Box<ElementExtras>>,
    /// Set by the parser for `<annotation-xml encoding="text/html|application/xhtml+xml">`.
    pub mathml_annotation_xml_integration_point: bool,
    /// The parser's "already started" flag for `<script>`.
    pub script_already_started: bool,
    /// Dynamically created scripts default to async until explicitly set.
    pub script_force_async: bool,
    /// The definition opted into the form lifecycle.
    pub form_associated: bool,
    /// A parser-created descendant of a deferred shadow tree.
    pub defer_registry: bool,
    /// Selector state is distinct from the content attributes. Writes
    /// participate in the style journal without synthesizing mutations.
    pub focused: bool,
    pub focus_within: bool,
    pub hovered: bool,
    pub pointer_active: bool,
    pub checked: Option<bool>,
    pub indeterminate: bool,
    pub constraint_valid: Option<bool>,
    pub in_range: Option<bool>,
    pub value_empty: Option<bool>,
    /// Direction of the first strong character in a dirty text control.
    pub value_rtl: Option<bool>,
}

/// What became of an element as a custom element. The states are the DOM
/// Standard's, with "uncustomized" and "undefined" told apart by the
/// element's name instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CustomElementState {
    /// Not (yet) upgraded: ordinary, or waiting for a definition.
    #[default]
    Undefined,
    /// Its constructor threw.
    Failed,
    /// Upgraded or constructed, by the definition with this index in the
    /// page's registry.
    Custom(u32),
}

impl ElementData {
    pub fn new(name: QualName, attrs: Vec<Attr>) -> Self {
        Self::with_attributes(name, attrs.into())
    }

    fn with_attributes(name: QualName, attrs: Attributes) -> Self {
        Self {
            name,
            attrs,
            extras: None,
            mathml_annotation_xml_integration_point: false,
            script_already_started: false,
            script_force_async: true,
            form_associated: false,
            defer_registry: false,
            focused: false,
            focus_within: false,
            hovered: false,
            pointer_active: false,
            checked: None,
            indeterminate: false,
            constraint_valid: None,
            in_range: None,
            value_empty: None,
            value_rtl: None,
        }
    }

    pub fn local_name(&self) -> &LocalName {
        &self.name.local
    }

    pub fn namespace(&self) -> &Namespace {
        &self.name.ns
    }

    pub fn is_html(&self) -> bool {
        self.name.ns == ns!(html)
    }

    /// Looks up an attribute in the null namespace by local name.
    #[inline]
    pub fn attr(&self, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|a| a.name.ns.is_empty() && &*a.name.local == local)
            .map(|a| a.value.as_str())
    }

    /// Looks up a namespaced attribute (e.g. `xlink:href`).
    pub fn attr_ns(&self, ns: &Namespace, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|a| a.name.ns == *ns && &*a.name.local == local)
            .map(|a| a.value.as_str())
    }

    pub fn has_attr(&self, local: &str) -> bool {
        self.attr(local).is_some()
    }

    /// Sets an attribute, replacing an existing one with the same qualified name.
    pub fn set_attr(&mut self, name: QualName, value: impl Into<String>) {
        let value = value.into();
        match self.attrs.iter_mut().find(|a| a.name == name) {
            Some(existing) => existing.value = value,
            None => self.push_attr(Attr::new(name, value)),
        }
    }

    /// Dynamic elements commonly start with one or two attributes.
    /// Avoid reserving four large entries for the first insertion.
    #[inline]
    pub fn push_attr(&mut self, attr: Attr) {
        if self.attrs.capacity() == 0 {
            self.attrs.reserve_exact(2);
        }
        self.attrs.push(attr);
    }

    pub fn remove_attr(&mut self, local: &str) -> Option<Attr> {
        let idx = self
            .attrs
            .iter()
            .position(|a| a.name.ns.is_empty() && &*a.name.local == local)?;
        Some(self.attrs.remove(idx))
    }

    pub fn id(&self) -> Option<&str> {
        self.attr("id")
    }

    /// The tokens of the `class` attribute, split on ASCII whitespace.
    pub fn classes(&self) -> impl Iterator<Item = &str> {
        self.attr("class")
            .into_iter()
            .flat_map(|c| c.split_ascii_whitespace())
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.classes().any(|c| c == class)
    }
}

/// Document-specific node data.
#[derive(Debug, Clone)]
pub struct DocumentData {
    pub quirks_mode: QuirksMode,
    pub url: Option<Url>,
    /// Creator base snapshot for an about:blank or about:srcdoc document.
    pub about_base: Option<Url>,
    /// An XML document rather than an HTML document: names keep their case.
    pub is_xml: bool,
    /// The content type, where it is not `text/html`.
    pub content_type: Option<String>,
}

impl Default for DocumentData {
    fn default() -> Self {
        Self {
            quirks_mode: QuirksMode::NoQuirks,
            url: None,
            about_base: None,
            is_xml: false,
            content_type: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DoctypeData {
    pub name: String,
    pub public_id: String,
    pub system_id: String,
}

/// What a DocumentFragment node stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FragmentKind {
    /// A plain `DocumentFragment`.
    Plain,
    /// The contents of a `<template>` element.
    TemplateContents { host: NodeId },
    /// A shadow root attached to `host`.
    ShadowRoot {
        host: NodeId,
        open: bool,
        delegates_focus: bool,
        clonable: bool,
        serializable: bool,
        declarative: bool,
        manual: bool,
        defer_registry: bool,
    },
}

#[derive(Debug, Clone)]
pub enum NodeKind {
    // URL metadata is rare and larger than the data of ordinary elements.
    Document(Box<DocumentData>),
    Doctype(Box<DoctypeData>),
    Element(ElementData),
    Text(String),
    Comment(String),
    ProcessingInstruction { target: String, data: String },
    DocumentFragment(FragmentKind),
}

/// A node: tree links plus kind-specific data.
#[derive(Debug)]
pub struct Node {
    parent: Option<NodeId>,
    // The light-tree root. Detached roots, documents, template content
    // and shadow roots have no parent and name themselves implicitly.
    tree_root: Option<NodeId>,
    prev_sibling: Option<NodeId>,
    next_sibling: Option<NodeId>,
    first_child: Option<NodeId>,
    last_child: Option<NodeId>,
    /// The node document. A document is its own.
    owner: NodeId,
    pub kind: NodeKind,
    /// A CDATASection has the data, traversal and range behavior of
    /// Text but different XML serialization and normalization semantics.
    pub cdata: bool,
}

impl Node {
    pub fn new(kind: NodeKind) -> Self {
        Self {
            parent: None,
            tree_root: None,
            prev_sibling: None,
            next_sibling: None,
            first_child: None,
            last_child: None,
            owner: NodeId::default(),
            kind,
            cdata: false,
        }
    }

    /// The document recorded on this node, including inert template documents.
    #[inline]
    pub fn owner_document(&self) -> NodeId {
        self.owner
    }

    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }
    pub fn prev_sibling(&self) -> Option<NodeId> {
        self.prev_sibling
    }
    pub fn next_sibling(&self) -> Option<NodeId> {
        self.next_sibling
    }
    pub fn first_child(&self) -> Option<NodeId> {
        self.first_child
    }
    pub fn last_child(&self) -> Option<NodeId> {
        self.last_child
    }

    pub fn as_element(&self) -> Option<&ElementData> {
        match &self.kind {
            NodeKind::Element(e) => Some(e),
            _ => None,
        }
    }

    pub fn as_element_mut(&mut self) -> Option<&mut ElementData> {
        match &mut self.kind {
            NodeKind::Element(e) => Some(e),
            _ => None,
        }
    }

    pub fn is_element(&self) -> bool {
        matches!(self.kind, NodeKind::Element(_))
    }

    pub fn is_text(&self) -> bool {
        matches!(self.kind, NodeKind::Text(_))
    }

    pub fn as_text(&self) -> Option<&str> {
        match &self.kind {
            NodeKind::Text(t) => Some(t),
            _ => None,
        }
    }
}

/// A change to the tree structure, as logged for mutation observers. The
/// siblings are those next to `node` at the time of the change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeChange {
    Inserted {
        parent: NodeId,
        node: NodeId,
        prev: Option<NodeId>,
        next: Option<NodeId>,
    },
    Removed {
        parent: NodeId,
        node: NodeId,
        prev: Option<NodeId>,
        next: Option<NodeId>,
    },
}

/// A write to the arena, as the journal keeps it for the caches derived
/// from the tree (styles, layout, indexes): see [`Dom::changes_since`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// `node`, with its subtree, was inserted into `parent`.
    Inserted { parent: NodeId, node: NodeId },
    /// `node`, with its subtree, was removed from `parent`.
    Removed { parent: NodeId, node: NodeId },
    /// `node` moved to a new position within the same `parent`.
    Moved { parent: NodeId, node: NodeId },
    /// The node's own data may have changed: an element's attributes,
    /// shadow root or template contents, a character data node's data, a
    /// document's URL or quirks mode. Bookkeeping that nothing derived
    /// from the tree reads (see [`Dom::set_script_already_started`]) is
    /// not logged.
    Data(NodeId),
    /// The detached subtree rooted at the node was freed.
    Freed(NodeId),
}

/// Bound retained changes. Reclaim the older half in batches so recent
/// readers can still apply small edits across a rollover. Readers older
/// than the retained window fall back to a fresh traversal.
const JOURNAL_LIMIT: usize = 32768;

/// The arena. See the module documentation.
#[derive(Debug)]
pub struct Dom {
    /// Document top layer in insertion order. The flag distinguishes
    /// modal dialogs from popovers, including a dialog shown as a popover.
    top_layer: Vec<(NodeId, bool)>,
    /// An HTML document with a browsing context shares one inert owner
    /// document across its template fragments.
    template_document: Option<NodeId>,
    fragment_target: Option<NodeId>,
    /// Fallback language for the browsing document if no lang or xml:lang
    /// is present. This is metadata, never an attribute on the root node.
    pub(crate) default_language: Option<String>,
    custom_states: std::collections::HashMap<NodeId, Vec<String>>,
    view_transitions: std::collections::HashMap<NodeId, Vec<String>>,
    blocked_style_attrs: std::collections::HashSet<NodeId>,
    /// Fast negative check. Inert or removed animations are filtered when sampled.
    svg_animations: bool,
    /// Monotonic document-wide latches for O(1) negative checks on DOM hot paths.
    has_form_controls: bool,
    has_control_state: bool,
    has_select: bool,
    has_dialog: bool,
    has_meta: bool,
    has_nameable: bool,
    has_shadow_roots: bool,
    has_frames: bool,
    has_media: bool,
    has_sheets: bool,
    has_defer_registry: bool,
    has_on_attrs: bool,
    nodes: NodeStore,
    detached_attrs: AttributePool,
    manual_slots: std::collections::HashMap<NodeId, Vec<NodeId>>,
    pub(crate) disabled_shadow: std::collections::HashSet<String>,
    document: NodeId,
    /// The number of changes ever logged: always `journal_base` plus the
    /// length of `journal`.
    version: u64,
    /// Bumped only on structural tree mutations (insert, remove, move).
    /// Live collections that depend only on tree structure and immutable
    /// tag names check this instead of `version`.
    structure_version: u64,
    /// The most recent changes, oldest first.
    journal: Vec<Change>,
    /// The version before the first change in `journal`.
    journal_base: u64,
    /// The tree changes since the log was last taken, while logging is on.
    changes: Option<Vec<TreeChange>>,
}

impl Default for Dom {
    fn default() -> Self {
        Self::new()
    }
}

impl Dom {
    /// Creates an arena containing one empty Document node.
    pub fn new() -> Self {
        let mut nodes = NodeStore::new();
        let document = nodes.insert(Node::new(NodeKind::Document(Box::default())));
        nodes[document].owner = document;
        Self {
            nodes,
            detached_attrs: AttributePool::default(),
            document,
            version: 0,
            structure_version: 0,
            journal: Vec::new(),
            journal_base: 0,
            top_layer: Vec::new(),
            template_document: None,
            fragment_target: None,
            default_language: None,
            custom_states: Default::default(),
            view_transitions: Default::default(),
            blocked_style_attrs: Default::default(),
            svg_animations: false,
            has_form_controls: false,
            has_control_state: false,
            has_select: false,
            has_dialog: false,
            has_meta: false,
            has_nameable: false,
            has_shadow_roots: false,
            has_frames: false,
            has_media: false,
            has_sheets: false,
            has_defer_registry: false,
            has_on_attrs: false,
            manual_slots: Default::default(),
            disabled_shadow: Default::default(),
            changes: None,
        }
    }

    /// Target identity survives removal and reinsertion. Adoption into
    /// another document does not transfer its original document's target.
    pub fn is_fragment_target(&self, id: NodeId) -> bool {
        self.fragment_target == Some(id)
            && self.contains(id)
            && self.owner_document(id) == self.document
    }

    pub fn has_fragment_target(&self) -> bool {
        self.fragment_target
            .is_some_and(|node| self.is_fragment_target(node))
    }

    pub fn set_default_language(&mut self, language: String) {
        if self.default_language.as_ref() == Some(&language) {
            return;
        }
        self.default_language = Some(language);
        self.log(Change::Data(self.document));
    }

    pub fn set_fragment_target(&mut self, target: Option<NodeId>) {
        if self.fragment_target == target {
            return;
        }
        let old = std::mem::replace(&mut self.fragment_target, target);
        for node in old.into_iter().chain(target) {
            if self.contains(node) {
                self.log(Change::Data(node));
            }
        }
    }

    /// A modest initial reservation helps full document parsing. Bound it
    /// so that large text-only inputs do not preallocate huge node arrays.
    pub(crate) fn for_input(url: Option<Url>, input: &[u8]) -> Self {
        let mut dom = Self::with_url(url);
        dom.reserve_for_input(input);
        dom
    }

    /// Use the same bounded estimate for a scripting document as for
    /// a one-shot parse. Reserve before the parser publishes any nodes.
    pub fn reserve_for_input(&mut self, input: &[u8]) {
        let sample = &input[..input.len().min(32 * 1024)];
        let count = sample.iter().filter(|&&c| c == b'<').count();
        let expected = (count + count / 3 + 8).min(4096);
        self.reserve_nodes(expected);
    }

    pub(crate) fn reserve_nodes(&mut self, count: usize) {
        self.nodes.reserve(count);
        self.journal
            .reserve(count.min(JOURNAL_LIMIT - self.journal.len()));
    }

    pub fn with_url(url: Option<Url>) -> Self {
        let mut dom = Self::new();
        dom.document_data_mut().url = url;
        dom
    }

    /// The Document node.
    pub fn document(&self) -> NodeId {
        self.document
    }

    /// A counter that moves with every change to the tree or to a node's
    /// data (each mutable access counts as one, whether or not it changed
    /// anything). Caches derived from the tree, such as live collections,
    /// compare it to know when to recompute; those that can tell which
    /// changes matter to them read the journal instead
    /// ([`Dom::changes_since`]). Bookkeeping writes that nothing derived
    /// from the tree reads leave it alone.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// A counter that moves only on structural tree mutations (insert,
    /// remove, move), leaving attribute and character-data edits untouched.
    pub fn structure_version(&self) -> u64 {
        self.structure_version
    }

    /// The changes made since the arena was at `version`, oldest first;
    /// `None` when the journal no longer reaches back that far (the caller
    /// then starts over from the tree as it is). The nodes named may have
    /// changed again, moved or been freed since: the journal says where to
    /// look, the tree says what is there now.
    pub fn changes_since(&self, version: u64) -> Option<&[Change]> {
        if version < self.journal_base || version > self.version {
            return None;
        }
        Some(&self.journal[(version - self.journal_base) as usize..])
    }

    #[inline]
    fn log(&mut self, change: Change) {
        if self.journal.len() >= JOURNAL_LIMIT {
            let reclaim = JOURNAL_LIMIT / 2;
            self.journal.drain(..reclaim);
            self.journal_base += reclaim as u64;
        }
        if matches!(
            change,
            Change::Inserted { .. } | Change::Removed { .. } | Change::Moved { .. }
        ) {
            self.structure_version += 1;
        }
        self.journal.push(change);
        self.version += 1;
    }

    /// Turns the log of tree changes on or off. Turning it off discards
    /// what was logged.
    pub fn log_changes(&mut self, on: bool) {
        match (on, &self.changes) {
            (true, None) => self.changes = Some(Vec::new()),
            (false, Some(_)) => self.changes = None,
            _ => {}
        }
    }

    /// The tree changes logged since the last call.
    pub fn take_changes(&mut self) -> Vec<TreeChange> {
        self.changes
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// Number of live nodes in the arena (including detached ones).
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.contains_key(id)
    }

    #[inline]
    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id)
    }

    /// The node, to change; the change is logged (see [`Change::Data`]).
    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        if !self.nodes.contains_key(id) {
            return None;
        }
        self.log(Change::Data(id));
        self.nodes.get_mut(id)
    }

    /// Panics if `id` is stale.
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }

    /// The node, to change; the change is logged. Panics if `id` is stale.
    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        assert!(self.nodes.contains_key(id), "stale node id");
        self.log(Change::Data(id));
        &mut self.nodes[id]
    }

    pub fn kind(&self, id: NodeId) -> &NodeKind {
        &self.nodes[id].kind
    }

    #[inline]
    pub fn element(&self, id: NodeId) -> Option<&ElementData> {
        self.nodes.element(id)
    }

    /// Non-semantic wrappers do not interrupt the relationship between
    /// an option and its select or optgroup. A nested list does.
    pub fn option_owner(&self, option: NodeId) -> Option<NodeId> {
        let mut group = self.is_html_element(option, "optgroup");
        for id in self.ancestors(option) {
            let Some(el) = self.element(id).filter(|e| e.is_html()) else {
                continue;
            };
            match &*el.name.local {
                "option" | "datalist" | "hr" | "selectedcontent" => return None,
                "optgroup" if group => return None,
                "optgroup" => group = true,
                "select" => return Some(id),
                _ => (),
            }
        }
        None
    }

    /// A selectedcontent under an option, under another selectedcontent
    /// or within two select elements does not participate in updates.
    pub fn selectedcontent_owner(&self, target: NodeId) -> Option<NodeId> {
        let mut owner = None;
        for n in self.ancestors(target) {
            let Some(e) = self.element(n).filter(|e| e.is_html()) else {
                continue;
            };
            match &*e.name.local {
                "select" if owner.is_none() => owner = Some(n),
                "option" | "select" | "selectedcontent" => return None,
                _ => {}
            }
        }
        owner
    }

    pub fn excluded_from_selectedcontent(&self, id: NodeId) -> bool {
        self.element(id).is_some_and(|e| {
            if e.is_html() {
                matches!(
                    &*e.name.local,
                    "script" | "frame" | "iframe" | "embed" | "object"
                )
            } else {
                e.name.ns == crate::ns!(svg) && &*e.name.local == "script"
            }
        })
    }

    pub fn disabled_by_group(&self, option: NodeId) -> bool {
        if !self.is_html_element(option, "option") {
            return false;
        }
        for n in self.ancestors(option) {
            let Some(el) = self.element(n).filter(|e| e.is_html()) else {
                continue;
            };
            match &*el.name.local {
                "option" | "datalist" | "select" | "hr" => return false,
                "optgroup" => return el.has_attr("disabled"),
                _ => (),
            }
        }
        false
    }

    /// A disabled fieldset exempts descendants of its first legend.
    pub fn disabled_by_fieldset(&self, element: NodeId) -> bool {
        self.ancestors(element).any(|field| {
            if !self.is_html_element(field, "fieldset") || self.attr(field, "disabled").is_none() {
                return false;
            }
            let first = self
                .child_elements(field)
                .find(|&n| self.is_html_element(n, "legend"));
            first.is_none_or(|legend| !self.ancestors(element).any(|a| a == legend))
        })
    }

    /// The element, to change; the change is logged.
    #[inline]
    pub fn element_mut(&mut self, id: NodeId) -> Option<&mut ElementData> {
        if !self.is_element(id) {
            return None;
        }
        self.log(Change::Data(id));
        self.nodes.get_mut(id).and_then(Node::as_element_mut)
    }

    /// The bookkeeping fields of an element: written without logging a
    /// change or moving the version, since nothing derived from the tree
    /// (styles, layout, indexes, collections) reads them.
    fn bookkeeping_mut(&mut self, id: NodeId) -> Option<&mut ElementData> {
        self.nodes.get_mut(id).and_then(Node::as_element_mut)
    }

    /// Sets the "already started" flag of a `<script>` (bookkeeping: not
    /// logged).
    pub fn set_script_already_started(&mut self, id: NodeId, started: bool) {
        if let Some(el) = self.bookkeeping_mut(id) {
            el.script_already_started = started;
        }
    }

    /// A custom element upgrade can change :defined.
    pub fn set_custom_element_state(&mut self, id: NodeId, state: CustomElementState) {
        let Some(el) = self.element(id) else {
            return;
        };
        if el.custom_element_state == state {
            return;
        }
        // Plain built-in elements without an is value are already
        // defined. Only upgrade candidates can change selector matching
        // or custom form state. Retain the stored status in either case.
        let candidate = el.name.local.contains('-') || el.is_value.is_some() || el.has_attr("is");
        let element = if candidate {
            self.element_mut(id)
        } else {
            self.bookkeeping_mut(id)
        };
        if let Some(element) = element {
            element.custom_element_state = state;
        }
    }

    /// Sets the `is` value of a customized built-in element (bookkeeping:
    /// not logged).
    pub fn set_is_value(&mut self, id: NodeId, is: Option<String>) {
        if let Some(el) = self.bookkeeping_mut(id) {
            if is.is_some() || el.extras.is_some() {
                el.is_value = is.map(String::into_boxed_str);
            }
        }
    }

    pub fn is_element(&self, id: NodeId) -> bool {
        self.element(id).is_some()
    }

    /// True if `id` is an HTML element with the given local name.
    pub fn is_html_element(&self, id: NodeId, local: &str) -> bool {
        self.element(id)
            .is_some_and(|e| e.is_html() && &*e.name.local == local)
    }

    pub fn document_data(&self) -> &DocumentData {
        match &self.nodes[self.document].kind {
            NodeKind::Document(d) => d,
            _ => unreachable!("document node is always a Document"),
        }
    }

    pub fn document_data_mut(&mut self) -> &mut DocumentData {
        self.log(Change::Data(self.document));
        match &mut self.nodes[self.document].kind {
            NodeKind::Document(d) => d,
            _ => unreachable!("document node is always a Document"),
        }
    }

    pub fn quirks_mode(&self) -> QuirksMode {
        self.document_data().quirks_mode
    }

    pub fn url(&self) -> Option<&Url> {
        self.document_data().url.as_ref()
    }

    // ---- creation -------------------------------------------------------

    /// Creates a detached node whose node document is the arena's own
    /// document.
    pub fn create(&mut self, kind: NodeKind) -> NodeId {
        if let NodeKind::Element(el) = &kind {
            if el.defer_registry {
                self.has_defer_registry = true;
            }
            if !self.has_on_attrs
                && el
                    .attrs
                    .iter()
                    .any(|a| a.name.ns.is_empty() && a.name.local.starts_with("on"))
            {
                self.has_on_attrs = true;
            }
            if el.is_html() {
                let local = &*el.name.local;
                self.has_control_state |=
                    matches!(local, "form" | "input" | "textarea" | "option" | "select")
                        || el.form_owner.is_some();
                self.has_select |= local == "select";
                self.has_dialog |= local == "dialog";
                self.has_meta |= local == "meta";
                self.has_nameable |=
                    matches!(local, "embed" | "form" | "iframe" | "img" | "object");
                match local {
                    "input" | "textarea" | "select" | "option" | "optgroup" | "fieldset"
                    | "button" | "output" | "form" | "selectedcontent" => {
                        self.has_form_controls = true;
                    }
                    "iframe" | "frame" | "object" | "embed" => {
                        self.has_frames = true;
                    }
                    "track" | "source" | "picture" | "audio" | "video" => {
                        self.has_media = true;
                    }
                    "style" | "link" => {
                        self.has_sheets = true;
                    }
                    _ => {}
                }
            } else if el.name.ns == ns!(svg)
                && matches!(
                    &*el.name.local,
                    "animate" | "animateColor" | "animateTransform" | "set"
                )
            {
                self.svg_animations = true;
            }
        } else if let NodeKind::DocumentFragment(FragmentKind::ShadowRoot {
            defer_registry, ..
        }) = &kind
        {
            self.note_shadow_root(*defer_registry);
        }
        self.create_plain(kind)
    }

    // The fragment scanner accepts only grouping and formatting elements
    // with inert attributes. They cannot set any document feature latch.
    #[inline]
    pub(crate) fn create_plain(&mut self, kind: NodeKind) -> NodeId {
        let mut node = Node::new(kind);
        node.owner = self.document;
        self.nodes.insert(node)
    }

    // Both newly allocated roots and template contents converted in
    // place by the declarative parser must disable light-tree shortcuts.
    pub(crate) fn note_shadow_root(&mut self, defer_registry: bool) {
        self.has_shadow_roots = true;
        self.has_defer_registry |= defer_registry;
    }

    pub fn may_have_svg_animations(&self) -> bool {
        self.svg_animations
    }

    #[inline]
    pub fn has_form_controls(&self) -> bool {
        self.has_form_controls
    }

    /// Negative checks for tree hooks. An element's tag never changes.
    pub fn has_shadow_roots(&self) -> bool {
        self.has_shadow_roots
    }

    /// Parser-assigned form owners, radio groups, or values copied by
    /// cloneNode. A standalone button, for instance, needs none of these.
    pub fn has_control_state(&self) -> bool {
        self.has_control_state
    }

    /// A negative answer also rules out meta elements in detached subtrees.
    pub fn has_meta(&self) -> bool {
        self.has_meta
    }

    pub fn has_dialog(&self) -> bool {
        self.has_dialog
    }

    pub fn has_select(&self) -> bool {
        self.has_select
    }

    pub fn may_have_named_elements(&self) -> bool {
        self.has_nameable
    }

    #[inline]
    pub fn has_frames(&self) -> bool {
        self.has_frames
    }

    #[inline]
    pub fn has_media(&self) -> bool {
        self.has_media
    }

    #[inline]
    pub fn has_sheets(&self) -> bool {
        self.has_sheets
    }

    #[inline]
    pub fn has_defer_registry(&self) -> bool {
        self.has_defer_registry
    }

    #[inline]
    pub fn mark_defer_registry(&mut self) {
        self.has_defer_registry = true;
    }

    #[inline]
    pub fn has_on_attrs(&self) -> bool {
        self.has_on_attrs
    }

    #[inline]
    pub fn note_on_attr(&mut self) {
        self.has_on_attrs = true;
    }

    /// Creates another document in the arena, such as the one `DOMParser`
    /// returns. Unlike the arena's own document it belongs to no page.
    pub fn create_document(&mut self, data: DocumentData) -> NodeId {
        let id = self
            .nodes
            .insert(Node::new(NodeKind::Document(Box::new(data))));
        self.nodes[id].owner = id;
        id
    }

    /// The node document of `id`. A document is its own.
    pub fn owner_document(&self, id: NodeId) -> NodeId {
        self.nodes[id].owner
    }

    /// Makes `document` the node document of `id`, of its descendants and
    /// of the contents of the templates among them.
    pub fn adopt_subtree(&mut self, id: NodeId, document: NodeId) {
        // Parent links supply the traversal stack in an ordinary light
        // tree. Only separate host trees need an explicit pending entry.
        let mut pending = Vec::new();
        let mut tree = Some((id, document));
        while let Some((root, doc)) = tree {
            let mut next = Some(root);
            while let Some(n) = next {
                let node = &mut self.nodes[n];
                if !matches!(node.kind, NodeKind::Document(_)) {
                    node.owner = doc;
                }
                if let NodeKind::Element(el) = &node.kind {
                    if let Some(shadow) = el.shadow_root {
                        pending.push((shadow, doc));
                    }
                    if let Some(fragment) = el.template_contents {
                        pending.push((fragment, self.template_owner(doc)));
                    }
                }
                next = self.next_in_preorder(n, root);
            }
            tree = pending.pop();
        }
    }

    fn template_owner(&mut self, doc: NodeId) -> NodeId {
        if doc != self.document {
            return doc;
        }
        if let Some(inert) = self.template_document {
            return inert;
        }
        let inert = self.create_document(DocumentData::default());
        self.template_document = Some(inert);
        inert
    }

    /// The attribute remains readable from the DOM even when a source
    /// policy prevents it from participating in the cascade.
    pub fn block_inline_style(&mut self, id: NodeId, blocked: bool) {
        if if blocked {
            self.blocked_style_attrs.insert(id)
        } else {
            self.blocked_style_attrs.remove(&id)
        } {
            self.log(Change::Data(id));
        }
    }
    pub fn inline_style_allowed(&self, id: NodeId) -> bool {
        !self.blocked_style_attrs.contains(&id)
    }

    /// The active transition and its types belong to the transition root.
    pub fn transition_types(&self, id: NodeId) -> Option<&[String]> {
        self.view_transitions.get(&id).map(Vec::as_slice)
    }

    pub fn set_transition_types(&mut self, id: NodeId, types: Option<Vec<String>>) {
        if self.contains(id) && self.transition_types(id) != types.as_deref() {
            match types {
                Some(values) => {
                    self.view_transitions.insert(id, values);
                }
                None => {
                    self.view_transitions.remove(&id);
                }
            }
            self.log(Change::Data(id));
        }
    }

    pub fn custom_states(&self, id: NodeId) -> Option<&[String]> {
        self.custom_states.get(&id).map(Vec::as_slice)
    }

    pub fn set_custom_states(&mut self, id: NodeId, states: Vec<String>) {
        if self.contains(id) && self.custom_states(id).unwrap_or_default() != states {
            self.custom_states.insert(id, states);
            self.log(Change::Data(id));
        }
    }

    pub fn template_document(&self) -> Option<NodeId> {
        self.template_document
    }

    /// The data of the document `id`, if it is a document.
    pub fn document_data_of(&self, id: NodeId) -> Option<&DocumentData> {
        match &self.nodes.get(id)?.kind {
            NodeKind::Document(d) => Some(d),
            _ => None,
        }
    }

    pub fn document_data_of_mut(&mut self, id: NodeId) -> Option<&mut DocumentData> {
        if !matches!(self.nodes.get(id)?.kind, NodeKind::Document(_)) {
            return None;
        }
        self.log(Change::Data(id));
        match &mut self.nodes.get_mut(id)?.kind {
            NodeKind::Document(d) => Some(d),
            _ => None,
        }
    }

    /// Whether `id` is in a document tree: that of the arena's own document
    /// or of another one. See [`Dom::is_connected`] for the former alone.
    pub fn in_document_tree(&self, id: NodeId) -> bool {
        matches!(
            self.nodes[self.shadow_including_root(id)].kind,
            NodeKind::Document(_)
        )
    }

    pub fn create_element(&mut self, name: QualName, attrs: Vec<Attr>) -> NodeId {
        self.create(NodeKind::Element(ElementData::new(name, attrs)))
    }

    /// Creates an element in the HTML namespace.
    pub fn create_html_element(&mut self, local: &str, attrs: Vec<Attr>) -> NodeId {
        if attrs.is_empty() {
            return self.create_html_element_named(LocalName::from(local));
        }
        self.create_element(
            QualName::new(None, ns!(html), LocalName::from(local)),
            attrs,
        )
    }

    /// Creates an attribute-free HTML element from an already interned tag.
    #[inline]
    pub fn create_html_element_named(&mut self, local: LocalName) -> NodeId {
        let name = QualName::new(None, ns!(html), local);
        let attrs = Vec::new();
        // Most dynamic elements are the same few interned atoms. Comparing
        // the atom IDs here avoids loading and comparing their strings.
        if name.local == local_name!("div")
            || name.local == local_name!("span")
            || name.local == local_name!("b")
            || matches!(
                &*name.local,
                "p" | "a"
                    | "li"
                    | "ul"
                    | "ol"
                    | "i"
                    | "em"
                    | "strong"
                    | "section"
                    | "article"
                    | "main"
                    | "tr"
                    | "td"
                    | "th"
            )
        {
            return self.create_plain(NodeKind::Element(ElementData::new(name, attrs)));
        }
        self.create_element(name, attrs)
    }

    #[inline]
    pub fn create_text(&mut self, text: impl Into<String>) -> NodeId {
        self.create_plain(NodeKind::Text(text.into()))
    }

    /// Allocate and append a new text node in the parent's document. Its
    /// parent and root can be initialized before publishing the arena slot.
    #[inline]
    pub fn append_new_text(&mut self, parent: NodeId, text: String) -> NodeId {
        let p = &self.nodes[parent];
        let prev = p.last_child;
        let mut node = Node::new(NodeKind::Text(text));
        node.owner = p.owner;
        node.parent = Some(parent);
        node.tree_root = Some(p.tree_root.unwrap_or(parent));
        node.prev_sibling = prev;
        let id = self.nodes.insert(node);
        if let Some(prev) = prev {
            self.nodes[prev].next_sibling = Some(id);
        } else {
            self.nodes[parent].first_child = Some(id);
        }
        self.nodes[parent].last_child = Some(id);
        self.record_append(parent, id, prev, false);
        id
    }

    pub fn create_cdata(&mut self, data: impl Into<String>) -> NodeId {
        let id = self.create_text(data);
        self.nodes[id].cdata = true;
        id
    }

    pub fn create_comment(&mut self, text: impl Into<String>) -> NodeId {
        self.create_plain(NodeKind::Comment(text.into()))
    }

    pub fn create_processing_instruction(
        &mut self,
        target: impl Into<String>,
        data: impl Into<String>,
    ) -> NodeId {
        self.create(NodeKind::ProcessingInstruction {
            target: target.into(),
            data: data.into(),
        })
    }

    pub fn create_fragment(&mut self, kind: FragmentKind) -> NodeId {
        let owner = match &kind {
            FragmentKind::TemplateContents { host } => {
                self.template_owner(self.owner_document(*host))
            }
            FragmentKind::ShadowRoot { host, .. } => self.owner_document(*host),
            _ => self.document,
        };
        let id = self.create(NodeKind::DocumentFragment(kind));
        self.nodes[id].owner = owner;
        id
    }

    // ---- links ----------------------------------------------------------

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].parent
    }

    pub fn first_child(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].first_child
    }

    pub fn last_child(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].last_child
    }

    pub fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].next_sibling
    }

    pub fn prev_sibling(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].prev_sibling
    }

    pub fn has_children(&self, id: NodeId) -> bool {
        self.nodes[id].first_child.is_some()
    }

    /// The children of `id`, in tree order.
    pub fn children(&self, id: NodeId) -> Children<'_> {
        Children {
            dom: self,
            next: self.nodes[id].first_child,
        }
    }

    pub fn child_elements(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.children(id).filter(move |&c| self.is_element(c))
    }

    /// The parent element of `id`, if the parent is an element.
    pub fn parent_element(&self, id: NodeId) -> Option<NodeId> {
        self.parent(id).filter(|&p| self.is_element(p))
    }

    /// Pre-order traversal of the subtree rooted at `id`, including `id`.
    /// Template contents and shadow trees are separate trees and are not visited.
    pub fn traverse(&self, id: NodeId) -> Descendants<'_> {
        Descendants {
            dom: self,
            root: id,
            next: Some(id),
        }
    }

    /// Pre-order traversal of the descendants of `id`, excluding `id`.
    pub fn descendants(&self, id: NodeId) -> Descendants<'_> {
        Descendants {
            dom: self,
            root: id,
            next: self.nodes[id].first_child,
        }
    }

    /// Ancestors of `id`, nearest first, excluding `id`.
    pub fn ancestors(&self, id: NodeId) -> Ancestors<'_> {
        Ancestors {
            dom: self,
            next: self.nodes[id].parent,
        }
    }

    /// The root of the tree containing `id` (the node without a parent).
    #[inline]
    pub fn root_of(&self, id: NodeId) -> NodeId {
        self.nodes[id].tree_root.unwrap_or(id)
    }

    /// The root of the tree containing `id`, crossing from a shadow root to
    /// its host: the shadow-including root.
    pub fn shadow_including_root(&self, id: NodeId) -> NodeId {
        let mut root = self.root_of(id);
        if !self.has_shadow_roots {
            return root;
        }
        while let NodeKind::DocumentFragment(FragmentKind::ShadowRoot { host, .. }) =
            &self.nodes[root].kind
        {
            root = self.root_of(*host);
        }
        root
    }

    pub fn set_layer(&mut self, id: NodeId, modal: Option<bool>) {
        self.top_layer.retain(|&(node, _)| node != id);
        if let Some(modal) = modal {
            self.top_layer.push((id, modal));
        }
        self.log(Change::Data(id));
    }

    pub fn top_layer(&self) -> &[(NodeId, bool)] {
        &self.top_layer
    }

    pub fn modal(&self) -> Option<NodeId> {
        self.top_layer
            .iter()
            .rev()
            .find(|(_, modal)| *modal)
            .map(|&(id, _)| id)
    }

    /// DOM retargeting for an observer in another shadow tree. With no
    /// observer (outside dispatch) walk all the way to the outer host.
    pub fn retarget(&self, mut node: NodeId, observer: Option<NodeId>) -> NodeId {
        while self.contains(node) {
            let root = self.root_of(node);
            let Some(host) = self.shadow_host(root) else {
                break;
            };
            if observer.is_some_and(|at| self.shadow_contains(root, at)) {
                break;
            }
            node = host;
        }
        node
    }

    pub fn shadow_contains(&self, root: NodeId, node: NodeId) -> bool {
        if !self.contains(node) {
            return false;
        }
        let mut current = Some(node);
        while let Some(id) = current {
            if id == root {
                return true;
            }
            current = self.parent(id).or_else(|| self.shadow_host(id));
        }
        false
    }

    pub fn inert(&self, node: NodeId) -> bool {
        let modal = self.modal();
        let mut current = Some(node);
        while let Some(id) = current {
            if self.attr(id, "inert").is_some() {
                return true;
            }
            if Some(id) == modal {
                return false;
            }
            current = self.parent(id).or_else(|| self.shadow_host(id));
        }
        modal.is_some()
    }

    /// True if `id` is in the Document, shadow trees included.
    pub fn is_connected(&self, id: NodeId) -> bool {
        self.shadow_including_root(id) == self.document
    }

    /// The children an element is rendered with: those of its shadow tree
    /// if it has one, where a `<slot>` stands for the host's children it is
    /// assigned (by `slot` attribute, or all the unslotted ones for the
    /// default slot) and falls back to its own; otherwise its own children.
    pub fn rendered_children(&self, id: NodeId) -> Vec<NodeId> {
        self.iter_rendered_children(id).collect()
    }

    /// [`Dom::rendered_children`], without collecting them (most elements
    /// are rendered with their own children, which need no list).
    pub fn iter_rendered_children(&self, id: NodeId) -> RenderedChildren<'_> {
        if let Some(el) = self.element(id) {
            if let Some(shadow) = el.shadow_root {
                return RenderedChildren::Children(self.children(shadow));
            }
            if el.is_html() && &*el.name.local == "slot" {
                let assigned = self.assigned_nodes(id);
                if !assigned.is_empty() {
                    return RenderedChildren::Assigned(assigned.into_iter());
                }
            }
        }
        RenderedChildren::Children(self.children(id))
    }

    /// The streaming parser consults definitions already registered by
    /// scripts earlier in the document.
    pub fn disable_shadow_for(&mut self, name: String) {
        self.disabled_shadow.insert(name);
    }

    /// Manual assignments have ordered-set semantics. A slottable moves
    /// away from any prior slot, even before the host is connected.
    pub fn assign_slot(&mut self, slot: NodeId, assigned: &[NodeId]) -> Vec<NodeId> {
        let mut seen = std::collections::HashSet::new();
        let assigned = assigned
            .iter()
            .copied()
            .filter(|n| seen.insert(*n))
            .collect::<Vec<_>>();
        let mut changed = Vec::new();
        for (&key, list) in &mut self.manual_slots {
            if key == slot {
                continue;
            }
            let before = list.len();
            list.retain(|id| !seen.contains(id));
            if list.len() != before {
                changed.push(key);
            }
        }
        let prev = self.manual_slots.entry(slot).or_default();
        if *prev != assigned {
            *prev = assigned;
            changed.push(slot);
        }
        changed.retain(|&n| self.contains(n));
        for &n in &changed {
            self.log(Change::Data(n));
        }
        changed
    }

    /// The host's children assigned to a `slot` element in a shadow tree:
    /// elements whose `slot` attribute names it, and for the default slot
    /// the elements without one and the text nodes. Empty for a slot
    /// outside a shadow tree.
    pub fn assigned_nodes(&self, slot: NodeId) -> Vec<NodeId> {
        let Some(el) = self.element(slot) else {
            return Vec::new();
        };
        if !el.is_html() || &*el.name.local != "slot" {
            return Vec::new();
        }
        let root = self.root_of(slot);
        let NodeKind::DocumentFragment(FragmentKind::ShadowRoot { host, .. }) =
            &self.nodes[root].kind
        else {
            return Vec::new();
        };
        if matches!(
            self.kind(root),
            NodeKind::DocumentFragment(FragmentKind::ShadowRoot { manual: true, .. })
        ) {
            return self
                .manual_slots
                .get(&slot)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&n| self.contains(n) && self.parent(n) == Some(*host))
                .collect();
        }
        let name = el.attr("name").unwrap_or_default();
        // Of slots with the same name, the first in tree order takes the
        // nodes.
        let first = self.descendants(root).find(|&n| {
            self.element(n).is_some_and(|other| {
                other.is_html()
                    && &*other.name.local == "slot"
                    && other.attr("name").unwrap_or_default() == name
            })
        });
        if first != Some(slot) {
            return Vec::new();
        }
        self.children(*host)
            .filter(|&c| match &self.nodes[c].kind {
                NodeKind::Element(child) => child.attr("slot").unwrap_or_default() == name,
                NodeKind::Text(_) => name.is_empty(),
                _ => false,
            })
            .collect()
    }

    /// The node `id` is rendered under, its parent in the flat tree: the
    /// slot it is assigned to when its parent hosts a shadow tree (`None`
    /// when no slot takes it: it is not rendered), the host for the top of
    /// a shadow tree, and otherwise its parent.
    pub fn flat_parent(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.nodes.get(id)?.parent?;
        if !self.has_shadow_roots {
            return Some(parent);
        }
        match &self.nodes[parent].kind {
            NodeKind::DocumentFragment(FragmentKind::ShadowRoot { host, .. }) => Some(*host),
            NodeKind::Element(el) if el.shadow_root.is_some() => self.assigned_slot(id),
            _ => Some(parent),
        }
    }

    /// The shadow root whose tree `id` is in, if it is in one.
    pub fn containing_shadow_root(&self, id: NodeId) -> Option<NodeId> {
        if !self.has_shadow_roots {
            return None;
        }
        let root = self.root_of(id);
        matches!(
            self.nodes[root].kind,
            NodeKind::DocumentFragment(FragmentKind::ShadowRoot { .. })
        )
        .then_some(root)
    }

    /// The host of a shadow root.
    pub fn shadow_host(&self, shadow_root: NodeId) -> Option<NodeId> {
        if !self.has_shadow_roots {
            return None;
        }
        match &self.nodes.get(shadow_root)?.kind {
            NodeKind::DocumentFragment(FragmentKind::ShadowRoot { host, .. }) => Some(*host),
            _ => None,
        }
    }

    /// The slot in the parent's shadow tree that `node` is assigned to.
    pub fn assigned_slot(&self, node: NodeId) -> Option<NodeId> {
        if !self.has_shadow_roots {
            return None;
        }
        let parent = self.parent(node)?;
        let shadow = self.element(parent)?.shadow_root?;
        if matches!(
            self.kind(shadow),
            NodeKind::DocumentFragment(FragmentKind::ShadowRoot { manual: true, .. })
        ) {
            return self.manual_slots.iter().find_map(|(&slot, nodes)| {
                (self.contains(slot) && self.root_of(slot) == shadow && nodes.contains(&node))
                    .then_some(slot)
            });
        }
        let name = match &self.nodes[node].kind {
            NodeKind::Element(el) => el.attr("slot").unwrap_or_default(),
            NodeKind::Text(_) => "",
            _ => return None,
        };
        self.descendants(shadow).find(|&n| {
            self.element(n).is_some_and(|el| {
                el.is_html()
                    && &*el.name.local == "slot"
                    && el.attr("name").unwrap_or_default() == name
            })
        })
    }

    /// Inclusive shadow-including preorder. Visit a host's shadow tree
    /// before its light children. The parent links form the traversal
    /// stack, so even deep trees need no temporary vectors.
    pub fn shadow_including_tree(&self, root: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(Some(root), move |&node| {
            if !self.has_shadow_roots {
                return self.next_in_preorder(node, root);
            }
            if let Some(shadow) = self.element(node).and_then(|el| el.shadow_root) {
                return Some(shadow);
            }
            if let Some(first) = self.first_child(node) {
                return Some(first);
            }
            let mut at = node;
            while at != root {
                if let Some(next) = self.next_sibling(at) {
                    return Some(next);
                }
                if let Some(host) = self.shadow_host(at) {
                    if let Some(first) = self.first_child(host) {
                        return Some(first);
                    }
                    at = host;
                } else {
                    at = self.parent(at)?;
                }
            }
            None
        })
    }

    /// Collect an owned snapshot for callers that mutate the tree.
    pub fn shadow_including_descendants(&self, id: NodeId) -> Vec<NodeId> {
        self.shadow_including_tree(id).collect()
    }

    /// The next node in pre-order after `id` within the subtree rooted at `root`.
    #[inline]
    pub fn next_in_preorder(&self, id: NodeId, root: NodeId) -> Option<NodeId> {
        let node = &self.nodes[id];
        if node.first_child.is_some() || id == root {
            return node.first_child;
        }
        if node.next_sibling.is_some() {
            return node.next_sibling;
        }
        let mut cur = node.parent?;
        while cur != root {
            let ancestor = &self.nodes[cur];
            if ancestor.next_sibling.is_some() {
                return ancestor.next_sibling;
            }
            cur = ancestor.parent?;
        }
        None
    }

    // ---- mutation -------------------------------------------------------

    /// Appends `child` as the last child of `parent`, detaching it from any
    /// previous parent first.
    #[inline]
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) {
        debug_assert_ne!(parent, child);
        let current = &self.nodes[child];
        let old_root = current.tree_root;
        let has_children = current.first_child.is_some();
        let moved = current.parent == Some(parent);
        if current.parent.is_some() {
            self.unlink_inner(child, !moved);
        }
        let root = self.root_of(parent);
        let prev = self.attach_new_child(parent, child, root);
        if has_children && !moved && old_root != Some(root) {
            self.set_descendant_roots(child, root);
        }
        self.record_append(parent, child, prev, moved);
    }

    /// Append an unparented light subtree after the caller has excluded
    /// cycles, shadow hosts and templates. Adopt while updating the root,
    /// including when moving a clone out of the inert template document.
    /// The caller handles registry associations and other Web hooks.
    #[inline]
    pub fn append_detached_light(&mut self, parent: NodeId, child: NodeId) {
        let root = self.root_of(parent);
        debug_assert_ne!(root, child);
        debug_assert!(self.nodes[child].parent.is_none());
        let document = self.nodes[parent].owner;
        let prev = self.attach_new_child(parent, child, root);
        let node = &mut self.nodes[child];
        node.owner = document;
        let mut next = node.first_child;
        while let Some(id) = next {
            let n = &mut self.nodes[id];
            n.tree_root = Some(root);
            n.owner = document;
            next = n.first_child.or(n.next_sibling);
            if next.is_none() && n.parent != Some(child) {
                next = self.next_in_preorder(id, child);
            }
        }
        self.record_append(parent, child, prev, false);
    }

    #[inline]
    fn record_append(&mut self, parent: NodeId, child: NodeId, prev: Option<NodeId>, moved: bool) {
        self.log(if moved {
            Change::Moved {
                parent,
                node: child,
            }
        } else {
            Change::Inserted {
                parent,
                node: child,
            }
        });
        if let Some(log) = &mut self.changes {
            log.push(TreeChange::Inserted {
                parent,
                node: child,
                prev,
                next: None,
            });
        }
    }

    /// Inserts `child` into `parent` before `reference` (or at the end when
    /// `reference` is `None`). `reference` must be a child of `parent`.
    pub fn insert_before(&mut self, parent: NodeId, child: NodeId, reference: Option<NodeId>) {
        debug_assert_ne!(parent, child, "cannot insert a node into itself");
        let Some(reference) = reference else {
            self.append_child(parent, child);
            return;
        };
        debug_assert_eq!(self.nodes[reference].parent, Some(parent));
        let current = &self.nodes[child];
        if current.parent == Some(parent) {
            self.unlink_inner(child, false);
            self.log(Change::Moved {
                parent,
                node: child,
            });
        } else {
            self.unlink_inner(child, true);
            self.set_tree_root(child, self.root_of(parent));
            self.log(Change::Inserted {
                parent,
                node: child,
            });
        }
        let prev = self.nodes[reference].prev_sibling;
        {
            let c = &mut self.nodes[child];
            c.parent = Some(parent);
            c.prev_sibling = prev;
            c.next_sibling = Some(reference);
        }
        self.nodes[reference].prev_sibling = Some(child);
        match prev {
            Some(p) => self.nodes[p].next_sibling = Some(child),
            None => self.nodes[parent].first_child = Some(child),
        }
        if let Some(log) = &mut self.changes {
            log.push(TreeChange::Inserted {
                parent,
                node: child,
                prev,
                next: Some(reference),
            });
        }
    }

    /// Removes `id` from its parent. The node and its subtree stay alive in
    /// the arena until [`Dom::remove_subtree`] frees them.
    pub fn detach(&mut self, id: NodeId) {
        self.unlink(id);
        self.set_tree_root(id, id);
        self.nodes.detached(id);
    }

    /// Change only the backing storage of disconnected nodes. The next
    /// access can reconstitute a fully linked tree with the original IDs.
    /// Called at task boundaries, outside mutation and style traversal.
    pub fn compact_detached(&mut self) -> usize {
        self.nodes.compact(self.document)
    }

    /// Packed records are detached elements, comments or text. An actual
    /// change always restores the page before changing its first link.
    pub fn is_packed_detached(&self, id: NodeId) -> bool {
        self.nodes.is_packed(id)
    }

    /// Diagnostic counts for active, packed and materialized nodes and
    /// the number of distinct entries in the detached element pool.
    pub fn storage_counts(&self) -> (usize, usize, usize, usize) {
        self.nodes.counts()
    }

    /// Update only the moved light tree, never a host's separate roots.
    /// Same-tree moves avoid two subtree walks through a temporary detach.
    fn set_tree_root(&mut self, id: NodeId, root: NodeId) {
        if self.root_of(id) == root {
            return;
        }
        self.nodes[id].tree_root = (id != root).then_some(root);
        self.set_descendant_roots(id, root);
    }

    #[inline]
    fn set_descendant_roots(&mut self, id: NodeId, root: NodeId) {
        let mut next = self.nodes[id].first_child;
        while let Some(child) = next {
            self.nodes[child].tree_root = Some(root);
            next = self.next_in_preorder(child, id);
        }
    }

    fn unlink(&mut self, id: NodeId) {
        self.unlink_inner(id, true);
    }

    #[inline]
    fn unlink_inner(&mut self, id: NodeId, log_journal: bool) {
        let (parent, prev, next) = {
            let n = &self.nodes[id];
            (n.parent, n.prev_sibling, n.next_sibling)
        };
        let Some(parent) = parent else {
            return;
        };
        if log_journal {
            self.log(Change::Removed { parent, node: id });
        }
        if let Some(log) = &mut self.changes {
            log.push(TreeChange::Removed {
                parent,
                node: id,
                prev,
                next,
            });
        }
        match prev {
            Some(p) => self.nodes[p].next_sibling = next,
            None => self.nodes[parent].first_child = next,
        }
        match next {
            Some(n) => self.nodes[n].prev_sibling = prev,
            None => self.nodes[parent].last_child = prev,
        }
        let n = &mut self.nodes[id];
        n.parent = None;
        n.prev_sibling = None;
        n.next_sibling = None;
    }

    /// Moves all children of `from` to the end of `to`, preserving order.
    pub fn reparent_children(&mut self, from: NodeId, to: NodeId) {
        let children: Vec<NodeId> = self.children(from).collect();
        for c in children {
            self.append_child(to, c);
        }
    }

    /// Reduce repeated small attribute payloads between turns. A later DOM
    /// write clones shared values first. This leaves the slot, handles and
    /// content intact, so there is no attribute mutation to journal.
    pub fn share_detached_attributes(&mut self, id: NodeId) {
        // Packing already interns complete elements. Avoid hashing the
        // same attribute list twice during a large removal batch.
        if self.nodes.compaction_pending() {
            return;
        }
        if let Some(el) = self.nodes.get_mut(id).and_then(Node::as_element_mut) {
            self.detached_attrs.share(&mut el.attrs);
        }
    }

    /// Detaches `id` and frees it together with its whole subtree
    /// (including template contents).
    pub fn remove_subtree(&mut self, id: NodeId) {
        self.unlink(id);
        self.log(Change::Freed(id));
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            self.custom_states.remove(&n);
            self.view_transitions.remove(&n);
            self.blocked_style_attrs.remove(&n);
            if let Some(node) = self.nodes.remove(n) {
                let mut c = node.first_child;
                while let Some(child) = c {
                    stack.push(child);
                    c = self.nodes.get(child).and_then(|x| x.next_sibling);
                }
                if let NodeKind::Element(el) = node.kind {
                    stack.extend(el.template_contents);
                    stack.extend(el.shadow_root);
                }
            }
        }
    }

    /// Copy the opt-in shadow tree independently of ordinary children.
    pub fn clone_shadow_tree(&mut self, source: NodeId, target: NodeId, deep: bool) {
        let Some(root) = self.element(source).and_then(|e| e.shadow_root) else {
            return;
        };
        let NodeKind::DocumentFragment(FragmentKind::ShadowRoot {
            open,
            delegates_focus,
            clonable: true,
            serializable,
            declarative,
            manual,
            defer_registry,
            ..
        }) = self.kind(root).clone()
        else {
            return;
        };
        let copy = self.create_fragment(FragmentKind::ShadowRoot {
            host: target,
            open,
            delegates_focus,
            clonable: true,
            serializable,
            declarative,
            manual,
            defer_registry,
        });
        self.nodes[copy].owner = self.nodes[target].owner;
        self.element_mut(target).unwrap().shadow_root = Some(copy);
        if deep {
            let children: Vec<_> = self.children(root).collect();
            for child in children {
                let cloned = self.clone_subtree(child);
                self.append_child(copy, cloned);
            }
        }
    }

    /// Deep clone without recursive stack growth. Link each copy before
    /// filling it so root updates cost constant time per ordinary node.
    pub fn clone_subtree(&mut self, id: NodeId) -> NodeId {
        self.clone_tree(id, false)
    }

    /// The selected-label algorithm excludes active embedded subtrees,
    /// including those under a clonable shadow root, before construction.
    pub fn clone_for_selectedcontent(&mut self, id: NodeId) -> NodeId {
        self.clone_tree(id, true)
    }

    /// Link an unparented node. Unexposed clone and fragment descendants
    /// need no journal entry. Other callers record the insertion.
    #[inline]
    fn attach_new_child(&mut self, parent: NodeId, child: NodeId, root: NodeId) -> Option<NodeId> {
        let p = &mut self.nodes[parent];
        let prev = p.last_child.replace(child);
        if prev.is_none() {
            p.first_child = Some(child);
        }
        {
            let c = &mut self.nodes[child];
            c.parent = Some(parent);
            c.tree_root = (child != root).then_some(root);
            c.prev_sibling = prev;
            c.next_sibling = None;
        }
        if let Some(p) = prev {
            self.nodes[p].next_sibling = Some(child);
        }
        prev
    }

    pub(crate) fn append_fragment_child(&mut self, parent: NodeId, child: NodeId, root: NodeId) {
        if self.changes.is_some() {
            self.append_child(parent, child);
        } else {
            self.attach_new_child(parent, child, root);
        }
    }

    fn clone_tree(&mut self, id: NodeId, selectedcontent: bool) -> NodeId {
        let (result, _, _) = self.clone_single(id, None);
        // The common shallow tree has no pending subtrees.
        let mut work = Vec::new();
        let mut current = Some((id, result, result));
        while let Some((source, copy, root)) = current {
            if let (Some(old), Some(new)) = (self.element(source), self.element(copy)) {
                if let (Some(a), Some(b)) = (old.template_contents, new.template_contents) {
                    work.push((a, b, b));
                }
                if let (Some(a), Some(b)) = (old.shadow_root, new.shadow_root) {
                    work.push((a, b, b));
                }
            }
            // No observer can see a partially cloned tree. Build the
            // sibling chain in order, then publish both ends together.
            let mut next = self.first_child(source);
            let mut first = None;
            let mut prev = None;
            while let Some(child) = next {
                if selectedcontent && self.excluded_from_selectedcontent(child) {
                    next = self.next_sibling(child);
                    continue;
                }
                let (new, sibling, descend) = self.clone_single(child, Some((copy, root, prev)));
                next = sibling;
                if let Some(last) = prev {
                    self.nodes[last].next_sibling = Some(new);
                } else {
                    first = Some(new);
                }
                prev = Some(new);
                if descend {
                    work.push((child, new, root));
                }
            }
            if first.is_some() {
                let parent = &mut self.nodes[copy];
                parent.first_child = first;
                parent.last_child = prev;
            }
            current = work.pop();
        }
        if matches!(self.kind(id), NodeKind::Document(_)) {
            self.adopt_subtree(result, result);
        }
        result
    }

    // Return traversal information while the source is still borrowed.
    #[inline]
    fn clone_single(
        &mut self,
        id: NodeId,
        links: Option<(NodeId, NodeId, Option<NodeId>)>,
    ) -> (NodeId, Option<NodeId>, bool) {
        let source = &self.nodes[id];
        let (kind, template_contents) = match &source.kind {
            NodeKind::Element(el) => {
                let mut cloned = ElementData::with_attributes(el.name.clone(), el.attrs.clone());
                cloned.script_already_started = el.script_already_started;
                cloned.mathml_annotation_xml_integration_point =
                    el.mathml_annotation_xml_integration_point;
                if el.is_value.is_some() {
                    cloned.is_value = el.is_value.clone();
                }
                cloned.defer_registry = el.defer_registry;
                (NodeKind::Element(cloned), el.template_contents)
            }
            NodeKind::DocumentFragment(FragmentKind::TemplateContents { .. }) => {
                (NodeKind::DocumentFragment(FragmentKind::Plain), None)
            }
            other => (other.clone(), None),
        };
        // A clone belongs to the document of its original; a cloned
        // document is its own.
        let is_document = matches!(kind, NodeKind::Document(_));
        // Every tag and attribute in a clone already occurs in this
        // arena. The monotonic feature flags need no second scan.
        let sibling = source.next_sibling;
        let children = source.first_child.is_some();
        let mut node = Node::new(kind);
        node.owner = source.owner;
        node.cdata = source.cdata;
        if let Some((parent, root, prev)) = links {
            node.parent = Some(parent);
            node.tree_root = Some(root);
            node.prev_sibling = prev;
        }
        let shadow = source.as_element().is_some_and(|e| e.shadow_root.is_some());
        let new = self.nodes.insert(node);
        if is_document {
            self.nodes[new].owner = new;
        }
        if shadow {
            self.clone_shadow_tree(id, new, false);
        }
        if let Some(contents) = template_contents {
            let fragment = self.create_fragment(FragmentKind::TemplateContents { host: new });
            self.nodes[fragment].owner = self.nodes[contents].owner;
            self.bookkeeping_mut(new).unwrap().template_contents = Some(fragment);
        }
        (
            new,
            sibling,
            children || shadow || template_contents.is_some(),
        )
    }

    // ---- text -----------------------------------------------------------

    /// The `textContent` of `id`: own data for character data nodes, the
    /// concatenated text descendants for elements and fragments.
    pub fn text_content(&self, id: NodeId) -> String {
        match &self.nodes[id].kind {
            NodeKind::Text(s) | NodeKind::Comment(s) => s.clone(),
            NodeKind::ProcessingInstruction { data, .. } => data.clone(),
            NodeKind::Document(_) | NodeKind::Doctype(_) => String::new(),
            NodeKind::Element(_) | NodeKind::DocumentFragment(_) => {
                if let Some(first) = self.first_child(id)
                    && self.last_child(id) == Some(first)
                    && let NodeKind::Text(text) = &self.nodes[first].kind
                {
                    return text.clone();
                }
                let mut out = String::new();
                for d in self.descendants(id) {
                    if let NodeKind::Text(s) = &self.nodes[d].kind {
                        out.push_str(s);
                    }
                }
                out
            }
        }
    }

    /// Looks up an attribute on an element node.
    pub fn attr(&self, id: NodeId, local: &str) -> Option<&str> {
        self.element(id).and_then(|e| e.attr(local))
    }

    /// The local name of an element node.
    pub fn local_name(&self, id: NodeId) -> Option<&LocalName> {
        self.element(id).map(ElementData::local_name)
    }
}

/// Iterator over the children of a node.
pub struct Children<'a> {
    dom: &'a Dom,
    next: Option<NodeId>,
}

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let cur = self.next?;
        self.next = self.dom.nodes[cur].next_sibling;
        Some(cur)
    }
}

/// Iterator over the children a node is rendered with
/// ([`Dom::iter_rendered_children`]).
pub enum RenderedChildren<'a> {
    /// Its own children, or those of its shadow root.
    Children(Children<'a>),
    /// The nodes assigned to a slot.
    Assigned(std::vec::IntoIter<NodeId>),
}

impl Iterator for RenderedChildren<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        match self {
            RenderedChildren::Children(children) => children.next(),
            RenderedChildren::Assigned(assigned) => assigned.next(),
        }
    }
}

/// Pre-order iterator over a subtree.
pub struct Descendants<'a> {
    dom: &'a Dom,
    root: NodeId,
    next: Option<NodeId>,
}

impl Iterator for Descendants<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let cur = self.next?;
        self.next = self.dom.next_in_preorder(cur, self.root);
        Some(cur)
    }
}

/// Iterator over ancestors, nearest first.
pub struct Ancestors<'a> {
    dom: &'a Dom,
    next: Option<NodeId>,
}

impl Iterator for Ancestors<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let cur = self.next?;
        self.next = self.dom.nodes[cur].parent;
        Some(cur)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_subtrees_preserve_links_identity_and_mutation_journal() {
        let mut dom = Dom::new();
        let doc = dom.document();
        let host = dom.create_html_element("article", vec![]);
        dom.append_child(doc, host);
        let mut roots = Vec::new();
        for i in 0..640 {
            let root = dom.create_html_element("div", vec![Attr::html("class", "card")]);
            let label = dom.create_html_element("label", vec![]);
            let data = dom.create_text(format!("item {i}"));
            let note = dom.create_comment("note");
            let end = dom.create_cdata("last");
            dom.append_child(host, root);
            dom.append_child(root, label);
            dom.append_child(label, data);
            dom.append_child(root, note);
            dom.append_child(root, end);
            dom.detach(root);
            roots.push((root, label, data, note, end));
        }
        let n = dom.len();
        let before = dom.version();
        assert_eq!(dom.compact_detached(), 640 * 5);
        let counts = dom.storage_counts();
        for &(root, _, data, _, _) in &roots {
            assert!(dom.is_packed_detached(root));
            assert_eq!(dom.element(root).unwrap().attr("class"), Some("card"));
            assert!(dom.element(data).is_none());
        }
        assert_eq!(counts.2, 0);
        assert_eq!(dom.storage_counts(), counts);
        assert_eq!(dom.version(), before);
        assert_eq!(dom.len(), n);
        for (i, &(root, label, data, note, end)) in roots.iter().enumerate().step_by(17) {
            assert_eq!(dom.root_of(data), root);
            assert_eq!(dom.owner_document(label), doc);
            assert_eq!(dom.children(root).collect::<Vec<_>>(), [label, note, end]);
            assert_eq!(dom.node(data).as_text(), Some(format!("item {i}").as_str()));
            assert_eq!(dom.node(end).prev_sibling(), Some(note));
            assert_eq!(dom.node(note).next_sibling(), Some(end));
            assert_eq!(dom.node(label).parent(), Some(root));
            assert!(dom.node(end).cdata);
            assert_eq!(dom.attr(root, "class"), Some("card"));
        }
        assert_eq!(dom.version(), before);
        let (first, _, text, _, _) = roots[1];
        dom.append_child(host, first);
        dom.node_mut(first).as_element_mut().unwrap().set_attr(
            QualName::new(None, ns!(), LocalName::from("class")),
            "edited",
        );
        assert_eq!(dom.attr(first, "class"), Some("edited"));
        assert_eq!(dom.attr(roots[2].0, "class"), Some("card"));
        assert_eq!(dom.attr(roots[511].0, "class"), Some("card"));
        assert_eq!(dom.root_of(text), doc);
        let stale = roots[527];
        dom.remove_subtree(stale.0);
        let replacement = dom.create_text("replacement");
        assert!(!dom.contains(stale.0));
        assert!(dom.get(stale.2).is_none());
        assert_ne!(stale.2, replacement);
        assert_eq!(dom.node(roots[526].2).as_text(), Some("item 526"));
    }

    #[test]
    fn reattached_duplicate_and_large_detachments_keep_their_links() {
        let mut dom = Dom::new();
        let doc = dom.document();
        let host = dom.create_html_element("main", vec![]);
        dom.append_child(doc, host);
        let huge = dom.create_html_element("aside", vec![]);
        dom.append_child(host, huge);
        for _ in 0..300 {
            let text = dom.create_text("z");
            dom.append_child(huge, text);
        }
        dom.detach(huge);
        let mut held = Vec::new();
        for i in 0..600 {
            let row = dom.create_html_element("div", vec![]);
            dom.append_child(host, row);
            dom.detach(row);
            dom.append_child(host, row);
            dom.detach(row);
            if i % 2 == 0 {
                dom.append_child(host, row);
                held.push(row);
            }
        }
        assert_eq!(dom.compact_detached(), 300);
        assert_eq!(dom.children(host).collect::<Vec<_>>(), held);
        assert_eq!(dom.children(huge).count(), 300);
    }

    fn p(dom: &mut Dom, local: &str) -> NodeId {
        dom.create_html_element(local, vec![])
    }

    #[test]
    fn insert_and_detach_keep_links_consistent() {
        let mut dom = Dom::new();
        let doc = dom.document();
        let a = p(&mut dom, "a");
        let b = p(&mut dom, "b");
        let c = p(&mut dom, "c");
        dom.append_child(doc, a);
        dom.append_child(doc, c);
        dom.insert_before(doc, b, Some(c));
        let order: Vec<_> = dom.children(doc).collect();
        assert_eq!(order, vec![a, b, c]);
        assert_eq!(dom.prev_sibling(b), Some(a));
        assert_eq!(dom.next_sibling(b), Some(c));

        dom.detach(b);
        assert_eq!(dom.children(doc).collect::<Vec<_>>(), vec![a, c]);
        assert_eq!(dom.next_sibling(a), Some(c));
        assert_eq!(dom.prev_sibling(c), Some(a));
        assert_eq!(dom.parent(b), None);
        assert!(dom.contains(b), "detached nodes stay in the arena");

        dom.detach(a);
        dom.detach(c);
        assert_eq!(dom.first_child(doc), None);
        assert_eq!(dom.last_child(doc), None);
    }

    #[test]
    fn preorder_traversal_and_text_content() {
        let mut dom = Dom::new();
        let doc = dom.document();
        let root = p(&mut dom, "div");
        let child = p(&mut dom, "span");
        let t1 = dom.create_text("hello ");
        let t2 = dom.create_text("world");
        dom.append_child(doc, root);
        dom.append_child(root, t1);
        dom.append_child(root, child);
        dom.append_child(child, t2);
        let order: Vec<_> = dom.traverse(root).collect();
        assert_eq!(order, vec![root, t1, child, t2]);
        assert_eq!(dom.descendants(root).count(), 3);
        assert_eq!(dom.text_content(root), "hello world");
        assert_eq!(
            dom.ancestors(t2).collect::<Vec<_>>(),
            vec![child, root, doc]
        );
        assert!(dom.is_connected(t2));
    }

    #[test]
    fn text_append_and_deep_clone_keep_sibling_boundaries_and_journals() {
        let mut dom = Dom::new();
        let host = p(&mut dom, "main");
        let row = p(&mut dom, "div");
        let inner = p(&mut dom, "span");
        dom.append_child(host, row);
        dom.append_child(row, inner);
        let text = dom.append_new_text(inner, "child".into());
        dom.log_changes(true);
        let version = dom.version();
        let tail = dom.append_new_text(row, "tail".into());
        assert_eq!(dom.root_of(tail), host);
        assert_eq!(dom.prev_sibling(tail), Some(inner));
        assert_eq!(dom.next_sibling(inner), Some(tail));
        assert_eq!(dom.next_in_preorder(text, inner), None);
        assert_eq!(dom.next_in_preorder(text, row), Some(tail));
        let copy = dom.clone_subtree(row);
        let first = dom.first_child(copy).unwrap();
        let last = dom.last_child(copy).unwrap();
        assert_eq!(dom.next_sibling(first), Some(last));
        assert_eq!(dom.prev_sibling(last), Some(first));
        assert_eq!(dom.parent(last), Some(copy));
        assert_eq!(dom.text_content(copy), "childtail");
        assert!(dom.descendants(copy).all(|n| dom.root_of(n) == copy));
        assert_eq!(
            dom.changes_since(version).unwrap(),
            &[Change::Inserted {
                parent: row,
                node: tail
            }]
        );
        assert!(matches!(dom.take_changes().as_slice(),
            [TreeChange::Inserted { parent, node, prev: Some(prev), next: None }]
                if (*parent, *node, *prev) == (row, tail, inner)));
    }

    #[test]
    fn detached_light_append_adopts_nested_siblings_and_logs_once() {
        let mut dom = Dom::new();
        let old = dom.create_document(DocumentData::default());
        let parent = dom.create_fragment(FragmentKind::Plain);
        let prev = p(&mut dom, "span");
        let child = p(&mut dom, "div");
        let first = p(&mut dom, "strong");
        let last = p(&mut dom, "b");
        dom.append_child(parent, prev);
        dom.append_child(child, first);
        dom.append_new_text(first, "a".into());
        dom.append_child(child, last);
        dom.append_new_text(last, "b".into());
        dom.adopt_subtree(child, old);
        dom.log_changes(true);
        let version = dom.version();
        dom.append_detached_light(parent, child);
        assert_eq!(dom.next_sibling(prev), Some(child));
        assert_eq!(dom.prev_sibling(child), Some(prev));
        assert_eq!(dom.text_content(child), "ab");
        assert_eq!(dom.traverse(child).count(), 5);
        for n in dom.traverse(child) {
            assert_eq!(dom.owner_document(n), dom.document());
            assert_eq!(dom.root_of(n), parent);
        }
        assert_eq!(
            dom.changes_since(version).unwrap(),
            &[Change::Inserted {
                parent,
                node: child
            }]
        );
        assert_eq!(
            dom.take_changes(),
            [TreeChange::Inserted {
                parent,
                node: child,
                prev: Some(prev),
                next: None
            }]
        );
    }

    #[test]
    fn subtree_root_follows_detach_reparent_and_clone() {
        let mut dom = Dom::new();
        let doc = dom.document();
        let a = p(&mut dom, "section");
        let b = p(&mut dom, "aside");
        let c = p(&mut dom, "span");
        let d = dom.create_text("leaf");
        dom.append_child(a, c);
        dom.append_child(c, d);
        assert_eq!(dom.root_of(d), a);
        dom.append_child(doc, a);
        assert_eq!(dom.root_of(d), doc);
        dom.detach(c);
        assert_eq!(dom.root_of(d), c);
        dom.append_child(b, c);
        assert_eq!(dom.root_of(d), b);
        let copy = dom.clone_subtree(b);
        assert!(dom.descendants(copy).all(|n| dom.root_of(n) == copy));
        dom.append_child(a, b);
        dom.insert_before(a, c, Some(b));
        assert_eq!(dom.root_of(d), doc);
        assert!(dom.descendants(copy).all(|n| dom.root_of(n) == copy));
    }

    #[test]
    fn ordinary_elements_have_no_extra_allocation_and_keep_independent_state() {
        let mut dom = Dom::new();
        let first = p(&mut dom, "div");
        let second = p(&mut dom, "span");
        dom.set_is_value(first, None);
        let a = dom.element(first).unwrap();
        assert!(a.extras.is_none());
        assert!(a.shadow_root.is_none() && a.form_owner.is_none());
        assert_eq!(a.custom_element_state, CustomElementState::Undefined);
        let original = a.clone();
        let mut copy = original.clone();
        copy.is_value = Some("custom-widget".into());
        copy.form_owner = Some(second);
        let mut another = copy.clone();
        another.form_owner = None;
        assert!(original.extras.is_none());
        assert!(dom.element(second).unwrap().extras.is_none());
        assert_eq!(copy.form_owner, Some(second));
        assert_eq!(another.form_owner, None);
        assert_eq!(another.is_value.as_deref(), Some("custom-widget"));
        let other = dom.clone_subtree(first);
        assert!(dom.element(other).unwrap().extras.is_none());
        #[cfg(target_pointer_width = "64")]
        assert!(std::mem::size_of::<Node>() <= 144);
    }

    #[test]
    fn the_journal_logs_changes_and_skips_bookkeeping() {
        let mut dom = Dom::new();
        let doc = dom.document();
        let script = p(&mut dom, "script");
        let div = p(&mut dom, "div");
        let start = dom.version();
        // Creating detached nodes changes nothing anyone derives.
        assert_eq!(dom.changes_since(start), Some(&[][..]));

        dom.append_child(doc, div);
        dom.append_child(div, script);
        dom.element_mut(div)
            .unwrap()
            .set_attr(QualName::new(None, ns!(), LocalName::from("class")), "x");
        let after_writes = dom.version();
        assert_eq!(
            dom.changes_since(start).unwrap(),
            &[
                Change::Inserted {
                    parent: doc,
                    node: div
                },
                Change::Inserted {
                    parent: div,
                    node: script
                },
                Change::Data(div),
            ]
        );

        // Bookkeeping that no cache reads is written without a trace.
        dom.set_script_already_started(script, true);
        dom.set_is_value(div, Some("x-y".into()));
        assert_eq!(dom.version(), after_writes);

        // A real state change invalidates :defined. Repeating the
        // same state must not create another journal entry.
        dom.set_custom_element_state(div, CustomElementState::Failed);
        dom.set_custom_element_state(div, CustomElementState::Failed);
        assert_eq!(
            dom.changes_since(after_writes).unwrap(),
            &[Change::Data(div)]
        );
        let after_state = dom.version();
        assert!(dom.element(script).unwrap().script_already_started);
        assert_eq!(
            dom.element(div).unwrap().custom_element_state,
            CustomElementState::Failed
        );
        assert_eq!(dom.element(div).unwrap().is_value.as_deref(), Some("x-y"));

        // Moving a node logs both ends; freeing a subtree says so.
        dom.append_child(doc, script);
        dom.remove_subtree(div);
        assert_eq!(
            dom.changes_since(after_state).unwrap(),
            &[
                Change::Removed {
                    parent: div,
                    node: script
                },
                Change::Inserted {
                    parent: doc,
                    node: script
                },
                Change::Removed {
                    parent: doc,
                    node: div
                },
                Change::Freed(div),
            ]
        );
        // Writes through a stale id are not changes.
        let before = dom.version();
        assert!(dom.element_mut(div).is_none());
        assert!(dom.get_mut(div).is_none());
        assert_eq!(dom.version(), before);
    }

    #[test]
    fn a_full_journal_keeps_recent_changes() {
        let mut dom = Dom::new();
        let a = p(&mut dom, "a");
        let start = dom.version();
        for _ in 0..JOURNAL_LIMIT {
            dom.node_mut(a);
        }
        assert_eq!(
            dom.changes_since(start).map(<[Change]>::len),
            Some(JOURNAL_LIMIT)
        );
        dom.node_mut(a);
        assert_eq!(dom.changes_since(start), None, "too far back");
        let now = dom.version();
        assert_eq!(dom.changes_since(now), Some(&[][..]));
        assert_eq!(dom.changes_since(now - 1), Some(&[Change::Data(a)][..]));
        assert_eq!(
            dom.changes_since(now - 2),
            Some(&[Change::Data(a), Change::Data(a)][..])
        );
        let oldest = now - JOURNAL_LIMIT as u64 / 2 - 1;
        assert_eq!(
            dom.changes_since(oldest).map(<[Change]>::len),
            Some(JOURNAL_LIMIT / 2 + 1)
        );
        assert!(dom.changes_since(oldest - 1).is_none());
        assert_eq!(
            dom.changes_since(now + 1),
            None,
            "not a version of this arena"
        );
    }

    #[test]
    fn shared_attributes_keep_mutation_and_order_local_to_each_element() {
        let mut dom = Dom::new();
        let attrs = vec![Attr::html("class", "x"), Attr::html("data-id", "7")];
        let first = dom.create_html_element("div", attrs.clone());
        let other = dom.create_html_element("a", attrs.clone());
        let backwards = dom.create_html_element("div", attrs.iter().cloned().rev().collect());
        for id in [first, other, backwards] {
            dom.share_detached_attributes(id);
        }
        assert_eq!(
            dom.element(first).unwrap().attrs.as_ptr(),
            dom.element(other).unwrap().attrs.as_ptr()
        );
        assert_ne!(
            dom.element(first).unwrap().attrs.as_ptr(),
            dom.element(backwards).unwrap().attrs.as_ptr()
        );
        dom.element_mut(first).unwrap().attrs[0].value.push('y');
        dom.element_mut(backwards).unwrap().attrs.remove(1);
        assert_eq!(dom.attr(first, "class"), Some("xy"));
        assert_eq!(
            dom.element(other).unwrap().attrs.as_slice(),
            attrs.as_slice()
        );
        dom.remove_subtree(other);
        assert_eq!(dom.attr(first, "class"), Some("xy"));
    }

    #[test]
    fn remove_subtree_frees_nodes_and_template_contents() {
        let mut dom = Dom::new();
        let doc = dom.document();
        let tpl = p(&mut dom, "template");
        let contents = dom.create_fragment(FragmentKind::TemplateContents { host: tpl });
        dom.element_mut(tpl).unwrap().template_contents = Some(contents);
        let inner = p(&mut dom, "b");
        dom.append_child(contents, inner);
        dom.append_child(doc, tpl);
        let before = dom.len();
        dom.remove_subtree(tpl);
        assert_eq!(dom.len(), before - 3);
        assert!(!dom.contains(inner));
        assert_eq!(dom.first_child(doc), None);
    }
}
