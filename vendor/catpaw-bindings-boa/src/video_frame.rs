//! Checked packed and planar media conversion for the CPU canvas renderer.
use super::media_data;
use super::*;
const MAX_BYTES: usize = 64 * 1024 * 1024;

pub(super) fn api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    const KEY: &str = "[[VideoFrame]]";
    if let Some(value) = rt.builtins.borrow().get(KEY).and_then(JsValue::as_object) {
        return Ok(value);
    }
    let tools = media_data::api(ctx)?.get(js_string!("tools"), ctx)?;
    let render = function(
        ctx,
        NativeFunction::from_fn_ptr(convert),
        "renderFrame",
        15,
        false,
    );
    let canvas = canvas_codec(ctx);
    let api = extension_call(
        ctx,
        include_str!("extensions/video-frame.js"),
        &[tools, canvas, render.into()],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    rt.builtins.borrow_mut().insert(KEY, api.clone().into());
    Ok(api)
}

#[derive(Clone, Copy, Default)]
struct Plane {
    offset: usize,
    stride: usize,
}
impl Plane {
    /// Validate the last accessed row and column using the actual input
    /// length. Padding after the last accessed sample is never read.
    fn covers(self, n: usize, width: usize, height: usize, bpp: usize) -> bool {
        let Some(row) = width.checked_mul(bpp) else {
            return false;
        };
        row <= self.stride
            && self
                .stride
                .checked_mul(height - 1)
                .and_then(|v| v.checked_add(self.offset))
                .and_then(|v| v.checked_add(row))
                .is_some_and(|end| end <= n)
    }
    fn at(self, x: usize, y: usize, bpp: usize) -> usize {
        self.offset + x * bpp + y * self.stride
    }
}

fn gamut(rgb: [f32; 3], p3: bool, target: bool, linear: bool) -> [f32; 3] {
    if p3 == target && !linear {
        return rgb;
    }
    let decode = |v: f32| {
        if linear {
            v
        } else if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let encode = |v: f32| {
        if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    let [r, g, b] = rgb.map(decode);
    let converted = if p3 == target {
        [r, g, b]
    } else if target {
        [
            0.822462 * r + 0.177538 * g,
            0.033194 * r + 0.966806 * g,
            0.017083 * r + 0.072397 * g + 0.91052 * b,
        ]
    } else {
        [
            1.22494 * r - 0.22494 * g,
            -0.042057 * r + 1.042057 * g,
            -0.019638 * r - 0.078636 * g + 1.098274 * b,
        ]
    };
    converted.map(encode)
}

fn as_byte(v: f32) -> u8 {
    (v * 255.0).round() as u8
}

fn convert(_: &JsValue, args: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    let object = |i| arg(args, i).as_object().ok_or_else(illegal_invocation);
    let num = |i| {
        arg(args, i)
            .as_i32()
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(illegal_invocation)
    };
    let name = |i| {
        arg(args, i)
            .as_string()
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default()
    };
    let a = object(0)?;
    let b = object(1)?;
    if JsObject::equals(&a, &b) {
        return Err(illegal_invocation());
    }
    let input = JsArrayBuffer::from_object(a)?;
    let output = JsArrayBuffer::from_object(b)?;
    let fmt = name(2);
    let dest = name(3);
    let (left, top, w, h) = (num(4)?, num(5)?, num(6)?, num(7)?);
    let turns = num(8)?;
    let mirror = arg(args, 9).to_boolean();
    let (matrix, full) = (name(10), arg(args, 11).to_boolean());
    let p3 = name(12) == "smpte432";
    let space = name(14);
    let linear = space != "raw" && name(13) == "linear";
    let target = if space == "raw" {
        p3
    } else {
        space == "display-p3"
    };
    let source = input.data().ok_or_else(illegal_invocation)?;
    let mut out = output.data_mut().ok_or_else(illegal_invocation)?;
    let width = left.checked_add(w).ok_or_else(illegal_invocation)?;
    let height = top.checked_add(h).ok_or_else(illegal_invocation)?;
    if w == 0
        || h == 0
        || source.len() > MAX_BYTES
        || out.len() > MAX_BYTES
        || w.checked_mul(h).and_then(|n| n.checked_mul(4)) != Some(out.len())
        || !matches!(turns, 0 | 90 | 180 | 270)
        || !matches!(dest.as_str(), "RGBA" | "RGBX" | "BGRA" | "BGRX")
    {
        return Err(illegal_invocation());
    }
    let rgb = matches!(fmt.as_str(), "RGBA" | "RGBX" | "BGRA" | "BGRX");
    let nv = fmt == "NV12";
    let alpha = fmt.contains('A');
    let bits = if fmt.ends_with("P10") {
        10
    } else if fmt.ends_with("P12") {
        12
    } else {
        8
    };
    let unit = if bits > 8 { 2 } else { 1 };
    let sx = if fmt.starts_with("I444") { 1 } else { 2 };
    let sy = if nv || fmt.starts_with("I420") { 2 } else { 1 };
    let planes = if rgb {
        1
    } else if nv {
        2
    } else if alpha {
        4
    } else {
        3
    };
    let mut defs = [Plane::default(); 4];
    for (i, plane) in defs.iter_mut().enumerate().take(planes) {
        let offset = num(15 + i * 2)?;
        let stride = num(16 + i * 2)?;
        *plane = Plane { offset, stride };
        let chroma = i == 1 || i == 2;
        let (pw, ph) = if chroma {
            (width.div_ceil(sx), height.div_ceil(sy))
        } else {
            (width, height)
        };
        let step = if rgb {
            4
        } else if nv && chroma {
            2
        } else {
            unit
        };
        if !plane.covers(source.len(), pw, ph, step) {
            return Err(illegal_invocation());
        }
    }
    let (kr, kb) = match matrix.as_str() {
        "bt470bg" | "smpte170m" => (0.299, 0.114),
        "bt2020-ncl" => (0.2627, 0.0593),
        _ => (0.2126, 0.0722),
    };
    let max = ((1u32 << bits) - 1) as f32;
    let scale = (1u32 << (bits - 8)) as f32;
    let (zero, range, delta) = if full {
        (0., max, max)
    } else {
        (16. * scale, 219. * scale, 224. * scale)
    };
    let sample = |k: usize, x: usize, y: usize| {
        let pos = defs[k].at(x, y, unit);
        if unit == 1 {
            f32::from(source[pos])
        } else {
            f32::from(u16::from_le_bytes([source[pos], source[pos + 1]]))
        }
    };
    let red = if fmt.starts_with('B') { 2 } else { 0 };
    let r = if dest.starts_with('B') { 2 } else { 0 };
    let opaque = dest.ends_with('X');
    for j in 0..h {
        for i in 0..w {
            let (x, y) = (left + i, top + j);
            let (color, opacity) = if rgb {
                let p = defs[0].at(x, y, 4);
                let bytes = &source[p..p + 4];
                let c = [bytes[red], bytes[1], bytes[2 - red]].map(|v| f32::from(v) / 255.);
                (c, if alpha { bytes[3] } else { 255 })
            } else {
                let (u, v) = if nv {
                    let pos = defs[1].at(x / 2, y / 2, 2);
                    (f32::from(source[pos]), f32::from(source[pos + 1]))
                } else {
                    (sample(1, x / sx, y / sy), sample(2, x / sx, y / sy))
                };
                let luma = (sample(0, x, y) - zero) / range;
                let b = luma + 2. * (1. - kb) * (u - 128. * scale) / delta;
                let red = luma + 2. * (1. - kr) * (v - 128. * scale) / delta;
                let green = (luma - kr * red - kb * b) / (1. - kr - kb);
                (
                    [red, green, b],
                    if alpha {
                        as_byte(sample(3, x, y) / max)
                    } else {
                        255
                    },
                )
            };
            let c = gamut(color, p3, target, linear).map(as_byte);
            let (mut dx, dy, pitch) = match turns {
                90 => (h - 1 - j, i, h),
                180 => (w - 1 - i, h - 1 - j, w),
                270 => (j, w - 1 - i, h),
                _ => (i, j, w),
            };
            if mirror {
                dx = pitch - 1 - dx;
            }
            let position = 4 * (dy * pitch + dx);
            out[position..position + 4].copy_from_slice(&[
                c[r],
                c[1],
                c[2 - r],
                if opaque { 255 } else { opacity },
            ]);
        }
    }
    Ok(JsValue::undefined())
}
