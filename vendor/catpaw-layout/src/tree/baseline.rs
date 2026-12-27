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

// Measured from the child's logical block start, including its border.
fn line_offset(tree: &LayoutTree, id: BoxId, last: bool, depth: u8) -> Option<f32> {
    if depth > 64 {
        return None;
    }
    let b = &tree.boxes[id];
    let axes = Axes::of(&b.style);
    if let Some(lines) = tree.inline_layout(id) {
        let line = if last {
            lines.lines().last()
        } else {
            lines.lines().next()
        }?;
        let m = line.metrics();
        let y = if axes.vertical() {
            let half = m.line_height * 0.5;
            if last { lines.height() - half } else { half }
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
        .copied()
        .filter(|&child| in_flow(tree.boxes[child].positioning));
    let child = if b.kind == BoxKind::Flex {
        let dir = b.style.get_position().flex_direction;
        let reverse = matches!(dir, Direction::RowReverse | Direction::ColumnReverse);
        if last ^ reverse {
            candidates.next_back()
        } else {
            candidates.next()
        }
    } else if b.kind == BoxKind::Grid {
        // Prefer items participating in the requested baseline group
        // in the first/last occupied row, then use grid order.
        let grid = tree.grid_tracks.get(&id)?;
        let mut rows = candidates.zip(&grid.items);
        let preferred = if last {
            AlignFlags::LAST_BASELINE
        } else {
            AlignFlags::BASELINE
        };
        rows.by_ref()
            .min_by_key(|(item, place)| {
                let mut align = tree.boxes[*item].style.get_position().align_self.0.value();
                if align == AlignFlags::AUTO {
                    align = b.style.get_position().align_items.0.value();
                }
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
                (row, align != preferred, col)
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
            // Only share across a single line. A reset on the main axis
            // indicates the next child belongs to another flex line.
            let reverse = matches!(
                pos.flex_direction,
                Direction::RowReverse | Direction::ColumnReverse
            );
            let mut previous = None;
            for &child in &b.children {
                let item = &self.boxes[child];
                if !in_flow(item.positioning) {
                    continue;
                }
                let at = if column {
                    item.layout.location.y
                } else {
                    item.layout.location.x
                };
                if previous.is_some_and(|prev| if reverse { prev < at } else { prev > at }) {
                    return;
                }
                previous = Some(at);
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
                let center = child_axes.vertical();
                let synthesized = if center { size * 0.5 } else { size };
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
