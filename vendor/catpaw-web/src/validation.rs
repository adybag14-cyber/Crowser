//! Live form control constraints, shared by form submission and the IDL.
use crate::{Web, element, events, forms, generated as web, node, page::Cx};
use catpaw_dom::{Dom, NodeId};
use catpaw_js::{EventTargetRef, Fallible};
use regex::Regex;
use std::sync::LazyLock;
use time::{Date, Month, Weekday};

const MISSING: u32 = 1;
const TYPE: u32 = 2;
const PATTERN: u32 = 4;
const UNDERFLOW: u32 = 32;
const OVERFLOW: u32 = 64;
const STEP: u32 = 128;
const CUSTOM: u32 = 512;

fn digits(s: &str, n: usize) -> Option<u8> {
    if s.len() != n || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn month(s: &str) -> Option<(i32, Month)> {
    let (year, month) = s.split_once('-')?;
    Some((parse_year(year)?, Month::try_from(digits(month, 2)?).ok()?))
}

fn parse_year(year: &str) -> Option<i32> {
    if year.len() < 4 || !year.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    year.parse().ok().filter(|&y| y > 0)
}

fn parse_time(s: &str) -> Option<f64> {
    let (hour, rest) = s.split_once(':')?;
    let (minute, rest) = rest.split_once(':').unwrap_or((rest, "00"));
    let (second, sub) = match rest.split_once('.') {
        None => (rest, 0),
        Some((second, frac)) => {
            if frac.is_empty() || frac.len() > 3 || !frac.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            (
                second,
                frac.parse::<u32>().ok()? * 10u32.pow(3 - frac.len() as u32),
            )
        }
    };
    let (h, m, s) = (digits(hour, 2)?, digits(minute, 2)?, digits(second, 2)?);
    if h > 23 || m > 59 || s > 59 {
        return None;
    }
    Some(f64::from(
        ((u32::from(h) * 60 + u32::from(m)) * 60 + u32::from(s)) * 1000 + sub,
    ))
}

fn float(value: &str) -> Option<f64> {
    if value.starts_with('+')
        || value.ends_with('.')
        || value.contains(".e")
        || value.contains(".E")
    {
        return None;
    }
    value.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn numeric(kind: &str, s: &str) -> Option<f64> {
    match kind {
        "number" | "range" => float(s),
        "date" => {
            let (prefix, day) = s.rsplit_once('-')?;
            let (year, month) = month(prefix)?;
            Some(
                Date::from_calendar_date(year, month, digits(day, 2)?)
                    .ok()?
                    .midnight()
                    .assume_utc()
                    .unix_timestamp() as f64
                    * 1000.,
            )
        }
        "week" => {
            let (year, week) = s.split_once("-W")?;
            Some(
                Date::from_iso_week_date(parse_year(year)?, digits(week, 2)?, Weekday::Monday)
                    .ok()?
                    .midnight()
                    .assume_utc()
                    .unix_timestamp() as f64
                    * 1000.,
            )
        }
        "month" => {
            let (y, m) = month(s)?;
            Some((f64::from(y) - 1970.) * 12. + f64::from(m as u8) - 1.)
        }
        "time" => parse_time(s),
        "datetime-local" => {
            let (date, time) = s.split_once(['T', ' '])?;
            Some(numeric("date", date)? + parse_time(time)?)
        }
        _ => None,
    }
}

fn step_size(dom: &Dom, id: NodeId, kind: &str) -> Option<f64> {
    let attr = dom.attr(id, "step").unwrap_or_default();
    if attr.eq_ignore_ascii_case("any") {
        return None;
    }
    let (unit, default) = match kind {
        "date" => (86_400_000., 1.),
        "week" => (604_800_000., 1.),
        "datetime-local" | "time" => (1000., 60.),
        _ => (1., 1.),
    };
    Some(unit * float(attr).filter(|v| *v > 0.).unwrap_or(default))
}

/// Compute the remainder in decimal units if they fit. Relative epsilon
/// tests alone lose fractions of a step once the quotient exceeds 2^52.
fn snap_to_step(value: f64, base: f64, step: f64) -> f64 {
    // Work in decimal step units when they fit. Multiplying the nearest
    // integer by 0.1 in binary can otherwise turn 0.6 into 0.6000000000000001.
    let places = |number: f64| {
        number
            .to_string()
            .split_once('.')
            .map_or(0, |(_, digits)| digits.len())
    };
    let digits = places(base).max(places(step));
    let count = ((value - base) / step + 0.5).floor();
    let scale = 10f64.powi(digits.min(15) as i32);
    if digits <= 15 && (value.abs() + base.abs() + step) * scale < 4_503_599_627_370_496. {
        ((base * scale).round() + count * (step * scale).round()) / scale
    } else {
        base + count * step
    }
}

fn ascii_email(value: &str) -> String {
    let Some((local, host)) = value.rsplit_once('@') else {
        return value.to_owned();
    };
    if !host.is_ascii()
        && !host.contains(['%', '/', '\\', '@', ':'])
        && let Ok(url::Host::Domain(name)) = url::Host::parse(host)
    {
        return format!("{local}@{name}");
    }
    value.to_owned()
}

fn mismatched(value: f64, base: f64, step: f64) -> bool {
    fn parts(value: f64) -> Option<(i128, u32)> {
        let rendered = value.to_string();
        let (whole, decimals) = rendered.split_once('.').unwrap_or((&rendered, ""));
        Some((
            format!("{whole}{decimals}").parse().ok()?,
            decimals.len() as u32,
        ))
    }
    let exact = || -> Option<bool> {
        let (x, y, s) = (parts(value)?, parts(base)?, parts(step)?);
        let digits = x.1.max(y.1).max(s.1);
        let units = |(v, p): (i128, u32)| v.checked_mul(10i128.checked_pow(digits - p)?);
        Some(units(x)?.checked_sub(units(y)?)?.checked_rem(units(s)?)? != 0)
    };
    exact().unwrap_or_else(|| {
        let v = (value - base) / step;
        (v - v.round()).abs() > 1e-8
    })
}

pub(crate) fn sanitize(dom: &Dom, id: NodeId, kind: &str, value: String) -> String {
    match kind {
        "text" | "search" | "tel" | "password" => value.replace(['\r', '\n'], ""),
        "email" | "url" => {
            let clean = value.replace(['\r', '\n'], "");
            if kind == "email" && dom.attr(id, "multiple").is_some() {
                return clean
                    .split(',')
                    .map(|value| ascii_email(value.trim_ascii()))
                    .collect::<Vec<_>>()
                    .join(",");
            }
            if kind == "email" {
                ascii_email(clean.trim_ascii())
            } else {
                clean.trim_ascii().to_string()
            }
        }
        "number" | "date" | "month" | "week" | "time" | "datetime-local" => {
            if numeric(kind, &value).is_none() {
                return String::new();
            }
            if kind == "datetime-local" {
                let mut v = value.replace(' ', "T");
                if v.contains('.') {
                    v.truncate(v.trim_end_matches('0').trim_end_matches('.').len());
                }
                if v.matches(':').count() == 2 && v.ends_with(":00") {
                    v.truncate(v.len() - 3);
                }
                return v;
            }
            value
        }
        "range" => {
            let low = dom.attr(id, "min").and_then(float).unwrap_or(0.);
            let high = dom.attr(id, "max").and_then(float).unwrap_or(100.).max(low);
            let mut v = float(&value)
                .unwrap_or(low / 2. + high / 2.)
                .clamp(low, high);
            if let Some(step) = step_size(dom, id, kind) {
                let base = dom
                    .attr(id, "min")
                    .and_then(float)
                    .or_else(|| dom.attr(id, "value").and_then(float))
                    .unwrap_or(0.);
                let snapped = snap_to_step(v, base, step);
                let snapped = if snapped > high {
                    snapped - step
                } else if snapped < low {
                    snapped + step
                } else {
                    snapped
                };
                if (low..=high).contains(&snapped) {
                    v = snapped;
                }
            }
            v.to_string()
        }
        "color" => {
            if value.len() == 7
                && value.starts_with('#')
                && value.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
            {
                value.to_ascii_lowercase()
            } else {
                "#000000".into()
            }
        }
        _ => value,
    }
}

fn radio_missing(cx: &Cx<'_>, id: NodeId) -> bool {
    let d = cx.dom();
    let name = d.attr(id, "name").unwrap_or_default();
    let form = forms::form_owner(&d, id);
    if name.is_empty() {
        return d.attr(id, "required").is_some() && !element::is_checked(cx, id);
    }
    let mut required = false;
    for el in d.traverse(d.root_of(id)) {
        if d.is_html_element(el, "input")
            && d.attr(el, "type")
                .is_some_and(|s| s.eq_ignore_ascii_case("radio"))
            && d.attr(el, "name") == Some(name)
            && forms::form_owner(&d, el) == form
        {
            if element::is_checked(cx, el) {
                return false;
            }
            required |= d.attr(el, "required").is_some();
        }
    }
    required
}

fn valid_email(s: &str) -> bool {
    static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[a-zA-Z0-9.!#$%&'*+/=?^_{|}~\x60-]+@[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*$").unwrap()
    });
    EMAIL.is_match(s)
}

pub struct Validity {
    pub candidate: bool,
    pub flags: u32,
    pub message: String,
    pub value: f64,
    pub step: Option<f64>,
    pub base: f64,
}

impl Validity {
    pub fn valid_for_submission(&self) -> bool {
        !self.candidate || self.flags == 0
    }
}

/// Mirror live state to the selector engine without synthetic attributes.
pub(crate) fn refresh(cx: &mut Cx<'_>, id: NodeId) {
    let range = {
        let d = cx.dom();
        let Some(e) = d.element(id) else { return };
        if !e.is_html() || !matches!(&*e.name.local, "input" | "button" | "textarea" | "select") {
            return;
        }
        let ty = d.attr(id, "type").unwrap_or_default().to_ascii_lowercase();
        d.is_html_element(id, "input")
            && (ty == "range"
                || matches!(
                    ty.as_str(),
                    "number" | "date" | "time" | "month" | "week" | "datetime-local"
                ) && ["min", "max"]
                    .iter()
                    .any(|attr| d.attr(id, attr).and_then(|s| numeric(&ty, s)).is_some()))
    };
    let Ok(v) = state(cx, id) else { return };
    let valid = v.candidate.then_some(v.flags == 0);
    let in_range = (range && v.candidate).then_some(v.flags & (UNDERFLOW | OVERFLOW) == 0);
    let changed = cx
        .dom()
        .element(id)
        .is_some_and(|e| e.constraint_valid != valid || e.in_range != in_range);
    if changed && let Some(e) = cx.dom_mut().element_mut(id) {
        e.constraint_valid = valid;
        e.in_range = in_range;
    }
}

/// Group membership, disabled fieldsets and detached subtrees can change
/// without a write to a control. Update these dependencies for DOM queries.
pub(crate) fn before_selector(cx: &mut Cx<'_>, node: NodeId, query: &str) {
    if !query.contains(':') {
        return;
    }
    let text = query.to_ascii_lowercase();
    if ![":valid", ":invalid", ":in-range", ":out-of-range"]
        .iter()
        .any(|part| text.contains(part))
    {
        return;
    }
    let (controls, groups) = {
        let d = cx.dom();
        let mut controls = Vec::new();
        let mut groups = Vec::new();
        for id in d.traverse(d.root_of(node)) {
            let Some(e) = d.element(id).filter(|e| e.is_html()) else {
                continue;
            };
            match &*e.name.local {
                "input" | "button" | "textarea" | "select" => controls.push(id),
                "form" | "fieldset" => groups.push(id),
                _ => {}
            }
        }
        (controls, groups)
    };
    for id in controls {
        refresh(cx, id);
    }
    for id in groups {
        let valid = {
            let d = cx.dom();
            let invalid = |child: NodeId| {
                d.element(child)
                    .is_some_and(|e| e.constraint_valid == Some(false))
            };
            if d.is_html_element(id, "form") {
                !forms::listed_controls(&d, id).into_iter().any(invalid)
            } else {
                !d.descendants(id)
                    .any(|n| !d.is_html_element(n, "fieldset") && invalid(n))
            }
        };
        let changed = cx
            .dom()
            .element(id)
            .is_some_and(|e| e.constraint_valid != Some(valid));
        if changed && let Some(e) = cx.dom_mut().element_mut(id) {
            e.constraint_valid = Some(valid);
        }
    }
}

pub fn set_custom(cx: &mut Cx<'_>, id: NodeId, message: String) -> Fallible<()> {
    node::check(cx, id)?;
    cx.page
        .form_state
        .borrow_mut()
        .entry(id)
        .or_default()
        .custom_validation = message.replace("\r\n", "\n").replace('\r', "\n");
    refresh(cx, id);
    Ok(())
}

pub fn check(cx: &mut Cx<'_>, id: NodeId) -> Fallible<bool> {
    let valid = state(cx, id)?.valid_for_submission();
    if !valid {
        events::fire(cx, EventTargetRef::Node(id), "invalid", false, true);
    }
    Ok(valid)
}

pub fn state(cx: &mut Cx<'_>, id: NodeId) -> Fallible<Validity> {
    node::check(cx, id)?;
    if cx.dom().element(id).is_some_and(|e| e.form_associated) {
        return Ok(crate::internals::validity(cx, id));
    }
    let tag = cx
        .dom()
        .element(id)
        .map(|e| e.name.local.to_string())
        .unwrap_or_default();
    let kind = match tag.as_str() {
        "input" => <Web as web::HTMLInputElementImpl>::type_(cx, id)?,
        "button" => cx
            .dom()
            .attr(id, "type")
            .unwrap_or("submit")
            .to_ascii_lowercase(),
        _ => tag.clone(),
    };
    let value = match tag.as_str() {
        "input" => <Web as web::HTMLInputElementImpl>::value(cx, id)?,
        "textarea" => <Web as web::HTMLTextAreaElementImpl>::value(cx, id)?,
        _ => String::new(),
    };
    let d = cx.dom();
    let attr = |name: &str| d.attr(id, name);
    let required = attr("required").is_some();
    let candidate = matches!(tag.as_str(), "input" | "textarea" | "select" | "button")
        && !forms::is_disabled(&d, id)
        && !matches!(kind.as_str(), "hidden" | "button" | "reset")
        && !(attr("readonly").is_some() && matches!(tag.as_str(), "input" | "textarea"))
        && !d.ancestors(id).any(|p| d.is_html_element(p, "datalist"));
    let mut message = cx
        .page
        .form_state
        .borrow()
        .get(&id)
        .map(|s| s.custom_validation.clone())
        .unwrap_or_default();
    let mut flags = if message.is_empty() { 0 } else { CUSTOM };
    let missing = match kind.as_str() {
        "checkbox" => required && !element::is_checked(cx, id),
        "radio" => radio_missing(cx, id),
        "select" if required => {
            let selected = forms::selected_options(cx, id);
            let single = attr("multiple").is_none()
                && attr("size")
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(0)
                    <= 1;
            selected.is_empty()
                || (single
                    && selected.len() == 1
                    && !d
                        .ancestors(selected[0])
                        .take_while(|&n| n != id)
                        .any(|n| d.is_html_element(n, "optgroup"))
                    && forms::options_of(&d, id).first() == selected.first()
                    && forms::option_value(&d, selected[0]).is_empty())
        }
        "file" => required && crate::file_api::chosen_files(cx, id).is_empty(),
        "number" | "text" | "search" | "url" | "tel" | "email" | "password" | "textarea"
        | "date" | "month" | "week" | "time" | "datetime-local" => required && value.is_empty(),
        _ => false,
    };
    if missing && (candidate || !forms::readonly_applies(&tag, &kind)) {
        flags |= MISSING;
    }
    if !value.is_empty() {
        let many = kind == "email" && attr("multiple").is_some();
        let values = || value.split(|c: char| many && c == ',');
        if (kind == "email" && !values().all(valid_email))
            || (kind == "url" && url::Url::parse(&value).is_err())
        {
            flags |= TYPE;
        }
        if matches!(
            kind.as_str(),
            "text" | "search" | "tel" | "email" | "url" | "password"
        ) && let Some(pattern) = attr("pattern")
            && let Ok(re) = regress::Regex::with_flags(&format!("^(?:{pattern})$"), "v")
            && !values().all(|v| re.find(v).is_some())
        {
            flags |= PATTERN;
        }
    }
    let number = numeric(&kind, &value);
    let min = attr("min")
        .and_then(|v| numeric(&kind, v))
        .or_else(|| (kind == "range").then_some(0.));
    let max = attr("max")
        .and_then(|v| numeric(&kind, v))
        .or_else(|| (kind == "range").then_some(100.));
    let base = min
        .or_else(|| attr("value").and_then(|v| numeric(&kind, v)))
        .unwrap_or(if kind == "week" { -259200000. } else { 0. });
    let step = step_size(&d, id, &kind);
    if let Some(x) = number {
        let below = min.is_some_and(|lo| x < lo);
        let above = max.is_some_and(|hi| x > hi);
        let wrap = kind == "time" && min.zip(max).is_some_and(|(a, b)| a > b);
        if below && (!wrap || above) {
            flags |= UNDERFLOW;
        }
        if above && (!wrap || below) {
            flags |= OVERFLOW;
        }
        if let Some(step) = step {
            if mismatched(x, base, step) {
                flags |= STEP;
            }
        }
    }
    if !candidate {
        message.clear();
    } else if flags != 0 && message.is_empty() {
        message = (if missing {
            "Please fill out this field."
        } else if flags & TYPE != 0 {
            "Please enter a valid value."
        } else if flags & PATTERN != 0 {
            "Please match the requested format."
        } else {
            "Please enter a value within the allowed range."
        })
        .into();
    }
    Ok(Validity {
        candidate,
        flags,
        message,
        value: number.unwrap_or(f64::NAN),
        step,
        base,
    })
}
