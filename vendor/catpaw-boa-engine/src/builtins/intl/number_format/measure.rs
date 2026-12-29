//! Localized unit patterns using the same ICU data as duration formatting.
use super::{UnitDisplay, UnitFormatOptions};
use crate::{JsNativeError, JsResult};
use fixed_decimal::Decimal;
use icu_decimal::preferences::NumberingSystem;
use icu_experimental::{
    dimension::units::{
        categorized_formatter::{CategorizedFormatter, CategorizedUnitsFormatterPreferences},
        format::FormattedUnit,
        options::Width,
    },
    measure::category,
};
use icu_locale::Locale;

#[derive(Debug)]
pub(super) enum Measure {
    Duration(CategorizedFormatter<category::Duration>),
    Length(CategorizedFormatter<category::Length>),
    Volume(CategorizedFormatter<category::Volume>),
    Mass(CategorizedFormatter<category::Mass>),
}

impl Measure {
    pub(super) fn new(
        locale: &Locale,
        nu: NumberingSystem,
        options: &UnitFormatOptions,
    ) -> JsResult<Option<Box<Self>>> {
        let UnitFormatOptions::Unit { unit, display } = options else {
            return Ok(None);
        };
        let mut prefs = CategorizedUnitsFormatterPreferences::from(locale);
        prefs.numbering_system = Some(nu);
        let width = match display {
            UnitDisplay::Long => Width::Long,
            UnitDisplay::Short => Width::Short,
            UnitDisplay::Narrow => Width::Narrow,
        };
        let error = |e: icu_provider::DataError| JsNativeError::typ().with_message(e.to_string());
        let formatter = match unit.to_js_string().to_std_string_escaped().as_str() {
            "year" => Self::Duration(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Duration::year(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            "month" => Self::Duration(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Duration::month(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            "week" => Self::Duration(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Duration::week(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            "day" => Self::Duration(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Duration::day(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            "hour" => Self::Duration(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Duration::hour(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            "minute" => Self::Duration(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Duration::minute(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            "second" => Self::Duration(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Duration::second(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            "millisecond" => Self::Duration(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Duration::millisecond(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            "microsecond" => Self::Duration(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Duration::microsecond(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            "nanosecond" => Self::Duration(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Duration::nanosecond(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            "meter" => Self::Length(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Length::meter(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            "liter" => Self::Volume(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Volume::liter(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            "gram" => Self::Mass(
                CategorizedFormatter::try_new_outlier(prefs, category::Mass::gram(), width.into())
                    .map_err(error)?,
            ),
            "kilogram" => Self::Mass(
                CategorizedFormatter::try_new_outlier(
                    prefs,
                    category::Mass::kilogram(),
                    width.into(),
                )
                .map_err(error)?,
            ),
            _ => return Ok(None),
        };
        Ok(Some(Box::new(formatter)))
    }
    pub(super) fn format<'a>(&'a self, number: &'a Decimal) -> FormattedUnit<'a> {
        match self {
            Self::Duration(formatter) => formatter.format_fixed_decimal(number),
            Self::Length(formatter) => formatter.format_fixed_decimal(number),
            Self::Volume(formatter) => formatter.format_fixed_decimal(number),
            Self::Mass(formatter) => formatter.format_fixed_decimal(number),
        }
    }
}
