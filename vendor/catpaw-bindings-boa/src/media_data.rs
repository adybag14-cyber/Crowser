//! Lazy media data objects and codec control interfaces. The page-facing wrapper validates Web IDL
//! inputs and owns each handle. PCM conversion is bounded and checks both
//! actual buffer sizes before reading or writing samples.
use super::*;

pub(super) const NAMES: &[&str] = &[
    "EncodedAudioChunk",
    "EncodedVideoChunk",
    "AudioData",
    "VideoColorSpace",
    "AudioDecoder",
    "AudioEncoder",
    "VideoDecoder",
    "VideoEncoder",
    "ImageDecoder",
    "ImageTrack",
    "ImageTrackList",
    "MediaStream",
    "MediaStreamTrack",
    "MediaStreamTrackEvent",
    "RTCRtpSender",
    "RTCRtpReceiver",
    "RTCRtpTransceiver",
    "RTCTrackEvent",
    "RTCDTMFSender",
    "RTCStatsReport",
    "RTCPeerConnection",
    "RTCDataChannel",
    "RTCDataChannelEvent",
    "RTCIceCandidate",
    "RTCSessionDescription",
    "RTCError",
    "RTCErrorEvent",
    "RTCPeerConnectionIceEvent",
    "RTCPeerConnectionIceErrorEvent",
    "RTCDTMFToneChangeEvent",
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
    let expand = function(
        ctx,
        NativeFunction::from_fn_ptr(expand_pcm),
        "expandPCM",
        2,
        false,
    );
    let secure = with_cx(ctx, |cx| {
        <catpaw_web::Web as catpaw_web::generated::WindowOrWorkerGlobalScopeImpl>::is_secure_context(cx)
    }).map_err(|err|exception_to_js(err,ctx))?;
    let api = extension_call(
        ctx,
        include_str!("extensions/media-data.js"),
        &[
            copy.into(),
            check.into(),
            expand.into(),
            secure.into(),
            (rt.realm.get() == Realm::Window).into(),
        ],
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

// AudioData has no packed s24 or companded formats. Expand s24 to
// left-aligned signed 32-bit PCM and G.711 code words to linear s16.
fn expand_pcm(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let input =
        JsArrayBuffer::from_object(arg(args, 0).as_object().ok_or_else(illegal_invocation)?)?;
    let codec = arg(args, 1).as_string().ok_or_else(illegal_invocation)?;
    let packed = codec == js_string!("pcm-s24");
    let alaw = codec == js_string!("alaw");
    if !packed && !alaw && codec != js_string!("ulaw") {
        return Err(illegal_invocation());
    }
    let bytes = input.data().ok_or_else(illegal_invocation)?;
    let (width, stride) = if packed { (3, 4) } else { (1, 2) };
    let len = bytes.len() / width;
    if !bytes.len().is_multiple_of(width) || len > MAX_BYTES / stride {
        return Err(type_error("Invalid PCM packet size"));
    }
    let mut out = Vec::with_capacity(len * stride);
    if packed {
        for sample in bytes.chunks_exact(3) {
            let n = i32::from_le_bytes([0, sample[0], sample[1], sample[2]]);
            out.extend_from_slice(&n.to_ne_bytes());
        }
    } else {
        for &code in bytes.iter() {
            let word = if alaw { code ^ 0x55 } else { !code };
            let segment = (word >> 4) & 7;
            let quant = i16::from(word & 15);
            let value = if alaw {
                let step = (quant << 4) + 8;
                if segment == 0 {
                    step
                } else {
                    (step + 256) << (segment - 1)
                }
            } else {
                (((quant << 3) + 132) << segment) - 132
            };
            let negative = (word & 128 != 0) != alaw;
            out.extend_from_slice(&(if negative { -value } else { value }).to_ne_bytes());
        }
    }
    drop(bytes);
    ArrayBufferData(out).into_js(ctx)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_tracks_clone_and_reuse_unnegotiated_senders() {
        let url = url::Url::parse("https://example.org/").unwrap();
        let mut page =
            crate::BoaPage::new(Rc::new(PageState::new(url, Default::default()))).unwrap();
        let result = page
            .eval(
                r#"
            const ctx = new AudioContext();
            const stream = ctx.createMediaStreamDestination().stream;
            const [track] = stream.getAudioTracks();
            const clone = stream.clone();
            const pc = new RTCPeerConnection();
            const transceiver = pc.addTransceiver("audio", {direction:"recvonly"});
            const sender = pc.addTrack(track, stream);
            const sending = transceiver.direction === "sendrecv";
            pc.removeTrack(sender);
            track.stop();
            sending && sender === transceiver.sender && sender.track === null &&
                transceiver.direction === "recvonly" && !stream.active && clone.active &&
                clone.getAudioTracks()[0].id !== track.id &&
                ctx.createMediaStreamSource(clone).mediaStream === clone
        "#,
            )
            .unwrap();
        assert!(matches!(result, Value::Bool(true)));
    }
}
