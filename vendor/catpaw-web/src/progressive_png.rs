//! Incomplete interlaced images may have usable scanlines. Keep progressive
//! previews separate from the full image used by canvas and Image.decode().
use super::{IMAGE_BYTES, bytes_for, pixmap};
use catpaw_paint::tiny_skia::Pixmap;
use png::{BitDepth, ColorType, DecodingError, InterlaceInfo};
use std::io::{Cursor, ErrorKind};

/// Only try a progressive preview at a cut in the image-data stream.
/// Complete chunks still go through the decoder's normal consistency checks.
fn cut_in_data(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.get(28) != Some(&1) {
        return false;
    }
    let mut input = &bytes[8..];
    let mut last_image = false;
    while let Some(head) = input.get(..8) {
        let n = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        if n > IMAGE_BYTES {
            return false;
        }
        let kind = &head[4..];
        if kind == b"IEND" || kind == b"acTL" {
            return false;
        }
        last_image = kind == b"IDAT";
        let Some(rest) = input.get(n + 12..) else {
            return last_image;
        };
        input = rest;
    }
    last_image
}

pub(super) fn rgba(data: &[u8], ty: ColorType, depth: BitDepth, row: &mut Vec<u8>) -> Option<()> {
    let step = match depth {
        BitDepth::Eight => 1,
        BitDepth::Sixteen => 2,
        _ => return None,
    };
    let channels = match ty {
        ColorType::Grayscale => 1,
        ColorType::GrayscaleAlpha => 2,
        ColorType::Rgb => 3,
        ColorType::Rgba => 4,
        ColorType::Indexed => return None,
    };
    if data.is_empty() || !data.len().is_multiple_of(step * channels) {
        return None;
    }
    row.clear();
    for p in data.chunks_exact(step * channels) {
        let sample = |i: usize| {
            if step == 1 {
                return p[i];
            }
            let v = u16::from_be_bytes([p[i * 2], p[i * 2 + 1]]);
            ((u32::from(v) + 128) / 257) as u8
        };
        let c = match channels {
            1 => [sample(0), sample(0), sample(0), 255],
            2 => [sample(0), sample(0), sample(0), sample(1)],
            3 => [sample(0), sample(1), sample(2), 255],
            _ => [sample(0), sample(1), sample(2), sample(3)],
        };
        row.extend_from_slice(&c);
    }
    Some(())
}

pub(super) fn decode(bytes: &[u8], edge: u32, budget: usize) -> Option<Pixmap> {
    if bytes.len() > IMAGE_BYTES || !cut_in_data(bytes) {
        return None;
    }
    let mut decoder =
        png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: IMAGE_BYTES });
    decoder.set_transformations(png::Transformations::EXPAND);
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let mut reader = decoder.read_info().ok()?;
    let (w, h) = reader.info().size();
    let size = bytes_for(w, h)?;
    if !reader.info().interlaced
        || w == 0
        || h == 0
        || w > edge
        || h > edge
        || size > budget.min(IMAGE_BYTES)
    {
        return None;
    }
    let (color, depth) = reader.output_color_type();
    let stride = w as usize * 4;
    let mut picture = vec![0; size];
    let mut line = Vec::with_capacity(stride);
    let mut have_row = false;
    loop {
        let next = match reader.next_interlaced_row() {
            Ok(Some(row)) => row,
            Ok(None) => break,
            Err(DecodingError::IoError(err)) if err.kind() == ErrorKind::UnexpectedEof => break,
            Err(_) => return None,
        };
        let InterlaceInfo::Adam7(info) = next.interlace() else {
            return None;
        };
        rgba(next.data(), color, depth, &mut line)?;
        if line.len() > stride {
            return None;
        }
        png::splat_interlaced_row(&mut picture, stride, &line, info, 32);
        have_row = true;
    }
    if !have_row {
        return None;
    }
    if let Some(profile) = super::png_color::transform(bytes) {
        profile.apply(&mut picture)
    }
    pixmap(image::RgbaImage::from_raw(w, h, picture)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    // An 8x8 RGB stream ending at the start of the second IDAT.
    // Only one sample, at (0,0), is present in the first Adam7 pass.
    const FIRST_PASS: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 8, 0, 0, 0, 8, 8, 2,
        0, 0, 1, 60, 106, 25, 74, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 98, 144, 238, 125, 15, 0,
        0, 0, 255, 255, 240, 229, 194, 119, 0, 0, 0, 100, 73, 68, 65, 84,
    ];

    #[test]
    fn preview_requires_whole_scanlines_and_respects_budgets() {
        assert!(decode(FIRST_PASS, 7, 256).is_none());
        assert!(decode(FIRST_PASS, 8, 255).is_none());
        assert!(decode(&FIRST_PASS[..44], 8, 256).is_none());
        assert!(super::super::still(FIRST_PASS, 8).is_none());
        let image = decode(FIRST_PASS, 8, 256).unwrap();
        assert_eq!(image.data()[..4], [27, 141, 239, 255]);
        assert_eq!(image.data().len(), 256);
        let mut bad = FIRST_PASS.to_vec();
        bad[31] ^= 1;
        assert!(decode(&bad, 8, 256).is_none());
    }

    #[test]
    fn progressive_alpha_and_grayscale_are_expanded_to_rgba() {
        let mut row = Vec::new();
        rgba(
            &[0, 0, 128, 128, 255, 255, 64, 64],
            ColorType::GrayscaleAlpha,
            BitDepth::Sixteen,
            &mut row,
        )
        .unwrap();
        assert_eq!(row, [0, 0, 0, 128, 255, 255, 255, 64]);
        rgba(&[3, 7, 11], ColorType::Rgb, BitDepth::Eight, &mut row).unwrap();
        assert_eq!(row, [3, 7, 11, 255]);
    }
}
