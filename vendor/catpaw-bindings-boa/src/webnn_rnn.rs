//! Recurrent CPU operations. Each independent batch item needs only its
//! current and previous state, irrespective of the number of time steps.
use super::{Checked, Descriptor, Json, View};
#[derive(Clone, Copy)]
enum Activation {
    Sigmoid,
    Relu,
    Tanh,
}
impl Activation {
    fn parse(v: &Json) -> Checked<Self> {
        match v.as_str() {
            Some("sigmoid") => Ok(Self::Sigmoid),
            Some("relu") => Ok(Self::Relu),
            Some("tanh") => Ok(Self::Tanh),
            _ => Err("Unsupported activation"),
        }
    }
    fn apply(self, input: f64) -> f64 {
        match self {
            Self::Sigmoid => 1. / (1. + (-input).exp()),
            Self::Relu => input.max(0.),
            Self::Tanh => input.tanh(),
        }
    }
}

pub(super) fn run(
    op: &str,
    args: &[View<'_>],
    dst: &Descriptor,
    out: &mut [u8],
    opts: &Json,
) -> Checked<()> {
    let cell = op.ends_with("Cell");
    let lstm = op.starts_with("lstm");
    let input = &args[0];
    let gates = if lstm { 4 } else { 3 };
    let dims = &input.desc.shape;
    if dims.len() != if cell { 2 } else { 3 } {
        return Err("Incorrect recurrent rank");
    }
    let steps = if cell { 1 } else { dims[0] };
    let (batch, width) = (dims[dims.len() - 2], dims[dims.len() - 1]);
    let directions = if opts["direction"] == "both" { 2 } else { 1 };
    let h = opts["hidden"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|&n| n > 0 && n <= 65536)
        .ok_or("Invalid hidden size")?;
    let block = h * gates;
    let state_len = batch
        .checked_mul(h)
        .and_then(|v| v.checked_mul(directions))
        .ok_or("Recurrent state is too large")?;
    let sequence = opts["slot"] == "sequence";
    if state_len.checked_mul(if sequence { steps } else { 1 }) != Some(dst.len)
        || [state_len, gates, h + width, steps]
            .into_iter()
            .try_fold(1usize, usize::checked_mul)
            .is_none_or(|cost| cost > 128 * 1024 * 1024)
    {
        return Err("Recurrent operation exceeds the CPU budget");
    }
    let weight = args
        .get(1)
        .filter(|w| w.desc.len == directions * block * width)
        .ok_or("Incorrect weight size")?;
    let recurrent = args
        .get(2)
        .filter(|w| w.desc.len == directions * block * h)
        .ok_or("Incorrect recurrent weight size")?;
    let optional = |name: &str, len: usize| -> Checked<Option<&View<'_>>> {
        if opts[name].is_null() {
            return Ok(None);
        }
        let index = opts[name]
            .as_u64()
            .and_then(|i| usize::try_from(i).ok())
            .ok_or("Invalid matrix index")?;
        Ok(Some(
            args.get(index)
                .filter(|v| v.desc.len == len)
                .ok_or("Invalid recurrent parameter size")?,
        ))
    };
    let bias = optional("bias", directions * block)?;
    let recurrent_bias = optional("recurrentBias", directions * block)?;
    let peephole = optional("peephole", directions * 3 * h)?;
    let initial_hidden = optional("initialHidden", state_len)?;
    let initial_cell = optional("initialCell", state_len)?;
    let activate = Activation::parse(&opts["activations"][0])?;
    let candidate = Activation::parse(&opts["activations"][1])?;
    let output = if lstm {
        Activation::parse(&opts["activations"][2])?
    } else {
        candidate
    };
    let reset_after = opts["resetAfter"] == true;
    let mut old = vec![0.; h];
    let mut next = vec![0.; h];
    let mut cells = vec![0.; h];
    let mut reset = vec![0.; h];
    for dir in 0..directions {
        let reverse = dir == 1 || opts["direction"] == "backward";
        for item in 0..batch {
            let start = (dir * batch + item) * h;
            for j in 0..h {
                old[j] = initial_hidden.map_or(0., |v| v.float(start + j));
                cells[j] = initial_cell.map_or(0., |v| v.float(start + j));
            }
            for t in 0..steps {
                let time = if reverse { steps - 1 - t } else { t };
                let row = (time * batch + item) * width;
                let input_sum = |gate: usize, j: usize| {
                    let k = dir * block + gate * h + j;
                    let mut acc = bias.map_or(0., |b| b.float(k));
                    for p in 0..width {
                        acc += input.float(row + p) * weight.float(k * width + p);
                    }
                    acc
                };
                let state_sum = |gate: usize, j: usize, values: &[f64]| {
                    let k = dir * block + gate * h + j;
                    let mut acc = recurrent_bias.map_or(0., |b| b.float(k));
                    for (p, &v) in values.iter().enumerate() {
                        acc += v * recurrent.float(k * h + p);
                    }
                    acc
                };
                let gate = |g, j| input_sum(g, j) + state_sum(g, j, &old);
                if lstm {
                    let (o, f, g) = if opts["layout"] == "ifgo" {
                        (3, 1, 2)
                    } else {
                        (1, 2, 3)
                    };
                    for j in 0..h {
                        let p = |k| peephole.map_or(0., |m| m.float((dir * 3 + k) * h + j));
                        let i = activate.apply(gate(0, j) + p(0) * cells[j]);
                        let forget = activate.apply(gate(f, j) + p(2) * cells[j]);
                        cells[j] = forget * cells[j] + i * candidate.apply(gate(g, j));
                        next[j] =
                            activate.apply(gate(o, j) + p(1) * cells[j]) * output.apply(cells[j]);
                    }
                } else {
                    let (z, r) = if opts["layout"] == "rzn" {
                        (1, 0)
                    } else {
                        (0, 1)
                    };
                    for j in 0..h {
                        let value = activate.apply(gate(r, j));
                        reset[j] = if reset_after { value } else { value * old[j] };
                    }
                    for j in 0..h {
                        let update = activate.apply(gate(z, j));
                        let value = if reset_after {
                            reset[j] * state_sum(2, j, &old)
                        } else {
                            state_sum(2, j, &reset)
                        };
                        let n = candidate.apply(input_sum(2, j) + value);
                        next[j] = (1. - update) * n + update * old[j];
                    }
                }
                std::mem::swap(&mut old, &mut next);
                if sequence {
                    for (j, &v) in old.iter().enumerate() {
                        dst.kind.write(out, time * state_len + start + j, v);
                    }
                }
            }
            if !sequence {
                let values = if opts["slot"] == "cell" { &cells } else { &old };
                for (j, &v) in values.iter().enumerate() {
                    dst.kind.write(out, start + j, v);
                }
            }
        }
    }
    Ok(())
}
