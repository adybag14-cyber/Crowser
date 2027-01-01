//! Platform-independent WebDriver computed role and accessible name.
//! Resolve references in their tree scope and walk rendered children, not
//! the platform accessibility tree (which can flatten presentational nodes).
use crate::{
    page::{Content, Tab},
    read::{collapse, tag},
};
use catpaw_dom::{Dom, NodeId};
use catpaw_style::{Pseudo, StyleEngine, cssom};
use catpaw_web::{agent, page::PageState};
use std::collections::{HashMap, HashSet};

fn text(d: &Dom, n: NodeId, key: &str) -> Option<String> {
    d.attr(n, key).map(collapse).filter(|s| !s.is_empty())
}
fn by_id(d: &Dom, n: NodeId, id: &str) -> Option<NodeId> {
    d.descendants(d.root_of(n))
        .find(|&e| d.attr(e, "id") == Some(id))
}
fn list_context(d: &Dom, n: NodeId) -> bool {
    let list = |e| match d.attr(e, "role") {
        Some("list" | "directory") => true,
        None => matches!(tag(d, e), "ul" | "ol" | "menu" | "dir"),
        _ => false,
    };
    if let Some(id) = d.attr(n, "id")
        && !id.is_empty()
        && d.descendants(d.root_of(n)).any(|e| {
            list(e)
                && d.attr(e, "aria-owns")
                    .is_some_and(|s| s.split_ascii_whitespace().any(|v| v == id))
        })
    {
        return true;
    }
    d.ancestors(n)
        .find(|&e| !matches!(tag(d, e), "span" | "div") || d.attr(e, "role").is_some())
        .is_some_and(list)
}

fn has_name(d: &Dom, n: NodeId) -> bool {
    has_aria_name(d, n) || text(d, n, "title").is_some()
}
fn has_aria_name(d: &Dom, n: NodeId) -> bool {
    text(d, n, "aria-label").is_some()
        || d.attr(n, "aria-labelledby").is_some_and(|refs| {
            refs.split_ascii_whitespace()
                .filter_map(|id| by_id(d, n, id))
                .any(|e| {
                    !collapse(&d.text_content(e)).is_empty()
                        || text(d, e, "aria-label").is_some()
                        || text(d, e, "alt").is_some()
                })
        })
}
fn presentation_conflict(d: &Dom, n: NodeId) -> bool {
    let has = |key: &str| d.attr(n, key).is_some();
    has("tabindex")
        || has("contenteditable")
        || matches!(tag(d, n), "a" | "area") && has("href")
        || matches!(
            tag(d, n),
            "input" | "textarea" | "button" | "select" | "summary"
        ) && !has("disabled")
        || [
            "aria-atomic",
            "aria-busy",
            "aria-controls",
            "aria-current",
            "aria-describedby",
            "aria-description",
            "aria-details",
            "aria-dropeffect",
            "aria-flowto",
            "aria-grabbed",
            "aria-haspopup",
            "aria-keyshortcuts",
            "aria-label",
            "aria-labelledby",
            "aria-live",
            "aria-owns",
            "aria-relevant",
            "aria-roledescription",
        ]
        .into_iter()
        .any(has)
}

pub(super) fn role(d: &Dom, n: NodeId) -> String {
    let attr = |key: &str| d.attr(n, key);
    let has = |key: &str| attr(key).is_some();
    let el = tag(d, n);
    for token in attr("role").unwrap_or_default().split_ascii_whitespace() {
        let token = token.to_ascii_lowercase();
        match token.as_str() {
            "none" | "presentation" if presentation_conflict(d, n) => break,
            "none" | "presentation" => return "none".into(),
            "form" | "region" if !has_name(d, n) => continue,
            "directory" => return "list".into(),
            "img" => return "image".into(),
            "alert" | "alertdialog" | "application" | "article" | "banner" | "blockquote"
            | "button" | "caption" | "cell" | "checkbox" | "code" | "columnheader" | "combobox"
            | "comment" | "complementary" | "contentinfo" | "definition" | "deletion"
            | "dialog" | "document" | "emphasis" | "feed" | "figure" | "form" | "generic"
            | "grid" | "gridcell" | "group" | "heading" | "image" | "insertion" | "link"
            | "list" | "listbox" | "listitem" | "log" | "main" | "mark" | "marquee" | "math"
            | "menu" | "menubar" | "menuitem" | "menuitemcheckbox" | "menuitemradio" | "meter"
            | "navigation" | "note" | "option" | "paragraph" | "progressbar" | "radio"
            | "radiogroup" | "region" | "row" | "rowgroup" | "rowheader" | "scrollbar"
            | "search" | "searchbox" | "separator" | "slider" | "spinbutton" | "status"
            | "strong" | "subscript" | "suggestion" | "superscript" | "switch" | "tab"
            | "table" | "tablist" | "tabpanel" | "term" | "textbox" | "time" | "timer"
            | "toolbar" | "tooltip" | "tree" | "treegrid" | "treeitem" | "graphics-document"
            | "graphics-object" | "graphics-symbol" | "sectionheader" | "sectionfooter" => {
                return token;
            }
            _ => {}
        }
    }
    let scoped = |main: bool| {
        d.ancestors(n).any(|p| {
            matches!(tag(d, p), "article" | "aside" | "section" | "nav")
                || main && tag(d, p) == "main"
                || matches!(
                    d.attr(p, "role"),
                    Some("article" | "complementary" | "navigation" | "region")
                )
        })
    };
    match el {
        "a" | "area" if has("href") => "link",
        "address" | "details" | "fieldset" | "hgroup" | "optgroup" => "group",
        "article" => "article",
        "aside" if !scoped(false) || has_name(d, n) => "complementary",
        "blockquote" => "blockquote",
        "button" => "button",
        "summary"
            if d.parent_element(n).is_some_and(|p| {
                tag(d, p) == "details"
                    && d.child_elements(p).find(|&e| tag(d, e) == "summary") == Some(n)
            }) =>
        {
            "button"
        }
        "caption" | "figcaption" => "caption",
        "code" => "code",
        "datalist" => "listbox",
        "dd" => "definition",
        "del" | "s" => "deletion",
        "dfn" | "dt" => "term",
        "dialog" => "dialog",
        "em" => "emphasis",
        "figure" => "figure",
        "footer" if !scoped(true) => "contentinfo",
        "footer" => "sectionfooter",
        "form" if has_name(d, n) => "form",
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "heading",
        "header" if !scoped(true) => "banner",
        "header" => "sectionheader",
        "hr" => "separator",
        "html" => "document",
        "img"
            if attr("alt").is_some_and(|v| v.trim().is_empty())
                && !has_aria_name(d, n)
                && !has("tabindex") =>
        {
            "none"
        }
        "img"
            if !has_name(d, n)
                && ["src", "srcset", "alt"]
                    .iter()
                    .all(|k| text(d, n, k).is_none()) =>
        {
            "generic"
        }
        "img" => "image",
        "input" => match attr("type").unwrap_or("text").to_ascii_lowercase().as_str() {
            "radio" => "radio",
            "checkbox" if has("switch") => "switch",
            "checkbox" => "checkbox",
            "submit" | "reset" | "button" | "image" => "button",
            "range" => "slider",
            "number" => "spinbutton",
            "search" | "text" | "email" | "tel" | "url" if has("list") => "combobox",
            "search" => "searchbox",
            "hidden" | "password" | "date" | "datetime-local" | "time" | "month" | "week"
            | "color" | "file" => "",
            _ => "textbox",
        },
        "ins" => "insertion",
        "li" if list_context(d, n) => "listitem",
        "main" => "main",
        "mark" => "mark",
        "math" => "math",
        "meter" => "meter",
        "nav" => "navigation",
        "ol" | "ul" | "menu" | "dir" => "list",
        "option" => "option",
        "output" => "status",
        "p" => "paragraph",
        "progress" => "progressbar",
        "search" => "search",
        "section" if has_name(d, n) => "region",
        "select"
            if has("multiple")
                || attr("size")
                    .and_then(|v| v.parse::<u32>().ok())
                    .is_some_and(|s| s > 1) =>
        {
            "listbox"
        }
        "select" => "combobox",
        "strong" => "strong",
        "sub" => "subscript",
        "sup" => "superscript",
        "table" => "table",
        "thead" | "tbody" | "tfoot" => "rowgroup",
        "td" if d
            .ancestors(n)
            .any(|p| matches!(d.attr(p, "role"), Some("grid" | "treegrid"))) =>
        {
            "gridcell"
        }
        "td" => "cell",
        "textarea" => "textbox",
        "time" => "time",
        "th" if matches!(attr("scope"), Some("row" | "rowgroup")) => "rowheader",
        "th" if !has("scope")
            && d.parent_element(n).is_some_and(|tr| {
                tag(d, tr) == "tr" && d.child_elements(tr).any(|e| tag(d, e) == "td")
            }) =>
        {
            "rowheader"
        }
        "th" => "columnheader",
        "tr" => "row",
        _ => "generic",
    }
    .to_owned()
}

/// Match in document order, so the remote realm can intersect the results
/// with its start nodes without exposing DOM identifiers to script.
pub(super) fn matches_in_document(
    page: &PageState,
    expected_role: Option<&str>,
    expected_name: Option<&str>,
) -> Vec<usize> {
    agent::with_styles(page, |styles, d| {
        d.descendants(d.document())
            .filter(|&n| d.is_element(n))
            .enumerate()
            .filter_map(|(index, n)| {
                if expected_role.is_some_and(|value| role(d, n) != value)
                    || expected_name
                        .is_some_and(|value| Name::compute(d, n, Some((page, styles))) != value)
                {
                    return None;
                }
                Some(index)
            })
            .collect()
    })
}

pub(super) fn label(tab: &Tab, n: NodeId) -> String {
    if let Content::Live(page) = &tab.content
        && let Some(state) = page.frame_state(page.current_frame())
    {
        return agent::with_styles(state, |styles, d| {
            Name::compute(d, n, Some((state, styles)))
        });
    }
    tab.with_frame_dom(|d| Name::compute(d, n, None))
}

struct Name<'a> {
    dom: &'a Dom,
    live: Option<(&'a PageState, &'a StyleEngine)>,
    path: HashSet<NodeId>,
    referenced_nodes: HashSet<NodeId>,
    actions: HashSet<NodeId>,
    owners: HashMap<NodeId, NodeId>,
    owned: HashMap<NodeId, Vec<NodeId>>,
    root: NodeId,
}

impl<'a> Name<'a> {
    fn compute(d: &'a Dom, n: NodeId, live: Option<(&'a PageState, &'a StyleEngine)>) -> String {
        let mut name = Self {
            dom: d,
            live,
            path: HashSet::new(),
            referenced_nodes: HashSet::new(),
            actions: d
                .attr(n, "aria-actions")
                .unwrap_or_default()
                .split_ascii_whitespace()
                .filter_map(|id| by_id(d, n, id))
                .collect(),
            owners: HashMap::new(),
            owned: HashMap::new(),
            root: n,
        };
        // Ownership changes the rendered child sequence, including for
        // nodes moved out of the subtree being named. Resolve one owner
        // per child in tree order, rejecting self-ownership and cycles.
        for owner in d.descendants(d.root_of(n)) {
            let Some(ids) = d.attr(owner, "aria-owns") else {
                continue;
            };
            if name.hidden_tree(owner) {
                continue;
            }
            for target in ids
                .split_ascii_whitespace()
                .filter_map(|id| by_id(d, owner, id))
            {
                if name.owners.contains_key(&target) || name.hidden(target) {
                    continue;
                }
                // aria-hidden on the old parent stops applying after a move.
                // The DOM ancestors still determine whether CSS renders it.
                if d.ancestors(target).any(|p| {
                    d.is_element(p)
                        && (d.attr(p, "inert").is_some()
                            || name.style(p, "display") == "none"
                            || name.style(p, "content-visibility") == "hidden"
                            || (d.attr(p, "hidden").is_some()
                                && name.style(p, "display").is_empty()))
                }) {
                    continue;
                }
                let mut ancestor = Some(owner);
                while let Some(p) = ancestor {
                    if p == target {
                        break;
                    }
                    ancestor = name.owners.get(&p).copied().or_else(|| d.parent_element(p));
                }
                if ancestor.is_none() {
                    name.owners.insert(target, owner);
                    name.owned.entry(owner).or_default().push(target);
                }
            }
        }
        collapse(&name.walk(n, false, false))
    }
    fn style(&self, n: NodeId, key: &str) -> String {
        self.live
            .map(|(_, s)| cssom::cascaded_value(s, n, key))
            .unwrap_or_default()
    }
    fn hidden(&self, n: NodeId) -> bool {
        let d = self.dom;
        matches!(
            tag(d, n),
            "script" | "style" | "template" | "noscript" | "head"
        ) || d.attr(n, "inert").is_some()
            || d.attr(n, "aria-hidden")
                .is_some_and(|v| v.eq_ignore_ascii_case("true"))
            || tag(d, n) == "input" && d.attr(n, "type") == Some("hidden")
            || self.style(n, "display") == "none"
                && !matches!(tag(d, n), "area" | "rp")
                && !(n == self.root
                    && tag(d, n) == "dialog"
                    && d.attr(n, "open").is_none()
                    && d.attr(n, "hidden").is_none())
            || d.attr(n, "hidden").is_some() && self.style(n, "display").is_empty()
            || matches!(self.style(n, "visibility").as_str(), "hidden" | "collapse")
            || self.style(n, "content-visibility") == "hidden"
    }
    fn hidden_tree(&self, n: NodeId) -> bool {
        self.hidden(n)
            || self
                .dom
                .ancestors(n)
                .any(|e| self.dom.is_element(e) && self.hidden(e))
    }
    fn walk(&mut self, n: NodeId, referenced: bool, include_hidden: bool) -> String {
        // A node reached through an IDREF can also occur later in the
        // rendered subtree. Its alternative contributes only once.
        if (!referenced && self.referenced_nodes.contains(&n))
            || self.path.len() >= 128
            || !include_hidden && self.hidden(n)
            || !self.path.insert(n)
        {
            return String::new();
        }
        let s = self.alternative(n, referenced, include_hidden);
        self.path.remove(&n);
        s
    }
    fn alternative(&mut self, n: NodeId, referenced: bool, include_hidden: bool) -> String {
        let d = self.dom;
        let el = tag(d, n);
        let attr = |key: &str| text(d, n, key);
        let r = role(d, n);
        let nested = n != self.root || referenced;
        if !nested
            && (r == "none" && el != "img"
                || (d.attr(n, "role").is_some()
                    && matches!(
                        r.as_str(),
                        "caption"
                            | "code"
                            | "deletion"
                            | "emphasis"
                            | "insertion"
                            | "generic"
                            | "paragraph"
                            | "strong"
                            | "subscript"
                            | "superscript"
                    )))
        {
            return String::new();
        }
        if !referenced && let Some(ids) = attr("aria-labelledby") {
            let mut seen = HashSet::new();
            let mut names = vec![];
            for e in ids
                .split_ascii_whitespace()
                .filter_map(|id| by_id(d, n, id))
                .filter(|e| seen.insert(*e))
            {
                let hidden = self.hidden_tree(e);
                // A self-reference can use aria-label or contents, but cannot
                // start another labelledby traversal.
                names.push(if e == n {
                    self.alternative(e, true, hidden)
                } else {
                    let text = self.walk(e, true, hidden);
                    self.referenced_nodes.insert(e);
                    text
                });
            }
            let name = names.join(" ");
            if !name.trim().is_empty() {
                return name;
            }
        }
        if nested
            && n != self.root
            && let Some(value) = self.embedded(n, &r)
        {
            return value;
        }
        if el != "slot"
            && let Some(label) = attr("aria-label")
        {
            return label;
        }
        if matches!(
            el,
            "input" | "textarea" | "button" | "select" | "meter" | "output" | "progress"
        ) {
            let mut labels = vec![];
            for e in d
                .descendants(d.root_of(n))
                .filter(|&e| tag(d, e) == "label")
            {
                let associated = if let Some((page, _)) = self.live {
                    agent::labeled_control(page, e) == Some(n)
                } else if let Some(id) = d.attr(e, "for") {
                    by_id(d, e, id) == Some(n)
                } else {
                    d.descendants(e).find(|&x| {
                        matches!(
                            tag(d, x),
                            "input"
                                | "textarea"
                                | "button"
                                | "select"
                                | "meter"
                                | "output"
                                | "progress"
                        )
                    }) == Some(n)
                };
                if associated && !self.hidden_tree(e) {
                    labels.push(self.walk(e, referenced, false));
                }
            }
            let name = labels.join(" ");
            if !name.trim().is_empty() {
                return name;
            }
        }
        let kind = d.attr(n, "type").unwrap_or("text").to_ascii_lowercase();
        if (matches!(el, "img" | "area") || el == "input" && kind == "image")
            && let Some(alt) = d.attr(n, "alt").map(collapse)
        {
            return alt;
        }
        if el == "input" && matches!(kind.as_str(), "button" | "submit" | "reset") {
            if let Some(value) = attr("value") {
                return value;
            }
            if d.attr(n, "value").is_none() {
                if kind == "submit" {
                    return "Submit".into();
                }
                if kind == "reset" {
                    return "Reset".into();
                }
            }
        }
        let caption = match el {
            "fieldset" => "legend",
            "table" => "caption",
            "svg" | "circle" | "rect" | "path" | "line" | "polygon" | "ellipse" | "g" | "use" => {
                "title"
            }
            "optgroup"
                if d.child_elements(n)
                    .next()
                    .is_some_and(|c| tag(d, c) == "legend") =>
            {
                "legend"
            }
            _ => "",
        };
        if !caption.is_empty()
            && let Some(e) = d
                .child_elements(n)
                .find(|&e| tag(d, e) == caption && (caption == "title" || !self.hidden(e)))
        {
            let s = self.walk(e, referenced, include_hidden || caption == "title");
            if !s.trim().is_empty() {
                return s;
            }
        }
        if matches!(el, "optgroup" | "option")
            && let Some(s) = attr("label")
        {
            return s;
        }
        if nested
            || el == "summary"
            || r == "row"
                && (el != "tr"
                    || d.ancestors(n)
                        .any(|p| matches!(d.attr(p, "role"), Some("grid" | "treegrid"))))
            || matches!(
                r.as_str(),
                "button"
                    | "cell"
                    | "checkbox"
                    | "columnheader"
                    | "gridcell"
                    | "heading"
                    | "link"
                    | "menuitem"
                    | "menuitemcheckbox"
                    | "menuitemradio"
                    | "option"
                    | "radio"
                    | "rowheader"
                    | "switch"
                    | "tab"
                    | "tooltip"
                    | "treeitem"
            )
        {
            let s = self.contents(n, referenced, include_hidden);
            if nested && !s.is_empty() || !s.trim().is_empty() {
                return s;
            }
        }
        if let Some(title) = attr("title") {
            return title;
        }
        if el == "input" && kind == "image" {
            return "Submit Query".into();
        }
        if el == "img"
            && d.attr(n, "alt").is_none()
            && let Some(p) = d.parent_element(n)
            && tag(d, p) == "figure"
            && d.child_elements(p).count() == 2
            && !d
                .children(p)
                .any(|e| d.node(e).as_text().is_some_and(|s| !s.trim().is_empty()))
            && let Some(c) = d.child_elements(p).find(|&e| tag(d, e) == "figcaption")
        {
            return self.walk(c, referenced, include_hidden);
        }
        if matches!(
            r.as_str(),
            "textbox" | "searchbox" | "spinbutton" | "combobox"
        ) || el == "input" && kind == "password"
        {
            return attr("placeholder")
                .or_else(|| attr("aria-placeholder"))
                .unwrap_or_default();
        }
        String::new()
    }
    fn embedded(&self, n: NodeId, r: &str) -> Option<String> {
        let d = self.dom;
        let el = tag(d, n);
        if el == "select"
            && let Some((page, _)) = self.live
        {
            return Some(
                agent::selected_options(page, n)
                    .into_iter()
                    .map(|e| agent::option_label_and_value(page, e).0)
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        if matches!(r, "listbox" | "combobox") {
            let selected = d
                .descendants(n)
                .filter(|&e| {
                    d.attr(e, "aria-selected") == Some("true") || d.attr(e, "selected").is_some()
                })
                .map(|e| d.text_content(e))
                .collect::<Vec<_>>();
            if !selected.is_empty() {
                return Some(selected.join(" "));
            }
        }
        if matches!(
            r,
            "slider" | "spinbutton" | "progressbar" | "meter" | "scrollbar"
        ) {
            return text(d, n, "aria-valuetext")
                .or_else(|| text(d, n, "aria-valuenow"))
                .or_else(|| text(d, n, "value"));
        }
        if matches!(r, "textbox" | "searchbox" | "combobox") {
            return self
                .live
                .and_then(|(p, _)| agent::control_value(p, n))
                .or_else(|| text(d, n, "value"))
                .or_else(|| Some(d.text_content(n)));
        }
        None
    }
    fn contents(&mut self, n: NodeId, referenced: bool, hidden: bool) -> String {
        let d = self.dom;
        let live = self.live;
        let pseudo = move |which| {
            live.map(|(_, s)| cssom::generated_text(s, n, which))
                .unwrap_or_default()
        };
        let mut out = pseudo(Pseudo::Before);
        let parent = d.element(n).and_then(|e| e.shadow_root).unwrap_or(n);
        let mut children = if tag(d, n) == "slot" {
            d.assigned_nodes(n)
        } else {
            vec![]
        };
        if children.is_empty() {
            children.extend(d.children(parent));
        }
        children.retain(|e| !self.owners.contains_key(e));
        if let Some(owned) = self.owned.get(&n) {
            children.extend_from_slice(owned);
        }
        for e in children {
            // Action targets are excluded from the root's name from
            // content, even when reached through a native or ARIA label.
            if self.actions.contains(&e) {
                continue;
            }
            if let Some(s) = d.node(e).as_text() {
                if hidden || !matches!(self.style(n, "visibility").as_str(), "hidden" | "collapse")
                {
                    match self.style(n, "text-transform").as_str() {
                        "uppercase" => out.push_str(&s.to_uppercase()),
                        "lowercase" => out.push_str(&s.to_lowercase()),
                        "capitalize" => {
                            let mut first = out.chars().next_back().is_none_or(char::is_whitespace);
                            for c in s.chars() {
                                if first && c.is_alphabetic() {
                                    out.extend(c.to_uppercase());
                                } else {
                                    out.push(c);
                                }
                                if c.is_alphanumeric() {
                                    first = false;
                                }
                                if c.is_whitespace() {
                                    first = true;
                                }
                            }
                        }
                        _ => out.push_str(s),
                    }
                }
            } else if d.is_element(e) {
                // Unlike display:none, visibility can be overridden by a child.
                let s = if !hidden
                    && self.style(e, "visibility") == "hidden"
                    && self.style(e, "display") != "none"
                    && d.attr(e, "aria-hidden") != Some("true")
                    && self.path.len() < 128
                    && self.path.insert(e)
                {
                    let result = self.contents(e, referenced, false);
                    self.path.remove(&e);
                    result
                } else {
                    self.walk(e, referenced, hidden)
                };
                let boundary = !matches!(
                    self.style(e, "display").as_str(),
                    "inline" | "contents" | ""
                ) || tag(d, e) == "br";
                if boundary {
                    out.push(' ');
                }
                out.push_str(&s);
                if boundary {
                    out.push(' ');
                }
            }
        }
        out.push_str(&pseudo(Pseudo::After));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn semantics(html: &str) -> (String, String) {
        let d = catpaw_dom::parse_html(html, &Default::default()).dom;
        let n = by_id(&d, d.document(), "subject").unwrap();
        (role(&d, n), Name::compute(&d, n, None))
    }

    #[test]
    fn name_from_content_applies_ownership_and_root_actions() {
        let (_, name) = semantics(
            r#"<button id=subject aria-owns="extra extra" aria-actions="edit">Save <span><span id=edit>Edit</span></span></button>
               <div aria-hidden=true><span id=extra aria-owns="subject"> file</span></div>"#,
        );
        assert_eq!(name, "Save file");
    }

    #[test]
    fn labelledby_allows_self_and_hidden_references_once() {
        let (_, name) = semantics(
            r#"<button id=subject aria-label="Delete" aria-labelledby="subject file file">×</button>
               <span id=file hidden>Document <span hidden>3</span></span>"#,
        );
        assert_eq!(name, "Delete Document 3");
    }

    #[test]
    fn native_labels_follow_tree_order_and_skip_the_labeled_control() {
        let (role, name) = semantics(
            r#"<label for=subject>First</label><label>Last <input id=subject value="X"></label>"#,
        );
        assert_eq!(role, "textbox");
        assert_eq!(name, "First Last");
    }

    #[test]
    fn fallback_role_and_inline_image_text() {
        let (role, name) = semantics(
            r#"<div id=subject role="unknown button">A<img alt=B><i>C</i><span aria-hidden=true>D</span></div>"#,
        );
        assert_eq!(role, "button");
        assert_eq!(name, "ABC");
    }

    #[test]
    fn focusable_control_retains_its_native_role() {
        let (role, name) = semantics("<button id=subject role=presentation>OK</button>");
        assert_eq!(role, "button");
        assert_eq!(name, "OK");
    }
}
