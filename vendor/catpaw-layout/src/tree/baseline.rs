//! Resolve first and last baseline-sharing groups once the final line
//! fragments and track positions are known, before conversion to physical axes.
use super::*;
use crate::Positioning;
use std::collections::HashMap;
use style::computed_values::{flex_direction::T as Direction, flex_wrap::T as Wrap};
use style::values::specified::align::AlignFlags;

fn in_flow(position: Positioning) -> bool {
    matches!(position, Positioning::Static | Positioning::Relative)
}

// CSS Box Alignment 3, §9.1. Each column and spanner contributes in
// its actual position. In particular the last child in source order
// need not provide the block-end-most baseline.
fn fragmented_baseline(tree: &LayoutTree, id: BoxId, last: bool, depth: u8) -> Option<f32> {
    let parts = tree.columns(id);
    if parts.is_empty() {
        return None;
    }
    let item = &tree.boxes[id];
    let axes = Axes::of(&item.style);
    let inset = item.layout.border.top + item.layout.padding.top;
    let mut best: Option<f32> = None;
    let mut add = |flow: f32| {
        let pos = parts.partition_point(|part| part.source_start < flow);
        let part = &parts[pos.saturating_sub(1)];
        let shift = match axes {
            Axes::Horizontal => part.dy,
            Axes::VerticalLr => part.dx,
            Axes::VerticalRl => -part.dx,
        };
        let value = inset + flow + shift;
        best = Some(best.map_or(
            value,
            |old| if last { old.max(value) } else { old.min(value) },
        ));
    };
    // A line cannot straddle a column break. Consider each line, since
    // the highest and lowest lines can be in different columns.
    let mut lines = |item_id: BoxId, origin: f32| {
        let Some(layout) = tree.inline_layout(item_id) else {
            return false;
        };
        for line in layout.lines() {
            let m = line.metrics();
            let y = if axes.vertical() {
                (m.block_min_coord + m.block_max_coord) * 0.5
            } else {
                m.baseline
            };
            add(origin + y);
        }
        true
    };
    if !lines(id, 0.0) {
        let mut nested = Vec::new();
        for &child in &item.children {
            let c = &tree.boxes[child];
            if !in_flow(c.positioning) {
                continue;
            }
            let top = c.layout.location.y - inset;
            if !lines(child, top + c.layout.border.top + c.layout.padding.top)
                && let Some(offset) = line_offset(tree, child, last, depth + 1)
            {
                nested.push(top + offset);
            }
        }
        for value in nested {
            add(value);
        }
    }
    best
}

// Measured from the child's logical block start, including its border.
fn line_offset(tree: &LayoutTree, id: BoxId, last: bool, depth: u8) -> Option<f32> {
    if depth > 64 {
        return None;
    }
    let b = &tree.boxes[id];
    let axes = Axes::of(&b.style);
    if b.style.get_column().is_multicol()
        && let Some(value) = fragmented_baseline(tree, id, last, depth)
    {
        return Some(value);
    }
    if let Some(lines) = tree.inline_layout(id) {
        let line = if last {
            lines.lines().last()
        } else {
            lines.lines().next()
        }?;
        let m = line.metrics();
        let container = b.parent.map(|p| &tree.boxes[p]);
        let central = container
            .filter(|p| p.kind == BoxKind::Grid)
            .map_or(axes.vertical(), |_| b.style.writing_mode.is_text_vertical());
        let y = if central {
            let half = m.line_height * 0.5;
            if last { lines.height() - half } else { half }
        } else if axes == Axes::VerticalLr && !b.style.writing_mode.is_sideways_lr() {
            m.block_min_coord + m.block_max_coord - m.baseline
        } else {
            m.baseline
        };
        let parent = b
            .parent
            .map(|p| Axes::of(&tree.boxes[p].style))
            .unwrap_or(axes);
        let inset = |r| {
            let edges = parent.physical(r);
            match axes {
                Axes::Horizontal => edges.top,
                Axes::VerticalRl => edges.right,
                Axes::VerticalLr => edges.left,
            }
        };
        return Some(inset(b.layout.border) + inset(b.layout.padding) + y);
    }
    let mut candidates = b
        .children
        .iter()
        .skip(usize::from(b.has_legend))
        .copied()
        .filter(|&child| in_flow(tree.boxes[child].positioning));
    // Prefer a shared baseline over the edge item's independent one.
    // Either baseline group can supply the only shared baseline on a
    // line, even when the enclosing group has the opposite preference.
    let preference = |child: BoxId| {
        let mut align = tree.boxes[child].style.get_position().align_self.0.value();
        if align == AlignFlags::AUTO {
            align = b.style.get_position().align_items.0.value();
        }
        match align {
            AlignFlags::BASELINE => u8::from(last),
            AlignFlags::LAST_BASELINE => u8::from(!last),
            _ => 2,
        }
    };
    let child = if b.kind == BoxKind::Flex {
        let dir = b.style.get_position().flex_direction;
        let reverse = matches!(dir, Direction::RowReverse | Direction::ColumnReverse);
        let column = matches!(dir, Direction::Column | Direction::ColumnReverse);
        // Use final line membership instead of inferring a wrap from
        // physical coordinates. Direction reversal changes the order of
        // items on a line, independently of the order of the lines.
        candidates
            .enumerate()
            .min_by_key(|&(index, item)| {
                let line = tree.boxes[item].flex_line;
                let line = if last { usize::MAX - line } else { line };
                let edge = if last ^ reverse {
                    usize::MAX - index
                } else {
                    index
                };
                (line, if column { 2 } else { preference(item) }, edge)
            })
            .map(|(_, id)| id)
    } else if b.kind == BoxKind::Grid {
        // Prefer items participating in the requested baseline group
        // in the first/last occupied row, then use grid order.
        let grid = tree.grid_tracks.get(&id)?;
        let mut rows = candidates.zip(&grid.items);
        rows.by_ref()
            .min_by_key(|(item, place)| {
                let row = if last {
                    u16::MAX - place.row_end
                } else {
                    place.row_start
                };
                let col = if last {
                    u16::MAX - place.column_end
                } else {
                    place.column_start
                };
                (row, preference(*item), col)
            })
            .map(|(item, _)| item)
    } else if last {
        candidates.next_back()
    } else {
        candidates.next()
    }?;
    let c = &tree.boxes[child];
    let child_axes = Axes::of(&c.style);
    let extent = c.layout.size.height;
    let pos = if axes.vertical() != child_axes.vertical() {
        if axes.vertical() {
            extent * 0.5
        } else {
            extent
        }
    } else {
        let reverse = axes != child_axes;
        let baseline =
            line_offset(tree, child, last ^ reverse, depth + 1).unwrap_or(if axes.vertical() {
                extent * 0.5
            } else {
                extent
            });
        if reverse { extent - baseline } else { baseline }
    };
    Some(c.layout.location.y + pos + b.cell_offset)
}

impl LayoutTree {
    pub(super) fn align_baselines(&mut self, id: BoxId, output: &mut LayoutOutput) {
        let b = &self.boxes[id];
        let pos = b.style.get_position();
        let flex = b.kind == BoxKind::Flex;
        let wrap_reversed = flex && pos.flex_wrap.contains(Wrap::WRAP_REVERSE);
        let column = flex
            && matches!(
                pos.flex_direction,
                Direction::Column | Direction::ColumnReverse
            );
        if flex && pos.flex_wrap.intersects(Wrap::WRAP | Wrap::WRAP_REVERSE) {
            // Taffy has already aligned each line. Do not merge groups
            // across independent lines on the final pass.
            if b.children.iter().any(|&child| {
                in_flow(self.boxes[child].positioning) && self.boxes[child].flex_line != 0
            }) {
                return;
            }
        }
        let grid = self.grid_tracks.get(&id).cloned();
        let axes = Axes::of(&b.style);
        let rtl = !b.style.writing_mode.is_bidi_ltr();
        let expand = self.style_of(id.to_taffy()).size().height.is_auto()
            && ((flex && !column)
                || (grid.as_ref().is_some_and(|g| g.rows.positions.len() == 1)
                    && matches!(
                        pos.grid_template_rows,
                        style::values::generics::grid::GenericGridTemplateComponent::None
                    )));
        let mut pending = Vec::new();
        let mut groups = HashMap::<(bool, bool, u16), f32>::new();
        for (index, &child) in b
            .children
            .iter()
            .filter(|&&c| in_flow(self.boxes[c].positioning))
            .enumerate()
        {
            let c = &self.boxes[child];
            let properties = c.style.get_position();
            for inline in [false, true] {
                if flex && column != inline {
                    continue;
                }
                let justify = inline && !flex;
                let mut align = if justify {
                    properties.justify_self.0.value()
                } else {
                    properties.align_self.0.value()
                };
                if align == AlignFlags::AUTO {
                    align = if justify {
                        (pos.justify_items.computed.0).0.value()
                    } else {
                        pos.align_items.0.value()
                    };
                }
                if !matches!(align, AlignFlags::BASELINE | AlignFlags::LAST_BASELINE) {
                    continue;
                }
                let dims = c.layout.size;
                let size = if inline { dims.width } else { dims.height };
                let item_style = self.style_of(child.to_taffy());
                let item_size = item_style.size();
                let dependency = if inline {
                    item_size.width
                } else {
                    item_size.height
                };
                if !flex
                    && !dependency.is_auto()
                    && !dependency.is_sizing_keyword()
                    && dependency.into_option().is_none()
                {
                    // Percentages in intrinsic tracks resolve after baseline sizing.
                    continue;
                }
                let margin = item_style.margin();
                if if inline {
                    margin.left.is_auto() || margin.right.is_auto()
                } else {
                    margin.top.is_auto() || margin.bottom.is_auto()
                } {
                    continue;
                }
                let margin = margin.resolve_or_zero(Some(output.size.width), resolve_calc_value);
                let child_axes = Axes::of(&c.style);
                let last = align == AlignFlags::LAST_BASELINE;
                let parallel = (child_axes.vertical() != axes.vertical()) == inline;
                let reversed = parallel
                    && if inline {
                        child_axes == Axes::VerticalRl
                    } else {
                        child_axes != axes
                    };
                let at_end = last ^ wrap_reversed ^ if parallel { reversed } else { inline && rtl };
                // CSS Align §9.1. Synthesize against the border edges in
                // the alignment context's dominant baseline. The line-under
                // edge of a vertical-lr alphabetic line is its left edge.
                let center = if flex {
                    child_axes.vertical()
                } else if c.inline.is_some() && child_axes.vertical() {
                    c.style.writing_mode.is_text_vertical()
                } else {
                    b.style.writing_mode.is_text_vertical()
                };
                let under_at_start = if parallel {
                    child_axes == Axes::VerticalLr && !c.style.writing_mode.is_sideways_lr()
                } else if inline {
                    !axes.vertical()
                } else {
                    axes == Axes::VerticalLr && !b.style.writing_mode.is_sideways_lr()
                };
                let synthesized = if center {
                    size * 0.5
                } else if !flex && under_at_start {
                    0.
                } else {
                    size
                };
                let mut baseline = if parallel {
                    line_offset(self, child, last, 0).unwrap_or(synthesized)
                } else {
                    synthesized
                };
                if reversed {
                    baseline = size - baseline;
                }
                if self.is_scroll_container(child) {
                    baseline = baseline.clamp(0., size);
                }
                let (line, start, end) = if let Some(info) = &grid {
                    let Some(item) = info.items.get(index) else {
                        continue;
                    };
                    let (tracks, from, to) = if inline {
                        (&info.columns, item.column_start, item.column_end)
                    } else {
                        (&info.rows, item.row_start, item.row_end)
                    };
                    let Some(start) = tracks.positions.get(from.saturating_sub(1) as usize) else {
                        continue;
                    };
                    let Some(end) = tracks.positions.get(to.saturating_sub(2) as usize) else {
                        continue;
                    };
                    (if at_end { to } else { from }, start.start, end.end)
                } else if flex {
                    let layout = self.style_of(id.to_taffy());
                    let padding = layout
                        .padding()
                        .resolve_or_zero(Some(output.size.width), resolve_calc_value);
                    let border = layout
                        .border()
                        .resolve_or_zero(Some(output.size.width), resolve_calc_value);
                    if inline {
                        (
                            0,
                            padding.left + border.left,
                            output.size.width - padding.right - border.right,
                        )
                    } else {
                        (
                            0,
                            padding.top + border.top,
                            output.size.height - padding.bottom - border.bottom,
                        )
                    }
                } else {
                    continue;
                };
                let (low, high) = if inline {
                    (margin.left, margin.right)
                } else {
                    (margin.top, margin.bottom)
                };
                let anchor = if at_end {
                    end - high - size + baseline
                } else {
                    start + low + baseline
                };
                let key = (inline, at_end, line);
                groups
                    .entry(key)
                    .and_modify(|v| *v = if at_end { v.min(anchor) } else { v.max(anchor) })
                    .or_insert(anchor);
                pending.push((child, key, baseline, start + low));
            }
        }
        let mut growth = 0.0f32;
        if expand {
            for &(_, key, offset, minimum) in &pending {
                if !key.0 && key.1 {
                    growth = growth.max(minimum + offset - groups[&key]);
                }
            }
            output.size.height += growth;
        }
        for (child, key, offset, _) in pending {
            let new = groups[&key] - offset + if !key.0 && key.1 { growth } else { 0. };
            let pos = &mut self.boxes[child].layout.location;
            if key.0 {
                pos.x = new;
            } else {
                pos.y = new;
            }
        }
    }
}
