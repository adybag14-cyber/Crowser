//! Reading the live arena. Port of pkg/extract/{tree,read,write,markdown,main_content}.
use crate::job::Job;
use anyhow::{Result, bail};
use catpaw_dom::{Dom, NodeId as Id, to_html};
use catpaw_style::{Selectors, StyleEngine, StyleOptions, query};
use serde_json::{Value as V, json};
use std::collections::HashSet;
use url::Url;

mod data;
mod grid;
pub(crate) mod linear;
mod markup;

pub fn first(d: &Dom, root: Id, css: &str) -> Option<Id> {
    if css.is_empty() || css == ":scope" {
        return Some(root);
    }
    query::query_first(d, root, &Selectors::parse(css)?)
}
fn selected_root(dom: &Dom, job: &Job) -> Result<Id> {
    let Some(root) = first(dom, dom.document(), &job.selector) else {
        bail!("no_such_element: nothing matches {}", job.selector)
    };
    Ok(root)
}

/// Serializing markup never needs URL resolution or a visibility cascade.
pub fn html(dom: &Dom, job: &Job) -> Result<String> {
    let root = selected_root(dom, job)?;
    Ok(to_html(dom, root, root == dom.document()))
}

pub fn all(d: &Dom, root: Id, css: &str) -> Vec<Id> {
    if css.is_empty() || css == ":scope" {
        return vec![root];
    }
    Selectors::parse(css)
        .map(|s| query::query_all(d, root, &s))
        .unwrap_or_default()
}
pub fn tag(d: &Dom, n: Id) -> &str {
    d.local_name(n).map(|s| s.as_ref()).unwrap_or("")
}
pub fn collapse(s: &str) -> String {
    s.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}
pub fn title(d: &Dom) -> String {
    d.descendants(d.document())
        .find(|&node| d.is_html_element(node, "title"))
        .map(|n| collapse(&d.text_content(n)))
        .unwrap_or_default()
}

/// If every author declaration only removes boxes there is no cascade
/// conflict to resolve. Still use the real selector matcher. Inline style,
/// linked sheets, nested rules and all other declarations use full Stylo.
fn hiding_rules(dom: &Dom) -> Option<HashSet<Id>> {
    let mut hidden = HashSet::new();
    let root = dom.document();
    if first(dom, root, "[style],link[rel~=stylesheet]").is_some() {
        return None;
    }
    let mut total = 0;
    for sheet in all(dom, root, "style") {
        if dom.attr(sheet, "media").is_some() || dom.attr(sheet, "type").is_some() {
            return None;
        }
        let css = dom.text_content(sheet);
        if css.contains(['@', '/', '\\', '"', '\'']) {
            return None;
        }
        for rule in css.split_terminator('}') {
            let rule = rule.trim();
            if rule.is_empty() {
                continue;
            }
            let (selector, body) = rule.split_once('{')?;
            let (key, value) = body.trim().trim_end_matches(';').split_once(':')?;
            if !key.trim().eq_ignore_ascii_case("display")
                || !value.trim().eq_ignore_ascii_case("none")
            {
                return None;
            }
            total += 1;
            if total > 24 {
                return None;
            }
            let parsed = Selectors::parse(selector.trim())?;
            hidden.extend(query::query_all(dom, root, &parsed));
        }
    }
    Some(hidden)
}
pub struct Reader<'a> {
    pub dom: &'a Dom,
    pub root: Id,
    base: Url,
    url: &'a Url,
    job: &'a Job,
    style: Option<StyleEngine>,
    suppressed: HashSet<Id>,
}
impl<'a> Reader<'a> {
    pub fn new(dom: &'a Dom, url: &'a Url, job: &'a Job) -> Result<Self> {
        Self::styled(dom, url, job, None, None)
    }
    pub fn styled(
        dom: &'a Dom,
        url: &'a Url,
        job: &'a Job,
        options: Option<&catpaw_engine::PageOptions>,
        folder: Option<&std::path::Path>,
    ) -> Result<Self> {
        let root = selected_root(dom, job)?;
        let base = dom
            .descendants(dom.document())
            .find(|&node| dom.is_html_element(node, "base") && dom.attr(node, "href").is_some())
            .and_then(|id| url.join(dom.attr(id, "href")?).ok())
            .unwrap_or_else(|| url.clone());
        // Avoid building a style tree on documents with only browser defaults.
        let mut style = None;
        let mut suppressed = HashSet::new();
        if !matches!(job.kind.as_str(), "html" | "metadata")
            && !job.blocked("style")
            && first(dom, dom.document(), "style,[style],link[rel~=stylesheet]").is_some()
        {
            if let Some(hidden) = hiding_rules(dom) {
                suppressed = hidden
            } else {
                let mut st = StyleEngine::new(&StyleOptions {
                    viewport_width: job.width as _,
                    viewport_height: job.height as _,
                    device_pixel_ratio: job.scale as _,
                    dark_mode: job.dark,
                    base_url: base.clone(),
                });
                st.set_quirks_mode(dom.quirks_mode());
                for id in all(dom, dom.document(), "style,link[rel~=stylesheet]")
                    .into_iter()
                    .take(256)
                {
                    if tag(dom, id) == "style" {
                        st.add_author_stylesheet(&dom.text_content(id));
                    } else if let Some(opt) = options
                        && let Some(url) = dom.attr(id, "href").and_then(|s| base.join(s).ok())
                        && let Ok(css) = crate::net::asset(opt, job, &url, folder)
                    {
                        st.add_author_stylesheet(&String::from_utf8_lossy(&css));
                    }
                }
                st.restyle(dom);
                style = Some(st);
            }
        }
        Ok(Self {
            dom,
            root,
            base,
            url,
            job,
            style,
            suppressed,
        })
    }
    fn attr(&self, id: Id, name: &str) -> &str {
        self.dom.attr(id, name).unwrap_or_default()
    }
    fn abs(&self, raw: &str) -> String {
        let raw = raw.trim();
        if raw.is_empty()
            || raw.split_once(':').is_some_and(|(s, _)| {
                matches!(
                    s.to_ascii_lowercase().as_str(),
                    "javascript" | "vbscript" | "data"
                )
            })
        {
            return String::new();
        }
        self.base
            .join(raw)
            .map(Into::into)
            .unwrap_or_else(|_| raw.into())
    }
    fn skip(&self, n: Id) -> bool {
        let d = self.dom;
        if !d.is_element(n) {
            return false;
        }
        if self.job.main_only && n != self.root && !matches!(tag(d, n), "body" | "main") {
            if matches!(tag(d, n), "aside" | "nav" | "footer")
                || matches!(
                    self.attr(n, "role"),
                    "navigation" | "complementary" | "contentinfo" | "banner"
                )
            {
                return true;
            }
            for attr in ["id", "class"] {
                let raw = self.attr(n, attr);
                if raw.is_empty() {
                    continue;
                }
                let lower = raw.to_ascii_lowercase();
                if matches!(lower.as_str(), "ads" | "comments" | "menu") {
                    return true;
                }
                for part in lower.split_ascii_whitespace() {
                    if part.starts_with("has-") || part.starts_with("no-") {
                        continue;
                    }
                    if [
                        "sidebar",
                        "cookie",
                        "breadcrumb",
                        "newsletter",
                        "share-buttons",
                        "advert",
                        "social-links",
                        "related-posts",
                        "navbar",
                        "pagination",
                        "paywall",
                    ]
                    .iter()
                    .any(|w| part.contains(w))
                    {
                        return true;
                    }
                }
            }
        }
        if self.attr(n, "class").split_ascii_whitespace().any(|c| {
            matches!(
                c,
                "sr-only"
                    | "visually-hidden"
                    | "screen-reader-text"
                    | "material-icons"
                    | "material-symbols-outlined"
                    | "katex-html"
            )
        }) {
            return true;
        }
        match tag(d, n) {
            "head" | "title" | "style" | "script" | "template" | "datalist" | "select"
            | "textarea" | "canvas" | "progress" | "meter" | "source" | "track" | "rp" => {
                return true;
            }
            "noscript" if self.job.javascript => return true,
            "audio" if d.attr(n, "controls").is_none() => return true,
            "dialog" if d.attr(n, "open").is_none() => return true,
            _ => {}
        }
        if let Some(s) = &self.style {
            s.is_display_none(d, n) || s.is_visibility_hidden(n)
        } else {
            d.attr(n, "hidden").is_some() || self.suppressed.contains(&n)
        }
    }
    fn hidden(&self, id: Id) -> bool {
        self.skip(id) || self.dom.ancestors(id).any(|a| self.skip(a))
    }
    pub fn html(&self) -> String {
        to_html(self.dom, self.root, self.root == self.dom.document())
    }
    pub fn links(&self) -> V {
        let d = self.dom;
        let mut seen = HashSet::new();
        let mut links = Vec::new();
        for n in d
            .traverse(self.root)
            .filter(|&id| matches!(tag(d, id), "a" | "area"))
        {
            if self.hidden(n) {
                continue;
            }
            let href = self.abs(self.attr(n, "href"));
            if href.is_empty() || !seen.insert(href.clone()) {
                continue;
            }
            let internal = Url::parse(&href)
                .is_ok_and(|u| u.host().is_some() && u.origin() == self.url.origin());
            let mut text = collapse(&self.text_at(n, false));
            if text.is_empty() {
                text = d
                    .attr(n, "aria-label")
                    .or(d.attr(n, "alt"))
                    .or_else(|| d.attr(first(d, n, "img[alt]")?, "alt"))
                    .or(d.attr(n, "title"))
                    .unwrap_or_default()
                    .into()
            }
            links
                .push(json!({"url":href,"text":text,"rel":self.attr(n,"rel"),"internal":internal}));
        }
        V::Array(links)
    }
    fn main_root(&self) -> Id {
        if !self.job.main_only {
            return self.root;
        }
        let d = self.dom;
        let mut best = (0, self.root);
        for n in all(d, self.root, "main,article,section,div,[role=main]") {
            if self.hidden(n) {
                continue;
            }
            let semantic =
                matches!(tag(d, n), "main" | "article") || self.attr(n, "role") == "main";
            let mut score = if semantic { 200 } else { 0 };
            // Score prose, paragraphs and link density. Bound the scan for nested containers.
            for id in d.descendants(n).take(2048) {
                if let Some(txt) = d.node(id).as_text() {
                    score += txt.trim().len().min(4096) as i64
                }
                match tag(d, id) {
                    "a" => score -= 60,
                    "p" => score += 45,
                    "nav" | "aside" | "footer" => score -= 200,
                    _ => {}
                }
            }
            if score > best.0 && (semantic || score > 280) {
                best = (score, n)
            }
        }
        best.1
    }
    pub fn text(&self, md: bool) -> String {
        let mut s = self.text_at(self.main_root(), md);
        if md && !s.is_empty() {
            s.push('\n')
        }
        s
    }
    fn text_at(&self, n: Id, md: bool) -> String {
        let mut w = Writer::default();
        self.walk(&mut w, n, md, 0, 0);
        w.out
    }
    fn walk(&self, w: &mut Writer, n: Id, md: bool, depth: usize, list: usize) {
        let d = self.dom;
        if depth > 512 {
            return;
        }
        if md && tag(d, n) == "script" && self.equation(n, w) {
            return;
        }
        if self.skip(n) {
            return;
        }
        if md && matches!(tag(d, n), "math" | "mjx-container") && self.equation(n, w) {
            return;
        }
        if let Some(txt) = d.node(n).as_text() {
            w.words(txt, md);
            return;
        }
        let t = tag(d, n);
        let heading = matches!(t, "h1" | "h2" | "h3" | "h4" | "h5" | "h6");
        let block = heading
            || matches!(
                t,
                "article"
                    | "section"
                    | "nav"
                    | "aside"
                    | "header"
                    | "footer"
                    | "address"
                    | "figure"
                    | "main"
                    | "div"
                    | "form"
                    | "fieldset"
                    | "legend"
                    | "details"
                    | "summary"
                    | "dialog"
                    | "center"
                    | "p"
                    | "hr"
                    | "pre"
                    | "blockquote"
                    | "ol"
                    | "ul"
                    | "menu"
                    | "li"
                    | "dl"
                    | "dt"
                    | "dd"
                    | "figcaption"
                    | "table"
                    | "tr"
            )
            || self
                .style
                .as_ref()
                .is_some_and(|s| d.is_element(n) && s.is_block_level(n) == Some(true));
        let sep = if md && list > 0 && matches!(t, "ul" | "ol" | "menu") {
            1
        } else if t == "p" || md && block && !matches!(t, "li" | "tr" | "dt" | "dd") {
            2
        } else if block {
            1
        } else {
            0
        };
        if sep > 0 {
            w.space(sep)
        }
        if heading && md {
            let mut inner = Writer {
                heading: true,
                ..Default::default()
            };
            for x in d.iter_rendered_children(n) {
                self.walk(&mut inner, x, true, depth + 1, list)
            }
            if !inner.out.trim().is_empty() {
                w.raw(&format!(
                    "{} {}",
                    "#".repeat((t.as_bytes()[1] - b'0') as usize),
                    inner.out.trim()
                ));
                w.space(2)
            }
            return;
        }
        let mut children = true;
        match t {
            "br" if w.heading => w.blank = true,
            "br" => {
                if w.hard_break {
                    w.hard_break = false;
                    w.space(2)
                } else if md && w.pending == 0 {
                    w.hard_break = true;
                    w.space(1)
                } else {
                    w.space(1)
                }
            }
            "hr" if md => w.raw("---"),
            "pre" => {
                let mut text = String::new();
                self.pre_text(n, 0, &mut text);
                if md && !text.trim().is_empty() {
                    let lang = markup::language(d, n);
                    let fence = fence(&text, 3);
                    w.raw(&format!(
                        "{fence}{lang}\n{}\n{fence}",
                        text.trim_end_matches('\n')
                    ));
                } else if !md {
                    w.raw(&text)
                }
                children = false
            }
            "ol" | "ul" | "menu" if md => {
                let reversed = d.attr(n, "reversed").is_some();
                let items = d
                    .child_elements(n)
                    .filter(|&x| tag(d, x) == "li" && !self.skip(x))
                    .collect::<Vec<_>>();
                let mut idx = self.attr(n, "start").parse::<i64>().unwrap_or(if reversed {
                    items.len() as i64
                } else {
                    1
                });
                for li in items {
                    w.space(1);
                    idx = self.attr(li, "value").parse().unwrap_or(idx);
                    let mut mark = if t == "ol" {
                        format!("{idx}. ")
                    } else {
                        "- ".into()
                    };
                    let mut item = self.inside(li, w, depth, list + 1).out;
                    if let Some(id) = d.attr(li, "id")
                        && let Some((label, back)) = w.notes.get(id)
                    {
                        mark = format!("[^{label}]: ");
                        if let Some(start) = item.rfind('[')
                            && item[start..].contains(&format!("#{back})"))
                        {
                            item.truncate(start);
                            item.truncate(item.trim_end().len())
                        }
                    }
                    let indent = " ".repeat(mark.len());
                    let content = item.trim_start().replace('\n', &format!("\n{indent}"));
                    w.raw(&format!("{mark}{content}"));
                    idx = idx.saturating_add(if reversed { -1 } else { 1 });
                }
                children = false
            }
            "blockquote" if md => {
                let mut q = Writer::default();
                for x in d.iter_rendered_children(n) {
                    self.walk(&mut q, x, true, depth + 1, list)
                }
                for line in q.out.lines() {
                    w.space(1);
                    w.raw(if line.is_empty() { ">" } else { "> " });
                    w.raw(line)
                }
                children = false
            }
            "table" if md && self.is_data_table(n) => {
                w.raw(&self.table_md(n));
                children = false
            }
            "th" | "td" if d.prev_sibling(n).is_some_and(|p| d.is_element(p)) => {
                w.raw(if md { " " } else { "\t" })
            }
            "img" if md && self.job.images => self.image(w, n),
            "video" | "audio" | "iframe" | "embed" | "object" if md => {
                self.media(w, n);
                children = false
            }
            "a" if md => {
                self.anchor(w, n, depth, list);
                children = false
            }
            "sup" if md && d.attr(n, "id").is_some() && first(d, n, "a[href^='#']").is_some() => {
                let a = first(d, n, "a[href^='#']").unwrap();
                let target = self.attr(a, "href").trim_start_matches('#');
                let label = collapse(&d.text_content(a));
                if !label.is_empty()
                    && first(
                        d,
                        d.document(),
                        &format!("li[id={}]", crate::page::quote(target)),
                    )
                    .is_some()
                {
                    w.notes
                        .insert(target.into(), (label.clone(), self.attr(n, "id").into()));
                    w.raw(&format!("[^{label}]"));
                } else {
                    self.mark(w, n, "<sup>", depth, list)
                }
                children = false
            }
            "abbr" if md => {
                let inner = self.inside(n, w, depth, list);
                w.raw(&inner.out);
                let title = self.attr(n, "title").trim();
                if !title.is_empty() && w.abbreviations.insert(title.into()) {
                    w.raw(&format!(" ({title})"))
                }
                children = false
            }
            "dl" if md => {
                for child in d.child_elements(n) {
                    let text = self.inside(child, w, depth + 1, list).out;
                    if tag(d, child) == "dt" {
                        w.space(1);
                        w.raw(&format!("**{text}**"))
                    } else if tag(d, child) == "dd" {
                        w.raw(&format!(": {text}"))
                    }
                }
                children = false
            }
            "code" | "tt" | "samp" if md => {
                let txt = d.text_content(n).replace('\n', " ");
                if txt.starts_with(char::is_whitespace) {
                    w.blank = true
                }
                let trimmed = txt.trim();
                if !trimmed.is_empty() {
                    let fence = fence(trimmed, 1);
                    let pad = if trimmed.starts_with('\x60') || trimmed.ends_with('\x60') {
                        " "
                    } else {
                        ""
                    };
                    w.raw(&format!("{fence}{pad}{trimmed}{pad}{fence}"));
                }
                if txt.ends_with(char::is_whitespace) {
                    w.blank = true
                }
                children = false
            }
            "input" if md && self.attr(n, "type") == "checkbox" => {
                w.raw(if d.attr(n, "checked").is_some() {
                    "[x] "
                } else {
                    "[ ] "
                })
            }
            "details" if d.attr(n, "open").is_none() => {
                if let Some(s) = d.child_elements(n).find(|&x| tag(d, x) == "summary") {
                    self.walk(w, s, md, depth + 1, list)
                }
                children = false
            }
            "svg" if d.attr(n, "aria-label").is_some() => {
                w.raw(self.attr(n, "aria-label"));
                children = false
            }
            _ if md && !heading => {
                let mark = match t {
                    "strong" | "b" | "summary" => "**",
                    "em" | "i" | "cite" | "dfn" | "var" | "figcaption" => "*",
                    "del" | "s" | "strike" => "~~",
                    "sub" => "<sub>",
                    "sup" => "<sup>",
                    "kbd" => "<kbd>",
                    "q" => "“",
                    _ => "",
                };
                if !mark.is_empty() {
                    self.mark(w, n, mark, depth, list);
                    children = false;
                }
            }
            _ => {}
        }
        if children {
            for x in d.iter_rendered_children(n) {
                self.walk(w, x, md, depth + 1, list)
            }
        }
        if sep > 0 {
            w.space(sep)
        }
    }
}
fn fence(text: &str, min: usize) -> String {
    let n = text.split(|c| c != '\x60').map(str::len).max().unwrap_or(0);
    "\x60".repeat(min.max(n + 1))
}
#[derive(Default)]
struct Writer {
    out: String,
    pending: u8,
    blank: bool,
    hard_break: bool,
    leading: bool,
    heading: bool,
    abbreviations: HashSet<String>,
    notes: std::collections::HashMap<String, (String, String)>,
}
impl Writer {
    fn space(&mut self, n: u8) {
        self.pending = self.pending.max(n);
        self.blank = false
    }
    fn flush(&mut self) {
        if !self.out.is_empty() {
            if self.pending != 0 {
                if self.hard_break && self.pending == 1 {
                    self.out.push_str("  ")
                }
                for _ in 0..self.pending {
                    self.out.push('\n')
                }
            } else if self.blank && !self.out.ends_with([' ', '\n', '\t']) {
                self.out.push(' ')
            }
        }
        self.hard_break = false;
        self.pending = 0;
        self.blank = false
    }
    fn raw(&mut self, s: &str) {
        if !s.is_empty() {
            self.flush();
            self.out.push_str(s)
        }
    }
    fn words(&mut self, s: &str, md: bool) {
        let b = s.as_bytes();
        for (i, c) in s.char_indices() {
            if matches!(c, '\u{ad}' | '\u{200b}') {
                continue;
            }
            if c.is_ascii_whitespace() || c == '\u{a0}' {
                if self.out.is_empty() {
                    self.leading = true
                }
                self.blank = true;
                continue;
            }
            let start = self.out.is_empty() || self.pending != 0;
            self.flush();
            if md {
                let before = i
                    .checked_sub(1)
                    .and_then(|j| b.get(j))
                    .copied()
                    .unwrap_or(b' ');
                let after = b.get(i + 1).copied().unwrap_or(b' ');
                let tail = &s[i..];
                let escape = match c {
                    '\\' | '\x60' => true,
                    '*' => !before.is_ascii_whitespace() || !after.is_ascii_whitespace(),
                    '_' => !before.is_ascii_alphanumeric() || !after.is_ascii_alphanumeric(),
                    '~' => before.is_ascii_alphanumeric() && after.is_ascii_whitespace(),
                    '<' => after.is_ascii_alphabetic() && tail.contains('>'),
                    '&' => tail[1..].split_once(';').is_some_and(|(n, _)| {
                        !n.is_empty()
                            && n.len() <= 32
                            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '#')
                    }),
                    '(' => before == b']',
                    '>' | '-' | '+' | '=' if start => {
                        after.is_ascii_whitespace()
                            || tail.starts_with("---")
                            || tail.starts_with("===")
                    }
                    '#' if start => tail
                        .trim_start_matches('#')
                        .starts_with(char::is_whitespace),
                    '.' | ')' if after.is_ascii_whitespace() => {
                        let line = self
                            .out
                            .rsplit_once('\n')
                            .map_or(self.out.as_str(), |(_, line)| line);
                        (1..=9).contains(&line.len()) && line.bytes().all(|b| b.is_ascii_digit())
                    }
                    _ => false,
                };
                if escape {
                    self.out.push('\\')
                }
            }
            self.out.push(c)
        }
    }
}
