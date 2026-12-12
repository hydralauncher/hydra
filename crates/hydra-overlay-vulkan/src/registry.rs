use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use ash::vk::Handle;
use parking_lot::Mutex;

pub(crate) fn dispatch_key(handle: impl Handle) -> usize {
    unsafe { *(handle.as_raw() as usize as *const usize) }
}

pub(crate) struct Registry<T> {
    entries: LazyLock<Mutex<HashMap<usize, Arc<T>>>>,
}

impl<T> Registry<T> {
    pub(crate) const fn new() -> Self {
        Self {
            entries: LazyLock::new(Default::default),
        }
    }

    pub(crate) fn insert(&self, key: usize, entry: Arc<T>) {
        self.entries.lock().insert(key, entry);
    }

    pub(crate) fn get(&self, key: usize) -> Option<Arc<T>> {
        self.entries.lock().get(&key).cloned()
    }

    pub(crate) fn remove(&self, key: usize) -> Option<Arc<T>> {
        self.entries.lock().remove(&key)
    }
}
