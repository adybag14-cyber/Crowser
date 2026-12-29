//! ECMA-402 relative time formatting using ICU's localized patterns and plural rules.
use boa_gc::{Finalize, Trace};
use fixed_decimal::{Decimal, FloatPrecision, Sign, SignedRoundingMode, UnsignedRoundingMode};
use icu_experimental::relativetime::{
    RelativeTimeFormatter, RelativeTimeFormatterOptions, RelativeTimeFormatterPreferences,
    options::Numeric,
};
use std::cell::RefCell;

use super::time_format::{self, Parts, TimeLocale};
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

#[derive(Debug, Trace, Finalize, JsData)]
// The cache and preferences contain only ICU data, with no JS references.
#[boa_gc(unsafe_empty_trace)]
pub(crate) struct RelativeTimeFormat {
    locale: TimeLocale,
    style: &'static str,
    numeric: &'static str,
    formatters: RefCell<Vec<(&'static str, RelativeTimeFormatter)>>,
}

impl IntrinsicObject for RelativeTimeFormat {
    fn init(realm: &Realm) {
        BuiltInBuilder::from_standard_constructor::<Self>(realm)
            .static_method(time_format::supported, js_string!("supportedLocalesOf"), 1)
            .property(
                JsSymbol::to_string_tag(),
                js_string!("Intl.RelativeTimeFormat"),
                Attribute::CONFIGURABLE,
            )
            .method(Self::format::<false>, js_string!("format"), 2)
            .method(Self::format::<true>, js_string!("formatToParts"), 2)
            .method(Self::resolved_options, js_string!("resolvedOptions"), 0)
            .build();
    }
    fn get(intrinsics: &Intrinsics) -> JsObject {
        intrinsics
            .constructors()
            .relative_time_format()
            .constructor()
    }
}

impl BuiltInObject for RelativeTimeFormat {
    const NAME: JsString = StaticJsStrings::RELATIVE_TIME_FORMAT;
}

impl BuiltInConstructor for RelativeTimeFormat {
    const CONSTRUCTOR_ARGUMENTS: usize = 0;
    const PROTOTYPE_STORAGE_SLOTS: usize = 4;
    const CONSTRUCTOR_STORAGE_SLOTS: usize = 1;
    const STANDARD_CONSTRUCTOR: fn(&StandardConstructors) -> &StandardConstructor =
        StandardConstructors::relative_time_format;
    fn constructor(target: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
        if target.is_undefined() {
            return Err(JsNativeError::typ()
                .with_message("Intl.RelativeTimeFormat requires new")
                .into());
        }
        let prototype = get_prototype_from_constructor(target, Self::STANDARD_CONSTRUCTOR, ctx)?;
        let (locale, opts) = time_format::resolve(args, true, ctx)?;
        let style = time_format::choice(&opts, "style", &["long", "short", "narrow"], ctx)?
            .unwrap_or("long");
        let numeric =
            time_format::choice(&opts, "numeric", &["always", "auto"], ctx)?.unwrap_or("always");
        let data = Self {
            locale,
            style,
            numeric,
            formatters: RefCell::default(),
        };
        Ok(
            JsObject::from_proto_and_data_with_shared_shape(ctx.root_shape(), prototype, data)
                .into(),
        )
    }
}

impl RelativeTimeFormat {
    fn formatter(&self, unit: &'static str) -> JsResult<RelativeTimeFormatter> {
        let mut prefs = RelativeTimeFormatterPreferences::from(&self.locale.locale);
        prefs.numbering_system = Some(self.locale.numbering);
        let mut options = RelativeTimeFormatterOptions::default();
        if self.numeric == "auto" {
            options.numeric = Numeric::Auto;
        }
        let build = match (self.style, unit) {
            ("long", "second") => RelativeTimeFormatter::try_new_long_second,
            ("long", "minute") => RelativeTimeFormatter::try_new_long_minute,
            ("long", "hour") => RelativeTimeFormatter::try_new_long_hour,
            ("long", "day") => RelativeTimeFormatter::try_new_long_day,
            ("long", "week") => RelativeTimeFormatter::try_new_long_week,
            ("long", "month") => RelativeTimeFormatter::try_new_long_month,
            ("long", "quarter") => RelativeTimeFormatter::try_new_long_quarter,
            ("long", "year") => RelativeTimeFormatter::try_new_long_year,
            ("short", "second") => RelativeTimeFormatter::try_new_short_second,
            ("short", "minute") => RelativeTimeFormatter::try_new_short_minute,
            ("short", "hour") => RelativeTimeFormatter::try_new_short_hour,
            ("short", "day") => RelativeTimeFormatter::try_new_short_day,
            ("short", "week") => RelativeTimeFormatter::try_new_short_week,
            ("short", "month") => RelativeTimeFormatter::try_new_short_month,
            ("short", "quarter") => RelativeTimeFormatter::try_new_short_quarter,
            ("short", "year") => RelativeTimeFormatter::try_new_short_year,
            ("narrow", "second") => RelativeTimeFormatter::try_new_narrow_second,
            ("narrow", "minute") => RelativeTimeFormatter::try_new_narrow_minute,
            ("narrow", "hour") => RelativeTimeFormatter::try_new_narrow_hour,
            ("narrow", "day") => RelativeTimeFormatter::try_new_narrow_day,
            ("narrow", "week") => RelativeTimeFormatter::try_new_narrow_week,
            ("narrow", "month") => RelativeTimeFormatter::try_new_narrow_month,
            ("narrow", "quarter") => RelativeTimeFormatter::try_new_narrow_quarter,
            ("narrow", "year") => RelativeTimeFormatter::try_new_narrow_year,
            _ => {
                return Err(JsNativeError::range()
                    .with_message("Unknown relative duration unit")
                    .into());
            }
        };
        build(prefs, options).map_err(|e| JsNativeError::typ().with_message(e.to_string()).into())
    }

    fn format<const PARTS: bool>(
        this: &JsValue,
        args: &[JsValue],
        ctx: &mut Context,
    ) -> JsResult<JsValue> {
        let object = this.as_object();
        let format = object
            .as_ref()
            .and_then(JsObject::downcast_ref::<Self>)
            .ok_or_else(|| {
                JsNativeError::typ().with_message("Expected an Intl.RelativeTimeFormat instance")
            })?;
        // Both conversions are observable, including when the number isn't finite.
        let number = args.get_or_undefined(0).to_number(ctx)?;
        let name = args
            .get_or_undefined(1)
            .to_string(ctx)?
            .to_std_string_escaped();
        if !number.is_finite() {
            return Err(JsNativeError::range()
                .with_message("Relative time must be finite")
                .into());
        }
        let unit = [
            "second", "minute", "hour", "day", "week", "month", "quarter", "year",
        ]
        .into_iter()
        .find(|u| *u == name.strip_suffix('s').unwrap_or(&name))
        .ok_or_else(|| JsNativeError::range().with_message("Invalid relative time unit"))?;
        let mut value = Decimal::try_from_f64(number, FloatPrecision::RoundTrip)
            .map_err(|_| JsNativeError::range().with_message("Invalid relative time number"))?;
        value.round_with_mode(
            -3,
            SignedRoundingMode::Unsigned(UnsignedRoundingMode::HalfExpand),
        );
        value.trim_end();
        if number.is_sign_negative() {
            value.set_sign(Sign::Negative);
        }
        let text = {
            let mut cache = format.formatters.borrow_mut();
            let formatter = if let Some(i) = cache.iter().position(|(key, _)| *key == unit) {
                &cache[i].1
            } else {
                let index = cache.len();
                cache.push((unit, format.formatter(unit)?));
                &cache[index].1
            };
            formatter.format(value.clone()).to_string()
        };
        if !PARTS {
            return Ok(JsString::from(text).into());
        }
        // ICU emits the whole expression. Resolve decimal parts separately
        // so grouping, decimal markers and fraction digits carry the unit.
        value.set_sign(Sign::None);
        let decimal = format.locale.decimal()?;
        let rendered = decimal.format(&value);
        let digits = rendered.to_string();
        let mut parts = Parts::default();
        if let Some((prefix, suffix)) = text.split_once(&digits) {
            parts.push("literal", prefix, None);
            parts.write(&rendered, Some(unit))?;
            parts.push("literal", suffix, None);
        } else {
            parts.push("literal", &text, None);
        }
        parts.array(ctx)
    }

    fn resolved_options(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
        let object = this.as_object();
        let f = object
            .as_ref()
            .and_then(JsObject::downcast_ref::<Self>)
            .ok_or_else(|| {
                JsNativeError::typ().with_message("Expected an Intl.RelativeTimeFormat instance")
            })?;
        let value = JsObject::with_object_proto(ctx.intrinsics());
        value.create_data_property_or_throw(
            js_string!("locale"),
            JsString::from(f.locale.locale.to_string()),
            ctx,
        )?;
        value.create_data_property_or_throw(js_string!("style"), JsString::from(f.style), ctx)?;
        value.create_data_property_or_throw(
            js_string!("numeric"),
            JsString::from(f.numeric),
            ctx,
        )?;
        value.create_data_property_or_throw(
            js_string!("numberingSystem"),
            JsString::from(f.locale.numbering.as_str()),
            ctx,
        )?;
        Ok(value.into())
    }
}
