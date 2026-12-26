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
            self.paint_image_layer(
                style,
                image,
                origin,
                area,
                layer!(background_size),
                layer!(background_repeat),
                layer!(background_position_x),
                layer!(background_position_y),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_image_layer(
        &mut self,
        style: &ComputedValues,
        image: &Image,
        origin: Rect,
        area: Rect,
        size: &style::values::computed::BackgroundSize,
        repeat: &style::values::computed::BackgroundRepeat,
        position_x: &LengthPercentage,
        position_y: &LengthPercentage,
    ) {
        let Some(area) = self.intersect_clip(area) else {
            return;
        };
        if origin.width <= 0. || origin.height <= 0. || self.off_output(area) {
            return;
        }
        let source = match image {
            Image::Url(url) => url.url().and_then(|url| (self.background)(url.as_str())),
            _ => None,
        };
        let (iw, ih, ratio) = match &source {
            Some(BackgroundImage::Raster(pix)) => (
                Some(pix.width() as f32 * self.scale),
                Some(pix.height() as f32 * self.scale),
                Some(pix.width() as f32 / pix.height() as f32),
            ),
            Some(BackgroundImage::Vector {
                width,
                height,
                ratio,
                ..
            }) => (
                width.map(|v| v * self.scale),
                height.map(|v| v * self.scale),
                *ratio,
            ),
            None if matches!(image, Image::Gradient(_)) => (None, None, None),
            None => return,
        };
        // CSS Images 3 §4.3. Natural dimensions and a natural aspect
        // ratio are independent. A viewBox alone supplies only the ratio.
        let fit = |cover: bool| {
            let Some(r) = ratio else {
                return (origin.width, origin.height);
            };
            if (origin.width / origin.height > r) == cover {
                (origin.width, origin.width / r)
            } else {
                (origin.height * r, origin.height)
            }
        };
        let (mut w, mut h) = match size {
            BackgroundSize::Contain => fit(false),
            BackgroundSize::Cover => fit(true),
            BackgroundSize::ExplicitSize { width, height } => {
                let mut w = match width {
                    LengthPercentageOrAuto::Auto => None,
                    LengthPercentageOrAuto::LengthPercentage(v) => {
                        Some(used(&v.0, origin.width, self.scale))
                    }
                };
                let mut h = match height {
                    LengthPercentageOrAuto::Auto => None,
                    LengthPercentageOrAuto::LengthPercentage(v) => {
                        Some(used(&v.0, origin.height, self.scale))
                    }
                };
                if w.is_none() && h.is_none() {
                    (w, h) = (iw, ih);
                }
                match (w, h) {
                    (Some(w), Some(h)) => (w, h),
                    (Some(w), None) => (w, ratio.map(|r| w / r).or(ih).unwrap_or(origin.height)),
                    (None, Some(h)) => (ratio.map(|r| h * r).or(iw).unwrap_or(origin.width), h),
                    _ => fit(false),
                }
            }
        };
        if !w.is_finite() || !h.is_finite() || w <= 0. || h <= 0. {
            return;
        }
        let round_x = repeat.0 == BackgroundRepeatKeyword::Round;
        let round_y = repeat.1 == BackgroundRepeatKeyword::Round;
        if round_x {
            w = origin.width / (origin.width / w).round().max(1.);
        }
        if round_y {
            h = origin.height / (origin.height / h).round().max(1.);
        }
        if let (Some(r), BackgroundSize::ExplicitSize { width, height }) = (ratio, size) {
            if round_x && !round_y && matches!(height, LengthPercentageOrAuto::Auto) {
                h = w / r;
            } else if round_y && !round_x && matches!(width, LengthPercentageOrAuto::Auto) {
                w = h * r;
            }
        }
        let x = origin.x + used(position_x, origin.width - w, self.scale);
        let y = origin.y + used(position_y, origin.height - h, self.scale);
        let (px, py) = (w.round().max(1.) as u32, h.round().max(1.) as u32);
        let src = match (source, image) {
            (Some(BackgroundImage::Raster(pix)), _) => Some(pix),
            (Some(BackgroundImage::Vector { render, .. }), _) => {
                render(w / self.scale, h / self.scale, px, py).map(Rc::new)
            }
            (_, Image::Gradient(g)) => gradient_image(g, style, px, py, self.scale).map(Rc::new),
            _ => None,
        };
        let Some(src) = src else { return };

        // A space repeat distributes complete tiles evenly. If there is
        // room for just one, the authored position takes effect.
        let offsets = |mode, start: f32, span: f32, size: f32, normal: f32, lo: f32, hi: f32| {
            if mode != BackgroundRepeatKeyword::Space {
                return vec![normal];
            }
            let count = (span / size).floor();
            if count < 2. {
                return vec![normal];
            }
            let stride = (span - size) / (count - 1.);
            if !stride.is_finite() || stride <= 0. {
                return vec![normal];
            }
            let first = ((lo - start - size) / stride).ceil().max(0.) as usize;
            let last = ((hi - start) / stride).floor().min(count - 1.) as usize;
            // At most one distinct tile origin per output pixel is visible
            // for subpixel steps, even in an enormous offscreen container.
            let mut points = Vec::new();
            let mut n = first;
            while n <= last {
                let pos = start + n as f32 * stride;
                points.push(pos);
                let next = (((pos.round() + 0.5 - start) / stride).ceil() as usize)
                    .max(n.saturating_add(1));
                if next <= n || points.len() > ((hi - lo).max(0.) as usize).saturating_add(3) {
                    break;
                }
                n = next;
            }
            points
        };
        let xs = offsets(
            repeat.0,
            origin.x,
            origin.width,
            w,
            x,
            area.x.max(0.),
            area.right().min(self.pixmap.width() as f32),
        );
        let ys = offsets(
            repeat.1,
            origin.y,
            origin.height,
            h,
            y,
            area.y.max(0.),
            area.bottom().min(self.pixmap.height() as f32),
        );
        let once = |r| {
            matches!(
                r,
                BackgroundRepeatKeyword::NoRepeat | BackgroundRepeatKeyword::Space
            )
        };
        for &x in &xs {
            for &y in &ys {
                let mut tile = area;
                if once(repeat.0) {
                    let right = tile.right().min(x + w);
                    tile.x = tile.x.max(x);
                    tile.width = right - tile.x;
                }
                if once(repeat.1) {
                    let bottom = tile.bottom().min(y + h);
                    tile.y = tile.y.max(y);
                    tile.height = bottom - tile.y;
                }
                if tile.width <= 0. || tile.height <= 0. {
                    continue;
                }
                let rect = snap(tile);
                let Some(target) =
                    tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)
                else {
                    continue;
                };
                let transform = Transform::from_translate(x.round(), y.round())
                    .pre_scale(w / src.width() as f32, h / src.height() as f32);
                let shader = tiny_skia::Pattern::new(
                    src.as_ref().as_ref(),
                    if once(repeat.0) && once(repeat.1) {
                        SpreadMode::Pad
                    } else {
                        SpreadMode::Repeat
                    },
                    geometry::sampling(style),
                    1.,
                    transform,
                );
                self.pixmap.fill_rect(
                    target,
                    &Paint {
                        shader,
                        anti_alias: false,
                        ..Default::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }
    }

    /// Accumulate mask coverage from back to front. All colours in tiny-skia
    /// are premultiplied, so luminance already includes source alpha.
    pub(super) fn apply_masks(&mut self, id: BoxId, surface: &mut Pixmap) {
        use style::computed_values::{
            mask_composite::single_value::T as Operation, mask_mode::single_value::T as Mode,
            mask_origin::single_value::T as Origin,
        };
        let tree = self.tree;
        let style = &tree.get(id).style;
        let layers = style.get_svg();
        let fixed = tree.fixed_ancestor(id).is_some();
        let border = snap(self.to_output(tree.border_box(id), fixed));
        let padding = snap(self.to_output(tree.padding_box(id), fixed));
        let content = snap(self.to_output(tree.content_box(id), fixed));
        let (width, height) = (surface.width(), surface.height());
        let Some(mut source) = Pixmap::new(width, height) else {
            return;
        };
        let mut coverage = vec![0u8; width as usize * height as usize];
        let images = &layers.mask_image.0;
        for (i, image) in images.iter().enumerate().rev() {
            macro_rules! layer {
                ($field:ident) => {
                    &layers.$field.0[i % layers.$field.0.len()]
                };
            }
            let origin = match *layer!(mask_origin) {
                Origin::PaddingBox => padding,
                Origin::ContentBox => content,
                _ => border,
            };
            let area = match *layer!(mask_clip) {
                BackgroundClip::PaddingBox => padding,
                BackgroundClip::ContentBox => content,
                _ => border,
            };
            source.fill(tiny_skia::Color::TRANSPARENT);
            std::mem::swap(&mut source, self.pixmap);
            if !matches!(image, Image::None) {
                self.paint_image_layer(
                    style,
                    image,
                    origin,
                    area,
                    layer!(mask_size),
                    layer!(mask_repeat),
                    layer!(mask_position_x),
                    layer!(mask_position_y),
                );
            }
            std::mem::swap(&mut source, self.pixmap);
            let lum = matches!(*layer!(mask_mode), Mode::Luminance);
            let op = *layer!(mask_composite);
            for (dest, pixel) in coverage.iter_mut().zip(source.data().chunks_exact(4)) {
                let a = if lum {
                    (2126 * u32::from(pixel[0])
                        + 7152 * u32::from(pixel[1])
                        + 722 * u32::from(pixel[2])
                        + 5000)
                        / 10000
                } else {
                    u32::from(pixel[3])
                };
                let b = u32::from(*dest);
                let both = (a * b + 127) / 255;
                *dest = if i == images.len() - 1 {
                    a
                } else {
                    match op {
                        Operation::Add => a + b - both,
                        Operation::Subtract => a - both,
                        Operation::Intersect => both,
                        Operation::Exclude => a + b - 2 * both,
                    }
                } as u8;
            }
        }
        for (pixel, a) in surface.data_mut().chunks_exact_mut(4).zip(coverage) {
            for ch in pixel {
                *ch = ((u16::from(*ch) * u16::from(a) + 127) / 255) as u8;
            }
        }
    }
}
