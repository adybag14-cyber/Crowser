//! Loopback-first HTTP frontend, browser protocol upgrades and session routing.
use crate::{
    job::{self, Job},
    net::Session,
    tools::{Settings, Tools},
    worker::Pool,
};
use anyhow::{Context, Result, anyhow, ensure};
use clap::Parser;
use serde_json::{Value as V, json};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tungstenite::{WebSocket, handshake::derive_accept_key, protocol::Role};

#[derive(Clone, Parser)]
#[command(about = "Crowser HTTP jobs and browser automation")]
pub struct Options {
    #[arg(long, alias = "remote-debugging-address", default_value = "127.0.0.1")]
    host: IpAddr,
    #[arg(long, alias = "remote-debugging-port", default_value_t = 9222)]
    port: u16,
    #[arg(long)]
    token: Option<String>,
    #[arg(long)]
    token_file: Option<String>,
    #[arg(long, short = 'j', default_value_t = 4)]
    pub workers: usize,
    #[arg(long)]
    pub in_flight: Option<usize>,
    #[arg(long, default_value_t = 64)]
    pub queue: usize,
    #[arg(long, alias = "max-clients", default_value_t = 256)]
    connections: usize,
    #[arg(long, default_value_t = 200)]
    pub max_pages: usize,
    #[arg(long, default_value_t = 1024)]
    pub memory_mb: usize,
    #[arg(long, default_value_t = 1048576)]
    max_body: usize,
    #[arg(long, default_value_t = 33554432)]
    pub max_output: usize,
    #[arg(long, alias = "timeout-ms", default_value_t = 30000)]
    pub timeout: u64,
    #[arg(long, default_value_t = 10000)]
    io_timeout: u64,
    #[arg(long, conflicts_with = "warm_workers")]
    pub cold_workers: bool,
    #[arg(long)]
    warm_workers: bool,
    #[arg(long)]
    pub cdp: bool,
    #[arg(long)]
    pub webdriver: bool,
    #[arg(long)]
    pub mcp: bool,
    #[arg(long)]
    pub allow_local_files: bool,
    #[arg(long, alias = "no-startup-window")]
    pub no_first_page: bool,
    #[arg(long, default_value_t = 16)]
    pub max_sessions: usize,
    #[arg(long, default_value = "")]
    url_base: String,
    #[arg(long)]
    pub user_agent: Option<String>,
    #[arg(long)]
    pub lang: Option<String>,
    #[arg(long)]
    pub proxy_server: Option<String>,
    #[command(flatten)]
    pub tools: Settings,
    #[arg(long)]
    pub user_data_dir: Option<std::path::PathBuf>,
    pub start_url: Option<String>,
}
impl Options {
    pub fn private(&self) -> bool {
        self.tools.allow_private_networks || (!self.mcp && self.token.is_none())
    }
}
type Operation = Box<dyn FnOnce(&mut Tools) -> V + Send>;
type CommandQueue = mpsc::SyncSender<(Operation, mpsc::Sender<V>)>;
#[derive(Clone)]
pub struct Actor(Arc<CommandQueue>);
impl Actor {
    fn submit(
        &self,
        f: impl FnOnce(&mut Tools) -> V + Send + 'static,
    ) -> Result<mpsc::Receiver<V>> {
        let (tx, rx) = mpsc::channel();
        self.0
            .try_send((Box::new(f), tx))
            .map_err(|_| anyhow!("busy: session unavailable"))?;
        Ok(rx)
    }
    pub fn call(&self, f: impl FnOnce(&mut Tools) -> V + Send + 'static) -> Result<V> {
        self.submit(f)?
            .recv_timeout(Duration::from_secs(90))
            .context("timeout: session command")
    }
}
pub struct State {
    pub opts: Options,
    pub cdp_targets: crate::cdp::Targets,
    pub cdp_hub: crate::cdp::Hub,
    pub address: SocketAddr,
    pool: Pool,
    jars: Mutex<HashMap<String, Arc<Mutex<Session>>>>,
    actors: Mutex<HashMap<String, (Instant, Actor)>>,
    requests: AtomicUsize,
    connections: AtomicUsize,
}
impl State {
    pub(crate) fn can_accept_session(&self) -> bool {
        let sessions = self.actors.lock().unwrap();
        sessions
            .values()
            .filter(|(time, _)| time.elapsed() < Duration::from_secs(900))
            .count()
            < self.opts.max_sessions
    }
    pub fn session(&self, id: &str) -> Result<Actor> {
        let mut sessions = self.actors.lock().unwrap();
        let (last, actor) = sessions.get_mut(id).context("not_found: unknown session")?;
        *last = Instant::now();
        Ok(actor.clone())
    }
    pub fn remove(&self, id: &str) {
        self.actors.lock().unwrap().remove(id);
    }
    pub fn new_session(&self, prefix: &str) -> Result<(String, Actor)> {
        let mut sessions = self.actors.lock().unwrap();
        sessions.retain(|_, (time, _)| time.elapsed() < Duration::from_secs(900));
        ensure!(
            sessions.len() < self.opts.max_sessions,
            "busy: too many sessions"
        );
        let mut settings = self.opts.tools.clone();
        settings.allow_private_networks = self.opts.private();
        let files = self.opts.allow_local_files;
        #[cfg(target_os = "linux")]
        let driver = prefix == "wd-";
        let (tx, rx) = mpsc::sync_channel::<(Operation, mpsc::Sender<V>)>(16);
        let tx = Arc::new(tx);
        #[cfg(target_os = "linux")]
        let weak = Arc::downgrade(&tx);
        std::thread::Builder::new()
            .stack_size(crate::STACK)
            .spawn(move || {
                let Ok(mut tools) = Tools::new(settings) else {
                    return;
                };
                tools.browser.contexts.get_mut("").unwrap().files = files;
                #[cfg(target_os = "linux")]
                let mut desktop = if driver {
                    // Only the browser thread may follow an accessibility
                    // request into the live page. A weak sender lets closed
                    // WebDriver sessions shut the bus down immediately.
                    crate::accessibility::Desktop::start(Box::new(move |request| {
                        let Some(channel) = weak.upgrade() else {
                            return false;
                        };
                        let expires = Instant::now() + Duration::from_secs(2);
                        let Ok(reply) = Actor(channel).submit(move |tools| {
                            V::Bool(Instant::now() < expires && request.apply(&mut tools.browser))
                        }) else {
                            return false;
                        };
                        matches!(
                            reply.recv_timeout(Duration::from_secs(3)),
                            Ok(V::Bool(true))
                        )
                    }))
                } else {
                    None
                };
                while let Ok((op, reply)) = rx.recv_timeout(Duration::from_secs(900)) {
                    let _ = reply.send(op(&mut tools));
                    // With pageLoadStrategy=none the response precedes navigation.
                    // The browser stays on its owning thread and later commands queue.
                    tools.webdriver.finish_pending(&mut tools.browser);
                    #[cfg(target_os = "linux")]
                    if let Some(desktop) = &mut desktop {
                        desktop.refresh(&tools.browser);
                    }
                }
            })?;
        let actor = Actor(tx);
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|e| anyhow!("internal: {e}"))?;
        let id = if prefix == "wd-" {
            bytes[6] = (bytes[6] & 0x0f) | 0x40;
            bytes[8] = (bytes[8] & 0x3f) | 0x80;
            let hex = format!("{:032x}", u128::from_be_bytes(bytes));
            format!(
                "{}-{}-{}-{}-{}",
                &hex[..8],
                &hex[8..12],
                &hex[12..16],
                &hex[16..20],
                &hex[20..]
            )
        } else {
            format!("{prefix}{:032X}", u128::from_le_bytes(bytes))
        };
        sessions.insert(id.clone(), (Instant::now(), actor.clone()));
        Ok((id, actor))
    }
    pub fn ws(&self, path: &str) -> String {
        format!("ws://{}{path}", self.address)
    }
}
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: HashMap<String, String>,
    pub raw_query: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}
impl Request {
    pub fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .map(String::as_str)
            .unwrap_or_default()
    }
    pub fn data(&self) -> Result<V> {
        if self.body.is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_slice(&self.body).context("bad_request: invalid JSON")
    }
    fn receive(stream: &mut BufReader<TcpStream>, limit: usize) -> Result<Option<Self>> {
        let mut head = Vec::new();
        loop {
            let n = stream.by_ref().take(32769).read_until(b'\n', &mut head)?;
            if n == 0 {
                return Ok(None);
            }
            ensure!(head.len() <= 32768, "bad_request: headers too large");
            if head.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let mut fields = [httparse::EMPTY_HEADER; 100];
        let mut req = httparse::Request::new(&mut fields);
        ensure!(
            req.parse(&head)
                .context("bad_request: HTTP parse error")?
                .is_complete(),
            "bad_request: invalid HTTP request"
        );
        let target = req.path.context("bad_request: missing path")?;
        let (path, params) = target.split_once('?').unwrap_or((target, ""));
        let mut headers = HashMap::new();
        for field in req.headers.iter() {
            let k = field.name.to_ascii_lowercase();
            ensure!(
                !(matches!(k.as_str(), "transfer-encoding" | "content-length" | "host")
                    && headers.contains_key(&k)),
                "bad_request: unsupported body framing"
            );
            headers.insert(k, String::from_utf8_lossy(field.value).trim().to_string());
        }
        let len = headers
            .get("content-length")
            .map(|s| s.parse::<usize>())
            .transpose()
            .context("bad_request: invalid length")?
            .unwrap_or_default();
        ensure!(len <= limit, "too_large: request body too large");
        let chunked = headers.get("transfer-encoding");
        ensure!(
            chunked
                .is_none_or(|v| v.eq_ignore_ascii_case("chunked")
                    && !headers.contains_key("content-length")),
            "bad_request: ambiguous body framing"
        );
        if headers
            .get("expect")
            .is_some_and(|v| v.eq_ignore_ascii_case("100-continue"))
        {
            stream
                .get_mut()
                .write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
        }
        let mut body = Vec::new();
        if chunked.is_some() {
            loop {
                let mut line = String::new();
                stream.by_ref().take(1024).read_line(&mut line)?;
                ensure!(line.ends_with("\r\n"), "bad_request: invalid chunk");
                let n =
                    usize::from_str_radix(line.split(';').next().unwrap_or_default().trim(), 16)
                        .context("bad_request: invalid chunk length")?;
                ensure!(n <= limit - body.len(), "too_large: request body too large");
                let start = body.len();
                body.resize(start + n, 0);
                stream.read_exact(&mut body[start..])?;
                let mut end = [0u8; 2];
                stream.read_exact(&mut end)?;
                ensure!(end == *b"\r\n", "bad_request: invalid chunk delimiter");
                if n == 0 {
                    break;
                }
            }
        } else {
            body.resize(len, 0);
            stream.read_exact(&mut body)?;
        }
        Ok(Some(Self {
            method: req.method.unwrap_or_default().to_string(),
            path: path.into(),
            raw_query: params.to_string(),
            query: url::form_urlencoded::parse(params.as_bytes())
                .into_owned()
                .collect(),
            headers,
            body,
        }))
    }
}
struct Progress {
    token: V,
    result: mpsc::Receiver<V>,
    closed: Arc<AtomicBool>,
}

impl Drop for Progress {
    fn drop(&mut self) {
        // The flag belongs to this request alone, so disconnecting cannot
        // cancel a later call that reuses a JSON-RPC id or connection slot.
        self.closed.store(true, Ordering::Release);
    }
}

impl Progress {
    fn send(&self, stream: &mut TcpStream, close: bool, id: &str, headers: &str) -> Result<()> {
        fn event(stream: &mut TcpStream, data: &V) -> Result<()> {
            let body = format!("event: message\r\ndata: {data}\r\n\r\n");
            write!(stream, "{:x}\r\n{body}\r\n", body.len())?;
            stream.flush()?;
            Ok(())
        }
        let connection = if close { "close" } else { "keep-alive" };
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Request-Id: {id}\r\nConnection: {connection}\r\n{headers}\r\n"
        )?;
        let progress = |n: u8| json!({"jsonrpc":"2.0","method":"notifications/progress","params":{"progressToken":self.token,"progress":n,"total":2}});
        event(stream, &progress(0))?;
        let timeout = stream.read_timeout()?;
        stream.set_read_timeout(Some(Duration::from_millis(2)))?;
        let start = Instant::now();
        let reply = loop {
            match self.result.recv_timeout(Duration::from_millis(20)) {
                Ok(reply) => break reply,
                Err(mpsc::RecvTimeoutError::Disconnected) => anyhow::bail!("session stopped"),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            ensure!(
                start.elapsed() < Duration::from_secs(90),
                "timeout: session command"
            );
            match stream.peek(&mut [0; 1]) {
                Ok(0) => anyhow::bail!("client disconnected"),
                Err(e)
                    if !matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::TimedOut
                            | std::io::ErrorKind::Interrupted
                    ) =>
                {
                    return Err(e.into());
                }
                _ => {}
            }
        };
        stream.set_read_timeout(timeout)?;
        event(stream, &progress(2))?;
        event(stream, &reply)?;
        stream.write_all(b"0\r\n\r\n")?;
        Ok(())
    }
}

pub struct Response {
    progress: Option<Box<Progress>>,
    code: u16,
    mime: String,
    body: Vec<u8>,
    headers: String,
}
impl Response {
    pub fn json(code: u16, v: V) -> Self {
        Self {
            code,
            progress: None,
            mime: "application/json".into(),
            body: v.to_string().into_bytes(),
            headers: String::new(),
        }
    }
    fn error(e: anyhow::Error, id: &str) -> Self {
        let (_, status, v) = job::failure(&e, id);
        Self::json(status, v)
    }
    fn send(self, stream: &mut TcpStream, close: bool, id: &str) -> Result<()> {
        self.send_http(stream, close, id, false)
    }
    fn send_http(
        self,
        stream: &mut TcpStream,
        close: bool,
        id: &str,
        webdriver: bool,
    ) -> Result<()> {
        if let Some(progress) = self.progress {
            return progress.send(stream, close, id, &self.headers);
        }
        let status = http::StatusCode::from_u16(self.code)?;
        if self.code == 204 {
            let connection = if close { "close" } else { "keep-alive" };
            write!(
                stream,
                "HTTP/1.1 204 No Content\r\nX-Request-Id: {id}\r\nCache-Control: no-store\r\nConnection: {connection}\r\n\r\n"
            )?;
            return Ok(());
        }
        // Only WebDriver protocol replies use its required wire format.
        let (mime, cache) = if webdriver {
            ("application/json; charset=utf-8", "no-cache")
        } else {
            (self.mime.as_str(), "no-store")
        };
        let header = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nX-Request-Id: {id}\r\nCache-Control: {cache}\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: sandbox; default-src 'none'\r\nConnection: {}\r\n{}\r\n",
            self.code,
            status.canonical_reason().unwrap_or(""),
            mime,
            self.body.len(),
            if close { "close" } else { "keep-alive" },
            self.headers
        );
        // Keep the first packet complete on TCP_NODELAY connections. Handle
        // partial writes without copying an entire screenshot or PDF.
        let parts = [
            std::io::IoSlice::new(header.as_bytes()),
            std::io::IoSlice::new(&self.body),
        ];
        let n = stream.write_vectored(&parts)?;
        if n < header.len() {
            stream.write_all(&header.as_bytes()[n..])?;
        }
        stream.write_all(&self.body[n.saturating_sub(header.len())..])?;
        Ok(())
    }
}
fn api(state: &State, r: &Request, id: &str, peer: &TcpStream) -> Result<Response> {
    let o = &state.opts;
    let path = r.path.as_str();
    if o.mcp && path == "/mcp" {
        return mcp(state, r);
    }
    if o.cdp && path.starts_with("/json") {
        return crate::cdp::discovery(state, r);
    }
    if o.webdriver && (path.starts_with("/session") || path == "/status") {
        return crate::driver::request(state, r);
    }
    match path {
        "/health" => return Ok(Response::json(200, json!({"ok":true,"status":"ok"}))),
        "/ready" => {
            return Ok(Response::json(
                200,
                json!({"ready":true,"workers":o.workers}),
            ));
        }
        "/metrics" => {
            return Ok(Response {
                progress: None,
                code: 200,
                mime: "text/plain; version=0.0.4".into(),
                body: format!(
                    "{}crowser_requests_total {}\ncrowser_connections {}\n",
                    state.pool.metrics(state.requests.load(Ordering::Relaxed)),
                    state.requests.load(Ordering::Relaxed),
                    state.connections.load(Ordering::Relaxed)
                )
                .into_bytes(),
                headers: String::new(),
            });
        }
        "/" => {
            return Ok(Response::json(
                200,
                json!({"name":"Crowser","compatibility":"blood-browser","version":env!("CARGO_PKG_VERSION"),"commands":job::COMMANDS}),
            ));
        }
        "/openapi.json" => {
            let mut paths = json!({});
            for k in job::COMMANDS {
                let op = json!({"responses":{"200":{"description":"Native result or JSON envelope"},"default":{"description":"Job error"}}});
                let mut post = op.clone();
                post["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":{"type":"object","example":{"html":"<h1>Example</h1>"}}}}});
                paths[format!("/v1/{k}")] = json!({"get":op,"post":post});
            }
            return Ok(Response::json(
                200,
                json!({"openapi":"3.0.3","info":{"title":"Crowser","version":env!("CARGO_PKG_VERSION")},"paths":paths}),
            ));
        }
        _ => {}
    }
    ensure!(
        !o.mcp && !o.cdp && !o.webdriver,
        "not_found: job API is disabled"
    );
    let kind = path
        .strip_prefix("/v1/")
        .context("not_found: unknown endpoint")?;
    ensure!(
        job::COMMANDS.contains(&kind) || kind == "eval",
        "not_found: unknown command"
    );
    let mut data = match r.method.as_str() {
        "POST" => {
            if !r.header("content-type").is_empty()
                && !r.header("content-type").starts_with("application/json")
            {
                return Ok(Response::json(
                    415,
                    json!({"error":{"code":"media_type","message":"send application/json"},"request_id":id}),
                ));
            }
            r.data()?
        }
        "GET" => {
            let mut v = json!({});
            for (k, s) in &r.query {
                if k != "token" {
                    v[k] = match k.as_str() {
                        "width" | "height" | "scale" | "json" | "timings" | "timeout_ms"
                        | "delay_ms" | "advance_ms" | "settle_ms" | "spec" | "actions"
                        | "outputs" => {
                            serde_json::from_str(s).context("bad_request: invalid query value")?
                        }
                        _ => s.clone().into(),
                    }
                }
            }
            v
        }
        _ => {
            return Ok(Response::json(
                405,
                json!({"error":{"code":"method","message":"expected GET or POST"}}),
            ));
        }
    };
    ensure!(data.is_object(), "bad_request: expected object");
    if r.header("accept")
        .split(',')
        .any(|x| x.trim() == "application/json")
    {
        data["json"] = true.into()
    }
    let j = Job::parse(kind, data)?;
    let shared = if j.session.is_empty() {
        Arc::new(Mutex::new(Session::default()))
    } else {
        let mut all = state.jars.lock().unwrap();
        ensure!(
            all.len() < 256 || all.contains_key(&j.session),
            "busy: session limit reached"
        );
        all.entry(j.session.clone()).or_default().clone()
    };
    let mut s = shared
        .try_lock()
        .map_err(|_| anyhow!("session_busy: session in use"))?;
    s.private = o.private();
    let (mime, body) = state.pool.run(o, &j, &mut s, id, peer)?;
    Ok(Response {
        progress: None,
        code: 200,
        mime,
        body,
        headers: String::new(),
    })
}
fn mcp_name(header: &str, name: &str) -> bool {
    use base64::{Engine, engine::general_purpose::STANDARD};
    !name.is_empty()
        && (header == name
            || header
                .strip_prefix("=?base64?")
                .and_then(|v| v.strip_suffix("?="))
                .and_then(|encoded| STANDARD.decode(encoded).ok())
                .is_some_and(|bytes| bytes == name.as_bytes()))
}

fn accepts(header: &str, expected: &str) -> bool {
    header.split(',').any(|part| {
        let mut params = part.split(';');
        let mime = params.next().unwrap_or_default().trim();
        (mime.eq_ignore_ascii_case(expected) || mime == "*/*")
            && params.all(|v| {
                v.trim().split_once('=').is_none_or(|(k, v)| {
                    !k.trim().eq_ignore_ascii_case("q")
                        || v.trim().parse::<f32>().is_ok_and(|q| q > 0. && q <= 1.)
                })
            })
    })
}

fn mcp(state: &State, r: &Request) -> Result<Response> {
    let session = r.header("mcp-session-id");
    if r.method == "DELETE" {
        if !session.starts_with("mcp-") || state.session(session).is_err() {
            return Ok(Response::json(404, json!({})));
        }
        state.remove(session);
        let mut response = Response::json(204, V::Null);
        response.body.clear();
        return Ok(response);
    }
    if r.method != "POST" {
        return Ok(Response::json(405, json!({})));
    }
    let accept = r.header("accept");
    if !accepts(accept, "application/json") || !accepts(accept, "text/event-stream") {
        return Ok(Response::json(
            406,
            json!({"error":"Expected JSON and event streams"}),
        ));
    }
    let msg = r.data()?;
    let modern = msg["method"] == "server/discover"
        || r.header("mcp-protocol-version") == "2026-07-28"
        || msg["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"].is_string();
    if modern {
        let method = msg["method"].as_str().unwrap_or_default();
        let name = msg["params"]["name"].as_str().unwrap_or_default();
        let version = r.header("mcp-protocol-version");
        let declared = msg["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"].as_str();
        if version.is_empty()
            || declared.is_some_and(|v| v != version)
            || r.header("mcp-method") != method
            || method == "tools/call" && !mcp_name(r.header("mcp-name"), name)
        {
            return Ok(Response::json(
                400,
                json!({"jsonrpc":"2.0","id":msg["id"],"error":{"code":-32020,"message":"Header mismatch"}}),
            ));
        }
        if version != "2026-07-28" {
            return Ok(Response::json(
                400,
                json!({"jsonrpc":"2.0","id":msg["id"],"error":{"code":-32022,"message":"Unsupported protocol version","data":{"requested":version,"supported":["2026-07-28","2025-11-25"]}}}),
            ));
        }
        if method != "tools/call" {
            let mut tools = Tools::new(state.opts.tools.clone())?;
            return Ok(Response::json(200, tools.rpc(&msg).unwrap_or_default()));
        }
        let (key, actor) = if let Some(handle) = msg["params"]["arguments"]["browser"].as_str() {
            let id = format!("modern-{handle}");
            (id.clone(), state.session(&id)?)
        } else {
            state.new_session("modern-")?
        };
        let mut reply = actor.call(move |tools| tools.rpc(&msg).unwrap_or_default())?;
        if let Some(text) = reply["result"]["content"][0]["text"].as_str() {
            reply["result"]["content"][0]["text"] =
                format!("browser={}\n{text}", key.trim_start_matches("modern-")).into()
        }
        return Ok(Response::json(200, reply));
    }
    let (key, actor) = if msg["method"] == "initialize" {
        state.new_session("mcp-")?
    } else {
        ensure!(
            session.starts_with("mcp-"),
            "bad_request: MCP session required"
        );
        (session.to_owned(), state.session(session)?)
    };
    let token = &msg["params"]["_meta"]["progressToken"];
    if msg["method"] == "tools/call"
        && msg.get("id").is_some()
        && (token.is_string() || token.is_number())
    {
        let token = token.clone();
        let closed = Arc::new(AtomicBool::new(false));
        let wait = closed.clone();
        let result = actor.submit(move |tools| tools.stream_rpc(&msg, wait))?;
        let mut response = Response::json(200, V::Null);
        response.headers = format!("Mcp-Session-Id: {key}\r\n");
        response.progress = Some(Box::new(Progress {
            token,
            result,
            closed,
        }));
        return Ok(response);
    }
    let reply = actor.call(move |tools| tools.rpc(&msg).unwrap_or_default())?;
    let mut resp = Response::json(200, reply.clone());
    if reply.is_null() {
        resp.code = 202;
        resp.body.clear()
    }
    resp.headers = format!("Mcp-Session-Id: {key}\r\n");
    Ok(resp)
}
fn connection(stream: TcpStream, state: &State) -> Result<()> {
    let timeout = Some(Duration::from_millis(state.opts.io_timeout));
    stream.set_nodelay(true)?;
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    let mut buf = BufReader::new(stream);
    loop {
        let mut r = match Request::receive(&mut buf, state.opts.max_body) {
            Ok(Some(r)) => r,
            Ok(None) => break,
            Err(e) => {
                if e.is::<std::io::Error>() {
                    break;
                }
                let large = e.to_string().starts_with("too_large:");
                let mut response = Response::error(e, "0");
                if large {
                    response.code = 413
                }
                response.send(buf.get_mut(), true, "0")?;
                break;
            }
        };
        let id = (state.requests.fetch_add(1, Ordering::Relaxed) + 1).to_string();
        let close = r.header("connection").eq_ignore_ascii_case("close");
        if let Some(token) = &state.opts.token
            && r.header("authorization").strip_prefix("Bearer ") != Some(token)
            && !(state.opts.cdp && r.query.get("token") == Some(token))
        {
            Response::json(
                401,
                json!({"error":{"code":"unauthorized","message":"bearer token required"}}),
            )
            .send(buf.get_mut(), true, &id)?;
            break;
        }
        if state.opts.token.is_none() {
            let host = r.header("host").parse::<http::uri::Authority>().ok();
            if !host.is_some_and(|h| matches!(h.host(), "localhost" | "127.0.0.1" | "[::1]")) {
                Response::json(
                    403,
                    json!({"error":{"code":"blocked","message":"host denied"}}),
                )
                .send(buf.get_mut(), true, &id)?;
                break;
            }
        }
        if !r.header("origin").is_empty()
            && r.header("origin") != format!("http://{}", state.address)
        {
            Response::json(
                403,
                json!({"error":{"code":"blocked","message":"origin denied"}}),
            )
            .send(buf.get_mut(), true, &id)?;
            break;
        }
        if !state.opts.url_base.is_empty() {
            r.path = r
                .path
                .strip_prefix(&state.opts.url_base)
                .unwrap_or("/invalid")
                .into()
        }
        if r.header("upgrade").eq_ignore_ascii_case("websocket") {
            let bidi = state.opts.webdriver && r.path.starts_with("/session");
            ensure!(bidi || state.opts.cdp, "not_found: WebSocket mode disabled");
            let key = derive_accept_key(r.header("sec-websocket-key").as_bytes());
            let mut stream = buf.into_inner();
            stream.set_read_timeout(None)?;
            write!(
                stream,
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {key}\r\n\r\n"
            )?;
            let socket = WebSocket::from_raw_socket(stream, Role::Server, None);
            return if bidi {
                crate::driver::bidi(state, &r, socket)
            } else {
                crate::cdp::serve(state, &r, socket)
            };
        }
        let response =
            api(state, &r, &id, buf.get_ref()).unwrap_or_else(|e| Response::error(e, &id));
        let webdriver =
            state.opts.webdriver && (r.path.starts_with("/session") || r.path == "/status");
        response.send_http(buf.get_mut(), close, &id, webdriver)?;
        if close {
            break;
        }
    }
    Ok(())
}
pub fn serve(args: Vec<String>) -> Result<u8> {
    let mut opts = Options::parse_from(args);
    // Connection threads are short lived. A delayed purge can keep hundreds
    // of their free pages resident after a burst, even when the server is
    // idle. Apply this only to the listener process, preserving a supplied
    // allocator setting. Page workers start fresh with their own heaps.
    #[cfg(target_os = "linux")]
    if std::env::var_os("MIMALLOC_PURGE_DELAY").is_none() {
        mimalloc::option_set(mimalloc::sys::mi_option_purge_delay, 0);
    }
    if let Some(file) = &opts.token_file {
        opts.token = Some(
            std::fs::read_to_string(file)
                .context("io: reading token file")?
                .trim()
                .into(),
        )
    }
    if opts.token.is_none() {
        opts.token = std::env::var("CROWSER_TOKEN")
            .or_else(|_| std::env::var("BLOOD_BROWSER_TOKEN"))
            .ok()
    }
    ensure!(
        opts.token.as_ref().is_none_or(|v| !v.is_empty()),
        "bad_request: empty token"
    );
    ensure!(
        opts.token.is_some()
            || opts.host == std::net::Ipv4Addr::LOCALHOST
            || opts.host == std::net::Ipv6Addr::LOCALHOST,
        "bad_request: non-local listener needs a token"
    );
    ensure!(
        (1..=64).contains(&opts.workers)
            && opts.in_flight.is_none_or(|n| (1..=256).contains(&n))
            && opts.connections > 0
            && opts.timeout > 0,
        "bad_request: invalid worker limits"
    );
    if opts.mcp {
        Tools::new(opts.tools.clone())?;
    }
    let listener = TcpListener::bind((opts.host, opts.port)).context("io: binding listener")?;
    let address = listener.local_addr()?;
    let jobs = !opts.cdp && !opts.webdriver && !opts.mcp;
    if jobs {
        eprintln!(
            "{}",
            json!({"event":"listening","url":format!("http://{address}")})
        )
    } else {
        let endpoint = if opts.mcp { "/mcp" } else { "" };
        eprintln!(
            "Crowser listening on http://{address}{}{endpoint}",
            opts.url_base
        );
    }
    let stopping = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let shutdown = stopping.clone();
    ctrlc::set_handler(move || {
        shutdown.store(true, Ordering::Release);
        let _ = TcpStream::connect_timeout(&address, Duration::from_millis(500));
    })?;
    let pool = Pool::default();
    if jobs {
        pool.reserve(opts.workers)?
    }
    if opts.cdp {
        if let Some(folder) = &opts.user_data_dir {
            std::fs::create_dir_all(folder)?;
            let mut endpoint = std::fs::File::create_new(folder.join("DevToolsActivePort"))
                .context("io: use a fresh data directory")?;
            write!(endpoint, "{}\n/devtools/browser/crowser\n", address.port())?;
        }
        // A connecting client may parse each stderr chunk immediately.
        // Format first so it cannot mistake a partial IPv4 address for a URL.
        let ready = format!("DevTools listening on ws://{address}/devtools/browser/crowser\n");
        std::io::stderr().lock().write_all(ready.as_bytes())?;
    }
    let state = Arc::new(State {
        opts,
        cdp_targets: Default::default(),
        cdp_hub: Default::default(),
        address,
        pool,
        jars: Default::default(),
        actors: Default::default(),
        requests: 0.into(),
        connections: 0.into(),
    });
    for incoming in listener.incoming() {
        if stopping.load(Ordering::Acquire) {
            break;
        }
        let Ok(stream) = incoming else { continue };
        if jobs {
            state.pool.reserve(state.opts.workers)?
        }
        if state.connections.load(Ordering::Relaxed) >= state.opts.connections {
            continue;
        }
        let shared = state.clone();
        shared.connections.fetch_add(1, Ordering::Relaxed);
        if std::thread::Builder::new()
            .stack_size(if state.opts.cdp {
                crate::STACK
            } else {
                4 * 1024 * 1024
            })
            .spawn(move || {
                let _ = connection(stream, &shared);
                shared.connections.fetch_sub(1, Ordering::Relaxed);
            })
            .is_err()
        {
            state.connections.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let until = Instant::now() + Duration::from_secs(10);
    while state.pool.busy() > 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10))
    }
    // Allow the writer of a completed job to flush its last response.
    if state.connections.load(Ordering::Relaxed) > 0 {
        std::thread::sleep(Duration::from_millis(30))
    }
    Ok(0)
}

#[cfg(test)]
mod mcp_http_tests {
    use super::{accepts, mcp_name};

    #[test]
    fn response_types_match_full_media_types_and_quality_factors() {
        assert!(accepts(
            "application/json, Text/Event-Stream; charset=utf-8",
            "text/event-stream"
        ));
        assert!(!accepts(
            "application/jsonp, text/event-stream",
            "application/json"
        ));
        assert!(!accepts("application/json; q=0", "application/json"));
        assert!(accepts("application/json; q=0.5", "application/json"));
    }

    #[test]
    fn encoded_tool_names_match_the_exact_declared_name() {
        assert!(mcp_name("=?base64?dHJlZQ==?=", "tree"));
        assert!(!mcp_name("=?base64?dHJlZQ==?=", "tabs"));
        assert!(!mcp_name("=?base64?***?=", "tree"));
        assert!(!mcp_name("", ""));
    }
}
