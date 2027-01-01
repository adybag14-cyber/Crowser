//! Resolve CSS anchor references against laid-out boxes. Keep the
//! document's computed style intact, replacing only the used values on
//! the layout box of the positioned element.
//! https://drafts.csswg.org/css-anchor-position-1/

use crate::{Arc, BoxId, Dom, LayoutTree, NodeId, Positioning, Rect};
use std::collections::HashMap;
use style::Atom;
use style::logical_geometry::WritingMode;
use style::values::DashedIdent;
use style::values::computed::position::AnchorSide;
use style::values::computed::{Inset, Length, LengthPercentage, Margin, MaxSize, Size};
use style::values::generics::NonNegative;
use style::values::generics::length::AnchorSizeKeyword as Dimension;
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
    extent: f32,
    kind: PositionAreaTrack,
}
impl Track {
    fn new(kind: Option<PositionAreaTrack>, start: f32, end: f32, extent: f32) -> Self {
        use PositionAreaTrack::*;
        let kind = kind.unwrap_or(Center);
        // The outer grid lines expand to include anchors outside the
        // containing block. Neither side track may acquire negative size.
        let low = start.min(0.);
        let high = end.max(extent);
        let (a, b) = match kind {
            Start => (low, start),
            End => (end, high),
            Center => (start, end),
            SpanStart => (low, end),
            SpanEnd => (start, high),
            SpanAll => (low, high),
        };
        Self {
            start: a,
            end: b.max(a),
            center: (start + end) / 2.,
            extent,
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
        let start = if reverse { high } else { low };
        let end = if reverse { low } else { high };
        let single = before.is_auto() != after.is_auto();
        let normal = matches!(align.value(), A::AUTO | A::NORMAL);
        let mut coord = match align.value() {
            A::START | A::FLEX_START | A::SELF_START | A::STRETCH => start,
            A::END | A::FLEX_END | A::SELF_END => end,
            A::LEFT => low,
            A::RIGHT => high,
            A::CENTER => (low + high) / 2.,
            A::ANCHOR_CENTER => self.center - size / 2.,
            _ if single => {
                if before.is_auto() {
                    high
                } else {
                    low
                }
            }
            _ => match self.kind {
                Start | SpanStart => high,
                End | SpanEnd => low,
                Center => (low + high) / 2.,
                SpanAll => self.center - size / 2.,
            },
        };
        if align.value() == A::ANCHOR_CENTER && !align.contains(A::UNSAFE) && low <= high {
            coord = coord.clamp(low, high);
        }
        if align.contains(A::SAFE) && high < low {
            coord = start;
        } else if !align.intersects(A::SAFE | A::UNSAFE) && !(single && normal) {
            // Default overflow alignment can shift a box back inside the
            // original containing block without changing its used insets.
            let first = low.min(0.);
            let last = high.max(self.extent - size);
            if first <= last {
                coord = coord.clamp(first, last);
            }
        }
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
        // Keep the last matching anchor in tree order, considering
        // only boxes laid out before the positioned element (§2.3).
        for &(index, id) in candidates.iter().rev() {
            let Some(node) = self.tree.get(id).node else {
                continue;
            };
            if self.dom.root_of(node) != self.dom.root_of(self.node)
                || !self.laid_out_before(id, index)
                || self.scope(node, name) != scope
            {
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

    // Follow the candidate's containing-block chain up to the query's
    // original containing block. An anchor in an unrelated positioned
    // subtree cannot supply a reference simply because it has the same name.
    fn laid_out_before(&self, mut anchor: BoxId, index: usize) -> bool {
        let containing_block = |id| {
            self.tree
                .layout_parent(id)
                .filter(|_| !self.tree.oof_root.contains(&id))
        };
        let query_cb = containing_block(self.id);
        loop {
            if anchor == self.id {
                return false;
            }
            let parent = containing_block(anchor);
            if parent == query_cb {
                let layer = |id| self.tree.top_layer.iter().position(|&b| b == id);
                return match layer(anchor).cmp(&layer(self.id)) {
                    std::cmp::Ordering::Less => true,
                    std::cmp::Ordering::Greater => false,
                    std::cmp::Ordering::Equal => {
                        !matches!(
                            self.tree.get(anchor).positioning,
                            Positioning::Absolute | Positioning::Fixed
                        ) || index < self.index
                    }
                };
            }
            let Some(cb) = parent else { return false };
            anchor = cb;
        }
    }

    fn dimension(&self, target: &DashedIdent, size: Dimension, x: bool) -> Option<f32> {
        let r = self.target(Some(target))?;
        let horizontal = match size {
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

    fn anchor_offset(
        &self,
        name: &DashedIdent,
        side: AnchorSide,
        x: bool,
        end: bool,
    ) -> Option<f32> {
        let r = self.target(Some(name))?;
        let fraction = match side {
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
                Side::Start | Side::End => Some(if reverse(self.mode, x) == (k == Side::Start) {
                    1.
                } else {
                    0.
                }),
                Side::SelfStart | Side::SelfEnd => {
                    Some(if reverse(self.own, x) == (k == Side::SelfStart) {
                        1.
                    } else {
                        0.
                    })
                }
                _ => None,
            },
        }?;
        let (point, extent) = if x {
            (r.x + r.width * fraction, self.containing.width)
        } else {
            (r.y + r.height * fraction, self.containing.height)
        };
        Some(if end { extent - point } else { point })
    }

    fn math(&self, lp: &LengthPercentage, x: bool, end: bool) -> Option<LengthPercentage> {
        lp.substitute_anchors(
            &|name, side| self.anchor_offset(name, side, x, end).map(Length::new),
            &|name, size| self.dimension(name, size, x).map(Length::new),
        )
    }

    fn inset(&self, value: &Inset, x: bool, end: bool) -> Option<Inset> {
        let fallback = |v: &Inset| self.inset(v, x, end).unwrap_or_else(|| v.clone());
        let result = match value {
            Inset::AnchorFunction(f) => self
                .anchor_offset(&f.target_element.value, f.side.clone(), x, end)
                .map(|n| Inset::LengthPercentage(px(n)))
                .or_else(|| f.fallback.as_ref().map(fallback)),
            Inset::AnchorSizeFunction(f) => self
                .dimension(&f.target_element.value, f.size, x)
                .map(|n| Inset::LengthPercentage(px(n)))
                .or_else(|| f.fallback.as_ref().map(fallback)),
            Inset::AnchorContainingCalcFunction(lp) => {
                self.math(lp, x, end).map(Inset::LengthPercentage)
            }
            _ => return None,
        };
        Some(result.unwrap_or(Inset::Auto))
    }

    fn size(&self, value: &Size, x: bool) -> Option<Size> {
        if let Size::AnchorContainingCalcFunction(lp) = value {
            return Some(
                self.math(&lp.0, x, false)
                    .map(NonNegative)
                    .map(Size::LengthPercentage)
                    .unwrap_or(Size::Auto),
            );
        }
        let Size::AnchorSizeFunction(f) = value else {
            return None;
        };
        Some(
            self.dimension(&f.target_element.value, f.size, x)
                .map(|n| Size::LengthPercentage(NonNegative(px(n))))
                .or_else(|| {
                    f.fallback
                        .as_ref()
                        .map(|v| self.size(v, x).unwrap_or_else(|| v.clone()))
                })
                .unwrap_or(Size::Auto),
        )
    }

    fn maximum(&self, value: &MaxSize, x: bool) -> Option<MaxSize> {
        if let MaxSize::AnchorContainingCalcFunction(lp) = value {
            return Some(
                self.math(&lp.0, x, false)
                    .map(NonNegative)
                    .map(MaxSize::LengthPercentage)
                    .unwrap_or(MaxSize::None),
            );
        }
        let MaxSize::AnchorSizeFunction(f) = value else {
            return None;
        };
        Some(
            self.dimension(&f.target_element.value, f.size, x)
                .map(|n| MaxSize::LengthPercentage(NonNegative(px(n))))
                .or_else(|| {
                    f.fallback
                        .as_ref()
                        .map(|v| self.maximum(v, x).unwrap_or_else(|| v.clone()))
                })
                .unwrap_or(MaxSize::None),
        )
    }

    fn margin(&self, value: &Margin, x: bool) -> Option<Margin> {
        if let Margin::AnchorContainingCalcFunction(lp) = value {
            return Some(
                self.math(lp, x, false)
                    .map(Margin::LengthPercentage)
                    .unwrap_or(Margin::LengthPercentage(px(0.))),
            );
        }
        let Margin::AnchorSizeFunction(f) = value else {
            return None;
        };
        Some(
            self.dimension(&f.target_element.value, f.size, x)
                .map(|n| Margin::LengthPercentage(px(n)))
                .or_else(|| {
                    f.fallback
                        .as_ref()
                        .map(|v| self.margin(v, x).unwrap_or_else(|| v.clone()))
                })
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
    // Anchor positioning uses the in-flow padding extent of the scroll
    // container. The anchored box and other out-of-flow children cannot
    // contribute to their own available size. Exclude relative shifts and
    // transforms, which affect painting but not this extent.
    fn scrollable_anchor_area(&self, parent: BoxId, client: Rect) -> Rect {
        let b = self.get(parent);
        let padding = b.layout.padding;
        let border = b.layout.border;
        let [rx, ry] = self.scroll_reversed(parent);
        let mut width = client.width;
        let mut height = client.height;
        let displacement = |start: &Inset, end: &Inset, basis: f32| {
            let resolve = |v: &Inset| match v {
                Inset::LengthPercentage(lp) => Some(lp.resolve(Length::new(basis)).px()),
                _ => None,
            };
            resolve(start).unwrap_or_else(|| -resolve(end).unwrap_or(0.))
        };
        for &child in self.children(parent) {
            let c = self.get(child);
            if matches!(c.positioning, Positioning::Absolute | Positioning::Fixed) {
                continue;
            }
            let l = c.layout;
            let mut x = l.location.x - border.left;
            let mut y = l.location.y - border.top;
            if c.positioning == Positioning::Relative {
                let p = c.style.get_position();
                x -= displacement(
                    &p.left,
                    &p.right,
                    client.width - padding.left - padding.right,
                );
                y -= displacement(
                    &p.top,
                    &p.bottom,
                    client.height - padding.top - padding.bottom,
                );
            }
            width = width.max(if rx {
                client.width - x + l.margin.left + padding.left
            } else {
                x + l.size.width + l.margin.right + padding.right
            });
            height = height.max(if ry {
                client.height - y + l.margin.top + padding.top
            } else {
                y + l.size.height + l.margin.bottom + padding.bottom
            });
        }
        if let Some(text) = &b.inline {
            let (w, h) = if b.style.writing_mode.is_vertical() {
                (text.height, text.layout.full_width())
            } else {
                (text.layout.full_width(), text.height)
            };
            width = width.max(w + padding.left + padding.right);
            height = height.max(h + padding.top + padding.bottom);
        }
        Rect::new(
            if rx { client.right() - width } else { client.x },
            if ry {
                client.bottom() - height
            } else {
                client.y
            },
            width,
            height,
        )
    }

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
            let scroll_area = parent
                .filter(|&p| self.is_scroll_container(p))
                .map(|p| self.scrollable_anchor_area(p, containing));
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
                let mut resolver = resolver;
                let regular = containing;
                let mut reference = resolver.target_box(None);
                let mut size = size;
                let containing = if let (Some(scroll), Some((target, r))) = (scroll_area, reference)
                {
                    size.width += scroll.width - regular.width;
                    size.height += scroll.height - regular.height;
                    resolver.containing = scroll;
                    reference = Some((
                        target,
                        r.translate(regular.x - scroll.x, regular.y - scroll.y),
                    ));
                    scroll
                } else {
                    regular
                };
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
                use style::values::specified::align::AlignFlags as A;
                let (jx, jy) = if mode.is_vertical() {
                    (pos.align_self.0, pos.justify_self.0)
                } else {
                    (pos.justify_self.0, pos.align_self.0)
                };
                let center_x = reference.is_some() && jx.value() == A::ANCHOR_CENTER;
                let center_y = reference.is_some() && jy.value() == A::ANCHOR_CENTER;
                if area.is_some() || center_x || center_y {
                    // The selected area makes auto insets and margins
                    // definite zeroes. Feed the inset pair to the sizing
                    // algorithm on stretched axes, preserving auto on
                    // fit-content axes and for default alignment below.

                    let mut sizing = resolved.clone();
                    let used = Arc::make_mut(&mut sizing);
                    let m = resolved.get_margin();
                    let margins = used.mutate_margin();
                    if (area.is_some() || center_x) && m.margin_left.is_auto() {
                        margins.set_margin_left(Margin::LengthPercentage(px(0.)));
                    }
                    if (area.is_some() || center_x) && m.margin_right.is_auto() {
                        margins.set_margin_right(Margin::LengthPercentage(px(0.)));
                    }
                    if (area.is_some() || center_y) && m.margin_top.is_auto() {
                        margins.set_margin_top(Margin::LengthPercentage(px(0.)));
                    }
                    if (area.is_some() || center_y) && m.margin_bottom.is_auto() {
                        margins.set_margin_bottom(Margin::LengthPercentage(px(0.)));
                    }
                    let axes = used.mutate_position();
                    // Zero auto insets for anchor-center constrain the
                    // available space without stretching an auto-sized box.
                    if center_x && matches!(pos.width, Size::Auto) {
                        axes.set_width(Size::FitContent);
                    }
                    if center_y && matches!(pos.height, Size::Auto) {
                        axes.set_height(Size::FitContent);
                    }
                    if (area.is_some() && jx.value() == A::STRETCH) || center_x {
                        if pos.left.is_auto() {
                            axes.set_left(Inset::LengthPercentage(px(0.)));
                        }
                        if pos.right.is_auto() {
                            axes.set_right(Inset::LengthPercentage(px(0.)));
                        }
                    }
                    if (area.is_some() && jy.value() == A::STRETCH) || center_y {
                        if pos.top.is_auto() {
                            axes.set_top(Inset::LengthPercentage(px(0.)));
                        }
                        if pos.bottom.is_auto() {
                            axes.set_bottom(Inset::LengthPercentage(px(0.)));
                        }
                    }
                    tree.boxes[id].style = sizing;
                }
                if let Some(area) = area {
                    let track = taffy::Size {
                        width: area.horizontal.size(),
                        height: area.vertical.size(),
                    };
                    tree.layout_absolute_child(id, track, taffy::Rect::zero(), taffy::Rect::zero());
                    let l = &mut tree.boxes[id].layout;
                    let margin = l.margin;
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
                    tree.boxes[id].style = resolved.clone();
                    tree.area_insets.insert(id, [top, right, bottom, left]);
                } else {
                    tree.layout_absolute_child(id, size, border, pb);
                    // Before resolving anchors the absolute layout pass
                    // treats anchor functions like auto. Reuse that static
                    // position unless a try option has reset a definite inset.
                    let initial = original.get_position();
                    let indefinite = |i: &Inset| !matches!(i, Inset::LengthPercentage(_));
                    let l = &mut tree.boxes[id].layout;
                    if static_x {
                        if indefinite(&initial.left) && indefinite(&initial.right) {
                            l.location.x = previous.location.x;
                        } else if reverse(mode, true) {
                            l.location.x = size.width - pb.right - l.margin.right - l.size.width;
                        }
                    }
                    if static_y {
                        if indefinite(&initial.top) && indefinite(&initial.bottom) {
                            l.location.y = previous.location.y;
                        } else if reverse(mode, false) {
                            l.location.y =
                                size.height - pb.bottom - l.margin.bottom - l.size.height;
                        }
                    }
                    if let Some((_, a)) = reference {
                        let l = &mut tree.boxes[id].layout;
                        if center_x {
                            let track = Track::new(
                                Some(PositionAreaTrack::SpanAll),
                                a.x,
                                a.right(),
                                containing.width,
                            );
                            l.location.x = border.left
                                + l.margin.left
                                + track
                                    .offset(
                                        &pos.left,
                                        &pos.right,
                                        jx,
                                        l.size.width + l.margin.left + l.margin.right,
                                        reverse(mode, true),
                                    )
                                    .0;
                        }
                        if center_y {
                            let track = Track::new(
                                Some(PositionAreaTrack::SpanAll),
                                a.y,
                                a.bottom(),
                                containing.height,
                            );
                            l.location.y = border.top
                                + l.margin.top
                                + track
                                    .offset(
                                        &pos.top,
                                        &pos.bottom,
                                        jy,
                                        l.size.height + l.margin.top + l.margin.bottom,
                                        reverse(mode, false),
                                    )
                                    .0;
                        }
                    }
                }
                let l = &mut tree.boxes[id].layout;
                if !static_x || area.is_some() || center_x {
                    l.location.x += containing.x - regular.x;
                }
                if !static_y || area.is_some() || center_y {
                    l.location.y += containing.y - regular.y;
                }
                (reference, area, containing)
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
                let (reference, area, bounds) = layout(self, &candidate);
                anchor = reference;
                last = candidate.clone();
                let b = &self.boxes[id];
                let rect = b.layout;
                let margin = rect.margin;
                let x = rect.location.x - border.left - margin.left + containing.x - bounds.x;
                let y = rect.location.y - border.top - margin.top + containing.y - bounds.y;
                let w = rect.size.width + margin.left + margin.right;
                let h = rect.size.height + margin.top + margin.bottom;
                let p = b.style.get_position();
                let inset = |v: &Inset, base: f32| match v {
                    Inset::LengthPercentage(n) => n.resolve(Length::new(base)).px(),
                    _ => 0.,
                };
                let (available_x, available_y) = area.map_or((bounds.width, bounds.height), |a| {
                    (a.horizontal.size(), a.vertical.size())
                });
                let width =
                    available_x - inset(&p.left, available_x) - inset(&p.right, available_x);
                let height =
                    available_y - inset(&p.top, available_y) - inset(&p.bottom, available_y);
                if x < -0.001
                    || y < -0.001
                    || x + w > bounds.width + 0.001
                    || y + h > bounds.height + 0.001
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
        || [&p.left, &p.right, &p.top, &p.bottom].iter().any(|v| {
            matches!(
                v,
                Inset::AnchorFunction(_)
                    | Inset::AnchorSizeFunction(_)
                    | Inset::AnchorContainingCalcFunction(_)
            )
        })
        || [&p.width, &p.height, &p.min_width, &p.min_height]
            .iter()
            .any(|v| {
                matches!(
                    v,
                    Size::AnchorSizeFunction(_) | Size::AnchorContainingCalcFunction(_)
                )
            })
        || [&p.max_width, &p.max_height].iter().any(|v| {
            matches!(
                v,
                MaxSize::AnchorSizeFunction(_) | MaxSize::AnchorContainingCalcFunction(_)
            )
        })
        || [
            &m.margin_top,
            &m.margin_bottom,
            &m.margin_left,
            &m.margin_right,
        ]
        .iter()
        .any(|v| {
            matches!(
                v,
                Margin::AnchorSizeFunction(_) | Margin::AnchorContainingCalcFunction(_)
            )
        })
}
