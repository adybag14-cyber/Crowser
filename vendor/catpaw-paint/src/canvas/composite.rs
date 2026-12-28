//! Render the shadow of the source, then the source itself. The shadow
//! offset is measured in output space even when the CTM is scaled.
use super::*;

pub(crate) fn blur_line(
    input: &[u8],
    out: &mut [u8],
    width: usize,
    height: usize,
    radius: usize,
    vertical: bool,
) {
    let (lines, length, stride, step) = if vertical {
        (width, height, 1, width)
    } else {
        (height, width, width, 1)
    };
    let divisor = (2 * radius + 1) as u32;
    for line in 0..lines {
        let base = line * stride;
        let mut sum: u32 = (0..radius.min(length))
            .map(|i| u32::from(input[base + i * step]))
            .sum();
        for i in 0..length {
            if i + radius < length {
                sum += u32::from(input[base + (i + radius) * step]);
            }
            out[base + i * step] = ((sum + divisor / 2) / divisor) as u8;
            if i >= radius {
                sum -= u32::from(input[base + (i - radius) * step]);
            }
        }
    }
}

pub(crate) fn colorize(target: &mut Pixmap, color: Color, sigma: f32) {
    let (w, h) = (target.width() as usize, target.height() as usize);
    let mut alpha = target
        .pixels()
        .iter()
        .map(|p| p.alpha())
        .collect::<Vec<_>>();
    if sigma > 0.0 {
        // Approximate the Gaussian by three separable box filters. Choose
        // the two adjacent odd widths with the desired combined variance.
        let ideal = (4. * sigma * sigma + 1.).sqrt();
        let low = (((ideal.floor() as usize).max(1) - 1) / 2).min(512);
        let variance = |r: usize| (r * (r + 1)) as f32;
        let high_count = ((sigma * sigma - variance(low)) / (variance(low + 1) - variance(low))
            * 3.)
            .round()
            .clamp(0., 3.) as usize;
        let mut tmp = vec![0u8; w * h];
        for pass in 0..3 {
            let radius = low + usize::from(pass < high_count);
            if radius != 0 {
                blur_line(&alpha, &mut tmp, w, h, radius, false);
                blur_line(&tmp, &mut alpha, w, h, radius, true);
            }
        }
    }
    let c = color.to_color_u8();
    for (p, a) in target.pixels_mut().iter_mut().zip(alpha) {
        let a = ((u16::from(a) * u16::from(c.alpha()) + 127) / 255) as u8;
        *p = tiny_skia::ColorU8::from_rgba(c.red(), c.green(), c.blue(), a).premultiply();
    }
}

impl Canvas2d {
    pub(super) fn composite(
        &mut self,
        samples: Option<Samples<'_>>,
        mut paint: Paint<'_>,
        matrix: Transform,
        mask: Option<Arc<Mask>>,
        mut draw: impl FnMut(&mut Pixmap, &Paint<'_>, Transform, Option<&Mask>),
    ) {
        if self.float16 {
            // Use the same geometry and clip for both color planes. More
            // complex shader, filter and compositing operations resolve to
            // the standard raster, so a stale high precision copy cannot leak.
            if let Some(source) = samples
                && self.layers.is_empty()
                && (self.state.shadow.3.alpha() == 0.
                    || (self.state.shadow.2 == 0. && matches!(source, Samples::Solid(_))))
                && (self.state.filter.is_empty() || self.state.filter == "none")
                && matches!(
                    paint.blend_mode,
                    BlendMode::SourceOver
                        | BlendMode::DestinationOver
                        | BlendMode::Plus
                        | BlendMode::Multiply
                        | BlendMode::Source
                )
                && let Some(mut coverage) = Pixmap::new(self.width(), self.height())
            {
                let mut ink = Paint {
                    anti_alias: paint.anti_alias,
                    ..Default::default()
                };
                ink.set_color(Color::WHITE);
                if paint.blend_mode == BlendMode::Source {
                    let opaque = !self.state.alpha;
                    for (i, pixel) in self.float_pixels().iter_mut().enumerate() {
                        if mask.as_ref().is_none_or(|clip| clip.data()[i] != 0) {
                            *pixel = [float16::f16::ZERO; 4];
                            if opaque {
                                pixel[3] = float16::f16::ONE;
                            }
                        }
                    }
                }
                let (dx, dy, _, shadow) = self.state.shadow;
                if let Samples::Solid(value) = source
                    && shadow.alpha() > 0.
                    && (dx != 0. || dy != 0.)
                {
                    let offset = matrix.post_translate(dx, dy);
                    draw(&mut coverage, &ink, offset, mask.as_deref());
                    let rgba = [
                        shadow.red(),
                        shadow.green(),
                        shadow.blue(),
                        shadow.alpha() * value[3],
                    ];
                    self.composite_half(
                        &coverage,
                        Samples::Solid(rgba),
                        paint.blend_mode,
                        self.state.global_alpha,
                    );
                    coverage.fill(Color::TRANSPARENT);
                }
                draw(&mut coverage, &ink, matrix, mask.as_deref());
                self.composite_half(&coverage, source, paint.blend_mode, self.state.global_alpha);
            } else {
                self.half = None;
            }
        }
        if self.state.filter.is_empty() || self.state.filter == "none" {
            return self.compose_source(paint, matrix, mask, draw);
        }
        if matrix.invert().is_none() {
            return;
        }
        let Some(mut source) = Pixmap::new(self.width(), self.height()) else {
            return;
        };
        let blend = paint.blend_mode;
        paint.blend_mode = BlendMode::SourceOver;
        draw(&mut source, &paint, matrix, None);
        crate::effects::apply(&mut source, &self.state.filter, 1.);
        paint.blend_mode = blend;
        self.compose_source(paint, Transform::identity(), mask, |dst, p, m, clip| {
            let style = PixmapPaint {
                blend_mode: p.blend_mode,
                quality: tiny_skia::FilterQuality::Nearest,
                ..Default::default()
            };
            dst.draw_pixmap(0, 0, source.as_ref(), &style, m, clip);
        });
    }

    fn compose_source(
        &mut self,
        mut paint: Paint<'_>,
        matrix: Transform,
        mask: Option<Arc<Mask>>,
        mut draw: impl FnMut(&mut Pixmap, &Paint<'_>, Transform, Option<&Mask>),
    ) {
        if matrix.invert().is_none() {
            return;
        }
        let mode = paint.blend_mode;
        let whole = matches!(
            mode,
            BlendMode::Source
                | BlendMode::SourceIn
                | BlendMode::SourceOut
                | BlendMode::DestinationIn
                | BlendMode::DestinationAtop
        );
        let (dx, dy, blur, color) = self.state.shadow;
        let shadow = color.alpha() > 0.0 && (dx != 0.0 || dy != 0.0 || blur > 0.0);
        let (w, h) = (self.width(), self.height());
        let layer_paint = PixmapPaint {
            opacity: 1.,
            blend_mode: mode,
            quality: tiny_skia::FilterQuality::Nearest,
        };
        if shadow {
            let sigma = (blur * 0.5).min(512.);
            let pad = (sigma * 3.).ceil() as u32;
            if u64::from(w + pad * 2) * u64::from(h + pad * 2) <= 24 * 1024 * 1024
                && let Some(mut layer) = Pixmap::new(w + pad * 2, h + pad * 2)
            {
                let offset = Transform::from_translate(dx + pad as f32, dy + pad as f32);
                paint.blend_mode = BlendMode::SourceOver;
                draw(&mut layer, &paint, offset.pre_concat(matrix), None);
                colorize(&mut layer, color, sigma);
                self.pixmap.draw_pixmap(
                    -(pad as i32),
                    -(pad as i32),
                    layer.as_ref(),
                    &layer_paint,
                    Transform::identity(),
                    mask.as_deref(),
                );
                paint.blend_mode = mode;
            }
        }
        if whole && let Some(mut layer) = Pixmap::new(w, h) {
            paint.blend_mode = BlendMode::SourceOver;
            draw(&mut layer, &paint, matrix, None);
            self.pixmap.draw_pixmap(
                0,
                0,
                layer.as_ref(),
                &layer_paint,
                Transform::identity(),
                mask.as_deref(),
            );
        } else {
            draw(&mut self.pixmap, &paint, matrix, mask.as_deref());
        }
        if !self.state.alpha {
            for p in self.pixmap.data_mut().chunks_exact_mut(4) {
                p[3] = 255;
            }
        }
    }
}
