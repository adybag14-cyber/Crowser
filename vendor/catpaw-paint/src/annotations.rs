//! Emphasis and ruby share the annotation band on the edge of a text run.
//! The base is shaped in the ordinary paragraph with no extra advancing marks.
use super::{BoxId, LayoutTree, Painter, Rgba, parley, text_color};
use catpaw_text::Brush;
use style::properties::ComputedValues;
use style::values::computed::TextEmphasisStyle;
use style::values::specified::text::TextEmphasisShapeKeyword as Shape;

fn mark_text(value: &TextEmphasisStyle) -> &str {
    match value {
        TextEmphasisStyle::None => "",
        TextEmphasisStyle::String(s) => s.as_ref(),
        TextEmphasisStyle::Keyword { fill, shape } => match (shape, fill.is_filled()) {
            (Shape::Dot, true) => "\u{2022}",
            (Shape::Dot, false) => "\u{25e6}",
            (Shape::Circle, true) => "\u{25cf}",
            (Shape::Circle, false) => "\u{25cb}",
            (Shape::DoubleCircle, true) => "\u{25c9}",
            (Shape::DoubleCircle, false) => "\u{25ce}",
            (Shape::Triangle, true) => "\u{25b2}",
            (Shape::Triangle, false) => "\u{25b3}",
            (Shape::Sesame, true) => "\u{fe45}",
            (Shape::Sesame, false) => "\u{fe46}",
        },
    }
}

impl Painter<'_> {
    pub(super) fn annotations(
        &mut self,
        id: BoxId,
        style: &ComputedValues,
        run: &parley::layout::GlyphRun<'_, Brush>,
        line: &parley::layout::LineMetrics,
        origin: (f32, f32),
    ) {
        let tree = self.tree;
        let dom = self.dom;
        let node = LayoutTree::node_of_brush(run.style().brush);
        let ruby = tree.ruby_text(node);
        let inherited = style.get_inherited_text();
        let mark = mark_text(&inherited.text_emphasis_style);
        if ruby.is_none() && mark.is_empty() {
            return;
        }
        let vertical = tree.get(id).style.writing_mode.is_vertical();
        let scale = self.scale;
        let mut place = |label: &parley::Layout<Brush>,
                         center: f32,
                         under: bool,
                         color: Rgba,
                         origin: (f32, f32)| {
            let r = tree.annotation_rect(id, line, run, label, center, under);
            self.paint_layout(
                label,
                origin.0 + r.x * self.scale,
                origin.1 + r.y * self.scale,
                color,
            );
        };
        let mut occupied = None;
        if let Some((annotation, s, under)) = ruby
            && s.get_inherited_box().visibility == style::computed_values::visibility::T::Visible
        {
            let content = dom.text_content(annotation);
            if !content.trim().is_empty() {
                let metrics = run.run().metrics();
                let offset =
                    |text| tree.inline_offset(dom, id, text, line, metrics.ascent, metrics.descent);
                let (ax, ay) = offset(annotation);
                let (bx, by) = offset(node);
                let label = tree.annotation_text(s, content.trim(), false);
                place(
                    &label,
                    run.offset() + run.advance() * 0.5,
                    under,
                    text_color(s),
                    (origin.0 + (ax - bx) * scale, origin.1 + (ay - by) * scale),
                );
                occupied = Some(under);
            }
        }
        if mark.is_empty() {
            return;
        }
        let under = LayoutTree::emphasis_under(dom, node, style, vertical);
        if occupied == Some(under) {
            return;
        }
        let color = Rgba::from_style(
            &inherited
                .text_emphasis_color
                .resolve_to_absolute(&style.clone_color()),
        );
        let label = tree.annotation_text(style, mark, true);
        let mut offset = run.offset();
        // Cluster boundaries keep combining marks together. A shaping run
        // may contain several differently styled glyph runs.
        for cluster in run.run().visual_clusters() {
            if cluster.first_style().brush != run.style().brush {
                continue;
            }
            let advance = cluster.advance();
            if advance > 0.
                && !cluster.is_hard_line_break()
                && tree.emphasis_on_cluster(id, cluster.text_range())
            {
                place(&label, offset + advance * 0.5, under, color, origin);
            }
            offset += advance;
        }
    }
}
