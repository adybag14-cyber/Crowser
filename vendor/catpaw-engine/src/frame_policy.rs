//! Navigation response checks for nested documents.
//! https://w3c.github.io/webappsec-csp/#frame-ancestors-navigation-response
//! https://html.spec.whatwg.org/#the-x-frame-options-header
use crate::page::DocumentInfo;
use std::collections::HashSet;
use url::Url;

/// None denotes an opaque ancestor. Popups have no embedding ancestors.
pub(crate) fn allowed(info: &DocumentInfo, ancestors: &[Option<Url>]) -> bool {
    if ancestors.is_empty() {
        return true;
    }
    let mut enforced = false;
    for (name, value) in &info.headers {
        if !name.eq_ignore_ascii_case("content-security-policy") {
            continue;
        }
        for policy in value.split(',') {
            // Multiple policies intersect. Within one policy the first
            // occurrence wins. Default-src never substitutes for this directive.
            for directive in policy.split(';') {
                let mut fields = directive.split_ascii_whitespace();
                if !fields
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("frame-ancestors"))
                {
                    continue;
                }
                enforced = true;
                if !ancestors.iter().all(|a| {
                    a.as_ref().is_some_and(|origin| {
                        fields
                            .clone()
                            .any(|source| matches_origin(source, &info.url, origin))
                    })
                }) {
                    return false;
                }
                break;
            }
        }
    }
    // An enforced frame-ancestors directive takes precedence over XFO.
    if enforced {
        return true;
    }
    let options: HashSet<_> = info
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("x-frame-options"))
        .flat_map(|(_, v)| v.split(',').map(|token| token.trim().to_ascii_lowercase()))
        .collect();
    if options.len() > 1 {
        return !["sameorigin", "deny", "allowall"]
            .iter()
            .any(|v| options.contains(*v));
    }
    if options.contains("deny") {
        return false;
    }
    !options.contains("sameorigin")
        || ancestors.iter().all(|a| {
            a.as_ref()
                .is_some_and(|url| url.origin() == info.url.origin())
        })
}

fn scheme_matches(source: &str, actual: &str) -> bool {
    source.eq_ignore_ascii_case(actual)
        || (source.eq_ignore_ascii_case("http") && actual == "https")
}

fn matches_origin(source: &str, response: &Url, ancestor: &Url) -> bool {
    if source.eq_ignore_ascii_case("'self'") {
        return ancestor.origin() == response.origin()
            || (response.scheme() == "http"
                && ancestor.scheme() == "https"
                && response.host() == ancestor.host()
                && response.port() == ancestor.port());
    }
    if source == "*" {
        return matches!(ancestor.scheme(), "http" | "https")
            || ancestor.scheme() == response.scheme();
    }
    if let Some(scheme) = source.strip_suffix(':') {
        return scheme_matches(scheme, ancestor.scheme());
    }
    let (scheme, host_port) = source
        .split_once("://")
        .unwrap_or((response.scheme(), source));
    if !scheme_matches(scheme, ancestor.scheme()) {
        return false;
    }
    // Only the origin, not the full URL of the embedding document, is
    // supplied to source matching. A non-root path cannot match it.
    let host_port = host_port.strip_suffix('/').unwrap_or(host_port);
    if host_port.is_empty() || host_port.contains(['/', '\\', '@', '?', '#']) {
        return false;
    }
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, Some(port)),
        _ => (host_port, None),
    };
    let Some(actual) = ancestor.host_str() else {
        return false;
    };
    let domain = host.to_ascii_lowercase();
    let host_matches = if let Some(suffix) = domain.strip_prefix("*.") {
        !suffix.is_empty()
            && actual
                .strip_suffix(suffix)
                .is_some_and(|label| label.ends_with('.') && label.len() > 1)
    } else {
        domain == "*" || actual == domain
    };
    if !host_matches {
        return false;
    }
    match port {
        None => ancestor.port().is_none(),
        Some("*") => true,
        Some(value) => {
            !value.is_empty()
                && value.bytes().all(|c| c.is_ascii_digit())
                && value.parse::<u16>().is_ok_and(|port| {
                    ancestor.port_or_known_default() == Some(port)
                        || (port == 80
                            && scheme.eq_ignore_ascii_case("http")
                            && ancestor.scheme() == "https"
                            && ancestor.port().is_none())
                })
        }
    }
}
