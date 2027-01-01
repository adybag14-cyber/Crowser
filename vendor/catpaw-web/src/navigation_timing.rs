//! Navigation timing: when the document's loading reached its milestones,
//! as the `navigation` performance entry and the legacy
//! `performance.timing` / `performance.navigation`.
//!
//! The page knows when it parsed and fired its events; what the network
//! did before the document arrived is told to it by the embedder through
//! [`PageState::set_fetch_timing`], and reads as zero otherwise. Subresource entries are immutable snapshots.

use std::cell::Cell;

use catpaw_js::{Fallible, ObjectId, Value};

use crate::generated::{self as web, NavigationTimingType};
use crate::page::{Cx, PageState};
use crate::{Web, platform_object};

/// Milliseconds since the time origin for each milestone; 0 until reached.
#[derive(Default)]
pub struct DocumentTiming {
    pub fetch_start: Cell<f64>,
    pub request_start: Cell<f64>,
    pub response_start: Cell<f64>,
    pub response_end: Cell<f64>,
    pub dom_interactive: Cell<f64>,
    pub dom_content_loaded_start: Cell<f64>,
    pub dom_content_loaded_end: Cell<f64>,
    pub dom_complete: Cell<f64>,
    pub load_start: Cell<f64>,
    pub load_end: Cell<f64>,
    /// Bytes of the document as received and as decoded.
    pub encoded_size: Cell<u64>,
    pub decoded_size: Cell<u64>,
}

/// A single subresource fetch. Timing exposure (TAO) and body/status
/// exposure (response tainting) are independent.
pub(crate) struct Resource {
    pub name: String,
    pub start: f64,
    pub end: f64,
    pub initiator: &'static str,
    pub cached: bool,
    transfer_size: u64,
    pub timing_allowed: bool,
    pub encoded: u64,
    pub decoded: u64,
    pub status: u16,
    pub content_type: String,
    pub encoding: String,
    pub metrics: Vec<Value>,
}

impl Resource {
    pub fn new(page: &PageState, url: &url::Url, start: f64, initiator: &'static str) -> Self {
        Self {
            name: url.to_string(),
            start,
            end: page.clock.peek().max(start),
            initiator,
            cached: false,
            transfer_size: 0,
            timing_allowed: false,
            encoded: 0,
            decoded: 0,
            status: 0,
            content_type: String::new(),
            encoding: String::new(),
            metrics: Vec::new(),
        }
    }

    pub fn response(
        &mut self,
        response: &crate::net::NetResponse,
        timing: bool,
        readable: bool,
        cached: bool,
    ) {
        self.timing_allowed = timing;
        self.cached = cached && timing;
        let decoded = response.body.len() as u64;
        let encoded = response
            .header("content-length")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(decoded);
        if timing && !cached {
            self.transfer_size = encoded.saturating_add(300);
        }
        if timing {
            for (_, value) in response
                .headers
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case("server-timing"))
            {
                parse_server_timing(value, &mut self.metrics);
            }
        }
        if readable {
            self.status = response.status;
            self.content_type = minimized_mime(response);
            self.decoded = decoded;
            self.encoded = encoded;
            let mut values = response
                .headers
                .iter()
                .filter(|(key, _)| key.eq_ignore_ascii_case("content-encoding"))
                .flat_map(|(_, field)| field.split(','));
            if let Some(value) = values.next() {
                let codec = value.trim_matches([' ', '\t']).to_ascii_lowercase();
                self.encoding = match codec.as_str() {
                    _ if values.next().is_some() => "multiple".into(),
                    "" | "gzip" | "br" | "deflate" | "zstd" | "dcb" | "dcz" => codec,
                    _ => "@unknown".into(),
                };
            }
        }
    }

    fn timestamp(&self, key: &str) -> f64 {
        match key {
            "fetchStart" => self.start,
            "responseEnd" => self.end,
            _ if !self.timing_allowed => 0.,
            "domainLookupStart" | "domainLookupEnd" | "connectStart" | "connectEnd"
            | "requestStart" => self.start,
            "responseStart" | "finalResponseHeadersStart" => self.end,
            _ => 0.,
        }
    }

    fn json(&self) -> Value {
        let mut fields = vec![
            ("name".into(), self.name.clone().into()),
            ("entryType".into(), "resource".into()),
            ("startTime".into(), self.start.into()),
            ("duration".into(), (self.end - self.start).into()),
            ("initiatorType".into(), self.initiator.into()),
            (
                "deliveryType".into(),
                if self.cached { "cache" } else { "" }.into(),
            ),
            ("nextHopProtocol".into(), "".into()),
            ("transferSize".into(), (self.transfer_size as f64).into()),
            ("encodedBodySize".into(), (self.encoded as f64).into()),
            ("decodedBodySize".into(), (self.decoded as f64).into()),
            ("contentType".into(), self.content_type.clone().into()),
            ("contentEncoding".into(), self.encoding.clone().into()),
            ("responseStatus".into(), (self.status as u32).into()),
            ("renderBlockingStatus".into(), "non-blocking".into()),
            ("workerMatchedSourceType".into(), "".into()),
            ("workerFinalSourceType".into(), "".into()),
            ("serverTiming".into(), Value::Array(self.metrics.clone())),
        ];
        for key in [
            "workerStart",
            "redirectStart",
            "redirectEnd",
            "fetchStart",
            "domainLookupStart",
            "domainLookupEnd",
            "connectStart",
            "connectEnd",
            "secureConnectionStart",
            "requestStart",
            "responseStart",
            "responseEnd",
            "finalResponseHeadersStart",
            "firstInterimResponseStart",
            "workerRouterEvaluationStart",
            "workerCacheLookupStart",
        ] {
            fields.push((key.into(), self.timestamp(key).into()));
        }
        Value::Record(fields)
    }
}

fn minimized_mime(response: &crate::net::NetResponse) -> String {
    let Some(essence) = response
        .headers
        .iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case("content-type"))
        .flat_map(|(_, field)| crate::cors::split_header_value(field))
        .filter_map(|v| crate::mime::parse(&v))
        .map(|mime| mime.essence())
        .filter(|s| s != "*/*")
        .last()
    else {
        return String::new();
    };
    match essence.as_str() {
        s if crate::scripting::JAVASCRIPT_MIME_TYPES.contains(&s) => "text/javascript".into(),
        s if crate::scripting::json_mime(s) => "application/json".into(),
        "image/svg+xml" => essence,
        "text/xml" | "application/xml" => "application/xml".into(),
        s if s.ends_with("+xml") => "application/xml".into(),
        "application/pdf"
        | "application/wasm"
        | "text/plain"
        | "text/html"
        | "text/css"
        | "text/vtt"
        | "image/png"
        | "image/jpg"
        | "image/jpeg"
        | "image/gif"
        | "image/webp"
        | "image/bmp"
        | "image/avif"
        | "image/x-icon"
        | "image/vnd.microsoft.icon"
        | "audio/mpeg"
        | "video/mp4"
        | "audio/mp4"
        | "video/webm"
        | "audio/webm"
        | "video/ogg"
        | "audio/ogg"
        | "font/woff"
        | "font/woff2"
        | "font/ttf"
        | "font/otf" => essence,
        _ => String::new(),
    }
}

/// W3C Server Timing, parsing the Server-Timing header field. Only
/// delimiters outside quoted strings separate parameters and metrics.
fn parse_server_timing(mut input: &str, metrics: &mut Vec<Value>) {
    fn token<'a>(input: &mut &'a str) -> &'a str {
        let s = input.trim_start_matches([' ', '\t']);
        let len = s
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(b))
            .count();
        *input = s[len..].trim_start_matches([' ', '\t']);
        &s[..len]
    }
    fn value(input: &mut &str) -> String {
        let Some(s) = input.strip_prefix('"') else {
            return token(input).to_owned();
        };
        let mut chars = s.chars();
        let mut text = String::new();
        while let Some(c) = chars.next() {
            match c {
                '"' => {
                    *input = chars.as_str();
                    return text;
                }
                '\\' => {
                    if let Some(pair) = chars.next() {
                        text.push(pair)
                    }
                }
                _ => text.push(c),
            }
        }
        *input = "";
        String::new()
    }
    while !input.is_empty() {
        let name = token(&mut input);
        let mut duration = None;
        let mut description = None;
        loop {
            let Some(pos) = input.find([';', ',']) else {
                input = "";
                break;
            };
            let comma = input.as_bytes()[pos] == b',';
            input = &input[pos + 1..];
            if comma {
                break;
            }
            let param = token(&mut input);
            let text = if let Some(rest) = input.strip_prefix('=') {
                input = rest.trim_start_matches([' ', '\t']);
                value(&mut input)
            } else {
                String::new()
            };
            if param.eq_ignore_ascii_case("dur") && duration.is_none() {
                duration = Some(
                    text.parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.),
                );
            } else if param.eq_ignore_ascii_case("desc") && description.is_none() {
                description = Some(text);
            }
        }
        if !name.is_empty() {
            metrics.push(Value::Record(vec![
                ("name".into(), name.into()),
                ("duration".into(), duration.unwrap_or_default().into()),
                ("description".into(), description.unwrap_or_default().into()),
            ]));
        }
    }
}

/// The fields of the navigation entry, in the order they are reported.
fn fields(page: &PageState) -> Vec<(&'static str, Value)> {
    let t = &page.timing;
    let ms = |cell: &Cell<f64>| Value::Number(cell.get());
    vec![
        ("name", Value::String(page.url.borrow().to_string())),
        ("entryType", Value::String("navigation".to_string())),
        ("startTime", Value::Number(0.0)),
        ("duration", ms(&t.load_end)),
        ("initiatorType", Value::String("navigation".to_string())),
        ("deliveryType", Value::String(String::new())),
        ("serverTiming", Value::Array(Vec::new())),
        (
            "contentType",
            page.document_state.borrow().content_type.clone().into(),
        ),
        ("contentEncoding", "".into()),
        ("responseStatus", 0.into()),
        ("renderBlockingStatus", "non-blocking".into()),
        ("workerMatchedSourceType", "".into()),
        ("workerFinalSourceType", "".into()),
        ("finalResponseHeadersStart", ms(&t.response_start)),
        ("firstInterimResponseStart", 0.into()),
        ("workerRouterEvaluationStart", 0.into()),
        ("workerCacheLookupStart", 0.into()),
        ("nextHopProtocol", Value::String(String::new())),
        ("workerStart", Value::Number(0.0)),
        ("redirectStart", Value::Number(0.0)),
        ("redirectEnd", Value::Number(0.0)),
        ("fetchStart", ms(&t.fetch_start)),
        ("domainLookupStart", ms(&t.fetch_start)),
        ("domainLookupEnd", ms(&t.fetch_start)),
        ("connectStart", ms(&t.fetch_start)),
        ("connectEnd", ms(&t.fetch_start)),
        ("secureConnectionStart", Value::Number(0.0)),
        ("requestStart", ms(&t.request_start)),
        ("responseStart", ms(&t.response_start)),
        ("responseEnd", ms(&t.response_end)),
        ("transferSize", Value::Number(t.encoded_size.get() as f64)),
        (
            "encodedBodySize",
            Value::Number(t.encoded_size.get() as f64),
        ),
        (
            "decodedBodySize",
            Value::Number(t.decoded_size.get() as f64),
        ),
        ("unloadEventStart", Value::Number(0.0)),
        ("unloadEventEnd", Value::Number(0.0)),
        ("domInteractive", ms(&t.dom_interactive)),
        (
            "domContentLoadedEventStart",
            ms(&t.dom_content_loaded_start),
        ),
        ("domContentLoadedEventEnd", ms(&t.dom_content_loaded_end)),
        ("domComplete", ms(&t.dom_complete)),
        ("loadEventStart", ms(&t.load_start)),
        ("loadEventEnd", ms(&t.load_end)),
        ("type", Value::String("navigate".to_string())),
        ("redirectCount", Value::Number(0.0)),
    ]
}

fn field(page: &PageState, name: &str) -> f64 {
    fields(page)
        .into_iter()
        .find(|(n, _)| *n == name)
        .map(|(_, v)| match v {
            Value::Number(n) => n,
            _ => 0.0,
        })
        .unwrap_or(0.0)
}

/// `performance.timing`.
pub struct TimingObject;
platform_object!(TimingObject, PerformanceTiming);

/// `performance.navigation`.
pub struct NavigationObject;
platform_object!(NavigationObject, PerformanceNavigation);

fn check<T: crate::PlatformObject>(cx: &Cx<'_>, this: ObjectId) -> Fallible<()> {
    cx.page.with::<T, _>(this, |_| ())
}

macro_rules! resource_fields {
    ($($method:ident => $name:literal),* $(,)?) => {
        impl web::PerformanceResourceTimingImpl for Web {
            fn initiator_type(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
                if let Some(r) = crate::performance::resource(cx, this)? {
                    return Ok(r.initiator.to_owned());
                }
                Ok("navigation".to_string())
            }

            fn delivery_type(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
                if let Some(r) = crate::performance::resource(cx, this)? {
                    return Ok(if r.cached { "cache".to_owned() } else { String::new() });
                }
                Ok(String::new())
            }

            fn next_hop_protocol(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
                crate::performance::resource(cx, this)?;
                Ok(String::new())
            }

            fn transfer_size(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u64> {
                if let Some(r) = crate::performance::resource(cx, this)? {
                    return Ok(r.transfer_size);
                }
                Ok(cx.page.timing.encoded_size.get())
            }

            fn encoded_body_size(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u64> {
                if let Some(r) = crate::performance::resource(cx, this)? {
                    return Ok(r.encoded);
                }
                Ok(cx.page.timing.encoded_size.get())
            }

            fn decoded_body_size(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u64> {
                if let Some(r) = crate::performance::resource(cx, this)? {
                    return Ok(r.decoded);
                }
                Ok(cx.page.timing.decoded_size.get())
            }

            fn to_json(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Value> {
                if let Some(r) = crate::performance::resource(cx, this)? {
                    return Ok(r.json());
                }
                Ok(Value::Record(
                    fields(cx.page)
                        .into_iter()
                        .map(|(k, v)| (k.to_string(), v))
                        .collect(),
                ))
            }

            $(
                fn $method(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
                    if let Some(r) = crate::performance::resource(cx, this)? {
                    return Ok(r.timestamp($name));
                }
                    Ok(field(cx.page, $name))
                }
            )*
        }
    };
}

resource_fields! {
    worker_start => "workerStart",
    redirect_start => "redirectStart",
    redirect_end => "redirectEnd",
    fetch_start => "fetchStart",
    domain_lookup_start => "domainLookupStart",
    domain_lookup_end => "domainLookupEnd",
    connect_start => "connectStart",
    connect_end => "connectEnd",
    secure_connection_start => "secureConnectionStart",
    request_start => "requestStart",
    response_start => "responseStart",
    response_end => "responseEnd",
}

macro_rules! navigation_fields {
    ($($method:ident => $name:literal),* $(,)?) => {
        impl web::PerformanceNavigationTimingImpl for Web {
            fn type_(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<NavigationTimingType> {
                crate::performance::is_navigation_entry(cx, this)?;
                Ok(NavigationTimingType::Navigate)
            }

            fn redirect_count(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u16> {
                crate::performance::is_navigation_entry(cx, this)?;
                Ok(0)
            }

            fn to_json(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Value> {
                crate::performance::is_navigation_entry(cx, this)?;
                <Web as web::PerformanceResourceTimingImpl>::to_json(cx, this)
            }

            $(
                fn $method(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
                    crate::performance::is_navigation_entry(cx, this)?;
                    Ok(field(cx.page, $name))
                }
            )*
        }
    };
}

navigation_fields! {
    unload_event_start => "unloadEventStart",
    unload_event_end => "unloadEventEnd",
    dom_interactive => "domInteractive",
    dom_content_loaded_event_start => "domContentLoadedEventStart",
    dom_content_loaded_event_end => "domContentLoadedEventEnd",
    dom_complete => "domComplete",
    load_event_start => "loadEventStart",
    load_event_end => "loadEventEnd",
}

/// A milestone as the legacy interface gives it: milliseconds since the
/// epoch, or 0 while not reached.
fn epoch(page: &PageState, name: &str) -> u64 {
    let relative = field(page, name);
    if relative <= 0.0 && name != "navigationStart" {
        return 0;
    }
    (page.clock.time_origin() + relative).round() as u64
}

const TIMING_FIELDS: &[(&str, &str)] = &[
    ("navigationStart", "startTime"),
    ("unloadEventStart", "unloadEventStart"),
    ("unloadEventEnd", "unloadEventEnd"),
    ("redirectStart", "redirectStart"),
    ("redirectEnd", "redirectEnd"),
    ("fetchStart", "fetchStart"),
    ("domainLookupStart", "domainLookupStart"),
    ("domainLookupEnd", "domainLookupEnd"),
    ("connectStart", "connectStart"),
    ("connectEnd", "connectEnd"),
    ("secureConnectionStart", "secureConnectionStart"),
    ("requestStart", "requestStart"),
    ("responseStart", "responseStart"),
    ("responseEnd", "responseEnd"),
    ("domLoading", "responseStart"),
    ("domInteractive", "domInteractive"),
    ("domContentLoadedEventStart", "domContentLoadedEventStart"),
    ("domContentLoadedEventEnd", "domContentLoadedEventEnd"),
    ("domComplete", "domComplete"),
    ("loadEventStart", "loadEventStart"),
    ("loadEventEnd", "loadEventEnd"),
];

macro_rules! timing_fields {
    ($($method:ident => $name:literal),* $(,)?) => {
        impl web::PerformanceTimingImpl for Web {
            fn to_json(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Value> {
                check::<TimingObject>(cx, this)?;
                Ok(Value::Record(
                    TIMING_FIELDS
                        .iter()
                        .map(|(name, source)| {
                            let value = if *name == "navigationStart" {
                                page_epoch(cx.page, "navigationStart")
                            } else {
                                epoch(cx.page, source)
                            };
                            (name.to_string(), Value::Number(value as f64))
                        })
                        .collect(),
                ))
            }

            $(
                fn $method(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u64> {
                    check::<TimingObject>(cx, this)?;
                    Ok(if $name == "navigationStart" {
                        page_epoch(cx.page, "navigationStart")
                    } else {
                        let source = TIMING_FIELDS
                            .iter()
                            .find(|(n, _)| *n == $name)
                            .map_or($name, |(_, s)| *s);
                        epoch(cx.page, source)
                    })
                }
            )*
        }
    };
}

fn page_epoch(page: &PageState, _name: &str) -> u64 {
    page.clock.time_origin().round() as u64
}

timing_fields! {
    navigation_start => "navigationStart",
    unload_event_start => "unloadEventStart",
    unload_event_end => "unloadEventEnd",
    redirect_start => "redirectStart",
    redirect_end => "redirectEnd",
    fetch_start => "fetchStart",
    domain_lookup_start => "domainLookupStart",
    domain_lookup_end => "domainLookupEnd",
    connect_start => "connectStart",
    connect_end => "connectEnd",
    secure_connection_start => "secureConnectionStart",
    request_start => "requestStart",
    response_start => "responseStart",
    response_end => "responseEnd",
    dom_loading => "domLoading",
    dom_interactive => "domInteractive",
    dom_content_loaded_event_start => "domContentLoadedEventStart",
    dom_content_loaded_event_end => "domContentLoadedEventEnd",
    dom_complete => "domComplete",
    load_event_start => "loadEventStart",
    load_event_end => "loadEventEnd",
}

impl web::PerformanceNavigationImpl for Web {
    fn type_(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u16> {
        check::<NavigationObject>(cx, this)?;
        Ok(0)
    }

    fn redirect_count(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u16> {
        check::<NavigationObject>(cx, this)?;
        Ok(0)
    }

    fn to_json(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Value> {
        check::<NavigationObject>(cx, this)?;
        Ok(Value::Record(vec![
            ("type".to_string(), Value::Number(0.0)),
            ("redirectCount".to_string(), Value::Number(0.0)),
        ]))
    }
}

/// Records that a milestone was reached now, unless it already was.
pub(crate) fn reached(page: &PageState, milestone: &Cell<f64>) {
    if milestone.get() <= 0.0 {
        milestone.set(page.clock.now().max(f64::MIN_POSITIVE));
    }
}
