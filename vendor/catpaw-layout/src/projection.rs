//! Projection of a transformed CSS plane. The same homogeneous mapping
//! drives client rectangles, hit testing and resampling of painted layers.
use crate::Rect;
use euclid::default::{Transform2D, Transform3D};

#[derive(Clone, Copy)]
pub struct Projection {
    rows: [[f32; 3]; 3],
    pub hidden: bool,
}

impl Projection {
    pub(crate) fn from_matrix(m: Transform3D<f32>, hide_back: bool) -> Self {
        let hidden = match m.inverse() {
            Some(inverse) => hide_back && inverse.m33 < 0.,
            None => true,
        };
        Self {
            rows: [
                [m.m11, m.m21, m.m41],
                [m.m12, m.m22, m.m42],
                [m.m14, m.m24, m.m44],
            ],
            hidden,
        }
    }

    pub fn affine(self) -> Option<Transform2D<f32>> {
        let [[a, b, c], [d, e, f], [g, h, k]] = self.rows;
        if g != 0. || h != 0. || k <= 0. {
            return None;
        }
        Some(Transform2D::new(a / k, d / k, b / k, e / k, c / k, f / k))
    }

    pub fn map(self, x: f32, y: f32) -> Option<(f32, f32)> {
        let [u, v, w] = self.homogeneous(x, y);
        if w <= 0. {
            return None;
        }
        let (x, y) = (u / w, v / w);
        (x.is_finite() && y.is_finite()).then_some((x, y))
    }

    fn homogeneous(self, x: f32, y: f32) -> [f32; 3] {
        self.rows.map(|[a, b, c]| a * x + b * y + c)
    }

    pub fn inverse(self) -> Option<Self> {
        let [[a, b, c], [d, e, f], [g, h, k]] = self.rows;
        let adj = [
            [e * k - f * h, c * h - b * k, b * f - c * e],
            [f * g - d * k, a * k - c * g, c * d - a * f],
            [d * h - e * g, b * g - a * h, a * e - b * d],
        ];
        let det = a * adj[0][0] + b * adj[1][0] + c * adj[2][0];
        if !det.is_finite() || det == 0. {
            return None;
        }
        Some(Self {
            rows: adj.map(|row| row.map(|v| v / det)),
            hidden: self.hidden,
        })
    }

    pub(crate) fn then(self, outer: Self) -> Self {
        let mut out = [[0.; 3]; 3];
        for (row, [a, b, c]) in out.iter_mut().zip(outer.rows) {
            for (j, n) in row.iter_mut().enumerate() {
                *n = a * self.rows[0][j] + b * self.rows[1][j] + c * self.rows[2][j];
            }
        }
        Self {
            rows: out,
            hidden: self.hidden || outer.hidden,
        }
    }

    pub fn bounds(self, rect: Rect) -> Rect {
        let points = [
            self.homogeneous(rect.x, rect.y),
            self.homogeneous(rect.right(), rect.y),
            self.homogeneous(rect.right(), rect.bottom()),
            self.homogeneous(rect.x, rect.bottom()),
        ];
        let (mut l, mut t, mut r, mut b) = (
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        );
        let mut add = |[x, y, w]: [f32; 3]| {
            let (x, y) = (x / w, y / w);
            if x.is_finite() && y.is_finite() {
                l = l.min(x);
                r = r.max(x);
                t = t.min(y);
                b = b.max(y);
            }
        };
        // Clip each edge at the camera plane before dividing by w. The
        // positive near plane keeps partially visible quads finite.
        const NEAR: f32 = 1.0e-5;
        for i in 0..4 {
            let p = points[i];
            let q = points[(i + 1) % 4];
            if p[2] >= NEAR {
                add(p);
            }
            if (p[2] >= NEAR) != (q[2] >= NEAR) {
                let k = (NEAR - p[2]) / (q[2] - p[2]);
                add([p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k, NEAR]);
            }
        }
        if l > r || t > b {
            Rect::default()
        } else {
            Rect::new(l, t, r - l, b - t)
        }
    }
}
