use super::{IndexOperand, RegisterOperand};
use crate::{JsString, JsValue, vm::Constant};
use boa_gc::{Finalize, Trace};
use std::collections::HashMap;

/// An immutable dispatch map for switch statements with effect-free
/// literal conditions. All targets point to normal case body bytecode.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct LiteralCases {
    pub(crate) fallback: u32,
    pub(crate) start: i32,
    pub(crate) integers: Vec<u32>,
    pub(crate) strings: HashMap<JsString, u32>,
}

impl LiteralCases {
    pub(crate) fn new(start: i32, width: usize) -> Self {
        Self {
            fallback: u32::MAX,
            start,
            integers: vec![u32::MAX; width],
            strings: HashMap::new(),
        }
    }
    #[inline]
    pub(crate) fn target(&self, value: &JsValue) -> u32 {
        if let Some(number) = value.as_number() {
            let index = number as i32;
            // Strict equality accepts negative zero. It must still reject
            // non-integral, out-of-range and non-finite discriminants.
            if f64::from(index) == number
                && let Some(&pc) = self.integers.get(index.wrapping_sub(self.start) as usize)
                && pc != u32::MAX
            {
                return pc;
            }
        } else if !self.strings.is_empty()
            && let Some(key) = value.as_string()
            && let Some(&pc) = self.strings.get(&key)
        {
            return pc;
        }
        self.fallback
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SwitchLiteral;

impl SwitchLiteral {
    #[inline(always)]
    pub(super) fn operation(
        (value, index): (RegisterOperand, IndexOperand),
        context: &mut Context,
    ) {
        let Constant::Cases(table) = &context.vm.frame().code_block().constants[usize::from(index)]
        else {
            unreachable!("switch table missing")
        };
        let target = table.target(context.vm.get_register(value.into()));
        context.vm.frame_mut().pc = target;
    }
}

impl Operation for SwitchLiteral {
    const NAME: &'static str = "SwitchLiteral";
    const INSTRUCTION: &'static str = "INST - SwitchLiteral";
    const COST: u8 = 5;
}
use crate::{
    Context,
    vm::opcode::{Address, Operation},
};

/// `Case` implements the Opcode Operation for `Opcode::Case`
///
/// Operation:
///  - Pop the two values of the stack, strict equal compares the two values,
///    if true jumps to address, otherwise push the second pop'ed value.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Case;

impl Case {
    #[inline(always)]
    pub(super) fn operation(
        (address, value, condition): (Address, RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) {
        let value = context.vm.get_register(value.into());
        let condition = context.vm.get_register(condition.into());
        if value.strict_equals(condition) {
            context.vm.frame_mut().pc = u32::from(address);
        }
    }
}

impl Operation for Case {
    const NAME: &'static str = "Case";
    const INSTRUCTION: &'static str = "INST - Case";
    const COST: u8 = 2;
}
