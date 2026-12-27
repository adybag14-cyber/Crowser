//! CSS Motion Path. Resolve against the untransformed containing block.
//! Hit testing, client rectangles and painting use the same matrix.
use crate::{BoxId, LayoutTree, Rect};
use euclid::default::Transform3D;
use kurbo::{BezPath, Ellipse, ParamCurve, ParamCurveArclen, PathEl, Shape as _};
use style::values::computed::{
    Length, LengthPercentage, OffsetPath, OffsetPosition, Position, PositionOrAuto,
    basic_shape::{BasicShape, PathOrShapeFunction, ShapeRadius},
    motion::{OffsetPathFunction, RayFunction},
};
use style::values::generics::motion::RaySize;
use style::values::specified::motion::CoordBox;
use style_traits::CssWriter;

fn length(v: &LengthPercentage, basis: f32) -> f32 {
    v.resolve(Length::new(basis)).px()
}

fn position(p: &Position, r: Rect) -> (f32, f32) {
    (
        r.x + length(&p.horizontal, r.width),
        r.y + length(&p.vertical, r.height),
    )
}

fn optional_position(p: &PositionOrAuto, r: Rect, fallback: (f32, f32)) -> (f32, f32) {
    match p {
        PositionOrAuto::Auto => fallback,
        PositionOrAuto::Position(p) => position(p, r),
    }
}

fn ray_sample(
    ray: &RayFunction,
    r: Rect,
    element: Rect,
    start: (f32, f32),
    distance: &LengthPercentage,
) -> (f32, f32, f32) {
    let (x, y) = optional_position(&ray.position, r, start);
    let theta = (ray.angle.degrees() - 90.).to_radians();
    let (dy, dx) = theta.sin_cos();
    let (left, right, top, bottom) = (x - r.x, r.right() - x, y - r.y, r.bottom() - y);
    let near_x = left.abs().min(right.abs());
    let far_x = left.abs().max(right.abs());
    let near_y = top.abs().min(bottom.abs());
    let far_y = top.abs().max(bottom.abs());
    let mut radius = match ray.size {
        RaySize::ClosestSide => near_x.min(near_y),
        RaySize::FarthestSide => far_x.max(far_y),
        RaySize::ClosestCorner => near_x.hypot(near_y),
        RaySize::FarthestCorner => far_x.hypot(far_y),
        RaySize::Sides => {
            if left.min(right).min(top).min(bottom) <= 0. {
                0.
            } else {
                let intersect = |d: f32, low: f32, high: f32| {
                    if d == 0. {
                        f32::INFINITY
                    } else if d < 0. {
                        -low / d
                    } else {
                        high / d
                    }
                };
                intersect(dx, left, right).min(intersect(dy, top, bottom))
            }
        }
    };
    if ray.contain {
        radius = (radius - 0.5 * element.width.max(element.height)).max(0.);
    }
    let distance = length(distance, radius);
    (x + dx * distance, y + dy * distance, theta)
}

fn radius(value: &ShapeRadius, span: f32, near: f32, far: f32) -> f32 {
    match value {
        ShapeRadius::Length(v) => length(&v.0, span),
        ShapeRadius::ClosestSide | ShapeRadius::ClosestCorner => near,
        ShapeRadius::FarthestSide | ShapeRadius::FarthestCorner => far,
    }
    .max(0.)
}

fn rectangle(rect: Rect) -> BezPath {
    let mut path = BezPath::new();
    path.move_to((rect.x as f64, rect.y as f64));
    path.line_to((rect.right() as f64, rect.y as f64));
    path.line_to((rect.right() as f64, rect.bottom() as f64));
    path.line_to((rect.x as f64, rect.bottom() as f64));
    path.close_path();
    path
}

fn shape_path(shape: &BasicShape, r: Rect, start: (f32, f32)) -> Option<BezPath> {
    match shape {
        BasicShape::PathOrShape(PathOrShapeFunction::Path(svg)) => {
            if svg.commands().len() > 8192 {
                return None;
            }
            let mut d = String::new();
            svg.path.to_css(&mut CssWriter::new(&mut d), false).ok()?;
            let path = BezPath::from_svg(&d).ok()?;
            Some(kurbo::Affine::translate((r.x as f64, r.y as f64)) * path)
        }
        BasicShape::PathOrShape(PathOrShapeFunction::Shape(_)) => None,
        BasicShape::Rect(inset) => {
            let edges = &inset.rect;
            let (left, top) = (length(&edges.3, r.width), length(&edges.0, r.height));
            Some(rectangle(Rect::new(
                r.x + left,
                r.y + top,
                (r.width - left - length(&edges.1, r.width)).max(0.),
                (r.height - top - length(&edges.2, r.height)).max(0.),
            )))
        }
        BasicShape::Polygon(polygon) => {
            if polygon.coordinates.len() > 8192 {
                return None;
            }
            let mut path = BezPath::new();
            for (index, p) in polygon.coordinates.iter().enumerate() {
                let at = (
                    (r.x + length(&p.0, r.width)) as f64,
                    (r.y + length(&p.1, r.height)) as f64,
                );
                if index == 0 {
                    path.move_to(at)
                } else {
                    path.line_to(at)
                }
            }
            path.close_path();
            Some(path)
        }
        BasicShape::Circle(_) | BasicShape::Ellipse(_) => {
            let center = match shape {
                BasicShape::Circle(s) => &s.position,
                BasicShape::Ellipse(s) => &s.position,
                _ => return None,
            };
            let (x, y) = optional_position(center, r, start);
            let (l, t, rr, b) = (
                (x - r.x).abs(),
                (y - r.y).abs(),
                (r.right() - x).abs(),
                (r.bottom() - y).abs(),
            );
            let (rx, ry) = match shape {
                BasicShape::Circle(s) => {
                    let v = radius(
                        &s.radius,
                        r.width.hypot(r.height) / std::f32::consts::SQRT_2,
                        l.min(rr).min(t.min(b)),
                        l.max(rr).max(t.max(b)),
                    );
                    (v, v)
                }
                BasicShape::Ellipse(s) => (
                    radius(&s.semiaxis_x, r.width, l.min(rr), l.max(rr)),
                    radius(&s.semiaxis_y, r.height, t.min(b), t.max(b)),
                ),
                _ => return None,
            };
            if !rx.is_finite() || !ry.is_finite() || rx.max(ry) > 1e7 {
                return None;
            }
            Some(Ellipse::new((x as f64, y as f64), (rx as f64, ry as f64), 0.).to_path(0.00001))
        }
    }
}

fn sample(path: &BezPath, distance: &LengthPercentage) -> Option<(f32, f32, f32)> {
    let closed = matches!(path.elements().last(), Some(PathEl::ClosePath));
    let entries: Vec<_> = path
        .segments()
        .map(|segment| (segment, segment.arclen(0.0001)))
        .filter(|(_, extent)| *extent > 1e-9)
        .collect();
    let total = entries.iter().map(|(_, extent)| extent).sum::<f64>();
    if !total.is_finite() {
        return None;
    }
    if total == 0. {
        return path.elements().iter().find_map(|el| match el {
            PathEl::MoveTo(p) => Some((p.x as f32, p.y as f32, 0.)),
            _ => None,
        });
    }
    let mut offset = length(distance, total as f32) as f64;
    offset = if closed {
        offset.rem_euclid(total)
    } else {
        offset.clamp(0., total)
    };
    for (index, (segment, extent)) in entries.iter().enumerate() {
        if offset >= *extent && index + 1 < entries.len() {
            offset -= extent;
            continue;
        }
        let t = segment.inv_arclen(offset, 0.00001);
        let p = segment.eval(t);
        let delta = segment.eval((t + 1e-6).min(1.)) - segment.eval((t - 1e-6).max(0.));
        return Some((p.x as f32, p.y as f32, delta.y.atan2(delta.x) as f32));
    }
    None
}

impl LayoutTree {
    pub(crate) fn offset_matrix(
        &self,
        id: BoxId,
        border: Rect,
        origin: (f32, f32),
    ) -> Option<Transform3D<f32>> {
        let b = self.get(id);
        let (function, coord) = match &b.style.get_box().offset_path {
            OffsetPath::None => return None,
            OffsetPath::CoordBox(c) => (None, *c),
            OffsetPath::OffsetPath { path, coord_box } => (Some(path.as_ref()), *coord_box),
        };
        let r = if let Some(parent) = b.parent.filter(|_| !self.oof_root.contains(&id)) {
            match coord {
                CoordBox::ContentBox | CoordBox::FillBox => self.content_box(parent),
                CoordBox::PaddingBox => self.padding_box(parent),
                _ => self.border_box(parent),
            }
        } else {
            Rect::new(0., 0., self.viewport.width, self.viewport.height)
        };
        let start = match b.style.clone_offset_position() {
            OffsetPosition::Auto => (border.x, border.y),
            OffsetPosition::Normal => (r.x + r.width * 0.5, r.y + r.height * 0.5),
            OffsetPosition::Position(p) => position(&p, r),
        };
        let distance = b.style.clone_offset_distance();
        let (x, y, tangent) = match function {
            Some(OffsetPathFunction::Ray(ray)) => ray_sample(ray, r, border, start, &distance),
            Some(OffsetPathFunction::Shape(shape)) => {
                let coords =
                    if matches!(shape, BasicShape::PathOrShape(PathOrShapeFunction::Path(_))) {
                        // The initial point of a CSS path string is local
                        // to the moving box, including for an absolute M.
                        Rect::new(border.x, border.y, r.width, r.height)
                    } else {
                        r
                    };
                sample(&shape_path(shape, coords, start)?, &distance)?
            }
            Some(OffsetPathFunction::Url(_)) => return None,
            None => sample(&rectangle(r), &distance)?,
        };
        let (ax, ay) = optional_position(&b.style.clone_offset_anchor(), border, origin);
        let rotate = b.style.clone_offset_rotate();
        let theta = rotate.angle.radians() + if rotate.auto { tangent } else { 0. };
        if ![x, y, ax, ay, theta].iter().all(|v| v.is_finite()) {
            return None;
        }
        use style::values::computed::{
            Angle,
            transform::{Transform, TransformOperation},
        };
        let angle = (theta.to_degrees() + 180.).rem_euclid(360.) - 180.;
        let (rotation, _) = Transform::components_to_transform_3d_matrix(
            &[TransformOperation::Rotate(Angle::from_degrees(angle))],
            None,
        )
        .ok()?;
        Some(
            Transform3D::translation(-ax, -ay, 0.)
                .then(&rotation)
                .then(&Transform3D::translation(x, y, 0.)),
        )
    }
}
