//! Read JSON directly from ECMAScript UTF-16 code units. Literal and
//! escaped surrogates are valid code units, including unmatched ones.
//! Produces ordinary data properties without compiling the input as JS.
use super::JsonNode;
use crate::{
    Context, JsError, JsNativeError, JsResult, JsString, JsValue,
    object::{JsObject, builtins::JsArray},
};

pub(super) fn read(
    text: &JsString,
    track: bool,
    ctx: &mut Context,
) -> JsResult<(JsValue, Option<JsonNode>)> {
    let units = text.as_str().iter().collect::<Vec<_>>();
    let mut reader = Reader {
        units: &units,
        pos: 0,
        track,
    };
    let value = reader.value(ctx, 0)?;
    reader.whitespace();
    if reader.pos != units.len() {
        return Err(reader.invalid());
    }
    Ok(value)
}

struct Reader<'a> {
    units: &'a [u16],
    pos: usize,
    track: bool,
}

impl Reader<'_> {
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
        self.units.get(self.pos).and_then(|&c| u8::try_from(c).ok())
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

    fn number(&mut self) -> JsResult<JsValue> {
        let from = self.pos;
        self.eat(b'-');
        if !self.eat(b'0') {
            self.digits()?;
        }
        if self.eat(b'.') {
            self.digits()?;
        }
        if self.eat(b'e') || self.eat(b'E') {
            if !self.eat(b'-') {
                self.eat(b'+');
            }
            self.digits()?;
        }
        let digits: String = self.units[from..self.pos]
            .iter()
            .map(|&u| char::from(u as u8))
            .collect();
        let number = digits.parse::<f64>().map_err(|_| self.invalid())?;
        Ok(JsValue::from(number))
    }

    fn string(&mut self) -> JsResult<JsString> {
        if !self.eat(b'"') {
            return Err(self.invalid());
        }
        let mut start = self.pos;
        let mut buf = Vec::new();
        while let Some(&c) = self.units.get(self.pos) {
            let end = self.pos;
            self.pos += 1;
            if c == u16::from(b'"') {
                if buf.is_empty() {
                    return Ok(JsString::from(&self.units[start..end]));
                }
                buf.extend_from_slice(&self.units[start..end]);
                return Ok(JsString::from(buf.as_slice()));
            }
            if c < 0x20 {
                return Err(self.invalid());
            }
            if c != u16::from(b'\\') {
                continue;
            }
            buf.extend_from_slice(&self.units[start..end]);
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
            let obj = JsObject::with_object_proto(ctx.intrinsics());
            let mut fields = Vec::new();
            self.whitespace();
            if !self.eat(b'}') {
                loop {
                    self.whitespace();
                    let key = self.string()?;
                    self.whitespace();
                    if !self.eat(b':') {
                        return Err(self.invalid());
                    }
                    let (value, node) = self.value(ctx, depth + 1)?;
                    if let Some(node) = node {
                        fields.push((key.clone(), node));
                    }
                    obj.create_data_property_or_throw(key, value, ctx)?;
                    self.whitespace();
                    if self.eat(b'}') {
                        break;
                    }
                    if !self.eat(b',') {
                        return Err(self.invalid());
                    }
                }
            }
            return Ok((obj.into(), self.track.then_some(JsonNode::Object(fields))));
        }
        let start = self.pos;
        let value = match self.peek() {
            Some(b'"') => self.string()?.into(),
            Some(b't') => self.word(b"true", true.into())?,
            Some(b'f') => self.word(b"false", false.into())?,
            Some(b'n') => self.word(b"null", JsValue::null())?,
            Some(b'-' | b'0'..=b'9') => self.number()?,
            _ => return Err(self.invalid()),
        };
        let source = self.track.then(|| {
            JsonNode::Primitive(JsString::from(&self.units[start..self.pos]), value.clone())
        });
        Ok((value, source))
    }
}
