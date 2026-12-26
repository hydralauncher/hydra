use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use crate::achievement_files::{AchievementFile, AchievementSource, Folders, PROTON_USER, Unlock};
use crate::achievement_formats::{MAX_FILE_BYTES, modified_ms, read_stable};
use crate::achievement_game_files::{Locations, SteamInstall};
use crate::file_notes;

pub const TERRARIA_APP_ID: &str = "105600";
const ISAAC_APP_ID: &str = "250900";
const RISK_OF_RAIN_2_APP_ID: &str = "632360";
const GEOMETRY_DASH_APP_ID: &str = "322170";
const SILKSONG_APP_ID: &str = "1030300";

pub const FF7_APP_ID: &str = "39140";
pub const FF7_CONFIG_FILES: [&str; 3] = ["ff7input.cfg", "ff7sound.cfg", "ff7video.cfg"];
const FF7_BITS: [(usize, &str); 36] = [
    (28, "USE_1ST_LIMIT_CAITSITH"),
    (29, "USE_1ST_LIMIT_REDXIII"),
    (30, "USE_1ST_LIMIT_YUFFIE"),
    (31, "USE_1ST_LIMIT_TIFA"),
    (32, "USE_1ST_LIMIT_CID"),
    (33, "USE_1ST_LIMIT_AERITH"),
    (34, "USE_1ST_LIMIT_VINCENT"),
    (35, "USE_1ST_LIMIT_BARRET"),
    (36, "USE_1ST_LIMIT_CLOUD"),
    (37, "WON_1ST_BATTLE"),
    (38, "GET_GOLD_CHOCOBO"),
    (39, "FIGHT_IN_BATTLE_SQUARE"),
    (40, "MASTER_ALL_MATERIA"),
    (41, "GET_YUFFIE_IN_TEAM"),
    (42, "GET_VINCENT_IN_TEAM"),
    (43, "BEAT_EMERALD_WEAPON"),
    (44, "BEAT_RUBY_WEAPON"),
    (45, "BEAT_DIAMOND_WEAPON"),
    (46, "BEAT_ULTIMATE_WEAPON"),
    (47, "GET_MATERIA_BAHAMUT_ZERO"),
    (48, "GET_FOURTH_CAITSITH_LAST_LIMIT"),
    (49, "GET_FOURTH_REDXIII_LAST_LIMIT"),
    (50, "GET_FOURTH_YUFFIE_LAST_LIMIT"),
    (51, "GET_FOURTH_TIFA_LAST_LIMIT"),
    (52, "GET_FOURTH_CID_LAST_LIMIT"),
    (53, "GET_FOURTH_AERITH_LAST_LIMIT"),
    (54, "GET_FOURTH_VINCENT_LAST_LIMIT"),
    (55, "GET_FOURTH_BARRET_LAST_LIMIT"),
    (56, "GET_FOURTH_CLOUD_LAST_LIMIT"),
    (57, "GET_MATERIA_KOTR"),
    (58, "GET_LEVEL_99_WITH_A_CHAR"),
    (59, "GET_99999999_GILS"),
    (60, "LEVEL_UP_MATERIA_LVL5"),
    (61, "END_OF_GAME"),
    (62, "SHINRA_ANNIHILATED"),
    (63, "DEATH_OF_AERITH"),
];

const NORTHLIGHT_VERSION: u32 = 1;
const NORTHLIGHT_HEADER_BYTES: usize = 8;
const NORTHLIGHT_RECORD_BYTES: usize = 16;
const NORTHLIGHT_PROGRESS_RECORD: u32 = 2;

const ALAN_WAKE_2_CATALOG_ID_RANGES: [(u32, u32); 5] =
    [(38, 0), (40, 1), (66, 3), (78, 34), (88, 122)];

const ALAN_WAKE_2_STEP_THRESHOLDS: [(u32, u32); 13] = [
    (10, 5),
    (11, 6),
    (12, 8),
    (20, 5),
    (34, 13),
    (59, 17),
    (60, 43),
    (63, 14),
    (69, 3),
    (73, 6),
    (81, 5),
    (85, 4),
    (87, 37),
];

const RESET_BASELINES_FILE: &str = "achievement-reset-baselines.json";

static RESET_BASELINES: LazyLock<Mutex<HashMap<String, Baseline>>> =
    LazyLock::new(|| Mutex::new(load_baselines()));

static SILKSONG_LOGS: LazyLock<Mutex<HashMap<PathBuf, LogProgress>>> =
    LazyLock::new(Default::default);

#[derive(Default)]
struct LogProgress {
    offset: u64,
    tail: Vec<u8>,
    unlocks: Vec<Unlock>,
}

fn same_log(file: &mut std::fs::File, progress: &LogProgress) -> bool {
    if progress.tail.is_empty() {
        return true;
    }
    let mut current = vec![0; progress.tail.len()];
    file.seek(SeekFrom::Start(
        progress.offset - progress.tail.len() as u64,
    ))
    .is_ok()
        && file.read_exact(&mut current).is_ok()
        && current == progress.tail
}

static CLOSED_SINCE_RESET: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

#[derive(serde::Serialize, serde::Deserialize)]
struct Baseline {
    names: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    modified: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unreadable: bool,
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum StoredBaseline {
    Names(BTreeSet<String>),
    Baseline(Baseline),
}

const EMULATOR_SAVE_FOLDERS: [&str; 2] = ["GSE Saves", "Goldberg SteamEmu Saves"];

const TERRARIA_KEY: &[u8; 16] = b"RELOGIC-TERRARIA";
const BSON_MAX_DEPTH: usize = 8;

const ISAAC_MAGIC: &[u8] = b"ISAACNGSAVE";
const ISAAC_HEADER_BYTES: usize = 20;
const ISAAC_ACHIEVEMENTS_CHUNK: u32 = 1;
const ISAAC_SAVE_PREFIXES: [&str; 5] = ["", "ab_", "abp_", "rep_", "rep+"];
const ISAAC_SAVE_SLOTS: [u8; 3] = [1, 2, 3];

const RISK_OF_RAIN_2_PROFILES: &str = "UserProfiles";
const RISK_OF_RAIN_2_LIST_OPEN: &str = "<achievementsList>";
const RISK_OF_RAIN_2_LIST_CLOSE: &str = "</achievementsList>";

const GEOMETRY_DASH_FILE: &str = "CCGameManager.dat";
const GEOMETRY_DASH_XOR: u8 = 11;
const GEOMETRY_DASH_MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const GEOMETRY_DASH_MAX_XML_BYTES: u64 = 256 * 1024 * 1024;
const GEOMETRY_DASH_ACHIEVEMENTS: &str = "<k>reportedAchievements</k><d>";
const GEOMETRY_DASH_COMPLETE: f64 = 100.0;

const SILKSONG_FOLDER: [&str; 3] = ["LocalLow", "Team Cherry", "Hollow Knight Silksong"];
const SILKSONG_FILE: &str = "shared.dat";
const SILKSONG_SAVE_PREFIXES: [&str; 2] = ["user", "shared"];
const SILKSONG_LOG: &str = "Player.log";
const SILKSONG_LOG_UNLOCK: &str = "unlock achievement ";
const SILKSONG_MAX_LOG_BYTES: u64 = 32 * 1024 * 1024;
const SILKSONG_LOG_FINGERPRINT_BYTES: usize = 64;
const SILKSONG_KEY: &[u8; 32] = b"UKu52ePUBwetZ9wNX88o54dnfKRu0T1l";
const SILKSONG_HEADER: [u8; 22] = [
    0x00, 0x01, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x06, 0x01, 0x00, 0x00, 0x00,
];
const SILKSONG_UNLOCKED: &str = "1";
const AES_BLOCK_BYTES: usize = 16;

const ACHIEVEMENT_HOOK_APP_IDS: [&str; 6] =
    ["1174180", "271590", "3240220", "2668510", "12210", "204100"];
const ACHIEVEMENT_HOOK_FOLDER: [&str; 2] = ["hydra-neo", "achievement-hook"];
const ACHIEVEMENT_HOOK_FILE: &str = "achievements.json";

pub fn holds_game_progress(source: AchievementSource) -> bool {
    matches!(
        source,
        AchievementSource::Terraria
            | AchievementSource::Ff7
            | AchievementSource::AlanWake2
            | AchievementSource::Isaac
            | AchievementSource::RiskOfRain2
            | AchievementSource::GeometryDash
            | AchievementSource::Silksong
    )
}

fn baselines_path() -> Option<PathBuf> {
    hydra_db::paths::native_user_data().map(|dir| dir.join(RESET_BASELINES_FILE))
}

fn baseline_key(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text.into_owned()
    }
}

fn load_baselines() -> HashMap<String, Baseline> {
    let Some(path) = baselines_path() else {
        return HashMap::new();
    };
    std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<HashMap<String, StoredBaseline>>(&bytes).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|(key, stored)| match stored {
            StoredBaseline::Names(names) => (
                key,
                Baseline {
                    names,
                    modified: None,
                    unreadable: false,
                },
            ),
            StoredBaseline::Baseline(baseline) => (key, baseline),
        })
        .collect()
}

fn save_baselines(baselines: &HashMap<String, Baseline>) {
    let Some(path) = baselines_path() else {
        return;
    };
    let result = serde_json::to_vec(baselines)
        .map_err(std::io::Error::other)
        .and_then(|bytes| {
            let temporary = path.with_extension("json.tmp");
            std::fs::write(&temporary, bytes)?;
            std::fs::rename(&temporary, &path)
        });
    if let Err(error) = result {
        log::warn!(target: "achievements", "Could not save the achievement reset baselines: {error}");
    }
}

pub fn mark_reset(files: &[AchievementFile]) {
    let mut baselines = RESET_BASELINES.lock().unwrap_or_else(|e| e.into_inner());
    let mut closed = CLOSED_SINCE_RESET.lock().unwrap_or_else(|e| e.into_inner());
    for file in files.iter().filter(|f| holds_game_progress(f.source)) {
        let key = baseline_key(&file.path);
        closed.remove(&key);
        let read = read_unlocks(file.source, &file.path);
        let unreadable = read.is_none() && file.path.is_file();
        let names: BTreeSet<String> = read
            .unwrap_or_default()
            .into_iter()
            .map(|unlock| unlock.name)
            .collect();
        if unreadable {
            log::warn!(
                target: "achievements",
                "could not read {} for the reset: all its unlocks stay hidden until the game is opened again or saves",
                file.path.display()
            );
        } else {
            log::info!(
                target: "achievements",
                "keeping {} for the reset ({} unlocked hidden until the game is opened again or saves)",
                file.path.display(),
                names.len()
            );
        }
        if names.is_empty() && !unreadable {
            baselines.remove(&key);
        } else {
            baselines.insert(
                key,
                Baseline {
                    names,
                    modified: Some(modified_ms(&file.path)),
                    unreadable,
                },
            );
        }
    }
    save_baselines(&baselines);
}

pub fn release_on_launch(files: &[AchievementFile], running: bool) -> Vec<PathBuf> {
    let held: Vec<(&AchievementFile, String)> = files
        .iter()
        .filter(|f| holds_game_progress(f.source))
        .map(|f| (f, baseline_key(&f.path)))
        .collect();
    if held.is_empty() {
        return Vec::new();
    }
    let mut baselines = RESET_BASELINES.lock().unwrap_or_else(|e| e.into_inner());
    let mut closed = CLOSED_SINCE_RESET.lock().unwrap_or_else(|e| e.into_inner());
    let mut released = Vec::new();
    for (file, key) in held {
        if !baselines.contains_key(&key) {
            closed.remove(&key);
        } else if !running {
            closed.insert(key);
        } else if closed.remove(&key) {
            baselines.remove(&key);
            log::info!(
                target: "achievements",
                "the game was opened after the reset, {} counts again",
                file.path.display()
            );
            released.push(file.path.clone());
        }
    }
    if !released.is_empty() {
        save_baselines(&baselines);
    }
    released
}

fn without_reset(path: &Path, unlocks: Vec<Unlock>) -> Vec<Unlock> {
    let mut baselines = RESET_BASELINES.lock().unwrap_or_else(|e| e.into_inner());
    let key = baseline_key(path);
    let Some(baseline) = baselines.get_mut(&key) else {
        return unlocks;
    };
    if baseline
        .modified
        .is_some_and(|modified| modified != modified_ms(path))
    {
        log::info!(
            target: "achievements",
            "{} was saved again after the reset, its unlocks count again",
            path.display()
        );
        baselines.remove(&key);
        save_baselines(&baselines);
        return unlocks;
    }
    if baseline.unreadable {
        return Vec::new();
    }
    unlocks
        .into_iter()
        .filter(|unlock| !baseline.names.contains(&unlock.name))
        .collect()
}

pub fn files(
    object_id: &str,
    folders: &Folders,
    steam: Option<&SteamInstall>,
    executable: Option<&Path>,
    all_profiles: bool,
) -> Vec<AchievementFile> {
    let (source, found) = match object_id {
        TERRARIA_APP_ID => (AchievementSource::Terraria, terraria_files(folders)),
        ISAAC_APP_ID => (AchievementSource::Isaac, isaac_files(folders, steam)),
        RISK_OF_RAIN_2_APP_ID => (
            AchievementSource::RiskOfRain2,
            risk_of_rain_2_files(folders, steam),
        ),
        GEOMETRY_DASH_APP_ID => (
            AchievementSource::GeometryDash,
            geometry_dash_files(folders),
        ),
        SILKSONG_APP_ID => (
            AchievementSource::Silksong,
            silksong_files(folders, executable, all_profiles),
        ),
        id if ACHIEVEMENT_HOOK_APP_IDS.contains(&id) => (
            AchievementSource::AchievementHook,
            achievement_hook_files(id, folders),
        ),
        _ => return Vec::new(),
    };
    found
        .into_iter()
        .map(|path| AchievementFile { source, path })
        .collect()
}

pub fn parse(source: AchievementSource, path: &Path) -> Option<Vec<Unlock>> {
    let unlocks = read_unlocks(source, path)?;
    Some(if holds_game_progress(source) {
        without_reset(path, unlocks)
    } else {
        unlocks
    })
}

fn read_unlocks(source: AchievementSource, path: &Path) -> Option<Vec<Unlock>> {
    match source {
        AchievementSource::Terraria => {
            process_terraria(&read_stable(path, MAX_FILE_BYTES)?, modified_ms(path))
        }
        AchievementSource::Isaac => {
            process_isaac(&read_stable(path, MAX_FILE_BYTES)?, modified_ms(path))
        }
        AchievementSource::RiskOfRain2 => {
            process_risk_of_rain_2(&read_stable(path, MAX_FILE_BYTES)?, modified_ms(path))
        }
        AchievementSource::Ff7 => {
            process_ff7(&read_stable(path, MAX_FILE_BYTES)?, modified_ms(path))
        }
        AchievementSource::AlanWake2 => {
            process_alan_wake_2(&read_stable(path, MAX_FILE_BYTES)?, modified_ms(path))
        }
        AchievementSource::GeometryDash => process_geometry_dash(
            &read_stable(path, GEOMETRY_DASH_MAX_FILE_BYTES)?,
            modified_ms(path),
        ),
        AchievementSource::Silksong if is_silksong_log(path) => read_silksong_log(path),
        AchievementSource::Silksong => {
            process_silksong(&read_stable(path, MAX_FILE_BYTES)?, modified_ms(path))
        }
        AchievementSource::AchievementHook => {
            let bytes = read_stable(path, MAX_FILE_BYTES)?;
            let json = serde_json::from_slice(&bytes).ok()?;
            Some(crate::achievement_files::process_goldberg(&json))
        }
        _ => Some(Vec::new()),
    }
}

fn is_file(path: &Path) -> bool {
    file_notes::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

fn entries(dir: &Path) -> Vec<(String, PathBuf, bool)> {
    file_notes::read_dir(dir)
        .map(|read| {
            read.flatten()
                .filter_map(|e| {
                    let kind = e.file_type().ok()?;
                    (!kind.is_symlink()).then(|| {
                        (
                            e.file_name().to_string_lossy().into_owned(),
                            e.path(),
                            kind.is_dir(),
                        )
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn remote_dirs(app_id: &str, folders: &Folders, steam: Option<&SteamInstall>) -> Vec<PathBuf> {
    let steam_dirs = steam
        .and_then(|s| s.path.as_ref().map(|path| (path, &s.user_ids)))
        .map(|(path, ids)| {
            ids.iter()
                .map(|id| path.join("userdata").join(id).join(app_id).join("remote"))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    steam_dirs
        .into_iter()
        .chain(
            EMULATOR_SAVE_FOLDERS
                .iter()
                .map(|name| folders.app_data.join(name).join(app_id).join("remote")),
        )
        .collect()
}

fn achievement_hook_files(object_id: &str, folders: &Folders) -> Vec<PathBuf> {
    let mut roots = vec![folders.local_app_data.clone()];
    let users = folders
        .local_app_data
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent);
    if let Some(users) = users
        && users
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|name| name.eq_ignore_ascii_case("drive_c"))
    {
        let proton = users.join(PROTON_USER).join("AppData").join("Local");
        if proton != folders.local_app_data {
            roots.push(proton);
        }
    }
    roots
        .into_iter()
        .map(|root| {
            ACHIEVEMENT_HOOK_FOLDER
                .iter()
                .fold(root, |path, part| path.join(part))
                .join(object_id)
                .join(ACHIEVEMENT_HOOK_FILE)
        })
        .inspect(|path| file_notes::path(path))
        .collect()
}

fn terraria_files(folders: &Folders) -> Vec<PathBuf> {
    let path = folders
        .documents
        .join("My Games")
        .join("Terraria")
        .join("achievements.dat");
    if is_file(&path) {
        vec![path]
    } else {
        Vec::new()
    }
}

fn is_isaac_save(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ISAAC_SAVE_PREFIXES.iter().any(|prefix| {
        ISAAC_SAVE_SLOTS
            .iter()
            .any(|slot| name == format!("{prefix}persistentgamedata{slot}.dat"))
    })
}

fn isaac_files(folders: &Folders, steam: Option<&SteamInstall>) -> Vec<PathBuf> {
    let local = entries(&folders.documents.join("My Games"))
        .into_iter()
        .filter(|(name, _, is_dir)| {
            *is_dir && name.to_ascii_lowercase().starts_with("binding of isaac")
        })
        .map(|(_, path, _)| path);
    remote_dirs(ISAAC_APP_ID, folders, steam)
        .into_iter()
        .chain(local)
        .flat_map(|dir| entries(&dir))
        .filter(|(name, _, is_dir)| !is_dir && is_isaac_save(name))
        .map(|(_, path, _)| path)
        .collect()
}

fn risk_of_rain_2_files(folders: &Folders, steam: Option<&SteamInstall>) -> Vec<PathBuf> {
    remote_dirs(RISK_OF_RAIN_2_APP_ID, folders, steam)
        .into_iter()
        .flat_map(|dir| entries(&dir.join(RISK_OF_RAIN_2_PROFILES)))
        .filter(|(name, _, is_dir)| !is_dir && name.to_ascii_lowercase().ends_with(".xml"))
        .map(|(_, path, _)| path)
        .collect()
}

fn geometry_dash_files(folders: &Folders) -> Vec<PathBuf> {
    let path = folders
        .local_app_data
        .join("GeometryDash")
        .join(GEOMETRY_DASH_FILE);
    if is_file(&path) {
        vec![path]
    } else {
        Vec::new()
    }
}

fn modified_at(path: &Path) -> Option<SystemTime> {
    file_notes::metadata(path).and_then(|m| m.modified()).ok()
}

fn last_silksong_save(profile: &Path) -> Option<SystemTime> {
    entries(profile)
        .into_iter()
        .filter_map(|(name, path, is_dir)| {
            if is_dir {
                entries(&path)
                    .into_iter()
                    .filter(|(_, _, is_dir)| !is_dir)
                    .filter_map(|(_, path, _)| modified_at(&path))
                    .max()
            } else {
                let name = name.to_ascii_lowercase();
                SILKSONG_SAVE_PREFIXES
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
                    .then(|| modified_at(&path))
                    .flatten()
            }
        })
        .max()
}

fn installed_at(executable: &Path) -> Option<SystemTime> {
    file_notes::metadata(executable.parent()?)
        .and_then(|m| m.created())
        .ok()
}

fn silksong_files(
    folders: &Folders,
    executable: Option<&Path>,
    all_profiles: bool,
) -> Vec<PathBuf> {
    let Some(app_data) = folders.local_app_data.parent() else {
        return Vec::new();
    };
    let root = SILKSONG_FOLDER
        .iter()
        .fold(app_data.to_path_buf(), |path, part| path.join(part));
    let log = Some(root.join(SILKSONG_LOG)).filter(|path| is_file(path));
    let profiles = entries(&root)
        .into_iter()
        .filter(|(_, _, is_dir)| *is_dir)
        .filter_map(|(_, profile, _)| {
            let file = profile.join(SILKSONG_FILE);
            is_file(&file).then(|| (file, last_silksong_save(&profile)))
        });
    if all_profiles {
        return profiles.map(|(file, _)| file).chain(log).collect();
    }
    let installed = executable.and_then(installed_at);
    profiles
        .filter_map(|(file, saved)| Some((file, saved?)))
        .filter(|(_, saved)| installed.is_none_or(|at| *saved >= at))
        .max_by_key(|(_, saved)| *saved)
        .map(|(file, _)| file)
        .into_iter()
        .chain(log)
        .collect()
}

fn read_silksong_log(path: &Path) -> Option<Vec<Unlock>> {
    let length = std::fs::metadata(path).ok()?.len();
    let mut logs = SILKSONG_LOGS.lock().unwrap_or_else(|e| e.into_inner());
    let progress = logs.entry(path.to_path_buf()).or_default();
    let mut file = std::fs::File::open(path).ok()?;
    if length < progress.offset || !same_log(&mut file, progress) {
        *progress = LogProgress::default();
    }
    let start = if progress.offset == 0 {
        length.saturating_sub(SILKSONG_MAX_LOG_BYTES)
    } else {
        progress.offset
    };
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(length - start).read_to_end(&mut bytes).ok()?;
    let complete = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |end| end + 1);
    for unlock in process_silksong_log(&bytes[..complete], modified_ms(path))? {
        if !progress
            .unlocks
            .iter()
            .any(|known| known.name == unlock.name)
        {
            progress.unlocks.push(unlock);
        }
    }
    progress.tail.extend_from_slice(&bytes[..complete]);
    let excess = progress
        .tail
        .len()
        .saturating_sub(SILKSONG_LOG_FINGERPRINT_BYTES);
    progress.tail.drain(..excess);
    progress.offset = start + complete as u64;
    Some(progress.unlocks.clone())
}

pub fn is_silksong_log(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(SILKSONG_LOG))
}

fn is_achievement_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

pub fn process_silksong_log(bytes: &[u8], time_ms: i64) -> Option<Vec<Unlock>> {
    let text = String::from_utf8_lossy(bytes);
    let mut seen = HashSet::new();
    Some(
        text.lines()
            .filter_map(|line| {
                let after = &line[line.find(SILKSONG_LOG_UNLOCK)? + SILKSONG_LOG_UNLOCK.len()..];
                let end = after
                    .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
                    .unwrap_or(after.len());
                Some(&after[..end])
            })
            .filter(|name| is_achievement_name(name) && seen.insert(*name))
            .map(|name| Unlock {
                name: name.to_string(),
                unlock_time: time_ms,
            })
            .collect(),
    )
}

fn seven_bit_length(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut value = 0usize;
    for (index, byte) in bytes.iter().enumerate().take(5) {
        value |= ((byte & 0x7F) as usize) << (7 * index);
        if byte & 0x80 == 0 {
            return Some((value, index + 1));
        }
    }
    None
}

fn silksong_json(bytes: &[u8]) -> Option<serde_json::Value> {
    use aes::cipher::{BlockDecrypt, KeyInit};
    use base64::Engine;
    let rest = bytes.strip_prefix(SILKSONG_HEADER.as_slice())?;
    let (length, read) = seven_bit_length(rest)?;
    let text = rest.get(read..read.checked_add(length)?)?;
    let mut plain = base64::engine::general_purpose::STANDARD
        .decode(text)
        .ok()?;
    if plain.is_empty() || !plain.len().is_multiple_of(AES_BLOCK_BYTES) {
        return None;
    }
    let cipher = aes::Aes256::new(SILKSONG_KEY.into());
    for block in plain.chunks_exact_mut(AES_BLOCK_BYTES) {
        cipher.decrypt_block(aes::Block::from_mut_slice(block));
    }
    let padding = *plain.last()? as usize;
    if padding == 0
        || padding > AES_BLOCK_BYTES
        || !plain[plain.len() - padding..]
            .iter()
            .all(|byte| *byte as usize == padding)
    {
        return None;
    }
    plain.truncate(plain.len() - padding);
    serde_json::from_slice(&plain).ok()
}

pub fn process_silksong(bytes: &[u8], time_ms: i64) -> Option<Vec<Unlock>> {
    let json = silksong_json(bytes)?;
    let pairs = json.get("pairs")?.as_array()?;
    Some(
        pairs
            .iter()
            .filter_map(|pair| {
                let name = pair.get("Key")?.as_str()?;
                let unlocked = pair.get("Value")?.as_str()? == SILKSONG_UNLOCKED;
                (unlocked && is_achievement_name(name)).then(|| Unlock {
                    name: name.to_string(),
                    unlock_time: time_ms,
                })
            })
            .collect(),
    )
}

enum Bson<'a> {
    Document(Vec<(&'a str, Bson<'a>)>),
    Bool(bool),
    Other,
}

fn bson_document(bytes: &[u8], depth: usize) -> Option<Vec<(&str, Bson<'_>)>> {
    if depth > BSON_MAX_DEPTH {
        return None;
    }
    let length = usize::try_from(i32::from_le_bytes(bytes.get(0..4)?.try_into().ok()?)).ok()?;
    let body = bytes.get(4..length.checked_sub(1)?)?;
    let mut fields = Vec::new();
    let mut at = 0;
    while at < body.len() {
        let kind = body[at];
        at += 1;
        let end = at + body.get(at..)?.iter().position(|b| *b == 0)?;
        let name = std::str::from_utf8(&body[at..end]).ok()?;
        at = end + 1;
        let rest = body.get(at..)?;
        let sized = |extra: usize| -> Option<usize> {
            let n = i32::from_le_bytes(rest.get(0..4)?.try_into().ok()?);
            usize::try_from(n).ok()?.checked_add(extra)
        };
        let (value, size) = match kind {
            0x03 | 0x04 => {
                let size = sized(0)?;
                let inner = bson_document(rest.get(..size)?, depth + 1)?;
                (
                    if kind == 0x03 {
                        Bson::Document(inner)
                    } else {
                        Bson::Other
                    },
                    size,
                )
            }
            0x08 => (Bson::Bool(*rest.first()? != 0), 1),
            0x01 | 0x09 | 0x11 | 0x12 => (Bson::Other, 8),
            0x10 => (Bson::Other, 4),
            0x02 => (Bson::Other, sized(4)?),
            0x0A => (Bson::Other, 0),
            _ => return None,
        };
        rest.get(..size)?;
        fields.push((name, value));
        at += size;
    }
    Some(fields)
}

fn bson_field<'a>(fields: &'a [(&str, Bson<'a>)], key: &str) -> Option<&'a Bson<'a>> {
    fields.iter().find(|(name, _)| *name == key).map(|(_, v)| v)
}

pub fn process_terraria(bytes: &[u8], time_ms: i64) -> Option<Vec<Unlock>> {
    use cbc::cipher::block_padding::NoPadding;
    use cbc::cipher::{BlockDecryptMut, KeyIvInit};
    if bytes.is_empty() || !bytes.len().is_multiple_of(16) {
        return None;
    }
    let plain = cbc::Decryptor::<aes::Aes128>::new(TERRARIA_KEY.into(), TERRARIA_KEY.into())
        .decrypt_padded_vec_mut::<NoPadding>(bytes)
        .ok()?;
    let achievements = bson_document(&plain, 0)?;
    Some(
        achievements
            .iter()
            .filter_map(|(name, value)| {
                let Bson::Document(fields) = value else {
                    return None;
                };
                let Some(Bson::Document(conditions)) = bson_field(fields, "Conditions") else {
                    return None;
                };
                let done = !conditions.is_empty()
                    && conditions.iter().all(|(_, condition)| {
                        matches!(
                            condition,
                            Bson::Document(c) if matches!(bson_field(c, "Completed"), Some(Bson::Bool(true)))
                        )
                    });
                done.then(|| Unlock {
                    name: name.to_string(),
                    unlock_time: time_ms,
                })
            })
            .collect(),
    )
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

pub fn process_isaac(bytes: &[u8], time_ms: i64) -> Option<Vec<Unlock>> {
    if !bytes.starts_with(ISAAC_MAGIC) {
        return Some(Vec::new());
    }
    if u32_at(bytes, ISAAC_HEADER_BYTES)? != ISAAC_ACHIEVEMENTS_CHUNK {
        return Some(Vec::new());
    }
    let length = usize::try_from(u32_at(bytes, ISAAC_HEADER_BYTES + 4)?).ok()?;
    let count = usize::try_from(u32_at(bytes, ISAAC_HEADER_BYTES + 8)?).ok()?;
    let start = ISAAC_HEADER_BYTES + 12;
    if count > length {
        return Some(Vec::new());
    }
    let flags = bytes.get(start..start + count)?;
    Some(
        flags
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, flag)| **flag != 0)
            .map(|(index, _)| Unlock {
                name: index.to_string(),
                unlock_time: time_ms,
            })
            .collect(),
    )
}

pub fn process_risk_of_rain_2(bytes: &[u8], time_ms: i64) -> Option<Vec<Unlock>> {
    let text = String::from_utf8_lossy(bytes);
    let Some(open) = text.find(RISK_OF_RAIN_2_LIST_OPEN) else {
        return text.contains("</UserProfile>").then(Vec::new);
    };
    let list = &text[open + RISK_OF_RAIN_2_LIST_OPEN.len()..];
    let list = &list[..list.find(RISK_OF_RAIN_2_LIST_CLOSE)?];
    Some(
        list.split_whitespace()
            .map(|name| Unlock {
                name: name.to_string(),
                unlock_time: time_ms,
            })
            .collect(),
    )
}

fn geometry_dash_xml(bytes: &[u8]) -> Option<String> {
    use base64::Engine;
    use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
    let decoded: Vec<u8> = bytes
        .iter()
        .map(|b| b ^ GEOMETRY_DASH_XOR)
        .filter(|b| !b.is_ascii_whitespace() && *b != 0)
        .collect();
    let engine = GeneralPurpose::new(
        &base64::alphabet::URL_SAFE,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let compressed = engine.decode(&decoded).ok()?;
    let mut xml = String::new();
    flate2::read::GzDecoder::new(compressed.as_slice())
        .take(GEOMETRY_DASH_MAX_XML_BYTES)
        .read_to_string(&mut xml)
        .ok()?;
    Some(xml)
}

fn tag_text<'a>(text: &'a str, tag: &str) -> Option<(&'a str, &'a str)> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let rest = text.strip_prefix(open.as_str())?;
    let end = rest.find(close.as_str())?;
    Some((&rest[..end], &rest[end + close.len()..]))
}

pub fn process_geometry_dash(bytes: &[u8], time_ms: i64) -> Option<Vec<Unlock>> {
    let xml = if bytes.starts_with(b"<?xml") {
        String::from_utf8_lossy(bytes).into_owned()
    } else {
        geometry_dash_xml(bytes)?
    };
    let Some(start) = xml.find(GEOMETRY_DASH_ACHIEVEMENTS) else {
        return Some(Vec::new());
    };
    let mut rest = &xml[start + GEOMETRY_DASH_ACHIEVEMENTS.len()..];
    let mut unlocks = Vec::new();
    while let Some((name, after)) = tag_text(rest, "k") {
        let (value, after) = tag_text(after, "s")
            .or_else(|| tag_text(after, "i"))
            .or_else(|| tag_text(after, "r"))?;
        if value
            .trim()
            .parse::<f64>()
            .is_ok_and(|percent| percent >= GEOMETRY_DASH_COMPLETE)
        {
            unlocks.push(Unlock {
                name: name.to_string(),
                unlock_time: time_ms,
            });
        }
        rest = after;
    }
    Some(unlocks)
}

pub fn ff7_files(locations: &Locations) -> Vec<AchievementFile> {
    locations
        .bases
        .iter()
        .filter(|base| {
            let app_id = base.join("steam_appid.txt");
            file_notes::path(&app_id);
            std::fs::read_to_string(app_id)
                .is_ok_and(|id| id.trim_start_matches('\u{feff}').trim() == FF7_APP_ID)
                && FF7_CONFIG_FILES
                    .iter()
                    .all(|name| is_file(&base.join(name)))
        })
        .map(|base| base.join("achievement.dat"))
        .filter(|path| is_file(path))
        .map(|path| AchievementFile {
            source: AchievementSource::Ff7,
            path,
        })
        .collect()
}

pub fn process_ff7(bytes: &[u8], time_ms: i64) -> Option<Vec<Unlock>> {
    if bytes.len() != 8 {
        return None;
    }
    Some(
        FF7_BITS
            .iter()
            .filter(|(bit, _)| bytes[bit / 8] & (1 << (7 - bit % 8)) != 0)
            .map(|(_, name)| Unlock {
                name: (*name).to_string(),
                unlock_time: time_ms,
            })
            .collect(),
    )
}

fn alan_wake_2_catalog_id(position: u32) -> Option<u32> {
    ALAN_WAKE_2_CATALOG_ID_RANGES
        .iter()
        .find(|(last, _)| position <= *last)
        .map(|(_, offset)| position + offset)
}

pub fn process_alan_wake_2(bytes: &[u8], time_ms: i64) -> Option<Vec<Unlock>> {
    let u32_at = |offset: usize| -> Option<u32> {
        Some(u32::from_le_bytes(
            bytes.get(offset..offset + 4)?.try_into().ok()?,
        ))
    };
    if u32_at(0)? != NORTHLIGHT_VERSION {
        return None;
    }
    let count = u32_at(4)? as usize;
    if bytes.len() != NORTHLIGHT_HEADER_BYTES + count * NORTHLIGHT_RECORD_BYTES {
        return None;
    }
    let mut unlocks = Vec::new();
    for index in 0..count {
        let offset = NORTHLIGHT_HEADER_BYTES + index * NORTHLIGHT_RECORD_BYTES;
        if u32_at(offset)? != NORTHLIGHT_PROGRESS_RECORD {
            return None;
        }
        let position = index as u32 + 1;
        let Some(catalog_id) = alan_wake_2_catalog_id(position) else {
            continue;
        };
        if u32_at(offset + 4)? != catalog_id {
            return None;
        }
        let threshold = ALAN_WAKE_2_STEP_THRESHOLDS
            .iter()
            .find(|(p, _)| *p == position)
            .map_or(1, |(_, steps)| *steps);
        if u32_at(offset + 8)? >= threshold {
            unlocks.push(Unlock {
                name: position.to_string(),
                unlock_time: time_ms,
            });
        }
    }
    Some(unlocks)
}
