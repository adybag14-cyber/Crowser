//! Frames: what a page knows of the frame tree it is in, and the commands
//! it hands the embedder to grow it.
//!
//! Every frame is a page of its own (its own document, scripts and event
//! loop), run by the embedder on the same thread. Window proxies support
//! messaging and traversal across origins. Readable document views and
//! calls to author globals require a separate same-origin check.
//!
//! Inter-frame messages carry graph metadata and owned binary payloads.
//! They are materialized in the receiving realm with local prototypes.

mod features;
mod geometry;
pub use geometry::{document_hits, offsets};
mod policy;
pub use crate::fetch::cache_storage;
pub use features::Features;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use catpaw_dom::NodeId;
use catpaw_js::{EventTargetRef, Exception, Fallible, ObjectId, Value, WindowRef};
use url::Url;

use crate::events::{self, Event, EventData};
use crate::generated::{self as web, InterfaceId};
use crate::page::{Cx, PageState};
use crate::{Web, event_loop, node, platform_object};

/// Sticky user activation survives consumption of the transient grant.
pub fn has_been_active(page: &PageState) -> bool {
    page.sticky_activation.get()
}

/// A frame in the tree the embedder keeps; the top-level page is 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FrameId(pub u32);

/// A message's data on its way to another frame.
#[derive(Clone, Debug)]
pub enum MessageData {
    /// A primitive, or a value already of this page's realm.
    Value(Value),
    /// Ports transferred between objects within this document.
    Local(Value, Vec<ObjectId>),
    /// The graph and binary attachments, with no realm-specific handles.
    Packet(
        catpaw_js::MessagePacket,
        Vec<crate::channels::TransferredPort>,
        usize,
    ),
}

/// The shape of the frame tree, shared by every frame of a page: who is
/// whose parent, and the next id. A page records the frames it opens;
/// the embedder removes what it closes.
#[derive(Debug)]
pub struct FrameTree {
    next: u32,
    /// The parent of each frame; for a popup, its opener.
    parents: HashMap<FrameId, FrameId>,
    /// Popups: tops of their own, with an opener rather than a parent.
    popups: HashSet<FrameId>,
    geometry: HashMap<FrameId, Features>,
    policy: policy::Groups,
    /// Browsing-context state is separate from a document's global.
    names: HashMap<FrameId, String>,
    disowned: HashSet<FrameId>,
    no_referrer: HashSet<FrameId>,
    frame_policy: HashMap<FrameId, web::ReferrerPolicy>,
    closing: HashSet<FrameId>,
    restricted: HashSet<FrameId>,
    pub(crate) histories: HashMap<FrameId, crate::history::JointHistory>,
    /// The first decision for a tuple origin persists within a browsing context group.
    cluster_keys: HashMap<String, bool>,
    agent_clusters: HashMap<(u64, String), u64>,
    /// How the dialogs of every frame in the tree are answered.
    pub dialog_policy: crate::page::DialogPolicy,
    pub(crate) storage: crate::storage::Namespace,
}

impl Default for FrameTree {
    fn default() -> Self {
        Self {
            next: 1,
            parents: HashMap::new(),
            popups: HashSet::new(),
            geometry: HashMap::new(),
            policy: Default::default(),
            names: Default::default(),
            disowned: Default::default(),
            no_referrer: Default::default(),
            frame_policy: Default::default(),
            closing: Default::default(),
            restricted: Default::default(),
            cluster_keys: Default::default(),
            agent_clusters: Default::default(),
            histories: Default::default(),
            dialog_policy: Default::default(),
            storage: Default::default(),
        }
    }
}

impl FrameTree {
    fn allocate(&mut self, parent: FrameId) -> FrameId {
        let id = FrameId(self.next);
        self.next += 1;
        self.parents.insert(id, parent);
        id
    }

    fn allocate_popup(&mut self, opener: FrameId) -> FrameId {
        let id = self.allocate(opener);
        self.popups.insert(id);
        self.popup_group(id, opener);
        id
    }

    pub fn parent_of(&self, frame: FrameId) -> Option<FrameId> {
        if self.popups.contains(&frame) {
            return None;
        }
        self.parents.get(&frame).copied()
    }

    /// The frame that opened a popup.
    pub fn opener_of(&self, frame: FrameId) -> Option<FrameId> {
        if self.popups.contains(&frame) && !self.disowned.contains(&frame) {
            self.parents.get(&frame).copied()
        } else {
            None
        }
    }

    pub fn frame_referrer(&self, frame: FrameId, source: &Url, target: &Url) -> Option<Url> {
        self.frame_source(frame, source).for_target(target)
    }

    pub fn frame_source(&self, frame: FrameId, source: &Url) -> crate::NavigationReferrer {
        if self.no_referrer.contains(&frame) {
            return crate::NavigationReferrer::new(None);
        }
        let policy = self
            .frame_policy
            .get(&frame)
            .copied()
            .unwrap_or(web::ReferrerPolicy::Empty);
        crate::NavigationReferrer::with_policy(Some(source.clone()), policy)
    }

    pub fn may_target(&self, from: FrameId, to: FrameId) -> bool {
        if !self.contains(from)
            || !self.contains(to)
            || self.closing.contains(&to)
            || !self.same_group(from, to)
        {
            return false;
        }
        if from == to || self.is_ancestor(from, to) || self.opener_of(to) == Some(from) {
            return true;
        }
        if self.restricted.contains(&from) {
            return false;
        }
        if let (Some(a), Some(b)) = (self.active_document(from), self.active_document(to)) {
            return a.storage_origin().is_some()
                && a.storage_origin() == b.storage_origin()
                && !a.storage_denied
                && !b.storage_denied
                && (self.top_of(from) == self.top_of(to) || self.opener_of(from) == Some(to));
        }
        false
    }

    pub(crate) fn may_read(&self, caller: &PageState, to: FrameId) -> bool {
        let Some(me) = caller.frames.id() else {
            return false;
        };
        if !self.contains(to) || self.closing.contains(&to) || !self.same_group(me, to) {
            return false;
        }
        if to == me {
            return true;
        }
        if let Some(doc) = self.active_document(to) {
            if !self.restricted.contains(&to)
                && (self.parent_of(to) == Some(me) || self.opener_of(to) == Some(me))
                && doc.url.borrow().scheme() == "about"
                && matches!(doc.url.borrow().path(), "blank" | "srcdoc")
            {
                return true;
            }
            if caller.storage_denied
                || doc.storage_denied
                || caller.storage_origin().is_none()
                || !self
                    .active_document(me)
                    .is_some_and(|p| std::ptr::eq(p.as_ref(), caller))
            {
                return false;
            }
            // Same-origin-domain is a DOM check only. Neither peer may
            // opt into it on behalf of the other. Storage, fetch, module
            // transfer, and message origins retain the original tuples.
            return match (
                &*caller.frames.domain.borrow(),
                &*doc.frames.domain.borrow(),
            ) {
                (None, None) => caller.storage_origin() == doc.storage_origin(),
                (Some(a), Some(b)) => {
                    a == b
                        && !self.restricted.contains(&me)
                        && !self.restricted.contains(&to)
                        && !caller.frames.origin_keyed()
                        && !doc.frames.origin_keyed()
                        && caller.url.borrow().scheme() == doc.url.borrow().scheme()
                }
                _ => false,
            };
        }
        // A pending child's initial blank document inherits its creator.
        !self.restricted.contains(&to)
            && (self.parent_of(to) == Some(me) || self.opener_of(to) == Some(me))
    }

    pub fn is_popup(&self, frame: FrameId) -> bool {
        self.popups.contains(&frame)
    }

    /// Whether the frame is open (the top one always is).
    pub fn contains(&self, frame: FrameId) -> bool {
        frame == FrameId(0) || self.parents.contains_key(&frame)
    }

    pub fn popup_size(&self, id: FrameId) -> Option<(u32, u32)> {
        self.geometry.get(&id).map(|settings| settings.size)
    }

    pub fn initial_metric(&self, caller: &PageState, frame: FrameId, key: &str) -> Option<i32> {
        if !self.may_read(caller, frame) || self.active_document(frame).is_some() {
            return None;
        }
        let data = self.geometry.get(&frame)?;
        match key {
            "screenX" | "screenLeft" => Some(data.origin.0),
            "screenY" | "screenTop" => Some(data.origin.1),
            "innerWidth" | "outerWidth" => Some(data.size.0 as i32),
            "innerHeight" | "outerHeight" => Some(data.size.1 as i32),
            _ => None,
        }
    }

    pub fn children_of(&self, frame: FrameId) -> Vec<FrameId> {
        let mut children: Vec<FrameId> = self
            .parents
            .iter()
            .filter(|(_, p)| **p == frame)
            .map(|(c, _)| *c)
            .collect();
        children.sort();
        children
    }

    /// A popup is an independent top-level traversable. Its opener proxy
    /// may outlive the document that opened it and will report closed.
    pub fn remove(&mut self, frame: FrameId) {
        for child in self.children_of(frame) {
            if !self.is_popup(child) || self.active_document(child).is_none() {
                self.remove(child);
            }
        }
        self.histories.remove(&frame);
        for history in self.histories.values_mut() {
            history.forget(frame);
        }
        self.storage.forget(frame);
        self.parents.remove(&frame);
        self.popups.remove(&frame);
        self.geometry.remove(&frame);
        self.forget_group(frame);
        self.names.remove(&frame);
        self.disowned.remove(&frame);
        self.no_referrer.remove(&frame);
        self.frame_policy.remove(&frame);
        self.restricted.remove(&frame);
        self.closing.remove(&frame);
    }

    fn is_ancestor(&self, ancestor: FrameId, of: FrameId) -> bool {
        let mut at = of;
        while let Some(parent) = self.parent_of(at) {
            if parent == ancestor {
                return true;
            }
            at = parent;
        }
        false
    }

    pub(crate) fn top_of(&self, frame: FrameId) -> FrameId {
        let mut at = frame;
        while let Some(parent) = self.parent_of(at) {
            at = parent;
        }
        at
    }
}

/// Something the embedder is asked to do with frames.
#[derive(Clone, Debug)]
pub enum FrameCommand {
    /// Abort the current context's outstanding navigation.
    Stop,
    /// Open the frame `frame` for an `iframe` element, with the URL its
    /// `src` names, the markup of its `srcdoc`, or neither (`about:blank`).
    /// The page has already placed the frame in the tree; the embedder
    /// answers with [`frame_loaded`] or [`frame_failed`].
    Open {
        frame: FrameId,
        element: NodeId,
        url: Option<Url>,
        srcdoc: Option<String>,
        initiator: Option<Box<crate::NavigationReferrer>>,
    },
    /// The frame's element left the document, or was pointed elsewhere,
    /// or a popup closed itself: the frame and the frames inside it go.
    Close { frame: FrameId },
    /// `window.open()`: a popup, a top-level page of its own with this
    /// page as its opener. The page has placed it in the tree.
    OpenPopup { frame: FrameId, url: Url },
    /// A navigation explicitly addressed to a child frame.
    Navigate {
        frame: FrameId,
        request: crate::page::NavigationRequest,
    },
    /// A message for another frame's window.
    PostMessage {
        to: FrameId,
        data: MessageData,
        target_origin: String,
    },
}

/// The embedding realm can inspect the parser's tree synchronously.
/// Keep the source so scripts run only in the child's own realm at commit.
struct DocumentInput {
    source: String,
    stream: catpaw_dom::HtmlStream,
}

// The embedding engine owns the realm and network types. Keep them
// together until the deferred frame scheduler adopts the initial window.
type InitialWindowFactory =
    dyn Fn(&PageState, FrameId, Option<NodeId>, usize, u32) -> Option<Box<dyn std::any::Any>>;

/// The page's place in the frame tree, its child frames, and the commands
/// waiting for the embedder.
#[derive(Default)]
pub struct FrameState {
    // A parent-document view is local to this realm. Retain the exact
    // embedding node and parent generation, never a selector or index.
    embedding_view: Cell<Option<(NodeId, NodeId, u64)>>,
    removing_embedding: Cell<bool>,
    viewport: Cell<Option<(u32, u32)>>,
    measured_parent: Cell<Option<(u64, u64, u32, u32)>>,
    resize_pending: Cell<bool>,
    /// This page's frame; `None` until the embedder places it (the top
    /// page is frame 0).
    id: Cell<Option<FrameId>>,
    /// Only this page's thread-local script backend knows the concrete
    /// context type. Publication is weak and cannot keep a document alive.
    realm: RefCell<Option<(u64, std::rc::Weak<dyn std::any::Any>)>>,
    /// The tree the page is part of.
    tree: RefCell<Rc<RefCell<FrameTree>>>,
    /// The child frames by their `iframe` element.
    children: RefCell<HashMap<NodeId, FrameId>>,
    // A frame created synchronously in a readable initial document has
    // an initial WindowProxy before its parent's first scheduler turn.
    // Keep these out of the embedding page's own window.length.
    view_children: RefCell<HashMap<NodeId, (NodeId, FrameId)>>,
    initial_factory: RefCell<Option<Box<InitialWindowFactory>>>,
    initial_windows: RefCell<HashMap<FrameId, Box<dyn std::any::Any>>>,
    /// Readable documents are nodes in the parent's arena. A null value
    /// records that the embedding engine denied access on navigation.
    views: RefCell<HashMap<NodeId, Option<NodeId>>>,
    mirrors: RefCell<HashMap<NodeId, DocumentMirror>>,
    input: RefCell<HashMap<NodeId, DocumentInput>>,
    written: RefCell<HashSet<NodeId>>,
    /// The remote window object made for each frame, so that
    /// `iframe.contentWindow === iframe.contentWindow`.
    proxies: RefCell<HashMap<FrameId, ObjectId>>,
    locations: RefCell<HashMap<FrameId, (u64, ObjectId)>>,
    /// A document view is valid only for its owning document generation.
    peer_documents: RefCell<HashMap<FrameId, (u64, NodeId)>>,
    /// A retained proxy can still identify an already exposed document
    /// after removal. Its discarded frame no longer grants script access.
    detached_views: RefCell<HashMap<FrameId, NodeId>>,
    /// The `iframe` elements whose frames the embedder has been asked to
    /// open and has not reported loaded: each delays the document's `load`.
    pending: RefCell<HashSet<NodeId>>,
    /// Limit simultaneous network navigations, independently of the
    /// embedder's cap on live browsing contexts. Queued children still
    /// have a WindowProxy and block load until completion or removal.
    fetching: RefCell<HashSet<NodeId>>,
    waiting: RefCell<VecDeque<FrameCommand>>,
    /// URLs are resolved at attribute assignment, before a later base change.
    lazy: RefCell<HashMap<NodeId, (Option<Url>, Option<String>)>>,
    hidden_embeds: RefCell<HashSet<NodeId>>,
    generations: RefCell<HashMap<NodeId, u64>>,
    /// The page asked to close itself (`window.close()` in a popup).
    closing: Cell<bool>,
    before_unload_sent: Cell<bool>,
    unloading: Cell<bool>,
    hidden: Cell<bool>,
    origin_keyed: Cell<bool>,
    ancestor_origins: RefCell<Vec<String>>,
    loaded: Cell<bool>,
    pub(crate) domain: RefCell<Option<String>>,
    commands: RefCell<Vec<FrameCommand>>,
    /// Something besides a command wants the embedder (a frame's document
    /// that arrived); see [`FrameState::ask_embedder`].
    attention: Cell<bool>,
}

impl PageState {
    pub fn viewport_size(&self) -> (u32, u32) {
        self.frames
            .viewport
            .get()
            .unwrap_or((self.config.viewport_width, self.config.viewport_height))
    }
}

/// Frame layout and event delivery are deliberately separate. Snapshot
/// rendering can measure an embedding element without consuming a pending
/// resize notification, even if several CSSOM edits are coalesced.
pub fn refresh_viewport(parent: &PageState, element: NodeId, child: &PageState) -> bool {
    let Some(id) = child.frames.id() else {
        return false;
    };
    if parent.frames.child_of(element) != Some(id) {
        return false;
    }
    let (w, h) = parent.viewport_size();
    let key = Some((
        parent.dom.borrow().version(),
        parent.styles.edits.get(),
        w,
        h,
    ));
    if child.frames.measured_parent.replace(key) == key {
        return false;
    }
    let size = frame_viewport(parent, element);
    let prev = child.viewport_size();
    if prev == size {
        return false;
    }
    child.frames.viewport.set(Some(size));
    crate::stylesheets::resize(child);
    if !child.frames.resize_pending.replace(true) {
        event_loop::queue_task(child, "iframe viewport change", move |cx| {
            cx.page.frames.resize_pending.set(false);
            if cx.page.viewport_size() != prev {
                events::fire(cx, EventTargetRef::Window, "resize", false, false);
            }
        });
    }
    true
}

impl FrameState {
    pub fn set_initial_factory(&self, factory: Box<InitialWindowFactory>) {
        *self.initial_factory.borrow_mut() = Some(factory);
    }

    /// Access to an initial blank window can precede the scheduler's first
    /// turn. Only a pending, connected child in the current document can
    /// request it. A committed document or a sandbox cannot be replaced here.
    pub fn ensure_initial_window(&self, page: &PageState, frame: FrameId) {
        let Some(parent) = self.id() else { return };
        let el = self.element_of(frame);
        if let Some(el) = el
            && let Some(Some(doc)) = self.views.borrow().get(&el).copied()
            && let Some(mirror) = self.mirrors.borrow_mut().get_mut(&doc)
        {
            mirror.publish_root(page, doc, frame);
        }
        if page.config.sandbox_origin
            || page.config.sandbox_domain
            || page.config.sandbox_scripts
            || (page.storage_origin().is_none() && page.inherited_blank.is_none())
            || self.initial_windows.borrow().contains_key(&frame)
        {
            return;
        }
        let pending = self.commands.borrow().iter().any(|cmd| match cmd {
            FrameCommand::Open {
                frame: id,
                element,
                url,
                srcdoc: None,
                ..
            } => {
                *id == frame
                    && Some(*element) == el
                    && self.pending.borrow().contains(element)
                    && url.as_ref().is_none_or(is_initial_blank)
            }
            FrameCommand::OpenPopup { frame: id, url } => {
                *id == frame && el.is_none() && is_initial_blank(url)
            }
            _ => false,
        });
        if !pending {
            return;
        }
        if let Some(el) = el {
            let Ok(dom) = page.dom.try_borrow() else {
                return;
            };
            if !dom.contains(el)
                || !dom.is_connected(el)
                || !dom.is_html_element(el, "iframe")
                || dom.attr(el, "sandbox").is_some()
            {
                return;
            }
        }
        let tree = self.tree();
        let (count, depth) = {
            let Ok(tree) = tree.try_borrow() else { return };
            let creator = if el.is_some() {
                tree.parent_of(frame)
            } else {
                tree.opener_of(frame)
            };
            if creator != Some(parent)
                || !tree.may_read(page, frame)
                || !tree
                    .active_document(parent)
                    .is_some_and(|p| std::ptr::eq(&*p, page))
                || tree.active_document(frame).is_some()
            {
                return;
            }
            let mut depth = 0;
            let mut ancestor = frame;
            while let Some(owner) = tree.parent_of(ancestor) {
                depth += 1;
                ancestor = owner;
            }
            (tree.parents.len(), depth)
        };
        let Some(initial) = self
            .initial_factory
            .borrow()
            .as_ref()
            .and_then(|create| create(page, frame, el, count, depth))
        else {
            return;
        };
        if el.is_none_or(|el| self.child_of(el) == Some(frame)) {
            self.initial_windows.borrow_mut().insert(frame, initial);
        }
    }

    pub fn take_initial_window<T: 'static>(&self, frame: FrameId) -> Option<T> {
        self.initial_windows
            .borrow_mut()
            .remove(&frame)?
            .downcast::<T>()
            .ok()
            .map(|value| *value)
    }

    pub fn assign_cluster(&self, page: &PageState, headers: &[(String, String)]) {
        // The flags of a committed document replace the initial blank
        // document's restrictions. An element edit alone never relaxes them.
        let isolated = if let Some(frame) = self.id() {
            let tree = self.tree();
            let mut tree = tree.borrow_mut();
            if page.config.sandbox_domain {
                tree.restricted.insert(frame);
            } else {
                tree.restricted.remove(&frame);
            }
            if let Some(parent) = tree
                .parent_of(frame)
                .and_then(|id| tree.active_document(id))
            {
                self.ancestor_origins.replace(ancestor_list(
                    &tree,
                    &parent,
                    frame,
                    page.storage_origin(),
                ));
            }
            tree.commit_opener_policy(frame, page, headers)
        } else {
            false
        };
        let Some(origin) = page.storage_origin() else {
            self.origin_keyed.set(true);
            return;
        };
        let tree = self.tree();
        let mut tree = tree.borrow_mut();
        let mut secure = crate::window::is_secure(&page.url.borrow());
        let mut cursor = self.id().and_then(|id| tree.parent_of(id));
        while let Some(id) = cursor {
            secure &= tree
                .active_document(id)
                .is_some_and(|p| crate::window::is_secure(&p.url.borrow()));
            cursor = tree.parent_of(id);
        }
        let header = |key: &str| {
            let mut values = headers
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v.trim());
            let first = values.next()?;
            values.next().is_none().then_some(first)
        };
        let request = secure
            && (isolated
                || header("origin-agent-cluster").is_some_and(|v| {
                    v.split(';').next().is_some_and(|v| v.trim() == "?1") && !v.contains(',')
                }));
        let keyed = *tree
            .cluster_keys
            .entry(origin.to_owned())
            .or_insert(request);
        self.origin_keyed.set(keyed || (secure && isolated));
        let group = tree.group(self.id().unwrap_or(FrameId(0)));
        let key = if self.origin_keyed.get() {
            format!("origin:{origin}")
        } else if let Ok(url) = Url::parse(origin)
            && let Some(host) = url.host_str()
        {
            let site = if url.domain().is_some() {
                psl::domain_str(host).unwrap_or(host)
            } else {
                host
            };
            format!("site:{}://{site}", url.scheme())
        } else {
            format!("origin:{origin}")
        };
        let cluster = *tree
            .agent_clusters
            .entry((group, key))
            .or_insert(page.epoch);
        page.agent_cluster.set(cluster);
    }
    pub fn completely_loaded(&self) -> bool {
        self.loaded.get()
    }
    pub(crate) fn complete(&self) {
        self.loaded.set(true);
    }
    pub fn origin_keyed(&self) -> bool {
        self.origin_keyed.get()
    }
    pub(crate) fn domain_restricted(&self) -> bool {
        self.id()
            .is_none_or(|id| self.tree().borrow().restricted.contains(&id))
    }

    pub fn publish_realm<T: 'static>(&self, context: &Rc<RefCell<T>>) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static EPOCH: AtomicU64 = AtomicU64::new(1);
        let ctx: Rc<dyn std::any::Any> = context.clone();
        *self.realm.borrow_mut() =
            Some((EPOCH.fetch_add(1, Ordering::Relaxed), Rc::downgrade(&ctx)));
    }

    pub(crate) fn script_realm<T: 'static>(&self) -> Option<(u64, Rc<RefCell<T>>)> {
        let slot = self.realm.borrow();
        let (epoch, weak) = slot.as_ref()?;
        Some((*epoch, weak.upgrade()?.downcast::<RefCell<T>>().ok()?))
    }

    pub fn clear_view(&self, element: NodeId) {
        let view = self.views.borrow_mut().remove(&element);
        if let Some(Some(doc)) = view {
            let mut nested = Vec::new();
            self.view_children
                .borrow_mut()
                .retain(|&owner, (parent, id)| {
                    if *parent == doc {
                        nested.push((owner, *id));
                        false
                    } else {
                        true
                    }
                });
            for (owner, id) in nested {
                self.clear_view(owner);
                self.tree().borrow_mut().remove(id);
            }
            self.input.borrow_mut().remove(&doc);
            self.mirrors.borrow_mut().remove(&doc);
        }
        self.written.borrow_mut().remove(&element);
    }

    pub fn document_owner(&self, doc: NodeId) -> Option<NodeId> {
        self.views
            .borrow()
            .iter()
            .find_map(|(&el, &view)| (view == Some(doc)).then_some(el))
    }

    /// The embedder completed a navigation and checked the final origin.
    /// Keep object identity for a document opened by its owner.
    pub fn prepare_view(
        &self,
        element: NodeId,
        allowed: bool,
        initial_blank: bool,
    ) -> Option<NodeId> {
        if !allowed {
            self.clear_view(element);
            self.views.borrow_mut().insert(element, None);
            return None;
        }
        if self.written.borrow_mut().remove(&element) || initial_blank {
            return self.views.borrow().get(&element).copied().flatten();
        }
        self.clear_view(element);
        None
    }

    /// The parser owns documents reopened by the parent. They no longer
    /// present the previous realm's nodes, even before the next navigation.
    pub fn has_document_mirror(&self, doc: NodeId) -> bool {
        self.mirrors.borrow().contains_key(&doc)
    }

    pub fn register_mirror(
        &self,
        doc: NodeId,
        target: &catpaw_dom::Dom,
        source: &Rc<RefCell<catpaw_dom::Dom>>,
    ) {
        let dom = source.borrow();
        let nodes = dom
            .traverse(dom.document())
            .zip(target.traverse(doc))
            .collect();
        self.mirrors.borrow_mut().insert(
            doc,
            DocumentMirror {
                source: Rc::downgrade(source),
                version: dom.version(),
                root: target.child_elements(doc).next(),
                nodes,
            },
        );
    }

    /// Only reuse a view of the exact document the embedder just approved.
    pub fn viewing_source(&self, element: NodeId, source: &Rc<RefCell<catpaw_dom::Dom>>) -> bool {
        let Some(Some(doc)) = self.views.borrow().get(&element).copied() else {
            return false;
        };
        self.mirrors
            .borrow()
            .get(&doc)
            .is_some_and(|mirror| mirror.source.ptr_eq(&Rc::downgrade(source)))
    }

    pub fn register_view(&self, element: NodeId, doc: NodeId) {
        self.views.borrow_mut().insert(element, Some(doc));
    }

    /// Where the page sits: its own id, in `tree`.
    pub fn place(&self, id: FrameId, tree: Rc<RefCell<FrameTree>>) {
        self.id.set(Some(id));
        *self.tree.borrow_mut() = tree;
    }

    /// The tree the page is part of.
    pub fn tree(&self) -> Rc<RefCell<FrameTree>> {
        self.tree.borrow().clone()
    }

    pub fn id(&self) -> Option<FrameId> {
        self.id.get()
    }

    pub fn parent(&self) -> Option<FrameId> {
        self.id().and_then(|id| self.tree().borrow().parent_of(id))
    }

    /// The frame that opened this page as a popup.
    pub fn opener(&self) -> Option<FrameId> {
        self.id().and_then(|id| self.tree().borrow().opener_of(id))
    }

    /// Whether this page is a popup (`window.open()` made it).
    pub fn is_popup(&self) -> bool {
        self.id()
            .is_some_and(|id| self.tree().borrow().is_popup(id))
    }

    pub fn popup_features(&self) -> Option<Features> {
        self.tree().borrow().geometry.get(&self.id()?).copied()
    }

    pub fn window_name(&self) -> Option<String> {
        self.tree().borrow().names.get(&self.id()?).cloned()
    }

    /// Reconcile an opener's synchronous changes to the initial blank
    /// document before accepting the popup into the frame scheduler.
    pub fn adopt_popup_view(&self, owner: &PageState, id: FrameId, popup: &PageState) {
        let Some((_, doc)) = self.peer_documents.borrow().get(&id).copied() else {
            return;
        };
        if !is_initial_blank(&popup.url.borrow())
            || !self.tree().borrow().may_read(owner, id)
            || !self
                .tree()
                .borrow()
                .active_document(id)
                .is_some_and(|p| std::ptr::eq(&*p, popup))
        {
            return;
        }
        let source = owner.dom.borrow();
        if !source.contains(doc) {
            return;
        }
        // Preserve a realm modified through its own script when the
        // opener only inspected its empty view.
        let changed = source.descendants(doc).any(|n| {
            source.element(n).is_some_and(|el| !el.attrs.is_empty())
                || !(source.is_html_element(n, "html")
                    || source.is_html_element(n, "head")
                    || source.is_html_element(n, "body"))
        });
        if changed {
            sync_initial_document(&mut popup.dom.borrow_mut(), &source, doc);
        }
    }

    pub fn screen_origin(&self) -> (i32, i32) {
        self.id()
            .and_then(|id| {
                self.tree()
                    .borrow()
                    .geometry
                    .get(&id)
                    .map(|settings| settings.origin)
            })
            .unwrap_or_default()
    }

    pub fn bars_visible(&self) -> bool {
        let Some(id) = self.id() else {
            return true;
        };
        let tree = self.tree();
        let tree = tree.borrow();
        tree.contains(id)
            && !tree
                .geometry
                .get(&id)
                .is_some_and(|settings| settings.popup)
    }

    pub fn unloading(&self) -> bool {
        self.unloading.get()
    }

    pub fn hidden(&self) -> bool {
        self.hidden.get()
    }

    /// Whether the page closed itself.
    pub fn is_closing(&self) -> bool {
        self.closing.get()
    }

    pub fn top(&self) -> Option<FrameId> {
        self.id().map(|id| self.tree().borrow().top_of(id))
    }

    /// Forgets `element`'s frame (closed by the embedder, or pointed
    /// elsewhere).
    pub fn detach_child(&self, element: NodeId) -> Option<FrameId> {
        let frame = self.children.borrow_mut().remove(&element)?;
        self.initial_windows.borrow_mut().remove(&frame);
        self.lazy.borrow_mut().remove(&element);
        self.generations.borrow_mut().remove(&element);
        if self.proxies.borrow().contains_key(&frame)
            && let Some(Some(doc)) = self.views.borrow().get(&element)
        {
            self.detached_views.borrow_mut().insert(frame, *doc);
        }
        self.clear_view(element);
        self.tree().borrow_mut().remove(frame);
        Some(frame)
    }

    /// The `iframe` element of a child frame.
    pub fn element_of(&self, frame: FrameId) -> Option<NodeId> {
        self.children
            .borrow()
            .iter()
            .find(|(_, f)| **f == frame)
            .map(|(e, _)| *e)
            .or_else(|| {
                self.view_children
                    .borrow()
                    .iter()
                    .find_map(|(&owner, &(_, id))| (id == frame).then_some(owner))
            })
    }

    /// The frame of an `iframe` element, once opened.
    pub fn child_of(&self, element: NodeId) -> Option<FrameId> {
        self.children
            .borrow()
            .get(&element)
            .copied()
            .or_else(|| self.view_children.borrow().get(&element).map(|&(_, id)| id))
    }

    /// Resolve a cached WindowProxy without invoking user-defined traps.
    pub fn find_proxy(&self, mut matches: impl FnMut(ObjectId) -> bool) -> Option<FrameId> {
        self.proxies
            .borrow()
            .iter()
            .find_map(|(&frame, &id)| matches(id).then_some(frame))
    }

    pub fn child_count(&self) -> usize {
        self.children.borrow().len()
    }

    /// Child browsing contexts in tree order, including after insertBefore
    /// and moveBefore. The window object retains its own origin checks.
    pub fn named_child(&self, dom: &catpaw_dom::Dom, property: &str) -> Option<FrameId> {
        if self.child_count() == 0 {
            return None;
        }
        let index = property
            .parse::<usize>()
            .ok()
            .filter(|i| i.to_string() == property);
        let children = self.children.borrow();
        let mut entries = dom
            .descendants(dom.document())
            .filter_map(|n| children.get(&n).copied().map(|id| (n, id)));
        if let Some(index) = index {
            entries.nth(index).map(|(_, id)| id)
        } else {
            entries
                .find(|&(n, _)| dom.attr(n, "name") == Some(property))
                .map(|(_, id)| id)
        }
    }

    /// The child frames, with their elements.
    pub fn children(&self) -> Vec<(NodeId, FrameId)> {
        let mut children: Vec<(NodeId, FrameId)> = self
            .children
            .borrow()
            .iter()
            .map(|(e, f)| (*e, *f))
            .collect();
        children.sort_by_key(|(_, f)| *f);
        children
    }

    /// Whether a frame may be addressed from here: it is open, and it is
    /// this page's ancestor, descendant, or shares its top.
    fn is_open(&self, frame: FrameId) -> bool {
        let tree = self.tree();
        let tree = tree.borrow();
        tree.contains(frame)
            && !tree.closing.contains(&frame)
            && self.id().is_some_and(|me| tree.same_group(me, frame))
    }

    /// Takes the commands queued since the last call.
    pub fn take_commands(&self) -> Vec<FrameCommand> {
        self.attention.set(false);
        std::mem::take(&mut *self.commands.borrow_mut())
    }

    /// Whether the embedder has something to do for the page: the event
    /// loop hands over before it waits or moves the clock on.
    pub fn has_commands(&self) -> bool {
        self.attention.get() || !self.commands.borrow().is_empty()
    }

    /// Document readiness needs an embedder turn before a due timer can
    /// initiate another navigation. Ordinary commands can still be batched.
    pub(crate) fn needs_document_pump(&self) -> bool {
        self.attention.get()
    }

    /// Asks the embedder to look between runs of the event loop, as the
    /// commands do: for what reaches it by another way (a frame's
    /// document, delivered as a response).
    pub fn ask_embedder(&self) {
        self.attention.set(true);
    }

    pub fn navigate(&self, frame: FrameId, request: crate::page::NavigationRequest) {
        if self
            .id()
            .is_some_and(|me| self.tree().borrow().may_target(me, frame))
        {
            if let Some(element) = self.element_of(frame) {
                let was_lazy = self.lazy.borrow_mut().remove(&element).is_some();
                if request.method == "GET"
                    && let Some(FrameCommand::Open { url, initiator, .. }) = self
                        .waiting
                        .borrow_mut()
                        .iter_mut()
                        .find(|c| matches!(c,FrameCommand::Open{frame:id,..} if *id==frame))
                {
                    *url = Some(request.url);
                    *initiator = request.initiator;
                    return;
                }
                // A form POST needs its entire navigation request. Publish
                // the pending child before sending that request to it.
                if request.method != "GET" {
                    let mut waiting = self.waiting.borrow_mut();
                    if let Some(index) = waiting
                        .iter()
                        .position(|c| matches!(c,FrameCommand::Open{frame:id,..} if *id==frame))
                        && let Some(command) = waiting.remove(index)
                    {
                        self.fetching.borrow_mut().insert(element);
                        self.push(command);
                    }
                }
                let mut commands = self.commands.borrow_mut();
                let queued = commands
                    .iter()
                    .any(|c| matches!(c,FrameCommand::Open{frame:id,..} if *id==frame));
                if (was_lazy || queued) && request.method == "GET" {
                    commands.retain(|c| !matches!(c,FrameCommand::Open{frame:id,..} if *id==frame));
                    commands.push(FrameCommand::Open {
                        frame,
                        element,
                        url: Some(request.url),
                        srcdoc: None,
                        initiator: request.initiator,
                    });
                    return;
                }
            }
            self.push(FrameCommand::Navigate { frame, request });
        }
    }

    pub(crate) fn stop_navigation(&self) {
        self.before_unload_sent.set(false);
        self.push(FrameCommand::Stop);
    }

    fn cancel_waiting(&self, element: NodeId) {
        self.waiting
            .borrow_mut()
            .retain(|c| !matches!(c, FrameCommand::Open { element: el, .. } if *el == element));
    }

    fn start_waiting(&self) {
        // Keep requests in insertion order. Giving load handlers a turn
        // before admitting another navigation lets them release a context.
        const PARALLEL_LOADS: usize = 12;
        let mut fetching = self.fetching.borrow_mut();
        let mut waiting = self.waiting.borrow_mut();
        while fetching.len() < PARALLEL_LOADS {
            let Some(command) = waiting.pop_front() else {
                break;
            };
            if let FrameCommand::Open { element, .. } = &command {
                fetching.insert(*element);
            }
            self.push(command);
        }
    }

    fn push(&self, command: FrameCommand) {
        self.commands.borrow_mut().push(command);
    }
}

/// The remote window of a frame.
pub struct RemoteWindowObject {
    frame: FrameId,
}
platform_object!(RemoteWindowObject, CatPawRemoteWindow);

/// The remote window object for `frame`, made once per page.
pub(crate) fn remote_window(cx: &mut Cx<'_>, frame: FrameId) -> ObjectId {
    if let Some(id) = cx.page.frames.proxies.borrow().get(&frame) {
        return *id;
    }
    let id = cx.page.alloc(RemoteWindowObject { frame });
    // Kept for the page's life: frames come and go, their windows stay
    // comparable.
    cx.pin(id);
    cx.page.frames.proxies.borrow_mut().insert(frame, id);
    id
}

/// The window of `frame` as this page sees it.
pub fn window_of(cx: &mut Cx<'_>, frame: FrameId) -> WindowRef {
    if cx.page.frames.id() == Some(frame) {
        WindowRef::Local
    } else {
        WindowRef::Remote(remote_window(cx, frame))
    }
}

/// The frame a window stands for.
pub fn frame_of_window(page: &PageState, window: WindowRef) -> Option<FrameId> {
    match window {
        WindowRef::Local => page.frames.id(),
        WindowRef::Remote(id) => page.try_with::<RemoteWindowObject, _>(id, |w| w.frame),
    }
}

/// Whether `ancestor` is above `of` in the tree.
pub fn is_ancestor(page: &PageState, ancestor: FrameId, of: FrameId) -> bool {
    page.frames.tree().borrow().is_ancestor(ancestor, of)
}

/// `parent` as the page sees it: the parent frame's window, or its own
/// when it is the top.
pub(crate) fn parent_window(cx: &mut Cx<'_>) -> WindowRef {
    match cx.page.frames.parent() {
        Some(parent) => window_of(cx, parent),
        None => WindowRef::Local,
    }
}

/// `opener` as the page sees it: the window that opened it, for a popup.
pub(crate) fn opener_window(cx: &mut Cx<'_>) -> Option<WindowRef> {
    let opener = cx.page.frames.opener()?;
    Some(window_of(cx, opener))
}

pub fn context_name(cx: &Cx<'_>, window: WindowRef, value: Option<String>) -> Fallible<String> {
    let Some(frame) = frame_of_window(cx.page, window) else {
        return Ok(String::new());
    };
    let tree = cx.page.frames.tree();
    let mut tree = tree.borrow_mut();
    if !tree.may_read(cx.page, frame) {
        if !tree.contains(frame) {
            return Ok(String::new());
        }
        return Err(Exception::dom(
            "SecurityError",
            "This window's name is not accessible",
        ));
    }
    if let Some(value) = value {
        tree.names.insert(frame, value);
    }
    Ok(tree.names.get(&frame).cloned().unwrap_or_default())
}

pub fn remote_opener(cx: &mut Cx<'_>, id: ObjectId) -> Fallible<Option<WindowRef>> {
    let frame = frame_of(cx, id)?;
    let opener = cx.page.frames.tree().borrow().opener_of(frame);
    Ok(opener.map(|f| window_of(cx, f)))
}

pub(crate) fn disown(page: &PageState) {
    if let Some(me) = page.frames.id() {
        page.frames.tree().borrow_mut().disowned.insert(me);
    }
}

/// Forms, links and window.open resolve a name against the current
/// context before searching its children and related windows.
pub(crate) fn resolve_target(cx: &Cx<'_>, target: &str, noopener: bool) -> Option<FrameId> {
    let me = cx.page.frames.id()?;
    let tree = cx.page.frames.tree();
    let blank = target.is_empty() || target.eq_ignore_ascii_case("_blank");
    if target.eq_ignore_ascii_case("_self") {
        Some(me)
    } else if target.eq_ignore_ascii_case("_parent") {
        Some(cx.page.frames.parent().unwrap_or(me))
    } else if target.eq_ignore_ascii_case("_top") {
        cx.page.frames.top()
    } else if blank || noopener {
        None
    } else {
        let tree = tree.borrow();
        if tree.names.get(&me).is_some_and(|s| s == target) {
            Some(me)
        } else {
            let dom = cx.dom();
            let direct = dom
                .descendants(dom.document())
                .filter_map(|el| cx.page.frames.child_of(el))
                .find(|id| tree.names.get(id).is_some_and(|s| s == target));
            direct.or_else(|| {
                tree.names
                    .iter()
                    .filter(|(id, name)| {
                        name.as_str() == target
                            && !tree.disowned.contains(id)
                            && tree.may_target(me, **id)
                    })
                    .map(|(id, _)| *id)
                    .min()
            })
        }
    }
}

/// Resolve special targets and reusable names before allocating a popup.
/// Name matching is case-sensitive except for the reserved keywords.
pub(crate) fn open_popup(
    cx: &mut Cx<'_>,
    url: Option<Url>,
    target: &str,
    features: &str,
) -> Option<WindowRef> {
    open_link(cx, url, target, features, None)
}

pub(crate) fn open_link(
    cx: &mut Cx<'_>,
    url: Option<Url>,
    target: &str,
    features: &str,
    link: Option<NodeId>,
) -> Option<WindowRef> {
    let me = cx.page.frames.id()?;
    let tree = cx.page.frames.tree();
    let mut settings = Features::parse(features, cx.page.viewport_size());
    let noreferrer = settings.noreferrer;
    let initiator = if noreferrer {
        crate::NavigationReferrer::new(None)
    } else {
        crate::NavigationReferrer::from_document(cx.page, link)
    };
    let noopener = settings.noopener || tree.borrow().force_noopener(me, cx.page);
    let selected = resolve_target(cx, target, noopener);
    if let Some(id) = selected {
        if let Some(url) = url {
            if id == me {
                crate::window::navigate_from(cx, url, false, link);
            } else if tree.borrow().may_target(me, id) {
                if url.scheme() != "javascript" {
                    crate::forms::supersede(cx.page, id, &url);
                }
                cx.page.frames.navigate(
                    id,
                    crate::NavigationRequest {
                        initiator: Some(Box::new(initiator)),
                        ..crate::NavigationRequest::get(url, false)
                    },
                );
            } else {
                return None;
            }
        }
        return Some(window_of(cx, id));
    }
    if cx.page.frames.unloading()
        || cx.page.config.block_popups
        || tree.borrow().restricted.contains(&me)
        || tree.borrow().parents.len() >= 32
    {
        return None;
    }
    let activated = cx.page.consume_user_activation();
    if !activated && !cx.page.config.script_popups {
        return None;
    }
    let url = url.unwrap_or_else(|| Url::parse("about:blank").expect("constant URL"));
    let frame = {
        let mut tree = tree.borrow_mut();
        let frame = tree.allocate_popup(me);
        settings.user_gesture = activated;
        tree.geometry.insert(frame, settings);
        if !target.is_empty() && !target.eq_ignore_ascii_case("_blank") && !noopener {
            tree.names.insert(frame, target.to_owned());
        }
        if noopener {
            tree.switch_group(frame);
        }
        tree.frame_policy.insert(frame, initiator.policy());
        if noreferrer {
            tree.no_referrer.insert(frame);
        }
        frame
    };
    cx.page.frames.push(FrameCommand::OpenPopup { frame, url });
    (!noopener).then(|| window_of(cx, frame))
}

/// A normal headless navigation continues without displaying a dialog.
pub fn before_unload(cx: &mut Cx<'_>) {
    let _ = request_unload(cx);
}

/// Report a requested confirmation to the embedding controller. Script
/// cannot display a confirmation without prior sticky user activation.
pub fn request_unload(cx: &mut Cx<'_>) -> bool {
    if cx.page.frames.unloading() || cx.page.frames.before_unload_sent.replace(true) {
        return false;
    }
    cx.page.frames.unloading.set(true);
    let event = events::create_event(cx.page, "beforeunload", false, true);
    cx.pin(event);
    let canceled = !events::dispatch(cx, EventTargetRef::Window, event);
    let text=cx.page.try_with(event,|e:&mut events::Event|matches!(&e.data,events::EventData::BeforeUnload(s) if !s.is_empty())).unwrap_or_default();
    cx.unpin(event);
    cx.page.frames.unloading.set(false);
    cx.page.sticky_activation.get() && (canceled || text)
}

pub fn cancel_unload(page: &PageState) {
    page.frames.before_unload_sent.set(false);
}

/// This engine discards outgoing realms and does not use a back-forward
/// cache. Both page transition events therefore report persisted=false.
pub fn unload(cx: &mut Cx<'_>) {
    if cx.page.frames.unloading.replace(true) {
        return;
    }
    events::fire(cx, EventTargetRef::Window, "pagehide", false, false);
    cx.page.frames.hidden.set(true);
    let doc = cx.dom().document();
    events::fire(
        cx,
        EventTargetRef::Node(doc),
        "visibilitychange",
        true,
        false,
    );
    events::fire(cx, EventTargetRef::Window, "unload", false, false);
}

/// `window.close()`: a popup goes away; other pages ignore it, as
/// browsers do for windows script did not open.
pub(crate) fn close_self(page: &PageState) {
    if !page.frames.is_popup() || page.frames.closing.replace(true) {
        return;
    }
    if let Some(me) = page.frames.id() {
        page.frames.tree().borrow_mut().closing.insert(me);
        // Keep the document alive through the close lifecycle so its
        // final messages precede the close command in the same queue.
        event_loop::queue_task(page, "close auxiliary window", move |cx| {
            before_unload(cx);
            unload(cx);
            cx.page.frames.push(FrameCommand::Close { frame: me });
        });
    }
}

pub(crate) fn top_window(cx: &mut Cx<'_>) -> WindowRef {
    match cx.page.frames.top() {
        Some(top) => window_of(cx, top),
        None => WindowRef::Local,
    }
}

/// The origin a page's messages carry.
pub fn origin_of(url: &Url) -> String {
    let origin = url.origin();
    if origin.is_tuple() {
        origin.ascii_serialization()
    } else {
        "null".to_string()
    }
}

/// Whether a message aimed at `target_origin` may be delivered to a page
/// of `origin` (serialized, see [`origin_of`]). `/` means the sender's own
/// origin, which the caller resolves.
pub fn origin_allows(target_origin: &str, origin: &str) -> bool {
    match target_origin {
        "*" => true,
        other => Url::parse(other)
            .map(|t| origin_of(&t) == origin)
            .unwrap_or(false),
    }
}

// --------------------------------------------------------------- messages

/// Dispatches a trusted `message` event at `target`, `data` parsed in
/// this realm.
pub(crate) fn dispatch_message(
    cx: &mut Cx<'_>,
    target: EventTargetRef,
    data: MessageData,
    origin: String,
    source: Option<WindowRef>,
) {
    let mut ports = Vec::new();
    let (kind, data) = match data {
        MessageData::Local(v, list) => {
            ports = list;
            for &id in &ports {
                cx.pin(id);
            }
            ("message", v)
        }
        MessageData::Value(v) => ("message", v),
        MessageData::Packet(packet, transferred, visible) => {
            ports = transferred
                .into_iter()
                .map(|port| crate::channels::receive(cx, port))
                .collect();
            match cx.script.decode_message(packet, &ports) {
                Ok(v) => {
                    ports.truncate(visible);
                    ("message", v)
                }
                Err(_) => {
                    for id in ports.drain(..) {
                        crate::channels::close_port(cx, id);
                    }
                    ("messageerror", Value::Null)
                }
            }
        }
    };
    let mut event = Event::new(kind, false, false, cx.page.clock.peek());
    event.iface = InterfaceId::MessageEvent;
    event.trusted = true;
    event.data = EventData::Message {
        data,
        origin,
        last_event_id: String::new(),
        source: source.map(web::WindowProxyOrMessagePort::WindowProxy),
        ports,
    };
    let event = cx.page.alloc(event);
    cx.pin(event);
    events::dispatch(cx, target, event);
    cx.unpin(event);
}

/// Queues a `message` event on the window: `data` from a frame at
/// `origin`, `source` being that frame's window as this page sees it.
pub fn deliver_message(
    page: &PageState,
    data: MessageData,
    origin: String,
    source: Option<FrameId>,
) {
    event_loop::queue_task(page, "message", move |cx| {
        let source = source.map(|frame| window_of(cx, frame));
        dispatch_message(cx, EventTargetRef::Window, data, origin, source);
    });
}

/// `data` as it crosses to another realm.
pub(crate) fn portable(
    cx: &mut Cx<'_>,
    data: &Value,
    transfer: Vec<Value>,
) -> Fallible<MessageData> {
    if transfer.is_empty()
        && matches!(
            data,
            Value::Undefined | Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_)
        )
    {
        return Ok(MessageData::Value(data.clone()));
    }
    // Native EventTarget subclasses, including OffscreenCanvas, can
    // also have ObjectIds. Only message ports belong in MessageEvent.ports.
    // The script host validates the complete list again before transfer.
    let mut ports: Vec<_> = transfer
        .iter()
        .filter_map(|v| match v {
            Value::Object(id) if crate::channels::transferable(cx.page, *id) => Some(*id),
            _ => None,
        })
        .collect();
    let visible = ports.len();
    let (packet, hidden) = cx.script.encode_message(data, transfer)?;
    ports.extend(hidden);
    let ports = ports
        .into_iter()
        .map(|id| crate::channels::release(cx, id))
        .collect::<Fallible<_>>()?;
    Ok(MessageData::Packet(packet, ports, visible))
}

/// The sender's own origin stands in for `/`.
fn resolve_target_origin(page: &PageState, target_origin: String) -> String {
    if target_origin == "/" {
        origin_of(&page.url.borrow())
    } else {
        target_origin
    }
}

/// Parse the destination before transferring any of the sender's objects.
pub fn checked_target_origin(page: &PageState, target_origin: String) -> Fallible<String> {
    let target_origin = resolve_target_origin(page, target_origin);
    if target_origin != "*" && Url::parse(&target_origin).is_err() {
        return Err(Exception::dom(
            "SyntaxError",
            format!("Invalid target origin '{target_origin}' in a call to 'postMessage'"),
        ));
    }
    Ok(target_origin)
}

/// Enqueue a message already structured-cloned in this realm. Inter-frame
/// messages still travel through the embedder and cannot share JS handles.
pub fn post_local_cloned(page: &PageState, target_origin: &str, data: Value, ports: Vec<ObjectId>) {
    let origin = origin_of(&page.url.borrow());
    if origin_allows(target_origin, &origin) {
        deliver_message(
            page,
            MessageData::Local(data, ports),
            origin,
            page.frames.id(),
        );
    }
}

/// `postMessage` to the window of `frame`, this page's own included.
pub(crate) fn post_to_frame(
    cx: &mut Cx<'_>,
    frame: Option<FrameId>,
    data: Value,
    target_origin: String,
    transfer: Vec<Value>,
) -> Fallible<()> {
    let target_origin = checked_target_origin(cx.page, target_origin)?;
    let me = cx.page.frames.id();
    if frame.is_none() || frame == me {
        let url = cx.page.url.borrow().clone();
        if !origin_allows(&target_origin, &origin_of(&url)) {
            return Ok(());
        }
        let (data, ports) = cx.script.clone_with_transfer(&data, transfer)?;
        deliver_message(
            cx.page,
            MessageData::Local(data, ports),
            origin_of(&url),
            me,
        );
        return Ok(());
    }
    if frame.is_some_and(|target| !cx.page.frames.is_open(target)) {
        return Ok(());
    }
    let data = portable(cx, &data, transfer)?;
    cx.page.frames.push(FrameCommand::PostMessage {
        to: frame.unwrap_or(FrameId(0)),
        data,
        target_origin,
    });
    Ok(())
}

// ------------------------------------------------------------------ hooks

/// An `iframe` was inserted into the document, or its `src`/`srcdoc`
/// changed: its frame is (re)opened.
pub(crate) fn iframe_changed(page: &PageState, el: NodeId) {
    let (url, srcdoc) = {
        let dom = page.dom.borrow();
        if !dom.contains(el) || !is_frame_element(&dom, el) || !dom.is_connected(el) {
            return;
        }
        if dom.is_html_element(el, "object") || dom.is_html_element(el, "embed") {
            // Image-valued embeds share the decoder and load blockers with
            // img. Supersede a previous representation on data/type changes.
            if image_embed(&dom, el).is_some() {
                drop(dom);
                if page.frames.child_of(el).is_some() {
                    subtree_removed(page, el);
                }
                crate::canvas::load_image(page, el);
                return;
            }
            crate::canvas::discard_image(page, el);
            if !page.config.load_document_embeds || !document_embed(&dom, el) {
                drop(dom);
                if page.frames.child_of(el).is_some() {
                    subtree_removed(page, el);
                }
                return;
            }
        }
        if document_embed(&dom, el) {
            if dom.ancestors(el).any(|p| {
                dom.is_html_element(p, "video")
                    || dom.is_html_element(p, "audio")
                    || page.frames.child_of(p).is_some()
            }) {
                return;
            }
            if !crate::stylesheets::with_styles(page, |engine, dom| {
                std::iter::once(el)
                    .chain(dom.ancestors(el))
                    .filter(|&n| dom.is_element(n))
                    .all(|n| {
                        engine
                            .primary_style(n)
                            .is_some_and(|style| !style.get_box().display.is_none())
                    })
            }) {
                page.frames.hidden_embeds.borrow_mut().insert(el);
                return;
            }
            page.frames.hidden_embeds.borrow_mut().remove(&el);
        }
        let srcdoc = dom
            .attr(el, "srcdoc")
            .filter(|_| dom.is_html_element(el, "iframe"))
            .map(str::to_string);
        let url = dom
            .attr(
                el,
                if dom.is_html_element(el, "object") {
                    "data"
                } else {
                    "src"
                },
            )
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|src| page.resolve_document_url(src));
        (url, srcdoc)
    };
    let Some(me) = page.frames.id() else {
        // Not placed in a tree: the embedder keeps no frames.
        return;
    };
    open_child(page, me, el, url, srcdoc);
}

fn open_child(page: &PageState, me: FrameId, el: NodeId, url: Option<Url>, srcdoc: Option<String>) {
    let tree = page.frames.tree();
    let frame = if let Some(frame) = page.frames.child_of(el) {
        // Navigation keeps the WindowProxy. Only removal destroys it.
        frame
    } else {
        let mut tree = tree.borrow_mut();
        let id = tree.allocate(me);
        if let Some(name) = page.dom.borrow().attr(el, "name") {
            tree.names.insert(id, name.into());
        }
        page.frames.children.borrow_mut().insert(el, id);
        id
    };
    let deferred = {
        let dom = page.dom.borrow();
        let mut tree = tree.borrow_mut();
        // Capture the attribute at the start of each navigation. Changes
        // while loading must not relax this document's policy.
        let policy = if dom.is_html_element(el, "iframe") {
            dom.attr(el, "referrerpolicy")
                .and_then(|v| crate::referrer::from_token(&v.to_ascii_lowercase()))
        } else {
            None
        };
        tree.frame_policy.insert(
            frame,
            policy
                .or(page.scripts.document_policy.get())
                .unwrap_or(web::ReferrerPolicy::Empty),
        );
        if tree.active_document(frame).is_none()
            && (tree.restricted.contains(&me) || dom.attr(el, "sandbox").is_some())
        {
            tree.restricted.insert(frame);
        }
        !page.config.sandbox_scripts
            && (url.is_some() || srcdoc.is_some())
            && dom
                .attr(el, "loading")
                .is_some_and(|s| s.eq_ignore_ascii_case("lazy"))
    };
    *page.frames.generations.borrow_mut().entry(el).or_default() += 1;
    // A replacement navigation invalidates the uncommitted initial realm.
    page.frames.initial_windows.borrow_mut().remove(&frame);
    // Only the final change made before the next host turn starts a load.
    page.frames.commands.borrow_mut().retain(|c| {
        !matches!(c,
        FrameCommand::Open{frame:id,..}|FrameCommand::Navigate{frame:id,..} if *id==frame)
    });
    if page.frames.pending.borrow().contains(&el) {
        page.frames.cancel_waiting(el);
    }
    if deferred {
        page.frames.lazy.borrow_mut().insert(el, (url, srcdoc));
        settle_pending(page, el);
        return;
    }
    page.frames.lazy.borrow_mut().remove(&el);
    if page.frames.pending.borrow_mut().insert(el) {
        crate::scripting::block_load(page);
    }
    let network = srcdoc.is_none()
        && url
            .as_ref()
            .is_some_and(|u| matches!(u.scheme(), "http" | "https"));
    let command = FrameCommand::Open {
        frame,
        element: el,
        url,
        srcdoc,
        initiator: None,
    };
    if network && !page.frames.fetching.borrow().contains(&el) {
        page.frames.waiting.borrow_mut().push_back(command);
        page.frames.start_waiting();
    } else {
        page.frames.push(command);
    }
}

/// Check after runnable document tasks, so style, visibility and scroll
/// changes are observed together without keeping the load event pending.
pub(crate) fn resume_lazy(page: &PageState) {
    // Hidden resources neither delay load nor start a fetch. When they
    // become rendered, re-evaluate the current URL and all ancestor checks.
    if !page.frames.hidden_embeds.borrow().is_empty() {
        let hidden = page.frames.hidden_embeds.take();
        for el in hidden {
            iframe_changed(page, el);
        }
    }
    if page.frames.lazy.borrow().is_empty() {
        return;
    }
    let mut entries: Vec<_> = page
        .frames
        .lazy
        .borrow()
        .keys()
        .filter_map(|&el| page.frames.child_of(el).map(|id| (id, el)))
        .collect();
    entries.sort_by_key(|&(id, _)| id);
    for (frame, el) in entries {
        let eager = {
            let dom = page.dom.borrow();
            if !dom.contains(el) || !dom.is_connected(el) {
                continue;
            }
            !dom.attr(el, "loading")
                .is_some_and(|s| s.eq_ignore_ascii_case("lazy"))
        };
        if !eager && !crate::intersection_observer::near_viewport(page, el) {
            continue;
        }
        let Some((url, srcdoc)) = page.frames.lazy.borrow_mut().remove(&el) else {
            continue;
        };
        page.frames.push(FrameCommand::Open {
            frame,
            element: el,
            url,
            srcdoc,
            initiator: None,
        });
    }
}

/// Copy a readable child tree without serializing and reparsing HTML. Apart
/// from losing doctypes and template contents, a second parse can turn text
/// nodes containing markup into additional elements. No arena handles,
/// custom element registrations or executable scripts cross realms.
pub fn import_document(page: &PageState, source: &catpaw_dom::Dom, url: Url) -> NodeId {
    let root = source.document();
    let data = source.document_data_of(root).cloned().unwrap_or_default();
    let mut target = page.dom.borrow_mut();
    let doc = target.create_document(catpaw_dom::DocumentData {
        url: Some(url),
        ..data
    });
    copy_contents(&mut target, doc, source, root, None);
    doc
}

/// Import a detached element from a readable frame (for example, a deep
/// clone of its document element). Never adopt an arena handle, listener
/// or script execution state belonging to the other page.
pub fn import_detached_element(
    page: &PageState,
    document: NodeId,
    source: &PageState,
    node: NodeId,
) -> Option<NodeId> {
    let frame = source.frames.id()?;
    let tree = page.frames.tree();
    let tree = tree.try_borrow().ok()?;
    if !tree.may_read(page, frame)
        || !tree
            .active_document(frame)
            .is_some_and(|p| std::ptr::eq(&*p, source))
    {
        return None;
    }
    let dom = source.dom.try_borrow().ok()?;
    if !dom.contains(node) || dom.parent(node).is_some() {
        return None;
    }
    let element = dom.element(node)?;
    let mut target = page.dom.try_borrow_mut().ok()?;
    let copy = target.create_element(element.name.clone(), element.attrs.to_vec());
    if element.is_html() && &*element.name.local == "script" {
        target.set_script_already_started(copy, true);
    }
    copy_contents(&mut target, copy, &dom, node, None);
    target.adopt_subtree(copy, document);
    Some(copy)
}

/// When the initial blank document is activated, the embedding realm can
/// already have changed it synchronously. Adopt an inert structural copy
/// without reparsing or executing embedded source.
pub fn sync_initial_document(target: &mut catpaw_dom::Dom, source: &catpaw_dom::Dom, root: NodeId) {
    let doc = target.document();
    while let Some(child) = target.first_child(doc) {
        target.detach(child);
    }
    copy_contents(target, doc, source, root, None);
}

pub(crate) fn copy_contents(
    target: &mut catpaw_dom::Dom,
    doc: NodeId,
    source: &catpaw_dom::Dom,
    root: NodeId,
    selected: Option<NodeId>,
) -> Option<NodeId> {
    let mut matched = None;
    use catpaw_dom::{ElementData, FragmentKind, NodeKind};
    let mut stack = vec![(root, doc)];
    while let Some((from, to)) = stack.pop() {
        for child in source.children(from) {
            let node = match source.kind(child) {
                NodeKind::Element(el) => {
                    let mut cloned = ElementData::new(el.name.clone(), el.attrs.to_vec());
                    cloned.mathml_annotation_xml_integration_point =
                        el.mathml_annotation_xml_integration_point;
                    let node = target.create(NodeKind::Element(cloned));
                    if let Some(contents) = el.template_contents {
                        let fragment =
                            target.create_fragment(FragmentKind::TemplateContents { host: node });
                        if let Some(new) = target.element_mut(node) {
                            new.template_contents = Some(fragment);
                        }
                        stack.push((contents, fragment));
                    }
                    if el.is_html() && &*el.name.local == "script" {
                        target.set_script_already_started(node, true);
                    }
                    stack.push((child, node));
                    node
                }
                NodeKind::Document(_) | NodeKind::DocumentFragment(_) => continue,
                NodeKind::Text(text) if source.node(child).cdata => {
                    target.create_cdata(text.clone())
                }
                other => target.create(other.clone()),
            };
            if Some(child) == selected {
                matched = Some(node);
            }
            target.append_child(to, node);
        }
    }
    target.adopt_subtree(doc, doc);
    matched
}

/// Resolve the same-origin child document. The initial empty document is
/// available synchronously, before the embedder has run its first task.
/// Only the origin-checked, active source may update this view. Never
/// transfer script objects or execute scripts while reflecting mutations.
struct DocumentMirror {
    root: Option<NodeId>,
    source: std::rc::Weak<RefCell<catpaw_dom::Dom>>,
    version: u64,
    nodes: HashMap<NodeId, NodeId>,
}

impl DocumentMirror {
    // A replacement document element installed by the embedding document
    // must be visible before the next call into the child. Only copy inert
    // nodes and never follow a stale mirror across navigation.
    fn publish_root(&mut self, page: &PageState, doc: NodeId, frame: FrameId) {
        let Ok(view) = page.dom.try_borrow() else {
            return;
        };
        if !view.contains(doc) {
            return;
        }
        let Some(root) = view.child_elements(doc).next() else {
            return;
        };
        if self.root == Some(root) {
            return;
        }
        let tree = page.frames.tree();
        let tree = tree.borrow();
        if !tree.may_read(page, frame) {
            return;
        }
        let Some(peer) = tree.active_document(frame) else {
            return;
        };
        if !self.source.ptr_eq(&Rc::downgrade(&peer.dom)) {
            return;
        }
        let Ok(mut active) = peer.dom.try_borrow_mut() else {
            return;
        };
        if active.version() != self.version {
            return;
        }
        sync_initial_document(&mut active, &view, doc);
        self.nodes = active
            .traverse(active.document())
            .zip(view.traverse(doc))
            .collect();
        self.root = Some(root);
        self.version = active.version();
    }

    fn refresh(&mut self, page: &PageState, doc: NodeId, active: &PageState) {
        use catpaw_dom::{Change, ElementData, NodeKind};
        if !self.source.ptr_eq(&Rc::downgrade(&active.dom)) {
            return;
        }
        let Ok(source) = active.dom.try_borrow() else {
            return;
        };
        if self.version == source.version() {
            return;
        }
        let Ok(mut target) = page.dom.try_borrow_mut() else {
            return;
        };
        if !target.contains(doc) {
            return;
        }
        let mut moved = HashSet::new();
        let mut changed = HashSet::new();
        let journal = source.changes_since(self.version);
        for change in journal.unwrap_or_default() {
            match *change {
                Change::Inserted { node, .. }
                | Change::Removed { node, .. }
                | Change::Moved { node, .. }
                | Change::Freed(node) => {
                    moved.insert(node);
                }
                Change::Data(node) => {
                    changed.insert(node);
                }
            }
        }
        self.version = source.version();
        let root = source.document();
        // Never modify an adopted copy after it has left the view. Nodes
        // removed by the child remain valid for any retained JS wrappers.
        if !moved.is_empty() || journal.is_none() {
            self.nodes.retain(|&original, local| {
                if original == root {
                    return true;
                }
                if !target.contains(*local) || target.owner_document(*local) != doc {
                    return false;
                }
                if (journal.is_none() || moved.contains(&original))
                    && (!source.contains(original) || source.root_of(original) != root)
                {
                    if target.root_of(*local) == doc {
                        target.detach(*local);
                    }
                    return false;
                }
                source.contains(original)
            });
        }
        // Preorder ensures an inserted subtree's parent is known first.
        for original in source.descendants(root) {
            let existing = self.nodes.get(&original).copied();
            let Some(parent) = source
                .parent(original)
                .and_then(|n| self.nodes.get(&n))
                .copied()
            else {
                continue;
            };
            if !target.contains(parent) || target.root_of(parent) != doc {
                continue;
            }
            let local = if let Some(node) = existing {
                if !target.contains(node)
                    || target.owner_document(node) != doc
                    || target.root_of(node) != doc
                {
                    continue;
                }
                if journal.is_none() || changed.contains(&original) {
                    match source.kind(original) {
                        NodeKind::Element(el) => {
                            if let Some(copy) = target.element_mut(node) {
                                copy.attrs.clone_from(&el.attrs);
                            }
                        }
                        NodeKind::Text(_) | NodeKind::Comment(_) => {
                            target.node_mut(node).kind = source.kind(original).clone()
                        }
                        _ => {}
                    }
                }
                node
            } else {
                let node = match source.kind(original) {
                    NodeKind::Element(el) => {
                        let copy = ElementData::new(el.name.clone(), el.attrs.to_vec());
                        let node = target.create(NodeKind::Element(copy));
                        if el.is_html() && &*el.name.local == "script" {
                            target.set_script_already_started(node, true);
                        }
                        node
                    }
                    NodeKind::Document(_) | NodeKind::DocumentFragment(_) => continue,
                    NodeKind::Text(text) if source.node(original).cdata => {
                        target.create_cdata(text.clone())
                    }
                    kind => target.create(kind.clone()),
                };
                target.adopt_subtree(node, doc);
                self.nodes.insert(original, node);
                node
            };
            if existing.is_none() || journal.is_none() || moved.contains(&original) {
                let before = match source
                    .prev_sibling(original)
                    .and_then(|n| self.nodes.get(&n))
                    .copied()
                {
                    Some(prev) if target.contains(prev) && target.parent(prev) == Some(parent) => {
                        target.next_sibling(prev)
                    }
                    Some(_) => None,
                    None => target.first_child(parent),
                };
                if before != Some(local)
                    && parent != local
                    && (existing.is_none() || !target.ancestors(parent).any(|n| n == local))
                {
                    target.insert_before(parent, local, before);
                }
            }
        }
        self.root = target.child_elements(doc).next();
    }
}

/// The parent can adopt a script or one of its ancestors while the
/// source parser is suspended. Only look in the current same-origin
/// view and compare owner documents, not connectivity.
pub(crate) fn script_adopted_from_view(page: &PageState, script: NodeId) -> bool {
    let (Some(id), Some(parent)) = (page.frames.id(), page.frames.parent()) else {
        return false;
    };
    let tree = page.frames.tree();
    let Some(parent) = tree.borrow().active_document(parent) else {
        return false;
    };
    let Some(element) = parent.frames.element_of(id) else {
        return false;
    };
    let Some(Some(doc)) = parent.frames.views.borrow().get(&element).copied() else {
        return false;
    };
    let mirrors = parent.frames.mirrors.borrow();
    let Some(mirror) = mirrors.get(&doc) else {
        return false;
    };
    if !mirror.source.ptr_eq(&Rc::downgrade(&page.dom)) || !tree.borrow().may_read(&parent, id) {
        return false;
    }
    let Some(&node) = mirror.nodes.get(&script) else {
        return false;
    };
    parent
        .dom
        .try_borrow()
        .is_ok_and(|dom| dom.contains(node) && dom.owner_document(node) != doc)
}

/// Compare the live documents rather than stale copies when both arguments
/// are frame views. An old view must never resolve to a successor document.
pub fn equal_views(page: &PageState, left: NodeId, right: NodeId) -> Option<bool> {
    let frames = &page.frames;
    let tree = frames.tree();
    let tree = tree.try_borrow().ok()?;
    let source = |doc| {
        let element = frames.document_owner(doc)?;
        let id = frames.child_of(element)?;
        let peer = tree.active_document(id)?;
        (tree.may_read(page, id) && frames.viewing_source(element, &peer.dom)).then_some(peer)
    };
    let a = source(left)?;
    let b = source(right)?;
    let a = a.dom.try_borrow().ok()?;
    let b = b.dom.try_borrow().ok()?;
    Some(crate::nodes_equal(&a, a.document(), &b, b.document()))
}

/// Refresh a view after parsing resumes without replacing its nodes.
pub fn refresh_presented(page: &PageState, element: NodeId) {
    let _ = child_document(page, element);
}

pub(crate) fn refresh_query(page: &PageState, node: NodeId) {
    if page.frames.mirrors.borrow().is_empty() {
        return;
    }
    let owner = page.dom.borrow().owner_document(node);
    if let Some(element) = page.frames.document_owner(owner) {
        child_document(page, element);
    }
}

// A document view has a different root in this arena. Only expose the
// inherited initial blank of a frame in a live, same-origin view. A
// detached document, a sandbox, or an active peer owns no such local view.
fn child_frame(page: &PageState, element: NodeId) -> Option<FrameId> {
    let frames = &page.frames;
    if let Some(id) = frames.children.borrow().get(&element) {
        return Some(*id);
    }
    let dom = page.dom.borrow();
    if !dom.contains(element)
        || !(dom.is_html_element(element, "frame") || dom.is_html_element(element, "iframe"))
        || dom.attr(element, "sandbox").is_some()
    {
        return None;
    }
    let doc = dom.shadow_including_root(element);
    let owner = frames.document_owner(doc)?;
    let parent = frames.children.borrow().get(&owner).copied()?;
    if !dom.is_connected(owner) || frames.has_document_mirror(doc) {
        return None;
    }
    let tree = frames.tree();
    let mut tree = tree.borrow_mut();
    if !tree.may_read(page, parent) || tree.active_document(parent).is_some() {
        return None;
    }
    let mut children = frames.view_children.borrow_mut();
    if let Some(&(root, id)) = children.get(&element) {
        return (root == doc).then_some(id);
    }
    if tree.parents.len() >= 32 {
        return None;
    }
    let id = tree.allocate(parent);
    children.insert(element, (doc, id));
    Some(id)
}

pub(crate) fn child_document(page: &PageState, element: NodeId) -> Option<NodeId> {
    let frames = &page.frames;
    let frame = child_frame(page, element)?;
    {
        let dom = page.dom.borrow();
        if !dom.contains(element)
            || (!dom.is_connected(element) && !frames.view_children.borrow().contains_key(&element))
            || dom.attr(element, "sandbox").is_some_and(|value| {
                !value
                    .split_ascii_whitespace()
                    .any(|t| t.eq_ignore_ascii_case("allow-same-origin"))
            })
        {
            return None;
        }
    }
    let tree = frames.tree();
    let peer = tree.borrow().active_document(frame);
    if let Some(peer) = peer.as_ref()
        && (peer.config.sandbox_origin
            || peer.frames.domain.borrow().is_some()
            || frames.domain.borrow().is_some())
        && !tree.borrow().may_read(page, frame)
    {
        return None;
    }
    let view = frames.views.borrow().get(&element).copied();
    if let Some(doc) = view {
        if let Some(doc) = doc {
            if let Some(peer) = peer.as_ref()
                && tree.borrow().may_read(page, frame)
                && let Some(mirror) = frames.mirrors.borrow_mut().get_mut(&doc)
            {
                mirror.refresh(page, doc, peer);
            }
            return Some(doc);
        }
        if !tree.borrow().may_read(page, frame) || frames.domain.borrow().is_none() {
            return None;
        }
        let active = peer?;
        let source = active.dom.try_borrow().ok()?;
        let imported = import_document(page, &source, active.url.borrow().clone());
        frames.register_view(element, imported);
        return Some(imported);
    }
    let about_base = Some(page.base_url());
    let doc = page
        .dom
        .borrow_mut()
        .create_document(catpaw_dom::DocumentData {
            url: Url::parse("about:blank").ok(),
            about_base,
            ..Default::default()
        });
    catpaw_dom::parse_document_into(&page.dom, doc, "", &Default::default());
    frames.register_view(element, doc);
    Some(doc)
}

pub fn checked_document(cx: &Cx<'_>, window: ObjectId) -> Fallible<Option<NodeId>> {
    let frame = frame_of(cx, window)?;
    if let Some(&doc) = cx.page.frames.detached_views.borrow().get(&frame) {
        return Ok(Some(doc));
    }
    let tree = cx.page.frames.tree();
    if tree
        .borrow()
        .active_document(frame)
        .is_some_and(|p| matches!(p.url.borrow().scheme(), "http" | "https" | "blob"))
        && !tree.borrow().may_read(cx.page, frame)
    {
        return Err(Exception::security("Cross-origin documents cannot be read"));
    }
    window_document(cx, window)
}

pub(crate) fn embedding_element(cx: &mut Cx<'_>) -> Fallible<Option<NodeId>> {
    let Some(parent) = cx.page.frames.parent() else {
        return Ok(None);
    };
    let Some(me) = cx.page.frames.id() else {
        return Ok(None);
    };
    let tree = cx.page.frames.tree();
    if !tree.borrow().may_read(cx.page, parent) {
        return Ok(None);
    }
    let Some(active) = tree.borrow().active_document(parent) else {
        return Ok(None);
    };
    let Some(el) = active.frames.element_of(me) else {
        return Ok(None);
    };
    let parent_window = remote_window(cx, parent);
    let Some(view) = window_document(cx, parent_window)? else {
        return Ok(None);
    };
    let dom = active.dom.borrow();
    let Some(pos) = dom.descendants(dom.document()).position(|id| id == el) else {
        return Ok(None);
    };
    // Return the corresponding element in this realm's document view.
    let local = cx.dom();
    let found = local
        .descendants(view)
        .nth(pos)
        .filter(|&n| is_frame_element(&local, n));
    if let Some(id) = found {
        cx.page
            .frames
            .embedding_view
            .set(Some((id, el, active.epoch)));
    }
    Ok(found)
}

/// Removing the permitted view of this frame's embedding element must
/// also remove the actual element. Perform that mutation on the parent's
/// next turn. A replacement realm or a changed origin invalidates it.
pub(crate) fn embedding_removed(page: &PageState, node: NodeId) {
    let Some((local, actual, parent_epoch)) = page.frames.embedding_view.get() else {
        return;
    };
    if local != node || page.frames.removing_embedding.get() {
        return;
    }
    let (Some(me), Some(parent)) = (page.frames.id(), page.frames.parent()) else {
        return;
    };
    let tree = page.frames.tree();
    let Some(outer) = tree.borrow().active_document(parent) else {
        return;
    };
    if outer.epoch != parent_epoch
        || !tree.borrow().may_read(page, parent)
        || outer.frames.child_of(actual) != Some(me)
    {
        return;
    }
    let child_epoch = page.epoch;
    page.frames.removing_embedding.set(true);
    event_loop::queue_task(&outer, "remove embedding element", move |cx| {
        if cx.page.epoch != parent_epoch || cx.page.frames.child_of(actual) != Some(me) {
            return;
        }
        let tree = cx.page.frames.tree();
        let Some(child) = tree.borrow().active_document(me) else {
            return;
        };
        if child.epoch != child_epoch {
            return;
        }
        if !tree.borrow().may_read(&child, parent) {
            child.frames.removing_embedding.set(false);
            return;
        }
        if cx.dom().contains(actual) && cx.dom().is_connected(actual) {
            crate::node::remove(cx, actual, false);
        }
    });
}

impl FrameState {
    pub(crate) fn removing_embedding(&self) -> bool {
        self.removing_embedding.get()
    }
}

pub fn window_document(cx: &Cx<'_>, window: ObjectId) -> Fallible<Option<NodeId>> {
    let frame = frame_of(cx, window)?;
    if let Some(owner) = cx.page.frames.element_of(frame) {
        return Ok(child_document(cx.page, owner));
    }
    // An opener, parent or related browsing context may not have an
    // embedding element in this arena. Import only after checking access.
    let frames = &cx.page.frames;
    let tree = frames.tree();
    let peer = {
        let tree = tree.borrow();
        if !tree.may_read(cx.page, frame) {
            return Ok(None);
        }
        tree.active_document(frame)
    };
    let epoch = peer.as_ref().map_or(0, |p| p.epoch);
    if let Some(&(old, doc)) = frames.peer_documents.borrow().get(&frame)
        && (old == epoch
            || (old == 0
                && peer
                    .as_ref()
                    .is_some_and(|p| is_initial_blank(&p.url.borrow()))))
    {
        return Ok(Some(doc));
    }
    let doc = if let Some(peer) = peer {
        let Ok(dom) = peer.dom.try_borrow() else {
            return Ok(None);
        };
        import_document(cx.page, &dom, peer.url.borrow().clone())
    } else {
        let about_base = Some(cx.page.base_url());
        let doc = cx.dom_mut().create_document(catpaw_dom::DocumentData {
            url: Url::parse("about:blank").ok(),
            about_base,
            ..Default::default()
        });
        catpaw_dom::parse_document_into(&cx.page.dom, doc, "", &Default::default());
        doc
    };
    frames
        .peer_documents
        .borrow_mut()
        .insert(frame, (epoch, doc));
    Ok(Some(doc))
}

pub fn is_initial_blank(url: &Url) -> bool {
    url.scheme() == "about" && url.path() == "blank"
}

fn frame_of_document(page: &PageState, doc: NodeId) -> Option<FrameId> {
    if let Some(owner) = page.frames.document_owner(doc) {
        return page.frames.child_of(owner);
    }
    let (frame, epoch) = page
        .frames
        .peer_documents
        .borrow()
        .iter()
        .find_map(|(&frame, &(epoch, node))| (doc == node).then_some((frame, epoch)))?;
    let tree = page.frames.tree();
    let tree = tree.borrow();
    if !tree.may_read(page, frame) {
        return None;
    }
    match tree.active_document(frame) {
        Some(active)
            if active.epoch == epoch || (epoch == 0 && is_initial_blank(&active.url.borrow())) =>
        {
            Some(frame)
        }
        None if epoch == 0 => Some(frame),
        _ => None,
    }
}

pub(crate) fn peer_page(page: &PageState, doc: NodeId) -> Option<Rc<PageState>> {
    let id = frame_of_document(page, doc)?;
    if let Some(owner) = page.frames.document_owner(doc)
        && child_document(page, owner) != Some(doc)
    {
        return None;
    }
    let tree = page.frames.tree();
    let tree = tree.borrow();
    if !tree.may_read(page, id) {
        return None;
    }
    tree.active_document(id)
}

pub(crate) fn document_window(cx: &mut Cx<'_>, doc: NodeId) -> Option<WindowRef> {
    let frame = frame_of_document(cx.page, doc)?;
    Some(window_of(cx, frame))
}

pub(crate) fn document_location(cx: &mut Cx<'_>, doc: NodeId) -> Option<ObjectId> {
    let frame = frame_of_document(cx.page, doc)?;
    Some(location_for(cx, frame))
}

fn location_for(cx: &mut Cx<'_>, frame: FrameId) -> ObjectId {
    let tree = cx.page.frames.tree();
    let tree = tree.borrow();
    let peer = tree.active_document(frame);
    let epoch = peer.as_ref().map_or(0, |doc| doc.epoch);
    if let Some(&(previous, loc)) = cx.page.frames.locations.borrow().get(&frame)
        && epoch == previous
    {
        return loc;
    }
    let snapshot = if tree.may_read(cx.page, frame) {
        peer.map(|p| p.url.borrow().clone())
            .or_else(|| Url::parse("about:blank").ok())
    } else {
        None
    };
    drop(tree);
    let loc = cx
        .page
        .alloc(crate::window::LocationObject(Some(frame), epoch, snapshot));
    cx.pin(loc);
    let old = cx
        .page
        .frames
        .locations
        .borrow_mut()
        .insert(frame, (epoch, loc));
    if let Some((_, old)) = old {
        cx.unpin(old);
    }
    loc
}

/// Snapshot the creator's ancestor list at document commit. A masked
/// parent also hides the consecutive same-origin ancestors above it.
fn ancestor_list(
    tree: &FrameTree,
    parent: &PageState,
    frame: FrameId,
    child_origin: Option<&str>,
) -> Vec<String> {
    let origin = parent.storage_origin().unwrap_or("null");
    let mut mask = match tree.frame_policy.get(&frame) {
        Some(web::ReferrerPolicy::NoReferrer) => true,
        Some(web::ReferrerPolicy::SameOrigin) => child_origin != Some(origin) || origin == "null",
        _ => false,
    };
    let mut values = vec![if mask { "null" } else { origin }.to_owned()];
    for ancestor in parent.frames.ancestor_origins.borrow().iter() {
        mask &= ancestor == origin && origin != "null";
        values.push(if mask {
            "null".to_owned()
        } else {
            ancestor.clone()
        });
    }
    values
}

pub fn location_ancestors(page: &PageState, id: ObjectId) -> Fallible<Option<Vec<String>>> {
    let (frame, epoch) = page.with(id, |loc: &mut crate::window::LocationObject| (loc.0, loc.1))?;
    let Some(frame) = frame else {
        return Ok(Some(page.frames.ancestor_origins.borrow().clone()));
    };
    let tree = page.frames.tree();
    let tree = tree.borrow();
    let peer = tree.active_document(frame);
    if !tree.contains(frame) || epoch != peer.as_ref().map_or(0, |p| p.epoch) {
        return Ok(None);
    }
    if !tree.may_read(page, frame) {
        return Err(Exception::security(
            "Cross-origin location access is restricted",
        ));
    }
    if let Some(peer) = peer {
        return Ok(Some(peer.frames.ancestor_origins.borrow().clone()));
    }
    Ok(Some(
        tree.parent_of(frame)
            .and_then(|id| tree.active_document(id))
            .map_or_else(Vec::new, |p| {
                ancestor_list(&tree, &p, frame, p.storage_origin())
            }),
    ))
}

pub fn location_is_remote(page: &PageState, id: ObjectId) -> bool {
    page.try_with(id, |loc: &mut crate::window::LocationObject| {
        loc.0.is_some()
    })
    .unwrap_or(false)
}

pub fn location_readable(page: &PageState, id: ObjectId) -> bool {
    let Some((Some(frame), epoch, valid)) = page
        .try_with(id, |loc: &mut crate::window::LocationObject| {
            (loc.0, loc.1, loc.2.is_some())
        })
    else {
        return false;
    };
    let tree = page.frames.tree();
    let tree = tree.borrow();
    if !tree.contains(frame) || epoch != tree.active_document(frame).map_or(0, |p| p.epoch) {
        return valid;
    }
    tree.may_read(page, frame)
}

pub fn window_location(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
    let frame = frame_of(cx, this)?;
    Ok(location_for(cx, frame))
}

pub fn indexed_window(cx: &mut Cx<'_>, this: ObjectId, key: &str) -> Option<WindowRef> {
    let frame = frame_of(cx, this).ok()?;
    let tree = cx.page.frames.tree();
    let tree = tree.borrow();
    if !tree.contains(frame) || !tree.same_group(cx.page.frames.id()?, frame) {
        return None;
    }
    if !key.parse::<usize>().is_ok_and(|n| n.to_string() == key) && !tree.may_read(cx.page, frame) {
        return None;
    }
    let peer = tree.active_document(frame)?;
    let dom = peer.dom.try_borrow().ok()?;
    let child = peer.frames.named_child(&dom, key)?;
    Some(window_of(cx, child))
}

fn writable_owner(page: &PageState, doc: NodeId) -> Option<NodeId> {
    let owner = page.frames.document_owner(doc)?;
    (child_document(page, owner) == Some(doc)).then_some(owner)
}

/// Consult only the current, permitted source of this document mirror.
/// An initial, written, detached or superseded document has its own state.
pub(crate) fn view_ready_state(
    page: &PageState,
    doc: NodeId,
) -> Option<crate::generated::DocumentReadyState> {
    let frames = &page.frames;
    let element = frames.document_owner(doc)?;
    let id = frames.child_of(element)?;
    let tree = frames.tree();
    let tree = tree.try_borrow().ok()?;
    let peer = tree.active_document(id)?;
    let dom = page.dom.try_borrow().ok()?;
    if !dom.contains(element)
        || !dom.is_connected(element)
        || dom.attr(element, "sandbox").is_some_and(|tokens| {
            !tokens
                .split_ascii_whitespace()
                .any(|s| s.eq_ignore_ascii_case("allow-same-origin"))
        })
        || !tree.may_read(page, id)
        || !frames.viewing_source(element, &peer.dom)
    {
        return None;
    }
    Some(peer.document_state.try_borrow().ok()?.ready_state)
}

pub(crate) fn input_open(page: &PageState, doc: NodeId) -> bool {
    page.frames.input.borrow().contains_key(&doc)
}

pub(crate) fn begin_write(cx: &mut Cx<'_>, doc: NodeId) {
    let page = cx.page;
    let owner = writable_owner(page, doc);
    page.frames.mirrors.borrow_mut().remove(&doc);
    crate::scripting::clear_document_listeners(page, doc);
    node::replace_all(cx, None, doc);
    let mut url = page.url.borrow().clone();
    url.set_fragment(None);
    if let Some(data) = page.dom.borrow_mut().document_data_of_mut(doc) {
        data.quirks_mode = catpaw_dom::QuirksMode::NoQuirks;
        if owner.is_some() {
            data.url = Some(url.clone());
        }
    }
    let stream = catpaw_dom::HtmlStream::for_document(
        page.dom.clone(),
        doc,
        &catpaw_dom::HtmlParseOptions {
            scripting_enabled: owner.is_some() && !page.config.sandbox_scripts,
            url: Some(url),
            iframe_srcdoc: false,
        },
    );
    page.frames.input.borrow_mut().insert(
        doc,
        DocumentInput {
            source: String::new(),
            stream,
        },
    );
}

pub(crate) fn write(cx: &mut Cx<'_>, doc: NodeId, data: &str) {
    if !input_open(cx.page, doc) {
        begin_write(cx, doc);
    }
    let page = cx.page;
    let mut streams = page.frames.input.borrow_mut();
    let Some(input) = streams.get_mut(&doc) else {
        return;
    };
    input.source.push_str(data);
    input.stream.push(data);
    while let Some(script) = input.stream.pump() {
        page.dom
            .borrow_mut()
            .set_script_already_started(script, true);
    }
    page.dom.borrow_mut().adopt_subtree(doc, doc);
}

pub(crate) fn end_write(cx: &mut Cx<'_>, doc: NodeId) {
    let page = cx.page;
    let Some(input) = page.frames.input.borrow_mut().remove(&doc) else {
        return;
    };
    input.stream.finish();
    page.dom.borrow_mut().adopt_subtree(doc, doc);
    // A detached document can be reparsed, but it cannot navigate the
    // frame now occupied by another document.
    let Some(owner) = writable_owner(page, doc) else {
        return;
    };
    let Some(me) = page.frames.id() else {
        return;
    };
    open_child(page, me, owner, None, Some(input.source));
    page.frames.register_view(owner, doc);
    page.frames.written.borrow_mut().insert(owner);
}

/// Only HTML object/embed resources become navigables. Image resources
/// remain on the bitmap/vector path, and response types are checked at commit.
pub fn document_embed(dom: &catpaw_dom::Dom, el: NodeId) -> bool {
    let attr = if dom.is_html_element(el, "object") {
        "data"
    } else if dom.is_html_element(el, "embed") {
        "src"
    } else {
        return false;
    };
    let Some(url) = dom.attr(el, attr).map(str::trim).filter(|v| !v.is_empty()) else {
        return false;
    };
    let mime = dom
        .attr(el, "type")
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim();
    if !mime.is_empty() {
        return mime.eq_ignore_ascii_case("text/html")
            || mime.eq_ignore_ascii_case("application/xhtml+xml");
    }
    let path = url.split(['?', '#']).next().unwrap_or_default();
    if path
        .get(..5)
        .is_some_and(|s| s.eq_ignore_ascii_case("data:"))
    {
        let ty = path[5..].split([';', ',']).next().unwrap_or_default();
        return ty.eq_ignore_ascii_case("text/html")
            || ty.eq_ignore_ascii_case("application/xhtml+xml");
    }
    path.rsplit_once('.').is_some_and(|(_, suffix)| {
        ["htm", "html", "xht", "xhtml"]
            .iter()
            .any(|s| s.eq_ignore_ascii_case(suffix))
    })
}
// A data URL carries the resource MIME type even without a type hint.
// Only hand self-contained image resources to the static image decoder.
pub(crate) fn image_embed(dom: &catpaw_dom::Dom, el: NodeId) -> Option<&str> {
    let attr = if dom.is_html_element(el, "object") {
        "data"
    } else if dom.is_html_element(el, "embed") {
        "src"
    } else {
        return None;
    };
    let url = dom.attr(el, attr)?.trim();
    let (header, _) = url.split_once(',')?;
    let (scheme, media) = header.split_once(':')?;
    let mime = media.split(';').next()?.trim();
    if !scheme.eq_ignore_ascii_case("data") || !mime.get(..6)?.eq_ignore_ascii_case("image/") {
        return None;
    }
    let hint = dom
        .attr(el, "type")
        .unwrap_or_default()
        .split(';')
        .next()?
        .trim();
    (hint.is_empty() || hint.eq_ignore_ascii_case(mime)).then_some(url)
}

pub(crate) fn is_frame_element(dom: &catpaw_dom::Dom, el: NodeId) -> bool {
    dom.is_html_element(el, "iframe")
        || dom.is_html_element(el, "frame")
        || dom.is_html_element(el, "object")
        || dom.is_html_element(el, "embed")
}

/// The element is no longer waiting for its frame.
fn settle_pending(page: &PageState, el: NodeId) {
    if page.frames.pending.borrow_mut().remove(&el) {
        page.frames.cancel_waiting(el);
        if page.frames.fetching.borrow_mut().remove(&el) {
            page.frames.start_waiting();
        }
        crate::scripting::unblock_load(page);
    }
}

/// The child viewport uses the untransformed content box, excluding borders.
pub fn frame_viewport(page: &PageState, element: NodeId) -> (u32, u32) {
    let Some(rect) = crate::layout::with_layout(page, |tree, _| {
        tree.box_of(element).map(|id| tree.content_box(id))
    }) else {
        return (300, 150);
    };
    if rect.width > 0.0 && rect.height > 0.0 {
        (rect.width.round() as u32, rect.height.round() as u32)
    } else {
        (300, 150)
    }
}

/// `iframe` elements among `inserted` (subtree roots, shadow trees
/// included) get frames.
pub(crate) fn nodes_inserted(page: &PageState, inserted: &[NodeId]) {
    let iframes: Vec<NodeId> = {
        let dom = page.dom.borrow();
        inserted
            .iter()
            .flat_map(|&n| dom.shadow_including_tree(n))
            .filter(|&n| is_frame_element(&dom, n))
            .collect()
    };
    for el in iframes {
        iframe_changed(page, el);
    }
}

/// The subtree at `removed` is leaving the document: the frames of iframes
/// in it close.
pub(crate) fn subtree_removed(page: &PageState, removed: NodeId) {
    let elements: Vec<NodeId> = {
        let children = page.frames.children.borrow();
        if children.is_empty() {
            return;
        }
        let dom = page.dom.borrow();
        dom.shadow_including_tree(removed)
            .filter(|n| children.contains_key(n))
            .collect()
    };
    for el in elements {
        if let Some(frame) = page.frames.detach_child(el) {
            page.frames.push(FrameCommand::Close { frame });
        }
        settle_pending(page, el);
    }
}

/// The embedder answers an `Open` it could not carry out: the frame is
/// forgotten, and `load` fires on the element as it does for a document
/// that failed to load.
pub fn frame_failed(page: &PageState, element: NodeId) {
    page.frames.detach_child(element);
    frame_loaded(page, element);
}

/// The embedder answers an `Open`: the frame of `element` finished
/// loading. `load` fires on the element and the document's `load` no
/// longer waits for it.
pub fn frame_loaded(page: &PageState, element: NodeId) {
    let frame = page.frames.child_of(element);
    let generation = page.frames.generations.borrow().get(&element).copied();
    event_loop::queue_task(page, "iframe load", move |cx| {
        if cx.page.frames.child_of(element) != frame
            || cx.page.frames.generations.borrow().get(&element).copied() != generation
        {
            return;
        }
        if cx.dom().contains(element) {
            events::fire(cx, EventTargetRef::Node(element), "load", false, false);
        }
        if cx.page.frames.generations.borrow().get(&element).copied() == generation {
            settle_pending(cx.page, element);
        }
    });
}

// --------------------------------------------------------------- bindings

fn frame_of(cx: &Cx<'_>, this: ObjectId) -> Fallible<FrameId> {
    cx.page.with::<RemoteWindowObject, _>(this, |w| w.frame)
}

impl web::CatPawRemoteWindowImpl for Web {
    fn post_message(
        cx: &mut Cx<'_>,
        this: ObjectId,
        message: Value,
        target_origin: String,
        transfer: Vec<Value>,
    ) -> Fallible<()> {
        let frame = frame_of(cx, this)?;
        post_to_frame(cx, Some(frame), message, target_origin, transfer)
    }

    fn post_message_overload2(
        cx: &mut Cx<'_>,
        this: ObjectId,
        message: Value,
        options: web::WindowPostMessageOptions,
    ) -> Fallible<()> {
        let frame = frame_of(cx, this)?;
        post_to_frame(
            cx,
            Some(frame),
            message,
            options.target_origin,
            options.transfer,
        )
    }

    fn closed(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        let frame = frame_of(cx, this)?;
        Ok(!cx.page.frames.is_open(frame))
    }

    fn parent(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<WindowRef>> {
        let frame = frame_of(cx, this)?;
        if !cx.page.frames.is_open(frame) {
            return Ok(None);
        }
        let parent = cx.page.frames.tree().borrow().parent_of(frame);
        Ok(Some(match parent {
            Some(parent) => window_of(cx, parent),
            None => WindowRef::Remote(this),
        }))
    }

    fn top(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<WindowRef>> {
        let frame = frame_of(cx, this)?;
        if !cx.page.frames.is_open(frame) {
            return Ok(None);
        }
        let top = cx.page.frames.tree().borrow().top_of(frame);
        Ok(Some(window_of(cx, top)))
    }

    fn self_(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<WindowRef> {
        frame_of(cx, this)?;
        Ok(WindowRef::Remote(this))
    }

    fn window(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<WindowRef> {
        frame_of(cx, this)?;
        Ok(WindowRef::Remote(this))
    }

    fn frames(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<WindowRef> {
        frame_of(cx, this)?;
        Ok(WindowRef::Remote(this))
    }

    fn length(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        let frame = frame_of(cx, this)?;
        let tree = cx.page.frames.tree();
        let tree = tree.borrow();
        Ok(tree
            .children_of(frame)
            .into_iter()
            .filter(|id| !tree.is_popup(*id))
            .count() as u32)
    }

    fn focus(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        frame_of(cx, this).map(|_| ())
    }

    fn blur(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        frame_of(cx, this).map(|_| ())
    }

    fn close(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        let frame = frame_of(cx, this)?;
        let tree = cx.page.frames.tree();
        let mut tree = tree.borrow_mut();
        if tree.is_popup(frame)
            && cx
                .page
                .frames
                .id()
                .is_some_and(|me| tree.same_group(me, frame))
            && tree.closing.insert(frame)
        {
            if let Some(page) = tree.active_document(frame) {
                drop(tree);
                close_self(&page);
            } else {
                cx.page.frames.push(FrameCommand::Close { frame });
            }
        }
        Ok(())
    }
}

impl web::HTMLIFrameElementImpl for Web {
    fn srcdoc(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        Ok(cx
            .dom()
            .attr(this, "srcdoc")
            .unwrap_or_default()
            .to_string())
    }

    fn set_srcdoc(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        node::check(cx, this)?;
        crate::element::set_attr(cx, this, "srcdoc", value)
    }

    fn content_document(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        node::check(cx, this)?;
        Ok(child_document(cx.page, this))
    }

    fn content_window(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<WindowRef>> {
        node::check(cx, this)?;
        let frame = child_frame(cx.page, this);
        Ok(frame.map(|frame| WindowRef::Remote(remote_window(cx, frame))))
    }
}

fn message<R>(
    cx: &Cx<'_>,
    this: ObjectId,
    f: impl FnOnce(&Value, &str, &str, Option<web::WindowProxyOrMessagePort>) -> R,
) -> Fallible<R> {
    cx.page.with::<Event, _>(this, |e| match &e.data {
        EventData::Message {
            data,
            origin,
            last_event_id,
            source,
            ..
        } => Ok(f(data, origin, last_event_id, source.clone())),
        _ => Err(Exception::type_error("not a message event")),
    })?
}

impl web::MessageEventImpl for Web {
    fn constructor(
        cx: &mut Cx<'_>,
        type_: String,
        init: web::MessageEventInit,
    ) -> Fallible<ObjectId> {
        let mut event = Event::new(type_, init.bubbles, init.cancelable, cx.page.clock.peek());
        event.iface = InterfaceId::MessageEvent;
        event.composed = init.composed;
        for &port in &init.ports {
            cx.pin(port);
        }
        event.data = EventData::Message {
            data: init.data,
            origin: init.origin,
            last_event_id: init.last_event_id,
            source: init.source,
            ports: init.ports,
        };
        Ok(cx.page.alloc(event))
    }

    fn ports(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<ObjectId>> {
        cx.page.with::<Event, _>(this, |e| match &e.data {
            EventData::Message { ports, .. } => ports.clone(),
            _ => Vec::new(),
        })
    }

    fn data(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Value> {
        message(cx, this, |data, _, _, _| data.clone())
    }

    fn origin(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        message(cx, this, |_, origin, _, _| origin.to_string())
    }

    fn last_event_id(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        message(cx, this, |_, _, id, _| id.to_string())
    }

    fn source(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<web::WindowProxyOrMessagePort>> {
        message(cx, this, |_, _, _, source| source)
    }
}
