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
