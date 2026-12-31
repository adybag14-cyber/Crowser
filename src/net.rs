//! The document fetch runs separately from scripts. Only the CLI may opt into local files.
use crate::job::Job;
use anyhow::{Context, Result, anyhow, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use catpaw_engine::{PageOptions, SharedNet};
use catpaw_net::{
    CookieJar, HeaderName, HeaderValue, Method, NetError, NoProxy, Proxies, RequestOptions,
};
use serde_json::{Value as V, json};
use std::{collections::HashMap, time::Duration};
use url::Url;

#[derive(Clone, PartialEq, Eq)]
struct DocClientKey {
    thread: std::thread::ThreadId,
    allow_private: bool,
    user_agent: String,
    accept_language: String,
    timeout: Duration,
}

#[derive(Clone)]
pub(crate) struct CachedDocClient {
    key: DocClientKey,
    client: std::sync::Arc<catpaw_net::NetClient>,
    synced_jar: Option<String>,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Session {
    pub private: bool,
    pub files: bool,
    pub jar: Option<String>,
    pub storage: HashMap<String, Vec<(String, String)>>,
    pub init: Vec<String>,
    #[serde(skip)]
    pub permissions: catpaw_web::permissions::Permissions,
    #[serde(skip)]
    pub(crate) doc_client: Option<CachedDocClient>,
}
#[derive(Clone)]
pub struct Input {
    pub url: Url,
    pub status: u16,
    pub html: String,
    pub markdown: bool,
    pub mime: String,
    pub encoding: &'static str,
    pub raw_source: Option<String>,
    pub headers: V,
    /// Preserve repeated response fields for document policies. The public
    /// response object still uses its single-value JSON representation.
    pub response_fields: Vec<(String, String)>,
}
/// Suspend a challenged document before parsing the unauthorized body.
/// The controller can decline and use that exact response without refetching.
pub struct Challenge {
    pub realm: String,
    pub input: Input,
}
impl std::fmt::Debug for Challenge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HTTP authentication challenge")
    }
}
impl std::fmt::Display for Challenge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}
impl std::error::Error for Challenge {}

fn basic_realm(input: &Input) -> Option<String> {
    let url = &input.url;
    let local = match url.host()? {
        url::Host::Ipv4(addr) => addr.is_loopback(),
        url::Host::Ipv6(addr) => addr.is_loopback(),
        url::Host::Domain(name) => name == "localhost",
    };
    if input.status != 401
        || (url.scheme() != "https" && !local)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    for (name, value) in &input.response_fields {
        if !name.eq_ignore_ascii_case("www-authenticate") {
            continue;
        }
        let Some((scheme, parameters)) = value.trim().split_once(char::is_whitespace) else {
            continue;
        };
        if !scheme.eq_ignore_ascii_case("basic") {
            continue;
        }
        for param in parameters.split(',') {
            if let Some((name, realm)) = param.trim().split_once('=')
                && name.trim().eq_ignore_ascii_case("realm")
            {
                return Some(realm.trim().trim_matches('"').to_string());
            }
        }
    }
    None
}

pub fn parse_url(s: &str) -> Result<Url> {
    let s = s.trim();
    let raw = if s.get(..5).is_some_and(|t| t.eq_ignore_ascii_case("file:")) {
        s.to_owned()
    } else if s.is_empty() {
        "about:blank".into()
    } else if !s.contains("://") && !s.starts_with("data:") && !s.starts_with("about:") {
        let host = s.split([':', '/']).next().unwrap_or_default();
        let scheme = if host == "localhost"
            || host.parse::<std::net::IpAddr>().is_ok()
            || s.starts_with("[::1]")
        {
            "http"
        } else {
            "https"
        };
        format!("{scheme}://{s}")
    } else {
        s.into()
    };
    let u = Url::parse(&raw).map_err(|e| anyhow!("bad_url: {e}"))?;
    ensure!(
        matches!(u.scheme(), "about" | "data" | "file" | "http" | "https"),
        "bad_url: unsupported scheme"
    );
    Ok(u)
}
fn net_err(e: NetError) -> anyhow::Error {
    let code = match e {
        NetError::Timeout(_) => "timeout",
        NetError::TooManyRedirects(_) => "too_many_redirects",
        NetError::TooLarge(_) => "too_large",
        NetError::PrivateAddress(_) => "blocked",
        NetError::Tls(_) => "tls_failed",
        NetError::Proxy(_) => "proxy_failed",
        NetError::UnsupportedScheme(_) | NetError::InvalidUrl(_) => "bad_url",
        _ => "connect_failed",
    };
    anyhow!("{code}: {e}")
}
pub fn data(raw: &str) -> Result<(String, Vec<u8>)> {
    let (meta, text) = raw
        .strip_prefix("data:")
        .and_then(|s| s.split_once(','))
        .context("bad_url: invalid data URL")?;
    let bytes = percent_encoding::percent_decode_str(text).collect::<Vec<_>>();
    let body = if meta.to_ascii_lowercase().ends_with(";base64") {
        STANDARD.decode(bytes).context("bad_url: invalid base64")?
    } else {
        bytes
    };
    Ok((
        meta.split(';').next().unwrap_or_default().to_lowercase(),
        body,
    ))
}
pub fn cookies(jar: &CookieJar) -> V {
    V::Array(jar.entries().into_iter().map(|c|json!({"name":c.name,"value":c.value,"domain":c.domain,"path":c.path,"secure":c.secure,"httpOnly":c.http_only})).collect())
}
pub fn add_cookies(jar: &CookieJar, url: &Url, cookies: &V) -> Result<()> {
    let add = |url: &Url, raw: &str| -> Result<()> {
        let mut headers = http::HeaderMap::new();
        headers.insert(
            http::header::SET_COOKIE,
            HeaderValue::from_str(raw).context("bad_request: invalid cookie")?,
        );
        jar.store_response(url, &headers);
        Ok(())
    };
    match cookies {
        V::Null => {}
        V::Object(map) => {
            for (k, v) in map {
                add(
                    url,
                    &format!(
                        "{k}={}; Path=/",
                        v.as_str()
                            .context("bad_request: cookie values must be strings")?
                    ),
                )?
            }
        }
        V::Array(list) => {
            for c in list {
                if let Some(text) = c.as_str() {
                    add(url, text)?;
                    continue;
                }
                let k = c["name"]
                    .as_str()
                    .context("bad_request: cookie needs name")?;
                let value = c["value"].as_str().unwrap_or_default();
                let origin = c["url"].as_str().and_then(|s| Url::parse(s).ok());
                let mut raw = format!("{k}={value}; Path={}", c["path"].as_str().unwrap_or("/"));
                if let Some(domain) = c["domain"].as_str().filter(|s| !s.is_empty()) {
                    raw.push_str(&format!("; Domain={domain}"))
                }
                if c["secure"] == true {
                    raw.push_str("; Secure")
                }
                if c["httpOnly"] == true || c["http_only"] == true {
                    raw.push_str("; HttpOnly")
                }
                add(origin.as_ref().unwrap_or(url), &raw)?;
            }
        }
        _ => bail!("bad_request: expected cookie array or object"),
    }
    Ok(())
}
/// A blocking document load does not need its own background thread pool.
/// Drive the same transport and policy directly on the caller's executor.
/// RFC 9110 IMF-fixdate, always in GMT.
fn http_date(value: std::time::SystemTime) -> String {
    let date = time::OffsetDateTime::from(value);
    let day = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
        [date.weekday().number_days_from_monday() as usize];
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][date.month() as usize - 1];
    format!(
        "{day}, {:02} {month} {:04} {:02}:{:02}:{:02} GMT",
        date.day(),
        date.year(),
        date.hour(),
        date.minute(),
        date.second()
    )
}

/// The embedding application supplies the capability only for an opened
/// file document. A page URL or a base element alone cannot grant it.
fn local_stylesheet(root: &std::path::Path, url: &Url) -> catpaw_web::net::NetResult {
    let path = url
        .to_file_path()
        .map_err(|_| "Invalid stylesheet URL")?
        .canonicalize()
        .map_err(|_| "Stylesheet unavailable")?;
    if !path.starts_with(root)
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("css"))
        || !path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= 8 * 1024 * 1024)
    {
        return Err("Stylesheet outside document permissions".into());
    }
    let body = std::fs::read(path).map_err(|_| "Stylesheet unavailable")?;
    Ok(catpaw_web::net::NetResponse {
        url: url.clone(),
        status: 200,
        status_text: "OK".into(),
        headers: vec![("content-type".into(), "text/css".into())],
        body,
        streaming: None,
        redirected: false,
        cross_origin_redirect: false,
    })
}

fn document_request(
    cache: &mut Option<CachedDocClient>,
    opt: &PageOptions,
    url: &Url,
    mut request: RequestOptions,
    stop: Option<&std::sync::atomic::AtomicBool>,
) -> Result<(catpaw_net::Response, Option<String>)> {
    thread_local! {
        static IO:std::io::Result<tokio::runtime::Runtime>=tokio::runtime::Builder::new_current_thread().enable_all().build();
    }
    IO.with(|rt| {
        let io = rt
            .as_ref()
            .map_err(|e| anyhow!("internal: starting document transport: {e}"))?;
        io.block_on(async {
            let cacheable = opt.net.proxy.http.is_none()
                && opt.net.proxy.https.is_none()
                && opt.net.bot_auth.is_none()
                && opt.net.recording.is_none();
            let client = if cacheable {
                let key = DocClientKey {
                    thread: std::thread::current().id(),
                    allow_private: opt.net.allow_private_network,
                    user_agent: opt.net.user_agent.clone(),
                    accept_language: opt.net.accept_language.clone(),
                    timeout: opt.net.timeout,
                };
                let entry = match &mut *cache {
                    Some(existing) if existing.key == key => existing,
                    slot => {
                        let mut cfg = opt.net.clone();
                        cfg.cookies_json = None;
                        cfg.inspection = None;
                        let created = std::sync::Arc::new(
                            catpaw_net::NetClient::new(cfg).map_err(net_err)?,
                        );
                        slot.insert(CachedDocClient {
                            key,
                            client: created,
                            synced_jar: None,
                        })
                    }
                };
                if entry.synced_jar != opt.net.cookies_json {
                    entry.client.cookies().clear();
                    if let Some(json) = &opt.net.cookies_json {
                        entry
                            .client
                            .cookies()
                            .load_json(json)
                            .map_err(|e| anyhow!("bad_url: cookie file: {e}"))?;
                    }
                    entry.synced_jar = opt.net.cookies_json.clone();
                }
                request.inspection = opt.net.inspection.clone();
                entry.client.clone()
            } else {
                std::sync::Arc::new(catpaw_net::NetClient::new(opt.net.clone()).map_err(net_err)?)
            };
            let had_cookies = opt.net.cookies_json.is_some();
            let pending = client.request(Method::GET, url, request);
            // Keep one transport future across timeout checks. Dropping it
            // cancels the outstanding read when the owning session closes.
            let response = if let Some(stop) = stop {
                let mut pending = std::pin::pin!(pending);
                loop {
                    if stop.load(std::sync::atomic::Ordering::Acquire) {
                        anyhow::bail!("net::ERR_ABORTED");
                    }
                    if let Ok(result) =
                        tokio::time::timeout(Duration::from_millis(25), &mut pending).await
                    {
                        break result;
                    }
                }
            } else {
                // Bound the entire chain of document requests, including
                // redirects. Per-hop timeouts alone would restart the clock.
                tokio::time::timeout(opt.net.timeout, pending)
                    .await
                    .map_err(|_| anyhow!("timeout: page deadline exceeded"))?
            }
            .map_err(|e| {
                if opt.net.inspection.is_some() {
                    anyhow!("{}: {e}", e.inspector_error())
                } else {
                    net_err(e)
                }
            })?;
            let has_set_cookie = response.headers.contains_key(http::header::SET_COOKIE);
            let jar = if had_cookies || has_set_cookie {
                let s = client.cookies().to_json();
                if let Some(entry) = cache.as_mut()
                    && std::sync::Arc::ptr_eq(&entry.client, &client)
                {
                    entry.synced_jar = Some(s.clone());
                }
                Some(s)
            } else {
                None
            };
            Ok((response, jar))
        })
    })
}
impl Session {
    pub fn options(&self, j: &Job, url: &Url) -> Result<PageOptions> {
        let mut opt = PageOptions::default();
        opt.page.inspector_console = j.observe_http;
        opt.inspector_start.clone_from(&j.inspector_start);
        opt.page.permissions.clone_from(&j.permissions);
        opt.page.controller_poll = j.observe_http;
        opt.page.track_scripts = j.observe_http && j.track_scripts;
        opt.page.ignore_source_policy = j.observe_http && j.ignore_source_policy;
        opt.page.timezone_name = j.emulation["timezoneId"].as_str().map(str::to_owned);
        opt.page.locale_override = j.emulation["locale"].as_str().map(str::to_owned);
        opt.page
            .inspector_bindings
            .clone_from(&j.inspector_bindings);
        if j.observe_http {
            if !j.routes.is_empty() {
                let routes = j.routes.clone();
                opt.net
                    .inspection
                    .get_or_insert_default()
                    .set_interceptor(Some(std::sync::Arc::new(move |dest, url| {
                        routes.iter().any(|(kind, pat)| {
                            kind.as_deref().is_none_or(|k| k == dest) && pat.is_match(url)
                        })
                    })));
            }
            // An interactive page can resume on the next controller turn.
            // Bound a single turn so self-posting scripts cannot monopolize it.
            opt.limits.max_steps = 256;
            opt.net
                .inspection
                .get_or_insert_default()
                .set_offline(j.emulation["networkOffline"] == true);
        }
        opt.net.allow_private_network = self.private;
        opt.net.user_agent = j.user_agent.clone();
        opt.net.accept_language = j.language.clone();
        opt.net.timeout = Duration::from_millis(j.timeout_ms);
        if !j.proxy.is_empty() {
            ensure!(
                self.private,
                "blocked: proxies require private network access"
            );
            opt.net.proxy = Proxies::all(Url::parse(&j.proxy).context("bad_url: invalid proxy")?);
            opt.net.proxy.bypass = NoProxy::parse(&j.no_proxy.join(","));
        }
        if !j.cookies.is_null() {
            let jar = CookieJar::new();
            if let Some(s) = &self.jar {
                jar.load_json(s).map_err(anyhow::Error::msg)?;
            }
            add_cookies(&jar, url, &j.cookies)?;
            opt.net.cookies_json = Some(jar.to_json())
        } else {
            opt.net.cookies_json = self.jar.clone()
        }
        opt.page.load_fonts = !j.blocked("font") && !j.blocked("style") && j.block_hosts.is_empty();
        opt.page.load_media =
            !j.blocked("media") && j.block_hosts.is_empty() && self.init.is_empty();
        opt.page.load_images = !j.blocked("image")
            && j.block_hosts.is_empty()
            && self.init.is_empty()
            && !j
                .routes
                .iter()
                .any(|(kind, _)| kind.as_deref().is_none_or(|k| k == "Image"));
        // Only private, script-enabled automation can create unprompted
        // virtual windows. No OS tabs or external programs are launched.
        opt.page.script_popups = self.private && j.javascript && !j.blocked("script");
        opt.page.block_popups = j.blocked("popup") || !j.block_hosts.is_empty();
        opt.page.sandbox_scripts = !j.javascript || j.blocked("script");
        opt.page.load_document_embeds =
            !j.blocked("frame") && !j.blocked("object") && j.block_hosts.is_empty();
        opt.page.viewport_width = j.width;
        opt.page.viewport_height = j.height;
        opt.page.device_pixel_ratio = j.scale as f64;
        opt.page.languages = j
            .language
            .split(',')
            .filter_map(|l| l.split(';').next())
            .map(|s| s.trim().to_owned())
            .collect();
        opt.page.time_origin_unix_ms = j.clock_ms;
        opt.page.random_seed = j.seed.as_ref().map(|s| {
            s.bytes().fold(0xcbf29ce484222325, |v, b| {
                (v ^ b as u64).wrapping_mul(0x100000001b3)
            })
        });
        opt.page.script_budget = Some(Duration::from_millis(j.timeout_ms));
        opt.storage = self.storage.clone();
        opt.limits.wall = Duration::from_millis(j.settle_ms.min(j.timeout_ms).max(1));
        opt.limits.virtual_ms = match j.wait_until.as_str() {
            "load" | "domcontentloaded" => 0.,
            "networkidle" | "networkidle0" | "networkidle2" => 500.,
            _ => 200.,
        };
        Ok(opt)
    }
    pub fn load(
        &mut self,
        j: &Job,
        opt: &mut PageOptions,
        mut url: Url,
        interactive: bool,
    ) -> Result<Input> {
        if let Some(denied) = &j.denied_response {
            ensure!(
                j.observe_http && denied.input.url == url,
                "Mismatched challenge"
            );
            return Ok(denied.input.clone());
        }
        let mut status = 0;
        let mut headers = json!({});
        let mut response_fields = Vec::new();
        let mut md = false;
        let mut content_type = "text/html".to_owned();
        let mut encoding = "UTF-8";
        let mut raw_source = None;
        let html = if let Some(s) = &j.html {
            s.clone()
        } else if url.as_str() == "about:blank" {
            String::new()
        } else {
            let (mime, bytes, charset) = match url.scheme() {
                "data" => {
                    status = 200;
                    let (mime, data) = data(url.as_str())?;
                    (mime, data, Some("utf-8".into()))
                }
                "file" => {
                    status = 200;
                    ensure!(self.files, "blocked: local file access disabled");
                    let path = url
                        .to_file_path()
                        .map_err(|_| anyhow!("bad_url: invalid file path"))?;
                    ensure!(
                        path.metadata()
                            .is_ok_and(|m| m.is_file() && m.len() <= 32_000_000),
                        "not_found: missing or oversized file"
                    );
                    let mime = match path
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .as_str()
                    {
                        "txt" => "text/plain",
                        "xhtml" | "xht" => "application/xhtml+xml",
                        "xml" => "application/xml",
                        "svg" => "image/svg+xml",
                        _ => "text/html",
                    };
                    headers["content-type"] = mime.into();
                    if let Ok(time) = path.metadata().and_then(|meta| meta.modified()) {
                        headers["last-modified"] = http_date(time).into();
                    }
                    if !j.blocked("style")
                        && let Ok(resolved) = path.canonicalize()
                        && let Some(parent) = resolved.parent()
                    {
                        opt.page.local_stylesheet = Some((parent.to_owned(), local_stylesheet));
                    }
                    (
                        mime.into(),
                        std::fs::read(path).context("not_found: file could not be read")?,
                        Some("utf-8".into()),
                    )
                }
                "http" | "https" => {
                    ensure!(!host_blocked(j, &url), "blocked: host denied");

                    let mut request = RequestOptions {
                        destination: "Main",
                        ..Default::default()
                    };
                    if j.prefer_markdown {
                        request.headers.insert(
                            http::header::ACCEPT,
                            HeaderValue::from_static("text/markdown, text/html;q=0.9, */*;q=0.1"),
                        );
                    }
                    for (k, v) in &j.headers {
                        let key = HeaderName::from_bytes(k.as_bytes())
                            .context("bad_request: invalid header name")?;
                        ensure!(
                            !matches!(
                                key.as_str(),
                                "content-length" | "transfer-encoding" | "connection" | "host"
                            ),
                            "bad_request: reserved header"
                        );
                        request.headers.insert(
                            key,
                            HeaderValue::from_str(v)
                                .context("bad_request: invalid header value")?,
                        );
                    }
                    if let Some((expected, header)) = &j.challenge_header {
                        ensure!(j.observe_http && expected == &url, "Mismatched challenge");
                        request
                            .headers
                            .insert(http::header::AUTHORIZATION, header.clone());
                    }
                    let (resp, jar) = document_request(
                        &mut self.doc_client,
                        opt,
                        &url,
                        request,
                        j.navigation_cancel.as_deref(),
                    )?;
                    if jar.is_some() {
                        self.jar = jar;
                    }
                    opt.net.cookies_json = self.jar.clone();
                    status = resp.status.as_u16();
                    url = resp.url.clone();
                    for (k, v) in &resp.headers {
                        response_fields.push((
                            k.as_str().to_owned(),
                            String::from_utf8_lossy(v.as_bytes()).into_owned(),
                        ));
                        headers[k.as_str()] = v.to_str().unwrap_or_default().into()
                    }
                    (
                        resp.mime_essence().unwrap_or_default(),
                        resp.body.to_vec(),
                        resp.charset(),
                    )
                }
                _ => bail!("bad_url: unsupported scheme"),
            };
            if mime.ends_with("+xml") || matches!(mime.as_str(), "text/xml" | "application/xml") {
                content_type = mime.clone();
            }
            let doc = catpaw_fetch::decode_document(&bytes, charset.as_deref());
            encoding = doc.encoding;
            let decoded = doc.text;
            if interactive {
                raw_source = Some(decoded.clone())
            }
            md = j.prefer_markdown && mime == "text/markdown" && j.kind == "markdown";
            if !md
                && matches!(
                    mime.as_str(),
                    "text/plain" | "text/markdown" | "application/json" | "text/csv"
                )
            {
                // A generated text document uses a UA presentation hint.
                // Its line wrapping must not depend on author style permission.
                content_type = mime;
                catpaw_fetch::document_markup(&decoded, &content_type).into_owned()
            } else {
                decoded
            }
        };
        ensure!(
            html.len() <= 64 * 1024 * 1024,
            "too_large: document limit exceeded"
        );
        let input = Input {
            url,
            status,
            html,
            markdown: md,
            mime: content_type,
            encoding,
            raw_source,
            headers,
            response_fields,
        };
        if j.observe_http
            && j.pause_for_auth
            && !j.insecure
            && input.html.len() <= 4 * 1024 * 1024
            && let Some(realm) = basic_realm(&input)
        {
            return Err(Challenge { realm, input }.into());
        }
        Ok(input)
    }
}
pub fn host_blocked(j: &Job, url: &Url) -> bool {
    url.host_str().is_some_and(|host| {
        j.block_hosts.iter().any(|h| {
            host.eq_ignore_ascii_case(h)
                || host.ends_with(&format!(".{}", h.trim_start_matches("*.")))
        })
    })
}
pub fn asset(
    opt: &PageOptions,
    j: &Job,
    url: &Url,
    folder: Option<&std::path::Path>,
) -> Result<Vec<u8>> {
    asset_response(opt, j, url, folder).map(|asset| asset.bytes)
}

pub struct Asset {
    pub bytes: Vec<u8>,
    pub mime: Option<String>,
    pub url: Url,
}

pub fn asset_response(
    opt: &PageOptions,
    j: &Job,
    url: &Url,
    folder: Option<&std::path::Path>,
) -> Result<Asset> {
    if url.scheme() == "file" {
        let dir = folder.context("blocked: file resource denied")?;
        let path = url
            .to_file_path()
            .map_err(|_| anyhow!("bad_url: invalid resource"))?
            .canonicalize()?;
        ensure!(
            path.starts_with(dir) && path.is_file() && path.metadata()?.len() < 32 * 1024 * 1024,
            "blocked: file outside document folder"
        );
        return Ok(Asset {
            bytes: std::fs::read(path)?,
            mime: None,
            url: url.clone(),
        });
    }
    ensure!(!host_blocked(j, url), "blocked: host denied");
    if url.scheme() == "data" {
        let (mime, bytes) = data(url.as_str())?;
        let content_type = url
            .as_str()
            .strip_prefix("data:")
            .and_then(|text| text.split_once(','))
            .map(|(h, _)| h.to_string())
            .unwrap_or(mime);
        return Ok(Asset {
            bytes,
            mime: Some(content_type),
            url: url.clone(),
        });
    }
    let net = SharedNet::new(opt.net.clone()).map_err(net_err)?;
    let r = net.block_on(net.client().get(url)).map_err(net_err)?;
    let mime = r
        .headers
        .get(http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    Ok(Asset {
        bytes: r.body.to_vec(),
        mime,
        url: r.url,
    })
}
