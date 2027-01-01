//! WebDriver Classic and BiDi project a shared browser session onto two transports.
mod capabilities;
#[path = "accessibility/computed.rs"]
mod computed;
mod elements;
mod protocol;
mod remote;
mod webauthn;
use crate::{
    browser::Browser,
    job::Job,
    page::quote,
    read::{self, tag},
    server::{Request, Response, State},
    tools::Tools,
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use catpaw_dom::{NodeId, xpath};
use catpaw_web::{agent, input};
pub(crate) use protocol::Preload;
use serde_json::{Value as V, json};
use std::{
    net::TcpStream,
    time::{Duration, Instant},
};
use tungstenite::WebSocket;
enum Navigation {
    Goto(String),
    Travel(isize),
}

impl Navigation {
    fn run(self, browser: &mut Browser) -> Result<()> {
        match self {
            Self::Goto(url) => browser.goto(&url, None),
            Self::Travel(0) => browser.travel(0),
            Self::Travel(delta) => {
                if traverse_live(browser, delta as i64)? {
                    return Ok(());
                }
                let history = browser.navigation_history();
                let index = history["currentIndex"].as_i64().unwrap_or(0) + delta as i64;
                if index >= 0
                    && (index as usize) < history["entries"].as_array().map_or(0, Vec::len)
                {
                    browser.move_to(index as usize)?;
                }
                Ok(())
            }
        }
    }
}

// The live engine owns joint session history (including subframes). The
// browser's navigation list additionally contains previous top-level loads.
fn traverse_live(b: &mut Browser, delta: i64) -> Result<bool> {
    let Ok(delta) = i32::try_from(delta) else {
        return Ok(false);
    };
    let tab = b.tab_mut()?;
    let page = tab.live()?;
    let snapshot = |page: &catpaw_engine::Page| {
        page.frames()
            .into_iter()
            .map(|frame| {
                let entry = page
                    .frame_state(frame.id)
                    .map(|state| (state.epoch, state.document_history().index));
                (frame.id, frame.url, entry)
            })
            .collect::<Vec<_>>()
    };
    let before = snapshot(page);
    page.traverse_history(delta)?;
    let changed = snapshot(page) != before;
    tab.url = page.url();
    Ok(changed)
}

pub(crate) struct Session {
    timeouts: V,
    prompt_behavior: V,
    authenticators: webauthn::Store,
    frame: Option<catpaw_engine::FrameId>,
    gpc: bool,
    // The browser drops its node bindings on navigation. WebDriver still
    // distinguishes previously issued references from unknown identifiers.
    issued: std::collections::HashMap<String, (String, catpaw_engine::FrameId)>,
    strict_files: bool,
    defer_loads: bool,
    pending: Option<Navigation>,
    connection: protocol::Connection,
    inputs: protocol::actions::Inputs,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            timeouts: json!({"implicit":0,"pageLoad":300000,"script":30000}),
            prompt_behavior: "dismiss and notify".into(),
            authenticators: webauthn::Store::default(),
            frame: None,
            gpc: false,
            issued: Default::default(),
            strict_files: false,
            defer_loads: false,
            pending: None,
            connection: protocol::Connection::default(),
            inputs: protocol::actions::Inputs::default(),
        }
    }
}

impl Session {
    fn remember(&mut self, b: &Browser, value: &V) {
        match value {
            V::Object(fields) => {
                for (key, v) in fields {
                    if let Some(id) = v.as_str()
                        && ((key == ELEMENT && b.node(id).is_ok())
                            || (key == remote::SHADOW && b.shadow(id).is_ok()))
                    {
                        self.issued.entry(id.to_owned()).or_insert_with(|| {
                            (
                                b.current.clone(),
                                self.frame.unwrap_or_else(|| b.root_frame()),
                            )
                        });
                    } else {
                        self.remember(b, v);
                    }
                }
            }
            V::Array(items) => {
                for v in items {
                    self.remember(b, v);
                }
            }
            _ => {}
        }
    }

    fn navigate(&mut self, browser: &mut Browser, nav: Navigation) -> Result<()> {
        self.frame = None;
        if self.defer_loads {
            self.pending = Some(nav);
            return Ok(());
        }
        if self.timeouts["pageLoad"] == 0 {
            bail!("timeout: page load timeout is zero");
        }
        nav.run(browser)?;
        self.connection.restore_display(browser)
    }

    pub(crate) fn finish_pending(&mut self, browser: &mut Browser) {
        if let Some(nav) = self.pending.take() {
            let _ = nav
                .run(browser)
                .and_then(|_| self.connection.restore_display(browser));
        }
    }
}

const ELEMENT: &str = "element-6066-11e4-a52e-4f735466cecf";
fn fail(code: &str, message: &str) -> V {
    json!({"error":code,"message":message,"stacktrace":""})
}
pub fn request(state: &State, r: &Request) -> Result<Response> {
    let method = r.method.clone();
    let path = r.path.trim_matches('/');
    let failure =
        |status, code: &str, msg: &str| Ok(Response::json(status, json!({"value":fail(code,msg)})));
    if path == "status" {
        if method != "GET" {
            return failure(405, "unknown method", "GET required");
        }
        return Ok(Response::json(
            200,
            json!({"value":{"ready":state.can_accept_session(),"message":"Crowser"}}),
        ));
    }
    let params = match r.data() {
        Ok(params) if method != "POST" || (params.is_object() && !r.body.is_empty()) => params,
        _ => return failure(400, "invalid argument", "Expected a JSON object"),
    };
    if path == "session" {
        if method != "POST" {
            return failure(405, "unknown method", "POST required");
        }
        let mut caps = match capabilities::negotiate(&params) {
            Ok(Some(caps)) => caps,
            Ok(None) => return failure(500, "session not created", "No matching capabilities"),
            Err(e) => return failure(400, "invalid argument", &e.to_string()),
        };
        let (id, actor) = match state.new_session("wd-") {
            Ok(pair) => pair,
            Err(e) => return failure(500, "session not created", &e.to_string()),
        };
        if caps["webSocketUrl"] == true {
            caps["webSocketUrl"] = state.ws(&format!("/session/{id}")).into()
        }
        let options = caps.clone();
        let result = actor.call(move |tools| {
            tools.webdriver.timeouts = options["timeouts"].clone();
            tools.webdriver.prompt_behavior = options["unhandledPromptBehavior"].clone();
            // Browser::goto attaches the context's permission store to
            // observed pages, including Classic-only sessions.
            tools.browser.config.observe_http = true;
            if options.get("webSocketUrl").is_some() {
                protocol::initialize(&mut tools.browser);
            }
            // Session creation is independent of the requested navigation timeout.
            if let Err(error) = tools.browser.ensure_tab() {
                return fail("session not created", &error.to_string());
            }
            if let Err(e) = tools
                .webdriver
                .connection
                .restore_display(&mut tools.browser)
            {
                return fail("session not created", &e.to_string());
            }
            tools.webdriver.strict_files = options["strictFileInteractability"] == true;
            tools.webdriver.defer_loads = options["pageLoadStrategy"] == "none";
            let job = &mut tools.browser.config;
            job.timeout_ms = page_timeout(&tools.webdriver.timeouts);
            job.wait_until = if options["pageLoadStrategy"] == "eager" {
                "domcontentloaded"
            } else {
                "load"
            }
            .into();
            V::Null
        });
        match result {
            Ok(v) if v.is_null() => {}
            other => {
                state.remove(&id);
                let error = other.unwrap_or_else(|e| fail("session not created", &e.to_string()));
                return Ok(Response::json(500, json!({"value":error})));
            }
        }
        return Ok(Response::json(
            200,
            json!({"value":{"sessionId":id,"capabilities":caps}}),
        ));
    }
    let mut seg = path.split('/');
    seg.next();
    let id = seg.next().unwrap_or("");
    let Ok(actor) = state.session(id).filter_wd(id) else {
        return Ok(Response::json(
            404,
            json!({"value":fail("invalid session id","No such WebDriver session")}),
        ));
    };
    let rest = seg.collect::<Vec<_>>().join("/");
    if rest.is_empty() && method == "DELETE" {
        state.remove(id);
        return Ok(Response::json(200, json!({"value":null})));
    }
    let close_window = rest == "window" && method == "DELETE";
    let reply = actor.call(move |tools| match classic(tools, &method, &rest, &params) {
        Ok(v) => {
            tools.webdriver.remember(&tools.browser, &v);
            json!([200, v])
        }
        Err(e) => {
            let msg = e.to_string();
            let (s, code) = if let Some(code) = protocol::fault_code(&e) {
                let status = match code {
                    "move target out of bounds"
                    | "timeout"
                    | "unable to set cookie"
                    | "unable to capture screen"
                    | "unsupported operation"
                    | "unknown error" => 500,
                    "no such element"
                    | "no such node"
                    | "no such frame"
                    | "unknown command"
                    | "stale element reference"
                    | "no such cookie"
                    | "no such window" => 404,
                    _ => 400,
                };
                (status, code)
            } else if msg.starts_with("no such window:") {
                (404, "no such window")
            } else if msg.starts_with("no such shadow root:") {
                (404, "no such shadow root")
            } else if msg.starts_with("detached shadow root:") {
                (404, "detached shadow root")
            } else if msg.starts_with("script timeout:") {
                (500, "script timeout")
            } else if msg.starts_with("no such alert:") {
                (404, "no such alert")
            } else if msg.starts_with("no such frame:") {
                (404, "no such frame")
            } else if msg.starts_with("element not interactable:") {
                (400, "element not interactable")
            } else if msg.starts_with("invalid selector") {
                (400, "invalid selector")
            } else if msg.starts_with("invalid argument:") {
                (400, "invalid argument")
            } else if let Some(text) = msg.strip_prefix("unexpected alert open:") {
                let mut error = fail("unexpected alert open", "A dialog is open");
                error["data"] = json!({"text":text});
                return json!([500, error]);
            } else if msg.contains("stale") || msg.contains("detached") {
                (404, "stale element reference")
            } else if msg.contains("no_such_element") {
                (404, "no such element")
            } else if msg.contains("script_error") {
                (500, "javascript error")
            } else if msg.contains("timeout") {
                (500, "timeout")
            } else if msg.contains("unsupported") {
                (404, "unknown command")
            } else {
                (400, "invalid argument")
            };
            json!([s, fail(code, &msg)])
        }
    })?;
    if close_window && reply[0] == 200 && reply[1].as_array().is_some_and(Vec::is_empty) {
        state.remove(id);
    }
    Ok(Response::json(
        reply[0].as_u64().unwrap_or(500) as _,
        json!({"value":reply[1]}),
    ))
}
trait DriverSession<T> {
    fn filter_wd(self, id: &str) -> Result<T>;
}
impl<T> DriverSession<T> for Result<T> {
    fn filter_wd(self, id: &str) -> Result<T> {
        ensure!(
            id.len() == 36
                && id.bytes().enumerate().all(|(i, c)| {
                    if matches!(i, 8 | 13 | 18 | 23) {
                        c == b'-'
                    } else {
                        c.is_ascii_hexdigit()
                    }
                }),
            "not_found: unknown session"
        );
        self
    }
}
fn locate(
    browser: &mut Browser,
    node: Option<NodeId>,
    by: &str,
    value: &str,
) -> Result<Vec<NodeId>> {
    if matches!(by, "link text" | "partial link text") {
        let links = browser
            .tab()?
            .with_frame_dom(|d| read::all(d, node.unwrap_or_else(|| d.document()), "a[href]"));
        return remote::matching_links(browser, links, value, by == "link text");
    }
    browser.tab()?.with_frame_dom(|dom| {
        let root = node.unwrap_or_else(|| dom.document());
        match by {
            "css selector" => {
                ensure!(
                    catpaw_style::Selectors::parse(value).is_some(),
                    "invalid selector"
                );
                Ok(read::all(dom, root, value))
            }
            "tag name" => Ok(dom
                .descendants(root)
                .filter(|&id| {
                    dom.element(id).is_some_and(|el| {
                        value == "*"
                            || if el.is_html() && !dom.document_data().is_xml {
                                tag(dom, id).eq_ignore_ascii_case(value)
                            } else {
                                tag(dom, id) == value
                            }
                    })
                })
                .collect()),
            "xpath" => {
                let expr = xpath::compile(value).map_err(|e| anyhow!("invalid selector: {e}"))?;
                let xpath::Value::Nodes(nodes) =
                    xpath::evaluate(dom, &expr, root, &Default::default())
                        .map_err(|e| anyhow!("invalid selector: {e}"))?
                else {
                    bail!("invalid selector: expected node set")
                };
                nodes
                    .into_iter()
                    .map(|n| match n {
                        xpath::XNode::Node(id) if dom.is_element(id) => Ok(id),
                        _ => bail!("invalid selector: expected elements"),
                    })
                    .collect()
            }
            _ => bail!("unknown selector strategy"),
        }
    })
}
fn element(id: &str) -> V {
    json!({(ELEMENT):id})
}
fn key(s: &str) -> &str {
    match s {
        "\u{e003}" => "Backspace",
        "\u{e004}" => "Tab",
        "\u{e006}" | "\u{e007}" | "\n" => "Enter",
        "\u{e00c}" => "Escape",
        "\u{e00d}" => "Space",
        "\u{e012}" => "ArrowLeft",
        "\u{e013}" => "ArrowUp",
        "\u{e014}" => "ArrowRight",
        "\u{e015}" => "ArrowDown",
        "\u{e017}" => "Delete",
        _ => s,
    }
}
fn page_timeout(timeouts: &V) -> u64 {
    // Preserve the protocol value. Apply the existing per-job ceiling at execution.
    timeouts["pageLoad"]
        .as_u64()
        .unwrap_or(3_600_000)
        .clamp(1, 3_600_000)
}

fn prompt_action<'a>(behavior: &'a V, kind: &str) -> &'a str {
    behavior
        .as_str()
        .or_else(|| behavior.get(kind)?.as_str())
        .or_else(|| behavior.get("default")?.as_str())
        .unwrap_or("dismiss and notify")
}

fn handle_prompts(b: &mut Browser, behavior: &V, handle_open: bool) -> Result<()> {
    let page = b.tab_mut()?.live()?;
    let state = page.state();
    if state.dialog_callback.borrow().is_none() {
        let policy = behavior.clone();
        *state.dialog_callback.borrow_mut() = Some(std::rc::Rc::new(move |kind, _, default| {
            use catpaw_engine::DialogAnswer;
            if !prompt_action(&policy, kind).starts_with("accept") || kind == "alert" {
                DialogAnswer::Dismissed
            } else if kind == "prompt" {
                DialogAnswer::Text(default.to_owned())
            } else {
                DialogAnswer::Accepted
            }
        }));
    }
    if handle_open {
        let mut dialogs = state.dialogs.borrow_mut();
        if let Some(dialog) = dialogs.last().cloned() {
            let action = prompt_action(behavior, dialog.kind);
            if action != "ignore" {
                dialogs.pop();
            }
            if action == "ignore" || action.ends_with("notify") {
                bail!("unexpected alert open:{}", dialog.message);
            }
        }
    }
    Ok(())
}

// A window opened by script has a top-level browsing context, even
// though its engine Page is shared with the opener. Use its BiDi context
// id for the Classic handle, and register it with Browser for selection,
// navigation and closing. Never expose ordinary child frames here.
fn window_handles(b: &mut Browser) -> Vec<String> {
    let mut handles = b.tabs.keys().cloned().collect::<Vec<_>>();
    for (tab, content) in &b.tabs {
        let crate::page::Content::Live(page) = &content.content else {
            continue;
        };
        for frame in page.frames().into_iter().filter(|f| f.popup) {
            let handle = protocol::context_id(tab, frame.id);
            let parent =
                protocol::context_id(tab, frame.parent.unwrap_or(catpaw_engine::FrameId(0)));
            let opener = page
                .frame_state(frame.id)
                .and_then(|s| s.frames.opener())
                .map(|_| parent.clone());
            b.groups.insert(
                handle.clone(),
                b.groups.get(tab).cloned().unwrap_or_default(),
            );
            b.popups.insert(
                handle.clone(),
                crate::browser::Auxiliary {
                    tab: tab.clone(),
                    frame: frame.id,
                    opener,
                    parent,
                },
            );
            handles.push(handle);
        }
    }
    b.popups.retain(|id, _| {
        let live = handles.contains(id);
        if !live {
            b.groups.remove(id);
        }
        live
    });
    handles
}

fn classic(tools: &mut Tools, method: &str, path: &str, p: &V) -> Result<V> {
    let b = &mut tools.browser;
    let parts: Vec<_> = path.split('/').collect();
    let s = |k: &str| p[k].as_str().unwrap_or_default();
    if let ["webauthn", "authenticator", tail @ ..] = parts.as_slice() {
        return tools.webdriver.authenticators.command(b, method, tail, p);
    }
    let needs_window = !matches!(
        (method, parts.as_slice()),
        ("POST", ["window"]) | (_, ["window", "handles"]) | (_, ["timeouts"])
    );
    if b.popups.contains_key(&b.current) && !window_handles(b).contains(&b.current) {
        b.current.clear();
    }
    if needs_window && b.current.is_empty() {
        bail!("no such window: the current window is closed");
    }
    // The engine falls back to the parent when an iframe is removed. Classic
    // must remember the discarded selection until an explicit switch.
    let needs_frame = !matches!(
        (method, parts.as_slice()),
        (
            _,
            ["window", ..]
                | ["alert", _]
                | ["title"]
                | ["screenshot"]
                | ["print"]
                | ["back"]
                | ["forward"]
                | ["frame", "parent"]
        ) | ("POST", ["url"])
    ) && !(path == "frame" && p["id"].is_null());
    if needs_window
        && needs_frame
        && let Some(id) = tools.webdriver.frame
    {
        b.tab_mut()?
            .live()?
            .select_inspector_frame(id)
            .context("no such window: frame was discarded")?;
    }
    if needs_window && !matches!(parts.as_slice(), ["alert", _]) {
        handle_prompts(
            b,
            &tools.webdriver.prompt_behavior,
            !(method == "GET" && path == "window"),
        )?;
    }
    if let [kind @ ("element" | "shadow"), id, _, ..] = parts.as_slice()
        && let Some((tab, frame)) = tools.webdriver.issued.get(*id)
        && *tab == b.current
        && *frame == tools.webdriver.frame.unwrap_or_else(|| b.root_frame())
    {
        if *kind == "shadow" && id.starts_with('s') && b.shadow(id).is_err() {
            bail!("detached shadow root: no longer attached");
        }
        if *kind == "element" && id.starts_with('e') && b.node(id).is_err() {
            bail!("stale element reference: no longer attached");
        }
    }
    match (method, parts.as_slice()) {
        ("GET" | "POST", ["privacy"]) => {
            if method == "POST" {
                tools.webdriver.gpc = p["gpc"].as_bool().ok_or_else(|| protocol::invalid("gpc"))?;
            }
            return Ok(json!({"gpc":tools.webdriver.gpc}));
        }
        ("POST", ["permissions"]) => {
            let mut options = p.clone();
            let page = b.tab_mut()?.live()?;
            options["origin"] = page
                .url_of(page.current_frame())
                .context("no such window: missing document")?
                .origin()
                .ascii_serialization()
                .into();
            let group = b.group();
            options["userContext"] = if group.is_empty() {
                "default".into()
            } else {
                group.into()
            };
            protocol::permission(b, &options)?;
        }
        ("POST", ["url"]) => {
            let url = p["url"]
                .as_str()
                .context("invalid argument: expected a URL")?;
            ensure!(
                url::Url::parse(url).is_ok(),
                "invalid argument: invalid URL"
            );
            tools
                .webdriver
                .navigate(b, Navigation::Goto(url.to_owned()))?;
        }
        ("GET", ["url"]) if b.popups.contains_key(&b.current) => {
            let frame = b.root_frame();
            return Ok(b
                .tab_mut()?
                .live()?
                .url_of(frame)
                .context("no such window: closed")?
                .to_string()
                .into());
        }
        (_, ["title"]) if b.popups.contains_key(&b.current) => {
            let frame = b.root_frame();
            let state = b
                .tab_mut()?
                .live()?
                .frame_state(frame)
                .context("no such window: closed")?;
            return Ok(read::title(&state.dom.borrow()).into());
        }
        ("GET", ["url"]) => return Ok(b.tab()?.url.as_str().into()),
        (_, ["title"]) => return Ok(b.tab()?.title().into()),
        ("GET", ["source"]) => {
            let source = b.tab()?.with_frame_dom(|dom| {
                dom.children(dom.document())
                    .find(|&n| dom.is_element(n))
                    .map(|n| catpaw_dom::to_html(dom, n, false))
                    .unwrap_or_default()
            });
            return Ok(source.into());
        }
        (_, ["back"]) => tools.webdriver.navigate(b, Navigation::Travel(-1))?,
        (_, ["forward"]) => tools.webdriver.navigate(b, Navigation::Travel(1))?,
        (_, ["refresh"]) => tools.webdriver.navigate(b, Navigation::Travel(0))?,
        ("POST", ["timeouts"]) => {
            tools.webdriver.timeouts = capabilities::timeouts(&tools.webdriver.timeouts, p)
                .context("invalid argument: invalid timeouts")?;
            b.config.timeout_ms = page_timeout(&tools.webdriver.timeouts);
        }
        ("GET", ["timeouts"]) => return Ok(tools.webdriver.timeouts.clone()),
        ("GET", ["window"]) => return Ok(b.current.clone().into()),
        ("POST", ["window"]) => {
            let handle = p["handle"]
                .as_str()
                .context("invalid argument: handle must be a string")?;
            if !b.tabs.contains_key(handle) {
                window_handles(b);
            }
            b.switch(handle).context("no such window: unknown handle")?;
            tools.webdriver.frame = None;
            let root = b.root_frame();
            b.tab_mut()?.live()?.select_inspector_frame(root)?;
            if let Some(device) = b.devices.get(handle) {
                if let Some(w) = device["width"].as_u64() {
                    b.config.width = w as u32;
                }
                if let Some(h) = device["height"].as_u64() {
                    b.config.height = h as u32;
                }
            }
        }
        ("DELETE", ["window"]) => {
            b.close(&b.current.clone())?;
            // WebDriver leaves the closed context selected until the client switches.
            b.current.clear();
            return Ok(json!(window_handles(b)));
        }
        ("GET", ["window", "handles"]) => return Ok(json!(window_handles(b))),
        ("POST", ["window", "new"]) => {
            ensure!(
                p["type"].is_null() || p["type"].is_string(),
                "invalid argument: type must be a string or null"
            );
            return tools.webdriver.connection.new_window(b, p);
        }
        ("GET", ["window", action @ "rect"])
        | (
            "POST",
            [
                "window",
                action @ ("rect" | "maximize" | "minimize" | "fullscreen"),
            ],
        ) => {
            return tools
                .webdriver
                .connection
                .classic_window(b, method, action, p);
        }
        (_, ["element", "active"]) => {
            let node = {
                let t = b.tab_mut()?.live()?;
                let state = t
                    .frame_state(t.current_frame())
                    .context("no such window: closed frame")?;
                agent::focused(state)
                    .or_else(|| {
                        let dom = state.dom.borrow();
                        read::first(&dom, dom.document(), "body")
                    })
                    .context("no_such_element: no body")?
            };
            return Ok(element(&b.bind(node)));
        }
        ("GET", ["element", id, "shadow"]) => return remote::root(b, id),
        ("POST", ["element" | "elements"])
        | ("POST", ["element" | "shadow", _, "element" | "elements"]) => {
            ensure!(
                matches!(
                    p["using"].as_str(),
                    Some("css selector" | "xpath" | "tag name" | "link text" | "partial link text")
                ) && p["value"].is_string(),
                "invalid argument: expected selector strings"
            );
            let end = Instant::now()
                + Duration::from_millis(tools.webdriver.timeouts["implicit"].as_u64().unwrap_or(0));
            let list = loop {
                let base = match parts.as_slice() {
                    ["element", id, _] => Some(b.node(id)?),
                    ["shadow", id, _] => Some(b.shadow(id)?),
                    _ => None,
                };
                let found = locate(b, base, s("using"), s("value"))?;
                if !found.is_empty() || Instant::now() >= end {
                    break found;
                }
                b.tab_mut()?.advance(30);
                std::thread::sleep(Duration::from_millis(10));
            };
            if path.ends_with("elements") {
                return Ok(V::Array(
                    list.into_iter().map(|n| element(&b.bind(n))).collect(),
                ));
            }
            return Ok(element(
                &b.bind(
                    *list
                        .first()
                        .context("no_such_element: no matching element")?,
                ),
            ));
        }
        ("POST", ["execute", mode @ ("sync" | "async")]) => {
            ensure!(
                p["args"].is_array() && p["script"].is_string(),
                "invalid argument: expected script and args"
            );
            return remote::execute_timed(
                b,
                p,
                *mode == "async",
                tools.webdriver.timeouts["script"].as_u64(),
            );
        }
        (_, ["screenshot"]) => {
            return Ok(STANDARD.encode(b.tab()?.snapshot(&b.config)?.bytes).into());
        }
        ("POST", ["print"]) => return Ok(protocol::capture::print(b, p)?.into()),
        ("POST", ["frame", "parent"]) => {
            let root = b.root_frame();
            let page = b.tab_mut()?.live()?;
            if let Some(frame) = tools.webdriver.frame.take()
                && page.frame_state(frame).is_some()
            {
                page.select_inspector_frame(frame)?;
                let parent = page.select_parent_frame();
                tools.webdriver.frame = (parent != root).then_some(parent);
            } else {
                page.select_inspector_frame(root)?;
            }
        }
        ("POST", ["frame"]) => {
            let frame = p.get("id").context("invalid argument: missing frame id")?;
            let root = b.root_frame();
            let target = if frame.is_null() {
                root
            } else if let Some(id) = frame[ELEMENT].as_str() {
                let node = b.node(id)?;
                let page = b.tab_mut()?.live()?;
                page.frames()
                    .iter()
                    .find(|f| f.parent == Some(page.current_frame()) && f.element == Some(node))
                    .map(|f| f.id)
                    .context("no such frame: expected a live frame element")?
            } else {
                let index = u16::try_from(protocol::uint(frame, "frame index")?)
                    .map_err(|_| protocol::invalid("frame index"))?;
                *remote::child_frames(b)?
                    .get(index as usize)
                    .context("no such frame: unknown index")?
            };
            b.tab_mut()?
                .live()?
                .select_inspector_frame(target)
                .context("no such frame: closed")?;
            tools.webdriver.frame = (target != root).then_some(target);
        }
        ("GET" | "DELETE", ["cookie"] | ["cookie", _]) | ("POST", ["cookie"]) => {
            return protocol::storage::classic(b, method, parts.get(1).copied(), p);
        }
        (_, ["element", id, command, tail @ ..]) => {
            let node = b.node(id)?;
            let sel = b.selector(id)?;
            let expr = "el";
            let k = tail.first().copied().unwrap_or("");
            let j = Job {
                selector: sel.clone(),
                ..b.config.clone()
            };
            match *command {
                "text" => return elements::text(b, node, &j, tools.webdriver.frame.is_some()),
                "name" => {
                    return Ok(b.tab()?.with_frame_dom(|d| {
                        let local = tag(d, node);
                        match d.element(node).and_then(|e| e.name.prefix.as_ref()) {
                            Some(prefix) => V::String(format!("{prefix}:{local}")),
                            None => local.into(),
                        }
                    }));
                }
                "computedrole" => {
                    return Ok(b.tab()?.with_frame_dom(|d| computed::role(d, node).into()));
                }
                "computedlabel" => return Ok(computed::label(b.tab()?, node).into()),
                "attribute" => {
                    return Ok(b.tab()?.with_frame_dom(|d| elements::attribute(d, node, k)));
                }
                "property" => {
                    return remote::read_element(b, node, &format!("{expr}[{}]", quote(k)));
                }
                "css" => {
                    return remote::read_element(
                        b,
                        node,
                        &format!("getComputedStyle({expr}).getPropertyValue({})", quote(k)),
                    );
                }
                "displayed" => {
                    return remote::read_element(
                        b,
                        node,
                        &format!(
                            "({expr}.getClientRects().length>0&&getComputedStyle({expr}).visibility!=='hidden')"
                        ),
                    );
                }
                "enabled" => {
                    return Ok(b
                        .tab()?
                        .with_frame_dom(|d| elements::enabled(d, node).into()));
                }
                "selected" => {
                    return remote::read_element(
                        b,
                        node,
                        &format!("!!({expr}.checked||{expr}.selected)"),
                    );
                }
                "rect" => {
                    return remote::read_element(
                        b,
                        node,
                        &format!(
                            "(r=>({{x:r.x+scrollX,y:r.y+scrollY,width:r.width,height:r.height}}))({expr}.getBoundingClientRect())"
                        ),
                    );
                }
                "click" => elements::click(b, node)?,
                "clear" => elements::clear(b, node)?,
                "value" => elements::send_keys(
                    b,
                    node,
                    protocol::string(p, "text")?,
                    tools.webdriver.strict_files,
                )?,
                "screenshot" => return protocol::capture::element(b, node),
                _ => bail!("unsupported: element command"),
            }
        }
        ("POST", ["actions"]) => tools.webdriver.inputs.classic(b, p)?,
        ("DELETE", ["actions"]) => tools.webdriver.inputs.release(b)?,
        ("GET", ["alert", cmd @ "text"])
        | ("POST", ["alert", cmd @ ("text" | "accept" | "dismiss")]) => {
            let text = (*cmd == "text" && method == "POST")
                .then(|| protocol::string(p, "text"))
                .transpose()?;
            let page = b.tab_mut()?.live()?;
            let mut dialogs = page.state().dialogs.borrow_mut();
            let dialog = dialogs
                .last_mut()
                .context("no such alert: no dialog open")?;
            if let Some(text) = text {
                ensure!(
                    dialog.kind == "prompt",
                    "element not interactable: dialog has no text field"
                );
                // Keep edits on this prompt so a BiDi client can accept it
                // without supplying a second copy of the text.
                dialog.answer = catpaw_engine::DialogAnswer::Text(text.to_owned());
            } else if *cmd == "text" {
                return Ok(dialog.message.clone().into());
            } else {
                dialogs.pop();
            }
        }
        _ => bail!("unsupported: WebDriver command {path}"),
    }
    b.sync();
    Ok(V::Null)
}
pub fn bidi(state: &State, r: &Request, socket: WebSocket<TcpStream>) -> Result<()> {
    protocol::serve(state, r, socket)
}
