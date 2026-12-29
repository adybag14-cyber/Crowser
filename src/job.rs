//! Shared request contract for CLI, page workers and HTTP.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use std::collections::BTreeMap;

pub const COMMANDS: &[&str] = &[
    "render",
    "html",
    "text",
    "markdown",
    "links",
    "metadata",
    "extract",
    "tables",
    "evaluate",
    "screenshot",
    "pdf",
];
pub const BUNDLE: &[&str] = &["screenshot", "markdown", "html", "text", "data"];
pub const UA: &str = concat!("Crowser/", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Job {
    pub kind: String,
    pub url: String,
    pub html: Option<String>,
    pub selector: String,
    pub script: String,
    pub spec: V,
    pub actions: Vec<V>,
    pub outputs: Vec<String>,
    pub javascript: bool,
    /// Private controller option. Never enabled by HTTP or CLI job input.
    #[serde(skip)]
    pub observe_http: bool,
    #[serde(skip)]
    pub inspector_bindings: Vec<String>,
    #[serde(skip)]
    pub inspector_start: Option<std::sync::Arc<catpaw_engine::page::InspectorStartup>>,
    #[serde(skip)]
    pub track_scripts: bool,
    #[serde(skip)]
    pub ignore_source_policy: bool,
    #[serde(skip)]
    pub routes: Vec<(Option<String>, regex::Regex)>,
    #[serde(skip)]
    pub pause_for_auth: bool,
    #[serde(skip)]
    pub denied_response: Option<std::sync::Arc<crate::net::Challenge>>,
    #[serde(skip)]
    pub challenge_header: Option<(url::Url, http::HeaderValue)>,
    /// Controller-owned cancellation for an in-flight navigation.
    #[serde(skip)]
    pub navigation_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// Per-target overrides supplied only by an automation session.
    #[serde(skip)]
    pub emulation: V,
    #[serde(skip)]
    pub permissions: Option<catpaw_web::permissions::PagePermissions>,
    pub dark: bool,
    pub links: bool,
    pub images: bool,
    pub main_only: bool,
    pub prefer_markdown: bool,
    pub json: bool,
    pub timings: bool,
    pub session: String,
    pub timeout_ms: u64,
    pub settle_ms: u64,
    pub delay_ms: u64,
    pub advance_ms: u64,
    pub wait_until: String,
    #[serde(alias = "wait_selector")]
    pub wait_for: String,
    pub wait_function: String,
    pub clock_ms: Option<f64>,
    pub seed: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub cookies: V,
    pub user_agent: String,
    pub language: String,
    pub proxy: String,
    pub no_proxy: Vec<String>,
    pub block: Vec<String>,
    pub block_hosts: Vec<String>,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub full_page: bool,
    pub transparent: bool,
    pub clip: Option<Clip>,
    pub format: String,
    pub quality: u8,
    pub paper: String,
    pub margin: String,
    pub page_ranges: String,
    pub landscape: bool,
    pub print_background: bool,
    pub header_footer: bool,
    pub outline: bool,
    pub print_media: bool,
    pub fixed_font: String,
    pub text_aa: String,
    pub animations: String,
    pub reduced_motion: bool,
    pub insecure: bool,
    pub http2: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Clip {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
impl Default for Job {
    fn default() -> Self {
        Self {
            kind: "render".into(),
            url: String::new(),
            html: None,
            selector: String::new(),
            script: String::new(),
            spec: V::Null,
            actions: vec![],
            outputs: vec![],
            javascript: true,
            observe_http: false,
            inspector_bindings: Vec::new(),
            inspector_start: None,
            track_scripts: false,
            ignore_source_policy: false,
            routes: Vec::new(),
            pause_for_auth: false,
            denied_response: None,
            challenge_header: None,
            navigation_cancel: None,
            emulation: V::Null,
            permissions: None,
            dark: false,
            links: true,
            images: true,
            main_only: false,
            prefer_markdown: false,
            json: false,
            timings: false,
            session: String::new(),
            timeout_ms: 30000,
            settle_ms: 5000,
            delay_ms: 0,
            advance_ms: 0,
            wait_until: "settled".into(),
            wait_for: String::new(),
            wait_function: String::new(),
            clock_ms: None,
            seed: None,
            headers: BTreeMap::new(),
            cookies: V::Null,
            user_agent: UA.into(),
            language: "en-US,en;q=0.9".into(),
            proxy: String::new(),
            no_proxy: vec![],
            block: vec![],
            block_hosts: vec![],
            width: 1280,
            height: 720,
            scale: 1.,
            full_page: false,
            transparent: false,
            clip: None,
            format: String::new(),
            quality: 80,
            paper: "letter".into(),
            margin: "28pt".into(),
            page_ranges: String::new(),
            landscape: false,
            print_background: false,
            header_footer: false,
            outline: false,
            print_media: false,
            fixed_font: String::new(),
            text_aa: "grayscale".into(),
            animations: "finish".into(),
            reduced_motion: false,
            insecure: false,
            http2: true,
        }
    }
}
impl Job {
    pub fn parse(kind: &str, mut data: V) -> Result<Self> {
        ensure!(data.is_object(), "bad_request: expected an object");
        data["kind"] = V::from(if kind == "eval" { "evaluate" } else { kind });
        if let Some(view) = data.as_object_mut().and_then(|v| v.remove("viewport")) {
            for k in ["width", "height", "scale"] {
                if let Some(v) = view.get(k) {
                    data[k] = v.clone()
                }
            }
        }
        if let Some(source) = data.as_object_mut().and_then(|v| v.remove("source")) {
            data["script"] = source
        }
        if let Some(spec) = data["spec"].as_str() {
            data["spec"] = serde_json::from_str(spec)
                .map_err(|_| anyhow::anyhow!("bad_request: invalid spec"))?;
        }
        let job: Self =
            serde_json::from_value(data).map_err(|e| anyhow::anyhow!("bad_request: {e}"))?;
        job.validate()?;
        Ok(job)
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            COMMANDS.contains(&self.kind.as_str()),
            "bad_request: unknown command {}",
            self.kind
        );
        ensure!(
            self.html.is_some() || !self.url.is_empty(),
            "bad_request: provide a URL or --html"
        );
        ensure!(
            self.kind != "extract" || self.spec.is_object(),
            "bad_request: extract needs a JSON object in --spec"
        );
        ensure!(
            !self.wants("data") || !self.script.is_empty(),
            "bad_request: supply --script"
        );
        ensure!(
            (1..=16384).contains(&self.width)
                && (1..=16384).contains(&self.height)
                && (0.1..=8.).contains(&self.scale)
                && self.width as f32 * self.height as f32 * self.scale.powi(2) <= 64_000_000.,
            "bad_request: invalid or oversized viewport"
        );
        ensure!(
            (1..=100).contains(&self.quality),
            "bad_request: quality must be 1..100"
        );
        ensure!(
            (1..=3_600_000).contains(&self.timeout_ms),
            "bad_request: invalid timeout or delay"
        );
        ensure!(
            matches!(
                self.wait_until.as_str(),
                "settled"
                    | "settled-virtual"
                    | "load"
                    | "domcontentloaded"
                    | "networkidle"
                    | "networkidle0"
                    | "networkidle2"
            ),
            "bad_request: invalid wait_until"
        );
        ensure!(self.session.len() <= 128, "bad_request: session too long");
        ensure!(
            self.kind == "render" || self.outputs.is_empty(),
            "bad_request: outputs only apply to render"
        );
        for (i, k) in self.outputs.iter().enumerate() {
            ensure!(
                BUNDLE.contains(&k.as_str()) && !self.outputs[..i].contains(k),
                "bad_request: invalid or duplicate output {k}"
            );
        }
        ensure!(
            self.block.iter().all(|s| matches!(
                s.as_str(),
                "image" | "font" | "style" | "script" | "media" | "popup"
            )),
            "bad_request: unknown resource category"
        );
        ensure!(
            match self.kind.as_str() {
                "tables" => matches!(self.format.as_str(), "" | "json" | "csv"),
                "screenshot" | "render" =>
                    matches!(self.format.as_str(), "" | "jpeg" | "jpg" | "png"),
                _ => self.format.is_empty(),
            },
            "bad_request: invalid format"
        );
        ensure!(
            !self.insecure,
            "unsupported: skipping TLS verification is unavailable"
        );
        Ok(())
    }
    pub fn wants(&self, k: &str) -> bool {
        match self.kind.as_str() {
            "render" if self.outputs.is_empty() => matches!(k, "screenshot" | "markdown" | "html"),
            "render" => self.outputs.iter().any(|s| s == k),
            "evaluate" => k == "data",
            other => k == other,
        }
    }
    pub fn blocked(&self, class: &str) -> bool {
        self.block.iter().any(|s| s == class)
    }
}

pub fn failure(err: &anyhow::Error, id: &str) -> (u8, u16, V) {
    let text = err.to_string();
    let (code, msg) = text.split_once(": ").unwrap_or(("internal", &text));
    let (exit, status) = match code {
        "bad_request" | "bad_url" => (2, 400),
        "io" => (3, 500),
        "timeout" => (5, 504),
        "blocked" => (4, 403),
        "not_found" => (4, 404),
        "too_large" | "connect_failed" | "dns_failed" | "tls_failed" | "proxy_failed"
        | "protocol_error" | "too_many_redirects" => (4, 502),
        "no_such_element" | "script_error" => (6, 422),
        "unsupported" => (6, 501),
        "busy" => (6, 429),
        "session_busy" => (6, 409),
        _ => (6, 500),
    };
    (
        exit,
        status,
        json!({"error":{"code":code,"message":msg},"request_id":id}),
    )
}
