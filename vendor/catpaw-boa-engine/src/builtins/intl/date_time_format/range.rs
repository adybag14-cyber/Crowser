//! ECMAScript Intl date sources. Plain Temporal values express wall time,
//! while dates, numbers and instants are interpreted in the requested zone.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Number,
    Instant,
    Date,
    Time,
    DateTime,
    MonthDay,
    YearMonth,
}

#[derive(Clone, Copy)]
pub(super) struct Input {
    kind: Kind,
    ms: f64,
    calendar: Option<&'static str>,
}
impl Input {
    #[cfg(feature = "temporal")]
    pub(super) fn in_zone(ms: f64, calendar: &'static str) -> Self {
        Self {
            kind: Kind::Instant,
            ms,
            calendar: Some(calendar),
        }
    }
    pub(super) fn new(value: &JsValue, ctx: &mut Context) -> JsResult<Self> {
        #[cfg(feature = "temporal")]
        if let Some(obj) = value.as_object() {
            use crate::builtins::temporal::{
                Instant, PlainDate, PlainDateTime, PlainMonthDay, PlainTime, PlainYearMonth,
                ZonedDateTime,
            };
            if obj.is::<ZonedDateTime>() {
                return Err(
                    js_error!(TypeError:"Format a Temporal.ZonedDateTime with its own toLocaleString method"),
                );
            }
            if let Some(t) = obj.downcast_ref::<Instant>() {
                return Ok(Self {
                    kind: Kind::Instant,
                    ms: t.inner.epoch_milliseconds() as f64,
                    calendar: None,
                });
            }
            let plain = |kind, ns: i128, calendar| {
                Ok(Self {
                    kind,
                    ms: ns.div_euclid(1_000_000) as f64,
                    calendar,
                })
            };
            if let Some(v) = obj.downcast_ref::<PlainTime>() {
                return plain(Kind::Time, v.inner.epoch_ns_for_utc().as_i128(), None);
            }
            macro_rules! datetime {
                ($ty:ty,$kind:ident) => {
                    if let Some(t) = obj.downcast_ref::<$ty>() {
                        return plain(
                            Kind::$kind,
                            t.inner.epoch_ns_for_utc().as_i128(),
                            Some(t.inner.calendar().identifier()),
                        );
                    }
                };
            }
            datetime!(PlainDate, Date);
            datetime!(PlainDateTime, DateTime);
            datetime!(PlainMonthDay, MonthDay);
            datetime!(PlainYearMonth, YearMonth);
        }
        let ms = if value.is_undefined() {
            ctx.clock().system_time_millis() as f64
        } else {
            value.to_number(ctx)?
        };
        Ok(Self {
            kind: Kind::Number,
            ms,
            calendar: None,
        })
    }

    pub(super) fn format<R>(
        &self,
        dtf: &DateTimeFormat,
        ctx: &mut Context,
        consume: impl FnOnce(&icu_datetime::FormattedDateTime<'_>) -> R,
    ) -> JsResult<R> {
        if self.kind == Kind::Number {
            return with_formatted_timestamp(dtf, self.ms, ctx, consume);
        }
        let algorithm = dtf
            .calendar_algorithm
            .as_ref()
            .map_or("gregory", CalendarAlgorithm::as_str);
        if let Some(calendar) = self.calendar
            && (calendar != "iso8601" || matches!(self.kind, Kind::YearMonth | Kind::MonthDay))
            && calendar != algorithm
        {
            return Err(js_error!(RangeError:"Temporal and formatter calendars do not match"));
        }
        let fields = self.fields(dtf)?;
        // Preserve the original ICU formatter whenever all of its
        // selected fields are applicable to this Temporal value.
        let mut adjusted;
        let local = if fields == dtf.fieldset {
            dtf
        } else {
            let mut prefs: DateTimeFormatterPreferences = dtf.locale.clone().into();
            prefs.hour_cycle = dtf.requested_hour_cycle;
            prefs.numbering_system = dtf.numbering_system;
            prefs.calendar_algorithm = dtf.calendar_algorithm;
            let formatter = DateTimeFormatter::try_new_with_buffer_provider(
                ctx.intl_provider().erased_provider(),
                prefs,
                fields,
            )
            .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
            adjusted = dtf.clone();
            adjusted.formatter = formatter;
            &adjusted
        };
        if self.kind == Kind::Instant {
            return with_formatted_timestamp(local, self.ms, ctx, consume);
        }
        let dt = ToLocalTime::from_local_epoch_milliseconds(self.ms)?.to_formattable_datetime()?;
        let zone = local.time_zone.to_time_zone_info(0).at_date_time(dt);
        let zdt = ZonedDateTime {
            date: dt.date,
            time: dt.time,
            zone,
        };
        Ok(consume(&local.formatter.format(&zdt)))
    }

    fn fields(&self, dtf: &DateTimeFormat) -> JsResult<CompositeFieldSet> {
        self.selected_fields(dtf.date_style, dtf.time_style, dtf.temporal_components)
    }

    /// Select relevant fields before creating an ICU pattern. A request
    /// containing only unrelated components is a JavaScript TypeError.
    pub(super) fn selected_fields(
        &self,
        date_style: Option<DateStyle>,
        time_style: Option<TimeStyle>,
        mut opts: FormatOptions,
    ) -> JsResult<CompositeFieldSet> {
        let date = self.kind != Kind::Time;
        let time = matches!(self.kind, Kind::Time | Kind::Instant | Kind::DateTime);
        if date_style.is_some() || time_style.is_some() {
            let ds = if date { date_style } else { None };
            let ts = if time { time_style } else { None };
            if matches!(self.kind, Kind::MonthDay | Kind::YearMonth)
                && let Some(style) = ds
            {
                let mut builder = FieldSetBuilder::default();
                builder.date_fields = Some(if self.kind == Kind::MonthDay {
                    DateFields::MD
                } else {
                    DateFields::YM
                });
                builder.length = Some(match style {
                    DateStyle::Long | DateStyle::Full => Length::Long,
                    DateStyle::Medium => Length::Medium,
                    DateStyle::Short => Length::Short,
                });
                return builder
                    .build_composite()
                    .map_err(|e| JsNativeError::range().with_message(e.to_string()).into());
            }
            return date_time_style_format(ds, ts, self.kind == Kind::Instant);
        }
        let any_fields = opts.has_date_defaults() || opts.has_time_defaults();
        if !date {
            opts.era = None;
            opts.year = None;
            opts.month = None;
            opts.day = None;
            opts.week_day = None;
        }
        if !time {
            opts.hour = None;
            opts.minute = None;
            opts.second = None;
            opts.fractional_second_digits = None;
            opts.day_period = None;
        }
        if self.kind == Kind::MonthDay {
            opts.week_day = None;
            opts.year = None;
            opts.era = None;
        }
        if self.kind == Kind::YearMonth {
            opts.week_day = None;
            opts.day = None;
        }
        if self.kind != Kind::Instant {
            opts.time_zone_name = None;
        }
        if !opts.has_date_defaults() && !opts.has_time_defaults() {
            if any_fields {
                return Err(
                    js_error!(TypeError:"No format components apply to this Temporal value"),
                );
            }
            if date {
                opts.set_date_defaults();
                if self.kind == Kind::MonthDay {
                    opts.year = None;
                }
                if self.kind == Kind::YearMonth {
                    opts.day = None;
                }
            }
            if time {
                opts.set_time_defaults();
            }
        }
        best_fit_date_time_format(&opts)
    }
}

pub(super) type Parts = Vec<(&'static str, String)>;
pub(super) type RangeParts = Vec<(&'static str, String, &'static str)>;

const SOURCES: [&str; 3] = ["shared", "startRange", "endRange"];
const DEFAULT_JOIN: &str = "{0}\u{2009}–\u{2009}{1}";

fn output(parts: RangeParts, as_parts: bool, ctx: &mut Context) -> JsResult<JsValue> {
    if !as_parts {
        let text = parts.into_iter().map(|(_, s, _)| s).collect::<String>();
        return Ok(JsString::from(text).into());
    }
    let array = crate::builtins::Array::array_create(0, None, ctx)?;
    for (i, (key, value, source)) in parts.into_iter().enumerate() {
        let obj = ObjectInitializer::new(ctx)
            .property(js_string!("type"), JsString::from(key), Attribute::all())
            .property(js_string!("value"), JsString::from(value), Attribute::all())
            .property(
                js_string!("source"),
                JsString::from(source),
                Attribute::all(),
            )
            .build();
        array.create_data_property_or_throw(i, obj, ctx)?;
    }
    Ok(array.into())
}

pub(super) fn range(
    this: &JsValue,
    args: &[JsValue],
    as_parts: bool,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let object = receiver(this)?;
    let x = args.get_or_undefined(0);
    let y = args.get_or_undefined(1);
    if x.is_undefined() || y.is_undefined() {
        return Err(js_error!(TypeError:"Expected both endpoints"));
    }
    let x = Input::new(x, ctx)?;
    let y = Input::new(y, ctx)?;
    if x.kind != y.kind {
        return Err(js_error!(TypeError:"Date range endpoints have different types"));
    }
    let a = object.borrow();
    let dtf = a.data();
    let left = DateTimeFormat::parts(dtf, x, ctx)?;
    let right = DateTimeFormat::parts(dtf, y, ctx)?;
    let data = if left == right {
        left.into_iter()
            .map(|(kind, val)| (kind, val, "shared"))
            .collect()
    } else {
        merge(dtf, &left, &right)
    };
    drop(a);
    output(data, as_parts, ctx)
}

pub(super) fn receiver(value: &JsValue) -> JsResult<JsObject<DateTimeFormat>> {
    value
        .as_object()
        .and_then(|obj| obj.downcast::<DateTimeFormat>().ok())
        .ok_or_else(|| js_error!(TypeError:"Not an Intl.DateTimeFormat object"))
}

type Patterns = std::collections::BTreeMap<String, Vec<(u8, String)>>;
#[rustfmt::skip]
#[path="interval_index.rs"]
mod interval_index;

fn patterns(dtf: &DateTimeFormat) -> Option<std::rc::Rc<Patterns>> {
    const DATA: &[u8] = include_bytes!("intervals.bin");
    thread_local! {
        static LAST:std::cell::RefCell<Option<(usize,std::rc::Rc<Patterns>)>>=const{std::cell::RefCell::new(None)};
    }
    let mut id = dtf.locale.id.to_string();
    let (offset, len) = loop {
        if let Ok(idx) = interval_index::INDEX.binary_search_by_key(&id.as_str(), |v| v.0) {
            let (_, a, b) = interval_index::INDEX[idx];
            break (a, b);
        }
        id.truncate(id.rfind('-')?);
    };
    if let Some(data) = LAST.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|x| x.0 == offset)
            .map(|x| x.1.clone())
    }) {
        return Some(data);
    }
    let block = DATA.get(offset..offset + len)?;
    let values: Patterns = serde_json::from_reader(flate2::read::ZlibDecoder::new(block)).ok()?;
    let data = std::rc::Rc::new(values);
    LAST.with(|slot| *slot.borrow_mut() = Some((offset, data.clone())));
    Some(data)
}

fn map_field(field: &str) -> Option<&'static str> {
    Some(match field {
        "e" => "era",
        "y" => "year",
        "M" => "month",
        "d" => "day",
        "w" => "weekday",
        "h" => "hour",
        "m" => "minute",
        "a" => "dayPeriod",
        "v" => "timeZoneName",
        _ => return None,
    })
}

fn field<'a>(parts: &'a Parts, id: &str) -> Option<&'a str> {
    let name = map_field(id)?;
    parts.iter().find(|v| v.0 == name).map(|v| v.1.as_str())
}

fn patterned(a: &Parts, b: &Parts, table: &Patterns) -> Option<RangeParts> {
    let mut key = String::new();
    let mut diff = None;
    let mut count = 0;
    for id in ["e", "y", "M", "w", "d", "a", "h", "m", "v"] {
        if let Some(value) = field(a, id) {
            let other = field(b, id)?;
            count += 1;
            let marker = match id {
                "e" => "G",
                "w" => "E",
                "M" if value.chars().any(char::is_alphabetic) => "MMM",
                "h" if field(a, "a").is_none() => "H",
                id => id,
            };
            if id != "a" {
                key.push_str(marker)
            }
            if value != other && diff.is_none() && id != "w" {
                diff = Some(&marker[..1])
            }
        }
    }
    if [a, b]
        .into_iter()
        .any(|v| v.iter().filter(|p| p.0 != "literal").count() != count)
    {
        return None;
    }
    let pieces = table.get(&format!("{key}.{}", diff?))?;
    let mut out = Vec::with_capacity(pieces.len());
    for (idx, value) in pieces {
        let source = SOURCES.get(usize::from(*idx)).copied()?;
        if let Some(text) = value.strip_prefix(':') {
            out.push(("literal", text.to_owned(), source));
        } else {
            let start = field(a, value)?;
            let end = field(b, value)?;
            if *idx == 0 && start != end {
                return None;
            }
            let text = if *idx == 2 { end } else { start };
            out.push((map_field(value)?, text.to_owned(), source));
        }
    }
    for (kind, _) in a {
        if *kind != "literal" && !out.iter().any(|v| v.0 == *kind) {
            return None;
        }
    }
    Some(out)
}

fn merge(dtf: &DateTimeFormat, a: &Parts, b: &Parts) -> RangeParts {
    let table = patterns(dtf);
    if let Some(table) = &table
        && let Some(parts) = patterned(a, b, table)
    {
        return parts;
    }
    let fallback = table
        .as_ref()
        .and_then(|t| t.get(""))
        .and_then(|v| v.first())
        .and_then(|v| v.1.strip_prefix(':'))
        .unwrap_or(DEFAULT_JOIN);
    let mut out = Vec::new();
    let mut rest = fallback;
    while let Some(i) = rest.find('{') {
        if i != 0 {
            out.push(("literal", rest[..i].to_owned(), "shared"))
        }
        let (src, parts) = if rest[i..].starts_with("{1}") {
            ("endRange", b)
        } else {
            ("startRange", a)
        };
        out.extend(parts.iter().map(|(k, v)| (*k, v.clone(), src)));
        let Some(next) = rest.get(i + 3..) else { break };
        rest = next;
    }
    if !rest.is_empty() {
        out.push(("literal", rest.to_owned(), "shared"))
    }
    out
}
