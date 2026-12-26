//! Bounded field extraction and page metadata. See pkg/extract/select and metadata.
use super::*;
use regex::Regex;
use std::collections::HashMap;
type Patterns = HashMap<String, Option<Regex>>;
impl Reader<'_> {
    pub fn extract(&self, spec: &V) -> V {
        self.fields(self.root, spec, 0, &mut 100_000, &mut HashMap::new())
    }
    fn fields(&self, n: Id, spec: &V, depth: u32, budget: &mut usize, re: &mut Patterns) -> V {
        let Some(map) = spec.as_object() else {
            return V::Null;
        };
        if depth > 24 || *budget == 0 {
            return V::Null;
        }
        let mut out = json!({});
        for (key, v) in map {
            let sel = v.as_str().or_else(|| v["selector"].as_str()).unwrap_or("");
            let many = v["all"] == true || v["list"] == true;
            if *budget == 0 || (sel.is_empty() && !v.is_object()) {
                out[key] = V::Null;
                continue;
            }
            *budget -= 1;
            let hits = if sel.is_empty() || sel == ":scope" {
                vec![n]
            } else if let Some(s) = Selectors::parse(sel) {
                if many {
                    query::query_all(self.dom, n, &s)
                } else {
                    query::query_first(self.dom, n, &s).into_iter().collect()
                }
            } else {
                out[key] = V::Null;
                continue;
            };
            let mut values = Vec::new();
            for id in hits {
                if *budget == 0 {
                    values.push(V::Null);
                    break;
                }
                *budget -= 1;
                values.push(if let Some(sub) = v.get("fields") {
                    self.fields(id, sub, depth + 1, budget, re)
                } else {
                    self.value(id, v, re).unwrap_or_default()
                });
            }
            out[key] = if many {
                V::Array(values)
            } else {
                values.pop().unwrap_or_default()
            };
        }
        out
    }
    fn value(&self, id: Id, v: &V, re: &mut Patterns) -> Option<V> {
        let kind = v["type"].as_str().unwrap_or("text");
        let mut s = if let Some(a) = v["attr"].as_str().filter(|a| !a.is_empty()) {
            let raw = self.dom.attr(id, a)?;
            if v["absolute"] == true {
                self.abs(raw)
            } else {
                raw.into()
            }
        } else {
            match kind {
                "html" | "outer_html" => to_html(self.dom, id, kind == "html"),
                "markdown" => {
                    let mut s = self.text_at(id, true);
                    if !s.is_empty() {
                        s.push('\n')
                    }
                    s
                }
                "text" | "number" | "" => self.text_at(id, false),
                _ => return None,
            }
        };
        if let Some(pat) = v["regex"].as_str().filter(|s| !s.is_empty()) {
            let pattern = re
                .entry(pat.into())
                .or_insert_with(|| Regex::new(pat).ok())
                .as_ref()?;
            if let Some(repl) = v["replace"].as_str() {
                let mut last = 0;
                let mut buf = String::new();
                for cap in pattern.captures_iter(&s) {
                    let part = cap.get(0)?;
                    buf.push_str(&s[last..part.start()]);
                    cap.expand(repl, &mut buf);
                    if buf.len() > 16_777_216 {
                        return None;
                    }
                    last = part.end()
                }
                buf.push_str(&s[last..]);
                s = buf;
            } else {
                s = pattern
                    .captures(&s)?
                    .get(v["group"].as_u64().unwrap_or(0) as usize)?
                    .as_str()
                    .into()
            }
        }
        if kind == "number" {
            let s = s.trim();
            if let Ok(n) = s.parse::<i64>() {
                return Some(n.into());
            }
            return Some(s.parse::<f64>().ok()?.into());
        }
        Some(s.into())
    }
    pub fn metadata(&self) -> V {
        let mut m = json!({"title":"","description":"","canonical":"","language":"","author":"","published":"","modified":"","robots":"","open_graph":{},"twitter":{},"icons":[],"feeds":[],"alternates":[],"json_ld":[],"microdata":[]});
        let d = self.dom;
        let mut ids = HashMap::new();
        let mut items = vec![];
        for n in d.traverse(self.root) {
            if let Some(id) = d.attr(n, "id") {
                ids.entry(id).or_insert(n);
            }
            if d.attr(n, "itemscope").is_some() && d.attr(n, "itemprop").is_none() {
                items.push(n)
            }
            let a = |key: &str| self.attr(n, key);
            match tag(d, n) {
                "html" => m["language"] = a("lang").into(),
                "title" if m["title"] == "" => m["title"] = collapse(&d.text_content(n)).into(),
                "meta" => {
                    let key = ["property", "name", "itemprop"]
                        .iter()
                        .map(|k| a(k))
                        .find(|s| !s.is_empty())
                        .unwrap_or_default()
                        .trim()
                        .to_ascii_lowercase();
                    let v = a("content").trim();
                    if v.is_empty() {
                        continue;
                    }
                    if key == "og:updated_time" {
                        m["modified"] = v.into()
                    }
                    if let Some(k) = key.strip_prefix("og:") {
                        push(&mut m["open_graph"][k], v.into());
                        continue;
                    }
                    if let Some(k) = key.strip_prefix("twitter:") {
                        push(&mut m["twitter"][k], v.into());
                        continue;
                    }
                    match key.as_str() {
                        "author" | "article:author" => m["author"] = v.into(),
                        "description" | "language" if m[&key] == "" => m[&key] = v.into(),
                        "article:published_time"
                        | "datepublished"
                        | "date"
                        | "pubdate"
                        | "dc.date" => m["published"] = v.into(),
                        "article:modified_time" | "datemodified" | "last-modified" => {
                            m["modified"] = v.into()
                        }
                        "robots" => {
                            m["robots"] = if m["robots"] == "" {
                                v.into()
                            } else {
                                format!("{}, {v}", m["robots"].as_str().unwrap_or_default()).into()
                            }
                        }
                        _ => {}
                    }
                }
                "link" => {
                    let url = self.abs(a("href"));
                    if url.is_empty() {
                        continue;
                    }
                    let rel = a("rel").to_ascii_lowercase();
                    let item = json!({"url":url,"rel":rel,"mime":a("type"),"lang":a("hreflang"),"title":a("title"),"sizes":a("sizes")});
                    for word in rel.split_ascii_whitespace() {
                        match word {
                            "canonical" if m["canonical"] == "" => {
                                m["canonical"] = url.clone().into()
                            }
                            "icon"
                            | "apple-touch-icon"
                            | "apple-touch-icon-precomposed"
                            | "mask-icon" => push(&mut m["icons"], item.clone()),
                            "alternate" => push(
                                &mut m[if matches!(
                                    a("type"),
                                    "application/atom+xml"
                                        | "application/rss+xml"
                                        | "application/feed+json"
                                ) {
                                    "feeds"
                                } else {
                                    "alternates"
                                }],
                                item.clone(),
                            ),
                            _ => {}
                        }
                    }
                }
                "script"
                    if a("type")
                        .split(';')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .eq_ignore_ascii_case("application/ld+json") =>
                {
                    if let Ok(value) = serde_json::from_str(&d.text_content(n)) {
                        push(&mut m["json_ld"], value)
                    }
                }
                "time" if a("itemprop") == "dateModified" => {
                    m["modified"] = self.micro_value(n).into()
                }
                "time" if m["published"] == "" => m["published"] = self.micro_value(n).into(),
                _ => {}
            }
        }
        let mut budget = 10 * d.len() + 1024;
        for id in items {
            push(&mut m["microdata"], self.micro(id, &ids, 0, &mut budget))
        }
        for (dest, key) in [
            ("title", "title"),
            ("description", "description"),
            ("canonical", "url"),
        ] {
            if m[dest] == "" {
                let v = m["open_graph"][key][0]
                    .as_str()
                    .or(m["twitter"][key][0].as_str())
                    .unwrap_or_default();
                m[dest] = if dest == "canonical" {
                    self.abs(v).into()
                } else {
                    v.into()
                }
            }
        }
        m
    }
    fn micro_value(&self, n: Id) -> String {
        match tag(self.dom, n) {
            "meta" => self.attr(n, "content").into(),
            "a" | "link" | "area" => self.abs(self.attr(n, "href")),
            "img" | "video" | "source" | "audio" | "embed" | "iframe" | "track" => {
                self.abs(self.attr(n, "src"))
            }
            "object" => self.abs(self.attr(n, "data")),
            "data" | "meter" => self.attr(n, "value").into(),
            "time" if self.dom.attr(n, "datetime").is_some() => self.attr(n, "datetime").into(),
            _ => collapse(&self.dom.text_content(n)),
        }
    }
    fn micro(&self, n: Id, ids: &HashMap<&str, Id>, depth: u32, budget: &mut usize) -> V {
        if *budget == 0 || depth >= 16 {
            return V::Null;
        }
        let d = self.dom;
        let mut props = json!({});
        let mut seen = HashSet::from([n]);
        let mut stack: Vec<_> = self
            .attr(n, "itemref")
            .split_ascii_whitespace()
            .rev()
            .filter_map(|x| ids.get(x).copied())
            .collect();
        let add_children = |s: &mut Vec<Id>, id| {
            let start = s.len();
            s.extend(d.child_elements(id));
            s[start..].reverse()
        };
        add_children(&mut stack, n);
        while let Some(id) = stack.pop() {
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            if !seen.insert(id) {
                continue;
            }
            let nested = d.attr(id, "itemscope").is_some();
            if let Some(names) = d.attr(id, "itemprop") {
                let value = if nested {
                    self.micro(id, ids, depth + 1, budget)
                } else {
                    self.micro_value(id).into()
                };
                for k in names.split_ascii_whitespace() {
                    push(&mut props[k], value.clone())
                }
            }
            if !nested {
                add_children(&mut stack, id)
            }
        }
        json!({"types":self.attr(n,"itemtype").split_ascii_whitespace().collect::<Vec<_>>(),"id":self.abs(self.attr(n,"itemid")),"properties":props})
    }
}
fn push(list: &mut V, value: V) {
    if let V::Array(a) = list {
        a.push(value)
    } else {
        *list = V::Array(vec![value])
    }
}
