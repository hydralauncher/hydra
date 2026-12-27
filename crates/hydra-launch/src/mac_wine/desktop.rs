//! What macOS's desktop shows of the games: which process is in front, and
//! which ones have a window. Asks the system, never the game.

use std::collections::HashSet;
use std::ffi::{c_int, c_void};

use super::run_log::gpu::{
    CFDictionaryGetValue, CFGetTypeID, CFNumberGetTypeID, CFNumberGetValue, CFRelease, Reference,
    SIGNED_64_BIT,
};

#[repr(C)]
#[derive(Default)]
struct SerialNumber {
    high: u32,
    low: u32,
}

#[repr(C)]
#[derive(Default)]
struct Rectangle {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    // unlike AppKit's, this answer doesn't need a main thread that runs an
    // event loop
    fn GetFrontProcess(process: *mut SerialNumber) -> i16;
    fn GetProcessPID(process: *const SerialNumber, pid: *mut c_int) -> i32;
    fn CGWindowListCopyWindowInfo(options: u32, window: u32) -> Reference;
    fn CGRectMakeWithDictionaryRepresentation(dictionary: Reference, to: *mut Rectangle) -> u8;
    static kCGWindowOwnerPID: Reference;
    static kCGWindowNumber: Reference;
    static kCGWindowIsOnscreen: Reference;
    static kCGWindowBounds: Reference;
    static kCGWindowAlpha: Reference;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFBooleanGetTypeID() -> usize;
    fn CFBooleanGetValue(value: Reference) -> u8;
    fn CFArrayGetCount(array: Reference) -> isize;
    fn CFArrayGetValueAtIndex(array: Reference, index: isize) -> Reference;
}

/// Also windows that are minimized, hidden or on another space.
const ALL_WINDOWS: u32 = 0;
/// Smaller ones are helpers that nobody sees.
const SMALLEST: f64 = 64.0;
const DOUBLE: isize = 13;

/// The process in front, which gets the keyboard.
pub fn front() -> Option<u32> {
    let mut process = SerialNumber::default();
    let mut pid = 0;
    // SAFETY: both calls only write to what is ours.
    let found = unsafe {
        GetFrontProcess(&raw mut process) == 0
            && GetProcessPID(&raw const process, &raw mut pid) == 0
    };
    found.then(|| u32::try_from(pid).ok()).flatten()
}

/// A window that is large enough to be seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub pid: u32,
    pub number: u32,
    /// Not minimized, hidden or on another space.
    pub on_screen: bool,
}

/// The windows of all programs. None when macOS doesn't say.
pub fn windows() -> Option<Vec<Window>> {
    let mut found = Vec::new();
    // SAFETY: the list is this function's and lives until its release; the
    // values in it live as long. Types are checked before use.
    unsafe {
        let list = CGWindowListCopyWindowInfo(ALL_WINDOWS, 0);
        if list.is_null() {
            return None;
        }
        let number = |window: Reference, key: Reference| {
            let value = CFDictionaryGetValue(window, key);
            let mut number = 0_i64;
            (!value.is_null()
                && CFGetTypeID(value) == CFNumberGetTypeID()
                && CFNumberGetValue(value, SIGNED_64_BIT, (&raw mut number).cast::<c_void>()) != 0)
                .then(|| u32::try_from(number).ok())
                .flatten()
        };
        for index in 0..CFArrayGetCount(list) {
            let window = CFArrayGetValueAtIndex(list, index);
            let bounds = CFDictionaryGetValue(window, kCGWindowBounds);
            let alpha = CFDictionaryGetValue(window, kCGWindowAlpha);
            let shown = CFDictionaryGetValue(window, kCGWindowIsOnscreen);
            let mut place = Rectangle::default();
            let mut opaque = 1_f64;
            if !alpha.is_null() && CFGetTypeID(alpha) == CFNumberGetTypeID() {
                CFNumberGetValue(alpha, DOUBLE, (&raw mut opaque).cast::<c_void>());
            }
            if let (Some(pid), Some(number)) = (
                number(window, kCGWindowOwnerPID),
                number(window, kCGWindowNumber),
            ) && !bounds.is_null()
                && CGRectMakeWithDictionaryRepresentation(bounds, &raw mut place) != 0
                && place.width >= SMALLEST
                && place.height >= SMALLEST
                && opaque > 0.0
            {
                found.push(Window {
                    pid,
                    number,
                    // it isn't there for a window that isn't on the screen
                    on_screen: !shown.is_null()
                        && CFGetTypeID(shown) == CFBooleanGetTypeID()
                        && CFBooleanGetValue(shown) != 0,
                });
            }
        }
        CFRelease(list);
    }
    Some(found)
}

/// The processes that have a window. None when macOS doesn't say.
pub fn with_windows() -> Option<HashSet<u32>> {
    Some(windows()?.into_iter().map(|window| window.pid).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn asks_without_an_event_loop() {
        // whether there is a desktop depends on where the test runs
        if let Some(pid) = super::front() {
            assert!(pid > 0);
        }
        let windows = super::with_windows().unwrap_or_default();
        assert!(!windows.contains(&std::process::id()));
    }
}
