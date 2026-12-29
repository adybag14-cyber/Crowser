//! CSS geometry for replaced content and per-element clip paths.
use super::*;
use style::computed_values::object_fit::T as Fit;
use style::values::computed::basic_shape::{BasicShape, ClipPath, ShapeRadius};
use style::values::computed::{Length, LengthPercentage, Position};
use style::values::generics::basic_shape::{
    FillRule as CssRule, GenericPathOrShapeFunction, ShapeBox, ShapeGeometryBox,
};
use style::values::generics::position::PositionOrAuto;

fn used(value: &LengthPercentage, base: f32, scale: f32) -> f32 {
    value.resolve(Length::new(base / scale)).px() * scale
}

fn radius(r: &ShapeRadius, at: f32, extent: f32, basis: f32, scale: f32) -> f32 {
    match r {
        ShapeRadius::Length(v) => used(&v.0, basis, scale),
        ShapeRadius::ClosestSide | ShapeRadius::ClosestCorner => at.abs().min((extent - at).abs()),
        ShapeRadius::FarthestSide | ShapeRadius::FarthestCorner => {
            at.abs().max((extent - at).abs())
        }
    }
}

fn fill(rule: CssRule) -> FillRule {
    match rule {
        CssRule::Nonzero => FillRule::Winding,
        CssRule::Evenodd => FillRule::EvenOdd,
    }
}

pub(super) fn sampling(style: &ComputedValues) -> tiny_skia::FilterQuality {
    use style::values::specified::image::ImageRendering;
    match style.clone_image_rendering() {
        ImageRendering::Pixelated | ImageRendering::CrispEdges => tiny_skia::FilterQuality::Nearest,
        _ => tiny_skia::FilterQuality::Bilinear,
    }
}

impl Painter<'_> {
    /// SVG can have a ratio without either length, or just one length
    /// and no ratio. Resolve the concrete object size before rasterizing,
    /// then place the object without stretching its natural bitmap.
    pub(super) fn paint_vector(
        &mut self,
        image: BackgroundImage,
        density: f32,
        style: &ComputedValues,
        area: Rect,
    ) {
        let BackgroundImage::Vector {
            width,
            height,
            ratio,
            render,
            ..
        } = image
        else {
            return;
        };
        if area.width <= 0. || area.height <= 0. {
            return;
        }
        let scale = self.scale / if density > 0. { density } else { 1. };
        let fit = |cover: bool| {
            let Some(r) = ratio else {
                return (area.width, area.height);
            };
            if (area.width / area.height > r) == cover {
                (area.width, area.width / r)
            } else {
                (area.height * r, area.height)
            }
        };
        let natural = match (width.map(|w| w * scale), height.map(|h| h * scale)) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => (w, ratio.map_or(area.height, |r| w / r)),
            (None, Some(h)) => (ratio.map_or(area.width, |r| h * r), h),
            (None, None) => fit(false),
        };
        let (w, h) = match style.clone_object_fit() {
            Fit::Fill => (area.width, area.height),
            Fit::None => natural,
            Fit::Contain => fit(false),
            Fit::Cover => fit(true),
            Fit::ScaleDown => {
                let contain = fit(false);
                if natural.0 <= contain.0 && natural.1 <= contain.1 {
                    natural
                } else {
                    contain
                }
            }
        };
        if w <= 0. || h <= 0. || !w.is_finite() || !h.is_finite() {
            return;
        }
        let pos = style.clone_object_position();
        let x = area.x + used(&pos.horizontal, area.width - w, self.scale);
        let y = area.y + used(&pos.vertical, area.height - h, self.scale);
        let target = backgrounds::snap(Rect::new(x, y, w, h));
        let Some(visible) = self.intersect_clip(backgrounds::snap(area)) else {
            return;
        };
        if self.off_output(target) {
            return;
        }
        if let Some(pixels) = render(
            w / self.scale,
            h / self.scale,
            target.width as u32,
            target.height as u32,
        ) {
            let saved = self.clip;
            self.clip = Some(visible);
            self.paint_bitmap(&pixels, target, sampling(style));
            self.clip = saved;
        }
    }

    pub(super) fn paint_replaced(&mut self, bitmap: &Pixmap, style: &ComputedValues, area: Rect) {
        let (width, height) = (
            bitmap.width() as f32 * self.scale,
            bitmap.height() as f32 * self.scale,
        );
        let (x, y) = (area.width / width, area.height / height);
        let factor = match style.clone_object_fit() {
            Fit::Fill => 1.,
            Fit::None => 1.,
            Fit::Contain => x.min(y),
            Fit::Cover => x.max(y),
            Fit::ScaleDown => x.min(y).min(1.),
        };
        let (w, h) = if style.clone_object_fit() == Fit::Fill {
            (area.width, area.height)
        } else {
            (factor * width, factor * height)
        };
        let pos = style.clone_object_position();
        let x = area.x + used(&pos.horizontal, area.width - w, self.scale);
        let y = area.y + used(&pos.vertical, area.height - h, self.scale);
        let clip = self.clip;
        if let Some(visible) = self.intersect_clip(backgrounds::snap(area)) {
            self.clip = Some(visible);
            self.paint_bitmap(
                bitmap,
                backgrounds::snap(Rect::new(x, y, w, h)),
                sampling(style),
            );
            self.clip = clip;
        }
    }

    pub(super) fn corners(&self, style: &ComputedValues, r: Rect) -> Option<[(f32, f32); 4]> {
        let b = style.get_border();
        let radii = [
            &b.border_top_left_radius,
            &b.border_top_right_radius,
            &b.border_bottom_right_radius,
            &b.border_bottom_left_radius,
        ]
        .map(|c| {
            let x = used(&c.0.width().0, r.width, self.scale);
            let y = used(&c.0.height().0, r.height, self.scale);
            if x <= 0. || y <= 0. { (0., 0.) } else { (x, y) }
        });
        radii
            .iter()
            .any(|&(a, b)| a > 0. && b > 0.)
            .then_some(radii)
    }

    pub(super) fn rounded_box(&self, id: BoxId) -> Option<Path> {
        let b = self.tree.get(id);
        b.node?;
        let r = backgrounds::snap(self.to_output(
            self.tree.border_box(id),
            self.tree.fixed_ancestor(id).is_some(),
        ));
        let radii = self.corners(&b.style, r)?;
        let mut path = canvas::Path2d::default();
        let shapes = contour::shapes(&b.style);
        if shapes == [1.; 4] {
            path.round_rect(r.x, r.y, r.width, r.height, radii);
        } else {
            contour::append(&mut path, r, r, radii, shapes);
        }
        path.finish()
    }

    /// Only the box's own decorations inherit a radius when overflow is
    /// visible. Descendants remain free to draw outside it.
    pub(super) fn with_corner_clip(&mut self, shape: Option<Path>, draw: impl FnOnce(&mut Self)) {
        let Some(path) = shape else {
            return draw(self);
        };
        let (w, h) = (self.pixmap.width(), self.pixmap.height());
        if u64::from(w) * u64::from(h) + self.layer_pixels > 32 * 1024 * 1024 {
            return draw(self);
        }
        let (Some(mut layer), Some(mut mask)) = (Pixmap::new(w, h), Mask::new(w, h)) else {
            return draw(self);
        };
        mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
        std::mem::swap(&mut layer, self.pixmap);
        draw(self);
        std::mem::swap(&mut layer, self.pixmap);
        self.pixmap.draw_pixmap(
            0,
            0,
            layer.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            Some(&mask),
        );
    }

    /// None means no local mask. A present but empty shape clips every
    /// pixel. Coordinates are in the untransformed output plane.
    pub(super) fn css_clip(&self, id: BoxId) -> Option<(Option<Path>, FillRule)> {
        let b = self.tree.get(id);
        b.node?;
        let clip = b.style.clone_clip_path();
        let (shape, reference) = match &clip {
            ClipPath::None | ClipPath::Url(_) => return None,
            ClipPath::Box(reference) => (None, *reference),
            ClipPath::Shape(shape, reference) => (Some(shape.as_ref()), *reference),
        };
        let rect = match reference {
            ShapeGeometryBox::ShapeBox(ShapeBox::ContentBox) | ShapeGeometryBox::FillBox => {
                self.tree.content_box(id)
            }
            ShapeGeometryBox::ShapeBox(ShapeBox::PaddingBox) => self.tree.padding_box(id),
            ShapeGeometryBox::ShapeBox(ShapeBox::MarginBox) => self.tree.margin_box(id),
            _ => self.tree.border_box(id),
        };
        let r = backgrounds::snap(self.to_output(rect, self.tree.fixed_ancestor(id).is_some()));
        let (x, y, w, h) = (r.x, r.y, r.width, r.height);
        let sx = |v: &LengthPercentage| used(v, w, self.scale);
        let sy = |v: &LengthPercentage| used(v, h, self.scale);
        let center = |position: &PositionOrAuto<Position>| match position {
            PositionOrAuto::Auto => (w * 0.5, h * 0.5),
            PositionOrAuto::Position(p) => (sx(&p.horizontal), sy(&p.vertical)),
        };
        let mut path = canvas::Path2d::default();
        let mut rule = FillRule::Winding;
        match shape {
            None => {
                let border = backgrounds::snap(self.to_output(
                    self.tree.border_box(id),
                    self.tree.fixed_ancestor(id).is_some(),
                ));
                if let Some(radii) = self.corners(&b.style, border) {
                    contour::append(&mut path, border, r, radii, contour::shapes(&b.style));
                } else {
                    path.rect(x, y, w, h);
                }
            }
            Some(BasicShape::Rect(inset)) => {
                let (l, t, r, b) = (
                    sx(&inset.rect.3),
                    sy(&inset.rect.0),
                    sx(&inset.rect.1),
                    sy(&inset.rect.2),
                );
                let (w, h) = (w - l - r, h - t - b);
                if w <= 0. || h <= 0. {
                    return Some((None, rule));
                }
                let round = &inset.round;
                let radii = [
                    &round.top_left,
                    &round.top_right,
                    &round.bottom_right,
                    &round.bottom_left,
                ]
                .map(|corner| {
                    (
                        used(&corner.0.width().0, w, self.scale),
                        used(&corner.0.height().0, h, self.scale),
                    )
                });
                path.round_rect(x + l, y + t, w, h, radii);
            }
            Some(BasicShape::Circle(circle)) => {
                let (cx, cy) = center(&circle.position);
                let basis = w.hypot(h) * std::f32::consts::FRAC_1_SQRT_2;
                let a = radius(&circle.radius, cx, w, basis, self.scale);
                let b = radius(&circle.radius, cy, h, basis, self.scale);
                let r = match circle.radius {
                    ShapeRadius::FarthestSide => a.max(b),
                    ShapeRadius::ClosestCorner | ShapeRadius::FarthestCorner => a.hypot(b),
                    _ => a.min(b),
                };
                if r <= 0. {
                    return Some((None, rule));
                }
                path.round_rect(x + cx - r, y + cy - r, r * 2., r * 2., [(r, r); 4]);
            }
            Some(BasicShape::Ellipse(ellipse)) => {
                let (cx, cy) = center(&ellipse.position);
                let rx = radius(&ellipse.semiaxis_x, cx, w, w, self.scale);
                let ry = radius(&ellipse.semiaxis_y, cy, h, h, self.scale);
                if rx <= 0. || ry <= 0. {
                    return Some((None, rule));
                }
                path.round_rect(x + cx - rx, y + cy - ry, rx * 2., ry * 2., [(rx, ry); 4]);
            }
            Some(BasicShape::Polygon(poly)) => {
                rule = fill(poly.fill);
                for (i, p) in poly.coordinates.iter().enumerate() {
                    let px = x + sx(&p.0);
                    let py = y + sy(&p.1);
                    if i == 0 {
                        path.move_to(px, py);
                    } else {
                        path.line_to(px, py);
                    }
                }
                path.close();
            }
            Some(BasicShape::PathOrShape(GenericPathOrShapeFunction::Path(p))) => {
                let mut data = String::new();
                p.path
                    .to_css(&mut style_traits::CssWriter::new(&mut data), false)
                    .ok()?;
                rule = fill(p.fill);
                let matrix = Transform::from_translate(x, y).pre_scale(self.scale, self.scale);
                path.add_path(&canvas::Path2d::from_svg(&data), matrix);
            }
            Some(BasicShape::PathOrShape(GenericPathOrShapeFunction::Shape(commands))) => {
                let data = catpaw_layout::svg::shape_path(commands, rect.width, rect.height);
                let matrix = Transform::from_translate(x, y).pre_scale(self.scale, self.scale);
                rule = fill(commands.fill);
                path.add_path(&canvas::Path2d::from_svg(&data), matrix);
            }
        }
        Some((path.finish(), rule))
    }
}
