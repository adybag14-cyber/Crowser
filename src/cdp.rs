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
use catpaw_web::{agent, input};
use serde_json::{Value as V, json};
use std::{
    collections::{HashMap, HashSet},
    net::TcpStream,
    time::Instant,
};
use tungstenite::{Message, WebSocket};

const PRODUCT: &str = "Chrome/135.0.0.0";
pub fn discovery(state: &State, r: &Request) -> Result<Response> {
    let url = state.ws("/devtools/browser/crowser");
    let value = match r.path.trim_end_matches('/') {
        "/json/version" => {
            json!({"Browser":PRODUCT,"Protocol-Version":"1.3","User-Agent":crate::job::UA,"webSocketDebuggerUrl":url})
        }
        "/json" | "/json/list" => {
            if state.opts.no_first_page {
                json!([])
            } else {
                json!([{"type":"page","title":"","id":"tab-1","url":"about:blank","webSocketDebuggerUrl":state.ws("/devtools/page/tab-1")}])
            }
        }
        "/json/protocol" => {
            json!({"version":{"major":"1","minor":"3"},"domains":(["Browser","Page","Target","Runtime","Network","DOM","Input","Storage","Emulation"].map(|d|json!({"domain":d})))} )
        }
        _ => bail!("not_found: unknown discovery endpoint"),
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
struct Connection {
    b: Browser,
    events: Vec<V>,
    sid: String,
    attached: HashMap<String, String>,
    discover: bool,
    auto: bool,
    runtimes: HashSet<String>,
    worlds: HashMap<String, Vec<String>>,
    loaders: HashMap<String, String>,
    scripts: HashMap<String, (String, String)>,
    start: Instant,
    responses: HashMap<String, String>,
    mouse: (f32, f32),
    end: bool,
    trace: bool,
    intercepts: HashMap<String, V>,
    pending: HashMap<String, Paused>,
    enabled: HashSet<String>,
    browser_sessions: HashSet<String>,
}
impl Connection {
    fn new(state: &State) -> Result<Self> {
        let opts = &state.opts;
        let mut b = Browser::new(opts.private(), opts.allow_local_files);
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
            b.create(opts.start_url.as_deref().unwrap_or("about:blank"), "")?;
        }
        Ok(Self {
            b,
            events: vec![],
            sid: String::new(),
            attached: HashMap::new(),
            discover: false,
            auto: false,
            runtimes: HashSet::new(),
            worlds: HashMap::new(),
            loaders: HashMap::new(),
            scripts: HashMap::new(),
            start: Instant::now(),
            responses: HashMap::new(),
            mouse: (0., 0.),
            end: false,
            trace: opts.tools.trace,
            intercepts: HashMap::new(),
            pending: HashMap::new(),
            enabled: HashSet::new(),
            browser_sessions: HashSet::new(),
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
        self.send(
            &parent,
            "Target.attachedToTarget",
            json!({"sessionId":sid,"targetInfo":self.info(id),"waitingForDebugger":waiting}),
        );
        sid
    }
    fn release_session(&mut self, sid: &str) {
        self.runtimes.remove(sid);
        self.worlds.remove(sid);
        self.intercepts.remove(sid);
        self.browser_sessions.remove(sid);
        self.pending.retain(|_, p| p.sid != sid);
        self.enabled.retain(|key| {
            key.split_once(':')
                .is_none_or(|(session, _)| session != sid)
        });
    }
    fn close(&mut self, id: &str) -> Result<()> {
        self.b.close(id)?;
        let sessions: Vec<_> = self
            .attached
            .iter()
            .filter(|(_, v)| *v == id)
            .map(|(k, _)| k.clone())
            .collect();
        for sid in sessions {
            self.attached.remove(&sid);
            self.release_session(&sid);
            self.root(
                "Target.detachedFromTarget",
                json!({"sessionId":sid,"targetId":id}),
            )
        }
        self.root("Target.targetDestroyed", json!({"targetId":id}));
        Ok(())
    }
    fn frame(&self) -> Result<V> {
        let id = &self.b.current;
        let t = self.b.tab()?;
        Ok(
            json!({"id":id,"loaderId":self.loaders.get(id).unwrap_or(id),"url":t.url.as_str(),"domainAndRegistry":t.url.host_str().unwrap_or_default(),"securityOrigin":t.url.origin().ascii_serialization(),"mimeType":"text/html","secureContextType":if t.url.scheme()=="https"{"Secure"}else{"InsecureScheme"},"crossOriginIsolatedContextType":"NotIsolated","gatedAPIFeatures":[]}),
        )
    }
    fn context(&mut self, world: &str, id: usize) -> Result<()> {
        let data = json!({"context":{"id":id,"origin":self.b.tab()?.url.origin().ascii_serialization(),"name":world,"uniqueId":self.b.id("execution-"),"auxData":{"isDefault":id==1,"type":if id==1{"default"}else{"isolated"},"frameId":self.b.current}}});
        self.event("Runtime.executionContextCreated", data);
        Ok(())
    }
    fn contexts(&mut self) -> Result<()> {
        self.context("", 1)?;
        let names = self.worlds.get(&self.sid).cloned().unwrap_or_default();
        for (i, name) in names.iter().enumerate() {
            self.context(name, i + 2)?
        }
        Ok(())
    }
    fn lifecycle(&mut self, loader: &str, name: &str) {
        self.event("Page.lifecycleEvent",json!({"frameId":self.b.current,"loaderId":loader,"name":name,"timestamp":self.timestamp()}));
    }
    fn started(&mut self, url: &str) -> Result<(String, String)> {
        let frame = self.b.current.clone();
        let loader = self.b.id("load-");
        self.loaders.insert(frame.clone(), loader.clone());
        self.event("Page.frameStartedLoading", json!({"frameId":frame}));
        let ts = self.timestamp();
        let req = json!({"url":url,"method":"GET","headers":{},"initialPriority":"VeryHigh","referrerPolicy":"strict-origin-when-cross-origin"});
        self.event("Network.requestWillBeSent",json!({"requestId":loader,"loaderId":loader,"frameId":frame,"documentURL":url,"request":req,"timestamp":ts,"wallTime":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs_f64(),"initiator":{"type":"other"},"type":"Document","redirectHasExtraInfo":false}));
        Ok((frame, loader))
    }
    fn navigate(&mut self, url: &str, html: Option<String>) -> Result<V> {
        if html.is_none()
            && let Ok(mut target) = url::Url::parse(url)
        {
            let mut old = self.b.tab()?.url.clone();
            let frag = target.fragment().map(str::to_string);
            target.set_fragment(None);
            old.set_fragment(None);
            if old == target && frag.is_some() {
                self.b
                    .tab_mut()?
                    .eval(&format!("history.pushState(null,'',{})", quote(url)))?;
                self.b.visit(url);
                self.event(
                    "Page.navigatedWithinDocument",
                    json!({"frameId":self.b.current,"url":url,"navigationType":"fragment"}),
                );
                return Ok(json!({"frameId":self.b.current,"isDownload":false}));
            }
        }
        let (frame, loader) = self.started(url)?;
        let result = self.b.goto(url, html);
        self.finished(frame, loader, result)
    }
    fn finished(&mut self, frame: String, loader: String, result: Result<()>) -> Result<V> {
        if let Err(e) = result {
            self.event("Network.loadingFailed",json!({"requestId":loader,"timestamp":self.timestamp(),"type":"Document","errorText":e.to_string()}));
            self.event("Page.frameStoppedLoading", json!({"frameId":frame}));
            return Ok(json!({"frameId":frame,"loaderId":loader,"errorText":e.to_string()}));
        }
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
        self.event("Network.responseReceived",json!({"requestId":loader,"loaderId":loader,"frameId":frame,"timestamp":self.timestamp(),"type":"Document","response":resp,"hasExtraInfo":false}));
        self.event("Runtime.executionContextsCleared", json!({}));
        self.lifecycle(&loader, "init");
        self.event(
            "Page.frameNavigated",
            json!({"frame":self.frame()?,"type":"Navigation"}),
        );
        if self.runtimes.contains(&self.sid) {
            self.contexts()?
        }
        self.event(
            "Network.loadingFinished",
            json!({"requestId":loader,"timestamp":self.timestamp(),"encodedDataLength":len}),
        );
        self.event(
            "Page.domContentEventFired",
            json!({"timestamp":self.timestamp()}),
        );
        self.lifecycle(&loader, "DOMContentLoaded");
        self.lifecycle(&loader, "load");
        self.event("Page.loadEventFired", json!({"timestamp":self.timestamp()}));
        self.event("Page.frameStoppedLoading", json!({"frameId":frame}));
        self.lifecycle(&loader, "networkAlmostIdle");
        self.lifecycle(&loader, "networkIdle");
        self.root(
            "Target.targetInfoChanged",
            json!({"targetInfo":self.info(&frame)}),
        );
        Ok(json!({"frameId":frame,"loaderId":loader,"isDownload":false}))
    }
    fn remote(&mut self, src: &str, by_value: bool, wait: bool) -> Result<V> {
        let id = self.b.id("obj-");
        let script = format!(
            r#"(()=>{{
            const objects=globalThis.__crowserObjects??=Object.create(null);
            const wrap=v=>{{
              let type=typeof v;
              if (type==='undefined')return {{type}};
              if (v===null)return {{type:'object',subtype:'null',value:null,description:'null'}};
              if (type==='bigint')return {{type,unserializableValue:String(v)+'n',description:String(v)+'n'}};
              if (type==='number'&&!Number.isFinite(v))return {{type,unserializableValue:String(v),description:String(v)}};
              if (!['function','object','symbol'].includes(type)||{by_value})return {{type,value:v}};
              objects['{id}']=v;
              const className=v?.constructor?.name??'Object';
              const subtype=Array.isArray(v)?'array':v instanceof Node?'node':v instanceof Promise?'promise':undefined;
              return {{type,subtype,objectId:'{id}',className,description:className}};
            }};
            const result=(0,eval)({});
            return {wait}?Promise.resolve(result).then(wrap):wrap(result);
        }})()"#,
            quote(src)
        );
        Ok(match self.b.tab_mut()?.eval(&script) {
            Ok(obj) => json!({"result":obj}),
            Err(e) => {
                json!({"result":{"type":"object","subtype":"error","description":e.to_string()},"exceptionDetails":{"exceptionId":1,"text":e.to_string(),"lineNumber":0,"columnNumber":0,"exception":{"type":"object","subtype":"error","description":e.to_string()}}})
            }
        })
    }
    fn object(id: &str) -> String {
        format!("globalThis.__crowserObjects[{}]", quote(id))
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
            "Runtime.evaluate" => return self.remote(s("expression"), by_value, wait),
            "Runtime.callFunctionOn" => {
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
                return self.remote(&expr, by_value, wait);
            }
            "Runtime.awaitPromise" => {
                return self.remote(&Self::object(s("promiseObjectId")), by_value, true);
            }
            "Runtime.getProperties" => {
                let obj = Self::object(s("objectId"));
                let names = self.b.tab_mut()?.eval(&format!("Object.keys({obj})"))?;
                let mut list = Vec::new();
                for key in names.as_array().into_iter().flatten().take(2048) {
                    let v = self.remote(&format!("{obj}[{key}]"), false, false)?;
                    list.push(json!({"name":key,"value":v["result"],"enumerable":true,"configurable":true,"isOwn":true}));
                }
                return Ok(json!({"result":list,"internalProperties":[]}));
            }
            "Runtime.releaseObject" => {
                self.b
                    .tab_mut()?
                    .eval(&format!("delete {}", Self::object(s("objectId"))))?;
            }
            "Runtime.addBinding" => {
                self.b.tab_mut()?.eval(&format!("globalThis[{}]=payload=>(globalThis.__crowserBindings??=[]).push([{},payload]);void 0",quote(s("name")),quote(s("name"))))?;
            }
            "Runtime.removeBinding" => {
                self.b
                    .tab_mut()?
                    .eval(&format!("delete globalThis[{}]", quote(s("name"))))?;
            }
            "Runtime.getHeapUsage" => {
                let bytes = self
                    .b
                    .tab()?
                    .with_dom(|d| d.len() * std::mem::size_of::<catpaw_dom::Node>());
                return Ok(json!({"usedSize":bytes,"totalSize":bytes}));
            }
            "Runtime.runIfWaitingForDebugger"
            | "Runtime.releaseObjectGroup"
            | "Runtime.discardConsoleEntries" => {}
            _ => bail!("unknown method {method}"),
        }
        Ok(json!({}))
    }
    fn command(&mut self, m: &str, p: &V) -> Result<V> {
        let s = |k: &str| p[k].as_str().unwrap_or_default();
        if let Some(id) = self.attached.get(&self.sid) {
            self.b.switch(id)?
        }
        match m {
            "Browser.getVersion" => {
                return Ok(
                    json!({"product":PRODUCT,"protocolVersion":"1.3","userAgent":self.b.config.user_agent,"revision":"Crowser","jsVersion":"Boa"}),
                );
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
                    json!({"targetInfos":self.b.tabs.keys().map(|k|self.info(k)).collect::<Vec<_>>()}),
                );
            }
            "Target.getBrowserContexts" => {
                return Ok(
                    json!({"browserContextIds":self.b.contexts.keys().filter(|id|!id.is_empty()).collect::<Vec<_>>()}),
                );
            }
            "Target.createBrowserContext" => {
                return Ok(json!({"browserContextId":self.b.context()}));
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
                    self.close(&id)?
                }
                self.b.contexts.remove(group);
            }
            "Target.setDiscoverTargets" => {
                self.discover = p["discover"] == true;
                if self.discover {
                    for id in self.b.tabs.keys().cloned().collect::<Vec<_>>() {
                        self.root("Target.targetCreated", json!({"targetInfo":self.info(&id)}))
                    }
                }
            }
            "Target.setAutoAttach" if self.sid.is_empty() => {
                self.auto = p["autoAttach"] == true;
                if self.auto {
                    for id in self.b.tabs.keys().cloned().collect::<Vec<_>>() {
                        if !self.attached.values().any(|v| v == &id) {
                            self.attach(&id, false);
                        }
                    }
                }
            }
            "Target.setAutoAttach" => {}
            "Target.attachToBrowserTarget" => {
                let id = self.b.id("browser-session-");
                self.browser_sessions.insert(id.clone());
                self.root("Target.attachedToTarget",json!({"sessionId":id,"targetInfo":self.info("browser"),"waitingForDebugger":false}));
                return Ok(json!({"sessionId":id}));
            }
            "Target.attachToTarget" => {
                let id = s("targetId");
                ensure!(self.b.tabs.contains_key(id), "no target");
                return Ok(json!({"sessionId":self.attach(id,false)}));
            }
            "Target.detachFromTarget" => {
                let id = s("sessionId");
                self.release_session(id);
                if let Some(t) = self.attached.remove(id) {
                    self.root(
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
            "Target.closeTarget" | "Page.close" => {
                let id = p["targetId"].as_str().unwrap_or(&self.b.current).to_owned();
                self.close(&id)?;
                return Ok(json!({"success":true}));
            }
            "Target.activateTarget" => self.b.switch(s("targetId"))?,
            "Page.getFrameTree" | "Page.getResourceTree" => {
                return Ok(
                    json!({"frameTree":{"frame":self.frame()?,"childFrames":[],"resources":[]}}),
                );
            }
            "Page.navigate" => return self.navigate(s("url"), None),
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
                if self.b.history_index() != index {
                    let (frame, loader) = self.started(url)?;
                    let result = self.b.move_to(index);
                    return self.finished(frame, loader, result);
                }
            }
            "Fetch.enable" => {
                self.intercepts
                    .insert(self.sid.clone(), p["patterns"].clone());
            }
            "Fetch.disable" => {
                self.intercepts.remove(&self.sid);
            }
            "Fetch.failRequest" | "Fetch.continueRequest" | "Fetch.fulfillRequest" => {
                return self.resume(m, p);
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
            "Page.setLifecycleEventsEnabled" if p["enabled"] == true => {
                let id = self.b.current.clone();
                for name in ["init", "DOMContentLoaded", "load", "networkIdle"] {
                    self.lifecycle(&id, name)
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
            _ if m.starts_with("Runtime.") => return self.runtime(m, p),
            _ => return self.page_command(m, p),
        }
        Ok(json!({}))
    }
    fn handle(&mut self, v: V) -> Vec<V> {
        self.sid = v["sessionId"].as_str().unwrap_or("").to_owned();
        let m = v["method"].as_str().unwrap_or("");
        if self.trace {
            eprintln!("cdp {} {m}", self.sid)
        }
        if !v["id"].is_number() {
            return vec![json!({"id":null,"error":{"code":-32600,"message":"Missing command id"}})];
        }
        if !self.sid.is_empty()
            && !self.attached.contains_key(&self.sid)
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
        if m == "Page.navigate" && self.intercept(&v).unwrap_or(false) {
            return std::mem::take(&mut self.events);
        }
        let tracked =
            m.starts_with("Input.") || matches!(m, "Runtime.evaluate" | "Runtime.callFunctionOn");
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
        match self.command(m, &v["params"]) {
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
                response["error"] = json!({"code":if e.to_string().starts_with("unknown method"){-32601}else{-32000},"message":e.to_string()})
            }
        }
        if let Some((url, epoch, version, root)) = before {
            self.observe(url, epoch, version, root);
        } else if matches!(m, "Page.navigate" | "Page.reload") {
            self.console()
        }
        self.events.push(response);
        std::mem::take(&mut self.events)
    }
}
pub fn serve(state: &State, _: &Request, mut ws: WebSocket<TcpStream>) -> Result<()> {
    let mut c = Connection::new(state)?;
    while let Ok(msg) = ws.read() {
        if msg.is_close() {
            break;
        }
        if !msg.is_text() {
            continue;
        }
        let v: V = serde_json::from_str(msg.to_text()?)?;
        for message in c.handle(v) {
            ws.write(Message::Text(message.to_string().into()))?
        }
        ws.flush()?;
        if c.end {
            break;
        }
    }
    let _ = ws.close(None);
    Ok(())
}

impl Connection {
    fn page_command(&mut self, m: &str, p: &V) -> Result<V> {
        let s = |k: &str| p[k].as_str().unwrap_or_default();
        let mut j = self.b.config.clone();
        match m {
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
                self.b.config.width = j.width;
                self.b.config.height = j.height;
                self.b.config.scale = j.scale;
            }
            "Emulation.setEmulatedMedia" => {
                self.b.config.print_media = s("media") == "print";
                for f in p["features"].as_array().into_iter().flatten() {
                    if f["name"] == "prefers-color-scheme" {
                        self.b.config.dark = f["value"] == "dark"
                    }
                }
            }
            "Emulation.setScriptExecutionDisabled" => self.b.config.javascript = p["value"] != true,
            "Emulation.setDefaultBackgroundColorOverride" => {
                self.b.config.transparent = p["color"]["a"].as_f64() == Some(0.)
            }
            "Network.setUserAgentOverride" | "Emulation.setUserAgentOverride" => {
                self.b.config.user_agent = s("userAgent").into();
                if !s("acceptLanguage").is_empty() {
                    self.b.config.language = s("acceptLanguage").into()
                }
            }
            "Network.setExtraHTTPHeaders" => {
                self.b.config.headers = serde_json::from_value(p["headers"].clone())?
            }
            "Network.getResponseBody" => {
                return Ok(
                    json!({"body":self.responses.get(s("requestId")).context("request unavailable")?,"base64Encoded":false}),
                );
            }
            "Network.getAllCookies" | "Storage.getCookies" | "Network.getCookies" => {
                let mut values = if self.b.tabs.is_empty() {
                    json!([])
                } else {
                    self.b.cookie_list()?
                };
                for c in values.as_array_mut().into_iter().flatten() {
                    c["expires"] = (-1).into();
                    c["session"] = true.into();
                    c["sameSite"] = "Lax".into()
                }
                return Ok(json!({"cookies":values}));
            }
            "Network.setCookies" | "Storage.setCookies" | "Network.setCookie" => {
                self.b.ensure_tab()?;
                let cookies = if m == "Network.setCookie" {
                    json!([p])
                } else {
                    p["cookies"].clone()
                };
                self.b.set_cookies(&cookies)?;
                return Ok(json!({"success":true}));
            }
            "Network.clearBrowserCookies" | "Storage.clearCookies" => {
                self.b.tab_mut()?.live()?.net().client().cookies().clear();
                self.b.sync()
            }
            "Input.insertText" => {
                self.b.tab_mut()?.live()?.type_text(s("text"))?;
            }
            "Input.dispatchKeyEvent" => {
                let page = self.b.tab_mut()?.live()?;
                if matches!(s("type"), "keyDown" | "rawKeyDown" | "char") {
                    if !s("text").is_empty() && s("key") != "Enter" {
                        page.type_text(s("text"))?
                    } else if !s("key").is_empty() {
                        page.press(s("key"))?
                    }
                }
            }
            "Input.dispatchMouseEvent" => {
                let pos = (
                    p["x"].as_f64().unwrap_or_default() as f32,
                    p["y"].as_f64().unwrap_or_default() as f32,
                );
                self.mouse = pos;
                let page = self.b.tab_mut()?.live()?;
                let frame = page.current_frame();
                match s("type") {
                    "mouseReleased" => {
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
                            Ok(input::click_at_with(cx, pos.0, pos.1, opts))
                        })?;
                    }
                    "mouseMoved" => {
                        page.input_in(frame, |cx| Ok(input::pointer_move(cx, pos.0, pos.1)))?;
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
            }
            "DOM.getDocument" => {
                return Ok(json!({"root":self.node_json(1,p["depth"].as_i64().unwrap_or(1))?}));
            }
            "DOM.describeNode" | "DOM.requestNode" => {
                let n = self.node_id(p)?;
                return Ok(if m == "DOM.requestNode" {
                    json!({"nodeId":n})
                } else {
                    json!({"node":self.node_json(n,p["depth"].as_i64().unwrap_or(0))?})
                });
            }
            "DOM.querySelector" | "DOM.querySelectorAll" => {
                let root = self.node_id(p)?;
                let hits = self.b.tab()?.with_dom(|d| {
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
                if m == "DOM.focus" || m == "DOM.scrollIntoViewIfNeeded" {
                    let method = if m == "DOM.focus" {
                        "focus"
                    } else {
                        "scrollIntoView"
                    };
                    self.b.tab_mut()?.eval(&format!("{expr}.{method}()"))?;
                } else {
                    let rect=self.b.tab_mut()?.eval(&format!("(r=>[r.left,r.top,r.right,r.top,r.right,r.bottom,r.left,r.bottom])({expr}.getBoundingClientRect())"))?;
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
            "Inspector.enable"
            | "Inspector.disable"
            | "Emulation.setEmitTouchEventsForMouse"
            | "Audits.enable"
            | "Audits.disable"
            | "WebMCP.enable"
            | "WebMCP.disable"
            | "Emulation.setTouchEmulationEnabled"
            | "Page.enable"
            | "Page.disable"
            | "Page.bringToFront"
            | "Page.setLifecycleEventsEnabled"
            | "Page.setInterceptFileChooserDialog"
            | "Network.enable"
            | "Network.disable"
            | "Network.setCacheDisabled"
            | "Network.setBypassServiceWorker"
            | "Network.clearBrowserCache"
            | "DOM.enable"
            | "DOM.disable"
            | "CSS.enable"
            | "CSS.disable"
            | "Log.enable"
            | "Log.disable"
            | "Performance.enable"
            | "Performance.disable"
            | "Accessibility.enable"
            | "Accessibility.disable"
            | "Browser.setDownloadBehavior"
            | "Security.enable"
            | "Page.setBypassCSP"
                if !matches!(m, "Page.setBypassCSP") || p["enabled"] != true =>
            {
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
            if self
                .b
                .tab_mut()?
                .eval(&format!("{}===document", Self::object(object)))?
                == true
            {
                return Ok(1);
            }
            let value=self.b.tab_mut()?.eval(&format!("(node=>{{const w=document.createTreeWalker(document);let i=1;while(w.nextNode()){{i++;if(w.currentNode===node)return i}}return null}})({})",Self::object(object)))?;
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
        self.b.tab()?.with_dom(|d| {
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
        tab.with_dom(|d|{
            let map=d.traverse(d.document()).enumerate().map(|(i,n)|(n,i+1)).collect::<HashMap<_,_>>();
            let n=d.traverse(d.document()).nth(id.saturating_sub(1)).context("node not found")?;
            fn describe(d:&catpaw_dom::Dom,n:catpaw_dom::NodeId,map:&HashMap<catpaw_dom::NodeId,usize>,depth:i64,frame:&str)->V{
                let id=map[&n];
                let local=crate::read::tag(d,n);
                let (ty,name)=if d.is_element(n){(1,local.to_ascii_uppercase())}else if d.node(n).is_text(){(3,"#text".into())}else if n==d.document(){(9,"#document".into())}else{(8,"#comment".into())};
                let attrs=d.element(n).map(|e|e.attrs.iter().flat_map(|a|[a.local().to_string(),a.value.clone()]).collect::<Vec<_>>()).unwrap_or_default();
                let mut node=json!({"nodeId":id,"backendNodeId":id,"nodeType":ty,"nodeName":name,"localName":local,"attributes":attrs,"frameId":frame,"nodeValue":d.node(n).as_text().unwrap_or_default(),"childNodeCount":d.children(n).count()});
                if depth>0{node["children"]=V::Array(d.children(n).map(|n|describe(d,n,map,depth-1,frame)).collect())}
                node
            }
            Ok(describe(d,n,&map,if depth<0{64}else{depth.min(64)},&self.b.current))
        })
    }
}

impl Connection {
    fn console(&mut self) {
        if !self.runtimes.contains(&self.sid) {
            return;
        }
        let Ok(tab) = self.b.tab_mut() else { return };
        let Ok(page) = tab.live() else { return };
        for msg in page.state().take_console_messages() {
            self.event("Runtime.consoleAPICalled",json!({"type":msg.level.as_str(),"args":[{"type":"string","value":msg.text}],"executionContextId":1,"timestamp":self.timestamp()*1000.}));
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
            self.b.visit(url.as_str());
            self.event("Page.navigatedWithinDocument",json!({"frameId":self.b.current,"url":url.as_str(),"navigationType":if old.path()==url.path(){"fragment"}else{"historyApi"}}));
        }
        self.console();
        if reopened {
            let loader = self
                .loaders
                .get(&self.b.current)
                .cloned()
                .unwrap_or_else(|| self.b.current.clone());
            for name in ["init", "DOMContentLoaded", "load", "networkIdle"] {
                self.lifecycle(&loader, name)
            }
            self.event("Page.loadEventFired", json!({"timestamp":self.timestamp()}));
            self.event(
                "Page.frameStoppedLoading",
                json!({"frameId":self.b.current}),
            );
        }
        if written && self.enabled.contains(&format!("{}:DOM.enable", self.sid)) {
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
                "Fetch.failRequest" => bail!(
                    "net::ERR_{}",
                    p["errorReason"]
                        .as_str()
                        .unwrap_or("ABORTED")
                        .to_ascii_uppercase()
                ),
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
                    let result = self.b.goto(p["url"].as_str().unwrap_or(&pending.url), None);
                    self.b.config.headers = saved;
                    result
                }
            }
        })();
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
