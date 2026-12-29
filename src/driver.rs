//! WebDriver Classic and BiDi project a shared browser session onto two transports.
mod capabilities;
use crate::{
    browser::{Browser, name_of, role_of},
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
use serde_json::{Value as V, json};
use std::{
    net::TcpStream,
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket};
enum Navigation {
    Goto(String),
    Travel(isize),
}

impl Navigation {
    fn run(self, browser: &mut Browser) -> Result<()> {
        match self {
            Self::Goto(url) => browser.goto(&url, None),
            Self::Travel(delta) => browser.travel(delta),
        }
    }
}

pub(crate) struct Session {
    timeouts: V,
    prompt_behavior: V,
    strict_files: bool,
    defer_loads: bool,
    pending: Option<Navigation>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            timeouts: json!({"implicit":0,"pageLoad":300000,"script":30000}),
            prompt_behavior: "dismiss and notify".into(),
            strict_files: false,
            defer_loads: false,
            pending: None,
        }
    }
}

impl Session {
    fn navigate(&mut self, browser: &mut Browser, nav: Navigation) -> Result<()> {
        if self.defer_loads {
            self.pending = Some(nav);
            return Ok(());
        }
        if self.timeouts["pageLoad"] == 0 {
            bail!("timeout: page load timeout is zero");
        }
        nav.run(browser)
    }

    pub(crate) fn finish_pending(&mut self, browser: &mut Browser) {
        if let Some(nav) = self.pending.take() {
            let _ = nav.run(browser);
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
            // Session creation is independent of the requested navigation timeout.
            if let Err(error) = tools.browser.ensure_tab() {
                return fail("session not created", &error.to_string());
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
        Ok(v) => json!([200, v]),
        Err(e) => {
            let msg = e.to_string();
            let (s, code) = if msg.starts_with("no such window:") {
                (404, "no such window")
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
fn locate(browser: &mut Browser, root: Option<&str>, by: &str, value: &str) -> Result<Vec<NodeId>> {
    let node = root.map(|r| browser.node(r)).transpose()?;
    browser.tab()?.with_frame_dom(|dom| {
        let root = node.unwrap_or_else(|| dom.document());
        match by {
            "css selector" | "tag name" => {
                ensure!(
                    catpaw_style::Selectors::parse(value).is_some(),
                    "invalid selector"
                );
                Ok(read::all(dom, root, value))
            }
            "id" | "name" => Ok(read::all(dom, root, &format!("[{by}={}]", quote(value)))),
            "class name" => Ok(read::all(dom, root, &format!("[class~={}]", quote(value)))),
            "link text" | "partial link text" => Ok(read::all(dom, root, "a[href]")
                .into_iter()
                .filter(|&n| {
                    let text = read::collapse(&dom.text_content(n));
                    if by == "link text" {
                        text == value
                    } else {
                        text.contains(value)
                    }
                })
                .collect()),
            "xpath" => {
                let expr = xpath::compile(value).map_err(|e| anyhow!("{e}"))?;
                let xpath::Value::Nodes(nodes) =
                    xpath::evaluate(dom, &expr, root, &Default::default())
                        .map_err(|e| anyhow!("{e}"))?
                else {
                    bail!("expected node set")
                };
                Ok(nodes
                    .into_iter()
                    .filter_map(|n| match n {
                        xpath::XNode::Node(id) if dom.is_element(id) => Some(id),
                        _ => None,
                    })
                    .collect())
            }
            _ => bail!("unknown selector strategy"),
        }
    })
}
fn element(id: &str) -> V {
    json!({(ELEMENT):id})
}
fn js_arg(b: &Browser, arg: &V) -> Result<String> {
    if let Some(id) = arg[ELEMENT].as_str() {
        return Ok(format!(
            "document.querySelector({})",
            quote(&b.selector(id)?)
        ));
    }
    if let Some(list) = arg.as_array() {
        return Ok(format!(
            "[{}]",
            list.iter()
                .map(|x| js_arg(b, x))
                .collect::<Result<Vec<_>>>()?
                .join(",")
        ));
    }
    Ok(arg.to_string())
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

fn classic(tools: &mut Tools, method: &str, path: &str, p: &V) -> Result<V> {
    let b = &mut tools.browser;
    let parts: Vec<_> = path.split('/').collect();
    let s = |k: &str| p[k].as_str().unwrap_or_default();
    let needs_window = !matches!(
        (method, parts.as_slice()),
        ("POST", ["window"]) | (_, ["window", "handles"]) | (_, ["timeouts"])
    );
    if needs_window && b.current.is_empty() {
        bail!("no such window: the current window is closed");
    }
    if needs_window && !matches!(parts.as_slice(), ["alert", _]) {
        handle_prompts(
            b,
            &tools.webdriver.prompt_behavior,
            !matches!(parts.as_slice(), ["window"]),
        )?;
    }
    match (method, parts.as_slice()) {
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
        ("GET", ["url"]) => return Ok(b.tab()?.url.as_str().into()),
        (_, ["title"]) => return Ok(b.tab()?.title().into()),
        (_, ["source"]) => {
            return b
                .tab()?
                .with_frame_dom(|dom| read::html(dom, &b.config).map(Into::into));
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
            b.switch(handle).context("no such window: unknown handle")?;
            b.tab_mut()?.live()?.select_top_frame();
        }
        ("DELETE", ["window"]) => {
            b.close(&b.current.clone())?;
            // WebDriver leaves the closed context selected until the client switches.
            b.current.clear();
            return Ok(json!(b.tabs.keys().collect::<Vec<_>>()));
        }
        ("GET", ["window", "handles"]) => return Ok(json!(b.tabs.keys().collect::<Vec<_>>())),
        ("POST", ["window", "new"]) => {
            ensure!(
                p["type"].is_null() || p["type"].is_string(),
                "invalid argument: type must be a string or null"
            );
            let previous = b.current.clone();
            let id = b.create("about:blank", "")?;
            b.switch(&previous)?;
            return Ok(json!({"handle":id,"type":"tab"}));
        }
        (_, ["window", "rect" | "maximize" | "minimize" | "fullscreen"]) => {
            let w = p["width"]
                .as_u64()
                .unwrap_or(b.config.width as u64)
                .clamp(1, 8000) as u32;
            let h = p["height"]
                .as_u64()
                .unwrap_or(b.config.height as u64)
                .clamp(1, 8000) as u32;
            b.config.width = w;
            b.config.height = h;
            return Ok(json!({"width":w,"height":h,"x":0,"y":0}));
        }
        (_, ["element", "active"]) => {
            let node = {
                let t = b.tab_mut()?.live()?;
                agent::focused(t.state())
                    .or_else(|| read::first(&t.dom(), t.dom().document(), "body"))
                    .context("no_such_element: no body")?
            };
            return Ok(element(&b.bind(node)));
        }
        (_, ["element" | "elements"]) | (_, ["element", _, "element" | "elements"]) => {
            let base = if parts.len() == 3 {
                Some(parts[1])
            } else {
                None
            };
            let end = Instant::now()
                + Duration::from_millis(tools.webdriver.timeouts["implicit"].as_u64().unwrap_or(0));
            let list = loop {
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
            let args = js_arg(b, &p["args"])?;
            let script = s("script");
            let call = if *mode == "async" {
                format!(
                    "new Promise(resolve=>{{(function(){{{script}\n}}).apply(null,[...{args},resolve])}})"
                )
            } else {
                format!("(function(){{{script}\n}}).apply(null,{args})")
            };
            let v=b.tab_mut()?.eval(&format!("Promise.resolve({call}).then(v=>v instanceof Element?{{__crowserElement:Array.from(document.querySelectorAll('*')).indexOf(v)}}:v)"))?;
            if let Some(i) = v["__crowserElement"].as_u64()
                && let Some(n) = b.tab()?.with_frame_dom(|d| {
                    d.descendants(d.document())
                        .filter(|&n| d.is_element(n))
                        .nth(i as usize)
                })
            {
                return Ok(element(&b.bind(n)));
            }
            return Ok(v);
        }
        (_, ["screenshot"]) => {
            return Ok(STANDARD.encode(b.tab()?.snapshot(&b.config)?.bytes).into());
        }
        (_, ["print"]) => {
            let mut j = b.config.clone();
            j.landscape = s("orientation") == "landscape";
            j.print_background = p["background"] == true;
            if let (Some(w), Some(h)) = (p["page"]["width"].as_f64(), p["page"]["height"].as_f64())
            {
                j.paper = format!("{w}cmx{h}cm")
            }
            return Ok(STANDARD.encode(crate::pdf::print(b.tab()?, &j)?).into());
        }
        (_, ["frame", "parent"]) => {
            b.tab_mut()?.live()?.select_parent_frame();
        }
        ("POST", ["frame"]) => {
            let frame = p.get("id").context("invalid argument: missing frame id")?;
            if frame.is_null() {
                b.tab_mut()?.live()?.select_top_frame()
            } else {
                let sel = if let Some(id) = p["id"][ELEMENT].as_str() {
                    b.selector(id)?
                } else {
                    let index = frame
                        .as_u64()
                        .filter(|i| *i <= u16::MAX as u64)
                        .context("invalid argument: frame index must be an unsigned short")?;
                    let nodes = locate(b, None, "css selector", "iframe,frame")?;
                    let n = *nodes
                        .get(index as usize)
                        .context("no such frame: unknown index")?;
                    b.tab()?.with_frame_dom(|d| crate::browser::path(d, n))
                };
                b.tab_mut()?
                    .live()?
                    .select_frame(&sel)
                    .context("no such frame: not a live frame")?;
            }
        }
        ("GET", ["cookie"]) => return b.cookie_list(),
        ("GET", ["cookie", name]) => {
            return b
                .cookie_list()?
                .as_array()
                .and_then(|a| a.iter().find(|v| v["name"] == *name))
                .cloned()
                .context("no_such_element: cookie");
        }
        ("POST", ["cookie"]) => b.set_cookies(&json!([p["cookie"]]))?,
        ("DELETE", ["cookie", ..]) => {
            let values = b.cookie_list()?;
            b.tab_mut()?.live()?.net().client().cookies().clear();
            if let Some(name) = parts.get(1) {
                b.set_cookies(&V::Array(
                    values
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|v| v["name"] != *name)
                        .cloned()
                        .collect(),
                ))?
            }
        }
        (_, ["element", id, command, tail @ ..]) => {
            let node = b.node(id)?;
            let sel = b.selector(id)?;
            let expr = format!("document.querySelector({})", quote(&sel));
            let k = tail.first().copied().unwrap_or("");
            let j = Job {
                selector: sel.clone(),
                ..b.config.clone()
            };
            match *command{
                "text"=>return b.tab()?.read("text",&j),
                "name"=>return Ok(b.tab()?.with_frame_dom(|d|tag(d,node).into())),
                "computedrole"=>return Ok(b.tab()?.with_frame_dom(|d|role_of(d,node).into())),
                "computedlabel"=>return Ok(b.tab()?.with_frame_dom(|d|name_of(d,node).into())),
                "attribute"=>return Ok(b.tab()?.with_frame_dom(|d|json!(d.attr(node,k)))),
                "property"=>return b.tab_mut()?.eval(&format!("{expr}[{}]",quote(k))),
                "css"=>return b.tab_mut()?.eval(&format!("getComputedStyle({expr}).getPropertyValue({})",quote(k))),
                "displayed"=>return b.tab_mut()?.eval(&format!("({expr}.getClientRects().length>0&&getComputedStyle({expr}).visibility!=='hidden')")),
                "enabled"=>return b.tab_mut()?.eval(&format!("!{expr}.disabled")),
                "selected"=>return b.tab_mut()?.eval(&format!("!!({expr}.checked||{expr}.selected)")),
                "rect"=>return b.tab_mut()?.eval(&format!("(r=>({{x:r.x,y:r.y,width:r.width,height:r.height}}))({expr}.getBoundingClientRect())")),
                "click"=>b.tab_mut()?.live()?.click(&sel)?,
                "clear"=>b.tab_mut()?.live()?.fill(&sel,"")?,
                "value"=>{
                    ensure!(p["text"].is_string(), "invalid argument: expected text");
                    if tools.webdriver.strict_files && b.tab()?.with_frame_dom(|d|
                            tag(d,node) == "input" && d.attr(node,"type").is_some_and(|t|t.eq_ignore_ascii_case("file"))) {
                        let visible = b.tab_mut()?.eval(&format!("(el=>!el.disabled&&el.getClientRects().length>0&&getComputedStyle(el).visibility==='visible')({expr})"))?;
                        ensure!(visible == true, "element not interactable: file input");
                    }
                    let page=b.tab_mut()?.live()?;
                    page.focus(&sel)?;
                    for c in s("text").chars(){let ch=c.to_string();if key(&ch)!=ch{page.press(key(&ch))?}else{page.type_text(&ch)?}}
                }
                "screenshot"=>return Ok(STANDARD.encode(b.tab()?.snapshot(&j)?.bytes).into()),
                _=>bail!("unsupported: element command")
            }
        }
        ("POST", ["actions"]) => perform(b, &p["actions"])?,
        ("DELETE", ["actions"]) => {}
        (_, ["alert", cmd]) => {
            let page = b.tab_mut()?.live()?;
            let dialog = page
                .state()
                .dialogs
                .borrow()
                .last()
                .cloned()
                .context("no such alert: no dialog open")?;
            if *cmd == "text" && method == "GET" {
                return Ok(dialog.message.into());
            }
            page.state().dialogs.borrow_mut().pop();
        }
        _ => bail!("unsupported: WebDriver command {path}"),
    }
    b.sync();
    Ok(V::Null)
}
fn perform(b: &mut Browser, actions: &V) -> Result<()> {
    let mut pos = (0., 0.);
    for source in actions.as_array().into_iter().flatten() {
        for a in source["actions"].as_array().into_iter().flatten() {
            let page = b.tab_mut()?.live()?;
            let frame = page.current_frame();
            match a["type"].as_str().unwrap_or_default() {
                "keyDown" => {
                    let k = a["value"].as_str().unwrap_or_default();
                    page.press(key(k))?
                }
                "pointerMove" => {
                    pos = (
                        a["x"].as_f64().unwrap_or(0.) as f32,
                        a["y"].as_f64().unwrap_or(0.) as f32,
                    );
                    if let Some(id) = a["origin"][ELEMENT].as_str() {
                        let n = b.node(id)?;
                        if let Some((x, y, w, h)) =
                            agent::element_rect(b.tab_mut()?.live()?.state(), n)
                        {
                            pos.0 += x + w / 2.;
                            pos.1 += y + h / 2.
                        }
                    }
                    b.tab_mut()?
                        .live()?
                        .input_in(frame, |cx| Ok(input::pointer_move(cx, pos.0, pos.1)))?;
                }
                "pointerUp" => {
                    page.input_in(frame, |cx| Ok(input::click_at(cx, pos.0, pos.1)))?;
                }
                "scroll" => {
                    page.input_in(frame, |cx| {
                        agent::scroll_by(
                            cx,
                            a["deltaX"].as_f64().unwrap_or_default() as _,
                            a["deltaY"].as_f64().unwrap_or_default() as _,
                        );
                        Ok(())
                    })?;
                }
                "pause" => b
                    .tab_mut()?
                    .advance(a["duration"].as_u64().unwrap_or_default().min(60_000)),
                _ => {}
            }
        }
    }
    Ok(())
}
fn remote(v: &V) -> V {
    match v {
        V::Null => json!({"type":"null"}),
        V::Bool(_) => json!({"type":"boolean","value":v}),
        V::Number(_) => json!({"type":"number","value":v}),
        V::String(_) => json!({"type":"string","value":v}),
        V::Array(a) => json!({"type":"array","value":a.iter().map(remote).collect::<Vec<_>>()}),
        V::Object(m) => {
            json!({"type":"object","value":m.iter().map(|(k,v)|json!([k,remote(v)])).collect::<Vec<_>>()})
        }
    }
}
fn bidi_cmd(t: &mut Tools, name: &str, p: &V) -> Result<V> {
    let b = &mut t.browser;
    b.ensure_tab()?;
    if let Some(id) = p["context"].as_str().or(p["target"]["context"].as_str()) {
        b.switch(id)?
    }
    match name {
        "session.status" => Ok(json!({"ready":true,"message":"Crowser"})),
        "session.subscribe" => Ok(json!({"subscription":b.id("sub-")})),
        "session.unsubscribe" | "session.end" | "browser.close" => Ok(json!({})),
        "browsingContext.getTree" => Ok(
            json!({"contexts":b.tabs.iter().map(|(id,t)|json!({"context":id,"url":t.url.as_str(),"children":[],"parent":null,"userContext":"default","clientWindow":"1","originalOpener":null})).collect::<Vec<_>>()}),
        ),
        "browsingContext.create" => Ok(json!({"context":b.create("about:blank","")?})),
        "browsingContext.close" => {
            b.close(&b.current.clone())?;
            Ok(json!({}))
        }
        "browsingContext.navigate" | "browsingContext.reload" => {
            if name.ends_with("navigate") {
                b.goto(p["url"].as_str().context("URL required")?, None)?
            } else {
                b.travel(0)?
            }
            Ok(json!({"navigation":b.id("nav-"),"url":b.tab()?.url.as_str()}))
        }
        "browsingContext.traverseHistory" => {
            b.travel(p["delta"].as_i64().unwrap_or_default() as _)?;
            Ok(json!({}))
        }
        "browsingContext.captureScreenshot" => {
            Ok(json!({"data":STANDARD.encode(b.tab()?.snapshot(&b.config)?.bytes)}))
        }
        "browsingContext.print" => {
            Ok(json!({"data":STANDARD.encode(crate::pdf::print(b.tab()?,&b.config)?)}))
        }
        "browsingContext.setViewport" => {
            classic(t, "POST", "window/rect", &p["viewport"])?;
            Ok(json!({}))
        }
        "browsingContext.activate" => Ok(json!({})),
        "script.getRealms" => Ok(
            json!({"realms":b.tabs.iter().map(|(id,t)|json!({"realm":id,"context":id,"type":"window","origin":t.url.origin().ascii_serialization()})).collect::<Vec<_>>()}),
        ),
        "script.evaluate" | "script.callFunction" => {
            let expr = if let Some(e) = p["expression"].as_str() {
                e.into()
            } else {
                let args = p["arguments"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|v| v["value"].clone())
                    .collect::<Vec<_>>();
                format!(
                    "({})(...{})",
                    p["functionDeclaration"]
                        .as_str()
                        .context("function required")?,
                    json!(args)
                )
            };
            let v = b.tab_mut()?.eval(&expr)?;
            Ok(json!({"realm":b.current,"type":"success","result":remote(&v)}))
        }
        "storage.getCookies" => Ok(json!({"cookies":b.cookie_list()?,"partitionKey":{}})),
        "storage.deleteCookies" => {
            b.tab_mut()?.live()?.net().client().cookies().clear();
            Ok(json!({"partitionKey":{}}))
        }
        "input.performActions" => {
            perform(b, &p["actions"])?;
            Ok(json!({}))
        }
        "input.releaseActions" => Ok(json!({})),
        _ => bail!("unsupported: {name}"),
    }
}
pub fn bidi(state: &State, r: &Request, mut socket: WebSocket<TcpStream>) -> Result<()> {
    let (id, actor) = if let Some(id) = r.path.strip_prefix("/session/") {
        (id.to_owned(), state.session(id).filter_wd(id)?)
    } else {
        state.new_session("wd-")?
    };
    while let Ok(msg) = socket.read() {
        if msg.is_close() {
            break;
        }
        if !msg.is_text() {
            continue;
        }
        let v: V = serde_json::from_str(msg.to_text()?)?;
        let name = v["method"].as_str().unwrap_or_default().to_owned();
        let params = v["params"].clone();
        let end = matches!(name.as_str(), "session.end" | "browser.close");
        let session = id.clone();
        let resp=actor.call(move|t|{
            let answer=if name=="session.new"{Ok(json!({"sessionId":session,"capabilities":{"browserName":"crowser","browserVersion":env!("CARGO_PKG_VERSION"),"platformName":std::env::consts::OS}}))}else{bidi_cmd(t,&name,&params)};
            match answer{Ok(result)=>json!({"type":"success","id":v["id"],"result":result}),Err(e)=>json!({"type":"error","id":v["id"],"error":"unknown command","message":e.to_string()})}
        })?;
        socket.send(Message::Text(resp.to_string().into()))?;
        if end {
            state.remove(&id);
            break;
        }
    }
    if r.path == "/session" {
        state.remove(&id)
    }
    Ok(())
}
