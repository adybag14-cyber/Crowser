//! Counter style descriptors apply to both generated content and markers.
//! Only markers receive the prefix and suffix of the originally named rule.
use catpaw_style::StyleEngine;
use style::counter_style::{CounterBound, CounterStyle, Descriptors, Symbol, SymbolsType, System};

mod predefined;

const MAX_TEXT: usize = 16 * 1024;
const MAX_CHAIN: usize = 32;

#[derive(Clone, Copy)]
enum Algorithm {
    Cyclic,
    Fixed(i32),
    Symbolic,
    Numeric,
    Alphabetic,
    Additive,
    EastAsian(&'static str, bool, bool),
    Ethiopic,
    NkoOrdinal,
}

struct Definition {
    algorithm: Algorithm,
    digits: Vec<String>,
    terms: Vec<(u32, String)>,
    ranges: Vec<(i32, i32)>,
    negative: (String, String),
    pad: (usize, String),
    prefix: String,
    suffix: String,
    fallback: String,
}

fn text(s: &Symbol) -> String {
    match s {
        Symbol::String(s) => s.to_string(),
        Symbol::Ident(s) => s.0.to_string(),
    }
}

fn chars(value: &str) -> Vec<String> {
    value.chars().map(|c| c.to_string()).collect()
}

impl Definition {
    fn new(algorithm: Algorithm) -> Self {
        Self {
            algorithm,
            digits: Vec::new(),
            terms: Vec::new(),
            ranges: Vec::new(),
            negative: ("-".into(), String::new()),
            pad: (0, String::new()),
            prefix: String::new(),
            suffix: ". ".into(),
            fallback: "decimal".into(),
        }
    }

    fn from_rule(d: Descriptors, names: &mut Vec<String>, styles: &StyleEngine) -> Self {
        let mut rule = match d.system.unwrap_or(System::Symbolic) {
            System::Extends(base) => lookup(&base.0, names, styles),
            System::Fixed { first_symbol_value } => Self::new(Algorithm::Fixed(
                first_symbol_value
                    .and_then(|v| v.resolve_counter())
                    .unwrap_or(1),
            )),
            System::Numeric => Self::new(Algorithm::Numeric),
            System::Alphabetic => Self::new(Algorithm::Alphabetic),
            System::Symbolic => Self::new(Algorithm::Symbolic),
            System::Cyclic => Self::new(Algorithm::Cyclic),
            System::Additive => Self::new(Algorithm::Additive),
        };
        if let Some(s) = d.symbols {
            rule.digits = s.0.iter().map(text).collect();
        }
        if let Some(s) = d.additive_symbols {
            rule.terms =
                s.0.iter()
                    .filter_map(|v| {
                        Some((
                            u32::try_from(v.weight.resolve_counter()?).ok()?,
                            text(&v.symbol),
                        ))
                    })
                    .collect();
        }
        if let Some(s) = d.negative {
            rule.negative = (text(&s.0), s.1.as_ref().map(text).unwrap_or_default());
        }
        if let Some(s) = d.prefix {
            rule.prefix = text(&s);
        }
        if let Some(s) = d.suffix {
            rule.suffix = text(&s);
        }
        if let Some(s) = d.fallback {
            rule.fallback = s.0.0.to_string();
        }
        if let Some(s) = d.pad {
            rule.pad = (
                s.0.resolve_counter().unwrap_or_default().max(0) as usize,
                text(&s.1),
            );
        }
        if let Some(s) = d.range {
            let bound = |v: &CounterBound, default| match v {
                CounterBound::Integer(v) => v.resolve_counter().unwrap_or(default),
                CounterBound::Infinite => default,
            };
            rule.ranges =
                s.0.iter()
                    .map(|r| (bound(&r.start, i32::MIN), bound(&r.end, i32::MAX)))
                    .collect();
        }
        rule
    }

    fn initial(&self, n: i32) -> Option<String> {
        let magnitude = n.unsigned_abs();
        if self.ranges.is_empty() {
            match self.algorithm {
                Algorithm::Symbolic | Algorithm::Alphabetic | Algorithm::Ethiopic if n < 1 => {
                    return None;
                }
                Algorithm::Additive if n < 0 => return None,
                _ => {}
            }
        } else if !self.ranges.iter().any(|&(lo, hi)| (lo..=hi).contains(&n)) {
            return None;
        }
        let radix = self.digits.len();
        let digits = &self.digits;
        match self.algorithm {
            Algorithm::Cyclic if radix > 0 => {
                let i = (i64::from(n) - 1).rem_euclid(radix as i64) as usize;
                Some(digits[i].clone())
            }
            Algorithm::Fixed(first) => {
                let i = usize::try_from(i64::from(n) - i64::from(first)).ok()?;
                digits.get(i).cloned()
            }
            Algorithm::Symbolic if magnitude > 0 && radix > 0 => {
                let index = magnitude as usize - 1;
                repeat(&digits[index % radix], index / radix + 1)
            }
            Algorithm::Numeric | Algorithm::Alphabetic if radix >= 2 => {
                let alphabetic = matches!(self.algorithm, Algorithm::Alphabetic);
                let mut v = magnitude as usize;
                let mut out = Vec::new();
                loop {
                    if alphabetic {
                        v = v.checked_sub(1)?;
                    }
                    out.push(digits[v % radix].as_str());
                    v /= radix;
                    if v == 0 {
                        break;
                    }
                }
                out.reverse();
                (out.iter().map(|d| d.len()).sum::<usize>() <= MAX_TEXT).then(|| out.concat())
            }
            Algorithm::Additive => {
                let mut v = magnitude;
                let mut result = String::new();
                if v == 0 {
                    return self
                        .terms
                        .iter()
                        .find(|(w, _)| *w == 0)
                        .map(|t| t.1.clone());
                }
                for (weight, digit) in &self.terms {
                    if *weight == 0 || *weight > v {
                        continue;
                    }
                    let count = v / weight;
                    v %= weight;
                    result.push_str(&repeat(digit, count as usize)?);
                    if result.len() > MAX_TEXT {
                        return None;
                    }
                    if v == 0 {
                        return Some(result);
                    }
                }
                None
            }
            Algorithm::EastAsian(name, chinese, informal) => {
                predefined::east_asian(name, magnitude, chinese, informal)
            }
            Algorithm::Ethiopic => predefined::ethiopic(magnitude),
            Algorithm::NkoOrdinal => {
                let mut digits = magnitude
                    .to_string()
                    .bytes()
                    .map(|v| char::from_u32(0x7c0 + u32::from(v - b'0')).unwrap())
                    .collect::<String>();
                digits.push(if magnitude % 10 == 1 {
                    '\u{307}'
                } else {
                    '\u{323}'
                });
                Some(digits)
            }
            _ => None,
        }
    }

    fn representation(&self, n: i32) -> Option<String> {
        let middle = self.initial(n)?;
        let (left, right) =
            if n < 0 && !matches!(self.algorithm, Algorithm::Fixed(_) | Algorithm::Cyclic) {
                (self.negative.0.as_str(), self.negative.1.as_str())
            } else {
                ("", "")
            };
        let size = [left, &middle, right]
            .iter()
            .map(|s| s.chars().count())
            .sum();
        let padding = repeat(&self.pad.1, self.pad.0.saturating_sub(size))?;
        Some(format!("{left}{padding}{middle}{right}"))
    }
}

fn repeat(s: &str, n: usize) -> Option<String> {
    (n <= MAX_TEXT && s.len().saturating_mul(n) <= MAX_TEXT).then(|| s.repeat(n))
}

fn lookup(name: &str, names: &mut Vec<String>, styles: &StyleEngine) -> Definition {
    if names.len() >= MAX_CHAIN || names.iter().any(|n| n == name) {
        return predefined::builtin("decimal").unwrap();
    }
    if let Some(rule) = styles.counter_style(name) {
        names.push(name.to_owned());
        let definition = Definition::from_rule(rule, names, styles);
        names.pop();
        definition
    } else {
        if let Some(definition) = predefined::builtin(name) {
            return definition;
        }
        if let Some(rule) = StyleEngine::additional_counter_style(name) {
            names.push(name.to_owned());
            let definition = Definition::from_rule(rule, names, styles);
            names.pop();
            return definition;
        }
        predefined::builtin("decimal").unwrap()
    }
}

pub(super) fn format(
    n: i32,
    kind: &CounterStyle,
    styles: &StyleEngine,
    marker: Option<bool>,
) -> String {
    let mut visited = Vec::new();
    let rule = match kind {
        CounterStyle::None => return String::new(),
        CounterStyle::String(s) => return s.0.to_string(),
        CounterStyle::Name(name) => {
            let rule = lookup(&name.0, &mut visited, styles);
            visited.push(name.0.to_string());
            rule
        }
        CounterStyle::Symbols { ty, symbols } => {
            let mut rule = Definition::new(match ty {
                SymbolsType::Numeric => Algorithm::Numeric,
                SymbolsType::Alphabetic => Algorithm::Alphabetic,
                SymbolsType::Symbolic => Algorithm::Symbolic,
                SymbolsType::Cyclic => Algorithm::Cyclic,
                SymbolsType::Fixed => Algorithm::Fixed(1),
            });
            rule.suffix = " ".to_owned();
            rule.digits = symbols.0.iter().map(text).collect();
            rule
        }
    };
    let mut value = rule.representation(n);
    let mut next = rule.fallback;
    while value.is_none() && visited.len() < MAX_CHAIN && !visited.contains(&next) {
        let fallback = lookup(&next, &mut Vec::new(), styles);
        visited.push(next);
        value = fallback.representation(n);
        next = fallback.fallback;
    }
    let value = value.unwrap_or_else(|| n.to_string());
    let Some(inside) = marker else {
        return value;
    };
    let mut marker = format!("{}{}{}", rule.prefix, value, rule.suffix);
    if inside && marker.ends_with(' ') {
        marker.pop();
        marker.push('\u{a0}');
    }
    marker
}
