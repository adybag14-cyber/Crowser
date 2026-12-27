//! Bounded, in-memory decoding for the headless media timeline.
//! Audio is consumed without an output device. AVC frames are converted
//! to RGBA when painting or drawing the video into a canvas.
use catpaw_paint::tiny_skia::{ColorU8, Pixmap};
use mp4::{MediaType, Mp4Reader};
use rust_h264::{
    decoder::{Frame, OrderedDecoder},
    nal::{self, NalUnitType},
};
use std::io::Cursor;
use symphonia::core::{
    codecs::DecoderOptions, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions,
    probe::Hint,
};
use symphonia::default::{get_codecs, get_probe};

pub(crate) struct Clip {
    pub duration: f64,
    pub clean: bool,
    pub size: (u32, u32),
    video: Option<Box<Video>>,
}

struct Video {
    file: Mp4Reader<Cursor<Vec<u8>>>,
    track: u32,
    timescale: f64,
    length: usize,
    count: u32,
    config: Vec<u8>,
    frame: Pixmap,
    at: f64,
}

impl Clip {
    pub fn open(bytes: Vec<u8>, clean: bool) -> Option<Self> {
        if bytes.len() < 8 || bytes.len() > 16 * 1024 * 1024 {
            return None;
        }
        if bytes.get(4..8) == Some(b"ftyp") {
            let size = bytes.len() as u64;
            let file = Mp4Reader::read_header(Cursor::new(bytes.as_slice()), size).ok()?;
            let track_id = file
                .tracks()
                .iter()
                .find_map(|(&id, t)| matches!(t.media_type(), Ok(MediaType::H264)).then_some(id));
            if let Some(track) = track_id {
                let info = file.tracks().get(&track)?;
                let count = info.sample_count();
                let timescale = f64::from(info.timescale());
                let duration = info.trak.mdia.mdhd.duration as f64 / timescale;
                if !duration.is_finite() || duration <= 0. || count == 0 || count > 300_000 {
                    return None;
                }
                let length = usize::from(
                    info.trak
                        .mdia
                        .minf
                        .stbl
                        .stsd
                        .avc1
                        .as_ref()?
                        .avcc
                        .length_size_minus_one
                        & 3,
                ) + 1;
                let mut config = Vec::new();
                for p in [
                    info.sequence_parameter_set().ok()?,
                    info.picture_parameter_set().ok()?,
                ] {
                    config.extend_from_slice(&(p.len() as u32).to_be_bytes());
                    config.extend_from_slice(p);
                }
                drop(file);
                let file = Mp4Reader::read_header(Cursor::new(bytes), size).ok()?;
                let mut video = Box::new(Video {
                    file,
                    track,
                    timescale,
                    count,
                    length,
                    config,
                    frame: Pixmap::new(1, 1)?,
                    at: 0.,
                });
                video.frame = video.decode(0.)?;
                return Some(Self {
                    duration,
                    clean,
                    size: (video.frame.width(), video.frame.height()),
                    video: Some(video),
                });
            }
        }
        let source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
        let format_options = FormatOptions {
            enable_gapless: true,
            ..Default::default()
        };
        let mut reader = get_probe()
            .format(
                &Hint::new(),
                source,
                &format_options,
                &MetadataOptions::default(),
            )
            .ok()?
            .format;
        let (id, mut decoder) = reader.tracks().iter().find_map(|track| {
            let decoder = get_codecs()
                .make(&track.codec_params, &DecoderOptions::default())
                .ok()?;
            Some((track.id, decoder))
        })?;
        // Count samples first. Repeated floating-point packet-duration
        // additions introduce drift, including at the exact end of a clip.
        let mut frames = 0u64;
        let mut sample_rate = 0;
        for _ in 0..32_768 {
            let Ok(packet) = reader.next_packet() else {
                break;
            };
            if packet.track_id() != id {
                continue;
            }
            let data = decoder.decode(&packet).ok()?;
            let rate = data.spec().rate;
            if rate == 0 || (sample_rate != 0 && rate != sample_rate) {
                return None;
            }
            sample_rate = rate;
            frames += data.frames() as u64;
            if frames > 600 * u64::from(sample_rate) {
                return None;
            }
        }
        if frames == 0 {
            return None;
        }
        let duration = frames as f64 / f64::from(sample_rate);
        Some(Self {
            duration,
            clean,
            size: (0, 0),
            video: None,
        })
    }

    pub fn frame(&mut self, time: f64) -> Option<Pixmap> {
        let video = self.video.as_mut()?;
        if (video.at - time).abs() > 1. / 120. {
            let next = video.decode(time)?;
            video.at = time;
            self.size = (next.width(), next.height());
            video.frame = next;
        }
        Some(video.frame.clone())
    }
}

fn check_nal(nal: &nal::NalUnit<'_>) -> Option<()> {
    if nal.nal_unit_type == NalUnitType::Sps {
        let sps = nal::parse_sps_info(nal).ok()?;
        if sps.coded_width > 1920
            || sps.coded_height > 1088
            || sps.reference_frames > 16
            || sps.bit_depth_luma != 8
        {
            return None;
        }
    }
    Some(())
}

impl Video {
    fn decode(&mut self, at: f64) -> Option<Pixmap> {
        let mut decoder = OrderedDecoder::<u64>::new();
        for unit in nal::parse_avcc(&self.config, 4) {
            check_nal(&unit)?;
            decoder.decode_nal_with_meta(&unit, 0).ok()?;
        }
        let target = (at * self.timescale) as u64;
        let mut from = 1;
        if target > 0 {
            let (mut lo, mut hi) = (1, self.count);
            while lo < hi {
                let mid = (lo + hi).div_ceil(2);
                let sample = self.file.read_sample(self.track, mid).ok()??;
                if sample.start_time <= target {
                    lo = mid
                } else {
                    hi = mid - 1
                }
            }
            from = lo;
            while from > 1
                && lo - from < 240
                && !self.file.read_sample(self.track, from).ok()??.is_sync
            {
                from -= 1;
            }
        }
        let mut latest = None;
        for i in from..=self.count.min(from + 255) {
            let sample = self.file.read_sample(self.track, i).ok()??;
            if sample.bytes.len() > 4 * 1024 * 1024 {
                return None;
            }
            let timestamp = sample
                .start_time
                .saturating_add_signed(i64::from(sample.rendering_offset));
            let units = nal::parse_avcc(&sample.bytes, self.length);
            if units.len() > 4096 {
                return None;
            }
            for unit in units {
                check_nal(&unit)?;
                for (frame, pts) in decoder.decode_nal_with_meta(&unit, timestamp).ok()? {
                    if latest.is_some() && pts > target {
                        return pixels(&latest?);
                    }
                    if target == 0 {
                        return pixels(&frame);
                    }
                    latest = Some(frame);
                }
            }
        }
        for (frame, pts) in decoder.flush_with_meta() {
            if latest.is_some() && pts > target {
                break;
            }
            latest = Some(frame);
        }
        pixels(&latest?)
    }
}

fn pixels(frame: &Frame) -> Option<Pixmap> {
    let (w, h) = (frame.width, frame.height);
    if w == 0 || h == 0 || frame.bit_depth != 8 {
        return None;
    }
    let mut pix = Pixmap::new(w, h)?;
    let chroma = frame.chroma_width() as usize;
    let vertical = if frame.chroma_height() == h { 1 } else { 2 };
    for (i, pixel) in pix.pixels_mut().iter_mut().enumerate() {
        let x = i % w as usize;
        let y = i / w as usize;
        let c = (y / vertical) * chroma + x / 2;
        let luma = 298 * (i32::from(*frame.y.get(i)?) - 16);
        let u = i32::from(*frame.u.get(c)?) - 128;
        let v = i32::from(*frame.v.get(c)?) - 128;
        let channel = |value: i32| ((luma + value + 128) >> 8).clamp(0, 255) as u8;
        *pixel = ColorU8::from_rgba(
            channel(409 * v),
            channel(-100 * u - 208 * v),
            channel(516 * u),
            255,
        )
        .premultiply();
    }
    Some(pix)
}
