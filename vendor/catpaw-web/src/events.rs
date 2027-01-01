//! Events: the `Event` object, listener lists, event handler attributes and
//! the dispatch algorithm (<https://dom.spec.whatwg.org/#dispatching-events>).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use catpaw_dom::{FragmentKind, NodeId, NodeKind};
use catpaw_js::{Callback, EventTargetRef, Exception, Fallible, ObjectId, Value};

use crate::generated::{self as web, InterfaceId};
use crate::page::{Cx, PageState};
use crate::{Web, platform_object};

pub const PHASE_NONE: u16 = 0;
pub const PHASE_CAPTURING: u16 = 1;
pub const PHASE_AT_TARGET: u16 = 2;
pub const PHASE_BUBBLING: u16 = 3;

/// What the interfaces derived from `Event` add to it.
#[derive(Clone, Debug, Default)]
pub enum EventData {
    BeforeUnload(String),
    ContentVisibility(bool),
    PageTransition {
        persisted: bool,
    },
    Motion {
        transition: bool,
        name: String,
        pseudo: String,
        elapsed: f64,
    },
    #[default]
    None,
    Error {
        message: String,
        filename: String,
        lineno: u32,
        colno: u32,
        error: Value,
    },
    PromiseRejection {
        promise: Value,
        reason: Value,
    },
    HashChange {
        old_url: String,
        new_url: String,
    },
    PopState {
        state: Value,
        has_ua_visual_transition: bool,
    },
    Progress {
        length_computable: bool,
        loaded: f64,
        total: f64,
    },
    /// The UI event family; see `ui_events`.
    Ui(Box<crate::ui_events::UiEvent>),
    ConstructedOverlay {
        old: String,
        new: String,
        command: String,
        source: Option<NodeId>,
    },
    Toggle {
        old: bool,
        new: bool,
        source: Option<NodeId>,
    },
    Command {
        command: String,
        source: NodeId,
    },
    /// `submit`: the button that submitted, if any.
    Submit {
        submitter: Option<NodeId>,
    },
    /// FormData remains live as long as its event does.
    FormData {
        form_data: ObjectId,
    },
    /// `close` on a WebSocket.
    Close {
        was_clean: bool,
        code: u16,
        reason: String,
    },
    /// `message`: see `frames`. The ports are pinned by the event.
    Message {
        data: Value,
        origin: String,
        last_event_id: String,
        source: Option<web::WindowProxyOrMessagePort>,
        ports: Vec<ObjectId>,
    },
    /// `storage`, as a page makes it; the storage area is pinned.
    Storage {
        key: Option<String>,
        old_value: Option<String>,
        new_value: Option<String>,
        url: String,
        storage_area: Option<ObjectId>,
    },
}

/// The state behind every event interface (`Event`, `CustomEvent`, ...).
pub struct Event {
    pub iface: InterfaceId,
    pub legacy_class: Option<&'static str>,
    pub type_: String,
    pub bubbles: bool,
    pub cancelable: bool,
    pub composed: bool,
    pub target: Option<EventTargetRef>,
    pub current_target: Option<EventTargetRef>,
    pub phase: u16,
    pub stop_propagation: bool,
    pub stop_immediate: bool,
    pub canceled: bool,
    pub in_passive_listener: bool,
    pub dispatching: bool,
    /// Whether a listener threw during the current or most recent dispatch.
    listener_failed: bool,
    pub initialized: bool,
    pub trusted: bool,
    /// Milliseconds since the time origin.
    pub time_stamp: f64,
    /// The targets the event visits, innermost first (while dispatching).
    pub path: Vec<EventTargetRef>,
    /// Portions of the path hidden from observers outside a closed root.
    /// Capture these before dispatch, while slot assignments are stable.
    closed_ranges: Vec<std::ops::Range<usize>>,
    /// `CustomEvent.detail`.
    pub detail: Value,
    /// State of the more specific event interfaces.
    pub data: EventData,
}

platform_object!(Event, |e| e.iface, pinned = |e| e.held());

impl Event {
    /// The objects the event pins: a drag event's `DataTransfer`, a
    /// message's ports, a storage event's storage area.
    fn held(&self) -> Vec<ObjectId> {
        match &self.data {
            EventData::Ui(state) => state.data_transfer.into_iter().collect(),
            EventData::Message { ports, .. } => ports.clone(),
            EventData::FormData { form_data } => vec![*form_data],
            EventData::Storage { storage_area, .. } => storage_area.iter().copied().collect(),
            _ => Vec::new(),
        }
    }

    /// An initialized, untrusted event of the base `Event` interface.
    pub fn new(type_: impl Into<String>, bubbles: bool, cancelable: bool, time_stamp: f64) -> Self {
        Self {
            iface: InterfaceId::Event,
            legacy_class: None,
            type_: type_.into(),
            bubbles,
            cancelable,
            composed: false,
            target: None,
            current_target: None,
            phase: PHASE_NONE,
            stop_propagation: false,
            stop_immediate: false,
            canceled: false,
            in_passive_listener: false,
            dispatching: false,
            listener_failed: false,
            initialized: true,
            trusted: false,
            time_stamp,
            path: Vec::new(),
            closed_ranges: Vec::new(),
            detail: Value::Null,
            data: EventData::None,
        }
    }

    fn cancel(&mut self) {
        if self.cancelable && !self.in_passive_listener {
            self.canceled = true;
        }
    }
}

/// The object behind `new EventTarget()`.
pub struct EventTargetObject;
platform_object!(EventTargetObject, EventTarget);

#[derive(Clone)]
pub(crate) enum ListenerKind {
    /// Added with `addEventListener`.
    Listener(Callback),
    /// Shared with dispatch snapshots so changing the handler in place
    /// affects the next invocation without changing its order.
    Handler(HandlerSlot),
}

#[derive(Clone)]
pub struct Listener {
    pub(crate) type_: Rc<str>,
    pub(crate) kind: ListenerKind,
    pub(crate) capture: bool,
    pub(crate) once: bool,
    pub(crate) passive: bool,
    pub(crate) removed: Rc<Cell<bool>>,
}

/// Event handlers that `<body>` and `<frameset>` forward to the window.
const WINDOW_FORWARDED: &[&str] = &[
    "afterprint",
    "beforeprint",
    "beforeunload",
    "blur",
    "error",
    "focus",
    "hashchange",
    "languagechange",
    "load",
    "message",
    "messageerror",
    "offline",
    "online",
    "pagehide",
    "pageshow",
    "pageswap",
    "pagereveal",
    "popstate",
    "rejectionhandled",
    "resize",
    "scroll",
    "storage",
    "unhandledrejection",
    "unload",
];

fn is_body_like(page: &PageState, target: EventTargetRef) -> bool {
    let EventTargetRef::Node(n) = target else {
        return false;
    };
    let dom = page.dom.borrow();
    dom.is_html_element(n, "body") || dom.is_html_element(n, "frameset")
}

// The HTML handler attributes are ASCII lowercase. The legacy DOM
// animation event names are case sensitive.
fn handler_type(name: &str) -> &str {
    match name {
        "webkitanimationstart" => "webkitAnimationStart",
        "webkitanimationiteration" => "webkitAnimationIteration",
        "webkitanimationend" => "webkitAnimationEnd",
        "webkittransitionend" => "webkitTransitionEnd",
        _ => name,
    }
}

fn prefixed(name: &str) -> Option<&'static str> {
    match name {
        "animationstart" => Some("webkitAnimationStart"),
        "animationiteration" => Some("webkitAnimationIteration"),
        "animationend" => Some("webkitAnimationEnd"),
        "transitionend" => Some("webkitTransitionEnd"),
        _ => None,
    }
}

/// Where the handler for `type_` set on `target` actually lives.
fn handler_owner(page: &PageState, target: EventTargetRef, type_: &str) -> EventTargetRef {
    if WINDOW_FORWARDED.contains(&type_) && is_body_like(page, target) {
        EventTargetRef::Window
    } else {
        target
    }
}

#[derive(Clone)]
pub(crate) struct HandlerSlot(Rc<RefCell<Handler>>);

enum Handler {
    /// Associated with the content attribute. Compile at invocation time.
    Pending(NodeId),
    Compiled(Callback),
    /// A syntax error leaves the listener at its original position.
    Invalid,
    /// Clearing the IDL value also suppresses the old content attribute.
    Disabled,
}

impl HandlerSlot {
    pub(crate) fn is_some(&self) -> bool {
        matches!(*self.0.borrow(), Handler::Compiled(_) | Handler::Pending(_))
    }

    fn resolve(&self, cx: &mut Cx<'_>, owner: EventTargetRef, type_: &str) -> Option<Callback> {
        let node = match &*self.0.borrow() {
            Handler::Compiled(callback) => return Some(callback.clone()),
            Handler::Pending(node) => *node,
            Handler::Disabled | Handler::Invalid => return None,
        };
        if cx.page.config.sandbox_scripts {
            return None;
        }
        let (source, scope) = {
            let dom = cx.dom();
            if !dom.contains(node) || dom.owner_document(node) != dom.document() {
                return None;
            }
            let element = dom.element(node)?;
            let attr = format!("on{}", type_.to_ascii_lowercase());
            let source = element.attr(&attr)?.to_owned();
            let mut scope = Vec::new();
            if matches!(owner, EventTargetRef::Node(_)) {
                scope.push(Value::Node(dom.document()));
                if element.is_html()
                    && (element.form_associated
                        || matches!(
                            &*element.name.local,
                            "button"
                                | "fieldset"
                                | "img"
                                | "input"
                                | "object"
                                | "output"
                                | "select"
                                | "textarea"
                        ))
                    && let Some(form) = crate::forms::form_owner(&dom, node)
                {
                    scope.push(Value::Node(form));
                }
                scope.push(Value::Node(node));
            }
            (source, scope)
        };
        // Reentrant lookup during error reporting must not compile twice.
        *self.0.borrow_mut() = Handler::Invalid;
        if !crate::csp::inline(cx.page, "script-src-attr", &source, None) {
            return None;
        }
        let params: &[&str] = if owner == EventTargetRef::Window && type_ == "error" {
            &["event", "source", "lineno", "colno", "error"]
        } else {
            &["event"]
        };
        let url = cx.page.url.borrow().to_string();
        let name = format!("on{}", type_.to_ascii_lowercase());
        match cx
            .script
            .compile_event_handler(&name, params, &source, &url, &scope)
        {
            Ok(callback) => {
                *self.0.borrow_mut() = Handler::Compiled(callback.clone());
                Some(callback)
            }
            Err(e) => {
                cx.report_exception(&e);
                None
            }
        }
    }
}

fn set_handler_slot(page: &PageState, owner: EventTargetRef, type_: &str, next: Option<Handler>) {
    let mut listeners = page.listeners.borrow_mut();
    if let Some(list) = listeners.get_mut(&owner)
        && let Some(index) = list
            .iter()
            .position(|item| &*item.type_ == type_ && matches!(item.kind, ListenerKind::Handler(_)))
    {
        if let ListenerKind::Handler(slot) = &list[index].kind
            && !matches!(*slot.0.borrow(), Handler::Disabled)
            && matches!(next, Some(Handler::Pending(_) | Handler::Compiled(_)))
        {
            *slot.0.borrow_mut() = next.expect("active handler");
            return;
        }
        list.remove(index).removed.set(true);
    }
    drop(listeners);
    if let Some(handler) = next {
        push_listener(
            page,
            owner,
            Listener {
                type_: Rc::from(type_),
                kind: ListenerKind::Handler(HandlerSlot(Rc::new(RefCell::new(handler)))),
                capture: false,
                once: false,
                passive: false,
                removed: Rc::new(Cell::new(false)),
            },
        );
    }
}

fn windowless_forwarded(page: &PageState, target: EventTargetRef, type_: &str) -> bool {
    if let EventTargetRef::Node(node) = target
        && WINDOW_FORWARDED.contains(&type_)
        && is_body_like(page, target)
    {
        let dom = page.dom.borrow();
        return dom.owner_document(node) != dom.document();
    }
    false
}

fn push_listener(page: &PageState, target: EventTargetRef, listener: Listener) {
    if listener.capture {
        page.capture_registered.set(true);
    }
    crate::css_events::observe(page, &listener.type_);
    page.listeners
        .borrow_mut()
        .entry(target)
        .or_default()
        .push(listener);
}

/// The on* content attributes are a finite vocabulary. An arbitrary
/// custom event can have listeners, but it has no inline handler.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ContentAttribute {
    None,
    Element,
    Window,
    Svg,
}

fn content_attribute(name: &str) -> ContentAttribute {
    match name {
        "abort"
        | "animationcancel"
        | "animationend"
        | "animationiteration"
        | "animationstart"
        | "auxclick"
        | "beforecopy"
        | "beforecut"
        | "beforeinput"
        | "beforematch"
        | "beforepaste"
        | "beforetoggle"
        | "beforexrselect"
        | "blur"
        | "cancel"
        | "canplay"
        | "canplaythrough"
        | "change"
        | "click"
        | "close"
        | "command"
        | "contentvisibilityautostatechange"
        | "contextlost"
        | "contextmenu"
        | "contextrestored"
        | "copy"
        | "cuechange"
        | "cut"
        | "dblclick"
        | "drag"
        | "dragend"
        | "dragenter"
        | "dragleave"
        | "dragover"
        | "dragstart"
        | "drop"
        | "durationchange"
        | "emptied"
        | "ended"
        | "error"
        | "focus"
        | "focusin"
        | "focusout"
        | "formdata"
        | "fullscreenchange"
        | "fullscreenerror"
        | "gotpointercapture"
        | "input"
        | "invalid"
        | "keydown"
        | "keypress"
        | "keyup"
        | "load"
        | "loadeddata"
        | "loadedmetadata"
        | "loadstart"
        | "lostpointercapture"
        | "mousedown"
        | "mouseenter"
        | "mouseleave"
        | "mousemove"
        | "mouseout"
        | "mouseover"
        | "mouseup"
        | "mousewheel"
        | "paste"
        | "pause"
        | "play"
        | "playing"
        | "pointercancel"
        | "pointerdown"
        | "pointerenter"
        | "pointerleave"
        | "pointermove"
        | "pointerout"
        | "pointerover"
        | "pointerrawupdate"
        | "pointerup"
        | "progress"
        | "ratechange"
        | "reset"
        | "resize"
        | "scroll"
        | "scrollend"
        | "scrollsnapchange"
        | "scrollsnapchanging"
        | "securitypolicyviolation"
        | "seeked"
        | "seeking"
        | "select"
        | "selectionchange"
        | "selectstart"
        | "slotchange"
        | "stalled"
        | "submit"
        | "suspend"
        | "timeupdate"
        | "toggle"
        | "touchcancel"
        | "touchend"
        | "touchmove"
        | "touchstart"
        | "transitioncancel"
        | "transitionend"
        | "transitionrun"
        | "transitionstart"
        | "volumechange"
        | "waiting"
        | "webkitAnimationEnd"
        | "webkitAnimationIteration"
        | "webkitAnimationStart"
        | "webkitfullscreenchange"
        | "webkitfullscreenerror"
        | "webkitTransitionEnd"
        | "wheel" => ContentAttribute::Element,
        "begin" | "end" | "repeat" | "beginEvent" | "endEvent" | "repeatEvent" => {
            ContentAttribute::Svg
        }
        _ if WINDOW_FORWARDED.contains(&name) => ContentAttribute::Window,
        _ => ContentAttribute::None,
    }
}

/// A fragment can acquire listeners without passing through the document
/// parser. Register its attribute before the next listener is appended.
/// Do not compile source until the handler is read or invoked.
fn discover_content_handler(page: &PageState, owner: EventTargetRef, type_: &str) {
    discover_attribute(page, owner, type_, content_attribute(type_));
}

fn discover_attribute(
    page: &PageState,
    owner: EventTargetRef,
    type_: &str,
    kind: ContentAttribute,
) {
    if kind == ContentAttribute::None
        || (kind == ContentAttribute::Window && owner != EventTargetRef::Window)
        || page.config.sandbox_scripts
        || matches!(owner, EventTargetRef::Object(_))
        || !page.dom.borrow().has_on_attrs()
    {
        return;
    }
    let node = {
        let dom = page.dom.borrow();
        let node = match owner {
            EventTargetRef::Node(node) => node,
            EventTargetRef::Window if WINDOW_FORWARDED.contains(&type_) => {
                let Some(body) = crate::document::body(&dom, dom.document()) else {
                    return;
                };
                body
            }
            _ => return,
        };
        let Some(el) = dom.element(node) else {
            return;
        };
        if kind == ContentAttribute::Svg && el.name.ns != catpaw_dom::ns!(svg) {
            return;
        }
        if !el.attrs.iter().any(|a| {
            a.name.ns.is_empty()
                && a.name.local.strip_prefix("on").is_some_and(|suffix| {
                    handler_type(suffix) == type_ && !suffix.bytes().any(|b| b.is_ascii_uppercase())
                })
        }) {
            return;
        }
        node
    };
    if handler_owner(page, EventTargetRef::Node(node), type_) != owner {
        return;
    }
    if !page.listeners.borrow().get(&owner).is_some_and(|list| {
        list.iter()
            .any(|l| &*l.type_ == type_ && matches!(l.kind, ListenerKind::Handler(_)))
    }) {
        set_handler_slot(page, owner, type_, Some(Handler::Pending(node)));
    }
}

pub(crate) fn content_handler_changed(page: &PageState, node: NodeId, attr: &str) {
    let Some(suffix) = attr.strip_prefix("on") else {
        return;
    };
    if suffix.is_empty() || suffix.bytes().any(|b| b.is_ascii_uppercase()) {
        return;
    }
    let type_ = handler_type(suffix);
    let target = EventTargetRef::Node(node);
    match content_attribute(type_) {
        ContentAttribute::None => return,
        ContentAttribute::Window if !is_body_like(page, target) => return,
        ContentAttribute::Svg
            if !page
                .dom
                .borrow()
                .element(node)
                .is_some_and(|el| el.name.ns == catpaw_dom::ns!(svg)) =>
        {
            return;
        }
        _ => {}
    }
    if windowless_forwarded(page, target, type_) {
        return;
    }
    let owner = handler_owner(page, target, type_);
    let present = page.dom.borrow().attr(node, attr).is_some();
    set_handler_slot(
        page,
        owner,
        type_,
        present.then_some(Handler::Pending(node)),
    );
}

/// The getter of an event handler IDL attribute (`el.onclick`).
pub fn event_handler(
    cx: &mut Cx<'_>,
    target: EventTargetRef,
    type_: &str,
) -> Fallible<Option<Callback>> {
    let type_ = handler_type(type_);
    if windowless_forwarded(cx.page, target, type_) {
        return Ok(None);
    }
    let owner = handler_owner(cx.page, target, type_);
    discover_content_handler(cx.page, owner, type_);
    let slot = cx.page.listeners.borrow().get(&owner).and_then(|list| {
        list.iter().find_map(|l| match &l.kind {
            ListenerKind::Handler(slot) if &*l.type_ == type_ => Some(slot.clone()),
            _ => None,
        })
    });
    Ok(slot.and_then(|slot| slot.resolve(cx, owner, type_)))
}

/// The setter of an event handler IDL attribute.
pub fn set_event_handler(
    cx: &mut Cx<'_>,
    target: EventTargetRef,
    type_: &str,
    handler: Option<Callback>,
) -> Fallible<()> {
    let type_ = handler_type(type_);
    if windowless_forwarded(cx.page, target, type_) {
        return Ok(());
    }
    let owner = handler_owner(cx.page, target, type_);
    crate::channels::handler_set(cx.page, target, type_);
    set_handler_slot(
        cx.page,
        owner,
        type_,
        Some(handler.map_or(Handler::Disabled, Handler::Compiled)),
    );
    Ok(())
}

/// Whether a listener for `type_` on `target` is passive when its options
/// do not say: scrolling-related events on the window, the document, its
/// document element and its body are
/// (<https://dom.spec.whatwg.org/#default-passive-value>).
fn default_passive(cx: &Cx<'_>, target: EventTargetRef, type_: &str) -> bool {
    if !matches!(type_, "touchstart" | "touchmove" | "wheel" | "mousewheel") {
        return false;
    }
    match target {
        EventTargetRef::Window => true,
        EventTargetRef::Node(node) => {
            let dom = cx.dom();
            let document = dom.owner_document(node);
            node == document
                || dom.child_elements(document).next() == Some(node)
                || crate::document::body(&dom, document) == Some(node)
        }
        EventTargetRef::Object(_) => false,
    }
}

/// `addEventListener`. Returns the flag that marks the new listener as
/// removed, or `None` if an identical listener was already registered.
pub fn add_listener(
    cx: &mut Cx<'_>,
    target: EventTargetRef,
    type_: &str,
    callback: Callback,
    capture: bool,
    once: bool,
    passive: bool,
) -> Option<Rc<Cell<bool>>> {
    let existing: Vec<Callback> = cx
        .page
        .listeners
        .borrow()
        .get(&target)
        .map(|list| {
            list.iter()
                .filter(|l| &*l.type_ == type_ && l.capture == capture)
                .filter_map(|l| match &l.kind {
                    ListenerKind::Listener(c) => Some(c.clone()),
                    ListenerKind::Handler(_) => None,
                })
                .collect()
        })
        .unwrap_or_default();
    if existing
        .iter()
        .any(|c| cx.script.same_callback(c, &callback))
    {
        return None;
    }
    discover_content_handler(cx.page, target, type_);
    let removed = Rc::new(Cell::new(false));
    push_listener(
        cx.page,
        target,
        Listener {
            type_: Rc::from(type_),
            kind: ListenerKind::Listener(callback),
            capture,
            once,
            passive,
            removed: removed.clone(),
        },
    );
    Some(removed)
}

/// `removeEventListener`.
pub fn remove_listener(
    cx: &mut Cx<'_>,
    target: EventTargetRef,
    type_: &str,
    callback: &Callback,
    capture: bool,
) {
    let candidates: Vec<(Rc<Cell<bool>>, Callback)> = cx
        .page
        .listeners
        .borrow()
        .get(&target)
        .map(|list| {
            list.iter()
                .filter(|l| &*l.type_ == type_ && l.capture == capture)
                .filter_map(|l| match &l.kind {
                    ListenerKind::Listener(c) => Some((l.removed.clone(), c.clone())),
                    ListenerKind::Handler(_) => None,
                })
                .collect()
        })
        .unwrap_or_default();
    for (removed, candidate) in candidates {
        if cx.script.same_callback(&candidate, callback) {
            removed.set(true);
            if let Some(list) = cx.page.listeners.borrow_mut().get_mut(&target) {
                list.retain(|l| !l.removed.get());
            }
            return;
        }
    }
}

/// Whether anything listens for `type_` on `target` itself.
pub fn has_listeners(page: &PageState, target: EventTargetRef, type_: &str) -> bool {
    page.listeners.borrow().get(&target).is_some_and(|list| {
        list.iter().any(|l| {
            &*l.type_ == type_
                && match &l.kind {
                    ListenerKind::Listener(_) => true,
                    ListenerKind::Handler(slot) => slot.is_some(),
                }
        })
    })
}

/// The targets an event dispatched at `target` visits, innermost first,
/// each with the target as it is seen from there: from outside a shadow
/// tree, the tree's host stands for what is inside it.
fn event_path(
    page: &PageState,
    target: EventTargetRef,
    type_: &str,
    composed: bool,
    closed: &mut Vec<std::ops::Range<usize>>,
    shadows: &mut Vec<std::ops::Range<usize>>,
) -> Vec<(EventTargetRef, EventTargetRef)> {
    let mut path = page.event_route.take();
    path.push((target, target));
    let EventTargetRef::Node(node) = target else {
        return path;
    };
    let dom = page.dom.borrow();
    if !dom.contains(node) {
        return path;
    }
    if !dom.has_shadow_roots() {
        path.extend(
            dom.ancestors(node)
                .map(|id| (EventTargetRef::Node(id), target)),
        );
        if type_ != "load" && dom.root_of(node) == dom.document() {
            path.push((EventTargetRef::Window, target));
        }
        return path;
    }
    let mut through_slots = Vec::new();
    let mut seen = target;
    let mut at = node;
    loop {
        if let Some(parent) = dom.parent(at) {
            // Slotting changes the propagation path, but leaves the
            // target in its original tree. Remember where to emerge.
            at = if dom
                .element(parent)
                .is_some_and(|el| el.shadow_root.is_some())
                && let Some(slot) = dom.assigned_slot(at)
            {
                through_slots.push(path.len());
                slot
            } else {
                parent
            };
            path.push((EventTargetRef::Node(at), seen));
            continue;
        }
        match dom.kind(at) {
            NodeKind::DocumentFragment(FragmentKind::ShadowRoot { host, open, .. }) => {
                let via_slot = through_slots.pop();
                let start = via_slot.unwrap_or(0);
                while shadows.last().is_some_and(|range| range.start >= start) {
                    shadows.pop();
                }
                shadows.push(start..path.len());
                if !open {
                    closed.push(via_slot.unwrap_or(0)..path.len());
                }
                if via_slot.is_none() {
                    if !composed {
                        break;
                    }
                    seen = EventTargetRef::Node(*host);
                }
                at = *host;
                path.push((EventTargetRef::Node(at), seen));
            }
            // The window is the parent of its document for events, except
            // for `load`.
            NodeKind::Document(_) if at == dom.document() && type_ != "load" => {
                path.push((EventTargetRef::Window, seen));
                break;
            }
            _ => break,
        }
    }
    path
}

#[derive(Clone, Copy)]
struct DispatchEndpoint {
    attribute: ContentAttribute,
    target: EventTargetRef,
    related: Option<EventTargetRef>,
    in_shadow: bool,
}

fn invoke(
    cx: &mut Cx<'_>,
    current: EventTargetRef,
    event: ObjectId,
    type_: &str,
    phase: u16,
    capture: bool,
    endpoint: DispatchEndpoint,
) {
    if !capture && endpoint.attribute != ContentAttribute::None {
        discover_attribute(cx.page, current, type_, endpoint.attribute);
    }
    let listeners: smallvec::SmallVec<[Listener; 1]> = cx
        .page
        .listeners
        .borrow()
        .get(&current)
        .map(|list| {
            list.iter()
                .filter(|l| &*l.type_ == type_ && l.capture == capture)
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    // During a phase with no matching listener there is nobody to
    // observe currentTarget or eventPhase. The final target is restored
    // explicitly at dispatch completion, including retargeting.
    if listeners.is_empty() && prefixed(type_).is_none() {
        return;
    }
    let stopped = cx
        .page
        .with::<Event, _>(event, |e| {
            e.target = Some(endpoint.target);
            if let Some(related) = endpoint.related
                && let EventData::Ui(state) = &mut e.data
            {
                state.related_target = Some(related);
            }
            if e.stop_propagation {
                return true;
            }
            e.phase = phase;
            e.current_target = Some(current);
            false
        })
        .unwrap_or(true);
    if stopped {
        return;
    }
    if let Some(legacy) = prefixed(type_)
        && !has_listeners(cx.page, current, type_)
        && cx.page.try_with::<Event, _>(event, |e| e.trusted) == Some(true)
    {
        if !capture {
            discover_content_handler(cx.page, current, legacy);
        }
        if has_listeners(cx.page, current, legacy) {
            let _ = cx
                .page
                .with::<Event, _>(event, |e| e.type_ = legacy.to_owned());
            invoke(cx, current, event, legacy, phase, capture, endpoint);
            let _ = cx
                .page
                .with::<Event, _>(event, |e| e.type_ = type_.to_owned());
            return;
        }
    }
    for listener in listeners {
        if listener.removed.get() {
            continue;
        }
        let (callback, is_handler) = match listener.kind {
            ListenerKind::Listener(c) => (c, false),
            ListenerKind::Handler(slot) => {
                let Some(callback) = slot.resolve(cx, current, type_) else {
                    continue;
                };
                (callback, true)
            }
        };
        if listener.once {
            listener.removed.set(true);
            if let Some(list) = cx.page.listeners.borrow_mut().get_mut(&current) {
                list.retain(|l| !l.removed.get());
            }
        }

        // A listener inside a shadow tree must not expose its event
        // through the legacy Window slot. Keep an outer invocation live.
        let previous = cx.page.current_event.get();
        if !endpoint.in_shadow {
            cx.page.current_event.set(Some(event));
        }
        let _ = cx
            .page
            .with::<Event, _>(event, |e| e.in_passive_listener = listener.passive);
        // `window.onerror` receives the error's details instead of the
        // event, and cancels by returning true.
        let error_args = (is_handler && current == EventTargetRef::Window && type_ == "error")
            .then(|| error_handler_args(cx.page, event))
            .flatten();
        let result = match &error_args {
            Some(args) => cx.script.call(&callback, &Value::from(current), args),
            None => cx
                .script
                .call(&callback, &Value::from(current), &[Value::Object(event)]),
        };
        let stop = match result {
            Ok(Value::Bool(true)) if error_args.is_some() => cx
                .page
                .with::<Event, _>(event, |e| {
                    e.in_passive_listener = false;
                    e.cancel();
                    e.stop_immediate
                })
                .unwrap_or(true),
            // OnBeforeUnloadEventHandler coerces non-null returns to
            // strings. Only a real BeforeUnloadEvent can be canceled here.
            Ok(value)
                if is_handler && type_ == "beforeunload" && current == EventTargetRef::Window =>
            {
                let _ = cx
                    .page
                    .with::<Event, _>(event, |e| e.in_passive_listener = false);
                if !matches!(value, Value::Null | Value::Undefined) {
                    match cx.script.to_dom_string(&value) {
                        Ok(text) => {
                            let _ = cx.page.with::<Event, _>(event, |e| {
                                if let EventData::BeforeUnload(saved) = &mut e.data {
                                    if saved.is_empty() {
                                        *saved = text;
                                    }
                                    e.cancel();
                                }
                            });
                        }
                        Err(e) => cx.report_exception(&e),
                    }
                }
                cx.page
                    .with::<Event, _>(event, |e| e.stop_immediate)
                    .unwrap_or(true)
            }
            // An event handler returning false cancels the event.
            Ok(Value::Bool(false)) if is_handler && error_args.is_none() => cx
                .page
                .with::<Event, _>(event, |e| {
                    e.in_passive_listener = false;
                    e.cancel();
                    e.stop_immediate
                })
                .unwrap_or(true),
            Ok(_) => cx
                .page
                .with::<Event, _>(event, |e| {
                    e.in_passive_listener = false;
                    e.stop_immediate
                })
                .unwrap_or(true),
            Err(e) => {
                let stop = cx
                    .page
                    .with::<Event, _>(event, |ev| {
                        ev.in_passive_listener = false;
                        ev.listener_failed = true;
                        ev.stop_immediate
                    })
                    .unwrap_or(true);
                cx.report_exception(&e);
                stop
            }
        };
        cx.page.current_event.set(previous);
        if stop {
            break;
        }
    }
}

/// Dispatches `event` at `target`. Returns `false` if it was canceled.
pub fn dispatch(cx: &mut Cx<'_>, target: EventTargetRef, event: ObjectId) -> bool {
    dispatch_path(cx, target, event, &[])
}

/// Requests retain their original target while propagating through their
/// transaction and connection. A thrown listener has a distinct default
/// action from an uncanceled constraint error.
pub fn dispatch_database_event(
    cx: &mut Cx<'_>,
    target: ObjectId,
    event: ObjectId,
    parents: &[ObjectId],
) -> (bool, bool) {
    let parents: Vec<_> = parents
        .iter()
        .copied()
        .map(EventTargetRef::Object)
        .collect();
    let proceed = dispatch_path(cx, EventTargetRef::Object(target), event, &parents);
    let threw = cx
        .page
        .try_with::<Event, _>(event, |e| e.listener_failed)
        .unwrap_or(false);
    (proceed, threw)
}

struct LightRoute {
    index: usize,
    current: EventTargetRef,
    callback: Option<Callback>,
    phase: u16,
    count: usize,
}

/// The event and listener map are borrowed together only until the first
/// callback. Keep the actual path on the event for composedPath and for
/// listeners added while dispatching. No type string or listener vector
/// is copied for a single ordinary listener.
fn light_route(page: &PageState, node: NodeId, e: &mut Event) -> Option<LightRoute> {
    let listeners = page.listeners.borrow();
    if listeners.is_empty() {
        return None;
    }
    let dom = page.dom.borrow();
    let target = EventTargetRef::Node(node);
    let sole = (listeners.len() == 1 && listeners.capacity() <= 32)
        .then(|| listeners.iter().next().unwrap());
    let window = (dom.root_of(node) == dom.document() && e.type_ != "load")
        .then_some(EventTargetRef::Window);
    let mut path = page.event_targets.take();
    let mut first = None;
    for current in std::iter::once(target)
        .chain(dom.ancestors(node).map(EventTargetRef::Node))
        .chain(window)
    {
        if first.is_none() && (e.bubbles || current == target) {
            let list = match sole {
                Some((key, list)) => (*key == current).then_some(list),
                None => listeners.get(&current),
            };
            if let Some(list) = list {
                first = Some((path.len(), current, list));
            }
        }
        path.push(current);
    }
    let Some((index, current, list)) = first else {
        path.clear();
        if path.capacity() <= 256 {
            page.event_targets.set(path);
        }
        return None;
    };
    let phase = if index == 0 {
        PHASE_AT_TARGET
    } else {
        PHASE_BUBBLING
    };
    let callback = if let [listener] = list.as_slice()
        && let ListenerKind::Listener(callback) = &listener.kind
        && !listener.once
        && !listener.passive
        && !listener.capture
        && !listener.removed.get()
        && &*listener.type_ == e.type_
        && !e.stop_propagation
        && !e.in_passive_listener
    {
        e.phase = phase;
        e.current_target = Some(current);
        Some(callback.clone())
    } else {
        None
    };
    e.path = path;
    Some(LightRoute {
        index,
        current,
        callback,
        phase,
        count: e.path.len(),
    })
}

fn light_dispatch(
    cx: &mut Cx<'_>,
    target: EventTargetRef,
    event: ObjectId,
    route: LightRoute,
    bubbles: bool,
) -> bool {
    let LightRoute {
        index,
        current,
        callback,
        phase,
        count,
    } = route;
    let endpoint = DispatchEndpoint {
        attribute: ContentAttribute::None,
        target,
        related: None,
        in_shadow: false,
    };
    cx.pin(event);
    // initEvent and initCustomEvent cannot change the type during dispatch.
    let page = cx.page;
    let event_type = || {
        page.try_with::<Event, _>(event, |e| e.type_.clone())
            .unwrap_or_default()
    };
    let mut name = None;
    if let Some(callback) = callback {
        let previous = cx.page.current_event.replace(Some(event));
        if let Err(error) =
            cx.script
                .call(&callback, &Value::from(current), &[Value::Object(event)])
        {
            cx.page
                .try_with::<Event, _>(event, |e| e.listener_failed = true);
            cx.report_exception(&error);
        }
        cx.page.current_event.set(previous);
    } else {
        invoke(
            cx,
            current,
            event,
            name.get_or_insert_with(event_type),
            phase,
            false,
            endpoint,
        );
    }
    // The first listener may have moved the target, removed itself,
    // or added a listener farther up the original path.
    let more = bubbles && index + 1 < count && {
        let listeners = cx.page.listeners.borrow();
        !listeners.is_empty() && (listeners.len() > 1 || !listeners.contains_key(&current))
    };
    if more {
        let name = name.get_or_insert_with(event_type);
        for i in index + 1..count {
            let Ok(next) = cx.page.with::<Event, _>(event, |e| e.path[i]) else {
                break;
            };
            invoke(cx, next, event, name, PHASE_BUBBLING, false, endpoint);
        }
    }
    let (canceled, mut path) = cx
        .page
        .try_with::<Event, _>(event, |e| {
            (finish_light_dispatch(e), std::mem::take(&mut e.path))
        })
        .unwrap_or_default();
    cx.unpin(event);
    if path.capacity() <= 256 {
        path.clear();
        cx.page.event_targets.set(path);
    }
    !canceled
}

fn finish_light_dispatch(e: &mut Event) -> bool {
    e.phase = PHASE_NONE;
    e.current_target = None;
    e.dispatching = false;
    e.stop_propagation = false;
    e.stop_immediate = false;
    e.canceled
}

fn dispatch_path(
    cx: &mut Cx<'_>,
    target: EventTargetRef,
    event: ObjectId,
    parents: &[EventTargetRef],
) -> bool {
    enum Route {
        Light(LightRoute, bool),
        Finished(bool),
        Full(String, bool, bool, Option<EventTargetRef>),
    }
    let route = cx.page.try_with::<Event, _>(event, |e| {
        e.dispatching = true;
        e.listener_failed = false;
        e.target = Some(target);
        if let EventTargetRef::Node(node) = target
            && matches!(e.data, EventData::None)
            && parents.is_empty()
            && !cx.page.capture_registered.get()
            && !cx.dom().has_shadow_roots()
            && content_attribute(&e.type_) == ContentAttribute::None
            && prefixed(&e.type_).is_none()
            && cx.dom().contains(node)
        {
            return match light_route(cx.page, node, e) {
                Some(route) => Route::Light(route, e.bubbles),
                None => Route::Finished(!finish_light_dispatch(e)),
            };
        }
        let related = match &e.data {
            EventData::Ui(state) => state.related_target,
            _ => None,
        };
        Route::Full(e.type_.clone(), e.bubbles, e.composed, related)
    });
    let (type_, bubbles, composed, related) = match route {
        Some(Route::Light(route, bubbles)) => {
            return light_dispatch(cx, target, event, route, bubbles);
        }
        Some(Route::Finished(proceed)) => return proceed,
        None => return true,
        Some(Route::Full(name, bubbles, composed, related)) => (name, bubbles, composed, related),
    };
    // A trusted window load or unload has the document as its legacy
    // target override. The listener and propagation path stay on Window.
    let legacy_target = if target == EventTargetRef::Window
        && matches!(type_.as_str(), "load" | "unload")
        && cx.page.frames.id().is_some()
        && cx
            .page
            .try_with(event, |e: &mut Event| e.trusted)
            .unwrap_or(false)
    {
        Some(EventTargetRef::Node(cx.dom().document()))
    } else {
        None
    };
    let mut closed_ranges = Vec::new();
    let mut shadows = Vec::new();
    let mut path = event_path(
        cx.page,
        target,
        &type_,
        composed,
        &mut closed_ranges,
        &mut shadows,
    );
    path.extend(parents.iter().copied().map(|ancestor| (ancestor, target)));
    if composed && let EventTargetRef::Node(node) = target {
        let source =
            cx.page
                .try_with(event, |e: &mut Event| match e.data {
                    EventData::Toggle { source, .. }
                    | EventData::ConstructedOverlay { source, .. } => source,
                    EventData::Command { source, .. } => Some(source),
                    _ => None,
                })
                .flatten();
        if let Some(source) = source
            && source != node
        {
            let dom = cx.dom();
            // An invocation entirely inside one shadow tree must not
            // bubble or capture through the common retargeted host.
            // Once the adjusted endpoints coincide, the remaining
            // ancestors cannot observe the transition.
            if let Some(end) = path.iter().position(|&(current, seen)| {
                let observer = if let EventTargetRef::Node(id) = current {
                    Some(id)
                } else {
                    None
                };
                seen == EventTargetRef::Node(dom.retarget(source, observer))
            }) {
                path.truncate(end);
            }
        }
    }
    // Snapshot both endpoints before listeners can move either node.
    // Ancestors seeing the same adjusted endpoints do not get a
    // transition which took place entirely within a shadow tree.
    let adjusted = if let Some(EventTargetRef::Node(other)) = related {
        let d = cx.dom();
        let mut items = Vec::new();
        for &(current, seen) in &path {
            let observer = match current {
                EventTargetRef::Node(n) => Some(n),
                _ => None,
            };
            let adjusted = EventTargetRef::Node(d.retarget(other, observer));
            // Dispatch when both endpoints start on the same node, but
            // stop as soon as crossing a shadow boundary hides that node.
            if seen == adjusted && (related != Some(target) || seen != target) {
                break;
            }
            items.push(adjusted);
        }
        path.truncate(items.len());
        items
    } else {
        Vec::new()
    };
    let attribute = content_attribute(&type_);
    let endpoint = |index: usize, seen| DispatchEndpoint {
        attribute,
        target: legacy_target.unwrap_or(seen),
        related: adjusted.get(index).copied(),
        in_shadow: shadows
            .get(shadows.partition_point(|s| s.end <= index))
            .is_some_and(|s| s.contains(&index)),
    };
    let _ = cx.page.with::<Event, _>(event, |e| {
        e.path = cx.page.event_targets.take();
        e.path.extend(path.iter().map(|(t, _)| *t));
        e.closed_ranges = closed_ranges;
    });
    cx.pin(event);
    // A target inside a shadow tree is not told of afterwards.
    let in_shadow = path.last().is_none_or(|&(_,seen)|{
        let d=cx.dom();
        if !d.has_shadow_roots() {
            return false;
        }
        let hidden=|target|matches!(target,EventTargetRef::Node(id) if d.contains(id) && d.shadow_host(d.root_of(id)).is_some());
        hidden(seen)||adjusted.last().is_some_and(|&other|hidden(other))
    });

    let has_prefixed = prefixed(&type_).is_some();
    // Capture: outermost to innermost. The target itself only runs its
    // capturing listeners here. At each step the target is the one seen
    // from there.
    // No script can install the first capturing listener until a handler
    // runs. Once any has been registered, always check the live list at
    // each endpoint, including any additions during propagation.
    if cx.page.capture_registered.get() {
        for (i, &(current, seen)) in path.iter().enumerate().rev() {
            if !has_prefixed && !cx.page.listeners.borrow().contains_key(&current) {
                continue;
            }
            let phase = if seen == current {
                PHASE_AT_TARGET
            } else {
                PHASE_CAPTURING
            };
            invoke(cx, current, event, &type_, phase, true, endpoint(i, seen));
        }
    }
    // Bubble: innermost to outermost.
    for (i, &(current, seen)) in path.iter().enumerate() {
        let at_target = seen == current;
        // An event that does not bubble still reaches the targets it is
        // retargeted to.
        if i > 0 && !bubbles && !at_target {
            continue;
        }
        // A listener on a descendant can add a handler attribute before
        // propagation reaches its ancestor. Check the latch at each stop.
        if !has_prefixed
            && !cx.page.listeners.borrow().contains_key(&current)
            && (attribute == ContentAttribute::None || !cx.dom().has_on_attrs())
        {
            continue;
        }
        let phase = if at_target {
            PHASE_AT_TARGET
        } else {
            PHASE_BUBBLING
        };
        invoke(cx, current, event, &type_, phase, false, endpoint(i, seen));
    }

    let canceled = cx
        .page
        .with::<Event, _>(event, |e| {
            e.phase = PHASE_NONE;
            e.current_target = None;
            if let Some(&(_, seen)) = path.last() {
                e.target = Some(legacy_target.unwrap_or(seen));
            }
            if let Some(&related) = adjusted.last()
                && let EventData::Ui(state) = &mut e.data
            {
                state.related_target = Some(related);
            }
            let mut targets = std::mem::take(&mut e.path);
            if targets.capacity() <= 256 {
                targets.clear();
                cx.page.event_targets.set(targets);
            }
            e.closed_ranges.clear();
            if in_shadow {
                e.target = None;
                if let EventData::Ui(state) = &mut e.data {
                    state.related_target = None;
                }
            }
            e.dispatching = false;
            e.stop_propagation = false;
            e.stop_immediate = false;
            e.canceled
        })
        .unwrap_or(false);
    if path.capacity() <= 256 {
        path.clear();
        cx.page.event_route.set(path);
    }
    cx.unpin(event);
    !canceled
}

/// A complete data block from an EventSource connection.
pub fn server_message(
    cx: &mut Cx<'_>,
    target: EventTargetRef,
    kind: String,
    data: String,
    origin: String,
    last_event_id: String,
) {
    let mut event = Event::new(kind, false, false, cx.page.clock.peek());
    event.trusted = true;
    event.iface = InterfaceId::MessageEvent;
    event.data = EventData::Message {
        data: Value::String(data),
        origin,
        last_event_id,
        source: None,
        ports: vec![],
    };
    let id = cx.page.alloc(event);
    cx.pin(id);
    dispatch(cx, target, id);
    cx.unpin(id);
}

/// Creates a trusted event of the base `Event` interface.
pub fn create_event(page: &PageState, type_: &str, bubbles: bool, cancelable: bool) -> ObjectId {
    let mut event = Event::new(type_, bubbles, cancelable, page.clock.peek());
    event.trusted = true;
    event.data = match type_ {
        "pagehide" | "pageshow" => EventData::PageTransition { persisted: false },
        "beforeunload" => EventData::BeforeUnload(String::new()),
        _ => EventData::None,
    };
    page.alloc(event)
}

/// Creates and dispatches a trusted event. Returns `false` if canceled.
pub fn fire(
    cx: &mut Cx<'_>,
    target: EventTargetRef,
    type_: &str,
    bubbles: bool,
    cancelable: bool,
) -> bool {
    let event = create_event(cx.page, type_, bubbles, cancelable);
    // Pin across the dispatch so that unpinning afterwards frees the event
    // when script never saw it.
    cx.pin(event);
    let result = dispatch(cx, target, event);
    cx.unpin(event);
    result
}

// ---------------------------------------------------------------- bindings

impl web::EventTargetImpl for Web {
    fn add_event_listener(
        cx: &mut Cx<'_>,
        this: EventTargetRef,
        type_: String,
        callback: Option<Callback>,
        options: web::AddEventListenerOptionsOrBoolean,
    ) -> Fallible<()> {
        let Some(callback) = callback else {
            return Ok(());
        };
        let (capture, once, passive, signal) = match options {
            web::AddEventListenerOptionsOrBoolean::Boolean(capture) => {
                (capture, false, false, None)
            }
            web::AddEventListenerOptionsOrBoolean::AddEventListenerOptions(o) => {
                let passive = o
                    .passive
                    .unwrap_or_else(|| default_passive(cx, this, &type_));
                (o.capture, o.once, passive, o.signal)
            }
        };
        // A listener tied to an aborted signal is never added.
        if signal.is_some_and(|s| crate::abort::abort_reason(cx.page, s).is_some()) {
            return Ok(());
        }
        let removed = add_listener(cx, this, &type_, callback, capture, once, passive);
        if let (Some(signal), Some(removed)) = (signal, removed) {
            crate::abort::add_algorithm(
                cx.page,
                signal,
                Rc::new(move |cx, _reason| {
                    removed.set(true);
                    if let Some(list) = cx.page.listeners.borrow_mut().get_mut(&this) {
                        list.retain(|l| !l.removed.get());
                    }
                }),
            );
        }
        Ok(())
    }

    fn remove_event_listener(
        cx: &mut Cx<'_>,
        this: EventTargetRef,
        type_: String,
        callback: Option<Callback>,
        options: web::EventListenerOptionsOrBoolean,
    ) -> Fallible<()> {
        let Some(callback) = callback else {
            return Ok(());
        };
        let capture = match options {
            web::EventListenerOptionsOrBoolean::Boolean(capture) => capture,
            web::EventListenerOptionsOrBoolean::EventListenerOptions(o) => o.capture,
        };
        remove_listener(cx, this, &type_, &callback, capture);
        Ok(())
    }

    fn dispatch_event(cx: &mut Cx<'_>, this: EventTargetRef, event: ObjectId) -> Fallible<bool> {
        let ready = cx.page.with::<Event, _>(event, |e| {
            if e.dispatching || !e.initialized {
                return None;
            }
            e.trusted = false;
            let mouse = matches!(
                e.iface,
                InterfaceId::MouseEvent | InterfaceId::PointerEvent | InterfaceId::WheelEvent
            );
            Some((mouse && e.type_ == "click", e.bubbles))
        })?;
        let Some((activation, bubbles)) = ready else {
            return Err(Exception::invalid_state(
                "The event is already being dispatched or is not initialized",
            ));
        };
        // A click `MouseEvent` runs activation behavior, whoever sends it.
        if activation && let EventTargetRef::Node(el) = this {
            return Ok(crate::activation::dispatch_click(cx, el, event, bubbles));
        }
        Ok(dispatch(cx, this, event))
    }

    fn constructor(cx: &mut Cx<'_>) -> Fallible<EventTargetRef> {
        Ok(EventTargetRef::Object(cx.page.alloc(EventTargetObject)))
    }
}

fn get<R>(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&mut Event) -> R) -> Fallible<R> {
    cx.page.with::<Event, _>(this, f)
}

impl web::EventImpl for Web {
    fn type_(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        get(cx, this, |e| e.type_.clone())
    }

    fn target(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<EventTargetRef>> {
        get(cx, this, |e| e.target)
    }

    fn src_element(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<EventTargetRef>> {
        get(cx, this, |e| e.target)
    }

    fn current_target(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<EventTargetRef>> {
        get(cx, this, |e| e.current_target)
    }

    fn composed_path(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<EventTargetRef>> {
        get(cx, this, |e| {
            if e.closed_ranges.is_empty() {
                return e.path.clone();
            }
            let Some(index) = e.path.iter().position(|&t| Some(t) == e.current_target) else {
                return Vec::new();
            };
            // Closed subtrees end in path order and can only nest or
            // be disjoint. Walk outwards-to-inwards once, jumping over
            // hidden spans. Slotted light children precede those spans.
            let mut out = Vec::with_capacity(e.path.len());
            let mut end = e.path.len();
            for span in e.closed_ranges.iter().rev() {
                if span.start >= end || span.contains(&index) {
                    continue;
                }
                let start = span.end.min(end);
                out.extend(e.path[start..end].iter().rev().copied());
                end = span.start;
            }
            out.extend(e.path[..end].iter().rev().copied());
            out.reverse();
            out
        })
    }

    fn event_phase(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u16> {
        get(cx, this, |e| e.phase)
    }

    fn stop_propagation(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        get(cx, this, |e| e.stop_propagation = true)
    }

    fn cancel_bubble(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        get(cx, this, |e| e.stop_propagation)
    }

    fn set_cancel_bubble(cx: &mut Cx<'_>, this: ObjectId, value: bool) -> Fallible<()> {
        get(cx, this, |e| {
            if value {
                e.stop_propagation = true;
            }
        })
    }

    fn stop_immediate_propagation(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        get(cx, this, |e| {
            e.stop_propagation = true;
            e.stop_immediate = true;
        })
    }

    fn bubbles(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        get(cx, this, |e| e.bubbles)
    }

    fn cancelable(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        get(cx, this, |e| e.cancelable)
    }

    fn return_value(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        get(cx, this, |e| !e.canceled)
    }

    fn set_return_value(cx: &mut Cx<'_>, this: ObjectId, value: bool) -> Fallible<()> {
        get(cx, this, |e| {
            if !value {
                e.cancel();
            }
        })
    }

    fn prevent_default(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        get(cx, this, Event::cancel)
    }

    fn default_prevented(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        get(cx, this, |e| e.canceled)
    }

    fn composed(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        get(cx, this, |e| e.composed)
    }

    fn is_trusted(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        get(cx, this, |e| e.trusted)
    }

    fn time_stamp(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        get(cx, this, |e| e.time_stamp)
    }

    fn init_event(
        cx: &mut Cx<'_>,
        this: ObjectId,
        type_: String,
        bubbles: bool,
        cancelable: bool,
    ) -> Fallible<()> {
        get(cx, this, |e| initialize(e, type_, bubbles, cancelable))
    }

    fn constructor(
        cx: &mut Cx<'_>,
        type_: String,
        event_init_dict: web::EventInit,
    ) -> Fallible<ObjectId> {
        let mut event = Event::new(
            type_,
            event_init_dict.bubbles,
            event_init_dict.cancelable,
            cx.page.clock.now(),
        );
        event.composed = event_init_dict.composed;
        Ok(cx.page.alloc(event))
    }
}

/// <https://dom.spec.whatwg.org/#concept-event-initialize>, as used by the
/// legacy `init*Event` methods.
pub(crate) fn initialize(e: &mut Event, type_: String, bubbles: bool, cancelable: bool) {
    if e.dispatching {
        return;
    }
    e.initialized = true;
    e.stop_propagation = false;
    e.stop_immediate = false;
    e.canceled = false;
    e.trusted = false;
    e.target = None;
    e.type_ = type_;
    e.bubbles = bubbles;
    e.cancelable = cancelable;
}

/// An uninitialized event, as `document.createEvent` returns.
pub(crate) fn uninitialized_event(page: &PageState, iface: InterfaceId) -> ObjectId {
    let mut event = Event::new("", false, false, page.clock.now());
    event.iface = iface;
    event.data = match iface {
        InterfaceId::StorageEvent => EventData::Storage {
            key: None,
            old_value: None,
            new_value: None,
            url: String::new(),
            storage_area: None,
        },
        InterfaceId::MessageEvent => EventData::Message {
            data: Value::Null,
            origin: String::new(),
            last_event_id: String::new(),
            source: None,
            ports: Vec::new(),
        },
        _ => EventData::None,
    };
    if iface.is_a(InterfaceId::UIEvent) {
        event.data = EventData::Ui(Box::default());
    }
    event.initialized = false;
    page.alloc(event)
}

impl web::CustomEventImpl for Web {
    fn detail(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Value> {
        get(cx, this, |e| e.detail.clone())
    }

    fn init_custom_event(
        cx: &mut Cx<'_>,
        this: ObjectId,
        type_: String,
        bubbles: bool,
        cancelable: bool,
        detail: Value,
    ) -> Fallible<()> {
        get(cx, this, |e| {
            if !e.dispatching {
                initialize(e, type_, bubbles, cancelable);
                e.detail = if matches!(detail, Value::Undefined) {
                    Value::Null
                } else {
                    detail
                };
            }
        })
    }

    fn constructor(
        cx: &mut Cx<'_>,
        type_: String,
        event_init_dict: web::CustomEventInit,
    ) -> Fallible<ObjectId> {
        let mut event = Event::new(
            type_,
            event_init_dict.bubbles,
            event_init_dict.cancelable,
            cx.page.clock.peek(),
        );
        event.iface = InterfaceId::CustomEvent;
        event.composed = event_init_dict.composed;
        event.detail = event_init_dict.detail;
        Ok(cx.page.alloc(event))
    }
}

// ---- error reporting -------------------------------------------------------

/// The arguments `window.onerror` is called with, if `event` is an
/// `ErrorEvent`.
fn error_handler_args(page: &PageState, event: ObjectId) -> Option<Vec<Value>> {
    page.try_with::<Event, _>(event, |e| match &e.data {
        EventData::Error {
            message,
            filename,
            lineno,
            colno,
            error,
        } => Some(vec![
            Value::String(message.clone()),
            Value::String(filename.clone()),
            Value::Number(f64::from(*lineno)),
            Value::Number(f64::from(*colno)),
            error.clone(),
        ]),
        _ => None,
    })
    .flatten()
}

/// Reports an uncaught exception
/// (<https://html.spec.whatwg.org/multipage/#report-an-exception>): an
/// `error` event at the window, then a console message unless a handler
/// cancelled the event.
pub fn report_exception(cx: &mut Cx<'_>, exception: &Exception) {
    let text = format!("Uncaught {}", cx.script.describe_exception(exception));
    report_with_message(cx, exception, text);
}

pub(crate) fn report_with_message(cx: &mut Cx<'_>, exception: &Exception, text: String) {
    let worker = cx.page.workers.role().is_some();
    if !worker {
        cx.page.errors.borrow_mut().push(text.clone());
    }
    let site = cx.page.workers.error_site.borrow_mut().take();
    let site = if worker {
        cx.script.exception_site(exception).or(site)
    } else {
        site
    };

    // An exception thrown while one is being reported is only logged.
    let handled = if cx.page.reporting_error.replace(true) {
        false
    } else {
        let mut event = Event::new("error", false, true, cx.page.clock.peek());
        event.iface = InterfaceId::ErrorEvent;
        event.trusted = true;
        event.data = EventData::Error {
            message: text.lines().next().unwrap_or_default().to_string(),
            filename: site
                .as_ref()
                .map_or_else(|| cx.page.url.borrow().to_string(), |s| s.url.clone()),
            lineno: site.as_ref().map_or(0, |s| s.line),
            colno: site.as_ref().map_or(0, |s| s.column),
            error: match exception {
                Exception::Thrown(root) => Value::Opaque(root.clone()),
                Exception::Value(value) => value.clone(),
                _ => Value::Undefined,
            },
        };
        let event = cx.page.alloc(event);
        let proceed = dispatch(cx, EventTargetRef::Window, event);
        cx.page.reporting_error.set(false);
        !proceed
    };
    if !handled {
        if worker {
            cx.page.errors.borrow_mut().push(text.clone());
        }
        cx.page.log(crate::page::ConsoleLevel::Error, text);
        if cx.page.config.inspector_console {
            let exception = match exception {
                Exception::Thrown(root) => Value::Opaque(root.clone()),
                Exception::Value(v) => v.clone(),
                _ => Value::String(cx.script.describe_exception(exception)),
            };
            cx.page.inspector_arguments(&[exception], true);
        }
    }
}

/// Fires `unhandledrejection` at the window for a rejected promise nobody
/// handled. Returns `false` if a listener cancelled the event, in which
/// case the rejection counts as handled.
pub fn report_unhandled_rejection(cx: &mut Cx<'_>, promise: Value, reason: Value) -> bool {
    let mut event = Event::new("unhandledrejection", false, true, cx.page.clock.peek());
    event.iface = InterfaceId::PromiseRejectionEvent;
    event.trusted = true;
    event.data = EventData::PromiseRejection { promise, reason };
    let event = cx.page.alloc(event);
    dispatch(cx, EventTargetRef::Window, event)
}

/// A handler was attached after this rejection was reported. Unlike
/// the first event, this notification has no default action to cancel.
pub fn report_handled_rejection(cx: &mut Cx<'_>, promise: Value, reason: Value) {
    let mut event = Event::new("rejectionhandled", false, false, cx.page.clock.peek());
    event.iface = InterfaceId::PromiseRejectionEvent;
    event.trusted = true;
    event.data = EventData::PromiseRejection { promise, reason };
    let event = cx.page.alloc(event);
    dispatch(cx, EventTargetRef::Window, event);
}

fn derived_event(
    cx: &Cx<'_>,
    iface: InterfaceId,
    type_: String,
    flags: (bool, bool, bool),
    data: EventData,
) -> ObjectId {
    let (bubbles, cancelable, composed) = flags;
    let mut event = Event::new(type_, bubbles, cancelable, cx.page.clock.now());
    event.iface = iface;
    event.composed = composed;
    event.data = data;
    cx.page.alloc(event)
}

impl web::ErrorEventImpl for Web {
    fn message(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        get(cx, this, |e| match &e.data {
            EventData::Error { message, .. } => message.clone(),
            _ => String::new(),
        })
    }

    fn filename(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        get(cx, this, |e| match &e.data {
            EventData::Error { filename, .. } => filename.clone(),
            _ => String::new(),
        })
    }

    fn lineno(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        get(cx, this, |e| match &e.data {
            EventData::Error { lineno, .. } => *lineno,
            _ => 0,
        })
    }

    fn colno(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        get(cx, this, |e| match &e.data {
            EventData::Error { colno, .. } => *colno,
            _ => 0,
        })
    }

    fn error(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Value> {
        get(cx, this, |e| match &e.data {
            EventData::Error { error, .. } => error.clone(),
            _ => Value::Undefined,
        })
    }

    fn constructor(
        cx: &mut Cx<'_>,
        type_: String,
        init: web::ErrorEventInit,
    ) -> Fallible<ObjectId> {
        Ok(derived_event(
            cx,
            InterfaceId::ErrorEvent,
            type_,
            (init.bubbles, init.cancelable, init.composed),
            EventData::Error {
                message: init.message,
                filename: init.filename,
                lineno: init.lineno,
                colno: init.colno,
                error: init.error,
            },
        ))
    }
}

impl web::PromiseRejectionEventImpl for Web {
    fn promise(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Value> {
        get(cx, this, |e| match &e.data {
            EventData::PromiseRejection { promise, .. } => promise.clone(),
            _ => Value::Undefined,
        })
    }

    fn reason(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Value> {
        get(cx, this, |e| match &e.data {
            EventData::PromiseRejection { reason, .. } => reason.clone(),
            _ => Value::Undefined,
        })
    }

    fn constructor(
        cx: &mut Cx<'_>,
        type_: String,
        init: web::PromiseRejectionEventInit,
    ) -> Fallible<ObjectId> {
        Ok(derived_event(
            cx,
            InterfaceId::PromiseRejectionEvent,
            type_,
            (init.bubbles, init.cancelable, init.composed),
            EventData::PromiseRejection {
                promise: init.promise,
                reason: init.reason,
            },
        ))
    }
}

impl web::HashChangeEventImpl for Web {
    fn old_url(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        get(cx, this, |e| match &e.data {
            EventData::HashChange { old_url, .. } => old_url.clone(),
            _ => String::new(),
        })
    }

    fn new_url(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        get(cx, this, |e| match &e.data {
            EventData::HashChange { new_url, .. } => new_url.clone(),
            _ => String::new(),
        })
    }

    fn constructor(
        cx: &mut Cx<'_>,
        type_: String,
        init: web::HashChangeEventInit,
    ) -> Fallible<ObjectId> {
        Ok(derived_event(
            cx,
            InterfaceId::HashChangeEvent,
            type_,
            (init.bubbles, init.cancelable, init.composed),
            EventData::HashChange {
                old_url: init.old_url,
                new_url: init.new_url,
            },
        ))
    }
}

/// Reinitialize a legacy storage event without changing an event
/// during dispatch. Balance the JS object handles held by its payload.
pub fn init_storage(
    cx: &mut Cx<'_>,
    id: ObjectId,
    kind: String,
    init: web::StorageEventInit,
) -> Fallible<()> {
    let area = init.storage_area;
    let old = cx.page.with::<Event, _>(id, |e| {
        if e.dispatching {
            return None;
        }
        let before = match &e.data {
            EventData::Storage { storage_area, .. } => *storage_area,
            _ => None,
        };
        initialize(e, kind, init.bubbles, init.cancelable);
        e.data = EventData::Storage {
            key: init.key,
            old_value: init.old_value,
            new_value: init.new_value,
            url: init.url,
            storage_area: area,
        };
        Some(before)
    })?;
    if let Some(previous) = old {
        if let Some(id) = area {
            cx.pin(id);
        }
        if let Some(id) = previous {
            cx.unpin(id);
        }
    }
    Ok(())
}

impl web::StorageEventImpl for Web {
    fn key(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<String>> {
        get(cx, this, |e| match &e.data {
            EventData::Storage { key, .. } => key.clone(),
            _ => None,
        })
    }

    fn old_value(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<String>> {
        get(cx, this, |e| match &e.data {
            EventData::Storage { old_value, .. } => old_value.clone(),
            _ => None,
        })
    }

    fn new_value(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<String>> {
        get(cx, this, |e| match &e.data {
            EventData::Storage { new_value, .. } => new_value.clone(),
            _ => None,
        })
    }

    fn url(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        get(cx, this, |e| match &e.data {
            EventData::Storage { url, .. } => url.clone(),
            _ => String::new(),
        })
    }

    fn storage_area(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<ObjectId>> {
        get(cx, this, |e| match &e.data {
            EventData::Storage { storage_area, .. } => *storage_area,
            _ => None,
        })
    }

    fn constructor(
        cx: &mut Cx<'_>,
        type_: String,
        init: web::StorageEventInit,
    ) -> Fallible<ObjectId> {
        if let Some(area) = init.storage_area {
            cx.pin(area);
        }
        Ok(derived_event(
            cx,
            InterfaceId::StorageEvent,
            type_,
            (init.bubbles, init.cancelable, init.composed),
            EventData::Storage {
                key: init.key,
                old_value: init.old_value,
                new_value: init.new_value,
                url: init.url,
                storage_area: init.storage_area,
            },
        ))
    }
}

impl web::PopStateEventImpl for Web {
    fn state(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Value> {
        get(cx, this, |e| match &e.data {
            EventData::PopState { state, .. } => state.clone(),
            _ => Value::Null,
        })
    }

    fn has_ua_visual_transition(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        get(cx, this, |e| {
            matches!(
                e.data,
                EventData::PopState {
                    has_ua_visual_transition: true,
                    ..
                }
            )
        })
    }

    fn constructor(
        cx: &mut Cx<'_>,
        type_: String,
        init: web::PopStateEventInit,
    ) -> Fallible<ObjectId> {
        Ok(derived_event(
            cx,
            InterfaceId::PopStateEvent,
            type_,
            (init.bubbles, init.cancelable, init.composed),
            EventData::PopState {
                state: init.state,
                has_ua_visual_transition: init.has_ua_visual_transition,
            },
        ))
    }
}

/// Creates a `ProgressEvent`.
pub fn progress_event(cx: &Cx<'_>, type_: &str, loaded: f64, total: Option<f64>) -> ObjectId {
    let mut event = Event::new(type_, false, false, cx.page.clock.peek());
    event.iface = InterfaceId::ProgressEvent;
    event.trusted = true;
    event.data = EventData::Progress {
        length_computable: total.is_some(),
        loaded,
        total: total.unwrap_or(0.0),
    };
    cx.page.alloc(event)
}

impl web::ProgressEventImpl for Web {
    fn length_computable(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        get(cx, this, |e| match &e.data {
            EventData::Progress {
                length_computable, ..
            } => *length_computable,
            _ => false,
        })
    }

    fn loaded(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        get(cx, this, |e| match &e.data {
            EventData::Progress { loaded, .. } => *loaded,
            _ => 0.0,
        })
    }

    fn total(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        get(cx, this, |e| match &e.data {
            EventData::Progress { total, .. } => *total,
            _ => 0.0,
        })
    }

    fn constructor(
        cx: &mut Cx<'_>,
        type_: String,
        init: web::ProgressEventInit,
    ) -> Fallible<ObjectId> {
        Ok(derived_event(
            cx,
            InterfaceId::ProgressEvent,
            type_,
            (init.bubbles, init.cancelable, init.composed),
            EventData::Progress {
                length_computable: init.length_computable,
                loaded: init.loaded,
                total: init.total,
            },
        ))
    }
}
