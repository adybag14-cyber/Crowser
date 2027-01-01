//! Cookie Store access for the current document. All network reads go
//! through the same script-visible filter used by document.cookie.
use crate::page::PageState;
use catpaw_js::{Exception, Fallible};
use url::Url;

pub(crate) fn contains_cookie_ctl(field: &str) -> bool {
    field.bytes().any(|b| matches!(b, 0..=8 | 10..=31 | 127))
}

pub struct Change {
    pub name: String,
    pub value: String,
    pub domain: Option<String>,
    pub path: String,
    pub same_site: String,
    pub max_age: Option<i64>,
}

fn scope(page: &PageState) -> Fallible<Url> {
    let url = page.url.borrow().clone();
    if page.storage_denied
        || page.config.sandbox_origin
        || !page.storage_api_available()
        || !matches!(url.scheme(), "http" | "https")
    {
        return Err(Exception::security("No document cookie origin"));
    }
    Ok(url)
}

pub fn entries(page: &PageState, input: Option<&str>) -> Fallible<Vec<(String, String)>> {
    let mut url = scope(page)?;
    url.set_fragment(None);
    if let Some(input) = input {
        let mut candidate = page
            .base_url()
            .join(input)
            .map_err(|_| Exception::type_error("Invalid cookie URL"))?;
        candidate.set_fragment(None);
        if candidate.origin() != url.origin() || candidate != url {
            return Err(Exception::type_error(
                "The URL must identify the current document",
            ));
        }
    }
    if let Some(net) = page.net() {
        let value = net.cookies_for(&url);
        return Ok(value
            .split("; ")
            .filter(|field| !field.is_empty())
            .map(|field| {
                let (k, v) = field.split_once('=').unwrap_or(("", field));
                (k.to_owned(), v.to_owned())
            })
            .collect());
    }
    Ok(page
        .document_state
        .borrow()
        .cookies
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect())
}

pub fn set(page: &PageState, change: Change) -> Fallible<()> {
    let url = scope(page)?;
    let Change {
        name,
        value,
        domain,
        path,
        same_site,
        max_age,
    } = change;
    let bad = || Exception::type_error("Invalid cookie attributes");
    let invalid = |s: &str| contains_cookie_ctl(s) || s.contains(';');
    let lower = name.to_ascii_lowercase();
    if invalid(&name)
        || invalid(&value)
        || name.contains('=')
        || name.len() + value.len() > 4096
        || lower.starts_with("__http-")
        || lower.starts_with("__host-http-")
        || (name.is_empty() && (value.contains('=') || value.is_empty()))
        || !matches!(same_site.as_str(), "strict" | "lax" | "none")
    {
        return Err(bad());
    }
    let path = if path.is_empty() {
        url.path()
            .rsplit_once('/')
            .map(|(dir, _)| dir)
            .filter(|p| !p.is_empty())
            .unwrap_or("/")
    } else {
        path.as_str()
    };
    if invalid(path)
        || !path.starts_with('/')
        || path.len() > 1024
        || (lower.starts_with("__host-") && (domain.is_some() || path != "/"))
    {
        return Err(bad());
    }
    let mut field = format!("{name}={value}; Path={path}; Secure; SameSite={same_site}");
    if let Some(domain) = domain {
        let original = url.host_str().ok_or_else(bad)?;
        if domain.starts_with('.') || domain.is_empty() || invalid(&domain) {
            return Err(bad());
        }
        let normalized = url::Host::parse(&domain).map_err(|_| bad())?.to_string();
        if normalized.len() > 1024
            || (normalized != original
                && (!original
                    .strip_suffix(normalized.as_str())
                    .is_some_and(|prefix| prefix.ends_with('.'))
                    || psl::domain_str(&normalized).is_none()
                    || psl::domain_str(&normalized) != psl::domain_str(original)))
        {
            return Err(bad());
        }
        field.push_str("; Domain=");
        field.push_str(&normalized);
    }
    if let Some(age) = max_age {
        field.push_str(&format!("; Max-Age={age}"))
    }
    if let Some(net) = page.net() {
        net.set_cookie(&url, &field);
    } else {
        // The no-network document keeps the same in-memory name/value
        // fallback as Document.cookie, without changing other origins.
        let mut doc = page.document_state.borrow_mut();
        if max_age.is_some_and(|n| n <= 0) {
            doc.cookies.shift_remove(&name);
        } else if url.path() == path
            || url
                .path()
                .strip_prefix(path)
                .is_some_and(|tail| path.ends_with('/') || tail.starts_with('/'))
        {
            doc.cookies.insert(name, value);
        }
    }
    Ok(())
}
