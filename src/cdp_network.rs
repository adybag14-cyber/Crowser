//! Emit the actual exchanges observed by the page's HTTP client. These
//! notifications never cause a second fetch. Retain bodies per session.
use super::{Connection, Context, Engine, Result, STANDARD, V, json};
use catpaw_net::client::{Observation, ResponseObservation};
use catpaw_net::{Bytes, HeaderMap};
use std::collections::VecDeque;
use std::time::{Instant, SystemTime};

struct Resource {
    id: String,
    session: String,
    body: Option<Bytes>,
    post: Option<Bytes>,
    binary: bool,
}
impl Resource {
    fn size(&self) -> usize {
        self.body.as_ref().map_or(0, Bytes::len) + self.post.as_ref().map_or(0, Bytes::len)
    }
}

#[derive(Default)]
pub(super) struct Resources {
    items: VecDeque<Resource>,
    bytes: usize,
}

impl Resources {
    fn remember(&mut self, item: Resource) {
        let size = item.size();
        while self.items.len() >= 128 || self.bytes + size > 16 * 1024 * 1024 {
            let Some(first) = self.items.pop_front() else {
                return;
            };
            self.bytes -= first.size();
        }
        self.bytes += size;
        self.items.push_back(item);
    }
    pub(super) fn record_answer(
        &mut self,
        session: &str,
        id: &str,
        body: Vec<u8>,
        post: Option<Vec<u8>>,
        binary: bool,
    ) {
        self.remember(Resource {
            id: id.into(),
            session: session.into(),
            body: Some(Bytes::from(body)),
            post: post.map(Bytes::from),
            binary,
        });
    }
    pub(super) fn release(&mut self, sid: &str) {
        self.items.retain(|r| r.session != sid);
        self.bytes = self.items.iter().map(Resource::size).sum();
    }
    pub(super) fn read(&self, sid: &str, id: &str, post: bool) -> Result<V> {
        let item = self
            .items
            .iter()
            .find(|r| r.session == sid && r.id == id)
            .context("No resource with given identifier found")?;
        if post {
            let data = item.post.as_deref().context("No post data available")?;
            return Ok(json!({"postData":String::from_utf8_lossy(data)}));
        }
        let body = item.body.as_deref().context("Response body unavailable")?;
        if !item.binary
            && let Ok(text) = std::str::from_utf8(body)
        {
            return Ok(json!({"body":text,"base64Encoded":false}));
        }
        Ok(json!({"body":STANDARD.encode(body),"base64Encoded":true}))
    }
}

fn fields(map: &HeaderMap) -> V {
    let mut headers = json!({});
    for (key, value) in map {
        let name = key.as_str();
        if matches!(
            name,
            "authorization" | "proxy-authorization" | "cookie" | "set-cookie"
        ) {
            continue;
        }
        let text = String::from_utf8_lossy(value.as_bytes());
        if let Some(prev) = headers[name].as_str() {
            headers[name] = format!("{prev}\n{text}").into()
        } else {
            headers[name] = text.as_ref().into()
        }
    }
    headers
}

fn content_type(response: &ResponseObservation) -> &str {
    response
        .headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(';').next())
        .unwrap_or_default()
        .trim()
}
fn kind(exchange: &Observation) -> &'static str {
    if exchange.destination == "Main" {
        return "Document";
    }
    if exchange.destination != "Other" {
        return exchange.destination;
    }
    let mime = exchange.response.as_ref().map_or("", content_type);
    if mime.starts_with("image/") {
        "Image"
    } else if mime == "text/css" {
        "Stylesheet"
    } else if mime.contains("javascript") {
        "Script"
    } else if mime.starts_with("font/") {
        "Font"
    } else if mime.starts_with("audio/") || mime.starts_with("video/") {
        "Media"
    } else {
        "Other"
    }
}

impl Connection {
    pub(super) fn take_network(&self) -> Vec<Observation> {
        self.b
            .tab()
            .ok()
            .and_then(|t| t.options.net.inspection.as_ref())
            .map_or_else(Vec::new, |log| log.take())
    }
    fn at(&self, instant: Instant) -> f64 {
        instant.saturating_duration_since(self.start).as_secs_f64()
    }
    fn observation_head(&self, e: &Observation, r: &ResponseObservation) -> V {
        let mime = content_type(r);
        let mut response = json!({
            "url":e.url,"status":r.status.as_u16(),"statusText":r.status.canonical_reason().unwrap_or(""),
            "headers":fields(&r.headers),"mimeType":mime,"connectionReused":false,"connectionId":0,
            "protocol":r.protocol,"encodedDataLength":r.header_len,"securityState":"neutral",
            "timing":{"requestTime":self.at(e.started),"proxyStart":-1,"proxyEnd":-1,"dnsStart":-1,"dnsEnd":-1,
                "connectStart":-1,"connectEnd":-1,"sslStart":-1,"sslEnd":-1,"sendStart":0,"sendEnd":0,
                "receiveHeadersStart":-1,"receiveHeadersEnd":r.received.saturating_duration_since(e.started).as_secs_f64()*1000.}
        });
        if let Some(server) = r.address {
            response["remoteIPAddress"] = server.ip().to_string().into();
            response["remotePort"] = server.port().into();
        }
        response
    }
    fn request_event(&mut self, e: &Observation, request: &str, redirect: Option<V>) {
        let frame = self.b.current.clone();
        let wall = e
            .wall_time
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        let mut req = json!({"url":e.url,"method":e.method.as_str(),"headers":fields(&e.request_headers),"initialPriority":"Medium",
            "referrerPolicy":"strict-origin-when-cross-origin","hasPostData":e.post_data.is_some()});
        if let Some(data) = e.post_data.as_ref() {
            req["postDataEntries"] = json!([{"bytes":STANDARD.encode(data)}]);
            if let Ok(text) = std::str::from_utf8(data) {
                req["postData"] = text.into();
            }
        }
        let mut params = json!({"requestId":request,"loaderId":self.loaders.get(&frame).map_or("",String::as_str),
            "frameId":frame,"documentURL":self.b.tab().ok().map_or(e.url.as_str(),|t|t.url.as_str()),"request":req,
            "timestamp":self.at(e.started),"wallTime":wall,"initiator":{"type":if e.destination=="Main"{"other"}else{"script"}},
            "type":kind(e),"redirectHasExtraInfo":false});
        if let Some(previous) = redirect {
            params["redirectResponse"] = previous;
        }
        self.event("Network.requestWillBeSent", params);
    }

    /// The initial document request already has a loader ID. CDP reports
    /// each subsequent hop under that ID with the previous response.
    pub(super) fn navigation_network(
        &mut self,
        loader: &str,
        traffic: &mut Vec<Observation>,
    ) -> Option<(V, usize)> {
        let mut last = None;
        traffic.retain(|e| {
            if e.destination != "Main" {
                return true;
            }
            if e.hop > 0
                && let Some((prev, _)) = last.take()
            {
                self.request_event(e, loader, Some(prev));
            }
            if let Ok(r) = &e.response {
                last = Some((self.observation_head(e, r), r.encoded_len + r.header_len));
            }
            false
        });
        last
    }

    pub(super) fn resource_events(&mut self, traffic: Vec<Observation>) {
        if traffic.is_empty() || !self.enabled.contains(&format!("{}:network", self.sid)) {
            return;
        }
        let frame = self.b.current.clone();
        for e in traffic {
            if e.destination == "Main" {
                continue;
            }
            let destination = kind(&e);
            let key = if let Some(i) =
                self.routing
                    .continued
                    .iter()
                    .position(|(sid, _, url, kind)| {
                        *sid == self.sid && url == e.url.as_str() && kind == destination
                    }) {
                self.routing
                    .continued
                    .remove(i)
                    .expect("pending request index")
                    .1
            } else {
                let id = self.b.id("resource-");
                self.request_event(&e, &id, None);
                id
            };
            let end = self.at(e.finished);
            match &e.response {
                Ok(r) => {
                    let resp = self.observation_head(&e, r);
                    self.event("Network.responseReceived",json!({"requestId":key,"loaderId":self.loaders.get(&frame).map_or("",String::as_str),
                        "frameId":frame,"timestamp":self.at(r.received),"type":destination,"response":resp,"hasExtraInfo":false}));
                    if r.decoded_len > 0 {
                        self.event("Network.dataReceived",json!({"requestId":key,"timestamp":end,"dataLength":r.decoded_len,"encodedDataLength":r.encoded_len}));
                    }
                    self.resources.remember(Resource {
                        id: key.clone(),
                        session: self.sid.clone(),
                        body: r.body.clone(),
                        post: e.post_data.clone(),
                        binary: matches!(destination, "Image" | "Font" | "Media"),
                    });
                    self.event(
                        "Network.loadingFinished",
                        json!({"requestId":key,"timestamp":end,"encodedDataLength":r.encoded_len+r.header_len}),
                    );
                }
                Err(error) => {
                    self.event("Network.loadingFailed",json!({"requestId":key,"timestamp":end,"type":destination,"errorText":error}));
                }
            }
        }
    }
}

pub(super) struct SocketBatch {
    target: String,
    epoch: u64,
    records: Vec<catpaw_net::client::SocketRecord>,
}

/// A browser may have several attached clients. Drain each transport once
/// and distribute its records only to sessions observing that target.
pub(super) fn poll_controller(browser: &mut crate::browser::Browser) -> (bool, Vec<SocketBatch>) {
    let mut active = false;
    let mut batches = Vec::new();
    for (target, tab) in &mut browser.tabs {
        let Some(log) = tab.options.net.inspection.as_ref() else {
            continue;
        };
        let crate::page::Content::Live(page) = &mut tab.content else {
            continue;
        };
        active |= page.poll_controller();
        let records = log.take_sockets();
        if !records.is_empty() {
            batches.push(SocketBatch {
                target: target.clone(),
                epoch: page.state().epoch,
                records,
            });
        }
    }
    (active, batches)
}

impl Connection {
    pub(super) fn socket_messages(&self, batches: &[SocketBatch], direct: Option<&str>) -> Vec<V> {
        use catpaw_net::client::SocketActivity;
        let mut out = Vec::new();
        for batch in batches {
            let sessions = self
                .attached
                .iter()
                .filter(|(_, id)| **id == batch.target)
                .map(|(id, _)| id.as_str())
                .chain((direct == Some(batch.target.as_str())).then_some(""));
            for sid in sessions.filter(|sid| self.enabled.contains(&format!("{sid}:network"))) {
                for record in &batch.records {
                    let id = format!("socket-{}-{}", batch.epoch, record.token);
                    let at = self.at(record.instant);
                    let mut event = |method: &str, mut params: V| {
                        params["requestId"] = id.as_str().into();
                        let mut message = json!({"method":method,"params":params});
                        if !sid.is_empty() {
                            message["sessionId"] = sid.into();
                        }
                        out.push(message);
                    };
                    match &record.activity {
                        SocketActivity::Created {
                            url,
                            origin,
                            protocols,
                        } => {
                            event(
                                "Network.webSocketCreated",
                                json!({"url":url.as_str(),"initiator":{"type":"script"}}),
                            );
                            let mut headers = json!({"Origin":origin});
                            if !protocols.is_empty() {
                                headers["Sec-WebSocket-Protocol"] = protocols.as_str().into();
                            }
                            event(
                                "Network.webSocketWillSendHandshakeRequest",
                                json!({"timestamp":at,
                                "wallTime":record.wall.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs_f64(),
                                "request":{"headers":headers}}),
                            );
                        }
                        SocketActivity::Opened { status, headers } => {
                            let text = match status {
                                101 => "Switching Protocols",
                                200 => "OK",
                                _ => "",
                            };
                            event(
                                "Network.webSocketHandshakeResponseReceived",
                                json!({"timestamp":at,
                                "response":{"status":status,"statusText":text,"headers":fields(headers)}}),
                            );
                        }
                        SocketActivity::Frame { sent, binary, data } => {
                            let payload = if *binary {
                                STANDARD.encode(data)
                            } else {
                                String::from_utf8_lossy(data).into_owned()
                            };
                            event(
                                if *sent {
                                    "Network.webSocketFrameSent"
                                } else {
                                    "Network.webSocketFrameReceived"
                                },
                                json!({"timestamp":at,"response":{"opcode":if *binary{2}else{1},"mask":sent,"payloadData":payload}}),
                            );
                        }
                        SocketActivity::Closed { error } => {
                            if let Some(message) = error {
                                event(
                                    "Network.webSocketFrameError",
                                    json!({"timestamp":at,"errorMessage":message}),
                                );
                            }
                            event("Network.webSocketClosed", json!({"timestamp":at}));
                        }
                    }
                }
            }
        }
        out
    }
}
