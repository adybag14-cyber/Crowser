//! Script URL navigations run as a task of the target document. The
//! navigation source is never passed to the network or persisted as a URL.
use crate::{NavigationRequest, event_loop, frames::FrameId, page::PageState};
use catpaw_js::Value;
use url::Url;

fn allows(policy: &str) -> bool {
    for entry in policy.split(',') {
        let mut scripts = None;
        let mut elements = None;
        let mut fallback = None;
        for part in entry.split(';') {
            let mut words = part.split_ascii_whitespace();
            let Some(key) = words.next() else {
                continue;
            };
            let slot = match key.to_ascii_lowercase().as_str() {
                "default-src" => &mut fallback,
                "script-src" => &mut scripts,
                "script-src-elem" => &mut elements,
                "require-trusted-types-for" => return false,
                _ => continue,
            };
            if slot.is_some() {
                continue;
            }
            let mut allow = false;
            let mut constrained = false;
            for word in words {
                let token = word.to_ascii_lowercase();
                allow |= token == "'unsafe-inline'";
                constrained |= token == "'strict-dynamic'"
                    || ["'nonce-", "'sha256-", "'sha384-", "'sha512-"]
                        .iter()
                        .any(|prefix| token.starts_with(prefix));
            }
            *slot = Some(allow && !constrained);
        }
        if elements.or(scripts).or(fallback) == Some(false) {
            return false;
        }
    }
    true
}

pub(crate) fn apply_policy(page: &PageState, policy: &str) {
    if !allows(policy) {
        page.scripts.script_url_blocked.set(true);
    }
}

fn permitted(page: &PageState) -> bool {
    if page.config.sandbox_scripts
        || page.config.sandbox_origin
        || page.scripts.script_url_blocked.get()
    {
        return false;
    }
    let dom = page.dom.borrow();
    let allowed = dom.descendants(dom.document()).all(|id| {
        !dom.is_html_element(id, "meta")
            || !dom
                .attr(id, "http-equiv")
                .is_some_and(|v| v.eq_ignore_ascii_case("content-security-policy"))
            || dom.attr(id, "content").is_none_or(allows)
    });
    if !allowed {
        page.scripts.script_url_blocked.set(true);
    }
    allowed
}

pub(crate) fn supersede(page: &PageState) -> u64 {
    let value = page.scripts.script_url_sequence.get().wrapping_add(1);
    page.scripts.script_url_sequence.set(value);
    value
}

pub(crate) fn queue(page: &PageState, url: &Url) {
    if url.scheme() != "javascript" || !permitted(page) {
        return;
    }
    let source = crate::net::percent_decode(url[url::Position::BeforePath..].as_bytes());
    let script = String::from_utf8_lossy(&source).into_owned();
    let generation = supersede(page);
    event_loop::queue_task(page, "script URL", move |cx| {
        let current = |page: &PageState| {
            page.scripts.script_url_sequence.get() == generation
                && page.navigation.borrow().is_none()
                && page.frames.id().is_some_and(|id| {
                    let tree = page.frames.tree();
                    let tree = tree.borrow();
                    tree.contains(id)
                        && tree
                            .active_document(id)
                            .is_some_and(|active| std::ptr::eq(&*active, page))
                })
        };
        if !current(cx.page) || !permitted(cx.page) {
            return;
        }
        let base = cx.page.base_url();
        match cx.script.eval_script(&script, base.as_str(), 1) {
            Ok(Value::String(markup)) if current(cx.page) => {
                let original = cx.page.url.borrow().clone();
                *cx.page.navigation.borrow_mut() = Some(NavigationRequest {
                    local_html: Some(markup),
                    ..NavigationRequest::get(original, true)
                });
            }
            Ok(_) => {}
            Err(error) => cx.report_exception(&error),
        }
    });
}

/// Targeting another browsing context requires an active, readable pair
/// with the same nonopaque origin. Enforce the policies of both documents.
pub fn queue_for_frame(owner: &PageState, frame: FrameId, url: &Url) -> bool {
    let Some(me) = owner.frames.id() else {
        return false;
    };
    if !permitted(owner) || owner.storage_origin().is_none() {
        return false;
    }
    let target = {
        let tree = owner.frames.tree();
        let tree = tree.borrow();
        if !tree.may_target(me, frame)
            || !tree.may_read(owner, frame)
            || !tree
                .active_document(me)
                .is_some_and(|current| std::ptr::eq(owner, &*current))
        {
            return false;
        }
        tree.active_document(frame)
    };
    let Some(target) = target else { return false };
    if target.storage_origin() != owner.storage_origin()
        || target.config.sandbox_domain
        || !permitted(&target)
    {
        return false;
    }
    queue(&target, url);
    true
}
