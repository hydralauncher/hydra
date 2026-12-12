//! The per-game request queue and the auth scope its callers carry.
//!
//! Hydra's writes for one game (registering it, tracking its playtime, the
//! manual playtime change and reset, the library upload's chunks) go out one
//! after the other, in the order they were asked for, and only while the
//! account they were asked for is still the signed-in one.

use std::collections::{HashMap, VecDeque};
use std::sync::{Condvar, LazyLock, Mutex};
use std::time::Duration;

use crate::api::{ApiError, HydraApi};

pub const TIMEOUT: Duration = Duration::from_secs(20);

/// The account changed before the queued task's turn came, so it never ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextChanged;

impl std::fmt::Display for ContextChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("library-context-changed")
    }
}

impl std::error::Error for ContextChanged {}

/// The account a write was asked for. Every sign-in and sign-out bumps
/// `HydraApi`'s generation, so a captured generation is current exactly
/// while the same session (or the same signed-out state) lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthScope(u64);

impl AuthScope {
    /// The account signed in now (or the signed-out state).
    pub fn capture(api: &HydraApi) -> Self {
        AuthScope(api.auth_generation())
    }

    pub fn is_current(self, api: &HydraApi) -> bool {
        api.is_generation_current(self.0)
    }

    /// A request in this scope: refused (`ApiError::NotLoggedIn`) when the
    /// account changed before it went out, and its answer dropped when the
    /// account changed while it was out.
    pub fn request<T>(
        self,
        api: &HydraApi,
        send: impl FnOnce() -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        if !self.is_current(api) {
            return Err(ApiError::NotLoggedIn);
        }
        let result = send();
        if !self.is_current(api) {
            return Err(ApiError::NotLoggedIn);
        }
        result
    }
}

#[derive(Default)]
struct State {
    next: u64,
    /// Per game key, the tickets waiting or running, oldest first.
    tails: HashMap<String, VecDeque<u64>>,
}

/// A task waits for every earlier task that shares one of its keys. Tickets
/// join all their keys' lines at once, in one order, so the oldest waiting
/// ticket is always first everywhere it waits and the lines can't deadlock.
#[derive(Default)]
pub struct GameRequestQueue {
    state: Mutex<State>,
    turn: Condvar,
}

struct Ticket<'a> {
    queue: &'a GameRequestQueue,
    id: u64,
    keys: Vec<String>,
}

impl Drop for Ticket<'_> {
    // The tail settles whether the task finished, failed, panicked or
    // never ran.
    fn drop(&mut self) {
        let mut state = self.queue.lock();
        for key in &self.keys {
            if let Some(line) = state.tails.get_mut(key) {
                line.retain(|id| *id != self.id);
                if line.is_empty() {
                    state.tails.remove(key);
                }
            }
        }
        drop(state);
        self.queue.turn.notify_all();
    }
}

impl GameRequestQueue {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Blocks until the earlier tasks on these keys settled, then runs
    /// `task` unless `current()` turned false meanwhile. Call it from a
    /// worker thread, and never from inside another task on the same keys.
    pub fn run<R>(
        &self,
        keys: &[&str],
        current: impl Fn() -> bool,
        task: impl FnOnce() -> R,
    ) -> Result<R, ContextChanged> {
        let mut unique: Vec<String> = Vec::with_capacity(keys.len());
        for key in keys {
            if !unique.iter().any(|k| k == key) {
                unique.push((*key).to_string());
            }
        }
        let mut state = self.lock();
        state.next += 1;
        let id = state.next;
        for key in &unique {
            state.tails.entry(key.clone()).or_default().push_back(id);
        }
        let ticket = Ticket {
            queue: self,
            id,
            keys: unique,
        };
        while !ticket
            .keys
            .iter()
            .all(|key| state.tails.get(key).and_then(|l| l.front()) == Some(&id))
        {
            state = self.turn.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        drop(state);
        if !current() {
            return Err(ContextChanged);
        }
        let result = task();
        drop(ticket);
        Ok(result)
    }

    /// Keys with a task waiting or running (tests).
    pub fn pending(&self) -> usize {
        self.lock().tails.len()
    }
}

/// The app's one queue.
pub fn queue() -> &'static GameRequestQueue {
    static QUEUE: LazyLock<GameRequestQueue> = LazyLock::new(GameRequestQueue::new);
    &QUEUE
}
