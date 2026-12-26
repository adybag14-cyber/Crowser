//! Style types for Block layout
use crate::style::AlignContent;
use crate::{CoreStyle, Style};

/// The set of styles required for a Block layout container
pub trait BlockContainerStyle: CoreStyle {
    /// Defines which row in the grid the item should start and end at
    #[inline(always)]
    fn text_align(&self) -> TextAlign {
        Style::<Self::CustomIdent>::DEFAULT.text_align
    }

    /// How children of this block container are aligned in the block (cross) axis
    #[inline(always)]
    fn align_content(&self) -> Option<AlignContent> {
        Style::<Self::CustomIdent>::DEFAULT.align_content
    }
}

/// Self alignment resolved into the containing block's coordinate system.
#[derive(Clone, Copy, Debug)]
pub struct BlockAlignment {
    /// Fraction of free space before the margin box.
    pub fraction: f32,
    /// Start edge is the high coordinate in a reversed inline axis.
    pub reversed: bool,
    /// Explicitly stretch the automatic size.
    pub stretch: bool,
    /// Safe, unsafe, or automatic overflow alignment.
    pub safe: Option<bool>,
}

impl BlockAlignment {
    /// Distance from the low edge of the inset-modified containing block.
    /// With default or safe alignment a positioned box may overflow the inset rectangle
    /// up to the bounding rectangle of both containing blocks.
    pub fn offset(self, free: f32, low: f32, high: f32) -> f32 {
        let desired = free * self.fraction;
        if free >= 0.0 || self.safe == Some(false) {
            return desired;
        }
        let first = -low.max(0.0);
        let last = free + high.max(0.0);
        if last < first {
            if self.reversed {
                last
            } else {
                first
            }
        } else {
            desired.clamp(first, last)
        }
    }
}

/// The set of styles required for a Block layout item (child of a Block container)
pub trait BlockItemStyle: CoreStyle {
    /// Non-normal justify-self or align-self on this block.
    fn block_alignment(&self, _inline: bool, _rtl: bool) -> Option<BlockAlignment> {
        None
    }

    /// Whether the item is a table. Table children are handled specially in block layout.
    #[inline(always)]
    fn is_table(&self) -> bool {
        false
    }

    /// Whether the item is a floated
    #[cfg(feature = "float_layout")]
    #[inline(always)]
    fn float(&self) -> super::Float {
        super::Float::None
    }

    /// Whether the item is a floated
    #[cfg(feature = "float_layout")]
    #[inline(always)]
    fn clear(&self) -> super::Clear {
        super::Clear::None
    }
}

/// Used by block layout to implement the legacy behaviour of `<center>` and `<div align="left | right | center">`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum TextAlign {
    /// No special legacy text align behaviour.
    #[default]
    Auto,
    /// Corresponds to `-webkit-left` or `-moz-left` in browsers
    LegacyLeft,
    /// Corresponds to `-webkit-right` or `-moz-right` in browsers
    LegacyRight,
    /// Corresponds to `-webkit-center` or `-moz-center` in browsers
    LegacyCenter,
}

#[cfg(feature = "parse")]
crate::util::parse::impl_parse_for_keyword_enum!(TextAlign,
    "auto" => Auto,
    "-webkit-left" => LegacyLeft,
    "-webkit-right" => LegacyRight,
    "-webkit-center" => LegacyCenter,
);
