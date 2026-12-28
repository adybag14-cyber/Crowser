//! Geometry of CSS gap decorations. Positions are physical CSS pixels.
use crate::{BoxId, LayoutTree, Positioning};
use style::computed_values::flex_direction::T as Direction;
use style::values::computed::{RuleBreak, RuleVisibilityItems as Visibility};

/// One continuous decoration. A missing cross gap means a cap at the
/// content edge. The paint stage applies insets and device scaling.
#[derive(Clone, Copy)]
pub struct Segment {
    pub index: usize,
    pub count: usize,
    pub vertical: bool,
    pub center: f32,
    pub from: f32,
    pub to: f32,
    pub start_gap: Option<f32>,
    pub end_gap: Option<f32>,
    pub reversed: bool,
}

type Track = (f32, f32);

fn center(a: Track, b: Track) -> f32 {
    (a.1 + b.0) * 0.5
}
fn gap(a: Track, b: Track) -> f32 {
    (b.0 - a.1).max(0.)
}

impl LayoutTree {
    /// Resolve per-row and per-column rule fragments in a multicolumn
    /// box. Spanners separate column sets. A wrapped row may be shorter
    /// than the rows above it and still have visible empty tracks.
    pub fn multicol_rules(&self, id: BoxId, columns: bool, mut draw: impl FnMut(Segment)) {
        let parts = self.columns(id);
        if parts.is_empty() {
            return;
        }
        let style = &self.get(id).style;
        let rule = style.get_column();
        let mode = style.writing_mode;
        let content = self.content_box(id);
        let vertical = columns != mode.is_vertical();
        let (inline, block, extent) = if mode.is_vertical() {
            (content.y, content.x, content.height)
        } else {
            (content.x, content.y, content.width)
        };
        let rtl = !mode.is_bidi_ltr();
        let reverse = mode.is_vertical_rl();
        struct Row {
            start: f32,
            end: f32,
            span: bool,
            filled: usize,
        }
        let mut rows: Vec<Row> = Vec::new();
        let mut last = None;
        let mut slots = 0;
        let mut size = 0.;
        let mut gutter = 0.;
        for part in parts {
            let span = part.row % 2 == 1;
            if last != Some(part.row) {
                let rect = part.destination;
                let (s, e) = if span {
                    if part.vertical {
                        (rect.x, rect.right())
                    } else {
                        (rect.y, rect.bottom())
                    }
                } else {
                    (part.rule_start, part.rule_start + part.rule_length)
                };
                rows.push(Row {
                    start: block + s,
                    end: block + e,
                    span,
                    filled: 0,
                });
                last = Some(part.row);
            }
            if !span {
                let row = rows.last_mut().unwrap();
                row.filled += 1;
                slots = slots.max(row.filled);
                if !style.clone_column_count().is_auto() {
                    slots = slots.max(part.track_count);
                }
                size = if part.vertical {
                    part.destination.height
                } else {
                    part.destination.width
                };
                gutter = part.gutter;
            }
        }
        if slots == 0 {
            return;
        }
        let slot = |i: usize| {
            let at = i as f32 * (size + gutter);
            let lo = inline + if rtl { extent - size - at } else { at };
            (lo, lo + size)
        };
        if columns {
            if slots < 2 {
                return;
            }
            let count = slots - 1;
            // In multicol, normal column decorations stop at row gaps.
            // Normal row decorations continue across column gaps.
            let split = rule.column_rule_break != RuleBreak::None;
            let ignore_spanners = rule.column_rule_break == RuleBreak::None;
            for index in 0..count {
                let center = if rtl {
                    slot(index).0 - gutter * 0.5
                } else {
                    slot(index).1 + gutter * 0.5
                };
                let visible = |row: &Row| {
                    !row.span
                        && match rule.column_rule_visibility_items {
                            Visibility::All => true,
                            Visibility::Around => row.filled > index,
                            _ => row.filled > index + 1,
                        }
                };
                let mut i = 0;
                while i < rows.len() {
                    if !visible(&rows[i]) {
                        i += 1;
                        continue;
                    }
                    let start = i;
                    if !split {
                        while i + 1 < rows.len() {
                            let mut j = i + 1;
                            if ignore_spanners {
                                while j < rows.len() && rows[j].span {
                                    j += 1;
                                }
                            }
                            if j >= rows.len() || !visible(&rows[j]) {
                                break;
                            }
                            i = j;
                        }
                    }
                    let (before, after) = if reverse { (i, start) } else { (start, i) };
                    let neighbor_gap = |at: usize, previous: bool| {
                        if !split {
                            return None;
                        }
                        let step = if previous ^ reverse { -1isize } else { 1 };
                        let other = rows.get(at.checked_add_signed(step)?)?;
                        if other.span {
                            return None;
                        }
                        Some(if previous {
                            (rows[at].start - other.end).max(0.)
                        } else {
                            (other.start - rows[at].end).max(0.)
                        })
                    };
                    draw(Segment {
                        index,
                        count,
                        vertical,
                        center,
                        from: rows[before].start,
                        to: rows[after].end,
                        start_gap: neighbor_gap(before, true),
                        end_gap: neighbor_gap(after, false),
                        reversed: reverse,
                    });
                    i += 1;
                }
            }
        } else {
            let pairs: Vec<_> = rows
                .windows(2)
                .filter(|pair| !pair[0].span && !pair[1].span)
                .collect();
            for (index, pair) in pairs.iter().enumerate() {
                let (a, b) = (&pair[0], &pair[1]);
                let center = if reverse {
                    (a.start + b.end) * 0.5
                } else {
                    (a.end + b.start) * 0.5
                };
                let n = match rule.row_rule_visibility_items {
                    Visibility::Around => a.filled.max(b.filled),
                    Visibility::Between => a.filled.min(b.filled),
                    _ => slots,
                };
                let split = rule.row_rule_break == RuleBreak::Intersection;
                for i in 0..if split { n } else { 1 } {
                    let j = if split { i + 1 } else { n };
                    let (left, right) = if rtl { (j - 1, i) } else { (i, j - 1) };
                    let (from, to) = (slot(left).0, slot(right).1);
                    draw(Segment {
                        index,
                        count: pairs.len(),
                        vertical,
                        center,
                        from,
                        to,
                        start_gap: (from > inline + 0.001).then_some(gutter),
                        end_gap: (to < inline + extent - 0.001).then_some(gutter),
                        reversed: rtl,
                    });
                }
            }
        }
    }

    /// Return segments between grid tracks, respecting spanning grid items
    /// and the visibility of each adjacent track.
    pub fn grid_rules(&self, id: BoxId, columns: bool, mut draw: impl FnMut(Segment)) {
        let Some(grid) = self.grid_tracks.get(&id) else {
            return;
        };
        let style = &self.get(id).style;
        let rules = style.get_column();
        let (breaking, visibility, main, cross) = if columns {
            (
                rules.column_rule_break,
                rules.column_rule_visibility_items,
                &grid.columns,
                &grid.rows,
            )
        } else {
            (
                rules.row_rule_break,
                rules.row_rule_visibility_items,
                &grid.rows,
                &grid.columns,
            )
        };
        if main.positions.len() < 2 {
            return;
        }
        let bounds = self.border_box(id);
        let content = self.content_box(id);
        let mode = style.writing_mode;
        let vertical = columns != mode.is_vertical();
        let reversed = if columns {
            mode.is_vertical_rl()
        } else {
            !mode.is_bidi_ltr()
        };
        let (sx, sy) = self
            .get(id)
            .node
            .and_then(|n| self.scroll_offsets.get(&n))
            .copied()
            .unwrap_or_default();
        let (origin, first, last, cross_origin) = if vertical {
            (
                bounds.x - sx,
                content.y - sy,
                content.bottom() - sy,
                bounds.y - sy,
            )
        } else {
            (
                bounds.y - sy,
                content.x - sx,
                content.right() - sx,
                bounds.x - sx,
            )
        };
        // Retain original placement indices when a run of empty
        // auto-fit tracks collapses to a single visible gap.
        let live = |collapsed: &[bool]| {
            collapsed
                .iter()
                .enumerate()
                .filter_map(|(i, &hidden)| (!hidden).then_some(i))
                .collect::<Vec<_>>()
        };
        let slots = live(&main.collapsed);
        let others = live(&cross.collapsed);
        let cross_tracks: Vec<Track> = others
            .iter()
            .map(|&i| {
                let p = cross.positions[i];
                (p.start, p.end)
            })
            .collect();
        let n = cross_tracks.len();
        // Decorations follow the tracks, including overflow outside the
        // container. Free space beyond the last track is not a gutter.
        let backwards = cross_tracks
            .first()
            .zip(cross_tracks.last())
            .is_some_and(|(a, b)| a.0 > b.0);
        let first = cross_tracks.first().map_or(first, |track| {
            cross_origin + if backwards { track.1 } else { track.0 }
        });
        let last = cross_tracks.last().map_or(last, |track| {
            cross_origin + if backwards { track.0 } else { track.1 }
        });
        let gap_size = |i: usize| {
            if backwards {
                gap(cross_tracks[i], cross_tracks[i - 1])
            } else {
                gap(cross_tracks[i - 1], cross_tracks[i])
            }
        };
        let (cross_visibility, cross_break) = if columns {
            (rules.row_rule_visibility_items, rules.row_rule_break)
        } else {
            (rules.column_rule_visibility_items, rules.column_rule_break)
        };
        let mut occupancy = vec![0u8; n];
        let mut spanning = vec![0u8; n + 1];
        let mut junction = vec![false; n + 1];
        for (index, pair) in slots.windows(2).enumerate() {
            if !columns
                && self
                    .suppressed_row_gaps
                    .get(&id)
                    .and_then(|cuts| cuts.get(pair[0]))
                    .copied()
                    .unwrap_or(false)
            {
                continue;
            }
            let mut pos = (main.positions[pair[0]].end + main.positions[pair[1]].start) * 0.5;
            if vertical && mode.is_vertical_rl() && !columns {
                pos = bounds.width - pos;
            }
            let mid = origin + pos;
            let mut emit = |lo: usize, hi: usize, junction: &[bool]| {
                let (mut from, mut start_gap) = if lo == 0 {
                    (first, None)
                } else {
                    (
                        cross_origin
                            + if backwards {
                                cross_tracks[lo].1
                            } else {
                                cross_tracks[lo].0
                            },
                        junction[lo].then(|| gap_size(lo)),
                    )
                };
                let (mut to, mut end_gap) = if hi == n {
                    (last, None)
                } else {
                    (
                        cross_origin
                            + if backwards {
                                cross_tracks[hi - 1].0
                            } else {
                                cross_tracks[hi - 1].1
                            },
                        junction[hi].then(|| gap_size(hi)),
                    )
                };
                if backwards {
                    std::mem::swap(&mut from, &mut to);
                    std::mem::swap(&mut start_gap, &mut end_gap);
                }
                if !vertical && columns && mode.is_vertical_rl() {
                    let axis = 2. * cross_origin + bounds.width;
                    (from, to) = (axis - to, axis - from);
                    std::mem::swap(&mut start_gap, &mut end_gap);
                }
                draw(Segment {
                    vertical,
                    index,
                    count: slots.len() - 1,
                    center: mid,
                    from,
                    to,
                    start_gap,
                    end_gap,
                    reversed,
                });
            };
            let filter = matches!(visibility, Visibility::Around | Visibility::Between);
            if n == 0 || (breaking == RuleBreak::None && !filter) {
                emit(0, n, &junction);
                continue;
            }
            occupancy.fill(0);
            spanning.fill(0);
            // Bits 0/1 are occupied cells on either side. Bit 2 is one
            // item crossing the line. No full two-dimensional matrix.
            for item in &grid.items {
                let (a, b, c, d) = if columns {
                    (
                        item.column_start,
                        item.column_end,
                        item.row_start,
                        item.row_end,
                    )
                } else {
                    (
                        item.row_start,
                        item.row_end,
                        item.column_start,
                        item.column_end,
                    )
                };
                let occupied =
                    |slot: usize| usize::from(a) <= slot + 1 && slot + 1 < usize::from(b);
                let bits = match (occupied(pair[0]), occupied(pair[1])) {
                    (false, false) => continue,
                    (true, false) => 1,
                    (false, true) => 2,
                    (true, true) => 7,
                };
                let start = others.partition_point(|&slot| slot + 1 < usize::from(c));
                let end = others.partition_point(|&slot| slot + 1 < usize::from(d));
                if start + 1 < end {
                    for edges in &mut spanning[start + 1..end] {
                        *edges |= bits & 3;
                    }
                }
                for cell in occupancy[start..end].iter_mut() {
                    *cell |= bits;
                }
            }
            // At a dangling endpoint the cap inset applies. A pair of
            // spanning items on opposite sides removes the intersection.
            for i in 1..n {
                let before = occupancy[i - 1] & 3;
                let after = occupancy[i] & 3;
                let available = match cross_visibility {
                    Visibility::Around => before | after,
                    Visibility::Between => before & after,
                    _ => 3,
                };
                let blocked = if cross_break == RuleBreak::None {
                    0
                } else {
                    spanning[i]
                };
                junction[i] = available & !blocked != 0;
            }
            let mut start = None;
            for (i, &bits) in occupancy.iter().enumerate() {
                let painted = (breaking == RuleBreak::None || bits & 4 == 0)
                    && match visibility {
                        Visibility::Around => bits & 3 != 0,
                        Visibility::Between => bits & 3 == 3,
                        _ => true,
                    };
                if painted {
                    let lo = *start.get_or_insert(i);
                    if breaking == RuleBreak::Intersection && spanning[i + 1] != 3 {
                        emit(lo, i + 1, &junction);
                        start = None;
                    }
                } else if let Some(lo) = start.take() {
                    emit(lo, i, &junction);
                }
            }
            if let Some(lo) = start {
                emit(lo, n, &junction);
            }
        }
    }

    /// Group flex items by their cross-axis extent. The main-axis
    /// decorations stay in their own line when line breaks differ.
    pub fn flex_rules(&self, id: BoxId, columns: bool, mut draw: impl FnMut(Segment)) {
        let b = self.get(id);
        let style = &b.style;
        let mode = style.writing_mode;
        let row = matches!(
            style.get_position().flex_direction,
            Direction::Row | Direction::RowReverse
        );
        let vertical = columns != mode.is_vertical();
        let horizontal_main = row != mode.is_vertical();
        let along_line = columns == row;
        let rules = style.get_column();
        let breaking = if columns {
            rules.column_rule_break
        } else {
            rules.row_rule_break
        };
        let reversed = if columns {
            mode.is_vertical_rl()
        } else {
            !mode.is_bidi_ltr()
        };
        let (sx, sy) = b
            .node
            .and_then(|n| self.scroll_offsets.get(&n))
            .copied()
            .unwrap_or_default();
        let c = self.content_box(id).translate(-sx, -sy);
        let axes = |r: crate::Rect| {
            if horizontal_main {
                ((r.x, r.right()), (r.y, r.bottom()))
            } else {
                ((r.y, r.bottom()), (r.x, r.right()))
            }
        };
        let (main, cross) = axes(c);
        let mut items: Vec<_> = self
            .children(id)
            .iter()
            .filter(|&&child| {
                !matches!(
                    self.get(child).positioning,
                    Positioning::Absolute | Positioning::Fixed
                )
            })
            .map(|&child| axes(self.margin_box(child)))
            .collect();
        items.sort_by(|a, b| a.1.0.total_cmp(&b.1.0));
        let mut lines: Vec<(Track, Vec<Track>)> = Vec::new();
        for (item, extent) in items {
            if let Some((line, items)) = lines.last_mut()
                && (extent.0 < line.1 - 0.01 || extent.0 == line.0)
            {
                line.1 = line.1.max(extent.1);
                items.push(item);
            } else {
                lines.push((extent, vec![item]));
            }
        }
        for (_, items) in &mut lines {
            items.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        if along_line {
            for (i, (line, items)) in lines.iter().enumerate() {
                let prev = i.checked_sub(1).map(|j| lines[j].0);
                let next = lines.get(i + 1).map(|l| l.0);
                for (index, pair) in items.windows(2).enumerate() {
                    draw(Segment {
                        index,
                        count: items.len() - 1,
                        vertical,
                        center: center(pair[0], pair[1]),
                        reversed,
                        from: prev.map_or(cross.0, |p| {
                            if breaking == RuleBreak::None {
                                center(p, *line)
                            } else {
                                line.0
                            }
                        }),
                        to: next.map_or(cross.1, |p| {
                            if breaking == RuleBreak::None {
                                center(*line, p)
                            } else {
                                line.1
                            }
                        }),
                        start_gap: prev.map(|p| gap(p, *line)),
                        end_gap: next.map(|p| gap(*line, p)),
                    });
                }
            }
        } else {
            for (index, pair) in lines.windows(2).enumerate() {
                let mid = center(pair[0].0, pair[1].0);
                let mut from = main.0;
                let mut start_gap = None;
                if breaking == RuleBreak::Intersection {
                    let mut cuts: Vec<_> = pair
                        .iter()
                        .flat_map(|(_, items)| items.windows(2).map(|p| (p[0].1, p[1].0)))
                        .collect();
                    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
                    for (a, b) in cuts {
                        let g = Some((b - a).max(0.));
                        if a > from {
                            draw(Segment {
                                vertical,
                                index,
                                count: lines.len() - 1,
                                center: mid,
                                from,
                                to: a,
                                start_gap,
                                end_gap: g,
                                reversed,
                            });
                        }
                        from = from.max(b);
                        start_gap = g;
                    }
                }
                draw(Segment {
                    vertical,
                    index,
                    count: lines.len() - 1,
                    center: mid,
                    from,
                    to: main.1,
                    start_gap,
                    end_gap: None,
                    reversed,
                });
            }
        }
    }
}
