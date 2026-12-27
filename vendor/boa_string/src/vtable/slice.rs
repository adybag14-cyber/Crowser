use crate::iter::CodePointsIter;
use crate::vtable::JsStringVTable;
use crate::{JsStr, JsString, JsStringKind};
use std::cell::{Cell, OnceCell, RefCell};
use std::process::abort;
use std::ptr::NonNull;
use std::rc::Rc;

/// A slice of an existing string.
#[repr(C)]
pub(crate) struct SliceString {
    /// Embedded `VTable` - must be the first field for vtable dispatch.
    vtable: JsStringVTable,
    storage: Storage,
    // Refcount for this string as we need to clone/drop it as well.
    refcount: Cell<usize>,
}

/// A range points into its owner. A prefix records a fixed number of
/// immutable pieces in an append-only list. No references into that list
/// escape: callers see a contiguous string owned by the prefix itself.
enum Storage {
    Range {
        owned: JsString,
        inner: JsStr<'static>,
    },
    Prefix {
        pieces: Rc<RefCell<Vec<JsString>>>,
        count: usize,
        flat: OnceCell<JsString>,
    },
}

impl SliceString {
    /// Create a new slice string given its members.
    ///
    /// # Safety
    /// The caller is responsible for ensuring start and end are safe (`start` <= `end`,
    /// `start` >= 0, `end` <= `owned.len()`).
    #[inline]
    #[must_use]
    pub(crate) unsafe fn new(owned: &JsString, start: usize, end: usize) -> Self {
        // SAFETY: invariant stated for this whole function.
        let inner = unsafe { owned.as_str().get_unchecked(start..end) };
        SliceString {
            vtable: JsStringVTable {
                clone: slice_clone,
                drop: slice_drop,
                as_str: slice_as_str,
                code_points: slice_code_points,
                refcount: slice_refcount,
                len: end - start,
                kind: JsStringKind::Slice,
            },
            storage: Storage::Range {
                owned: owned.clone(),
                // SAFETY: this inner's lifetime is tied to the owner in this same range.
                inner: unsafe { inner.as_static() },
            },
            refcount: Cell::new(1),
        }
    }

    /// Returns the owned string as a const reference.
    #[inline]
    #[must_use]
    pub(crate) fn owned(&self) -> &JsString {
        match &self.storage {
            Storage::Range { owned, .. } => owned,
            Storage::Prefix {
                pieces,
                count,
                flat,
            } => flat.get_or_init(|| JsString::from(&pieces.borrow()[..*count])),
        }
    }

    /// Keep the list flat: even an appended slice of an older prefix
    /// cannot point back into the same list or build a recursive chain.
    fn contiguous(value: &JsString) -> JsString {
        if value.kind() == JsStringKind::Slice {
            return JsString::from(value.as_str());
        }
        value.clone()
    }

    pub(crate) fn append(left: &JsString, right: &JsString) -> JsString {
        // Bound memory retained by early snapshots. Branching from an
        // older snapshot starts a new list, leaving its original immutable.
        const MAX_PIECES: usize = 2048;
        const MAX_TAIL: usize = 256 * 1024;
        let len = left
            .len()
            .checked_add(right.len())
            .unwrap_or_else(|| crate::alloc_overflow());
        let piece = Self::contiguous(right);
        let reusable = if left.kind() == JsStringKind::Slice {
            // SAFETY: only SliceString installs the Slice vtable kind.
            let view: &Self = unsafe { left.as_inner() };
            match &view.storage {
                Storage::Prefix { pieces, count, .. } if *count < MAX_PIECES => {
                    let list = pieces.borrow();
                    (list.len() == *count && len - list[0].len() <= MAX_TAIL)
                        .then(|| pieces.clone())
                }
                _ => None,
            }
        } else {
            None
        };
        let pieces =
            reusable.unwrap_or_else(|| Rc::new(RefCell::new(vec![Self::contiguous(left)])));
        let count = {
            let mut list = pieces.borrow_mut();
            list.push(piece);
            list.len()
        };
        let view = Box::new(Self {
            vtable: JsStringVTable {
                clone: slice_clone,
                drop: slice_drop,
                as_str: slice_as_str,
                code_points: slice_code_points,
                refcount: slice_refcount,
                len,
                kind: JsStringKind::Slice,
            },
            storage: Storage::Prefix {
                pieces,
                count,
                flat: OnceCell::new(),
            },
            refcount: Cell::new(1),
        });
        JsString {
            ptr: NonNull::from(Box::leak(view)).cast(),
        }
    }
}

#[inline]
pub(super) fn slice_clone(vtable: NonNull<JsStringVTable>) -> JsString {
    // SAFETY: This is part of the correct vtable which is validated on construction.
    let this: &SliceString = unsafe { vtable.cast().as_ref() };
    let Some(strong) = this.refcount.get().checked_add(1) else {
        abort();
    };
    this.refcount.set(strong);
    // SAFETY: validated the string outside this function.
    unsafe { JsString::from_ptr(vtable) }
}

#[inline]
fn slice_drop(vtable: NonNull<JsStringVTable>) {
    // SAFETY: This is part of the correct vtable which is validated on construction.
    let this: &SliceString = unsafe { vtable.cast().as_ref() };
    let Some(new) = this.refcount.get().checked_sub(1) else {
        abort();
    };
    this.refcount.set(new);
    if new != 0 {
        return;
    }

    // SAFETY: This is the last reference, so we can deallocate.
    // The vtable pointer is actually pointing to a SliceString, so cast it correctly.
    unsafe {
        drop(Box::from_raw(vtable.cast::<SliceString>().as_ptr()));
    }
}

#[inline]
fn slice_as_str(vtable: NonNull<JsStringVTable>) -> JsStr<'static> {
    // SAFETY: This is part of the correct vtable which is validated on construction.
    let this: &SliceString = unsafe { vtable.cast().as_ref() };
    match &this.storage {
        Storage::Range { inner, .. } => *inner,
        Storage::Prefix { .. } => {
            // SAFETY: OnceCell never replaces the flat allocation. It lives
            // as long as this slice. JsString::as_str narrows the lifetime
            // of this vtable result to the borrowing string, as for Range.
            unsafe { this.owned().as_str().as_static() }
        }
    }
}

#[inline]
fn slice_code_points(vtable: NonNull<JsStringVTable>) -> CodePointsIter<'static> {
    CodePointsIter::new(slice_as_str(vtable))
}

/// `VTable` function for refcount, need to return an `Option<usize>`.
#[inline]
#[allow(clippy::unnecessary_wraps)]
fn slice_refcount(vtable: NonNull<JsStringVTable>) -> Option<usize> {
    // SAFETY: This is part of the correct vtable which is validated on construction.
    let this: &SliceString = unsafe { vtable.cast().as_ref() };
    Some(this.refcount.get())
}
