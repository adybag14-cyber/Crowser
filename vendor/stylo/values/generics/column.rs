/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Generic types for the column properties.
use crate::derives::*;

/// A generic type for `column-count` values.
#[derive(
    Animate,
    Clone,
    ComputeSquaredDistance,
    Copy,
    Debug,
    MallocSizeOf,
    Parse,
    PartialEq,
    SpecifiedValueInfo,
    ToAnimatedValue,
    ToAnimatedZero,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(u8)]
#[typed(todo_derive_fields)]
pub enum GenericColumnCount<PositiveInteger> {
    /// A positive integer.
    Integer(PositiveInteger),
    /// The keyword `auto`.
    #[animation(error)]
    Auto,
}

pub use self::GenericColumnCount as ColumnCount;
impl<I> ColumnCount<I> {
    /// Returns whether this value is `auto`.
    #[inline]
    pub fn is_auto(&self) -> bool {
        matches!(self, ColumnCount::Auto)
    }
}

/// Offset at a gap decoration endpoint.
#[derive(
    Animate,
    Clone,
    ComputeSquaredDistance,
    Debug,
    MallocSizeOf,
    Parse,
    PartialEq,
    SpecifiedValueInfo,
    ToAnimatedValue,
    ToAnimatedZero,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(u8)]
#[typed(todo_derive_fields)]
pub enum GenericRuleInset<L> {
    /// Join the perpendicular decoration at an intersection.
    #[animation(error)]
    OverlapJoin,
    /// Lengths are resolved against the corresponding gap size.
    LengthPercentage(L),
}

use crate::parser::{Parse, ParserContext};
use crate::values::animated::{Animate, Procedure, ToAnimatedZero};
use crate::values::distance::{ComputeSquaredDistance, SquaredDistance};
use cssparser::Parser;
use std::fmt::{self, Write};
use style_traits::{CssWriter, ParseError, StyleParseErrorKind, ToCss};

/// A finite repeat remains compact even if the author supplied a large count.
#[derive(
    Clone,
    Debug,
    MallocSizeOf,
    PartialEq,
    SpecifiedValueInfo,
    ToComputedValue,
    ToAnimatedValue,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(u8)]
#[typed(todo_derive_fields)]
pub enum RulePart<T> {
    /// A single, non-repeated value.
    Value(T),
    /// Auto or an explicit repetition count, followed by a nonempty pattern.
    #[css(function = "repeat")]
    Repeat(Option<i32>, Vec<T>),
}

/// Comma-separated gap decoration values for one axis.
#[derive(
    Clone,
    Debug,
    MallocSizeOf,
    PartialEq,
    SpecifiedValueInfo,
    ToComputedValue,
    ToAnimatedValue,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(C)]
#[typed(todo_derive_fields)]
pub struct RuleList<T>(pub Vec<RulePart<T>>);

impl<T> RuleList<T> {
    /// A single value that applies to every gap.
    pub fn one(value: T) -> Self {
        Self(vec![RulePart::Value(value)])
    }

    /// Split a composite declaration into parallel longhand sequences.
    pub fn map<U>(&self, mut f: impl FnMut(&T) -> U) -> RuleList<U> {
        RuleList(
            self.0
                .iter()
                .map(|part| match part {
                    RulePart::Value(v) => RulePart::Value(f(v)),
                    RulePart::Repeat(n, items) => {
                        RulePart::Repeat(*n, items.iter().map(&mut f).collect())
                    }
                })
                .collect(),
        )
    }

    /// Resolve the gap at a zero-based index without expanding repeat().
    pub fn at(&self, mut index: usize, total: usize) -> &T {
        let mut constant = 0usize;
        let mut auto = false;
        for part in &self.0 {
            match part {
                RulePart::Value(value) if self.0.len() == 1 => return value,
                RulePart::Value(_) => constant = constant.saturating_add(1),
                RulePart::Repeat(Some(n), items) => {
                    constant = constant.saturating_add(items.len().saturating_mul(*n as usize))
                }
                RulePart::Repeat(None, _) => auto = true,
            }
        }
        if !auto {
            index %= constant.max(1);
        }
        for part in &self.0 {
            match part {
                RulePart::Value(value) => {
                    if index == 0 {
                        return value;
                    }
                    index -= 1;
                }
                RulePart::Repeat(n, items) => {
                    let count = n.map_or_else(
                        || total.saturating_sub(constant),
                        |n| items.len().saturating_mul(n as usize),
                    );
                    if index < count {
                        return &items[index % items.len()];
                    }
                    index -= count;
                }
            }
        }
        // Empty grids can query a default style before their first layout.
        match &self.0[0] {
            RulePart::Value(v) => v,
            RulePart::Repeat(_, v) => &v[0],
        }
    }

    /// Zip two structurally compatible lists, preserving auto repeaters.
    pub fn paired<U, V>(
        &self,
        rhs: &RuleList<U>,
        mut pair: impl FnMut(&T, &U) -> Result<V, ()>,
    ) -> Result<RuleList<V>, ()> {
        if self.0.len() != rhs.0.len() {
            return Err(());
        }
        let mut result = Vec::with_capacity(self.0.len());
        for (a, b) in self.0.iter().zip(&rhs.0) {
            result.push(match (a, b) {
                (RulePart::Value(a), RulePart::Value(b)) => RulePart::Value(pair(a, b)?),
                (RulePart::Repeat(n, a), RulePart::Repeat(m, b))
                    if n == m && a.len() == b.len() =>
                {
                    RulePart::Repeat(
                        *n,
                        a.iter()
                            .zip(b)
                            .map(|(a, b)| pair(a, b))
                            .collect::<Result<Vec<_>, _>>()?,
                    )
                }
                _ => return Err(()),
            });
        }
        Ok(RuleList(result))
    }

    /// Test every distinct authored value, including values in repeaters.
    pub fn all(&self, mut f: impl FnMut(&T) -> bool) -> bool {
        self.0.iter().all(|part| match part {
            RulePart::Value(v) => f(v),
            RulePart::Repeat(_, items) => items.iter().all(&mut f),
        })
    }
}

impl<T: Parse> Parse for RuleList<T> {
    fn parse(context: &ParserContext, input: &mut Parser) -> Result<Self, ParseError> {
        let mut auto = false;
        let parts = input.parse_comma_separated(|i| {
            if i.try_parse(|i| i.expect_function_matching("repeat"))
                .is_err()
            {
                return T::parse(context, i).map(RulePart::Value);
            }
            i.parse_nested_block(|i| {
                let count = if i.try_parse(|i| i.expect_ident_matching("auto")).is_ok() {
                    if auto {
                        return Err(ParseError::custom(StyleParseErrorKind::UnspecifiedError));
                    }
                    auto = true;
                    None
                } else {
                    let n = crate::values::specified::Integer::parse_positive(context, i)?;
                    Some(
                        n.resolve()
                            .ok_or_else(|| {
                                ParseError::custom(StyleParseErrorKind::UnspecifiedError)
                            })?
                            .max(1),
                    )
                };
                i.expect_comma()?;
                let items = i.parse_comma_separated(|i| T::parse(context, i))?;
                Ok(RulePart::Repeat(count, items))
            })
        })?;
        Ok(Self(parts))
    }
}

impl<T: ToCss> ToCss for RuleList<T> {
    fn to_css<W: Write>(&self, dest: &mut CssWriter<W>) -> fmt::Result {
        for (index, part) in self.0.iter().enumerate() {
            if index != 0 {
                dest.write_str(", ")?;
            }
            match part {
                RulePart::Value(v) => v.to_css(dest)?,
                RulePart::Repeat(n, items) => {
                    dest.write_str("repeat(")?;
                    if let Some(n) = n {
                        write!(dest, "{}", n)?;
                    } else {
                        dest.write_str("auto")?;
                    }
                    for item in items {
                        dest.write_str(", ")?;
                        item.to_css(dest)?;
                    }
                    dest.write_char(')')?;
                }
            }
        }
        Ok(())
    }
}

// Integer repeaters expand for interpolation. Bound both their expansion
// and the least common multiple of the resulting lists before allocating.
const MAX_INTERPOLATED_RULES: usize = 65_536;

struct RuleSegments<'a, T> {
    leading: Vec<&'a T>,
    auto: Option<&'a [T]>,
    trailing: Vec<&'a T>,
}

impl<T> RuleList<T> {
    fn segments(&self) -> Result<RuleSegments<'_, T>, ()> {
        let mut result = RuleSegments {
            leading: vec![],
            auto: None,
            trailing: vec![],
        };
        let mut target = &mut result.leading;
        for part in &self.0 {
            match part {
                RulePart::Value(value) => target.push(value),
                RulePart::Repeat(Some(n), values) => {
                    let count = values.len().checked_mul(*n as usize).ok_or(())?;
                    if count > MAX_INTERPOLATED_RULES.saturating_sub(target.len()) {
                        return Err(());
                    }
                    target.extend(values.iter().cycle().take(count));
                },
                RulePart::Repeat(None, values) => {
                    result.auto = Some(values);
                    target = &mut result.trailing;
                },
            }
        }
        Ok(result)
    }

    // https://drafts.csswg.org/css-gaps-1/#animation
    fn interpolate<U>(
        &self,
        other: &Self,
        mut pair: impl FnMut(&T, &T) -> Result<U, ()>,
    ) -> Result<RuleList<U>, ()> {
        fn length(a: usize, b: usize) -> Result<usize, ()> {
            if a == 0 || b == 0 {
                return Err(());
            }
            (a / num_integer::gcd(a, b))
                .checked_mul(b)
                .filter(|n| *n <= MAX_INTERPOLATED_RULES)
                .ok_or(())
        }
        let a = self.segments()?;
        let b = other.segments()?;
        let mut result = Vec::new();
        match (a.auto, b.auto) {
            (None, None) => {
                let count = length(a.leading.len(), b.leading.len())?;
                for (x, y) in a
                    .leading
                    .iter()
                    .cycle()
                    .zip(b.leading.iter().cycle())
                    .take(count)
                {
                    result.push(RulePart::Value(pair(x, y)?));
                }
            },
            (Some(x), Some(y))
                if a.leading.len() == b.leading.len() && a.trailing.len() == b.trailing.len() =>
            {
                let count = length(x.len(), y.len())?;
                for (x, y) in a.leading.into_iter().zip(b.leading) {
                    result.push(RulePart::Value(pair(x, y)?));
                }
                let values = x
                    .iter()
                    .cycle()
                    .zip(y.iter().cycle())
                    .take(count)
                    .map(|(x, y)| pair(x, y))
                    .collect::<Result<_, _>>()?;
                result.push(RulePart::Repeat(None, values));
                for (x, y) in a.trailing.into_iter().zip(b.trailing) {
                    result.push(RulePart::Value(pair(x, y)?));
                }
            },
            _ => return Err(()),
        }
        Ok(RuleList(result))
    }
}

impl<T: Animate> Animate for RuleList<T> {
    fn animate(&self, other: &Self, procedure: Procedure) -> Result<Self, ()> {
        self.interpolate(other, |a, b| a.animate(b, procedure))
    }
}
impl<T: ToAnimatedZero> ToAnimatedZero for RuleList<T> {
    fn to_animated_zero(&self) -> Result<Self, ()> {
        self.paired(self, |a, _| a.to_animated_zero())
    }
}
impl<T: ComputeSquaredDistance> ComputeSquaredDistance for RuleList<T> {
    fn compute_squared_distance(&self, other: &Self) -> Result<SquaredDistance, ()> {
        let mut total = SquaredDistance::from_sqrt(0.);
        self.interpolate(other, |a, b| {
            total = total + a.compute_squared_distance(b)?;
            Ok(())
        })?;
        Ok(total)
    }
}
