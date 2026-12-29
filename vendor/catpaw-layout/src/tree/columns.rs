//! Lay out a continuous content flow at column width, then find a set
//! of column boundaries. Geometry, hit testing and paint use the same
//! translations. All rectangles are relative to the content box.
#[path = "parallel.rs"]
mod parallel;

use super::*;
use crate::{Positioning, Rect};
use style::computed_values::{column_fill, column_wrap};
use style::values::computed::{
    BreakBetween, BreakWithin, ColumnCount,
    length::{NonNegativeLengthOrAuto, NonNegativeLengthPercentageOrNormal},
};
use style::values::specified::box_::DisplayInside;

const MAX_COLUMNS: usize = 1024;
const EPS: f32 = 0.001;

#[derive(Clone, Copy, Debug)]
pub struct ColumnFragment {
    pub destination: Rect,
    pub dx: f32,
    pub dy: f32,
    pub vertical: bool,
    /// Position and block size of this set of columns, for rules.
    pub row: usize,
    pub rule_start: f32,
    pub rule_length: f32,
    capacity: f32,
    /// Logical source coordinate before slicing, measured from the
    /// unfragmented content box.
    pub(crate) source_start: f32,
    pub(crate) track_count: usize,
    pub(crate) gutter: f32,
}

#[derive(Default)]
struct Breaks {
    forced: Vec<f32>,
    protected: Vec<(f32, f32)>,
    atomic: Vec<(f32, f32)>,
}

impl Breaks {
    fn interval(&self, start: f32, end: f32) -> Self {
        let first = self.protected.partition_point(|&(lo, _)| lo < start);
        let from = self.forced.partition_point(|&y| y <= start + EPS);
        Self {
            atomic: self
                .atomic
                .iter()
                .copied()
                .filter(|&(a, b)| a >= start && b <= end)
                .map(|(a, b)| (a - start, b - start))
                .collect(),
            forced: self.forced[from..]
                .iter()
                .take_while(|&&v| v < end - EPS)
                .map(|v| v - start)
                .collect(),
            protected: self.protected[first..]
                .iter()
                .take_while(|(lo, _)| *lo < end)
                .map(|&(lo, hi)| (lo - start, (hi - start).min(end - start)))
                .collect(),
        }
    }

    fn finish(&mut self) {
        self.atomic.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Keep disjoint ranges so both starts and ends are ordered.
        let mut merged = Vec::<(f32, f32)>::new();
        for &(lo, hi) in &self.atomic {
            if let Some(last) = merged.last_mut()
                && lo + EPS < last.1
            {
                last.1 = last.1.max(hi);
            } else if hi > lo + EPS {
                merged.push((lo, hi));
            }
        }
        self.atomic = merged;
        self.forced.sort_by(f32::total_cmp);
        self.forced.dedup_by(|a, b| (*a - *b).abs() < EPS);
        self.protected
            .sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)));
    }

    fn split(&self, extent: f32, height: f32, limit: usize) -> Vec<(f32, f32)> {
        let mut start = 0.;
        let mut parts = Vec::new();
        let height = height.max(1.);
        while start + EPS < extent && parts.len() < limit {
            let mut end = (start + height).min(extent);
            let next = self.forced.partition_point(|&y| y <= start + EPS);
            if let Some(&y) = self.forced.get(next).filter(|&&y| y <= end + EPS) {
                end = y.min(extent);
            } else if end + EPS < extent {
                // Move an unbreakable line or avoided block to the next
                // column when possible. Allow oversize boxes to fragment.
                let first = self.protected.partition_point(|&(lo, _)| lo <= start + EPS);
                for &(lo, hi) in &self.protected[first..] {
                    if lo + EPS >= end {
                        break;
                    }
                    if hi > end + EPS && hi - lo <= height + EPS {
                        end = lo;
                        break;
                    }
                }
            }
            // A replaced element, line or independent scrolling box
            // cannot be split. Move it or let it overflow a fresh column.
            let index = self.atomic.partition_point(|(_, hi)| *hi <= start + EPS);
            for &(lo, hi) in &self.atomic[index..] {
                if lo + EPS >= end {
                    break;
                }
                if hi > end + EPS {
                    end = if lo <= start + EPS {
                        hi.min(extent)
                    } else {
                        lo
                    };
                    break;
                }
            }
            if end <= start + EPS {
                break;
            }
            parts.push((start, end));
            start = end;
        }
        parts
    }

    fn balance(&self, extent: f32, count: usize) -> f32 {
        if count <= 1 || extent <= 0. {
            return extent;
        }
        // Forced breaks may require more columns than the specified count.
        let tallest = self
            .protected
            .iter()
            .map(|(s, e)| e - s)
            .fold(0., f32::max)
            .min(extent);
        let mut low = (extent / count as f32).max(tallest).max(1.);
        let mut high = extent.max(low);
        let fits = |height| {
            self.split(extent, height, count)
                .last()
                .is_some_and(|&(_, end)| end + EPS >= extent)
        };
        if fits(low) {
            return low;
        }
        for _ in 0..20 {
            if high - low <= 0.01 {
                break;
            }
            let mid = (low + high) * 0.5;
            if fits(mid) {
                high = mid;
            } else {
                low = mid;
            }
        }
        (high * 64.).round() / 64.
    }
}

impl LayoutTree {
    /// CSS Break 3, section 5.1. An early break inside a container expands
    /// its content to the fragmentainer edge. Reflect the extra space
    /// in both box geometry and line positions before painting.
    pub(crate) fn expand_fragments(&mut self) {
        let containers: Vec<_> = self.column_fragments.keys().copied().collect();
        for id in containers {
            self.fragment_item_container(id);
        }
        for (&container, parts) in &mut self.column_fragments {
            if parts.len() < 2 || parts.iter().any(|p| p.vertical || p.row != 0) {
                continue;
            }
            let mut breaks = Vec::new();
            let mut shift = 0.0;
            let count = parts.len();
            for (i, part) in parts.iter_mut().enumerate() {
                let end = part.destination.bottom() - part.dy;
                part.dy -= shift;
                if i + 1 < count && part.capacity > part.destination.height + EPS {
                    shift += part.capacity - part.destination.height;
                    part.destination.height = part.capacity;
                    breaks.push((end, shift));
                }
            }
            if breaks.is_empty() {
                continue;
            }
            let before = |y: f32| {
                let k = breaks.partition_point(|&(edge, _)| edge <= y + EPS);
                if k == 0 { 0. } else { breaks[k - 1].1 }
            };
            let b = &self.boxes[container];
            let start = -(b.layout.padding.top + b.layout.border.top);
            let mut nodes = vec![(container, start, 0.)];
            while let Some((id, top, offset)) = nodes.pop() {
                let b = &mut self.boxes[id];
                if let Some(inline) = b.inline.as_mut() {
                    let origin = top + b.layout.padding.top + b.layout.border.top;
                    inline.line_inputs = None;
                    inline.kept_lines = false;
                    inline
                        .layout
                        .translate_lines(|y| before(origin + y) - offset);
                    inline.height += before(origin + inline.height - 2. * EPS) - offset;
                }
                let children = b.children.clone();
                for child in children {
                    let c = &mut self.boxes[child];
                    if id == container
                        && matches!(c.positioning, Positioning::Absolute | Positioning::Fixed)
                    {
                        continue;
                    }
                    let lo = top + c.layout.location.y;
                    let hi = lo + c.layout.size.height;
                    let at = before(lo);
                    c.layout.location.y += at - offset;
                    if c.kind == BoxKind::Replaced
                        || c.style.get_column().is_multicol()
                        || c.style.writing_mode.is_vertical()
                    {
                        continue;
                    }
                    let growth = before(hi - 2. * EPS) - at;
                    if growth > EPS && c.style.clone_height().is_auto() {
                        // A definite maximum still caps an auto-sized
                        // fragment. A larger minimum already applied by
                        // layout remains the lower bound.
                        let style = TaffyStyloStyle(&*c.style, self.axes, false, None, None);
                        let extra = if style.box_sizing() == BoxSizing::ContentBox {
                            (c.layout.padding + c.layout.border).sum_axes().height
                        } else {
                            0.
                        };
                        let available = style
                            .max_size()
                            .height
                            .maybe_resolve(None, resolve_calc_value)
                            .map(|limit| (limit + extra - c.layout.size.height).max(0.))
                            .unwrap_or(growth);
                        c.layout.size.height += growth.min(available);
                        c.layout.scrollable_overflow_rect.bottom += growth;
                    }
                    if growth > EPS || !c.children.is_empty() {
                        nodes.push((child, lo, at));
                    }
                }
            }
        }
    }

    pub fn columns(&self, id: BoxId) -> &[ColumnFragment] {
        self.column_fragments
            .get(&id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub(crate) fn fragment_rects(&self, id: BoxId, rect: Rect, inside: bool) -> Vec<Rect> {
        self.flow_rects(id, rect, inside)
            .into_iter()
            .map(|r| self.visual_rect(id, r))
            .collect()
    }

    pub fn offset_rects(&self, id: BoxId) -> Vec<Rect> {
        self.flow_rects(id, self.border_box(id), false)
    }

    pub fn positioned_in_columns(&self, container: BoxId, child: BoxId) -> bool {
        self.boxes[child].parent == Some(container)
            && matches!(
                self.boxes[child].positioning,
                Positioning::Fixed | Positioning::Absolute
            )
    }

    fn flow_rects(&self, id: BoxId, rect: Rect, inside: bool) -> Vec<Rect> {
        let mut rects = vec![rect];
        if self.column_fragments.is_empty() {
            return rects;
        }
        let mut descendant = id;
        let mut ancestor = if inside {
            Some(id)
        } else {
            self.boxes[id].parent
        };
        while let Some(container) = ancestor {
            let slices = self.columns(container);
            if !slices.is_empty() && !self.positioned_in_columns(container, descendant) {
                let content = self.content_box(container);
                let mut result = Vec::new();
                for part in rects {
                    for slice in slices {
                        let target = slice.destination.translate(content.x, content.y);
                        let mut r = part.translate(slice.dx, slice.dy);
                        if slice.vertical {
                            let right = r.right().min(target.right());
                            r.x = r.x.max(target.x);
                            if right <= r.x {
                                continue;
                            }
                            r.width = right - r.x;
                        } else {
                            let bottom = r.bottom().min(target.bottom());
                            r.y = r.y.max(target.y);
                            if bottom <= r.y {
                                continue;
                            }
                            r.height = bottom - r.y;
                        }
                        result.push(r);
                        if result.len() == MAX_COLUMNS {
                            break;
                        }
                    }
                    if result.len() == MAX_COLUMNS {
                        break;
                    }
                }
                rects = result;
            }
            descendant = container;
            ancestor = self.boxes[container].parent;
        }
        rects
    }

    /// A normal-flow container may have zero height while descendants
    /// of a positioned containing block still extend into later columns.
    /// Descend only through overflow that participates in this flow.
    fn flow_extent(&self, root: BoxId, inset: f32) -> f32 {
        let mut bottom = 0.0_f32;
        let mut todo = vec![(root, -inset)];
        while let Some((parent, top)) = todo.pop() {
            for &id in &self.boxes[parent].children {
                let b = &self.boxes[id];
                if parent == root && self.positioned_in_columns(root, id) {
                    continue;
                }
                let y = top + b.layout.location.y;
                bottom = bottom.max(y + b.layout.size.height);
                if !self.clips_overflow(id)
                    && self.columns(id).is_empty()
                    && b.kind != BoxKind::Replaced
                {
                    todo.push((id, y));
                }
            }
        }
        bottom
    }

    /// A forced break on the first or last in-flow child propagates
    /// through the edge of its parent. Parallel flex lines break as a
    /// unit on the row axis, even if the declaring item is shorter.
    fn forced_boundary(&self, root: BoxId, mut node: BoxId, start: bool, mut top: f32) -> f32 {
        let mut edge = if start {
            top
        } else {
            top + self.boxes[node].layout.size.height
        };
        while let Some(parent) = self.boxes[node].parent {
            if parent == root {
                break;
            }
            let b = &self.boxes[parent];
            if !self.columns(parent).is_empty() || self.clips_overflow(parent) {
                break;
            }
            top -= self.boxes[node].layout.location.y;
            let mut flow = b.children.iter().copied().filter(|&id| {
                !matches!(
                    self.boxes[id].positioning,
                    Positioning::Fixed | Positioning::Absolute
                )
            });
            if b.kind == BoxKind::Flex
                && matches!(
                    b.style.get_position().flex_direction,
                    style::computed_values::flex_direction::T::Row
                        | style::computed_values::flex_direction::T::RowReverse
                )
            {
                let line = self.boxes[node].flex_line;
                for id in flow {
                    let item = &self.boxes[id];
                    if item.flex_line != line {
                        continue;
                    }
                    let y = top + item.layout.location.y;
                    edge = if start {
                        edge.min(y - item.layout.margin.top)
                    } else {
                        edge.max(y + item.layout.size.height + item.layout.margin.bottom)
                    };
                }
                break;
            }
            if (if start { flow.next() } else { flow.next_back() }) != Some(node) {
                break;
            }
            edge = if start {
                top
            } else {
                top + b.layout.size.height
            };
            node = parent;
        }
        edge
    }

    fn column_breaks(&self, id: BoxId, offset: f32) -> Breaks {
        let mut result = Breaks::default();
        let mut nodes = vec![(id, -offset)];
        while let Some((node, top)) = nodes.pop() {
            let b = &self.boxes[node];
            let bottom = top + b.layout.size.height;
            if node != id {
                if matches!(b.positioning, Positioning::Fixed | Positioning::Absolute) {
                    continue;
                }
                let force = |v| matches!(v, BreakBetween::Column | BreakBetween::Always);
                for (start, value) in [
                    (true, b.style.clone_break_before()),
                    (false, b.style.clone_break_after()),
                ] {
                    if force(value) {
                        let edge = self.forced_boundary(id, node, start, top);
                        if edge > EPS {
                            result.forced.push(edge);
                        }
                    }
                }
                let decoration = b.layout.border + b.layout.padding;
                let first = decoration.top;
                let last = decoration.bottom;
                if first > 0. {
                    result.protected.push((top, top + first));
                }
                if last > 0. {
                    result.protected.push((bottom - last, bottom));
                }
                let unsplittable = b.kind == BoxKind::Replaced
                    || self.is_scroll_container(node)
                    || b.style.writing_mode.is_vertical()
                        != self.boxes[id].style.writing_mode.is_vertical();
                if unsplittable {
                    result.atomic.push((top, bottom));
                }
                if unsplittable
                    || b.style
                        .clone_contain()
                        .contains(style::values::computed::Contain::SIZE)
                    || matches!(
                        b.style.clone_break_inside(),
                        BreakWithin::Avoid | BreakWithin::AvoidColumn
                    )
                {
                    result.protected.push((top, bottom));
                }
                if !self.columns(node).is_empty() || self.clips_overflow(node) {
                    continue;
                }
            }
            if let Some(inline) = &b.inline {
                let origin = if node == id {
                    0.
                } else {
                    top + b.layout.border.top + b.layout.padding.top
                };
                let count = inline.layout.len();
                let orphans = (b.style.clone_orphans().0 as usize).min(count);
                let widows = (b.style.clone_widows().0 as usize).min(count);
                let mut first = None;
                let mut tail = None;
                for (i, line) in inline.layout.lines().enumerate() {
                    let metrics = line.metrics();
                    let start = origin + metrics.block_min_coord;
                    let end = origin + metrics.block_max_coord;
                    if end > start {
                        result.protected.push((start, end));
                        result.atomic.push((start, end));
                        if i == 0 {
                            first = Some(start);
                        }
                        if i + 1 == orphans
                            && let Some(lo) = first
                        {
                            result.protected.push((lo, end));
                        }
                        if i + widows == count {
                            tail = Some(start);
                        }
                        if i + 1 == count
                            && let Some(lo) = tail
                        {
                            let lo = if orphans + widows > count {
                                first.unwrap_or(lo)
                            } else {
                                lo
                            };
                            result.protected.push((lo, end));
                        }
                    }
                }
            }
            let avoid = |v| matches!(v, BreakBetween::Avoid | BreakBetween::AvoidColumn);
            let mut previous = None;
            for &child in &b.children {
                let item = &self.boxes[child];
                if matches!(item.positioning, Positioning::Fixed | Positioning::Absolute) {
                    continue;
                }
                let lo = top + item.layout.location.y;
                let hi = lo + item.layout.size.height;
                if let Some((prev_start, keep)) = previous
                    && (keep || avoid(item.style.clone_break_before()))
                {
                    result.protected.push((prev_start, hi));
                    // If a box is taller than one column, keep at least
                    // its leading edge with the previous item. The rest
                    // can still fragment internally.
                    if lo > prev_start + EPS
                        && hi > lo + EPS
                        && (b.kind != BoxKind::Flex
                            || matches!(
                                b.style.get_position().flex_direction,
                                style::computed_values::flex_direction::T::Column
                                    | style::computed_values::flex_direction::T::ColumnReverse
                            ))
                    {
                        result.protected.push((prev_start, hi.min(lo + 1.0)));
                    }
                }
                if node != id
                    && b.children.len() == 1
                    && item
                        .style
                        .clone_contain()
                        .contains(style::values::computed::Contain::SIZE)
                {
                    result.protected.push((top, bottom));
                }
                previous = Some((lo, avoid(item.style.clone_break_after())));
                nodes.push((child, lo));
            }
        }
        result.finish();
        result
    }

    // A normal-flow descendant may span through intervening blocks but
    // cannot escape a separate formatting context. Return the new height
    // contribution so following siblings keep their document positions.
    fn collect_spanners(
        &mut self,
        container: BoxId,
        origin: Point<f32>,
        available: f32,
        input: LayoutInput,
        groups: &mut Vec<(f32, f32)>,
        depth: u32,
    ) -> f32 {
        if depth > 128 {
            return 0.;
        }
        let mut displacement = 0.;
        for child in self.boxes[container].children.clone() {
            if self.positioned_in_columns(container, child) {
                continue;
            }
            self.boxes[child].layout.location.y += displacement;
            let item = &self.boxes[child];
            let old = item.layout;
            if item.style.get_box().float.is_floating() {
                continue;
            }
            let margin = old.margin;
            let begin = old.location.y + origin.y;
            if item.style.clone_column_span() != style::computed_values::column_span::T::All {
                if item.kind == BoxKind::Block
                    && item.style.clone_display().inside() == DisplayInside::Flow
                    && !item.style.get_column().is_multicol()
                    && !self.clips_overflow(child)
                    && !crate::query::transformed(&item.style)
                {
                    let start = Point {
                        x: origin.x + old.location.x,
                        y: begin,
                    };
                    let change =
                        self.collect_spanners(child, start, available, input, groups, depth + 1);
                    self.boxes[child].layout.size.height += change;
                    displacement += change;
                }
                continue;
            }
            let full = (available - margin.left - margin.right).max(0.);
            let child_style = self.style_of(child.to_taffy());
            let explicit = child_style
                .size()
                .width
                .maybe_resolve(Some(available), resolve_calc_value);
            let measure = self.compute_child_layout(
                child.to_taffy(),
                LayoutInput {
                    known_dimensions: Size {
                        width: if explicit.is_some() || item.kind == BoxKind::Replaced {
                            None
                        } else {
                            Some(full)
                        },
                        height: None,
                    },
                    known_dimensions_are_definite: Size {
                        width: true,
                        height: false,
                    },
                    parent_size: Size {
                        width: Some(available),
                        height: None,
                    },
                    available_space: Size {
                        width: AvailableSpace::Definite(available),
                        height: AvailableSpace::MaxContent,
                    },
                    sizing_mode: SizingMode::InherentSize,
                    ..input
                },
            );
            self.set_child_layout(
                child,
                Point {
                    x: margin.left - origin.x,
                    y: old.location.y,
                },
                measure.size,
                Some(available),
                margin,
            );
            displacement += measure.size.height - old.size.height;
            let edge = groups.last().map_or(0., |g| g.1);
            let before = (begin - margin.top.max(0.)).max(edge);
            let after = begin + measure.size.height + margin.bottom.max(0.);
            if after >= before {
                groups.push((before, after));
            }
        }
        displacement
    }

    pub(super) fn compute_columns(
        &mut self,
        id: BoxId,
        inputs: LayoutInput,
    ) -> Option<LayoutOutput> {
        let b = &self.boxes[id];
        let style = &*b.style;
        if !matches!(
            style.clone_display().inside(),
            DisplayInside::Flow | DisplayInside::FlowRoot
        ) {
            return None;
        }
        let outer_style = self.style_of(id.to_taffy());
        let padding = outer_style
            .padding()
            .resolve_or_zero(inputs.parent_size.width, resolve_calc_value);
        let border = outer_style
            .border()
            .resolve_or_zero(inputs.parent_size.width, resolve_calc_value);
        let pb = padding + border;
        let edges = pb.sum_axes();
        let adjustment = if outer_style.box_sizing() == BoxSizing::ContentBox {
            edges
        } else {
            Size::ZERO
        };
        let resolved = |v: Size<taffy::LengthPercentageAuto>| {
            v.maybe_resolve(inputs.parent_size, resolve_calc_value)
                .maybe_add(adjustment)
        };
        let min = resolved(outer_style.min_size());
        let max = resolved(outer_style.max_size());
        let specified = inputs
            .known_dimensions
            .or(outer_style
                .size()
                .maybe_resolve(inputs.parent_size, resolve_calc_value)
                .maybe_add(adjustment))
            .maybe_clamp(min, max);
        let outer_width = specified
            .width
            .or(match inputs.available_space.width {
                AvailableSpace::Definite(w) => Some(w.maybe_clamp(min.width, max.width)),
                _ => None,
            })?
            .max(edges.width);
        let available = (outer_width - edges.width).max(0.);
        let gap = match style.clone_column_gap() {
            NonNegativeLengthPercentageOrNormal::Normal => style.clone_font_size().used_size().px(),
            gap => {
                stylo_taffy::convert::gap(&gap).resolve_or_zero(Some(available), resolve_calc_value)
            }
        };
        let requested = match style.clone_column_count() {
            ColumnCount::Auto => MAX_COLUMNS,
            ColumnCount::Integer(n) => n.0.max(1) as usize,
        };
        let count = match style.clone_column_width() {
            NonNegativeLengthOrAuto::Auto if style.clone_column_count().is_auto() => 1,
            NonNegativeLengthOrAuto::Auto => requested,
            NonNegativeLengthOrAuto::LengthPercentage(length) => {
                let fit = ((available + gap) / (length.0.px().max(1.) + gap)).floor() as usize;
                requested.min(fit.max(1))
            }
        }
        .clamp(1, MAX_COLUMNS);
        let width = ((available + gap) / count as f32 - gap).max(0.);
        let auto_fill = style.clone_column_fill() == column_fill::T::Auto;
        let reverse = !style.writing_mode.is_bidi_ltr();
        let axes = self.axes;
        let kind = b.kind;
        let limit = specified
            .height
            .or(max.height)
            .map(|h| (h - edges.height).max(0.));
        let row_size = match style.clone_column_height() {
            NonNegativeLengthOrAuto::Auto => None,
            NonNegativeLengthOrAuto::LengthPercentage(length) => Some(length.0.px()),
        };
        let wrap = match style.clone_column_wrap() {
            column_wrap::T::Auto => row_size.is_some(),
            column_wrap::T::Wrap => true,
            column_wrap::T::Nowrap => false,
        };
        let row_gap = if wrap {
            match style.clone_row_gap() {
                NonNegativeLengthPercentageOrNormal::Normal => {
                    style.clone_font_size().used_size().px()
                }
                gap => stylo_taffy::convert::gap(&gap).resolve_or_zero(limit, resolve_calc_value),
            }
        } else {
            0.
        };
        if inputs.run_mode == RunMode::ComputeSize
            && let Some(h) = specified.height
        {
            return Some(LayoutOutput::from_outer_size(Size {
                width: outer_width,
                height: h.max(edges.height),
            }));
        }
        let mut input = inputs;
        input.sizing_mode = SizingMode::ContentSize;
        input.known_dimensions = Size {
            width: Some(width + edges.width),
            height: None,
        };
        input.known_dimensions_are_definite = Size {
            width: true,
            height: false,
        };
        input.available_space = Size {
            width: AvailableSpace::Definite(width + edges.width),
            height: AvailableSpace::MaxContent,
        };
        input.vertical_margins_are_collapsible = taffy::Line::FALSE;
        input.run_mode = RunMode::PerformLayout;
        let mut output = if kind == BoxKind::InlineRoot {
            self.compute_inline_layout(id, input, None)
        } else {
            compute_block_layout(self, id.to_taffy(), input, None)
        };
        // A spanner interrupts the column flow. Remeasure it at the
        // full inline size, then balance each preceding set independently.
        let mut extent = (output.size.height - edges.height).max(0.);
        let mut groups = Vec::new();
        for &child in &self.boxes[id].children {
            let item = &self.boxes[child];
            if !self.positioned_in_columns(id, child) && !item.style.get_box().float.is_floating() {
                extent = extent.max(item.layout.location.y + item.layout.size.height - pb.top);
            }
        }
        if kind != BoxKind::InlineRoot {
            let origin = Point {
                x: -pb.left,
                y: -pb.top,
            };
            let delta = self.collect_spanners(id, origin, available, input, &mut groups, 0);
            extent = (extent + delta).max(0.);
        }
        if limit.is_some() || row_size.is_some() {
            extent = extent.max(self.flow_extent(id, pb.top));
        }
        let breaks = self.column_breaks(id, pb.top);
        let mut cursor = 0.;
        let mut row_top = 0.;
        let mut placements = Vec::new();
        let mut advance = available;
        let mut set = 0;
        let mut band_top = 0.0;
        groups.push((extent, extent));
        for (row, &(end, after)) in groups.iter().enumerate() {
            if placements.len() >= MAX_COLUMNS {
                break;
            }
            let last = row + 1 == groups.len();
            let amount = (end - cursor).max(0.);
            let section = breaks.interval(cursor, end);
            // A definite column height reserves a row even when the
            // last columns balance to less. The available height can
            // shorten the columns without changing the row stride.
            let track = row_size.or(limit);
            let capacity = match (row_size, limit) {
                (Some(r), Some(l)) => Some(r.min(l)),
                _ => track,
            };
            let mut consumed = 0.;
            while consumed + EPS < amount && placements.len() < MAX_COLUMNS {
                if wrap
                    && let Some(size) = track
                    && row_top > band_top + EPS
                    && row_top + EPS >= band_top + size
                {
                    band_top = (band_top + size + row_gap).max(row_top);
                    row_top = band_top;
                }
                let room = capacity.map(|h| (h - (row_top - band_top)).max(1.));
                let remaining = amount - consumed;
                let tail;
                let flow = if consumed > 0. {
                    tail = section.interval(consumed, amount);
                    &tail
                } else {
                    &section
                };
                let slots = if wrap && room.is_some() {
                    count
                } else {
                    MAX_COLUMNS
                };
                let max_parts = slots.min(MAX_COLUMNS - placements.len());
                let mut h = room.unwrap_or(remaining).min(remaining);
                let mut parts = flow.split(remaining, h, max_parts);
                let done = parts.last().is_some_and(|&(_, end)| end + EPS >= remaining);
                // Fill all complete rows. Only the final set before
                // the end of the flow or a spanner needs balancing.
                if (!wrap || done || room.is_none()) && !(auto_fill && last && room.is_some()) {
                    h = flow.balance(remaining, count).min(room.unwrap_or(f32::MAX));
                    parts = flow.split(remaining, h, max_parts);
                }
                let Some(&(_, progress)) = parts.last() else {
                    break;
                };
                let rule_height = if last && row_size.is_some() {
                    room.unwrap_or(h)
                } else if last && !wrap {
                    specified
                        .height
                        .map(|v| (v - edges.height - row_top).max(0.))
                        .unwrap_or(h)
                } else {
                    h
                };
                for (i, (s, e)) in parts.into_iter().enumerate() {
                    let offset = i as f32 * (width + gap);
                    let inline = if reverse {
                        available - width - offset
                    } else {
                        offset
                    };
                    advance = advance.max(offset + width);
                    placements.push((
                        set * 2,
                        inline,
                        row_top,
                        width,
                        cursor + consumed + s,
                        e - s,
                        rule_height,
                        h,
                    ));
                }
                consumed += progress;
                set += 1;
                if !wrap || consumed + EPS >= amount || track.is_none() {
                    row_top += h;
                    break;
                }
                band_top += track.unwrap_or(h) + row_gap;
                row_top = band_top;
            }
            if after > end && placements.len() < MAX_COLUMNS {
                if wrap
                    && let Some(size) = track
                    && row_top > band_top + EPS
                    && row_top + EPS >= band_top + size
                {
                    band_top = (band_top + size + row_gap).max(row_top);
                    row_top = band_top;
                }
                placements.push((
                    set * 2 + 1,
                    0.,
                    row_top,
                    available,
                    end,
                    after - end,
                    0.,
                    0.,
                ));
                row_top += after - end;
                set += 1;
            } else if last
                && let Some(size) = row_size
                && amount > EPS
            {
                row_top = band_top + size;
            }
            cursor = after;
        }
        let height = specified
            .height
            .unwrap_or(row_top + edges.height)
            .maybe_clamp(min.height, max.height)
            .max(edges.height);
        let actual = (height - edges.height).max(0.);
        let mut slices = Vec::new();
        for (row, inline, block, span, start, len, rule_length, capacity) in placements {
            let destination = match axes {
                Axes::Horizontal => Rect::new(inline, block, span, len),
                Axes::VerticalLr => Rect::new(block, inline, len, span),
                Axes::VerticalRl => Rect::new(actual - block - len, inline, len, span),
            };
            let (dx, dy) = match axes {
                Axes::Horizontal => (inline, block - start),
                Axes::VerticalLr => (block - start, inline),
                Axes::VerticalRl => (start - block, inline),
            };
            let rule_start = if axes == Axes::VerticalRl {
                actual - block - rule_length
            } else {
                block
            };
            slices.push(ColumnFragment {
                source_start: start,
                track_count: count,
                gutter: gap,
                destination,
                dx,
                dy,
                vertical: axes.vertical(),
                row,
                rule_start,
                rule_length,
                capacity,
            });
        }
        // A single untranslated fragment needs no extra clip or hit
        // boundary. Descendant transforms may extend beyond its flow.
        if matches!(slices.as_slice(), [part] if part.dx == 0. && part.dy == 0.) {
            self.column_fragments.remove(&id);
        } else {
            self.column_fragments.insert(id, slices);
        }
        output.size = Size {
            width: outer_width,
            height,
        };
        // The multicol box establishes an unfragmented containing block
        // for its own positioned children. Re-resolve definite insets and
        // percentages against the full box, not a single column.
        if inputs.run_mode == RunMode::PerformLayout {
            for child in self.boxes[id].children.clone() {
                if self.positioned_in_columns(id, child) {
                    let offsets = self.style_of(child.to_taffy()).inset();
                    let old = self.boxes[child].layout.location;
                    self.layout_absolute_child(child, output.size, border, pb);
                    if offsets.left.is_auto() && offsets.right.is_auto() {
                        self.boxes[child].layout.location.x = old.x;
                    }
                    if offsets.top.is_auto() && offsets.bottom.is_auto() {
                        self.boxes[child].layout.location.y = old.y;
                    }
                }
            }
        }
        output.scrollable_overflow_rect = taffy::Rect {
            left: if reverse {
                (available - advance).min(0.)
            } else {
                0.
            },
            top: 0.,
            right: available.max(advance) + padding.left + padding.right,
            bottom: actual.max(row_top) + padding.top + padding.bottom,
        };
        output.margins_can_collapse_through = false;
        Some(output)
    }
}
