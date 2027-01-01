//! The internal import table is a weak cache, not a script-visible WeakRef.
//! Constructing or reading every cache entry with the page context retains
//! every visited proxy until the entire synchronous script has returned.
//! Give these two intrinsic calls a private kept-objects list. Script's own
//! WeakRefs and the page's microtask checkpoint remain untouched.
use super::*;

thread_local! {
    static CACHE: RefCell<Context> = RefCell::new(Context::default());
    static IMPORTS: Cell<usize> = const { Cell::new(0) };
}

pub(super) fn install(ctx: &mut Context) {
    const KEY: &str = "[[FrameWeakCache]]";
    let rt = runtime(ctx);
    if rt.builtins.borrow().contains_key(KEY) {
        return;
    }
    let Some((ctor, deref)) = rt.weak_ref.borrow().clone() else {
        return;
    };
    let create = NativeFunction::from_copy_closure_with_captures(
        |_, args, ctor, _| {
            // A large page may otherwise go a whole lease-table's worth
            // of allocations before reaching Boa's heap-size threshold.
            // Let dead imports release their leases before the hard limit.
            IMPORTS.with(|count| {
                count.set(count.get() + 1);
                if count.get() >= 4096 {
                    count.set(0);
                    boa_gc::force_collect();
                }
            });
            CACHE.with_borrow_mut(|cx| {
                let result = ctor.construct(args, None, cx);
                cx.clear_kept_objects();
                result.map(JsValue::from)
            })
        },
        ctor,
    );
    let read = NativeFunction::from_copy_closure_with_captures(
        |this, _, deref, _| {
            CACHE.with_borrow_mut(|cx| {
                let result = deref.call(this, &[], cx);
                cx.clear_kept_objects();
                result
            })
        },
        deref,
    );
    *rt.weak_ref.borrow_mut() = Some((
        function(ctx, create, "WeakRef", 1, true),
        function(ctx, read, "deref", 0, false),
    ));
    rt.builtins.borrow_mut().insert(KEY, true.into());
}
