//! The power save blocker's bookkeeping: the games Hydra launched through a
//! compatibility layer (umu-run, Wine, Proton through Steam) on Linux, or
//! Hydra's Wine on macOS.
//! While one of them runs, the app keeps the display awake like it does for
//! a download; the app owns the OS blocker.

use std::collections::HashSet;
use std::sync::Mutex;

static LAUNCHES: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut HashSet<String>) -> T) -> T {
    let mut guard = LAUNCHES.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashSet::new))
}

/// A game started through a compatibility layer.
pub fn mark_compatibility_launch_started(key: &str) {
    with(|set| set.insert(key.to_string()));
}

/// A game closed (from the process watcher).
pub fn mark_game_closed(key: &str) {
    with(|set| set.remove(key));
}

/// Whether one of the `running` games started through a compatibility
/// layer.
pub fn has_running_compatibility_game<'a>(running: impl IntoIterator<Item = &'a str>) -> bool {
    with(|set| running.into_iter().any(|key| set.contains(key)))
}

/// Forgets every launch.
pub fn clear() {
    with(HashSet::clear);
}
