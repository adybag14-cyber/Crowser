use super::RegisterOperand;
use crate::{Context, JsResult, vm::opcode::Operation};
use thin_vec::ThinVec;

/// `CopyDataProperties` implements the Opcode Operation for `Opcode::CopyDataProperties`
///
/// Operation:
///  - Copy all properties of one object to another object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CopyDataProperties;

impl CopyDataProperties {
    /// Spread into an empty object with the same prototype. Reusing the
    /// immutable layout preserves string and symbol order. Copy the values
    /// into independent storage, bypassing neither getters nor exclusions.
    pub(crate) fn copy_record(target: &crate::JsValue, source: &crate::JsValue) -> bool {
        source
            .with_object(|src| {
                if !src.is_ordinary() {
                    return None;
                }
                let src = src.try_borrow().ok()?;
                let from = src.properties();
                if from.index_property_keys().len() != 0
                    || !from.shape.has_default_data_slots(from.storage.len())
                {
                    return None;
                }
                target.with_object(|dst| {
                    if !dst.is_ordinary() {
                        return None;
                    }
                    let mut dst = dst.try_borrow_mut().ok()?;
                    if !dst.extensible {
                        return None;
                    }
                    let to = dst.properties_mut();
                    if !to.storage.is_empty()
                        || to.index_property_keys().len() != 0
                        || !to.shape.has_default_data_slots(0)
                        || to.shape.shared_prototype() != from.shape.shared_prototype()
                    {
                        return None;
                    }
                    to.storage = from.storage.clone();
                    to.shape = from.shape.clone();
                    Some(())
                })?
            })
            .flatten()
            .is_some()
    }

    #[inline(always)]
    pub(super) fn operation(
        (object, source, keys): (RegisterOperand, RegisterOperand, ThinVec<RegisterOperand>),
        context: &mut Context,
    ) -> JsResult<()> {
        let object = context.vm.get_register(object.into()).clone();
        let source = context.vm.get_register(source.into()).clone();
        let mut excluded_keys = Vec::with_capacity(keys.len());
        for key in keys {
            let key = context.vm.get_register(key.into()).clone();
            excluded_keys.push(
                key.to_property_key(context)
                    .expect("key must be property key"),
            );
        }
        let object = object.as_object().expect("not an object");
        object.copy_data_properties(&source, excluded_keys, context)?;
        Ok(())
    }
}

impl Operation for CopyDataProperties {
    const NAME: &'static str = "CopyDataProperties";
    const INSTRUCTION: &'static str = "INST - CopyDataProperties";
    const COST: u8 = 6;
}
