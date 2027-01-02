//! Native calls run outside generated code, with the value stack published.
//! The first access to the VM (even through &Context) reconstructs both
//! stacks. A host which only uses its own data never needs a JS frame.
use super::{
    Opcode as O, Vm,
    direct::{self, Activation, Run},
};
use crate::{
    Context, JsObject, JsResult, JsString, JsValue, NativeFunction,
    native_function::NativeFunctionObject,
    vm::{NativeSourceInfo, RuntimeLimits},
};
use arrayvec::ArrayVec;
use std::{
    cell::{Cell, UnsafeCell},
    ops::{Deref, DerefMut},
};

// A checked host lookup may need the current realm and depth even if it
// never reads a JS frame. Store a counted handle outside the VM cell.
// If a callback observes the VM, normal materialization takes precedence.
struct HostView {
    realm: crate::realm::Realm,
    depth: usize,
    slots: usize,
}

pub(crate) struct VmAccess {
    inner: UnsafeCell<Vm>,
    suspended: Cell<bool>,
    view: Option<HostView>,
}

impl From<Vm> for VmAccess {
    fn from(vm: Vm) -> Self {
        Self {
            inner: UnsafeCell::new(vm),
            suspended: Cell::new(false),
            view: None,
        }
    }
}

impl std::fmt::Debug for VmAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.deref().fmt(f)
    }
}

impl VmAccess {
    #[inline]
    pub(crate) fn current_realm(&self) -> &crate::realm::Realm {
        if self.suspended.get()
            && let Some(view) = &self.view
        {
            return &view.realm;
        }
        self.deref().current_realm()
    }

    #[inline]
    pub(crate) fn depths(&self) -> (usize, usize) {
        if self.suspended.get()
            && let Some(view) = &self.view
        {
            return (view.depth, view.slots);
        }
        self.deref().depths()
    }

    pub(crate) const fn limits(&self) -> RuntimeLimits {
        // SAFETY: copying this field cannot expose a VM borrow or see a
        // partial update. Materialization does not change the limits.
        unsafe { (*self.inner.get()).runtime_limits }
    }
}

impl Deref for VmAccess {
    type Target = Vm;
    #[inline]
    fn deref(&self) -> &Vm {
        if self.suspended.get() {
            self.suspended.set(false);
            // SAFETY: suspension is armed only with exclusive access to
            // VmAccess. No reference to the VM escapes before this first
            // access. Rebuilding calls no host code, and the flag stays
            // clear throughout the lifetime of every returned reference.
            restore(unsafe { &mut *self.inner.get() });
        }
        // SAFETY: mutation now requires exclusive access to the wrapper.
        unsafe { &*self.inner.get() }
    }
}

impl DerefMut for VmAccess {
    #[inline]
    fn deref_mut(&mut self) -> &mut Vm {
        if self.suspended.get() {
            self.suspended.set(false);
            restore(self.inner.get_mut());
        }
        self.inner.get_mut()
    }
}

#[derive(Default)]
pub(in crate::vm) struct Deferred {
    pub(super) stack: ArrayVec<Activation, 16>,
    pub(super) pc: u32,
    call: Option<Call>,
    shadow: Option<JsString>,
    cause: u8,
}

impl Deferred {
    pub(in crate::vm) fn waiting(&self) -> bool {
        self.call.is_some()
    }
}

impl std::fmt::Debug for Deferred {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deferred")
            .field("depth", &self.stack.len())
            .field("pc", &self.pc)
            .finish()
    }
}

struct Call {
    function: NativeFunction,
    this: JsValue,
    args: ArrayVec<JsValue, 4>,
    outer: Option<JsObject>,
    destination: Destination,
    sibling: bool,
}
enum Destination {
    Register(usize),
    Ignore,
    Push,
}

#[cold]
fn restore(vm: &mut Vm) {
    let mut d = vm.deferred.take().expect("suspended VM");
    if super::STATS.get().is_some() {
        super::REBUILT.with(|v| {
            let n = &v[d.cause as usize];
            n.set(n.get() + d.stack.len() as u64);
        });
    }
    direct::materialize(vm, &mut d.stack);
    vm.frame_mut().pc = d.pc;
    if let Some(name) = d.shadow.take() {
        vm.shadow_stack
            .push_native(d.pc, name, NativeSourceInfo::caller());
    }
    vm.deferred = Some(d);
}

// Validate the same ordinary IC, realm, receiver and stack constraints as
// the bytecode handler. No loans or cached function pointers cross a call.
pub(super) fn suspend(run: &mut Run<'_>, pc: u32) -> bool {
    prepare(run, pc).is_some()
}

fn prepare(run: &mut Run<'_>, pc: u32) -> Option<()> {
    // The outermost compiled frame already has a published VM frame.
    // Use the same checked host dispatch for its calls. Only the pending
    // native name needs to be restored if this call re-enters JS.
    if !run.room() || run.len >= run.limit {
        return None;
    }
    let vm = &mut *run.vm;
    let (code, rp) = match run.stack.last() {
        Some(a) => (&a.code, a.rp as usize),
        None => {
            let root = vm.frames.last()?;
            (&root.code_block, root.rp as usize)
        }
    };
    let bytes = code.bytecode.bytes.get(pc as usize..)?;
    let op = O::decode(*bytes.first()?);
    let width = match op {
        O::GetPropertyByName | O::SetPropertyByName | O::InvokeNamedArg => 4,
        O::InvokeNamed => 3,
        O::Call => 2,
        _ => return None,
    };
    let fields = bytes.get(1..width)?;
    if fields.iter().any(|&r| r >= 254) {
        return None;
    }
    let stack = &mut vm.stack.stack;
    let mut sibling = false;
    let mut args = ArrayVec::new();
    let mut truncate = None;
    let (this, target, destination) = match op {
        O::Call => {
            let argc = usize::from(fields[0]);
            let start = stack.len().checked_sub(argc + 2)?;
            if argc > args.capacity() || start < rp + code.register_count as usize {
                return None;
            }
            let target = stack[start + 1].as_object()?;
            args.extend(stack[start + 2..].iter().cloned());
            truncate = Some(start);
            (stack[start].clone(), target, Destination::Push)
        }
        _ => {
            let invoke = matches!(op, O::InvokeNamed | O::InvokeNamedArg);
            let base = rp + usize::from(fields[usize::from(!invoke)]);
            let ic = &code.ic[usize::from(fields[if invoke { 1 } else { 2 }])];
            if super::STATS.get().is_some() && op == O::GetPropertyByName {
                sibling = ic.name == "nextSibling";
            }
            let this = stack[base].clone();
            let object = this.as_object()?;
            if !object.ordinary_name_lookup() {
                return None;
            }
            let data = object.try_borrow().ok()?;
            if data.pending_intrinsic {
                return None;
            }
            let (target, destination) = if op == O::SetPropertyByName {
                let setter = ic.inherited_setter(&object, data.shape())?;
                args.push(stack[rp + usize::from(fields[0])].clone());
                (setter, Destination::Ignore)
            } else {
                let (target, getter) = ic.read(&object, data.properties())?;
                if getter == invoke {
                    return None;
                }
                let destination = if invoke {
                    if op == O::InvokeNamedArg {
                        args.push(stack[rp + usize::from(fields[2])].clone());
                    }
                    Destination::Push
                } else {
                    Destination::Register(rp + usize::from(fields[0]))
                };
                (target.as_object()?, destination)
            };
            (this, target, destination)
        }
    };
    let native = target.downcast_ref::<NativeFunctionObject>()?;
    if native.constructor.is_some()
        || native
            .realm
            .as_ref()
            .is_some_and(|r| r != &vm.frames.last().expect("frame").realm)
    {
        return None;
    }
    let function = native.f.clone();
    let shadow = matches!(op, O::Call | O::SetPropertyByName).then(|| native.name.clone());
    drop(native);
    if let Some(start) = truncate {
        stack.truncate(start);
    }
    // Match invoke_method_fast, JsObject::call, and native_function_call
    // respectively, including their different active function conventions.
    let outer = if matches!(op, O::InvokeNamed | O::InvokeNamedArg) {
        vm.native_active_function.clone()
    } else {
        vm.native_active_function.replace(target)
    };
    if run.stack.is_empty() {
        vm.frame_mut().pc = pc + width as u32;
    }
    let d = vm.deferred.get_or_insert_with(Default::default);
    d.shadow = shadow;
    d.cause = op as u8;
    d.pc = pc + width as u32;
    d.call = Some(Call {
        function,
        this,
        args,
        outer,
        destination,
        sibling,
    });
    // Machine return addresses were unwound on the side exit. Resume
    // through the ordinary deferred return trampoline instead.
    for mut a in run.stack.drain(..) {
        a.native = 0;
        d.stack.push(a);
    }
    Some(())
}

pub(in crate::vm) fn dispatch_host(ctx: &mut Context) -> JsResult<()> {
    let d = ctx.vm.deferred.as_mut().expect("pending call");
    let shadow = d.shadow.is_some();
    let invoke = matches!(O::decode(d.cause), O::InvokeNamed | O::InvokeNamedArg);
    let Call {
        function,
        this,
        args,
        outer,
        destination,
        sibling,
    } = d.call.take().expect("pending call");
    let pending = d.stack.len();
    // Each deferred activation has passed the same-realm guard in
    // Run::enter or the native call-site probe. Slot ownership is already
    // published, including removal of stacked host arguments.
    let vm = ctx.vm.inner.get_mut();
    let (depth, slots) = vm.depths();
    ctx.vm.view = Some(HostView {
        realm: vm.frame().realm.clone(),
        depth: depth.saturating_add(pending),
        slots,
    });
    *ctx.vm.suspended.get_mut() = true;
    let result = function.call(&this, &args, ctx);
    let suspended = *ctx.vm.suspended.get_mut();
    *ctx.vm.suspended.get_mut() = false;
    ctx.vm.view = None;
    let vm = ctx.vm.inner.get_mut();
    let visible =
        !suspended || result.is_err() || ctx.deadline.is_some() && ctx.deadline_countdown == 0;
    if let Some(mut stats) = super::STATS.get() {
        stats.host_returns += u64::from(!visible);
        stats.host_restores += u64::from(visible);
        stats.sibling_returns += u64::from(sibling && !visible);
        stats.sibling_restores += u64::from(sibling && visible);
        super::STATS.set(Some(stats));
    }
    if suspended && visible {
        restore(vm);
    }
    if visible && shadow {
        vm.shadow_stack.pop();
    }
    vm.native_active_function = outer;
    let value = result.map_err(|e| {
        if invoke {
            e
        } else {
            e.inject_realm(vm.frame().realm.clone())
        }
    })?;
    match destination {
        Destination::Register(i) => vm.stack.stack[i] = value,
        Destination::Push => vm.stack.stack.push(value),
        Destination::Ignore => {}
    }
    if !visible {
        vm.deferred.as_mut().expect("suspended VM").shadow = None;
    }
    Ok(())
}
