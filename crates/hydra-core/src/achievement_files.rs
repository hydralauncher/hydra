//! The achievement watcher's file side: where games and Steam emulators keep
//! their achievement files, and how each format reads.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::achievement_formats::{self, MAX_FILE_BYTES, modified_ms};

/// Where an achievement file comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AchievementSource {
    IniSections,
    PublicIniSections,
    IniAchieved,
    Goldberg,
    UserStats,
    Steam,
    IniHexState,
    RemoteEarnedJson,
    IniAtSeparated,
    CreamApi,
    SmartSteamEmu,
    IniStateAndTime,
    FilePerUnlock,
    RoamingIni,
    TextLines,
    IniHaveAchieved,
    Anadius,
    UniverseLan,
    NemirtingasGalaxy,
    SteamStats,
    Ff7,
    Nemirtingas,
    AlanWake2,
    EpicIniSections,
    Terraria,
    Isaac,
    RiskOfRain2,
    GeometryDash,
    Silksong,
    AchievementHook,
}

/// An unlock read from a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Unlock {
    pub name: String,
    /// Milliseconds since the epoch (0 when the file has no usable time).
    pub unlock_time: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AchievementFile {
    pub source: AchievementSource,
    pub path: PathBuf,
}

/// The sources whose files live under shared folders, in search order.
const ACHIEVEMENT_SOURCES: [AchievementSource; 14] = [
    AchievementSource::IniSections,
    AchievementSource::Goldberg,
    AchievementSource::PublicIniSections,
    AchievementSource::IniAchieved,
    AchievementSource::UserStats,
    AchievementSource::IniHexState,
    AchievementSource::CreamApi,
    AchievementSource::IniAtSeparated,
    AchievementSource::SmartSteamEmu,
    AchievementSource::RemoteEarnedJson,
    AchievementSource::FilePerUnlock,
    AchievementSource::TextLines,
    AchievementSource::RoamingIni,
    AchievementSource::Anadius,
];

pub const PROTON_USER: &str = "steamuser";

/// The Windows folders the sources write to (a Wine prefix maps them under drive_c).
#[derive(Clone, Debug)]
pub struct Folders {
    pub app_data: PathBuf,
    pub local_app_data: PathBuf,
    pub documents: PathBuf,
    pub public_documents: PathBuf,
    pub program_data: PathBuf,
}

impl Folders {
    /// This machine's folders (Windows), or a Wine prefix's for `user`.
    pub fn windows() -> Option<Self> {
        let app_data = std::env::var_os("APPDATA").map(PathBuf::from)?;
        let local_app_data = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| app_data.join("..").join("Local"));
        let documents =
            std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents"))?;
        Some(Self {
            app_data,
            local_app_data,
            documents,
            public_documents: PathBuf::from("C:\\Users\\Public\\Documents"),
            program_data: std::env::var_os("ProgramData")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("C:\\ProgramData")),
        })
    }

    /// The same folders inside a Wine prefix (`drive_c/users/<user>/…`).
    pub fn wine_user(prefix: &Path, user: &str) -> String {
        let users = prefix.join("drive_c").join("users");
        if !user.is_empty() && users.join(user).is_dir() {
            return user.to_string();
        }
        if cfg!(target_os = "macos") {
            // Hydra's Wine names it after the login, which the home folder
            // needn't be; before the first launch there is none yet
            return crate::wine::own_user_folder(prefix).unwrap_or_else(|| user.to_string());
        }
        PROTON_USER.to_string()
    }

    pub fn wine(prefix: &Path, user: &str) -> Self {
        let user = Self::wine_user(prefix, user);
        let user = user.as_str();
        let users = prefix.join("drive_c").join("users");
        Self {
            app_data: users.join(user).join("AppData").join("Roaming"),
            local_app_data: users.join(user).join("AppData").join("Local"),
            documents: users.join(user).join("Documents"),
            public_documents: users.join("Public").join("Documents"),
            program_data: prefix.join("drive_c").join("ProgramData"),
        }
    }
}

/// Where a source keeps its files: (folder, location under it with
/// `<objectId>`).
fn locations(source: AchievementSource, f: &Folders) -> Vec<(PathBuf, &'static [&'static str])> {
    match source {
        AchievementSource::IniSections => vec![
            (
                f.public_documents.join("Steam").join("CODEX"),
                &["<objectId>", "achievements.ini"],
            ),
            (
                f.app_data.join("Steam").join("CODEX"),
                &["<objectId>", "achievements.ini"],
            ),
        ],
        AchievementSource::PublicIniSections => vec![(
            f.public_documents.join("Steam").join("RUNE"),
            &["<objectId>", "achievements.ini"],
        )],
        AchievementSource::IniAchieved => vec![
            (
                f.public_documents.join("OnlineFix"),
                &["<objectId>", "Stats", "Achievements.ini"],
            ),
            (
                f.public_documents.join("OnlineFix"),
                &["<objectId>", "Achievements.ini"],
            ),
        ],
        AchievementSource::Goldberg => vec![
            (
                f.app_data.join("Goldberg SteamEmu Saves"),
                &["<objectId>", "achievements.json"],
            ),
            (
                f.app_data.join("GSE Saves"),
                &["<objectId>", "achievements.json"],
            ),
        ],
        AchievementSource::IniHexState => vec![
            (
                f.program_data.join("RLD!"),
                &["<objectId>", "achievements.ini"],
            ),
            (
                f.program_data.join("Steam").join("Player"),
                &["<objectId>", "stats", "achievements.ini"],
            ),
            (
                f.program_data.join("Steam").join("RLD!"),
                &["<objectId>", "stats", "achievements.ini"],
            ),
            (
                f.program_data.join("Steam").join("dodi"),
                &["<objectId>", "stats", "achievements.ini"],
            ),
        ],
        AchievementSource::RemoteEarnedJson => vec![
            (
                f.app_data.join("EMPRESS").join("remote"),
                &["<objectId>", "achievements.json"],
            ),
            (
                f.public_documents.join("EMPRESS"),
                &["<objectId>", "remote", "<objectId>", "achievements.json"],
            ),
        ],
        AchievementSource::IniAtSeparated => vec![
            (
                f.documents.join("SKIDROW"),
                &["<objectId>", "SteamEmu", "UserStats", "achiev.ini"],
            ),
            (
                f.documents.join("Player"),
                &["<objectId>", "SteamEmu", "UserStats", "achiev.ini"],
            ),
            (
                f.local_app_data.join("SKIDROW"),
                &["<objectId>", "SteamEmu", "UserStats", "achiev.ini"],
            ),
        ],
        AchievementSource::CreamApi => vec![(
            f.app_data.join("CreamAPI"),
            &["<objectId>", "stats", "CreamAPI.Achievements.cfg"],
        )],
        AchievementSource::SmartSteamEmu => vec![
            (
                f.app_data.join("SmartSteamEmu"),
                &["<objectId>", "User", "Achievements.ini"],
            ),
            (
                f.app_data.join("SmartSteamEmu"),
                &["<objectId>", "User", "stats.bin"],
            ),
        ],
        AchievementSource::Anadius => vec![(
            f.local_app_data
                .join("anadius")
                .join("LSX emu")
                .join("achievement_watcher"),
            &["<objectId>", "achievements.ini"],
        )],
        AchievementSource::RoamingIni => vec![
            (f.app_data.join("RLE"), &["<objectId>", "achievements.ini"]),
            (f.app_data.join("RLE"), &["<objectId>", "Achievements.ini"]),
        ],
        AchievementSource::TextLines => {
            vec![(f.app_data.join(".1911"), &["<objectId>", "achievement"])]
        }
        // game-directory-only sources, file-per-unlock (disabled) and Steam's own cache
        AchievementSource::UserStats
        | AchievementSource::IniStateAndTime
        | AchievementSource::IniHaveAchieved
        | AchievementSource::FilePerUnlock
        | AchievementSource::Steam
        | AchievementSource::UniverseLan
        | AchievementSource::NemirtingasGalaxy
        | AchievementSource::SteamStats
        | AchievementSource::Ff7
        | AchievementSource::Nemirtingas
        | AchievementSource::AlanWake2
        | AchievementSource::EpicIniSections
        | AchievementSource::Terraria
        | AchievementSource::Isaac
        | AchievementSource::RiskOfRain2
        | AchievementSource::GeometryDash
        | AchievementSource::Silksong
        | AchievementSource::AchievementHook => Vec::new(),
    }
}

fn resolve(folder: &Path, location: &[&str], object_id: &str) -> PathBuf {
    location.iter().fold(folder.to_path_buf(), |path, part| {
        path.join(part.replace("<objectId>", object_id))
    })
}

/// The app ids a game's files may be under (Dishonored ships under three).
pub fn alternative_object_ids(object_id: &str) -> Vec<String> {
    if object_id == "205100" {
        return vec!["205100".into(), "217980".into(), "31292".into()];
    }
    vec![object_id.to_string()]
}

/// One game's files in the shared folders.
pub fn find_for_game(object_id: &str, folders: &Folders) -> Vec<AchievementFile> {
    let mut files = Vec::new();
    for source in ACHIEVEMENT_SOURCES {
        for (folder, location) in locations(source, folders) {
            for id in alternative_object_ids(object_id) {
                let path = resolve(&folder, location, &id);
                if path.exists() {
                    files.push(AchievementFile { source, path });
                }
            }
        }
    }
    files
}

/// Every object id with files, by scanning the folders.
pub fn find_all(folders: &Folders) -> HashMap<String, Vec<AchievementFile>> {
    let mut found: HashMap<String, Vec<AchievementFile>> = HashMap::new();
    for source in ACHIEVEMENT_SOURCES {
        for (folder, location) in locations(source, folders) {
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries.flatten() {
                let object_id = entry.file_name().to_string_lossy().to_string();
                let path = resolve(&folder, location, &object_id);
                if path.exists() {
                    found
                        .entry(object_id)
                        .or_default()
                        .push(AchievementFile { source, path });
                }
            }
        }
    }
    found
}

/// The emulator save folders.
pub fn emulator_save_folders(folders: &Folders) -> Vec<PathBuf> {
    locations(AchievementSource::Goldberg, folders)
        .into_iter()
        .map(|(folder, _)| folder)
        .collect()
}

// ---- parsing ------------------------------------------------------------

type Ini = BTreeMap<String, BTreeMap<String, String>>;

/// A file's non-empty lines: UTF-8 without a BOM, split on line breaks.
fn read_lines(path: &Path) -> std::io::Result<Vec<String>> {
    let bytes = std::fs::read(path)?;
    let text = achievement_formats::decode_text(&bytes);
    Ok(text
        .split(['\r', '\n'])
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect())
}

/// An INI file: sections of key = value (the first `=` splits).
pub fn ini_parse(path: &Path) -> std::io::Result<Ini> {
    let mut ini = Ini::new();
    let mut section = String::new();
    for line in read_lines(path)? {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
            section = trimmed[1..trimmed.len() - 1].to_string();
            ini.insert(section.clone(), BTreeMap::new());
            continue;
        }
        let (key, value) = trimmed.split_once('=').unwrap_or((trimmed, ""));
        ini.entry(section.clone())
            .or_default()
            .insert(key.trim().to_string(), value.trim().to_string());
    }
    Ok(ini)
}

/// Seconds as text, in milliseconds (0 when it does not parse).
fn seconds_to_ms(text: &str) -> i64 {
    text.trim()
        .parse::<f64>()
        .map(|s| (s * 1000.0) as i64)
        .unwrap_or(0)
}

/// An unlock time in seconds; 7-digit values are read as millions of seconds.
fn parse_unlock_time(text: &str) -> i64 {
    if text.len() == 7 {
        return text
            .trim()
            .parse::<f64>()
            .map(|s| (s * 1_000_000.0) as i64)
            .unwrap_or(0);
    }
    seconds_to_ms(text)
}

/// Little-endian u32 from a hex string's first four bytes.
fn hex_u32_le(text: &str) -> Option<u32> {
    let bytes: Vec<u8> = (0..text.len() / 2)
        .filter_map(|i| u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok())
        .collect();
    (bytes.len() >= 4).then(|| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// The two section formats (a third uses other keys): a section per achievement, its
/// achieved key 1 when unlocked
fn process_default(ini: &Ini, achieved_key: &str, time_key: &str) -> Vec<Unlock> {
    ini.iter()
        .filter(|(_, values)| values.get(achieved_key).map(String::as_str) == Some("1"))
        .map(|(name, values)| Unlock {
            name: name.clone(),
            unlock_time: values.get(time_key).map(|t| seconds_to_ms(t)).unwrap_or(0),
        })
        .collect()
}

/// `achieved` with `timestamp`, or `Achieved` with `TimeUnlocked`
fn process_ini_achieved(ini: &Ini) -> Vec<Unlock> {
    ini.iter()
        .filter_map(|(name, values)| {
            if values.get("achieved").map(String::as_str) == Some("true") {
                return Some(Unlock {
                    name: name.clone(),
                    unlock_time: values
                        .get("timestamp")
                        .map(|t| seconds_to_ms(t))
                        .unwrap_or(0),
                });
            }
            if values.get("Achieved").map(String::as_str) == Some("true") {
                return Some(Unlock {
                    name: name.clone(),
                    unlock_time: values
                        .get("TimeUnlocked")
                        .map(|t| parse_unlock_time(t))
                        .unwrap_or(0),
                });
            }
            None
        })
        .collect()
}

/// CreamAPI: `achieved = true` with `unlocktime`
fn process_cream_api(ini: &Ini) -> Vec<Unlock> {
    ini.iter()
        .filter(|(_, values)| values.get("achieved").map(String::as_str) == Some("true"))
        .map(|(name, values)| Unlock {
            name: name.clone(),
            unlock_time: values
                .get("unlocktime")
                .map(|t| parse_unlock_time(t))
                .unwrap_or(0),
        })
        .collect()
}

/// `1@…@time` in [Achievements]
fn process_ini_at_separated(ini: &Ini) -> Vec<Unlock> {
    let Some(section) = ini.get("Achievements") else {
        return Vec::new();
    };
    section
        .iter()
        .filter_map(|(name, value)| {
            let parts: Vec<&str> = value.split('@').collect();
            (parts.first() == Some(&"1")).then(|| Unlock {
                name: name.clone(),
                unlock_time: seconds_to_ms(parts.last().copied().unwrap_or("0")),
            })
        })
        .collect()
}

/// [State] "0101" with [Time] as little-endian hex seconds
fn process_ini_state_and_time(ini: &Ini) -> Vec<Unlock> {
    let (Some(state), Some(times)) = (ini.get("State"), ini.get("Time")) else {
        return Vec::new();
    };
    state
        .iter()
        .filter(|(_, v)| v.as_str() == "0101")
        .map(|(name, _)| Unlock {
            name: name.clone(),
            unlock_time: times
                .get(name)
                .and_then(|t| hex_u32_le(t))
                .map(|s| s as i64 * 1000)
                .unwrap_or(0),
        })
        .collect()
}

/// State and Time as little-endian hex; the [Steam] section skipped
fn process_ini_hex_state(ini: &Ini) -> Vec<Unlock> {
    ini.iter()
        .filter(|(name, _)| name.as_str() != "Steam")
        .filter_map(|(name, values)| {
            let state = hex_u32_le(values.get("State")?)?;
            (state == 1).then(|| Unlock {
                name: name.clone(),
                unlock_time: values
                    .get("Time")
                    .and_then(|t| hex_u32_le(t))
                    .map(|s| s as i64 * 1000)
                    .unwrap_or(0),
            })
        })
        .collect()
}

/// UserStats: [ACHIEVEMENTS] "name" = {unlocked = true, time = …}
fn process_user_stats(ini: &Ini) -> Vec<Unlock> {
    let Some(section) = ini.get("ACHIEVEMENTS") else {
        return Vec::new();
    };
    section
        .iter()
        .filter_map(|(name, value)| {
            let lower = value.to_lowercase();
            let unlocked = lower
                .split(|c: char| {
                    !(c.is_alphanumeric() || c == '=' || c == '_' || c.is_whitespace())
                })
                .any(|part| {
                    let mut it = part.splitn(2, '=');
                    it.next().map(str::trim) == Some("unlocked")
                        && it.next().map(str::trim) == Some("true")
                });
            if !unlocked {
                return None;
            }
            // (?:^|[{,\s])time\s*=\s*(\d+)
            let time = lower.split(['{', ',', '}']).find_map(|part| {
                let (key, rest) = part.split_once('=')?;
                (key.trim().rsplit(char::is_whitespace).next() == Some("time"))
                    .then(|| {
                        rest.trim()
                            .chars()
                            .take_while(char::is_ascii_digit)
                            .collect::<String>()
                    })
                    .filter(|digits| !digits.is_empty())
            })?;
            Some(Unlock {
                name: name.replace('"', ""),
                unlock_time: seconds_to_ms(&time),
            })
        })
        .collect()
}

/// Goldberg and the same JSON elsewhere: an object or array with earned + earned_time
pub(crate) fn process_goldberg(json: &Value) -> Vec<Unlock> {
    let earned = |v: &Value| match v.get("earned") {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        _ => false,
    };
    let time = |v: &Value| {
        v.get("earned_time")
            .and_then(Value::as_f64)
            .map(|t| (t * 1000.0) as i64)
            .unwrap_or(0)
    };
    match json {
        Value::Array(items) => items
            .iter()
            .filter(|v| earned(v))
            .map(|v| Unlock {
                name: v
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                unlock_time: time(v),
            })
            .collect(),
        Value::Object(map) => map
            .iter()
            .filter(|(_, v)| earned(v))
            .map(|(name, v)| Unlock {
                name: name.clone(),
                unlock_time: time(v),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Steam's own cache: [["achievements", {data: {vecHighlight}}], …]
fn process_steam_cache(json: &Value) -> Vec<Unlock> {
    let Some(entries) = json.as_array() else {
        return Vec::new();
    };
    let Some(entry) = entries
        .iter()
        .find(|e| e.get(0).and_then(Value::as_str) == Some("achievements"))
    else {
        return Vec::new();
    };
    entry
        .get(1)
        .and_then(|v| v.get("data"))
        .and_then(|v| v.get("vecHighlight"))
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter(|a| a.get("bAchieved").and_then(Value::as_bool) == Some(true))
                .map(|a| Unlock {
                    name: a
                        .get("strID")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    unlock_time: a
                        .get("rtUnlocked")
                        .and_then(Value::as_f64)
                        .map(|t| (t * 1000.0) as i64)
                        .unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `name 1 time` per line
fn process_text_lines(path: &Path) -> std::io::Result<Vec<Unlock>> {
    Ok(read_lines(path)?
        .iter()
        .filter_map(|line| {
            let mut parts = line.split(' ');
            let name = parts.next()?;
            (parts.next() == Some("1")).then(|| Unlock {
                name: name.to_string(),
                unlock_time: seconds_to_ms(parts.next().unwrap_or("0")),
            })
        })
        .collect())
}

/// One file per unlocked achievement, unlocked "now".
fn process_file_per_unlock(path: &Path) -> std::io::Result<Vec<Unlock>> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    Ok(std::fs::read_dir(path)?
        .flatten()
        .map(|e| Unlock {
            name: e.file_name().to_string_lossy().to_string(),
            unlock_time: now,
        })
        .collect())
}

fn json_parse(path: &Path) -> std::io::Result<Value> {
    let bytes = std::fs::read(path)?;
    serde_json::from_slice(&bytes).map_err(std::io::Error::other)
}

static STEAM_LIVE_SINCE: std::sync::OnceLock<i64> = std::sync::OnceLock::new();

pub fn steam_live_since() -> i64 {
    *STEAM_LIVE_SINCE.get_or_init(achievement_formats::now_ms)
}

/// Reads one achievement file. Never fails; unreadable files give nothing.
pub fn parse(path: &Path, source: AchievementSource) -> Vec<Unlock> {
    parse_checked(path, source).unwrap_or_default()
}

pub fn parse_checked(path: &Path, source: AchievementSource) -> Option<Vec<Unlock>> {
    if !path.exists() {
        return Some(Vec::new());
    }
    let parsed: std::io::Result<Option<Vec<Unlock>>> = (|| {
        Ok(Some(match source {
            AchievementSource::IniSections | AchievementSource::PublicIniSections => {
                process_default(&ini_parse(path)?, "Achieved", "UnlockTime")
            }
            AchievementSource::IniHaveAchieved => {
                process_default(&ini_parse(path)?, "HaveAchieved", "HaveAchievedTime")
            }
            AchievementSource::IniAchieved => process_ini_achieved(&ini_parse(path)?),
            AchievementSource::Goldberg | AchievementSource::RemoteEarnedJson => {
                process_goldberg(&json_parse(path)?)
            }
            AchievementSource::UserStats => process_user_stats(&ini_parse(path)?),
            AchievementSource::IniHexState => process_ini_hex_state(&ini_parse(path)?),
            AchievementSource::IniAtSeparated => process_ini_at_separated(&ini_parse(path)?),
            AchievementSource::IniStateAndTime => process_ini_state_and_time(&ini_parse(path)?),
            AchievementSource::CreamApi => process_cream_api(&ini_parse(path)?),
            AchievementSource::FilePerUnlock => process_file_per_unlock(path)?,
            AchievementSource::TextLines => process_text_lines(path)?,
            AchievementSource::Steam => process_steam_cache(&json_parse(path)?),
            AchievementSource::SmartSteamEmu
                if path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("bin")) =>
            {
                let Some(bytes) = achievement_formats::read_stable(path, MAX_FILE_BYTES) else {
                    return Ok(None);
                };
                match achievement_formats::process_stats_bin(&bytes, modified_ms(path)) {
                    Some(list) => list,
                    None => return Ok(None),
                }
            }
            AchievementSource::SmartSteamEmu
            | AchievementSource::RoamingIni
            | AchievementSource::Anadius
            | AchievementSource::UniverseLan => {
                achievement_formats::process_sections(&ini_parse(path)?, modified_ms(path))
            }
            AchievementSource::Terraria
            | AchievementSource::Ff7
            | AchievementSource::AlanWake2
            | AchievementSource::Isaac
            | AchievementSource::RiskOfRain2
            | AchievementSource::GeometryDash
            | AchievementSource::Silksong
            | AchievementSource::AchievementHook => {
                return Ok(crate::achievement_games::parse(source, path));
            }
            AchievementSource::EpicIniSections => {
                achievement_formats::process_epic_ini_sections(&ini_parse(path)?, modified_ms(path))
            }
            AchievementSource::NemirtingasGalaxy => {
                achievement_formats::process_galaxy_json(&json_parse(path)?, modified_ms(path))
            }
            AchievementSource::SteamStats => {
                return Ok(achievement_formats::process_steam_stats(path));
            }
            AchievementSource::Nemirtingas => {
                let Some(bytes) = achievement_formats::read_stable(path, MAX_FILE_BYTES) else {
                    return Ok(None);
                };
                return Ok(achievement_formats::process_nemirtingas_epic(
                    &bytes,
                    achievement_formats::now_ms(),
                ));
            }
        }))
    })();
    let live_only = matches!(
        source,
        AchievementSource::Steam | AchievementSource::SteamStats
    );
    match parsed {
        Ok(Some(list)) => Some(
            list.into_iter()
                .filter(|u| !u.name.trim().is_empty())
                .filter(|u| !live_only || u.unlock_time >= steam_live_since())
                .collect(),
        ),
        Ok(None) => {
            log::warn!(target: "achievements", "Skipping incomplete {source:?} file {}", path.display());
            None
        }
        Err(error) => {
            log::warn!(target: "achievements", "Error parsing {source:?} - {}: {error}", path.display());
            Some(Vec::new())
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::Folders;

    #[test]
    fn the_wine_user_on_macos_is_the_login_before_and_after_the_first_launch() {
        let prefix = std::env::temp_dir().join(format!("hydra-wine-user-{}", uuid::Uuid::new_v4()));
        assert_eq!(Folders::wine_user(&prefix, "ana"), "ana");
        let users = prefix.join("drive_c/users");
        for nobody in ["Public", "Default"] {
            std::fs::create_dir_all(users.join(nobody)).unwrap();
        }
        assert_eq!(Folders::wine_user(&prefix, "ana"), "ana");
        // a home folder that isn't named after the login
        std::fs::create_dir(users.join("ana.souza")).unwrap();
        assert_eq!(Folders::wine_user(&prefix, "ana"), "ana.souza");
        std::fs::create_dir(users.join("ana")).unwrap();
        assert_eq!(Folders::wine_user(&prefix, "ana"), "ana");
        std::fs::remove_dir_all(&prefix).unwrap();
    }
}
