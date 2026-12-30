//! CPU matrix products and normalization. Iterate over the reduction
//! dimensions directly instead of expanding the broadcast operands.
use super::{Checked, Descriptor, Index, Json, RANK, View, integers, stride};

fn index(v: &Json, n: usize) -> Checked<usize> {
    v.as_u64()
        .and_then(|v| usize::try_from(v).ok())
        .filter(|&i| i < n)
        .ok_or("Invalid axis")
}
fn budget(factors: &[usize]) -> Checked<()> {
    const MAX_MULTIPLIES: usize = 128 * 1024 * 1024;
    if factors
        .iter()
        .try_fold(1usize, |a, &b| a.checked_mul(b))
        .is_none_or(|n| n > MAX_MULTIPLIES)
    {
        return Err("Matrix operation exceeds the CPU budget");
    }
    Ok(())
}
pub(super) fn matrix(
    args: &[View<'_>],
    dst: &Descriptor,
    out: &mut [u8],
    opts: &Json,
) -> Checked<()> {
    if !(2..=3).contains(&args.len()) || dst.shape.len() < 2 {
        return Err("Invalid product");
    }
    let (a, b) = (&args[0], &args[1]);
    let ax = &a.desc.shape;
    let bx = &b.desc.shape;
    if ax.len() < 2 || bx.len() < 2 {
        return Err("Invalid operand rank");
    }
    let (al, bl, ol) = (ax.len() - 2, bx.len() - 2, dst.shape.len() - 2);
    let (at, bt) = (opts["at"] == true, opts["bt"] == true);
    let alpha = opts["alpha"].as_f64().unwrap_or(1.);
    let beta = opts["beta"].as_f64().unwrap_or(0.);
    let (m, k) = (ax[al + usize::from(at)], ax[al + usize::from(!at)]);
    let (kk, n) = (bx[bl + usize::from(bt)], bx[bl + usize::from(!bt)]);
    if k != kk || dst.shape[ol..] != [m, n] {
        return Err("Incompatible product dimensions");
    }
    budget(&[dst.len, k])?;
    let batches = &dst.shape[..ol];
    let ai = Index::new(&ax[..al], batches)?;
    let bi = Index::new(&bx[..bl], batches)?;
    let bias = args
        .get(2)
        .map(|v| Index::new(&v.desc.shape, &dst.shape))
        .transpose()?;
    let (ar, ac) = if at { (1, m) } else { (k, 1) };
    let (br, bc) = if bt { (1, k) } else { (n, 1) };
    for batch in 0..dst.len / (m * n) {
        let a0 = ai.offset(batch, batches) * m * k;
        let b0 = bi.offset(batch, batches) * k * n;
        for row in 0..m {
            for col in 0..n {
                let mut sum = 0.;
                for inner in 0..k {
                    sum +=
                        a.float(a0 + row * ar + inner * ac) * b.float(b0 + inner * br + col * bc);
                }
                let i = (batch * m + row) * n + col;
                let add = bias
                    .as_ref()
                    .map_or(0., |ix| args[2].float(ix.offset(i, &dst.shape)));
                dst.kind.write(out, i, alpha * sum + beta * add);
            }
        }
    }
    Ok(())
}
pub(super) fn normalize(
    op: &str,
    args: &[View<'_>],
    dst: &Descriptor,
    out: &mut [u8],
    opts: &Json,
) -> Checked<()> {
    let src = &args[0];
    let dims = &src.desc.shape;
    if dims != &dst.shape {
        return Err("Inconsistent normalization shape");
    }
    let eps = opts["epsilon"].as_f64().unwrap_or(1e-5);
    let step = stride(dims);
    let channel = if op == "layerNormalization" {
        None
    } else {
        Some(index(&opts["axis"], dims.len())?)
    };
    let axes = if op == "batchNormalization" {
        Vec::new()
    } else {
        integers(&opts["axes"])?
    };
    let mut selected = [false; RANK];
    let mut count = 1;
    for &axis in &axes {
        if axis >= dims.len() || selected[axis] {
            return Err("Invalid normalization axes");
        }
        selected[axis] = true;
        count *= dims[axis];
    }
    let parameter_count = channel.map_or(count, |a| dims[a]);
    let parameter = |key: &str| -> Checked<Option<&View<'_>>> {
        if opts[key].is_null() {
            return Ok(None);
        }
        let v = &args[index(&opts[key], args.len())?];
        if v.desc.len != parameter_count {
            return Err("Parameter length mismatch");
        }
        Ok(Some(v))
    };
    let scale = parameter("scale")?;
    let bias = parameter("bias")?;
    let write = |out: &mut [u8], p: usize, ch: usize, mean: f64, inv: f64| {
        let x = (src.float(p) - mean) * inv;
        let y = x * scale.map_or(1., |a| a.float(ch)) + bias.map_or(0., |b| b.float(ch));
        dst.kind.write(out, p, y);
    };
    if op == "batchNormalization" {
        if args.len() < 3
            || args[1].desc.len != parameter_count
            || args[2].desc.len != parameter_count
        {
            return Err("Invalid batch statistics");
        }
        let axis = channel.ok_or("Missing batch axis")?;
        for i in 0..dst.len {
            let ch = (i / step[axis]) % dims[axis];
            write(
                out,
                i,
                ch,
                args[1].float(ch),
                (args[2].float(ch) + eps).sqrt().recip(),
            );
        }
        return Ok(());
    }
    for group in 0..dst.len / count {
        let mut residual = group;
        let mut base = 0;
        for i in (0..dims.len()).rev() {
            if !selected[i] {
                base += residual % dims[i] * step[i];
                residual /= dims[i];
            }
        }
        let position = |mut inner: usize| {
            let mut pos = base;
            for &d in axes.iter().rev() {
                pos += inner % dims[d] * step[d];
                inner /= dims[d];
            }
            pos
        };
        let mut mean = 0.;
        let mut variance = 0.;
        for k in 0..count {
            let x = src.float(position(k));
            let delta = x - mean;
            mean += delta / ((k + 1) as f64);
            variance += delta * (x - mean);
        }
        let inv = (variance / (count as f64) + eps).sqrt().recip();
        for k in 0..count {
            let p = position(k);
            let ch = channel.map_or(k, |a| (p / step[a]) % dims[a]);
            write(out, p, ch, mean, inv);
        }
    }
    Ok(())
}

/// Reorder dimension lengths and memory strides without copying data.
fn axes4(desc: &Descriptor, source: &str, desired: &str) -> Checked<([usize; 4], [usize; 4])> {
    if desc.shape.len() != 4 || source.len() != 4 {
        return Err("Spatial operands must have rank four");
    }
    let actual = stride(&desc.shape);
    let mut dims = [0; 4];
    let mut steps = [0; 4];
    for (i, axis) in desired.chars().enumerate() {
        let pos = source.find(axis).ok_or("Invalid spatial layout")?;
        dims[i] = desc.shape[pos];
        steps[i] = actual[pos];
    }
    Ok((dims, steps))
}

pub(super) fn spatial(
    op: &str,
    args: &[View<'_>],
    dst: &Descriptor,
    out: &mut [u8],
    opts: &Json,
) -> Checked<()> {
    let src = &args[0];
    let layout = opts["layout"].as_str().ok_or("Missing layout")?;
    let ([batch, ci, height, width], [sn, sc, sy, sx]) = axes4(&src.desc, layout, "nchw")?;
    let ([bn, co, oh, ow], [dn, dc, dy, dx]) = axes4(dst, layout, "nchw")?;
    if batch != bn {
        return Err("Batch size mismatch");
    }
    let padding = integers(&opts["padding"])?;
    let step = integers(&opts["strides"])?;
    let dilation = integers(&opts["dilations"])?;
    let window = integers(&opts["window"])?;
    if padding.len() != 4
        || step.len() != 2
        || dilation.len() != 2
        || window.len() != 2
        || step.contains(&0)
        || dilation.contains(&0)
        || window.contains(&0)
    {
        return Err("Invalid spatial parameters");
    }
    let (kh, kw) = (window[0], window[1]);
    let transpose = op == "convTranspose2d";
    let conv = op == "conv2d" || transpose;
    let groups = if conv {
        index(&opts["groups"], ci + 1)?
    } else {
        ci
    };
    if groups == 0 || ci % groups != 0 || co % groups != 0 || !conv && ci != co {
        return Err("Invalid group count");
    }
    let (input_group, output_group) = (ci / groups, co / groups);
    budget(&[dst.len, kh, kw, input_group])?;
    let (kernel, ks, offset) = if conv {
        let spec = opts["filterLayout"]
            .as_str()
            .ok_or("Invalid filter layout")?;
        let filter = args.get(1).ok_or("Missing filter")?;
        let (dims, ks) = axes4(&filter.desc, spec, "oihw")?;
        let expected = if transpose {
            [output_group, ci, kh, kw]
        } else {
            [co, input_group, kh, kw]
        };
        if dims != expected || args.get(2).is_some_and(|v| v.desc.len != co) {
            return Err("Inconsistent filter shape");
        }
        (Some(filter), ks, args.get(2))
    } else {
        (None, [0; 4], None)
    };
    let coordinate = |o: usize, k: usize, a: usize, n: usize| {
        let stride = step[a] as i128;
        let spread = (k as i128) * (dilation[a] as i128);
        let pad = padding[a * 2] as i128;
        let x = if transpose {
            let t = o as i128 + pad - spread;
            if t % stride != 0 {
                return None;
            }
            t / stride
        } else {
            o as i128 * stride + spread - pad
        };
        (x >= 0 && x < n as i128).then_some(x as usize)
    };
    for n in 0..batch {
        for c in 0..co {
            let group = c / output_group;
            let channel_start = group * input_group;
            for y in 0..oh {
                for x in 0..ow {
                    let mut total = if op == "maxPool2d" {
                        f64::NEG_INFINITY
                    } else {
                        offset.map_or(0., |b| b.float(c))
                    };
                    let mut samples = 0usize;
                    for ky in 0..kh {
                        let Some(iy) = coordinate(y, ky, 0, height) else {
                            continue;
                        };
                        for kx in 0..kw {
                            let Some(ix) = coordinate(x, kx, 1, width) else {
                                continue;
                            };
                            let p = n * sn + iy * sy + ix * sx;
                            if let Some(filter) = kernel {
                                let k = (if transpose { c % output_group } else { c }) * ks[0]
                                    + ky * ks[2]
                                    + kx * ks[3];
                                for local in 0..input_group {
                                    let chan = channel_start + local;
                                    let j = if transpose { chan } else { local };
                                    total += src.float(p + chan * sc) * filter.float(k + j * ks[1]);
                                }
                            } else {
                                let value = src.float(p + c * sc);
                                match op {
                                    "maxPool2d" => total = total.max(value),
                                    "l2Pool2d" => total += value * value,
                                    _ => total += value,
                                }
                                samples += 1;
                            }
                        }
                    }
                    if op == "l2Pool2d" {
                        total = total.sqrt();
                    }
                    if op == "averagePool2d" && samples != 0 {
                        total /= samples as f64;
                    }
                    dst.kind
                        .write(out, n * dn + c * dc + y * dy + x * dx, total);
                }
            }
        }
    }
    Ok(())
}

fn coordinate(value: i128, limit: usize) -> usize {
    if value < 0 {
        (value + limit as i128).max(0) as usize
    } else {
        value.min(limit as i128 - 1) as usize
    }
}
/// Gather and scatter raw elements with exact integer and NaN bit patterns.
pub(super) fn indexed(
    op: &str,
    args: &[View<'_>],
    dst: &Descriptor,
    out: &mut [u8],
    opts: &Json,
) -> Checked<()> {
    let scatter = op.starts_with("scatter");
    let x = &args[0];
    let indices = args.get(1).ok_or("Missing indices")?;
    let dims = &x.desc.shape;
    let ids = &indices.desc.shape;
    let w = x.desc.kind.width();
    if dst.kind != x.desc.kind || dims.is_empty() || !indices.desc.kind.integer() {
        return Err("Invalid indexing types");
    }
    let updates = if scatter {
        if dst.shape != *dims {
            return Err("Invalid scatter result");
        }
        let values = args
            .get(2)
            .filter(|v| v.desc.kind == dst.kind)
            .ok_or("Missing updates")?;
        out.copy_from_slice(x.bytes);
        values
    } else {
        x
    };
    let total = if scatter { updates.desc.len } else { dst.len };
    let mut transfer = |pos: usize, target: usize, amount: usize| {
        let (src, to) = if scatter {
            (pos, target)
        } else {
            (target, pos)
        };
        out[to * w..(to + amount) * w].copy_from_slice(&updates.bytes[src * w..(src + amount) * w]);
    };
    if op.ends_with("ND") {
        let rank = *ids
            .last()
            .filter(|&&v| v <= dims.len())
            .ok_or("Invalid tuple length")?;
        let step = stride(dims);
        let slice = dims[rank..].iter().product::<usize>();
        let groups = indices.desc.len / rank;
        if groups.checked_mul(slice) != Some(total) {
            return Err("Index tuple shape mismatch");
        }
        for g in 0..groups {
            let mut offset = 0;
            for i in 0..rank {
                offset += coordinate(indices.int(g * rank + i), dims[i]) * step[i];
            }
            transfer(g * slice, offset, slice);
        }
    } else {
        let axis = index(&opts["axis"], dims.len())?;
        let n = dims[axis];
        let inner = dims[axis + 1..].iter().product::<usize>();
        let outer = dims[..axis].iter().product::<usize>();
        if op == "gather" {
            let count = indices.desc.len;
            if count.checked_mul(inner).and_then(|v| v.checked_mul(outer)) != Some(total) {
                return Err("Gather output shape mismatch");
            }
            for row in 0..outer {
                for i in 0..count {
                    let target = (row * n + coordinate(indices.int(i), n)) * inner;
                    transfer((row * count + i) * inner, target, inner);
                }
            }
        } else {
            if ids.len() != dims.len()
                || ids
                    .iter()
                    .enumerate()
                    .any(|(i, &v)| i != axis && v != dims[i])
                || indices.desc.len != total
            {
                return Err("Invalid indices shape");
            }
            for pos in 0..total {
                let row = pos / inner / ids[axis];
                let target = (row * n + coordinate(indices.int(pos), n)) * inner + pos % inner;
                transfer(pos, target, 1);
            }
        }
    }
    Ok(())
}

pub(super) fn quantize(
    op: &str,
    args: &[View<'_>],
    dst: &Descriptor,
    out: &mut [u8],
) -> Checked<()> {
    let [src, scale, zero] = args else {
        return Err("Missing quantization operands");
    };
    let dims = &src.desc.shape;
    let blocks = &scale.desc.shape;
    if dims.len() != blocks.len()
        || blocks != &zero.desc.shape
        || dims != &dst.shape
        || dims.iter().zip(blocks).any(|(n, d)| n % d != 0)
    {
        return Err("Invalid quantization dimensions");
    }
    let step = stride(blocks);
    for i in 0..dst.len {
        let mut v = i;
        let mut pos = 0;
        for k in (0..dims.len()).rev() {
            pos += ((v % dims[k]) / (dims[k] / blocks[k])) * step[k];
            v /= dims[k];
        }
        let factor = scale.float(pos);
        let offset = zero.float(pos);
        let x = src.float(i);
        let result = if op == "quantizeLinear" {
            (x / factor).round_ties_even() + offset
        } else {
            (x - offset) * factor
        };
        dst.kind.write(out, i, result);
    }
    Ok(())
}

pub(super) fn resample(
    src: &View<'_>,
    dst: &Descriptor,
    out: &mut [u8],
    opts: &Json,
) -> Checked<()> {
    let axes = integers(&opts["axes"])?;
    let [y, x] = axes[..] else {
        return Err("Invalid resampling axes");
    };
    let dims = &src.desc.shape;
    let shape = &dst.shape;
    if y == x
        || y >= dims.len()
        || x >= dims.len()
        || dims.len() != shape.len()
        || dims
            .iter()
            .enumerate()
            .any(|(i, n)| i != y && i != x && *n != shape[i])
    {
        return Err("Resampling dimensions differ");
    }
    let step = stride(dims);
    let linear = opts["mode"] == "linear";
    let sample = |axis: usize, p: usize| {
        let n = dims[axis];
        if !linear {
            let idx = (((2 * p + 1) as u64 * n as u64 - 1) / (2 * shape[axis]) as u64) as usize;
            return (idx, idx, 0.);
        }
        let t =
            (((p as f64) + 0.5) * n as f64 / shape[axis] as f64 - 0.5).clamp(0., (n - 1) as f64);
        (t.floor() as usize, t.ceil() as usize, t.fract())
    };
    for i in 0..dst.len {
        let mut k = i;
        let mut base = 0;
        let mut row = 0;
        let mut col = 0;
        for a in (0..shape.len()).rev() {
            let pos = k % shape[a];
            k /= shape[a];
            if a == y {
                row = pos
            } else if a == x {
                col = pos
            } else {
                base += pos * step[a];
            }
        }
        let (top, bottom, fy) = sample(y, row);
        let (left, right, fx) = sample(x, col);
        let line = |r: usize| {
            let row = base + step[y] * r;
            let a = src.float(row + step[x] * left);
            if fx == 0. {
                a
            } else {
                a * (1. - fx) + src.float(row + step[x] * right) * fx
            }
        };
        let v = if fy == 0. {
            line(top)
        } else {
            line(top) * (1. - fy) + line(bottom) * fy
        };
        dst.kind.write(out, i, v);
    }
    Ok(())
}
