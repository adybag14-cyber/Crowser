//! Subresource policy for documents and workers. An insecure ancestor
//! does not remove a secure descendant's restrictions, or vice versa.
//! See https://www.w3.org/TR/mixed-content/#algorithms
use crate::{page::PageState, window::is_secure};
use url::{Host, Url};

fn own(page: &PageState) -> bool {
    let Ok(url) = page.url.try_borrow() else {
        return true;
    };
    if is_secure(&url) {
        return true;
    }
    matches!(url.scheme(), "about" | "blob" | "data")
        && page
            .channels
            .origin
            .as_deref()
            .and_then(|origin| Url::parse(origin).ok())
            .is_some_and(|origin| is_secure(&origin))
}

pub(crate) fn restricted(page: &PageState) -> bool {
    if own(page) {
        return true;
    }
    let Some(mut id) = page.frames.id() else {
        return false;
    };
    let tree = page.frames.tree();
    let Ok(tree) = tree.try_borrow() else {
        return true;
    };
    while let Some(parent) = tree.parent_of(id) {
        if let Some(active) = tree.active_document(parent)
            && own(&active)
        {
            return true;
        }
        id = parent;
    }
    false
}

pub(crate) fn insecure(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "ws") && !is_secure(url)
}

pub fn blocked(page: &PageState, url: &Url) -> bool {
    insecure(url) && restricted(page)
}

#[derive(Clone, Copy)]
pub(crate) enum Policy {
    Open,
    Block,
    Upgrade,
    ExplicitUpgrade,
}

impl Policy {
    pub(crate) fn for_destination(page: &PageState, dest: &str) -> Self {
        if crate::csp::upgrades_insecure_requests(page) {
            return Self::ExplicitUpgrade;
        }
        if !restricted(page) {
            return Self::Open;
        }
        if matches!(dest, "audio" | "video" | "image") {
            Self::Upgrade
        } else {
            Self::Block
        }
    }

    /// Applied before origin comparison, preflight, and cache lookup
    /// at the beginning of each hop. Never fall back to plaintext.
    pub(crate) fn apply(self, url: &mut Url) -> Result<(), String> {
        if matches!(self, Self::Open) || !insecure(url) {
            return Ok(());
        }
        // Unlike passive mixed-content autoupgrades, an enforcing
        // upgrade-insecure-requests directive also covers IP literals.
        if matches!(self, Self::ExplicitUpgrade) {
            let scheme = if url.scheme() == "ws" { "wss" } else { "https" };
            return url
                .set_scheme(scheme)
                .map_err(|_| "Cannot upgrade insecure URL".into());
        }
        if matches!(self, Self::Upgrade)
            && url.scheme() == "http"
            && matches!(url.host(), Some(Host::Domain(_)))
            && url.set_scheme("https").is_ok()
        {
            return Ok(());
        }
        Err("Blocked mixed content".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upgrades_keep_nondefault_ports_and_do_not_fall_back() {
        let mut url = Url::parse("http://img.example.test:8081/a?b=c").unwrap();
        Policy::Upgrade.apply(&mut url).unwrap();
        assert_eq!(url.as_str(), "https://img.example.test:8081/a?b=c");
        let mut standard = Url::parse("http://img.example.test:80/a").unwrap();
        Policy::Upgrade.apply(&mut standard).unwrap();
        assert_eq!(standard.port_or_known_default(), Some(443));
        let mut ip = Url::parse("http://192.0.2.4/i").unwrap();
        assert!(Policy::Upgrade.apply(&mut ip).is_err());
        assert!(Policy::Block.apply(&mut ip).is_err());
        assert!(Policy::Open.apply(&mut ip).is_ok());
    }
    #[test]
    fn secure_and_loopback_requests_keep_their_urls() {
        for u in [
            "http://localhost:8000/",
            "http://127.0.0.1/",
            "ws://[::1]/",
            "https://site.example.test/",
            "data:,a",
        ] {
            let mut url = Url::parse(u).unwrap();
            Policy::Block.apply(&mut url).unwrap();
            Policy::Upgrade.apply(&mut url).unwrap();
            assert_eq!(url.as_str(), u);
        }
        for u in ["ws://sub.example.test/", "http://example.test/"] {
            assert!(Policy::Block.apply(&mut Url::parse(u).unwrap()).is_err());
        }
    }
}
