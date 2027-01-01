//! Linux x86-64 baseline tier. The frame owns the code block throughout
//! a run. No embedded GC handles, no native JS stack, no writable code
//! after publication. A miss resumes at the unexecuted bytecode.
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
    compiled: OnceCell<Option<Program>>,
}

// A cloned CodeBlock can acquire independent caches and bytecode.
impl Clone for Tier {
    fn clone(&self) -> Self {
        Self::default()
    }
}

#[derive(Debug)]
struct Program {
    code: memory::Mapping,
    entries: Box<[u32]>,
}

#[derive(Default, Clone, Copy)]
struct Stats {
    frames: u64,
    compiled: u64,
    hits: u64,
    steps: u64,
    transfers: u64,
}

thread_local! {
    static ENABLED: Cell<bool> = Cell::new(std::env::var_os("BOA_NO_JIT").is_none());
    static STATS: Cell<Option<Stats>> = Cell::new(std::env::var_os("BOA_JIT_STATS").map(|_|Stats::default()));
}

pub(crate) fn report() {
    if let Some(s) = STATS.try_with(Cell::get).ok().flatten()
        && s.frames != 0
    {
        eprintln!(
            "JIT compiled={} hits={} frames={} steps={} transfers={}",
            s.compiled, s.hits, s.frames, s.steps, s.transfers
        );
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
        if n < 16 {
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
    let rp = frame.rp as usize;
    let regs = vm
        .stack
        .stack
        .get_mut(rp..rp + code.register_count as usize)?
        .as_mut_ptr();
    // SAFETY: only verified bytecode boundaries have nonzero entries.
    // Every transfer validates its next code block and reloads the
    // stack base. No reference to the initial frame is used after entry.
    let result = unsafe { entry(vm, regs, limit, target) };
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

type Entry = unsafe extern "C" fn(*mut Vm, *mut JsValue, u32, *const u8) -> u64;

#[cfg(test)]
mod tests;
