//! Game installers inside finished downloads: finding a download's
//! installer, the folders installers put games in (and which of them changed
//! since an installer started), and binding the executable an installer put
//! there.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use hydra_core::api::HydraApi;
use hydra_core::executables::{self, Scope};
use hydra_db::{Db, keys};
use serde_json::Value;

use crate::layout::{self, Download};

const MAX_INSTALLER_DEPTH: usize = 2;
const INSTALLED_EXECUTABLE_MAX_DEPTH: usize = 4;
const MODIFICATION_TIME_TOLERANCE_MS: i64 = 2000;
const MAX_CHANGED_FOLDERS: usize = 10;

fn text<'a>(download: &'a Download, key: &str) -> Option<&'a str> {
    download
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// `<downloadPath>/<folderName>`.
pub fn download_folder_path(download: &Download) -> Option<PathBuf> {
    let folder = text(download, "folderName")?;
    Some(Path::new(text(download, "downloadPath").unwrap_or_default()).join(folder))
}

/// `^setup\.exe$` first, then `^(setup|install).*\.exe$`.
fn installer_priority(file_name: &str) -> Option<usize> {
    let name = file_name.to_lowercase();
    if name == "setup.exe" {
        return Some(0);
    }
    ((name.starts_with("setup") || name.starts_with("install")) && name.ends_with(".exe"))
        .then_some(1)
}

/// A dlc/patch/update/addon/soundtrack/ost word between `_`, `-`, `.`, ` `
/// or the ends of the name.
fn is_secondary_installer(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let separator = |c: Option<char>| c.is_none_or(|c| matches!(c, '_' | '-' | '.' | ' '));
    ["dlc", "patch", "update", "addon", "soundtrack", "ost"]
        .iter()
        .any(|word| {
            name.match_indices(word).any(|(index, _)| {
                separator(name[..index].chars().next_back())
                    && separator(name[index + word.len()..].chars().next())
            })
        })
}

struct Candidate {
    path: PathBuf,
    depth: usize,
    priority: usize,
}

fn collect_candidates(root: &Path, directory: &Path, depth: usize, out: &mut Vec<Candidate>) {
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) => {
            log::error!(
                "[findGameInstaller] Error reading folder {}: {error}",
                directory.display()
            );
            return;
        }
    };
    let mut subdirectories = Vec::new();
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() {
            if depth < MAX_INSTALLER_DEPTH && !executables::is_redistributable_directory(&name) {
                subdirectories.push(path);
            }
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        let Some(priority) = installer_priority(&name) else {
            continue;
        };
        let relative = path
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        if executables::is_third_party_installer_path(&relative) {
            continue;
        }
        out.push(Candidate {
            path,
            depth,
            priority,
        });
    }
    for subdirectory in subdirectories {
        collect_candidates(root, &subdirectory, depth + 1, out);
    }
}

fn base_name_length(path: &Path) -> usize {
    path.file_name()
        .map_or(0, |n| n.to_string_lossy().encode_utf16().count())
}

fn compare(a: &Candidate, b: &Candidate) -> Ordering {
    a.depth
        .cmp(&b.depth)
        .then(a.priority.cmp(&b.priority))
        .then(is_secondary_installer(&a.path).cmp(&is_secondary_installer(&b.path)))
        .then(base_name_length(&a.path).cmp(&base_name_length(&b.path)))
}

/// The best setup/install executable within two levels, or None when two
/// candidates tie.
pub fn find_game_installer(folder: &Path) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    collect_candidates(folder, folder, 0, &mut candidates);
    candidates.sort_by(compare);
    let mut sorted = candidates.into_iter();
    let best = sorted.next()?;
    if sorted
        .next()
        .is_some_and(|runner_up| compare(&best, &runner_up) == Ordering::Equal)
    {
        return None;
    }
    Some(best.path)
}

/// The download's installer.
pub fn find_download_installer(download: Option<&Download>) -> Option<PathBuf> {
    let folder = download_folder_path(download?)?;
    if !folder.is_dir() {
        return None;
    }
    find_game_installer(&folder)
}

pub fn has_game_installer(db: &Db, shop: &str, object_id: &str) -> bool {
    if shop == "launchbox" {
        return false;
    }
    find_download_installer(layout::get(db, &keys::game(shop, object_id)).as_ref()).is_some()
}

// ---- installer target directories ---------------------------------------

const WINDOWS_GAME_DIRECTORIES: &[&str] = &[r"C:\Games", r"D:\Games"];
const WINDOWS_DRIVE_GAME_FOLDERS: &[&str] = &["Games", "GOG Games"];
const WINE_DRIVE_C_GAME_FOLDERS: &[&str] = &[
    "",
    "Games",
    "GOG Games",
    "Program Files",
    "Program Files (x86)",
];

const SKIPPED_FOLDERS: &[&str] = &[
    "steam",
    "steamlibrary",
    "steamapps",
    "epic games",
    "gog galaxy",
    "ubisoft",
    "ubisoft game launcher",
    "ea games",
    "ea app",
    "electronic arts",
    "origin",
    "origin games",
    "battle.net",
    "riot games",
    "rockstar games",
    "xboxgames",
    "windowsapps",
    "hydra",
    "common files",
    "internet explorer",
    "windows media player",
    "windows nt",
    "windowspowershell",
    "microsoft.net",
    "msbuild",
    "reference assemblies",
];

const ROOT_SKIPPED_FOLDERS: &[&str] = &[
    "games",
    "gog games",
    "program files",
    "program files (x86)",
    "programdata",
    "users",
    "windows",
    "windows.old",
    "openxr",
    "vrclient",
    "proton_shortcuts",
    "$recycle.bin",
    "$sysreset",
    "system volume information",
    "recovery",
    "perflogs",
    "msocache",
    "config.msi",
    "intel",
    "amd",
    "nvidia",
    "onedrivetemp",
    "$windows.~bt",
    "$windows.~ws",
    "$winreagent",
];

fn unique(values: impl IntoIterator<Item = Option<String>>) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .into_iter()
        .flatten()
        .filter(|v| !v.is_empty() && seen.insert(v.clone()))
        .collect()
}

/// A Windows path's root without its trailing backslash ("E:" for "E:\Games").
fn windows_drive(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    (bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic())
        .then(|| path[..2].to_string())
}

fn windows_target_directories(
    download_path: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<String> {
    let drives: Vec<String> = unique([
        Some("C:".to_string()),
        Some("D:".to_string()),
        env("SystemDrive"),
        windows_drive(download_path),
    ])
    .into_iter()
    .map(|d| d.to_uppercase())
    .collect();
    let drives = unique(drives.into_iter().map(Some));
    unique(
        WINDOWS_GAME_DIRECTORIES
            .iter()
            .map(|d| Some(d.to_string()))
            .chain(drives.iter().map(|d| Some(format!("{d}\\"))))
            .chain(drives.iter().flat_map(|d| {
                WINDOWS_DRIVE_GAME_FOLDERS
                    .iter()
                    .map(move |f| Some(format!("{d}\\{f}")))
            }))
            .chain([env("ProgramFiles"), env("ProgramFiles(x86)")]),
    )
}

fn wine_target_directories(
    wine_prefix: Option<&Path>,
    home: &Path,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<String> {
    let prefixes = unique([
        wine_prefix.map(|p| p.to_string_lossy().into_owned()),
        Some(
            env("WINEPREFIX").unwrap_or_else(|| home.join(".wine").to_string_lossy().into_owned()),
        ),
    ]);
    prefixes
        .iter()
        .flat_map(|prefix| wine_game_directories(Path::new(prefix)))
        .collect()
}

/// The folders of a prefix that installers use.
fn wine_game_directories(prefix: &Path) -> Vec<String> {
    let drive_c = prefix.join("drive_c");
    WINE_DRIVE_C_GAME_FOLDERS
        .iter()
        .map(|folder| {
            let path = if folder.is_empty() {
                drive_c.clone()
            } else {
                drive_c.join(folder)
            };
            path.to_string_lossy().into_owned()
        })
        .collect()
}

/// Where installers usually put games.
pub fn installer_target_directories(
    download_path: &str,
    wine_prefix: Option<&Path>,
) -> Vec<PathBuf> {
    let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let directories = if cfg!(windows) {
        windows_target_directories(download_path, &env)
    } else if cfg!(target_os = "linux") {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        wine_target_directories(wine_prefix, &home, &env)
    } else {
        // macOS: the game's own prefix, never another Wine's
        wine_prefix.map(wine_game_directories).unwrap_or_default()
    };
    directories.into_iter().map(PathBuf::from).collect()
}

/// `drive_c` or a drive root.
fn is_root_directory(directory: &Path) -> bool {
    directory
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("drive_c"))
        || directory.parent().is_none()
}

fn is_skipped_folder(directory: &Path, name: &str) -> bool {
    let name = name.to_lowercase();
    SKIPPED_FOLDERS.contains(&name.as_str())
        || (is_root_directory(directory) && ROOT_SKIPPED_FOLDERS.contains(&name.as_str()))
}

fn millis(time: std::io::Result<SystemTime>) -> i64 {
    time.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64)
}

fn same_folder(first: &Path, second: &Path) -> bool {
    let resolve = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let (a, b) = (resolve(first), resolve(second));
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// The subfolders of `directories` created or modified since `since_ms` (2 s
/// tolerance), newest first, at most 10.
pub fn folders_changed_since(
    directories: &[PathBuf],
    since_ms: i64,
    excluded: &[PathBuf],
) -> Vec<PathBuf> {
    let threshold = since_ms - MODIFICATION_TIME_TOLERANCE_MS;
    let mut changed: Vec<(PathBuf, i64)> = Vec::new();
    for directory in directories {
        let Ok(entries) = std::fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // a folder itself (not a link to one); its times follow links
            if !entry.file_type().is_ok_and(|k| k.is_dir()) || is_skipped_folder(directory, &name) {
                continue;
            }
            let path = entry.path();
            let changed_at = std::fs::metadata(&path)
                .map(|m| millis(m.created()).max(millis(m.modified())))
                .unwrap_or(0);
            if changed_at >= threshold {
                changed.push((path, changed_at));
            }
        }
    }
    changed.retain(|(path, _)| !excluded.iter().any(|e| same_folder(e, path)));
    changed.sort_by(|a, b| b.1.cmp(&a.1));
    let mut seen = HashSet::new();
    changed
        .into_iter()
        .map(|(path, _)| path)
        .filter(|path| seen.insert(path.clone()))
        .take(MAX_CHANGED_FOLDERS)
        .collect()
}

/// The executable in the download folder, else one an installer put in a
/// folder that changed since it started (only when exactly one installed
/// copy matches). True when the game has an executable afterwards.
pub fn search_and_bind_installed_executable(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    installer_started_at: i64,
    wine_prefix: Option<&Path>,
) -> bool {
    if executables::search_and_bind(db, api, shop, object_id).is_some() {
        return true;
    }
    let key = keys::game(shop, object_id);
    let Some(download) = layout::get(db, &key) else {
        return false;
    };
    let Some(known) = executables::for_game(shop, object_id) else {
        return false;
    };
    let game = db.get_in::<Value>(keys::GAMES, &key).unwrap_or_default();
    let title = game
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let download_path = text(&download, "downloadPath").unwrap_or_default();
    let folders = folders_changed_since(
        &installer_target_directories(download_path, wine_prefix),
        installer_started_at,
        &[PathBuf::from(download_path)],
    );
    let mut matches: Vec<String> = Vec::new();
    for folder in folders {
        if let Some(found) = executables::find_in_unknown_folder(
            &folder,
            &known,
            title,
            Scope::Installation,
            Some(INSTALLED_EXECUTABLE_MAX_DEPTH),
        ) {
            let found = found.to_string_lossy().into_owned();
            if !matches.contains(&found) {
                matches.push(found);
            }
        }
    }
    match matches.as_slice() {
        [found] => executables::bind(db, &key, found).is_some(),
        [] => false,
        _ => {
            log::warn!(
                "[GameFilesManager] Not binding {object_id}, several installed copies match: {}",
                matches.join(", ")
            );
            false
        }
    }
}

/// Linux truncates a process name to 15 characters.
const LINUX_PROCESS_NAME_LIMIT: usize = 15;

/// The last component of a Windows path.
fn win32_basename(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Whether a running process (its executable, name and, for a Wine process,
/// the Windows executable it runs) is the installer at `installer_path`.
pub fn is_installer_process(
    exe: Option<&str>,
    name: &str,
    pe_executable_path: Option<&str>,
    installer_path: &str,
) -> bool {
    let is_same_path = |first: &str, second: &str| {
        if cfg!(windows) {
            first.to_lowercase() == second.to_lowercase()
        } else {
            first == second
        }
    };
    let installer_name = win32_basename(installer_path).to_lowercase();
    if exe.is_some_and(|exe| is_same_path(exe, installer_path)) {
        return true;
    }
    if let Some(pe) = pe_executable_path.filter(|p| !p.is_empty()) {
        // `z:\` is the Unix root
        let unix_path = pe
            .get(..3)
            .is_some_and(|drive| drive.eq_ignore_ascii_case("z:\\"))
            .then(|| pe[2..].replace('\\', "/"));
        return match unix_path {
            Some(unix_path) => unix_path == installer_path,
            None => win32_basename(pe).to_lowercase() == installer_name,
        };
    }
    let runs_through_wine = !exe.is_some_and(|exe| exe.to_lowercase().ends_with(".exe"));
    let process_name = name.to_lowercase();
    let name_matches = process_name == installer_name
        || (process_name.chars().count() >= LINUX_PROCESS_NAME_LIMIT
            && installer_name.starts_with(&process_name));
    runs_through_wine && name_matches
}
