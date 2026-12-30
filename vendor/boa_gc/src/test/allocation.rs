mod miri {
    use boa_macros::{Finalize, Trace};

    use super::super::{Harness, run_test};
    use crate::{Gc, GcBox, GcRefCell, force_collect};

    #[test]
    fn gc_basic_cell_allocation() {
        run_test(|| {
            let gc_cell = Gc::new(GcRefCell::new(16_u16));

            force_collect();
            Harness::assert_collections(1);
            Harness::assert_bytes_allocated();
            assert_eq!(*gc_cell.borrow_mut(), 16);
        });
    }

    #[test]
    fn gc_basic_pointer_alloc() {
        run_test(|| {
            let gc = Gc::new(16_u8);

            force_collect();
            Harness::assert_collections(1);
            Harness::assert_bytes_allocated();
            assert_eq!(*gc, 16);

            drop(gc);
            force_collect();
            Harness::assert_collections(2);
            Harness::assert_empty_gc();
        });
    }

    #[test]
    // Takes too long to finish in miri
    #[cfg_attr(miri, ignore)]
    fn gc_recursion() {
        run_test(|| {
            #[derive(Debug, Finalize, Trace)]
            struct S {
                i: usize,
                next: Option<Gc<S>>,
            }

            const SIZE: usize = size_of::<GcBox<S>>();
            const COUNT: usize = 1_000_000;

            let mut root = Gc::new(S { i: 0, next: None });
            for i in 1..COUNT {
                root = Gc::new(S {
                    i,
                    next: Some(root),
                });
            }

            Harness::assert_bytes_allocated();
            Harness::assert_exact_bytes_allocated(SIZE * COUNT);

            drop(root);
            force_collect();
            Harness::assert_empty_gc();
        });
    }
}

#[test]
fn discard_reclaims_cycles_and_preserves_a_separate_root() {
    use crate::{Finalize, Gc, GcRefCell, Trace, collect_after_discard, managed_heap_bytes};
    #[derive(Trace, Finalize)]
    struct Link(GcRefCell<Option<Gc<Link>>>);
    let live = Gc::new(43_u32);
    let before = managed_heap_bytes().0;
    let cycle = Gc::new(Link(GcRefCell::new(None)));
    *cycle.0.borrow_mut() = Some(cycle.clone());
    let (used, total) = managed_heap_bytes();
    assert!(used > before && total >= used);
    drop(cycle);
    collect_after_discard();
    assert_eq!(managed_heap_bytes().0, before);
    assert_eq!(*live, 43);
}
