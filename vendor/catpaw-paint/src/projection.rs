//! Project the CSS plane of a composited stacking context. Sample inverse
//! pixel centers in premultiplied RGBA to preserve transparent edges.
use super::{Painter, Pixmap, Rect};
use catpaw_layout::projection::Projection;

impl Painter<'_> {
    pub(super) fn project_layer(
        &self,
        layer: &Pixmap,
        plane: Projection,
        fixed: bool,
    ) -> Option<Pixmap> {
        let inverse = plane.inverse()?;
        let (w, h) = (layer.width(), layer.height());
        let mut result = Pixmap::new(w, h)?;
        let (sx, sy) = if fixed { (0., 0.) } else { self.scroll };
        let (dx, dy) = (sx - self.fragment_offset.0, sy - self.fragment_offset.1);
        let source = layer.data();
        let scale = self.scale;
        let bounds = plane.bounds(Rect::new(dx, dy, w as f32 / scale, h as f32 / scale));
        let x0 = ((bounds.x - dx) * scale).floor().max(0.) as u32;
        let y0 = ((bounds.y - dy) * scale).floor().max(0.) as u32;
        let x1 = (((bounds.right() - dx) * scale).ceil() as u32).min(w);
        let y1 = (((bounds.bottom() - dy) * scale).ceil() as u32).min(h);
        let output = result.data_mut();
        for y in y0..y1 {
            let py = (y as f32 + 0.5) / scale + dy;
            for x in x0..x1 {
                let px = (x as f32 + 0.5) / scale + dx;
                let Some((a, b)) = inverse.map(px, py) else {
                    continue;
                };
                let u = (a - dx) * scale - 0.5;
                let v = (b - dy) * scale - 0.5;
                if u <= -1. || v <= -1. || u >= w as f32 || v >= h as f32 {
                    continue;
                }
                let (i, j) = (u.floor() as i32, v.floor() as i32);
                let (fx, fy) = (u - i as f32, v - j as f32);
                let mut pixel = [0.; 4];
                for (row, ty) in [(j, 1. - fy), (j + 1, fy)] {
                    if !(0..h as i32).contains(&row) || ty == 0. {
                        continue;
                    }
                    for (col, tx) in [(i, 1. - fx), (i + 1, fx)] {
                        if !(0..w as i32).contains(&col) || tx == 0. {
                            continue;
                        }
                        let start = (row as usize * w as usize + col as usize) * 4;
                        for channel in 0..4 {
                            pixel[channel] += f32::from(source[start + channel]) * tx * ty;
                        }
                    }
                }
                let dest = (y as usize * w as usize + x as usize) * 4;
                output[dest..dest + 4].copy_from_slice(&pixel.map(|v| v.round() as u8));
            }
        }
        Some(result)
    }
}
