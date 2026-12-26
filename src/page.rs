//! One loaded document. Query-only loads can stay in the HTML arena until an
//! observable script, frame, timer, navigation or input event needs a JS realm.
use crate::{
    capture,
    job::Job,
    net::{self, Session},
    read::{self, Reader},
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use catpaw_dom::{Dom, HtmlParseOptions, parse_html};
use catpaw_engine::{LoopLimits, Page, PageOptions};
use serde_json::{Value as V, json};
use std::time::{Duration, Instant};
use url::Url;

pub enum Content {
    Static(Box<Dom>),
    Live(Box<Page>),
}
pub struct Tab {
    pub content: Content,
    pub options: PageOptions,
    pub url: Url,
    pub status: u16,
    pub headers: V,
    pub notes: Vec<String>,
    pub markdown: Option<String>,
    pub job: Job,
}
pub fn quote(s: &str) -> String {
    V::from(s).to_string()
}
pub fn script_error(e: impl std::fmt::Display) -> anyhow::Error {
    anyhow!("script_error: {e}")
}
pub fn parse(html: &str, url: &Url, js: bool) -> Dom {
    parse_html(
        html,
        &HtmlParseOptions {
            scripting_enabled: js,
            url: Some(url.clone()),
            ..Default::default()
        },
    )
    .dom
}

impl Session {
    pub fn open(&mut self, j: &Job, interactive: bool) -> Result<Tab> {
        let start = Instant::now();
        let url = net::parse_url(&j.url)?;
        let mut options = self.options(j, &url)?;
        let net::Input {
            mut url,
            mut status,
            mut html,
            markdown,
            headers,
        } = self.load(j, &mut options, url)?;
        let mut notes = Vec::new();
        let raw = markdown.then(|| html.clone());
        // Parse only once on script-free pages, including large scraping jobs.
        let needs_script = j.javascript && !j.blocked("script") && regex_script(&html);
        let live = interactive
            || needs_script
            || j.wants("data")
            || !j.actions.is_empty()
            || !j.wait_function.is_empty()
            || !self.init.is_empty();
        let content = if live {
            if !j.javascript
                || j.blocked("script")
                || !j.block.is_empty()
                || !j.block_hosts.is_empty()
            {
                let mut d = parse(&html, &url, j.javascript);
                for id in d.descendants(d.document()).collect::<Vec<_>>() {
                    let kind = match read::tag(&d, id) {
                        "script" => "script",
                        "link" | "style" => "style",
                        "img" | "picture" => "image",
                        "video" | "audio" | "source" => "media",
                        _ => "",
                    };
                    let deny = (!j.javascript && kind == "script")
                        || j.blocked(kind)
                        || d.attr(id, "src")
                            .or(d.attr(id, "href"))
                            .and_then(|src| url.join(src).ok())
                            .is_some_and(|u| net::host_blocked(j, &u));
                    if deny {
                        d.detach(id);
                        continue;
                    }
                    if (!j.javascript || j.blocked("script"))
                        && let Some(e) = d.element_mut(id)
                    {
                        e.attrs.retain(|a| !a.local().starts_with("on"))
                    }
                }
                html = catpaw_dom::to_html(&d, d.document(), true);
            }
            if !self.init.is_empty() {
                let source = self.init.join("\n;\n").replace("</script", "<\\/script");
                let pre = format!("<script>{source}\ndocument.currentScript?.remove()</script>");
                let offset = html
                    .find('>')
                    .filter(|_| html.to_ascii_lowercase().starts_with("<!doctype"))
                    .map_or(0, |i| i + 1);
                html.insert_str(offset, &pre);
            }
            let p = Page::from_html(&url, &html, &options).map_err(script_error)?;
            if p.url() != url {
                url = p.url();
                status = p.document().status
            }
            if !p.state().errors.borrow().is_empty() {
                notes.extend(p.state().errors.borrow().iter().take(10).cloned())
            }
            Content::Live(Box::new(p))
        } else {
            Content::Static(Box::new(parse(&html, &url, j.javascript)))
        };
        let mut tab = Tab {
            content,
            options,
            url,
            status,
            headers,
            notes,
            markdown: raw,
            job: j.clone(),
        };
        if !markdown {
            tab.perform(j, start + Duration::from_millis(j.timeout_ms))?
        }
        self.remember(&tab);
        Ok(tab)
    }
    pub fn remember(&mut self, tab: &Tab) {
        if let Content::Live(p) = &tab.content {
            self.jar = Some(p.net().client().cookies().to_json());
            self.storage = p.storage_snapshot();
        } else {
            self.jar = tab.options.net.cookies_json.clone()
        }
    }
}
fn regex_script(html: &str) -> bool {
    use std::sync::OnceLock;
    static ACTIVE: OnceLock<regex::Regex> = OnceLock::new();
    ACTIVE
        .get_or_init(|| {
            regex::Regex::new(
                r"(?i)<(?:script|iframe|frame|object)\b|\son(?:load|error|pageshow|focus)\s*=",
            )
            .unwrap()
        })
        .is_match(html)
}
impl Tab {
    pub fn live(&mut self) -> Result<&mut Page> {
        match &mut self.content {
            Content::Live(p) => Ok(p),
            _ => bail!("unsupported: action requires active page"),
        }
    }
    pub fn with_dom<T>(&self, f: impl FnOnce(&Dom) -> T) -> T {
        match &self.content {
            Content::Static(d) => f(d),
            Content::Live(p) => f(&p.dom()),
        }
    }
    pub fn title(&self) -> String {
        self.with_dom(read::title)
    }
    pub fn read(&self, kind: &str, j: &Job) -> Result<V> {
        if kind == "markdown"
            && let Some(md) = &self.markdown
        {
            return Ok(md.clone().into());
        }
        self.with_dom(|d| {
            let r = Reader::new(d, &self.url, j)?;
            Ok(match kind {
                "html" => r.html().into(),
                "text" => r.text(false).into(),
                "markdown" => r.text(true).into(),
                "metadata" => r.metadata(),
                "links" => r.links(),
                "extract" => r.extract(&j.spec),
                "tables" if j.format == "csv" => r.csv().into(),
                "tables" => json!(r.tables()),
                _ => bail!("unsupported: {kind}"),
            })
        })
    }
    pub fn eval(&mut self, src: &str) -> Result<V> {
        let limits = self.options.limits.clone();
        let page = self.live()?;
        // Keep the completion value, including multi-statement scripts and promises.
        let code = format!(
            "Promise.resolve((0,eval)({})).then(v=>JSON.stringify(v,(_,v)=>typeof v==='bigint'?String(v):v)??'null')",
            quote(src)
        );
        let value = page.eval_awaited(&code, &limits).map_err(script_error)?;
        let v = serde_json::from_str(&value)
            .map_err(|e| script_error(format!("invalid script result: {e}")))?;
        page.follow_navigations().map_err(script_error)?;
        self.url = page.url();
        Ok(v)
    }
    pub fn has(&self, sel: &str) -> bool {
        self.with_dom(|d| read::first(d, d.document(), sel).is_some())
    }
    pub fn advance(&mut self, ms: u64) {
        if let Content::Live(p) = &mut self.content {
            let limit = LoopLimits {
                virtual_ms: ms as f64,
                ..self.options.limits.clone()
            };
            let end = p.state().clock.peek() + ms as f64;
            p.settle(&limit);
            p.state().clock.advance_to(end);
        }
    }
    fn wait(&mut self, selector: &str, expr: &str, deadline: Instant) -> Result<()> {
        loop {
            if (selector.is_empty() || self.has(selector))
                && (expr.is_empty() || self.eval(&format!("Boolean(({expr}))"))? == true)
            {
                return Ok(());
            }
            if Instant::now() >= deadline || matches!(self.content, Content::Static(_)) {
                bail!("timeout: waiting for {selector}{expr}")
            }
            self.advance(25);
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn delay(&mut self, ms: u64, deadline: Instant) -> Result<()> {
        let span = Duration::from_millis(ms);
        ensure!(
            span <= deadline.saturating_duration_since(Instant::now()),
            "timeout: delay exceeded job deadline"
        );
        std::thread::sleep(span);
        self.advance(ms);
        Ok(())
    }
    fn perform(&mut self, j: &Job, deadline: Instant) -> Result<()> {
        if j.advance_ms > 0 {
            self.advance(j.advance_ms)
        }
        self.wait(&j.wait_for, &j.wait_function, deadline)?;
        if j.delay_ms > 0 {
            self.delay(j.delay_ms, deadline)?
        }
        for action in &j.actions {
            self.act(action, deadline)?
        }
        ensure!(Instant::now() < deadline, "timeout: page exceeded deadline");
        Ok(())
    }
    pub fn act(&mut self, a: &V, deadline: Instant) -> Result<()> {
        ensure!(Instant::now() < deadline, "timeout: action deadline");
        let val = |k: &str| a[k].as_str().unwrap_or_default();
        if let Some(src) = a["evaluate"].as_str() {
            self.eval(src)?;
            return Ok(());
        }
        if let Some(sel) = a["wait_for"].as_str().or(a["wait_selector"].as_str()) {
            return self.wait(sel, "", deadline);
        }
        if let Some(src) = a["wait_function"].as_str() {
            return self.wait("", src, deadline);
        }
        if let Some(ms) = a["delay_ms"].as_u64() {
            return self.delay(ms, deadline);
        }
        if let Some(ms) = a["advance_ms"].as_u64() {
            self.advance(ms);
            return Ok(());
        }
        if let Some(s) = a.get("scroll") {
            let target = if let Some(sel) = s["selector"].as_str() {
                format!("document.querySelector({})", quote(sel))
            } else {
                "window".into()
            };
            let x = s["x"].as_f64().unwrap_or_default();
            let y = s["y"].as_f64().unwrap_or_default();
            ensure!(
                x != 0. || y != 0.,
                "bad_request: scroll needs nonzero x or y"
            );
            self.eval(&format!("{target}.scrollBy({x},{y})"))?;
            return Ok(());
        }
        let limits = self.options.limits.clone();
        let page = self.live()?;
        let err = |e: catpaw_engine::ActionError| anyhow!("no_such_element: {e}");
        if let Some(s) = a["click"].as_str() {
            page.click(s).map_err(err)?
        } else if let Some(s) = a["hover"].as_str() {
            page.hover(s).map_err(err)?
        } else if let Some(s) = a["type"].as_str() {
            page.focus(s).map_err(err)?;
            page.type_text(a["text"].as_str().context("bad_request: type needs text")?)
                .map_err(err)?
        } else if let Some(s) = a["fill"].as_str() {
            page.fill(s, val("value")).map_err(err)?
        } else if let Some(s) = a["select"].as_str() {
            page.select(s, val("value")).map_err(err)?
        } else if let Some(s) = a["check"].as_str() {
            page.set_checked(s, a["checked"].as_bool().unwrap_or(true))
                .map_err(err)?
        } else if let Some(key) = a["press"].as_str() {
            if let Some(s) = a["selector"].as_str() {
                page.focus(s).map_err(err)?
            }
            page.press(key).map_err(err)?
        } else {
            bail!("bad_request: unknown action")
        }
        page.settle(&limits);
        page.follow_navigations().map_err(script_error)?;
        self.url = page.url();
        Ok(())
    }
    pub fn snapshot(&self, j: &Job) -> Result<capture::Shot> {
        capture::shot(self, j)
    }
}
