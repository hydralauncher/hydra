//! The game window share on Wayland, the app's half: when a game's window
//! share is asked for (a library game starts or an emulator's souvenir
//! watcher starts: souvenirs, for a subscriber with souvenirs on; the first
//! screenshot: screenshots on), when it stops (the game exits, the
//! preference turns off) and what a capture gets from it. The sessions,
//! the portal and the stream are `hydra_capture::wayland`.
//!
//! Only on a Wayland session where the app itself runs on Wayland
//! (`is_capture_backend`); X11 and XWayland keep capturing X windows.

#[cfg(target_os = "linux")]
pub use imp::*;

/// What a screenshot does about the share (`share_blocker`).
#[allow(dead_code)]
pub enum Blocker {
    /// Not granted yet: the share_pending toast.
    Pending,
    /// A failure toast kind.
    Failed(&'static str),
}

#[cfg(not(target_os = "linux"))]
mod stubs {
    #![allow(dead_code)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Reason {
        Souvenir,
        Screenshot,
    }
    pub fn is_capture_backend() -> bool {
        false
    }
    pub fn prepare(_game_key: &str, _reason: Reason) {}
    pub fn stop(_game_key: &str, _reason: Option<Reason>) {}
    pub fn stop_all(_reason: Option<Reason>) {}
}
#[cfg(not(target_os = "linux"))]
pub use stubs::*;

#[cfg(target_os = "linux")]
mod imp {
    use std::sync::{OnceLock, mpsc};
    use std::time::Duration;

    /// The share's subscription check (60_000 ms).
    const SUBSCRIPTION_CHECK: Duration = Duration::from_secs(60);

    use hydra_capture::Frame;
    pub use hydra_capture::wayland::Reason;
    use hydra_capture::wayland::{Failure, Registry, State};
    use hydra_capture::window_capture::CaptureError;
    use hydra_db::keys;
    use serde_json::Value;

    use super::Blocker;

    /// WAYLAND_SHARE_PROMPT_WAIT_MS
    const SHARE_PROMPT_WAIT: Duration = Duration::from_millis(1_500);
    /// How long a new share waits for the stream's first frame (loadeddata).
    const FIRST_FRAME_WAIT: Duration = Duration::from_secs(5);

    fn registry() -> &'static Registry {
        static REGISTRY: OnceLock<Registry> = OnceLock::new();
        REGISTRY
            .get_or_init(|| Registry::new(hydra_capture::wayland::portal_opener(FIRST_FRAME_WAIT)))
    }

    /// A Wayland session and the app on Wayland (`--x11` drops
    /// WAYLAND_DISPLAY).
    pub fn is_capture_backend() -> bool {
        hydra_capture::foreground::is_wayland_session()
            && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
    }

    /// Screenshots on, or achievement souvenirs on for a subscriber.
    fn eligible(reason: Reason) -> bool {
        let Some(service) = super::super::service() else {
            return false;
        };
        match reason {
            Reason::Screenshot => service.resolved().enabled,
            Reason::Souvenir => {
                service.has_active_subscription()
                    && service
                        .preferences()
                        .get("enableAchievementSouvenirs")
                        .and_then(Value::as_bool)
                        // souvenirs: off by default on Linux
                        .unwrap_or(false)
            }
        }
    }

    /// The share's key: the game's executable, else its key.
    fn share_key(game_key: &str) -> String {
        super::super::service()
            .and_then(|service| service.db.get_in::<Value>(keys::GAMES, game_key))
            .and_then(|game| {
                game.get("executablePath")
                    .and_then(Value::as_str)
                    .filter(|path| !path.is_empty())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| game_key.to_string())
    }

    fn prepare_now(game_key: &str, reason: Reason) {
        if !is_capture_backend() {
            return;
        }
        if reason == Reason::Souvenir
            && !super::super::service().is_some_and(|s| s.has_active_subscription())
        {
            return;
        }
        registry().prepare(game_key, &share_key(game_key), reason, &eligible);
        if registry().state(game_key) == State::Ready {
            watch_subscription(game_key);
        }
    }

    /// The share's subscription check: every 60s while it's ready, a lost
    /// subscription stops its souvenir reason. One watcher per game.
    fn watch_subscription(game_key: &str) {
        static WATCHED: OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
            OnceLock::new();
        let watched = WATCHED.get_or_init(Default::default);
        if !watched
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(game_key.to_string())
        {
            return;
        }
        let game_key = game_key.to_string();
        let _ = std::thread::Builder::new()
            .name("wayland-share-subscription".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(SUBSCRIPTION_CHECK);
                    if registry().state(&game_key) != State::Ready {
                        break;
                    }
                    if !super::super::service().is_some_and(|s| s.has_active_subscription()) {
                        stop(&game_key, Some(Reason::Souvenir));
                        break;
                    }
                }
                watched
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&game_key);
            });
    }

    /// Ask for the game's share, on a worker (the prompt can stay open as
    /// long as the user likes).
    pub fn prepare(game_key: &str, reason: Reason) {
        if !is_capture_backend() {
            return;
        }
        let game_key = game_key.to_string();
        let _ = std::thread::Builder::new()
            .name("wayland-share".into())
            .spawn(move || prepare_now(&game_key, reason));
    }

    pub fn stop(game_key: &str, reason: Option<Reason>) {
        registry().stop(game_key, reason);
    }

    pub fn stop_all(reason: Option<Reason>) {
        registry().stop_all(reason);
    }

    /// A frame for a souvenir (waits for the prompt).
    pub fn capture_frame(game_key: &str) -> Result<Frame, CaptureError> {
        registry().frame(game_key, None)
    }

    /// A frame for a screenshot (1.5s at most).
    pub fn grab_frame(game_key: &str) -> Result<Frame, CaptureError> {
        registry().frame(game_key, Some(hydra_capture::wayland::PREPARATION_WAIT))
    }

    /// A ready share passes; a pending one asks for the screenshot reason
    /// too; a failed one prompts again and waits up to 1.5s for the answer.
    /// The blocker comes with its telemetry detail (`share_<failure|state>`).
    pub fn share_blocker(game_key: &str) -> Option<(Blocker, String)> {
        if !is_capture_backend() {
            return None;
        }
        let initial = registry().state(game_key);
        match initial {
            State::Ready | State::Pending => prepare(game_key, Reason::Screenshot),
            State::Failed => {
                let (tx, rx) = mpsc::channel();
                let key = game_key.to_string();
                let _ = std::thread::Builder::new()
                    .name("wayland-share".into())
                    .spawn(move || {
                        prepare_now(&key, Reason::Screenshot);
                        let _ = tx.send(());
                    });
                let _ = rx.recv_timeout(SHARE_PROMPT_WAIT);
            }
        }
        if initial == State::Ready {
            return None;
        }
        let state = registry().state(game_key);
        if state == State::Ready {
            return None;
        }
        let failure = (state == State::Failed)
            .then(|| registry().failure(game_key))
            .flatten();
        log::debug!(
            "Screenshot hotkey ignored: window share not granted ({game_key}, {state:?}, {failure:?})"
        );
        let detail = match failure {
            Some(failure) => format!("share_{}", failure.as_str()),
            None => format!("share_{}", format!("{state:?}").to_lowercase()),
        };
        // WAYLAND_SHARE_FAILURES
        let blocker = match failure {
            Some(Failure::PortalUnavailable) => Blocker::Failed("share_unavailable"),
            Some(Failure::CaptureError) => Blocker::Failed("window_capture_failed"),
            Some(Failure::ShareCancelled) | None => Blocker::Pending,
        };
        Some((blocker, detail))
    }

    pub fn is_ready(game_key: &str) -> bool {
        registry().state(game_key) == State::Ready
    }

    pub fn has_session(game_key: &str) -> bool {
        registry().has_session(game_key)
    }

    /// The games with a session.
    #[allow(dead_code)]
    pub fn game_keys() -> Vec<String> {
        registry().game_keys()
    }
}
