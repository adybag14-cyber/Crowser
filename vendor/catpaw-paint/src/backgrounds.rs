//! CSS background painting. Work from the resolved Stylo property lists,
//! repeating shorter lists per layer. Preserve the positioning area even
//! when a parent's overflow clip hides part of the painted rectangle.
use super::*;
use style::values::computed::image::{Gradient, Image, LineDirection};
use style::values::computed::{Length, LengthPercentage};
use style::values::generics::background::BackgroundSize;
use style::values::generics::image::{GradientFlags, GradientItem};
use style::values::generics::length::LengthPercentageOrAuto;
use style::values::specified::background::{BackgroundClip, BackgroundRepeatKeyword};
use style::values::specified::position::{HorizontalPositionKeyword, VerticalPositionKeyword};
use tiny_skia::{Color, GradientStop, LinearGradient, Point, SpreadMode};

pub(super) fn snap(r: Rect) -> Rect {
    let (x, y) = (r.x.round(), r.y.round());
    Rect::new(
        x,
        y,
        (r.right().round() - x).max(0.),
        (r.bottom().round() - y).max(0.),
    )
}

fn used(position: &LengthPercentage, basis: f32, scale: f32) -> f32 {
    position.resolve(Length::new(basis / scale)).px() * scale
}

fn color(value: &style::values::computed::Color, style: &ComputedValues) -> Color {
    let Rgba([r, g, b, a]) = Rgba::from_style(&value.resolve_to_absolute(&style.clone_color()));
    Color::from_rgba(
        r.clamp(0., 1.),
        g.clamp(0., 1.),
        b.clamp(0., 1.),
        a.clamp(0., 1.),
    )
    .unwrap_or(Color::TRANSPARENT)
}

fn stops(
    items: &[GradientItem<style::values::computed::Color, LengthPercentage>],
    style: &ComputedValues,
    len: f32,
    scale: f32,
) -> Vec<GradientStop> {
    let mut values = Vec::new();
    for item in items {
        match item {
            GradientItem::SimpleColorStop(c) => values.push((None, color(c, style))),
            GradientItem::ComplexColorStop { color: c, position } => {
                values.push((Some(used(position, len, scale) / len), color(c, style)))
            }
            GradientItem::InterpolationHint(_) => {}
        }
    }
    let count = values.len();
    if count < 2 {
        return Vec::new();
    }
    values[0].0.get_or_insert(0.);
    values[count - 1].0.get_or_insert(1.);
    let mut start = 0;
    let mut position = values[0].0.unwrap_or_default();
    let mut result = vec![GradientStop::new(position, values[0].1)];
    for end in 1..count {
        if let Some(next) = values[end].0 {
            let next = next.max(position);
            for (i, (_, c)) in values[start + 1..=end].iter().enumerate() {
                let t = (i + 1) as f32 / (end - start) as f32;
                result.push(GradientStop::new(position + t * (next - position), *c));
            }
            start = end;
            position = next;
        }
    }
    result
}

fn gradient_image(
    g: &Gradient,
    style: &ComputedValues,
    w: u32,
    h: u32,
    scale: f32,
) -> Option<Pixmap> {
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 16_777_216 {
        return None;
    }
    let width = w as f32;
    let height = h as f32;
    let spread = |flags: GradientFlags| {
        if flags.contains(GradientFlags::REPEATING) {
            SpreadMode::Repeat
        } else {
            SpreadMode::Pad
        }
    };
    let shader = match g {
        Gradient::Linear {
            direction,
            items,
            flags,
            ..
        } => {
            let hori = |x: HorizontalPositionKeyword| {
                if x == HorizontalPositionKeyword::Left {
                    -1.
                } else {
                    1.
                }
            };
            let vert = |y: VerticalPositionKeyword| {
                if y == VerticalPositionKeyword::Top {
                    -1.
                } else {
                    1.
                }
            };
            let (x, y) = match *direction {
                LineDirection::Angle(a) => (a.radians().sin(), -a.radians().cos()),
                LineDirection::Horizontal(x) => (hori(x), 0.),
                LineDirection::Vertical(y) => (0., vert(y)),
                LineDirection::Corner(x, y) => {
                    let d = width.hypot(height);
                    (hori(x) * height / d, vert(y) * width / d)
                }
            };
            let len = width * x.abs() + height * y.abs();
            if len <= 0. {
                return None;
            }
            LinearGradient::new(
                Point::from_xy((width - x * len) / 2., (height - y * len) / 2.),
                Point::from_xy((width + x * len) / 2., (height + y * len) / 2.),
                stops(items, style, len, scale),
                spread(*flags),
                Transform::identity(),
            )?
        }
        Gradient::Radial {
            items,
            position,
            flags,
            ..
        } => {
            let x = used(&position.horizontal, width, scale);
            let y = used(&position.vertical, height, scale);
            let r = x
                .abs()
                .max((width - x).abs())
                .hypot(y.abs().max((height - y).abs()));
            let center = Point::from_xy(x, y);
            tiny_skia::RadialGradient::new(
                center,
                0.,
                center,
                r,
                stops(items, style, r, scale),
                spread(*flags),
                Transform::identity(),
            )?
        }
        _ => return None,
    };
    let mut image = Pixmap::new(w, h)?;
    image.fill_rect(
        tiny_skia::Rect::from_xywh(0., 0., width, height)?,
        &Paint {
            shader,
            ..Default::default()
        },
        Transform::identity(),
        None,
    );
    Some(image)
}

impl Painter<'_> {
    pub(super) fn background_layers(
        &mut self,
        style: &ComputedValues,
        border: Rect,
        padding: Rect,
        content: Rect,
    ) {
        let bg = style.get_background();
        for (i, image) in bg.background_image.0.iter().enumerate().rev() {
            if matches!(image, Image::None) {
                continue;
            }
            macro_rules! layer {
                ($field:ident) => {
                    &bg.$field.0[i % bg.$field.0.len()]
                };
            }
            let origin = match *layer!(background_origin) {
                style::computed_values::background_origin::single_value::T::BorderBox => border,
                style::computed_values::background_origin::single_value::T::ContentBox => content,
                _ => padding,
            };
            let area = match *layer!(background_clip) {
                BackgroundClip::PaddingBox => padding,
                BackgroundClip::ContentBox => content,
                _ => border,
            };
            let Some(mut area) = self.intersect_clip(area) else {
                continue;
            };
            if origin.width <= 0. || origin.height <= 0. || self.off_output(area) {
                continue;
            }
            let mut src = match image {
                Image::Url(url) => url.url().and_then(|url| (self.background)(url.as_str())),
                _ => None,
            };
            if src.is_none() && !matches!(image, Image::Gradient(_)) {
                continue;
            }
            let (iw, ih) = src.as_ref().map_or((origin.width, origin.height), |s| {
                (
                    s.width() as f32 * self.scale,
                    s.height() as f32 * self.scale,
                )
            });
            let (mut w, mut h) = match layer!(background_size) {
                BackgroundSize::Contain | BackgroundSize::Cover => {
                    let kx = origin.width / iw;
                    let ky = origin.height / ih;
                    let k = if matches!(layer!(background_size), BackgroundSize::Contain) {
                        kx.min(ky)
                    } else {
                        kx.max(ky)
                    };
                    (iw * k, ih * k)
                }
                BackgroundSize::ExplicitSize { width, height } => {
                    let w = match width {
                        LengthPercentageOrAuto::Auto => None,
                        LengthPercentageOrAuto::LengthPercentage(v) => {
                            Some(used(&v.0, origin.width, self.scale))
                        }
                    };
                    let h = match height {
                        LengthPercentageOrAuto::Auto => None,
                        LengthPercentageOrAuto::LengthPercentage(v) => {
                            Some(used(&v.0, origin.height, self.scale))
                        }
                    };
                    match (w, h) {
                        (Some(w), Some(h)) => (w, h),
                        (Some(w), None) => (
                            w,
                            if src.is_some() {
                                ih * w / iw
                            } else {
                                origin.height
                            },
                        ),
                        (None, Some(h)) => (
                            if src.is_some() {
                                iw * h / ih
                            } else {
                                origin.width
                            },
                            h,
                        ),
                        _ => (iw, ih),
                    }
                }
            };
            if !w.is_finite() || !h.is_finite() || w <= 0. || h <= 0. {
                continue;
            }
            let repeat = layer!(background_repeat);
            if repeat.0 == BackgroundRepeatKeyword::Round {
                w = origin.width / (origin.width / w).round().max(1.)
            }
            if repeat.1 == BackgroundRepeatKeyword::Round {
                h = origin.height / (origin.height / h).round().max(1.)
            }
            let x = origin.x + used(layer!(background_position_x), origin.width - w, self.scale);
            let y = origin.y + used(layer!(background_position_y), origin.height - h, self.scale);
            if let Image::Gradient(g) = image {
                src = gradient_image(g, style, w.round() as u32, h.round() as u32, self.scale)
                    .map(Rc::new);
            }
            let Some(src) = src else { continue };
            if repeat.0 == BackgroundRepeatKeyword::NoRepeat {
                let right = area.right().min(x + w);
                area.x = area.x.max(x);
                area.width = right - area.x;
            }
            if repeat.1 == BackgroundRepeatKeyword::NoRepeat {
                let bottom = area.bottom().min(y + h);
                area.y = area.y.max(y);
                area.height = bottom - area.y;
            }
            if area.width <= 0. || area.height <= 0. {
                continue;
            }
            let rect = snap(area);
            let Some(target) = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)
            else {
                continue;
            };
            let transform = Transform::from_translate(x.round(), y.round())
                .pre_scale(w / src.width() as f32, h / src.height() as f32);
            let shader = tiny_skia::Pattern::new(
                src.as_ref().as_ref(),
                if repeat.0 == BackgroundRepeatKeyword::NoRepeat
                    && repeat.1 == BackgroundRepeatKeyword::NoRepeat
                {
                    SpreadMode::Pad
                } else {
                    SpreadMode::Repeat
                },
                geometry::sampling(style),
                1.,
                transform,
            );
            let paint = Paint {
                shader,
                anti_alias: false,
                ..Default::default()
            };
            self.pixmap
                .fill_rect(target, &paint, Transform::identity(), None);
        }
    }
}
