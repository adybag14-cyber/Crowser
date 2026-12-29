//! Read JSON from borrowed Latin-1 or UTF-16 code units. Literal and
//! escaped surrogates are valid code units, including unmatched ones.
//! Produces ordinary data properties without compiling the input as JS.
use super::JsonNode;
use crate::{
    Context, JsError, JsNativeError, JsResult, JsString, JsValue,
    builtins::OrdinaryObject,
    object::{JsObject, builtins::JsArray, shape::shared_shape::template::ObjectTemplate},
    property::{Attribute, PropertyKey},
};
use boa_string::{JsStr, JsStrVariant};

pub(super) fn read(
    text: &JsString,
    track: bool,
    ctx: &mut Context,
) -> JsResult<(JsValue, Option<JsonNode>)> {
    match text.as_str().variant() {
        JsStrVariant::Latin1(bytes) => read_units(bytes, track, ctx),
        JsStrVariant::Utf16(words) => read_units(words, track, ctx),
    }
}

// JSON syntax is ASCII, but strings may use either internal encoding. Do
// not materialize a second, widened copy of the input for every parse.
trait Unit: Copy + Eq + Into<u16> {
    fn text(units: &[Self]) -> JsString;
    fn float(units: &[Self]) -> Option<f64>;
}

impl Unit for u8 {
    fn text(units: &[Self]) -> JsString {
        JsString::from(JsStr::latin1(units))
    }

    fn float(units: &[Self]) -> Option<f64> {
        std::str::from_utf8(units).ok()?.parse().ok()
    }
}

impl Unit for u16 {
    fn text(units: &[Self]) -> JsString {
        JsString::from(units)
    }

    fn float(units: &[Self]) -> Option<f64> {
        // This span has already been checked for JSON's ASCII number syntax.
        let mut inline = [0u8; 64];
        if let Some(buf) = inline.get_mut(..units.len()) {
            for (byte, &word) in buf.iter_mut().zip(units) {
                *byte = word as u8;
            }
            return u8::float(buf);
        }
        u8::float(&units.iter().map(|&word| word as u8).collect::<Vec<_>>())
    }
}

fn read_units<U: Unit>(
    units: &[U],
    track: bool,
    ctx: &mut Context,
) -> JsResult<(JsValue, Option<JsonNode>)> {
    let mut reader = Reader {
        units,
        pos: 0,
        track,
        records: Vec::new(),
        remaining: 32,
    };
    let value = reader.value(ctx, 0)?;
    reader.whitespace();
    if reader.pos != units.len() {
        return Err(reader.invalid());
    }
    Ok(value)
}

struct Reader<'a, U> {
    units: &'a [U],
    pos: usize,
    track: bool,
    // Reuse only within the current parse and realm. Repeated rows often
    // have the same field sequence. Bound the number and width of shapes
    // so arbitrary dictionaries cannot keep growing the shared shape tree.
    records: Vec<Option<Box<Record>>>,
    remaining: usize,
}

type Key = (JsString, std::ops::Range<usize>);

struct Record {
    keys: Vec<Key>,
    template: ObjectTemplate,
}

impl Record {
    fn new(keys: Vec<Key>, ctx: &Context) -> Result<Self, Vec<Key>> {
        let mut template = ctx.intrinsics().templates().ordinary_object().clone();
        for (i, (name, _)) in keys.iter().enumerate() {
            let key: PropertyKey = name.clone().into();
            // Repeated names have last-value semantics and indexed
            // properties have their own storage and enumeration order.
            if matches!(key, PropertyKey::Index(_)) || keys[..i].iter().any(|(k, _)| k == name) {
                return Err(keys);
            }
            template.property(key, Attribute::all());
        }
        Ok(Self { keys, template })
    }
}

impl<U: Unit> Reader<'_, U> {
    fn invalid(&self) -> JsError {
        if self.pos == 0 {
            return JsNativeError::syntax()
                .with_message("expected value at line 1 column 1")
                .into();
        }
        JsNativeError::syntax()
            .with_message(format!("Invalid JSON at position {}", self.pos))
            .into()
    }

    fn peek(&self) -> Option<u8> {
        self.units
            .get(self.pos)
            .and_then(|&c| u8::try_from(c.into()).ok())
    }

    fn eat(&mut self, byte: u8) -> bool {
        if self.peek() != Some(byte) {
            return false;
        }
        self.pos += 1;
        true
    }

    fn whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.pos += 1;
        }
    }

    fn word(&mut self, bytes: &[u8], value: JsValue) -> JsResult<JsValue> {
        if bytes.iter().all(|&c| self.eat(c)) {
            Ok(value)
        } else {
            Err(self.invalid())
        }
    }

    fn digits(&mut self) -> JsResult<()> {
        let from = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.pos == from {
            return Err(self.invalid());
        }
        Ok(())
    }

    #[inline]
    fn number(&mut self) -> JsResult<JsValue> {
        let start = self.pos;
        let negative = self.eat(b'-');
        let first = self.pos;
        let mut integer = 0i32;
        if !self.eat(b'0') {
            while let Some(digit @ b'0'..=b'9') = self.peek() {
                if self.pos - first < 9 {
                    integer = integer * 10 + i32::from(digit - b'0');
                }
                self.pos += 1;
            }
            if first == self.pos {
                return Err(self.invalid());
            }
        }
        if self.pos - first <= 9 && !matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Ok(if negative && integer == 0 {
                JsValue::from(-0.0)
            } else if negative {
                (-integer).into()
            } else {
                integer.into()
            });
        }
        self.long_number(start)
    }

    fn long_number(&mut self, from: usize) -> JsResult<JsValue> {
        if self.eat(b'.') {
            self.digits()?;
        }
        if self.eat(b'e') || self.eat(b'E') {
            if !self.eat(b'-') {
                self.eat(b'+');
            }
            self.digits()?;
        }
        let number = U::float(&self.units[from..self.pos]).ok_or_else(|| self.invalid())?;
        Ok(JsValue::from(number))
    }

    fn string(&mut self) -> JsResult<JsString> {
        if !self.eat(b'"') {
            return Err(self.invalid());
        }
        let mut start = self.pos;
        let mut buf = Vec::new();
        while let Some(&unit) = self.units.get(self.pos) {
            let c: u16 = unit.into();
            let end = self.pos;
            self.pos += 1;
            if c == u16::from(b'"') {
                if buf.is_empty() {
                    return Ok(U::text(&self.units[start..end]));
                }
                buf.extend(
                    self.units[start..end]
                        .iter()
                        .copied()
                        .map(Into::<u16>::into),
                );
                return Ok(JsString::from(buf.as_slice()));
            }
            if c < 0x20 {
                return Err(self.invalid());
            }
            if c != u16::from(b'\\') {
                continue;
            }
            buf.extend(
                self.units[start..end]
                    .iter()
                    .copied()
                    .map(Into::<u16>::into),
            );
            let Some(escaped) = self.peek() else {
                return Err(self.invalid());
            };
            self.pos += 1;
            let decoded = match escaped {
                b'"' | b'\\' | b'/' => u16::from(escaped),
                b'b' => 8,
                b'f' => 12,
                b'n' => 10,
                b'r' => 13,
                b't' => 9,
                b'u' => {
                    let mut code = 0u16;
                    for _ in 0..4 {
                        let digit = self
                            .peek()
                            .and_then(|d| char::from(d).to_digit(16))
                            .ok_or_else(|| self.invalid())?;
                        self.pos += 1;
                        code = (code << 4) | digit as u16;
                    }
                    code
                }
                _ => return Err(self.invalid()),
            };
            buf.push(decoded);
            start = self.pos;
        }
        Err(self.invalid())
    }

    #[inline]
    fn primitive(&mut self) -> JsResult<JsValue> {
        Ok(match self.peek() {
            Some(b'"') => self.string()?.into(),
            Some(b't') => self.word(b"true", true.into())?,
            Some(b'f') => self.word(b"false", false.into())?,
            Some(b'n') => self.word(b"null", JsValue::null())?,
            Some(b'-' | b'0'..=b'9') => self.number()?,
            _ => return Err(self.invalid()),
        })
    }

    fn object(&mut self, ctx: &mut Context, depth: usize) -> JsResult<(JsValue, Option<JsonNode>)> {
        self.whitespace();
        if self.eat(b'}') {
            return Ok((
                ctx.intrinsics()
                    .templates()
                    .ordinary_object()
                    .create(OrdinaryObject, Vec::new())
                    .into(),
                self.track.then(|| JsonNode::Object(Vec::new())),
            ));
        }
        if depth >= self.records.len() {
            self.records.resize_with(depth + 1, || None);
        }
        let mut cached = self.records[depth].take();
        let mut values = Vec::with_capacity(cached.as_ref().map_or(4, |c| c.keys.len()));
        let mut keys = Vec::new();
        let mut nodes = Vec::new();
        loop {
            self.whitespace();
            let index = values.len();
            let start = self.pos;
            // Compare complete, already validated tokens including both
            // quotes. A mismatch or alternate escaping uses normal parsing.
            let known = cached
                .as_ref()
                .and_then(|c| c.keys.get(index))
                .filter(|(_, span)| {
                    self.units.get(start..start + span.len()) == Some(&self.units[span.clone()])
                });
            if let Some((_, span)) = known {
                self.pos += span.len();
            } else {
                if let Some(mut record) = cached.take() {
                    record.keys.truncate(index);
                    keys = record.keys;
                }
                let key = self.string()?;
                keys.push((key, start..self.pos));
            }
            self.whitespace();
            if !self.eat(b':') {
                return Err(self.invalid());
            }
            self.whitespace();
            // Common flat records can bypass the recursive container reader.
            // Track reviver source and enforce the same depth bound on its normal path.
            let (value, node) =
                if !self.track && depth < 512 && !matches!(self.peek(), Some(b'{' | b'[')) {
                    (self.primitive()?, None)
                } else {
                    self.value(ctx, depth + 1)?
                };
            values.push(value);
            if let Some(node) = node {
                let names = cached.as_ref().map_or(&keys, |r| &r.keys);
                nodes.push((names[index].0.clone(), node));
            }
            self.whitespace();
            if self.eat(b'}') {
                break;
            }
            if !self.eat(b',') {
                return Err(self.invalid());
            }
        }
        if cached
            .as_ref()
            .is_some_and(|record| record.keys.len() != values.len())
        {
            keys = cached.take().expect("present").keys;
            keys.truncate(values.len());
        }
        if cached.is_none() && self.remaining != 0 && keys.len() <= 32 {
            self.remaining -= 1;
            match Record::new(std::mem::take(&mut keys), ctx) {
                Ok(record) => cached = Some(Box::new(record)),
                Err(names) => keys = names,
            }
        }
        let object = if let Some(record) = cached {
            let obj = record.template.create(OrdinaryObject, values);
            self.records[depth] = Some(record);
            obj
        } else {
            let obj = JsObject::with_object_proto(ctx.intrinsics());
            for ((name, _), value) in keys.into_iter().zip(values) {
                obj.create_data_property_or_throw(name, value, ctx)?;
            }
            obj
        };
        Ok((object.into(), self.track.then_some(JsonNode::Object(nodes))))
    }

    fn value(&mut self, ctx: &mut Context, depth: usize) -> JsResult<(JsValue, Option<JsonNode>)> {
        if depth > 512 {
            return Err(JsNativeError::range()
                .with_message("JSON nesting limit")
                .into());
        }
        self.whitespace();
        if self.eat(b'[') {
            let mut values = Vec::new();
            let mut nodes = Vec::new();
            self.whitespace();
            if !self.eat(b']') {
                loop {
                    let (value, node) = self.value(ctx, depth + 1)?;
                    values.push(value);
                    if let Some(node) = node {
                        nodes.push(node);
                    }
                    self.whitespace();
                    if self.eat(b']') {
                        break;
                    }
                    if !self.eat(b',') {
                        return Err(self.invalid());
                    }
                }
            }
            let array = JsArray::from_iter(values, ctx);
            return Ok((array.into(), self.track.then_some(JsonNode::Array(nodes))));
        }
        if self.eat(b'{') {
            return self.object(ctx, depth);
        }
        let start = self.pos;
        let value = self.primitive()?;
        let source = self
            .track
            .then(|| JsonNode::Primitive(U::text(&self.units[start..self.pos]), value.clone()));
        Ok((value, source))
    }
}
