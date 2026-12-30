//! Build snapshots on the browser actor. The bus sees only owned data.
//! Resolve ID references in tree order and report inverse relations.
use super::{
    attributes::annotate,
    roles::platform_role,
    tree::{Node, Tree, relation, role},
};
use crate::read::{collapse, tag};
use catpaw_dom::{Dom, NodeId};
use std::collections::{HashMap, HashSet};

fn hidden(d: &Dom, n: NodeId) -> bool {
    let attr = |key: &str| d.attr(n, key);
    if matches!(
        tag(d, n),
        "head" | "script" | "template" | "style" | "noscript"
    ) || attr("hidden").is_some()
        || attr("inert").is_some()
        || attr("aria-hidden").is_some_and(|s| s.eq_ignore_ascii_case("true"))
        || tag(d, n) == "input" && attr("type").is_some_and(|s| s.eq_ignore_ascii_case("hidden"))
    {
        return true;
    }
    if let Some(style) = attr("style") {
        for rule in style.split(';').rev() {
            let Some((key, value)) = rule.split_once(':') else {
                continue;
            };
            let value = value.split('!').next().unwrap_or("").trim();
            if key.trim().eq_ignore_ascii_case("display") {
                return value.eq_ignore_ascii_case("none");
            }
        }
    }
    false
}

fn label_text(d: &Dom, n: NodeId) -> String {
    let text = d.text_content(n);
    let s = d
        .attr(n, "aria-label")
        .or_else(|| d.attr(n, "alt"))
        .unwrap_or(&text);
    collapse(s)
}
fn labelled(d: &Dom, ids: &HashMap<&str, NodeId>, names: &str) -> String {
    let mut seen = HashSet::new();
    names
        .split_ascii_whitespace()
        .filter(|name| seen.insert(*name))
        .filter_map(|name| ids.get(name))
        .map(|&id| label_text(d, id))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
fn name(
    d: &Dom,
    n: NodeId,
    ids: &HashMap<&str, NodeId>,
    labels: &HashMap<NodeId, Vec<NodeId>>,
    r: u32,
) -> String {
    let attr = |key: &str| d.attr(n, key);
    if let Some(references) = attr("aria-labelledby") {
        let text = labelled(d, ids, references);
        if !text.is_empty() {
            return text;
        }
    }
    if let Some(value) = attr("aria-label").filter(|v| !v.trim().is_empty()) {
        return collapse(value);
    }
    if let Some(list) = labels.get(&n) {
        let text = list
            .iter()
            .map(|&id| label_text(d, id))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if !text.is_empty() {
            return text;
        }
    }
    let el = tag(d, n);
    if (matches!(el, "img" | "area") || el == "input" && attr("type") == Some("image"))
        && let Some(alt) = attr("alt")
    {
        return collapse(alt);
    }
    if el == "input"
        && r == role::PUSH_BUTTON
        && let Some(v) = attr("value")
    {
        return collapse(v);
    }
    if matches!(el, "fieldset" | "figure" | "table") {
        let caption = match el {
            "fieldset" => "legend",
            "table" => "caption",
            _ => "figcaption",
        };
        if let Some(child) = d.child_elements(n).find(|&child| tag(d, child) == caption) {
            return label_text(d, child);
        }
    }
    if matches!(
        r,
        role::PUSH_BUTTON
            | role::TOGGLE_BUTTON
            | role::LIST_ITEM
            | role::LINK
            | role::HEADING
            | role::LABEL
            | role::CAPTION
            | role::MENU_ITEM
            | role::CHECK_MENU_ITEM
            | role::RADIO_MENU_ITEM
            | role::PAGE_TAB
            | role::CHECK_BOX
            | role::RADIO_BUTTON
            | role::TREE_ITEM
            | role::TABLE_CELL
            | role::ROW_HEADER
            | role::COLUMN_HEADER
            | role::TOOL_TIP
    ) {
        let text = label_text(d, n);
        if !text.is_empty() {
            return text;
        }
    }
    attr("title")
        .or_else(|| attr("aria-placeholder"))
        .or_else(|| attr("placeholder"))
        .map(collapse)
        .unwrap_or_default()
}

fn relate(tree: &mut Tree, source: usize, kind: u32, dest: usize) {
    let rels = &mut tree.nodes[source].relations;
    if let Some((_, targets)) = rels.iter_mut().find(|(r, _)| *r == kind) {
        if !targets.contains(&dest) {
            targets.push(dest)
        }
    } else {
        rels.push((kind, vec![dest]))
    }
}

pub(super) fn document(t: &mut Tree, d: &Dom, url: String, title: String, focused: Option<NodeId>) {
    let frame = t.push(0, Node::new(role::FRAME, title.clone()));
    let mut root = Node::new(role::DOCUMENT_WEB, title);
    let base = url::Url::parse(&url).ok();
    root.document = Some(url);
    let doc = t.push(frame, root);
    let mut ids = HashMap::new();
    let mut html_labels = Vec::new();
    for node in d.descendants(d.document()) {
        if let Some(id) = d.attr(node, "id").filter(|id| !id.is_empty()) {
            ids.entry(id).or_insert(node);
        }
        if tag(d, node) == "label" {
            html_labels.push(node)
        }
    }
    let mut labels: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
    for node in html_labels {
        let target = if let Some(id) = d.attr(node, "for") {
            ids.get(id).copied()
        } else {
            d.descendants(node).find(|&id| {
                matches!(
                    tag(d, id),
                    "button" | "input" | "textarea" | "select" | "output" | "meter" | "progress"
                )
            })
        };
        if let Some(control) = target {
            labels.entry(control).or_default().push(node)
        }
    }
    let mut parents = HashMap::from([(d.document(), doc)]);
    let mut exposed = Vec::new();
    let mut inherited: HashMap<NodeId, NodeId> = HashMap::new();
    for n in d.descendants(d.document()) {
        let Some(parent) = d.parent(n) else { continue };
        let Some(&p) = parents.get(&parent) else {
            continue;
        };
        if let Some(text) = d.node(n).as_text() {
            let text = collapse(text);
            if !text.is_empty() {
                let mut content = Node::new(role::STATIC, text);
                content.source = Some(n);
                t.push(p, content);
            }
            continue;
        }
        if !d.is_element(n) || hidden(d, n) {
            continue;
        }
        if tag(d, n) == "output"
            || d.attr(n, "aria-live").is_some()
            || matches!(d.attr(n, "role"), Some("status" | "alert" | "log"))
        {
            inherited.insert(n, n);
        } else if let Some(&live) = inherited.get(&parent) {
            inherited.insert(n, live);
        }
        if matches!(d.attr(n, "role"), Some("none" | "presentation"))
            && d.attr(n, "tabindex").is_none()
            && !d
                .element(n)
                .is_some_and(|el| el.attrs.iter().any(|a| a.name.local.starts_with("aria-")))
        {
            parents.insert(n, p);
            continue;
        }
        let (r, token) = platform_role(d, n);
        let mut a = Node::new(r, name(d, n, &ids, &labels, r));
        if let Some(described) = d.attr(n, "aria-describedby") {
            a.description = labelled(d, &ids, described)
        }
        if a.description.is_empty() {
            a.description = d
                .attr(n, "aria-description")
                .or_else(|| d.attr(n, "title").filter(|&s| s != a.name))
                .map(collapse)
                .unwrap_or_default();
        }
        a.source = Some(n);
        if r == role::IMAGE {
            let locale = std::iter::once(n)
                .chain(d.ancestors(n))
                .filter_map(|i| d.attr(i, "lang"))
                .find(|s| !s.is_empty())
                .unwrap_or("en-US")
                .to_owned();
            a.image = Some(Box::new(super::tree::Image {
                locale,
                ..Default::default()
            }));
        }
        if r == role::ENTRY {
            a.text = Some(if tag(d, n) == "input" {
                String::new()
            } else {
                d.text_content(n)
            })
        }
        if r == role::LINK
            && let Some(raw) = d.attr(n, "href")
        {
            a.link = base
                .as_ref()
                .and_then(|url| url.join(raw).ok())
                .map(String::from)
        }
        annotate(d, n, token, &mut a, focused);
        if let Some(&live) = inherited.get(&n) {
            for key in ["live", "atomic", "relevant", "busy"] {
                if let Some(value) = d.attr(live, &format!("aria-{key}")) {
                    a.attrs.insert(format!("container-{key}"), value.to_owned());
                }
            }
            if tag(d, live) == "output" && d.attr(live, "aria-live").is_none() {
                a.attrs.insert("container-live".into(), "polite".into());
            }
            if let Some(role) = d
                .attr(live, "role")
                .or_else(|| (tag(d, live) == "output").then_some("status"))
            {
                a.attrs
                    .insert("container-live-role".into(), role.to_owned());
            }
        }
        let idx = t.push(p, a);
        exposed.push((n, idx));
        parents.insert(n, idx);
    }
    super::table::populate(t, d, doc);
    for &(n, idx) in &exposed {
        if tag(d, n) == "summary"
            && let Some(details) = d.parent(n).filter(|&p| tag(d, p) == "details")
            && d.child_elements(details).find(|&c| tag(d, c) == "summary") == Some(n)
            && let Some(&container) = parents.get(&details)
        {
            relate(t, idx, relation::DETAILS, container);
            relate(t, container, relation::DETAILS_FOR, idx);
        }
        let expected = match tag(d, n) {
            "caption" => Some("table"),
            "legend" => Some("fieldset"),
            "figcaption" => Some("figure"),
            _ => None,
        };
        if let Some(expected) = expected
            && let Some(&parent) = d
                .parent(n)
                .filter(|&p| tag(d, p) == expected)
                .and_then(|p| parents.get(&p))
        {
            relate(t, idx, relation::LABEL_FOR, parent);
            relate(t, parent, relation::LABELLED_BY, idx);
        }
        if t.nodes[idx].attrs.get("setsize").is_some_and(|v| v == "-1")
            && let Some(parent) = t.nodes[idx].parent
        {
            t.nodes[idx].state |= super::tree::state::INDETERMINATE;
            let count = t.nodes[parent]
                .children
                .iter()
                .filter(|&&s| t.nodes[s].role == t.nodes[idx].role)
                .count();
            t.nodes[idx]
                .attrs
                .insert("setsize".into(), count.to_string());
        }
    }
    for (n, source) in exposed {
        for (key, kind, inverse) in [
            (
                "aria-labelledby",
                relation::LABELLED_BY,
                relation::LABEL_FOR,
            ),
            (
                "aria-describedby",
                relation::DESCRIBED_BY,
                relation::DESCRIPTION_FOR,
            ),
            (
                "aria-controls",
                relation::CONTROLLER_FOR,
                relation::CONTROLLED_BY,
            ),
            ("aria-flowto", relation::FLOWS_TO, relation::FLOWS_FROM),
            ("aria-details", relation::DETAILS, relation::DETAILS_FOR),
            (
                "aria-errormessage",
                relation::ERROR_MESSAGE,
                relation::ERROR_FOR,
            ),
        ] {
            let Some(refs) = d.attr(n, key) else { continue };
            if kind == relation::ERROR_MESSAGE
                && t.nodes[source].state & super::tree::state::INVALID_ENTRY == 0
            {
                continue;
            }
            for target in refs.split_ascii_whitespace().filter_map(|v| ids.get(v)) {
                if let Some(&dest) = parents.get(target)
                    && dest != source
                {
                    relate(t, source, kind, dest);
                    relate(t, dest, inverse, source);
                }
            }
        }
        if let Some(labels) = labels.get(&n)
            && d.attr(n, "aria-labelledby").is_none()
        {
            for target in labels {
                if let Some(&dest) = parents.get(target) {
                    relate(t, source, relation::LABELLED_BY, dest);
                    relate(t, dest, relation::LABEL_FOR, source);
                }
            }
        }
    }
}
