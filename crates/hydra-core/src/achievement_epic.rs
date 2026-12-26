use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;

use crate::achievement_files::{AchievementFile, AchievementSource, Folders};
use crate::achievement_formats::read_stable;
use crate::achievement_store::StoredUnlock;
use crate::file_notes;

pub const ALAN_WAKE_2_NAMESPACE: &str = "c4763f236d08423eb47b4c3008779c84";
const ALAN_WAKE_2_CONTAINER_NAME: &str = "achievements";
const ALAN_WAKE_2_ID_PREFIX: &str = "ACH_";
const MAX_CONFIG_BYTES: u64 = 64 * 1024;
const RUNE_CONFIG_NAME: &str = "epic_emu.ini";
const MAX_SAVEPATH_LENGTH: usize = 4096;
const MAX_ACHIEVEMENT_FILE_BYTES: u64 = 2 * 1024 * 1024;
const UNRESOLVED_RETRY_INTERVAL: Duration = Duration::from_secs(60);

pub fn namespace(object_id: &str) -> Option<String> {
    let (namespace, item) = object_id.split_once(':')?;
    let valid = namespace.len() == 32
        && namespace.bytes().all(|b| b.is_ascii_hexdigit())
        && !item.is_empty()
        && item.bytes().all(|b| b.is_ascii_alphanumeric());
    valid.then(|| namespace.to_ascii_lowercase())
}

fn is_real_dir(path: &Path) -> bool {
    file_notes::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

fn file_candidate(path: &Path, max_bytes: u64) -> Option<(PathBuf, SystemTime)> {
    let meta = file_notes::symlink_metadata(path).ok()?;
    (meta.is_file() && meta.len() <= max_bytes).then(|| {
        (
            path.to_path_buf(),
            meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        )
    })
}

fn profiles(root: &Path) -> Vec<PathBuf> {
    if !is_real_dir(root) {
        return Vec::new();
    }
    file_notes::read_dir(root)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default()
}

fn nemirtingas_candidates(root: &Path, namespace: &str) -> Vec<(PathBuf, SystemTime)> {
    profiles(&root.join("NemirtingasEpicEmu"))
        .into_iter()
        .map(|profile| profile.join(namespace))
        .filter(|dir| is_real_dir(dir))
        .filter_map(|dir| {
            file_candidate(&dir.join("achievements.json"), MAX_ACHIEVEMENT_FILE_BYTES)
        })
        .collect()
}

fn is_alan_wake_2_container(dir: &Path) -> bool {
    let display_name = dir.join("--containerDisplayName.chunk");
    file_candidate(&display_name, ALAN_WAKE_2_CONTAINER_NAME.len() as u64).is_some()
        && std::fs::read(&display_name).is_ok_and(|b| b == ALAN_WAKE_2_CONTAINER_NAME.as_bytes())
}

fn alan_wake_2_candidates(root: &Path) -> Vec<(PathBuf, SystemTime)> {
    profiles(&root.join("Remedy").join("AlanWake2"))
        .into_iter()
        .map(|profile| profile.join("achievements"))
        .filter(|dir| is_real_dir(dir) && is_alan_wake_2_container(dir))
        .filter_map(|dir| file_candidate(&dir.join("data.chunk"), MAX_ACHIEVEMENT_FILE_BYTES))
        .collect()
}

fn select_profiles(candidates: Vec<(PathBuf, SystemTime)>, all: bool) -> Vec<PathBuf> {
    if all || candidates.len() <= 1 {
        return candidates.into_iter().map(|(path, _)| path).collect();
    }
    candidates
        .into_iter()
        .max_by_key(|(_, modified)| *modified)
        .map(|(path, _)| path)
        .into_iter()
        .collect()
}

enum SaveRoot {
    AppData,
    Custom(PathBuf),
    Skip,
}

fn read_savepath(config_path: &Path) -> Result<Option<String>, ()> {
    let bytes = read_stable(config_path, MAX_CONFIG_BYTES).ok_or(())?;
    let text = std::str::from_utf8(&bytes).map_err(|_| ())?;
    let config: Value = serde_json::from_str(text).map_err(|_| ())?;
    let config = config.as_object().ok_or(())?;
    match config.get("SavePath").or_else(|| config.get("savepath")) {
        None => Ok(None),
        Some(Value::String(path)) if path.eq_ignore_ascii_case("appdata") => Ok(None),
        Some(Value::String(path)) if path.len() <= MAX_SAVEPATH_LENGTH => Ok(Some(path.clone())),
        Some(_) => Err(()),
    }
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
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

fn resolve_savepath(game_dir: &Path, savepath: &str) -> Option<PathBuf> {
    let normalized = savepath.replace('\\', "/");
    let bytes = normalized.as_bytes();
    let absolute = normalized.starts_with('/')
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':');
    if absolute {
        return None;
    }
    let escapes = normalized
        .split('/')
        .try_fold(0i32, |depth, part| match part {
            "" | "." => Some(depth),
            ".." if depth == 0 => None,
            ".." => Some(depth - 1),
            _ => Some(depth + 1),
        })
        .is_none();
    if escapes {
        return None;
    }
    let save_root = normalize(&game_dir.join(normalized));
    file_notes::path(game_dir);
    file_notes::path(&save_root);
    if let (Ok(game), Ok(save)) = (
        std::fs::canonicalize(game_dir),
        std::fs::canonicalize(&save_root),
    ) && !save.starts_with(&game)
    {
        return None;
    }
    Some(save_root)
}

fn nemirtingas_save_root(executable: Option<&Path>) -> SaveRoot {
    let Some(game_dir) = executable
        .filter(|e| e.is_absolute())
        .and_then(Path::parent)
    else {
        return SaveRoot::AppData;
    };
    for location in [
        game_dir.join("NemirtingasEpicEmu.json"),
        game_dir
            .join("nepice_settings")
            .join("NemirtingasEpicEmu.json"),
    ] {
        let Ok(meta) = file_notes::symlink_metadata(&location) else {
            continue;
        };
        if !meta.is_file() || meta.len() > MAX_CONFIG_BYTES {
            log::warn!(target: "achievements", "Invalid Nemirtingas configuration; skipping emulator state");
            return SaveRoot::Skip;
        }
        return match read_savepath(&location) {
            Err(()) => {
                log::warn!(target: "achievements", "Unreadable Nemirtingas configuration; skipping emulator state");
                SaveRoot::Skip
            }
            Ok(None) => SaveRoot::AppData,
            Ok(Some(savepath)) => match resolve_savepath(game_dir, &savepath) {
                Some(root) => SaveRoot::Custom(root),
                None => {
                    log::warn!(target: "achievements", "Nemirtingas savepath leaves the game directory; skipping emulator state");
                    SaveRoot::Skip
                }
            },
        };
    }
    SaveRoot::AppData
}

fn rune_app_name(executable: Option<&Path>) -> Option<String> {
    let game_dir = executable.filter(|e| e.is_absolute())?.parent()?;
    [Some(game_dir), game_dir.parent()]
        .into_iter()
        .flatten()
        .map(|dir| dir.join(RUNE_CONFIG_NAME))
        .find_map(|path| {
            let meta = file_notes::symlink_metadata(&path).ok()?;
            if !meta.is_file() || meta.len() > MAX_CONFIG_BYTES {
                return None;
            }
            let text = crate::achievement_formats::decode_text(&std::fs::read(&path).ok()?);
            text.lines()
                .map(str::trim)
                .filter(|line| !line.starts_with('#') && !line.starts_with(';'))
                .filter_map(|line| line.split_once('='))
                .find(|(key, _)| key.trim().eq_ignore_ascii_case("AppName"))
                .map(|(_, value)| value.trim().to_string())
        })
        .filter(|name| {
            let mut components = Path::new(name).components();
            matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
        })
}

fn rune_files(executable: Option<&Path>, folders: &Folders) -> Vec<AchievementFile> {
    let Some(app_name) = rune_app_name(executable) else {
        return Vec::new();
    };
    let path = folders
        .public_documents
        .join("Epic")
        .join("RUNE")
        .join(app_name)
        .join("achievements.ini");
    if file_notes::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
        vec![AchievementFile {
            source: AchievementSource::EpicIniSections,
            path,
        }]
    } else {
        Vec::new()
    }
}

pub fn files(
    object_id: &str,
    executable: Option<&Path>,
    folders: &Folders,
    all_profiles: bool,
) -> Vec<AchievementFile> {
    let Some(namespace) = namespace(object_id) else {
        return Vec::new();
    };
    let nemirtingas_roots = match nemirtingas_save_root(executable) {
        SaveRoot::AppData => vec![folders.app_data.clone()],
        SaveRoot::Custom(root) => vec![root],
        SaveRoot::Skip => Vec::new(),
    };
    let nemirtingas = select_profiles(
        nemirtingas_roots
            .iter()
            .flat_map(|root| nemirtingas_candidates(root, &namespace))
            .collect(),
        all_profiles,
    );
    let alan_wake_2 = if namespace == ALAN_WAKE_2_NAMESPACE {
        select_profiles(
            [&folders.local_app_data, &folders.app_data]
                .into_iter()
                .flat_map(|root| alan_wake_2_candidates(root))
                .collect(),
            all_profiles,
        )
    } else {
        Vec::new()
    };
    nemirtingas
        .into_iter()
        .map(|path| AchievementFile {
            source: AchievementSource::Nemirtingas,
            path,
        })
        .chain(alan_wake_2.into_iter().map(|path| AchievementFile {
            source: AchievementSource::AlanWake2,
            path,
        }))
        .chain(rune_files(executable, folders))
        .collect()
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

pub fn resolve_names(
    unlocks: Vec<StoredUnlock>,
    definitions: &[Value],
) -> (Vec<StoredUnlock>, Vec<StoredUnlock>) {
    let mut names: HashMap<&str, Option<&str>> = HashMap::new();
    for definition in definitions {
        let (Some(external), Some(_), Some(name)) = (
            text(definition, "externalId"),
            text(definition, "externalSetId"),
            text(definition, "name"),
        ) else {
            continue;
        };
        names
            .entry(external)
            .and_modify(|n| *n = None)
            .or_insert(Some(name));
    }
    let mut resolved = Vec::new();
    let mut unresolved = Vec::new();
    for unlock in unlocks {
        let candidates: Vec<String> = if unlock.name.bytes().all(|b| b.is_ascii_digit()) {
            vec![
                unlock.name.clone(),
                format!("{ALAN_WAKE_2_ID_PREFIX}{}", unlock.name),
            ]
        } else {
            vec![unlock.name.clone()]
        };
        let found: Vec<Option<&str>> = candidates
            .iter()
            .filter_map(|c| names.get(c.as_str()).copied())
            .collect();
        match found.as_slice() {
            [Some(name)] => resolved.push(StoredUnlock::new(*name, unlock.unlock_time)),
            _ => unresolved.push(unlock),
        }
    }
    (resolved, unresolved)
}

#[derive(Default)]
struct Entry {
    resolved: Vec<StoredUnlock>,
    unresolved: Vec<StoredUnlock>,
    last_attempt: Option<Instant>,
}

fn store() -> &'static Mutex<HashMap<String, Entry>> {
    static STORE: OnceLock<Mutex<HashMap<String, Entry>>> = OnceLock::new();
    STORE.get_or_init(Mutex::default)
}

pub fn add_resolved(game_key: &str, unlocks: Vec<StoredUnlock>) {
    let Ok(mut store) = store().lock() else {
        return;
    };
    let entry = store.entry(game_key.to_string()).or_default();
    for unlock in unlocks {
        let key = unlock.name.to_uppercase();
        if !entry.resolved.iter().any(|u| u.name.to_uppercase() == key) {
            entry.resolved.push(unlock);
        }
    }
}

pub fn set_unresolved(game_key: &str, unlocks: Vec<StoredUnlock>) {
    let Ok(mut store) = store().lock() else {
        return;
    };
    let entry = store.entry(game_key.to_string()).or_default();
    let previous = std::mem::take(&mut entry.unresolved);
    entry.unresolved = unlocks
        .into_iter()
        .map(|unlock| {
            previous
                .iter()
                .find(|p| p.name == unlock.name)
                .cloned()
                .unwrap_or(unlock)
        })
        .collect();
    entry.last_attempt = Some(Instant::now());
}

pub fn resolved(game_key: &str) -> Vec<StoredUnlock> {
    store()
        .lock()
        .ok()
        .and_then(|s| s.get(game_key).map(|e| e.resolved.clone()))
        .unwrap_or_default()
}

pub fn unresolved(game_key: &str) -> Vec<StoredUnlock> {
    store()
        .lock()
        .ok()
        .and_then(|s| s.get(game_key).map(|e| e.unresolved.clone()))
        .unwrap_or_default()
}

pub fn should_retry_unresolved(game_key: &str) -> bool {
    store().lock().ok().is_some_and(|s| {
        s.get(game_key).is_some_and(|e| {
            !e.unresolved.is_empty()
                && e.last_attempt
                    .is_none_or(|at| at.elapsed() >= UNRESOLVED_RETRY_INTERVAL)
        })
    })
}

#[cfg(any(windows, target_os = "linux"))]
pub fn due_retries() -> Vec<String> {
    let keys: Vec<String> = store()
        .lock()
        .map(|s| s.keys().cloned().collect())
        .unwrap_or_default();
    keys.into_iter()
        .filter(|key| should_retry_unresolved(key))
        .collect()
}

pub fn forget(game_key: &str) {
    if let Ok(mut store) = store().lock() {
        store.remove(game_key);
    }
}

pub fn clear() {
    if let Ok(mut store) = store().lock() {
        store.clear();
    }
}
