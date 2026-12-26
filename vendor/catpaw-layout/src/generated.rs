//! CSS counter scope, quote depth and list numbering are evaluated in
//! tree order, before inline formatting groups text into visual runs.
use catpaw_dom::{Dom, NodeId};
use catpaw_style::{Pseudo, StyleEngine};
use std::collections::HashMap;
use style::counter_style::CounterStyle;
use style::properties::ComputedValues;
use style::values::computed::{
    Quotes,
    counters::{Content, ContentItem},
};

#[derive(Default)]
pub(crate) struct Generated {
    content: HashMap<(NodeId, bool), String>,
    pub markers: HashMap<NodeId, String>,
}

#[derive(Default)]
struct State {
    counters: HashMap<String, Vec<(usize, i32)>>,
    quotes: usize,
}

fn number(n: i32, style: &CounterStyle) -> String {
    let name = match style {
        CounterStyle::None => return String::new(),
        CounterStyle::String(text) => return text.0.to_string(),
        CounterStyle::Name(name) => name.0.to_string(),
        _ => return n.to_string(),
    };
    match name.as_str() {
        "disc" => "•".into(),
        "square" => "▪".into(),
        "circle" => "◦".into(),
        "disclosure-open" => "▾".into(),
        "disclosure-closed" => "▸".into(),
        "decimal-leading-zero" if (-9..0).contains(&n) => format!("-0{}", -n),
        "decimal-leading-zero" => format!("{n:02}"),
        "lower-alpha" | "upper-alpha" | "lower-latin" | "upper-latin" if n > 0 => {
            let mut n = n;
            let mut result = String::new();
            let base = if name.starts_with("upper") {
                b'A'
            } else {
                b'a'
            };
            while n > 0 {
                n -= 1;
                result.insert(0, (base + (n % 26) as u8) as char);
                n /= 26;
            }
            result
        }
        "lower-roman" | "upper-roman" if (1..4000).contains(&n) => {
            let mut n = n;
            let mut out = String::new();
            for (v, s) in [
                (1000, "M"),
                (900, "CM"),
                (500, "D"),
                (400, "CD"),
                (100, "C"),
                (90, "XC"),
                (50, "L"),
                (40, "XL"),
                (10, "X"),
                (9, "IX"),
                (5, "V"),
                (4, "IV"),
                (1, "I"),
            ] {
                while n >= v {
                    out.push_str(s);
                    n -= v;
                }
            }
            if name == "lower-roman" {
                out.make_ascii_lowercase();
            }
            out
        }
        _ => n.to_string(),
    }
}

impl State {
    fn reset(&mut self, name: &str, level: usize, value: i32) {
        let entries = self.counters.entry(name.into()).or_default();
        if entries.last().is_some_and(|&(d, _)| d == level) {
            entries.pop();
        }
        entries.push((level, value));
    }
    fn counter(&mut self, name: &str, level: usize) -> &mut i32 {
        let entries = self.counters.entry(name.into()).or_default();
        if entries.is_empty() {
            entries.push((level, 0));
        }
        &mut entries.last_mut().expect("counter is present").1
    }
    fn apply(&mut self, style: &ComputedValues, level: usize) {
        let props = style.get_counters();
        for pair in props.counter_reset.iter() {
            self.reset(&pair.name.0.to_string(), level, pair.value);
        }
        for pair in props.counter_increment.iter() {
            let n = self.counter(&pair.name.0.to_string(), level);
            *n = n.saturating_add(pair.value);
        }
        for pair in props.counter_set.iter() {
            *self.counter(&pair.name.0.to_string(), level) = pair.value;
        }
    }
    fn pseudo(
        &mut self,
        result: &mut Generated,
        styles: &StyleEngine,
        node: NodeId,
        level: usize,
        after: bool,
    ) {
        let Some(style) =
            styles.pseudo_style(node, if after { Pseudo::After } else { Pseudo::Before })
        else {
            return;
        };
        if style.get_box().display.is_none() {
            return;
        }
        let Content::Items(items) = &style.get_counters().content else {
            return;
        };
        self.apply(&style, level);
        let mut out = String::new();
        for item in items.items.iter().take(items.alt_start) {
            match item {
                ContentItem::String(text) => out.push_str(text),
                ContentItem::Counter(name, format) => {
                    out.push_str(&number(*self.counter(&name.0.to_string(), level), format))
                }
                ContentItem::Counters(name, sep, format) => {
                    let name = name.0.to_string();
                    self.counter(&name, level);
                    for (i, &(_, v)) in self.counters[&name].iter().enumerate() {
                        if i != 0 {
                            out.push_str(sep);
                        }
                        out.push_str(&number(v, format));
                    }
                }
                ContentItem::OpenQuote
                | ContentItem::CloseQuote
                | ContentItem::NoOpenQuote
                | ContentItem::NoCloseQuote => {
                    let open = matches!(item, ContentItem::OpenQuote | ContentItem::NoOpenQuote);
                    if !open {
                        if self.quotes == 0 {
                            continue;
                        }
                        self.quotes -= 1;
                    }
                    if matches!(item, ContentItem::OpenQuote | ContentItem::CloseQuote) {
                        match style.clone_quotes() {
                            Quotes::QuoteList(list) => {
                                if let Some(pair) =
                                    list.0.get(self.quotes).or_else(|| list.0.last())
                                {
                                    out.push_str(if open { &pair.opening } else { &pair.closing });
                                }
                            }
                            Quotes::Auto => out.push(match (self.quotes % 2, open) {
                                (0, true) => '“',
                                (0, false) => '”',
                                (_, true) => '‘',
                                _ => '’',
                            }),
                        }
                    }
                    if open {
                        self.quotes += 1;
                    }
                }
                ContentItem::Image(_) => {}
            }
        }
        result.content.insert((node, after), out);
    }
}

impl Generated {
    pub fn text(&self, el: NodeId, pseudo: Pseudo) -> Option<String> {
        self.content.get(&(el, pseudo == Pseudo::After)).cloned()
    }

    pub fn collect(dom: &Dom, styles: &StyleEngine, root: NodeId) -> Self {
        let mut state = State::default();
        let mut generated = Generated::default();
        let mut work = vec![(root, 0usize, false, false)];
        while let Some((node, level, exit, mut reversed)) = work.pop() {
            let Some(style) = styles.primary_style(node) else {
                continue;
            };
            let display = style.clone_display();
            if display.is_none() {
                continue;
            }
            if exit {
                state.pseudo(&mut generated, styles, node, level + 1, true);
                state.counters.retain(|_, v| {
                    while v.last().is_some_and(|(depth, _)| *depth > level) {
                        v.pop();
                    }
                    !v.is_empty()
                });
                continue;
            }
            state.apply(&style, level);
            if display.is_list_item() {
                let count = state.counter("list-item", level);
                if let Some(value) = dom
                    .attr(node, "value")
                    .and_then(|v| v.trim().parse::<i32>().ok())
                {
                    *count = value;
                } else if !style
                    .get_counters()
                    .counter_increment
                    .iter()
                    .any(|p| &*p.name.0 == "list-item")
                {
                    *count = count.saturating_add(if reversed { -1 } else { 1 });
                }
                let list_type = &style.get_list().list_style_type.0;
                let mut text = number(*count, list_type);
                if !text.is_empty() {
                    if !list_type.is_bullet() && !matches!(list_type, CounterStyle::String(_)) {
                        text.push('.');
                    }
                    if !matches!(list_type, CounterStyle::String(_)) {
                        text.push('\u{a0}');
                    }
                    generated.markers.insert(node, text);
                }
            }
            if dom.is_html_element(node, "ol")
                || dom.is_html_element(node, "ul")
                || dom.is_html_element(node, "menu")
            {
                reversed = dom.is_html_element(node, "ol") && dom.attr(node, "reversed").is_some();
                let start = dom
                    .attr(node, "start")
                    .and_then(|s| s.trim().parse::<i32>().ok())
                    .unwrap_or_else(|| {
                        if reversed {
                            dom.child_elements(node)
                                .filter(|&n| dom.is_html_element(n, "li"))
                                .count() as i32
                        } else {
                            1
                        }
                    });
                state.reset(
                    "list-item",
                    level + 1,
                    start.saturating_add(if reversed { 1 } else { -1 }),
                );
            }
            state.pseudo(&mut generated, styles, node, level + 1, false);
            work.push((node, level, true, reversed));
            let start = work.len();
            for child in dom.iter_rendered_children(node) {
                if dom.is_element(child) {
                    work.push((child, level + 1, false, reversed));
                }
            }
            work[start..].reverse();
        }
        generated
    }
}
