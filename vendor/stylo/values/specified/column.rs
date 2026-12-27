/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Specified types for the column properties.

use crate::values::generics::column::GenericColumnCount;
use crate::values::specified::PositiveInteger;

/// A specified type for `column-count` values.
pub type ColumnCount = GenericColumnCount<PositiveInteger>;

use crate::derives::*;

/// The offset of a gap decoration endpoint.
pub type RuleInset = crate::values::generics::column::GenericRuleInset<super::LengthPercentage>;

/// CSS gap decoration options.
#[allow(missing_docs)]
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    MallocSizeOf,
    Parse,
    PartialEq,
    SpecifiedValueInfo,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(u8)]
#[typed(todo_derive_fields)]
pub enum RuleBreak {
    Normal,
    None,
    Intersection,
}

/// CSS gap decoration options.
#[allow(missing_docs)]
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    MallocSizeOf,
    Parse,
    PartialEq,
    SpecifiedValueInfo,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(u8)]
#[typed(todo_derive_fields)]
pub enum RuleVisibilityItems {
    Normal,
    All,
    Around,
    Between,
}

/// CSS gap decoration options.
#[allow(missing_docs)]
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    MallocSizeOf,
    Parse,
    PartialEq,
    SpecifiedValueInfo,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(u8)]
#[typed(todo_derive_fields)]
pub enum RuleOverlap {
    RowOverColumn,
    ColumnOverRow,
}

/// Widths of successive decorations.
pub type RuleWidth = crate::values::generics::column::RuleList<super::BorderSideWidth>;
/// Styles of successive decorations.
pub type RuleStyle = crate::values::generics::column::RuleList<super::BorderStyle>;
/// Colors of successive decorations.
pub type RuleColor = crate::values::generics::column::RuleList<super::Color>;
