//! Downloads and a full disk: a running download stops with an error when
//! its drive can't hold the rest (every downloader), and the queue holds the
//! next download until there is room, retrying every 10 s.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use hydra_core::repacks::Downloader;
use serde_json::{Value, json};

use super::{Event, Manager, downloader_of, torrent};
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

/// A file a torrent download fills, and its size once complete.
#[derive(Clone, Debug, PartialEq)]
pub struct TorrentFile {
    pub path: PathBuf,
    pub size: u64,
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

/// The size of the download's files once complete, 0 when not known.
fn total_bytes(download: &Download, live: Option<Live>) -> f64 {
    let live_size = live.and_then(|l| l.file_size).filter(|s| *s > 0.0);
    number(download, "selectedFilesSize")
        .or(live_size)
        .or_else(|| number(download, "fileSize"))
        .unwrap_or(0.0)
}

fn remaining_bytes(download: &Download, live: Option<Live>) -> f64 {
    let file_size = total_bytes(download, live);
    if file_size <= 0.0 {
        return 0.0;
    }
    let bytes = live
        .and_then(|l| l.bytes_downloaded)
        .or_else(|| number(download, "bytesDownloaded"))
        .unwrap_or(0.0);
    (file_size - bytes).max(0.0)
}

/// The bytes of the drive a file holds. A file system without sparse files
/// (NTFS on Linux) allocates everything up to the last byte written, which
/// can be far more than what was downloaded.
#[cfg(unix)]
fn allocated_file_size(_: &Path, meta: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    // st_blocks counts 512-byte units on every file system
    meta.blocks().saturating_mul(512)
}

/// The bytes of the drive a file holds, without the holes of a sparse file.
#[cfg(windows)]
fn allocated_file_size(path: &Path, _: &std::fs::Metadata) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{GetLastError, NO_ERROR, SetLastError};
    use windows_sys::Win32::Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE};
    // The absolute form std uses for long paths is needed here too.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut high = 0u32;
    let low = unsafe {
        SetLastError(NO_ERROR);
        GetCompressedFileSizeW(wide.as_ptr(), &mut high)
    };
    // the low half of a valid size can equal INVALID_FILE_SIZE
    if low == INVALID_FILE_SIZE && unsafe { GetLastError() } != NO_ERROR {
        return 0;
    }
    (u64::from(high) << 32) | u64::from(low)
}

/// The bytes of the drive a file or the files of a folder hold.
fn allocated_size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return allocated_file_size(path, &meta);
    }
    if !meta.is_dir() {
        return 0;
    }
    std::fs::read_dir(path).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .map(|entry| allocated_size(&entry.path()))
            .sum()
    })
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

/// [`download_disk_space`] with the free space source as a parameter, and
/// the files the torrent fills (None when they aren't known).
pub fn download_disk_space_with(
    download: &Download,
    live: Option<Live>,
    free_space: &dyn Fn(&Path) -> Option<u64>,
    torrent_files: &dyn Fn() -> Option<Vec<TorrentFile>>,
) -> Option<DiskSpace> {
    let base = PathBuf::from(
        download
            .get("downloadPath")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    let mut free = free_space(&base)?;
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
    let required_for = |bytes: f64| (bytes.ceil() as u64).max(MINIMUM_FREE_DISK_SPACE_BYTES);
    let mut required = required_for(remaining);
    // The space the files already hold is not needed again. Reading it walks
    // the folder, so only a download about to be refused pays for it.
    if free < required && epic_size.is_none() {
        // the folder can also hold files that are not part of the download
        let allocated: u64 = if let Some(files) = torrent_files() {
            files
                .iter()
                // the engine keeps the extra bytes of a file that was longer
                .map(|file| allocated_size(&file.path).min(file.size))
                .sum()
        } else if torrent::selected_indices(download).is_some() {
            0
        } else {
            folder.map_or(0, |folder| allocated_size(&base.join(folder)))
        };
        let unallocated = (total_bytes(download, live) - allocated as f64).max(0.0);
        // The download may have allocated more while its files were read.
        // Without a new reading it stays refused.
        if let Some(now) = free_space(&base) {
            free = now;
            required = required_for(remaining.min(unallocated));
        }
    }
    Some(DiskSpace {
        free,
        required,
        enough: free >= required,
    })
}

pub fn download_disk_space(download: &Download, live: Option<Live>) -> Option<DiskSpace> {
    download_disk_space_with(download, live, &free_space, &|| None)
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
        let torrent_files = || self.torrent_download_files(download);
        let source = self.disk().free_source.clone();
        match source {
            Some(source) => download_disk_space_with(download, live, &*source, &torrent_files),
            None => download_disk_space_with(download, live, &free_space, &torrent_files),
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

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;
    /// Everything the download still needs is above the 1 GB floor.
    const TOTAL: u64 = MINIMUM_FREE_DISK_SPACE_BYTES + 8 * MB;
    const DOWNLOADED: u64 = MB;
    const REMAINING: u64 = TOTAL - DOWNLOADED;
    /// Enough for the rest of the download only when the space its file holds
    /// counts.
    const FREE: u64 = MINIMUM_FREE_DISK_SPACE_BYTES + 3 * MB;
    const ALLOCATED: u64 = 6 * MB;
    const SPARSE_LENGTH: u64 = 64 * MB;

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("hydra-disk-space-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(path.join("Game/data")).unwrap();
            Folder(path)
        }

        /// A file that holds [`ALLOCATED`] bytes, also on a compressed folder.
        fn fill(&self, name: &str) {
            let mut state = 1u64;
            let bytes: Vec<u8> = std::iter::repeat_with(|| {
                // xorshift64
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state.to_le_bytes()
            })
            .take(ALLOCATED as usize / size_of::<u64>())
            .flatten()
            .collect();
            std::fs::write(self.0.join(name), bytes).unwrap();
        }

        fn download(&self) -> Download {
            json!({
                "downloadPath": self.0,
                "folderName": "Game",
                "fileSize": TOTAL,
                "bytesDownloaded": DOWNLOADED,
            })
            .as_object()
            .unwrap()
            .clone()
        }

        fn selective_download(&self) -> Download {
            let mut download = self.download();
            download.insert("fileIndices".into(), json!([0]));
            download.insert("selectedFilesSize".into(), json!(TOTAL));
            download
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn space(download: &Download, files: Option<Vec<TorrentFile>>) -> DiskSpace {
        download_disk_space_with(download, None, &|_| Some(FREE), &|| files.clone()).unwrap()
    }

    fn assert_refused(space: DiskSpace) {
        assert!(!space.enough);
        assert_eq!(space.required, REMAINING);
    }

    #[test]
    fn allocated_files_do_not_need_their_space_again() {
        let folder = Folder::new();
        folder.fill("Game/data/a.bin");
        let space = space(&folder.download(), None);
        assert!(space.enough, "{space:?}");
        assert!(space.required <= TOTAL - ALLOCATED, "{space:?}");
    }

    #[test]
    fn a_download_that_does_not_fit_is_still_refused() {
        let folder = Folder::new();
        assert_refused(space(&folder.download(), None));
    }

    /// Other files next to the download don't count while its folder has no
    /// name yet.
    #[test]
    fn a_download_without_a_folder_counts_only_its_bytes() {
        let folder = Folder::new();
        folder.fill("other.bin");
        let mut download = folder.download();
        download.remove("folderName");
        assert_refused(space(&download, None));
    }

    /// The folder can hold files of an earlier selection.
    #[test]
    fn picked_files_do_not_count_the_others() {
        let folder = Folder::new();
        folder.fill("Game/data/other.bin");
        let download = folder.selective_download();
        let picked = |size| {
            let path = folder.0.join("Game/data/picked.bin");
            Some(vec![TorrentFile { path, size }])
        };
        assert_refused(space(&download, picked(TOTAL)));
        assert_refused(space(&download, None));
        folder.fill("Game/data/picked.bin");
        assert!(space(&download, picked(TOTAL)).enough);
        // a longer file from before holds bytes the torrent never fills
        assert_refused(space(&download, picked(DOWNLOADED)));
    }

    /// A whole torrent's folder can hold other files too, such as mods.
    #[test]
    fn a_whole_torrent_does_not_count_other_files() {
        let folder = Folder::new();
        folder.fill("Game/data/other.bin");
        let files = vec![TorrentFile {
            path: folder.0.join("Game/data/a.bin"),
            size: TOTAL,
        }];
        assert_refused(space(&folder.download(), Some(files.clone())));
        folder.fill("Game/data/a.bin");
        assert!(space(&folder.download(), Some(files)).enough);
    }

    /// The download goes on writing while its files are read.
    #[test]
    fn the_free_space_is_read_again_after_the_files() {
        let folder = Folder::new();
        folder.fill("Game/data/a.bin");
        let reads = std::cell::Cell::new(0);
        let free = |_: &Path| {
            reads.set(reads.get() + 1);
            Some(if reads.get() == 1 { FREE } else { MB })
        };
        let space = download_disk_space_with(&folder.download(), None, &free, &|| None).unwrap();
        assert!(!space.enough);
        assert_eq!(space.free, MB);

        reads.set(0);
        let free = |_: &Path| {
            reads.set(reads.get() + 1);
            (reads.get() == 1).then_some(FREE)
        };
        assert_refused(
            download_disk_space_with(&folder.download(), None, &free, &|| None).unwrap(),
        );
    }

    /// The holes of a sparse file still need space.
    #[test]
    fn a_sparse_file_counts_only_what_it_holds() {
        let folder = Folder::new();
        let path = folder.0.join("Game/data/a.bin");
        let file = std::fs::File::create(&path).unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::System::IO::DeviceIoControl;
            use windows_sys::Win32::System::Ioctl::FSCTL_SET_SPARSE;
            let mut returned = 0;
            let ok = unsafe {
                DeviceIoControl(
                    file.as_raw_handle() as _,
                    FSCTL_SET_SPARSE,
                    std::ptr::null(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    &mut returned,
                    std::ptr::null_mut(),
                )
            };
            assert_ne!(ok, 0);
        }
        file.set_len(SPARSE_LENGTH).unwrap();
        assert!(allocated_size(&path) < MB);
    }
}
