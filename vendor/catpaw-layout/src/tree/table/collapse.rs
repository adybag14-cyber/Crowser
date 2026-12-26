//! Resolve table grid lines before measuring cells. Each segment has a
//! single winning declaration. Only the outer half of a perimeter border
//! contributes to the table's own edges, with the inner half in its cells.

use super::{BoxId, Cell, LayoutTree, Row};
use crate::{Rect, TableEdge};
use std::collections::BTreeMap;
use style::values::computed::BorderStyle;

#[derive(Clone, Copy)]
struct Winner {
    source: BoxId,
    side: usize,
    width: f32,
    style: BorderStyle,
    rank: u8,
}

impl Winner {
    fn priority(&self) -> (bool, u32, u8, u8) {
        // Stylo declares the visible styles from inset through double
        // in CSS conflict order. Hidden suppresses every other candidate.
        (
            self.style == BorderStyle::Hidden,
            self.width.to_bits(),
            self.style as u8,
            self.rank,
        )
    }

    fn half(&self) -> f32 {
        if self.style == BorderStyle::Hidden {
            0.
        } else {
            self.width * 0.5
        }
    }
}

#[derive(Clone, Copy)]
struct Area {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Area {
    fn physical(mut self, cols: usize, rtl: bool) -> Self {
        if rtl {
            (self.left, self.right) = (cols - self.right, cols - self.left);
        }
        self
    }
}

pub(super) struct Grid {
    // Vertical or horizontal, grid line, segment along that line.
    edges: BTreeMap<(bool, usize, usize), Winner>,
    cols: usize,
    rtl: bool,
}

impl Grid {
    fn add(&mut self, tree: &mut LayoutTree, id: BoxId, area: Area, rank: u8) {
        let area = area.physical(self.cols, self.rtl);
        tree.collapsed.insert(id, taffy::Rect::ZERO);
        let b = tree.boxes[id].style.get_border();
        let sides = [
            (
                b.border_top_style,
                b.border_top_width.0.to_f32_px(),
                area.top,
            ),
            (
                b.border_right_style,
                b.border_right_width.0.to_f32_px(),
                area.right,
            ),
            (
                b.border_bottom_style,
                b.border_bottom_width.0.to_f32_px(),
                area.bottom,
            ),
            (
                b.border_left_style,
                b.border_left_width.0.to_f32_px(),
                area.left,
            ),
        ];
        for (side, (style, width, line)) in sides.into_iter().enumerate() {
            if style == BorderStyle::None || (width == 0. && style != BorderStyle::Hidden) {
                continue;
            }
            let winner = Winner {
                source: id,
                side,
                width,
                style,
                rank,
            };
            let vertical = side % 2 != 0;
            let range = if vertical {
                area.top..area.bottom
            } else {
                area.left..area.right
            };
            for i in range {
                let entry = self.edges.entry((vertical, line, i)).or_insert(winner);
                if winner.priority() > entry.priority() {
                    *entry = winner;
                }
            }
        }
    }

    fn half(&self, vertical: bool, line: usize, index: usize) -> f32 {
        self.edges
            .get(&(vertical, line, index))
            .map_or(0., Winner::half)
    }

    fn widths(&self, area: Area) -> taffy::Rect<f32> {
        let a = area.physical(self.cols, self.rtl);
        let vertical = |line| {
            (a.top..a.bottom)
                .map(|i| self.half(true, line, i))
                .fold(0., f32::max)
        };
        let horizontal = |line| {
            (a.left..a.right)
                .map(|i| self.half(false, line, i))
                .fold(0., f32::max)
        };
        taffy::Rect {
            top: horizontal(a.top),
            right: vertical(a.right),
            bottom: horizontal(a.bottom),
            left: vertical(a.left),
        }
    }

    pub(super) fn resolve(
        tree: &mut LayoutTree,
        table: BoxId,
        rows: &[Row],
        columns: &[BoxId],
        cells: &[Cell],
        cols: usize,
        rtl: bool,
    ) -> Option<Self> {
        // Keep pathological sparse spans from expanding to an unbounded
        // grid. Vertical writing still uses the ordinary border path.
        if rows.is_empty()
            || cols == 0
            || tree.axes.vertical()
            || cols.saturating_mul(rows.len()) > 1_000_000
        {
            return None;
        }
        let mut grid = Grid {
            edges: BTreeMap::new(),
            cols,
            rtl,
        };
        let whole = Area {
            top: 0,
            bottom: rows.len(),
            left: 0,
            right: cols,
        };
        grid.add(tree, table, whole, 0);

        let mut pos = 0;
        let mut groups = Vec::<(BoxId, Area)>::new();
        for &column in columns {
            let end = (pos + usize::from(tree.boxes[column].spans.0)).min(cols);
            if end <= pos {
                break;
            }
            let area = Area {
                left: pos,
                right: end,
                ..whole
            };
            if let Some(parent) = tree.boxes[column].parent.filter(|&id| id != table) {
                if let Some((_, bounds)) = groups.last_mut().filter(|(id, _)| *id == parent) {
                    bounds.right = end;
                } else {
                    groups.push((parent, area));
                }
            }
            let group = tree.boxes[column].style.clone_display().inside()
                == super::Inside::TableColumnGroup;
            grid.add(tree, column, area, if group { 1 } else { 2 });
            pos = end;
        }
        for (id, area) in groups {
            grid.add(tree, id, area, 1);
        }
        let mut i = 0;
        while i < rows.len() {
            let mut end = i + 1;
            if let Some(group) = rows[i].group {
                while end < rows.len() && rows[end].group == Some(group) {
                    end += 1;
                }
                grid.add(
                    tree,
                    group,
                    Area {
                        top: i,
                        bottom: end,
                        ..whole
                    },
                    3,
                );
            }
            for (index, row) in rows.iter().enumerate().take(end).skip(i) {
                if let Some(row) = row.id {
                    grid.add(
                        tree,
                        row,
                        Area {
                            top: index,
                            bottom: index + 1,
                            ..whole
                        },
                        4,
                    );
                }
            }
            i = end;
        }
        let area = |cell: &Cell| Area {
            left: cell.col,
            right: cell.col + cell.cols,
            top: cell.row,
            bottom: cell.row + cell.rows,
        };
        for cell in cells {
            grid.add(tree, cell.id, area(cell), 5);
        }
        // No row/column border passes through a cell spanning that line.
        for cell in cells {
            let a = area(cell).physical(cols, rtl);
            for x in a.left + 1..a.right {
                for y in a.top..a.bottom {
                    grid.edges.remove(&(true, x, y));
                }
            }
            for y in a.top + 1..a.bottom {
                for x in a.left..a.right {
                    grid.edges.remove(&(false, y, x));
                }
            }
        }
        tree.collapsed.insert(table, grid.widths(whole));
        for cell in cells {
            tree.collapsed.insert(cell.id, grid.widths(area(cell)));
        }
        Some(grid)
    }

    pub(super) fn paint_edges(
        &self,
        xs: &[f32],
        ys: &[f32],
        left: f32,
        top: f32,
    ) -> Vec<TableEdge> {
        let x = |index| {
            left + if self.rtl {
                xs[self.cols] - xs[self.cols - index]
            } else {
                xs[index]
            }
        };
        let y = |index: usize| top + ys[index];
        let extension = |vertical, line, index: usize| {
            self.half(vertical, line, index).max(
                index
                    .checked_sub(1)
                    .map_or(0., |i| self.half(vertical, line, i)),
            )
        };
        let mut segments: Vec<_> = self.edges.iter().filter(|(_, w)| w.half() > 0.).collect();
        segments.sort_by_key(|(_, w)| w.priority());
        segments
            .into_iter()
            .map(|(&(vertical, line, segment), winner)| {
                let start = extension(!vertical, segment, line);
                let end = extension(!vertical, segment + 1, line);
                let rect = if vertical {
                    Rect::new(
                        x(line) - winner.half(),
                        y(segment) - start,
                        winner.width,
                        y(segment + 1) - y(segment) + start + end,
                    )
                } else {
                    Rect::new(
                        x(segment) - start,
                        y(line) - winner.half(),
                        x(segment + 1) - x(segment) + start + end,
                        winner.width,
                    )
                };
                TableEdge {
                    rect,
                    source: winner.source,
                    side: winner.side,
                }
            })
            .collect()
    }
}
