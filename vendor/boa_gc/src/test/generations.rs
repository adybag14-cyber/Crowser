use crate::{
    BOA_GC, Collector, Ephemeron, Finalize, Gc, GcRefCell, Trace, WeakGc, WeakMap, force_collect,
    managed_heap_bytes,
};
use std::cell::{Cell, RefCell};

fn minor() {
    BOA_GC.with_borrow_mut(Collector::minor);
}

#[test]
fn promoted_edges_are_roots_even_during_a_mutable_loan() {
    let old = Gc::new(GcRefCell::new(Vec::new()));
    minor();
    let child = Gc::new(123);
    let weak = WeakGc::new(&child);
    {
        let mut guard = old.borrow_mut();
        guard.push(child);
        minor();
        assert_eq!(*weak.upgrade().unwrap(), 123);
        guard.push(Gc::new(456));
    }
    minor();
    assert_eq!(*old.borrow()[1], 456);
    old.borrow_mut().clear();
    minor();
    assert!(weak.upgrade().is_some());
    force_collect();
    assert!(weak.upgrade().is_none());
    drop((old, weak));
    force_collect();
    assert_eq!(managed_heap_bytes(), (0, 0));
}

#[test]
fn old_weak_map_keeps_only_values_with_live_keys() {
    let mut map = WeakMap::new();
    let old = Gc::new(1);
    minor();
    let key = Gc::new(2);
    let live = Gc::new(3);
    let weak = WeakGc::new(&live);
    let dead = Gc::new(4);
    let expired = WeakGc::new(&dead);
    map.insert(&old, live);
    map.insert(&key, dead);
    drop(key);
    minor();
    assert_eq!(*weak.upgrade().unwrap(), 3);
    assert!(expired.upgrade().is_none());
    assert!(map.contains_key(&old));
    drop(old);
    force_collect();
    assert!(weak.upgrade().is_none());
}

#[test]
fn ephemeron_fixpoint_spans_generations() {
    let old = Gc::new(1);
    minor();
    let middle = Gc::new(2);
    let end = Gc::new(3);
    let last = Ephemeron::new(&middle, end);
    let first = Ephemeron::new(&old, middle);
    minor();
    assert_eq!(**last.value().unwrap(), 3);
    drop(old);
    force_collect();
    assert!(!first.has_value());
    assert!(!last.has_value());
}

thread_local! {
    static SAVED:RefCell<Option<Gc<Cycle>>> = const {RefCell::new(None)};
}
#[derive(Trace)]
struct Cycle {
    link: GcRefCell<Option<Gc<Cycle>>>,
    #[unsafe_ignore_trace]
    once: Cell<bool>,
}
impl Finalize for Cycle {
    fn finalize(&self) {
        if !self.once.replace(true) {
            SAVED.set(self.link.borrow().clone());
        }
    }
}

#[test]
fn resurrected_cycle_keeps_its_internal_handles() {
    let node = Gc::new(Cycle {
        link: GcRefCell::new(None),
        once: Cell::new(false),
    });
    *node.link.borrow_mut() = Some(node.clone());
    drop(node);
    minor();
    force_collect();
    let root = SAVED.take().unwrap();
    assert!(Gc::ptr_eq(&root, root.link.borrow().as_ref().unwrap()));
    drop(root);
    force_collect();
    assert_eq!(managed_heap_bytes(), (0, 0));
}

thread_local! {
    static MOVED:RefCell<Option<Gc<u32>>> = const {RefCell::new(None)};
}

#[derive(Trace)]
struct MoveOnFinalize(GcRefCell<Option<Gc<u32>>>);
impl Finalize for MoveOnFinalize {
    fn finalize(&self) {
        MOVED.set(self.0.borrow_mut().take());
    }
}

#[test]
fn move_from_finalizer_recounts_incoming_edges() {
    drop(Gc::new(MoveOnFinalize(GcRefCell::new(Some(Gc::new(42))))));
    minor();
    force_collect();
    assert_eq!(*MOVED.take().unwrap(), 42);
    force_collect();
    assert_eq!(managed_heap_bytes(), (0, 0));
}

#[test]
fn mature_objects_are_not_retraced_by_minor_collections() {
    #[derive(Finalize)]
    struct Count;
    thread_local! { static VISITS: Cell<u32> = const {Cell::new(0)}; }
    // SAFETY: Count contains no GC edges.
    unsafe impl Trace for Count {
        unsafe fn trace(&self, _: &mut crate::Tracer) {
            VISITS.set(VISITS.get() + 1);
        }
        unsafe fn trace_non_roots(&self) {
            VISITS.set(VISITS.get() + 1);
        }
        fn run_finalizer(&self) {}
    }
    let root = Gc::new(Count);
    minor();
    let initial = VISITS.get();
    assert!(initial > 0);
    for _ in 0..24 {
        drop(Gc::new(root.clone()));
        minor();
        assert_eq!(VISITS.get(), initial);
    }
    force_collect();
    assert!(VISITS.get() > initial);
}

#[test]
#[cfg(target_pointer_width = "64")]
fn recycle_only_exclusive_unobserved_nursery_slots() {
    type Plain = [u64; 13];
    assert!(crate::slab::fits::<Plain>());
    let mut hint = None;
    let old = Gc::new([1u64; 13]);
    minor();
    let young = Gc::new([2u64; 13]);
    let shared = young.clone();
    let observed = Gc::new([3u64; 13]);
    let weak = WeakGc::new(&observed);
    let a = Gc::new([4u64; 13]);
    let address = a.inner_ptr();
    // SAFETY: every value is a plain integer array. There are no
    // outstanding loans. The collector must reject shared and weak keys.
    unsafe {
        assert!(!Gc::retire_plain(old, &mut hint));
        assert!(!Gc::retire_plain(young, &mut hint));
        assert!(!Gc::retire_plain(observed, &mut hint));
        assert!(Gc::retire_plain(a, &mut hint));
    }
    let replacement = Gc::new([5u64; 13]);
    assert_eq!(replacement.inner_ptr(), address);
    assert_eq!(weak.upgrade().unwrap()[0], 3);
    assert_eq!(shared[0], 2);
    minor();
    assert!(weak.upgrade().is_none());
    drop((replacement, weak, shared));
    force_collect();
    assert_eq!(managed_heap_bytes(), (0, 0));
    let last = Gc::new([6u64; 13]);
    // SAFETY: a last sole handle to a plain array with no loans.
    assert!(unsafe { Gc::retire_plain(last, &mut None) });
    assert_eq!(managed_heap_bytes(), (0, 0));
}
