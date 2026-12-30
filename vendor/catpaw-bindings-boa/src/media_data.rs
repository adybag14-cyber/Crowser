//! Lazy WebCodecs data objects. The page-facing wrapper validates Web IDL
//! inputs and owns each handle. PCM conversion is bounded and checks both
//! actual buffer sizes before reading or writing samples.
use super::*;

pub(super) const NAMES: &[&str] = &[
    "EncodedAudioChunk",
    "EncodedVideoChunk",
    "AudioData",
    "VideoColorSpace",
];
const MAX_BYTES: usize = 64 * 1024 * 1024;

pub(super) fn api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    const KEY: &str = "[[MediaResources]]";
    if let Some(value) = rt.builtins.borrow().get(KEY).and_then(JsValue::as_object) {
        return Ok(value);
    }
    let check = NativeFunction::from_copy_closure(|_, args, _| {
        Ok(arg(args, 0)
            .as_object()
            .and_then(|o| JsArrayBuffer::from_object(o).ok())
            .is_some_and(|b| b.can_transfer_to_message())
            .into())
    })
    .to_js_function(ctx.realm());
    let copy = function(
        ctx,
        NativeFunction::from_fn_ptr(copy_samples),
        "convert",
        9,
        false,
    );
    let api = extension_call(
        ctx,
        include_str!("extensions/media-data.js"),
        &[copy.into(), check.into()],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    rt.builtins.borrow_mut().insert(KEY, api.clone().into());
    Ok(api)
}

/// The ordinary structured clone path must not pay to compile the media
/// bindings until it encounters a media object.
pub(crate) fn bridge(ctx: &mut Context) -> JsValue {
    NativeFunction::from_copy_closure(|_, args, ctx| {
        let provider = if arg(args, 1)
            .as_string()
            .is_some_and(|s| s == js_string!("VideoFrame"))
        {
            super::video_frame::api(ctx)?
        } else {
            api(ctx)?
        };
        let codec = provider
            .get(js_string!("codec"), ctx)?
            .as_callable()
            .ok_or_else(illegal_invocation)?;
        codec.call(&JsValue::undefined(), args, ctx)
    })
    .to_js_function(ctx.realm())
    .into()
}

fn width(format: usize) -> usize {
    [1, 2, 4, 4][format & 3]
}

// Integer PCM uses the full signed range with a bias of 128 for U8.
// Preserve the original bits when only the order of samples changes.
fn convert_sample(src: &[u8], from: usize, dst: &mut [u8], to: usize) {
    if from == to {
        dst.copy_from_slice(src);
        return;
    }
    // Map both endpoints to -1 and +1. Signed integer formats have
    // one more value below zero than above it.
    let range = |v: f64, half: f64| if v < 0.0 { half } else { half - 1.0 };
    let sample = |v: f64, half: f64| v / range(v, half);
    let value = match from {
        0 => sample(f64::from(src[0]) - 128.0, 128.0),
        1 => sample(f64::from(i16::from_ne_bytes([src[0], src[1]])), 32768.0),
        2 => sample(
            f64::from(i32::from_ne_bytes([src[0], src[1], src[2], src[3]])),
            2147483648.0,
        ),
        _ => f64::from(f32::from_ne_bytes([src[0], src[1], src[2], src[3]])),
    };
    // Rust's integer casts saturate. Treat NaN as silence in integer formats.
    match to {
        0 => dst[0] = ((value * range(value, 128.0)) as i8 as u8) ^ 0x80,
        1 => dst.copy_from_slice(&((value * range(value, 32768.0)) as i16).to_ne_bytes()),
        2 => dst.copy_from_slice(&((value * range(value, 2147483648.0)) as i32).to_ne_bytes()),
        _ => dst.copy_from_slice(&(value as f32).to_ne_bytes()),
    }
}

fn copy_samples(_: &JsValue, args: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    let buffer = |n| arg(args, n).as_object().ok_or_else(illegal_invocation);
    let index = |n| {
        arg(args, n)
            .as_i32()
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(illegal_invocation)
    };
    let input = buffer(0)?;
    let output = buffer(1)?;
    if JsObject::equals(&input, &output) {
        return Err(illegal_invocation());
    }
    let input = JsArrayBuffer::from_object(input)?;
    let output = JsArrayBuffer::from_object(output)?;
    let from = index(2)?;
    let to = index(3)?;
    let channels = index(4)?;
    let frames = index(5)?;
    let offset = index(6)?;
    let count = index(7)?;
    let plane = index(8)?;
    if from > 7
        || to > 7
        || channels == 0
        || frames == 0
        || offset >= frames
        || count > frames - offset
        || plane >= if to >= 4 { channels } else { 1 }
    {
        return Err(illegal_invocation());
    }
    let src_size = width(from);
    let dest_size = width(to);
    let copies = if to >= 4 { 1 } else { channels };
    let size = |n: usize, c: usize, w: usize| {
        n.checked_mul(c)
            .and_then(|v| v.checked_mul(w))
            .filter(|&v| v <= MAX_BYTES)
    };
    let data = input.data().ok_or_else(illegal_invocation)?;
    let mut out = output.data_mut().ok_or_else(illegal_invocation)?;
    if Some(data.len()) != size(frames, channels, src_size)
        || Some(out.len()) != size(count, copies, dest_size)
    {
        return Err(type_error("Inconsistent sample storage"));
    }
    for (i, sample) in out.chunks_exact_mut(dest_size).enumerate() {
        let frame = offset + i / copies;
        let channel = plane + i % copies;
        let pos = (if from >= 4 {
            channel * frames + frame
        } else {
            frame * channels + channel
        }) * src_size;
        convert_sample(&data[pos..pos + src_size], from & 3, sample, to & 3);
    }
    Ok(JsValue::undefined())
}
