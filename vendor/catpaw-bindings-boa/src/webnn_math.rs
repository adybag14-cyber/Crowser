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
