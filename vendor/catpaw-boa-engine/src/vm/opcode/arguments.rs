use super::{Operation, RegisterOperand};
use crate::{
    Context,
    builtins::function::arguments::{MappedArguments, UnmappedArguments},
};

/// `CreateMappedArgumentsObject` implements the Opcode Operation for `Opcode::CreateMappedArgumentsObject`
///
/// Operation:
///  - Create a mapped arguments object and store it in a register.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CreateMappedArgumentsObject;

impl CreateMappedArgumentsObject {
    #[inline(always)]
    pub(super) fn operation(value: RegisterOperand, context: &mut Context) {
        let frame = context.vm.frame();
        let function_object = context
            .vm
            .stack
            .get_function(context.vm.frame())
            .expect("there should be a function object");
        let code = frame.code_block().clone();
        let args = context.vm.stack.get_arguments(context.vm.frame());
        let env = {
            let frame = context.vm.frame();
            frame
                .environments
                .current_declarative_ref(frame.realm.environment())
                .expect("must be declarative")
                .clone()
        };
        let arguments = MappedArguments::new(
            &function_object,
            &code.mapped_arguments_binding_indices,
            args,
            &env,
            &frame.realm,
        );
        context.vm.set_register(value.into(), arguments.into());
    }
}

impl Operation for CreateMappedArgumentsObject {
    const NAME: &'static str = "CreateMappedArgumentsObject";
    const INSTRUCTION: &'static str = "INST - CreateMappedArgumentsObject";
    const COST: u8 = 8;
}

/// `CreateUnmappedArgumentsObject` implements the Opcode Operation for `Opcode::CreateUnmappedArgumentsObject`
///
/// Operation:
///  - Create an unmapped arguments object and store it in a register.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CreateUnmappedArgumentsObject;

impl CreateUnmappedArgumentsObject {
    #[inline(always)]
    pub(super) fn operation(dst: RegisterOperand, context: &mut Context) {
        let args = context.vm.stack.get_arguments(context.vm.frame());
        let arguments = UnmappedArguments::new(args, &context.vm.frame().realm);
        context.vm.set_register(dst.into(), arguments.into());
    }
}

impl Operation for CreateUnmappedArgumentsObject {
    const NAME: &'static str = "CreateUnmappedArgumentsObject";
    const INSTRUCTION: &'static str = "INST - CreateUnmappedArgumentsObject";
    const COST: u8 = 4;
}

/// Deferred arguments keep their original positional values, even if
/// the body assigns new values to the formal parameters before access.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CopyArgument;
impl CopyArgument {
    #[inline(always)]
    pub(crate) fn operation(
        (index, dst): (super::IndexOperand, RegisterOperand),
        context: &mut Context,
    ) {
        let frame = context.vm.frame();
        let value = context
            .vm
            .stack
            .get_argument(frame, usize::from(index))
            .cloned()
            .unwrap_or_default();
        context.vm.set_register(dst.into(), value);
    }
}
impl Operation for CopyArgument {
    const NAME: &'static str = "CopyArgument";
    const INSTRUCTION: &'static str = "INST - CopyArgument";
    const COST: u8 = 2;
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ArgumentsLength;
impl ArgumentsLength {
    #[inline(always)]
    pub(crate) fn operation(
        (dst, object, index): (RegisterOperand, RegisterOperand, super::IndexOperand),
        context: &mut Context,
    ) -> crate::JsResult<()> {
        if context.vm.get_register(object.into()).is_undefined() {
            let count = context.vm.frame().argument_count;
            context.vm.set_register(dst.into(), count.into());
            Ok(())
        } else {
            super::GetLengthProperty::operation((dst, object, index), context)
        }
    }
}
impl Operation for ArgumentsLength {
    const NAME: &'static str = "ArgumentsLength";
    const INSTRUCTION: &'static str = "INST - ArgumentsLength";
    const COST: u8 = 4;
}

/// The first ordinary read may occur inside a nested lexical environment.
/// Resolve the function rather than using the current block for aliases.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RealizeMappedArguments;
impl RealizeMappedArguments {
    #[inline(always)]
    pub(crate) fn operation(dst: RegisterOperand, context: &mut Context) {
        let frame = context.vm.frame();
        let function = context
            .vm
            .stack
            .get_function(frame)
            .expect("arguments function");
        let (env, _) = frame
            .environments
            .outer_function_environment(false)
            .expect("non-local parameter environment");
        let obj = MappedArguments::new(
            &function,
            &frame.code_block().mapped_arguments_binding_indices,
            context.vm.stack.get_arguments(frame),
            &env,
            &frame.realm,
        );
        context.vm.set_register(dst.into(), obj.into());
    }
}
impl Operation for RealizeMappedArguments {
    const NAME: &'static str = "RealizeMappedArguments";
    const INSTRUCTION: &'static str = "INST - RealizeMappedArguments";
    const COST: u8 = 8;
}
