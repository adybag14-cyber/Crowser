//! Per-page state and the context handed to every Web API implementation.
//!
//! A page owns one DOM arena, one arena of platform objects (everything
//! script can hold that is not a node: events, collections, URL objects, ...)
//! and the bookkeeping of its event loop. All of it lives on the page's
//! thread and is reached through [`Cx`], which pairs the state with the
//! script engine.
//!
//! Borrowing discipline: the state sits behind `RefCell`s, and calling into
//! script can re-enter any API. Never hold a borrow of page state across a
//! call that may run script (`cx.script.call`, event dispatch, script
//! execution, promise settlement).

use std::any::Any;
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use catpaw_dom::{Dom, NodeId};
use catpaw_js::{EventTargetRef, Exception, Fallible, ObjectId, ScriptHost};
use indexmap::IndexMap;
use slotmap::SlotMap;
use url::Url;

use crate::clock::Clock;
use crate::event_loop::{RafState, Task, Timers};
use crate::events::Listener;
use crate::generated::{DocumentReadyState, InterfaceId};
use crate::net::{NetCallback, NetHost};
use crate::scripting::ScriptState;

/// Anything stored in the page's object arena.
pub trait PlatformObject: Any {
    /// The most derived interface this object implements.
    fn interface(&self) -> InterfaceId;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    /// The objects this one holds a pin on ([`Cx::pin`]) for as long as it
    /// lives (a `FormData`'s files): freeing it releases them.
    fn pinned(&self) -> Vec<ObjectId> {
        Vec::new()
    }
}

/// Implements [`PlatformObject`] for a type with a fixed interface, or one
/// read from a field (`platform_object!(Event, |e| e.iface)`), and the
/// objects it pins
/// (`platform_object!(FileListObject, FileList, pinned = |l| l.files.clone())`).
#[macro_export]
macro_rules! platform_object {
    ($ty:ty, |$this:ident| $iface:expr) => {
        impl $crate::page::PlatformObject for $ty {
            fn interface(&self) -> $crate::generated::InterfaceId {
                let $this = self;
                $iface
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
        }
    };
    ($ty:ty, |$this:ident| $iface:expr, pinned = |$holder:ident| $pinned:expr) => {
        impl $crate::page::PlatformObject for $ty {
            fn interface(&self) -> $crate::generated::InterfaceId {
                let $this = self;
                $iface
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
            fn pinned(&self) -> Vec<::catpaw_js::ObjectId> {
                let $holder = self;
                $pinned
            }
        }
    };
    ($ty:ty, $iface:ident) => {
        $crate::platform_object!($ty, |_this| $crate::generated::InterfaceId::$iface);
    };
    ($ty:ty, $iface:ident, pinned = |$holder:ident| $pinned:expr) => {
        $crate::platform_object!(
            $ty,
            |_this| $crate::generated::InterfaceId::$iface,
            pinned = |$holder| $pinned
        );
    };
}

/// What the page tells sites and scripts about itself.
#[derive(Clone, Debug)]
pub struct PageConfig {
    pub local_stylesheet: Option<(
        std::path::PathBuf,
        fn(&std::path::Path, &Url) -> crate::net::NetResult,
    )>,
    pub user_agent: String,
    /// Preferred languages, most preferred first (`navigator.languages`).
    pub languages: Vec<String>,
    /// `navigator.platform`.
    pub platform: String,
    pub viewport_width: u32,
    pub viewport_height: u32,
    pub device_pixel_ratio: f64,
    pub hardware_concurrency: u32,
    /// Run timers on a virtual clock that jumps ahead whenever the page is idle.
    pub virtual_time: bool,
    /// Automation sessions can open virtual browsing contexts without a gesture.
    pub script_popups: bool,
    /// Retain a bounded set of console arguments for an attached inspector.
    pub inspector_console: bool,
    pub inspector_bindings: Vec<String>,
    pub track_scripts: bool,
    pub block_popups: bool,
    /// Inherited policy from embedding elements and response sandbox directives.
    pub sandbox_scripts: bool,
    /// DevTools override for this target, read before response processing.
    pub ignore_source_policy: bool,
    pub sandbox_origin: bool,
    pub sandbox_domain: bool,
    /// A fixed time origin (Unix milliseconds) for repeatable runs.
    pub time_origin_unix_ms: Option<f64>,
    /// Seeds `Math.random` and `crypto.getRandomValues` for repeatable runs
    /// (each document, frame and worker gets a sequence of its own).
    pub random_seed: Option<u64>,
    /// Which tab of the run the page is in, counting from 0 in the order
    /// they opened: with a `random_seed`, tabs showing one URL draw
    /// different numbers.
    pub tab: u32,
    /// The page's time zone, as minutes east of UTC: `Date` shows local
    /// time in it (`getTimezoneOffset()` is its negation). UTC unless set,
    /// whatever the host's zone, so that runs agree from host to host.
    pub timezone_offset_minutes: i32,
    /// Named time zone and Intl locale supplied by the automation client.
    pub timezone_name: Option<String>,
    pub locale_override: Option<String>,
    /// Controller-only virtual permissions. Never linked to platform services.
    pub permissions: Option<crate::permissions::PagePermissions>,
    /// An interactive controller drives background work between commands.
    pub controller_poll: bool,
    /// How long one run of script (a task with its microtasks, or a script
    /// element) may take before it is stopped with an uncatchable error;
    /// `None` lets it run forever.
    pub script_budget: Option<std::time::Duration>,
    /// The embedder can opt out when it supplies image bytes itself.
    pub load_images: bool,
    /// Load HTML resources inside object and embed using the nested page policy.
    pub load_document_embeds: bool,
    pub load_media: bool,
    pub load_fonts: bool,
    /// Session history entries before and after this document, for
    /// `history.length` and traversals that leave the document.
    pub history_before: u32,
    pub history_after: u32,
}

impl Default for PageConfig {
    fn default() -> Self {
        let platform = if cfg!(target_os = "windows") {
            "Win32"
        } else if cfg!(target_os = "macos") {
            "MacIntel"
        } else {
            "Linux x86_64"
        };
        Self {
            local_stylesheet: None,
            // As the network sends it (catpaw-net's `DEFAULT_USER_AGENT`).
            user_agent: concat!(
                "CatPaw/",
                env!("CARGO_PKG_VERSION"),
                " (+https://catpaw.sh/bot)"
            )
            .to_string(),
            languages: vec!["en-US".to_string(), "en".to_string()],
            platform: platform.to_string(),
            viewport_width: 1280,
            viewport_height: 720,
            device_pixel_ratio: 1.0,
            hardware_concurrency: 4,
            virtual_time: true,
            script_popups: false,
            inspector_console: false,
            inspector_bindings: Vec::new(),
            track_scripts: false,
            block_popups: false,
            sandbox_scripts: false,
            ignore_source_policy: false,
            sandbox_origin: false,
            sandbox_domain: false,
            time_origin_unix_ms: None,
            random_seed: None,
            tab: 0,
            timezone_offset_minutes: 0,
            timezone_name: None,
            locale_override: None,
            permissions: None,
            controller_poll: false,
            script_budget: Some(std::time::Duration::from_secs(10)),
            load_document_embeds: true,
            load_images: false,
            load_media: false,
            load_fonts: false,
            history_before: 0,
            history_after: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsoleLevel {
    Debug,
    Log,
    Info,
    Warn,
    Error,
}

impl ConsoleLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            ConsoleLevel::Debug => "debug",
            ConsoleLevel::Log => "log",
            ConsoleLevel::Info => "info",
            ConsoleLevel::Warn => "warn",
            ConsoleLevel::Error => "error",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ConsoleMessage {
    pub level: ConsoleLevel,
    pub text: String,
    /// Milliseconds since the page's time origin.
    pub time_ms: f64,
}

/// A navigation requested by script (`location.href = ...`). The embedder
/// decides whether to follow it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationRequest {
    /// A document-initiated navigation carries a snapshot across frame queues.
    pub initiator: Option<Box<crate::NavigationReferrer>>,
    pub url: Url,
    /// Markup produced by a page-local script URL. The destination must
    /// remain that same active document URL, without a network fetch.
    pub local_html: Option<String>,
    pub replace: bool,
    pub reload: bool,
    /// `GET`, or `POST` for a form submission.
    pub method: String,
    /// A request body with its content type (form submissions).
    pub body: Option<(String, Vec<u8>)>,
    /// A session history traversal (`history.go(delta)`) that leaves the
    /// document: the embedder loads the entry `delta` steps away. `url`
    /// is then the current URL and the other fields do not apply.
    pub traverse: i32,
    /// A link with `download` asked for the response to be saved, under
    /// this name (empty: the URL's).
    pub download: Option<String>,
}

impl NavigationRequest {
    /// A plain `GET` navigation to `url`.
    pub fn get(url: Url, replace: bool) -> Self {
        Self {
            url,
            initiator: None,
            local_html: None,
            replace,
            reload: false,
            method: "GET".to_string(),
            body: None,
            traverse: 0,
            download: None,
        }
    }
}

/// A dialog (`alert`, `confirm`, `prompt`) the page opened. Dialogs never
/// block; they are answered immediately and recorded here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogRecord {
    pub kind: &'static str,
    pub message: String,
    pub answer: DialogAnswer,
}

/// How a dialog was answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogAnswer {
    /// Cancelled (`confirm` false, `prompt` null), or an alert closed.
    Dismissed,
    /// `confirm` true.
    Accepted,
    /// `prompt` answered with this text.
    Text(String),
}

/// How the dialogs of a frame tree are answered: dismissed by default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DialogPolicy {
    /// Accept `confirm` and `prompt` dialogs.
    pub accept: bool,
    /// What a `prompt` is answered with when accepted (its default value
    /// when `None`).
    pub prompt_text: Option<String>,
}

/// Document state that is not part of the node tree.
#[derive(Debug)]
pub struct DocumentState {
    pub ready_state: DocumentReadyState,
    pub current_script: Option<NodeId>,
    pub referrer: String,
    pub charset: String,
    pub content_type: String,
    pub focused: Option<NodeId>,
    pub window_status: String,
    pub(crate) synthetic_clicks: Vec<NodeId>,
    /// Fallback cookie store when no network host is attached.
    pub cookies: IndexMap<String, String>,
    pub scroll_x: f64,
    pub scroll_y: f64,
}

impl Default for DocumentState {
    fn default() -> Self {
        Self {
            ready_state: DocumentReadyState::Loading,
            current_script: None,
            referrer: String::new(),
            charset: "UTF-8".to_string(),
            content_type: "text/html".to_string(),
            focused: None,
            window_status: String::new(),
            synthetic_clicks: Vec::new(),
            cookies: IndexMap::new(),
            scroll_x: 0.0,
            scroll_y: 0.0,
        }
    }
}

/// Objects that exist once per page and are created on first use.
#[derive(Default, Debug)]
pub struct Singletons {
    pub location: Option<ObjectId>,
    pub history: Option<ObjectId>,
    pub navigator: Option<ObjectId>,
    pub performance: Option<ObjectId>,
    pub crypto: Option<ObjectId>,
    pub custom_elements: Option<ObjectId>,
    pub timing: Option<ObjectId>,
    pub navigation: Option<ObjectId>,
    pub selection: Option<ObjectId>,
    pub child_selections: HashMap<NodeId, ObjectId>,
    pub(crate) pending_text_selections: std::collections::HashSet<NodeId>,
    pub(crate) building_form_data: std::collections::HashSet<NodeId>,
    pub(crate) firing_submission: std::collections::HashSet<NodeId>,
    pub(crate) submission_counter: u64,
    pub(crate) planned_submissions: HashMap<(NodeId, Option<crate::frames::FrameId>), u64>,
    pub subtle: Option<ObjectId>,
    pub local_storage: Option<ObjectId>,
    pub session_storage: Option<ObjectId>,
    /// `document.embeds`, which `document.plugins` is too.
    pub embeds: Option<ObjectId>,
}

/// Receives console messages as they are logged.
type ConsoleSink = Box<dyn Fn(&ConsoleMessage)>;

/// A microtask implemented by the page rather than by script.
pub type NativeMicrotask = Box<dyn FnOnce(&mut Cx<'_>)>;

/// Puts a native microtask on the script engine's job queue.
type MicrotaskQueue = Rc<dyn Fn(NativeMicrotask)>;

struct ObjectEntry {
    object: Box<dyn PlatformObject>,
    /// Number of reasons Rust has to keep the object (and its script
    /// wrapper) alive regardless of script reachability.
    pins: u32,
}

/// The state of one page.
pub struct PageState {
    /// Unique to this document among all the documents of the process:
    /// node keys of different documents can be equal, epochs cannot.
    pub epoch: u64,
    /// Opaque documents start out alone. Documents with a tuple origin
    /// and dedicated workers join a cluster as they are initialized.
    pub agent_cluster: Cell<u64>,
    pub(crate) captures: RefCell<HashMap<NodeId, crate::view_transitions::Capture>>,
    pub(crate) incoming_view: RefCell<Option<crate::view_transitions::NavigationSnapshot>>,
    pub(crate) revealed: Cell<bool>,
    pub navigation_source: RefCell<Option<(String, &'static str)>>,
    pub dom: Rc<RefCell<Dom>>,
    pub config: PageConfig,
    pub clock: Rc<Clock>,
    pub(crate) svg_motion: RefCell<Option<Box<crate::svg_motion::Timeline>>>,
    pub url: RefCell<Url>,
    pub document_state: RefCell<DocumentState>,
    pub(crate) overlays: RefCell<crate::overlays::Overlays>,
    pub singletons: RefCell<Singletons>,
    objects: RefCell<SlotMap<ObjectId, ObjectEntry>>,

    pub(crate) motion: crate::css_events::Timeline,
    pub(crate) listeners: RefCell<rustc_hash::FxHashMap<EventTargetRef, Vec<Listener>>>,
    pub(crate) preflights: RefCell<Vec<(crate::cors::Preflight, std::time::Instant, f64)>>,
    /// The event currently being dispatched (`window.event`).
    pub(crate) current_event: Cell<Option<ObjectId>>,
    /// Dispatch takes these buffers before calling script, so nested
    /// dispatches receive independent storage.
    pub(crate) event_route: Cell<Vec<(EventTargetRef, EventTargetRef)>>,
    pub(crate) event_targets: Cell<Vec<EventTargetRef>>,
    pub(crate) capture_registered: Cell<bool>,

    pub(crate) tasks: RefCell<VecDeque<Task>>,
    pub(crate) timers: RefCell<Timers>,
    pub(crate) timer_nesting: Cell<u32>,
    pub(crate) idle: RefCell<crate::idle::Queue>,
    pub(crate) raf: RefCell<RafState>,

    pub(crate) net: RefCell<Option<Rc<dyn NetHost>>>,
    pub(crate) net_callbacks: RefCell<HashMap<u64, NetCallback>>,
    pub(crate) body_readers: RefCell<HashMap<u64, (ObjectId, ObjectId)>>,
    /// What each awaited request is and when it started, on the page clock
    /// and the real one (so that timers do not overtake a response that
    /// would have arrived first in real time).
    pub(crate) net_started: RefCell<HashMap<u64, crate::settle::RequestInfo>>,
    /// Who started what, timer sites, document activity.
    pub(crate) settle: crate::settle::SettleState,
    /// How many of those are background requests (beacons), which do not
    /// keep the page from settling.
    pub(crate) background_requests: Cell<usize>,

    pub(crate) scripts: ScriptState,

    /// `localStorage` and `sessionStorage` contents.
    pub(crate) storage: [Rc<crate::storage::Area>; 2],
    pub(crate) indexed: Rc<crate::indexed_db::Catalog>,
    pub(crate) storage_origin: Option<String>,
    pub(crate) storage_denied: bool,
    /// Identity of a standalone initial blank document inherited by
    /// directly created blank and srcdoc realms, never a storage key.
    pub(crate) inherited_blank: Option<u64>,
    /// Element ids and names of the document tree, for `getElementById`
    /// and the window's named properties.
    pub(crate) id_index: RefCell<crate::node::NameIndex>,
    pub(crate) autofocus: RefCell<crate::autofocus::Candidates>,
    pub(crate) query_cache: RefCell<crate::node::QueryCache>,
    /// The document base URL, and what it was found from.
    base_url_cache: RefCell<Option<BaseUrl>>,
    /// Current value and checkedness of form controls whose state has
    /// diverged from their content attributes.
    pub(crate) form_state: RefCell<HashMap<NodeId, FormControlState>>,
    /// The `FileList` of each file input that chose files (or was asked
    /// for its `files`), pinned.
    pub(crate) file_lists: RefCell<HashMap<NodeId, ObjectId>>,
    /// What scripts set on media elements (see `media_elements`).
    pub(crate) media: RefCell<HashMap<NodeId, crate::media_elements::MediaState>>,
    /// Controls whose values the user typed during a hand-off: what the
    /// agent reads shows them masked (see `agent::mask_value`).
    pub(crate) masked_values: RefCell<std::collections::HashSet<NodeId>>,

    console: RefCell<Vec<ConsoleMessage>>,
    inspector_values: RefCell<HashMap<usize, (Vec<catpaw_js::Value>, bool)>>,
    pub binding_calls: RefCell<Vec<(String, String)>>,
    console_sink: RefCell<Option<ConsoleSink>>,
    pub(crate) console_state: RefCell<ConsoleState>,
    pub dialogs: RefCell<Vec<DialogRecord>>,
    pub dialog_callback: RefCell<Option<DialogCallback>>,
    pub navigation: RefCell<Option<NavigationRequest>>,
    /// The session history of this document (same-document entries).
    pub(crate) history: RefCell<crate::history::HistoryState>,
    pub(crate) mutation: crate::mutation_observer::Observers,
    pub(crate) intersection: crate::intersection_observer::Observers,
    pub(crate) resize: crate::resize_observer::Observers,
    pub(crate) styles: crate::stylesheets::Styles,
    pub(crate) layouts: crate::layout::Layouts,
    pub(crate) input: crate::input::InputState,
    /// The page's place in the frame tree and its child frames.
    pub frames: crate::frames::FrameState,
    /// When the user last activated the page (a trusted click or key),
    /// on the page clock: transient activation lasts five seconds.
    pub user_activation: Cell<Option<f64>>,
    pub(crate) sticky_activation: Cell<bool>,
    /// A file picker activation is reported to the host. No local file is selected implicitly.
    pub file_request: Cell<Option<NodeId>>,
    /// The page's dedicated workers, or its role as one.
    pub workers: crate::workers::WorkerState,
    pub(crate) channels: crate::channels::Channels,
    pub(crate) sockets: crate::websocket::Sockets,
    pub(crate) http_cache: RefCell<crate::http_cache::Cache>,
    /// The bitmaps of `<canvas>` elements.
    pub canvases: crate::canvas::Canvases,
    pub(crate) attrs: crate::attributes::AttrObjects,
    pub(crate) timeline: crate::performance::Timeline,
    pub(crate) traversers: crate::traversal::Traversers,
    pub(crate) custom_elements: crate::custom_elements::Registry,
    pub(crate) fonts: crate::fonts::FontSets,
    /// The live ranges, kept up to date with the tree.
    pub(crate) ranges: crate::range::Ranges,
    pub(crate) highlights: RefCell<Vec<crate::range::Highlight>>,
    /// The document's named properties (`document.myForm`).
    pub(crate) document_names: crate::document::DocumentNames,
    /// The `blob:` URLs the page made.
    /// The object URLs (`blob:`) of the page's origin: shared with its
    /// workers and same-origin frames, as one store per origin.
    pub blob_urls: Rc<RefCell<crate::file_api::BlobUrls>>,
    pub(crate) reactions: crate::promises::Reactions,
    /// When the document's loading reached its milestones.
    pub timing: crate::navigation_timing::DocumentTiming,
    microtask_queue: RefCell<Option<MicrotaskQueue>>,
    /// An uncaught exception is being reported (reports do not nest).
    pub(crate) reporting_error: Cell<bool>,
    /// Uncaught exceptions, as reported to the console.
    pub errors: RefCell<Vec<String>>,
    /// Calls to members that exist but are not implemented, by name.
    pub stub_calls: RefCell<IndexMap<&'static str, u64>>,
}

/// The document base URL as last found: the `base` element it came from
/// (and that element's `href`), and the document URL it was resolved
/// against.
struct BaseUrl {
    /// The DOM version it was found or last confirmed at.
    version: u64,
    element: Option<NodeId>,
    href: Option<String>,
    document_url: Url,
    url: Url,
}

impl BaseUrl {
    /// Whether the changes since `found` was made can have changed which
    /// `base` element comes first: one came (with whatever was inserted),
    /// changed, or the one found left the document.
    fn may_have_changed(dom: &Dom, found: &BaseUrl) -> bool {
        let Some(changes) = dom.changes_since(found.version) else {
            return true;
        };
        let is_base = |n: NodeId| dom.is_html_element(n, "base");
        let base_came_or_changed = changes.iter().any(|change| match *change {
            catpaw_dom::Change::Inserted { node, .. }
            | catpaw_dom::Change::Moved { node, .. } => {
                dom.contains(node) && dom.traverse(node).any(is_base)
            }
            catpaw_dom::Change::Data(node) => dom.contains(node) && is_base(node),
            _ => false,
        });
        base_came_or_changed
            || found
                .element
                .is_some_and(|n| !dom.contains(n) || dom.root_of(n) != dom.document())
    }
}

#[derive(Default, Debug, Clone)]
pub struct FormControlState {
    pub custom_validation: String,
    pub value: Option<String>,
    pub text_selection: Option<(u32, u32, &'static str)>,
    pub checked: Option<bool>,
    /// An option's selectedness, once script or the user set it.
    pub selected: Option<bool>,
    /// The Option constructor can give the initial selectedness a
    /// different value from the attribute without setting dirtiness.
    pub initial_selection: Option<bool>,
    /// A select whose selectedness script set: no option is shown
    /// selected on its behalf until the selectedness setting algorithm
    /// runs again (options change, `multiple`/`size` change).
    pub no_fallback: bool,
    pub selectedcontent_pending: bool,
    pub source_option: Option<NodeId>,
}

#[derive(Default, Debug)]
pub struct ConsoleState {
    pub counts: HashMap<String, u64>,
    pub timers: HashMap<String, f64>,
    pub group_depth: usize,
}

/// Optional UI client for modal interactions on the page thread.
pub type DialogCallback = Rc<dyn Fn(&str, &str, &str) -> DialogAnswer>;

impl PageState {
    #[inline]
    pub fn has_live_ranges(&self) -> bool {
        !self.ranges.is_empty()
    }

    #[inline]
    pub fn has_mutation_observers(&self) -> bool {
        crate::mutation_observer::active(self)
    }

    /// Expose the document's own pushState entries to the browser
    /// controller. Do not collapse entries with identical URLs.
    pub fn document_history(&self) -> std::cell::Ref<'_, crate::history::HistoryState> {
        self.history.borrow()
    }

    pub fn new(url: Url, config: PageConfig) -> Self {
        let clock = match config.time_origin_unix_ms {
            Some(origin) => Clock::with_origin(config.virtual_time, origin),
            None => Clock::new(config.virtual_time),
        };
        if config.controller_poll && config.time_origin_unix_ms.is_none() {
            clock.follow_wall_time();
        }
        let mut dom = Dom::new();
        dom.document_data_mut().url = Some(url.clone());
        static NEXT_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let epoch = NEXT_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self {
            epoch,
            agent_cluster: Cell::new(epoch),
            dom: Rc::new(RefCell::new(dom)),
            config,
            clock: Rc::new(clock),
            svg_motion: RefCell::default(),
            url: RefCell::new(url.clone()),
            document_state: RefCell::new(DocumentState::default()),
            overlays: RefCell::default(),
            singletons: RefCell::new(Singletons::default()),
            objects: RefCell::new(SlotMap::with_key()),
            motion: Default::default(),
            listeners: RefCell::default(),
            preflights: RefCell::default(),
            captures: RefCell::default(),
            incoming_view: RefCell::default(),
            revealed: Cell::new(false),
            navigation_source: RefCell::default(),
            current_event: Cell::new(None),
            event_route: Default::default(),
            event_targets: Default::default(),
            capture_registered: Cell::new(false),
            tasks: RefCell::new(VecDeque::new()),
            timers: RefCell::new(Timers::default()),
            timer_nesting: Cell::new(0),
            idle: Default::default(),
            raf: RefCell::new(RafState::default()),
            net: RefCell::new(None),
            net_callbacks: RefCell::new(HashMap::new()),
            body_readers: RefCell::default(),
            net_started: RefCell::new(HashMap::new()),
            settle: Default::default(),
            background_requests: Cell::new(0),
            scripts: ScriptState::default(),
            storage: Default::default(),
            indexed: Default::default(),
            storage_origin: None,
            storage_denied: false,
            inherited_blank: None,
            id_index: Default::default(),
            autofocus: Default::default(),
            query_cache: Default::default(),
            base_url_cache: RefCell::new(None),
            form_state: RefCell::new(HashMap::new()),
            file_lists: RefCell::new(HashMap::new()),
            media: RefCell::new(HashMap::new()),
            masked_values: RefCell::new(std::collections::HashSet::new()),
            console: RefCell::new(Vec::new()),
            inspector_values: RefCell::default(),
            binding_calls: RefCell::default(),
            console_sink: RefCell::new(None),
            console_state: RefCell::new(ConsoleState::default()),
            dialogs: RefCell::new(Vec::new()),
            dialog_callback: RefCell::new(None),
            navigation: RefCell::new(None),
            history: RefCell::new(crate::history::HistoryState::new(url.clone())),
            mutation: Default::default(),
            intersection: Default::default(),
            resize: Default::default(),
            styles: Default::default(),
            layouts: Default::default(),
            input: Default::default(),
            frames: Default::default(),
            user_activation: Cell::new(None),
            sticky_activation: Cell::new(false),
            file_request: Cell::new(None),
            workers: Default::default(),
            channels: Default::default(),
            sockets: Default::default(),
            http_cache: Default::default(),
            canvases: Default::default(),
            attrs: Default::default(),
            timeline: Default::default(),
            traversers: Default::default(),
            custom_elements: Default::default(),
            fonts: Default::default(),
            ranges: Default::default(),
            highlights: Default::default(),
            document_names: Default::default(),
            blob_urls: Default::default(),
            reactions: Default::default(),
            timing: Default::default(),
            microtask_queue: RefCell::new(None),
            reporting_error: Cell::new(false),
            errors: RefCell::new(Vec::new()),
            stub_calls: RefCell::new(IndexMap::new()),
        }
    }

    /// Attaches the network implementation used for scripts and requests.
    pub fn set_net(&self, net: Rc<dyn NetHost>) {
        *self.net.borrow_mut() = Some(net);
    }

    pub fn net(&self) -> Option<Rc<dyn NetHost>> {
        self.net.borrow().clone()
    }

    /// Calls `sink` for every console message as it is logged.
    pub fn set_console_sink(&self, sink: impl Fn(&ConsoleMessage) + 'static) {
        *self.console_sink.borrow_mut() = Some(Box::new(sink));
    }

    /// Sets how native microtasks reach the script engine's job queue.
    pub fn set_microtask_queue(&self, queue: impl Fn(NativeMicrotask) + 'static) {
        *self.microtask_queue.borrow_mut() = Some(Rc::new(queue));
    }

    /// Queues `task` as a microtask, in order with those script queues.
    /// Without a script engine there is no such queue and the task is
    /// dropped.
    pub(crate) fn queue_microtask(&self, task: impl FnOnce(&mut Cx<'_>) + 'static) {
        let queue = self.microtask_queue.borrow().clone();
        if let Some(queue) = queue {
            queue(Box::new(task));
        }
    }

    pub fn document(&self) -> NodeId {
        self.dom.borrow().document()
    }

    // ---- console --------------------------------------------------------

    pub fn log(&self, level: ConsoleLevel, text: impl Into<String>) {
        let message = ConsoleMessage {
            level,
            text: text.into(),
            time_ms: self.clock.peek(),
        };
        if let Some(sink) = &*self.console_sink.borrow() {
            sink(&message);
        }
        self.console.borrow_mut().push(message);
    }

    pub fn console_messages(&self) -> Vec<ConsoleMessage> {
        self.console.borrow().clone()
    }

    pub(crate) fn inspector_arguments(&self, values: &[catpaw_js::Value], thrown: bool) {
        if !self.config.inspector_console {
            return;
        }
        let mut store = self.inspector_values.borrow_mut();
        if store.len() >= 512 || values.len() > 128 {
            return;
        }
        let index = self.console_len().saturating_sub(1);
        store.insert(index, (values.to_vec(), thrown));
    }

    pub fn take_inspector_values(&self) -> HashMap<usize, (Vec<catpaw_js::Value>, bool)> {
        std::mem::take(&mut *self.inspector_values.borrow_mut())
    }

    pub fn take_console_messages(&self) -> Vec<ConsoleMessage> {
        self.inspector_values.borrow_mut().clear();
        std::mem::take(&mut *self.console.borrow_mut())
    }

    /// How many console messages the page has logged (and not taken).
    pub fn console_len(&self) -> usize {
        self.console.borrow().len()
    }

    /// The console messages from index `from` on.
    pub fn console_since(&self, from: usize) -> Vec<ConsoleMessage> {
        self.console.borrow().iter().skip(from).cloned().collect()
    }

    /// Records a call to a member that is defined but not implemented.
    pub fn count_stub(&self, name: &'static str) {
        *self.stub_calls.borrow_mut().entry(name).or_insert(0) += 1;
    }

    // ---- user activation ------------------------------------------------

    /// A trusted click or key press happened.
    pub fn note_user_activation(&self) {
        self.sticky_activation.set(true);
        self.user_activation.set(Some(self.clock.peek()));
    }

    /// Whether the user acted on the page in the last five seconds
    /// (HTML's transient activation).
    pub fn has_transient_activation(&self) -> bool {
        self.user_activation
            .get()
            .is_some_and(|at| self.clock.peek() - at <= 5000.0)
    }

    /// Spends the transient activation (popups, downloads).
    pub fn consume_user_activation(&self) -> bool {
        let had = self.has_transient_activation();
        self.user_activation.set(None);
        had
    }

    // ---- storage --------------------------------------------------------

    /// Fills `localStorage` (before any script runs) with what an earlier
    /// run of the origin saved.
    pub fn seed_local_storage(&self, items: impl IntoIterator<Item = (String, String)>) {
        self.storage[0].seed(items);
    }

    /// Origin of the local area, excluding private and sandboxed contexts.
    pub fn storage_origin(&self) -> Option<&str> {
        self.storage_origin.as_deref()
    }

    /// The `localStorage` items, in order.
    pub fn local_storage_items(&self) -> Vec<(String, String)> {
        self.storage[0]
            .values
            .borrow()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    // ---- object arena ---------------------------------------------------

    /// Moves `object` into the arena.
    pub fn alloc(&self, object: impl PlatformObject) -> ObjectId {
        self.objects.borrow_mut().insert(ObjectEntry {
            object: Box::new(object),
            pins: 0,
        })
    }

    /// The most derived interface of an object, or `None` for a stale id.
    pub fn interface_of(&self, id: ObjectId) -> Option<InterfaceId> {
        self.objects.borrow().get(id).map(|e| e.object.interface())
    }

    pub fn object_exists(&self, id: ObjectId) -> bool {
        self.objects.borrow().contains_key(id)
    }

    pub fn object_count(&self) -> usize {
        self.objects.borrow().len()
    }

    /// Runs `f` on the object `id`, which must be a `T`.
    ///
    /// `f` runs with the object arena borrowed: it must not allocate or
    /// look up other objects, and must not call into script.
    pub fn with<T: 'static, R>(&self, id: ObjectId, f: impl FnOnce(&mut T) -> R) -> Fallible<R> {
        let mut objects = self.objects.borrow_mut();
        let object = objects
            .get_mut(id)
            .and_then(|e| e.object.as_any_mut().downcast_mut::<T>())
            .ok_or_else(|| Exception::type_error("Illegal invocation"))?;
        Ok(f(object))
    }

    /// Like [`PageState::with`], for callers that treat a stale or
    /// mismatched id as absence.
    pub fn try_with<T: 'static, R>(&self, id: ObjectId, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.with(id, f).ok()
    }

    /// Frees an object. Called by the script backend once the object's
    /// wrapper is unreachable and nothing pins it. The pins the object
    /// held go with it; returned are the objects that were its last pin,
    /// which the backend lets go of in turn ([`Cx::unpin`]'s part).
    pub fn free_object(&self, id: ObjectId) -> Vec<ObjectId> {
        let Some(removed) = self.objects.borrow_mut().remove(id) else {
            return Vec::new();
        };
        self.listeners
            .borrow_mut()
            .remove(&EventTargetRef::Object(id));
        removed
            .object
            .pinned()
            .into_iter()
            .filter(|&held| self.adjust_pins(held, -1) == Some(0))
            .collect()
    }

    pub fn is_pinned(&self, id: ObjectId) -> bool {
        self.objects.borrow().get(id).is_some_and(|e| e.pins > 0)
    }

    /// Returns the new pin count, or `None` for a stale id.
    fn adjust_pins(&self, id: ObjectId, delta: i32) -> Option<u32> {
        let mut objects = self.objects.borrow_mut();
        let entry = objects.get_mut(id)?;
        entry.pins = entry.pins.saturating_add_signed(delta);
        Some(entry.pins)
    }

    // ---- urls -----------------------------------------------------------

    /// The document base URL: the first `<base href>`, else the document URL.
    /// It is looked for again only when the document URL changed or a
    /// `base` element may have come, gone or changed its `href`.
    pub fn base_url(&self) -> Url {
        let dom = self.dom.borrow();
        let document_url = self.url.borrow();
        let mut cache = self.base_url_cache.borrow_mut();
        let version = dom.version();
        let element = match &*cache {
            Some(found) if found.version == version => found.element,
            Some(found) if !BaseUrl::may_have_changed(&dom, found) => found.element,
            _ => dom
                .descendants(dom.document())
                .find(|&n| dom.is_html_element(n, "base") && dom.attr(n, "href").is_some()),
        };
        let href = element.and_then(|n| dom.attr(n, "href"));
        if let Some(found) = &mut *cache
            && found.element == element
            && found.href.as_deref() == href
            && found.document_url == *document_url
        {
            found.version = version;
            return found.url.clone();
        }
        let fallback = if document_url.scheme() == "about"
            && matches!(document_url.path(), "blank" | "srcdoc")
        {
            dom.document_data()
                .about_base
                .as_ref()
                .unwrap_or(&document_url)
        } else {
            &document_url
        };
        let url = href
            .and_then(|href| crate::hyperlink::resolve(fallback, href, self.document_encoding()))
            .filter(|u| !matches!(u.scheme(), "javascript" | "data"))
            .unwrap_or_else(|| fallback.clone());
        *cache = Some(BaseUrl {
            version,
            element,
            href: href.map(str::to_string),
            document_url: document_url.clone(),
            url: url.clone(),
        });
        url
    }

    pub(crate) fn document_encoding(&self) -> &'static encoding_rs::Encoding {
        self.document_state
            .try_borrow()
            .ok()
            .and_then(|doc| encoding_rs::Encoding::for_label(doc.charset.as_bytes()))
            .unwrap_or(encoding_rs::UTF_8)
            .output_encoding()
    }

    /// HTML's encoding-parse operation for legacy interfaces.
    pub fn resolve_document_url(&self, input: &str) -> Option<Url> {
        crate::hyperlink::resolve(&self.base_url(), input, self.document_encoding())
    }

    /// Resolves `input` against the document base URL.
    pub fn resolve_url(&self, input: &str) -> Option<Url> {
        self.base_url().join(input).ok()
    }
}

/// The context of a Web API call: the page plus the script engine.
pub struct Cx<'a> {
    pub page: &'a PageState,
    pub script: &'a mut dyn ScriptHost,
}

impl<'a> Cx<'a> {
    pub fn new(page: &'a PageState, script: &'a mut dyn ScriptHost) -> Self {
        Self { page, script }
    }

    pub fn dom(&self) -> Ref<'a, Dom> {
        self.page.dom.borrow()
    }

    pub fn dom_mut(&self) -> RefMut<'a, Dom> {
        self.page.dom.borrow_mut()
    }

    pub fn document(&self) -> NodeId {
        self.page.document()
    }

    /// Keeps `id` (and the identity of its script wrapper) alive until the
    /// matching [`Cx::unpin`], whatever script does with it. Used while Rust
    /// has pending work for an object: an event being dispatched, a request
    /// in flight, a page singleton.
    pub fn pin(&mut self, id: ObjectId) {
        if self.page.adjust_pins(id, 1) == Some(1) {
            self.script.root_object(id);
        }
    }

    pub fn unpin(&mut self, id: ObjectId) {
        if self.page.adjust_pins(id, -1) == Some(0) {
            self.script.unroot_object(id);
        }
    }

    /// Reports an uncaught exception: an `error` event at the window, and
    /// a console message unless a handler cancelled it.
    pub fn report_exception(&mut self, exception: &Exception) {
        crate::events::report_exception(self, exception);
    }

    /// Performs a microtask checkpoint.
    pub fn checkpoint(&mut self) {
        self.script.run_microtasks();
    }
}

#[cfg(test)]
mod tests {
    use catpaw_dom::Attr;

    use crate::layout::tests::{find, page_with, set_attr};

    #[test]
    fn the_base_url_follows_base_elements_and_the_document_url() {
        let page = page_with("<head><meta id=m></head><body><a id=l href=x>x</a>");
        let base = || page.base_url().to_string();
        assert_eq!(base(), "https://example.test/dir/page.html");
        // Unrelated writes keep it.
        set_attr(&page, find(&page, "l"), "href", "y");
        assert_eq!(base(), "https://example.test/dir/page.html");

        let head = page.dom.borrow().parent(find(&page, "m")).unwrap();
        let first = {
            let mut dom = page.dom.borrow_mut();
            let first = dom.create_html_element("base", vec![Attr::html("href", "/other/")]);
            dom.append_child(head, first);
            first
        };
        assert_eq!(base(), "https://example.test/other/");
        set_attr(&page, first, "href", "third/");
        assert_eq!(base(), "https://example.test/dir/third/");

        // A later one does not count until the first goes.
        let second = {
            let mut dom = page.dom.borrow_mut();
            let second = dom.create_html_element("base", vec![Attr::html("href", "/second/")]);
            dom.append_child(head, second);
            second
        };
        assert_eq!(base(), "https://example.test/dir/third/");
        page.dom.borrow_mut().detach(first);
        assert_eq!(base(), "https://example.test/second/");

        // A base without `href` does not count, until it has one; one
        // that loses it gives way to the next.
        let bare = {
            let mut dom = page.dom.borrow_mut();
            let bare = dom.create_html_element("base", Vec::new());
            dom.insert_before(head, bare, Some(second));
            bare
        };
        assert_eq!(base(), "https://example.test/second/");
        set_attr(&page, bare, "href", "/bare/");
        assert_eq!(base(), "https://example.test/bare/");
        page.dom
            .borrow_mut()
            .element_mut(bare)
            .unwrap()
            .remove_attr("href");
        assert_eq!(base(), "https://example.test/second/");

        // The document URL moves (`pushState`): the base resolves anew.
        *page.url.borrow_mut() = url::Url::parse("https://example.test/a/b/c").unwrap();
        page.dom
            .borrow_mut()
            .element_mut(second)
            .unwrap()
            .remove_attr("href");
        assert_eq!(base(), "https://example.test/a/b/c");
        set_attr(&page, second, "href", "d");
        assert_eq!(base(), "https://example.test/a/b/d");
        page.dom.borrow_mut().remove_subtree(second);
        assert_eq!(base(), "https://example.test/a/b/c");
    }
}
