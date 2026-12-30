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
        let arguments = frame.arguments_range();
        let reg = frame.rp as usize;
        let constructor = frame.construct();
        Self::transfer(
            &mut context.vm.stack.stack,
            reg,
            arguments,
            constructor,
            usize::from(index),
            usize::from(first),
            count,
        );
    }

    #[inline(always)]
    pub(crate) fn transfer(
        stack: &mut [crate::JsValue],
        reg: usize,
        args: std::ops::Range<usize>,
        constructor: bool,
        index: usize,
        first: usize,
        count: u8,
    ) {
        let start = (args.start + index).min(args.end);
        let end = (start + usize::from(count)).min(args.end);
        let (prefix, registers) = stack.split_at_mut(reg);
        let src = &mut prefix[start..end];
        let dst = &mut registers[first..][..usize::from(count)];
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

/// Encoded parameter initializers never read another binding, call
/// script, or create a mutable object. An explicit undefined takes the
/// initializer just like a missing argument. Other values pass through.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GetArgumentDefaults;
impl GetArgumentDefaults {
    /// Encode up to ten consecutive parameters in one u32. Zero
    /// means the parameter has no initializer.
    pub(crate) fn literal(expr: Option<&boa_ast::Expression>) -> Option<u32> {
        use boa_ast::{Expression, expression::literal::LiteralKind};
        let Some(expr) = expr else { return Some(0) };
        if cfg!(any(feature = "trace", feature = "fuzz")) {
            return None;
        }
        let Expression::Literal(value) = expr.flatten() else {
            return None;
        };
        match value.kind() {
            LiteralKind::Null => Some(1),
            LiteralKind::Bool(false) => Some(2),
            LiteralKind::Bool(true) => Some(3),
            LiteralKind::Int(0) => Some(4),
            LiteralKind::Int(1) => Some(5),
            _ => None,
        }
    }

    #[inline(always)]
    pub(crate) fn operation(
        (index, first, count, defaults): (IndexOperand, RegisterOperand, u8, u32),
        context: &mut Context,
    ) {
        GetArgumentRange::operation((index, first, count), context);
        let offset = context.vm.frame().rp as usize + usize::from(first);
        let dst = &mut context.vm.stack.stack[offset..][..usize::from(count)];
        Self::apply(dst, defaults);
    }

    #[inline(always)]
    pub(crate) fn apply(dst: &mut [crate::JsValue], mut defaults: u32) {
        for value in dst {
            if value.is_undefined() {
                *value = match defaults & 7 {
                    1 => crate::JsValue::null(),
                    2 => false.into(),
                    3 => true.into(),
                    4 => 0.into(),
                    5 => 1.into(),
                    _ => crate::JsValue::undefined(),
                };
            }
            defaults >>= 3;
        }
    }
}
impl Operation for GetArgumentDefaults {
    const NAME: &'static str = "GetArgumentDefaults";
    const INSTRUCTION: &'static str = "INST - GetArgumentDefaults";
    const COST: u8 = 40;
}
