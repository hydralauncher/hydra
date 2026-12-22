//! A PKG written into a game folder.
//!
//! - A game PKG goes to `<the PKG's folder>/<TITLE ID>`: extracted next to
//!   it (`.<name>.hydra-install`) and renamed in at the end, so an existing
//!   folder is never left half overwritten. A folder that already has this
//!   game is kept; a folder with anything else is never replaced.
//! - An update PKG must fit the game folder (a game there, the same TITLE
//!   ID, a newer APP_VER). It is extracted next to it
//!   (`.<name>.hydra-update`) and moved over it, the version file last, so a
//!   cancel or a failure leaves the game as it was and stopping halfway
//!   still reads as the old version.
//! - Up to 4 worker threads split the files (one fewer than the CPUs);
//!   decrypting is CPU bound. The first worker checks the free space against
//!   the whole PKG. Workers stop at their next block when one fails or the
//!   install is cancelled, closing their files, and the install waits for
//!   all of them.
//! - Installs run one at a time: a download finishing while an update is
//!   applied could otherwise write the same folder.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::extract::{self, Shard};
use super::info::{Error, ErrorCode, Info, Kind, read_info};
use super::keys;

/// Workers that split the files of a PKG: on the Crash Team Racing PKG
/// (14 GB) 4 workers took 96 s against 247 s for one.
const MAX_EXTRACTION_WORKERS: usize = 4;
/// The workers' progress, at most this often.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

/// An install's cancel signal: cancel stops its workers at their next
/// block.
#[derive(Clone, Default, Debug)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Cancel {
        Cancel::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// The same token (a clone of it).
    pub(crate) fn same_as(&self, other: &Cancel) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

pub struct InstallOptions<'a> {
    pub pkg_path: &'a Path,
    /// The game folder an update goes to (else the folder beside the PKG).
    pub game_directory: Option<&'a Path>,
    /// 0..1 over the whole PKG.
    pub on_progress: &'a (dyn Fn(f64) + Sync),
    pub cancel: &'a Cancel,
    /// Only for PKGs Hydra downloaded; a PKG the user picked is kept.
    pub delete_pkg: bool,
    pub addon_directory: Option<&'a Path>,
}

#[derive(Clone, Debug)]
pub struct InstallResult {
    pub info: Info,
    pub game_directory: PathBuf,
}

const PARAM_SFO: [&str; 2] = ["sce_sys", "param.sfo"];

fn param_sfo(directory: &Path) -> PathBuf {
    directory.join(PARAM_SFO[0]).join(PARAM_SFO[1])
}

fn has_game_files(directory: &Path) -> bool {
    directory.join("eboot.bin").exists() && directory.join("sce_sys").exists()
}

pub fn is_pkg_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pkg"))
}

/// "01.09" and "0109" both read as 109.
fn version_number(version: Option<&str>) -> Option<u64> {
    let digits: String = version?.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    // a huge version is a huge number, never an error
    Some(digits.parse().unwrap_or(u64::MAX))
}

/// A value of the folder's `sce_sys/param.sfo` (normalized like
/// `param_sfo::value`).
pub fn read_folder_param(directory: &Path, key: &str) -> Option<String> {
    crate::param_sfo::read_value(&param_sfo(directory), key)
}

/// `CUSA-00552` and `CUSA00552` are the same game.
pub(crate) fn same_title_id(a: Option<&str>, b: &str) -> bool {
    a.is_some_and(|a| {
        // only letters, digits and `_`
        let squashed: String = a
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        squashed.to_uppercase() == b.to_uppercase()
    })
}

/// An error when the update PKG does not fit the extracted game folder.
pub fn assert_update_fits(info: &Info, game_directory: &Path) -> Result<(), Error> {
    if !has_game_files(game_directory) {
        return Err(Error::new(
            ErrorCode::MissingBaseGame,
            format!("No extracted game for update {}", info.title_id),
        ));
    }
    let folder_title = read_folder_param(game_directory, "TITLE_ID");
    if let Some(folder) = folder_title.as_deref()
        && !same_title_id(Some(folder), &info.title_id)
    {
        return Err(Error::new(
            ErrorCode::OtherGame,
            format!("Update {} is for another game than {folder}", info.title_id),
        ));
    }
    let installed = version_number(read_folder_param(game_directory, "APP_VER").as_deref());
    let update = version_number(info.app_version.as_deref());
    if let (Some(installed), Some(update)) = (installed, update)
        && update <= installed
    {
        return Err(Error::new(
            ErrorCode::NotNewer,
            format!(
                "Update {} is not newer than the installed game",
                info.app_version.as_deref().unwrap_or_default()
            ),
        ));
    }
    Ok(())
}

fn worker_count() -> usize {
    let parallelism = std::thread::available_parallelism().map_or(1, |n| n.get());
    parallelism
        .saturating_sub(1)
        .clamp(1, MAX_EXTRACTION_WORKERS)
}

/// The closest folder that exists, for the space check.
fn find_existing_path(target: &Path) -> Option<&Path> {
    let mut current = target;
    while !current.exists() {
        current = current.parent()?;
    }
    Some(current)
}

fn has_free_space(target: &Path, bytes: u64) -> bool {
    let Some(existing) = find_existing_path(target) else {
        return true;
    };
    fs2::available_space(existing).map_or(true, |free| free >= bytes)
}

/// The PKG's files into `output`, split between the workers.
fn run_workers(
    pkg_path: &Path,
    output: &Path,
    on_progress: &(dyn Fn(f64) + Sync),
    cancel: &Cancel,
) -> Result<(), Error> {
    let keys = keys::get()?;
    if cancel.is_cancelled() {
        return Err(Error::cancelled());
    }
    let count = worker_count();
    let written: Vec<AtomicU64> = (0..count).map(|_| AtomicU64::new(0)).collect();
    let pkg_bytes = AtomicU64::new(0);
    // Workers stop themselves at the next block when this is set, closing
    // their files.
    let stop = AtomicBool::new(false);
    let first_error: Mutex<Option<Error>> = Mutex::new(None);
    let report = |progress: f64| on_progress(progress.min(1.0));
    // HYDRA_DEV_PS4_PKG_DELAY_MS: a pause after every block written, so a
    // small fixture PKG extracts slowly enough to watch (test runs only)
    let dev_delay = std::env::var("HYDRA_DEV_PS4_PKG_DELAY_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map(Duration::from_millis);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..count)
            .map(|index| {
                let (keys, written, pkg_bytes, stop, first_error) =
                    (&keys, &written, &pkg_bytes, &stop, &first_error);
                std::thread::Builder::new()
                    .name(format!("ps4-pkg-worker-{index}"))
                    .spawn_scoped(scope, move || {
                        let mut checked_space = false;
                        let mut last_report: Option<Instant> = None;
                        let result = extract::extract(extract::Options {
                            pkg_path,
                            output_directory: output,
                            keys,
                            shard: Shard { index, count },
                            on_progress: &mut |p| {
                                if let Some(delay) = dev_delay {
                                    std::thread::sleep(delay);
                                }
                                if stop.load(Ordering::SeqCst) || cancel.is_cancelled() {
                                    return Err(Error::cancelled());
                                }
                                if !checked_space {
                                    checked_space = true;
                                    // Only the first worker checks, against the whole PKG.
                                    if index == 0 && !has_free_space(output, p.pkg_bytes) {
                                        return Err(Error::new(
                                            ErrorCode::NoSpace,
                                            "Not enough disk space",
                                        ));
                                    }
                                }
                                let now = Instant::now();
                                if p.written_bytes < p.total_bytes
                                    && last_report.is_some_and(|at| now - at < PROGRESS_INTERVAL)
                                {
                                    return Ok(());
                                }
                                last_report = Some(now);
                                written[index].store(p.written_bytes, Ordering::SeqCst);
                                pkg_bytes.store(p.pkg_bytes, Ordering::SeqCst);
                                if p.pkg_bytes > 0 {
                                    let sum: u64 =
                                        written.iter().map(|w| w.load(Ordering::SeqCst)).sum();
                                    report(sum as f64 / p.pkg_bytes as f64);
                                }
                                Ok(())
                            },
                        });
                        if let Err(error) = result {
                            let mut first = first_error.lock().unwrap_or_else(|e| e.into_inner());
                            if first.is_none() {
                                *first = Some(error);
                            }
                            stop.store(true, Ordering::SeqCst);
                        }
                    })
            })
            .collect();
        for handle in handles {
            match handle {
                Ok(handle) => {
                    if handle.join().is_err() {
                        let mut first = first_error.lock().unwrap_or_else(|e| e.into_inner());
                        first.get_or_insert_with(|| Error::failed("PKG worker stopped early"));
                        stop.store(true, Ordering::SeqCst);
                    }
                }
                Err(error) => {
                    let mut first = first_error.lock().unwrap_or_else(|e| e.into_inner());
                    first.get_or_insert_with(|| {
                        Error::failed(format!("PKG worker could not start: {error}"))
                    });
                    stop.store(true, Ordering::SeqCst);
                }
            }
        }
    });
    match first_error.into_inner().unwrap_or_else(|e| e.into_inner()) {
        Some(error) => {
            if error.code == ErrorCode::BadKeys {
                keys::forget();
            }
            Err(error)
        }
        None => Ok(()),
    }
}

/// What an update moved into the game folder, so a failed one can be undone.
#[derive(Default)]
struct Moved {
    /// Each file moved in, with where the file it replaced was put aside.
    files: Vec<(PathBuf, Option<PathBuf>)>,
    /// The folders it created, outermost first.
    folders: Vec<PathBuf>,
}

impl Moved {
    /// Puts every replaced file back and removes what the update added, last
    /// move first. False when something could not be restored.
    fn undo(self) -> bool {
        let mut restored = true;
        for (to, replaced) in self.files.into_iter().rev() {
            restored &= match replaced {
                Some(backup) => std::fs::rename(&backup, &to).is_ok(),
                None => std::fs::remove_file(&to).is_ok(),
            };
        }
        for folder in self.folders.into_iter().rev() {
            let _ = std::fs::remove_dir(&folder);
        }
        restored
    }
}

/// `from` over `to`; a file already at `to` is first moved to `backup`.
fn replace_file(from: &Path, to: &Path, backup: &Path, moved: &mut Moved) -> Result<(), Error> {
    let replaced = match std::fs::symlink_metadata(to) {
        Ok(_) => {
            if let Some(parent) = backup.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::rename(to, backup)?;
            Some(backup.to_path_buf())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    if let Err(error) = std::fs::rename(from, to) {
        if let Some(backup) = &replaced {
            let _ = std::fs::rename(backup, to);
        }
        return Err(error.into());
    }
    moved.files.push((to.to_path_buf(), replaced));
    Ok(())
}

/// Every file of `source` over `target`, replacing what is there, except
/// `last`. Each replaced file is kept under `backup` (the same relative
/// path) and every move is recorded in `moved`, so a failure part way can
/// restore the game as it was.
fn move_into(
    source: &Path,
    target: &Path,
    last: &Path,
    backup: &Path,
    moved: &mut Moved,
) -> Result<(), Error> {
    if !target.exists() {
        std::fs::create_dir(target)?;
        moved.folders.push(target.to_path_buf());
    }
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        if from == last {
            continue;
        }
        let aside = backup.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            move_into(&from, &to, last, &aside, moved)?;
        } else {
            replace_file(&from, &to, &aside, moved)?;
        }
    }
    Ok(())
}

/// Removes a file or a folder with everything in it; a missing path is
/// fine.
fn remove_all(path: &Path) {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => {
            let _ = std::fs::remove_dir_all(path);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(path);
        }
        Err(_) => {}
    }
}

/// `.<name>.<suffix>` next to `directory`.
fn staging_beside(directory: &Path, suffix: &str) -> PathBuf {
    let name = directory
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    directory
        .parent()
        .unwrap_or(Path::new(""))
        .join(format!(".{name}.{suffix}"))
}

fn install_update(
    pkg_path: &Path,
    game_directory: &Path,
    on_progress: &(dyn Fn(f64) + Sync),
    cancel: &Cancel,
) -> Result<(), Error> {
    let staging = staging_beside(game_directory, "hydra-update");
    remove_all(&staging);
    // A backup left by an update that couldn't be undone holds the game's
    // old files: never reuse or remove it.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    let backup = staging_beside(game_directory, &format!("hydra-update-backup-{stamp}"));
    let mut moved = Moved::default();
    let result = (|| {
        run_workers(pkg_path, &staging, on_progress, cancel)?;
        let staged_param = param_sfo(&staging);
        move_into(&staging, game_directory, &staged_param, &backup, &mut moved)?;
        if staged_param.exists() {
            replace_file(
                &staged_param,
                &param_sfo(game_directory),
                &param_sfo(&backup),
                &mut moved,
            )?;
        }
        Ok(())
    })();
    if result.is_ok() || moved.undo() {
        remove_all(&backup);
    } else {
        log::error!(
            "[ps4-pkg] A failed update could not restore every file it replaced in {}; the old files are in {}",
            game_directory.display(),
            backup.display()
        );
    }
    remove_all(&staging);
    result
}

fn is_entitlement_label(label: &str) -> bool {
    (1..=16).contains(&label.len())
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub fn addon_target(addon_directory: &Path, info: &Info) -> Result<PathBuf, Error> {
    let label = info.content_id.split('-').nth(2).unwrap_or_default();
    if !is_entitlement_label(label) {
        return Err(Error::unsupported(format!(
            "Unexpected DLC content id {}",
            info.content_id
        )));
    }
    Ok(addon_directory.join(&info.title_id).join(label))
}

fn is_addon_present(target: &Path, info: &Info) -> bool {
    if info.pfs_image_size == 0 {
        target.is_dir()
    } else {
        std::fs::read_dir(target).is_ok_and(|mut entries| entries.next().is_some())
    }
}

pub fn is_addon_installed(addon_directory: &Path, info: &Info) -> bool {
    addon_target(addon_directory, info).is_ok_and(|target| is_addon_present(&target, info))
}

fn addon_staging(target: &Path) -> PathBuf {
    let title = target.parent().unwrap_or(target);
    let label = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    staging_beside(title, &format!("{label}.hydra-install"))
}

pub fn extracted_game_folder(pkg: &Path) -> Option<PathBuf> {
    let info = read_info(pkg).ok()?;
    if info.kind != Kind::Game || info.is_delta_patch {
        return None;
    }
    let folder = pkg.parent()?.join(&info.title_id);
    has_title(&folder, &info.title_id).then_some(folder)
}

fn install_addon(
    pkg_path: &Path,
    info: &Info,
    target: &Path,
    on_progress: &(dyn Fn(f64) + Sync),
    cancel: &Cancel,
) -> Result<(), Error> {
    if is_addon_present(target, info) {
        return Ok(());
    }
    if info.pfs_image_size == 0 {
        std::fs::create_dir_all(target)?;
        return Ok(());
    }
    let staging = addon_staging(target);
    remove_all(&staging);
    let result = run_workers(pkg_path, &staging, on_progress, cancel).and_then(|()| {
        remove_all(target);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(&staging, target).map_err(Error::from)
    });
    remove_all(&staging);
    result
}

fn has_title(directory: &Path, title_id: &str) -> bool {
    has_game_files(directory)
        && same_title_id(
            read_folder_param(directory, "TITLE_ID").as_deref(),
            title_id,
        )
}

fn install_game(
    pkg_path: &Path,
    info: &Info,
    target: &Path,
    on_progress: &(dyn Fn(f64) + Sync),
    cancel: &Cancel,
) -> Result<(), Error> {
    if has_title(target, &info.title_id) {
        return Ok(());
    }
    if target.exists() {
        return Err(Error::failed(format!(
            "{} already exists and is not {}",
            target.display(),
            info.title_id
        )));
    }
    let staging = staging_beside(target, "hydra-install");
    remove_all(&staging);
    let result = run_workers(pkg_path, &staging, on_progress, cancel)
        .and_then(|()| std::fs::rename(&staging, target).map_err(Error::from));
    remove_all(&staging);
    result
}

/// Two PKGs written at once could land in the same game folder, so installs
/// run one at a time.
static INSTALL_QUEUE: Mutex<()> = Mutex::new(());

/// Blocks until this install ran (after the ones before it).
pub fn install(options: InstallOptions<'_>) -> Result<InstallResult, Error> {
    let _turn = INSTALL_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    install_now(options)
}

fn install_now(options: InstallOptions<'_>) -> Result<InstallResult, Error> {
    let InstallOptions {
        pkg_path,
        game_directory,
        on_progress,
        cancel,
        delete_pkg,
        addon_directory,
    } = options;
    let info = read_info(pkg_path)?;
    if info.is_delta_patch {
        return Err(Error::unsupported("Delta updates are not supported"));
    }
    let beside_pkg = pkg_path
        .parent()
        .unwrap_or(Path::new(""))
        .join(&info.title_id);
    let target = match info.kind {
        Kind::Game => {
            install_game(pkg_path, &info, &beside_pkg, on_progress, cancel)?;
            beside_pkg
        }
        Kind::Patch => {
            let target = game_directory.map_or(beside_pkg, Path::to_path_buf);
            assert_update_fits(&info, &target)?;
            install_update(pkg_path, &target, on_progress, cancel)?;
            target
        }
        Kind::Addon if let Some(addon_directory) = addon_directory => {
            let target = addon_target(addon_directory, &info)?;
            install_addon(pkg_path, &info, &target, on_progress, cancel)?;
            target
        }
        kind => {
            return Err(Error::unsupported(format!(
                "PKG of kind {} is not supported",
                kind.as_str()
            )));
        }
    };
    if delete_pkg {
        match std::fs::remove_file(pkg_path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(InstallResult {
        info,
        game_directory: target,
    })
}
