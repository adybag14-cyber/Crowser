//! Pending focus requests are ordered by connection time, not tree order.
//! Eligibility is evaluated at the rendering opportunity, after scripts
//! can change disabled state, styles, or the candidate's owner document.

use crate::page::{Cx, PageState};
use crate::{element, event_loop, layout, stylesheets};
use catpaw_dom::NodeId;
use indexmap::IndexSet;

#[derive(Debug, Default)]
pub(crate) struct Candidates {
    order: IndexSet<NodeId>,
    processed: bool,
}

pub(crate) fn connected(page: &PageState, id: NodeId) {
    if page.config.sandbox_scripts {
        return;
    }
    let dom = page.dom.borrow();
    if !dom.contains(id) || !dom.is_connected(id) || dom.owner_document(id) != dom.document() {
        return;
    }
    // Dialog and popover opening have their own focusing algorithms.
    if dom
        .ancestors(id)
        .any(|p| dom.is_html_element(p, "dialog") || dom.attr(p, "popover").is_some())
    {
        return;
    }
    let mut pending = page.autofocus.borrow_mut();
    if pending.processed {
        return;
    }
    pending.order.shift_remove(&id);
    pending.order.insert(id);
    event_loop::request_frame(page);
}

fn occupied(page: &PageState) -> bool {
    page.document_state.borrow().focused.is_some() || page.dom.borrow().has_fragment_target()
}

fn eligible(page: &PageState, id: NodeId) -> bool {
    let dom = page.dom.borrow();
    if !dom.contains(id) || !element::is_focusable(&dom, id) {
        return false;
    }
    if dom.is_html_element(id, "area") {
        // Area elements have no principal CSS box. Their focusable area
        // belongs to a rendered image using the enclosing map.
        let Some(name) = dom
            .ancestors(id)
            .find(|&n| dom.is_html_element(n, "map"))
            .and_then(|n| dom.attr(n, "name"))
        else {
            return false;
        };
        return !name.is_empty()
            && dom.descendants(dom.document()).any(|n| {
                dom.is_html_element(n, "img")
                    && dom.attr(n, "usemap").and_then(|s| s.strip_prefix('#')) == Some(name)
                    && !layout::hidden_ancestor(page, n)
                    && !stylesheets::with_styles(page, |engine, tree| {
                        engine.is_display_none(tree, n) || engine.is_visibility_hidden(n)
                    })
            });
    }
    drop(dom);
    !layout::hidden_ancestor(page, id)
        && !stylesheets::with_styles(page, |engine, dom| {
            engine.is_display_none(dom, id) || engine.is_visibility_hidden(id)
        })
}

pub(crate) fn flush(cx: &mut Cx<'_>) {
    let page = cx.page;
    if page.frames.removing_embedding() || page.autofocus.borrow().order.is_empty() {
        return;
    }
    if stylesheets::blocking_sheets_pending(page) {
        event_loop::request_frame(page);
        return;
    }
    let outer = if let (Some(me), Some(parent)) = (page.frames.id(), page.frames.parent()) {
        let tree = page.frames.tree();
        let tree = tree.borrow();
        let Some(parent) = tree.active_document(parent) else {
            return;
        };
        if !tree.may_read(&parent, me) || occupied(&parent) || parent.autofocus.borrow().processed {
            page.autofocus.borrow_mut().order.clear();
            return;
        }
        let Some(frame) = parent.frames.element_of(me) else {
            return;
        };
        Some((parent, frame))
    } else {
        None
    };
    if occupied(page) {
        let mut state = page.autofocus.borrow_mut();
        state.order.clear();
        state.processed = true;
        return;
    }
    let candidates = std::mem::take(&mut page.autofocus.borrow_mut().order);
    for id in candidates {
        if !eligible(page, id) {
            continue;
        }
        {
            let mut state = page.autofocus.borrow_mut();
            state.order.clear();
            state.processed = true;
        }
        if let Some((parent, frame)) = outer {
            parent.autofocus.borrow_mut().processed = true;
            parent.autofocus.borrow_mut().order.clear();
            event_loop::queue_task(&parent, "autofocus child", move |cx| {
                if !occupied(cx.page) && cx.dom().contains(frame) && cx.dom().is_connected(frame) {
                    element::move_focus(cx, Some(frame));
                }
            });
        }
        element::move_focus(cx, Some(id));
        if page.document_state.borrow().focused == Some(id)
            && cx.dom().contains(id)
            && cx.dom().is_connected(id)
        {
            layout::scroll_for_focus(cx, id);
        }
        break;
    }
}
