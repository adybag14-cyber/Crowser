//! Straight-alpha half-float storage for precision canvases. Coverage still
//! comes from tiny-skia, including its path rasterization and clip masks.
//! Keep the ordinary pixmap as the 8-bit presentation of the same surface.
use super::{BlendMode, Canvas2d, ColorSpace, Pixmap, convert_rgb};
use float16::f16;

type Pixel = [f16; 4];

#[derive(Debug)]
pub struct FloatImage {
    pixels: Vec<Pixel>,
    width: usize,
}

pub(super) enum Samples<'a> {
    Solid([f32; 4]),
    Repeated(&'a FloatImage),
    Gradient(&'a super::Style),
    Image(&'a FloatImage, i32, i32),
}

impl<'a> Samples<'a> {
    pub fn from_style(
        style: &'a super::Style,
        solid: Option<[f32; 4]>,
        identity: bool,
    ) -> Option<Self> {
        use super::Style;
        match style {
            Style::Color(_) => solid.map(Self::Solid),
            Style::Pattern {
                precise: Some(img),
                matrix,
                ..
            } if identity && matrix.get().is_identity() => Some(Self::Repeated(img)),
            Style::Linear { .. } if identity => Some(Self::Gradient(style)),
            Style::Radial { x0, x1, y0, y1, .. } if identity && x0 == x1 && y0 == y1 => {
                Some(Self::Gradient(style))
            }
            _ => None,
        }
    }
}

// Interpolate in the canvas color space at device-pixel centers. Other
// gradient geometries and transformed patterns use the raster shader.
fn gradient_pixel(style: &super::Style, x: f32, y: f32) -> [f32; 4] {
    use super::Style;
    let (offset, stops) = match style {
        Style::Linear {
            x0,
            y0,
            x1,
            y1,
            stops,
        } => {
            let (dx, dy) = (x1 - x0, y1 - y0);
            (((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy), stops)
        }
        Style::Radial {
            x0,
            y0,
            r0,
            r1,
            stops,
            ..
        } => (((x - x0).hypot(y - y0) - r0) / (r1 - r0), stops),
        _ => return [0.; 4],
    };
    if !offset.is_finite() || stops.is_empty() {
        return [0.; 4];
    }
    let at = stops.partition_point(|(o, _)| *o <= offset);
    let (a, lo) = stops[at.saturating_sub(1)];
    let (b, hi) = stops[at.min(stops.len() - 1)];
    let t = if b == a {
        0.
    } else {
        ((offset - a) / (b - a)).clamp(0., 1.)
    };
    let mix = |a: f32, b: f32| a + (b - a) * t;
    [
        mix(lo.red(), hi.red()),
        mix(lo.green(), hi.green()),
        mix(lo.blue(), hi.blue()),
        mix(lo.alpha(), hi.alpha()),
    ]
}

fn from_bitmap(image: &Pixmap) -> Vec<Pixel> {
    image
        .pixels()
        .iter()
        .map(|p| {
            let v = p.demultiply();
            [v.red(), v.green(), v.blue(), v.alpha()].map(|x| f16::from_f32(f32::from(x) / 255.))
        })
        .collect()
}

impl Canvas2d {
    pub(super) fn float_pixels(&mut self) -> &mut [Pixel] {
        self.half.get_or_insert_with(|| from_bitmap(&self.pixmap))
    }

    pub fn float_snapshot(&self, dest: ColorSpace) -> Option<FloatImage> {
        let mut pixels = self
            .half
            .clone()
            .unwrap_or_else(|| from_bitmap(self.pixmap()));
        if self.raster_space != dest {
            for p in &mut pixels {
                let rgb = convert_rgb(
                    std::array::from_fn(|i| p[i].to_f32()),
                    self.raster_space,
                    dest,
                );
                p[..3].copy_from_slice(&rgb.map(f16::from_f32));
            }
        }
        Some(FloatImage {
            pixels,
            width: self.width() as usize,
        })
    }

    pub fn half_data(&self, x: i32, y: i32, w: u32, h: u32) -> Option<Vec<u8>> {
        let pixels = self.half.as_ref()?;
        let mut result = vec![0; w as usize * h as usize * 8];
        let (width, height) = (i64::from(self.width()), i64::from(self.height()));
        for j in 0..h {
            let y = i64::from(y) + i64::from(j);
            if !(0..height).contains(&y) {
                continue;
            }
            for i in 0..w {
                let x = i64::from(x) + i64::from(i);
                if !(0..width).contains(&x) {
                    continue;
                }
                let start = (j * w + i) as usize * 8;
                let p = pixels[(y * width + x) as usize];
                for (dst, value) in result[start..start + 8].chunks_exact_mut(2).zip(p) {
                    dst.copy_from_slice(&value.to_ne_bytes());
                }
            }
        }
        Some(result)
    }

    pub fn write_pixels(&mut self, data: &[u8], w: u32, h: u32, x: i32, y: i32) {
        if !self.float16 {
            return self.put_image_data(data, w, h, x, y);
        }
        let (width, height) = (i64::from(self.width()), i64::from(self.height()));
        let alpha = self.state.alpha;
        let mut preview = Vec::with_capacity(data.len() / 2);
        let pixels = self.float_pixels();
        for (n, raw) in data.chunks_exact(8).enumerate() {
            let mut sample: Pixel =
                std::array::from_fn(|k| f16::from_ne_bytes([raw[k * 2], raw[k * 2 + 1]]));
            sample[3] = if alpha {
                f16::from_f32(sample[3].to_f32().clamp(0., 1.))
            } else {
                f16::ONE
            };
            if sample[3] == f16::ZERO {
                sample = [f16::ZERO; 4];
            }
            let dest_x = i64::from(x) + (n % w as usize) as i64;
            let dest_y = i64::from(y) + (n / w as usize) as i64;
            if (0..width).contains(&dest_x) && (0..height).contains(&dest_y) {
                pixels[(dest_y * width + dest_x) as usize] = sample;
            }
            preview.extend(sample.map(|v| (v.to_f32().clamp(0., 1.) * 255.).round() as u8));
        }
        self.put_image_data(&preview, w, h, x, y);
    }

    pub(super) fn composite_half(
        &mut self,
        coverage: &Pixmap,
        source: Samples<'_>,
        blend: BlendMode,
        opacity: f32,
    ) {
        let width = self.width() as usize;
        let opaque = !self.state.alpha;
        for (n, (dest, mask)) in self
            .float_pixels()
            .iter_mut()
            .zip(coverage.pixels())
            .enumerate()
        {
            if mask.alpha() == 0 {
                continue;
            }
            let sample = match source {
                Samples::Solid(value) => value,
                Samples::Repeated(image) => {
                    let row = (n / width) % (image.pixels.len() / image.width);
                    image.pixels[row * image.width + (n % width) % image.width].map(f16::to_f32)
                }
                Samples::Gradient(style) => {
                    gradient_pixel(style, (n % width) as f32 + 0.5, (n / width) as f32 + 0.5)
                }
                Samples::Image(img, x, y) => {
                    let sx = (n % width) as i64 - i64::from(x);
                    let sy = (n / width) as i64 - i64::from(y);
                    if !(0..img.width as i64).contains(&sx)
                        || !(0..(img.pixels.len() / img.width) as i64).contains(&sy)
                    {
                        continue;
                    }
                    img.pixels[sy as usize * img.width + sx as usize].map(f16::to_f32)
                }
            };
            let sa = sample[3].clamp(0., 1.) * opacity;
            let da = dest[3].to_f32();
            let coverage = f32::from(mask.alpha()) / 255.;
            let (src, back) = match blend {
                BlendMode::Source => (sa, 0.),
                BlendMode::SourceOver | BlendMode::Multiply => (sa, da * (1. - sa)),
                BlendMode::DestinationOver => (sa * (1. - da), da),
                BlendMode::Plus => (sa, da),
                _ => unreachable!("checked by caller"),
            };
            let (s, d) = (src * coverage, back * coverage + da * (1. - coverage));
            let a = if opaque { 1. } else { (s + d).clamp(0., 1.) };
            for i in 0..3 {
                dest[i] = if a == 0. {
                    f16::ZERO
                } else {
                    let back = dest[i].to_f32();
                    let src = if blend == BlendMode::Multiply {
                        sample[i] * (1. - da + da * back)
                    } else {
                        sample[i]
                    };
                    f16::from_f32((src * s + back * d) / a)
                };
            }
            dest[3] = f16::from_f32(a);
        }
    }
}
