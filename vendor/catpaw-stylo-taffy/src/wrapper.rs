use crate::convert;
use convert::stylo;
use std::ops::Deref;
use style::properties::ComputedValues;
use style::values::CustomIdent;
use style::{Atom, OwnedSlice};

#[cfg(feature = "grid")]
use style::values::{
    computed::{GridTemplateAreas, LengthPercentage},
    generics::grid::{TrackListValue, TrackRepeat, TrackSize},
    specified::position::NamedArea,
};

/// Taffy's x axis is inline progression and y is block progression.
/// A child's outer box uses the axes of its containing formatting context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axes {
    Horizontal,
    VerticalRl,
    VerticalLr,
}

impl Axes {
    pub fn of(style: &ComputedValues) -> Self {
        if style.writing_mode.is_vertical_rl() {
            Self::VerticalRl
        } else if style.writing_mode.is_vertical() {
            Self::VerticalLr
        } else {
            Self::Horizontal
        }
    }

    pub fn vertical(self) -> bool {
        self != Self::Horizontal
    }

    pub fn size<T>(self, value: taffy::Size<T>) -> taffy::Size<T> {
        if self.vertical() {
            taffy::Size {
                width: value.height,
                height: value.width,
            }
        } else {
            value
        }
    }

    fn logical<T: Copy>(self, value: taffy::Rect<T>) -> taffy::Rect<T> {
        let taffy::Rect {
            left,
            right,
            top,
            bottom,
        } = value;
        match self {
            Self::Horizontal => value,
            Self::VerticalRl => taffy::Rect {
                left: top,
                right: bottom,
                top: right,
                bottom: left,
            },
            Self::VerticalLr => taffy::Rect {
                left: top,
                right: bottom,
                top: left,
                bottom: right,
            },
        }
    }

    pub fn physical<T: Copy>(self, value: taffy::Rect<T>) -> taffy::Rect<T> {
        let taffy::Rect {
            left,
            right,
            top,
            bottom,
        } = value;
        match self {
            Self::Horizontal => value,
            Self::VerticalRl => taffy::Rect {
                left: bottom,
                right: top,
                top: left,
                bottom: right,
            },
            Self::VerticalLr => taffy::Rect {
                left: top,
                right: bottom,
                top: left,
                bottom: right,
            },
        }
    }
}

/// A wrapper struct for anything that `Deref`s to a [`stylo::ComputedValues`](ComputedValues) (can be pointed to by an `&` reference, [`Arc`](std::sync::Arc),
/// [`Ref`](std::cell::Ref), etc). It implements [`taffy`]'s [layout traits](taffy::traits) and can used with Taffy's [layout algorithms](taffy::compute).
pub struct TaffyStyloStyle<T: Deref<Target = ComputedValues>>(
    pub T,
    pub Axes,
    pub bool,
    /// Used half-border widths from collapsed table grid resolution.
    pub Option<taffy::Rect<f32>>,
    /// Physical intrinsic ratio for replaced content, if the resource supplied one.
    pub Option<f32>,
);

// Deref<stylo::ComputedValues> impl
impl<T: Deref<Target = ComputedValues>> From<T> for TaffyStyloStyle<T> {
    fn from(value: T) -> Self {
        Self(value, Axes::Horizontal, false, None, None)
    }
}

// Into<taffy::Style> impl
impl<T: Deref<Target = ComputedValues>> From<TaffyStyloStyle<T>> for taffy::Style<Atom> {
    fn from(value: TaffyStyloStyle<T>) -> Self {
        convert::to_taffy_style(&value.0)
    }
}

// CoreStyle impl
impl<T: Deref<Target = ComputedValues>> taffy::CoreStyle for TaffyStyloStyle<T> {
    type CustomIdent = Atom;

    #[inline]
    fn is_compressible_replaced(&self) -> bool {
        self.2
    }

    #[inline]
    fn box_generation_mode(&self) -> taffy::BoxGenerationMode {
        convert::box_generation_mode(self.0.get_box().display)
    }

    #[inline]
    fn is_block(&self) -> bool {
        convert::is_block(self.0.get_box().display)
    }

    #[inline]
    fn box_sizing(&self) -> taffy::BoxSizing {
        convert::box_sizing(self.0.get_position().box_sizing)
    }

    #[inline]
    fn direction(&self) -> taffy::Direction {
        let mode = self.0.writing_mode;
        if mode.is_vertical() && !mode.is_inline_tb() || mode.is_horizontal() && !mode.is_bidi_ltr()
        {
            taffy::Direction::Rtl
        } else {
            taffy::Direction::Ltr
        }
    }

    #[inline]
    fn overflow(&self) -> taffy::Point<taffy::Overflow> {
        let box_styles = self.0.get_box();
        let x = convert::overflow(box_styles.overflow_x);
        let y = convert::overflow(box_styles.overflow_y);
        if self.1.vertical() {
            taffy::Point { x: y, y: x }
        } else {
            taffy::Point { x, y }
        }
    }

    #[inline]
    fn scrollbar_width(&self) -> f32 {
        0.0
    }

    #[inline]
    fn contain(&self) -> taffy::Contain {
        let box_styles = self.0.get_box();
        let mut contain = convert::contain(box_styles.contain, box_styles.display);
        if self.0.clone_content_visibility() != style::values::computed::ContentVisibility::Visible
        {
            contain |= taffy::Contain::LAYOUT | taffy::Contain::PAINT;
        }
        contain
    }

    #[inline]
    fn position(&self) -> taffy::Position {
        convert::position(self.0.get_box().position)
    }

    #[inline]
    fn inset(&self) -> taffy::Rect<taffy::LengthPercentageAuto> {
        // A sticky offset constrains the final position in the scrollport.
        // It must not move the normal-flow box during measurement.
        if matches!(
            self.0.get_box().position,
            stylo::Position::Sticky | stylo::Position::Static
        ) {
            return taffy::Rect::auto();
        }
        let position_styles = self.0.get_position();
        self.1.logical(taffy::Rect {
            left: convert::inset(&position_styles.left),
            right: convert::inset(&position_styles.right),
            top: convert::inset(&position_styles.top),
            bottom: convert::inset(&position_styles.bottom),
        })
    }

    #[inline]
    fn size(&self) -> taffy::Size<taffy::Dimension> {
        let position_styles = self.0.get_position();
        self.1.size(taffy::Size {
            width: convert::dimension(&position_styles.width),
            height: convert::dimension(&position_styles.height),
        })
    }

    #[inline]
    fn min_size(&self) -> taffy::Size<taffy::LengthPercentageAuto> {
        let position_styles = self.0.get_position();
        self.1.size(taffy::Size {
            width: convert::min_bound(&self.0, &position_styles.min_width, true),
            height: convert::min_bound(&self.0, &position_styles.min_height, false),
        })
    }

    #[inline]
    fn max_size(&self) -> taffy::Size<taffy::LengthPercentageAuto> {
        let position_styles = self.0.get_position();
        self.1.size(taffy::Size {
            width: convert::max_bound(&self.0, &position_styles.max_width, true),
            height: convert::max_bound(&self.0, &position_styles.max_height, false),
        })
    }

    #[inline]
    fn aspect_ratio(&self) -> Option<f32> {
        let preferred = self.0.get_position().aspect_ratio;
        let fallback = convert::aspect_ratio(preferred);
        let ratio = if preferred.auto {
            self.4.or(fallback)
        } else {
            fallback
        };
        ratio
            .filter(|v| *v > 0. && v.is_finite() && v.recip().is_finite())
            .map(|ratio| {
                if self.1.vertical() {
                    ratio.recip()
                } else {
                    ratio
                }
            })
    }

    #[inline]
    fn ratio_uses_content_box(&self) -> bool {
        self.0.get_position().aspect_ratio.auto || self.box_sizing() == taffy::BoxSizing::ContentBox
    }

    #[inline]
    fn margin(&self) -> taffy::Rect<taffy::LengthPercentageAuto> {
        let margin_styles = self.0.get_margin();
        self.1.logical(taffy::Rect {
            left: convert::margin(&margin_styles.margin_left),
            right: convert::margin(&margin_styles.margin_right),
            top: convert::margin(&margin_styles.margin_top),
            bottom: convert::margin(&margin_styles.margin_bottom),
        })
    }

    #[inline]
    fn padding(&self) -> taffy::Rect<taffy::LengthPercentage> {
        let padding_styles = self.0.get_padding();
        self.1.logical(taffy::Rect {
            left: convert::length_percentage(&padding_styles.padding_left.0),
            right: convert::length_percentage(&padding_styles.padding_right.0),
            top: convert::length_percentage(&padding_styles.padding_top.0),
            bottom: convert::length_percentage(&padding_styles.padding_bottom.0),
        })
    }

    #[inline]
    fn border(&self) -> taffy::Rect<taffy::LengthPercentage> {
        if let Some(widths) = self.3 {
            return self.1.logical(widths.map(taffy::style_helpers::length));
        }
        let border_styles = self.0.get_border();
        self.1.logical(taffy::Rect {
            left: convert::border(
                &border_styles.border_left_width,
                border_styles.border_left_style,
            ),
            right: convert::border(
                &border_styles.border_right_width,
                border_styles.border_right_style,
            ),
            top: convert::border(
                &border_styles.border_top_width,
                border_styles.border_top_style,
            ),
            bottom: convert::border(
                &border_styles.border_bottom_width,
                border_styles.border_bottom_style,
            ),
        })
    }
}

// BlockContainerStyle impl
#[cfg(feature = "block")]
impl<T: Deref<Target = ComputedValues>> taffy::BlockContainerStyle for TaffyStyloStyle<T> {
    #[inline]
    fn text_align(&self) -> taffy::TextAlign {
        convert::text_align(self.0.clone_text_align())
    }

    #[inline]
    fn align_content(&self) -> Option<taffy::AlignContent> {
        convert::content_alignment(self.0.get_position().align_content, self.0.clone_display())
    }
}

// BlockItemStyle impl
#[cfg(feature = "block")]
impl<T: Deref<Target = ComputedValues>> taffy::BlockItemStyle for TaffyStyloStyle<T> {
    #[inline]
    fn is_table(&self) -> bool {
        convert::is_table(self.0.clone_display())
    }
    fn block_alignment(&self, inline: bool, rtl: bool) -> Option<taffy::BlockAlignment> {
        use style::values::specified::align::AlignFlags as A;
        let pos = self.0.get_position();
        let align = if inline {
            pos.justify_self.0
        } else {
            pos.align_self.0
        };
        let value = align.value();
        if matches!(value, A::AUTO | A::NORMAL) {
            return None;
        }
        let reversed = inline && rtl;
        let start = if reversed { 1. } else { 0. };
        let child = self.0.writing_mode;
        // Project the child's own start edge onto the parent axis, then
        // account for the physical inversion of a vertical-rl block axis.
        let horizontal = inline != self.1.vertical();
        let reverse_self = if horizontal {
            if child.is_vertical() {
                child.is_vertical_rl()
            } else {
                !child.is_bidi_ltr()
            }
        } else {
            child.is_vertical() && !child.is_inline_tb()
        } ^ (!inline && self.1 == Axes::VerticalRl);
        let fraction = match value {
            A::CENTER => 0.5,
            A::START | A::FLEX_START | A::BASELINE | A::STRETCH => start,
            A::END | A::FLEX_END | A::LAST_BASELINE => 1. - start,
            A::LEFT => 0.,
            A::RIGHT => 1.,
            A::SELF_START | A::SELF_END => {
                if reverse_self ^ (value == A::SELF_END) {
                    1.
                } else {
                    0.
                }
            }
            _ => return None,
        };
        let safe = if align.flags().contains(A::SAFE) {
            Some(true)
        } else if align.flags().contains(A::UNSAFE) {
            Some(false)
        } else {
            None
        };
        Some(taffy::BlockAlignment {
            fraction,
            reversed,
            stretch: value == A::STRETCH,
            safe,
        })
    }
    // CatPaw: floats and clearance reach Taffy's block layout.
    #[cfg(feature = "floats")]
    #[inline]
    fn float(&self) -> taffy::Float {
        convert::float(self.0.clone_float())
    }
    #[cfg(feature = "floats")]
    #[inline]
    fn clear(&self) -> taffy::Clear {
        convert::clear(self.0.clone_clear())
    }
}

// FlexboxContainerStyle impl
#[cfg(feature = "flexbox")]
impl<T: Deref<Target = ComputedValues>> taffy::FlexboxContainerStyle for TaffyStyloStyle<T> {
    #[inline]
    fn flex_direction(&self) -> taffy::FlexDirection {
        convert::flex_direction(self.0.get_position().flex_direction)
    }

    #[inline]
    fn flex_wrap(&self) -> taffy::FlexWrap {
        convert::flex_wrap(self.0.get_position().flex_wrap)
    }

    #[inline]
    fn gap(&self) -> taffy::Size<taffy::LengthPercentage> {
        let position_styles = self.0.get_position();
        taffy::Size {
            width: convert::gap(&position_styles.column_gap),
            height: convert::gap(&position_styles.row_gap),
        }
    }

    #[inline]
    fn align_content(&self) -> Option<taffy::AlignContent> {
        convert::content_alignment(self.0.get_position().align_content, self.0.clone_display())
    }

    #[inline]
    fn align_items(&self) -> Option<taffy::AlignItems> {
        convert::item_alignment(self.0.get_position().align_items.0, false)
    }

    #[inline]
    fn justify_content(&self) -> Option<taffy::JustifyContent> {
        convert::justify_content(
            self.0.get_position().justify_content,
            self.0.get_position().flex_direction,
            self.0.clone_direction(),
            self.0.clone_display(),
        )
    }
}

// FlexboxItemStyle impl
#[cfg(feature = "flexbox")]
impl<T: Deref<Target = ComputedValues>> taffy::FlexboxItemStyle for TaffyStyloStyle<T> {
    #[inline]
    fn flex_basis(&self) -> taffy::Dimension {
        convert::flex_basis(&self.0.get_position().flex_basis)
    }

    #[inline]
    fn flex_grow(&self) -> f32 {
        self.0.get_position().flex_grow.0
    }

    #[inline]
    fn flex_shrink(&self) -> f32 {
        self.0.get_position().flex_shrink.0
    }

    #[inline]
    fn align_self(&self) -> Option<taffy::AlignSelf> {
        convert::item_alignment(self.0.get_position().align_self.0, false)
    }
}

#[cfg(feature = "grid")]
pub struct GridAreaWrapper<'a>(pub &'a [NamedArea]);
#[cfg(feature = "grid")]
impl<'a> IntoIterator for GridAreaWrapper<'a> {
    type Item = taffy::GridTemplateArea<Atom>;

    type IntoIter = std::iter::Map<
        std::slice::Iter<'a, NamedArea>,
        for<'b> fn(&'b NamedArea) -> taffy::GridTemplateArea<Atom>,
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(convert::grid_template_area)
    }
}

#[cfg(feature = "grid")]
type SliceMapIter<'a, Input, Output> =
    core::iter::Map<core::slice::Iter<'a, Input>, for<'c> fn(&'c Input) -> Output>;
#[cfg(feature = "grid")]
type SliceMapRefIter<'a, Input, Output> =
    core::iter::Map<core::slice::Iter<'a, Input>, for<'c> fn(&'c Input) -> &'c Output>;

// Line name iterator type aliases
#[cfg(feature = "grid")]
type LineNameSetIter<'a> = SliceMapRefIter<'a, CustomIdent, Atom>;
#[cfg(feature = "grid")]
type LineNameIter<'a> = core::iter::Map<
    core::slice::Iter<'a, OwnedSlice<CustomIdent>>,
    fn(&OwnedSlice<CustomIdent>) -> LineNameSetIter<'_>,
>;

#[derive(Clone)]
#[cfg(feature = "grid")]
pub struct StyloLineNameIter<'a>(LineNameIter<'a>);
#[cfg(feature = "grid")]
impl<'a> StyloLineNameIter<'a> {
    /// Create a new StyloLineNameIter
    pub fn new(names: &'a OwnedSlice<OwnedSlice<CustomIdent>>) -> Self {
        Self(names.iter().map(|names| names.iter().map(|ident| &ident.0)))
    }
}
#[cfg(feature = "grid")]
impl<'a> Iterator for StyloLineNameIter<'a> {
    type Item = core::iter::Map<core::slice::Iter<'a, CustomIdent>, fn(&CustomIdent) -> &Atom>;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}
#[cfg(feature = "grid")]
impl ExactSizeIterator for StyloLineNameIter<'_> {}
#[cfg(feature = "grid")]
impl<'a> taffy::TemplateLineNames<'a, Atom> for StyloLineNameIter<'a> {
    type LineNameSet<'b>
        = SliceMapRefIter<'b, CustomIdent, Atom>
    where
        Self: 'b;
}
#[cfg(feature = "grid")]
pub struct RepetitionWrapper<'a>(
    &'a TrackRepeat<LengthPercentage, i32>,
    taffy::RepetitionCount,
    convert::GridBasis<'a>,
);

#[cfg(feature = "grid")]
#[derive(Clone)]
pub struct TrackSizes<'a> {
    sizes: core::slice::Iter<'a, TrackSize<LengthPercentage>>,
    basis: convert::GridBasis<'a>,
}

#[cfg(feature = "grid")]
impl Iterator for TrackSizes<'_> {
    type Item = taffy::TrackSizingFunction;
    fn next(&mut self) -> Option<Self::Item> {
        Some(convert::track_with_basis(self.sizes.next()?, self.basis))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.sizes.size_hint()
    }
}
#[cfg(feature = "grid")]
impl ExactSizeIterator for TrackSizes<'_> {}

/// Bound the expanded explicit grid before doing arithmetic with Taffy's
/// 16-bit track counts. Keep complete repetitions and avoid allocating an
/// expanded track list, even for CSS-supplied counts near i32::MAX.
#[cfg(feature = "grid")]
#[derive(Clone)]
pub struct GridTracks<'a> {
    entries: core::slice::Iter<'a, TrackListValue<LengthPercentage, i32>>,
    final_count: Option<taffy::RepetitionCount>,
    basis: convert::GridBasis<'a>,
}
#[cfg(feature = "grid")]
impl<'a> GridTracks<'a> {
    pub(crate) fn new(
        values: &'a [TrackListValue<LengthPercentage, i32>],
        basis: convert::GridBasis<'a>,
    ) -> Self {
        let mut remaining = 10_000_usize;
        let mut len = 0;
        let mut final_count = None;
        for item in values {
            if remaining == 0 {
                break;
            }
            match item {
                TrackListValue::TrackSize(_) => remaining -= 1,
                TrackListValue::TrackRepeat(repeat) => {
                    let width = repeat.track_sizes.len();
                    if width == 0 || width > remaining {
                        break;
                    }
                    let count = match convert::track_repeat(repeat.count) {
                        taffy::RepetitionCount::Count(n) => usize::from(n),
                        _ => 1,
                    };
                    if count > remaining / width {
                        final_count =
                            Some(taffy::RepetitionCount::Count((remaining / width) as u16));
                        len += 1;
                        break;
                    }
                    remaining -= width * count;
                }
            }
            len += 1;
        }
        Self {
            entries: values[..len].iter(),
            basis,
            final_count,
        }
    }
}

#[cfg(feature = "grid")]
impl<'a> Iterator for GridTracks<'a> {
    type Item = taffy::GenericGridTemplateComponent<Atom, RepetitionWrapper<'a>>;
    fn next(&mut self) -> Option<Self::Item> {
        Some(match self.entries.next()? {
            TrackListValue::TrackSize(size) => taffy::GenericGridTemplateComponent::Single(
                convert::track_with_basis(size, self.basis),
            ),
            TrackListValue::TrackRepeat(repeat) => {
                let count = if self.entries.len() == 0 {
                    self.final_count
                } else {
                    None
                };
                taffy::GenericGridTemplateComponent::Repeat(RepetitionWrapper(
                    repeat,
                    count.unwrap_or_else(|| convert::track_repeat(repeat.count)),
                    self.basis,
                ))
            }
        })
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.entries.size_hint()
    }
}

#[cfg(feature = "grid")]
impl ExactSizeIterator for GridTracks<'_> {}
#[cfg(feature = "grid")]
impl taffy::GenericRepetition for RepetitionWrapper<'_> {
    type CustomIdent = Atom;

    type RepetitionTrackList<'a>
        = TrackSizes<'a>
    where
        Self: 'a;

    type TemplateLineNames<'a>
        = StyloLineNameIter<'a>
    where
        Self: 'a;

    fn count(&self) -> taffy::RepetitionCount {
        self.1
    }

    fn tracks(&self) -> Self::RepetitionTrackList<'_> {
        TrackSizes {
            sizes: self.0.track_sizes.iter(),
            basis: self.2,
        }
    }

    fn lines_names(&self) -> Self::TemplateLineNames<'_> {
        StyloLineNameIter::new(&self.0.line_names)
    }
}

#[cfg(feature = "grid")]
impl<T: Deref<Target = ComputedValues>> taffy::GridContainerStyle for TaffyStyloStyle<T> {
    type Repetition<'a>
        = RepetitionWrapper<'a>
    where
        Self: 'a;

    type TemplateTrackList<'a>
        = GridTracks<'a>
    where
        Self: 'a;

    type AutoTrackList<'a>
        = TrackSizes<'a>
    where
        Self: 'a;

    type TemplateLineNames<'a>
        = StyloLineNameIter<'a>
    where
        Self: 'a;
    type GridTemplateAreas<'a>
        = SliceMapIter<'a, NamedArea, taffy::GridTemplateArea<Atom>>
    where
        Self: 'a;

    #[inline]
    fn grid_template_rows(&self) -> Option<Self::TemplateTrackList<'_>> {
        match &self.0.get_position().grid_template_rows {
            stylo::GenericGridTemplateComponent::None => None,
            stylo::GenericGridTemplateComponent::TrackList(list) => {
                Some(GridTracks::new(&list.values, Some((&self.0, false))))
            }

            // TODO: Implement subgrid and masonry
            stylo::GenericGridTemplateComponent::Subgrid(_) => None,
            stylo::GenericGridTemplateComponent::Masonry => None,
        }
    }

    #[inline]
    fn grid_template_columns(&self) -> Option<Self::TemplateTrackList<'_>> {
        match &self.0.get_position().grid_template_columns {
            stylo::GenericGridTemplateComponent::None => None,
            stylo::GenericGridTemplateComponent::TrackList(list) => {
                Some(GridTracks::new(&list.values, Some((&self.0, true))))
            }

            // TODO: Implement subgrid and masonry
            stylo::GenericGridTemplateComponent::Subgrid(_) => None,
            stylo::GenericGridTemplateComponent::Masonry => None,
        }
    }

    #[inline]
    fn grid_auto_rows(&self) -> Self::AutoTrackList<'_> {
        TrackSizes {
            sizes: self.0.get_position().grid_auto_rows.0.iter(),
            basis: Some((&self.0, false)),
        }
    }

    #[inline]
    fn grid_auto_columns(&self) -> Self::AutoTrackList<'_> {
        TrackSizes {
            sizes: self.0.get_position().grid_auto_columns.0.iter(),
            basis: Some((&self.0, true)),
        }
    }

    fn grid_template_areas(&self) -> Option<Self::GridTemplateAreas<'_>> {
        match &self.0.get_position().grid_template_areas {
            GridTemplateAreas::Areas(areas) => {
                Some(areas.0.areas.iter().map(|area| taffy::GridTemplateArea {
                    name: area.name.clone(),
                    row_start: area.rows.start as u16,
                    row_end: area.rows.end as u16,
                    column_start: area.columns.start as u16,
                    column_end: area.columns.end as u16,
                }))
            }
            GridTemplateAreas::None => None,
        }
    }

    fn grid_template_area_row_count(&self) -> u16 {
        match &self.0.get_position().grid_template_areas {
            GridTemplateAreas::Areas(areas) => areas.0.strings.len() as u16,
            GridTemplateAreas::None => 0,
        }
    }

    fn grid_template_area_column_count(&self) -> u16 {
        match &self.0.get_position().grid_template_areas {
            GridTemplateAreas::Areas(areas) => areas.0.width as u16,
            GridTemplateAreas::None => 0,
        }
    }

    fn grid_template_column_names(&self) -> Option<Self::TemplateLineNames<'_>> {
        match &self.0.get_position().grid_template_columns {
            stylo::GenericGridTemplateComponent::None => None,
            stylo::GenericGridTemplateComponent::TrackList(list) => {
                Some(StyloLineNameIter::new(&list.line_names))
            }
            // TODO: Implement subgrid and masonry
            stylo::GenericGridTemplateComponent::Subgrid(_) => None,
            stylo::GenericGridTemplateComponent::Masonry => None,
        }
    }

    fn grid_template_row_names(&self) -> Option<Self::TemplateLineNames<'_>> {
        match &self.0.get_position().grid_template_rows {
            stylo::GenericGridTemplateComponent::None => None,
            stylo::GenericGridTemplateComponent::TrackList(list) => {
                Some(StyloLineNameIter::new(&list.line_names))
            }
            // TODO: Implement subgrid and masonry
            stylo::GenericGridTemplateComponent::Subgrid(_) => None,
            stylo::GenericGridTemplateComponent::Masonry => None,
        }
    }

    #[inline]
    fn grid_auto_flow(&self) -> taffy::GridAutoFlow {
        convert::grid_auto_flow(self.0.get_position().grid_auto_flow)
    }

    #[inline]
    fn gap(&self) -> taffy::Size<taffy::LengthPercentage> {
        let position_styles = self.0.get_position();
        taffy::Size {
            width: convert::gap(&position_styles.column_gap),
            height: convert::gap(&position_styles.row_gap),
        }
    }

    #[inline]
    fn align_content(&self) -> Option<taffy::AlignContent> {
        convert::content_alignment(self.0.get_position().align_content, self.0.clone_display())
    }

    #[inline]
    fn justify_content(&self) -> Option<taffy::JustifyContent> {
        convert::justify_content(
            self.0.get_position().justify_content,
            stylo::FlexDirection::Row,
            self.0.clone_direction(),
            self.0.clone_display(),
        )
    }

    #[inline]
    fn align_items(&self) -> Option<taffy::AlignItems> {
        // Resolve normal per child after intrinsic image sizes are known.
        let value = self.0.get_position().align_items.0;
        if value.value() == stylo::AlignFlags::NORMAL {
            return None;
        }
        convert::item_alignment(value, false)
    }

    #[inline]
    fn justify_items(&self) -> Option<taffy::AlignItems> {
        let value = (self.0.get_position().justify_items.computed.0).0;
        if value.value() == stylo::AlignFlags::NORMAL {
            return None;
        }
        convert::item_alignment(value, self.0.clone_direction() == stylo::Direction::Rtl)
    }
}

// GridItemStyle impl
#[cfg(feature = "grid")]
impl<T: Deref<Target = ComputedValues>> taffy::GridItemStyle for TaffyStyloStyle<T> {
    fn projected_start(&self, inline: bool) -> taffy::Direction {
        let mode = self.0.writing_mode;
        let horizontal = inline != self.1.vertical();
        let reversed = if horizontal {
            if mode.is_vertical() {
                mode.is_vertical_rl()
            } else {
                !mode.is_bidi_ltr()
            }
        } else {
            mode.is_vertical() && !mode.is_inline_tb()
        } ^ (!inline && self.1 == Axes::VerticalRl);
        if reversed {
            taffy::Direction::Rtl
        } else {
            taffy::Direction::Ltr
        }
    }

    #[inline]
    fn grid_row(&self) -> taffy::Line<taffy::GridPlacement<Atom>> {
        let position_styles = self.0.get_position();
        taffy::Line {
            start: convert::grid_line(&position_styles.grid_row_start),
            end: convert::grid_line(&position_styles.grid_row_end),
        }
    }

    #[inline]
    fn grid_column(&self) -> taffy::Line<taffy::GridPlacement<Atom>> {
        let position_styles = self.0.get_position();
        taffy::Line {
            start: convert::grid_line(&position_styles.grid_column_start),
            end: convert::grid_line(&position_styles.grid_column_end),
        }
    }

    #[inline]
    fn align_self(&self) -> Option<taffy::AlignSelf> {
        if self.2
            && self.4.is_some()
            && self.0.get_position().align_self.0.value() == stylo::AlignFlags::NORMAL
        {
            return Some(taffy::AlignSelf::START);
        }
        convert::item_alignment(self.0.get_position().align_self.0, false)
    }

    #[inline]
    fn justify_self(&self) -> Option<taffy::AlignSelf> {
        if self.2
            && self.4.is_some()
            && self.0.get_position().justify_self.0.value() == stylo::AlignFlags::NORMAL
        {
            return Some(taffy::AlignSelf::START);
        }
        convert::item_alignment(
            self.0.get_position().justify_self.0,
            self.0.clone_direction() == stylo::Direction::Rtl,
        )
    }
}
