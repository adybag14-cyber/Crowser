//! Shared locale and decimal parts for relative time and durations.
use crate::{
    Context, JsArgs, JsNativeError, JsObject, JsResult, JsString, JsValue,
    builtins::options::{get_option, get_options_object},
    js_string,
    object::builtins::JsArray,
};
use icu_decimal::{DecimalFormatter, DecimalFormatterPreferences, preferences::NumberingSystem};
use icu_locale::Locale;
use writeable::{Part, PartsWrite, Writeable};

use super::{
    locale::{canonicalize_locale_list, filter_locales, resolve_locale},
    number_format::NumberFormat,
    options::{IntlOptions, coerce_options_to_object},
};

#[derive(Debug)]
pub(super) struct TimeLocale {
    pub(super) locale: Locale,
    pub(super) numbering: NumberingSystem,
}

pub(super) fn resolve(
    args: &[JsValue],
    coerce: bool,
    ctx: &mut Context,
) -> JsResult<(TimeLocale, JsObject)> {
    let requested = canonicalize_locale_list(args.get_or_undefined(0), ctx)?;
    let input = args.get_or_undefined(1);
    let options = if coerce {
        coerce_options_to_object(input, ctx)?
    } else {
        get_options_object(input)?
    };
    let mut prefs = DecimalFormatterPreferences::default();
    let matcher = get_option(&options, js_string!("localeMatcher"), ctx)?.unwrap_or_default();
    prefs.numbering_system = super::number_format::numbering_option(&options, ctx)?;
    let mut opts = IntlOptions {
        matcher,
        preferences: prefs,
    };
    let locale = resolve_locale::<NumberFormat>(requested, &mut opts, ctx.intl_provider())?;
    let numbering = if let Some(nu) = opts.preferences.numbering_system {
        nu
    } else {
        let name = JsString::from(locale.to_string()).into();
        NumberFormat::new(&name, &JsValue::undefined(), ctx)?.resolved_numbering_system()
    };
    Ok((TimeLocale { locale, numbering }, options))
}

impl TimeLocale {
    pub(super) fn decimal(&self) -> JsResult<DecimalFormatter> {
        let mut prefs = DecimalFormatterPreferences::from(&self.locale);
        prefs.numbering_system = Some(self.numbering);
        DecimalFormatter::try_new(prefs, Default::default())
            .map_err(|e| JsNativeError::typ().with_message(e.to_string()).into())
    }

    pub(super) fn options(&self, ctx: &mut Context) -> JsResult<JsObject> {
        let out = JsObject::with_object_proto(ctx.intrinsics());
        out.create_data_property_or_throw(
            js_string!("locale"),
            JsString::from(self.locale.to_string()),
            ctx,
        )?;
        out.create_data_property_or_throw(
            js_string!("numberingSystem"),
            JsString::from(self.numbering.as_str()),
            ctx,
        )?;
        Ok(out)
    }
}

pub(super) fn supported(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let locales = canonicalize_locale_list(args.get_or_undefined(0), ctx)?;
    filter_locales::<NumberFormat>(locales, args.get_or_undefined(1), ctx).map(JsValue::from)
}

pub(super) fn choice(
    obj: &JsObject,
    key: &str,
    choices: &'static [&'static str],
    ctx: &mut Context,
) -> JsResult<Option<&'static str>> {
    let value = obj.get(JsString::from(key), ctx)?;
    if value.is_undefined() {
        return Ok(None);
    }
    let text = value.to_string(ctx)?.to_std_string_escaped();
    choices
        .iter()
        .copied()
        .find(|s| *s == text)
        .map(Some)
        .ok_or_else(|| {
            JsNativeError::range()
                .with_message(format!("Invalid {key} option"))
                .into()
        })
}

#[derive(Default)]
pub(super) struct Parts {
    pub(super) items: Vec<(&'static str, String, Option<&'static str>)>,
    category: Option<&'static str>,
    unit: Option<&'static str>,
}

impl Parts {
    pub(super) fn push(&mut self, kind: &'static str, text: &str, unit: Option<&'static str>) {
        if text.is_empty() {
            return;
        }
        if let Some((last, buf, owner)) = self.items.last_mut()
            && *last == kind
            && *owner == unit
        {
            buf.push_str(text);
        } else {
            self.items.push((kind, text.to_owned(), unit));
        }
    }
    pub(super) fn write(
        &mut self,
        value: &impl Writeable,
        unit: Option<&'static str>,
    ) -> JsResult<()> {
        self.unit = unit;
        value
            .write_to_parts(self)
            .map_err(|_| JsNativeError::typ().with_message("Time formatting failed"))?;
        self.unit = None;
        Ok(())
    }
    pub(super) fn array(self, ctx: &mut Context) -> JsResult<JsValue> {
        let mut values = Vec::with_capacity(self.items.len());
        for (kind, value, unit) in self.items {
            let obj = JsObject::with_object_proto(ctx.intrinsics());
            obj.create_data_property_or_throw(js_string!("type"), JsString::from(kind), ctx)?;
            obj.create_data_property_or_throw(js_string!("value"), JsString::from(value), ctx)?;
            if let Some(unit) = unit {
                obj.create_data_property_or_throw(js_string!("unit"), JsString::from(unit), ctx)?;
            }
            values.push(JsValue::from(obj));
        }
        Ok(JsArray::from_iter(values, ctx).into())
    }
}

impl std::fmt::Write for Parts {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        if self.category.is_none() && self.unit.is_some() && !s.trim().is_empty() {
            // Localized measurement patterns can have a unit label and a
            // separator in the same literal. Both belong to that unit.
            let leading = s.len() - s.trim_start().len();
            let end = s.trim_end().len();
            self.push("literal", &s[..leading], self.unit);
            self.push("unit", &s[leading..end], self.unit);
            self.push("literal", &s[end..], self.unit);
        } else {
            self.push(self.category.unwrap_or("literal"), s, self.unit);
        }
        Ok(())
    }
}

impl PartsWrite for Parts {
    type SubPartsWrite = Self;

    fn with_part(
        &mut self,
        part: Part,
        mut f: impl FnMut(&mut Self) -> std::fmt::Result,
    ) -> std::fmt::Result {
        let previous = (self.category, self.unit);
        match part.category {
            "decimal" => self.category = Some(part.value),
            "unit" => self.unit = Some(part.value),
            _ => {}
        }
        let result = f(self);
        (self.category, self.unit) = previous;
        result
    }
}
