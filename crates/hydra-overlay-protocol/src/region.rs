use core::ptr::NonNull;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

#[derive(Clone, Copy)]
pub(crate) struct Region {
    base: NonNull<u8>,
}

unsafe impl Send for Region {}
unsafe impl Sync for Region {}

impl Region {
    pub(crate) fn new(base: NonNull<u8>) -> Self {
        Self { base }
    }

    pub(crate) fn pointer(&self, offset: usize) -> *mut u8 {
        unsafe { self.base.as_ptr().add(offset) }
    }

    pub(crate) fn word(&self, offset: usize) -> &AtomicU32 {
        unsafe { AtomicU32::from_ptr(self.pointer(offset).cast()) }
    }

    pub(crate) fn wide(&self, offset: usize) -> &AtomicU64 {
        unsafe { AtomicU64::from_ptr(self.pointer(offset).cast()) }
    }

    pub(crate) fn load(&self, offset: usize) -> u32 {
        self.word(offset).load(Ordering::Acquire)
    }

    pub(crate) fn store(&self, offset: usize, value: u32) {
        self.word(offset).store(value, Ordering::Release);
    }

    pub(crate) fn load_wide(&self, offset: usize) -> u64 {
        self.wide(offset).load(Ordering::Acquire)
    }
}
