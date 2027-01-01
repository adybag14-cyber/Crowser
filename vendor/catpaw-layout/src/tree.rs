//! Taffy's view of the box tree, and the layout of the boxes Taffy leaves
//! to us: inline roots (Parley) and replaced elements.

mod baseline;
mod columns;
mod fieldset;
pub use columns::ColumnFragment;
mod shapes;
mod table;

use style::Atom;
use style::properties::ComputedValues;
use stylo_taffy::{Axes, TaffyStyloStyle};
use taffy::prelude::*;
use taffy::{
    AvailableSpace, BlockContext, BoxSizing, CacheTree, CoreStyle, LayoutBlockContainer,
    LayoutFlexboxContainer, LayoutGridContainer, LayoutInput, LayoutOutput, LayoutPartialTree,
    MaybeMath, MaybeResolve, NodeId, Point, RequestedAxis, ResolveOrZero, RunMode, Size,
    SizingMode, TraversePartialTree, TraverseTree, compute_block_layout, compute_cached_layout,
    compute_flexbox_layout, compute_grid_layout, compute_leaf_layout, compute_root_layout,
};

use crate::{
    BoxId, BoxKind, LayoutTree,
    inline::{InlineContext, LineInputs},
    resolve_calc_value,
};

impl crate::LayoutBox {
    /// A definite height on a text-only leaf does not affect its lines,
    /// intrinsic content height or baselines. Seed just the final cache
    /// entry for that height. The parent must still supply matching
    /// constraints, including the same width and percentage bases.
    pub(crate) fn update_size_cache(&mut self, previous: &ComputedValues) {
        // Save only the final result, not the entire table of
        // intrinsic measurements. All old constraints are invalid now.
        let old = self
            .inline
            .as_ref()
            .and_then(|context| context.flow_input)
            .and_then(|input| self.cache.get(&input));
        self.cache.clear();
        let Some(context) = &self.inline else { return };
        let Some(mut input) = context.flow_input else {
            return;
        };
        let before = previous.get_position();
        let after = self.style.get_position();
        if !self.children.is_empty()
            || input.known_dimensions.height.is_none()
            || before.width != after.width
            || before.min_width != after.min_width
            || before.max_width != after.max_width
            || self.layout.padding.vertical_axis_sum() != 0.
            || self.layout.border.vertical_axis_sum() != 0.
        {
            return;
        }
        let style = TaffyStyloStyle(&*self.style, Axes::Horizontal, false, None, None);
        let Some(height) = style.size().height.into_option() else {
            return;
        };
        if !style.min_size().height.is_auto()
            || !style.max_size().height.is_auto()
            || style.aspect_ratio().is_some()
        {
            return;
        }
        let Some(mut output) = old else {
            return;
        };
        input.known_dimensions.height = Some(height);
        output.size.height = height;
        output.scrollable_overflow_rect.bottom = if context.text.is_empty() {
            height
        } else {
            height.max(context.height)
        };
        self.cache.store(&input, output);
    }
}

pub(crate) fn perform_layout(tree: &mut LayoutTree) {
    let Some(root) = tree.root else {
        return;
    };
    tree.axes = Axes::of(&tree.boxes[root].style);
    let viewport = tree.axes.size(Size {
        width: tree.viewport.width,
        height: tree.viewport.height,
    });
    compute_root_layout(
        tree,
        root.to_taffy(),
        Size {
            width: AvailableSpace::Definite(viewport.width),
            height: AvailableSpace::Definite(viewport.height),
        },
    );
    // The root has no parent block to place it after layout. Resolve
    // margins in logical coordinates, before mapping the writing mode.
    // Out-of-flow descendants of the viewport have their own origin.
    let root_style = tree.style_of(root.to_taffy());
    let auto = root_style.margin().map(|value| value.is_auto());
    let rtl = root_style.direction() == taffy::Direction::Rtl;
    let layout = &mut tree.boxes[root].layout;
    let margin = layout.margin;
    let extra = viewport.width - layout.size.width - margin.left - margin.right;
    let offset = match (auto.left, auto.right) {
        (true, true) if extra > 0. => extra * 0.5,
        (true, false) if extra > 0. => extra,
        (false, true) if extra > 0. => 0.,
        _ if rtl => extra,
        _ => 0.,
    };
    layout.location.x = margin.left + offset;
    layout.location.y = margin.top;
}

/// Lays out the boxes positioned against the initial containing block,
/// which is the viewport.
pub(crate) fn layout_root_oof(tree: &mut LayoutTree) {
    let viewport = tree.axes.size(Size {
        width: tree.viewport.width,
        height: tree.viewport.height,
    });
    for child in tree.oof_root.clone() {
        tree.layout_absolute_child(child, viewport, taffy::Rect::ZERO, taffy::Rect::ZERO);
    }
}

/// Convert results once, after all min/max-content probes and final layout.
/// The containing block positions its child, even for an orthogonal flow.
pub(crate) fn place_physical(tree: &mut LayoutTree) {
    let mut stack: Vec<_> = tree
        .root
        .into_iter()
        .chain(tree.oof_root.iter().copied())
        .map(|id| (id, tree.axes, tree.viewport.width))
        .collect();
    while let Some((id, axes, width)) = stack.pop() {
        let b = &mut tree.boxes[id];
        let layout = &mut b.layout;
        if axes.vertical() {
            let pos = layout.location;
            layout.size = axes.size(layout.size);
            layout.location.y = pos.x;
            layout.location.x = if axes == Axes::VerticalRl {
                width - pos.y - layout.size.width
            } else {
                pos.y
            };
            layout.margin = axes.physical(layout.margin);
            layout.padding = axes.physical(layout.padding);
            layout.border = axes.physical(layout.border);
            layout.scrollbar_size = axes.size(layout.scrollbar_size);
            let r = layout.scrollable_overflow_rect;
            let span = (layout.size.width - layout.border.left - layout.border.right).max(0.);
            let (left, right) = if axes == Axes::VerticalRl {
                (span - r.bottom, span - r.top)
            } else {
                (r.top, r.bottom)
            };
            layout.scrollable_overflow_rect = taffy::Rect {
                left,
                right,
                top: r.left,
                bottom: r.right,
            };
        }
        let child_axes = Axes::of(&b.style);
        stack.extend(
            b.children
                .iter()
                .map(|&child| (child, child_axes, layout.size.width)),
        );
    }
    tree.axes = Axes::Horizontal;
}

type ChildIter<'a> = std::iter::Map<std::slice::Iter<'a, BoxId>, fn(&BoxId) -> NodeId>;

fn to_taffy(id: &BoxId) -> NodeId {
    id.to_taffy()
}

impl LayoutTree {
    fn style_of(&self, id: NodeId) -> TaffyStyloStyle<&ComputedValues> {
        let id = BoxId::from_taffy(id);
        let b = &self.boxes[id];
        TaffyStyloStyle(
            &*b.style,
            self.axes,
            b.kind == BoxKind::Replaced && !b.positioned_control,
            self.collapsed.get(&id).copied(),
            if b.kind == BoxKind::Replaced
                && b.style
                    .clone_contain()
                    .contains(style::values::computed::Contain::SIZE)
            {
                None
            } else {
                b.intrinsic.ratio
            },
        )
    }

    fn dispatch(
        &mut self,
        id: NodeId,
        mut inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        let b = &self.boxes[BoxId::from_taffy(id)];
        let next = Axes::of(&b.style);
        let parent = self.axes;
        if next == parent || b.kind == BoxKind::Replaced {
            return self.dispatch_inner(id, inputs, block_ctx);
        }
        let orthogonal = next.vertical() != parent.vertical();
        if orthogonal {
            // The containing block stretches children along its own inline
            // axis. For an orthogonal block this becomes the content axis.
            // Pass the perpendicular extent as an available inline size,
            // so that layout fits the content between its intrinsic limits
            // and accounts for the box's own padding, borders and min/max.
            if b.parent
                .is_some_and(|p| self.boxes[p].kind == BoxKind::Block)
                && matches!(
                    b.positioning,
                    crate::Positioning::Static | crate::Positioning::Relative
                )
                && !b.style.get_box().float.is_floating()
                && b.style.clone_display().outside()
                    == style::values::specified::box_::DisplayOutside::Block
            {
                let outer = self.style_of(id);
                let size = outer.size();
                if size.width.is_auto() {
                    inputs.known_dimensions.width = None;
                    inputs.known_dimensions_are_definite.width = false;
                }
                // An indefinite perpendicular axis still supplies a
                // percentage basis for an orthogonal formatting context.
                // Clamp the viewport fallback to a fixed inner max size.
                let extent = inputs.parent_size.height.unwrap_or_else(|| {
                    let viewport = if next.vertical() {
                        self.viewport.height
                    } else {
                        self.viewport.width
                    };
                    let Some(parent) = b.parent else {
                        return viewport;
                    };
                    let style = self.style_of(parent.to_taffy());
                    let Some(max) = style
                        .max_size()
                        .height
                        .maybe_resolve(None, resolve_calc_value)
                    else {
                        return viewport;
                    };
                    let min = style
                        .min_size()
                        .height
                        .maybe_resolve(None, resolve_calc_value)
                        .unwrap_or(0.);
                    let edges = if style.box_sizing() == BoxSizing::BorderBox {
                        (style.padding().resolve_or_zero(None, resolve_calc_value)
                            + style.border().resolve_or_zero(None, resolve_calc_value))
                        .vertical_axis_sum()
                    } else {
                        0.
                    };
                    viewport.min((max.max(min) - edges).max(0.))
                });
                // Percentage padding always uses the containing block's
                // inline axis. Do not substitute the viewport during a
                // shrink-to-fit measurement of an auto-sized child.
                let percentage_limit = [outer.min_size().height, outer.max_size().height]
                    .into_iter()
                    .any(|v| !v.is_auto() && v.maybe_resolve(None, resolve_calc_value).is_none());
                inputs.parent_size.height = if size.height.is_auto() && !percentage_limit {
                    inputs.parent_size.width
                } else {
                    Some(extent)
                };
                if size.height.is_auto() && inputs.known_dimensions.height.is_none() {
                    let margins = outer
                        .margin()
                        .resolve_or_zero(inputs.parent_size.width, resolve_calc_value);
                    inputs.available_space.height =
                        AvailableSpace::Definite((extent - margins.top - margins.bottom).max(0.));
                }
            }
            let swap = Axes::VerticalLr;
            inputs.known_dimensions = swap.size(inputs.known_dimensions);
            inputs.known_dimensions_are_definite = swap.size(inputs.known_dimensions_are_definite);
            inputs.parent_size = swap.size(inputs.parent_size);
            inputs.available_space = swap.size(inputs.available_space);
            inputs.axis = match inputs.axis {
                RequestedAxis::Horizontal => RequestedAxis::Vertical,
                RequestedAxis::Vertical => RequestedAxis::Horizontal,
                RequestedAxis::Both => RequestedAxis::Both,
            };
            inputs.vertical_margins_are_collapsible = taffy::Line {
                start: false,
                end: false,
            };
        }
        self.axes = next;
        let output = self.dispatch_inner(id, inputs, None);
        self.axes = parent;
        if !orthogonal {
            return output;
        }
        let r = output.scrollable_overflow_rect;
        LayoutOutput::from_sizes(
            Axes::VerticalLr.size(output.size),
            taffy::Rect {
                left: r.top,
                right: r.bottom,
                top: r.left,
                bottom: r.right,
            },
        )
    }

    /// Size containment replaces intrinsic contributions only on the
    /// contained axes. A definite size provided by the parent still wins.
    fn apply_size_containment(&self, id: NodeId, inputs: &mut LayoutInput) {
        use style::values::computed::{
            Contain, ContainIntrinsicSize, ContainerType, ContentVisibility,
        };
        let b = &self.boxes[BoxId::from_taffy(id)];
        let style = &b.style;
        // Shared table tracks must still measure the contents of the cells.
        // The table itself and its internal boxes cannot take size containment.
        let display = style.clone_display();
        if display.outside() == style::values::specified::box_::DisplayOutside::InternalTable
            || display.inside() == style::values::specified::box_::DisplayInside::Table
        {
            return;
        }
        let hidden = style.clone_content_visibility() == ContentVisibility::Hidden
            || (style.clone_content_visibility() == ContentVisibility::Auto
                && b.node
                    .is_some_and(|n| self.containment.auto_skipped.contains(&n)));
        let query = style.clone_container_type();
        let contain = style.clone_contain();
        let inline = hidden
            || query.intersects(ContainerType::SIZE | ContainerType::INLINE_SIZE)
            || contain.contains(Contain::INLINE_SIZE);
        let block =
            hidden || query.contains(ContainerType::SIZE) || contain.contains(Contain::BLOCK_SIZE);
        if !inline && !block {
            return;
        }
        let mut remembered = b
            .node
            .filter(|_| hidden)
            .and_then(|n| self.containment.remembered.get(&n))
            .copied()
            .unwrap_or_default();
        if style.writing_mode.is_vertical() {
            remembered.swap(0, 1)
        }
        let intrinsic = |value: ContainIntrinsicSize, axis: usize| match value {
            ContainIntrinsicSize::Length(n) => n.0.px(),
            ContainIntrinsicSize::AutoLength(n) => remembered[axis].unwrap_or(n.0.px()),
            ContainIntrinsicSize::AutoNone => remembered[axis].unwrap_or(0.),
            _ => 0.,
        };
        let overrides = self.axes.size(Size {
            width: intrinsic(style.clone_contain_intrinsic_width(), 0),
            height: intrinsic(style.clone_contain_intrinsic_height(), 1),
        });
        let s = self.style_of(id);
        let size = s.size();
        let basis = inputs.parent_size.width;
        let edges = (s.padding().resolve_or_zero(basis, resolve_calc_value)
            + s.border().resolve_or_zero(basis, resolve_calc_value))
        .sum_axes();
        let extra = if s.box_sizing() == BoxSizing::ContentBox {
            edges
        } else {
            Size::ZERO
        };
        let min = s
            .min_size()
            .maybe_resolve(inputs.parent_size, resolve_calc_value)
            .maybe_add(extra);
        let max = s
            .max_size()
            .maybe_resolve(inputs.parent_size, resolve_calc_value)
            .maybe_add(extra);
        // Size containment removes the natural contribution, but a
        // supplied CSS ratio can still determine an automatic dimension.
        let author_ratio = stylo_taffy::convert::aspect_ratio(style.clone_aspect_ratio());
        let ratio = if self.axes.vertical() {
            author_ratio.map(f32::recip)
        } else {
            author_ratio
        };
        let proposal = inputs
            .known_dimensions
            .or(size
                .maybe_resolve(inputs.parent_size, resolve_calc_value)
                .maybe_add(extra))
            .ratio_with_insets(
                ratio,
                if s.ratio_uses_content_box() {
                    edges
                } else {
                    Size::ZERO
                },
            );
        let target = proposal.unwrap_or(overrides + edges).maybe_clamp(min, max);
        let intrinsic = (overrides + edges).maybe_clamp(min, max);
        if inline && size.width.is_sizing_keyword() && !size.width.is_stretch() {
            inputs.known_dimensions.width = Some(intrinsic.width);
        } else if inline && size.width.is_auto() && inputs.known_dimensions.width.is_none() {
            inputs.known_dimensions.width = Some(target.width);
        }
        if block && size.height.is_sizing_keyword() && !size.height.is_stretch() {
            inputs.known_dimensions.height = Some(intrinsic.height);
        } else if block && size.height.is_auto() && inputs.known_dimensions.height.is_none() {
            inputs.known_dimensions.height = Some(target.height);
        }
    }

    // Resolve authored border-box dimensions against the parent.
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

    fn measure_intrinsic_child(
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

    fn dispatch_inner(
        &mut self,
        id: NodeId,
        mut inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        let kind = self.boxes[BoxId::from_taffy(id)].kind;
        self.apply_size_containment(id, &mut inputs);
        let box_id = BoxId::from_taffy(id);
        if self.boxes[box_id].has_legend && !self.boxes[box_id].children.is_empty() {
            return self.compute_fieldset(box_id, inputs);
        }
        if matches!(kind, BoxKind::Block | BoxKind::InlineRoot)
            && self.boxes[box_id].style.get_column().is_multicol()
            && let Some(result) = self.compute_columns(box_id, inputs)
        {
            return result;
        }
        match kind {
            BoxKind::Block
                if self.boxes[BoxId::from_taffy(id)]
                    .style
                    .clone_display()
                    .inside()
                    == style::values::specified::box_::DisplayInside::Table =>
            {
                self.compute_table(BoxId::from_taffy(id), inputs)
            }
            BoxKind::Block => compute_block_layout(self, id, inputs, block_ctx),
            BoxKind::Flex | BoxKind::Grid => {
                let mut layout = if kind == BoxKind::Flex {
                    compute_flexbox_layout(self, id, inputs)
                } else {
                    compute_grid_layout(self, id, inputs)
                };
                if inputs.run_mode == RunMode::PerformLayout {
                    self.align_baselines(box_id, &mut layout);
                }
                layout
            }
            BoxKind::InlineRoot => {
                self.compute_inline_layout(BoxId::from_taffy(id), inputs, block_ctx)
            }
            BoxKind::Replaced => {
                let mut intrinsic = self.boxes[BoxId::from_taffy(id)].intrinsic;
                if self.axes.vertical() {
                    std::mem::swap(&mut intrinsic.width, &mut intrinsic.height);
                    std::mem::swap(&mut intrinsic.default_width, &mut intrinsic.default_height);
                    intrinsic.ratio = intrinsic.ratio.map(f32::recip);
                }
                let style = self.style_of(id);
                compute_leaf_layout(inputs, &style, resolve_calc_value, |known, _available| {
                    // An assigned flex or grid dimension transfers before
                    // falling back to the independent intrinsic dimensions.
                    let known = known.ratio_with_insets(style.aspect_ratio(), Size::ZERO);
                    let width = known.width.or(intrinsic.width);
                    let height = known.height.or(intrinsic.height);
                    match (width, height, intrinsic.ratio) {
                        (Some(w), Some(h), _) => Size {
                            width: w,
                            height: h,
                        },
                        (Some(w), None, Some(ratio)) => Size {
                            width: w,
                            height: w / ratio,
                        },
                        (None, Some(h), Some(ratio)) => Size {
                            width: h * ratio,
                            height: h,
                        },
                        (Some(w), None, None) => Size {
                            width: w,
                            height: intrinsic.default_height,
                        },
                        (None, Some(h), None) => Size {
                            width: intrinsic.default_width,
                            height: h,
                        },
                        (None, None, _) => Size {
                            width: intrinsic.default_width,
                            height: intrinsic.default_height,
                        },
                    }
                })
            }
        }
    }

    /// A block's trim applies to its first/last formatted line, which
    /// may be in an in-flow descendant sharing the formatting context.
    fn trim_line_edges(
        &self,
        id: BoxId,
        layout: &parley::Layout<catpaw_text::Brush>,
        own_edges: taffy::Rect<f32>,
    ) -> (f32, f32) {
        use style::values::specified::text::{TextBoxEdge, TextBoxTrim, TextEdgeKeyword as Edge};
        let mut trim = self.boxes[id].style.clone_text_box_trim();
        let (mut first, mut last) = (true, true);
        let mut at = id;
        while let Some(parent) = self.boxes[at].parent {
            let current = &self.boxes[at];
            if !matches!(
                current.positioning,
                crate::Positioning::Static | crate::Positioning::Relative
            ) || current.style.get_box().float.is_floating()
                || self.is_scroll_container(at)
                || current.style.clone_display().outside()
                    == style::values::specified::box_::DisplayOutside::Inline
            {
                break;
            }
            let container = &self.boxes[parent];
            if container.kind != BoxKind::Block {
                break;
            }
            let mut flow = container.children.iter().filter(|&&id| {
                matches!(
                    self.boxes[id].positioning,
                    crate::Positioning::Static | crate::Positioning::Relative
                ) && !self.boxes[id].style.get_box().float.is_floating()
            });
            let edges = if at == id {
                own_edges
            } else {
                let style = self.style_of(at.to_taffy());
                let basis = Some(self.viewport.width);
                style.padding().resolve_or_zero(basis, resolve_calc_value)
                    + style.border().resolve_or_zero(basis, resolve_calc_value)
            };
            first &= edges.top == 0. && flow.clone().next() == Some(&at);
            last &= edges.bottom == 0. && flow.next_back() == Some(&at);
            if !first && !last {
                break;
            }
            let outer = container.style.clone_text_box_trim();
            if first {
                trim |= outer & TextBoxTrim::TRIM_START;
            }
            if last {
                trim |= outer & TextBoxTrim::TRIM_END;
            }
            at = parent;
        }
        if trim.is_empty() {
            return (0., 0.);
        }
        let (over, under) = match self.boxes[id].style.clone_text_box_edge() {
            TextBoxEdge::Auto => (Edge::Text, Edge::Text),
            TextBoxEdge::TextEdge(edge) => (edge.over, edge.under),
        };
        // Atomic-only lines still have the container's font strut.
        // Measure its metrics separately without inserting visible text
        // or changing the shaping and caret indices of the real line.
        let atomic_only = !layout.inline_boxes().is_empty()
            && layout.lines().all(|line| line.runs().next().is_none());
        let sample = atomic_only.then(|| {
            crate::inline::shape_label(&self.boxes[id].style, "x", None, self.fonts.clone())
        });
        let strut = || sample.as_ref()?.lines().next()?.runs().next();
        let mut start = 0.;
        let mut end = 0.;
        if trim.contains(TextBoxTrim::TRIM_START)
            && let Some(line) = layout.lines().next()
            && let Some(run) = line.runs().next().or_else(strut)
        {
            let metrics = run.metrics();
            let top = match over {
                Edge::Cap => metrics.cap_height.unwrap_or(metrics.ascent),
                Edge::Ex => metrics.x_height.unwrap_or(run.font_size() * 0.5),
                _ => metrics.ascent,
            };
            let m = line.metrics();
            start = if atomic_only {
                m.baseline - m.block_min_coord
            } else {
                m.ascent + m.leading * 0.5
            } - top;
        }
        if trim.contains(TextBoxTrim::TRIM_END)
            && let Some(line) = layout
                .lines()
                .filter(|l| atomic_only || !l.text_range().is_empty())
                .last()
            && let Some(run) = line.runs().next().or_else(strut)
        {
            let bottom = match under {
                Edge::Alphabetic => 0.,
                _ => run.metrics().descent,
            };
            let m = line.metrics();
            end = if atomic_only {
                m.block_max_coord - m.baseline
            } else {
                m.descent + m.leading * 0.5
            } - bottom;
        }
        (start, end)
    }

    /// Plain block flow can stop propagation at a leaf whose freshly
    /// shaped contents produce exactly the previous result. Compare all
    /// fields, including overflow, baselines and margin-collapse metadata.
    /// The caller rules out floats, intrinsic sizing and child boxes.
    pub(crate) fn reflow_text_leaf(&mut self, id: BoxId, input: LayoutInput) -> bool {
        let b = &mut self.boxes[id];
        let Some(old) = b.cache.get(&input) else {
            return false;
        };
        b.transplanted = false;
        b.cache.clear();
        let new = self.compute_inline_layout(id, input, None);
        if old != new {
            return false;
        }
        self.boxes[id].cache.store(&input, new);
        true
    }

    /// Lays out an inline root: shapes its text against the width it gets,
    /// places its atomic boxes where Parley put them.
    fn compute_inline_layout(
        &mut self,
        id: BoxId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        let (padding, border, box_sizing, size, min_size, max_size, aspect_ratio) = {
            let style = self.style_of(id.to_taffy());
            let parent_width = inputs.parent_size.width;
            (
                style
                    .padding()
                    .resolve_or_zero(parent_width, resolve_calc_value),
                style
                    .border()
                    .resolve_or_zero(parent_width, resolve_calc_value),
                style.box_sizing(),
                style.size(),
                style.min_size(),
                style.max_size(),
                style.aspect_ratio(),
            )
        };
        let pb = padding + border;
        let pb_sum = pb.sum_axes();
        let box_sizing_adjustment = if box_sizing == BoxSizing::ContentBox {
            pb_sum
        } else {
            Size::ZERO
        };
        let (node_size, node_min_size, node_max_size) = match inputs.sizing_mode {
            SizingMode::ContentSize => (inputs.known_dimensions, Size::NONE, Size::NONE),
            SizingMode::InherentSize => {
                let style_size = size
                    .maybe_resolve(inputs.parent_size, resolve_calc_value)
                    .maybe_apply_aspect_ratio(aspect_ratio)
                    .maybe_add(box_sizing_adjustment);
                let style_min = min_size
                    .maybe_resolve(inputs.parent_size, resolve_calc_value)
                    .maybe_apply_aspect_ratio(aspect_ratio)
                    .maybe_add(box_sizing_adjustment);
                let style_max = max_size
                    .maybe_resolve(inputs.parent_size, resolve_calc_value)
                    .maybe_add(box_sizing_adjustment);
                let node_size = inputs
                    .known_dimensions
                    .or(style_size.maybe_clamp(style_min, style_max));
                (node_size, style_min, style_max)
            }
        };
        let ratio_insets = if self.style_of(id.to_taffy()).ratio_uses_content_box() {
            pb_sum
        } else {
            Size::ZERO
        };
        let known = node_size
            .ratio_with_insets(aspect_ratio, ratio_insets)
            .maybe_max(pb_sum.map(Some));

        let mut context = self.boxes[id]
            .inline
            .take()
            .expect("inline root has a context");
        if context.layout.spacing_from_breaks() {
            context.shape_for_breaks(self, &mut Vec::new());
        }
        let atomic = context.boxes.clone();

        // The width the lines may take.
        let available_content_width = match known.width {
            Some(w) => AvailableSpace::Definite((w - pb_sum.width).max(0.0)),
            None => inputs.available_space.width.map_definite_value(|w| {
                let w = w.maybe_clamp(node_min_size.width, node_max_size.width);
                (w - pb_sum.width).max(0.0)
            }),
        };
        let content_parent_size = Size {
            width: known.width.map(|w| (w - pb_sum.width).max(0.0)),
            height: known.height.map(|h| (h - pb_sum.height).max(0.0)),
        };
        let child_inputs = LayoutInput {
            known_dimensions: Size::NONE,
            parent_size: content_parent_size,
            available_space: Size {
                width: available_content_width,
                height: AvailableSpace::MaxContent,
            },
            known_dimensions_are_definite: Size {
                width: false,
                height: false,
            },
            sizing_mode: SizingMode::InherentSize,
            axis: RequestedAxis::Both,
            run_mode: RunMode::ComputeSize,
            vertical_margins_are_collapsible: taffy::Line::FALSE,
        };

        // Size the atomic boxes so that Parley can place them.
        let mut margins = Vec::with_capacity(atomic.len());
        context.resolve_edges(content_parent_size.width.or(inputs.parent_size.width));
        let mut real_boxes = context
            .layout
            .inline_boxes_mut()
            .iter_mut()
            .filter(|ib| ib.id != 0);
        for child in &atomic {
            let margin = self
                .style_of(child.to_taffy())
                .margin()
                .resolve_or_zero(content_parent_size.width, resolve_calc_value);
            let output = self.compute_child_layout(child.to_taffy(), child_inputs);
            if let Some(inline_box) = real_boxes.next() {
                inline_box.width = output.size.width + margin.left + margin.right;
                inline_box.height = output.size.height + margin.top + margin.bottom;
            }
            margins.push(margin);
        }

        let indent = self.boxes[id].style.clone_text_indent();
        let basis = inputs.parent_size.width.or(known.width).unwrap_or_default();
        let indent_width = indent
            .length
            .resolve(style::values::computed::Length::new(basis))
            .px();
        // Anonymous blocks that continue an interrupted inline are not
        // new paragraphs. Only the first formatted line is indented.
        let continuation = self.boxes[id].node.is_none()
            && self.boxes[id].parent.is_some_and(|parent| {
                self.boxes[parent]
                    .children
                    .iter()
                    .take_while(|&&c| c != id)
                    .any(|&c| {
                        !matches!(
                            self.boxes[c].positioning,
                            crate::Positioning::Absolute | crate::Positioning::Fixed
                        ) && !self.boxes[c].style.get_box().float.is_floating()
                    })
            });
        let indent_amount = if continuation && !indent.hanging && !indent.each_line {
            0.0
        } else {
            indent_width
        };
        let options = parley::layout::IndentOptions {
            hanging: indent.hanging,
            each_line: indent.each_line,
        };
        context.layout.set_text_indent(indent_amount, options);
        // Known widths do not depend on min/max content advances. In
        // particular, avoid traversing every cluster of a normal block.
        let width = known
            .width
            .map(|w| (w - pb_sum.width).max(0.))
            .unwrap_or_else(|| {
                let content_widths = context.layout.calculate_content_widths();
                let content_width = match available_content_width {
                    AvailableSpace::Definite(limit) => {
                        limit.min(content_widths.max).max(content_widths.min)
                    }
                    AvailableSpace::MinContent => content_widths.min,
                    AvailableSpace::MaxContent => content_widths.max,
                };
                // Rounding each individual cell adds up across a line of text
                // split across columns. Keep subpixel track advances in the grid.
                let inside_cell =
                    std::iter::successors(Some(id), |&n| self.boxes[n].parent).any(|n| {
                        self.boxes[n].style.clone_display().inside()
                            == style::values::specified::box_::DisplayInside::TableCell
                    });
                let content_width = if inside_cell {
                    content_width
                } else {
                    content_width.ceil()
                };
                (content_width + pb_sum.width).maybe_clamp(node_min_size.width, node_max_size.width)
                    - pb_sum.width
            })
            .max(0.0);

        // Lines are broken against the floats of the block formatting
        // context, when there is one to ask; a scroll container starts
        // its own.
        let is_scroll_container = {
            let style = self.style_of(id.to_taffy());
            let overflow = style.overflow();
            overflow.x.is_scroll_container() || overflow.y.is_scroll_container()
        };
        let (alignment, last_line) = {
            let style = &self.boxes[id].style;
            (
                text_align(style.clone_text_align()),
                text_align_last(style.clone_text_align_last()),
            )
        };
        let line_inputs = (!self.has_text_trim
            && !context.ops.annotated
            && context.ops.clear_breaks.is_empty()
            // Zero-id entries are inline edge widths, not atomic children.
            // resolve_edges invalidates this record when a width changes.
            && context.layout.inline_boxes().iter().all(|b|b.id==0))
        .then_some(LineInputs {
            width,
            indent: indent_amount,
            options,
            alignment,
            last: last_line,
        });
        fn break_in(
            tree: &LayoutTree,
            outer: &mut BlockContext<'_>,
            context: &mut InlineContext,
            pb: taffy::Rect<f32>,
            width: f32,
            inputs: Option<LineInputs>,
        ) -> (f32, f32, bool) {
            if outer.is_bfc_root() {
                outer.set_width(width + pb.left + pb.right);
            }
            let ctx = outer.sub_context(pb.top, [pb.left, pb.right]);
            let shapes = shapes::Wrap::new(tree, &ctx, width);
            let inputs = inputs.filter(|_| {
                if ctx.has_floats() || shapes.is_some() {
                    return false;
                }
                let band = ctx.find_content_slot(0., taffy::Clear::None, None);
                band.segment_id.is_none() && band.x == 0. && band.y == 0. && band.width == width
            });
            if inputs.is_some() && inputs == context.line_inputs {
                return (context.height, 0., true);
            }
            context.line_inputs = inputs;
            context.kept_lines = false;
            let (mut height, mut clearance) = break_lines_around_floats(
                &mut context.layout,
                &ctx,
                width,
                shapes.as_ref(),
                &context.ops.clear_breaks,
                context.ops.atomic_line_height(),
            );
            // Only ordinary unfragmented lines have a stable band. Force
            // a new pass if the context of an opening or closing mark
            // changed. Limit feedback on extremely narrow lines.
            if let Some(input) = inputs
                && context.layout.inline_boxes().is_empty()
                && context.layout.len() > 1
            {
                let mut used = Vec::new();
                for _ in 0..3 {
                    let mut edges = context.punctuation_breaks();
                    if edges == used {
                        break;
                    }
                    context.shape_for_breaks(tree, &mut edges);
                    used = edges;
                    context.layout.set_text_indent(input.indent, input.options);
                    (height, clearance) = break_lines_around_floats(
                        &mut context.layout,
                        &ctx,
                        width,
                        None,
                        &[],
                        context.ops.atomic_line_height(),
                    );
                    context.line_inputs = inputs;
                }
            }
            (height, clearance, false)
        }
        let (height, clearance, reused) = match block_ctx {
            Some(ctx) if !is_scroll_container => {
                break_in(self, ctx, &mut context, pb, width, line_inputs)
            }
            _ => {
                let mut own = taffy::BlockFormattingContext::new();
                let mut root = own.root_block_context();
                break_in(self, &mut root, &mut context, pb, width, line_inputs)
            }
        };
        context.height = height;
        context.flow_input = (inputs.run_mode == RunMode::PerformLayout
            && inputs.known_dimensions.width.is_some()
            && context.line_inputs.is_some()
            && context.boxes.is_empty())
        .then_some(inputs);
        if !reused {
            if let Some(shifts) = &context.ops.shifts {
                // Keep the unshifted strut at the original baseline. Grow
                // only the side on which a run exceeds the available gap.
                let mut additions = Vec::new();
                for line in context.layout.lines() {
                    let m = line.metrics();
                    let (mut top, mut bottom) = (0f32, 0f32);
                    for item in line.items() {
                        let parley::PositionedLayoutItem::GlyphRun(run) = item else {
                            continue;
                        };
                        let node = crate::inline::node_of_brush(run.style().brush);
                        let Some(&raise) = shifts.get(&node) else {
                            continue;
                        };
                        let font = run.run().metrics();
                        let lead = (font.line_height - font.ascent - font.descent) * 0.5;
                        let above = font.ascent + lead + raise;
                        let below = font.descent + lead - raise;
                        // The selection rectangle clamps negative leading
                        // to zero. CSS line placement uses the actual half
                        // leading, including when the font overflows it.
                        top = top.max(above - (m.ascent + m.leading * 0.5));
                        bottom = bottom.max(below - (m.descent + m.leading * 0.5));
                    }
                    additions.push((top, bottom));
                }
                context.height += context.layout.expand_line_extents(&additions);
            }
            if context.ops.annotated {
                let mode = self.boxes[id].style.writing_mode;
                let mut bands = Vec::new();
                for line in context.layout.lines() {
                    let metrics = line.metrics();
                    let mut start = 0f32;
                    let mut end = 0f32;
                    for item in line.items() {
                        let catpaw_text::parley::PositionedLayoutItem::GlyphRun(run) = item else {
                            continue;
                        };
                        let node = crate::inline::node_of_brush(run.style().brush);
                        let size = run.run().font_size();
                        let extents = run.run().metrics();
                        let mut reserve = |under: bool, amount: f32| {
                            let after = under ^ (mode.is_vertical() && !mode.is_vertical_rl());
                            let gap = if mode.is_vertical() {
                                (metrics.line_height - size) * 0.5
                            } else if after {
                                metrics.block_max_coord - run.baseline() - extents.descent
                            } else {
                                run.baseline() - extents.ascent - metrics.block_min_coord
                            };
                            let space = amount - gap.max(0.);
                            if after {
                                end = end.max(space);
                            } else {
                                start = start.max(space);
                            }
                        };
                        if let Some(note) = self.ruby.get(&node) {
                            reserve(note.under, note.style.clone_font_size().used_size().px());
                        }
                        if let Some(&under) = context.ops.emphasis_under.get(&node) {
                            reserve(under, size * 0.5);
                        }
                    }
                    bands.push((start, end));
                }
                context.height += context.layout.reserve_annotation_bands(&bands);
            }
            context.layout.align_with_last(
                alignment,
                last_line,
                parley::AlignmentOptions {
                    align_when_overflowing: false,
                },
            );
            if self.has_text_trim && (!context.text.is_empty() || !atomic.is_empty()) {
                let (start, end) = self.trim_line_edges(id, &context.layout, pb);
                if start != 0. || end != 0. {
                    context.layout.trim_edges(start, end);
                    context.height = (context.height - start - end).max(0.);
                }
            }
            context.height = context.height.max(clearance);
        }
        let has_content = !context.text.is_empty() || !atomic.is_empty();
        let content_height = if has_content { context.height } else { 0.0 };
        let measured = Size {
            width: width + pb_sum.width,
            height: content_height + pb_sum.height,
        };
        let automatic_min = aspect_ratio.is_some()
            && size.height.is_auto()
            && min_size.height.is_auto()
            && !self
                .style_of(id.to_taffy())
                .overflow()
                .y
                .is_scroll_container();
        let outer_width = known.width.unwrap_or(measured.width);
        let preferred = known
            .height
            .or_else(|| {
                Size {
                    width: Some(outer_width),
                    height: None,
                }
                .ratio_with_insets(aspect_ratio, ratio_insets)
                .height
            })
            .unwrap_or(measured.height);
        let outer = Size {
            width: outer_width,
            height: if automatic_min {
                preferred.max(measured.height)
            } else {
                preferred
            },
        }
        .maybe_clamp(node_min_size, node_max_size)
        .maybe_max(pb_sum.map(Some));
        let first_baseline = context
            .layout
            .lines()
            .next()
            .map(|line| line.metrics().baseline + pb.top);
        let last_baseline = context
            .layout
            .lines()
            .last()
            .map(|line| line.metrics().baseline + pb.top);
        let overflow_width = context.layout.full_width().max(width) + pb_sum.width;
        let overflow_height = content_height + pb_sum.height;

        if inputs.run_mode == RunMode::PerformLayout {
            // Place the atomic boxes, then let them lay out their insides.
            for item in context.place_atomic(self) {
                let crate::inline::PlacedAtomic {
                    index,
                    x,
                    y,
                    line_top,
                    line_bottom,
                } = item;
                let child = atomic[index];
                let margin = margins.get(index).copied().unwrap_or(taffy::Rect::ZERO);
                let output = self.compute_child_layout(
                    child.to_taffy(),
                    LayoutInput {
                        run_mode: RunMode::PerformLayout,
                        ..child_inputs
                    },
                );
                use style::values::generics::box_::{BaselineShift, BaselineShiftKeyword};
                let child_height = output.size.height + margin.top + margin.bottom;
                let y = match self.boxes[child].style.clone_baseline_shift() {
                    BaselineShift::Keyword(BaselineShiftKeyword::Top) => line_top,
                    BaselineShift::Keyword(BaselineShiftKeyword::Bottom) => {
                        line_bottom - child_height
                    }
                    BaselineShift::Keyword(BaselineShiftKeyword::Center) => {
                        (line_top + line_bottom - child_height) * 0.5
                    }
                    // The ascent of a baseline-aligned atomic item cannot
                    // push its margin box above the line that contains it.
                    _ if margin.top >= 0.
                        && margin.bottom >= 0.
                        && child_height >= line_bottom - line_top =>
                    {
                        y.max(line_top)
                    }
                    _ => y,
                };
                let x = if self.boxes[id].style.writing_mode.is_sideways_lr() {
                    width - x - output.size.width - margin.left - margin.right
                } else {
                    x
                };
                let mut location = Point {
                    x: pb.left + x + margin.left,
                    y: pb.top + y + margin.top,
                };
                if self.boxes[child].positioning == crate::Positioning::Relative {
                    let offsets = self.style_of(child.to_taffy()).inset();
                    let offset = |start: taffy::LengthPercentageAuto,
                                  end: taffy::LengthPercentageAuto,
                                  basis: Option<f32>| {
                        start
                            .maybe_resolve(basis, resolve_calc_value)
                            .or_else(|| end.maybe_resolve(basis, resolve_calc_value).map(|n| -n))
                            .unwrap_or(0.)
                    };
                    location.x += offset(offsets.left, offsets.right, Some(width));
                    location.y += offset(
                        offsets.top,
                        offsets.bottom,
                        Some((outer.height - pb_sum.height).max(0.)),
                    );
                }
                self.set_child_layout(
                    child,
                    location,
                    output.size,
                    content_parent_size.width,
                    margin,
                );
            }
            // Absolutely positioned boxes whose containing block this is.
            let oof: Vec<BoxId> = self.boxes[id]
                .children
                .iter()
                .copied()
                .filter(|c| !atomic.contains(c))
                .collect();
            for child in oof {
                self.layout_absolute_child(child, outer, border, pb);
            }
        }

        self.boxes[id].inline = Some(context);
        let mut output = LayoutOutput::from_outer_size(outer);
        // Measured from the padding box, as Taffy measures scrollable
        // overflow.
        let border_x = border.left + border.right;
        let border_y = border.top + border.bottom;
        output.scrollable_overflow_rect = taffy::Rect {
            left: 0.0,
            top: 0.0,
            right: (overflow_width.max(outer.width) - border_x).max(0.0),
            bottom: (overflow_height.max(outer.height) - border_y).max(0.0),
        };
        output.baselines.first = first_baseline;
        output.baselines.last = last_baseline;
        output
    }

    /// Records a child's layout the way Taffy would after placing it.
    fn set_child_layout(
        &mut self,
        child: BoxId,
        location: Point<f32>,
        size: Size<f32>,
        parent_width: Option<f32>,
        margin: taffy::Rect<f32>,
    ) {
        let (padding, border) = {
            let style = self.style_of(child.to_taffy());
            (
                style
                    .padding()
                    .resolve_or_zero(parent_width, resolve_calc_value),
                style
                    .border()
                    .resolve_or_zero(parent_width, resolve_calc_value),
            )
        };
        let layout = &mut self.boxes[child].layout;
        layout.location = location;
        layout.size = size;
        layout.padding = padding;
        layout.border = border;
        layout.margin = margin;
        if layout.scrollable_overflow_rect == taffy::Rect::ZERO {
            // The padding box: measured from it, like Taffy's.
            layout.scrollable_overflow_rect = taffy::Rect {
                left: 0.0,
                top: 0.0,
                right: (size.width - border.left - border.right).max(0.0),
                bottom: (size.height - border.top - border.bottom).max(0.0),
            };
        }
    }

    /// Positions an absolutely positioned child of an inline root against
    /// the root's padding box: insets where given, the start of the content
    /// otherwise.
    pub(crate) fn layout_absolute_child(
        &mut self,
        child: BoxId,
        container: Size<f32>,
        border: taffy::Rect<f32>,
        pb: taffy::Rect<f32>,
    ) {
        let padding_box = Size {
            width: (container.width - border.left - border.right).max(0.0),
            height: (container.height - border.top - border.bottom).max(0.0),
        };
        let replaced =
            self.boxes[child].kind == BoxKind::Replaced && !self.boxes[child].positioned_control;
        let rtl = self.boxes[child]
            .parent
            .is_some_and(|p| !self.boxes[p].style.writing_mode.is_bidi_ltr());
        let (justify, align) = {
            use taffy::BlockItemStyle;
            let style = self.style_of(child.to_taffy());
            (
                style.block_alignment(true, rtl),
                style.block_alignment(false, rtl),
            )
        };
        let (inset, mut margin, auto, size) = {
            let style = self.style_of(child.to_taffy());
            let inset = style.inset();
            let inset = taffy::Rect {
                left: inset
                    .left
                    .maybe_resolve(Some(padding_box.width), resolve_calc_value),
                right: inset
                    .right
                    .maybe_resolve(Some(padding_box.width), resolve_calc_value),
                top: inset
                    .top
                    .maybe_resolve(Some(padding_box.height), resolve_calc_value),
                bottom: inset
                    .bottom
                    .maybe_resolve(Some(padding_box.height), resolve_calc_value),
            };
            let auto = style.margin().map(|v| v.is_auto());
            let margin = style
                .margin()
                .resolve_or_zero(Some(padding_box.width), resolve_calc_value);
            let basis = padding_box.map(Some);
            let edges = (style
                .padding()
                .resolve_or_zero(basis.width, resolve_calc_value)
                + style
                    .border()
                    .resolve_or_zero(basis.width, resolve_calc_value))
            .sum_axes();
            let extra = if style.box_sizing() == BoxSizing::ContentBox {
                edges
            } else {
                Size::ZERO
            };
            let ratio_edges = if style.ratio_uses_content_box() {
                edges
            } else {
                Size::ZERO
            };
            let dimensions = style.size();
            let mut preferred = dimensions
                .maybe_resolve(basis, resolve_calc_value)
                .maybe_add(extra);
            if dimensions.width.is_auto()
                && justify.is_some_and(|a| a.stretch)
                && let (Some(left), Some(right)) = (inset.left, inset.right)
            {
                preferred.width =
                    Some((padding_box.width - left - right - margin.left - margin.right).max(0.));
            }
            if dimensions.height.is_auto()
                && align.is_some_and(|a| a.stretch)
                && let (Some(top), Some(bottom)) = (inset.top, inset.bottom)
            {
                preferred.height =
                    Some((padding_box.height - top - bottom - margin.top - margin.bottom).max(0.));
            }
            let size = preferred
                .ratio_with_insets(style.aspect_ratio(), ratio_edges)
                .maybe_clamp(
                    style
                        .min_size()
                        .maybe_resolve(basis, resolve_calc_value)
                        .maybe_add(extra),
                    style
                        .max_size()
                        .maybe_resolve(basis, resolve_calc_value)
                        .maybe_add(extra),
                );
            (inset, margin, auto, size)
        };
        let style = &self.boxes[child].style;
        use style::values::computed::Size as CssSize;
        let fit_width = matches!(style.clone_width(), CssSize::FitContent);
        let fit_height = matches!(style.clone_height(), CssSize::FitContent);
        let known = Size {
            width: match (inset.left, inset.right, size.width) {
                (Some(l), Some(r), None) if !replaced => {
                    let stretch = (padding_box.width - l - r - margin.left - margin.right).max(0.);
                    if fit_width || justify.is_some_and(|a| !a.stretch) {
                        let mut measure = |width| {
                            self.compute_child_layout(
                                child.to_taffy(),
                                LayoutInput {
                                    // Intrinsic inline sizing of absolute children in an
                                    // inline formatting context must retain a definite
                                    // block constraint for percentages and ratios.
                                    known_dimensions: Size {
                                        width: None,
                                        height: size.height,
                                    },
                                    known_dimensions_are_definite: Size {
                                        width: false,
                                        height: size.height.is_some(),
                                    },
                                    parent_size: padding_box.map(Some),
                                    available_space: Size {
                                        width,
                                        height: AvailableSpace::MaxContent,
                                    },
                                    sizing_mode: SizingMode::InherentSize,
                                    axis: RequestedAxis::Horizontal,
                                    run_mode: RunMode::ComputeSize,
                                    vertical_margins_are_collapsible: taffy::Line::FALSE,
                                },
                            )
                            .size
                            .width
                        };
                        let preferred = measure(AvailableSpace::MaxContent);
                        Some(if preferred > stretch {
                            stretch
                                .max(measure(AvailableSpace::MinContent))
                                .min(preferred)
                        } else {
                            preferred
                        })
                    } else {
                        Some(stretch)
                    }
                }
                (_, _, w) => w,
            },
            height: match (inset.top, inset.bottom, size.height) {
                (Some(t), Some(b), None)
                    if !replaced && !fit_height && !align.is_some_and(|a| !a.stretch) =>
                {
                    Some((padding_box.height - t - b - margin.top - margin.bottom).max(0.0))
                }
                (_, _, h) => h,
            },
        };
        let output = self.compute_child_layout(
            child.to_taffy(),
            LayoutInput {
                known_dimensions: known,
                known_dimensions_are_definite: known.map(|k| k.is_some()),
                parent_size: padding_box.map(Some),
                available_space: padding_box.map(AvailableSpace::Definite),
                sizing_mode: SizingMode::InherentSize,
                axis: RequestedAxis::Both,
                run_mode: RunMode::PerformLayout,
                vertical_margins_are_collapsible: taffy::Line::FALSE,
            },
        );
        // Auto margins absorb the free space only for a definite pair of
        // insets and a non-auto size (including a replaced natural size).
        if let (Some(left), Some(right)) = (inset.left, inset.right)
            && (size.width.is_some() || fit_width || replaced)
        {
            let free =
                padding_box.width - output.size.width - left - right - margin.left - margin.right;
            match (auto.left, auto.right) {
                (true, true) if free >= 0. => {
                    margin.left = free / 2.;
                    margin.right = free / 2.;
                }
                (true, true) if rtl => margin.left = free,
                (_, true) => margin.right = free,
                (true, false) => margin.left = free,
                _ => {}
            }
        }
        if let (Some(top), Some(bottom)) = (inset.top, inset.bottom)
            && (size.height.is_some() || fit_height || replaced)
        {
            let free =
                padding_box.height - output.size.height - top - bottom - margin.top - margin.bottom;
            match (auto.top, auto.bottom) {
                (true, true) => {
                    margin.top = free / 2.;
                    margin.bottom = free / 2.;
                }
                (true, false) => margin.top = free,
                (false, true) => margin.bottom = free,
                _ => {}
            }
        }
        let x = match (inset.left, inset.right) {
            (Some(l), Some(r)) if justify.is_some() && !auto.left && !auto.right => {
                let free =
                    padding_box.width - l - r - output.size.width - margin.left - margin.right;
                border.left + l + margin.left + justify.unwrap().offset(free, l, r)
            }
            (Some(_), Some(r)) if rtl => {
                border.left + padding_box.width - r - margin.right - output.size.width
            }
            (Some(l), _) => border.left + l + margin.left,
            (None, Some(r)) => {
                border.left + padding_box.width - r - margin.right - output.size.width
            }
            (None, None) => pb.left + margin.left,
        };
        let y = match (inset.top, inset.bottom) {
            (Some(t), Some(b)) if align.is_some() && !auto.top && !auto.bottom => {
                let free =
                    padding_box.height - t - b - output.size.height - margin.top - margin.bottom;
                border.top + t + margin.top + align.unwrap().offset(free, t, b)
            }
            (Some(t), _) => border.top + t + margin.top,
            (None, Some(b)) => {
                border.top + padding_box.height - b - margin.bottom - output.size.height
            }
            (None, None) => pb.top + margin.top,
        };
        self.set_child_layout(
            child,
            Point { x, y },
            output.size,
            Some(padding_box.width),
            margin,
        );
    }
}

/// Breaks the lines of an inline layout so that each takes the band free
/// of floats at its height: the band's start and width come from the
/// block context, and a band too narrow to hold anything is passed over
/// for the next one down. Returns the bottom of the lowest line.
fn break_lines_around_floats(
    layout: &mut parley::Layout<catpaw_text::Brush>,
    ctx: &BlockContext<'_>,
    width: f32,
    shapes: Option<&shapes::Wrap>,
    clears: &[(usize, taffy::Clear)],
    atomic_line_height: f32,
) -> (f32, f32) {
    let mut clearance = 0f32;
    // A band the floats leave no room in is passed over for the space
    // below all of them.
    let usable = |ctx: &BlockContext<'_>, slot: taffy::ContentSlot| {
        if slot.segment_id.is_some() && slot.width < 1.0 {
            ctx.find_content_slot(slot.y, taffy::Clear::Both, None)
        } else {
            slot
        }
    };
    let first = usable(ctx, ctx.find_content_slot(0.0, taffy::Clear::None, None));
    let mut beside_floats = first.segment_id.is_some();
    let mut estimate = layout
        .inline_boxes()
        .iter()
        .find(|i| i.height > 0.)
        .map_or(1., |i| i.height);
    let mut attempts = 0_u16;
    let mut measured = false;
    let mut breaker = layout.break_lines();
    {
        let state = breaker.state_mut();
        state.set_inline_box_min_height(atomic_line_height);
        state.set_layout_max_advance(width);
        state.set_line_max_advance(first.width.max(0.0));
        state.set_line_x(first.x);
        state.set_line_y(f64::from(first.y));
        if let Some(wrap) = shapes {
            let (x, space) = wrap.space(width, 0., estimate);
            state.set_line_x(x);
            state.set_line_max_advance(space);
            state.set_line_y(0.);
        }
    }
    // The bottom of each line, for the height; a trailing empty line (from
    // a final forced break) does not count, as Parley has it.
    let mut bottoms: Vec<f32> = Vec::new();
    loop {
        let before = (shapes.is_some() || beside_floats).then(|| breaker.state().clone());
        let Some(yielded) = breaker.break_next() else {
            break;
        };
        match yielded {
            parley::layout::YieldData::LineBreak(data) => {
                let ink = breaker.prior_trimmed_advance();
                if shapes.is_none()
                    && beside_floats
                    && let Some(before) = before.as_ref()
                    && ink > before.line_max_advance() + 0.01
                    && ink <= width + 0.01
                {
                    let y = before.line_y() as f32;
                    let current = ctx.find_content_slot(y, taffy::Clear::None, None);
                    let mut next = ctx.find_content_slot(y, taffy::Clear::None, current.segment_id);
                    if next.segment_id.is_none() {
                        next = ctx.find_content_slot(y, taffy::Clear::Both, None);
                    }
                    if next.y > y {
                        breaker.revert_to(before.clone());
                        let state = breaker.state_mut();
                        state.set_line_x(next.x);
                        state.set_line_max_advance(next.width.max(0.));
                        state.set_line_y(f64::from(next.y));
                        beside_floats = next.segment_id.is_some();
                        continue;
                    }
                }
                if let (Some(wrap), Some(before)) = (shapes, before) {
                    let y = before.line_y() as f32;
                    let space = before.line_max_advance();
                    // A line's height can change when it contains atomic
                    // inlines. Measure it and retry against the whole band.
                    let h = (data.line_y_end - data.line_y_start) as f32;
                    let adjust = !measured && h > 0. && (h - estimate).abs() > 0.001;
                    if h > 0. {
                        estimate = h;
                    }
                    let mut next_y = y;
                    if adjust {
                        measured = true;
                    } else if space < width
                        && ink > space + 0.01
                        && ink <= width + 0.01
                        && attempts <= 512
                    {
                        attempts += 1;
                        // Search for a wider band when the first item
                        // does not fit. Bound the cost for very tall boxes.
                        next_y = if attempts > 512 {
                            wrap.below(y)
                        } else {
                            y + 1.
                        };
                    }
                    if adjust || next_y > y {
                        breaker.revert_to(before);
                        let state = breaker.state_mut();
                        let (x, space) = wrap.space(width, next_y, estimate);
                        state.set_line_x(x);
                        state.set_line_max_advance(space);
                        state.set_line_y(f64::from(next_y));
                        continue;
                    }
                    measured = false;
                    attempts = 0;
                }
                if !clears.is_empty()
                    && let Ok(i) =
                        clears.binary_search_by_key(&breaker.prior_text_end(), |(end, _)| *end)
                    && let Some(bottom) = ctx.cleared_threshold(clears[i].1)
                {
                    clearance = clearance.max(bottom);
                    if bottom > data.line_y_end as f32 {
                        breaker.state_mut().set_line_y(f64::from(bottom));
                    }
                }
                bottoms.push(data.line_y_end as f32);
                let state = breaker.state_mut();
                if let Some(wrap) = shapes {
                    let (x, space) = wrap.space(width, state.line_y() as f32, estimate);
                    state.set_line_x(x);
                    state.set_line_max_advance(space);
                } else if beside_floats {
                    let min_y = state.line_y() as f32;
                    let next = usable(ctx, ctx.find_content_slot(min_y, taffy::Clear::None, None));
                    beside_floats = next.segment_id.is_some();
                    state.set_line_max_advance(next.width.max(0.0));
                    state.set_line_x(next.x);
                    state.set_line_y(f64::from(next.y));
                } else {
                    state.set_line_x(0.0);
                    state.set_line_max_advance(width);
                }
            }
            parley::layout::YieldData::MaxHeightExceeded(_) => {}
            parley::layout::YieldData::InlineBoxBreak(data) => {
                // No floated inline boxes are made yet; one would sit on
                // the line as an in-flow box.
                let state = breaker.state_mut();
                state.append_inline_box_to_line(data.advance, f32::NEG_INFINITY);
            }
        }
    }
    breaker.finish();
    let last_is_empty = layout
        .lines()
        .last()
        .is_some_and(|line| line.text_range().is_empty() && line.items().next().is_none());
    if last_is_empty && layout.len() >= 2 {
        bottoms.pop();
    }
    (
        bottoms
            .into_iter()
            .fold(0.0_f32, f32::max)
            .max(layout.height().min(0.0)),
        clearance,
    )
}

fn text_align(align: style::values::computed::TextAlign) -> parley::Alignment {
    use style::values::computed::TextAlign;
    match align {
        TextAlign::Start | TextAlign::MozLeft | TextAlign::MozCenter | TextAlign::MozRight => {
            parley::Alignment::Start
        }
        TextAlign::Left => parley::Alignment::Left,
        TextAlign::Right => parley::Alignment::Right,
        TextAlign::Center => parley::Alignment::Center,
        TextAlign::Justify => parley::Alignment::Justify,
        TextAlign::End => parley::Alignment::End,
    }
}

fn text_align_last(align: style::values::computed::TextAlignLast) -> Option<parley::Alignment> {
    use style::values::computed::TextAlignLast;
    match align {
        TextAlignLast::Auto => None,
        TextAlignLast::Start => Some(parley::Alignment::Start),
        TextAlignLast::End => Some(parley::Alignment::End),
        TextAlignLast::Left => Some(parley::Alignment::Left),
        TextAlignLast::Right => Some(parley::Alignment::Right),
        TextAlignLast::Center => Some(parley::Alignment::Center),
        TextAlignLast::Justify => Some(parley::Alignment::Justify),
    }
}

impl TraversePartialTree for LayoutTree {
    type ChildIter<'a> = ChildIter<'a>;

    fn child_ids(&self, parent: NodeId) -> Self::ChildIter<'_> {
        self.boxes[BoxId::from_taffy(parent)]
            .children
            .iter()
            .map(to_taffy as fn(&BoxId) -> NodeId)
    }

    fn child_count(&self, parent: NodeId) -> usize {
        self.boxes[BoxId::from_taffy(parent)].children.len()
    }

    fn get_child_id(&self, parent: NodeId, index: usize) -> NodeId {
        self.boxes[BoxId::from_taffy(parent)].children[index].to_taffy()
    }
}

impl TraverseTree for LayoutTree {}

impl LayoutPartialTree for LayoutTree {
    type CoreContainerStyle<'a>
        = TaffyStyloStyle<&'a ComputedValues>
    where
        Self: 'a;
    type CustomIdent = Atom;

    fn get_core_container_style(&self, id: NodeId) -> Self::CoreContainerStyle<'_> {
        self.style_of(id)
    }

    fn resolve_calc_value(&self, val: *const (), basis: f32) -> f32 {
        resolve_calc_value(val, basis)
    }

    fn set_unrounded_layout(&mut self, id: NodeId, layout: &Layout) {
        self.boxes[BoxId::from_taffy(id)].layout = *layout;
    }

    fn compute_child_layout(&mut self, id: NodeId, inputs: LayoutInput) -> LayoutOutput {
        compute_cached_layout(self, id, inputs, |tree, id, inputs| {
            tree.dispatch(id, inputs, None)
        })
    }
}

impl LayoutTree {
    /// Drops what a subtree carried over from the last tree: its caches
    /// answer for the inputs it had there, and it is asked for others.
    fn forget_carried_over(&mut self, root: BoxId) {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let b = &mut self.boxes[id];
            b.transplanted = false;
            b.cache.clear();
            stack.extend(b.children.iter().copied());
        }
    }
}

impl CacheTree for LayoutTree {
    fn cache_get(&mut self, id: NodeId, input: &LayoutInput) -> Option<LayoutOutput> {
        let id = BoxId::from_taffy(id);
        let hit = self.boxes[id].cache.get(input);
        if hit.is_some() {
            if let Some(ctx) = &mut self.boxes[id].inline
                && input.run_mode == RunMode::PerformLayout
                && input.known_dimensions.width.is_some()
                && ctx.line_inputs.is_some()
                && ctx.boxes.is_empty()
            {
                ctx.flow_input = Some(*input);
            }
        } else if self.boxes[id].transplanted {
            self.forget_carried_over(id);
        }
        hit
    }

    fn cache_store(&mut self, id: NodeId, input: &LayoutInput, output: LayoutOutput) {
        self.boxes[BoxId::from_taffy(id)].cache.store(input, output);
    }

    fn cache_clear(&mut self, id: NodeId) {
        self.boxes[BoxId::from_taffy(id)].cache.clear();
    }
}

impl LayoutBlockContainer for LayoutTree {
    type BlockContainerStyle<'a>
        = TaffyStyloStyle<&'a ComputedValues>
    where
        Self: 'a;
    type BlockItemStyle<'a>
        = TaffyStyloStyle<&'a ComputedValues>
    where
        Self: 'a;

    fn get_block_container_style(&self, id: NodeId) -> Self::BlockContainerStyle<'_> {
        self.style_of(id)
    }

    fn get_block_child_style(&self, id: NodeId) -> Self::BlockItemStyle<'_> {
        self.style_of(id)
    }

    fn compute_block_child_layout(
        &mut self,
        id: NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        compute_cached_layout(self, id, inputs, |tree, id, inputs| {
            tree.dispatch(id, inputs, block_ctx)
        })
    }
}

impl LayoutFlexboxContainer for LayoutTree {
    fn set_flex_line(&mut self, node: NodeId, line: usize) {
        self.boxes[BoxId::from_taffy(node)].flex_line = line;
    }

    type FlexboxContainerStyle<'a>
        = TaffyStyloStyle<&'a ComputedValues>
    where
        Self: 'a;
    type FlexboxItemStyle<'a>
        = TaffyStyloStyle<&'a ComputedValues>
    where
        Self: 'a;

    fn get_flexbox_container_style(&self, id: NodeId) -> Self::FlexboxContainerStyle<'_> {
        self.style_of(id)
    }

    fn get_flexbox_child_style(&self, id: NodeId) -> Self::FlexboxItemStyle<'_> {
        self.style_of(id)
    }
}

impl LayoutGridContainer for LayoutTree {
    type GridContainerStyle<'a>
        = TaffyStyloStyle<&'a ComputedValues>
    where
        Self: 'a;
    type GridItemStyle<'a>
        = TaffyStyloStyle<&'a ComputedValues>
    where
        Self: 'a;

    fn set_detailed_grid_info(&mut self, id: NodeId, info: taffy::DetailedGridInfo<Atom>) {
        self.grid_tracks
            .insert(BoxId::from_taffy(id), std::sync::Arc::new(info));
    }

    fn get_grid_container_style(&self, id: NodeId) -> Self::GridContainerStyle<'_> {
        self.style_of(id)
    }

    fn get_grid_child_style(&self, id: NodeId) -> Self::GridItemStyle<'_> {
        self.style_of(id)
    }
}
