//! Torrent downloads through the libtorrent engine (`status`,
//! `seed_status`, `action`), pause and cancel, seeding after completion and
//! its pause/resume, the seed status watcher, the startup seeds, the
//! download speed limit and the network interface.
//!
//! The engine is the app's [`TorrentBridge`] (hydra-torrent in the app, a
//! fake in tests). Nothing here starts it until a torrent needs it; the
//! first request applies the network interface and the speed limit.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use hydra_core::repacks::Downloader;
use hydra_db::keys;
use serde_json::{Value, json};

use super::{Event, Manager, Progress, downloader_of};
use crate::errors::DlError;
use crate::layout::{self, Download};

pub const TORRENT_START_TIMEOUT: Duration = Duration::from_millis(10_000);
pub const SELECTIVE_TORRENT_START_TIMEOUT: Duration = Duration::from_millis(60_000);
pub const SELECTIVE_TORRENT_METADATA_TIMEOUT_MS: u64 = 60_000;
/// The default timeout of an engine request.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_millis(10_000);

/// libtorrent's torrent states (kept whole: FINISHED and DOWNLOADING
/// document the values).
#[allow(dead_code)]
pub mod status {
    pub const CHECKING_FILES: i64 = 1;
    pub const DOWNLOADING_METADATA: i64 = 2;
    pub const DOWNLOADING: i64 = 3;
    pub const FINISHED: i64 = 4;
    pub const SEEDING: i64 = 5;
    pub const CHECKING_RESUME_DATA: i64 = 7;

    pub fn is_verifying(status: i64) -> bool {
        status == CHECKING_FILES || status == CHECKING_RESUME_DATA
    }
}

/// The torrent engine as the manager sees it: its JSON request API.
pub trait TorrentBridge: Send + Sync {
    /// The engine's result for `method`, or its error code (`torrent_timeout`,
    /// `torrent_shutdown`, …).
    fn request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String>;
    /// Stops the session (before quitting).
    fn shutdown(&self);
}

/// A `seed_status` row: one torrent the engine seeds.
#[derive(Clone, Debug, PartialEq)]
pub struct SeedStatus {
    pub game_id: String,
    pub folder_name: String,
    pub file_size: f64,
    pub progress: f64,
    pub upload_speed: f64,
    pub num_peers: u64,
    pub num_seeds: u64,
    pub status: i64,
}

fn number(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

impl SeedStatus {
    pub fn from_json(value: &Value) -> Option<Self> {
        Some(SeedStatus {
            game_id: value.get("gameId")?.as_str()?.to_string(),
            folder_name: value
                .get("folderName")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            file_size: number(value, "fileSize"),
            progress: number(value, "progress"),
            upload_speed: number(value, "uploadSpeed"),
            num_peers: number(value, "numPeers") as u64,
            num_seeds: number(value, "numSeeds") as u64,
            status: value.get("status").and_then(Value::as_i64).unwrap_or(0),
        })
    }
}

pub(super) fn selected_indices(download: &Download) -> Option<Vec<Value>> {
    download
        .get("fileIndices")
        .and_then(Value::as_array)
        .filter(|indices| !indices.is_empty())
        .cloned()
}

/// The engine's start payload for a torrent download, and its start
/// timeout.
pub fn start_payload(download: &Download, id: &str) -> (Value, Duration) {
    let indices = selected_indices(download);
    let selective = indices.is_some();
    let mut payload = json!({
        "action": "start",
        "game_id": id,
        "url": download.get("uri").cloned().unwrap_or(Value::Null),
        "save_path": download.get("downloadPath").cloned().unwrap_or(Value::Null),
        "trackers": download.get("customTrackers").cloned().unwrap_or(Value::Null),
    });
    if let Some(indices) = indices {
        payload["file_indices"] = json!(indices);
        payload["metadata_timeout_ms"] = json!(SELECTIVE_TORRENT_METADATA_TIMEOUT_MS);
    }
    let timeout = if selective {
        SELECTIVE_TORRENT_START_TIMEOUT
    } else {
        TORRENT_START_TIMEOUT
    };
    (payload, timeout)
}

/// The payload that resumes seeding.
pub fn resume_seeding_payload(download: &Download) -> Value {
    json!({
        "action": "resume_seeding",
        "game_id": layout::id(download),
        "url": download.get("uri").cloned().unwrap_or(Value::Null),
        "save_path": download.get("downloadPath").cloned().unwrap_or(Value::Null),
        "trackers": download.get("customTrackers").cloned().unwrap_or(Value::Null),
    })
}

/// A torrent's status without the I/O: the record to save (None while the
/// metadata downloads or the files are checked) and the packet's numbers.
pub struct TorrentProgress {
    pub updated: Option<Download>,
    pub progress: f64,
    pub download_speed: f64,
    pub size: f64,
    pub bytes: f64,
    pub num_peers: u64,
    pub num_seeds: u64,
    pub is_downloading_metadata: bool,
    pub is_checking_files: bool,
}

pub fn torrent_progress(payload: &Value, download: &Download) -> TorrentProgress {
    let state = payload.get("status").and_then(Value::as_i64).unwrap_or(0);
    let is_downloading_metadata = state == status::DOWNLOADING_METADATA;
    let is_checking_files = status::is_verifying(state);
    let file_size = number(payload, "fileSize");
    let bytes = number(payload, "bytesDownloaded");
    let progress = number(payload, "progress");
    let known_size = download
        .get("selectedFilesSize")
        .and_then(Value::as_f64)
        .or_else(|| download.get("fileSize").and_then(Value::as_f64))
        .unwrap_or(0.0);
    let effective_size = if file_size > 0.0 {
        file_size
    } else {
        known_size
    };
    let updated = (!is_downloading_metadata && !is_checking_files).then(|| {
        let mut next = download.clone();
        next.insert("bytesDownloaded".into(), json!(bytes));
        next.insert("fileSize".into(), json!(effective_size));
        next.insert("progress".into(), json!(progress));
        next.insert(
            "folderName".into(),
            payload.get("folderName").cloned().unwrap_or(Value::Null),
        );
        next.insert("status".into(), json!("active"));
        next
    });
    let download_speed = number(payload, "downloadSpeed");
    TorrentProgress {
        updated,
        progress,
        download_speed,
        size: effective_size,
        bytes,
        num_peers: number(payload, "numPeers") as u64,
        num_seeds: number(payload, "numSeeds") as u64,
        is_downloading_metadata,
        is_checking_files,
    }
}

/// Whether to seed a finished, whole torrent: when the user wants it (a
/// torrent with picked files never seeds).
pub fn should_seed(download: &Download, seed_after_download_complete: bool) -> bool {
    seed_after_download_complete
        && downloader_of(download) == Some(Downloader::Torrent)
        && selected_indices(download).is_none()
}

/// The folder a torrent download fills.
fn target_path(download: &Download, folder: Option<&str>) -> Option<std::path::PathBuf> {
    let base = download.get("downloadPath").and_then(Value::as_str)?;
    let folder = folder.or_else(|| download.get("folderName").and_then(Value::as_str))?;
    (!folder.is_empty()).then(|| Path::new(base).join(folder))
}

/// The folder is gone or smaller than the download. Returns the progress
/// the files still give when they're missing.
pub fn missing_seed_files(download: &Download) -> Option<f64> {
    let path = target_path(download, None)?;
    let expected = download
        .get("selectedFilesSize")
        .and_then(Value::as_f64)
        .or_else(|| download.get("fileSize").and_then(Value::as_f64))
        .unwrap_or(0.0);
    let progress = download
        .get("progress")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    if !path.exists() {
        return Some(if expected > 0.0 { 0.0 } else { progress });
    }
    if expected <= 0.0 {
        return None;
    }
    let current = crate::extraction::directory_size(&path) as f64;
    (current < expected).then(|| (current / expected).min(1.0))
}

/// The startup seeds: `shouldSeed` torrents that finished and were seeding.
fn is_startup_seed(download: &Download) -> bool {
    download.get("shouldSeed").and_then(Value::as_bool) == Some(true)
        && downloader_of(download) == Some(Downloader::Torrent)
        && download.get("progress").and_then(Value::as_f64) == Some(1.0)
        && layout::status(download) == "seeding"
        && download.get("uri").is_some_and(|u| !u.is_null())
}

impl Manager {
    /// Install the app's torrent engine (once, at startup).
    pub fn set_torrent_bridge(&self, bridge: Arc<dyn TorrentBridge>) {
        *self.torrent.lock().unwrap_or_else(|e| e.into_inner()) = Some(bridge);
    }

    fn torrent_bridge(&self) -> Option<Arc<dyn TorrentBridge>> {
        self.torrent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Whether the engine runs (a torrent asked for it).
    pub fn torrent_started(&self) -> bool {
        self.torrent_ready.load(Ordering::SeqCst)
    }

    /// An engine request, starting the engine first when needed (the network
    /// interface, then the limit).
    pub(crate) fn torrent_call(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let bridge = self
            .torrent_bridge()
            .ok_or_else(|| "torrent_unavailable".to_string())?;
        if self.torrent_closing.load(Ordering::SeqCst) {
            return Err("torrent_shutdown".into());
        }
        if !self.torrent_ready.swap(true, Ordering::SeqCst) {
            let binding = self
                .network_binding
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if let Err(error) = bridge.request(
                "action",
                json!({ "action": "set_network_interface", "interface": binding }),
                DEFAULT_REQUEST_TIMEOUT,
            ) {
                log::error!(
                    "[DownloadManager] Failed to update torrent network interface: {error}"
                );
            }
            let limit = self.core().speed_limit;
            if let Err(error) = bridge.request(
                "action",
                json!({ "action": "set_download_limit", "max_download_speed_bytes_per_second": limit }),
                DEFAULT_REQUEST_TIMEOUT,
            ) {
                log::error!(
                    "[DownloadManager] Failed to update torrent download speed limit: {error}"
                );
            }
        }
        bridge.request(method, params, timeout)
    }

    /// A call that only makes sense when the engine already runs (pause,
    /// cancel, a polled status): nothing happens otherwise.
    fn torrent_call_if_started(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, String>> {
        self.torrent_started()
            .then(|| self.torrent_call(method, params, DEFAULT_REQUEST_TIMEOUT))
    }

    /// The files a torrent download fills (the picked ones, else all of
    /// them), while the engine has it and knows its metadata.
    pub(crate) fn torrent_download_files(
        &self,
        download: &Download,
    ) -> Option<Vec<super::disk::TorrentFile>> {
        if downloader_of(download) != Some(Downloader::Torrent) {
            return None;
        }
        let base = Path::new(download.get("downloadPath").and_then(Value::as_str)?);
        let params = json!({
            "game_id": layout::id(download),
            "file_indices": selected_indices(download),
        });
        let files = self
            .torrent_call_if_started("download_files", params)?
            .ok()?;
        files
            .as_array()?
            .iter()
            .map(|file| {
                Some(super::disk::TorrentFile {
                    path: base.join(file.get("path")?.as_str()?),
                    size: file.get("length")?.as_u64()?,
                })
            })
            .collect()
    }

    /// The torrent half of the download speed limit.
    pub(crate) fn apply_torrent_speed_limit(&self, limit: Option<u64>) {
        if let Some(Err(error)) = self.torrent_call_if_started(
            "action",
            json!({ "action": "set_download_limit", "max_download_speed_bytes_per_second": limit }),
        ) {
            log::error!("[DownloadManager] Failed to update torrent download speed limit: {error}");
        }
    }

    /// The resolved binding ("" for any interface, else the interface's
    /// addresses joined by commas, or its name).
    pub fn set_network_interface(&self, binding: String) {
        *self
            .network_binding
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = binding.clone();
        if let Some(Err(error)) = self.torrent_call_if_started(
            "action",
            json!({ "action": "set_network_interface", "interface": binding }),
        ) {
            log::error!("[DownloadManager] Failed to update torrent network interface: {error}");
        }
    }

    pub(crate) fn start_torrent_download(
        self: &Arc<Self>,
        download: &Download,
        id: &str,
    ) -> Result<(), DlError> {
        log::info!("[DownloadManager] Using native libtorrent downloader");
        let (payload, timeout) = start_payload(download, id);
        let (generation, previous) = {
            let mut core = self.core();
            core.generation += 1;
            if let Some(preparation) = core.preparation.take() {
                preparation.cancel();
            }
            let previous = (core.downloading_id.clone(), core.preparing, core.torrent);
            core.downloading_id = Some(id.to_string());
            core.preparing = true;
            core.torrent = true;
            core.http = None;
            core.batch = None;
            core.epic = false;
            (core.generation, previous)
        };
        self.end_verification_for_download(id);
        let result = self.torrent_call("action", payload, timeout);
        let mut core = self.core();
        let current = core.generation == generation && core.downloading_id.as_deref() == Some(id);
        match result {
            Ok(_) if current => {
                core.preparing = false;
                Ok(())
            }
            Ok(_) => {
                // paused, cancelled or replaced meanwhile
                let replaced_by_same_game = core.downloading_id.as_deref() == Some(id);
                drop(core);
                if !replaced_by_same_game
                    && let Some(Err(error)) = self.torrent_call_if_started(
                        "action",
                        json!({ "action": "cancel", "game_id": id }),
                    )
                {
                    log::error!(
                        "[DownloadManager] Failed to cancel stale torrent download: {error}"
                    );
                }
                Ok(())
            }
            Err(code) => {
                if current {
                    (core.downloading_id, core.preparing, core.torrent) = previous;
                }
                Err(DlError::msg(code))
            }
        }
    }

    /// Polls the torrent's status.
    pub(crate) fn watch_torrent(
        self: &Arc<Self>,
        id: &str,
        download: Download,
        game: Option<Value>,
        generation: u64,
    ) {
        let response = match self.torrent_call_if_started("status", Value::Null) {
            None => return,
            Some(Ok(response)) => response,
            Some(Err(error)) => {
                log::error!("[DownloadManager] Torrent status poll failed {error}");
                return;
            }
        };
        if response.is_null() || self.core().generation != generation {
            return;
        }
        let status = torrent_progress(&response, &download);
        if let Some(updated) = status.updated.as_ref() {
            let core = self.core();
            if core.generation != generation || core.downloading_id.as_deref() != Some(id) {
                return;
            }
            layout::put(&self.db, updated);
        }
        let current = status.updated.clone().unwrap_or_else(|| download.clone());
        if !status.is_checking_files && !status.is_downloading_metadata {
            let live = super::disk::Live {
                bytes_downloaded: current.get("bytesDownloaded").and_then(Value::as_f64),
                file_size: current.get("fileSize").and_then(Value::as_f64),
            };
            if self.halt_if_storage_full(&current, game.as_ref(), id, Some(live)) {
                return;
            }
        }
        let time_remaining = if status.is_checking_files || status.is_downloading_metadata {
            crate::eta::UNKNOWN
        } else {
            self.time_remaining(id, status.size, status.bytes, status.download_speed)
        };
        self.emit(Event::Progress(Some(Progress {
            download_speed: status.download_speed,
            time_remaining,
            num_peers: status.num_peers,
            num_seeds: status.num_seeds,
            is_downloading_metadata: status.is_downloading_metadata,
            is_checking_files: status.is_checking_files,
            is_reconnecting: false,
            is_recovering: false,
            recovery_progress: 0.0,
            progress: status.progress,
            game_id: id.to_string(),
            download: current.clone(),
            game: game.clone(),
        })));
        // every file is in, or the record says so
        if !status.is_checking_files
            && !status.is_downloading_metadata
            && (status.progress >= 1.0 || layout::status(&download) == "complete")
        {
            self.handle_torrent_completion(current, game, generation);
        }
    }

    /// A finished torrent: seed it (the engine keeps it) or stop it, then
    /// extract or bind the executable, then the next queued download.
    fn handle_torrent_completion(
        self: &Arc<Self>,
        download: Download,
        game: Option<Value>,
        generation: u64,
    ) {
        let id = layout::id(&download);
        {
            let mut core = self.core();
            if core.generation != generation || core.downloading_id.as_deref() != Some(id.as_str())
            {
                return;
            }
            // the slot is free; a seeding torrent stays in the engine
            core.downloading_id = None;
            core.preparing = false;
            core.torrent = false;
        }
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
        let seed_preference = self
            .db
            .get::<Value>(keys::USER_PREFERENCES)
            .and_then(|p| p.get("seedAfterDownloadComplete").and_then(Value::as_bool))
            .unwrap_or(false);
        let seed = should_seed(&download, seed_preference);
        let extract = download
            .get("automaticallyExtract")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut done = download.clone();
        done.insert(
            "status".into(),
            json!(if seed { "seeding" } else { "complete" }),
        );
        done.insert("shouldSeed".into(), json!(seed));
        done.insert("queued".into(), json!(false));
        done.insert("pinnedToHero".into(), json!(false));
        done.insert("extracting".into(), json!(extract));
        layout::put(&self.db, &done);
        self.emit(Event::Progress(None));
        self.emit(Event::Updated);
        if !seed {
            // the engine lets go of it (files stay)
            self.cancel_torrent(&id);
        }
        self.record_installer_size(&done);
        if extract {
            if seed {
                // The files can't be seeded while they're extracted: stop,
                // extract, then seed again.
                self.cancel_torrent(&id);
                let this = self.clone();
                self.extract_then(&id, move || {
                    if let Err(error) = this.resume_seeding(&done) {
                        log::error!(
                            "[DownloadManager] Failed to resume seeding after extraction {error}"
                        );
                    }
                });
            } else {
                self.extract(&id);
            }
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

    /// `action: cancel` for a torrent the engine may hold.
    pub(crate) fn cancel_torrent(&self, id: &str) {
        if let Some(Err(error)) =
            self.torrent_call_if_started("action", json!({ "action": "cancel", "game_id": id }))
        {
            log::error!("Failed to cancel game download {error}");
        }
    }

    /// `action: pause` for the active torrent.
    pub(crate) fn pause_torrent(&self, id: &str) -> Result<(), String> {
        self.torrent_call_if_started("action", json!({ "action": "pause", "game_id": id }))
            .unwrap_or(Ok(Value::Null))
            .map(|_| ())
    }

    pub fn resume_seeding(&self, download: &Download) -> Result<(), String> {
        if hydra_core::test_mode::block("torrent seeding") {
            let _ = download;
            return Ok(());
        }
        self.torrent_call(
            "action",
            resume_seeding_payload(download),
            DEFAULT_REQUEST_TIMEOUT,
        )
        .map(|_| ())
    }

    pub fn pause_seeding(&self, id: &str) -> Result<(), String> {
        self.torrent_call_if_started(
            "action",
            json!({ "action": "pause_seeding", "game_id": id }),
        )
        .unwrap_or(Ok(Value::Null))
        .map(|_| ())
    }

    /// The record stops seeding, then the engine.
    pub fn pause_game_seed(&self, shop: &str, object_id: &str) {
        let id = format!("{shop}:{object_id}");
        self.instead_of_verifying(&id, || {
            let Some(mut download) = layout::get(&self.db, &id) else {
                return Ok(());
            };
            download.insert("status".into(), json!("complete"));
            download.insert("shouldSeed".into(), json!(false));
            layout::put(&self.db, &download);
            self.emit(Event::Updated);
            self.pause_seeding(&id).inspect_err(|error| {
                log::error!("[DownloadManager] Failed to pause seeding {id}: {error}");
            })
        });
    }

    /// The record seeds again, then the engine.
    pub fn resume_game_seed(&self, shop: &str, object_id: &str) {
        if hydra_core::test_mode::block("torrent seeding") {
            let _ = (shop, object_id);
            return;
        }
        let id = format!("{shop}:{object_id}");
        self.instead_of_verifying(&id, || {
            let Some(mut download) = layout::get(&self.db, &id) else {
                return Ok(());
            };
            download.insert("status".into(), json!("seeding"));
            download.insert("shouldSeed".into(), json!(true));
            layout::put(&self.db, &download);
            self.emit(Event::Updated);
            self.resume_seeding(&download).inspect_err(|error| {
                log::error!("[DownloadManager] Failed to resume seeding {id}: {error}");
            })
        });
    }

    /// Every 2 seconds: a seeding torrent whose files went missing stops
    /// seeding and turns paused; the UI hears the list.
    pub fn watch_seeds(&self) {
        let rows = match self.torrent_call_if_started("seed_status", Value::Null) {
            None => return,
            Some(Ok(Value::Array(rows))) => rows,
            Some(Ok(_)) => Vec::new(),
            Some(Err(error)) => {
                log::error!("[DownloadManager] Torrent seed status poll failed {error}");
                self.emit(Event::SeedingStatus(Vec::new()));
                return;
            }
        };
        let seeds: Vec<SeedStatus> = rows.iter().filter_map(SeedStatus::from_json).collect();
        let mut hard_deleted = false;
        for seed in &seeds {
            let Some(download) = layout::get(&self.db, &seed.game_id) else {
                continue;
            };
            let Some(path) = target_path(&download, Some(&seed.folder_name)) else {
                continue;
            };
            let total = crate::extraction::directory_size(&path) as f64;
            if total >= seed.file_size {
                continue;
            }
            let _turn = self.verification_turn();
            if self.has_verification(&seed.game_id) {
                // it tells what is missing, and can repair it
                continue;
            }
            let Some(download) = layout::get(&self.db, &seed.game_id) else {
                continue;
            };
            if let Err(error) = self.pause_seeding(&seed.game_id) {
                log::error!("[DownloadManager] Failed to pause seeding {error}");
            }
            let mut paused = download.clone();
            paused.insert("status".into(), json!("paused"));
            paused.insert("shouldSeed".into(), json!(false));
            paused.insert("pinnedToHero".into(), json!(false));
            let progress = if seed.file_size > 0.0 {
                (total / seed.file_size).min(1.0)
            } else {
                download
                    .get("progress")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0)
            };
            paused.insert("progress".into(), json!(progress));
            layout::put(&self.db, &paused);
            hard_deleted = true;
        }
        if hard_deleted {
            // the list changed
            self.emit(Event::Updated);
        }
        self.emit(Event::SeedingStatus(seeds));
    }

    /// The startup seeds: torrents that were seeding seed again; the ones whose
    /// files went missing turn paused instead.
    pub(crate) fn resume_startup_seeds(&self) {
        let mut downloads = layout::all(&self.db);
        downloads.sort_by(|a, b| {
            let t = |d: &Download| d.get("timestamp").and_then(Value::as_f64).unwrap_or(0.0);
            t(b).partial_cmp(&t(a)).unwrap_or(std::cmp::Ordering::Equal)
        });
        for download in downloads.into_iter().filter(is_startup_seed) {
            if let Some(progress) = missing_seed_files(&download) {
                let mut paused = download.clone();
                paused.insert("status".into(), json!("paused"));
                paused.insert("shouldSeed".into(), json!(false));
                paused.insert("queued".into(), json!(false));
                paused.insert("pinnedToHero".into(), json!(false));
                paused.insert("progress".into(), json!(progress));
                layout::put(&self.db, &paused);
                log::warn!(
                    "[Startup] Seed files missing for {}; seeding was disabled",
                    layout::id(&download)
                );
                continue;
            }
            if let Err(error) = self.resume_seeding(&download) {
                log::error!("[DownloadManager] Failed to resume seeding {error}");
            }
        }
    }

    /// Shuts the engine down (quitting): later requests fail with
    /// `torrent_shutdown` (the 2-second seed watcher can't start the engine
    /// again on its way out) until `initialize_torrent`.
    pub fn shutdown_torrent(&self) {
        self.torrent_closing.store(true, Ordering::SeqCst);
        if self.torrent_ready.swap(false, Ordering::SeqCst)
            && let Some(bridge) = self.torrent_bridge()
        {
            bridge.shutdown();
        }
    }

    /// After a shutdown: the engine starts again on the next request.
    pub fn initialize_torrent(&self) {
        self.torrent_closing.store(false, Ordering::SeqCst);
    }

    /// A plain torrent's files from the engine's metadata (`torrent_files`,
    /// 45 s, the global trackers), for the download settings modal's file step.
    /// `Err` is the download error key.
    pub fn torrent_files(&self, magnet: &str) -> Result<super::TorrentFiles, String> {
        if magnet.is_empty() || !magnet.starts_with("magnet:") {
            return Err(crate::errors::key::INVALID_MAGNET.into());
        }
        let params = json!({
            "magnet": magnet,
            "timeout_ms": TORRENT_FILES_TIMEOUT.as_millis() as u64,
            "trackers": self.global_trackers(),
        });
        match self.torrent_call("torrent_files", params, TORRENT_FILES_TIMEOUT) {
            Ok(value) => parse_torrent_files(&value).ok_or_else(|| {
                log::error!("Failed to get torrent files: unexpected answer {value}");
                crate::errors::key::TORRENT_FILES_UNAVAILABLE.to_string()
            }),
            Err(error) => {
                let mapped = map_torrent_files_error(&error);
                // only the engine's own answers stay out of the log
                if mapped.is_none() {
                    log::error!("Failed to get torrent files: {error}");
                }
                Err(mapped
                    .unwrap_or(crate::errors::key::TORRENT_FILES_UNAVAILABLE)
                    .to_string())
            }
        }
    }
}

/// The `timeout_ms` and request timeout of a torrent files request.
pub const TORRENT_FILES_TIMEOUT: Duration = Duration::from_millis(45_000);

/// The key for an error code the engine answered with; `None` for a
/// failure of the call itself (timeout, shutdown), which is logged and
/// shown as TorrentFilesUnavailable.
fn map_torrent_files_error(code: &str) -> Option<&'static str> {
    use crate::errors::key;
    Some(match code {
        "invalid_magnet" => key::INVALID_MAGNET,
        "metadata_timeout" | "metadata_busy" => "download_error_torrent_metadata_timeout",
        "metadata_incomplete" => "download_error_torrent_metadata_incomplete",
        "too_many_files" => "download_error_torrent_too_many_files",
        "invalid_trackers" => "download_error_torrent_invalid_trackers",
        "torrent_timeout" | "torrent_shutdown" | "torrent_unavailable" => return None,
        // any other engine code is the RPC's default branch
        _ => key::TORRENT_FILES_UNAVAILABLE,
    })
}

/// The engine's torrent files answer (`{ infoHash, name, totalSize,
/// files: [{ index, path, length }] }`).
fn parse_torrent_files(value: &Value) -> Option<super::TorrentFiles> {
    let files = value
        .get("files")?
        .as_array()?
        .iter()
        .map(|f| {
            Some(crate::debrid::files::DebridFile {
                index: f.get("index")?.as_i64()?,
                path: f.get("path")?.as_str()?.to_string(),
                size: f
                    .get("length")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0)
                    .max(0.0) as u64,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(super::TorrentFiles {
        name: value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        total_size: value
            .get("totalSize")
            .and_then(Value::as_f64)
            .map(|v| v.max(0.0) as u64)
            .unwrap_or_else(|| files.iter().map(|f| f.size).sum()),
        archive_only: value
            .get("archiveOnly")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        files,
    })
}
