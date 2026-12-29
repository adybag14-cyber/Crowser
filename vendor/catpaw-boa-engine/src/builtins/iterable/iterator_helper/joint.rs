//! Joint iteration. Configuration and iterator acquisition are eager.
//! Each row is pulled lazily, in argument order, from still-open inputs.
use super::IteratorHelper;
use crate::{
    Context, JsArgs, JsObject, JsResult, JsValue,
    builtins::{
        array::Array,
        iterable::{IteratorHint, IteratorRecord, get_iterator_flattenable},
    },
    js_error, js_string,
    native_function::{CoroutineState, NativeCoroutine},
    object::internal_methods::InternalMethodPropertyContext,
    property::PropertyKey,
    vm::CompletionRecord,
};
use boa_gc::{Finalize, Trace};
use std::cell::Cell;

#[derive(PartialEq, Eq, Clone, Copy)]
enum Mode {
    Shortest,
    Longest,
    Strict,
}

#[derive(Trace, Finalize)]
struct Joint {
    #[unsafe_ignore_trace]
    mode: Mode,
    inputs: Vec<Option<IteratorRecord>>,
    // PropertyKey contains only counted strings, symbols and indices.
    // As with the for-in iterator, none is a GC reference.
    #[unsafe_ignore_trace]
    keys: Option<Vec<PropertyKey>>,
    padding: Vec<JsValue>,
}

pub(crate) fn zip(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    Joint::create(args, false, context)
}
pub(crate) fn zip_keyed(_: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    Joint::create(args, true, context)
}

impl Joint {
    fn create(args: &[JsValue], keyed: bool, context: &mut Context) -> JsResult<JsValue> {
        let arg = args.get_or_undefined(0);
        let object = arg
            .as_object()
            .ok_or_else(|| js_error!(TypeError: "expected an object of iterables"))?;
        let options = args.get_or_undefined(1);
        let mut mode = Mode::Shortest;
        let mut padding = None;
        if !options.is_undefined() {
            let opts = options
                .as_object()
                .ok_or_else(|| js_error!(TypeError: "expected options object"))?;
            let value = opts.get(js_string!("mode"), context)?;
            if value == JsValue::from(js_string!("longest")) {
                mode = Mode::Longest;
                let pad = opts.get(js_string!("padding"), context)?;
                if !pad.is_undefined() {
                    padding = Some(
                        pad.as_object()
                            .ok_or_else(|| js_error!(TypeError: "expected padding object"))?,
                    );
                }
            } else if value == JsValue::from(js_string!("strict")) {
                mode = Mode::Strict;
            } else if !value.is_undefined() && value != JsValue::from(js_string!("shortest")) {
                return Err(js_error!(TypeError: "invalid joint iteration mode"));
            }
        }
        let mut joint = Self {
            mode,
            inputs: Vec::new(),
            keys: keyed.then(Vec::new),
            padding: Vec::new(),
        };
        if let Err(error) = joint.collect(arg, &object, context) {
            return joint.close(Err(error), context);
        }
        if let Some(pad) = padding
            && let Err(error) = joint.fill_padding(pad, context)
        {
            return joint.close(Err(error), context);
        }
        let op = NativeCoroutine::from_copy_closure_with_captures(
            |completion, state, context| {
                let Some(mut joint) = state.take() else {
                    return CoroutineState::Break(Ok(()));
                };
                let result = match completion {
                    CompletionRecord::Throw(error) => Err(error),
                    CompletionRecord::Return(value) => Ok(value),
                    CompletionRecord::Normal(_) => match joint.row(context) {
                        Ok(Some(row)) => {
                            state.set(Some(joint));
                            return CoroutineState::Continue(row);
                        }
                        Ok(None) => Ok(JsValue::undefined()),
                        Err(error) => Err(error),
                    },
                };
                CoroutineState::Break(joint.close(result, context).map(|_| ()))
            },
            Cell::new(Some(joint)),
        );
        Ok(IteratorHelper::create(op, context).into())
    }

    fn collect(
        &mut self,
        source: &JsValue,
        object: &JsObject,
        context: &mut Context,
    ) -> JsResult<()> {
        if let Some(keys) = &mut self.keys {
            // The keys are snapshotted. A getter for an earlier property
            // may still delete or change the enumerability of a later one.
            for key in object.own_property_keys(context)? {
                let descriptor = object
                    .__get_own_property__(&key, &mut InternalMethodPropertyContext::new(context))?;
                if !descriptor.is_some_and(|d| d.enumerable() == Some(true)) {
                    continue;
                }
                let item = object.get(key.clone(), context)?;
                if item.is_undefined() {
                    continue;
                }
                let iter = get_iterator_flattenable(&item, false, context)?;
                keys.push(key);
                self.inputs.push(Some(iter));
            }
        } else {
            let mut outer = source.get_iterator(IteratorHint::Sync, context)?;
            while let Some(item) = outer.step_value(context)? {
                match get_iterator_flattenable(&item, false, context) {
                    Ok(iter) => self.inputs.push(Some(iter)),
                    Err(error) => {
                        // The outer source was opened first and closes last.
                        let failed = self.close(Err(error), context);
                        outer.close(failed, context)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn fill_padding(&mut self, pad: JsObject, context: &mut Context) -> JsResult<()> {
        if let Some(keys) = &self.keys {
            for key in keys {
                self.padding.push(pad.get(key.clone(), context)?);
            }
        } else {
            let mut iter = JsValue::from(pad).get_iterator(IteratorHint::Sync, context)?;
            for _ in 0..self.inputs.len() {
                let Some(value) = iter.step_value(context)? else {
                    return Ok(());
                };
                self.padding.push(value);
            }
            // Do not read an extra value to test for exhaustion.
            iter.close(Ok(JsValue::undefined()), context)?;
        }
        Ok(())
    }

    fn row(&mut self, context: &mut Context) -> JsResult<Option<JsValue>> {
        let mut values = Vec::with_capacity(self.inputs.len());
        let mut any = false;
        for index in 0..self.inputs.len() {
            // An iterator whose own step fails is excluded from cleanup.
            if let Some(mut iter) = self.inputs[index].take() {
                if let Some(value) = iter.step_value(context)? {
                    self.inputs[index] = Some(iter);
                    values.push(value);
                    any = true;
                    continue;
                }
                match self.mode {
                    Mode::Shortest => return Ok(None),
                    Mode::Strict => {
                        if index != 0 {
                            return Err(js_error!(TypeError: "unequal iterator lengths"));
                        }
                        // Check only done on remaining iterators. Accessing
                        // value here could incorrectly invoke another getter.
                        for input in &mut self.inputs[1..] {
                            if let Some(mut rest) = input.take()
                                && !rest.step(context)?
                            {
                                *input = Some(rest);
                                return Err(js_error!(TypeError: "unequal iterator lengths"));
                            }
                        }
                        return Ok(None);
                    }
                    Mode::Longest => {}
                }
            }
            values.push(self.padding.get(index).cloned().unwrap_or_default());
        }
        if !any {
            return Ok(None);
        }
        let result = if let Some(keys) = &self.keys {
            let row = JsObject::with_null_proto();
            for (key, value) in keys.iter().zip(values) {
                row.create_data_property_or_throw(key.clone(), value, context)?;
            }
            row
        } else {
            Array::create_array_from_list(values, context)
        };
        Ok(Some(result.into()))
    }

    fn close(&mut self, mut result: JsResult<JsValue>, context: &mut Context) -> JsResult<JsValue> {
        // Even a throwing return must not suppress later cleanup. IteratorClose
        // preserves the first exception while visiting the rest in reverse.
        for input in self.inputs.iter_mut().rev().filter_map(Option::take) {
            result = input.close(result, context);
        }
        result
    }
}
