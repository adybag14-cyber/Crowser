//! JPEG XL codestreams and containers. Limit decoder storage before
//! reading the stream. Only completed keyframes reach the painter.
use super::{IMAGE_BYTES, MAX_FRAMES, Sequence, bytes_for, pixmap_with_alpha};
use catpaw_paint::tiny_skia::Pixmap;
use jxl_oxide::{AllocTracker, EnumColourEncoding, JxlImage, Moxcms, RenderingIntent};
use std::sync::Arc;

pub(super) fn matches(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\xff\x0a") || bytes.starts_with(b"\0\0\0\x0cJXL \r\n\x87\n")
}

fn load(bytes: &[u8], edge: u32) -> Option<JxlImage> {
    if bytes.len() > IMAGE_BYTES {
        return None;
    }
    let mut image = JxlImage::builder()
        .alloc_tracker(AllocTracker::with_limit(IMAGE_BYTES))
        .read(bytes)
        .ok()?;
    let (w, h) = (image.width(), image.height());
    if !image.is_loading_done()
        || image.num_loaded_keyframes() == 0
        || w == 0
        || h == 0
        || w > edge
        || h > edge
        || bytes_for(w, h)? > IMAGE_BYTES
    {
        return None;
    }
    image.set_cms(Moxcms);
    image.request_color_encoding(EnumColourEncoding::srgb(RenderingIntent::Relative));
    if image.pixel_format().has_black() {
        return None;
    }
    Some(image)
}

pub(super) fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let image = load(bytes, 16384)?;
    Some((image.width(), image.height()))
}

fn frame(image: &JxlImage, n: usize) -> Option<(Pixmap, u32)> {
    let render = image.render_frame(n).ok()?;
    let mut stream = render.stream();
    let (w, h, channels) = (stream.width(), stream.height(), stream.channels() as usize);
    if w != image.width() || h != image.height() || !(1..=4).contains(&channels) {
        return None;
    }
    let mut out = vec![0u8; bytes_for(w, h)?];
    if channels == 4 {
        if stream.write_to_buffer(&mut out) != out.len() {
            return None;
        }
    } else {
        let mut row = vec![0u8; w as usize * channels];
        for pixels in out.chunks_exact_mut(w as usize * 4) {
            if stream.write_to_buffer(&mut row) != row.len() {
                return None;
            }
            for (dest, src) in pixels.chunks_exact_mut(4).zip(row.chunks_exact(channels)) {
                let rgba = match src {
                    &[l] => [l, l, l, 255],
                    &[l, a] => [l, l, l, a],
                    &[r, g, b] => [r, g, b, 255],
                    _ => return None,
                };
                dest.copy_from_slice(&rgba);
            }
        }
    }
    let rgba = image::RgbaImage::from_raw(w, h, out)?;
    let associated = image
        .image_header()
        .metadata
        .ec_info
        .iter()
        .find_map(|channel| channel.alpha_associated())
        .unwrap_or(false);
    Some((pixmap_with_alpha(rgba, associated)?, render.duration()))
}

pub(super) fn still(bytes: &[u8], edge: u32) -> Option<Pixmap> {
    frame(&load(bytes, edge)?, 0).map(|v| v.0)
}

pub(super) fn timed(bytes: &[u8], edge: u32, start: f64, budget: usize) -> Option<Sequence> {
    let image = load(bytes, edge)?;
    let frames = image.num_loaded_keyframes();
    let needed = bytes_for(image.width(), image.height())?.checked_mul(frames)?;
    if needed > budget || frames > MAX_FRAMES {
        return None;
    }
    let header = image.image_header().metadata.animation.as_ref();
    let (scale, plays) = if let Some(h) = header {
        if h.tps_numerator == 0 || h.tps_denominator == 0 {
            return None;
        }
        (
            1000.0 * f64::from(h.tps_denominator) / f64::from(h.tps_numerator),
            (h.num_loops > 0).then_some(h.num_loops),
        )
    } else {
        (1.0, Some(1))
    };
    let mut out = Sequence {
        frames: Vec::with_capacity(frames),
        poster: None,
        start,
        period: 0.,
        plays,
        bytes: needed,
    };
    for index in 0..frames {
        let (pixels, ticks) = frame(&image, index)?;
        out.period += (scale * f64::from(ticks)).max(1.);
        out.frames.push((out.period, Arc::new(pixels)));
    }
    Some(out)
}
