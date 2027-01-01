//! CSS counter scope, quote depth and list numbering are evaluated in
//! tree order, before inline formatting groups text into visual runs.
use catpaw_dom::{Dom, NodeId};
use catpaw_style::{Pseudo, StyleEngine};
use std::collections::HashMap;
mod counters;
use style::properties::ComputedValues;
use style::values::computed::{
    Quotes,
    counters::{Content, ContentItem},
};

#[derive(Default)]
pub(crate) struct Generated {
    content: HashMap<(NodeId, bool), (String, style::servo_arc::Arc<ComputedValues>)>,
    pub markers: HashMap<NodeId, String>,
}

#[derive(Default)]
struct State {
    counters: HashMap<String, Vec<(usize, i32)>>,
    quotes: usize,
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
                ContentItem::Counter(name, format) => out.push_str(&counters::format(
                    *self.counter(&name.0.to_string(), level),
                    format,
                    styles,
                    None,
                )),
                ContentItem::Counters(name, sep, format) => {
                    let name = name.0.to_string();
                    self.counter(&name, level);
                    for (i, &(_, v)) in self.counters[&name].iter().enumerate() {
                        if i != 0 {
                            out.push_str(sep);
                        }
                        out.push_str(&counters::format(v, format, styles, None));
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
        result.content.insert((node, after), (out, style));
    }
}

impl Generated {
    pub(crate) fn is_empty(&self) -> bool {
        self.content.is_empty() && self.markers.is_empty()
    }

    pub(crate) fn has_pseudos(&self) -> bool {
        !self.content.is_empty()
    }

    pub fn text(&self, el: NodeId, pseudo: Pseudo) -> Option<String> {
        self.content
            .get(&(el, pseudo == Pseudo::After))
            .map(|(text, _)| text.clone())
    }

    pub fn style(&self, el: NodeId, after: bool) -> Option<&style::servo_arc::Arc<ComputedValues>> {
        self.content.get(&(el, after)).map(|(_, style)| style)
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
                let inside = style.clone_list_style_position()
                    == style::computed_values::list_style_position::T::Inside;
                let text = counters::format(*count, list_type, styles, Some(inside));
                if !text.is_empty() {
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
