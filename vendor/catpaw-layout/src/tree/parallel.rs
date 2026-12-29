//! Fragment independent flex lines in a definite multicolumn flow.
//! Keep final box positions in continuous flow coordinates. Splitting,
//! paint and hit testing all use the same translation for each slice.
use super::*;
use std::collections::BTreeMap;
use style::computed_values::flex_direction::T as Direction;

#[derive(Default)]
struct Band {
    members: Vec<BoxId>,
    top: f32,
    bottom: f32,
    force_before: bool,
    force_after: bool,
    avoid_before: bool,
    avoid_after: bool,
    keep: bool,
}

fn forced(v: BreakBetween) -> bool {
    matches!(v, BreakBetween::Column | BreakBetween::Always)
}
fn avoided(v: BreakBetween) -> bool {
    matches!(v, BreakBetween::Avoid | BreakBetween::AvoidColumn)
}

// A child break adjoining the edge of a block propagates to its row.
fn edge_force(tree: &LayoutTree, mut id: BoxId, start: bool) -> bool {
    loop {
        let b = &tree.boxes[id];
        let value = if start {
            b.style.clone_break_before()
        } else {
            b.style.clone_break_after()
        };
        if forced(value) {
            return true;
        }
        if b.kind != BoxKind::Block || tree.clips_overflow(id) || !tree.columns(id).is_empty() {
            return false;
        }
        let mut children = b.children.iter().copied().filter(|&child| {
            matches!(
                tree.boxes[child].positioning,
                Positioning::Static | Positioning::Relative
            )
        });
        let Some(next) = (if start {
            children.next()
        } else {
            children.next_back()
        }) else {
            return false;
        };
        id = next;
    }
}

impl Band {
    fn push(&mut self, tree: &LayoutTree, id: BoxId) {
        let item = &tree.boxes[id];
        let y = item.layout.location.y;
        let end = y + item.layout.size.height;
        if self.members.is_empty() {
            self.top = y;
            self.bottom = end;
        } else {
            self.top = self.top.min(y);
            self.bottom = self.bottom.max(end);
        }
        let before = item.style.clone_break_before();
        let after = item.style.clone_break_after();
        self.force_before |= edge_force(tree, id, true);
        self.force_after |= edge_force(tree, id, false);
        self.avoid_before |= avoided(before);
        self.avoid_after |= avoided(after);
        self.keep |= matches!(
            item.style.clone_break_inside(),
            BreakWithin::Avoid | BreakWithin::AvoidColumn
        ) || item.kind == BoxKind::Replaced
            || tree.is_scroll_container(id);
        self.members.push(id);
    }
}

fn next_edge(y: f32, capacity: f32) -> f32 {
    ((y - EPS) / capacity).ceil().max(0.) * capacity
}

impl LayoutTree {
    // Adjust a sequence of independent line boxes without translating the
    // neighboring flex lines. Only auto-sized items contribute extra space
    // to the position of the next item. Definite heights allow overflow.
    fn fragment_flex_content(&mut self, id: BoxId, top: f32, capacity: f32) -> f32 {
        let b = &self.boxes[id];
        if b.kind == BoxKind::Replaced
            || self.is_scroll_container(id)
            || b.style.writing_mode.is_vertical()
            || !self.columns(id).is_empty()
        {
            return 0.;
        }
        let auto = b.style.clone_height().is_auto();
        let mut delta = 0.;
        let mut moves = Vec::new();
        if let Some(inline) = &b.inline {
            let origin = top + b.layout.padding.top + b.layout.border.top;
            for line in inline.layout.lines() {
                let m = line.metrics();
                let y = origin + m.block_min_coord + delta;
                let edge = next_edge(y, capacity);
                if edge > y + EPS && origin + m.block_max_coord + delta > edge + EPS {
                    delta += edge - y;
                    moves.push((m.block_min_coord, delta));
                }
            }
            if moves.is_empty() {
                return 0.;
            }
            let before = |y: f32| {
                let idx = moves.partition_point(|(start, _)| *start <= y + EPS);
                if idx == 0 { 0. } else { moves[idx - 1].1 }
            };
            let b = &mut self.boxes[id];
            let inline = b.inline.as_mut().unwrap();
            inline.line_inputs = None;
            inline.kept_lines = false;
            inline.layout.translate_lines(before);
            inline.height += delta;
            let inset = b.layout.padding.top + b.layout.border.top;
            for child in b.children.clone() {
                let item = &mut self.boxes[child];
                if matches!(
                    item.positioning,
                    Positioning::Static | Positioning::Relative
                ) {
                    item.layout.location.y += before(item.layout.location.y - inset);
                }
            }
        } else if b.kind == BoxKind::Block {
            let children = b.children.clone();
            for child in children {
                let c = &self.boxes[child];
                if matches!(c.positioning, Positioning::Absolute | Positioning::Fixed) {
                    continue;
                }
                let y = top + c.layout.location.y + delta;
                let edge = next_edge(y, capacity);
                let indivisible = c.kind == BoxKind::Replaced
                    || self.is_scroll_container(child)
                    || c.style
                        .clone_contain()
                        .contains(style::values::computed::Contain::SIZE)
                    || matches!(
                        c.style.clone_break_inside(),
                        BreakWithin::Avoid | BreakWithin::AvoidColumn
                    );
                if edge > y + EPS
                    && (forced(c.style.clone_break_before())
                        || (indivisible && y + c.layout.size.height > edge + EPS))
                {
                    delta += edge - y;
                }
                self.boxes[child].layout.location.y += delta;
            }
        }
        if auto && delta > EPS {
            let b = &mut self.boxes[id];
            let style = TaffyStyloStyle(&*b.style, self.axes, false, None, None);
            let extra = if style.box_sizing() == BoxSizing::ContentBox {
                (b.layout.padding + b.layout.border).sum_axes().height
            } else {
                0.
            };
            let old = b.layout.size.height;
            let allowed = style
                .max_size()
                .height
                .maybe_resolve(None, resolve_calc_value)
                .map_or(delta, |n| (n + extra - old).max(0.).min(delta));
            b.layout.size.height += allowed;
            b.layout.scrollable_overflow_rect.bottom += delta;
            allowed
        } else {
            0.
        }
    }

    fn fragment_flex_lane(&mut self, bands: &[Band], origin: f32, cap: f32) -> f32 {
        let mut displacement = 0.;
        let mut previous_end = None;
        let mut force = false;
        for (i, band) in bands.iter().enumerate() {
            let y = origin + band.top + displacement;
            let size = band.bottom - band.top;
            if let Some(end) = previous_end {
                let edge = next_edge(end, cap);
                let split_gap = y > edge + EPS && y > end + EPS;
                if force || band.force_before || split_gap {
                    displacement += edge - y;
                }
            }
            let y = origin + band.top + displacement;
            let edge = next_edge(y, cap);
            if edge > y + EPS {
                let keep_next = bands.get(i + 1).is_some_and(|next| {
                    (band.avoid_after || next.avoid_before)
                        && !next.force_before
                        && !band.force_after
                        && (y + size >= edge - EPS
                            || (origin + next.bottom + displacement > edge + EPS
                                && next.bottom - band.top <= cap + EPS))
                });
                // There is no break opportunity before the first
                // indivisible in-flow child of an item. If it cannot
                // start here, move the entire row to the next fragment.
                let first_cannot_fit = band.members.iter().any(|&id| {
                    let b = &self.boxes[id];
                    if b.kind != BoxKind::Block {
                        return false;
                    }
                    let Some(c) = b.children.iter().map(|&id| &self.boxes[id]).find(|item| {
                        matches!(
                            item.positioning,
                            Positioning::Static | Positioning::Relative
                        )
                    }) else {
                        return false;
                    };
                    let start = origin + b.layout.location.y + displacement + c.layout.location.y;
                    start < edge - EPS
                        && c.layout.size.height <= cap + EPS
                        && start + c.layout.size.height > edge + EPS
                        && (c.kind == BoxKind::Replaced
                            || c.style
                                .clone_contain()
                                .contains(style::values::computed::Contain::SIZE))
                });
                if first_cannot_fit || keep_next || (band.keep && y + size > edge + EPS) {
                    displacement += edge - y;
                }
            }
            let mut growth = 0.0_f32;
            for &item in &band.members {
                self.boxes[item].layout.location.y += displacement;
                let at = origin + self.boxes[item].layout.location.y;
                let height = self.fragment_flex_content(item, at, cap);
                let end = self.boxes[item].layout.location.y + self.boxes[item].layout.size.height;
                if height > 0. {
                    growth = growth.max(end - band.bottom - displacement);
                }
            }
            if growth > EPS && band.members.len() > 1 {
                use style::values::specified::align::AlignFlags;
                for &item in &band.members {
                    let b = &self.boxes[item];
                    let mut align = b.style.get_position().align_self.0.value();
                    if align == AlignFlags::AUTO
                        && let Some(parent) = b.parent
                    {
                        align = self.boxes[parent]
                            .style
                            .get_position()
                            .align_items
                            .0
                            .value();
                    }
                    if b.style.clone_height().is_auto()
                        && matches!(align, AlignFlags::NORMAL | AlignFlags::STRETCH)
                        && self.style_of(item.to_taffy()).max_size().height.is_auto()
                    {
                        let room = (band.bottom + displacement + growth
                            - b.layout.location.y
                            - b.layout.margin.bottom)
                            .max(0.);
                        if room > b.layout.size.height {
                            let b = &mut self.boxes[item];
                            b.layout.scrollable_overflow_rect.bottom += room - b.layout.size.height;
                            b.layout.size.height = room;
                        }
                    }
                }
            }
            displacement += growth;
            previous_end = Some(origin + band.bottom + displacement);
            force = band.force_after;
        }
        displacement
    }

    /// Suppress a gap that would run through a fragment edge. The origin
    /// of the following track moves to the edge, so later spans, geometry
    /// queries and the row decoration pass all see the same placement.
    fn fragment_grid_rows(&mut self, id: BoxId, origin: f32, cap: f32) -> bool {
        let Some(info) = self.grid_tracks.get(&id).cloned() else {
            return false;
        };
        let rows = &info.rows.positions;
        if rows.len() < 2 {
            return false;
        }
        let children: Vec<_> = self.boxes[id]
            .children
            .iter()
            .copied()
            .filter(|&child| {
                matches!(
                    self.boxes[child].positioning,
                    Positioning::Static | Positioning::Relative
                )
            })
            .collect();
        if children.len() != info.items.len() {
            return false;
        }
        let mut breaks = vec![false; rows.len()];
        let mut keep = vec![false; rows.len()];
        let mut suppressed = vec![false; rows.len()];
        let mut offsets = vec![0.; rows.len()];
        for (&child, placement) in children.iter().zip(&info.items) {
            let item = &self.boxes[child];
            let at = usize::from(placement.row_start.saturating_sub(1));
            let end = usize::from(placement.row_end.saturating_sub(1));
            if at >= rows.len() || end > rows.len() || end <= at {
                return false;
            }
            breaks[at] |= forced(item.style.clone_break_before());
            if end < rows.len() {
                breaks[end] |= forced(item.style.clone_break_after());
            }
            if end == at + 1 {
                keep[at] |= matches!(
                    item.style.clone_break_inside(),
                    BreakWithin::Avoid | BreakWithin::AvoidColumn
                );
            }
        }
        let mut shift = 0.;
        for i in 1..rows.len() {
            let end = origin + rows[i - 1].end + shift;
            let y = origin + rows[i].start + shift;
            let edge = next_edge(end, cap);
            if edge > origin + EPS
                && (breaks[i]
                    || (y > end + EPS && y >= edge - EPS)
                    || (keep[i]
                        && origin + rows[i].end + shift > edge + EPS
                        && rows[i].end - rows[i].start <= cap + EPS))
            {
                suppressed[i - 1] = true;
                shift += edge - y;
            }
            offsets[i] = shift;
        }
        if !suppressed.iter().any(|&v| v) {
            return false;
        }
        let mut adjusted = (*info).clone();
        for (row, &by) in adjusted.rows.positions.iter_mut().zip(&offsets) {
            row.start += by;
            row.end += by;
        }
        for (&child, placement) in children.iter().zip(&info.items) {
            let item = &mut self.boxes[child];
            let start = usize::from(placement.row_start - 1);
            let last = usize::from(placement.row_end - 2);
            let difference = offsets[last] - offsets[start];
            item.layout.location.y += offsets[start];
            if last != start && item.style.clone_height().is_auto() {
                item.layout.size.height = (item.layout.size.height + difference).max(0.);
                item.layout.scrollable_overflow_rect.bottom =
                    (item.layout.scrollable_overflow_rect.bottom + difference).max(0.);
            }
        }
        let grid = &mut self.boxes[id];
        if grid.style.clone_height().is_auto() {
            grid.layout.size.height = (grid.layout.size.height + shift).max(0.);
            grid.layout.scrollable_overflow_rect.bottom =
                (grid.layout.scrollable_overflow_rect.bottom + shift).max(0.);
        }
        self.grid_tracks.insert(id, std::sync::Arc::new(adjusted));
        self.suppressed_row_gaps.insert(id, suppressed);
        true
    }

    /// Separate flex lines have independent break opportunities. Definite
    /// column boxes provide the fragmentainer height before this pass.
    pub(super) fn fragment_item_container(&mut self, container: BoxId) -> bool {
        let b = &self.boxes[container];
        if b.style.clone_column_fill() != column_fill::T::Auto || b.style.writing_mode.is_vertical()
        {
            return false;
        }
        let parts = self.columns(container);
        if parts.len() < 2 || parts.iter().any(|p| p.row != 0 || p.vertical) {
            return false;
        }
        let mut children = b
            .children
            .iter()
            .copied()
            .filter(|&c| !self.positioned_in_columns(container, c));
        let Some(id) = children.next() else {
            return false;
        };
        let flex = &self.boxes[id];
        if children.next().is_some()
            || !matches!(flex.kind, BoxKind::Flex | BoxKind::Grid)
            || flex.style.writing_mode.is_vertical()
            || self.clips_overflow(id)
        {
            return false;
        }
        let inset = b.layout.padding.top + b.layout.border.top;
        let origin = flex.layout.location.y - inset;
        let cap = b.layout.size.height - inset - b.layout.padding.bottom - b.layout.border.bottom;
        if !cap.is_finite() || cap < 1.0 {
            return false;
        }
        let first = parts[0];
        let stride = parts[1].dx - first.dx;
        if flex.kind == BoxKind::Grid {
            if !self.fragment_grid_rows(id, origin, cap) {
                return false;
            }
            self.rebuild_slices(container, inset, cap, first, stride);
            return true;
        }
        let column = matches!(
            flex.style.get_position().flex_direction,
            Direction::Column | Direction::ColumnReverse
        );
        let mut lines = BTreeMap::<usize, Vec<BoxId>>::new();
        let mut needed = false;
        for &child in &flex.children {
            let item = &self.boxes[child];
            if matches!(item.positioning, Positioning::Absolute | Positioning::Fixed) {
                continue;
            }
            // The general break collector recurses through nested
            // formatting contexts and honors break propagation across
            // their edges. Keep those trees together.
            if item.style.writing_mode.is_vertical()
                || !self.columns(child).is_empty()
                || matches!(item.kind, BoxKind::Flex | BoxKind::Grid)
                || item
                    .children
                    .iter()
                    .any(|&id| self.boxes[id].style.get_box().float.is_floating())
            {
                return false;
            }
            needed |= item.inline.is_some() || !item.children.is_empty() || item.flex_line > 0;
            lines.entry(item.flex_line).or_default().push(child);
        }
        if !needed && lines.values().all(|items| items.len() <= 1) {
            return false;
        }
        let mut lanes = Vec::new();
        if column {
            for mut line in lines.into_values() {
                line.sort_by(|a, b| {
                    self.boxes[*a]
                        .layout
                        .location
                        .y
                        .total_cmp(&self.boxes[*b].layout.location.y)
                });
                lanes.push(
                    line.into_iter()
                        .map(|item| {
                            let mut band = Band::default();
                            band.push(self, item);
                            band
                        })
                        .collect::<Vec<_>>(),
                );
            }
        } else {
            let mut lane = Vec::new();
            for line in lines.into_values() {
                let mut band = Band::default();
                for item in line {
                    band.push(self, item);
                }
                lane.push(band);
            }
            lanes.push(lane);
        }
        let mut delta = f32::NEG_INFINITY;
        for bands in &lanes {
            delta = delta.max(self.fragment_flex_lane(bands, origin, cap));
        }
        if !delta.is_finite() {
            return false;
        }
        let flex = &mut self.boxes[id];
        if flex.style.clone_height().is_auto() {
            flex.layout.size.height = (flex.layout.size.height + delta).max(0.);
            flex.layout.scrollable_overflow_rect.bottom += delta;
        }
        self.rebuild_slices(container, inset, cap, first, stride);
        true
    }

    fn rebuild_slices(
        &mut self,
        container: BoxId,
        inset: f32,
        cap: f32,
        first: ColumnFragment,
        stride: f32,
    ) {
        let extent = self.flow_extent(container, inset);
        let count = (((extent - EPS) / cap).ceil() as usize).clamp(1, MAX_COLUMNS);
        let mut adjusted = Vec::with_capacity(count);
        for i in 0..count {
            let mut part = first;
            let y = i as f32 * cap;
            part.source_start = y;
            part.dx += stride * i as f32;
            part.dy = -y;
            part.capacity = cap;
            part.destination.x = part.dx;
            part.destination.height = (extent - y).clamp(0., cap);
            adjusted.push(part);
        }
        self.column_fragments.insert(container, adjusted);
    }
}
