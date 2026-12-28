//! Pause at the page's asynchronous network boundary. There is one
//! continuation per request, independent of any debugger promise.
use super::*;
use catpaw_web::net::{NetRequest, NetResponse, RequestKind};
use std::{collections::VecDeque, sync::Arc};

#[derive(Default)]
pub(super) struct Routing {
    sessions: HashMap<String, String>,
    requests: HashMap<String, Request>,
    pub(super) continued: VecDeque<(String, String, String, String)>,
    loads: HashMap<String, (String, String)>,
}

#[derive(Clone)]
struct Request {
    sid: String,
    target: String,
    frame: String,
    epoch: u64,
    index: u64,
    kind: &'static str,
    request: NetRequest,
}

fn matchers(patterns: &V) -> Vec<(Option<String>, regex::Regex)> {
    let mut rules = Vec::new();
    let default = [V::Null];
    for rule in patterns
        .as_array()
        .filter(|a| !a.is_empty())
        .map_or(default.as_slice(), Vec::as_slice)
    {
        if rule["requestStage"] == "Response" {
            continue;
        }
        let glob = rule["urlPattern"].as_str().unwrap_or("*");
        let mut pattern = String::from("^");
        let mut chars = glob.chars();
        while let Some(c) = chars.next() {
            match c {
                '*' => pattern.push_str(".*"),
                '?' => pattern.push('.'),
                '\\' => pattern.push_str(&regex::escape(&chars.next().unwrap_or('\\').to_string())),
                c => pattern.push_str(&regex::escape(&c.to_string())),
            }
        }
        pattern.push('$');
        if let Ok(re) = regex::Regex::new(&pattern) {
            rules.push((rule["resourceType"].as_str().map(str::to_owned), re));
        }
    }
    rules
}

fn pairs(headers: &V, outgoing: bool) -> Result<Vec<(String, String)>> {
    let mut items = vec![];
    for field in headers.as_array().into_iter().flatten() {
        let name = field["name"].as_str().context("missing header name")?;
        let lower = http::HeaderName::from_bytes(name.as_bytes())?;
        let value = field["value"].as_str().context("missing header value")?;
        http::HeaderValue::from_str(value)?;
        if outgoing
            && matches!(
                lower.as_str(),
                "cookie"
                    | "proxy-authorization"
                    | "host"
                    | "content-length"
                    | "transfer-encoding"
                    | "connection"
            )
        {
            continue;
        }
        items.push((name.into(), value.into()));
    }
    Ok(items)
}

fn object(headers: &[(String, String)]) -> V {
    let mut map = json!({});
    for (key, value) in headers {
        if !matches!(
            key.to_ascii_lowercase().as_str(),
            "authorization" | "proxy-authorization" | "cookie" | "set-cookie"
        ) {
            map[key] = value.clone().into();
        }
    }
    map
}

fn response(p: &V, url: &url::Url) -> Result<NetResponse> {
    let code = p["responseCode"].as_u64().unwrap_or(200);
    ensure!((100..=599).contains(&code), "Invalid HTTP status");
    let status = code as u16;
    let body = STANDARD.decode(p["body"].as_str().unwrap_or_default())?;
    let status_text = p["responsePhrase"]
        .as_str()
        .or_else(|| http::StatusCode::from_u16(status).ok()?.canonical_reason())
        .unwrap_or("")
        .to_owned();
    Ok(NetResponse {
        url: url.clone(),
        status,
        status_text,
        body,
        streaming: None,
        redirected: false,
        cross_origin_redirect: false,
        headers: pairs(&p["responseHeaders"], false)?,
    })
}

fn modify(request: &mut NetRequest, p: &V) -> Result<()> {
    if let Some(url) = p["url"].as_str() {
        let next = url::Url::parse(url)?;
        ensure!(
            next.origin() == request.url.origin()
                && next.username().is_empty()
                && next.password().is_none(),
            "Cross-origin request rewrite denied"
        );
        request.url = next;
    }
    if let Some(method) = p["method"].as_str() {
        let method = http::Method::from_bytes(method.as_bytes())?;
        ensure!(
            !matches!(method, http::Method::CONNECT | http::Method::TRACE),
            "Unsupported method"
        );
        request.method = method.to_string();
    }
    if p["headers"].is_array() {
        let mut headers = pairs(&p["headers"], true)?;
        for (key, value) in &request.headers {
            if matches!(
                key.to_ascii_lowercase().as_str(),
                "origin" | "sec-fetch-site" | "sec-fetch-mode" | "sec-fetch-dest"
            ) {
                headers.retain(|(name, _)| !name.eq_ignore_ascii_case(key));
                headers.push((key.clone(), value.clone()));
            }
        }
        request.headers = headers;
    }
    if let Some(body) = p["postData"].as_str() {
        request.body = Some(STANDARD.decode(body)?)
    }
    Ok(())
}

impl Connection {
    pub(super) fn prepare_routes(&mut self, target: &str) {
        self.b.config.routes = self
            .routing
            .sessions
            .iter()
            .find(|(_, t)| *t == target)
            .and_then(|(sid, _)| self.intercepts.get(sid))
            .map_or_else(Vec::new, matchers);
    }

    pub(super) fn fetch_config(&mut self, patterns: Option<&V>) -> Result<()> {
        if let Some(patterns) = patterns {
            self.routing
                .sessions
                .insert(self.sid.clone(), self.b.current.clone());
            let routes = matchers(patterns);
            if let Some(log) = &self.b.tab()?.options.net.inspection {
                log.set_interceptor(Some(Arc::new(move |dest, url| {
                    routes.iter().any(|(kind, re)| {
                        kind.as_deref().is_none_or(|k| k == dest) && re.is_match(url)
                    })
                })));
            }
        } else {
            self.release_routes(&self.sid.clone());
        }
        Ok(())
    }

    pub(super) fn release_routes(&mut self, sid: &str) {
        let Some(target) = self.routing.sessions.remove(sid) else {
            return;
        };
        self.routing.continued.retain(|(s, ..)| s != sid);
        self.routing.requests.retain(|_, req| req.sid != sid);
        if let Some(tab) = self.b.tabs.get_mut(&target) {
            if let Some(log) = &tab.options.net.inspection {
                log.set_interceptor(None)
            }
            if let crate::page::Content::Live(page) = &mut tab.content {
                let ids = page
                    .intercepted_requests()
                    .into_iter()
                    .map(|(_, _, n, _)| n)
                    .collect::<Vec<_>>();
                page.release_held_requests(&ids);
                page.settle(&tab.options.limits);
            }
        }
        self.finish_held_load(&target);
    }

    pub(super) fn pause_load(&mut self, frame: &str, loader: &str) -> bool {
        if self.routing.sessions.is_empty() {
            return false;
        }
        let paused=self.b.tab().is_ok_and(|t| matches!(&t.content,crate::page::Content::Live(page) if page.intercepted_requests().iter()
            .any(|(_,_,_,req)|matches!(req.kind,RequestKind::Style|RequestKind::Script))));
        if paused {
            self.routing
                .loads
                .insert(frame.to_owned(), (self.sid.clone(), loader.to_owned()));
        }
        paused
    }

    fn finish_held_load(&mut self, target: &str) {
        if let Some((sid, loader)) = self.routing.loads.remove(target) {
            if self
                .loaders
                .get(target)
                .is_some_and(|current| current != &loader)
            {
                return;
            }
            let saved = std::mem::replace(&mut self.sid, sid);
            self.finish_load(target, &loader);
            self.sid = saved;
        }
    }

    /// A task may initiate a request after the client command has returned.
    /// Announce that pause without disturbing the active target.
    pub(super) fn poll_routes(&mut self) {
        let current = self.b.current.clone();
        for target in self
            .routing
            .sessions
            .values()
            .cloned()
            .collect::<HashSet<_>>()
        {
            if self.b.tabs.contains_key(&target) {
                self.b.current = target;
                self.fetch_events();
            }
        }
        self.b.current = current;
    }

    pub(super) fn fetch_events(&mut self) {
        let target = self.b.current.clone();
        let Some(sid) = self
            .routing
            .sessions
            .iter()
            .find(|(_, t)| **t == target)
            .map(|(s, _)| s.clone())
        else {
            return;
        };
        let Ok(tab) = self.b.tab_mut() else { return };
        let crate::page::Content::Live(page) = &mut tab.content else {
            return;
        };
        let epoch = page.state().epoch;
        let mut pending = page.intercepted_requests();
        let stalled = pending
            .iter()
            .any(|(_, _, _, req)| matches!(req.kind, RequestKind::Style | RequestKind::Script));
        let images = std::mem::take(&mut tab.pending_images);
        let mut seen = HashSet::new();
        let mut aborted = vec![];
        self.routing.requests.retain(|id, req| {
            if req.target != target {
                return true;
            }
            if (req.kind == "Image" && req.epoch == epoch)
                || pending
                    .iter()
                    .any(|(_, e, n, _)| *e == req.epoch && *n == req.index)
            {
                seen.insert((req.epoch, req.index));
                return true;
            }
            aborted.push((id.clone(), req.kind));
            false
        });
        for (id, kind) in aborted {
            self.send(&sid,"Network.loadingFailed",json!({"requestId":id,"timestamp":self.timestamp(),"type":kind,"errorText":"net::ERR_ABORTED","canceled":true}));
        }
        for url in images {
            pending.push((
                catpaw_engine::FrameId(0),
                epoch,
                0,
                NetRequest::get(url, RequestKind::Other),
            ));
        }
        for (owner, epoch, index, request) in pending {
            if index != 0 && seen.contains(&(epoch, index)) {
                continue;
            }
            let frame = self.child_id(owner);
            let id = self.b.id("fetch-");
            let kind = if index == 0 {
                "Image"
            } else {
                catpaw_engine::net::destination(request.kind)
            };
            let mut req = json!({"url":request.url.as_str(),"method":request.method,"headers":object(&request.headers),
                "hasPostData":request.body.is_some(),"initialPriority":"High","referrerPolicy":"strict-origin-when-cross-origin"});
            if let Some(data) = &request.body {
                req["postData"] = String::from_utf8_lossy(data).as_ref().into();
                req["postDataEntries"] = json!([{"bytes":STANDARD.encode(data)}]);
            }
            self.send(&sid,"Network.requestWillBeSent",json!({"requestId":id,"loaderId":self.loaders.get(&target),"frameId":frame,"documentURL":self.b.tab().ok().map(|t|t.url.as_str()),"request":req,"timestamp":self.timestamp(),"wallTime":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64(),"initiator":{"type":"script"},"type":kind,"redirectHasExtraInfo":false}));
            self.send(&sid,"Fetch.requestPaused",json!({"requestId":id,"networkId":id,"frameId":frame,"resourceType":kind,"request":req}));
            self.routing.requests.insert(
                id,
                Request {
                    sid: sid.clone(),
                    target: target.clone(),
                    frame,
                    epoch,
                    index,
                    kind,
                    request,
                },
            );
        }
        if !stalled {
            self.finish_held_load(&target)
        }
    }

    pub(super) fn fetch_resume(&mut self, method: &str, p: &V) -> Result<V> {
        let key = p["requestId"].as_str().context("requestId required")?;
        let Some(mut r) = self.routing.requests.get(key).cloned() else {
            return self.resume(method, p);
        };
        ensure!(
            r.sid == self.sid && r.target == self.b.current,
            "request belongs to a different session"
        );
        let mut complete = match method {
            "Fetch.fulfillRequest" => Some(Ok(response(p, &r.request.url)?)),
            "Fetch.failRequest" => Some(Err("net::ERR_FAILED".to_owned())),
            _ => {
                modify(&mut r.request, p)?;
                None
            }
        };
        if r.kind == "Image" {
            let origin = &self.routing.requests[key].request.url;
            let data = match &complete {
                Some(Ok(answer)) => answer.body.clone(),
                Some(Err(_)) => vec![],
                None => {
                    crate::net::asset(&self.b.tab()?.options, &self.b.config, &r.request.url, None)
                        .unwrap_or_default()
                }
            };
            self.b.tab_mut()?.image_ready(origin.as_str(), data)?;
        } else {
            let tab = self.b.tab_mut()?;
            let limits = tab.options.limits.clone();
            let page = tab.live()?;
            ensure!(
                page.intercepted_requests()
                    .iter()
                    .any(|(_, e, n, _)| *e == r.epoch && *n == r.index),
                "Request no longer paused"
            );
            use catpaw_engine::net::InterceptReply;
            let answer = match &complete {
                Some(response) => InterceptReply::Complete(response.clone()),
                None => InterceptReply::Continue(r.request.clone()),
            };
            ensure!(
                page.answer_intercept(r.index, answer),
                "Request no longer paused"
            );
            page.settle(&limits);
        }
        self.routing.requests.remove(key);
        match complete.take(){
            Some(Ok(answer))=>{
                let len=answer.body.len();
                let mime=answer.header("content-type").unwrap_or("").split(';').next().unwrap_or("");
                self.event("Network.responseReceived",json!({"requestId":key,"loaderId":self.loaders.get(&r.target),"timestamp":self.timestamp(),"frameId":r.frame,"type":r.kind,
                    "response":{"url":answer.url.as_str(),"status":answer.status,"statusText":answer.status_text,"headers":object(&answer.headers),"mimeType":mime,"encodedDataLength":len,"protocol":"http/1.1","securityState":"neutral","connectionId":0,"connectionReused":false},"hasExtraInfo":false}));
                self.resources.record_answer(&self.sid,key,answer.body,r.request.body,r.kind=="Image");
                self.event("Network.loadingFinished",json!({"requestId":key,"timestamp":self.timestamp(),"encodedDataLength":len}));
            }
            Some(Err(error))=>self.event("Network.loadingFailed",json!({"requestId":key,"timestamp":self.timestamp(),"type":r.kind,"errorText":error})),
            None=>{
                if self.routing.continued.len()>=256{self.routing.continued.pop_front();}
                self.routing.continued.push_back((r.sid,key.to_owned(),r.request.url.to_string(),r.kind.into()));
            }
        }
        self.resource_events(self.take_network());
        self.console();
        self.fetch_events();
        Ok(json!({}))
    }
}
