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
    "PannerNode",
    "AnalyserNode",
    "ScriptProcessorNode",
    "AudioProcessingEvent",
    "PeriodicWave",
    "MediaElementAudioSourceNode",
    "MediaStreamAudioSourceNode",
    "MediaStreamTrackAudioSourceNode",
    "MediaStreamAudioDestinationNode",
    "ConvolverNode",
    "DynamicsCompressorNode",
    "BiquadFilterNode",
    "IIRFilterNode",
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
    // Resolve the media extension only for nodes which actually need a stream.
    let stream = NativeFunction::from_copy_closure(|_, args, ctx| {
        let bridge = super::media_data::api(ctx)?
            .get(js_string!("streamBridge"), ctx)?
            .as_callable()
            .ok_or_else(illegal_invocation)?;
        bridge.call(&JsValue::undefined(), args, ctx)
    })
    .to_js_function(ctx.realm());
    let api = extension_call(
        ctx,
        include_str!("extensions/offline-audio.js"),
        &[kernel.into(), stream.into()],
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

fn equal_power(pan: f64, left: f64, stereo: Option<f64>, right: bool) -> f64 {
    use std::f64::consts::FRAC_PI_2;
    let Some(r) = stereo else {
        let angle = (pan + 1.) * FRAC_PI_2 / 2.;
        return left * if right { angle.sin() } else { angle.cos() };
    };
    if pan <= 0. {
        let angle = (pan + 1.) * FRAC_PI_2;
        if right {
            r * angle.sin()
        } else {
            left + r * angle.cos()
        }
    } else {
        let angle = pan * FRAC_PI_2;
        if right {
            r + left * angle.sin()
        } else {
            left * angle.cos()
        }
    }
}

type Vector = [f64; 3];
fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(v: Vector) -> Vector {
    let magnitude = dot(v, v).sqrt();
    if magnitude == 0. {
        [0.; 3]
    } else {
        v.map(|x| x / magnitude)
    }
}

// The first fifteen planes hold the source and listener AudioParams. Use the
// listener's orthogonal basis even if the supplied up vector isn't unit length.
fn spatial(job: &Json, args: &[&[u8]], out: &mut [u8], rate: f64, quantum: usize) -> Checked<()> {
    if !matches!(args.len(), 16 | 17) {
        return Err("Invalid spatial inputs");
    }
    let reference = field(job, "refDistance")?;
    let max_distance = field(job, "maxDistance")?;
    let rolloff = field(job, "rolloffFactor")?;
    let inner = field(job, "coneInnerAngle")?.abs() / 2.;
    let outer = field(job, "coneOuterAngle")?.abs() / 2.;
    let outer_gain = field(job, "coneOuterGain")?;
    let model = job["model"].as_str().ok_or("No distance model")?;
    let right = job["right"] == true;
    let hrtf = job["hrtf"] == true;
    let mut low = 0.;
    fill(out, |i| {
        let j = if hrtf { i / quantum * quantum } else { i };
        let vector = |base: usize| {
            [
                read(args[base], j),
                read(args[base + 1], j),
                read(args[base + 2], j),
            ]
        };
        let [x, y, z] = vector(0);
        let [lx, ly, lz] = vector(6);
        let delta = [x - lx, y - ly, z - lz];
        let distance = dot(delta, delta).sqrt();
        let source = unit(delta);
        let d = distance.max(reference);
        let attenuation = match model {
            "linear" if max_distance == reference => 1. - rolloff.min(1.),
            "linear" => {
                1. - rolloff.min(1.) * (d.min(max_distance) - reference)
                    / (max_distance - reference)
            }
            _ if reference == 0. => 0.,
            "exponential" => (d / reference).powf(-rolloff),
            _ => reference / (reference + rolloff * (d - reference)),
        };
        let orientation = unit(vector(3));
        let cone = if distance == 0. || orientation == [0.; 3] || inner >= 180. {
            1.
        } else {
            let angle = (-dot(orientation, source))
                .clamp(-1., 1.)
                .acos()
                .to_degrees();
            if angle <= inner {
                1.
            } else if angle >= outer {
                outer_gain
            } else {
                1. + (outer_gain - 1.) * (angle - inner) / (outer - inner)
            }
        };
        let gain = attenuation * cone;
        let forward = unit(vector(9));
        let [a, b, c] = forward;
        let [u, v, w] = vector(12);
        let side = unit([b * w - c * v, c * u - a * w, a * v - b * u]);
        let lateral = dot(source, side).clamp(-1., 1.);
        let front = dot(source, forward);
        if !hrtf {
            let pan = lateral.atan2(front.abs()) / std::f64::consts::FRAC_PI_2;
            // Panning and distance attenuation are successive operations on
            // render-quantum buffers, each storing 32-bit samples.
            let panned = equal_power(
                pan,
                read(args[15], i),
                args.get(16).map(|r| read(r, i)),
                right,
            );
            return f64::from((gain as f32) * (panned as f32));
        }

        // Analytic head model. Woodworth interaural delay for an 8.75 cm
        // sphere, a one-pole acoustic shadow and a short pinna reflection.
        let ear = if right { lateral } else { -lateral };
        let far = (-ear).max(0.);
        let delay = 0.0875 / 343. * (far.asin() + far) * rate;
        let [p, q, r] = side;
        let elevation = dot(source, [q * c - r * b, r * a - p * c, p * b - q * a]);
        let mono = |at: f64| {
            if args.len() == 16 {
                interpolate(args[15], at)
            } else {
                (interpolate(args[15], at) + interpolate(args[16], at)) * 0.5
            }
        };
        let at = i as f64 - delay;
        let input =
            mono(at) + 0.22 * mono(at - (0.00012 - 0.00005 * elevation + 0.00002 * front) * rate);
        let alpha = 1. - (-std::f64::consts::TAU * 1500. / rate).exp();
        low += alpha * (input - low);
        gain * (input + far * 0.85 * (low - input)) * (1. + 0.25 * ear)
    });
    Ok(())
}

// Numerator and denominator in ascending powers of z^-1. Keep double
// precision in the recursion, including for time-varying coefficients.
fn biquad(kind: &str, rate: f64, [freq, detune, q, gain]: [f64; 4]) -> ([f64; 3], [f64; 3]) {
    let f = (freq * (detune / 1200.).exp2() * 2. / rate).clamp(0., 1.);
    let (s, c) = (std::f64::consts::PI * f).sin_cos();
    let a = 10f64.powf(gain / 40.);
    let flat = |v| ([v, 0., 0.], [1., 0., 0.]);
    if f == 0. || f == 1. {
        return flat(match kind {
            "lowpass" => f,
            "highpass" => 1. - f,
            "bandpass" => 0.,
            "lowshelf" if f == 1. => a * a,
            "highshelf" if f == 0. => a * a,
            _ => 1.,
        });
    }
    let alpha = s / (2. * q.max(0.));
    let beta = s * (2. * a).sqrt();
    let a1 = -2. * c;
    match kind {
        "lowpass" | "highpass" => {
            let d = s / (2. * 10f64.powf(q / 20.));
            let k = if kind == "lowpass" { 1. } else { -1. };
            let v = (1. - k * c) / 2.;
            ([v, 2. * k * v, v], [1. + d, a1, 1. - d])
        }
        "lowshelf" | "highshelf" => {
            let k = if kind == "lowshelf" { 1. } else { -1. };
            let b = a + 1. - k * (a - 1.) * c;
            let d = a + 1. + k * (a - 1.) * c;
            (
                [
                    a * (b + beta),
                    2. * a * (k * (a - 1.) - (a + 1.) * c),
                    a * (b - beta),
                ],
                [d + beta, -2. * (k * (a - 1.) + (a + 1.) * c), d - beta],
            )
        }
        _ if q <= 0. => flat(match kind {
            "peaking" => a * a,
            "bandpass" => 1.,
            "allpass" => -1.,
            _ => 0.,
        }),
        "peaking" => (
            [1. + alpha * a, a1, 1. - alpha * a],
            [1. + alpha / a, a1, 1. - alpha / a],
        ),
        _ => {
            let b = match kind {
                "bandpass" => [alpha, 0., -alpha],
                "notch" => [1., a1, 1.],
                _ => [1. - alpha, a1, 1. + alpha],
            };
            (b, [1. + alpha, a1, 1. - alpha])
        }
    }
}

fn coefficients(job: &Json, key: &str) -> Checked<Vec<f64>> {
    job[key]
        .as_array()
        .filter(|v| (1..=20).contains(&v.len()))
        .ok_or("Invalid filter order")?
        .iter()
        .map(|v| v.as_f64().ok_or("Invalid coefficient"))
        .collect()
}

fn response(frequency: f64, rate: f64, b: &[f64], a: &[f64], phase: bool) -> f64 {
    if !(0.0..=rate / 2.).contains(&frequency) {
        return f64::NAN;
    }
    let (s, c) = (-std::f64::consts::TAU * frequency / rate).sin_cos();
    let eval = |coeff: &[f64]| {
        coeff
            .iter()
            .rev()
            .fold((0., 0.), |(x, y), v| (x * c - y * s + v, x * s + y * c))
    };
    let (x, y) = eval(b);
    let (u, v) = eval(a);
    if phase {
        (y * u - x * v).atan2(x * u + y * v)
    } else {
        x.hypot(y) / u.hypot(v)
    }
}

// Radix-2 transform shared by the analyser and long impulse responses.
type Complex = (f64, f64);
fn product((a, b): Complex, (c, d): Complex) -> Complex {
    (a * c - b * d, a * d + b * c)
}
fn fft(data: &mut [Complex], inverse: bool) {
    let n = data.len();
    for i in 1..n {
        let j = i.reverse_bits() >> (usize::BITS - n.trailing_zeros());
        if j > i {
            data.swap(i, j);
        }
    }
    let mut step = 2;
    while step <= n {
        let angle = std::f64::consts::TAU / step as f64 * if inverse { 1. } else { -1. };
        let root = (angle.cos(), angle.sin());
        for block in data.chunks_exact_mut(step) {
            let (even, odd) = block.split_at_mut(step / 2);
            let mut power = (1., 0.);
            for (x, y) in even.iter_mut().zip(odd) {
                let t = product(*y, power);
                *y = (x.0 - t.0, x.1 - t.1);
                *x = (x.0 + t.0, x.1 + t.1);
                power = product(power, root);
            }
        }
        step *= 2;
    }
    if inverse {
        for v in data {
            v.0 /= n as f64;
            v.1 /= n as f64;
        }
    }
}

fn convolve(input: &[u8], impulse: &[u8], out: &mut [u8], scale: f64) -> Checked<()> {
    let n = out.len() / 4;
    let m = (impulse.len() / 4).min(n);
    if n.saturating_mul(m) <= 4_194_304 {
        fill(out, |i| {
            scale
                * (0..m.min(i + 1))
                    .map(|j| read(input, i - j) * read(impulse, j))
                    .sum::<f64>()
        });
        return Ok(());
    }
    // Avoid transforming a silent tail and keep the region beyond the
    // finite support of the convolution exactly silent.
    let active = (0..n).rfind(|&i| read(input, i) != 0.).map_or(0, |i| i + 1);
    if active == 0 {
        out.fill(0);
        return Ok(());
    }
    let support = active + m - 1;
    let size = support.next_power_of_two();
    if size > 4_194_304 {
        return Err("Convolution exceeds scratch limit");
    }
    let transform = |buf: &[u8], len: usize| {
        let mut values = vec![(0., 0.); size];
        for (i, x) in values.iter_mut().take(len).enumerate() {
            x.0 = read(buf, i);
        }
        fft(&mut values, false);
        values
    };
    let mut signal = transform(input, active);
    let response = transform(impulse, m);
    for (v, r) in signal.iter_mut().zip(response) {
        *v = product(*v, r);
    }
    fft(&mut signal, true);
    fill(out, |i| if i < support { scale * signal[i].0 } else { 0. });
    Ok(())
}

// A time specified as frame / sampleRate can land a few units in the
// last place either side of the integer after the JS number round trip.
// Preserve genuine sub-sample positions while avoiding an extra frame
// when converting such exact boundary times to indices with ceil().
fn sample_position(seconds: f64, rate: f64) -> f64 {
    let position = seconds * rate;
    let nearest = position.round();
    if (position - nearest).abs() <= 4. * f64::EPSILON * position.abs() {
        nearest
    } else {
        position
    }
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
    let quantum = job["quantum"]
        .as_u64()
        .unwrap_or(128)
        .clamp(1, MAX_SAMPLES as u64) as usize;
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
                let j = if k { i / quantum * quantum } else { i };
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
        Some("response" | "iir") => {
            count(1)?;
            let b = coefficients(job, "b")?;
            let a = coefficients(job, "a")?;
            if job["op"] == "response" {
                let phase = job["phase"] == true;
                fill(out, |i| response(read(args[0], i), rate, &b, &a, phase));
            } else {
                let mut history = [0.; 20];
                fill(out, |i| {
                    let mut sample = 0.;
                    for (k, factor) in b.iter().enumerate().take(i.saturating_add(1)) {
                        sample += factor * read(args[0], i - k);
                    }
                    for (k, factor) in a.iter().enumerate().skip(1) {
                        sample -= factor * history[(i + 20 - k) % 20];
                    }
                    history[i % 20] = sample / a[0];
                    history[i % 20]
                });
            }
        }
        Some("biquad" | "biquadResponse") => {
            let kind = job["kind"].as_str().ok_or("Missing biquad type")?;
            if job["op"] == "biquadResponse" {
                count(1)?;
                let values = coefficients(job, "values")?
                    .try_into()
                    .map_err(|_| "Invalid parameters")?;
                let (b, a) = biquad(kind, rate, values);
                let phase = job["phase"] == true;
                fill(out, |i| response(read(args[0], i), rate, &b, &a, phase));
            } else {
                count(5)?;
                let (mut x1, mut x2, mut y1, mut y2) = (0., 0., 0., 0.);
                fill(out, |i| {
                    let (b, a) = biquad(kind, rate, std::array::from_fn(|k| read(args[k + 1], i)));
                    let x = read(args[0], i);
                    let y = (b[0] * x + b[1] * x1 + b[2] * x2 - a[1] * y1 - a[2] * y2) / a[0];
                    (x2, x1, y2, y1) = (x1, x, y1, y);
                    y
                });
            }
        }
        Some("spectrum") => {
            count(2)?;
            let len = n * 2;
            if !(32..=32768).contains(&len) || !len.is_power_of_two() {
                return Err("Invalid FFT size");
            }
            let smooth = field(job, "smooth")?;
            let mut data = (0..len)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / len as f64;
                    let window = 0.42 - 0.5 * a.cos() + 0.08 * (2. * a).cos();
                    (read(args[0], i) * window, 0.)
                })
                .collect::<Vec<_>>();
            fft(&mut data, false);
            fill(out, |i| {
                smooth * read(args[1], i) + (1. - smooth) * data[i].0.hypot(data[i].1) / len as f64
            });
        }
        Some("convolve") => {
            count(2)?;
            convolve(args[0], args[1], out, field(job, "scale")?)?;
        }
        Some("power") => {
            if !matches!(args.len(), 1 | 2 | 4) || n != 1 {
                return Err("Invalid impulse");
            }
            let samples = args.iter().map(|a| a.len() / 4).sum::<usize>();
            let sum = args
                .iter()
                .map(|a| (0..a.len() / 4).map(|i| read(a, i).powi(2)).sum::<f64>())
                .sum::<f64>();
            fill(out, |_| (sum / samples.max(1) as f64).sqrt());
        }
        Some("compression") => {
            if !matches!(args.len(), 6 | 7) {
                return Err("Invalid compressor inputs");
            }
            let mut reduction = 0.;
            fill(out, |i| {
                let peak = args[5..]
                    .iter()
                    .map(|v| read(v, i).abs())
                    .fold(0., f64::max);
                let threshold = read(args[0], i);
                let knee = read(args[1], i);
                let ratio = read(args[2], i).max(1.);
                let change = |level: f64| {
                    let over = level - threshold;
                    let delta = if over <= 0. {
                        0.
                    } else if over < knee {
                        over * over / (2. * knee)
                    } else {
                        over - knee / 2.
                    };
                    delta * (1. / ratio - 1.)
                };
                let target = change(20. * peak.log10());
                let time = read(args[if target < reduction { 3 } else { 4 }], i);
                let weight = if time == 0. {
                    1.
                } else {
                    1. - (-1. / (time * rate)).exp()
                };
                reduction += weight * (target - reduction);
                if job["meter"] == true {
                    reduction
                } else {
                    10f64.powf((reduction - 0.6 * change(0.)) / 20.)
                }
            });
        }
        Some("spatial") => spatial(job, args, out, rate, quantum)?,
        Some("pan") => {
            if !matches!(args.len(), 2 | 3) {
                return Err("Pan requires one or two inputs");
            }
            let right = job["right"].as_bool() == Some(true);
            fill(out, |i| {
                equal_power(
                    read(args[0], i).clamp(-1., 1.),
                    read(args[1], i),
                    args.get(2).map(|r| read(r, i)),
                    right,
                )
            });
        }
        Some("wave") => {
            count(2)?;
            let harmonics = args[0].len() / 4;
            if !n.is_power_of_two()
                || n > 65536
                || args[0].len() != args[1].len()
                || harmonics > n / 2
            {
                return Err("Invalid wave table");
            }
            // Convert the real cosine and imaginary sine series to a
            // conjugate-symmetric spectrum. Web Audio discards the DC bin.
            let mut bins = vec![(0., 0.); n];
            for i in 1..harmonics {
                let cosine = read(args[0], i) * n as f64 / 2.;
                let sine = read(args[1], i) * n as f64 / 2.;
                bins[i] = (cosine, -sine);
                bins[n - i] = (cosine, sine);
            }
            fft(&mut bins, true);
            let peak = bins.iter().map(|v| v.0.abs()).fold(0., f64::max);
            let scale = if job["normalize"] == true && peak > 0. {
                peak.recip()
            } else {
                1.
            };
            fill(out, |i| bins[i].0 * scale);
        }
        Some("osc") => {
            count(if job["kind"] == "custom" { 3 } else { 2 })?;
            let mut phase = 0.0f64;
            let kind = job["kind"].as_str().ok_or("Missing waveform")?;
            fill(out, |i| {
                if !active(i) {
                    return 0.;
                }
                let f = read(args[0], i) * (read(args[1], i) / 1200.).exp2();
                let v = match kind {
                    "custom" => {
                        let size = args[2].len() / 4;
                        let at = phase * size as f64;
                        let j = at as usize;
                        let first = read(args[2], j);
                        let next = read(args[2], if j + 1 < size { j + 1 } else { 0 });
                        first + (next - first) * at.fract()
                    }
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
            // A source is silent before its exact start instant. At the
            // first sample boundary it has already played a fraction of
            // a frame, at the effective playback rate for this quantum.
            let start_frame = sample_position(start, rate);
            let first = start_frame.ceil() as usize;
            let last = sample_position(end, rate).ceil() as usize;
            let mut position = sample_position(field(job, "offset")?, input).min(len);
            let mut consumed = 0.;
            let length = sample_position(job["duration"].as_f64().unwrap_or(f64::INFINITY), input);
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
                if i < first || i >= last || stopped || consumed >= length {
                    return 0.;
                }
                let delta = input / rate * read(args[1], i) * (read(args[2], i) / 1200.).exp2();
                if !delta.is_finite() {
                    return 0.;
                }
                if i == first {
                    let offset = (i as f64 - start_frame) * delta;
                    position += offset;
                    consumed += offset.abs();
                    if consumed >= length {
                        return 0.;
                    }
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
    fn frame_times_round_trip_at_audio_sample_rates() {
        for rate in [44100., 48000., 96000.] {
            for frame in [7., 80., 512., 21234.] {
                let seconds = frame / rate;
                assert_eq!(sample_position(seconds, rate), frame);
                assert_eq!(sample_position(seconds.next_up(), rate), frame);
                assert!(sample_position((frame + 0.01) / rate, rate) > frame);
            }
        }
    }

    #[test]
    fn fractional_start_advances_the_cursor_before_the_first_audible_sample() {
        let output = samples(
            json!({"op":"buffer","rate":8000,"sourceRate":8000,"start":1.25/8000.,"stop":3.25/8000.,"loopStart":0,"loopEnd":0,"offset":0}),
            &[vec![1., 2., 3., 4., 5.], vec![2.; 5], vec![0.; 5]],
            5,
        );
        assert_eq!(output, [0., 0., 2.5, 4.5, 0.]);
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
