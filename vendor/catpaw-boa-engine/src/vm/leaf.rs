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
pub(crate) const MAX_LEAF_STEPS: u32 = MAX_STEPS as u32;

/// Contains only operands and numeric literals, never JavaScript heap data.
#[derive(Debug, Clone)]
pub(crate) struct Program(Box<[Step]>, Option<Direct>);

/// A complete return expression over arguments, with no intermediate
/// side effects. A failed guard falls back to the ordinary interpreter.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Direct {
    Argument(usize),
    Field(usize, usize),
    Index(usize, usize),
    Binary(Opcode, usize, usize),
    Constant(f64),
    ConstantInt(i32),
}

impl Direct {
    fn lower(steps: &[Step]) -> Option<Self> {
        let mut arguments = [None; MAX_REGS];
        let mut i = 0;
        while let Some(&Step::Arg(r, n)) = steps.get(i) {
            arguments[usize::from(r)] = Some(n);
            i += 1;
        }
        let rest = &steps[i..];
        let (expression, tail) = if matches!(rest.first(), Some(Step::Accumulate(_))) {
            (None, rest)
        } else {
            let (step, tail) = rest.split_first()?;
            (Some(*step), tail)
        };
        let [
            Step::Accumulate(result),
            Step::CheckReturn,
            Step::Return,
            ..,
        ] = tail
        else {
            return None;
        };
        let result = usize::from(*result);
        match expression {
            None => Some(Self::Argument(arguments[result]?)),
            Some(Step::Read(dst, src, key)) if usize::from(dst) == result => {
                Some(Self::Field(arguments[usize::from(src)]?, key))
            }
            Some(Step::ReadIndex(dst, src, key)) if usize::from(dst) == result => Some(
                Self::Index(arguments[usize::from(src)]?, arguments[usize::from(key)]?),
            ),
            Some(Step::Binary(op, dst, a, b)) if usize::from(dst) == result => Some(Self::Binary(
                op,
                arguments[usize::from(a)]?,
                arguments[usize::from(b)]?,
            )),
            Some(Step::Number(dst, n)) if usize::from(dst) == result => Some(Self::Constant(n)),
            Some(Step::Int(dst, n)) if usize::from(dst) == result => Some(Self::ConstantInt(n)),
            _ => None,
        }
    }

    #[inline(always)]
    fn evaluate(self, code: &CodeBlock, args: &[JsValue]) -> Option<JsValue> {
        let undefined = JsValue::undefined();
        let get = |n| args.get(n).unwrap_or(&undefined);
        match self {
            Self::Argument(n) => Some(get(n).clone()),
            Self::Field(n, key) => Program::read(code, get(n), key),
            Self::Index(n, key) => Program::read_index(get(n), get(key)),
            Self::Binary(op, a, b) => Program::binary(op, get(a), get(b)),
            Self::Constant(n) => Some(n.into()),
            Self::ConstantInt(n) => Some(n.into()),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Arg(Reg, usize),
    Copy(Reg, Reg),
    Int(Reg, i32),
    Number(Reg, f64),
    Boolean(Reg, bool),
    Read(Reg, Reg, usize),
    ReadIndex(Reg, Reg, Reg),
    StoreRecord(Reg, usize),
    Binary(Opcode, Reg, Reg, Reg),
    Inc(Reg, Reg),
    Dec(Reg, Reg),
    Not(Reg),
    TypeTest(Reg, Reg, u8),
    TypeBranch(Reg, u8, usize),
    Branch(Reg, bool, usize),
    IntBranch(Reg, Opcode, i8, bool, usize),
    NullBranch(Reg, bool, bool, usize),
    Jump(usize),
    Accumulate(Reg),
    CheckReturn,
    Return,
}

#[cfg(not(any(feature = "trace", feature = "fuzz")))]
pub(super) struct RecordFactory<'a> {
    steps: &'a [Step],
    layout: &'a super::opcode::RecordLayout,
    constants: &'a [super::Constant],
    kinds: [Option<bool>; MAX_REGS],
    output: u16,
}

#[cfg(not(any(feature = "trace", feature = "fuzz")))]
impl RecordFactory<'_> {
    pub(super) fn cost(&self) -> u32 {
        self.steps.len() as u32 + 4
    }

    /// Keep scalar intermediates unboxed. Overflow, negative zero and
    /// zero divisors must retry through the full Number implementation.
    pub(super) fn create(&self, prototype: &JsObject, argument: i32) -> Option<JsObject> {
        let mut r = [0i32; MAX_REGS];
        for &step in self.steps {
            let (dst, value) = match step {
                Step::Arg(dst, _) => (dst, argument),
                Step::Int(dst, n) => (dst, n),
                Step::Boolean(dst, b) => (dst, i32::from(b)),
                Step::Copy(dst, src) => (dst, r[usize::from(src)]),
                Step::Binary(op, dst, l, right) => {
                    let (a, b) = (r[usize::from(l)], r[usize::from(right)]);
                    let v = match op {
                        Opcode::Add => a.checked_add(b)?,
                        Opcode::Sub => a.checked_sub(b)?,
                        Opcode::Mul if (a == 0 && b < 0) || (b == 0 && a < 0) => return None,
                        Opcode::Mul => a.checked_mul(b)?,
                        Opcode::Mod => {
                            let rem = a.checked_rem(b)?;
                            if rem == 0 && a < 0 {
                                return None;
                            }
                            rem
                        }
                        Opcode::StrictEq => i32::from(a == b),
                        Opcode::StrictNotEq => i32::from(a != b),
                        _ => return None,
                    };
                    (dst, v)
                }
                _ => return None,
            };
            r[usize::from(dst)] = value;
        }
        let mut regs = [const { JsValue::undefined() }; MAX_REGS];
        let mut fields = self.output;
        while fields != 0 {
            let i = fields.trailing_zeros() as usize;
            regs[i] = if self.kinds[i]? {
                (r[i] != 0).into()
            } else {
                r[i].into()
            };
            fields &= fields - 1;
        }
        self.layout
            .create_cached(prototype, &mut regs, 0, self.constants)
    }
}

impl Program {
    /// A previously validated leaf that only applies an operator to
    /// its two positional arguments. Preserve operand order and cost.
    #[cfg(not(any(feature = "trace", feature = "fuzz")))]
    pub(super) fn binary_reducer(&self) -> Option<(Opcode, u32)> {
        match self.1? {
            Direct::Binary(op, 0, 1) => Some((op, self.0.len() as u32)),
            _ => None,
        }
    }

    /// A direct return of argument zero indexed by argument one.
    #[cfg(not(any(feature = "trace", feature = "fuzz")))]
    pub(super) fn forwarding_get(&self) -> Option<u32> {
        matches!(self.1, Some(Direct::Index(0, 1))).then_some(self.0.len() as u32)
    }

    /// Accept only straight-line scalar expressions with a single
    /// final allocation. A failed guard can restart before this call.
    #[cfg(not(any(feature = "trace", feature = "fuzz")))]
    pub(super) fn record_factory<'a>(&'a self, code: &'a CodeBlock) -> Option<RecordFactory<'a>> {
        let i = self
            .0
            .iter()
            .position(|step| matches!(step, Step::StoreRecord(..)))?;
        let [
            Step::StoreRecord(dst, index),
            Step::Accumulate(src),
            Step::CheckReturn,
            Step::Return,
            ..,
        ] = &self.0[i..]
        else {
            return None;
        };
        if usize::from(*dst) != usize::from(*src) {
            return None;
        }
        let super::Constant::Record(layout) = code.constants.get(*index)? else {
            return None;
        };
        let mut kinds = [None::<bool>; MAX_REGS];
        for &step in &self.0[..i] {
            // false = integer, true = boolean. No implicit conversions
            // or reads of a previous invocation's scratch registers.
            let (dst, boolean) = match step {
                Step::Arg(dst, 0) | Step::Int(dst, _) => (dst, false),
                Step::Boolean(dst, _) => (dst, true),
                Step::Copy(dst, src) => (dst, kinds[usize::from(src)]?),
                Step::Binary(op, dst, l, r)
                    if !kinds[usize::from(l)]? && !kinds[usize::from(r)]? =>
                {
                    (
                        dst,
                        match op {
                            Opcode::Add | Opcode::Sub | Opcode::Mul | Opcode::Mod => false,
                            Opcode::StrictEq | Opcode::StrictNotEq => true,
                            _ => return None,
                        },
                    )
                }
                _ => return None,
            };
            kinds[usize::from(dst)] = Some(boolean);
        }
        let mut output = 0u16;
        for (_, source) in &layout.fields {
            if let super::opcode::RecordValue::Temporary(n) | super::opcode::RecordValue::Local(n) =
                *source
            {
                kinds[n as usize]?;
                output |= 1 << n;
            }
        }
        Some(RecordFactory {
            steps: &self.0[..i],
            layout,
            constants: &code.constants,
            kinds,
            output,
        })
    }

    /// Only lower fully decoded small bodies with forward control flow.
    /// Every possible instruction, including an untaken branch, is checked.
    pub(crate) fn decode(code: &CodeBlock) -> Option<Self> {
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
        // One bytecode instruction may expand into more than one step.
        // Only original instruction boundaries are legal branch targets.
        let mut offsets = ArrayVec::<(usize, usize), MAX_STEPS>::new();
        let mut steps = Vec::new();
        let raw = |address: Address| address.as_u32() as usize;
        for (pc, opcode, inst) in InstructionIterator::new(&code.bytecode) {
            offsets.try_push((pc, steps.len())).ok()?;
            if let I::GetArgumentRange {
                index,
                first,
                count,
            } = inst
            {
                if steps.len() + usize::from(count) > MAX_STEPS {
                    return None;
                }
                for i in 0..u32::from(count) {
                    steps.push(Step::Arg(
                        (u32::from(first) + i).into(),
                        usize::from(index) + i as usize,
                    ));
                }
                continue;
            }
            if let I::GetArgumentPair {
                index,
                first,
                second,
            } = inst
            {
                let i = usize::from(index);
                if steps.len() + 2 > MAX_STEPS {
                    return None;
                }
                steps.push(Step::Arg(first, i));
                steps.push(Step::Arg(second, i + 1));
                continue;
            }
            if steps.len() >= MAX_STEPS {
                return None;
            }
            steps.push(match inst {
                I::GetArgument { index, dst } => Step::Arg(dst, index.into()),
                I::Move { src, dst } => Step::Copy(dst, src),
                I::StoreZero { dst } => Step::Int(dst, 0),
                I::StoreOne { dst } => Step::Int(dst, 1),
                I::StoreInt8 { dst, value } => Step::Int(dst, i32::from(value)),
                I::StoreInt16 { dst, value } => Step::Int(dst, i32::from(value)),
                I::StoreInt32 { dst, value } => Step::Int(dst, value),
                I::StoreFloat { dst, value } => Step::Number(dst, f64::from(value)),
                I::StoreDouble { dst, value } => Step::Number(dst, value),
                I::StoreTrue { dst } => Step::Boolean(dst, true),
                I::StoreFalse { dst } => Step::Boolean(dst, false),
                I::StoreRecord { dst, index } => Step::StoreRecord(dst, index.into()),
                I::Inc { dst, src } => Step::Inc(dst, src),
                I::Dec { dst, src } => Step::Dec(dst, src),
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
                I::GetPropertyByValue {
                    dst,
                    key,
                    receiver,
                    object,
                } if usize::from(receiver) == usize::from(object) => {
                    Step::ReadIndex(dst, object, key)
                }
                I::Add { dst, lhs, rhs }
                | I::Sub { dst, lhs, rhs }
                | I::Mul { dst, lhs, rhs }
                | I::Div { dst, lhs, rhs }
                | I::Mod { dst, lhs, rhs }
                | I::BitAnd { dst, lhs, rhs }
                | I::BitOr { dst, lhs, rhs }
                | I::BitXor { dst, lhs, rhs }
                | I::ShiftLeft { dst, lhs, rhs }
                | I::ShiftRight { dst, lhs, rhs }
                | I::UnsignedShiftRight { dst, lhs, rhs }
                | I::StrictEq { dst, lhs, rhs }
                | I::StrictNotEq { dst, lhs, rhs }
                | I::LessThan { dst, lhs, rhs }
                | I::LessThanOrEq { dst, lhs, rhs }
                | I::GreaterThan { dst, lhs, rhs }
                | I::GreaterThanOrEq { dst, lhs, rhs } => Step::Binary(opcode, dst, lhs, rhs),
                I::TestType { dst, value, tag } => Step::TypeTest(dst, value, tag),
                I::JumpIfType {
                    address,
                    value,
                    tag,
                } => Step::TypeBranch(value, tag, raw(address)),
                I::LogicalNot { value } => Step::Not(value),
                I::JumpIfFalse { address, value } | I::LogicalAnd { address, value } => {
                    Step::Branch(value, false, raw(address))
                }
                I::JumpIfTrue { address, value } | I::LogicalOr { address, value } => {
                    Step::Branch(value, true, raw(address))
                }
                I::JumpIfInteger {
                    address,
                    value,
                    comparison,
                    literal,
                    expected,
                } => Step::IntBranch(
                    value,
                    Opcode::decode(comparison),
                    literal,
                    expected != 0,
                    raw(address),
                ),
                I::JumpIfNull { address, value }
                | I::JumpIfNotNull { address, value }
                | I::JumpIfLooseNull { address, value }
                | I::JumpIfNotLooseNull { address, value } => Step::NullBranch(
                    value,
                    matches!(opcode, Opcode::JumpIfNull | Opcode::JumpIfNotNull),
                    matches!(opcode, Opcode::JumpIfNull | Opcode::JumpIfLooseNull),
                    raw(address),
                ),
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
            if let Step::TypeBranch(_, _, target)
            | Step::Jump(target)
            | Step::Branch(_, _, target)
            | Step::IntBranch(_, _, _, _, target)
            | Step::NullBranch(_, _, _, target) = step
            {
                let index = offsets
                    .binary_search_by_key(target, |&(address, _)| address)
                    .ok()?;
                *target = offsets[index].1;
                if *target <= i {
                    return None;
                }
            }
        }
        let direct = Direct::lower(&steps);
        Some(Self(steps.into_boxed_slice(), direct))
    }

    /// Early exits here can only drop local values. A cache miss, getter,
    /// proxy, exotic object or primitive receiver goes through normal Get.
    fn read(code: &CodeBlock, receiver: &JsValue, index: usize) -> Option<JsValue> {
        receiver.with_object(|obj| {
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
        })?
    }

    /// Direct indexed or own string-keyed data property read with zero
    /// side effects. Falls back on accessors, proxies, or missing keys.
    #[inline]
    pub(super) fn read_index(receiver: &JsValue, key: &JsValue) -> Option<JsValue> {
        if let Some(v) = super::opcode::read_indexed(receiver, key) {
            return Some(v);
        }
        let prop_key = if let Some(sym) = key.as_symbol() {
            crate::property::PropertyKey::Symbol(sym)
        } else {
            crate::property::PropertyKey::from(key.as_string()?)
        };
        receiver.with_object(|obj| {
            if !obj.is_ordinary() {
                return None;
            }
            let obj = obj.try_borrow().ok()?;
            if obj.pending_intrinsic || matches!(prop_key, crate::property::PropertyKey::Index(_)) {
                return None;
            }
            let slot = obj.shape().lookup(&prop_key)?;
            if slot.attributes.is_accessor_descriptor() {
                return None;
            }
            obj.properties().storage.get(slot.index as usize).cloned()
        })?
    }

    #[inline]
    fn binary(op: Opcode, lhs: &JsValue, rhs: &JsValue) -> Option<JsValue> {
        match op {
            Opcode::StrictEq => Some(lhs.strict_equals(rhs).into()),
            Opcode::StrictNotEq => Some((!lhs.strict_equals(rhs)).into()),
            Opcode::Add => lhs.add_fast(rhs),
            Opcode::Sub => lhs.sub_fast(rhs),
            Opcode::Mul => lhs.mul_fast(rhs),
            Opcode::Div => lhs.div_fast(rhs),
            Opcode::Mod => lhs.rem_fast(rhs),
            Opcode::BitAnd => lhs.bitand_fast(rhs),
            Opcode::BitOr => lhs.bitor_fast(rhs),
            Opcode::BitXor => lhs.bitxor_fast(rhs),
            Opcode::ShiftLeft => lhs.shl_fast(rhs),
            Opcode::ShiftRight => lhs.shr_fast(rhs),
            Opcode::UnsignedShiftRight => lhs.ushr_fast(rhs),
            Opcode::LessThan => lhs.lt_fast(rhs).map(JsValue::from),
            Opcode::LessThanOrEq => lhs.le_fast(rhs).map(JsValue::from),
            Opcode::GreaterThan => lhs.gt_fast(rhs).map(JsValue::from),
            Opcode::GreaterThanOrEq => lhs.ge_fast(rhs).map(JsValue::from),
            _ => None,
        }
    }

    #[inline]
    pub(crate) fn evaluate_fast(
        &self,
        code: &CodeBlock,
        realm: &crate::realm::Realm,
        args: &[JsValue],
    ) -> Option<(JsValue, u32)> {
        if let Some(expr) = self.1 {
            return Some((expr.evaluate(code, args)?, self.0.len() as u32));
        }
        self.evaluate_steps(code, realm, args)
    }

    fn evaluate_steps(
        &self,
        code: &CodeBlock,
        realm: &crate::realm::Realm,
        args: &[JsValue],
    ) -> Option<(JsValue, u32)> {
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
                Step::Int(dst, n) => regs[usize::from(dst)] = n.into(),
                Step::Number(dst, n) => regs[usize::from(dst)] = n.into(),
                Step::Boolean(dst, b) => regs[usize::from(dst)] = b.into(),
                Step::Read(dst, obj, index) => {
                    regs[usize::from(dst)] = Self::read(code, &regs[usize::from(obj)], index)?
                }
                Step::ReadIndex(dst, obj, key) => {
                    regs[usize::from(dst)] =
                        Self::read_index(&regs[usize::from(obj)], &regs[usize::from(key)])?
                }
                Step::StoreRecord(dst, index) => {
                    let super::Constant::Record(layout) = code.constants.get(index)? else {
                        return None;
                    };
                    let prototype = realm.intrinsics().constructors().object().prototype_ref();
                    let obj = layout.create_cached(prototype, &mut regs, 0, &code.constants)?;
                    regs[usize::from(dst)] = obj.into();
                }
                Step::Inc(dst, src) => {
                    let v = regs[usize::from(src)].as_i32()?.checked_add(1)?;
                    regs[usize::from(dst)] = v.into();
                }
                Step::Dec(dst, src) => {
                    let v = regs[usize::from(src)].as_i32()?.checked_sub(1)?;
                    regs[usize::from(dst)] = v.into();
                }
                Step::Binary(op, dst, a, b) => {
                    regs[usize::from(dst)] =
                        Self::binary(op, &regs[usize::from(a)], &regs[usize::from(b)])?
                }
                Step::TypeTest(dst, value, tag) => {
                    regs[usize::from(dst)] =
                        super::opcode::type_test(&regs[usize::from(value)], tag).into()
                }
                Step::TypeBranch(reg, tag, target) => {
                    if super::opcode::type_test(&regs[usize::from(reg)], tag) {
                        pc = target;
                    }
                }
                Step::Not(r) => regs[usize::from(r)] = (!regs[usize::from(r)].to_boolean()).into(),
                Step::Branch(r, test, target) => {
                    if regs[usize::from(r)].to_boolean() == test {
                        pc = target;
                    }
                }
                Step::IntBranch(r, op, n, wanted, target) => {
                    let left = &regs[usize::from(r)];
                    let right = JsValue::from(i32::from(n));
                    let yes = if op == Opcode::Eq {
                        left.equal_without_conversion(&right)?
                    } else {
                        Self::binary(op, left, &right)?.as_boolean()?
                    };
                    if yes == wanted {
                        pc = target;
                    }
                }
                Step::NullBranch(r, strict, wanted, target) => {
                    let left = &regs[usize::from(r)];
                    let yes = if strict {
                        left.is_null()
                    } else {
                        left.equal_without_conversion(&JsValue::null())?
                    };
                    if yes == wanted {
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
    /// Try the same guarded program for an ordinary JS-to-JS call. The
    /// caller has checked the runtime limits and supplied the full stack
    /// prologue. A miss must leave every input available for normal entry.
    #[inline]
    pub(crate) fn try_leaf_stacked(
        &mut self,
        code: &CodeBlock,
        realm: &crate::realm::Realm,
        argc: usize,
    ) -> bool {
        if cfg!(any(
            feature = "trace",
            feature = "fuzz",
            feature = "native-backtrace"
        )) || self.vm.journal.is_some()
            || self.deadline.is_some() && self.deadline_countdown < MAX_STEPS as u32
        {
            return false;
        }
        let Some(program) = code.leaf.get_or_init(|| Program::decode(code)).as_ref() else {
            return false;
        };
        let stack = &self.vm.stack.stack;
        let first = stack.len() - argc;
        let Some((result, cost)) = program.evaluate_fast(code, realm, &stack[first..]) else {
            return false;
        };
        if self.deadline.is_some() {
            self.deadline_countdown -= cost;
        }
        self.vm
            .stack
            .stack
            .truncate(first - CallFrame::FUNCTION_PROLOGUE as usize);
        self.vm.stack.push(result);
        self.vm.set_return_value(JsValue::undefined());
        true
    }

    pub(crate) fn try_index_mapper(&mut self, function: &JsObject, count: usize) -> bool {
        self.try_array_leaf_batch(function, Direct::Argument(1), 2, count)
    }

    pub(crate) fn try_sum_reducer(&mut self, function: &JsObject, count: usize) -> bool {
        self.try_array_leaf_batch(function, Direct::Binary(Opcode::Add, 0, 1), 4, count)
    }

    /// Check and account for a batch of identical non-throwing callbacks.
    /// The caller has proved the input is dense (or entirely missing),
    /// and that the output stays private. No allocation or JS call can
    /// occur between equivalent frame checks. Stop at each poll boundary.
    fn try_array_leaf_batch(
        &mut self,
        function: &JsObject,
        expected: Direct,
        arity: usize,
        count: usize,
    ) -> bool {
        if cfg!(any(
            feature = "trace",
            feature = "fuzz",
            feature = "native-backtrace"
        )) || self.vm.journal.is_some()
            || !(8..=65536).contains(&count)
            || self
                .vm
                .stack
                .stack
                .len()
                .saturating_add(arity + CallFrame::FUNCTION_PROLOGUE as usize)
                >= self.vm.runtime_limits.stack_size_limit()
            || self.check_runtime_limits().is_err()
        {
            return false;
        }
        let Some(function) = function.downcast_ref::<OrdinaryFunction>() else {
            return false;
        };
        let code = function.codeblock();
        let Some(program) = code.leaf.get_or_init(|| Program::decode(code)).as_ref() else {
            return false;
        };
        if program.1 != Some(expected) {
            return false;
        }
        let cost = program.0.len() as u32;
        let mut left = count as u32;
        while left != 0 {
            let batch = left.min(Self::DEADLINE_CHECK_INTERVAL / cost);
            if !self.consume_steps(batch * cost) {
                return false;
            }
            left -= batch;
        }
        self.vm.set_return_value(JsValue::undefined());
        true
    }

    /// Called before pushing the arguments of a synchronous host call.
    /// Check the same prospective frame boundary as the normal call.
    /// The full interpreter handles deadline polls, coverage and tracing.
    pub(crate) fn try_leaf_callback(
        &mut self,
        function: &JsObject,
        args: &[JsValue],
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
        if self
            .vm
            .stack
            .stack
            .len()
            .saturating_add(args.len())
            .saturating_add(CallFrame::FUNCTION_PROLOGUE as usize)
            >= self.vm.runtime_limits.stack_size_limit()
        {
            return None;
        }
        let (value, used) = program.evaluate_fast(code, function.realm(), args)?;
        if self.deadline.is_some() {
            self.deadline_countdown -= used;
        }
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

/// A subtraction (or a chain of subtractions joined with ||) is a
/// lexicographic comparison. Preserve operand order and the original
/// subtraction even for infinities, signed zeros and NaN.
#[derive(Clone, Copy)]
struct Difference {
    left: (usize, usize),
    right: (usize, usize),
}

impl Difference {
    fn lower(mut ops: &[Math]) -> Option<Vec<Self>> {
        let mut keys = Vec::new();
        loop {
            let [
                Math::Input {
                    dst: a,
                    arg: ai,
                    column: ac,
                },
                Math::Input {
                    dst: b,
                    arg: bi,
                    column: bc,
                },
                Math::Binary(Opcode::Sub, dst, l, r),
                tail,
                rest @ ..,
            ] = ops
            else {
                return None;
            };
            if a == b || a != l || b != r {
                return None;
            }
            keys.push(Self {
                left: (*ai, *ac),
                right: (*bi, *bc),
            });
            match tail {
                Math::ReturnIf(v, true) if v == dst => ops = rest,
                Math::Return(v) if v == dst && rest.is_empty() => return Some(keys),
                _ => return None,
            }
        }
    }
}

pub(crate) struct NumericSort {
    differences: Option<Vec<Difference>>,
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
                Step::Int(dst, n) => {
                    let d = usize::from(dst);
                    base[d] = None;
                    numeric[d] = true;
                    ops.push(Math::Constant(d, f64::from(n)));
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
        // Validate the projection once per run of identical immutable
        // shapes. A zero stamp (including unique shapes) never hits.
        let mut layout = 0;
        let mut slots = Vec::with_capacity(columns.len());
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
                let id = borrowed.shape().shared_layout_id();
                if id == 0 || id != layout {
                    slots.clear();
                    for key in &columns {
                        let slot = borrowed.shape().lookup(key)?;
                        if slot.attributes.is_accessor_descriptor() {
                            return None;
                        }
                        slots.push(slot.index as usize);
                    }
                    layout = id;
                }
                for &index in &slots {
                    inputs.push(borrowed.properties().storage.get(index)?.as_number()?);
                }
            }
        }
        Some(Self {
            differences: Difference::lower(&ops),
            ops,
            stride,
            inputs,
            steps: program.0.len() as u32,
        })
    }

    /// Lexicographic chains of differences on corresponding integer
    /// fields define a total order. Stable byte passes avoid repeated
    /// comparison dispatch. Other projections keep the general merge sort.
    pub(crate) fn integer_order(
        &self,
        len: usize,
        ctx: &mut Context,
    ) -> crate::JsResult<Option<Vec<usize>>> {
        let Some(keys) = &self.differences else {
            return Ok(None);
        };
        if len < 256
            || keys
                .iter()
                .any(|k| k.left.0 == k.right.0 || k.left.1 != k.right.1)
        {
            return Ok(None);
        }
        let mut order: Vec<_> = (0..len).collect();
        let mut scratch = vec![0; len];
        let mut digits = Vec::with_capacity(len);
        for key in keys.iter().rev() {
            let direction = if key.left.0 == 0 {
                0x8000_0000
            } else {
                0x7fff_ffff
            };
            digits.clear();
            let mut changes = 0;
            for (i, row) in self.inputs.chunks_exact(self.stride).enumerate() {
                if i % 128 == 0 && !ctx.consume_steps(128 * self.steps) {
                    return Err(crate::error::EngineError::DeadlinePassed.into());
                }
                let value = row[key.left.1];
                let integer = value as i32;
                if f64::from(integer) != value {
                    return Ok(None);
                }
                digits.push(integer as u32 ^ direction);
                changes |= digits[i] ^ digits[0];
            }
            for shift in [0, 8, 16, 24] {
                if (changes >> shift) & 255 == 0 {
                    continue;
                }
                let mut offsets = [0usize; 256];
                for (i, &value) in digits.iter().enumerate() {
                    if i % 1024 == 0 && !ctx.consume_steps(1024) {
                        return Err(crate::error::EngineError::DeadlinePassed.into());
                    }
                    offsets[((value >> shift) & 255) as usize] += 1;
                }
                let mut start = 0;
                for slot in &mut offsets {
                    let count = *slot;
                    *slot = start;
                    start += count;
                }
                for (i, &index) in order.iter().enumerate() {
                    if i % 1024 == 0 && !ctx.consume_steps(1024) {
                        return Err(crate::error::EngineError::DeadlinePassed.into());
                    }
                    let dest = &mut offsets[((digits[index] >> shift) & 255) as usize];
                    scratch[*dest] = index;
                    *dest += 1;
                }
                std::mem::swap(&mut order, &mut scratch);
            }
        }
        Ok(Some(order))
    }

    #[inline]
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
        if let Some(keys) = &self.differences {
            for &Difference {
                left: (a, x),
                right: (b, y),
            } in keys
            {
                let delta = self.inputs[rows[a] + x] - self.inputs[rows[b] + y];
                if delta < 0.0 {
                    return Ok(std::cmp::Ordering::Less);
                }
                if delta > 0.0 {
                    return Ok(std::cmp::Ordering::Greater);
                }
            }
            return Ok(std::cmp::Ordering::Equal);
        }
        self.compare_math(rows)
    }

    fn compare_math(&self, rows: [usize; 2]) -> crate::JsResult<std::cmp::Ordering> {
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
    /// A filter over a single field can scan a dense array without
    /// constructing the three callback arguments for every element.
    /// No JS or GC allocations are allowed during the scan. The caller
    /// owns a fresh, unobservable output array, so misses can restart.
    pub(crate) fn filter_by_field(
        &mut self,
        callback: &JsObject,
        source: &JsObject,
        length: u64,
    ) -> Option<thin_vec::ThinVec<JsValue>> {
        use crate::{object::IndexedProperties, property::PropertyKey};
        if cfg!(any(
            feature = "trace",
            feature = "fuzz",
            feature = "native-backtrace"
        )) || self.vm.journal.is_some()
            || self
                .vm
                .stack
                .stack
                .len()
                .saturating_add(3 + CallFrame::FUNCTION_PROLOGUE as usize)
                >= self.vm.runtime_limits.stack_size_limit()
        {
            return None;
        }
        self.check_runtime_limits().ok()?;
        let function = callback.downcast_ref::<OrdinaryFunction>()?;
        let code = function.codeblock();
        let program = code.leaf.get_or_init(|| Program::decode(code)).as_ref()?;
        let Direct::Field(0, site) = program.1? else {
            return None;
        };
        let key = PropertyKey::from(code.ic.get(site)?.name.clone());
        if !matches!(key, PropertyKey::String(_)) {
            return None;
        }
        let array = source.try_borrow().ok()?;
        let IndexedProperties::DenseElement(items) = &array.properties().indexed_properties else {
            return None;
        };
        // The species getter may have changed the original array.
        if items.len() as u64 != length {
            return None;
        }
        let mut selected = thin_vec::ThinVec::new();
        let (mut layout, mut index) = (0, 0);
        for item in items {
            if !self.consume_steps(program.0.len() as u32) {
                return None;
            }
            let keep = item.with_object(|obj| {
                if !obj.is_ordinary() {
                    return None;
                }
                let data = obj.try_borrow().ok()?;
                let id = data.shape().shared_layout_id();
                if id == 0 || id != layout {
                    let slot = data.shape().lookup(&key)?;
                    if slot.attributes.is_accessor_descriptor() {
                        return None;
                    }
                    layout = id;
                    index = slot.index as usize;
                }
                Some(data.properties().storage.get(index)?.to_boolean())
            })??;
            if keep {
                selected.push(item.clone());
            }
        }
        self.vm.set_return_value(JsValue::undefined());
        Some(selected)
    }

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

#[cfg(all(test, not(any(feature = "trace", feature = "fuzz"))))]
mod tests {
    use super::*;
    use boa_parser::Source;

    #[test]
    fn paired_arguments_keep_numeric_sort_and_forward_branches_available() {
        let ctx = &mut Context::default();
        let cmp = ctx
            .eval(Source::from_bytes("(a,b)=>a-b || b-a"))
            .unwrap()
            .as_object()
            .unwrap();
        let input: Vec<JsValue> = (0..64).map(JsValue::from).collect();
        let plan = ctx
            .numeric_sort(&cmp, &input)
            .expect("eligible numeric comparator");
        for (a, b) in [(0, 63), (55, 7), (22, 22)] {
            assert_eq!(plan.compare(a, b, ctx).unwrap(), a.cmp(&b));
        }
    }
}
