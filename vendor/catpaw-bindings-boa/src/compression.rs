//! Streaming compression for the page and worker TransformStream adapters.
//! A codec owns only native state. A chunk is copied before calling any
//! controller method, which can synchronously detach or replace its input.
use super::*;
use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use std::io::{self, Write};

const OUTPUT_LIMIT: usize = 64 * 1024 * 1024;
const BLOCK: usize = 16384;

struct Output(AlignedVec<u8>);

impl Default for Output {
    fn default() -> Self {
        Self(AlignedVec::new(0))
    }
}

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > OUTPUT_LIMIT - self.0.len() {
            return Err(io::Error::other("Output chunk exceeds decoded body limit"));
        }
        self.0
            .try_reserve(bytes.len())
            .map_err(|_| io::Error::other("Cannot reserve output bytes"))?;
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

enum Flate {
    Encoder(Compress),
    Decoder(Decompress),
}

impl Flate {
    fn positions(&self) -> (u64, u64) {
        match self {
            Self::Encoder(state) => (state.total_in(), state.total_out()),
            Self::Decoder(state) => (state.total_in(), state.total_out()),
        }
    }

    fn transform(
        &mut self,
        mut input: &[u8],
        finish: bool,
        done: &mut bool,
        output: &mut Output,
    ) -> bool {
        if *done {
            return input.is_empty();
        }
        if input.is_empty() && !finish {
            return true;
        }
        let mut bytes = [0; BLOCK];
        loop {
            let (read, written) = self.positions();
            let status = match self {
                Self::Encoder(state) => state
                    .compress(
                        input,
                        &mut bytes,
                        if finish {
                            FlushCompress::Finish
                        } else {
                            FlushCompress::None
                        },
                    )
                    .ok(),
                Self::Decoder(state) => state
                    .decompress(
                        input,
                        &mut bytes,
                        if finish {
                            FlushDecompress::Finish
                        } else {
                            FlushDecompress::None
                        },
                    )
                    .ok(),
            };
            let (r, w) = self.positions();
            let consumed = (r - read) as usize;
            let produced = (w - written) as usize;
            if output.write_all(&bytes[..produced]).is_err() {
                return false;
            }
            input = &input[consumed..];
            match status {
                None => return false,
                Some(Status::StreamEnd) => {
                    *done = true;
                    // A second gzip member or bytes following a completed
                    // zlib or raw DEFLATE stream are invalid input.
                    return input.is_empty();
                }
                Some(_) if consumed == 0 && produced == 0 => return !finish && input.is_empty(),
                _ if !finish && input.is_empty() && produced < BLOCK => return true,
                _ => {}
            }
        }
    }
}

enum Processor {
    Flate(Flate, bool),
    BrotliEncode(Box<brotli::CompressorWriter<Output>>),
    BrotliDecode(Box<brotli::DecompressorWriter<Output>>),
}

impl Processor {
    fn new(format: &str, decode: bool) -> JsResult<Self> {
        let mode = Compression::default();
        Ok(match (format, decode) {
            ("gzip", false) => Self::Flate(Flate::Encoder(Compress::new_gzip(mode, 15)), false),
            ("gzip", true) => Self::Flate(Flate::Decoder(Decompress::new_gzip(15)), false),
            ("deflate" | "deflate-raw", false) => Self::Flate(
                Flate::Encoder(Compress::new(mode, format == "deflate")),
                false,
            ),
            ("deflate" | "deflate-raw", true) => {
                Self::Flate(Flate::Decoder(Decompress::new(format == "deflate")), false)
            }
            ("brotli", false) => Self::BrotliEncode(Box::new(brotli::CompressorWriter::new(
                Output::default(),
                BLOCK,
                5,
                22,
            ))),
            ("brotli", true) => {
                let mut writer = brotli::DecompressorWriter::new(Output::default(), BLOCK);
                // Accept the RFC 7932 window range. The optional large-window
                // extension is outside the browser compression format.
                writer.set_parameter(
                    brotli_decompressor::BrotliDecoderParameter::BROTLI_DECODER_PARAM_LARGE_WINDOW,
                    0,
                );
                Self::BrotliDecode(Box::new(writer))
            }
            _ => return Err(type_error("Unknown compression format")),
        })
    }

    fn process(self, chunk: &[u8], finish: bool) -> (Option<Self>, Output, bool) {
        match self {
            Self::Flate(mut state, mut done) => {
                let mut output = Output::default();
                let ok = state.transform(chunk, finish, &mut done, &mut output);
                (Some(Self::Flate(state, done)), output, ok)
            }
            Self::BrotliEncode(mut writer) => {
                if finish {
                    return match (*writer).finish() {
                        Ok(output) => (None, output, true),
                        Err(_) => (None, Output::default(), false),
                    };
                }
                let ok = writer.write_all(chunk).is_ok();
                let output = std::mem::take(writer.get_mut());
                (Some(Self::BrotliEncode(writer)), output, ok)
            }
            Self::BrotliDecode(mut writer) => {
                let ok = if finish {
                    writer.close().is_ok()
                } else {
                    chunk.is_empty() || writer.write(chunk).is_ok_and(|n| n == chunk.len())
                };
                let output = std::mem::take(writer.get_mut());
                (Some(Self::BrotliDecode(writer)), output, ok)
            }
        }
    }
}

#[derive(Trace, Finalize, JsData)]
struct Stream {
    #[unsafe_ignore_trace]
    codec: RefCell<Option<Processor>>,
}

fn start(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let format = string_from_js(arg(args, 0), ctx)?;
    let codec = Processor::new(&format, arg(args, 1).to_boolean())?;
    Ok(JsObject::from_proto_and_data(
        None,
        Stream {
            codec: RefCell::new(Some(codec)),
        },
    )
    .into())
}

fn step(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let handle = arg(args, 0).as_object().ok_or_else(illegal_invocation)?;
    let finish = arg(args, 1).to_boolean();
    let bytes = if finish {
        Vec::new()
    } else {
        buffer_from_js(arg(args, 2), ctx)?
    };
    let (output, ok) = {
        let stream = handle
            .downcast_ref::<Stream>()
            .ok_or_else(illegal_invocation)?;
        let codec = stream
            .codec
            .take()
            .ok_or_else(|| type_error("Codec is closed"))?;
        let (state, output, ok) = codec.process(&bytes, finish);
        if !finish && ok {
            stream.codec.replace(state);
        }
        (output, ok)
    };
    let data = if output.0.is_empty() {
        JsValue::undefined()
    } else {
        let buffer = JsArrayBuffer::from_byte_block(output.0, ctx)?;
        JsUint8Array::from_array_buffer(buffer, ctx)?.into()
    };
    Ok(JsArray::from_iter([data, JsValue::from(ok)], ctx).into())
}

pub(super) fn constructor(ctx: &mut Context, key: &'static str) -> JsResult<JsValue> {
    let start = function(
        ctx,
        NativeFunction::from_fn_ptr(start),
        "startCodec",
        2,
        false,
    );
    let step = function(
        ctx,
        NativeFunction::from_fn_ptr(step),
        "processChunk",
        3,
        false,
    );
    let exports = extension_call(
        ctx,
        include_str!("extensions/compression.js"),
        &[start.into(), step.into()],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    let rt = runtime(ctx);
    for name in ["CompressionStream", "DecompressionStream"] {
        let object = exports.get(JsString::from(name), ctx)?;
        rt.builtins.borrow_mut().entry(name).or_insert(object);
    }
    let value = rt
        .builtins
        .borrow()
        .get(key)
        .cloned()
        .ok_or_else(illegal_invocation)?;
    Ok(value)
}
