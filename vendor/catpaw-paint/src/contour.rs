//! CSS Borders 4, border-aligned superellipses and edge offsets.
//! https://drafts.csswg.org/css-borders-4/#corner-shape-rendering
//! Work in a corner-local coordinate system. The first coordinate goes
//! along the incoming side, the second along the outgoing side. Rotation
//! into physical pixels happens only when the contour is emitted.

use super::{ComputedValues, Rect, canvas::Path2d};
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, SQRT_2};

type Pair = (f64, f64);
type Radii = [(f32, f32); 4];

pub(super) fn shapes(style: &ComputedValues) -> [f32; 4] {
    let b = style.get_border();
    [
        b.corner_top_left_shape.k,
        b.corner_top_right_shape.k,
        b.corner_bottom_right_shape.k,
        b.corner_bottom_left_shape.k,
    ]
}

fn normal(x: f64, y: f64) -> Pair {
    let len = x.hypot(y);
    if len == 0. {
        (0., 0.)
    } else {
        (x / len, y / len)
    }
}

fn cross(a: Pair, b: Pair) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn intercept(a: Pair, dir: Pair, b: Pair, other: Pair) -> Option<(f64, Pair)> {
    let denom = cross(dir, other);
    if denom.abs() < 1e-10 {
        return None;
    }
    let t = cross((b.0 - a.0, b.1 - a.1), other) / denom;
    Some((t, (a.0 + dir.0 * t, a.1 + dir.1 * t)))
}

// Large outsets round the approach to a square corner. Equal coverage of
// both dimensions matters for pill shapes with radii near half the box.
fn edge_shift(radius: f64, inset: f64, coverage: f64) -> f64 {
    if inset >= -radius || coverage >= 1. {
        return inset;
    }
    inset * (1. - (1. + radius / inset).powi(3) * (1. - coverage.powi(3)))
}

fn arc(r: Pair, d: Pair, k: f64, mut emit: impl FnMut(Pair)) {
    let (a, b) = r;
    let (u, v) = d;
    if a <= 0. || b <= 0. || k >= 18. || k.is_nan() {
        emit((0., 0.));
        return;
    }
    // Interpolate the normals between a circular corner and a bevel.
    // Asymmetric insets rotate the two endpoint normals differently.
    let power = (-k.abs()).exp2();
    let half = 0.5_f64.powf(power);
    let weight =
        ((if k < 0. { 1. - half } else { half }) * (1. + SQRT_2) - FRAC_1_SQRT_2).clamp(0., 1.);
    let delta = (v - u).clamp(-a, b);
    if k <= 0. && (delta == -a || delta == b) {
        emit((0., 0.));
        return;
    }
    let slope = if delta == 0. {
        weight
    } else {
        let len = (a * a + b * b - delta * delta).max(0.).sqrt();
        let left = a * (b * len - a * delta);
        let right = b * (a * len + b * delta);
        let balance = left / (left + right);
        if k < 0. {
            2. * weight * balance
        } else {
            1. - 2. * (1. - weight) * (1. - balance)
        }
    };
    let opposite = 2. * weight - slope;
    let p = normal((1. - slope) * a, slope * b);
    let q = normal(opposite * a, (1. - opposite) * b);
    let mut start = (b - v + p.0 * u, (p.1 - 1.) * u);
    let mut end = ((q.0 - 1.) * v, a - u + q.1 * v);
    let first = if u < 0. && p.0.abs() > 1e-10 {
        (start.0 + start.1 * p.1 / p.0, 0.)
    } else {
        start
    };
    let last = if v < 0. && q.1.abs() > 1e-10 {
        (0., end.1 + end.0 * q.0 / q.1)
    } else {
        end
    };
    if k >= 0. {
        start = first;
        end = last;
    }
    let inside = (start.0, end.1);
    if k > 0. && (inside.0 <= 0. || inside.1 <= 0.) {
        emit((0., 0.));
        return;
    }
    emit(first);
    if k == 0. {
        emit(last);
        return;
    }
    if k < 0. && u < 0. && v < 0. {
        let da = (start.0 - first.0, start.1 - first.1);
        let db = (end.0 - last.0, end.1 - last.1);
        let cut = |x, y, z, w| {
            intercept(x, y, z, w)
                .filter(|(t, _)| (0.0..=1.0).contains(t))
                .map(|(_, point)| point)
        };
        if let Some(point) = (-v >= a)
            .then(|| cut(first, da, last, db))
            .flatten()
            .or_else(|| (-u >= b).then(|| cut(last, db, first, da)).flatten())
        {
            emit(point);
            emit(last);
            return;
        }
    }
    emit(start);
    if k <= -18. {
        emit(inside);
    } else {
        let soft = k < 0. && k > -1.;
        let center = if soft {
            intercept(start, (p.1, -p.0), end, (q.1, -q.0)).map_or(start, |(_, point)| point)
        } else if k < 0. {
            (end.0, start.1)
        } else {
            inside
        };
        // A quarter-turn parametrization distributes samples toward the
        // ends. Bound tessellation for very large CSS pixel dimensions.
        let steps = ((a.max(b).sqrt() * 4.).ceil() as usize).clamp(10, 96);
        for i in 1..steps {
            let (s, c) = (FRAC_PI_2 * i as f64 / steps as f64).sin_cos();
            let (x, y) = if soft {
                (1. - c, 1. - s)
            } else {
                (s.powf(power * 2.), c.powf(power * 2.))
            };
            emit((
                center.0 + (end.0 - center.0) * x + (start.0 - center.0) * y,
                center.1 + (end.1 - center.1) * x + (start.1 - center.1) * y,
            ));
        }
    }
    emit(end);
    emit(last);
}

// Insetting a bevel or a scoop shifts its endpoints past the new box.
// Intersect each segment with the padding/clip edge. Projecting individual
// endpoints onto that edge would change the slope of the whole bevel.
fn intersect_edge(points: &mut Vec<(f32, f32)>, distance: impl Fn((f32, f32)) -> f32) {
    if points.iter().all(|&p| distance(p) >= 0.) {
        return;
    }
    let mut result = Vec::with_capacity(points.len() + 2);
    let mut prev = *points.last().expect("non-empty contour");
    let mut d0 = distance(prev);
    for &point in points.iter() {
        let d1 = distance(point);
        if (d0 < 0.) != (d1 < 0.) {
            let t = d0 / (d0 - d1);
            result.push((
                prev.0 + t * (point.0 - prev.0),
                prev.1 + t * (point.1 - prev.1),
            ));
        }
        if d1 >= 0. {
            result.push(point);
        }
        prev = point;
        d0 = d1;
    }
    *points = result;
}

/// Append the contour at an edge derived from a border box. A shadow
/// offset translates the original box together with its target edge.
pub(super) fn append(path: &mut Path2d, border: Rect, edge: Rect, mut radii: Radii, ks: [f32; 4]) {
    if edge.width <= 0. || edge.height <= 0. || border.width <= 0. || border.height <= 0. {
        return;
    }
    let [tl, tr, br, bl] = radii;
    let f = (border.width / (tl.0 + tr.0))
        .min(border.width / (bl.0 + br.0))
        .min(border.height / (tl.1 + bl.1))
        .min(border.height / (tr.1 + br.1))
        .min(1.);
    for r in &mut radii {
        r.0 *= f;
        r.1 *= f;
    }
    let l = edge.x - border.x;
    let t = edge.y - border.y;
    let r = border.right() - edge.right();
    let b = border.bottom() - edge.bottom();
    let mut points = Vec::with_capacity(32);
    for (i, (dx, dy)) in [(l, t), (r, t), (r, b), (l, b)].into_iter().enumerate() {
        let (rx, ry) = radii[i];
        let cover = 2. * (rx / border.width).min(ry / border.height) as f64;
        let x = edge_shift(rx as f64, dx as f64, cover);
        let y = edge_shift(ry as f64, dy as f64, cover);
        let (size, offset) = if i % 2 == 0 {
            ((rx as f64, ry as f64), (x, y))
        } else {
            ((ry as f64, rx as f64), (y, x))
        };
        arc(size, offset, ks[i] as f64, |(a, b)| {
            let (a, b) = (a as f32, b as f32);
            let (x, y) = match i {
                0 => (edge.x + b, edge.y + a),
                1 => (edge.right() - a, edge.y + b),
                2 => (edge.right() - b, edge.bottom() - a),
                _ => (edge.x + a, edge.bottom() - b),
            };
            if x.is_finite() && y.is_finite() && points.last() != Some(&(x, y)) {
                points.push((x, y));
            }
        });
    }
    intersect_edge(&mut points, |(x, _)| x - edge.x);
    intersect_edge(&mut points, |(x, _)| edge.right() - x);
    intersect_edge(&mut points, |(_, y)| y - edge.y);
    intersect_edge(&mut points, |(_, y)| edge.bottom() - y);
    if let Some((&(x, y), rest)) = points.split_first() {
        path.move_to(x, y);
        for &(x, y) in rest {
            path.line_to(x, y);
        }
        path.close();
    }
}
