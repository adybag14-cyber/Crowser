//! ECMA-402 Locale information, selected from CLDR and the installed ICU data.
use super::LocaleRecord;
use super::{data, resolve_locale};
use crate::{
    Context, JsNativeError, JsObject, JsResult, JsString, JsValue,
    builtins::intl::{
        catalogue, collator::Collator, number_format::NumberFormat, options::IntlOptions,
    },
    js_string,
    object::builtins::JsArray,
};
use icu_collator::{CollatorPreferences, preferences::CollationType};
use icu_locale::{Locale, extensions::unicode::Value, extensions_unicode_key as key};
use std::str::FromStr;

const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

fn locale(this: &JsValue) -> JsResult<LocaleRecord> {
    let obj = this.as_object();
    let value = obj
        .as_ref()
        .and_then(JsObject::downcast_ref::<LocaleRecord>)
        .ok_or_else(|| JsNativeError::typ().with_message("Expected an Intl.Locale instance"))?;
    Ok(value.clone())
}

fn list<'a>(items: impl IntoIterator<Item = &'a str>, ctx: &mut Context) -> JsValue {
    JsArray::from_iter(
        items.into_iter().map(|s| JsValue::from(JsString::from(s))),
        ctx,
    )
    .into()
}

fn lookup<T: Copy>(table: &[(&str, T)], name: &str) -> Option<T> {
    table
        .binary_search_by_key(&name, |&(key, _)| key)
        .ok()
        .map(|i| table[i].1)
}

pub(super) fn maximize(loc: &mut LocaleRecord, ctx: &mut Context) -> JsResult<()> {
    if loc.extended.is_some() {
        return Ok(());
    }
    let expander = ctx.intl_provider().locale_expander()?;
    expander.maximize(&mut loc.id);
    // ICU deliberately preserves bare undetermined language. ECMA-402
    // applies the CLDR world default if no more specific match was found.
    if loc.id.language.as_str() == "und" {
        let default = Locale::from_str(data::DEFAULT).expect("CLDR default language");
        loc.id.language = default.id.language;
        loc.id.script = loc.id.script.or(default.id.script);
        loc.id.region = loc.id.region.or(default.id.region);
    }
    Ok(())
}

fn subdivision(value: Option<&Value>, ctx: &mut Context) -> JsResult<Option<String>> {
    let Some(sub) = value else { return Ok(None) };
    let tag = sub.to_string();
    if !tag.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return Ok(None);
    }
    let count = if tag.starts_with(|c: char| c.is_ascii_digit()) {
        3
    } else {
        2
    };
    if !(count + 1..=count + 4).contains(&tag.len()) {
        return Ok(None);
    }
    let mut loc = Locale::UNKNOWN;
    let Ok(region) = tag[..count].parse() else {
        return Ok(None);
    };
    loc.id.region = Some(region);
    ctx.intl_provider()
        .locale_canonicalizer()?
        .canonicalize(&mut loc);
    Ok(loc.id.region.map(|x| x.to_string()))
}

fn regions(loc: &LocaleRecord, ctx: &mut Context) -> JsResult<[String; 2]> {
    let keys = &loc.extensions.unicode.keywords;
    let alternative = subdivision(keys.get(&key!("rg")), ctx)?.unwrap_or_default();
    let region = if let Some(r) = loc.id.region {
        r.to_string()
    } else if let Some(r) = subdivision(keys.get(&key!("sd")), ctx)? {
        r
    } else {
        let mut likely = loc.clone();
        maximize(&mut likely, ctx)?;
        likely
            .id
            .region
            .map_or_else(|| "001".to_owned(), |r| r.to_string())
    };
    Ok([alternative, region])
}

pub(super) fn first_day_option(opts: &JsObject, ctx: &mut Context) -> JsResult<Option<Value>> {
    let input = opts.get(js_string!("firstDayOfWeek"), ctx)?;
    if input.is_undefined() {
        return Ok(None);
    }
    let day = input
        .to_string(ctx)?
        .to_std_string_escaped()
        .to_ascii_lowercase();
    let day = match day.as_bytes() {
        [b'0'] => "sun",
        [n @ b'1'..=b'7'] => DAYS[usize::from(*n - b'1')],
        _ => &day,
    };
    if !day.split('-').all(|part| {
        (3..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
    }) {
        return Err(JsNativeError::range()
            .with_message("Invalid first day of week")
            .into());
    }
    day.parse().map(Some).map_err(|_| {
        JsNativeError::range()
            .with_message("Invalid first day of week")
            .into()
    })
}

pub(super) fn first_day(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    let tag = locale(this)?;
    Ok(tag
        .extensions
        .unicode
        .keywords
        .get(&key!("fw"))
        .map(|value| JsString::from(value.to_string()).into())
        .unwrap_or_default())
}

pub(super) fn calendars(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let loc = locale(this)?;
    if let Some(value) = loc.extensions.unicode.keywords.get(&key!("ca")) {
        return Ok(list([value.to_string().as_str()], ctx));
    }
    let options = regions(&loc, ctx)?
        .iter()
        .find_map(|r| lookup(data::CALENDARS, r))
        .unwrap_or(&["gregory"]);
    Ok(list(options.iter().copied(), ctx))
}

pub(super) fn hours(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let loc = locale(this)?;
    if let Some(value) = loc.extensions.unicode.keywords.get(&key!("hc")) {
        return Ok(list([value.to_string().as_str()], ctx));
    }
    for r in regions(&loc, ctx)? {
        let language = format!("{}-{r}", loc.id.language);
        if let Some(hours) = lookup(data::HOURS, &language).or_else(|| lookup(data::HOURS, &r)) {
            return Ok(list(hours.iter().copied(), ctx));
        }
    }
    Ok(list(["h23"], ctx))
}

pub(super) fn collations(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let loc = locale(this)?;
    if let Some(value) = loc.extensions.unicode.keywords.get(&key!("co")) {
        return Ok(list([value.to_string().as_str()], ctx));
    }
    let mut supported = Vec::new();
    for &candidate in catalogue::COLLATIONS {
        let Ok(value) = candidate.parse::<Value>() else {
            continue;
        };
        let Ok(collation) = CollationType::try_from(&value) else {
            continue;
        };
        let mut prefs = CollatorPreferences::default();
        prefs.collation_type = Some(collation);
        let mut opts = IntlOptions {
            matcher: Default::default(),
            preferences: prefs,
        };
        resolve_locale::<Collator>([loc.tag.clone()], &mut opts, ctx.intl_provider())?;
        if opts.preferences.collation_type == Some(collation) {
            supported.push(candidate)
        }
    }
    Ok(list(supported, ctx))
}

pub(super) fn numbering(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let loc = locale(this)?;
    if let Some(value) = loc.extensions.unicode.keywords.get(&key!("nu")) {
        return Ok(list([value.to_string().as_str()], ctx));
    }
    if loc.extended.is_some() {
        return Ok(list(["latn"], ctx));
    }
    let mut name = loc.id.to_string();
    loop {
        if let Some(numbers) = lookup(data::NUMBERS, &name) {
            return Ok(list(numbers.iter().copied(), ctx));
        }
        let Some(offset) = name.rfind('-') else { break };
        name.truncate(offset);
    }
    let name = JsString::from(loc.id.to_string()).into();
    let nu = NumberFormat::new(&name, &JsValue::undefined(), ctx)?.resolved_numbering_system();
    Ok(list([nu.as_str()], ctx))
}

pub(super) fn zones(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let Some(region) = locale(this)?.id.region else {
        return Ok(JsValue::undefined());
    };
    let names = lookup(data::ZONES, region.as_str()).unwrap_or_default();
    Ok(list(names.iter().copied(), ctx))
}

pub(super) fn text(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let mut loc = locale(this)?;
    if loc.id.script.is_none() {
        maximize(&mut loc, ctx)?;
    }
    let direction = loc
        .id
        .script
        .and_then(|s| lookup(data::DIRECTIONS, s.as_str()))
        .map(|d| JsValue::from(JsString::from(d)))
        .unwrap_or_default();
    let result = JsObject::with_object_proto(ctx.intrinsics());
    result.create_data_property_or_throw(js_string!("direction"), direction, ctx)?;
    Ok(result.into())
}

pub(super) fn week(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let loc = locale(this)?;
    let [mut first, start, end] = regions(&loc, ctx)?
        .iter()
        .find_map(|r| lookup(data::WEEKS, r))
        .unwrap_or_else(|| lookup(data::WEEKS, "001").expect("CLDR week default"));
    if let Some(fw) = loc.extensions.unicode.keywords.get(&key!("fw")) {
        let name = fw.to_string();
        if let Some(pos) = DAYS.iter().position(|&x| x == name) {
            first = (pos + 1) as u8;
        }
    }
    let days = (1u8..=7).filter(|&d| {
        if start <= end {
            (start..=end).contains(&d)
        } else {
            d >= start || d <= end
        }
    });
    let weekend = JsArray::from_iter(days.map(JsValue::from), ctx);
    let result = JsObject::with_object_proto(ctx.intrinsics());
    result.create_data_property_or_throw(js_string!("firstDay"), first, ctx)?;
    result.create_data_property_or_throw(js_string!("weekend"), weekend, ctx)?;
    Ok(result.into())
}
