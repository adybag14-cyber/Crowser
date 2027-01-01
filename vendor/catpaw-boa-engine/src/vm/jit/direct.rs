//! Stackless calls between native mappings. The VM value stack owns the
//! receiver, function, arguments, registers and pending operands throughout.
//! Only the control state is deferred. A poll or any escape restores the
//! ordinary frames in caller order before returning control to the VM.
use super::{Env, Program, STATS, Vm, helpers::compiled};
use crate::{
    JsValue,
    builtins::function::{OrdinaryFunction, ThisMode},
    vm::{CallFrame, CallFrameFlags, CodeBlock, opcode},
};
use arrayvec::ArrayVec;
use boa_gc::Gc;
use std::{cell::Cell, ptr};

pub(super) struct Run<'a> {
    pub vm: &'a mut Vm,
    pub stack: ArrayVec<Activation, 16>,
}

pub(super) struct Activation {
    pub code: Gc<CodeBlock>,
    pub env: Env,
    pub fp: u32,
    pub rp: u32,
    pub pc: u32,
    pub loops: u64,
    // Empty until the first for-in. Move to the real frame if a getter,
    // proxy, interrupt or mutation forces an exit during enumeration.
    pub iterators: thin_vec::ThinVec<crate::builtins::iterable::IteratorRecord>,
}

// The IC is deliberately non-owning. Function addresses can be recycled.
// Validate the live code generation AND the live closure's environment on
// every probe. Only use the live environment pointer for actual loads.
#[derive(Clone, Copy, Default, Debug)]
struct Target {
    function: usize,
    generation: u64,
    env: usize,
    entry: *const u8,
    parameters: Option<(u32, u32)>,
}

#[derive(Debug, Default)]
pub(super) struct CallSite {
    ways: [Cell<Target>; 4],
    cursor: Cell<usize>,
}

thread_local! {
    static GENERATION: Cell<u64> = const {Cell::new(0)};
}

pub(super) fn generation() -> u64 {
    let next = GENERATION.get().saturating_add(1);
    GENERATION.set(next);
    next
}

impl CallSite {
    fn resolve(
        &self,
        fun: &OrdinaryFunction,
        program: &Program,
        env: Env,
        argc: usize,
    ) -> Option<Target> {
        let function = ptr::from_ref(fun).addr();
        for way in &self.ways {
            let target = way.get();
            if target.function == function
                && target.generation == program.generation
                && target.env == env.addr()
                && program.generation != u64::MAX
            {
                if let Some(mut s) = STATS.get() {
                    s.call_hits += 1;
                    STATS.set(Some(s));
                }
                return Some(target);
            }
        }
        let code = &fun.code;
        if code.is_class_constructor()
            || code.has_function_scope()
            || code.has_binding_identifier()
            || code.leaf.get().is_none()
        {
            return None;
        }
        let parameters = opcode::parameter_plan(code, argc);
        let pc = parameters.map_or(0, |p| p.0);
        let start = *program.entries.get(pc as usize)?;
        if start == 0 || start & super::EXIT != 0 {
            return None;
        }
        let target = Target {
            function,
            generation: program.generation,
            env: env.addr(),
            entry: program.code.address(start),
            parameters,
        };
        let i = self.cursor.get();
        self.ways[i].set(target);
        self.cursor.set((i + 1) % 4);
        Some(target)
    }
}

impl Run<'_> {
    #[inline]
    pub(super) fn room(&self) -> bool {
        let vm = &*self.vm;
        (vm.frames.len() - 1 + self.stack.len()).saturating_add(vm.host_call_depth)
            < vm.runtime_limits.recursion_limit()
    }

    #[inline]
    pub(super) fn set_pc(&mut self, pc: u32) {
        if let Some(top) = self.stack.last_mut() {
            top.pc = pc;
        } else {
            self.vm.frame_mut().pc = pc;
        }
    }

    #[inline]
    pub(super) fn enter(
        &mut self,
        site_index: usize,
        fp: usize,
        argc: usize,
        next_pc: u32,
        fuel: &mut u32,
    ) -> Option<*const u8> {
        if self.stack.is_full() || argc > 16 {
            return None;
        }
        let caller = self
            .stack
            .last()
            .map_or(&self.vm.frame().code_block, |a| &a.code);
        let site = &compiled(caller)?.calls[site_index];
        let stack = &self.vm.stack.stack;
        let (target, code, env, global) = stack[fp + 1].with_object(|obj| {
            let fun = obj.downcast_ref::<OrdinaryFunction>()?;
            let code = &fun.code;
            let program = compiled(code)?;
            // Helpers use the bottom frame's intrinsics throughout this run.
            if fun.realm != self.vm.frame().realm {
                return None;
            }
            let env = super::outer(&fun.environments);
            let target = site.resolve(&fun, program, env, argc)?;
            let global = if code.this_mode != ThisMode::Lexical && !code.strict() {
                if stack[fp].is_null_or_undefined() {
                    Some(fun.realm.global_this().clone())
                } else if stack[fp].is_object() {
                    None
                } else {
                    return None; // boxing can allocate and needs Context
                }
            } else {
                None
            };
            Some((target, code.clone(), env, global))
        })??;
        let rp = if target.parameters.is_some() {
            fp + 2
        } else {
            stack.len()
        };
        let end = rp.checked_add(code.register_count as usize)?;
        if end > u32::MAX as usize || end > self.vm.runtime_limits.stack_size_limit() {
            return None;
        }
        self.set_pc(next_pc);
        let stack = &mut self.vm.stack.stack;
        if let Some(global) = global {
            stack[fp] = global.into();
        }
        self.vm.return_value = JsValue::undefined();
        stack.resize_with(end, JsValue::undefined);
        if let Some((_, defaults)) = target.parameters {
            *fuel -= 1;
            opcode::reuse_arguments(stack, rp, argc, code.parameter_length as usize, defaults);
        }
        self.stack.push(Activation {
            code,
            env,
            fp: fp as u32,
            rp: rp as u32,
            pc: 0,
            loops: 0,
            iterators: thin_vec::ThinVec::new(),
        });
        if let Some(mut s) = STATS.get() {
            s.direct += 1;
            STATS.set(Some(s));
        }
        Some(target.entry)
    }

    #[cold]
    pub(super) fn materialize(&mut self) {
        if let Some(mut s) = STATS.get() {
            s.materialized += self.stack.len() as u64;
            STATS.set(Some(s));
        }
        // Environment and locator stack changes exit first. Preserve the
        // accumulator across push_frame, and restore active enumerations.
        // Parameter reuse never consumes the rooted function slot.
        let value = self.vm.take_return_value();
        for a in self.stack.drain(..) {
            let mut frame = self.vm.stack.stack[a.fp as usize + 1]
                .with_object(|obj| {
                    let fun = obj
                        .downcast_ref::<OrdinaryFunction>()
                        .expect("rooted callee");
                    let mut flags = CallFrameFlags::REGISTERS_ALREADY_PUSHED;
                    if a.code.this_mode != ThisMode::Lexical {
                        flags |= CallFrameFlags::THIS_VALUE_CACHED;
                    }
                    CallFrame::new(
                        a.code,
                        fun.script_or_module.clone(),
                        fun.environments.clone(),
                        fun.realm.clone(),
                    )
                    .with_flags(flags)
                    .with_env_fp(fun.environments.len() as u32)
                    .with_argument_count(a.rp - a.fp - CallFrame::FUNCTION_PROLOGUE)
                })
                .expect("function slot");
            frame.iterators = a.iterators;
            frame.fp = a.fp;
            frame.rp = a.rp;
            frame.pc = a.pc;
            frame.loop_iteration_count = a.loops;
            self.vm.push_frame(frame);
        }
        self.vm.return_value = value;
    }
}
