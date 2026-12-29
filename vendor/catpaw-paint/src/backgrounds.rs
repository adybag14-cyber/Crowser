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

/// Translate a painting or positioning rectangle into the scroller's
/// overflow area. Painting is clipped to the visible padding box.
pub(super) fn local_rect(rect: Rect, port: Rect, scroll: Rect, clip: bool) -> Rect {
    let left = scroll.x + rect.x - port.x;
    let top = scroll.y + rect.y - port.y;
    let right = scroll.right() + rect.right() - port.right();
    let bottom = scroll.bottom() + rect.bottom() - port.bottom();
    let (x, y, r, b) = if clip {
        (
            left.max(port.x),
            top.max(port.y),
            right.min(port.right()),
            bottom.min(port.bottom()),
        )
    } else {
        (left, top, right, bottom)
    };
    Rect::new(x, y, (r - x).max(0.), (b - y).max(0.))
}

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

use style::color::mix::{ColorInterpolationMethod, ColorMixItem, mix_many};
use style::values::computed::AngleOrPercentage;
use style::values::generics::color::ColorMixFlags;
use style::values::generics::image::{Circle, Ellipse, EndingShape, ShapeExtent};

/// Resolve implicit positions before clipping. Stops outside the painted
/// interval still affect interpolation at both edges.
struct Ramp {
    stops: Vec<(f32, Color)>,
    repeat: bool,
}

impl Ramp {
    fn new<T>(
        items: &[GradientItem<style::values::computed::Color, T>],
        style: &ComputedValues,
        method: ColorInterpolationMethod,
        flags: GradientFlags,
        position: impl Fn(&T) -> f32,
    ) -> Option<Self> {
        let current = style.clone_color();
        let mut stops = Vec::new();
        let mut hint = None;
        let mut last = f32::NEG_INFINITY;
        let mut fixed = 0;
        for item in items {
            let (c, p) = match item {
                GradientItem::SimpleColorStop(c) => (c, None),
                GradientItem::ComplexColorStop { color, position: p } => (color, Some(position(p))),
                GradientItem::InterpolationHint(p) => {
                    hint = Some(position(p));
                    continue;
                }
            };
            let p = if stops.is_empty() {
                Some(p.unwrap_or(0.))
            } else {
                p
            };
            let p = p.map(|v| {
                last = last.max(v);
                last
            });
            stops.push((p, c.resolve_to_absolute(&current), hint.take()));
        }
        let count = stops.len();
        stops.last_mut()?.0.get_or_insert(last.max(1.));
        for i in 1..count {
            let Some(end) = stops[i].0 else {
                continue;
            };
            let start = stops[fixed].0?;
            for j in fixed + 1..i {
                stops[j].0 = Some(start + (end - start) * (j - fixed) as f32 / (i - fixed) as f32);
            }
            fixed = i;
        }
        let to_rgba = |v: &AbsoluteColor| {
            let Rgba([r, g, b, a]) = Rgba::from_style(v);
            Color::from_rgba(
                r.clamp(0., 1.),
                g.clamp(0., 1.),
                b.clamp(0., 1.),
                a.clamp(0., 1.),
            )
            .unwrap_or(Color::TRANSPARENT)
        };
        let mut result = vec![(stops[0].0?, to_rgba(&stops[0].1))];
        // Bound the extra samples per gradient, independent of image size.
        // Stylo owns hue direction, missing components and premultiplication.
        let samples = (8192 / count).clamp(1, 512);
        for pair in stops.windows(2) {
            let (lo, a, _) = pair[0];
            let (hi, b, hint) = pair[1];
            let (lo, hi) = (lo?, hi?);
            let range = hi - lo;
            if range > 0. && (method.space != ColorSpace::Srgb || hint.is_some()) {
                let midpoint = hint
                    .map(|p| ((p - lo) / range).clamp(0., 1.))
                    .unwrap_or(0.5);
                let exponent = 0.5_f32.ln() / midpoint.ln();
                for i in 1..samples {
                    let f = i as f32 / samples as f32;
                    let t = if midpoint == 1. { 0. } else { f.powf(exponent) };
                    let mixed = mix_many(
                        method,
                        [ColorMixItem::new(a, 1. - t), ColorMixItem::new(b, t)],
                        ColorMixFlags::empty(),
                    );
                    result.push((lo + f * range, to_rgba(&mixed)));
                }
            }
            result.push((hi, to_rgba(&b)));
        }
        if count == 1 {
            result.push((1., result[0].1));
        }
        Some(Self {
            stops: result,
            repeat: flags.contains(GradientFlags::REPEATING),
        })
    }

    fn skia(&self) -> Option<Vec<GradientStop>> {
        if self.repeat || self.stops.first()?.0 < 0. || self.stops.last()?.0 > 1. {
            return None;
        }
        Some(
            self.stops
                .iter()
                .map(|&(p, c)| GradientStop::new(p, c))
                .collect(),
        )
    }

    fn sample(&self, mut p: f32) -> [u8; 4] {
        let first = self.stops[0];
        let last = self.stops[self.stops.len() - 1];
        if self.repeat && last.0 > first.0 {
            p = first.0 + (p - first.0).rem_euclid(last.0 - first.0);
        }
        let rgba = |c: Color| {
            let c = c.premultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        };
        let i = self.stops.partition_point(|(v, _)| *v <= p);
        let c = if i == 0 {
            rgba(first.1)
        } else if i == self.stops.len() {
            rgba(last.1)
        } else {
            let (lo, a) = self.stops[i - 1];
            let (hi, b) = self.stops[i];
            let (a, b) = (rgba(a), rgba(b));
            let t = (p - lo) / (hi - lo);
            std::array::from_fn(|j| a[j] + (b[j] - a[j]) * t)
        };
        c.map(|v| (255. * v).round() as u8)
    }

    fn paint(&self, w: u32, h: u32, coordinate: impl Fn(f32, f32) -> f32) -> Option<Pixmap> {
        let mut image = Pixmap::new(w, h)?;
        for (y, row) in image
            .data_mut()
            .chunks_exact_mut(4 * w as usize)
            .enumerate()
        {
            for (x, dst) in row.chunks_exact_mut(4).enumerate() {
                dst.copy_from_slice(&self.sample(coordinate(x as f32 + 0.5, y as f32 + 0.5)));
            }
        }
        Some(image)
    }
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
    let shader = match g {
        Gradient::Linear {
            direction,
            items,
            flags,
            color_interpolation_method,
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
            let ramp = Ramp::new(items, style, *color_interpolation_method, *flags, |p| {
                used(p, len, scale) / len
            })?;
            let Some(stops) = ramp.skia() else {
                return ramp.paint(w, h, |u, v| {
                    0.5 + ((u - width * 0.5) * x + (v - height * 0.5) * y) / len
                });
            };
            LinearGradient::new(
                Point::from_xy((width - x * len) / 2., (height - y * len) / 2.),
                Point::from_xy((width + x * len) / 2., (height + y * len) / 2.),
                stops,
                SpreadMode::Pad,
                Transform::identity(),
            )?
        }
        Gradient::Radial {
            shape,
            items,
            position,
            flags,
            color_interpolation_method,
            ..
        } => {
            let x = used(&position.horizontal, width, scale);
            let y = used(&position.vertical, height, scale);
            let extent = |e: ShapeExtent, circle: bool| {
                use ShapeExtent::*;
                let closest = matches!(e, ClosestCorner | ClosestSide | Contain);
                let choose = if closest { f32::min } else { f32::max };
                let dx = choose(x.abs(), (width - x).abs());
                let dy = choose(y.abs(), (height - y).abs());
                let corner = matches!(e, ClosestCorner | FarthestCorner | Cover);
                if circle {
                    let r = if corner { dx.hypot(dy) } else { choose(dx, dy) };
                    (r, r)
                } else if corner {
                    (dx * std::f32::consts::SQRT_2, dy * std::f32::consts::SQRT_2)
                } else {
                    (dx, dy)
                }
            };
            let (rx, ry) = match shape {
                EndingShape::Circle(Circle::Radius(r)) => {
                    let px = r.0.px() * scale;
                    (px, px)
                }
                EndingShape::Circle(Circle::Extent(e)) => extent(*e, true),
                EndingShape::Ellipse(Ellipse::Radii(a, b)) => {
                    (used(&a.0, width, scale), used(&b.0, height, scale))
                }
                EndingShape::Ellipse(Ellipse::Extent(e)) => extent(*e, false),
            };
            let r = rx.max(0.0001);
            let ramp = Ramp::new(items, style, *color_interpolation_method, *flags, |p| {
                used(p, r, scale) / r
            })?;
            if rx <= 0. || ry <= 0. {
                return ramp.paint(w, h, |_, _| f32::MAX);
            }
            let Some(stops) = ramp.skia() else {
                return ramp.paint(w, h, |u, v| ((u - x) / rx).hypot((v - y) / ry));
            };
            let center = Point::from_xy(x, y);
            let ratio = ry / rx;
            tiny_skia::RadialGradient::new(
                center,
                0.,
                center,
                r,
                stops,
                SpreadMode::Pad,
                Transform::from_row(1., 0., 0., ratio, 0., y * (1. - ratio)),
            )?
        }
        Gradient::Conic {
            angle,
            position,
            items,
            flags,
            color_interpolation_method,
        } => {
            use std::f32::consts::TAU;
            let x = used(&position.horizontal, width, scale);
            let y = used(&position.vertical, height, scale);
            let start = angle.radians();
            let ramp = Ramp::new(
                items,
                style,
                *color_interpolation_method,
                *flags,
                |p| match p {
                    AngleOrPercentage::Percentage(p) => p.0,
                    AngleOrPercentage::Angle(a) => a.radians() / TAU,
                },
            )?;
            return ramp.paint(w, h, |u, v| {
                ((u - x).atan2(y - v) - start).rem_euclid(TAU) / TAU
            });
        }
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

enum LayerTarget {
    Canvas(Rect),
    Box(BoxId, Option<Rect>),
}

impl Painter<'_> {
    pub(super) fn background_layers(
        &mut self,
        owner: BoxId,
        style: &ComputedValues,
        border: Rect,
        padding: Rect,
        content: Rect,
        scrolled: Option<Rect>,
    ) {
        self.layers(
            style,
            border,
            padding,
            content,
            LayerTarget::Box(owner, scrolled),
        )
    }

    pub(super) fn canvas_layers(
        &mut self,
        style: &ComputedValues,
        border: Rect,
        padding: Rect,
        content: Rect,
        area: Rect,
    ) {
        self.layers(style, border, padding, content, LayerTarget::Canvas(area))
    }

    fn layers(
        &mut self,
        style: &ComputedValues,
        border: Rect,
        padding: Rect,
        content: Rect,
        target: LayerTarget,
    ) {
        let (scrolled, canvas) = match target {
            LayerTarget::Box(_, scroll) => (scroll, None),
            LayerTarget::Canvas(area) => (None, Some(area)),
        };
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
            let (origin, area) = if let Some(scroll) = scrolled
                && matches!(
                    *layer!(background_attachment),
                    style::computed_values::background_attachment::single_value::T::Local
                ) {
                (
                    local_rect(origin, padding, scroll, false),
                    local_rect(area, padding, scroll, true),
                )
            } else {
                (origin, area)
            };
            let origin = if matches!(
                *layer!(background_attachment),
                style::computed_values::background_attachment::single_value::T::Fixed
            ) && match target {
                LayerTarget::Canvas(_) => true,
                LayerTarget::Box(owner, _) => !self.tree.inside_transform(owner),
            } {
                let view = self.tree.viewport();
                self.to_output(Rect::new(0., 0., view.width, view.height), true)
            } else {
                origin
            };
            self.paint_image_layer(
                style,
                image,
                origin,
                canvas.unwrap_or(area),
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
        // The canvas is painted even when an empty document has a
        // zero-height root. Natural or explicitly sized tiles can still
        // cover the viewport. Test the resolved tile size below.
        if origin.width < 0. || origin.height < 0. || self.off_output(area) {
            return;
        }
        // Stylo has already discarded unsupported MIME types, resolved
        // density against the device and selected the first matching item.
        let (image, density) = match image {
            Image::ImageSet(set) => {
                let Some(candidate) = set.items.get(set.selected_index) else {
                    return;
                };
                let dppx = candidate.resolution.dppx();
                if !dppx.is_finite() || dppx <= 0. {
                    return;
                }
                (&candidate.image, dppx)
            }
            _ => (image, 1.),
        };
        let source = match image {
            Image::Url(url) => url.url().and_then(|url| (self.background)(url.as_str())),
            _ => None,
        };
        let (iw, ih, ratio) = match &source {
            Some(BackgroundImage::Raster(pix)) => (
                Some(pix.width() as f32 * self.scale / density),
                Some(pix.height() as f32 * self.scale / density),
                Some(pix.width() as f32 / pix.height() as f32),
            ),
            Some(BackgroundImage::Vector {
                width,
                height,
                ratio,
                ..
            }) => (
                width.map(|v| v * self.scale / density),
                height.map(|v| v * self.scale / density),
                *ratio,
            ),
            None if matches!(image, Image::Gradient(_) | Image::Image(_)) => (None, None, None),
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
        if !w.is_finite() || !h.is_finite() || w <= 0. || h <= 0. {
            return;
        }
        let x = origin.x + used(position_x, origin.width - w, self.scale);
        let y = origin.y + used(position_y, origin.height - h, self.scale);
        let (px, py) = (w.round().max(1.) as u32, h.round().max(1.) as u32);
        let src = match (source, image) {
            (Some(BackgroundImage::Raster(pix)), _) => Some(pix),
            (Some(BackgroundImage::Vector { render, .. }), _) => {
                render(w / self.scale, h / self.scale, px, py).map(Rc::new)
            }
            (_, Image::Image(color)) => {
                let [r, g, b, a] =
                    Rgba::from_style(&color.resolve_to_absolute(&style.clone_color())).0;
                let mut pixel = Pixmap::new(1, 1).expect("single pixel");
                pixel.fill(
                    Color::from_rgba(
                        r.clamp(0., 1.),
                        g.clamp(0., 1.),
                        b.clamp(0., 1.),
                        a.clamp(0., 1.),
                    )
                    .unwrap_or(Color::TRANSPARENT),
                );
                Some(Rc::new(pixel))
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
                Origin::ContentBox | Origin::FillBox => content,
                _ => border,
            };
            let area = match *layer!(mask_clip) {
                BackgroundClip::NoClip => Rect::new(0., 0., width as f32, height as f32),
                BackgroundClip::PaddingBox => padding,
                BackgroundClip::ContentBox | BackgroundClip::FillBox => content,
                _ => border,
            };
            source.fill(tiny_skia::Color::TRANSPARENT);
            let vector = if let Image::Url(url) = image {
                url.resource_reference()
                    .and_then(|u| self.svg_effect(u, "mask"))
            } else {
                None
            };
            if let Some(ref effect) = vector {
                self.draw_fragment(&mut source, border, effect, "mask");
            } else if !matches!(image, Image::None) {
                std::mem::swap(&mut source, self.pixmap);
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
                std::mem::swap(&mut source, self.pixmap);
            }
            let lum = vector.is_none() && matches!(*layer!(mask_mode), Mode::Luminance);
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
