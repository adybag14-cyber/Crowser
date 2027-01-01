//! Linux x86-64 inline-cache tier. The executing frame owns the code,
//! ICs and traced transition roots. Published mappings are never writable.
//! Native calls retain all roots on the VM stack. Deferred frames are
//! reconstructed before interpreter dispatch or interrupt handling.
mod direct;
mod emit;
mod helpers;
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

#[derive(Debug)]
struct Program {
    code: memory::Mapping,
    calls: Box<[direct::CallSite]>,
    keys: Box<[std::cell::RefCell<KeySlot>]>,
    entries: Box<[u32]>,
    _types: Option<Box<[JsValue; 8]>>,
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
            "JIT inline={inline} returned={returned} clean={clean} compiled={} hits={} frames={} steps={} transfers={} names={name_hits}/{names} indexed={index_hits}/{index} bindings={binding_hits}/{bindings} scalar={scalar} transitions={transitions} calls={} invokes={} constructed={} direct={} pic={} materialized={} records={} builtins={} leaves={}",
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
            s.leaves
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

pub(super) fn execute(vm: &mut Vm, limit: u32) -> Option<(usize, Option<Opcode>, u32)> {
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
    let start = *program.entries.get(frame.pc as usize)?;
    if start == 0 || start & EXIT != 0 {
        return None;
    }
    let entry = program.code.entry();
    let target = program.code.address(start);
    let env = environment(frame);
    let can_call = leaf_room(vm);
    let rp = frame.rp as usize;
    let regs = vm
        .stack
        .stack
        .get_mut(rp..rp + code.register_count as usize)?
        .as_mut_ptr();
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
        empty: thin_vec::ThinVec::new(),
        spare: thin_vec::ThinVec::new(),
        vm,
        stack: arrayvec::ArrayVec::new(),
    };
    run.refresh();
    // SAFETY: only verified bytecode boundaries have nonzero entries.
    // Every transfer validates its next code block and reloads the
    // stack base. No reference to the initial frame is used after entry.
    let result = unsafe { entry(&mut run, regs, limit, target, env, can_call) };
    run.publish();
    debug_assert_eq!(run.nesting, 0);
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
    let left = (result >> 32) as u32;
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
