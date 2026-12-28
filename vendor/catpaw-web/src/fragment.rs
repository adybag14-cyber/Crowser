//! Fragment navigation, as distinct from pushState changing a URL.
//! https://html.spec.whatwg.org/multipage/browsing-the-web.html#scroll-to-the-fragment
use crate::generated::ScrollLogicalPosition::{Nearest, Start};
use crate::page::Cx;
use crate::{element, events, layout, net};
use catpaw_dom::{Dom, NodeId};
use catpaw_js::EventTargetRef;

fn named(dom: &Dom, text: &str) -> Option<NodeId> {
    let mut named_anchor = None;
    for id in dom.descendants(dom.document()) {
        if let Some(el) = dom.element(id) {
            if el.attr("id") == Some(text) {
                return Some(id);
            }
            if named_anchor.is_none()
                && dom.is_html_element(id, "a")
                && el.attr("name") == Some(text)
            {
                named_anchor = Some(id);
            }
        }
    }
    named_anchor
}

enum Indicated {
    Top,
    Element(NodeId),
    None,
}

fn select(dom: &Dom, fragment: Option<&str>) -> Indicated {
    let Some(fragment) = fragment else {
        return Indicated::None;
    };
    let fragment = fragment
        .split_once(":~:")
        .map_or(fragment, |(anchor, _)| anchor);
    if fragment.is_empty() {
        return Indicated::Top;
    }
    if let Some(id) = named(dom, fragment) {
        return Indicated::Element(id);
    }
    let bytes = net::percent_decode(fragment.as_bytes());
    let decoded = String::from_utf8_lossy(&bytes);
    if decoded != fragment
        && let Some(id) = named(dom, &decoded)
    {
        return Indicated::Element(id);
    }
    if decoded.eq_ignore_ascii_case("top") {
        Indicated::Top
    } else {
        Indicated::None
    }
}

// Snapshot first. beforematch can remove a node or navigate again.
fn reveal(cx: &mut Cx<'_>, target: NodeId) {
    let ancestors = {
        let dom = cx.dom();
        let mut path = Vec::new();
        let mut child = target;
        for ancestor in dom.ancestors(target) {
            if dom
                .attr(ancestor, "hidden")
                .is_some_and(|v| v.eq_ignore_ascii_case("until-found"))
            {
                path.push((ancestor, true));
            }
            if dom.is_html_element(ancestor, "details")
                && dom.attr(ancestor, "open").is_none()
                && dom
                    .child_elements(ancestor)
                    .find(|n| dom.is_html_element(*n, "summary"))
                    != Some(child)
            {
                path.push((ancestor, false));
            }
            child = ancestor;
        }
        path
    };
    for (node, hidden) in ancestors {
        if !cx.dom().contains(node) || !cx.dom().is_connected(node) {
            break;
        }
        if hidden {
            if !cx
                .dom()
                .attr(node, "hidden")
                .is_some_and(|v| v.eq_ignore_ascii_case("until-found"))
            {
                break;
            }
            events::fire(cx, EventTargetRef::Node(node), "beforematch", true, false);
            if !cx.dom().contains(node)
                || !cx.dom().is_connected(node)
                || !cx
                    .dom()
                    .attr(node, "hidden")
                    .is_some_and(|v| v.eq_ignore_ascii_case("until-found"))
            {
                break;
            }
            element::remove_attr(cx, node, "hidden");
        } else if cx.dom().attr(node, "open").is_none() {
            let _ = element::set_attr(cx, node, "open", String::new());
        }
    }
}

pub(crate) fn navigate(cx: &mut Cx<'_>, scroll: bool) {
    let selected = select(&cx.dom(), cx.page.url.borrow().fragment());
    let target = if let Indicated::Element(id) = selected {
        Some(id)
    } else {
        None
    };
    cx.dom_mut().set_fragment_target(target);
    if !scroll {
        return;
    }
    match selected {
        Indicated::Top => layout::restore_viewport(cx, (0., 0.)),
        Indicated::Element(id) => {
            reveal(cx, id);
            if !cx.dom().contains(id)
                || !cx.dom().is_connected(id)
                || !cx.dom().is_fragment_target(id)
            {
                return;
            }
            layout::scroll_into_view(cx, id, Start, Nearest);
            let focus = element::is_focusable(&cx.dom(), id).then_some(id);
            element::move_focus(cx, focus);
        }
        Indicated::None => {}
    }
}
