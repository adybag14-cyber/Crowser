use crate::{
    Context, JsResult,
    vm::opcode::{Address, Operation, RegisterOperand},
};
use thin_vec::ThinVec;

/// `Jump` implements the Opcode Operation for `Opcode::Jump`
///
/// Operation:
///  - Unconditional jump to address.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Jump;

impl Jump {
    #[inline(always)]
    pub(crate) fn operation(address: Address, context: &mut Context) {
        context.vm.frame_mut().pc = u32::from(address);
    }
}

impl Operation for Jump {
    const NAME: &'static str = "Jump";
    const INSTRUCTION: &'static str = "INST - Jump";
    const COST: u8 = 1;
}

// `JumpIfTrue` implements the Opcode Operation for `Opcode::JumpIfTrue`
///
/// Operation:
///  - Conditional jump to address.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpIfTrue;

impl JumpIfTrue {
    #[inline(always)]
    pub(crate) fn operation((address, value): (Address, RegisterOperand), context: &mut Context) {
        let value = context.vm.get_register(value.into());
        if value.to_boolean() {
            context.vm.frame_mut().pc = u32::from(address);
        }
    }
}

impl Operation for JumpIfTrue {
    const NAME: &'static str = "JumpIfTrue";
    const INSTRUCTION: &'static str = "INST - JumpIfTrue";
    const COST: u8 = 1;
}

/// `JumpIfFalse` implements the Opcode Operation for `Opcode::JumpIfFalse`
///
/// Operation:
///  - Conditional jump to address.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpIfFalse;

impl JumpIfFalse {
    #[inline(always)]
    pub(crate) fn operation((address, value): (Address, RegisterOperand), context: &mut Context) {
        let value = context.vm.get_register(value.into());
        if !value.to_boolean() {
            context.vm.frame_mut().pc = u32::from(address);
        }
    }
}

impl Operation for JumpIfFalse {
    const NAME: &'static str = "JumpIfFalse";
    const INSTRUCTION: &'static str = "INST - JumpIfFalse";
    const COST: u8 = 1;
}

/// `JumpIfNotUndefined` implements the Opcode Operation for `Opcode::JumpIfNotUndefined`
///
/// Operation:
///  - Conditional jump to address.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpIfNotUndefined;

impl JumpIfNotUndefined {
    #[inline(always)]
    pub(crate) fn operation((address, value): (Address, RegisterOperand), context: &mut Context) {
        let value = context.vm.get_register(value.into());
        if !value.is_undefined() {
            context.vm.frame_mut().pc = u32::from(address);
        }
    }
}

impl Operation for JumpIfNotUndefined {
    const NAME: &'static str = "JumpIfNotUndefined";
    const INSTRUCTION: &'static str = "INST - JumpIfNotUndefined";
    const COST: u8 = 1;
}

/// `JumpIfNullOrUndefined` implements the Opcode Operation for `Opcode::JumpIfNullOrUndefined`
///
/// Operation:
///  - Conditional jump to address.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpIfNullOrUndefined;

impl JumpIfNullOrUndefined {
    #[inline(always)]
    pub(crate) fn operation((address, value): (Address, RegisterOperand), context: &mut Context) {
        let value = context.vm.get_register(value.into());
        if value.is_null_or_undefined() {
            context.vm.frame_mut().pc = u32::from(address);
        }
    }
}

impl Operation for JumpIfNullOrUndefined {
    const NAME: &'static str = "JumpIfNullOrUndefined";
    const INSTRUCTION: &'static str = "INST - JumpIfNullOrUndefined";
    const COST: u8 = 1;
}

/// `JumpIfNotLessThan` implements the Opcode Operation for `Opcode::JumpIfNotLessThan`
///
/// Operation:
///  - Fused `<` comparison + conditional jump. Jumps if `!(lhs < rhs)`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpIfNotLessThan;

impl JumpIfNotLessThan {
    #[inline(always)]
    pub(crate) fn operation(
        (address, lhs, rhs): (Address, RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let lhs = context.vm.get_register(lhs.into());
        let rhs = context.vm.get_register(rhs.into());
        if let Some(result) = lhs.lt_fast(rhs) {
            if !result {
                context.vm.frame_mut().pc = u32::from(address);
            }
            return Ok(());
        }
        let lhs = lhs.clone();
        let rhs = rhs.clone();
        if !lhs.lt(&rhs, context)? {
            context.vm.frame_mut().pc = u32::from(address);
        }
        Ok(())
    }
}

impl Operation for JumpIfNotLessThan {
    const NAME: &'static str = "JumpIfNotLessThan";
    const INSTRUCTION: &'static str = "INST - JumpIfNotLessThan";
    const COST: u8 = 2;
}

/// `JumpIfNotLessThanOrEqual` implements the Opcode Operation for `Opcode::JumpIfNotLessThanOrEqual`
///
/// Operation:
///  - Fused `<=` comparison + conditional jump. Jumps if `!(lhs <= rhs)`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpIfNotLessThanOrEqual;

impl JumpIfNotLessThanOrEqual {
    #[inline(always)]
    pub(crate) fn operation(
        (address, lhs, rhs): (Address, RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let lhs = context.vm.get_register(lhs.into());
        let rhs = context.vm.get_register(rhs.into());
        if let Some(result) = lhs.le_fast(rhs) {
            if !result {
                context.vm.frame_mut().pc = u32::from(address);
            }
            return Ok(());
        }
        let lhs = lhs.clone();
        let rhs = rhs.clone();
        if !lhs.le(&rhs, context)? {
            context.vm.frame_mut().pc = u32::from(address);
        }
        Ok(())
    }
}

impl Operation for JumpIfNotLessThanOrEqual {
    const NAME: &'static str = "JumpIfNotLessThanOrEqual";
    const INSTRUCTION: &'static str = "INST - JumpIfNotLessThanOrEqual";
    const COST: u8 = 2;
}

/// `JumpIfNotGreaterThan` implements the Opcode Operation for `Opcode::JumpIfNotGreaterThan`
///
/// Operation:
///  - Fused `>` comparison + conditional jump. Jumps if `!(lhs > rhs)`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpIfNotGreaterThan;

impl JumpIfNotGreaterThan {
    #[inline(always)]
    pub(crate) fn operation(
        (address, lhs, rhs): (Address, RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let lhs = context.vm.get_register(lhs.into());
        let rhs = context.vm.get_register(rhs.into());
        if let Some(result) = lhs.gt_fast(rhs) {
            if !result {
                context.vm.frame_mut().pc = u32::from(address);
            }
            return Ok(());
        }
        let lhs = lhs.clone();
        let rhs = rhs.clone();
        if !lhs.gt(&rhs, context)? {
            context.vm.frame_mut().pc = u32::from(address);
        }
        Ok(())
    }
}

impl Operation for JumpIfNotGreaterThan {
    const NAME: &'static str = "JumpIfNotGreaterThan";
    const INSTRUCTION: &'static str = "INST - JumpIfNotGreaterThan";
    const COST: u8 = 2;
}

/// `JumpIfNotGreaterThanOrEqual` implements the Opcode Operation for `Opcode::JumpIfNotGreaterThanOrEqual`
///
/// Operation:
///  - Fused `>=` comparison + conditional jump. Jumps if `!(lhs >= rhs)`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpIfNotGreaterThanOrEqual;

impl JumpIfNotGreaterThanOrEqual {
    #[inline(always)]
    pub(crate) fn operation(
        (address, lhs, rhs): (Address, RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let lhs = context.vm.get_register(lhs.into());
        let rhs = context.vm.get_register(rhs.into());
        if let Some(result) = lhs.ge_fast(rhs) {
            if !result {
                context.vm.frame_mut().pc = u32::from(address);
            }
            return Ok(());
        }
        let lhs = lhs.clone();
        let rhs = rhs.clone();
        if !lhs.ge(&rhs, context)? {
            context.vm.frame_mut().pc = u32::from(address);
        }
        Ok(())
    }
}

impl Operation for JumpIfNotGreaterThanOrEqual {
    const NAME: &'static str = "JumpIfNotGreaterThanOrEqual";
    const INSTRUCTION: &'static str = "INST - JumpIfNotGreaterThanOrEqual";
    const COST: u8 = 2;
}

/// `JumpIfNotEqual` implements the Opcode Operation for `Opcode::JumpIfNotEqual`
///
/// Operation:
///  - Conditional jump to address.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpIfNotEqual;

impl JumpIfNotEqual {
    #[inline(always)]
    pub(crate) fn operation(
        (address, lhs, rhs): (Address, RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) {
        let lhs = context.vm.get_register(lhs.into());
        let rhs = context.vm.get_register(rhs.into());
        if lhs != rhs {
            context.vm.frame_mut().pc = u32::from(address);
        }
    }
}

impl Operation for JumpIfNotEqual {
    const NAME: &'static str = "JumpIfNotEqual";
    const INSTRUCTION: &'static str = "INST - JumpIfNotEqual";
    const COST: u8 = 1;
}

/// `JumpTable` implements the Opcode Operation for `Opcode::JumpTable`
///
/// Operation:
///  - Conditional jump to address.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpTable;

impl JumpTable {
    #[inline(always)]
    pub(crate) fn operation((index, addresses): (u32, ThinVec<Address>), context: &mut Context) {
        let value = context.vm.get_register(index as usize);
        let Some(offset) = value.as_i32().map(|i| i as usize) else {
            return;
        };

        let Some(pc) = addresses.get(offset).copied() else {
            return;
        };

        context.vm.frame_mut().pc = u32::from(pc);
    }
}

impl Operation for JumpTable {
    const NAME: &'static str = "JumpTable";
    const INSTRUCTION: &'static str = "INST - JumpTable";
    const COST: u8 = 5;
}

/// Branch directly on the comparison instead of first writing a
/// temporary boolean. Conversion can invoke JS. Hold owned values across
/// that call and do not update the jump target if it throws.
macro_rules! equality_branch {
    ($op:ident, $strict:expr, $expected:expr) => {
        #[derive(Debug, Clone, Copy)]
        pub(crate) struct $op;
        impl $op {
            #[inline(always)]
            pub(crate) fn operation(
                (address, lhs, rhs): (Address, RegisterOperand, RegisterOperand),
                context: &mut Context,
            ) -> JsResult<()> {
                let a = context.vm.get_register(lhs.into());
                let b = context.vm.get_register(rhs.into());
                let equal = if $strict {
                    a.strict_equals(b)
                } else if let Some(result) = a.equal_without_conversion(b) {
                    result
                } else {
                    let (x, y) = (a.clone(), b.clone());
                    x.equals(&y, context)?
                };
                if equal == $expected {
                    context.vm.frame_mut().pc = u32::from(address);
                }
                Ok(())
            }
        }
        impl Operation for $op {
            const NAME: &'static str = stringify!($op);
            const INSTRUCTION: &'static str = concat!("INST - ", stringify!($op));
            const COST: u8 = 3;
        }
    };
}
equality_branch!(JumpIfStrictDifferent, true, false);
equality_branch!(JumpIfLooseEqual, false, true);
equality_branch!(JumpIfLooseDifferent, false, false);

// The loose test also recognizes undefined and the legacy HTMLDDA object.
// Neither abstract equality with null nor strict equality can call user code.
macro_rules! null_branch {
    ($op:ident,$strict:expr,$expected:expr) => {
        #[derive(Debug, Clone, Copy)]
        pub(crate) struct $op;
        impl $op {
            #[inline(always)]
            pub(crate) fn operation(
                (address, value): (Address, RegisterOperand),
                context: &mut Context,
            ) {
                let input = context.vm.get_register(value.into());
                let equal = if $strict {
                    input.is_null()
                } else {
                    input.equal_without_conversion(&crate::JsValue::null()) == Some(true)
                };
                if equal == $expected {
                    context.vm.frame_mut().pc = address.as_u32();
                }
            }
        }
        impl Operation for $op {
            const NAME: &'static str = stringify!($op);
            const INSTRUCTION: &'static str = concat!("INST - ", stringify!($op));
            const COST: u8 = 2;
        }
    };
}
null_branch!(JumpIfNull, true, true);
null_branch!(JumpIfNotNull, true, false);
null_branch!(JumpIfLooseNull, false, true);
null_branch!(JumpIfNotLooseNull, false, false);

// A positive branch must use the original comparison. Flipping the
// operator would change the outcome for NaN and the order of conversions.
macro_rules! ordered_branch {
    ($op:ident,$fast:ident,$compare:ident) => {
        #[derive(Debug, Clone, Copy)]
        pub(crate) struct $op;
        impl $op {
            #[inline(always)]
            pub(crate) fn operation(
                (address, lhs, rhs): (Address, RegisterOperand, RegisterOperand),
                context: &mut Context,
            ) -> JsResult<()> {
                let a = context.vm.get_register(lhs.into());
                let b = context.vm.get_register(rhs.into());
                let yes = if let Some(v) = a.$fast(b) {
                    v
                } else {
                    let (x, y) = (a.clone(), b.clone());
                    x.$compare(&y, context)?
                };
                if yes {
                    context.vm.frame_mut().pc = address.as_u32();
                }
                Ok(())
            }
        }
        impl Operation for $op {
            const NAME: &'static str = stringify!($op);
            const INSTRUCTION: &'static str = concat!("INST - ", stringify!($op));
            const COST: u8 = 2;
        }
    };
}
ordered_branch!(JumpIfLessThan, lt_fast, lt);
ordered_branch!(JumpIfLessThanOrEqual, le_fast, le);
ordered_branch!(JumpIfGreaterThan, gt_fast, gt);
ordered_branch!(JumpIfGreaterThanOrEqual, ge_fast, ge);

/// Use the same relation as the original expression. In particular, an
/// object can throw as it is converted and NaN is unordered.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpIfInteger;
impl JumpIfInteger {
    #[inline(always)]
    pub(crate) fn operation(
        (address, value, comparison, literal, expected): (Address, RegisterOperand, u8, i8, u8),
        context: &mut Context,
    ) -> JsResult<()> {
        use crate::vm::opcode::Opcode;
        let relation = Opcode::decode(comparison);
        let left = context.vm.get_register(value.into());
        let rhs = i32::from(literal);
        let yes = if let Some(a) = left.as_i32() {
            match relation {
                Opcode::StrictEq | Opcode::Eq => a == rhs,
                Opcode::LessThan => a < rhs,
                Opcode::LessThanOrEq => a <= rhs,
                Opcode::GreaterThan => a > rhs,
                Opcode::GreaterThanOrEq => a >= rhs,
                _ => unreachable!("invalid literal comparison"),
            }
        } else {
            let right = crate::JsValue::from(rhs);
            match relation {
                Opcode::StrictEq => left.strict_equals(&right),
                Opcode::Eq => left.clone().equals(&right, context)?,
                Opcode::LessThan => left.clone().lt(&right, context)?,
                Opcode::LessThanOrEq => left.clone().le(&right, context)?,
                Opcode::GreaterThan => left.clone().gt(&right, context)?,
                Opcode::GreaterThanOrEq => left.clone().ge(&right, context)?,
                _ => unreachable!("invalid literal comparison"),
            }
        };
        if yes == (expected != 0) {
            context.vm.frame_mut().pc = address.as_u32();
        }
        Ok(())
    }
}
impl Operation for JumpIfInteger {
    const NAME: &'static str = "JumpIfInteger";
    const INSTRUCTION: &'static str = "INST - JumpIfInteger";
    const COST: u8 = 3;
}

/// Branch on the numerical result of an AND with a constant mask.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpIfMask;

impl JumpIfMask {
    #[inline(always)]
    pub(crate) fn operation(
        (address, value, mask, nonzero): (Address, RegisterOperand, i32, u8),
        context: &mut Context,
    ) -> JsResult<()> {
        let left = context.vm.get_register(value.into());
        let set = if let Some(n) = left.as_i32() {
            n & mask != 0
        } else {
            left.clone()
                .bitand(&crate::JsValue::from(mask), context)?
                .to_boolean()
        };
        if set == (nonzero != 0) {
            context.vm.frame_mut().pc = address.as_u32();
        }
        Ok(())
    }
}
impl Operation for JumpIfMask {
    const NAME: &'static str = "JumpIfMask";
    const INSTRUCTION: &'static str = "INST - JumpIfMask";
    const COST: u8 = 5;
}
