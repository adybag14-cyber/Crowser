//! Currency rendering with locale-specific CLDR patterns.
use super::{CurrencyDisplay, CurrencySign};
use crate::{JsNativeError, JsResult};
use fixed_decimal::Decimal;
use icu_decimal::{DecimalFormatter, preferences::NumberingSystem};
use icu_experimental::dimension::currency::{
    CurrencyType,
    formatter::{CurrencyFormatter, CurrencyFormatterPreferences},
    options::CurrencyUsage,
};
use icu_locale::Locale;
use writeable::Writeable;

pub(crate) type Money = CurrencyFormatter<DecimalFormatter>;

pub(super) fn new(
    locale: &Locale,
    numbering: NumberingSystem,
    code: &str,
    sign: CurrencySign,
    display: CurrencyDisplay,
) -> JsResult<Money> {
    let mut prefs = CurrencyFormatterPreferences::from(locale);
    prefs.numbering_system = Some(numbering);
    let code = CurrencyType::try_from_str(code)
        .map_err(|_| JsNativeError::range().with_message("Invalid currency code"))?;
    let options = match sign {
        CurrencySign::Standard => CurrencyUsage::Standard,
        CurrencySign::Accounting => CurrencyUsage::Accounting,
    }
    .into();
    match display {
        CurrencyDisplay::Code => Money::try_new_code(prefs, code, options),
        CurrencyDisplay::Symbol => Money::try_new_symbol(prefs, code, options),
        CurrencyDisplay::NarrowSymbol => Money::try_new_symbol_narrow(prefs, code, options),
        CurrencyDisplay::Name => Money::try_new_name(prefs, code),
    }
    .map_err(|e| JsNativeError::typ().with_message(e.to_string()).into())
}

pub(crate) struct Rendered<'a>(pub(super) &'a Money, pub(super) &'a Decimal);
impl Writeable for Rendered<'_> {
    fn write_to_parts<W: writeable::PartsWrite + ?Sized>(&self, sink: &mut W) -> std::fmt::Result {
        self.0.format_fixed_decimal(self.1).write_to_parts(sink)
    }
}
