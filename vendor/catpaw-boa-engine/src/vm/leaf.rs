//! Small synchronous callbacks whose body cannot run user code on a hit.
//!
//! The ordinary VM remains responsible for calls, exceptions, coercion,
//! accessors, prototypes, side effects and backward branches. On a miss the
//! original stack and accumulator are intact and execution starts at PC 0.

use super::{
    CallFrame, CodeBlock, Instruction as I, InstructionIterator, Opcode,
    opcode::{Address, RegisterOperand as Reg},
};
use crate::{
    Context, JsObject, JsValue, builtins::function::OrdinaryFunction,
    object::shape::slot::SlotAttributes,
};
use arrayvec::ArrayVec;

const MAX_REGS: usize = 12;
const MAX_STEPS: usize = 32;

/// Contains only operands and numeric literals, never JavaScript heap data.
#[derive(Debug, Clone)]
pub(crate) struct Program(Box<[Step]>);

#[derive(Clone, Copy, Debug)]
enum Step {
    Arg(Reg, usize),
    Copy(Reg, Reg),
    Number(Reg, f64),
    Boolean(Reg, bool),
    Read(Reg, Reg, usize),
    Binary(Opcode, Reg, Reg, Reg),
    Not(Reg),
    Branch(Reg, bool, usize),
    Jump(usize),
    Accumulate(Reg),
    CheckReturn,
    Return,
}

impl Program {
    /// Only lower fully decoded small bodies with forward control flow.
    /// Every possible instruction, including an untaken branch, is checked.
    fn decode(code: &CodeBlock) -> Option<Self> {
        if code.register_count as usize > MAX_REGS
            || code.bytecode.bytes.len() > MAX_STEPS * 6
            || !code.handlers.is_empty()
            || code.is_class_constructor()
            || code.is_async()
            || code.is_generator()
            || code.has_function_scope()
            || code.has_binding_identifier()
        {
            return None;
        }
        let mut offsets = ArrayVec::<usize, MAX_STEPS>::new();
        let mut steps = Vec::new();
        let raw = |address: Address| address.as_u32() as usize;
        for (pc, opcode, inst) in InstructionIterator::new(&code.bytecode) {
            offsets.try_push(pc).ok()?;
            steps.push(match inst {
                I::GetArgument { index, dst } => Step::Arg(dst, index.into()),
                I::Move { src, dst } => Step::Copy(dst, src),
                I::StoreZero { dst } => Step::Number(dst, 0.0),
                I::StoreOne { dst } => Step::Number(dst, 1.0),
                I::StoreInt8 { dst, value } => Step::Number(dst, f64::from(value)),
                I::StoreInt16 { dst, value } => Step::Number(dst, f64::from(value)),
                I::StoreInt32 { dst, value } => Step::Number(dst, f64::from(value)),
                I::StoreFloat { dst, value } => Step::Number(dst, f64::from(value)),
                I::StoreDouble { dst, value } => Step::Number(dst, value),
                I::StoreTrue { dst } => Step::Boolean(dst, true),
                I::StoreFalse { dst } => Step::Boolean(dst, false),
                I::GetPropertyByName {
                    dst,
                    value,
                    ic_index,
                }
                | I::GetLengthProperty {
                    dst,
                    value,
                    ic_index,
                } => Step::Read(dst, value, ic_index.into()),
                I::Add { dst, lhs, rhs }
                | I::Sub { dst, lhs, rhs }
                | I::Mul { dst, lhs, rhs }
                | I::Div { dst, lhs, rhs }
                | I::Mod { dst, lhs, rhs }
                | I::StrictEq { dst, lhs, rhs }
                | I::StrictNotEq { dst, lhs, rhs }
                | I::LessThan { dst, lhs, rhs }
                | I::LessThanOrEq { dst, lhs, rhs }
                | I::GreaterThan { dst, lhs, rhs }
                | I::GreaterThanOrEq { dst, lhs, rhs } => Step::Binary(opcode, dst, lhs, rhs),
                I::LogicalNot { value } => Step::Not(value),
                I::JumpIfFalse { address, value } | I::LogicalAnd { address, value } => {
                    Step::Branch(value, false, raw(address))
                }
                I::JumpIfTrue { address, value } | I::LogicalOr { address, value } => {
                    Step::Branch(value, true, raw(address))
                }
                I::Jump { address } => Step::Jump(raw(address)),
                I::SetAccumulator { src } => Step::Accumulate(src),
                I::CheckReturn => Step::CheckReturn,
                I::Return => Step::Return,
                _ => return None,
            });
        }
        if !matches!(steps.last(), Some(Step::Return)) {
            return None;
        }
        for (i, step) in steps.iter_mut().enumerate() {
            if let Step::Jump(target) | Step::Branch(_, _, target) = step {
                *target = offsets.binary_search(target).ok()?;
                if *target <= i {
                    return None;
                }
            }
        }
        Some(Self(steps.into_boxed_slice()))
    }

    /// Early exits here can only drop local values. A cache miss, getter,
    /// proxy, exotic object or primitive receiver goes through normal Get.
    fn read(code: &CodeBlock, receiver: &JsValue, index: usize) -> Option<JsValue> {
        let obj = receiver.as_object()?;
        if !obj.is_ordinary() {
            return None;
        }
        let obj = obj.try_borrow().ok()?;
        let (_, slot) = code.ic.get(index)?.get(obj.shape())?;
        if slot.attributes.contains(SlotAttributes::PROTOTYPE)
            || slot.attributes.is_accessor_descriptor()
        {
            return None;
        }
        obj.properties().storage.get(slot.index as usize).cloned()
    }

    fn binary(op: Opcode, lhs: &JsValue, rhs: &JsValue) -> Option<JsValue> {
        if op == Opcode::StrictEq {
            return Some(lhs.strict_equals(rhs).into());
        }
        if op == Opcode::StrictNotEq {
            return Some((!lhs.strict_equals(rhs)).into());
        }
        // Numbers only. No ToPrimitive, BigInt or string concatenation.
        let (a, b) = (lhs.as_number()?, rhs.as_number()?);
        Some(match op {
            Opcode::Add => (a + b).into(),
            Opcode::Sub => (a - b).into(),
            Opcode::Div => (a / b).into(),
            Opcode::Mul => (a * b).into(),
            Opcode::Mod => (a % b).into(),
            Opcode::LessThan => (a < b).into(),
            Opcode::LessThanOrEq => (a <= b).into(),
            Opcode::GreaterThan => (a > b).into(),
            Opcode::GreaterThanOrEq => (a >= b).into(),
            _ => return None,
        })
    }

    fn evaluate(&self, code: &CodeBlock, args: &[JsValue]) -> Option<(JsValue, u32)> {
        let mut regs = [const { JsValue::undefined() }; MAX_REGS];
        let mut result = JsValue::undefined();
        let mut pc = 0;
        let mut used = 0;
        while let Some(&step) = self.0.get(pc) {
            pc += 1;
            used += 1;
            match step {
                Step::Arg(dst, index) => {
                    regs[usize::from(dst)] = args.get(index).cloned().unwrap_or_default()
                }
                Step::Copy(dst, src) => regs[usize::from(dst)] = regs[usize::from(src)].clone(),
                Step::Number(dst, n) => regs[usize::from(dst)] = n.into(),
                Step::Boolean(dst, b) => regs[usize::from(dst)] = b.into(),
                Step::Read(dst, obj, index) => {
                    regs[usize::from(dst)] = Self::read(code, &regs[usize::from(obj)], index)?
                }
                Step::Binary(op, dst, a, b) => {
                    regs[usize::from(dst)] =
                        Self::binary(op, &regs[usize::from(a)], &regs[usize::from(b)])?
                }
                Step::Not(r) => regs[usize::from(r)] = (!regs[usize::from(r)].to_boolean()).into(),
                Step::Branch(r, test, target) => {
                    if regs[usize::from(r)].to_boolean() == test {
                        pc = target;
                    }
                }
                Step::Jump(target) => pc = target,
                Step::Accumulate(r) => result = regs[usize::from(r)].clone(),
                Step::CheckReturn => {} // Not called for constructors.
                Step::Return => return Some((result, used)),
            }
        }
        None
    }
}

impl Context {
    /// Called only for synchronous host-to-JS calls with arguments in place.
    /// The full interpreter handles deadline polls, coverage and tracing.
    pub(crate) fn try_leaf_callback(
        &mut self,
        function: &JsObject,
        count: usize,
    ) -> Option<JsValue> {
        if cfg!(any(feature = "trace", feature = "fuzz"))
            || self.vm.journal.is_some()
            || self.deadline.is_some() && self.deadline_countdown < MAX_STEPS as u32
        {
            return None;
        }
        let function = function.downcast_ref::<OrdinaryFunction>()?;
        let code = function.codeblock();
        let program = code.leaf.get_or_init(|| Program::decode(code)).as_ref()?;
        self.check_runtime_limits().ok()?;
        let stack = &mut self.vm.stack.stack;
        let start = stack.len().checked_sub(count)?;
        let base = start.checked_sub(CallFrame::FUNCTION_PROLOGUE as usize)?;
        let (value, used) = program.evaluate(code, &stack[start..])?;
        if self.deadline.is_some() {
            self.deadline_countdown -= used;
        }
        stack.truncate(base);
        self.vm.set_return_value(JsValue::undefined());
        Some(value)
    }
}

// A sort compares the same records repeatedly. For a pure arithmetic
// callback, read its scalar inputs once from the already-collected items.
// Only ordinary own numeric data properties qualify. Projection never
// invokes an accessor, coerces a value or stores anything on a JS object.
#[derive(Clone, Copy)]
enum Math {
    Input {
        dst: usize,
        arg: usize,
        column: usize,
    },
    Constant(usize, f64),
    Copy(usize, usize),
    Binary(Opcode, usize, usize, usize),
    ReturnIf(usize, bool),
    Return(usize),
}

pub(crate) struct NumericSort {
    ops: Vec<Math>,
    stride: usize,
    inputs: Vec<f64>,
    steps: u32,
}

impl NumericSort {
    fn prepare(
        code: &CodeBlock,
        program: &Program,
        items: &[JsValue],
        ctx: &mut Context,
    ) -> Option<Self> {
        use crate::property::PropertyKey;
        let has_fields = program.0.iter().any(|s| matches!(s, Step::Read(..)));
        let mut columns = Vec::<PropertyKey>::new();
        let mut ops = Vec::new();
        let mut base = [None; MAX_REGS];
        let mut numeric = [false; MAX_REGS];
        let mut returning = None;
        for (pc, step) in program.0.iter().copied().enumerate() {
            if returning.is_some() && !matches!(step, Step::CheckReturn | Step::Return) {
                return None;
            }
            match step {
                Step::Arg(dst, arg) if arg < 2 => {
                    let d = usize::from(dst);
                    if has_fields {
                        base[d] = Some(arg);
                        numeric[d] = false;
                    } else {
                        numeric[d] = true;
                        ops.push(Math::Input {
                            dst: d,
                            arg,
                            column: 0,
                        });
                    }
                }
                Step::Read(dst, src, site) => {
                    let arg = base[usize::from(src)]?;
                    let key = PropertyKey::from(code.ic.get(site)?.name.clone());
                    if !matches!(key, PropertyKey::String(_)) {
                        return None;
                    }
                    let column = columns
                        .iter()
                        .position(|old| old == &key)
                        .unwrap_or_else(|| {
                            columns.push(key);
                            columns.len() - 1
                        });
                    let d = usize::from(dst);
                    base[d] = None;
                    numeric[d] = true;
                    ops.push(Math::Input {
                        dst: d,
                        arg,
                        column,
                    });
                }
                Step::Number(dst, n) => {
                    let d = usize::from(dst);
                    base[d] = None;
                    numeric[d] = true;
                    ops.push(Math::Constant(d, n));
                }
                Step::Copy(dst, src) => {
                    let (d, s) = (usize::from(dst), usize::from(src));
                    base[d] = base[s];
                    numeric[d] = numeric[s];
                    if numeric[s] {
                        ops.push(Math::Copy(d, s));
                    }
                }
                Step::Binary(op, dst, l, r)
                    if matches!(
                        op,
                        Opcode::Add | Opcode::Sub | Opcode::Mul | Opcode::Div | Opcode::Mod
                    ) =>
                {
                    let (d, l, r) = (usize::from(dst), usize::from(l), usize::from(r));
                    if !numeric[l] || !numeric[r] {
                        return None;
                    }
                    base[d] = None;
                    numeric[d] = true;
                    ops.push(Math::Binary(op, d, l, r));
                }
                Step::Branch(r, test, target) => {
                    // A short circuit can only return the tested number.
                    // Reject control flow joining a computation mid-way.
                    let Some(Step::Accumulate(out)) = program.0.get(target) else {
                        return None;
                    };
                    if usize::from(*out) != usize::from(r)
                        || !numeric[usize::from(r)]
                        || target <= pc
                        || !matches!(
                            &program.0[target + 1..],
                            [Step::CheckReturn, Step::Return, ..] | [Step::Return, ..]
                        )
                    {
                        return None;
                    }
                    ops.push(Math::ReturnIf(usize::from(r), test));
                }
                Step::Accumulate(r) if numeric[usize::from(r)] => returning = Some(usize::from(r)),
                Step::CheckReturn => {}
                Step::Return => {
                    ops.push(Math::Return(returning?));
                    break;
                }
                _ => return None,
            }
        }
        let stride = columns.len().max(1);
        let count = items.len().checked_mul(stride)?;
        // Limit extra temporary memory, independently of the JS heap.
        if count > 1024 * 1024 || !matches!(ops.last(), Some(Math::Return(_))) {
            return None;
        }
        let mut inputs = Vec::with_capacity(count);
        for (i, item) in items.iter().enumerate() {
            if i % 256 == 0 && !ctx.consume_steps(1) {
                return None;
            }
            if columns.is_empty() {
                inputs.push(item.as_number()?);
            } else {
                let obj = item.as_object()?;
                if !obj.is_ordinary() {
                    return None;
                }
                let borrowed = obj.try_borrow().ok()?;
                for key in &columns {
                    let slot = borrowed.shape().lookup(key)?;
                    if slot.attributes.is_accessor_descriptor() {
                        return None;
                    }
                    inputs.push(
                        borrowed
                            .properties()
                            .storage
                            .get(slot.index as usize)?
                            .as_number()?,
                    );
                }
            }
        }
        Some(Self {
            ops,
            stride,
            inputs,
            steps: program.0.len() as u32,
        })
    }

    pub(crate) fn compare(
        &self,
        left: usize,
        right: usize,
        ctx: &mut Context,
    ) -> crate::JsResult<std::cmp::Ordering> {
        if !ctx.consume_steps(self.steps) {
            return Err(crate::error::EngineError::DeadlinePassed.into());
        }
        let rows = [left * self.stride, right * self.stride];
        let mut values = [0.0_f64; MAX_REGS];
        for op in &self.ops {
            match *op {
                Math::Input { dst, arg, column } => values[dst] = self.inputs[rows[arg] + column],
                Math::Constant(d, n) => values[d] = n,
                Math::Copy(d, s) => values[d] = values[s],
                Math::Binary(op, d, l, r) => {
                    let (a, b) = (values[l], values[r]);
                    values[d] = match op {
                        Opcode::Add => a + b,
                        Opcode::Sub => a - b,
                        Opcode::Mul => a * b,
                        Opcode::Div => a / b,
                        Opcode::Mod => a % b,
                        _ => unreachable!("validated arithmetic operator"),
                    }
                }
                Math::ReturnIf(r, test) if test != (values[r] != 0.0 && !values[r].is_nan()) => {
                    continue;
                }
                Math::ReturnIf(r, _) | Math::Return(r) => {
                    return Ok(values[r]
                        .partial_cmp(&0.0)
                        .unwrap_or(std::cmp::Ordering::Equal));
                }
            }
        }
        unreachable!("validated callback return")
    }
}

impl Context {
    pub(crate) fn numeric_sort(
        &mut self,
        callback: &JsObject,
        items: &[JsValue],
    ) -> Option<NumericSort> {
        if items.len() < 32
            || cfg!(any(feature = "trace", feature = "fuzz"))
            || self.vm.journal.is_some()
            || self.vm.stack.stack.len().saturating_add(4)
                >= self.vm.runtime_limits.stack_size_limit()
        {
            return None;
        }
        self.check_runtime_limits().ok()?;
        let f = callback.downcast_ref::<OrdinaryFunction>()?;
        let code = f.codeblock();
        let program = code.leaf.get_or_init(|| Program::decode(code)).as_ref()?;
        NumericSort::prepare(code, program, items, self)
    }
}
