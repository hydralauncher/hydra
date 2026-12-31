//! An Epic install as a Hydra download.
//!
//! `start` writes the download record (downloader Epic, `epic` metadata) and
//! hands it to the download queue; when the queue activates it,
//! `start_runtime` prepares the target again and the install runs on its own
//! thread: the game through the adapter's `install`, prerequisites, binding
//! the executable, then the DLCs. `progress` turns Legendary's progress lines
//! into the Downloads page's packet; the record turns `complete` at the end.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use serde_json::{Map, Value, json};

use crate::cancel::Cancel;
use crate::error::{EpicError, Result, err};
use crate::install::{ProgressParser, install_args};
use crate::installation::{Installed, Target, owner_matches, parse_owner};
use crate::paths;
use crate::prerequisites;
use crate::selection::{self, Prepared, Resolved};
use crate::service::{DlcScope, InstallationService, Owned, StartPayload, destination};

/// The free space an install leaves on the disk.
pub const MINIMUM_FREE_DISK_SPACE_BYTES: u64 = 1024 * 1024 * 1024;
const EPIC_DOWNLOADER: i64 = hydra_core::repacks::Downloader::Epic.number();

pub type Download = Map<String, Value>;

/// What the service needs from the downloads queue.
pub trait DownloadHost: Send + Sync {
    fn get_download(&self, id: &str) -> Option<Download>;
    fn put_download(&self, id: &str, download: &Download);
    /// Queue it and start it when idle.
    fn start_prepared(&self, download: Download) -> Result<()>;
    /// Queue it.
    fn enqueue_prepared(&self, download: Download) -> Result<()>;
    /// The game runs, or a managed Epic session of it does.
    fn is_game_running(&self, object_id: &str) -> bool;
    /// The free space on the folder's disk.
    fn free_space(&self, directory: &Path) -> Option<u64>;
    /// The library changed.
    fn after_game_updated(&self);
}

/// The download progress of an Epic transfer.
#[derive(Clone, Debug)]
pub struct Progress {
    pub game_id: String,
    pub download: Download,
    pub progress: f64,
    pub download_speed: f64,
    pub time_remaining: f64,
    pub is_downloading_metadata: bool,
    pub is_checking_files: bool,
}

struct Active {
    generation: u64,
    id: String,
    cancel: Cancel,
    target: Target,
    prepared: Prepared,
    download: Download,
    parser: ProgressParser,
    finished_runs_bytes: f64,
    planned_total: Option<f64>,
    selection: Resolved,
    completed: bool,
    version: String,
    is_current: Arc<dyn Fn() -> bool + Send + Sync>,
}

fn total(active: &Active) -> f64 {
    active
        .planned_total
        .unwrap_or(0.0)
        .max(active.finished_runs_bytes + active.parser.state.file_size)
}

fn epic_mut(download: &mut Download) -> &mut Map<String, Value> {
    if !download.get("epic").is_some_and(Value::is_object) {
        download.insert("epic".into(), json!({}));
    }
    download
        .get_mut("epic")
        .and_then(Value::as_object_mut)
        .expect("epic metadata")
}

fn number(download: &Download, key: &str) -> f64 {
    download.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Bytes already in the destination (resumed files).
pub fn reusable_disk_bytes(directory: &Path) -> Result<u64> {
    let meta = match std::fs::symlink_metadata(directory) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(_) => return err("invalid-path"),
    };
    if meta.file_type().is_symlink() {
        return err("invalid-path");
    }
    if meta.is_file() {
        return Ok(meta.len());
    }
    if !meta.is_dir() {
        return Ok(0);
    }
    let mut size = 0;
    for entry in std::fs::read_dir(directory).map_err(|_| EpicError::new("invalid-path"))? {
        let entry = entry.map_err(|_| EpicError::new("invalid-path"))?;
        size += reusable_disk_bytes(&entry.path())?;
    }
    Ok(size)
}

fn now_ms() -> f64 {
    crate::time::now_ms() as f64
}

/// The games whose DLCs are still being imported.
#[derive(Default)]
struct DlcImports {
    running: Mutex<HashMap<String, Cancel>>,
    ended: Condvar,
}

struct DlcImportGuard<'a> {
    imports: &'a DlcImports,
    id: String,
}

impl Drop for DlcImportGuard<'_> {
    fn drop(&mut self) {
        self.imports
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.id);
        self.imports.ended.notify_all();
    }
}

impl DlcImports {
    fn begin(&self, id: &str, cancel: &Cancel) -> DlcImportGuard<'_> {
        self.running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.to_string(), cancel.clone());
        DlcImportGuard {
            imports: self,
            id: id.to_string(),
        }
    }
}

pub struct DownloadService {
    installation: Arc<InstallationService>,
    host: Arc<dyn DownloadHost>,
    active: Arc<Mutex<Option<Active>>>,
    thread: Mutex<Option<(u64, std::thread::JoinHandle<()>)>>,
    preparing: Mutex<Option<(String, Cancel)>>,
    enqueues: Mutex<HashMap<String, Cancel>>,
    removals: Mutex<HashSet<String>>,
    dlc_imports: DlcImports,
    generations: AtomicU64,
}

impl DownloadService {
    pub fn new(installation: Arc<InstallationService>, host: Arc<dyn DownloadHost>) -> Arc<Self> {
        Arc::new(DownloadService {
            installation,
            host,
            active: Arc::new(Mutex::new(None)),
            thread: Mutex::new(None),
            preparing: Mutex::new(None),
            enqueues: Mutex::new(HashMap::new()),
            removals: Mutex::new(HashSet::new()),
            dlc_imports: DlcImports::default(),
            generations: AtomicU64::new(0),
        })
    }

    pub fn installation(&self) -> &Arc<InstallationService> {
        &self.installation
    }

    fn id(object_id: &str) -> String {
        format!("epic:{object_id}")
    }

    fn runtime(&self) -> &crate::runtime::Runtime {
        &self.installation.runtime
    }

    /// An Epic Games Store install as a completed download.
    pub fn import_store_installation(
        &self,
        object_id: &str,
        artifact_id: &str,
        install_location: &str,
        cancel: &Cancel,
    ) -> Result<()> {
        let id = Self::id(object_id);
        if self
            .enqueues
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&id)
            || self
                .removals
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains(&id)
            || self.host.get_download(&id).is_some()
        {
            return err("operation-in-progress");
        }
        let (owned, target, installed) =
            self.installation
                .import_existing(object_id, artifact_id, install_location, cancel)?;
        let folder = installed
            .install_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let parent = installed
            .install_path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let record = json!({
            "shop": "epic",
            "objectId": object_id,
            "uri": "",
            "folderName": folder,
            "downloadPath": parent,
            "downloader": EPIC_DOWNLOADER,
            "progress": 1,
            "bytesDownloaded": installed.install_size,
            "fileSize": installed.install_size,
            "shouldSeed": false,
            "status": "complete",
            "queued": false,
            "timestamp": now_ms(),
            "extracting": false,
            "automaticallyExtract": false,
            "automaticallyDeleteArchiveFiles": false,
            "epic": {
                "owner": owned.owner.to_json(),
                "connectionId": owned.context.connection.connection_id,
                "artifactId": target.artifact_id,
                "platform": target.platform,
                "diskSizeInBytes": installed.install_size,
                "phase": "finalizing",
            },
        });
        // before the record: from then on the game can be removed
        let dlc_cancel = cancel.child();
        let _dlc_import = self.dlc_imports.begin(&id, &dlc_cancel);
        self.host
            .put_download(&id, record.as_object().expect("download record"));
        self.host.after_game_updated();
        self.installation.import_dlcs(
            &owned,
            &target,
            &installed.install_path,
            crate::service::OPTIONS_TIMEOUT,
            &dlc_cancel,
        );
        Ok(())
    }

    /// Cancels the game's DLC import and waits for it to end. A removal calls
    /// it first: both rewrite installed.json, and Legendary reads the files.
    pub fn stop_dlc_import(&self, object_id: &str) {
        let id = Self::id(object_id);
        let mut running = self
            .dlc_imports
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        while let Some(cancel) = running.get(&id) {
            cancel.cancel();
            running = self
                .dlc_imports
                .ended
                .wait(running)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// start: the modal's Download / Add to queue. Returns the error code on failure.
    pub fn start(&self, payload: &StartPayload) -> std::result::Result<(), String> {
        let id = Self::id(&payload.epic_object_id);
        let cancel = Cancel::new();
        {
            let mut enqueues = self.enqueues.lock().unwrap_or_else(|e| e.into_inner());
            if enqueues.contains_key(&id)
                || self
                    .removals
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .contains(&id)
            {
                return Err("operation-in-progress".into());
            }
            enqueues.insert(id.clone(), cancel.clone());
        }
        let result = self.enqueue(payload, &cancel);
        self.enqueues
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        result.map_err(|e| e.0)
    }

    /// Reinstall into the same folder (Legendary patches it);
    /// `payload.download_path` is ignored (the install's parent folder).
    pub fn start_update(&self, payload: &StartPayload) -> std::result::Result<(), String> {
        let (object_id, artifact_id, platform) = (
            payload.epic_object_id.as_str(),
            payload.artifact_id.as_str(),
            payload.platform.as_str(),
        );
        let attempt = (|| {
            let cancel = Cancel::new().with_timeout(crate::service::OPTIONS_TIMEOUT);
            let owned = self.installation.capture_local(object_id, &cancel)?;
            let (_, installed_artifact, installed_platform) =
                crate::service::installation_of(&owned.game)
                    .ok_or_else(|| EpicError::new("installation-missing"))?;
            if installed_artifact != artifact_id || installed_platform != platform {
                return err("invalid-artifact");
            }
            let installed = self
                .installation
                .read_installed_for_repair(
                    &owned.target(artifact_id, platform),
                    Some(object_id),
                    None,
                )?
                .ok_or_else(|| EpicError::new("installation-missing"))?;
            Ok(installed
                .install_path
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default())
        })();
        match attempt {
            Ok(download_path) => self.start(&StartPayload {
                download_path,
                ..payload.clone()
            }),
            Err(error) => Err(error.0),
        }
    }

    fn validate_base_path(value: &str) -> Result<PathBuf> {
        if !Path::new(value).is_absolute() || value.contains('\0') {
            return err("invalid-path");
        }
        paths::realpath(Path::new(value))
            .filter(|p| p.is_dir())
            .ok_or_else(|| EpicError::new("invalid-path"))
    }

    fn enqueue(&self, payload: &StartPayload, cancel: &Cancel) -> Result<()> {
        let id = Self::id(&payload.epic_object_id);
        let (owned, prepared) = self.installation.resolve_preparation(payload, cancel)?;
        if owned.context.connection.connection_id != payload.connection_id {
            return err("stale-connection");
        }
        if self.host.is_game_running(owned.object_id()) {
            return err("game-running");
        }
        let existing = self.host.get_download(&id);
        if existing.as_ref().is_some_and(|d| {
            d.get("status").and_then(Value::as_str) == Some("active")
                || d.get("queued").and_then(Value::as_bool) == Some(true)
        }) {
            return err("operation-in-progress");
        }
        let download_path = Self::validate_base_path(&payload.download_path)?;
        let installed = self.installation.read_installed_for_repair(
            &prepared.target,
            Some(&payload.epic_object_id),
            None,
        )?;
        let folder_name = match installed.as_ref() {
            Some(installed) => installed
                .install_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            None => crate::installation::folder_name_from_metadata(
                &prepared.metadata,
                &prepared.target,
            )?,
        };
        if let Some(installed) = installed.as_ref()
            && !installed
                .install_path
                .parent()
                .is_some_and(|p| paths::same(p, &download_path))
        {
            return err("invalid-path");
        }
        self.runtime().assert_current(&prepared.target, cancel)?;
        let update = installed
            .as_ref()
            .filter(|i| i.version != prepared.version)
            .map(|i| {
                let mut update = json!({ "fromVersion": i.version, "toVersion": prepared.version });
                if existing
                    .as_ref()
                    .and_then(|d| d.get("epic"))
                    .and_then(|e| e.get("update"))
                    .and_then(|u| u.get("filesChanged"))
                    == Some(&json!(true))
                {
                    update["filesChanged"] = json!(true);
                }
                update
            });
        let installed_dlcs = installed
            .as_ref()
            .map(|i| {
                self.installation
                    .read_installed_dlcs(&prepared.target, &i.install_path)
            })
            .unwrap_or_default();
        let components = match installed.as_ref() {
            Some(installed) => {
                selection::installed_components(&prepared, &installed.install_tags()?)
            }
            None => payload.components.clone(),
        };
        let dlcs =
            selection::with_installed_dlcs(&prepared, payload.dlcs.as_deref(), &installed_dlcs);
        let resolved = selection::resolve(&prepared, components.as_deref(), dlcs.as_deref())?;
        let resolved = if installed.is_some() && update.is_none() {
            selection::without_installed_game(resolved)
        } else {
            resolved
        };
        let mut epic = json!({
            "owner": owned.owner.to_json(),
            "connectionId": owned.context.connection.connection_id,
            "artifactId": payload.artifact_id,
            "platform": payload.platform,
            "diskSizeInBytes": resolved.disk_size,
            "phase": "preparing",
            "selection": serde_json::to_value(&resolved.selection).unwrap_or(Value::Null),
        });
        if let Some(update) = update.clone() {
            epic["update"] = update;
        }
        let timestamp = now_ms();
        let download = json!({
            "shop": "epic",
            "objectId": payload.epic_object_id,
            "uri": "",
            "folderName": folder_name,
            "downloadPath": download_path.to_string_lossy(),
            "downloader": EPIC_DOWNLOADER,
            "progress": 0,
            "bytesDownloaded": 0,
            "fileSize": if update.is_some() { 0 } else { resolved.download_size },
            "shouldSeed": false,
            "status": "paused",
            "queued": false,
            "timestamp": timestamp,
            "extracting": false,
            "automaticallyExtract": false,
            "automaticallyDeleteArchiveFiles": false,
            "epic": epic,
        });
        let download = download.as_object().cloned().unwrap_or_default();
        // Never create/promote the imported Game or send a Hydra download mutation.
        self.host.put_download(&id, &download);
        let started = self
            .runtime()
            .assert_current(&prepared.target, cancel)
            .and_then(|()| {
                if payload.add_to_queue_only {
                    self.host.enqueue_prepared(download.clone())
                } else {
                    self.host.start_prepared(download.clone())
                }
            });
        if let Err(error) = started {
            if let Some(mut latest) = self.host.get_download(&id)
                && latest.get("downloader").and_then(Value::as_i64) == Some(EPIC_DOWNLOADER)
                && latest.get("timestamp") == download.get("timestamp")
            {
                latest.insert("status".into(), json!("error"));
                latest.insert("queued".into(), json!(false));
                if latest.get("epic").is_some_and(Value::is_object) {
                    epic_mut(&mut latest).insert("error".into(), json!(error.code()));
                }
                self.host.put_download(&id, &latest);
            }
            return Err(error);
        }
        Ok(())
    }

    fn validate_space(&self, destination: &Path, base: &Path, size: u64) -> Result<()> {
        if !paths::contained(base, destination, false) {
            return err("invalid-path");
        }
        let used = reusable_disk_bytes(destination)?;
        let needed = size.saturating_sub(used).max(MINIMUM_FREE_DISK_SPACE_BYTES);
        match self.host.free_space(base) {
            Some(free) if free >= needed => Ok(()),
            _ => err("insufficient-space"),
        }
    }

    pub fn is_busy(&self, object_id: &str) -> bool {
        let id = Self::id(object_id);
        self.active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|a| a.id == id)
            || self
                .preparing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .is_some_and(|(p, _)| *p == id)
    }

    /// Prepare the queued download and start its install thread. Errors here
    /// are preflight failures; later ones go to `on_failure`.
    pub fn start_runtime(
        self: &Arc<Self>,
        download: &Download,
        on_failure: Box<dyn Fn(String) + Send + Sync>,
        is_current: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Result<()> {
        let object_id = download
            .get("objectId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let id = Self::id(&object_id);
        let cancel = Cancel::new();
        {
            let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
            let mut preparing = self.preparing.lock().unwrap_or_else(|e| e.into_inner());
            if active.is_some()
                || preparing.is_some()
                || self
                    .removals
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .contains(&id)
            {
                return err("operation-in-progress");
            }
            *preparing = Some((id.clone(), cancel.clone()));
        }
        let result = self.prepare_runtime(download, &object_id, &cancel, on_failure, is_current);
        let mut preparing = self.preparing.lock().unwrap_or_else(|e| e.into_inner());
        if preparing.as_ref().is_some_and(|(p, _)| *p == id) {
            *preparing = None;
        }
        result
    }

    fn prepare_runtime(
        self: &Arc<Self>,
        download: &Download,
        object_id: &str,
        cancel: &Cancel,
        on_failure: Box<dyn Fn(String) + Send + Sync>,
        is_current: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Result<()> {
        let metadata = download.get("epic").filter(|e| e.is_object());
        let folder_name = download
            .get("folderName")
            .and_then(Value::as_str)
            .filter(|f| !f.is_empty());
        let download_path = download
            .get("downloadPath")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let (Some(metadata), Some(folder_name)) = (metadata, folder_name) else {
            return err("invalid-response");
        };
        if download.get("downloader").and_then(Value::as_i64) != Some(EPIC_DOWNLOADER)
            || download.get("shop").and_then(Value::as_str) != Some("epic")
        {
            return err("invalid-response");
        }
        let artifact = metadata
            .get("artifactId")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let platform = metadata
            .get("platform")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let owned = self.installation.capture(object_id, cancel)?;
        let saved_owner = parse_owner(metadata.get("owner"));
        if metadata.get("connectionId").and_then(Value::as_str)
            != Some(owned.context.connection.connection_id.as_str())
            || !saved_owner.is_some_and(|o| owner_matches(&o, &owned.owner))
        {
            return err("stale-connection");
        }
        if self.host.is_game_running(owned.object_id()) {
            return err("game-running");
        }
        let folder_path = destination(download_path, folder_name);
        let folder_real = paths::realpath(&folder_path).unwrap_or(folder_path.clone());
        let installed_dlcs = self
            .installation
            .read_installed_dlcs(&owned.target(artifact, platform), &folder_real);
        let selected: Vec<String> = metadata
            .get("selection")
            .and_then(|s| s.get("dlcs"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|d| d.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let mut needed: HashSet<String> = selected.iter().cloned().collect();
        needed.extend(installed_dlcs.iter().map(|(a, _)| a.clone()));
        let required: HashSet<String> = selected
            .iter()
            .filter(|a| !installed_dlcs.iter().any(|(i, _)| i == *a))
            .cloned()
            .collect();
        let prepared = self.installation.prepare(
            &owned,
            artifact,
            platform,
            cancel,
            DlcScope::Needed { needed, required },
        )?;
        self.installation
            .persist_preparation(&prepared, object_id, cancel)?;
        if cancel.is_cancelled() || !is_current() {
            return Err(EpicError::cancelled());
        }
        let base = Self::validate_base_path(download_path)?;
        if !paths::same(Path::new(download_path), &base) {
            return err("invalid-path");
        }
        let folder = self.installation.folder_name(&prepared.target, object_id)?;
        if folder != folder_name {
            return err("invalid-path");
        }
        let destination = paths::resolve(&base, &folder);
        let installed = self.installation.read_installed_for_repair(
            &prepared.target,
            Some(object_id),
            Some(&destination),
        )?;
        let file_size = download
            .get("fileSize")
            .and_then(Value::as_f64)
            .map(|f| f as u64);
        let disk_size = metadata.get("diskSizeInBytes").and_then(Value::as_u64);
        let resumed =
            selection::resume(&prepared, metadata.get("selection"), file_size, disk_size)?;
        let resolved = if resumed.selection.game_already_installed
            && installed
                .as_ref()
                .is_some_and(|i| i.version == prepared.version)
        {
            selection::without_installed_game(resumed)
        } else {
            resumed
        };
        self.validate_space(&destination, &base, resolved.disk_size)?;
        if cancel.is_cancelled() || !is_current() {
            return Err(EpicError::cancelled());
        }
        // resuming
        let update = metadata.get("update").filter(|u| u.is_object());
        let same_update = update
            .and_then(|u| u.get("toVersion"))
            .and_then(Value::as_str)
            == Some(prepared.version.as_str());
        let restarted = update.is_some() && !same_update;
        let resume_size = if update.is_some() {
            if same_update {
                number(download, "fileSize")
            } else {
                0.0
            }
        } else {
            resolved.download_size as f64
        };
        let previous_bytes = if restarted {
            0.0
        } else {
            number(download, "bytesDownloaded")
        };
        let previous_progress = if restarted {
            0.0
        } else {
            number(download, "progress")
        };
        let segment_size = if update.is_some() {
            resume_size
        } else {
            resolved.game_download_size as f64
        };
        let segment_progress = if segment_size > 0.0 {
            previous_progress * resume_size.max(segment_size) / segment_size
        } else {
            previous_progress
        };
        let mut record = download.clone();
        record.insert("fileSize".into(), json!(resume_size));
        record.insert("bytesDownloaded".into(), json!(previous_bytes));
        record.insert("progress".into(), json!(previous_progress));
        {
            let epic = epic_mut(&mut record);
            epic.insert("diskSizeInBytes".into(), json!(resolved.disk_size));
            epic.insert("phase".into(), json!("preparing"));
            epic.remove("error");
            epic.insert(
                "selection".into(),
                serde_json::to_value(&resolved.selection).unwrap_or(Value::Null),
            );
            if let Some(update) = epic.get_mut("update").and_then(Value::as_object_mut) {
                update.insert("toVersion".into(), json!(prepared.version));
            }
        }
        let generation = self.generations.fetch_add(1, Ordering::SeqCst) + 1;
        let id = Self::id(object_id);
        let active = Active {
            generation,
            id: id.clone(),
            cancel: cancel.clone(),
            target: prepared.target.clone(),
            prepared: prepared.clone(),
            download: record,
            parser: ProgressParser::new(segment_size, previous_bytes, segment_progress),
            finished_runs_bytes: 0.0,
            planned_total: if update.is_some() {
                None
            } else {
                Some(resume_size)
            },
            selection: resolved,
            completed: false,
            version: prepared.version.clone(),
            is_current,
        };
        *self.active.lock().unwrap_or_else(|e| e.into_inner()) = Some(active);
        let this = self.clone();
        let cancel = cancel.clone();
        let handle = std::thread::Builder::new()
            .name("epic-download".into())
            .spawn(move || {
                let result = this.install(generation, &owned, &destination);
                let failed = match result {
                    Ok(()) => None,
                    Err(error) => Some(error),
                };
                if let Some(error) = failed {
                    let reportable = !cancel.is_cancelled()
                        && this
                            .active
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .as_ref()
                            .is_some_and(|a| {
                                a.generation == generation && this.runtime().current(&a.target)
                            });
                    if reportable {
                        on_failure(error.0);
                    }
                }
            })
            .map_err(|_| EpicError::new("process-failed"))?;
        *self.thread.lock().unwrap_or_else(|e| e.into_inner()) = Some((generation, handle));
        Ok(())
    }

    fn with_active<R>(&self, generation: u64, f: impl FnOnce(&mut Active) -> R) -> Result<R> {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        match active.as_mut() {
            Some(a) if a.generation == generation => Ok(f(a)),
            _ => Err(EpicError::cancelled()),
        }
    }

    fn assert_active(&self, generation: u64) -> Result<()> {
        let (target, cancel, current) = self.with_active(generation, |a| {
            (a.target.clone(), a.cancel.clone(), a.is_current.clone())
        })?;
        self.runtime().assert_current(&target, &cancel)?;
        if !current() {
            return Err(EpicError::cancelled());
        }
        Ok(())
    }

    fn line_sink(&self, generation: u64) -> crate::runtime::LineSink {
        let active = self.active.clone();
        let runtime = self.installation.runtime.clone();
        Arc::new(move |line: &str| {
            let mut guard = active.lock().unwrap_or_else(|e| e.into_inner());
            let Some(a) = guard.as_mut().filter(|a| a.generation == generation) else {
                return;
            };
            if a.cancel.is_cancelled() || !runtime.current(&a.target) {
                return;
            }
            a.parser.line(line);
            let phase = if a.parser.state.preparing {
                "preparing"
            } else {
                "downloading"
            };
            epic_mut(&mut a.download).insert("phase".into(), json!(phase));
        })
    }

    fn install(&self, generation: u64, owned: &Owned, destination: &Path) -> Result<()> {
        let (target, cancel, prepared, version, id) = self.with_active(generation, |a| {
            (
                a.target.clone(),
                a.cancel.clone(),
                a.prepared.clone(),
                a.version.clone(),
                a.id.clone(),
            )
        })?;
        let object_id = owned.object_id().to_string();
        let run = (|| -> Result<()> {
            let existing = self.installation.read_installed_for_repair(
                &target,
                Some(&object_id),
                Some(destination),
            )?;
            self.assert_active(generation)?;
            if existing.as_ref().is_none_or(|e| e.version != version) {
                let changed = self.with_active(generation, |a| {
                    let update = epic_mut(&mut a.download)
                        .get_mut("update")
                        .and_then(Value::as_object_mut);
                    match update {
                        Some(update) if update.get("filesChanged") != Some(&json!(true)) => {
                            update.insert("filesChanged".into(), json!(true));
                            Some(a.download.clone())
                        }
                        _ => None,
                    }
                })?;
                if let Some(download) = changed {
                    self.host.put_download(&id, &download);
                    self.assert_active(generation)?;
                }
                let (download_path, folder_name, tags) = self.with_active(generation, |a| {
                    (
                        a.download
                            .get("downloadPath")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        a.download
                            .get("folderName")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        a.selection.selection.install_tags.clone(),
                    )
                })?;
                let tags = match existing.as_ref() {
                    Some(existing) => existing.install_tags()?,
                    None => tags,
                };
                self.runtime().stream_install(
                    &target,
                    &object_id,
                    prepared.manifest.as_ref(),
                    install_args(
                        &target.artifact_id,
                        &target.platform,
                        &download_path,
                        &folder_name,
                        &tags,
                    ),
                    &cancel,
                    self.line_sink(generation),
                    None,
                )?;
            }
            self.assert_active(generation)?;
            if self.with_active(generation, |a| a.parser.state.failed)? {
                return err("process-failed");
            }
            self.with_active(generation, |a| {
                epic_mut(&mut a.download).insert("phase".into(), json!("finalizing"));
            })?;
            let installed =
                self.installation
                    .read_installed(&target, Some(&object_id), Some(destination))?;
            self.assert_active(generation)?;
            let installed = installed
                .filter(|i| i.version == version)
                .ok_or_else(|| EpicError::new("installation-incomplete"))?;
            if cfg!(windows) {
                self.prerequisites(generation, &target, &cancel, &installed)?;
            }
            self.assert_active(generation)?;
            self.installation
                .bind(owned, &target, &installed, &cancel)?;
            self.assert_active(generation)?;
            self.install_dlcs(generation, owned, &target, &cancel, &installed)?;
            self.assert_active(generation)?;
            let current = self.host.get_download(&id);
            self.assert_active(generation)?;
            let timestamp =
                self.with_active(generation, |a| a.download.get("timestamp").cloned())?;
            let Some(mut current) = current.filter(|c| {
                let epic = c.get("epic");
                let text = |key: &str| epic.and_then(|e| e.get(key)).and_then(Value::as_str);
                c.get("downloader").and_then(Value::as_i64) == Some(EPIC_DOWNLOADER)
                    && c.get("timestamp") == timestamp.as_ref()
                    && text("connectionId")
                        == Some(target.context.connection.connection_id.as_str())
                    && text("artifactId") == Some(target.artifact_id.as_str())
                    && text("platform") == Some(target.platform.as_str())
                    && parse_owner(epic.and_then(|e| e.get("owner")))
                        .is_some_and(|o| owner_matches(&o, &target.owner))
            }) else {
                return Err(EpicError::cancelled());
            };
            let finished_total = self.with_active(generation, |a| {
                let total = total(a);
                a.finished_runs_bytes = total;
                a.planned_total = Some(total);
                a.parser = ProgressParser::new(0.0, 0.0, 0.0);
                a.parser.state.progress = 1.0;
                total
            })?;
            current.insert("progress".into(), json!(1));
            current.insert("bytesDownloaded".into(), json!(finished_total));
            current.insert("fileSize".into(), json!(finished_total));
            current.insert("status".into(), json!("complete"));
            {
                let epic = epic_mut(&mut current);
                epic.insert("phase".into(), json!("finalizing"));
                epic.remove("error");
                epic.remove("update");
            }
            self.with_active(generation, |a| a.download = current.clone())?;
            self.host.put_download(&id, &current);
            self.assert_active(generation)?;
            self.with_active(generation, |a| a.completed = true)?;
            self.host.after_game_updated();
            Ok(())
        })();
        match run {
            Err(error) if error.is("cleanup-failed") => Err(error),
            Err(_) if cancel.is_cancelled() => Ok(()),
            other => other,
        }
    }

    fn install_dlcs(
        &self,
        generation: u64,
        owned: &Owned,
        target: &Target,
        cancel: &Cancel,
        installed: &Installed,
    ) -> Result<()> {
        let read = || {
            self.installation
                .read_installed_dlcs(target, &installed.install_path)
        };
        let current = read();
        self.assert_active(generation)?;
        let (pending, update) = self.with_active(generation, |a| {
            let pending: Vec<_> = a
                .prepared
                .dlcs
                .iter()
                .filter(|dlc| {
                    let have = current.iter().find(|(art, _)| *art == dlc.artifact_id);
                    (a.selection.selection.dlcs.contains(&dlc.artifact_id) || have.is_some())
                        && have.is_none_or(|(_, v)| *v != dlc.version)
                })
                .cloned()
                .collect();
            let update = a
                .download
                .get("epic")
                .and_then(|e| e.get("update"))
                .is_some_and(|u| !u.is_null());
            (pending, update)
        })?;
        for dlc in pending {
            let (download_path, folder_name) = self.with_active(generation, |a| {
                let previous = a.parser.state.clone();
                a.finished_runs_bytes += if a.planned_total.is_none() {
                    previous.bytes_downloaded
                } else {
                    previous.file_size
                };
                let size = if update || current.iter().any(|(art, _)| *art == dlc.artifact_id) {
                    0.0
                } else {
                    dlc.download_size as f64
                };
                let resumed =
                    (number(&a.download, "bytesDownloaded") - a.finished_runs_bytes).max(0.0);
                let reused = resumed.min(size);
                a.parser =
                    ProgressParser::new(size, reused, if size > 0.0 { reused / size } else { 0.0 });
                epic_mut(&mut a.download).insert("phase".into(), json!("preparing"));
                (
                    a.download
                        .get("downloadPath")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    a.download
                        .get("folderName")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                )
            })?;
            self.runtime().stream_install(
                target,
                owned.object_id(),
                dlc.manifest.as_ref(),
                install_args(
                    &dlc.artifact_id,
                    &target.platform,
                    &download_path,
                    &folder_name,
                    &[],
                ),
                cancel,
                self.line_sink(generation),
                Some((&dlc.target, &dlc.object_id)),
            )?;
            self.assert_active(generation)?;
            if self.with_active(generation, |a| a.parser.state.failed)? {
                return err("process-failed");
            }
            if !read()
                .iter()
                .any(|(art, v)| *art == dlc.artifact_id && *v == dlc.version)
            {
                return err("installation-incomplete");
            }
            self.assert_active(generation)?;
        }
        Ok(())
    }

    fn prerequisites(
        &self,
        generation: u64,
        target: &Target,
        cancel: &Cancel,
        installed: &Installed,
    ) -> Result<()> {
        let Some(info) = installed.prereq_info() else {
            return Ok(());
        };
        if info.get("installed") == Some(&json!(true)) {
            return Ok(());
        }
        let (Some(path), Some(args)) = (
            info.get("path")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty()),
            info.get("args").and_then(Value::as_str),
        ) else {
            return err("prerequisites-required");
        };
        let relative = path.replace('\\', std::path::MAIN_SEPARATOR_STR);
        if paths::is_absolute_any(&relative) || paths::is_absolute_any(path) {
            return err("invalid-path");
        }
        let candidate = paths::resolve(&installed.install_path, &relative);
        if !paths::contained(&installed.install_path, &candidate, false) {
            return err("invalid-path");
        }
        let Some(executable) = paths::realpath(&candidate)
            .filter(|e| paths::contained(&installed.install_path, e, false) && e.is_file())
        else {
            return err("prerequisites-required");
        };
        self.with_active(generation, |a| {
            epic_mut(&mut a.download).insert("phase".into(), json!("prerequisites"));
        })?;
        if !prerequisites::run(&executable, &prerequisites::parse_arguments(args), cancel)? {
            return err("prerequisites-required");
        }
        self.runtime()
            .serialize_workspace(target, &Cancel::new(), |directory| {
                self.runtime().assert_current(target, cancel)?;
                crate::installation::patch_installed_entry(
                    directory,
                    &target.artifact_id,
                    |entry| {
                        let info = entry
                            .get_mut("prereq_info")
                            .and_then(Value::as_object_mut)
                            .ok_or_else(|| EpicError::new("installation-incomplete"))?;
                        info.insert("installed".into(), json!(true));
                        Ok(())
                    },
                )
            })
    }

    /// progress(download): the packet while this download's install runs.
    pub fn progress(&self, download: &Download) -> Option<Progress> {
        let object_id = download.get("objectId").and_then(Value::as_str)?;
        let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        let active = active.as_ref()?;
        if active.id != Self::id(object_id) || !self.runtime().current(&active.target) {
            return None;
        }
        let state = &active.parser.state;
        let total = total(active);
        let progress = if total > 0.0 {
            ((active.finished_runs_bytes + state.progress * state.file_size) / total).min(1.0)
        } else {
            state.progress
        };
        let mut current = download.clone();
        current.insert(
            "status".into(),
            json!(if active.completed {
                "complete"
            } else {
                "active"
            }),
        );
        current.insert(
            "bytesDownloaded".into(),
            json!(total.min(active.finished_runs_bytes + state.bytes_downloaded)),
        );
        current.insert("fileSize".into(), json!(total));
        current.insert("progress".into(), json!(progress));
        if let Some(epic) = active.download.get("epic") {
            current.insert("epic".into(), epic.clone());
        }
        let phase = active
            .download
            .get("epic")
            .and_then(|e| e.get("phase"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        Some(Progress {
            game_id: active.id.clone(),
            download: current,
            progress,
            download_speed: state.download_speed,
            time_remaining: state.time_remaining as f64,
            is_downloading_metadata: !active.completed && state.preparing,
            is_checking_files: !active.completed
                && (phase == "finalizing" || phase == "prerequisites"),
        })
    }

    /// stop(id): cancel the enqueue, preparation and install of `id` (all
    /// when None) and wait until Legendary's process tree has stopped.
    pub fn stop(&self, id: Option<&str>) {
        let matches = |other: &str| id.is_none_or(|id| id == other);
        for (key, cancel) in self
            .enqueues
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
        {
            if matches(key) {
                cancel.cancel();
            }
        }
        if let Some((key, cancel)) = self
            .preparing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            && matches(key)
        {
            cancel.cancel();
        }
        let generation = {
            let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
            active.as_ref().filter(|a| matches(&a.id)).map(|a| {
                a.cancel.cancel();
                a.generation
            })
        };
        let Some(generation) = generation else {
            return;
        };
        let handle = {
            let mut thread = self.thread.lock().unwrap_or_else(|e| e.into_inner());
            match thread.take() {
                Some((g, handle)) if g == generation => Some(handle),
                other => {
                    *thread = other;
                    None
                }
            }
        };
        if let Some(handle) = handle
            && handle.thread().id() != std::thread::current().id()
        {
            let _ = handle.join();
        }
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if active.as_ref().is_some_and(|a| a.generation == generation) {
            *active = None;
        }
    }

    /// Release a finished install so the next one can start.
    pub fn release(&self, id: &str) {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if active.as_ref().is_some_and(|a| a.id == id && a.completed) {
            *active = None;
        }
    }
}
