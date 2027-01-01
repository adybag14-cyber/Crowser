//! Fold a bounded run of an integer reduction. The back edge is reached
//! *after* the first iteration, so the ordinary VM has already observed
//! the first property reads and populated their caches.
//!
//! Only an in-place unit step, a comparison against an invariant bound,
//! and a single accumulator update are allowed. A miss leaves the entire
//! register file and the loop counter intact.
use super::{JsValue, Opcode as O};
use crate::vm::CallFrame;
use arrayvec::ArrayVec;

fn address(bytes: &[u8]) -> Option<usize> {
    Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
}

/// Evaluate the invariant right-hand side of a compound assignment.
/// A register read before its first write must remain invariant for
/// the whole loop. All other writes are private to this iteration.
/// Keep the final temporary values for a precise resume at the back edge.
fn invariant(
    mut bytes: &[u8],
    frame: &CallFrame,
    regs: &[JsValue],
    [counter, bound, sum, scratch, term]: [u8; 5],
    writes: &mut ArrayVec<(u8, JsValue), 24>,
) -> Option<(i32, u32)> {
    let mut inputs = [false; 254];
    inputs[usize::from(bound)] = true;
    while let Some((&op, rest)) = bytes.split_first() {
        let (&dst, args) = rest.split_first()?;
        if dst >= 254 || [counter, sum, scratch].contains(&dst) {
            return None;
        }
        let mut read = |r: u8| {
            if r >= 254 || [counter, sum, scratch].contains(&r) {
                return None;
            }
            if let Some((_, v)) = writes.iter().rev().find(|(d, _)| *d == r) {
                return Some(v);
            }
            inputs[usize::from(r)] = true;
            regs.get(usize::from(r))
        };
        let (v, size) = match O::decode(op) {
            O::Move => (read(*args.first()?)?.clone(), 1),
            O::StoreZero => (0.into(), 0),
            O::StoreOne => (1.into(), 0),
            O::StoreInt8 => (i32::from(*args.first()? as i8).into(), 1),
            O::GetPropertyByName => {
                let &[obj, ic] = args.first_chunk()?;
                if ic >= 254 {
                    return None;
                }
                let cache = frame.code_block.ic.get(usize::from(ic))?;
                let value = read(obj)?.with_object(|object| {
                    if !object.is_ordinary() {
                        return None;
                    }
                    let data = object.try_borrow().ok()?;
                    let slot = cache.own_data(data.shape())?;
                    data.properties().storage.get(slot.index as usize).cloned()
                })??;
                (value, 2)
            }
            O::GetPropertyByValue => {
                let &[key, receiver, obj] = args.first_chunk()?;
                if receiver != obj {
                    return None;
                }
                let index = u32::try_from(read(key)?.as_i32()?).ok()?;
                let value = read(obj)?.with_object(|object| {
                    // In particular, never hoist reads of shared typed arrays.
                    if !object.is_array() {
                        return None;
                    }
                    object
                        .try_borrow()
                        .ok()?
                        .properties()
                        .get_dense_property(index)
                })??;
                (value, 3)
            }
            O::Add | O::Sub | O::Mul => {
                let &[a, b] = args.first_chunk()?;
                let a = read(a)?.as_i32()?;
                let b = read(b)?.as_i32()?;
                let value = match O::decode(op) {
                    O::Add => a.checked_add(b)?,
                    O::Sub => a.checked_sub(b)?,
                    // A negative factor times zero would produce -0.
                    _ if (a == 0 && b < 0) || (b == 0 && a < 0) => return None,
                    _ => a.checked_mul(b)?,
                };
                (value.into(), 2)
            }
            _ => return None,
        };
        if inputs[usize::from(dst)] {
            return None;
        }
        writes.try_push((dst, v)).ok()?;
        bytes = &args[size..];
    }
    let (_, value) = writes.iter().rev().find(|(d, _)| *d == term)?;
    Some((value.as_i32()?, writes.len() as u32))
}

#[inline(never)]
pub(super) fn run(
    frame: &CallFrame,
    pc: usize,
    budget: u32,
    loop_limit: u64,
    can_call: bool,
    regs: &mut [JsValue],
) -> Option<(u32, u64)> {
    let bytes = frame.code_block.bytecode.bytes.get(pc..)?;
    let &[_, step, counter, src, branch, a, b, c, d, lhs, bound] = bytes.first_chunk()?;
    if counter != src || counter != lhs || counter >= 254 || bound >= 254 || counter == bound {
        return None;
    }
    let delta: i64 = if step == O::Inc as u8 && branch == O::JumpIfNotLessThan as u8 {
        1
    } else if step == O::Dec as u8 && branch == O::JumpIfNotGreaterThan as u8 {
        -1
    } else {
        return None;
    };
    let current = i64::from(regs[usize::from(counter)].as_i32()?);
    let end = i64::from(regs[usize::from(bound)].as_i32()?);
    let remaining = (end - current) * delta - 1;
    if remaining < 2 {
        return None;
    }
    let exit = address(&[a, b, c, d])?.checked_sub(pc)?;
    let body = bytes.get(11..exit)?;
    let (body, jump) = body.split_last_chunk::<5>()?;
    if jump[0] != O::Jump as u8 || address(&jump[1..])? != pc {
        return None;
    }

    let available = loop_limit
        .checked_sub(frame.loop_iteration_count)?
        .saturating_add(1);
    let remaining = remaining.min(available.min(u64::from(budget)) as i64);
    if can_call && body.first() == Some(&(O::PrepareNamedCall as u8)) {
        return super::append::run(
            frame,
            body,
            regs,
            [counter, bound],
            delta,
            remaining,
            budget,
        );
    }
    if can_call && body.first() == Some(&(O::PushFromRegister as u8)) {
        return fold_call(body, regs, counter, bound, delta, remaining, budget);
    }

    // Either "sum += reg", or "tmp = sum; ...; tmp += term; sum = tmp".
    let (sum, scratch, term, expression) = match body {
        [add, sum, acc, term] if *add == O::Add as u8 && sum == acc => (*sum, *sum, *term, None),
        [
            save,
            tmp,
            sum,
            expr @ ..,
            add,
            dst,
            acc,
            term,
            copy,
            out,
            result,
        ] if *save == O::Move as u8
            && *copy == O::Move as u8
            && *add == O::Add as u8
            && tmp == dst
            && tmp == acc
            && tmp == result
            && sum == out
            && tmp != sum =>
        {
            (*sum, *tmp, *term, Some(expr))
        }
        _ => return None,
    };
    if [sum, scratch]
        .iter()
        .any(|&r| r >= 254 || r == counter || r == bound)
        || term >= 254
        || term == sum
        || term == scratch
    {
        return None;
    }
    let mut writes = ArrayVec::new();
    let (constant, cost) = if let Some(expr) = expression {
        let (v, len) = invariant(
            expr,
            frame,
            regs,
            [counter, bound, sum, scratch, term],
            &mut writes,
        )?;
        (Some(i64::from(v)), 7 + len)
    } else if term == counter {
        (None, 5)
    } else {
        (Some(i64::from(regs[usize::from(term)].as_i32()?)), 5)
    };

    // Charge IncrementLoopIteration, Inc/Dec, compare, body and Jump.
    // Leave the final (failing) comparison to ordinary dispatch.
    let n = remaining.min(i64::from(budget / cost));
    if n < 2 {
        return None;
    }
    let first = current + delta;
    let last = current + n * delta;
    let initial = regs[usize::from(sum)].as_number()?;
    // The triangle inequality bounds every partial sum, even across zero.
    // With at most one interrupt interval of i32 terms all products fit i64.
    let max_term = constant.map_or(first.abs().max(last.abs()), i64::abs);
    if initial.fract() != 0.0 || initial.abs() > ((1_i64 << 53) - 1 - n * max_term) as f64 {
        return None;
    }
    let total = initial as i64 + constant.map_or_else(|| n * (first + last) / 2, |v| n * v);
    for (r, v) in writes {
        regs[usize::from(r)] = v;
    }
    regs[usize::from(counter)] = (last as i32).into();
    regs[usize::from(sum)] = total.into();
    if scratch != sum {
        regs[usize::from(scratch)] = total.into();
    }
    Some((n as u32 * cost, n as u64))
}

/// Run a direct two-argument integer reducer over the induction variable.
/// The callback may be any guarded binary leaf. Evaluate in order, keeping
/// all state private until the entire batch succeeds. Overflow, negative
/// zero and type changes resume normal execution at the same back edge.
fn fold_call(
    body: &[u8],
    regs: &mut [JsValue],
    counter: u8,
    bound: u8,
    delta: i64,
    remaining: i64,
    budget: u32,
) -> Option<(u32, u64)> {
    use crate::builtins::function::OrdinaryFunction;
    use crate::vm::opcode::BitwiseLiteral;

    let &[
        push,
        0,
        callee,
        function,
        ref arguments @ ..,
        call,
        2,
        pop,
        dst,
    ] = body
    else {
        return None;
    };
    if push != O::PushFromRegister as u8
        || callee != push
        || function >= 254
        || call != O::Call as u8
        || pop != O::PopIntoRegister as u8
        || dst >= 254
        || [0, counter, bound, function].contains(&dst)
        || !regs[0].is_undefined()
    {
        return None;
    }
    let (op, steps) = regs[usize::from(function)].with_object(|object| {
        let function = object.downcast_ref::<OrdinaryFunction>()?;
        function.codeblock().leaf.get()?.as_ref()?.binary_reducer()
    })??;
    // The argument pair can be loaded directly, or the second argument
    // can be computed by a non-coercing bitwise operation on the counter.
    let (transform, arg_steps) = match arguments {
        [pair, acc, src]
            if *pair == O::PushRegisterPair as u8 && *acc == dst && *src == counter =>
        {
            (None, 1)
        }
        [first, acc, bit, tmp, src, kind, a, b, c, d, take, input]
            if *first == push
                && *acc == dst
                && *bit == O::BitwiseLiteral as u8
                && *src == counter
                && *take == O::TakeToStack as u8
                && tmp == input
                && *tmp < 254
                && ![0, counter, bound, dst, function].contains(tmp) =>
        {
            (
                Some((
                    usize::from(*tmp),
                    O::decode(*kind),
                    i32::from_le_bytes([*a, *b, *c, *d]),
                )),
                3,
            )
        }
        _ => return None,
    };
    // Four loop instructions, receiver and callee pushes, arguments,
    // Call, leaf steps, and popping the result into the accumulator.
    let cost = 8 + arg_steps + steps;
    let n = remaining.min(i64::from(budget / cost));
    if n < 2 {
        return None;
    }
    let mut i = regs[usize::from(counter)].as_i32()?;
    let mut acc = regs[usize::from(dst)].as_i32()?;
    for _ in 0..n {
        i += delta as i32;
        let x = match transform {
            Some((_, kind, literal)) => BitwiseLiteral::integer(i, kind, literal).as_i32()?,
            None => i,
        };
        acc = match op {
            O::Add => acc.checked_add(x)?,
            O::Sub => acc.checked_sub(x)?,
            O::Mul if (acc == 0 && x < 0) || (x == 0 && acc < 0) => return None,
            O::Mul => acc.checked_mul(x)?,
            O::BitAnd
            | O::BitOr
            | O::BitXor
            | O::ShiftLeft
            | O::ShiftRight
            | O::UnsignedShiftRight => BitwiseLiteral::integer(acc, op, x).as_i32()?,
            _ => return None,
        };
    }
    if let Some((tmp, ..)) = transform {
        regs[tmp] = JsValue::undefined();
    }
    regs[usize::from(counter)] = i.into();
    regs[usize::from(dst)] = acc.into();
    Some((n as u32 * cost, n as u64))
}
