//! `Window` and the objects reachable from it that have no tree of their
//! own: `Location`, `Navigator`, `Performance`, `Storage`.

use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use catpaw_dom::NodeId;
use catpaw_js::{Callback, Exception, Fallible, ObjectId, PromiseRef, Value, WindowRef};
use url::Url;

use crate::event_loop::{self, TimerAction};
use crate::generated::{self as web, StringOrFunction};
use crate::page::{
    ConsoleLevel, Cx, DialogAnswer, DialogRecord, NavigationRequest, PageState, Singletons,
};
use crate::{Web, performance, platform_object};

pub struct LocationObject(
    pub(crate) Option<crate::frames::FrameId>,
    pub(crate) u64,
    pub(crate) Option<Url>,
);
platform_object!(LocationObject, Location);

pub struct NavigatorObject;
platform_object!(NavigatorObject, Navigator);

pub struct PerformanceObject;
platform_object!(PerformanceObject, Performance);

/// `localStorage` (area 0) or `sessionStorage` (area 1).
pub struct StorageObject {
    area: usize,
}
platform_object!(StorageObject, Storage);

/// Returns the page-wide object in `slot`, creating and pinning it on first
/// use so that script always sees the same object.
pub(crate) fn singleton(
    cx: &mut Cx<'_>,
    slot: fn(&mut Singletons) -> &mut Option<ObjectId>,
    make: impl FnOnce(&PageState) -> ObjectId,
) -> ObjectId {
    if let Some(id) = *slot(&mut cx.page.singletons.borrow_mut()) {
        return id;
    }
    let id = make(cx.page);
    *slot(&mut cx.page.singletons.borrow_mut()) = Some(id);
    cx.pin(id);
    id
}

pub(crate) fn location(cx: &mut Cx<'_>) -> ObjectId {
    singleton(
        cx,
        |s| &mut s.location,
        |page| page.alloc(LocationObject(None, 0, None)),
    )
}

/// Answers a dialog by the policy of the page's frame tree (dismissed
/// unless the embedder said otherwise) and records it.
fn dialog(cx: &mut Cx<'_>, kind: &'static str, message: String, default: &str) -> DialogAnswer {
    cx.page
        .log(ConsoleLevel::Info, format!("[{kind}] {message}"));
    let policy = cx.page.frames.tree().borrow().dialog_policy.clone();
    let callback = cx.page.dialog_callback.borrow().clone();
    let answer = if let Some(callback) = callback {
        callback(kind, &message, default)
    } else {
        match (kind, policy.accept) {
            ("alert", _) => DialogAnswer::Dismissed,
            (_, false) => DialogAnswer::Dismissed,
            ("prompt", true) => DialogAnswer::Text(
                policy
                    .prompt_text
                    .clone()
                    .unwrap_or_else(|| default.to_string()),
            ),
            (_, true) => DialogAnswer::Accepted,
        }
    };
    cx.page.dialogs.borrow_mut().push(DialogRecord {
        kind,
        message,
        answer: answer.clone(),
    });
    answer
}

/// A finite scroll coordinate; NaN and infinities count as zero.
fn finite_scroll(value: f64) -> f32 {
    if value.is_finite() { value as f32 } else { 0.0 }
}

impl web::WindowImpl for Web {
    fn inner_width(cx: &mut Cx<'_>) -> Fallible<i32> {
        Ok(cx.page.viewport_size().0 as i32)
    }

    fn inner_height(cx: &mut Cx<'_>) -> Fallible<i32> {
        Ok(cx.page.viewport_size().1 as i32)
    }

    fn scroll_x(cx: &mut Cx<'_>) -> Fallible<f64> {
        Ok(f64::from(crate::layout::viewport_position(cx.page).0))
    }

    fn page_x_offset(cx: &mut Cx<'_>) -> Fallible<f64> {
        Ok(f64::from(crate::layout::viewport_position(cx.page).0))
    }

    fn scroll_y(cx: &mut Cx<'_>) -> Fallible<f64> {
        Ok(f64::from(crate::layout::viewport_position(cx.page).1))
    }

    fn page_y_offset(cx: &mut Cx<'_>) -> Fallible<f64> {
        Ok(f64::from(crate::layout::viewport_position(cx.page).1))
    }

    fn scroll(cx: &mut Cx<'_>, options: web::ScrollToOptions) -> Fallible<PromiseRef> {
        <Self as web::WindowImpl>::scroll_to(cx, options)
    }

    fn scroll_overload2(cx: &mut Cx<'_>, x: f64, y: f64) -> Fallible<PromiseRef> {
        <Self as web::WindowImpl>::scroll_to_overload2(cx, x, y)
    }

    fn scroll_to(cx: &mut Cx<'_>, options: web::ScrollToOptions) -> Fallible<PromiseRef> {
        let (x, y) = crate::layout::viewport_position(cx.page);
        let x = options.left.map_or(x, finite_scroll);
        let y = options.top.map_or(y, finite_scroll);
        Ok(crate::layout::scroll_request(
            cx,
            None,
            (x, y),
            false,
            options.behavior,
        ))
    }

    fn scroll_to_overload2(cx: &mut Cx<'_>, x: f64, y: f64) -> Fallible<PromiseRef> {
        Ok(crate::layout::scroll_request(
            cx,
            None,
            (finite_scroll(x), finite_scroll(y)),
            false,
            web::ScrollBehavior::Auto,
        ))
    }

    fn scroll_by(cx: &mut Cx<'_>, options: web::ScrollToOptions) -> Fallible<PromiseRef> {
        let dx = options.left.map_or(0.0, finite_scroll);
        let dy = options.top.map_or(0.0, finite_scroll);
        Ok(crate::layout::scroll_request(
            cx,
            None,
            (dx, dy),
            true,
            options.behavior,
        ))
    }

    fn scroll_by_overload2(cx: &mut Cx<'_>, x: f64, y: f64) -> Fallible<PromiseRef> {
        Ok(crate::layout::scroll_request(
            cx,
            None,
            (finite_scroll(x), finite_scroll(y)),
            true,
            web::ScrollBehavior::Auto,
        ))
    }

    fn get_selection(cx: &mut Cx<'_>) -> Fallible<Option<ObjectId>> {
        Ok(Some(crate::selection::selection(cx)))
    }

    fn device_pixel_ratio(cx: &mut Cx<'_>) -> Fallible<f64> {
        Ok(cx.page.config.device_pixel_ratio)
    }

    fn event(cx: &mut Cx<'_>) -> Fallible<Option<ObjectId>> {
        Ok(cx.page.current_event.get())
    }

    fn get_computed_style(
        cx: &mut Cx<'_>,
        elt: NodeId,
        pseudo_elt: Option<String>,
    ) -> Fallible<ObjectId> {
        Ok(crate::style::computed_style(cx, elt, pseudo_elt.as_deref()))
    }

    fn custom_elements(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        Ok(singleton(
            cx,
            |s| &mut s.custom_elements,
            |page| page.alloc(crate::custom_elements::RegistryObject),
        ))
    }

    fn match_media(cx: &mut Cx<'_>, query: String) -> Fallible<ObjectId> {
        Ok(crate::media::match_media(cx.page, &query))
    }

    fn screen(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        Ok(cx.page.alloc(crate::media::ScreenObject))
    }

    // Popup coordinates are virtual CSS pixels. No OS window is moved.
    fn screen_x(cx: &mut Cx<'_>) -> Fallible<i32> {
        Ok(cx.page.frames.screen_origin().0)
    }

    fn screen_left(cx: &mut Cx<'_>) -> Fallible<i32> {
        Ok(cx.page.frames.screen_origin().0)
    }

    fn screen_y(cx: &mut Cx<'_>) -> Fallible<i32> {
        Ok(cx.page.frames.screen_origin().1)
    }

    fn screen_top(cx: &mut Cx<'_>) -> Fallible<i32> {
        Ok(cx.page.frames.screen_origin().1)
    }

    fn outer_width(cx: &mut Cx<'_>) -> Fallible<i32> {
        Ok(cx.page.viewport_size().0 as i32)
    }

    fn outer_height(cx: &mut Cx<'_>) -> Fallible<i32> {
        Ok(cx.page.viewport_size().1 as i32)
    }

    fn window(_cx: &mut Cx<'_>) -> Fallible<WindowRef> {
        Ok(WindowRef::Local)
    }

    fn self_(_cx: &mut Cx<'_>) -> Fallible<WindowRef> {
        Ok(WindowRef::Local)
    }

    fn document(cx: &mut Cx<'_>) -> Fallible<NodeId> {
        Ok(cx.document())
    }

    fn location(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        Ok(location(cx))
    }

    fn history(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        Ok(singleton(
            cx,
            |s| &mut s.history,
            |page| page.alloc(crate::history::HistoryObject),
        ))
    }

    fn closed(cx: &mut Cx<'_>) -> Fallible<bool> {
        Ok(cx.page.frames.is_closing())
    }

    fn close(cx: &mut Cx<'_>) -> Fallible<()> {
        crate::frames::close_self(cx.page);
        Ok(())
    }

    fn open(
        cx: &mut Cx<'_>,
        url: String,
        target: String,
        features: String,
    ) -> Fallible<Option<WindowRef>> {
        let resolved = if url.is_empty() {
            None
        } else {
            Some(cx.page.resolve_document_url(&url).ok_or_else(|| {
                Exception::dom("SyntaxError", format!("'{url}' is not a valid URL"))
            })?)
        };
        Ok(crate::frames::open_popup(cx, resolved, &target, &features))
    }

    fn opener(cx: &mut Cx<'_>) -> Fallible<Value> {
        Ok(match crate::frames::opener_window(cx) {
            Some(WindowRef::Remote(id)) => Value::Object(id),
            Some(WindowRef::Local) => Value::Window,
            None => Value::Null,
        })
    }

    fn set_opener(cx: &mut Cx<'_>, value: Value) -> Fallible<()> {
        if matches!(value, Value::Null) {
            crate::frames::disown(cx.page);
        }
        Ok(())
    }

    fn focus(_cx: &mut Cx<'_>) -> Fallible<()> {
        Ok(())
    }

    fn blur(_cx: &mut Cx<'_>) -> Fallible<()> {
        Ok(())
    }

    fn frames(_cx: &mut Cx<'_>) -> Fallible<WindowRef> {
        Ok(WindowRef::Local)
    }

    fn top(cx: &mut Cx<'_>) -> Fallible<Option<WindowRef>> {
        Ok(Some(crate::frames::top_window(cx)))
    }

    fn parent(cx: &mut Cx<'_>) -> Fallible<Option<WindowRef>> {
        Ok(Some(crate::frames::parent_window(cx)))
    }

    fn frame_element(cx: &mut Cx<'_>) -> Fallible<Option<NodeId>> {
        crate::frames::embedding_element(cx)
    }

    fn post_message(
        cx: &mut Cx<'_>,
        message: Value,
        target_origin: String,
        transfer: Vec<Value>,
    ) -> Fallible<()> {
        crate::frames::post_to_frame(cx, None, message, target_origin, transfer)
    }

    fn post_message_overload2(
        cx: &mut Cx<'_>,
        message: Value,
        options: web::WindowPostMessageOptions,
    ) -> Fallible<()> {
        crate::frames::post_to_frame(cx, None, message, options.target_origin, options.transfer)
    }

    fn navigator(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        Ok(singleton(
            cx,
            |s| &mut s.navigator,
            |page| page.alloc(NavigatorObject),
        ))
    }

    // Dialogs never block: they are recorded and answered at once. An alert
    // is acknowledged; confirm and prompt are dismissed.
    fn alert(cx: &mut Cx<'_>) -> Fallible<()> {
        dialog(cx, "alert", String::new(), "");
        Ok(())
    }

    fn alert_overload2(cx: &mut Cx<'_>, message: String) -> Fallible<()> {
        dialog(cx, "alert", message, "");
        Ok(())
    }

    fn confirm(cx: &mut Cx<'_>, message: String) -> Fallible<bool> {
        Ok(dialog(cx, "confirm", message, "") == DialogAnswer::Accepted)
    }

    fn prompt(cx: &mut Cx<'_>, message: String, default: String) -> Fallible<Option<String>> {
        Ok(match dialog(cx, "prompt", message, &default) {
            DialogAnswer::Text(text) => Some(text),
            _ => None,
        })
    }
}

/// The forgiving-base64 decoder: padding is optional and stray trailing
/// bits are discarded.
const FORGIVING: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(DecodePaddingMode::RequireNone),
);

/// <https://infra.spec.whatwg.org/#forgiving-base64-decode>
pub(crate) fn forgiving_base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut data: String = input
        .chars()
        .filter(|c| !matches!(c, ' ' | '\t' | '\n' | '\x0C' | '\r'))
        .collect();
    if data.len().is_multiple_of(4) {
        for _ in 0..2 {
            if data.ends_with('=') {
                data.pop();
            }
        }
    }
    if data.len() % 4 == 1 {
        return None;
    }
    if !data
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
    {
        return None;
    }
    FORGIVING.decode(data).ok()
}

pub(crate) fn is_secure(url: &Url) -> bool {
    match url.scheme() {
        "https" | "wss" | "file" => true,
        _ => match url.host() {
            Some(url::Host::Domain(d)) => d == "localhost" || d.ends_with(".localhost"),
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        },
    }
}

fn timer_action(handler: StringOrFunction, arguments: Vec<Value>) -> TimerAction {
    match handler {
        StringOrFunction::Function(callback) => TimerAction::Call(callback, arguments),
        StringOrFunction::String(source) => TimerAction::Eval(source),
    }
}

impl web::WindowOrWorkerGlobalScopeImpl for Web {
    fn fetch(
        cx: &mut Cx<'_>,
        input: web::RequestOrString,
        init: web::RequestInit,
    ) -> Fallible<PromiseRef> {
        Web::fetch_impl(cx, input, init)
    }

    fn performance(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        Ok(singleton(
            cx,
            |s| &mut s.performance,
            |page| page.alloc(PerformanceObject),
        ))
    }

    fn crypto(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        Ok(singleton(
            cx,
            |s| &mut s.crypto,
            |page| page.alloc(crate::crypto::CryptoObject),
        ))
    }

    fn origin(cx: &mut Cx<'_>) -> Fallible<String> {
        Ok(if cx.page.config.sandbox_origin {
            "null".into()
        } else {
            cx.page
                .storage_origin()
                .map(str::to_owned)
                .unwrap_or_else(|| cx.page.url.borrow().origin().ascii_serialization())
        })
    }

    fn is_secure_context(cx: &mut Cx<'_>) -> Fallible<bool> {
        Ok(is_secure(&cx.page.url.borrow()))
    }

    fn report_error(cx: &mut Cx<'_>, e: Value) -> Fallible<()> {
        *cx.page.workers.error_site.borrow_mut() = cx.script.caller_site();
        let message = match &e {
            Value::Bool(_)
            | Value::Number(_)
            | Value::String(_)
            | Value::Undefined
            | Value::Null => format!("Uncaught {}", cx.script.display(std::slice::from_ref(&e))),
            _ => "Uncaught exception".to_string(),
        };
        crate::events::report_with_message(cx, &Exception::Value(e), message);
        Ok(())
    }

    fn btoa(_cx: &mut Cx<'_>, data: String) -> Fallible<String> {
        let mut bytes = Vec::with_capacity(data.len());
        for c in data.chars() {
            let code = c as u32;
            if code > 0xFF {
                return Err(Exception::invalid_character(
                    "The string contains characters outside of the Latin1 range",
                ));
            }
            bytes.push(code as u8);
        }
        Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
    }

    fn atob(_cx: &mut Cx<'_>, data: String) -> Fallible<String> {
        let bytes = forgiving_base64_decode(&data).ok_or_else(|| {
            Exception::invalid_character("The string is not correctly base64 encoded")
        })?;
        Ok(bytes.into_iter().map(char::from).collect())
    }

    fn set_timeout(
        cx: &mut Cx<'_>,
        handler: StringOrFunction,
        timeout: i32,
        arguments: Vec<Value>,
    ) -> Fallible<i32> {
        let action = timer_action(handler, arguments);
        let site = cx.script.caller_site();
        Ok(event_loop::set_timer_at(
            cx.page, action, timeout, false, site,
        ))
    }

    fn clear_timeout(cx: &mut Cx<'_>, id: i32) -> Fallible<()> {
        event_loop::clear_timer(cx.page, id);
        Ok(())
    }

    fn set_interval(
        cx: &mut Cx<'_>,
        handler: StringOrFunction,
        timeout: i32,
        arguments: Vec<Value>,
    ) -> Fallible<i32> {
        let action = timer_action(handler, arguments);
        let site = cx.script.caller_site();
        Ok(event_loop::set_timer_at(
            cx.page, action, timeout, true, site,
        ))
    }

    fn clear_interval(cx: &mut Cx<'_>, id: i32) -> Fallible<()> {
        event_loop::clear_timer(cx.page, id);
        Ok(())
    }

    fn queue_microtask(cx: &mut Cx<'_>, callback: Callback) -> Fallible<()> {
        cx.script.queue_microtask(callback);
        Ok(())
    }

    fn structured_clone(
        cx: &mut Cx<'_>,
        value: Value,
        _options: web::StructuredSerializeOptions,
    ) -> Fallible<Value> {
        cx.script.structured_clone(&value)
    }
}

impl web::AnimationFrameProviderImpl for Web {
    fn request_animation_frame(cx: &mut Cx<'_>, callback: Callback) -> Fallible<u32> {
        Ok(event_loop::request_animation_frame(cx.page, callback))
    }

    fn cancel_animation_frame(cx: &mut Cx<'_>, handle: u32) -> Fallible<()> {
        event_loop::cancel_animation_frame(cx.page, handle);
        Ok(())
    }
}

impl web::WindowLocalStorageImpl for Web {
    fn local_storage(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        if cx.page.storage_denied {
            return Err(Exception::dom(
                "SecurityError",
                "The document has no storage origin",
            ));
        }
        Ok(singleton(
            cx,
            |s| &mut s.local_storage,
            |page| page.alloc(StorageObject { area: 0 }),
        ))
    }
}

impl web::WindowSessionStorageImpl for Web {
    fn session_storage(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        if cx.page.storage_denied {
            return Err(Exception::dom(
                "SecurityError",
                "The document has no storage origin",
            ));
        }
        Ok(singleton(
            cx,
            |s| &mut s.session_storage,
            |page| page.alloc(StorageObject { area: 1 }),
        ))
    }
}

// ---- Location -------------------------------------------------------------

/// Navigates to `url`: within the document when only the fragment differs,
/// otherwise by asking the embedder to load it.
pub(crate) fn navigate(cx: &mut Cx<'_>, url: Url, replace: bool) {
    navigate_from(cx, url, replace, None);
}

pub(crate) fn navigate_from(cx: &mut Cx<'_>, url: Url, replace: bool, source: Option<NodeId>) {
    if cx.page.frames.unloading() {
        return;
    }
    if url.scheme() == "javascript" {
        crate::script_url::queue(cx.page, &url);
        return;
    }
    crate::script_url::supersede(cx.page);
    if let Some(frame) = cx.page.frames.id() {
        crate::forms::supersede(cx.page, frame, &url);
    }
    let current = cx.page.url.borrow().clone();
    let same_document = {
        let (mut a, mut b) = (url.clone(), current.clone());
        a.set_fragment(None);
        b.set_fragment(None);
        a == b && url.fragment().is_some()
    };
    let replace = replace
        || (same_document
            && source.is_none()
            && (!cx.page.frames.completely_loaded() && !cx.page.has_transient_activation()));
    let kind = if replace || url == current {
        "replace"
    } else {
        "push"
    };
    if crate::history::begin_navigation(cx, &url, kind, "location", None, source, None) {
        return;
    }
    if !same_document {
        let initiator = crate::NavigationReferrer::from_document(cx.page, source);
        // An active document may already have beforeunload listeners
        // while its parser or its child frames are still loading. Notify
        // them before Location returns, as with a same-origin peer write.
        // request_unload guards reentry and remembers this notification.
        if matches!(url.scheme(), "http" | "https" | "data" | "about" | "blob") {
            crate::frames::before_unload(cx);
        }
        *cx.page.navigation.borrow_mut() = Some(NavigationRequest {
            initiator: Some(Box::new(initiator)),
            ..NavigationRequest::get(url, replace)
        });
        return;
    }
    cx.page.scripts.fragment_handled.set(true);
    if url == current {
        crate::history::did_navigate(cx, "replace");
        // Explicit navigation to the same fragment still activates the
        // entry. A redundant assignment to Location.hash exits earlier.
        crate::fragment::navigate(cx, true);
        crate::history::fire_popstate(cx, Value::Null);
        return;
    }
    crate::history::commit_entry(cx, url.clone(), Value::Null, replace);
    crate::history::did_navigate(cx, kind);
    if *cx.page.url.borrow() != url {
        return;
    }
    crate::fragment::navigate(cx, true);
    event_loop::queue_task(cx.page, "hashchange", move |cx| {
        crate::history::fire_hashchange(cx, &current, &url);
    });
    crate::history::fire_popstate(cx, Value::Null);
}

fn target(cx: &Cx<'_>, this: ObjectId) -> Fallible<Option<crate::frames::FrameId>> {
    cx.page.with(this, |loc: &mut LocationObject| loc.0)
}

fn current<R>(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&Url) -> R) -> Fallible<R> {
    let Some(frame) = target(cx, this)? else {
        return Ok(f(&cx.page.url.borrow()));
    };
    let tree = cx.page.frames.tree();
    let tree = tree.borrow();
    let epoch = tree.active_document(frame).map_or(0, |p| p.epoch);
    if !tree.contains(frame)
        || cx
            .page
            .with(this, |loc: &mut LocationObject| loc.1 != epoch)?
    {
        let snapshot = cx
            .page
            .with(this, |loc: &mut LocationObject| loc.2.clone())?;
        return snapshot
            .as_ref()
            .map(f)
            .ok_or_else(|| Exception::security("The document is no longer active"));
    }
    if !tree.may_read(cx.page, frame) {
        return Err(Exception::security(
            "Reading the target window's location is not allowed",
        ));
    }
    if let Some(peer) = tree.active_document(frame) {
        let url = peer.url.borrow();
        cx.page
            .with(this, |loc: &mut LocationObject| loc.2 = Some(url.clone()))?;
        return Ok(f(&url));
    }
    let initial = cx
        .page
        .with(this, |l: &mut LocationObject| l.2.clone())?
        .unwrap_or_else(|| Url::parse("about:blank").expect("constant URL"));
    Ok(f(&initial))
}

fn navigate_location(cx: &mut Cx<'_>, this: ObjectId, url: Url, replace: bool) -> Fallible<()> {
    let Some(frame) = target(cx, this)? else {
        let replace = replace
            || (cx.page.frames.parent().is_some()
                && !cx.page.frames.completely_loaded()
                && !cx.page.has_transient_activation());
        navigate(cx, url, replace);
        return Ok(());
    };
    let tree = cx.page.frames.tree();
    let epoch = tree.borrow().active_document(frame).map_or(0, |p| p.epoch);
    if !tree.borrow().contains(frame)
        || cx
            .page
            .with(this, |loc: &mut LocationObject| loc.1 != epoch)?
    {
        return Ok(());
    }
    if url.scheme() == "javascript" {
        if !tree.borrow().may_read(cx.page, frame) {
            return Err(Exception::security(
                "Navigation of this window is not allowed",
            ));
        }
        cx.page
            .frames
            .navigate(frame, NavigationRequest::get(url, true));
        return Ok(());
    }
    if !cx
        .page
        .frames
        .id()
        .is_some_and(|me| tree.borrow().may_target(me, frame))
        || !matches!(url.scheme(), "http" | "https" | "about" | "data" | "blob")
    {
        return Err(Exception::security(
            "Navigation of this window is not allowed",
        ));
    }
    crate::forms::supersede(cx.page, frame, &url);
    if epoch == 0
        && url.scheme() == "about"
        && url.path() == "blank"
        && url.fragment().is_some()
        && tree.borrow().may_read(cx.page, frame)
    {
        cx.page
            .with(this, |loc: &mut LocationObject| loc.2 = Some(url.clone()))?;
    }
    // Keep fragment navigations in the active document. Script runs only
    // on the target's event-loop turn, never under a borrow of the caller.
    if let Some(peer) = tree.borrow().active_document(frame) {
        let old = peer.url.borrow().clone();
        let mut a = old.clone();
        let mut b = url.clone();
        a.set_fragment(None);
        b.set_fragment(None);
        if a == b && url.fragment().is_some() && tree.borrow().may_read(cx.page, frame) {
            if old != url {
                *peer.url.borrow_mut() = url.clone();
                event_loop::queue_task(&peer, "hashchange", move |cx| {
                    crate::history::commit_entry(cx, url.clone(), Value::Null, replace);
                    cx.page.scripts.fragment_handled.set(true);
                    crate::fragment::navigate(cx, true);
                    crate::history::fire_popstate(cx, Value::Null);
                    crate::history::fire_hashchange(cx, &old, &url);
                });
            }
            return Ok(());
        }
    }
    if tree
        .borrow()
        .active_document(frame)
        .is_some_and(|peer| peer.frames.unloading())
    {
        return Ok(());
    }
    if epoch != 0 && tree.borrow().may_read(cx.page, frame) {
        let window = crate::frames::remote_window(cx, frame);
        cx.script.notify_before_unload(window);
        if tree
            .borrow()
            .active_document(frame)
            .is_none_or(|p| p.epoch != epoch)
        {
            return Ok(());
        }
    }
    cx.page
        .frames
        .navigate(frame, NavigationRequest::get(url, replace));
    Ok(())
}

fn location_syntax_error(cx: &mut Cx<'_>, this: ObjectId, message: String) -> Exception {
    if let Ok(Some(frame)) = target(cx, this)
        && crate::frames::location_readable(cx.page, this)
        && let Some(owner) = cx.page.frames.element_of(frame)
        && let Some(doc) = crate::frames::child_document(cx.page, owner)
        && let Err(error) = cx.script.navigation_lifecycle(
            "historyLocationSyntaxError",
            &[Value::Node(doc), Value::String(message.clone())],
        )
    {
        return error;
    }
    Exception::syntax(message)
}

// The relevant document of a Location is null after its browsing
// context is discarded. Setters must return before parsing their input.
fn discarded(cx: &Cx<'_>, this: ObjectId) -> Fallible<bool> {
    Ok(target(cx, this)?.is_some_and(|frame| !cx.page.frames.tree().borrow().contains(frame)))
}

fn navigate_to(cx: &mut Cx<'_>, this: ObjectId, input: &str, replace: bool) -> Fallible<()> {
    if discarded(cx, this)? {
        return Ok(());
    }
    let url = cx
        .page
        .resolve_document_url(input)
        .ok_or_else(|| location_syntax_error(cx, this, format!("'{input}' is not a valid URL")))?;
    navigate_location(cx, this, url, replace)
}

fn navigate_edited(cx: &mut Cx<'_>, this: ObjectId, edit: impl FnOnce(&mut Url)) -> Fallible<()> {
    let mut url = current(cx, this, Clone::clone)?;
    edit(&mut url);
    navigate_location(cx, this, url, false)
}

impl web::LocationImpl for Web {
    fn href(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        current(cx, this, |u| u.to_string())
    }

    fn set_href(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        navigate_to(cx, this, &value, false)
    }

    fn origin(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        current(cx, this, url::quirks::origin)
    }

    fn protocol(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        current(cx, this, |u| url::quirks::protocol(u).to_string())
    }

    fn set_protocol(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        if discarded(cx, this)? {
            return Ok(());
        }
        let mut url = current(cx, this, Clone::clone)?;
        // With a scheme-start override the parser strips tabs and newlines,
        // but never trims spaces or C0 controls. Ignore input after ':'.
        let mut scheme = value.split(':').next().unwrap_or_default().to_owned();
        scheme.retain(|c| !matches!(c, '\t' | '\n' | '\r'));
        if !scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            || !scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        {
            return Err(location_syntax_error(cx, this, "Invalid URL scheme".into()));
        }
        // A valid but disallowed scheme transition leaves the copy intact.
        let _ = url.set_scheme(&scheme);
        if !matches!(url.scheme(), "http" | "https") {
            return Ok(());
        }
        navigate_location(cx, this, url, false)
    }

    fn host(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        current(cx, this, |u| url::quirks::host(u).to_string())
    }

    fn set_host(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        navigate_edited(cx, this, |u| {
            let _ = url::quirks::set_host(u, &value);
        })
    }

    fn hostname(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        current(cx, this, |u| url::quirks::hostname(u).to_string())
    }

    fn set_hostname(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        navigate_edited(cx, this, |u| {
            let _ = url::quirks::set_hostname(u, &value);
        })
    }

    fn port(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        current(cx, this, |u| url::quirks::port(u).to_string())
    }

    fn set_port(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        navigate_edited(cx, this, |u| {
            let _ = url::quirks::set_port(u, &value);
        })
    }

    fn pathname(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        current(cx, this, |u| url::quirks::pathname(u).to_string())
    }

    fn set_pathname(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        navigate_edited(cx, this, |u| url::quirks::set_pathname(u, &value))
    }

    fn search(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        current(cx, this, |u| url::quirks::search(u).to_string())
    }

    fn set_search(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        navigate_edited(cx, this, |u| url::quirks::set_search(u, &value))
    }

    fn hash(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        current(cx, this, |u| url::quirks::hash(u).to_string())
    }

    fn set_hash(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        let mut url = current(cx, this, Clone::clone)?;
        let fragment = value.strip_prefix('#').unwrap_or(&value);
        // Compare serialized fragments after URL escaping. Null and
        // the empty string are equal for this setter.
        if url.fragment().unwrap_or_default() == fragment {
            return Ok(());
        }
        url.set_fragment(Some(fragment));
        if current(cx, this, |old| {
            old.fragment().unwrap_or_default() == url.fragment().unwrap_or_default()
        })? {
            return Ok(());
        }
        navigate_location(cx, this, url, false)
    }

    fn assign(cx: &mut Cx<'_>, this: ObjectId, url: String) -> Fallible<()> {
        current(cx, this, |_| ())?;
        navigate_to(cx, this, &url, false)
    }

    fn replace(cx: &mut Cx<'_>, this: ObjectId, url: String) -> Fallible<()> {
        navigate_to(cx, this, &url, true)
    }

    fn reload(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        let url = current(cx, this, Clone::clone)?;
        if target(cx, this)?.is_none() {
            if crate::history::begin_navigation(cx, &url, "reload", "location", None, None, None) {
                return Ok(());
            }
            *cx.page.navigation.borrow_mut() = Some(NavigationRequest {
                reload: true,
                ..NavigationRequest::get(url, true)
            });
            Ok(())
        } else if cx.page.with(this, |loc: &mut LocationObject| loc.1 == 0)? {
            // Reloading the initial empty document must not replace a
            // pending navigation, especially a deferred lazy request.
            Ok(())
        } else {
            let frame = target(cx, this)?.expect("remote location");
            let tree = cx.page.frames.tree();
            let tree = tree.borrow();
            let epoch = cx.page.with(this, |loc: &mut LocationObject| loc.1)?;
            if !tree
                .active_document(frame)
                .is_some_and(|p| p.epoch == epoch)
            {
                return Ok(());
            }
            if !cx
                .page
                .frames
                .id()
                .is_some_and(|id| tree.may_target(id, frame))
                || !tree.may_read(cx.page, frame)
            {
                return Err(Exception::security("The frame cannot be reloaded"));
            }
            drop(tree);
            cx.page.frames.navigate(
                frame,
                NavigationRequest {
                    reload: true,
                    ..NavigationRequest::get(url, true)
                },
            );
            Ok(())
        }
    }
}

// ---- Navigator ------------------------------------------------------------

/// <https://html.spec.whatwg.org/#named-access-on-the-window-object>: the
/// element whose id is `name`, or whose name is for an embed, form, img,
/// object or iframe; a collection when there are several. (An iframe is
/// the element itself here: there are no nested browsing contexts.)
pub fn named_window_property(cx: &mut Cx<'_>, name: &str) -> Option<Value> {
    if name.is_empty() {
        return None;
    }
    let frame = cx.page.frames.named_child(&cx.dom(), name);
    if let Some(frame) = frame {
        return Some(Value::Object(crate::frames::remote_window(cx, frame)));
    }
    let nodes: Vec<NodeId> = {
        let dom = cx.dom();
        cx.page.id_index.borrow_mut().named(&dom, name)
    };
    match nodes.as_slice() {
        [] => None,
        [one] => Some(Value::Node(*one)),
        _ => Some(Value::Object(crate::collections::static_html_collection(
            cx.page, nodes,
        ))),
    }
}

impl PageState {
    pub fn protocol_handlers_exposed(&self) -> bool {
        is_secure(&self.url.borrow())
    }

    /// HTML, normalize protocol handler parameters. This headless embedder
    /// declines registration after validation. It cannot obtain user consent
    /// and never modifies the system's handlers.
    pub fn protocol_handler(&self, scheme: &str, template: &str) -> Fallible<()> {
        let scheme = scheme.to_ascii_lowercase();
        let custom = scheme
            .strip_prefix("web+")
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase()));
        if !custom
            && !matches!(
                scheme.as_str(),
                "bitcoin"
                    | "ftp"
                    | "ftps"
                    | "geo"
                    | "im"
                    | "irc"
                    | "ircs"
                    | "magnet"
                    | "mailto"
                    | "matrix"
                    | "mms"
                    | "news"
                    | "nntp"
                    | "openpgp4fpr"
                    | "sftp"
                    | "sip"
                    | "sms"
                    | "smsto"
                    | "ssh"
                    | "tel"
                    | "urn"
                    | "webcal"
                    | "wtai"
                    | "xmpp"
            )
        {
            return Err(Exception::dom(
                "SecurityError",
                "The scheme cannot be handled",
            ));
        }
        if !template.contains("%s") {
            return Err(Exception::dom(
                "SyntaxError",
                "Missing %s in protocol handler URL",
            ));
        }
        let url = self
            .resolve_document_url(template)
            .ok_or_else(|| Exception::dom("SyntaxError", "Invalid protocol handler URL"))?;
        if !matches!(url.scheme(), "http" | "https")
            || self.config.sandbox_origin
            || self.storage_origin() != Some(url.origin().ascii_serialization().as_str())
        {
            return Err(Exception::dom(
                "SecurityError",
                "Expected a same-origin HTTP(S) URL",
            ));
        }
        Ok(())
    }
}

impl web::NavigatorIDImpl for Web {
    fn app_code_name(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<String> {
        Ok("Mozilla".to_string())
    }

    fn app_name(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<String> {
        Ok("Netscape".to_string())
    }

    fn app_version(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<String> {
        let ua = &cx.page.config.user_agent;
        Ok(ua.strip_prefix("Mozilla/").unwrap_or(ua).to_string())
    }

    fn platform(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<String> {
        Ok(cx.page.config.platform.clone())
    }

    fn product(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<String> {
        Ok("Gecko".to_string())
    }

    fn product_sub(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<String> {
        Ok("20030107".to_string())
    }

    fn user_agent(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<String> {
        Ok(cx.page.config.user_agent.clone())
    }

    fn vendor(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<String> {
        Ok(String::new())
    }

    fn vendor_sub(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<String> {
        Ok(String::new())
    }
}

impl web::NavigatorLanguageImpl for Web {
    fn language(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<String> {
        Ok(cx
            .page
            .config
            .languages
            .first()
            .cloned()
            .unwrap_or_else(|| "en-US".to_string()))
    }

    fn languages(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<Vec<String>> {
        Ok(cx.page.config.languages.clone())
    }
}

impl web::NavigatorOnLineImpl for Web {
    fn on_line(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<bool> {
        Ok(true)
    }
}

impl web::NavigatorCookiesImpl for Web {
    fn cookie_enabled(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<bool> {
        Ok(true)
    }
}

impl web::NavigatorConcurrentHardwareImpl for Web {
    fn hardware_concurrency(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<u64> {
        Ok(u64::from(cx.page.config.hardware_concurrency))
    }
}

/// `navigator.plugins`: there are none.
pub struct PluginArrayObject;
crate::platform_object!(PluginArrayObject, PluginArray);

/// `navigator.mimeTypes`: there are none.
pub struct MimeTypeArrayObject;
crate::platform_object!(MimeTypeArrayObject, MimeTypeArray);

impl web::NavigatorPluginsImpl for Web {
    fn plugins(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<ObjectId> {
        Ok(cx.page.alloc(PluginArrayObject))
    }

    fn mime_types(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<ObjectId> {
        Ok(cx.page.alloc(MimeTypeArrayObject))
    }

    fn java_enabled(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<bool> {
        Ok(false)
    }

    /// No PDF viewer: a PDF a navigation brings is a download.
    fn pdf_viewer_enabled(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<bool> {
        Ok(false)
    }
}

impl web::PluginArrayImpl for Web {
    fn refresh(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<()> {
        Ok(())
    }

    fn length(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<u32> {
        Ok(0)
    }

    fn item(_cx: &mut Cx<'_>, _this: ObjectId, _index: u32) -> Fallible<Option<ObjectId>> {
        Ok(None)
    }

    fn named_item(_cx: &mut Cx<'_>, _this: ObjectId, _name: String) -> Fallible<Option<ObjectId>> {
        Ok(None)
    }
}

impl web::MimeTypeArrayImpl for Web {
    fn length(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<u32> {
        Ok(0)
    }

    fn item(_cx: &mut Cx<'_>, _this: ObjectId, _index: u32) -> Fallible<Option<ObjectId>> {
        Ok(None)
    }

    fn named_item(_cx: &mut Cx<'_>, _this: ObjectId, _name: String) -> Fallible<Option<ObjectId>> {
        Ok(None)
    }
}

impl web::NavigatorAutomationInformationImpl for Web {
    /// This browser is always driven by automation, and says so.
    fn webdriver(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<bool> {
        Ok(true)
    }
}

// ---- Performance ----------------------------------------------------------

impl web::PerformanceImpl for Web {
    fn now(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<f64> {
        Ok(cx.page.clock.now())
    }

    fn time_origin(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<f64> {
        Ok(cx.page.clock.time_origin())
    }

    fn mark(
        cx: &mut Cx<'_>,
        _this: ObjectId,
        mark_name: String,
        mark_options: web::PerformanceMarkOptions,
    ) -> Fallible<ObjectId> {
        performance::mark(cx, mark_name, mark_options)
    }

    fn clear_marks(cx: &mut Cx<'_>, _this: ObjectId, mark_name: Option<String>) -> Fallible<()> {
        performance::clear(cx.page, false, mark_name.as_deref());
        Ok(())
    }

    fn measure(
        cx: &mut Cx<'_>,
        _this: ObjectId,
        measure_name: String,
        start_or_measure_options: web::StringOrPerformanceMeasureOptions,
        end_mark: Option<String>,
    ) -> Fallible<ObjectId> {
        performance::measure(cx, measure_name, start_or_measure_options, end_mark)
    }

    fn clear_measures(
        cx: &mut Cx<'_>,
        _this: ObjectId,
        measure_name: Option<String>,
    ) -> Fallible<()> {
        performance::clear(cx.page, true, measure_name.as_deref());
        Ok(())
    }

    fn timing(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<ObjectId> {
        Ok(singleton(
            cx,
            |s| &mut s.timing,
            |page| page.alloc(crate::navigation_timing::TimingObject),
        ))
    }

    fn navigation(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<ObjectId> {
        Ok(singleton(
            cx,
            |s| &mut s.navigation,
            |page| page.alloc(crate::navigation_timing::NavigationObject),
        ))
    }

    fn get_entries(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<Vec<ObjectId>> {
        Ok(performance::entries(cx.page, None, None))
    }

    fn get_entries_by_type(
        cx: &mut Cx<'_>,
        _this: ObjectId,
        type_: String,
    ) -> Fallible<Vec<ObjectId>> {
        Ok(performance::entries(cx.page, None, Some(&type_)))
    }

    fn get_entries_by_name(
        cx: &mut Cx<'_>,
        _this: ObjectId,
        name: String,
        type_: Option<String>,
    ) -> Fallible<Vec<ObjectId>> {
        Ok(performance::entries(cx.page, Some(&name), type_.as_deref()))
    }
}

// ---- Storage --------------------------------------------------------------

fn area(cx: &Cx<'_>, this: ObjectId) -> Fallible<usize> {
    cx.page.with::<StorageObject, _>(this, |s| s.area)
}

impl web::StorageImpl for Web {
    fn length(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        let area = area(cx, this)?;
        Ok(cx.page.storage[area].values.borrow().len() as u32)
    }

    fn key(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<String>> {
        let area = area(cx, this)?;
        Ok(cx.page.storage[area]
            .values
            .borrow()
            .get_index(index as usize)
            .map(|(k, _)| k.clone()))
    }

    fn get_item(cx: &mut Cx<'_>, this: ObjectId, key: String) -> Fallible<Option<String>> {
        let area = area(cx, this)?;
        Ok(cx.page.storage[area].values.borrow().get(&key).cloned())
    }

    fn set_item(cx: &mut Cx<'_>, this: ObjectId, key: String, value: String) -> Fallible<()> {
        let area = area(cx, this)?;
        crate::storage::set(cx.page, area, key, value)
    }

    fn remove_item(cx: &mut Cx<'_>, this: ObjectId, key: String) -> Fallible<()> {
        let area = area(cx, this)?;
        crate::storage::remove(cx.page, area, &key);
        Ok(())
    }

    fn clear(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        let area = area(cx, this)?;
        crate::storage::clear(cx.page, area);
        Ok(())
    }

    fn named_get(cx: &mut Cx<'_>, this: ObjectId, name: &str) -> Fallible<Option<String>> {
        let area = area(cx, this)?;
        Ok(cx.page.storage[area].values.borrow().get(name).cloned())
    }

    fn named_properties(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<String>> {
        let area = area(cx, this)?;
        Ok(cx.page.storage[area]
            .values
            .borrow()
            .keys()
            .cloned()
            .collect())
    }

    fn named_set(cx: &mut Cx<'_>, this: ObjectId, name: &str, value: String) -> Fallible<()> {
        let area = area(cx, this)?;
        crate::storage::set(cx.page, area, name.to_string(), value)
    }

    fn named_delete(cx: &mut Cx<'_>, this: ObjectId, name: &str) -> Fallible<bool> {
        let area = area(cx, this)?;
        crate::storage::remove(cx.page, area, name);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgiving_base64() {
        assert_eq!(forgiving_base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(forgiving_base64_decode("aGVsbG8").unwrap(), b"hello");
        assert_eq!(forgiving_base64_decode(" aGVs\nbG8= ").unwrap(), b"hello");
        // Non-zero trailing bits are discarded rather than rejected.
        assert_eq!(forgiving_base64_decode("YR").unwrap(), b"a");
        assert_eq!(forgiving_base64_decode("").unwrap(), b"");
        assert!(forgiving_base64_decode("a").is_none());
        assert!(forgiving_base64_decode("ab=").is_none());
        assert!(forgiving_base64_decode("a!bc").is_none());
    }

    #[test]
    fn secure_contexts() {
        let secure = |s: &str| is_secure(&Url::parse(s).unwrap());
        assert!(secure("https://example.com/"));
        assert!(secure("http://localhost:8080/"));
        assert!(secure("http://127.0.0.1/"));
        assert!(!secure("http://example.com/"));
    }
}
