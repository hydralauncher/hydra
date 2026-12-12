//! Downloads and a full disk: a running download stops with an error when
//! its drive can't hold the rest (every downloader), and the queue holds the
//! next download until there is room, retrying every 10 s.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use hydra_core::repacks::Downloader;
use serde_json::{Value, json};

use super::{Event, Manager, downloader_of};
use crate::layout::{self, Download};

pub const MINIMUM_FREE_DISK_SPACE_BYTES: u64 = 1024 * 1024 * 1024;
pub const DISK_SPACE_CHECK_INTERVAL: Duration = Duration::from_secs(10);
const QUEUE_VERIFY_TTL: Duration = Duration::from_secs(600);
const QUEUE_VERIFY_MAX_ENTRIES: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiskSpace {
    pub free: u64,
    pub required: u64,
    pub enough: bool,
}

/// The live counters the watch loop has for the active download.
#[derive(Clone, Copy, Debug, Default)]
pub struct Live {
    pub bytes_downloaded: Option<f64>,
    pub file_size: Option<f64>,
}

#[derive(Default)]
pub(crate) struct DiskState {
    last_check: Option<(String, Instant)>,
    /// The queue waits for disk space.
    held: bool,
    last_retry: Option<Instant>,
    /// Verify attempts: (when, signature) by download id
    verify_attempts: HashMap<String, (Instant, String)>,
    /// Stands in for the drive's free space (tests).
    free_source: Option<FreeSource>,
}

/// A replacement for [`free_space`].
pub type FreeSource = Arc<dyn Fn(&Path) -> Option<u64> + Send + Sync>;

fn number(download: &Download, key: &str) -> Option<f64> {
    download.get(key).and_then(Value::as_f64)
}

fn remaining_bytes(download: &Download, live: Option<Live>) -> f64 {
    let live_size = live.and_then(|l| l.file_size).filter(|s| *s > 0.0);
    let file_size = number(download, "selectedFilesSize")
        .or(live_size)
        .or_else(|| number(download, "fileSize"))
        .unwrap_or(0.0);
    if file_size <= 0.0 {
        return 0.0;
    }
    let bytes = live
        .and_then(|l| l.bytes_downloaded)
        .or_else(|| number(download, "bytesDownloaded"))
        .unwrap_or(0.0);
    (file_size - bytes).max(0.0)
}

/// The free space of the nearest existing folder's drive.
pub fn free_space(path: &Path) -> Option<u64> {
    let mut current = Some(path);
    while let Some(candidate) = current {
        if candidate.exists() {
            return fs2::available_space(candidate).ok();
        }
        current = candidate.parent();
    }
    None
}

/// The free and total bytes of a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskUsage {
    pub free: u64,
    pub total: u64,
}

const MAX_PARENT_LOOKUPS: usize = 64;

/// The path, or its nearest ancestor that exists. Only a missing path sends
/// the search upwards; any other error (no access, a drive that is gone)
/// ends it.
fn resolve_existing_path(target: &Path) -> Option<PathBuf> {
    let mut current = std::path::absolute(target).ok()?;
    for _ in 0..MAX_PARENT_LOOKUPS {
        match std::fs::metadata(&current) {
            Ok(_) => return Some(current),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let parent = current.parent()?.to_path_buf();
                if parent == current {
                    return None;
                }
                current = parent;
            }
            Err(_) => return None,
        }
    }
    None
}

/// The free and total bytes of the volume holding the path, measured at its
/// nearest existing folder. None when nothing of the path exists or the
/// volume cannot be read. Big Picture's disk items and its download modal
/// read `total` too.
pub fn disk_usage(path: &Path) -> Option<DiskUsage> {
    let existing = resolve_existing_path(path)?;
    let free = fs2::available_space(&existing).ok()?;
    let total = fs2::total_space(&existing).ok()?;
    (total > 0).then_some(DiskUsage { free, total })
}

/// [`download_disk_space`] with the free space source as a parameter.
pub fn download_disk_space_with(
    download: &Download,
    live: Option<Live>,
    free: &dyn Fn(&Path) -> Option<u64>,
) -> Option<DiskSpace> {
    let base = PathBuf::from(
        download
            .get("downloadPath")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    let free = free(&base)?;
    let folder = download
        .get("folderName")
        .and_then(Value::as_str)
        .filter(|f| !f.is_empty());
    let epic_size = download
        .get("epic")
        .and_then(|e| e.get("diskSizeInBytes"))
        .and_then(Value::as_f64);
    let remaining = match (downloader_of(download), epic_size, folder) {
        // the bytes Legendary can reuse are already on the disk
        (Some(Downloader::Epic), Some(size), Some(folder)) => {
            (size - crate::extraction::directory_size(&base.join(folder)) as f64).max(0.0)
        }
        _ => remaining_bytes(download, live),
    };
    let required = (remaining.ceil() as u64).max(MINIMUM_FREE_DISK_SPACE_BYTES);
    Some(DiskSpace {
        free,
        required,
        enough: free >= required,
    })
}

pub fn download_disk_space(download: &Download, live: Option<Live>) -> Option<DiskSpace> {
    download_disk_space_with(download, live, &free_space)
}

/// What the download's files look like now.
fn queue_verify_sig(target: &Path) -> Option<String> {
    let meta = std::fs::metadata(target).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0.0, |d| d.as_secs_f64() * 1000.0);
    if !meta.is_dir() {
        return (meta.len() > 0).then(|| format!("{modified}:{}", meta.len()));
    }
    let entries = std::fs::read_dir(target).ok()?.count();
    (entries > 0).then(|| format!("{modified}:{entries}"))
}

impl Manager {
    fn disk(&self) -> std::sync::MutexGuard<'_, DiskState> {
        self.disk.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Replace the free space reading (tests).
    pub fn set_free_space_source(&self, source: FreeSource) {
        self.disk().free_source = Some(source);
    }

    fn disk_space(&self, download: &Download, live: Option<Live>) -> Option<DiskSpace> {
        match self.disk().free_source.clone() {
            Some(source) => download_disk_space_with(download, live, &*source),
            None => download_disk_space(download, live),
        }
    }

    /// True when the download stopped.
    pub(crate) fn halt_if_storage_full(
        self: &Arc<Self>,
        download: &Download,
        game: Option<&Value>,
        id: &str,
        live: Option<Live>,
    ) -> bool {
        if number(download, "progress").unwrap_or(0.0) >= 1.0 {
            return false;
        }
        {
            let mut disk = self.disk();
            if disk
                .last_check
                .as_ref()
                .is_some_and(|(key, at)| key == id && at.elapsed() < DISK_SPACE_CHECK_INTERVAL)
            {
                return false;
            }
            disk.last_check = Some((id.to_string(), Instant::now()));
        }
        let Some(space) = self.disk_space(download, live) else {
            log::error!(
                "[DownloadManager] Failed to read free space for {}",
                download
                    .get("downloadPath")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
            );
            return false;
        };
        if space.enough {
            return false;
        }
        log::warn!(
            "[DownloadManager] Halting {id}: {} has {} bytes free, {} needed",
            download
                .get("downloadPath")
                .and_then(Value::as_str)
                .unwrap_or_default(),
            space.free,
            space.required
        );
        self.disk().last_check = None;
        self.pause_runtime(id);
        self.emit(Event::Progress(None));
        let mut halted = layout::get(&self.db, id).unwrap_or_else(|| download.clone());
        halted.insert("status".into(), json!("error"));
        halted.insert("queued".into(), json!(false));
        halted.insert("pinnedToHero".into(), json!(false));
        halted.insert("extracting".into(), json!(false));
        layout::put(&self.db, &halted);
        let downloads = layout::all(&self.db);
        let state = layout::record(&self.db);
        let queue: Vec<String> = state.queue_order.into_iter().filter(|e| e != id).collect();
        let paused: Vec<String> = std::iter::once(id.to_string())
            .chain(state.paused_order.into_iter().filter(|e| e != id))
            .collect();
        layout::set_queues(&self.db, &downloads, queue, paused);
        self.emit(Event::Updated);
        let title = game
            .and_then(|g| g.get("title"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        self.emit(Event::Halted {
            title,
            game_id: id.to_string(),
        });
        let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
        self.activate_next_queued();
        true
    }

    /// A queued download with no progress whose files are already there may
    /// check them first, once per 10 minutes for the same files.
    fn bypass_hold_for_verify(&self, download: &Download) -> bool {
        let bytes = number(download, "bytesDownloaded").unwrap_or(0.0);
        let Some(folder) = download
            .get("folderName")
            .and_then(Value::as_str)
            .filter(|f| !f.is_empty() && bytes <= 0.0)
        else {
            return false;
        };
        let base = download
            .get("downloadPath")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let Some(sig) = queue_verify_sig(&Path::new(base).join(folder)) else {
            return false;
        };
        let id = layout::id(download);
        let mut disk = self.disk();
        if disk
            .verify_attempts
            .get(&id)
            .is_some_and(|(at, previous)| *previous == sig && at.elapsed() < QUEUE_VERIFY_TTL)
        {
            return false;
        }
        disk.verify_attempts.insert(id, (Instant::now(), sig));
        if disk.verify_attempts.len() > QUEUE_VERIFY_MAX_ENTRIES {
            disk.verify_attempts
                .retain(|_, (at, _)| at.elapsed() < QUEUE_VERIFY_TTL);
        }
        true
    }

    /// A download queued again may verify its files past the hold again.
    pub(crate) fn clear_queue_verify_attempt(&self, id: &str) {
        self.disk().verify_attempts.remove(id);
    }

    /// The next queued download waits while its drive is too full (it may still
    /// verify files it already has).
    pub(crate) fn should_hold_queued(&self, next: &Download) -> bool {
        let Some(space) = self.disk_space(next, None) else {
            return false;
        };
        if space.enough {
            return false;
        }
        if self.bypass_hold_for_verify(next) {
            log::info!(
                "[DownloadManager] Allowing queued {} to verify existing files before disk check",
                layout::id(next)
            );
            return false;
        }
        let was_held = std::mem::replace(&mut self.disk().held, true);
        if !was_held {
            log::warn!(
                "[DownloadManager] Keeping the queue on hold: {} has {} bytes free, {} needed",
                next.get("downloadPath")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
                space.free,
                space.required
            );
            self.emit(Event::Updated);
        }
        true
    }

    pub(crate) fn queue_held_for_disk(&self) -> bool {
        self.disk().held
    }

    pub(crate) fn release_disk_hold(&self) {
        self.disk().held = false;
    }

    /// From the watch loop, every 10 s at most.
    pub(crate) fn retry_queue_held(self: &Arc<Self>) {
        {
            let mut disk = self.disk();
            if !disk.held
                || disk
                    .last_retry
                    .is_some_and(|at| at.elapsed() < DISK_SPACE_CHECK_INTERVAL)
            {
                return;
            }
            disk.last_retry = Some(Instant::now());
        }
        let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
        self.activate_next_queued();
    }
}
