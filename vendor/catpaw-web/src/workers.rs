//! Dedicated workers: the `Worker` object a page holds, the global scope
//! a worker script runs in, and the commands that cross between them.
//!
//! A worker is a page state and script realm of its own, run by the
//! embedder (on the page's thread, in turns with the page and its frames).
//! The page and its workers exchange owned messages through the frame
//! transport. The embedder creates and terminates workers and routes
//! what they post.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use catpaw_js::{EventTargetRef, Exception, Fallible, ObjectId, Value, WindowRef};
use url::Url;

use crate::events::{self, Event, EventData};
use crate::frames::{self, MessageData};
use crate::generated::{self as web, InterfaceId};
use crate::net::{self, NetRequest, RequestKind};
use crate::page::{Cx, PageState};
use crate::{Web, event_loop, platform_object};

/// A worker of a page, numbered by that page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorkerId(pub u32);

/// Something the embedder is asked to do with workers.
#[derive(Clone, Debug)]
pub enum WorkerCommand {
    /// Start a worker with the script at `url`.
    Spawn {
        worker: WorkerId,
        url: Url,
        name: String,
        module: bool,
    },
    /// A new port connecting the owner to a shared worker.
    Connect { worker: WorkerId, channel: u32 },
    /// A shared port to a worker (Some) or the worker's owner (None).
    Port {
        worker: Option<WorkerId>,
        channel: u32,
        data: Option<MessageData>,
    },
    /// A message for a worker of this page.
    PostMessage { worker: WorkerId, data: MessageData },
    /// `worker.terminate()`.
    Terminate { worker: WorkerId },
    /// From a worker: a message for the page that owns it.
    ToOwner { data: MessageData },
    /// From a worker: `self.close()`.
    Close,
}

/// What a page state is when it is a worker's global scope.
#[derive(Clone, Debug)]
pub struct WorkerRole {
    pub id: WorkerId,
    pub name: String,
}

/// A page's workers, and its role when it is one itself.
#[derive(Default)]
pub struct WorkerState {
    next: Cell<u32>,
    next_port: Cell<u32>,
    service: RefCell<HashMap<WorkerId, ServiceSource>>,
    resource_hook: RefCell<Option<catpaw_js::Callback>>,
    selected: RefCell<HashMap<WorkerId, crate::net::NetResult>>,
    module: Cell<bool>,
    starting: Cell<bool>,
    parse_failed: Cell<bool>,
    pub(crate) error_site: RefCell<Option<catpaw_js::SourceSite>>,
    shared: RefCell<HashMap<(Url, String), WorkerId>>,
    ports: RefCell<HashMap<(Option<WorkerId>, u32), ObjectId>>,
    /// The `Worker` objects by id, pinned while the worker runs.
    objects: RefCell<HashMap<WorkerId, ObjectId>>,
    commands: RefCell<Vec<WorkerCommand>>,
    role: RefCell<Option<WorkerRole>>,
    location: Cell<Option<ObjectId>>,
    navigator: Cell<Option<ObjectId>>,
    closed: Cell<bool>,
}

impl WorkerState {
    pub fn startup_parse_error(&self) {
        if self.starting.get() {
            self.parse_failed.set(true);
        }
    }
    pub fn set_resource_hook(&self, hook: Option<catpaw_js::Callback>) {
        self.resource_hook.replace(hook);
    }
    pub fn controlled(&self) -> bool {
        self.resource_hook.borrow().is_some()
    }

    /// Makes this page state a worker's global scope.
    pub fn take_script(&self, id: WorkerId) -> Option<crate::net::NetResult> {
        self.selected.borrow_mut().remove(&id)
    }

    pub fn set_role(&self, id: WorkerId, name: String, module: bool) {
        self.module.set(module);
        *self.role.borrow_mut() = Some(WorkerRole { id, name });
    }

    pub fn role(&self) -> Option<WorkerRole> {
        self.role.borrow().clone()
    }

    /// Whether the worker called `close()`.
    pub fn is_closed(&self) -> bool {
        self.closed.get()
    }

    /// Takes the commands queued since the last call.
    pub fn take_commands(&self) -> Vec<WorkerCommand> {
        std::mem::take(&mut *self.commands.borrow_mut())
    }

    pub fn has_commands(&self) -> bool {
        !self.commands.borrow().is_empty()
    }

    pub fn take_service(&self, id: WorkerId) -> Option<ServiceSource> {
        self.service.borrow_mut().remove(&id)
    }
    pub fn is_shared(&self, local: WorkerId) -> bool {
        self.shared.borrow().values().any(|v| *v == local)
    }
    fn push(&self, command: WorkerCommand) {
        self.commands.borrow_mut().push(command);
    }
}

// --------------------------------------------------------------- the page

/// A `Worker` object.
pub struct WorkerObject {
    id: WorkerId,
    terminated: Cell<bool>,
}
platform_object!(WorkerObject, Worker);

fn worker_of(cx: &Cx<'_>, this: ObjectId) -> Fallible<(WorkerId, bool)> {
    cx.page
        .with::<WorkerObject, _>(this, |w| (w.id, w.terminated.get()))
}

/// Forgets a worker that ended (terminated, closed, or failed to start):
/// its object is no longer kept alive by the page.
fn release(cx: &mut Cx<'_>, worker: WorkerId) {
    cx.page
        .workers
        .shared
        .borrow_mut()
        .retain(|_, id| *id != worker);
    let endpoints: Vec<_> = cx
        .page
        .workers
        .ports
        .borrow()
        .iter()
        .filter(|((id, _), _)| *id == Some(worker))
        .map(|(_, port)| *port)
        .collect();
    for port in endpoints {
        crate::channels::close_port(cx, port);
    }
    let object = cx.page.workers.objects.borrow_mut().remove(&worker);
    if let Some(object) = object {
        let _ = cx
            .page
            .with::<WorkerObject, _>(object, |w| w.terminated.set(true));
        cx.unpin(object);
    }
}

/// The embedder delivers a message a worker posted to its owner.
pub fn deliver_to_owner(page: &PageState, worker: WorkerId, data: MessageData) {
    event_loop::queue_task(page, "worker message", move |cx| {
        let object = cx.page.workers.objects.borrow().get(&worker).copied();
        if let Some(object) = object {
            frames::dispatch_message(
                cx,
                EventTargetRef::Object(object),
                data,
                String::new(),
                None,
            );
        }
    });
}

/// The embedder reports an error in a worker (a script that failed to
/// load or threw uncaught): `error` fires on the `Worker` object.
pub fn worker_error(page: &PageState, worker: WorkerId, message: String, ended: bool) {
    worker_error_at(page, worker, message, ended, String::new());
}

pub fn worker_error_at(
    page: &PageState,
    worker: WorkerId,
    message: String,
    ended: bool,
    filename: String,
) {
    event_loop::queue_task(page, "worker error", move |cx| {
        let object = cx.page.workers.objects.borrow().get(&worker).copied();
        if let Some(object) = object {
            let make_event = |cx: &mut Cx<'_>| {
                let mut event = Event::new("error", false, true, cx.page.clock.peek());
                event.iface = InterfaceId::ErrorEvent;
                event.trusted = true;
                event.data = EventData::Error {
                    message: message.clone(),
                    filename: filename.clone(),
                    lineno: 0,
                    colno: 0,
                    error: Value::Null,
                };
                cx.page.alloc(event)
            };
            let event = make_event(cx);
            cx.pin(event);
            let proceed = events::dispatch(cx, EventTargetRef::Object(object), event);
            cx.unpin(event);
            // An uncanceled runtime error in a dedicated worker is
            // reported to its owner. A load failure stops at the worker.
            if proceed
                && !ended
                && !cx
                    .page
                    .workers
                    .shared
                    .borrow()
                    .values()
                    .any(|&w| w == worker)
            {
                let owner_error = make_event(cx);
                cx.pin(owner_error);
                let uncanceled = events::dispatch(cx, EventTargetRef::Window, owner_error);
                cx.unpin(owner_error);
                if uncanceled {
                    cx.page.errors.borrow_mut().push(message);
                }
            }
        }
        if ended {
            release(cx, worker);
        }
    });
}

/// The embedder says a worker is gone (it closed itself).
pub fn worker_ended(page: &PageState, worker: WorkerId) {
    event_loop::queue_task(page, "worker ended", move |cx| release(cx, worker));
}

/// A service-worker reply is a new response for the original URL.
/// Keep the request and the response in the owning page's scheduling
/// turn. A worker that does not call respondWith falls back to the network.
pub fn dispatch_resource(
    page: &PageState,
    url: Url,
    destination: &'static str,
    done: impl FnOnce(&mut Cx<'_>, Option<net::NetResult>) + 'static,
) {
    event_loop::queue_task(page, "controlled resource", move |cx| {
        let Some(hook) = cx.page.workers.resource_hook.borrow().clone() else {
            return done(cx, None);
        };
        let args = [
            Value::String(url.to_string()),
            Value::String(destination.into()),
        ];
        let result = cx.script.call(&hook, &Value::Undefined, &args);
        match result {
            Ok(promise) => crate::promises::when_settled(cx, promise, move |cx, result| {
                let response = match result {
                    Ok(Value::Null | Value::Undefined) => None,
                    Ok(Value::String(s)) => Some(worker_response(url, &s)),
                    _ => Some(Err("Service worker rejected the resource".to_owned())),
                };
                done(cx, response)
            }),
            Err(_) => done(cx, Some(Err("Service worker dispatch failed".into()))),
        }
    })
}

fn worker_response(url: Url, source: &str) -> net::NetResult {
    if source.len() > 18 * 1024 * 1024 {
        return Err("Service worker response too large".into());
    }
    let mut fields: serde_json::Value = serde_json::from_str(source).map_err(|e| e.to_string())?;
    let status = fields["status"]
        .as_u64()
        .filter(|s| (200..=599).contains(s))
        .ok_or("Invalid worker response status")? as u16;
    let headers: Vec<(String, String)> =
        serde_json::from_value(fields["headers"].take()).map_err(|e| e.to_string())?;
    let body: Vec<u8> = serde_json::from_value(fields["data"].take()).map_err(|e| e.to_string())?;
    if body.len() > 4 * 1024 * 1024 {
        return Err("Service worker response too large".into());
    }
    Ok(net::NetResponse {
        url,
        status,
        status_text: fields["statusText"].as_str().unwrap_or("").to_owned(),
        streaming: None,
        headers,
        body,
        redirected: false,
        cross_origin_redirect: false,
    })
}

/// A service script must pass the registration policy before the embedder
/// starts a worker. Keep the exact verified response for evaluation.
pub struct ServiceSource {
    pub headers: Vec<(String, String)>,
    pub bytes: Vec<u8>,
    pub scope: Url,
    pub client: Url,
}
pub fn allows_service(page: &PageState) -> bool {
    let url = page.url.borrow();
    page.frames.id().is_some()
        && crate::window::is_secure(&url)
        && matches!(url.scheme(), "http" | "https")
}

pub fn register_service(
    cx: &mut Cx<'_>,
    script: &str,
    scope: &str,
    options: web::WorkerOptions,
) -> Fallible<ObjectId> {
    if !allows_service(cx.page) {
        return Err(Exception::dom(
            "SecurityError",
            "Service workers require a secure document",
        ));
    }
    let client = cx.page.url.borrow().clone();
    let parse = |s: &str| -> Fallible<Url> {
        let mut url = cx
            .page
            .resolve_url(s)
            .ok_or_else(|| Exception::type_error("Invalid worker URL"))?;
        url.set_fragment(None);
        if url.origin() != client.origin() || !matches!(url.scheme(), "http" | "https") {
            return Err(Exception::dom(
                "SecurityError",
                "A service worker cannot cross origins",
            ));
        }
        let path = url.path().to_ascii_lowercase();
        if path.contains("%2f") || path.contains("%5c") {
            return Err(Exception::type_error("Encoded path separators are invalid"));
        }
        Ok(url)
    };
    let url = parse(script)?;
    let scope = parse(scope)?;
    let mut request = NetRequest::get(url.clone(), RequestKind::Script);
    request.follow_redirects = false;
    request
        .headers
        .push(("Service-Worker".into(), "script".into()));
    let response = net::fetch_blocking(cx.page, request)
        .map_err(|_| Exception::type_error("Service worker script fetch failed"))?;
    if !(200..300).contains(&response.status) || response.redirected || response.url != url {
        return Err(Exception::type_error(
            "Invalid service worker script response",
        ));
    }
    let mime = response
        .header("content-type")
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !matches!(
        mime.as_str(),
        "text/javascript"
            | "application/javascript"
            | "application/x-javascript"
            | "application/ecmascript"
            | "text/ecmascript"
    ) {
        return Err(Exception::type_error("A JavaScript MIME type is required"));
    }
    let limit = url
        .join(response.header("service-worker-allowed").unwrap_or("./"))
        .map_err(|_| Exception::dom("SecurityError", "Invalid worker scope"))?;
    if limit.origin() != client.origin() || !scope.path().starts_with(limit.path()) {
        return Err(Exception::dom(
            "SecurityError",
            "Requested scope exceeds the script's allowed scope",
        ));
    }
    let object = <Web as web::WorkerImpl>::constructor(cx, url.into(), options)?;
    let (id, _) = worker_of(cx, object)?;
    cx.page.workers.service.borrow_mut().insert(
        id,
        ServiceSource {
            headers: response.headers,
            bytes: response.body,
            scope,
            client,
        },
    );
    Ok(object)
}

/// Shared worker connections are scoped to one document. The owner never
/// passes its JS handles to the worker. Each side owns a distinct port.
pub fn open_shared(
    cx: &mut Cx<'_>,
    script_url: String,
    options: web::WorkerOptions,
) -> Fallible<(ObjectId, ObjectId)> {
    let url = cx
        .page
        .resolve_url(&script_url)
        .ok_or_else(|| Exception::dom("SyntaxError", "Invalid shared worker URL"))?;
    let key = (url, options.name.clone());
    let existing = cx.page.workers.shared.borrow().get(&key).copied();
    let (id, object) = if let Some(id) = existing {
        let object = cx
            .page
            .workers
            .objects
            .borrow()
            .get(&id)
            .copied()
            .ok_or_else(|| Exception::invalid_state("Worker ended"))?;
        (id, object)
    } else {
        let object = <Web as web::WorkerImpl>::constructor(cx, script_url, options)?;
        let (id, _) = worker_of(cx, object)?;
        cx.page.workers.shared.borrow_mut().insert(key, id);
        (id, object)
    };
    let channel = cx.page.workers.next_port.get();
    cx.page.workers.next_port.set(
        channel
            .checked_add(1)
            .ok_or_else(|| Exception::invalid_state("Too many ports"))?,
    );
    let port = crate::channels::new_remote_port(cx, Some(id), channel);
    cx.page
        .workers
        .ports
        .borrow_mut()
        .insert((Some(id), channel), port);
    cx.page.workers.push(WorkerCommand::Connect {
        worker: id,
        channel,
    });
    Ok((object, port))
}

pub fn connect(page: &PageState, channel: u32, origin: String) {
    event_loop::queue_task(page, "shared worker connect", move |cx| {
        let port = crate::channels::new_remote_port(cx, None, channel);
        cx.page
            .workers
            .ports
            .borrow_mut()
            .insert((None, channel), port);
        let mut event = Event::new("connect", false, false, cx.page.clock.peek());
        event.trusted = true;
        event.iface = InterfaceId::MessageEvent;
        event.data = EventData::Message {
            data: Value::String(String::new()),
            origin,
            last_event_id: String::new(),
            source: Some(web::WindowProxyOrMessagePort::MessagePort(port)),
            ports: vec![port],
        };
        let event = cx.page.alloc(event);
        cx.pin(event);
        events::dispatch(cx, EventTargetRef::Window, event);
        cx.unpin(event);
    });
}

pub(crate) fn send_port(
    page: &PageState,
    worker: Option<WorkerId>,
    channel: u32,
    data: Option<MessageData>,
) {
    if data.is_none() {
        page.workers.ports.borrow_mut().remove(&(worker, channel));
    }
    page.workers.push(WorkerCommand::Port {
        worker,
        channel,
        data,
    });
}

pub fn receive_port(
    page: &PageState,
    worker: Option<WorkerId>,
    channel: u32,
    data: Option<MessageData>,
) {
    event_loop::queue_task(page, "shared worker port", move |cx| {
        let id = cx
            .page
            .workers
            .ports
            .borrow()
            .get(&(worker, channel))
            .copied();
        let Some(port) = id else { return };
        let Some(data) = data else {
            crate::channels::close_port(cx, port);
            return;
        };
        crate::channels::deliver(cx.page, port, data);
    });
}

impl web::WorkerImpl for Web {
    fn constructor(
        cx: &mut Cx<'_>,
        script_url: String,
        options: web::WorkerOptions,
    ) -> Fallible<ObjectId> {
        let url = cx.page.resolve_url(&script_url).ok_or_else(|| {
            Exception::dom(
                "SyntaxError",
                format!("Failed to construct 'Worker': '{script_url}' is not a valid URL"),
            )
        })?;
        if !matches!(url.scheme(), "http" | "https" | "blob" | "data") {
            return Err(Exception::dom(
                "SecurityError",
                format!(
                    "Failed to construct 'Worker': scheme '{}' is not supported",
                    url.scheme()
                ),
            ));
        }
        let page_origin = frames::origin_of(&cx.page.url.borrow());
        if matches!(url.scheme(), "http" | "https") && frames::origin_of(&url) != page_origin {
            return Err(Exception::dom(
                "SecurityError",
                format!("Failed to construct 'Worker': {url} is not same-origin"),
            ));
        }
        let id = WorkerId(cx.page.workers.next.get());
        cx.page.workers.next.set(id.0 + 1);
        let object = cx.page.alloc(WorkerObject {
            id,
            terminated: Cell::new(false),
        });
        cx.pin(object);
        cx.page.workers.objects.borrow_mut().insert(id, object);
        if cx.page.frames.id().is_none() && cx.page.workers.role().is_none() {
            // No embedder runs workers for this page (a bare page state,
            // as in the test harness): the worker fails to start.
            worker_error(
                cx.page,
                id,
                "Workers are not available for this page".to_string(),
                true,
            );
            return Ok(object);
        }
        // Object URLs are revocable between construction and startup.
        if url.scheme() == "blob"
            && let Some(result) = net::local_response(cx.page, &url)
        {
            cx.page.workers.selected.borrow_mut().insert(id, result);
        }
        cx.page.workers.push(WorkerCommand::Spawn {
            worker: id,
            url,
            name: options.name,
            module: matches!(options.type_, web::WorkerType::Module),
        });
        Ok(object)
    }

    fn terminate(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        let (id, terminated) = worker_of(cx, this)?;
        if !terminated {
            cx.page
                .workers
                .push(WorkerCommand::Terminate { worker: id });
            release(cx, id);
        }
        Ok(())
    }

    fn post_message(
        cx: &mut Cx<'_>,
        this: ObjectId,
        message: Value,
        transfer: Vec<Value>,
    ) -> Fallible<()> {
        let (id, terminated) = worker_of(cx, this)?;
        let data = frames::portable(cx, &message, transfer)?;
        if !terminated {
            cx.page
                .workers
                .push(WorkerCommand::PostMessage { worker: id, data });
        }
        Ok(())
    }

    fn post_message_overload2(
        cx: &mut Cx<'_>,
        this: ObjectId,
        message: Value,
        options: web::StructuredSerializeOptions,
    ) -> Fallible<()> {
        Self::post_message(cx, this, message, options.transfer)
    }
}

// ------------------------------------------------------------- the worker

pub struct WorkerLocationObject;
platform_object!(WorkerLocationObject, WorkerLocation);

pub struct WorkerNavigatorObject;
platform_object!(WorkerNavigatorObject, WorkerNavigator);

/// Fetch a dedicated or shared worker's entry script through the
/// ordinary network host, enforcing the request origin on every hop.
pub fn fetch_entry(page: &PageState, url: &Url, shared: bool, module: bool) -> net::NetResult {
    let mut current = url.clone();
    for _ in 0..=20 {
        if current.origin() != url.origin()
            || !matches!(current.scheme(), "http" | "https")
            || !current.username().is_empty()
            || current.password().is_some()
        {
            return Err("Worker redirect is not same-origin".into());
        }
        let mut request = NetRequest::get(current.clone(), RequestKind::Script);
        request.follow_redirects = false;
        request.referrer = crate::referrer::for_document(page, &current);
        if crate::window::is_secure(&current) {
            request.headers.extend([
                (
                    "sec-fetch-dest".into(),
                    if shared { "sharedworker" } else { "worker" }.into(),
                ),
                (
                    "sec-fetch-mode".into(),
                    if module { "cors" } else { "same-origin" }.into(),
                ),
                ("sec-fetch-site".into(), "same-origin".into()),
            ]);
        }
        let response = net::fetch_blocking(page, request)?;
        if matches!(response.status, 301 | 302 | 303 | 307 | 308) {
            let new = response
                .header("location")
                .and_then(|value| current.join(value).ok())
                .ok_or("Invalid worker redirect")?;
            current = new;
            continue;
        }
        if response.url.origin() != url.origin()
            || !response.is_success()
            || crate::scripting::blocked_script_type(&response, true)
        {
            return Err("Invalid worker script response".into());
        }
        return Ok(response);
    }
    Err("Worker redirect limit exceeded".into())
}

/// A failed initial compilation ends startup and signals the worker
/// object. Exceptions after evaluation begins follow runtime reporting.
pub fn run_script(cx: &mut Cx<'_>, source: &str, url: &Url, module: bool) -> Result<(), String> {
    cx.page.workers.starting.set(true);
    let result = if module {
        cx.script.eval_module(source, url.as_str())
    } else {
        cx.script.eval_script(source, url.as_str(), 1).map(|_| ())
    };
    cx.page.workers.starting.set(false);
    if let Err(e) = result {
        if cx.page.workers.parse_failed.replace(false) {
            return Err(cx.script.describe_exception(&e));
        }
        cx.report_exception(&e);
    }
    Ok(())
}

/// The embedder delivers a message the owner posted to this worker.
pub fn deliver_to_worker(page: &PageState, data: MessageData) {
    event_loop::queue_task(page, "message", move |cx| {
        frames::dispatch_message(cx, EventTargetRef::Window, data, String::new(), None);
    });
}

fn decode_script(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

impl web::WorkerGlobalScopeImpl for Web {
    fn self_(_cx: &mut Cx<'_>) -> Fallible<WindowRef> {
        Ok(WindowRef::Local)
    }

    fn location(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        if let Some(id) = cx.page.workers.location.get() {
            return Ok(id);
        }
        let id = cx.page.alloc(WorkerLocationObject);
        cx.pin(id);
        cx.page.workers.location.set(Some(id));
        Ok(id)
    }

    fn navigator(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        if let Some(id) = cx.page.workers.navigator.get() {
            return Ok(id);
        }
        let id = cx.page.alloc(WorkerNavigatorObject);
        cx.pin(id);
        cx.page.workers.navigator.set(Some(id));
        Ok(id)
    }

    /// Fetches and runs each script in turn, synchronously.
    fn import_scripts(cx: &mut Cx<'_>, urls: Vec<String>) -> Fallible<()> {
        if cx.page.workers.module.get() {
            return Err(Exception::type_error(
                "Module workers cannot call importScripts",
            ));
        }
        let mut resolved = Vec::with_capacity(urls.len());
        for input in &urls {
            let url = cx.page.resolve_url(input).ok_or_else(|| {
                Exception::dom("SyntaxError", format!("'{input}' is not a valid URL"))
            })?;
            // Resolve the complete list, including blob URL entries,
            // before any imported script gets a chance to revoke them.
            let local =
                (url.scheme() == "blob").then(|| crate::file_api::resolve_blob(cx.page, &url));
            resolved.push((url, local));
        }
        for (url, local) in resolved {
            let mut request = NetRequest::get(url.clone(), RequestKind::Script);
            request.referrer = crate::referrer::for_document(cx.page, &url);
            let response = match local {
                Some(entry) => net::blob_response(&url, entry, None),
                None => net::fetch_blocking(cx.page, request),
            }
            .map_err(|e| {
                Exception::dom(
                    "NetworkError",
                    format!("importScripts failed for {url}: {e}"),
                )
            })?;
            if !(200..300).contains(&response.status) {
                return Err(Exception::dom(
                    "NetworkError",
                    format!("importScripts failed for {url}: HTTP {}", response.status),
                ));
            }
            if crate::scripting::blocked_script_type(&response, false) {
                return Err(Exception::network("The script MIME type was rejected"));
            }
            let source = decode_script(&response.body);
            let site = cx.script.caller_site();
            if let Err(error) = cx.script.eval_script(
                source.strip_prefix('\u{feff}').unwrap_or(&source),
                response.url.as_str(),
                1,
            ) {
                let cross = matches!(response.url.scheme(), "http" | "https")
                    && frames::origin_of(&response.url) != frames::origin_of(&cx.page.url.borrow());
                // A nested import can propagate the original exception
                // through multiple script evaluations. Preserve its site
                // unless this boundary must suppress cross-origin details.
                if !cross && cx.script.exception_site(&error).is_some() {
                    return Err(error);
                }
                let location = if cross {
                    site
                } else {
                    Some(catpaw_js::SourceSite {
                        url: response.url.to_string(),
                        line: 1,
                        column: 1,
                        function: String::new(),
                    })
                };
                let error = if cross {
                    Exception::network("Cross-origin imported script failed")
                } else {
                    error
                };
                let value = cx.script.exception_value(&error);
                if let Some(site) = location {
                    cx.script.remember_exception_site(&value, site);
                }
                return Err(Exception::Value(value));
            }
        }
        Ok(())
    }
}

impl web::DedicatedWorkerGlobalScopeImpl for Web {
    fn name(cx: &mut Cx<'_>) -> Fallible<String> {
        Ok(cx.page.workers.role().map(|r| r.name).unwrap_or_default())
    }

    fn post_message(cx: &mut Cx<'_>, message: Value, transfer: Vec<Value>) -> Fallible<()> {
        let data = frames::portable(cx, &message, transfer)?;
        // Closing discards future tasks, but the current task can still
        // post its last message to the owner.
        cx.page.workers.push(WorkerCommand::ToOwner { data });
        Ok(())
    }

    fn post_message_overload2(
        cx: &mut Cx<'_>,
        message: Value,
        options: web::StructuredSerializeOptions,
    ) -> Fallible<()> {
        Self::post_message(cx, message, options.transfer)
    }

    fn close(cx: &mut Cx<'_>) -> Fallible<()> {
        if !cx.page.workers.closed.replace(true) {
            cx.page.workers.push(WorkerCommand::Close);
        }
        Ok(())
    }
}

fn location_part(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&Url) -> String) -> Fallible<String> {
    cx.page.with::<WorkerLocationObject, _>(this, |_| ())?;
    Ok(f(&cx.page.url.borrow()))
}

impl web::WorkerLocationImpl for Web {
    fn href(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        location_part(cx, this, |u| u.to_string())
    }

    fn origin(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        location_part(cx, this, frames::origin_of)
    }

    fn protocol(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        location_part(cx, this, |u| format!("{}:", u.scheme()))
    }

    fn host(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        location_part(cx, this, |u| match (u.host_str(), u.port()) {
            (Some(h), Some(p)) => format!("{h}:{p}"),
            (Some(h), None) => h.to_string(),
            _ => String::new(),
        })
    }

    fn hostname(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        location_part(cx, this, |u| u.host_str().unwrap_or_default().to_string())
    }

    fn port(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        location_part(cx, this, |u| {
            u.port().map(|p| p.to_string()).unwrap_or_default()
        })
    }

    fn pathname(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        location_part(cx, this, |u| u.path().to_string())
    }

    fn search(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        location_part(cx, this, |u| match u.query() {
            Some(q) if !q.is_empty() => format!("?{q}"),
            _ => String::new(),
        })
    }

    fn hash(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        location_part(cx, this, |u| match u.fragment() {
            Some(f) if !f.is_empty() => format!("#{f}"),
            _ => String::new(),
        })
    }
}
