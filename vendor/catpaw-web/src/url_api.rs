//! `URL` and `URLSearchParams` (<https://url.spec.whatwg.org/#api>).

use catpaw_js::{Exception, Fallible, ObjectId};
use url::form_urlencoded;
use url::{Position, Url};

use crate::generated::{
    self as web, StringSequenceSequenceOrStringStringRecordOrString as ParamsInit,
};
use crate::page::Cx;
use crate::{Web, platform_object};

pub struct UrlObject {
    url: Url,
    /// The web domain parser accepts ASCII A-labels that rust-url cannot
    /// represent. Keep their spelling separate from the parsed components.
    ascii_domain: Option<String>,
    /// The `searchParams` object, once script has asked for it.
    search_params: Option<ObjectId>,
}
platform_object!(UrlObject, URL);

pub struct SearchParamsObject {
    list: Vec<(String, String)>,
    /// The URL whose query this object edits, if it came from `url.searchParams`.
    url: Option<ObjectId>,
}
platform_object!(SearchParamsObject, URLSearchParams);

fn parse_query(query: &str) -> Vec<(String, String)> {
    form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect()
}

fn serialize_query(list: &[(String, String)]) -> String {
    form_urlencoded::Serializer::new(String::new())
        .extend_pairs(list)
        .finish()
}

// https://url.spec.whatwg.org/#concept-domain-parser
// In non-strict mode an all-ASCII domain is lowercased even if an xn--
// label fails ToASCII. Mask only those prefixes for rust-url so that it
// still checks forbidden bytes, numeric final labels, ports and paths.
// This representation is private to the script URL object.
fn ascii_domain(input: &str) -> Option<(String, String)> {
    let bytes = crate::net::percent_decode(input.as_bytes());
    if !bytes.is_ascii() {
        return None;
    }
    let domain = String::from_utf8(bytes).ok()?.to_ascii_lowercase();
    if !domain.split('.').any(|label| label.starts_with("xn--")) {
        return None;
    }
    // Re-encode nothing: a decoded percent or delimiter must never become
    // a second escape or alter the URL's authority during the retry.
    if domain.bytes().any(|b| {
        matches!(
            b,
            0..=32
                | 127
                | b'%'
                | b'#'
                | b'/'
                | b':'
                | b'<'
                | b'>'
                | b'?'
                | b'@'
                | b'['
                | b'\\'
                | b']'
                | b'^'
                | b'|'
        )
    }) {
        return None;
    }
    let masked = domain.replace("xn--", "xn__");
    Some((domain, masked))
}

fn parse_url(input: &str, base: Option<&str>) -> Option<UrlObject> {
    let base = match base {
        Some(base) => Some(parse_url(base, None)?),
        None => None,
    };
    let parse = |s: &str| {
        Url::options()
            .base_url(base.as_ref().map(|b| &b.url))
            .parse(s)
    };
    let result = parse(input);
    if base.as_ref().is_none_or(|b| b.ascii_domain.is_none()) && result.is_ok() {
        return Some(UrlObject {
            url: result.ok()?,
            ascii_domain: None,
            search_params: None,
        });
    }
    let input = input
        .trim_matches(|c| c <= ' ')
        .replace(['\t', '\n', '\r'], "");
    let (scheme, rest) = match input.split_once(':') {
        Some((scheme, rest))
            if scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.')) =>
        {
            (Some(scheme), rest)
        }
        _ => (None, input.as_str()),
    };
    let relative = scheme.is_none_or(|s| {
        base.as_ref()
            .is_some_and(|b| b.url.scheme().eq_ignore_ascii_case(s))
    });
    let after_slashes = rest.trim_start_matches(['/', '\\']);
    let slashes = rest.len() - after_slashes.len();
    // The special authority ignore slashes state also applies to a
    // network-path reference. rust-url can treat slash three as an empty
    // host when the scheme was inherited.
    if result.is_err()
        && scheme.is_none()
        && slashes > 2
        && let Some(base) = &base
        && matches!(base.url.scheme(), "ftp" | "http" | "https" | "ws" | "wss")
    {
        return parse_url(&format!("{}://{after_slashes}", base.url.scheme()), None);
    }
    let inherited = relative && slashes < 2;
    let (url, ascii_domain) = match result {
        Ok(url) => (url, base.filter(|_| inherited).and_then(|b| b.ascii_domain)),
        Err(url::ParseError::IdnaError) if !inherited => {
            let authority = after_slashes.split(['/', '\\', '?', '#']).next()?;
            let host_port = authority.rsplit('@').next()?;
            let host = host_port.split(':').next()?;
            let (domain, masked) = ascii_domain(host)?;
            let start = input.len() - after_slashes.len() + authority.len() - host_port.len();
            let mut retry = input.clone();
            retry.replace_range(start..start + host.len(), &masked);
            let url = parse(&retry).ok()?;
            if url.domain()? != masked {
                return None;
            }
            (url, Some(domain))
        }
        _ => return None,
    };
    Some(UrlObject {
        url,
        ascii_domain,
        search_params: None,
    })
}

impl UrlObject {
    fn hostname(&self) -> &str {
        self.ascii_domain
            .as_deref()
            .unwrap_or_else(|| url::quirks::hostname(&self.url))
    }

    fn host(&self) -> String {
        match &self.ascii_domain {
            Some(domain) => format!(
                "{}{}",
                domain,
                &self.url[Position::AfterHost..Position::AfterPort]
            ),
            None => url::quirks::host(&self.url).to_owned(),
        }
    }

    fn href(&self) -> String {
        match &self.ascii_domain {
            Some(domain) => format!(
                "{}{}{}",
                &self.url[..Position::BeforeHost],
                domain,
                &self.url[Position::AfterHost..]
            ),
            None => self.url.to_string(),
        }
    }

    // A hierarchical URL without an authority serializes a path starting
    // with "//" with a "/." prefix. This prefix is not part of the path.
    // Reparse only when a setter changes whether the prefix is necessary.
    fn set_pathname(&mut self, value: &str) {
        if self.url.cannot_be_a_base() {
            return;
        }
        let authority = self.url.has_authority();
        let escaped = self.url.path().starts_with("//");
        if value.is_empty() && authority && self.url.scheme() != "file" {
            self.url.set_path("");
        } else {
            url::quirks::set_pathname(&mut self.url, value);
        }
        if !authority && escaped != self.url.path().starts_with("//") {
            let prefix = if escaped { "" } else { "/." };
            let path = &self.url[Position::BeforePath..];
            if let Ok(url) = Url::parse(&format!("{}:{prefix}{path}", self.url.scheme())) {
                self.url = url;
            }
        }
    }

    fn set_host(&mut self, value: &str, hostname_only: bool) {
        let set = if hostname_only {
            url::quirks::set_hostname
        } else {
            url::quirks::set_host
        };
        let escaped = !self.url.has_authority() && self.url.path().starts_with("//");
        if set(&mut self.url, value).is_ok() {
            if escaped && self.url.has_authority() {
                let authority = &self.url[..Position::AfterPort];
                let path = &self.url[Position::BeforePath..];
                if let Ok(url) = Url::parse(&format!("{authority}{path}")) {
                    self.url = url;
                }
            }
            self.ascii_domain = None;
            return;
        }
        let value = value.replace(['\t', '\n', '\r'], "");
        let host = value
            .split([':', '/', '\\', '?', '#'])
            .next()
            .unwrap_or_default();
        if let Some((domain, masked)) = ascii_domain(host) {
            let end = host.len();
            let mut retry = value;
            retry.replace_range(..end, &masked);
            if set(&mut self.url, &retry).is_ok() {
                self.ascii_domain = Some(domain);
            }
        }
    }
}

fn invalid_url(input: &str) -> Exception {
    Exception::type_error(format!("'{input}' is not a valid URL"))
}

fn with_url<R>(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&mut UrlObject) -> R) -> Fallible<R> {
    cx.page.with::<UrlObject, _>(this, f)
}

/// Copies the URL's query into its `searchParams` object after the URL
/// changed.
fn sync_params_from_url(cx: &Cx<'_>, this: ObjectId) -> Fallible<()> {
    let (params, query) = with_url(cx, this, |u| {
        (
            u.search_params,
            u.url.query().unwrap_or_default().to_string(),
        )
    })?;
    if let Some(params) = params {
        let _ = cx
            .page
            .with::<SearchParamsObject, _>(params, |p| p.list = parse_query(&query));
    }
    Ok(())
}

/// Edits the URL with one of the `url::quirks` setters.
fn edit(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&mut Url)) -> Fallible<()> {
    with_url(cx, this, |u| f(&mut u.url))?;
    sync_params_from_url(cx, this)
}

fn read(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&Url) -> &str) -> Fallible<String> {
    with_url(cx, this, |u| f(&u.url).to_string())
}

impl web::URLImpl for Web {
    fn create_object_url(cx: &mut Cx<'_>, obj: ObjectId) -> Fallible<String> {
        crate::file_api::create_object_url(cx, obj)
    }

    fn revoke_object_url(cx: &mut Cx<'_>, url: String) -> Fallible<()> {
        crate::file_api::revoke_object_url(cx.page, &url);
        Ok(())
    }

    fn parse(cx: &mut Cx<'_>, url: String, base: Option<String>) -> Fallible<Option<ObjectId>> {
        Ok(parse_url(&url, base.as_deref()).map(|url| cx.page.alloc(url)))
    }

    fn can_parse(_cx: &mut Cx<'_>, url: String, base: Option<String>) -> Fallible<bool> {
        Ok(parse_url(&url, base.as_deref()).is_some())
    }

    fn href(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        with_url(cx, this, |u| u.href())
    }

    fn set_href(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        let parsed = parse_url(&value, None).ok_or_else(|| invalid_url(&value))?;
        with_url(cx, this, |u| {
            u.url = parsed.url;
            u.ascii_domain = parsed.ascii_domain;
        })?;
        sync_params_from_url(cx, this)
    }

    fn origin(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        with_url(cx, this, |u| {
            if u.ascii_domain.is_some() && u.url.scheme() != "file" {
                format!("{}://{}", u.url.scheme(), u.host())
            } else {
                url::quirks::origin(&u.url)
            }
        })
    }

    fn protocol(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        read(cx, this, url::quirks::protocol)
    }

    fn set_protocol(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        edit(cx, this, |u| {
            let _ = url::quirks::set_protocol(u, &value);
        })
    }

    fn username(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        read(cx, this, url::quirks::username)
    }

    fn set_username(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        edit(cx, this, |u| {
            let _ = url::quirks::set_username(u, &value);
        })
    }

    fn password(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        read(cx, this, url::quirks::password)
    }

    fn set_password(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        edit(cx, this, |u| {
            let _ = url::quirks::set_password(u, &value);
        })
    }

    fn host(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        with_url(cx, this, |u| u.host())
    }

    fn set_host(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        with_url(cx, this, |u| u.set_host(&value, false))
    }

    fn hostname(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        with_url(cx, this, |u| u.hostname().to_owned())
    }

    fn set_hostname(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        with_url(cx, this, |u| u.set_host(&value, true))
    }

    fn port(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        read(cx, this, url::quirks::port)
    }

    fn set_port(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        edit(cx, this, |u| {
            // Only the empty string clears the port. Nonempty input that
            // disappears during preprocessing supplies no digits.
            if value.is_empty() || !value.trim_matches(['\t', '\n', '\r']).is_empty() {
                let _ = url::quirks::set_port(u, &value);
            }
        })
    }

    fn pathname(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        read(cx, this, url::quirks::pathname)
    }

    fn set_pathname(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        with_url(cx, this, |u| u.set_pathname(&value))
    }

    fn search(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        read(cx, this, url::quirks::search)
    }

    fn set_search(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        edit(cx, this, |u| url::quirks::set_search(u, &value))
    }

    fn search_params(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
        let (existing, query) = with_url(cx, this, |u| {
            (
                u.search_params,
                u.url.query().unwrap_or_default().to_string(),
            )
        })?;
        if let Some(id) = existing.filter(|&id| cx.page.object_exists(id)) {
            return Ok(id);
        }
        let params = cx.page.alloc(SearchParamsObject {
            list: parse_query(&query),
            url: Some(this),
        });
        with_url(cx, this, |u| u.search_params = Some(params))?;
        Ok(params)
    }

    fn hash(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        read(cx, this, url::quirks::hash)
    }

    fn set_hash(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        edit(cx, this, |u| url::quirks::set_hash(u, &value))
    }

    fn to_json(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        with_url(cx, this, |u| u.href())
    }

    fn constructor(cx: &mut Cx<'_>, url: String, base: Option<String>) -> Fallible<ObjectId> {
        let parsed = parse_url(&url, base.as_deref()).ok_or_else(|| invalid_url(&url))?;
        Ok(cx.page.alloc(parsed))
    }
}

/// The `application/x-www-form-urlencoded` form of a `URLSearchParams`.
pub(crate) fn serialized_params(cx: &Cx<'_>, this: ObjectId) -> Fallible<String> {
    with_params(cx, this, |list| serialize_query(list))
}

fn with_params<R>(
    cx: &Cx<'_>,
    this: ObjectId,
    f: impl FnOnce(&mut Vec<(String, String)>) -> R,
) -> Fallible<R> {
    cx.page
        .with::<SearchParamsObject, _>(this, |p| f(&mut p.list))
}

/// Edits the list and writes it back to the associated URL's query.
fn update<R>(
    cx: &Cx<'_>,
    this: ObjectId,
    f: impl FnOnce(&mut Vec<(String, String)>) -> R,
) -> Fallible<R> {
    let (result, url, query) = cx.page.with::<SearchParamsObject, _>(this, |p| {
        let result = f(&mut p.list);
        (result, p.url, serialize_query(&p.list))
    })?;
    if let Some(url) = url {
        // The URL object may be gone already; the list then stands alone.
        let _ = cx.page.with::<UrlObject, _>(url, |u| {
            u.url
                .set_query((!query.is_empty()).then_some(query.as_str()));
        });
    }
    Ok(result)
}

impl web::URLSearchParamsImpl for Web {
    fn size(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        with_params(cx, this, |list| list.len() as u32)
    }

    fn append(cx: &mut Cx<'_>, this: ObjectId, name: String, value: String) -> Fallible<()> {
        update(cx, this, |list| list.push((name, value)))
    }

    fn delete(
        cx: &mut Cx<'_>,
        this: ObjectId,
        name: String,
        value: Option<String>,
    ) -> Fallible<()> {
        update(cx, this, |list| {
            list.retain(|(n, v)| !(*n == name && value.as_ref().is_none_or(|x| x == v)));
        })
    }

    fn get(cx: &mut Cx<'_>, this: ObjectId, name: String) -> Fallible<Option<String>> {
        with_params(cx, this, |list| {
            list.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| v.clone())
        })
    }

    fn get_all(cx: &mut Cx<'_>, this: ObjectId, name: String) -> Fallible<Vec<String>> {
        with_params(cx, this, |list| {
            list.iter()
                .filter(|(n, _)| *n == name)
                .map(|(_, v)| v.clone())
                .collect()
        })
    }

    fn has(cx: &mut Cx<'_>, this: ObjectId, name: String, value: Option<String>) -> Fallible<bool> {
        with_params(cx, this, |list| {
            list.iter()
                .any(|(n, v)| *n == name && value.as_ref().is_none_or(|x| x == v))
        })
    }

    fn set(cx: &mut Cx<'_>, this: ObjectId, name: String, value: String) -> Fallible<()> {
        update(cx, this, |list| {
            match list.iter().position(|(n, _)| *n == name) {
                Some(first) => {
                    list[first].1 = value;
                    let mut index = 0;
                    list.retain(|(n, _)| {
                        let keep = index <= first || *n != name;
                        index += 1;
                        keep
                    });
                }
                None => list.push((name, value)),
            }
        })
    }

    fn sort(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        update(cx, this, |list| {
            // Stable, by the names' UTF-16 code units.
            list.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
        })
    }

    fn constructor(cx: &mut Cx<'_>, init: ParamsInit) -> Fallible<ObjectId> {
        let list = match init {
            ParamsInit::StringSequenceSequence(pairs) => {
                let mut list = Vec::with_capacity(pairs.len());
                for pair in pairs {
                    let [name, value] = <[String; 2]>::try_from(pair).map_err(|_| {
                        Exception::type_error("Each pair must contain exactly two strings")
                    })?;
                    list.push((name, value));
                }
                list
            }
            ParamsInit::StringStringRecord(record) => record,
            ParamsInit::String(s) => parse_query(s.strip_prefix('?').unwrap_or(&s)),
        };
        Ok(cx.page.alloc(SearchParamsObject { list, url: None }))
    }

    fn iterate(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<(String, String)>> {
        with_params(cx, this, |list| list.clone())
    }

    fn stringify(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        with_params(cx, this, |list| serialize_query(list))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_round_trip() {
        let list = parse_query("a=1&b=x+y&a=%E4%B8%AD");
        assert_eq!(
            list,
            vec![
                ("a".to_string(), "1".to_string()),
                ("b".to_string(), "x y".to_string()),
                ("a".to_string(), "中".to_string()),
            ]
        );
        assert_eq!(serialize_query(&list), "a=1&b=x+y&a=%E4%B8%AD");
    }

    #[test]
    fn ascii_domains_do_not_require_valid_punycode() {
        let mut url = parse_url("../x", Some("https://user:pw@%58N--a:9443/a/")).unwrap();
        assert_eq!(url.href(), "https://user:pw@xn--a:9443/x");
        assert_eq!(url.host(), "xn--a:9443");
        url.set_host("XN--0.pt", true);
        assert_eq!(url.hostname(), "xn--0.pt");
        url.set_host("example.org:443", false);
        assert_eq!(url.href(), "https://user:pw@example.org/x");
        let other = parse_url("//xn__a", Some("http://xn--a/")).unwrap();
        assert_eq!(other.href(), "http://xn__a/");
        for host in [
            "xn--a%2f",
            "xn--a%252f",
            "xn--a.23",
            "xn--a.é",
            "a\u{200d}b",
        ] {
            assert!(
                parse_url(&format!("https://{host}/"), None).is_none(),
                "{host}"
            );
        }
    }

    #[test]
    fn authority_and_path_separators() {
        let url = parse_url(r"///\\Host/a", Some("https://example.test/")).unwrap();
        assert_eq!(url.href(), "https://host/a");
        let mut url = parse_url("demo:/p?q#f", None).unwrap();
        url.set_pathname("//x");
        assert_eq!(url.href(), "demo:/.//x?q#f");
        assert_eq!(url.url.path(), "//x");
        url.set_pathname("y");
        assert_eq!(url.href(), "demo:/y?q#f");
        url.set_pathname("//x");
        url.set_host("host:88", false);
        assert_eq!(url.href(), "demo://host:88//x?q#f");
        url.set_pathname("");
        assert_eq!(url.href(), "demo://host:88?q#f");
        let mut url = parse_url("https://host/a", None).unwrap();
        url.set_pathname("");
        assert_eq!(url.href(), "https://host/");
    }

    #[test]
    fn resolves_against_base() {
        let url = parse_url("../x?q=1", Some("https://example.com/a/b/c")).unwrap();
        assert_eq!(url.href(), "https://example.com/a/x?q=1");
        assert!(parse_url("/relative", None).is_none());
        assert!(parse_url("x", Some("not a url")).is_none());
    }
}

/// Origin comparisons are schemeful. Ports are part of the origin but
/// not the site. IP literals are compared as hosts, never as DNS labels.
pub fn origin_keys(url: &Url) -> Option<(String, String)> {
    let origin = url.origin();
    let url::Origin::Tuple(scheme, host, _) = &origin else {
        return None;
    };
    let host = match host {
        url::Host::Domain(domain) => psl::domain_str(domain).unwrap_or(domain).to_owned(),
        ip => ip.to_string(),
    };
    Some((origin.ascii_serialization(), format!("{scheme}://{host}")))
}
