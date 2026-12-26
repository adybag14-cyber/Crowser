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

pub fn first(d: &Dom, root: Id, css: &str) -> Option<Id> {
    if css.is_empty() || css == ":scope" {
        return Some(root);
    }
    query::query_first(d, root, &Selectors::parse(css)?)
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
    first(d, d.document(), "title")
        .map(|n| collapse(&d.text_content(n)))
        .unwrap_or_default()
}

pub struct Reader<'a> {
    pub dom: &'a Dom,
    pub root: Id,
    base: Url,
    url: &'a Url,
    job: &'a Job,
    style: Option<StyleEngine>,
}
impl<'a> Reader<'a> {
    pub fn new(dom: &'a Dom, url: &'a Url, job: &'a Job) -> Result<Self> {
        let Some(root) = first(dom, dom.document(), &job.selector) else {
            bail!("no_such_element: nothing matches {}", job.selector)
        };
        let base = first(dom, dom.document(), "base[href]")
            .and_then(|id| url.join(dom.attr(id, "href")?).ok())
            .unwrap_or_else(|| url.clone());
        // Avoid building a style tree on documents with only browser defaults.
        let mut style = None;
        if !matches!(job.kind.as_str(), "html" | "metadata")
            && first(dom, dom.document(), "style,[style]").is_some()
        {
            let mut st = StyleEngine::new(&StyleOptions {
                viewport_width: job.width as _,
                viewport_height: job.height as _,
                device_pixel_ratio: job.scale as _,
                dark_mode: job.dark,
                base_url: base.clone(),
            });
            st.set_quirks_mode(dom.quirks_mode());
            for id in all(dom, dom.document(), "style") {
                st.add_author_stylesheet(&dom.text_content(id));
            }
            st.restyle(dom);
            style = Some(st);
        }
        Ok(Self {
            dom,
            root,
            base,
            url,
            job,
            style,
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
        match tag(d, n) {
            "head" | "title" | "style" | "script" | "template" | "datalist" | "select"
            | "textarea" | "canvas" | "iframe" | "object" | "progress" | "meter" | "source"
            | "track" | "rp" => return true,
            "noscript" if self.job.javascript => return true,
            "dialog" if d.attr(n, "open").is_none() => return true,
            _ => {}
        }
        if let Some(s) = &self.style {
            s.is_display_none(d, n) || s.is_visibility_hidden(n)
        } else {
            d.attr(n, "hidden").is_some()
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
        if depth > 512 || self.skip(n) {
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
        let sep = if t == "p" || md && block && !matches!(t, "li" | "tr" | "dt" | "dd") {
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
            w.raw(&format!(
                "{} ",
                "#".repeat((t.as_bytes()[1] - b'0') as usize)
            ))
        }
        let mut close = String::new();
        let mut children = true;
        match t {
            "br" => {
                if md {
                    w.out.push_str("  ")
                }
                w.space(1);
            }
            "hr" if md => w.raw("---"),
            "pre" => {
                let text = d.text_content(n);
                if md {
                    let lang = d
                        .first_child(n)
                        .and_then(|x| d.attr(x, "class"))
                        .and_then(|c| c.strip_prefix("language-"))
                        .and_then(|c| c.split_whitespace().next())
                        .unwrap_or_default();
                    let fence = fence(&text, 3);
                    w.raw(&format!(
                        "{fence}{lang}\n{}\n{fence}",
                        text.trim_end_matches('\n')
                    ));
                } else {
                    w.raw(&text)
                }
                children = false
            }
            "ol" | "ul" if md => {
                let mut idx = self.attr(n, "start").parse::<i64>().unwrap_or(1);
                for li in d
                    .child_elements(n)
                    .filter(|&x| tag(d, x) == "li" && !self.skip(x))
                {
                    w.space(1);
                    idx = self.attr(li, "value").parse().unwrap_or(idx);
                    let mark = if t == "ol" {
                        format!("{idx}. ")
                    } else {
                        "- ".into()
                    };
                    w.raw(&format!("{}{mark}", "  ".repeat(list)));
                    for x in d.iter_rendered_children(li) {
                        self.walk(w, x, md, depth + 1, list + 1)
                    }
                    idx = idx.saturating_add(1);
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
                    w.raw("> ");
                    w.raw(line)
                }
                children = false
            }
            "table" if md && self.is_data_table(n) => {
                w.raw(&self.table_md(n));
                children = false
            }
            "th" | "td" if d.prev_sibling(n).is_some_and(|p| d.is_element(p)) => w.raw("\t"),
            "img" if md && self.job.images => {
                let alt = self.attr(n, "alt").replace(']', "\\]");
                w.raw(&format!(
                    "![{alt}]({})",
                    destination(&self.abs(self.attr(n, "src")))
                ))
            }
            "a" if md && self.job.links => {
                let url = self.abs(self.attr(n, "href"));
                if !url.is_empty() {
                    w.raw("[");
                    close = format!("]({})", destination(&url))
                }
            }
            "code" | "tt" | "samp" if md => {
                let txt = d.text_content(n).replace('\n', " ");
                let fence = fence(&txt, 1);
                w.raw(&format!("{fence}{txt}{fence}"));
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
                    "em" | "i" | "cite" | "dfn" | "var" => "*",
                    "del" | "s" | "strike" => "~~",
                    "sub" => "<sub>",
                    "sup" => "<sup>",
                    "kbd" => "<kbd>",
                    "q" => "“",
                    _ => "",
                };
                if !mark.is_empty() {
                    w.raw(mark);
                    close = match t {
                        "sub" | "sup" | "kbd" => format!("</{t}>"),
                        "q" => "”".into(),
                        _ => mark.into(),
                    }
                }
            }
            _ => {}
        }
        if children {
            for x in d.iter_rendered_children(n) {
                self.walk(w, x, md, depth + 1, list)
            }
        }
        if !close.is_empty() {
            w.out.push_str(&close)
        }
        if sep > 0 {
            w.space(sep)
        }
    }
}
fn destination(s: &str) -> String {
    s.replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29")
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
}
impl Writer {
    fn space(&mut self, n: u8) {
        self.pending = self.pending.max(n);
        self.blank = false
    }
    fn flush(&mut self) {
        if !self.out.is_empty() {
            if self.pending != 0 {
                for _ in 0..self.pending {
                    self.out.push('\n')
                }
            } else if self.blank && !self.out.ends_with([' ', '\n', '\t']) {
                self.out.push(' ')
            }
        }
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
        for c in s.chars() {
            if c.is_ascii_whitespace() {
                self.blank = true;
                continue;
            }
            self.flush();
            if md && matches!(c, '*' | '\\' | '\x60') {
                self.out.push('\\')
            }
            self.out.push(c)
        }
    }
}
