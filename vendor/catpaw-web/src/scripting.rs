//! Script elements and the document parser
//! (<https://html.spec.whatwg.org/multipage/#prepare-the-script-element>).
//!
//! [`load_document`] drives an [`HtmlStream`]: the parser stops at every
//! `</script>`, the script runs (and may `document.write` more markup at the
//! insertion point), and parsing resumes. Scripts inserted by other scripts
//! are prepared from the tree-mutation hooks at the bottom of this module.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use catpaw_dom::{HtmlParseOptions, HtmlStream, NodeId, TreeChange, WriteQueue};
use catpaw_js::{EventTargetRef, Value};
use encoding_rs::Encoding;
use url::Url;

use crate::element::child_text_content;
use crate::event_loop::queue_task;
use crate::events;
use crate::generated::{DocumentReadyState, ReferrerPolicy};
use crate::mutation_observer;
use crate::navigation_timing;
use crate::net::{self, NetRequest, NetResult, RequestKind};
use crate::page::{ConsoleLevel, Cx, PageState};
use crate::stylesheets;

type ModuleCompletion = Box<dyn FnOnce(&mut Cx<'_>, NetResult)>;
enum PreloadedModule {
    Pending(Vec<ModuleCompletion>),
    Ready(NetResult),
}

/// Script-loading state of a page.
#[derive(Default)]
pub struct ScriptState {
    pub(crate) refresh: crate::refresh::Refresh,
    pub(crate) fragment_handled: Cell<bool>,
    pub(crate) script_url_sequence: Cell<u64>,
    pub(crate) script_url_blocked: Cell<bool>,
    pub(crate) csp: crate::csp::State,
    /// The parser of the document being loaded or rewritten.
    parser: RefCell<Option<Rc<HtmlStream>>>,
    wait: RefCell<Option<(Instant, ParserWait)>>,
    publish_partial: Cell<bool>,
    pub(crate) parser_waited: Cell<Duration>,
    /// The active parser was created by `document.open()`.
    script_created_parser: Cell<bool>,
    /// How many parser-inserted scripts are running (nested through
    /// `document.write`). While positive, `document.write` has an insertion
    /// point.
    parser_script_depth: Cell<u32>,
    /// Expectations may only be added before the body starts. Once a
    /// target has been parsed it stays satisfied even if later removed.
    render_links: RefCell<Option<Vec<NodeId>>>,
    credentials: RefCell<std::collections::HashMap<String, bool>>,
    module_policies: RefCell<std::collections::HashMap<String, ReferrerPolicy>>,
    pub(crate) document_policy: Cell<Option<ReferrerPolicy>>,
    inline_module: Cell<bool>,
    module_preloads: RefCell<std::collections::HashMap<Url, PreloadedModule>>,
    preload_size: Cell<usize>,
    preload_links: RefCell<std::collections::HashMap<NodeId, Url>>,
    integrity: RefCell<std::collections::HashMap<NodeId, (String, bool)>>,
    /// How many external or module scripts are running: while positive,
    /// `document.open()` (and `document.write()` without an insertion
    /// point) does nothing rather than wipe the document (the HTML
    /// standard's ignore-destructive-writes counter).
    ignore_destructive_writes: Cell<u32>,
    /// `defer` scripts, in document order, waiting for the end of parsing.
    deferred: RefCell<Vec<Deferred>>,
    /// Dynamic scripts whose force-async flag was explicitly cleared.
    ordered: RefCell<VecDeque<Deferred>>,
    /// Parser-blocking scripts discovered while executing a script that
    /// called document.write. Resume at the outermost script's return.
    writes: RefCell<VecDeque<(Option<NodeId>, WriteQueue)>>,
    /// Fetches that must finish before the `load` event.
    load_blockers: Cell<u32>,
    print_pending: Cell<bool>,
    printing: Cell<bool>,
    /// Parsing has ended; `load` fires once nothing blocks it.
    load_pending: Cell<bool>,
    /// The page's import map: specifier (or specifier prefix ending in `/`)
    /// to address.
    import_map: RefCell<Vec<(String, String)>>,
}

fn single_language(value: &str) -> Option<&str> {
    let value = value.trim_ascii();
    (!value.is_empty() && !value.contains(',') && !value.bytes().any(|b| b.is_ascii_whitespace()))
        .then_some(value)
}

pub(crate) fn language_meta(page: &PageState, node: NodeId) {
    let language = {
        let dom = page.dom.borrow();
        if !dom.is_html_element(node, "meta")
            || !dom
                .attr(node, "http-equiv")
                .is_some_and(|s| s.eq_ignore_ascii_case("content-language"))
            || dom.root_of(node) != dom.document()
        {
            return;
        }
        dom.attr(node, "content")
            .and_then(single_language)
            .map(str::to_owned)
    };
    if let Some(language) = language {
        page.dom.borrow_mut().set_default_language(language);
    }
}

/// Apply HTTP policy before parsing the first token of the document.
pub fn response_metadata(
    page: &PageState,
    headers: &[(String, String)],
    initiator: Option<&crate::NavigationReferrer>,
) {
    if let Some((_, value)) = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-language"))
        && let Some(tag) = single_language(value)
    {
        page.dom.borrow_mut().set_default_language(tag.to_owned());
    }
    if let Some(initiator) = initiator {
        page.document_state.borrow_mut().referrer = initiator
            .for_target(&page.url.borrow())
            .map(|value| value.to_string())
            .unwrap_or_default();
    }
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("content-security-policy") {
            crate::csp::install(page, value, false);
        } else if name.eq_ignore_ascii_case("content-security-policy-report-only") {
            crate::csp::install(page, value, true);
        }
        if name.eq_ignore_ascii_case("referrer-policy")
            && let Some(policy) = crate::referrer::from_header(value)
        {
            page.scripts.document_policy.set(Some(policy));
        }
        if name.eq_ignore_ascii_case("refresh") {
            crate::refresh::process(page, value);
        }
    }
}

impl ScriptState {
    /// Whether the document's `load` event is still to come.
    pub fn is_loading(&self) -> bool {
        self.parser.borrow().is_some() || self.load_pending.get() || self.parser_waiting()
    }

    pub fn parser_waiting(&self) -> bool {
        self.wait.borrow().is_some()
    }

    fn pause(&self, reason: ParserWait) {
        debug_assert!(!self.parser_waiting());
        *self.wait.borrow_mut() = Some((stylesheets::parser_deadline(), reason));
        self.publish_partial.set(true);
    }
}

/// Real time spent waiting on the child parser's network response.
pub fn take_parser_wait(page: &PageState) -> Duration {
    page.scripts.parser_waited.take()
}

/// A view should be published at the next frame scheduler turn.
pub fn take_partial_view(page: &PageState) -> bool {
    page.scripts.publish_partial.replace(false)
}

/// A network wait may outlive the call that fed data to a child parser.
/// Keep the prepared source, never a borrow of the DOM or a script realm.
enum ParserWait {
    Script { prepared: Deferred, line: u32 },
    End,
}

fn can_yield_parser(page: &PageState) -> bool {
    (page.frames.parent().is_some() || page.frames.has_commands())
        && !page.scripts.script_created_parser.get()
        && page.scripts.parser_script_depth.get() == 0
}

fn can_yield_for_styles(page: &PageState) -> bool {
    can_yield_parser(page) && stylesheets::blocking_sheets_pending(page)
}

pub(crate) fn resume_parser(cx: &mut Cx<'_>) -> bool {
    let page = cx.page;
    {
        let wait = page.scripts.wait.borrow();
        let Some((deadline, reason)) = wait.as_ref() else {
            return false;
        };
        if !stylesheets::scripts_can_resume(page, *deadline) {
            return false;
        }
        if let ParserWait::Script {
            prepared:
                Deferred {
                    pending: Pending::Fetch(slot),
                    ..
                },
            ..
        } = reason
            && slot.borrow().is_none()
            && (net::inflight(page) > 0 || !page.tasks.borrow().is_empty())
        {
            return false;
        }
    }
    let (_, reason) = page
        .scripts
        .wait
        .borrow_mut()
        .take()
        .expect("pending parser");
    crate::settle::with_initiator(page, crate::settle::Initiator::Parser, || match reason {
        ParserWait::End => after_styles(cx),
        ParserWait::Script { prepared, line } => {
            let Some(stream) = page.scripts.parser.borrow().clone() else {
                return;
            };
            cx.checkpoint();
            let el = prepared.element;
            if still_owned(page, el) {
                match prepared.pending {
                    Pending::Inline(source) => {
                        execute(cx, el, &source, prepared.url.as_str(), true, line)
                    }
                    Pending::Fetch(result) => {
                        let response = result
                            .borrow_mut()
                            .take()
                            .unwrap_or_else(|| Err("the request was abandoned".into()));
                        execute_fetched(cx, el, &prepared.url, response, true, false);
                    }
                }
            } else {
                page.scripts.integrity.borrow_mut().remove(&el);
            }
            if page.navigation.borrow().is_none() {
                drive_document(cx, &stream);
            }
        }
    });
    cx.checkpoint();
    true
}

fn still_owned(page: &PageState, el: NodeId) -> bool {
    let dom = page.dom.borrow();
    dom.contains(el)
        && dom.owner_document(el) == dom.document()
        && !crate::frames::script_adopted_from_view(page, el)
}

/// Where the source of a script waiting for the end of parsing comes from.
enum Pending {
    /// An external script being fetched.
    Fetch(Rc<RefCell<Option<NetResult>>>),
    /// An inline module script (inline classic scripts never wait).
    Inline(String),
}

struct Deferred {
    element: NodeId,
    url: Url,
    module: bool,
    pending: Pending,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ScriptKind {
    Classic,
    Module,
    ImportMap,
    /// A data block: not executed.
    Data,
}

pub const JAVASCRIPT_MIME_TYPES: &[&str] = &[
    "application/ecmascript",
    "application/javascript",
    "application/x-ecmascript",
    "application/x-javascript",
    "text/ecmascript",
    "text/javascript",
    "text/javascript1.0",
    "text/javascript1.1",
    "text/javascript1.2",
    "text/javascript1.3",
    "text/javascript1.4",
    "text/javascript1.5",
    "text/jscript",
    "text/livescript",
    "text/x-ecmascript",
    "text/x-javascript",
];

fn html_trim(text: &str) -> &str {
    text.trim_matches([' ', '\n', '\t', '\r', '\x0c'])
}

fn classify(type_attr: Option<&str>, language_attr: Option<&str>) -> ScriptKind {
    let ty = match (type_attr, language_attr) {
        (Some(""), _) => "text/javascript".to_string(),
        (Some(t), _) => html_trim(t).to_ascii_lowercase(),
        (None, Some(l)) if !l.is_empty() => format!("text/{}", l.to_ascii_lowercase()),
        _ => "text/javascript".to_string(),
    };
    if JAVASCRIPT_MIME_TYPES.contains(&ty.as_str()) {
        ScriptKind::Classic
    } else if type_attr.is_some_and(|t| t.eq_ignore_ascii_case("module")) {
        ScriptKind::Module
    } else if type_attr.is_some_and(|t| t.eq_ignore_ascii_case("importmap")) {
        ScriptKind::ImportMap
    } else {
        ScriptKind::Data
    }
}

/// Whether a specifier is "URL-like": resolved against the importing
/// module rather than looked up by name.
fn is_relative_specifier(specifier: &str) -> bool {
    specifier.starts_with('/') || specifier.starts_with("./") || specifier.starts_with("../")
}

/// Registers the `imports` of an import map (scopes and integrity are not
/// supported). Later maps add to earlier ones without overriding them.
fn register_import_map(cx: &mut Cx<'_>, json: &str) {
    let parsed: serde_json::Value = match serde_json::from_str(json) {
        Ok(value) => value,
        Err(e) => {
            cx.page.log(
                ConsoleLevel::Error,
                format!("Failed to parse the import map: {e}"),
            );
            return;
        }
    };
    let Some(imports) = parsed.get("imports").and_then(|i| i.as_object()) else {
        return;
    };
    let base = cx.page.base_url();
    let mut map = cx.page.scripts.import_map.borrow_mut();
    for (key, address) in imports {
        let Some(address) = address.as_str() else {
            continue;
        };
        let key = if is_relative_specifier(key) {
            match base.join(key) {
                Ok(url) => url.to_string(),
                Err(_) => continue,
            }
        } else {
            key.clone()
        };
        let address = if is_relative_specifier(address) {
            base.join(address).map(|u| u.to_string()).ok()
        } else {
            Url::parse(address).map(|u| u.to_string()).ok()
        };
        if let Some(address) = address
            && !map.iter().any(|(k, _)| *k == key)
        {
            map.push((key, address));
        }
    }
}

/// Resolves a module specifier imported from the module at `base`
/// (<https://html.spec.whatwg.org/multipage/#resolve-a-module-specifier>).
pub fn resolve_module_specifier(
    page: &crate::page::PageState,
    specifier: &str,
    base: &Url,
) -> Option<Url> {
    let as_url = if is_relative_specifier(specifier) {
        base.join(specifier).ok()
    } else {
        Url::parse(specifier).ok()
    };
    let normalized = as_url
        .as_ref()
        .map(Url::to_string)
        .unwrap_or_else(|| specifier.to_string());

    let map = page.scripts.import_map.borrow();
    if let Some((_, address)) = map.iter().find(|(key, _)| *key == normalized) {
        return Url::parse(address).ok();
    }
    // The longest matching prefix entry (`"lib/": "https://cdn.example/lib/"`).
    let prefix = map
        .iter()
        .filter(|(key, address)| {
            key.ends_with('/') && address.ends_with('/') && normalized.starts_with(key.as_str())
        })
        .max_by_key(|(key, _)| key.len());
    if let Some((key, address)) = prefix {
        return Url::parse(address)
            .ok()?
            .join(&normalized[key.len()..])
            .ok();
    }
    as_url
}

/// Decodes a fetched script or style sheet: the BOM wins, then the
/// Content-Type charset, then UTF-8.
pub(crate) fn decode_text(body: &[u8], content_type: Option<&str>) -> String {
    let charset = content_type.and_then(|ct| {
        ct.split(';').skip(1).find_map(|param| {
            let (name, value) = param.split_once('=')?;
            name.trim()
                .eq_ignore_ascii_case("charset")
                .then(|| value.trim().trim_matches('"').to_string())
        })
    });
    let encoding = charset
        .and_then(|label| Encoding::for_label(label.as_bytes()))
        .unwrap_or(encoding_rs::UTF_8);
    encoding.decode(body).0.into_owned()
}

fn fire_simple(cx: &mut Cx<'_>, el: NodeId, type_: &'static str) {
    if cx.dom().contains(el) {
        events::fire(cx, EventTargetRef::Node(el), type_, false, false);
    }
}

/// Position associated with the script that is being reported.
pub fn set_error_location(page: &PageState, site: catpaw_js::SourceSite) {
    *page.workers.error_site.borrow_mut() = Some(site);
}

/// Headless printing dispatches the page lifecycle without opening a
/// platform print dialog. A request while loading waits for completion.
pub fn request_print(cx: &mut Cx<'_>) {
    let state = &cx.page.scripts;
    if cx.page.frames.unloading() || state.printing.get() || cx.page.frames.id().is_none() {
        return;
    }
    if cx.page.document_state.borrow().ready_state != DocumentReadyState::Complete {
        state.print_pending.set(true);
        return;
    }
    state.printing.set(true);
    events::fire(cx, EventTargetRef::Window, "beforeprint", false, false);
    events::fire(cx, EventTargetRef::Window, "afterprint", false, false);
    state.printing.set(false);
}

/// The classic script's error visibility is decided before running it.
/// Keep this decision for callbacks even if the element is later removed.
pub fn classic_errors_muted(page: &PageState, el: NodeId, url: &str) -> bool {
    let base = page.url.borrow();
    url != base.as_str()
        && Url::parse(url).is_ok_and(|source| {
            matches!(source.scheme(), "http" | "https") && source.origin() != base.origin()
        })
        && page.dom.borrow().attr(el, "crossorigin").is_none()
}

/// Runs a classic script and reports an uncaught exception.
/// Runs a classic script whose source starts on line `line` of `url`
/// (inline scripts start where their element does).
fn execute(cx: &mut Cx<'_>, el: NodeId, source: &str, url: &str, parser_inserted: bool, line: u32) {
    let scripts = &cx.page.scripts;
    let previous = cx
        .page
        .document_state
        .borrow_mut()
        .current_script
        .replace(el);
    if parser_inserted {
        scripts
            .parser_script_depth
            .set(scripts.parser_script_depth.get() + 1);
    }
    let muted = classic_errors_muted(cx.page, el, url);
    let result = cx.script.eval_script(source, url, line);
    if parser_inserted {
        scripts
            .parser_script_depth
            .set(scripts.parser_script_depth.get() - 1);
    }
    cx.page.document_state.borrow_mut().current_script = previous;
    if let Err(e) = result {
        if muted {
            set_error_location(
                cx.page,
                catpaw_js::SourceSite {
                    url: String::new(),
                    line: 0,
                    column: 0,
                    function: String::new(),
                },
            );
            events::report_with_message(
                cx,
                &catpaw_js::Exception::Value(Value::Null),
                "Script error.".into(),
            );
        } else {
            if cx.page.workers.error_site.borrow().is_none() {
                set_error_location(
                    cx.page,
                    catpaw_js::SourceSite {
                        url: url.into(),
                        line: line.max(1),
                        column: 1,
                        function: String::new(),
                    },
                );
            }
            cx.report_exception(&e);
        }
    }
    if parser_inserted && scripts.parser_script_depth.get() == 0 {
        let stream = scripts.parser.borrow().clone();
        if let Some(stream) = stream {
            let queued = std::mem::take(&mut *scripts.writes.borrow_mut());
            for (script, queue) in queued {
                if let Some(el) = script {
                    run_parser_script(cx, el);
                }
                pump_inserted(cx, &stream, queue);
            }
        }
    }
}

/// Runs a module script. Returns whether it loaded and evaluated.
fn execute_module(cx: &mut Cx<'_>, element: NodeId, source: &str, url: &str) -> bool {
    // Inline module graphs can have distinct credential modes even
    // when their URL is the same as the document's.
    let include = cx
        .dom()
        .attr(element, "crossorigin")
        .is_some_and(|s| s.eq_ignore_ascii_case("use-credentials"));
    cx.page
        .scripts
        .credentials
        .borrow_mut()
        .insert(url.to_string(), include);
    // An inline graph has the document URL but its own fetch options.
    let inline = cx.dom().attr(element, "src").is_none();
    let previous_policy = if inline {
        let policy = script_policy(cx.page, element);
        cx.page
            .scripts
            .module_policies
            .borrow_mut()
            .insert(url.to_owned(), policy)
    } else {
        None
    };
    // `document.currentScript` is null while a module runs.
    let previous = cx.page.document_state.borrow_mut().current_script.take();
    let counter = &cx.page.scripts.ignore_destructive_writes;
    counter.set(counter.get() + 1);
    let was_inline = cx.page.scripts.inline_module.replace(inline);
    let result = cx.script.eval_module(source, url);
    cx.page.scripts.inline_module.set(was_inline);
    if inline {
        let mut policies = cx.page.scripts.module_policies.borrow_mut();
        if let Some(policy) = previous_policy {
            policies.insert(url.to_owned(), policy);
        } else {
            policies.remove(url);
        }
    }
    let counter = &cx.page.scripts.ignore_destructive_writes;
    counter.set(counter.get() - 1);
    cx.page.document_state.borrow_mut().current_script = previous;
    match result {
        Ok(()) => true,
        Err(catpaw_js::Exception::Dom {
            name: "NetworkError",
            ..
        }) => false,
        Err(e) => {
            // A fetched module with a parse, link or evaluation error
            // reports the exception on its global. Fetch itself succeeded.
            cx.report_exception(&e);
            true
        }
    }
}

/// Runs the body of a fetched script, or fires `error` if the fetch failed.
pub(crate) fn is_script(dom: &catpaw_dom::Dom, el: NodeId) -> bool {
    dom.element(el).is_some_and(|data| {
        &*data.name.local == "script" && (data.is_html() || data.name.ns == catpaw_dom::ns!(svg))
    })
}

pub(crate) fn blocked_script_type(response: &crate::net::NetResponse, module: bool) -> bool {
    // Fetch extracts the last valid non-wildcard MIME type from
    // all Content-Type fields. Quoted commas stay inside parameters.
    let mime = response
        .headers
        .iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case("content-type"))
        .flat_map(|(_, field)| crate::cors::split_header_value(field))
        .filter_map(|value| crate::mime::parse(&value))
        .map(|kind| kind.essence())
        .filter(|essence| essence != "*/*")
        .last()
        .unwrap_or_default();
    let nosniff = response.header("x-content-type-options").is_some_and(|s| {
        s.split(',')
            .next()
            .unwrap_or("")
            .trim()
            .eq_ignore_ascii_case("nosniff")
    });
    ((module || nosniff) && !JAVASCRIPT_MIME_TYPES.contains(&mime.as_str()))
        || mime.starts_with("image/")
        || mime.starts_with("audio/")
        || mime.starts_with("video/")
        || mime == "text/csv"
}

fn execute_fetched(
    cx: &mut Cx<'_>,
    el: NodeId,
    url: &Url,
    result: NetResult,
    parser_inserted: bool,
    module: bool,
) {
    let integrity = cx.page.scripts.integrity.borrow_mut().remove(&el);
    // A pending request belongs to the document which prepared it.
    if !still_owned(cx.page, el) {
        return;
    }
    match result {
        Ok(response)
            if integrity.as_ref().is_some_and(|(source, cors)| {
                let eligible = *cors
                    || matches!(response.url.scheme(), "data" | "blob")
                    || (!response.cross_origin_redirect
                        && response.url.origin() == crate::cors::request_origin(cx.page));
                !crate::integrity::matches(source, &response.body, eligible)
            }) =>
        {
            fire_simple(cx, el, "error");
        }
        Ok(response) if blocked_script_type(&response, module) => {
            fire_simple(cx, el, "error");
        }
        Ok(response) if response.is_success() && module => {
            let policy = response
                .header("referrer-policy")
                .and_then(crate::referrer::from_header)
                .unwrap_or_else(|| module_policy(cx.page, url));
            cx.page
                .scripts
                .module_policies
                .borrow_mut()
                .insert(response.url.to_string(), policy);
            // Module scripts are always UTF-8.
            let source = String::from_utf8_lossy(&response.body);
            let source = source.strip_prefix('\u{FEFF}').unwrap_or(&source);
            if execute_module(cx, el, source, response.url.as_str()) {
                fire_simple(cx, el, "load");
            } else {
                fire_simple(cx, el, "error");
            }
        }
        Ok(response) if response.is_success() => {
            let source = decode_text(&response.body, response.header("content-type"));
            let counter = &cx.page.scripts.ignore_destructive_writes;
            counter.set(counter.get() + 1);
            execute(cx, el, &source, response.url.as_str(), parser_inserted, 1);
            let counter = &cx.page.scripts.ignore_destructive_writes;
            counter.set(counter.get() - 1);
            fire_simple(cx, el, "load");
        }
        Ok(response) => {
            cx.page.log(
                ConsoleLevel::Error,
                format!("Failed to load script {url}: HTTP {}", response.status),
            );
            fire_simple(cx, el, "error");
        }
        Err(reason) => {
            cx.page.log(
                ConsoleLevel::Error,
                format!("Failed to load script {url}: {reason}"),
            );
            fire_simple(cx, el, "error");
        }
    }
}

/// Delays the document's `load` event until a matching [`unblock_load`].
pub fn block_load(page: &PageState) {
    let scripts = &page.scripts;
    scripts.load_blockers.set(scripts.load_blockers.get() + 1);
}

pub fn unblock_load(page: &PageState) {
    let scripts = &page.scripts;
    scripts
        .load_blockers
        .set(scripts.load_blockers.get().saturating_sub(1));
    maybe_fire_load(page);
}

/// Prepares a script element: decides whether and when it runs.
fn prepare(cx: &mut Cx<'_>, el: NodeId, parser_inserted: bool) {
    prepare_script(cx, el, parser_inserted, false)
}

fn prepare_script(cx: &mut Cx<'_>, el: NodeId, parser_inserted: bool, may_pause: bool) {
    if cx.page.config.sandbox_scripts {
        return;
    }
    let (src, kind, is_async, is_defer) = {
        let mut dom = cx.dom_mut();
        let Some(data) = dom.element(el) else { return };
        if !is_script(&dom, el)
            || data.script_already_started
            || dom.owner_document(el) != dom.document()
        {
            return;
        }
        let svg = !data.is_html();
        let src = if svg {
            data.attr("href").or_else(|| {
                data.attrs
                    .iter()
                    .find(|attr| {
                        attr.name.ns == catpaw_dom::ns!(xlink) && &*attr.name.local == "href"
                    })
                    .map(|attr| attr.value.as_str())
            })
        } else {
            data.attr("src")
        }
        .map(str::to_string);
        let kind = classify(
            data.attr("type"),
            if svg { None } else { data.attr("language") },
        );
        let flags = (
            data.has_attr("async") || (!parser_inserted && data.script_force_async),
            data.has_attr("defer"),
        );
        let nomodule = !svg && data.has_attr("nomodule");
        if src.is_none() && child_text_content(&dom, el).is_empty() {
            if parser_inserted
                && !data.has_attr("async")
                && let Some(data) = dom.element_mut(el)
            {
                data.script_force_async = true;
            }
            return;
        }
        if !dom.is_connected(el) {
            return;
        }
        // Data blocks never run, and neither do the fallbacks meant for
        // browsers without module support.
        if kind == ScriptKind::Data || (kind == ScriptKind::Classic && nomodule) {
            return;
        }
        let legacy_handler = !svg
            && kind == ScriptKind::Classic
            && data
                .attr("for")
                .zip(data.attr("event"))
                .is_some_and(|(target, event)| {
                    !html_trim(target).eq_ignore_ascii_case("window")
                        || !matches!(
                            html_trim(event).to_ascii_lowercase().as_str(),
                            "onload" | "onload()"
                        )
                });
        dom.set_script_already_started(el, true);
        if legacy_handler {
            return;
        }
        (src, kind, flags.0, flags.1)
    };
    let module = kind == ScriptKind::Module;
    if src.is_none() && crate::csp::active(cx.page) {
        let dom = cx.dom();
        if !crate::csp::inline(
            cx.page,
            "script-src-elem",
            &child_text_content(&dom, el),
            dom.attr(el, "nonce"),
        ) {
            return;
        }
    }

    if kind == ScriptKind::ImportMap {
        if src.is_none() {
            let json = child_text_content(&cx.dom(), el);
            register_import_map(cx, &json);
        }
        return;
    }

    let Some(src) = src else {
        let source = child_text_content(&cx.dom(), el);
        let url = if module {
            cx.page.base_url()
        } else {
            cx.page.url.borrow().clone()
        };
        if !module {
            // The parser stands at the end tag: the source began as many
            // lines up as it has line breaks.
            let line = if parser_inserted {
                let parser = cx.page.scripts.parser.borrow().clone();
                parser.map_or(1, |p| {
                    let breaks = source.matches('\n').count() as u64;
                    p.current_line().saturating_sub(breaks).max(1) as u32
                })
            } else {
                1
            };
            if parser_inserted && may_pause && can_yield_for_styles(cx.page) {
                cx.page.scripts.pause(ParserWait::Script {
                    prepared: Deferred {
                        element: el,
                        url,
                        module: false,
                        pending: Pending::Inline(source),
                    },
                    line,
                });
                return;
            }
            execute(cx, el, &source, url.as_str(), parser_inserted, line);
        } else if parser_inserted && !is_async {
            // Module scripts are deferred, inline ones included.
            cx.page.scripts.deferred.borrow_mut().push(Deferred {
                element: el,
                url,
                module: true,
                pending: Pending::Inline(source),
            });
        } else {
            block_load(cx.page);
            queue_task(cx.page, "module script", move |cx| {
                if !execute_module(cx, el, &source, url.as_str()) {
                    fire_simple(cx, el, "error");
                }
                unblock_load(cx.page);
            });
        }
        return;
    };

    let url = (!src.is_empty())
        .then(|| cx.page.resolve_document_url(&src))
        .flatten();
    let Some(url) = url else {
        queue_task(cx.page, "script error", move |cx| {
            fire_simple(cx, el, "error")
        });
        return;
    };
    if !crate::csp::external(cx.page, "script-src-elem", &url, cx.dom().attr(el, "nonce")) {
        queue_task(cx.page, "script policy error", move |cx| {
            fire_simple(cx, el, "error")
        });
        return;
    }
    let mut request = NetRequest::get(url.clone(), RequestKind::Script);
    let policy = script_policy(cx.page, el);
    request.referrer = crate::referrer::determine(policy, &cx.page.url.borrow(), &url);
    if module {
        cx.page
            .scripts
            .module_policies
            .borrow_mut()
            .insert(url.to_string(), policy);
    }

    let cors = cx
        .dom()
        .attr(el, "crossorigin")
        .map(|s| s.eq_ignore_ascii_case("use-credentials"));
    let use_cors = module || cors.is_some() && matches!(url.scheme(), "http" | "https");
    if let Some(integrity) = cx.dom().attr(el, "integrity").filter(|s| !s.is_empty()) {
        cx.page
            .scripts
            .integrity
            .borrow_mut()
            .insert(el, (integrity.to_owned(), use_cors));
    }
    let include = cors.unwrap_or(false);
    if parser_inserted && !module && !is_async && !is_defer {
        // A subframe may have its own network load, or the caller may
        // have just created a sibling that needs a turn while this script
        // blocks parsing. Keep this document's load pending until the
        // response arrives, including when a later adoption cancels execution.
        if may_pause && matches!(url.scheme(), "http" | "https") && cx.page.net().is_some() {
            let slot = Rc::new(RefCell::new(None));
            let result = slot.clone();
            start_script(cx.page, request, false, cors, policy, move |_, outcome| {
                *result.borrow_mut() = Some(outcome);
            });
            cx.page.scripts.pause(ParserWait::Script {
                prepared: Deferred {
                    element: el,
                    url,
                    module: false,
                    pending: Pending::Fetch(slot),
                },
                line: 1,
            });
            return;
        }
        if can_yield_for_styles(cx.page) {
            stylesheets::wait_for_blocking_sheets(cx);
        }
        // The parser waits for the script, but the window can still paint
        // and run timers while a network response is outstanding.
        let result = if use_cors {
            let out = crate::cors::cors_script_request(
                cx.page,
                url.clone(),
                include,
                "script",
                request.referrer,
                policy,
            );
            crate::cors::send_blocking(cx.page, out).map(|r| r.response)
        } else if cx.page.scripts.parser_script_depth.get() == 0
            && cx.page.scripts.render_links.borrow().is_some()
            && (cx.page.raf.borrow().is_requested()
                || cx
                    .page
                    .timers
                    .borrow()
                    .next_deadline()
                    .is_some_and(|t| t <= cx.page.clock.peek() + 250.))
            && matches!(request.url.scheme(), "http" | "https")
            && cx.page.net().is_some()
        {
            crate::event_loop::parser_fetch(cx, el, request)
        } else {
            net::fetch_blocking(cx.page, request)
        };
        let result = if use_cors {
            result
        } else {
            enforce_script_policy(cx.page, result)
        };
        execute_fetched(cx, el, &url, result, true, false);
        return;
    }

    if parser_inserted && !is_async && (module || is_defer) {
        // Fetched while parsing continues; run in order when it ends.
        let result = Rc::new(RefCell::new(None));
        let slot = result.clone();
        start_script(
            cx.page,
            request,
            module,
            cors,
            policy,
            move |_cx, outcome| {
                *slot.borrow_mut() = Some(outcome);
            },
        );
        cx.page.scripts.deferred.borrow_mut().push(Deferred {
            element: el,
            url,
            module,
            pending: Pending::Fetch(result),
        });
        return;
    }

    if !parser_inserted && !is_async {
        // Start every fetch immediately. Only the head of the ordered
        // list may execute, even if a later network request finishes first.
        block_load(cx.page);
        let slot = Rc::new(RefCell::new(None));
        cx.page.scripts.ordered.borrow_mut().push_back(Deferred {
            element: el,
            url,
            module,
            pending: Pending::Fetch(slot.clone()),
        });
        start_script(
            cx.page,
            request,
            module,
            cors,
            policy,
            move |cx, outcome| {
                *slot.borrow_mut() = Some(outcome);
                // A response can arrive while the current module graph is
                // being linked. A later task can run its own dependency jobs.
                queue_task(cx.page, "ordered scripts", |cx| {
                    loop {
                        let item = {
                            let mut ordered = cx.page.scripts.ordered.borrow_mut();
                            let Some(front) = ordered.front() else {
                                break;
                            };
                            let Pending::Fetch(ready) = &front.pending else {
                                break;
                            };
                            let Some(result) = ready.borrow_mut().take() else {
                                break;
                            };
                            (ordered.pop_front().expect("ready head"), result)
                        };
                        let (entry, result) = item;
                        execute_fetched(cx, entry.element, &entry.url, result, false, entry.module);
                        unblock_load(cx.page);
                    }
                });
            },
        );
        return;
    }

    // Unordered scripts run as soon as their own fetch completes.
    block_load(cx.page);
    start_script(
        cx.page,
        request,
        module,
        cors,
        policy,
        move |cx, outcome| {
            let execute = move |cx: &mut Cx<'_>| {
                execute_fetched(cx, el, &url, outcome, false, module);
                unblock_load(cx.page);
            };
            if module {
                // The asynchronous job executor may itself be pumping the
                // network. Do not fire load before that executor can run.
                queue_task(cx.page, "external module", execute);
            } else {
                execute(cx);
            }
        },
    );
}

fn script_policy(page: &PageState, el: NodeId) -> ReferrerPolicy {
    page.dom
        .borrow()
        .attr(el, "referrerpolicy")
        .and_then(|value| crate::referrer::from_token(&value.to_ascii_lowercase()))
        .or(page.scripts.document_policy.get())
        .unwrap_or(ReferrerPolicy::Empty)
}

pub(crate) fn module_policy(page: &PageState, url: &Url) -> ReferrerPolicy {
    page.scripts
        .module_policies
        .borrow()
        .get(url.as_str())
        .copied()
        .or(page.scripts.document_policy.get())
        .unwrap_or(ReferrerPolicy::Empty)
}

/// A fetched module can supply the policy for its descendants.
pub fn module_response_policy(page: &PageState, url: &Url, value: &str) {
    if let Some(policy) = crate::referrer::from_header(value) {
        page.scripts
            .module_policies
            .borrow_mut()
            .insert(url.to_string(), policy);
    }
}

/// An inline script has a base URL, but never occupies that URL's
/// entry in the external module map.
pub fn inline_module(page: &PageState) -> bool {
    page.scripts.inline_module.get()
}

pub(crate) fn ready_preload(page: &PageState, url: &Url, destination: &str) -> Option<NetResult> {
    if destination != "script" {
        return None;
    }
    match page.scripts.module_preloads.borrow().get(url) {
        Some(PreloadedModule::Ready(response)) => Some(response.clone()),
        _ => None,
    }
}

/// Avoid speculative requests with different policy, credentials or source.
pub fn may_prefetch_module(page: &PageState, base: &Url) -> bool {
    module_policy(page, base) == ReferrerPolicy::Empty
        && *page.url.borrow() == *base
        && page.scripts.module_preloads.borrow().is_empty()
}

/// JSON module MIME types must be valid HTTP tokens on both sides of the slash.
pub fn json_mime(essence: &str) -> bool {
    essence.split_once('/').is_some_and(|(kind, subtype)| {
        crate::cors::is_header_name(kind)
            && crate::cors::is_header_name(subtype)
            && (matches!(essence, "application/json" | "text/json") || subtype.ends_with("+json"))
    })
}

/// Propagate the root module's credentials setting through its graph.
pub fn module_credentials(page: &PageState, base: &Url, target: &Url) -> bool {
    if base != target {
        let policy = module_policy(page, base);
        page.scripts
            .module_policies
            .borrow_mut()
            .entry(target.to_string())
            .or_insert(policy);
    }
    let mut credentials = page.scripts.credentials.borrow_mut();
    let include = credentials.get(base.as_str()).copied().unwrap_or(false);
    *credentials.entry(target.to_string()).or_insert(include)
}

fn enforce_script_policy(page: &PageState, result: NetResult) -> NetResult {
    let response = result?;
    if !crate::cors::resource_allowed(&crate::cors::request_origin(page), &response) {
        return Err("Cross-Origin-Resource-Policy blocked a script".into());
    }
    Ok(response)
}

/// Link preloads and their eventual module consumers join one CORS
/// transfer. A preload caches bytes only and cannot execute the module.
pub(crate) fn request_module(
    page: &PageState,
    url: Url,
    include: bool,
    destination: &'static str,
    referrer: Option<Url>,
    policy: ReferrerPolicy,
    done: impl FnOnce(&mut Cx<'_>, NetResult) + 'static,
) {
    if destination == "script" {
        let mut map = page.scripts.module_preloads.borrow_mut();
        if let Some(entry) = map.get_mut(&url) {
            match entry {
                PreloadedModule::Pending(waiters) => waiters.push(Box::new(done)),
                PreloadedModule::Ready(response) => {
                    let result = response.clone();
                    queue_task(page, "module preload", move |cx| done(cx, result));
                }
            }
            return;
        }
    }
    crate::cors::fetch_module(page, url, include, destination, referrer, policy, done);
}

pub(crate) fn preload_module(page: &PageState, el: NodeId, url: Url) {
    let (include, integrity, as_type, allowed) = {
        let d = page.dom.borrow();
        if !d.is_connected(el) || page.config.sandbox_scripts {
            return;
        }
        if page.scripts.preload_links.borrow().get(&el) == Some(&url) {
            return;
        }
        let include = d
            .attr(el, "crossorigin")
            .is_some_and(|s| s.eq_ignore_ascii_case("use-credentials"));
        (
            include,
            d.attr(el, "integrity").unwrap_or("").to_owned(),
            d.attr(el, "as").unwrap_or("").to_ascii_lowercase(),
            crate::csp::external(page, "script-src-elem", &url, d.attr(el, "nonce")),
        )
    };
    page.scripts
        .preload_links
        .borrow_mut()
        .insert(el, url.clone());
    let target = url.clone();
    let required = integrity.clone();
    let notify = move |cx: &mut Cx<'_>, result: NetResult| {
        let current = cx.page.scripts.preload_links.borrow().get(&el) == Some(&target);
        if current && cx.dom().contains(el) && cx.dom().is_connected(el) {
            let ok = result.is_ok_and(|response| {
                response.is_success()
                    && !blocked_script_type(&response, true)
                    && crate::integrity::matches(&integrity, &response.body, true)
            });
            fire_simple(cx, el, if ok { "load" } else { "error" });
        }
    };
    if !allowed
        || !matches!(
            as_type.as_str(),
            "" | "script"
                | "worker"
                | "sharedworker"
                | "serviceworker"
                | "audioworklet"
                | "paintworklet"
        )
    {
        queue_task(page, "module preload error", move |cx| {
            notify(cx, Err("Blocked module preload".into()))
        });
        return;
    }
    let policy = script_policy(page, el);
    let source = page.url.borrow().clone();
    let existing = page.scripts.module_preloads.borrow().contains_key(&url);
    if existing || page.scripts.module_preloads.borrow().len() >= 128 {
        request_module(page, url, include, "script", Some(source), policy, notify);
        return;
    }
    page.scripts
        .module_policies
        .borrow_mut()
        .insert(url.to_string(), policy);
    page.scripts
        .credentials
        .borrow_mut()
        .insert(url.to_string(), include);
    page.scripts.module_preloads.borrow_mut().insert(
        url.clone(),
        PreloadedModule::Pending(vec![Box::new(notify)]),
    );
    crate::cors::fetch_module(
        page,
        url.clone(),
        include,
        "script",
        Some(source),
        policy,
        move |cx, result| {
            let scripts = &cx.page.scripts;
            let Some(PreloadedModule::Pending(waiters)) =
                scripts.module_preloads.borrow_mut().remove(&url)
            else {
                return;
            };
            let result = result.and_then(|response| {
                if !crate::integrity::matches(&required, &response.body, true) {
                    return Err("Module preload failed integrity verification".into());
                }
                Ok(response)
            });
            let size = result.as_ref().map_or(0, |v| v.body.len());
            let total = scripts.preload_size.get().saturating_add(size);
            if total <= 16 * 1024 * 1024 {
                scripts.preload_size.set(total);
                scripts
                    .module_preloads
                    .borrow_mut()
                    .insert(url, PreloadedModule::Ready(result.clone()));
            }
            for f in waiters {
                f(cx, result.clone());
            }
        },
    );
}

fn start_script(
    page: &PageState,
    request: NetRequest,
    module: bool,
    cors: Option<bool>,
    policy: ReferrerPolicy,
    done: impl FnOnce(&mut Cx<'_>, NetResult) + 'static,
) {
    if module {
        let include = cors.unwrap_or(false);
        page.scripts
            .credentials
            .borrow_mut()
            .entry(request.url.to_string())
            .or_insert(include);
        let policy = module_policy(page, &request.url);
        request_module(
            page,
            request.url,
            include,
            "script",
            request.referrer,
            policy,
            done,
        );
    } else if let Some(include) = cors
        && matches!(request.url.scheme(), "http" | "https")
    {
        crate::cors::fetch_module(
            page,
            request.url,
            include,
            "script",
            request.referrer,
            policy,
            done,
        );
    } else {
        net::start_request(page, request, move |cx, result| {
            done(cx, enforce_script_policy(cx.page, result))
        });
    }
}

/// The internal resource link is valid only when the resolved URL
/// identifies an element in this document.
fn expected_target(page: &PageState, dom: &catpaw_dom::Dom, el: NodeId) -> Option<String> {
    let has = |attr: &str, token: &str| {
        dom.attr(el, attr).is_some_and(|s| {
            s.split_ascii_whitespace()
                .any(|s| s.eq_ignore_ascii_case(token))
        })
    };
    if !dom.is_html_element(el, "link")
        || !dom.is_connected(el)
        || !has("rel", "expect")
        || !has("blocking", "render")
        || !stylesheets::media_applies(page, dom.attr(el, "media"))
    {
        return None;
    }
    let url = page.resolve_document_url(dom.attr(el, "href")?)?;
    // A URL slice before the fragment still includes its delimiter.
    if url.as_str().split('#').next() != page.url.borrow().as_str().split('#').next() {
        return None;
    }
    let fragment = url.fragment()?;
    Some(String::from_utf8_lossy(&net::percent_decode(fragment.as_bytes())).into_owned())
}

pub(crate) fn rendering_blocked(page: &PageState, script: NodeId) -> bool {
    let mut links = page.scripts.render_links.borrow_mut();
    let dom = page.dom.borrow();
    if links.is_none() {
        if crate::document::body(&dom, dom.document()).is_none() {
            return true;
        }
        let head = crate::document::head(&dom, dom.document());
        *links = Some(
            head.into_iter()
                .flat_map(|id| dom.shadow_including_tree(id))
                .filter(|&el| expected_target(page, &dom, el).is_some())
                .collect(),
        );
    }
    let links = links.as_mut().expect("body initialized");
    links.retain(|&el| {
        let Some(name) = expected_target(page, &dom, el) else {
            return false;
        };
        if name.is_empty() {
            return true;
        }
        !dom.descendants(dom.document()).any(|node| {
            let named = dom.attr(node, "id") == Some(&name)
                || (dom.is_html_element(node, "a") && dom.attr(node, "name") == Some(&name));
            // An ancestor open at this insertion point can still gain children.
            named && !dom.ancestors(script).any(|open| open == node)
        })
    });
    !links.is_empty()
}

fn run_parser_script(cx: &mut Cx<'_>, el: NodeId) {
    rendering_blocked(cx.page, el);
    // Script-created and nested parsers must complete synchronously.
    // A child parser may prepare the script now and wait before running it.
    stylesheets::wait_for_blocking_sheets(cx);
    // Microtasks queued by earlier scripts run before the next one starts.
    cx.checkpoint();
    prepare(cx, el, true);
}

/// Runs the parser, then lets the rest of the page react to the tree
/// changes it made. Scripts do not run inside `run`.
fn parse<R>(cx: &mut Cx<'_>, run: impl FnOnce() -> R) -> R {
    let page = cx.page;
    page.dom.borrow_mut().log_changes(true);
    let result = run();
    let changes = {
        let mut dom = page.dom.borrow_mut();
        let changes = dom.take_changes();
        dom.log_changes(false);
        changes
    };
    let mut inserted = Vec::new();
    for change in &changes {
        if let TreeChange::Inserted { node, .. } = *change {
            if page.dom.borrow().is_html_element(node, "style") {
                stylesheets::style_inserted(page, node, true);
            }
            if let Some(el) = page.dom.borrow().element(node) {
                for attr in &el.attrs {
                    if attr.name.ns.is_empty() && &*attr.name.local == "autofocus" {
                        crate::autofocus::connected(page, node);
                    }
                    if attr.name.local.starts_with("on") {
                        events::content_handler_changed(page, node, &attr.name.local);
                    }
                }
            }
            crate::csp::meta(page, node);
            crate::csp::style_attribute(page, node);
            crate::refresh::meta(page, node);
            language_meta(page, node);
            crate::referrer::meta(page, node);
            stylesheets::link_changed(page, node, true);
            crate::frames::iframe_changed(page, node);
            crate::canvas::load_image(page, node);
            inserted.push(node);
        }
    }
    {
        let dom = page.dom.borrow();
        if inserted
            .iter()
            .any(|&n| crate::document::is_nameable(&dom, n))
        {
            page.document_names.changed();
        }
    }
    for &node in inserted.iter().rev() {
        if page.dom.borrow().is_html_element(node, "input") {
            crate::element::reconcile_radio(cx, node);
        }
    }
    for &node in &inserted {
        crate::validation::refresh(cx, node);
    }
    crate::custom_elements::parser_inserted(page, &inserted);
    mutation_observer::parser_changed(page, &changes);
    result
}

fn pump(cx: &mut Cx<'_>, stream: &HtmlStream) {
    loop {
        let script = {
            let _span = crate::profile::span("parse", || "html".to_string());
            parse(cx, || stream.pump())
        };
        let Some(script) = script else { return };
        if can_yield_parser(cx.page) {
            rendering_blocked(cx.page, script);
            cx.checkpoint();
            prepare_script(cx, script, true, true);
        } else {
            run_parser_script(cx, script);
        }
        if cx.page.scripts.parser_waiting() || cx.page.navigation.borrow().is_some() {
            return;
        }
    }
}

fn set_ready_state(cx: &mut Cx<'_>, state: DocumentReadyState) {
    cx.page.document_state.borrow_mut().ready_state = state;
    let timing = &cx.page.timing;
    match state {
        DocumentReadyState::Interactive => {
            navigation_timing::reached(cx.page, &timing.dom_interactive)
        }
        DocumentReadyState::Complete => navigation_timing::reached(cx.page, &timing.dom_complete),
        DocumentReadyState::Loading => {}
    }
    let document = cx.document();
    events::fire(
        cx,
        EventTargetRef::Node(document),
        "readystatechange",
        false,
        false,
    );
}

fn maybe_fire_load(page: &PageState) {
    let scripts = &page.scripts;
    if !scripts.load_pending.get() || scripts.load_blockers.get() > 0 {
        return;
    }
    scripts.load_pending.set(false);
    queue_task(page, "load", |cx| {
        set_ready_state(cx, DocumentReadyState::Complete);
        navigation_timing::reached(cx.page, &cx.page.timing.load_start);
        events::fire(cx, EventTargetRef::Window, "load", false, false);
        navigation_timing::reached(cx.page, &cx.page.timing.load_end);
        events::fire(cx, EventTargetRef::Window, "pageshow", false, false);
        crate::view_transitions::reveal(cx);
        cx.page.frames.complete();
        if cx.page.scripts.print_pending.replace(false) {
            request_print(cx);
        }
        crate::refresh::start(cx.page);
    });
}

/// <https://html.spec.whatwg.org/multipage/#the-end>
fn finish_parsing(cx: &mut Cx<'_>) {
    crate::media_elements::finish_tracks(cx);
    set_ready_state(cx, DocumentReadyState::Interactive);

    if can_yield_for_styles(cx.page) {
        cx.page.scripts.pause(ParserWait::End);
        return;
    }
    stylesheets::wait_for_blocking_sheets(cx);
    after_styles(cx);
}

fn after_styles(cx: &mut Cx<'_>) {
    let deferred = std::mem::take(&mut *cx.page.scripts.deferred.borrow_mut());
    for script in deferred {
        if !still_owned(cx.page, script.element) {
            cx.page
                .scripts
                .integrity
                .borrow_mut()
                .remove(&script.element);
            continue;
        }
        match script.pending {
            Pending::Inline(source) => {
                cx.checkpoint();
                if !execute_module(cx, script.element, &source, script.url.as_str()) {
                    fire_simple(cx, script.element, "error");
                }
            }
            Pending::Fetch(slot) => {
                // Wait for this script's fetch; other fetches complete
                // meanwhile, and so do queued tasks (a data URL's answer
                // is one).
                while slot.borrow().is_none() {
                    if net::inflight(cx.page) > 0 {
                        net::deliver(cx, Some(Duration::from_millis(50)));
                    } else if !crate::event_loop::run_one_task(cx) {
                        break;
                    }
                }
                // Without a network the failure arrives as a task instead.
                if slot.borrow().is_none() && cx.page.net().is_none() {
                    *slot.borrow_mut() = Some(Err("no network available".to_string()));
                }
                let result = slot
                    .borrow_mut()
                    .take()
                    .unwrap_or_else(|| Err("the request was abandoned".to_string()));
                cx.checkpoint();
                execute_fetched(
                    cx,
                    script.element,
                    &script.url,
                    result,
                    false,
                    script.module,
                );
            }
        }
        if cx.page.navigation.borrow().is_some() {
            return;
        }
    }

    if !cx.page.scripts.fragment_handled.replace(true) && cx.page.url.borrow().fragment().is_some()
    {
        crate::fragment::navigate(cx, true);
    }
    let document = cx.document();
    navigation_timing::reached(cx.page, &cx.page.timing.dom_content_loaded_start);
    events::fire(
        cx,
        EventTargetRef::Node(document),
        "DOMContentLoaded",
        true,
        false,
    );
    navigation_timing::reached(cx.page, &cx.page.timing.dom_content_loaded_end);
    cx.page.scripts.load_pending.set(true);
    maybe_fire_load(cx.page);
}

fn new_stream(cx: &Cx<'_>) -> Rc<HtmlStream> {
    let options = HtmlParseOptions {
        scripting_enabled: !cx.page.config.sandbox_scripts,
        iframe_srcdoc: false,
        url: Some(cx.page.url.borrow().clone()),
    };
    Rc::new(HtmlStream::new(cx.page.dom.clone(), &options))
}

/// How many of a document's scripts the preload scan starts ahead.
const MAX_PRELOADED_SCRIPTS: usize = 256;

/// Starts fetching the external scripts a document names before the
/// parser reaches them, as a browser's preload scanner does: a script the
/// parser waits for is fetched while the ones after it are on their way.
/// A scan of the text, not a parse: a `src` in a comment costs a request,
/// nothing more.
fn preload_scripts(page: &PageState, html: &str) {
    let mut started = 0;
    let mut rest = html;
    while let Some(at) = rest.find("<script") {
        rest = &rest[at + "<script".len()..];
        if !rest.starts_with(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>') {
            continue;
        }
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        // Module requests and their redirects need the origin/credentials
        // policy chosen for the script at preparation time.
        if tag_attribute(tag, "referrerpolicy").is_some()
            || tag_attribute(tag, "crossorigin").is_some()
            || page.scripts.document_policy.get().is_some()
            || classify(tag_attribute(tag, "type"), tag_attribute(tag, "language"))
                != ScriptKind::Classic
        {
            continue;
        }
        let Some(src) = tag_attribute(tag, "src") else {
            continue;
        };
        let Some(url) = page.resolve_document_url(src.trim()) else {
            continue;
        };
        if !matches!(url.scheme(), "http" | "https") {
            continue;
        }
        let mut request = NetRequest::get(url.clone(), RequestKind::Script);
        request.referrer = crate::referrer::for_document(page, &url);
        net::prefetch(page, request);
        started += 1;
        if started >= MAX_PRELOADED_SCRIPTS {
            break;
        }
    }
}

/// The value of the attribute `name` among a start tag's attributes
/// (`tag` is what follows the tag name, up to `>`).
fn tag_attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let bytes = tag.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && !matches!(bytes[i], b'=' | b'/')
        {
            i += 1;
        }
        if start == i {
            break;
        }
        let attribute = &tag[start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = "";
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let from = i;
            if i < bytes.len() && matches!(bytes[i], b'"' | b'\'') {
                let quote = bytes[i];
                i += 1;
                let from = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                value = &tag[from..i];
                i += 1;
            } else {
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                value = &tag[from..i];
            }
        }
        if attribute.eq_ignore_ascii_case(name) {
            return Some(value);
        }
    }
    None
}

/// Parses `html` as the page's document, running scripts as they are
/// encountered. A child frame can hand a blocking stylesheet wait to
/// its event loop. The load event follows completion of the parser and
/// any pending async scripts.
pub fn load_document(cx: &mut Cx<'_>, html: &str) {
    let mime = cx.page.document_state.borrow().content_type.clone();
    if mime.ends_with("+xml") || matches!(mime.as_str(), "text/xml" | "application/xml") {
        load_xml(cx, html, mime);
        return;
    }
    if !cx.page.config.sandbox_scripts
        && !html
            .as_bytes()
            .windows(8)
            .any(|word| word.eq_ignore_ascii_case(b"referrer"))
        && !crate::csp::active(cx.page)
        && !html
            .as_bytes()
            .windows(23)
            .any(|word| word.eq_ignore_ascii_case(b"content-security-policy"))
    {
        preload_scripts(cx.page, html);
    }
    let stream = new_stream(cx);
    *cx.page.scripts.parser.borrow_mut() = Some(stream.clone());
    let page = cx.page;
    crate::settle::with_initiator(page, crate::settle::Initiator::Parser, || {
        stream.push(html);
        drive_document(cx, &stream);
    });
    cx.checkpoint();
}

fn drive_document(cx: &mut Cx<'_>, stream: &HtmlStream) {
    pump(cx, stream);
    if cx.page.scripts.parser_waiting() {
        return;
    }
    parse(cx, || stream.finish());
    *cx.page.scripts.parser.borrow_mut() = None;
    if cx.page.navigation.borrow().is_none() {
        finish_parsing(cx);
    }
}

/// XML keeps names, namespace declarations and CDATA sections. Parse the
/// entire tree before running scripts, so fatal XML errors never execute.
fn load_xml(cx: &mut Cx<'_>, source: &str, mime: String) {
    let document = cx.document();
    {
        let mut dom = cx.dom_mut();
        let data = dom.document_data_mut();
        data.is_xml = true;
        data.content_type = Some(mime);
        data.url = Some(cx.page.url.borrow().clone());
    }
    let errors = catpaw_dom::parse_xml_into(&cx.page.dom, document, source);
    let broken = crate::implementation::is_fatal(&errors)
        || cx.dom().child_elements(document).next().is_none();
    if broken {
        let mut dom = cx.dom_mut();
        for n in dom.children(document).collect::<Vec<_>>() {
            dom.detach(n);
        }
        let error = dom.create_html_element("parsererror", vec![]);
        let text = dom.create_text(format!(
            "XML parsing error: {}",
            errors.first().map_or("no document element", |s| s.as_ref())
        ));
        dom.append_child(error, text);
        dom.append_child(document, error);
        dom.adopt_subtree(document, document);
    } else {
        let declaration=cx.dom().first_child(document).filter(|&n|matches!(cx.dom().kind(n),catpaw_dom::NodeKind::ProcessingInstruction{target,..} if target=="xml"));
        if let Some(n) = declaration {
            cx.dom_mut().detach(n);
        }
        let nodes: Vec<_> = cx
            .dom()
            .descendants(document)
            .filter(|&n| cx.dom().element(n).is_some())
            .collect();
        for node in nodes {
            if !cx.dom().contains(node) || !cx.dom().is_connected(node) {
                continue;
            }
            stylesheets::link_changed(cx.page, node, true);
            crate::frames::iframe_changed(cx.page, node);
            crate::canvas::load_image(cx.page, node);
            if is_script(&cx.dom(), node) {
                run_parser_script(cx, node);
            }
            if cx.page.navigation.borrow().is_some() {
                return;
            }
        }
    }
    finish_parsing(cx);
    cx.checkpoint();
}

/// Opening an HTML input stream clears listeners belonging to the old
/// document tree, including shadow descendants. Keep detached nodes alone.
pub(crate) fn clear_document_listeners(page: &PageState, document: NodeId) {
    let dom = page.dom.borrow();
    let mut listeners = page.listeners.borrow_mut();
    for node in dom.shadow_including_tree(document) {
        listeners.remove(&EventTargetRef::Node(node));
    }
    if document == dom.document() {
        listeners.remove(&EventTargetRef::Window);
    }
}

/// `document.open()`: once the document has loaded, starts over with an
/// empty document and a fresh parser.
pub(crate) fn document_open(cx: &mut Cx<'_>) {
    if cx.page.frames.unloading() {
        return;
    }
    if cx.page.scripts.parser.borrow().is_some() {
        return;
    }
    // An external script (an ad, a widget loaded late) does not get to
    // wipe the document.
    if cx.page.scripts.ignore_destructive_writes.get() > 0 {
        cx.page.log(
            ConsoleLevel::Warn,
            "A call to document.write() or document.open() from an external script was ignored",
        );
        return;
    }
    let document = cx.document();
    clear_document_listeners(cx.page, document);
    crate::node::replace_all(cx, None, document);
    cx.dom_mut().document_data_mut().quirks_mode = catpaw_dom::QuirksMode::NoQuirks;
    let stream = new_stream(cx);
    *cx.page.scripts.parser.borrow_mut() = Some(stream);
    cx.page.scripts.script_created_parser.set(true);
    cx.page.scripts.render_links.borrow_mut().take();
    cx.page.document_state.borrow_mut().ready_state = DocumentReadyState::Loading;
}

/// `document.close()`: ends a parse started by `document.open()`.
pub(crate) fn document_close(cx: &mut Cx<'_>) {
    if cx.page.frames.unloading() {
        return;
    }
    if !cx.page.scripts.script_created_parser.get() {
        return;
    }
    let stream = cx.page.scripts.parser.borrow_mut().take();
    cx.page.scripts.script_created_parser.set(false);
    if let Some(stream) = stream {
        parse(cx, || stream.finish());
        finish_parsing(cx);
    }
}

/// `document.write()`.
pub(crate) fn document_write(cx: &mut Cx<'_>, text: &str) {
    if cx.page.frames.unloading() {
        return;
    }
    let scripts = &cx.page.scripts;
    if scripts.parser.borrow().is_none() {
        document_open(cx);
    } else if scripts.parser_script_depth.get() == 0 && !scripts.script_created_parser.get() {
        // The parser is active but this script is not running at its
        // insertion point (an async script, a timer): the write is ignored,
        // as it would otherwise wipe the document.
        cx.page.log(
            ConsoleLevel::Warn,
            "document.write() from an asynchronous script was ignored",
        );
        return;
    }
    let Some(stream) = cx.page.scripts.parser.borrow().clone() else {
        return;
    };
    let queue = WriteQueue::new(text);
    if !scripts.writes.borrow().is_empty() {
        scripts.writes.borrow_mut().push_back((None, queue));
        return;
    }
    pump_inserted(cx, &stream, queue);
}

fn pump_inserted(cx: &mut Cx<'_>, stream: &HtmlStream, queue: WriteQueue) {
    while let Some(script) = parse(cx, || stream.pump_write(&queue)) {
        let blocked = cx.page.scripts.parser_script_depth.get() > 0
            && cx.dom().element(script).is_some_and(|data| {
                data.has_attr("src")
                    && !data.has_attr("defer")
                    && !data.has_attr("async")
                    && classify(data.attr("type"), data.attr("language")) == ScriptKind::Classic
            });
        if blocked {
            cx.page
                .scripts
                .writes
                .borrow_mut()
                .push_back((Some(script), queue));
            return;
        }
        run_parser_script(cx, script);
        if !cx.page.scripts.writes.borrow().is_empty() {
            cx.page.scripts.writes.borrow_mut().push_back((None, queue));
            return;
        }
    }
}

pub fn script_async(cx: &Cx<'_>, el: NodeId) -> bool {
    cx.dom()
        .element(el)
        .is_some_and(|e| e.script_force_async || e.has_attr("async"))
}

pub fn set_script_async(cx: &mut Cx<'_>, el: NodeId, value: bool) -> catpaw_js::Fallible<()> {
    if let Some(data) = cx.dom_mut().element_mut(el) {
        data.script_force_async = false;
    }
    if value {
        crate::element::set_attr(cx, el, "async", String::new())
    } else {
        crate::element::remove_attr(cx, el, "async");
        Ok(())
    }
}

// ---- tree-mutation hooks ---------------------------------------------------

/// Called after script inserted `inserted` under `parent`.
pub(crate) fn nodes_inserted(cx: &mut Cx<'_>, parent: NodeId, inserted: &[NodeId]) {
    let (connected, has_media, has_frames, has_forms) = {
        let dom = cx.dom();
        (
            dom.is_connected(parent),
            dom.has_media(),
            dom.has_frames(),
            dom.has_form_controls(),
        )
    };
    if has_media {
        if inserted
            .iter()
            .any(|&node| cx.dom().is_html_element(node, "track"))
        {
            crate::media_elements::tracks_changed(cx, parent);
        }
        if inserted
            .iter()
            .any(|&n| cx.dom().is_html_element(n, "source"))
        {
            crate::media_elements::select_resource(cx, parent, false);
        }
        if cx.dom().is_html_element(parent, "picture") {
            crate::canvas::update_picture(cx.page, parent);
        }
    }
    if crate::csp::active(cx.page) {
        let nodes = {
            let dom = cx.dom();
            inserted
                .iter()
                .flat_map(|&n| dom.traverse(n))
                .filter(|&id| dom.attr(id, "style").is_some())
                .collect::<Vec<_>>()
        };
        for node in nodes {
            crate::csp::style_attribute(cx.page, node)
        }
    }
    if !connected {
        let dom = cx.dom();
        if dom.root_of(parent) == dom.owner_document(parent) {
            for &node in inserted {
                for n in dom.traverse(node) {
                    crate::refresh::meta(cx.page, n);
                }
            }
        }
        return;
    }
    let mut images = Vec::new();
    let mut languages = Vec::new();
    let (scripts, links, named): (Vec<NodeId>, Vec<NodeId>, bool) = {
        let dom = cx.dom();
        let mut scripts = Vec::new();
        let mut links = Vec::new();
        let mut named = false;
        // Content added to a script element that has not run yet.
        if is_script(&dom, parent) {
            scripts.push(parent);
        } else if dom.is_html_element(parent, "style") {
            stylesheets::style_text_changed(cx.page, parent);
        }
        for &node in inserted {
            for n in dom.traverse(node) {
                let Some(element) = dom.element(n) else {
                    continue;
                };
                if element.attr("autofocus").is_some() {
                    crate::autofocus::connected(cx.page, n);
                }
                let html = element.is_html();
                match &*element.name.local {
                    "meta" if html => {
                        crate::csp::meta(cx.page, n);
                        crate::refresh::meta(cx.page, n);
                        crate::referrer::meta(cx.page, n);
                        languages.push(n);
                    }
                    "img" if html => images.push(n),
                    "script" if html || element.name.ns == catpaw_dom::ns!(svg) => {
                        scripts.push(n);
                        continue;
                    }
                    "option" | "selectedcontent" if html => {
                        scripts.push(n);
                        continue;
                    }
                    "link" | "style" if html => {
                        links.push(n);
                        continue;
                    }
                    _ => {}
                }
                named = named || crate::document::is_nameable(&dom, n);
            }
        }
        (scripts, links, named)
    };
    for node in languages {
        language_meta(cx.page, node);
    }
    if named {
        cx.page.document_names.changed();
    }
    if crate::custom_elements::has_definitions(cx.page) {
        crate::custom_elements::nodes_inserted(cx.page, inserted);
    }
    if has_frames {
        crate::frames::nodes_inserted(cx.page, inserted);
    }
    for node in images {
        crate::canvas::load_image(cx.page, node);
    }
    if has_forms {
        crate::forms::options_changed(cx.page, inserted);
    }
    for link in links {
        if cx.dom().is_html_element(link, "style") {
            stylesheets::style_inserted(cx.page, link, false);
        }
        stylesheets::link_changed(cx.page, link, false);
    }
    if !scripts.is_empty() {
        let mut options = Vec::new();
        for item in scripts {
            if is_script(&cx.dom(), item) {
                crate::forms::connected_options(cx, &options, false);
                options.clear();
                prepare(cx, item, false);
            } else {
                options.push(item);
            }
        }
        crate::forms::connected_options(cx, &options, false);
    }
}

/// Called after a character data node's data changed.
pub(crate) fn character_data_changed(cx: &Cx<'_>, node: NodeId) {
    let script = {
        let dom = cx.dom();
        if let Some(parent) = dom.parent(node)
            && dom.is_html_element(parent, "style")
        {
            stylesheets::style_text_changed(cx.page, parent);
        }
        dom.parent(node)
            .filter(|&p| is_script(&dom, p) && dom.is_connected(p))
    };
    if let Some(script) = script {
        // Preparing may run the script; do it from a task rather than from
        // inside the mutation that triggered it.
        queue_task(cx.page, "script text changed", move |cx| {
            prepare(cx, script, false)
        });
    }
}

/// Called after the `src` attribute of a script element was set.
pub(crate) fn src_attribute_set(cx: &mut Cx<'_>, el: NodeId) {
    let connected = cx.dom().is_connected(el);
    if connected {
        prepare(cx, el, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_script_types() {
        assert_eq!(classify(None, None), ScriptKind::Classic);
        assert_eq!(classify(Some(""), None), ScriptKind::Classic);
        assert_eq!(
            classify(Some(" Text/JavaScript "), None),
            ScriptKind::Classic
        );
        assert_eq!(classify(Some("module"), None), ScriptKind::Module);
        assert_eq!(classify(Some("application/json"), None), ScriptKind::Data);
        assert_eq!(classify(Some("text/template"), None), ScriptKind::Data);
        assert_eq!(classify(None, Some("JavaScript")), ScriptKind::Classic);
        assert_eq!(classify(None, Some("vbscript")), ScriptKind::Data);
    }

    #[test]
    fn decodes_scripts_by_bom_then_charset() {
        assert_eq!(
            decode_text(b"var a='\xE9'", Some("text/javascript; charset=latin1")),
            "var a='é'"
        );
        assert_eq!(decode_text("x='é'".as_bytes(), None), "x='é'");
        assert_eq!(
            decode_text(b"\xEF\xBB\xBFx=1", Some("text/javascript; charset=latin1")),
            "x=1"
        );
    }
}
