//! The page's style sheets, and the styles computed from them.
//!
//! `<style>` elements contribute their text. `<link rel=stylesheet>`
//! elements are fetched when they come to refer to a sheet; they fire
//! `load` or `error`, delay the document's `load` event and, when the
//! parser inserted them, the scripts that follow. Styles are resolved on
//! demand, for the elements script asks about.
//!
//! The CSSOM view of sheets lives in `cssom`; once script has a sheet
//! object for an element, the engine sees that object's rules, so edits
//! apply. Imported sheets still have limited CSSOM support.

#[path = "highlights.rs"]
pub(crate) mod highlights;
#[path = "imports.rs"]
pub(crate) mod imports;
#[path = "view_styles.rs"]
pub(crate) mod view_styles;
use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};

use catpaw_dom::{Change, Dom, NodeId};
use catpaw_js::{EventTargetRef, ObjectId};
use catpaw_style::{MediaQueryList, Pseudo, StyleEngine};

use crate::element::child_text_content;
use crate::net::{self, NetRequest, NetResponse, NetResult, RequestKind};
use crate::page::{Cx, PageState};
use crate::{cssom, events, media, scripting};
use url::Url;

/// How long scripts wait for the style sheets ahead of them.
const SCRIPT_BLOCKING_LIMIT: Duration = Duration::from_secs(10);

enum LinkState {
    /// Being fetched, under this request token if there is a network.
    Loading(Option<u64>),
    Loaded(Rc<str>),
    Failed,
}

/// A `link` element that refers to a style sheet.
struct Link {
    origin_clean: bool,
    integrity: String,
    cors: Option<bool>,
    serial: u64,
    url: Url,
    state: LinkState,
    /// Still loading, and holding up the scripts the parser comes across.
    blocks_scripts: bool,
}

struct Registration {
    base: Url,
    name: String,
    syntax: String,
    inherits: bool,
    initial: Option<String>,
}

impl Registration {
    fn apply(&self, engine: &mut StyleEngine) -> Result<(), &'static str> {
        engine.register_property(
            &self.base,
            &self.name,
            &self.syntax,
            self.inherits,
            self.initial.as_deref(),
        )
    }
}

pub fn register_property(
    page: &PageState,
    name: String,
    syntax: String,
    inherits: bool,
    initial: Option<String>,
) -> catpaw_js::Fallible<()> {
    let entry = Registration {
        base: page.base_url(),
        name,
        syntax,
        inherits,
        initial,
    };
    with_engine(page, |engine, _| entry.apply(engine))
        .map_err(|e| catpaw_js::Exception::dom(e, "Cannot register custom property"))?;
    page.styles.registrations.borrow_mut().push(entry);
    page.styles.edits.set(page.styles.edits.get() + 1);
    crate::layout::sheets_changed(page);
    Ok(())
}

/// Capture builds a separate stylist, including script registrations.
pub fn copy_registrations(page: &PageState, engine: &mut StyleEngine) {
    for entry in page.styles.registrations.borrow().iter() {
        let _ = entry.apply(engine);
    }
}

/// The page's style state.
#[derive(Default)]
pub(crate) struct Styles {
    engine: RefCell<Option<StyleEngine>>,
    /// CSSOM uses its own parsing context, separate from the cascade.
    pub(crate) inline_declarations: RefCell<HashMap<NodeId, (String, catpaw_style::InlineStyle)>>,
    pub(crate) inline_values: RefCell<catpaw_style::inline::InlineValues>,
    registrations: RefCell<Vec<Registration>>,
    /// The DOM version and CSSOM edit count the engine's sheets and
    /// resolved styles belong to.
    version: Cell<Option<(u64, u64)>>,
    links: RefCell<HashMap<NodeId, Link>>,
    imports: RefCell<HashMap<NodeId, imports::Bundle>>,
    serial: Cell<u64>,
    /// A removal of the disabled attribute explicitly activates a link.
    /// The state belongs to the node, so clones start without it.
    enabled: RefCell<HashSet<NodeId>>,
    preferred_set: RefCell<Option<String>>,
    /// The number of loading sheets that hold up scripts.
    blocking: Cell<u32>,
    /// The sheet objects script has for `style` and `link` elements.
    pub(crate) sheet_objects: RefCell<HashMap<NodeId, ObjectId>>,
    /// `adoptedStyleSheets` of the document and of shadow roots.
    pub(crate) adopted: RefCell<HashMap<NodeId, Vec<ObjectId>>>,
    /// Bumped by every edit made through the CSSOM.
    pub(crate) edits: Cell<u64>,
}

/// The text of a `link` element's sheet, once it has loaded.
pub(crate) fn loaded_link_text(page: &PageState, el: NodeId) -> Option<Rc<str>> {
    match page.styles.links.borrow().get(&el) {
        Some(Link {
            state: LinkState::Loaded(text),
            ..
        }) => Some(text.clone()),
        _ => None,
    }
}

pub(crate) fn origin_clean(page: &PageState, el: NodeId) -> bool {
    page.styles
        .links
        .borrow()
        .get(&el)
        .is_none_or(|link| link.origin_clean)
}

/// The URL a `link` element's sheet is fetched from.
pub(crate) fn link_url(page: &PageState, el: NodeId) -> Option<Url> {
    page.styles.links.borrow().get(&el).map(|l| l.url.clone())
}

pub(crate) fn media_applies(page: &PageState, media: Option<&str>) -> bool {
    match media.map(str::trim) {
        None | Some("") => true,
        Some(query) => MediaQueryList::parse(query).matches(&media::device(page)),
    }
}

/// The style sheet a `link` element refers to, if it does, and its `media`
/// attribute.
fn link_target(page: &PageState, dom: &Dom, el: NodeId) -> Option<(Url, Option<String>)> {
    let data = dom.element(el)?;
    if !data.is_html() || &*data.name.local != "link" || !dom.is_connected(el) {
        return None;
    }
    let rel = data.attr("rel")?;
    let has = |name: &str| {
        rel.split_ascii_whitespace()
            .any(|token| token.eq_ignore_ascii_case(name))
    };
    if !has("stylesheet") || data.has_attr("disabled") {
        return None;
    }
    let href = data.attr("href")?.trim();
    if href.is_empty() {
        return None;
    }
    let url = page.resolve_document_url(href)?;
    Some((url, data.attr("media").map(str::to_string)))
}

/// `<link rel="modulepreload">`: the module is fetched ahead of the script
/// that imports it (a browser fetches its imports ahead too).
fn preload_module(page: &PageState, dom: &Dom, el: NodeId) {
    let Some(data) = dom.element(el) else { return };
    let Some(rel) = data.attr("rel") else { return };
    if !rel
        .split_ascii_whitespace()
        .any(|token| token.eq_ignore_ascii_case("modulepreload"))
    {
        return;
    }
    let Some(url) = data
        .attr("href")
        .map(str::trim)
        .filter(|href| !href.is_empty())
        .and_then(|href| page.resolve_document_url(href))
    else {
        return;
    };
    scripting::preload_module(page, el, url);
}

pub(crate) fn enable(page: &PageState, el: NodeId) {
    page.styles.enabled.borrow_mut().insert(el);
    page.styles.version.set(None);
}

fn alternate(dom: &Dom, el: NodeId) -> bool {
    dom.is_html_element(el, "link")
        && dom.attr(el, "rel").is_some_and(|rel| {
            rel.split_ascii_whitespace()
                .any(|v| v.eq_ignore_ascii_case("alternate"))
        })
}

fn remember_set(page: &PageState, el: NodeId) {
    if page.styles.preferred_set.borrow().is_some() {
        return;
    }
    let dom = page.dom.borrow();
    if dom.root_of(el) == dom.document()
        && !alternate(&dom, el)
        && let Some(title) = dom.attr(el, "title").filter(|s| !s.is_empty())
    {
        page.styles.preferred_set.replace(Some(title.to_owned()));
    }
}

pub(crate) fn inactive_alternate(page: &PageState, dom: &Dom, el: NodeId) -> bool {
    if page.styles.enabled.borrow().contains(&el) {
        return false;
    }
    let name = dom.attr(el, "title").filter(|s| !s.is_empty());
    let Some(title) = name else {
        return alternate(dom, el);
    };
    if dom.root_of(el) != dom.document() {
        return alternate(dom, el);
    }
    page.styles
        .preferred_set
        .borrow()
        .as_deref()
        .map_or_else(|| alternate(dom, el), |preferred| preferred != title)
}

/// A connected style element can acquire or replace its import list
/// through textContent, a text node edit, or a child list operation.
pub(crate) fn style_text_changed(page: &PageState, el: NodeId) {
    let dom = page.dom.borrow();
    if !dom.contains(el) || !dom.is_html_element(el, "style") || !dom.is_connected(el) {
        return;
    }
    let text = child_text_content(&dom, el);
    drop(dom);
    let active = {
        let entries = page.styles.imports.borrow();
        if let Some(current) = entries.get(&el) {
            if current.source.as_ref() == text {
                return;
            }
            true
        } else {
            false
        }
    };
    if active || (text.contains('@') && imports::Rules::parse(&text, &page.base_url()).is_some()) {
        style_inserted(page, el, false);
    }
}

pub(crate) fn style_inserted(page: &PageState, el: NodeId, parser: bool) {
    if !{
        let dom = page.dom.borrow();
        dom.is_connected(el)
            && dom.is_html_element(el, "style")
            && dom
                .attr(el, "type")
                .is_none_or(|v| v.trim().is_empty() || v.trim().eq_ignore_ascii_case("text/css"))
    } {
        return;
    }
    remember_set(page, el);
    let allowed = if crate::csp::active(page) {
        let dom = page.dom.borrow();
        crate::csp::style_element(
            page,
            el,
            &child_text_content(&dom, el),
            dom.attr(el, "nonce"),
        )
    } else {
        true
    };
    imports::forget(page, el);
    scripting::block_load(page);
    if allowed {
        let raw = child_text_content(&page.dom.borrow(), el);
        let base = page.base_url();
        if let Some(rules) = imports::Rules::parse(&raw, &base) {
            let blocking = parser
                && media_applies(page, page.dom.borrow().attr(el, "media"))
                && !inactive_alternate(page, &page.dom.borrow(), el);
            imports::start(
                page,
                el,
                &base,
                raw.into(),
                rules,
                imports::Owner::Style { blocking },
            );
            return;
        }
    }
    crate::event_loop::queue_task(page, "style loaded", move |cx| {
        if cx.dom().contains(el) && !cx.page.styles.imports.borrow().contains_key(&el) {
            events::fire(
                cx,
                EventTargetRef::Node(el),
                if allowed { "load" } else { "error" },
                false,
                false,
            );
        }
        scripting::unblock_load(cx.page);
    });
}

/// Drops what is known about a `link` element's sheet, abandoning its fetch.
fn forget(page: &PageState, el: NodeId) {
    cssom::detach_sheet(page, el);
    imports::forget(page, el);
    let Some(link) = page.styles.links.borrow_mut().remove(&el) else {
        return;
    };
    if let LinkState::Loading(token) = link.state {
        if let Some(token) = token {
            net::abort_request(page, token);
        }
        if link.blocks_scripts {
            let blocking = &page.styles.blocking;
            blocking.set(blocking.get().saturating_sub(1));
        }
        scripting::unblock_load(page);
    }
    page.styles.version.set(None);
}

/// Looks at an element again after it was inserted or one of its attributes
/// changed: if it is a `link` that now refers to a style sheet, the sheet is
/// fetched; one it no longer refers to is dropped.
pub(crate) fn link_changed(page: &PageState, el: NodeId, parser_inserted: bool) {
    let target = {
        let dom = page.dom.borrow();
        if !dom.contains(el) || !dom.is_html_element(el, "link") {
            return;
        }
        preload_module(page, &dom, el);
        link_target(page, &dom, el)
    };
    {
        let links = page.styles.links.borrow();
        match (links.get(&el), &target) {
            (None, None) => return,
            (Some(link), Some((url, _))) if link.url == *url => return,
            _ => {}
        }
    }
    forget(page, el);
    let Some((url, media)) = target else {
        return;
    };

    if !crate::csp::external(
        page,
        "style-src-elem",
        &url,
        page.dom.borrow().attr(el, "nonce"),
    ) {
        crate::event_loop::queue_task(page, "stylesheet policy error", move |cx| {
            events::fire(cx, EventTargetRef::Node(el), "error", false, false);
        });
        return;
    }
    remember_set(page, el);
    let blocks_scripts = parser_inserted
        && media_applies(page, media.as_deref())
        && !inactive_alternate(page, &page.dom.borrow(), el);
    let serial = page.styles.serial.get().wrapping_add(1);
    page.styles.serial.set(serial);
    let cors = page
        .dom
        .borrow()
        .attr(el, "crossorigin")
        .map(|s| s.eq_ignore_ascii_case("use-credentials"));
    let integrity = page
        .dom
        .borrow()
        .attr(el, "integrity")
        .unwrap_or_default()
        .to_owned();
    let local = if url.scheme() == "file" && page.url.borrow().scheme() == "file" {
        page.config
            .local_stylesheet
            .as_ref()
            .map(|(root, load)| load(root, &url))
    } else {
        net::local_response(page, &url)
    };
    if let Some(outcome) = local {
        // Local sheets can be exposed before the following parser script.
        // Their events are still tasks and stay ahead of document load.
        let text = outcome
            .ok()
            .filter(|response| crate::integrity::matches(&integrity, &response.body, true))
            .and_then(|response| sheet_text(page, &response));
        if let Some(source) = &text
            && let Some(rules) = imports::Rules::parse(source, &url)
        {
            let clean = url.scheme() != "file";
            page.styles.links.borrow_mut().insert(
                el,
                Link {
                    origin_clean: clean,
                    integrity,
                    cors,
                    serial,
                    url: url.clone(),
                    state: LinkState::Loading(None),
                    blocks_scripts,
                },
            );
            scripting::block_load(page);
            if blocks_scripts {
                page.styles.blocking.set(page.styles.blocking.get() + 1);
            }
            imports::start(
                page,
                el,
                &url,
                Rc::from(source.as_str()),
                rules,
                imports::Owner::Link {
                    url: url.clone(),
                    clean,
                },
            );
            return;
        }
        let event = if text.is_some() { "load" } else { "error" };
        let state = text.map_or(LinkState::Failed, |t| LinkState::Loaded(t.into()));
        page.styles.links.borrow_mut().insert(
            el,
            Link {
                origin_clean: url.scheme() != "file",
                integrity,
                cors,
                serial,
                url,
                state,
                blocks_scripts: false,
            },
        );
        page.styles.version.set(None);
        page.styles
            .edits
            .set(page.styles.edits.get().wrapping_add(1));
        scripting::block_load(page);
        crate::event_loop::queue_task(page, "local stylesheet", move |cx| {
            let current = cx
                .page
                .styles
                .links
                .borrow()
                .get(&el)
                .is_some_and(|l| l.serial == serial);
            if current && cx.dom().contains(el) {
                events::fire(cx, EventTargetRef::Node(el), event, false, false);
            }
            scripting::unblock_load(cx.page);
        });
        return;
    }
    let mut request = NetRequest::get(url.clone(), RequestKind::Style);
    if let Some(credentials) = cors
        && page.url.borrow().origin() != url.origin()
    {
        request.credentials = credentials;
        request.headers.push((
            "Origin".into(),
            page.url.borrow().origin().ascii_serialization(),
        ));
    }
    request.referrer = crate::referrer::for_document(page, &url);
    request
        .headers
        .push(("Accept".to_string(), "text/css,*/*;q=0.1".to_string()));
    scripting::block_load(page);
    if blocks_scripts {
        page.styles.blocking.set(page.styles.blocking.get() + 1);
    }
    let requested = url.clone();
    let token = if page.workers.controlled() && matches!(url.scheme(), "http" | "https") {
        crate::workers::dispatch_resource(page, url.clone(), "style", move |cx, reply| {
            if !cx
                .page
                .styles
                .links
                .borrow()
                .get(&el)
                .is_some_and(|link| link.serial == serial)
            {
                return;
            }
            if let Some(response) = reply {
                loaded(cx, el, &requested, serial, response);
            } else {
                let token = net::start_request(cx.page, request, move |cx, outcome| {
                    loaded(cx, el, &requested, serial, outcome)
                });
                if let Some(link) = cx.page.styles.links.borrow_mut().get_mut(&el) {
                    link.state = LinkState::Loading(token);
                }
            }
        });
        None
    } else {
        net::start_request(page, request, move |cx, outcome| {
            loaded(cx, el, &requested, serial, outcome);
        })
    };
    page.styles.links.borrow_mut().insert(
        el,
        Link {
            origin_clean: false,
            integrity,
            cors,
            serial,
            url,
            state: LinkState::Loading(token),
            blocks_scripts,
        },
    );
}

fn tracks_sheets(page: &PageState) -> bool {
    !page.styles.links.borrow().is_empty()
        || !page.styles.sheet_objects.borrow().is_empty()
        || !page.styles.imports.borrow().is_empty()
}

pub(crate) fn needs_removal_steps(page: &PageState) -> bool {
    tracks_sheets(page)
        || page
            .styles
            .engine
            .borrow()
            .as_ref()
            .is_some_and(|engine| engine.has_effect_sets())
}

/// Called when `node` was removed from its parent: the sheets of the `link`
/// elements in it no longer apply.
pub(crate) fn subtree_removed(page: &PageState, node: NodeId) {
    if let Some(engine) = page.styles.engine.borrow_mut().as_mut() {
        engine.detach_css_effects(&page.dom.borrow(), node);
    }
    if !tracks_sheets(page) {
        return;
    }
    let gone: Vec<NodeId> = {
        let dom = page.dom.borrow();
        let links = page.styles.links.borrow();
        let sheets = page.styles.sheet_objects.borrow();
        let imports = page.styles.imports.borrow();
        dom.traverse(node)
            .filter(|n| links.contains_key(n) || sheets.contains_key(n) || imports.contains_key(n))
            .collect()
    };
    for el in gone {
        forget(page, el);
    }
}

/// Decode external CSS using the CSS Syntax byte-stream rules. The BOM
/// overrides the protocol, then an initial encoding declaration or the
/// referring document or stylesheet supplies the fallback.
pub fn decode_css<'a>(
    bytes: &'a [u8],
    content_type: Option<&str>,
    environment: &str,
) -> (std::borrow::Cow<'a, str>, &'static str) {
    use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
    let protocol = content_type.and_then(|mime| {
        mime.split(';').skip(1).find_map(|parameter| {
            let (name, label) = parameter.split_once('=')?;
            if !name.trim().eq_ignore_ascii_case("charset") {
                return None;
            }
            Encoding::for_label_no_replacement(label.trim().trim_matches('"').as_bytes())
        })
    });
    let declaration = || {
        let prefix = bytes
            .get(..bytes.len().min(1024))?
            .strip_prefix(b"@charset \"")?;
        let end = prefix.iter().position(|&b| b == b'"')?;
        if prefix.get(end + 1) != Some(&b';') || !prefix[..end].is_ascii() {
            return None;
        }
        let enc = Encoding::for_label_no_replacement(&prefix[..end])?;
        Some(if enc == UTF_16LE || enc == UTF_16BE {
            UTF_8
        } else {
            enc
        })
    };
    let fallback = protocol
        .or_else(declaration)
        .or_else(|| Encoding::for_label_no_replacement(environment.as_bytes()))
        .unwrap_or(UTF_8);
    let (text, actual, _) = fallback.decode(bytes);
    (text, actual.name())
}

/// The text of a fetched style sheet, if the response is one.
fn sheet_text(page: &PageState, response: &NetResponse) -> Option<String> {
    if !(200..300).contains(&response.status) {
        return None;
    }
    let content_type = response.header("content-type");
    let essence = content_type
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or_default()
        .trim();
    let is_css = essence.eq_ignore_ascii_case("text/css");
    // For same-origin links, absent or unparseable media types fall back
    // to the expected resource type. A valid non-CSS type stays distinct.
    let nosniff = response.header("x-content-type-options").is_some_and(|s| {
        s.split(',')
            .next()
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("nosniff"))
    });
    // Quirks-mode MIME handling looks at the final response URL. The full
    // redirect chain still governs CSSOM access in loaded() below.
    let lenient = !nosniff
        && page.url.borrow().origin() == response.url.origin()
        && ((!response.cross_origin_redirect && !essence.contains('/'))
            || page.dom.borrow().quirks_mode() == catpaw_dom::QuirksMode::Quirks);
    if !is_css && !lenient {
        page.log(
            crate::ConsoleLevel::Warn,
            format!(
                "The style sheet {} was not applied: its content type is not text/css",
                response.url
            ),
        );
        return None;
    }
    let charset = page.document_state.borrow();
    Some(
        decode_css(&response.body, content_type, &charset.charset)
            .0
            .into_owned(),
    )
}

fn loaded(cx: &mut Cx<'_>, el: NodeId, url: &Url, serial: u64, outcome: NetResult) {
    let page = cx.page;
    if !page.styles.links.borrow().get(&el).is_some_and(|link| {
        link.serial == serial && link.url == *url && matches!(link.state, LinkState::Loading(_))
    }) {
        return;
    }
    let mut base = url.clone();
    let cors = page
        .styles
        .links
        .borrow()
        .get(&el)
        .and_then(|link| link.cors);
    let mut clean = false;
    let text = outcome
        .ok()
        .and_then(|response| {
            let origin = page.url.borrow().origin();
            clean = !response.cross_origin_redirect
                && url.origin() == origin
                && response.url.origin() == origin;
            if cors.is_none()
                && !crate::cors::resource_allowed(&crate::cors::request_origin(page), &response)
            {
                return None;
            }
            if !clean && let Some(credentials) = cors {
                let allow = response.header("access-control-allow-origin")?.trim();
                if !(allow == origin.ascii_serialization() || allow == "*" && !credentials)
                    || (credentials
                        && response.header("access-control-allow-credentials") != Some("true"))
                {
                    return None;
                }
                clean = true;
            }
            if !page.styles.links.borrow().get(&el).is_some_and(|link| {
                crate::integrity::matches(&link.integrity, &response.body, clean)
            }) {
                return None;
            }
            base = response.url.clone();
            sheet_text(page, &response)
        })
        .map(Rc::<str>::from);
    let ok = text.is_some();
    if let Some(source) = &text
        && let Some(rules) = imports::Rules::parse(source, &base)
    {
        if let Some(link) = page.styles.links.borrow_mut().get_mut(&el) {
            link.state = LinkState::Loading(None);
        }
        imports::start(
            page,
            el,
            &base,
            source.clone(),
            rules,
            imports::Owner::Link {
                url: url.clone(),
                clean,
            },
        );
        return;
    }
    finish_link(cx, el, url, text, clean, ok);
}

fn finish_link(
    cx: &mut Cx<'_>,
    el: NodeId,
    url: &Url,
    text: Option<Rc<str>>,
    clean: bool,
    ok: bool,
) {
    let page = cx.page;
    {
        let mut links = page.styles.links.borrow_mut();
        // The element may have moved on to another sheet, or to none.
        let Some(link) = links.get_mut(&el).filter(|link| link.url == *url) else {
            return;
        };
        if !matches!(link.state, LinkState::Loading(_)) {
            return;
        }
        link.origin_clean = clean;
        link.state = match text {
            Some(text) => LinkState::Loaded(text),
            None => LinkState::Failed,
        };
        if std::mem::take(&mut link.blocks_scripts) {
            let blocking = &page.styles.blocking;
            blocking.set(blocking.get().saturating_sub(1));
        }
    }
    page.styles.version.set(None);
    // A sheet arriving changes the styles as a CSSOM edit would: layout
    // and the observers keyed on the edit count follow.
    page.styles.edits.set(page.styles.edits.get() + 1);
    if cx.dom().contains(el) {
        let type_ = if ok { "load" } else { "error" };
        events::fire(cx, EventTargetRef::Node(el), type_, false, false);
    }
    scripting::unblock_load(page);
}

/// A child parser can yield its turn while an earlier sheet is still
/// downloading. The same wall deadline applies to a blocking wait.
pub(crate) fn blocking_sheets_pending(page: &PageState) -> bool {
    page.styles.blocking.get() != 0 && (net::inflight(page) != 0 || imports::pending(page))
}

pub(crate) fn parser_deadline() -> Instant {
    Instant::now() + SCRIPT_BLOCKING_LIMIT
}

pub(crate) fn scripts_can_resume(page: &PageState, deadline: Instant) -> bool {
    if !blocking_sheets_pending(page) {
        return true;
    }
    if Instant::now() < deadline {
        return false;
    }
    for link in page.styles.links.borrow_mut().values_mut() {
        link.blocks_scripts = false;
    }
    imports::release_parser(page);
    page.styles.blocking.set(0);
    true
}

/// Waits for the style sheets that hold up scripts: those the parser has
/// come across that are still loading. Requests that complete meanwhile are
/// delivered.
pub(crate) fn wait_for_blocking_sheets(cx: &mut Cx<'_>) {
    if !blocking_sheets_pending(cx.page) {
        return;
    }
    let deadline = parser_deadline();
    while !scripts_can_resume(cx.page, deadline) {
        if !imports::pump(cx) {
            net::deliver(cx, Some(Duration::from_millis(20)));
        }
    }
}

/// Identifies a sheet by where it comes from and what it says.
fn sheet_key(owner: NodeId, text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    owner.hash(&mut hasher);
    text.hash(&mut hasher);
    hasher.finish()
}

/// The sheet of a `style` or `link` element as it applies now (script's
/// edits included), with a key for it: `None` when the element has none,
/// or its media do not apply.
fn element_sheet(page: &PageState, dom: &Dom, node: NodeId) -> Option<(u64, Rc<str>)> {
    let el = dom.element(node)?;
    if !el.is_html() {
        return None;
    }
    let text: Rc<str> = match &*el.name.local {
        "style" if !inactive_alternate(page, dom, node) => {
            let is_css = el.attr("type").is_none_or(|t| {
                let t = t.trim();
                t.is_empty() || t.eq_ignore_ascii_case("text/css")
            });
            if !is_css {
                return None;
            }
            let raw = child_text_content(dom, node);
            if !crate::csp::style_element(page, node, &raw, dom.attr(node, "nonce")) {
                return None;
            }
            raw.trim()
                .strip_prefix("<![CDATA[")
                .and_then(|t| t.strip_suffix("]]>"))
                .unwrap_or(&raw)
                .into()
        }
        "link" if !inactive_alternate(page, dom, node) => loaded_link_text(page, node)?,
        _ => return None,
    };
    // Script's view of the sheet, where it has one, is what applies.
    let object = page.styles.sheet_objects.borrow().get(&node).copied();
    match object {
        Some(id) => {
            cssom::sync_element_sheet(page, id, &text);
            let (media, edited) = cssom::engine_view(page, id)?;
            media_applies(page, Some(&media.join(", ")))
                .then(|| (sheet_key(node, &edited), edited.into()))
        }
        None => media_applies(page, el.attr("media")).then(|| (sheet_key(node, &text), text)),
    }
}

/// Inspect current author sources without a second fetch or exposing
/// cross-origin rules through any page-visible CSSOM accessor.
pub fn inspector_stylesheets(page: &PageState) -> Vec<(u64, String, bool, Rc<str>)> {
    let dom = page.dom.borrow();
    dom.descendants(dom.document())
        .filter_map(|node| {
            let (key, text) = element_sheet(page, &dom, node)?;
            let inline = dom.is_html_element(node, "style");
            let url = if inline {
                page.url.borrow().clone()
            } else {
                link_url(page, node)?
            };
            Some((key, url.to_string(), inline, text))
        })
        .collect()
}

pub fn inspector_media_matches(page: &PageState, query: &str) -> bool {
    media_applies(page, Some(query))
}

/// The document's style sheets in tree order, then the ones it adopted:
/// a key for each with its text.
fn collect_sheets(
    page: &PageState,
    dom: &Dom,
    owners: &mut std::collections::HashMap<u64, NodeId>,
) -> Vec<(u64, Rc<str>)> {
    collect_document_sheets(page, dom, owners, &mut HashMap::new())
}

fn collect_document_sheets(
    page: &PageState,
    dom: &Dom,
    owners: &mut HashMap<u64, NodeId>,
    bases: &mut HashMap<u64, Url>,
) -> Vec<(u64, Rc<str>)> {
    let mut sheets = Vec::new();
    for node in dom.descendants(dom.document()) {
        let Some((mut key, text)) = element_sheet(page, dom, node) else {
            continue;
        };
        imports::append(page, dom, node, &mut sheets, owners, bases);
        if text.contains('@') {
            if let Some(owner) = dom.parent_element(node) {
                let mut hasher = DefaultHasher::new();
                (key, owner).hash(&mut hasher);
                key = hasher.finish();
                owners.insert(key, owner);
            }
            let base = link_url(page, node).unwrap_or_else(|| page.base_url());
            crate::fonts::style_source(page, key, &base, &text);
        }
        sheets.push((key, text));
    }
    for (key, media, text) in cssom::adopted_for_engine(page, dom.document()) {
        if media_applies(page, Some(&media.join(", "))) {
            sheets.push((key, text.into()));
        }
    }
    sheets
}

/// The sheets of each shadow tree in the document that has any: those of
/// its `style` and `link` elements in tree order, then the ones it
/// adopted. They apply within that tree only.
fn collect_shadow_sheets(page: &PageState, dom: &Dom) -> Vec<(NodeId, Vec<Rc<str>>)> {
    let mut out = Vec::new();
    for host in dom.shadow_including_tree(dom.document()) {
        let Some(shadow) = dom.element(host).and_then(|e| e.shadow_root) else {
            continue;
        };
        let mut sheets: Vec<Rc<str>> = Vec::new();
        for node in dom.descendants(shadow) {
            let Some((_, text)) = element_sheet(page, dom, node) else {
                continue;
            };
            let mut list = Vec::new();
            imports::append(
                page,
                dom,
                node,
                &mut list,
                &mut HashMap::new(),
                &mut HashMap::new(),
            );
            sheets.extend(list.into_iter().map(|(_, text)| text));
            sheets.push(text);
        }
        for (_, media, text) in cssom::adopted_for_engine(page, shadow) {
            if media_applies(page, Some(&media.join(", "))) {
                sheets.push(text.into());
            }
        }
        if !sheets.is_empty() {
            out.push((shadow, sheets));
        }
    }
    out
}

/// Install the same scoped and adopted sheets in the screenshot tree.
pub fn apply_shadow_sheets(page: &PageState, dom: &Dom, engine: &mut StyleEngine) -> bool {
    let roots = collect_shadow_sheets(page, dom);
    let keyed: Vec<(NodeId, Vec<&str>)> = roots
        .iter()
        .map(|(root, texts)| (*root, texts.iter().map(|s| &**s).collect()))
        .collect();
    engine.set_shadow_stylesheets(&keyed)
}

/// Whether the changes to the document since it was at `since` can have
/// changed its style sheets: a `style` or `link` element came, went or
/// changed, or the text of a `style` element did.
fn sheets_may_have_changed(dom: &Dom, since: u64) -> bool {
    let Some(changes) = dom.changes_since(since) else {
        return true;
    };
    let owns_sheet =
        |n: &NodeId| dom.is_html_element(*n, "style") || dom.is_html_element(*n, "link");
    let in_style = |n: NodeId| dom.contains(n) && dom.is_html_element(n, "style");
    changes.iter().any(|change| match *change {
        Change::Inserted { parent, node }
        | Change::Removed { parent, node }
        | Change::Moved { parent, node } => {
            // What a freed subtree held is not known; a host brings the
            // sheets of its shadow tree.
            in_style(parent)
                || !dom.contains(node)
                || dom.shadow_including_tree(node).any(|n| owns_sheet(&n))
        }
        Change::Data(node) => {
            dom.contains(node) && (owns_sheet(&node) || dom.parent(node).is_some_and(in_style))
        }
        Change::Freed(_) => false,
    })
}

pub(crate) fn resize(page: &PageState) {
    let mut state = page.styles.engine.borrow_mut();
    if state.is_some() {
        let mut engine = StyleEngine::new(&media::device(page));
        copy_registrations(page, &mut engine);
        *state = Some(engine);
    }
    page.styles.version.set(None);
    crate::layout::invalidate_resources(page);
}

/// Brings the style engine up to date with the document and runs `f` on it.
/// The sheets are collected again only when something they come from may
/// have changed; the styles follow the document by themselves (the engine
/// reads the arena's journal).
pub(crate) fn with_engine<R>(page: &PageState, f: impl FnOnce(&mut StyleEngine, &Dom) -> R) -> R {
    let dom = page.dom.borrow();
    let mut engine = page.styles.engine.borrow_mut();
    let engine = engine.get_or_insert_with(|| StyleEngine::new(&media::device(page)));
    let version = (dom.version(), page.styles.edits.get());
    let seen = page.styles.version.get();
    if seen != Some(version) {
        engine.set_quirks_mode(dom.quirks_mode());
        let stale = match seen {
            Some((dom_version, edits)) => {
                edits != version.1 || sheets_may_have_changed(&dom, dom_version)
            }
            None => true,
        };
        if stale {
            let started = Instant::now();
            let mut owners = std::collections::HashMap::new();
            let mut bases = HashMap::new();
            let sheets = collect_document_sheets(page, &dom, &mut owners, &mut bases);
            let keyed: Vec<(u64, &str)> =
                sheets.iter().map(|(key, text)| (*key, &**text)).collect();
            let mut changed = engine.set_document_stylesheets(&keyed, &owners, &bases);
            changed |= apply_shadow_sheets(page, &dom, engine);
            if changed {
                crate::layout::sheets_changed(page);
            }
            crate::layout::log_step(if changed { "sheets-changed" } else { "sheets" }, started);
        }
        if page.fonts.generation.get() != 0 {
            engine.set_fonts(&crate::fonts::collection(page), page.fonts.generation.get());
        }
        page.styles.version.set(Some(version));
    }
    if engine.sample_time(&dom, page.clock.peek() / 1000.) {
        crate::layout::animation_tick(page);
    }
    f(engine, &dom)
}

pub fn control_animation(
    page: &PageState,
    node: NodeId,
    slot: usize,
    transition: bool,
    time: Option<f64>,
    paused: bool,
    override_play_state: bool,
) -> bool {
    with_engine(page, |engine, dom| {
        restyle(engine, dom);
        let control = catpaw_style::AnimationControl {
            elapsed: time,
            paused,
            override_play_state,
        };
        let changed = engine.control_animation(dom, node, slot, transition, control);
        if changed {
            crate::layout::animation_tick(page);
        }
        changed
    })
}

pub fn add_effect(
    page: &PageState,
    node: NodeId,
    id: u32,
    frames: Vec<(f32, String)>,
    timing: &str,
    accumulate_iterations: bool,
) -> bool {
    with_engine(page, |engine, dom| {
        let created = engine.add_effect(dom, node, id, frames, timing, accumulate_iterations);
        if created {
            crate::layout::animation_tick(page);
        }
        created
    })
}

pub fn animation_info(page: &PageState) -> Vec<catpaw_style::AnimationInfo> {
    with_styles(page, |engine, _| engine.animation_info())
}

/// Capture uses different fonts and a different stylesheet lock. Hand
/// it only timeline state from the document that has already been styled.
pub fn capture_animations(page: &PageState) -> Option<catpaw_style::AnimationSnapshot> {
    if page.styles.engine.borrow().is_none() {
        return None;
    }
    with_styles(page, |engine, _| engine.animation_snapshot())
}

/// Brings every element's style up to date: only what changed is
/// restyled, unless the sheets did.
pub(crate) fn restyle(engine: &mut StyleEngine, dom: &Dom) {
    if engine.is_fresh(dom) {
        return;
    }
    let started = Instant::now();
    let (full, _) = engine.restyle_counts();
    engine.restyle(dom);
    let what = if engine.restyle_counts().0 > full {
        "restyle"
    } else {
        "restyle-incremental"
    };
    crate::layout::log_step(what, started);
}

/// How many times the page styled its whole document, and how many
/// incremental restyles it did.
#[cfg(test)]
pub(crate) fn restyle_counts(page: &PageState) -> (u64, u64) {
    page.styles
        .engine
        .borrow()
        .as_ref()
        .map_or((0, 0), StyleEngine::restyle_counts)
}

/// Runs `f` with every element's style resolved for the document as it is
/// now.
pub(crate) fn with_styles<R>(page: &PageState, f: impl FnOnce(&StyleEngine, &Dom) -> R) -> R {
    with_engine(page, |engine, dom| {
        restyle(engine, dom);
        f(engine, dom)
    })
}

/// The computed value of `property` for `element` or one of its
/// pseudo-elements. Empty when the element is not in the document.
pub fn computed_value(
    page: &PageState,
    element: NodeId,
    pseudo: Option<Pseudo>,
    property: &str,
) -> String {
    with_engine(page, |engine, dom| {
        restyle(engine, dom);
        if engine.has_size_containers() {
            crate::layout::update_layout(page, engine, dom);
        }
        engine
            .computed_style(dom, element, pseudo)
            .map(|style| style.get(property))
            .unwrap_or_default()
    })
}
