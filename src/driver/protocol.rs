//! WebDriver BiDi dispatch on the browser's owning thread.
pub(super) mod actions;
mod bluetooth;
pub(super) mod capture;
mod emulation;
pub(super) use emulation::permission;
mod events;
mod network;
mod nodes;
mod unload;
pub(super) use nodes::read_files;
mod preload;
mod script;
pub(super) mod storage;
mod window;
use super::{Browser, DriverSession, Request, State, Tools, capabilities};
use anyhow::{Result, ensure};
use catpaw_engine::FrameId;
pub(crate) use preload::Preload;
pub(super) use preload::initialize;
use serde_json::{Value as V, json};
use std::collections::{BTreeMap, BTreeSet};
use std::net::TcpStream;
use tungstenite::{Message, WebSocket};

#[derive(Debug)]
struct Fault(&'static str, String);
impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}
impl std::error::Error for Fault {}
pub(super) fn fault(code: &'static str, message: impl Into<String>) -> anyhow::Error {
    Fault(code, message.into()).into()
}
pub(super) fn fault_code(err: &anyhow::Error) -> Option<&'static str> {
    use catpaw_engine::page::ActionError;
    use catpaw_web::input::InputError;
    if let Some(ActionError::Input(input)) = err.downcast_ref::<ActionError>() {
        return Some(match input {
            InputError::Disabled | InputError::NotEditable => "invalid element state",
            InputError::NotVisible | InputError::OutOfReach => "element not interactable",
            InputError::Occluded { .. } => "element click intercepted",
            InputError::Detached => "stale element reference",
            InputError::TooManyFiles => "invalid argument",
        });
    }
    err.downcast_ref::<Fault>().map(|f| f.0)
}
pub(super) fn invalid(name: &str) -> anyhow::Error {
    fault("invalid argument", format!("Invalid {name}"))
}
fn no_context(id: &str) -> anyhow::Error {
    fault("no such frame", format!("No browsing context {id}"))
}
fn no_user(id: &str) -> anyhow::Error {
    fault("no such user context", format!("No user context {id}"))
}
pub(super) fn string<'a>(p: &'a V, field: &str) -> Result<&'a str> {
    p[field].as_str().ok_or_else(|| invalid(field))
}
pub(super) fn optional<'a>(p: &'a V, field: &str) -> Result<Option<&'a str>> {
    p.get(field)
        .map(|v| v.as_str().ok_or_else(|| invalid(field)))
        .transpose()
}
pub(super) fn flag(p: &V, field: &str, default: bool) -> Result<bool> {
    p.get(field)
        .map_or(Ok(default), |v| v.as_bool().ok_or_else(|| invalid(field)))
}
const MAX_SAFE: u64 = (1 << 53) - 1;
pub(super) fn uint(value: &V, name: &str) -> Result<u64> {
    value
        .as_f64()
        .filter(|n| (0.0..=MAX_SAFE as f64).contains(n) && n.fract() == 0.0)
        .map(|n| n as u64)
        .ok_or_else(|| invalid(name))
}
fn sint(value: &V, name: &str) -> Result<i64> {
    value
        .as_f64()
        .filter(|n| n.abs() <= MAX_SAFE as f64 && n.fract() == 0.0)
        .map(|n| n as i64)
        .ok_or_else(|| invalid(name))
}
fn list<'a>(p: &'a V, field: &str) -> Result<&'a [V]> {
    p[field]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| invalid(field))
}
fn strings(p: &V, field: &str) -> Result<BTreeSet<String>> {
    let items = list(p, field)?;
    if items.is_empty() {
        return Err(invalid(field));
    }
    items
        .iter()
        .map(|v| v.as_str().map(str::to_owned).ok_or_else(|| invalid(field)))
        .collect()
}

fn bytes(v: &V) -> Result<Vec<u8>> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let value = string(v, "value")?;
    match string(v, "type")? {
        "base64" => STANDARD.decode(value).map_err(|_| invalid("base64")),
        "string" => Ok(value.as_bytes().to_vec()),
        _ => Err(invalid("bytes type")),
    }
}

fn wire_bytes(value: &[u8]) -> V {
    use base64::{Engine, engine::general_purpose::STANDARD};
    match std::str::from_utf8(value) {
        Ok(s) => json!({"type":"string","value":s}),
        Err(_) => json!({"type":"base64","value":STANDARD.encode(value)}),
    }
}

#[derive(Default)]
pub(super) struct Connection {
    windows: BTreeMap<String, Window>,
    focused: String,
    foreground: BTreeMap<String, String>,
    visibility: BTreeMap<String, (u64, bool, bool)>,
    default_viewport: Option<(u32, u32, f32)>,
    tab_window: BTreeMap<String, String>,
    preferences: BTreeMap<String, V>,
    subscriptions: BTreeMap<String, Subscription>,
    events: Vec<V>,
    initialized: bool,
    recorded_history: BTreeSet<String>,
    history_serial: u64,
    settings: emulation::Settings,
    prompts: BTreeMap<String, u64>,
    adapters: BTreeMap<String, u64>,
    network: network::Network,
    pending_script: Option<script::Pending>,
    waiting: Vec<(V, script::Pending)>,
    unloads: BTreeMap<String, unload::Pending>,
    deferred_navigation: Option<String>,
    navigation_replies: BTreeMap<String, V>,
    origin_jars: BTreeMap<(String, String), String>,
    sandboxes: BTreeMap<String, (String, String)>,
    sandbox_intl: BTreeMap<String, (V, V)>,
}

#[derive(Clone)]
struct Window {
    screen: (u32, u32),
    restore: Option<(i64, i64, u32, u32)>,
    state: String,
    x: i64,
    y: i64,
    width: u32,
    height: u32,
}

impl Window {
    fn new(b: &Browser) -> Self {
        Self {
            state: "normal".to_string(),
            screen: (b.config.width.max(1280), b.config.height.max(720)),
            restore: None,
            x: 0,
            y: 0,
            width: b.config.width,
            height: b.config.height,
        }
    }
    fn describe(&self, id: &str, active: bool) -> V {
        json!({"clientWindow":id,"active":active,"state":self.state,
               "x":self.x,"y":self.y,"width":self.width,"height":self.height})
    }
}

struct Subscription {
    events: BTreeSet<String>,
    contexts: BTreeSet<String>,
    users: BTreeSet<String>,
}

#[derive(Clone)]
struct View {
    id: String,
    tab: String,
    frame: FrameId,
    parent: Option<String>,
    url: String,
    user: String,
    window: String,
    epoch: u64,
    opener: Option<String>,
}

pub(super) fn context_id(tab: &str, frame: FrameId) -> String {
    if frame.0 == 0 {
        tab.to_owned()
    } else {
        format!("{tab}/{}", frame.0)
    }
}

impl View {
    fn realm(&self) -> String {
        format!("realm-{}-{}", self.id, self.epoch)
    }
    fn realm_info(&self) -> V {
        let origin = url::Url::parse(&self.url)
            .map_or_else(|_| "null".into(), |url| url.origin().ascii_serialization());
        json!({"type":"window","context":self.id,"origin":origin,"realm":self.realm(),"userContext":self.user})
    }
    fn describe(&self, views: &[View], depth: u64, root: bool) -> V {
        let mut entry = json!({"context":self.id,"userContext":self.user,"clientWindow":self.window,
            "url":self.url,"originalOpener":self.opener,"children":null});
        if root {
            entry["parent"] = json!(self.parent);
        }
        if depth > 0 {
            entry["children"] = V::Array(
                views
                    .iter()
                    .filter(|v| v.parent.as_deref() == Some(&self.id))
                    .map(|v| v.describe(views, depth - 1, false))
                    .collect(),
            );
        }
        entry
    }
    fn select(&self, b: &mut Browser) -> Result<()> {
        b.switch(&self.tab).map_err(|_| no_context(&self.id))?;
        b.tab_mut()?
            .live()?
            .select_inspector_frame(self.frame)
            .map_err(|_| no_context(&self.id))?;
        Ok(())
    }
}

fn frame_navigation_id(item: &View) -> String {
    format!("document-{}-{}", item.id, item.epoch)
}

fn frame_navigation(item: &View) -> V {
    json!({"context":item.id,"userContext":item.user,"url":item.url,
        "navigation":frame_navigation_id(item),"timestamp":events::now()})
}

fn view<'a>(views: &'a [View], id: &str) -> Result<&'a View> {
    views
        .iter()
        .find(|v| v.id == id)
        .ok_or_else(|| no_context(id))
}

fn user<'a>(b: &Browser, id: &'a str) -> Result<&'a str> {
    if id == "default" {
        return Ok("");
    }
    if !id.is_empty() && b.contexts.contains_key(id) {
        Ok(id)
    } else {
        Err(no_user(id))
    }
}

impl Connection {
    fn views(&mut self, b: &Browser) -> Vec<View> {
        self.tab_window.retain(|tab, _| b.tabs.contains_key(tab));
        self.windows
            .retain(|key, _| self.tab_window.values().any(|window| key == window));
        let mut views = Vec::new();
        for (tab, t) in &b.tabs {
            let group = b
                .groups
                .get(tab)
                .filter(|g| !g.is_empty())
                .map_or("default", String::as_str);
            let window = self
                .tab_window
                .entry(tab.clone())
                .or_insert_with(|| format!("window-{tab}"))
                .clone();
            self.windows
                .entry(window.clone())
                .or_insert_with(|| Window::new(b));
            if let crate::page::Content::Live(page) = &t.content {
                for frame in page.frames() {
                    let id = context_id(tab, frame.id);
                    views.push(View {
                        id,
                        tab: tab.clone(),
                        frame: frame.id,
                        parent: frame
                            .parent
                            .filter(|_| !frame.popup)
                            .map(|f| context_id(tab, f)),
                        opener: frame
                            .parent
                            .filter(|_| frame.popup)
                            .map(|f| context_id(tab, f)),
                        url: frame.url.to_string(),
                        user: group.to_owned(),
                        window: window.clone(),
                        epoch: page.frame_state(frame.id).map_or(0, |s| s.epoch),
                    });
                }
            }
        }
        views
    }

    fn emit(&mut self, name: &str, view: &View, params: V) {
        if self.subscriptions.values().any(|s| {
            s.events.contains(name)
                && (s.contexts.is_empty() || s.contexts.contains(&view.tab))
                && (s.users.is_empty() || s.users.contains(&view.user))
        }) {
            self.events
                .push(json!({"type":"event","method":name,"params":params}));
        }
    }

    fn changes(&mut self, b: &Browser, previous: &[View], current: &[View]) {
        let mut loaded = Vec::new();
        for old in previous.iter().rev() {
            let next = current.iter().find(|v| v.id == old.id);
            if next.is_none_or(|v| v.epoch != old.epoch) {
                let realm = old.realm();
                let sandboxes: Vec<_> = self
                    .sandboxes
                    .iter()
                    .filter(|(_, (owner, _))| owner == &realm)
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in sandboxes {
                    self.sandboxes.remove(&id);
                    self.emit("script.realmDestroyed", old, json!({"realm":id}));
                }
                self.emit("script.realmDestroyed", old, json!({"realm":realm}));
            }
            if next.is_none() {
                self.emit(
                    "browsingContext.contextDestroyed",
                    old,
                    old.describe(previous, 1, true),
                );
            }
        }
        for item in current {
            let old = previous.iter().find(|v| v.id == item.id);
            if old.is_none() {
                self.emit("browsingContext.contextCreated", item, {
                    let mut info = item.describe(current, 0, true);
                    info["hasPlannedNavigation"] =
                        (item.url.split(['?', '#']).next() != Some("about:blank")).into();
                    info["url"] = "about:blank".into();
                    info
                });
            }
            // A frame loaded by its embedding document has no explicit
            // browsingContext.navigate command. Report its own navigation
            // and keep child load events ahead of their parent's load.
            let nested = old.is_none()
                && item.frame.0 != 0
                && item.url.split(['?', '#']).next() != Some("about:blank");
            let mut navigation = V::Null;
            if nested {
                navigation = frame_navigation(item);
                self.emit(
                    "browsingContext.navigationStarted",
                    item,
                    navigation.clone(),
                );
                self.emit(
                    "browsingContext.navigationCommitted",
                    item,
                    navigation.clone(),
                );
            }
            if old.is_none_or(|v| v.epoch != item.epoch) {
                self.emit("script.realmCreated", item, item.realm_info());
            }
            if nested
                && let Some(tab) = b.tabs.get(&item.tab)
                && let crate::page::Content::Live(page) = &tab.content
                && let Some(state) = page.frame_state(item.frame)
            {
                use catpaw_web::generated::DocumentReadyState;
                let ready = state.document_state.borrow().ready_state;
                if matches!(
                    ready,
                    DocumentReadyState::Interactive | DocumentReadyState::Complete
                ) {
                    self.emit("browsingContext.domContentLoaded", item, navigation.clone());
                }
                if ready == DocumentReadyState::Complete {
                    loaded.push((item, navigation));
                }
            }
        }
        for (item, event) in loaded.into_iter().rev() {
            self.emit("browsingContext.load", item, event);
        }
    }

    fn browser(&mut self, b: &mut Browser, name: &str, p: &V, views: &[View]) -> Result<V> {
        match name {
            "browser.setDownloadBehavior" => {
                let value = p
                    .get("downloadBehavior")
                    .ok_or_else(|| invalid("downloadBehavior"))?;
                if !value.is_null() {
                    match string(value, "type")? {
                        "allowed" => {
                            string(value, "destinationFolder")?;
                        }
                        "denied" => {}
                        _ => return Err(invalid("downloadBehavior")),
                    }
                }
                let scope = emulation::Scope::parse(b, p, views)?;
                self.settings
                    .store(&scope, "downloadBehavior", value.clone());
                Ok(json!({}))
            }
            "browser.getUserContexts" => {
                let users: Vec<_> = b
                    .contexts
                    .keys()
                    .map(|s| json!({"userContext":if s.is_empty(){"default"}else{s.as_str()}}))
                    .collect();
                Ok(json!({"userContexts":users}))
            }
            "browser.createUserContext" => {
                let insecure = flag(p, "acceptInsecureCerts", false)?;
                let mut fields = json!({});
                for k in ["proxy", "unhandledPromptBehavior"] {
                    if let Some(config) = p.get(k) {
                        if !config.is_object() {
                            return Err(invalid(k));
                        }
                        fields[k] = config.clone();
                    }
                }
                capabilities::validate(&fields).map_err(|e| invalid(&e.to_string()))?;
                if insecure {
                    return Err(fault(
                        "unsupported operation",
                        "Certificate checks are required",
                    ));
                }
                if p.get("proxy").is_some()
                    && !matches!(
                        p["proxy"]["proxyType"].as_str(),
                        Some("direct" | "system" | "manual")
                    )
                {
                    return Err(fault(
                        "unsupported operation",
                        "Unsupported proxy configuration",
                    ));
                }
                let group = b.context();
                self.preferences.insert(group.clone(), fields);
                Ok(json!({"userContext":group}))
            }
            "browser.removeUserContext" => {
                let id = user(b, string(p, "userContext")?)?;
                if id.is_empty() {
                    return Err(invalid("default user context"));
                }
                for item in views.iter().filter(|v| v.user == id && v.frame.0 == 0) {
                    b.close(&item.tab)?;
                }
                b.contexts.remove(id);
                self.preferences.remove(id);
                self.settings.remove_user(id);
                self.origin_jars.retain(|(group, _), _| group != id);
                Ok(json!({}))
            }
            "browser.getClientWindows" => {
                let active = self.tab_window.get(&self.focused);
                let windows: Vec<_> = self
                    .windows
                    .iter()
                    .map(|(id, w)| w.describe(id, Some(id) == active))
                    .collect();
                Ok(json!({"clientWindows":windows}))
            }
            "browser.setClientWindowState" => {
                let id = string(p, "clientWindow")?;
                let state = string(p, "state")?;
                if !matches!(state, "normal" | "minimized" | "maximized" | "fullscreen") {
                    return Err(invalid("state"));
                }
                for k in ["x", "y"] {
                    if let Some(n) = p.get(k) {
                        sint(n, k)?;
                    }
                }
                for k in ["width", "height"] {
                    if let Some(n) = p.get(k) {
                        uint(n, k)?;
                    }
                }
                self.update_window(b, views, id, state, false, p)?;
                let win = &self.windows[id];
                Ok(win.describe(
                    id,
                    self.tab_window.get(&self.focused).is_some_and(|s| s == id),
                ))
            }
            _ => Err(fault("unknown command", name)),
        }
    }
}

fn viewport(
    b: &mut Browser,
    tab: &str,
    size: Option<(u32, u32)>,
    scale: Option<f32>,
) -> Result<()> {
    let device = b.devices.entry(tab.to_owned()).or_insert_with(|| json!({}));
    if let Some((width, height)) = size {
        device["width"] = width.into();
        device["height"] = height.into();
        if b.current == tab {
            b.config.width = width;
            b.config.height = height;
        }
    }
    if let Some(scale) = scale {
        device["scale"] = scale.into();
        if b.current == tab {
            b.config.scale = scale;
        }
    }
    let script = crate::page::device_patch_script(device);
    let page = b.tabs.get_mut(tab).ok_or_else(|| no_context(tab))?.live()?;
    page.eval(&script).map_err(crate::page::script_error)?;
    Ok(())
}

// The set of known event names is separate from the sessions listening for
// them. Subscribing alone never generates a result for a page operation.
const EVENTS: &[&str] = &[
    "browsingContext.contextCreated",
    "browsingContext.contextDestroyed",
    "browsingContext.navigationStarted",
    "browsingContext.navigationCommitted",
    "browsingContext.domContentLoaded",
    "browsingContext.load",
    "browsingContext.fragmentNavigated",
    "browsingContext.historyUpdated",
    "browsingContext.navigationFailed",
    "browsingContext.navigationAborted",
    "browsingContext.downloadWillBegin",
    "browsingContext.downloadEnd",
    "browsingContext.userPromptOpened",
    "browsingContext.userPromptClosed",
    "script.realmCreated",
    "script.realmDestroyed",
    "script.message",
    "log.entryAdded",
    "network.authRequired",
    "network.beforeRequestSent",
    "network.fetchError",
    "network.responseStarted",
    "network.responseCompleted",
    "input.fileDialogOpened",
    "bluetooth.requestDevicePromptUpdated",
    "bluetooth.gattConnectionAttempted",
    "bluetooth.characteristicEventGenerated",
    "bluetooth.descriptorEventGenerated",
];

fn event_names(p: &V) -> Result<BTreeSet<String>> {
    let mut expanded = BTreeSet::new();
    for name in strings(p, "events")? {
        let mut found = false;
        for full in EVENTS {
            if *full == name
                || full
                    .split_once('.')
                    .is_some_and(|(domain, _)| domain == name)
            {
                expanded.insert((*full).to_owned());
                found = true;
            }
        }
        if !found {
            return Err(invalid("event name"));
        }
    }
    Ok(expanded)
}

impl Connection {
    fn subscribe(&mut self, b: &mut Browser, p: &V, views: &[View], remove: bool) -> Result<V> {
        if remove && p.get("subscriptions").is_some() {
            let ids = strings(p, "subscriptions")?;
            if !ids.iter().all(|id| self.subscriptions.contains_key(id)) {
                return Err(invalid("subscription"));
            }
            for id in ids {
                self.subscriptions.remove(&id);
            }
            return Ok(json!({}));
        }
        let events = event_names(p)?;
        let mut contexts = BTreeSet::new();
        let mut users = BTreeSet::new();
        if p.get("contexts").is_some() && p.get("userContexts").is_some() {
            return Err(invalid("scope"));
        }
        if p.get("contexts").is_some() {
            for id in strings(p, "contexts")? {
                contexts.insert(view(views, &id)?.tab.clone());
            }
        }
        if p.get("userContexts").is_some() {
            for id in strings(p, "userContexts")? {
                user(b, &id)?;
                users.insert(id);
            }
        }
        if remove {
            for event in &events {
                if !self
                    .subscriptions
                    .values()
                    .any(|s| s.events.contains(event) && s.users == users && s.contexts == contexts)
                {
                    return Err(invalid("unsubscribed event"));
                }
            }
            for sub in self
                .subscriptions
                .values_mut()
                .filter(|s| s.contexts == contexts && s.users == users)
            {
                sub.events.retain(|key| !events.contains(key));
            }
            // A subscription id remains valid until explicitly removed.
            return Ok(json!({}));
        }
        for item in views {
            if !users.is_empty() && !users.contains(&item.user)
                || !contexts.is_empty() && !contexts.contains(&item.tab)
            {
                continue;
            }
            for name in ["browsingContext.contextCreated", "script.realmCreated"] {
                if !events.contains(name)
                    || self.subscriptions.values().any(|s| {
                        s.events.contains(name)
                            && (s.contexts.is_empty() || s.contexts.contains(&item.tab))
                            && (s.users.is_empty() || s.users.contains(&item.user))
                    })
                {
                    continue;
                }
                let params = if name.starts_with("script.") {
                    item.realm_info()
                } else {
                    let mut info = item.describe(views, 0, true);
                    info["hasPlannedNavigation"] = false.into();
                    info
                };
                self.events
                    .push(json!({"type":"event","method":name,"params":params}));
                if name == "script.realmCreated" {
                    let root = item.realm();
                    for (id, (owner, sandbox)) in &self.sandboxes {
                        if owner == &root {
                            let mut info = item.realm_info();
                            info["sandbox"] = sandbox.clone().into();
                            info["realm"] = id.clone().into();
                            self.events
                                .push(json!({"type":"event","method":name,"params":info}));
                        }
                    }
                }
            }
        }
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|e| fault("unknown error", e.to_string()))?;
        bytes[6] = bytes[6] & 0x0f | 0x40;
        bytes[8] = bytes[8] & 0x3f | 0x80;
        let hex = format!("{:032x}", u128::from_be_bytes(bytes));
        let id = format!(
            "{}-{}-{}-{}-{}",
            &hex[..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..]
        );
        self.subscriptions.insert(
            id.clone(),
            Subscription {
                events,
                contexts,
                users,
            },
        );
        Ok(json!({"subscription":id}))
    }

    fn create(&mut self, b: &mut Browser, p: &V, views: &[View]) -> Result<V> {
        let kind = string(p, "type")?;
        if !matches!(kind, "tab" | "window") {
            return Err(invalid("type"));
        }
        let background = flag(p, "background", false)?;
        let reference = optional(p, "referenceContext")?
            .map(|id| view(views, id))
            .transpose()?;
        if reference.is_some_and(|item| item.parent.is_some()) {
            return Err(invalid("referenceContext"));
        }
        let user_id = optional(p, "userContext")?
            .or_else(|| reference.map(|v| v.user.as_str()))
            .unwrap_or("default");
        let group = user(b, user_id)?;
        if reference.is_some_and(|v| v.user != user_id) {
            return Err(invalid("referenceContext"));
        }
        let prior = b.current.clone();
        let owner = reference.map_or(
            if self.focused.is_empty() {
                &prior
            } else {
                &self.focused
            },
            |view| &view.tab,
        );
        let window = if kind == "tab" {
            self.tab_window.get(owner).cloned()
        } else {
            None
        };
        // A new context starts with the session's device defaults, even
        // when the active tab has an independent viewport override.
        let previous = (b.config.width, b.config.height, b.config.scale);
        if let Some((w, h, scale)) = self.default_viewport {
            (b.config.width, b.config.height, b.config.scale) = (w, h, scale);
        }
        let created = b.create("about:blank", group);
        (b.config.width, b.config.height, b.config.scale) = previous;
        let id = created?;
        if let Some(window) = window {
            self.tab_window.insert(id.clone(), window);
        }
        if let Some(settings) = self.preferences.get(group) {
            let size = settings["size"].as_array().map(|v| {
                (
                    v[0].as_u64().unwrap_or(1280) as u32,
                    v[1].as_u64().unwrap_or(720) as u32,
                )
            });
            let scale = settings["scale"].as_f64().map(|v| v as f32);
            if size.is_some() || scale.is_some() {
                viewport(b, &id, size, scale)?;
            }
            if let Some(behavior) = settings.get("unhandledPromptBehavior") {
                super::handle_prompts(b, behavior, false)?;
            }
        }
        if background && !prior.is_empty() {
            b.switch(&prior)?;
        } else {
            self.focused = id.clone();
        }
        Ok(json!({"context":id,"userContext":user_id}))
    }

    fn set_viewport(&mut self, b: &mut Browser, p: &V, views: &[View]) -> Result<V> {
        let size = match p.get("viewport") {
            Some(V::Null) => self.default_viewport.map(|(w, h, _)| (w, h)),
            Some(v) => {
                let width = uint(&v["width"], "width")?;
                let height = uint(&v["height"], "height")?;
                if width == 0 || height == 0 || width > 8192 || height > 8192 {
                    return Err(fault("unsupported operation", "Unsupported viewport size"));
                }
                Some((width as u32, height as u32))
            }
            None => None,
        };
        let scale = match p.get("devicePixelRatio") {
            None => None,
            Some(V::Null) => self.default_viewport.map(|(_, _, s)| s),
            Some(n) => Some(
                n.as_f64()
                    .filter(|v| v.is_finite() && *v > 0.0 && *v <= 8.0)
                    .ok_or_else(|| invalid("devicePixelRatio"))? as f32,
            ),
        };
        if p.get("userContexts").is_none() {
            view(views, string(p, "context")?)?;
        }
        if p.get("userContexts").is_some() {
            if p.get("context").is_some() {
                return Err(invalid("viewport scope"));
            }
            let groups = strings(p, "userContexts")?;
            for id in &groups {
                user(b, id)?;
            }
            for item in views
                .iter()
                .filter(|v| v.frame.0 == 0 && groups.contains(&v.user))
            {
                viewport(b, &item.tab, size, scale)?;
            }
            for id in &groups {
                let key = user(b, id)?.to_owned();
                let data = self.preferences.entry(key).or_insert_with(|| json!({}));
                if let Some((w, h)) = size {
                    data["size"] = json!([w, h]);
                }
                if let Some(s) = scale {
                    data["scale"] = s.into();
                }
            }
        } else {
            let item = view(views, string(p, "context")?)?;
            if item.parent.is_some() {
                return Err(invalid("context"));
            }
            viewport(b, &item.tab, size, scale)?;
        }
        Ok(json!({}))
    }

    fn contexts(&mut self, t: &mut Tools, method: &str, p: &V, views: &[View]) -> Result<V> {
        let b = &mut t.browser;
        match method {
            "browsingContext.getTree" => {
                let depth = p
                    .get("maxDepth")
                    .map(|v| uint(v, "maxDepth"))
                    .transpose()?
                    .unwrap_or(MAX_SAFE);
                let contexts = if let Some(root) = optional(p, "root")? {
                    vec![view(views, root)?.describe(views, depth, true)]
                } else {
                    views
                        .iter()
                        .filter(|item| item.parent.is_none())
                        .map(|v| v.describe(views, depth, true))
                        .collect()
                };
                return Ok(json!({"contexts":contexts}));
            }
            "browsingContext.create" => return self.create(b, p, views),
            "browsingContext.stopScreencast" => {
                string(p, "screencast")?;
                return Err(fault("no such screencast", "No active screencast"));
            }
            "browsingContext.setViewport" => return self.set_viewport(b, p, views),
            _ => {}
        }
        let item = view(views, string(p, "context")?)?;
        let top = item.parent.is_none();
        match method {
            "browsingContext.startScreencast" => events::start_screencast(p, top),
            "browsingContext.handleUserPrompt" => {
                if self.unloads.contains_key(&item.id) {
                    return self.answer_unload(b, item, p, views);
                }
                self.handle_prompt(b, item, p)
            }
            "browsingContext.locateNodes" => self.locate(b, p, item, views),
            "browsingContext.captureScreenshot" => {
                item.select(b)?;
                self.screenshot(b, p, item, views)
            }
            "browsingContext.print" => {
                if !top {
                    return Err(invalid("context"));
                }
                item.select(b)?;
                Ok(json!({"data":capture::print(b,p)?}))
            }
            "browsingContext.activate" => {
                if !top {
                    return Err(invalid("context"));
                }
                item.select(b)?;
                self.focused = item.tab.clone();
                Ok(json!({}))
            }
            "browsingContext.close" => {
                if !top {
                    return Err(invalid("context"));
                }
                let prompt = flag(p, "promptUnload", false)?;
                if prompt {
                    item.select(b)?;
                    let action = unload::Pending::close(b.id("close-"), item);
                    if self.confirm_unload(t, item, views, action)? {
                        return Ok(json!({}));
                    }
                }
                let b = &mut t.browser;
                if item.frame.0 != 0 {
                    item.select(b)?;
                    b.tab_mut()?.live()?.close_popup(item.frame)?;
                    return Ok(json!({}));
                }
                if prompt {
                    item.select(b)?;
                    super::handle_prompts(b, &t.webdriver.prompt_behavior, true)?;
                }
                b.close(&item.tab)?;
                Ok(json!({}))
            }
            "browsingContext.navigate" | "browsingContext.reload" => {
                if !matches!(
                    optional(p, "wait")?,
                    None | Some("interactive" | "complete" | "none")
                ) {
                    return Err(invalid("wait"));
                }
                flag(p, "ignoreCache", false)?;
                let target = if method.ends_with("navigate") {
                    let url = string(p, "url")?;
                    url::Url::parse(url)
                        .map_err(|_| invalid("url"))?
                        .to_string()
                } else {
                    item.url.clone()
                };
                item.select(b)?;
                let id = b.id("nav-");
                let event = |url: &str| {
                    json!({"context":item.id,"navigation":id,"url":url,
                    "userContext":item.user,"timestamp":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64})
                };
                if method.ends_with("navigate")
                    && target.contains('#')
                    && target.split('#').next() == item.url.split('#').next()
                {
                    let tab = b.tab_mut()?;
                    let page = tab.live()?;
                    page.eval(&format!("location.href={}", json!(target)))
                        .map_err(crate::page::script_error)?;
                    page.follow_navigations()
                        .map_err(crate::page::script_error)?;
                    tab.url = page.url();
                    self.emit("browsingContext.fragmentNavigated", item, event(&target));
                    return Ok(json!({"url":target,"navigation":id}));
                }
                self.emit("browsingContext.navigationStarted", item, event(&target));
                let action = unload::Pending::navigation(
                    id,
                    item,
                    target,
                    method.ends_with("reload"),
                    matches!(p["wait"].as_str(), Some("interactive" | "complete")),
                );
                if self.confirm_unload(t, item, views, action.clone())? {
                    return Ok(json!({}));
                }
                self.commit_navigation(&mut t.browser, item, action)
            }
            "browsingContext.traverseHistory" => {
                let delta = sint(&p["delta"], "delta")?;
                if delta == 0 {
                    return Ok(json!({}));
                }
                if !top {
                    return Err(invalid("context"));
                }
                item.select(b)?;
                if super::traverse_live(b, delta)? {
                    return Ok(json!({}));
                }
                let history = b.navigation_history();
                let index = history["currentIndex"].as_i64().unwrap_or(0) + delta;
                if index < 0 || index >= history["entries"].as_array().map_or(0, Vec::len) as i64 {
                    return Err(fault("no such history entry", "No entry at this offset"));
                }
                b.move_to(index as usize)?;
                Ok(json!({}))
            }
            _ => Err(fault("unknown command", method)),
        }
    }
}

impl Connection {
    fn command(&mut self, t: &mut Tools, method: &str, p: &V) -> Result<V> {
        if !self.initialized {
            initialize(&mut t.browser);
            t.browser.ensure_tab()?;
            self.focused = t.browser.current.clone();
            self.default_viewport = Some((
                t.browser.config.width,
                t.browser.config.height,
                t.browser.config.scale,
            ));
            self.initialized = true;
        }
        self.recorded_history.clear();
        let views = self.views(&t.browser);
        let result = match method {
            "session.subscribe" | "session.unsubscribe" => {
                self.subscribe(&mut t.browser, p, &views, method == "session.unsubscribe")
            }
            _ if method.starts_with("bluetooth.") => {
                self.bluetooth(&mut t.browser, method, p, &views)
            }
            _ if method.starts_with("network.") => {
                self.network_command(&mut t.browser, method, p, &views)
            }
            _ if method.starts_with("emulation.")
                || method == "userAgentClientHints.setClientHintsOverride" =>
            {
                self.settings.command(&mut t.browser, method, p, &views)
            }
            "webExtension.install" | "webExtension.uninstall" => events::extension(method, p),
            "permissions.setPermission" => emulation::permission(&t.browser, p),
            "storage.setCookie" | "storage.getCookies" | "storage.deleteCookies" => {
                self.storage(&mut t.browser, method, p, &views)
            }
            "session.end" | "browser.close" => Ok(json!({})),
            "script.evaluate" | "script.callFunction" | "script.disown" => {
                self.run_script(&mut t.browser, method, p, &views)
            }
            "input.setFiles" => self.set_files(&mut t.browser, p, &views),
            "input.performActions" | "input.releaseActions" => {
                self.input_command(t, method, p, &views)
            }
            "script.addPreloadScript" => preload::add(&mut t.browser, p, &views),
            "script.removePreloadScript" => preload::remove(&mut t.browser, p),
            "script.getRealms" => {
                let context = optional(p, "context")?
                    .map(|s| view(&views, s))
                    .transpose()?;
                let kind = optional(p, "type")?;
                if !matches!(
                    kind,
                    None | Some(
                        "window"
                            | "dedicated-worker"
                            | "shared-worker"
                            | "service-worker"
                            | "worker"
                            | "audio-worklet"
                            | "paint-worklet"
                            | "worklet"
                    )
                ) {
                    return Err(invalid("realm type"));
                }
                let mut realms: Vec<_> = views
                    .iter()
                    .filter(|v| {
                        kind.is_none_or(|s| s == "window") && context.is_none_or(|a| a.id == v.id)
                    })
                    .map(View::realm_info)
                    .collect();
                for (id, (root, name)) in &self.sandboxes {
                    if let Some(v) = views.iter().find(|v| v.realm() == *root)
                        && kind.is_none_or(|k| k == "window")
                        && context.is_none_or(|c| c.id == v.id)
                    {
                        let mut info = v.realm_info();
                        info["realm"] = id.clone().into();
                        info["sandbox"] = name.clone().into();
                        realms.push(info);
                    }
                }
                Ok(json!({"realms":realms}))
            }
            _ if method.starts_with("browser.") => self.browser(&mut t.browser, method, p, &views),
            _ if method.starts_with("browsingContext.") => self.contexts(t, method, p, &views),
            _ => Err(fault("unknown command", method)),
        };
        let after = self.views(&t.browser);
        self.discard_stale_unloads(&after);
        self.adapters
            .retain(|id, epoch| after.iter().any(|v| v.id == *id && v.epoch == *epoch));
        self.network_events(&mut t.browser, &after);
        self.sync_focus(&mut t.browser, &after);
        self.settings.refresh(&mut t.browser, &views, &after);
        self.changes(&t.browser, &views, &after);
        // Explicit navigation events are queued before the frame tree
        // diff. A parent finishes only after its newly loaded descendants.
        if let Some(index) = self.events.iter().position(|e| {
            e["method"] == "browsingContext.load" && e["params"]["context"] == p["context"]
        }) && self.events[index + 1..]
            .iter()
            .any(|e| e["method"] == "browsingContext.load")
        {
            let event = self.events.remove(index);
            self.events.push(event);
        }
        self.sandboxes
            .retain(|_, (owner, _)| after.iter().any(|v| v.realm() == *owner));
        self.sandbox_intl
            .retain(|id, _| self.sandboxes.contains_key(id));
        self.dispatch_preloads(&mut t.browser, &views, &after);
        self.page_events(&mut t.browser, &after, &t.webdriver.prompt_behavior);
        if method.starts_with("script.") || method == "browsingContext.traverseHistory" {
            self.history_events(&views, &after);
        }
        result
    }
}

fn response(id: &V, result: Result<V>) -> V {
    match result {
        Ok(value) => json!({"type":"success","id":id,"result":value}),
        Err(err) => {
            let msg = err.to_string();
            let code = if let Some(err) = err.downcast_ref::<Fault>() {
                err.0
            } else if msg.starts_with("unsupported:") {
                "unknown command"
            } else if msg.contains("unknown tab") {
                "no such frame"
            } else if msg.starts_with("bad_request:") {
                "invalid argument"
            } else {
                "unknown error"
            };
            json!({"type":"error","id":id,"error":code,"message":msg})
        }
    }
}

fn send(socket: &mut WebSocket<TcpStream>, value: V) -> Result<()> {
    socket.send(Message::Text(value.to_string().into()))?;
    Ok(())
}

pub(super) fn serve(state: &State, r: &Request, mut socket: WebSocket<TcpStream>) -> Result<()> {
    let standalone = r.path == "/session";
    let mut session = if let Some(id) = r.path.strip_prefix("/session/") {
        Some((id.to_owned(), state.session(id).filter_wd(id)?))
    } else {
        ensure!(standalone, "Unknown BiDi endpoint");
        None
    };
    let result = (|| -> Result<()> {
        while let Ok(msg) = socket.read() {
            if msg.is_close() {
                break;
            }
            if !msg.is_text() {
                continue;
            }
            let command: V = serde_json::from_str(msg.to_text()?).unwrap_or(V::Null);
            let id = command["id"].clone();
            if uint(&id, "message id").is_err() {
                send(&mut socket, response(&V::Null, Err(invalid("message id"))))?;
                continue;
            }
            let Some(method) = command["method"].as_str() else {
                send(&mut socket, response(&id, Err(invalid("method"))))?;
                continue;
            };
            let params = command["params"].clone();
            if !params.is_object() {
                send(&mut socket, response(&id, Err(invalid("params"))))?;
                continue;
            }
            if method == "session.status" {
                let value = json!({"ready":session.is_none()&&state.can_accept_session(),"message":"Crowser"});
                send(&mut socket, response(&id, Ok(value)))?;
                continue;
            }
            if method == "session.new" {
                let init = (|| -> Result<V> {
                    if session.is_some() {
                        return Err(fault("session not created", "A session already exists"));
                    }
                    let caps = capabilities::negotiate(&params)
                        .map_err(|e| invalid(&e.to_string()))?
                        .ok_or_else(|| fault("session not created", "No matching capabilities"))?;
                    let (name, actor) = state
                        .new_session("wd-")
                        .map_err(|e| fault("session not created", e.to_string()))?;
                    let behavior = caps["unhandledPromptBehavior"].clone();
                    let timeouts = caps["timeouts"].clone();
                    if let Err(e) = actor.call(move |t| {
                        t.webdriver.prompt_behavior = behavior;
                        t.webdriver.timeouts = timeouts;
                        V::Null
                    }) {
                        state.remove(&name);
                        return Err(fault("session not created", e.to_string()));
                    }
                    let result = json!({"sessionId":name,"capabilities":caps});
                    session = Some((name, actor));
                    Ok(result)
                })();
                send(&mut socket, response(&id, init))?;
                continue;
            }
            let Some((key, _)) = &session else {
                send(
                    &mut socket,
                    response(
                        &id,
                        Err(fault("invalid session id", "Create a session first")),
                    ),
                )?;
                continue;
            };
            let Ok(actor) = state.session(key).filter_wd(key) else {
                send(
                    &mut socket,
                    response(
                        &id,
                        Err(fault("invalid session id", "This session has ended")),
                    ),
                )?;
                break;
            };
            let end = matches!(method, "session.end" | "browser.close");
            let method = method.to_owned();
            let output = actor.call(move |t| {
                let mut connection = std::mem::take(&mut t.webdriver.connection);
                // Addressing a BiDi context must not switch the Classic
                // session's selected window or reset its current frame.
                let classic_window = (!standalone).then(|| t.browser.current.clone());
                let result = connection.command(t, &method, &params);
                if let Some(nav) = connection.deferred_navigation.take() {
                    connection.navigation_replies.insert(nav, id);
                } else if let Some(task) = connection.pending_script.take() {
                    connection.waiting.push((id, task));
                } else {
                    connection.events.push(response(&id, result));
                }
                // Header overrides can release a fetch in the same turn.
                connection.poll_scripts(&mut t.browser);
                if let Some(tab) = classic_window {
                    if t.browser.switch(&tab).is_err() {
                        // The selected window may have been closed via BiDi.
                        t.browser.current.clear();
                    } else if let Some(frame) = t.webdriver.frame
                        && let Ok(page) = t.browser.tab_mut().and_then(crate::page::Tab::live)
                    {
                        let _ = page.select_inspector_frame(frame);
                    }
                }
                let messages = std::mem::take(&mut connection.events);
                t.webdriver.connection = connection;
                V::Array(messages)
            })?;
            if let V::Array(messages) = output {
                for message in messages {
                    send(&mut socket, message)?;
                }
            }
            if end {
                state.remove(key);
                break;
            }
        }
        Ok(())
    })();
    if standalone && let Some((id, _)) = session {
        state.remove(&id);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_follow_the_json_number_domain() {
        for bad in [
            V::Null,
            json!(true),
            json!("0"),
            json!(1.25),
            json!(MAX_SAFE + 1),
        ] {
            assert_eq!(
                fault_code(&uint(&bad, "size").unwrap_err()),
                Some("invalid argument")
            );
            assert!(sint(&bad, "offset").is_err());
        }
        assert_eq!(uint(&json!(2.0), "size").unwrap(), 2);
        assert_eq!(uint(&json!(MAX_SAFE), "size").unwrap(), MAX_SAFE);
        assert!(uint(&json!(-1), "size").is_err());
        assert_eq!(sint(&json!(-2.0), "offset").unwrap(), -2);
    }

    #[test]
    fn classic_errors_distinguish_state_from_interactability() {
        use catpaw_engine::page::ActionError;
        use catpaw_web::input::InputError;
        for (error, expected) in [
            (InputError::Disabled, "invalid element state"),
            (InputError::NotEditable, "invalid element state"),
            (InputError::NotVisible, "element not interactable"),
            (InputError::OutOfReach, "element not interactable"),
        ] {
            let e = anyhow::Error::new(ActionError::Input(error));
            assert_eq!(fault_code(&e), Some(expected));
        }
    }
}
