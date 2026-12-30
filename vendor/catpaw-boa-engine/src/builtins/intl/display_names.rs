//! ECMA-402 localized display names. ICU supplies language, region and script
//! names. Calendar, date field and currency labels come from CLDR.
use super::{
    list_format::ListFormat,
    locale::{canonicalize_locale_list, filter_locales, resolve_locale},
    options::IntlOptions,
    time_format::choice,
};
use crate::{
    Context, JsArgs, JsData, JsNativeError, JsObject, JsResult, JsString, JsValue,
    builtins::{
        BuiltInBuilder, BuiltInConstructor, BuiltInObject, IntrinsicObject,
        options::{get_option, get_options_object},
    },
    context::intrinsics::{Intrinsics, StandardConstructor, StandardConstructors},
    js_string,
    object::internal_methods::get_prototype_from_constructor,
    property::Attribute,
    realm::Realm,
    string::StaticJsStrings,
    symbol::JsSymbol,
};
use boa_gc::{Finalize, Trace};
use icu_experimental::displaynames::{
    DisplayNamesOptions, DisplayNamesPreferences, Fallback, LanguageDisplay, Style,
    multi::{LocaleDisplayNamesFormatter, RegionDisplayNames, ScriptDisplayNames},
};
use icu_locale::{
    Locale,
    subtags::{Region, Script},
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::{Rc, Weak},
};

#[rustfmt::skip]
#[path="labels.rs"]
mod labels;

const FIELD_NAMES: &[&str] = &[
    "era",
    "year",
    "quarter",
    "month",
    "weekOfYear",
    "weekday",
    "day",
    "dayPeriod",
    "hour",
    "minute",
    "second",
    "timeZoneName",
];

type Names = BTreeMap<String, String>;
type Cache = Vec<(usize, Weak<Names>)>;

/// Read just the requested locale and type. Reuse live blocks, without
/// retaining large dictionaries once the last formatter is collected.
fn data(locale: &Locale, index: usize) -> JsResult<Rc<Names>> {
    const DATA: &[u8] = include_bytes!("labels.bin");
    thread_local! {static CACHE:RefCell<Cache>=const{RefCell::new(Vec::new())};}
    let mut id = locale.id.to_string();
    let (offset, size) = loop {
        if let Ok(i) = labels::INDEX.binary_search_by_key(&id.as_str(), |&(name, _)| name) {
            break labels::INDEX[i].1[index];
        }
        if let Some(limit) = id.rfind('-') {
            id.truncate(limit);
        } else if id != "en" {
            id = String::from("en");
        } else {
            return Err(JsNativeError::typ()
                .with_message("Missing display name data")
                .into());
        }
    };
    if let Some(map) = CACHE.with(|cache| {
        cache
            .borrow()
            .iter()
            .find(|(key, _)| *key == offset)
            .and_then(|(_, item)| item.upgrade())
    }) {
        return Ok(map);
    }
    let block = DATA
        .get(offset..offset + size)
        .ok_or_else(|| JsNativeError::typ().with_message("Invalid display name data offset"))?;
    let stream = flate2::read::ZlibDecoder::new(block);
    let result: Names = serde_json::from_reader(stream)
        .map_err(|e| JsNativeError::typ().with_message(e.to_string()))?;
    let result = Rc::new(result);
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|(_, item)| item.strong_count() > 0);
        if cache.len() < 32 {
            cache.push((offset, Rc::downgrade(&result)));
        }
    });
    Ok(result)
}

#[derive(Debug)]
enum Fields {
    Language(Box<LocaleDisplayNamesFormatter>),
    Region(RegionDisplayNames),
    Script(ScriptDisplayNames),
    Labels(Rc<Names>),
}

#[derive(Debug, Trace, Finalize, JsData)]
// Contains ICU data and native strings only.
#[boa_gc(unsafe_empty_trace)]
pub(crate) struct DisplayNames {
    locale: Locale,
    style: &'static str,
    typ: &'static str,
    fallback: &'static str,
    language_display: &'static str,
    fields: Fields,
}

impl IntrinsicObject for DisplayNames {
    fn init(realm: &Realm) {
        BuiltInBuilder::from_standard_constructor::<Self>(realm)
            .static_method(Self::supported, js_string!("supportedLocalesOf"), 1)
            .method(Self::of, js_string!("of"), 1)
            .method(Self::resolved, js_string!("resolvedOptions"), 0)
            .property(
                JsSymbol::to_string_tag(),
                js_string!("Intl.DisplayNames"),
                Attribute::CONFIGURABLE,
            )
            .build();
    }
    fn get(intrinsics: &Intrinsics) -> JsObject {
        intrinsics.constructors().display_names().constructor()
    }
}
impl BuiltInObject for DisplayNames {
    const NAME: JsString = StaticJsStrings::DISPLAY_NAMES;
}
impl BuiltInConstructor for DisplayNames {
    const CONSTRUCTOR_ARGUMENTS: usize = 2;
    const PROTOTYPE_STORAGE_SLOTS: usize = 3;
    const CONSTRUCTOR_STORAGE_SLOTS: usize = 1;
    const STANDARD_CONSTRUCTOR: fn(&StandardConstructors) -> &StandardConstructor =
        StandardConstructors::display_names;
    fn constructor(target: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
        if target.is_undefined() {
            return Err(JsNativeError::typ()
                .with_message("Intl.DisplayNames requires new")
                .into());
        }
        let prototype = get_prototype_from_constructor(target, Self::STANDARD_CONSTRUCTOR, ctx)?;
        let requested = canonicalize_locale_list(args.get_or_undefined(0), ctx)?;
        let opts = get_options_object(args.get_or_undefined(1))?;
        let matcher = get_option(&opts, js_string!("localeMatcher"), ctx)?.unwrap_or_default();
        let locale = resolve_locale::<ListFormat>(
            requested,
            &mut IntlOptions {
                matcher,
                ..Default::default()
            },
            ctx.intl_provider(),
        )?;
        let style = choice(&opts, "style", &["long", "short", "narrow"], ctx)?.unwrap_or("long");
        let typ = choice(
            &opts,
            "type",
            &[
                "language",
                "region",
                "script",
                "currency",
                "calendar",
                "dateTimeField",
            ],
            ctx,
        )?
        .ok_or_else(|| JsNativeError::typ().with_message("Missing display name type"))?;
        let fallback = choice(&opts, "fallback", &["code", "none"], ctx)?.unwrap_or("code");
        let language_display =
            choice(&opts, "languageDisplay", &["dialect", "standard"], ctx)?.unwrap_or("dialect");
        let prefs = DisplayNamesPreferences::from(&locale);
        let mut options = DisplayNamesOptions::default();
        options.style = Some(match style {
            "narrow" => Style::Narrow,
            "short" => Style::Short,
            _ => Style::Long,
        });
        options.fallback = if fallback == "none" {
            Fallback::None
        } else {
            Fallback::Code
        };
        options.language_display = if language_display == "standard" {
            LanguageDisplay::Standard
        } else {
            LanguageDisplay::Dialect
        };
        let error = |e: icu_provider::DataError| JsNativeError::typ().with_message(e.to_string());
        let fields = match typ {
            "language" => Fields::Language(Box::new(
                LocaleDisplayNamesFormatter::try_new(prefs, options).map_err(error)?,
            )),
            "region" => Fields::Region(RegionDisplayNames::try_new(prefs, options).map_err(error)?),
            "script" => Fields::Script(ScriptDisplayNames::try_new(prefs, options).map_err(error)?),
            "calendar" => Fields::Labels(data(&locale, 1)?),
            "currency" => Fields::Labels(data(&locale, 2)?),
            _ => Fields::Labels(data(&locale, 0)?),
        };
        let object = Self {
            locale,
            style,
            typ,
            fallback,
            language_display,
            fields,
        };
        Ok(
            JsObject::from_proto_and_data_with_shared_shape(ctx.root_shape(), prototype, object)
                .into(),
        )
    }
}

fn invalid() -> crate::JsError {
    JsNativeError::range()
        .with_message("Invalid display name code")
        .into()
}

fn language(
    code: &str,
    fmt: &LocaleDisplayNamesFormatter,
    ctx: &mut Context,
) -> JsResult<(String, Option<String>)> {
    if !code.is_ascii() || code.contains('_') || code.split('-').any(|s| s.len() <= 1) {
        return Err(invalid());
    }
    let primary = code.split('-').next().ok_or_else(invalid)?;
    // The ICU Language subtag stores up to three letters. Retain longer
    // valid language codes for fallback while validating all other subtags.
    let extended = primary.len() > 3;
    let mut loc = if extended {
        if !(5..=8).contains(&primary.len()) || !primary.bytes().all(|c| c.is_ascii_alphabetic()) {
            return Err(invalid());
        }
        format!("und{}", &code[primary.len()..]).parse::<Locale>()
    } else {
        code.parse::<Locale>()
    }
    .map_err(|_| invalid())?;
    ctx.intl_provider()
        .locale_canonicalizer()?
        .canonicalize(&mut loc);
    if extended {
        let normalized = loc.id.to_string();
        let suffix = normalized
            .split_once('-')
            .map_or("", |(first, _)| &normalized[first.len()..]);
        return Ok((format!("{}{suffix}", primary.to_ascii_lowercase()), None));
    }
    let canonical = loc.id.to_string();
    let value = fmt.of(&loc).into_owned();
    let found = (value != canonical).then_some(value);
    Ok((canonical, found))
}

impl DisplayNames {
    fn supported(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
        let locales = canonicalize_locale_list(args.get_or_undefined(0), ctx)?;
        filter_locales::<ListFormat>(locales, args.get_or_undefined(1), ctx).map(JsValue::from)
    }
    fn of(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
        let object = this.as_object();
        let fmt = object
            .as_ref()
            .and_then(JsObject::downcast_ref::<Self>)
            .ok_or_else(|| JsNativeError::typ().with_message("Expected Intl.DisplayNames"))?;
        let mut code = args
            .get_or_undefined(0)
            .to_string(ctx)?
            .to_std_string_escaped();
        let found = match &fmt.fields {
            Fields::Language(native) => {
                let (name, value) = language(&code, native, ctx)?;
                code = name;
                value
            }
            Fields::Region(native) => {
                let region: Region = code.parse().map_err(|_| invalid())?;
                code = region.to_string();
                native.of(region).map(str::to_owned)
            }
            Fields::Script(native) => {
                let script: Script = code.parse().map_err(|_| invalid())?;
                code = script.to_string();
                native.of(script).map(str::to_owned)
            }
            Fields::Labels(names) => {
                match fmt.typ {
                    "calendar" => {
                        if !code.split('-').all(|s| {
                            (3..=8).contains(&s.len())
                                && s.bytes().all(|c| c.is_ascii_alphanumeric())
                        }) {
                            return Err(invalid());
                        }
                        code.make_ascii_lowercase();
                        if code == "islamicc" {
                            code = "islamic-civil".into();
                        }
                        if code == "ethiopic-amete-alem" {
                            code = "ethioaa".into();
                        }
                    }
                    "currency" => {
                        if code.len() != 3 || !code.bytes().all(|c| c.is_ascii_alphabetic()) {
                            return Err(invalid());
                        }
                        code.make_ascii_uppercase();
                    }
                    _ => {
                        if !FIELD_NAMES.contains(&code.as_str()) {
                            return Err(invalid());
                        }
                        if fmt.style != "long"
                            && let Some(label) = names.get(&format!("{code}-{}", fmt.style))
                        {
                            return Ok(JsString::from(label.as_str()).into());
                        }
                    }
                }
                names.get(&code).cloned()
            }
        };
        Ok(match found {
            Some(name) => JsString::from(name).into(),
            None if fmt.fallback == "code" => JsString::from(code).into(),
            None => JsValue::undefined(),
        })
    }
    fn resolved(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
        let object = this.as_object();
        let fmt = object
            .as_ref()
            .and_then(JsObject::downcast_ref::<Self>)
            .ok_or_else(|| JsNativeError::typ().with_message("Expected Intl.DisplayNames"))?;
        let out = JsObject::with_object_proto(ctx.intrinsics());
        out.create_data_property_or_throw(
            js_string!("locale"),
            JsString::from(fmt.locale.to_string()),
            ctx,
        )?;
        for (key, value) in [
            ("style", fmt.style),
            ("type", fmt.typ),
            ("fallback", fmt.fallback),
        ] {
            out.create_data_property_or_throw(JsString::from(key), JsString::from(value), ctx)?;
        }
        if fmt.typ == "language" {
            out.create_data_property_or_throw(
                js_string!("languageDisplay"),
                JsString::from(fmt.language_display),
                ctx,
            )?;
        }
        Ok(out.into())
    }
}
