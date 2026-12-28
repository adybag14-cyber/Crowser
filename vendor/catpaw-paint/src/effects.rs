//! Filter functions on a premultiplied sRGB layer. Keep compositing inputs
//! premultiplied through the blur and convert colour components relative to
//! each pixel's alpha to avoid producing fringes at transparent edges.
use tiny_skia::{BlendMode, Pixmap, PixmapPaint, Transform};

fn scalar(s: &str) -> Option<f32> {
    if s.is_empty() {
        return Some(1.);
    }
    if let Some(value) = s.strip_suffix('%') {
        Some(value.parse::<f32>().ok()? / 100.)
    } else {
        s.parse().ok()
    }
}

fn distance(s: &str) -> Option<f32> {
    s.strip_suffix("px").unwrap_or(s).parse().ok()
}

fn angle(s: &str) -> Option<f32> {
    let units = [
        ("deg", std::f32::consts::PI / 180.),
        ("turn", std::f32::consts::TAU),
        ("grad", std::f32::consts::PI / 200.),
        ("rad", 1.),
    ];
    if s.is_empty() || s == "0" {
        return Some(0.);
    }
    for (unit, factor) in units {
        if let Some(value) = s.strip_suffix(unit) {
            return Some(value.parse::<f32>().ok()? * factor);
        }
    }
    None
}

/// Mirrored samples outside the border box avoid washing the edge into
/// transparent black. A sliding sum keeps the cost linear in image size.
fn mirror_line(
    input: &[u8],
    out: &mut [u8],
    width: usize,
    height: usize,
    radius: usize,
    vertical: bool,
) {
    let (lines, len, stride, step) = if vertical {
        (width, height, 1, width)
    } else {
        (height, width, width, 1)
    };
    let radius = radius as isize;
    let divisor = (2 * radius + 1) as u32;
    let index = |p: isize| {
        let i = p.rem_euclid(2 * len as isize) as usize;
        if i < len { i } else { 2 * len - 1 - i }
    };
    let positions: Vec<_> = (-radius..len as isize + radius)
        .map(|p| index(p) * step)
        .collect();
    for line in 0..lines {
        let base = line * stride;
        let mut sum: u32 = positions[..2 * radius as usize]
            .iter()
            .map(|i| input[base + i] as u32)
            .sum();
        for i in 0..len {
            sum += input[base + positions[i + 2 * radius as usize]] as u32;
            out[base + i * step] = ((sum + divisor / 2) / divisor) as u8;
            sum -= input[base + positions[i]] as u32;
        }
    }
}

fn blur(bitmap: &mut Pixmap, amount: f32, mirror: bool) {
    if amount <= 0. {
        return;
    }
    let width = bitmap.width() as usize;
    let height = bitmap.height() as usize;
    let sigma = amount.min(512.);
    let low = (((4. * sigma * sigma + 1.).sqrt().floor() as usize).max(1) - 1) / 2;
    let variance = |r: usize| (r * (r + 1)) as f32;
    let high = ((sigma * sigma - variance(low)) * 3. / (variance(low + 1) - variance(low)))
        .round()
        .clamp(0., 3.) as usize;
    let mut tmp = vec![0u8; width * height];
    let mut channel = vec![0u8; width * height];
    for index in 0..4 {
        for (n, p) in bitmap.data().chunks_exact(4).enumerate() {
            channel[n] = p[index];
        }
        for pass in 0..3 {
            let radius = low + usize::from(pass < high);
            if radius > 0 {
                let line = if mirror {
                    mirror_line
                } else {
                    crate::canvas::blur_line
                };
                line(&channel, &mut tmp, width, height, radius, false);
                line(&tmp, &mut channel, width, height, radius, true);
            }
        }
        for (n, p) in bitmap.data_mut().chunks_exact_mut(4).enumerate() {
            p[index] = channel[n];
        }
    }
}

fn shadow(bitmap: &mut Pixmap, arg: &str, scale: f32) {
    let mut lengths = Vec::new();
    let mut color = String::new();
    for part in arg.split_ascii_whitespace() {
        if let Some(n) = distance(part) {
            lengths.push(n * scale);
        } else {
            color.push_str(part);
            color.push(' ');
        }
    }
    if lengths.len() < 2 {
        return;
    }
    let color = crate::canvas::parse_color(color.trim()).unwrap_or(tiny_skia::Color::BLACK);
    let mut layer = bitmap.clone();
    crate::canvas::colorize(&mut layer, color, lengths.get(2).copied().unwrap_or(0.));
    let paint = PixmapPaint {
        blend_mode: BlendMode::DestinationOver,
        ..Default::default()
    };
    bitmap.draw_pixmap(
        lengths[0].round() as i32,
        lengths[1].round() as i32,
        layer.as_ref(),
        &paint,
        Transform::identity(),
        None,
    );
}

fn color_filter(bitmap: &mut Pixmap, name: &str, amount: f32) {
    let a = amount.max(0.);
    if name == "opacity" {
        let alpha = a.min(1.);
        for byte in bitmap.data_mut() {
            *byte = (*byte as f32 * alpha).round() as u8;
        }
        return;
    }
    let mut matrix = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let mut bias = 0.;
    match name {
        "brightness" | "contrast" | "invert" => {
            let slope = if name == "invert" {
                1. - 2. * a.min(1.)
            } else {
                a
            };
            bias = if name == "brightness" {
                0.
            } else {
                (1. - slope) / 2.
            };
            for (i, row) in matrix.iter_mut().enumerate() {
                row[i] = slope;
            }
        }
        "sepia" | "grayscale" | "saturate" => {
            let gray = [0.2126, 0.7152, 0.0722];
            let sat = [0.213, 0.715, 0.072];
            let target = match name {
                "sepia" => [
                    [0.393, 0.769, 0.189],
                    [0.349, 0.686, 0.168],
                    [0.272, 0.534, 0.131],
                ],
                "grayscale" => [gray; 3],
                _ => [sat; 3],
            };
            let factor = if name == "saturate" {
                1. - a
            } else {
                a.min(1.)
            };
            for (row, goal) in matrix.iter_mut().zip(target) {
                for (cell, s) in row.iter_mut().zip(goal) {
                    *cell += factor * (s - *cell);
                }
            }
        }
        "hue-rotate" => {
            let (s, c) = amount.sin_cos();
            matrix = [
                [
                    0.213 + 0.787 * c - 0.213 * s,
                    0.715 - 0.715 * c - 0.715 * s,
                    0.072 - 0.072 * c + 0.928 * s,
                ],
                [
                    0.213 - 0.213 * c + 0.143 * s,
                    0.715 + 0.285 * c + 0.140 * s,
                    0.072 - 0.072 * c - 0.283 * s,
                ],
                [
                    0.213 - 0.213 * c - 0.787 * s,
                    0.715 - 0.715 * c + 0.715 * s,
                    0.072 + 0.928 * c + 0.072 * s,
                ],
            ];
        }
        _ => return,
    }
    for px in bitmap.data_mut().chunks_exact_mut(4) {
        if px[3] == 0 {
            continue;
        }
        let (r, g, b, alpha) = (px[0] as f32, px[1] as f32, px[2] as f32, px[3] as f32);
        for (component, row) in px[..3].iter_mut().zip(&matrix) {
            *component = (r * row[0] + g * row[1] + b * row[2] + bias * alpha)
                .round()
                .clamp(0., alpha) as u8;
        }
    }
}

pub(crate) fn apply(bitmap: &mut Pixmap, list: &str, scale: f32) {
    apply_list(bitmap, list, scale, false)
}

pub(super) fn apply_list(bitmap: &mut Pixmap, mut list: &str, scale: f32, mirror: bool) {
    while let Some((name, rest)) = list.trim_start().split_once('(') {
        let mut depth = 1;
        let Some(end) = rest.find(|c| {
            if c == '(' {
                depth += 1;
            } else if c == ')' {
                depth -= 1;
            }
            depth == 0
        }) else {
            return;
        };
        let arg = rest[..end].trim();
        list = &rest[end + 1..];
        let name = name.to_ascii_lowercase();
        match name.as_str() {
            "blur" => blur(bitmap, distance(arg).unwrap_or(0.) * scale, mirror),
            "drop-shadow" => shadow(bitmap, arg, scale),
            "hue-rotate" => color_filter(bitmap, &name, angle(arg).unwrap_or(0.)),
            _ => {
                if let Some(factor) = scalar(arg) {
                    color_filter(bitmap, &name, factor);
                }
            }
        }
    }
}
