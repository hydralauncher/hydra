//! Moving an installed game to another folder: the checks, the
//! "Steam-style" copy engine (files of a folder eight at a time, then its
//! folders, progress every 100ms, the source removed at the end), and the
//! drives a game can move to.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

/// One progress report.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    /// copied / total, 0 to 1
    pub progress: f64,
    /// MB/s (MiB)
    pub speed: f64,
    /// seconds, rounded up
    pub eta: u64,
    pub transferred: u64,
    pub total: u64,
}

/// Why a transfer failed (its `error` strings).
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    Cancelled,
    NotEnoughSpace { needed: u64, available: u64 },
    SameFolder,
    InsideSource,
    DestinationExists,
    DestinationUnavailable,
    RootNotFound,
    GameNotFound,
    DatabaseUpdate,
    Other(String),
}

impl Failure {
    /// The failure's error string.
    pub fn message(&self) -> String {
        match self {
            Failure::Cancelled => "Transfer cancelled".into(),
            Failure::NotEnoughSpace { .. } => "not_enough_space".into(),
            Failure::SameFolder => "Game is already in this location".into(),
            Failure::InsideSource => "Destination is inside source folder".into(),
            Failure::DestinationExists => "Destination folder already exists".into(),
            Failure::DestinationUnavailable => "Cannot access destination folder".into(),
            Failure::RootNotFound => "Cannot determine game root folder".into(),
            Failure::GameNotFound => "Game not found or has no executable path".into(),
            Failure::DatabaseUpdate => "Failed to update database".into(),
            Failure::Other(message) => message.clone(),
        }
    }
}

/// Not the game's own folder, not inside it, and not a folder that exists
/// already.
pub fn validate_destination(game_root: &Path, target_root: &Path) -> Result<(), Failure> {
    let normalize = |p: &Path| {
        let resolved = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        let text = resolved.to_string_lossy().into_owned();
        if cfg!(windows) {
            text.to_lowercase()
        } else {
            text
        }
    };
    let (root, target) = (normalize(game_root), normalize(target_root));
    if root == target {
        return Err(Failure::SameFolder);
    }
    if target.starts_with(&format!("{root}{}", std::path::MAIN_SEPARATOR)) {
        return Err(Failure::InsideSource);
    }
    match std::fs::metadata(target_root) {
        Ok(_) => Err(Failure::DestinationExists),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(Failure::DestinationUnavailable),
    }
}

/// statfs' free blocks at the destination; a folder that can't be read (it
/// doesn't exist yet) skips the check.
pub fn check_space(dest_parent: &Path, needed: u64) -> Result<(), Failure> {
    // statfs fails on a folder that does not exist yet (fs2 would ask its
    // volume on Windows)
    if !dest_parent.is_dir() {
        return Ok(());
    }
    match fs2::free_space(dest_parent) {
        Ok(available) if available < needed => Err(Failure::NotEnoughSpace { needed, available }),
        _ => Ok(()),
    }
}

/// A drive or mount the game can move to.
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub root: String,
    pub label: String,
    pub free: u64,
    pub total: u64,
}

fn drive_info(root: &str, label: String) -> Option<Drive> {
    let total = fs2::total_space(root).ok()?;
    if total == 0 {
        return None;
    }
    let free = fs2::available_space(root).ok()?;
    Some(Drive {
        root: root.to_string(),
        label,
        free,
        total,
    })
}

/// A: to Z: on Windows, the device and FUSE mounts of /proc/mounts on Linux
/// (`/` when there are none), nothing elsewhere.
pub fn available_drives() -> Vec<Drive> {
    if cfg!(windows) {
        return (b'A'..=b'Z')
            .filter_map(|letter| {
                let root = format!("{}:\\", letter as char);
                drive_info(&root, root[..2].to_string())
            })
            .collect();
    }
    if cfg!(target_os = "linux") {
        let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
        return linux_mount_points(&mounts)
            .into_iter()
            .filter_map(|root| drive_info(&root, root.clone()))
            .collect();
    }
    Vec::new()
}

const LINUX_IGNORED_FS_TYPES: [&str; 22] = [
    "proc",
    "sysfs",
    "tmpfs",
    "devtmpfs",
    "devpts",
    "overlay",
    "squashfs",
    "nsfs",
    "cgroup",
    "cgroup2",
    "pstore",
    "bpf",
    "tracefs",
    "securityfs",
    "configfs",
    "debugfs",
    "mqueue",
    "hugetlbfs",
    "fusectl",
    "ramfs",
    "autofs",
    "binfmt_misc",
];

pub fn linux_mount_points(mounts: &str) -> Vec<String> {
    let mut points: Vec<String> = Vec::new();
    let appdir = std::env::var("APPDIR")
        .map(|v| v.trim_end_matches('/').to_string())
        .unwrap_or_default();
    for line in mounts.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let mut fields = line.split(' ');
        let (source, target, fs_type, options) = (
            fields.next().unwrap_or(""),
            fields.next().unwrap_or(""),
            fields.next().unwrap_or(""),
            fields.next().unwrap_or(""),
        );
        if target.is_empty() || LINUX_IGNORED_FS_TYPES.contains(&fs_type) {
            continue;
        }
        if options.split(',').any(|o| o == "ro") {
            continue;
        }
        if !source.starts_with("/dev/") && !fs_type.starts_with("fuse.") {
            continue;
        }
        let decoded = target
            .replace("\\040", " ")
            .replace("\\011", "\t")
            .replace("\\012", "\n")
            .replace("\\134", "\\");
        if decoded.starts_with("/tmp/.mount_") || (!appdir.is_empty() && decoded == appdir) {
            continue;
        }
        if !points.contains(&decoded) {
            points.push(decoded);
        }
    }
    if points.is_empty() {
        points.push("/".into());
    }
    points
}

const CONCURRENCY: usize = 8;
const BLOCK_SIZE: usize = 1024 * 1024;
const REPORT_INTERVAL: Duration = Duration::from_millis(100);

/// The Steam-style copy engine: copies `src` into `dest`, then removes
/// `src`.
pub struct Mover<'a> {
    total: u64,
    copied: AtomicU64,
    started: Instant,
    last_report: Mutex<Option<Instant>>,
    cancel: Arc<AtomicBool>,
    report: &'a (dyn Fn(Progress) + Sync),
    /// a pause per block (dev builds: a slow copy to look at)
    throttle: Option<Duration>,
}

impl<'a> Mover<'a> {
    pub fn new(total: u64, cancel: Arc<AtomicBool>, report: &'a (dyn Fn(Progress) + Sync)) -> Self {
        Mover {
            total,
            copied: AtomicU64::new(0),
            started: Instant::now(),
            last_report: Mutex::new(None),
            cancel,
            report,
            throttle: None,
        }
    }

    pub fn throttle(mut self, pause: Option<Duration>) -> Self {
        self.throttle = pause;
        self
    }

    /// `Err("cancelled")` once cancelled.
    pub fn move_game(&self, src: &Path, dest: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
        self.copy_directory(src, dest)?;
        let _ = std::fs::remove_dir_all(src);
        Ok(())
    }

    fn check_cancelled(&self) -> Result<(), String> {
        if self.cancel.load(Ordering::Relaxed) {
            Err("cancelled".into())
        } else {
            Ok(())
        }
    }

    fn copy_directory(&self, src: &Path, dest: &Path) -> Result<(), String> {
        let mut files: Vec<PathBuf> = Vec::new();
        let mut dirs: Vec<PathBuf> = Vec::new();
        for entry in std::fs::read_dir(src).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_file() {
                files.push(entry.path());
            } else if kind.is_dir() {
                dirs.push(entry.path());
            }
        }
        for batch in files.chunks(CONCURRENCY) {
            self.check_cancelled()?;
            let results: Vec<Result<(), String>> = std::thread::scope(|scope| {
                let handles: Vec<_> = batch
                    .iter()
                    .map(|file| {
                        let target = dest.join(file.file_name().unwrap_or_default());
                        scope.spawn(move || self.copy_file(file, &target))
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| {
                        h.join()
                            .unwrap_or_else(|_| Err("copy thread panicked".into()))
                    })
                    .collect()
            });
            if let Some(error) = results.into_iter().find_map(Result::err) {
                return Err(error);
            }
        }
        for dir in dirs {
            self.check_cancelled()?;
            let target = dest.join(dir.file_name().unwrap_or_default());
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            self.copy_directory(&dir, &target)?;
        }
        Ok(())
    }

    fn copy_file(&self, src: &Path, dest: &Path) -> Result<(), String> {
        use std::io::{Read, Write};
        self.check_cancelled()?;
        let mut reader = std::fs::File::open(src).map_err(|e| e.to_string())?;
        let mut writer = std::fs::File::create(dest).map_err(|e| e.to_string())?;
        let mut buffer = vec![0u8; BLOCK_SIZE];
        loop {
            self.check_cancelled()?;
            let read = reader.read(&mut buffer).map_err(|e| e.to_string())?;
            if read == 0 {
                break;
            }
            writer
                .write_all(&buffer[..read])
                .map_err(|e| e.to_string())?;
            self.add_bytes(read as u64);
            if let Some(pause) = self.throttle {
                std::thread::sleep(pause);
            }
        }
        writer.flush().map_err(|e| e.to_string())?;
        if let Ok(meta) = std::fs::metadata(src)
            && let Ok(modified) = meta.modified()
        {
            let _ = writer.set_modified(modified);
        }
        Ok(())
    }

    fn add_bytes(&self, bytes: u64) {
        let copied = self.copied.fetch_add(bytes, Ordering::Relaxed) + bytes;
        let now = Instant::now();
        {
            let mut last = self.last_report.lock().unwrap();
            if last.is_some_and(|at| now.duration_since(at) < REPORT_INTERVAL) {
                return;
            }
            *last = Some(now);
        }
        (self.report)(progress_at(
            copied,
            self.total,
            now.duration_since(self.started),
        ));
    }
}

/// The progress numbers after `elapsed`.
pub fn progress_at(copied: u64, total: u64, elapsed: Duration) -> Progress {
    let seconds = elapsed.as_secs_f64();
    let speed = if seconds > 0.0 {
        copied as f64 / seconds / 1_048_576.0
    } else {
        0.0
    };
    let remaining = total.saturating_sub(copied) as f64;
    let eta = if speed > 0.0 {
        (remaining / (speed * 1_048_576.0)).ceil() as u64
    } else {
        0
    };
    Progress {
        progress: copied as f64 / total.max(1) as f64,
        speed: speed.max(0.0),
        eta,
        transferred: copied,
        total,
    }
}

/// A channel-backed reporter for a mover on a worker thread.
pub fn channel() -> (impl Fn(Progress) + Sync, mpsc::Receiver<Progress>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    (
        move |p: Progress| {
            let _ = tx.lock().unwrap().send(p);
        },
        rx,
    )
}

pub fn format_eta(seconds: u64) -> String {
    match seconds {
        0 => String::new(),
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m {}s", s / 60, s % 60),
        s if s < 86400 => format!("{}h {}m", s / 3600, (s % 3600) / 60),
        s => format!("{}d {}h", s / 86400, (s % 86400) / 3600),
    }
}

/// Decimal units.
pub fn format_size(bytes: f64) -> String {
    if bytes >= 1e12 {
        format!("{:.1} TB", bytes / 1e12)
    } else if bytes >= 1e9 {
        format!("{:.1} GB", bytes / 1e9)
    } else if bytes >= 1e6 {
        format!("{:.1} MB", bytes / 1e6)
    } else {
        format!("{:.0} KB", bytes / 1e3)
    }
}
