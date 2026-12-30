use crate::{
    Context,
    vm::opcode::{IndexOperand, Operation, RegisterOperand},
};

/// `GetArgument` implements the Opcode Operation for `Opcode::GetArgument`
///
/// Operation:
///  - Get i-th argument of the current frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GetArgument;

impl GetArgument {
    #[inline(always)]
    pub(crate) fn operation((index, dst): (IndexOperand, RegisterOperand), context: &mut Context) {
        // The formal-parameter prologue reads each positional argument
        // once, in order. An arguments object has already taken its own
        // copy and rest consumes only the suffix after these parameters.
        // Preserve the original vector for constructor forwarding.
        let frame = context.vm.frame();
        let index = usize::from(index);
        let value = if frame.construct() {
            context
                .vm
                .stack
                .get_argument(frame, index)
                .cloned()
                .unwrap_or_default()
        } else if index < frame.argument_count as usize {
            let slot = frame.arguments_range().start + index;
            std::mem::take(&mut context.vm.stack.stack[slot])
        } else {
            crate::JsValue::undefined()
        };
        context.vm.set_register(dst.into(), value);
    }
}

impl Operation for GetArgument {
    const NAME: &'static str = "GetArgument";
    const INSTRUCTION: &'static str = "INST - GetArgument";
    const COST: u8 = 2;
}

// Adjacent plain parameters have no initializer or destructuring step
// between them. Use the same argument rules for missing values and new.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GetArgumentPair;
impl GetArgumentPair {
    #[inline(always)]
    pub(crate) fn operation(
        (index, first, second): (IndexOperand, RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) {
        GetArgument::operation((index, first), context);
        GetArgument::operation(((u32::from(index) + 1).into(), second), context);
    }
}
impl Operation for GetArgumentPair {
    const NAME: &'static str = "GetArgumentPair";
    const INSTRUCTION: &'static str = "INST - GetArgumentPair";
    const COST: u8 = 4;
}

/// Initialize adjacent simple formals in one dispatch without moving
/// the original argument values for a constructor or forwarding call.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GetArgumentRange;
impl GetArgumentRange {
    #[inline(always)]
    pub(crate) fn operation(
        (index, first, count): (IndexOperand, RegisterOperand, u8),
        context: &mut Context,
    ) {
        let frame = context.vm.frame();
        let args = frame.arguments_range();
        let start = (args.start + usize::from(index)).min(args.end);
        let end = (start + usize::from(count)).min(args.end);
        let reg = frame.rp as usize;
        let constructor = frame.construct();
        let (prefix, registers) = context.vm.stack.stack.split_at_mut(reg);
        let src = &mut prefix[start..end];
        let dst = &mut registers[usize::from(first)..][..usize::from(count)];
        let (present, absent) = dst.split_at_mut(src.len());
        if constructor {
            present.clone_from_slice(src);
        } else {
            for (value, slot) in src.iter_mut().zip(present.iter_mut()) {
                *slot = std::mem::take(value);
            }
        }
        absent.fill(crate::JsValue::undefined());
    }
}
impl Operation for GetArgumentRange {
    const NAME: &'static str = "GetArgumentRange";
    const INSTRUCTION: &'static str = "INST - GetArgumentRange";
    const COST: u8 = 32;
}
