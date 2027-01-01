/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use super::*;
use crate::properties::longhands::{
    timeline_trigger_activation_range_end as activation_end,
    timeline_trigger_activation_range_start as activation_start,
    timeline_trigger_active_range_end as active_end,
    timeline_trigger_active_range_start as active_start, timeline_trigger_name as name,
    timeline_trigger_source as source,
};
use crate::values::generics::animation::{ActiveRange, AnimationRangeEnd};
use crate::values::specified::animation::AnimationRangeValue;
use crate::values::specified::length::EqualsPercentage;
use specified::{
    ActiveRangeEnd, ActiveRangeStart, AnimationRangeStart, AnimationTimeline, LengthPercentage,
    TimelineName,
};

fn named_end(start: &AnimationRangeStart) -> Option<specified::AnimationRangeEnd> {
    let name = start.0.name;
    if name.is_none() || name.is_normal() {
        return None;
    }
    Some(AnimationRangeEnd(AnimationRangeValue::new(
        name,
        LengthPercentage::hundred_percent(),
    )))
}

// For both ranges a named start implies the end of the same range. Otherwise
// the omitted end is normal for activation and auto for the active interval.
fn parse_activation(
    context: &ParserContext,
    input: &mut Parser,
) -> Result<(AnimationRangeStart, specified::AnimationRangeEnd), ParseError> {
    let start = AnimationRangeStart::parse(context, input)?;
    let end = input
        .try_parse(|p| specified::AnimationRangeEnd::parse(context, p))
        .ok()
        .or_else(|| named_end(&start))
        .unwrap_or_else(activation_end::single_value::get_initial_specified_value);
    Ok((start, end))
}

fn parse_active(
    context: &ParserContext,
    input: &mut Parser,
) -> Result<(ActiveRangeStart, ActiveRangeEnd), ParseError> {
    let start = ActiveRangeStart::parse(context, input)?;
    let end = input
        .try_parse(|p| ActiveRangeEnd::parse(context, p))
        .unwrap_or_else(|_| {
            if let ActiveRange::Range(s) = &start {
                if let Some(end) = named_end(s) {
                    return ActiveRange::Range(end);
                }
            }
            ActiveRange::Auto
        });
    Ok((start, end))
}

fn write_activation<W: Write>(
    start: &AnimationRangeStart,
    end: &specified::AnimationRangeEnd,
    dest: &mut CssWriter<W>,
) -> fmt::Result {
    start.to_css(dest)?;
    let implicit = if start.0.name.is_none() || start.0.name.is_normal() {
        end.0.name.is_normal()
    } else {
        start.0.name == end.0.name && end.0.lp.equals_percentage(1.0)
    };
    if !implicit {
        dest.write_char(' ')?;
        end.to_css(dest)?;
    }
    Ok(())
}

fn write_active<W: Write>(
    start: &ActiveRangeStart,
    end: &ActiveRangeEnd,
    dest: &mut CssWriter<W>,
) -> fmt::Result {
    start.to_css(dest)?;
    let implicit = match start {
        ActiveRange::Range(s) if !s.0.name.is_none() && !s.0.name.is_normal() => {
            matches!(end, ActiveRange::Range(e) if s.0.name == e.0.name && e.0.lp.equals_percentage(1.0))
        }
        _ => matches!(end, ActiveRange::Auto),
    };
    if !implicit {
        dest.write_char(' ')?;
        end.to_css(dest)?;
    }
    Ok(())
}

macro_rules! range_shorthand {
    ($module:ident, $start:ident, $end:ident, $parse:ident, $write:ident) => {
        pub mod $module {
            use super::*;
            pub use crate::properties::generated::shorthands::$module::*;
            use crate::properties::longhands::{$end, $start};

            pub fn parse_value(
                context: &ParserContext,
                input: &mut Parser,
            ) -> Result<Longhands, ParseError> {
                let pairs = input.parse_comma_separated(|p| $parse(context, p))?;
                let (starts, ends): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
                Ok(expanded! {
                    $start: $start::SpecifiedValue(starts.into()),
                    $end: $end::SpecifiedValue(ends.into()),
                })
            }

            impl ToCss for LonghandsToSerialize<'_> {
                fn to_css<W: Write>(&self, dest: &mut CssWriter<W>) -> fmt::Result {
                    let (starts, ends) = (&self.$start.0, &self.$end.0);
                    if starts.len() != ends.len() {
                        return Ok(());
                    }
                    for (i, (s, e)) in starts.iter().zip(ends.iter()).enumerate() {
                        if i != 0 {
                            dest.write_str(", ")?;
                        }
                        $write(s, e, dest)?;
                    }
                    Ok(())
                }
            }
        }
    };
}
range_shorthand!(
    timeline_trigger_activation_range,
    timeline_trigger_activation_range_start,
    timeline_trigger_activation_range_end,
    parse_activation,
    write_activation
);
range_shorthand!(
    timeline_trigger_active_range,
    timeline_trigger_active_range_start,
    timeline_trigger_active_range_end,
    parse_active,
    write_active
);

pub mod timeline_trigger {
    use super::*;
    pub use crate::properties::generated::shorthands::timeline_trigger::*;

    pub fn parse_value(
        context: &ParserContext,
        input: &mut Parser,
    ) -> Result<Longhands, ParseError> {
        let mut names = Vec::new();
        let mut sources = Vec::new();
        let mut activation_starts = Vec::new();
        let mut activation_ends = Vec::new();
        let mut active_starts = Vec::new();
        let mut active_ends = Vec::new();
        input.parse_comma_separated(|p| {
            let name = p.try_parse(|p| TimelineName::parse(context, p)).ok();
            let source = p.try_parse(|p| AnimationTimeline::parse(context, p)).ok();
            let activation = p.try_parse(|p| parse_activation(context, p)).ok();
            let (active_start, active_end) = if p.try_parse(|p| p.expect_delim('/')).is_ok() {
                parse_active(context, p)?
            } else {
                if name.is_none() && source.is_none() && activation.is_none() {
                    return Err(ParseError::custom(StyleParseErrorKind::UnspecifiedError));
                }
                (ActiveRange::Auto, ActiveRange::Auto)
            };
            let (start, end) = activation.unwrap_or_else(|| {
                (
                    activation_start::single_value::get_initial_specified_value(),
                    activation_end::single_value::get_initial_specified_value(),
                )
            });
            names.push(name.unwrap_or_else(TimelineName::none));
            sources.push(source.unwrap_or_else(AnimationTimeline::auto));
            activation_starts.push(start);
            activation_ends.push(end);
            active_starts.push(active_start);
            active_ends.push(active_end);
            Ok(())
        })?;
        Ok(expanded! {
            timeline_trigger_name: name::SpecifiedValue(names.into()),
            timeline_trigger_source: source::SpecifiedValue(sources.into()),
            timeline_trigger_activation_range_start: activation_start::SpecifiedValue(activation_starts.into()),
            timeline_trigger_activation_range_end: activation_end::SpecifiedValue(activation_ends.into()),
            timeline_trigger_active_range_start: active_start::SpecifiedValue(active_starts.into()),
            timeline_trigger_active_range_end: active_end::SpecifiedValue(active_ends.into()),
        })
    }

    impl ToCss for LonghandsToSerialize<'_> {
        fn to_css<W: Write>(&self, dest: &mut CssWriter<W>) -> fmt::Result {
            let names = &self.timeline_trigger_name.0;
            let sources = &self.timeline_trigger_source.0;
            let starts = &self.timeline_trigger_activation_range_start.0;
            let ends = &self.timeline_trigger_activation_range_end.0;
            let active_starts = &self.timeline_trigger_active_range_start.0;
            let active_ends = &self.timeline_trigger_active_range_end.0;
            if [
                sources.len(),
                starts.len(),
                ends.len(),
                active_starts.len(),
                active_ends.len(),
            ]
            .iter()
            .any(|len| *len != names.len())
            {
                return Ok(());
            }
            for (i, (name, source, start, end, active_start, active_end)) in itertools::izip!(
                names.iter(),
                sources.iter(),
                starts.iter(),
                ends.iter(),
                active_starts.iter(),
                active_ends.iter()
            )
            .enumerate()
            {
                if i != 0 {
                    dest.write_str(", ")?;
                }
                // A timeline name (including none) would otherwise parse as
                // the trigger name. Retain the initial name in that case.
                let activation = !start.0.is_normal() || !end.0.is_normal();
                let include_name = !name.value.is_none()
                    || matches!(source, AnimationTimeline::Timeline(_))
                    || (source.is_auto() && !activation);
                if include_name {
                    name.to_css(dest)?;
                }
                if !source.is_auto() {
                    if include_name {
                        dest.write_char(' ')?;
                    }
                    source.to_css(dest)?;
                }
                if activation {
                    if include_name || !source.is_auto() {
                        dest.write_char(' ')?;
                    }
                    write_activation(start, end, dest)?;
                }
                if !matches!(active_start, ActiveRange::Auto)
                    || !matches!(active_end, ActiveRange::Auto)
                {
                    dest.write_str(" / ")?;
                    write_active(active_start, active_end, dest)?;
                }
            }
            Ok(())
        }
    }
}
