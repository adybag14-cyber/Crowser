//! Decode packed animation subframes to the same premultiplied sRGB
//! surface used for stills. Retain only frame snapshots and a scratch
//! buffer. A previous frame can be restored by reference.
use super::{IMAGE_BYTES, MAX_FRAMES, Sequence, bytes_for, png_color, progressive_png};
use catpaw_paint::tiny_skia::{IntSize, Pixmap};
use png::{BlendOp, DisposeOp, FrameControl};
use std::{io::Cursor, sync::Arc};

fn draw(dst: &mut [u8], src: &[u8], blend: BlendOp) {
    for (d, p) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        let alpha = u32::from(p[3]);
        if alpha == 255 {
            d.copy_from_slice(p);
            continue;
        }
        if alpha == 0 && blend == BlendOp::Over {
            continue;
        }
        let weight = if blend == BlendOp::Over {
            255 - alpha
        } else {
            0
        };
        for i in 0..3 {
            d[i] = ((u32::from(p[i]) * alpha + u32::from(d[i]) * weight + 127) / 255) as u8;
        }
        d[3] = (alpha + (u32::from(d[3]) * weight + 127) / 255) as u8;
    }
}

fn clear(dest: &mut [u8], stride: usize, rect: FrameControl) {
    for row in dest
        .chunks_exact_mut(stride)
        .skip(rect.y_offset as usize)
        .take(rect.height as usize)
    {
        let start = rect.x_offset as usize * 4;
        row[start..start + rect.width as usize * 4].fill(0);
    }
}

pub(super) fn read(
    bytes: &[u8],
    edge: u32,
    budget: usize,
    start: f64,
    poster: bool,
) -> Option<Sequence> {
    if bytes.len() > IMAGE_BYTES {
        return None;
    }
    let mut decoder =
        png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: IMAGE_BYTES });
    decoder.set_transformations(png::Transformations::EXPAND);
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    let ctl = info.animation_control?;
    let count = ctl.num_frames as usize;
    let (w, h) = info.size();
    let size = IntSize::from_wh(w, h)?;
    if w > edge
        || h > edge
        || count == 0
        || count > MAX_FRAMES
        || info.frame_control.is_none() != poster
    {
        return None;
    }
    let len = bytes_for(w, h)?;
    let total = len.checked_mul(count.checked_add(usize::from(poster))?)?;
    let scratch = reader.output_buffer_size()?;
    if total > budget || scratch > IMAGE_BYTES {
        return None;
    }
    let interlaced = info.interlaced;
    let full_stride = scratch / (h as usize);
    let profile = png_color::transform(bytes).map(png_color::Transform::prepare);
    let mut out = Sequence {
        start,
        period: 0.,
        plays: (ctl.num_plays > 0).then_some(ctl.num_plays),
        bytes: total,
        frames: Vec::with_capacity(count),
        poster: None,
    };
    let stride = w as usize * 4;
    let mut temp = vec![0; scratch];
    let mut row = Vec::with_capacity(stride);
    let mut base: Option<(usize, Option<FrameControl>)> = None;
    for index in 0..count + usize::from(poster) {
        let frame = reader.next_frame(&mut temp).ok()?;
        let is_poster = poster && index == 0;
        let rect = if is_poster {
            FrameControl {
                width: w,
                height: h,
                ..FrameControl::default()
            }
        } else {
            reader.info().frame_control?
        };
        if rect.width == 0
            || rect.height == 0
            || rect.width != frame.width
            || rect.height != frame.height
            || rect.x_offset.checked_add(rect.width)? > w
            || rect.y_offset.checked_add(rect.height)? > h
        {
            return None;
        }
        let src_stride = if interlaced {
            full_stride
        } else {
            frame.line_size
        };
        let mut picture =
            if rect.blend_op == BlendOp::Source && frame.width == w && frame.height == h {
                vec![0; len]
            } else if let Some((prev, erase)) = base {
                let mut data = out.frames[prev].1.data().to_vec();
                if let Some(area) = erase {
                    clear(&mut data, stride, area);
                }
                data
            } else {
                vec![0; len]
            };
        for y in 0..rect.height as usize {
            let offset = y.checked_mul(src_stride)?;
            let samples = temp.get(offset..offset.checked_add(frame.line_size)?)?;
            progressive_png::rgba(samples, frame.color_type, frame.bit_depth, &mut row)?;
            if row.len() != rect.width as usize * 4 {
                return None;
            }
            // Convert the source before blending it with previous pixels.
            if let Some(profile) = &profile {
                profile.apply(&mut row)
            }
            let offset = (y + rect.y_offset as usize) * stride + rect.x_offset as usize * 4;
            draw(
                &mut picture[offset..offset + row.len()],
                &row,
                rect.blend_op,
            );
        }
        let image = Arc::new(Pixmap::from_vec(picture, size)?);
        if is_poster {
            out.poster = Some(image);
            continue;
        }
        let den = if rect.delay_den == 0 {
            100
        } else {
            rect.delay_den
        };
        let ms = 1000. * f64::from(rect.delay_num) / f64::from(den);
        out.period += if ms < 11. { 100. } else { ms };
        let current = out.frames.len();
        out.frames.push((out.period, image));
        match rect.dispose_op {
            DisposeOp::None => base = Some((current, None)),
            DisposeOp::Background => base = Some((current, Some(rect))),
            DisposeOp::Previous => {}
        }
    }
    reader.finish().ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn over_opaque_never_creates_a_translucent_seam() {
        for a in 0u8..=255 {
            let mut dest = [0, 0, 0, 255];
            draw(&mut dest, &[0, 0, 255, a], BlendOp::Over);
            assert_eq!(dest, [0, 0, a, 255]);
        }
    }

    #[test]
    fn sixteen_bit_subframes_and_previous_disposal_keep_unaffected_pixels() {
        let mut bytes = vec![];
        {
            let mut enc = png::Encoder::new(&mut bytes, 2, 1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Sixteen);
            enc.set_animated(4, 1).unwrap();
            enc.set_frame_delay(1, 10).unwrap();
            let mut writer = enc.write_header().unwrap();
            let red = [255, 255, 0, 0, 0, 0, 255, 255];
            let blue = [0, 0, 0, 0, 255, 255, 128, 0];
            writer.write_image_data(&[red, red].concat()).unwrap();
            writer.set_frame_dimension(1, 1).unwrap();
            writer.set_frame_position(1, 0).unwrap();
            writer.set_dispose_op(DisposeOp::Previous).unwrap();
            writer.set_blend_op(BlendOp::Over).unwrap();
            writer.write_image_data(&blue).unwrap();
            writer.set_frame_position(0, 0).unwrap();
            writer.set_dispose_op(DisposeOp::Background).unwrap();
            writer.set_blend_op(BlendOp::Source).unwrap();
            writer.write_image_data(&blue).unwrap();
            writer.set_frame_position(1, 0).unwrap();
            writer.write_image_data(&red).unwrap();
            writer.finish().unwrap();
        }
        assert!(read(&bytes, 2, 31, 0., false).is_none());
        assert!(read(&bytes, 1, 32, 0., false).is_none());
        let seq = read(&bytes, 2, 32, 0., false).unwrap();
        assert_eq!(seq.at(150.).data(), &[255, 0, 0, 255, 127, 0, 128, 255]);
        assert_eq!(seq.at(250.).data(), &[0, 0, 128, 128, 255, 0, 0, 255]);
        assert_eq!(seq.at(550.).data(), &[0, 0, 0, 0, 255, 0, 0, 255]);
    }
}
