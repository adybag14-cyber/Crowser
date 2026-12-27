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

/// A physical track of the position-area grid. The auto inset on one
/// side makes the opposite edge definite. With both or neither automatic,
/// self-alignment decides how to use the remaining space.
#[derive(Clone, Copy)]
struct Track {
    start: f32,
    end: f32,
    center: f32,
    kind: PositionAreaTrack,
}
impl Track {
    fn new(kind: Option<PositionAreaTrack>, start: f32, end: f32, extent: f32) -> Self {
        use PositionAreaTrack::*;
        let kind = kind.unwrap_or(Center);
        let (a, b) = match kind {
            Start => (0., start),
            End => (end, extent),
            Center => (start, end),
            SpanStart => (0., end),
            SpanEnd => (start, extent),
            SpanAll => (0., extent),
        };
        Self {
            start: a,
            end: b.max(a),
            center: (start + end) / 2.,
            kind,
        }
    }
    fn size(self) -> f32 {
        self.end - self.start
    }
    fn offset(
        self,
        before: &Inset,
        after: &Inset,
        align: style::values::specified::align::AlignFlags,
        size: f32,
        reverse: bool,
    ) -> (f32, [f32; 2]) {
        use PositionAreaTrack::*;
        use style::values::specified::align::AlignFlags as A;
        let resolve = |value: &Inset| match value {
            Inset::LengthPercentage(lp) => lp.resolve(Length::new(self.size())).px(),
            _ => 0.,
        };
        let a = resolve(before);
        let b = resolve(after);
        let low = self.start + a;
        let high = self.end - b - size;
        let coord = match (before.is_auto(), after.is_auto()) {
            (true, false) => high,
            (false, true) => low,
            _ => {
                let start = if reverse { high } else { low };
                let end = if reverse { low } else { high };
                match align.value() {
                    A::START | A::FLEX_START | A::SELF_START => start,
                    A::END | A::FLEX_END | A::SELF_END => end,
                    A::LEFT => low,
                    A::RIGHT => high,
                    A::CENTER => (low + high) / 2.,
                    A::ANCHOR_CENTER => self.center - size / 2.,
                    _ => match self.kind {
                        Start | SpanStart => high,
                        End | SpanEnd => low,
                        Center | SpanAll => self.center - size / 2.,
                    },
                }
            }
        };
        (coord, [a, b])
    }
}

#[derive(Clone, Copy)]
struct Area {
    horizontal: Track,
    vertical: Track,
}
impl Area {
    fn new(
        area: style::values::specified::position::PositionArea,
        anchor: Rect,
        cb: Rect,
        mode: WritingMode,
        own: WritingMode,
    ) -> Self {
        let area = area.to_physical(mode, own);
        let (h, v) = if area.first.axis() == PositionAreaAxis::Vertical
            || area.second.axis() == PositionAreaAxis::Horizontal
        {
            (area.second, area.first)
        } else {
            (area.first, area.second)
        };
        Self {
            horizontal: Track::new(h.track(), anchor.x, anchor.right(), cb.width),
            vertical: Track::new(v.track(), anchor.y, anchor.bottom(), cb.height),
        }
    }
}

/// Preserve successful placements by DOM identity across layout trees.
/// Keep the pre-resolution styles so ordinary anchor movement does not
/// invalidate a choice, but changes to the applicable rules do.
#[derive(Clone)]
pub(crate) struct Choice {
    parent: Option<NodeId>,
    slot: usize,
    base: Arc<crate::ComputedValues>,
    option: Arc<crate::ComputedValues>,
}

fn equivalent(a: &crate::ComputedValues, b: &crate::ComputedValues) -> bool {
    a.get_box().position == b.get_box().position
        && a.get_position() == b.get_position()
        && a.get_margin() == b.get_margin()
}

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
        self.target_box(explicit).map(|(_, r)| r)
    }

    fn target_box(&self, explicit: Option<&DashedIdent>) -> Option<(BoxId, Rect)> {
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
            return Some((id, r.translate(-self.containing.x, -self.containing.y)));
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
        changed.then_some(resolved)
    }
}

impl LayoutTree {
    /// Commit at the rendering opportunity, not during an intermediate
    /// synchronous style flush from script.
    pub fn record_position_options(&mut self) {
        self.remembered_positions
            .clone_from(&self.pending_positions);
    }

    /// An anchor clipped between the anchor's box and the positioned
    /// element's containing block cannot make its dependent box visible.
    fn visible_anchor(&self, anchor: BoxId, containing: Option<BoxId>, fixed: bool) -> bool {
        use style::computed_values::visibility::T as Visibility;
        if self.boxes[anchor].style.get_inherited_box().visibility != Visibility::Visible
            || self.anchor_hidden(anchor)
        {
            return false;
        }
        let r = self.visual_rect(anchor, self.border_box(anchor));
        let mut left = r.x;
        let mut right = r.right();
        let mut top = r.y;
        let mut bottom = r.bottom();
        let mut next = self.layout_parent(anchor);
        while let Some(parent) = next {
            if Some(parent) == containing {
                break;
            }
            if self.anchor_hidden(parent) {
                return false;
            }
            let (x, y) = self.clip_axes(parent);
            if x || y {
                let port = self.visual_rect(parent, self.padding_box(parent));
                if x {
                    left = left.max(port.x);
                    right = right.min(port.right());
                }
                if y {
                    top = top.max(port.y);
                    bottom = bottom.min(port.bottom());
                }
            }
            next = self.layout_parent(parent);
        }
        if fixed && self.fixed_ancestor(anchor).is_none() {
            let (x, y) = self.window_scroll;
            left = left.max(x);
            right = right.min(x + self.viewport.width);
            top = top.max(y);
            bottom = bottom.min(y + self.viewport.height);
        }
        right >= left && bottom >= top
    }

    pub fn anchor_hidden(&self, id: BoxId) -> bool {
        self.hidden_anchors.contains(&id)
    }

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
            let parent = self
                .layout_parent(id)
                .filter(|_| !self.oof_root.contains(&id));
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
                tree.area_insets.remove(&id);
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
                let reference = resolver.target_box(None);
                let area = reference
                    .filter(|_| !candidate.get_position().position_area.is_none())
                    .map(|(_, r)| {
                        Area::new(
                            candidate.get_position().position_area,
                            r,
                            containing,
                            mode,
                            candidate.writing_mode,
                        )
                    });
                // An explicit anchor() inset is relative to the selected
                // area, not to the unmodified containing block.
                let mut resolver = resolver;
                if let Some(a) = area {
                    resolver.containing = Rect::new(
                        containing.x + a.horizontal.start,
                        containing.y + a.vertical.start,
                        a.horizontal.size(),
                        a.vertical.size(),
                    );
                }
                let resolved = resolver.resolve().unwrap_or_else(|| candidate.clone());
                let pos = resolved.get_position();
                let static_x = pos.left.is_auto() && pos.right.is_auto();
                let static_y = pos.top.is_auto() && pos.bottom.is_auto();
                tree.boxes[id].style = resolved.clone();
                tree.boxes[id].cache.clear();
                if let Some(area) = area {
                    let track = taffy::Size {
                        width: area.horizontal.size(),
                        height: area.vertical.size(),
                    };
                    tree.layout_absolute_child(id, track, taffy::Rect::zero(), taffy::Rect::zero());
                    let l = &mut tree.boxes[id].layout;
                    let margin = l.margin;
                    let (jx, jy) = if mode.is_vertical() {
                        (pos.align_self.0, pos.justify_self.0)
                    } else {
                        (pos.justify_self.0, pos.align_self.0)
                    };
                    let (x, [left, right]) = area.horizontal.offset(
                        &pos.left,
                        &pos.right,
                        jx,
                        l.size.width + margin.left + margin.right,
                        reverse(mode, true),
                    );
                    let (y, [top, bottom]) = area.vertical.offset(
                        &pos.top,
                        &pos.bottom,
                        jy,
                        l.size.height + margin.top + margin.bottom,
                        reverse(mode, false),
                    );
                    l.location.x = border.left + x + margin.left;
                    l.location.y = border.top + y + margin.top;
                    tree.area_insets.insert(id, [top, right, bottom, left]);
                } else {
                    tree.layout_absolute_child(id, size, border, pb);
                    if static_x {
                        tree.boxes[id].layout.location.x = previous.location.x;
                    }
                    if static_y {
                        tree.boxes[id].layout.location.y = previous.location.y;
                    }
                    if let Some((_, a)) = reference {
                        use style::values::specified::align::AlignFlags as A;
                        let l = &mut tree.boxes[id].layout;
                        let (x, y) = if mode.is_vertical() {
                            (pos.align_self.0, pos.justify_self.0)
                        } else {
                            (pos.justify_self.0, pos.align_self.0)
                        };
                        if x.value() == A::ANCHOR_CENTER {
                            l.location.x = border.left
                                + a.x
                                + (a.width - l.size.width + l.margin.left - l.margin.right) * 0.5;
                        }
                        if y.value() == A::ANCHOR_CENTER {
                            l.location.y = border.top
                                + a.y
                                + (a.height - l.size.height + l.margin.top - l.margin.bottom) * 0.5;
                        }
                    }
                }
                (reference, area)
            };
            let parent_node = parent.and_then(|p| self.boxes[p].node);
            let option = |slot: usize| {
                if slot == 0 {
                    return Some(original.clone());
                }
                let item = alternatives.get(slot - 1)?;
                styles.position_try_style(dom, node, &original, item)
            };
            let prior = self
                .remembered_positions
                .get(&node)
                .filter(|prior| prior.parent == parent_node && equivalent(&prior.base, &original))
                .and_then(|prior| {
                    let chosen = option(prior.slot)?;
                    equivalent(&prior.option, &chosen).then_some((prior.slot, chosen))
                });
            let mut selected = prior.as_ref().map_or(0, |(slot, _)| *slot);
            let keep = selected;
            let mut winner = prior
                .as_ref()
                .map_or_else(|| original.clone(), |(_, s)| s.clone());
            let mut best = None;
            let mut last = original.clone();
            let mut anchor = None;
            let remaining = (0..=alternatives.len())
                .filter(|i| *i != keep)
                .filter_map(|i| Some((i, option(i)?)));
            for (slot, candidate) in std::iter::once((keep, winner.clone())).chain(remaining) {
                let (reference, area) = layout(self, &candidate);
                anchor = reference;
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
                let (available_x, available_y) = area
                    .map_or((containing.width, containing.height), |a| {
                        (a.horizontal.size(), a.vertical.size())
                    });
                let width =
                    available_x - inset(&p.left, available_x) - inset(&p.right, available_x);
                let height =
                    available_y - inset(&p.top, available_y) - inset(&p.bottom, available_y);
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
                    selected = slot;
                    winner = candidate;
                }
                if order == Order::Normal || (prior.is_some() && slot == keep) {
                    break;
                }
            }
            if selected != 0 {
                self.pending_positions.insert(
                    node,
                    Choice {
                        parent: parent_node,
                        slot: selected,
                        base: original.clone(),
                        option: winner.clone(),
                    },
                );
            }
            if !Arc::ptr_eq(&winner, &last) {
                anchor = layout(self, &winner).0;
            }
            use style::values::computed::PositionVisibility as Visibility;
            let visibility = self.boxes[id].style.get_position().position_visibility;
            let fixed = self.fixed_ancestor(id).is_some();
            if (visibility.contains(Visibility::NO_OVERFLOW) && best.is_none())
                || (visibility.contains(Visibility::ANCHORS_VALID) && anchor.is_none())
                || (visibility.contains(Visibility::ANCHORS_VISIBLE)
                    && anchor
                        .is_some_and(|(target, _)| !self.visible_anchor(target, parent, fixed)))
            {
                self.hidden_anchors.insert(id);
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
        || matches!(&p.position_anchor.value, PositionAnchorKeyword::Ident(_))
        || p.position_visibility
            .contains(style::values::computed::PositionVisibility::NO_OVERFLOW)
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
