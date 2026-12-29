//! Per-document private HTTP cache for same-origin, non-streamed fetches.
//! Entries never cross a page boundary. Only a successful response can
//! populate the cache, and normal Fetch filtering runs for cached hits too.
use std::collections::VecDeque;
use std::time::Instant;
use time::{OffsetDateTime, format_description::well_known::Rfc2822};

use crate::generated::RequestCache;
use crate::net::{NetRequest, NetResponse, RequestKind};
use crate::page::PageState;

const CAPACITY: usize = 16 * 1024 * 1024;
const MAX_ENTRIES: usize = 128;
type Headers = Vec<(String, String)>;

#[derive(Default)]
pub(crate) struct Cache {
    entries: VecDeque<Entry>,
    bytes: usize,
}

struct Entry {
    url: String,
    credentials: bool,
    vary: Vec<(String, Option<String>)>,
    received: Instant,
    page_time: f64,
    initial_age: i64,
    lifetime: i64,
    revalidate: bool,
    response: NetResponse,
    size: usize,
}

fn header<'a>(headers: &'a Headers, name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}
fn set_if_missing(headers: &mut Headers, name: &str, value: &str) {
    if header(headers, name).is_none() {
        headers.push((name.into(), value.into()));
    }
}
fn fields<'a>(headers: &'a Headers, name: &'static str) -> impl Iterator<Item = &'a str> {
    headers
        .iter()
        .filter(move |(k, _)| k.eq_ignore_ascii_case(name))
        .flat_map(|(_, v)| v.split(',').map(str::trim))
}
fn directive<'a>(headers: &'a Headers, name: &str) -> Option<&'a str> {
    fields(headers, "cache-control").find_map(|v| {
        let (k, t) = v.split_once('=').unwrap_or((v, ""));
        k.trim()
            .eq_ignore_ascii_case(name)
            .then(|| t.trim().trim_matches('"'))
    })
}
fn date(text: &str) -> Option<i64> {
    OffsetDateTime::parse(text, &Rfc2822)
        .ok()
        .map(|t| t.unix_timestamp())
}
fn freshness(headers: &Headers) -> (i64, i64) {
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let sent = header(headers, "date").and_then(date).unwrap_or(now);
    let age = header(headers, "age")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0)
        .max(now.saturating_sub(sent))
        .max(0);
    let max = if let Some(value) = directive(headers, "max-age") {
        value.parse::<i64>().ok().unwrap_or(0)
    } else if let Some(expires) = header(headers, "expires") {
        date(expires).map_or(0, |end| end.saturating_sub(sent))
    } else {
        // Restrict heuristic freshness to a short fraction of resource age.
        header(headers, "last-modified")
            .and_then(date)
            .map_or(0, |t| (sent.saturating_sub(t) / 10).clamp(0, 86_400))
    };
    (max.max(0), age)
}
fn matches(entry: &Entry, request: &NetRequest) -> bool {
    entry.url == request.url.as_str()
        && entry.credentials == request.credentials
        && entry
            .vary
            .iter()
            .all(|(key, value)| header(&request.headers, key) == value.as_deref())
}

impl Cache {
    fn remove(&mut self, index: usize) -> Entry {
        let old = self.entries.remove(index).expect("existing entry");
        self.bytes -= old.size;
        old
    }
    fn invalidate(&mut self, url: &str) {
        for index in (0..self.entries.len()).rev() {
            if self.entries[index].url == url {
                self.remove(index);
            }
        }
    }
    fn store(&mut self, request: &NetRequest, response: &NetResponse, page_time: f64) {
        if let Some(i) = self.entries.iter().position(|e| matches(e, request)) {
            self.remove(i);
        }
        let explicit = directive(&response.headers, "public").is_some()
            || directive(&response.headers, "max-age").is_some()
            || response.header("expires").is_some();
        let cacheable = matches!(
            response.status,
            200 | 203 | 204 | 300 | 301 | 308 | 404 | 405 | 410 | 414 | 501
        ) || (explicit && (200..=599).contains(&response.status));
        if !cacheable
            || matches!(response.status, 206 | 304 | 401 | 407)
            || response.streaming.is_some()
            || response.redirected
            || response.url != request.url
            || response.header("set-cookie").is_some()
            || response.header("content-range").is_some()
            || directive(&response.headers, "no-store").is_some()
        {
            return;
        }
        let mut vary = Vec::new();
        for name in fields(&response.headers, "vary") {
            let name = name.to_ascii_lowercase();
            // Host-supplied credentials cannot be reconstructed from the
            // author's header list.
            if matches!(
                name.as_str(),
                "*" | "cookie" | "authorization" | "proxy-authorization"
            ) {
                return;
            }
            if !name.is_empty() {
                let value = header(&request.headers, &name).map(str::to_owned);
                vary.push((name, value));
            }
        }
        let revalidate = directive(&response.headers, "no-cache").is_some()
            || fields(&response.headers, "pragma").any(|s| s.eq_ignore_ascii_case("no-cache"));
        let (lifetime, initial_age) = freshness(&response.headers);
        let size = response.body.len()
            + request.url.as_str().len()
            + response
                .headers
                .iter()
                .map(|(k, v)| k.len() + v.len())
                .sum::<usize>()
            + vary
                .iter()
                .map(|(k, v)| k.len() + v.as_ref().map_or(0, String::len))
                .sum::<usize>();
        if size > CAPACITY {
            return;
        }
        while self.bytes + size > CAPACITY || self.entries.len() >= MAX_ENTRIES {
            self.remove(0);
        }
        self.bytes += size;
        self.entries.push_back(Entry {
            url: request.url.to_string(),
            credentials: request.credentials,
            vary,
            received: Instant::now(),
            page_time,
            initial_age,
            lifetime,
            revalidate,
            response: response.clone(),
            size,
        });
    }
}

pub(crate) enum Lookup {
    Ready(Result<NetResponse, String>),
    Network(Option<Update>),
}
pub(crate) struct Update {
    // The URL and original request fields, before conditional headers.
    request: NetRequest,
    old: Option<NetResponse>,
}

pub(crate) fn lookup(page: &PageState, request: &mut NetRequest, mut mode: RequestCache) -> Lookup {
    let same = page.url.borrow().origin() == request.url.origin()
        && matches!(request.url.scheme(), "http" | "https");
    let get = request.method == "GET";
    let manual = [
        "if-none-match",
        "if-modified-since",
        "if-unmodified-since",
        "if-match",
        "if-range",
    ]
    .iter()
    .any(|k| header(&request.headers, k).is_some());
    if mode == RequestCache::Default && manual {
        mode = RequestCache::NoStore;
    }
    if mode == RequestCache::NoCache {
        set_if_missing(&mut request.headers, "cache-control", "max-age=0");
    }
    if matches!(mode, RequestCache::NoStore | RequestCache::Reload) {
        set_if_missing(&mut request.headers, "pragma", "no-cache");
        set_if_missing(&mut request.headers, "cache-control", "no-cache");
    }
    let only_cached = get && same && directive(&request.headers, "only-if-cached").is_some();
    let miss_url = request.url.clone();
    let miss = || {
        if mode == RequestCache::OnlyIfCached {
            Lookup::Ready(Err("No matching cached response".into()))
        } else if only_cached {
            Lookup::Ready(Ok(NetResponse {
                url: miss_url.clone(),
                streaming: None,
                redirected: false,
                cross_origin_redirect: false,
                status: 504,
                status_text: "Gateway Timeout".into(),
                headers: vec![],
                body: vec![],
            }))
        } else {
            Lookup::Network(None)
        }
    };
    if !same
        || !get
        || !matches!(request.kind, RequestKind::Fetch | RequestKind::Xhr)
        || mode == RequestCache::NoStore
        || manual
        || request.body.is_some()
        || directive(&request.headers, "no-store").is_some()
        || ["authorization", "range", "proxy-authorization"]
            .iter()
            .any(|h| header(&request.headers, h).is_some())
        || header(&request.headers, "accept")
            .is_some_and(|s| s.eq_ignore_ascii_case("text/event-stream"))
    {
        return miss();
    }
    let mut update = Update {
        request: request.clone(),
        old: None,
    };
    if mode != RequestCache::Reload {
        let mut cache = page.http_cache.borrow_mut();
        if let Some(index) = cache.entries.iter().position(|e| matches(e, request)) {
            let entry = cache.remove(index);
            // Timers can advance a headless page's clock without an
            // equivalent sleep. Never let that prolong freshness.
            let now = page.clock.peek();
            let whole = ((now - entry.page_time) / 1000.).max(0.).floor();
            // If subtraction rounded a complete second just below an
            // integer, compare the next deadline on the same clock used
            // by setTimeout. Never count a second before that instant.
            let seconds = if now >= entry.page_time + (whole + 1.) * 1000. {
                whole + 1.
            } else if whole > 0. && now < entry.page_time + whole * 1000. {
                whole - 1.
            } else {
                whole
            };
            let elapsed = (entry.received.elapsed().as_secs() as i64).max(seconds as i64);
            let age = entry.initial_age.saturating_add(elapsed);
            let seconds = |name| {
                directive(&request.headers, name)
                    .and_then(|v| v.parse::<i64>().ok())
                    .map(|v| v.max(0))
            };
            let min_fresh = seconds("min-fresh").unwrap_or(0);
            let fresh = entry.lifetime > age.saturating_add(min_fresh);
            let validate = entry.revalidate
                || mode == RequestCache::NoCache
                || directive(&request.headers, "no-cache").is_some()
                || fields(&request.headers, "pragma").any(|s| s.eq_ignore_ascii_case("no-cache"))
                || seconds("max-age").is_some_and(|max| max == 0 || age > max);
            let max_stale = directive(&request.headers, "max-stale").is_some_and(|v| {
                v.is_empty()
                    || seconds("max-stale")
                        .is_some_and(|limit| age.saturating_sub(entry.lifetime) <= limit)
            });
            let stale_ok = (matches!(mode, RequestCache::ForceCache | RequestCache::OnlyIfCached)
                || max_stale)
                && directive(&entry.response.headers, "must-revalidate").is_none();
            let reuse = !validate && (fresh || stale_ok);
            let response = entry.response.clone();
            cache.bytes += entry.size;
            cache.entries.push_back(entry);
            if reuse {
                return Lookup::Ready(Ok(response));
            }
            if let Some(tag) = response.header("etag") {
                set_if_missing(&mut request.headers, "if-none-match", tag);
            }
            if let Some(last) = response.header("last-modified") {
                set_if_missing(&mut request.headers, "if-modified-since", last);
            }
            if response.header("etag").is_some() || response.header("last-modified").is_some() {
                update.old = Some(response);
            }
        }
    }
    if mode == RequestCache::OnlyIfCached || directive(&request.headers, "only-if-cached").is_some()
    {
        return miss();
    }
    Lookup::Network(Some(update))
}

pub(crate) fn finish(
    page: &PageState,
    update: Option<Update>,
    mut response: NetResponse,
    unsafe_method: bool,
) -> NetResponse {
    if unsafe_method && (200..400).contains(&response.status) {
        let mut cache = page.http_cache.borrow_mut();
        cache.invalidate(response.url.as_str());
        for name in ["location", "content-location"] {
            if let Some(mut other) = response
                .header(name)
                .and_then(|u| response.url.join(u).ok())
                && other.origin() == response.url.origin()
            {
                other.set_fragment(None);
                cache.invalidate(other.as_str());
            }
        }
    }
    let Some(update) = update else {
        return response;
    };
    if response.status == 304
        && let Some(mut old) = update.old
    {
        // A validating response updates metadata, never the entity bytes.
        for (name, value) in response.headers {
            if matches!(
                name.as_str(),
                "content-length"
                    | "content-encoding"
                    | "transfer-encoding"
                    | "connection"
                    | "set-cookie"
            ) {
                continue;
            }
            old.headers.retain(|(k, _)| !k.eq_ignore_ascii_case(&name));
            old.headers.push((name, value));
        }
        response = old;
    }
    page.http_cache
        .borrow_mut()
        .store(&update.request, &response, page.clock.peek());
    response
}
