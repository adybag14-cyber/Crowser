//! `CatNode`: the handle Stylo's DOM traits are implemented on.
//!
//! Stylo's style-sharing cache is a type-erased buffer sized for a
//! pointer-sized element handle (it asserts `size_of::<E>() == 8`), so the
//! handle is just the `NodeId`. The arena and the style table it refers to
//! are supplied through a thread-local context that [`with_style_context`]
//! installs for the duration of a restyle; handles must not be used outside
//! that scope.

use std::cell::Cell;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ptr::NonNull;
use std::sync::atomic::Ordering;

use catpaw_dom::{Dom, ElementData, NodeId, NodeKind, ns};
use markup5ever::{LocalName, LocalNameStaticSet, Namespace, NamespaceStaticSet};
use selectors::attr::{AttrSelectorOperation, CaseSensitivity, NamespaceConstraint};
use selectors::bloom::BLOOM_HASH_MASK;
use selectors::matching::{ElementSelectorFlags, MatchingContext, QuirksMode, VisitedHandlingMode};
use selectors::sink::Push;
use selectors::{Element, OpaqueElement};
use slotmap::Key as _;
use style::Atom;
use style::CaseSensitivityExt as _;
use style::applicable_declarations::ApplicableDeclarationBlock;
use style::bloom::each_relevant_element_hash;
use style::context::SharedStyleContext;
use style::data::{ElementData as StyloElementData, ElementDataMut, ElementDataRef};
use style::dom::{LayoutIterator, NodeInfo, OpaqueNode, TDocument, TElement, TNode, TShadowRoot};
use style::properties::PropertyDeclarationBlock;
use style::selector_parser::{NonTSPseudoClass, PseudoElement, SelectorImpl};
use style::servo_arc::{Arc, ArcBorrow};
use style::shared_lock::{Locked, SharedRwLock};
use style::stylist::CascadeData;
use style::values::{AtomIdent, AtomString, GenericAtomIdent};
use style_dom::ElementState;

use crate::table::{StyleSlot, StyleTable};

thread_local! {
    static CONTEXT: Cell<Option<(NonNull<Dom>, NonNull<StyleTable>)>> = const { Cell::new(None) };
}

struct ContextGuard {
    previous: Option<(NonNull<Dom>, NonNull<StyleTable>)>,
}

impl Drop for ContextGuard {
    fn drop(&mut self) {
        CONTEXT.with(|c| c.set(self.previous));
    }
}

/// Runs `f` with `dom` and `table` installed as the current style context on
/// this thread. Every [`CatNode`] created or used inside `f` resolves through
/// them. Neither may be mutated for the duration (the style table only uses
/// interior mutability, which is what Stylo expects).
pub fn with_style_context<R>(dom: &Dom, table: &StyleTable, f: impl FnOnce() -> R) -> R {
    let previous = CONTEXT.with(|c| c.replace(Some((NonNull::from(dom), NonNull::from(table)))));
    let _guard = ContextGuard { previous };
    f()
}

/// A pointer-sized handle to a node, valid inside [`with_style_context`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CatNode {
    pub id: NodeId,
}

const _: () = assert!(std::mem::size_of::<CatNode>() == 8);

impl Hash for CatNode {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl fmt::Debug for CatNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.dom().kind(self.id) {
            NodeKind::Element(el) => write!(f, "<{}#{:?}>", el.name.local, self.id.data()),
            other => write!(
                f,
                "{:?}#{:?}",
                std::mem::discriminant(other),
                self.id.data()
            ),
        }
    }
}

impl CatNode {
    pub fn new(id: NodeId) -> Self {
        Self { id }
    }

    fn context() -> (NonNull<Dom>, NonNull<StyleTable>) {
        CONTEXT
            .with(|c| c.get())
            .expect("CatNode used outside with_style_context")
    }

    fn dom(&self) -> &'static Dom {
        // SAFETY: `with_style_context` guarantees the arena outlives every
        // handle used inside its scope and is not mutated meanwhile; the
        // 'static lifetime is a stand-in for that scope.
        unsafe { Self::context().0.as_ref() }
    }

    fn table(&self) -> &'static StyleTable {
        // SAFETY: as for `dom`.
        unsafe { Self::context().1.as_ref() }
    }

    fn element(&self) -> Option<&'static ElementData> {
        self.dom().element(self.id)
    }

    fn element_data(&self) -> &'static ElementData {
        self.element().expect("not an element")
    }

    fn slot(&self) -> &'static StyleSlot {
        self.table()
            .slot(self.id)
            .expect("style slot missing: StyleEngine::ensure_slots was not run")
    }

    /// Only initial styles on ordinary light-tree leaves qualify. The
    /// caller has ruled out author selectors or values that read data-*.
    pub(crate) fn shareable_leaf(&self) -> bool {
        let dom = self.dom();
        let el = self.element_data();
        let slot = self.slot();
        el.is_html()
            && el.name.prefix.is_none()
            && matches!(
                &*el.name.local,
                "div" | "span" | "p" | "section" | "article"
            )
            && el.is_value.is_none()
            && slot.hint.is_none()
            && slot.style_attribute.is_none()
            && !slot.has_snapshot.load(Ordering::Relaxed)
            && el.attrs.iter().all(|a| {
                a.name.ns.is_empty()
                    && a.name.prefix.is_none()
                    && (&*a.name.local == "class" || a.name.local.starts_with("data-"))
            })
            && dom.first_child(self.id).is_none_or(|child| {
                dom.last_child(self.id) == Some(child) && dom.node(child).is_text()
            })
    }

    pub(crate) fn shared_style(&self, other: Self) -> Option<style::data::ElementStyles> {
        let dom = self.dom();
        if self.id == other.id || dom.parent(self.id) != dom.parent(other.id) {
            return None;
        }
        let a = self.element_data();
        let b = other.element_data();
        if a.name != b.name || a.attr("class") != b.attr("class") {
            return None;
        }
        let slot = self.slot();
        let source = other.slot();
        if slot.state != source.state || !source.selector_flags.get().is_empty() {
            return None;
        }
        Some(source.data.borrow().styles.clone())
    }

    /// The token Stylo knows this element by.
    pub(crate) fn opaque_id(&self) -> selectors::OpaqueElement {
        selectors::Element::opaque(self)
    }

    fn ffi(&self) -> u64 {
        self.id.data().as_ffi()
    }

    fn is_html_element_named(&self, local: &str) -> bool {
        self.dom().is_html_element(self.id, local)
    }
}

impl NodeInfo for CatNode {
    fn is_element(&self) -> bool {
        self.dom().is_element(self.id)
    }

    fn is_text_node(&self) -> bool {
        matches!(self.dom().kind(self.id), NodeKind::Text(_))
    }
}

fn convert_quirks(mode: markup5ever::interface::QuirksMode) -> QuirksMode {
    match mode {
        markup5ever::interface::QuirksMode::Quirks => QuirksMode::Quirks,
        markup5ever::interface::QuirksMode::LimitedQuirks => QuirksMode::LimitedQuirks,
        markup5ever::interface::QuirksMode::NoQuirks => QuirksMode::NoQuirks,
    }
}

impl TDocument for CatNode {
    type ConcreteNode = CatNode;

    fn as_node(&self) -> Self::ConcreteNode {
        *self
    }

    fn is_html_document(&self) -> bool {
        !self
            .dom()
            .document_data_of(self.id)
            .is_some_and(|d| d.is_xml)
    }

    fn quirks_mode(&self) -> QuirksMode {
        convert_quirks(
            self.dom()
                .document_data_of(self.id)
                .map_or_else(|| self.dom().quirks_mode(), |d| d.quirks_mode),
        )
    }

    fn shared_lock(&self) -> &SharedRwLock {
        self.table().lock()
    }
}

impl TShadowRoot for CatNode {
    type ConcreteNode = CatNode;

    fn as_node(&self) -> Self::ConcreteNode {
        *self
    }

    fn host(&self) -> <Self::ConcreteNode as TNode>::ConcreteElement {
        CatNode::new(
            self.dom()
                .shadow_host(self.id)
                .expect("a shadow root has a host"),
        )
    }

    fn style_data<'b>(&self) -> Option<&'b CascadeData>
    where
        Self: 'b,
    {
        self.table().shadow_rules(self.id)
    }
}

impl TNode for CatNode {
    type ConcreteElement = CatNode;
    type ConcreteDocument = CatNode;
    type ConcreteShadowRoot = CatNode;

    fn parent_node(&self) -> Option<Self> {
        self.dom().parent(self.id).map(CatNode::new)
    }

    fn first_child(&self) -> Option<Self> {
        self.dom().first_child(self.id).map(CatNode::new)
    }

    fn last_child(&self) -> Option<Self> {
        self.dom().last_child(self.id).map(CatNode::new)
    }

    fn prev_sibling(&self) -> Option<Self> {
        self.dom().prev_sibling(self.id).map(CatNode::new)
    }

    fn next_sibling(&self) -> Option<Self> {
        self.dom().next_sibling(self.id).map(CatNode::new)
    }

    fn owner_doc(&self) -> Self::ConcreteDocument {
        CatNode::new(self.dom().owner_document(self.id))
    }

    fn is_in_document(&self) -> bool {
        self.dom().is_connected(self.id)
    }

    /// The parent in the flat tree: what the element is rendered under,
    /// and inherits from.
    fn traversal_parent(&self) -> Option<Self::ConcreteElement> {
        self.dom()
            .flat_parent(self.id)
            .map(CatNode::new)
            .and_then(|n| n.as_element())
    }

    fn opaque(&self) -> OpaqueNode {
        OpaqueNode(self.ffi() as usize)
    }

    fn debug_id(self) -> usize {
        self.ffi() as usize
    }

    fn as_element(&self) -> Option<Self::ConcreteElement> {
        if self.is_element() { Some(*self) } else { None }
    }

    fn as_document(&self) -> Option<Self::ConcreteDocument> {
        if matches!(self.dom().kind(self.id), NodeKind::Document(_)) {
            Some(*self)
        } else {
            None
        }
    }

    fn as_shadow_root(&self) -> Option<Self::ConcreteShadowRoot> {
        self.dom().shadow_host(self.id).map(|_| *self)
    }
}

/// Children of an element in the flat tree, for Stylo's traversal: its
/// own, or for a shadow host those of its shadow tree, and for a slot the
/// nodes assigned to it.
pub enum CatChildren {
    Siblings(Option<NodeId>),
    Listed(std::vec::IntoIter<NodeId>),
}

impl Iterator for CatChildren {
    type Item = CatNode;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            CatChildren::Siblings(next) => {
                let id = (*next)?;
                let node = CatNode::new(id);
                *next = node.dom().next_sibling(id);
                Some(node)
            }
            CatChildren::Listed(ids) => ids.next().map(CatNode::new),
        }
    }
}

/// A comma-separated mapping. A bare identifier forwards itself.
/// Names are case-sensitive and each side holds a single token.
fn part_map(raw: &str) -> impl Iterator<Item = (&str, &str)> {
    raw.split(',').filter_map(|entry| {
        let (inner, outer) = entry.split_once(':').unwrap_or((entry, entry));
        let (inner, outer) = (inner.trim_ascii(), outer.trim_ascii());
        let token = |s: &str| {
            !s.is_empty() && !s.contains(':') && !s.bytes().any(|b| b.is_ascii_whitespace())
        };
        (token(inner) && token(outer)).then_some((inner, outer))
    })
}

impl Element for CatNode {
    type Impl = SelectorImpl;

    fn opaque(&self) -> OpaqueElement {
        // Stylo wants a pointer-sized unique token; the node id (+1 so it is
        // never null) is unique for the life of the arena and never
        // dereferenced.
        let ptr = NonNull::new((self.ffi() as usize).wrapping_add(1) as *mut ())
            .expect("node ids are never usize::MAX");
        OpaqueElement::from_non_null_ptr(ptr)
    }

    /// The parent selectors see: in the same tree (the flat tree is for
    /// inheritance, not for combinators).
    fn parent_element(&self) -> Option<Self> {
        let dom = self.dom();
        let parent = dom.parent(self.id)?;
        dom.is_element(parent).then(|| CatNode::new(parent))
    }

    fn parent_node_is_shadow_root(&self) -> bool {
        let dom = self.dom();
        dom.parent(self.id)
            .is_some_and(|parent| dom.shadow_host(parent).is_some())
    }

    fn containing_shadow_host(&self) -> Option<Self> {
        let dom = self.dom();
        dom.containing_shadow_root(self.id)
            .and_then(|root| dom.shadow_host(root))
            .map(CatNode::new)
    }

    fn is_pseudo_element(&self) -> bool {
        false
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        let dom = self.dom();
        let mut cur = dom.prev_sibling(self.id);
        while let Some(id) = cur {
            if dom.is_element(id) {
                return Some(CatNode::new(id));
            }
            cur = dom.prev_sibling(id);
        }
        None
    }

    fn next_sibling_element(&self) -> Option<Self> {
        let dom = self.dom();
        let mut cur = dom.next_sibling(self.id);
        while let Some(id) = cur {
            if dom.is_element(id) {
                return Some(CatNode::new(id));
            }
            cur = dom.next_sibling(id);
        }
        None
    }

    fn first_element_child(&self) -> Option<Self> {
        self.dom().child_elements(self.id).next().map(CatNode::new)
    }

    fn is_html_element_in_html_document(&self) -> bool {
        self.element().is_some_and(|e| e.name.ns == ns!(html))
    }

    fn has_local_name(&self, local_name: &LocalName) -> bool {
        self.element().is_some_and(|e| e.name.local == *local_name)
    }

    fn has_namespace(&self, ns: &Namespace) -> bool {
        self.element().is_some_and(|e| e.name.ns == *ns)
    }

    fn is_same_type(&self, other: &Self) -> bool {
        match (self.element(), other.element()) {
            (Some(a), Some(b)) => a.name.local == b.name.local && a.name.ns == b.name.ns,
            _ => false,
        }
    }

    fn attr_matches(
        &self,
        ns: &NamespaceConstraint<&GenericAtomIdent<NamespaceStaticSet>>,
        local_name: &GenericAtomIdent<LocalNameStaticSet>,
        operation: &AttrSelectorOperation<&AtomString>,
    ) -> bool {
        let Some(el) = self.element() else {
            return false;
        };
        el.attrs.iter().any(|attr| {
            attr.name.local == local_name.0
                && match ns {
                    NamespaceConstraint::Any => true,
                    NamespaceConstraint::Specific(ns) => attr.name.ns == ns.0,
                }
                && operation.eval_str(&attr.value)
        })
    }

    fn match_non_ts_pseudo_class(
        &self,
        pseudo_class: &NonTSPseudoClass,
        _context: &mut MatchingContext<Self::Impl>,
    ) -> bool {
        let state = match self.table().slot(self.id) {
            Some(slot) => slot.state,
            // Selector queries run without style slots: derive the state.
            None => crate::engine::element_state(self.dom(), self.id),
        };
        match *pseudo_class {
            NonTSPseudoClass::CustomState(ref key) => self.has_custom_state(&key.0),
            NonTSPseudoClass::Active => state.contains(ElementState::ACTIVE),
            NonTSPseudoClass::ActiveViewTransition => {
                self.dom().transition_types(self.id).is_some()
            }
            NonTSPseudoClass::ActiveViewTransitionType(ref types) => {
                self.dom().transition_types(self.id).is_some_and(|active| {
                    types.iter().any(|ty| {
                        active.iter().any(|name| {
                            CaseSensitivity::CaseSensitive.eq_atom(&Atom::from(name.as_str()), ty)
                                && !name.eq_ignore_ascii_case("none")
                                && !name.to_ascii_lowercase().starts_with("-ua-")
                        })
                    })
                })
            }
            NonTSPseudoClass::AnyLink => state.intersects(ElementState::VISITED_OR_UNVISITED),
            NonTSPseudoClass::Checked => state.contains(ElementState::CHECKED),
            NonTSPseudoClass::Valid => state.contains(ElementState::VALID),
            NonTSPseudoClass::Invalid => state.contains(ElementState::INVALID),
            NonTSPseudoClass::InRange => state.contains(ElementState::INRANGE),
            NonTSPseudoClass::OutOfRange => state.contains(ElementState::OUTOFRANGE),
            NonTSPseudoClass::Default => state.contains(ElementState::DEFAULT),
            NonTSPseudoClass::Disabled => state.contains(ElementState::DISABLED),
            NonTSPseudoClass::Enabled => state.contains(ElementState::ENABLED),
            NonTSPseudoClass::Focus => state.contains(ElementState::FOCUS),
            NonTSPseudoClass::FocusVisible => state.contains(ElementState::FOCUSRING),
            NonTSPseudoClass::FocusWithin => state.contains(ElementState::FOCUS_WITHIN),
            NonTSPseudoClass::Defined => state.contains(ElementState::DEFINED),
            NonTSPseudoClass::Open => state.contains(ElementState::OPEN),
            NonTSPseudoClass::Modal => state.contains(ElementState::MODAL),
            NonTSPseudoClass::PopoverOpen => state.contains(ElementState::POPOVER_OPEN),
            NonTSPseudoClass::Hover => state.contains(ElementState::HOVER),
            NonTSPseudoClass::Link => state.contains(ElementState::UNVISITED),
            NonTSPseudoClass::Visited => state.contains(ElementState::VISITED),
            NonTSPseudoClass::Required => state.contains(ElementState::REQUIRED),
            NonTSPseudoClass::Optional => state.contains(ElementState::OPTIONAL_),
            NonTSPseudoClass::ReadOnly => state.contains(ElementState::READONLY),
            NonTSPseudoClass::ReadWrite => state.contains(ElementState::READWRITE),
            NonTSPseudoClass::Indeterminate => state.contains(ElementState::INDETERMINATE),
            NonTSPseudoClass::PlaceholderShown => state.contains(ElementState::PLACEHOLDER_SHOWN),
            NonTSPseudoClass::Target => state.contains(ElementState::URLTARGET),
            NonTSPseudoClass::Lang(ref range) => self.match_element_lang(None, range),
            NonTSPseudoClass::Direction(rtl) => {
                catpaw_dom::language::is_rtl(self.dom(), self.id) == rtl
            }
            _ => false,
        }
    }

    fn match_pseudo_element(
        &self,
        _pe: &PseudoElement,
        _context: &mut MatchingContext<Self::Impl>,
    ) -> bool {
        false
    }

    fn apply_selector_flags(&self, flags: ElementSelectorFlags) {
        let self_flags = flags.for_self();
        if !self_flags.is_empty()
            && let Some(slot) = self.table().slot(self.id)
        {
            slot.selector_flags
                .set(slot.selector_flags.get() | self_flags);
        }
        let parent_flags = flags.for_parent();
        let anchor = flags.intersects(
            ElementSelectorFlags::ANCHORS_RELATIVE_SELECTOR
                | ElementSelectorFlags::ANCHORS_RELATIVE_SELECTOR_NON_SUBJECT,
        );
        if (anchor || !parent_flags.is_empty())
            && let Some(parent) = Element::parent_element(self)
            && let Some(slot) = parent.table().slot(parent.id)
        {
            slot.selector_flags
                .set(slot.selector_flags.get() | parent_flags);
            if anchor {
                slot.has_relative_children.set(true);
            }
        }
    }

    fn is_link(&self) -> bool {
        self.element().is_some_and(|e| {
            e.is_html() && matches!(&*e.name.local, "a" | "area" | "link") && e.has_attr("href")
        })
    }

    fn is_html_slot_element(&self) -> bool {
        self.is_html_element_named("slot")
    }

    fn assigned_slot(&self) -> Option<Self> {
        self.dom().assigned_slot(self.id).map(CatNode::new)
    }

    fn has_id(&self, id: &AtomIdent, case_sensitivity: CaseSensitivity) -> bool {
        match self.table().slot(self.id) {
            Some(slot) => slot
                .id_atom
                .as_ref()
                .is_some_and(|own| case_sensitivity.eq_atom(own, id)),
            None => self
                .element()
                .and_then(|e| e.id())
                .is_some_and(|own| case_sensitivity.eq_atom(&Atom::from(own), id)),
        }
    }

    fn has_class(&self, search_name: &AtomIdent, case_sensitivity: CaseSensitivity) -> bool {
        // Selector names are already interned. Comparing the live class
        // tokens directly avoids interning every candidate on each query.
        let needle: &str = &search_name.0;
        self.element().is_some_and(|e| {
            e.classes().any(|class| match case_sensitivity {
                CaseSensitivity::CaseSensitive => class == needle,
                CaseSensitivity::AsciiCaseInsensitive => class.eq_ignore_ascii_case(needle),
            })
        })
    }

    fn imported_part(&self, name: &AtomIdent) -> Option<AtomIdent> {
        let raw = self.element()?.attr("exportparts")?;
        part_map(raw).find_map(|(inner, outer)| {
            CaseSensitivity::CaseSensitive
                .eq_atom(&Atom::from(outer), name)
                .then(|| GenericAtomIdent(Atom::from(inner)))
        })
    }

    fn is_part(&self, name: &AtomIdent) -> bool {
        self.element()
            .and_then(|el| el.attr("part"))
            .is_some_and(|parts| {
                parts
                    .split_ascii_whitespace()
                    .any(|token| CaseSensitivity::CaseSensitive.eq_atom(&Atom::from(token), name))
            })
    }

    fn is_empty(&self) -> bool {
        let dom = self.dom();
        dom.children(self.id).all(|c| match dom.kind(c) {
            NodeKind::Element(_) => false,
            NodeKind::Text(t) => t.is_empty(),
            _ => true,
        })
    }

    fn is_root(&self) -> bool {
        let dom = self.dom();
        dom.parent(self.id) == Some(dom.document())
    }

    fn has_custom_state(&self, name: &AtomIdent) -> bool {
        self.dom().custom_states(self.id).is_some_and(|states| {
            states
                .iter()
                .any(|s| CaseSensitivity::CaseSensitive.eq_atom(&Atom::from(s.as_str()), name))
        })
    }

    fn add_element_unique_hashes(&self, filter: &mut selectors::bloom::BloomFilter) -> bool {
        each_relevant_element_hash(*self, |hash| filter.insert_hash(hash & BLOOM_HASH_MASK));
        true
    }
}

impl TElement for CatNode {
    type ConcreteNode = CatNode;
    type TraversalChildrenIterator = CatChildren;

    fn as_node(&self) -> Self::ConcreteNode {
        *self
    }

    fn traversal_children(&self) -> LayoutIterator<Self::TraversalChildrenIterator> {
        let dom = self.dom();
        let flat = self
            .element()
            .is_some_and(|e| e.shadow_root.is_some() || (e.is_html() && &*e.name.local == "slot"));
        LayoutIterator(if flat {
            CatChildren::Listed(dom.rendered_children(self.id).into_iter())
        } else {
            CatChildren::Siblings(dom.first_child(self.id))
        })
    }

    /// Styles inherit along the flat tree: a slotted element from its slot,
    /// the top of a shadow tree from its host.
    fn inheritance_parent(&self) -> Option<Self> {
        TElement::traversal_parent(self)
    }

    fn is_html_element(&self) -> bool {
        self.element().is_some_and(|e| e.name.ns == ns!(html))
    }

    fn is_mathml_element(&self) -> bool {
        self.element().is_some_and(|e| e.name.ns == ns!(mathml))
    }

    fn is_svg_element(&self) -> bool {
        self.element().is_some_and(|e| e.name.ns == ns!(svg))
    }

    fn style_attribute(&self) -> Option<ArcBorrow<'_, Locked<PropertyDeclarationBlock>>> {
        self.slot().style_attribute.as_ref().map(Arc::borrow_arc)
    }

    fn state(&self) -> ElementState {
        self.slot().state
    }

    fn has_part_attr(&self) -> bool {
        self.element().is_some_and(|el| el.has_attr("part"))
    }

    fn exports_any_part(&self) -> bool {
        self.element().is_some_and(|el| el.has_attr("exportparts"))
    }

    fn each_part<F: FnMut(&AtomIdent)>(&self, mut callback: F) {
        if let Some(tokens) = self.element().and_then(|el| el.attr("part")) {
            for token in tokens.split_ascii_whitespace() {
                callback(AtomIdent::cast(&Atom::from(token)));
            }
        }
    }

    fn each_exported_part<F: FnMut(&AtomIdent)>(&self, name: &AtomIdent, mut callback: F) {
        if let Some(raw) = self.element().and_then(|el| el.attr("exportparts")) {
            for (inner, outer) in part_map(raw) {
                if CaseSensitivity::CaseSensitive.eq_atom(&Atom::from(inner), name) {
                    callback(AtomIdent::cast(&Atom::from(outer)));
                }
            }
        }
    }

    fn id(&self) -> Option<&Atom> {
        self.slot().id_atom.as_ref()
    }

    fn each_class<F>(&self, mut callback: F)
    where
        F: FnMut(&AtomIdent),
    {
        if let Some(el) = self.element() {
            for class in el.classes() {
                let atom = Atom::from(class);
                callback(AtomIdent::cast(&atom));
            }
        }
    }

    fn each_attr_name<F>(&self, mut callback: F)
    where
        F: FnMut(&style::LocalName),
    {
        if let Some(el) = self.element() {
            for attr in &el.attrs {
                callback(&GenericAtomIdent(attr.name.local.clone()));
            }
        }
    }

    fn has_dirty_descendants(&self) -> bool {
        self.slot().dirty_descendants.load(Ordering::SeqCst)
    }

    fn has_snapshot(&self) -> bool {
        self.slot().has_snapshot.load(Ordering::SeqCst)
    }

    fn handled_snapshot(&self) -> bool {
        self.slot().snapshot_handled.load(Ordering::SeqCst)
    }

    unsafe fn set_handled_snapshot(&self) {
        self.slot().snapshot_handled.store(true, Ordering::SeqCst);
    }

    unsafe fn set_dirty_descendants(&self) {
        self.slot().dirty_descendants.store(true, Ordering::SeqCst);
    }

    unsafe fn unset_dirty_descendants(&self) {
        self.slot().dirty_descendants.store(false, Ordering::SeqCst);
    }

    fn store_children_to_process(&self, _n: isize) {
        unimplemented!("only used by the parallel post-order traversal")
    }

    fn did_process_child(&self) -> isize {
        unimplemented!("only used by the parallel post-order traversal")
    }

    unsafe fn ensure_data(&self) -> ElementDataMut<'_> {
        let slot = self.slot();
        slot.has_data.store(true, Ordering::SeqCst);
        slot.data.borrow_mut()
    }

    unsafe fn clear_data(&self) {
        let slot = self.slot();
        *slot.data.borrow_mut() = StyloElementData::default();
        slot.has_data.store(false, Ordering::SeqCst);
    }

    fn has_data(&self) -> bool {
        self.table()
            .slot(self.id)
            .is_some_and(|s| s.has_data.load(Ordering::SeqCst))
    }

    fn borrow_data(&self) -> Option<ElementDataRef<'_>> {
        let slot = self.table().slot(self.id)?;
        if slot.has_data.load(Ordering::SeqCst) {
            Some(slot.data.borrow())
        } else {
            None
        }
    }

    fn mutate_data(&self) -> Option<ElementDataMut<'_>> {
        let slot = self.table().slot(self.id)?;
        if slot.has_data.load(Ordering::SeqCst) {
            Some(slot.data.borrow_mut())
        } else {
            None
        }
    }

    fn skip_item_display_fixup(&self) -> bool {
        false
    }

    fn may_have_animations(&self) -> bool {
        // An author style change can introduce the first animation.
        true
    }

    fn has_animations(&self, context: &SharedStyleContext) -> bool {
        let key = style::animation::AnimationSetKey::new(TNode::opaque(self), None);
        context
            .animations
            .sets
            .read()
            .get(&key)
            .is_some_and(|set| set.has_active_animation() || set.has_active_transition())
    }

    fn has_css_animations(
        &self,
        context: &SharedStyleContext,
        pseudo: Option<PseudoElement>,
    ) -> bool {
        context
            .animations
            .has_active_animations(&style::animation::AnimationSetKey::new(
                TNode::opaque(self),
                pseudo,
            ))
    }

    fn has_css_transitions(
        &self,
        context: &SharedStyleContext,
        pseudo: Option<PseudoElement>,
    ) -> bool {
        context
            .animations
            .has_active_transitions(&style::animation::AnimationSetKey::new(
                TNode::opaque(self),
                pseudo,
            ))
    }

    fn animation_rule(
        &self,
        context: &SharedStyleContext,
    ) -> Option<Arc<Locked<PropertyDeclarationBlock>>> {
        context.animations.get_animation_declarations(
            &style::animation::AnimationSetKey::new_for_non_pseudo(TNode::opaque(self)),
            context.current_time_for_animations,
            self.table().lock(),
        )
    }

    fn transition_rule(
        &self,
        context: &SharedStyleContext,
    ) -> Option<Arc<Locked<PropertyDeclarationBlock>>> {
        context.animations.get_transition_declarations(
            &style::animation::AnimationSetKey::new_for_non_pseudo(TNode::opaque(self)),
            context.current_time_for_animations,
            self.table().lock(),
        )
    }

    fn shadow_root(&self) -> Option<<Self::ConcreteNode as TNode>::ConcreteShadowRoot> {
        if !self.dom().has_shadow_roots() {
            return None;
        }
        self.element()?.shadow_root.map(CatNode::new)
    }

    fn containing_shadow(&self) -> Option<<Self::ConcreteNode as TNode>::ConcreteShadowRoot> {
        self.dom().containing_shadow_root(self.id).map(CatNode::new)
    }

    fn get_attr(&self, attr: &style::LocalName, ns: &style::Namespace) -> Option<String> {
        self.element()?
            .attrs
            .iter()
            .find(|a| a.name.local == attr.0 && a.name.ns == ns.0)
            .map(|a| a.value.clone())
    }

    fn lang_attr(&self) -> Option<style::selector_parser::AttrValue> {
        None
    }

    fn match_element_lang(
        &self,
        override_lang: Option<Option<style::selector_parser::AttrValue>>,
        value: &style::selector_parser::Lang,
    ) -> bool {
        let lang = match override_lang.as_ref() {
            Some(Some(lang)) => Some(lang.as_ref()),
            other => catpaw_dom::language::language(self.dom(), self.id, other.is_some()),
        }
        .unwrap_or_default();
        value.split(',').any(|range| {
            if lang.is_empty() || range.is_empty() {
                return lang.is_empty() && range.is_empty();
            }
            style::selector_parser::extended_filtering(lang, range)
        })
    }

    fn is_html_document_body_element(&self) -> bool {
        let dom = self.dom();
        self.is_html_element_named("body")
            && dom
                .parent(self.id)
                .is_some_and(|p| dom.parent(p) == Some(dom.document()))
    }

    fn synthesize_presentational_hints_for_legacy_attributes<V>(
        &self,
        _visited_handling: VisitedHandlingMode,
        hints: &mut V,
    ) where
        V: Push<ApplicableDeclarationBlock>,
    {
        use style::rule_tree::{CascadeLevel, CascadeOrigin};
        use style::stylesheets::layer_rule::LayerOrder;
        if let Some((_, block)) = &self.slot().hint {
            hints.push(ApplicableDeclarationBlock::from_declarations(
                block.clone(),
                CascadeLevel::new(CascadeOrigin::PresHints),
                LayerOrder::root(),
            ));
        }
    }

    fn local_name(&self) -> &LocalName {
        &self.element_data().name.local
    }

    fn namespace(&self) -> &Namespace {
        &self.element_data().name.ns
    }

    fn query_scroll_state(&self) -> [u8; 4] {
        self.table()
            .slot(self.id)
            .map_or([0; 4], |s| s.scroll_state)
    }

    fn query_container_size(
        &self,
        display: &style::values::specified::Display,
    ) -> euclid::default::Size2D<Option<app_units::Au>> {
        use style::values::specified::box_::{DisplayInside, DisplayOutside};
        if display.is_none()
            || display.is_contents()
            || (display.outside() == DisplayOutside::Inline
                && display.inside() == DisplayInside::Flow)
        {
            return Default::default();
        }
        self.slot().query_size
    }

    fn each_custom_state<F>(&self, mut callback: F)
    where
        F: FnMut(&AtomIdent),
    {
        if let Some(states) = self.dom().custom_states(self.id) {
            for state in states {
                callback(AtomIdent::cast(&Atom::from(state.as_str())));
            }
        }
    }

    fn has_selector_flags(&self, flags: ElementSelectorFlags) -> bool {
        self.slot().selector_flags.get().contains(flags)
    }

    fn relative_selector_search_direction(&self) -> ElementSelectorFlags {
        let flags = self.slot().selector_flags.get();
        if flags.contains(ElementSelectorFlags::RELATIVE_SELECTOR_SEARCH_DIRECTION_ANCESTOR_SIBLING)
        {
            ElementSelectorFlags::RELATIVE_SELECTOR_SEARCH_DIRECTION_ANCESTOR_SIBLING
        } else if flags.contains(ElementSelectorFlags::RELATIVE_SELECTOR_SEARCH_DIRECTION_ANCESTOR)
        {
            ElementSelectorFlags::RELATIVE_SELECTOR_SEARCH_DIRECTION_ANCESTOR
        } else if flags.contains(ElementSelectorFlags::RELATIVE_SELECTOR_SEARCH_DIRECTION_SIBLING) {
            ElementSelectorFlags::RELATIVE_SELECTOR_SEARCH_DIRECTION_SIBLING
        } else {
            ElementSelectorFlags::empty()
        }
    }
}
