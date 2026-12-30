//! CatPaw engine: ties the pieces into a page that loads and runs.
//!
//! [`Page`] fetches a document (`catpaw-net`, `catpaw-fetch`), parses it
//! while running its scripts (`catpaw-web` on `catpaw-bindings-boa`), and
//! drives the event loop until the page settles. A page lives on one thread;
//! [`with_page`] gives it a dedicated one.

mod frame_policy;
pub mod group;
pub mod net;
pub mod page;

/// Release only callbacks whose last native handle has gone away.
/// Call after dropping an entire document and before tracing surviving pages.
pub use catpaw_bindings_boa::rt::release_roots as release_discarded_roots;
pub use catpaw_js::Value;
pub use catpaw_web::event_loop::{LoopLimits, LoopReport, StopReason};
pub use catpaw_web::frames::FrameId;
pub use catpaw_web::input::InputError;
pub use catpaw_web::profile;
pub use catpaw_web::settle::{
    Initiator, PendingReport, PendingRequest, PendingTimer, RequestClass, SettlePolicy, TimerClass,
};
pub use catpaw_web::workers::WorkerId;
pub use catpaw_web::{ConsoleLevel, ConsoleMessage, DialogAnswer, DialogPolicy, PageConfig};
pub use group::{GroupCaller, GroupHandle};
pub use net::{EngineNet, HeldRequestInfo, RequestGate, RequestRecord, SharedNet};
pub use page::{
    ActionError, DocumentInfo, EngineError, FrameInfo, Gate, GateRequest, HeldNavigation,
    MAX_FRAME_DEPTH, MAX_FRAMES, MAX_WORKERS, NavigationGate, PAGE_STACK_SIZE, Page, PageEvent,
    PageOptions, ScopeId, WorkerInfo, with_html, with_page,
};
