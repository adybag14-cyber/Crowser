//! Exact-size, non-moving pages for frequently allocated GC boxes.
//! Page metadata lives separately so moving it never moves a GC node.
//! The collector is the only owner. Holes are reused before adding a
//! page, and every sweep releases all completely empty pages.
use crate::{GcBox, GcErasedPointer, Trace};
use std::{mem::MaybeUninit, ptr::NonNull};

// 64-bit NaN-boxed ordinary objects, environments, mapped arguments
// and functions (with or without a native identity). Class selection depends only on layout,
// including when the original concrete type is dropped via its vtable.
const SIZES: [usize; 5] = [120, 144, 152, 200, 208];

const fn class<T: Trace + 'static>() -> Option<usize> {
    if align_of::<GcBox<T>>() <= align_of::<u64>() {
        let mut i = 0;
        while i < SIZES.len() {
            if size_of::<GcBox<T>>() == SIZES[i] {
                return Some(i);
            }
            i += 1;
        }
    }
    None
}

pub(super) const fn fits<T: Trace + 'static>() -> bool {
    class::<T>().is_some()
}

#[derive(Debug)]
struct Page {
    base: NonNull<[MaybeUninit<u64>]>,
    occupied: u64,
    // Snapshot at the last sweep. Allocation only bumps occupied.
    old: u64,
}

impl Page {
    fn new(size: usize) -> Self {
        // 64 slots, each holding size / 8 words.
        Self {
            base: NonNull::new(Box::into_raw(Box::<[u64]>::new_uninit_slice(size * 8)))
                .expect("non-null Box"),
            occupied: 0,
            old: 0,
        }
    }

    fn slot_size(&self) -> usize {
        self.base.len() / 8
    }

    fn slot(&self, index: u32) -> GcErasedPointer {
        debug_assert!(index < u64::BITS);
        // SAFETY: base points to a live array of 64 slots. Only the
        // occupied bits may be read, and allocation writes a vacant bit.
        unsafe {
            self.base
                .cast::<u8>()
                .add(index as usize * self.slot_size())
                .cast()
        }
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        // SAFETY: new transferred exclusive ownership of the array.
        // The collector drops individual typed values before releasing
        // the page. The backing array itself has no destructor.
        unsafe { drop(Box::from_raw(self.base.as_ptr())) };
    }
}

#[derive(Debug, Default)]
pub(super) struct Pages {
    pools: [Pool; SIZES.len()],
}

impl Pages {
    #[inline]
    pub(super) fn allocate<T: Trace>(&mut self, value: GcBox<T>) -> NonNull<GcBox<T>> {
        self.pools[class::<T>().expect("slab class")].allocate(value)
    }

    pub(super) fn retire<T: Trace>(
        &mut self,
        ptr: NonNull<GcBox<T>>,
        cursor: &mut Option<usize>,
    ) -> bool {
        self.pools[class::<T>().expect("slab class")].retire(ptr.cast(), cursor)
    }

    pub(super) fn demote(&mut self) {
        for pool in &mut self.pools {
            pool.demote();
        }
    }

    pub(super) fn nursery(&self) -> impl Iterator<Item = GcErasedPointer> + '_ {
        self.pools.iter().flat_map(Pool::nursery)
    }

    /// # Safety
    /// Each pool must be ready to sweep under the collector's DropGuard.
    pub(super) unsafe fn sweep(&mut self, discard_all: bool) -> usize {
        // SAFETY: all classes participated in the same mark/finalization cycle.
        self.pools
            .iter_mut()
            .map(|p| unsafe { p.sweep(discard_all) })
            .sum()
    }

    pub(super) fn overhead(&self) -> usize {
        self.pools.iter().map(Pool::overhead).sum()
    }
}

#[derive(Debug, Default)]
struct Pool {
    pages: Vec<Page>,
    // First page that may have holes. At most one linear scan per GC.
    next: usize,
}

impl Pool {
    #[inline]
    fn allocate<T: Trace>(&mut self, value: GcBox<T>) -> NonNull<GcBox<T>> {
        debug_assert!(fits::<T>());
        while self.next < self.pages.len() && self.pages[self.next].occupied == u64::MAX {
            self.next += 1;
        }
        if self.next == self.pages.len() {
            self.pages.push(Page::new(size_of::<GcBox<T>>()));
        }
        let page = &mut self.pages[self.next];
        let index = page.occupied.trailing_ones();
        let ptr = page.slot(index).cast::<GcBox<T>>();
        // SAFETY: fits checked size and alignment, and the first zero
        // bit identifies a slot with no live node or outstanding handle.
        unsafe { ptr.write(value) };
        // Set the lowest free bit, preserving holes above the cursor.
        // On fresh pages the result is the next contiguous prefix.
        page.occupied |= page.occupied + 1;
        ptr
    }

    /// Return a uniquely owned nursery slot to the allocation cursor.
    /// A dense vector normally consumes pages in order. Locate the first
    /// page once, then probe only that page and its successor. A miss
    /// simply leaves the box in the ordinary mark/sweep population.
    fn retire(&mut self, ptr: GcErasedPointer, cursor: &mut Option<usize>) -> bool {
        let offset = |page: &Page| ptr.addr().get().wrapping_sub(page.base.addr().get());
        let Some(i) = cursor.or_else(|| {
            self.pages
                .iter()
                .position(|p| offset(p) < p.slot_size() * 64)
        }) else {
            return false;
        };
        let Some(page) = self.pages.get(i) else {
            return false;
        };
        let i = i + usize::from(offset(page) >= page.slot_size() * 64);
        let Some(page) = self.pages.get_mut(i) else {
            return false;
        };
        let byte = offset(page);
        if byte >= page.slot_size() * 64 || !byte.is_multiple_of(page.slot_size()) {
            return false;
        }
        *cursor = Some(i);
        let bit = 1u64 << (byte / page.slot_size());
        if (page.occupied & !page.old) & bit == 0 {
            return false;
        }
        page.occupied &= !bit;
        self.next = self.next.min(i);
        true
    }

    fn demote(&mut self) {
        for page in &mut self.pages {
            let mut old = page.old;
            while old != 0 {
                // SAFETY: every set bit in old identifies a live allocation.
                unsafe { page.slot(old.trailing_zeros()).as_ref() }
                    .header
                    .unmark();
                old &= old - 1;
            }
            page.old = 0;
        }
    }

    fn nursery(&self) -> impl Iterator<Item = GcErasedPointer> + '_ {
        self.pages.iter().flat_map(|page| {
            let mut bits = page.occupied & !page.old;
            std::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let node = page.slot(bits.trailing_zeros());
                bits &= bits - 1;
                Some(node)
            })
        })
    }

    /// # Safety
    /// Must run under DropGuard after finalization and re-marking, or
    /// during thread teardown with no further users of any GC node.
    unsafe fn sweep(&mut self, discard_all: bool) -> usize {
        self.next = 0;
        let mut freed = 0;
        self.pages.retain_mut(|page| {
            let mut bits = if discard_all {
                page.occupied
            } else {
                page.occupied & !page.old
            };
            while bits != 0 {
                let index = bits.trailing_zeros();
                bits &= bits - 1;
                let node = page.slot(index);
                // SAFETY: this bit is occupied until cleared below.
                let data = unsafe { node.as_ref() };
                if !discard_all && data.is_marked() {
                    data.reset_non_root_count();
                } else {
                    let drop_node = data.drop_fn();
                    page.occupied &= !(1 << index);
                    freed += page.slot_size();
                    // SAFETY: the node is dead. Its vtable drops the
                    // original type in place without freeing the slot.
                    unsafe { drop_node(node) };
                }
            }
            page.old = page.occupied;
            page.occupied != 0
        });
        self.pages.shrink_to(self.pages.len().saturating_mul(2));
        freed
    }

    fn overhead(&self) -> usize {
        self.pages.capacity() * size_of::<Page>()
            + self
                .pages
                .iter()
                .map(|p| p.occupied.count_zeros() as usize * p.slot_size())
                .sum::<usize>()
    }
}

#[cfg(all(test, target_pointer_width = "64"))]
mod tests {
    use super::*;
    use crate::{BOA_GC, Finalize, Gc, GcRefCell, WeakGc, force_collect, managed_heap_bytes};
    use std::{cell::Cell, rc::Rc};

    #[derive(Trace, Finalize)]
    struct Node {
        link: GcRefCell<Option<Gc<Node>>>,
        value: Gc<u32>,
        #[unsafe_ignore_trace]
        _padding: [u64; 10],
    }

    fn node(value: u32) -> Gc<Node> {
        Gc::new(Node {
            link: GcRefCell::new(None),
            value: Gc::new(value),
            _padding: [0; 10],
        })
    }

    #[test]
    fn bounded_batch_accounts_for_each_published_slot() {
        let root = Gc::new(123);
        let before = crate::managed_heap_bytes().0;
        let mut nodes = Vec::new();
        let mut make = || Node {
            link: GcRefCell::new(None),
            value: root.clone(),
            _padding: [0; 10],
        };
        assert!(!crate::try_slab_batch(usize::MAX, &mut make, |n| nodes.push(n)));
        assert!(nodes.is_empty());
        assert!(crate::try_slab_batch(129, make, |n| nodes.push(n)));
        assert_eq!(crate::managed_heap_bytes().0, before + 129 * SIZES[0]);
        drop(root);
        force_collect();
        assert_eq!(*nodes[128].value, 123);
        drop(nodes);
        force_collect();
        assert_eq!(managed_heap_bytes(), (0, 0));
    }

    #[test]
    fn sparse_pages_reuse_holes_and_release_empty_storage() {
        assert!(fits::<Node>());
        let mut roots: Vec<_> = (0..192).map(node).collect();
        let weak = WeakGc::new(&roots[1]);
        let address = roots[1].inner_ptr();
        *roots[1].link.borrow_mut() = Some(roots[1].clone());
        *roots[0].link.borrow_mut() = Some(roots[68].clone());
        roots.truncate(1);
        let boxed = Gc::new(roots);
        force_collect();
        assert_eq!(*boxed[0].link.borrow().as_ref().unwrap().value, 68);
        assert!(weak.upgrade().is_none());
        BOA_GC.with(|gc| assert_eq!(gc.borrow().pages.pools[0].pages.len(), 2));
        let replacement = node(77);
        assert_eq!(replacement.inner_ptr(), address);
        assert!(weak.upgrade().is_none());
        drop((replacement, weak, boxed));
        force_collect();
        assert_eq!(managed_heap_bytes().0, 0);
        BOA_GC.with(|gc| assert_eq!(gc.borrow().pages.overhead(), 0));
    }

    #[test]
    fn all_layouts_reuse_vacancies_and_release_pages() {
        #[derive(Trace, Finalize)]
        struct Item<const N: usize> {
            value: Gc<u32>,
            #[unsafe_ignore_trace]
            padding: [u64; N],
        }
        fn check<const N: usize>() {
            assert!(fits::<Item<N>>());
            let values: Vec<_> = (0..130)
                .map(|i| {
                    Gc::new(Item {
                        value: Gc::new(i),
                        padding: [0u64; N],
                    })
                })
                .collect();
            let root = values[0].clone();
            let other = values[129].clone();
            let dead = WeakGc::new(&values[1]);
            let slot = values[1].inner_ptr();
            drop(values);
            force_collect();
            let fresh = Gc::new(Item {
                value: Gc::new(42),
                padding: [1u64; N],
            });
            assert_eq!(fresh.inner_ptr(), slot);
            assert!(dead.upgrade().is_none());
            assert_eq!((*root.value, *other.value, fresh.padding[0]), (0, 129, 1));
            drop((root, other, fresh, dead));
            force_collect();
            assert_eq!(managed_heap_bytes(), (0, 0));
        }
        check::<12>();
        check::<15>();
        check::<16>();
        check::<22>();
        check::<23>();
    }

    #[derive(Trace)]
    struct Counted {
        #[unsafe_ignore_trace]
        count: Rc<Cell<u32>>,
        #[unsafe_ignore_trace]
        _padding: [u64; 12],
    }

    impl Finalize for Counted {
        fn finalize(&self) {
            self.count.set(self.count.get() + 1);
        }
    }

    #[test]
    fn slab_finalizes_and_drops_each_object_once() {
        assert!(fits::<Counted>());
        let count = Rc::new(Cell::new(0));
        let values: Vec<_> = (0..129)
            .map(|_| {
                Gc::new(Counted {
                    count: count.clone(),
                    _padding: [0; 12],
                })
            })
            .collect();
        force_collect();
        assert_eq!(count.get(), 0);
        drop(values);
        force_collect();
        force_collect();
        assert_eq!(count.get(), 129);
        assert_eq!(Rc::strong_count(&count), 1);
    }
}
