//! Boa's **`boa_gc`** crate implements a garbage collector.
//!
//! # Crate Overview
//! **`boa_gc`** is a mark-sweep garbage collector that implements a [`Trace`] and [`Finalize`] trait
//! for garbage collected values.
#![doc = include_str!("../ABOUT.md")]
#![doc(
    html_logo_url = "https://raw.githubusercontent.com/boa-dev/boa/main/assets/logo_black.svg",
    html_favicon_url = "https://raw.githubusercontent.com/boa-dev/boa/main/assets/logo_black.svg"
)]
#![cfg_attr(not(test), forbid(clippy::unwrap_used))]
#![allow(
    clippy::module_name_repetitions,
    clippy::redundant_pub_crate,
    clippy::let_unit_value
)]

extern crate self as boa_gc;

mod cell;
mod pointers;
mod slab;
mod trace;

pub(crate) mod internals;

use internals::{EphemeronBox, ErasedEphemeronBox, ErasedWeakMapBox, WeakMapBox};
use pointers::{NonTraceable, RawWeakMap};
use std::{
    cell::{Cell, RefCell},
    mem,
    ptr::NonNull,
};

pub use crate::trace::{Finalize, Trace, Tracer};
pub use boa_macros::{Finalize, Trace};
pub use cell::{GcRef, GcRefCell, GcRefMut};
pub use internals::GcBox;
pub use pointers::{Ephemeron, Gc, GcErased, WeakGc, WeakMap};

type GcErasedPointer = NonNull<GcBox<NonTraceable>>;
type EphemeronPointer = NonNull<dyn ErasedEphemeronBox>;
type ErasedWeakMapBoxPointer = NonNull<dyn ErasedWeakMapBox>;

thread_local!(static MUTATED: Cell<bool> = const { Cell::new(false) });
thread_local!(static GC_DROPPING: Cell<bool> = const { Cell::new(false) });
thread_local!(static BOA_GC: RefCell<BoaGc> = RefCell::new( BoaGc {
    config: GcConfig::default(),
    runtime: GcRuntimeData::default(),
    promoted: 0,
    strongs: Vec::default(),
    pages: slab::Pages::default(),
    weaks: Vec::default(),
    weak_maps: Vec::default(),
}));

// The allocation trigger is absolute, so even the batched record allocator
// has a precise budget. Limit promotion debt independently of the nursery.
const MIB: usize = 1024 * 1024;
const NURSERY: usize = 12 * MIB;
const MAJOR_FLOOR: usize = 24 * MIB;

#[derive(Debug, Clone, Copy)]
struct GcConfig {
    threshold: usize,
    major: usize,
    nursery: usize,
    floor: usize,
}

impl Default for GcConfig {
    fn default() -> Self {
        // Development comparison. The release uses the chosen constants.
        let (nursery, floor) = match std::env::var("CROWSER_DEV_HEAP").as_deref() {
            Ok("small") => (8 * MIB, 20 * MIB),
            Ok("old") => (16 * MIB, 32 * MIB),
            Ok("roomy") => (20 * MIB, 32 * MIB),
            _ => (NURSERY, MAJOR_FLOOR),
        };
        Self {
            threshold: nursery,
            major: floor,
            nursery,
            floor,
        }
    }
}

#[derive(Default, Debug, Clone, Copy)]
struct GcRuntimeData {
    collections: usize,
    bytes_allocated: usize,
}

#[derive(Debug)]
struct BoaGc {
    config: GcConfig,
    runtime: GcRuntimeData,
    // The promoted prefix stays marked between major collections.
    promoted: usize,
    strongs: Vec<GcErasedPointer>,
    pages: slab::Pages,
    weaks: Vec<EphemeronPointer>,
    weak_maps: Vec<ErasedWeakMapBoxPointer>,
}

impl BoaGc {
    fn nursery(&self) -> impl Iterator<Item = GcErasedPointer> + '_ {
        self.strongs[self.promoted..]
            .iter()
            .copied()
            .chain(self.pages.nursery())
    }
}

impl Drop for BoaGc {
    fn drop(&mut self) {
        Collector::dump(self);
    }
}

// Whether or not the thread is currently in the sweep phase of garbage collection.
// During this phase, attempts to dereference a `Gc<T>` pointer will trigger a panic.
/// `DropGuard` flags whether the Collector is currently running `Collector::sweep()` or `Collector::dump()`
///
/// While the `DropGuard` is active, all `GcBox`s must not be dereferenced or accessed as it could cause Undefined Behavior
#[derive(Debug, Clone)]
struct DropGuard;

impl DropGuard {
    fn new() -> Self {
        GC_DROPPING.with(|dropping| dropping.set(true));
        Self
    }
}

impl Drop for DropGuard {
    fn drop(&mut self) {
        GC_DROPPING.with(|dropping| dropping.set(false));
    }
}

/// Native code uses the same counted edges as a mutable cell loan.
/// If re-entered during finalization, request a recount before sweeping.
#[doc(hidden)]
#[inline]
pub fn native_mutation() {
    MUTATED.set(true);
}

/// Returns `true` if it is safe for a type to run [`Finalize::finalize`].
#[must_use]
#[inline]
pub fn finalizer_safe() -> bool {
    GC_DROPPING.with(|dropping| !dropping.get())
}

/// The Allocator handles allocation of garbage collected values.
///
/// The allocator can trigger a garbage collection.
#[derive(Debug, Clone, Copy)]
struct Allocator;

impl Allocator {
    /// Allocate a new garbage collected value to the Garbage Collector's heap.
    #[inline]
    fn alloc_gc<T: Trace>(value: GcBox<T>) -> NonNull<GcBox<T>> {
        let element_size = size_of_val::<GcBox<T>>(&value);
        BOA_GC.with(|st| {
            let mut gc = st.borrow_mut();

            Self::manage_state(&mut gc);
            if slab::fits::<T>() {
                let ptr = gc.pages.allocate(value);
                gc.runtime.bytes_allocated += element_size;
                return ptr;
            }
            // Safety: value cannot be a null pointer, since `Box` cannot return null pointers.
            let ptr = unsafe { NonNull::new_unchecked(Box::into_raw(Box::new(value))) };
            let erased: NonNull<GcBox<NonTraceable>> = ptr.cast();

            gc.strongs.push(erased);
            gc.runtime.bytes_allocated += element_size;

            ptr
        })
    }

    fn alloc_ephemeron<K: Trace + ?Sized, V: Trace>(
        value: EphemeronBox<K, V>,
    ) -> NonNull<EphemeronBox<K, V>> {
        let element_size = size_of_val::<EphemeronBox<K, V>>(&value);
        BOA_GC.with(|st| {
            let mut gc = st.borrow_mut();

            Self::manage_state(&mut gc);
            // Safety: value cannot be a null pointer, since `Box` cannot return null pointers.
            let ptr = unsafe { NonNull::new_unchecked(Box::into_raw(Box::new(value))) };
            let erased: NonNull<dyn ErasedEphemeronBox> = ptr;

            gc.weaks.push(erased);
            gc.runtime.bytes_allocated += element_size;

            ptr
        })
    }

    fn alloc_weak_map<K: Trace + ?Sized, V: Trace>() -> WeakMap<K, V> {
        let weak_map = WeakMap {
            inner: Gc::new(GcRefCell::new(RawWeakMap::new())),
        };
        let weak = WeakGc::new(&weak_map.inner);

        BOA_GC.with(|st| {
            let mut gc = st.borrow_mut();

            let weak_box = WeakMapBox { map: weak };

            // Safety: value cannot be a null pointer, since `Box` cannot return null pointers.
            let ptr = unsafe { NonNull::new_unchecked(Box::into_raw(Box::new(weak_box))) };
            let erased: ErasedWeakMapBoxPointer = ptr;

            gc.weak_maps.push(erased);

            weak_map
        })
    }

    fn manage_state(gc: &mut BoaGc) {
        if gc.runtime.bytes_allocated > gc.config.threshold {
            if gc.config.threshold.saturating_sub(gc.config.nursery) >= gc.config.major {
                Collector::collect(gc);
            } else {
                Collector::minor(gc);
            }
        }
    }
}

struct Unreachables {
    // Candidates collected during marking. Recheck the mark before finalizing.
    strong: Vec<GcErasedPointer>,
    weak: Vec<NonNull<dyn ErasedEphemeronBox>>,
}

/// This collector currently functions in four main phases
///
/// Mark -> Finalize -> Mark -> Sweep
///
/// 1. Mark nodes as reachable.
/// 2. Finalize the unreachable nodes.
/// 3. Mark again because `Finalize::finalize` can potentially resurrect dead nodes.
/// 4. Sweep and drop all dead nodes.
///
/// A better approach in a more concurrent structure may be to reorder.
///
/// Mark -> Sweep -> Finalize
struct Collector;

impl Collector {
    /// Run a collection on the full heap.
    fn collect(gc: &mut BoaGc) {
        for node in &gc.strongs[..gc.promoted] {
            // SAFETY: these are the survivors of the previous sweep.
            unsafe { node.as_ref() }.header.unmark();
        }
        gc.promoted = 0;
        gc.pages.demote();
        Self::minor(gc);
        gc.config.major = gc
            .config
            .floor
            .max(gc.runtime.bytes_allocated.saturating_mul(2));
    }

    /// A counted incoming edge is the write barrier. Subtract only handles
    /// inside nursery nodes and ephemeron values. A young target with any
    /// residual handle is reachable from Rust or an old container. This
    /// handles moves as well as clones, including writes through already
    /// open GcRefMut guards, without knowing which allocation owns a cell.
    /// Old nodes remain black, so the tracer stops at the nursery boundary.
    /// All ephemerons participate: a dead young key must clear even an old
    /// observer, and values conditional on old keys must remain reachable.
    fn minor(gc: &mut BoaGc) {
        gc.runtime.collections += 1;

        Self::trace_non_roots(gc);

        let mut tracer = Tracer::new();

        let unreachables = Self::mark_heap(&mut tracer, gc.nursery(), &gc.weaks, &gc.weak_maps);

        assert!(tracer.is_empty(), "The queue should be empty");

        // Only finalize if there are any unreachable nodes.
        if !unreachables.strong.is_empty() || !unreachables.weak.is_empty() {
            MUTATED.set(false);
            // Finalize all the unreachable nodes.
            // SAFETY: All passed pointers are valid, since we won't deallocate until `Self::sweep`.
            unsafe { Self::finalize(&unreachables) };

            // A finalizer can move (not clone) a handle out of a dead
            // cell. In this rare case, recount nursery edges and revisit
            // live sources whose outgoing edges may also have changed.
            if MUTATED.get() || !unreachables.weak.is_empty() {
                for ptr in gc.nursery() {
                    // SAFETY: sweep has not started, all boxes are live.
                    let node = unsafe { ptr.as_ref() };
                    node.reset_non_root_count();
                    if node.is_marked() {
                        // SAFETY: ptr owns this vtable and is still live.
                        unsafe { node.trace_fn()(ptr, &mut tracer) };
                    }
                }
                for ptr in &gc.weaks {
                    // SAFETY: ephemerons are retained until sweep.
                    unsafe { ptr.as_ref() }.header().reset_non_root_count();
                }
                Self::trace_non_roots(gc);
                // SAFETY: all queued edges point into the intact heap.
                unsafe { tracer.trace_until_empty() };
            }

            // Mark bits only accumulate until sweep, and the collector's
            // exclusive borrow prevents new allocations. Only the original
            // unmarked candidates can become newly reachable roots.
            Self::remark_resurrected(
                &mut tracer,
                unreachables.strong.iter().copied(),
                &gc.weaks,
                &gc.weak_maps,
            );

            // Gc::run_finalizer cannot release incoming handles: a user
            // finalizer can resurrect a cycle including its outgoing edges.
            // Visit exactly the remaining dead edges before freeing *any*
            // target. Under DropGuard their later destructors are inert.
            let mut release = Tracer::release_edges();
            for &ptr in &unreachables.strong {
                // SAFETY: all candidates remain allocated through this pass.
                let node = unsafe { ptr.as_ref() };
                if !node.is_marked() {
                    // SAFETY: the vtable belongs to this live allocation.
                    unsafe { node.trace_fn()(ptr, &mut release) };
                }
            }
        }

        // SAFETY: The head of our linked list is always valid per the invariants of our GC.
        unsafe {
            Self::sweep(
                &mut gc.strongs,
                gc.promoted,
                &mut gc.weaks,
                &mut gc.runtime.bytes_allocated,
            );
        }

        {
            let _guard = DropGuard::new();
            // SAFETY: these nodes participated in all collection phases
            // alongside boxed nodes, and cannot be accessed during sweep.
            gc.runtime.bytes_allocated -= unsafe { gc.pages.sweep(false) };
        }

        // Weak maps have to be cleared after the sweep, since the process dereferences GcBoxes.
        gc.weak_maps.retain(|w| {
            // SAFETY: The caller must ensure the validity of every node of `heap_start`.
            let node_ref = unsafe { w.as_ref() };

            if node_ref.is_live() {
                node_ref.clear_dead_entries();

                true
            } else {
                // SAFETY:
                // The `Allocator` must always ensure its start node is a valid, non-null pointer that
                // was allocated by `Box::from_raw(Box::new(..))`.
                let _unmarked_node = unsafe { Box::from_raw(w.as_ptr()) };

                false
            }
        });

        gc.promoted = gc.strongs.len();
        gc.config.threshold = gc.runtime.bytes_allocated.saturating_add(gc.config.nursery);
        gc.strongs.shrink_to(gc.promoted.saturating_mul(2));
        gc.weaks.shrink_to(gc.weaks.len().saturating_mul(2));
        gc.weak_maps.shrink_to(gc.weak_maps.len().saturating_mul(2));
    }

    fn trace_non_roots(gc: &BoaGc) {
        // Count all the handles located in GC heap.
        // Then, we can find whether there is a reference from other places, and they are the roots.
        for node in gc.nursery() {
            // SAFETY: node must be valid as this phase cannot drop any node.
            let trace_non_roots_fn = unsafe { node.as_ref() }.trace_non_roots_fn();

            // SAFETY: The function pointer is appropriate for this node type because we extract it from it's VTable.
            unsafe {
                trace_non_roots_fn(node);
            }
        }

        for eph in &gc.weaks {
            // SAFETY: node must be valid as this phase cannot drop any node.
            let eph_ref = unsafe { eph.as_ref() };
            eph_ref.trace_non_roots();
        }
    }

    /// Walk the heap and mark any nodes deemed reachable
    fn mark_heap(
        tracer: &mut Tracer,
        strongs: impl Iterator<Item = GcErasedPointer>,
        weaks: &[EphemeronPointer],
        weak_maps: &[ErasedWeakMapBoxPointer],
    ) -> Unreachables {
        // Walk the list, tracing and marking the nodes
        let mut strong_dead = Vec::new();
        let mut pending_ephemerons = Vec::new();

        // === Preliminary mark phase ===
        //
        // 0. Get the naive list of possibly dead nodes.
        for node in strongs {
            // SAFETY: node must be valid as this phase cannot drop any node.
            let node_ref = unsafe { node.as_ref() };
            if node_ref.is_rooted() {
                tracer.enqueue(node);

                // SAFETY: all nodes must be valid as this phase cannot drop any node.
                unsafe {
                    tracer.trace_until_empty();
                }
            } else if !node_ref.is_marked() {
                strong_dead.push(node);
            }
        }

        // 0.1. Early return if there are no ephemerons in the GC
        if weaks.is_empty() {
            return Unreachables {
                strong: strong_dead,
                weak: Vec::new(),
            };
        }

        // === Weak mark phase ===
        //
        //
        // 1. Get the naive list of ephemerons that are supposedly dead or their key is dead and
        // trace all the ephemerons that have roots and their keys are live. Also remove from
        // this list the ephemerons that are marked but their value is dead.
        for eph in weaks {
            // SAFETY: node must be valid as this phase cannot drop any node.
            let eph_ref = unsafe { eph.as_ref() };
            let header = eph_ref.header();
            if header.is_rooted() {
                header.mark();
            }
            // SAFETY: the garbage collector ensures `eph_ref` always points to valid data.
            if unsafe { !eph_ref.trace(tracer) } {
                pending_ephemerons.push(*eph);
            }

            // SAFETY: all nodes must be valid as this phase cannot drop any node.
            unsafe {
                tracer.trace_until_empty();
            }
        }

        // 2. Trace all the weak pointers in the live weak maps to make sure they do not get swept.
        for w in weak_maps {
            // SAFETY: node must be valid as this phase cannot drop any node.
            let node_ref = unsafe { w.as_ref() };

            // SAFETY: The garbage collector ensures that all nodes are valid.
            unsafe { node_ref.trace(tracer) };

            // SAFETY: all nodes must be valid as this phase cannot drop any node.
            unsafe {
                tracer.trace_until_empty();
            }
        }

        // 3. Iterate through all pending ephemerons, removing the ones which have been successfully
        // traced. If there are no changes in the pending ephemerons list, it means that there are no
        // more reachable ephemerons from the remaining ephemeron values.
        let mut previous_len = pending_ephemerons.len();
        loop {
            pending_ephemerons.retain_mut(|eph| {
                // SAFETY: node must be valid as this phase cannot drop any node.
                let eph_ref = unsafe { eph.as_ref() };
                // SAFETY: the garbage collector ensures `eph_ref` always points to valid data.
                let is_key_marked = unsafe { !eph_ref.trace(tracer) };

                // SAFETY: all nodes must be valid as this phase cannot drop any node.
                unsafe {
                    tracer.trace_until_empty();
                }

                is_key_marked
            });

            if previous_len == pending_ephemerons.len() {
                break;
            }

            previous_len = pending_ephemerons.len();
        }

        // The remaining ephemerons are unreachable or have a dead key.
        // Filter strong candidates in the finalization pass itself.

        Unreachables {
            strong: strong_dead,
            weak: pending_ephemerons,
        }
    }

    /// Re-mark only nodes that were unmarked before finalization and became
    /// rooted (resurrected) during finalization.
    fn remark_resurrected(
        tracer: &mut Tracer,
        strongs: impl Iterator<Item = GcErasedPointer>,
        weaks: &[EphemeronPointer],
        weak_maps: &[ErasedWeakMapBoxPointer],
    ) {
        let mut any_resurrected = false;
        for node in strongs {
            // SAFETY: node must be valid as this phase cannot drop any node.
            let node_ref = unsafe { node.as_ref() };
            if !node_ref.is_marked() && node_ref.is_rooted() {
                any_resurrected = true;
                tracer.enqueue(node);
                // SAFETY: all nodes must be valid as this phase cannot drop any node.
                unsafe {
                    tracer.trace_until_empty();
                }
            }
        }
        if !any_resurrected && weaks.is_empty() {
            return;
        }
        if !weaks.is_empty() {
            let mut pending = Vec::new();
            for eph in weaks {
                let eph_ref = unsafe { eph.as_ref() };
                let header = eph_ref.header();
                if !header.is_marked() && header.is_rooted() {
                    header.mark();
                }
                if unsafe { !eph_ref.trace(tracer) } {
                    pending.push(*eph);
                }
                unsafe {
                    tracer.trace_until_empty();
                }
            }
            for w in weak_maps {
                let node_ref = unsafe { w.as_ref() };
                unsafe { node_ref.trace(tracer) };
                unsafe {
                    tracer.trace_until_empty();
                }
            }
            let mut prev = pending.len();
            loop {
                pending.retain_mut(|eph| {
                    let eph_ref = unsafe { eph.as_ref() };
                    let keep = unsafe { !eph_ref.trace(tracer) };
                    unsafe {
                        tracer.trace_until_empty();
                    }
                    keep
                });
                if prev == pending.len() {
                    break;
                }
                prev = pending.len();
            }
        }
    }

    /// # Safety
    ///
    /// Passing a `strong` or a `weak` vec with invalid pointers will result in Undefined Behaviour.
    unsafe fn finalize(unreachables: &Unreachables) {
        for &node in &unreachables.strong {
            // SAFETY: The caller must ensure all pointers inside `unreachables.strong` are valid.
            let node_ref = unsafe { node.as_ref() };
            // A later root or ephemeron may have marked this candidate.
            if node_ref.is_marked() {
                continue;
            }
            let run_finalizer_fn = node_ref.run_finalizer_fn();

            // SAFETY: The function pointer is appropriate for this node type because we extract it from it's VTable.
            unsafe {
                run_finalizer_fn(node);
            }
        }
        for node in &unreachables.weak {
            // SAFETY: The caller must ensure all pointers inside `unreachables.weak` are valid.
            let node = unsafe { node.as_ref() };
            node.finalize_and_clear();
        }
    }

    /// # Safety
    ///
    /// - Providing an invalid pointer in the `heap_start` or in any of the headers of each
    ///   node will result in Undefined Behaviour.
    /// - Providing a list of pointers that weren't allocated by `Box::into_raw(Box::new(..))`
    ///   will result in Undefined Behaviour.
    unsafe fn sweep(
        strong: &mut Vec<GcErasedPointer>,
        promoted: usize,
        weak: &mut Vec<EphemeronPointer>,
        total_allocated: &mut usize,
    ) {
        let _guard = DropGuard::new();

        strong
            .extract_if(promoted.., |node| {
                // SAFETY: The caller must ensure the validity of every node of `heap_start`.
                let node_ref = unsafe { node.as_ref() };
                if node_ref.is_marked() {
                    node_ref.reset_non_root_count();
                    false
                } else {
                    // SAFETY: The algorithm ensures only unmarked/unreachable pointers are dropped.
                    // The caller must ensure all pointers were allocated by `Box::into_raw(Box::new(..))`.
                    let drop_fn = node_ref.drop_fn();
                    let size = node_ref.size();
                    *total_allocated -= size;

                    // SAFETY: The function pointer is appropriate for this node type because we extract it from it's VTable.
                    unsafe {
                        drop_fn(*node);
                    }

                    true
                }
            })
            .for_each(drop);

        weak.retain(|eph| {
            // SAFETY: The caller must ensure the validity of every node of `heap_start`.
            let eph_ref = unsafe { eph.as_ref() };
            let header = eph_ref.header();
            if header.is_marked() {
                header.unmark();
                header.reset_non_root_count();

                true
            } else {
                // SAFETY: The algorithm ensures only unmarked/unreachable pointers are dropped.
                // The caller must ensure all pointers were allocated by `Box::into_raw(Box::new(..))`.
                let unmarked_eph = unsafe { Box::from_raw(eph.as_ptr()) };
                let unallocated_bytes = size_of_val(&*unmarked_eph);
                *total_allocated -= unallocated_bytes;

                false
            }
        });
    }

    // Clean up the heap when BoaGc is dropped
    fn dump(gc: &mut BoaGc) {
        // Weak maps have to be dropped first, since the process dereferences GcBoxes.
        // This can be done without initializing a dropguard since no GcBox's are being dropped.
        for node in mem::take(&mut gc.weak_maps) {
            // SAFETY:
            // The `Allocator` must always ensure its start node is a valid, non-null pointer that
            // was allocated by `Box::from_raw(Box::new(..))`.
            let _unmarked_node = unsafe { Box::from_raw(node.as_ptr()) };
        }

        // Not initializing a dropguard since this should only be invoked when BOA_GC is being dropped.
        let _guard = DropGuard::new();

        // SAFETY: the thread-local collector is being destroyed under
        // DropGuard and will never dereference a node again.
        unsafe { gc.pages.sweep(true) };

        for node in mem::take(&mut gc.strongs) {
            // SAFETY:
            // The `Allocator` must always ensure its start node is a valid, non-null pointer that
            // was allocated by `Box::from_raw(Box::new(..))`.
            let drop_fn = unsafe { node.as_ref() }.drop_fn();

            // SAFETY: The function pointer is appropriate for this node type because we extract it from it's VTable.
            unsafe {
                drop_fn(node);
            }
        }

        for node in mem::take(&mut gc.weaks) {
            // SAFETY:
            // The `Allocator` must always ensure its start node is a valid, non-null pointer that
            // was allocated by `Box::from_raw(Box::new(..))`.
            let _unmarked_node = unsafe { Box::from_raw(node.as_ptr()) };
        }
    }
}

/// Allocate a bounded run of uniform records under one nursery loan.
/// No callback is invoked on a miss. Both callbacks must be independent
/// of the collector. In particular they may not run JS or allocate GC
/// boxes. Each slot is accounted for before publishing its handle, even
/// if the consumer subsequently unwinds.
#[doc(hidden)]
#[inline]
pub fn try_slab_batch<T: Trace + 'static>(
    count: usize,
    mut make: impl FnMut() -> T,
    mut publish: impl FnMut(Gc<T>),
) -> bool {
    if !slab::fits::<T>() || !finalizer_safe() {
        return false;
    }
    BOA_GC.with(|state| {
        let Ok(mut gc) = state.try_borrow_mut() else {
            return false;
        };
        let size = size_of::<GcBox<T>>();
        if count
            > gc.config
                .threshold
                .saturating_sub(gc.runtime.bytes_allocated)
                / size
        {
            return false;
        }
        for _ in 0..count {
            let inner_ptr = gc.pages.allocate(GcBox::new(make()));
            gc.runtime.bytes_allocated += size;
            publish(Gc {
                inner_ptr,
                marker: std::marker::PhantomData,
            });
        }
        true
    })
}

/// Number of additional boxes of this type that fit before an automatic
/// collection. This is a scheduling hint for short allocation batches.
/// Any other GC allocation or explicit collection invalidates the estimate.
#[must_use]
pub fn allocation_budget<T: Trace + 'static>() -> usize {
    BOA_GC.with(|state| {
        let gc = state.borrow();
        gc.config
            .threshold
            .saturating_sub(gc.runtime.bytes_allocated)
            / size_of::<GcBox<T>>()
    })
}

// Overflow pages are externally owned, so they count toward resident
// tracking but never change the GC allocation budget or mark set.
thread_local! {static BUFFER_BYTES: Cell<usize> = const {Cell::new(0)};}

#[doc(hidden)]
#[derive(Debug)]
pub struct BufferCharge(usize, std::marker::PhantomData<std::rc::Rc<()>>);

impl BufferCharge {
    #[must_use]
    pub fn new(bytes: usize) -> Self {
        BUFFER_BYTES.set(BUFFER_BYTES.get() + bytes);
        Self(bytes, std::marker::PhantomData)
    }
}

impl Drop for BufferCharge {
    fn drop(&mut self) {
        BUFFER_BYTES.set(BUFFER_BYTES.get() - self.0);
    }
}

/// Bytes held in the current thread's managed boxes and the capacity
/// of their tracking arrays and registered property buffer pages.
#[must_use]
pub fn managed_heap_bytes() -> (usize, usize) {
    BOA_GC.with(|state| {
        let gc = state.borrow();
        let managed = gc.runtime.bytes_allocated;
        let tracking = BUFFER_BYTES.get()
            + gc.pages.overhead()
            + gc.strongs.capacity() * size_of::<GcErasedPointer>()
            + gc.weaks.capacity() * size_of::<EphemeronPointer>()
            + gc.weak_maps.capacity() * size_of::<ErasedWeakMapBoxPointer>();
        (managed, managed.saturating_add(tracking))
    })
}

/// After a document is discarded, the next GC trigger should reflect
/// the remaining live realms instead of the largest previous document.
/// This must run outside script execution, after dropping the old roots.
pub fn collect_after_discard() {
    BOA_GC.with(|state| {
        let Ok(mut gc) = state.try_borrow_mut() else {
            return;
        };
        if gc.runtime.bytes_allocated == 0 {
            return;
        }
        Collector::collect(&mut gc);
    });
}

/// Forcefully runs a garbage collection of all inaccessible nodes.
pub fn force_collect() {
    BOA_GC.with(|current| {
        let mut gc = current.borrow_mut();

        if gc.runtime.bytes_allocated > 0 {
            Collector::collect(&mut gc);
        }
    });
}

#[cfg(test)]
mod test;

/// Returns `true` is any weak maps are currently allocated.
#[cfg(test)]
#[must_use]
pub fn has_weak_maps() -> bool {
    BOA_GC.with(|current| {
        let gc = current.borrow();

        !gc.weak_maps.is_empty()
    })
}
