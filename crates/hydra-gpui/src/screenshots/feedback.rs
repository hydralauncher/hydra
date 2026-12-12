//! The screenshot's shutter and error sounds, and the capture toast.
//!
//! The sounds (`screenshot.mp3` / `screenshot-error.mp3`) are decoded when a
//! game starts (hydra_media::sound) and dropped 30s after the last game
//! closes.
//!
//! The toast goes to the custom achievement notification window on Windows
//! (unless `achievementCustomNotificationsEnabled` is false), with the
//! "screenshot" / "screenshot-error" variant. That window belongs to the
//! achievement notifications; it plugs in with `set_toast_presenter`. Until
//! then, and on Linux, the toast is a silent OS notification.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Mutex;
use std::time::Duration;

use hydra_i18n::Arg;
use hydra_media::sound::{self, Sound};
use serde_json::{Map, Value};

use super::service;

static CAPTURE_MP3: &[u8] = include_bytes!("../../../../resources/screenshot.mp3");
static FAILURE_MP3: &[u8] = include_bytes!("../../../../resources/screenshot-error.mp3");

/// DEFAULT_CAPTURE_SOUND_VOLUME
const DEFAULT_VOLUME: f64 = 0.15;
/// DEFAULT_TOAST_POSITION
const DEFAULT_POSITION: &str = "top-left";
/// IDLE_SOUND_WINDOW_RELEASE_MS
const IDLE_RELEASE: Duration = Duration::from_secs(30);

struct Sounds {
    capture: Sound,
    failure: Sound,
}

static SOUNDS: Mutex<Option<Sounds>> = Mutex::new(None);
static FAILED: Mutex<bool> = Mutex::new(false);
static IDLE_TOKEN: Mutex<u64> = Mutex::new(0);

/// What the toast shows.
#[derive(Clone, Debug)]
pub struct ToastContent {
    pub title: String,
    pub description: String,
    /// "screenshot" | "screenshot-error"
    pub variant: &'static str,
}

/// The custom notification window.
/// All calls happen on the UI thread.
pub trait ToastPresenter {
    /// Show the toast at `position`. Return false to fall back to an OS
    /// notification.
    fn present(&self, position: &str, toast: &ToastContent, cx: &mut gpui::App) -> bool;
    /// A game started, the window may be prepared.
    fn keep_warm(&self, _position: &str) {}
    /// Before a shadPS4 launch: the window is created now and kept until
    /// `release_warm`.
    fn hold(&self, _position: &str, _cx: &mut gpui::App) {}
    /// No game runs any more.
    fn release_warm(&self) {}
}

thread_local! {
    static PRESENTER: RefCell<Option<Rc<dyn ToastPresenter>>> = const { RefCell::new(None) };
}

/// Plugs in the custom notification window. UI thread.
pub fn set_toast_presenter(presenter: Rc<dyn ToastPresenter>) {
    PRESENTER.with(|p| *p.borrow_mut() = Some(presenter));
}

pub fn init() {}

pub(crate) fn sound_file(name: &str, bytes: &[u8]) -> Option<PathBuf> {
    let directory = std::env::temp_dir().join("hydra-native-sounds");
    std::fs::create_dir_all(&directory).ok()?;
    let path = directory.join(name);
    let current = std::fs::metadata(&path).map(|m| m.len()).ok();
    if current != Some(bytes.len() as u64) {
        std::fs::write(&path, bytes).ok()?;
    }
    Some(path)
}

fn load_sounds() -> Option<Sounds> {
    let load = |name: &str, bytes: &[u8]| {
        let path = sound_file(name, bytes)?;
        sound::load(&path)
            .map_err(|error| log::error!("Failed to load {name}: {error}"))
            .ok()
    };
    Some(Sounds {
        capture: load("screenshot.mp3", CAPTURE_MP3)?,
        failure: load("screenshot-error.mp3", FAILURE_MP3)?,
    })
}

/// A game started: the sounds and the toast window get ready.
pub fn prepare() {
    *IDLE_TOKEN.lock().unwrap_or_else(|e| e.into_inner()) += 1;
    ensure_sounds();
    let position = toast_position(&preferences());
    crate::ui_thread::invoke(move |_| {
        if uses_custom_notifications(&preferences()) {
            if let Some(presenter) = PRESENTER.with(|p| p.borrow().clone()) {
                presenter.keep_warm(&position);
            }
        }
    });
}

/// Before a launch: the sounds decoded (when capture is available) and the
/// notification window created and held (custom notifications on).
/// Blocking until the window is there, 5s at most.
pub fn hold_before_launch(capture_available: bool) {
    *IDLE_TOKEN.lock().unwrap_or_else(|e| e.into_inner()) += 1;
    if capture_available {
        ensure_sounds();
    }
    let prefs = preferences();
    if !uses_custom_notifications(&prefs) {
        return;
    }
    let position = toast_position(&prefs);
    let (ready, wait) = std::sync::mpsc::channel::<()>();
    crate::ui_thread::invoke(move |cx| {
        if let Some(presenter) = PRESENTER.with(|p| p.borrow().clone()) {
            presenter.hold(&position, cx);
        }
        let _ = ready.send(());
    });
    let _ = wait.recv_timeout(Duration::from_secs(5));
}

fn ensure_sounds() {
    let mut sounds = SOUNDS.lock().unwrap_or_else(|e| e.into_inner());
    if sounds.is_some() || *FAILED.lock().unwrap_or_else(|e| e.into_inner()) {
        return;
    }
    match load_sounds() {
        Some(loaded) => *sounds = Some(loaded),
        None => *FAILED.lock().unwrap_or_else(|e| e.into_inner()) = true,
    }
}

/// Drop the sounds and the held window (no game runs, or screenshots were
/// turned off).
pub fn release() {
    *IDLE_TOKEN.lock().unwrap_or_else(|e| e.into_inner()) += 1;
    SOUNDS.lock().unwrap_or_else(|e| e.into_inner()).take();
    *FAILED.lock().unwrap_or_else(|e| e.into_inner()) = false;
    crate::ui_thread::invoke(|_| {
        if let Some(presenter) = PRESENTER.with(|p| p.borrow().clone()) {
            presenter.release_warm();
        }
    });
}

/// A sound played with no game running (a deep link) keeps the sounds for
/// 30s.
fn schedule_idle_release() {
    if service().is_some_and(|s| s.has_tracked_games_running()) {
        return;
    }
    let token = {
        let mut token = IDLE_TOKEN.lock().unwrap_or_else(|e| e.into_inner());
        *token += 1;
        *token
    };
    std::thread::spawn(move || {
        std::thread::sleep(IDLE_RELEASE);
        let current = *IDLE_TOKEN.lock().unwrap_or_else(|e| e.into_inner());
        if current == token && !service().is_some_and(|s| s.has_tracked_games_running()) {
            release();
        }
    });
}

fn preferences() -> Map<String, Value> {
    service().map(|s| s.preferences()).unwrap_or_default()
}

fn play(pick: fn(&Sounds) -> &Sound) {
    let prefs = preferences();
    if !hydra_core::screenshots::preferences::resolve(&prefs).capture_sound_enabled {
        return;
    }
    let volume = prefs
        .get("achievementSoundVolume")
        .and_then(Value::as_f64)
        .unwrap_or(DEFAULT_VOLUME) as f32;
    ensure_sounds();
    if let Some(sounds) = SOUNDS.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        sound::play(pick(sounds), volume);
    }
    schedule_idle_release();
}

pub fn play_capture_sound() {
    play(|s| &s.capture);
}

pub fn play_failure_sound() {
    play(|s| &s.failure);
}

/// The custom notification window shows the toast (Windows, unless turned
/// off).
fn uses_custom_notifications(prefs: &Map<String, Value>) -> bool {
    cfg!(windows)
        && prefs
            .get("achievementCustomNotificationsEnabled")
            .and_then(Value::as_bool)
            != Some(false)
}

fn toast_position(prefs: &Map<String, Value>) -> String {
    prefs
        .get("achievementCustomNotificationPosition")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_POSITION)
        .to_string()
}

/// Show the toast. UI thread.
fn present(prefs: &Map<String, Value>, toast: ToastContent, cx: &mut gpui::App) {
    let custom = uses_custom_notifications(prefs)
        || (cfg!(target_os = "linux")
            && prefs
                .get("achievementCustomNotificationsEnabled")
                .and_then(Value::as_bool)
                != Some(false)
            && crate::game_overlay::in_game_available(cx));
    if custom
        && let Some(presenter) = PRESENTER.with(|p| p.borrow().clone())
        && presenter.present(&toast_position(prefs), &toast, cx)
    {
        return;
    }
    crate::services::notify::show_silent(toast.title, toast.description);
}

/// The toast: captured | saved_locally | share_pending (the last one shows
/// even with toasts turned off).
pub fn show_toast(kind: &'static str, game_title: &str) {
    let prefs = preferences();
    if kind != "share_pending"
        && !hydra_core::screenshots::preferences::resolve(&prefs).toast_enabled
    {
        return;
    }
    let game_title = game_title.to_string();
    crate::ui_thread::invoke(move |cx| {
        let title = super::tr(&format!("screenshots_capture.{kind}"));
        present(
            &prefs,
            ToastContent {
                title,
                description: game_title,
                variant: "screenshot",
            },
            cx,
        );
    });
}

/// FAILURE_DESCRIPTION_KEYS
fn failure_key(kind: &str) -> &'static str {
    match kind {
        "game_not_recognized" => "capture_error_game_not_recognized",
        "game_not_focused" => "capture_error_game_not_focused",
        "window_capture_failed" => "capture_error_window_capture_failed",
        "blank_frame" => "capture_error_blank_frame",
        "disk_full" => "capture_error_disk_full",
        "file_write_failed" => "capture_error_file_write_failed",
        "save_failed" => "capture_error_save_failed",
        "share_unavailable" => "share_unavailable",
        _ => "capture_error_unexpected",
    }
}

pub fn show_failure_toast(kind: &'static str, game_title: Option<String>) {
    let prefs = preferences();
    crate::ui_thread::invoke(move |cx| {
        let game = game_title.unwrap_or_default();
        let toast = ToastContent {
            title: super::tr("screenshots_capture.capture_failed"),
            description: super::tr_with(
                &format!("screenshots_capture.{}", failure_key(kind)),
                &[("game", Arg::from(game.as_str()))],
            ),
            variant: "screenshot-error",
        };
        present(&prefs, toast, cx);
    });
}
