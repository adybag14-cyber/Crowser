//! Geometry questions about a laid-out tree: where boxes and inline
//! fragments are, what scrolls how far, and what is under a point.

use catpaw_dom::{Dom, NodeId};
use catpaw_text::parley;
use style::values::computed::transform::{Rotate, Scale, Transform, TransformOperation, Translate};
use style::values::specified::box_::Overflow;

pub(crate) fn transformed(style: &style::properties::ComputedValues) -> bool {
    !matches!(
        style.get_box().offset_path,
        style::values::computed::OffsetPath::None
    ) || !style.get_box().transform.0.is_empty()
        || !matches!(style.clone_translate(), Translate::None)
        || !matches!(style.clone_rotate(), Rotate::None)
        || !matches!(style.clone_scale(), Scale::None)
}
pub(crate) fn paint_contained(style: &style::properties::ComputedValues) -> bool {
    style
        .clone_contain()
        .contains(style::values::computed::Contain::PAINT)
        || style.clone_content_visibility() != style::values::computed::ContentVisibility::Visible
}

pub(crate) fn establishes_containing_block(style: &style::properties::ComputedValues) -> bool {
    transformed(style)
        || style.get_box().will_change.bits.intersects(
            style::values::specified::box_::WillChangeBits::FIXPOS_CB_NON_SVG
                | style::values::specified::box_::WillChangeBits::TRANSFORM
                | style::values::specified::box_::WillChangeBits::PERSPECTIVE,
        )
        || !matches!(
            style.clone_perspective(),
            style::values::computed::Perspective::None
        )
        || !style.get_effects().filter.0.is_empty()
        || !style.get_effects().backdrop_filter.0.is_empty()
        || paint_contained(style)
        || style
            .clone_contain()
            .contains(style::values::computed::Contain::LAYOUT)
}

use style::values::specified::ui::PointerEvents;

use crate::inline::node_of_brush;
use crate::{BoxId, BoxKind, LayoutTree, Positioning, Rect};

/// What a point hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitTarget {
    /// The element under the point (text hits its parent element).
    pub element: NodeId,
}

/// The scroll geometry of a box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollMetrics {
    /// The padding box, in document coordinates.
    pub client: Rect,
    pub scroll_width: f32,
    pub scroll_height: f32,
}

/// Fills in the document coordinates of every box.
pub(crate) fn place(tree: &mut LayoutTree) {
    let Some(root) = tree.root else {
        return;
    };
    let mut stack = vec![(root, 0.0f32, 0.0f32)];
    stack.extend(tree.oof_root.iter().map(|id| (*id, 0.0f32, 0.0f32)));
    while let Some((id, parent_x, parent_y)) = stack.pop() {
        let (x, y) = {
            let b = &tree.boxes[id];
            // Fixed boxes keep viewport coordinates; the page adds the
            // window's scroll position when it needs document ones.
            if b.positioning == Positioning::Fixed {
                (b.layout.location.x, b.layout.location.y)
            } else {
                (
                    parent_x + b.layout.location.x,
                    parent_y + b.layout.location.y,
                )
            }
        };
        let (x, y) = if tree.boxes[id].style.get_box().position
            == style::computed_values::position::T::Sticky
        {
            tree.sticky_position(id, (x, y))
        } else {
            (x, y)
        };
        tree.boxes[id].origin = (x, y);
        // No child reads a leaf's scroll or flex offsets.
        if tree.boxes[id].children.is_empty() {
            continue;
        }
        let scroll = tree.boxes[id]
            .node
            .and_then(|n| tree.scroll_offsets.get(&n).copied())
            .unwrap_or((0.0, 0.0));
        let flex_offset = if tree.boxes[id].kind == BoxKind::Flex {
            tree.reversed_line_offset(id)
        } else {
            (0., 0.)
        };
        let legend = tree.rendered_legend(id);
        for &child in &tree.boxes[id].children {
            let offset = if matches!(
                tree.boxes[child].positioning,
                Positioning::Static | Positioning::Relative
            ) {
                (flex_offset.0, tree.boxes[id].cell_offset + flex_offset.1)
            } else {
                (0., 0.)
            };
            if legend == Some(child) {
                stack.push((child, x, y + offset.1));
            } else {
                stack.push((child, x + offset.0 - scroll.0, y + offset.1 - scroll.1));
            }
        }
    }
}

impl LayoutTree {
    // With negative free space, Taffy falls back from stretch to
    // logical start. In a scroll container, preserve flex cross-start
    // instead, so all overflowing lines remain reachable from the initial
    // scroll position. Use margin edges, never overflowing descendants.
    fn reversed_line_offset(&self, id: BoxId) -> (f32, f32) {
        use style::computed_values::{flex_direction::T as Direction, flex_wrap::T as Wrap};
        use style::values::specified::align::AlignFlags as A;
        let b = &self.boxes[id];
        let pos = b.style.get_position();
        if !pos.flex_wrap.contains(Wrap::WRAP_REVERSE)
            || !matches!(pos.align_content.primary().value(), A::NORMAL | A::STRETCH)
        {
            return (0., 0.);
        }
        let row = matches!(pos.flex_direction, Direction::Row | Direction::RowReverse);
        let horizontal = row == b.style.writing_mode.is_vertical();
        let style = b.style.get_box();
        let overflow = if horizontal {
            style.overflow_x
        } else {
            style.overflow_y
        };
        if !matches!(
            overflow,
            Overflow::Hidden | Overflow::Auto | Overflow::Scroll
        ) {
            return (0., 0.);
        }
        let reverse = self.scroll_reversed(id)[usize::from(!horizontal)];
        let inset = b.layout.border + b.layout.padding;
        let (start, end) = if horizontal {
            (inset.left, b.layout.size.width - inset.right)
        } else {
            (inset.top, b.layout.size.height - inset.bottom)
        };
        let mut shift = 0f32;
        for &child in &b.children {
            let item = &self.boxes[child];
            if item.positioning != Positioning::Static {
                continue;
            }
            let c = &item.layout;
            let (lo, hi) = if horizontal {
                (
                    c.location.x - c.margin.left,
                    c.location.x + c.size.width + c.margin.right,
                )
            } else {
                (
                    c.location.y - c.margin.top,
                    c.location.y + c.size.height + c.margin.bottom,
                )
            };
            shift = if reverse {
                shift.min(end - hi)
            } else {
                shift.max(start - lo)
            };
        }
        if horizontal { (shift, 0.) } else { (0., shift) }
    }

    pub fn rendered_legend(&self, id: BoxId) -> Option<BoxId> {
        let b = &self.boxes[id];
        if b.has_legend {
            b.children.first().copied()
        } else {
            None
        }
    }

    /// The legend occupies the start edge outside the scrolling area.
    /// Return the extra space it takes up beyond the actual border.
    pub fn legend_spill(&self, id: BoxId) -> (f32, f32) {
        let Some(legend) = self.rendered_legend(id) else {
            return (0., 0.);
        };
        let field = &self.boxes[id];
        let layout = &self.boxes[legend].layout;
        if field.style.writing_mode.is_vertical() {
            let start = if stylo_taffy::Axes::of(&field.style) == stylo_taffy::Axes::VerticalLr {
                field.layout.border.left
            } else {
                field.layout.border.right
            };
            (
                (layout.size.width + layout.margin.left + layout.margin.right - start).max(0.),
                0.,
            )
        } else {
            (
                0.,
                (layout.size.height + layout.margin.top + layout.margin.bottom
                    - field.layout.border.top)
                    .max(0.),
            )
        }
    }

    /// Scrolling changes client rectangles but not an element's layout
    /// offset relative to its offset parent.
    pub fn offset_scroll(&self, node: NodeId, parent: Option<NodeId>) -> (f32, f32) {
        if self.scroll_offsets.is_empty() {
            return (0., 0.);
        }
        let mut delta = (0., 0.);
        let mut child = self.node_box.get(node).copied();
        let mut at = child.and_then(|id| self.boxes[id].parent);
        if child.is_none() {
            at = self.inline_owner.get(node).copied();
        }
        while let Some(id) = at {
            if let Some(key) = self.boxes[id].node {
                if self
                    .rendered_legend(id)
                    .is_none_or(|legend| Some(legend) != child)
                    && let Some(&(x, y)) = self.scroll_offsets.get(&key)
                {
                    delta.0 += x;
                    delta.1 += y;
                }
                if Some(key) == parent {
                    break;
                }
            }
            if self.boxes[id].positioning == Positioning::Fixed {
                break;
            }
            child = Some(id);
            at = self.boxes[id].parent;
        }
        delta
    }

    /// Edges at which the sticky constraint actually displaced this box.
    pub fn stuck_edges(&self, id: BoxId) -> u8 {
        let b = &self.boxes[id];
        if b.style.get_box().position != style::computed_values::position::T::Sticky {
            return 0;
        }
        let Some(parent) = b.parent else {
            return 0;
        };
        let p = &self.boxes[parent];
        let scroll = p
            .node
            .and_then(|n| self.scroll_offsets.get(&n).copied())
            .unwrap_or_default();
        let dx = b.origin.0 - (p.origin.0 - scroll.0 + b.layout.location.x);
        let dy = b.origin.1 - (p.origin.1 + p.cell_offset - scroll.1 + b.layout.location.y);
        (if dx > 0.01 {
            1
        } else if dx < -0.01 {
            2
        } else {
            0
        }) | (if dy > 0.01 {
            4
        } else if dy < -0.01 {
            8
        } else {
            0
        })
    }

    /// Sticky insets are measured from the nearest scrollport. Clamp
    /// the displacement to the containing block without disturbing the
    /// normal-flow position used to lay out later siblings.
    fn sticky_position(&self, id: BoxId, normal: (f32, f32)) -> (f32, f32) {
        use style::values::computed::{Length, LengthPercentage, Percentage};
        use style::values::generics::position::Inset;
        let b = &self.boxes[id];
        let Some(parent) = b.parent else {
            return normal;
        };
        let port = std::iter::successors(Some(parent), |n| self.boxes[*n].parent)
            .find(|&ancestor| self.root != Some(ancestor) && self.is_scroll_container(ancestor));
        let scroll = if self.fixed_ancestor(id).is_some() {
            (0., 0.)
        } else {
            self.window_scroll
        };
        let view = port.map_or_else(
            || {
                Rect::new(
                    scroll.0,
                    scroll.1,
                    self.viewport.width,
                    self.viewport.height,
                )
            },
            |n| self.padding_box(n),
        );
        // Internal table boxes stick within the table grid. A row
        // cannot serve as the movement limit of a cell as tall as it is.
        use style::values::specified::box_::{DisplayInside, DisplayOutside};
        let parent = if b.style.clone_display().outside() == DisplayOutside::InternalTable {
            std::iter::successors(Some(parent), |n| self.boxes[*n].parent)
                .find(|&n| self.boxes[n].style.clone_display().inside() == DisplayInside::Table)
                .unwrap_or(parent)
        } else {
            parent
        };
        let mut bounds = self.content_box(parent);
        if port == Some(parent) {
            let scroller = &self.boxes[parent];
            let overflow = scroller.layout.scrollable_overflow_rect;
            bounds.width = bounds
                .width
                .max(overflow.right - scroller.layout.padding.left);
            bounds.height = bounds
                .height
                .max(overflow.bottom - scroller.layout.padding.top);
            if let Some(offset) = scroller.node.and_then(|n| self.scroll_offsets.get(&n)) {
                bounds = bounds.translate(-offset.0, -offset.1);
            }
        }
        let inset = |v: &Inset<Percentage, LengthPercentage>, length: f32| match v {
            Inset::LengthPercentage(p) => Some(p.resolve(Length::new(length)).px()),
            _ => None,
        };
        let axis = |normal: f32,
                    size: f32,
                    near: Option<f32>,
                    far: Option<f32>,
                    start: f32,
                    end: f32,
                    lower: f32,
                    upper: f32| {
            let mut value = normal;
            if let Some(offset) = far {
                value = value.min(end - offset - size).max(lower.min(normal));
            }
            if let Some(offset) = near {
                value = value.max(start + offset).min((upper - size).max(normal));
            }
            value
        };
        let p = b.style.get_position();
        let m = b.layout.margin;
        (
            axis(
                normal.0,
                b.layout.size.width,
                inset(&p.left, view.width),
                inset(&p.right, view.width),
                view.x,
                view.right(),
                bounds.x + m.left,
                bounds.right() - m.right,
            ),
            axis(
                normal.1,
                b.layout.size.height,
                inset(&p.top, view.height),
                inset(&p.bottom, view.height),
                view.y,
                view.bottom(),
                bounds.y + m.top,
                bounds.bottom() - m.bottom,
            ),
        )
    }

    /// Expand the target rectangle by its physical scroll margins.
    pub fn scroll_target(&self, node: NodeId, r: Rect) -> Rect {
        let Some(id) = self.box_of(node) else {
            return r;
        };
        let m = self.boxes[id].style.get_margin();
        let l = m.scroll_margin_left.px();
        let t = m.scroll_margin_top.px();
        Rect::new(
            r.x - l,
            r.y - t,
            (r.width + l + m.scroll_margin_right.px()).max(0.),
            (r.height + t + m.scroll_margin_bottom.px()).max(0.),
        )
    }

    /// The optimal viewing region and its writing direction for
    /// scrollIntoView. Percentage padding uses the scrollport dimensions.
    pub fn scroll_region(&self, id: BoxId, r: Rect) -> (Rect, bool, bool, bool) {
        use style::values::computed::Length;
        use style::values::computed::length::NonNegativeLengthPercentageOrAuto as Pad;
        let s = &self.boxes[id].style;
        let p = s.get_padding();
        let used = |v: &Pad, size: f32| match v {
            Pad::Auto => 0.,
            Pad::LengthPercentage(v) => v.0.resolve(Length::new(size)).px().max(0.),
        };
        let l = used(&p.scroll_padding_left, r.width);
        let t = used(&p.scroll_padding_top, r.height);
        let w = (r.width - l - used(&p.scroll_padding_right, r.width)).max(0.);
        let h = (r.height - t - used(&p.scroll_padding_bottom, r.height)).max(0.);
        let mode = s.writing_mode;
        (
            Rect::new(r.x + l, r.y + t, w, h),
            mode.is_vertical(),
            mode.is_vertical_rl(),
            !mode.is_bidi_ltr(),
        )
    }

    /// The margin box before transforms, in CSS pixels.
    pub fn margin_box(&self, id: BoxId) -> Rect {
        let b = self.border_box(id);
        let m = self.boxes[id].layout.margin;
        Rect::new(
            b.x - m.left,
            b.y - m.top,
            b.width + m.left + m.right,
            b.height + m.top + m.bottom,
        )
    }

    /// A transform box for normal CSS layout boxes. SVG fill-box and
    /// stroke-box correspond to content-box and border-box respectively.
    fn transform_box(&self, id: BoxId) -> Rect {
        use style::values::computed::TransformBox;
        match self.get(id).style.clone_transform_box() {
            TransformBox::ContentBox | TransformBox::FillBox => self.content_box(id),
            _ => self.border_box(id),
        }
    }

    /// CSSOM resolves positioned insets using the containing block.
    /// Measurements use layout coordinates so scrolling and transforms
    /// cannot leak back into computed style.
    pub fn resolved_inset(&self, id: BoxId, property: &str) -> Option<String> {
        use style::computed_values::position::T as Position;
        use style::values::computed::{Inset, Length};
        let b = self.get(id);
        let style = &b.style;
        let position = style.get_box().position;
        if position == Position::Static {
            return None;
        }
        let abs = matches!(position, Position::Absolute | Position::Fixed);
        let viewport = Rect::new(0., 0., self.viewport.width, self.viewport.height);
        let mut parent = self.layout_parent(id);
        if position == Position::Sticky {
            while let Some(p) = parent {
                if self.is_scroll_container(p) {
                    break;
                }
                parent = self.layout_parent(p);
            }
        }
        let (basis, dx, dy) = match parent {
            Some(p) if abs && !self.oof_root.contains(&id) => {
                let border = self.get(p).layout.border;
                (self.padding_box(p), border.left, border.top)
            }
            Some(p) if position == Position::Relative => (self.content_box(p), 0., 0.),
            Some(p) if position == Position::Sticky => (self.padding_box(p), 0., 0.),
            _ => (viewport, 0., 0.),
        };
        let distance = |v: &Inset, length: f32| match v {
            Inset::LengthPercentage(n) => Some(n.resolve(Length::new(length)).px()),
            _ => None,
        };
        let p = style.get_position();
        let specified = [
            distance(&p.top, basis.height),
            distance(&p.right, basis.width),
            distance(&p.bottom, basis.height),
            distance(&p.left, basis.width),
        ];
        let layout = b.layout;
        let x = layout.location.x - dx;
        let y = layout.location.y - dy;
        let edges = [
            y - layout.margin.top,
            basis.width - x - layout.size.width - layout.margin.right,
            basis.height - y - layout.size.height - layout.margin.bottom,
            x - layout.margin.left,
        ];
        let value = |i: usize| {
            let v = if let Some(values) = self.area_insets.get(&id) {
                values[i]
            } else if let Some(v) = specified[i] {
                v
            } else if abs {
                edges[i]
            } else if position == Position::Relative {
                -specified[(i + 2) % 4].unwrap_or(0.)
            } else {
                return String::from("auto");
            };
            if v.abs() < 0.00001 {
                return String::from("0px");
            }
            let decimals = (5 - v.abs().log10().floor() as i32).clamp(0, 9) as usize;
            let n = format!("{v:.decimals$}");
            if decimals == 0 {
                format!("{n}px")
            } else {
                format!("{}px", n.trim_end_matches('0').trim_end_matches('.'))
            }
        };
        let mode = style.writing_mode;
        let block = if mode.is_vertical_rl() {
            [1, 3]
        } else if mode.is_vertical() {
            [3, 1]
        } else {
            [0, 2]
        };
        let inline = if mode.is_vertical() {
            if mode.is_inline_tb() { [0, 2] } else { [2, 0] }
        } else if mode.is_bidi_ltr() {
            [3, 1]
        } else {
            [1, 3]
        };
        let axis = |[a, b]: [usize; 2]| {
            let (a, b) = (value(a), value(b));
            if a == b { a } else { format!("{a} {b}") }
        };
        Some(match property {
            "top" => value(0),
            "right" => value(1),
            "bottom" => value(2),
            "left" => value(3),
            "inset-block-start" => value(block[0]),
            "inset-block-end" => value(block[1]),
            "inset-inline-start" => value(inline[0]),
            "inset-inline-end" => value(inline[1]),
            "inset-block" => axis(block),
            "inset-inline" => axis(inline),
            "inset" => {
                let sides = [value(0), value(1), value(2), value(3)];
                let len = if sides[1] != sides[3] {
                    4
                } else if sides[0] != sides[2] {
                    3
                } else if sides[0] != sides[1] {
                    2
                } else {
                    1
                };
                sides[..len].join(" ")
            }
            _ => return None,
        })
    }

    /// CSSOM uses the border box to resolve origin and transform list
    /// percentages. The individual transform properties stay independent.
    pub fn transform_value(&self, id: BoxId, name: &str) -> Option<String> {
        use style::values::computed::Length;
        let s = &self.get(id).style;
        let border = self.border_box(id);
        let (w, h) = (Length::new(border.width), Length::new(border.height));
        let pair = |x: f32, y: f32| format!("{x}px {y}px");
        match name {
            "perspective-origin" => {
                let o = s.clone_perspective_origin();
                Some(pair(
                    o.horizontal.resolve(w).px(),
                    o.vertical.resolve(h).px(),
                ))
            }
            "transform-origin" => {
                let o = s.clone_transform_origin();
                let mut v = pair(o.horizontal.resolve(w).px(), o.vertical.resolve(h).px());
                if o.depth.px() != 0. {
                    v += &format!(" {}px", o.depth.px());
                }
                Some(v)
            }
            "transform" => {
                let list = &s.get_box().transform.0;
                if list.is_empty() {
                    return Some("none".into());
                }
                let bounds = euclid::default::Rect::new(
                    euclid::point2(Length::new(0.), Length::new(0.)),
                    euclid::size2(w, h),
                );
                let (m, _) =
                    Transform::components_to_transform_3d_matrix(list, Some(&bounds)).ok()?;
                let css = |v: f32| {
                    if v.abs() < 1e-7 {
                        return "0".to_owned();
                    }
                    let precision = (5 - v.abs().log10().floor() as i32).max(0) as usize;
                    let n = format!("{v:.precision$}");
                    if precision == 0 {
                        n
                    } else {
                        n.trim_end_matches('0').trim_end_matches('.').to_owned()
                    }
                };
                let two = m.m13 == 0.
                    && m.m14 == 0.
                    && m.m23 == 0.
                    && m.m24 == 0.
                    && m.m31 == 0.
                    && m.m32 == 0.
                    && m.m33 == 1.
                    && m.m34 == 0.
                    && m.m43 == 0.
                    && m.m44 == 1.;
                if two {
                    Some(format!(
                        "matrix({})",
                        [m.m11, m.m12, m.m21, m.m22, m.m41, m.m42]
                            .map(css)
                            .join(", ")
                    ))
                } else {
                    Some(format!(
                        "matrix3d({})",
                        [
                            m.m11, m.m12, m.m13, m.m14, m.m21, m.m22, m.m23, m.m24, m.m31, m.m32,
                            m.m33, m.m34, m.m41, m.m42, m.m43, m.m44
                        ]
                        .map(css)
                        .join(", ")
                    ))
                }
            }
            _ => None,
        }
    }

    pub fn transform_about(
        style: &style::properties::ComputedValues,
        border: Rect,
        offset: impl FnOnce((f32, f32)) -> Option<euclid::default::Transform3D<f32>>,
    ) -> Option<euclid::default::Transform3D<f32>> {
        use euclid::default::Transform3D;
        use style::values::computed::Length;
        let width = Length::new(border.width);
        let height = Length::new(border.height);
        let bounds = euclid::default::Rect::new(
            euclid::point2(Length::new(0.), Length::new(0.)),
            euclid::size2(width, height),
        );
        // Individual properties precede the transform list, regardless of
        // their CSS declaration order. Resolve percentages on the original box.
        let mut ops = Vec::new();
        if let Translate::Translate(x, y, z) = style.clone_translate() {
            ops.push(TransformOperation::Translate3D(x, y, z));
        }
        match style.clone_rotate() {
            Rotate::Rotate(angle) => ops.push(TransformOperation::Rotate(angle)),
            Rotate::Rotate3D(x, y, z, angle) => {
                ops.push(TransformOperation::Rotate3D(x, y, z, angle))
            }
            Rotate::None => {}
        }
        if let Scale::Scale(x, y, z) = style.clone_scale() {
            ops.push(TransformOperation::Scale3D(x, y, z));
        }
        let transform = &style.get_box().transform.0;
        let origin = style.clone_transform_origin();
        let x = border.x + origin.horizontal.resolve(width).px();
        let y = border.y + origin.vertical.resolve(height).px();
        let z = origin.depth.px();
        let about = |matrix: Transform3D<f32>, x: f32, y: f32, z: f32| {
            Transform3D::translation(-x, -y, -z)
                .then(&matrix)
                .then(&Transform3D::translation(x, y, z))
        };
        // Individual transforms precede the offset transform, which in
        // turn precedes the transform list (rightmost matrix acts first).
        let m = if let Some(offset) = offset((x, y)) {
            let (list, _) =
                Transform::components_to_transform_3d_matrix(transform, Some(&bounds)).ok()?;
            let (individual, _) =
                Transform::components_to_transform_3d_matrix(&ops, Some(&bounds)).ok()?;
            about(list, x, y, z)
                .then(&offset)
                .then(&about(individual, x, y, z))
        } else {
            let list = if ops.is_empty() {
                &transform[..]
            } else {
                ops.extend_from_slice(transform);
                &ops[..]
            };
            let (m, _) = Transform::components_to_transform_3d_matrix(list, Some(&bounds)).ok()?;
            about(m, x, y, z)
        };
        Some(m)
    }

    fn local_matrix(&self, id: BoxId) -> Option<euclid::default::Transform3D<f32>> {
        use euclid::default::Transform3D;
        use style::values::computed::{Length, Perspective};
        let b = &self.boxes[id];
        b.node?;
        if !transformed(&b.style) {
            return None;
        }
        let border = self.transform_box(id);
        let mut m = Self::transform_about(&b.style, border, |origin| {
            self.offset_matrix(id, border, origin)
        })?;
        let about = |matrix: Transform3D<f32>, x: f32, y: f32, z: f32| {
            Transform3D::translation(-x, -y, -z)
                .then(&matrix)
                .then(&Transform3D::translation(x, y, z))
        };
        if let Some(&parent) = self.perspective_parents.get(&id)
            && let Perspective::Length(distance) = self.get(parent).style.clone_perspective()
        {
            let origin = self.get(parent).style.clone_perspective_origin();
            let rect = self.border_box(parent);
            let x = rect.x + origin.horizontal.resolve(Length::new(rect.width)).px();
            let y = rect.y + origin.vertical.resolve(Length::new(rect.height)).px();
            let mut perspective = Transform3D::identity();
            perspective.m34 = -1. / distance.0.px().max(1.);
            m = m.then(&about(perspective, x, y, 0.));
        }
        Some(m)
    }

    /// Effects that require an isolated image flatten a preserve-3d group.
    pub fn preserves_depth(&self, id: BoxId) -> bool {
        let style = &self.get(id).style;
        let bx = style.get_box();
        style.clone_transform_style() == style::values::computed::TransformStyle::Preserve3d
            && style.clone_opacity() == 1.
            && style.get_effects().filter.0.is_empty()
            && style.get_effects().backdrop_filter.0.is_empty()
            && matches!(bx.overflow_x, Overflow::Visible | Overflow::Clip)
            && matches!(bx.overflow_y, Overflow::Visible | Overflow::Clip)
            && !paint_contained(style)
    }

    pub fn is_backdrop(&self, id: BoxId) -> bool {
        !self.backdrop_owners.is_empty() && self.backdrop_owners.contains_key(&id)
    }

    pub fn separate_backface_children(&self, id: BoxId) -> bool {
        self.preserves_depth(id)
            || (!transformed(&self.boxes[id].style)
                && self.boxes[id]
                    .parent
                    .is_some_and(|p| self.preserves_depth(p)))
    }

    pub fn local_projection(&self, id: BoxId) -> Option<crate::projection::Projection> {
        use crate::projection::Projection;
        let b = self.get(id);
        let hide = b.style.clone_backface_visibility()
            == style::computed_values::backface_visibility::T::Hidden;
        let keep = b.parent.is_some_and(|p| self.preserves_depth(p));
        let matrix = match self.local_matrix(id) {
            Some(m) => m,
            None if hide && keep => euclid::default::Transform3D::<f32>::identity(),
            None => return None,
        };
        let mut projection = Projection::from_matrix(matrix, hide);
        if hide && keep {
            // Two half turns in the same unflattened group face forward.
            let mut accumulated = matrix;
            let mut parent = b.parent;
            while let Some(p) = parent.filter(|&p| self.preserves_depth(p)) {
                if let Some(local) = self.local_matrix(p) {
                    accumulated = accumulated.then(&local);
                }
                parent = self.layout_parent(p);
            }
            projection.hidden = accumulated.inverse().is_none_or(|m| m.m33 < 0.);
        }
        Some(projection)
    }

    pub fn local_transform(&self, id: BoxId) -> Option<euclid::default::Transform2D<f32>> {
        self.local_projection(id)?.affine()
    }

    /// Estimate the painted area of this box in document space, including
    /// exterior shadows and the finite Gaussian support of filter effects.
    pub fn painted_bounds(&self, id: BoxId) -> Option<Rect> {
        fn inflated(r: Rect, amount: f32) -> Rect {
            Rect::new(
                r.x - amount,
                r.y - amount,
                r.width + 2. * amount,
                r.height + 2. * amount,
            )
        }

        let b = self.get(id);
        let bounds = self.border_box(id);
        let style = &b.style;
        let mut ink = bounds;
        let effects = style.get_effects();
        for s in effects.box_shadow.0.iter().filter(|s| !s.inset) {
            let shadow = inflated(
                bounds.translate(s.base.horizontal.px(), s.base.vertical.px()),
                s.spread.px() + 1.5 * s.base.blur.0.px(),
            );
            ink = ink.union(&shadow);
        }
        for filter in &*effects.filter.0 {
            use style::values::computed::Filter;
            match filter {
                Filter::Blur(blur) => ink = inflated(ink, 3. * blur.0.px()),
                Filter::DropShadow(s) => {
                    ink = ink.union(&inflated(
                        ink.translate(s.horizontal.px(), s.vertical.px()),
                        3. * s.blur.0.px(),
                    ))
                }
                _ => {}
            }
        }
        let background = style.get_background();
        let paint = b.kind == BoxKind::Replaced
            || b.kind == BoxKind::InlineRoot
            || !effects.box_shadow.0.is_empty()
            || !effects.filter.0.is_empty()
            || !effects.backdrop_filter.0.is_empty()
            || background
                .background_color
                .resolve_to_absolute(&style.clone_color())
                .alpha
                > 0.
            || background
                .background_image
                .0
                .iter()
                .any(|i| !matches!(i, style::values::computed::image::Image::None))
            || self.padding_box(id) != bounds;
        paint.then_some(ink)
    }

    pub fn visual_rect(&self, id: BoxId, rect: Rect) -> Rect {
        let mut transform: Option<crate::projection::Projection> = None;
        let mut current = Some(id);
        while let Some(node) = current {
            if let Some(local) = self.local_projection(node) {
                transform = Some(transform.map_or(local, |inner| inner.then(local)));
            }
            current = self.boxes[node].parent;
        }
        transform.map_or(rect, |m| m.bounds(rect))
    }

    /// Stable tree order breaks ties between siblings in the same layer.
    pub fn stacking_key(&self, id: BoxId) -> (i32, bool) {
        let b = &self.boxes[id];
        let positioned = b.positioning != Positioning::Static;
        let item = b
            .parent
            .is_some_and(|id| matches!(self.boxes[id].kind, BoxKind::Flex | BoxKind::Grid));
        let z = if positioned || item {
            b.style.clone_z_index().integer_or(0)
        } else {
            0
        };
        let layered = positioned
            || z != 0
            || transformed(&b.style)
            || !matches!(
                b.style.clone_perspective(),
                style::values::computed::Perspective::None
            )
            || b.style.clone_opacity() < 1.
            || b.style.clone_isolation() == style::computed_values::isolation::T::Isolate
            || b.style.clone_mix_blend_mode() != style::computed_values::mix_blend_mode::T::Normal
            || !b.style.get_effects().filter.0.is_empty()
            || !b.style.get_effects().backdrop_filter.0.is_empty()
            || b.style.get_box().will_change.bits.intersects(
                style::values::specified::box_::WillChangeBits::BACKDROP_ROOT
                    | style::values::specified::box_::WillChangeBits::STACKING_CONTEXT_UNCONDITIONAL
                    | style::values::specified::box_::WillChangeBits::TRANSFORM,
            )
            || !matches!(
                b.style.get_svg().clip_path,
                style::values::computed::basic_shape::ClipPath::None
            )
            || b.style
                .get_svg()
                .mask_image
                .0
                .iter()
                .any(|i| !matches!(i, style::values::computed::image::Image::None));
        (z, layered)
    }

    /// Place positioned descendants of ordinary flow boxes alongside
    /// their positioned cousins. Keep traversal local at a clip or layer
    /// so promotion cannot escape overflow, transforms, filters or masks.
    /// Hit testing walks this very same list backwards.
    pub fn paint_order(&self, id: BoxId) -> Vec<BoxId> {
        let b = &self.boxes[id];
        let extra = self.viewport_layers.get(&id);
        if b.children.is_empty() && extra.is_none() {
            return Vec::new();
        }
        let boundary = b.parent.is_none()
            || self.stacking_key(id).1
            || self.clips_overflow(id)
            || !self.columns(id).is_empty();
        let mut order = Vec::with_capacity(b.children.len());
        if !boundary {
            order.extend(
                b.children
                    .iter()
                    .copied()
                    .filter(|&n| !self.stacking_key(n).1),
            );
            return order;
        }
        let mut pending: Vec<_> = b.children.iter().rev().map(|&n| (n, true)).collect();
        while let Some((n, direct)) = pending.pop() {
            let layer = self.stacking_key(n).1;
            if layer || direct {
                order.push(n);
            }
            if !layer && !self.clips_overflow(n) && self.columns(n).is_empty() {
                pending.extend(
                    self.boxes[n]
                        .children
                        .iter()
                        .rev()
                        .map(|&child| (child, false)),
                );
            }
        }
        if let Some(layers) = extra {
            order.extend_from_slice(layers);
        }
        if order.len() > 1 {
            // Layout attaches out-of-flow children after in-flow boxes.
            // The tree allocates real boxes in document order, before
            // those attachments. Recover that order for equal layers.
            order.sort_by_key(|n| {
                let (z, layer) = self.stacking_key(*n);
                let top = self.top_layer.iter().position(|id| id == n);
                (
                    top,
                    z,
                    layer,
                    if layer {
                        self.paint_ranks
                            .get(*n)
                            .copied()
                            .unwrap_or_else(|| u64::from(n.to_taffy()))
                    } else {
                        0
                    },
                )
            });
        }
        order
    }

    /// Return the hypothetical position when the element's original
    /// flex/grid formatting context is not its containing block. Taffy
    /// resolves the in-flow case and positioned direct children itself.
    fn static_item_position(&self, id: BoxId, parent: BoxId, content: Rect) -> (f32, f32) {
        use style::computed_values::{flex_direction::T as Direction, flex_wrap::T as Wrap};
        use style::values::specified::align::AlignFlags as A;
        let child = &self.boxes[id];
        let container = &self.boxes[parent];
        let mode = container.style.writing_mode;
        let own = child.style.writing_mode;
        let pos = container.style.get_position();
        let target = child.style.get_position();
        let row = matches!(pos.flex_direction, Direction::Row | Direction::RowReverse);
        let flex = container.kind == BoxKind::Flex;
        let margin = child.layout.margin;
        let size = child.layout.size;
        let offset = |horizontal: bool, free: f32| {
            let inline = horizontal != mode.is_vertical();
            let rtl = if horizontal {
                if inline {
                    !mode.is_bidi_ltr()
                } else {
                    mode.is_vertical_rl()
                }
            } else {
                inline && !mode.is_inline_tb()
            };
            let own_reverse = if horizontal {
                if own.is_vertical() {
                    own.is_vertical_rl()
                } else {
                    !own.is_bidi_ltr()
                }
            } else {
                own.is_vertical() && !own.is_inline_tb()
            };
            let main = flex && inline == row;
            let reverse = flex
                && if main {
                    matches!(
                        pos.flex_direction,
                        Direction::RowReverse | Direction::ColumnReverse
                    )
                } else {
                    pos.flex_wrap.contains(Wrap::WRAP_REVERSE)
                };
            let align = if main {
                pos.justify_content.primary()
            } else if !flex && inline {
                let v = target.justify_self.0;
                if v.value() == A::AUTO {
                    (pos.justify_items.computed.0).0
                } else {
                    v
                }
            } else {
                let v = target.align_self.0;
                if v.value() == A::AUTO {
                    pos.align_items.0
                } else {
                    v
                }
            };
            let v = align.value();
            let start = if rtl { free } else { 0. };
            if free < 0.
                && (align.flags().contains(A::SAFE)
                    || matches!(v, A::SPACE_AROUND | A::SPACE_EVENLY))
            {
                return start;
            }
            let high = match v {
                A::CENTER | A::SPACE_AROUND | A::SPACE_EVENLY => return free * 0.5,
                A::LEFT if inline => false,
                A::RIGHT if inline => true,
                A::SELF_START => own_reverse,
                A::SELF_END => !own_reverse,
                A::END | A::LAST_BASELINE => !rtl,
                A::START | A::BASELINE => rtl,
                A::FLEX_END => !(rtl ^ reverse),
                _ => rtl ^ reverse,
            };
            if high { free } else { 0. }
        };
        (
            content.x
                + margin.left
                + offset(
                    true,
                    content.width - size.width - margin.left - margin.right,
                ),
            content.y
                + margin.top
                + offset(
                    false,
                    content.height - size.height - margin.top - margin.bottom,
                ),
        )
    }

    /// For an out-of-flow element with both insets automatic on an axis,
    /// preserve the hypothetical position in its original formatting context.
    pub(crate) fn position_auto_insets(&mut self, dom: &Dom) {
        let mut positioned: Vec<_> = self.oof_root.iter().map(|&id| (id, None)).collect();
        for (id, b) in &self.boxes {
            if b.positioning == Positioning::Absolute
                && let Some(parent) = b.parent
                && (matches!(
                    self.boxes[parent].kind,
                    BoxKind::Block | BoxKind::InlineRoot
                ) || b
                    .node
                    .and_then(|n| dom.parent_element(n))
                    .and_then(|n| self.box_of(n))
                    != Some(parent))
                && self.boxes[parent].children.contains(&id)
            {
                positioned.push((id, Some(parent)));
            }
        }
        for (id, containing) in positioned {
            let b = &self.boxes[id];
            let Some(node) = b.node else { continue };
            let Some(parent) = dom.parent_element(node).and_then(|el| self.box_of(el)) else {
                continue;
            };
            let auto_x = b.style.clone_left().is_auto() && b.style.clone_right().is_auto();
            let auto_y = b.style.clone_top().is_auto() && b.style.clone_bottom().is_auto();
            if !auto_x && !auto_y {
                continue;
            }
            let content = self.content_box(parent);
            let (base_x, base_y) = containing.map_or((0., 0.), |p| self.boxes[p].origin);
            if matches!(self.boxes[parent].kind, BoxKind::Flex | BoxKind::Grid) {
                let (x, y) = self.static_item_position(id, parent, content);
                let layout = &mut self.boxes[id].layout;
                if auto_x {
                    layout.location.x = x - base_x;
                }
                if auto_y {
                    layout.location.y = y - base_y;
                }
                continue;
            }
            let mode = self.boxes[parent].style.writing_mode;
            let margin = b.layout.margin;
            let size = b.layout.size;
            let inline = b.style.get_box().original_display.outside()
                == style::values::specified::box_::DisplayOutside::Inline;
            let mut block = 0.;
            let mut advance = 0.;
            let mut prev = dom.prev_sibling(node);
            while let Some(el) = prev {
                if let Some(context) = self.boxes[parent].inline.as_ref() {
                    let mut found = false;
                    let extent = if mode.is_vertical() {
                        content.height
                    } else {
                        content.width
                    };
                    let inline_end = |start: f32, width: f32| {
                        if mode.is_bidi_ltr() {
                            start + width
                        } else {
                            extent - start
                        }
                    };
                    for line in context.layout.lines() {
                        let mut line_end: Option<f32> = None;
                        for item in line.items() {
                            let end = match item {
                                parley::PositionedLayoutItem::GlyphRun(run)
                                    if Self::within(dom, node_of_brush(run.style().brush), el) =>
                                {
                                    Some(inline_end(run.offset(), run.advance()))
                                }
                                parley::PositionedLayoutItem::InlineBox(atom) => {
                                    let child = BoxId::from_taffy(taffy::NodeId::from(atom.id));
                                    self.boxes
                                        .get(child)
                                        .and_then(|b| b.node)
                                        .filter(|&n| Self::within(dom, n, el))
                                        .map(|_| inline_end(atom.x, atom.width))
                                }
                                _ => None,
                            };
                            if let Some(end) = end {
                                found = true;
                                if inline {
                                    block = line.metrics().block_min_coord;
                                    // Run positions already include bidi reordering and
                                    // text alignment. Use the furthest logical end on
                                    // the last matching line, including split runs.
                                    advance = line_end.map_or(end, |old| old.max(end));
                                    line_end = Some(advance);
                                } else {
                                    block = line.metrics().block_max_coord;
                                }
                            }
                        }
                    }
                    if found {
                        break;
                    }
                }
                if let Some(other) = self.box_of(el) {
                    let other_box = &self.boxes[other];
                    if matches!(
                        other_box.positioning,
                        Positioning::Static | Positioning::Relative
                    ) {
                        let r = self.border_box(other);
                        let m = other_box.layout.margin;
                        block = if mode.is_vertical_rl() {
                            content.right() - r.x + m.left
                        } else if mode.is_vertical() {
                            r.right() - content.x + m.right
                        } else {
                            r.bottom() - content.y + m.bottom
                        };
                        break;
                    }
                }
                prev = dom.prev_sibling(el);
            }
            // The static rectangle belongs to the fragment in which
            // the hypothetical normal-flow box would have been placed.
            // An exact end boundary stays on the preceding fragment.
            let mut content = content;
            if let Some(part) = self
                .columns(parent)
                .iter()
                .find(|part| {
                    let end = if mode.is_vertical() {
                        part.source_start + part.destination.width
                    } else {
                        part.destination.bottom() - part.dy
                    };
                    block <= end + 0.001
                })
                .or_else(|| self.columns(parent).last())
            {
                if mode.is_vertical() {
                    content.x += part.dx;
                    content.y += part.destination.y;
                    content.height = part.destination.height;
                } else {
                    content.x += part.destination.x;
                    content.y += part.dy;
                    content.width = part.destination.width;
                }
            }
            // A block-level static position spans the containing content
            // box on its inline axis, even if both insets are auto.
            let alignment = if !inline {
                use taffy::BlockItemStyle;
                stylo_taffy::TaffyStyloStyle(
                    &*b.style,
                    stylo_taffy::Axes::of(&self.boxes[parent].style),
                    b.kind == BoxKind::Replaced,
                    None,
                    b.intrinsic.ratio,
                )
                .block_alignment(true, !mode.is_bidi_ltr())
            } else {
                None
            };
            // The block-axis static rectangle has zero extent at the
            // hypothetical block start. Center and end align around it.
            if !inline {
                use taffy::BlockItemStyle;
                let align = stylo_taffy::TaffyStyloStyle(
                    &*b.style,
                    stylo_taffy::Axes::of(&self.boxes[parent].style),
                    b.kind == BoxKind::Replaced,
                    None,
                    b.intrinsic.ratio,
                )
                .block_alignment(false, false);
                if let Some(a) = align
                    && a.safe != Some(true)
                {
                    let extent = if mode.is_vertical() {
                        size.width + margin.left + margin.right
                    } else {
                        size.height + margin.top + margin.bottom
                    };
                    block -= extent * a.fraction;
                }
            }
            let layout = &mut self.boxes[id].layout;
            if auto_x {
                let x = if mode.is_vertical_rl() {
                    content.right() - block - size.width - margin.right
                } else if mode.is_vertical() {
                    content.x + block + margin.left
                } else if let Some(a) = alignment {
                    let free = content.width - size.width - margin.left - margin.right;
                    content.x + margin.left + a.offset(free, 0., 0.)
                } else if mode.is_bidi_ltr() {
                    content.x + advance + margin.left
                } else {
                    content.right() - advance - size.width - margin.right
                };
                layout.location.x = x - base_x;
            }
            if auto_y {
                let y = if !mode.is_vertical() {
                    content.y + block + margin.top
                } else if let Some(a) = alignment {
                    let free = content.height - size.height - margin.top - margin.bottom;
                    content.y + margin.top + a.offset(free, 0., 0.)
                } else if mode.is_inline_tb() {
                    content.y + advance + margin.top
                } else {
                    content.bottom() - advance - size.height - margin.bottom
                };
                layout.location.y = y - base_y;
            }
        }
        let mut order = std::mem::take(&mut self.oof_root);
        order.sort_by_key(|id| self.stacking_key(*id));
        self.oof_root = order;
        if let Some(root) = self.root {
            for &id in &self.oof_root {
                let owner = self.boxes[id]
                    .node
                    .filter(|_| !self.top_layer.contains(&id))
                    .and_then(|node| {
                        dom.ancestors(node)
                            .filter_map(|el| self.box_of(el))
                            .find(|&p| p != id && self.stacking_key(p).1 && !self.clips_overflow(p))
                    })
                    .unwrap_or(root);
                if owner != id {
                    self.viewport_layers.entry(owner).or_default().push(id);
                }
            }
        }
    }

    /// CSSOM resolved sizes are measured before transforms.
    pub fn used_size(&self, id: BoxId) -> (f32, f32) {
        let style = &self.boxes[id].style;
        let rect = if style.clone_box_sizing() == style::computed_values::box_sizing::T::BorderBox {
            self.border_box(id)
        } else {
            self.content_box(id)
        };
        (rect.width, rect.height)
    }

    /// The border box of a box, in document coordinates (viewport
    /// coordinates for a fixed box).
    pub fn border_box(&self, id: BoxId) -> Rect {
        let b = &self.boxes[id];
        Rect::new(
            b.origin.0,
            b.origin.1,
            b.layout.size.width,
            b.layout.size.height,
        )
    }

    /// The padding box: the border box without its borders.
    pub fn padding_box(&self, id: BoxId) -> Rect {
        let b = &self.boxes[id];
        let border = b.layout.border;
        Rect::new(
            b.origin.0 + border.left,
            b.origin.1 + border.top,
            (b.layout.size.width - border.left - border.right).max(0.0),
            (b.layout.size.height - border.top - border.bottom).max(0.0),
        )
    }

    pub fn content_box(&self, id: BoxId) -> Rect {
        let b = &self.boxes[id];
        let inset = b.layout.border + b.layout.padding;
        Rect::new(
            b.origin.0 + inset.left,
            b.origin.1 + inset.top,
            (b.layout.size.width - inset.left - inset.right).max(0.0),
            (b.layout.size.height - inset.top - inset.bottom).max(0.0),
        )
    }

    /// Whether the box is positioned against the viewport.
    pub fn is_fixed(&self, id: BoxId) -> bool {
        self.boxes[id].positioning == Positioning::Fixed
    }

    /// The nearest ancestor box (the box itself included) that is fixed.
    pub fn fixed_ancestor(&self, id: BoxId) -> Option<BoxId> {
        let mut current = Some(id);
        while let Some(b) = current {
            if self.boxes[b].positioning == Positioning::Fixed {
                return Some(b);
            }
            current = self.boxes[b].parent;
        }
        None
    }

    fn ruby_rects(&self, dom: &Dom, node: NodeId) -> Option<Vec<Rect>> {
        if self.ruby.is_empty() {
            return None;
        }
        let target = if dom.node(node).as_text().is_some() {
            dom.parent(node)?
        } else {
            node
        };
        if !dom.is_html_element(target, "rt") {
            return None;
        }
        let (&base, note) = self.ruby.iter().find(|(_, note)| note.node == target)?;
        let &owner = self.inline_owner.get(base)?;
        let origin = self.content_box(owner);
        let under = note.under;
        let label = self.annotation_text(&note.style, dom.text_content(target).trim(), false);
        let mut rects = Vec::new();
        for line in self.inline_layout(owner)?.lines() {
            for item in line.items() {
                let parley::PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                if node_of_brush(run.style().brush) != base {
                    continue;
                }
                let metrics = run.run().metrics();
                let (dx, dy) = self.inline_offset(
                    dom,
                    owner,
                    target,
                    line.metrics(),
                    metrics.ascent,
                    metrics.descent,
                );
                let r = self
                    .annotation_rect(
                        owner,
                        line.metrics(),
                        &run,
                        &label,
                        run.offset() + run.advance() * 0.5,
                        under,
                    )
                    .translate(origin.x + dx, origin.y + dy);
                rects.extend(self.fragment_rects(owner, r, true));
            }
        }
        Some(rects)
    }

    /// The rectangles a node is rendered in: one per line for text and
    /// inline elements, the border box for anything with a box, none for
    /// what is not rendered.
    pub fn node_rects(&self, dom: &Dom, node: NodeId) -> Vec<Rect> {
        if let Some(id) = self.node_box.get(node) {
            return self.fragment_rects(*id, self.border_box(*id), false);
        }
        if let Some(rects) = self.ruby_rects(dom, node) {
            return rects;
        }
        if let Some(rects) = self.svg_client_rects(node) {
            return rects;
        }
        let Some(&owner) = self.inline_owner.get(node) else {
            return Vec::new();
        };
        if let Some(owners) = self.split_inlines.get(&node) {
            return owners
                .iter()
                .flat_map(|&part| self.rects_in_context(dom, part, node))
                .collect();
        }
        self.rects_in_context(dom, owner, node)
    }

    /// Map DOM UTF-16 offsets to visible clusters. Shaping runs are in
    /// visual order, while the range endpoints use logical text offsets.
    pub fn text_range_rects(&self, dom: &Dom, node: NodeId, start: u32, end: u32) -> Vec<Rect> {
        let Some(&owner) = self.inline_owner.get(node) else {
            return self
                .svg_text_rects(dom, node, start, end)
                .unwrap_or_default();
        };
        self.text_range_ink(dom, node, start, end)
            .into_iter()
            .flat_map(|(_, r)| self.fragment_rects(owner, r, true))
            .collect()
    }

    fn text_units(
        &self,
        dom: &Dom,
        node: NodeId,
        owner: BoxId,
    ) -> Vec<(u32, u32, usize, Rect, bool)> {
        let Some(context) = self.boxes[owner].inline.as_ref() else {
            return Vec::new();
        };
        let Some(text) = dom.node(node).as_text() else {
            return Vec::new();
        };
        let mode = self.boxes[owner].style.writing_mode;
        let mut clusters = Vec::new();
        for (row, line) in context.layout.lines().enumerate() {
            for item in line.items() {
                let parley::PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                if node_of_brush(run.style().brush) != node {
                    continue;
                }
                let rect = self.run_rect(dom, owner, line.metrics(), &run);
                let mut offset = 0.;
                for c in run.run().visual_clusters() {
                    if node_of_brush(c.first_style().brush) != node {
                        continue;
                    }
                    let span = c.text_range();
                    let width = c.advance();
                    let bounds = if mode.is_vertical() {
                        let y = if mode.is_sideways_lr() {
                            rect.bottom() - offset - width
                        } else {
                            rect.y + offset
                        };
                        Rect::new(rect.x, y, rect.width, width)
                    } else {
                        Rect::new(rect.x + offset, rect.y, width, rect.height)
                    };
                    clusters.push((span, row, bounds, c.is_rtl() ^ mode.is_sideways_lr()));
                    offset += width;
                }
            }
        }
        clusters.sort_by_key(|(span, ..)| span.start);
        clusters.dedup_by_key(|(span, ..)| span.start);
        let mut raw = text.chars().peekable();
        let mut cursor = 0u32;
        let mut units = Vec::new();
        for (span, row, rect, reverse) in clusters {
            let Some(shaped) = context.text.get(span) else {
                continue;
            };
            let first = shaped.chars().next();
            if first.is_some_and(|c| !c.is_ascii_whitespace()) {
                while raw.peek().is_some_and(|c| c.is_ascii_whitespace()) {
                    raw.next();
                    cursor += 1;
                }
            }
            let lo = cursor;
            for _ in shaped.chars() {
                if let Some(c) = raw.next() {
                    cursor += c.len_utf16() as u32;
                }
            }
            units.push((lo, cursor, row, rect, reverse));
        }
        units
    }

    /// Move through a text run in visual order. At a bidi boundary the
    /// edge in the paragraph's base direction is the primary caret.
    pub fn visual_caret_step(
        &self,
        dom: &Dom,
        node: NodeId,
        offset: u32,
        right: bool,
    ) -> Option<u32> {
        let owner = *self.inline_owner.get(node)?;
        let style = &self.boxes[owner].style;
        if style.writing_mode.is_vertical() {
            return None;
        }
        let rtl = !style.writing_mode.is_bidi_ltr();
        let mut cells = self.text_units(dom, node, owner);
        cells.sort_by(|a, b| a.2.cmp(&b.2).then(a.3.x.total_cmp(&b.3.x)));
        let mut edges = Vec::new();
        let mut line = None;
        for (start, end, row, _, reverse) in cells {
            let (lo, hi) = if reverse { (end, start) } else { (start, end) };
            if line != Some(row) {
                edges.push(lo);
            } else if rtl == reverse
                && let Some(last) = edges.last_mut()
            {
                *last = lo;
            }
            edges.push(hi);
            line = Some(row);
        }
        let i = edges.iter().position(|v| *v == offset)?;
        edges
            .get(if right { i + 1 } else { i.checked_sub(1)? })
            .copied()
    }

    /// Return the visible text in the selected portion of one node.
    /// A descendant with explicit text selection overrides an ancestor
    /// that disables it. Visibility and skipped content are independent.
    pub fn selected_text(&self, dom: &Dom, node: NodeId, start: u32, end: u32) -> Option<String> {
        use style::values::computed::{ContentVisibility, UserSelect};
        let owner = *self.inline_owner.get(node)?;
        let mut selectable = None;
        let mut visible = None;
        for ancestor in dom.ancestors(node) {
            let Some(s) = self
                .box_of(ancestor)
                .map(|id| self.get(id).style.as_ref())
                .or_else(|| self.inline_style(ancestor).map(|s| s.as_ref()))
            else {
                continue;
            };
            if s.clone_content_visibility() == ContentVisibility::Hidden {
                return None;
            }
            visible.get_or_insert(
                s.get_inherited_box().visibility == style::computed_values::visibility::T::Visible,
            );
            if selectable.is_none() && s.clone_user_select() != UserSelect::Auto {
                selectable = Some(s.clone_user_select() != UserSelect::None);
            }
        }
        if visible == Some(false) || selectable == Some(false) {
            return None;
        }
        let raw = dom.node(node).as_text()?;
        let text = raw.encode_utf16().collect::<Vec<_>>();
        let mut output = String::new();
        for (lo, hi, _, _, _) in self.text_units(dom, node, owner) {
            if hi <= start || lo >= end {
                continue;
            }
            let part = &text[lo.max(start) as usize..hi.min(end) as usize];
            output.push_str(&String::from_utf16_lossy(part));
        }
        Some(output)
    }

    /// Compare the leading and trailing edges in physical space. This
    /// keeps caret hit testing consistent with measured Range fragments.
    pub fn nearest_text_offset(
        &self,
        dom: &Dom,
        node: NodeId,
        x: f32,
        y: f32,
    ) -> Option<(u32, f32)> {
        let owner = *self.inline_owner.get(node)?;
        let vertical = self.boxes[owner].style.writing_mode.is_vertical();
        let mut best = None;
        for (lo, hi, _, rect, reverse) in self.text_units(dom, node, owner) {
            for r in self.fragment_rects(owner, rect, true) {
                let (start, end, cross) = if vertical {
                    (r.y, r.bottom(), x - x.clamp(r.x, r.right()))
                } else {
                    (r.x, r.right(), y - y.clamp(r.y, r.bottom()))
                };
                let point = if vertical { y } else { x };
                let trailing = point >= (start + end) * 0.5;
                let delta = if trailing { end - point } else { start - point };
                let score = delta * delta + cross * cross;
                if best.is_none_or(|(_, prior)| score < prior) {
                    best = Some((if trailing ^ reverse { hi } else { lo }, score));
                }
            }
        }
        best
    }

    /// Continuous coordinates before fragment translation and CSS transforms.
    pub fn text_range_ink(
        &self,
        dom: &Dom,
        node: NodeId,
        start: u32,
        end: u32,
    ) -> Vec<(BoxId, Rect)> {
        let Some(&owner) = self.inline_owner.get(node) else {
            return Vec::new();
        };
        let mode = self.boxes[owner].style.writing_mode;
        let mut lines: Vec<(usize, bool, Rect)> = Vec::new();
        let mut caret = None;
        for (lo, cursor, row, rect, reverse) in self.text_units(dom, node, owner) {
            let edge = |trailing: bool| {
                if mode.is_vertical() {
                    Rect::new(
                        rect.x,
                        if reverse ^ trailing {
                            rect.bottom()
                        } else {
                            rect.y
                        },
                        rect.width,
                        0.,
                    )
                } else {
                    Rect::new(
                        if reverse ^ trailing {
                            rect.right()
                        } else {
                            rect.x
                        },
                        rect.y,
                        0.,
                        rect.height,
                    )
                }
            };
            if end <= lo {
                if caret.is_none() || start == lo {
                    caret = Some(edge(false));
                }
                break;
            }
            if start >= cursor {
                caret = Some(edge(true));
                continue;
            }
            // A boundary within a surrogate pair or a typographic cluster
            // includes that unit in its entirety.
            if let Some((last, rtl, bounds)) = lines.last_mut()
                && *last == row
                && *rtl == reverse
            {
                *bounds = bounds.union(&rect);
            } else {
                lines.push((row, reverse, rect));
            }
        }
        if lines.is_empty()
            && let Some(caret) = caret
        {
            lines.push((0, false, caret));
        }
        lines.into_iter().map(|(_, _, r)| (owner, r)).collect()
    }

    fn rects_in_context(&self, dom: &Dom, owner: BoxId, node: NodeId) -> Vec<Rect> {
        let fragments = self.inline_fragments(dom, owner, node);
        let count = fragments.len();
        fragments
            .into_iter()
            .enumerate()
            .flat_map(|(i, r)| {
                let rect = if dom.is_element(node) {
                    self.inline_edges(owner, node, r, i == 0, i + 1 == count).0
                } else {
                    r
                };
                self.fragment_rects(owner, rect, true)
            })
            .collect()
    }

    /// The smallest rectangle around everything a node is rendered in.
    pub fn bounding_rect(&self, dom: &Dom, node: NodeId) -> Option<Rect> {
        self.node_rects(dom, node)
            .into_iter()
            .reduce(|a, b| a.union(&b))
    }

    /// Whether `node` is `ancestor` or inside it.
    fn within(dom: &Dom, node: NodeId, ancestor: NodeId) -> bool {
        node == ancestor || dom.ancestors(node).any(|a| a == ancestor)
    }

    /// The ascent and descent of an inline node's first font, in CSS
    /// pixels: the height of its box on a line.
    fn inline_content_area(&self, node: NodeId, owner: BoxId) -> (f32, f32) {
        let style = self
            .inline_style(node)
            .cloned()
            .unwrap_or_else(|| self.boxes[owner].style.clone());
        let font = style.get_font();
        let size = font.font_size.used_size.0.px();
        let metrics = {
            let mut fonts = self.fonts.lock().unwrap_or_else(|e| e.into_inner());
            catpaw_style::fonts::first_metrics(&mut fonts, font, size)
        };
        match metrics {
            Some(m) => (m.ascent, m.descent),
            None => (size * 0.8, size * 0.2),
        }
    }

    /// Physical offset shared by text paint, client rects and hit testing.
    /// Relative positioning moves the fragment after the line is broken.
    pub fn inline_offset(
        &self,
        dom: &Dom,
        owner: BoxId,
        node: NodeId,
        line: &parley::layout::LineMetrics,
        ascent: f32,
        descent: f32,
    ) -> (f32, f32) {
        use style::values::generics::box_::{BaselineShift, BaselineShiftKeyword as K};
        use style::values::specified::box_::AlignmentBaseline;
        use taffy::{CoreStyle, MaybeResolve};
        let root = self.element_of(owner);
        let mode = self.boxes[owner].style.writing_mode;
        let mut current = if dom.is_element(node) {
            Some(node)
        } else {
            dom.parent_element(node)
        };
        let (mut x, mut y, mut shift) = (0., 0., 0.);
        while let Some(n) = current {
            if Some(n) == root {
                break;
            }
            let Some(style) = self.inline_style(n) else {
                break;
            };
            if style.get_box().position == style::computed_values::position::T::Relative {
                let offsets = stylo_taffy::TaffyStyloStyle::from(&**style).inset();
                let content = self.content_box(owner);
                let relative = |start: taffy::LengthPercentageAuto,
                                end: taffy::LengthPercentageAuto,
                                basis: f32| {
                    start
                        .maybe_resolve(Some(basis), crate::resolve_calc_value)
                        .or_else(|| {
                            end.maybe_resolve(Some(basis), crate::resolve_calc_value)
                                .map(|n| -n)
                        })
                        .unwrap_or(0.)
                };
                x += relative(offsets.left, offsets.right, content.width);
                y += relative(offsets.top, offsets.bottom, content.height);
            }
            let em = style.get_font().font_size.used_size.0.px();
            let offset = match style.clone_baseline_shift() {
                BaselineShift::Length(v) => -v
                    .resolve(style::values::computed::Length::new(
                        crate::construct::line_height_px(style),
                    ))
                    .px(),
                BaselineShift::Keyword(K::Sub) => em * 0.2,
                BaselineShift::Keyword(K::Super) => -em * 0.34,
                BaselineShift::Keyword(K::Top) => line.block_min_coord + ascent - line.baseline,
                BaselineShift::Keyword(K::Center) => {
                    (line.block_max_coord + line.block_min_coord + ascent - descent) * 0.5
                        - line.baseline
                }
                BaselineShift::Keyword(K::Bottom) => line.block_max_coord - descent - line.baseline,
            };
            // The containing line already includes any added height caused
            // by raised and lowered text. Reusing that height as the parent's
            // ascent would shift the same fragment a second time.
            let alignment = match style.clone_alignment_baseline() {
                AlignmentBaseline::Baseline => 0.,
                _ => self.boxes[owner]
                    .inline
                    .as_ref()
                    .and_then(|ic| ic.ops.shifts.as_ref())
                    .and_then(|shifts| shifts.get(&n))
                    .copied()
                    .unwrap_or(0.),
            };
            shift += offset - alignment;
            current = dom.parent_element(n);
        }
        if mode.is_vertical_rl() {
            x -= shift;
        } else if mode.is_vertical() {
            x += shift;
        } else {
            y += shift;
        }
        (x, y)
    }

    /// A Parley line is expressed in logical coordinates. Text measurement,
    /// decoration and pointer targeting all project it into the same box.
    pub fn run_rect(
        &self,
        dom: &Dom,
        owner: BoxId,
        line: &parley::layout::LineMetrics,
        run: &parley::layout::GlyphRun<'_, catpaw_text::Brush>,
    ) -> Rect {
        let mode = self.boxes[owner].style.writing_mode;
        let origin = self.content_box(owner);
        let metrics = run.run().metrics();
        let node = node_of_brush(run.style().brush);
        let (dx, dy) = self.inline_offset(dom, owner, node, line, metrics.ascent, metrics.descent);
        let extent = metrics.ascent + metrics.descent;
        let left = run.offset();
        let top = run.baseline() - metrics.ascent;
        let r = if mode.is_vertical() {
            let x = if mode.is_vertical_rl() {
                origin.width - top - extent
            } else {
                line.block_min_coord + line.block_max_coord - run.baseline() - metrics.descent
            };
            if mode.is_sideways_lr() {
                Rect::new(
                    top,
                    origin.height - left - run.advance(),
                    extent,
                    run.advance(),
                )
            } else {
                Rect::new(x, left, extent, run.advance())
            }
        } else {
            Rect::new(left, top, run.advance(), extent)
        };
        r.translate(origin.x + dx, origin.y + dy)
    }

    /// Border and padding boxes for one slice of a fragmented inline.
    /// Only the outermost fragments own inline-start and inline-end edges.
    pub fn inline_edges(
        &self,
        id: BoxId,
        node: NodeId,
        rect: Rect,
        first: bool,
        last: bool,
    ) -> (Rect, Rect) {
        use taffy::{CoreStyle, ResolveOrZero};
        let Some(style) = self.inline_style(node) else {
            return (rect, rect);
        };
        let (first, last) = if let Some(parts) = self.split_inlines.get(&node) {
            (
                first && parts.first() == Some(&id),
                last && parts.last() == Some(&id),
            )
        } else {
            (first, last)
        };
        let context = self.content_box(id);
        let mode = style.writing_mode;
        let basis = Some(if mode.is_vertical() {
            context.height
        } else {
            context.width
        });
        let s = stylo_taffy::TaffyStyloStyle::from(&**style);
        let expand = |r: Rect, mut edges: taffy::Rect<f32>| {
            if mode.is_vertical() {
                if !(if mode.is_inline_tb() { first } else { last }) {
                    edges.top = 0.;
                }
                if !(if mode.is_inline_tb() { last } else { first }) {
                    edges.bottom = 0.;
                }
            } else {
                if !(if mode.is_bidi_ltr() { first } else { last }) {
                    edges.left = 0.;
                }
                if !(if mode.is_bidi_ltr() { last } else { first }) {
                    edges.right = 0.;
                }
            }
            Rect::new(
                r.x - edges.left,
                r.y - edges.top,
                r.width + edges.left + edges.right,
                r.height + edges.top + edges.bottom,
            )
        };
        let padding = expand(
            rect,
            s.padding()
                .resolve_or_zero(basis, crate::resolve_calc_value),
        );
        (
            expand(
                padding,
                s.border().resolve_or_zero(basis, crate::resolve_calc_value),
            ),
            padding,
        )
    }

    /// The line fragments of an inline node in the context `owner`.
    fn inline_fragments(&self, dom: &Dom, owner: BoxId, node: NodeId) -> Vec<Rect> {
        let b = &self.boxes[owner];
        let Some(context) = &b.inline else {
            return Vec::new();
        };
        let origin_x = b.origin.0 + b.layout.border.left + b.layout.padding.left;
        let origin_y = b.origin.1 + b.layout.border.top + b.layout.padding.top;
        let mut rects = Vec::new();
        for line in context.layout.lines() {
            let mut line_rect: Option<Rect> = None;
            for item in line.items() {
                match item {
                    parley::PositionedLayoutItem::GlyphRun(run) => {
                        let brush = run.style().brush;
                        if !Self::within(dom, node_of_brush(brush), node) {
                            continue;
                        }
                        let rect = self.run_rect(dom, owner, line.metrics(), &run);
                        line_rect = Some(line_rect.map_or(rect, |r| r.union(&rect)));
                    }
                    parley::PositionedLayoutItem::InlineBox(inline_box) => {
                        let child = BoxId::from_taffy(taffy::NodeId::from(inline_box.id));
                        let Some(child_node) = self.boxes.get(child).and_then(|c| c.node) else {
                            continue;
                        };
                        if child_node != node && Self::within(dom, child_node, node) {
                            // An atomic child widens the inline's fragment
                            // but does not heighten it: the inline's box is
                            // its own font's content area on the baseline.
                            let child_rect = self.border_box(child);
                            let (ascent, descent) = self.inline_content_area(node, owner);
                            let baseline = origin_y + line.metrics().baseline;
                            let rect = Rect::new(
                                child_rect.x,
                                baseline - ascent,
                                child_rect.width,
                                ascent + descent,
                            );
                            line_rect = Some(line_rect.map_or(rect, |r| r.union(&rect)));
                        }
                    }
                }
            }
            if let Some(rect) = line_rect {
                rects.push(rect);
            }
        }
        if rects.is_empty() && dom.is_element(node) {
            // An inline element with nothing in it still has a place: a
            // point at the start of the line it would be on.
            let y = context
                .layout
                .lines()
                .next()
                .map_or(origin_y, |line| origin_y + line.metrics().block_min_coord);
            rects.push(Rect::new(origin_x, y, 0.0, 0.0));
        }
        rects
    }

    /// Physical directions in which overflow precedes the scroll origin.
    /// CSSOM reports negative offsets on these axes.
    pub fn scroll_reversed(&self, id: BoxId) -> [bool; 2] {
        use style::computed_values::{flex_direction::T as Direction, flex_wrap::T as Wrap};
        let b = &self.boxes[id];
        let mode = b.style.writing_mode;
        let mut inline = if mode.is_vertical() {
            !mode.is_inline_tb()
        } else {
            !mode.is_bidi_ltr()
        };
        let mut block = mode.is_vertical_rl();
        if b.kind == BoxKind::Flex {
            let pos = b.style.get_position();
            let (main, cross) =
                if matches!(pos.flex_direction, Direction::Row | Direction::RowReverse) {
                    (&mut inline, &mut block)
                } else {
                    (&mut block, &mut inline)
                };
            *main ^= matches!(
                pos.flex_direction,
                Direction::RowReverse | Direction::ColumnReverse
            );
            *cross ^= pos.flex_wrap.contains(Wrap::WRAP_REVERSE);
        }
        if mode.is_vertical() {
            [block, inline]
        } else {
            [inline, block]
        }
    }

    pub fn smooth_scroll(&self, id: BoxId) -> bool {
        self.boxes[id].style.clone_scroll_behavior()
            == style::computed_values::scroll_behavior::T::Smooth
    }

    pub fn clamp_scroll(&self, id: BoxId, goal: (f32, f32), max: (f32, f32)) -> (f32, f32) {
        let [x, y] = self.scroll_reversed(id);
        let bounded = |v: f32, extent: f32, reverse: bool| {
            if reverse {
                v.clamp(-extent, 0.)
            } else {
                v.clamp(0., extent)
            }
        };
        (bounded(goal.0, max.0, x), bounded(goal.1, max.1, y))
    }

    /// Accumulate transforms in the queried scrollport's coordinate
    /// system. Keep the matrix until the last step so nested rotations
    /// do not repeatedly expand axis-aligned rectangles.
    fn transformed_extents(&self, id: BoxId, mut visit: impl FnMut(Rect)) {
        use crate::projection::Projection;
        if !self.transformed_branches.contains(&id) {
            return;
        }
        let mut stack = vec![(id, None::<Projection>, false, false)];
        while let Some((parent, outer, hide_x, hide_y)) = stack.pop() {
            for &child in &self.boxes[parent].children {
                let b = &self.boxes[child];
                if b.positioning == Positioning::Fixed
                    || !self.transformed_branches.contains(&child)
                {
                    continue;
                }
                let (clip_x, clip_y) = self.clip_axes(child);
                let mut projection = outer;
                if let Some(local) = self.local_projection(child) {
                    let matrix = outer.map_or(local, |m| local.then(m));
                    projection = Some(matrix);
                    let mut r = self.border_box(child);
                    let overflow = b.layout.scrollable_overflow_rect;
                    if !clip_x {
                        r.width = r.width.max(b.layout.border.left + overflow.right);
                    }
                    if !clip_y {
                        r.height = r.height.max(b.layout.border.top + overflow.bottom);
                    }
                    if r.width > 0. && r.height > 0. {
                        let mut projected = matrix.bounds(r);
                        if hide_x {
                            projected.x = self.padding_box(id).x;
                            projected.width = 0.;
                        }
                        if hide_y {
                            projected.y = self.padding_box(id).y;
                            projected.height = 0.;
                        }
                        visit(projected);
                    }
                }
                if !(clip_x && clip_y) && !b.children.is_empty() {
                    stack.push((child, projection, hide_x || clip_x, hide_y || clip_y));
                }
            }
        }
    }

    /// Scrolled padding area for backgrounds attached to the contents.
    pub fn local_background_area(&self, id: BoxId) -> Rect {
        let metrics = self.scroll_metrics(id);
        let (x, y) = self.boxes[id]
            .node
            .and_then(|n| self.scroll_offsets.get(&n).copied())
            .unwrap_or_default();
        let [rx, ry] = self.scroll_reversed(id);
        let client = metrics.client;
        let left = if rx {
            client.right() - metrics.scroll_width
        } else {
            client.x
        };
        let top = if ry {
            client.bottom() - metrics.scroll_height
        } else {
            client.y
        };
        Rect::new(
            left - x,
            top - y,
            metrics.scroll_width,
            metrics.scroll_height,
        )
    }

    /// The scroll geometry of a box: its padding box and how far its
    /// content reaches.
    pub fn scroll_metrics(&self, id: BoxId) -> ScrollMetrics {
        let client = self.padding_box(id);
        let b = &self.boxes[id];
        let inset = b.layout.border + b.layout.padding;
        let scroll = b
            .node
            .and_then(|n| self.scroll_offsets.get(&n).copied())
            .unwrap_or((0.0, 0.0));
        // Content extent relative to the padding box origin, as if unscrolled.
        let mut right = client.width;
        let mut bottom = client.height;
        if let Some(context) = &b.inline {
            // Scroll extents are measured inside the border.
            let (w, h) = if b.style.writing_mode.is_vertical() {
                (context.height, context.layout.full_width())
            } else {
                (context.layout.full_width(), context.height)
            };
            right = right.max(w + b.layout.padding.left + b.layout.padding.right);
            bottom = bottom.max(h + b.layout.padding.top + b.layout.padding.bottom);
        }
        // The children's margin boxes, and what each shows past its own
        // box without clipping it (a child of fixed height whose content
        // runs on): layout measured that from the child's padding box.
        let [reverse_x, reverse_y] = self.scroll_reversed(id);
        let mut children_right = f32::NEG_INFINITY;
        let mut children_bottom = f32::NEG_INFINITY;
        for child in &b.children {
            let c = &self.boxes[*child];
            if c.positioning == Positioning::Fixed || self.rendered_legend(id) == Some(*child) {
                continue;
            }
            let rel_x = c.origin.0 + scroll.0 - client.x;
            let rel_y = c.origin.1 + scroll.1 - client.y;
            let mut end_x = rel_x + c.layout.size.width + c.layout.margin.right;
            let mut end_y = rel_y + c.layout.size.height + c.layout.margin.bottom;
            // Negative margins can pull the margin edge inside the border.
            // The border edge still contributes to scrollable overflow, but
            // end padding is added only to the in-flow margin extent.
            right = right.max(if reverse_x {
                client.width - rel_x
            } else {
                rel_x + c.layout.size.width
            });
            bottom = bottom.max(if reverse_y {
                client.height - rel_y
            } else {
                rel_y + c.layout.size.height
            });
            let (clip_x, clip_y) = self.clip_axes(*child);
            if !clip_x || !clip_y {
                let overflow = c.layout.scrollable_overflow_rect;
                let past_x = rel_x + c.layout.border.left + overflow.right;
                let past_y = rel_y + c.layout.border.top + overflow.bottom;
                if !clip_x && past_x > rel_x + c.layout.size.width {
                    end_x = end_x.max(past_x);
                }
                if !clip_y && past_y > rel_y + c.layout.size.height {
                    end_y = end_y.max(past_y);
                }
            }
            if reverse_x {
                let mut lo = rel_x - c.layout.margin.left;
                if !clip_x && c.layout.border.left + c.layout.scrollable_overflow_rect.left < 0. {
                    lo = lo
                        .min(rel_x + c.layout.border.left + c.layout.scrollable_overflow_rect.left);
                }
                end_x = client.width - lo;
            }
            if reverse_y {
                let mut lo = rel_y - c.layout.margin.top;
                if !clip_y && c.layout.border.top + c.layout.scrollable_overflow_rect.top < 0. {
                    lo =
                        lo.min(rel_y + c.layout.border.top + c.layout.scrollable_overflow_rect.top);
                }
                end_y = client.height - lo;
            }
            children_right = children_right.max(end_x);
            children_bottom = children_bottom.max(end_y);
        }
        self.transformed_extents(id, |r| {
            let r = r.translate(scroll.0, scroll.1);
            let x = if reverse_x {
                client.right() - r.x
            } else {
                r.right() - client.x
            };
            let y = if reverse_y {
                client.bottom() - r.y
            } else {
                r.bottom() - client.y
            };
            // A box wholly outside either scrollable half-plane is unreachable.
            if (x > 0. || r.width == 0.) && (y > 0. || r.height == 0.) {
                if r.width > 0. {
                    children_right = children_right.max(x);
                }
                if r.height > 0. {
                    children_bottom = children_bottom.max(y);
                }
            }
        });
        // A scroll container's content reaches its end padding past the
        // last box (CSS Overflow 3), so that scrolling to the end shows it.
        let style = b.style.get_box();
        let scrolls =
            |o: Overflow| matches!(o, Overflow::Hidden | Overflow::Scroll | Overflow::Auto);
        let padding = if scrolls(style.overflow_x) || scrolls(style.overflow_y) {
            b.layout.padding
        } else {
            taffy::Rect::zero()
        };
        right = right.max(
            children_right
                + if reverse_x {
                    padding.left
                } else {
                    padding.right
                },
        );
        bottom = bottom.max(
            children_bottom
                + if reverse_y {
                    padding.top
                } else {
                    padding.bottom
                },
        );
        if !self.columns(id).is_empty() {
            right = client.width;
            bottom = client.height;
            for column in self.columns(id) {
                right = right.max(
                    inset.left + column.destination.right() + padding.right - b.layout.border.left,
                );
                bottom = bottom.max(
                    inset.top + column.destination.bottom() + padding.bottom - b.layout.border.top,
                );
            }
        }
        ScrollMetrics {
            client,
            scroll_width: right.max(0.0),
            scroll_height: bottom.max(0.0),
        }
    }

    /// CSSOM View checkVisibility. An empty box still counts, but
    /// display:contents and descendants of a skipped subtree have no box.
    pub fn check_visibility(
        &self,
        dom: &Dom,
        node: NodeId,
        opacity: bool,
        visibility: bool,
    ) -> bool {
        let style_for = |n| {
            self.box_of(n)
                .map(|id| &self.boxes[id].style)
                .or_else(|| self.inline_style(n))
        };
        let Some(style) = style_for(node) else {
            return false;
        };
        if visibility
            && style.get_inherited_box().visibility
                != style::computed_values::visibility::T::Visible
        {
            return false;
        }
        if opacity
            && std::iter::once(node)
                .chain(dom.ancestors(node))
                .any(|n| style_for(n).is_some_and(|s| s.clone_opacity() == 0.))
        {
            return false;
        }
        true
    }

    /// The legacy clip rectangle is relative to the border box and
    /// applies only to absolutely positioned boxes, including fixed ones.
    pub fn legacy_clip(&self, id: BoxId) -> Option<Rect> {
        use style::values::computed::{ClipRectOrAuto, LengthOrAuto};
        let b = &self.boxes[id];
        if !matches!(b.positioning, Positioning::Absolute | Positioning::Fixed) {
            return None;
        }
        let ClipRectOrAuto::Rect(rect) = b.style.clone_clip() else {
            return None;
        };
        let bounds = self.border_box(id);
        let edge = |value: LengthOrAuto, auto: f32| match value {
            LengthOrAuto::LengthPercentage(length) => length.px(),
            LengthOrAuto::Auto => auto,
        };
        let left = edge(rect.left, 0.);
        let top = edge(rect.top, 0.);
        Some(Rect::new(
            bounds.x + left,
            bounds.y + top,
            (edge(rect.right, bounds.width) - left).max(0.),
            (edge(rect.bottom, bounds.height) - top).max(0.),
        ))
    }

    /// Whether the box clips or scrolls its overflow.
    pub fn clips_overflow(&self, id: BoxId) -> bool {
        let (x, y) = self.clip_axes(id);
        x || y
    }

    /// Overflow may be visible on one axis while the other uses clip.
    pub fn clip_axes(&self, id: BoxId) -> (bool, bool) {
        if self.propagated_body == Some(id) {
            return (false, false);
        }
        let style = &self.boxes[id].style;
        let overflow = style.get_box();
        let contained = paint_contained(style);
        (
            contained || overflow.overflow_x != Overflow::Visible,
            contained || overflow.overflow_y != Overflow::Visible,
        )
    }

    /// Whether the box is a scroll container.
    pub fn is_scroll_container(&self, id: BoxId) -> bool {
        if self.propagated_body == Some(id) {
            return false;
        }
        let overflow = &self.boxes[id].style.get_box();
        matches!(
            overflow.overflow_x,
            Overflow::Hidden | Overflow::Scroll | Overflow::Auto
        ) || matches!(
            overflow.overflow_y,
            Overflow::Hidden | Overflow::Scroll | Overflow::Auto
        )
    }

    /// The element under a point given in document coordinates, with the
    /// window's scroll position for fixed boxes.
    pub fn hit_test(
        &self,
        dom: &Dom,
        x: f32,
        y: f32,
        window_scroll: (f32, f32),
    ) -> Option<HitTarget> {
        let root = self.root?;
        self.hit_box(dom, root, x, y, window_scroll, &mut |_| true)
            .or_else(|| {
                // The root element's background covers the viewport, so a
                // point on bare canvas still hits it.
                let viewport = Rect::new(
                    window_scroll.0,
                    window_scroll.1,
                    self.viewport.width,
                    self.viewport.height,
                );
                viewport
                    .contains(x, y)
                    .then_some(())
                    .and(self.boxes[root].node)
            })
            .map(|element| {
                let element = dom
                    .modal()
                    .filter(|&modal| !dom.shadow_contains(modal, element))
                    .unwrap_or(element);
                let element = if dom.inert(element) {
                    self.boxes[root].node.unwrap_or(element)
                } else {
                    element
                };
                HitTarget { element }
            })
    }

    /// Walk the same clipped, projected paint order as pointer input,
    /// continuing past the frontmost box to collect obscured elements.
    pub fn hit_stack(&self, dom: &Dom, x: f32, y: f32, window_scroll: (f32, f32)) -> Vec<NodeId> {
        let Some(root) = self.root else {
            return Vec::new();
        };
        let modal = dom.modal();
        let mut hits = Vec::new();
        let mut seen = std::collections::HashSet::new();
        self.hit_box(dom, root, x, y, window_scroll, &mut |el| {
            if dom.is_element(el)
                && !dom.inert(el)
                && modal.is_none_or(|m| dom.shadow_contains(m, el))
                && seen.insert(el)
            {
                hits.push(el);
            }
            false
        });
        if let Some(node) = self.boxes[root].node
            && seen.insert(node)
        {
            hits.push(node);
        }
        hits
    }

    /// Resolve percentage corner radii relative to the border box and
    /// scale opposing pairs together when they would overlap.
    fn inside_corners(&self, id: BoxId, rect: Rect, x: f32, y: f32) -> bool {
        use style::values::computed::Length;
        let border = self.get(id).style.get_border();
        let radii = [
            &border.border_top_left_radius,
            &border.border_top_right_radius,
            &border.border_bottom_right_radius,
            &border.border_bottom_left_radius,
        ]
        .map(|r| {
            (
                r.0.width().0.resolve(Length::new(rect.width)).px(),
                r.0.height().0.resolve(Length::new(rect.height)).px(),
            )
        });
        let factor = [
            (rect.width, radii[0].0 + radii[1].0),
            (rect.width, radii[2].0 + radii[3].0),
            (rect.height, radii[0].1 + radii[3].1),
            (rect.height, radii[1].1 + radii[2].1),
        ]
        .into_iter()
        .filter(|(_, sum)| *sum > 0.)
        .fold(1_f32, |f, (span, total)| f.min(span / total));
        let corners = [
            (x - rect.x, y - rect.y),
            (rect.right() - x, y - rect.y),
            (rect.right() - x, rect.bottom() - y),
            (x - rect.x, rect.bottom() - y),
        ];
        for ((rx, ry), (dx, dy)) in radii.iter().zip(corners) {
            let (a, b) = (*rx * factor, *ry * factor);
            if a > 0. && b > 0. && dx < a && dy < b && (1. - dx / a).hypot(1. - dy / b) > 1. {
                return false;
            }
        }
        true
    }

    fn image_area(dom: &Dom, image: NodeId, x: f32, y: f32) -> Option<NodeId> {
        let name = dom
            .attr(image, "usemap")?
            .strip_prefix('#')
            .filter(|s| !s.is_empty())?;
        let map = dom
            .descendants(dom.root_of(image))
            .find(|&n| dom.is_html_element(n, "map") && dom.attr(n, "name") == Some(name))?;
        dom.descendants(map)
            .filter(|&id| dom.is_html_element(id, "area"))
            .find(|&id| {
                let coords = dom
                    .attr(id, "coords")
                    .unwrap_or_default()
                    .split(|c: char| c == ',' || c.is_ascii_whitespace())
                    .filter(|s| !s.is_empty())
                    .map(|n| n.parse::<f32>())
                    .collect::<Result<Vec<_>, _>>();
                let Ok(c) = coords else {
                    return false;
                };
                match dom
                    .attr(id, "shape")
                    .unwrap_or("rect")
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "default" => true,
                    "circle" | "circ" => {
                        c.len() >= 3 && c[2] > 0. && (x - c[0]).hypot(y - c[1]) <= c[2]
                    }
                    "poly" | "polygon" => {
                        if c.len() < 6 {
                            return false;
                        }
                        let mut inside = false;
                        let mut prev = c.chunks_exact(2).next_back().unwrap();
                        for p in c.chunks_exact(2) {
                            if (p[1] > y) != (prev[1] > y)
                                && x < (prev[0] - p[0]) * (y - p[1]) / (prev[1] - p[1]) + p[0]
                            {
                                inside = !inside;
                            }
                            prev = p;
                        }
                        inside
                    }
                    _ => {
                        c.len() >= 4
                            && x >= c[0].min(c[2])
                            && x <= c[0].max(c[2])
                            && y >= c[1].min(c[3])
                            && y <= c[1].max(c[3])
                    }
                }
            })
    }

    fn hit_box(
        &self,
        dom: &Dom,
        id: BoxId,
        x: f32,
        y: f32,
        window_scroll: (f32, f32),
        emit: &mut impl FnMut(NodeId) -> bool,
    ) -> Option<NodeId> {
        if self.anchor_hidden(id) {
            return None;
        }
        let b = &self.boxes[id];
        let (px, py) = if b.positioning == Positioning::Fixed {
            (x - window_scroll.0, y - window_scroll.1)
        } else {
            (x, y)
        };
        let projection = self.local_projection(id);
        let hidden = projection.is_some_and(|p| p.hidden);
        let (px, py) = if let Some(matrix) = projection {
            if hidden && !self.separate_backface_children(id) {
                return None;
            }
            matrix.inverse()?.map(px, py)?
        } else {
            (px, py)
        };
        let rect = self.border_box(id);
        if self
            .legacy_clip(id)
            .is_some_and(|clip| !clip.contains(px, py))
        {
            return None;
        }
        if !self.point_in_css_clip(dom, id, rect, px, py) {
            return None;
        }
        let inside = rect.contains(px, py) && self.inside_corners(id, rect, px, py);
        if !inside && rect.contains(px, py) && self.clips_overflow(id) {
            return None;
        }
        if !inside {
            let (clip_x, clip_y) = self.clip_axes(id);
            if (clip_x && (px < rect.x || px >= rect.right()))
                || (clip_y && (py < rect.y || py >= rect.bottom()))
            {
                return None;
            }
        }
        let order = self.paint_order(id);
        if !self.columns(id).is_empty() {
            for &child in order.iter().rev() {
                if self.positioned_in_columns(id, child)
                    && let Some(hit) = self.hit_box(dom, child, px, py, (0., 0.), emit)
                {
                    return Some(hit);
                }
            }
        }
        let mut local = None;
        let content = self.content_box(id);
        for column in self.columns(id).iter().rev() {
            let bounds = column.destination.translate(content.x, content.y);
            if if column.vertical {
                px < bounds.x || px >= bounds.right()
            } else {
                py < bounds.y || py >= bounds.bottom()
            } {
                continue;
            }
            let point = (px - column.dx, py - column.dy);
            for &child in order.iter().rev() {
                if !self.positioned_in_columns(id, child)
                    && let Some(hit) = self.hit_box(dom, child, point.0, point.1, (0., 0.), emit)
                {
                    return Some(hit);
                }
            }
            if bounds.contains(px, py) {
                local = Some(point);
            }
        }
        if self.columns(id).is_empty() {
            for child in order.into_iter().rev() {
                if let Some(hit) = self.hit_box(dom, child, px, py, (0.0, 0.0), emit) {
                    return Some(hit);
                }
            }
        }
        let (px, py) = local.unwrap_or((px, py));
        // An SVG viewport is also a container. A descendant may override
        // inherited visibility or select a visibility-independent hit mode.
        if !hidden
            && inside
            && b.kind == BoxKind::Replaced
            && let Some(element) = self.element_of(id)
            && dom.local_name(element).is_some_and(|n| &**n == "svg")
        {
            for shape in self.svg_hits(dom, element, content, px, py) {
                if emit(shape) {
                    return Some(shape);
                }
            }
        }
        // A box that takes no pointer lets it through to what is under it;
        // its children may take it again (above).
        if hidden || !inside || !self.takes_pointer(id) {
            return None;
        }
        if b.kind == BoxKind::InlineRoot
            && let Some(context) = &b.inline
        {
            for line in context.layout.lines() {
                for item in line.items() {
                    if let parley::PositionedLayoutItem::GlyphRun(run) = item {
                        let rect = self.run_rect(dom, id, line.metrics(), &run);
                        if rect.contains(px, py) {
                            let node = node_of_brush(run.style().brush);
                            let mut current = if dom.is_element(node) {
                                Some(node)
                            } else {
                                dom.parent_element(node)
                            };
                            while let Some(el) = current {
                                if self.box_of(el).is_some() {
                                    break;
                                }
                                if self.inline_style(el).is_none_or(|s| {
                                    s.get_inherited_ui().pointer_events != PointerEvents::None
                                        && s.get_inherited_box().visibility
                                            == style::computed_values::visibility::T::Visible
                                }) && emit(el)
                                {
                                    return Some(el);
                                }
                                current = dom.parent_element(el);
                            }
                        }
                    }
                }
            }
        }
        let element = self.element_of(id)?;
        if dom.is_html_element(element, "img")
            && content.contains(px, py)
            && let Some(area) = Self::image_area(dom, element, px - content.x, py - content.y)
            && emit(area)
        {
            return Some(area);
        }
        emit(element).then_some(element)
    }

    /// Whether a pointer can land on the box: not `pointer-events: none`,
    /// and visible.
    fn takes_pointer(&self, id: BoxId) -> bool {
        let style = &self.boxes[id].style;
        style.get_inherited_ui().pointer_events != PointerEvents::None
            && style.get_inherited_box().visibility
                == style::computed_values::visibility::T::Visible
    }

    /// The element a box stands for: its own, or for an anonymous box the
    /// nearest ancestor's.
    pub fn element_of(&self, id: BoxId) -> Option<NodeId> {
        if let Some(&owner) = self.backdrop_owners.get(&id) {
            return Some(owner);
        }
        let mut current = Some(id);
        while let Some(b) = current {
            if let Some(node) = self.boxes[b].node {
                return Some(node);
            }
            current = self.boxes[b].parent;
        }
        None
    }

    /// `offsetParent`: the nearest positioned ancestor element with a box,
    /// else `body`.
    pub fn offset_parent(&self, dom: &Dom, node: NodeId) -> Option<NodeId> {
        let id = self
            .node_box
            .get(node)
            .copied()
            .or_else(|| self.inline_owner.get(node).copied())?;
        if self.boxes[id].positioning == Positioning::Fixed {
            return None;
        }
        let body = dom.child_elements(dom.document()).next().and_then(|html| {
            dom.child_elements(html)
                .find(|e| dom.is_html_element(*e, "body"))
        });
        if Some(node) == body {
            return None;
        }
        let mut current = self.boxes[id].parent;
        // An inline element's own box is the context it is shaped in; its
        // offset parent search starts from that box.
        if !self.node_box.contains_key(node) {
            current = Some(id);
        }
        while let Some(b) = current {
            let bx = &self.boxes[b];
            if let Some(el) = bx.node {
                // A slotted node may be laid out under a shadow ancestor
                // that is outside the node's tree scope.
                if let Some(shadow) = dom.containing_shadow_root(el)
                    && dom.containing_shadow_root(node) != Some(shadow)
                {
                    current = bx.parent;
                    continue;
                }
                if bx.positioning != Positioning::Static
                    || establishes_containing_block(&bx.style)
                    || dom.is_html_element(el, "td")
                    || dom.is_html_element(el, "th")
                    || dom.is_html_element(el, "table")
                {
                    return Some(el);
                }
                if Some(el) == body {
                    return Some(el);
                }
            }
            current = bx.parent;
        }
        body
    }
}
