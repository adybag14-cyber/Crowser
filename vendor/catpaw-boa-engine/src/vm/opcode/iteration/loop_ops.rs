use crate::error::RuntimeLimitError;
use crate::{Context, JsResult, vm::opcode::Operation};

/// `IncrementLoopIteration` implements the Opcode Operation for `Opcode::IncrementLoopIteration`.
///
/// Operation:
///  - Increment loop iteration count.
#[derive(Debug, Clone, Copy)]
pub(crate) struct IncrementLoopIteration;

impl IncrementLoopIteration {
    #[inline(always)]
    pub(crate) fn operation((): (), context: &mut Context) -> JsResult<()> {
        Self::charge(1, context)
    }

    /// Apply the same counter transitions as consecutive loop instructions.
    /// A finite limit permits the step at "max" and rejects the next step.
    #[inline]
    pub(crate) fn charge(steps: u64, context: &mut Context) -> JsResult<()> {
        if steps == 0 {
            return Ok(());
        }
        let max = context.vm.runtime_limits.loop_iteration_limit();
        let frame = context.vm.frame_mut();
        let current = frame.loop_iteration_count;
        if current > max {
            return Err(RuntimeLimitError::LoopIteration.into());
        }
        if max != u64::MAX && steps - 1 > max - current {
            frame.loop_iteration_count = max + 1;
            return Err(RuntimeLimitError::LoopIteration.into());
        }
        frame.loop_iteration_count = current.wrapping_add(steps);
        Ok(())
    }
}

impl Operation for IncrementLoopIteration {
    const NAME: &'static str = "IncrementLoopIteration";
    const INSTRUCTION: &'static str = "INST - IncrementLoopIteration";
    const COST: u8 = 3;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batched_steps_match_individual_limit_checks() {
        let mut cx = Context::default();
        for limit in [0, 1, 9, u64::MAX - 1, u64::MAX] {
            cx.runtime_limits_mut().set_loop_iteration_limit(limit);
            for initial in [0, 1, 9, 10, u64::MAX - 1, u64::MAX] {
                for n in [0, 1, 2, 7, 30] {
                    cx.vm.frame_mut().loop_iteration_count = initial;
                    let mut expected = initial;
                    let mut accepted = true;
                    for _ in 0..n {
                        if expected > limit {
                            accepted = false;
                            break;
                        }
                        expected = expected.wrapping_add(1);
                    }
                    assert_eq!(IncrementLoopIteration::charge(n, &mut cx).is_ok(), accepted);
                    assert_eq!(cx.vm.frame_mut().loop_iteration_count, expected);
                }
            }
        }
    }
}
