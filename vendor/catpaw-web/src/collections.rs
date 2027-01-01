//! `NodeList` and `HTMLCollection`.
//!
//! Live collections are recomputed lazily: each remembers the arena version
//! it was computed for and refreshes itself when the tree has changed since.

use catpaw_dom::{Dom, NodeId, QuirksMode};
use catpaw_js::{Fallible, ObjectId};

use crate::generated::{self as web, InterfaceId};
use crate::page::{Cx, PageState};
use crate::{Web, platform_object};

#[derive(Clone, Debug)]
pub enum ListSource {
    /// `node.childNodes`.
    ChildNodes(NodeId),
    /// `parent.children`.
    ChildElements(NodeId),
    /// `getElementsByTagName`: the qualified name as given.
    TagName {
        root: NodeId,
        name: String,
    },
    /// `getElementsByTagNameNS`: `*` matches any namespace or local name.
    TagNameNS {
        root: NodeId,
        namespace: String,
        local: String,
    },
    /// `getElementsByClassName`: the class tokens.
    ClassNames {
        root: NodeId,
        classes: Vec<String>,
    },
    /// `document.getElementsByName`.
    Name {
        root: NodeId,
        name: String,
    },
    /// `document.images` and the other collections of a document.
    DocumentKind {
        root: NodeId,
        kind: DocumentKind,
    },
    /// A live multi-match from HTMLAllCollection.
    AllNamed {
        root: NodeId,
        name: String,
    },
    /// `document[name]` when several elements share the name.
    DocumentNamed {
        root: NodeId,
        name: String,
    },
    /// `form.elements`.
    FormControls(NodeId),
    /// Every listed descendant of a fieldset, irrespective of form owner.
    FieldsetControls(NodeId),
    /// Labels for an individual form-associated control.
    Labels(NodeId),
    /// `select.options`.
    Options(NodeId),
    SelectedOptions(NodeId),
    /// Rows, cells and body sections in the HTML table model.
    Table {
        root: NodeId,
        bodies: bool,
    },
    /// A snapshot (`querySelectorAll`).
    Static,
}

impl ListSource {
    /// Arena version counter that invalidates this live collection.
    /// Collections depending solely on tree structure and immutable tag
    /// names ignore attribute and text mutations.
    fn current_version(&self, dom: &Dom) -> u64 {
        match self {
            Self::ChildNodes(_)
            | Self::ChildElements(_)
            | Self::TagName { .. }
            | Self::TagNameNS { .. }
            | Self::Table { .. }
            | Self::Options(_)
            | Self::DocumentKind {
                kind:
                    DocumentKind::Images
                    | DocumentKind::Embeds
                    | DocumentKind::Forms
                    | DocumentKind::Scripts
                    | DocumentKind::Applets,
                ..
            } => dom.structure_version(),
            _ => dom.version(),
        }
    }
}

/// The element collections a document exposes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DocumentKind {
    /// `img` elements.
    Images,
    /// `embed` elements (`embeds` and `plugins`).
    Embeds,
    /// `a` and `area` elements with an `href`.
    Links,
    Forms,
    Scripts,
    /// `a` elements with a `name`.
    Anchors,
    /// Always empty: `applet` is no element any more.
    Applets,
}

impl DocumentKind {
    fn matches(self, el: &catpaw_dom::ElementData) -> bool {
        let local = &*el.name.local;
        el.is_html()
            && match self {
                DocumentKind::Images => local == "img",
                DocumentKind::Embeds => local == "embed",
                DocumentKind::Links => matches!(local, "a" | "area") && el.attr("href").is_some(),
                DocumentKind::Forms => local == "form",
                DocumentKind::Scripts => local == "script",
                DocumentKind::Anchors => local == "a" && el.attr("name").is_some(),
                DocumentKind::Applets => false,
            }
    }
}

fn qualified_name(el: &catpaw_dom::ElementData) -> String {
    match &el.name.prefix {
        Some(prefix) => format!("{}:{}", prefix, el.name.local),
        None => el.name.local.to_string(),
    }
}

/// Provide a live HTMLCollection, including normal indexed and named lookups.
pub fn table_collection(page: &PageState, root: NodeId, bodies: bool) -> ObjectId {
    html_collection(page, ListSource::Table { root, bodies })
}

fn table_items(dom: &Dom, root: NodeId, bodies: bool) -> Vec<NodeId> {
    if !dom.contains(root) {
        return vec![];
    }
    let is = |id, tag| dom.is_html_element(id, tag);
    if bodies {
        return dom
            .child_elements(root)
            .filter(|&n| is(n, "tbody"))
            .collect();
    }
    if is(root, "tr") {
        return dom
            .child_elements(root)
            .filter(|&n| is(n, "th") || is(n, "td"))
            .collect();
    }
    let rows = |parent| dom.child_elements(parent).filter(|&n| is(n, "tr"));
    if !is(root, "table") {
        return rows(root).collect();
    }
    // Multiple headers and footers are possible after DOM mutations.
    // Direct rows remain interleaved with the bodies in tree order.
    let (mut head, mut body, mut foot) = (vec![], vec![], vec![]);
    for child in dom.child_elements(root) {
        if is(child, "thead") {
            head.extend(rows(child));
        } else if is(child, "tfoot") {
            foot.extend(rows(child));
        } else if is(child, "tbody") {
            body.extend(rows(child));
        } else if is(child, "tr") {
            body.push(child);
        }
    }
    head.extend(body);
    head.extend(foot);
    head
}

/// Legacy document-wide lookup never descends into shadow trees.
/// Only the historical name-bearing HTML element types expose names.
/// All elements, including foreign content, expose nonempty ids.
fn all_element_name(element: &catpaw_dom::ElementData) -> Option<&str> {
    if element.is_html()
        && matches!(
            &*element.name.local,
            "a" | "button"
                | "embed"
                | "form"
                | "frame"
                | "frameset"
                | "iframe"
                | "img"
                | "input"
                | "map"
                | "meta"
                | "object"
                | "select"
                | "textarea"
        )
    {
        element.attr("name")
    } else {
        None
    }
}

pub fn fieldset_elements(page: &PageState, root: NodeId) -> ObjectId {
    html_collection(page, ListSource::FieldsetControls(root))
}

pub fn fieldset_form(page: &PageState, root: NodeId) -> Option<NodeId> {
    crate::forms::form_owner(&page.dom.borrow(), root)
}

pub fn all_elements(page: &PageState, root: NodeId) -> ObjectId {
    html_collection(
        page,
        ListSource::TagName {
            root,
            name: "*".into(),
        },
    )
}

pub fn all_element_keys(page: &PageState, root: NodeId) -> Vec<String> {
    let dom = page.dom.borrow();
    if !dom.contains(root) {
        return Vec::new();
    }
    let mut keys = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for el in dom.descendants(root).filter_map(|id| dom.element(id)) {
        for name in [el.id(), all_element_name(el)].into_iter().flatten() {
            if !name.is_empty() && seen.insert(name) {
                keys.push(name.into());
            }
        }
    }
    keys
}

pub enum AllResult {
    Empty,
    Single(NodeId),
    Many(ObjectId),
}

pub fn all_named(page: &PageState, root: NodeId, name: String) -> AllResult {
    if name.is_empty() {
        return AllResult::Empty;
    }
    let source = ListSource::AllNamed { root, name };
    let items = compute(&page.dom.borrow(), &source);
    match items.as_slice() {
        [] => AllResult::Empty,
        [id] => AllResult::Single(*id),
        _ => AllResult::Many(html_collection(page, source)),
    }
}

fn compute(dom: &Dom, source: &ListSource) -> Vec<NodeId> {
    match source {
        ListSource::Static | ListSource::SelectedOptions(_) => Vec::new(),
        ListSource::Table { root, bodies } => table_items(dom, *root, *bodies),
        ListSource::ChildNodes(node) => {
            if dom.contains(*node) {
                dom.children(*node).collect()
            } else {
                Vec::new()
            }
        }
        ListSource::ChildElements(node) => {
            if dom.contains(*node) {
                dom.child_elements(*node).collect()
            } else {
                Vec::new()
            }
        }
        ListSource::TagName { root, name } => {
            if !dom.contains(*root) {
                return Vec::new();
            }
            let lower = name.to_ascii_lowercase();
            dom.descendants(*root)
                .filter(|&n| {
                    dom.element(n).is_some_and(|el| {
                        if name == "*" {
                            true
                        } else if el.is_html() {
                            qualified_name(el) == lower
                        } else {
                            qualified_name(el) == *name
                        }
                    })
                })
                .collect()
        }
        ListSource::TagNameNS {
            root,
            namespace,
            local,
        } => {
            if !dom.contains(*root) {
                return Vec::new();
            }
            dom.descendants(*root)
                .filter(|&n| {
                    dom.element(n).is_some_and(|el| {
                        (namespace == "*" || *el.name.ns == **namespace)
                            && (local == "*" || *el.name.local == **local)
                    })
                })
                .collect()
        }
        ListSource::ClassNames { root, classes } => {
            if classes.is_empty() || !dom.contains(*root) {
                return Vec::new();
            }
            let quirks = dom.quirks_mode() == QuirksMode::Quirks;
            dom.descendants(*root)
                .filter(|&n| {
                    dom.element(n).is_some_and(|el| {
                        classes.iter().all(|wanted| {
                            el.classes().any(|have| {
                                if quirks {
                                    have.eq_ignore_ascii_case(wanted)
                                } else {
                                    have == wanted
                                }
                            })
                        })
                    })
                })
                .collect()
        }
        ListSource::Name { root, name } => {
            if !dom.contains(*root) {
                return Vec::new();
            }
            dom.descendants(*root)
                .filter(|&n| {
                    dom.element(n)
                        .is_some_and(|el| el.is_html() && el.attr("name") == Some(name.as_str()))
                })
                .collect()
        }
        ListSource::DocumentKind { root, kind } => {
            if !dom.contains(*root) {
                return Vec::new();
            }
            dom.descendants(*root)
                .filter(|&n| dom.element(n).is_some_and(|el| kind.matches(el)))
                .collect()
        }
        ListSource::AllNamed { root, name } => {
            if !dom.contains(*root) || name.is_empty() {
                return Vec::new();
            }
            dom.descendants(*root)
                .filter(|&id| {
                    dom.element(id).is_some_and(|el| {
                        el.id() == Some(name.as_str())
                            || all_element_name(el) == Some(name.as_str())
                    })
                })
                .collect()
        }
        ListSource::DocumentNamed { root, name } => {
            crate::document::named_elements(dom, *root, name)
        }
        ListSource::Labels(el) => {
            if !dom.contains(*el) {
                return Vec::new();
            }
            dom.descendants(dom.root_of(*el))
                .filter(|&n| {
                    dom.is_html_element(n, "label")
                        && crate::forms::labeled_control(dom, n) == Some(*el)
                })
                .collect()
        }
        ListSource::FieldsetControls(root) => {
            if !dom.contains(*root) {
                return Vec::new();
            }
            dom.descendants(*root)
                .filter(|&id| {
                    dom.element(id).is_some_and(|el| {
                        el.is_html()
                            && (el.form_associated
                                || matches!(
                                    &*el.name.local,
                                    "button"
                                        | "fieldset"
                                        | "input"
                                        | "object"
                                        | "output"
                                        | "select"
                                        | "textarea"
                                ))
                    })
                })
                .collect()
        }
        ListSource::FormControls(form) => {
            if !dom.contains(*form) {
                return Vec::new();
            }
            crate::forms::listed_controls(dom, *form)
        }
        ListSource::Options(select) => {
            if !dom.contains(*select) {
                return Vec::new();
            }
            crate::forms::options_of(dom, *select)
        }
    }
}

// Live collections replace their own vector when the DOM changes.
// Multiple static lists can share one immutable snapshot while retaining
// independent JavaScript wrapper identities, expandos and iterators.
enum ListItems {
    Owned(Vec<NodeId>),
    Shared(std::rc::Rc<[NodeId]>),
}

impl std::ops::Deref for ListItems {
    type Target = [NodeId];
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Owned(nodes) => nodes.as_slice(),
            Self::Shared(nodes) => nodes.as_ref(),
        }
    }
}

pub(crate) fn snapshot_node_list(page: &PageState, items: std::rc::Rc<[NodeId]>) -> ObjectId {
    page.alloc(NodeListObject(
        ListState {
            source: ListSource::Static,
            items: ListItems::Shared(items),
            version: u64::MAX,
        },
        InterfaceId::NodeList,
    ))
}

struct ListState {
    source: ListSource,
    items: ListItems,
    /// The arena version `items` was computed for.
    version: u64,
}

impl ListState {
    fn new(source: ListSource, items: Vec<NodeId>) -> Self {
        Self {
            source,
            items: ListItems::Owned(items),
            // Forces a first computation for live lists.
            version: u64::MAX,
        }
    }
}

pub struct NodeListObject(ListState, InterfaceId);
platform_object!(NodeListObject, |l| l.1);

pub struct HtmlCollectionObject(ListState, InterfaceId);
platform_object!(HtmlCollectionObject, |c| c.1);

trait HasList: 'static {
    fn list(&mut self) -> &mut ListState;
}

impl HasList for NodeListObject {
    fn list(&mut self) -> &mut ListState {
        &mut self.0
    }
}

impl HasList for HtmlCollectionObject {
    fn list(&mut self) -> &mut ListState {
        &mut self.0
    }
}

/// A live `NodeList`.
pub fn node_list(page: &PageState, source: ListSource) -> ObjectId {
    page.alloc(NodeListObject(
        ListState::new(source, Vec::new()),
        InterfaceId::NodeList,
    ))
}

/// A static `NodeList` holding `items`.
pub fn static_node_list(page: &PageState, items: Vec<NodeId>) -> ObjectId {
    page.alloc(NodeListObject(
        ListState::new(ListSource::Static, items),
        InterfaceId::NodeList,
    ))
}

/// A static `RadioNodeList` holding `items`: the controls a form's
/// collection names, when there are several.
pub fn radio_node_list(page: &PageState, items: Vec<NodeId>) -> ObjectId {
    page.alloc(NodeListObject(
        ListState::new(ListSource::Static, items),
        InterfaceId::RadioNodeList,
    ))
}

/// A static `HTMLCollection` holding `items`.
pub fn static_html_collection(page: &PageState, items: Vec<NodeId>) -> ObjectId {
    page.alloc(HtmlCollectionObject(
        ListState::new(ListSource::Static, items),
        InterfaceId::HTMLCollection,
    ))
}

/// A live `HTMLCollection`.
pub fn html_collection(page: &PageState, source: ListSource) -> ObjectId {
    page.alloc(HtmlCollectionObject(
        ListState::new(source, Vec::new()),
        InterfaceId::HTMLCollection,
    ))
}

/// A live collection of a derived interface (`HTMLFormControlsCollection`,
/// `HTMLOptionsCollection`).
pub fn html_collection_as(page: &PageState, source: ListSource, iface: InterfaceId) -> ObjectId {
    page.alloc(HtmlCollectionObject(
        ListState::new(source, Vec::new()),
        iface,
    ))
}

/// Find the select backing an HTMLOptionsCollection without consulting
/// a mutable JavaScript property on the collection.
pub fn options_owner(page: &PageState, id: ObjectId) -> Option<NodeId> {
    page.with::<HtmlCollectionObject, _>(id, |c| match c.0.source {
        ListSource::Options(node) => Some(node),
        _ => None,
    })
    .ok()
    .flatten()
}

/// Read the length and item together only for a current list. A stale
/// live list returns no result so that the normal lookup refreshes it.
/// A successful read of None means the iterator is exhausted.
#[inline]
pub fn cached_list_entry(
    page: &PageState,
    id: ObjectId,
    iface: InterfaceId,
    index: u32,
) -> Option<Option<NodeId>> {
    cached_list(page, id, iface, |items| items.get(index as usize).copied())
}

impl PageState {
    #[inline]
    pub fn cached_list_length(&self, id: ObjectId, iface: InterfaceId) -> Option<u32> {
        cached_list(self, id, iface, |items| items.len() as u32)
    }
}

#[inline]
fn cached_list<R>(
    page: &PageState,
    id: ObjectId,
    iface: InterfaceId,
    read: impl FnOnce(&[NodeId]) -> R,
) -> Option<R> {
    let current = |list: &ListState| {
        if !matches!(list.source, ListSource::Static) {
            if matches!(list.source, ListSource::SelectedOptions(_)) {
                return None;
            }
            let dom = page.dom.try_borrow().ok()?;
            if list.version != list.source.current_version(&dom) {
                return None;
            }
        }
        Some(read(&list.items))
    };
    match iface {
        InterfaceId::NodeList => page.try_with::<NodeListObject, _>(id, |l| current(&l.0))?,
        InterfaceId::HTMLCollection => {
            page.try_with::<HtmlCollectionObject, _>(id, |l| current(&l.0))?
        }
        _ => None,
    }
}

/// The items of a node list or collection, whichever `id` is.
pub(crate) fn items_of(cx: &Cx<'_>, id: ObjectId) -> Fallible<Vec<NodeId>> {
    match with_items::<HtmlCollectionObject, _>(cx, id, |items| items.to_vec()) {
        Ok(items) => Ok(items),
        Err(_) => with_items::<NodeListObject, _>(cx, id, |items| items.to_vec()),
    }
}

/// Runs `f` on the current items of the list `id`.
fn with_items<T: HasList, R>(
    cx: &Cx<'_>,
    id: ObjectId,
    f: impl FnOnce(&[NodeId]) -> R,
) -> Fallible<R> {
    // Use one platform object lookup for static lists and unchanged
    // live lists. Recomputing can read other objects, so release the
    // list borrow before falling back to that path.
    let found = cx.page.with::<T, _>(id, |o| {
        let list = o.list();
        if matches!(list.source, ListSource::Static)
            || (!matches!(list.source, ListSource::SelectedOptions(_))
                && list.version == list.source.current_version(&cx.dom()))
        {
            Ok(f(&list.items))
        } else {
            Err((list.source.clone(), f))
        }
    })?;
    let (source, f) = match found {
        Ok(result) => return Ok(result),
        Err(stale) => stale,
    };
    let version = source.current_version(&cx.dom());
    let items = if let ListSource::SelectedOptions(select) = source {
        if cx.dom().contains(select) {
            crate::forms::displayed_options(cx.page, select)
        } else {
            vec![]
        }
    } else {
        compute(&cx.dom(), &source)
    };
    cx.page.with::<T, _>(id, |o| {
        let list = o.list();
        list.items = ListItems::Owned(items);
        list.version = version;
        f(&list.items)
    })
}

impl web::NodeListImpl for Web {
    fn item(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<NodeId>> {
        with_items::<NodeListObject, _>(cx, this, |items| items.get(index as usize).copied())
    }

    fn length(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        with_items::<NodeListObject, _>(cx, this, |items| items.len() as u32)
    }

    fn indexed_get(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<NodeId>> {
        <Web as web::NodeListImpl>::item(cx, this, index)
    }
}

fn named_item(cx: &Cx<'_>, this: ObjectId, name: &str) -> Fallible<Option<NodeId>> {
    if name.is_empty() {
        return Ok(None);
    }
    let dom = cx.dom();
    with_items::<HtmlCollectionObject, _>(cx, this, |items| {
        items.iter().copied().find(|&n| {
            dom.element(n).is_some_and(|el| {
                el.id() == Some(name) || (el.is_html() && el.attr("name") == Some(name))
            })
        })
    })
}

impl web::HTMLCollectionImpl for Web {
    fn length(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        with_items::<HtmlCollectionObject, _>(cx, this, |items| items.len() as u32)
    }

    fn item(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<NodeId>> {
        with_items::<HtmlCollectionObject, _>(cx, this, |items| items.get(index as usize).copied())
    }

    fn named_item(cx: &mut Cx<'_>, this: ObjectId, name: String) -> Fallible<Option<NodeId>> {
        named_item(cx, this, &name)
    }

    fn indexed_get(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<NodeId>> {
        <Web as web::HTMLCollectionImpl>::item(cx, this, index)
    }

    fn named_get(cx: &mut Cx<'_>, this: ObjectId, name: &str) -> Fallible<Option<NodeId>> {
        named_item(cx, this, name)
    }

    fn named_properties(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<String>> {
        let dom = cx.dom();
        with_items::<HtmlCollectionObject, _>(cx, this, |items| {
            let mut names: Vec<String> = Vec::new();
            let mut push = |name: &str| {
                if !name.is_empty() && !names.iter().any(|n| n == name) {
                    names.push(name.to_string());
                }
            };
            for &n in items {
                let Some(el) = dom.element(n) else { continue };
                if let Some(id) = el.id() {
                    push(id);
                }
                if el.is_html()
                    && let Some(name) = el.attr("name")
                {
                    push(name);
                }
            }
            names
        })
    }
}
