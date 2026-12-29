use crate::{
    Context, JsBigInt, JsResult,
    value::{JsValue, Numeric},
    vm::opcode::{Operation, RegisterOperand},
};

/// `Dec` implements the Opcode Operation for `Opcode::Dec`
///
/// Operation:
///  - Unary `--` operator.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Dec;

impl Dec {
    #[inline(always)]
    pub(crate) fn operation(
        (dst, src): (RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let source = context.vm.get_register(src.into());
        if let Some(number) = source.as_i32()
            && number > i32::MIN
        {
            // The old numeric value is already in place. Writing only the
            // result is valid even when both operands name the same register.
            context
                .vm
                .set_register(dst.into(), JsValue::from(number - 1));
            return Ok(());
        }
        let value = source.clone();
        let (numeric, value) = match value.to_numeric(context)? {
            Numeric::Number(number) => (JsValue::from(number), JsValue::from(number - 1f64)),
            Numeric::BigInt(bigint) => (
                JsValue::from(bigint.clone()),
                JsValue::from(JsBigInt::sub(&bigint, &JsBigInt::one())),
            ),
        };
        context.vm.set_register(src.into(), numeric);
        context.vm.set_register(dst.into(), value);
        Ok(())
    }
}

impl Operation for Dec {
    const NAME: &'static str = "Dec";
    const INSTRUCTION: &'static str = "INST - Dec";
    const COST: u8 = 3;
}
