//! Document source policies. Enforcing policies intersect, and a
//! report-only policy never changes a resource or execution decision.
use crate::{PageState, event_loop, events};
use base64::{Engine, engine::general_purpose::STANDARD};
use catpaw_dom::NodeId;
use catpaw_js::{EventTargetRef, Value};
use sha2::{Digest, Sha256, Sha384, Sha512};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
};
use url::Url;

struct Policy {
    original: String,
    report_only: bool,
    directives: HashMap<String, Vec<String>>,
}
#[derive(Default)]
pub(crate) struct State {
    policies: RefCell<Vec<Policy>>,
    metas: RefCell<HashSet<NodeId>>,
    policy_names: RefCell<HashSet<String>>,
    nonce_slots: RefCell<HashMap<NodeId, (Option<String>, String)>>,
    style_elements: RefCell<HashMap<NodeId, (String, bool)>>,
    pub(crate) cssom_write: Cell<bool>,
}

/// The cryptographic nonce is an internal slot. An IDL assignment must
/// never publish it as a CSS-selectable content attribute.
pub fn set_nonce(page: &PageState, node: NodeId, value: String) {
    let attr = page.dom.borrow().attr(node, "nonce").map(str::to_owned);
    page.scripts
        .csp
        .nonce_slots
        .borrow_mut()
        .insert(node, (attr, value));
    page.scripts.csp.style_elements.borrow_mut().remove(&node);
}

pub fn nonce_attribute_set(page: &PageState, node: NodeId) {
    page.scripts.csp.nonce_slots.borrow_mut().remove(&node);
    page.scripts.csp.style_elements.borrow_mut().remove(&node);
}

pub fn nonce(page: &PageState, node: NodeId) -> String {
    let dom = page.dom.borrow();
    let attr = dom.attr(node, "nonce");
    slot_nonce(page, node, attr).unwrap_or_else(|| attr.unwrap_or_default().to_owned())
}

fn slot_nonce(page: &PageState, node: NodeId, attr: Option<&str>) -> Option<String> {
    let mut slots = page.scripts.csp.nonce_slots.borrow_mut();
    let (previous, value) = slots.get(&node)?;
    if previous.as_deref() == attr {
        return Some(value.clone());
    }
    slots.remove(&node);
    None
}

/// Worker response headers establish a new policy list. Local scripts
/// inherit a copy of the creator's policies, never its JS policy objects.
pub fn install_worker(page: &PageState, owner: &PageState, headers: &[(String, String)]) {
    if matches!(page.url.borrow().scheme(), "blob" | "data" | "about") {
        for policy in owner.scripts.csp.policies.borrow().iter() {
            install(page, &policy.original, policy.report_only);
        }
        return;
    }
    for (key, value) in headers {
        if key.eq_ignore_ascii_case("content-security-policy") {
            install(page, value, false);
        }
        if key.eq_ignore_ascii_case("content-security-policy-report-only") {
            install(page, value, true);
        }
    }
}

pub(crate) fn install(page: &PageState, value: &str, report_only: bool) {
    if page.config.ignore_source_policy {
        return;
    }
    for text in value
        .split(',')
        .map(str::trim_ascii)
        .filter(|v| !v.is_empty())
    {
        let mut directives = HashMap::new();
        for directive in text.split(';') {
            // CSP directive values allow ASCII whitespace and VCHAR.
            // A forbidden byte invalidates the entire directive.
            if !directive
                .bytes()
                .all(|b| b.is_ascii_whitespace() || b.is_ascii_graphic())
            {
                continue;
            }
            let mut parts = directive.split_ascii_whitespace();
            let Some(name) = parts.next() else { continue };
            directives
                .entry(name.to_ascii_lowercase())
                .or_insert_with(|| parts.map(str::to_owned).collect());
        }
        if !report_only {
            crate::script_url::apply_policy(page, text)
        }
        page.scripts.csp.policies.borrow_mut().push(Policy {
            original: text.to_owned(),
            report_only,
            directives,
        });
    }
}

pub(crate) fn meta(page: &PageState, node: NodeId) {
    let dom = page.dom.borrow();
    if !dom.is_html_element(node, "meta")
        || !dom
            .attr(node, "http-equiv")
            .is_some_and(|v| v.eq_ignore_ascii_case("content-security-policy"))
        || !dom
            .parent(node)
            .is_some_and(|id| dom.is_html_element(id, "head"))
        || !dom.is_connected(node)
    {
        return;
    }
    if let Some(policy) = dom.attr(node, "content")
        && page.scripts.csp.metas.borrow_mut().insert(node)
    {
        install(page, policy, false);
    }
}
pub(crate) fn upgrades_insecure_requests(page: &PageState) -> bool {
    page.scripts.csp.policies.borrow().iter().any(|policy| {
        !policy.report_only && policy.directives.contains_key("upgrade-insecure-requests")
    })
}

pub(crate) fn active(page: &PageState) -> bool {
    !page.scripts.csp.policies.borrow().is_empty()
}

impl Policy {
    fn list(&self, directive: &str) -> Option<&[String]> {
        let parent = match directive {
            "script-src-elem" | "script-src-attr" => Some("script-src"),
            "style-src-elem" | "style-src-attr" => Some("style-src"),
            _ => None,
        };
        self.directives
            .get(directive)
            .or_else(|| parent.and_then(|k| self.directives.get(k)))
            .or_else(|| self.directives.get("default-src"))
            .map(Vec::as_slice)
    }
}

fn blocked_url(page: &PageState, url: &Url) -> String {
    if !matches!(url.scheme(), "http" | "https" | "ws" | "wss") {
        return url.scheme().into();
    }
    if url.origin() != page.url.borrow().origin() {
        return url.origin().ascii_serialization();
    }
    let mut safe = url.clone();
    safe.set_fragment(None);
    let _ = safe.set_username("");
    let _ = safe.set_password(None);
    safe.into()
}

fn violation(page: &PageState, policy: &Policy, directive: &str, blocked: &str) {
    violation_sample(page, policy, directive, blocked, String::new());
}

fn violation_sample(
    page: &PageState,
    policy: &Policy,
    directive: &str,
    blocked: &str,
    sample: String,
) {
    let original = policy.original.clone();
    let disposition = if policy.report_only {
        "report"
    } else {
        "enforce"
    };
    let doc = blocked_url(page, &page.url.borrow());
    let blocked = blocked.to_owned();
    let directive = directive.to_owned();
    event_loop::queue_task(page, "security policy violation", move |cx| {
        let event = events::create_event(cx.page, "securitypolicyviolation", true, false);
        cx.pin(event);
        // Keep untrusted URLs and policy text as values. No response
        // header or author input is parsed as debugger or page code.
        let setup = r#"(e,doc,uri,dir,policy,disposition,sample)=>{
            Object.defineProperties(e,{documentURI:{value:doc},blockedURI:{value:uri},
                effectiveDirective:{value:dir},violatedDirective:{value:dir},
                originalPolicy:{value:policy},disposition:{value:disposition},
                sourceFile:{value:doc},lineNumber:{value:0},columnNumber:{value:0},
                sample:{value:sample},referrer:{value:document.referrer}});
        }"#;
        if let Ok(v) = cx.script.eval_script(setup, "crowser:policy-event", 1)
            && let Some(f) = cx.script.as_callback(&v)
        {
            let _ = cx.script.call(
                &f,
                &Value::Undefined,
                &[
                    Value::Object(event),
                    Value::String(doc),
                    Value::String(blocked),
                    Value::String(directive),
                    Value::String(original),
                    Value::String(disposition.into()),
                    Value::String(sample),
                ],
            );
        }
        let target = EventTargetRef::Node(cx.dom().document());
        events::dispatch(cx, target, event);
        cx.unpin(event);
    });
}

/// Trusted Types has its own directive grammar, without default-src fallback.
/// The list of names is realm-local and records successful policies even
/// when a policy directive is installed later via a meta element.
pub fn register_trusted_policy(page: &PageState, name: &str) -> bool {
    let state = &page.scripts.csp;
    let duplicate = state.policy_names.borrow().contains(name);
    let mut allowed = !(duplicate && name == "default");
    for policy in state.policies.borrow().iter() {
        let Some(list) = policy.directives.get("trusted-types") else {
            continue;
        };
        let named = list
            .iter()
            .any(|value| value == "*" || (!value.starts_with('\'') && value == name));
        if !named || (duplicate && (name == "default" || !has(list, "'allow-duplicates'"))) {
            violation_sample(
                page,
                policy,
                "trusted-types",
                "trusted-types-policy",
                name.chars().take(40).collect(),
            );
            allowed &= policy.report_only;
        }
    }
    if allowed {
        state.policy_names.borrow_mut().insert(name.to_owned());
    }
    allowed
}

fn requires_trusted(policy: &Policy) -> bool {
    policy
        .directives
        .get("require-trusted-types-for")
        .is_some_and(|list| has(list, "'script'"))
}

pub fn trusted_sinks(page: &PageState) -> bool {
    page.scripts
        .csp
        .policies
        .borrow()
        .iter()
        .any(requires_trusted)
}

/// An adopted node can have a different active document from its wrapper.
/// Only consult an accessible, live document. Detached documents use the
/// caller's policy. Never reuse a default policy across distinct globals.
pub fn peer_trusted_sink(
    page: &PageState,
    node: NodeId,
    sink: &str,
    trusted: bool,
) -> Option<bool> {
    let doc = page.dom.borrow().owner_document(node);
    if doc == page.document() {
        return None;
    }
    let peer = crate::frames::peer_page(page, doc)?;
    Some(trusted || !trusted_sinks(&peer) || report_untrusted_input(&peer, sink, ""))
}

/// The default policy already had the opportunity to supply an approved
/// value. Fire a violation for each applicable policy even in report mode.
pub fn report_untrusted_input(page: &PageState, sink: &str, input: &str) -> bool {
    let mut allowed = true;
    for policy in page
        .scripts
        .csp
        .policies
        .borrow()
        .iter()
        .filter(|p| requires_trusted(p))
    {
        let sample = format!("{}|{}", sink, input.chars().take(40).collect::<String>());
        violation_sample(
            page,
            policy,
            "require-trusted-types-for",
            "trusted-types-sink",
            sample,
        );
        allowed &= policy.report_only;
    }
    allowed
}

fn check(
    page: &PageState,
    directive: &str,
    blocked: impl Fn() -> String,
    predicate: impl Fn(&[String]) -> bool,
) -> bool {
    let mut allowed = true;
    for policy in &*page.scripts.csp.policies.borrow() {
        if let Some(list) = policy.list(directive)
            && !predicate(list)
        {
            allowed &= policy.report_only;
            violation(page, policy, directive, &blocked());
        }
    }
    allowed
}
fn has(list: &[String], wanted: &str) -> bool {
    list.iter().any(|s| s.eq_ignore_ascii_case(wanted))
}
fn nonce_matches(list: &[String], nonce: Option<&str>) -> bool {
    nonce.is_some_and(|n| {
        !n.is_empty()
            && list.iter().any(|s| {
                s.get(..7)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("'nonce-"))
                    && s[7..].strip_suffix('\'') == Some(n)
            })
    })
}
fn hash_matches(token: &str, source: &str) -> bool {
    let Some((kind, hash)) = token
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .and_then(|s| s.split_once('-'))
    else {
        return false;
    };
    let digest = match kind.to_ascii_lowercase().as_str() {
        "sha256" => STANDARD.encode(Sha256::digest(source.as_bytes())),
        "sha384" => STANDARD.encode(Sha384::digest(source.as_bytes())),
        "sha512" => STANDARD.encode(Sha512::digest(source.as_bytes())),
        _ => return false,
    };
    digest.trim_end_matches('=')
        == hash
            .replace('-', "+")
            .replace('_', "/")
            .trim_end_matches('=')
}

pub(crate) fn inline(page: &PageState, directive: &str, source: &str, nonce: Option<&str>) -> bool {
    check(
        page,
        directive,
        || "inline".into(),
        |list| {
            let attr = directive.ends_with("-attr");
            if !attr && nonce_matches(list, nonce) {
                return true;
            }
            let protected = list.iter().any(|s| {
                ["'nonce-", "'sha256-", "'sha384-", "'sha512-"]
                    .iter()
                    .any(|prefix| {
                        s.get(..prefix.len())
                            .is_some_and(|found| found.eq_ignore_ascii_case(prefix))
                    })
            });
            if !protected
                && has(list, "'unsafe-inline'")
                && !(directive.starts_with("script-") && has(list, "'strict-dynamic'"))
            {
                return true;
            }
            (!attr || has(list, "'unsafe-hashes'")) && list.iter().any(|s| hash_matches(s, source))
        },
    )
}
pub fn allow_compile(page: &PageState) -> bool {
    check(
        page,
        "script-src",
        || "eval".into(),
        |list| has(list, "'unsafe-eval'"),
    )
}
fn scheme_matches(scheme: &str, dest: &str) -> bool {
    scheme.eq_ignore_ascii_case(dest)
        || matches!(
            (scheme, dest),
            ("http", "https") | ("ws", "wss") | ("ws", "http" | "https") | ("wss", "https")
        )
}
fn matches_host(source: &str, owner: &Url, target: &Url) -> bool {
    if source.eq_ignore_ascii_case("'self'") {
        return owner.origin() == target.origin()
            || owner.host().is_some()
                && owner.host() == target.host()
                && matches!(
                    (owner.scheme(), target.scheme()),
                    ("http", "https" | "ws" | "wss") | ("https", "wss")
                )
                && (owner.port_or_known_default() == target.port_or_known_default()
                    || owner.port().is_none() && target.port().is_none());
    }
    if source == "*" {
        return matches!(target.scheme(), "http" | "https" | "ws" | "wss")
            || owner.scheme() == target.scheme();
    }
    if let Some(scheme) = source.strip_suffix(':') {
        return scheme_matches(&scheme.to_ascii_lowercase(), target.scheme());
    }
    if source.starts_with('\'') || target.host().is_none() {
        return false;
    }
    let (scheme, rest) = source.split_once("://").unwrap_or((owner.scheme(), source));
    if !scheme_matches(&scheme.to_ascii_lowercase(), target.scheme()) {
        return false;
    }
    let (authority, path) = rest
        .split_once('/')
        .map_or((rest, ""), |(s, _)| (s, &rest[s.len()..]));
    let (host, port) = authority
        .rsplit_once(':')
        .filter(|(_, p)| !p.contains(']'))
        .unwrap_or((authority, ""));
    if port != "*"
        && (if port.is_empty() {
            target.port().is_some()
        } else {
            port.parse::<u16>().ok() != target.port_or_known_default()
        })
    {
        return false;
    }
    let name = target.host_str().unwrap_or("");
    let ok = host == "*"
        || host.eq_ignore_ascii_case(name)
        || host.strip_prefix("*.").is_some_and(|suffix| {
            name.to_ascii_lowercase()
                .ends_with(&format!(".{}", suffix.to_ascii_lowercase()))
        });
    ok && (path.is_empty()
        || target.path() == path
        || (path.ends_with('/') && target.path().starts_with(path)))
}

pub(crate) fn external(page: &PageState, directive: &str, url: &Url, nonce: Option<&str>) -> bool {
    if matches!(directive, "script-src-elem" | "style-src-elem") {
        crate::performance::observe_subresources(page);
    }
    check(
        page,
        directive,
        || blocked_url(page, url),
        |list| {
            nonce_matches(list, nonce)
                || list
                    .iter()
                    .any(|s| matches_host(s, &page.url.borrow(), url))
        },
    )
}

pub(crate) fn style_attribute(page: &PageState, id: NodeId) {
    if !active(page) {
        return;
    }
    let blocked = !page.scripts.csp.cssom_write.get()
        && page
            .dom
            .borrow()
            .attr(id, "style")
            .is_some_and(|source| !inline(page, "style-src-attr", source, None));
    page.dom.borrow_mut().block_inline_style(id, blocked);
}
pub(crate) fn style_element(page: &PageState, id: NodeId, raw: &str, nonce: Option<&str>) -> bool {
    if !active(page) {
        return true;
    }
    let mut elements = page.scripts.csp.style_elements.borrow_mut();
    if let Some((prev, result)) = elements.get(&id)
        && prev == raw
    {
        return *result;
    }
    let slot = slot_nonce(page, id, nonce);
    let allowed = inline(page, "style-src-elem", raw, slot.as_deref().or(nonce));
    elements.insert(id, (raw.to_string(), allowed));
    allowed
}
