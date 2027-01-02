//! The HTTP client: hyper (HTTP/1.1 and HTTP/2 over ALPN) with rustls,
//! redirects, cookies, content decoding and optional Web Bot Auth signing.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use http::header::{
    ACCEPT, ACCEPT_ENCODING, ACCEPT_LANGUAGE, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE,
    COOKIE, HOST, LOCATION, USER_AGENT,
};
use http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, Uri};
use http_body_util::{BodyExt, Full};
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::{TokioExecutor, TokioTimer};
use url::Url;

use crate::bot_auth::{BotAuthConfig, BotAuthSigner};
use crate::cookies::CookieJar;
use crate::decode::decode_body;
use crate::policy::{self, FilteringResolver};

/// The default User-Agent: the product and where a site owner learns what
/// it is. Deployers who register as a signed agent set their own, with
/// their contact URL.
pub const DEFAULT_USER_AGENT: &str = concat!(
    "CatPaw/",
    env!("CARGO_PKG_VERSION"),
    " (+https://catpaw.sh/bot)"
);

pub const DEFAULT_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
pub const DEFAULT_ACCEPT_ENCODING: &str = "gzip, deflate, br, zstd";

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("blocked mixed content")]
    MixedContent,
    #[error("the page is offline")]
    Offline,
    #[error("unsupported URL scheme `{0}`")]
    UnsupportedScheme(String),
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
    #[error("request failed: {0}")]
    Transport(#[from] hyper_util::client::legacy::Error),
    #[error("http error: {0}")]
    Http(#[from] http::Error),
    #[error("reading body failed: {0}")]
    Body(#[from] hyper::Error),
    #[error("too many redirects (limit {0})")]
    TooManyRedirects(usize),
    #[error("timed out after {0:?}")]
    Timeout(Duration),
    #[error("could not save the download: {0}")]
    Download(String),
    #[error("content decoding failed: {0}")]
    Decode(String),
    #[error("TLS configuration failed: {0}")]
    Tls(String),
    #[error("bot auth: {0}")]
    BotAuth(#[from] crate::bot_auth::BotAuthError),
    #[error("the response is larger than the {0} byte limit")]
    TooLarge(usize),
    #[error("refused: {0} (private networks are off by default)")]
    PrivateAddress(String),
    #[error("proxy: {0}")]
    Proxy(String),
    #[error("replay: {0}")]
    Replay(String),
    #[error("replay: no recorded answer for {} {}", .0.method, .0.url)]
    Unrecorded(Box<Unrecorded>),
}

/// The page thread can be occupied by synchronous JavaScript for many
/// seconds. Its connection tasks may not have polled a peer's close
/// before the next navigation. Limit idle retention on checkout too,
/// without replaying partially sent requests or changing their deadlines.
const CONNECTION_IDLE: Duration = Duration::from_secs(3);

impl NetError {
    /// Map the network failure chain to the transport category exposed
    /// by DevTools, without depending on platform-specific message text.
    pub fn inspector_error(&self) -> &'static str {
        let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(self);
        while let Some(e) = cause {
            if let Some(io) = e.downcast_ref::<std::io::Error>() {
                use std::io::ErrorKind::*;
                match io.kind() {
                    ConnectionRefused => return "net::ERR_CONNECTION_REFUSED",
                    ConnectionReset => return "net::ERR_CONNECTION_RESET",
                    ConnectionAborted => return "net::ERR_CONNECTION_ABORTED",
                    TimedOut => return "net::ERR_TIMED_OUT",
                    UnexpectedEof => return "net::ERR_EMPTY_RESPONSE",
                    _ => {}
                }
            }
            if let Some(transport) = e.downcast_ref::<hyper::Error>()
                && transport.is_incomplete_message()
            {
                return "net::ERR_EMPTY_RESPONSE";
            }
            cause = e.source();
        }
        match self {
            Self::Offline => "net::ERR_INTERNET_DISCONNECTED",
            Self::Timeout(_) => "net::ERR_TIMED_OUT",
            Self::PrivateAddress(_) => "net::ERR_ACCESS_DENIED",
            Self::InvalidUrl(_) => "net::ERR_INVALID_URL",
            Self::TooManyRedirects(_) => "net::ERR_TOO_MANY_REDIRECTS",
            Self::Decode(_) => "net::ERR_CONTENT_DECODING_FAILED",
            Self::TooLarge(_) => "net::ERR_FILE_TOO_BIG",
            _ => "net::ERR_FAILED",
        }
    }
}

/// The hop a replay has no answer for, as it would be sent: where a
/// request made with [`RequestOptions::replay_only`] stopped.
#[derive(Debug, Clone)]
pub struct Unrecorded {
    pub method: Method,
    pub url: Url,
    pub body: Option<Bytes>,
    /// The URLs that redirected to it, in order.
    pub redirect_chain: Vec<Url>,
}

#[derive(Debug, Clone)]
pub struct NetConfig {
    pub user_agent: String,
    pub accept_language: String,
    pub max_redirects: usize,
    /// Overall budget for one hop (connect, headers, body).
    pub timeout: Duration,
    pub bot_auth: Option<BotAuthConfig>,
    /// The most bytes a response body may have on the wire.
    pub max_response_bytes: usize,
    /// The most bytes a response body may decode to.
    pub max_decoded_bytes: usize,
    /// The most bytes a download saved to disk may have.
    pub max_download_bytes: u64,
    /// Whether requests may go to loopback, private and link-local
    /// addresses (off by default: a page must not reach the machine or its
    /// network).
    pub allow_private_network: bool,
    /// The HTTP (`CONNECT`) or SOCKS5 proxies connections go through; none
    /// by default.
    pub proxy: crate::proxy::Proxies,
    /// Cookies to start with, as [`CookieJar::to_json`] writes them.
    pub cookies_json: Option<String>,
    /// Record the traffic as HAR, or answer from such a recording.
    pub recording: Option<crate::har::Recording>,
    /// Opt-in, bounded network observations for attached developer tools.
    pub inspection: Option<NetworkLog>,
}

impl Default for NetConfig {
    fn default() -> Self {
        Self {
            user_agent: DEFAULT_USER_AGENT.to_string(),
            accept_language: "en-US,en;q=0.9".to_string(),
            max_redirects: 20,
            timeout: Duration::from_secs(30),
            bot_auth: None,
            max_response_bytes: 32 * 1024 * 1024,
            max_download_bytes: 4 * 1024 * 1024 * 1024,
            max_decoded_bytes: 64 * 1024 * 1024,
            allow_private_network: false,
            proxy: crate::proxy::Proxies::default(),
            cookies_json: None,
            recording: None,
            inspection: None,
        }
    }
}

/// Per-request options.
#[derive(Debug, Clone)]
pub struct RequestOptions {
    /// Resource destination for the optional inspector.
    pub destination: &'static str,
    /// First spelling supplied by XMLHttpRequest before combining values.
    pub header_spellings: Vec<String>,
    /// Extra headers; they override the client defaults.
    pub headers: HeaderMap,
    pub body: Option<Bytes>,
    pub follow_redirects: bool,
    /// An optional subresource policy to check before any redirected request.
    pub reject_redirect: Option<fn(&Url) -> bool>,
    /// Whether to send cookies with the request and store the ones the
    /// response sets.
    pub credentials: bool,
    /// Where the request's entries go in a recording (see
    /// [`NetClient::reserve_place`]); without one it takes the next place
    /// when it is sent.
    pub place: Option<crate::har::Place>,
    /// While replaying, stop at the first hop the recording has no answer
    /// for, with [`NetError::Unrecorded`], rather than send it to the
    /// network ([`crate::Misses::Live`]): the caller sends the rest where
    /// it can wait for the network.
    pub replay_only: bool,
    /// A navigation: a file it is answered with is saved to disk as it
    /// arrives (when the client has a download directory and does not
    /// record), the response then carrying [`Response::saved`].
    pub download: Option<crate::download::DownloadRequest>,
    /// Per-request network observation log overriding `NetConfig::inspection`.
    pub inspection: Option<NetworkLog>,
}

impl Default for RequestOptions {
    fn default() -> Self {
        Self {
            destination: "Other",
            header_spellings: Vec::new(),
            headers: HeaderMap::new(),
            body: None,
            follow_redirects: true,
            reject_redirect: None,
            credentials: true,
            place: None,
            replay_only: false,
            download: None,
            inspection: None,
        }
    }
}

/// A fully buffered, content-decoded response.
#[derive(Debug)]
pub struct Response {
    /// The final URL after redirects.
    pub url: Url,
    /// The HTTP/1 reason phrase as a ByteString. HTTP/2 has none.
    pub status_text: String,
    /// Original fields for Fetch and XHR when decoding changes the
    /// representation. Other consumers use the decoded headers.
    pub wire_headers: Option<HeaderMap>,
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
    /// URLs that redirected, in order.
    pub redirect_chain: Vec<Url>,
    /// A file the response is being saved to, the body then empty (see
    /// [`RequestOptions::download`]).
    pub saved: Option<std::sync::Arc<crate::download::DownloadProgress>>,
}

impl Response {
    /// The `Content-Type` header value.
    pub fn content_type(&self) -> Option<&str> {
        self.headers.get(CONTENT_TYPE).and_then(|v| v.to_str().ok())
    }

    /// The MIME essence (`type/subtype`, lowercase) without parameters.
    pub fn mime_essence(&self) -> Option<String> {
        self.content_type().map(|ct| {
            ct.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
    }

    /// The `charset` parameter of `Content-Type`, if any.
    pub fn charset(&self) -> Option<String> {
        self.content_type()?
            .split(';')
            .skip(1)
            .map(str::trim)
            .find_map(|p| {
                let (k, v) = p.split_once('=')?;
                if k.trim().eq_ignore_ascii_case("charset") {
                    Some(v.trim().trim_matches('"').to_ascii_lowercase())
                } else {
                    None
                }
            })
    }

    pub fn is_html(&self) -> bool {
        matches!(
            self.mime_essence().as_deref(),
            Some("text/html") | Some("application/xhtml+xml")
        )
    }

    /// True if the server answered with a Cloudflare challenge page
    /// (`cf-mitigated: challenge`); see ADR 0003.
    pub fn is_cloudflare_challenge(&self) -> bool {
        self.headers
            .get("cf-mitigated")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("challenge"))
    }
}

/// A response as observed on the transport. Keep handles to decoded
/// bytes so DevTools can retrieve binary resources after delivery.
#[derive(Clone)]
pub struct ResponseObservation {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Option<Bytes>,
    pub decoded_len: usize,
    pub encoded_len: usize,
    pub header_len: usize,
    pub received: Instant,
    pub address: Option<std::net::SocketAddr>,
    pub protocol: &'static str,
}

#[derive(Clone)]
pub struct Observation {
    pub method: Method,
    pub url: Url,
    pub destination: &'static str,
    pub request_headers: HeaderMap,
    pub post_data: Option<Bytes>,
    pub started: Instant,
    pub finished: Instant,
    pub wall_time: std::time::SystemTime,
    pub response: Result<ResponseObservation, &'static str>,
    pub hop: usize,
}

/// Shared by the document transport and its resource clients. Never
/// serialized into session state or written to disk.
#[derive(Default, Clone)]
pub struct NetworkLog(std::sync::Arc<std::sync::Mutex<Observations>>);
/// Bounded, opt-in records of actual WebSocket exchanges.
pub enum SocketActivity {
    Created {
        url: Url,
        origin: String,
        protocols: String,
    },
    Opened {
        status: u16,
        headers: HeaderMap,
    },
    Frame {
        sent: bool,
        binary: bool,
        data: Vec<u8>,
    },
    Closed {
        error: Option<String>,
    },
}

pub struct SocketRecord {
    pub token: u64,
    pub instant: Instant,
    pub wall: std::time::SystemTime,
    pub activity: SocketActivity,
}

type Interceptor = std::sync::Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;

#[derive(Default)]
struct Observations {
    intercept: Option<Interceptor>,
    sockets: std::collections::VecDeque<(usize, SocketRecord)>,
    socket_bytes: usize,
    offline: bool,
    events: std::collections::VecDeque<(usize, Observation)>,
    bytes: usize,
}

impl std::fmt::Debug for NetworkLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NetworkLog(..)")
    }
}

impl NetworkLog {
    /// All clients attached to this page observe one network override.
    pub fn set_offline(&self, offline: bool) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).offline = offline;
    }

    /// Authorize a request-stage pause before the transport is started.
    /// Controllers never gain access to the transport's cookie jar.
    pub fn set_interceptor(&self, filter: Option<Interceptor>) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).intercept = filter;
    }
    pub fn intercepts(&self, dest: &str, url: &Url) -> bool {
        if !matches!(url.scheme(), "http" | "https") {
            return false;
        }
        let filter = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .intercept
            .clone();
        filter.is_some_and(|f| f(dest, url.as_str()))
    }

    pub(crate) fn offline(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).offline
    }

    pub fn record_socket(&self, token: u64, activity: SocketActivity) {
        let len = match &activity {
            SocketActivity::Created {
                url,
                origin,
                protocols,
            } => url.as_str().len() + origin.len() + protocols.len(),
            SocketActivity::Opened { headers, .. } => headers
                .iter()
                .map(|(n, v)| n.as_str().len() + v.as_bytes().len())
                .sum(),
            SocketActivity::Frame { data, .. } => data.len(),
            SocketActivity::Closed { error } => error.as_ref().map_or(0, String::len),
        };
        if len > 1024 * 1024 {
            return;
        }
        let mut log = self.0.lock().unwrap_or_else(|e| e.into_inner());
        while log.sockets.len() >= 128 || log.socket_bytes + len > 4 * 1024 * 1024 {
            if let Some((bytes, _)) = log.sockets.pop_front() {
                log.socket_bytes -= bytes;
            } else {
                break;
            }
        }
        log.socket_bytes += len;
        log.sockets.push_back((
            len,
            SocketRecord {
                token,
                instant: Instant::now(),
                wall: std::time::SystemTime::now(),
                activity,
            },
        ));
    }

    pub fn take_sockets(&self) -> Vec<SocketRecord> {
        let mut log = self.0.lock().unwrap_or_else(|e| e.into_inner());
        log.socket_bytes = 0;
        log.sockets.drain(..).map(|(_, e)| e).collect()
    }

    fn push(&self, entry: Observation) {
        const MAX_BYTES: usize = 16 * 1024 * 1024;
        let size = |h: &HeaderMap| {
            h.iter()
                .map(|(k, v)| k.as_str().len() + v.as_bytes().len())
                .sum::<usize>()
        };
        let bytes = entry.url.as_str().len()
            + size(&entry.request_headers)
            + entry.post_data.as_ref().map_or(0, Bytes::len)
            + entry.response.as_ref().map_or(0, |r| {
                size(&r.headers) + r.body.as_ref().map_or(0, Bytes::len)
            });
        if bytes > MAX_BYTES {
            return;
        }
        let mut log = self.0.lock().unwrap_or_else(|e| e.into_inner());
        while log.events.len() >= 256 || log.bytes + bytes > MAX_BYTES {
            if let Some((old, _)) = log.events.pop_front() {
                log.bytes -= old;
            } else {
                break;
            }
        }
        log.bytes += bytes;
        log.events.push_back((bytes, entry));
    }

    pub fn take(&self) -> Vec<Observation> {
        let mut log = self.0.lock().unwrap_or_else(|e| e.into_inner());
        log.bytes = 0;
        let mut items: Vec<_> = log.events.drain(..).map(|(_, item)| item).collect();
        drop(log);
        items.sort_by_key(|e| e.started);
        items
    }
}

struct Hop {
    status_text: String,
    wire_headers: Option<HeaderMap>,
    header_len: usize,
    received: Instant,
    address: Option<std::net::SocketAddr>,
    protocol: &'static str,
    encoded_len: usize,
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
    saved: Option<std::sync::Arc<crate::download::DownloadProgress>>,
}

struct TlsClients {
    inner: Client<Connector, Full<Bytes>>,
    h1: Client<Connector, Full<Bytes>>,
    connector: Connector,
    websocket_h1: Connector,
}

/// An HTTP client with its own cookie jar and identity.
pub struct NetClient {
    transport: Transport,
    plain: std::sync::OnceLock<Client<Transport, Full<Bytes>>>,
    tls: std::sync::OnceLock<TlsClients>,
    protocols: Protocols,
    ws_opening: std::sync::Mutex<
        std::collections::HashMap<(String, u16), std::sync::Weak<tokio::sync::Mutex<()>>>,
    >,
    config: NetConfig,
    cookies: CookieJar,
    signer: Option<BotAuthSigner>,
    recorder: Option<crate::har::Recorder>,
    replayer: Option<crate::har::Replayer>,
    /// Where downloads are saved; none keeps them in memory, as other
    /// responses are.
    download_dir: std::sync::Mutex<Option<std::path::PathBuf>>,
}

/// What the client has learnt about the HTTP versions of hosts.
#[derive(Default, Debug)]
struct HostProtocols {
    /// Hosts (authorities) seen answering over HTTP/2.
    h2: HashSet<String>,
    /// Hosts whose HTTP/2 stalls: they get HTTP/1.1 from then on.
    stalled: HashSet<String>,
    /// The requests sent to each host on the client that may speak
    /// HTTP/2, as evidence of a stall.
    traffic: HashMap<String, Traffic>,
}

/// One host's requests on the client that may speak HTTP/2.
#[derive(Default, Debug)]
struct Traffic {
    /// How many have been sent: each request's number, counting from 1.
    sent: u64,
    /// The highest number of a request answered over HTTP/2.
    answered: u64,
    /// When a request was last answered over HTTP/2.
    answered_at: Option<tokio::time::Instant>,
    /// How many have waited for their response headers longer than
    /// [`HTTP2_STALL`], and wait still.
    waiting: usize,
}

/// [`HostProtocols`], and a signal for the requests waiting long on
/// HTTP/2 whenever there may be news of their host.
#[derive(Default, Debug)]
struct Protocols {
    known: std::sync::Mutex<HostProtocols>,
    news: tokio::sync::Notify,
}

/// How long a request that may go over HTTP/2 waits for its response
/// headers before the client looks for evidence that the host's HTTP/2
/// stalls. Some servers (Heroku's router among them) at times leave
/// streams multiplexed on one connection unanswered while other streams,
/// and separate connections, are served in a second; but a request that
/// takes long is often meant to (a long poll), and sending it again would
/// repeat it.
///
/// The rule: a GET, HEAD or OPTIONS that has waited this long is sent
/// again, over an HTTP/1.1 connection of its own, only on evidence that
/// the host's HTTP/2 stalls: the host answered another request over
/// HTTP/2 since this one was sent (the connection serves other streams,
/// not this one; two requests sent at once to a host not met before are
/// multiplexed on the first connection, and the second may be the one
/// left), or, on a host known to speak HTTP/2, another request has waited
/// this long at the same time. The host then gets HTTP/1.1 for the
/// client's life, so the requests waiting when the evidence comes are the
/// only ones ever sent twice. A request waiting without such evidence is
/// left to be answered or to time out: a long poll is not repeated while
/// it is its host's only traffic, and at most once in a client's life
/// when it is not. A host that answers over HTTP/1.1 gives no evidence.
const HTTP2_STALL: Duration = Duration::from_secs(2);

/// How a request sent over HTTP/2 ended.
#[derive(Debug, PartialEq, Eq)]
enum H2Wait<T> {
    /// It was answered (or failed) on its own.
    Done(T),
    /// The host's HTTP/2 stalls: send the request again over HTTP/1.1.
    Resend,
    /// The time allowed ran out.
    TimedOut,
}

/// A request counted as waiting long on HTTP/2, until dropped.
struct Waiting<'a> {
    protocols: &'a Protocols,
    host: String,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if let Some(traffic) = self.protocols.lock().traffic.get_mut(&self.host) {
            traffic.waiting = traffic.waiting.saturating_sub(1);
        }
    }
}

impl Protocols {
    fn lock(&self) -> std::sync::MutexGuard<'_, HostProtocols> {
        self.known.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[cfg(test)]
    fn is_stalled(&self, host: &str) -> bool {
        self.lock().stalled.contains(host)
    }

    /// Numbers a request to `host` as it is sent on the client that may
    /// speak HTTP/2.
    fn sent(&self, host: &str) -> u64 {
        let mut known = self.lock();
        let traffic = known.traffic.entry(host.to_string()).or_default();
        traffic.sent += 1;
        traffic.sent
    }

    /// Notes that request `number` to `host` was answered over HTTP/2.
    fn answered_h2(&self, host: &str, number: u64) {
        {
            let mut known = self.lock();
            known.h2.insert(host.to_string());
            let traffic = known.traffic.entry(host.to_string()).or_default();
            traffic.answered = traffic.answered.max(number);
            traffic.answered_at = Some(tokio::time::Instant::now());
        }
        self.news.notify_waiters();
    }

    /// Counts a request to `host` as waiting long.
    fn start_waiting(&self, host: &str) -> Waiting<'_> {
        self.lock()
            .traffic
            .entry(host.to_string())
            .or_default()
            .waiting += 1;
        self.news.notify_waiters();
        Waiting {
            protocols: self,
            host: host.to_string(),
        }
    }

    /// Whether there is evidence that `host`'s HTTP/2 stalls for request
    /// `number`, which waits long (see [`HTTP2_STALL`]). Evidence found
    /// marks the host, and the other requests waiting on it are told.
    fn stalls(&self, host: &str, number: u64, sent_at: tokio::time::Instant) -> bool {
        let found = {
            let mut known = self.lock();
            if known.stalled.contains(host) {
                return true;
            }
            let speaks_h2 = known.h2.contains(host);
            let found = known.traffic.get(host).is_some_and(|traffic| {
                traffic.answered > number
                    || traffic.answered_at.is_some_and(|at| at > sent_at)
                    || (speaks_h2 && traffic.waiting >= 2)
            });
            if found {
                known.stalled.insert(host.to_string());
            }
            found
        };
        if found {
            self.news.notify_waiters();
        }
        found
    }

    /// Waits up to `budget` for `response`, request `number` to `host` sent
    /// over HTTP/2, and says to send it again when, after `stall`, there
    /// is evidence that the host stalls (see [`HTTP2_STALL`]).
    async fn wait_h2<F: std::future::Future>(
        &self,
        host: &str,
        number: u64,
        response: F,
        stall: Duration,
        budget: Duration,
    ) -> H2Wait<F::Output> {
        let sent_at = tokio::time::Instant::now();
        tokio::pin!(response);
        let deadline = tokio::time::sleep(budget);
        tokio::pin!(deadline);
        tokio::select! {
            out = &mut response => return H2Wait::Done(out),
            _ = &mut deadline => return H2Wait::TimedOut,
            _ = tokio::time::sleep(stall) => {}
        }
        let _waiting = self.start_waiting(host);
        loop {
            let news = self.news.notified();
            tokio::pin!(news);
            news.as_mut().enable();
            if self.stalls(host, number, sent_at) {
                return H2Wait::Resend;
            }
            tokio::select! {
                out = &mut response => return H2Wait::Done(out),
                _ = &mut deadline => return H2Wait::TimedOut,
                _ = &mut news => {}
            }
        }
    }
}

impl std::fmt::Debug for NetClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetClient")
            .field("config", &self.config)
            .field("cookies", &self.cookies)
            .field("signer", &self.signer)
            .finish()
    }
}

// Trust anchors are process configuration. Keep client sessions, tickets and
// connection state private to each client even when the worker is reused.
fn build_tls_config() -> Result<rustls::ClientConfig, NetError> {
    static BASE: std::sync::OnceLock<rustls::ClientConfig> = std::sync::OnceLock::new();
    if let Some(base) = BASE.get() {
        let mut config = base.clone();
        config.resumption = rustls::client::Resumption::default();
        return Ok(config);
    }
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    if let Some(file) = std::env::var_os("CROWSER_EXTRA_CA_CERTS") {
        use rustls::pki_types::{CertificateDer, pem::PemObject};
        let certs = CertificateDer::pem_file_iter(file)
            .map_err(|e| NetError::Tls(format!("reading additional CA file: {e}")))?;
        let mut count = 0;
        for cert in certs {
            let cert = cert.map_err(|e| NetError::Tls(format!("invalid CA certificate: {e}")))?;
            roots
                .add(cert)
                .map_err(|e| NetError::Tls(format!("invalid CA certificate: {e}")))?;
            count += 1;
        }
        if count == 0 {
            return Err(NetError::Tls(
                "no certificates in CROWSER_EXTRA_CA_CERTS".into(),
            ));
        }
    }
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| NetError::Tls(e.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let _ = BASE.set(config.clone());
    Ok(config)
}

fn is_redirect(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::MOVED_PERMANENTLY
            | StatusCode::FOUND
            | StatusCode::SEE_OTHER
            | StatusCode::TEMPORARY_REDIRECT
            | StatusCode::PERMANENT_REDIRECT
    )
}

/// The transport: TLS over a direct connection, or over a tunnel through
/// the proxy.
pub(crate) type Connector = HttpsConnector<Transport>;

/// The routes out: directly, or through the proxy for the target's scheme
/// unless its host is to be reached directly.
#[derive(Clone)]
pub(crate) struct Transport {
    direct: ProxyOrDirect,
    https: Option<ProxyOrDirect>,
    http: Option<ProxyOrDirect>,
    proxies: std::sync::Arc<crate::proxy::Proxies>,
}

impl Transport {
    fn new(config: &NetConfig) -> Result<Self, NetError> {
        let mut direct = HttpConnector::new_with_resolver(FilteringResolver {
            allow_private: config.allow_private_network,
        });
        direct.enforce_http(false);
        direct.set_nodelay(true);
        let via = |proxy: &Option<Url>| proxy.as_ref().map(proxy_connector).transpose();
        Ok(Self {
            direct: ProxyOrDirect::Direct(direct),
            https: via(&config.proxy.https)?,
            http: via(&config.proxy.http)?,
            proxies: std::sync::Arc::new(config.proxy.clone()),
        })
    }

    fn route(&mut self, uri: &Uri) -> &mut ProxyOrDirect {
        let scheme = uri.scheme_str().unwrap_or("http");
        let host = uri.host().unwrap_or_default();
        if self.proxies.for_target(scheme, host).is_none() {
            return &mut self.direct;
        }
        let proxy = match scheme {
            "https" | "wss" => self.https.as_mut(),
            _ => self.http.as_mut(),
        };
        match proxy {
            Some(proxy) => proxy,
            None => &mut self.direct,
        }
    }
}

impl tower_service::Service<Uri> for Transport {
    type Response = hyper_util::rt::TokioIo<tokio::net::TcpStream>;
    type Error = Box<dyn std::error::Error + Send + Sync>;
    type Future = std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Self::Response, Self::Error>> + Send>,
    >;

    fn poll_ready(
        &mut self,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        // Every route is a connector that is always ready.
        std::task::Poll::Ready(Ok(()))
    }

    fn call(&mut self, uri: Uri) -> Self::Future {
        self.route(&uri).call(uri)
    }
}

/// A connector through `proxy`.
fn proxy_connector(proxy: &Url) -> Result<ProxyOrDirect, NetError> {
    // The proxy itself may well be on a private network; the target's
    // address is the proxy's business.
    let (uri, auth) = policy::proxy_parts(proxy).map_err(NetError::Proxy)?;
    let mut via = HttpConnector::new_with_resolver(FilteringResolver {
        allow_private: true,
    });
    via.enforce_http(false);
    Ok(if proxy.scheme().starts_with("socks5") {
        let mut socks = hyper_util::client::legacy::connect::proxy::SocksV5::new(uri, via);
        if !proxy.username().is_empty() {
            socks = socks.with_auth(
                proxy.username().to_string(),
                proxy.password().unwrap_or_default().to_string(),
            );
        }
        ProxyOrDirect::Socks(socks)
    } else {
        let mut tunnel = hyper_util::client::legacy::connect::proxy::Tunnel::new(uri, via);
        if let Some(auth) = auth {
            tunnel = tunnel.with_auth(auth);
        }
        ProxyOrDirect::Tunnel(tunnel)
    })
}

/// A connection made directly (names resolved and filtered here) or
/// through a `CONNECT` or SOCKS5 proxy (which resolves the target).
#[derive(Clone)]
pub(crate) enum ProxyOrDirect {
    Direct(HttpConnector<FilteringResolver>),
    Tunnel(hyper_util::client::legacy::connect::proxy::Tunnel<HttpConnector<FilteringResolver>>),
    Socks(hyper_util::client::legacy::connect::proxy::SocksV5<HttpConnector<FilteringResolver>>),
}

impl tower_service::Service<Uri> for ProxyOrDirect {
    type Response = hyper_util::rt::TokioIo<tokio::net::TcpStream>;
    type Error = Box<dyn std::error::Error + Send + Sync>;
    type Future = std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Self::Response, Self::Error>> + Send>,
    >;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        match self {
            ProxyOrDirect::Direct(c) => c.poll_ready(cx).map_err(Into::into),
            ProxyOrDirect::Tunnel(c) => c.poll_ready(cx).map_err(Into::into),
            ProxyOrDirect::Socks(c) => c.poll_ready(cx).map_err(Into::into),
        }
    }

    fn call(&mut self, uri: Uri) -> Self::Future {
        match self {
            ProxyOrDirect::Direct(c) => {
                let fut = c.call(uri);
                Box::pin(async move { fut.await.map_err(Into::into) })
            }
            ProxyOrDirect::Tunnel(c) => {
                let fut = c.call(uri);
                Box::pin(async move { fut.await.map_err(Into::into) })
            }
            ProxyOrDirect::Socks(c) => {
                let fut = c.call(uri);
                Box::pin(async move { fut.await.map_err(Into::into) })
            }
        }
    }
}

/// A response observer receives the headers first (None), then each
/// uncompressed event stream chunk. Normal request policy still applies.
pub type StreamObserver<'a> = dyn Fn(&Url, &str, &HeaderMap, Option<&[u8]>) + Sync + 'a;

impl NetClient {
    // Cleartext requests never negotiate ALPN. Keep the same filtered,
    // proxy-aware transport and connection reuse without building either
    // TLS pool, loading trust anchors or registering HTTP/2 stall timers.
    fn tls(&self) -> Result<&TlsClients, NetError> {
        if let Some(clients) = self.tls.get() {
            return Ok(clients);
        }
        let tls = build_tls_config()?;
        let transport = self.transport.clone();
        let https = hyper_rustls::HttpsConnectorBuilder::new()
            .with_tls_config(tls.clone())
            .https_or_http()
            .enable_http1()
            .enable_http2()
            .wrap_connector(transport.clone());
        let inner = Client::builder(TokioExecutor::new())
            .http1_title_case_headers(true)
            .pool_timer(TokioTimer::new())
            .pool_idle_timeout(CONNECTION_IDLE)
            .build(https.clone());
        let https_h1 = hyper_rustls::HttpsConnectorBuilder::new()
            .with_tls_config(tls)
            .https_or_http()
            .enable_http1()
            .wrap_connector(transport);
        let h1 = Client::builder(TokioExecutor::new())
            .http1_title_case_headers(true)
            .pool_timer(TokioTimer::new())
            .pool_idle_timeout(CONNECTION_IDLE)
            .build(https_h1.clone());
        Ok(self.tls.get_or_init(|| TlsClients {
            inner,
            h1,
            connector: https,
            websocket_h1: https_h1,
        }))
    }

    pub fn new(config: NetConfig) -> Result<Self, NetError> {
        let transport = Transport::new(&config)?;
        // Preserve eager diagnostics for an explicitly supplied CA bundle.
        if std::env::var_os("CROWSER_EXTRA_CA_CERTS").is_some() {
            build_tls_config()?;
        }
        let signer = config
            .bot_auth
            .as_ref()
            .map(BotAuthSigner::new)
            .transpose()?;
        let cookies = CookieJar::new();
        if let Some(json) = &config.cookies_json {
            cookies
                .load_json(json)
                .map_err(|e| NetError::InvalidUrl(format!("cookie file: {e}")))?;
        }
        let (recorder, replayer) = match &config.recording {
            None => (None, None),
            Some(crate::har::Recording::Record(path)) => {
                (Some(crate::har::Recorder::new(path.clone())), None)
            }
            Some(crate::har::Recording::Replay { path, misses }) => (
                None,
                Some(crate::har::Replayer::open(path, *misses).map_err(NetError::Replay)?),
            ),
        };
        Ok(Self {
            transport,
            plain: Default::default(),
            tls: Default::default(),
            protocols: Default::default(),
            ws_opening: Default::default(),
            config,
            cookies,
            signer,
            recorder,
            replayer,
            download_dir: std::sync::Mutex::new(None),
        })
    }

    /// Where navigations' downloads are saved from now on; none keeps them
    /// in memory, within the response limit.
    pub fn set_download_dir(&self, dir: Option<std::path::PathBuf>) {
        *self.download_dir.lock().unwrap_or_else(|e| e.into_inner()) = dir;
    }

    pub fn download_dir(&self) -> Option<std::path::PathBuf> {
        self.download_dir
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Only one handshake at a time to the same host and port. The
    /// lock is released at OPEN or failure, not when the socket closes.
    pub(crate) fn socket_handshake(&self, host: &str, port: u16) -> Arc<tokio::sync::Mutex<()>> {
        let mut locks = self.ws_opening.lock().unwrap_or_else(|e| e.into_inner());
        if locks.len() >= 64 {
            locks.retain(|_, value| value.strong_count() > 0);
        }
        let slot = locks.entry((host.to_owned(), port)).or_default();
        if let Some(lock) = slot.upgrade() {
            return lock;
        }
        let lock = Arc::new(tokio::sync::Mutex::new(()));
        *slot = Arc::downgrade(&lock);
        lock
    }

    pub(crate) fn websocket_http1(&self) -> Result<Connector, NetError> {
        Ok(self.tls()?.websocket_h1.clone())
    }

    pub(crate) fn connector(&self) -> Result<Connector, NetError> {
        Ok(self.tls()?.connector.clone())
    }

    pub fn config(&self) -> &NetConfig {
        &self.config
    }

    pub fn cookies(&self) -> &CookieJar {
        &self.cookies
    }

    /// Whether answers come from a recording.
    pub fn is_replaying(&self) -> bool {
        self.replayer.is_some()
    }

    /// The next place in the recording, for a request about to be made:
    /// its entries go there ([`RequestOptions::place`]) whenever it is
    /// sent and answered, so that the recording keeps the order requests
    /// were made in. `None` when not recording.
    pub fn reserve_place(&self) -> Option<crate::har::Place> {
        self.recorder.as_ref().map(crate::har::Recorder::reserve)
    }

    /// Writes the traffic recorded so far; `None` when not recording.
    pub fn save_recording(&self) -> std::io::Result<Option<usize>> {
        match &self.recorder {
            Some(recorder) => recorder.save(&self.config.user_agent).map(Some),
            None => Ok(None),
        }
    }

    pub async fn get(&self, url: &Url) -> Result<Response, NetError> {
        self.request(Method::GET, url, RequestOptions::default())
            .await
    }

    /// Sends a request, following redirects per the Fetch specification
    /// (303 and 301/302-after-POST switch to GET and drop the body).
    pub async fn request(
        &self,
        method: Method,
        url: &Url,
        options: RequestOptions,
    ) -> Result<Response, NetError> {
        self.request_with_events(method, url, options, None).await
    }

    pub async fn request_with_events(
        &self,
        method: Method,
        url: &Url,
        mut options: RequestOptions,
        observer: Option<&StreamObserver<'_>>,
    ) -> Result<Response, NetError> {
        let mut method = method;
        let mut url = url.clone();
        let mut body = options.body.clone();
        let mut chain = Vec::new();
        // Taken here, before the first await, when the caller did not take
        // it: on the caller's thread when it blocks on the request.
        let place = options.place.or_else(|| self.reserve_place());

        for number in 0..=self.config.max_redirects {
            if !matches!(url.scheme(), "http" | "https") {
                return Err(NetError::UnsupportedScheme(url.scheme().to_string()));
            }
            let entry = place.map(|place| (place, number));
            let observation = options
                .inspection
                .as_ref()
                .or(self.config.inspection.as_ref())
                .map(|log| (log, Instant::now(), std::time::SystemTime::now()));
            let result = self
                .send_once(&method, &url, &options, body.clone(), entry, observer)
                .await;
            if let Some((log, started, wall_time)) = observation {
                let response = result
                    .as_ref()
                    .map(|hop| ResponseObservation {
                        status: hop.status,
                        headers: hop.headers.clone(),
                        body: (hop.body.len() <= 4 * 1024 * 1024).then(|| hop.body.clone()),
                        decoded_len: hop.body.len(),
                        encoded_len: hop.encoded_len,
                        header_len: hop.header_len,
                        received: hop.received,
                        address: hop.address,
                        protocol: hop.protocol,
                    })
                    .map_err(NetError::inspector_error);
                let mut request_headers = options.headers.clone();
                request_headers.remove("authorization");
                request_headers.remove("proxy-authorization");
                request_headers.remove("cookie");
                log.push(Observation {
                    method: method.clone(),
                    url: url.clone(),
                    destination: options.destination,
                    request_headers,
                    post_data: body.as_ref().filter(|b| b.len() <= 1024 * 1024).cloned(),
                    started,
                    finished: Instant::now(),
                    wall_time,
                    response,
                    hop: number,
                });
            }
            let hop = match result {
                Err(NetError::Unrecorded(mut unrecorded)) => {
                    unrecorded.redirect_chain = chain;
                    return Err(NetError::Unrecorded(unrecorded));
                }
                hop => hop?,
            };

            if options.follow_redirects
                && is_redirect(hop.status)
                && let Some(location) = hop
                    .headers
                    .get(LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|loc| url.join(loc).ok())
            {
                if options
                    .reject_redirect
                    .is_some_and(|blocked| blocked(&location))
                {
                    return Err(NetError::MixedContent);
                }
                let switch_to_get = hop.status == StatusCode::SEE_OTHER
                    && method != Method::GET
                    && method != Method::HEAD
                    || (hop.status == StatusCode::MOVED_PERMANENTLY
                        || hop.status == StatusCode::FOUND)
                        && method == Method::POST;
                if switch_to_get {
                    method = Method::GET;
                    body = None;
                }
                if location.origin() != url.origin() {
                    // Credentials belong to the challenged origin, including
                    // its port. A later hop back must not restore them.
                    options.headers.remove(http::header::AUTHORIZATION);
                    options.headers.remove(http::header::COOKIE);
                }
                chain.push(url);
                url = location;
                continue;
            }

            return Ok(Response {
                url,
                status: hop.status,
                status_text: hop.status_text,
                wire_headers: hop.wire_headers,
                headers: hop.headers,
                body: hop.body,
                redirect_chain: chain,
                saved: hop.saved,
            });
        }
        Err(NetError::TooManyRedirects(self.config.max_redirects))
    }

    /// Sends one hop: `body` for `options.body` once a redirect changed it,
    /// recorded as hop `entry.1` of the request at place `entry.0`.
    async fn send_once(
        &self,
        method: &Method,
        url: &Url,
        options: &RequestOptions,
        body: Option<Bytes>,
        entry: Option<(crate::har::Place, usize)>,
        observer: Option<&StreamObserver<'_>>,
    ) -> Result<Hop, NetError> {
        if options
            .inspection
            .as_ref()
            .or(self.config.inspection.as_ref())
            .is_some_and(NetworkLog::offline)
        {
            return Err(NetError::Offline);
        }
        let credentials = options.credentials;
        // Literal addresses and local names, through a proxy too: a proxy
        // on this machine would otherwise reach its services. (Through a
        // proxy, other names are resolved there, out of the check's reach.)
        policy::check_host(url, self.config.allow_private_network)
            .map_err(NetError::PrivateAddress)?;
        let uri: Uri = url
            .as_str()
            .parse()
            .map_err(|e| NetError::InvalidUrl(format!("{url}: {e}")))?;

        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, header_value(&self.config.user_agent)?);
        headers.insert(ACCEPT, HeaderValue::from_static(DEFAULT_ACCEPT));
        headers.insert(ACCEPT_LANGUAGE, header_value(&self.config.accept_language)?);
        headers.insert(
            ACCEPT_ENCODING,
            HeaderValue::from_static(DEFAULT_ACCEPT_ENCODING),
        );
        for (name, value) in &options.headers {
            headers.insert(name.clone(), value.clone());
        }
        if credentials && let Some(cookie) = self.cookies.request_header(url) {
            headers.insert(COOKIE, header_value(&cookie)?);
        }
        if let Some(signer) = &self.signer
            && let Some(host) = url.host_str()
            && signer.applies_to(host)
        {
            let authority = uri
                .authority()
                .map(|a| a.as_str().to_string())
                .unwrap_or_else(|| host.to_string());
            let path = url.path();
            let signed = signer.sign(method.as_str(), &authority, path)?;
            headers.insert(
                HeaderName::from_static("signature-agent"),
                header_value(&signed.signature_agent)?,
            );
            headers.insert(
                HeaderName::from_static("signature-input"),
                header_value(&signed.signature_input)?,
            );
            headers.insert(
                HeaderName::from_static("signature"),
                header_value(&signed.signature)?,
            );
        }
        // hyper sets Host from the URI; never let callers inject a stale one.
        headers.remove(HOST);

        if let Some(replayer) = &self.replayer {
            let request_body = body.clone().unwrap_or_default();
            let mime = headers
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            match replayer.answer(method, url, mime, &request_body) {
                Some(Ok(answer)) => {
                    if credentials {
                        self.cookies.store_response(url, &answer.headers);
                    }
                    return Ok(Hop {
                        address: None,
                        protocol: "",
                        encoded_len: answer.body.len(),
                        header_len: 0,
                        received: Instant::now(),
                        status: answer.status,
                        status_text: answer
                            .status
                            .canonical_reason()
                            .unwrap_or_default()
                            .to_string(),
                        wire_headers: None,
                        headers: answer.headers,
                        body: answer.body,
                        saved: None,
                    });
                }
                Some(Err(reason)) => return Err(NetError::Replay(reason)),
                None if replayer.misses == crate::har::Misses::Fail => {
                    return Err(NetError::Replay(format!(
                        "no recorded answer for {method} {url}"
                    )));
                }
                None if options.replay_only => {
                    return Err(NetError::Unrecorded(Box::new(Unrecorded {
                        method: method.clone(),
                        url: url.clone(),
                        body,
                        redirect_chain: Vec::new(),
                    })));
                }
                None => {}
            }
        }
        // The entry goes to its request's place in the recording, however
        // late it comes: a replay asks in that order.
        let recording = self.recorder.as_ref().and(entry).map(|entry| {
            (
                entry,
                headers.clone(),
                body.clone().unwrap_or_default(),
                crate::har::now_ms(),
            )
        });
        let build = |uri: Uri, headers: HeaderMap, body: Option<Bytes>| {
            let mut request = Request::builder().method(method.clone()).uri(uri);
            if let Some(h) = request.headers_mut() {
                *h = headers;
            }
            request
                .body(Full::new(body.unwrap_or_default()))
                .map(|mut request| {
                    if !options.header_spellings.is_empty() {
                        hyper::ext::preserve_request_header_names(
                            &mut request,
                            &options.header_spellings,
                        );
                    }
                    request
                })
        };
        let timeout = self.config.timeout;
        let started = Instant::now();
        let response = if url.scheme() == "http" {
            let plain = self.plain.get_or_init(|| {
                Client::builder(TokioExecutor::new())
                    .http1_title_case_headers(true)
                    .pool_timer(TokioTimer::new())
                    .pool_idle_timeout(CONNECTION_IDLE)
                    .build(self.transport.clone())
            });
            // Only fetch-like destinations can need a replay for HTTP 421.
            let retry = matches!(options.destination, "Fetch" | "XHR")
                .then(|| (uri.clone(), headers.clone(), body.clone()));
            let response = tokio::time::timeout(timeout, plain.request(build(uri, headers, body)?))
                .await
                .map_err(|_| NetError::Timeout(timeout))??;
            if response.status() == StatusCode::MISDIRECTED_REQUEST
                && let Some((uri, headers, body)) = retry
            {
                drop(response);
                let dedicated = Client::builder(TokioExecutor::new())
                    .http1_title_case_headers(true)
                    .pool_max_idle_per_host(0)
                    .build(self.transport.clone());
                let rest = timeout.saturating_sub(started.elapsed());
                tokio::time::timeout(rest, dedicated.request(build(uri, headers, body)?))
                    .await
                    .map_err(|_| NetError::Timeout(timeout))??
            } else {
                response
            }
        } else {
            let tls = self.tls()?;
            let authority = uri
                .authority()
                .map(|a| a.as_str().to_string())
                .unwrap_or_default();
            let stalled = self.protocols.lock().stalled.contains(&authority);
            let idempotent = matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS);
            let response = if stalled {
                tokio::time::timeout(
                    timeout,
                    tls.h1
                        .request(build(uri.clone(), headers.clone(), body.clone())?),
                )
                .await
                .map_err(|_| NetError::Timeout(timeout))??
            } else {
                let number = self.protocols.sent(&authority);
                // Whether the host speaks HTTP/2 is known only once a
                // connection is up, so a request to a host not met before is
                // watched too.
                let response = if idempotent && timeout > HTTP2_STALL {
                    let first =
                        tls.inner
                            .request(build(uri.clone(), headers.clone(), body.clone())?);
                    match self
                        .protocols
                        .wait_h2(&authority, number, first, HTTP2_STALL, timeout)
                        .await
                    {
                        H2Wait::Done(response) => response?,
                        H2Wait::TimedOut => return Err(NetError::Timeout(timeout)),
                        H2Wait::Resend => {
                            // Ask again on a connection of its own.
                            let rest = timeout.saturating_sub(started.elapsed());
                            tokio::time::timeout(
                                rest,
                                tls.h1
                                    .request(build(uri.clone(), headers.clone(), body.clone())?),
                            )
                            .await
                            .map_err(|_| NetError::Timeout(timeout))??
                        }
                    }
                } else {
                    tokio::time::timeout(
                        timeout,
                        tls.inner
                            .request(build(uri.clone(), headers.clone(), body.clone())?),
                    )
                    .await
                    .map_err(|_| NetError::Timeout(timeout))??
                };
                if response.version() == http::Version::HTTP_2 {
                    self.protocols.answered_h2(&authority, number);
                }
                response
            };
            // A misdirected Fetch can be retried exactly once over a fresh
            // connection. This transport has a fully replayable Bytes body.
            // The retry shares the original deadline and the filtered connector.
            if response.status() == StatusCode::MISDIRECTED_REQUEST
                && matches!(options.destination, "Fetch" | "XHR")
            {
                drop(response);
                let transport = if stalled {
                    tls.websocket_h1.clone()
                } else {
                    tls.connector.clone()
                };
                let dedicated: Client<Connector, Full<Bytes>> =
                    Client::builder(TokioExecutor::new())
                        .http1_title_case_headers(true)
                        .pool_max_idle_per_host(0)
                        .build(transport);
                let rest = timeout.saturating_sub(started.elapsed());
                tokio::time::timeout(rest, dedicated.request(build(uri, headers, body)?))
                    .await
                    .map_err(|_| NetError::Timeout(timeout))??
            } else {
                response
            }
        };
        let address = response
            .extensions()
            .get::<hyper_util::client::legacy::connect::HttpInfo>()
            .map(|info| info.remote_addr());
        let protocol = match response.version() {
            http::Version::HTTP_2 => "h2",
            http::Version::HTTP_10 => "http/1.0",
            _ => "http/1.1",
        };
        let received = Instant::now();
        let (parts, incoming) = response.into_parts();
        let status_text = if parts.version == http::Version::HTTP_2 {
            String::new()
        } else if let Some(reason) = parts.extensions.get::<hyper::ext::ReasonPhrase>() {
            reason.as_bytes().iter().copied().map(char::from).collect()
        } else {
            parts
                .status
                .canonical_reason()
                .unwrap_or_default()
                .to_string()
        };
        // HTTP/1 framing includes the status line and final empty line.
        // Hyper exposes normalized field values, so this is an estimate.
        // Compressed HTTP/2 field block lengths are not exposed.
        let header_len = if (options.inspection.is_some() || self.config.inspection.is_some())
            && matches!(
                parts.version,
                http::Version::HTTP_10 | http::Version::HTTP_11
            ) {
            8 + 1
                + 3
                + 1
                + parts.status.canonical_reason().unwrap_or("").len()
                + 4
                + parts
                    .headers
                    .iter()
                    .map(|(k, v)| k.as_str().len() + 2 + v.as_bytes().len() + 2)
                    .sum::<usize>()
        } else {
            0
        };
        if credentials {
            self.cookies.store_response(url, &parts.headers);
        }

        // A navigation answered with a file: saved as it arrives, not
        // read. (Not while recording, which keeps every body; nor when the
        // bytes on the wire are not the file's.)
        if let Some(download) = &options.download
            && self.recorder.is_none()
            && let Some(dir) = self.download_dir()
            && crate::download::is_download(parts.status, &parts.headers, download.asked.as_deref())
            && parts
                .headers
                .get(CONTENT_ENCODING)
                .is_none_or(|v| v.as_bytes().eq_ignore_ascii_case(b"identity"))
        {
            let name = crate::download::download_name(
                url,
                &parts.headers,
                download.asked.as_deref().unwrap_or(""),
            );
            let total = parts
                .headers
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<u64>().ok());
            let saved = crate::download::save(
                &dir,
                &name,
                total,
                incoming,
                self.config.max_download_bytes,
                timeout,
            )
            .await
            .map_err(|e| NetError::Download(format!("{}: {e}", dir.display())))?;
            return Ok(Hop {
                address,
                protocol,
                encoded_len: 0,
                header_len,
                received,
                status: parts.status,
                status_text,
                wire_headers: None,
                headers: parts.headers,
                body: Bytes::new(),
                saved: Some(saved),
            });
        }

        // A body that would exceed the limit is dropped as soon as that is
        // known, by the declared length or as it arrives.
        let limit = self.config.max_response_bytes;
        if let Some(declared) = parts
            .headers
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<usize>().ok())
            && declared > limit
        {
            return Err(NetError::TooLarge(limit));
        }
        // Stream successful identity GETs with no declared length,
        // including slowly arriving chunked responses. Cacheable results
        // and compressed bodies still require the complete representation.
        let observer = observer.filter(|_| {
            let h = &parts.headers;
            let event = h
                .get(http::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| {
                    v.split(';')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .eq_ignore_ascii_case("text/event-stream")
                });
            let may_cache = h.contains_key(http::header::ETAG)
                || h.contains_key(http::header::LAST_MODIFIED)
                || h.contains_key(http::header::EXPIRES)
                || h.get_all(http::header::CACHE_CONTROL).iter().any(|v| {
                    v.to_str()
                        .is_ok_and(|v| v.to_ascii_lowercase().contains("max-age"))
                });
            parts.status == StatusCode::OK
                && method == Method::GET
                && !h.contains_key(CONTENT_ENCODING)
                && (event || !h.contains_key(CONTENT_LENGTH) && !may_cache)
        });
        if let Some(notify) = observer {
            notify(url, &status_text, &parts.headers, None);
        }
        let progress = |data: &[u8]| {
            if let Some(notify) = observer {
                notify(url, &status_text, &parts.headers, Some(data));
            }
        };
        let limit = if observer.is_some() {
            limit.min(self.config.max_decoded_bytes)
        } else {
            limit
        };
        let raw = tokio::time::timeout(timeout, read_body_limited(incoming, limit, &progress))
            .await
            .map_err(|_| NetError::Timeout(timeout))??;
        let encoded_len = raw.len();
        let decoded = decode_body(&parts.headers, raw, self.config.max_decoded_bytes).map_err(
            |e| match e {
                crate::decode::DecodeError::TooLarge(limit) => NetError::TooLarge(limit),
                crate::decode::DecodeError::Failed(message) => NetError::Decode(message),
            },
        )?;

        let mut headers = parts.headers;
        let wire_headers = headers
            .contains_key(CONTENT_ENCODING)
            .then(|| headers.clone());
        // Preserve the length supplied for an identity representation.
        // A transformed payload can no longer use the encoded length.
        if let Some(coding) = headers.remove(CONTENT_ENCODING)
            && !coding.as_bytes().eq_ignore_ascii_case(b"identity")
        {
            headers.remove(CONTENT_LENGTH);
        }
        if let (
            Some(recorder),
            Some(((place, number), request_headers, request_body, started_ms)),
        ) = (&self.recorder, recording)
        {
            recorder.record(
                place,
                number,
                crate::har::Exchange {
                    method,
                    url,
                    request_headers: &request_headers,
                    request_body: &request_body,
                    status: parts.status,
                    response_headers: &headers,
                    response_body: &decoded,
                    started_ms,
                    took_ms: crate::har::now_ms().saturating_sub(started_ms),
                },
            );
        }
        Ok(Hop {
            address,
            protocol,
            encoded_len,
            header_len,
            received,
            status: parts.status,
            status_text,
            wire_headers,
            headers,
            body: decoded,
            saved: None,
        })
    }
}

/// Reads a body up to `limit` bytes; past it the connection is dropped.
async fn read_body_limited(
    mut body: hyper::body::Incoming,
    limit: usize,
    progress: &(dyn Fn(&[u8]) + Sync),
) -> Result<Bytes, NetError> {
    let mut out = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame?;
        if let Ok(data) = frame.into_data() {
            if out.len() + data.len() > limit {
                return Err(NetError::TooLarge(limit));
            }
            if !data.is_empty() {
                progress(&data);
            }
            out.extend_from_slice(&data);
        }
    }
    Ok(Bytes::from(out))
}

fn header_value(s: &str) -> Result<HeaderValue, NetError> {
    HeaderValue::from_str(s)
        .map_err(|e| NetError::InvalidUrl(format!("invalid header value `{s}`: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_helpers_parse_content_type() {
        let mut headers = HeaderMap::new();
        headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("Text/HTML; charset=\"ISO-8859-1\""),
        );
        let r = Response {
            url: Url::parse("https://example.com/").unwrap(),
            status: StatusCode::OK,
            status_text: "OK".into(),
            wire_headers: None,
            headers,
            body: Bytes::new(),
            redirect_chain: vec![],
            saved: None,
        };
        assert_eq!(r.mime_essence().as_deref(), Some("text/html"));
        assert_eq!(r.charset().as_deref(), Some("iso-8859-1"));
        assert!(r.is_html());
        assert!(!r.is_cloudflare_challenge());
    }

    #[test]
    fn client_builds_with_default_config() {
        let client = NetClient::new(NetConfig::default()).unwrap();
        assert!(client.cookies().is_empty());
        assert_eq!(client.config().user_agent, DEFAULT_USER_AGENT);
    }

    #[tokio::test]
    async fn plain_requests_reuse_the_connection_without_initializing_tls() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!(
            "http://localhost:{}/",
            listener.local_addr().unwrap().port()
        ))
        .unwrap();
        let blocked = NetClient::new(NetConfig::default()).unwrap();
        assert!(blocked.get(&url).await.is_err());
        assert!(blocked.plain.get().is_none());

        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            for _ in 0..2 {
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(stream.read_u8().await.unwrap());
                }
                stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                    .await
                    .unwrap();
            }
        });
        let client = NetClient::new(NetConfig {
            allow_private_network: true,
            timeout: Duration::from_secs(3),
            ..NetConfig::default()
        })
        .unwrap();
        for _ in 0..2 {
            assert_eq!(client.get(&url).await.unwrap().body, "ok");
        }
        server.await.unwrap();
        assert!(client.tls.get().is_none());
    }

    const STALL: Duration = Duration::from_millis(40);
    const BUDGET: Duration = Duration::from_secs(5);

    async fn answered_after(delay: Duration) -> &'static str {
        tokio::time::sleep(delay).await;
        "answer"
    }

    fn waiting(protocols: &Protocols, host: &str) -> usize {
        protocols
            .lock()
            .traffic
            .get(host)
            .map_or(0, |traffic| traffic.waiting)
    }

    #[tokio::test]
    async fn a_slow_request_waiting_alone_is_not_sent_again() {
        let protocols = Protocols::default();
        let number = protocols.sent("host");
        let slow = answered_after(STALL * 5);
        assert_eq!(
            protocols.wait_h2("host", number, slow, STALL, BUDGET).await,
            H2Wait::Done("answer")
        );
        assert!(!protocols.is_stalled("host"));
        assert_eq!(waiting(&protocols, "host"), 0);
        // Nor are two slow requests to different hosts, nor one whose host
        // answered an earlier request before this one was sent.
        let earlier = protocols.sent("b");
        protocols.answered_h2("b", earlier);
        tokio::time::sleep(Duration::from_millis(5)).await;
        let (a, b) = tokio::join!(
            protocols.wait_h2(
                "a",
                protocols.sent("a"),
                answered_after(STALL * 3),
                STALL,
                BUDGET
            ),
            protocols.wait_h2(
                "b",
                protocols.sent("b"),
                answered_after(STALL * 3),
                STALL,
                BUDGET
            ),
        );
        assert_eq!((a, b), (H2Wait::Done("answer"), H2Wait::Done("answer")));
        assert!(!protocols.is_stalled("a") && !protocols.is_stalled("b"));
    }

    #[tokio::test]
    async fn the_one_left_of_two_sent_at_once_is_sent_again() {
        // Two requests sent at once to a host not met before go out as two
        // streams of one connection; the host answers one and leaves the
        // other.
        let protocols = Protocols::default();
        let first = protocols.sent("host");
        let second = protocols.sent("host");
        let (answered, left) = tokio::join!(
            async {
                let out = protocols
                    .wait_h2("host", first, answered_after(STALL / 2), STALL, BUDGET)
                    .await;
                protocols.answered_h2("host", first);
                out
            },
            protocols.wait_h2(
                "host",
                second,
                std::future::pending::<&str>(),
                STALL,
                BUDGET
            ),
        );
        assert_eq!(answered, H2Wait::Done("answer"));
        assert_eq!(left, H2Wait::Resend);
        assert!(protocols.is_stalled("host"));
    }

    #[tokio::test]
    async fn slow_requests_to_a_host_not_known_to_speak_http2_are_left_alone() {
        // Two long waits at once are evidence only on a host known to
        // speak HTTP/2: on others they are slow requests, not a stall.
        let protocols = Protocols::default();
        let a = protocols.sent("host");
        let b = protocols.sent("host");
        let (a, b) = tokio::join!(
            protocols.wait_h2("host", a, answered_after(STALL * 3), STALL, BUDGET),
            protocols.wait_h2("host", b, answered_after(STALL * 3), STALL, BUDGET),
        );
        assert_eq!((a, b), (H2Wait::Done("answer"), H2Wait::Done("answer")));
        assert!(!protocols.is_stalled("host"));
    }

    #[tokio::test]
    async fn requests_stuck_at_once_on_a_host_are_sent_again() {
        let protocols = Protocols::default();
        // The host has answered over HTTP/2 before.
        let earlier = protocols.sent("host");
        protocols.answered_h2("host", earlier);
        let stuck = || std::future::pending::<&str>();
        let later = async {
            tokio::time::sleep(STALL * 2).await;
            let number = protocols.sent("host");
            protocols
                .wait_h2("host", number, stuck(), STALL, BUDGET)
                .await
        };
        let first = protocols.sent("host");
        let (first, second) = tokio::join!(
            protocols.wait_h2("host", first, stuck(), STALL, BUDGET),
            later
        );
        assert_eq!((first, second), (H2Wait::Resend, H2Wait::Resend));
        assert!(protocols.is_stalled("host"));
        assert_eq!(waiting(&protocols, "host"), 0);
        // Once a host stalls, a request that waits long goes again at once.
        let number = protocols.sent("host");
        assert_eq!(
            protocols
                .wait_h2("host", number, stuck(), STALL, BUDGET)
                .await,
            H2Wait::Resend
        );
    }

    #[tokio::test]
    async fn a_request_skipped_while_later_ones_are_answered_is_sent_again() {
        let protocols = Protocols::default();
        let stuck = protocols.sent("host");
        let (outcome, ()) = tokio::join!(
            protocols.wait_h2("host", stuck, std::future::pending::<&str>(), STALL, BUDGET),
            async {
                // A request sent later is answered while the first waits,
                // before and after the first has waited long.
                tokio::time::sleep(STALL / 2).await;
                let later = protocols.sent("host");
                protocols.answered_h2("host", later);
            },
        );
        assert_eq!(outcome, H2Wait::Resend);
        assert!(protocols.is_stalled("host"));

        let protocols = Protocols::default();
        let stuck = protocols.sent("host");
        let (outcome, ()) = tokio::join!(
            protocols.wait_h2("host", stuck, std::future::pending::<&str>(), STALL, BUDGET),
            async {
                tokio::time::sleep(STALL * 3).await;
                let later = protocols.sent("host");
                protocols.answered_h2("host", later);
            },
        );
        assert_eq!(outcome, H2Wait::Resend);
    }

    #[tokio::test]
    async fn a_request_waiting_alone_times_out() {
        let protocols = Protocols::default();
        let number = protocols.sent("host");
        let stuck = std::future::pending::<&str>();
        assert_eq!(
            protocols
                .wait_h2("host", number, stuck, STALL, STALL * 3)
                .await,
            H2Wait::TimedOut
        );
        assert!(!protocols.is_stalled("host"));
    }
}
