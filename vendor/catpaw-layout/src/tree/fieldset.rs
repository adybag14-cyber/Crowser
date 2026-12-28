//! Place an in-flow legend across the fieldset's block-start border.
//! The other children retain the fieldset's inner layout mode.
use super::*;
use crate::Positioning;
use style::values::specified::align::AlignFlags;

impl LayoutTree {
    pub(super) fn compute_fieldset(&mut self, id: BoxId, mut inputs: LayoutInput) -> LayoutOutput {
        let legend = self.boxes[id].children[0];
        let parent = self.style_of(id.to_taffy());
        let border = parent
            .border()
            .resolve_or_zero(inputs.parent_size.width, resolve_calc_value);
        let padding = parent
            .padding()
            .resolve_or_zero(inputs.parent_size.width, resolve_calc_value);
        let inset = border + padding;
        let edges = inset.sum_axes();
        let extra = if parent.box_sizing() == BoxSizing::ContentBox {
            edges.height
        } else {
            0.
        };
        let max_height = parent
            .max_size()
            .height
            .maybe_resolve(inputs.parent_size.height, resolve_calc_value)
            .map(|n| n + extra);
        let min_height = parent
            .min_size()
            .height
            .maybe_resolve(inputs.parent_size.height, resolve_calc_value)
            .map(|n| n + extra);
        let style = &self.boxes[id].style;
        use style::values::computed::{Contain, ContainerType, ContentVisibility};
        let contained = style.clone_contain().contains(Contain::BLOCK_SIZE)
            || style.clone_container_type().contains(ContainerType::SIZE)
            || style.clone_content_visibility() == ContentVisibility::Hidden;
        let preferred = self.preferred_box(id, inputs.parent_size);
        let outer = inputs.known_dimensions.width.or(preferred.width);
        let width = outer
            .or_else(|| inputs.available_space.width.into_option())
            .map(|w| (w - edges.width).max(0.0));
        let css = self.style_of(legend.to_taffy());
        let margins = css.margin();
        let margin = margins.resolve_or_zero(width, resolve_calc_value);
        let available = width.map(|w| (w - margin.left - margin.right).max(0.0));
        let given = self
            .preferred_box(
                legend,
                Size {
                    width,
                    height: None,
                },
            )
            .width;
        // Auto inline size on the rendered legend is fit-content.
        let used = if let Some(width) = given {
            width
        } else {
            let min = self
                .measure_intrinsic_child(
                    legend,
                    None,
                    width,
                    AvailableSpace::MinContent,
                    RunMode::ComputeSize,
                )
                .size
                .width;
            if matches!(inputs.available_space.width, AvailableSpace::MinContent) && outer.is_none()
            {
                min
            } else {
                let max = self
                    .measure_intrinsic_child(
                        legend,
                        None,
                        width,
                        AvailableSpace::MaxContent,
                        RunMode::ComputeSize,
                    )
                    .size
                    .width;
                available.unwrap_or(max).min(max).max(min)
            }
        };
        let result = self.measure_intrinsic_child(
            legend,
            Some(used),
            width,
            AvailableSpace::Definite(used),
            inputs.run_mode,
        );
        let spill = (result.size.height + margin.top + margin.bottom - border.top).max(0.0);
        let height = inputs.known_dimensions.height.or(preferred.height);
        if let Some(h) = height {
            inputs.known_dimensions.height = Some((h - spill).max(edges.height));
            inputs.known_dimensions_are_definite.height = true;
        }
        // Lay out the anonymous content area without letting the legend
        // participate as a flex item, grid item or ordinary flow block.
        self.boxes[id].children.remove(0);
        self.boxes[id].has_legend = false;
        let mut output = self.dispatch_inner(id.to_taffy(), inputs, None);
        self.boxes[id].has_legend = true;
        self.boxes[id].children.insert(0, legend);
        if outer.is_none() {
            output.size.width = output
                .size
                .width
                .max(edges.width + result.size.width + margin.left + margin.right);
        }
        // The anonymous content box excludes the rendered legend. Clamp
        // the combined border box only once. With block-size containment
        // the legend can overflow but cannot enlarge that box.
        let floor = edges.height + if contained { 0. } else { spill };
        let combined = if contained {
            height.unwrap_or(output.size.height)
        } else {
            output.size.height + spill
        };
        output.size.height = combined
            .min(max_height.unwrap_or(f32::INFINITY))
            .max(min_height.unwrap_or(0.))
            .max(floor);
        output.scrollable_overflow_rect.bottom += spill;
        output.baselines.first = output.baselines.first.map(|y| y + spill);
        output.baselines.last = output.baselines.last.map(|y| y + spill);
        output.margins_can_collapse_through = false;
        if inputs.run_mode == RunMode::PerformLayout {
            let rtl = !self.boxes[id].style.writing_mode.is_bidi_ltr();
            let align = self.boxes[legend]
                .style
                .get_position()
                .justify_self
                .0
                .value();
            let space =
                (output.size.width - edges.width - result.size.width - margin.left - margin.right)
                    .max(0.0);
            let shift = match (margins.left.is_auto(), margins.right.is_auto()) {
                (true, true) => space / 2.,
                (true, false) => space,
                (false, true) => 0.,
                _ if align == AlignFlags::CENTER => space / 2.,
                _ if align == AlignFlags::RIGHT => space,
                _ if align == AlignFlags::LEFT => 0.,
                _ if matches!(align, AlignFlags::END | AlignFlags::SELF_END) ^ rtl => space,
                _ => 0.,
            };
            let mut location = Point {
                x: inset.left + margin.left + shift,
                y: margin.top
                    + ((border.top - result.size.height - margin.top - margin.bottom) * 0.5)
                        .max(0.0),
            };
            if self.boxes[legend].positioning == Positioning::Relative {
                let offsets = self.style_of(legend.to_taffy()).inset();
                let offset = |start: taffy::LengthPercentageAuto,
                              end: taffy::LengthPercentageAuto,
                              basis: Option<f32>|
                 -> f32 {
                    start
                        .maybe_resolve(basis, resolve_calc_value)
                        .or_else(|| end.maybe_resolve(basis, resolve_calc_value).map(|v| -v))
                        .unwrap_or_default()
                };
                location.x += offset(offsets.left, offsets.right, width);
                location.y += offset(offsets.top, offsets.bottom, height);
            }
            self.set_child_layout(legend, location, result.size, width, margin);
            if spill != 0.0 {
                for i in 1..self.boxes[id].children.len() {
                    let child = self.boxes[id].children[i];
                    if matches!(
                        self.boxes[child].positioning,
                        Positioning::Static | Positioning::Relative
                    ) {
                        self.boxes[child].layout.location.y += spill;
                    }
                }
            }
        }
        output
    }
}
