//! Achievement files the watcher finds next to a game, in Goldberg's
//! steam_settings folders, in emulator save folders and in the Steam client's
//! library cache, on top of the shared folders in `achievement_files`.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::achievement_files::{
    AchievementFile, AchievementSource, Folders, alternative_object_ids, emulator_save_folders,
    find_for_game,
};
use crate::file_notes;

pub const STEAM_SETTINGS_DIR_NAME: &str = "steam_settings";
pub const ACHIEVEMENTS_FILE_NAME: &str = "achievements.json";

const MAX_UPWARD_LEVELS: usize = 3;

const NESTED_EXECUTABLE_DIRS: [&str; 10] = [
    "bin", "bin32", "bin64", "binaries", "win32", "win64", "x64", "x86", "game", "runtime",
];

const GAME_ROOT_MARKER_DIRS: [&str; 4] = ["engine", "binaries", "content", "plugins"];

const GAME_ROOT_MARKER_FILES: [&str; 3] = ["steam_api.dll", "steam_api64.dll", "steam_appid.txt"];

/// Folder names never searched as a game root.
const UNSAFE_ROOTS: [&str; 12] = [
    "program files",
    "program files (x86)",
    "users",
    "windows",
    "system32",
    "appdata",
    "programdata",
    "steamapps",
    "common",
    "desktop",
    "documents",
    "downloads",
];

const WINDOWS_BINARY_DIR_NAMES: [&str; 3] = ["Win64", "Win32", "WinGDK"];
const UNITY_PLUGIN_DIR_NAMES: [&str; 2] = ["x86_64", "x86"];

/// How far the steam_settings search under a game root goes.
const MAX_DEPTH: usize = 8;
const MAX_DIRECTORIES_VISITED: usize = 2000;
const COLD_CLIENT_DIR_NAME: &str = "coldclient";
const IGNORED_DIRS: [&str; 20] = [
    ".git",
    "audio",
    "config",
    "configs",
    "content",
    "data",
    "intermediate",
    "localization",
    "logs",
    "movies",
    "music",
    "pak",
    "paks",
    "saved",
    "saves",
    "shaders",
    "sound",
    "sounds",
    "textures",
    "videos",
];

/// How long an executable's resolved locations are reused.
const LOCATIONS_INTERVAL: Duration = Duration::from_secs(5 * 60);
#[cfg(any(windows, target_os = "linux"))]
const WATCHED_LOCATIONS_INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);

struct Entry {
    name: String,
    is_dir: bool,
}

/// A folder's entries, or None when it can't be read.
fn read_dir(path: &Path) -> Option<Vec<Entry>> {
    file_notes::list(path);
    read_entries(path)
}

fn read_entries(path: &Path) -> Option<Vec<Entry>> {
    let entries = std::fs::read_dir(path).ok()?;
    Some(
        entries
            .flatten()
            .map(|e| Entry {
                name: e.file_name().to_string_lossy().into_owned(),
                is_dir: e.file_type().map(|t| t.is_dir()).unwrap_or(false),
            })
            .collect(),
    )
}

fn is_file(path: &Path) -> bool {
    file_notes::metadata(path)
        .map(|m| m.is_file())
        .unwrap_or(false)
}

fn is_dir(path: &Path) -> bool {
    file_notes::metadata(path)
        .map(|m| m.is_dir())
        .unwrap_or(false)
}

fn is_missing(path: &Path) -> bool {
    file_notes::metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

fn existing_bases(bases: &[PathBuf]) -> Vec<&Path> {
    bases
        .chunk_by(|a, b| a.parent() == b.parent())
        .filter(|siblings| siblings.len() == 1 || !siblings[0].parent().is_some_and(is_missing))
        .flatten()
        .map(PathBuf::as_path)
        .filter(|base| !is_missing(base))
        .collect()
}

fn base_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// The canonical path, without Windows' `\\?\` prefix.
pub(crate) fn real_path(path: &Path) -> Option<PathBuf> {
    file_notes::path(path);
    let canonical = std::fs::canonicalize(path).ok()?;
    #[cfg(windows)]
    {
        let text = canonical.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\")
            && !rest.starts_with("UNC\\")
        {
            return Some(PathBuf::from(rest));
        }
    }
    Some(canonical)
}

/// The absolute path, with `.` and `..` folded.
fn resolve(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// System folders, and folders right under a drive root.
pub fn is_unsafe_path(dir: &Path) -> bool {
    if UNSAFE_ROOTS.contains(&base_name(dir).as_str()) {
        return true;
    }
    // a folder right under the root, or the root itself
    match dir.parent() {
        None => true,
        Some(parent) => parent.parent().is_none(),
    }
}

fn has_game_root_marker(entries: &[Entry]) -> bool {
    entries.iter().any(|entry| {
        let name = entry.name.to_lowercase();
        if entry.is_dir {
            GAME_ROOT_MARKER_DIRS.contains(&name.as_str())
                || name.ends_with("_data")
                || name == STEAM_SETTINGS_DIR_NAME
        } else {
            GAME_ROOT_MARKER_FILES.contains(&name.as_str())
        }
    })
}

/// Up to three levels above the executable's folder, while the folder is a
/// nested binaries folder or the parent looks like a game root.
pub fn resolve_game_search_root(executable: &Path) -> PathBuf {
    let mut root = executable
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    for _ in 0..MAX_UPWARD_LEVELS {
        let Some(parent) = root.parent().map(Path::to_path_buf) else {
            break;
        };
        if parent == root || is_unsafe_path(&parent) {
            break;
        }
        let Some(entries) = read_dir(&parent) else {
            break;
        };
        let nested = NESTED_EXECUTABLE_DIRS.contains(&base_name(&root).as_str());
        if !nested && !has_game_root_marker(&entries) {
            break;
        }
        root = parent;
    }
    root
}

fn subdirectory_layouts(root: &Path, name: &str) -> Vec<PathBuf> {
    let lower = name.to_lowercase();
    let mut dirs = Vec::new();
    if NESTED_EXECUTABLE_DIRS.contains(&lower.as_str()) {
        dirs.push(root.join(name));
    }
    for arch in WINDOWS_BINARY_DIR_NAMES {
        dirs.push(root.join(name).join("Binaries").join(arch));
    }
    if lower.ends_with("_data") {
        for arch in UNITY_PLUGIN_DIR_NAMES {
            dirs.push(root.join(name).join("Plugins").join(arch));
        }
    }
    dirs
}

fn steamworks_layouts(root: &Path) -> Vec<PathBuf> {
    let steamworks = root
        .join("Engine")
        .join("Binaries")
        .join("ThirdParty")
        .join("Steamworks");
    read_dir(&steamworks)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.is_dir)
        .flat_map(|e| {
            let base = steamworks.join(&e.name);
            WINDOWS_BINARY_DIR_NAMES.map(|arch| base.join(arch))
        })
        .collect()
}

fn layout_directories(root: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = read_dir(root)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.is_dir)
        .flat_map(|e| subdirectory_layouts(root, &e.name))
        .collect();
    dirs.extend(steamworks_layouts(root));
    dirs
}

/// Where an emulator DLL may sit for this executable.
pub fn collect_emulator_directories(executable: &Path) -> Vec<PathBuf> {
    root_and_emulator_directories(executable)
        .map(|(_, directories)| directories)
        .unwrap_or_default()
}

fn root_and_emulator_directories(executable: &Path) -> Option<(PathBuf, Vec<PathBuf>)> {
    let executable_dir = executable.parent()?;
    if is_unsafe_path(executable_dir) {
        return None;
    }
    let root = resolve_game_search_root(executable);
    let mut seen = HashSet::new();
    let directories = std::iter::once(executable_dir.to_path_buf())
        .chain(std::iter::once(root.clone()))
        .chain(layout_directories(&root))
        .map(|d| resolve(&d))
        .filter(|d| seen.insert(d.clone()))
        .collect();
    Some((root, directories))
}

/// The real folder, only when it stays inside the root.
pub(crate) fn resolve_contained_directory(root: &Path, candidate: &Path) -> Option<PathBuf> {
    let resolved = real_path(candidate)?;
    (resolved.starts_with(root) && is_dir(&resolved)).then_some(resolved)
}

fn search_breadth_first(root: &Path) -> Vec<PathBuf> {
    file_notes::tree(root, STEAM_SETTINGS_DIR_NAME);
    let mut found = Vec::new();
    let mut level = vec![root.to_path_buf()];
    let mut visited = 0;
    for _ in 0..MAX_DEPTH {
        if level.is_empty() {
            break;
        }
        let mut next = Vec::new();
        for dir in &level {
            if visited >= MAX_DIRECTORIES_VISITED {
                break;
            }
            visited += 1;
            for entry in read_entries(dir).unwrap_or_default() {
                if !entry.is_dir {
                    continue;
                }
                let name = entry.name.to_lowercase();
                if name == STEAM_SETTINGS_DIR_NAME {
                    found.push(dir.join(&entry.name));
                } else if !IGNORED_DIRS.contains(&name.as_str()) {
                    next.push(dir.join(&entry.name));
                }
            }
        }
        if !found.is_empty() {
            break;
        }
        level = next;
    }
    found
}

/// Goldberg's steam_settings folders for a game, next to the emulator first,
/// else the nearest ones under the game root.
pub fn find_steam_settings_directories(executable: &Path) -> Vec<PathBuf> {
    root_and_emulator_directories(executable)
        .map(|(root, directories)| steam_settings_under(&root, &existing_bases(&directories)))
        .unwrap_or_default()
}

fn steam_settings_under(root: &Path, emulator_dirs: &[&Path]) -> Vec<PathBuf> {
    let Some(root) = real_path(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = Vec::new();
    let push = |dirs: &mut Vec<PathBuf>, dir: PathBuf| {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    };
    for emulator_dir in emulator_dirs {
        for candidate in [
            emulator_dir.join(STEAM_SETTINGS_DIR_NAME),
            emulator_dir
                .join(COLD_CLIENT_DIR_NAME)
                .join(STEAM_SETTINGS_DIR_NAME),
        ] {
            if let Some(resolved) = resolve_contained_directory(&root, &candidate) {
                push(&mut dirs, resolved);
            }
        }
    }
    if !dirs.is_empty() {
        return dirs;
    }
    for dir in search_breadth_first(&root) {
        if let Some(resolved) = resolve_contained_directory(&root, &dir) {
            push(&mut dirs, resolved);
        }
    }
    dirs
}

/// The folders searched around a game's executable.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Locations {
    pub bases: Vec<PathBuf>,
    pub steam_settings: Vec<PathBuf>,
    pub gog_ids: Vec<String>,
    pub uplay_schema_keys: Vec<String>,
}

pub fn resolve_locations(executable: &Path) -> Locations {
    let Some((root, bases)) = root_and_emulator_directories(executable) else {
        return Locations::default();
    };
    let existing = existing_bases(&bases);
    let gog_ids = gog_game_ids(&existing);
    let uplay_schema_keys = uplay_schema_keys(&existing);
    let steam_settings = steam_settings_under(&root, &existing);
    Locations {
        bases,
        steam_settings,
        gog_ids,
        uplay_schema_keys,
    }
}

fn json_keys(path: &Path) -> Option<HashSet<String>> {
    let bytes = file_notes::read(path).ok()?;
    match serde_json::from_slice::<serde_json::Value>(&bytes).ok()? {
        serde_json::Value::Object(map) => Some(map.into_iter().map(|(k, _)| k).collect()),
        _ => None,
    }
}

fn uplay_schema_keys(dirs: &[&Path]) -> Vec<String> {
    dirs.iter()
        .filter_map(|dir| json_keys(&dir.join("achievements_schema.json")))
        .find(|keys| !keys.is_empty())
        .map(|keys| keys.into_iter().collect())
        .unwrap_or_default()
}

pub fn uplay_emu_files(locations: &Locations, folders: &Folders) -> Vec<AchievementFile> {
    if locations.uplay_schema_keys.is_empty() {
        return Vec::new();
    }
    ["Goldberg UplayEmu Saves", "R1 UplayEmu Saves"]
        .into_iter()
        .map(|name| folders.app_data.join(name))
        .flat_map(|saves| {
            read_dir(&saves)
                .unwrap_or_default()
                .into_iter()
                .filter(|e| e.is_dir)
                .map(move |e| saves.join(e.name).join("achievements.json"))
        })
        .filter(|path| {
            json_keys(path)
                .is_some_and(|keys| locations.uplay_schema_keys.iter().all(|k| keys.contains(k)))
        })
        .map(|path| AchievementFile {
            source: AchievementSource::Goldberg,
            path,
        })
        .collect()
}

fn gog_game_ids(dirs: &[&Path]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let mut push = |id: String| {
        if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) && !ids.contains(&id) {
            ids.push(id);
        }
    };
    for dir in dirs {
        for entry in read_dir(dir).unwrap_or_default() {
            let lower = entry.name.to_lowercase();
            let Some(id) = lower
                .strip_prefix("goggame-")
                .and_then(|rest| rest.strip_suffix(".info"))
            else {
                continue;
            };
            if entry.is_dir {
                continue;
            }
            let info = file_notes::read(&dir.join(&entry.name))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
            for key in ["rootGameId", "gameId"] {
                if let Some(value) = info.as_ref().and_then(|i| i.get(key)) {
                    match value {
                        serde_json::Value::String(text) => push(text.trim().to_string()),
                        serde_json::Value::Number(number) => push(number.to_string()),
                        _ => {}
                    }
                }
            }
            push(id.to_string());
        }
    }
    ids
}

fn gog_files(locations: &Locations, bases: &[&Path], folders: &Folders) -> Vec<AchievementFile> {
    let mut files = Vec::new();
    let mut push = |source: AchievementSource, path: PathBuf| {
        if is_file(&path) && !files.iter().any(|f: &AchievementFile| f.path == path) {
            files.push(AchievementFile { source, path });
        }
    };
    for base in bases {
        push(
            AchievementSource::UniverseLan,
            base.join("UniverseLANData").join("Achievements.ini"),
        );
    }
    if locations.gog_ids.is_empty() {
        return files;
    }
    let galaxy_emu = folders.app_data.join("NemirtingasGalaxyEmu");
    let galaxy_profiles: Vec<PathBuf> = read_dir(&galaxy_emu)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.is_dir)
        .map(|e| galaxy_emu.join(e.name))
        .collect();
    for id in &locations.gog_ids {
        push(
            AchievementSource::UniverseLan,
            folders
                .local_app_data
                .join("UniverseLAN")
                .join(id)
                .join("UniverseLANData")
                .join("Achievements.ini"),
        );
        for profile in &galaxy_profiles {
            push(
                AchievementSource::NemirtingasGalaxy,
                profile.join(id).join("achievements.json"),
            );
        }
    }
    files
}

enum Segment {
    Name(&'static str),
    /// Every folder at this level
    AnyProfile,
}

/// The files some sources write next to the game, under each base folder.
fn relative_locations() -> [(AchievementSource, Vec<Segment>); 4] {
    use Segment::*;
    [
        (AchievementSource::UserStats, vec![Name("user_stats.ini")]),
        (
            AchievementSource::UserStats,
            vec![Name("SteamData"), Name("user_stats.ini")],
        ),
        (
            AchievementSource::IniStateAndTime,
            vec![
                Name("3DMGAME"),
                AnyProfile,
                Name("stats"),
                Name("achievements.ini"),
            ],
        ),
        (
            AchievementSource::IniHaveAchieved,
            vec![
                Name("Profile"),
                AnyProfile,
                Name("Stats"),
                Name("Achievements.Bin"),
            ],
        ),
    ]
}

fn candidate_paths(base: &Path, segments: &[Segment]) -> Vec<PathBuf> {
    let Some(index) = segments
        .iter()
        .position(|s| matches!(s, Segment::AnyProfile))
    else {
        return vec![segments.iter().fold(base.to_path_buf(), |p, s| match s {
            Segment::Name(n) => p.join(n),
            Segment::AnyProfile => p,
        })];
    };
    let profiles = segments[..index]
        .iter()
        .fold(base.to_path_buf(), |p, s| match s {
            Segment::Name(n) => p.join(n),
            Segment::AnyProfile => p,
        });
    read_dir(&profiles)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.is_dir)
        .map(|e| {
            segments[index + 1..]
                .iter()
                .fold(profiles.join(&e.name), |p, s| match s {
                    Segment::Name(n) => p.join(n),
                    Segment::AnyProfile => p,
                })
        })
        .collect()
}

/// The achievement files in a game's locations.
fn files_in_locations(locations: &Locations, bases: &[&Path]) -> Vec<AchievementFile> {
    let mut files = Vec::new();
    for base in bases {
        for (source, segments) in relative_locations() {
            for path in candidate_paths(base, &segments) {
                if is_file(&path) {
                    files.push(AchievementFile { source, path });
                }
            }
        }
    }
    for dir in &locations.steam_settings {
        for entry in read_dir(dir).unwrap_or_default() {
            if !entry.is_dir
                || entry.name.is_empty()
                || !entry.name.bytes().all(|b| b.is_ascii_digit())
            {
                continue;
            }
            let path = dir.join(&entry.name).join(ACHIEVEMENTS_FILE_NAME);
            if is_file(&path) {
                files.push(AchievementFile {
                    source: AchievementSource::Goldberg,
                    path,
                });
            }
        }
    }
    files
}

/// Each executable's locations, resolved again after at most
/// `LOCATIONS_INTERVAL`. A stale entry is recomputed on the caller's (watcher)
/// thread.
#[derive(Default)]
pub struct LocationsCache {
    entries: HashMap<PathBuf, CachedLocations>,
    #[cfg(any(windows, target_os = "linux"))]
    recorded: Vec<(PathBuf, Vec<file_notes::Note>)>,
}

struct CachedLocations {
    at: Instant,
    lifetime: Duration,
    locations: Arc<Locations>,
}

fn locations_lifetime(executable: &Path, interval: Duration) -> Duration {
    let mut hasher = DefaultHasher::new();
    executable.hash(&mut hasher);
    let spread = interval.as_secs() / 2;
    interval - Duration::from_secs(hasher.finish() % (spread + 1))
}

impl LocationsCache {
    pub fn get(&mut self, executable: &Path) -> Arc<Locations> {
        if let Some(entry) = self.entries.get(executable)
            && entry.at.elapsed() < entry.lifetime
        {
            return entry.locations.clone();
        }
        #[cfg(any(windows, target_os = "linux"))]
        let locations = if file_notes::is_recording() {
            let (locations, notes) = file_notes::record(|| resolve_locations(executable));
            self.recorded.push((executable.to_path_buf(), notes));
            locations
        } else {
            resolve_locations(executable)
        };
        #[cfg(not(any(windows, target_os = "linux")))]
        let locations = resolve_locations(executable);
        let locations = Arc::new(locations);
        self.entries.insert(
            executable.to_path_buf(),
            CachedLocations {
                at: Instant::now(),
                lifetime: locations_lifetime(executable, LOCATIONS_INTERVAL),
                locations: locations.clone(),
            },
        );
        locations
    }

    pub fn forget(&mut self, executable: &Path) {
        self.entries.remove(executable);
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub fn forget_all(&mut self) {
        self.entries.clear();
        self.recorded.clear();
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub fn stop_watching(&mut self) {
        for (executable, entry) in &mut self.entries {
            entry.at = Instant::now();
            entry.lifetime = locations_lifetime(executable, LOCATIONS_INTERVAL);
        }
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub fn expired(&self) -> HashSet<&Path> {
        self.entries
            .iter()
            .filter(|(_, entry)| entry.at.elapsed() >= entry.lifetime)
            .map(|(executable, _)| executable.as_path())
            .collect()
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub fn take_recorded(&mut self) -> Vec<(PathBuf, Vec<file_notes::Note>)> {
        std::mem::take(&mut self.recorded)
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub fn keep_watched(&mut self, executable: &Path) {
        if let Some(entry) = self.entries.get_mut(executable) {
            entry.lifetime = locations_lifetime(executable, WATCHED_LOCATIONS_INTERVAL);
        }
    }
}

/// `achievements.json` in the folder and in each subfolder.
fn scan_object_id_folder(path: &Path) -> Vec<PathBuf> {
    let Some(entries) = read_dir(path) else {
        return Vec::new();
    };
    let find = |entries: &[Entry], dir: &Path| {
        entries
            .iter()
            .find(|e| !e.is_dir && e.name.to_lowercase() == ACHIEVEMENTS_FILE_NAME)
            .map(|e| dir.join(&e.name))
    };
    let mut files: Vec<PathBuf> = find(&entries, path).into_iter().collect();
    for entry in entries.iter().filter(|e| e.is_dir) {
        let sub = path.join(&entry.name);
        if let Some(sub_entries) = read_dir(&sub)
            && let Some(file) = find(&sub_entries, &sub)
        {
            files.push(file);
        }
    }
    files
}

/// Goldberg/GSE save folders scanned one level deep.
pub fn find_nested(folders: &Folders) -> HashMap<String, Vec<AchievementFile>> {
    let mut found: HashMap<String, Vec<AchievementFile>> = HashMap::new();
    for save_folder in emulator_save_folders(folders) {
        for entry in read_dir(&save_folder).unwrap_or_default() {
            if !entry.is_dir {
                continue;
            }
            let files = scan_object_id_folder(&save_folder.join(&entry.name));
            if !files.is_empty() {
                found
                    .entry(entry.name.clone())
                    .or_default()
                    .extend(files.into_iter().map(|path| AchievementFile {
                        source: AchievementSource::Goldberg,
                        path,
                    }));
            }
        }
    }
    found
}

#[cfg(any(windows, target_os = "linux"))]
pub fn nested_for_id(object_id: &str, folders: &Folders) -> Vec<AchievementFile> {
    emulator_save_folders(folders)
        .into_iter()
        .map(|save_folder| save_folder.join(object_id))
        .filter(|path| is_real_dir(path))
        .flat_map(|path| scan_object_id_folder(&path))
        .map(|path| AchievementFile {
            source: AchievementSource::Goldberg,
            path,
        })
        .collect()
}

#[cfg(any(windows, target_os = "linux"))]
fn is_real_dir(path: &Path) -> bool {
    file_notes::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

fn lowercase_names(dir: &Path) -> Option<HashSet<String>> {
    match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .map(|entry| Some(entry.ok()?.file_name().to_string_lossy().to_lowercase()))
            .collect(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(HashSet::new()),
        Err(_) => None,
    }
}

pub struct SteamListing {
    stats: Option<HashSet<String>>,
    library_caches: HashMap<String, Option<HashSet<String>>>,
}

impl SteamListing {
    fn has_stats(&self, name: &str) -> bool {
        self.stats
            .as_ref()
            .is_none_or(|names| names.contains(&name.to_lowercase()))
    }

    fn has_library_cache(&self, user_id: &str, name: &str) -> bool {
        self.library_caches
            .get(user_id)
            .and_then(Option::as_ref)
            .is_none_or(|names| names.contains(&name.to_lowercase()))
    }
}

/// The Steam client's install and its user folders.
#[derive(Clone, Debug, Default)]
pub struct SteamInstall {
    pub path: Option<PathBuf>,
    pub user_ids: Vec<String>,
}

impl SteamInstall {
    pub fn at(path: Option<PathBuf>) -> Self {
        let user_ids = path
            .as_ref()
            .and_then(|p| read_dir(&p.join("userdata")))
            .unwrap_or_default()
            .into_iter()
            .filter(|e| e.is_dir)
            // numeric folder names only
            .filter_map(|e| e.name.trim().parse::<u64>().ok().map(|n| n.to_string()))
            .collect();
        Self { path, user_ids }
    }

    fn stats_dir(path: &Path) -> PathBuf {
        path.join("appcache").join("stats")
    }

    fn library_cache_dir(path: &Path, user_id: &str) -> PathBuf {
        path.join("userdata")
            .join(user_id)
            .join("config")
            .join("librarycache")
    }

    pub fn listing(&self) -> Option<SteamListing> {
        let path = self.path.as_ref()?;
        Some(SteamListing {
            stats: lowercase_names(&Self::stats_dir(path)),
            library_caches: self
                .user_ids
                .iter()
                .map(|id| {
                    let names = lowercase_names(&Self::library_cache_dir(path, id));
                    (id.clone(), names)
                })
                .collect(),
        })
    }

    pub fn stats_files(
        &self,
        object_id: &str,
        listing: Option<&SteamListing>,
    ) -> Vec<AchievementFile> {
        let Some(path) = &self.path else {
            return Vec::new();
        };
        self.user_ids
            .iter()
            .map(|id| format!("UserGameStats_{id}_{object_id}.bin"))
            .inspect(|name| file_notes::path(&Self::stats_dir(path).join(name)))
            .filter(|name| listing.is_none_or(|listing| listing.has_stats(name)))
            .map(|name| Self::stats_dir(path).join(name))
            .filter(|p| is_file(p))
            .map(|path| AchievementFile {
                source: AchievementSource::SteamStats,
                path,
            })
            .collect()
    }

    /// The client's library cache: userdata/<id>/config/librarycache/<appid>.json
    pub fn library_cache_files(
        &self,
        object_id: &str,
        listing: Option<&SteamListing>,
    ) -> Vec<AchievementFile> {
        let Some(path) = &self.path else {
            return Vec::new();
        };
        let name = format!("{object_id}.json");
        self.user_ids
            .iter()
            .inspect(|id| file_notes::path(&Self::library_cache_dir(path, id).join(&name)))
            .filter(|id| listing.is_none_or(|listing| listing.has_library_cache(id, &name)))
            .map(|id| Self::library_cache_dir(path, id).join(&name))
            .filter(|p| p.exists())
            .map(|path| AchievementFile {
                source: AchievementSource::Steam,
                path,
            })
            .collect()
    }
}

/// Where a game's files are looked for.
pub struct GameFilesQuery<'a> {
    pub shop: &'a str,
    pub object_id: &'a str,
    /// The game's executable, when known.
    pub executable: Option<&'a Path>,
    /// The shared folders for this game (Windows, or its Wine prefix).
    pub folders: &'a Folders,
    /// The Steam client, when Steam achievements are enabled.
    pub steam: Option<&'a SteamInstall>,
    pub steam_listing: Option<&'a SteamListing>,
    pub steam_install: Option<&'a SteamInstall>,
    /// Every game's files in the shared folders, computed once per tick on
    /// Windows.
    pub static_files: Option<&'a HashMap<String, Vec<AchievementFile>>>,
    /// Every game's files in the emulator save folders, computed once per
    /// tick on Windows.
    pub nested_files: Option<&'a HashMap<String, Vec<AchievementFile>>>,
    pub all_profiles: bool,
}

/// A game's achievement files from every source (Steam games only),
/// deduplicated by type and path.
pub fn collect_game_files(
    query: &GameFilesQuery,
    cache: &mut LocationsCache,
) -> Vec<AchievementFile> {
    if query.shop == "epic" {
        return crate::achievement_epic::files(
            query.object_id,
            query.executable,
            query.folders,
            query.all_profiles,
        );
    }
    if query.shop != "steam" {
        return Vec::new();
    }
    let ids = alternative_object_ids(query.object_id);
    let mut files: Vec<AchievementFile> = match query.static_files {
        Some(map) => ids
            .iter()
            .flat_map(|id| map.get(id).cloned().unwrap_or_default())
            .collect(),
        None => find_for_game(query.object_id, query.folders),
    };
    let computed;
    let nested = match query.nested_files {
        Some(map) => map,
        None => {
            computed = find_nested(query.folders);
            &computed
        }
    };
    for id in &ids {
        files.extend(nested.get(id).cloned().unwrap_or_default());
    }
    if let Some(executable) = query.executable {
        let locations = cache.get(executable);
        let bases = existing_bases(&locations.bases);
        files.extend(files_in_locations(&locations, &bases));
        files.extend(gog_files(&locations, &bases, query.folders));
        files.extend(uplay_emu_files(&locations, query.folders));
        if query.object_id == crate::achievement_games::FF7_APP_ID {
            files.extend(crate::achievement_games::ff7_files(&locations));
        }
    }
    files.extend(crate::achievement_games::files(
        query.object_id,
        query.folders,
        query.steam_install,
        query.executable,
        query.all_profiles,
    ));
    if let Some(steam) = query.steam {
        files.extend(steam.library_cache_files(query.object_id, query.steam_listing));
        files.extend(steam.stats_files(query.object_id, query.steam_listing));
    }
    // one entry per type:path, in first-seen order
    let mut seen = HashSet::new();
    files.retain(|f| seen.insert((f.source, f.path.clone())));
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hydra-game-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: PathBuf) -> PathBuf {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "x").unwrap();
        path
    }

    #[test]
    fn a_steam_listing_finds_the_same_files_as_probing() {
        let root = folder("steam");
        let userdata = root.join("userdata");
        std::fs::create_dir_all(userdata.join("11")).unwrap();
        let cache = write(
            userdata
                .join("22")
                .join("config")
                .join("librarycache")
                .join("400.json"),
        );
        let stats = write(
            root.join("appcache")
                .join("stats")
                .join("UserGameStats_11_400.bin"),
        );
        let steam = SteamInstall::at(Some(root.clone()));
        let listing = steam.listing().unwrap();
        for (object_id, expected) in [("400", true), ("620", false)] {
            let listed = steam.library_cache_files(object_id, Some(&listing));
            assert_eq!(listed, steam.library_cache_files(object_id, None));
            assert_eq!(listed.iter().any(|f| f.path == cache), expected);
            let listed = steam.stats_files(object_id, Some(&listing));
            assert_eq!(listed, steam.stats_files(object_id, None));
            assert_eq!(listed.iter().any(|f| f.path == stats), expected);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_missing_bases_are_skipped() {
        let root = folder("bases");
        let binaries = root.join("Game").join("Binaries");
        std::fs::create_dir_all(binaries.join("Win64")).unwrap();
        let bases = [
            root.clone(),
            root.join("Audio").join("Binaries").join("Win64"),
            root.join("Audio").join("Binaries").join("Win32"),
            binaries.join("Win64"),
            binaries.join("Win32"),
        ];
        assert_eq!(
            existing_bases(&bases),
            [root.as_path(), &binaries.join("Win64")]
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn locations_never_outlive_the_interval() {
        for game in 0..100 {
            let lifetime =
                locations_lifetime(Path::new(&format!("game{game}.exe")), LOCATIONS_INTERVAL);
            assert!(lifetime <= LOCATIONS_INTERVAL && lifetime >= LOCATIONS_INTERVAL / 2);
        }
    }
}
