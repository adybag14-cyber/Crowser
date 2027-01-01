//! Fast path for constructors made entirely of field initializers.
//! The interpreter still performs prototype selection, including any
//! newTarget getter. Only an empty ordinary receiver with a checked
//! prototype chain can take this path.
use super::{CallFrame, CodeBlock, Constant, Instruction as I, InstructionIterator};
use crate::{Context, JsObject, JsValue};

const REGISTERS: usize = 48;
const MAX_FIELDS: usize = 64;

#[derive(Clone, Copy, Debug)]
enum Source {
    This,
    Arg(usize),
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    Literal(usize),
}

/// No JS references. The destination shape and prototype guards belong
/// to the first write's inline cache, which is traced in the usual way.
#[derive(Clone, Debug)]
pub(crate) struct Plan {
    names: Box<[usize]>,
    values: Box<[Source]>,
    steps: u32,
}

impl Plan {
    fn decode(code: &CodeBlock) -> Option<Box<Self>> {
        if code.register_count as usize > REGISTERS
            || code.bytecode.bytes.len() > 1536
            || code.ic.len() < 3
            || code.is_class_constructor()
            || code.is_derived_constructor()
            || code.has_binding_identifier()
            || code.has_function_scope()
            || code.is_generator()
            || code.is_async()
            || !code.handlers.is_empty()
        {
            return None;
        }
        let mut sources = [Source::Undefined; REGISTERS];
        let mut names = Vec::new();
        let mut values = Vec::new();
        let mut steps = 0;
        let mut checked = false;
        for (_, _, instruction) in InstructionIterator::new(&code.bytecode) {
            steps += 1;
            if steps > 256 {
                return None;
            }
            if checked {
                if !matches!(instruction, I::Return) || names.len() < 3 {
                    return None;
                }
                return Some(Box::new(Self {
                    names: names.into(),
                    values: values.into(),
                    steps,
                }));
            }
            let (register, source) = match instruction {
                I::This { dst } => (dst, Source::This),
                I::GetArgument { index, dst } => (dst, Source::Arg(index.into())),
                I::GetArgumentRange {
                    index,
                    first,
                    count,
                } => {
                    let start = usize::from(first);
                    for (i, slot) in sources
                        .get_mut(start..start + usize::from(count))?
                        .iter_mut()
                        .enumerate()
                    {
                        *slot = Source::Arg(usize::from(index) + i);
                    }
                    continue;
                }
                I::GetArgumentPair {
                    index,
                    first,
                    second,
                } => {
                    sources[usize::from(first)] = Source::Arg(index.into());
                    (second, Source::Arg(usize::from(index) + 1))
                }
                I::Move { dst, src } => (dst, sources[usize::from(src)]),
                I::StoreUndefined { dst } => (dst, Source::Undefined),
                I::StoreNull { dst } => (dst, Source::Null),
                I::StoreTrue { dst } => (dst, Source::Bool(true)),
                I::StoreFalse { dst } => (dst, Source::Bool(false)),
                I::StoreZero { dst } => (dst, Source::Number(0.)),
                I::StoreOne { dst } => (dst, Source::Number(1.)),
                I::StoreInt8 { dst, value } => (dst, Source::Number(f64::from(value))),
                I::StoreInt16 { dst, value } => (dst, Source::Number(f64::from(value))),
                I::StoreInt32 { dst, value } => (dst, Source::Number(f64::from(value))),
                I::StoreFloat { dst, value } => (dst, Source::Number(f64::from(value))),
                I::StoreDouble { dst, value } => (dst, Source::Number(value)),
                I::StoreLiteral { dst, index }
                    if matches!(
                        code.constants[usize::from(index)],
                        Constant::String(_) | Constant::BigInt(_)
                    ) =>
                {
                    (dst, Source::Literal(index.into()))
                }
                I::SetPropertyByName {
                    object,
                    value,
                    ic_index,
                } => {
                    if !matches!(sources[usize::from(object)], Source::This)
                        || names.len() >= MAX_FIELDS
                    {
                        return None;
                    }
                    let value = sources[usize::from(value)];
                    if matches!(value, Source::This) {
                        return None;
                    }
                    names.push(usize::from(ic_index));
                    values.push(value);
                    continue;
                }
                I::CheckReturn => {
                    checked = true;
                    continue;
                }
                _ => return None,
            };
            sources[usize::from(register)] = source;
        }
        None
    }

    fn values(&self, code: &CodeBlock, args: &[JsValue]) -> crate::object::ObjectStorage {
        self.values
            .iter()
            .map(|&value| match value {
                Source::Undefined => JsValue::undefined(),
                Source::Null => JsValue::null(),
                Source::Arg(n) => args.get(n).cloned().unwrap_or_default(),
                Source::Bool(v) => v.into(),
                Source::Number(v) => v.into(),
                Source::Literal(i) => match &code.constants[i] {
                    Constant::String(s) => s.clone().into(),
                    Constant::BigInt(v) => v.clone().into(),
                    _ => unreachable!("checked initializer constant"),
                },
                Source::This => unreachable!("recursive values are not specialized"),
            })
            .collect()
    }

    /// No prototype selection, class initialization or bytecode may be
    /// skipped until the checked constructor has installed its plan.
    pub(super) fn cached_instance(
        &self,
        code: &CodeBlock,
        prototype: &JsObject,
        args: &[JsValue],
        fuel: u32,
    ) -> Option<(JsValue, u32)> {
        if fuel < self.steps {
            return None;
        }
        let template = code.ic[self.names[0]].constructor_template(prototype)?;
        let obj = template.create(crate::builtins::OrdinaryObject, self.values(code, args));
        Some((obj.into(), fuel - self.steps))
    }

    fn instantiate(&self, code: &CodeBlock, receiver: &JsObject, args: &[JsValue]) -> bool {
        if !receiver.is_ordinary() {
            return false;
        }
        let Ok(mut target) = receiver.try_borrow_mut() else {
            return false;
        };
        if !target.extensible || !target.properties().storage.is_empty() {
            return false;
        }
        let ic = &code.ic[self.names[0]];
        let Some(shape) = ic.record_shape(target.shape(), &code.ic, &self.names) else {
            return false;
        };
        // Resolve each value for this invocation. No user code can run
        // between these assignments. A failed guard did not write anything.
        let values = self.values(code, args);
        let properties = target.properties_mut();
        properties.shape = shape;
        properties.storage = values;
        true
    }
}

impl Context {
    pub(crate) fn try_record_constructor(
        &mut self,
        code: &CodeBlock,
        object: &JsObject,
        argc: usize,
    ) -> bool {
        if cfg!(any(
            feature = "trace",
            feature = "fuzz",
            feature = "native-backtrace"
        )) || self.vm.journal.is_some()
        {
            return false;
        }
        let Some(plan) = code.initializers.get_or_init(|| Plan::decode(code)) else {
            return false;
        };
        if self.deadline.is_some() && self.deadline_countdown < plan.steps {
            return false;
        }
        let first = self.vm.stack.stack.len() - argc;
        if !plan.instantiate(code, object, &self.vm.stack.stack[first..]) {
            return false;
        }
        if self.deadline.is_some() {
            self.deadline_countdown -= plan.steps;
        }
        self.vm
            .stack
            .stack
            .truncate(first - CallFrame::FUNCTION_PROLOGUE as usize);
        self.vm.stack.push(object.clone());
        self.vm.set_return_value(JsValue::undefined());
        true
    }
}

#[cfg(all(
    test,
    not(any(feature = "trace", feature = "fuzz", feature = "native-backtrace"))
))]
mod tests {
    use super::*;
    use crate::builtins::function::OrdinaryFunction;
    use boa_parser::Source;

    #[test]
    fn constructor_layout_is_used_then_rejected_when_an_ancestor_changes() {
        let ctx = &mut Context::default();
        let run = |src: &str, cx: &mut Context| cx.eval(Source::from_bytes(src)).unwrap();
        let fun = run("function State(a,b,c,d){this.key=a;this.size=b;this.left=this.right=null;this.flag=false;this.ref=c;this.value=d} const live=new State(1,2,3,4); State",ctx).as_object().unwrap();
        let code = fun.downcast_ref::<OrdinaryFunction>().unwrap().code.clone();
        let plan = code
            .initializers
            .get()
            .and_then(|v| v.as_ref())
            .expect("regular field constructor must be recognized");
        let vacant = run("Object.create(State.prototype)", ctx)
            .as_object()
            .unwrap();
        assert!(plan.instantiate(&code, &vacant, &[5.into(), 6.into()]));
        assert_eq!(
            vacant
                .get(boa_macros::js_str!("key"), ctx)
                .unwrap()
                .as_i32(),
            Some(5)
        );
        assert!(
            vacant
                .get(boa_macros::js_str!("value"), ctx)
                .unwrap()
                .is_undefined()
        );
        let guarded = run("Object.defineProperty(Object.prototype,'right',{value:9});Object.create(State.prototype)",ctx).as_object().unwrap();
        assert!(!plan.instantiate(&code, &guarded, &[7.into()]));
        assert!(guarded.borrow().properties().storage.is_empty());
        assert_eq!(
            run("const changed=new State(0,1);changed.right", ctx).as_i32(),
            Some(9)
        );
    }
}
