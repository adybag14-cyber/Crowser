//! CSS gap decorations in the stacking layer behind grid and flex items.
use super::{BoxId, BoxKind, Painter, Rect, Rgba, backgrounds};
use catpaw_layout::gaps::Segment;
use style::values::computed::{BorderStyle, Length, RuleInset, RuleOverlap};

struct Rule<'a> {
    style: BorderStyle,
    width: f32,
    crossing: f32,
    color: Rgba,
    cap: [&'a RuleInset; 2],
    junction: [&'a RuleInset; 2],
}

impl Rule<'_> {
    fn inset(&self, end: bool, gap: Option<f32>) -> f32 {
        let side = usize::from(end);
        let inset = if gap.is_some() {
            self.junction[side]
        } else {
            self.cap[side]
        };
        match inset {
            RuleInset::OverlapJoin => gap.map_or(0., |size| -(size + self.crossing) * 0.5),
            RuleInset::LengthPercentage(length) => {
                length.resolve(Length::new(gap.unwrap_or(0.))).px()
            }
        }
    }
}

impl Painter<'_> {
    pub(super) fn paint_gap_rules(&mut self, id: BoxId, fixed: bool) {
        let tree = self.tree;
        let b = tree.get(id);
        if !matches!(b.kind, BoxKind::Grid | BoxKind::Flex) && tree.columns(id).is_empty() {
            return;
        }
        let r = b.style.get_column();
        let current = b.style.clone_color();
        let columns_first = r.rule_overlap == RuleOverlap::RowOverColumn;
        for columns in [columns_first, !columns_first] {
            let (styles, widths, colors, cross_styles, cross_widths, cap, junction) = if columns {
                (
                    &r.column_rule_style,
                    &r.column_rule_width,
                    &r.column_rule_color,
                    &r.row_rule_style,
                    &r.row_rule_width,
                    [&r.column_rule_inset_cap_start, &r.column_rule_inset_cap_end],
                    [
                        &r.column_rule_inset_junction_start,
                        &r.column_rule_inset_junction_end,
                    ],
                )
            } else {
                (
                    &r.row_rule_style,
                    &r.row_rule_width,
                    &r.row_rule_color,
                    &r.column_rule_style,
                    &r.column_rule_width,
                    [&r.row_rule_inset_cap_start, &r.row_rule_inset_cap_end],
                    [
                        &r.row_rule_inset_junction_start,
                        &r.row_rule_inset_junction_end,
                    ],
                )
            };
            if styles.all(|style| style.none_or_hidden()) {
                continue;
            }
            let draw = |s: Segment| {
                let style = *styles.at(s.index, s.count);
                if style.none_or_hidden() {
                    return;
                }
                let width = widths.at(s.index, s.count).0.to_f32_px();
                let crossing = if cross_styles.at(0, 1).none_or_hidden() {
                    0.
                } else {
                    cross_widths.at(0, 1).0.to_f32_px()
                };
                let color =
                    Rgba::from_style(&colors.at(s.index, s.count).resolve_to_absolute(&current));
                if width <= 0. || color.is_transparent() {
                    return;
                }
                let deco = Rule {
                    width,
                    crossing,
                    color,
                    style,
                    cap,
                    junction,
                };
                let a = s.from + deco.inset(s.reversed, s.start_gap);
                let b = s.to - deco.inset(!s.reversed, s.end_gap);
                if b <= a {
                    return;
                }
                let rect = if s.vertical {
                    Rect::new(s.center - deco.width / 2., a, deco.width, b - a)
                } else {
                    Rect::new(a, s.center - deco.width / 2., b - a, deco.width)
                };
                self.draw_rule(
                    self.to_output(rect, fixed),
                    s.vertical,
                    deco.style,
                    deco.color,
                );
            };
            if b.kind == BoxKind::Grid {
                tree.grid_rules(id, columns, draw);
            } else if b.kind == BoxKind::Flex {
                tree.flex_rules(id, columns, draw);
            } else {
                tree.multicol_rules(id, columns, draw);
            }
        }
    }

    pub(super) fn draw_rule(
        &mut self,
        rect: Rect,
        vertical: bool,
        style: BorderStyle,
        color: Rgba,
    ) {
        let r = backgrounds::snap(rect);
        if r.width <= 0. || r.height <= 0. || self.off_output(r) {
            return;
        }
        let (length, width) = if vertical {
            (r.height, r.width)
        } else {
            (r.width, r.height)
        };
        let piece = |start: f32, offset: f32, len: f32, w: f32| {
            if vertical {
                Rect::new(r.x + offset, r.y + start, w, len)
            } else {
                Rect::new(r.x + start, r.y + offset, len, w)
            }
        };
        match style {
            BorderStyle::Double if width >= 3. => {
                let third = (width / 3.).round();
                self.fill_rect(piece(0., 0., length, third), color);
                self.fill_rect(piece(0., width - third, length, third), color);
            }
            BorderStyle::Dotted | BorderStyle::Dashed => {
                let dotted = style == BorderStyle::Dotted;
                let ink = if dotted { width } else { width * 3. };
                let n = ((length + ink) / (2. * ink)).round().max(1.);
                let step = if n > 1. {
                    (length - ink) / (n - 1.)
                } else {
                    length
                };
                if step <= 0. || !step.is_finite() {
                    return;
                }
                // Bound work by the output even with very long offscreen rules.
                let (origin, extent) = if vertical {
                    (r.y, self.pixmap.height() as f32)
                } else {
                    (r.x, self.pixmap.width() as f32)
                };
                let first = ((-origin - ink) / step).floor().max(0.) as usize;
                let last = n.min(((extent - origin) / step).ceil() + 1.) as usize;
                for i in first..last {
                    let part = piece(i as f32 * step, 0., ink.min(length), width);
                    if dotted && width > 2. {
                        if let Some(path) = tiny_skia::PathBuilder::from_circle(
                            part.x + part.width / 2.,
                            part.y + part.height / 2.,
                            width / 2.,
                        ) {
                            self.draw_clipped(
                                [part.x, part.y, part.right(), part.bottom()],
                                |canvas, clip| {
                                    canvas.fill_path(
                                        &path,
                                        &color.paint(),
                                        tiny_skia::FillRule::Winding,
                                        tiny_skia::Transform::identity(),
                                        clip,
                                    );
                                },
                            );
                        }
                    } else {
                        self.fill_rect(part, color);
                    }
                }
            }
            BorderStyle::None | BorderStyle::Hidden => {}
            _ => self.fill_rect(r, color),
        }
    }
}
