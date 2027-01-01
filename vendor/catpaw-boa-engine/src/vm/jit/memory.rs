//! Minimal Linux libc interface. The engine has no direct libc dependency.
use std::{cell::Cell, ffi::c_void, ptr::NonNull};

unsafe extern "C" {
    fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: i64,
    ) -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
}
const READ: i32 = 1;
const WRITE: i32 = 2;
const EXEC: i32 = 4;
const PRIVATE_ANONYMOUS: i32 = 0x02 | 0x20;
const MAX_CODE: usize = 16 * 1024 * 1024;
thread_local! { pub(super) static MAPPED:Cell<usize>=const { Cell::new(0) }; }

#[derive(Debug)]
pub(super) struct Mapping {
    base: NonNull<u8>,
    len: usize,
}

impl Mapping {
    pub(super) fn publish(bytes: &[u8]) -> Option<Self> {
        let len = bytes.len().next_multiple_of(4096);
        if len == 0 || len > MAX_CODE.saturating_sub(MAPPED.get()) {
            return None;
        }
        // SAFETY: anonymous private pages, no existing mapping is replaced.
        let ptr = unsafe {
            mmap(
                std::ptr::null_mut(),
                len,
                READ | WRITE,
                PRIVATE_ANONYMOUS,
                -1,
                0,
            )
        };
        if ptr.addr() == usize::MAX {
            return None;
        }
        let Some(base) = NonNull::new(ptr.cast::<u8>()) else {
            // SAFETY: a successful mapping at address zero is unusable in Rust.
            unsafe { munmap(ptr, len) };
            return None;
        };
        MAPPED.set(MAPPED.get() + len);
        let mapping = Self { base, len };
        // SAFETY: fresh exclusive pages cover bytes. On failure mapping
        // immediately drops. x86 has coherent instruction and data caches.
        unsafe {
            base.as_ptr()
                .copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            if mprotect(ptr, len, READ | EXEC) != 0 {
                return None;
            }
        }
        Some(mapping)
    }

    pub(super) fn entry(&self) -> super::Entry {
        // SAFETY: the only publisher emits the SysV entry stub at offset 0.
        unsafe { std::mem::transmute::<*mut u8, super::Entry>(self.base.as_ptr()) }
    }
    pub(super) fn address(&self, offset: u32) -> *const u8 {
        debug_assert!((offset as usize) < self.len);
        self.base.as_ptr().wrapping_add(offset as usize)
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: uniquely owned and no frame can still execute this mapping.
        let result = unsafe { munmap(self.base.as_ptr().cast(), self.len) };
        debug_assert_eq!(result, 0);
        let _ = MAPPED.try_with(|n| n.set(n.get() - self.len));
    }
}
