//! How busy the GPU is, from the numbers that its driver keeps in macOS's
//! device registry.

use std::ffi::{CStr, c_char, c_int, c_void};

pub type Reference = *const c_void;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    /// Takes over the reference to `matching`.
    fn IOServiceGetMatchingService(port: u32, matching: Reference) -> u32;
    fn IORegistryEntryCreateCFProperty(
        entry: u32,
        key: Reference,
        allocator: Reference,
        options: u32,
    ) -> Reference;
    fn IOObjectRelease(object: u32) -> c_int;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(
        allocator: Reference,
        text: *const c_char,
        encoding: u32,
    ) -> Reference;
    fn CFDictionaryGetTypeID() -> usize;
    pub fn CFNumberGetTypeID() -> usize;
    pub fn CFGetTypeID(object: Reference) -> usize;
    pub fn CFDictionaryGetValue(dictionary: Reference, key: Reference) -> Reference;
    pub fn CFNumberGetValue(number: Reference, kind: isize, value: *mut c_void) -> u8;
    pub fn CFRelease(object: Reference);
}

const UTF_8: u32 = 0x0800_0100;
pub const SIGNED_64_BIT: isize = 4;

/// A text for the calls above, which this owns.
struct Text(Reference);

impl Text {
    fn new(text: &CStr) -> Text {
        // SAFETY: a text that ends with a zero; it is copied.
        Text(unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), UTF_8) })
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: made by `new`, and released once.
            unsafe { CFRelease(self.0) };
        }
    }
}

pub struct Gpu {
    /// 0 without one.
    service: u32,
    statistics: Text,
    busy: Text,
    memory: Text,
}

impl Gpu {
    pub fn find() -> Gpu {
        // SAFETY: the call takes over what the inner one made; 0 stands for
        // the usual port.
        let service = unsafe {
            let matching = IOServiceMatching(c"IOAccelerator".as_ptr());
            if matching.is_null() {
                0
            } else {
                IOServiceGetMatchingService(0, matching)
            }
        };
        Gpu {
            service,
            statistics: Text::new(c"PerformanceStatistics"),
            busy: Text::new(c"Device Utilization %"),
            memory: Text::new(c"In use system memory"),
        }
    }

    /// Of 100, and bytes.
    pub fn look(&self) -> (Option<f64>, Option<u64>) {
        let texts = [&self.statistics, &self.busy, &self.memory];
        if self.service == 0 || texts.iter().any(|text| text.0.is_null()) {
            return (None, None);
        }
        // SAFETY: a service and keys that this owns. The dictionary is this
        // function's, its values only live as long as it does.
        unsafe {
            let found = IORegistryEntryCreateCFProperty(
                self.service,
                self.statistics.0,
                std::ptr::null(),
                0,
            );
            if found.is_null() {
                return (None, None);
            }
            let number = |key: &Text| -> Option<i64> {
                let value = CFDictionaryGetValue(found, key.0);
                if value.is_null() || CFGetTypeID(value) != CFNumberGetTypeID() {
                    return None;
                }
                let mut number = 0_i64;
                let pointer: *mut i64 = &mut number;
                (CFNumberGetValue(value, SIGNED_64_BIT, pointer.cast()) != 0).then_some(number)
            };
            let (busy, memory) = if CFGetTypeID(found) == CFDictionaryGetTypeID() {
                (number(&self.busy), number(&self.memory))
            } else {
                (None, None)
            };
            CFRelease(found);
            (
                busy.map(|busy| busy as f64),
                memory.and_then(|memory| u64::try_from(memory).ok()),
            )
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        if self.service != 0 {
            // SAFETY: found by `find`, and released once.
            unsafe { IOObjectRelease(self.service) };
        }
    }
}
