//! Batch a counted loop that appends freshly built records. The first
//! iteration has already initialized the array, method IC and templates.
//! Nothing here calls JS. Inputs are loop-invariant registers or the
//! induction variable, and the only effect is one dense append per trip.
use super::{Constant, JsValue, NativeFunctionObject, Opcode as O, opcode};
use crate::{
    builtins::OrdinaryObject,
    object::{IndexedProperties, VTableObject},
    vm::{CallFrame, opcode::RecordValue},
};
use arrayvec::ArrayVec;

const N: usize = 32;

enum Step {
    Copy(usize, usize),
    Constant(usize, JsValue),
    Binary(O, usize, usize, usize),
}

// Lower pure projections of a nonnegative induction variable once per
// batch. Other expressions still use the ordinary register evaluator.
#[derive(Clone, Copy)]
enum Projection<'a> {
    Counter,
    Int(i32),
    Text(&'a JsValue),
    Concat(&'a JsValue, bool),
    Rem(i32),
    CompareRem(i32, i32, bool),
}
impl Projection<'_> {
    fn at(self, n: i32) -> JsValue {
        match self {
            Self::Counter => n.into(),
            Self::Int(i) => i.into(),
            Self::Text(v) => v.clone(),
            Self::Concat(v, prefix) => v
                .with_string(|s| JsValue::concat_integer(s, n, prefix))
                .flatten()
                .expect("guarded short string"),
            Self::Rem(d) => (n % d).into(),
            Self::CompareRem(d, k, eq) => ((n % d == k) == eq).into(),
        }
    }
}

struct Expression {
    steps: ArrayVec<Step, N>,
    // Separate invariant reads from the temporaries overwritten each trip.
    inputs: u32,
    writes: u32,
}

impl Expression {
    fn read(&mut self, r: usize) -> Option<usize> {
        if r >= N {
            return None;
        }
        self.inputs |= (1 << r) & !self.writes;
        Some(r)
    }

    fn write(&mut self, r: usize) -> Option<()> {
        if r >= N || self.inputs & (1 << r) != 0 {
            return None;
        }
        self.writes |= 1 << r;
        Some(())
    }

    fn decode(&mut self, frame: &CallFrame, mut bytes: &[u8]) -> Option<()> {
        while let Some((&op, rest)) = bytes.split_first() {
            let (&dst, args) = rest.split_first()?;
            let d = usize::from(dst);
            let (step, width) = match O::decode(op) {
                O::Move => (Step::Copy(d, self.read(usize::from(*args.first()?))?), 1),
                O::StoreZero => (Step::Constant(d, 0.into()), 0),
                O::StoreOne => (Step::Constant(d, 1.into()), 0),
                O::StoreInt8 => (Step::Constant(d, (*args.first()? as i8).into()), 1),
                O::StoreInt16 => (
                    Step::Constant(d, i16::from_le_bytes(*args.first_chunk()?).into()),
                    2,
                ),
                O::StoreLiteral if *args.first()? < 254 => {
                    let Constant::String(s) =
                        frame.code_block.constants.get(usize::from(args[0]))?
                    else {
                        return None;
                    };
                    (Step::Constant(d, s.clone().into()), 1)
                }
                op @ (O::Add | O::Sub | O::Mul | O::Mod | O::StrictEq | O::StrictNotEq) => {
                    let &[a, b] = args.first_chunk()?;
                    (
                        Step::Binary(
                            op,
                            d,
                            self.read(usize::from(a))?,
                            self.read(usize::from(b))?,
                        ),
                        2,
                    )
                }
                _ => return None,
            };
            self.write(d)?;
            self.steps.try_push(step).ok()?;
            bytes = args.get(width..)?;
        }
        Some(())
    }

    fn project(
        &self,
        counter: usize,
        fields: &[(crate::JsString, RecordValue)],
    ) -> Option<[Projection<'_>; 4]> {
        use Projection as P;
        let mut values = [None; N];
        values[counter] = Some(P::Counter);
        for step in &self.steps {
            let (dst, value) = match *step {
                Step::Copy(d, s) => (d, values[s]?),
                Step::Constant(d, ref v) if v.with_string(|s| s.len() <= 32) == Some(true) => {
                    (d, P::Text(v))
                }
                Step::Constant(d, ref v) => (d, P::Int(v.as_i32()?)),
                Step::Binary(op, d, a, b) => (
                    d,
                    match (op, values[a]?, values[b]?) {
                        (O::Add, P::Text(v), P::Counter) => P::Concat(v, false),
                        (O::Add, P::Counter, P::Text(v)) => P::Concat(v, true),
                        (O::Mod, P::Counter, P::Int(k)) if k > 0 => P::Rem(k),
                        (O::StrictEq | O::StrictNotEq, P::Rem(k), P::Int(c)) => {
                            P::CompareRem(k, c, op == O::StrictEq)
                        }
                        _ => return None,
                    },
                ),
            };
            values[dst] = Some(value);
        }
        let [a, b, c, d] = fields else { return None };
        let mut field = |(_, source): &(_, RecordValue)| match *source {
            RecordValue::Temporary(r) => values.get_mut(r as usize)?.take(),
            RecordValue::Local(r) => *values.get(r as usize)?,
            RecordValue::Integer(n) => Some(P::Int(n)),
            _ => None,
        };
        Some([field(a)?, field(b)?, field(c)?, field(d)?])
    }

    fn eval(&self, regs: &mut [JsValue; N]) -> Option<()> {
        for step in &self.steps {
            match *step {
                Step::Copy(d, s) => regs[d] = regs[s].clone(),
                Step::Constant(d, ref v) => regs[d] = v.clone(),
                Step::Binary(op, d, a, b) => {
                    regs[d] = match op {
                        O::StrictEq => regs[a].strict_equals(&regs[b]).into(),
                        O::StrictNotEq => (!regs[a].strict_equals(&regs[b])).into(),
                        _ => super::binary(op, &regs[a], &regs[b])?,
                    };
                }
            }
        }
        Some(())
    }
}

pub(super) fn run(
    frame: &CallFrame,
    body: &[u8],
    regs: &mut [JsValue],
    [counter, bound]: [u8; 2],
    delta: i64,
    remaining: i64,
    budget: u32,
) -> Option<(u32, u64)> {
    if body.len() >= 5 && body[body.len() - 5] == O::Call as u8 {
        return factory(
            frame,
            body,
            regs,
            [counter, bound],
            delta,
            remaining,
            budget,
        );
    }
    let &[
        prep,
        array,
        ic,
        ref init @ ..,
        store,
        dst,
        record,
        take,
        arg,
        call,
        1,
        pop,
    ] = body
    else {
        return None;
    };
    if prep != O::PrepareNamedCall as u8
        || store != O::StoreRecord as u8
        || take != O::TakeToStack as u8
        || arg != dst
        || call != O::Call as u8
        || pop != O::Pop as u8
        || ic >= 254
        || record >= 254
        || array >= 254
        || usize::from(counter) >= N
        || usize::from(bound) >= N
    {
        return None;
    }
    let counter = usize::from(counter);
    let receiver = regs.get(usize::from(array))?.clone();
    let code = &frame.code_block;
    let method = super::load(&receiver, code.ic.get(usize::from(ic))?, false)?;
    if method.with_object(|o| o.downcast_ref::<NativeFunctionObject>().map(|f| f.fast_tag))??
        != super::BuiltinFastTag::ArrayPush
    {
        return None;
    }
    let Constant::Record(layout) = code.constants.get(usize::from(record))? else {
        return None;
    };
    let mut expr = Expression {
        steps: ArrayVec::new(),
        inputs: 1 | (1 << counter) | (1 << bound),
        writes: 0,
    };
    expr.read(usize::from(array))?;
    expr.decode(frame, init)?;
    for (_, source) in &layout.fields {
        match *source {
            RecordValue::Temporary(r) => {
                expr.read(r as usize)?;
                expr.write(r as usize)?;
            }
            RecordValue::Local(r) => {
                expr.read(r as usize)?;
            }
            _ => {}
        }
    }
    expr.write(usize::from(dst))?;
    // Four loop-control instructions, method lookup, StoreRecord,
    // TakeToStack, Call and Pop. Never cross a poll or iteration limit.
    let cost = 9 + expr.steps.len() as u32;
    let count = (remaining as usize)
        .min((budget / cost) as usize)
        .min(boa_gc::allocation_budget::<VTableObject<OrdinaryObject>>());
    if count < 2 {
        return None;
    }
    let obj = receiver.as_object()?;
    let (mut array, len) = opcode::dense_append_target(&obj, None, &frame.realm)?;
    let props = array.properties_mut();
    let IndexedProperties::DenseElement(elements) = &mut props.indexed_properties else {
        return None;
    };
    if elements.len() != len as usize || len as usize + count > i32::MAX as usize {
        return None;
    }
    let prototype = frame
        .realm
        .intrinsics()
        .constructors()
        .object()
        .prototype_ref();
    let mut current = regs[counter].as_i32()?;
    let mut work = [const { JsValue::undefined() }; N];
    let mut inputs = expr.inputs & !(1 << counter);
    while inputs != 0 {
        let i = inputs.trailing_zeros() as usize;
        work[i] = regs.get(i)?.clone();
        inputs &= inputs - 1;
    }
    // A miss must expose the state after the last *completed* iteration.
    // Writes are private until the record has been built. The only GC
    // allocation in a trip is the ordinary object budgeted above.
    let mut banks = [work.clone(), work];
    let mut done = 0;
    // Run the final trip normally to materialize *all* live-out registers.
    // The bounded range and positive divisors exclude overflow and -0.
    if current >= 0
        && delta == 1
        && count >= 8
        && let Some(template) = layout.cached_template(prototype)
        && let Some(fields) = expr.project(counter, &layout.fields)
    {
        if template.create_batch(
            count - 1,
            || {
                current += 1;
                fields.map(|f| f.at(current))
            },
            elements,
        ) {
            done = (count - 1) as u32;
        }
    }
    for _ in done as usize..count {
        let work = &mut banks[(done & 1) as usize];
        let next = current + delta as i32;
        work[counter] = next.into();
        if expr.eval(work).is_none() {
            break;
        }
        let Some(value) = layout.create_cached(prototype, work, 0, &code.constants) else {
            break;
        };
        elements.push(value.into());
        work[usize::from(dst)] = JsValue::undefined();
        current = next;
        done += 1;
    }
    if done == 0 {
        return None;
    }
    props.storage[0] = ((len + done) as i32).into();
    let last = &mut banks[((done - 1) & 1) as usize];
    let mut writes = expr.writes | (1 << counter);
    while writes != 0 {
        let i = writes.trailing_zeros() as usize;
        regs[i] = std::mem::take(&mut last[i]);
        writes &= writes - 1;
    }
    Some((cost * done, u64::from(done)))
}

// Batch push(f(i + offset)) when f is a fully decoded scalar leaf
// returning one fresh record. The caller's receiver, method and binding
// must all stay invariant; no coercions, accessors or JS are allowed.
fn factory(
    frame: &CallFrame,
    body: &[u8],
    regs: &mut [JsValue],
    [counter, bound]: [u8; 2],
    delta: i64,
    remaining: i64,
    budget: u32,
) -> Option<(u32, u64)> {
    use crate::{Context, builtins::function::OrdinaryFunction};
    let &[
        prep,
        array,
        ic,
        ref callee @ ..,
        add,
        tmp,
        lhs,
        rhs,
        take,
        arg,
        call,
        1,
        push,
        1,
        pop,
    ] = body
    else {
        return None;
    };
    if prep != O::PrepareNamedCall as u8
        || add != O::Add as u8
        || lhs != counter
        || take != O::TakeToStack as u8
        || arg != tmp
        || call != O::Call as u8
        || push != call
        || pop != O::Pop as u8
        || [counter, bound, array, ic, rhs, tmp]
            .iter()
            .any(|&r| r >= 254)
        || [0, counter, bound, array, rhs].contains(&tmp)
        || [array, rhs].contains(&counter)
    {
        return None;
    }
    let (func, cost) = match *callee {
        [op, index, 1] if op == O::PushBinding as u8 && index < 254 => (
            Context::frame_binding(frame, frame.code_block.bindings.get(usize::from(index))?)?,
            11,
        ),
        [a, 0, b, index]
            if a == O::PushFromRegister as u8
                && b == a
                && index < 254
                && index != tmp
                && index != counter =>
        {
            (regs.get(usize::from(index))?.clone(), 12)
        }
        _ => return None,
    };
    let func = func.as_object()?;
    let func = func.downcast_ref::<OrdinaryFunction>()?;
    let code = func.codeblock();
    let program = code.leaf.get()?.as_ref()?;
    let plan = program.record_factory(code)?;
    let cost = cost + plan.cost();
    let prototype = func
        .realm()
        .intrinsics()
        .constructors()
        .object()
        .prototype_ref();
    let count = (remaining as usize)
        .min((budget / cost) as usize)
        .min(boa_gc::allocation_budget::<VTableObject<OrdinaryObject>>());
    if count < 2 {
        return None;
    }
    let offset = regs.get(usize::from(rhs))?.as_i32()?;
    let receiver = regs.get(usize::from(array))?;
    let method = super::load(receiver, frame.code_block.ic.get(usize::from(ic))?, false)?;
    if method.with_object(|o| o.downcast_ref::<NativeFunctionObject>().map(|f| f.fast_tag))??
        != super::BuiltinFastTag::ArrayPush
    {
        return None;
    }
    let obj = receiver.as_object()?;
    let (mut array, len) = opcode::dense_append_target(&obj, None, &frame.realm)?;
    let props = array.properties_mut();
    let IndexedProperties::DenseElement(elements) = &mut props.indexed_properties else {
        return None;
    };
    if elements.len() != len as usize || len as usize + count > i32::MAX as usize {
        return None;
    }
    let index = usize::from(counter);
    let mut current = regs[index].as_i32()?;
    let mut done = 0;
    for _ in 0..count {
        let next = current + delta as i32;
        let Some(value) = next.checked_add(offset) else {
            break;
        };
        let Some(record) = plan.create(prototype, value) else {
            break;
        };
        elements.push(record.into());
        current = next;
        done += 1;
    }
    if done == 0 {
        return None;
    }
    props.storage[0] = ((len + done) as i32).into();
    regs[index] = current.into();
    regs[usize::from(tmp)] = JsValue::undefined();
    Some((done * cost, u64::from(done)))
}
