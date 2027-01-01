//! A per-client cookie jar on top of `cookie_store` (RFC 6265bis semantics:
//! domain/path matching, Secure, HttpOnly, SameSite, expiry).
//!
//! Cookies are listed in the order RFC 6265 §5.4 gives (longer paths
//! first, then those created earlier), in `Cookie` headers,
//! `document.cookie` and saved jars alike, so that a run sends and shows
//! them the same way every time. A cookie set again keeps the creation
//! time of the one it replaces; one set after it was deleted or expired is
//! new.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use cookie_store::{CookieStore, RawCookie, StoreAction};
use http::HeaderMap;
use http::header::SET_COOKIE;
use url::Url;

type StoredCookie = cookie_store::Cookie<'static>;

#[derive(Default)]
pub struct CookieJar {
    jar: Mutex<Jar>,
}

/// A cookie's identity in the store: domain, path and name.
type CookieKey = (String, String, String);

fn key_of(cookie: &StoredCookie) -> CookieKey {
    (
        String::from(&cookie.domain),
        String::from(&cookie.path),
        cookie.name().to_string(),
    )
}

#[derive(Default)]
struct Jar {
    store: CookieStore,
    /// When each cookie was created, as a count.
    created: HashMap<CookieKey, u64>,
    next: u64,
}

impl Jar {
    /// Stores a cookie received from (or set by script on) `url`, as
    /// `CookieStore::insert_raw` does, noting when it was created.
    fn insert(&mut self, raw: &RawCookie<'_>, url: &Url) {
        let Ok(cookie) = cookie_store::Cookie::try_from_raw_cookie(raw, url) else {
            return;
        };
        self.insert_stored(cookie.into_owned(), url);
    }

    fn insert_stored(&mut self, cookie: StoredCookie, url: &Url) {
        let key = key_of(&cookie);
        let replaces_live = self.store.get(&key.0, &key.1, &key.2).is_some();
        if let Ok(StoreAction::Inserted | StoreAction::UpdatedExisting) =
            self.store.insert(cookie, url)
            && !(replaces_live && self.created.contains_key(&key))
        {
            self.created.insert(key, self.next);
            self.next += 1;
        }
    }

    fn created(&self, cookie: &StoredCookie) -> u64 {
        self.created
            .get(&key_of(cookie))
            .copied()
            .unwrap_or(u64::MAX)
    }

    /// `cookies` in RFC 6265 order: longer paths first, then earlier
    /// creation (and, for cookies the jar knows no creation of, by
    /// domain and name).
    fn sorted<'a>(&self, mut cookies: Vec<&'a StoredCookie>) -> Vec<&'a StoredCookie> {
        cookies.sort_by_cached_key(|c| {
            let (domain, path, name) = key_of(c);
            (Reverse(path.len()), self.created(c), domain, name)
        });
        cookies
    }

    /// Every cookie, expired ones too, in the order they were created.
    fn by_creation(&self) -> Vec<&StoredCookie> {
        let mut cookies: Vec<&StoredCookie> = self.store.iter_any().collect();
        cookies.sort_by_cached_key(|c| (self.created(c), key_of(c)));
        cookies
    }
}

impl std::fmt::Debug for CookieJar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CookieJar")
            .field("cookies", &self.len())
            .finish()
    }
}

/// A cookie as seen by the agent layer (no secrets beyond what the page
/// itself could read, except `http_only` ones which the jar still lists).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CookieEntry {
    pub domain: String,
    pub path: String,
    pub name: String,
    pub value: String,
    pub secure: bool,
    pub http_only: bool,
    pub host_only: bool,
    pub expires: Option<i64>,
    pub same_site: Option<String>,
}

// RFC 6265bis, the Set-Cookie parsing algorithm. This precedes whitespace
// trimming and parsing *any* attribute, including ignored or duplicate ones.
fn contains_cookie_ctl(field: &[u8]) -> bool {
    field.iter().any(|&b| matches!(b, 0..=8 | 10..=31 | 127))
}

/// The wire format omits the equals sign when the cookie name is empty.
fn cookie_pair(cookie: &StoredCookie) -> String {
    if cookie.name().is_empty() {
        cookie.value().to_owned()
    } else {
        format!("{}={}", cookie.name(), cookie.value())
    }
}

// cookie::Cookie::parse requires a name. Parse attributes with a temporary
// name and restore the empty name before looking up the cookie in the jar.
fn parse_raw(text: &str) -> Option<RawCookie<'static>> {
    let pair = text.split(';').next()?;
    let value = match pair.split_once('=') {
        Some((name, _)) if !name.trim_matches([' ', '\t']).is_empty() => {
            return RawCookie::parse(text.to_owned()).ok();
        }
        Some((_, value)) => value,
        None => pair,
    };
    let value = value.trim_matches([' ', '\t']);
    if value.is_empty() {
        return None;
    }
    let mut cookie = RawCookie::parse(format!("_={value}{}", &text[pair.len()..])).ok()?;
    cookie.set_name("");
    Some(cookie)
}

/// RFC 6265 section 5.1.1 scans independent tokens. In particular the month
/// can precede the day, and the time can precede the year (asctime).
fn http_cookie_date(value: &str) -> Option<cookie::time::OffsetDateTime> {
    use cookie::time::{Date, Month, Time};
    let mut day = None;
    let mut month = None;
    let mut year = None;
    let mut clock = None;
    let delim = |c| matches!(c, '\t' | ' '..='/' | ';'..='@' | '['..='\u{60}' | '{'..='~');
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    for token in value.split(delim).filter(|s| !s.is_empty()) {
        if clock.is_none()
            && let Some((h, ms)) = token.split_once(':')
            && let Some((m, s)) = ms.split_once(':')
            && [h, m]
                .iter()
                .all(|s| (1..=2).contains(&s.len()) && digits(s) == s.len())
            && (1..=2).contains(&digits(s))
        {
            clock = Some(
                Time::from_hms(
                    h.parse().ok()?,
                    m.parse().ok()?,
                    s[..digits(s)].parse().ok()?,
                )
                .ok()?,
            );
            continue;
        }
        let num = &token[..digits(token)];
        if day.is_none() && (1..=2).contains(&num.len()) {
            day = Some(num.parse().ok()?);
        } else if month.is_none()
            && let Some(prefix) = token.get(..3)
            && let Some(i) = [
                "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
            ]
            .iter()
            .position(|name| prefix.eq_ignore_ascii_case(name))
        {
            month = Some(Month::try_from(i as u8 + 1).ok()?);
        } else if year.is_none() && (2..=4).contains(&num.len()) {
            year = Some(match num.parse::<i32>().ok()? {
                y @ 0..=69 => y + 2000,
                y @ 70..=99 => y + 1900,
                y => y,
            });
        }
    }
    let date = Date::from_calendar_date(year.filter(|y| *y >= 1601)?, month?, day?).ok()?;
    Some(date.with_time(clock?).assume_utc())
}

fn parse_field(url: &Url, text: &str) -> Option<RawCookie<'static>> {
    let mut parts = text.split(';');
    let mut field = parts.next()?.to_owned();
    let mut expires = None;
    for attr in parts {
        let (name, value) = attr.split_once('=').unwrap_or((attr, ""));
        let value = value.trim_matches([' ', '\t']);
        if value.len() > 1024 {
            continue;
        }
        if name
            .trim_matches([' ', '\t'])
            .eq_ignore_ascii_case("expires")
        {
            expires = http_cookie_date(value).or(expires);
            continue;
        }
        field.push(';');
        field.push_str(attr);
    }
    let mut cookie = parse_raw(&field)?;
    if let Some(date) = expires {
        cookie.set_expires(date);
    }
    accepts_cookie(url, &cookie).then_some(cookie)
}

/// Check the original attributes, before the store supplies a default path
/// or normalizes Domain. A prefix is matched ASCII case-insensitively.
fn accepts_cookie(url: &Url, cookie: &RawCookie<'_>) -> bool {
    if cookie.name().len() + cookie.value().len() > 4096 {
        return false;
    }
    let secure = cookie.secure() == Some(true);
    if secure && !matches!(url.scheme(), "https" | "wss") {
        // Match the jar's secure handling of local development origins.
        let local = match url.host() {
            Some(url::Host::Domain(name)) => name == "localhost",
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        };
        if !local {
            return false;
        }
    }
    let nameless = cookie.name().is_empty();
    let name = if nameless {
        cookie.value()
    } else {
        cookie.name()
    };
    if !name.starts_with("__") {
        return true;
    }
    let prefixed = |prefix: &str| {
        name.get(..prefix.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
    };
    let host = prefixed("__Host-");
    let http = prefixed("__Http-") || prefixed("__Host-Http-");
    if (host || http || prefixed("__Secure-")) && (nameless || !secure) {
        return false;
    }
    if host && (cookie.domain().is_some() || cookie.path() != Some("/")) {
        return false;
    }
    !http || cookie.http_only() == Some(true)
}

impl CookieJar {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, Jar> {
        self.jar.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The `Cookie` request header value for `url`, if any cookie matches.
    pub fn request_header(&self, url: &Url) -> Option<String> {
        let jar = self.lock();
        let pairs: Vec<String> = jar
            .sorted(jar.store.matches(url))
            .into_iter()
            .map(cookie_pair)
            .collect();
        if pairs.is_empty() {
            None
        } else {
            Some(pairs.join("; "))
        }
    }

    /// Stores every `Set-Cookie` header of a response received from `url`.
    pub fn store_response(&self, url: &Url, headers: &HeaderMap) {
        let mut jar = self.lock();
        for value in headers.get_all(SET_COOKIE) {
            if contains_cookie_ctl(value.as_bytes()) {
                continue;
            }
            let text = String::from_utf8_lossy(value.as_bytes());
            if let Some(cookie) = parse_field(url, &text) {
                jar.insert(&cookie, url);
            }
        }
    }

    /// The cookies script may read for `url` (`document.cookie`): the
    /// matching cookies that are not `HttpOnly`, as a `Cookie` header value.
    pub fn script_header(&self, url: &Url) -> String {
        let jar = self.lock();
        let visible = jar
            .store
            .matches(url)
            .into_iter()
            .filter(|c| !c.http_only().unwrap_or(false))
            .collect();
        jar.sorted(visible)
            .into_iter()
            .map(cookie_pair)
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// Stores a cookie set by script (`document.cookie = "..."`). Script
    /// cannot create `HttpOnly` cookies; such a string is ignored.
    pub fn store_from_script(&self, url: &Url, cookie: &str) {
        if contains_cookie_ctl(cookie.as_bytes()) {
            return;
        }
        let Some(parsed) = parse_field(url, cookie) else {
            return;
        };
        if parsed.http_only().unwrap_or(false) {
            return;
        }
        let Ok(candidate) = cookie_store::Cookie::try_from_raw_cookie(&parsed, url) else {
            return;
        };
        let candidate = candidate.into_owned();
        let key = key_of(&candidate);
        let mut jar = self.lock();
        // Script cannot replace or expire a protected server cookie.
        if jar
            .store
            .get(&key.0, &key.1, &key.2)
            .is_some_and(|stored| stored.http_only() == Some(true))
        {
            return;
        }
        jar.insert_stored(candidate, url);
    }

    pub fn len(&self) -> usize {
        self.lock().store.iter_unexpired().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Forgets every cookie (a checkpoint being restored, say).
    pub fn clear(&self) {
        let mut jar = self.lock();
        jar.store.clear();
        jar.created.clear();
    }

    /// The jar as JSON (the array of cookies `cookie_store` writes, oldest
    /// first), for keeping between runs. Session cookies are included.
    pub fn to_json(&self) -> String {
        let jar = self.lock();
        let live: Vec<_> = jar
            .by_creation()
            .into_iter()
            .filter(|c| !c.is_expired())
            .collect();
        match serde_json::to_string_pretty(&live) {
            Ok(text) => format!("{text}\n"),
            Err(_) => "[]\n".to_string(),
        }
    }

    /// Adds the cookies of a jar saved with [`CookieJar::to_json`], as if
    /// created in the order they are listed.
    pub fn load_json(&self, json: &str) -> Result<usize, String> {
        let loaded = serde_json::from_str::<Vec<SavedCookie>>(json)
            .map_err(|e| format!("reading the cookie file: {e}"))?
            .into_iter()
            .map(SavedCookie::restore)
            .collect::<Result<Vec<_>, _>>()?;
        let mut jar = self.lock();
        // Restore the original absolute expiration, not a fresh Max-Age.
        // An expired replacement may still contain the previous raw value.
        let mut count = 0;
        for cookie in loaded.into_iter().filter(|c| !c.is_expired()) {
            let url = cookie_url(&cookie.domain, &cookie);
            jar.insert_stored(cookie, &url);
            count += 1;
        }
        Ok(count)
    }

    /// All unexpired cookies, oldest first, for inspection and checkpoints.
    pub fn entries(&self) -> Vec<CookieEntry> {
        self.entries_for(&[])
    }

    /// Remove only matching entries and their ordering metadata.
    pub fn delete(&self, name: &str, domain: Option<&str>, path: Option<&str>, url: Option<&Url>) {
        let mut jar = self.lock();
        let keys: Vec<_> = jar
            .store
            .iter_any()
            .filter(|c| {
                c.name() == name
                    && domain.is_none_or(|d| {
                        String::from(&c.domain).eq_ignore_ascii_case(d.trim_start_matches('.'))
                    })
                    && path.is_none_or(|p| String::from(&c.path) == p)
                    && url.is_none_or(|u| c.matches(u))
            })
            .map(key_of)
            .collect();
        for key in keys {
            jar.store.remove(&key.0, &key.1, &key.2);
            jar.created.remove(&key);
        }
    }

    /// Return each matching cookie once even if several URLs match.
    pub fn entries_for(&self, urls: &[Url]) -> Vec<CookieEntry> {
        let jar = self.lock();
        jar.by_creation()
            .into_iter()
            .filter(|c| !c.is_expired() && (urls.is_empty() || urls.iter().any(|u| c.matches(u))))
            .map(|c| CookieEntry {
                domain: String::from(&c.domain),
                path: String::from(&c.path),
                host_only: matches!(c.domain, cookie_store::CookieDomain::HostOnly(_)),
                expires: match c.expires {
                    cookie_store::CookieExpiration::AtUtc(at) => Some(at.unix_timestamp()),
                    cookie_store::CookieExpiration::SessionEnd => None,
                },
                same_site: c.same_site().map(|p| p.to_string()),
                name: c.name().to_string(),
                value: c.value().to_string(),
                secure: c.secure().unwrap_or(false),
                http_only: c.http_only().unwrap_or(false),
            })
            .collect()
    }
}

// cookie_store writes an empty-name cookie as "=value", but the upstream
// deserializer requires a nonempty name. Keep its ordinary format and
// restore the same path, domain and absolute expiration in either case.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum SavedCookie {
    Regular(StoredCookie),
    Nameless {
        raw_cookie: String,
        path: cookie_store::CookiePath,
        domain: cookie_store::CookieDomain,
        expires: cookie_store::CookieExpiration,
    },
}

impl SavedCookie {
    fn restore(self) -> Result<StoredCookie, String> {
        match self {
            Self::Regular(cookie) => Ok(cookie),
            Self::Nameless {
                raw_cookie,
                path,
                domain,
                expires,
            } => {
                let raw = parse_raw(&raw_cookie)
                    .filter(|c| {
                        raw_cookie.starts_with('=')
                            && c.name().is_empty()
                            && !contains_cookie_ctl(raw_cookie.as_bytes())
                    })
                    .ok_or("invalid cookie in cookie file")?;
                let url = cookie_url(&domain, &raw);
                let mut cookie = cookie_store::Cookie::try_from_raw_cookie(&raw, &url)
                    .map_err(|e| format!("reading the cookie file: {e}"))?;
                cookie.domain = domain;
                cookie.path = path;
                cookie.expires = expires;
                Ok(cookie)
            }
        }
    }
}

/// A URL the cookie would have been set from, for re-inserting it.
fn cookie_url(domain: &cookie_store::CookieDomain, cookie: &RawCookie<'_>) -> Url {
    let domain = match domain {
        cookie_store::CookieDomain::HostOnly(host) | cookie_store::CookieDomain::Suffix(host) => {
            host.as_str()
        }
        _ => "localhost",
    };
    let scheme = if cookie.secure().unwrap_or(false) {
        "https"
    } else {
        "http"
    };
    let path = cookie.path().unwrap_or("/");
    Url::parse(&format!("{scheme}://{domain}{path}"))
        .unwrap_or_else(|_| Url::parse("http://localhost/").expect("a valid URL"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::HeaderValue;

    fn set(jar: &CookieJar, url: &Url, cookies: &[&'static str]) {
        let mut headers = HeaderMap::new();
        for cookie in cookies {
            headers.append(SET_COOKIE, HeaderValue::from_static(cookie));
        }
        jar.store_response(url, &headers);
    }

    #[test]
    fn nameless_cookies_share_a_key_and_round_trip() {
        let jar = CookieJar::new();
        let url = Url::parse("https://example.test/a/b").unwrap();
        set(
            &jar,
            &url,
            &["first", "named=2", "=old=1", "=__Secure-x=1; Secure"],
        );
        assert_eq!(jar.request_header(&url).as_deref(), Some("old=1; named=2"));
        jar.store_from_script(&url, "third");
        jar.store_from_script(&url, "=");
        let restored = CookieJar::new();
        assert_eq!(restored.load_json(&jar.to_json()).unwrap(), 2);
        assert_eq!(restored.script_header(&url), "third; named=2");
        assert_eq!(restored.entries()[0].name, "");
        restored.store_from_script(&url, "expired; Max-Age=0");
        assert_eq!(restored.script_header(&url), "named=2");
    }

    #[test]
    fn expiry_tokens_and_attribute_lengths() {
        let jar = CookieJar::new();
        let url = Url::parse("https://example.test/a/b").unwrap();
        set(
            &jar,
            &url,
            &[
                "a=1; Expires=Thu Apr 10 1980 16:33:12 GMT-0700 (PDT)",
                "b=2; expires=Fri Jan 01 03:14:07 2038",
                "c=3; Expires=Thu Apr 10 1980 16:33:12 GMT; Max-Age=1000",
            ],
        );
        assert_eq!(jar.script_header(&url), "b=2; c=3");
        jar.store_from_script(&url, &format!("d=4; Domain={}", "x".repeat(1025)));
        assert_eq!(jar.script_header(&url), "b=2; c=3; d=4");
    }

    #[test]
    fn controls_in_any_part_reject_the_field_before_parsing() {
        let url = Url::parse("https://example.test/").unwrap();
        let jar = CookieJar::new();
        for code in (0..=31u8).chain([127]).filter(|&b| b != b'\t') {
            for field in ["a#=b", "a=b#", "a=b; Path=/#; Path=/", "a=b; ignored=#"] {
                let value = field.replace('#', &char::from(code).to_string());
                jar.store_from_script(&url, &value);
                assert!(jar.is_empty(), "{value:?}");
            }
        }
        // HeaderMap already rejects most controls. HTAB is allowed.
        set(&jar, &url, &["a=1; Path=/\t", "b=2; Ignored=\t"]);
        assert_eq!(jar.script_header(&url), "a=1; b=2");
        jar.store_from_script(&url, "a=; Max-Age=0; Ignored=\x7f");
        assert_eq!(jar.script_header(&url), "a=1; b=2");
    }

    #[test]
    fn prefixes_require_explicit_attributes_for_http_and_script() {
        let jar = CookieJar::new();
        let url = Url::parse("https://example.test/").unwrap();
        let http = Url::parse("http://example.test/").unwrap();
        for field in [
            "__Host-a=x; Secure",
            "__Host-a=x; Secure; Path=/; Domain=example.test",
            "__hOSt-a=x; Secure; Path=/path",
            "__sEcUrE-a=x; Path=/",
            "__HTTP-a=x; Secure",
            "__Host-Http-a=x; Secure; Path=/",
        ] {
            set(&jar, &url, &[field]);
            jar.store_from_script(&url, field);
        }
        set(&jar, &http, &["__Secure-a=x; Secure"]);
        assert!(jar.is_empty());
        set(&jar, &url, &["__Host-Http-a=1; Secure; HttpOnly; Path=/"]);
        jar.store_from_script(&url, "__Host-b=2; Path=/; Secure");
        assert_eq!(
            jar.request_header(&url).unwrap(),
            "__Host-Http-a=1; __Host-b=2"
        );
        assert_eq!(jar.script_header(&url), "__Host-b=2");
    }

    #[test]
    fn stores_and_returns_matching_cookies() {
        let jar = CookieJar::new();
        let url = Url::parse("https://example.com/a/b").unwrap();
        set(
            &jar,
            &url,
            &[
                "a=1; Path=/",
                "b=2; Path=/other; Secure",
                "c=3; Domain=example.com; HttpOnly",
            ],
        );
        assert_eq!(jar.len(), 3);
        let header = jar.request_header(&url).unwrap();
        assert!(header.contains("a=1"), "{header}");
        assert!(header.contains("c=3"), "{header}");
        assert!(
            !header.contains("b=2"),
            "path mismatch must exclude b: {header}"
        );
        assert_eq!(
            jar.request_header(&Url::parse("https://other.example/").unwrap()),
            None
        );
    }

    #[test]
    fn expired_cookie_stays_deleted_across_checkpoints() {
        let jar = CookieJar::new();
        let url = Url::parse("https://example.test/one/page").unwrap();
        set(
            &jar,
            &url,
            &["first=1; Path=/", "second=2", "first=; Path=/; Max-Age=0"],
        );
        let restored = CookieJar::new();
        assert_eq!(restored.load_json(&jar.to_json()).unwrap(), 1);
        assert_eq!(restored.request_header(&url).as_deref(), Some("second=2"));
        assert_eq!(restored.entries()[0].domain, "example.test");
        assert_eq!(restored.entries()[0].path, "/one");
    }

    #[test]
    fn script_access_excludes_http_only_cookies() {
        let jar = CookieJar::new();
        let url = Url::parse("https://example.com/").unwrap();
        set(&jar, &url, &["seen=1", "secret=2; HttpOnly"]);
        assert_eq!(jar.script_header(&url), "seen=1");

        jar.store_from_script(&url, "mine=3; Path=/");
        jar.store_from_script(&url, "forged=4; HttpOnly");
        let visible = jar.script_header(&url);
        assert!(
            visible.contains("mine=3") && !visible.contains("forged"),
            "{visible}"
        );
        // Script-set cookies are sent with requests like any other.
        assert!(jar.request_header(&url).unwrap().contains("mine=3"));
    }

    #[test]
    fn protected_server_values_survive_script_writes() {
        let jar = CookieJar::new();
        let url = Url::parse("https://example.test/").unwrap();
        set(&jar, &url, &["server=original; HttpOnly; Path=/; Secure"]);
        jar.store_from_script(&url, "server=edited; Path=/; Secure");
        jar.store_from_script(&url, "server=; Max-Age=0; Path=/; Secure");
        assert!(jar.script_header(&url).is_empty());
        assert_eq!(jar.request_header(&url).as_deref(), Some("server=original"));
    }

    #[test]
    fn cookies_come_in_rfc_order_every_time() {
        let url = Url::parse("https://example.com/a/b/c").unwrap();
        for _ in 0..8 {
            let jar = CookieJar::new();
            let names = ["k", "e", "y", "s", "o", "r", "d", "x"];
            for name in names {
                jar.store_from_script(&url, &format!("{name}=1; Path=/"));
            }
            set(&jar, &url, &["deep=1; Path=/a/b", "deeper=1; Path=/a/b/c"]);
            jar.store_from_script(&Url::parse("https://sub.example.com/").unwrap(), "z=1");
            set(&jar, &url, &["wide=1; Domain=example.com; Path=/"]);
            let expected = "deeper=1; deep=1; k=1; e=1; y=1; s=1; o=1; r=1; d=1; x=1; wide=1";
            assert_eq!(jar.request_header(&url).unwrap(), expected);
            assert_eq!(jar.script_header(&url), expected);

            // Set again: it keeps its place. Deleted and set anew: it is
            // the newest.
            jar.store_from_script(&url, "e=2; Path=/");
            set(&jar, &url, &["k=; Max-Age=0; Path=/"]);
            jar.store_from_script(&url, "k=3; Path=/");
            assert_eq!(
                jar.script_header(&url),
                "deeper=1; deep=1; e=2; y=1; s=1; o=1; r=1; d=1; x=1; wide=1; k=3"
            );

            // A saved jar comes back in the same order.
            let copy = CookieJar::new();
            copy.load_json(&jar.to_json()).unwrap();
            assert_eq!(copy.script_header(&url), jar.script_header(&url));
            let names: Vec<String> = copy.entries().into_iter().map(|c| c.name).collect();
            assert_eq!(
                names,
                [
                    "e", "y", "s", "o", "r", "d", "x", "deep", "deeper", "z", "wide", "k"
                ]
            );
        }
    }
}
