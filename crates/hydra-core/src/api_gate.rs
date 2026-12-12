//! How many Hydra API requests are on the wire at once, and which go first.
//!
//! The API runs 3 requests per user per process and queues the rest (its
//! request-concurrency middleware); a burst of 15-19 (a game page, the
//! startup prefetch) mostly waits there, in arrival order. Here at most
//! [`MAX_IN_FLIGHT`] are sent at a time, what a screen is waiting on before
//! what was asked ahead of a visit:
//!
//! - [`Priority::Foreground`] (the default): the next free slot.
//! - [`Priority::Background`] (prefetches): at most [`MAX_BACKGROUND`] slots,
//!   and none while a foreground request waits.
//!
//! A request's priority is its thread's ([`with_priority`]); the token
//! refresh inside a request is not counted (its caller holds the slot).

use std::cell::Cell;
use std::sync::{Condvar, Mutex};

/// The API's own advice for one user across its processes.
pub const MAX_IN_FLIGHT: usize = 6;
pub const MAX_BACKGROUND: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Foreground,
    Background,
}

thread_local! {
    static PRIORITY: Cell<Priority> = const { Cell::new(Priority::Foreground) };
}

/// Runs `work` with this thread's requests at `priority`.
pub fn with_priority<R>(priority: Priority, work: impl FnOnce() -> R) -> R {
    let previous = PRIORITY.with(|p| p.replace(priority));
    let result = work();
    PRIORITY.with(|p| p.set(previous));
    result
}

pub fn priority() -> Priority {
    PRIORITY.with(Cell::get)
}

#[derive(Default)]
struct State {
    active: usize,
    background: usize,
    foreground_waiting: usize,
}

static STATE: Mutex<State> = Mutex::new(State {
    active: 0,
    background: 0,
    foreground_waiting: 0,
});
static FREED: Condvar = Condvar::new();

/// A slot, given back when dropped.
pub struct Slot(Priority);

/// Waits for a slot at this thread's priority.
pub fn acquire() -> Slot {
    let priority = priority();
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if priority == Priority::Foreground {
        state.foreground_waiting += 1;
    }
    loop {
        let free = match priority {
            Priority::Foreground => state.active < MAX_IN_FLIGHT,
            Priority::Background => {
                state.active < MAX_IN_FLIGHT
                    && state.background < MAX_BACKGROUND
                    && state.foreground_waiting == 0
            }
        };
        if free {
            break;
        }
        state = FREED.wait(state).unwrap_or_else(|e| e.into_inner());
    }
    state.active += 1;
    match priority {
        Priority::Foreground => state.foreground_waiting -= 1,
        Priority::Background => state.background += 1,
    }
    Slot(priority)
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        state.active -= 1;
        if self.0 == Priority::Background {
            state.background -= 1;
        }
        drop(state);
        FREED.notify_all();
    }
}
