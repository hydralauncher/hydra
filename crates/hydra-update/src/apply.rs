//! Installing a staged update, run by the app right before it exits, or as
//! it starts when the last run never got to it ([`install_on_start`]):
//!
//! - Windows folder: every file of the staged folder replaces its copy in
//!   the app folder. A running executable or DLL can't be overwritten but
//!   can be renamed, so each existing file is renamed to `<name>.hydra-old`
//!   first; any failure puts everything back. The next start removes the
//!   old files (`old-files.json`).
//! - Windows installer: electron-builder's NSIS installer with `--updated`
//!   (`/S` when quitting, `--force-run` when restarting).
//! - Linux AppImage: the new file takes the running one's place (renaming
//!   over a running AppImage is fine: its mount keeps the old inode), under
//!   the new name when the old name carried a version.
//! - macOS app bundle: the new bundle is copied next to the running one,
//!   its signature checked once more there, and the two exchange places in
//!   one step (a running app keeps its open files). The old one waits
//!   hidden beside it.
//!
//! `last-result.json` tells the next start how it went.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::stage::{self, Kind, Staged};
use crate::{Target, health};

const OLD_SUFFIX: &str = ".hydra-old";

/// A file's copy under its old name, kept until the next start.
fn old_name(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(OLD_SUFFIX);
    let first = PathBuf::from(name);
    if !first.exists() || std::fs::remove_file(&first).is_ok() {
        return first;
    }
    // an older one is still held: pick a free name
    (1..100)
        .map(|n| {
            let mut name = target.as_os_str().to_owned();
            name.push(format!("{OLD_SUFFIX}-{n}"));
            PathBuf::from(name)
        })
        .find(|p| !p.exists())
        .unwrap_or(first)
}

fn files_under(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                stack.push(path);
            } else {
                out.push(path.strip_prefix(root).unwrap_or(&path).to_path_buf());
            }
        }
    }
    out.sort();
    Ok(out)
}

/// What a swap changed: each replaced file with its old copy's name, and
/// the files it added.
#[derive(Debug, Default)]
pub struct Swapped {
    pub moved: Vec<(PathBuf, PathBuf)>,
    pub added: Vec<PathBuf>,
}

/// Replaces `install_dir`'s files with `staged_root`'s, keeping the old
/// ones under another name (to undo the install, or delete once the new
/// build confirmed itself). Files the new version doesn't ship stay where
/// they are.
pub fn swap_folder(staged_root: &Path, install_dir: &Path) -> Result<Swapped, String> {
    let files = files_under(staged_root).map_err(|e| format!("{}: {e}", staged_root.display()))?;
    if files.is_empty() {
        return Err("the staged update is empty".into());
    }
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut created: Vec<PathBuf> = Vec::new();
    let mut added: Vec<PathBuf> = Vec::new();
    let result = (|| {
        for rel in &files {
            let target = install_dir.join(rel);
            if target.exists() {
                let old = old_name(&target);
                std::fs::rename(&target, &old).map_err(|e| format!("{}: {e}", target.display()))?;
                moved.push((target.clone(), old));
            } else {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("{}: {e}", parent.display()))?;
                }
                added.push(target.clone());
            }
            created.push(target.clone());
            std::fs::copy(staged_root.join(rel), &target)
                .map_err(|e| format!("{}: {e}", target.display()))?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(Swapped { moved, added }),
        Err(error) => {
            for path in created.iter().rev() {
                let _ = std::fs::remove_file(path);
            }
            for (target, old) in moved.iter().rev() {
                let _ = std::fs::rename(old, target);
            }
            Err(error)
        }
    }
}

/// Where the new AppImage goes: the old name when it has no version in it
/// (the user renamed it) or matches the new one, else the new file's name
/// in the same folder.
pub fn appimage_destination(current: &Path, staged: &Path) -> PathBuf {
    let current_name = current
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let staged_name = staged
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let has_version = {
        let digits: Vec<&str> = current_name
            .split(|c: char| !c.is_ascii_digit() && c != '.')
            .collect();
        digits.iter().any(|part| {
            let pieces: Vec<&str> = part.split('.').collect();
            pieces.windows(3).any(|w| {
                w.iter()
                    .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
            })
        })
    };
    if staged_name == current_name || !has_version || staged_name.is_empty() {
        current.to_path_buf()
    } else {
        current.with_file_name(staged_name)
    }
}

/// The kept copy of the running AppImage or app bundle: hidden, next to it.
fn hidden_old_name(current: &Path) -> PathBuf {
    let name = current
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    current.with_file_name(format!(".{name}{OLD_SUFFIX}"))
}

/// Puts the staged AppImage in place of `current`, keeping the running one
/// hidden next to it. Returns where the new one went and the old one's
/// name.
pub fn replace_appimage(staged: &Path, current: &Path) -> Result<(PathBuf, PathBuf), String> {
    let destination = appimage_destination(current, staged);
    let dir = destination
        .parent()
        .ok_or_else(|| format!("{}: no folder", destination.display()))?;
    // copy next to it first (same file system), then rename into place
    let temp = dir.join(format!(
        ".{}.hydra-update",
        destination
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    let result = (|| {
        std::fs::copy(staged, &temp).map_err(|e| format!("{}: {e}", temp.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("{}: {e}", temp.display()))?;
        }
        // renaming the running AppImage is fine: its mount keeps the inode
        let old = hidden_old_name(current);
        let _ = std::fs::remove_file(&old);
        std::fs::rename(current, &old).map_err(|e| format!("{}: {e}", current.display()))?;
        if let Err(e) = std::fs::rename(&temp, &destination) {
            let _ = std::fs::rename(&old, current);
            return Err(format!("{}: {e}", destination.display()));
        }
        Ok(old)
    })();
    match result {
        Ok(old) => Ok((destination, old)),
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(e)
        }
    }
}

/// Deletes a file, or a folder with everything in it.
pub(crate) fn remove(path: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(path)?.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Two paths on the same volume trade places, in one step.
#[cfg(target_os = "macos")]
pub(crate) fn exchange(a: &Path, b: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let a = std::ffi::CString::new(a.as_os_str().as_bytes())?;
    let b = std::ffi::CString::new(b.as_os_str().as_bytes())?;
    // SAFETY: both are C strings that outlive the call.
    match unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
    }
}

/// Copies a folder of plain files (staging refuses links).
#[cfg(target_os = "macos")]
fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", from.display()))?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", source.display()))?;
        if kind.is_dir() {
            copy_folder(&source, &target)?;
        } else if kind.is_file() {
            std::fs::copy(&source, &target).map_err(|e| format!("{}: {e}", target.display()))?;
        } else {
            return Err(format!("{}: not a file", source.display()));
        }
    }
    Ok(())
}

/// Puts the staged bundle in place of `current`. Returns where the old one
/// is kept: hidden, next to it.
#[cfg(target_os = "macos")]
pub fn replace_bundle(staged: &Path, current: &Path, version: &str) -> Result<PathBuf, String> {
    let old = hidden_old_name(current);
    if old.exists() {
        remove(&old).map_err(|e| format!("{}: {e}", old.display()))?;
    }
    let result = copy_folder(staged, &old)
        // it waited on disk since staging checked it
        .and_then(|()| crate::bundle::verify(&old, current, version))
        .and_then(|()| exchange(&old, current).map_err(|e| format!("{}: {e}", current.display())));
    if let Err(e) = result {
        let _ = remove(&old);
        return Err(e);
    }
    Ok(old)
}

#[cfg(not(target_os = "macos"))]
pub fn replace_bundle(_: &Path, _: &Path, _: &str) -> Result<PathBuf, String> {
    Err("app bundles install on macOS only".into())
}

/// The installer's arguments: `--updated`, plus `/S` when silent and
/// `--force-run` to start the app after.
pub fn installer_args(silent: bool, run_after: bool) -> Vec<&'static str> {
    let mut args = vec!["--updated"];
    if silent {
        args.push("/S");
    }
    if run_after {
        args.push("--force-run");
    }
    args
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LastResult {
    pub version: String,
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
}

fn result_path(updater_dir: &Path) -> PathBuf {
    updater_dir.join("last-result.json")
}

fn old_files_path(updater_dir: &Path) -> PathBuf {
    updater_dir.join("old-files.json")
}

/// What the install did.
#[derive(Debug)]
pub struct Applied {
    /// The program to start for a restart (the new AppImage, or the
    /// folder's or bundle's executable); none for an installer (it starts the app).
    pub relaunch: Option<PathBuf>,
}

/// Records the rollback; when that fails, puts the old files back (an
/// install that couldn't be undone later isn't kept).
fn arm_or_undo(
    updater_dir: &Path,
    version: &str,
    from: &str,
    plan: health::Plan,
) -> Result<(), String> {
    let Err(e) = health::arm(updater_dir, version, from, plan.clone()) else {
        return Ok(());
    };
    match health::undo(&plan) {
        Ok(bad) => leave_for_next_start(updater_dir, bad),
        Err(undo) => log::error!("Update {version}: could not put the old files back: {undo}"),
    }
    Err(format!("the rollback record couldn't be saved: {e}"))
}

/// Adds files to delete on the next start (old copies still held).
pub fn leave_for_next_start(updater_dir: &Path, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let mut left: Vec<PathBuf> = std::fs::read(old_files_path(updater_dir))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    left.extend(paths);
    let _ = std::fs::write(
        old_files_path(updater_dir),
        serde_json::to_vec(&left).unwrap_or_default(),
    );
}

/// Installs `staged` into `target` (the running build is `from`), then
/// records the result and arms the rollback ([`crate::health`]). `restart`
/// only changes how an installer is run.
pub fn apply(
    updater_dir: &Path,
    staged: &Staged,
    target: &Target,
    restart: bool,
    from: &str,
) -> Result<Applied, String> {
    let result = match (staged.kind, target) {
        (Kind::Folder, Target::Folder { dir, exe_name }) => swap_folder(&staged.path, dir)
            .and_then(|swapped| {
                let relaunch = dir.join(exe_name);
                arm_or_undo(
                    updater_dir,
                    &staged.version,
                    from,
                    health::Plan {
                        restore: swapped.moved,
                        remove: swapped.added,
                        relaunch: relaunch.clone(),
                    },
                )?;
                Ok(Applied {
                    relaunch: Some(relaunch),
                })
            }),
        (Kind::Installer, Target::Folder { .. }) => {
            let mut command = hydra_core::process::command(&staged.path);
            command.args(installer_args(!restart, restart));
            spawn_detached(&mut command)
                .map(|_| Applied { relaunch: None })
                .map_err(|e| format!("{}: {e}", staged.path.display()))
        }
        (Kind::AppImage, Target::AppImage { path }) => replace_appimage(&staged.path, path)
            .and_then(|(destination, old)| {
                let renamed = destination != *path;
                arm_or_undo(
                    updater_dir,
                    &staged.version,
                    from,
                    health::Plan {
                        restore: vec![(path.clone(), old)],
                        remove: if renamed {
                            vec![destination.clone()]
                        } else {
                            Vec::new()
                        },
                        relaunch: path.clone(),
                    },
                )?;
                Ok(Applied {
                    relaunch: Some(destination),
                })
            }),
        (Kind::Bundle, Target::Bundle { path, exe_name }) => {
            replace_bundle(&staged.path, path, &staged.version).and_then(|old| {
                let relaunch = path.join("Contents/MacOS").join(exe_name);
                arm_or_undo(
                    updater_dir,
                    &staged.version,
                    from,
                    health::Plan {
                        restore: vec![(path.clone(), old)],
                        remove: Vec::new(),
                        relaunch: relaunch.clone(),
                    },
                )?;
                Ok(Applied {
                    relaunch: Some(relaunch),
                })
            })
        }
        _ => Err(format!(
            "a {:?} update can't be installed into {target:?}",
            staged.kind
        )),
    };
    let record = LastResult {
        version: staged.version.clone(),
        ok: result.is_ok(),
        error: result.as_ref().err().cloned(),
    };
    let _ = std::fs::write(
        result_path(updater_dir),
        serde_json::to_vec(&record).unwrap_or_default(),
    );
    match &result {
        Ok(_) => {
            log::info!("Update {} installed", staged.version);
            // the folder's staged copy and the download aren't needed any more
            // (an installer still runs from its file)
            if staged.kind != Kind::Installer {
                stage::clear(updater_dir);
            }
        }
        Err(e) => log::error!("Update {} could not be installed: {e}", staged.version),
    }
    result
}

/// How the last install went, read once by the next start; also removes
/// the old files the install left behind. A staged update this build
/// already is (or is newer than) is dropped.
pub fn finish_previous(updater_dir: &Path, current_version: &str) -> Option<LastResult> {
    if let Ok(bytes) = std::fs::read(old_files_path(updater_dir)) {
        let old: Vec<PathBuf> = serde_json::from_slice(&bytes).unwrap_or_default();
        let left: Vec<PathBuf> = old
            .into_iter()
            .filter(|p| p.exists() && remove(p).is_err())
            .collect();
        if left.is_empty() {
            let _ = std::fs::remove_file(old_files_path(updater_dir));
        } else {
            let _ = std::fs::write(
                old_files_path(updater_dir),
                serde_json::to_vec(&left).unwrap_or_default(),
            );
        }
    }
    if let Some(staged) = stage::read(updater_dir)
        && !crate::manifest::is_newer(&staged.version, current_version)
    {
        stage::clear(updater_dir);
    }
    let bytes = std::fs::read(result_path(updater_dir)).ok()?;
    let _ = std::fs::remove_file(result_path(updater_dir));
    serde_json::from_slice(&bytes).ok()
}

/// A staged update still to install: newer than `current`, not a version
/// this install rolled back from, and installable where this copy runs. A
/// refused one is dropped.
pub fn waiting(updater_dir: &Path, current: &str) -> Option<(Staged, Target)> {
    let staged = stage::read(updater_dir)?;
    if !crate::manifest::is_newer(&staged.version, current) {
        return None;
    }
    let version = crate::manifest::version(&staged.version);
    if health::refused(updater_dir)
        .iter()
        .any(|v| crate::manifest::version(v) == version)
    {
        log::info!(
            "Update {} was rolled back here, dropping it",
            staged.version
        );
        stage::clear(updater_dir);
        return None;
    }
    let target = crate::detect_target();
    target.can_install().then_some((staged, target))
}

/// The version [`install_on_start`] last tried.
fn start_attempt_path(updater_dir: &Path) -> PathBuf {
    updater_dir.join("start-install.txt")
}

/// Installs a waiting update as the app starts, before any window: the
/// last run downloaded it but never installed it (its quit was forced, the
/// system shut down, or it was killed). Tried once per version, so an
/// install that fails here can't fail on every start; the next quit tries
/// again. None when nothing waits.
pub fn install_on_start(updater_dir: &Path, current: &str) -> Option<Result<Applied, String>> {
    let (staged, target) = waiting(updater_dir, current)?;
    let attempt = start_attempt_path(updater_dir);
    if std::fs::read_to_string(&attempt).is_ok_and(|v| v.trim() == staged.version) {
        return None;
    }
    let _ = std::fs::write(&attempt, &staged.version);
    log::info!(
        "Update {} is waiting, installing it on start",
        staged.version
    );
    Some(apply(updater_dir, &staged, &target, true, current))
}

pub fn restarted(args: &[String]) -> bool {
    args.iter().any(|arg| arg == UPDATED_FROM)
}

/// Starts `command` on its own, outliving this process.
pub fn spawn_detached(command: &mut Command) -> std::io::Result<u32> {
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // its own session: closing our terminal doesn't take it down
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    command.spawn().map(|child| child.id())
}

/// The argument a restarted build gets: wait for this process first.
pub const UPDATED_FROM: &str = "--updated-from";

/// Starts the updated app, which waits for `pid` to exit.
pub fn relaunch(program: &Path, pid: u32) -> std::io::Result<()> {
    relaunch_with(program, pid, &[])
}

/// [`relaunch`] with more arguments for the new start (`--hidden`, the
/// arguments this start got).
pub fn relaunch_with(program: &Path, pid: u32, args: &[String]) -> std::io::Result<()> {
    relaunch_in(program, pid, args, &[])
}

pub fn relaunch_in(
    program: &Path,
    pid: u32,
    args: &[String],
    variables: &[(&str, Option<std::ffi::OsString>)],
) -> std::io::Result<()> {
    let mut command = hydra_core::process::command(program);
    for (name, value) in variables {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command.arg(UPDATED_FROM).arg(pid.to_string()).args(args);
    if let Some(dir) = program.parent() {
        command.current_dir(dir);
    }
    // the AppImage runtime sets these for its own child; the new one sets
    // its own
    for var in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
        command.env_remove(var);
    }
    let child = spawn_detached(&mut command)?;
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(child);
    }
    #[cfg(not(windows))]
    let _ = child;
    Ok(())
}

/// `--updated-from <pid>`: waits (at most `timeout`) for the build that
/// started us to exit, so it has let go of the single-instance lock and its
/// files. Returns whether the argument was there.
pub fn wait_for_previous(args: &[String], timeout: Duration) -> bool {
    let Some(pid) = args
        .iter()
        .position(|a| a == UPDATED_FROM)
        .and_then(|i| args.get(i + 1))
        .and_then(|p| p.parse::<u32>().ok())
    else {
        return false;
    };
    wait_for_exit(pid, timeout);
    true
}

#[cfg(windows)]
pub fn wait_for_exit(pid: u32, timeout: Duration) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::FileSystem::SYNCHRONIZE;
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject};
    // SAFETY: plain Win32 calls on a handle we own and close.
    unsafe {
        let handle = OpenProcess(SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            return;
        }
        WaitForSingleObject(handle, timeout.as_millis().min(u32::MAX as u128) as u32);
        CloseHandle(handle);
    }
}

#[cfg(unix)]
pub fn wait_for_exit(pid: u32, timeout: Duration) {
    let start = std::time::Instant::now();
    // SAFETY: kill with signal 0 only checks that the process exists.
    while unsafe { libc::kill(pid as libc::pid_t, 0) } == 0 && start.elapsed() < timeout {
        std::thread::sleep(Duration::from_millis(100));
    }
}
