//! Managed Epic installs in the app: the managed services, their stop and
//! the shutdown, and the import of the Epic Games Store's installs after a
//! library sync, over hydra-epic's `Runtime`, `InstallationService`,
//! `DownloadService` and `CloudSaves`.
//!
//! The services are built once the Epic integration starts (`epic::init`);
//! the download queue reaches the install service through [`transfers`].
//! Everything here blocks: callers are worker threads.
//!
//! Test switches: `HYDRA_EPIC_DRY_RUN=1` makes the runtime skip every
//! Legendary install and command (no Epic download, `import`, `verify` or
//! `sync-saves`), and `HYDRA_EPIC_STORE_PATH=<folder>` replaces both
//! `%PROGRAMDATA%` and `%LOCALAPPDATA%` for the Epic Games Store scan, so a
//! fixture stands in for the store's install records.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use hydra_db::keys;
use hydra_downloads::layout::{self, Download};
use hydra_downloads::manager::{EpicProgress, EpicTransfers};
use hydra_epic::cloud_saves::{CloudSaveState, CloudSaves, SaveHost};
use hydra_epic::download::{DownloadHost, DownloadService};
use hydra_epic::error::Result;
use hydra_epic::installation::Target;
use hydra_epic::runtime::{Host, Runtime};
use hydra_epic::service::{InstallationService, Library, OwnedImport};
use hydra_epic::session::{Context, SessionProvider};
use hydra_epic::{Cancel, EpicError, managed, store_installs};
use serde_json::{Map, Value};

use super::epic::{self, Shared};

/// The managed services: the runtime, the installation service, the
/// downloads and the cloud saves.
pub struct Managed {
    pub runtime: Arc<Runtime>,
    /// The install modal's options and preparations (not used yet).
    #[allow(dead_code)]
    pub installation: Arc<InstallationService>,
    pub downloads: Arc<DownloadService>,
    pub saves: Arc<CloudSaves>,
}

static MANAGED: OnceLock<Managed> = OnceLock::new();

/// The per-game locks of [`with_automatic_save_provider_lock`].
static PROVIDER_LOCKS: Mutex<Option<std::collections::HashMap<String, Arc<Mutex<()>>>>> =
    Mutex::new(None);

/// Turning one automatic save provider (Epic or Hydra) on and the other off
/// happens one game change at a time.
/// Blocking: call from a worker.
pub fn with_automatic_save_provider_lock<T>(object_id: &str, task: impl FnOnce() -> T) -> T {
    let lock = PROVIDER_LOCKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Default::default)
        .entry(object_id.to_string())
        .or_default()
        .clone();
    let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
    task()
}

/// Epic's automatic sync turned on turns Hydra's off for the game (the two
/// are mutually exclusive). Blocking.
pub fn set_epic_cloud_save_settings(
    object_id: &str,
    automatic_sync: bool,
    save_path: Option<Option<String>>,
) -> Result<()> {
    let saves = managed()
        .map(|m| m.saves.clone())
        .ok_or_else(|| EpicError::new("integration-unavailable"))?;
    if !automatic_sync {
        return saves.set_settings(object_id, automatic_sync, save_path);
    }
    with_automatic_save_provider_lock(object_id, || {
        saves.set_settings(object_id, automatic_sync, save_path)?;
        if let Some(ctx) = hydra_cloud_save::ctx::try_ctx()
            && let Err(error) = hydra_cloud_save::automatic::set_enabled(
                &ctx,
                &hydra_cloud_save::model::GameId::new("epic", object_id),
                false,
            )
        {
            log::error!("[Epic] Failed to turn Hydra's automatic save sync off: {error}");
        }
        Ok(())
    })
}
/// The shutdown is running: nothing new starts.
static CLOSING: AtomicBool = AtomicBool::new(false);
/// A stop is running.
static STOPPING: AtomicBool = AtomicBool::new(false);
/// Callers of [`stop_blocking`] share the running stop (one at a time).
static STOP: Mutex<()> = Mutex::new(());

pub fn managed() -> Option<&'static Managed> {
    MANAGED.get()
}

/// No shutdown and no stop running: new work may start.
fn accepting() -> bool {
    !CLOSING.load(Ordering::SeqCst) && !STOPPING.load(Ordering::SeqCst)
}

/// The database and the API client, captured on the UI thread by `build`
/// (`app::db()` / `app::api()` only work there).
static HANDLES: OnceLock<(Arc<hydra_db::Db>, Arc<hydra_core::api::HydraApi>)> = OnceLock::new();

pub(crate) fn db() -> Arc<hydra_db::Db> {
    HANDLES.get().expect("epic_managed::build ran").0.clone()
}

// ---- the hosts the services run against ---------------------------------

/// The runtime's host: the session store and `current`.
struct AppHost {
    shared: Arc<Shared>,
}

impl Host for AppHost {
    fn user_data(&self) -> &Path {
        &self.shared.user_data
    }

    fn provider(&self) -> &SessionProvider {
        &self.shared.provider
    }

    fn target_current(&self, target: &Target) -> bool {
        accepting()
            && if target.local_only {
                epic::local_current(&target.context)
            } else {
                epic::sync_current(&target.context)
            }
    }
}

/// The installation service's host: the link, ownership and game records.
struct AppLibrary;

impl Library for AppLibrary {
    fn capture(&self, cancel: &Cancel) -> Result<Context> {
        if !accepting() {
            return Err(EpicError::cancelled());
        }
        epic::capture_blocking(cancel)
    }

    fn capture_local(&self) -> Option<Context> {
        epic::capture_local()
    }

    fn current(&self, context: &Context) -> bool {
        accepting() && epic::sync_current(context)
    }

    fn own_game(
        &self,
        context: &Context,
        object_id: &str,
        cancel: &Cancel,
    ) -> Result<Option<OwnedImport>> {
        cancel.check()?;
        let api = HANDLES
            .get()
            .map(|h| h.1.clone())
            .ok_or_else(EpicError::cancelled)?;
        epic::own_import(&api, context, object_id)
    }

    fn get_game(&self, object_id: &str) -> Option<Map<String, Value>> {
        db().get_in(keys::GAMES, &keys::game("epic", object_id))
    }

    fn update_game(
        &self,
        object_id: &str,
        patch: &mut dyn FnMut(&Map<String, Value>) -> Result<Map<String, Value>>,
    ) -> Result<Option<Map<String, Value>>> {
        let mut failure = None;
        let updated = hydra_core::library_actions::update_game_record(
            &db(),
            &keys::game("epic", object_id),
            |game| match patch(game) {
                Ok(fields) => game.extend(fields),
                Err(error) => failure = Some(error),
            },
        )
        .map_err(|_| EpicError::new("persistence-failed"))?;
        match failure {
            Some(error) => Err(error),
            None => Ok(updated),
        }
    }
}

fn is_running(shop: &str, object_id: &str) -> bool {
    super::games::is_running_now(&keys::game(shop, object_id))
}

/// The download service's host: the downloads sublevel and the queue.
struct AppDownloads;

impl DownloadHost for AppDownloads {
    fn get_download(&self, id: &str) -> Option<Download> {
        layout::get(&db(), id)
    }

    fn put_download(&self, _id: &str, download: &Download) {
        layout::put(&db(), download);
    }

    fn start_prepared(&self, download: Download) -> Result<()> {
        let manager =
            super::downloads::manager().ok_or_else(|| EpicError::new("legendary-unavailable"))?;
        manager.accept_prepared_epic(download);
        Ok(())
    }

    fn enqueue_prepared(&self, download: Download) -> Result<()> {
        let manager =
            super::downloads::manager().ok_or_else(|| EpicError::new("legendary-unavailable"))?;
        manager.enqueue_prepared(download);
        Ok(())
    }

    /// The game runs, or a managed install has a save session.
    fn is_game_running(&self, object_id: &str) -> bool {
        is_running("epic", object_id) || managed().is_some_and(|m| m.saves.has_session(object_id))
    }

    fn free_space(&self, directory: &Path) -> Option<u64> {
        fs2::available_space(directory).ok()
    }

    fn after_game_updated(&self) {
        crate::ui_thread::invoke(crate::shell::reload_library);
    }
}

/// The cloud save service's host.
struct AppSaves;

impl SaveHost for AppSaves {
    fn games(&self) -> Vec<Map<String, Value>> {
        db().values(keys::GAMES).unwrap_or_default()
    }

    fn is_game_running(&self, shop: &str, object_id: &str) -> bool {
        is_running(shop, object_id)
    }

    /// A game's Epic cloud save state changed.
    fn emit(&self, state: &CloudSaveState) {
        let state = state.clone();
        crate::ui_thread::invoke(move |cx| on_cloud_save_state(state, cx));
    }
}

/// Builds the managed services: called once by `epic::init` with the
/// session store.
pub(crate) fn build(shared: Arc<Shared>) {
    let _ = HANDLES.set((crate::app::db(), crate::app::api()));
    if MANAGED.get().is_some() {
        return;
    }
    let user_data = shared.user_data.clone();
    let runtime = Arc::new(Runtime::new(Arc::new(AppHost { shared })));
    let installation = Arc::new(InstallationService::new(
        runtime.clone(),
        Arc::new(AppLibrary),
    ));
    let downloads = DownloadService::new(installation.clone(), Arc::new(AppDownloads));
    let saves = CloudSaves::new(installation.clone(), Arc::new(AppSaves));
    let _ = MANAGED.set(Managed {
        runtime,
        installation,
        downloads,
        saves,
    });
    if let Some(managed) = MANAGED.get() {
        // the Linux compatibility runtime (Linux x64 only)
        super::epic_linux::build(&user_data, managed);
    }
}

// ---- the download queue's Epic downloader --------------------------------

/// How long a queued Epic download waits for the integration to start (the
/// queue resumes downloads before `epic::init` has run).
const READY_WAIT: Duration = Duration::from_secs(10);

/// The Epic download service as the download queue sees it.
struct Transfers;

impl EpicTransfers for Transfers {
    fn start(
        &self,
        download: &Download,
        on_failure: Box<dyn Fn(String) + Send + Sync>,
        is_current: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> std::result::Result<(), String> {
        let deadline = Instant::now() + READY_WAIT;
        let managed = loop {
            if let Some(managed) = managed() {
                break managed;
            }
            if Instant::now() >= deadline {
                return Err("legendary-unavailable".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        if !accepting() {
            return Err("operation-cancelled".into());
        }
        managed
            .downloads
            .start_runtime(download, on_failure, is_current)
            .map_err(|e| e.0)
    }

    fn progress(&self, download: &Download) -> Option<EpicProgress> {
        let progress = managed()?.downloads.progress(download)?;
        Some(EpicProgress {
            download: progress.download,
            progress: progress.progress,
            download_speed: progress.download_speed,
            time_remaining: progress.time_remaining,
            is_downloading_metadata: progress.is_downloading_metadata,
            is_checking_files: progress.is_checking_files,
        })
    }

    fn stop(&self, id: &str) {
        if let Some(managed) = managed() {
            managed.downloads.stop(Some(id));
        }
    }
}

/// The Epic downloader the download queue installs at startup.
pub fn transfers() -> Arc<dyn EpicTransfers> {
    Arc::new(Transfers)
}

// ---- stop and shutdown --------------------------------------------------

/// The save syncs, the Legendary process trees and the install stop, the
/// active Epic download pauses and the queued ones leave the queue, then
/// the managed workspaces lose their credentials. Blocks until done: run it
/// on a worker. `Err` when the credentials cleanup failed (the integration
/// turns `cleanup-failed`).
pub(crate) fn stop_blocking() -> std::result::Result<(), String> {
    let _one = STOP.lock().unwrap_or_else(|e| e.into_inner());
    STOPPING.store(true, Ordering::SeqCst);
    if let Some(managed) = managed() {
        managed.saves.invalidate();
        managed.runtime.stop();
        managed.downloads.stop(None);
        super::epic_launch::clear_sessions();
    }
    if let Some(manager) = super::downloads::manager() {
        manager.pause_epic_downloads();
    }
    let mut result = Ok(());
    if let Some(shared) = epic::shared()
        && let Err(error) = managed::cleanup_all_credentials(&shared.user_data)
    {
        log::error!("[epic] managed credentials cleanup failed: {error}");
        epic::set_cleanup_failed();
        result = Err("cleanup-failed".to_string());
    }
    STOPPING.store(false, Ordering::SeqCst);
    result
}

/// [`stop_blocking`] without waiting (auth changes, a new sign-in).
pub(crate) fn stop_in_background() {
    if managed().is_none() {
        return;
    }
    std::thread::Builder::new()
        .name("epic-managed-stop".into())
        .spawn(stop_blocking)
        .ok();
}

/// Before the quit: the Epic playtime observed so far is flushed, nothing
/// new starts, then the stop. On a failure the integration is usable again
/// (the app stays open) and `Err` says why.
pub fn shutdown() -> std::result::Result<(), String> {
    CLOSING.store(true, Ordering::SeqCst);
    super::epic_launch::drain_playtime();
    let result = if managed().is_some() {
        stop_blocking()
    } else {
        Ok(())
    };
    if result.is_err() {
        CLOSING.store(false, Ordering::SeqCst);
        super::epic_launch::restore_playtime_after_failed_shutdown();
    }
    result
}

/// Takes back a [`shutdown`] that stopped nothing (no managed Epic
/// integration), for a quit called off afterwards: Epic works again. False
/// when it stopped Epic's operations, which only a new start brings back.
pub fn resume_after_shutdown() -> bool {
    if managed().is_some() {
        return false;
    }
    CLOSING.store(false, Ordering::SeqCst);
    super::epic_launch::restore_playtime_after_failed_shutdown();
    true
}

/// The quit's Epic step already ran (the quit gate): before_quit skips it.
static SHUT_DOWN: AtomicBool = AtomicBool::new(false);

pub(crate) fn mark_shut_down() {
    SHUT_DOWN.store(true, Ordering::SeqCst);
}

pub(crate) fn is_shut_down() -> bool {
    SHUT_DOWN.load(Ordering::SeqCst)
}

// ---- the Epic Games Store's installs -------------------------------------

/// One store scan at a time; later syncs reuse it.
static IMPORTING: AtomicBool = AtomicBool::new(false);

/// `%PROGRAMDATA%` and `%LOCALAPPDATA%`, or the `HYDRA_EPIC_STORE_PATH` fixture.
fn store_roots() -> (Option<PathBuf>, Option<PathBuf>) {
    if let Some(fixture) = std::env::var_os("HYDRA_EPIC_STORE_PATH").filter(|v| !v.is_empty()) {
        let fixture = PathBuf::from(fixture);
        return (Some(fixture.clone()), Some(fixture));
    }
    (
        std::env::var_os("PROGRAMDATA").map(PathBuf::from),
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
    )
}

/// After a library sync merged: owned Epic games the Epic Games Store
/// already installed become installed here (their download button turns
/// into Play).
pub(crate) fn schedule_store_import() {
    if managed().is_none() || IMPORTING.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("epic-store-import".into())
        .spawn(|| {
            let imported = import_store_installations(&Cancel::new());
            IMPORTING.store(false, Ordering::SeqCst);
            if imported > 0 {
                crate::ui_thread::invoke(crate::shell::reload_library);
            }
        });
    if spawned.is_err() {
        IMPORTING.store(false, Ordering::SeqCst);
    }
}

/// The store import: the number of games adopted.
fn import_store_installations(cancel: &Cancel) -> usize {
    let Some(managed) = managed() else {
        return 0;
    };
    let (program_data, local_app_data) = store_roots();
    let installations =
        store_installs::list(program_data.as_deref(), local_app_data.as_deref(), cancel);
    if installations.is_empty() {
        return 0;
    }
    let db = db();
    let games: Vec<Map<String, Value>> = db.values(keys::GAMES).unwrap_or_default();
    store_installs::import_all(
        &installations,
        &games,
        &|object_id| layout::get(&db, &keys::game("epic", object_id)).is_some(),
        &|object_id, store| {
            managed.downloads.import_store_installation(
                object_id,
                &store.artifact_id,
                &store.install_location,
                cancel,
            )
        },
        cancel,
    )
}

/// `HYDRA_DEV_EPIC_STORE_SCAN=1` (with `HYDRA_EPIC_STORE_PATH`): log the
/// store installs the scan finds, then try to adopt the first one whatever
/// the library says, to see the ownership check answer (the link is read
/// through the UI thread, like a real import).
pub(crate) fn dev_store_scan() {
    if std::env::var_os("HYDRA_DEV_EPIC_STORE_SCAN").is_none() || managed().is_none() {
        return;
    }
    std::thread::spawn(|| {
        let cancel = Cancel::new();
        let (program_data, local_app_data) = store_roots();
        let installations =
            store_installs::list(program_data.as_deref(), local_app_data.as_deref(), &cancel);
        eprintln!("[epic] dev store scan: {} install(s)", installations.len());
        for store in &installations {
            eprintln!(
                "[epic] dev store scan: {} {:?}:{:?} at {}",
                store.artifact_id, store.namespace, store.item_id, store.install_location
            );
        }
        let Some((store, managed)) = installations.first().zip(managed()) else {
            return;
        };
        let object_id = format!(
            "{}:{}",
            store.namespace.as_deref().unwrap_or_default(),
            store.item_id.as_deref().unwrap_or_default()
        );
        let result = managed.downloads.import_store_installation(
            &object_id,
            &store.artifact_id,
            &store.install_location,
            &cancel,
        );
        eprintln!("[epic] dev store scan: import {object_id}: {result:?}");
    });
}

// ---- Epic cloud saves ----------------------------------------------------

thread_local! {
    /// The last state each game's Epic cloud section was sent.
    static CLOUD_STATES: std::cell::RefCell<std::collections::HashMap<String, CloudSaveState>> =
        Default::default();
}

fn on_cloud_save_state(state: CloudSaveState, cx: &mut gpui::App) {
    CLOUD_STATES.with(|s| {
        s.borrow_mut()
            .insert(state.epic_object_id.clone(), state.clone())
    });
    cx.refresh_windows();
}

/// The last pushed Epic cloud save state of a game (UI thread).
pub fn cloud_save_state(object_id: &str) -> Option<CloudSaveState> {
    CLOUD_STATES.with(|s| s.borrow().get(object_id).cloned())
}

/// The Epic cloud settings apply: an imported Epic game with a managed
/// install, while the Epic cloud save service runs.
pub fn cloud_settings_available(game: Option<&Map<String, Value>>) -> bool {
    let Some(game) = game else {
        return false;
    };
    managed().is_some()
        && game.get("shop").and_then(Value::as_str) == Some("epic")
        && game.get("isDeleted").and_then(Value::as_bool) != Some(true)
        && game.get("hasActiveEpicImport").and_then(Value::as_bool) == Some(true)
        && game
            .get("epicInstallation")
            .is_some_and(|i| !i.is_null() && i != &Value::Bool(false))
}
