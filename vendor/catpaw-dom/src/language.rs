//! Language inheritance and HTML directionality are DOM concepts. Selector
//! matching and form submission must agree even before layout exists.
use crate::{Dom, NodeId, ns};
use unicode_bidi::{BidiClass, bidi_class};

fn inherited_from(dom: &Dom, node: NodeId) -> Option<NodeId> {
    let parent = dom.parent(node)?;
    dom.shadow_host(parent)
        .or_else(|| dom.is_element(parent).then_some(parent))
}

pub fn language(dom: &Dom, element: NodeId, skip_self: bool) -> Option<&str> {
    let mut at = if skip_self {
        inherited_from(dom, element)
    } else {
        Some(element)
    };
    while let Some(n) = at {
        let data = dom.element(n)?;
        if let Some(attr) = data
            .attrs
            .iter()
            .find(|a| a.name.ns == ns!(xml) && &*a.name.local == "lang")
        {
            return Some(&attr.value);
        }
        if (data.is_html() || data.name.ns == ns!(svg))
            && let Some(lang) = data.attr("lang")
        {
            return Some(lang);
        }
        at = inherited_from(dom, n);
    }
    if dom.owner_document(element) == dom.document() {
        dom.default_language.as_deref()
    } else {
        None
    }
}

pub fn first_strong(text: &str) -> Option<bool> {
    text.chars().find_map(|ch| match bidi_class(ch) {
        BidiClass::L => Some(false),
        BidiClass::R | BidiClass::AL => Some(true),
        _ => None,
    })
}

fn explicit(dom: &Dom, node: NodeId) -> Option<&'static str> {
    let el = dom.element(node)?;
    if !el.is_html() {
        return None;
    }
    for key in ["ltr", "rtl", "auto"] {
        if el.attr("dir").is_some_and(|s| s.eq_ignore_ascii_case(key)) {
            return Some(key);
        }
    }
    if dom.is_html_element(node, "bdi") {
        return Some("auto");
    }
    None
}

fn automatic(dom: &Dom, element: NodeId) -> Option<bool> {
    if let Some(el) = dom.element(element) {
        // Only textual and button-like input states participate via their
        // value. Recheck the current type even when a dirty value was cached.
        if dom.is_html_element(element, "input")
            && let Some(kind) = el.attr("type")
            && [
                "date",
                "month",
                "week",
                "time",
                "datetime-local",
                "number",
                "range",
                "color",
                "checkbox",
                "radio",
                "file",
                "image",
            ]
            .iter()
            .any(|ty| kind.eq_ignore_ascii_case(ty))
        {
            return Some(false);
        }
        if (dom.is_html_element(element, "textarea") || dom.is_html_element(element, "input"))
            && let Some(rtl) = el.value_rtl
        {
            return Some(rtl);
        }
        if dom.is_html_element(element, "input") {
            return first_strong(el.attr("value").unwrap_or_default());
        }
    }
    let mut stack = if dom.is_html_element(element, "slot") {
        dom.assigned_nodes(element)
    } else {
        vec![]
    };
    if stack.is_empty() {
        stack.extend(dom.children(element));
    }
    stack.reverse();
    while let Some(id) = stack.pop() {
        if let Some(text) = dom.node(id).as_text() {
            if let Some(dir) = first_strong(text) {
                return Some(dir);
            }
        } else if let Some(el) = dom.element(id) {
            if el.is_html()
                && (matches!(&*el.name.local, "script" | "style" | "textarea" | "bdi")
                    || explicit(dom, id).is_some())
            {
                continue;
            }
            if dom.is_html_element(id, "slot")
                && let Some(host) = dom.shadow_host(dom.root_of(id))
            {
                return Some(is_rtl(dom, host));
            }
            let start = stack.len();
            stack.extend(dom.children(id));
            stack[start..].reverse();
        }
    }
    None
}

pub fn is_rtl(dom: &Dom, node: NodeId) -> bool {
    let mut at = Some(node);
    while let Some(id) = at {
        match explicit(dom, id) {
            Some("ltr") => return false,
            Some("rtl") => return true,
            Some("auto") => return automatic(dom, id).unwrap_or(false),
            _ if dom.is_html_element(id, "input")
                && dom
                    .attr(id, "type")
                    .is_some_and(|s| s.eq_ignore_ascii_case("tel")) =>
            {
                return false;
            }
            _ => at = inherited_from(dom, id),
        }
    }
    false
}

pub fn depends_on_text(dom: &Dom, node: NodeId) -> bool {
    explicit(dom, node) == Some("auto")
}
