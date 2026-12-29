//! Text decorations follow the decorating element across inline descendants.
use super::{BoxId, LayoutTree, Painter, Rect, Rgba, TextDecorationLine as Line, parley};
use catpaw_text::Brush;
use style::computed_values::text_decoration_style::T as Pattern;
use style::values::computed::{BorderStyle, Length, LengthPercentageOrAuto, TextDecorationSkipInk};
use style::values::generics::text::GenericTextDecorationLength as Thickness;
use tiny_skia::{PathBuilder, Stroke, Transform};

pub(super) struct Decoration {
    line: Line,
    rect: Rect,
    pattern: Pattern,
    color: Rgba,
    vertical: bool,
    skip: bool,
}

impl Painter<'_> {
    pub(super) fn text_decorations(
        &self,
        id: BoxId,
        run: &parley::layout::GlyphRun<'_, Brush>,
        line: &parley::layout::LineMetrics,
        origin: (f32, f32),
    ) -> Vec<Decoration> {
        let tree = self.tree;
        let node = LayoutTree::node_of_brush(run.style().brush);
        let mut decorations = Vec::new();
        let mode = tree.get(id).style.writing_mode;
        let metrics = run.run().metrics();
        let scale = self.scale;
        let length = run.advance();
        if length <= 0. {
            return decorations;
        }
        // CSS decorations propagate through in-flow descendants. A child
        // can add a new line without erasing a line from its ancestor.
        let first = if self.dom.node(node).as_text().is_some() {
            self.dom.parent_element(node)
        } else {
            Some(node)
        };
        let mut decorate =
            |n, style: &style::properties::ComputedValues, span: Option<(f32, f32)>| {
                let text = style.get_text();
                let lines = text.text_decoration_line;
                if !lines.is_empty() {
                    let color = Rgba::from_style(
                        &text
                            .text_decoration_color
                            .resolve_to_absolute(&style.clone_color()),
                    );
                    let size = style.clone_font_size().used_size().px();
                    let basis = Length::new(size);
                    let (start, length) =
                        span.unwrap_or_else(|| self.decoration_span(id, n, style, run, line));
                    let (dx, dy) =
                        tree.inline_offset(self.dom, id, n, line, metrics.ascent, metrics.descent);
                    let origin = (origin.0 + dx * scale, origin.1 + dy * scale);
                    let offset = match &style.get_inherited_text().text_underline_offset {
                        LengthPercentageOrAuto::LengthPercentage(v) => v.resolve(basis).px(),
                        LengthPercentageOrAuto::Auto => (size / 12.).max(1.),
                    };
                    for kind in [Line::UNDERLINE, Line::OVERLINE, Line::LINE_THROUGH] {
                        if !lines.contains(kind) || color.is_transparent() {
                            continue;
                        }
                        let thickness = match &text.text_decoration_thickness {
                            Thickness::LengthPercentage(length) => length.resolve(basis).px(),
                            Thickness::FromFont => {
                                let t = if kind == Line::LINE_THROUGH {
                                    metrics.strikethrough_size
                                } else {
                                    metrics.underline_size
                                };
                                if t > 0. && t <= size { t } else { size / 14. }
                            }
                            Thickness::Auto => size / 14.,
                        }
                        .max(1. / scale);
                        let pattern = style.clone_text_decoration_style();
                        let weight = if pattern == Pattern::Double {
                            thickness * 3.
                        } else {
                            thickness
                        };
                        let rect = if mode.is_vertical() {
                            let middle = (line.block_min_coord + line.block_max_coord) * 0.5;
                            let x = if mode.is_vertical_rl() {
                                tree.content_box(id).width - middle
                            } else {
                                middle
                            };
                            let y = if mode.is_sideways_lr() {
                                tree.content_box(id).height - start - length
                            } else {
                                start
                            };
                            let side = if kind == Line::LINE_THROUGH {
                                x - weight * 0.5
                            } else if kind == Line::OVERLINE {
                                x + size * 0.5
                            } else {
                                x - size * 0.5 - offset - weight
                            };
                            Rect::new(
                                origin.0 + side * scale,
                                origin.1 + y * scale,
                                weight * scale,
                                length * scale,
                            )
                        } else {
                            let y = if kind == Line::OVERLINE {
                                run.baseline() - metrics.ascent - weight
                            } else if kind == Line::UNDERLINE {
                                run.baseline() + offset
                            } else {
                                run.baseline() - metrics.strikethrough_offset - weight * 0.5
                            };
                            Rect::new(
                                origin.0 + start * scale,
                                origin.1 + y * scale,
                                length * scale,
                                weight * scale,
                            )
                        };
                        if !self.off_output(rect) {
                            decorations.push(Decoration {
                                line: kind,
                                rect,
                                pattern,
                                color,
                                vertical: mode.is_vertical(),
                                skip: style.get_inherited_text().text_decoration_skip_ink
                                    != TextDecorationSkipInk::None,
                            });
                        }
                    }
                }
            };
        if let Some(style) = tree.generated_style(run.style().brush, run.style().source_tag) {
            decorate(node, style, None);
        }
        for n in std::iter::successors(first, |&p| self.dom.parent_element(p)) {
            let owner = tree.box_of(n);
            let style = owner
                .map(|b| &tree.get(b).style)
                .or_else(|| tree.inline_style(n));
            let Some(style) = style else { continue };
            decorate(n, style, None);
            if let Some(c) = owner {
                let b = tree.get(c);
                if b.style.get_box().float.is_floating()
                    || b.style.clone_display().outside()
                        == style::values::specified::box_::DisplayOutside::Inline
                    || matches!(
                        b.positioning,
                        catpaw_layout::Positioning::Absolute | catpaw_layout::Positioning::Fixed
                    )
                {
                    break;
                }
            }
        }
        // Compute thickness, offset, line position, glyph skipping and
        // pattern with the same metrics as an ordinary decorated run.
        if !self.highlights.is_empty() {
            let bounds = tree.run_rect(self.dom, id, line, run);
            for mark in self
                .highlights
                .iter()
                .filter(|m| m.owner == id && m.node == node)
            {
                let Some(style) = &mark.decoration else {
                    continue;
                };
                let r = mark.rect;
                let left = bounds.x.max(r.x);
                let right = bounds.right().min(r.right());
                let top = bounds.y.max(r.y);
                let bottom = bounds.bottom().min(r.bottom());
                if right <= left || bottom <= top {
                    continue;
                }
                let (delta, width) = if mode.is_sideways_lr() {
                    (bounds.bottom() - bottom, bottom - top)
                } else if mode.is_vertical() {
                    (top - bounds.y, bottom - top)
                } else {
                    (left - bounds.x, right - left)
                };
                decorate(node, style, Some((run.offset() + delta, width)));
            }
        }
        decorations
    }

    /// Inset the continuous decoration once across the styled runs.
    /// Cloned decorations get independent endpoints on each line.
    fn decoration_span(
        &self,
        id: BoxId,
        source: catpaw_dom::NodeId,
        style: &style::properties::ComputedValues,
        run: &parley::layout::GlyphRun<'_, Brush>,
        line: &parley::layout::LineMetrics,
    ) -> (f32, f32) {
        use style::values::computed::TextDecorationInset;
        let length = run.advance();
        let natural = (run.offset(), length);
        let inset = &style.get_text().text_decoration_inset;
        let resolve = |basis| match inset {
            TextDecorationInset::Auto => (1., 1.),
            TextDecorationInset::LengthPercentage { start, end } => (
                start.resolve(Length::new(basis)).px(),
                end.resolve(Length::new(basis)).px(),
            ),
        };
        if resolve(0.) == (0., 0.) && resolve(1.) == (0., 0.) {
            return natural;
        }
        let Some(layout) = self.tree.inline_layout(id) else {
            return natural;
        };
        let cloned = style.clone_box_decoration_break()
            == style::computed_values::box_decoration_break::T::Clone;
        let rtl = !style.writing_mode.is_bidi_ltr();
        let (mut before, mut width, mut total) = (0., 0., 0.);
        let mut low = f32::INFINITY;
        for fragment in layout.lines() {
            let current = std::ptr::eq(fragment.metrics(), line);
            if !current && cloned {
                continue;
            }
            let (mut left, mut right) = (f32::INFINITY, f32::NEG_INFINITY);
            for item in fragment.items() {
                let parley::PositionedLayoutItem::GlyphRun(candidate) = item else {
                    continue;
                };
                let text = LayoutTree::node_of_brush(candidate.style().brush);
                if source != text && !self.dom.ancestors(text).any(|p| p == source) {
                    continue;
                }
                left = left.min(candidate.offset());
                right = right.max(candidate.offset() + candidate.advance());
            }
            if right <= left {
                continue;
            }
            if current {
                before = total;
                low = left;
                width = right - left;
            }
            total += right - left;
        }
        if !low.is_finite() {
            return natural;
        }
        let left = run.offset() - low;
        let logical = before + if rtl { width - left - length } else { left };
        let (a, b) = resolve(total);
        let trim = |value: f32, preceding: f32| {
            if preceding.abs() < 0.01 {
                value
            } else {
                (value - preceding).max(0.)
            }
        };
        let first = trim(a, logical);
        let last = trim(b, total - logical - length);
        (
            run.offset() + if rtl { last } else { first },
            (length - first - last).max(0.),
        )
    }

    pub(super) fn draw_text_lines(
        &mut self,
        lines: &[Decoration],
        run: &parley::layout::GlyphRun<'_, Brush>,
        origin: (f32, f32),
        foreground: bool,
    ) {
        for d in lines {
            if foreground != (d.line == Line::LINE_THROUGH) {
                continue;
            }
            if !d.skip || d.vertical || foreground {
                self.decoration_piece(d, d.rect);
                continue;
            }
            let scale = self.scale;
            let mut start = d.rect.x;
            let inset = d.rect.height.min(3. * scale);
            for glyph in run.positioned_glyphs() {
                let Some(path) = self.glyph_path(
                    run.run().font(),
                    glyph.id,
                    run.run().font_size(),
                    run.run().normalized_coords(),
                ) else {
                    continue;
                };
                let ink = path.bounds();
                let y = origin.1 + (glyph.y + ink.y()) * scale;
                if y + ink.height() * scale <= d.rect.y || y >= d.rect.bottom() {
                    continue;
                }
                let x = origin.0 + (glyph.x + ink.x()) * scale;
                let end = (x - inset).min(d.rect.right());
                if end > start {
                    self.decoration_piece(
                        d,
                        Rect::new(start, d.rect.y, end - start, d.rect.height),
                    );
                }
                start = start.max(x + ink.width() * scale + inset);
            }
            if start < d.rect.right() {
                self.decoration_piece(
                    d,
                    Rect::new(start, d.rect.y, d.rect.right() - start, d.rect.height),
                );
            }
        }
    }

    fn decoration_piece(&mut self, d: &Decoration, r: Rect) {
        let pattern = match d.pattern {
            Pattern::Double => BorderStyle::Double,
            Pattern::Dotted => BorderStyle::Dotted,
            Pattern::Dashed => BorderStyle::Dashed,
            Pattern::Solid => BorderStyle::Solid,
            Pattern::Wavy => {
                let (length, w, origin, clip) = if d.vertical {
                    (r.height, r.width, r.y, self.pixmap.height())
                } else {
                    (r.width, r.height, r.x, self.pixmap.width())
                };
                let period = 6. * w;
                if !period.is_finite() || period <= 0. || length <= 0. {
                    return;
                }
                let point = |t: f32, v: f32| {
                    if d.vertical {
                        (r.x + v, r.y + t)
                    } else {
                        (r.x + t, r.y + v)
                    }
                };
                let mut pb = PathBuilder::new();
                let first = (-origin / period).floor().max(0.) as usize;
                let last = (length.min(clip as f32 - origin + period) / period).ceil() as usize;
                let (x, y) = point(first as f32 * period, w * 0.5);
                pb.move_to(x, y);
                for index in first..last {
                    let a = index as f32 * period;
                    for (offset, sign) in [(0., 1.), (0.5, -1.)] {
                        let t = a + offset * period;
                        if t >= length {
                            break;
                        }
                        let step = (length - t).min(period * 0.5);
                        let (cx, cy) = point(t + 0.5 * step, w * (0.5 + sign * 2.));
                        let (x, y) = point(t + step, w * 0.5);
                        pb.quad_to(cx, cy, x, y);
                    }
                }
                if let Some(path) = pb.finish() {
                    self.draw_clipped(
                        [
                            r.x - 2. * w,
                            r.y - 2. * w,
                            r.right() + 2. * w,
                            r.bottom() + 2. * w,
                        ],
                        |pix, mask| {
                            pix.stroke_path(
                                &path,
                                &d.color.paint(),
                                &Stroke {
                                    width: w,
                                    ..Default::default()
                                },
                                Transform::identity(),
                                mask,
                            );
                        },
                    );
                }
                return;
            }
            _ => return,
        };
        self.draw_rule(r, d.vertical, pattern, d.color);
    }
}
