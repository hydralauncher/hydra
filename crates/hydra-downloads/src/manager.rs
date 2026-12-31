//! The download manager: one transfer at a time, a queue and a paused list
//! (their order is the layout state), progress every 2 seconds, completion.
//!
//! The manager is shared between the UI thread (which only calls into it
//! from worker threads) and its own tokio runtime, where the HTTP transfers
//! run.
//!
//! Hoster and debrid links resolve in [`resolve`], multi-file downloads run
//! in [`batches`], and the debrid waiting/readiness flow is [`orchestrate`].

mod batches;
mod disk;
mod epic;
mod network;
mod orchestrate;
mod resolve;
mod torrent;
mod verify;

pub use disk::{
    DiskSpace, DiskUsage, MINIMUM_FREE_DISK_SPACE_BYTES, disk_usage, download_disk_space,
};
pub use epic::{EpicProgress, EpicTransfers};
pub use orchestrate::PlacementTarget;
pub use resolve::TorrentFiles;
pub use torrent::status::SEEDING as TORRENT_SEEDING;
pub use torrent::{SeedStatus, TorrentBridge};
pub use verify::{Verification, can_verify};

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use hydra_core::api::{HydraApi, Options as ApiOptions};
use hydra_core::repacks::{self, Downloader};
use hydra_db::{Db, SublevelCache, keys};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::errors::{DlError, is_debrid_pending};
use crate::http::{self, HttpDownloader, Phase};
use crate::layout::{self, Download, Layout};
use crate::torbox_batch::TorBoxBatch;

/// Download error keys the UI translates.
pub mod errors {
    pub const ARCHIVE_ORG_INVALID_FILE_URL: &str = "download_error_archive_org_invalid_file_url";
    pub const DOWNLOAD_LINK_RETURNED_WEB_PAGE: &str = "download_error_link_returned_web_page";
}

/// The running HTTP transfer: one downloader, or the TorBox batch downloader.
#[derive(Clone)]
pub(crate) enum Transfer {
    Http(HttpDownloader),
    TorBox(TorBoxBatch),
}

impl Transfer {
    fn set_max_download_speed(&self, limit: Option<u64>) {
        match self {
            Transfer::Http(d) => d.set_max_download_speed(limit),
            Transfer::TorBox(d) => d.set_max_download_speed(limit),
        }
    }

    fn pause(&self) {
        match self {
            Transfer::Http(d) => d.pause(),
            Transfer::TorBox(d) => d.pause(),
        }
    }

    async fn wait_for_idle(&self) {
        match self {
            Transfer::Http(d) => d.wait_for_idle().await,
            Transfer::TorBox(d) => d.wait_for_idle().await,
        }
    }

    fn cancel(&self, delete_file: bool) {
        match self {
            Transfer::Http(d) => d.cancel(delete_file),
            Transfer::TorBox(d) => d.cancel(delete_file),
        }
    }

    fn status(&self) -> Option<http::Status> {
        match self {
            Transfer::Http(d) => d.status(),
            Transfer::TorBox(d) => Some(d.status()),
        }
    }
}

/// What starting a download asks for.
#[derive(Clone, Debug)]
pub struct StartPayload {
    pub object_id: String,
    pub title: String,
    pub shop: String,
    pub download_path: String,
    pub downloader: Downloader,
    pub uri: String,
    pub parts: Option<Vec<String>>,
    pub automatically_extract: bool,
    pub automatically_delete_archive_files: bool,
    pub file_size: Option<String>,
    pub file_indices: Option<Vec<i64>>,
    pub selected_files_size: Option<u64>,
}

/// The live progress packet of the active download.
#[derive(Clone, Debug)]
pub struct Progress {
    pub download_speed: f64,
    /// Milliseconds; read it through [`crate::eta::Eta`].
    pub time_remaining: f64,
    pub num_peers: u64,
    pub num_seeds: u64,
    pub is_downloading_metadata: bool,
    pub is_checking_files: bool,
    pub is_reconnecting: bool,
    pub is_recovering: bool,
    pub recovery_progress: f64,
    pub progress: f64,
    pub game_id: String,
    pub download: Download,
    pub game: Option<Value>,
}

/// What the UI hears about.
pub enum Event {
    /// Live progress; `None` clears the live packet.
    Progress(Option<Progress>),
    /// The list changed.
    Updated,
    /// The download finished.
    Completed { title: String, game_id: String },
    /// Extraction progress (0..1)
    ExtractionProgress { game_id: String, progress: f64 },
    /// The extraction finished; `notify` publishes the OS and local
    /// notification.
    ExtractionComplete { game_id: String, notify: bool },
    /// The extraction failed.
    ExtractionFailed {
        game_id: String,
        failure: crate::extraction::Failure,
    },
    /// The torrents the engine seeds.
    SeedingStatus(Vec<SeedStatus>),
    /// The file verifications that run or found damage, by download id.
    Verifications(HashMap<String, Verification>),
    /// A verification finished: `damaged_bytes` is what it found missing or
    /// damaged (`None`: every file is intact).
    Verified {
        title: String,
        game_id: String,
        damaged_bytes: Option<f64>,
    },
    /// A verification stopped before it could tell (the disk could not be
    /// read, or the engine lost the torrent).
    VerifyFailed { game_id: String },
    /// A download stopped with an error nobody waited for (a start that fails
    /// answers its caller instead).
    Failed { game_id: String, error: String },
    /// The drive filled up.
    Halted { title: String, game_id: String },
    /// Archives left after an extraction that the user may delete.
    ArchiveDeletionPrompt { game_id: String, paths: Vec<String> },
    /// A classics (LaunchBox) download's files are in place (downloaded or
    /// extracted); the app links its ROMs or discs.
    ClassicsFilesReady {
        game_id: String,
        folder: std::path::PathBuf,
    },
}

type Listener = Box<dyn Fn(Event) + Send + Sync>;

#[derive(Default)]
struct Core {
    downloading_id: Option<String>,
    generation: u64,
    preparing: bool,
    http: Option<Transfer>,
    speed_limit: Option<u64>,
    /// The multi-file download in progress.
    batch: Option<batches::Batch>,
    /// Cancels the link resolution of the start.
    preparation: Option<CancellationToken>,
    /// The slot belongs to the Epic transfer.
    epic: bool,
    /// The slot belongs to a torrent.
    torrent: bool,
    advance_pending: bool,
    stale_active: Option<String>,
}

pub struct Manager {
    db: Arc<Db>,
    api: Option<Arc<HydraApi>>,
    runtime: tokio::runtime::Runtime,
    core: Mutex<Core>,
    /// Activations run one at a time.
    activation: Mutex<()>,
    listener: Listener,
    hosters: crate::hosters::Context,
    /// The downloaders that aren't turned off; `None` until the app knows.
    enabled_downloaders: Mutex<Option<Vec<Downloader>>>,
    /// Links resolved by the URL check, reused at start.
    prepared: Mutex<HashMap<String, resolve::PreparedJs>>,
    /// Real-Debrid preparations kept for the start that follows.
    prepared_real_debrid: Mutex<HashMap<String, resolve::PreparedRd>>,
    preparations: Mutex<orchestrate::Preparations>,
    awaiting_debrid: Mutex<SublevelCache<Download>>,
    /// The Epic downloader the app installs.
    epic: Mutex<Option<Arc<dyn EpicTransfers>>>,
    /// The libtorrent engine the app installs.
    torrent: Mutex<Option<Arc<dyn TorrentBridge>>>,
    /// The engine was started (with the network interface and speed limit
    /// applied).
    torrent_ready: AtomicBool,
    /// After a shutdown, requests fail with `torrent_shutdown` until
    /// `initialize_torrent`.
    torrent_closing: AtomicBool,
    /// The disk space checks (the last check, the queue held for space, …).
    disk: Mutex<disk::DiskState>,
    /// The resolved network interface binding.
    network_binding: Mutex<String>,
    /// The online flag, grace window and debounce of network changes.
    network: Mutex<network::NetworkState>,
    /// The active download's recent progress.
    eta: Mutex<crate::eta::Meter>,
    /// The file verifications that run or found damage, by download id.
    verifications: Mutex<HashMap<String, Verification>>,
    /// Tells a verification from an earlier one of the same download.
    verification_runs: AtomicU64,
    /// Held while a verification's end settles its torrent, so that a new one
    /// starts only after that. Taken before `verifications`.
    verification_turn: Mutex<()>,
    /// The user's TorBox token changed.
    torbox_changed: tokio::sync::Notify,
}

const TORBOX_HOSTERS_REFRESH: Duration = Duration::from_secs(6 * 60 * 60);
const TORBOX_HOSTERS_RETRY: Duration = Duration::from_secs(5 * 60);

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0)
}

fn downloader_of(d: &Download) -> Option<Downloader> {
    d.get("downloader")
        .and_then(Value::as_i64)
        .and_then(Downloader::from_i64)
}

fn is_http(downloader: Downloader) -> bool {
    downloader != Downloader::Torrent && downloader != Downloader::Epic
}

impl Manager {
    pub fn new(
        db: Arc<Db>,
        api: Option<Arc<HydraApi>>,
        user_data: &std::path::Path,
        listener: Listener,
    ) -> Arc<Manager> {
        crate::range_state::configure_directory(user_data.join("DownloadRanges"));
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("downloads")
            .enable_all()
            .build()
            .expect("downloads runtime");
        let hosters = crate::hosters::Context {
            api: api.clone(),
            user_data: user_data.to_path_buf(),
            scripts: Arc::new(crate::hosters::scripts::Scripts::open(
                user_data.join("Hosters"),
                Some(db.clone()),
            )),
        };
        Arc::new(Manager {
            db,
            api,
            runtime,
            core: Mutex::new(Core::default()),
            activation: Mutex::new(()),
            listener,
            hosters,
            enabled_downloaders: Mutex::new(None),
            prepared: Mutex::new(HashMap::new()),
            prepared_real_debrid: Mutex::new(HashMap::new()),
            preparations: Mutex::new(orchestrate::Preparations::default()),
            awaiting_debrid: Mutex::new(SublevelCache::new(keys::DOWNLOADS)),
            epic: Mutex::new(None),
            torrent: Mutex::new(None),
            torrent_ready: AtomicBool::new(false),
            torrent_closing: AtomicBool::new(false),
            disk: Mutex::new(disk::DiskState::default()),
            network_binding: Mutex::new(String::new()),
            network: Mutex::new(network::NetworkState::default()),
            verifications: Mutex::new(HashMap::new()),
            verification_runs: AtomicU64::new(0),
            verification_turn: Mutex::new(()),
            torbox_changed: tokio::sync::Notify::new(),
            eta: Mutex::default(),
        })
    }

    fn eta(&self) -> MutexGuard<'_, crate::eta::Meter> {
        self.eta.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The active download's [`Progress::time_remaining`].
    fn time_remaining(&self, id: &str, total: f64, completed: f64, speed: f64) -> f64 {
        self.eta().update(id, total, completed, speed)
    }

    fn emit(&self, event: Event) {
        (self.listener)(event);
    }

    fn core(&self) -> std::sync::MutexGuard<'_, Core> {
        self.core.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn has_active_download(&self) -> bool {
        self.core().downloading_id.is_some()
    }

    pub fn active_download_id(&self) -> Option<String> {
        self.core().downloading_id.clone()
    }

    pub fn set_speed_limit(&self, bytes_per_second: Option<u64>) {
        {
            let mut core = self.core();
            core.speed_limit = bytes_per_second;
            if let Some(http) = core.http.as_ref() {
                http.set_max_download_speed(bytes_per_second);
            }
        }
        self.apply_torrent_speed_limit(bytes_per_second);
    }

    /// The downloaders the feature flags leave on. The others refuse to start
    /// or resume; a transfer already running goes on.
    pub fn set_enabled_downloaders(&self, enabled: Vec<Downloader>) {
        *self
            .enabled_downloaders
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(enabled);
    }

    /// The hoster scripts.
    pub fn hoster_scripts(&self) -> &Arc<crate::hosters::scripts::Scripts> {
        &self.hosters.scripts
    }

    /// The downloads' runtime.
    pub fn runtime(&self) -> &tokio::runtime::Handle {
        self.runtime.handle()
    }

    /// An error for a downloader that is turned off, by a feature flag or in
    /// the Hosters settings.
    pub(crate) fn assert_downloader_enabled(&self, downloader: Downloader) -> Result<(), DlError> {
        let enabled = self
            .enabled_downloaders
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let flag_is_off = downloader.feature_flag().is_some()
            && enabled
                .as_ref()
                .is_some_and(|enabled| !enabled.contains(&downloader));
        if flag_is_off || hydra_core::hosters::is_off(downloader) {
            return Err(DlError::msg(format!(
                "{} downloads are turned off.",
                downloader.name()
            )));
        }
        Ok(())
    }

    // ---- starting a download

    /// Ok(()) or the error key/message for the toast.
    pub fn start_game_download(self: &Arc<Self>, payload: StartPayload) -> Result<(), String> {
        if hydra_core::test_mode::block("download start") {
            let _ = payload;
            return Ok(());
        }
        let game_key = format!("{}:{}", payload.shop, payload.object_id);
        log::info!(
            "[Downloads] Start requested for {game_key} (downloader={})",
            payload.downloader.number()
        );
        let mut download = self.new_download_record(&payload);

        let mut wrote = false;
        let result = (|| -> Result<(), DlError> {
            self.assert_downloader_enabled(payload.downloader)?;
            self.check_parts(&payload)?;
            let in_background = Self::prepares_real_debrid_in_background(&download);
            if !in_background {
                self.validate_or_mark_pending(&mut download)?;
            }
            hydra_core::library_actions::prepare_game_entry(
                &self.db,
                &game_key,
                &payload.title,
                &payload.object_id,
                &payload.shop,
            )
            .map_err(|e| DlError::msg(e.to_string()))?;
            self.cancel_runtime(&game_key);
            layout::put(&self.db, &download);
            wrote = true;
            if download.get("awaitingDebrid").and_then(Value::as_bool) == Some(true) {
                self.save_awaiting(&download, &|| true);
                Ok(())
            } else if in_background {
                self.prepare_and_start(download.clone())
            } else {
                self.start_prepared(download.clone(), None)
            }
        })();
        if let Err(error) = result {
            if wrote {
                self.cancel_runtime(&game_key);
                let _ = self.db.delete_in(keys::DOWNLOADS, &game_key);
                layout::remove(&self.db, &game_key, &layout::all(&self.db));
                self.emit(Event::Updated);
            }
            if error.is_known() {
                log::error!("Failed to start download with expected download error: {error}");
            } else {
                log::error!("[Downloads] Failed to start download: {error}");
            }
            return Err(crate::errors::describe(&error, payload.downloader));
        }
        self.register_download(&payload, game_key);
        Ok(())
    }

    /// Checked like a start, then queued without starting (a running queue
    /// continues with it).
    pub fn add_game_to_queue(self: &Arc<Self>, payload: StartPayload) -> Result<(), String> {
        if hydra_core::test_mode::block("download queue add") {
            let _ = payload;
            return Ok(());
        }
        let game_key = format!("{}:{}", payload.shop, payload.object_id);
        let mut download = self.new_download_record(&payload);
        let prepared = (|| -> Result<(), DlError> {
            self.assert_downloader_enabled(payload.downloader)?;
            self.check_parts(&payload)?;
            if !Self::prepares_real_debrid_in_background(&download) {
                self.validate_or_mark_pending(&mut download)?;
            }
            hydra_core::library_actions::prepare_game_entry(
                &self.db,
                &game_key,
                &payload.title,
                &payload.object_id,
                &payload.shop,
            )
            .map_err(|e| DlError::msg(e.to_string()))?;
            self.cancel_runtime(&game_key);
            Ok(())
        })();
        if let Err(error) = prepared {
            log::error!("Failed to validate download URL for queue: {error}");
            return Err(crate::errors::describe(&error, payload.downloader));
        }
        layout::put(&self.db, &download);
        self.enqueue_prepared(download);
        self.register_download(&payload, game_key);
        Ok(())
    }

    /// The record a start or add-to-queue writes.
    fn new_download_record(&self, payload: &StartPayload) -> Download {
        let parsed_size = payload.file_size.as_deref().and_then(repacks::parse_bytes);
        let mut download: Download = json!({
            "shop": payload.shop,
            "objectId": payload.object_id,
            "status": "paused",
            "progress": 0,
            "bytesDownloaded": 0,
            "downloadPath": payload.download_path,
            "downloader": payload.downloader.number(),
            "uri": payload.uri,
            "folderName": null,
            "shouldSeed": false,
            "timestamp": now_ms(),
            "queued": false,
            "pinnedToHero": false,
            "extracting": false,
            "automaticallyExtract": payload.automatically_extract,
            "automaticallyDeleteArchiveFiles": payload.automatically_delete_archive_files,
            "selectedFilesSize": payload.selected_files_size,
            "fileSize": payload.selected_files_size.or(parsed_size),
            "customTrackers": self.global_trackers(),
        })
        .as_object()
        .cloned()
        .unwrap_or_default();
        if let Some(parts) = payload.parts.as_ref() {
            download.insert("parts".into(), json!(parts));
        }
        if let Some(indices) = payload.file_indices.as_ref() {
            download.insert("fileIndices".into(), json!(indices));
        }
        download
    }

    /// Multi-part groups only for hosters that support them, and only with the
    /// feature on.
    fn check_parts(&self, payload: &StartPayload) -> Result<(), DlError> {
        let Some(parts) =
            crate::debrid::files::download_parts(&payload.uri, payload.parts.as_deref())?
        else {
            return Ok(());
        };
        let _ = parts;
        if !repacks::is_multipart_downloader(payload.downloader) {
            return Err(DlError::msg(
                "This downloader does not support multi-part downloads.",
            ));
        }
        self.runtime
            .block_on(crate::hosters::assert_multipart_enabled(&self.hosters))
    }

    /// `create_game`, then POST /games/{shop}/{objectId}/download.
    fn register_download(&self, payload: &StartPayload, game_key: String) {
        if let Some(api) = self.api.clone() {
            let db = self.db.clone();
            let (shop, object_id) = (payload.shop.clone(), payload.object_id.clone());
            std::thread::spawn(move || {
                if let Some(Value::Object(game)) = db.get_in::<Value>(keys::GAMES, &game_key) {
                    let _ = hydra_core::library_actions::create_game(&db, &api, &game);
                }
                let _ = api.post(
                    &format!("/games/{shop}/{object_id}/download"),
                    &Value::Null,
                    ApiOptions::public(),
                );
            });
        }
    }

    /// The manual list and the globalTrackersUrl list, each when its append
    /// switch is on.
    fn global_trackers(&self) -> Vec<String> {
        crate::global_trackers::get(&self.db)
    }

    // ---- orchestrator

    fn queue_download(&self, download: Download, target: Option<usize>) -> Download {
        let mut download = download;
        download.remove("debridQueueOnly");
        download.remove("debridQueuePosition");
        let next = layout::as_queued(download);
        layout::put(&self.db, &next);
        let downloads = layout::all(&self.db);
        let state = layout::normalized(&self.db, &downloads);
        let id = layout::id(&next);
        let queue = layout::with_inserted_id(&state.queue_order, &id, target);
        let paused = state
            .paused_order
            .into_iter()
            .filter(|e| *e != id)
            .collect();
        layout::set_queues(&self.db, &downloads, queue, paused);
        self.clear_queue_verify_attempt(&id);
        next
    }

    fn has_active_transfer(&self, downloads: &[Download]) -> bool {
        self.has_active_download() || downloads.iter().any(|d| layout::status(d) == "active")
    }

    /// After a completion, a failure or a full disk: the queue waits while the
    /// next download's drive is too full; a start that fails parks that
    /// download and the next one is tried.
    fn activate_next_queued(self: &Arc<Self>) {
        self.core().advance_pending = true;
        let _ = self.activate_next(false, true);
    }

    /// After a pause or a cancel: no disk hold there; a full drive halts the
    /// download once it runs.
    fn start_next_queued(self: &Arc<Self>) {
        self.core().advance_pending = true;
        let _ = self.activate_next(false, false);
    }

    /// For a start, a resume or add-to-queue: no disk hold, and a start that
    /// fails stops here with the error for the caller (the start's toast).
    pub(crate) fn activate_next_queued_checked(self: &Arc<Self>) -> Result<(), DlError> {
        self.activate_next(true, false)
    }

    fn activate_next(self: &Arc<Self>, stop_on_error: bool, hold: bool) -> Result<(), DlError> {
        loop {
            let downloads = layout::all(&self.db);
            if self.has_active_transfer(&downloads) {
                if self.has_active_download() {
                    self.core().advance_pending = false;
                }
                return Ok(());
            }
            let state = layout::normalized(&self.db, &downloads);
            let Some(next) = layout::next_queued(&downloads, &state) else {
                self.core().advance_pending = false;
                self.release_disk_hold();
                self.emit(Event::Updated);
                return Ok(());
            };
            if hold && self.should_hold_queued(&next) {
                return Ok(());
            }
            self.release_disk_hold();
            let id = layout::id(&next);
            let downloader = downloader_of(&next);
            match self.activate_download_checked(next) {
                Ok(Some(_)) => {
                    self.core().advance_pending = false;
                    self.emit(Event::Updated);
                    return Ok(());
                }
                Ok(None) => {}
                Err(error) if stop_on_error => return Err(error),
                Err(error) => self.emit(Event::Failed {
                    game_id: id,
                    error: match downloader {
                        Some(downloader) => crate::errors::describe(&error, downloader),
                        None => error.message(),
                    },
                }),
            }
        }
    }

    /// [`Self::activate_download_checked`], with a failed start logged.
    fn activate_download(self: &Arc<Self>, download: Download) -> Option<Download> {
        self.activate_download_checked(download).ok().flatten()
    }

    /// Marks it active and starts the transfer. `Ok(None)` when it now waits
    /// for its debrid service to prepare the files.
    pub(crate) fn activate_download_checked(
        self: &Arc<Self>,
        download: Download,
    ) -> Result<Option<Download>, DlError> {
        // a start releases the disk hold
        self.release_disk_hold();
        let id = layout::id(&download);
        {
            let core = self.core();
            // A repeated manual action keeps the downloader that owns the slot.
            if core.downloading_id.as_deref() == Some(id.as_str()) && !core.preparing {
                return Ok(Some(download));
            }
        }
        let original = download.clone();
        let mut active = download;
        for key in [
            "debridQueueOnly",
            "debridQueuePosition",
            "debridPreparationDeadline",
        ] {
            active.remove(key);
        }
        active.insert("awaitingDebrid".into(), json!(false));
        active.insert("debridAutoResume".into(), json!(false));
        active.insert("status".into(), json!("active"));
        active.insert("queued".into(), json!(false));
        active.insert("pinnedToHero".into(), json!(false));
        active.insert("extracting".into(), json!(false));
        active.insert("extractionProgress".into(), json!(0));
        active.insert("timestamp".into(), json!(now_ms()));
        layout::put(&self.db, &active);
        if let Err(error) = self.start_download(&active) {
            if downloader_of(&active).is_some_and(|d| is_debrid_pending(&error, d)) {
                let mut waiting = active.clone();
                for key in ["debridAutoResume", "debridPreparationDeadline"] {
                    match original.get(key) {
                        Some(value) => waiting.insert(key.into(), value.clone()),
                        None => waiting.remove(key),
                    };
                }
                self.save_awaiting(&waiting, &|| true);
                return Ok(None);
            }
            log::error!("[Downloads] Could not start {id}: {error}");
            // An Epic start wrote its error code into the record (epic.error).
            let active = match layout::get(&self.db, &id) {
                Some(saved) if downloader_of(&saved) == Some(Downloader::Epic) => saved,
                _ => active,
            };
            let failed = layout::as_paused(active, "error");
            layout::put(&self.db, &failed);
            let downloads = layout::all(&self.db);
            let state = layout::normalized(&self.db, &downloads);
            let mut paused = vec![id.clone()];
            paused.extend(state.paused_order.into_iter().filter(|e| *e != id));
            layout::set_queues(
                &self.db,
                &downloads,
                state.queue_order.into_iter().filter(|e| *e != id).collect(),
                paused,
            );
            self.emit(Event::Updated);
            return Err(error);
        }
        Ok(Some(active))
    }

    /// Resolves the link(s), then the transfer runs on the downloads runtime.
    fn start_download(self: &Arc<Self>, download: &Download) -> Result<(), DlError> {
        self.eta().reset();
        let id = layout::id(download);
        let downloader =
            downloader_of(download).ok_or_else(|| DlError::msg("Unknown downloader"))?;
        self.assert_downloader_enabled(downloader)?;
        if downloader == Downloader::Epic {
            return self.start_epic_download(download, &id);
        }
        if downloader == Downloader::Torrent {
            return self.start_torrent_download(download, &id);
        }
        if !is_http(downloader) {
            return Err(DlError::msg(format!(
                "TODO(downloads): {} downloads are not supported yet",
                downloader.name()
            )));
        }
        let signal = CancellationToken::new();
        let generation = {
            let mut core = self.core();
            core.generation += 1;
            if let Some(previous) = core.preparation.replace(signal.clone()) {
                previous.cancel();
            }
            core.downloading_id = Some(id.clone());
            core.preparing = true;
            core.http = None;
            core.batch = None;
            core.epic = false;
            core.torrent = false;
            core.generation
        };
        let mut download = download.clone();
        let result = self.runtime.block_on(self.start_http_download(
            &mut download,
            &id,
            generation,
            &signal,
        ));
        let mut core = self.core();
        if core.generation != generation {
            // Paused, cancelled or restarted during the preparation.
            return Ok(());
        }
        let reset = |core: &mut Core| {
            core.preparing = false;
            core.downloading_id = None;
            core.http = None;
            core.batch = None;
        };
        match result {
            // An aborted manifest lookup can return without a downloader.
            Ok(()) if core.preparing && signal.is_cancelled() => {
                reset(&mut core);
                Err(DlError::Aborted)
            }
            Ok(()) => Ok(()),
            Err(error) => {
                reset(&mut core);
                Err(error)
            }
        }
    }

    fn handle_runtime_error(self: &Arc<Self>, id: &str, error: &str, generation: u64) {
        {
            let mut core = self.core();
            let current = core.generation == generation
                && core.downloading_id.as_deref().is_none_or(|d| d == id);
            if !current {
                log::info!("[Downloads] Ignoring stale download error for {id}: {error}");
                return;
            }
            log::error!("[Downloads] Download failed for {id}: {error}");
            core.downloading_id = None;
            core.preparing = false;
            core.http = None;
            core.batch = None;
            core.epic = false;
            core.torrent = false;
        }
        self.emit(Event::Progress(None));
        if let Some(mut download) = layout::get(&self.db, id) {
            download.insert("status".into(), json!("error"));
            download.insert("queued".into(), json!(false));
            download.insert("pinnedToHero".into(), json!(false));
            download.insert("extracting".into(), json!(false));
            layout::put(&self.db, &download);
            let downloads = layout::all(&self.db);
            let state = layout::record(&self.db);
            let mut paused = vec![id.to_string()];
            paused.extend(state.paused_order.into_iter().filter(|e| e != id));
            layout::set_queues(
                &self.db,
                &downloads,
                state.queue_order.into_iter().filter(|e| e != id).collect(),
                paused,
            );
        }
        self.emit(Event::Failed {
            game_id: id.to_string(),
            error: error.to_string(),
        });
        self.emit(Event::Updated);
        let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
        self.activate_next_queued();
    }

    /// Stops the transfer, keeps its progress.
    fn pause_runtime(&self, id: &str) {
        let (http, generation, epic, torrent) = {
            let mut core = self.core();
            if core.downloading_id.as_deref() != Some(id) {
                return;
            }
            core.generation += 1;
            if let Some(preparation) = core.preparation.take() {
                preparation.cancel();
            }
            (
                core.http.clone(),
                core.generation,
                std::mem::take(&mut core.epic),
                std::mem::take(&mut core.torrent),
            )
        };
        if epic {
            // Legendary resumes from its own chunk state; the record keeps the progress.
            self.stop_epic(id);
        }
        if torrent {
            // libtorrent keeps the pieces; the record keeps the progress.
            let _ = self.pause_torrent(id);
        }
        if let Some(http) = http {
            http.pause();
            self.runtime.block_on(http.wait_for_idle());
            if let Err(error) = self.persist_paused_js_progress(id, generation) {
                log::error!("[Downloads] Could not save the paused progress: {error}");
            }
        }
        let mut core = self.core();
        if core.generation == generation {
            core.downloading_id = None;
            core.preparing = false;
            core.http = None;
            core.batch = None;
        }
    }

    /// Stops the transfer and deletes its partial file.
    fn cancel_runtime(&self, id: &str) {
        self.prepared_rd().remove(id);
        let http = {
            let mut core = self.core();
            if core.downloading_id.as_deref() != Some(id) {
                drop(core);
                // a download that isn't running here: a torrent the engine may
                // still seed lets go of it.
                if layout::get(&self.db, id)
                    .is_some_and(|d| downloader_of(&d) == Some(Downloader::Torrent))
                {
                    self.cancel_torrent(id);
                }
                return;
            }
            // Invalidate an in-flight preparation so a late answer can't
            // start a downloader after the cancel.
            core.generation += 1;
            if let Some(preparation) = core.preparation.take() {
                preparation.cancel();
            }
            core.batch = None;
            if std::mem::take(&mut core.epic) {
                drop(core);
                self.stop_epic(id);
                core = self.core();
            }
            if std::mem::take(&mut core.torrent) {
                drop(core);
                self.cancel_torrent(id);
                core = self.core();
            }
            core.http.take()
        };
        if let Some(http) = http {
            if http.status().is_none_or(|s| s.phase != Phase::Complete) {
                http.pause();
            }
            self.runtime.block_on(http.wait_for_idle());
            http.cancel(true);
        }
        let mut core = self.core();
        core.downloading_id = None;
        core.preparing = false;
        drop(core);
        self.emit(Event::Progress(None));
    }

    fn pause_download(
        self: &Arc<Self>,
        download: Download,
        reason: &str,
        start_next: bool,
    ) -> Download {
        let id = layout::id(&download);
        self.invalidate_background_start(&id);
        if layout::is_active_like(&download) {
            self.pause_runtime(&id);
            self.emit(Event::Progress(None));
        }
        let saved = layout::get(&self.db, &id).unwrap_or(download);
        let mut next = layout::as_paused(saved, if reason == "error" { "error" } else { "paused" });
        next.insert("debridAutoResume".into(), json!(false));
        for key in [
            "debridQueueOnly",
            "debridQueuePosition",
            "debridPreparationDeadline",
        ] {
            next.remove(key);
        }
        layout::put(&self.db, &next);
        let downloads = layout::all(&self.db);
        let state = layout::normalized(&self.db, &downloads);
        let paused = layout::with_inserted_id(&state.paused_order, &id, Some(0));
        layout::set_queues(
            &self.db,
            &downloads,
            state.queue_order.into_iter().filter(|e| *e != id).collect(),
            paused,
        );
        if start_next && !self.has_active_download() {
            self.start_next_queued();
        }
        self.emit(Event::Updated);
        next
    }

    /// A pause or cancel aborts a preparation of this download first, so it
    /// releases the activation it holds.
    fn interrupt_preparation(&self, id: &str) {
        self.invalidate_background_start(id);
        let mut core = self.core();
        if core.downloading_id.as_deref() == Some(id) && core.preparing {
            core.generation += 1;
            if let Some(preparation) = core.preparation.take() {
                preparation.cancel();
            }
            if core.epic {
                drop(core);
                self.stop_epic(id);
            }
        }
    }

    /// A TorBox ZIP that can't resume needs the user's confirmation
    /// (`confirmed`).
    pub fn pause_by_id_confirmed(
        self: &Arc<Self>,
        shop: &str,
        object_id: &str,
        confirmed: bool,
    ) -> bool {
        let id = format!("{shop}:{object_id}");
        if !confirmed && self.requires_pause_confirmation(&id) {
            return false;
        }
        self.interrupt_preparation(&id);
        let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
        let Some(download) = layout::get(&self.db, &id) else {
            return false;
        };
        self.pause_download(download, "paused", true);
        if !self.has_active_download() {
            self.core().advance_pending = false;
        }
        true
    }

    /// `strategy`: "interruptActive" | "queueIfActive" | "queue"
    pub fn resume(
        self: &Arc<Self>,
        shop: &str,
        object_id: &str,
        strategy: &str,
        target: Option<usize>,
    ) -> bool {
        match self.resume_checked(shop, object_id, strategy, target) {
            Ok(resumed) => resumed,
            Err(error) => {
                log::error!("[Downloads] Could not resume {shop}:{object_id}: {error}");
                false
            }
        }
    }

    /// A download waiting for its debrid service checks readiness first
    /// (outside the activation lock).
    pub fn resume_checked(
        self: &Arc<Self>,
        shop: &str,
        object_id: &str,
        strategy: &str,
        target: Option<usize>,
    ) -> Result<bool, DlError> {
        if hydra_core::test_mode::block("download resume") {
            let _ = (shop, object_id, strategy, target);
            return Ok(false);
        }
        let id = format!("{shop}:{object_id}");
        log::info!("[Downloads] Resume requested for {id} (strategy={strategy})");
        let preparation = self.begin_preparation(&id)?;
        let result = (|| {
            let Some(download) = layout::get(&self.db, &id) else {
                return Ok(false);
            };
            if let Some(downloader) = downloader_of(&download) {
                self.assert_downloader_enabled(downloader)?;
            }
            let progress = download
                .get("progress")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            if !matches!(layout::status(&download), "paused" | "active" | "error")
                || (progress == 1.0 && downloader_of(&download) != Some(Downloader::Epic))
            {
                return Ok(false);
            }
            if !self.is_current(&preparation) {
                return Ok(false);
            }
            let Some(ready) = self.ready_for_resume(download, strategy, target, &preparation)?
            else {
                return Ok(false);
            };
            let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
            self.activate_resumed(ready, strategy, target, &preparation)
        })();
        self.dispose(&preparation);
        result
    }

    fn activate_resumed(
        self: &Arc<Self>,
        ready: Download,
        strategy: &str,
        target: Option<usize>,
        preparation: &orchestrate::Preparation,
    ) -> Result<bool, DlError> {
        if !self.is_current(preparation) {
            return Ok(false);
        }
        let id = layout::id(&ready);
        let downloads = layout::all(&self.db);
        let active = downloads
            .iter()
            .find(|d| layout::is_active_like(d) && layout::id(d) != id)
            .cloned();
        if strategy == "queue" || (active.is_some() && strategy == "queueIfActive") {
            let queue_only = ready.get("debridQueueOnly").and_then(Value::as_bool) == Some(true);
            let mut queued = ready;
            queued.insert("debridAutoResume".into(), json!(false));
            queued.remove("debridPreparationDeadline");
            self.queue_download(queued, if strategy == "queue" { target } else { Some(0) });
            let result = if strategy == "queue" && !queue_only {
                self.activate_next_queued_checked()
            } else {
                Ok(())
            };
            self.emit(Event::Updated);
            return result.map(|()| true);
        }
        if let Some(active) = active.clone() {
            self.pause_download(active, "paused", false);
        }
        if self.activate_download_checked(ready)?.is_none() {
            if !self.is_current(preparation) {
                return Ok(false);
            }
            // the interrupted download starts again
            if let Some(previous) = active
                && self.activate_download(previous.clone()).is_some()
            {
                layout::remove(&self.db, &layout::id(&previous), &layout::all(&self.db));
                self.emit(Event::Updated);
            }
            return Ok(false);
        }
        let downloads = layout::all(&self.db);
        layout::remove(&self.db, &id, &downloads);
        self.emit(Event::Updated);
        Ok(true)
    }

    /// Sign-out: stops whatever is running without touching the queue.
    pub fn stop_active(&self) {
        self.core().advance_pending = false;
        if let Some(id) = self.active_download_id() {
            self.cancel_runtime(&id);
        }
    }

    /// Before quitting: stops the running transfer and saves its progress,
    /// leaving it active so the next start resumes it.
    pub fn pause_active_for_quit(&self) {
        if let Some(id) = self.active_download_id() {
            self.pause_runtime(&id);
        }
    }

    /// Stops, marks it "removed", starts the next one.
    pub fn cancel_by_id(self: &Arc<Self>, shop: &str, object_id: &str) -> bool {
        let id = format!("{shop}:{object_id}");
        // a PS4 PKG extraction stops with the download
        crate::ps4_pkg::cancel(&id);
        self.interrupt_preparation(&id);
        let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
        let Some(download) = layout::get(&self.db, &id) else {
            return false;
        };
        let was_active = layout::is_active_like(&download);
        self.cancel_runtime(&id);
        let mut removed = download;
        removed.insert("status".into(), json!("removed"));
        for (key, value) in [
            ("queued", false),
            ("pinnedToHero", false),
            ("shouldSeed", false),
            ("extracting", false),
            ("awaitingDebrid", false),
            ("debridAutoResume", false),
        ] {
            removed.insert(key.into(), json!(value));
        }
        for key in [
            "debridQueueOnly",
            "debridQueuePosition",
            "debridPreparationDeadline",
        ] {
            removed.remove(key);
        }
        layout::put(&self.db, &removed);
        let downloads: Vec<Download> = layout::all(&self.db)
            .into_iter()
            .filter(|d| layout::id(d) != id)
            .collect();
        layout::remove(&self.db, &id, &downloads);
        if was_active {
            self.start_next_queued();
            return true;
        }
        self.emit(Event::Updated);
        true
    }

    /// `set_queue_position`, `set_paused_position` and
    /// `move_download_placement` are in `manager/orchestrate.rs`.
    pub fn layout(&self) -> Layout {
        layout::sync(&self.db, &layout::all(&self.db))
    }

    pub fn downloads(&self) -> Vec<Download> {
        layout::all(&self.db)
    }

    // ---- TorBox's hosters

    /// Call it after the user's TorBox token changed.
    pub fn torbox_account_changed(&self) {
        self.torbox_changed.notify_one();
    }

    /// Offers TorBox for the links of every hoster it supports, while the user
    /// has an account.
    async fn keep_torbox_hosters_updated(&self) {
        loop {
            let mut wait = TORBOX_HOSTERS_REFRESH;
            if self.tokens().torbox.is_none() {
                hydra_core::hosters::set_torbox_domains(None);
            } else {
                match crate::debrid::torbox::hoster_domains().await {
                    Ok(domains) => {
                        log::info!("[TorBox] {} hoster domains", domains.len());
                        hydra_core::hosters::set_torbox_domains(Some(domains));
                    }
                    Err(error) => {
                        log::warn!("[TorBox] Could not get the hosters: {error}");
                        wait = TORBOX_HOSTERS_RETRY;
                    }
                }
            }
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                () = self.torbox_changed.notified() => {}
            }
        }
    }

    // ---- startup

    /// Startup: normalizes the saved downloads and restores the interrupted
    /// one.
    pub fn bootstrap(self: &Arc<Self>) {
        // (a Big Picture test run starts no transfer: no hoster scripts, no
        // GoFile guest account, no seeding, no resumed download)
        let test_run = hydra_core::test_mode::skip(
            "download resume, seeding, hoster scripts, GoFile guest token",
        );
        if !test_run {
            let hosters = self.hosters.clone();
            // The script gets its own guest token with the first GoFile link.
            if !hosters.scripts.has(Downloader::Gofile) {
                let hosters = hosters.clone();
                self.runtime
                    .spawn(async move { crate::hosters::gofile::initialize(&hosters).await });
            }
            self.runtime
                .spawn(async move { hosters.scripts.keep_updated().await });
            let this = self.clone();
            self.runtime
                .spawn(async move { this.keep_torbox_hosters_updated().await });
        }
        let downloads = layout::all(&self.db);
        let mut interrupted: Option<String> = None;
        for download in &downloads {
            let mut next = download.clone();
            if next.get("extracting").and_then(Value::as_bool) == Some(true) {
                next.insert("extracting".into(), json!(false));
            }
            if next.get("pinnedToHero").and_then(Value::as_bool) == Some(true) {
                next.insert("pinnedToHero".into(), json!(false));
            }
            let awaiting = download.get("awaitingDebrid").and_then(Value::as_bool) == Some(true);
            normalize_awaiting_startup(&mut next);
            if layout::status(&next) == "active" {
                next.insert("status".into(), json!("paused"));
                next.insert("queued".into(), json!(interrupted.is_none()));
                if !awaiting && interrupted.is_none() {
                    interrupted = Some(layout::id(&next));
                }
            }
            if layout::is_terminal(&next)
                && next.get("queued").and_then(Value::as_bool) == Some(true)
            {
                next.insert("queued".into(), json!(false));
            }
            if next != *download {
                layout::put(&self.db, &next);
            }
        }
        // the torrents that were seeding seed again
        if !test_run {
            self.resume_startup_seeds();
        }
        let downloads = layout::all(&self.db);
        let state = layout::sync(&self.db, &downloads);
        let restore = match interrupted {
            Some(id) => downloads.into_iter().find(|d| layout::id(d) == id),
            None => layout::next_queued(&downloads, &state),
        };
        if let Some(download) = restore
            && !test_run
        {
            self.resume_at_startup(download, &state);
        }
    }

    /// The download to resume, started at once. A failure is only logged, so
    /// the download stays paused in the queue (not an error) for the user to
    /// resume. An Epic start keeps the error code its record carries.
    pub(crate) fn resume_at_startup(self: &Arc<Self>, download: Download, state: &Layout) {
        let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
        match self.activate_download_checked(download.clone()) {
            Ok(Some(_)) => {
                layout::remove(&self.db, &layout::id(&download), &layout::all(&self.db));
            }
            Ok(None) => {}
            Err(_) if downloader_of(&download) != Some(Downloader::Epic) => {
                layout::put(&self.db, &download);
                layout::save(&self.db, state);
            }
            Err(_) => {}
        }
        self.emit(Event::Updated);
    }

    // ---- watching the downloads (every 2 seconds)

    pub fn watch(self: &Arc<Self>) {
        let (id, http, preparing, epic, torrent, generation) = {
            let core = self.core();
            (
                core.downloading_id.clone(),
                core.http.clone(),
                core.preparing,
                core.epic,
                core.torrent,
                core.generation,
            )
        };
        self.retry_queue_held();
        let Some(id) = id else {
            self.retry_pending_advance();
            return;
        };
        let Some(download) = layout::get(&self.db, &id) else {
            log::warn!(
                "[Downloads] Download entry for {id} no longer exists, cancelling orphaned download"
            );
            self.cancel_runtime(&id);
            return;
        };
        let game: Option<Value> = self.db.get_in(keys::GAMES, &id);
        if epic {
            self.watch_epic(&id, download, game, preparing, generation);
            return;
        }
        if torrent {
            self.watch_torrent(&id, download, game, generation);
            return;
        }
        if preparing {
            self.emit(Event::Progress(Some(Progress {
                download_speed: 0.0,
                time_remaining: crate::eta::UNKNOWN,
                num_peers: 0,
                num_seeds: 0,
                is_downloading_metadata: true,
                is_checking_files: false,
                is_reconnecting: false,
                is_recovering: false,
                recovery_progress: 0.0,
                progress: 0.0,
                game_id: id,
                download,
                game,
            })));
            return;
        }
        let Some(_transfer) = http else { return };
        let Some((updated, js)) = self.js_progress(&id, &download) else {
            return;
        };
        let progress = updated
            .get("progress")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let complete = js.phase == Phase::Complete;
        if matches!(js.phase, Phase::Active | Phase::Complete) {
            let core = self.core();
            if core.generation != generation || core.downloading_id.as_deref() != Some(id.as_str())
            {
                return;
            }
            layout::put(&self.db, &updated);
        }
        let packet = Progress {
            download_speed: js.speed,
            time_remaining: self.time_remaining(
                &id,
                js.file_size.unwrap_or(0.0),
                js.bytes as f64,
                js.speed,
            ),
            num_peers: 0,
            num_seeds: 0,
            is_downloading_metadata: false,
            is_checking_files: false,
            is_reconnecting: js.is_reconnecting,
            is_recovering: js.is_recovering,
            recovery_progress: js.recovery_progress,
            progress,
            game_id: id.clone(),
            download: updated.clone(),
            game: game.clone(),
        };
        let live = disk::Live {
            bytes_downloaded: Some(js.bytes as f64),
            file_size: js.file_size,
        };
        if self.halt_if_storage_full(&updated, game.as_ref(), &id, Some(live)) {
            return;
        }
        self.emit(Event::Progress(Some(packet)));
        if complete {
            self.handle_completion(updated, game);
        }
    }

    fn retry_pending_advance(self: &Arc<Self>) {
        {
            let core = self.core();
            if !core.advance_pending || core.downloading_id.is_some() || core.preparing {
                return;
            }
        }
        if self.queue_held_for_disk() {
            return;
        }
        let Ok(_activation) = self.activation.try_lock() else {
            return;
        };
        let stale = layout::all(&self.db)
            .iter()
            .find(|d| {
                layout::status(d) == "active"
                    && d.get("awaitingDebrid").and_then(Value::as_bool) != Some(true)
            })
            .map(layout::id);
        if let Some(stale) = stale {
            let confirmed = {
                let mut core = self.core();
                if core.downloading_id.is_some() {
                    return;
                }
                if core.stale_active.as_deref() == Some(stale.as_str()) {
                    core.stale_active = None;
                    true
                } else {
                    core.stale_active = Some(stale.clone());
                    false
                }
            };
            if !confirmed {
                return;
            }
            let Some(record) = layout::get(&self.db, &stale) else {
                return;
            };
            self.queue_download(record, Some(0));
        } else {
            self.core().stale_active = None;
        }
        self.activate_next_queued();
    }

    /// A finished HTTP download (no seeding).
    fn handle_completion(self: &Arc<Self>, download: Download, game: Option<Value>) {
        let id = layout::id(&download);
        let title = game
            .as_ref()
            .and_then(|g| g.get("title"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        self.emit(Event::Completed {
            title,
            game_id: id.clone(),
        });
        let extract = download
            .get("automaticallyExtract")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut done = download;
        done.insert("status".into(), json!("complete"));
        done.insert("shouldSeed".into(), json!(false));
        done.insert("queued".into(), json!(false));
        done.insert("pinnedToHero".into(), json!(false));
        done.insert("extracting".into(), json!(extract));
        layout::put(&self.db, &done);
        self.emit(Event::Updated);
        self.cancel_runtime(&id);
        self.record_installer_size(&done);
        if extract {
            self.extract(&id);
        } else {
            let this = self.clone();
            let id = id.clone();
            std::thread::spawn(move || {
                this.bind_executable(&id);
                this.auto_link_classics_discs(&id);
            });
        }
        let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
        self.activate_next_queued();
    }

    /// For a classics (LaunchBox) download, the folder its files are in goes to
    /// the app, which links the ROMs or discs found there (hydra-emulators).
    pub(crate) fn auto_link_classics_discs(&self, id: &str) {
        if !id.starts_with("launchbox:") {
            return;
        }
        let Some(download) = layout::get(&self.db, id) else {
            return;
        };
        let (Some(base), Some(folder)) = (
            download.get("downloadPath").and_then(Value::as_str),
            download
                .get("folderName")
                .and_then(Value::as_str)
                .filter(|f| !f.is_empty()),
        ) else {
            return;
        };
        let folder = std::path::Path::new(base).join(folder);
        if folder.exists() {
            self.emit(Event::ClassicsFilesReady {
                game_id: id.to_string(),
                folder,
            });
        }
    }

    /// The download folder's size in `installerSizeInBytes`, measured in the
    /// background.
    pub(crate) fn record_installer_size(&self, download: &Download) {
        let (Some(base), Some(folder)) = (
            download.get("downloadPath").and_then(Value::as_str),
            download
                .get("folderName")
                .and_then(Value::as_str)
                .filter(|f| !f.is_empty()),
        ) else {
            return;
        };
        let path = std::path::Path::new(base).join(folder);
        let (db, id) = (self.db.clone(), layout::id(download));
        std::thread::spawn(move || {
            let size = crate::extraction::directory_size(&path);
            if db.get_in::<Value>(keys::GAMES, &id).is_none() {
                return;
            }
            let _ = hydra_core::library_actions::update_game_record(&db, &id, |game| {
                game.insert("installerSizeInBytes".into(), json!(size));
            });
        });
    }

    /// Binds the executable of the download's game; the library reloads when
    /// it binds one.
    pub(crate) fn bind_executable(&self, id: &str) {
        let (Some(api), Some((shop, object_id))) = (self.api(), id.split_once(':')) else {
            return;
        };
        let before: Option<serde_json::Value> = self.db.get_in(hydra_db::keys::GAMES, id);
        let had = before
            .as_ref()
            .and_then(|g| g.get("executablePath"))
            .and_then(serde_json::Value::as_str)
            .is_some_and(|s| !s.is_empty());
        if hydra_core::executables::search_and_bind(&self.db, &api, shop, object_id).is_some()
            && !had
        {
            self.emit(Event::Updated);
        }
    }

    /// Extracts the download on a worker thread (also the "Extract" action).
    pub fn extract(self: &Arc<Self>, id: &str) {
        let (this, db, id) = (self.clone(), self.db.clone(), id.to_string());
        if let Some(mut download) = layout::get(&db, &id) {
            download.insert("extracting".into(), json!(true));
            layout::put(&db, &download);
            self.emit(Event::Updated);
        }
        std::thread::Builder::new()
            .name("extraction".into())
            .spawn(move || crate::extraction::Extraction::new(this, db, id).handle())
            .expect("extraction thread");
    }

    /// The Downloads page's Extract: one at a time per game, a seeding torrent
    /// stops seeding while its files are extracted and seeds again after; a
    /// folder's extraction doesn't notify.
    pub fn extract_game_download(self: &Arc<Self>, id: &str) -> bool {
        let extraction =
            || crate::extraction::Extraction::new(self.clone(), self.db.clone(), id.into());
        let download = layout::get(&self.db, id);
        let game: Option<Value> = self.db.get_in(keys::GAMES, id);
        let (Some(mut download), Some(_)) = (download, game) else {
            extraction().fail(
                "Could not start extraction because download metadata is missing",
                None,
                crate::extraction::Failure::Other,
            );
            return false;
        };
        if !crate::extraction::claim_requested(id) {
            return true;
        }
        let original = download.clone();
        download.insert("extracting".into(), json!(true));
        layout::put(&self.db, &download);
        self.emit(Event::Updated);
        if download
            .get("folderName")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            crate::extraction::release_requested(id);
            extraction().fail(
                "No downloaded file was found to extract",
                None,
                crate::extraction::Failure::FileNotFound,
            );
            return false;
        }
        let pause_seeding = downloader_of(&original) == Some(Downloader::Torrent)
            && original.get("shouldSeed").and_then(Value::as_bool) == Some(true)
            && layout::status(&original) == "seeding";
        if pause_seeding {
            // a check that runs ends too: it must not take the torrent that
            // seeds again after the extraction for its result
            self.instead_of_verifying(id, || {
                self.pause_seeding(id).inspect_err(|error| {
                    log::error!(
                        "[extractGameDownload] Failed to pause seeding before extraction {error}"
                    );
                })
            });
        }
        let (this, db, id) = (self.clone(), self.db.clone(), id.to_string());
        std::thread::Builder::new()
            .name("extraction".into())
            .spawn(move || {
                crate::extraction::Extraction::new(this.clone(), db, id.clone()).handle_requested();
                crate::extraction::release_requested(&id);
                if pause_seeding && let Err(error) = this.resume_seeding(&original) {
                    log::error!(
                        "[extractGameDownload] Failed to resume seeding after extraction {error}"
                    );
                }
            })
            .expect("extraction thread");
        true
    }

    /// Extracts, then runs `after` (a seeding torrent seeds again).
    pub(crate) fn extract_then(self: &Arc<Self>, id: &str, after: impl FnOnce() + Send + 'static) {
        let (this, db, id) = (self.clone(), self.db.clone(), id.to_string());
        if let Some(mut download) = layout::get(&db, &id) {
            download.insert("extracting".into(), json!(true));
            layout::put(&db, &download);
            self.emit(Event::Updated);
        }
        std::thread::Builder::new()
            .name("extraction".into())
            .spawn(move || {
                crate::extraction::Extraction::new(this, db, id).handle();
                after();
            })
            .expect("extraction thread");
    }

    pub(crate) fn emit_event(&self, event: Event) {
        self.emit(event);
    }

    pub(crate) fn api(&self) -> Option<Arc<HydraApi>> {
        self.api.clone()
    }

    /// The watch loop thread (every 2 seconds), and the debrid readiness
    /// watcher next to it.
    pub fn spawn_watch_loop(self: &Arc<Self>) {
        self.spawn_debrid_watch_loop();
        let this = self.clone();
        std::thread::Builder::new()
            .name("download-watcher".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(2000));
                    this.watch();
                    // first, so a check that ended is settled before the
                    // seed status is read (its torrent would count as seeding)
                    this.watch_verifications();
                    // the seed status
                    this.watch_seeds();
                }
            })
            .expect("download watcher");
    }
}

/// A download that waited for its debrid service resumes waiting only
/// inside its preparation window.
fn normalize_awaiting_startup(download: &mut Download) {
    if download.get("awaitingDebrid").and_then(Value::as_bool) != Some(true) {
        return;
    }
    let clear = |download: &mut Download| {
        download.insert("debridAutoResume".into(), json!(false));
        for key in [
            "debridQueueOnly",
            "debridQueuePosition",
            "debridPreparationDeadline",
        ] {
            download.remove(key);
        }
    };
    if layout::is_terminal(download) {
        download.insert("awaitingDebrid".into(), json!(false));
        clear(download);
        return;
    }
    download.insert("status".into(), json!("paused"));
    download.insert("queued".into(), json!(false));
    let deadline = download
        .get("debridPreparationDeadline")
        .and_then(Value::as_f64)
        .filter(|d| d.is_finite());
    if download.get("debridAutoResume").and_then(Value::as_bool) == Some(true)
        && deadline.is_none_or(|d| d <= now_ms())
    {
        clear(download);
    }
}
