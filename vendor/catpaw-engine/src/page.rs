//! One page: fetch the document, parse it while running its scripts, and
//! drive the event loop until the page settles.
//!
//! A page is a tree of frames. Each frame is a page state and script
//! realm of its own (see `catpaw_web::frames`), all on this thread; the
//! engine opens the frames the documents ask for, runs their event loops
//! in turns, and carries messages between them.

use std::cell::{Ref, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::time::Instant;

use catpaw_bindings_boa::BoaPage;
use catpaw_dom::Dom;
use catpaw_dom::NodeId;
use catpaw_fetch::FetchedDocument;
use catpaw_js::Value;
use catpaw_net::{NetConfig, NetError};
use catpaw_web::event_loop::{self, LoopLimits, LoopReport, StopReason};
use catpaw_web::frames::{self, FrameCommand, FrameId, FrameTree};
use catpaw_web::generated::DocumentReadyState;
use catpaw_web::net::{NetRequest, RequestKind};
use catpaw_web::page::NavigationRequest;
use catpaw_web::settle::PendingReport;
use catpaw_web::workers::{self, WorkerCommand, WorkerId};
use catpaw_web::{ConsoleLevel, DialogPolicy, PageConfig, PageState, promises, scripting};
use url::Url;

use crate::net::{EngineNet, SharedNet};

/// How many frames a page may have besides the top one.
pub const MAX_FRAMES: usize = 32;
/// How deep frames may nest (the top page is at depth 0).
pub const MAX_FRAME_DEPTH: u32 = 8;
/// How many workers a page (frames included) may run at once.
pub const MAX_WORKERS: usize = 16;
/// Virtual time one frame or worker may advance before the others get a
/// turn.
const FRAME_SLICE_MS: f64 = 1000.0;

/// The stack of a page thread. Deeply nested documents and scripts recurse
/// in native code; the memory is only committed as it is used.
pub const PAGE_STACK_SIZE: usize = 256 * 1024 * 1024;

/// How long each hop of a frame's document may take. The document's
/// `load` waits for the frame, so one that does not answer (an ad or a
/// tracker, often) must not hold it up for the whole network timeout; a
/// popup's document may take its time.
const FRAME_DOCUMENT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

/// Per-navigation controller initialization. Capture the serializer at
/// realm creation, before site code can change the language intrinsics.
#[derive(Clone, Debug)]
pub struct InspectorStartup {
    pub mapper: &'static str,
    pub scripts: Vec<InspectorScript>,
}

#[derive(Clone, Debug)]
pub struct InspectorScript {
    pub id: String,
    pub source: String,
    pub arguments: String,
}

#[derive(Clone, Debug)]
pub struct PageOptions {
    /// Host-provided platform extensions run before the parser and outside the DOM.
    pub document_start: Option<std::sync::Arc<str>>,
    pub inspector_start: Option<std::sync::Arc<InspectorStartup>>,
    pub net: NetConfig,
    /// The page's view of itself. Its user agent is taken from `net`.
    pub page: PageConfig,
    /// Bounds on the event loop run that follows each document load.
    pub limits: LoopLimits,
    /// How many navigations in a row (`location.href = ...` chains) to
    /// follow before giving up.
    pub max_navigations: usize,
    /// `localStorage` to start from, by serialized origin
    /// (`https://example.com`): what earlier runs saved.
    pub storage: HashMap<String, Vec<(String, String)>>,
}

impl Default for PageOptions {
    fn default() -> Self {
        Self {
            document_start: None,
            inspector_start: None,
            net: NetConfig::default(),
            page: PageConfig::default(),
            limits: LoopLimits::default(),
            max_navigations: 5,
            storage: HashMap::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Net(#[from] NetError),
    #[error("script engine: {0}")]
    Script(String),
    #[error("could not start the page thread: {0}")]
    Thread(std::io::Error),
    #[error("the page thread panicked")]
    Panicked,
    /// The group was closed before the call could run (see `group`).
    #[error("the browsing context group is closed")]
    GroupClosed,
}

/// Facts about the response the current document was parsed from.
#[derive(Clone, Debug)]
pub struct DocumentInfo {
    /// The document URL (after redirects).
    pub url: Url,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub mime: Option<String>,
    pub encoding: &'static str,
    pub body_bytes: usize,
    pub redirects: usize,
    cross_origin_redirect: bool,
    pub cloudflare_challenge: bool,
}

impl DocumentInfo {
    fn from_fetch(doc: &FetchedDocument) -> Self {
        let response = &doc.response;
        Self {
            url: response.url.clone(),
            status: response.status.as_u16(),
            headers: response
                .headers
                .iter()
                .map(|(name, value)| {
                    (
                        name.as_str().to_string(),
                        String::from_utf8_lossy(value.as_bytes()).into_owned(),
                    )
                })
                .collect(),
            mime: response.mime_essence(),
            encoding: doc.decoded.encoding,
            body_bytes: response.body.len(),
            redirects: response.redirect_chain.len(),
            cross_origin_redirect: response
                .redirect_chain
                .iter()
                .any(|v| v.origin() != response.url.origin()),
            cloudflare_challenge: response.is_cloudflare_challenge(),
        }
    }

    fn local(url: &Url, html: &str) -> Self {
        Self {
            url: url.clone(),
            status: 200,
            headers: Vec::new(),
            mime: Some("text/html".to_string()),
            encoding: "UTF-8",
            body_bytes: html.len(),
            redirects: 0,
            cross_origin_redirect: false,
            cloudflare_challenge: false,
        }
    }
}

/// A frame below the top one.
struct Frame {
    id: FrameId,
    /// The parent frame, or the opener of a popup.
    parent: FrameId,
    /// The `iframe` element in the parent's document; `None` for a popup.
    element: Option<NodeId>,
    depth: u32,
    // Dropped before `net`: the page state refers to it.
    boa: BoaPage,
    net: Rc<EngineNet>,
    /// The serialized origin its messages carry (`srcdoc` and blank
    /// frames take their parent's).
    origin: String,
    report: LoopReport,
    virtual_used: f64,
    /// Whether the parent has been told the frame loaded.
    load_reported: bool,
    /// Navigations since the user last acted: a chain of them (a reload
    /// loop in script) stops at `max_navigations`.
    navigations: usize,
}

/// A script realm the engine runs: the top page, a frame, or a worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScopeId {
    Frame(FrameId),
    Worker(u32),
}

/// A running dedicated worker.
struct WorkerRun {
    key: u32,
    dedicated: bool,
    /// The scope that made it.
    owner: ScopeId,
    /// Its number in the owner's page.
    local: WorkerId,
    // Dropped before `net`: the page state refers to it.
    boa: BoaPage,
    net: Rc<EngineNet>,
    report: LoopReport,
    virtual_used: f64,
    /// How many of the scope's uncaught errors were relayed to the owner.
    errors_seen: usize,
}

/// A worker of a page, as the embedder sees it.
#[derive(Clone, Debug)]
pub struct WorkerInfo {
    pub key: u32,
    pub dedicated: bool,
    pub owner: ScopeId,
    pub url: Url,
}

/// What an embedder decides about a navigation before it is fetched
/// (see [`Page::set_navigation_gate`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gate {
    /// Fetch it.
    Allow,
    /// Keep it, unfetched, until [`Page::release_held`] or
    /// [`Page::drop_held`].
    Hold,
    /// Refuse it, for this reason.
    Deny(String),
}

/// A navigation about to be fetched, as a gate sees it. A popup's first
/// document can be allowed or refused; holding lets it through.
#[derive(Debug)]
pub struct GateRequest<'a> {
    pub frame: FrameId,
    /// The top frame or a popup: a document a tab shows, not a frame
    /// within one.
    pub top_level: bool,
    pub method: &'a str,
    pub url: &'a Url,
    /// A submission's body and its content type.
    pub body: Option<&'a (String, Vec<u8>)>,
}

/// Decides about navigations; see [`Page::set_navigation_gate`].
pub type NavigationGate = Box<dyn FnMut(&GateRequest<'_>) -> Gate>;

/// A navigation a gate held.
#[derive(Clone, Debug)]
pub struct HeldNavigation {
    /// Its hold number (shared with held requests): what a release or a
    /// drop names.
    pub id: u64,
    pub frame: FrameId,
    pub request: NavigationRequest,
    referrer: Option<Url>,
}

/// Something that happened to a page's frames, for the embedder to report
/// (see [`Page::take_events`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageEvent {
    /// `window.open()` opened a top-level page of its own.
    PopupOpened {
        frame: FrameId,
        opener: FrameId,
        url: Url,
    },
    /// A popup closed (itself, or with its opener's frame).
    PopupClosed { frame: FrameId },
    /// A frame (the top one included) loaded another document.
    Navigated {
        frame: FrameId,
        method: String,
        url: Url,
        status: u16,
    },
    /// A frame could not load the document it was sent to.
    NavigationFailed {
        frame: FrameId,
        url: Url,
        error: String,
    },
    /// The gate held a navigation (see [`Page::held_navigations`]).
    NavigationHeld {
        id: u64,
        frame: FrameId,
        method: String,
        url: Url,
    },
    /// A held navigation went unsent: its frame asked for another one, or
    /// loaded another document, or closed.
    HoldDropped { id: u64 },
    /// A request script made was not sent: the gate refused it, or it
    /// needed an approval it could not wait for (synchronous requests,
    /// sockets).
    RequestBlocked {
        method: String,
        url: Url,
        reason: String,
    },
    /// The gate refused a navigation.
    NavigationBlocked {
        frame: FrameId,
        url: Url,
        reason: String,
    },
    /// A navigation brought a file to save rather than a page to show (an
    /// attachment, a type pages are not made of, a `download` link): the
    /// document stayed, and the file is kept (see [`Page::downloads`]).
    Download {
        url: Url,
        name: String,
        mime: String,
        size: usize,
        /// Where the file is being saved, when it is.
        saved_to: Option<std::path::PathBuf>,
    },
}

/// A file a navigation brought (see [`PageEvent::Download`]).
#[derive(Clone, Debug)]
pub struct Download {
    pub url: Url,
    pub name: String,
    pub mime: String,
    /// The bytes, the first [`DOWNLOAD_KEPT`] of them; none when the file
    /// is saved to disk.
    pub bytes: Vec<u8>,
    /// Its size: as declared, for a file being saved (0 when unknown).
    pub size: usize,
    /// The file on disk and how saving it goes, when the client saves
    /// downloads (see `catpaw_net::NetClient::set_download_dir`).
    pub saved: Option<std::sync::Arc<catpaw_net::DownloadProgress>>,
}

/// The most of one download a page keeps.
pub const DOWNLOAD_KEPT: usize = 8 * 1024 * 1024;
/// Downloads a page keeps, the latest.
const DOWNLOADS_KEPT: usize = 8;

/// The file a response is when it is not a page: an attachment, a type
/// pages are not made of, or what a `download` link asked for. A file the
/// client saves to disk comes with its progress, its bytes not in memory.
fn as_download(fetched: &FetchedDocument, asked: Option<&str>) -> Option<Download> {
    let response = &fetched.response;
    if !catpaw_net::download::is_download(response.status, &response.headers, asked) {
        return None;
    }
    let mime = response.mime_essence().unwrap_or_default();
    let name =
        catpaw_net::download::download_name(&response.url, &response.headers, asked.unwrap_or(""));
    let (bytes, size) = match &response.saved {
        Some(saved) => (Vec::new(), saved.total().unwrap_or(0) as usize),
        None => {
            let size = response.body.len();
            (response.body[..size.min(DOWNLOAD_KEPT)].to_vec(), size)
        }
    };
    Some(Download {
        url: response.url.clone(),
        name,
        mime,
        bytes,
        size,
        saved: response.saved.clone(),
    })
}

/// A frame of a page, as the embedder sees it.
#[derive(Clone, Debug)]
pub struct FrameInfo {
    pub id: FrameId,
    pub parent: Option<FrameId>,
    pub url: Url,
    pub depth: u32,
    /// A popup (`window.open()`), a top-level page of its own.
    pub popup: bool,
    /// The `iframe` element in the parent's document (`None` for the top
    /// page and popups).
    pub element: Option<NodeId>,
}

/// A debugger command can observe an unresolved promise after the event
/// loop becomes idle. Keep its result on this page's owning thread.
pub struct Inspection {
    state: std::rc::Weak<PageState>,
    scope: ScopeId,
    token: u64,
    slot: Rc<RefCell<Option<Result<String, String>>>>,
}

impl Inspection {
    /// Return the mapped response once. A navigation invalidates the
    /// old realm even if the replacement document has the same URL.
    pub fn poll(&self, page: &Page) -> Option<Result<String, String>> {
        if !page
            .scope_page(self.scope)
            .is_some_and(|p| self.state.ptr_eq(&Rc::downgrade(p)))
        {
            return Some(Err("Execution context was destroyed.".into()));
        }
        self.slot.borrow_mut().take()
    }
    pub fn scope(&self) -> ScopeId {
        self.scope
    }
}

impl Drop for Inspection {
    fn drop(&mut self) {
        if let Some(page) = self.state.upgrade() {
            promises::unwatch(&page, self.token);
        }
    }
}

/// Completion values with no object identity, accessors or promise jobs.
/// Keep them out of the JS mapper when a controller requests a direct value.
pub enum InspectionPrimitive {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    String(String),
}

pub enum InspectionResult {
    Primitive(InspectionPrimitive),
    Ready(String),
    Pending(Inspection),
}

/// A loaded page. Lives on the thread that created it.
pub struct Page {
    // Dropped before `net`: the page state refers to it.
    boa: BoaPage,
    /// The frames below the top one, in opening order.
    frames: Vec<Frame>,
    /// The documents on their way for frames (see `pump_documents`).
    loading: Vec<DocumentLoad>,
    /// The tree the frames' pages share.
    tree: Rc<RefCell<FrameTree>>,
    /// The dedicated workers of the page and its frames.
    workers: Vec<WorkerRun>,
    next_worker: u32,
    /// The frame actions and evaluations address.
    current: FrameId,
    inspector_worlds: HashMap<(FrameId, String), BoaPage>,
    selected_world: Option<(FrameId, String)>,
    net: Rc<EngineNet>,
    document: DocumentInfo,
    /// The documents loaded on the way here, oldest first.
    navigations: Vec<Url>,
    /// The session history: the entries back and forward go through.
    session: Vec<Url>,
    session_index: usize,
    /// `localStorage` by origin: what the run started with, updated from
    /// documents as they are left.
    storage: HashMap<String, Vec<(String, String)>>,
    options: PageOptions,
    report: LoopReport,
    top_virtual_used: f64,
    /// What happened since the embedder last asked.
    events: Vec<PageEvent>,
    gate: Option<NavigationGate>,
    /// What the gate holds, at most one navigation per frame.
    held: Vec<HeldNavigation>,
    /// Files navigations brought, the latest last.
    downloads: Vec<Download>,
    /// Set while a held navigation is released: it passes the gate.
    releasing: bool,
}

/// Why an action could not be carried out.
#[derive(Debug, thiserror::Error)]
pub enum ActionError {
    #[error("no element matches {0:?}")]
    NotFound(String),
    #[error("{0:?} is not a valid selector")]
    BadSelector(String),
    #[error("{0}")]
    Input(#[from] catpaw_web::input::InputError),
    #[error(transparent)]
    Engine(#[from] EngineError),
    #[error("no frame is open for {0:?}")]
    NoFrame(String),
}

/// A frame (or popup) opened, whose first document is on its way (see
/// `Page::open_frame`).
#[derive(Clone, Copy)]
struct PendingFrame {
    parent: FrameId,
    id: FrameId,
    element: Option<NodeId>,
    depth: u32,
}

impl PendingFrame {
    /// The frame does not open: `load` fires on its element as for a
    /// document that failed to load; a popup is forgotten.
    fn fail(&self, page: &PageState) {
        if let Some(element) = self.element {
            frames::frame_failed(page, element);
        } else {
            page.frames.tree().borrow_mut().remove(self.id);
        }
    }
}

/// A document on its way for a frame, fetched hop by hop off the page's
/// thread (`EngineNet::start_document_hop`), each redirect judged here
/// before the next hop goes (see `Page::pump_documents`).
struct DocumentLoad {
    /// Service workers get a turn before an in-scope document request
    /// starts on the network. The weak reply expires on cancellation.
    service: Option<Rc<RefCell<Option<Option<catpaw_web::net::NetResult>>>>>,
    /// The frame whose page waits for the hop as for a request of its
    /// own, the hop started on its network: the parent for a frame's
    /// first document, the frame itself for another in its place.
    tracker: FrameId,
    /// The hop under way, as the tracker's network numbers it.
    token: u64,
    /// The frame the document is for.
    frame: FrameId,
    purpose: LoadPurpose,
    method: String,
    /// The URL of the hop under way.
    url: Url,
    body: Option<(String, Vec<u8>)>,
    referrer: catpaw_web::NavigationReferrer,
    /// The URLs of the hops before it.
    chain: Vec<Url>,
    hop_timeout: Option<std::time::Duration>,
    /// The navigation was approved: hops the gate would hold go on.
    approved: bool,
}

impl DocumentLoad {
    /// The URL the document was asked for at.
    fn first_url(&self) -> &Url {
        self.chain.first().unwrap_or(&self.url)
    }
}

enum LoadPurpose {
    /// The frame's first document.
    Open(PendingFrame),
    /// Another document in place of the frame's.
    Navigate(NavigationRequest),
}

/// Where a document goes in the frame tree.
struct Placement {
    incoming: Option<catpaw_web::view_transitions::NavigationSnapshot>,
    frame: FrameId,
    sandboxed_storage: bool,
    sandboxed_scripts: bool,
    sandboxed_domain: bool,
    tree: Rc<RefCell<FrameTree>>,
    viewport: Option<(u32, u32)>,
    /// Session history entries before and after the document (the top
    /// page only).
    history: (u32, u32),
}

fn permission(tokens: &str, flag: &str) -> bool {
    tokens
        .split_ascii_whitespace()
        .any(|s| s.eq_ignore_ascii_case(flag))
}

fn response_sandbox(info: &DocumentInfo, config: &mut PageConfig) {
    for (_, value) in info
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("content-security-policy"))
    {
        for policy in value.split(',') {
            if let Some(tokens) = policy.split(';').find(|s| {
                s.split_ascii_whitespace()
                    .next()
                    .is_some_and(|name| name.eq_ignore_ascii_case("sandbox"))
            }) {
                config.sandbox_domain = true;
                config.sandbox_origin |= !permission(tokens, "allow-same-origin");
                config.sandbox_scripts |= !permission(tokens, "allow-scripts");
                config.block_popups |= !permission(tokens, "allow-popups");
            }
        }
    }
}

fn data_document(url: &Url) -> Option<(DocumentInfo, String)> {
    let response = catpaw_web::net::data_url_response(url)?.ok()?;
    Some(local_document(url, response))
}

fn local_document(url: &Url, response: catpaw_web::net::NetResponse) -> (DocumentInfo, String) {
    let mime = response
        .header("content-type")
        .unwrap_or("text/plain")
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let decoded = String::from_utf8_lossy(&response.body);
    let text = if matches!(
        mime.as_str(),
        "text/html" | "text/xml" | "application/xml" | "image/svg+xml" | "application/xhtml+xml"
    ) {
        decoded.into_owned()
    } else {
        format!(
            "<pre>{}</pre>",
            decoded
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        )
    };
    let mut info = DocumentInfo::local(url, &text);
    info.mime = Some(mime);
    info.status = response.status;
    info.body_bytes = response.body.len();
    info.headers = response.headers;
    (info, text)
}

/// Parses `html` as the document at `info.url` in a new realm, running its
/// scripts. The event loop is left to the frame scheduler.
fn load(
    net: &Rc<EngineNet>,
    info: &DocumentInfo,
    html: &str,
    referrer: Option<&catpaw_web::NavigationReferrer>,
    options: &PageOptions,
    storage: &HashMap<String, Vec<(String, String)>>,
    placement: Placement,
) -> Result<BoaPage, EngineError> {
    let mut config = options.page.clone();
    config.user_agent = options.net.user_agent.clone();
    if let Some((width, height)) = placement.viewport {
        config.viewport_width = width;
        config.viewport_height = height;
    }
    config.sandbox_origin |= placement.sandboxed_storage;
    config.sandbox_scripts |= placement.sandboxed_scripts;
    config.sandbox_domain |= placement.sandboxed_domain;
    response_sandbox(info, &mut config);
    let opaque = config.sandbox_origin;
    config.history_before = placement.history.0;
    config.history_after = placement.history.1;
    let state = PageState::new(info.url.clone(), config);
    if !html.is_empty() {
        state.dom.borrow_mut().reserve_for_input(html.as_bytes());
    }
    let state = placement
        .tree
        .borrow_mut()
        .attach_storage(state, placement.frame, opaque, storage);
    state.set_net(net.clone());
    catpaw_web::view_transitions::accept_navigation(&state, placement.incoming);
    state.frames.place(placement.frame, placement.tree);
    state.frames.assign_cluster(&state, &info.headers);
    if !state.config.sandbox_origin && !state.config.sandbox_scripts {
        let network = Rc::downgrade(net);
        let document_start = options.document_start.clone();
        let inspector_start = options.inspector_start.clone();
        state
            .frames
            .set_initial_factory(Box::new(move |parent, frame, element, count, depth| {
                if count > MAX_FRAMES || depth > MAX_FRAME_DEPTH {
                    return None;
                }
                let tree = parent.frames.tree();
                let url = Url::parse("about:blank").ok()?;
                let source = tree.borrow().frame_source(frame, &parent.url.borrow());
                let placement = Placement {
                    incoming: None,
                    frame,
                    viewport: element
                        .map(|element| frames::frame_viewport(parent, element))
                        .or_else(|| tree.borrow().popup_size(frame)),
                    tree,
                    sandboxed_scripts: false,
                    sandboxed_storage: false,
                    sandboxed_domain: parent.config.sandbox_domain,
                    history: (0, 0),
                };
                let child_net = Rc::new(network.upgrade()?.child());
                let base = PageOptions {
                    page: parent.config.clone(),
                    net: NetConfig {
                        user_agent: parent.config.user_agent.clone(),
                        ..Default::default()
                    },
                    document_start: document_start.clone(),
                    inspector_start: inspector_start.clone(),
                    ..Default::default()
                };
                let info = DocumentInfo::local(&url, "");
                let child = load(
                    &child_net,
                    &info,
                    "",
                    Some(&source),
                    &base,
                    &HashMap::new(),
                    placement,
                )
                .ok()?;
                Some(Box::new((child, child_net)))
            }));
    }
    {
        let mut document = state.document_state.borrow_mut();
        document.charset = info.encoding.to_string();
        if let Some(mime) = &info.mime {
            state.dom.borrow_mut().document_data_mut().content_type = Some(mime.clone());
            document.content_type = mime.clone();
        }
    }
    scripting::response_metadata(&state, &info.headers, referrer);
    let mut boa = BoaPage::new(state).map_err(EngineError::Script)?;
    if options.page.track_scripts {
        boa.context().set_script_journal(true);
    }
    for binding in &options.page.inspector_bindings {
        boa.add_inspector_binding(binding)
            .map_err(EngineError::Script)?;
    }
    if let Some(source) = &options.document_start {
        boa.eval(source).map_err(EngineError::Script)?;
    }
    if let Some(start) = &options.inspector_start {
        let controller = boa.with_cx(|cx| {
            let function = cx
                .script
                .eval_script(start.mapper, "crowser:inspector", 1)
                .map_err(|e| EngineError::Script(cx.script.describe_exception(&e)))?;
            let controller = cx
                .script
                .as_callback(&function)
                .ok_or_else(|| EngineError::Script("Missing controller".to_string()))?;
            for script in &start.scripts {
                // An exception in one registered script must not cancel the
                // navigation or prevent later initializers from running.
                if let Ok(function) = cx.script.eval_script(&script.source, "crowser:preload", 1) {
                    let _ = cx.script.call(
                        &controller,
                        &Value::Undefined,
                        &[
                            function,
                            Value::Bool(false),
                            Value::String("crowser:preload".to_string()),
                            Value::String(script.id.clone()),
                            Value::String(script.arguments.clone()),
                        ],
                    );
                }
            }
            Ok::<_, EngineError>(controller)
        })?;
        boa.inspector_mapper = Some((start.mapper.to_string(), controller));
    }
    boa.with_cx(|cx| scripting::load_document(cx, html));
    Ok(boa)
}

/// An empty document that holds a frame's place while its next document
/// is built, so that the one before can go first: the two are never in
/// memory at once. No script runs in it, and it is outside the frame tree
/// (and the run's random seeds).
fn stand_in() -> Result<BoaPage, EngineError> {
    let url = Url::parse("about:blank").expect("about:blank parses");
    let state = Rc::new(PageState::new(url, PageConfig::default()));
    BoaPage::new(state).map_err(EngineError::Script)
}

fn idle_report() -> LoopReport {
    LoopReport {
        stop: StopReason::Idle,
        steps: 0,
        virtual_advanced_ms: 0.0,
        pending_timers: 0,
        inflight_requests: 0,
        pending: None,
    }
}

fn top_placement(tree: &Rc<RefCell<FrameTree>>, history: (u32, u32)) -> Placement {
    Placement {
        incoming: None,
        frame: FrameId(0),
        sandboxed_storage: false,
        sandboxed_scripts: false,
        sandboxed_domain: false,
        tree: tree.clone(),
        viewport: None,
        history,
    }
}

/// Whether a run of the event loop did anything.
fn progressed(report: &LoopReport) -> bool {
    report.steps > 0 || report.virtual_advanced_ms > 0.0 || report.stop == StopReason::Navigation
}

impl Page {
    /// Fetches `url` and loads it, following script-initiated navigations.
    ///
    /// Blocks the calling thread, which must not be inside an async runtime;
    /// see [`with_page`].
    pub fn open(url: &Url, options: &PageOptions) -> Result<Self, EngineError> {
        let net = Rc::new(EngineNet::new(options.net.clone())?);
        let fetched = {
            let _span = catpaw_web::profile::span("wait", || "document".to_string());
            net.fetch_document("GET", url, None, None)?
        };
        let info = DocumentInfo::from_fetch(&fetched);
        let tree = Rc::new(RefCell::new(FrameTree::default()));
        let boa = {
            let _span = catpaw_web::profile::span("setup", || "page".to_string());
            load(
                &net,
                &info,
                &fetched.document_markup(),
                None,
                options,
                &options.storage,
                top_placement(&tree, (0, 0)),
            )?
        };
        let mut page = Self::with_top(boa, tree, net, info, options);
        page.run_frames();
        page.follow_navigations()?;
        Ok(page)
    }

    fn with_top(
        boa: BoaPage,
        tree: Rc<RefCell<FrameTree>>,
        net: Rc<EngineNet>,
        info: DocumentInfo,
        options: &PageOptions,
    ) -> Self {
        Self {
            boa,
            frames: Vec::new(),
            loading: Vec::new(),
            tree,
            workers: Vec::new(),
            next_worker: 1,
            current: FrameId(0),
            inspector_worlds: Default::default(),
            selected_world: None,
            net,
            document: info.clone(),
            navigations: vec![info.url.clone()],
            session: vec![info.url],
            session_index: 0,
            storage: options.storage.clone(),
            options: options.clone(),
            report: idle_report(),
            top_virtual_used: 0.0,
            events: Vec::new(),
            gate: None,
            held: Vec::new(),
            downloads: Vec::new(),
            releasing: false,
        }
    }

    /// An empty page (`about:blank`) on a context's shared network, to be
    /// sent somewhere with [`Page::goto`]. The context's pages are its
    /// tabs, numbered as they open ([`PageConfig::tab`]).
    pub fn blank(options: &PageOptions, net: &SharedNet) -> Result<Self, EngineError> {
        let mut options = options.clone();
        options.page.tab = net.next_page();
        let net = Rc::new(EngineNet::from_shared(net));
        let url = Url::parse("about:blank").expect("about:blank parses");
        let info = DocumentInfo::local(&url, "");
        let tree = Rc::new(RefCell::new(FrameTree::default()));
        let boa = load(
            &net,
            &info,
            "",
            None,
            &options,
            &options.storage,
            top_placement(&tree, (0, 0)),
        )?;
        Ok(Self::with_top(boa, tree, net, info, &options))
    }

    /// Navigates the top frame to `url` as typed into an address bar (no
    /// referrer), following what the new document then asks for. From the
    /// initial blank page the entry is replaced, as browsers do.
    pub fn goto(&mut self, url: Url) -> Result<(), EngineError> {
        let replace = self.session.len() == 1 && self.session[0].as_str() == "about:blank";
        self.navigate_with(NavigationRequest::get(url, replace), None)?;
        self.follow_navigations()
    }

    /// Loads the current document again.
    pub fn reload(&mut self) -> Result<(), EngineError> {
        let request = NavigationRequest {
            reload: true,
            ..NavigationRequest::get(self.url(), true)
        };
        let referrer = Some(self.url());
        self.navigate_with(request, referrer)?;
        self.follow_navigations()
    }

    /// The events since the last call: popups opened and closed,
    /// documents loaded or not, navigations and requests held or refused.
    pub fn take_events(&mut self) -> Vec<PageEvent> {
        let refused: Vec<_> = self.nets().flat_map(|net| net.take_refused()).collect();
        for request in refused {
            self.events.push(PageEvent::RequestBlocked {
                method: request.method,
                url: request.url,
                reason: request.reason,
            });
        }
        std::mem::take(&mut self.events)
    }

    /// Lets `gate` decide about every navigation of a tab's document or a
    /// frame's before it is fetched, redirect hops included (`None`: all
    /// go). A held navigation waits, unfetched, for
    /// [`Page::release_held`]; a frame keeps at most one, and it goes when
    /// the frame asks for another navigation, loads another document or
    /// closes ([`PageEvent::HoldDropped`]).
    pub fn set_navigation_gate(&mut self, gate: Option<NavigationGate>) {
        self.gate = gate;
    }

    /// The files navigations brought, the latest last (a few are kept).
    pub fn downloads(&self) -> &[Download] {
        &self.downloads
    }

    /// Hand completed in-memory downloads to the embedding controller.
    pub fn take_downloads(&mut self) -> Vec<Download> {
        std::mem::take(&mut self.downloads)
    }

    fn remember_download(&mut self, download: Download) {
        self.events.push(PageEvent::Download {
            url: download.url.clone(),
            name: download.name.clone(),
            mime: download.mime.clone(),
            size: download.size,
            saved_to: download.saved.as_ref().map(|s| s.path().to_path_buf()),
        });
        self.downloads.push(download);
        if self.downloads.len() > DOWNLOADS_KEPT {
            self.downloads.remove(0);
        }
    }

    /// The navigations the gate holds.
    pub fn held_navigations(&self) -> &[HeldNavigation] {
        &self.held
    }

    /// The number the next hold gets, navigations and requests alike:
    /// holds numbered from here on are newer than now.
    pub fn hold_watermark(&self) -> u64 {
        self.net.hold_watermark()
    }

    /// Carries out held navigation `id` as though the gate had let it
    /// through (its redirects too), then what the new document asks for
    /// (which meets the gate again). `false` when it is no longer held.
    pub fn release_held(&mut self, id: u64) -> Result<bool, EngineError> {
        let Some(at) = self.held.iter().position(|h| h.id == id) else {
            return Ok(false);
        };
        let held = self.held.remove(at);
        self.user_acted();
        self.releasing = true;
        let result = if held.frame == FrameId(0) {
            self.navigate_with(held.request, held.referrer).map(drop)
        } else {
            self.navigate_frame(held.frame, held.request);
            Ok(())
        };
        self.releasing = false;
        result?;
        self.run_frames();
        self.follow_navigations()?;
        Ok(true)
    }

    /// Forgets held navigation `id`; `false` when it is no longer held.
    pub fn drop_held(&mut self, id: u64) -> bool {
        let before = self.held.len();
        self.held.retain(|h| h.id != id);
        self.held.len() != before
    }

    /// Lets `gate` decide about the requests script makes in the page, its
    /// frames and its workers (`None`: all go). Held requests stay
    /// pending for the page without keeping it busy.
    pub fn set_request_gate(&mut self, gate: Option<Rc<crate::net::RequestGate>>) {
        self.net.set_request_gate(gate);
    }

    fn nets(&self) -> impl Iterator<Item = &Rc<EngineNet>> {
        std::iter::once(&self.net)
            .chain(self.frames.iter().map(|f| &f.net))
            .chain(self.workers.iter().map(|w| &w.net))
    }

    /// Only requests paused by an inspector can be answered through this API.
    /// The owner epoch prevents replies crossing a navigation or frame reuse.
    pub fn intercepted_requests(&self) -> Vec<(FrameId, u64, u64, catpaw_web::net::NetRequest)> {
        let mut requests = Vec::new();
        for (frame, epoch, net) in
            std::iter::once((FrameId(0), self.state().epoch, &self.net))
                .chain(
                    self.frames
                        .iter()
                        .map(|f| (f.id, f.boa.page().epoch, &f.net)),
                )
                .chain(self.workers.iter().filter_map(|w| {
                    Some((self.frame_of_scope(w.owner)?, w.boa.page().epoch, &w.net))
                }))
        {
            for (id, request) in net.intercepted() {
                requests.push((frame, epoch, id, request))
            }
        }
        requests
    }
    pub fn answer_intercept(&mut self, id: u64, answer: crate::net::InterceptReply) -> bool {
        for net in self.nets() {
            if net.has_intercept(id) {
                return net.answer_intercept(id, answer);
            }
        }
        false
    }

    /// The requests script made that the gate holds, in the page, its
    /// frames and its workers.
    pub fn held_requests(&self) -> Vec<crate::net::HeldRequestInfo> {
        self.nets().flat_map(|net| net.held_requests()).collect()
    }

    /// The held requests of `frames` and of the workers they started.
    pub fn held_requests_in(&self, frames: &[FrameId]) -> Vec<crate::net::HeldRequestInfo> {
        let top = frames.contains(&FrameId(0)).then_some(&self.net);
        let of_frames = self
            .frames
            .iter()
            .filter(|f| frames.contains(&f.id))
            .map(|f| &f.net);
        let of_workers = self
            .workers
            .iter()
            .filter(|w| {
                self.frame_of_scope(w.owner)
                    .is_some_and(|f| frames.contains(&f))
            })
            .map(|w| &w.net);
        top.into_iter()
            .chain(of_frames)
            .chain(of_workers)
            .flat_map(|net| net.held_requests())
            .collect()
    }

    /// The frame a scope belongs to: itself, or the frame that started a
    /// worker (through the workers that started it).
    fn frame_of_scope(&self, mut scope: ScopeId) -> Option<FrameId> {
        for _ in 0..64 {
            match scope {
                ScopeId::Frame(frame) => return Some(frame),
                ScopeId::Worker(key) => scope = self.workers.iter().find(|w| w.key == key)?.owner,
            }
        }
        None
    }

    /// Sends the held requests named (and the rest of their fetches); the
    /// page sees their answers when it next runs. Returns how many were
    /// still held.
    pub fn release_held_requests(&mut self, ids: &[u64]) -> usize {
        self.nets().map(|net| net.release_held(ids)).sum()
    }

    /// Fails the held requests named, as a network that refused them
    /// would. Returns how many were still held.
    pub fn drop_held_requests(&mut self, ids: &[u64]) -> usize {
        self.nets().map(|net| net.drop_held(ids)).sum()
    }

    /// Asks the gate about a navigation of `frame`, and reports a refused
    /// one.
    fn pass_gate(
        &mut self,
        frame: FrameId,
        method: &str,
        url: &Url,
        body: Option<&(String, Vec<u8>)>,
    ) -> Gate {
        let top_level = frame == FrameId(0) || self.tree.borrow().is_popup(frame);
        let Some(gate) = self.gate.as_mut() else {
            return Gate::Allow;
        };
        let decision = gate(&GateRequest {
            frame,
            top_level,
            method,
            url,
            body,
        });
        if let Gate::Deny(reason) = &decision {
            self.events.push(PageEvent::NavigationBlocked {
                frame,
                url: url.clone(),
                reason: reason.clone(),
            });
        }
        decision
    }

    /// Keeps a navigation the gate held, in place of one the frame held
    /// before.
    fn hold(&mut self, frame: FrameId, request: NavigationRequest, referrer: Option<Url>) {
        self.unhold(frame);
        let id = self.net.next_hold_id();
        self.events.push(PageEvent::NavigationHeld {
            id,
            frame,
            method: request.method.clone(),
            url: request.url.clone(),
        });
        self.held.push(HeldNavigation {
            id,
            frame,
            request,
            referrer,
        });
    }

    /// A document's network goes with it: the requests it held are
    /// dropped (and said so), those on their way abandoned.
    fn retire(&mut self, net: &EngineNet) {
        for id in net.leave_document() {
            self.events.push(PageEvent::HoldDropped { id });
        }
    }

    /// Drops what `frame` holds, saying so.
    fn unhold(&mut self, frame: FrameId) {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held)
            .into_iter()
            .partition(|h| h.frame == frame);
        self.held = kept;
        for held in gone {
            self.events.push(PageEvent::HoldDropped { id: held.id });
        }
    }

    /// Judges a redirect hop of a navigation of `frame`. A navigation the
    /// user approved goes on through hops the gate would hold, but not
    /// through ones it refuses (a domain the tab may not show).
    fn judge_hop(
        &mut self,
        frame: FrameId,
        approved: bool,
        method: &str,
        url: &Url,
        body: Option<&(String, Vec<u8>)>,
    ) -> Gate {
        match self.pass_gate(frame, method, url, body) {
            Gate::Hold if approved => Gate::Allow,
            other => other,
        }
    }

    /// Loads the document a navigation request asks for, in place of the
    /// current one: the same network (cookies included), a new page.
    /// `false` when the gate held or refused it.
    fn navigate(&mut self, request: NavigationRequest) -> Result<bool, EngineError> {
        let referrer = Some(self.url());
        self.navigate_with(request, referrer)
    }

    /// `Ok(false)` when the gate held or refused the navigation (or a hop
    /// of it): the document stays.
    fn navigate_with(
        &mut self,
        request: NavigationRequest,
        referrer: Option<Url>,
    ) -> Result<bool, EngineError> {
        let approved = std::mem::take(&mut self.releasing);
        // Where the new document goes in the session history.
        let target = if request.traverse != 0 {
            let target = self.session_index as i64 + i64::from(request.traverse);
            if target < 0 || target >= self.session.len() as i64 {
                return Ok(false);
            }
            Some(target as usize)
        } else {
            None
        };
        let passed = if approved {
            Gate::Allow
        } else {
            match target {
                Some(index) => {
                    let url = self.session[index].clone();
                    self.pass_gate(FrameId(0), "GET", &url, None)
                }
                None => self.pass_gate(
                    FrameId(0),
                    &request.method,
                    &request.url,
                    request.body.as_ref(),
                ),
            }
        };
        // Asking for another navigation, the frame gives up the one held.
        match passed {
            Gate::Allow => self.unhold(FrameId(0)),
            Gate::Hold => {
                self.hold(FrameId(0), request, referrer);
                return Ok(false);
            }
            Gate::Deny(_) => {
                self.unhold(FrameId(0));
                return Ok(false);
            }
        }
        let (method, url, body) = match target {
            Some(index) => ("GET".to_string(), self.session[index].clone(), None),
            None => (
                request.method.clone(),
                request.url.clone(),
                request.body.clone(),
            ),
        };
        let mut initiator = request
            .initiator
            .as_deref()
            .cloned()
            .unwrap_or_else(|| catpaw_web::NavigationReferrer::new(referrer));
        // The initial empty document and explicit blank navigations never
        // go through the HTTP transport. Still replace the realm, close
        // outstanding requests and commit the requested history entry.
        if url.scheme() == "about"
            && url.path().eq_ignore_ascii_case("blank")
            && method == "GET"
            && request.download.is_none()
            && request.local_html.is_none()
        {
            return self.install_top_document(
                DocumentInfo::local(&url, ""),
                "",
                method,
                target,
                request.replace || request.reload,
                initiator,
            );
        }
        // Resolve blob URLs in the source document's own object URL
        // registry, never at the network or on the host filesystem.
        if target.is_none()
            && url.scheme() == "blob"
            && let Some(name) = request.download.as_ref()
        {
            if let Some(Ok(response)) = catpaw_web::net::local_response(self.boa.page(), &url) {
                let mime = response
                    .header("content-type")
                    .unwrap_or_default()
                    .to_string();
                let size = response.body.len();
                let name = if name.is_empty() {
                    "download".to_string()
                } else {
                    name.clone()
                };
                self.remember_download(Download {
                    url,
                    name,
                    mime,
                    size,
                    bytes: response.body[..size.min(DOWNLOAD_KEPT)].to_vec(),
                    saved: None,
                });
            }
            return Ok(false);
        }
        if let Some(html) = request.local_html.as_deref() {
            if url != self.url()
                || !request.replace
                || request.traverse != 0
                || self.boa.page().config.sandbox_scripts
            {
                return Ok(false);
            }
            let mut info = DocumentInfo::local(&url, html);
            info.headers = self.document.headers.clone();
            return self.install_top_document(info, html, method, target, true, initiator);
        }
        let net = self.net.clone();
        // A file it brings is saved to disk as it arrives.
        let download = catpaw_net::DownloadRequest {
            asked: request.download.clone(),
        };
        let fetched = net.fetch_navigation_within(
            &method,
            &url,
            body,
            &mut initiator,
            &mut |method, url, body| self.judge_hop(FrameId(0), approved, method, url, body),
            &crate::net::FetchOptions {
                hop_timeout: None,
                download: Some(download),
            },
        );
        let fetched = match fetched {
            Ok(crate::net::DocumentFetch::Loaded(fetched)) => fetched,
            Ok(crate::net::DocumentFetch::Stopped {
                method,
                url,
                body,
                gate,
            }) => {
                if gate == Gate::Hold {
                    let hop = NavigationRequest {
                        initiator: Some(Box::new(initiator)),
                        url,
                        method,
                        body,
                        traverse: 0,
                        reload: false,
                        ..request
                    };
                    self.hold(FrameId(0), hop, None);
                }
                return Ok(false);
            }
            Err(e) => {
                self.events.push(PageEvent::NavigationFailed {
                    frame: FrameId(0),
                    url: url.clone(),
                    error: e.to_string(),
                });
                return Err(e.into());
            }
        };
        // A file to save rather than a page to show: the document stays.
        if let Some(download) = as_download(&fetched, request.download.as_deref()) {
            self.remember_download(download);
            return Ok(false);
        }
        self.install_top_document(
            DocumentInfo::from_fetch(&fetched),
            &fetched.document_markup(),
            method,
            target,
            request.replace || request.reload,
            initiator,
        )
    }

    fn install_top_document(
        &mut self,
        info: DocumentInfo,
        html: &str,
        method: String,
        target: Option<usize>,
        replace: bool,
        referrer: catpaw_web::NavigationReferrer,
    ) -> Result<bool, EngineError> {
        let mode = if target.is_some() {
            "traverse"
        } else if replace && info.url == *self.boa.page().url.borrow() {
            "reload"
        } else if replace {
            "replace"
        } else {
            "push"
        };
        let incoming = self.unload_document_tree(FrameId(0), &info, mode);
        // The new document comes: what the old one held, had on its way
        // or kept open goes, and so does its layout.
        catpaw_web::agent::release_layout(self.boa.page());
        self.unhold(FrameId(0));
        let net = self.net.clone();
        self.retire(&net);
        match target {
            Some(index) => self.session_index = index,
            None if replace => {
                self.session[self.session_index] = info.url.clone();
            }
            None => {
                self.session.truncate(self.session_index + 1);
                self.session.push(info.url.clone());
                self.session_index += 1;
            }
        }
        let history = (
            self.session_index as u32,
            (self.session.len() - self.session_index - 1) as u32,
        );
        self.remember_storage();
        // The old document's frames and workers go; the popups it opened
        // are pages of their own and stay, still in the same frame tree.
        let old_frames: Vec<FrameId> = self
            .frames
            .iter()
            .filter(|f| f.parent == FrameId(0) && f.element.is_some())
            .map(|f| f.id)
            .collect();
        for id in old_frames {
            self.close_frame(id);
        }
        self.drop_loads(|load| load.tracker == FrameId(0));
        self.inspector_worlds.retain(|(owner, _), _| owner.0 != 0);
        self.drop_workers_of(ScopeId::Frame(FrameId(0)));
        if self.frame(self.current).is_none_or(|f| f.element.is_some()) {
            self.current = FrameId(0);
        }
        // The old document itself (its tree, styles and script heap) goes
        // before the new one is built.
        self.boa = stand_in()?;
        let boa = load(
            &self.net,
            &info,
            html,
            Some(&referrer),
            &self.options,
            &self.storage,
            Placement {
                incoming,
                ..top_placement(&self.tree, history)
            },
        )?;
        self.boa = boa;
        self.top_virtual_used = 0.0;
        self.navigations.push(info.url.clone());
        self.events.push(PageEvent::Navigated {
            frame: FrameId(0),
            method,
            url: info.url.clone(),
            status: info.status,
        });
        self.document = info;
        self.run_frames();
        Ok(true)
    }

    /// Goes `delta` entries through the session history (`-1` is back),
    /// as `history.go(delta)` would: within the document when the entry
    /// is one of its own (`pushState`), else by loading that document.
    /// Nothing happens past either end.
    pub fn traverse_history(&mut self, delta: i32) -> Result<(), EngineError> {
        if delta == 0 {
            return Ok(());
        }
        self.boa
            .with_cx(|cx| catpaw_web::history::traverse(cx, delta));
        self.run_frames();
        self.follow_navigations()
    }

    pub fn back(&mut self) -> Result<(), EngineError> {
        self.traverse_history(-1)
    }

    pub fn forward(&mut self) -> Result<(), EngineError> {
        self.traverse_history(1)
    }

    /// The session history, oldest first, and the index of the current
    /// entry.
    pub fn session_history(&self) -> (&[Url], usize) {
        (&self.session, self.session_index)
    }

    /// Keeps the `localStorage` of the documents now open, for the
    /// documents of their origins that come later.
    fn remember_storage(&mut self) {
        let snapshot = self.storage_snapshot();
        self.storage = snapshot;
    }

    /// `localStorage` by origin: what the page and its frames hold now,
    /// over what earlier documents of the run left. For a later run's
    /// [`PageOptions::storage`].
    pub fn storage_snapshot(&self) -> HashMap<String, Vec<(String, String)>> {
        let mut out = self.storage.clone();
        for scope in self.scopes() {
            let Some(page) = self.scope_page(scope) else {
                continue;
            };
            if page.workers.role().is_some() {
                continue;
            }
            if let Some(origin) = page.storage_origin() {
                out.insert(origin.to_string(), page.local_storage_items());
            }
        }
        out
    }

    /// Follows the navigations the page asks for (links, form submissions,
    /// `location` assignments, history traversals), up to the configured
    /// number.
    pub fn follow_navigations(&mut self) -> Result<(), EngineError> {
        // The limit is on one chain of navigations (a redirect loop in
        // script), not on what a long session adds up to.
        let mut hops = 0;
        loop {
            let requested = self.boa.page().navigation.borrow_mut().take();
            match requested {
                Some(request)
                    if hops < self.options.max_navigations
                        && (!request.reload
                            || (self.options.page.controller_poll
                                && self.document.status != 0
                                && matches!(request.url.scheme(), "http" | "https"))) =>
                {
                    hops += 1;
                    match self.navigate(request) {
                        Ok(true) => {}
                        // Held or refused: the document stays and runs on.
                        Ok(false) => self.run_frames(),
                        // Failed: so does it, and the failure is reported.
                        Err(e) => {
                            self.run_frames();
                            return Err(e);
                        }
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    /// Loads `html` as the document at `url` without fetching it. Scripts
    /// and other subresources are still fetched from the network.
    pub fn from_html(url: &Url, html: &str, options: &PageOptions) -> Result<Self, EngineError> {
        Self::from_decoded_html(url, html, "UTF-8", "text/html", options)
    }

    /// The caller decoded the bytes. Preserve the decoder's label for
    /// document.characterSet, hyperlink query strings and form submissions.
    pub fn from_decoded_html(
        url: &Url,
        html: &str,
        encoding: &'static str,
        mime: &str,
        options: &PageOptions,
    ) -> Result<Self, EngineError> {
        Self::from_decoded_response(url, html, encoding, mime, Vec::new(), options)
    }

    /// Keep the top document's response policy available before the first
    /// parser script runs, just like a frame loaded through the engine.
    pub fn from_decoded_response(
        url: &Url,
        html: &str,
        encoding: &'static str,
        mime: &str,
        headers: Vec<(String, String)>,
        options: &PageOptions,
    ) -> Result<Self, EngineError> {
        let net = Rc::new(EngineNet::new(options.net.clone())?);
        let mut info = DocumentInfo::local(url, html);
        info.headers = headers;
        info.encoding = encoding;
        info.mime = Some(mime.into());
        let tree = Rc::new(RefCell::new(FrameTree::default()));
        let boa = load(
            &net,
            &info,
            html,
            None,
            options,
            &options.storage,
            top_placement(&tree, (0, 0)),
        )?;
        let mut page = Self::with_top(boa, tree, net, info, options);
        page.run_frames();
        page.follow_navigations()?;
        Ok(page)
    }

    /// Complete an embedder-handled image request without exposing its
    /// byte buffer in the JavaScript realm.
    pub fn image_ready(&mut self, url: &str, width: u32, height: u32) {
        self.boa
            .with_cx(|cx| catpaw_web::canvas::external_image(cx, url, width, height));
    }

    /// The top frame's state.
    pub fn state(&self) -> &Rc<PageState> {
        self.boa.page()
    }

    // ---- frames -----------------------------------------------------------

    fn frame(&self, id: FrameId) -> Option<&Frame> {
        self.frames.iter().find(|f| f.id == id)
    }

    fn frame_mut(&mut self, id: FrameId) -> Option<&mut Frame> {
        self.frames.iter_mut().find(|f| f.id == id)
    }

    /// The state of a frame, the top one for `FrameId(0)`.
    fn page_of(&self, id: FrameId) -> Option<&Rc<PageState>> {
        if id == FrameId(0) {
            Some(self.boa.page())
        } else {
            self.frame(id).map(|f| f.boa.page())
        }
    }

    fn boa_of(&mut self, id: FrameId) -> Option<&mut BoaPage> {
        if id == FrameId(0) {
            Some(&mut self.boa)
        } else {
            self.frame_mut(id).map(|f| &mut f.boa)
        }
    }

    fn origin_of(&self, id: FrameId) -> String {
        match self.frame(id) {
            Some(frame) => frame.origin.clone(),
            None => frames::origin_of(&self.url()),
        }
    }

    fn depth_of(&self, id: FrameId) -> u32 {
        self.frame(id).map(|f| f.depth).unwrap_or(0)
    }

    /// The state of a frame's page, the top one for `FrameId(0)`.
    pub fn frame_state(&self, id: FrameId) -> Option<&Rc<PageState>> {
        self.page_of(id)
    }

    /// How the most recent event loop run of a frame ended.
    pub fn frame_report(&self, id: FrameId) -> Option<&LoopReport> {
        if id == FrameId(0) {
            Some(&self.report)
        } else {
            self.frame(id).map(|f| &f.report)
        }
    }

    /// True when the page has a frame other than its top-level window.
    /// Controllers can skip cloning the top-level URL on single-frame pages.
    pub fn has_additional_frames(&self) -> bool {
        !self.frames.is_empty()
    }

    /// The frames of the page, the top one first.
    pub fn frames(&self) -> Vec<FrameInfo> {
        let mut out = vec![FrameInfo {
            id: FrameId(0),
            parent: None,
            url: self.url(),
            depth: 0,
            popup: false,
            element: None,
        }];
        out.extend(self.frames.iter().map(|f| FrameInfo {
            id: f.id,
            parent: Some(f.parent),
            url: f.boa.page().url.borrow().clone(),
            depth: f.depth,
            popup: f.element.is_none(),
            element: f.element,
        }));
        out
    }

    /// Addresses the popup opened last, if one is open.
    pub fn select_latest_popup(&mut self) -> Result<FrameId, ActionError> {
        let popup = self
            .frames
            .iter()
            .rev()
            .find(|f| f.element.is_none())
            .map(|f| f.id)
            .ok_or_else(|| ActionError::NoFrame("popup".to_string()))?;
        self.current = popup;
        Ok(popup)
    }

    /// The frame actions and evaluations address; the top one at first.
    /// Select a live frame by its inspector identity. Using a selector
    /// here would be ambiguous after a DOM reorder or document.open().
    pub fn select_inspector_frame(&mut self, frame: FrameId) -> Result<(), ActionError> {
        if self.page_of(frame).is_none() {
            return Err(ActionError::NoFrame(format!("frame {}", frame.0)));
        }
        self.current = frame;
        Ok(())
    }

    pub fn current_frame(&self) -> FrameId {
        self.current
    }

    /// Addresses the frame of the first `iframe` matching `selector` in
    /// the current frame's document.
    pub fn select_frame(&mut self, selector: &str) -> Result<FrameId, ActionError> {
        let el = self.find(selector)?;
        let frame = self
            .page_of(self.current)
            .and_then(|page| page.frames.child_of(el))
            .filter(|id| self.frame(*id).is_some())
            .ok_or_else(|| ActionError::NoFrame(selector.to_string()))?;
        self.current = frame;
        Ok(frame)
    }

    /// Addresses the parent of the current frame.
    pub fn select_parent_frame(&mut self) -> FrameId {
        self.current = self
            .frame(self.current)
            .map(|f| f.parent)
            .unwrap_or(FrameId(0));
        self.current
    }

    /// Addresses the top frame again.
    pub fn select_top_frame(&mut self) {
        self.current = FrameId(0);
    }

    /// Opens the frame `id` for `element` in the frame `parent`, or a
    /// popup of `parent` when there is no element.
    fn open_frame(
        &mut self,
        parent: FrameId,
        id: FrameId,
        element: Option<NodeId>,
        url: Option<Url>,
        srcdoc: Option<String>,
        initiator: Option<Box<catpaw_web::NavigationReferrer>>,
    ) {
        let Some(parent_page) = self.page_of(parent).cloned() else {
            return;
        };
        match element {
            Some(element) if parent_page.frames.child_of(element) != Some(id) => {
                // Pointed elsewhere or removed since: a later command
                // covers it.
                return;
            }
            None if !self.tree.borrow().contains(id) => return,
            _ => {}
        }
        self.drop_loads(|load| load.frame == id);
        let fail = |page: &PageState| {
            if let Some(element) = element {
                frames::frame_failed(page, element);
            } else {
                page.frames.tree().borrow_mut().remove(id);
            }
        };
        let depth = if element.is_some() {
            self.depth_of(parent) + 1
        } else {
            0
        };
        if depth > MAX_FRAME_DEPTH
            || (self.frame(id).is_none() && self.frames.len() + self.opening() >= MAX_FRAMES)
        {
            parent_page.log(
                ConsoleLevel::Warn,
                format!(
                    "Not loading a frame for {}: too many frames",
                    describe_frame(&url, &srcdoc)
                ),
            );
            fail(&parent_page);
            return;
        }
        if let Some(script) = url
            .as_ref()
            .filter(|url| url.scheme() == "javascript" && srcdoc.is_none())
        {
            if self.frame(id).is_none() {
                // The initial document inherits its creator, subject to the
                // ordinary frame sandbox, nesting and origin checks.
                self.open_frame(parent, id, element, None, None, None);
            }
            if !catpaw_web::script_url::queue_for_frame(&parent_page, id, script)
                && let Some(element) = element
                && let Some(frame) = self.frame(id)
                && frame.load_reported
            {
                // A blocked script cannot replace or detach the initial
                // document. The pending first load is reported normally.
                frames::frame_loaded(&parent_page, element);
            }
            return;
        }
        let referrer = initiator.map(|v| *v).unwrap_or_else(|| {
            self.tree
                .borrow()
                .frame_source(id, &parent_page.url.borrow())
        });
        let parent_origin = self.origin_of(parent);
        // `about:blank` (asked for by name) is the empty document a frame
        // starts with, from no network.
        let (info, html, origin) = match (srcdoc, url) {
            (None, Some(url))
                if url.scheme() == "about" && matches!(url.path(), "blank" | "srcdoc") =>
            {
                (DocumentInfo::local(&url, ""), String::new(), parent_origin)
            }
            (Some(html), _) => {
                let url = Url::parse("about:srcdoc").expect("about:srcdoc parses");
                (DocumentInfo::local(&url, &html), html, parent_origin)
            }
            (None, Some(url)) if url.scheme() == "data" => {
                if matches!(self.judge_hop(id, true, "GET", &url, None), Gate::Deny(_)) {
                    fail(&parent_page);
                    return;
                }
                let Some((info, text)) = data_document(&url) else {
                    fail(&parent_page);
                    return;
                };
                (info, text, "null".to_owned())
            }
            (None, Some(url)) if url.scheme() == "blob" => {
                // Resolve only object URLs minted by this parent. Never turn
                // an arbitrary blob URL into a same-origin document.
                let mut key = url.clone();
                key.set_fragment(None);
                let Some((bytes, mime)) = parent_page.blob_urls.borrow().get(key.as_str()) else {
                    fail(&parent_page);
                    return;
                };
                let mime = mime
                    .split(';')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase();
                let mut html = String::from_utf8_lossy(&bytes).into_owned();
                if !matches!(
                    mime.as_str(),
                    "text/html"
                        | "application/xml"
                        | "text/xml"
                        | "image/svg+xml"
                        | "application/xhtml+xml"
                ) {
                    html = format!(
                        "<pre>{}</pre>",
                        html.replace('&', "&amp;")
                            .replace('<', "&lt;")
                            .replace('>', "&gt;")
                    );
                }
                let mut info = DocumentInfo::local(&url, &html);
                info.mime = Some(mime);
                (info, html, parent_origin)
            }
            (None, Some(url)) => {
                // A popup's or a frame's first document (and each redirect
                // hop of it) can be refused (a domain the tab may not
                // show), not held. It comes off this thread, the parent's
                // page waiting for it as for a request of its own.
                if let Gate::Deny(_) = self.judge_hop(id, true, "GET", &url, None) {
                    fail(&parent_page);
                    return;
                }
                self.start_load(DocumentLoad {
                    service: None,
                    tracker: parent,
                    token: 0,
                    frame: id,
                    purpose: LoadPurpose::Open(PendingFrame {
                        parent,
                        id,
                        element,
                        depth,
                    }),
                    method: "GET".to_string(),
                    url,
                    body: None,
                    referrer,
                    chain: Vec::new(),
                    hop_timeout: element.map(|_| FRAME_DOCUMENT_TIMEOUT),
                    approved: true,
                });
                return;
            }
            (None, None) => {
                let url = Url::parse("about:blank").expect("about:blank parses");
                (DocumentInfo::local(&url, ""), String::new(), parent_origin)
            }
        };
        self.finish_open_frame(
            PendingFrame {
                parent,
                id,
                element,
                depth,
            },
            &referrer,
            info,
            html,
            origin,
        );
    }

    /// The network host of a frame's page, the top one for `FrameId(0)`.
    fn host_of(&self, id: FrameId) -> Option<Rc<EngineNet>> {
        if id == FrameId(0) {
            Some(self.net.clone())
        } else {
            self.frame(id).map(|f| f.net.clone())
        }
    }

    /// How many frames are opening, their first documents on their way.
    fn opening(&self) -> usize {
        self.loading
            .iter()
            .filter(|load| matches!(load.purpose, LoadPurpose::Open(_)))
            .count()
    }

    /// Starts the hop a load is at on its tracker's network; the
    /// tracker's page waits for the answer as for a request of its own.
    fn start_load(&mut self, mut load: DocumentLoad) {
        // Top-level navigations, including newly opened windows, are not
        // nested resources. Recheck an embedded load on every redirect.
        let embedded = match &load.purpose {
            LoadPurpose::Open(frame) => frame.element.is_some(),
            LoadPurpose::Navigate(_) => self
                .frame(load.frame)
                .is_some_and(|frame| frame.element.is_some()),
        };
        if embedded
            && let Some(parent) = self.load_parent(&load)
            && catpaw_web::mixed_content::blocked(&parent, &load.url)
        {
            self.load_failed(load, NetError::MixedContent);
            return;
        }
        if load.chain.is_empty()
            && load.method == "GET"
            && matches!(load.url.scheme(), "http" | "https")
            && let Some(owner) = self.load_parent(&load)
            && owner.workers.controlled()
            && load.url.origin() == owner.url.borrow().origin()
            && !owner.config.sandbox_origin
            && match &load.purpose {
                LoadPurpose::Open(frame) => frame.element.is_some(),
                LoadPurpose::Navigate(_) => self
                    .frame(load.frame)
                    .is_some_and(|frame| frame.element.is_some()),
            }
        {
            let slot = Rc::new(RefCell::new(None));
            let weak = Rc::downgrade(&slot);
            workers::dispatch_resource(&owner, load.url.clone(), "iframe", move |cx, answer| {
                if let Some(slot) = weak.upgrade() {
                    *slot.borrow_mut() = Some(answer);
                    cx.page.frames.ask_embedder();
                }
            });
            load.service = Some(slot);
            self.loading.push(load);
            return;
        }
        self.start_document_network(load);
    }

    fn start_document_network(&mut self, mut load: DocumentLoad) {
        let (Some(page), Some(host)) = (
            self.page_of(load.tracker).cloned(),
            self.host_of(load.tracker),
        ) else {
            return;
        };
        load.token = host.start_frame_document_hop(
            &load.method,
            &load.url,
            load.body.clone(),
            &load.referrer,
            load.hop_timeout,
        );
        let mut request = NetRequest::get(load.url.clone(), RequestKind::Document);
        request.method = load.method.clone();
        // The notice only says the hop was answered: the document is taken
        // at the next pump (see `pump_documents`), which the page asks for.
        catpaw_web::net::track_request(&page, load.token, &request, |cx, _| {
            cx.page.frames.ask_embedder();
        });
        self.loading.push(load);
    }

    /// Abandons the loads `which` picks: their hops are aborted, and
    /// their trackers no longer wait for them.
    fn drop_loads(&mut self, which: impl Fn(&DocumentLoad) -> bool) {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.loading)
            .into_iter()
            .partition(|load| which(load));
        self.loading = kept;
        for load in gone {
            if load.service.is_some() {
                continue;
            }
            if let Some(page) = self.page_of(load.tracker) {
                catpaw_web::net::abort_request(page, load.token);
            }
            if let Some(host) = self.host_of(load.tracker) {
                host.drop_document(load.token);
            }
        }
    }

    /// Carries the documents on their way for frames on: a hop answered
    /// with a redirect is judged and the next one started, a document
    /// that arrived opens in its frame. Returns whether anything was done.
    fn pump_documents(&mut self) -> bool {
        let mut did = false;
        let mut i = 0;
        while i < self.loading.len() {
            if let Some(reply) = &self.loading[i].service {
                let ready = reply.borrow_mut().take();
                let Some(result) = ready else {
                    i += 1;
                    continue;
                };
                let mut load = self.loading.remove(i);
                load.service = None;
                did = true;
                match result {
                    None => self.start_document_network(load),
                    Some(Err(error)) => self.load_failed(load, NetError::Decode(error)),
                    Some(Ok(response)) => {
                        if matches!(response.status, 204 | 205 | 301 | 302 | 303 | 307 | 308) {
                            self.load_failed(
                                load,
                                NetError::Decode("Service response has no usable document".into()),
                            );
                        } else {
                            let (info, html) = local_document(&load.url, response);
                            self.commit_frame_response(load, info, html);
                        }
                    }
                }
                continue;
            }
            let (tracker, token) = (self.loading[i].tracker, self.loading[i].token);
            let answer = self
                .host_of(tracker)
                .and_then(|host| host.take_document(token));
            let Some(answer) = answer else {
                i += 1;
                continue;
            };
            let load = self.loading.remove(i);
            did = true;
            self.hop_answered(load, answer);
        }
        did
    }

    /// Follows a hop's answer: the next hop, judged as a navigation's
    /// would be, or the document.
    fn hop_answered(&mut self, mut load: DocumentLoad, answer: Result<FetchedDocument, NetError>) {
        let mut fetched = match answer {
            Ok(fetched) => fetched,
            Err(e) => {
                self.load_failed(load, e);
                return;
            }
        };
        let next = crate::net::next_hop(&fetched, &load.method, &load.url, &load.body);
        let Some(crate::net::Hop {
            method,
            url: to,
            body,
        }) = next
        else {
            fetched.response.redirect_chain = load.chain.clone();
            self.load_done(load, fetched);
            return;
        };
        if load.chain.len() >= crate::net::MAX_REDIRECTS {
            self.load_failed(load, NetError::TooManyRedirects(crate::net::MAX_REDIRECTS));
            return;
        }
        load.referrer.redirect(
            &load.url,
            fetched
                .response
                .headers
                .get_all("referrer-policy")
                .iter()
                .filter_map(|v| v.to_str().ok()),
        );
        match self.judge_hop(load.frame, load.approved, &method, &to, body.as_ref()) {
            Gate::Allow => {
                let from = std::mem::replace(&mut load.url, to);
                load.chain.push(from);
                load.method = method;
                load.body = body;
                self.start_load(load);
            }
            gate => self.load_stopped(load, method, to, body, gate),
        }
    }

    /// Walk embedding parents up to a top-level document. A popup's
    /// opener isn't an embedding parent. URLs without tuple origins and
    /// sandboxed documents are never same-origin with the response.
    fn embedding_origins(&self, load: &DocumentLoad) -> Vec<Option<Url>> {
        let parent = match &load.purpose {
            LoadPurpose::Open(frame) => frame.element.map(|_| frame.parent),
            LoadPurpose::Navigate(_) => self
                .frame(load.frame)
                .and_then(|frame| frame.element.map(|_| frame.parent)),
        };
        let Some(mut at) = parent else {
            return Vec::new();
        };
        let mut origins = Vec::new();
        loop {
            let frame = self.frame(at);
            let sandboxed = frame.is_some_and(|f| {
                f.element.is_some_and(|element| {
                    self.page_of(f.parent).is_none_or(|parent| {
                        let dom = parent.dom.borrow();
                        !dom.contains(element)
                            || dom.attr(element, "sandbox").is_some_and(|tokens| {
                                !tokens
                                    .split_ascii_whitespace()
                                    .any(|t| t.eq_ignore_ascii_case("allow-same-origin"))
                            })
                    })
                })
            });
            origins.push(if sandboxed {
                None
            } else {
                Url::parse(&self.origin_of(at)).ok()
            });
            let Some(frame) = frame.filter(|f| f.element.is_some()) else {
                break;
            };
            at = frame.parent;
        }
        origins
    }

    /// Opens the document a load brought in its frame.
    fn load_done(&mut self, load: DocumentLoad, fetched: FetchedDocument) {
        let info = DocumentInfo::from_fetch(&fetched);
        self.commit_frame_response(load, info, fetched.document_markup().into_owned());
    }

    fn commit_frame_response(&mut self, load: DocumentLoad, mut info: DocumentInfo, html: String) {
        let html = if crate::frame_policy::allowed(&info, &self.embedding_origins(&load)) {
            html
        } else {
            if let Some(parent) = self.load_parent(&load) {
                parent.log(
                    ConsoleLevel::Warn,
                    "Embedding blocked by the response's frame policy".to_string(),
                );
            }
            // Retain the browsing context and the iframe load notification.
            // Discard all denied bytes and metadata before creating a realm.
            let empty = Url::parse("data:text/html,").expect("constant data URL");
            info = DocumentInfo::local(&empty, "");
            info.status = 0;
            String::new()
        };
        match load.purpose {
            LoadPurpose::Open(frame) => {
                let origin = frames::origin_of(&info.url);
                self.finish_open_frame(frame, &load.referrer, info, html, origin);
            }
            LoadPurpose::Navigate(request) => {
                self.unhold(load.frame);
                self.finish_navigate_frame(
                    load.frame,
                    request.method,
                    info,
                    html,
                    load.referrer,
                    Some((
                        request.replace || request.reload,
                        request.traverse != 0,
                        request.reload,
                    )),
                );
            }
        }
    }

    /// The page of the parent of the frame a load is for.
    fn load_parent(&self, load: &DocumentLoad) -> Option<Rc<PageState>> {
        let parent = match &load.purpose {
            LoadPurpose::Open(frame) => frame.parent,
            LoadPurpose::Navigate(_) => self.frame(load.frame)?.parent,
        };
        self.page_of(parent).cloned()
    }

    /// A load ended without a document: a frame opening does not open
    /// (as one whose document failed to load), a frame navigating keeps
    /// its document and the failure is reported.
    fn load_failed(&mut self, load: DocumentLoad, e: NetError) {
        let Some(parent_page) = self.load_parent(&load) else {
            return;
        };
        parent_page.log(
            ConsoleLevel::Error,
            format!("Failed to load frame {}: {e}", load.first_url()),
        );
        match load.purpose {
            LoadPurpose::Open(frame) => frame.fail(&parent_page),
            LoadPurpose::Navigate(request) => self.events.push(PageEvent::NavigationFailed {
                frame: load.frame,
                url: request.url,
                error: e.to_string(),
            }),
        }
    }

    /// The gate did not let a hop through: a frame opening does not open
    /// (its hops are never held, see `open_frame`); a frame navigating
    /// keeps its document, the hop held for the user when the gate would
    /// hold it.
    fn load_stopped(
        &mut self,
        load: DocumentLoad,
        method: String,
        url: Url,
        body: Option<(String, Vec<u8>)>,
        gate: Gate,
    ) {
        let first = load.first_url().clone();
        match load.purpose {
            LoadPurpose::Open(frame) => {
                if let Some(parent_page) = self.page_of(frame.parent).cloned() {
                    parent_page.log(
                        ConsoleLevel::Error,
                        format!("Failed to load frame {first}: {url} was refused"),
                    );
                    frame.fail(&parent_page);
                }
            }
            LoadPurpose::Navigate(request) => {
                if gate == Gate::Hold {
                    let hop = NavigationRequest {
                        initiator: Some(Box::new(load.referrer)),
                        url,
                        method,
                        body,
                        traverse: 0,
                        reload: false,
                        ..request
                    };
                    self.hold(load.frame, hop, None);
                }
            }
        }
    }

    /// Opens a frame on the document fetched (or made) for it.
    fn finish_open_frame(
        &mut self,
        frame: PendingFrame,
        referrer: &catpaw_web::NavigationReferrer,
        info: DocumentInfo,
        html: String,
        origin: String,
    ) {
        let PendingFrame {
            parent,
            id,
            element,
            depth,
        } = frame;
        let Some(parent_page) = self.page_of(parent).cloned() else {
            return;
        };
        if let Some(node) = element
            && frames::document_embed(&parent_page.dom.borrow(), node)
            && !matches!(
                info.mime.as_deref(),
                Some("text/html" | "application/xhtml+xml")
            )
        {
            frame.fail(&parent_page);
            return;
        }
        // Pointed elsewhere, removed or closed while the document was on
        // its way: a later command covered it.
        match element {
            Some(element) if parent_page.frames.child_of(element) != Some(id) => return,
            None if !self.tree.borrow().contains(id) => return,
            _ => {}
        }
        if let Some(active) = self.frame_mut(id) {
            active.navigations = 0;
            self.finish_navigate_frame(id, "GET".into(), info, html, referrer.clone(), None);
            if let Some(active) = self.frame_mut(id)
                && !active.boa.page().config.sandbox_origin
                && active.boa.page().url.borrow().scheme() == "about"
            {
                active.origin = origin;
            }
            return;
        }
        let placement = Placement {
            incoming: None,
            frame: id,
            sandboxed_scripts: parent_page.config.sandbox_scripts
                || element.is_some_and(|n| {
                    parent_page
                        .dom
                        .borrow()
                        .attr(n, "sandbox")
                        .is_some_and(|s| !permission(s, "allow-scripts"))
                }),
            sandboxed_domain: parent_page.config.sandbox_domain
                || element.is_some_and(|n| parent_page.dom.borrow().attr(n, "sandbox").is_some()),
            sandboxed_storage: parent_page.config.sandbox_origin
                || element.is_some_and(|n| {
                    parent_page
                        .dom
                        .borrow()
                        .attr(n, "sandbox")
                        .is_some_and(|v| {
                            !v.split_ascii_whitespace()
                                .any(|s| s.eq_ignore_ascii_case("allow-same-origin"))
                        })
                }),
            tree: self.tree.clone(),
            viewport: element
                .map(|element| frames::frame_viewport(&parent_page, element))
                .or_else(|| self.tree.borrow().popup_size(id)),
            history: (0, 0),
        };
        let initial = parent_page
            .frames
            .take_initial_window::<(BoaPage, Rc<EngineNet>)>(id);
        let (boa, net) = if let Some(initial) = initial
            && frames::is_initial_blank(&info.url)
            && html.is_empty()
            && !placement.sandboxed_storage
            && !placement.sandboxed_scripts
            && !placement.sandboxed_domain
        {
            initial
        } else {
            let net = Rc::new(self.net.child());
            let boa = match load(
                &net,
                &info,
                &html,
                Some(referrer),
                &self.options,
                &self.storage,
                placement,
            ) {
                Ok(boa) => boa,
                Err(e) => {
                    parent_page.log(ConsoleLevel::Error, format!("Failed to open frame: {e}"));
                    frame.fail(&parent_page);
                    return;
                }
            };
            (boa, net)
        };
        let origin = if boa.page().config.sandbox_origin {
            "null".to_owned()
        } else {
            origin
        };
        if element.is_none() {
            parent_page
                .frames
                .adopt_popup_view(&parent_page, id, boa.page());
            self.events.push(PageEvent::PopupOpened {
                frame: id,
                opener: parent,
                url: info.url.clone(),
            });
        }
        // The scheduler and window indexes use the same stable order.
        // A faster network response must not permanently move a later
        // sibling ahead of frames that were opened before it.
        let position = self.frames.partition_point(|f| f.id < id);
        self.frames.insert(
            position,
            Frame {
                id,
                parent,
                element,
                depth,
                boa,
                net,
                origin,
                report: idle_report(),
                virtual_used: 0.0,
                load_reported: false,
                navigations: 0,
            },
        );
    }

    /// Closes a frame and the frames inside it.
    fn close_frame(&mut self, id: FrameId) {
        if let Some(page) = self.page_of(id) {
            if let Some(origin) = page.storage_origin() {
                self.storage
                    .insert(origin.to_string(), page.local_storage_items());
            }
        }
        let inner: Vec<FrameId> = self
            .frames
            .iter()
            .filter(|f| f.parent == id && f.element.is_some())
            .map(|f| f.id)
            .collect();
        for child in inner {
            self.close_frame(child);
        }
        // The documents on their way for it, or for frames inside it, go.
        self.drop_loads(|load| load.frame == id || load.tracker == id);
        self.tree.borrow_mut().remove(id);
        self.inspector_worlds.retain(|(owner, _), _| *owner != id);
        self.drop_workers_of(ScopeId::Frame(id));
        self.unhold(id);
        if let Some(index) = self.frames.iter().position(|f| f.id == id) {
            let frame = self.frames.remove(index);
            self.retire(&frame.net);
            if frame.element.is_none() {
                self.events.push(PageEvent::PopupClosed { frame: id });
            }
            if self.current == id {
                self.current = if frame.element.is_none() {
                    FrameId(0)
                } else {
                    frame.parent
                };
            }
        }
    }

    // ---- workers ----------------------------------------------------------

    /// The page state of a scope.
    fn scope_page(&self, scope: ScopeId) -> Option<&Rc<PageState>> {
        match scope {
            ScopeId::Frame(id) => self.page_of(id),
            ScopeId::Worker(key) => self
                .workers
                .iter()
                .find(|w| w.key == key)
                .map(|w| w.boa.page()),
        }
    }

    fn scope_boa(&mut self, scope: ScopeId) -> Option<&mut BoaPage> {
        match scope {
            ScopeId::Frame(id) => self.boa_of(id),
            ScopeId::Worker(key) => self
                .workers
                .iter_mut()
                .find(|w| w.key == key)
                .map(|w| &mut w.boa),
        }
    }

    /// Every scope: the top page first, then frames, then workers.
    fn scopes(&self) -> impl DoubleEndedIterator<Item = ScopeId> + use<> {
        // Snapshot the other scopes before pumping commands. The top
        // document exists unconditionally and needs no queue allocation.
        let others: Vec<_> = self
            .frames
            .iter()
            .map(|f| ScopeId::Frame(f.id))
            .chain(self.workers.iter().map(|w| ScopeId::Worker(w.key)))
            .collect();
        std::iter::once(ScopeId::Frame(FrameId(0))).chain(others)
    }

    fn worker_key(&self, owner: ScopeId, local: WorkerId) -> Option<u32> {
        self.workers
            .iter()
            .find(|w| w.owner == owner && w.local == local)
            .map(|w| w.key)
    }

    /// Drops a worker and the workers it made.
    fn drop_worker(&mut self, key: u32) {
        self.drop_workers_of(ScopeId::Worker(key));
        if let Some(at) = self.workers.iter().position(|w| w.key == key) {
            let worker = self.workers.remove(at);
            self.retire(&worker.net);
        }
    }

    fn drop_workers_of(&mut self, owner: ScopeId) {
        let owned: Vec<u32> = self
            .workers
            .iter()
            .filter(|w| w.owner == owner)
            .map(|w| w.key)
            .collect();
        for key in owned {
            self.drop_worker(key);
        }
    }

    /// The workers of the page, oldest first.
    pub fn workers(&self) -> Vec<WorkerInfo> {
        self.workers
            .iter()
            .map(|w| WorkerInfo {
                key: w.key,
                dedicated: w.dedicated,
                owner: w.owner,
                url: w.boa.page().url.borrow().clone(),
            })
            .collect()
    }

    /// The state of a worker's global scope.
    pub fn worker_state(&self, key: u32) -> Option<&Rc<PageState>> {
        self.scope_page(ScopeId::Worker(key))
    }

    pub fn worker_report(&self, key: u32) -> Option<&LoopReport> {
        self.workers
            .iter()
            .find(|w| w.key == key)
            .map(|w| &w.report)
    }

    /// Starts the worker `local` of `owner` with the script at `url`.
    fn spawn_worker(
        &mut self,
        owner: ScopeId,
        local: WorkerId,
        url: Url,
        name: String,
        module: bool,
    ) {
        let Some(owner_page) = self.scope_page(owner).cloned() else {
            return;
        };
        if self.workers.len() >= MAX_WORKERS {
            workers::worker_error(
                &owner_page,
                local,
                format!("Not starting worker {url}: too many workers"),
                true,
            );
            return;
        }
        let mut service = owner_page.workers.take_service(local);
        let fetched = if let Some(service) = service.as_mut() {
            Ok((
                url.clone(),
                std::mem::take(&mut service.bytes),
                std::mem::take(&mut service.headers),
            ))
        } else {
            match owner_page
                .workers
                .take_script(local)
                .or_else(|| catpaw_web::net::local_response(&owner_page, &url))
            {
                Some(Ok(response)) => Ok((response.url, response.body, response.headers)),
                Some(Err(e)) => Err(e),
                None => workers::fetch_entry(
                    &owner_page,
                    &url,
                    owner_page.workers.is_shared(local),
                    module,
                )
                .map(|response| (response.url, response.body, response.headers)),
            }
        };
        let (script_url, body, headers) = match fetched {
            Ok(fetched) => fetched,
            Err(e) => {
                workers::worker_error(
                    &owner_page,
                    local,
                    format!("Failed to load worker script {url}: {e}"),
                    true,
                );
                return;
            }
        };
        let mut config = self.options.page.clone();
        config.user_agent = self.options.net.user_agent.clone();
        // In a seeded run, a worker's random numbers derive from those of
        // the realm that started it: the same script started by another
        // tab, frame or load of the page draws others.
        config.random_seed = config
            .random_seed
            .map(|run| catpaw_web::crypto::realm_seed(&owner_page).unwrap_or(run));
        let mut state = PageState::new(script_url.clone(), config);
        // One object-URL store per origin: the worker resolves the blob
        // URLs its owner makes.
        state.blob_urls = owner_page.blob_urls.clone();
        catpaw_web::channels::inherit_worker(&mut state, &owner_page);
        state.inherit_worker_storage(&owner_page);
        catpaw_web::csp::install_worker(&state, &owner_page, &headers);
        state.agent_cluster.set(owner_page.agent_cluster.get());
        let state = Rc::new(state);
        let net = Rc::new(self.net.child());
        state.set_net(net.clone());
        state.workers.set_role(local, name, module);
        let mut boa = match BoaPage::new_worker(state) {
            Ok(boa) => boa,
            Err(e) => {
                workers::worker_error(
                    &owner_page,
                    local,
                    format!("Failed to start worker: {e}"),
                    true,
                );
                return;
            }
        };
        if owner_page.workers.is_shared(local)
            && let Err(message) = boa.init_shared_worker()
        {
            workers::worker_error(&owner_page, local, message, true);
            return;
        }
        let dedicated = service.is_none() && !owner_page.workers.is_shared(local);
        let lifecycle = if let Some(registration) = service {
            match boa.install_service_globals(&registration.scope, &registration.client) {
                Ok(start) => Some(start),
                Err(message) => {
                    workers::worker_error(&owner_page, local, message, true);
                    return;
                }
            }
        } else {
            None
        };
        let source = String::from_utf8_lossy(&body).into_owned();
        if let Err(message) =
            boa.with_cx(|cx| workers::run_script(cx, &source, &script_url, module))
        {
            workers::worker_error_at(&owner_page, local, message, true, script_url.to_string());
            return;
        }
        if let Some(start) = lifecycle {
            if let Err(message) = boa.start_service_worker(start) {
                workers::worker_error(&owner_page, local, message, true);
                return;
            }
        }
        let key = self.next_worker;
        self.next_worker += 1;
        self.workers.push(WorkerRun {
            key,
            dedicated,
            owner,
            local,
            boa,
            net,
            report: idle_report(),
            virtual_used: 0.0,
            errors_seen: 0,
        });
    }

    /// Carries out what the scopes asked of their workers. Returns whether
    /// anything was done.
    fn pump_workers(&mut self) -> bool {
        let mut did = false;
        for scope in self.scopes() {
            let Some(page) = self.scope_page(scope).cloned() else {
                continue;
            };
            let mut closing = false;
            for command in page.workers.take_commands() {
                did = true;
                match command {
                    WorkerCommand::Spawn {
                        worker,
                        url,
                        name,
                        module,
                    } => self.spawn_worker(scope, worker, url, name, module),
                    WorkerCommand::Connect { worker, channel } => {
                        if let Some(key) = self.worker_key(scope, worker)
                            && let Some(target) = self.scope_page(ScopeId::Worker(key))
                        {
                            workers::connect(
                                target,
                                channel,
                                frames::origin_of(&page.url.borrow()),
                            );
                        }
                    }
                    WorkerCommand::Port {
                        worker,
                        channel,
                        data,
                    } => {
                        if let Some(worker) = worker {
                            if let Some(key) = self.worker_key(scope, worker)
                                && let Some(target) = self.scope_page(ScopeId::Worker(key))
                            {
                                workers::receive_port(target, None, channel, data);
                            }
                        } else if let ScopeId::Worker(key) = scope
                            && let Some(run) = self.workers.iter().find(|w| w.key == key)
                            && let Some(owner) = self.scope_page(run.owner)
                        {
                            workers::receive_port(owner, Some(run.local), channel, data);
                        }
                    }
                    WorkerCommand::PostMessage { worker, data } => {
                        if let Some(key) = self.worker_key(scope, worker)
                            && let Some(target) = self.scope_page(ScopeId::Worker(key))
                        {
                            workers::deliver_to_worker(target, data);
                        }
                    }
                    WorkerCommand::Terminate { worker } => {
                        if let Some(key) = self.worker_key(scope, worker) {
                            self.drop_worker(key);
                        }
                    }
                    WorkerCommand::ToOwner { data } => {
                        if let ScopeId::Worker(key) = scope
                            && let Some(run) = self.workers.iter().find(|w| w.key == key)
                            && let Some(owner) = self.scope_page(run.owner)
                        {
                            workers::deliver_to_owner(owner, run.local, data);
                        }
                    }
                    WorkerCommand::Close => {
                        closing = true;
                    }
                }
            }
            // Uncaught errors in a worker reach its owner's `Worker`
            // object, after the messages it posted before them.
            if let ScopeId::Worker(key) = scope {
                let mut relay = Vec::new();
                if let Some(run) = self.workers.iter_mut().find(|w| w.key == key) {
                    let errors = run.boa.page().errors.borrow();
                    for text in errors.iter().skip(run.errors_seen) {
                        let line = text.lines().next().unwrap_or_default().to_string();
                        relay.push((
                            run.owner,
                            run.local,
                            line,
                            run.boa.page().url.borrow().to_string(),
                        ));
                    }
                    run.errors_seen = errors.len();
                }
                for (owner, local, text, filename) in relay {
                    did = true;
                    if let Some(owner) = self.scope_page(owner) {
                        workers::worker_error_at(owner, local, text, false, filename);
                    }
                }
                if closing
                    && let Some(run) = self.workers.iter().find(|w| w.key == key)
                    && let Some(owner) = self.scope_page(run.owner)
                {
                    workers::worker_ended(owner, run.local);
                    self.drop_worker(key);
                }
            }
        }
        did
    }

    fn pump_all(&mut self) -> bool {
        let frames = self.pump_frames();
        let workers = self.pump_workers();
        frames || workers
    }

    /// Loads the document a frame's navigation request asks for, in place
    /// of its current one.
    /// Prompt the whole outgoing subtree before unloading the first
    /// document. Popups have distinct histories and outlive the opener.
    fn unload_document_tree(
        &mut self,
        root: FrameId,
        info: &DocumentInfo,
        mode: &'static str,
    ) -> Option<catpaw_web::view_transitions::NavigationSnapshot> {
        let mut outgoing = vec![root];
        let mut i = 0;
        while i < outgoing.len() {
            let id = outgoing[i];
            outgoing.extend(
                self.frames
                    .iter()
                    .filter(|f| f.element.is_some() && f.parent == id)
                    .map(|f| f.id),
            );
            i += 1;
        }
        for &id in &outgoing {
            if let Some(boa) = self.boa_of(id) {
                boa.with_cx(frames::before_unload);
            }
        }
        let eligible = !info.cross_origin_redirect
            && info.status != 0
            && !info.headers.iter().any(|(k, v)| {
                k.eq_ignore_ascii_case("content-security-policy")
                    && v.split(';')
                        .any(|s| s.trim_start().to_ascii_lowercase().starts_with("sandbox"))
            });
        let incoming = self.boa_of(root).and_then(|boa| {
            boa.with_cx(|cx| catpaw_web::view_transitions::swap(cx, &info.url, mode, eligible))
        });
        for id in outgoing {
            if let Some(boa) = self.boa_of(id) {
                boa.with_cx(frames::unload);
            }
            let Some(page) = self.page_of(id) else {
                continue;
            };
            // Keep final posted messages in the destination's own task
            // queue. Discard any navigation queued by the discarded realm.
            for command in page.frames.take_commands() {
                if let FrameCommand::PostMessage {
                    to,
                    data,
                    target_origin,
                } = command
                {
                    let origin = self.origin_of(id);
                    if self.tree.borrow().same_group(id, to)
                        && let Some(target) = self.page_of(to)
                        && frames::origin_allows(&target_origin, &self.origin_of(to))
                    {
                        frames::deliver_message(target, data, origin, Some(id));
                    }
                }
            }
        }
        incoming
    }

    fn navigate_frame(&mut self, id: FrameId, request: NavigationRequest) {
        let Some(index) = self.frames.iter().position(|f| f.id == id) else {
            return;
        };
        let (parent, element) = (self.frames[index].parent, self.frames[index].element);
        let context = if element.is_none() && self.page_of(parent).is_none() {
            id
        } else {
            parent
        };
        let Some(parent_page) = self.page_of(context).cloned() else {
            return;
        };
        if self.frames[index].navigations >= self.options.max_navigations {
            parent_page.log(
                ConsoleLevel::Warn,
                format!(
                    "Frame navigated too many times; not loading {}",
                    request.url
                ),
            );
            return;
        }
        let referrer = self.frames[index].boa.page().url.borrow().clone();
        let approved = std::mem::take(&mut self.releasing);
        let passed = if approved {
            Gate::Allow
        } else {
            self.pass_gate(id, &request.method, &request.url, request.body.as_ref())
        };
        match passed {
            Gate::Allow => self.unhold(id),
            Gate::Hold => {
                self.hold(id, request, Some(referrer));
                return;
            }
            Gate::Deny(_) => {
                self.unhold(id);
                return;
            }
        }
        let current = referrer;
        let referrer = request
            .initiator
            .as_deref()
            .cloned()
            .unwrap_or_else(|| catpaw_web::NavigationReferrer::new(Some(current.clone())));
        // A navigation under way gives way to this one.
        self.drop_loads(|load| load.frame == id);
        if let Some(html) = request.local_html {
            if request.url == current
                && request.replace
                && !self.frames[index].boa.page().config.sandbox_scripts
            {
                let info = DocumentInfo::local(&current, &html);
                self.finish_navigate_frame(
                    id,
                    request.method,
                    info,
                    html,
                    referrer,
                    Some((true, false, false)),
                );
            }
            return;
        }
        if request.url.scheme() == "data" {
            if let Some((info, text)) = data_document(&request.url) {
                self.finish_navigate_frame(
                    id,
                    request.method,
                    info,
                    text,
                    referrer,
                    Some((
                        request.replace || request.reload,
                        request.traverse != 0,
                        request.reload,
                    )),
                );
            }
            return;
        }
        // `about:blank` is an empty document, from no network.
        if request.url.scheme() == "about" {
            let info = DocumentInfo::local(&request.url, "");
            self.finish_navigate_frame(
                id,
                request.method,
                info,
                String::new(),
                referrer,
                Some((
                    request.replace || request.reload,
                    request.traverse != 0,
                    request.reload,
                )),
            );
            return;
        }
        // The document comes off this thread, the frame's page waiting for
        // it as for a request of its own; its document stays meanwhile, as
        // a browser keeps one until the next arrives.
        self.start_load(DocumentLoad {
            service: None,
            tracker: id,
            token: 0,
            frame: id,
            method: request.method.clone(),
            url: request.url.clone(),
            body: request.body.clone(),
            purpose: LoadPurpose::Navigate(request),
            referrer,
            chain: Vec::new(),
            hop_timeout: element.map(|_| FRAME_DOCUMENT_TIMEOUT),
            approved,
        });
    }

    /// Loads the document fetched (or made) for a frame's navigation in
    /// place of its current one.
    fn finish_navigate_frame(
        &mut self,
        id: FrameId,
        method: String,
        info: DocumentInfo,
        html: String,
        referrer: catpaw_web::NavigationReferrer,
        disposition: Option<(bool, bool, bool)>,
    ) {
        let Some(index) = self.frames.iter().position(|f| f.id == id) else {
            return;
        };
        let (parent, element) = (self.frames[index].parent, self.frames[index].element);
        let context = if element.is_none() && self.page_of(parent).is_none() {
            id
        } else {
            parent
        };
        let Some(parent_page) = self.page_of(context).cloned() else {
            return;
        };
        let (replace, traversing, reload) =
            disposition.unwrap_or((!self.frames[index].load_reported, false, false));
        let mode = if traversing {
            "traverse"
        } else if reload {
            "reload"
        } else if replace {
            "replace"
        } else {
            "push"
        };
        let incoming = self.unload_document_tree(id, &info, mode);
        let frame = &self.frames[index];
        let saved_scroll = if reload && info.url == *frame.boa.page().url.borrow() {
            catpaw_web::history::reload_scroll(frame.boa.page())
        } else {
            None
        };
        if !traversing {
            catpaw_web::history::record_navigation(frame.boa.page(), &info.url, replace);
        }
        // The initial empty document may be reused only by the first
        // commit. A later navigation to about:blank discards prior markup.
        if let Some(element) = element {
            parent_page.frames.clear_view(element);
        }
        // The frames inside go, with the documents on their way for them.
        let inner: Vec<FrameId> = self
            .frames
            .iter()
            .filter(|f| f.parent == id && f.element.is_some())
            .map(|f| f.id)
            .collect();
        for child in inner {
            self.close_frame(child);
        }
        self.drop_loads(|load| load.tracker == id);
        let index = self
            .frames
            .iter()
            .position(|f| f.id == id)
            .expect("frame still open");
        {
            let page = self.frames[index].boa.page();
            if let Some(origin) = page.storage_origin() {
                self.storage
                    .insert(origin.to_string(), page.local_storage_items());
            }
        }
        let depth = self.frames[index].depth;
        let placement = Placement {
            incoming,
            frame: id,
            sandboxed_scripts: parent_page.config.sandbox_scripts
                || element.is_some_and(|n| {
                    parent_page
                        .dom
                        .borrow()
                        .attr(n, "sandbox")
                        .is_some_and(|s| !permission(s, "allow-scripts"))
                }),
            sandboxed_domain: parent_page.config.sandbox_domain
                || element.is_some_and(|n| parent_page.dom.borrow().attr(n, "sandbox").is_some()),
            sandboxed_storage: parent_page.config.sandbox_origin
                || element.is_some_and(|n| {
                    parent_page
                        .dom
                        .borrow()
                        .attr(n, "sandbox")
                        .is_some_and(|v| {
                            !v.split_ascii_whitespace()
                                .any(|s| s.eq_ignore_ascii_case("allow-same-origin"))
                        })
                }),
            tree: self.tree.clone(),
            viewport: element
                .map(|element| frames::frame_viewport(&parent_page, element))
                .or_else(|| self.tree.borrow().popup_size(id)),
            history: (0, 0),
        };
        let blank = match stand_in() {
            Ok(blank) => blank,
            Err(e) => {
                parent_page.log(ConsoleLevel::Error, format!("Failed to open frame: {e}"));
                return;
            }
        };
        // The frame's old document goes, with its requests and workers,
        // before the new one is built.
        let net = Rc::new(self.net.child());
        let old = std::mem::replace(&mut self.frames[index].net, net.clone());
        self.retire(&old);
        self.inspector_worlds.retain(|(owner, _), _| *owner != id);
        self.drop_workers_of(ScopeId::Frame(id));
        self.frames[index].boa = blank;
        match load(
            &net,
            &info,
            &html,
            Some(&referrer),
            &self.options,
            &self.storage,
            placement,
        ) {
            Ok(mut boa) => {
                if let Some(position) = saved_scroll {
                    boa.with_cx(|cx| catpaw_web::history::restore_reload_scroll(cx, position));
                }
                let frame = &mut self.frames[index];
                frame.boa = boa;
                frame.origin = if frame.boa.page().config.sandbox_origin {
                    "null".to_owned()
                } else {
                    frames::origin_of(&info.url)
                };
                frame.depth = depth;
                frame.virtual_used = 0.0;
                frame.load_reported = false;
                frame.navigations += 1;
                self.events.push(PageEvent::Navigated {
                    frame: id,
                    method,
                    url: info.url.clone(),
                    status: info.status,
                });
            }
            Err(e) => {
                parent_page.log(ConsoleLevel::Error, format!("Failed to open frame: {e}"));
            }
        }
    }

    /// Carries out what the frames asked for since the last pump. Returns
    /// whether anything was done.
    fn pump_frames(&mut self) -> bool {
        let mut did = false;
        let ids: Vec<_> = self.frames.iter().map(|f| f.id).collect();
        for id in std::iter::once(FrameId(0)).chain(ids) {
            let Some(page) = self.page_of(id).cloned() else {
                continue;
            };
            for command in page.frames.take_commands() {
                did = true;
                match command {
                    FrameCommand::Open {
                        frame,
                        element,
                        url,
                        srcdoc,
                        initiator,
                    } => self.open_frame(id, frame, Some(element), url, srcdoc, initiator),
                    FrameCommand::OpenPopup { frame, url } => {
                        self.open_frame(id, frame, None, Some(url), None, None)
                    }
                    FrameCommand::Navigate { frame, request } => {
                        if request.url.scheme() == "javascript" {
                            catpaw_web::script_url::queue_for_frame(&page, frame, &request.url);
                            continue;
                        }
                        if !self.tree.borrow().may_target(id, frame) {
                            continue;
                        }
                        if frame == FrameId(0) {
                            *self.boa.page().navigation.borrow_mut() = Some(request);
                        } else if let Some(child) = self.frame_mut(frame) {
                            if child.parent == id && child.element.is_some() {
                                child.navigations = 0;
                            }
                            self.navigate_frame(frame, request);
                        } else if let Some(element) = page.frames.element_of(frame)
                            && request.method == "GET"
                        {
                            self.open_frame(
                                id,
                                frame,
                                Some(element),
                                Some(request.url),
                                None,
                                request.initiator,
                            );
                        }
                    }
                    FrameCommand::Stop => {
                        self.drop_loads(|load| {
                            load.frame == id && matches!(load.purpose, LoadPurpose::Navigate(_))
                        });
                        self.unhold(id);
                    }
                    FrameCommand::Close { frame } => self.close_frame(frame),
                    FrameCommand::PostMessage {
                        to,
                        data,
                        target_origin,
                    } => {
                        let origin = self.origin_of(id);
                        if self.tree.borrow().same_group(id, to)
                            && let Some(target) = self.page_of(to)
                            && frames::origin_allows(&target_origin, &self.origin_of(to))
                        {
                            frames::deliver_message(target, data, origin, Some(id));
                        }
                    }
                }
            }
            // A frame that navigates loads another document in place. (The
            // request is taken in a statement of its own: the borrow must
            // not last while the frame navigates. Nor may this hold on to
            // the document the frame leaves, which goes first.)
            let request = if id != FrameId(0) {
                page.navigation.borrow_mut().take()
            } else {
                None
            };
            drop(page);
            if let Some(request) = request {
                did = true;
                self.navigate_frame(id, request);
            }
        }
        if self.pump_documents() {
            did = true;
        }
        // Frames whose documents finished loading are reported to their
        // parents.
        let mut loaded = Vec::new();
        for frame in self.frames.iter_mut().filter(|f| !f.load_reported) {
            // A form can target an initial blank frame or replace a
            // document during its first load. A network poll can yield to
            // the parent in either case. Wait to report load until the
            // replacement commits, leaving the old document eligible if
            // the request is cancelled or fails without replacing it.
            if frame.element.is_some() && self.loading.iter().any(|load|{
                load.frame==frame.id && matches!(&load.purpose,LoadPurpose::Navigate(request)
                    if request.replace || (frame.navigations==0 && frames::is_initial_blank(&frame.boa.page().url.borrow())))
            }){
                continue;
            }
            let complete = frame.boa.page().document_state.borrow().ready_state
                == DocumentReadyState::Complete;
            if complete || scripting::take_partial_view(frame.boa.page()) {
                frame.load_reported = complete;
                if let Some(element) = frame.element {
                    loaded.push((frame.parent, element, frame.id, complete));
                }
            }
        }
        for (parent, element, child, complete) in loaded {
            did = true;
            let Some(parent_state) = self.page_of(parent).cloned() else {
                continue;
            };
            if parent_state.frames.child_of(element) != Some(child) {
                continue;
            }
            // A matching opaque serialisation ("null") is not an origin check.
            // srcdoc and blank documents inherit their owner's origin. Sandbox
            // boundaries always win, including those inherited from ancestors.
            let mut cursor = child;
            let mut allowed = true;
            while let Some(frame) = self.frame(cursor) {
                if let Some(node) = frame.element
                    && !self.page_of(frame.parent).is_some_and(|p| {
                        let dom = p.dom.borrow();
                        dom.contains(node)
                            && dom
                                .attr(node, "sandbox")
                                .is_none_or(|tokens| permission(tokens, "allow-same-origin"))
                    })
                {
                    allowed = false;
                    break;
                }
                cursor = frame.parent;
            }
            let view = self.frame(child).and_then(|frame| {
                let state = frame.boa.page();
                let url = state.url.borrow().clone();
                let same = (url.scheme() == "about" && matches!(url.path(), "blank" | "srcdoc"))
                    || (matches!(url.scheme(), "https" | "http" | "blob")
                        && self.origin_of(parent) == frame.origin
                        && frame.origin != "null");
                if !allowed || !same || state.config.sandbox_origin {
                    return None;
                }
                Some((url, state.dom.clone()))
            });
            if let Some(boa) = self.boa_of(parent) {
                boa.present_frame(element, view);
            }
            if complete {
                frames::frame_loaded(&parent_state, element);
            }
        }
        for frame in &self.frames {
            if let Some(el) = frame.element
                && let Some(parent) = self.page_of(frame.parent)
            {
                did |= frames::refresh_viewport(parent, el, frame.boa.page());
            }
        }
        did
    }

    /// Runs one scope's event loop within `limits`. The scope's report
    /// adds up what its runs did since the scheduler started.
    fn run_one(&mut self, scope: ScopeId, limits: &LoopLimits) -> LoopReport {
        let Some(boa) = self.scope_boa(scope) else {
            return idle_report();
        };
        let report = boa.with_cx(|cx| event_loop::run(cx, limits));
        let waited = scripting::take_parser_wait(boa.page());
        // As with a document's own network wait, elapsed wall time is
        // independent of the budget for jumping a virtual clock ahead.
        // The scheduler slept on behalf of the entire ancestor chain.
        if !waited.is_zero()
            && let ScopeId::Frame(mut id) = scope
        {
            let tree = self.tree.borrow();
            while let Some(parent) = tree.parent_of(id) {
                let Some(page) = self.page_of(parent) else {
                    break;
                };
                page.clock.account_network_wait(waited);
                id = parent;
            }
        }
        if let ScopeId::Frame(frame) = scope
            && !self.inspector_worlds.is_empty()
        {
            for ((owner, _), world) in &mut self.inspector_worlds {
                if *owner == frame {
                    world.with_cx(|cx| cx.checkpoint());
                }
            }
        }
        let (used, total) = match scope {
            ScopeId::Frame(FrameId(0)) => (&mut self.top_virtual_used, &mut self.report),
            ScopeId::Frame(id) => match self.frame_mut(id) {
                Some(frame) => (&mut frame.virtual_used, &mut frame.report),
                None => return report,
            },
            ScopeId::Worker(key) => match self.workers.iter_mut().find(|w| w.key == key) {
                Some(run) => (&mut run.virtual_used, &mut run.report),
                None => return report,
            },
        };
        *used += report.virtual_advanced_ms;
        total.stop = report.stop;
        total.steps += report.steps;
        total.virtual_advanced_ms += report.virtual_advanced_ms;
        total.pending_timers = report.pending_timers;
        total.inflight_requests = report.inflight_requests;
        report
    }

    fn virtual_left(&self, scope: ScopeId) -> f64 {
        let used = match scope {
            ScopeId::Frame(FrameId(0)) => self.top_virtual_used,
            ScopeId::Frame(id) => self.frame(id).map(|f| f.virtual_used).unwrap_or(0.0),
            ScopeId::Worker(key) => self
                .workers
                .iter()
                .find(|w| w.key == key)
                .map(|w| w.virtual_used)
                .unwrap_or(0.0),
        };
        (self.options.limits.virtual_ms - used).max(0.0)
    }

    /// Runs the event loops of the page, its frames and its workers, in
    /// turns, until they are idle or the limits are reached. The top
    /// frame's report is kept as the page's.
    fn run_frames(&mut self) {
        let limits = self.options.limits.clone();
        let started = Instant::now();
        let mut steps_left = limits.max_steps;
        self.report = idle_report();
        for frame in &mut self.frames {
            frame.report = idle_report();
        }
        for run in &mut self.workers {
            run.report = idle_report();
        }
        let top = ScopeId::Frame(FrameId(0));
        loop {
            let remaining = limits.wall.saturating_sub(started.elapsed());
            if remaining.is_zero() || steps_left == 0 {
                // A scope that handed over just before the budget ran out
                // stopped at the budget, as far as the embedder is told.
                let stop = if remaining.is_zero() {
                    StopReason::WallBudget
                } else {
                    StopReason::StepBudget
                };
                let reports = std::iter::once(&mut self.report)
                    .chain(self.frames.iter_mut().map(|f| &mut f.report))
                    .chain(self.workers.iter_mut().map(|w| &mut w.report));
                for report in reports
                    .filter(|r| matches!(r.stop, StopReason::Commands | StopReason::FrameWait))
                {
                    report.stop = stop;
                }
                break;
            }
            let mut progress = false;
            let mut starved = Vec::new();
            // The scopes take turns. One that opens meanwhile (a frame, a
            // worker) goes before the rest: a frame's document is parsed,
            // and its `load` reported, before its parent's clock moves on
            // without it.
            let mut initial = self.scopes();
            let mut next = initial.next();
            let mut queue: VecDeque<_> = initial.collect();
            let mut seen: HashSet<_> = queue.iter().copied().collect();
            while let Some(scope) = next.take().or_else(|| queue.pop_front()) {
                if self.scope_page(scope).is_none() {
                    continue;
                }
                let remaining = limits.wall.saturating_sub(started.elapsed());
                let report = self.run_one(
                    scope,
                    &LoopLimits {
                        wall: remaining,
                        virtual_ms: FRAME_SLICE_MS.min(self.virtual_left(scope)),
                        max_steps: steps_left,
                        settle: limits.settle.clone(),
                    },
                );
                steps_left = steps_left.saturating_sub(report.steps);
                if progressed(&report) || report.stop == StopReason::FrameWait {
                    progress = true;
                } else if report.stop == StopReason::VirtualBudget {
                    starved.push(scope);
                }
                if scope == top && report.stop == StopReason::Navigation {
                    return;
                }
                if self.pump_all() {
                    progress = true;
                }
                if !self.frames.is_empty() || !self.workers.is_empty() {
                    for scope in self.scopes().rev() {
                        if scope != top && seen.insert(scope) {
                            queue.push_front(scope);
                        }
                    }
                }
            }
            if progress {
                continue;
            }
            // Nothing ran: scopes waiting on timers past their slice get
            // the rest of their virtual budget.
            let mut woke = false;
            for scope in starved {
                let remaining = limits.wall.saturating_sub(started.elapsed());
                let report = self.run_one(
                    scope,
                    &LoopLimits {
                        wall: remaining,
                        virtual_ms: self.virtual_left(scope),
                        max_steps: steps_left,
                        settle: limits.settle.clone(),
                    },
                );
                steps_left = steps_left.saturating_sub(report.steps);
                woke |= progressed(&report);
                if scope == top && report.stop == StopReason::Navigation {
                    return;
                }
                woke |= self.pump_all();
            }
            if !woke {
                break;
            }
        }
    }

    /// A PNG of the page: the viewport, or the whole document.
    pub fn screenshot(&self, full_page: bool) -> Vec<u8> {
        catpaw_web::screenshot(self.boa.page(), full_page)
    }

    pub fn dom(&self) -> Ref<'_, Dom> {
        self.boa.page().dom.borrow()
    }

    /// The current document URL.
    pub fn url(&self) -> Url {
        self.boa.page().url.borrow().clone()
    }

    pub fn document(&self) -> &DocumentInfo {
        &self.document
    }

    pub fn navigations(&self) -> &[Url] {
        &self.navigations
    }

    pub fn net(&self) -> &EngineNet {
        &self.net
    }

    /// How the most recent event loop run ended.
    pub fn report(&self) -> &LoopReport {
        &self.report
    }

    /// Whether the last run of the event loops did anything: ran a task,
    /// a timer or a frame, or moved a page clock on.
    pub fn last_run_progressed(&self) -> bool {
        progressed(&self.report)
            || self.frames.iter().any(|f| progressed(&f.report))
            || self.workers.iter().any(|w| progressed(&w.report))
    }

    /// Whether the page and its frames had nothing at all left to do when
    /// their event loops stopped.
    pub fn is_idle(&self) -> bool {
        self.report.stop == StopReason::Idle
            && self
                .frames
                .iter()
                .all(|f| f.report.stop == StopReason::Idle)
            && self
                .workers
                .iter()
                .all(|w| w.report.stop == StopReason::Idle)
    }

    /// Whether the page had nothing left to do when the event loop stopped
    /// (or, under a settle policy, nothing it waits for).
    pub fn is_settled(&self) -> bool {
        // A run that stopped for a navigation which then did not happen
        // (held or refused by the gate, or failed) left a settled page.
        let settled = |stop: StopReason, page: &PageState| {
            stop.is_settled()
                || (stop == StopReason::Navigation && page.navigation.borrow().is_none())
        };
        settled(self.report.stop, self.boa.page())
            && self
                .frames
                .iter()
                .all(|f| settled(f.report.stop, f.boa.page()))
            && self.workers.iter().all(|w| w.report.stop.is_settled())
    }

    /// Whether the tab whose top frame is `root` (the page, or a popup)
    /// had nothing left to do: its frames and their workers, not the
    /// popups it opened, which are tabs of their own.
    pub fn is_settled_in(&self, root: FrameId) -> bool {
        let settled = |stop: StopReason, page: &PageState| {
            stop.is_settled()
                || (stop == StopReason::Navigation && page.navigation.borrow().is_none())
        };
        let top = root != FrameId(0) || settled(self.report.stop, self.boa.page());
        top && self
            .frames
            .iter()
            .filter(|f| self.tab_root(f.id) == root)
            .all(|f| settled(f.report.stop, f.boa.page()))
            && self
                .workers
                .iter()
                .filter(|w| self.worker_frame(w.owner).map(|f| self.tab_root(f)) == Some(root))
                .all(|w| w.report.stop.is_settled())
    }

    /// The top frame of the tab a frame is in: the page, or the popup it
    /// is inside.
    fn tab_root(&self, mut id: FrameId) -> FrameId {
        for _ in 0..64 {
            match self.frame(id) {
                Some(frame) if frame.element.is_some() => id = frame.parent,
                _ => break,
            }
        }
        id
    }

    /// The frame a worker scope belongs to, through the workers that
    /// made it.
    fn worker_frame(&self, mut owner: ScopeId) -> Option<FrameId> {
        for _ in 0..64 {
            match owner {
                ScopeId::Frame(frame) => return Some(frame),
                ScopeId::Worker(key) => owner = self.workers.iter().find(|w| w.key == key)?.owner,
            }
        }
        None
    }

    /// The script realm of the current frame.
    fn current_boa(&mut self) -> &mut BoaPage {
        let current = self.current;
        if self.boa_of(current).is_none() {
            self.current = FrameId(0);
        }
        self.boa_of(self.current)
            .expect("the top frame is always open")
    }

    /// Evaluates a script in the current frame and renders its completion
    /// value the way a console would. `Err` describes an uncaught
    /// exception.
    pub fn eval(&mut self, source: &str) -> Result<String, String> {
        self.current_boa().eval_to_string(source)
    }

    /// Evaluates a script and, when its value is a promise, runs the event
    /// loop (within `limits`) until the promise settles, then renders the
    /// outcome: what `await` would give. `Err` describes an exception or
    /// a rejection, or says that the promise never settled.
    pub fn eval_awaited(&mut self, source: &str, limits: &LoopLimits) -> Result<String, String> {
        let value = self.current_boa().eval(source)?;
        let result = self.await_value(value, limits, limits.virtual_ms)?;
        Ok(self
            .current_boa()
            .with_cx(|cx| cx.script.display(&[result])))
    }

    /// Serialize the completion value with the selected document's
    /// original JSON and promise intrinsics.
    pub fn eval_json_awaited(
        &mut self,
        source: &str,
        limits: &LoopLimits,
    ) -> Result<String, String> {
        self.eval_json_with_await_budget(source, limits, limits.virtual_ms)
    }

    /// Keep ordinary evaluation on the navigation settle policy. Only an
    /// unresolved promise requested by the caller may receive more turns.
    pub fn eval_json_with_await_budget(
        &mut self,
        source: &str,
        limits: &LoopLimits,
        virtual_ms: f64,
    ) -> Result<String, String> {
        let value = self.current_boa().eval_json(source)?;
        // The realm already serialized this payload. Console formatting
        // truncates long strings and would split a JSON token or UTF-8 text.
        match self.await_value(value, limits, virtual_ms)? {
            Value::String(json) => Ok(json),
            _ => Err("the JSON bridge returned a non-string result".to_owned()),
        }
    }

    /// Evaluate one WebDriver Classic function in its active realm. The
    /// temporary return packet holds node wrappers until all references
    /// have been resolved. No script-visible properties are added to them.
    pub fn webdriver_script(
        &mut self,
        source: &str,
        args: Vec<Value>,
        asynchronous: bool,
        limits: &LoopLimits,
        virtual_ms: f64,
    ) -> Result<(String, Vec<NodeId>), String> {
        let operation = self
            .current_boa()
            .run_driver_script(source, args, asynchronous)?;
        let result = self.await_value(operation, limits, virtual_ms)?;
        self.current_boa().with_cx(|cx| {
            let mut field = |object: &Value, key: &str| {
                cx.script
                    .get_property(object, key)
                    .map_err(|e| cx.script.describe_exception(&e))
            };
            let Value::String(data) = field(&result, "data")? else {
                return Err("Missing driver result".into());
            };
            let Value::Number(size) = field(&result, "size")? else {
                return Err("Missing driver references".into());
            };
            if !(0.0..=200000.0).contains(&size) || size.fract() != 0. {
                return Err("Invalid driver reference count".into());
            }
            let array = field(&result, "nodes")?;
            let mut refs = Vec::with_capacity(size as usize);
            for n in 0..size as usize {
                let Value::Node(node) = field(&array, &n.to_string())? else {
                    return Err("Invalid document node".into());
                };
                refs.push(node);
            }
            Ok((data, refs))
        })
    }

    pub fn select_inspector_world(&mut self, name: Option<&str>) -> Result<(), String> {
        self.selected_world = None;
        let Some(name) = name else { return Ok(()) };
        let key = (self.current, name.to_owned());
        if !self.inspector_worlds.contains_key(&key) {
            if self.inspector_worlds.len() >= 128 {
                return Err("Too many active debugger worlds".into());
            }
            let realm = self
                .boa_of(self.current)
                .ok_or("Missing frame")?
                .isolated()?;
            self.inspector_worlds.insert(key.clone(), realm);
        }
        self.selected_world = Some(key);
        Ok(())
    }

    pub fn release_inspector_worlds(&mut self, prefix: &str) {
        self.inspector_worlds
            .retain(|(_, name), _| !name.starts_with(prefix));
    }

    fn inspection_boa(&mut self, scope: ScopeId) -> Option<&mut BoaPage> {
        if let Some(key) = &self.selected_world
            && scope == ScopeId::Frame(key.0)
        {
            return self.inspector_worlds.get_mut(key);
        }
        self.scope_boa(scope)
    }

    /// Attach or remove the controller's cooperative cancellation flag.
    /// Only the selected frame can observe this handle.
    pub fn inspect_interrupt(
        &mut self,
        value: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    ) {
        self.inspect_scope_interrupt(ScopeId::Frame(self.current), value);
    }

    pub fn inspect_scope_interrupt(
        &mut self,
        scope: ScopeId,
        value: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    ) {
        if let Some(boa) = self.inspection_boa(scope) {
            let _ = boa.context().replace_host_interrupt(value);
        }
    }

    /// Run one short turn for live pages, frames and workers. Between
    /// commands the virtual clock can follow real time but may not skip ahead.
    pub fn poll_controller(&mut self) -> bool {
        if !self.controller_pending() {
            return false;
        }
        self.settle(&LoopLimits {
            max_steps: 64,
            virtual_ms: 0.,
            wall: std::time::Duration::from_millis(3),
            settle: None,
        });
        self.controller_pending()
    }

    fn controller_pending(&self) -> bool {
        std::iter::once(&self.boa)
            .chain(self.frames.iter().map(|f| &f.boa))
            .chain(self.workers.iter().map(|w| &w.boa))
            .any(|boa| catpaw_web::event_loop::controller_pending(boa.page()))
    }

    pub fn position_changed(&mut self) -> Result<(), String> {
        self.current_boa().position_changed()
    }

    pub fn set_time_zone(&mut self, name: Option<&str>) -> Result<(), String> {
        self.current_boa().set_time_zone(name)?;
        self.options.page.timezone_name = name.map(str::to_owned);
        Ok(())
    }

    pub fn set_locale(&mut self, locale: Option<&str>) -> Result<(), String> {
        let fallback = self.options.page.languages.first().cloned();
        self.current_boa()
            .context()
            .set_default_locale(locale.or(fallback.as_deref()))
            .map_err(|e| e.to_string())?;
        self.options.page.locale_override = locale.map(str::to_owned);
        Ok(())
    }

    pub fn track_scripts(&mut self, enabled: bool) {
        self.options.page.track_scripts = enabled;
        self.current_boa().context().set_script_journal(enabled);
    }

    pub fn script_journal(&mut self) -> Vec<catpaw_bindings_boa::ScriptInfo> {
        self.current_boa().context().script_journal().to_vec()
    }

    pub fn bind_inspector_world(&mut self, world: &str, name: &str) -> Result<(), String> {
        self.select_inspector_world(Some(world))?;
        let key = self.selected_world.take().ok_or("Missing world")?;
        self.inspector_worlds
            .get_mut(&key)
            .ok_or("Missing world")?
            .add_inspector_binding(name)
    }

    pub fn add_inspector_binding(&mut self, name: &str) -> Result<(), String> {
        self.current_boa().add_inspector_binding(name)?;
        if !self
            .options
            .page
            .inspector_bindings
            .iter()
            .any(|n| n == name)
        {
            self.options.page.inspector_bindings.push(name.to_owned());
        }
        Ok(())
    }

    pub fn remove_inspector_binding(&mut self, name: &str) {
        self.options
            .page
            .inspector_bindings
            .retain(|key| key != name);
    }

    /// Wrap retained console arguments in the realm where they were logged.
    /// Drop the page borrows before evaluating the debugger's mapper.
    pub fn take_inspector_console(
        &mut self,
        mapper: &str,
        prefix: &str,
    ) -> Vec<(catpaw_web::ConsoleMessage, Option<String>, bool)> {
        self.take_console_for(ScopeId::Frame(FrameId(0)), mapper, prefix)
    }

    pub fn take_console_for(
        &mut self,
        scope: ScopeId,
        mapper: &str,
        prefix: &str,
    ) -> Vec<(catpaw_web::ConsoleMessage, Option<String>, bool)> {
        let Some(boa) = self.scope_boa(scope) else {
            return vec![];
        };
        let mut values = boa.page().take_inspector_values();
        let messages = boa.page().take_console_messages();
        if messages.is_empty() {
            return Vec::new();
        }
        boa.with_cx(|cx| {
            let callback = cx
                .script
                .eval_script(mapper, "crowser:console", 1)
                .ok()
                .and_then(|v| cx.script.as_callback(&v));
            messages
                .into_iter()
                .enumerate()
                .map(|(i, message)| {
                    let Some((mut args, thrown)) = values.remove(&i) else {
                        return (message, None, false);
                    };
                    let payload = if thrown {
                        args.pop().unwrap_or(Value::Undefined)
                    } else {
                        Value::Array(args)
                    };
                    let encoded = callback
                        .as_ref()
                        .and_then(|f| {
                            cx.script
                                .call(
                                    f,
                                    &Value::Undefined,
                                    &[
                                        payload,
                                        Value::String(format!("{prefix}:{i}")),
                                        Value::Bool(thrown),
                                    ],
                                )
                                .ok()
                        })
                        .and_then(|v| {
                            if let Value::String(s) = v {
                                Some(s)
                            } else {
                                None
                            }
                        });
                    (message, encoded, thrown)
                })
                .collect()
        })
    }

    /// Evaluate a debugger script in the selected global lexical environment.
    /// Pass its completion (or thrown value) to a realm-local mapper without
    /// converting objects to strings or installing temporary global bindings.
    pub fn eval_mapped(
        &mut self,
        source: &str,
        url: &str,
        mapper: &str,
        limits: &LoopLimits,
        timeout: Option<std::time::Duration>,
        encode_text: fn(String) -> String,
    ) -> Result<String, String> {
        match self.begin_inspection(source, url, mapper, limits, timeout, encode_text)? {
            InspectionResult::Ready(value) => Ok(value),
            InspectionResult::Primitive(_) => Err("unexpected direct completion".into()),
            InspectionResult::Pending(_) => Err("the promise did not settle".into()),
        }
    }

    /// Evaluate once. Pending results may be fulfilled by a subsequent
    /// input event, another inspector command or a frame task.
    pub fn begin_inspection(
        &mut self,
        source: &str,
        url: &str,
        mapper: &str,
        limits: &LoopLimits,
        timeout: Option<std::time::Duration>,
        encode_text: fn(String) -> String,
    ) -> Result<InspectionResult, String> {
        self.begin_scope_inspection(
            ScopeId::Frame(self.current),
            source,
            url,
            mapper,
            None,
            limits,
            timeout,
            false,
        )
        .map(|result| match result {
            InspectionResult::Primitive(InspectionPrimitive::String(text)) => {
                InspectionResult::Ready(encode_text(text))
            }
            other => other,
        })
    }

    /// Worker inspectors share the page scheduler, but have their own heap,
    /// lexical scope, promise table and cancellation handle.
    #[allow(clippy::too_many_arguments)]
    pub fn begin_scope_inspection(
        &mut self,
        scope: ScopeId,
        source: &str,
        url: &str,
        mapper: &str,
        controller: Option<(&str, &str)>,
        limits: &LoopLimits,
        timeout: Option<std::time::Duration>,
        direct_values: bool,
    ) -> Result<InspectionResult, String> {
        let boa = self
            .inspection_boa(scope)
            .ok_or("Execution context was destroyed.")?;
        let runtime = boa.runtime().clone();
        let previous = runtime.inspector_turn.replace(true);
        // The result mapper is trusted debugger code. Compile it once in
        // the selected realm, keep a private root there, and pass command
        // metadata as values rather than parsing the script as a string twice.
        let cached = if controller.is_some() {
            boa.inspector_mapper
                .as_ref()
                .filter(|(program, _)| program == mapper)
                .map(|(_, f)| f.clone())
        } else {
            None
        };
        let plain_json = direct_values
            && controller.is_some_and(|(_, opts)| {
                opts.contains("\"byValue\":true") && !opts.contains("\"wait\":true")
            });
        let defer_mapper = cached.is_none()
            && (direct_values || plain_json)
            && !source.contains("JSON")
            && !source.contains("Promise");
        let mut compiled = None;
        let result = boa.with_cx(|cx| {
            let mut cb = cached;
            if cb.is_none() && !defer_mapper {
                let transform = cx
                    .script
                    .eval_script(mapper, "crowser:inspector", 1)
                    .map_err(|e| cx.script.describe_exception(&e))?;
                let callback = cx
                    .script
                    .as_callback(&transform)
                    .ok_or("Missing result mapper")?;
                if controller.is_some() {
                    compiled = Some(callback.clone());
                }
                cb = Some(callback);
            }
            let saved = runtime.inspection_timeout.replace(timeout);
            let raw = cx.script.eval_script(source, url, 1);
            runtime.inspection_timeout.set(saved);
            let (value, thrown) = match raw {
                // Property inspection also evaluates an empty script. Its
                // undefined completion is *not* a Runtime.evaluate result.
                Ok(Value::String(text)) if direct_values || controller.is_none() => {
                    return Ok(Err(InspectionPrimitive::String(text)));
                }
                Ok(Value::Undefined) if direct_values => {
                    return Ok(Err(InspectionPrimitive::Undefined));
                }
                Ok(Value::Null) if direct_values => return Ok(Err(InspectionPrimitive::Null)),
                Ok(Value::Bool(v)) if direct_values => {
                    return Ok(Err(InspectionPrimitive::Bool(v)));
                }
                Ok(Value::Number(v)) if direct_values => {
                    return Ok(Err(InspectionPrimitive::Number(v)));
                }
                Ok(value) => (value, false),
                Err(catpaw_js::Exception::Thrown(root)) => (Value::Opaque(root), true),
                Err(catpaw_js::Exception::Value(v)) => (v, true),
                Err(error) => return Err(cx.script.describe_exception(&error)),
            };
            if plain_json && !thrown && matches!(&value, Value::Opaque(_)) {
                return Ok(Ok(value));
            }
            let cb = match cb {
                Some(callback) => callback,
                None => {
                    let transform = cx
                        .script
                        .eval_script(mapper, "crowser:inspector", 1)
                        .map_err(|e| cx.script.describe_exception(&e))?;
                    let callback = cx
                        .script
                        .as_callback(&transform)
                        .ok_or("Missing result mapper")?;
                    if controller.is_some() {
                        compiled = Some(callback.clone());
                    }
                    callback
                }
            };
            if let Some((id, options)) = controller {
                cx.script.call(
                    &cb,
                    &Value::Undefined,
                    &[
                        value,
                        Value::Bool(thrown),
                        Value::String(url.to_owned()),
                        Value::String(id.to_owned()),
                        Value::String(options.to_owned()),
                    ],
                )
            } else {
                cx.script
                    .call(&cb, &Value::Undefined, &[value, Value::Bool(thrown)])
            }
            .map(Ok)
            .map_err(|e| cx.script.describe_exception(&e))
        });
        let result = match result {
            Ok(Ok(value)) if plain_json && matches!(&value, Value::Opaque(_)) => {
                if let Some(encoded) = boa.try_serialize_plain_json(&value) {
                    Ok(Ok(Value::String(encoded)))
                } else {
                    let existing_cb = compiled.clone().or_else(|| {
                        boa.inspector_mapper
                            .as_ref()
                            .filter(|(p, _)| p == mapper)
                            .map(|(_, f)| f.clone())
                    });
                    boa.with_cx(|cx| {
                        let cb = if let Some(callback) = existing_cb {
                            callback
                        } else {
                            let transform = cx
                                .script
                                .eval_script(mapper, "crowser:inspector", 1)
                                .map_err(|e| cx.script.describe_exception(&e))?;
                            let callback = cx
                                .script
                                .as_callback(&transform)
                                .ok_or("Missing result mapper")?;
                            compiled = Some(callback.clone());
                            callback
                        };
                        let (id, options) = controller.expect("plain_json requires controller");
                        cx.script
                            .call(
                                &cb,
                                &Value::Undefined,
                                &[
                                    value,
                                    Value::Bool(false),
                                    Value::String(url.to_owned()),
                                    Value::String(id.to_owned()),
                                    Value::String(options.to_owned()),
                                ],
                            )
                            .map(Ok)
                            .map_err(|e| cx.script.describe_exception(&e))
                    })
                }
            }
            other => other,
        };
        runtime.inspector_turn.set(previous);
        if let Some(callback) = compiled {
            boa.inspector_mapper = Some((mapper.to_owned(), callback));
        }
        match result? {
            Ok(Value::String(encoded)) if controller.is_some() => {
                self.settle(limits);
                Ok(InspectionResult::Ready(encoded))
            }
            Ok(value) => {
                let state = Rc::downgrade(boa.page());
                let slot = Rc::new(RefCell::new(None));
                let write = Rc::downgrade(&slot);
                let token = boa.with_cx(|cx| {
                    promises::watch(cx, value, move |cx, result| {
                        if let Some(slot) = write.upgrade() {
                            *slot.borrow_mut() = Some(match result {
                                Ok(value) => Ok(cx.script.display(&[value])),
                                Err(reason) => Err(format!(
                                    "the promise was rejected: {}",
                                    cx.script.display(&[reason])
                                )),
                            });
                        }
                    })
                });
                let inspection = Inspection {
                    state,
                    scope,
                    slot,
                    token,
                };
                self.settle(limits);
                let ready = inspection.slot.borrow_mut().take();
                match ready {
                    Some(value) => value.map(InspectionResult::Ready),
                    None => Ok(InspectionResult::Pending(inspection)),
                }
            }
            Err(value) => {
                self.settle(limits);
                Ok(InspectionResult::Primitive(value))
            }
        }
    }

    fn await_value(
        &mut self,
        value: Value,
        limits: &LoopLimits,
        await_ms: f64,
    ) -> Result<Value, String> {
        let outcome: Rc<RefCell<Option<Result<Value, Value>>>> = Rc::default();
        let slot = outcome.clone();
        let page = self.current_boa().page().clone();
        let token = self.current_boa().with_cx(|cx| {
            promises::watch(cx, value, move |_, result| {
                *slot.borrow_mut() = Some(result);
            })
        });
        let started = Instant::now();
        self.settle(limits);
        let mut remaining_ms = await_ms - limits.virtual_ms;
        let mut steps = limits.max_steps;
        while remaining_ms > 0. && outcome.borrow().is_none() && !self.is_idle() {
            let wall = limits.wall.saturating_sub(started.elapsed());
            if wall.is_zero() || self.report.stop == StopReason::Navigation {
                break;
            }
            for report in std::iter::once(&self.report)
                .chain(self.frames.iter().map(|f| &f.report))
                .chain(self.workers.iter().map(|w| &w.report))
            {
                steps = steps.saturating_sub(report.steps);
                if matches!(report.stop, StopReason::StepBudget | StopReason::WallBudget) {
                    steps = 0;
                }
            }
            if steps == 0 {
                break;
            }
            let virtual_ms = remaining_ms.min(100.);
            self.settle(&LoopLimits {
                wall,
                virtual_ms,
                max_steps: steps,
                settle: None,
            });
            remaining_ms -= virtual_ms;
        }
        if outcome.borrow().is_none() {
            promises::unwatch(&page, token);
        }
        let settled = outcome.borrow_mut().take();
        match settled {
            Some(Ok(value)) => Ok(value),
            Some(Err(reason)) => Err(self.current_boa().with_cx(|cx| {
                format!("the promise was rejected: {}", cx.script.display(&[reason]))
            })),
            None => Err("the promise did not settle".to_string()),
        }
    }

    /// Runs the event loops again (after `eval` queued more work, say),
    /// within `limits`; every frame gets the virtual budget anew.
    pub fn settle(&mut self, limits: &LoopLimits) -> &LoopReport {
        let saved = std::mem::replace(&mut self.options.limits, limits.clone());
        self.top_virtual_used = 0.0;
        for frame in &mut self.frames {
            frame.virtual_used = 0.0;
        }
        for run in &mut self.workers {
            run.virtual_used = 0.0;
        }
        self.run_frames();
        self.options.limits = saved;
        &self.report
    }

    /// The first element matching a CSS selector in the current frame.
    pub fn find(&self, selector: &str) -> Result<NodeId, ActionError> {
        let selectors = catpaw_style::Selectors::parse(selector)
            .ok_or_else(|| ActionError::BadSelector(selector.to_string()))?;
        let page = self
            .page_of(self.current)
            .unwrap_or_else(|| self.boa.page());
        let dom = page.dom.borrow();
        catpaw_style::query::query_first(&dom, dom.document(), &selectors)
            .ok_or_else(|| ActionError::NotFound(selector.to_string()))
    }

    /// What a frame's page was still doing, judged by the settle policy of
    /// the page's limits (the default policy when they have none).
    pub fn pending_of(&self, frame: FrameId) -> Option<PendingReport> {
        let policy = self.options.limits.settle.clone().unwrap_or_default();
        self.page_of(frame)
            .map(|page| catpaw_web::settle::report(page, &policy))
    }

    /// How the dialogs of every frame and popup are answered from now on.
    pub fn set_dialog_policy(&mut self, policy: DialogPolicy) {
        self.tree.borrow_mut().dialog_policy = policy;
    }

    /// The document epoch of a frame (see `PageState::epoch`).
    pub fn document_epoch(&self, frame: FrameId) -> Option<u64> {
        self.page_of(frame).map(|page| page.epoch)
    }

    /// The URL of a frame's document.
    pub fn url_of(&self, frame: FrameId) -> Option<Url> {
        self.page_of(frame).map(|page| page.url.borrow().clone())
    }

    /// Whether a frame is a popup (a top-level page `window.open()` made).
    pub fn is_popup(&self, frame: FrameId) -> bool {
        self.frame(frame).is_some_and(|f| f.element.is_none())
    }

    /// A PNG of a frame's page: its viewport, or its whole document.
    pub fn screenshot_of(&self, frame: FrameId, full_page: bool) -> Option<Vec<u8>> {
        self.page_of(frame)
            .map(|page| catpaw_web::screenshot(page, full_page))
    }

    /// Closes a popup, as `window.close()` would.
    pub fn close_popup(&mut self, frame: FrameId) -> Result<(), ActionError> {
        if !self.is_popup(frame) {
            return Err(ActionError::NoFrame(format!("frame {}", frame.0)));
        }
        self.close_frame(frame);
        Ok(())
    }

    /// Runs `action` on the page of `frame` (input, as a user would give
    /// it), then runs the event loops and follows any navigation it
    /// started.
    pub fn input_in<R>(
        &mut self,
        frame: FrameId,
        action: impl FnOnce(&mut catpaw_web::page::Cx<'_>) -> Result<R, catpaw_web::input::InputError>,
    ) -> Result<R, ActionError> {
        let boa = self
            .boa_of(frame)
            .ok_or_else(|| ActionError::NoFrame(format!("frame {}", frame.0)))?;
        // What the action starts (requests, timers) is the agent's doing.
        let state = boa.page().clone();
        let result = catpaw_web::settle::with_initiator(
            &state,
            catpaw_web::settle::Initiator::Input,
            || boa.with_cx(action),
        )?;
        self.user_acted();
        self.run_frames();
        self.follow_navigations()?;
        Ok(result)
    }

    /// Navigates the selected top, auxiliary or embedded document to `url` as typed into
    /// its address bar, following what the new document then asks for.
    pub fn goto_in(&mut self, frame: FrameId, url: Url) -> Result<(), ActionError> {
        if frame == FrameId(0) {
            return Ok(self.goto(url)?);
        }
        if self.frame(frame).is_none() {
            return Err(ActionError::NoFrame(format!("frame {}", frame.0)));
        }
        self.user_acted();
        self.navigate_frame(frame, NavigationRequest::get(url, false));
        self.run_frames();
        self.follow_navigations()?;
        Ok(())
    }

    /// A user action starts new navigation chains in every frame.
    fn user_acted(&mut self) {
        for frame in &mut self.frames {
            frame.navigations = 0;
        }
    }

    /// Calls a function compiled from `body` with `params` bound to `args`
    /// in the realm of `frame`, waits (within `limits`) for the promise it
    /// may return, and renders the result as a console would. `Err`
    /// describes an exception or a rejection.
    /// Whether `body` compiles as the body of a function taking `params`
    /// in `frame`; nothing runs.
    pub fn compiles_in(&mut self, frame: FrameId, params: &[&str], body: &str) -> bool {
        let Some(boa) = self.boa_of(frame) else {
            return false;
        };
        boa.with_cx(|cx| {
            let url = cx.page.url.borrow().to_string();
            cx.script.compile_function(params, body, &url).is_ok()
        })
    }

    pub fn call_in(
        &mut self,
        frame: FrameId,
        params: &[&str],
        body: &str,
        args: Vec<Value>,
        limits: &LoopLimits,
    ) -> Result<String, String> {
        let boa = self
            .boa_of(frame)
            .ok_or_else(|| format!("frame {} is closed", frame.0))?;
        let outcome: Rc<RefCell<Option<Result<Value, Value>>>> = Rc::default();
        let slot = outcome.clone();
        let state = boa.page().clone();
        let _embedder = catpaw_web::settle::InitiatorGuard::new(
            &state,
            catpaw_web::settle::Initiator::Embedder,
        );
        boa.with_cx(|cx| -> Result<(), String> {
            let url = cx.page.url.borrow().to_string();
            let function = cx
                .script
                .compile_function(params, body, &url)
                .map_err(|e| cx.script.describe_exception(&e))?;
            let value = cx
                .script
                .call(&function, &Value::Undefined, &args)
                .map_err(|e| cx.script.describe_exception(&e))?;
            promises::when_settled(cx, value, move |_, result| {
                *slot.borrow_mut() = Some(result);
            });
            Ok(())
        })?;
        self.settle(limits);
        // A settle policy stops at work it does not wait for (a timer due
        // later); the promise asked for is waited for, in slices, within
        // the same budgets.
        if limits.settle.is_some() && outcome.borrow().is_none() {
            let started = Instant::now();
            let mut used = 0.0;
            while outcome.borrow().is_none()
                && used < limits.virtual_ms
                && started.elapsed() < limits.wall
                && !self.is_idle()
            {
                let slice = LoopLimits {
                    wall: limits.wall.saturating_sub(started.elapsed()),
                    virtual_ms: 250.0_f64.min(limits.virtual_ms - used),
                    max_steps: limits.max_steps,
                    settle: None,
                };
                self.settle(&slice);
                used += slice.virtual_ms;
            }
        }
        let settled = outcome.borrow_mut().take();
        let boa = self
            .boa_of(frame)
            .ok_or_else(|| "the frame closed while the script ran".to_string())?;
        match settled {
            Some(Ok(value)) => Ok(boa.with_cx(|cx| cx.script.display(&[value]))),
            Some(Err(reason)) => Err(boa.with_cx(|cx| {
                format!("the promise was rejected: {}", cx.script.display(&[reason]))
            })),
            None => Err("the promise did not settle".to_string()),
        }
    }

    /// Runs an input action in the current frame, settles the page and
    /// follows any navigation it started.
    fn act(
        &mut self,
        action: impl FnOnce(&mut catpaw_web::page::Cx<'_>) -> Result<(), catpaw_web::input::InputError>,
    ) -> Result<(), ActionError> {
        self.current_boa().with_cx(action)?;
        self.user_acted();
        self.run_frames();
        self.follow_navigations()?;
        Ok(())
    }

    /// Clicks the first element matching `selector`.
    pub fn click(&mut self, selector: &str) -> Result<(), ActionError> {
        let el = self.find(selector)?;
        self.act(|cx| catpaw_web::input::click_element(cx, el).map(drop))
    }

    /// Replaces the value of the first element matching `selector`.
    pub fn fill(&mut self, selector: &str, text: &str) -> Result<(), ActionError> {
        let el = self.find(selector)?;
        let text = text.to_string();
        self.act(move |cx| catpaw_web::input::fill(cx, el, &text))
    }

    /// Types into the focused element, key by key.
    pub fn type_text(&mut self, text: &str) -> Result<(), ActionError> {
        let text = text.to_string();
        self.act(move |cx| catpaw_web::input::type_text(cx, &text))
    }

    /// Presses a key on the focused element.
    pub fn press(&mut self, key: &str) -> Result<(), ActionError> {
        let key = key.to_string();
        self.act(move |cx| catpaw_web::input::press(cx, &key))
    }

    /// Focuses the first element matching `selector`.
    pub fn focus(&mut self, selector: &str) -> Result<(), ActionError> {
        let el = self.find(selector)?;
        self.act(move |cx| catpaw_web::input::focus(cx, el))
    }

    /// Moves the pointer over the first element matching `selector`.
    pub fn hover(&mut self, selector: &str) -> Result<(), ActionError> {
        let el = self.find(selector)?;
        self.act(move |cx| catpaw_web::input::hover_element(cx, el))
    }

    /// Checks or unchecks the first element matching `selector`.
    pub fn set_checked(&mut self, selector: &str, checked: bool) -> Result<(), ActionError> {
        let el = self.find(selector)?;
        self.act(move |cx| catpaw_web::input::set_checked(cx, el, checked))
    }

    /// Selects the option with `value` in the first element matching
    /// `selector`.
    pub fn select(&mut self, selector: &str, value: &str) -> Result<(), ActionError> {
        let el = self.find(selector)?;
        let value = value.to_string();
        self.act(move |cx| catpaw_web::input::select_option(cx, el, &value))
    }
}

/// Opens a page on a dedicated thread with a stack large enough for the
/// engine, runs `f` on it, and returns the result. Safe to call from async
/// code (it blocks the calling thread until the page is done).
pub fn with_page<R: Send + 'static>(
    url: Url,
    options: PageOptions,
    f: impl FnOnce(&mut Page) -> R + Send + 'static,
) -> Result<R, EngineError> {
    on_page_thread(move || {
        let mut page = Page::open(&url, &options)?;
        Ok(f(&mut page))
    })
}

/// Like [`with_page`], for a document given as a string.
pub fn with_html<R: Send + 'static>(
    url: Url,
    html: String,
    options: PageOptions,
    f: impl FnOnce(&mut Page) -> R + Send + 'static,
) -> Result<R, EngineError> {
    on_page_thread(move || {
        let mut page = Page::from_html(&url, &html, &options)?;
        Ok(f(&mut page))
    })
}

fn describe_frame(url: &Option<Url>, srcdoc: &Option<String>) -> String {
    match (url, srcdoc) {
        (_, Some(_)) => "a srcdoc frame".to_string(),
        (Some(url), None) => url.to_string(),
        (None, None) => "about:blank".to_string(),
    }
}

fn on_page_thread<R: Send + 'static>(
    f: impl FnOnce() -> Result<R, EngineError> + Send + 'static,
) -> Result<R, EngineError> {
    std::thread::Builder::new()
        .name("catpaw-page".to_string())
        .stack_size(PAGE_STACK_SIZE)
        .spawn(f)
        .map_err(EngineError::Thread)?
        .join()
        .map_err(|_| EngineError::Panicked)?
}
