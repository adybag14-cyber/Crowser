//! Bounded bitmap decoding and time-based selection of animated images.
//! Decoders supply composited, full-canvas frames. A stalled or advancing
//! page clock never needs a background timer just to hold an image open.
use catpaw_paint::tiny_skia::{ColorU8, IntSize, Pixmap};
use image::{AnimationDecoder, ImageDecoder, ImageFormat, Limits, metadata::LoopCount};
use std::{io::Cursor, sync::Arc};

#[path = "apng.rs"]
mod apng;
#[path = "jpegxl.rs"]
mod jpegxl;
#[path = "png_color.rs"]
mod png_color;
#[path = "progressive_png.rs"]
mod progressive_png;
pub(crate) fn preview(bytes: &[u8], edge: u32, budget: usize) -> Option<Pixmap> {
    progressive_png::decode(bytes, edge, budget)
}

pub fn extra_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if jpegxl::matches(bytes) {
        return jpegxl::dimensions(bytes);
    }
    None
}

pub(crate) const IMAGE_BYTES: usize = 64 * 1024 * 1024;
const ANIMATION_BYTES: usize = 32 * 1024 * 1024;
const MAX_FRAMES: usize = 256;

fn limits(max_dimension: u32) -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(max_dimension);
    limits.max_image_height = Some(max_dimension);
    limits.max_alloc = Some(IMAGE_BYTES as u64);
    limits
}

fn bytes_for(width: u32, height: u32) -> Option<usize> {
    (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)
}

/// The decoder already owns an RGBA byte array. Premultiply alpha there
/// and hand it to the painter without allocating another full bitmap.
fn pixmap(rgba: image::RgbaImage) -> Option<Pixmap> {
    pixmap_with_alpha(rgba, false)
}

fn pixmap_with_alpha(rgba: image::RgbaImage, associated: bool) -> Option<Pixmap> {
    let size = IntSize::from_wh(rgba.width(), rgba.height())?;
    let mut data = rgba.into_raw();
    for p in data.chunks_exact_mut(4) {
        if associated {
            // The source components already include alpha. Clamp values
            // outside the premultiplied range after color conversion.
            let a = p[3];
            for channel in &mut p[..3] {
                *channel = (*channel).min(a)
            }
        } else if p[3] != 255 {
            let color = ColorU8::from_rgba(p[0], p[1], p[2], p[3]).premultiply();
            p[0] = color.red();
            p[1] = color.green();
            p[2] = color.blue();
        }
    }
    Pixmap::from_vec(data, size)
}

pub fn still(bytes: &[u8], max_dimension: u32) -> Option<Pixmap> {
    if jpegxl::matches(bytes) {
        return jpegxl::still(bytes, max_dimension);
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut budget = limits(max_dimension);
    reader.limits(budget.clone());
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    if bytes_for(width, height)? > IMAGE_BYTES {
        return None;
    }
    budget.reserve(decoder.total_bytes()).ok()?;
    decoder.set_limits(budget).ok()?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut bitmap = image::DynamicImage::from_decoder(decoder).ok()?;
    bitmap.apply_orientation(orientation);
    let mut rgba = bitmap.into_rgba8();
    if let Some(profile) = png_color::transform(bytes) {
        profile.apply(&mut rgba)
    }
    pixmap(rgba)
}

pub(crate) struct Sequence {
    frames: Vec<(f64, Arc<Pixmap>)>,
    poster: Option<Arc<Pixmap>>,
    start: f64,
    period: f64,
    plays: Option<u32>,
    pub(crate) bytes: usize,
}

impl Sequence {
    fn collect<'a>(decoder: impl AnimationDecoder<'a>, start: f64, budget: usize) -> Option<Self> {
        let plays = match decoder.loop_count() {
            LoopCount::Infinite => None,
            LoopCount::Finite(n) => Some(n.get()),
        };
        let mut period = 0.0;
        let mut frames = Vec::new();
        let mut used = 0usize;
        let mut size = None;
        for frame in decoder.into_frames() {
            let frame = frame.ok()?;
            if frames.len() >= MAX_FRAMES {
                return None;
            }
            let (w, h) = frame.buffer().dimensions();
            if *size.get_or_insert((w, h)) != (w, h) {
                return None;
            }
            used = used.checked_add(bytes_for(w, h)?)?;
            if used > budget {
                return None;
            }
            let (num, den) = frame.delay().numer_denom_ms();
            let ms = f64::from(num) / f64::from(den.max(1));
            // Extremely short delays are treated as a regular animation
            // tick, as in the common web image playback convention.
            period += if ms < 11.0 { 100.0 } else { ms };
            frames.push((period, Arc::new(pixmap(frame.into_buffer())?)));
        }
        if frames.is_empty() {
            return None;
        }
        Some(Self {
            frames,
            poster: None,
            start,
            period,
            plays,
            bytes: used,
        })
    }

    fn frame(&self, now: f64) -> &Arc<Pixmap> {
        let elapsed = (now - self.start).max(0.);
        if self
            .plays
            .is_some_and(|n| elapsed >= self.period * f64::from(n))
        {
            return &self.frames[self.frames.len() - 1].1;
        }
        let point = elapsed % self.period;
        let index = self.frames.partition_point(|(end, _)| *end <= point);
        &self.frames[index.min(self.frames.len() - 1)].1
    }

    pub(crate) fn at(&self, now: f64) -> Arc<Pixmap> {
        self.frame(now).clone()
    }
    pub(crate) fn first(&self) -> Arc<Pixmap> {
        self.poster
            .clone()
            .unwrap_or_else(|| self.frames[0].1.clone())
    }
}

/// Check the chunk headers only. The PNG decoder checks their CRC,
/// ordering and contents. The compositor processes disposal and blending.
fn animated_png(bytes: &[u8]) -> Option<bool> {
    let mut animated = false;
    let mut uses_default = false;
    let mut chunks = bytes.get(8..).unwrap_or_default();
    while let Some(header) = chunks.get(..8) {
        match &header[4..] {
            b"acTL" => animated = true,
            b"fcTL" => uses_default = true,
            b"IDAT" => return animated.then_some(!uses_default),
            b"IEND" => return None,
            _ => {}
        }
        let n = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let Some(rest) = n.checked_add(12).and_then(|offset| chunks.get(offset..)) else {
            return None;
        };
        chunks = rest;
    }
    None
}

pub(crate) fn animation(bytes: &[u8], now: f64, budget: usize, edge: u32) -> Option<Sequence> {
    let budget = budget.min(ANIMATION_BYTES);
    if jpegxl::matches(bytes) {
        return jpegxl::timed(bytes, edge, now, budget);
    }
    if budget < 8 {
        return None;
    }
    let cursor = Cursor::new(bytes);
    let valid = |(w, h): (u32, u32)| bytes_for(w, h).is_some_and(|n| n > 0 && n <= budget / 2);
    match image::guess_format(bytes).ok()? {
        ImageFormat::Png => {
            let poster = animated_png(bytes)?;
            apng::read(bytes, edge, budget, now, poster)
        }
        ImageFormat::Gif => {
            let mut decoder = image::codecs::gif::GifDecoder::new(cursor).ok()?;
            decoder.set_limits(limits(edge)).ok()?;
            if !valid(decoder.dimensions()) {
                return None;
            }
            Sequence::collect(decoder, now, budget)
        }
        ImageFormat::WebP
            if bytes.get(12..16) == Some(b"VP8X") && bytes.get(20).is_some_and(|v| v & 2 != 0) =>
        {
            let mut decoder = image::codecs::webp::WebPDecoder::new(cursor).ok()?;
            decoder.set_limits(limits(edge)).ok()?;
            if !valid(decoder.dimensions()) || !decoder.has_animation() {
                return None;
            }
            Sequence::collect(decoder, now, budget)
        }
        _ => None,
    }
}

pub fn displayed(bytes: &[u8], elapsed: f64, edge: u32) -> Option<Arc<Pixmap>> {
    if let Some(frames) = animation(bytes, 0.0, ANIMATION_BYTES, edge) {
        return Some(frames.at(elapsed));
    }
    still(bytes, edge)
        .or_else(|| preview(bytes, edge, IMAGE_BYTES))
        .map(Arc::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_selects_a_frame_and_keeps_the_final_picture() {
        let one = Arc::new(Pixmap::new(1, 1).unwrap());
        let two = Arc::new(Pixmap::new(1, 1).unwrap());
        let mut seq = Sequence {
            poster: None,
            frames: vec![(125., one.clone()), (200., two.clone())],
            start: 80.,
            period: 200.,
            plays: Some(2),
            bytes: 8,
        };
        for time in [0., 80., 204., 280., 404.] {
            assert!(Arc::ptr_eq(&seq.at(time), &one));
        }
        for time in [205., 279., 405., 479., 480., 900.] {
            assert!(Arc::ptr_eq(&seq.at(time), &two));
        }
        seq.plays = None;
        assert!(Arc::ptr_eq(&seq.at(480.), &one));
    }

    #[test]
    fn associated_alpha_is_applied_once_even_for_gray_and_transparent_pixels() {
        let rgba = image::RgbaImage::from_raw(
            3,
            1,
            vec![100, 50, 0, 127, 64, 64, 64, 128, 255, 255, 255, 0],
        )
        .unwrap();
        let output = pixmap_with_alpha(rgba, true).unwrap();
        assert_eq!(
            output.data(),
            &[100, 50, 0, 127, 64, 64, 64, 128, 0, 0, 0, 0]
        );
    }

    #[test]
    fn premultiplies_transparent_images_without_copying_the_frame() {
        let img =
            image::RgbaImage::from_raw(2, 1, vec![200, 100, 50, 0, 250, 120, 40, 128]).unwrap();
        let original = img.as_ptr();
        let output = pixmap(img).unwrap();
        assert_eq!(output.data().as_ptr(), original);
        assert_eq!(output.data(), &[0, 0, 0, 0, 125, 60, 20, 128]);
        assert_eq!(animated_png(&[255; 16]), None);
    }
}
