use crate::{
    Context, JsString,
    builtins::OrdinaryObject,
    object::shape::shared_shape::template::ObjectTemplate,
    property::{Attribute, PropertyKey},
    vm::{
        Constant,
        opcode::{IndexOperand, Operation, RegisterOperand},
    },
};

/// `StoreEmptyObject` implements the Opcode Operation for `Opcode::StoreEmptyObject`
///
/// Operation:
///  - Store empty object `{}` in dst.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StoreEmptyObject;

impl StoreEmptyObject {
    #[inline(always)]
    pub(crate) fn operation(dst: RegisterOperand, context: &mut Context) {
        let o = context
            .intrinsics()
            .templates()
            .ordinary_object()
            .create(OrdinaryObject, Vec::default());
        context.vm.set_register(dst.into(), o.into());
    }
}

impl Operation for StoreEmptyObject {
    const NAME: &'static str = "StoreEmptyObject";
    const INSTRUCTION: &'static str = "INST - StoreEmptyObject";
    const COST: u8 = 1;
}

/// Literal data and register references are encoded inside the layout.
/// A borrowed local is always in the effect-free tail of the initializer.
/// All earlier observable expressions use separate consuming registers.
#[derive(Clone, Debug, boa_gc::Trace, boa_gc::Finalize)]
pub(crate) enum RecordValue {
    Temporary(u32),
    Local(u32),
    String(u32),
    Integer(i32),
    Bool(bool),
    Null,
    Undefined,
}

/// Only the property layout is shared. Each invocation receives its own
/// storage and never borrows values from a prior object or realm.
#[derive(Clone, Debug, boa_gc::Trace, boa_gc::Finalize)]
pub(crate) struct RecordLayout {
    pub(crate) fields: Vec<(JsString, RecordValue)>,
    template: boa_gc::GcRefCell<Option<ObjectTemplate>>,
}

impl RecordLayout {
    pub(crate) fn new(fields: Vec<(JsString, RecordValue)>) -> Self {
        Self {
            fields,
            template: boa_gc::GcRefCell::new(None),
        }
    }
    fn template(&self, ctx: &Context) -> ObjectTemplate {
        let prototype = ctx.intrinsics().constructors().object().prototype();
        if let Some(template) = self.template.borrow().as_ref()
            && template.has_prototype(&prototype)
        {
            return template.clone();
        }
        let mut template = ctx.intrinsics().templates().ordinary_object().clone();
        for (name, _) in &self.fields {
            template.property(PropertyKey::String(name.clone()), Attribute::all());
        }
        *self.template.borrow_mut() = Some(template.clone());
        template
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StoreRecord;

impl StoreRecord {
    pub(crate) fn operation((dst, index): (RegisterOperand, IndexOperand), context: &mut Context) {
        let code = context.vm.frame().code_block.clone();
        let Constant::Record(layout) = &code.constants[usize::from(index)] else {
            unreachable!("record layout must be present")
        };
        let template = layout.template(context);
        let values = layout
            .fields
            .iter()
            .map(|(_, source)| match *source {
                RecordValue::Temporary(reg) => context.vm.take_register(reg as usize),
                RecordValue::Local(reg) => context.vm.get_register(reg as usize).clone(),
                RecordValue::Null => crate::JsValue::null(),
                RecordValue::Undefined => crate::JsValue::undefined(),
                RecordValue::Integer(n) => n.into(),
                RecordValue::Bool(b) => b.into(),
                RecordValue::String(index) => {
                    let Constant::String(ref s) = code.constants[index as usize] else {
                        unreachable!("record literal constant")
                    };
                    s.clone().into()
                }
            })
            .collect();
        let object = template.create(OrdinaryObject, values);
        context.vm.set_register(dst.into(), object.into());
    }
}

impl Operation for StoreRecord {
    const NAME: &'static str = "StoreRecord";
    const INSTRUCTION: &'static str = "INST - StoreRecord";
    const COST: u8 = 8;
}
