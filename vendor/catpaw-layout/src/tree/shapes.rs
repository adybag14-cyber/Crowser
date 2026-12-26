//! CSS Shapes for horizontal inline formatting contexts. Floats are still
//! placed by Taffy. Only the space offered to each line changes.
use crate::{BoxId, LayoutTree};
use style::properties::ComputedValues;
use style::values::computed::basic_shape::{BasicShape, ShapeOutside, ShapeRadius};
use style::values::computed::{Length, LengthPercentage, Position};
use style::values::generics::basic_shape::ShapeBox;
use style::values::generics::position::PositionOrAuto;
use taffy::{BlockContext, FloatDirection, Layout};

type Point = (f32, f32);
type Radii = [Point; 4];

#[derive(Clone, Copy)]
struct Bounds {
    x: f32,
    y: f32,
    right: f32,
    bottom: f32,
}

impl Bounds {
    fn inset(self, l: f32, t: f32, r: f32, b: f32) -> Self {
        Self {
            x: self.x + l,
            y: self.y + t,
            right: self.right - r,
            bottom: self.bottom - b,
        }
    }
    fn width(self) -> f32 {
        (self.right - self.x).max(0.)
    }
    fn height(self) -> f32 {
        (self.bottom - self.y).max(0.)
    }
    fn intersects(self, y: f32, end: f32) -> bool {
        self.y < end && self.bottom > y && self.bottom > self.y && self.right > self.x
    }
}

enum Contour {
    Rounded(Bounds, Radii),
    Ellipse { center: Point, axes: Point },
    Polygon(Vec<Point>, f32),
}

struct Exclusion {
    left: bool,
    clip: Bounds,
    contour: Contour,
}

fn used(v: &LengthPercentage, base: f32) -> f32 {
    v.resolve(Length::new(base)).px()
}

fn radius(radius: &ShapeRadius, center: f32, length: f32, basis: f32) -> f32 {
    match radius {
        ShapeRadius::Length(v) => used(&v.0, basis),
        ShapeRadius::ClosestSide | ShapeRadius::ClosestCorner => {
            center.abs().min((length - center).abs())
        }
        ShapeRadius::FarthestSide | ShapeRadius::FarthestCorner => {
            center.abs().max((length - center).abs())
        }
    }
}

fn rounded(area: Bounds, mut radii: Radii, margin: f32) -> Contour {
    // Opposing corner arcs cannot overlap. Scale all eight radii by
    // one common factor, just as for painting a rounded background.
    let mut scale = 1f32;
    for (length, extent) in [
        (area.width(), radii[0].0 + radii[1].0),
        (area.width(), radii[3].0 + radii[2].0),
        (area.height(), radii[0].1 + radii[3].1),
        (area.height(), radii[1].1 + radii[2].1),
    ] {
        if extent > length {
            scale = scale.min(length / extent);
        }
    }
    for (x, y) in &mut radii {
        if *x <= 0. || *y <= 0. {
            *x = 0.;
            *y = 0.;
        }
        *x = *x * scale + margin;
        *y = *y * scale + margin;
    }
    Contour::Rounded(area.inset(-margin, -margin, -margin, -margin), radii)
}

fn exclusion(
    style: &ComputedValues,
    layout: Layout,
    side: FloatDirection,
    basis: f32,
) -> Exclusion {
    let b = Bounds {
        x: layout.location.x,
        y: layout.location.y,
        right: layout.location.x + layout.size.width,
        bottom: layout.location.y + layout.size.height,
    };
    let m = layout.margin;
    let clip = b.inset(-m.left, -m.top, -m.right, -m.bottom);
    let left = side == FloatDirection::Left;
    let rectangular = || Exclusion {
        left,
        clip,
        contour: Contour::Rounded(clip, [(0., 0.); 4]),
    };
    let properties = style.get_box();
    let (reference, shape) = match &properties.shape_outside {
        ShapeOutside::Box(reference) => (*reference, None),
        ShapeOutside::Shape(shape, reference) => (*reference, Some(shape.as_ref())),
        _ => return rectangular(),
    };
    let margin = used(&properties.shape_margin.0, basis).max(0.);
    let e = layout.border;
    let p = layout.padding;
    let padding = b.inset(e.left, e.top, e.right, e.bottom);
    let area = match reference {
        ShapeBox::MarginBox => clip,
        ShapeBox::BorderBox => b,
        ShapeBox::PaddingBox => padding,
        ShapeBox::ContentBox => padding.inset(p.left, p.top, p.right, p.bottom),
    };
    let (w, h) = (area.width(), area.height());
    let sx = |v: &LengthPercentage| used(v, w);
    let sy = |v: &LengthPercentage| used(v, h);
    let center = |pos: &PositionOrAuto<Position>| match pos {
        PositionOrAuto::Auto => (w / 2., h / 2.),
        PositionOrAuto::Position(pt) => (sx(&pt.horizontal), sy(&pt.vertical)),
    };
    let contour = match shape {
        None => {
            let border = style.get_border();
            let delta = [
                (b.x - area.x, b.y - area.y),
                (area.right - b.right, b.y - area.y),
                (area.right - b.right, area.bottom - b.bottom),
                (b.x - area.x, area.bottom - b.bottom),
            ];
            let mut radii = [
                &border.border_top_left_radius,
                &border.border_top_right_radius,
                &border.border_bottom_right_radius,
                &border.border_bottom_left_radius,
            ]
            .map(|r| {
                (
                    used(&r.0.width().0, b.width()),
                    used(&r.0.height().0, b.height()),
                )
            });
            for ((x, y), (dx, dy)) in radii.iter_mut().zip(delta) {
                if *x > 0. && *y > 0. {
                    // Outer radii taper to zero for small corners on a
                    // margin edge. Inner corners lose border and padding.
                    let offset = |r: f32, d: f32| {
                        if d > r {
                            r + d * (1. - (1. - r / d).powi(3))
                        } else {
                            (r + d).max(0.)
                        }
                    };
                    *x = offset(*x, dx);
                    *y = offset(*y, dy);
                }
            }
            rounded(area, radii, margin)
        }
        Some(BasicShape::Rect(inset)) => {
            let r = area.inset(
                sx(&inset.rect.3),
                sy(&inset.rect.0),
                sx(&inset.rect.1),
                sy(&inset.rect.2),
            );
            let round = &inset.round;
            let radii = [
                &round.top_left,
                &round.top_right,
                &round.bottom_right,
                &round.bottom_left,
            ]
            .map(|c| {
                (
                    used(&c.0.width().0, r.width()),
                    used(&c.0.height().0, r.height()),
                )
            });
            rounded(r, radii, margin)
        }
        Some(BasicShape::Circle(circle)) => {
            let (x, y) = center(&circle.position);
            let diagonal = w.hypot(h) * std::f32::consts::FRAC_1_SQRT_2;
            let a = radius(&circle.radius, x, w, diagonal);
            let b = radius(&circle.radius, y, h, diagonal);
            let r = match circle.radius {
                ShapeRadius::FarthestSide => a.max(b),
                ShapeRadius::ClosestCorner | ShapeRadius::FarthestCorner => a.hypot(b),
                _ => a.min(b),
            } + margin;
            Contour::Ellipse {
                center: (area.x + x, area.y + y),
                axes: (r, r),
            }
        }
        Some(BasicShape::Ellipse(ellipse)) => {
            let (x, y) = center(&ellipse.position);
            let rx = radius(&ellipse.semiaxis_x, x, w, w);
            let ry = radius(&ellipse.semiaxis_y, y, h, h);
            Contour::Ellipse {
                center: (area.x + x, area.y + y),
                axes: (rx + margin, ry + margin),
            }
        }
        Some(BasicShape::Polygon(poly)) => Contour::Polygon(
            poly.coordinates
                .iter()
                .map(|p| (area.x + sx(&p.0), area.y + sy(&p.1)))
                .collect(),
            margin,
        ),
        Some(BasicShape::PathOrShape(_)) => return rectangular(),
    };
    Exclusion {
        left,
        clip,
        contour,
    }
}

// Horizontal distance from an ellipse's centre to the extremal
// intersection of its arc with [start,end].
fn reach(cy: f32, (rx, ry): Point, start: f32, end: f32) -> f32 {
    if ry <= 0. || rx <= 0. {
        return 0.;
    }
    let dy = (start - cy).max(cy - end).max(0.) / ry;
    rx * (1. - dy * dy).max(0.).sqrt()
}

impl Exclusion {
    /// Find the extreme horizontal coordinate reached inside this line
    /// band. This uses both edges of the line, not a midpoint sample.
    fn edge(&self, top: f32, bottom: f32) -> Option<f32> {
        if !self.clip.intersects(top, bottom) {
            return None;
        }
        let top = top.max(self.clip.y);
        let bottom = bottom.min(self.clip.bottom);
        let sign = if self.left { 1. } else { -1. };
        let edge = match &self.contour {
            Contour::Rounded(area, corners) => {
                if !area.intersects(top, bottom) {
                    return None;
                }
                let (x, upper, lower) = if self.left {
                    (area.right, corners[1], corners[2])
                } else {
                    (area.x, corners[0], corners[3])
                };
                let offset = if bottom < area.y + upper.1 {
                    upper.0 - reach(area.y + upper.1, upper, top, bottom)
                } else if top > area.bottom - lower.1 {
                    lower.0 - reach(area.bottom - lower.1, lower, top, bottom)
                } else {
                    0.
                };
                x - sign * offset
            }
            Contour::Ellipse {
                center: (cx, cy),
                axes,
            } => {
                if top >= cy + axes.1 || bottom <= cy - axes.1 {
                    return None;
                }
                cx + sign * reach(*cy, *axes, top, bottom)
            }
            Contour::Polygon(points, margin) => {
                let mut furthest = f32::NEG_INFINITY;
                let mut prev = *points.last()?;
                for &point in points {
                    let ((x, y), (xx, yy)) = (prev, point);
                    prev = point;
                    if y.min(yy) - margin >= bottom || y.max(yy) + margin <= top {
                        continue;
                    }
                    if *margin > 0. && y + margin > top && y - margin < bottom {
                        furthest =
                            furthest.max(sign * x + reach(y, (*margin, *margin), top, bottom));
                    }
                    // Parallel offset of each edge and circular caps at
                    // the vertices implement a positive shape-margin.
                    let (dx, dy) = (xx - x, yy - y);
                    let len = dx.hypot(dy);
                    if len == 0. {
                        continue;
                    }
                    if dy == 0. {
                        furthest = furthest.max(sign * x).max(sign * xx);
                        continue;
                    }
                    let ox = sign * margin * dy.abs() / len;
                    let oy = -sign * margin * dx * dy.signum() / len;
                    let low = top.max(y.min(yy) + oy);
                    let high = bottom.min(y.max(yy) + oy);
                    if low <= high {
                        let at = if sign * dx / dy > 0. { high } else { low };
                        furthest = furthest.max(sign * (x + ox + dx * ((at - y - oy) / dy)));
                    }
                }
                if !furthest.is_finite() {
                    return None;
                }
                sign * furthest
            }
        };
        if (self.left && edge <= self.clip.x) || (!self.left && edge >= self.clip.right) {
            return None;
        }
        Some(edge.clamp(self.clip.x, self.clip.right))
    }
}

pub(super) struct Wrap(Vec<Exclusion>);

impl Wrap {
    pub(super) fn new(tree: &LayoutTree, ctx: &BlockContext<'_>, width: f32) -> Option<Self> {
        if !ctx.placed_floats().any(|(id, _, _)| {
            matches!(
                tree.boxes[BoxId::from_taffy(id)]
                    .style
                    .get_box()
                    .shape_outside,
                ShapeOutside::Shape(..) | ShapeOutside::Box(_)
            )
        }) {
            return None;
        }
        let items = ctx
            .placed_floats()
            .map(|(id, side, layout)| {
                exclusion(
                    &tree.boxes[BoxId::from_taffy(id)].style,
                    layout,
                    side,
                    width,
                )
            })
            .collect();
        Some(Self(items))
    }

    pub(super) fn space(&self, width: f32, y: f32, height: f32) -> (f32, f32) {
        let (mut start, mut end) = (0f32, width);
        for shape in &self.0 {
            if let Some(x) = shape.edge(y, y + height.max(0.01)) {
                if shape.left {
                    start = start.max(x);
                } else {
                    end = end.min(x);
                }
            }
        }
        (start, (end - start).max(0.))
    }

    pub(super) fn below(&self, y: f32) -> f32 {
        self.0
            .iter()
            .map(|e| e.clip.bottom)
            .filter(|b| b.is_finite())
            .fold(y, f32::max)
    }
}
