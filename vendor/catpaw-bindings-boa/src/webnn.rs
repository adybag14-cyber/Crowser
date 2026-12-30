//! Bounded CPU tensor kernels for WebNN. The JS binding owns graph
//! validation and object lifetimes. This layer checks the actual byte
//! lengths and dimensions before reading any caller-supplied storage.
#[path = "webnn_math.rs"]
mod math;
#[path = "webnn_rnn.rs"]
mod recurrent;

use super::*;
use float16::f16 as Half;
use serde_json::Value as Json;

pub(super) const NAMES: &[&str] = &[
    "ML",
    "MLContext",
    "MLGraph",
    "MLGraphBuilder",
    "MLOperand",
    "MLTensor",
];
const MAX_BYTES: usize = 64 * 1024 * 1024;
const RANK: usize = 8;
type Checked<T> = Result<T, &'static str>;

pub(super) fn api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    const KEY: &str = "[[WebNN]]";
    if let Some(api) = rt.builtins.borrow().get(KEY).and_then(JsValue::as_object) {
        return Ok(api);
    }
    let kernel = function(
        ctx,
        NativeFunction::from_fn_ptr(dispatch),
        "execute",
        2,
        false,
    );
    let copy = NativeFunction::from_copy_closure(|_, args, ctx| {
        let source = string_from_js(arg(args, 0), ctx)?;
        if source.len() > 256 * 1024 {
            return Err(type_error("Invalid support description"));
        }
        let description: Json =
            serde_json::from_str(&source).map_err(|_| type_error("Invalid support description"))?;
        Ok(JsValue::host_dictionary_factory(&description, ctx)?.into())
    });
    let copy = function(ctx, copy, "dictionary", 1, false);
    let extra = ctx.eval(boa_engine::Source::from_bytes(include_str!(
        "extensions/webnn_math.js"
    )))?;
    let api = extension_call(
        ctx,
        include_str!("extensions/webnn.js"),
        &[kernel.into(), copy.into(), extra],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    rt.builtins.borrow_mut().insert(KEY, api.clone().into());
    Ok(api)
}

fn dispatch(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if args.len() < 3 || args.len() > 258 {
        return Err(type_error("Invalid operand count"));
    }
    let text = string_from_js(&args[0], ctx)?;
    if text.len() > 256 * 1024 {
        return Err(type_error("Operator metadata is too large"));
    }
    let job: Json = serde_json::from_str(&text).map_err(|_| type_error("Invalid operator"))?;
    let output = args[1].as_object().ok_or_else(illegal_invocation)?;
    let mut inputs = Vec::with_capacity(args.len() - 2);
    for arg in &args[2..] {
        let object = arg.as_object().ok_or_else(illegal_invocation)?;
        if JsObject::equals(&object, &output) {
            return Err(type_error("Aliased tensor data"));
        }
        inputs.push(JsArrayBuffer::from_object(object)?);
    }
    let output = JsArrayBuffer::from_object(output)?;
    let specs = job["inputs"]
        .as_array()
        .filter(|v| v.len() == inputs.len())
        .ok_or_else(illegal_invocation)?;
    let data = inputs
        .iter()
        .map(|b| b.data().ok_or_else(illegal_invocation))
        .collect::<JsResult<Vec<_>>>()?;
    let args = data
        .iter()
        .zip(specs)
        .map(|(bytes, spec)| {
            Ok(View {
                desc: Descriptor::from(spec, bytes.len())?,
                bytes,
            })
        })
        .collect::<Checked<Vec<_>>>()
        .map_err(type_error)?;
    let mut bytes = output.data_mut().ok_or_else(illegal_invocation)?;
    let result = Descriptor::from(&job["output"], bytes.len()).map_err(type_error)?;
    run(&job, &args, &result, &mut bytes).map_err(type_error)?;
    Ok(JsValue::undefined())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    F32,
    F16,
    I8,
    U8,
    I32,
    U32,
    I64,
    U64,
}
impl Kind {
    fn width(self) -> usize {
        match self {
            Self::F16 => 2,
            Self::F32 | Self::I32 | Self::U32 => 4,
            Self::I64 | Self::U64 => 8,
            _ => 1,
        }
    }
    fn integer(self) -> bool {
        !matches!(self, Self::F32 | Self::F16)
    }
    fn write(self, dst: &mut [u8], index: usize, n: f64) {
        let k = index * self.width();
        match self {
            Self::F32 => dst[k..k + 4].copy_from_slice(&(n as f32).to_ne_bytes()),
            Self::F16 => dst[k..k + 2].copy_from_slice(&Half::from_f64(n).to_bits().to_ne_bytes()),
            Self::I8 => dst[k] = n as i8 as u8,
            Self::U8 => dst[k] = n as u8,
            Self::I32 => dst[k..k + 4].copy_from_slice(&(n as i32).to_ne_bytes()),
            Self::U32 => dst[k..k + 4].copy_from_slice(&(n as u32).to_ne_bytes()),
            Self::I64 => dst[k..k + 8].copy_from_slice(&(n as i64).to_ne_bytes()),
            Self::U64 => dst[k..k + 8].copy_from_slice(&(n as u64).to_ne_bytes()),
        }
    }
    fn write_int(self, dst: &mut [u8], index: usize, n: i128) {
        let k = index * self.width();
        match self {
            Self::I8 | Self::U8 => dst[k] = n as u8,
            Self::I32 | Self::U32 => dst[k..k + 4].copy_from_slice(&(n as u32).to_ne_bytes()),
            Self::I64 | Self::U64 => dst[k..k + 8].copy_from_slice(&(n as u64).to_ne_bytes()),
            _ => self.write(dst, index, n as f64),
        }
    }
}

#[derive(Clone, Debug)]
struct Descriptor {
    kind: Kind,
    shape: Vec<usize>,
    len: usize,
}
impl Descriptor {
    fn from(spec: &Json, size: usize) -> Checked<Self> {
        let kind = match spec["dataType"].as_str() {
            Some("float16") => Kind::F16,
            Some("float32") => Kind::F32,
            Some("int32") => Kind::I32,
            Some("uint32") => Kind::U32,
            Some("int8") => Kind::I8,
            Some("uint8") => Kind::U8,
            Some("int64") => Kind::I64,
            Some("uint64") => Kind::U64,
            _ => return Err("Unsupported tensor type"),
        };
        let dims = spec["shape"]
            .as_array()
            .filter(|a| a.len() <= RANK)
            .ok_or("Invalid tensor rank")?;
        let mut shape = Vec::with_capacity(dims.len());
        let mut len = 1usize;
        for dim in dims {
            let n = dim
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .filter(|n| *n > 0)
                .ok_or("Invalid dimension")?;
            len = len.checked_mul(n).ok_or("Tensor too large")?;
            shape.push(n);
        }
        if size > MAX_BYTES || len.checked_mul(kind.width()) != Some(size) {
            return Err("Tensor byte length mismatch");
        }
        Ok(Self { kind, shape, len })
    }
}
struct View<'a> {
    desc: Descriptor,
    bytes: &'a [u8],
}
impl View<'_> {
    fn at<const N: usize>(&self, i: usize) -> [u8; N] {
        self.bytes[i * N..(i + 1) * N]
            .try_into()
            .expect("checked element width")
    }
    fn float(&self, i: usize) -> f64 {
        match self.desc.kind {
            Kind::F16 => Half::from_bits(u16::from_ne_bytes(self.at(i))).to_f64(),
            Kind::F32 => f32::from_ne_bytes(self.at(i)) as f64,
            _ => self.int(i) as f64,
        }
    }
    fn int(&self, i: usize) -> i128 {
        match self.desc.kind {
            Kind::I8 => self.bytes[i] as i8 as i128,
            Kind::U8 => self.bytes[i] as i128,
            Kind::I32 => i32::from_ne_bytes(self.at(i)) as i128,
            Kind::U32 => u32::from_ne_bytes(self.at(i)) as i128,
            Kind::I64 => i64::from_ne_bytes(self.at(i)) as i128,
            Kind::U64 => u64::from_ne_bytes(self.at(i)) as i128,
            _ => self.float(i) as i128,
        }
    }
}

// Right-aligned broadcasting, with cheap paths for scalars and exact matches.
enum Index {
    Flat,
    Scalar,
    Strided([usize; RANK]),
}
impl Index {
    fn new(src: &[usize], out: &[usize]) -> Checked<Self> {
        if src == out {
            return Ok(Self::Flat);
        }
        if src.len() > out.len() {
            return Err("Invalid broadcast rank");
        }
        if src.iter().all(|&n| n == 1) {
            return Ok(Self::Scalar);
        }
        let mut strides = [0; RANK];
        let mut stride = 1;
        for (i, &n) in src.iter().rev().enumerate() {
            let axis = out.len() - 1 - i;
            if n != 1 {
                if n != out[axis] {
                    return Err("Invalid broadcast shape");
                }
                strides[axis] = stride;
                stride *= n;
            }
        }
        Ok(Self::Strided(strides))
    }
    fn offset(&self, mut i: usize, out: &[usize]) -> usize {
        match self {
            Self::Flat => i,
            Self::Scalar => 0,
            Self::Strided(strides) => {
                let mut pos = 0;
                for a in (0..out.len()).rev() {
                    pos += i % out[a] * strides[a];
                    i /= out[a];
                }
                pos
            }
        }
    }
}

fn truth(v: bool) -> f64 {
    if v { 1. } else { 0. }
}

fn run(job: &Json, args: &[View<'_>], dst: &Descriptor, data: &mut [u8]) -> Checked<()> {
    let op = job["op"].as_str().ok_or("Missing operation")?;
    let first = args.first().ok_or("Missing argument")?;
    let options = &job["options"];
    match op {
        "gather" | "gatherElements" | "gatherND" | "scatterElements" | "scatterND" => {
            return math::indexed(op, args, dst, data, options);
        }
        "quantizeLinear" | "dequantizeLinear" => return math::quantize(op, args, dst, data),
        "resample2d" => return math::resample(first, dst, data, options),
        "gru" | "gruCell" | "lstm" | "lstmCell" => {
            return recurrent::run(op, args, dst, data, options);
        }
        "matmul" | "gemm" => return math::matrix(args, dst, data, options),
        "instanceNormalization" | "layerNormalization" | "batchNormalization" => {
            return math::normalize(op, args, dst, data, options);
        }
        "conv2d" | "convTranspose2d" | "maxPool2d" | "averagePool2d" | "l2Pool2d" => {
            return math::spatial(op, args, dst, data, options);
        }
        _ => {}
    }
    if matches!(op, "identity" | "reshape") {
        if first.desc.kind != dst.kind || first.bytes.len() != data.len() {
            return Err("Invalid view");
        }
        data.copy_from_slice(first.bytes);
        return Ok(());
    }
    if op.starts_with("reduce") || matches!(op, "argMax" | "argMin" | "softmax" | "cumulativeSum") {
        return reduce(op, first, dst, data, options);
    }
    if matches!(
        op,
        "transpose"
            | "expand"
            | "tile"
            | "slice"
            | "reverse"
            | "concat"
            | "split"
            | "pad"
            | "triangular"
    ) {
        return transform(op, args, dst, data, options);
    }
    let indices = args
        .iter()
        .map(|src| Index::new(&src.desc.shape, &dst.shape))
        .collect::<Checked<Vec<_>>>()?;
    let number = |key: &str, fallback| option_number(&options[key], fallback);
    let alpha = number("alpha", 1.);
    let beta = number("beta", 0.);
    let low = number("minValue", f64::NEG_INFINITY);
    let high = number("maxValue", f64::INFINITY);
    if low > high {
        return Err("Invalid clamp range");
    }
    let at = |arg: usize, i| indices[arg].offset(i, &dst.shape);
    if op == "where" && args.len() == 3 {
        if args[1].desc.kind != dst.kind || args[2].desc.kind != dst.kind {
            return Err("Incompatible alternatives");
        }
        let w = dst.kind.width();
        for i in 0..dst.len {
            let k = if first.int(at(0, i)) != 0 { 1 } else { 2 };
            let p = at(k, i) * w;
            data[i * w..i * w + w].copy_from_slice(&args[k].bytes[p..p + w]);
        }
        return Ok(());
    }
    if !(1..=2).contains(&args.len()) {
        return Err("Operand count mismatch");
    }
    let integer = first.desc.kind.integer() && args.iter().all(|v| v.desc.kind == first.desc.kind);
    let rhs = args.get(1);
    if integer && op != "clamp" && op != "cast" {
        for i in 0..dst.len {
            let a = first.int(at(0, i));
            let b = rhs.map_or(0, |b| b.int(at(1, i)));
            let n = match op {
                "add" => a + b,
                "sub" => a - b,
                "mul" => a.wrapping_mul(b),
                "div" => a.checked_div(b).unwrap_or(0),
                "max" => a.max(b),
                "min" => a.min(b),
                "pow" if b >= 0 => a.wrapping_pow(b as u32),
                "pow" => 0,
                "abs" => a.abs(),
                "neg" => -a,
                "sign" => a.signum(),
                "relu" => a.max(0),
                "equal" => i128::from(a == b),
                "notEqual" => i128::from(a != b),
                "lesser" => i128::from(a < b),
                "lesserOrEqual" => i128::from(a <= b),
                "greater" => i128::from(a > b),
                "greaterOrEqual" => i128::from(a >= b),
                "logicalNot" => i128::from(a == 0),
                "logicalAnd" => i128::from(a != 0 && b != 0),
                "logicalOr" => i128::from(a != 0 || b != 0),
                "logicalXor" => i128::from((a != 0) ^ (b != 0)),
                _ => return Err("Invalid integer operation"),
            };
            dst.kind.write_int(data, i, n);
        }
        return Ok(());
    }
    if op == "cast" && dst.kind == first.desc.kind && first.bytes.len() == data.len() {
        data.copy_from_slice(first.bytes);
        return Ok(());
    }
    for i in 0..dst.len {
        let a = first.float(at(0, i));
        let b = rhs.map_or(0., |b| b.float(at(1, i)));
        let n = match op {
            "add" => a + b,
            "sub" => a - b,
            "mul" => a * b,
            "div" => a / b,
            "max" => a.max(b),
            "min" => a.min(b),
            "pow" => a.powf(b),
            "equal" => truth(a == b),
            "notEqual" => truth(a != b),
            "lesser" => truth(a < b),
            "lesserOrEqual" => truth(a <= b),
            "greater" => truth(a > b),
            "greaterOrEqual" => truth(a >= b),
            "isNaN" => truth(a.is_nan()),
            "isInfinite" => truth(a.is_infinite()),
            "abs" => a.abs(),
            "neg" => -a,
            "ceil" => a.ceil(),
            "floor" => a.floor(),
            "roundEven" => a.round_ties_even(),
            "erf" => libm::erf(a),
            "exp" => a.exp(),
            "log" => a.ln(),
            "cos" => a.cos(),
            "sin" => a.sin(),
            "tan" => a.tan(),
            "sqrt" => a.sqrt(),
            "reciprocal" => a.recip(),
            "sign" => {
                if a == 0. {
                    0.
                } else {
                    a.signum()
                }
            }
            "cast" => a,
            "clamp" => a.clamp(low, high),
            "linear" => alpha * a + beta,
            "relu" => a.max(0.),
            "leakyRelu" => {
                if a < 0. {
                    alpha * a
                } else {
                    a
                }
            }
            "prelu" => {
                if a < 0. {
                    a * b
                } else {
                    a
                }
            }
            "elu" => {
                if a < 0. {
                    alpha * a.exp_m1()
                } else {
                    a
                }
            }
            "gelu" => 0.5 * a * libm::erfc(-a * std::f64::consts::FRAC_1_SQRT_2),
            "hardSigmoid" => (alpha * a + beta).clamp(0., 1.),
            "hardSwish" => a * (a + 3.).clamp(0., 6.) / 6.,
            "tanh" => a.tanh(),
            "sigmoid" => 1. / (1. + (-a).exp()),
            "softplus" => a.max(0.) + (-a.abs()).exp().ln_1p(),
            "softsign" => a / (1. + a.abs()),
            _ => return Err("Invalid numeric operation"),
        };
        dst.kind.write(data, i, n);
    }
    Ok(())
}

fn integers(value: &Json) -> Checked<Vec<usize>> {
    value
        .as_array()
        .filter(|items| items.len() <= RANK)
        .ok_or("Invalid axes")?
        .iter()
        .map(|n| {
            n.as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .ok_or("Invalid integer")
        })
        .collect()
}
fn option_number(value: &Json, default: f64) -> f64 {
    match value.as_str() {
        Some("NaN") => f64::NAN,
        Some("-0") => -0.0,
        Some("Infinity") => f64::INFINITY,
        Some("-Infinity") => f64::NEG_INFINITY,
        _ => value.as_f64().unwrap_or(default),
    }
}

fn stride(shape: &[usize]) -> [usize; RANK] {
    let mut out = [0; RANK];
    let mut s = 1;
    for i in (0..shape.len()).rev() {
        out[i] = s;
        s *= shape[i];
    }
    out
}
fn reduce(
    op: &str,
    src: &View<'_>,
    dst: &Descriptor,
    out: &mut [u8],
    options: &Json,
) -> Checked<()> {
    let dims = &src.desc.shape;
    let steps = stride(dims);
    let axes = integers(&options["axes"])?;
    if axes.is_empty() && matches!(op, "softmax" | "cumulativeSum" | "argMax" | "argMin") {
        return Err("Missing reduction axis");
    }
    let mut selected = [false; RANK];
    let mut count = 1;
    for &axis in &axes {
        if axis >= dims.len() || selected[axis] {
            return Err("Invalid reduction axis");
        }
        selected[axis] = true;
        count *= dims[axis];
    }
    if op == "softmax" || op == "cumulativeSum" {
        if axes.len() != 1 || &dst.shape != dims || dst.kind != src.desc.kind {
            return Err("Invalid scan");
        }
        let delta = steps[axes[0]];
        for group in 0..src.desc.len / count {
            let first = (group / delta) * delta * count + group % delta;
            let index = |k: usize| first + k * delta;
            if op == "softmax" {
                let peak = (0..count)
                    .map(|k| src.float(index(k)))
                    .fold(f64::NEG_INFINITY, f64::max);
                let sum: f64 = (0..count).map(|k| (src.float(index(k)) - peak).exp()).sum();
                for k in 0..count {
                    let i = index(k);
                    dst.kind.write(out, i, (src.float(i) - peak).exp() / sum);
                }
            } else {
                let exclusive = options["exclusive"] == true;
                let reverse = options["reversed"] == true;
                let mut sum = 0.;
                for k in 0..count {
                    let i = index(if reverse { count - 1 - k } else { k });
                    let next = sum + src.float(i);
                    let n = if exclusive { sum } else { next };
                    if dst.kind.integer() {
                        dst.kind.write_int(out, i, n as i128)
                    } else {
                        dst.kind.write(out, i, n)
                    }
                    sum = next;
                }
            }
        }
        return Ok(());
    }
    if dst.len != src.desc.len / count {
        return Err("Invalid reduction size");
    }
    for i in 0..dst.len {
        let mut residual = i;
        let mut first = 0;
        for k in (0..dims.len()).rev() {
            if !selected[k] {
                first += residual % dims[k] * steps[k];
                residual /= dims[k];
            }
        }
        let index = |mut j: usize| {
            if axes.len() == 1 {
                return first + j * steps[axes[0]];
            }
            let mut position = first;
            for &k in axes.iter().rev() {
                position += steps[k] * (j % dims[k]);
                j /= dims[k];
            }
            position
        };
        // The order of adjacent 64-bit integers is lost after an f64
        // conversion. Compare the original values and keep the first tie.
        if src.desc.kind.integer() && matches!(op, "argMin" | "argMax") {
            let mut best = src.int(first);
            let mut position = 0;
            for k in 1..count {
                let n = src.int(index(k));
                if (op == "argMin" && n < best) || (op == "argMax" && n > best) {
                    best = n;
                    position = k;
                }
            }
            dst.kind.write_int(out, i, position as i128);
            continue;
        }
        let mut value = match op {
            "reduceProduct" => 1.,
            "reduceMax" | "argMax" => f64::NEG_INFINITY,
            "reduceMin" | "argMin" => f64::INFINITY,
            _ => 0.,
        };
        let shift = if op == "reduceLogSumExp" {
            (0..count)
                .map(|k| src.float(index(k)))
                .fold(f64::NEG_INFINITY, f64::max)
        } else {
            0.
        };
        let mut extremum = 0usize;
        for k in 0..count {
            let x = src.float(index(k));
            match op {
                "reduceProduct" => value *= x,
                "reduceMin" | "argMin" => {
                    if x < value {
                        value = x;
                        extremum = k
                    }
                }
                "reduceMax" | "argMax" => {
                    if x > value {
                        value = x;
                        extremum = k
                    }
                }
                "reduceL1" => value += x.abs(),
                "reduceL2" | "reduceSumSquare" => value += x * x,
                "reduceLogSumExp" => value += (x - shift).exp(),
                "reduceLogSum" | "reduceSum" | "reduceMean" => value += x,
                _ => return Err("Unknown reduction"),
            }
        }
        let answer = match op {
            "reduceMean" => value / count as f64,
            "reduceL2" => value.sqrt(),
            "reduceLogSum" => value.ln(),
            "reduceLogSumExp" => value.ln() + shift,
            "argMin" | "argMax" => extremum as f64,
            _ => value,
        };
        if dst.kind.integer() {
            dst.kind.write_int(out, i, answer as i128)
        } else {
            dst.kind.write(out, i, answer)
        }
    }
    Ok(())
}

fn transform(
    op: &str,
    args: &[View<'_>],
    dst: &Descriptor,
    out: &mut [u8],
    opts: &Json,
) -> Checked<()> {
    let first = &args[0];
    let dims = &first.desc.shape;
    let rank = dims.len();
    let w = dst.kind.width();
    if args.iter().any(|a| a.desc.kind != dst.kind) {
        return Err("Incompatible element types");
    }
    if op == "expand" {
        let index = Index::new(dims, &dst.shape)?;
        for i in 0..dst.len {
            let p = index.offset(i, &dst.shape) * w;
            out[i * w..i * w + w].copy_from_slice(&first.bytes[p..p + w]);
        }
        return Ok(());
    }
    if rank != dst.shape.len() {
        return Err("Invalid output rank");
    }
    let axis = || {
        opts["axis"]
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&a| a < rank)
            .ok_or("Invalid tensor axis")
    };
    if op == "concat" || op == "split" {
        let axis = axis()?;
        let prefix = dims[..axis].iter().product::<usize>();
        let inner = w * dims[axis + 1..].iter().product::<usize>();
        if args.iter().any(|a| {
            a.desc.shape.len() != rank
                || a.desc
                    .shape
                    .iter()
                    .enumerate()
                    .any(|(i, n)| i != axis && *n != dst.shape[i])
        }) {
            return Err("Incompatible dimensions");
        }
        if op == "concat" {
            if args
                .iter()
                .map(|a| a.desc.shape[axis])
                .try_fold(0usize, usize::checked_add)
                != Some(dst.shape[axis])
            {
                return Err("Invalid total length");
            }
            let mut cursor = 0;
            for p in 0..prefix {
                for src in args {
                    let part = src.desc.shape[axis] * inner;
                    out[cursor..cursor + part]
                        .copy_from_slice(&src.bytes[p * part..(p + 1) * part]);
                    cursor += part;
                }
            }
        } else {
            let off = opts["offset"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or("Invalid split")?;
            if off > dims[axis] || dst.shape[axis] > dims[axis] - off {
                return Err("Split outside source");
            }
            let block = dst.shape[axis] * inner;
            for p in 0..prefix {
                let pos = (p * dims[axis] + off) * inner;
                out[p * block..(p + 1) * block].copy_from_slice(&first.bytes[pos..pos + block]);
            }
        }
        return Ok(());
    }
    if op == "triangular" {
        if rank < 2 || dims != &dst.shape {
            return Err("Triangular needs a matrix");
        }
        let columns = dims[rank - 1];
        let rows = dims[rank - 2];
        let k = opts["diagonal"].as_i64().unwrap_or(0);
        let upper = opts["upper"] != false;
        for i in 0..dst.len {
            let diff = (i % columns) as i64 - (i / columns % rows) as i64;
            if if upper { diff >= k } else { diff <= k } {
                out[i * w..i * w + w].copy_from_slice(&first.bytes[i * w..i * w + w]);
            } else {
                out[i * w..i * w + w].fill(0)
            }
        }
        return Ok(());
    }
    let axes = match op {
        "reverse" | "transpose" => integers(&opts["axes"])?,
        _ => Vec::new(),
    };
    let mut reversed = [false; RANK];
    for &a in &axes {
        if a >= rank || reversed[a] {
            return Err("Invalid dimension index");
        }
        reversed[a] = true;
    }
    if op == "transpose" && axes.len() != rank {
        return Err("Invalid permutation");
    }
    let starts = if matches!(op, "slice" | "pad") {
        integers(&opts["starts"])?
    } else {
        vec![0; rank]
    };
    let steps = if op == "slice" {
        integers(&opts["strides"])?
    } else {
        vec![1; rank]
    };
    if starts.len() != rank || steps.len() != rank {
        return Err("Invalid index vectors");
    }
    let strides = stride(dims);
    let mode = opts["mode"].as_str().unwrap_or("constant");
    let fill = option_number(&opts["value"], 0.);
    for i in 0..dst.len {
        let mut j = i;
        let mut source = 0;
        let mut outside = false;
        for d in (0..rank).rev() {
            let len = dst.shape[d];
            let x = j % len;
            j /= len;
            let a = if op == "transpose" { axes[d] } else { d };
            let size = dims[a];
            let coord = match op {
                "slice" => x
                    .checked_mul(steps[d])
                    .and_then(|v| v.checked_add(starts[d]))
                    .ok_or("Invalid slice")?,
                "transpose" => x,
                "reverse" if reversed[d] => size.checked_sub(x + 1).ok_or("Invalid axis length")?,
                "reverse" => x,
                "tile" => x % size,
                "pad" => {
                    if starts[d] > len {
                        return Err("Invalid pad width");
                    }
                    let y = x as i64 - starts[d] as i64;
                    if (0..size as i64).contains(&y) {
                        y as usize
                    } else if mode == "edge" {
                        y.clamp(0, size as i64 - 1) as usize
                    } else if mode == "reflection" && size > 1 {
                        let period = 2 * (size - 1);
                        let pos = y.rem_euclid(period as i64) as usize;
                        pos.min(period - pos)
                    } else {
                        outside = true;
                        break;
                    }
                }
                _ => return Err("Unknown transform"),
            };
            if coord >= size {
                return Err("Source position out of bounds");
            }
            source += coord * strides[a];
        }
        if outside {
            dst.kind.write(out, i, fill)
        } else {
            out[i * w..i * w + w].copy_from_slice(&first.bytes[source * w..source * w + w]);
        }
    }
    Ok(())
}
