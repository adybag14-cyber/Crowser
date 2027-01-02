//! Linux x86-64 inline-cache tier. The executing frame owns the code,
//! ICs and traced transition roots. Published mappings are never writable.
//! Native calls retain all roots on the VM stack. Deferred frames are
//! reconstructed before interpreter dispatch or interrupt handling.
mod direct;
mod emit;
mod helpers;
mod host;
pub(crate) use host::VmAccess;
pub(super) use host::{Deferred, dispatch_host};
mod memory;

use super::{Opcode, Vm};
use crate::JsValue;
use std::cell::{Cell, OnceCell};

const _: () = assert!(size_of::<JsValue>() == 8 && align_of::<JsValue>() == 8);

#[derive(Debug, Default)]
pub(crate) struct Tier {
    visits: Cell<u8>,
    scalar: OnceCell<Option<memory::Mapping>>,
    scalar_entry: Cell<*const u8>,
    compiled: OnceCell<Option<Program>>,
}

// A cloned CodeBlock can acquire independent caches and bytecode.
impl Clone for Tier {
    fn clone(&self) -> Self {
        Self::default()
    }
}

// Only canonical non-index strings and symbols can be installed.
// Owning the key prevents address recycling. No GC reference is hidden
// in this cache, which lives exactly as long as the executable mapping.
#[repr(C)]
#[derive(Default, Debug)]
struct KeySlot {
    key: JsValue,
    layout: u32,
    index: u32,
}

// Polymorphic sites are common in enumeration. A key is only a hit
// with the exact layout on which the own data property was found.
// The native probe borrows the key, so these slots retain its owner.
#[repr(C)]
#[derive(Default, Debug)]
struct KeyCache {
    entries: [KeySlot; 4],
    next: usize,
    // Read and write sites are disjoint. Only the latter use this
    // stamp to validate inherited assignment restrictions.
    epoch: u64,
}

impl KeyCache {
    fn record(&mut self, entry: KeySlot) {
        self.entries[self.next] = entry;
        self.next = (self.next + 1) % self.entries.len();
    }
}

/// Negative feedback for ordinary, non-indexed property reads. A
/// shared layout pins the prototype identity. Structural changes on
/// every ancestor advance the watched prototype epoch. Retain no objects.
#[repr(C)]
#[derive(Debug)]
struct Missing {
    epoch: Cell<u64>,
    layouts: [Cell<u32>; 4],
    empty: JsValue,
}
impl Default for Missing {
    fn default() -> Self {
        Self {
            epoch: Cell::new(0),
            layouts: Default::default(),
            empty: JsValue::undefined(),
        }
    }
}
impl Missing {
    fn remember(
        &self,
        global: &crate::JsObject,
        receiver: &crate::JsObject,
        key: &crate::property::PropertyKey,
    ) {
        use crate::object::PROTOTYPE_EPOCH;
        let epoch = PROTOTYPE_EPOCH.get();
        if epoch == u64::MAX
            || !matches!(key, crate::property::PropertyKey::String(_))
            || !(receiver.is_ordinary() || receiver.is_array())
            || crate::JsObject::equals(receiver, global)
        {
            return;
        }
        let Ok(data) = receiver.try_borrow() else {
            return;
        };
        let layout = data.shape().shared_layout_id();
        if layout == 0 || data.pending_intrinsic || data.shape().lookup(key).is_some() {
            return;
        }
        let mut parent = data.shape().prototype();
        for _ in 0..8 {
            let Some(prototype) = parent else {
                for index in (1..self.layouts.len()).rev() {
                    self.layouts[index].set(if self.epoch.get() == epoch {
                        self.layouts[index - 1].get()
                    } else {
                        0
                    });
                }
                self.layouts[0].set(layout);
                self.epoch.set(epoch);
                return;
            };
            if !(prototype.is_ordinary() || prototype.is_array())
                || crate::JsObject::equals(&prototype, global)
            {
                return;
            }
            let Ok(data) = prototype.try_borrow() else {
                return;
            };
            if data.pending_intrinsic || data.shape().lookup(key).is_some() {
                return;
            }
            data.watched.set(true);
            parent = data.shape().prototype();
        }
    }
}

#[derive(Debug)]
struct Program {
    code: memory::Mapping,
    calls: Box<[direct::CallSite]>,
    globals: Box<[Cell<u64>]>,
    missing: Box<[Missing]>,
    keys: Box<[std::cell::RefCell<KeyCache>]>,
    entries: Box<[u32]>,
    enumerations: Box<[std::cell::RefCell<Enumeration>]>,
    _types: Option<Box<[JsValue; 8]>>,
    _literals: Box<[JsValue]>,
}

#[derive(Default, Clone, Copy)]
struct Stats {
    frames: u64,
    compiled: u64,
    hits: u64,
    steps: u64,
    transfers: u64,
    calls: u64,
    invokes: u64,
    constructed: u64,
    direct: u64,
    call_hits: u64,
    materialized: u64,
    records: u64,
    builtins: u64,
    leaves: u64,
    host_returns: u64,
    host_restores: u64,
    sibling_returns: u64,
    sibling_restores: u64,
}

thread_local! {
    static REBUILT: [Cell<u64>; 258] = const { [const { Cell::new(0) };258] };
    static STEPS: [Cell<u64>; 256] = const { [const { Cell::new(0) };256] };
    // Learn this from a checked allocation. A promoted Rust constant
    // may have a different address in a second thin-LTO codegen unit.
    static SCALAR_VTABLE: Cell<usize> = const { Cell::new(0) };
    static COUNTS: [Cell<u64>; 11] = const { [const { Cell::new(0) };11] };
    static ENABLED: Cell<bool> = Cell::new(std::env::var_os("BOA_NO_JIT").is_none());
    static STATS: Cell<Option<Stats>> = Cell::new(std::env::var_os("BOA_JIT_STATS").map(|_|Stats::default()));
}

pub(crate) fn report() {
    if let Some(s) = STATS.try_with(Cell::get).ok().flatten()
        && s.frames != 0
    {
        let [
            names,
            name_hits,
            index,
            index_hits,
            bindings,
            binding_hits,
            scalar,
            transitions,
            inline,
            returned,
            clean,
        ] = COUNTS.with(|v| std::array::from_fn(|i| v[i].replace(0)));
        eprintln!(
            "JIT inline={inline} returned={returned} clean={clean} compiled={} hits={} frames={} steps={} transfers={} names={name_hits}/{names} indexed={index_hits}/{index} bindings={binding_hits}/{bindings} scalar={scalar} transitions={transitions} calls={} invokes={} constructed={} direct={} pic={} materialized={} records={} builtins={} leaves={} host_returns={} host_restores={} sibling_returns={} sibling_restores={}",
            s.compiled,
            s.hits,
            s.frames,
            s.steps,
            s.transfers,
            s.calls + inline,
            s.invokes,
            s.constructed,
            s.direct + inline,
            s.call_hits + inline,
            s.materialized,
            s.records,
            s.builtins,
            s.leaves,
            s.host_returns,
            s.host_restores,
            s.sibling_returns,
            s.sibling_restores
        );
        REBUILT.with(|v| {
            for (i, c) in v.iter().enumerate() {
                let count = c.replace(0);
                if count != 0 {
                    match i {
                        256 => eprintln!("REBUILD Poll={count}"),
                        257 => eprintln!("REBUILD Stacked={count}"),
                        _ => eprintln!("REBUILD {:?}={count}", Opcode::decode(i as u8)),
                    }
                }
            }
        });
        STEPS.with(|v| {
            for (i, c) in v.iter().enumerate() {
                let count = c.replace(0);
                if count != 0 {
                    eprintln!("JIT helper_{:?}={count}", Opcode::decode(i as u8));
                }
            }
        });
        STATS.set(Some(Stats::default()));
    }
}

pub(super) fn execute(
    vm: &mut Vm,
    limit: u32,
    host_data: &crate::HostDefined<dyn std::any::Any>,
) -> Option<(usize, Option<Opcode>, u32)> {
    if limit == 0 || vm.journal.is_some() || !ENABLED.get() {
        return None;
    }
    let frame = vm.frames.last()?;
    let code = &frame.code_block;
    let tier = &code.native;
    if let Some(mut stats) = STATS.get() {
        stats.frames += 1;
        STATS.set(Some(stats));
    }
    let compiled = if let Some(program) = tier.compiled.get() {
        program
    } else {
        // Count local runs as well as calls. Long-lived loops can enter
        // at a poll or after a slow instruction, even on their first call.
        let n = tier.visits.get() + 1;
        tier.visits.set(n);
        // A long setup script can hit many successive unsupported
        // instructions. Wait for entry reuse or an actual loop before
        // spending a mapping on mid-script OSR.
        if n < 16 || (n < 64 && frame.pc != 0 && frame.loop_iteration_count < 32) {
            return None;
        }
        tier.compiled.get_or_init(|| {
            let program = emit::compile(code)?;
            if let Some(mut stats) = STATS.get() {
                stats.compiled += 1;
                STATS.set(Some(stats));
            }
            Some(program)
        })
    };
    let program = compiled.as_ref()?;
    let resume = vm.deferred.as_deref().filter(|d| !d.stack.is_empty());
    let (program, pc, rp, env, can_call) = if let Some(d) = resume {
        let top = d.stack.last().expect("suspended call");
        (
            helpers::compiled(&top.code).expect("compiled resume"),
            d.pc,
            top.rp,
            top.env,
            0,
        )
    } else {
        (
            program,
            frame.pc,
            frame.rp,
            environment(frame),
            leaf_room(vm),
        )
    };
    let start = *program.entries.get(pc as usize)?;
    if start == 0 || (start & EXIT != 0 && resume.is_none()) {
        return None;
    }
    let entry = program.code.entry();
    let target = program.code.address(start & !EXIT);
    let regs = vm.stack.stack[rp as usize..].as_mut_ptr();
    boa_gc::native_mutation();
    let mut run = direct::Run {
        base: std::ptr::null_mut(),
        len: 0,
        cap: 0,
        limit: vm.runtime_limits.stack_size_limit().min(u32::MAX as usize),
        depth_limit: 0,
        acc: std::ptr::null_mut(),
        realm: std::ptr::null(),
        global: 0,
        nesting: 0,
        root_fp: 0,
        root_locator: 0,
        root_argc: 0,
        root_this: false,
        mapped_layout: 0,
        global_object: 0,
        root_iterators: std::ptr::null_mut(),
        array_next: 0,
        empty: thin_vec::ThinVec::new(),
        spare: thin_vec::ThinVec::new(),
        vm,
        stack: arrayvec::ArrayVec::new(),
        host_data,
    };
    if let Some(d) = run.vm.deferred.as_mut() {
        run.stack.extend(d.stack.drain(..));
    }
    run.refresh();
    // SAFETY: only verified bytecode boundaries have nonzero entries.
    // Every transfer validates its next code block and reloads the
    // stack base. No reference to the initial frame is used after entry.
    let result = unsafe { entry(&mut run, regs, limit, target, env, can_call) };
    run.publish();
    debug_assert_eq!(run.nesting, 0);
    let left = (result >> 32) as u32;
    if left > 1 && host::suspend(&mut run, result as u32) {
        // The outer loop charges through the call before allowing
        // re-entry. No machine stack or VM borrow crosses this point.
        let charged = limit - left + 1;
        if let Some(mut stats) = STATS.get() {
            stats.hits += 1;
            stats.steps += u64::from(charged);
            STATS.set(Some(stats));
        }
        return Some((result as u32 as usize, None, charged));
    }
    if !run.stack.is_empty() {
        if STATS.get().is_some() {
            let key = if (result >> 32) == 0 {
                256
            } else {
                run.stack
                    .last()
                    .unwrap()
                    .code
                    .bytecode
                    .bytes
                    .get(result as u32 as usize)
                    .map_or(256, |&op| op as usize)
            };
            REBUILT.with(|v| v[key].set(v[key].get() + run.stack.len() as u64));
        }
        run.materialize();
    }
    drop(run);
    let pc = result as u32;
    let charged = limit - left;
    let frame = vm.frames.last_mut().expect("native frame");
    frame.pc = pc;
    let next = frame
        .code_block
        .bytecode
        .bytes
        .get(pc as usize)
        .copied()
        .map(Opcode::decode);
    if charged != 0
        && let Some(mut stats) = STATS.get()
    {
        stats.hits += 1;
        stats.steps += u64::from(charged);
        STATS.set(Some(stats));
    }
    // Return directly to the local call trampoline. For all other misses
    // preserve the interpreter's fused reductions, proxy and wide paths.
    if left == 0
        || (next == Some(Opcode::GetPropertyByName)
            && frame
                .code_block
                .bytecode
                .bytes
                .get(pc as usize + 3)
                .filter(|&&idx| idx < 254)
                .and_then(|&idx| frame.code_block.ic.get(usize::from(idx)))
                .is_some_and(|ic| ic.has_getter.get()))
        || matches!(
            next,
            Some(Opcode::SetAccumulator | Opcode::CheckReturn | Opcode::Call)
        )
    {
        return Some((pc as usize, next, charged));
    }
    let (pc, next, extra) = vm.local_frame(left);
    Some((pc, next, charged + extra))
}

const EXIT: u32 = 1 << 31;

type Env = *const crate::environments::DeclarativeEnvironment;

fn environment(frame: &super::CallFrame) -> Env {
    outer(&frame.environments)
}

fn outer(env: &crate::environments::EnvironmentStack) -> Env {
    env.last()
        .and_then(crate::environments::Environment::as_declarative)
        .map_or(std::ptr::null(), |env| std::ptr::from_ref(&**env))
}
// A fused two-argument call would push this, the method and two values.
fn leaf_room(vm: &Vm) -> u32 {
    u32::from(
        (vm.frames.len() - 1).saturating_add(vm.host_call_depth)
            < vm.runtime_limits.recursion_limit()
            && vm.stack.stack.len().saturating_add(4) < vm.runtime_limits.stack_size_limit(),
    )
}

type Entry =
    unsafe extern "C" fn(*mut direct::Run<'_>, *mut JsValue, u32, *const u8, Env, u32) -> u64;

#[cfg(test)]
mod tests;

// One immutable string prefix per for-in site. Never retain the shape,
// receiver or prototype here. The iterator owns the original shared shape
// and its cursor, so an IC replacement can always resume ordinary iteration.
#[derive(Debug, Default)]
#[repr(C)]
struct Enumeration {
    layout: u32,
    epoch: u64,
    keys: thin_vec::ThinVec<JsValue>,
}

impl Enumeration {
    fn prepare(&mut self, record: &mut crate::builtins::iterable::IteratorRecord) {
        use crate::object::PROTOTYPE_EPOCH;
        let object = &record.iterator;
        if !object.is_ordinary() {
            return;
        }
        let Ok(data) = object.try_borrow() else {
            return;
        };
        let Some(shape) = data.shape().shared() else {
            return;
        };
        let id = shape.layout_id();
        if id == 0 || data.properties().index_property_keys().next().is_some() {
            return;
        }
        if id != self.layout {
            self.layout = 0;
            self.epoch = 0;
            self.keys.clear();
            let mut cursor = 0;
            loop {
                let old = cursor;
                match shape.next_string(&mut cursor) {
                    Ok(Some(key)) if cursor == old + 1 && cursor <= 64 => {
                        self.keys.push(key.into())
                    }
                    Ok(None) if cursor == old => break,
                    _ => return,
                }
            }
            self.layout = id;
        }
        // Only cache a terminal, empty prototype chain. Ordinary writes
        // to a watched prototype revoke the epoch. A miss resumes at the
        // exact current cursor and rechecks inherited properties.
        let epoch = PROTOTYPE_EPOCH.get();
        if epoch != self.epoch && epoch != u64::MAX {
            self.epoch = 0;
            if let Some(proto) = data.shape().shared_prototype() {
                if !proto.is_ordinary() {
                    return;
                }
                let Ok(proto) = proto.try_borrow() else {
                    return;
                };
                if proto.shape().prototype().is_some()
                    || proto.properties().index_property_keys().next().is_some()
                    || proto.shape().has_enumerable_string()
                {
                    return;
                }
                proto.watched.set(true);
            }
            self.epoch = epoch;
        }
        record.enumeration.first = Some(shape.clone());
        record.enumeration.native_layout = id;
    }
}
