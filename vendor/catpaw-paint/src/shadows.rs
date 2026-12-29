//! Outset shadows are knocked out by the border edge, inset shadows by
//! the inverse padding edge. Only a cropped coverage plane needs blurring.
use super::*;

fn grown(rect: Rect, by: f32) -> Rect {
    Rect::new(
        rect.x - by,
        rect.y - by,
        rect.width + 2. * by,
        rect.height + 2. * by,
    )
}

fn subtract(p: &mut Painter<'_>, r: Rect, hole: Rect, color: Rgba) {
    let l = r.x.max(hole.x);
    let t = r.y.max(hole.y);
    let b = r.bottom().min(hole.bottom());
    let h = r.right().min(hole.right());
    if h <= l || b <= t {
        p.fill_rect(r, color);
        return;
    }
    for area in [
        Rect::new(r.x, r.y, r.width, t - r.y),
        Rect::new(r.x, b, r.width, r.bottom() - b),
        Rect::new(r.x, t, l - r.x, b - t),
        Rect::new(h, t, r.right() - h, b - t),
    ] {
        if area.width > 0. && area.height > 0. {
            p.fill_rect(area, color);
        }
    }
}

fn spread_radius(radius: f32, by: f32) -> f32 {
    let adjustment = if by > 0. && radius < by {
        by * (1. - (1. - radius / by).powi(3))
    } else {
        by
    };
    (radius + adjustment).max(0.)
}

fn coverage(mask: &mut Mask, rect: Rect, radii: [(f32, f32); 4], tx: Transform) {
    if rect.width <= 0. || rect.height <= 0. {
        return;
    }
    let mut path = canvas::Path2d::default();
    path.round_rect(rect.x, rect.y, rect.width, rect.height, radii);
    if let Some(path) = path.finish() {
        mask.fill_path(&path, FillRule::Winding, true, tx);
    }
}

impl Painter<'_> {
    pub(super) fn box_shadows(
        &mut self,
        style: &ComputedValues,
        border: Rect,
        padding: Rect,
        inset: bool,
    ) {
        let layers = &style.get_effects().box_shadow.0;
        if layers.is_empty() {
            return;
        }
        let edge = if inset { padding } else { border };
        let outer_radii = self.corners(style, border).unwrap_or_default();
        let shapes = contour::shapes(style);
        let mut radii = outer_radii;
        if inset {
            let l = padding.x - border.x;
            let r = border.right() - padding.right();
            let t = padding.y - border.y;
            let b = border.bottom() - padding.bottom();
            for ((x, y), (dx, dy)) in radii.iter_mut().zip([(l, t), (r, t), (r, b), (l, b)]) {
                *x = (*x - dx).max(0.);
                *y = (*y - dy).max(0.);
            }
        }
        for layer in layers.iter().rev().filter(|layer| layer.inset == inset) {
            let s = &layer.base;
            let color = Rgba::from_style(&s.color.resolve_to_absolute(&style.clone_color()));
            if color.is_transparent() {
                continue;
            }
            let spread = layer.spread.px() * self.scale * if inset { -1. } else { 1. };
            let caster = grown(edge, spread)
                .translate(s.horizontal.px() * self.scale, s.vertical.px() * self.scale);
            let sigma = (s.blur.0.px() * self.scale * 0.5).min(512.);
            if !inset && (caster.width <= 0. || caster.height <= 0.) {
                continue;
            }
            if sigma == 0. && outer_radii.iter().all(|&(x, y)| x == 0. || y == 0.) {
                let (r, hole) = if inset {
                    (edge, caster)
                } else {
                    (caster, edge)
                };
                subtract(self, r, hole, color);
                continue;
            }
            let pad = (sigma * 3.).ceil() + 1.;
            let bounds = if inset { edge } else { grown(caster, pad) };
            let Some(clip) = self.intersect_clip(bounds) else {
                continue;
            };
            if self.off_output(clip) {
                continue;
            }
            let x = clip.x.floor().max(0.) - pad;
            let y = clip.y.floor().max(0.) - pad;
            let w = (clip.right().ceil().min(self.pixmap.width() as f32) + pad - x) as u32;
            let h = (clip.bottom().ceil().min(self.pixmap.height() as f32) + pad - y) as u32;
            if w == 0
                || h == 0
                || self.layer_pixels + 2 * u64::from(w) * u64::from(h) > 32 * 1024 * 1024
            {
                continue;
            }
            let (Some(mut alpha), Some(mut knockout), Some(mut tile)) =
                (Mask::new(w, h), Mask::new(w, h), Pixmap::new(w, h))
            else {
                continue;
            };
            let tx = Transform::from_translate(-x, -y);
            let spread_radii =
                radii.map(|(rx, ry)| (spread_radius(rx, spread), spread_radius(ry, spread)));
            if shapes == [1.; 4]
                && contour::fits(border, outer_radii)
                && contour::fits(edge, radii)
                && contour::fits(caster, spread_radii)
            {
                coverage(&mut knockout, edge, radii, tx);
                coverage(&mut alpha, caster, spread_radii, tx);
            } else {
                let offset =
                    border.translate(s.horizontal.px() * self.scale, s.vertical.px() * self.scale);
                for (mask, original, area) in
                    [(&mut knockout, border, edge), (&mut alpha, offset, caster)]
                {
                    let mut path = canvas::Path2d::default();
                    contour::append(&mut path, original, area, outer_radii, shapes);
                    if let Some(path) = path.finish() {
                        mask.fill_path(&path, FillRule::Winding, true, tx);
                    }
                }
            }
            if sigma > 0. {
                let low = (((4. * sigma * sigma + 1.).sqrt().floor() as usize).max(1) - 1) / 2;
                let variance = |r: usize| (r * (r + 1)) as f32;
                let high = ((sigma * sigma - variance(low)) * 3.
                    / (variance(low + 1) - variance(low)))
                .round()
                .clamp(0., 3.) as usize;
                let mut temp = vec![0u8; alpha.data().len()];
                for i in 0..3 {
                    let r = low + usize::from(i < high);
                    if r == 0 {
                        continue;
                    }
                    canvas::blur_line(alpha.data(), &mut temp, w as usize, h as usize, r, false);
                    canvas::blur_line(&temp, alpha.data_mut(), w as usize, h as usize, r, true);
                }
            }
            for (a, &k) in alpha.data_mut().iter_mut().zip(knockout.data()) {
                let (fill, cut) = if inset { (k, *a) } else { (*a, k) };
                *a = ((u16::from(fill) * (255 - u16::from(cut)) + 127) / 255) as u8;
            }
            let Some(rect) = tiny_skia::Rect::from_xywh(0., 0., w as f32, h as f32) else {
                continue;
            };
            tile.fill_rect(rect, &color.paint(), Transform::identity(), Some(&alpha));
            self.draw_clipped([x, y, x + w as f32, y + h as f32], |dest, mask| {
                dest.draw_pixmap(
                    x as i32,
                    y as i32,
                    tile.as_ref(),
                    &tiny_skia::PixmapPaint::default(),
                    Transform::identity(),
                    mask,
                );
            });
        }
    }
}
