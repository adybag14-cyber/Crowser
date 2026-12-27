//! Resolve CSS anchor references against laid-out boxes. Keep the
//! document's computed style intact, replacing only the used values on
//! the layout box of the positioned element.
//! https://drafts.csswg.org/css-anchor-position-1/

use crate::{Arc, BoxId, Dom, LayoutTree, NodeId, Positioning, Rect};
use std::collections::HashMap;
use style::Atom;
use style::logical_geometry::WritingMode;
use style::values::DashedIdent;
use style::values::computed::{Inset, Length, LengthPercentage, Margin, MaxSize, Size};
use style::values::generics::NonNegative;
use style::values::generics::length::{AnchorSizeKeyword as Dimension, GenericAnchorSizeFunction};
use style::values::generics::position::{AnchorSideKeyword as Side, GenericAnchorSide};
use style::values::specified::position::{
    PositionAnchorKeyword, PositionAreaAxis, PositionAreaTrack,
};

type Names = HashMap<Atom, Vec<(usize, BoxId)>>;

struct Resolver<'a> {
    tree: &'a LayoutTree,
    dom: &'a Dom,
    id: BoxId,
    node: NodeId,
    index: usize,
    names: &'a Names,
    containing: Rect,
    mode: WritingMode,
    own: WritingMode,
}

fn px(n: f32) -> LengthPercentage {
    LengthPercentage::new_length(Length::new(n))
}

fn reverse(mode: WritingMode, x: bool) -> bool {
    if x == mode.is_vertical() {
        mode.is_vertical_rl()
    } else {
        !mode.is_bidi_ltr()
    }
}

impl Resolver<'_> {
    fn scope(&self, node: NodeId, name: &DashedIdent) -> Option<NodeId> {
        std::iter::once(node)
            .chain(self.dom.ancestors(node))
            .find(|&n| {
                self.tree.box_of(n).is_some_and(|i| {
                    self.tree
                        .get(i)
                        .style
                        .get_box()
                        .anchor_scope
                        .value
                        .includes_name(name)
                })
            })
    }

    fn default_name(&self) -> Option<&DashedIdent> {
        let mut node = Some(self.node);
        while let Some(n) = node {
            if let Some(id) = self.tree.box_of(n) {
                match &self.tree.get(id).style.get_position().position_anchor.value {
                    PositionAnchorKeyword::Ident(name) => return Some(name),
                    PositionAnchorKeyword::Normal => {}
                    _ => return None,
                }
            }
            node = self.dom.parent_element(n);
        }
        None
    }

    fn target(&self, explicit: Option<&DashedIdent>) -> Option<Rect> {
        let name = explicit
            .filter(|n| !n.is_empty())
            .or_else(|| self.default_name())?;
        let candidates = self.names.get(&name.0)?;
        let scope = self.scope(self.node, name);
        for &(index, id) in candidates.iter().rev() {
            let b = self.tree.get(id);
            let Some(node) = b.node else { continue };
            if id == self.id
                || self.dom.root_of(node) != self.dom.root_of(self.node)
                || self.scope(node, name) != scope
                || self.dom.ancestors(node).any(|a| a == self.node)
            {
                continue;
            }
            // An out-of-flow subtree cannot supply a reference to itself
            // or to an earlier positioned sibling.
            let mut at = Some(id);
            let mut allowed = true;
            while let Some(a) = at {
                let ancestor = self.tree.get(a);
                if a == self.id
                    || (index >= self.index
                        && matches!(
                            ancestor.positioning,
                            Positioning::Absolute | Positioning::Fixed
                        ))
                {
                    allowed = false;
                    break;
                }
                at = ancestor.parent;
            }
            if !allowed {
                continue;
            }
            let mut r = self.tree.visual_rect(id, self.tree.border_box(id));
            let (sx, sy) = self.tree.window_scroll;
            let fixed = self.tree.fixed_ancestor(self.id).is_some();
            if fixed != self.tree.fixed_ancestor(id).is_some() {
                r = if fixed {
                    r.translate(-sx, -sy)
                } else {
                    r.translate(sx, sy)
                };
            }
            return Some(r.translate(-self.containing.x, -self.containing.y));
        }
        None
    }

    fn dimension<T>(&self, func: &GenericAnchorSizeFunction<T>, x: bool) -> Option<f32> {
        let r = self.target(Some(&func.target_element.value))?;
        let horizontal = match func.size {
            Dimension::Width => true,
            Dimension::Height => false,
            Dimension::None => x,
            Dimension::Inline => !self.mode.is_vertical(),
            Dimension::Block => self.mode.is_vertical(),
            Dimension::SelfInline => !self.own.is_vertical(),
            Dimension::SelfBlock => self.own.is_vertical(),
        };
        Some(if horizontal { r.width } else { r.height })
    }

    fn inset(&self, value: &Inset, x: bool, end: bool) -> Option<Inset> {
        let (target, degree, fallback) = match value {
            Inset::AnchorFunction(f) => {
                let fraction = match f.side {
                    GenericAnchorSide::Percentage(p) => {
                        Some(if reverse(self.mode, x) { 1. - p.0 } else { p.0 })
                    }
                    GenericAnchorSide::Keyword(k) => match k {
                        Side::Left if x => Some(0.),
                        Side::Top if !x => Some(0.),
                        Side::Right if x => Some(1.),
                        Side::Bottom if !x => Some(1.),
                        Side::Center => Some(0.5),
                        Side::Inside => Some(if end { 1. } else { 0. }),
                        Side::Outside => Some(if end { 0. } else { 1. }),
                        Side::Start | Side::End => {
                            Some(if reverse(self.mode, x) == (k == Side::Start) {
                                1.
                            } else {
                                0.
                            })
                        }
                        Side::SelfStart | Side::SelfEnd => {
                            Some(if reverse(self.own, x) == (k == Side::SelfStart) {
                                1.
                            } else {
                                0.
                            })
                        }
                        _ => None,
                    },
                };
                (
                    self.target(Some(&f.target_element.value)),
                    fraction,
                    &f.fallback,
                )
            }
            Inset::AnchorSizeFunction(f) => {
                return Some(
                    self.dimension(f, x)
                        .map(|n| Inset::LengthPercentage(px(n)))
                        .or_else(|| f.fallback.as_ref().cloned())
                        .unwrap_or(Inset::Auto),
                );
            }
            _ => return None,
        };
        Some(if let (Some(r), Some(p)) = (target, degree) {
            let (point, extent) = if x {
                (r.x + r.width * p, self.containing.width)
            } else {
                (r.y + r.height * p, self.containing.height)
            };
            Inset::LengthPercentage(px(if end { extent - point } else { point }))
        } else {
            fallback.as_ref().cloned().unwrap_or(Inset::Auto)
        })
    }

    fn size(&self, value: &Size, x: bool) -> Option<Size> {
        let Size::AnchorSizeFunction(f) = value else {
            return None;
        };
        Some(
            self.dimension(f, x)
                .map(|n| Size::LengthPercentage(NonNegative(px(n))))
                .or_else(|| f.fallback.as_ref().cloned())
                .unwrap_or(Size::Auto),
        )
    }

    fn maximum(&self, value: &MaxSize, x: bool) -> Option<MaxSize> {
        let MaxSize::AnchorSizeFunction(f) = value else {
            return None;
        };
        Some(
            self.dimension(f, x)
                .map(|n| MaxSize::LengthPercentage(NonNegative(px(n))))
                .or_else(|| f.fallback.as_ref().cloned())
                .unwrap_or(MaxSize::None),
        )
    }

    fn margin(&self, value: &Margin, x: bool) -> Option<Margin> {
        let Margin::AnchorSizeFunction(f) = value else {
            return None;
        };
        Some(
            self.dimension(f, x)
                .map(|n| Margin::LengthPercentage(px(n)))
                .or_else(|| f.fallback.as_ref().cloned())
                .unwrap_or(Margin::LengthPercentage(px(0.))),
        )
    }

    fn resolve(&self) -> Option<Arc<crate::ComputedValues>> {
        let b = self.tree.get(self.id);
        let s = &b.style;
        let p = s.get_position();
        let m = s.get_margin();
        let mut resolved = s.clone();
        let mut changed = false;
        macro_rules! apply {
            ($group:ident,$setter:ident,$value:expr) => {
                if let Some(v) = $value {
                    Arc::make_mut(&mut resolved).$group().$setter(v);
                    changed = true;
                }
            };
        }
        apply!(mutate_position, set_left, self.inset(&p.left, true, false));
        apply!(mutate_position, set_right, self.inset(&p.right, true, true));
        apply!(mutate_position, set_top, self.inset(&p.top, false, false));
        apply!(
            mutate_position,
            set_bottom,
            self.inset(&p.bottom, false, true)
        );
        apply!(mutate_position, set_width, self.size(&p.width, true));
        apply!(mutate_position, set_height, self.size(&p.height, false));
        apply!(
            mutate_position,
            set_min_width,
            self.size(&p.min_width, true)
        );
        apply!(
            mutate_position,
            set_min_height,
            self.size(&p.min_height, false)
        );
        apply!(
            mutate_position,
            set_max_width,
            self.maximum(&p.max_width, true)
        );
        apply!(
            mutate_position,
            set_max_height,
            self.maximum(&p.max_height, false)
        );
        apply!(
            mutate_margin,
            set_margin_left,
            self.margin(&m.margin_left, true)
        );
        apply!(
            mutate_margin,
            set_margin_right,
            self.margin(&m.margin_right, true)
        );
        apply!(
            mutate_margin,
            set_margin_top,
            self.margin(&m.margin_top, false)
        );
        apply!(
            mutate_margin,
            set_margin_bottom,
            self.margin(&m.margin_bottom, false)
        );
        if !p.position_area.is_none()
            && let Some(r) = self.target(None)
        {
            use style::values::specified::position::PositionArea;
            let place =
                |track: Option<PositionAreaTrack>, start: f32, end: f32, extent: f32, size: f32| {
                    use PositionAreaTrack::*;
                    match track.unwrap_or(Center) {
                        Start => (start - size, start),
                        End => (end, extent - end),
                        Center => ((start + end - size) / 2., end - start),
                        SpanStart => (end - size, end),
                        SpanEnd => (start, extent - start),
                        SpanAll => ((extent - size) / 2., extent),
                    }
                };
            let locations = |area: PositionArea| {
                let area = area.to_physical(self.mode, self.own);
                let (h, v) = if area.first.axis() == PositionAreaAxis::Vertical
                    || area.second.axis() == PositionAreaAxis::Horizontal
                {
                    (area.second, area.first)
                } else {
                    (area.first, area.second)
                };
                let width = b.layout.size.width + b.layout.margin.left + b.layout.margin.right;
                let height = b.layout.size.height + b.layout.margin.top + b.layout.margin.bottom;
                let (x, _) = place(h.track(), r.x, r.right(), self.containing.width, width);
                let (y, _) = place(v.track(), r.y, r.bottom(), self.containing.height, height);
                (x, y)
            };
            let best = locations(p.position_area);
            if p.left.is_auto() && p.right.is_auto() {
                Arc::make_mut(&mut resolved)
                    .mutate_position()
                    .set_left(Inset::LengthPercentage(px(best.0)));
                changed = true;
            }
            if p.top.is_auto() && p.bottom.is_auto() {
                Arc::make_mut(&mut resolved)
                    .mutate_position()
                    .set_top(Inset::LengthPercentage(px(best.1)));
                changed = true;
            }
        }
        changed.then_some(resolved)
    }
}

impl LayoutTree {
    /// Resolve against physical coordinates once in-flow layout has settled.
    /// Never modify Stylo's shared declaration or a different element's style.
    pub(crate) fn resolve_position_anchors(
        &mut self,
        dom: &Dom,
        styles: &catpaw_style::StyleEngine,
    ) {
        let Some(root) = self.root() else { return };
        let mut names = Names::new();
        let mut positioned = Vec::new();
        for (index, node) in dom.shadow_including_tree(dom.document()).enumerate() {
            let Some(id) = self.box_of(node) else {
                continue;
            };
            let b = self.get(id);
            for name in b.style.get_box().anchor_name.value.0.iter() {
                names.entry(name.0.clone()).or_default().push((index, id));
            }
            if matches!(b.positioning, Positioning::Absolute | Positioning::Fixed) {
                positioned.push((index, id, node));
            }
        }
        let mut changed = false;
        for (index, id, node) in positioned {
            let parent = self.layout_parent(id);
            let (containing, size, border, pb) = if let Some(parent) = parent {
                let layout = &self.get(parent).layout;
                let mut r = self.padding_box(parent);
                if let Some(scroll) = self
                    .get(parent)
                    .node
                    .and_then(|n| self.scroll_offsets.get(&n))
                {
                    r = r.translate(-scroll.0, -scroll.1);
                }
                (
                    r,
                    layout.size,
                    layout.border,
                    layout.border + layout.padding,
                )
            } else {
                let size = taffy::Size {
                    width: self.viewport.width,
                    height: self.viewport.height,
                };
                (
                    Rect::new(0., 0., size.width, size.height),
                    size,
                    taffy::Rect::zero(),
                    taffy::Rect::zero(),
                )
            };
            if !has_references(&self.boxes[id]) {
                continue;
            }
            use style::values::specified::position::PositionTryOrder as Order;
            let mode = self.get(parent.unwrap_or(root)).style.writing_mode;
            let previous = self.boxes[id].layout;
            let original = self.boxes[id].style.clone();
            let pos = original.get_position();
            let order = pos.position_try_order;
            let alternatives = &pos.position_try_fallbacks.value.0;
            // Resolve every candidate against the same snapshot of anchor
            // boxes. Reflow before testing fit since a fallback can change
            // the box's size, margins and even its default anchor.
            let layout = |tree: &mut LayoutTree, candidate: &Arc<crate::ComputedValues>| {
                tree.boxes[id].layout = previous;
                for pass in 0..2 {
                    tree.boxes[id].style = candidate.clone();
                    let resolver = Resolver {
                        tree,
                        dom,
                        id,
                        node,
                        index,
                        names: &names,
                        containing,
                        mode,
                        own: candidate.writing_mode,
                    };
                    let resolved = resolver.resolve().unwrap_or_else(|| candidate.clone());
                    let pos = resolved.get_position();
                    let static_x = pos.left.is_auto() && pos.right.is_auto();
                    let static_y = pos.top.is_auto() && pos.bottom.is_auto();
                    let area = !pos.position_area.is_none();
                    let old = tree.boxes[id].layout.size;
                    tree.boxes[id].style = resolved;
                    tree.boxes[id].cache.clear();
                    tree.layout_absolute_child(id, size, border, pb);
                    if static_x {
                        tree.boxes[id].layout.location.x = previous.location.x;
                    }
                    if static_y {
                        tree.boxes[id].layout.location.y = previous.location.y;
                    }
                    if pass > 0 || !area || tree.boxes[id].layout.size == old {
                        break;
                    }
                }
            };
            let mut winner = original.clone();
            let mut best = None;
            let mut last = original.clone();
            for candidate in std::iter::once(original.clone()).chain(
                alternatives
                    .iter()
                    .filter_map(|item| styles.position_try_style(dom, node, &original, item)),
            ) {
                layout(self, &candidate);
                if alternatives.is_empty() {
                    break;
                }
                last = candidate.clone();
                let b = &self.boxes[id];
                let rect = b.layout;
                let margin = rect.margin;
                let x = rect.location.x - border.left - margin.left;
                let y = rect.location.y - border.top - margin.top;
                let w = rect.size.width + margin.left + margin.right;
                let h = rect.size.height + margin.top + margin.bottom;
                let p = b.style.get_position();
                let inset = |v: &Inset, base: f32| match v {
                    Inset::LengthPercentage(n) => n.resolve(Length::new(base)).px(),
                    _ => 0.,
                };
                let width = containing.width
                    - inset(&p.left, containing.width)
                    - inset(&p.right, containing.width);
                let height = containing.height
                    - inset(&p.top, containing.height)
                    - inset(&p.bottom, containing.height);
                if x < -0.001
                    || y < -0.001
                    || x + w > containing.width + 0.001
                    || y + h > containing.height + 0.001
                    || w > width + 0.001
                    || h > height + 0.001
                {
                    continue;
                }
                let score = match order {
                    Order::Normal => 0.,
                    Order::MostWidth => width,
                    Order::MostHeight => height,
                    Order::MostInlineSize => {
                        if mode.is_vertical() {
                            height
                        } else {
                            width
                        }
                    }
                    Order::MostBlockSize => {
                        if mode.is_vertical() {
                            width
                        } else {
                            height
                        }
                    }
                };
                if best.is_none_or(|prior| score > prior) {
                    best = Some(score);
                    winner = candidate;
                }
                if order == Order::Normal {
                    break;
                }
            }
            if !Arc::ptr_eq(&winner, &last) {
                layout(self, &winner);
            }
            let named = !self.boxes[id]
                .style
                .get_box()
                .anchor_name
                .value
                .0
                .is_empty();
            changed = true;
            if named {
                crate::query::place(self);
                changed = false;
            }
        }
        if changed {
            crate::query::place(self);
        }
    }
}
pub(super) fn has_references(b: &crate::LayoutBox) -> bool {
    if !matches!(b.positioning, Positioning::Absolute | Positioning::Fixed) {
        return false;
    }
    let p = b.style.get_position();
    let m = b.style.get_margin();
    !p.position_area.is_none()
        || !p.position_try_fallbacks.value.0.is_empty()
        || [&p.left, &p.right, &p.top, &p.bottom]
            .iter()
            .any(|v| matches!(v, Inset::AnchorFunction(_) | Inset::AnchorSizeFunction(_)))
        || [&p.width, &p.height, &p.min_width, &p.min_height]
            .iter()
            .any(|v| matches!(v, Size::AnchorSizeFunction(_)))
        || [&p.max_width, &p.max_height]
            .iter()
            .any(|v| matches!(v, MaxSize::AnchorSizeFunction(_)))
        || [
            &m.margin_top,
            &m.margin_bottom,
            &m.margin_left,
            &m.margin_right,
        ]
        .iter()
        .any(|v| matches!(v, Margin::AnchorSizeFunction(_)))
}
