//! Shared coroutine for non-overlapping chunks and sliding windows.
use crate::{
    JsValue,
    builtins::{array::Array, iterable::IteratorRecord},
    native_function::{CoroutineBranch, CoroutineState, NativeCoroutine},
};
use boa_gc::{Finalize, Trace};
use std::cell::Cell;

#[derive(Trace, Finalize)]
#[boa_gc(unsafe_no_drop)]
struct Group {
    iter: IteratorRecord,
    values: Vec<JsValue>,
    size: usize,
    sliding: bool,
    partial: bool,
}

pub(crate) fn grouped(
    iter: IteratorRecord,
    size: usize,
    sliding: bool,
    partial: bool,
) -> NativeCoroutine {
    // Grow only as the source yields. The caller can request an enormous
    // window over an empty or short iterator.
    NativeCoroutine::from_copy_closure_with_captures(
        |completion, state, context| {
            let Some(mut group) = state.take() else {
                return CoroutineState::Break(Ok(()));
            };
            group.iter.if_abrupt_close_iterator(completion, context)?;
            // A full buffer is the preceding (already yielded) window.
            // A short final window is allowed only if there was no full one.
            let previous = group.values.len() == group.size;
            if previous {
                group.values.remove(0);
            }
            while group.values.len() < group.size {
                let Some(v) = group.iter.step_value(context).branch()? else {
                    if group.partial && !previous && !group.values.is_empty() {
                        return CoroutineState::Continue(
                            Array::create_array_from_list(group.values, context).into(),
                        );
                    }
                    return CoroutineState::Break(Ok(()));
                };
                group.values.push(v);
            }
            let values = if group.sliding {
                group.values.clone()
            } else {
                std::mem::take(&mut group.values)
            };
            let array = Array::create_array_from_list(values, context);
            state.set(Some(group));
            CoroutineState::Continue(array.into())
        },
        Cell::new(Some(Group {
            iter,
            values: Vec::new(),
            size,
            sliding,
            partial,
        })),
    )
}
