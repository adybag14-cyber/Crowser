use crate::{
    Context, JsResult, JsValue,
    vm::opcode::{Operation, RegisterOperand},
};

macro_rules! implement_bin_ops {
    ($name:ident, $op:ident, $doc_string:literal $(, $fast_fn: ident)?) => {
        #[doc= concat!("`", stringify!($name), "` implements the `OpCode` Operation for `Opcode::", stringify!($name), "`\n")]
        #[doc= "\n"]
        #[doc="Operation:\n"]
        #[doc= concat!(" - ", $doc_string)]
        #[derive(Debug, Clone, Copy)]
        pub(crate) struct $name;

        impl $name {
            #[inline]
            pub(crate) fn operation(
                (dst, lhs, rhs): (RegisterOperand, RegisterOperand, RegisterOperand),
                context: &mut Context,
            ) -> JsResult<()> {
                let lhs = context.vm.get_register(lhs.into());
                let rhs = context.vm.get_register(rhs.into());

                $(
                // Fast path: try numeric operation without cloning.
                if let Some(value) = JsValue::$fast_fn(lhs, rhs) {
                    context.vm.set_register(dst.into(), value.into());
                    return Ok(());
                }
                )?

                // Slow path: clone and use full method with type coercion.
                let lhs = lhs.clone();
                let rhs = rhs.clone();
                let value = lhs.$op(&rhs, context)?;
                context.vm.set_register(dst.into(), value.into());
                Ok(())
            }
        }

        impl Operation for $name {
            const NAME: &'static str = stringify!($name);
            const INSTRUCTION: &'static str = stringify!("INST - " + $name);
            const COST: u8 = 2;
        }
    };
}

implement_bin_ops!(Add, add, "Binary `+` operator.", add_fast);
implement_bin_ops!(Sub, sub, "Binary `-` operator.", sub_fast);
implement_bin_ops!(Mul, mul, "Binary `*` operator.", mul_fast);
implement_bin_ops!(Div, div, "Binary `/` operator.", div_fast);
implement_bin_ops!(Pow, pow, "Binary `**` operator.", pow_fast);
implement_bin_ops!(Mod, rem, "Binary `%` operator.", rem_fast);
implement_bin_ops!(BitAnd, bitand, "Binary `&` operator.", bitand_fast);
implement_bin_ops!(BitOr, bitor, "Binary `|` operator.", bitor_fast);
implement_bin_ops!(BitXor, bitxor, "Binary `^` operator.", bitxor_fast);
implement_bin_ops!(ShiftLeft, shl, "Binary `<<` operator.", shl_fast);
implement_bin_ops!(ShiftRight, shr, "Binary `>>` operator.", shr_fast);
implement_bin_ops!(
    UnsignedShiftRight,
    ushr,
    "Binary `>>>` operator.",
    ushr_fast
);
implement_bin_ops!(Eq, equals, "Binary `==` operator.", equals_fast);
implement_bin_ops!(NotEq, not_equals, "Binary `!=` operator.", not_equals_fast);
implement_bin_ops!(GreaterThan, gt, "Binary `>` operator.", gt_fast);
implement_bin_ops!(GreaterThanOrEq, ge, "Binary `>=` operator.", ge_fast);
implement_bin_ops!(LessThan, lt, "Binary `<` operator.", lt_fast);
implement_bin_ops!(LessThanOrEq, le, "Binary `<=` operator.", le_fast);
implement_bin_ops!(InstanceOf, instance_of, "Binary `instanceof` operator.");

/// The literal is a Number. Use integer operations only on an integer
/// left operand. The generic methods retain ToNumeric, throwing getters
/// and the TypeError for mixed BigInt and Number.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BitwiseLiteral;

impl BitwiseLiteral {
    #[inline(always)]
    pub(crate) fn integer(n: i32, op: crate::vm::opcode::Opcode, literal: i32) -> JsValue {
        use crate::vm::opcode::Opcode;
        match op {
            Opcode::BitAnd => (n & literal).into(),
            Opcode::BitOr => (n | literal).into(),
            Opcode::BitXor => (n ^ literal).into(),
            Opcode::ShiftLeft => n.wrapping_shl(literal as u32).into(),
            Opcode::ShiftRight => n.wrapping_shr(literal as u32).into(),
            Opcode::UnsignedShiftRight => (n as u32).wrapping_shr(literal as u32).into(),
            _ => unreachable!("invalid bitwise operator"),
        }
    }

    #[inline(always)]
    pub(crate) fn operation(
        (dst, lhs, operator, literal): (RegisterOperand, RegisterOperand, u8, i32),
        context: &mut Context,
    ) -> JsResult<()> {
        use crate::vm::opcode::Opcode;
        let value = context.vm.get_register(lhs.into());
        let op = Opcode::decode(operator);
        let result: JsValue = if let Some(n) = value.as_i32() {
            Self::integer(n, op, literal)
        } else {
            let left = value.clone();
            let right = JsValue::from(literal);
            match op {
                Opcode::BitAnd => left.bitand(&right, context)?,
                Opcode::BitOr => left.bitor(&right, context)?,
                Opcode::BitXor => left.bitxor(&right, context)?,
                Opcode::ShiftLeft => left.shl(&right, context)?,
                Opcode::ShiftRight => left.shr(&right, context)?,
                Opcode::UnsignedShiftRight => left.ushr(&right, context)?,
                _ => unreachable!("invalid bitwise operator"),
            }
        };
        context.vm.set_register(dst.into(), result);
        Ok(())
    }
}
impl Operation for BitwiseLiteral {
    const NAME: &'static str = "BitwiseLiteral";
    const INSTRUCTION: &'static str = "INST - BitwiseLiteral";
    const COST: u8 = 3;
}
