//! Uint8Array Base64 and hexadecimal conversions.
//!
//! Decode directly into the destination when one was supplied. Invalid
//! trailing input must not discard bytes from earlier complete chunks.
use super::{TypedArray, TypedArrayKind};
use crate::{
    Context, JsArgs, JsNativeError, JsResult, JsString, JsValue,
    builtins::array_buffer::{
        AlignedVec,
        utils::{SliceRef, SliceRefMut},
    },
    js_string,
    object::{
        JsObject,
        builtins::{JsArrayBuffer, JsUint8Array},
    },
};
use std::sync::atomic::Ordering;

const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const HEX: &[u8; 16] = b"0123456789abcdef";

#[derive(PartialEq, Eq, Clone, Copy)]
enum Last {
    Loose,
    Strict,
    Stop,
}
#[derive(Clone, Copy)]
enum Encoding {
    Hex,
    Base64 { url: bool, last: Last, omit: bool },
}

fn syntax() -> crate::JsError {
    JsNativeError::syntax()
        .with_message("Invalid encoded byte sequence")
        .into()
}

fn too_large() -> crate::JsError {
    JsNativeError::range()
        .with_message("Encoded data exceeds the supported size")
        .into()
}

fn option(value: JsValue, allowed: &[&'static str]) -> JsResult<&'static str> {
    if value.is_undefined() {
        return Ok(allowed[0]);
    }
    if let Some(v) = value.as_string()
        && let Some(s) = allowed.iter().find(|&&s| v == s)
    {
        return Ok(*s);
    }
    Err(JsNativeError::typ()
        .with_message("Invalid Uint8Array encoding option")
        .into())
}

fn encoding<const BASE64: bool>(
    value: &JsValue,
    decode: bool,
    ctx: &mut Context,
) -> JsResult<Encoding> {
    if !BASE64 {
        return Ok(Encoding::Hex);
    }
    if value.is_undefined() {
        return Ok(Encoding::Base64 {
            url: false,
            last: Last::Loose,
            omit: false,
        });
    }
    let opts = value
        .as_object()
        .ok_or_else(|| JsNativeError::typ().with_message("Expected an options object"))?;
    let url = option(
        opts.get(js_string!("alphabet"), ctx)?,
        &["base64", "base64url"],
    )? == "base64url";
    let mut last = Last::Loose;
    let mut omit = false;
    if decode {
        last = match option(
            opts.get(js_string!("lastChunkHandling"), ctx)?,
            &["loose", "strict", "stop-before-partial"],
        )? {
            "strict" => Last::Strict,
            "stop-before-partial" => Last::Stop,
            _ => Last::Loose,
        };
    } else {
        omit = opts.get(js_string!("omitPadding"), ctx)?.to_boolean();
    }
    Ok(Encoding::Base64 { url, last, omit })
}

fn require_array(this: &JsValue, write: bool) -> JsResult<JsObject<TypedArray>> {
    let obj = this
        .as_object()
        .and_then(|o| o.downcast::<TypedArray>().ok())
        .filter(|a| a.borrow().data().kind() == TypedArrayKind::Uint8)
        .ok_or_else(|| JsNativeError::typ().with_message("Expected a Uint8Array"))?;
    if write {
        obj.borrow()
            .data()
            .viewed_array_buffer()
            .require_writable()?;
    }
    Ok(obj)
}

fn input<const BASE64: bool>(
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<(JsString, Encoding)> {
    let s = args
        .get_or_undefined(0)
        .as_string()
        .ok_or_else(|| JsNativeError::typ().with_message("Expected an encoded string"))?;
    Ok((s, encoding::<BASE64>(args.get_or_undefined(1), true, ctx)?))
}

fn hex(unit: u16) -> JsResult<u8> {
    let ch = u8::try_from(unit).map_err(|_| syntax())?;
    match ch {
        b'0'..=b'9' => Ok(ch - b'0'),
        b'a'..=b'f' => Ok(ch - b'a' + 10),
        b'A'..=b'F' => Ok(ch - b'A' + 10),
        _ => Err(syntax()),
    }
}

fn digit(ch: u16, url: bool) -> JsResult<u8> {
    let ch = u8::try_from(ch).map_err(|_| syntax())?;
    match ch {
        b'A'..=b'Z' => Ok(ch - b'A'),
        b'a'..=b'z' => Ok(ch - b'a' + 26),
        b'0'..=b'9' => Ok(ch - b'0' + 52),
        b'+' if !url => Ok(62),
        b'/' if !url => Ok(63),
        b'-' if url => Ok(62),
        b'_' if url => Ok(63),
        _ => Err(syntax()),
    }
}

/// Advance the read count only upon completing a chunk. ASCII whitespace
/// before an incomplete chunk belongs to the still-unconsumed suffix.
fn decode(
    input: &JsString,
    mode: Encoding,
    max: usize,
    mut put: impl FnMut(usize, u8),
) -> JsResult<(usize, usize)> {
    let Encoding::Base64 { url, last, .. } = mode else {
        if !input.len().is_multiple_of(2) {
            return Err(syntax());
        }
        let written = (input.len() / 2).min(max);
        let mut chars = input.iter();
        for index in 0..written {
            let a = hex(chars.next().ok_or_else(syntax)?)?;
            let b = hex(chars.next().ok_or_else(syntax)?)?;
            put(index, (a << 4) | b);
        }
        return Ok((written * 2, written));
    };
    if max == 0 {
        return Ok((0, 0));
    }
    let mut chars = input
        .iter()
        .enumerate()
        .filter(|&(_, c)| !matches!(c, 9 | 10 | 12 | 13 | 32));
    let mut chunk = [0u8; 4];
    let (mut count, mut read, mut written) = (0usize, 0usize, 0usize);
    let padded = loop {
        let Some((i, c)) = chars.next() else {
            break false;
        };
        if c == 61 {
            if count < 2 {
                return Err(syntax());
            }
            if count == 2 {
                match chars.next() {
                    Some((_, 61)) => {}
                    None if last == Last::Stop => return Ok((read, written)),
                    _ => return Err(syntax()),
                }
            }
            if chars.next().is_some() {
                return Err(syntax());
            }
            break true;
        }
        let value = digit(c, url)?;
        if (max - written == 1 && count == 2) || (max - written == 2 && count == 3) {
            return Ok((read, written));
        }
        chunk[count] = value;
        count += 1;
        if count == 4 {
            put(written, (chunk[0] << 2) | (chunk[1] >> 4));
            put(written + 1, (chunk[1] << 4) | (chunk[2] >> 2));
            put(written + 2, (chunk[2] << 6) | chunk[3]);
            written += 3;
            count = 0;
            read = i + 1;
            if written == max {
                return Ok((read, written));
            }
        }
    };
    if count != 0 {
        if !padded && last == Last::Stop {
            return Ok((read, written));
        }
        if count < 2
            || last == Last::Strict
                && (!padded
                    || (count == 2 && chunk[1] & 15 != 0)
                    || (count == 3 && chunk[2] & 3 != 0))
        {
            return Err(syntax());
        }
        put(written, (chunk[0] << 2) | (chunk[1] >> 4));
        written += 1;
        if count == 3 {
            put(written, (chunk[1] << 4) | (chunk[2] >> 2));
            written += 1;
        }
    }
    Ok((input.len(), written))
}

pub(super) fn from<const BASE64: bool>(
    _: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let (text, mode) = input::<BASE64>(args, ctx)?;
    let limit = usize::try_from(ctx.host_hooks().max_buffer_size(ctx)).unwrap_or(usize::MAX);
    let upper = if BASE64 {
        text.len().div_ceil(4) * 3
    } else {
        text.len() / 2
    };
    let mut bytes = AlignedVec::new(0);
    bytes
        .try_reserve_exact(upper.min(limit))
        .map_err(|_| too_large())?;
    let (_, n) = decode(&text, mode, usize::MAX, |i, b| {
        if i < limit {
            bytes.push(b)
        }
    })?;
    if n > limit {
        return Err(too_large());
    }
    let buf = JsArrayBuffer::from_byte_block(bytes, ctx)?;
    Ok(JsUint8Array::from_array_buffer(buf, ctx)?.into())
}

pub(super) fn set<const BASE64: bool>(
    this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let target = require_array(this, true)?;
    let (text, mode) = input::<BASE64>(args, ctx)?;
    // Option getters can resize or detach the target.
    let (_, size) = TypedArray::validate(this, Ordering::SeqCst)?;
    let (read, written) = {
        let target = target.borrow();
        let a = target.data();
        let start = a.byte_offset() as usize;
        let len = a.array_length(size) as usize;
        let mut buffer = a.viewed_array_buffer().as_buffer_mut();
        let mut output = buffer
            .bytes_with_len(size)
            .ok_or_else(|| JsNativeError::typ().with_message("Detached buffer"))?;
        match output.subslice_mut(start..start + len) {
            SliceRefMut::Slice(data) => decode(&text, mode, len, |i, b| data[i] = b)?,
            SliceRefMut::AtomicSlice(data) => {
                decode(&text, mode, len, |i, b| data[i].store(b, Ordering::Relaxed))?
            }
        }
    };
    let result = JsObject::with_object_proto(ctx.intrinsics());
    result.create_data_property_or_throw(js_string!("read"), read, ctx)?;
    result.create_data_property_or_throw(js_string!("written"), written, ctx)?;
    Ok(result.into())
}

fn encode(bytes: impl ExactSizeIterator<Item = u8>, mode: Encoding) -> JsResult<JsValue> {
    let len = bytes.len();
    let mut out = Vec::new();
    match mode {
        Encoding::Hex => {
            out.try_reserve_exact(len.checked_mul(2).ok_or_else(too_large)?)
                .map_err(|_| too_large())?;
            for byte in bytes {
                out.push(HEX[(byte >> 4) as usize]);
                out.push(HEX[(byte & 15) as usize]);
            }
        }
        Encoding::Base64 { url, omit, .. } => {
            let alphabet = if url { URL } else { STANDARD };
            out.try_reserve_exact(len.div_ceil(3).checked_mul(4).ok_or_else(too_large)?)
                .map_err(|_| too_large())?;
            let mut bits = 0;
            let mut value = 0u16;
            for byte in bytes {
                value = (value << 8) | u16::from(byte);
                bits += 8;
                while bits >= 6 {
                    bits -= 6;
                    out.push(alphabet[((value >> bits) & 63) as usize]);
                }
            }
            if bits != 0 {
                out.push(alphabet[((value << (6 - bits)) & 63) as usize]);
                if !omit {
                    while !out.len().is_multiple_of(4) {
                        out.push(b'=')
                    }
                }
            }
        }
    }
    Ok(JsString::from(boa_string::JsStr::latin1(&out)).into())
}

pub(super) fn to<const BASE64: bool>(
    this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let array = require_array(this, false)?;
    let mode = encoding::<BASE64>(args.get_or_undefined(0), false, ctx)?;
    let (_, size) = TypedArray::validate(this, Ordering::SeqCst)?;
    let array = array.borrow();
    let a = array.data();
    let start = a.byte_offset() as usize;
    let end = start + a.array_length(size) as usize;
    let buffer = a.viewed_array_buffer().as_buffer();
    let bytes = buffer
        .bytes_with_len(size)
        .ok_or_else(|| JsNativeError::typ().with_message("Detached buffer"))?;
    match bytes.subslice(start..end) {
        SliceRef::Slice(data) => encode(data.iter().copied(), mode),
        SliceRef::AtomicSlice(data) => encode(data.iter().map(|b| b.load(Ordering::Relaxed)), mode),
    }
}
