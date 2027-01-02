//! Deferred VM frames for calls between native mappings. The VM value stack owns the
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

type Iterators = thin_vec::ThinVec<crate::builtins::iterable::IteratorRecord>;

// The assembler never relies on Vec's unspecified field order. Publish
// the initialized prefix before handing control to Rust. Every helper
// that can change the vector refreshes the view before returning.
#[repr(C)]
pub(super) struct Run<'a> {
    pub base: *mut JsValue,
    pub len: usize,
    pub cap: usize,
    pub limit: usize,
    pub depth_limit: usize,
    pub acc: *mut JsValue,
    pub realm: Env,
    pub global: usize,
    pub nesting: u32,
    pub root_fp: u32,
    pub root_locator: u32,
    pub root_argc: u32,
    pub root_this: bool,
    pub mapped_layout: u32,
    pub global_object: usize,
    pub root_iterators: *mut Iterators,
    pub array_next: usize,
    pub empty: Iterators,
    pub spare: Iterators,
    pub vm: &'a mut Vm,
    pub stack: ArrayVec<Activation, 16>,
    pub host_data: &'a crate::HostDefined<dyn std::any::Any>,
}

#[repr(C)]
pub(super) struct Activation {
    pub code: Gc<CodeBlock>,
    pub env: Env,
    pub fp: u32,
    pub rp: u32,
    pub caller_pc: u32,
    // One pending static locator, encoded as index + 1. Nested or
    // dynamic lookups resume with the full VM binding stack.
    pub locator: u32,
    pub loops: u64,
    pub scope: Option<Box<crate::environments::EnvironmentStack>>,
    // Empty until the first for-in. Move to the real frame if a getter,
    // proxy, interrupt or mutation forces an exit during enumeration.
    pub iterators: Iterators,
    pub parent_rp: u32,
    pub native: u32,
}

// The IC is deliberately non-owning. Function addresses can be recycled.
// Each immutable closure identity belongs to one code, realm and captured
// environment. The native probe validates the live allocation vtable before
// reading the identity. Its rooted function slot pins all three.
#[derive(Clone, Copy, Default, Debug)]
#[repr(C)]
pub(super) struct Target {
    pub id: u64,
    pub vtable: usize,
    pub realm: Env,
    pub registers: u32,
    pub reuse: u32,
    pub sloppy: u32,
    function: usize,
    pub env: Env,
    pub entry: *const u8,
    parameters: Option<(u32, u32)>,
}

#[derive(Debug, Default)]
pub(super) struct CallSite {
    pub ways: [Cell<Target>; 4],
    cursor: Cell<usize>,
}

impl CallSite {
    fn resolve(
        &self,
        fun: &OrdinaryFunction,
        vtable: usize,
        program: &Program,
        env: Env,
        argc: usize,
    ) -> Option<Target> {
        let function = ptr::from_ref(fun).addr();
        for way in &self.ways {
            let target = way.get();
            if target.function == function
                && target.id == fun.native_id
                && target.env == env
                && fun.native_id != u64::MAX
            {
                if let Some(mut s) = STATS.get() {
                    s.call_hits += 1;
                    STATS.set(Some(s));
                }
                return Some(target);
            }
        }
        let code = &fun.code;
        if code.is_class_constructor() || code.leaf.get().is_none() {
            return None;
        }
        let parameters = if code.has_function_scope() || code.has_binding_identifier() {
            None
        } else {
            opcode::parameter_plan(code, argc)
        };
        let pc = parameters.map_or(0, |p| p.0);
        let start = *program.entries.get(pc as usize)?;
        if start == 0 || start & super::EXIT != 0 {
            return None;
        }
        let target = Target {
            function,
            id: fun.native_id,
            vtable,
            realm: &**fun.realm.environment(),
            registers: code.register_count,
            // Default initializers and installed scopes need typed entry.
            reuse: match parameters {
                _ if code.has_function_scope() || code.has_binding_identifier() => 2,
                None => 0,
                Some((_, 0)) => 1,
                _ => 2,
            },
            sloppy: u32::from(code.this_mode != ThisMode::Lexical && !code.strict()),
            env,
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
    pub(super) fn publish(&mut self) {
        let values = &mut self.vm.stack.stack;
        debug_assert_eq!(self.base, values.as_mut_ptr());
        debug_assert!(self.len <= values.capacity());
        // SAFETY: native push/return initialize or release complete values
        // before updating len, with no callouts during a partial operation.
        unsafe { values.set_len(self.len) };
        if self.root_locator != 0 {
            let frame = self.vm.frame_mut();
            let idx = std::mem::take(&mut self.root_locator) as usize - 1;
            frame
                .binding_stack
                .push(frame.code_block.bindings[idx].clone());
        }
    }

    #[inline]
    pub(super) fn refresh_values(&mut self) {
        let values = &mut self.vm.stack.stack;
        self.base = values.as_mut_ptr();
        self.len = values.len();
        self.cap = values.capacity();
    }

    #[inline]
    pub(super) fn refresh(&mut self) {
        self.refresh_values();
        let frame = self.vm.frames.last_mut().expect("running frame");
        self.realm = &**frame.realm.environment();
        self.root_fp = frame.fp;
        self.root_this = frame.has_this_value_cached();
        self.root_argc = if frame.construct() {
            u32::MAX
        } else {
            frame.argument_count
        };
        self.root_iterators = &mut frame.iterators;
        let intrinsics = frame.realm.intrinsics();
        self.mapped_layout = intrinsics
            .templates()
            .mapped_arguments()
            .shape()
            .layout_id();
        let next = intrinsics.objects().array_iterator_next();
        self.array_next = (ptr::from_ref(&**next.inner()).addr()
            - boa_gc::GcBox::<crate::object::ErasedVTableObject>::VALUE_OFFSET)
            | 0x7ffc_0000_0000_0000;
        let global = frame.realm.global_object();
        self.global_object = if global.ordinary_name_lookup() {
            ptr::from_ref(&**global.inner()).addr()
                - boa_gc::GcBox::<crate::object::ErasedVTableObject>::VALUE_OFFSET
        } else {
            0
        };
        self.global = ptr::from_ref(&**frame.realm.global_this().inner()).addr()
            - boa_gc::GcBox::<crate::object::ErasedVTableObject>::VALUE_OFFSET;
        self.acc = &mut self.vm.return_value;
        self.depth_limit = self
            .vm
            .runtime_limits
            .recursion_limit()
            .saturating_sub((self.vm.frames.len() - 1).saturating_add(self.vm.host_call_depth))
            .min(16);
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
        let (target, code, mut env, global) = stack[fp + 1].with_object(|obj| {
            let fun = obj.downcast_ref::<OrdinaryFunction>()?;
            let code = &fun.code;
            let program = compiled(code)?;
            // Helpers use the bottom frame's intrinsics throughout this run.
            if fun.realm != self.vm.frame().realm {
                return None;
            }
            let env = super::outer(&fun.environments);
            let target = site.resolve(&fun, obj.inner().allocation_vtable(), program, env, argc)?;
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
        let stack = &mut self.vm.stack.stack;
        if let Some(global) = global {
            stack[fp] = global.into();
        }
        // A scope can outlive its callee. Keep its counted root separate
        // from the caller chain and transfer it intact on materialization.
        let scope = if code.has_function_scope() || code.has_binding_identifier() {
            use crate::environments::ThisBindingStatus;
            let object = stack[fp + 1].as_object().expect("ordinary callee");
            let mut scopes = Box::new(
                object
                    .downcast_ref::<OrdinaryFunction>()
                    .expect("function")
                    .environments
                    .clone(),
            );
            let this = if code.this_mode == ThisMode::Lexical {
                ThisBindingStatus::Lexical
            } else {
                ThisBindingStatus::Initialized(stack[fp].clone())
            };
            crate::builtins::function::install_scopes(
                &code,
                &mut scopes,
                &self.vm.frames.last().expect("active").realm,
                &object,
                this,
            );
            env = super::outer(&scopes);
            Some(scopes)
        } else {
            None
        };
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
            caller_pc: next_pc,
            parent_rp: 0,
            native: 0,
            loops: 0,
            locator: 0,
            scope,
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
        materialize(self.vm, &mut self.stack);
    }
}

pub(super) fn materialize(vm: &mut Vm, stack: &mut ArrayVec<Activation, 16>) {
    if let Some(mut s) = STATS.get() {
        s.materialized += stack.len() as u64;
        STATS.set(Some(s));
    }
    // Restore any installed scopes and pending locator. Preserve the
    // accumulator across push_frame, and restore active enumerations.
    // Parameter reuse never consumes the rooted function slot.
    let value = vm.take_return_value();
    for a in stack.drain(..) {
        let mut frame = vm.stack.stack[a.fp as usize + 1]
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
        if let Some(scope) = a.scope {
            frame.environments = *scope;
        }
        if a.locator != 0 {
            frame
                .binding_stack
                .push(frame.code_block.bindings[(a.locator - 1) as usize].clone());
        }
        frame.iterators = a.iterators;
        frame.fp = a.fp;
        frame.rp = a.rp;
        vm.frame_mut().pc = a.caller_pc;
        frame.loop_iteration_count = a.loops;
        vm.push_frame(frame);
    }
    vm.return_value = value;
}
