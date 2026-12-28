//! The in-game screenshot service.
//!
//! - The hotkey / controller combo (`input`, hydra-capture's
//!   screenshot_input) listens only while a tracked
//!   game runs, and `hydralauncher://screenshot` triggers the same capture.
//! - A trigger finds the game in the foreground (`foreground`), grabs a frame
//!   (`capture`: desktop duplication, else Windows Graphics Capture / X11),
//!   plays the shutter sound, saves `<Pictures>/Hydra/<game>/<time>.jpeg` and
//!   a preview, records it in the `screenshots` sublevel and shows a toast
//!   (`feedback`).
//! - Uploads (`upload`) compress, presign, PUT, complete, retry
//!   (`hydra_core::screenshots::retry`), and summarize in OS notifications
//!   (`notifier`).
//! - `capture_game_screenshot` captures achievement souvenirs (see
//!   `souvenir`).
//!
//! Most public functions touch the disk or the network: call them from a
//! worker thread unless they say otherwise.

// The listeners and the API at the bottom are for the screens that show
// screenshots and the Settings → Screenshots tab; not every part has a
// caller.
#![allow(dead_code, unused_imports)]

mod capture;
mod feature;
pub(crate) mod feedback;
mod foreground;
mod input;
mod notifier;
mod removal;
mod souvenir;
mod upload;
mod wayland;

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use hydra_core::api::HydraApi;
use hydra_core::screenshots::{
    self as logic, Draft, LocalScreenshot, LocalScreenshotStore, ScreenshotPreferences,
    telemetry::Counters,
};
use hydra_db::{Db, keys};
use serde_json::{Map, Value};

pub use capture::TriggerSource;
pub use feedback::{ToastContent, ToastPresenter, set_toast_presenter};
pub(crate) use foreground::running_port_target;
pub use input::InputStatus;
pub use souvenir::{
    CaptureTarget, achievement_screenshots_directory, capture_game_screenshot,
    delete_game_screenshot, import_game_screenshot,
};
pub use upload::{UploadOptions, UploadProgress};

/// What the service shares across its threads.
pub(crate) struct Service {
    pub db: Arc<Db>,
    pub api: Arc<HydraApi>,
    pub store: LocalScreenshotStore,
    pub telemetry: Counters,
    /// the running games' keys (from the process watcher)
    running: Mutex<HashSet<String>>,
}

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();

pub(crate) fn service() -> Option<Arc<Service>> {
    SERVICE.get().cloned()
}

pub(crate) fn on_overlay_sessions_change() {
    input::on_overlay_sessions_change();
}

impl Service {
    /// The user preferences.
    pub fn preferences(&self) -> Map<String, Value> {
        self.db
            .get::<Map<String, Value>>(keys::USER_PREFERENCES)
            .unwrap_or_default()
    }

    /// The screenshot preferences, resolved from the user preferences.
    pub fn resolved(&self) -> ScreenshotPreferences {
        logic::preferences::resolve(&self.preferences())
    }

    /// The signed-in owner: the userId claim of the session token.
    pub fn owner_id(&self) -> Option<String> {
        if !self.api.is_logged_in() {
            return None;
        }
        self.db
            .get::<Value>(keys::AUTH)
            .and_then(|auth| {
                auth.get("accessToken")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .and_then(|token| logic::user_id_from_token(&token))
    }

    /// An active subscription: subscription.expiresAt in the future.
    pub fn has_active_subscription(&self) -> bool {
        self.db
            .get_in::<String>(keys::LOCAL_STORAGE, "userDetails")
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|user| {
                user.get("subscription")?
                    .get("expiresAt")?
                    .as_str()
                    .and_then(hydra_core::library::parse_iso_millis)
            })
            .is_some_and(|expires| expires > now_ms())
    }

    pub fn has_tracked_games_running(&self) -> bool {
        !self
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    }

    pub fn running_games(&self) -> Vec<String> {
        let mut keys: Vec<String> = self
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect();
        keys.sort();
        keys
    }

    pub fn is_running(&self, game_key: &str) -> bool {
        self.running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(game_key)
    }

    pub fn game(&self, game_key: &str) -> Option<Value> {
        self.db.get_in::<Value>(keys::GAMES, game_key)
    }

    /// Count a telemetry event (flushed in batches).
    pub fn record(&self, kind: &'static str, outcome: &str, reason: Option<&str>) {
        if self.telemetry.record(kind, outcome, reason) {
            schedule_telemetry_flush();
        }
    }
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

// ---- UI thread: the window, change listeners --------------------------------

type ScreenshotsListener = Rc<dyn Fn(&[LocalScreenshot], &mut gpui::App)>;
type ProgressListener = Rc<dyn Fn(&UploadProgress, &mut gpui::App)>;
type StatusListener = Rc<dyn Fn(&InputStatus, &mut gpui::App)>;

thread_local! {
    static CHANGE_LISTENERS: RefCell<Vec<ScreenshotsListener>> = const { RefCell::new(Vec::new()) };
    static PROGRESS_LISTENERS: RefCell<Vec<ProgressListener>> = const { RefCell::new(Vec::new()) };
    static STATUS_LISTENERS: RefCell<Vec<StatusListener>> = const { RefCell::new(Vec::new()) };
    static PREVIOUS_RUNNING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

static UI_THREAD: OnceLock<std::thread::ThreadId> = OnceLock::new();

/// The change broadcast waiting out its 50ms debounce.
static CHANGE_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The app's strings, owned.
pub(crate) fn tr(key: &str) -> String {
    crate::app::tr(key).to_string()
}

pub(crate) fn tr_with(key: &str, args: &[(&str, hydra_i18n::Arg)]) -> String {
    crate::app::tr_with(key, args).to_string()
}

pub(crate) fn i18n() -> Option<Rc<hydra_i18n::I18n>> {
    Some(crate::app::i18n())
}

/// The main window is on screen (shown, not minimized or covered).
pub(crate) fn main_window_visible(cx: &mut gpui::App) -> bool {
    crate::shell::main_window_visible(cx)
}

/// Runs `f` on the UI thread and waits for its answer (at most 1s). Worker
/// threads only: on the UI thread itself there is no App to lend, so it
/// answers None.
pub(crate) fn ask_ui<T: Send + 'static>(
    f: impl FnOnce(&mut gpui::App) -> T + Send + 'static,
) -> Option<T> {
    if UI_THREAD.get() == Some(&std::thread::current().id()) {
        log::error!("screenshots: ask_ui called on the UI thread");
        return None;
    }
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    crate::ui_thread::invoke(move |cx| {
        let _ = sender.send(f(cx));
    });
    receiver.recv_timeout(Duration::from_secs(1)).ok()
}

/// A Hydra window has the focus.
pub(crate) fn is_hydra_focused() -> bool {
    ask_ui(|cx| cx.active_window().is_some()).unwrap_or(false)
}

pub(crate) fn game_in_foreground() -> bool {
    let Some(service) = service().filter(|_| crate::services::games::any_running()) else {
        return false;
    };
    matches!(
        foreground::resolve(&service, TriggerSource::Deeplink),
        foreground::Lookup::Resolved {
            foreground: Some(_),
            ..
        }
    )
}

/// The main window is watched: visible, not minimized and focused.
pub(crate) fn is_main_window_watched() -> bool {
    ask_ui(|cx| main_window_visible(cx) && crate::shell::main_window_active(cx)).unwrap_or(false)
}

/// on-local-screenshots-change: `listener` gets the signed-in owner's list
/// (newest first) 50ms after any change. UI thread.
pub fn on_local_screenshots_change(
    listener: impl Fn(&[LocalScreenshot], &mut gpui::App) + 'static,
) {
    CHANGE_LISTENERS.with(|l| l.borrow_mut().push(Rc::new(listener)));
}

/// on-screenshot-upload-progress. UI thread.
pub fn on_upload_progress(listener: impl Fn(&UploadProgress, &mut gpui::App) + 'static) {
    PROGRESS_LISTENERS.with(|l| l.borrow_mut().push(Rc::new(listener)));
}

/// on-screenshot-input-status-change (the Settings → Screenshots tab). UI thread.
pub fn on_input_status_change(listener: impl Fn(&InputStatus, &mut gpui::App) + 'static) {
    STATUS_LISTENERS.with(|l| l.borrow_mut().push(Rc::new(listener)));
}

pub(crate) fn emit_progress(progress: UploadProgress) {
    crate::ui_thread::invoke(move |cx| {
        let listeners = PROGRESS_LISTENERS.with(|l| l.borrow().clone());
        for listener in listeners {
            listener(&progress, cx);
        }
    });
}

pub(crate) fn emit_input_status(status: InputStatus) {
    crate::ui_thread::invoke(move |cx| {
        let listeners = STATUS_LISTENERS.with(|l| l.borrow().clone());
        for listener in listeners {
            listener(&status, cx);
        }
    });
}

/// Send the local screenshots to the listeners, debounced by 50ms.
fn schedule_change_broadcast() {
    use std::sync::atomic::Ordering;
    if CHANGE_PENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(50));
        CHANGE_PENDING.store(false, Ordering::SeqCst);
        broadcast_local_screenshots();
    });
}

fn broadcast_local_screenshots() {
    let Some(service) = service() else { return };
    std::thread::spawn(move || {
        let owner = service.owner_id();
        let screenshots: Vec<LocalScreenshot> = service
            .store
            .list()
            .into_iter()
            .filter(|s| s.is_visible_to(owner.as_deref()))
            .collect();
        crate::ui_thread::invoke(move |cx| {
            notifier::on_screenshots_changed(&screenshots, cx);
            let listeners = CHANGE_LISTENERS.with(|l| l.borrow().clone());
            for listener in listeners {
                listener(&screenshots, cx);
            }
        });
    });
}

// ---- telemetry ---------------------------------------------------------------

static TELEMETRY_TIMER: Mutex<bool> = Mutex::new(false);

fn schedule_telemetry_flush() {
    let mut scheduled = TELEMETRY_TIMER.lock().unwrap_or_else(|e| e.into_inner());
    if *scheduled {
        return;
    }
    *scheduled = true;
    let _ = std::thread::Builder::new()
        .name("screenshot-telemetry".into())
        .spawn(|| {
            std::thread::sleep(Duration::from_millis(logic::telemetry::FLUSH_INTERVAL_MS));
            *TELEMETRY_TIMER.lock().unwrap_or_else(|e| e.into_inner()) = false;
            flush_telemetry();
        });
}

static FLUSHING: Mutex<()> = Mutex::new(());

/// POST /screenshots/telemetry in batches of 50;
/// a retryable failure puts the rest back for the next flush.
fn flush_telemetry() {
    if hydra_core::test_mode::skip("screenshot telemetry (POST /screenshots/telemetry)") {
        return;
    }
    let Some(service) = service() else { return };
    let _flushing = FLUSHING.lock().unwrap_or_else(|e| e.into_inner());
    if service.telemetry.is_empty() {
        return;
    }
    if !service.api.is_logged_in() {
        schedule_telemetry_flush();
        return;
    }
    let mut batches = service.telemetry.take_batches().into_iter();
    while let Some(batch) = batches.next() {
        let events: Vec<Value> = batch.iter().map(|e| e.to_json()).collect();
        let result = service.api.post(
            "/screenshots/telemetry",
            &serde_json::json!({ "events": events }),
            hydra_core::api::Options::default(),
        );
        if let Err(error) = result {
            log::error!("Failed to send screenshot telemetry: {error}");
            if !logic::retry::is_rejected_request(&error) {
                service
                    .telemetry
                    .requeue(batch.into_iter().chain(batches.flatten()));
                schedule_telemetry_flush();
                return;
            }
        }
    }
}

// ---- app wiring ----------------------------------------------------------------

/// Start the service and sync the input preferences, at startup. UI thread,
/// after shell::init.
pub fn init() {
    let (db, api) = (crate::app::db(), crate::app::api());
    let _ = UI_THREAD.set(std::thread::current().id());
    let service = Arc::new(Service {
        store: LocalScreenshotStore::new(db.clone()),
        db,
        api,
        telemetry: Counters::default(),
        running: Mutex::new(HashSet::new()),
    });
    service.store.set_on_change(schedule_change_broadcast);
    if SERVICE.set(service.clone()).is_err() {
        return;
    }
    feedback::init();
    input::sync_user_preferences(&service.preferences());
    std::thread::spawn(move || {
        // the feature flag, and the store's start
        input::refresh_feature_flag();
        if let Err(error) = backfill_game_ids(&service) {
            log::error!("Failed to back-fill local screenshot game ids: {error}");
        }
        upload::start();
        #[cfg(debug_assertions)]
        if let Ok(client_id) = std::env::var("HYDRA_DEV_SCREENSHOT_UPLOAD") {
            dev_upload_round_trip(&service, &client_id);
        }
        #[cfg(debug_assertions)]
        if let Ok(id) = std::env::var("HYDRA_DEV_SCREENSHOT_CHECK") {
            let owner = service.owner_id().unwrap_or_default();
            let listed = service.api.get(
                &format!("/users/{owner}/screenshots"),
                &[("take", "50".to_string()), ("sort", "recent".to_string())],
                hydra_core::api::Options::default(),
            );
            eprintln!(
                "dev check: {id} listed: {:?}",
                listed.map(|value| value.to_string().contains(&id))
            );
        }
    });
}

/// Debug builds: HYDRA_DEV_SCREENSHOT_UPLOAD=<clientId> uploads that
/// screenshot as PRIVATE, waits for the result, then deletes it on the
/// server like the profile does (DELETE /profile/screenshots/:id, then the
/// local record forgets it). For testing the upload path end to end.
#[cfg(debug_assertions)]
fn dev_upload_round_trip(service: &Arc<Service>, client_id: &str) {
    std::thread::sleep(Duration::from_secs(3));
    let options = UploadOptions {
        is_spoiler: false,
        visibility: "PRIVATE".into(),
        comments_enabled: Some(false),
        custom_game_title: Some("Hydra Capture Test".into()),
        description: None,
    };
    match upload_local_screenshot(client_id, options) {
        Ok(screenshot) => eprintln!("dev upload: queued ({})", screenshot.state),
        Err(error) => {
            eprintln!("dev upload: refused: {error}");
            return;
        }
    }
    let started = std::time::Instant::now();
    let done = loop {
        std::thread::sleep(Duration::from_secs(1));
        let Some(current) = service.store.get(client_id) else {
            eprintln!("dev upload: the record is gone");
            return;
        };
        if matches!(current.state.as_str(), "uploaded" | "failed")
            || started.elapsed() > Duration::from_secs(180)
        {
            break current;
        }
    };
    eprintln!(
        "dev upload: {} id {:?} moderation {:?} quality {:?} error {:?} after {} ms",
        done.state,
        done.screenshot_id,
        done.moderation_status,
        done.upload_quality,
        done.last_error,
        started.elapsed().as_millis()
    );
    let Some(id) = done.screenshot_id.filter(|_| done.state == "uploaded") else {
        return;
    };
    // the profile's screenshot list
    let owner = service.owner_id().unwrap_or_default();
    let listed = service.api.get(
        &format!("/users/{owner}/screenshots"),
        &[("take", "20".to_string()), ("sort", "recent".to_string())],
        hydra_core::api::Options::default(),
    );
    let found = listed
        .as_ref()
        .ok()
        .is_some_and(|value| value.to_string().contains(&id));
    eprintln!("dev upload: listed on the profile: {found}");
    let deleted = service.api.delete(
        &format!("/profile/screenshots/{id}"),
        hydra_core::api::Options::default(),
    );
    eprintln!("dev upload: server delete: {:?}", deleted.map(|_| "ok"));
    let forgotten = forget_published_screenshots(&[id]);
    let after = service.store.get(client_id).map(|s| s.state);
    eprintln!("dev upload: forgotten {forgotten}, local state now {after:?}");
}

/// Fill in the game ids local screenshots are missing.
fn backfill_game_ids(service: &Service) -> Result<(), String> {
    let screenshots = service.store.list_including_deleted();
    if !screenshots.iter().any(|s| s.object_id.is_none()) {
        return Ok(());
    }
    let games = service
        .db
        .values::<Value>(keys::GAMES)
        .map_err(|e| e.to_string())?;
    for screenshot in &screenshots {
        if let Some(object_id) = logic::local::find_game_object_id(screenshot, &games) {
            service.store.update(&screenshot.client_id, |current| {
                if current.object_id.is_some() {
                    return false;
                }
                current.object_id = Some(object_id.clone());
                true
            });
        }
    }
    Ok(())
}

/// The running games from games.rs: new sessions go to `on_game_started`,
/// ended ones to `on_game_closed`, and the input service follows whether
/// tracked games run. UI thread.
pub fn on_running_games(running: &HashSet<String>) {
    let Some(service) = service() else { return };
    let (started, closed) = PREVIOUS_RUNNING.with(|previous| {
        let mut previous = previous.borrow_mut();
        let started: Vec<String> = running.difference(&previous).cloned().collect();
        let closed: Vec<String> = previous.difference(running).cloned().collect();
        *previous = running.clone();
        (started, closed)
    });
    if started.is_empty() && closed.is_empty() {
        return;
    }
    *service.running.lock().unwrap_or_else(|e| e.into_inner()) = running.clone();
    std::thread::spawn(move || {
        for key in started {
            on_game_started(&service, &key);
        }
        for key in closed {
            on_game_closed(&service, &key);
        }
        input::on_tracked_games_running_change();
    });
}

/// The game's window share for souvenirs on Wayland.
fn prepare_souvenir_share(service: &Service, game_key: &str) {
    let remote = service.game(game_key).is_some_and(|game| {
        game.get("remoteId")
            .and_then(Value::as_str)
            .is_some_and(|id| !id.is_empty())
    });
    if remote {
        wayland::prepare(game_key, wayland::Reason::Souvenir);
    }
}

/// A game started: warm up the sound and the capture device.
fn on_game_started(service: &Service, game_key: &str) {
    prepare_souvenir_share(service, game_key);
    if !(service.resolved().enabled && feature::is_enabled(service)) {
        return;
    }
    if !service.is_running(game_key) {
        return;
    }
    feedback::prepare();
    if hydra_capture::foreground::is_wayland_session() {
        hydra_capture::foreground::start_wayland_focus_watch();
    } else if cfg!(windows) {
        if let Err(error) = hydra_capture::window_capture::prepare() {
            log::error!("screenshots: failed to prepare desktop capture: {error}");
        }
    }
}

fn on_game_closed(service: &Service, game_key: &str) {
    wayland::stop(game_key, None);
    capture::clear_game_session(game_key);
    foreground::forget(game_key);
    if !service.has_tracked_games_running() {
        release_running_game_resources();
    }
}

/// Before a shadPS4 launch (Windows): shadPS4 commits close to 9 GB within
/// 100ms of starting, and on a small pagefile every window or device created
/// after that fails; so the desktop capture, the sounds and the
/// notification window are made first and kept while games run. Blocking
/// (5s at most): the launch's worker thread.
pub fn hold_game_helpers_before_launch() {
    if !cfg!(windows) {
        return;
    }
    let capture_available =
        service().is_some_and(|s| s.resolved().enabled && feature::is_enabled(&s));
    if let Err(error) = hydra_capture::window_capture::prepare() {
        log::error!("screenshots: failed to prepare desktop capture: {error}");
    }
    feedback::hold_before_launch(capture_available);
}

/// A launch that failed lets them go unless a game runs.
pub fn release_game_helpers_if_idle() {
    if !service().is_some_and(|s| s.has_tracked_games_running()) {
        release_running_game_resources();
    }
}

fn release_running_game_resources() {
    feedback::release();
    hydra_capture::window_capture::release();
    hydra_capture::foreground::stop_wayland_focus_watch();
}

/// After a preferences update: the input service syncs them, the souvenir
/// window shares follow `enableAchievementSouvenirs`, and the running games'
/// helpers follow `screenshotsEnabled`.
/// Off the UI thread: starting a backend can wait for its thread, and the
/// latest stored preferences are read so quick successive updates settle
/// on the last one.
pub fn on_preferences_updated(patch: &Map<String, Value>) {
    let Some(service) = service() else { return };
    let enabled = patch.get("screenshotsEnabled").map(Value::as_bool);
    let souvenirs = patch
        .get("enableAchievementSouvenirs")
        .map(|v| v.as_bool() == Some(true));
    std::thread::spawn(move || {
        input::sync_user_preferences(&service.preferences());
        // the souvenir window shares
        match souvenirs {
            Some(true) => {
                // the running games' shares: RPCS3 sessions are left out (no
                // souvenirs for PS3 games)
                let ps3: Vec<String> = hydra_emulators::session::running()
                    .into_iter()
                    .filter(|s| s.system == "ps3")
                    .map(|s| s.game_key)
                    .collect();
                for key in service.running_games() {
                    if !ps3.contains(&key) {
                        prepare_souvenir_share(&service, &key);
                    }
                }
            }
            Some(false) => wayland::stop_all(Some(wayland::Reason::Souvenir)),
            None => {}
        }
        match enabled {
            None => {}
            Some(Some(false)) => {
                wayland::stop_all(Some(wayland::Reason::Screenshot));
                release_running_game_resources();
            }
            Some(_) => {
                for key in service.running_games() {
                    if service.game(&key).is_some() {
                        on_game_started(&service, &key);
                    }
                }
            }
        }
    });
}

/// `hydralauncher://screenshot`: a trigger from a deep link.
pub fn trigger_deeplink() {
    std::thread::spawn(|| {
        input::trigger(TriggerSource::Deeplink);
    });
}

/// The `screenshotModerated` realtime event.
pub fn on_moderated(payload: &Value) {
    let id = payload
        .get("screenshotId")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let status = payload.get("moderationStatus").and_then(Value::as_str);
    let reason = payload.get("moderationReason");
    let valid = !id.is_empty()
        && matches!(status, Some("APPROVED" | "BLOCKED"))
        && reason.is_none_or(|r| r.is_null() || r.is_string());
    if !valid {
        return;
    }
    let (id, status) = (id.to_string(), status.unwrap_or_default().to_string());
    let reason = reason.and_then(Value::as_str).map(str::to_string);
    std::thread::spawn(move || upload::handle_moderation_result(&id, &status, reason));
}

/// The sign-in changed: re-send the list for the new owner and
/// restart the upload worker.
pub fn on_auth_changed() {
    schedule_change_broadcast();
    upload::on_auth_changed();
}

/// will-quit: stop the hotkey, then give telemetry 2s to flush.
pub fn shutdown() {
    input::shutdown();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        flush_telemetry();
        let _ = sender.send(());
    });
    let _ = receiver.recv_timeout(Duration::from_millis(2_000));
}

// ---- the API other screens use ---------------------------------------------

/// The input status. Probes the backends when not listening.
pub fn input_status() -> InputStatus {
    // test mode only: `HYDRA_SCREENSHOT_INPUT_MOCK=unavailable` stands for a
    // build without the native input backends ("The keyboard shortcut isn't
    // available on this system"): the status stays inactive, with no hint
    // (the hint comes only from a failed start, while a game runs).
    if hydra_core::test_mode::account_writes_blocked()
        && std::env::var("HYDRA_SCREENSHOT_INPUT_MOCK").as_deref() == Ok("unavailable")
    {
        return InputStatus {
            active: false,
            keyboard_backend: "unavailable",
            gamepad_backend: "unavailable",
            hint: None,
        };
    }
    input::refresh_status()
}

/// The signed-in owner's screenshots, missing files pruned.
pub fn local_screenshots() -> Vec<LocalScreenshot> {
    let Some(service) = service() else {
        return Vec::new();
    };
    let owner = service.owner_id();
    let list: Vec<LocalScreenshot> = service
        .store
        .list()
        .into_iter()
        .filter(|s| s.is_visible_to(owner.as_deref()))
        .collect();
    removal::prune_missing(&service, list)
}

/// The game's local screenshots.
pub fn local_screenshots_for_game(shop: &str, object_id: &str) -> Vec<LocalScreenshot> {
    let Some(service) = service() else {
        return Vec::new();
    };
    let owner = service.owner_id();
    let list: Vec<LocalScreenshot> = service
        .store
        .list_for_game(shop, object_id)
        .into_iter()
        .filter(|s| s.is_visible_to(owner.as_deref()))
        .collect();
    removal::prune_missing(&service, list)
}

pub fn published_screenshot_ids_for_game(shop: &str, object_id: &str) -> Vec<String> {
    let Some(service) = service() else {
        return Vec::new();
    };
    let Some(owner) = service.owner_id() else {
        return Vec::new();
    };
    logic::local::published_screenshot_ids(
        &service.store.list_including_deleted(),
        shop,
        object_id,
        &owner,
    )
}

/// <Pictures>/Hydra
pub fn default_screenshots_folder() -> PathBuf {
    dirs::picture_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Pictures")))
        .unwrap_or_default()
        .join(logic::paths::SCREENSHOTS_FOLDER_NAME)
}

/// `screenshotsFolderPath` when absolute, else <Pictures>/Hydra.
pub fn screenshots_folder() -> PathBuf {
    let preferred = service().map(|s| s.preferences()).and_then(|p| {
        p.get("screenshotsFolderPath")
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    logic::paths::resolve_directory(preferred.as_deref(), &default_screenshots_folder())
}

/// The folder, the default, ~/Pictures/Hydra.
pub(crate) fn screenshot_folder_candidates() -> Vec<PathBuf> {
    let mut candidates = vec![screenshots_folder(), default_screenshots_folder()];
    if let Some(home) = dirs::home_dir() {
        candidates.push(
            home.join("Pictures")
                .join(logic::paths::SCREENSHOTS_FOLDER_NAME),
        );
    }
    let mut seen = HashSet::new();
    candidates.retain(|c| seen.insert(c.clone()));
    candidates
}

/// Open the first candidate that can be created.
pub fn open_screenshots_folder() {
    if hydra_core::test_mode::block("open the screenshots folder") {
        return;
    }
    for directory in screenshot_folder_candidates() {
        if std::fs::create_dir_all(&directory).is_err() {
            continue;
        }
        // open it in the file manager
        #[cfg(windows)]
        let opened = hydra_core::process::command("explorer")
            .arg(&directory)
            .spawn();
        #[cfg(not(windows))]
        let opened = hydra_core::process::command("xdg-open")
            .arg(&directory)
            .spawn();
        if let Err(error) = opened {
            log::error!(
                "Failed to open the screenshots folder {}: {error}",
                directory.display()
            );
        }
        return;
    }
    log::error!("No screenshots folder is available to open");
}

/// Queue the upload (the worker uploads in capture order).
pub fn upload_local_screenshot(
    client_id: &str,
    options: UploadOptions,
) -> Result<LocalScreenshot, String> {
    let service = service().ok_or("screenshots are not ready")?;
    if let Some(screenshot) = service.store.get(client_id) {
        if removal::remove_if_missing(&service, client_id) {
            return Ok(LocalScreenshot {
                state: "deleted".into(),
                ..screenshot
            });
        }
    }
    notifier::mark_user_upload(client_id);
    upload::enqueue(&service, client_id, options)
}

pub fn update_local_screenshot_draft(client_id: &str, draft: Draft) -> Option<LocalScreenshot> {
    let service = service()?;
    let owner = service.owner_id();
    let screenshot = service.store.get(client_id)?;
    if !screenshot.is_visible_to(owner.as_deref()) {
        return None;
    }
    service.store.update(client_id, |current| {
        logic::local::apply_draft(current, &draft)
    })
}

pub fn delete_local_screenshot(client_id: &str) -> bool {
    service().is_some_and(|service| removal::delete_local_screenshot(&service, client_id))
}

/// Delete the game's local screenshots: how many were deleted.
pub fn delete_local_screenshots_for_game(shop: &str, object_id: &str) -> usize {
    service().map_or(0, |s| removal::delete_for_game(&s, shop, object_id))
}

pub fn count_local_screenshot_files_for_game(shop: &str, object_id: &str) -> usize {
    service().map_or(0, |s| removal::files_for_game(&s, shop, object_id).len())
}

/// Forget uploaded screenshots after the profile deleted them on the server.
pub fn forget_published_screenshots(screenshot_ids: &[String]) -> usize {
    service().map_or(0, |s| removal::forget_published(&s, screenshot_ids))
}
