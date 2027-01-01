//! Non-moving overflow buffers. A page owns 64 buffers of one capacity.
//! Each live buffer holds its page alive, even during TLS destruction.
//! Only partially occupied pages appear in the allocation lists.
use crate::JsValue;
use std::{
    alloc::{Layout, alloc, dealloc, handle_alloc_error},
    cell::{Cell, RefCell},
    ptr::{self, NonNull},
    rc::Rc,
};

thread_local! {
    static FREE: RefCell<[Vec<Rc<Page>>; 3]> = const {RefCell::new([const { Vec::new() }; 3])};
}

// Identical prefix to ThinVec for the native slot and append instructions.
// Only the initialized prefix belongs to the object and is traced by it.
#[repr(C)]
struct Header {
    len: usize,
    cap: usize,
}

struct Page {
    base: NonNull<u8>,
    stride: usize,
    _charge: boa_gc::BufferCharge,
    used: Cell<u64>,
    list_index: Cell<usize>,
}

impl Page {
    fn layout(stride: usize) -> Layout {
        Layout::from_size_align(stride * 64, align_of::<Header>()).expect("small page")
    }

    fn new(cap: usize, index: usize) -> Self {
        const { assert!(align_of::<JsValue>() <= align_of::<Header>()) };
        let stride = size_of::<Header>() + cap * size_of::<JsValue>();
        let layout = Self::layout(stride);
        // SAFETY: nonzero layout, released exactly once in Page::drop.
        let base =
            NonNull::new(unsafe { alloc(layout) }).unwrap_or_else(|| handle_alloc_error(layout));
        Self {
            base,
            stride,
            _charge: boa_gc::BufferCharge::new(layout.size() + size_of::<Self>()),
            used: Cell::new(0),
            list_index: Cell::new(index),
        }
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        debug_assert_eq!(self.used.get(), 0);
        // SAFETY: last Rc, no buffers can refer to the page.
        unsafe { dealloc(self.base.as_ptr(), Self::layout(self.stride)) };
    }
}

#[repr(C)]
pub(crate) struct Buffer {
    header: NonNull<Header>,
    page: Rc<Page>,
}

impl Buffer {
    #[inline]
    pub(super) fn new(len: usize) -> Self {
        let cap = len.max(8).next_power_of_two();
        let class = cap.trailing_zeros() as usize - 3;
        FREE.with_borrow_mut(|pools| {
            let list = &mut pools[class];
            if list.is_empty() {
                list.push(Rc::new(Page::new(cap, 0)));
            }
            let page = list.last().expect("nonempty");
            let used = page.used.get();
            let index = used.trailing_ones();
            let bit = 1u64 << index;
            page.used.set(used | bit);
            // SAFETY: index is a vacant bit, with room and alignment for
            // one header and cap values. No other Buffer owns this slot.
            let header = unsafe { page.base.add(index as usize * page.stride).cast::<Header>() };
            unsafe { header.write(Header { len: 0, cap }) };
            let page = if used | bit == u64::MAX {
                list.pop().expect("full page")
            } else {
                page.clone()
            };
            Self { header, page }
        })
    }

    pub(crate) fn bindings(len: usize) -> Self {
        debug_assert!((3..=32).contains(&len));
        let mut slots = Self::new(len);
        for _ in 0..len {
            slots.push(JsValue::undefined());
        }
        slots
    }

    #[inline]
    pub(super) fn spare(&self) -> bool {
        // SAFETY: this buffer owns the initialized header.
        let h = unsafe { self.header.as_ref() };
        h.len < h.cap
    }

    #[inline]
    pub(super) fn push(&mut self, value: JsValue) {
        // SAFETY: capacity is checked before initializing and publishing.
        unsafe {
            let h = self.header.as_mut();
            assert!(h.len < h.cap);
            self.header.add(1).cast::<JsValue>().add(h.len).write(value);
            h.len += 1;
        }
    }

    pub(super) fn remove(&mut self, index: usize) -> JsValue {
        assert!(index < self.len());
        self[index..].rotate_left(1);
        // SAFETY: index < len was checked before shortening the slice.
        unsafe {
            self.header.as_mut().len -= 1;
            self.header.add(1).cast::<JsValue>().add(self.len()).read()
        }
    }
}

impl std::ops::Deref for Buffer {
    type Target = [JsValue];
    #[inline]
    fn deref(&self) -> &[JsValue] {
        // SAFETY: the initialized prefix follows the header in this slot.
        unsafe {
            std::slice::from_raw_parts(self.header.add(1).cast().as_ptr(), self.header.as_ref().len)
        }
    }
}
impl std::ops::DerefMut for Buffer {
    #[inline]
    fn deref_mut(&mut self) -> &mut [JsValue] {
        // SAFETY: exclusive borrow of this slot, disjoint from all others.
        unsafe {
            std::slice::from_raw_parts_mut(
                self.header.add(1).cast().as_ptr(),
                self.header.as_ref().len,
            )
        }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: each initialized value is owned exactly once. Drop before
        // borrowing FREE because a value can retire another record.
        unsafe { ptr::drop_in_place(&mut **self) };
        let used = self.page.used.get();
        // Recover the slot from the page so the handle fits beside a
        // 32-bit initialization mask in a 24-byte binding record.
        let offset = self.header.as_ptr().addr() - self.page.base.as_ptr().addr();
        let bit = 1u64 << (offset / self.page.stride);
        debug_assert_ne!(used & bit, 0);
        self.page.used.set(used ^ bit);
        if used != u64::MAX && used != bit {
            return;
        }
        let _ = FREE.try_with(|pools| {
            let mut pools = pools.borrow_mut();
            // SAFETY: the header remains live until this Rc is released.
            let class = unsafe { self.header.as_ref().cap }.trailing_zeros() as usize - 3;
            let list = &mut pools[class];
            if used == u64::MAX {
                self.page.list_index.set(list.len());
                list.push(self.page.clone());
            } else {
                let i = self.page.list_index.get();
                list.swap_remove(i);
                if let Some(moved) = list.get(i) {
                    moved.list_index.set(i);
                }
                if list.is_empty() && list.capacity() > 8 {
                    *list = Vec::new();
                }
            }
        });
    }
}

impl Clone for Buffer {
    fn clone(&self) -> Self {
        let mut result = Self::new(self.len().max(8));
        for v in self.iter() {
            result.push(v.clone());
        }
        result
    }
}
impl std::fmt::Debug for Buffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

impl boa_gc::Finalize for Buffer {}

// SAFETY: the page metadata is not traced. Every initialized slot is
// exclusively owned by this buffer, including during environment growth.
unsafe impl boa_gc::Trace for Buffer {
    boa_gc::custom_trace!(this, mark, {
        for value in this.iter() {
            mark(value);
        }
    });
}
