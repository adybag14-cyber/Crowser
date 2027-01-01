//! Offline Web Audio. Render one planar channel at a time. Metadata
//! cannot describe sizes beyond the actual output and input buffers.
use super::*;
use serde_json::Value as Json;

pub(super) const NAMES: &[&str] = &[
    "AudioBuffer",
    "BaseAudioContext",
    "AudioListener",
    "AudioContext",
    "AudioPlaybackStats",
    "AudioSinkInfo",
    "OfflineAudioContext",
    "OfflineAudioCompletionEvent",
    "AudioNode",
    "AudioDestinationNode",
    "AudioScheduledSourceNode",
    "AudioBufferSourceNode",
    "AudioParam",
    "GainNode",
    "ConstantSourceNode",
    "ChannelMergerNode",
    "ChannelSplitterNode",
    "DelayNode",
    "StereoPannerNode",
    "OscillatorNode",
    "WaveShaperNode",
];

pub(super) fn api(ctx: &mut Context) -> JsResult<JsObject> {
    const KEY: &str = "[[OfflineAudio]]";
    let rt = runtime(ctx);
    if let Some(api) = rt.builtins.borrow().get(KEY).and_then(JsValue::as_object) {
        return Ok(api);
    }
    let kernel = function(
        ctx,
        NativeFunction::from_fn_ptr(process),
        "process",
        2,
        false,
    );
    let api = extension_call(
        ctx,
        include_str!("extensions/offline-audio.js"),
        &[kernel.into()],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    rt.builtins.borrow_mut().insert(KEY, api.clone().into());
    Ok(api)
}

const MAX_SAMPLES: usize = 16 * 1024 * 1024;
type Checked<T> = Result<T, &'static str>;

fn process(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if !(2..=36).contains(&args.len()) {
        return Err(type_error("Invalid audio channel count"));
    }
    let meta = string_from_js(&args[0], ctx)?;
    if meta.len() > 1024 * 1024 {
        return Err(type_error("Oversized audio automation"));
    }
    let op: Json =
        serde_json::from_str(&meta).map_err(|_| type_error("Invalid audio operation"))?;
    let output = args[1].as_object().ok_or_else(illegal_invocation)?;
    let inputs = args[2..]
        .iter()
        .map(|v| {
            let object = v.as_object().ok_or_else(illegal_invocation)?;
            if JsObject::equals(&output, &object) {
                return Err(type_error("Aliased audio output"));
            }
            JsArrayBuffer::from_object(object)
        })
        .collect::<JsResult<Vec<_>>>()?;
    let out = JsArrayBuffer::from_object(output)?;
    let borrows = inputs
        .iter()
        .map(|input| input.data().ok_or_else(illegal_invocation))
        .collect::<JsResult<Vec<_>>>()?;
    let channels = borrows.iter().map(|b| &b[..]).collect::<Vec<_>>();
    let mut dst = out.data_mut().ok_or_else(illegal_invocation)?;
    process_channel(&op, &channels, &mut dst).map_err(type_error)?;
    Ok(JsValue::undefined())
}

#[inline]
fn read(data: &[u8], index: usize) -> f64 {
    let Some(bytes) = index
        .checked_mul(4)
        .and_then(|at| data.get(at..))
        .and_then(|r| r.get(..4))
    else {
        return 0.;
    };
    f64::from(f32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn fill(dst: &mut [u8], mut sample: impl FnMut(usize) -> f64) {
    for (i, bytes) in dst.chunks_exact_mut(4).enumerate() {
        bytes.copy_from_slice(&(sample(i) as f32).to_ne_bytes());
    }
}

fn field(spec: &Json, k: &str) -> Checked<f64> {
    spec[k]
        .as_f64()
        .filter(|v| v.is_finite())
        .ok_or("Missing audio setting")
}

enum Point {
    Set(f64),
    Linear(f64),
    Exponential(f64),
    Target(f64, f64),
    Curve(Vec<f64>, f64),
}
struct Change {
    time: f64,
    point: Point,
}

fn change(meta: &Json) -> Checked<Change> {
    let time = field(meta, "t")?;
    let point = match meta["k"].as_str() {
        Some("set") => Point::Set(field(meta, "v")?),
        Some("lin") => Point::Linear(field(meta, "v")?),
        Some("exp") => Point::Exponential(field(meta, "v")?),
        Some("target") => Point::Target(field(meta, "v")?, field(meta, "d")?),
        Some("curve") => {
            let samples = meta["curve"]
                .as_array()
                .filter(|v| v.len() >= 2)
                .ok_or("Empty curve")?
                .iter()
                .map(|x| x.as_f64().ok_or("Invalid curve value"))
                .collect::<Checked<Vec<_>>>()?;
            let duration = field(meta, "d")?;
            if duration <= 0. {
                return Err("Invalid curve length");
            }
            Point::Curve(samples, duration)
        }
        _ => return Err("Unknown automation event"),
    };
    Ok(Change { time, point })
}

/// Walk a sorted event sequence once, including the value immediately
/// before each target. A curve occupies its full duration before a ramp.
struct Timeline {
    base: f64,
    events: Vec<Change>,
    next: usize,
    initial: f64,
}
impl Timeline {
    fn new(meta: &Json) -> Checked<Self> {
        let base = field(meta, "initial")?;
        let events = meta["events"]
            .as_array()
            .filter(|v| v.len() <= 16384)
            .ok_or("Invalid event list")?
            .iter()
            .map(change)
            .collect::<Checked<Vec<_>>>()?;
        if events.windows(2).any(|v| v[0].time > v[1].time) {
            return Err("Unsorted events");
        }
        Ok(Self {
            base,
            events,
            next: 0,
            initial: base,
        })
    }
    fn at(&mut self, t: f64) -> f64 {
        while let Some(e) = self.events.get(self.next)
            && e.time <= t
        {
            self.initial = self.current(e.time);
            self.next += 1;
        }
        self.current(t)
    }
    fn current(&self, t: f64) -> f64 {
        let mut start = 0.;
        let mut value = self.base;
        if self.next != 0 {
            let e = &self.events[self.next - 1];
            start = e.time;
            value = match &e.point {
                Point::Set(x) | Point::Linear(x) | Point::Exponential(x) => *x,
                Point::Target(x, tau) => {
                    if *tau <= 0. {
                        *x
                    } else {
                        *x + (self.initial - *x) * (-(t - start) / *tau).exp()
                    }
                }
                Point::Curve(values, length) => {
                    let p = (t - start) / length;
                    if p < 1. {
                        let pos = p * (values.len() - 1) as f64;
                        let i = (pos as usize).min(values.len() - 2);
                        return values[i] + (values[i + 1] - values[i]) * (pos - i as f64);
                    }
                    start += length;
                    values[values.len() - 1]
                }
            };
        }
        let Some(next) = self.events.get(self.next) else {
            return value;
        };
        if next.time <= start {
            return value;
        }
        let u = ((t - start) / (next.time - start)).clamp(0., 1.);
        match next.point {
            Point::Linear(to) => value + (to - value) * u,
            Point::Exponential(to) if value * to > 0. => value * (to / value).powf(u),
            _ => value,
        }
    }
}

fn interpolate(src: &[u8], position: f64) -> f64 {
    if position < 0. || position >= (src.len() / 4) as f64 {
        return 0.;
    }
    let i = position as usize;
    let v = read(src, i);
    v + (read(src, i + 1) - v) * (position - i as f64)
}

fn process_channel(job: &Json, args: &[&[u8]], out: &mut [u8]) -> Checked<()> {
    let n = out.len() / 4;
    if n > MAX_SAMPLES
        || out.len() % 4 != 0
        || args
            .iter()
            .any(|b| b.len() % 4 != 0 || b.len() / 4 > MAX_SAMPLES)
    {
        return Err("Invalid audio buffer size");
    }
    let rate = field(job, "rate")?;
    if !(3000.0..=768000.0).contains(&rate) {
        return Err("Unsupported sample rate");
    }
    let count = |m: usize| {
        if args.len() == m {
            Ok(())
        } else {
            Err("Invalid number of audio inputs")
        }
    };
    let start = job["start"].as_f64().unwrap_or(0.);
    let end = job["stop"].as_f64().unwrap_or(f64::INFINITY);
    let first = (start * rate).round() as usize;
    let last = (end * rate).round() as usize;
    let active = |i: usize| i >= first && i < last;
    match job["op"].as_str() {
        Some("param") => {
            let mut timeline = Timeline::new(job)?;
            let k = job["control"].as_bool().unwrap_or(false);
            let offset = job["at"].as_f64().unwrap_or(0.);
            let lo = field(job, "min")?;
            let hi = field(job, "max")?;
            let def = field(job, "default")?;
            if lo > hi {
                return Err("Invalid parameter limits");
            }
            fill(out, |i| {
                let j = if k { i / 128 * 128 } else { i };
                let mut value = timeline.at(offset + j as f64 / rate);
                for channel in args {
                    value += read(channel, j);
                }
                if value.is_nan() {
                    def
                } else {
                    value.clamp(lo, hi)
                }
            });
        }
        Some("constant") => {
            count(1)?;
            fill(out, |i| if active(i) { read(args[0], i) } else { 0. });
        }
        Some("gain") => {
            count(2)?;
            fill(out, |i| read(args[0], i) * read(args[1], i));
        }
        Some("mix") => {
            let scale = job["scale"].as_f64().unwrap_or(1.);
            fill(out, |i| {
                args.iter().map(|a| read(a, i)).sum::<f64>() * scale
            });
        }
        Some("delay") => {
            count(2)?;
            let max = field(job, "max")?.max(0.);
            fill(out, |i| {
                let delay = read(args[1], i).clamp(0., max);
                let pos = i as f64 - delay * rate;
                if pos < 0. && (pos > -1.) {
                    read(args[0], 0) * (1. + pos)
                } else {
                    interpolate(args[0], pos)
                }
            });
        }
        Some("shape") => {
            count(2)?;
            let len = args[1].len() / 4;
            if len < 2 {
                return Err("Empty shaping curve");
            }
            let factor = match job["oversample"].as_str() {
                Some("2x") => 2,
                Some("4x") => 4,
                _ => 1,
            };
            let shape =
                |x: f64| interpolate(args[1], (x.clamp(-1., 1.) + 1.) * 0.5 * (len - 1) as f64);
            fill(out, |i| {
                let value = read(args[0], i);
                if factor == 1 {
                    return shape(value);
                }
                let next = read(args[0], i + 1);
                (0..factor)
                    .map(|j| shape(value + (next - value) * f64::from(j) / f64::from(factor)))
                    .sum::<f64>()
                    / f64::from(factor)
            });
        }
        Some("pan") => {
            if !matches!(args.len(), 2 | 3) {
                return Err("Pan requires one or two inputs");
            }
            let right = job["right"].as_bool() == Some(true);
            fill(out, |i| {
                let p = read(args[0], i).clamp(-1., 1.);
                let l = read(args[1], i);
                let q = std::f64::consts::FRAC_PI_2;
                if args.len() == 2 {
                    let a = (p + 1.) * q / 2.;
                    return l * if right { a.sin() } else { a.cos() };
                }
                let r = read(args[2], i);
                if p <= 0. {
                    let a = (p + 1.) * q;
                    if right { r * a.sin() } else { l + r * a.cos() }
                } else {
                    let a = p * q;
                    if right { r + l * a.sin() } else { l * a.cos() }
                }
            });
        }
        Some("osc") => {
            count(2)?;
            let mut phase = 0.0f64;
            let kind = job["kind"].as_str().ok_or("Missing waveform")?;
            fill(out, |i| {
                if !active(i) {
                    return 0.;
                }
                let f = read(args[0], i) * (read(args[1], i) / 1200.).exp2();
                let v = match kind {
                    "triangle" => 1. - 4. * ((phase + 0.25).fract() - 0.5).abs(),
                    "sawtooth" => 2. * ((phase + 0.5).fract() - 0.5),
                    "square" => {
                        if phase < 0.5 {
                            1.
                        } else {
                            -1.
                        }
                    }
                    _ => (std::f64::consts::TAU * phase).sin(),
                };
                phase = (phase + (f / rate).clamp(-0.5, 0.5)).rem_euclid(1.);
                v
            });
        }
        Some("buffer") => {
            count(3)?;
            let input = field(job, "sourceRate")?;
            if !(3000.0..=768000.0).contains(&input) {
                return Err("Invalid source rate");
            }
            let len = (args[0].len() / 4) as f64;
            let mut position = (field(job, "offset")? * input).min(len);
            let mut consumed = 0.;
            let length = job["duration"].as_f64().unwrap_or(f64::INFINITY) * input;
            let mut a = (field(job, "loopStart")? * input).clamp(0., len);
            let mut b = (field(job, "loopEnd")? * input).clamp(0., len);
            if b <= a {
                a = 0.;
                b = len;
            }
            let repeating = job["loop"].as_bool() == Some(true) && b > a;
            let mut loop_entered = false;
            let mut stopped = false;
            fill(out, |i| {
                if !active(i) || stopped || consumed >= length {
                    return 0.;
                }
                let delta = input / rate * read(args[1], i) * (read(args[2], i) / 1200.).exp2();
                if !delta.is_finite() {
                    return 0.;
                }
                if repeating {
                    if (delta >= 0. && position >= a) || (delta < 0. && position < b) {
                        loop_entered = true;
                    }
                    if loop_entered && (position >= b || position < a) {
                        position = a + (position - a).rem_euclid(b - a);
                    }
                }
                if position < 0. || position >= len {
                    stopped = true;
                    return 0.;
                }
                let v = if repeating && position.floor() + 1. >= b && position < b {
                    let from = read(args[0], position as usize);
                    from + (interpolate(args[0], a) - from) * position.fract()
                } else {
                    interpolate(args[0], position)
                };
                position += delta;
                consumed += delta.abs();
                v
            });
        }
        _ => return Err("Unknown audio operation"),
    }
    Ok(())
}

#[cfg(test)]
mod kernel_checks {
    use super::*;
    use serde_json::json;
    fn samples(spec: Json, inputs: &[Vec<f32>], count: usize) -> Vec<f32> {
        let data: Vec<Vec<u8>> = inputs
            .iter()
            .map(|v| v.iter().flat_map(|x| x.to_ne_bytes()).collect())
            .collect();
        let refs = data.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let mut out = vec![0; 4 * count];
        process_channel(&spec, &refs, &mut out).unwrap();
        (0..count).map(|i| read(&out, i) as f32).collect()
    }
    #[test]
    fn curve_interpolation_uses_the_same_sample_indices_as_gain() {
        let gain = samples(
            json!({"op":"param","rate":8000,"default":1,"min":-100,"max":100,"initial":1,"events":[{"k":"curve","curve":[1,0,1],"t":0,"d":0.0005}]}),
            &[],
            7,
        );
        assert_eq!(gain, [1., 0.5, 0., 0.5, 1., 1., 1.]);
        let output = samples(json!({"op":"gain","rate":8000}), &[vec![2.; 7], gain], 7);
        assert_eq!(output, [2., 1., 0., 1., 2., 2., 2.]);
    }
    #[test]
    fn cursor_respects_loop_boundaries_and_scheduled_silence() {
        let output = samples(
            json!({"op":"buffer","rate":16000,"sourceRate":16000,"start":0.0000625,"stop":0.0004375,"loop":true,"loopStart":0.0000625,"loopEnd":0.0001875,"offset":0}),
            &[vec![1., 2., 3., 4.], vec![1.; 8], vec![0.; 8]],
            8,
        );
        assert_eq!(output, [0., 1., 2., 3., 2., 3., 2., 0.]);
    }
    #[test]
    fn malformed_channel_metadata_is_rejected_before_writing() {
        let mut dst = [9; 16];
        assert!(process_channel(&json!({"op":"pan","rate":44100}), &[], &mut dst).is_err());
        assert!(
            process_channel(
                &json!({"op":"gain","rate":0}),
                &[&[0; 12], &[0; 12]],
                &mut dst
            )
            .is_err()
        );
        assert!(process_channel(&json!({"op":"mix","rate":48000}), &[&[0; 3]], &mut dst).is_err());
        assert_eq!(dst, [9; 16]);
    }
}
