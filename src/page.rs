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
    pub pending_images: Vec<Url>,
    pub content: Content,
    pub options: PageOptions,
    pub url: Url,
    pub status: u16,
    pub headers: V,
    pub encoding: &'static str,
    pub source: Option<String>,
    pub notes: Vec<String>,
    pub markdown: Option<String>,
    pub folder: Option<std::path::PathBuf>,
    pub images: std::collections::HashMap<String, Vec<u8>>,
}
pub fn quote(s: &str) -> String {
    V::from(s).to_string()
}
pub fn script_error(e: impl std::fmt::Display) -> anyhow::Error {
    anyhow!("script_error: {e}")
}
pub(crate) fn has_device_overrides(j: &Job) -> bool {
    if j.dark || j.reduced_motion || j.print_media {
        return true;
    }
    j.emulation.as_object().is_some_and(|obj| {
        obj.iter().any(|(k, v)| {
            if v.is_null() {
                return false;
            }
            match k.as_str() {
                "width" => v.as_u64() != Some(u64::from(j.width)),
                "height" => v.as_u64() != Some(u64::from(j.height)),
                "scale" => v.as_f64().is_none_or(|s| s as f32 != j.scale),
                _ => true,
            }
        })
    })
}

pub(crate) fn device_patch_script(settings: &V) -> String {
    format!(
        "if(!globalThis.__crowserDevice){{{}}}\nglobalThis.__crowserDevice({settings})",
        include_str!("web.js")
    )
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

pub(crate) struct Prepared {
    pub(crate) input: net::Input,
    pub(crate) options: PageOptions,
    pub(crate) start: Instant,
    interactive: bool,
}

impl Session {
    pub fn open(&mut self, j: &Job, interactive: bool) -> Result<Tab> {
        let prepared = self.prepare(j, interactive)?;
        self.open_prepared(j, prepared)
    }

    pub(crate) fn prepare(&mut self, j: &Job, interactive: bool) -> Result<Prepared> {
        let start = Instant::now();
        let url = net::parse_url(&j.url)?;
        let mut options = self.options(j, &url)?;
        let input = self.load(j, &mut options, url, interactive)?;
        Ok(Prepared {
            input,
            options,
            start,
            interactive,
        })
    }

    pub(crate) fn open_prepared(&mut self, j: &Job, prepared: Prepared) -> Result<Tab> {
        let Prepared {
            input,
            mut options,
            start,
            interactive,
        } = prepared;
        let net::Input {
            mut url,
            mut status,
            mut html,
            markdown,
            mime,
            encoding,
            raw_source,
            headers,
            response_fields,
        } = input;
        let source = interactive.then(|| raw_source.unwrap_or_else(|| html.clone()));
        let mut notes = Vec::new();
        let xml = mime.ends_with("+xml") || matches!(mime.as_str(), "text/xml" | "application/xml");
        let parse_source = |html: &str, url: &Url, js: bool| {
            if !xml {
                return parse(html, url, js);
            }
            let arena = std::rc::Rc::new(std::cell::RefCell::new(Dom::new()));
            let root = arena.borrow().document();
            {
                let mut dom = arena.borrow_mut();
                let info = dom.document_data_mut();
                info.url = Some(url.clone());
                info.is_xml = true;
                info.content_type = Some(mime.clone());
            }
            catpaw_dom::parse_xml_into(&arena, root, html);
            std::rc::Rc::into_inner(arena)
                .expect("XML parser released arena")
                .into_inner()
        };
        let raw = markdown.then(|| html.clone());
        // Parse only once on script-free pages, including large scraping jobs.
        let mut needs_script = j.javascript && !j.blocked("script") && has_active_markup(&html);
        // Data blocks (for example JSON-LD) do not require a JavaScript realm.
        let mut parsed = None;
        if needs_script && html.contains("type=") && !interactive && !j.wants("data") {
            let dom = parse_source(&html, &url, true);
            needs_script = active_elements(&dom);
            parsed = Some(dom)
        }
        let refresh = || {
            response_fields
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("refresh"))
                || html.as_bytes().split(|&b| b == b'<').any(|tag| {
                    tag.get(..4)
                        .is_some_and(|s| s.eq_ignore_ascii_case(b"meta"))
                        && tag
                            .split(|&b| b == b'>')
                            .next()
                            .unwrap_or_default()
                            .windows(7)
                            .any(|s| s.eq_ignore_ascii_case(b"refresh"))
                })
        };
        let live = interactive
            || needs_script
            || j.wants("data")
            || !j.actions.is_empty()
            || !j.wait_function.is_empty()
            || !self.init.is_empty()
            || (j.javascript && !j.blocked("script") && refresh());
        let content = if live {
            if !j.javascript
                || j.blocked("script")
                || !j.block.is_empty()
                || !j.block_hosts.is_empty()
            {
                let mut d = parse_source(&html, &url, j.javascript);
                for id in d.descendants(d.document()).collect::<Vec<_>>() {
                    let kind = match read::tag(&d, id) {
                        "script" => "script",
                        "link" | "style" => "style",
                        "object" | "embed" if catpaw_web::frames::document_embed(&d, id) => "frame",
                        "object" | "embed" | "img" | "picture" => "image",
                        "frame" | "iframe" => "frame",
                        "video" | "audio" | "source" => "media",
                        _ => "",
                    };
                    let deny = (!j.javascript && kind == "script")
                        || j.blocked(kind)
                        || d.attr(id, "src")
                            .or(d.attr(id, "href"))
                            .or_else(|| {
                                d.attr(id, "data")
                                    .filter(|_| d.is_html_element(id, "object"))
                            })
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
                html = if xml {
                    catpaw_dom::serialize::to_xml(&d, d.document())
                } else {
                    catpaw_dom::to_html(&d, d.document(), true)
                };
            }
            let mut sources = Vec::new();
            if j.javascript && !j.blocked("script") && needs_script {
                let prepared =
                    prepare_scripts(html, &url, j, &options, encoding, start, &mut notes)?;
                html = prepared.0;
                sources = prepared.1;
            }
            // Standard viewport metrics already come from PageConfig. Only
            // active emulation overrides and explicit media overrides need the
            // dynamic device hook at document start. Later runtime updates
            // install it lazily on demand.
            if has_device_overrides(j) {
                let mut device = json!({"dark":j.dark,"reduce":j.reduced_motion,"print":j.print_media,"width":j.width,"height":j.height,"scale":j.scale});
                if let Some(settings) = j.emulation.as_object() {
                    device.as_object_mut().unwrap().extend(settings.clone());
                }
                // The child has its own viewport and uses the opener's
                // device defaults only for non-geometric settings.
                let platform = format!(
                    "{}\n(d=>{{if(window!==top||window.opener){{delete d.width;delete d.height;}}__crowserDevice(d)}})({device});",
                    include_str!("web.js")
                );
                options.document_start = Some(platform.into());
            }
            if !self.init.is_empty() && j.observe_http {
                // Controller scripts are not parser-created author nodes. Run
                // them before the parser without altering the document bytes.
                let mut source = options
                    .document_start
                    .as_deref()
                    .unwrap_or_default()
                    .to_owned();
                for init in &self.init {
                    source.push_str("\n;try{\n");
                    source.push_str(init);
                    source.push_str("\n}catch(error){console.error(error)}\n");
                }
                options.document_start = Some(source.into());
            } else if !self.init.is_empty() {
                let source = self.init.join("\n;\n").replace("</script", "<\\/script");
                let pre = format!("<script>{source}\ndocument.currentScript?.remove()</script>");
                let offset = html
                    .find('>')
                    .filter(|_| {
                        html.get(..9)
                            .is_some_and(|s| s.eq_ignore_ascii_case("<!doctype"))
                    })
                    .map_or(0, |i| i + 1);
                html.insert_str(offset, &pre);
            }
            let time_left = Duration::from_millis(j.timeout_ms).saturating_sub(start.elapsed());
            options.net.timeout = time_left.mul_f32(0.8).max(Duration::from_millis(1));
            let mut p = Page::from_decoded_response(
                &url,
                &html,
                encoding,
                &mime,
                response_fields,
                &options,
            )
            .map_err(script_error)?;
            if !sources.is_empty() && p.url() == url {
                // The fallback decoder stages bytes in data URLs. Restore each
                // unchanged source attribute before exposing the live document.
                let mut dom = p.state().dom.borrow_mut();
                for id in read::all(&dom, dom.document(), "script[src]") {
                    if let Some(attr) = dom
                        .element_mut(id)
                        .and_then(|e| e.attrs.iter_mut().find(|v| &**v.local() == "src"))
                        && let Some(index) =
                            sources.iter().position(|(data, _)| data == &attr.value)
                    {
                        attr.value = sources.remove(index).1;
                    }
                }
            }

            if !j.blocked("style") && p.dom().has_sheets() {
                let preloads: Vec<(usize, catpaw_dom::NodeId)> = {
                    let dom = p.dom();
                    dom.descendants(dom.document())
                        .filter(|&n| dom.is_html_element(n, "link"))
                        .enumerate()
                        .take(64)
                        .filter(|&(_, n)| dom.attr(n, "rel") == Some("preload"))
                        .collect()
                };
                for (index, n) in preloads {
                    if p.dom().attr(n, "as") != Some("style")
                        && p.eval(&format!("document.querySelectorAll('link')[{index}].as"))
                            .as_deref()
                            != Ok("style")
                    {
                        continue;
                    }
                    let href = p.dom().attr(n, "href").and_then(|s| url.join(s).ok());
                    if let Some(link) = href
                        && let Ok(sheet) = net::asset(&options, j, &link, None)
                    {
                        let css = quote(&String::from_utf8_lossy(&sheet));
                        let js = format!(
                            r#"(()=>{{
                            let el=document.querySelectorAll('link')[{index}];
                            if(!el)return;
                            el.dispatchEvent(new Event('load'));
                            if(el.rel==='stylesheet'){{
                                const style=document.createElement('style');style.textContent={css};
                                document.head.appendChild(style);
                            }}
                        }})()"#
                        );
                        let _ = p.eval(&js);
                    }
                }
            }
            if p.url() != url {
                url = p.url();
                status = p.document().status
            }
            if !p.state().errors.borrow().is_empty() {
                notes.extend(p.state().errors.borrow().iter().take(10).cloned())
            }
            Content::Live(Box::new(p))
        } else {
            Content::Static(Box::new(
                parsed.unwrap_or_else(|| parse_source(&html, &url, j.javascript)),
            ))
        };
        let mut tab = Tab {
            pending_images: Vec::new(),
            content,
            options,
            encoding,
            url: url.clone(),
            status,
            headers,
            source,
            notes,
            folder: if self.files && j.html.is_none() && url.scheme() == "file" {
                url.to_file_path()
                    .ok()
                    .and_then(|p| p.canonicalize().ok())
                    .and_then(|p| p.parent().map(std::path::Path::to_owned))
            } else {
                None
            },
            markdown: raw,
            images: Default::default(),
        };
        if !markdown && live && !j.blocked("image") {
            tab.load_images(j, start + Duration::from_millis(j.timeout_ms))?;
        }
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
// Legacy pages supply a fallback charset for classic scripts. A short deadline
// must leave time for the parser to finish even when a blocking request stalls.
fn prepare_scripts(
    html: String,
    url: &Url,
    j: &Job,
    opt: &PageOptions,
    encoding: &str,
    start: Instant,
    notes: &mut Vec<String>,
) -> Result<(String, Vec<(String, String)>)> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use encoding_rs::Encoding;
    if (encoding == "UTF-8" && j.timeout_ms > 5000) || !matches!(url.scheme(), "http" | "https") {
        return Ok((html, vec![]));
    }
    let mut sources = vec![];
    let mut doc = parse(&html, url, true);
    let mut changed = false;
    let mut timeout = false;
    let mut staged = 0usize;
    for n in read::all(&doc, doc.document(), "script") {
        if timeout {
            doc.detach(n);
            continue;
        }
        let Some(src) = doc.attr(n, "src").and_then(|s| url.join(s).ok()) else {
            continue;
        };
        if src.origin() != url.origin()
            || net::host_blocked(j, &src)
            || ["integrity", "async", "defer", "crossorigin", "nomodule"]
                .iter()
                .any(|s| doc.attr(n, s).is_some())
            || !matches!(
                doc.attr(n, "type"),
                None | Some("" | "application/javascript" | "text/javascript")
            )
        {
            continue;
        }
        let fallback = doc
            .attr(n, "charset")
            .and_then(|s| Encoding::for_label(s.as_bytes()))
            .or_else(|| Encoding::for_label(encoding.as_bytes()))
            .unwrap_or(encoding_rs::UTF_8);
        if fallback == encoding_rs::UTF_8 && j.timeout_ms > 5000 {
            continue;
        }
        let left = Duration::from_millis(j.timeout_ms).saturating_sub(start.elapsed());
        let net = catpaw_engine::SharedNet::new(catpaw_net::NetConfig {
            timeout: left.mul_f32(0.70).max(Duration::from_millis(1)),
            ..opt.net.clone()
        })?;
        let mut request = catpaw_net::RequestOptions {
            destination: "Script",
            follow_redirects: false,
            ..Default::default()
        };
        request.headers.insert("accept", "*/*".parse()?);
        let resp = match net.block_on(net.client().request(http::Method::GET, &src, request)) {
            Ok(resp) if resp.status.is_success() => resp,
            Err(catpaw_net::NetError::Timeout(_)) => {
                timeout = true;
                changed = true;
                doc.detach(n);
                notes.push("page did not settle: stopped loading scripts at deadline".into());
                continue;
            }
            _ => continue,
        };
        let enc = resp
            .charset()
            .and_then(|s| Encoding::for_label(s.as_bytes()))
            .unwrap_or(fallback);
        let script = enc.decode(&resp.body).0;
        staged += script.len();
        ensure!(
            staged <= 32 * 1024 * 1024,
            "too_large: script budget exceeded"
        );
        let data = format!(
            "data:application/javascript;base64,{}",
            STANDARD.encode(script.as_bytes())
        );
        sources.push((data.clone(), doc.attr(n, "src").unwrap_or_default().into()));
        doc.element_mut(n)
            .unwrap()
            .attrs
            .iter_mut()
            .find(|v| &**v.local() == "src")
            .unwrap()
            .value = data;
        changed = true
    }
    Ok((
        if changed {
            catpaw_dom::to_html(&doc, doc.document(), true)
        } else {
            html
        },
        sources,
    ))
}
pub(crate) fn active_elements(dom: &Dom) -> bool {
    dom.descendants(dom.document()).any(|id| {
        let Some(el) = dom.element(id) else {
            return false;
        };
        match read::tag(dom, id) {
            "script" => {
                let mime = el
                    .attr("type")
                    .unwrap_or_default()
                    .split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                mime.is_empty()
                    || mime == "module"
                    || mime.contains("javascript")
                    || mime.contains("ecmascript")
                    || mime == "text/jscript"
                    || mime == "text/livescript"
            }
            "iframe" | "frame" | "object" | "embed" => true,
            _ => el.attrs.iter().any(|a| a.local().starts_with("on")),
        }
    })
}

/// Keep small, passive inline reads on the calling thread. The full page
/// path still owns active content, external sheets, long jobs and any
/// unbounded nesting that needs the larger worker stack.
pub(crate) fn inline_read(j: &Job) -> bool {
    let Some(html) = j.html.as_deref() else {
        return false;
    };
    if !matches!(
        j.kind.as_str(),
        "text" | "markdown" | "links" | "tables" | "extract" | "render"
    ) || j.wants("data")
        || j.wants("screenshot")
        || !j.actions.is_empty()
        || !j.selector.is_empty()
        || !j.script.is_empty()
        || !j.wait_for.is_empty()
        || !j.wait_function.is_empty()
        || j.advance_ms != 0
        || j.delay_ms != 0
        || j.timeout_ms < 5000
        || html.len() > 65536
        || html.contains('@')
        || has_active_markup(html)
    {
        return false;
    }
    // Bound the total number of elements as well as explicit nesting.
    // Don't trust arbitrary end tags to balance the stack. Ordinary table
    // cells and rows auto-close at the next cell, row or table boundary.
    let mut stack: [&[u8]; 64] = [&[]; 64];
    let mut depth = 0usize;
    for (i, tag) in html.as_bytes().split(|&c| c == b'<').skip(1).enumerate() {
        if i >= 1024 {
            return false;
        }
        let (closing, tag) = tag.strip_prefix(b"/").map_or((false, tag), |t| (true, t));
        let name = tag
            .split(|c| c.is_ascii_whitespace() || matches!(c, b'>' | b'/'))
            .next()
            .unwrap_or_default();
        if name.eq_ignore_ascii_case(b"link")
            || name.eq_ignore_ascii_case(b"meta")
            || name.is_empty()
            || !tag.contains(&b'>')
        {
            return false;
        }
        if closing {
            if depth == 0 || !stack[depth - 1].eq_ignore_ascii_case(name) {
                return false;
            }
            depth -= 1;
        } else if !matches!(name, b"tr" | b"td" | b"th" | b"!doctype") {
            if depth == stack.len() {
                return false;
            }
            stack[depth] = name;
            depth += 1;
        }
    }
    true
}

fn has_active_markup(html: &str) -> bool {
    // A conservative scan keeps pages with event attributes on the active path.
    // False positives cost a realm, false negatives would change the result.
    for chunk in html.as_bytes().split(|&c| c == b'<') {
        let name = chunk
            .split(|c| c.is_ascii_whitespace() || matches!(c, b'>' | b'/'))
            .next()
            .unwrap_or_default();
        if [
            b"script".as_slice(),
            b"iframe",
            b"frame",
            b"object",
            b"embed",
        ]
        .iter()
        .any(|s| s.eq_ignore_ascii_case(name))
        {
            return true;
        }
        let attrs = chunk.split(|&c| c == b'>').next().unwrap_or_default();
        if attrs.contains(&b'=')
            && attrs
                .split(u8::is_ascii_whitespace)
                .any(|v| v.len() > 2 && v[..2].eq_ignore_ascii_case(b"on"))
        {
            return true;
        }
    }
    false
}
impl Tab {
    pub fn live(&mut self) -> Result<&mut Page> {
        match &mut self.content {
            Content::Live(p) => Ok(p),
            _ => bail!("unsupported: action requires active page"),
        }
    }
    pub fn with_frame_dom<T>(&self, f: impl FnOnce(&Dom) -> T) -> T {
        if let Content::Live(page) = &self.content
            && let Some(state) = page.frame_state(page.current_frame())
        {
            return f(&state.dom.borrow());
        }
        self.with_dom(f)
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
        if kind == "html" {
            return self.with_dom(|dom| read::html(dom, j).map(Into::into));
        }
        if kind == "markdown"
            && let Some(md) = &self.markdown
        {
            return Ok(md.clone().into());
        }
        self.with_dom(|d| {
            let r = Reader::styled(d, &self.url, j, Some(&self.options), self.folder.as_deref())?;
            Ok(match kind {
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
        let value = page
            .eval_json_with_await_budget(src, &limits, limits.wall.as_secs_f64() * 1000.)
            .map_err(script_error)?;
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
    fn load_images(&mut self, j: &Job, deadline: Instant) -> Result<()> {
        // The DOM latches nameable tags, including every HTML img,
        // even when detached or lacking a name attribute.
        if !self.with_dom(|dom| dom.may_have_named_elements()) {
            return Ok(());
        }
        let base = self.live()?.state().base_url();
        let device = catpaw_style::StyleOptions {
            viewport_width: j.width as f32,
            viewport_height: j.height as f32,
            device_pixel_ratio: j.scale,
            base_url: base.clone(),
            dark_mode: j.dark,
        };
        let urls = self.with_dom(|d| {
            read::all(d, d.document(), "img")
                .into_iter()
                .take(128)
                .filter_map(|node| {
                    base.join(catpaw_web::image_source(d, node, &device)?.0)
                        .ok()
                })
                .collect::<Vec<_>>()
        });
        let mut size = 0usize;
        for url in urls {
            if self.live()?.state().canvases.requested_image(url.as_str())
                || self.images.contains_key(url.as_str())
                || size >= 64 * 1024 * 1024
            {
                continue;
            }
            if Instant::now() >= deadline {
                break;
            }
            if self
                .options
                .net
                .inspection
                .as_ref()
                .is_some_and(|log| log.intercepts("Image", &url))
            {
                self.pending_images.push(url.clone());
                self.images.insert(url.to_string(), Vec::new());
                continue;
            }
            let mut opt = self.options.clone();
            opt.net.timeout = deadline
                .saturating_duration_since(Instant::now())
                .min(Duration::from_secs(3));
            let bytes = net::asset(&opt, j, &url, self.folder.as_deref()).unwrap_or_default();
            size += bytes.len();
            self.image_ready(url.as_str(), bytes)?;
        }
        Ok(())
    }
    pub fn image_ready(&mut self, url: &str, bytes: Vec<u8>) -> Result<()> {
        let (w, h) = image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok())
            .or_else(|| catpaw_web::raster_images::extra_dimensions(&bytes))
            .or_else(|| {
                catpaw_web::svg_raster::render(&bytes, None).map(|pix| (pix.width(), pix.height()))
            })
            .unwrap_or((0, 0));
        if url.starts_with("data:") {
            let page = self.live()?.state();
            page.canvases.store_image_at(url, &bytes, page.clock.peek());
        }
        self.images.insert(url.to_owned(), bytes);
        self.live()?.image_ready(url, w, h);
        Ok(())
    }
    pub fn snapshot(&self, j: &Job) -> Result<capture::Shot> {
        capture::shot(self, j)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_bounded_passive_reads_use_the_cli_stack() {
        let mut j = Job {
            kind: "text".into(),
            html: Some("<p>hi</p>".into()),
            ..Job::default()
        };
        assert!(inline_read(&j));
        for markup in [
            "<script>for(;;){}</script>",
            "<IFRAME src='/'>",
            "<link/rel=stylesheet href='/'>",
            "<meta http-equiv=refresh>",
            "<div onclick='f()'>",
            "<style>@import '/sheet';</style>",
            "<div></p>",
            &"<section>".repeat(65),
        ] {
            j.html = Some(markup.into());
            assert!(!inline_read(&j), "{markup}");
        }
        j.html = Some("<div>hello</div>".into());
        j.timeout_ms = 10;
        assert!(!inline_read(&j));
    }

    #[test]
    fn lazy_extensions_keep_realm_intrinsics_and_deleted_globals() {
        std::thread::Builder::new()
            .stack_size(crate::STACK)
            .spawn(|| {
                let mut tab = Session::default().open(&Job {
                    html: Some("<!doctype html><body>".into()),
                    ..Job::default()
                }, true).unwrap();
                let value = tab.eval(r#"(() => {
                    const d = document.createElement("div"), append = d.appendHTML;
                    globalThis.Element = 42;
                    globalThis.TextTrack = null;
                    delete globalThis.CloseWatcher;
                    delete globalThis.TouchList;
                    delete globalThis.ShadowRoot;
                    append.call(d, "<em>ok</em>");
                    const touch = new Touch({identifier: 3, target: d});
                    const event = new TouchEvent("touchstart", {touches: [touch]});
                    return [d.innerHTML, append === d.appendHTML, event.touches[0] === touch,
                        navigator.userActivation instanceof UserActivation, Element, TextTrack,
                        "CloseWatcher" in globalThis, "TouchList" in globalThis, "ShadowRoot" in globalThis];
                })()"#).unwrap();
                assert_eq!(value, json!(["<em>ok</em>", true, true, true, 42, null, false, false, false]));
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
