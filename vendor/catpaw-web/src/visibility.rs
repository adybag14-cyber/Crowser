//! Visibility of an intersection, after the effects of enclosing boxes and
//! overlapping painted content have been taken into account.
use crate::{PageState, layout};
use catpaw_dom::{Dom, NodeId};
use catpaw_layout::{BoxId, LayoutTree, Rect};

fn intersects(a: Rect, b: Rect) -> bool {
    a.width > 0.
        && a.height > 0.
        && b.width > 0.
        && b.height > 0.
        && a.x < b.right()
        && b.x < a.right()
        && a.y < b.bottom()
        && b.y < a.bottom()
}

fn viewport(page: &PageState, tree: &LayoutTree, id: BoxId, rect: Rect) -> Rect {
    let rect = tree.visual_rect(id, rect);
    if tree.fixed_ancestor(id).is_none() {
        let (x, y) = layout::window_scroll(page);
        rect.translate(-x, -y)
    } else {
        rect
    }
}

fn local_visibility(
    page: &PageState,
    tree: &LayoutTree,
    dom: &Dom,
    target: NodeId,
    region: Rect,
) -> bool {
    let Some(owner) = tree
        .box_of(target)
        .or_else(|| tree.inline_container(target))
    else {
        return false;
    };
    if !tree.check_visibility(dom, target, true, true) {
        return false;
    }
    let mut cursor = Some(owner);
    while let Some(id) = cursor {
        let style = &tree.get(id).style;
        if style.clone_opacity() != 1. || !style.get_effects().filter.0.is_empty() {
            return false;
        }
        if let Some(p) = tree.local_projection(id) {
            let Some(m) = p.affine() else { return false };
            if m.m12.abs() > 1e-5
                || m.m21.abs() > 1e-5
                || m.m11 < 1.
                || (m.m11 - m.m22).abs() > 1e-5
            {
                return false;
            }
        }
        cursor = tree.layout_parent(id);
    }
    let Some(root) = tree.root() else {
        return false;
    };
    let mut pending = vec![root];
    let mut found = false;
    while let Some(id) = pending.pop() {
        let b = tree.get(id);
        if b.style.clone_opacity() == 0. {
            continue;
        }
        if id == owner {
            found = true;
            continue;
        }
        if b.node.is_some_and(|n| dom.shadow_contains(target, n)) {
            continue;
        }
        if found
            && let Some(node) = b.node
            && !dom.shadow_contains(node, target)
            && tree.check_visibility(dom, node, true, true)
        {
            if let Some(ink) = tree.painted_bounds(id)
                && intersects(region, viewport(page, tree, id, ink))
            {
                return false;
            }
        }
        pending.extend(tree.paint_order(id).into_iter().rev());
    }
    found
}

pub(crate) fn visible(page: &PageState, target: NodeId, region: Rect) -> bool {
    if !layout::with_layout(page, |tree, dom| {
        local_visibility(page, tree, dom, target, region)
    }) {
        return false;
    }
    let (Some(frame), Some(parent)) = (page.frames.id(), page.frames.parent()) else {
        return true;
    };
    let Some(parent) = page.frames.tree().borrow().active_document(parent) else {
        return false;
    };
    let Some(element) = parent.frames.element_of(frame) else {
        return false;
    };
    let outer = layout::with_layout(&parent, |tree, _| {
        let id = tree.box_of(element)?;
        let content = tree.content_box(id);
        let rect = viewport(&parent, tree, id, region.translate(content.x, content.y));
        let viewport = tree.viewport();
        intersects(rect, Rect::new(0., 0., viewport.width, viewport.height)).then_some(rect)
    });
    outer.is_some_and(|rect| visible(&parent, element, rect))
}
