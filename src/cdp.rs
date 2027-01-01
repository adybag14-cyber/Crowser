//! Chromium DevTools Protocol over a flattened WebSocket transport.
use crate::{
    browser::Browser,
    job::Clip,
    page::quote,
    server::{Request, Response, State},
    tools::dimensions,
};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use catpaw_engine::ScopeId;
use catpaw_web::{agent, input};
use serde_json::{Value as V, json};
use std::{
    collections::{HashMap, HashSet},
    net::TcpStream,
    time::Instant,
};
use tungstenite::{Message, WebSocket};

fn primitive_result(value: catpaw_engine::page::InspectionPrimitive) -> V {
    use catpaw_engine::page::InspectionPrimitive as P;
    match value {
        P::Undefined => json!({"type":"undefined"}),
        P::Null => json!({"type":"object","subtype":"null","value":null,"description":"null"}),
        P::String(text) => json!({"type":"string","value":text}),
        P::Bool(flag) => json!({"type":"boolean","value":flag}),
        P::Number(number) => {
            let special = if number.is_nan() {
                Some("NaN")
            } else if number == f64::INFINITY {
                Some("Infinity")
            } else if number == f64::NEG_INFINITY {
                Some("-Infinity")
            } else if number == 0.0 && number.is_sign_negative() {
                Some("-0")
            } else {
                None
            };
            if let Some(text) = special {
                json!({"type":"number","unserializableValue":text,"description":text})
            } else if number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_991.0 {
                json!({"type":"number","value":number as i64})
            } else {
                json!({"type":"number","value":number})
            }
        }
    }
}

#[path = "cdp_auth.rs"]
mod auth;
#[path = "cdp_coverage.rs"]
mod coverage;
#[path = "cdp_dom.rs"]
mod dom_events;
#[path = "cdp_download.rs"]
mod download;
#[path = "cdp_fetch.rs"]
mod fetch;
#[path = "cdp_frames.rs"]
mod frame_scopes;
#[path = "cdp_hub.rs"]
mod hub;
#[path = "cdp_modal.rs"]
mod modal;
#[path = "cdp_network.rs"]
mod network;
#[path = "cdp_popups.rs"]
mod popups;
#[path = "cdp_storage.rs"]
mod storage;
#[path = "cdp_targets.rs"]
mod targets;
#[path = "cdp_upload.rs"]
mod upload;
#[path = "cdp_workers.rs"]
mod workers;
pub(crate) use hub::Hub;
pub(crate) use targets::Targets;

const PRODUCT: &str = crate::job::UA;
pub fn discovery(state: &State, r: &Request) -> Result<Response> {
    let url = state.ws("/devtools/browser/crowser");
    let value = match r.path.trim_end_matches('/') {
        "/json/version" => {
            json!({"Browser":PRODUCT,"Protocol-Version":"1.3","User-Agent":crate::job::UA,"webSocketDebuggerUrl":url})
        }
        "/json/protocol" => {
            json!({"version":{"major":"1","minor":"3"},"domains":(["Browser","Page","Target","Runtime","Network","DOM","Input","Storage","Emulation"].map(|d|json!({"domain":d})))} )
        }
        other => return state.cdp_targets.respond(state, r, other),
    };
    Ok(Response::json(200, value))
}

struct Paused {
    id: V,
    sid: String,
    frame: String,
    loader: String,
    url: String,
}
/// Pending results are local to a client, target, frame and session.
/// The original expression is never evaluated again while waiting.
struct RemoteWait {
    task: catpaw_engine::page::Inspection,
    world: usize,
    client: u64,
    target: String,
    session: String,
    command: V,
    until: Instant,
    cancelled: bool,
}
struct Connection {
    b: Browser,
    dispose_on_detach: HashSet<String>,
    interrupt: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    events: Vec<V>,
    sid: String,
    attached: HashMap<String, String>,
    session_parents: HashMap<String, String>,
    discover: bool,
    auto: bool,
    runtimes: HashSet<String>,
    workers: workers::Workers,
    bindings: HashMap<(String, String), u64>,
    worlds: HashMap<String, Vec<String>>,
    loaders: HashMap<String, String>,
    scripts: HashMap<String, (String, String)>,
    start: Instant,
    responses: HashMap<String, String>,
    resources: network::Resources,
    mouse: (f32, f32),
    end: bool,
    trace: bool,
    intercepts: HashMap<String, V>,
    pending: HashMap<String, Paused>,
    challenges: HashMap<String, auth::Waiting>,
    evaluations: Vec<RemoteWait>,
    deferred: Option<RemoteWait>,
    routing: fetch::Routing,
    enabled: HashSet<String>,
    browser_sessions: HashSet<String>,
    whitespace: HashSet<String>,
    dom_views: HashMap<(String, String), dom_events::View>,
    object_frames: HashMap<String, u32>,
    object_worlds: HashMap<String, usize>,
    active_world: usize,
    client_scope: u64,
    scopes: frame_scopes::FrameScopes,
    downloads: HashMap<String, download::Destination>,
    close_prompt: HashMap<String, String>,
    close_after_reply: Option<String>,
    touch: HashMap<String, (f32, f32)>,
    offline: HashSet<String>,
    tracing: Option<Trace>,
    coverage: coverage::Coverage,
    screencast: HashMap<String, V>,
    search: HashMap<String, Vec<usize>>,
}
impl Connection {
    fn new(opts: &crate::server::Options, first: Option<String>) -> Result<Self> {
        let mut b = Browser::new(opts.private(), opts.allow_local_files);
        b.config.observe_http = true;
        let size = if opts.tools.window_size == "800x600" {
            "1280x720"
        } else {
            &opts.tools.window_size
        };
        (b.config.width, b.config.height) = dimensions(size)?;
        if let Some(ua) = &opts.user_agent {
            b.config.user_agent = ua.clone()
        }
        if let Some(lang) = &opts.lang {
            b.config.language = lang.clone()
        }
        if let Some(proxy) = &opts.proxy_server {
            b.config.proxy = proxy.clone()
        }
        if !opts.no_first_page {
            b.create_named(
                opts.start_url.as_deref().unwrap_or("about:blank"),
                "",
                first,
            )?;
        }
        Ok(Self {
            b,
            dispose_on_detach: HashSet::new(),
            interrupt: None,
            events: vec![],
            sid: String::new(),
            attached: HashMap::new(),
            session_parents: HashMap::new(),
            discover: false,
            auto: false,
            runtimes: HashSet::new(),
            workers: Default::default(),
            bindings: HashMap::new(),
            worlds: HashMap::new(),
            loaders: HashMap::new(),
            scripts: HashMap::new(),
            start: Instant::now(),
            responses: HashMap::new(),
            resources: network::Resources::default(),
            mouse: (0., 0.),
            end: false,
            trace: opts.tools.trace,
            intercepts: HashMap::new(),
            pending: HashMap::new(),
            challenges: HashMap::new(),
            evaluations: Vec::new(),
            deferred: None,
            routing: Default::default(),
            enabled: HashSet::new(),
            browser_sessions: HashSet::new(),
            whitespace: HashSet::new(),
            dom_views: HashMap::new(),
            object_frames: HashMap::new(),
            object_worlds: HashMap::new(),
            active_world: 0,
            client_scope: {
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            },
            scopes: Default::default(),
            downloads: HashMap::new(),
            close_prompt: HashMap::new(),
            close_after_reply: None,
            touch: HashMap::new(),
            offline: HashSet::new(),
            tracing: None,
            coverage: Default::default(),
            screencast: HashMap::new(),
            search: HashMap::new(),
        })
    }
    fn send(&mut self, sid: &str, name: &str, p: V) {
        let mut e = json!({"method":name,"params":p});
        if !sid.is_empty() {
            e["sessionId"] = sid.into()
        }
        self.events.push(e)
    }
    fn event(&mut self, name: &str, p: V) {
        self.send(&self.sid.clone(), name, p)
    }
    fn root(&mut self, name: &str, p: V) {
        self.send("", name, p)
    }
    fn timestamp(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }
    fn info(&self, id: &str) -> V {
        if let Some(info) = self.popup_info(id) {
            return info;
        }
        let Some(t) = self.b.tabs.get(id) else {
            return json!({"type":"browser","targetId":"browser","url":"","title":"Crowser","attached":true,"canAccessOpener":false});
        };
        let group = self.b.groups.get(id).cloned().unwrap_or_default();
        json!({"type":"page","targetId":id,"url":t.url.as_str(),"title":t.title(),"attached":self.attached.values().any(|v|v==id),"canAccessOpener":false,"browserContextId":group})
    }
    fn attach(&mut self, id: &str, waiting: bool) -> String {
        let sid = self.b.id("session-");
        self.attached.insert(sid.clone(), id.into());
        let parent = if self.browser_sessions.contains(&self.sid) {
            self.sid.clone()
        } else {
            String::new()
        };
        self.session_parents.insert(sid.clone(), parent.clone());
        self.send(
            &parent,
            "Target.attachedToTarget",
            json!({"sessionId":sid,"targetInfo":self.info(id),"waitingForDebugger":waiting}),
        );
        sid
    }
    fn release_session(&mut self, sid: &str) {
        self.release_workers(sid);
        self.coverage.release(sid);
        self.session_parents.remove(sid);
        self.runtimes.remove(sid);
        if self.worlds.remove(sid).is_some() {
            let prefix = format!("{}:{sid}:", self.client_scope);
            for tab in self.b.tabs.values_mut() {
                if let crate::page::Content::Live(page) = &mut tab.content {
                    page.release_inspector_worlds(&prefix);
                }
            }
        }
        self.intercepts.remove(sid);
        self.release_routes(sid);
        self.resources.release(sid);
        self.bindings.retain(|(session, _), _| session != sid);
        self.browser_sessions.remove(sid);
        self.whitespace.remove(sid);
        self.dom_views.retain(|(owner, _), _| owner != sid);
        self.screencast.remove(sid);
        self.pending.retain(|_, p| p.sid != sid);
        self.challenges
            .retain(|_, c| c.session != sid && c.navigation.sid != sid);
        self.enabled.retain(|key| {
            key.split_once(':')
                .is_none_or(|(session, _)| session != sid)
        });
    }
    fn crash_page(&mut self) -> Result<V> {
        let target = self.b.current.clone();
        ensure!(!self.b.crashed.contains(&target), "Page crashed");
        let popups = self
            .b
            .popups
            .iter()
            .filter(|(_, w)| w.tab == target)
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        for id in popups {
            self.close(&id)?;
        }
        self.b.discard_renderer()?;
        self.reset_scopes();
        let listeners = self.interested(&["inspector", "page"]);
        for sid in listeners {
            self.send(&sid, "Inspector.targetCrashed", json!({}));
        }
        self.root(
            "Target.targetCrashed",
            json!({"targetId":target,"status":"crashed","errorCode":1}),
        );
        bail!("Page crashed")
    }

    fn close(&mut self, id: &str) -> Result<()> {
        self.close_prompt.remove(id);
        let related = self
            .b
            .popups
            .iter()
            .filter(|(_, w)| w.tab == id)
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        for popup in related {
            self.close(&popup)?;
        }
        self.b.close(id)?;
        self.b.devices.remove(id);
        self.touch.remove(id);
        self.offline.remove(id);
        let sessions: Vec<_> = self
            .attached
            .iter()
            .filter(|(_, v)| *v == id)
            .map(|(k, _)| k.clone())
            .collect();
        for sid in sessions {
            self.attached.remove(&sid);
            let parent = self.session_parents.remove(&sid).unwrap_or_default();
            self.release_session(&sid);
            self.send(
                &parent,
                "Target.detachedFromTarget",
                json!({"sessionId":sid,"targetId":id}),
            )
        }
        self.root("Target.targetDestroyed", json!({"targetId":id}));
        Ok(())
    }
    fn frame(&self) -> Result<V> {
        let id = &self.b.current;
        let target_url = self.target_url()?;
        Ok(
            json!({"id":id,"loaderId":self.loaders.get(id).unwrap_or(id),"url":target_url.as_str(),"domainAndRegistry":target_url.host_str().unwrap_or_default(),"securityOrigin":target_url.origin().ascii_serialization(),"mimeType":"text/html","secureContextType":if target_url.scheme()=="https"{"Secure"}else{"InsecureScheme"},"crossOriginIsolatedContextType":"NotIsolated","gatedAPIFeatures":[]}),
        )
    }
    fn context(&mut self, world: &str, id: usize) -> Result<()> {
        let data = json!({"context":{"id":id,"origin":self.target_url()?.origin().ascii_serialization(),"name":world,"uniqueId":self.b.id("execution-"),"auxData":{"isDefault":id==1,"type":if id==1{"default"}else{"isolated"},"frameId":self.b.current}}});
        if let Some(unique) = data["context"]["uniqueId"].as_str() {
            self.bind_world(unique, self.b.root_frame(), id);
        }
        self.event("Runtime.executionContextCreated", data);
        Ok(())
    }
    fn contexts(&mut self) -> Result<()> {
        self.context("", 1)?;
        let children = self.children()?;
        for child in &children {
            self.child_context(child, "", 1);
        }
        let names = self.worlds.get(&self.sid).cloned().unwrap_or_default();
        for (i, name) in names.iter().enumerate() {
            self.context(name, i + 2)?;
            for child in &children {
                self.child_context(child, name, i + 2);
            }
        }
        Ok(())
    }
    fn network_enabled(&self) -> bool {
        self.tracing.is_some() || self.enabled.contains(&format!("{}:network", self.sid))
    }
    fn lifecycle(&mut self, loader: &str, name: &str) {
        if self.enabled.contains(&format!("{}:lifecycle", self.sid)) {
            self.event("Page.lifecycleEvent",json!({"frameId":self.b.current,"loaderId":loader,"name":name,"timestamp":self.timestamp()}));
        }
    }
    fn started(&mut self, url: &str) -> Result<(String, String)> {
        let frame = self.b.current.clone();
        let loader = self.b.id("load-");
        self.loaders.insert(frame.clone(), loader.clone());
        self.event("Page.frameStartedLoading", json!({"frameId":frame}));
        if self.network_enabled() {
            let ts = self.timestamp();
            let req = json!({"url":url,"method":"GET","headers":self.b.config.headers,"initialPriority":"VeryHigh","referrerPolicy":"strict-origin-when-cross-origin"});
            self.event("Network.requestWillBeSent",json!({"requestId":loader,"loaderId":loader,"frameId":frame,"documentURL":url,"request":req,"timestamp":ts,"wallTime":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs_f64(),"initiator":{"type":"other"},"type":"Document","redirectHasExtraInfo":false}));
        }
        Ok((frame, loader))
    }
    fn navigate(&mut self, url: &str, html: Option<String>) -> Result<V> {
        if html.is_none()
            && url.contains('#')
            && let Ok(mut target) = url::Url::parse(url)
        {
            let mut old = self.target_url()?;
            let frag = target.fragment().map(str::to_string);
            target.set_fragment(None);
            old.set_fragment(None);
            if old == target && frag.is_some() {
                self.b
                    .tab_mut()?
                    .eval(&format!("history.pushState(null,'',{})", quote(url)))?;
                self.event(
                    "Page.navigatedWithinDocument",
                    json!({"frameId":self.b.current,"url":url,"navigationType":"fragment"}),
                );
                return Ok(json!({"frameId":self.b.current,"isDownload":false}));
            }
        }
        let (frame, loader) = self.started(url)?;
        let result = if self.offline.contains(&self.b.current)
            && html.is_none()
            && url.starts_with("http")
        {
            Err(anyhow::anyhow!("net::ERR_INTERNET_DISCONNECTED"))
        } else {
            self.b.goto(url, html)
        };
        self.finished(frame, loader, result)
    }
    fn finished(&mut self, frame: String, loader: String, result: Result<()>) -> Result<V> {
        let net_on = self.network_enabled();
        if let Err(e) = result {
            if net_on {
                self.event("Network.loadingFailed",json!({"requestId":loader,"timestamp":self.timestamp(),"type":"Document","errorText":e.to_string()}));
            }
            self.event("Page.frameStoppedLoading", json!({"frameId":frame}));
            return Ok(json!({"frameId":frame,"loaderId":loader,"errorText":e.to_string()}));
        }
        if self.needs_device_patch() {
            self.apply_device()?;
        }
        let mut traffic = self.take_network();
        let mut doc_len = 0usize;
        if net_on {
            let document = self.navigation_network(&loader, &mut traffic);
            let t = self.b.tab()?;
            let source = if let Some(raw) = &t.source {
                raw.clone()
            } else {
                t.read("html", &self.b.config)?
                    .as_str()
                    .unwrap_or_default()
                    .into()
            };
            let len = source.len();
            if self.responses.len() >= 16 {
                self.responses.clear()
            }
            self.responses.insert(loader.clone(), source);
            let resp = json!({"url":t.url.as_str(),"status":t.status,"statusText":http::StatusCode::from_u16(t.status).ok().and_then(|s|s.canonical_reason()).unwrap_or("OK"),"headers":t.headers,"mimeType":"text/html","charset":"utf-8","connectionReused":false,"connectionId":1,"encodedDataLength":len,"securityState":"neutral","protocol":"http/1.1"});
            let (resp, len) = document.unwrap_or((resp, len));
            doc_len = len;
            self.event("Network.responseReceived",json!({"requestId":loader,"loaderId":loader,"frameId":frame,"timestamp":self.timestamp(),"type":"Document","response":resp,"hasExtraInfo":false}));
        }
        self.reset_scopes();
        if self.runtimes.contains(&self.sid) {
            self.event("Runtime.executionContextsCleared", json!({}));
        }
        self.lifecycle(&loader, "init");
        self.event(
            "Page.frameNavigated",
            json!({"frame":self.frame()?,"type":"Navigation"}),
        );
        let children = self.children()?;
        self.remember_children(children.clone());
        let lifecycle_on = self.enabled.contains(&format!("{}:lifecycle", self.sid));
        for child in children {
            self.event(
                "Page.frameAttached",
                json!({"frameId":child["id"],"parentFrameId":child["parentId"]}),
            );
            self.event(
                "Page.frameNavigated",
                json!({"frame":child,"type":"Navigation"}),
            );
            if lifecycle_on {
                for name in ["init", "DOMContentLoaded", "load", "networkIdle"] {
                    self.event("Page.lifecycleEvent",json!({"frameId":child["id"],"loaderId":child["loaderId"],"name":name,"timestamp":self.timestamp()}));
                }
            }
            self.event("Page.frameStoppedLoading", json!({"frameId":child["id"]}));
        }
        if self.runtimes.contains(&self.sid) {
            self.contexts()?
        }
        if net_on {
            self.resource_events(traffic);
            self.event(
                "Network.loadingFinished",
                json!({"requestId":loader,"timestamp":self.timestamp(),"encodedDataLength":doc_len}),
            );
        }
        self.event(
            "Page.domContentEventFired",
            json!({"timestamp":self.timestamp()}),
        );
        self.lifecycle(&loader, "DOMContentLoaded");
        if !self.pause_load(&frame, &loader) {
            self.finish_load(&frame, &loader);
        }
        if self.discover {
            self.root(
                "Target.targetInfoChanged",
                json!({"targetInfo":self.info(&frame)}),
            );
        }
        Ok(json!({"frameId":frame,"loaderId":loader,"isDownload":false}))
    }
    fn finish_load(&mut self, frame: &str, loader: &str) {
        self.lifecycle(loader, "load");
        self.event("Page.loadEventFired", json!({"timestamp":self.timestamp()}));
        self.event("Page.frameStoppedLoading", json!({"frameId":frame}));
        self.lifecycle(loader, "networkAlmostIdle");
        self.lifecycle(loader, "networkIdle");
    }

    fn remote(&mut self, src: &str, by_value: bool, wait: bool) -> Result<V> {
        self.describe_remote(src, json!({"byValue":by_value,"wait":wait}))
    }

    fn describe_remote(&mut self, src: &str, options: V) -> Result<V> {
        let id = self.b.id("obj-");
        let target = self.b.current.clone();
        let worker = self.workers.sessions.get(&self.sid);
        let defer = options["wait"] == true;
        let start = Instant::now();
        // Cache the helper in its owning realm. Resolving a property descriptor
        // on another frame must not transfer a reference to the top document.
        let tab = self.b.tab_mut()?;
        let url = src
            .lines()
            .rev()
            .find_map(|s| s.trim().strip_prefix("//# sourceURL="))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| worker.map_or(tab.url.as_str(), |w| w.url.as_str()))
            .to_owned();
        let mapper = include_str!("cdp_remote.js");
        boa_engine::Script::register_host_expression(Some("crowser:inspector"), mapper);
        let encoded = options.to_string();
        let mut limits = tab.options.limits.clone();
        // Yield to other commands once a short foreground turn has run.
        // Outstanding promises continue from the controller's background turns.
        if defer {
            limits.max_steps = limits.max_steps.min(32);
        }
        let timeout = options["timeout"]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.)
            .map(|v| std::time::Duration::from_secs_f64((v / 1000.).min(86400.)));
        if let Some(duration) = timeout {
            limits.wall = limits.wall.min(duration);
        }
        let page = tab.live()?;
        let scope = worker.map_or_else(
            || ScopeId::Frame(page.current_frame()),
            |w| ScopeId::Worker(w.key),
        );
        if self.active_world > 1 {
            let name = format!("{}:{}:{}", self.client_scope, self.sid, self.active_world);
            page.select_inspector_world(Some(&name))
                .map_err(crate::page::script_error)?;
        }
        page.inspect_scope_interrupt(scope, self.interrupt.clone());
        let result = page.begin_scope_inspection(
            scope,
            src,
            &url,
            mapper,
            Some((&id, &encoded)),
            &limits,
            timeout,
            options["inspect"] != true && options["console"] != true,
        );
        page.inspect_scope_interrupt(scope, None);
        if self.active_world > 1 {
            page.select_inspector_world(None)
                .map_err(crate::page::script_error)?;
        }
        page.follow_navigations()
            .map_err(crate::page::script_error)?;
        tab.url = page.url();
        use catpaw_engine::page::InspectionResult;
        let result = match result {
            Ok(InspectionResult::Primitive(value)) => {
                return Ok(json!({"result":primitive_result(value)}));
            }
            Ok(InspectionResult::Ready(value)) => Ok(value),
            Ok(InspectionResult::Pending(task)) if defer => {
                ensure!(self.evaluations.len() < 64, "Too many pending evaluations");
                self.deferred = Some(RemoteWait {
                    task,
                    world: self.active_world,
                    client: 0,
                    target,
                    session: self.sid.clone(),
                    command: V::Null,
                    until: start + limits.wall,
                    cancelled: false,
                });
                return Ok(V::Null);
            }
            Ok(InspectionResult::Pending(_)) => Err("the promise did not settle".to_string()),
            Err(e) => Err(e),
        };
        self.finish_remote(result, scope, self.active_world, options["inspect"] == true)
    }

    fn finish_remote(
        &mut self,
        result: Result<String, String>,
        scope: ScopeId,
        world: usize,
        inspect: bool,
    ) -> Result<V> {
        let obj: V = match result {
            Ok(s) => serde_json::from_str(&s)?,
            Err(e) => {
                return Ok(
                    json!({"result":{"type":"object","subtype":"error","description":e.to_string()},"exceptionDetails":{"exceptionId":1,"text":e.to_string(),"lineNumber":0,"columnNumber":0,"exception":{"type":"object","subtype":"error","description":e.to_string()}}}),
                );
            }
        };
        if let Some(reason) = obj["serializationError"].as_str() {
            bail!("{reason}");
        }
        ensure!(
            obj["missing"] != true,
            "Could not find object with given id"
        );
        if let ScopeId::Frame(catpaw_engine::FrameId(frame)) = scope
            && (frame != 0 || world > 1)
        {
            let mut save = |remote: &V| {
                if let Some(key) = remote["objectId"].as_str() {
                    if frame != 0 {
                        self.object_frames.insert(key.to_owned(), frame);
                    }
                    if world > 1 {
                        self.object_worlds.insert(key.to_owned(), world);
                    }
                }
            };
            save(&obj);
            save(&obj["thrown"]["exception"]);
            for property in ["result", "internalProperties"]
                .iter()
                .flat_map(|k| obj[*k].as_array().into_iter().flatten())
            {
                for field in ["value", "get", "set", "symbol"] {
                    save(&property[field]);
                }
            }
        }
        if inspect {
            return Ok(obj);
        }
        if let Some(mut details) = obj.get("thrown").cloned() {
            details["exceptionId"] = 1.into();
            return Ok(json!({"result":details["exception"],"exceptionDetails":details}));
        }
        Ok(json!({"result":obj}))
    }
    /// Collect both settled and abandoned evaluations on the controller
    /// thread, after the browser has been returned to shared ownership.
    fn ready_evaluations(&mut self, shared: Option<&Browser>) -> Vec<(u64, V)> {
        let now = Instant::now();
        let mut replies = Vec::new();
        let mut i = 0;
        while i < self.evaluations.len() {
            let wait = &self.evaluations[i];
            let browser = shared.unwrap_or(&self.b);
            let owner = browser
                .popups
                .get(&wait.target)
                .map_or(&wait.target, |w| &w.tab);
            let page = browser.tabs.get(owner).and_then(|tab| match &tab.content {
                crate::page::Content::Live(page) => Some(page.as_ref()),
                _ => None,
            });
            let done = if wait.cancelled {
                Some(Err("Execution was terminated".into()))
            } else if !wait.session.is_empty()
                && self.session_page(&wait.session) != Some(&wait.target)
            {
                Some(Err("Session closed".into()))
            } else if let Some(page) = page {
                wait.task
                    .poll(page)
                    .or_else(|| (now >= wait.until).then(|| Err("Evaluation timed out".into())))
            } else {
                Some(Err("Execution context was destroyed.".into()))
            };
            let Some(result) = done else {
                i += 1;
                continue;
            };
            let wait = self.evaluations.remove(i);
            let mut response = wait.command;
            match result.and_then(|text| {
                self.finish_remote(Ok(text), wait.task.scope(), wait.world, false)
                    .map_err(|e| e.to_string())
            }) {
                Ok(data) => response["result"] = data,
                Err(e) => response["error"] = json!({"code":-32000,"message":e}),
            }
            replies.push((wait.client, response));
        }
        replies
    }

    fn object(id: &str) -> String {
        format!("globalThis.__crowserObjects[{}]", quote(id))
    }
    fn request_world(&self, p: &V) -> Result<usize> {
        let named = p["uniqueContextId"]
            .as_str()
            .and_then(|id| self.scopes.unique.get(id))
            .map(|entry| entry.3);
        let object = p["objectId"]
            .as_str()
            .or(p["promiseObjectId"].as_str())
            .and_then(|id| self.object_worlds.get(id).copied());
        let world = p["executionContextId"]
            .as_u64()
            .or(p["contextId"].as_u64())
            .map(|id| (id % 1000) as usize)
            .or(named)
            .or(object)
            .unwrap_or(1);
        if world > 1 {
            ensure!(
                self.worlds
                    .get(&self.sid)
                    .is_some_and(|names| world <= names.len() + 1),
                "Unknown execution context"
            );
        }
        ensure!(
            object.is_none_or(|index| index == world),
            "Object belongs to another execution context"
        );
        Ok(world)
    }

    fn runtime(&mut self, method: &str, p: &V) -> Result<V> {
        let s = |k: &str| p[k].as_str().unwrap_or_default();
        let by_value =
            p["returnByValue"] == true || p["serializationOptions"]["serialization"] == "json";
        let wait = p["awaitPromise"] == true;
        match method {
            "Runtime.enable" => {
                self.runtimes.insert(self.sid.clone());
                self.contexts()?;
            }
            "Runtime.disable" => {
                self.runtimes.remove(&self.sid);
            }
            "Runtime.evaluate" => {
                ensure!(p["expression"].is_string(), "Missing expression");
                return self.describe_remote(s("expression"),json!({"byValue":by_value,"wait":wait,"objectGroup":p["objectGroup"],"timeout":p["timeout"]}));
            }
            "Runtime.callFunctionOn" => {
                ensure!(
                    p["functionDeclaration"].is_string(),
                    "Missing functionDeclaration"
                );
                ensure!(
                    p["objectId"].is_string()
                        || p["executionContextId"].is_number()
                        || p["uniqueContextId"].is_string(),
                    "Missing execution context or objectId"
                );
                let args = p["arguments"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|a| {
                        if let Some(k) = a["objectId"].as_str() {
                            Self::object(k)
                        } else if let Some(u) = a["unserializableValue"].as_str() {
                            u.to_owned()
                        } else {
                            a.get("value")
                                .map(V::to_string)
                                .unwrap_or("undefined".into())
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                let recv = if s("objectId").is_empty() {
                    "globalThis".into()
                } else {
                    Self::object(s("objectId"))
                };
                let expr = format!("({}\n).apply({recv},[{args}])", s("functionDeclaration"));
                return self.describe_remote(&expr,json!({"byValue":by_value,"wait":wait,"objectGroup":p["objectGroup"],"timeout":p["timeout"]}));
            }
            "Runtime.awaitPromise" => {
                return self.remote(&Self::object(s("promiseObjectId")), by_value, true);
            }
            "Runtime.getProperties" => {
                let id = p["objectId"].as_str().context("Missing objectId")?;
                return self.describe_remote("",json!({"inspect":true,"objectId":id,"ownProperties":p["ownProperties"]==true,
                    "accessorPropertiesOnly":p["accessorPropertiesOnly"]==true,"nonIndexedPropertiesOnly":p["nonIndexedPropertiesOnly"]==true}));
            }
            "Runtime.releaseObject" => {
                let key = p["objectId"].as_str().context("Missing objectId")?;
                self.object_frames.remove(key);
                self.object_worlds.remove(key);
                let expression = format!("delete globalThis.__crowserObjects?.[{}]", quote(key));
                if self.active_world > 1 || self.workers.sessions.contains_key(&self.sid) {
                    self.remote(&expression, true, false)?;
                } else {
                    self.b.tab_mut()?.eval(&expression)?;
                }
            }
            "Runtime.releaseObjectGroup" => {
                let group = quote(p["objectGroup"].as_str().context("Missing objectGroup")?);
                let expression = format!(
                    "(()=>{{const table=globalThis.__crowserObjectGroups,ids=table?.[{group}];if(!ids)return []; for(const id of ids)delete globalThis.__crowserObjects[id];delete table[{group}];return [...ids]}})()"
                );
                let removed =
                    if self.active_world > 1 || self.workers.sessions.contains_key(&self.sid) {
                        self.remote(&expression, true, false)?["result"]["value"].take()
                    } else {
                        self.b.tab_mut()?.eval(&expression)?
                    };
                for key in removed
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(V::as_str)
                {
                    self.object_frames.remove(key);
                    self.object_worlds.remove(key);
                }
            }
            "Runtime.addBinding" => {
                let name = p["name"].as_str().context("Missing binding name")?;
                ensure!(
                    name.len() <= 4096 && self.bindings.len() < 1024,
                    "Too many bindings or name too long"
                );
                ensure!(
                    p["executionContextId"].is_null() || p["executionContextName"].is_null(),
                    "Conflicting execution contexts"
                );
                let context = p["executionContextId"]
                    .as_u64()
                    .or_else(|| {
                        let world = p["executionContextName"].as_str()?;
                        self.worlds
                            .get(&self.sid)?
                            .iter()
                            .position(|w| w == world)
                            .map(|i| i as u64 + 2)
                    })
                    .unwrap_or(1);
                let page = self.b.tab_mut()?.live()?;
                let world = context % 1000;
                if world > 1 {
                    let key = format!("{}:{}:{world}", self.client_scope, self.sid);
                    page.bind_inspector_world(&key, name)
                        .map_err(crate::page::script_error)?;
                } else {
                    page.add_inspector_binding(name)
                        .map_err(crate::page::script_error)?;
                }
                self.bindings
                    .insert((self.sid.clone(), name.to_string()), context);
            }
            "Runtime.removeBinding" => {
                let name = p["name"].as_str().context("Missing binding name")?;
                self.bindings.remove(&(self.sid.clone(), name.to_owned()));
                self.b.tab_mut()?.live()?.remove_inspector_binding(name);
            }
            "Runtime.getHeapUsage" => {
                let dom = self
                    .b
                    .tab()?
                    .with_dom(|d| d.len() * std::mem::size_of::<catpaw_dom::Node>());
                let (used, total) = boa_engine::gc::managed_heap_bytes();
                return Ok(json!({"usedSize":used,"totalSize":total,"embedderHeapUsedSize":dom}));
            }
            "Runtime.terminateExecution" => {
                for pending in &mut self.evaluations {
                    if pending.session == self.sid {
                        pending.cancelled = true;
                    }
                }
            }
            "Runtime.discardConsoleEntries" => {
                self.b.tab_mut()?.live()?.state().take_console_messages();
                self.runtime(
                    "Runtime.releaseObjectGroup",
                    &json!({"objectGroup":"console"}),
                )?;
            }
            "Runtime.runIfWaitingForDebugger" => {}
            _ => bail!("unknown method {method}"),
        }
        Ok(json!({}))
    }
    fn command(&mut self, m: &str, p: &V) -> Result<V> {
        let s = |k: &str| p[k].as_str().unwrap_or_default();
        if let Some(w) = self.workers.sessions.get(&self.sid).cloned() {
            self.b.switch(&w.target)?;
            return self.worker_command(m, p, w);
        }
        if let Some(id) = self.attached.get(&self.sid) {
            self.b.switch(id)?
        }
        if self.b.crashed.contains(&self.b.current)
            && !m.starts_with("Browser.")
            && !m.starts_with("Target.")
            && !m.starts_with("Inspector.")
            && !matches!(
                m,
                "Page.reload" | "Page.navigate" | "Page.close" | "Page.enable" | "Page.disable"
            )
        {
            bail!("Page crashed")
        }
        match m {
            "Browser.getVersion" => {
                return Ok(
                    json!({"product":PRODUCT,"protocolVersion":"1.3","userAgent":self.b.config.user_agent,"revision":"Crowser","jsVersion":"Boa"}),
                );
            }
            "Browser.grantPermissions" | "Browser.resetPermissions" | "Browser.setPermission" => {
                let context = self
                    .b
                    .contexts
                    .get(s("browserContextId"))
                    .context("unknown browser context")?;
                let permissions = &context.permissions;
                let origin = if s("origin").is_empty() {
                    "*".to_string()
                } else {
                    let url = url::Url::parse(s("origin"))?;
                    ensure!(
                        matches!(url.scheme(), "http" | "https") && url.has_host(),
                        "invalid permission origin"
                    );
                    url.origin().ascii_serialization()
                };
                fn names(name: &str) -> Result<&'static [&'static str]> {
                    match name {
                        "geolocation" => Ok(&["geolocation"]),
                        "clipboardReadWrite" => Ok(&["clipboard-read", "clipboard-write"]),
                        "clipboardSanitizedWrite" | "clipboard-write" => Ok(&["clipboard-write"]),
                        "clipboard-read" => Ok(&["clipboard-read"]),
                        _ => bail!("unsupported permission {name}"),
                    }
                }
                match m {
                    "Browser.resetPermissions" => permissions.reset(),
                    "Browser.setPermission" => {
                        let setting = match s("setting") {
                            "granted" => "granted",
                            "denied" => "denied",
                            "prompt" => "prompt",
                            _ => bail!("invalid permission setting"),
                        };
                        permissions.set(
                            origin,
                            names(p["permission"]["name"].as_str().unwrap_or_default())?,
                            setting,
                        );
                    }
                    _ => {
                        let mut granted = Vec::new();
                        for name in p["permissions"].as_array().context("missing permissions")? {
                            granted.extend_from_slice(names(
                                name.as_str().context("invalid permission")?,
                            )?);
                        }
                        permissions.replace(origin, &granted);
                    }
                }
            }
            "Browser.close" => self.end = true,
            "Browser.getWindowForTarget" | "Browser.getWindowBounds" => {
                return Ok(
                    json!({"windowId":1,"bounds":{"width":self.b.config.width,"height":self.b.config.height,"top":0,"left":0,"windowState":"normal"}}),
                );
            }
            "Target.getTargetInfo" => {
                return Ok(
                    json!({"targetInfo":self.info(p["targetId"].as_str().unwrap_or(&self.b.current))}),
                );
            }
            "Target.getTargets" => {
                return Ok(
                    json!({"targetInfos":self.all_targets().iter().map(|k|self.info(k)).collect::<Vec<_>>()}),
                );
            }
            "Target.getBrowserContexts" => {
                return Ok(
                    json!({"browserContextIds":self.b.contexts.keys().filter(|id|!id.is_empty()).collect::<Vec<_>>()}),
                );
            }
            "Target.createBrowserContext" => {
                let group = self.b.context();
                if p["disposeOnDetach"] == true {
                    self.dispose_on_detach.insert(group.clone());
                }
                return Ok(json!({"browserContextId":group}));
            }
            "Target.disposeBrowserContext" => {
                let group = s("browserContextId");
                ensure!(!group.is_empty(), "missing context");
                for id in self
                    .b
                    .groups
                    .iter()
                    .filter(|(_, g)| g.as_str() == group)
                    .map(|(id, _)| id.clone())
                    .collect::<Vec<_>>()
                {
                    if self.b.tabs.contains_key(&id) || self.b.popups.contains_key(&id) {
                        self.close(&id)?;
                    }
                }
                self.dispose_on_detach.remove(group);
                self.downloads.remove(group);
                self.b.contexts.remove(group);
            }
            "Target.setDiscoverTargets" => {
                self.discover = p["discover"] == true;
                if self.discover {
                    for id in self.all_targets() {
                        self.root("Target.targetCreated", json!({"targetInfo":self.info(&id)}))
                    }
                }
            }
            "Target.setAutoAttach" if self.sid.is_empty() => {
                self.auto = p["autoAttach"] == true;
                if self.auto {
                    for id in self.all_targets() {
                        if !self.attached.values().any(|v| v == &id) {
                            self.attach(&id, false);
                        }
                    }
                }
            }
            "Target.setAutoAttach" => self.auto_workers(p["autoAttach"] == true),
            "Target.attachToBrowserTarget" => {
                let id = self.b.id("browser-session-");
                self.browser_sessions.insert(id.clone());
                self.root("Target.attachedToTarget",json!({"sessionId":id,"targetInfo":self.info("browser"),"waitingForDebugger":false}));
                return Ok(json!({"sessionId":id}));
            }
            "Target.attachToTarget" => {
                let id = s("targetId");
                ensure!(
                    self.b.tabs.contains_key(id) || self.b.popups.contains_key(id),
                    "no target"
                );
                return Ok(json!({"sessionId":self.attach(id,false)}));
            }
            "Target.detachFromTarget" => {
                let id = s("sessionId");
                if self.detach_worker(id, true) {
                    return Ok(json!({}));
                }
                let parent = self.session_parents.remove(id).unwrap_or_default();
                self.release_session(id);
                if let Some(t) = self.attached.remove(id) {
                    self.send(
                        &parent,
                        "Target.detachedFromTarget",
                        json!({"sessionId":id,"targetId":t}),
                    )
                }
            }
            "Target.createTarget" => {
                let url = if s("url").is_empty() {
                    "about:blank"
                } else {
                    s("url")
                };
                let id = self.b.create(url, s("browserContextId"))?;
                if self.discover {
                    self.root("Target.targetCreated", json!({"targetInfo":self.info(&id)}))
                }
                if self.auto {
                    self.attach(&id, true);
                }
                return Ok(json!({"targetId":id}));
            }
            "Page.handleJavaScriptDialog" => {
                let id = self.b.current.clone();
                let accepted = p["accept"].as_bool().context("Missing accept value")?;
                let session = self.close_prompt.remove(&id).context("No pending dialog")?;
                self.send(
                    &session,
                    "Page.javascriptDialogClosed",
                    json!({"frameId":id,"result":accepted,"userInput":""}),
                );
                let page = self.b.tab_mut()?.live()?;
                let frame = page.current_frame();
                if accepted {
                    let _ = page.input_in(frame, |cx| {
                        catpaw_web::frames::unload(cx);
                        Ok(())
                    });
                    self.close_after_reply = Some(id);
                } else if let Some(state) = page.frame_state(frame) {
                    catpaw_web::frames::cancel_unload(state);
                }
                return Ok(json!({}));
            }
            "Target.closeTarget" | "Page.close" => {
                let id = p["targetId"].as_str().unwrap_or(&self.b.current).to_owned();
                if m == "Page.close" && self.enabled.contains(&format!("{}:page", self.sid)) {
                    if self.close_prompt.contains_key(&id) {
                        return Ok(json!({}));
                    }
                    let url = self.target_url()?;
                    let page = self.b.tab_mut()?.live()?;
                    let frame = page.current_frame();
                    if page.input_in(frame, |cx| Ok(catpaw_web::frames::request_unload(cx)))? {
                        self.close_prompt.insert(id.clone(), self.sid.clone());
                        self.event("Page.javascriptDialogOpening",json!({"frameId":id,"url":url.as_str(),"type":"beforeunload","message":"","defaultPrompt":"","hasBrowserHandler":true}));
                        return Ok(json!({}));
                    }
                    let _ = page.input_in(frame, |cx| {
                        catpaw_web::frames::unload(cx);
                        Ok(())
                    });
                }
                self.close(&id)?;
                return Ok(json!({"success":true}));
            }
            "Target.activateTarget" => self.b.switch(s("targetId"))?,
            "Page.getFrameTree" | "Page.getResourceTree" => {
                let top = self.frame()?;
                let children = self.children()?;
                return Ok(json!({"frameTree":frame_tree(&top,&children)}));
            }
            "Page.stopLoading" => {
                let page = self.b.tab_mut()?.live()?;
                page.input_in(page.current_frame(), |cx| {
                    catpaw_web::net::stop(cx);
                    Ok(())
                })?;
            }
            "Page.navigate" => {
                let url = s("url");
                ensure!(
                    url::Url::parse(url).is_ok(),
                    "Cannot navigate to invalid URL"
                );
                if !s("frameId").is_empty() && s("frameId") != self.b.current {
                    return self.navigate_child(s("frameId"), url);
                }
                if matches!(
                    url,
                    "crowser://crash" | "crowser://crash/" | "chrome://crash" | "chrome://crash/"
                ) {
                    // Internal debug URLs are accepted only from a controller.
                    // Page-authored URLs never enter this path.
                    return self.crash_page();
                }
                let old = self.b.config.headers.clone();
                if !s("referrer").is_empty() {
                    self.b
                        .config
                        .headers
                        .insert("Referer".into(), s("referrer").into());
                }
                let answer = self.navigate(url, None);
                self.b.config.headers = old;
                return answer;
            }
            "Page.getNavigationHistory" => return Ok(self.b.navigation_history()),
            "Page.navigateToHistoryEntry" => {
                let index = p["entryId"]
                    .as_u64()
                    .context("entryId required")?
                    .checked_sub(1)
                    .context("invalid entryId")? as usize;
                let history = self.b.navigation_history();
                let url = history["entries"][index]["url"]
                    .as_str()
                    .context("entry out of range")?;
                if history["currentIndex"].as_u64() != Some(index as u64) {
                    if self.b.in_document(index) {
                        self.b.move_to(index)?;
                        self.event("Page.navigatedWithinDocument",json!({"frameId":self.b.current,"url":url,"navigationType":"historyApi"}));
                        self.lifecycle(
                            self.loaders
                                .get(&self.b.current)
                                .cloned()
                                .unwrap_or_default()
                                .as_str(),
                            "networkIdle",
                        );
                        return Ok(json!({}));
                    }
                    let (frame, loader) = self.started(url)?;
                    let result = self.b.move_to(index).map(|_| ());
                    return self.finished(frame, loader, result);
                }
            }
            "Fetch.continueWithAuth" => return self.answer_challenge(p),
            "Fetch.enable" => {
                let key = format!("{}:Fetch.auth", self.sid);
                if p["handleAuthRequests"] == true {
                    self.enabled.insert(key);
                } else {
                    self.enabled.remove(&key);
                }
                self.intercepts
                    .insert(self.sid.clone(), p["patterns"].clone());
                self.fetch_config(Some(&p["patterns"]))?;
            }
            "Fetch.disable" => {
                self.enabled.remove(&format!("{}:Fetch.auth", self.sid));
                self.cancel_challenges()?;
                self.intercepts.remove(&self.sid);
                self.fetch_config(None)?;
            }
            "Fetch.failRequest" | "Fetch.continueRequest" | "Fetch.fulfillRequest" => {
                return self.fetch_resume(m, p);
            }
            "Page.reload" => {
                let url = self.b.tab()?.url.to_string();
                let (id, loader) = self.started(&url)?;
                let result = self.b.travel(0);
                return self.finished(id, loader, result);
            }
            "Page.setDocumentContent" => {
                let url = self.b.tab()?.url.to_string();
                return self.navigate(&url, Some(s("html").into()));
            }
            "Page.setLifecycleEventsEnabled" => {
                let key = format!("{}:lifecycle", self.sid);
                if p["enabled"] == true {
                    self.enabled.insert(key);
                    let id = self
                        .loaders
                        .get(&self.b.current)
                        .cloned()
                        .unwrap_or_else(|| self.b.current.clone());
                    for name in ["init", "DOMContentLoaded", "load", "networkIdle"] {
                        self.lifecycle(&id, name)
                    }
                } else {
                    self.enabled.remove(&key);
                }
            }
            "Page.createIsolatedWorld" => {
                let name = s("worldName");
                let names = self.worlds.entry(self.sid.clone()).or_default();
                let index = if let Some(i) = names.iter().position(|n| n == name) {
                    i + 2
                } else {
                    names.push(name.into());
                    let id = names.len() + 1;
                    self.context(name, id)?;
                    id
                };
                if let Some(frame) = self.children()?.iter().find(|v| v["id"] == s("frameId")) {
                    let id = self.child_context(frame, name, index);
                    return Ok(json!({"executionContextId":id}));
                }
                return Ok(json!({"executionContextId":index}));
            }
            "Page.addScriptToEvaluateOnNewDocument" => {
                let id = self.b.id("preload-");
                let group = self.b.group();
                let src = s("source");
                if p["runImmediately"] == true {
                    let _ = self.b.tab_mut()?.live()?.eval(src);
                }
                if let Some(ctx) = self.b.contexts.get_mut(&group) {
                    ctx.init.push(src.into())
                }
                self.scripts.insert(id.clone(), (group, src.into()));
                return Ok(json!({"identifier":id}));
            }
            "Page.removeScriptToEvaluateOnNewDocument" => {
                if let Some((g, src)) = self.scripts.remove(s("identifier"))
                    && let Some(c) = self.b.contexts.get_mut(&g)
                {
                    c.init.retain(|s| s != &src)
                }
            }
            "HeapProfiler.collectGarbage" => {
                self.b.tab()?;
                collect_quiescent_heap();
            }
            _ if m.starts_with("Runtime.") => {
                let id = p["executionContextId"]
                    .as_u64()
                    .or(p["contextId"].as_u64())
                    .map(|v| (v / 1000) as u32)
                    .or_else(|| self.object_frames.get(s("objectId")).copied())
                    .or_else(|| self.object_frames.get(s("promiseObjectId")).copied())
                    .or(p["uniqueContextId"]
                        .as_str()
                        .map(|id| self.unique_frame(id))
                        .transpose()?)
                    .unwrap_or_default();
                let world = self.request_world(p)?;
                if id != 0 {
                    self.switch_frame(id)?
                }
                self.active_world = world;
                let answer = self.runtime(m, p);
                self.active_world = 0;
                if id != 0 {
                    let root = self.b.root_frame();
                    self.b.tab_mut()?.live()?.select_inspector_frame(root)?;
                }
                return answer;
            }
            _ if m.starts_with("DOM.") || m == "Accessibility.queryAXTree" => {
                return self.handle_dom(m, p);
            }
            _ => return self.page_command(m, p),
        }
        Ok(json!({}))
    }
    fn interested(&self, features: &[&str]) -> Vec<String> {
        let mut sessions: Vec<_> = self
            .attached
            .iter()
            .filter_map(|(sid, target)| (target == &self.b.current).then_some(sid.clone()))
            .collect();
        sessions.push(String::new());
        sessions.retain(|sid| {
            features
                .iter()
                .any(|name| self.enabled.contains(&format!("{sid}:{name}")))
        });
        sessions
    }
    fn chooser_events(&mut self) {
        let Some((multiple, backend)) = self.b.tab_mut().ok().and_then(|tab| {
            let page = tab.live().ok()?;
            let node = page.state().file_request.take()?;
            let d = page.dom();
            let id = d.traverse(d.document()).position(|n| n == node)? + 1;
            Some((d.attr(node, "multiple").is_some(), id))
        }) else {
            return;
        };
        for sid in self.interested(&["chooserIntercept", "chooserObserver"]) {
            self.send(
                &sid,
                "Page.fileChooserOpened",
                json!({
                    "frameId":self.b.current,"backendNodeId":backend,
                    "mode":if multiple{"selectMultiple"}else{"selectSingle"}
                }),
            );
        }
    }
    fn handle(&mut self, v: V) -> Vec<V> {
        let method = v["method"].as_str().unwrap_or("");
        // The browser actor is shared by independent sessions. Do not let
        // disabling scripts or setting HTTP headers in one target change
        // the defaults for a new page, including during early returns.
        if method.starts_with("Target.") || method == "Browser.getVersion" {
            return self.handle_command(v);
        }
        let sid = v["sessionId"].as_str().unwrap_or("");
        let target = self
            .session_page(sid)
            .or_else(|| sid.is_empty().then_some(&self.b.current))
            .cloned();
        let Some(target) =
            target.filter(|id| self.b.tabs.contains_key(id) || self.b.popups.contains_key(id))
        else {
            return self.handle_command(v);
        };
        if matches!(
            method,
            "Emulation.setDeviceMetricsOverride"
                | "Emulation.clearDeviceMetricsOverride"
                | "Emulation.setEmulatedMedia"
                | "Emulation.setScriptExecutionDisabled"
                | "Emulation.setDefaultBackgroundColorOverride"
                | "Network.setExtraHTTPHeaders"
                | "Browser.setWindowBounds"
        ) {
            self.b
                .overrides
                .entry(target.clone())
                .or_insert_with(|| crate::browser::Overrides::for_job(&self.b.config));
        }
        let Some(mut settings) = self.b.overrides.remove(&target) else {
            return self.handle_command(v);
        };
        settings.swap(&mut self.b.config);
        let events = self.handle_command(v);
        settings.swap(&mut self.b.config);
        if self.b.tabs.contains_key(&target) || self.b.popups.contains_key(&target) {
            self.b.overrides.insert(target, settings);
        }
        events
    }

    fn handle_command(&mut self, v: V) -> Vec<V> {
        self.sid = v["sessionId"].as_str().unwrap_or("").to_owned();
        let m = v["method"].as_str().unwrap_or("");
        if self.trace {
            eprintln!("cdp {} {m}", self.sid)
        }
        if !v["id"].is_number() {
            return vec![json!({"id":null,"error":{"code":-32600,"message":"Missing command id"}})];
        }
        if !self.sid.is_empty()
            && self.session_page(&self.sid).is_none()
            && !self.browser_sessions.contains(&self.sid)
        {
            return vec![
                json!({"id":v["id"],"sessionId":self.sid,"error":{"code":-32001,"message":"Session with given id not found."}}),
            ];
        }
        let mut response = json!({"id":v["id"]});
        if !self.sid.is_empty() {
            response["sessionId"] = self.sid.clone().into()
        }
        if m == "Page.navigate"
            && v["params"]["frameId"]
                .as_str()
                .is_none_or(|frame| frame == self.b.current)
            && self.intercept(&v).unwrap_or(false)
        {
            return std::mem::take(&mut self.events);
        }
        let tracked = !self.workers.sessions.contains_key(&self.sid)
            && (m.starts_with("Input.")
                || matches!(m, "Runtime.evaluate" | "Runtime.callFunctionOn"));
        let before = if tracked {
            if let Some(id) = self.attached.get(&self.sid) {
                let _ = self.b.switch(id);
            }
            self.b.tab_mut().ok().and_then(|t| t.live().ok()).map(|p| {
                (
                    p.url(),
                    p.state().epoch,
                    p.dom().version(),
                    p.dom().child_elements(p.dom().document()).next(),
                )
            })
        } else {
            None
        };
        if tracked
            && v["params"]["userGesture"] == true
            && let Ok(tab) = self.b.tab_mut()
            && let Ok(page) = tab.live()
        {
            page.state().note_user_activation();
        }
        let began = self.timestamp();
        // Page loads create a new realm. Install the target's active
        // bindings before document-start hooks and author scripts.
        self.b.config.inspector_bindings.clear();
        if matches!(
            m,
            "Page.navigate" | "Page.reload" | "Page.navigateToHistoryEntry"
        ) {
            self.b.config.inspector_bindings.extend(
                self.bindings
                    .iter()
                    .filter(|((session, _), id)| session == &self.sid && **id == 1)
                    .map(|((_, name), _)| name.clone()),
            );
        }
        let target = self
            .attached
            .get(&self.sid)
            .unwrap_or(&self.b.current)
            .clone();
        self.b.config.track_scripts = self.track_code_on(&target);
        self.b.config.ignore_source_policy = self
            .enabled
            .contains(&format!("{}:ignoreSourcePolicy", self.sid));
        if !self.intercepts.is_empty() && (m.starts_with("Fetch.") || m.starts_with("Page.")) {
            self.prepare_routes(&target);
        }
        self.b.config.navigation_cancel = self.interrupt.clone();
        let recovering = self.b.crashed.contains(&target);
        let command_result = self.command(m, &v["params"]);
        if recovering
            && matches!(m, "Page.reload" | "Page.navigate")
            && !self.b.crashed.contains(&target)
        {
            self.event("Inspector.targetReloadedAfterCrash", json!({}));
        }
        self.b.config.navigation_cancel = None;
        self.b.config.routes.clear();
        self.b.config.ignore_source_policy = false;
        self.b.config.inspector_bindings.clear();
        match command_result {
            Ok(data) => {
                if self.trace && !data["exceptionDetails"].is_null() {
                    eprintln!("cdp exception: {}", data["exceptionDetails"]["text"])
                }
                response["result"] = data
            }
            Err(e) => {
                if self.trace {
                    eprintln!("cdp error: {e}")
                }
                response["error"] = if e.to_string().starts_with("unknown method") {
                    json!({"code":-32601,"message":format!("'{m}' wasn't found")})
                } else {
                    json!({"code":-32000,"message":e.to_string()})
                }
            }
        }
        if let Some((url, epoch, version, root)) = before {
            self.observe(url, epoch, version, root);
            let _ = self.sync_children();
        } else if matches!(m, "Page.navigate" | "Page.reload") {
            self.console()
        }
        if tracked
            || matches!(
                m,
                "Page.navigate" | "Page.reload" | "Page.setDocumentContent"
            )
        {
            let _ = self.sync_popups();
            self.publish_coverage();
        }
        if tracked {
            self.chooser_events();
            self.deliver_downloads();
        }
        let end = self.timestamp();
        let mut frame_loaded = false;
        if let Some(trace) = &mut self.tracing {
            trace.record("toplevel", m, began, end, json!({}));
            if m == "Page.navigate" {
                trace.record(
                    "blink.user_timing",
                    "navigationStart",
                    began,
                    began,
                    json!({"url":v["params"]["url"]}),
                );
            }
            for event in &self.events {
                let data = &event["params"];
                let name = match event["method"].as_str() {
                    Some("Network.requestWillBeSent") => "ResourceSendRequest",
                    Some("Network.responseReceived") => "ResourceReceiveResponse",
                    Some("Network.loadingFinished") | Some("Network.loadingFailed") => {
                        "ResourceFinish"
                    }
                    Some("Page.domContentEventFired") => "MarkDOMContent",
                    Some("Page.loadEventFired") => {
                        frame_loaded = true;
                        "MarkLoad"
                    }
                    _ => continue,
                };
                let at = data["timestamp"].as_f64().unwrap_or(end);
                let details = json!({"requestId":data["requestId"],"frame":data["frameId"],
                    "url":data["request"]["url"].as_str().or(data["response"]["url"].as_str()),
                    "encodedDataLength":data["encodedDataLength"],"didFail":event["method"]=="Network.loadingFailed"});
                trace.record("devtools.timeline", name, at, at, details);
            }
        }
        if frame_loaded {
            self.trace_frame();
        }
        if m == "Page.navigate" || m.starts_with("Input.") || tracked {
            self.cast_frames()
        }
        if tracked || m.starts_with("Fetch.") {
            self.resource_events(self.take_network());
        }
        if !self.intercepts.is_empty() && self.b.tab().is_ok() {
            self.fetch_events();
        }
        self.sync_workers();
        if let Some(mut deferred) = self.deferred.take() {
            response
                .as_object_mut()
                .expect("command response")
                .remove("result");
            deferred.command = response;
            self.evaluations.push(deferred);
        } else {
            self.events.push(response);
        }
        // A session must receive the confirmation response before its
        // target is detached, even when both happen in the same turn.
        if let Some(id) = self.close_after_reply.take() {
            let _ = self.close(&id);
        }
        std::mem::take(&mut self.events)
    }
}
/// Called only on the owning controller thread between script invocations.
fn collect_quiescent_heap() {
    catpaw_paint::clear_caches();
    crate::capture::clear_caches();
    boa_engine::gc::collect_after_discard();
    #[cfg(target_os = "linux")]
    mimalloc::collect(true);
}

pub fn serve(state: &State, request: &Request, ws: WebSocket<TcpStream>) -> Result<()> {
    let Some(id) = request
        .path
        .strip_prefix("/devtools/page/")
        .filter(|id| id.starts_with("page-"))
    else {
        return hub::serve(state, &request.path, ws);
    };
    let target = state
        .cdp_targets
        .get(id)
        .context("not_found: unknown target")?;
    target.serve(ws, state.opts.timeout)
}

impl Connection {
    fn page_command(&mut self, m: &str, p: &V) -> Result<V> {
        let s = |k: &str| p[k].as_str().unwrap_or_default();
        let mut j = self.b.config.clone();
        match m {
            "CSS.startRuleUsageTracking"
            | "CSS.stopRuleUsageTracking"
            | "CSS.takeCoverageDelta"
            | "CSS.getStyleSheetText" => return self.coverage_command(m, p),
            _ if m.starts_with("Debugger.") || m.starts_with("Profiler.") => {
                return self.coverage_command(m, p);
            }
            "Browser.setDownloadBehavior" => self.set_download_behavior(p)?,
            "Tracing.start" => {
                ensure!(self.tracing.is_none(), "Tracing is already active");
                self.tracing = Some(Trace::new(p, self.sid.clone()));
            }
            "Tracing.end" => self.finish_trace()?,
            "Page.startScreencast" => {
                self.screencast.insert(self.sid.clone(), p.clone());
                self.cast_frames();
            }
            "Page.stopScreencast" => {
                self.screencast.remove(&self.sid);
            }
            "Page.screencastFrameAck" => {}
            "Network.emulateNetworkConditions"
            | "Network.overrideNetworkState"
            | "Network.emulateNetworkConditionsByRule" => {
                let target = self.b.current.clone();
                let rules = m == "Network.emulateNetworkConditionsByRule";
                let mut ids = vec![];
                let offline = if rules {
                    let entries = p["matchedNetworkConditions"]
                        .as_array()
                        .context("missing network conditions")?;
                    ensure!(
                        entries.len() <= 1
                            && entries.iter().all(|e| e["urlPattern"].as_str() == Some("")),
                        "only a global network condition is supported"
                    );
                    if entries.is_empty() {
                        false
                    } else {
                        ids.push(format!("offline-{target}"));
                        entries[0]["offline"] == true
                    }
                } else {
                    p["offline"] == true
                };
                let device = self
                    .b
                    .devices
                    .entry(target.clone())
                    .or_insert_with(|| json!({}));
                if m != "Network.overrideNetworkState" {
                    device["networkOffline"] = offline.into();
                    if offline {
                        self.offline.insert(target);
                    } else {
                        self.offline.remove(&target);
                    }
                    if let Some(log) = self.b.tab()?.options.net.inspection.as_ref() {
                        log.set_offline(offline);
                    }
                }
                if rules {
                    return Ok(json!({"ruleIds":ids}));
                }
                self.b
                    .devices
                    .entry(self.b.current.clone())
                    .or_insert_with(|| json!({}))["online"] = (!offline).into();
                self.apply_device()?;
            }
            "Page.captureScreenshot" => {
                j.kind = "screenshot".into();
                j.format = s("format").to_owned();
                j.quality = p["quality"].as_u64().unwrap_or(80).clamp(1, 100) as u8;
                if p["clip"].is_object() {
                    j.clip = Some(serde_json::from_value::<Clip>(p["clip"].clone())?);
                    j.scale *= p["clip"]["scale"].as_f64().unwrap_or(1.) as f32;
                } else {
                    j.full_page = p["captureBeyondViewport"] == true
                }
                j.url = self.b.tab()?.url.to_string();
                j.validate()?;
                return Ok(json!({"data":STANDARD.encode(self.b.tab()?.snapshot(&j)?.bytes)}));
            }
            "Page.printToPDF" => {
                j.landscape = p["landscape"] == true;
                j.print_background = p["printBackground"] == true;
                j.header_footer = p["displayHeaderFooter"] == true;
                j.outline = p["generateDocumentOutline"] == true;
                j.page_ranges = s("pageRanges").into();
                if let (Some(w), Some(h)) = (p["paperWidth"].as_f64(), p["paperHeight"].as_f64()) {
                    j.paper = format!("{w}inx{h}in")
                }
                let data = STANDARD.encode(crate::pdf::print(self.b.tab()?, &j)?);
                if s("transferMode") == "ReturnAsStream" {
                    let id = self.b.id("pdf-");
                    self.responses.insert(id.clone(), data);
                    return Ok(json!({"stream":id,"data":""}));
                }
                return Ok(json!({"data":data}));
            }
            "IO.read" => {
                let v = self.responses.get(s("handle")).context("unknown stream")?;
                return Ok(json!({"base64Encoded":true,"data":v,"eof":true}));
            }
            "IO.close" => {
                self.responses.remove(s("handle"));
            }
            "Page.getLayoutMetrics" => {
                let dims=self.b.tab_mut()?.eval("[document.documentElement.scrollWidth,document.documentElement.scrollHeight,window.scrollX,window.scrollY]")?;
                let w = dims[0].as_u64().unwrap_or_default().max(j.width as u64);
                let h = dims[1].as_u64().unwrap_or_default().max(j.height as u64);
                let layout = json!({"pageX":dims[2],"pageY":dims[3],"clientWidth":j.width,"clientHeight":j.height});
                let visual = json!({"offsetX":0,"offsetY":0,"pageX":dims[2],"pageY":dims[3],"clientWidth":j.width,"clientHeight":j.height,"scale":1,"zoom":1});
                let size = json!({"x":0,"y":0,"width":w,"height":h});
                return Ok(
                    json!({"layoutViewport":layout,"visualViewport":visual,"contentSize":size,"cssLayoutViewport":layout,"cssVisualViewport":visual,"cssContentSize":size}),
                );
            }
            "Emulation.setDeviceMetricsOverride" | "Emulation.clearDeviceMetricsOverride" => {
                j.width = p["width"].as_u64().unwrap_or(1280).clamp(1, 8192) as u32;
                j.height = p["height"].as_u64().unwrap_or(720).clamp(1, 8192) as u32;
                j.scale = p["deviceScaleFactor"]
                    .as_f64()
                    .filter(|n| *n > 0.)
                    .unwrap_or(1.)
                    .clamp(0.1, 8.) as f32;
                j.url = self.b.tab()?.url.to_string();
                j.validate()?;
                if !self.b.popups.contains_key(&self.b.current) {
                    self.b.config.width = j.width;
                    self.b.config.height = j.height;
                    self.b.config.scale = j.scale;
                }
                let overrides = self
                    .b
                    .devices
                    .entry(self.b.current.clone())
                    .or_insert_with(|| json!({}));
                overrides["width"] = j.width.into();
                overrides["height"] = j.height.into();
                overrides["scale"] = j.scale.into();
                overrides["screenWidth"] = p["screenWidth"].clone();
                overrides["screenHeight"] = p["screenHeight"].clone();
                self.apply_device()?;
            }
            "Emulation.setGeolocationOverride" | "Emulation.clearGeolocationOverride" => {
                let coords = if m == "Emulation.clearGeolocationOverride"
                    || (p["latitude"].is_null() && p["longitude"].is_null())
                {
                    None
                } else {
                    let lat = p["latitude"].as_f64().context("invalid latitude")?;
                    let lon = p["longitude"].as_f64().context("invalid longitude")?;
                    let accuracy = if p["accuracy"].is_null() {
                        0.
                    } else {
                        p["accuracy"].as_f64().context("invalid accuracy")?
                    };
                    ensure!(
                        (-90.0..=90.).contains(&lat)
                            && (-180.0..=180.).contains(&lon)
                            && accuracy >= 0.,
                        "invalid coordinates"
                    );
                    Some([lat, lon, accuracy])
                };
                self.b
                    .tab()?
                    .options
                    .page
                    .permissions
                    .as_ref()
                    .context("no emulation state")?
                    .set_position(coords);
                self.b
                    .tab_mut()?
                    .live()?
                    .position_changed()
                    .map_err(crate::page::script_error)?;
            }
            "Emulation.setEmulatedMedia" => {
                self.b.config.print_media = s("media") == "print";
                for f in p["features"].as_array().into_iter().flatten() {
                    if f["name"] == "prefers-reduced-motion" {
                        self.b.config.reduced_motion = f["value"] == "reduce"
                    }
                    if f["name"] == "prefers-color-scheme" {
                        self.b.config.dark = f["value"] == "dark"
                    }
                }
                self.apply_device()?;
            }
            "Emulation.setTouchEmulationEnabled" => {
                let touches = if p["enabled"] == true {
                    p["maxTouchPoints"].as_u64().unwrap_or(1)
                } else {
                    0
                };
                self.b
                    .devices
                    .entry(self.b.current.clone())
                    .or_insert_with(|| json!({}))["touches"] = touches.into();
                self.apply_device()?;
            }
            "Page.setBypassCSP" => {
                let name = format!("{}:ignoreSourcePolicy", self.sid);
                if p["enabled"] == true {
                    self.enabled.insert(name);
                } else {
                    self.enabled.remove(&name);
                }
            }
            "Emulation.setScriptExecutionDisabled" => self.b.config.javascript = p["value"] != true,
            "Emulation.setDefaultBackgroundColorOverride" => {
                self.b.config.transparent = p["color"]["a"].as_f64() == Some(0.)
            }
            "Network.setUserAgentOverride" | "Emulation.setUserAgentOverride" => {
                let device = self
                    .b
                    .devices
                    .entry(self.b.current.clone())
                    .or_insert_with(|| json!({}));
                device["userAgent"] = if s("userAgent").is_empty() {
                    self.b.config.user_agent.clone().into()
                } else {
                    p["userAgent"].clone()
                };
                if !s("acceptLanguage").is_empty() {
                    device["acceptLanguage"] = p["acceptLanguage"].clone();
                }
                self.apply_device()?;
            }
            "Emulation.setLocaleOverride" | "Emulation.setTimezoneOverride" => {
                let zone = m == "Emulation.setTimezoneOverride";
                let key = if zone { "timezoneId" } else { "locale" };
                let value = p[key].as_str().filter(|s| !s.is_empty());
                let page = self.b.tab_mut()?.live()?;
                if zone {
                    page.set_time_zone(value)
                } else {
                    page.set_locale(value)
                }
                .map_err(crate::page::script_error)?;
                self.b
                    .devices
                    .entry(self.b.current.clone())
                    .or_insert_with(|| json!({}))[key] = json!(value);
                self.apply_device()?;
            }
            "Network.setExtraHTTPHeaders" => {
                self.b.config.headers = serde_json::from_value(p["headers"].clone())?
            }
            "Network.enable" => {
                if self.enabled.insert(format!("{}:network", self.sid)) {
                    self.take_network();
                }
            }
            "Network.disable" => {
                self.enabled.remove(&format!("{}:network", self.sid));
                self.resources.release(&self.sid);
                self.take_network();
            }
            "Network.getResponseBody" | "Network.getRequestPostData" => {
                let id = s("requestId");
                if m == "Network.getResponseBody"
                    && let Some(body) = self.responses.get(id)
                {
                    return Ok(json!({"body":body,"base64Encoded":false}));
                }
                return self
                    .resources
                    .read(&self.sid, id, m == "Network.getRequestPostData");
            }
            "Network.getAllCookies"
            | "Storage.getCookies"
            | "Network.getCookies"
            | "Network.setCookies"
            | "Storage.setCookies"
            | "Network.setCookie"
            | "Network.deleteCookies"
            | "Network.clearBrowserCookies"
            | "Storage.clearCookies" => {
                return self.cookie_command(m, p);
            }
            "Input.insertText" => {
                let frame = self.keyboard_scope();
                let page = self.b.tab_mut()?.live()?;
                page.input_in(frame, |cx| input::insert_text(cx, s("text")))?;
            }
            "Input.dispatchKeyEvent" => {
                let frame = self.keyboard_scope();
                let page = self.b.tab_mut()?.live()?;
                page.input_in(frame, |cx| {
                    input::dispatch_key(
                        cx,
                        s("type"),
                        s("key"),
                        s("text"),
                        s("code"),
                        p["modifiers"].as_u64().unwrap_or_default() as u32,
                    )
                })?;
            }
            "Input.dispatchTouchEvent" => self.touch_input(p)?,
            "Input.setInterceptDrags" => {
                let key = format!("{}:dragIntercept", self.sid);
                if p["enabled"].as_bool().context("enabled must be boolean")? {
                    self.enabled.insert(key);
                } else {
                    self.enabled.remove(&key);
                }
            }
            "Input.dispatchDragEvent" | "Input.cancelDragging" => {
                let action = if m == "Input.cancelDragging" {
                    "dragCancel"
                } else {
                    s("type")
                };
                ensure!(
                    matches!(action, "dragCancel" | "dragEnter" | "dragOver" | "drop"),
                    "Invalid drag event type"
                );
                let (x, y) = if action == "dragCancel" {
                    self.mouse
                } else {
                    (
                        p["x"].as_f64().context("x required")? as f32,
                        p["y"].as_f64().context("y required")? as f32,
                    )
                };
                let data = if action == "dragCancel" {
                    None
                } else {
                    let data = &p["data"];
                    ensure!(
                        data["files"].as_array().is_none_or(Vec::is_empty),
                        "Only text drag items are supported"
                    );
                    let items = data["items"]
                        .as_array()
                        .context("drag items required")?
                        .iter()
                        .map(|item| {
                            let kind = item["mimeType"]
                                .as_str()
                                .context("missing drag type")?
                                .to_ascii_lowercase();
                            let value = item["data"]
                                .as_str()
                                .context("missing drag data")?
                                .to_owned();
                            Ok((kind, value))
                        })
                        .collect::<Result<Vec<_>>>()?;
                    Some(input::DragData {
                        items,
                        mask: data["dragOperationsMask"].as_u64().unwrap_or(19) as u32,
                    })
                };
                let page = self.b.tab_mut()?.live()?;
                page.input_in(page.current_frame(), |cx| {
                    input::dispatch_drag(cx, x, y, action, data);
                    Ok(())
                })?;
            }
            "Input.dispatchMouseEvent" => {
                ensure!(
                    matches!(
                        s("button"),
                        "" | "none" | "left" | "right" | "middle" | "back" | "forward"
                    ),
                    "Invalid mouse button"
                );
                let pos = (
                    p["x"].as_f64().unwrap_or_default() as f32,
                    p["y"].as_f64().unwrap_or_default() as f32,
                );
                self.mouse = pos;
                let (frame, x, y) = self.point_frame(pos.0, pos.1)?;
                let pos = (x, y);
                if s("type") == "mousePressed" {
                    self.focus_scope(frame);
                }
                let intercept = self
                    .enabled
                    .contains(&format!("{}:dragIntercept", self.sid));
                let page = self.b.tab_mut()?.live()?;
                match s("type") {
                    "mousePressed" | "mouseReleased" => {
                        let modifiers = p["modifiers"].as_i64().unwrap_or_default();
                        let opts = input::ClickOptions {
                            button: match s("button") {
                                "right" => 2,
                                "middle" => 1,
                                _ => 0,
                            },
                            count: p["clickCount"].as_u64().unwrap_or(1).clamp(1, 255) as u8,
                            shift: modifiers & 8 != 0,
                            alt: modifiers & 1 != 0,
                            ctrl: modifiers & 2 != 0,
                            meta: modifiers & 4 != 0,
                        };
                        page.input_in(frame, |cx| {
                            let button = (!matches!(s("button"), "" | "none")).then_some(opts);
                            input::mouse_button(
                                cx,
                                pos.0,
                                pos.1,
                                s("type") == "mousePressed",
                                button,
                            );
                            Ok(())
                        })?;
                    }
                    "mouseMoved" => {
                        let buttons = p["buttons"]
                            .as_u64()
                            .unwrap_or_else(|| u64::from(s("button") == "left"))
                            as u16;
                        let start = page.input_in(frame, |cx| {
                            Ok(input::mouse_move(cx, pos.0, pos.1, buttons, intercept))
                        })?;
                        if let Some(data) = start {
                            let items = data
                                .items
                                .into_iter()
                                .map(|(mime, value)| json!({"mimeType":mime,"data":value}))
                                .collect::<Vec<_>>();
                            self.event(
                                "Input.dragIntercepted",
                                json!({"data":{"items":items,"dragOperationsMask":data.mask}}),
                            );
                        }
                    }
                    "mouseWheel" => {
                        page.input_in(frame, |cx| {
                            agent::scroll_by(
                                cx,
                                p["deltaX"].as_f64().unwrap_or_default() as _,
                                p["deltaY"].as_f64().unwrap_or_default() as _,
                            );
                            Ok(())
                        })?;
                    }
                    _ => {}
                }
            }
            "DOM.disable" => {
                self.whitespace.remove(&self.sid);
                self.enabled.remove(&format!("{}:DOM.enable", self.sid));
                self.dom_views.retain(|(owner, _), _| owner != &self.sid);
            }
            "DOM.enable" => {
                self.enabled.insert(format!("{}:DOM.enable", self.sid));
                if s("includeWhitespace") == "all" {
                    self.whitespace.insert(self.sid.clone());
                }
            }
            "DOM.performSearch" | "DOM.getSearchResults" | "DOM.discardSearchResults" => {
                return self.search_nodes(m, p);
            }
            "DOM.getFrameOwner" => return self.owner_node(s("frameId")),
            "DOM.setFileInputFiles" => self.set_file_input_files(p)?,
            "DOM.getAttributes" => {
                let id = self.node_id(p)?;
                return Ok(json!({"attributes":self.node_json(id,0)?["attributes"]}));
            }
            "DOM.setAttributeValue"
            | "DOM.removeAttribute"
            | "DOM.setOuterHTML"
            | "DOM.setNodeValue"
            | "DOM.removeNode" => {
                let id = self.node_id(p)?;
                let obj = self.node_expr(id)?;
                let old = if m == "DOM.setNodeValue" {
                    self.node_json(id, 0)?["nodeValue"]
                        .as_str()
                        .map(str::to_owned)
                } else {
                    None
                };
                let op = match m {
                    "DOM.setAttributeValue" => format!(
                        "{obj}.setAttribute({},{})",
                        quote(s("name")),
                        quote(s("value"))
                    ),
                    "DOM.removeAttribute" => format!("{obj}.removeAttribute({})", quote(s("name"))),
                    "DOM.setOuterHTML" => format!("{obj}.outerHTML={}", quote(s("outerHTML"))),
                    "DOM.setNodeValue" => format!("{obj}.nodeValue={}", quote(s("value"))),
                    _ => format!("{obj}.remove()"),
                };
                self.b.tab_mut()?.eval(&op)?;
                if let Some(text) = old {
                    self.character_change(id, &text)?;
                }
            }
            "DOM.getDocument" => return self.send_document(p["depth"].as_i64().unwrap_or(1)),
            "DOM.requestChildNodes" => {
                let id = self.node_id(p)?;
                let depth = p["depth"].as_i64().unwrap_or(1);
                ensure!(depth > 0 || depth == -1, "Invalid depth");
                self.expand_dom(id, depth)?;
            }
            "DOM.describeNode" | "DOM.requestNode" => {
                ensure!(
                    p["nodeId"].is_number()
                        || p["backendNodeId"].is_number()
                        || p["objectId"].is_string(),
                    "Missing nodeId, backendNodeId or objectId"
                );
                let n = self.node_id(p)?;
                return Ok(if m == "DOM.requestNode" {
                    self.publish_node(n)?;
                    json!({"nodeId":n})
                } else {
                    json!({"node":self.node_json(n,p["depth"].as_i64().unwrap_or(0))?})
                });
            }
            "DOM.querySelector" | "DOM.querySelectorAll" => {
                let root = self.node_id(p)?;
                let hits = self.b.tab()?.with_frame_dom(|d| {
                    let nodes = d.traverse(d.document()).collect::<Vec<_>>();
                    let Some(n) = nodes.get(root.saturating_sub(1)) else {
                        return vec![];
                    };
                    let matches = crate::read::all(d, *n, s("selector"))
                        .into_iter()
                        .collect::<HashSet<_>>();
                    nodes
                        .iter()
                        .enumerate()
                        .filter(|(_, n)| matches.contains(n))
                        .map(|(i, _)| i + 1)
                        .collect::<Vec<_>>()
                });
                return Ok(if m == "DOM.querySelector" {
                    json!({"nodeId":hits.first().copied().unwrap_or_default()})
                } else {
                    json!({"nodeIds":hits})
                });
            }
            "DOM.resolveNode"
            | "DOM.getOuterHTML"
            | "DOM.getBoxModel"
            | "DOM.getContentQuads"
            | "DOM.focus"
            | "DOM.scrollIntoViewIfNeeded" => {
                let n = self.node_id(p)?;
                let expr = self.node_expr(n)?;
                if m == "DOM.resolveNode" {
                    let r = self.remote(&expr, false, false)?;
                    return Ok(json!({"object":r["result"]}));
                }
                if m == "DOM.getOuterHTML" {
                    return Ok(
                        json!({"outerHTML":self.b.tab_mut()?.eval(&format!("{expr}.outerHTML"))?}),
                    );
                }
                if m == "DOM.scrollIntoViewIfNeeded" {
                    self.scroll_owner_chain(n)?;
                } else if m == "DOM.focus" {
                    self.focus_scope(self.current_scope());
                    self.b.tab_mut()?.eval(&format!("{expr}.focus()"))?;
                } else {
                    let (x, y) = self.frame_origin(self.current_scope())?;
                    let rect=self.b.tab_mut()?.eval(&format!("((r,x,y)=>[r.left+x,r.top+y,r.right+x,r.top+y,r.right+x,r.bottom+y,r.left+x,r.bottom+y])({expr}.getBoundingClientRect(),{x},{y})"))?;
                    if m == "DOM.getContentQuads" {
                        return Ok(json!({"quads":[rect]}));
                    }
                    let w =
                        rect[2].as_f64().unwrap_or_default() - rect[0].as_f64().unwrap_or_default();
                    let h =
                        rect[5].as_f64().unwrap_or_default() - rect[1].as_f64().unwrap_or_default();
                    return Ok(
                        json!({"model":{"content":rect,"padding":rect,"border":rect,"margin":rect,"width":w,"height":h}}),
                    );
                }
            }
            "Accessibility.queryAXTree" => {
                let index = self.node_id(p)?.checked_sub(1).context("No such node")?;
                let name = p["accessibleName"].as_str();
                let role = p["role"].as_str();
                let mut found = self.b.tab()?.with_frame_dom(|dom| -> Result<Vec<_>> {
                    let nodes = dom.traverse(dom.document()).collect::<Vec<_>>();
                    let root = *nodes.get(index).context("Invalid accessibility root")?;
                    let mut found = Vec::new();
                    for (id, &node) in nodes.iter().enumerate().skip(index) {
                        if node != root && !dom.ancestors(node).any(|el| el == root) {
                            break;
                        }
                        if !dom.is_element(node)
                            || std::iter::once(node).chain(dom.ancestors(node)).any(|el| {
                                dom.attr(el, "hidden").is_some()
                                    || dom
                                        .attr(el, "aria-hidden")
                                        .is_some_and(|v| v.eq_ignore_ascii_case("true"))
                            })
                        {
                            continue;
                        }
                        let actual = crate::browser::role_of(dom, node);
                        if role.is_some_and(|role| role != actual)
                            || matches!(actual, "none" | "presentation")
                        {
                            continue;
                        }
                        let text = crate::browser::name_of(dom, node);
                        if name.is_some_and(|n| n != text) {
                            continue;
                        }
                        found.push((id + 1, actual.to_string(), text));
                    }
                    Ok(found)
                })?;
                let frame = self.current_scope();
                let mut nodes = Vec::with_capacity(found.len());
                for (index, role, name) in found.drain(..) {
                    let id = self.export_child_node(frame, index)?;
                    nodes.push(json!({"nodeId":format!("ax-{id}"),"backendDOMNodeId":id,"ignored":false,
                       "role":{"type":"role","value":role},"name":{"type":"computedString","value":name},
                       "frameId":self.child_id(frame),"childIds":[]}));
                }
                return Ok(json!({"nodes":nodes}));
            }
            "Accessibility.getFullAXTree" | "Accessibility.getRootAXNode" => {
                let nodes=self.b.elements(&json!({"selector":"main,h1,h2,h3,p,a,button,input,label,textarea,select,img,[role]"}))?;
                let mut ax = vec![
                    json!({"nodeId":"0","ignored":false,"role":{"type":"role","value":"RootWebArea"},"name":{"type":"computedString","value":self.b.tab()?.title()},"childIds":nodes.as_array().unwrap().iter().map(|v|&v["ref"]).collect::<Vec<_>>()}),
                ];
                for node in nodes.as_array().unwrap() {
                    ax.push(json!({"nodeId":node["ref"],"parentId":"0","ignored":false,"role":{"type":"role","value":node["role"]},"name":{"type":"computedString","value":node["name"]},"childIds":[]}))
                }
                return Ok(if m.ends_with("RootAXNode") {
                    json!({"node":ax[0]})
                } else {
                    json!({"nodes":ax})
                });
            }
            "Performance.getMetrics" => {
                return Ok(
                    json!({"metrics":[{"name":"Timestamp","value":self.timestamp()},{"name":"Nodes","value":self.b.tab()?.with_dom(|d|d.len())}]}),
                );
            }
            "Browser.setWindowBounds" => {
                let b = &p["bounds"];
                if let Some(w) = b["width"].as_u64() {
                    self.b.config.width = w.clamp(1, 8000) as u32
                }
                if let Some(h) = b["height"].as_u64() {
                    self.b.config.height = h.clamp(1, 8000) as u32
                }
            }
            "Emulation.setFocusEmulationEnabled" => {
                if p["enabled"] == true {
                    let _ = self.b.tab_mut()?.live()?.eval("window.focus()");
                }
            }
            "Page.enable"
            | "Page.disable"
            | "Page.setInterceptFileChooserDialog"
            | "Inspector.enable"
            | "Inspector.disable" => {
                if matches!(m, "Page.enable" | "Page.disable") {
                    let key = format!("{}:page", self.sid);
                    if m == "Page.enable" {
                        self.enabled.insert(key);
                    } else {
                        self.enabled.remove(&key);
                    }
                }
                let (token, enable) = match m {
                    "Page.setInterceptFileChooserDialog" => {
                        ("chooserIntercept", p["enabled"] == true)
                    }
                    "Inspector.enable" | "Inspector.disable" => {
                        ("inspector", m == "Inspector.enable")
                    }
                    _ => (
                        "chooserObserver",
                        m == "Page.enable" && p["enableFileChooserOpenedEvent"] == true,
                    ),
                };
                let key = format!("{}:{token}", self.sid);
                if enable {
                    self.enabled.insert(key);
                } else {
                    self.enabled.remove(&key);
                }
            }
            "Page.crash" => return self.crash_page(),
            "Emulation.setEmitTouchEventsForMouse"
            | "Audits.enable"
            | "Audits.disable"
            | "WebMCP.enable"
            | "WebMCP.disable"
            | "Page.bringToFront"
            | "Network.setCacheDisabled"
            | "Network.setBypassServiceWorker"
            | "Network.clearBrowserCache"
            | "CSS.enable"
            | "CSS.disable"
            | "Log.enable"
            | "Log.disable"
            | "Performance.enable"
            | "Performance.disable"
            | "Accessibility.enable"
            | "Accessibility.disable"
            | "Security.enable" => {
                if m.ends_with(".enable") {
                    self.enabled.insert(format!("{}:{m}", self.sid));
                } else if m.ends_with(".disable") {
                    self.enabled.remove(&format!(
                        "{}:{}.enable",
                        self.sid,
                        m.trim_end_matches(".disable")
                    ));
                }
            }
            _ => bail!("unknown method {m}"),
        }
        Ok(json!({}))
    }
    fn node_id(&mut self, p: &V) -> Result<usize> {
        if let Some(object) = p["objectId"].as_str() {
            let source = format!(
                "(node=>{{if(node===document)return 1;const w=document.createTreeWalker(document);let i=1;while(w.nextNode()){{i++;if(w.currentNode===node)return i}}return null}})({})",
                Self::object(object)
            );
            let value = if self.active_world > 1 {
                self.remote(&source, true, false)?["result"]["value"].take()
            } else {
                self.b.tab_mut()?.eval(&source)?
            };
            return value.as_u64().map(|n| n as usize).context("detached node");
        }
        Ok(p["nodeId"]
            .as_u64()
            .or(p["backendNodeId"].as_u64())
            .context("nodeId required")? as usize)
    }
    fn node_expr(&self, id: usize) -> Result<String> {
        if id == 1 {
            return Ok("document".into());
        }
        self.b.tab()?.with_frame_dom(|d| {
            let mut node = d
                .traverse(d.document())
                .nth(id.saturating_sub(1))
                .context("node not found")?;
            let mut parts = Vec::new();
            while let Some(parent) = d.parent(node) {
                let index = d
                    .children(parent)
                    .position(|n| n == node)
                    .context("detached node")?;
                parts.push(format!(".childNodes[{index}]"));
                node = parent;
            }
            parts.reverse();
            Ok(format!("document{}", parts.join("")))
        })
    }
    fn node_json(&self, id: usize, depth: i64) -> Result<V> {
        let tab = self.b.tab()?;
        let whitespace = self.whitespace.contains(&self.sid);
        tab.with_frame_dom(|d|{
            let map=d.traverse(d.document()).enumerate().map(|(i,n)|(n,i+1)).collect::<HashMap<_,_>>();
            let n=d.traverse(d.document()).nth(id.saturating_sub(1)).context("node not found")?;
            fn describe(d:&catpaw_dom::Dom,n:catpaw_dom::NodeId,map:&HashMap<catpaw_dom::NodeId,usize>,depth:i64,frame:&str,whitespace:bool)->V{
                let id=map[&n];
                let local=crate::read::tag(d,n);
                let (ty,name)=if d.is_element(n){(1,local.to_ascii_uppercase())}else if d.node(n).is_text(){(3,"#text".into())}else if n==d.document(){(9,"#document".into())}else{(8,"#comment".into())};
                let attrs=d.element(n).map(|e|e.attrs.iter().flat_map(|a|[a.local().to_string(),a.value.clone()]).collect::<Vec<_>>()).unwrap_or_default();
                let children=d.children(n).filter(|&id|whitespace||!d.node(id).as_text().is_some_and(|s|s.chars().all(|c|c.is_whitespace()&&c!='\u{a0}'))).collect::<Vec<_>>();
                let mut node=json!({"nodeId":id,"backendNodeId":id,"nodeType":ty,"nodeName":name,"localName":local,"attributes":attrs,"frameId":frame,"nodeValue":d.node(n).as_text().unwrap_or_default(),"childNodeCount":children.len()});
                if depth>0{node["children"]=V::Array(children.into_iter().map(|n|describe(d,n,map,depth-1,frame,whitespace)).collect())}
                node
            }
            let owner=self.current_scope();
            let mut out=describe(d,n,&map,if depth<0{64}else{depth.min(64)},&self.child_id(owner),whitespace);
            if let crate::page::Content::Live(page)=&tab.content && let Some(state)=page.frame_state(owner)
                && let Some(child)=state.frames.child_of(n){
                 out["frameId"]=json!(self.child_id(child));
            }
            Ok(out)
        })
    }
}

impl Connection {
    fn console(&mut self) {
        if let Ok(page) = self.b.tab_mut().and_then(|tab| tab.live()) {
            let calls = std::mem::take(&mut *page.state().binding_calls.borrow_mut());
            for (name, payload) in calls {
                if let Some(&context) = self.bindings.get(&(self.sid.clone(), name.clone())) {
                    self.event(
                        "Runtime.bindingCalled",
                        json!({"name":name,"payload":payload,"executionContextId":context}),
                    );
                }
            }
        }
        if !self.runtimes.contains(&self.sid) {
            return;
        }
        if self
            .b
            .tab_mut()
            .and_then(|t| t.live())
            .is_ok_and(|page| page.state().console_len() == 0)
        {
            return;
        }
        let key = self.b.id("console-");
        let Ok(tab) = self.b.tab_mut() else { return };
        let Ok(page) = tab.live() else { return };
        let messages = Self::console_records(page, ScopeId::Frame(catpaw_engine::FrameId(0)), &key);
        self.report_console(&self.sid.clone(), messages);
    }

    fn console_records(
        page: &mut catpaw_engine::Page,
        scope: ScopeId,
        key: &str,
    ) -> Vec<(catpaw_web::ConsoleMessage, Option<String>, bool)> {
        let mapper = format!(
            r#"(value,key,thrown)=>({})(value,thrown,"",key,'{{"console":true,"objectGroup":"console"}}')"#,
            include_str!("cdp_remote.js")
        );
        page.take_console_for(scope, &mapper, key)
    }

    fn report_console(
        &mut self,
        sid: &str,
        messages: Vec<(catpaw_web::ConsoleMessage, Option<String>, bool)>,
    ) {
        for (msg, encoded, thrown) in messages {
            let value = encoded.and_then(|s| serde_json::from_str::<V>(&s).ok());
            if thrown {
                let mut details = value
                    .and_then(|obj| obj.get("thrown").cloned())
                    .unwrap_or_else(|| json!({"text":msg.text,"lineNumber":0,"columnNumber":0}));
                details["exceptionId"] = self.b.serial.into();
                details["executionContextId"] = 1.into();
                self.send(
                    sid,
                    "Runtime.exceptionThrown",
                    json!({"timestamp":self.timestamp()*1000.,"exceptionDetails":details}),
                );
            } else {
                let args = value
                    .filter(V::is_array)
                    .unwrap_or_else(|| json!([{"type":"string","value":msg.text}]));
                self.send(sid,"Runtime.consoleAPICalled",json!({"type":msg.level.as_str(),"args":args,"executionContextId":1,"timestamp":self.timestamp()*1000.}));
            }
        }
    }
    fn observe(
        &mut self,
        old: url::Url,
        epoch: u64,
        version: u64,
        root: Option<catpaw_dom::NodeId>,
    ) {
        let Ok(tab) = self.b.tab_mut() else { return };
        let Ok(page) = tab.live() else { return };
        let url = page.url();
        let navigated = page.state().epoch != epoch;
        let written = page.dom().version() != version;
        let reopened = written
            && !navigated
            && page.dom().child_elements(page.dom().document()).next() != root;
        let status = page.document().status;
        tab.url = url.clone();
        if navigated {
            tab.source = None;
            tab.status = status;
            self.b.visit(url.as_str());
            if let Ok((frame, loader)) = self.started(url.as_str()) {
                let _ = self.finished(frame, loader, Ok(()));
            }
        } else if old != url {
            self.event("Page.navigatedWithinDocument",json!({"frameId":self.b.current,"url":url.as_str(),"navigationType":if old.path()==url.path(){"fragment"}else{"historyApi"}}));
        }
        self.console();
        if reopened {
            let loader = self
                .loaders
                .get(&self.b.current)
                .cloned()
                .unwrap_or_else(|| self.b.current.clone());
            for name in ["init", "DOMContentLoaded"] {
                self.lifecycle(&loader, name)
            }
            let frame = self.b.current.clone();
            if !self.pause_load(&frame, &loader) {
                self.finish_load(&frame, &loader);
            }
        }
        if written && self.enabled.contains(&format!("{}:DOM.enable", self.sid)) {
            self.dom_views.retain(|(_, tab), _| tab != &self.b.current);
            self.event("DOM.documentUpdated", json!({}));
        }
    }
    // Keep the original Page.navigate command pending until its request has
    // been continued, answered or failed by the intercepting session.
    fn intercept(&mut self, v: &V) -> Result<bool> {
        let url = v["params"]["url"].as_str().context("URL required")?;
        if !url.starts_with("http") || self.intercepts.is_empty() {
            return Ok(false);
        }
        let target = self
            .attached
            .get(&self.sid)
            .cloned()
            .unwrap_or_else(|| self.b.current.clone());
        let session = self
            .intercepts
            .iter()
            .find(|(sid, patterns)| {
                if !sid.is_empty() && self.attached.get(*sid) != Some(&target) {
                    return false;
                }
                patterns.as_array().is_none_or(|patterns| {
                    patterns.is_empty()
                        || patterns.iter().any(|pattern| {
                            if pattern["requestStage"] == "Response"
                                || pattern["resourceType"]
                                    .as_str()
                                    .is_some_and(|s| s != "Document")
                            {
                                return false;
                            }
                            let glob = pattern["urlPattern"].as_str().unwrap_or("*");
                            let re = regex::escape(glob).replace("\\*", ".*").replace("\\?", ".");
                            regex::Regex::new(&format!("^{re}$")).is_ok_and(|r| r.is_match(url))
                        })
                })
            })
            .map(|(sid, _)| sid.clone());
        let Some(session) = session else {
            return Ok(false);
        };
        ensure!(self.pending.len() < 64, "too many intercepted requests");
        self.b.switch(&target)?;
        let (frame, loader) = self.started(url)?;
        let id = self.b.id("intercept-");
        self.send(&session,"Fetch.requestPaused",json!({"requestId":id,"networkId":loader,"frameId":frame,"resourceType":"Document","request":{"url":url,"method":"GET","headers":self.b.config.headers,"initialPriority":"VeryHigh","referrerPolicy":"strict-origin-when-cross-origin"}}));
        self.pending.insert(
            id,
            Paused {
                id: v["id"].clone(),
                sid: self.sid.clone(),
                frame,
                loader,
                url: url.to_string(),
            },
        );
        Ok(true)
    }
    fn resume(&mut self, method: &str, p: &V) -> Result<V> {
        let id = p["requestId"].as_str().context("missing requestId")?;
        let pending = self.pending.remove(id).context("unknown paused request")?;
        self.b.switch(&pending.frame)?;
        let sid = std::mem::replace(&mut self.sid, pending.sid.clone());
        let loaded = (|| -> Result<()> {
            match method {
                "Fetch.failRequest" => {
                    let reason = p["errorReason"].as_str().unwrap_or("Aborted");
                    let mut code = String::new();
                    for (index, ch) in reason.chars().enumerate() {
                        if index > 0 && ch.is_ascii_uppercase() {
                            code.push('_');
                        }
                        code.push(ch.to_ascii_uppercase());
                    }
                    bail!("net::ERR_{code}");
                }
                "Fetch.fulfillRequest" => {
                    let data = STANDARD.decode(p["body"].as_str().unwrap_or_default())?;
                    self.b.goto(
                        &pending.url,
                        Some(String::from_utf8_lossy(&data).into_owned()),
                    )?;
                    let tab = self.b.tab_mut()?;
                    tab.status = p["responseCode"].as_u64().unwrap_or(200).clamp(100, 599) as u16;
                    for header in p["responseHeaders"].as_array().into_iter().flatten() {
                        if let Some(name) = header["name"].as_str() {
                            tab.headers[name.to_ascii_lowercase()] = header["value"].clone()
                        }
                    }
                    Ok(())
                }
                _ => {
                    let saved = self.b.config.headers.clone();
                    for header in p["headers"].as_array().into_iter().flatten() {
                        if let (Some(name), Some(value)) =
                            (header["name"].as_str(), header["value"].as_str())
                        {
                            self.b.config.headers.insert(name.into(), value.into());
                        }
                    }
                    self.b.config.pause_for_auth =
                        self.enabled.contains(&format!("{sid}:Fetch.auth"))
                            && self.challenges.len() < 8;
                    let result = self.b.goto(p["url"].as_str().unwrap_or(&pending.url), None);
                    self.b.config.pause_for_auth = false;
                    self.b.config.headers = saved;
                    result
                }
            }
        })();
        let loaded = match loaded {
            Err(error) => match error.downcast::<crate::net::Challenge>() {
                Ok(challenge) => {
                    self.sid = sid;
                    self.prompt_challenge(id, pending, challenge);
                    return Ok(json!({}));
                }
                Err(error) => Err(error),
            },
            ok => ok,
        };
        let nav = self.finished(pending.frame, pending.loader, loaded);
        self.sid = sid;
        let mut answer = json!({"id":pending.id,"result":nav?});
        if !pending.sid.is_empty() {
            answer["sessionId"] = pending.sid.into()
        }
        self.events.push(answer);
        Ok(json!({}))
    }
}

// Trace real command and navigation spans in microseconds. The CDP caller
// selects categories and decides whether to consume events or an IO stream.
struct Trace {
    image_bytes: usize,
    session: String,
    events: Vec<V>,
    stream: bool,
    include: Vec<String>,
    exclude: Vec<String>,
}
impl Trace {
    fn new(params: &V, session: String) -> Self {
        let cfg = &params["traceConfig"];
        let strings = |v: &V| {
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        };
        let mut include = strings(&cfg["includedCategories"]);
        let mut exclude = strings(&cfg["excludedCategories"]);
        for name in params["categories"]
            .as_str()
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(n) = name.strip_prefix('-') {
                exclude.push(n.into())
            } else {
                include.push(name.into())
            }
        }
        Self {
            session,
            image_bytes: 0,
            events: Vec::new(),
            stream: params["transferMode"] == "ReturnAsStream",
            include,
            exclude,
        }
    }
    fn record(&mut self, category: &str, name: &str, start: f64, end: f64, args: V) {
        let hit = |s: &String| {
            s.strip_suffix('*')
                .map_or(s == category, |prefix| category.starts_with(prefix))
        };
        if self.events.len() >= 100_000
            || (!self.include.iter().any(hit)
                && (!self.include.is_empty() || self.exclude.iter().any(hit)))
        {
            return;
        }
        self.events.push(json!({"name":name,"cat":category,"ts":(start*1e6) as u64,"dur":((end-start)*1e6) as u64,"ph":"X","pid":std::process::id(),"tid":1,"args":{"data":args}}))
    }
}
impl Connection {
    fn trace_frame(&mut self) {
        const LIMIT: usize = 16 * 1024 * 1024;
        const CATEGORY: &str = "disabled-by-default-devtools.screenshot";
        let Some(trace) = &self.tracing else {
            return;
        };
        if trace.image_bytes >= LIMIT
            || trace.events.len() >= 100_000
            || !trace.include.iter().any(|s| s == CATEGORY)
        {
            return;
        }
        let mut j = self.b.config.clone();
        j.kind = "screenshot".into();
        j.format = "jpeg".into();
        j.full_page = false;
        j.quality = 70;
        j.scale = j
            .scale
            .min(800. / j.width.max(1) as f32)
            .min(600. / j.height.max(1) as f32);
        let Ok(shot) = self.b.tab().and_then(|tab| tab.snapshot(&j)) else {
            return;
        };
        let payload = STANDARD.encode(shot.bytes);
        let at = (self.timestamp() * 1e6) as u64;
        if let Some(trace) = &mut self.tracing
            && payload.len() <= LIMIT - trace.image_bytes
        {
            trace.image_bytes += payload.len();
            trace.events.push(
                json!({"cat":CATEGORY,"name":"Screenshot","ph":"O","id":"0x1","ts":at,
                "pid":std::process::id(),"tid":1,"args":{"snapshot":payload}}),
            );
        }
    }

    fn finish_trace(&mut self) -> Result<()> {
        let trace = self.tracing.take().context("no active trace")?;
        let mut done = json!({"dataLossOccurred":false});
        if trace.stream {
            let id = self.b.id("trace-");
            let body = json!({"traceEvents":trace.events});
            self.responses
                .insert(id.clone(), STANDARD.encode(body.to_string()));
            done["stream"] = id.into();
            done["streamFormat"] = "json".into()
        } else {
            self.send(
                &trace.session,
                "Tracing.dataCollected",
                json!({"value":trace.events}),
            );
        }
        self.send(&trace.session, "Tracing.tracingComplete", done);
        Ok(())
    }
    fn cast_frames(&mut self) {
        if self.screencast.is_empty() {
            return;
        }
        let sessions = self.screencast.clone();
        for (id, p) in sessions {
            if self
                .attached
                .get(&id)
                .is_some_and(|target| target != &self.b.current)
            {
                continue;
            }
            let mut j = self.b.config.clone();
            j.format = p["format"].as_str().unwrap_or("jpeg").into();
            j.quality = p["quality"].as_u64().unwrap_or(80).clamp(1, 100) as u8;
            for (name, dimension) in [("maxWidth", j.width), ("maxHeight", j.height)] {
                if let Some(n) = p[name].as_u64() {
                    j.scale = j.scale.min(n as f32 / dimension as f32).max(0.1);
                }
            }
            if let Ok(shot) = self.b.tab().and_then(|t| t.snapshot(&j)) {
                let serial = self.b.serial;
                self.b.serial += 1;
                self.send(&id,"Page.screencastFrame",json!({"data":STANDARD.encode(shot.bytes),"sessionId":serial,"metadata":{"offsetTop":0,"pageScaleFactor":1,"deviceWidth":j.width,"deviceHeight":j.height,"scrollOffsetX":0,"scrollOffsetY":0,"timestamp":self.timestamp()}}))
            }
        }
    }
    fn needs_device_patch(&self) -> bool {
        if self.b.config.dark || self.b.config.print_media || self.b.config.reduced_motion {
            return true;
        }
        self.b
            .devices
            .get(&self.b.current)
            .and_then(|v| v.as_object())
            .is_some_and(|obj| {
                obj.iter().any(|(k, v)| {
                    if v.is_null() {
                        return false;
                    }
                    match k.as_str() {
                        "width" => v.as_u64() != Some(u64::from(self.b.config.width)),
                        "height" => v.as_u64() != Some(u64::from(self.b.config.height)),
                        "scale" => v.as_f64().is_none_or(|s| s as f32 != self.b.config.scale),
                        _ => true,
                    }
                })
            })
    }
    fn apply_device(&mut self) -> Result<()> {
        let mut settings = self
            .b
            .devices
            .get(&self.b.current)
            .cloned()
            .unwrap_or_else(|| json!({}));
        settings["dark"] = self.b.config.dark.into();
        settings["print"] = self.b.config.print_media.into();
        settings["reduce"] = self.b.config.reduced_motion.into();
        let page = self.b.tab_mut()?.live()?;
        page.eval(&crate::page::device_patch_script(&settings))
            .map_err(crate::page::script_error)?;
        Ok(())
    }
    fn touch_input(&mut self, p: &V) -> Result<()> {
        let kind = p["type"].as_str().unwrap_or_default();
        ensure!(
            matches!(
                kind,
                "touchStart" | "touchMove" | "touchEnd" | "touchCancel"
            ),
            "Invalid touch event"
        );
        let target = self.b.current.clone();
        let (x, y) = if let (Some(x), Some(y)) = (
            p["touchPoints"][0]["x"].as_f64(),
            p["touchPoints"][0]["y"].as_f64(),
        ) {
            let pos = (x as f32, y as f32);
            self.touch.insert(target.clone(), pos);
            pos
        } else {
            self.touch.remove(&target).context("no active touch")?
        };
        let active = matches!(kind, "touchStart" | "touchMove");
        let page = self.b.tab_mut()?;
        let event = kind.to_lowercase();
        let ok=page.eval(&format!(r#"(()=>{{
            const target=document.elementFromPoint({x},{y})??document;
            const point=new Touch({{target,clientX:{x},clientY:{y},identifier:0}});
            return target.dispatchEvent(new TouchEvent('{event}',{{bubbles:true,cancelable:true,touches:{active}?[point]:[],changedTouches:[point]}}))
        }})()"#))?;
        if kind == "touchEnd" && ok == true {
            let p = page.live()?;
            p.input_in(p.current_frame(), |cx| Ok(input::click_at(cx, x, y)))?;
        }
        Ok(())
    }
    fn search_nodes(&mut self, method: &str, p: &V) -> Result<V> {
        let id = p["searchId"].as_str().unwrap_or_default();
        if method == "DOM.discardSearchResults" {
            self.search.remove(id);
            return Ok(json!({}));
        }
        if method == "DOM.getSearchResults" {
            let hits = self.search.get(id).context("no search results")?;
            let lo = p["fromIndex"].as_u64().unwrap_or_default() as usize;
            let hi = p["toIndex"].as_u64().unwrap_or_default() as usize;
            let slice = hits.get(lo..hi).context("invalid range")?.to_vec();
            for &n in &slice {
                self.publish_node(n)?
            }
            return Ok(json!({"nodeIds":slice}));
        }
        let query = p["query"].as_str().context("query required")?;
        let hits = self.b.tab()?.with_dom(|dom| {
            let mut matched = crate::read::all(dom, dom.document(), query)
                .into_iter()
                .collect::<HashSet<_>>();
            use catpaw_dom::xpath;
            if let Ok(e) = xpath::compile(query)
                && let Ok(xpath::Value::Nodes(ns)) =
                    xpath::evaluate(dom, &e, dom.document(), &Default::default())
            {
                for node in ns {
                    if let xpath::XNode::Node(id) = node {
                        matched.insert(id);
                    }
                }
            }
            dom.traverse(dom.document())
                .enumerate()
                .filter(|(_, n)| {
                    matched.contains(n) || dom.node(*n).as_text().is_some_and(|s| s.contains(query))
                })
                .map(|(i, _)| i + 1)
                .take(100000)
                .collect::<Vec<_>>()
        });
        let id = self.b.id("search-");
        if self.search.len() >= 32 {
            self.search.clear()
        }
        let total = hits.len();
        self.search.insert(id.clone(), hits);
        Ok(json!({"searchId":id,"resultCount":total}))
    }
    fn publish_node(&mut self, id: usize) -> Result<()> {
        let parent = self.b.tab()?.with_dom(|d| {
            let node = d.traverse(d.document()).nth(id.saturating_sub(1))?;
            let parent = d.parent(node)?;
            d.traverse(d.document())
                .position(|n| n == parent)
                .map(|i| i + 1)
        });
        if let Some(parent) = parent {
            let node = self.node_json(id, 0)?;
            self.event(
                "DOM.setChildNodes",
                json!({"parentId":parent,"nodes":[node]}),
            )
        }
        Ok(())
    }
}

fn frame_tree(root: &V, children: &[V]) -> V {
    let nested = children
        .iter()
        .filter(|child| child["parentId"] == root["id"])
        .map(|c| frame_tree(c, children))
        .collect::<Vec<_>>();
    json!({"frame":root,"resources":[],"childFrames":nested})
}
impl Connection {
    fn children(&mut self) -> Result<Vec<V>> {
        let top = self.b.current.clone();
        let root = self.b.root_frame();
        let page = self.b.tab_mut()?.live()?;
        if !page.has_additional_frames() {
            return Ok(Vec::new());
        }
        let key = |id: u32| {
            if id == root.0 {
                top.clone()
            } else {
                format!("{top}:child:{id}")
            }
        };
        let frames = page.frames();
        let mut owned = HashSet::from([root]);
        Ok(frames.into_iter().filter(|f|{
            if f.popup||f.id.0==0||!f.parent.is_some_and(|p|owned.contains(&p)){return false;}
            owned.insert(f.id);
            true
        }).map(|f|{
            let parent=f.parent.unwrap_or(catpaw_engine::FrameId(0));
            let name=f.element.and_then(|el|{
                let state=page.frame_state(parent)?;
                let dom=state.dom.borrow();
                dom.attr(el,"name").or(dom.attr(el,"id")).map(str::to_string)
            }).unwrap_or_default();
            json!({"id":key(f.id.0),"parentId":key(parent.0),"loaderId":format!("{}-{}",key(f.id.0),page.document_epoch(f.id).unwrap_or_default()),"name":name,"url":f.url.as_str(),"mimeType":"text/html","securityOrigin":f.url.origin().ascii_serialization(),"domainAndRegistry":f.url.host_str().unwrap_or_default()})
        }).collect())
    }
    fn child_context(&mut self, child: &V, name: &str, world: usize) -> usize {
        let index = child["id"]
            .as_str()
            .and_then(|s| s.rsplit(':').next())
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or_default();
        let id = index * 1000 + world;
        let unique = self.b.id("frame-exec-");
        self.bind_world(&unique, catpaw_engine::FrameId(index as u32), world);
        self.event("Runtime.executionContextCreated",json!({"context":{"id":id,"uniqueId":unique,"origin":child["securityOrigin"],"name":name,"auxData":{"frameId":child["id"],"isDefault":world==1,"type":if world==1{"default"}else{"isolated"}}}}));
        id
    }
    fn switch_frame(&mut self, id: u32) -> Result<()> {
        self.b
            .tab_mut()?
            .live()?
            .select_inspector_frame(catpaw_engine::FrameId(id))?;
        Ok(())
    }
}
