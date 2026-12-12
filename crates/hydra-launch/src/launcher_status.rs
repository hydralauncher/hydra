//! The statuses the game launcher window shows, sent from the launch code
//! (the app installs the sink that forwards them), and umu's preparation
//! statuses.

use std::sync::{Arc, OnceLock};

/// Where the statuses go (the game launcher window).
pub trait Sink: Send + Sync {
    /// A game's status, with an optional detail.
    fn status(&self, key: &str, status: &str, detail: Option<String>);
    /// Whether the launcher window already detected the game.
    fn game_detected(&self, key: &str) -> bool;
}

static SINK: OnceLock<Arc<dyn Sink>> = OnceLock::new();

pub fn install(sink: Arc<dyn Sink>) {
    let _ = SINK.set(sink);
}

pub fn send(key: &str, status: &str, detail: Option<String>) {
    if let Some(sink) = SINK.get() {
        sink.status(key, status, detail);
    }
}

pub fn game_detected(key: &str) -> bool {
    SINK.get().is_some_and(|s| s.game_detected(key))
}

/// Where umu's compatibility layer preparation stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UmuStatus {
    /// Preparing the compatibility layer (umu's progress line, if any).
    Progress(Option<String>),
    Ready,
    Failed(String),
}

/// Sends umu's status; progress stops once the game is detected.
pub fn report_umu(key: &str, status: UmuStatus) {
    match status {
        UmuStatus::Progress(message) => {
            if !game_detected(key) {
                send(key, "preparing_compatibility_layer", message);
            }
        }
        UmuStatus::Failed(message) => send(key, "compatibility_layer_failed", Some(message)),
        UmuStatus::Ready => send(key, "compatibility_layer_ready", None),
    }
}
