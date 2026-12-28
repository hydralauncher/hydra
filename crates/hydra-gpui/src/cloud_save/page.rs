//! The game page's cloud saves v2 state: the overview, the sync in
//! progress, the modal, the file browser and the custom location approval,
//! for the open game. Work runs on worker threads and comes back through
//! `ui_thread::invoke`; anything that arrives for a game that is no longer
//! open is dropped.
//!
//! The screens are `ui`: this module feeds its setters and is its
//! [`CloudSaveActions`] backend.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use super::ui::{
    self as cloud_save_ui, AddCustomPathResult, CloudSaveActions, CustomPathKind, Done,
};

use hydra_cloud_save::approval::{self, ModalSyncResult};
use hydra_cloud_save::model::{
    AutomaticSyncStatus, CloudSaveState, ConflictResolution, CustomPathApproval, FileDetails,
    GameId, Overview, SyncProgress, SyncTrigger,
};
use hydra_cloud_save::{
    Error, Event, actions, automatic, details, eligibility, presentation, sync,
};
use serde_json::Value;

fn tr(key: &str) -> String {
    crate::app::tr(key).to_string()
}

/// What the cloud save screens show for the open game.
#[derive(Clone, Debug, Default)]
pub struct PageState {
    pub game: Option<GameId>,
    /// sign-in | paywall | open
    pub access: &'static str,
    pub eligible: bool,
    pub hero_mode: Option<&'static str>,
    pub has_executable_path: bool,
    pub is_game_running: bool,
    pub overview: Option<Overview>,
    pub automatic_sync: Option<bool>,
    pub refreshing: bool,
    pub refresh_error: bool,
    pub syncing: bool,
    pub sync_error: bool,
    pub progress: Option<SyncProgress>,
    pub file_details: Option<FileDetails>,
    pub file_details_loading: bool,
    pub file_details_error: bool,
    pub approval: Option<CustomPathApproval>,
    pub approval_error: Option<&'static str>,
    pub approval_selecting: bool,
    pub approval_confirming: bool,
    pub approval_gate: bool,
    /// The game's emulator: "retroarch" | "rpcs3"
    pub provider: Option<&'static str>,
    /// RetroArch's executable status
    pub retroarch_status: Option<&'static str>,
    /// A disc-based emulator's save location status
    pub emulator_config: Option<&'static str>,
    /// The disc identity status
    pub disc_status: Option<hydra_cloud_save::emulator_disc_identity::DiscIdentityStatus>,
    /// The overview's last disc emulator error (its error code).
    pub refresh_error_code: Option<String>,
}

impl PageState {
    pub fn can_check(&self) -> bool {
        self.eligible && self.access == "open" && self.has_executable_path
    }

    pub fn has_error(&self) -> bool {
        self.refresh_error || self.sync_error
    }

    /// The emulator, when its games are discs ("rpcs3").
    pub fn disc_provider(&self) -> Option<&'static str> {
        self.provider
            .filter(|p| eligibility::is_disc_provider(Some(p)))
    }

    /// The overview failed on a save of another game.
    pub fn has_wrong_game_error(&self) -> bool {
        self.disc_provider().is_some_and(|provider| {
            self.refresh_error_code.as_deref()
                == Some(eligibility::disc_wrong_game_error_code(provider).as_str())
        })
    }

    /// The panel's error message key: the emulators' setup cards replace it.
    pub fn error_key(&self) -> Option<&'static str> {
        if self.emulator_config.is_some_and(|s| s != "ready")
            || (self.provider == Some("retroarch")
                && self.retroarch_status.is_some_and(|s| s != "ready"))
        {
            return None;
        }
        let disc = self.disc_status.as_ref().map(|d| d.status);
        if disc != Some("ready")
            && disc != Some("missing")
            && (disc.is_some() || self.has_wrong_game_error())
        {
            return None;
        }
        if self.sync_error {
            Some("cloud_save_v2_sync_error")
        } else if self.refresh_error {
            Some("cloud_save_v2_load_error")
        } else {
            None
        }
    }
}

#[derive(Default)]
pub(super) struct Controller {
    pub(super) state: PageState,
    refresh_in_flight: bool,
    refresh_queued: bool,
    details_in_flight: bool,
    details_queued: bool,
    /// Big Picture showed this game's emulator destinations: its details stay
    /// current without the file browser.
    pub(super) destinations_shown: bool,
    page_sync_in_flight: bool,
    was_running: bool,
    /// The game record's platform.
    platform: Option<String>,
    /// The record the screens use: the recompilation page hands its port's
    /// record (or none) instead of the library's.
    record_override: Option<Option<Value>>,
}

thread_local! {
    static PAGE: RefCell<Controller> = RefCell::new(Controller::default());
}

pub(super) fn with<R>(f: impl FnOnce(&mut Controller) -> R) -> R {
    PAGE.with(|p| f(&mut p.borrow_mut()))
}

pub(super) fn is_current(game: &GameId) -> bool {
    with(|c| c.state.game.as_ref() == Some(game))
}

/// A snapshot of the state, for the UI glue.
pub fn state() -> PageState {
    let mut state = with(|c| c.state.clone());
    // test mode only: `HYDRA_CLOUD_SAVE_MOCK=error` is a failed refresh here
    // too, so Big Picture's hero button reads what the mock's panel does
    if hydra_core::test_mode::account_writes_blocked()
        && cloud_save_ui::mock::state().as_deref() == Some("error")
    {
        state.refresh_error = true;
    }
    state
}

/// Pushes the state to the UI (the dev mock owns it when on).
pub(super) fn render() {
    if cloud_save_ui::mock::state().is_some() {
        return;
    }
    let s = state();
    cloud_save_ui::update_panel(|p| {
        p.widget_visible = s.game.is_some() && s.hero_mode == Some("v2") && s.eligible;
        p.can_use_cloud_saves = s.access == "open";
        p.has_executable = s.has_executable_path;
        p.disc_provider = s.disc_provider();
        p.missing_media = match (p.disc_provider, s.provider) {
            (Some(_), _) => cloud_save_ui::MissingMedia::Disc,
            (None, Some(_)) => cloud_save_ui::MissingMedia::Rom,
            (None, None) => cloud_save_ui::MissingMedia::Executable,
        };
        p.retroarch_status = s.retroarch_status;
        p.emulator_config_status = s.emulator_config;
        p.disc_status = s.disc_status.clone();
        p.disc_identity_error = s.has_wrong_game_error();
        p.overview = s.overview.clone();
        p.loading = s.refreshing;
        p.syncing = s.syncing;
        p.progress = if s.syncing { s.progress.clone() } else { None };
        p.game_running = s.is_game_running;
        p.has_error = s.has_error();
        p.error_key = s.error_key().map(str::to_string);
        p.automatic_sync = s.automatic_sync;
    });
    cloud_save_ui::update_file_browser(|b| {
        b.details = s.file_details.clone();
        b.loading = s.file_details_loading;
        b.has_error = s.file_details_error;
    });
    let purpose = s.approval.as_ref().map(|a| a.purpose.clone());
    cloud_save_ui::update_approval(|a| {
        a.approval = s.approval.clone();
        a.error_key = approval_error_key(s.approval_error, purpose.as_deref()).map(str::to_string);
        a.selecting = s.approval_selecting;
        a.confirming = s.approval_confirming;
    });
}

/// A test run (see `hydra_core::test_mode`): no automatic cloud save sync
/// runs, so a test never uploads or restores a save on the user's real
/// account. It covers the game page's page-open sync (and its re-runs on
/// window focus), the sync after an executable change, and the process
/// watcher's post-exit upload. Manual actions in the cloud save modal are
/// not blocked: tests never press them.
pub fn automatic_sync_blocked() -> bool {
    hydra_core::test_mode::account_writes_blocked()
}

/// The UI's backend (`cloud_save_ui::set_actions`).
pub fn init() {
    cloud_save_ui::set_actions(Rc::new(Backend));
}

fn access_action() -> &'static str {
    match hydra_cloud_save::ctx::try_ctx() {
        Some(ctx) => eligibility::access_action(ctx.is_logged_in(), ctx.has_active_subscription()),
        None => "sign-in",
    }
}

pub(super) fn game_record(game: &GameId) -> Option<Value> {
    if let Some(record) = with(|c| c.record_override.clone()) {
        return record;
    }
    crate::app::db().get_in::<Value>(hydra_db::keys::GAMES, &game.level_key())
}

fn is_running(game: &GameId) -> bool {
    crate::services::cloud_saves::is_game_running(game)
}

type Callback = Box<dyn FnOnce(Box<dyn std::any::Any + Send>)>;

thread_local! {
    /// UI-thread continuations of worker jobs; only their id crosses threads.
    static CALLBACKS: RefCell<(u64, std::collections::HashMap<u64, Callback>)> =
        RefCell::new((0, std::collections::HashMap::new()));
}

/// Runs `work` on a worker thread, then `done` on the UI thread if the game
/// is still the open one.
pub(super) fn spawn<T: Send + 'static>(
    game: &GameId,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(T) + 'static,
) {
    let id = CALLBACKS.with(|c| {
        let mut c = c.borrow_mut();
        c.0 += 1;
        let id = c.0;
        c.1.insert(
            id,
            Box::new(move |value: Box<dyn std::any::Any + Send>| {
                if let Ok(value) = value.downcast::<T>() {
                    done(*value);
                }
            }),
        );
        id
    });
    let game = game.clone();
    std::thread::spawn(move || {
        let result: Box<dyn std::any::Any + Send> = Box::new(work());
        crate::ui_thread::invoke(move |_| {
            let callback = CALLBACKS.with(|c| c.borrow_mut().1.remove(&id));
            if let Some(callback) = callback {
                if is_current(&game) {
                    callback(result);
                }
            }
        });
    });
}

pub(super) fn ctx() -> Option<Arc<hydra_cloud_save::Ctx>> {
    hydra_cloud_save::ctx::try_ctx()
}

/// Navigating to a game page.
pub fn open(shop: &str, object_id: &str, open_conflict: bool, open_path_approval: bool) {
    let game = GameId::new(shop, object_id);
    let changed = with(|c| c.state.game.as_ref() != Some(&game));
    if changed {
        with(|c| {
            *c = Controller::default();
            c.state.game = Some(game.clone());
        });
    }
    refresh_game();
    if open_conflict {
        open_from_launch_conflict();
    }
    if open_path_approval {
        open_pending_approval();
    }
}

pub(crate) struct OptionsGame {
    target: GameId,
    previous: Option<(GameId, Option<Option<Value>>)>,
}

impl OptionsGame {
    pub(crate) fn open(shop: &str, object_id: &str) -> Option<Self> {
        let target = GameId::new(shop, object_id);
        if is_current(&target) {
            return None;
        }
        let previous = with(|controller| {
            controller
                .state
                .game
                .clone()
                .map(|game| (game, controller.record_override.clone()))
        });
        super::ui::on_game_opened(shop, object_id);
        open(shop, object_id, false, false);
        Some(Self { target, previous })
    }

    pub(crate) fn restore(self) {
        if !is_current(&self.target) {
            return;
        }
        match self.previous {
            Some((game, Some(record))) => {
                open_with_record(&game.shop, &game.object_id, record, false);
            }
            Some((game, None)) => {
                super::ui::on_game_opened(&game.shop, &game.object_id);
                open(&game.shop, &game.object_id, false, false);
            }
            None => close_game(&self.target.shop, &self.target.object_id),
        }
    }
}

pub(crate) fn shows_game(shop: &str, object_id: &str) -> bool {
    is_current(&GameId::new(shop, object_id))
}

/// The recompilation page opening its port with the page's own record
/// (None while it shouldn't show).
pub fn open_with_record(shop: &str, object_id: &str, record: Option<Value>, open_conflict: bool) {
    let game = GameId::new(shop, object_id);
    if with(|c| c.state.game.as_ref() != Some(&game)) {
        super::ui::on_game_opened(shop, object_id);
        with(|c| {
            *c = Controller::default();
            c.state.game = Some(game.clone());
        });
    }
    with(|c| c.record_override = Some(record));
    refresh_game();
    if open_conflict {
        open_from_launch_conflict();
    }
}

/// Leaving the recompilation page: the port's state goes (another page may
/// have taken the controller already).
pub fn close_game(shop: &str, object_id: &str) {
    if is_current(&GameId::new(shop, object_id)) {
        close();
        super::ui::on_game_closed();
    }
}

/// Leaving the game page.
pub fn close() {
    with(|c| *c = Controller::default());
}

/// The game record changed (library reload): eligibility and the executable.
pub fn refresh_game() {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    let record = game_record(&game);
    let platform = record.as_ref().and_then(|g| {
        g.get("platform")
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    let executable = record
        .as_ref()
        .and_then(|g| {
            g.get("executablePath")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .filter(|p| !p.is_empty());
    let access = access_action();
    let eligible = record.is_some()
        && eligibility::is_v2_supported(&game.shop, platform.as_deref(), &game.object_id);
    // emulator games need their ROM or disc
    let has_exe = match &record {
        Some(record) if hydra_cloud_save::emulator::provider_kind(Some(record)).is_some() => {
            eligibility::has_executable_selection_for(record)
        }
        _ => eligibility::has_executable_selection(&game.shop, executable.as_deref()),
    };
    let running = is_running(&game);
    let (was_enabled, now_enabled) = with(|c| {
        let before = c.state.can_check();
        c.state.access = access;
        c.state.eligible = eligible;
        // the recompilation hero shows the widget whenever it has a record
        c.state.hero_mode = if c.record_override.is_some() {
            Some("v2")
        } else {
            eligibility::hero_mode(&game.shop, platform.as_deref())
        };
        c.state.has_executable_path = has_exe;
        c.state.is_game_running = running;
        c.was_running = running;
        c.platform = platform.clone();
        c.state.provider = record
            .as_ref()
            .and_then(|r| hydra_cloud_save::emulator::provider_kind(Some(r)));
        (before, c.state.can_check())
    });
    super::emulator::on_game_state(record.as_ref());
    if now_enabled && (!was_enabled || with(|c| c.state.overview.is_none() && !c.refresh_in_flight))
    {
        refresh();
    } else if !now_enabled {
        with(|c| {
            c.state.overview = None;
            c.state.automatic_sync = None;
        });
    }
    render();
}

/// Refreshes the overview: one request at a time, a refresh asked for
/// meanwhile runs right after it.
pub fn refresh() {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    if !with(|c| c.state.can_check()) {
        return;
    }
    if with(|c| c.refresh_in_flight) {
        with(|c| c.refresh_queued = true);
        return;
    }
    with(|c| {
        c.refresh_in_flight = true;
        c.refresh_queued = false;
        c.state.refreshing = true;
        c.state.refresh_error = false;
    });
    render();
    let Some(ctx) = ctx() else { return };
    let worker_game = game.clone();
    spawn(
        &game,
        // a panic in the worker is a failed load: the load error, not a refresh
        // in flight forever (the modal's endless skeleton)
        move || {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                details::overview(&ctx, &worker_game)
            }))
            .unwrap_or_else(|_| Err(Error::new("cloud_save_overview_panicked")))
        },
        move |result: Result<Overview, Error>| {
            with(|c| {
                c.refresh_in_flight = false;
                match result {
                    Ok(overview) => {
                        c.state.refresh_error_code = None;
                        c.state.automatic_sync = Some(overview.is_automatic_sync_enabled);
                        c.state.overview = Some(overview);
                    }
                    Err(error) => {
                        log::error!("[Cloud Save] Overview failed: {error}");
                        c.state.refresh_error = true;
                        c.state.refresh_error_code = eligibility::disc_error_code(&error.message);
                    }
                }
            });
            if with(|c| c.refresh_queued) {
                refresh();
                return;
            }
            with(|c| c.state.refreshing = false);
            render();
            maybe_sync_on_page_open();
        },
    );
}

/// The window regained focus (or became visible): the overview and the file
/// details refresh 100ms later (focuses in between start the wait over).
/// The overview's refresh also runs the page-open sync again when it's due.
pub fn on_window_focus() {
    thread_local! {
        static SCHEDULED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    let generation = SCHEDULED.with(|s| {
        s.set(s.get() + 1);
        s.get()
    });
    spawn(
        &game,
        || std::thread::sleep(std::time::Duration::from_millis(100)),
        move |()| {
            if SCHEDULED.with(|s| s.get()) == generation {
                refresh();
                refresh_file_details();
            }
        },
    );
}

/// Refreshes the file details, for the file browser or Big Picture's emulator
/// destinations: one request at a time, a refresh asked for meanwhile runs
/// right after it.
pub fn refresh_file_details() {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    if !with(|c| c.state.can_check())
        || !(cloud_save_ui::is_file_browser_open() || with(|c| c.destinations_shown))
    {
        return;
    }
    if with(|c| c.details_in_flight) {
        with(|c| c.details_queued = true);
        return;
    }
    with(|c| {
        c.details_in_flight = true;
        c.details_queued = false;
        c.state.file_details_loading = true;
        c.state.file_details_error = false;
    });
    render();
    let Some(ctx) = ctx() else { return };
    let worker_game = game.clone();
    spawn(
        &game,
        move || details::file_details(&ctx, &worker_game),
        move |result: Result<FileDetails, Error>| {
            with(|c| {
                c.details_in_flight = false;
                c.state.file_details_loading = false;
                match result {
                    Ok(details) => c.state.file_details = Some(details),
                    Err(error) => {
                        log::error!("[Cloud Save] File details failed: {error}");
                        c.state.file_details_error = true;
                    }
                }
            });
            render();
            if with(|c| c.details_queued) {
                refresh_file_details();
            }
        },
    );
}

/// The page-open sync, when it's due.
fn maybe_sync_on_page_open() {
    if automatic_sync_blocked() {
        return;
    }
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    // a RetroArch game waits while the cloud save modal is open (its
    // RetroArch setup), and runs once RetroArch is ready
    let modal_visible = cloud_save_ui::is_panel_open();
    let should = with(|c| {
        let s = &c.state;
        let retroarch = s.provider == Some("retroarch");
        !s.approval_gate
            && !(retroarch && modal_visible)
            && s.eligible
            && presentation::should_sync_on_game_page(presentation::GamePageSyncInput {
                overview: s.overview.as_ref(),
                shop: &game.shop,
                platform: c.platform.as_deref(),
                object_id: Some(&game.object_id),
                can_use_cloud_saves: s.access == "open",
                has_executable_path: s.has_executable_path,
                retroarch_executable_status: s.retroarch_status,
                is_game_running: s.is_game_running,
                is_syncing: s.syncing,
                is_in_flight: c.page_sync_in_flight,
            })
    });
    if !should {
        return;
    }
    with(|c| c.page_sync_in_flight = true);
    let Some(ctx) = ctx() else { return };
    let worker_game = game.clone();
    spawn(
        &game,
        move || {
            if ctx.game_running(&worker_game) {
                return automatic::Outcome {
                    status: automatic::OutcomeStatus::Skipped,
                    result: None,
                    error_code: None,
                };
            }
            automatic::run_detailed(&ctx, &worker_game, SyncTrigger::GamePageOpen, None, None)
        },
        |_| with(|c| c.page_sync_in_flight = false),
    );
}

/// The cloud save events: an automatic sync's progress and result, a mode
/// change, a library change.
pub fn on_event(event: Event) {
    match event {
        Event::AutomaticSync(event) => {
            if !is_current(&event.game_id) {
                return;
            }
            match event.status {
                AutomaticSyncStatus::Progress => {
                    with(|c| {
                        c.state.syncing = true;
                        c.state.sync_error = false;
                        c.state.progress = event.progress;
                    });
                    render();
                    return;
                }
                AutomaticSyncStatus::Failed => {
                    let known = show_known_error(event.error_code.as_deref().unwrap_or_default());
                    with(|c| c.state.sync_error = !known);
                    if !known {
                        cloud_save_ui::toast_later(
                            crate::components::toast::Kind::Error,
                            tr("game_details.cloud_save_v2_auto_sync_failed_title"),
                            Some(tr(
                                "game_details.cloud_save_v2_auto_sync_failed_description",
                            )),
                        );
                    }
                }
                status => {
                    with(|c| c.state.sync_error = false);
                    if status == AutomaticSyncStatus::Conflict
                        && event.trigger != SyncTrigger::PreLaunch
                    {
                        cloud_save_ui::toast_later(
                            crate::components::toast::Kind::Warning,
                            tr("game_details.cloud_save_v2_auto_sync_conflict_title"),
                            Some(tr(
                                "game_details.cloud_save_v2_auto_sync_conflict_description",
                            )),
                        );
                    }
                }
            }
            after_operation();
        }
        Event::AutomaticSyncModeChanged { game_id, mode } => {
            if !is_current(&game_id) {
                return;
            }
            let enabled = mode == "v2";
            with(|c| {
                c.state.automatic_sync = Some(enabled);
                if let Some(overview) = c.state.overview.as_mut() {
                    overview.is_automatic_sync_enabled = enabled;
                }
            });
            render();
            crate::ui_thread::invoke(crate::shell::reload_library);
        }
        Event::LibraryChanged => crate::ui_thread::invoke(crate::shell::reload_library),
    }
}

/// After any operation: refresh the overview and the file details, then the
/// syncing state ends.
fn after_operation() {
    with(|c| c.state.syncing = false);
    super::emulator::refresh_disc_status();
    refresh();
    refresh_file_details();
    render();
}

/// The running games changed.
pub fn on_games_running() {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    let running = is_running(&game);
    let just_closed = with(|c| {
        let closed = c.was_running && !running;
        c.was_running = running;
        c.state.is_game_running = running;
        closed
    });
    if running {
        cloud_save_ui::close_conflict_confirmation();
    }
    if just_closed {
        refresh();
    }
    render();
}

/// The known sync errors: the upload limits and restore metadata errors
/// get their own toast. Returns whether it was one of them.
fn show_known_error(message: &str) -> bool {
    super::emulator::show_known_error(message) || cloud_save_ui::show_known_sync_error(message)
}

/// A failed operation: a known error gets its toast, any other the panel's
/// error (not for a cancelled sync).
fn operation_error(error: &Error) {
    let cancelled = error.contains("cloud_save_environment_changed_during_sync")
        || error.contains("cloud_save_executable_missing");
    let known = !cancelled && show_known_error(&error.message);
    with(|c| c.state.sync_error = !cancelled && !known);
}

fn paywall_or_sign_in(access: &str) -> bool {
    match access {
        "sign-in" => {
            crate::ui_thread::invoke(crate::services::auth::sign_in);
            true
        }
        "paywall" => {
            show_hydra_cloud();
            true
        }
        _ => false,
    }
}

/// The Hydra Cloud paywall.
fn show_hydra_cloud() {
    crate::hydra_cloud::show("backup");
}

/// The hero widget: sign-in or the paywall when needed, then the modal.
pub fn open_manager() {
    let access = access_action();
    if paywall_or_sign_in(access) {
        return;
    }
    super::emulator::recheck();
    cloud_save_ui::open_panel_modal(false);
}

fn open_from_launch_conflict() {
    let access = access_action();
    if paywall_or_sign_in(access) {
        return;
    }
    cloud_save_ui::close_file_browser();
    cloud_save_ui::open_panel_modal(true);
}

/// `?openCloudSavePathApproval=1`: the game's pending approval (the
/// subscription is checked first); a failed load shows the generic
/// approval error and a toast.
fn open_pending_approval() {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    let platform = with(|c| c.platform.clone());
    if !eligibility::is_v2_eligible(&game.shop, platform.as_deref(), &game.object_id) {
        return;
    }
    let loaded = ctx()
        .ok_or_else(|| Error::new("cloud_save_unavailable"))
        .and_then(|ctx| ctx.assert_subscription())
        .map(|()| approval::pending_for_game(&game));
    match loaded {
        Ok(approval) => with(|c| {
            c.state.approval_error = None;
            c.state.approval_gate = approval.is_some();
            c.state.approval = approval;
        }),
        Err(error) => {
            log::error!("[Cloud Save] Pending path approval failed to load: {error}");
            // the gate stays on
            with(|c| {
                c.state.approval_gate = true;
                c.state.approval_error = Some("generic");
            });
            cloud_save_ui::toast_later(
                crate::components::toast::Kind::Error,
                tr("game_details.cloud_save_v2_path_approval_error_title"),
                Some(tr(
                    "game_details.cloud_save_v2_path_approval_load_error_description",
                )),
            );
        }
    }
    render();
}

/// Opens the file browser (sign-in or the paywall when needed).
pub fn open_file_browser() {
    let access = access_action();
    if paywall_or_sign_in(access) {
        return;
    }
    cloud_save_ui::open_file_browser();
    refresh_file_details();
}

/// Runs a sync from the panel, or a conflict's resolution.
pub fn run_operation(resolution: Option<ConflictResolution>) {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    let (running, has_exe, eligible, access) = with(|c| {
        (
            c.state.is_game_running,
            c.state.has_executable_path,
            c.state.eligible,
            c.state.access,
        )
    });
    if running || !has_exe || !eligible {
        return;
    }
    if access != "open" {
        open_manager();
        return;
    }
    with(|c| {
        c.state.syncing = true;
        c.state.sync_error = false;
        c.state.progress = None;
    });
    render();
    let Some(ctx) = ctx() else { return };
    let progress = progress_forwarder(&game);
    let worker_game = game.clone();
    spawn(
        &game,
        move || match resolution {
            Some(resolution) => {
                sync::resolve_conflict(&ctx, &worker_game, resolution, Some(progress)).map(|_| None)
            }
            None => {
                approval::sync_from_modal(&ctx, &worker_game, None, Some(progress)).map(|r| match r
                {
                    ModalSyncResult::ApprovalRequired(approval) => Some(approval),
                    ModalSyncResult::Completed(_) => None,
                })
            }
        },
        |result: Result<Option<CustomPathApproval>, Error>| {
            match result {
                Ok(Some(approval)) => with(|c| {
                    c.state.approval = Some(approval);
                    c.state.approval_gate = true;
                }),
                Ok(None) => {}
                Err(error) if sync::is_cancellation(&error) => {
                    log::warn!("[Cloud Save] Sync cancelled: {error}");
                    operation_error(&error);
                }
                Err(error) => {
                    log::error!("[Cloud Save] Sync failed: {error}");
                    operation_error(&error);
                }
            }
            after_operation();
        },
    );
}

/// Progress of a sync started from the page.
fn progress_forwarder(game: &GameId) -> sync::SyncProgressFn {
    let game = game.clone();
    Arc::new(move |progress: SyncProgress| {
        let game = game.clone();
        crate::ui_thread::invoke(move |_| {
            if is_current(&game) {
                with(|c| c.state.progress = Some(progress));
                render();
            }
        });
    })
}

/// Sets the automatic sync. `Err` reverts the switch; the UI shows the
/// toggle error toast unless the message says sign-in or a subscription
/// was needed (`ACCESS_REQUIRED`).
pub fn set_automatic(enabled: bool, done: Done<()>) {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    let access = with(|c| c.state.access);
    if access != "open" {
        paywall_or_sign_in(access);
        done(Err(cloud_save_ui::ACCESS_REQUIRED.to_string()));
        return;
    }
    let Some(ctx) = ctx() else { return };
    let worker_game = game.clone();
    spawn(
        &game,
        move || {
            if !enabled || worker_game.shop != "epic" {
                return automatic::set_enabled(&ctx, &worker_game, enabled);
            }
            // Epic and Hydra automatic save sync are mutually exclusive: a
            // managed install's Epic sync goes off first
            let object_id = worker_game.object_id.clone();
            crate::services::epic_managed::with_automatic_save_provider_lock(&object_id, || {
                let managed_install = ctx
                    .game(&worker_game)
                    .and_then(|g| g.get("epicInstallation").cloned())
                    .is_some_and(|i| !i.is_null());
                if managed_install
                    && let Some(managed) = crate::services::epic_managed::managed()
                    && let Err(error) = managed.saves.set_settings(&object_id, false, None)
                {
                    return Err(hydra_cloud_save::Error::new(error.0));
                }
                automatic::set_enabled(&ctx, &worker_game, enabled)
            })
        },
        move |result| match result {
            Ok(_) => {
                done(Ok(()));
                refresh();
            }
            Err(error) => {
                log::error!("[Cloud Save] Toggle failed: {error}");
                done(Err(error.message));
            }
        },
    );
}

/// Runs a file browser operation with the syncing state.
pub(super) fn file_browser_operation<T: Send + 'static>(
    work: impl FnOnce(Arc<hydra_cloud_save::Ctx>, GameId, sync::SyncProgressFn) -> Result<T, Error>
    + Send
    + 'static,
    done: impl FnOnce(Result<T, Error>) + 'static,
) {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    let Some(ctx) = ctx() else { return };
    with(|c| {
        c.state.syncing = true;
        c.state.sync_error = false;
        c.state.progress = None;
    });
    render();
    let progress = progress_forwarder(&game);
    let worker_game = game.clone();
    spawn(
        &game,
        move || work(ctx, worker_game, progress),
        move |result: Result<T, Error>| {
            if let Err(error) = &result {
                if sync::is_cancellation(error) {
                    log::warn!("[Cloud Save] File browser operation cancelled: {error}");
                } else {
                    log::error!("[Cloud Save] File browser operation failed: {error}");
                }
                operation_error(error);
            }
            done(result);
            after_operation();
        },
    );
}

/// "Add new location": the folder picker, then a sync.
pub fn add_custom_path(kind: CustomPathKind, done: Box<dyn FnOnce(AddCustomPathResult)>) {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    let Some(ctx) = ctx() else { return };
    if let Err(error) = actions::assert_can_select_custom_path(&ctx, &game, kind.as_str()) {
        done(AddCustomPathResult::SelectionFailed(error.message));
        return;
    }
    let picker_game = game.clone();
    spawn(
        &game,
        move || {
            let picked = crate::services::file_dialog::FileDialog::new().pick_folder()?;
            Some(actions::add_custom_path(
                &ctx,
                &picker_game,
                &picked.to_string_lossy(),
            ))
        },
        move |result| match result {
            None => done(AddCustomPathResult::Canceled),
            Some(Ok(_)) => file_browser_operation(
                |ctx, game, progress| {
                    sync::sync_game(&ctx, &game, SyncTrigger::Manual, Some(progress), None, None)
                },
                move |result| {
                    done(match result {
                        Ok(r) if r.final_state == CloudSaveState::Conflict => {
                            AddCustomPathResult::SyncFailed("cloud_save_conflict".into())
                        }
                        Ok(_) => AddCustomPathResult::Added,
                        Err(error) => AddCustomPathResult::SyncFailed(error.message),
                    })
                },
            ),
            Some(Err(error)) => done(AddCustomPathResult::SelectionFailed(error.message)),
        },
    );
}

/// A location's Remove.
pub fn remove_custom_path(raw_path: String, done: Done<()>) {
    file_browser_operation(
        move |ctx, game, _| actions::remove_custom_path(&ctx, &game, &raw_path),
        move |result| done(result.map_err(|e| e.message)),
    );
}

/// "Confirm location" on an unresolved location: its rebind approval.
pub fn rebind_custom_path(raw_path: String, done: Done<()>) {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    if with(|c| {
        c.state.is_game_running
            || c.state.syncing
            || c.state.approval_selecting
            || c.state.approval_confirming
    }) {
        done(Err("cloud_save_custom_path_sync_active".into()));
        return;
    }
    let Some(ctx) = ctx() else { return };
    with(|c| {
        c.state.approval_error = None;
        c.state.approval_gate = true;
    });
    let worker_game = game.clone();
    spawn(
        &game,
        move || actions::create_rebind_approval(&ctx, &worker_game, &raw_path),
        move |result| {
            match result {
                Ok(approval) => {
                    with(|c| c.state.approval = Some(approval));
                    done(Ok(()));
                }
                Err(error) => {
                    if sync::is_cancellation(&error) {
                        log::warn!("[Cloud Save] Rebind cancelled: {error}");
                    } else {
                        log::error!("[Cloud Save] Rebind failed: {error}");
                    }
                    with(|c| c.state.approval_gate = false);
                    done(Err(error.message));
                }
            }
            render();
        },
    );
}

/// "Delete everything".
pub fn delete_all(done: Done<()>) {
    file_browser_operation(
        |ctx, game, _| actions::delete_game_cloud_save_data(&ctx, &game),
        move |result| done(result.map_err(|e| e.message)),
    );
}

/// The approval error's kind, from the error message.
fn approval_error_kind(error: &Error) -> &'static str {
    let m = &error.message;
    if m.contains("cloud_save_custom_path_custom_location_overlap") {
        "custom-overlap"
    } else if m.contains("cloud_save_custom_path_mapped_location_overlap") {
        "mapped-overlap"
    } else if m.contains("cloud_save_custom_path_remote_target_overlap") {
        "remote-target-overlap"
    } else if m.contains("cloud_save_custom_path_environment_unavailable") {
        "environment-unavailable"
    } else if m.contains("cloud_save_custom_path_foreign_environment") {
        "foreign-environment"
    } else if m.contains("cloud_save_custom_path_unreadable") {
        "unreadable"
    } else {
        "generic"
    }
}

/// The approval error's description key.
pub fn approval_error_key(error: Option<&str>, purpose: Option<&str>) -> Option<&'static str> {
    Some(match error? {
        "mapped-overlap" => "cloud_save_v2_custom_path_mapped_overlap_error_description",
        "custom-overlap" => "cloud_save_v2_custom_path_custom_overlap_error_description",
        "remote-target-overlap" => {
            "cloud_save_v2_custom_path_remote_target_overlap_error_description"
        }
        "environment-unavailable" => "cloud_save_v2_custom_path_environment_error_description",
        "foreign-environment" => "cloud_save_v2_custom_path_wine_environment_error_description",
        "unreadable" => "cloud_save_v2_custom_path_read_error_description",
        _ => match purpose {
            Some("manual-sync") => "cloud_save_v2_path_approval_manual_sync_error_description",
            Some("custom-path-rebind") => "cloud_save_v2_custom_path_rebind_error_description",
            _ => "cloud_save_v2_path_approval_error_description",
        },
    })
}

/// Big Picture's approval modal: the approval, its error key, selecting,
/// confirming.
pub fn bp_approval() -> Option<(CustomPathApproval, Option<&'static str>, bool, bool)> {
    with(|c| {
        c.state.approval.clone().map(|a| {
            (
                a,
                c.state.approval_error,
                c.state.approval_selecting,
                c.state.approval_confirming,
            )
        })
    })
}

/// `HYDRA_CLOUD_SAVE_MOCK_OPEN=approval*`: a made-up approval for Big
/// Picture, which reads the controller.
pub(super) fn open_mock_approval(approval: CustomPathApproval, failed: bool) {
    with(|c| {
        c.state.approval = Some(approval);
        c.state.approval_error = failed.then_some("generic");
    });
}

/// Big Picture's path pick: the path its file explorer picked (no system
/// dialog) goes through the same selection.
pub fn approval_select_path(path: String) {
    approval_select_with(move |_| Some(std::path::PathBuf::from(path)));
}

/// The approval's Select / Folder / File: the system dialog.
pub fn approval_select(file: bool) {
    approval_select_with(move |approval: &CustomPathApproval| {
        let mut dialog = crate::services::file_dialog::FileDialog::new();
        if let Some(start) = approval
            .selected_path
            .as_ref()
            .or(approval.suggested_path.as_ref())
        {
            dialog = dialog.set_directory(start);
        }
        if file {
            dialog.pick_file()
        } else {
            dialog.pick_folder()
        }
    });
}

fn approval_select_with(
    pick: impl FnOnce(&CustomPathApproval) -> Option<std::path::PathBuf> + Send + 'static,
) {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    let Some(approval) = with(|c| c.state.approval.clone()) else {
        return;
    };
    if with(|c| c.state.approval_selecting || c.state.approval_confirming) {
        return;
    }
    let Some(ctx) = ctx() else { return };
    with(|c| {
        c.state.approval_selecting = true;
        c.state.approval_error = None;
    });
    render();
    spawn(
        &game,
        move || {
            let picked = pick(&approval)?;
            Some(approval::select(
                &ctx,
                &approval.id,
                &picked.to_string_lossy(),
            ))
        },
        |result| {
            with(|c| {
                c.state.approval_selecting = false;
                match result {
                    Some(Ok(approval)) => c.state.approval = Some(approval),
                    Some(Err(error)) => c.state.approval_error = Some(approval_error_kind(&error)),
                    None => {}
                }
            });
            render();
        },
    );
}

/// The approval's confirm button.
pub fn approval_confirm() {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    let Some(approval) = with(|c| c.state.approval.clone()) else {
        return;
    };
    if with(|c| c.state.approval_selecting || c.state.approval_confirming) {
        return;
    }
    let Some(ctx) = ctx() else { return };
    with(|c| {
        c.state.approval_confirming = true;
        c.state.approval_error = None;
        if approval.purpose != "pre-launch" {
            c.state.syncing = true;
            c.state.sync_error = false;
            c.state.progress = None;
        }
    });
    render();
    let progress = progress_forwarder(&game);
    let worker_game = game.clone();
    let purpose = approval.purpose.clone();
    spawn(
        &game,
        move || -> Result<(Option<CustomPathApproval>, Option<CloudSaveState>, bool), (Error, bool)> {
            match purpose.as_str() {
                "custom-path-rebind" => {
                    let raw = actions::confirm_rebind_approval(&ctx, &approval.id, &worker_game).map_err(|e| (e, false))?;
                    let result = actions::sync_after_rebind(&ctx, &worker_game, &raw, Some(progress)).map_err(|e| (e, true))?;
                    Ok((None, Some(result.final_state), true))
                }
                "manual-sync" => match approval::sync_from_modal(&ctx, &worker_game, Some(&approval.id), Some(progress)) {
                    Ok(ModalSyncResult::ApprovalRequired(next)) => Ok((Some(next), None, true)),
                    Ok(ModalSyncResult::Completed(_)) => Ok((None, None, true)),
                    Err(error) => Err((error, true)),
                },
                _ => {
                    approval::confirm_pre_launch(&ctx, &approval.id).map_err(|e| (e, false))?;
                    Ok((approval::pending_for_game(&worker_game), None, false))
                }
            }
        },
        move |result| {
            let purpose = approval.purpose.as_str();
            match result {
                Ok((next, final_state, synced)) => {
                    with(|c| {
                        c.state.approval_gate = next.is_some();
                        c.state.approval = next;
                    });
                    if purpose == "custom-path-rebind" {
                        if final_state == Some(CloudSaveState::Conflict) {
                            with(|c| c.state.sync_error = true);
                            cloud_save_ui::toast_later(
                                crate::components::toast::Kind::Error,
                                tr("game_details.cloud_save_v2_custom_path_rebind_sync_error_title"),
                                Some(tr("game_details.cloud_save_v2_custom_path_rebind_sync_error_description")),
                            );
                        } else {
                            cloud_save_ui::toast_later(
                                crate::components::toast::Kind::Success,
                                tr("game_details.cloud_save_v2_custom_path_rebound"),
                                None,
                            );
                        }
                    }
                    if purpose == "pre-launch" {
                        // a confirmed pre-launch approval launches the game again.
                        let (shop, object_id) = (approval.game_id.shop.clone(), approval.game_id.object_id.clone());
                        crate::ui_thread::invoke(move |cx| crate::services::games::play(&shop, &object_id, cx));
                    }
                    if synced {
                        after_operation();
                    }
                }
                Err((error, rebound)) => {
                    if sync::is_cancellation(&error) {
                        log::warn!("[Cloud Save] Approval cancelled: {error}");
                    } else {
                        log::error!("[Cloud Save] Approval failed: {error}");
                    }
                    if purpose == "custom-path-rebind" && rebound {
                        let known = show_known_error(&error.message);
                        with(|c| {
                            c.state.approval = None;
                            c.state.approval_gate = false;
                            c.state.sync_error = !known;
                        });
                        if !known {
                            cloud_save_ui::toast_later(
                                crate::components::toast::Kind::Error,
                                tr("game_details.cloud_save_v2_custom_path_rebind_sync_error_title"),
                                Some(tr("game_details.cloud_save_v2_custom_path_rebind_sync_error_description")),
                            );
                        }
                    } else if purpose == "manual-sync" {
                        let known = show_known_error(&error.message);
                        with(|c| {
                            c.state.approval_error = (!known).then(|| approval_error_kind(&error));
                            c.state.sync_error = !known;
                        });
                    } else {
                        with(|c| c.state.approval_error = Some(approval_error_kind(&error)));
                    }
                    if rebound || purpose == "manual-sync" {
                        after_operation();
                    }
                }
            }
            with(|c| {
                c.state.approval_confirming = false;
                if purpose != "pre-launch" {
                    c.state.syncing = false;
                }
            });
            render();
        },
    );
}

/// Closes the approval (not while selecting or confirming).
pub fn approval_close() {
    if with(|c| c.state.approval_selecting || c.state.approval_confirming) {
        return;
    }
    let approval = with(|c| {
        let approval = c.state.approval.take();
        c.state.approval_error = None;
        if approval
            .as_ref()
            .is_some_and(|a| a.purpose == "manual-sync" || a.purpose == "custom-path-rebind")
        {
            c.state.approval_gate = false;
        }
        approval
    });
    if let Some(approval) = approval {
        let _ = approval::dismiss(&approval.id);
    }
    render();
}

/// Selects the approval's suggested path.
fn approval_use_suggested() {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    let Some(approval) = with(|c| c.state.approval.clone()) else {
        return;
    };
    let Some(path) = approval.suggested_path.clone() else {
        return;
    };
    let Some(ctx) = ctx() else { return };
    with(|c| c.state.approval_selecting = true);
    render();
    spawn(
        &game,
        move || approval::select(&ctx, &approval.id, &path),
        |result| {
            with(|c| {
                c.state.approval_selecting = false;
                match result {
                    Ok(approval) => c.state.approval = Some(approval),
                    Err(error) => c.state.approval_error = Some(approval_error_kind(&error)),
                }
            });
            render();
        },
    );
}

/// The cloud save screens' actions (`cloud_save_ui::CloudSaveActions`).
struct Backend;

impl CloudSaveActions for Backend {
    fn open_manager(&self) {
        open_manager();
    }

    fn sync(&self) {
        run_operation(None);
    }

    /// The page-open sync runs again once the modal closes (a RetroArch game
    /// waits for it).
    fn panel_closed(&self) {
        maybe_sync_on_page_open();
    }

    fn request_conflict_resolution(&self, _resolution: ConflictResolution) {}

    fn confirm_conflict_resolution(&self, resolution: ConflictResolution) {
        run_operation(Some(resolution));
    }

    fn cancel_conflict_resolution(&self) {}

    fn set_automatic_sync(&self, enabled: bool, done: Done<()>) {
        set_automatic(enabled, done);
    }

    fn open_file_browser(&self) {
        open_file_browser();
    }

    fn retry(&self) {
        refresh_file_details();
        refresh();
    }

    fn add_custom_path(&self, kind: CustomPathKind, done: Box<dyn FnOnce(AddCustomPathResult)>) {
        add_custom_path(kind, done);
    }

    fn remove_custom_path(&self, raw_path: &str, done: Done<()>) {
        remove_custom_path(raw_path.to_string(), done);
    }

    fn rebind_custom_path(&self, raw_path: &str, done: Done<()>) {
        rebind_custom_path(raw_path.to_string(), done);
    }

    fn delete_cloud_save(&self, done: Done<()>) {
        delete_all(done);
    }

    fn open_folder(&self, path: &str, done: Done<bool>) {
        let Some(game) = with(|c| c.state.game.clone()) else {
            return done(Ok(false));
        };
        let path = path.to_string();
        spawn(
            &game,
            move || {
                // the folder, or its nearest existing parent.
                let mut target = std::path::PathBuf::from(path);
                while !target.exists() {
                    match target.parent() {
                        Some(parent) => target = parent.to_path_buf(),
                        None => return false,
                    }
                }
                let opened = hydra_launch::open_path(&target.to_string_lossy());
                if !opened {
                    log::error!("[Cloud Save] Could not open the save folder");
                }
                opened
            },
            move |opened| done(Ok(opened)),
        );
    }

    fn approval_choose_path(&self, _approval_id: &str, kind: CustomPathKind) {
        if super::destinations::is_open() {
            super::destinations::select();
        } else {
            approval_select(kind == CustomPathKind::File);
        }
    }

    fn approval_use_suggested_path(&self, _approval_id: &str) {
        approval_use_suggested();
    }

    fn approval_confirm(&self, _approval_id: &str) {
        approval_confirm();
    }

    fn approval_dismiss(&self, _approval_id: &str) {
        approval_close();
    }
}

#[cfg(test)]
mod tests {
    use super::super::destinations::{bp_destinations, bp_panel_opened};
    use super::*;

    #[test]
    fn big_picture_loads_the_destinations_without_the_file_browser() {
        let in_flight = || with(|c| c.details_in_flight);
        with(|c| {
            c.state.game = Some(GameId::new("launchbox", "1"));
            c.state.access = "open";
            c.state.eligible = true;
            c.state.has_executable_path = true;
        });

        // a game without an emulator has no destinations to load
        bp_destinations();
        assert!(!in_flight());

        with(|c| c.state.provider = Some("retroarch"));
        bp_destinations();
        assert!(in_flight());

        // a refresh asked for meanwhile waits for its turn
        refresh_file_details();
        assert!(with(|c| c.details_queued));

        // drawing the panel again after a failure doesn't ask again
        with(|c| {
            c.details_in_flight = false;
            c.state.file_details_error = true;
        });
        bp_destinations();
        assert!(!in_flight());

        // opening the panel again does
        bp_panel_opened();
        assert!(in_flight());
    }
}
