//! Table grid construction and measurement. Rows and row groups keep their
//! boxes for paint, DOM geometry, and hit testing. Only the table assigns
//! column widths and row heights, including cells which span several tracks.

mod collapse;

use super::*;
use style::computed_values::{border_collapse, caption_side, direction, table_layout};
use style::values::generics::box_::{BaselineShift, BaselineShiftKeyword};
use style::values::specified::box_::{AlignmentBaseline, DisplayInside as Inside, DisplayOutside};

struct Row {
    id: Option<BoxId>,
    group: Option<BoxId>,
    children: Vec<BoxId>,
}

struct Cell {
    id: BoxId,
    row: usize,
    col: usize,
    rows: usize,
    cols: usize,
    height: f32,
    baseline: f32,
}

fn assign_minimum(values: &mut [f32], required: f32) {
    let current = values.iter().sum::<f32>();
    if !values.is_empty() && current < required {
        let delta = (required - current) / values.len() as f32;
        for v in values {
            *v += delta;
        }
    }
}

fn starts(values: &[f32], gap: f32) -> Vec<f32> {
    let mut offsets = Vec::with_capacity(values.len() + 1);
    offsets.push(0.);
    let mut sum = 0.;
    for value in values {
        sum += value + gap;
        offsets.push(sum);
    }
    offsets
}

impl LayoutTree {
    // The supplied dimensions of a cell are minimums in automatic table layout.
    fn preferred_box(&self, id: BoxId, parent: Size<Option<f32>>) -> Size<Option<f32>> {
        let style = self.style_of(id.to_taffy());
        let mut sz = style.size().maybe_resolve(parent, resolve_calc_value);
        if style.box_sizing() == BoxSizing::ContentBox {
            let extra = (style
                .padding()
                .resolve_or_zero(parent.width, resolve_calc_value)
                + style
                    .border()
                    .resolve_or_zero(parent.width, resolve_calc_value))
            .sum_axes();
            sz.width = sz.width.map(|v| v + extra.width);
            sz.height = sz.height.map(|v| v + extra.height);
        }
        sz
    }

    fn measure_table_child(
        &mut self,
        id: BoxId,
        width: Option<f32>,
        parent: Option<f32>,
        space: AvailableSpace,
        mode: RunMode,
    ) -> LayoutOutput {
        self.compute_child_layout(
            id.to_taffy(),
            LayoutInput {
                known_dimensions: Size {
                    width,
                    height: None,
                },
                parent_size: Size {
                    width: parent,
                    height: None,
                },
                available_space: Size {
                    width: space,
                    height: AvailableSpace::MaxContent,
                },
                known_dimensions_are_definite: Size {
                    width: width.is_some(),
                    height: false,
                },
                sizing_mode: SizingMode::InherentSize,
                axis: RequestedAxis::Both,
                run_mode: mode,
                vertical_margins_are_collapsible: taffy::Line::FALSE,
            },
        )
    }

    pub(super) fn compute_table(&mut self, id: BoxId, inputs: LayoutInput) -> LayoutOutput {
        let mut rows = Vec::<Row>::new();
        let mut columns = Vec::new();
        let mut captions = Vec::new();
        let mut out_of_flow = Vec::new();
        let mut children = self.boxes[id].children.clone();
        children.sort_by_key(
            |&child| match self.boxes[child].style.clone_display().inside() {
                Inside::TableColumn | Inside::TableColumnGroup => 0,
                Inside::TableHeaderGroup => 1,
                Inside::TableFooterGroup => 3,
                _ => 2,
            },
        );
        if inputs.run_mode == RunMode::PerformLayout {
            // Column backgrounds are below every row, even when the
            // column box comes after rows in the document.
            self.boxes[id].children.clone_from(&children);
        }
        for child in children {
            let b = &self.boxes[child];
            if matches!(
                b.positioning,
                crate::Positioning::Absolute | crate::Positioning::Fixed
            ) {
                out_of_flow.push(child);
                continue;
            }
            let display = b.style.clone_display();
            if display.outside() == DisplayOutside::TableCaption {
                captions.push(child);
                continue;
            }
            match display.inside() {
                Inside::TableRowGroup | Inside::TableHeaderGroup | Inside::TableFooterGroup => {
                    for &r in &b.children {
                        let row = &self.boxes[r];
                        if row.style.clone_display().inside() == Inside::TableRow {
                            rows.push(Row {
                                id: Some(r),
                                group: Some(child),
                                children: row.children.clone(),
                            });
                        } else {
                            if rows
                                .last()
                                .is_none_or(|old| old.id.is_some() || old.group != Some(child))
                            {
                                rows.push(Row {
                                    id: None,
                                    group: Some(child),
                                    children: vec![],
                                });
                            }
                            rows.last_mut().unwrap().children.push(r);
                        }
                    }
                }
                Inside::TableRow => rows.push(Row {
                    id: Some(child),
                    group: None,
                    children: b.children.clone(),
                }),
                Inside::TableColumnGroup if !b.children.is_empty() => {
                    columns.extend(b.children.iter().copied())
                }
                Inside::TableColumn | Inside::TableColumnGroup => columns.push(child),
                _ => {
                    if rows
                        .last()
                        .is_none_or(|old| old.id.is_some() || old.group.is_some())
                    {
                        rows.push(Row {
                            id: None,
                            group: None,
                            children: vec![],
                        });
                    }
                    rows.last_mut().unwrap().children.push(child);
                }
            }
        }
        // Track occupied columns by the first row where they are free.
        let mut occupied = Vec::<usize>::new();
        let mut cells = Vec::new();
        let mut end = 0;
        for (i, row) in rows.iter().enumerate() {
            if i == end {
                end = i + 1;
                while end < rows.len() && rows[end].group == row.group {
                    end += 1;
                }
            }
            let mut col = 0;
            for &cell in &row.children {
                let b = &self.boxes[cell];
                let (wide, tall) = b.spans;
                let cols = usize::from(wide);
                let high = if tall == 0 {
                    end - i
                } else {
                    usize::from(tall).min(end - i)
                };
                while occupied.get(col).is_some_and(|&n| n > i) {
                    col += 1;
                }
                if col + cols > occupied.len() {
                    occupied.resize(col + cols, 0);
                }
                for slot in &mut occupied[col..col + cols] {
                    *slot = (*slot).max(i + high);
                }
                cells.push(Cell {
                    id: cell,
                    row: i,
                    col,
                    cols,
                    rows: high,
                    height: 0.,
                    baseline: 0.,
                });
                col += cols;
            }
        }
        let count = occupied.len();
        let table = self.boxes[id].style.clone();
        let rtl = table.clone_direction() == direction::T::Rtl;
        let collapsed = if table.clone_border_collapse() == border_collapse::T::Collapse {
            collapse::Grid::resolve(self, id, &rows, &columns, &cells, count, rtl)
        } else {
            None
        };
        let spacing = table.clone_border_spacing();
        let (gx, gy) =
            if table.clone_border_collapse() == border_collapse::T::Collapse || count == 0 {
                (0., 0.)
            } else {
                (
                    spacing.horizontal().to_f32_px(),
                    spacing.vertical().to_f32_px(),
                )
            };
        let style = self.style_of(id.to_taffy());
        let border = style
            .border()
            .resolve_or_zero(inputs.parent_size.width, resolve_calc_value);
        let pb = if collapsed.is_some() {
            border
        } else {
            border
                + style
                    .padding()
                    .resolve_or_zero(inputs.parent_size.width, resolve_calc_value)
        };
        let edges = pb.sum_axes();
        let specified = self.preferred_box(id, inputs.parent_size);
        // An absolutely positioned table wrapper with auto width uses
        // shrink-to-fit even if both inline insets were specified.
        let positioned_auto = specified.width.is_none()
            && matches!(
                self.boxes[id].positioning,
                crate::Positioning::Absolute | crate::Positioning::Fixed
            );
        let forced = if positioned_auto {
            None
        } else if collapsed.is_some() && specified.width.is_some() {
            // The enclosing block measured the table before the winning
            // perimeter widths were known.
            specified.width
        } else {
            inputs.known_dimensions.width.or(specified.width)
        };
        let fixed = forced.is_some() && table.clone_table_layout() == table_layout::T::Fixed;
        let extra_width = edges.width + gx * (count + 1) as f32;
        let basis = forced.map(|v| (v - extra_width).max(0.));
        let parent = Size {
            width: basis,
            height: None,
        };
        let mut min = vec![0f32; count];
        let mut max = vec![0f32; count];
        let mut explicit = vec![false; count];
        let mut column = 0;
        for &c in &columns {
            let end = (column + usize::from(self.boxes[c].spans.0)).min(count);
            if let Some(width) = self.preferred_box(c, parent).width {
                min[column..end].fill(width);
                max[column..end].fill(width);
                explicit[column..end].fill(true);
            }
            column = end;
        }
        // Single cells define their tracks first. Only distribute the deficit
        // left by wider spanning cells.
        cells.sort_by_key(|cell| cell.cols);
        for c in &cells {
            if fixed && c.row > 0 {
                continue;
            }
            let range = c.col..c.col + c.cols;
            let wanted = self.preferred_box(c.id, parent).width;
            let gaps = gx * (c.cols - 1) as f32;
            if fixed {
                if let Some(w) = wanted {
                    assign_minimum(&mut min[range.clone()], w - gaps);
                    max[range.clone()].copy_from_slice(&min[range.clone()]);
                    explicit[range].fill(true);
                }
            } else {
                let lo = self
                    .measure_table_child(
                        c.id,
                        None,
                        basis,
                        AvailableSpace::MinContent,
                        RunMode::ComputeSize,
                    )
                    .size
                    .width
                    .max(wanted.unwrap_or(0.));
                let hi = self
                    .measure_table_child(
                        c.id,
                        None,
                        basis,
                        AvailableSpace::MaxContent,
                        RunMode::ComputeSize,
                    )
                    .size
                    .width
                    .max(lo);
                assign_minimum(&mut min[range.clone()], lo - gaps);
                assign_minimum(&mut max[range.clone()], hi - gaps);
                if wanted.is_some() && c.cols == 1 {
                    explicit[c.col] = true;
                }
            }
        }
        for (hi, lo) in max.iter_mut().zip(&min) {
            *hi = hi.max(*lo);
        }
        let mut min_width = min.iter().sum::<f32>() + extra_width;
        for &c in &captions {
            min_width = min_width.max(
                self.measure_table_child(
                    c,
                    None,
                    basis,
                    AvailableSpace::MinContent,
                    RunMode::ComputeSize,
                )
                .size
                .width,
            );
        }
        let max_width = max.iter().sum::<f32>() + extra_width;
        let fit = match inputs.available_space.width {
            AvailableSpace::Definite(w) => w.min(max_width),
            AvailableSpace::MinContent => min_width,
            AvailableSpace::MaxContent => max_width,
        };
        let fit = if positioned_auto {
            fit.min(inputs.known_dimensions.width.unwrap_or(fit))
        } else {
            fit
        };
        let width = forced.unwrap_or(fit).max(min_width);
        let inner = (width - extra_width).max(0.);
        let slack = (inner - min.iter().sum::<f32>()).max(0.);
        let capacity = max.iter().zip(&min).map(|(a, b)| a - b).sum::<f32>();
        let grow = if capacity > 0. {
            (slack / capacity).min(1.)
        } else {
            0.
        };
        let free = explicit.iter().filter(|e| !**e).count();
        for i in 0..count {
            min[i] += (max[i] - min[i]) * grow;
            if slack > capacity && (!explicit[i] || free == 0) {
                min[i] += (slack - capacity) / if free == 0 { count as f32 } else { free as f32 };
            }
        }
        let xs = starts(&min, gx);
        let grid_width = (width - edges.width - 2. * gx).max(0.);
        let mut heights = vec![0f32; rows.len()];
        let mut baselines = vec![0f32; rows.len()];
        for (i, row) in rows.iter().enumerate() {
            if let Some(r) = row.id {
                heights[i] = self.preferred_box(r, parent).height.unwrap_or(0.);
            }
        }
        cells.sort_by_key(|c| c.rows);
        for c in &mut cells {
            let w = (xs[c.col + c.cols] - xs[c.col] - gx).max(0.);
            let res = self.measure_table_child(
                c.id,
                Some(w),
                Some(inner),
                AvailableSpace::Definite(w),
                inputs.run_mode,
            );
            c.height = res.size.height;
            let st = &self.boxes[c.id].style;
            if matches!(st.clone_alignment_baseline(), AlignmentBaseline::Baseline)
                && !matches!(st.clone_baseline_shift(), BaselineShift::Keyword(_))
            {
                c.baseline = res.baselines.first.unwrap_or(c.height);
                baselines[c.row] = baselines[c.row].max(c.baseline);
            }
            assign_minimum(
                &mut heights[c.row..c.row + c.rows],
                c.height - gy * (c.rows - 1) as f32,
            );
        }
        for c in &cells {
            if c.rows == 1 && c.baseline > 0. {
                heights[c.row] = heights[c.row].max(c.height + baselines[c.row] - c.baseline);
            }
        }
        let target = inputs
            .known_dimensions
            .height
            .or(specified.height)
            .unwrap_or(0.);
        let extra_height = edges.height + gy * (rows.len() + 1) as f32;
        assign_minimum(&mut heights, target - extra_height);
        let ys = starts(&heights, gy);
        let mut height = (heights.iter().sum::<f32>() + extra_height).max(target);
        let mut top = pb.top + gy;
        for cap in captions {
            let res = self.measure_table_child(
                cap,
                Some(width),
                Some(width),
                AvailableSpace::Definite(width),
                inputs.run_mode,
            );
            let y = if self.boxes[cap].style.clone_caption_side() == caption_side::T::Bottom {
                height
            } else {
                let y = top - pb.top - gy;
                top += res.size.height;
                y
            };
            if inputs.run_mode == RunMode::PerformLayout {
                self.set_child_layout(
                    cap,
                    Point { x: 0., y },
                    res.size,
                    Some(width),
                    taffy::Rect::ZERO,
                );
            }
            height += res.size.height;
        }
        let outer = Size { width, height };
        if inputs.run_mode == RunMode::PerformLayout {
            let left = pb.left + gx;
            if let Some(grid) = collapsed {
                self.table_edges
                    .insert(id, grid.paint_edges(&xs, &ys, left, top));
            }
            // Column groups and columns cover the grid's rows. Child
            // column offsets are relative to their group's start.
            let grid_height = (ys[rows.len()] - gy).max(0.);
            let mut ranges = Vec::<(BoxId, usize, usize)>::new();
            let mut groups = Vec::<(BoxId, usize, usize)>::new();
            let mut start = 0;
            for &col in &columns {
                let end = (start + usize::from(self.boxes[col].spans.0)).min(count);
                if start == end {
                    break;
                }
                ranges.push((col, start, end));
                if let Some(group) = self.boxes[col].parent.filter(|&p| p != id) {
                    if let Some((_, _, stop)) = groups.last_mut().filter(|(p, _, _)| *p == group) {
                        *stop = end;
                    } else {
                        groups.push((group, start, end));
                    }
                }
                start = end;
            }
            for (col, start, end) in groups.into_iter().chain(ranges) {
                let w = (xs[end] - xs[start] - gx).max(0.);
                let dx = if rtl {
                    grid_width - xs[start] - w
                } else {
                    xs[start]
                };
                let mut at = Point {
                    x: left + dx,
                    y: top,
                };
                if let Some(group) = self.boxes[col].parent.filter(|&p| p != id) {
                    at.x -= self.boxes[group].layout.location.x;
                    at.y = 0.;
                }
                self.set_child_layout(
                    col,
                    at,
                    Size {
                        width: w,
                        height: grid_height,
                    },
                    Some(inner),
                    taffy::Rect::ZERO,
                );
            }
            let mut group_origin = vec![0f32; rows.len()];
            let mut i = 0;
            while i < rows.len() {
                let mut end = i + 1;
                if let Some(group) = rows[i].group {
                    while end < rows.len() && rows[end].group == Some(group) {
                        end += 1;
                    }
                    group_origin[i..end].fill(top + ys[i]);
                    self.set_child_layout(
                        group,
                        Point {
                            x: left,
                            y: top + ys[i],
                        },
                        Size {
                            width: grid_width,
                            height: (ys[end] - ys[i] - gy).max(0.),
                        },
                        Some(inner),
                        taffy::Rect::ZERO,
                    );
                }
                for j in i..end {
                    if let Some(r) = rows[j].id {
                        self.set_child_layout(
                            r,
                            Point {
                                x: if rows[j].group.is_some() { 0. } else { left },
                                y: top + ys[j] - group_origin[j],
                            },
                            Size {
                                width: grid_width,
                                height: heights[j],
                            },
                            Some(inner),
                            taffy::Rect::ZERO,
                        );
                    }
                }
                i = end;
            }
            for c in &cells {
                let row = &rows[c.row];
                let w = (xs[c.col + c.cols] - xs[c.col] - gx).max(0.);
                let h = (ys[c.row + c.rows] - ys[c.row] - gy).max(0.);
                let dx = if rtl {
                    grid_width - xs[c.col] - w
                } else {
                    xs[c.col]
                };
                let x = dx
                    + if row.id.is_none() && row.group.is_none() {
                        left
                    } else {
                        0.
                    };
                let y = if row.id.is_some() {
                    0.
                } else {
                    top + ys[c.row] - group_origin[c.row]
                };
                self.set_child_layout(
                    c.id,
                    Point { x, y },
                    Size {
                        width: w,
                        height: h,
                    },
                    Some(inner),
                    taffy::Rect::ZERO,
                );
                let b = &mut self.boxes[c.id];
                let free = (h - c.height).max(0.);
                let offset = if matches!(
                    b.style.clone_baseline_shift(),
                    BaselineShift::Keyword(BaselineShiftKeyword::Bottom)
                ) {
                    free
                } else if b.style.clone_alignment_baseline() == AlignmentBaseline::Middle {
                    free * 0.5
                } else if c.baseline > 0. {
                    (baselines[c.row] - c.baseline).clamp(0., free)
                } else {
                    0.
                };
                // Text follows the extra padding. Positioned inline boxes
                // and block children were placed before row heights were
                // final, so carry the same displacement into placement.
                b.cell_offset = offset;
                if b.kind == BoxKind::InlineRoot {
                    b.layout.padding.top += offset;
                    b.layout.padding.bottom += free - offset;
                }
            }
            for child in out_of_flow {
                self.layout_absolute_child(child, outer, border, pb);
            }
        }
        let mut output = LayoutOutput::from_outer_size(outer);
        if let Some(&baseline) = baselines.first() {
            output.baselines.first = Some(top + baseline);
            output.baselines.last = output.baselines.first;
        }
        output
    }
}
