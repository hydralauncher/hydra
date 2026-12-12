//! The cross-provider save file gate.
//!
//! Epic's save operations (its sync, the launch gate, a settings change)
//! and Hydra's (the v2 sync and conflict resolution) run one at a time,
//! since their files can overlap.
//! Re-entrant on the same thread: a task already inside the gate runs
//! straight away.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static GATE: Mutex<()> = Mutex::new(());
static ACTIVE: AtomicBool = AtomicBool::new(false);
thread_local! {
    static INSIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct Inside;

impl Drop for Inside {
    // settles even when the task panics
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::SeqCst);
        INSIDE.with(|inside| inside.set(false));
    }
}

/// Blocks until no other save file operation runs. Never wait inside it for
/// another thread that takes the gate.
pub fn with_save_gate<T>(task: impl FnOnce() -> T) -> T {
    if inside() {
        return task();
    }
    let _lock = GATE.lock().unwrap_or_else(|e| e.into_inner());
    INSIDE.with(|inside| inside.set(true));
    ACTIVE.store(true, Ordering::SeqCst);
    let _inside = Inside;
    task()
}

/// This thread is inside the gate.
pub fn inside() -> bool {
    INSIDE.with(|inside| inside.get())
}

/// A save file operation is running on some thread.
pub fn is_save_operation_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}
