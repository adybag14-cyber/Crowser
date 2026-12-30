//! Inline marks, code samples, MathML and media in the Markdown reader.
use super::*;
pub(super) fn language(d: &Dom, n: Id) -> String {
    fn clean(name: &str) -> String {
        let s = name.trim().to_ascii_lowercase();
        if matches!(
            s.as_str(),
            "text" | "txt" | "plain" | "plaintext" | "none" | "unknown"
        ) || s.len() > 60
            || !s
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+#_-.".contains(c))
        {
            String::new()
        } else {
            s
        }
    }
    for node in std::iter::once(n).chain(d.child_elements(n).take(1)) {
        for k in ["data-language", "data-lang", "data-code-language"] {
            if let Some(name) = d.attr(node, k) {
                return clean(name);
            }
        }
        let mut next = false;
        for class in d.attr(node, "class").unwrap_or_default().split_whitespace() {
            if next {
                return clean(class);
            }
            next = matches!(class, "hljs" | "sourceCode" | "brush:");
            for prefix in [
                "language-",
                "lang-",
                "highlight-source-",
                "highlight-text-",
                "src-",
                "code-",
            ] {
                if let Some(name) = class.strip_prefix(prefix) {
                    return clean(name);
                }
            }
            if matches!(
                class,
                "rust"
                    | "javascript"
                    | "js"
                    | "ts"
                    | "python"
                    | "c"
                    | "cpp"
                    | "c++"
                    | "c#"
                    | "go"
                    | "java"
                    | "html"
                    | "css"
                    | "json"
                    | "bash"
                    | "sh"
                    | "sql"
                    | "ruby"
                    | "php"
                    | "xml"
                    | "swift"
                    | "kotlin"
            ) {
                return class.into();
            }
        }
    }
    String::new()
}
fn escape_tex(s: &str, text_mode: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if text_mode {
            match c {
                '\\' => out.push_str(r"\textbackslash "),
                '^' => out.push_str(r"\^{}"),
                '~' => out.push_str(r"\~{}"),
                '{' | '}' | '%' | '#' | '&' | '_' | '$' => {
                    out.push('\\');
                    out.push(c);
                }
                _ => out.push(c),
            }
        } else {
            match c {
                '\\' => out.push_str(r"\backslash{}"),
                '^' => out.push_str(r"\hat{\phantom{0}}"),
                '~' => out.push_str(r"\tilde{\phantom{0}}"),
                '{' | '}' | '%' | '#' | '&' | '_' | '$' => {
                    out.push('\\');
                    out.push(c);
                }
                _ => out.push(c),
            }
        }
    }
    out
}

fn math_token(s: &str) -> String {
    match s {
        "×" => "\\times ".into(),
        "÷" => "\\div ".into(),
        "−" => "-".into(),
        "∞" => "\\infty ".into(),
        "∑" => "\\sum ".into(),
        "≤" => "\\le ".into(),
        "≥" => "\\ge ".into(),
        _ => escape_tex(s, false),
    }
}

fn math(d: &Dom, n: Id, depth: usize) -> String {
    if depth >= 64 {
        return String::new();
    }
    if let Some(t) = d.node(n).as_text() {
        let trimmed = t.trim();
        return if trimmed.is_empty() {
            String::new()
        } else {
            math_token(trimmed)
        };
    }
    let mut items = d
        .children(n)
        .map(|i| math(d, i, depth + 1))
        .filter(|s| !s.is_empty());
    match tag(d, n) {
        "msub" | "msup" | "msubsup" => {
            let mut base = items.next().unwrap_or_default();
            if tag(d, n) != "msup" {
                base.push_str(&format!("_{{{}}}", items.next().unwrap_or_default()))
            }
            if tag(d, n) != "msub" {
                base.push_str(&format!("^{{{}}}", items.next().unwrap_or_default()))
            }
            base
        }
        "msqrt" => format!("\\sqrt{{{}}}", items.collect::<String>()),
        "mfrac" => format!(
            "\\frac{{{}}}{{{}}}",
            items.next().unwrap_or_default(),
            items.next().unwrap_or_default()
        ),
        "mroot" => {
            let base = items.next().unwrap_or_default();
            format!("\\sqrt[{}]{{{base}}}", items.next().unwrap_or_default())
        }
        "mtext" => format!("\\text{{{}}}", escape_tex(d.text_content(n).trim(), true)),
        "semantics" => items.next().unwrap_or_default(),
        "annotation" | "annotation-xml" => String::new(),
        "mo" => math_token(d.text_content(n).trim()),
        _ => items.collect(),
    }
}
fn math_source(d: &Dom, n: Id) -> String {
    d.attr(n, "alttext")
        .map(str::to_string)
        .or_else(|| {
            first(d, n, r#"annotation[encoding="application/x-tex"]"#).map(|x| d.text_content(x))
        })
        .unwrap_or_else(|| math(d, n, 0))
}
impl Reader<'_> {
    pub(super) fn equation(&self, n: Id, w: &mut Writer) -> bool {
        let d = self.dom;
        let source = match tag(d, n) {
            "math" => math_source(d, n),
            "mjx-container" => first(d, n, "math")
                .map(|m| math_source(d, m))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| self.attr(n, "data-tex").to_string()),
            "script" if self.attr(n, "type").starts_with("math/tex") => d.text_content(n),
            _ => return false,
        };
        if !source.trim().is_empty() {
            if self.attr(n, "display") == "block"
                || self.attr(n, "display") == "true"
                || self.attr(n, "type").contains("mode=display")
            {
                w.space(2);
                w.raw(&format!("$$\n{}\n$$", source.trim()));
                w.space(2)
            } else {
                w.raw(&format!("\x24{}\x24", source.trim()))
            }
        }
        true
    }
    pub(super) fn pre_text(&self, n: Id, depth: usize, out: &mut String) {
        if depth > 512
            || self.skip(n)
            || self
                .attr(n, "class")
                .split_ascii_whitespace()
                .any(|s| matches!(s, "lineno" | "line-numbers-rows" | "gutter" | "line-number"))
        {
            return;
        }
        if let Some(t) = self.dom.node(n).as_text() {
            out.push_str(t)
        } else if tag(self.dom, n) == "br" {
            out.push('\n')
        } else {
            for x in self.dom.children(n) {
                self.pre_text(x, depth + 1, out)
            }
        }
    }
    pub(super) fn dest(&self, n: Id, url: &str) -> String {
        let mut out = url.replace(' ', "%20");
        if url.matches('(').count() != url.matches(')').count() {
            out = out.replace('(', "%28").replace(')', "%29")
        }
        let title = self.attr(n, "title").trim();
        if !title.is_empty()
            && title != self.dom.text_content(n).trim()
            && title != self.attr(n, "alt")
        {
            out.push_str(&format!(" \"{}\"", title.replace('"', "\\\"")))
        }
        out
    }
    pub(super) fn image(&self, w: &mut Writer, n: Id) {
        let d = self.dom;
        if matches!(self.attr(n, "role"), "none" | "presentation")
            || ["width", "height"]
                .iter()
                .any(|k| matches!(self.attr(n, k), "0" | "1"))
        {
            return;
        }
        let alt = self.attr(n, "alt").replace('[', "\\[").replace(']', "\\]");
        let mut source = self.attr(n, "src");
        let mut srcset = self.attr(n, "srcset");
        if srcset.is_empty()
            && let Some(pic) = d.parent(n)
            && tag(d, pic) == "picture"
            && let Some(src) = first(d, pic, "source[srcset]")
        {
            srcset = self.attr(src, "srcset")
        }
        if !srcset.is_empty() {
            source = srcset
                .split(',')
                .filter_map(|entry| {
                    let mut parts = entry.split_ascii_whitespace();
                    let url = parts.next()?;
                    let score = parts
                        .next()
                        .and_then(|s| s.trim_end_matches(['w', 'x']).parse::<f32>().ok())
                        .unwrap_or(1.);
                    Some((url, score))
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|p| p.0)
                .unwrap_or(source);
        }
        if source.is_empty() || source.starts_with("data:") {
            source = d
                .attr(n, "data-src")
                .or(d.attr(n, "data-original"))
                .unwrap_or(source)
        }
        let url = self.abs(source);
        if !url.is_empty() || !alt.is_empty() {
            w.raw(&format!("![{alt}]({})", self.dest(n, &url)))
        }
    }
    pub(super) fn media(&self, w: &mut Writer, n: Id) {
        let d = self.dom;
        let raw = d
            .attr(n, "src")
            .or(d.attr(n, "data"))
            .or_else(|| d.attr(first(d, n, "source[src]")?, "src"))
            .unwrap_or_default();
        let title = d
            .attr(n, "title")
            .or(d.attr(n, "aria-label"))
            .unwrap_or(match tag(d, n) {
                "video" => "Video",
                "audio" => "Audio",
                _ => "Embedded content",
            });
        let url = self.abs(raw);
        if !url.is_empty() && self.job.links {
            w.raw(&format!("[{title}]({url})"))
        }
    }
    pub(super) fn inside(&self, n: Id, w: &Writer, depth: usize, list: usize) -> Writer {
        let mut inner = Writer {
            heading: w.heading,
            ..Writer::default()
        };
        for child in self.dom.iter_rendered_children(n) {
            self.walk(&mut inner, child, true, depth + 1, list)
        }
        inner
    }
    pub(super) fn mark(&self, w: &mut Writer, n: Id, mark: &str, depth: usize, list: usize) {
        let t = tag(self.dom, n);
        let inner = self.inside(n, w, depth, list);
        if inner.leading {
            w.blank = true
        }
        let label = inner.out.trim();
        if label.is_empty() {
            w.blank |= inner.blank;
            return;
        }
        let end = match t {
            "sub" => "</sub>",
            "sup" => "</sup>",
            "kbd" => "</kbd>",
            "q" => "”",
            _ => mark,
        };
        let surround = !(w.heading && mark == "**")
            && !(label.len() >= mark.len() + end.len()
                && label.starts_with(mark)
                && label.ends_with(end));
        if !surround {
            w.raw(label)
        } else {
            let (prefix, body, suffix) =
                if matches!(mark, "*" | "**") && !w.blank && w.out.ends_with(char::is_alphanumeric)
                {
                    let body = label.trim_matches(|c: char| ",:;.?!()".contains(c));
                    let at = label.find(body).unwrap_or(0);
                    (&label[..at], body, &label[at + body.len()..])
                } else {
                    ("", label, "")
                };
            w.raw(prefix);
            let can_join = w.blank
                && w.pending == 0
                && matches!(mark, "*" | "**" | "~~")
                && w.out.ends_with(mark)
                && !w.out[..w.out.len() - mark.len()].ends_with(mark);
            if can_join {
                w.out.truncate(w.out.len() - mark.len())
            } else {
                w.raw(mark)
            }
            w.raw(body);
            w.raw(end);
            w.raw(suffix)
        }
        w.blank = inner.blank;
        w.abbreviations.extend(inner.abbreviations);
    }
    pub(super) fn anchor(&self, w: &mut Writer, n: Id, depth: usize, list: usize) {
        let url = self.abs(self.attr(n, "href"));
        let inner = self.inside(n, w, depth, list);
        let mut label = inner.out.trim();
        if label.is_empty() {
            label = self.attr(n, "aria-label")
        }
        if label.is_empty() {
            return;
        }
        if w.heading
            && self.attr(n, "href").starts_with('#')
            && label
                .chars()
                .all(|c| matches!(c, '§' | '#' | '¶' | '🔗' | '\u{e000}'..='\u{f8ff}'))
        {
            return;
        }
        if inner.leading {
            w.blank = true
        }
        if !self.job.links || url.is_empty() {
            w.raw(label)
        } else if (label == url && url.starts_with("http")
            || url.strip_prefix("mailto:") == Some(label))
            && self.attr(n, "title").is_empty()
        {
            w.raw(&format!("<{label}>"))
        } else {
            w.raw(&format!("[{label}]({})", self.dest(n, &url)))
        }
        w.blank = inner.blank
    }
}
