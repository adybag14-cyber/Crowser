//! Which referrer a request carries
//! (<https://w3c.github.io/webappsec-referrer-policy/#determine-requests-referrer>).
//! The network host sends what is decided here as it is.

use url::Url;

use crate::generated::ReferrerPolicy;
use crate::page::PageState;

/// The initiating document's referrer and policy travel with a
/// navigation. The target may be a different frame, which has its own
/// (unrelated) URL and policy. Never derive these from that target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationReferrer {
    source: Option<Url>,
    policy: ReferrerPolicy,
}

impl NavigationReferrer {
    /// A host navigation with no document policy override.
    pub fn new(source: Option<Url>) -> Self {
        Self {
            source,
            policy: ReferrerPolicy::Empty,
        }
    }

    pub(crate) fn policy(&self) -> ReferrerPolicy {
        self.policy
    }

    pub(crate) fn with_policy(source: Option<Url>, policy: ReferrerPolicy) -> Self {
        Self { source, policy }
    }

    pub(crate) fn from_document(page: &PageState, link: Option<catpaw_dom::NodeId>) -> Self {
        let policy = link
            .and_then(|id| {
                let dom = page.dom.borrow();
                if dom.attr(id, "rel").is_some_and(|tokens| {
                    tokens
                        .split_ascii_whitespace()
                        .any(|v| v.eq_ignore_ascii_case("noreferrer"))
                }) {
                    return Some(ReferrerPolicy::NoReferrer);
                }
                from_token(&dom.attr(id, "referrerpolicy")?.to_ascii_lowercase())
            })
            .or(page.scripts.document_policy.get())
            .unwrap_or(ReferrerPolicy::Empty);
        let source = page.url.borrow().clone();
        Self::with_policy(Some(source), policy)
    }

    /// The value to use for this hop, for both HTTP and document.referrer.
    pub fn for_target(&self, target: &Url) -> Option<Url> {
        let source = self.source.as_ref()?;
        determine(
            self.policy,
            source,
            if target.scheme() == "about" {
                source
            } else {
                target
            },
        )
    }

    /// A redirect starts with only the information still in the request.
    /// A subsequent change of policy cannot restore an omitted path.
    pub fn redirect<'a>(&mut self, previous: &Url, headers: impl Iterator<Item = &'a str>) {
        self.source = self.for_target(previous);
        for header in headers {
            if let Some(policy) = from_header(header) {
                self.policy = policy;
            }
        }
    }
}

/// The referrer for a request to `target` from `source` under `policy`;
/// `None` means no `Referer` header at all.
pub(crate) fn determine(policy: ReferrerPolicy, source: &Url, target: &Url) -> Option<Url> {
    if !matches!(source.scheme(), "http" | "https") {
        return None;
    }
    let mut full = source.clone();
    full.set_fragment(None);
    let _ = full.set_username("");
    let _ = full.set_password(None);
    let origin_only = Url::parse(&format!("{}/", source.origin().ascii_serialization())).ok()?;
    // A very long referrer is cut down to its origin.
    let full = if full.as_str().len() > 4096 {
        origin_only.clone()
    } else {
        full
    };
    let same_origin = source.origin() == target.origin();
    let downgrade = crate::window::is_secure(source) && !crate::window::is_secure(target);
    match policy {
        ReferrerPolicy::NoReferrer => None,
        ReferrerPolicy::UnsafeUrl => Some(full),
        ReferrerPolicy::Origin => Some(origin_only),
        ReferrerPolicy::SameOrigin => same_origin.then_some(full),
        ReferrerPolicy::OriginWhenCrossOrigin => Some(if same_origin { full } else { origin_only }),
        ReferrerPolicy::StrictOrigin => (!downgrade).then_some(origin_only),
        ReferrerPolicy::NoReferrerWhenDowngrade => (!downgrade).then_some(full),
        ReferrerPolicy::Empty | ReferrerPolicy::StrictOriginWhenCrossOrigin => {
            if same_origin {
                Some(full)
            } else if downgrade {
                None
            } else {
                Some(origin_only)
            }
        }
    }
}

/// The policy a token names, if it names one.
pub(crate) fn from_token(token: &str) -> Option<ReferrerPolicy> {
    Some(match token {
        "no-referrer" => ReferrerPolicy::NoReferrer,
        "no-referrer-when-downgrade" => ReferrerPolicy::NoReferrerWhenDowngrade,
        "same-origin" => ReferrerPolicy::SameOrigin,
        "origin" => ReferrerPolicy::Origin,
        "strict-origin" => ReferrerPolicy::StrictOrigin,
        "origin-when-cross-origin" => ReferrerPolicy::OriginWhenCrossOrigin,
        "strict-origin-when-cross-origin" => ReferrerPolicy::StrictOriginWhenCrossOrigin,
        "unsafe-url" => ReferrerPolicy::UnsafeUrl,
        _ => return None,
    })
}

/// The policy a `Referrer-Policy` header sets: the last token that names
/// one (<https://w3c.github.io/webappsec-referrer-policy/#parse-referrer-policy-from-header>).
pub(crate) fn from_header(value: &str) -> Option<ReferrerPolicy> {
    value
        .split(',')
        .filter_map(|token| from_token(&token.trim_matches([' ', '\t']).to_ascii_lowercase()))
        .next_back()
}

/// A later meta policy affects subsequent requests. Removing the element
/// does not restore the previous policy.
pub(crate) fn meta(page: &PageState, node: catpaw_dom::NodeId) {
    let d = page.dom.borrow();
    if !d.is_html_element(node, "meta")
        || !d.is_connected(node)
        || d.root_of(node) != d.document()
        || !d
            .attr(node, "name")
            .is_some_and(|v| v.eq_ignore_ascii_case("referrer"))
    {
        return;
    }
    let Some(value) = d.attr(node, "content") else {
        return;
    };
    let policy = match value.trim_ascii().to_ascii_lowercase().as_str() {
        "never" => Some(ReferrerPolicy::NoReferrer),
        "always" => Some(ReferrerPolicy::UnsafeUrl),
        "default" => Some(ReferrerPolicy::StrictOriginWhenCrossOrigin),
        "origin-when-crossorigin" => Some(ReferrerPolicy::OriginWhenCrossOrigin),
        token => from_token(token),
    };
    if let Some(policy) = policy {
        page.scripts.document_policy.set(Some(policy));
    }
}

/// The referrer of a request the document makes on its own behalf (a
/// script, a style sheet), under the default policy.
pub(crate) fn for_document(page: &PageState, target: &Url) -> Option<Url> {
    determine(
        page.scripts
            .document_policy
            .get()
            .unwrap_or(ReferrerPolicy::Empty),
        &page.url.borrow(),
        target,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn redirects_keep_removed_information_out_of_later_hops() {
        let home = url("https://a.test/dir/page?q=1#frag");
        let other = url("https://b.test/page");
        let mut r = NavigationReferrer::new(Some(home.clone()));
        r.redirect(&other, ["same-origin", "unsafe-url"].into_iter());
        assert_eq!(r.for_target(&home), Some(url("https://a.test/")));
        r.redirect(&home, ["no-referrer"].into_iter());
        r.redirect(&other, ["unsafe-url"].into_iter());
        assert!(r.for_target(&home).is_none());
    }

    #[test]
    fn policies_decide_the_referrer() {
        let page = url("https://a.test/dir/page.html?q=1#frag");
        let same = url("https://a.test/other");
        let other = url("https://b.test/x");
        let http = url("http://b.test/x");
        let full = "https://a.test/dir/page.html?q=1";
        let as_str = |r: Option<Url>| r.map(|u| u.to_string());
        assert_eq!(
            as_str(determine(ReferrerPolicy::Empty, &page, &same)).as_deref(),
            Some(full)
        );
        assert_eq!(
            as_str(determine(ReferrerPolicy::Empty, &page, &other)).as_deref(),
            Some("https://a.test/")
        );
        assert_eq!(determine(ReferrerPolicy::Empty, &page, &http), None);
        assert_eq!(determine(ReferrerPolicy::NoReferrer, &page, &same), None);
        assert_eq!(
            as_str(determine(ReferrerPolicy::UnsafeUrl, &page, &http)).as_deref(),
            Some(full)
        );
        assert_eq!(
            as_str(determine(ReferrerPolicy::Origin, &page, &same)).as_deref(),
            Some("https://a.test/")
        );
        assert_eq!(determine(ReferrerPolicy::SameOrigin, &page, &other), None);
        assert_eq!(
            as_str(determine(
                ReferrerPolicy::NoReferrerWhenDowngrade,
                &page,
                &other
            ))
            .as_deref(),
            Some(full)
        );
        assert_eq!(
            from_header("bogus, no-referrer, unsafe-url,nonsense"),
            Some(ReferrerPolicy::UnsafeUrl)
        );
        assert_eq!(from_header("nonsense"), None);
    }
}
