//! ECMA-402 duration options, input validation and ICU formatting.
use super::time_format::{self, Parts, TimeLocale, choice};
use crate::{
    Context, JsArgs, JsData, JsNativeError, JsResult, JsString, JsValue,
    builtins::{BuiltInBuilder, BuiltInConstructor, BuiltInObject, IntrinsicObject},
    context::intrinsics::{Intrinsics, StandardConstructor, StandardConstructors},
    js_string,
    object::{JsObject, internal_methods::get_prototype_from_constructor},
    property::Attribute,
    realm::Realm,
    string::StaticJsStrings,
    symbol::JsSymbol,
};
use boa_gc::{Finalize, Trace};
use icu_experimental::duration::{
    Duration, DurationFormatter, DurationFormatterPreferences, DurationSign,
    ValidatedDurationFormatterOptions,
    options::{
        BaseStyle, DayStyle, DurationFormatterOptions, FieldDisplay, FractionalDigits, HourStyle,
        MicroSecondStyle, MilliSecondStyle, MinuteStyle, MonthStyle, NanoSecondStyle, SecondStyle,
        WeekStyle, YearStyle,
    },
};

const UNITS: [&str; 10] = [
    "years",
    "months",
    "weeks",
    "days",
    "hours",
    "minutes",
    "seconds",
    "milliseconds",
    "microseconds",
    "nanoseconds",
];
const TEXT: &[&str] = &["long", "short", "narrow"];
const CLOCK: &[&str] = &["long", "short", "narrow", "numeric", "2-digit"];
const SUBSECOND: &[&str] = &["long", "short", "narrow", "numeric"];

#[derive(Debug, Trace, Finalize, JsData)]
// Contains only ICU data, native scalar fields and static text.
#[boa_gc(unsafe_empty_trace)]
pub(crate) struct DurationFormat {
    locale: TimeLocale,
    base: &'static str,
    styles: [&'static str; 10],
    displays: [FieldDisplay; 10],
    digits: Option<u8>,
    formatter: DurationFormatter,
    config: DurationFormatterOptions,
}

impl IntrinsicObject for DurationFormat {
    fn init(realm: &Realm) {
        BuiltInBuilder::from_standard_constructor::<Self>(realm)
            .static_method(time_format::supported, js_string!("supportedLocalesOf"), 1)
            .property(
                JsSymbol::to_string_tag(),
                js_string!("Intl.DurationFormat"),
                Attribute::CONFIGURABLE,
            )
            .method(Self::format::<false>, js_string!("format"), 1)
            .method(Self::format::<true>, js_string!("formatToParts"), 1)
            .method(Self::resolved_options, js_string!("resolvedOptions"), 0)
            .build();
    }

    fn get(intrinsics: &Intrinsics) -> JsObject {
        intrinsics.constructors().duration_format().constructor()
    }
}

impl BuiltInObject for DurationFormat {
    const NAME: JsString = StaticJsStrings::DURATION_FORMAT;
}

fn range(message: &'static str) -> crate::JsError {
    JsNativeError::range().with_message(message).into()
}

impl BuiltInConstructor for DurationFormat {
    const CONSTRUCTOR_ARGUMENTS: usize = 0;
    const PROTOTYPE_STORAGE_SLOTS: usize = 4;
    const CONSTRUCTOR_STORAGE_SLOTS: usize = 1;
    const STANDARD_CONSTRUCTOR: fn(&StandardConstructors) -> &StandardConstructor =
        StandardConstructors::duration_format;

    fn constructor(target: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
        if target.is_undefined() {
            return Err(JsNativeError::typ()
                .with_message("Intl.DurationFormat requires new")
                .into());
        }
        let prototype = get_prototype_from_constructor(target, Self::STANDARD_CONSTRUCTOR, ctx)?;
        let (locale, opts) = time_format::resolve(args, false, ctx)?;
        let base = choice(&opts, "style", &["long", "short", "narrow", "digital"], ctx)?
            .unwrap_or("short");
        let mut styles = ["short"; 10];
        let mut displays = [FieldDisplay::Auto; 10];
        let mut previous = "";
        for (i, &unit) in UNITS.iter().enumerate() {
            let available = match i {
                0..=3 => TEXT,
                4..=6 => CLOCK,
                _ => SUBSECOND,
            };
            let selected = choice(&opts, unit, available, ctx)?;
            let adjacent = matches!(previous, "numeric" | "2-digit");
            let (fallback, always) = if base == "digital" {
                (
                    if i < 4 { "short" } else { "numeric" },
                    (4..=6).contains(&i),
                )
            } else if adjacent {
                ("numeric", matches!(i, 5 | 6))
            } else {
                (base, false)
            };
            let style = selected.unwrap_or(fallback);
            let fractional = i >= 7 && style == "numeric";
            let display = choice(&opts, &format!("{unit}Display"), &["auto", "always"], ctx)?
                .map_or((selected.is_some() || always) && !fractional, |v| {
                    v == "always"
                });
            if fractional && display || adjacent && !matches!(style, "numeric" | "2-digit") {
                return Err(range("Inconsistent duration unit options"));
            }
            styles[i] = if matches!(i, 5 | 6) && adjacent {
                "2-digit"
            } else {
                style
            };
            displays[i] = if display {
                FieldDisplay::Always
            } else {
                FieldDisplay::Auto
            };
            if (4..=8).contains(&i) {
                previous = styles[i];
            }
        }
        let digits = opts.get(js_string!("fractionalDigits"), ctx)?;
        let digits = if digits.is_undefined() {
            None
        } else {
            let n = digits.to_number(ctx)?;
            if !(0.0..=9.0).contains(&n) {
                return Err(range("Invalid fractionalDigits"));
            }
            Some(n.floor() as u8)
        };
        let mut icu = DurationFormatterOptions::default();
        icu.base = match base {
            "long" => BaseStyle::Long,
            "digital" => BaseStyle::Digital,
            "narrow" => BaseStyle::Narrow,
            _ => BaseStyle::Short,
        };
        icu.year = Some(match styles[0] {
            "long" => YearStyle::Long,
            "narrow" => YearStyle::Narrow,
            _ => YearStyle::Short,
        });
        icu.year_visibility = Some(displays[0]);
        icu.month = Some(match styles[1] {
            "long" => MonthStyle::Long,
            "narrow" => MonthStyle::Narrow,
            _ => MonthStyle::Short,
        });
        icu.month_visibility = Some(displays[1]);
        icu.week = Some(match styles[2] {
            "long" => WeekStyle::Long,
            "narrow" => WeekStyle::Narrow,
            _ => WeekStyle::Short,
        });
        icu.week_visibility = Some(displays[2]);
        icu.day = Some(match styles[3] {
            "long" => DayStyle::Long,
            "narrow" => DayStyle::Narrow,
            _ => DayStyle::Short,
        });
        icu.day_visibility = Some(displays[3]);
        icu.hour = Some(match styles[4] {
            "long" => HourStyle::Long,
            "narrow" => HourStyle::Narrow,
            "numeric" => HourStyle::Numeric,
            "2-digit" => HourStyle::TwoDigit,
            _ => HourStyle::Short,
        });
        icu.hour_visibility = Some(displays[4]);
        icu.minute = Some(match styles[5] {
            "long" => MinuteStyle::Long,
            "narrow" => MinuteStyle::Narrow,
            "numeric" => MinuteStyle::Numeric,
            "2-digit" => MinuteStyle::TwoDigit,
            _ => MinuteStyle::Short,
        });
        icu.minute_visibility = Some(displays[5]);
        icu.second = Some(match styles[6] {
            "long" => SecondStyle::Long,
            "narrow" => SecondStyle::Narrow,
            "numeric" => SecondStyle::Numeric,
            "2-digit" => SecondStyle::TwoDigit,
            _ => SecondStyle::Short,
        });
        icu.second_visibility = Some(displays[6]);
        icu.millisecond = Some(match styles[7] {
            "long" => MilliSecondStyle::Long,
            "narrow" => MilliSecondStyle::Narrow,
            "numeric" => MilliSecondStyle::Numeric,
            _ => MilliSecondStyle::Short,
        });
        icu.millisecond_visibility = Some(displays[7]);
        icu.microsecond = Some(match styles[8] {
            "long" => MicroSecondStyle::Long,
            "narrow" => MicroSecondStyle::Narrow,
            "numeric" => MicroSecondStyle::Numeric,
            _ => MicroSecondStyle::Short,
        });
        icu.microsecond_visibility = Some(displays[8]);
        icu.nanosecond = Some(match styles[9] {
            "long" => NanoSecondStyle::Long,
            "narrow" => NanoSecondStyle::Narrow,
            "numeric" => NanoSecondStyle::Numeric,
            _ => NanoSecondStyle::Short,
        });
        icu.nanosecond_visibility = Some(displays[9]);
        if let Some(count) = digits {
            icu.fractional_digits = FractionalDigits::Fixed(count);
        }
        let validated = ValidatedDurationFormatterOptions::validate(icu)
            .map_err(|_| range("Invalid duration options"))?;
        let mut prefs = DurationFormatterPreferences::from(&locale.locale);
        prefs.numbering_system = Some(locale.numbering);
        let formatter = DurationFormatter::try_new(prefs, validated)
            .map_err(|e| JsNativeError::typ().with_message(e.to_string()))?;
        let data = Self {
            locale,
            base,
            styles,
            displays,
            digits,
            formatter,
            config: icu,
        };
        Ok(
            JsObject::from_proto_and_data_with_shared_shape(ctx.root_shape(), prototype, data)
                .into(),
        )
    }
}

impl DurationFormat {
    fn fields(input: &JsValue, ctx: &mut Context) -> JsResult<[i128; 10]> {
        #[cfg(feature = "temporal")]
        if input.is_string()
            || input
                .as_object()
                .is_some_and(|o| o.is::<crate::builtins::temporal::Duration>())
        {
            let d = crate::builtins::temporal::to_temporal_duration_record(input, ctx)?;
            return Ok([
                d.years().into(),
                d.months().into(),
                d.weeks().into(),
                d.days().into(),
                d.hours().into(),
                d.minutes().into(),
                d.seconds().into(),
                d.milliseconds().into(),
                d.microseconds().into(),
                d.nanoseconds().into(),
            ]);
        }
        #[cfg(not(feature = "temporal"))]
        if input.is_string() {
            return Err(range("Expected a duration record"));
        }
        let object = input
            .as_object()
            .ok_or_else(|| JsNativeError::typ().with_message("Expected a duration object"))?;
        let mut fields = [0_i128; 10];
        let mut present = false;
        // Property getters run in alphabetical order, independently of
        // the largest-to-smallest order used to display the fields.
        for i in [3, 4, 8, 7, 5, 1, 9, 6, 2, 0] {
            let value = object.get(JsString::from(UNITS[i]), ctx)?;
            if value.is_undefined() {
                continue;
            }
            present = true;
            let number = value.to_number(ctx)?;
            if !number.is_finite() || number.fract() != 0.0 {
                return Err(range("Duration fields must be integral"));
            }
            fields[i] = number as i128;
        }
        if !present {
            return Err(JsNativeError::typ()
                .with_message("Missing duration fields")
                .into());
        }
        Ok(fields)
    }

    fn duration(
        &self,
        input: &JsValue,
        ctx: &mut Context,
    ) -> JsResult<(Duration, Option<[u128; 10]>)> {
        let fields = Self::fields(input, ctx)?;
        let negative = fields.iter().any(|n| *n < 0);
        if negative && fields.iter().any(|n| *n > 0) {
            return Err(range("Mixed signs in duration"));
        }
        if fields[..3].iter().any(|n| n.unsigned_abs() >= 1u128 << 32) {
            return Err(range("Calendar duration outside range"));
        }
        const NANOS_LIMIT: u128 = (1_u128 << 53) * 1_000_000_000;
        let mut units = fields.map(i128::unsigned_abs);
        let multipliers = [
            86_400_000_000_000_u128,
            3_600_000_000_000,
            60_000_000_000,
            1_000_000_000,
            1_000_000,
            1000,
            1,
        ];
        let nanos = units[3..]
            .iter()
            .zip(multipliers)
            .fold(0u128, |sum, (value, m)| {
                sum.saturating_add(value.saturating_mul(m))
            });
        if nanos >= NANOS_LIMIT {
            return Err(range("Duration exceeds the seconds limit"));
        }
        // Carry only fractional subsecond units. This preserves wide
        // integer precision without rounding through floating-point seconds.
        for i in (7..10).rev() {
            if self.styles[i] == "numeric" {
                units[i - 1] += units[i] / 1000;
                units[i] %= 1000;
            }
        }
        let sign = if negative {
            DurationSign::Negative
        } else {
            DurationSign::Positive
        };
        if units.iter().any(|&n| n > u128::from(u64::MAX)) {
            return Ok((
                Duration {
                    sign,
                    ..Default::default()
                },
                Some(units),
            ));
        }
        Ok((
            Duration {
                sign,
                years: units[0] as u64,
                months: units[1] as u64,
                weeks: units[2] as u64,
                days: units[3] as u64,
                hours: units[4] as u64,
                minutes: units[5] as u64,
                seconds: units[6] as u64,
                milliseconds: units[7] as u64,
                microseconds: units[8] as u64,
                nanoseconds: units[9] as u64,
            },
            None,
        ))
    }

    fn format<const PARTS: bool>(
        this: &JsValue,
        args: &[JsValue],
        ctx: &mut Context,
    ) -> JsResult<JsValue> {
        let object = this.as_object();
        let f = object
            .as_ref()
            .and_then(JsObject::downcast_ref::<Self>)
            .ok_or_else(|| {
                JsNativeError::typ().with_message("Expected an Intl.DurationFormat instance")
            })?;
        let (duration, wide) = f.duration(args.get_or_undefined(0), ctx)?;
        let mut parts = if let Some(units) = wide {
            f.wide_parts(units, duration.sign, ctx)?
        } else {
            let mut parts = Parts::default();
            let adjusted;
            let formatter = if matches!(f.styles[6], "numeric" | "2-digit")
                && duration.seconds == 0
                && (duration.milliseconds != 0
                    || duration.microseconds != 0
                    || duration.nanoseconds != 0)
                && f.displays[6] == FieldDisplay::Auto
            {
                // The seconds field is present even if fractionalDigits will
                // later truncate the displayed fraction to zero.
                let mut options = f.config;
                options.second_visibility = Some(FieldDisplay::Always);
                let validated = ValidatedDurationFormatterOptions::validate(options)
                    .map_err(|_| range("Invalid duration options"))?;
                let mut prefs = DurationFormatterPreferences::from(&f.locale.locale);
                prefs.numbering_system = Some(f.locale.numbering);
                adjusted = DurationFormatter::try_new(prefs, validated)
                    .map_err(|e| JsNativeError::typ().with_message(e.to_string()))?;
                &adjusted
            } else {
                &f.formatter
            };
            parts.write(&formatter.format(&duration), None)?;
            parts
        };
        // Digital fields do not have grouping. Consecutive groups of digits
        // become one integer part when separators are suppressed.
        let mut merged = Parts::default();
        for (kind, text, unit) in parts.items.drain(..) {
            let numeric = match unit {
                Some("hour") => Some(4),
                Some("minute") => Some(5),
                Some("second") => Some(6),
                _ => None,
            };
            if kind == "group"
                && numeric.is_some_and(|i| matches!(f.styles[i], "numeric" | "2-digit"))
            {
                continue;
            }
            merged.push(kind, &text, unit);
        }
        if !PARTS {
            let text = merged
                .items
                .into_iter()
                .map(|(_, v, _)| v)
                .collect::<String>();
            return Ok(JsString::from(text).into());
        }
        merged.array(ctx)
    }

    /// Nanoseconds and microseconds can exceed u64 even when the total
    /// duration is valid. Use exact decimals and the same CLDR unit patterns.
    fn wide_parts(
        &self,
        units: [u128; 10],
        sign: DurationSign,
        ctx: &mut Context,
    ) -> JsResult<Parts> {
        use super::number_format::NumberFormat;
        use fixed_decimal::Decimal;
        use icu_list::{
            ListFormatter, ListFormatterPreferences,
            options::{ListFormatterOptions, ListLength},
        };
        let mut elements = Vec::new();
        let mut texts = Vec::new();
        let locale = JsValue::from(JsString::from(self.locale.locale.to_string()));
        let mut negative = sign == DurationSign::Negative;
        for (i, &unit) in UNITS.iter().enumerate() {
            if self.styles[i] == "numeric" {
                continue;
            }
            let mut fraction = String::new();
            for (j, part) in units.iter().enumerate().skip(i + 1) {
                if self.styles[j] != "numeric" {
                    break;
                }
                fraction.push_str(&format!("{part:03}"));
            }
            if units[i] == 0
                && fraction.bytes().all(|b| b == b'0')
                && self.displays[i] == FieldDisplay::Auto
            {
                continue;
            }
            let label = unit.trim_end_matches('s');
            let settings = JsObject::with_null_proto();
            settings.create_data_property_or_throw(js_string!("style"), js_string!("unit"), ctx)?;
            settings.create_data_property_or_throw(
                js_string!("unit"),
                JsString::from(label),
                ctx,
            )?;
            settings.create_data_property_or_throw(
                js_string!("unitDisplay"),
                JsString::from(self.styles[i]),
                ctx,
            )?;
            settings.create_data_property_or_throw(
                js_string!("numberingSystem"),
                JsString::from(self.locale.numbering.as_str()),
                ctx,
            )?;
            let mut text = units[i].to_string();
            if !fraction.is_empty() {
                let min = self.digits.unwrap_or(0);
                let max = self.digits.unwrap_or(9);
                settings.create_data_property_or_throw(
                    js_string!("minimumFractionDigits"),
                    min,
                    ctx,
                )?;
                settings.create_data_property_or_throw(
                    js_string!("maximumFractionDigits"),
                    max,
                    ctx,
                )?;
                fraction.truncate(usize::from(max));
                if !fraction.is_empty() {
                    text.push('.');
                    text.push_str(&fraction);
                }
            }
            if negative {
                text.insert(0, '-');
                negative = false;
            }
            let mut value =
                Decimal::try_from_str(&text).map_err(|_| range("Invalid decimal duration"))?;
            let formatter = NumberFormat::new(&locale, &settings.into(), ctx)?;
            let mut item = Parts::default();
            item.write(&formatter.format(&mut value), Some(label))?;
            texts.push(
                item.items
                    .iter()
                    .map(|(_, v, _)| v.as_str())
                    .collect::<String>(),
            );
            elements.push(item);
        }
        let length = match self.base {
            "long" => ListLength::Wide,
            "narrow" => ListLength::Narrow,
            _ => ListLength::Short,
        };
        let list = ListFormatter::try_new_unit(
            ListFormatterPreferences::from(&self.locale.locale),
            ListFormatterOptions::default().with_length(length),
        )
        .map_err(|e| JsNativeError::typ().with_message(e.to_string()))?;
        let joined = list.format(texts.iter().map(String::as_str)).to_string();
        let mut rest = joined.as_str();
        let mut out = Parts::default();
        for (text, part) in texts.iter().zip(elements) {
            let (before, after) = rest
                .split_once(text)
                .ok_or_else(|| range("Missing duration unit"))?;
            out.push("literal", before, None);
            out.items.extend(part.items);
            rest = after;
        }
        out.push("literal", rest, None);
        Ok(out)
    }

    fn resolved_options(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
        let object = this.as_object();
        let f = object
            .as_ref()
            .and_then(JsObject::downcast_ref::<Self>)
            .ok_or_else(|| {
                JsNativeError::typ().with_message("Expected an Intl.DurationFormat instance")
            })?;
        let value = f.locale.options(ctx)?;
        value.create_data_property_or_throw(js_string!("style"), JsString::from(f.base), ctx)?;
        for (i, &unit) in UNITS.iter().enumerate() {
            value.create_data_property_or_throw(
                JsString::from(unit),
                JsString::from(f.styles[i]),
                ctx,
            )?;
            let display = if f.displays[i] == FieldDisplay::Always {
                "always"
            } else {
                "auto"
            };
            value.create_data_property_or_throw(
                JsString::from(format!("{unit}Display")),
                JsString::from(display),
                ctx,
            )?;
        }
        if let Some(digits) = f.digits {
            value.create_data_property_or_throw(js_string!("fractionalDigits"), digits, ctx)?;
        }
        Ok(value.into())
    }
}
