//! Inline decoration is painted behind every glyph on the line. Coalesce
//! adjacent runs of the same span so an alpha background is applied once.
use super::*;
use style::values::computed::{BorderStyle, image::Image};

fn decorated(style: &ComputedValues) -> bool {
    let border = style.get_border();
    !background_color(style).is_transparent()
        || !style.get_effects().box_shadow.0.is_empty()
        || style
            .get_background()
            .background_image
            .0
            .iter()
            .any(|i| !matches!(i, Image::None))
        || [
            border.border_top_style,
            border.border_bottom_style,
            border.border_left_style,
            border.border_right_style,
        ]
        .iter()
        .any(|s| !matches!(s, BorderStyle::None | BorderStyle::Hidden))
}

impl Painter<'_> {
    pub(super) fn inline_backgrounds(&mut self, owner: BoxId, fixed: bool) {
        let tree = self.tree;
        let Some(context) = tree.inline_layout(owner) else {
            return;
        };
        let root = tree.element_of(owner);
        let mut spans = HashMap::<NodeId, usize>::new();
        let mut ordered = Vec::<(usize, NodeId, Vec<(usize, Rect)>)>::new();
        for (index, line) in context.lines().enumerate() {
            for item in line.items() {
                let (node, bounds) = match item {
                    PositionedLayoutItem::GlyphRun(run) => {
                        let node = LayoutTree::node_of_brush(run.style().brush);
                        if Some(node) == root
                            || self.dom.parent_element(node) == root && !self.dom.is_element(node)
                        {
                            continue;
                        }
                        (node, tree.run_rect(self.dom, owner, line.metrics(), &run))
                    }
                    PositionedLayoutItem::InlineBox(atom) => {
                        let Some(child) = tree.inline_child(atom.id) else {
                            continue;
                        };
                        let Some(node) = tree.get(child).node else {
                            continue;
                        };
                        (node, tree.border_box(child))
                    }
                };
                let mut current = if self.dom.is_element(node) && tree.inline_style(node).is_some()
                {
                    Some(node)
                } else {
                    self.dom.parent_element(node)
                };
                while let Some(n) = current {
                    if Some(n) == root {
                        break;
                    }
                    let Some(style) = tree.inline_style(n) else {
                        break;
                    };
                    if !self.other_inline_layer(owner, n)
                        && decorated(style)
                        && style.get_inherited_box().visibility
                            == style::computed_values::visibility::T::Visible
                    {
                        let pos = *spans.entry(n).or_insert_with(|| {
                            ordered.push((self.dom.ancestors(n).count(), n, Vec::new()));
                            ordered.len() - 1
                        });
                        let rects = &mut ordered[pos].2;
                        if let Some((prev, rect)) = rects.last_mut()
                            && *prev == index
                        {
                            *rect = rect.union(&bounds);
                        } else {
                            rects.push((index, bounds));
                        }
                    }
                    current = self.dom.parent_element(n);
                }
            }
        }
        ordered.sort_by_key(|s| s.0);
        for (_, node, fragments) in ordered {
            let Some(style) = tree.inline_style(node) else {
                continue;
            };
            let len = fragments.len();
            for (i, (_, rect)) in fragments.into_iter().enumerate() {
                let (outer, padding) = tree.inline_edges(owner, node, rect, i == 0, i + 1 == len);
                let outer = backgrounds::snap(self.to_output(outer, fixed));
                let padding = backgrounds::snap(self.to_output(padding, fixed));
                self.box_shadows(style, outer, padding, false);
                if self.off_output(outer) {
                    continue;
                }
                let content = backgrounds::snap(self.to_output(rect, fixed));
                let corners = self.corners(style, outer).and_then(|radii| {
                    let mut shape = canvas::Path2d::default();
                    shape.round_rect(outer.x, outer.y, outer.width, outer.height, radii);
                    shape.finish()
                });
                self.with_corner_clip(corners, |painter| {
                    painter.fill_rect(outer, background_color(style));
                    painter.background_layers(owner, style, outer, padding, content, None);
                    painter.box_shadows(style, outer, padding, true);
                    painter.paint_borders(owner, outer, padding, style);
                });
            }
        }
    }
}
