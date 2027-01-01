use crate::{
    Context, JsString,
    builtins::OrdinaryObject,
    object::{ObjectStorage, shape::shared_shape::template::ObjectTemplate},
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
            .create(OrdinaryObject, ObjectStorage::new());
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

impl RecordValue {
    #[inline(always)]
    fn read(
        &self,
        stack: &mut [crate::JsValue],
        rp: usize,
        constants: &[Constant],
    ) -> crate::JsValue {
        match *self {
            RecordValue::Temporary(reg) => std::mem::take(&mut stack[rp + reg as usize]),
            RecordValue::Local(reg) => stack[rp + reg as usize].clone(),
            RecordValue::Null => crate::JsValue::null(),
            RecordValue::Undefined => crate::JsValue::undefined(),
            RecordValue::Integer(n) => n.into(),
            RecordValue::Bool(b) => b.into(),
            RecordValue::String(index) => {
                let Constant::String(ref s) = constants[index as usize] else {
                    unreachable!("record literal constant")
                };
                s.clone().into()
            }
        }
    }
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

    #[cfg(not(any(feature = "trace", feature = "fuzz")))]
    pub(crate) fn cached_template(&self, prototype: &crate::JsObject) -> Option<ObjectTemplate> {
        self.template
            .borrow()
            .as_ref()
            .filter(|t| t.has_prototype(prototype))
            .cloned()
    }

    /// Creates a record object directly using an already-populated cached template
    /// matching `prototype`. Returns `None` on first use or realm mismatch.
    #[inline]
    pub(crate) fn create_cached(
        &self,
        prototype: &crate::JsObject,
        stack: &mut [crate::JsValue],
        rp: usize,
        constants: &[Constant],
    ) -> Option<crate::JsObject> {
        let borrowed = self.template.borrow();
        let template = borrowed.as_ref()?;
        if !template.has_prototype(prototype) {
            return None;
        }
        let mut read = |(_, source): &(JsString, RecordValue)| source.read(stack, rp, constants);
        // Initialize a full inline buffer in property order. Each temporary
        // is moved exactly once, after the prototype guard succeeds.
        let values = if let [a, b, c, d] = self.fields.as_slice() {
            ObjectStorage::from([read(a), read(b), read(c), read(d)])
        } else {
            let mut values = ObjectStorage::with_capacity(self.fields.len());
            for field in &self.fields {
                values.push(read(field));
            }
            values
        };
        Some(template.create(OrdinaryObject, values))
    }

    fn populate_template(&self, ctx: &Context) {
        let mut template = ctx.intrinsics().templates().ordinary_object().clone();
        for (name, _) in &self.fields {
            template.property(PropertyKey::String(name.clone()), Attribute::all());
        }
        *self.template.borrow_mut() = Some(template);
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StoreRecord;

impl StoreRecord {
    pub(crate) fn operation((dst, index): (RegisterOperand, IndexOperand), context: &mut Context) {
        let rp = context.vm.frame().rp as usize;
        let object = {
            let vm: &mut crate::vm::Vm = &mut context.vm;
            let frame = vm.frames.last().expect("running frame");
            let prototype = frame
                .realm
                .intrinsics()
                .constructors()
                .object()
                .prototype_ref();
            let code = &frame.code_block;
            let Constant::Record(layout) = &code.constants[usize::from(index)] else {
                unreachable!("record layout must be present")
            };
            layout.create_cached(prototype, &mut vm.stack.stack, rp, &code.constants)
        };
        let object = match object {
            Some(obj) => obj,
            None => {
                let code = context.vm.frame().code_block.clone();
                let Constant::Record(layout) = &code.constants[usize::from(index)] else {
                    unreachable!("record layout must be present")
                };
                layout.populate_template(context);
                let vm: &mut crate::vm::Vm = &mut context.vm;
                let frame = vm.frames.last().expect("running frame");
                let prototype = frame
                    .realm
                    .intrinsics()
                    .constructors()
                    .object()
                    .prototype_ref();
                layout
                    .create_cached(prototype, &mut vm.stack.stack, rp, &code.constants)
                    .expect("freshly populated record template must match")
            }
        };
        context.vm.set_register(dst.into(), object.into());
    }
}

impl Operation for StoreRecord {
    const NAME: &'static str = "StoreRecord";
    const INSTRUCTION: &'static str = "INST - StoreRecord";
    const COST: u8 = 8;
}
