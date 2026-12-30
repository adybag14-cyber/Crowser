//! Rendering of numeric parts, including values that cannot be represented
//! by fixed_decimal and localized patterns outside the plain decimal core.
use super::super::time_format::Parts;
use super::{Formatter, NumberFormat, UnitFormatOptions, js_string_to_fixed_decimal};
use crate::{
    Context, JsArgs, JsNativeError, JsObject, JsResult, JsString, JsValue, js_string,
    object::builtins::JsArray,
    value::{JsVariant, PreferredType},
};
use fixed_decimal::{Decimal, FloatPrecision};
use writeable::Writeable;

#[rustfmt::skip]
#[path="symbols.rs"]
mod symbols;

struct Pattern {
    decimal: &'static str,
    group: &'static str,
    percent: &'static str,
    minus: &'static str,
    plus: &'static str,
    nan: &'static str,
    infinity: &'static str,
    exponent: &'static str,
    approx: &'static str,
    range: &'static str,
    before: &'static str,
    space: &'static str,
}

type Item = (&'static str, String, Option<&'static str>);

fn digits(nu: &str) -> &'static str {
    symbols::DIGITS
        .binary_search_by_key(&nu, |&(key, _)| key)
        .map_or("0123456789", |i| symbols::DIGITS[i].1)
}

fn numeric(item: &Item) -> bool {
    matches!(
        item.0,
        "integer" | "group" | "decimal" | "fraction" | "infinity" | "nan"
    )
}

fn sign(item: &Item) -> bool {
    matches!(item.0, "plusSign" | "minusSign")
}

fn as_text(items: &[Item]) -> String {
    items.iter().map(|x| x.1.as_str()).collect()
}

fn mark(c: char) -> bool {
    matches!(
        c,
        '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2066}'..='\u{2069}'
    )
}

fn labeled(parts: &mut Parts, kind: &'static str, text: &str) {
    let start = text.len() - text.trim_start_matches(mark).len();
    let end = text.trim_end_matches(mark).len();
    if start >= end {
        parts.push("literal", text, None);
        return;
    }
    parts.push("literal", &text[..start], None);
    parts.push(kind, &text[start..end], None);
    parts.push("literal", &text[end..], None);
}

pub(super) enum Input {
    Finite(Decimal),
    NaN,
    Infinity(bool),
}

impl Input {
    pub(super) fn number(x: f64) -> JsResult<Self> {
        if x.is_nan() {
            return Ok(Self::NaN);
        }
        if x.is_infinite() {
            return Ok(Self::Infinity(x.is_sign_negative()));
        }
        Decimal::try_from_f64(x, FloatPrecision::RoundTrip)
            .map(Self::Finite)
            .map_err(|e| JsNativeError::range().with_message(e.to_string()).into())
    }
    pub(super) fn parse(value: &JsValue, ctx: &mut Context) -> JsResult<Self> {
        let primitive = value.to_primitive(ctx, PreferredType::Number)?;
        if let JsVariant::BigInt(n) = primitive.variant() {
            return Decimal::try_from_str(&n.to_string())
                .map(Self::Finite)
                .map_err(|e| JsNativeError::range().with_message(e.to_string()).into());
        }
        let number = primitive.to_number(ctx)?;
        if number.is_finite()
            && number != 0.0
            && let Some(text) = primitive.as_string()
            && let Some(exact) = js_string_to_fixed_decimal(&text)
        {
            // Preserve the original decimal spelling beyond f64 precision.
            return Ok(Self::Finite(exact));
        }
        Self::number(number)
    }
}

impl NumberFormat {
    fn pattern(&self) -> &'static Pattern {
        let mut locale = self.locale.id.to_string();
        let system = self.numbering_system.as_str();
        loop {
            for nu in [system, "latn"] {
                let key = format!("{locale}/{nu}");
                if let Ok(i) = symbols::LOCALES.binary_search_by_key(&key.as_str(), |&(id, _)| id) {
                    return &symbols::PATTERNS[symbols::LOCALES[i].1];
                }
            }
            if let Some(n) = locale.rfind('-') {
                locale.truncate(n)
            } else if locale != "en" {
                locale = String::from("en");
            } else {
                return &symbols::PATTERNS[0];
            }
        }
    }

    pub(super) fn base_formatter(&self) -> &Formatter {
        match &self.formatter {
            Formatter::Currency(_, base) => base,
            _ => &self.formatter,
        }
    }

    /// CompactDecimalFormatter exposes the formatted text. Recover the
    /// numeric runs using the locale's actual digits and separators.
    fn compact(&self, decimal: &Decimal, p: &Pattern) -> Parts {
        let text = self
            .base_formatter()
            .format(decimal)
            .write_to_string()
            .into_owned();
        let mut parts = Parts::default();
        let numbers = digits(self.numbering_system.as_str());
        let mut fraction = false;
        let mut chars = text.chars().peekable();
        let mut previous_digit = false;
        while let Some(c) = chars.next() {
            let digit = |c: char| numbers.contains(c) || c.is_ascii_digit();
            let between_digits = previous_digit && chars.peek().is_some_and(|&ch| digit(ch));
            previous_digit = digit(c);
            let mut buf = [0u8; 4];
            let item = &*c.encode_utf8(&mut buf);
            let kind = if previous_digit {
                if fraction { "fraction" } else { "integer" }
            } else if between_digits && item == p.decimal {
                fraction = true;
                "decimal"
            } else if between_digits && item == p.group {
                "group"
            } else if mark(c) || c.is_whitespace() {
                "literal"
            } else if item == p.minus.trim_matches(mark) {
                "minusSign"
            } else if item == p.plus.trim_matches(mark) {
                "plusSign"
            } else {
                "compact"
            };
            parts.push(kind, item, None);
        }
        parts
    }

    pub(super) fn render(&self, input: Input) -> JsResult<Parts> {
        let p = self.pattern();
        let (mut value, special) = match input {
            Input::Finite(mut decimal) => {
                if matches!(self.unit_options, UnitFormatOptions::Percent) {
                    decimal.multiply_pow10(2);
                }
                (decimal, None)
            }
            Input::NaN => (Decimal::from(0), Some(("nan", p.nan))),
            Input::Infinity(negative) => (
                Decimal::from(if negative { -1 } else { 1 }),
                Some(("infinity", p.infinity)),
            ),
        };
        let step = match self.base_formatter() {
            Formatter::Engineering(_) => 3,
            Formatter::Scientific(_) => 1,
            _ => 0,
        };
        let mut exponent = 0;
        if step != 0 && special.is_none() {
            exponent = value.nonzero_magnitude_start().div_euclid(step) * step;
            value.multiply_pow10(-exponent);
            value.trim_start();
            let mut trial = value.clone();
            self.digit_options.format_fixed_decimal(&mut trial);
            if trial.nonzero_magnitude_start() >= step {
                exponent += step;
                value.multiply_pow10(-step);
                value.trim_start();
            }
        }
        self.digit_options.format_fixed_decimal(&mut value);
        value.apply_sign_display(self.sign_display);
        let mut number = if matches!(self.base_formatter(), Formatter::Compact { .. }) {
            self.compact(&value, p)
        } else {
            let mut parts = Parts::default();
            let unit = matches!(self.base_formatter(), Formatter::Unit(_));
            parts.write(&self.base_formatter().format(&value), unit.then_some(""))?;
            for item in &mut parts.items {
                item.2 = None;
            }
            parts
        };
        if let Some((kind, label)) = special {
            replace_number(&mut number.items, vec![(kind, label.to_owned(), None)]);
        } else if step != 0 {
            number.push("exponentSeparator", p.exponent, None);
            if exponent < 0 {
                labeled(&mut number, "exponentMinusSign", p.minus);
            }
            let set = digits(self.numbering_system.as_str());
            let text: String = exponent
                .unsigned_abs()
                .to_string()
                .bytes()
                .map(|c| {
                    set.chars()
                        .nth(usize::from(c - b'0'))
                        .unwrap_or(char::from(c))
                })
                .collect();
            number.push("exponentInteger", &text, None);
        }
        if matches!(self.formatter, Formatter::Currency(..)) {
            // The currency formatter supplies the locale's affixes. Replace
            // only its numeric portion to preserve custom fraction digits,
            // grouping and notation chosen by the caller.
            let mut template = Parts::default();
            template.write(&self.formatter.format(&value), Some(""))?;
            let mut out = Parts::default();
            for (kind, text, _) in template.items {
                if kind == "unit" {
                    // Accounting parentheses are pattern literals. ICU
                    // can deliver them adjacent to the currency symbol.
                    let opening = text.starts_with('(');
                    let closing = text.ends_with(')');
                    if opening {
                        out.push("literal", "(", None);
                    }
                    let text = text.strip_prefix('(').unwrap_or(&text);
                    let text = text.strip_suffix(')').unwrap_or(text);
                    labeled(&mut out, "currency", text);
                    if closing {
                        out.push("literal", ")", None);
                    }
                } else {
                    out.push(kind, &text, None);
                }
            }
            let start = number.items.iter().position(numeric).unwrap_or(0);
            replace_number(&mut out.items, number.items.split_off(start));
            return Ok(out);
        }
        if matches!(self.unit_options, UnitFormatOptions::Percent) {
            if p.before == "prefix" {
                let i = number.items.iter().position(numeric).unwrap_or(0);
                let rest = number.items.split_off(i);
                labeled(&mut number, "percentSign", p.percent);
                number.push("literal", p.space, None);
                number.items.extend(rest);
            } else {
                number.push("literal", p.space, None);
                labeled(&mut number, "percentSign", p.percent);
            }
        }
        Ok(number)
    }

    pub(super) fn text(&self, input: Input) -> JsResult<JsValue> {
        // Keep the hot path for ordinary finite decimal values allocation-light.
        if matches!(self.formatter, Formatter::Standard(_))
            && matches!(self.unit_options, UnitFormatOptions::Decimal)
            && let Input::Finite(mut decimal) = input
        {
            return Ok(JsString::from(self.format(&mut decimal).write_to_string().as_ref()).into());
        }
        Ok(JsString::from(as_text(&self.render(input)?.items)).into())
    }

    pub(crate) fn localized_number(&self, value: f64) -> JsResult<JsValue> {
        self.text(Input::number(value)?)
    }
    pub(crate) fn localized_decimal(&self, value: Decimal) -> JsResult<JsValue> {
        self.text(Input::Finite(value))
    }

    pub(super) fn range<const PARTS: bool>(
        this: &JsValue,
        args: &[JsValue],
        ctx: &mut Context,
    ) -> JsResult<JsValue> {
        let obj = this
            .as_object()
            .and_then(|v| v.downcast::<Self>().ok())
            .ok_or_else(|| {
                JsNativeError::typ().with_message("Expected an Intl.NumberFormat instance")
            })?;
        let x = args.get_or_undefined(0);
        let y = args.get_or_undefined(1);
        if x.is_undefined() || y.is_undefined() {
            return Err(JsNativeError::typ()
                .with_message("Missing number range endpoint")
                .into());
        }
        let a = Input::parse(x, ctx)?;
        let b = Input::parse(y, ctx)?;
        if matches!(a, Input::NaN) || matches!(b, Input::NaN) {
            return Err(JsNativeError::range()
                .with_message("NaN range endpoint")
                .into());
        }
        let items = {
            let object = obj.borrow();
            let f = object.data();
            let left = f.render(a)?.items;
            let right = f.render(b)?.items;
            range_items(left, right, f.pattern())
        };
        if !PARTS {
            return Ok(JsString::from(as_text(&items)).into());
        }
        let mut array = Vec::with_capacity(items.len());
        for (kind, text, owner) in items {
            let o = JsObject::with_object_proto(ctx.intrinsics());
            o.create_data_property_or_throw(js_string!("type"), JsString::from(kind), ctx)?;
            o.create_data_property_or_throw(js_string!("value"), JsString::from(text), ctx)?;
            o.create_data_property_or_throw(
                js_string!("source"),
                JsString::from(owner.unwrap_or("shared")),
                ctx,
            )?;
            array.push(JsValue::from(o));
        }
        Ok(JsArray::from_iter(array, ctx).into())
    }
}

fn replace_number(items: &mut Vec<Item>, replacement: Vec<Item>) {
    if let Some(start) = items.iter().position(numeric) {
        let end = items.iter().rposition(numeric).expect("numeric run");
        items.splice(start..=end, replacement);
    }
}

fn range_items(mut start: Vec<Item>, mut end: Vec<Item>, pattern: &Pattern) -> Vec<Item> {
    if start == end {
        let (before, after) = pattern.approx.split_once("{0}").unwrap_or(("~", ""));
        if !before.is_empty() {
            start.insert(0, ("approximatelySign", before.into(), None));
        }
        if !after.is_empty() {
            start.push(("approximatelySign", after.into(), None));
        }
        return start;
    }
    let mut prefix = Vec::new();
    let mut suffix = Vec::new();
    // Collapse identical trailing units and shared sign/currency prefixes.
    while start.last() == end.last()
        && start
            .last()
            .is_some_and(|x| matches!(x.0, "unit" | "currency" | "literal"))
    {
        suffix.push(start.pop().expect("shared suffix"));
        end.pop();
    }
    suffix.reverse();
    if start.first() == end.first() && start.first().is_some_and(sign) {
        while start.first() == end.first()
            && start
                .first()
                .is_some_and(|x| sign(x) || matches!(x.0, "currency" | "literal"))
        {
            prefix.push(start.remove(0));
            end.remove(0);
        }
    }
    let separator = pattern
        .range
        .strip_prefix("{0}")
        .and_then(|v| v.strip_suffix("{1}"))
        .unwrap_or("–");
    let space = end.first().is_some_and(|x| !numeric(x))
        || start.last().is_some_and(|x| x.0 == "percentSign");
    let separator = if space && separator.trim() == separator {
        format!(" {separator} ")
    } else {
        separator.to_owned()
    };
    for item in &mut start {
        item.2 = Some("startRange");
    }
    for item in &mut end {
        item.2 = Some("endRange");
    }
    prefix.extend(start);
    prefix.push(("literal", separator, None));
    prefix.extend(end);
    prefix.extend(suffix);
    prefix
}
