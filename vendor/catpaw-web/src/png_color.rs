//! Color conversion from PNG declarations to the 8-bit sRGB paint surface.
//! Apply the same transform to the poster, every frame and progressive rows.
const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Transform {
    Power(u32),
    DisplayP3,
    LinearP3,
}

fn number(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

const SRGB_PRIMARIES: [u32; 8] = [31270, 32900, 64000, 33000, 30000, 60000, 15000, 6000];

/// Keep the regular PNG decode path allocation free. Inspect only color
/// declarations before IDAT. Don't give invalid or unsupported profiles
/// an inferred transfer curve.
pub(super) fn transform(bytes: &[u8]) -> Option<Transform> {
    let mut bytes = bytes.strip_prefix(SIGNATURE)?;
    let (mut gamma, mut primaries, mut higher) = (None, false, false);
    while let Some(header) = bytes.get(..8) {
        let kind = &header[4..8];
        if matches!(kind, b"IDAT" | b"IEND") {
            break;
        }
        let n = usize::try_from(number(&header[..4])?).ok()?;
        let end = n.checked_add(8)?;
        let next = end.checked_add(4)?;
        let data = bytes.get(8..end)?;
        let crc = number(bytes.get(end..next)?)?;
        if matches!(kind, b"cICP" | b"iCCP" | b"sRGB" | b"gAMA" | b"cHRM")
            && crc32fast::hash(&bytes[4..end]) == crc
        {
            match kind {
                b"cICP" => match data {
                    [12, 13, 0, 1] => return Some(Transform::DisplayP3),
                    [12, 8, 0, 1] => return Some(Transform::LinearP3),
                    [1, 8, 0, 1] => return Some(Transform::Power(100000)),
                    [1, 13, 0, 1] => return None,
                    _ => {}
                },
                b"sRGB" | b"iCCP" => higher = true,
                b"gAMA" => gamma = number(data).filter(|&v| v > 0),
                b"cHRM" => {
                    primaries = data.len() == 32
                        && data
                            .chunks_exact(4)
                            .zip(SRGB_PRIMARIES)
                            // The entries are decimal chromaticities in units
                            // of 1/100000. Allow a last-place rounding difference
                            // when they have made a round trip through fixed point.
                            .all(|(v, g)| number(v).is_some_and(|x| x.abs_diff(g) <= 1))
                }
                _ => {}
            }
        }
        bytes = bytes.get(next..)?;
    }
    if primaries && !higher {
        gamma.map(Transform::Power)
    } else {
        None
    }
}

fn encode(value: f64) -> u8 {
    let v = if value <= 0.0031308 {
        12.92 * value
    } else {
        1.055 * value.powf(1. / 2.4) - 0.055
    };
    (v * 255.).round() as u8
}

pub(super) enum Table {
    Power(Box<[u8; 256]>),
    P3(Box<[f64; 256]>),
}

impl Transform {
    pub(super) fn apply(self, rgba: &mut [u8]) {
        self.prepare().apply(rgba);
    }

    pub(super) fn prepare(self) -> Table {
        if let Self::Power(gamma) = self {
            let exponent = 100000. / f64::from(gamma);
            let curve: [u8; 256] =
                std::array::from_fn(|i| encode((i as f64 / 255.).powf(exponent)));
            return Table::Power(Box::new(curve));
        }
        let linear: [f64; 256] = std::array::from_fn(|i| {
            let v = i as f64 / 255.;
            if self == Self::LinearP3 {
                v
            } else if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        Table::P3(Box::new(linear))
    }
}
impl Table {
    pub(super) fn apply(&self, rgba: &mut [u8]) {
        let linear = match self {
            Self::P3(linear) => linear,
            Self::Power(curve) => {
                for p in rgba.chunks_exact_mut(4) {
                    for c in &mut p[..3] {
                        *c = curve[*c as usize]
                    }
                }
                return;
            }
        };
        // The P3 and sRGB matrices both use a D65 white point.
        let mut last = ([0; 3], [0; 3]);
        for p in rgba.chunks_exact_mut(4) {
            let pixel = [p[0], p[1], p[2]];
            if last.0 != pixel {
                let [r, g, b] = pixel.map(|v| linear[v as usize]);
                last = (
                    pixel,
                    [
                        encode(1.22494018 * r - 0.22494018 * g),
                        encode(-0.04205695 * r + 1.04205695 * g),
                        encode(-0.01963755 * r - 0.07863605 * g + 1.09827360 * b),
                    ],
                );
            }
            p[..3].copy_from_slice(&last.1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chunk(bytes: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
        bytes.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = bytes.len();
        bytes.extend_from_slice(name);
        bytes.extend_from_slice(data);
        let crc = crc32fast::hash(&bytes[start..]);
        bytes.extend_from_slice(&crc.to_be_bytes());
    }
    #[test]
    fn profile_precedence_and_bad_crc() {
        let mut bytes = SIGNATURE.to_vec();
        chunk(&mut bytes, b"gAMA", &45455u32.to_be_bytes());
        assert_eq!(transform(&bytes), None);
        chunk(
            &mut bytes,
            b"cHRM",
            &SRGB_PRIMARIES.map(u32::to_be_bytes).concat(),
        );
        let mut pixel = [128, 64, 64, 103];
        transform(&bytes).unwrap().apply(&mut pixel);
        assert_eq!(pixel, [129, 62, 62, 103]);
        chunk(&mut bytes, b"sRGB", &[0]);
        assert_eq!(transform(&bytes), None);
        chunk(&mut bytes, b"cICP", &[12, 13, 0, 1]);
        assert_eq!(transform(&bytes), Some(Transform::DisplayP3));
        *bytes.last_mut().unwrap() ^= 1;
        assert_eq!(transform(&bytes), None);
    }

    #[test]
    fn fixed_point_rounding_does_not_lose_the_transfer_function() {
        for (delta, recognized) in [(0, true), (1, true), (2, false), (1000, false)] {
            let mut bytes = SIGNATURE.to_vec();
            chunk(&mut bytes, b"gAMA", &50000u32.to_be_bytes());
            let mut xy = SRGB_PRIMARIES;
            xy[0] -= delta;
            xy[7] += delta;
            chunk(&mut bytes, b"cHRM", &xy.map(u32::to_be_bytes).concat());
            assert_eq!(transform(&bytes).is_some(), recognized)
        }
    }

    #[test]
    fn wide_gamut_keeps_alpha_and_clips_out_of_range_channels() {
        let mut p = [
            0, 0, 0, 7, 51, 102, 153, 128, 51, 102, 153, 64, 255, 0, 0, 255,
        ];
        Transform::DisplayP3.apply(&mut p);
        assert_eq!(
            p,
            [
                0, 0, 0, 7, 27, 104, 157, 128, 27, 104, 157, 64, 255, 0, 0, 255
            ]
        );
    }
}
