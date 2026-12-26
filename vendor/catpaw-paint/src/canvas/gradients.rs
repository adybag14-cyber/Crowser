//! Conic gradients and the general two-circle case are sampled at device
//! pixel centers, mapped back into the same coordinate system as the path.
use super::*;

fn sample(stops: &[(f32, Color)], t: f32) -> Color {
    if stops.is_empty() || !t.is_finite() {
        return Color::TRANSPARENT;
    }
    let n = stops.partition_point(|s| s.0 <= t);
    if n == 0 {
        return stops[0].1;
    }
    let (lo, left) = stops[n - 1];
    let Some(&(hi, right)) = stops.get(n) else {
        return left;
    };
    let f = ((t - lo) / (hi - lo)).clamp(0., 1.);
    let mix = |a: f32, b: f32| (a + f * (b - a)).clamp(0., 1.);
    Color::from_rgba(
        mix(left.red(), right.red()),
        mix(left.green(), right.green()),
        mix(left.blue(), right.blue()),
        mix(left.alpha(), right.alpha()),
    )
    .unwrap_or(Color::TRANSPARENT)
}

impl Canvas2d {
    pub(super) fn gradient_texture(&self, style: &Style) -> Option<Pixmap> {
        let inverse = self.state.transform.invert()?;
        let render = |lookup: &dyn Fn(f32, f32) -> Color| -> Option<Pixmap> {
            let w = self.width();
            let mut bitmap = Pixmap::new(w, self.height())?;
            for (y, row) in bitmap.pixels_mut().chunks_exact_mut(w as usize).enumerate() {
                for (x, pixel) in row.iter_mut().enumerate() {
                    let mut point = Point::from_xy(x as f32 + 0.5, y as f32 + 0.5);
                    inverse.map_point(&mut point);
                    *pixel = lookup(point.x, point.y).to_color_u8().premultiply();
                }
            }
            Some(bitmap)
        };
        match *style {
            Style::Conic {
                angle,
                x,
                y,
                ref stops,
            } => {
                let turn = std::f32::consts::TAU;
                render(&|px, py| {
                    sample(
                        stops,
                        ((py - y).atan2(px - x) - angle).rem_euclid(turn) / turn,
                    )
                })
            }
            Style::Radial {
                x0,
                y0,
                r0,
                x1,
                y1,
                r1,
                ref stops,
            } if r0 > 0. && (x0 != x1 || y0 != y1 || r0 != r1) => {
                // |P - C(t)|^2 = r(t)^2. Only nonnegative radii paint.
                // The last intersection wins if a pixel is reached twice.
                let (dx, dy, dr) = (x1 - x0, y1 - y0, r1 - r0);
                let a = dx * dx + dy * dy - dr * dr;
                render(&|px, py| {
                    let (x, y) = (px - x0, py - y0);
                    let b = -(x * dx + y * dy + r0 * dr);
                    let c = x * x + y * y - r0 * r0;
                    let det = b * b - a * c;
                    if det < 0. {
                        return Color::TRANSPARENT;
                    }
                    let t = if a == 0. {
                        -c / (2. * b)
                    } else {
                        let root = det.sqrt();
                        let t1 = (-b + root) / a;
                        let t2 = (-b - root) / a;
                        let large = t1.max(t2);
                        if r0 + dr * large >= 0. {
                            large
                        } else {
                            t1.min(t2)
                        }
                    };
                    if r0 + dr * t >= 0. {
                        sample(stops, t)
                    } else {
                        Color::TRANSPARENT
                    }
                })
            }
            _ => None,
        }
    }
}
