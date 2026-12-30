//! The network, as seen by the page.
//!
//! `catpaw-web` does no I/O itself. The embedder supplies a [`NetHost`];
//! requests started through it complete later, and the event loop delivers
//! each result to the callback registered for it.

use std::time::{Duration, Instant};

use url::Url;

use crate::page::{Cx, PageState};

/// What a request is for. Hosts may use it for prioritisation and policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestKind {
    /// A frame's document.
    Document,
    Script,
    Style,
    Xhr,
    Fetch,
    /// `navigator.sendBeacon()`: sent in the background, its response ignored.
    Beacon,
    Other,
}

#[derive(Clone, Debug)]
pub struct NetRequest {
    pub method: String,
    pub url: Url,
    /// Extra request headers. The host adds its own (User-Agent, cookies, ...).
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub kind: RequestKind,
    /// Allow passing uncompressed, non-cacheable bodies through to Fetch as they arrive.
    pub stream_body: bool,
    /// The referrer to send, the referrer policy already applied (`None`
    /// for no `Referer` header).
    pub referrer: Option<Url>,
    /// Whether cookies are sent with the request and stored from the
    /// response.
    pub credentials: bool,
    /// Whether the host follows redirects itself. Script-initiated
    /// requests follow them in the page, which checks each hop.
    pub follow_redirects: bool,
    /// Optional policy checked in the network host before following any redirect.
    pub reject_redirect: Option<fn(&Url) -> bool>,
    /// Where script started the request (`fetch`, `XMLHttpRequest.send`).
    pub site: Option<catpaw_js::SourceSite>,
    /// The fetch the request belongs to: its CORS preflight, the request
    /// itself and each redirect hop share this number (0 when no script
    /// made the request).
    pub chain: u64,
    /// Started by a timer that keeps setting itself again (polling).
    pub polling: bool,
}

impl NetRequest {
    pub fn get(url: Url, kind: RequestKind) -> Self {
        Self {
            method: "GET".to_string(),
            url,
            headers: Vec::new(),
            body: None,
            kind,
            stream_body: false,
            referrer: None,
            credentials: true,
            follow_redirects: true,
            reject_redirect: None,
            site: None,
            chain: 0,
            polling: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct NetResponse {
    /// Active transport token for a body whose headers arrived first.
    pub streaming: Option<u64>,
    /// The final URL, after redirects.
    pub url: Url,
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
    /// The decoded (content-encoding removed) body.
    pub body: Vec<u8>,
    pub redirected: bool,
    /// One or more HTTP redirect hops crossed an origin boundary.
    pub cross_origin_redirect: bool,
}

impl NetResponse {
    /// The first header named `name` (ASCII case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// A network failure (no response): a human-readable reason.
pub type NetResult = Result<NetResponse, String>;

/// An ordered body event following response header and origin checks.
pub enum BodyEvent {
    Data(u64, Vec<u8>),
    End(u64, Option<String>),
}

/// Receives the outcome of a request started with [`start_request`].
pub type NetCallback = Box<dyn FnOnce(&mut Cx<'_>, NetResult)>;

/// The embedder's network implementation.
/// What a WebSocket connection reports.
#[derive(Clone, Debug)]
pub enum WsEvent {
    /// The handshake succeeded.
    Open {
        protocol: String,
        extensions: String,
    },
    Text(String),
    Binary(Vec<u8>),
    /// Bytes accepted by the transport, excluding framing and extensions.
    Sent(u64),
    /// The connection is over. `clean` when a close handshake completed;
    /// `code` 1006 when it did not.
    Close {
        code: u16,
        reason: String,
        clean: bool,
    },
    /// The connection could not be made, or broke.
    Error(String),
}

/// What a page sends on a WebSocket.
#[derive(Clone, Debug)]
pub enum WsOutbound {
    Text(String),
    Binary(Vec<u8>),
    Close { code: Option<u16>, reason: String },
}

pub trait NetHost {
    /// Performs a request and waits for it (parser-blocking scripts,
    /// synchronous XHR).
    fn fetch_blocking(&self, request: NetRequest) -> NetResult;

    /// Starts a request that a [`NetHost::fetch_blocking`] of the same URL
    /// may ask for soon (the modules a module imports), so that it is on
    /// its way meanwhile; one never asked for is simply dropped. A host
    /// may ignore it.
    fn prefetch(&self, _request: NetRequest) {}

    /// Starts a request and returns a token identifying it. The result is
    /// later returned by [`NetHost::poll`].
    fn start(&self, request: NetRequest) -> u64;

    /// Returns the requests that have completed since the last call. With a
    /// `wait`, blocks up to that long for at least one to complete.
    fn poll(&self, wait: Option<Duration>) -> Vec<(u64, NetResult)>;

    /// Abandons a request; its result is never delivered.
    fn abort(&self, token: u64);

    /// Number of started requests that have not been delivered or aborted.
    fn inflight(&self) -> usize;

    /// Whether a started request is held back, unsent, until the embedder
    /// lets it go (it then does not keep the page busy).
    fn is_held(&self, _token: u64) -> bool {
        false
    }

    /// The `Cookie` header value script may see for `url` (`document.cookie`).
    fn cookies_for(&self, url: &Url) -> String;

    /// Stores a cookie set through `document.cookie`.
    fn set_cookie(&self, url: &Url, cookie: &str);

    /// Opens a WebSocket and returns a token for it; its events come from
    /// [`NetHost::poll_sockets`]. A host without sockets returns `None`.
    fn ws_connect(&self, _url: Url, _protocols: Vec<String>, _origin: String) -> Option<u64> {
        None
    }

    fn ws_send(&self, _token: u64, _message: WsOutbound) {}

    /// The socket events since the last call. [`NetHost::poll`] does the
    /// waiting: a socket being opened counts as in flight.
    fn poll_body_events(&self) -> Vec<BodyEvent> {
        Vec::new()
    }

    fn poll_sockets(&self) -> Vec<(u64, WsEvent)> {
        Vec::new()
    }
}

/// The response a `data:` URL stands for
/// (<https://fetch.spec.whatwg.org/#data-urls>), or `None` for any other
/// URL.
pub fn data_url_response(url: &Url) -> Option<NetResult> {
    use base64::Engine as _;
    if url.scheme() != "data" {
        return None;
    }
    let rest = url.path();
    let Some((media, payload)) = rest.split_once(',') else {
        return Some(Err("the data URL has no comma".to_string()));
    };
    let decoded = percent_decode(payload.as_bytes());
    let (media, base64_encoded) = match media.strip_suffix(";base64") {
        Some(media) => (media, true),
        None => (media, false),
    };
    let body = if base64_encoded {
        // Forgiving base64: ASCII whitespace is dropped and padding is optional.
        let compact: Vec<u8> = decoded
            .iter()
            .copied()
            .filter(|b| !b.is_ascii_whitespace())
            .collect();
        let engine = base64::engine::general_purpose::GeneralPurpose::new(
            &base64::alphabet::STANDARD,
            base64::engine::general_purpose::GeneralPurposeConfig::new()
                .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent)
                .with_decode_allow_trailing_bits(true),
        );
        match engine.decode(&compact) {
            Ok(bytes) => bytes,
            Err(_) => return Some(Err("the data URL is not valid base64".to_string())),
        }
    } else {
        decoded
    };
    let mut content_type = media.trim().to_string();
    if content_type.is_empty() {
        content_type = "text/plain;charset=US-ASCII".to_string();
    } else if content_type.starts_with(';') {
        content_type = format!("text/plain{content_type}");
    }
    Some(Ok(NetResponse {
        streaming: None,
        url: url.clone(),
        status: 200,
        status_text: "OK".to_string(),
        headers: vec![("content-type".to_string(), content_type)],
        body,
        redirected: false,
        cross_origin_redirect: false,
    }))
}

pub(crate) fn percent_decode(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
        if input[i] == b'%'
            && i + 2 < input.len()
            && let (Some(hi), Some(lo)) = (hex(input[i + 1]), hex(input[i + 2]))
        {
            out.push(hi * 16 + lo);
            i += 3;
        } else {
            out.push(input[i]);
            i += 1;
        }
    }
    out
}

/// A response the page answers itself: a `data:` URL, or a `blob:` URL
/// the page made.
pub fn local_response(page: &PageState, url: &Url) -> Option<NetResult> {
    if url.scheme() == "blob" {
        return Some(blob_response(
            url,
            crate::file_api::resolve_blob(page, url),
            None,
        ));
    }
    data_url_response(url)
}

/// Fetch parses a single range for blob URLs. Use exclusive offsets for
/// slicing. Only HTTP whitespace may surround the separators.
fn blob_range(header: &str, len: usize) -> Option<std::ops::Range<usize>> {
    fn trim(s: &str) -> &str {
        s.trim_matches([' ', '\t'])
    }
    fn number(s: &str) -> Option<usize> {
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(s.parse().unwrap_or(usize::MAX))
    }
    let (unit, value) = header.split_once('=')?;
    if trim(unit) != "bytes" {
        return None;
    }
    let (a, b) = value.split_once('-')?;
    let (a, b) = (trim(a), trim(b));
    let (start, end) = if a.is_empty() {
        (len.saturating_sub(number(b)?), len)
    } else {
        (
            number(a)?,
            if b.is_empty() {
                len
            } else {
                number(b)?.saturating_add(1).min(len)
            },
        )
    };
    (start < end).then_some(start..end)
}

pub(crate) fn blob_response(
    url: &Url,
    entry: Option<crate::file_api::BlobEntry>,
    range: Option<&str>,
) -> NetResult {
    let Some((bytes, mime)) = entry else {
        return Err("the blob URL is not known".into());
    };
    let mut url = url.clone();
    url.set_fragment(None);
    let mime = if crate::mime::parse(&mime).is_some() {
        mime
    } else {
        String::new()
    };
    let mut headers = vec![("content-type".into(), mime)];
    let (status, status_text, body) = if let Some(header) = range {
        let span = blob_range(header, bytes.len()).ok_or("invalid or unsatisfiable blob range")?;
        headers.push((
            "content-range".into(),
            format!("bytes {}-{}/{}", span.start, span.end - 1, bytes.len()),
        ));
        (206, "Partial Content", bytes[span].to_vec())
    } else {
        (200, "OK", bytes.to_vec())
    };
    headers.push(("content-length".into(), body.len().to_string()));
    Ok(NetResponse {
        streaming: None,
        url,
        status,
        status_text: status_text.into(),
        headers,
        body,
        redirected: false,
        cross_origin_redirect: false,
    })
}

fn policy_error(page: &PageState, request: &mut NetRequest) -> Option<&'static str> {
    if matches!(request.url.scheme(), "http" | "https") && crate::mixed_content::restricted(page) {
        if crate::mixed_content::insecure(&request.url) {
            return Some("Blocked mixed content");
        }
        if request.follow_redirects {
            request.reject_redirect = Some(crate::mixed_content::insecure)
        }
    }
    if matches!(
        request.kind,
        RequestKind::Xhr | RequestKind::Fetch | RequestKind::Beacon
    ) && !crate::csp::external(page, "connect-src", &request.url, None)
    {
        return Some("Blocked by Content Security Policy");
    }
    None
}

pub fn fetch_blocking(page: &PageState, mut request: NetRequest) -> NetResult {
    if let Some(error) = policy_error(page, &mut request) {
        return Err(error.into());
    }
    if let Some(result) = local_response(page, &request.url) {
        return result;
    }
    match page.net() {
        Some(net) => net.fetch_blocking(request),
        None => Err("no network available".to_string()),
    }
}

/// Asks the network to start `request` ahead of a [`fetch_blocking`] of it
/// (see [`NetHost::prefetch`]).
pub fn prefetch(page: &PageState, mut request: NetRequest) {
    if policy_error(page, &mut request).is_some() {
        return;
    }
    if local_response(page, &request.url).is_some() {
        return;
    }
    if let Some(net) = page.net() {
        net.prefetch(request);
    }
}

/// Starts a request whose result is passed to `callback` by the event loop.
/// Without a network the callback receives an error from a task, and no
/// token is returned.
pub fn start_request(
    page: &PageState,
    mut request: NetRequest,
    callback: impl FnOnce(&mut Cx<'_>, NetResult) + 'static,
) -> Option<u64> {
    if let Some(error) = policy_error(page, &mut request) {
        crate::event_loop::queue_task(page, "connection blocked", move |cx| {
            callback(cx, Err(error.into()))
        });
        return None;
    }
    if let Some(result) = local_response(page, &request.url) {
        crate::event_loop::queue_task(page, "data URL", move |cx| callback(cx, result));
        return None;
    }
    let Some(net) = page.net() else {
        crate::event_loop::queue_task(page, "network unavailable", move |cx| {
            callback(cx, Err("no network available".to_string()));
        });
        return None;
    };
    let mut request = request;
    request.polling = crate::settle::polling_now(page);
    let info = request_info(page, &request);
    let token = net.start(request);
    track(page, token, info, callback);
    Some(token)
}

/// Waits for a request the host started on its own for the page (a
/// frame's document, which the embedder fetches hop by hop), `token`
/// being the host's token for it: the event loop waits for its result as
/// for a request started here and passes it to `callback`.
pub fn track_request(
    page: &PageState,
    token: u64,
    request: &NetRequest,
    callback: impl FnOnce(&mut Cx<'_>, NetResult) + 'static,
) {
    track(page, token, request_info(page, request), callback);
}

fn request_info(page: &PageState, request: &NetRequest) -> crate::settle::RequestInfo {
    crate::settle::RequestInfo {
        method: request.method.clone(),
        url: request.url.clone(),
        kind: request.kind,
        initiator: crate::settle::current_initiator(page),
        site: request.site.clone(),
        virtual_start: page.clock.peek(),
        real_start: Instant::now(),
    }
}

fn track(
    page: &PageState,
    token: u64,
    info: crate::settle::RequestInfo,
    callback: impl FnOnce(&mut Cx<'_>, NetResult) + 'static,
) {
    page.net_started.borrow_mut().insert(token, info);
    page.net_callbacks
        .borrow_mut()
        .insert(token, Box::new(callback));
}

/// Starts a request and gives a future of its result, for a load that
/// waits inside the engine (a module's import): the event loop delivers
/// the response, and the future sees it when it is polled next. It never
/// wakes anyone: whoever polls it, polls again.
pub fn fetch_pending(
    page: &PageState,
    request: NetRequest,
    destination: &'static str,
) -> PendingResponse {
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    if let Some(result) = crate::scripting::ready_preload(page, &request.url, destination)
        .or_else(|| local_response(page, &request.url))
    {
        *slot.borrow_mut() = Some(result);
    } else if page.net().is_none() {
        *slot.borrow_mut() = Some(Err("no network available".to_string()));
    } else {
        let filled = slot.clone();
        let policy = crate::scripting::module_policy(page, &request.url);
        crate::scripting::request_module(
            page,
            request.url,
            request.credentials,
            destination,
            request.referrer,
            policy,
            move |_cx, result| {
                *filled.borrow_mut() = Some(result);
            },
        );
    }
    PendingResponse(slot)
}

/// A response on its way; see [`fetch_pending`].
pub struct PendingResponse(std::rc::Rc<std::cell::RefCell<Option<NetResult>>>);

impl std::future::Future for PendingResponse {
    type Output = NetResult;

    fn poll(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<NetResult> {
        match self.0.borrow_mut().take() {
            Some(result) => std::task::Poll::Ready(result),
            None => std::task::Poll::Pending,
        }
    }
}

pub(crate) const STOPPED: &str = "The window stopped loading";

/// Stop outstanding foreground transfers now, report completion on the
/// networking task source. Taking the callback first separates this
/// generation from any new request issued before the task runs.
pub fn stop(cx: &mut Cx<'_>) {
    if cx.script.has_navigation_api() {
        let _ = cx.script.navigation_lifecycle("historyStop", &[]);
    }
    let page = cx.page;
    page.navigation.borrow_mut().take();
    page.frames.stop_navigation();
    let Some(net) = page.net() else {
        return;
    };
    let mut pending: Vec<_> = page
        .net_started
        .borrow()
        .iter()
        .filter_map(|(&token, info)| {
            (!matches!(info.kind, RequestKind::Beacon | RequestKind::Document)).then_some(token)
        })
        .collect();
    pending.sort_unstable();
    for token in pending {
        let Some(callback) = page.net_callbacks.borrow_mut().remove(&token) else {
            continue;
        };
        page.net_started.borrow_mut().remove(&token);
        net.abort(token);
        crate::event_loop::queue_task(page, "stop loading", move |cx| {
            callback(cx, Err(STOPPED.to_string()))
        });
    }
    let readers: Vec<_> = page.body_readers.borrow().keys().copied().collect();
    for token in readers {
        net.abort(token);
        crate::streams::feed_network(cx, BodyEvent::End(token, Some(STOPPED.to_string())));
    }
}

/// Abandons a request started with [`start_request`].
pub fn abort_request(page: &PageState, token: u64) {
    page.net_started.borrow_mut().remove(&token);
    let waiting = page.net_callbacks.borrow_mut().remove(&token).is_some();
    let streaming = page.body_readers.borrow_mut().remove(&token).is_some();
    if (waiting || streaming)
        && let Some(net) = page.net()
    {
        net.abort(token);
    }
}

/// Number of requests whose results are still awaited, not counting
/// background ones such as beacons or those the embedder holds.
pub fn inflight(page: &PageState) -> usize {
    // Held beacons are already left out as background requests.
    let started = page.net_started.borrow();
    let held = page
        .net_callbacks
        .borrow()
        .keys()
        .filter(|&&token| crate::settle::is_held(page, token))
        .filter(|token| {
            started
                .get(token)
                .is_none_or(|info| info.kind != RequestKind::Beacon)
        })
        .count();
    page.net_callbacks
        .borrow()
        .len()
        .saturating_sub(page.background_requests.get() + held)
        + page.sockets.connecting(page)
        + page.body_readers.borrow().len()
}

/// How many WebSockets are open: the page may hear from them, but
/// nothing says when.
pub fn open_sockets(page: &PageState) -> usize {
    page.sockets.open(page)
}

/// How long, in real time, an awaited request could still complete before
/// a timer due at `deadline_ms` on the page clock would have fired, had
/// the page clock followed real time since the request started. A virtual
/// clock runs ahead of real time while script reads it in a loop; the
/// event loop waits this long for the network before firing the timer.
/// `None` when no request is in flight or real time has caught up. With
/// a settle policy, only requests it waits for count.
pub fn real_time_before(
    page: &PageState,
    deadline_ms: f64,
    policy: Option<&crate::settle::SettlePolicy>,
) -> Option<Duration> {
    let now = Instant::now();
    let started = page.net_started.borrow();
    started
        .iter()
        .filter(|(token, _)| page.net_callbacks.borrow().contains_key(token))
        .filter(|(token, _)| !crate::settle::is_held(page, **token))
        .filter(|(_, info)| policy.is_none_or(|p| crate::settle::waits_for(page, p, info)))
        .filter_map(|(_, info)| {
            let would_fire = info.real_start
                + Duration::from_secs_f64((deadline_ms - info.virtual_start).max(0.0) / 1000.0);
            let wait = would_fire.saturating_duration_since(now);
            (!wait.is_zero()).then_some(wait)
        })
        .max()
}

/// Delivers completed requests to their callbacks. Returns how many were
/// delivered.
pub fn deliver(cx: &mut Cx<'_>, wait: Option<Duration>) -> usize {
    let Some(net) = cx.page.net() else {
        return 0;
    };
    let mut delivered = 0;
    let page = cx.page;
    let results: Vec<_> = {
        let _span = crate::profile::span("wait", || "network".to_string());
        net.poll(wait).into_iter().collect()
    };
    for (token, result) in results {
        let streaming = result.as_ref().ok().and_then(|r| r.streaming).is_some();
        // A response may already be waiting after other script or frame
        // work. Account for the request's real elapsed time, including
        // its final poll, without double-counting overlapping requests.
        if let Some(started) = page.net_started.borrow_mut().remove(&token)
            && matches!(
                started.kind,
                RequestKind::Script | RequestKind::Style | RequestKind::Document
            )
            && matches!(started.url.scheme(), "http" | "https")
        {
            page.clock.advance_to(
                started.virtual_start + started.real_start.elapsed().as_secs_f64() * 1000.,
            );
        }
        let callback = page.net_callbacks.borrow_mut().remove(&token);
        if let Some(callback) = callback {
            let _span = crate::profile::span("step", || "network response".to_string());
            let initiator = crate::settle::Initiator::Task("network");
            crate::settle::with_initiator(page, initiator, || {
                callback(cx, result);
                cx.checkpoint();
            });
            delivered += 1;
        }
        // An opaque, failed, or aborted CORS response never acquires a
        // reader. Its bytes must not reach a web-visible stream.
        if streaming && !page.body_readers.borrow().contains_key(&token) {
            net.abort(token);
        }
    }
    for event in net.poll_body_events() {
        crate::streams::feed_network(cx, event);
        cx.checkpoint();
        delivered += 1;
    }
    for (token, event) in net.poll_sockets() {
        let _span = crate::profile::span("step", || "network socket".to_string());
        let initiator = crate::settle::Initiator::Task("socket");
        crate::settle::with_initiator(page, initiator, || {
            crate::websocket::on_event(cx, token, event);
            cx.checkpoint();
        });
        delivered += 1;
    }
    delivered
}
