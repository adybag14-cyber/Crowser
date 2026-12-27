//! Scroll anchoring across changes to the layout tree.
//! https://drafts.csswg.org/css-scroll-anchoring-1/
use crate::{Arc, BoxId, ComputedValues, LayoutTree, NodeId, Positioning, Rect};
use catpaw_dom::Dom;
use style::computed_values::position::T as Position;
use style::values::computed::OverflowAnchor;

/// Stored only during one reflow. Box IDs cannot be used across trees.
pub struct ScrollAnchor {
    target: NodeId,
    text: Option<NodeId>,
    offset: f32,
    vertical: bool,
    path: Vec<(NodeId, Arc<ComputedValues>)>,
}

fn excluded(style: &ComputedValues) -> bool {
    style.get_box().overflow_anchor == OverflowAnchor::None
        || matches!(style.get_box().position, Position::Fixed | Position::Sticky)
}

// A change to the computed value can suppress anchoring even when the
// used value happens to remain the same. Do not compare used sizes.
fn suppresses(old: &ComputedValues, new: &ComputedValues) -> bool {
    macro_rules! changed {
        ($($property:ident),*) => {$(old.$property()!=new.$property())||*}
    }
    changed!(
        clone_position,
        clone_top,
        clone_right,
        clone_bottom,
        clone_left,
        clone_width,
        clone_min_width,
        clone_max_width,
        clone_height,
        clone_min_height,
        clone_max_height,
        clone_margin_top,
        clone_margin_right,
        clone_margin_bottom,
        clone_margin_left,
        clone_padding_top,
        clone_padding_right,
        clone_padding_bottom,
        clone_padding_left,
        clone_transform,
        clone_rotate,
        clone_scale,
        clone_translate
    )
}

impl LayoutTree {
    fn anchor_bounds(&self, id: BoxId) -> Rect {
        let mut rect = self.border_box(id);
        let b = self.get(id);
        let (clip_x, clip_y) = self.clip_axes(id);
        let overflow = b.layout.scrollable_overflow_rect;
        if !clip_x {
            rect.width = rect.width.max(overflow.right + b.layout.border.left);
        }
        if !clip_y {
            rect.height = rect.height.max(overflow.bottom + b.layout.border.top);
        }
        self.visual_rect(id, rect)
    }

    // Examine a partially visible container's children before selecting
    // that container. Use an explicit stack for deeply nested documents.
    fn anchor_candidate(
        &self,
        container: BoxId,
        view: Rect,
        focused: Option<NodeId>,
    ) -> Option<BoxId> {
        if let Some(id) = focused.and_then(|node| self.box_of(node))
            && id != container
        {
            let rect = self.anchor_bounds(id);
            if rect.bottom() > view.y
                && rect.y < view.bottom()
                && rect.right() > view.x
                && rect.x < view.right()
            {
                let mut at = Some(id);
                while let Some(ancestor) = at {
                    if ancestor == container {
                        return Some(id);
                    }
                    if excluded(&self.get(ancestor).style) || self.is_scroll_container(ancestor) {
                        break;
                    }
                    at = self.layout_parent(ancestor);
                }
            }
        }
        let mut work: Vec<_> = self
            .children(container)
            .iter()
            .rev()
            .map(|id| (*id, false))
            .collect();
        if self.root() == Some(container) {
            work.splice(
                0..0,
                self.viewport_positioned()
                    .iter()
                    .rev()
                    .map(|id| (*id, false)),
            );
        }
        while let Some((id, visited)) = work.pop() {
            if visited {
                return Some(id);
            }
            let b = self.get(id);
            if excluded(&b.style) || b.positioning == Positioning::Fixed {
                continue;
            }
            let r = self.anchor_bounds(id);
            if r.width <= 0.
                || r.height <= 0.
                || r.x >= view.right()
                || r.right() <= view.x
                || r.y >= view.bottom()
                || r.bottom() <= view.y
            {
                continue;
            }
            if let Some(node) = b.node
                && self.box_of(node) == Some(id)
            {
                if (r.x >= view.x
                    && r.y >= view.y
                    && r.right() <= view.right()
                    && r.bottom() <= view.bottom())
                    || self.is_scroll_container(id)
                {
                    return Some(id);
                }
                work.push((id, true));
            } else if self.inline_layout(id).is_some() {
                work.push((id, true));
            }
            work.extend(b.children.iter().rev().map(|child| (*child, false)));
        }
        None
    }

    fn eligible_inline(&self, dom: &Dom, node: NodeId, owner: BoxId) -> bool {
        dom.contains(node)
            && self.inline_container(node) == Some(owner)
            && !dom
                .ancestors(node)
                .take_while(|&parent| self.box_of(parent).is_none())
                .any(|parent| {
                    self.inline_style(parent)
                        .is_some_and(|style| excluded(style))
                })
    }

    // A tall paragraph's box can stay still while a text run moves as
    // earlier text rewraps. Track the first visible run by its DOM node.
    fn text_anchor(&self, dom: &Dom, owner: BoxId, view: Rect) -> Option<(NodeId, Rect)> {
        let layout = self.inline_layout(owner)?;
        for line in layout.lines() {
            for item in line.items() {
                let parley::PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let node = Self::node_of_brush(run.style().brush);
                if !self.eligible_inline(dom, node, owner) {
                    continue;
                }
                let rect = self.visual_rect(owner, self.run_rect(dom, owner, line.metrics(), &run));
                if rect.width > 0.
                    && rect.height > 0.
                    && rect.right() > view.x
                    && rect.x < view.right()
                    && rect.bottom() > view.y
                    && rect.y < view.bottom()
                {
                    return Some((node, self.bounding_rect(dom, node)?));
                }
            }
        }
        None
    }

    pub fn scroll_anchor(
        &self,
        dom: &Dom,
        container: BoxId,
        port: Rect,
        focused: Option<NodeId>,
    ) -> Option<ScrollAnchor> {
        let style = &self.get(container).style;
        if style.get_box().overflow_anchor == OverflowAnchor::None {
            return None;
        }
        let (view, vertical, _, _) = self.scroll_region(container, port);
        let id = self.anchor_candidate(container, view, focused)?;
        let bounds = self.anchor_bounds(id);
        let element = self
            .get(id)
            .node
            .filter(|&node| self.box_of(node) == Some(id));
        let text = if element.is_none()
            || bounds.x < view.x
            || bounds.y < view.y
            || bounds.right() > view.right()
            || bounds.bottom() > view.bottom()
        {
            self.text_anchor(dom, id, view)
        } else {
            None
        };
        let target = element.or_else(|| text.map(|t| t.0))?;
        let rect = text.map_or(bounds, |t| t.1);
        let offset = if vertical {
            rect.x - port.x
        } else {
            rect.y - port.y
        };
        let mut path = Vec::new();
        let mut at = id;
        loop {
            let b = self.get(at);
            if let Some(node) = b.node
                && self.box_of(node) == Some(at)
            {
                path.push((node, b.style.clone()));
            }
            if at == container {
                break;
            }
            at = b.parent.or_else(|| {
                (Some(container) == self.root() && Some(at) != self.root()).then_some(container)
            })?;
        }
        Some(ScrollAnchor {
            target,
            text: text.map(|t| t.0),
            offset,
            vertical,
            path,
        })
    }

    /// Preserve the position of a surviving anchor on the block axis.
    pub fn anchor_delta(
        &self,
        dom: &Dom,
        container: BoxId,
        port: Rect,
        anchor: &ScrollAnchor,
    ) -> (f32, f32) {
        let Some(id) = self
            .box_of(anchor.target)
            .or_else(|| self.inline_container(anchor.target))
        else {
            return (0., 0.);
        };
        let mut at = id;
        let mut path = anchor.path.iter();
        loop {
            let b = self.get(at);
            if let Some(node) = b.node
                && self.box_of(node) == Some(at)
            {
                let Some((old_node, old)) = path.next() else {
                    return (0., 0.);
                };
                if node != *old_node
                    || excluded(&b.style)
                    || (!Arc::ptr_eq(old, &b.style) && suppresses(old, &b.style))
                {
                    return (0., 0.);
                }
            }
            if at == container {
                break;
            }
            let Some(parent) = b.parent.or_else(|| {
                (Some(container) == self.root() && Some(at) != self.root()).then_some(container)
            }) else {
                return (0., 0.);
            };
            at = parent;
        }
        let rect = if let Some(node) = anchor.text {
            if !self.eligible_inline(dom, node, id) {
                return (0., 0.);
            }
            let Some(rect) = self.bounding_rect(dom, node) else {
                return (0., 0.);
            };
            rect
        } else {
            self.anchor_bounds(id)
        };
        if anchor.vertical {
            (rect.x - port.x - anchor.offset, 0.)
        } else {
            (0., rect.y - port.y - anchor.offset)
        }
    }
}
