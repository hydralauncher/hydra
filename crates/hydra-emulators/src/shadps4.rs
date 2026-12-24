//! Where shadPS4 keeps its files and what Hydra reads there.
//!
//! - The user folder: `<launcher dir>/user` for a portable install, else
//!   `%APPDATA%\shadPS4` / `$XDG_DATA_HOME/shadPS4`; its `config.json`
//!   (`General.install_dirs`, `sys_modules_dir`, `home_dir`), `keys.json`
//!   (the trophy key, only checked) and `log/`.
//! - The install: the Qt launcher Hydra detects and launches, with the SDL
//!   core in its `core` folder (`-e <core>`; `-d` for a launcher without
//!   one), and the version record Hydra writes at install
//!   (`shadps4-version.json`: the release's version and the launcher's
//!   size), since neither binary has a version flag.
//! - The relaunch matching: the core can restart itself, so a session
//!   follows a new core process only when it is that install's (and, on
//!   Windows, the old core's child).
//!
//! Other areas build on this module: the trophy watcher
//! (`crate::shadps4_trophies`), the firmware check (`crate::bios`), the
//! setup wizard's game folders (`read_install_dirs`), and shadPS4's cloud
//! saves (`crate::cloud_save_shadps4`: `default_user_dir`,
//! `portable_user_dir`, `resolve_against`).

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value};

use crate::known::KnownBinary;
use crate::paths;

pub const CORE_DIRECTORY: &str = "core";

/// The SDL core the launcher starts.
pub static CORE_BINARY: KnownBinary = KnownBinary {
    system: "ps4",
    binary: "shadps4",
    display_name: "shadPS4 core",
    linux_names: &["Shadps4-sdl.AppImage", "shadps4"],
    windows_names: &["shadPS4.exe"],
    macos_bundle_names: &[],
    flatpak_ids: &[],
    version_flags: &[],
    version_probe_disabled: &[],
    rom_extensions: &[],
    rom_directory_markers: &[],
};

const PORTABLE_USER_DIR: &str = "user";
const LOG_DIR: &str = "log";
const LOG_READ_LIMIT_BYTES: u64 = 64 * 1024;
const LOG_EXTENSIONS: [&str; 2] = ["log", "txt"];
const VERSION_RECORD_FILE: &str = "shadps4-version.json";

/// The guide the firmware and trophy key sections link to.
pub const QUICK_START_URL: &str =
    "https://github.com/shadps4-emu/shadPS4/wiki/I.-Quick-start-%5BUsers%5D";

/// `$XDG_DATA_HOME`, else `~/.local/share`.
fn xdg_data_home() -> PathBuf {
    if paths::test_home().is_none()
        && let Some(dir) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty())
    {
        return PathBuf::from(dir);
    }
    paths::home().join(".local").join("share")
}

/// `%APPDATA%\shadPS4`, `$XDG_DATA_HOME/shadPS4`.
pub fn default_user_dir() -> PathBuf {
    if cfg!(windows) {
        paths::app_data().join("shadPS4")
    } else {
        xdg_data_home().join("shadPS4")
    }
}

/// `<launcher dir>/user`.
pub fn portable_user_dir(executable_path: &str) -> PathBuf {
    parent_dir(executable_path).join(PORTABLE_USER_DIR)
}

/// The portable folder when it exists, else the default one.
pub fn resolve_user_dir(executable_path: Option<&str>) -> PathBuf {
    if let Some(executable) = executable_path.filter(|p| !p.is_empty()) {
        let portable = portable_user_dir(executable);
        if portable.exists() {
            return portable;
        }
    }
    default_user_dir()
}

fn parent_dir(path: &str) -> PathBuf {
    Path::new(path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// Lexically: `path` when absolute, else joined to `base`, with `.` and `..`
/// folded.
pub fn resolve_against(base: &Path, path: &str) -> PathBuf {
    let candidate = Path::new(path);
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else if base.as_os_str().is_empty() {
        std::env::current_dir().unwrap_or_default().join(candidate)
    } else {
        base.join(candidate)
    };
    let mut out = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(component);
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// `config.json`'s `General` object.
fn read_general_config(executable_path: Option<&str>) -> Option<Map<String, Value>> {
    let text = fs::read_to_string(resolve_user_dir(executable_path).join("config.json")).ok()?;
    match serde_json::from_str::<Value>(&text).ok()?.get("General")? {
        Value::Object(general) => Some(general.clone()),
        _ => None,
    }
}

/// A folder `config.json` sets (`sys_modules_dir`, `home_dir`), resolved
/// against the launcher's folder.
pub fn read_configured_directory(executable_path: Option<&str>, key: &str) -> Option<PathBuf> {
    let general = read_general_config(executable_path)?;
    let configured = general.get(key)?.as_str()?;
    if configured.trim().is_empty() {
        return None;
    }
    Some(match executable_path.filter(|p| !p.is_empty()) {
        Some(executable) => resolve_against(&parent_dir(executable), configured),
        None => PathBuf::from(configured),
    })
}

pub fn addon_install_dir(executable_path: Option<&str>) -> PathBuf {
    read_configured_directory(executable_path, "addon_install_dir")
        .unwrap_or_else(|| resolve_user_dir(executable_path).join("addcont"))
}

/// An install folder entry that isn't turned off.
fn enabled_install_dir(entry: &Value) -> Option<&str> {
    if entry.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    entry
        .get("path")
        .and_then(Value::as_str)
        .filter(|p| !p.trim().is_empty())
}

/// A path's components as compared: case-insensitive on Windows.
fn comparable_components(path: &Path) -> Vec<String> {
    path.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| {
            let text = c.as_os_str().to_string_lossy().into_owned();
            if cfg!(windows) {
                text.replace('/', "\\").to_lowercase()
            } else {
                text
            }
        })
        .collect()
}

/// `directory` is inside `other`, or the same folder listed after it.
fn is_covered_by(directory: &Path, other: &Path, other_comes_first: bool) -> bool {
    let (inner, outer) = (
        comparable_components(directory),
        comparable_components(other),
    );
    if inner == outer {
        return other_comes_first;
    }
    inner.len() > outer.len() && inner[..outer.len()] == outer[..]
}

/// The game folders shadPS4 lists (enabled ones that exist), without the
/// folders another listed folder holds; the first spelling of a folder wins.
pub fn read_install_dirs(executable_path: Option<&str>) -> Vec<String> {
    let Some(general) = read_general_config(executable_path) else {
        return Vec::new();
    };
    let Some(entries) = general.get("install_dirs").and_then(Value::as_array) else {
        return Vec::new();
    };
    let base = executable_path
        .filter(|p| !p.is_empty())
        .map(parent_dir)
        .unwrap_or_default();
    let directories: Vec<PathBuf> = entries
        .iter()
        .filter_map(enabled_install_dir)
        .map(|dir| resolve_against(&base, dir))
        .filter(|dir| dir.exists())
        .collect();
    directories
        .iter()
        .enumerate()
        .filter(|(index, directory)| {
            !directories.iter().enumerate().any(|(other_index, other)| {
                other_index != *index && is_covered_by(directory, other, other_index < *index)
            })
        })
        .map(|(_, dir)| dir.to_string_lossy().into_owned())
        .collect()
}

/// 32 hex digits (any case).
fn is_trophy_key(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether `keys.json` holds a release trophy key, and the user folder it is
/// read from. The key is never read out.
pub fn trophy_key_status(executable_path: Option<&str>) -> (bool, String) {
    let user_dir = resolve_user_dir(executable_path);
    let installed = fs::read_to_string(user_dir.join("keys.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|keys| {
            keys.pointer("/TrophyKeySet/ReleaseTrophyKey")
                .and_then(Value::as_str)
                .map(is_trophy_key)
        })
        .unwrap_or(false);
    (installed, user_dir.to_string_lossy().into_owned())
}

fn version_record_path(executable_path: &str) -> PathBuf {
    parent_dir(executable_path).join(VERSION_RECORD_FILE)
}

/// The first `<major>.<minor>[.<patch>]` in the tag (up to 9 digits each).
pub fn release_version(tag: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let digits = |from: usize| {
        let count = bytes[from.min(bytes.len())..]
            .iter()
            .take(9)
            .take_while(|b| b.is_ascii_digit())
            .count();
        (count > 0).then_some(from + count)
    };
    for start in 0..bytes.len() {
        let Some(major) = digits(start) else {
            continue;
        };
        if bytes.get(major) != Some(&b'.') {
            continue;
        }
        let Some(minor) = digits(major + 1) else {
            continue;
        };
        let end = match (bytes.get(minor), digits(minor + 1)) {
            (Some(b'.'), Some(patch)) => patch,
            _ => minor,
        };
        return Some(tag[start..end].to_string());
    }
    None
}

/// The release's version next to the launcher, with its size (a later manual
/// update makes the record stale).
pub fn write_version_record(
    executable_path: &str,
    release_tag: Option<&str>,
) -> std::io::Result<()> {
    let Some(version) = release_tag.and_then(release_version) else {
        return Ok(());
    };
    let size = fs::metadata(executable_path)?.len();
    let record = serde_json::json!({ "version": version, "executableSize": size });
    fs::write(version_record_path(executable_path), record.to_string())
}

/// The record's version, while the launcher is still the size it was
/// installed at.
pub fn installed_version(executable_path: &str) -> Option<String> {
    let text = fs::read_to_string(version_record_path(executable_path)).ok()?;
    let record: Value = serde_json::from_str(&text).ok()?;
    let version = record.get("version")?.as_str()?;
    let size = fs::metadata(executable_path).ok()?.len();
    (record.get("executableSize").and_then(Value::as_f64) == Some(size as f64))
        .then(|| version.to_string())
}

fn log_files_newest_first(log_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(log_dir) else {
        return Vec::new();
    };
    let mut files: Vec<(PathBuf, std::time::SystemTime)> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_file()))
        .filter(|entry| {
            entry.path().extension().is_some_and(|ext| {
                LOG_EXTENSIONS.contains(&ext.to_string_lossy().to_lowercase().as_str())
            })
        })
        .map(|entry| {
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (entry.path(), modified)
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.1));
    files.into_iter().map(|(path, _)| path).collect()
}

/// The first 64 KiB.
fn read_head(path: &Path) -> Option<String> {
    let mut buffer = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(LOG_READ_LIMIT_BYTES)
        .read_to_end(&mut buffer)
        .ok()?;
    Some(String::from_utf8_lossy(&buffer).into_owned())
}

/// The version after "Starting shadps4 emulator v".
fn log_version(text: &str) -> Option<String> {
    const MARKER: &str = "Starting shadps4 emulator v";
    let at = text.find(MARKER)? + MARKER.len();
    let version: String = text[at..]
        .chars()
        .take_while(|c| !c.is_whitespace())
        .collect();
    (!version.is_empty()).then_some(version)
}

/// The newest log that says which version started.
fn version_from_log(executable_path: &str) -> Option<String> {
    let log_dir = resolve_user_dir(Some(executable_path)).join(LOG_DIR);
    log_files_newest_first(&log_dir)
        .iter()
        .find_map(|file| read_head(file).and_then(|text| log_version(&text)))
}

/// The record, else the emulator's log.
pub fn version_after_session(executable_path: &str) -> Option<String> {
    installed_version(executable_path).or_else(|| version_from_log(executable_path))
}

/// The core in the launcher's `core` folder.
pub fn find_core_path(launcher_path: &str) -> Option<String> {
    crate::detect::find_managed_executable(
        &parent_dir(launcher_path).join(CORE_DIRECTORY),
        &CORE_BINARY,
    )
}

/// The core (`-e`, or the launcher's default `-d`), IPC off (`-i`, so the
/// core restarts itself when a game asks), the game folder, then the core's
/// own fullscreen option.
pub fn launch_arguments(launcher_path: &str, disc_path: &str) -> Vec<String> {
    let mut args = match find_core_path(launcher_path) {
        Some(core) => vec!["-e".to_string(), core],
        None => vec!["-d".to_string()],
    };
    args.extend(
        ["-i", "-g", disc_path, "--", "--fullscreen", "true"]
            .iter()
            .map(|s| s.to_string()),
    );
    args
}

/// The `\\?\` prefix `fs::canonicalize` adds on Windows.
fn strip_verbatim(path: String) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    path.strip_prefix(r"\\?\")
        .map(str::to_string)
        .unwrap_or(path)
}

/// The real path (links resolved), lowercased with backslashes on Windows.
pub fn executable_identity(executable_path: &str) -> String {
    let resolved = fs::canonicalize(executable_path)
        .map(|p| strip_verbatim(p.to_string_lossy().into_owned()))
        .unwrap_or_else(|_| executable_path.to_string());
    if cfg!(windows) {
        resolved.replace('/', "\\").to_lowercase()
    } else {
        resolved
    }
}

pub fn is_process_name(name: &str) -> bool {
    name.to_lowercase().contains("shadps4")
}

pub fn processes() -> Vec<hydra_launch::processes::ProcessInfo> {
    hydra_launch::processes::list()
        .into_iter()
        .filter(|p| is_process_name(&p.name))
        .collect()
}

/// The shadPS4 processes running before a launch (a fast restart is then not
/// mistaken for one of them).
pub fn process_ids() -> Vec<u32> {
    processes().into_iter().map(|p| p.pid).collect()
}

/// The process runs that install's core (its executable or, on Linux, the
/// AppImage it came from).
fn is_core_executable(
    process: &hydra_launch::processes::ProcessInfo,
    core_path: Option<&str>,
) -> bool {
    let Some(core_path) = core_path else {
        return true;
    };
    let target = executable_identity(core_path);
    [process.exe.as_deref(), process.env("APPIMAGE")]
        .into_iter()
        .flatten()
        .filter(|candidate| !candidate.is_empty())
        .any(|candidate| executable_identity(candidate) == target)
}

/// A shadPS4 process not seen before that isn't the launcher, runs the
/// install's core, and (Windows) is `parent_pid`'s child.
pub fn find_core_pid(
    processes: &[hydra_launch::processes::ProcessInfo],
    parent_pid: u32,
    known_pids: &std::collections::HashSet<u32>,
    core_path: Option<&str>,
) -> Option<u32> {
    processes
        .iter()
        .find(|candidate| {
            !known_pids.contains(&candidate.pid)
                && !candidate.name.to_lowercase().contains("qtlauncher")
                && is_core_executable(candidate, core_path)
                && (!cfg!(windows) || candidate.parent_pid == Some(parent_pid))
        })
        .map(|candidate| candidate.pid)
}

/// The folder holds an `eboot.bin` file.
pub fn is_game_folder(folder: &str) -> bool {
    Path::new(folder).join("eboot.bin").is_file()
}

/// A PS4 game boots from its folder's `eboot.bin`.
pub fn boot_path(disc_path: &str) -> PathBuf {
    Path::new(disc_path).join("eboot.bin")
}
