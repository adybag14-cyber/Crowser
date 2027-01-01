//! BiDi network interception and bounded response body ownership.
use super::*;
use catpaw_engine::net::InterceptReply;
use catpaw_web::net::{NetHost, NetRequest, NetResponse};
use emulation::Scope;
use std::collections::VecDeque;
use url::Url;

const LIMIT: usize = 64 * 1024 * 1024;
const BEFORE: &str = "beforeRequestSent";
const RESPONSE: &str = "responseStarted";
const AUTH: &str = "authRequired";
type Headers = Vec<(String, String)>;

#[derive(Clone, Default)]
struct Pattern {
    scheme: Option<String>,
    host: Option<String>,
    port: Option<Option<u16>>,
    path: Option<String>,
    search: Option<String>,
}
fn literal(s: &str) -> Result<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '*' | '(' | ')' | '{' | '}' => return Err(invalid("unescaped pattern character")),
            '\\' => out.push(chars.next().ok_or_else(|| invalid("pattern escape"))?),
            _ => out.push(c),
        }
    }
    Ok(out)
}
impl Pattern {
    fn parse(v: &V) -> Result<Self> {
        match string(v, "type")? {
            "string" => {
                let u = Url::parse(&literal(string(v, "pattern")?)?)
                    .map_err(|_| invalid("url pattern"))?;
                Ok(Self {
                    scheme: Some(u.scheme().into()),
                    host: u.host_str().map(str::to_owned),
                    port: Some(u.port_or_known_default()),
                    path: Some(u.path().into()),
                    search: Some(u.query().unwrap_or("").into()),
                })
            }
            "pattern" => {
                let part = |k| optional(v, k)?.map(literal).transpose();
                let scheme = part("protocol")?
                    .map(|s| s.strip_suffix(':').unwrap_or(&s).to_ascii_lowercase());
                if let Some(s) = &scheme
                    && (!s.starts_with(|c: char| c.is_ascii_alphabetic())
                        || !s
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)))
                {
                    return Err(invalid("protocol"));
                }
                let host = part("hostname")?
                    .map(|s| {
                        if s.is_empty() || scheme.as_deref() == Some("file") {
                            return Err(invalid("hostname"));
                        }
                        url::Host::parse(&s)
                            .map(|h| h.to_string())
                            .map_err(|_| invalid("hostname"))
                    })
                    .transpose()?;
                let port = part("port")?
                    .map(|s| {
                        if !s.bytes().all(|b| b.is_ascii_digit()) {
                            return Err(invalid("port"));
                        }
                        s.parse::<u16>().map(Some).map_err(|_| invalid("port"))
                    })
                    .transpose()?;
                let path = part("pathname")?.map(|s| {
                    if s.starts_with('/') {
                        s
                    } else {
                        format!("/{s}")
                    }
                });
                let search = part("search")?.map(|s| s.strip_prefix('?').unwrap_or(&s).to_owned());
                if path.as_ref().is_some_and(|s| s.contains(['?', '#']))
                    || search.as_ref().is_some_and(|s| s.contains('#'))
                {
                    return Err(invalid("path or search"));
                }
                Ok(Self {
                    scheme,
                    host,
                    port,
                    path,
                    search,
                })
            }
            _ => Err(invalid("pattern type")),
        }
    }
    fn matches(&self, url: &Url) -> bool {
        self.scheme.as_deref().is_none_or(|s| s == url.scheme())
            && self
                .host
                .as_deref()
                .is_none_or(|s| Some(s) == url.host_str())
            && self.port.is_none_or(|n| n == url.port_or_known_default())
            && self.path.as_deref().is_none_or(|s| s == url.path())
            && self
                .search
                .as_deref()
                .is_none_or(|s| s == url.query().unwrap_or(""))
    }
}
#[derive(Clone)]
struct Rule {
    scope: Scope,
    phases: BTreeSet<String>,
    patterns: Vec<Pattern>,
}
impl Rule {
    fn matches(&self, u: &Url) -> bool {
        self.patterns.is_empty() || self.patterns.iter().any(|p| p.matches(u))
    }
}
struct Collector {
    scope: Scope,
    kinds: BTreeSet<String>,
    limit: usize,
}
struct Body {
    id: String,
    kind: &'static str,
    owners: BTreeSet<String>,
    data: Vec<u8>,
}
#[derive(Default)]
pub(super) struct Network {
    rules: BTreeMap<String, Rule>,
    collectors: BTreeMap<String, Collector>,
    bodies: VecDeque<Body>,
    pending: BTreeMap<String, Paused>,
}
struct Paused {
    navigation: Option<String>,
    tab: String,
    epoch: u64,
    index: u64,
    phase: &'static str,
    request: NetRequest,
    store_cookies: Vec<V>,
    replace_cookies: bool,
    started: u64,
    response: Option<NetResponse>,
}

// NetRequest and NetResponse represent HTTP fields as Web IDL ByteStrings.
// Convert only at the boundary between protocol UTF-8 and engine headers.
fn byte_string(value: &[u8]) -> String {
    value.iter().copied().map(char::from).collect()
}

fn engine_headers(headers: Headers) -> Headers {
    headers
        .into_iter()
        .map(|(name, value)| (name, byte_string(value.as_bytes())))
        .collect()
}

fn field(v: &V) -> Result<(String, String)> {
    let name = string(v, "name")?;
    http::HeaderName::from_bytes(name.as_bytes()).map_err(|_| invalid("header name"))?;
    let value = String::from_utf8(bytes(&v["value"])?).map_err(|_| invalid("header value"))?;
    if value.trim_matches([' ', '\t']) != value
        || http::HeaderValue::from_bytes(value.as_bytes()).is_err()
    {
        return Err(invalid("header value"));
    }
    Ok((name.to_owned(), value))
}
fn headers(p: &V) -> Result<Headers> {
    list(p, "headers")?.iter().map(field).collect()
}
fn transport_header(name: &str) -> bool {
    !matches!(
        name.to_ascii_lowercase().as_str(),
        "host" | "proxy-authorization" | "content-length" | "transfer-encoding" | "connection"
    )
}
fn credentials(p: &V) -> Result<()> {
    let c = &p["credentials"];
    if string(c, "type")? != "password" {
        return Err(invalid("credentials type"));
    }
    string(c, "username")?;
    string(c, "password")?;
    Ok(())
}

#[derive(Default)]
struct Changes {
    headers: Option<Headers>,
    body: Option<Vec<u8>>,
    cookies: Option<Vec<String>>,
    url: Option<Url>,
    method: Option<String>,
    code: Option<u16>,
    reason: Option<String>,
}
impl Changes {
    fn parse(method: &str, p: &V) -> Result<Self> {
        let mut out = Self::default();
        if method == "network.failRequest" {
            return Ok(out);
        }
        if method == "network.continueWithAuth" {
            match string(p, "action")? {
                "cancel" | "default" => {}
                "provideCredentials" => credentials(p)?,
                _ => return Err(invalid("action")),
            }
            return Ok(out);
        }
        let outgoing = method == "network.continueRequest";
        if p.get("headers").is_some() {
            out.headers = Some(headers(p)?);
        }
        if method != "network.continueResponse" {
            out.body = p.get("body").map(bytes).transpose()?;
        }
        if p.get("cookies").is_some() {
            let mut cookies = Vec::new();
            for c in list(p, "cookies")? {
                let name = string(c, "name")?;
                let value =
                    String::from_utf8(bytes(&c["value"])?).map_err(|_| invalid("cookie value"))?;
                let mut cookie = format!("{name}={value}");
                if !outgoing {
                    storage::attributes(c)?;
                    for (field, label) in [
                        ("domain", "Domain"),
                        ("path", "Path"),
                        ("expiry", "Expires"),
                        ("sameSite", "SameSite"),
                    ] {
                        if let Some(s) = optional(c, field)? {
                            cookie.push_str(&format!(";{label}={s}"));
                        }
                    }
                    for (field, label) in [("httpOnly", "HttpOnly"), ("secure", "Secure")] {
                        if c[field] == true {
                            cookie.push_str(&format!(";{label}"));
                        }
                    }
                    if let Some(n) = c.get("maxAge") {
                        cookie.push_str(&format!(";Max-Age={}", sint(n, "maxAge")?));
                    }
                }
                http::HeaderValue::from_bytes(cookie.as_bytes()).map_err(|_| invalid("cookie"))?;
                cookies.push(byte_string(cookie.as_bytes()));
            }
            out.cookies = Some(cookies);
        }
        if outgoing {
            if let Some(s) = optional(p, "method")? {
                http::Method::from_bytes(s.as_bytes()).map_err(|_| invalid("method"))?;
                if matches!(
                    s.to_ascii_uppercase().as_str(),
                    "CONNECT" | "TRACE" | "TRACK"
                ) {
                    return Err(invalid("method"));
                }
                out.method = Some(s.to_owned());
            }
            if let Some(s) = optional(p, "url")? {
                out.url = Some(Url::parse(s).map_err(|_| invalid("url"))?);
            }
        } else {
            if let Some(n) = p.get("statusCode") {
                let n = uint(n, "statusCode")?;
                if !(100..=599).contains(&n) {
                    return Err(invalid("statusCode"));
                }
                out.code = Some(n as u16);
            }
            if let Some(reason) = optional(p, "reasonPhrase")? {
                if reason.contains(['\r', '\n', '\0']) {
                    return Err(invalid("reasonPhrase"));
                }
                out.reason = Some(reason.to_owned());
            }
            if method == "network.continueResponse" && p.get("credentials").is_some() {
                credentials(p)?;
            }
        }
        Ok(out)
    }
    fn request(self, r: &mut NetRequest) -> Result<()> {
        if let Some(url) = self.url {
            if url.origin() != r.url.origin()
                || !url.username().is_empty()
                || url.password().is_some()
            {
                return Err(invalid("request origin"));
            }
            r.url = url;
        }
        if let Some(m) = self.method {
            r.method = m;
        }
        if let Some(body) = self.body {
            r.body = Some(body);
        }
        if let Some(mut h) = self.headers {
            h.retain(|(k, _)| transport_header(k));
            r.headers = engine_headers(h);
        }
        if let Some(cookies) = self.cookies {
            r.headers.retain(|(k, _)| !k.eq_ignore_ascii_case("cookie"));
            if !cookies.is_empty() {
                r.headers.push(("cookie".into(), cookies.join("; ")));
            }
        }
        Ok(())
    }
    fn response(self, url: &Url, old: Option<NetResponse>) -> NetResponse {
        let mut r = old.unwrap_or_else(|| NetResponse {
            url: url.clone(),
            status: 200,
            status_text: "OK".into(),
            body: vec![],
            headers: vec![],
            streaming: None,
            redirected: false,
            cross_origin_redirect: false,
        });
        if let Some(code) = self.code {
            r.status = code;
            r.status_text = http::StatusCode::from_u16(code)
                .ok()
                .and_then(|c| c.canonical_reason())
                .unwrap_or("")
                .into();
        }
        if let Some(reason) = self.reason {
            r.status_text = reason;
        }
        if let Some(body) = self.body {
            r.body = body;
        }
        if let Some(h) = self.headers {
            r.headers = engine_headers(h);
        }
        if let Some(cookies) = self.cookies {
            r.headers
                .retain(|(k, _)| !k.eq_ignore_ascii_case("set-cookie"));
            r.headers
                .extend(cookies.into_iter().map(|c| ("Set-Cookie".into(), c)));
        }
        r
    }
}

impl Network {
    fn forget(&mut self, id: &str) {
        self.bodies.retain_mut(|body| {
            body.owners.remove(id);
            !body.owners.is_empty()
        });
    }
    fn collect(&mut self, v: &View, id: &str, kind: &'static str, data: &[u8]) {
        let owners: BTreeSet<_> = self
            .collectors
            .iter()
            .filter(|(_, c)| c.scope.applies(v) && c.kinds.contains(kind) && data.len() <= c.limit)
            .map(|(key, _)| key.clone())
            .collect();
        if owners.is_empty() {
            return;
        }
        let mut size = self.bodies.iter().map(|b| b.data.len()).sum::<usize>() + data.len();
        while self.bodies.len() >= 1024 || size > LIMIT {
            let Some(prior) = self.bodies.pop_front() else {
                return;
            };
            size -= prior.data.len();
        }
        self.bodies.push_back(Body {
            id: id.to_owned(),
            kind,
            owners,
            data: data.to_owned(),
        });
    }
    fn data(&mut self, p: &V, remove: bool) -> Result<V> {
        let id = string(p, "request")?;
        let kind = string(p, "dataType")?;
        if !matches!(kind, "request" | "response") {
            return Err(invalid("dataType"));
        }
        let collector = optional(p, "collector")?;
        let disown = remove || flag(p, "disown", false)?;
        if disown && collector.is_none() {
            return Err(invalid("collector"));
        }
        if collector.is_some_and(|c| !self.collectors.contains_key(c)) {
            return Err(fault("no such network collector", "Unknown collector"));
        }
        let body = self
            .bodies
            .iter_mut()
            .find(|body| {
                body.id == id
                    && body.kind == kind
                    && collector.is_none_or(|c| body.owners.contains(c))
            })
            .ok_or_else(|| fault("no such network data", "No collected data"))?;
        let result = if remove {
            json!({})
        } else {
            json!({"bytes": wire_bytes(&body.data)})
        };
        if let Some(key) = collector
            && disown
        {
            body.owners.remove(key);
            self.bodies.retain(|b| !b.owners.is_empty());
        }
        Ok(result)
    }
}

impl Connection {
    pub(super) fn network_command(
        &mut self,
        b: &mut Browser,
        method: &str,
        p: &V,
        views: &[View],
    ) -> Result<V> {
        match method {
            "network.addIntercept" => {
                let phases = strings(p, "phases")?;
                if !phases
                    .iter()
                    .all(|s| matches!(s.as_str(), BEFORE | RESPONSE | AUTH))
                {
                    return Err(invalid("phases"));
                }
                let patterns = if p.get("urlPatterns").is_some() {
                    list(p, "urlPatterns")?
                        .iter()
                        .map(Pattern::parse)
                        .collect::<Result<_>>()?
                } else {
                    Vec::new()
                };
                let scope = Scope::parse(b, p, views)?;
                let id = b.id("intercept-");
                self.network.rules.insert(
                    id.clone(),
                    Rule {
                        scope,
                        patterns,
                        phases,
                    },
                );
                Ok(json!({"intercept":id}))
            }
            "network.removeIntercept" => {
                let id = string(p, "intercept")?;
                self.network
                    .rules
                    .remove(id)
                    .ok_or_else(|| fault("no such intercept", "Unknown intercept"))?;
                Ok(json!({}))
            }
            "network.addDataCollector" => {
                let kinds = strings(p, "dataTypes")?;
                let limit = uint(&p["maxEncodedDataSize"], "maxEncodedDataSize")?;
                if !kinds
                    .iter()
                    .all(|k| matches!(k.as_str(), "request" | "response"))
                    || limit == 0
                    || limit > LIMIT as u64
                    || optional(p, "collectorType")?.is_some_and(|s| s != "blob")
                {
                    return Err(invalid("collector"));
                }
                let scope = Scope::parse(b, p, views)?;
                let id = b.id("collector-");
                self.network.collectors.insert(
                    id.clone(),
                    Collector {
                        scope,
                        kinds,
                        limit: limit as usize,
                    },
                );
                Ok(json!({"collector":id}))
            }
            "network.removeDataCollector" => {
                let id = string(p, "collector")?;
                self.network
                    .collectors
                    .remove(id)
                    .ok_or_else(|| fault("no such network collector", "Unknown collector"))?;
                self.network.forget(id);
                Ok(json!({}))
            }
            "network.getData" | "network.disownData" => {
                self.network.data(p, method == "network.disownData")
            }
            "network.setCacheBehavior" => {
                let s = string(p, "cacheBehavior")?;
                if !matches!(s, "default" | "bypass") {
                    return Err(invalid("cacheBehavior"));
                }
                self.settings
                    .store(&Scope::parse(b, p, views)?, "cache", s.into());
                Ok(json!({}))
            }
            "network.setExtraHeaders" => {
                let mut values = json!({});
                for (k, v) in headers(p)? {
                    if transport_header(&k) {
                        values[k] = v.into();
                    }
                }
                self.settings
                    .store(&Scope::parse(b, p, views)?, "headers", values);
                Ok(json!({}))
            }
            "network.continueRequest"
            | "network.continueResponse"
            | "network.provideResponse"
            | "network.failRequest"
            | "network.continueWithAuth" => self.resume(b, method, p, views),
            _ => Err(fault("unknown command", method)),
        }
    }
}

fn timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn fields(pairs: &Headers) -> Vec<V> {
    pairs
        .iter()
        .map(|(k, v)| {
            let raw: Vec<_> = v.chars().map(|ch| ch as u8).collect();
            json!({"name":k,"value":wire_bytes(&raw)})
        })
        .collect()
}
fn length(pairs: &Headers) -> usize {
    pairs
        .iter()
        .map(|(k, v)| k.len() + v.chars().count() + 4)
        .sum::<usize>()
        + 2
}
// Interception happens before the HTTP client attaches the jar. Preserve
// the matching stored cookies across response stages, even if Set-Cookie
// changes the jar. Command-only cookies have no stored attributes.
fn store_cookies(page: &catpaw_engine::Page, request: &NetRequest) -> Vec<V> {
    if !request.credentials {
        return Vec::new();
    }
    page.net()
        .client()
        .cookies()
        .entries_for(std::slice::from_ref(&request.url))
        .iter()
        .map(storage::cookie)
        .collect()
}

fn request_data(id: &str, req: &NetRequest, kind: &str, started: u64, cookies: &[V]) -> V {
    let (dest, initiator) = match kind {
        "Fetch" => ("", "fetch"),
        "XHR" => ("", "xmlhttprequest"),
        "Script" => ("script", "script"),
        "Image" => ("image", "img"),
        "Stylesheet" => ("style", "link"),
        "Document" | "Main" => ("document", "other"),
        "Ping" => ("", "beacon"),
        _ => ("", "other"),
    };
    json!({"request":id,"url":req.url.as_str(),"method":req.method,"destination":dest,"initiatorType":initiator,
        "bodySize":req.body.as_ref().map_or(0,Vec::len),"headers":fields(&req.headers),"cookies":cookies,"headersSize":length(&req.headers),
        "timings":{"timeOrigin":started,"requestTime":0,"redirectStart":0,"redirectEnd":0,"fetchStart":0,
        "dnsStart":0,"dnsEnd":0,"connectStart":0,"connectEnd":0,"tlsStart":0,"requestStart":0,"responseStart":0,"responseEnd":0}})
}
impl Paused {
    fn parameters(&self, v: &View, id: &str) -> V {
        let kind = catpaw_engine::net::destination(self.request.kind);
        let mut data = base(
            v,
            request_data(id, &self.request, kind, self.started, &self.store_cookies),
        );
        data["navigation"] = json!(self.navigation);
        if self.navigation.is_some() {
            data["request"]["initiatorType"] = V::Null;
        }
        data
    }
}

fn challenges(out: &mut V, headers: &Headers) {
    let name = match out["status"].as_u64() {
        Some(401) => "www-authenticate",
        Some(407) => "proxy-authenticate",
        _ => return,
    };
    out["authChallenges"] = V::Array(headers.iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, auth)| {
            let (scheme, realm) = auth.split_once(' ').unwrap_or((auth, ""));
            json!({"scheme":scheme.to_lowercase(),"realm":realm.trim_start_matches("realm=").trim_matches('"')})
        }).collect());
}

fn response_data(r: &NetResponse) -> V {
    let size = r.body.len();
    let mime = r
        .header("content-type")
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("");
    let mut out = json!({"url":r.url.as_str(),"protocol":"http/1.1","status":r.status,"statusText":r.status_text,
        "headers":fields(&r.headers),"mimeType":mime,"bytesReceived":size+length(&r.headers),
        "headersSize":length(&r.headers),"bodySize":size,"content":{"size":size},"fromCache":false});
    challenges(&mut out, &r.headers);
    out
}
fn base(v: &View, request: V) -> V {
    json!({"context":v.id,"userContext":v.user,"navigation":null,"isBlocked":false,
        "redirectCount":0,"timestamp":timestamp(),"request":request})
}
fn no_request() -> anyhow::Error {
    fault("no such request", "No blocked request")
}
impl Connection {
    fn listening(&self, v: &View, phase: &str) -> bool {
        let name = format!("network.{phase}");
        self.subscriptions.values().any(|s| {
            s.events.contains(&name)
                && (s.users.is_empty() || s.users.contains(&v.user))
                && (s.contexts.is_empty() || s.contexts.contains(&v.tab))
        })
    }
    fn stage(&mut self, v: &View, id: &str, paused: &Paused, phase: &str, can_block: bool) -> bool {
        let mut data = paused.parameters(v, id);
        if let Some(r) = &paused.response {
            data["response"] = response_data(r);
        }
        let mut blocked = false;
        if can_block && self.listening(v, phase) {
            let ids: Vec<_> = self
                .network
                .rules
                .iter()
                .filter(|(_, rule)| {
                    rule.scope.applies(v)
                        && rule.phases.contains(phase)
                        && rule.matches(&paused.request.url)
                })
                .map(|(key, _)| key)
                .collect();
            if !ids.is_empty() {
                blocked = true;
                data["intercepts"] = json!(ids);
                data["isBlocked"] = true.into();
            }
        }
        self.emit(&format!("network.{phase}"), v, data);
        blocked
    }

    fn resume(&mut self, b: &mut Browser, method: &str, p: &V, views: &[View]) -> Result<V> {
        let id = string(p, "request")?;
        let changes = Changes::parse(method, p)?;
        let item = self.network.pending.get_mut(id).ok_or_else(no_request)?;
        let v = view(views, &item.tab)?;
        let mut fail = false;
        match (method, item.phase) {
            ("network.failRequest", BEFORE | RESPONSE) => fail = true,
            ("network.continueRequest", BEFORE) => {
                let names = changes.cookies.as_ref().map(|pairs| {
                    pairs
                        .iter()
                        .filter_map(|pair| pair.split_once('=').map(|(name, _)| name.to_owned()))
                        .collect::<BTreeSet<_>>()
                });
                changes.request(&mut item.request)?;
                if let Some(names) = names {
                    item.replace_cookies = true;
                    item.store_cookies
                        .retain(|c| c["name"].as_str().is_some_and(|s| names.contains(s)));
                }
            }
            ("network.provideResponse" | "network.continueResponse", AUTH)
                if p.get("credentials").is_none()
                    && p.get("body").is_none()
                    && p.get("statusCode").is_none() =>
            {
                item.phase = RESPONSE;
            }
            ("network.provideResponse", _) | ("network.continueResponse", RESPONSE) => {
                item.response = Some(changes.response(&item.request.url, item.response.take()));
            }
            ("network.continueWithAuth" | "network.continueResponse", AUTH) => {
                if p["action"] == "provideCredentials" || method == "network.continueResponse" {
                    use base64::{Engine, engine::general_purpose::STANDARD};
                    let u = &item.request.url;
                    if u.scheme() != "https"
                        && !matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
                    {
                        return Err(fault(
                            "unsupported operation",
                            "Insecure authentication origin",
                        ));
                    }
                    let c = &p["credentials"];
                    let token = STANDARD.encode(format!(
                        "{}:{}",
                        string(c, "username")?,
                        string(c, "password")?
                    ));
                    item.request
                        .headers
                        .retain(|(n, _)| !n.eq_ignore_ascii_case("authorization"));
                    item.request
                        .headers
                        .push(("Authorization".into(), format!("Basic {token}")));
                    item.response = None;
                    item.phase = RESPONSE;
                }
            }
            _ => return Err(invalid("request phase")),
        }
        let paused = self.network.pending.remove(id).unwrap();
        self.deliver(b, v, id.to_owned(), paused, fail)?;
        Ok(json!({}))
    }

    fn deliver(
        &mut self,
        b: &mut Browser,
        v: &View,
        id: String,
        mut held: Paused,
        fail: bool,
    ) -> Result<()> {
        let tab = b.tabs.get_mut(&v.tab).ok_or_else(no_request)?;
        let limits = tab.options.limits.clone();
        let page = tab.live()?;
        if held.navigation.is_none()
            && !page
                .intercepted_requests()
                .iter()
                .any(|(_, epoch, n, _)| *epoch == held.epoch && *n == held.index)
        {
            return Err(no_request());
        }
        if held.phase == BEFORE
            && let Some(body) = &held.request.body
        {
            self.network.collect(v, &id, "request", body);
        }
        let result = if fail {
            Err("net::ERR_FAILED".into())
        } else if let Some(response) = held.response.take() {
            Ok(response)
        } else {
            let mut r = held.request.clone();
            r.stream_body = false;
            // A user-supplied cookie list (including []) replaces the jar for
            // this request. Apply response cookies once the response is final.
            if held.replace_cookies {
                r.credentials = false;
            }
            let started = std::time::Instant::now();
            let result = page.net().fetch_blocking(r);
            // This transfer belongs to the existing request id. Preserve
            // observations of concurrent page requests.
            if let Some(log) = &page.net().client().config().inspection {
                for o in log.take() {
                    if o.started < started
                        || o.url != held.request.url
                        || o.method != held.request.method.as_str()
                    {
                        let hop = o.hop;
                        self.observe(v, o, None, &b.id("request-"), hop);
                    }
                }
            }
            result
        };
        let page = b.tabs.get_mut(&v.tab).ok_or_else(no_request)?.live()?;
        let answer = match result {
            Err(e) => {
                let mut params = held.parameters(v, &id);
                params["errorText"] = e.clone().into();
                self.emit("network.fetchError", v, params);
                Err(e)
            }
            Ok(response) => {
                let auth = response.status == 401;
                held.response = Some(response);
                if held.phase == BEFORE && self.stage(v, &id, &held, RESPONSE, true) {
                    held.phase = RESPONSE;
                    self.network.pending.insert(id, held);
                    return Ok(());
                }
                if auth && held.phase != AUTH && self.stage(v, &id, &held, AUTH, true) {
                    held.phase = AUTH;
                    self.network.pending.insert(id, held);
                    return Ok(());
                }
                self.stage(v, &id, &held, "responseCompleted", false);
                let response = held.response.unwrap();
                if held.request.credentials {
                    let mut cookies = http::HeaderMap::new();
                    for (k, s) in &response.headers {
                        if k.eq_ignore_ascii_case("set-cookie")
                            && let Ok(value) = http::HeaderValue::from_bytes(
                                &s.chars().map(|c| c as u8).collect::<Vec<_>>(),
                            )
                        {
                            cookies.append(http::header::SET_COOKIE, value);
                        }
                    }
                    page.net()
                        .client()
                        .cookies()
                        .store_response(&response.url, &cookies);
                }
                self.network.collect(v, &id, "response", &response.body);
                Ok(response)
            }
        };
        if let Some(nav) = held.navigation {
            return self.finish_navigation(b, v, &nav, &held.request.url, answer);
        }
        if !page.answer_intercept(held.index, InterceptReply::Complete(answer)) {
            return Err(no_request());
        }
        page.settle(&limits);
        Ok(())
    }

    /// Inline documents don't cross the HTTP transport. Use the same
    /// Fetch data URL decoder as the page when reporting their response.
    pub(super) fn data_navigation(&mut self, b: &mut Browser, v: &View, nav: &str, url: &str) {
        if !url.starts_with("data:")
            || (self.network.collectors.is_empty()
                && ![BEFORE, RESPONSE, "responseCompleted"]
                    .iter()
                    .any(|phase| self.listening(v, phase)))
        {
            return;
        }
        let Ok(url) = Url::parse(url) else { return };
        let Some(Ok(mut reply)) = catpaw_web::net::data_url_response(&url) else {
            return;
        };
        let id = b.id("request-");
        let req = NetRequest::get(url, catpaw_web::net::RequestKind::Document);
        let mut event = base(v, request_data(&id, &req, "Document", timestamp(), &[]));
        event["navigation"] = nav.into();
        event["request"]["initiatorType"] = V::Null;
        self.emit("network.beforeRequestSent", v, event.clone());
        self.network.collect(v, &id, "response", &reply.body);
        for (key, _) in &mut reply.headers {
            if key.eq_ignore_ascii_case("content-type") {
                *key = "Content-Type".into();
            }
        }
        let mut data = response_data(&reply);
        data["protocol"] = "data".into();
        data["bytesReceived"] = 0.into();
        data["headersSize"] = 0.into();
        event["response"] = data;
        self.emit("network.responseStarted", v, event.clone());
        self.emit("network.responseCompleted", v, event);
    }

    pub(super) fn document_events(&mut self, b: &mut Browser, v: &View, nav: &str) {
        if let Some(log) = b
            .tabs
            .get(&v.tab)
            .and_then(|tab| tab.options.net.inspection.clone())
        {
            let views = self.views(b);
            self.observe_batch(b, v, log.take(), Some(nav), &views);
        }
    }

    fn observe_batch(
        &mut self,
        b: &mut Browser,
        root: &View,
        observations: Vec<catpaw_net::client::Observation>,
        nav: Option<&str>,
        views: &[View],
    ) {
        // Redirects are multiple transport transactions of one Fetch
        // request. Match the Location against the next URL in this batch,
        // keeping independent chains separate even when they interleave.
        let mut redirects: VecDeque<(Url, &str, String, usize)> = VecDeque::new();
        for o in observations {
            let mut url = o.url.clone();
            url.set_fragment(None);
            let (id, hop) = redirects
                .iter()
                .position(|(u, d, _, _)| *u == url && *d == o.destination)
                .and_then(|i| redirects.remove(i))
                .map(|(_, _, id, n)| (id, n))
                .unwrap_or_else(|| (b.id("request-"), o.hop));
            if let Ok(r) = &o.response
                && matches!(r.status.as_u16(), 301 | 302 | 303 | 307 | 308)
                && let Some(location) = r
                    .headers
                    .get(http::header::LOCATION)
                    .and_then(|h| h.to_str().ok())
                && let Ok(mut next) = o.url.join(location)
            {
                next.set_fragment(None);
                redirects.push_back((next, o.destination, id.clone(), hop + 1));
            }
            let document = matches!(o.destination, "Document" | "Main");
            let v = if document && o.destination != "Main" {
                let mut candidates = views
                    .iter()
                    .filter(|v| v.tab == root.tab && v.parent.is_some() && v.url == o.url.as_str());
                match (candidates.next(), candidates.next()) {
                    (Some(child), None) => child,
                    _ => root,
                }
            } else {
                root
            };
            let child_nav = (document && v.id != root.id).then(|| frame_navigation_id(v));
            let navigation = if document && v.id == root.id {
                nav
            } else {
                child_nav.as_deref()
            };
            self.observe(v, o, navigation, &id, hop);
        }
    }

    fn observe(
        &mut self,
        v: &View,
        o: catpaw_net::client::Observation,
        nav: Option<&str>,
        id: &str,
        hop: usize,
    ) {
        let pairs = |h: &http::HeaderMap| {
            h.iter()
                .map(|(k, s)| (k.to_string(), byte_string(s.as_bytes())))
                .collect::<Headers>()
        };
        let mut req = NetRequest::get(o.url.clone(), catpaw_web::net::RequestKind::Fetch);
        req.headers = pairs(&o.request_headers);
        req.method = o.method.to_string();
        req.body = o.post_data.map(|s| s.to_vec());
        if let Some(data) = &req.body {
            self.network.collect(v, id, "request", data);
        }
        let start = o
            .wall_time
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let elapsed = |time: std::time::Instant| {
            time.saturating_duration_since(o.started).as_secs_f64() * 1000.
        };
        let mut params = base(v, request_data(id, &req, o.destination, start, &[]));
        params["timestamp"] = start.into();
        params["redirectCount"] = hop.into();
        if matches!(o.destination, "Document" | "Main") {
            params["navigation"] = json!(nav);
            params["request"]["destination"] = "document".into();
            params["request"]["initiatorType"] = V::Null;
        }
        self.emit("network.beforeRequestSent", v, params.clone());
        match o.response {
            Err(e) => {
                params["errorText"] = e.into();
                self.emit("network.fetchError", v, params);
            }
            Ok(r) => {
                let mut headers = pairs(&r.headers);
                // HeaderMap normalizes all field names to lower case. Use
                // the conventional HTTP/1 spellings for non-combinable
                // fields and retain a separate entry for each occurrence.
                if r.protocol.starts_with("http/1.") {
                    for (name, _) in &mut headers {
                        match name.as_str() {
                            "set-cookie" => *name = "Set-Cookie".into(),
                            "www-authenticate" => *name = "WWW-Authenticate".into(),
                            "proxy-authenticate" => *name = "Proxy-Authenticate".into(),
                            _ => {}
                        }
                    }
                }
                if let Some(body) = r.body {
                    self.network.collect(v, id, "response", &body);
                }
                let mime = r
                    .headers
                    .get("content-type")
                    .and_then(|s| s.to_str().ok())
                    .unwrap_or("")
                    .split(';')
                    .next()
                    .unwrap_or("");
                params["response"] = json!({"url":o.url.as_str(),"protocol":r.protocol,"status":r.status.as_u16(),
                    "statusText":r.status.canonical_reason().unwrap_or(""),"headers":fields(&headers),"mimeType":mime,
                    "bytesReceived":r.header_len+r.encoded_len,"headersSize":r.header_len,"bodySize":r.encoded_len,
                    "content":{"size":r.decoded_len},"fromCache":false});
                challenges(&mut params["response"], &headers);
                params["timestamp"] = (start + elapsed(r.received) as u64).into();
                params["request"]["timings"]["responseStart"] = elapsed(r.received).into();
                self.emit("network.responseStarted", v, params.clone());
                if r.status.as_u16() == 401 && r.headers.contains_key("www-authenticate") {
                    self.emit("network.authRequired", v, params.clone());
                }
                params["timestamp"] = (start + elapsed(o.finished) as u64).into();
                params["request"]["timings"]["responseEnd"] = elapsed(o.finished).into();
                self.emit("network.responseCompleted", v, params);
            }
        }
    }

    pub(super) fn network_events(&mut self, b: &mut Browser, views: &[View]) {
        self.network.pending.retain(|_, r| {
            let live = b.tabs.contains_key(&r.tab);
            if !live
                && let Some(nav) = &r.navigation
                && let Some(command) = self.navigation_replies.remove(nav)
            {
                self.events
                    .push(response(&command, Err(no_context(&r.tab))));
            }
            live
        });
        for v in views.iter().filter(|v| v.frame.0 == 0) {
            let Some(tab) = b.tabs.get(&v.tab) else {
                continue;
            };
            let Some(log) = tab.options.net.inspection.clone() else {
                continue;
            };
            let rules: Vec<_> = self
                .network
                .rules
                .values()
                .filter(|r| {
                    r.scope.applies(v) && r.phases.iter().any(|phase| self.listening(v, phase))
                })
                .cloned()
                .collect();
            let mut extra = engine_headers(self.settings.headers(v).into_iter().collect());
            if self.settings.get(v, "cache") == "bypass" {
                extra.push(("Cache-Control".into(), "no-cache".into()));
            }
            // The passive transport log contains only caller-supplied
            // headers. Observe requests to cookie-bearing hosts before
            // dispatch so the credentials mode and pre-response jar are
            // still available. Do not retain a reference to the client
            // in its own interceptor.
            let mut cookie_domains = BTreeSet::new();
            if [BEFORE, RESPONSE, AUTH, "responseCompleted", "fetchError"]
                .iter()
                .any(|phase| self.listening(v, phase))
                && let crate::page::Content::Live(page) = &tab.content
            {
                for c in page.net().client().cookies().entries() {
                    cookie_domains.insert(c.domain);
                }
            }
            if rules.is_empty() && extra.is_empty() && cookie_domains.is_empty() {
                log.set_interceptor(None);
            } else {
                let all = !extra.is_empty();
                log.set_interceptor(Some(std::sync::Arc::new(move |_, url| {
                    all || Url::parse(url).is_ok_and(|u| {
                        rules.iter().any(|r| r.matches(&u))
                            || u.host_str().is_some_and(|host| {
                                cookie_domains.iter().any(|d| {
                                    host == d
                                        || host.strip_suffix(d).is_some_and(|s| s.ends_with('.'))
                                })
                            })
                    })
                })));
            }
            self.observe_batch(b, v, log.take(), None, views);
            for _ in 0..64 {
                let Ok(page) = b.tabs.get_mut(&v.tab).unwrap().live() else {
                    break;
                };
                let held = page.intercepted_requests();
                self.network.pending.retain(|_, r| {
                    r.tab != v.tab
                        || r.navigation.is_some()
                        || held
                            .iter()
                            .any(|(_, e, n, _)| r.epoch == *e && r.index == *n)
                });
                let Some((_, epoch, index, mut request)) = held.into_iter().find(|(_, e, n, _)| {
                    !self
                        .network
                        .pending
                        .values()
                        .any(|r| r.tab == v.tab && r.epoch == *e && r.index == *n)
                }) else {
                    break;
                };
                for (k, value) in &extra {
                    request
                        .headers
                        .retain(|(name, _)| !name.eq_ignore_ascii_case(k));
                    request.headers.push((k.clone(), value.clone()));
                }
                let store_cookies = store_cookies(page, &request);
                let id = b.id("request-");
                let held = Paused {
                    store_cookies,
                    navigation: None,
                    replace_cookies: false,
                    started: timestamp(),
                    tab: v.tab.clone(),
                    epoch,
                    index,
                    phase: BEFORE,
                    request,
                    response: None,
                };
                if self.stage(v, &id, &held, BEFORE, true) {
                    self.network.pending.insert(id, held);
                } else {
                    let _ = self.deliver(b, v, id, held, false);
                }
            }
        }
    }
}

// Document requests normally run before the page is constructed. When a
// subscribed rule matches, hold the navigation until the same stage machine
// as a subresource has delivered its final response.
impl Connection {
    pub(super) fn intercept_navigation(
        &mut self,
        b: &mut Browser,
        v: &View,
        target: &str,
        nav: &str,
    ) -> Result<bool> {
        let url = Url::parse(target).map_err(|_| invalid("url"))?;
        if !matches!(url.scheme(), "http" | "https")
            || !self.network.rules.values().any(|rule| {
                rule.scope.applies(v)
                    && rule.matches(&url)
                    && rule.phases.iter().any(|name| self.listening(v, name))
            })
        {
            return Ok(false);
        }
        if crate::net::host_blocked(&b.config, &url) {
            return Err(fault("unknown error", "Host denied"));
        }
        if self
            .network
            .pending
            .values()
            .any(|p| p.tab == v.tab && p.navigation.is_some())
        {
            return Err(fault("unknown error", "Navigation already intercepted"));
        }
        let mut request = NetRequest::get(url, catpaw_web::net::RequestKind::Document);
        request.headers.extend(engine_headers(
            self.settings.headers(v).into_iter().collect(),
        ));
        let held = Paused {
            store_cookies: store_cookies(b.tab_mut()?.live()?, &request),
            navigation: Some(nav.to_owned()),
            started: timestamp(),
            replace_cookies: false,
            tab: v.tab.clone(),
            epoch: v.epoch,
            index: 0,
            phase: BEFORE,
            request,
            response: None,
        };
        let id = b.id("request-");
        if self.stage(v, &id, &held, BEFORE, true) {
            self.network.pending.insert(id, held);
        } else {
            self.deliver(b, v, id, held, false)?;
        }
        Ok(true)
    }

    pub(super) fn navigation_pending(&self, nav: &str) -> bool {
        self.network
            .pending
            .values()
            .any(|p| p.navigation.as_deref() == Some(nav))
    }

    fn finish_navigation(
        &mut self,
        b: &mut Browser,
        v: &View,
        nav: &str,
        url: &Url,
        answer: catpaw_web::net::NetResult,
    ) -> Result<()> {
        let mut params = json!({"context":v.id,"userContext":v.user,"navigation":nav,"url":url.as_str(),"timestamp":timestamp()});
        let result = (|| -> Result<V> {
            let reply = answer.map_err(|e| fault("unknown error", e))?;
            v.select(b)?;
            let final_url = reply.url.to_string();
            let mut headers = json!({});
            for (key, value) in &reply.headers {
                headers[key.to_ascii_lowercase()] = value.clone().into();
            }
            let content_type = reply
                .header("content-type")
                .unwrap_or("text/html")
                .split(';')
                .next()
                .unwrap_or("text/html")
                .to_owned();
            let decoded = catpaw_fetch::decode_document(&reply.body, None);
            let html = catpaw_fetch::document_markup(&decoded.text, &content_type).into_owned();
            let input = crate::net::Input {
                url: reply.url,
                status: reply.status,
                html,
                markdown: false,
                mime: content_type,
                encoding: decoded.encoding,
                raw_source: Some(decoded.text),
                headers,
                response_fields: reply.headers,
            };
            // Reuse the one-shot document response path used for authentication
            // challenges. It preserves document headers and avoids a second GET.
            let saved = b.config.clone();
            self.settings.navigation(b, v);
            b.config.denied_response = Some(std::sync::Arc::new(crate::net::Challenge {
                realm: String::new(),
                input,
            }));
            let load = b.goto(&final_url, None);
            b.config = saved;
            load?;
            params["url"] = final_url.clone().into();
            for name in [
                "browsingContext.navigationCommitted",
                "browsingContext.domContentLoaded",
                "browsingContext.load",
            ] {
                self.emit(name, v, params.clone());
            }
            Ok(json!({"navigation":nav,"url":final_url}))
        })();
        if result.is_err() {
            self.emit("browsingContext.navigationFailed", v, params);
        }
        if let Some(command) = self.navigation_replies.remove(nav) {
            self.events.push(response(&command, result));
            Ok(())
        } else {
            result.map(drop)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn url_patterns_match_components() {
        let url = Url::parse("https://example.org/path?q#frag").unwrap();
        for pattern in [
            json!({"type":"pattern","hostname":"EXAMPLE.org","port":"443","pathname":"path","search":"?q"}),
            json!({"type":"string","pattern":"https://example.org:443/path?q"}),
        ] {
            assert!(Pattern::parse(&pattern).unwrap().matches(&url));
        }
        for (key, value) in [
            ("protocol", "http#"),
            ("hostname", "a:b"),
            ("port", "65536"),
            ("pathname", "a?b"),
            ("search", "*"),
        ] {
            assert!(Pattern::parse(&json!({"type":"pattern",key:value})).is_err());
        }
    }
    #[test]
    fn get_data_wraps_bytes_and_disowns_only_one_collector() {
        let mut network = Network::default();
        for id in ["one", "two"] {
            network.collectors.insert(
                id.into(),
                Collector {
                    scope: Scope::Global,
                    kinds: BTreeSet::from(["response".into()]),
                    limit: 1024,
                },
            );
        }
        network.bodies.push_back(Body {
            id: "req".into(),
            kind: "response",
            owners: network.collectors.keys().cloned().collect(),
            data: vec![0xff, 0],
        });
        let mut params =
            json!({"request":"req","collector":"one","dataType":"response","disown":true});
        assert_eq!(
            network.data(&params, false).unwrap(),
            json!({"bytes":{"type":"base64","value":"/wA="}})
        );
        assert!(network.data(&params, false).is_err());
        params["collector"] = "two".into();
        assert_eq!(network.data(&params, true).unwrap(), json!({}));
        assert!(network.bodies.is_empty());
    }

    #[test]
    fn header_bytes() {
        for value in ["X\nY", " x", "x\t", "\0"] {
            assert!(field(&json!({"name":"X","value":wire_bytes(value.as_bytes())})).is_err());
        }
        assert_eq!(bytes(&wire_bytes(&[0xff, 0])).unwrap(), [0xff, 0]);
    }
}
