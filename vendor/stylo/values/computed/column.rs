/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Computed types for the column properties.

use crate::values::computed::PositiveInteger;
use crate::values::generics::column::GenericColumnCount;

/// A computed type for `column-count` values.
pub type ColumnCount = GenericColumnCount<PositiveInteger>;

pub use crate::values::specified::column::{RuleBreak, RuleOverlap, RuleVisibilityItems};

/// The computed offset of a gap decoration endpoint.
pub type RuleInset = crate::values::generics::column::GenericRuleInset<super::LengthPercentage>;

/// Widths of successive decorations.
pub type RuleWidth = crate::values::generics::column::RuleList<super::BorderSideWidth>;
/// Styles of successive decorations.
pub type RuleStyle = crate::values::generics::column::RuleList<super::BorderStyle>;
/// Colors of successive decorations.
pub type RuleColor = crate::values::generics::column::RuleList<super::Color>;
