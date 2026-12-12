//! Steam achievements and stats as Steam emulators keep them next to the game's own files.
//! The game reports progress (`<achievement>-progress` stats) and unlocks through the Steam
//! API; these files are the emulator's record of those calls:
//! - Goldberg / GSE: `achievements.json` (`{ "<id>": { "earned", "earned_time", "progress",
//!   "max_progress" } }`) and `stats/<name>`, each a 4-byte little-endian integer.
//! - RUNE: `achievements.ini` (`[<id>]` with `Achieved`, `CurProgress`, `MaxProgress`,
//!   `UnlockTime`) and `stats.ini` (`[UserStats]`, `name=value`).
//! - OnlineFix: `Stats/Achievements.ini` (`[<id>]` with `achieved`, `timestamp`) and
//!   `Stats/Stats.ini` (`[Stats]`, `name=value`).
//!
//! Formats read from the corpus files themselves.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::SaveFile;

/// Steam lists 114 achievements for the game (2026); the emulators list 82 to 106.
const MAX_ACHIEVEMENTS: usize = 1024;
const MAX_STATS: usize = 1024;
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SteamAchievements {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["goldberg", "gse", "rune", "online_fix"])))]
    pub source: &'static str,
    /// The achievements file, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: Option<String>,
    /// Achievements the file lists, earned or not.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub listed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub earned: u32,
    /// Earned achievements and those with progress.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub achievements: Vec<Achievement>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub stats: Vec<Stat>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    /// Steam API name (`ib_visit_cities`).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,96}$"))
    )]
    pub id: String,
    pub earned: bool,
    /// Unix seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295i64)))]
    pub earned_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_progress: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stat {
    /// Stat name (`ib_visit_cities-progress`).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,96}$"))
    )]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648i64, max = 4_294_967_295i64)))]
    pub value: i64,
}

fn valid_id(id: &str) -> bool {
    (1..=96).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

#[derive(Default)]
struct Set<'a> {
    achievements: Option<&'a SaveFile>,
    stats_ini: Option<&'a SaveFile>,
    stat_files: Vec<&'a SaveFile>,
}

fn source(raw_path: &str) -> Option<&'static str> {
    if raw_path.contains("Goldberg SteamEmu Saves") {
        Some("goldberg")
    } else if raw_path.contains("GSE Saves") {
        Some("gse")
    } else if raw_path.contains("/RUNE/") || raw_path.ends_with("/RUNE") {
        Some("rune")
    } else if raw_path.contains("OnlineFix") {
        Some("online_fix")
    } else {
        None
    }
}

pub fn read(files: &[SaveFile]) -> Vec<SteamAchievements> {
    let mut sets: BTreeMap<(&'static str, &str), Set> = BTreeMap::new();
    for file in files {
        let Some(source) = source(&file.raw_path) else {
            continue;
        };
        let path = file.relative_path.as_str();
        let lower = path.to_ascii_lowercase();
        let set = sets.entry((source, file.raw_path.as_str())).or_default();
        match lower.as_str() {
            "achievements.json" | "achievements.ini" | "stats/achievements.ini" => {
                set.achievements = Some(file);
            }
            "stats.ini" | "stats/stats.ini" => set.stats_ini = Some(file),
            _ if lower.starts_with("stats/") && file.size == 4 => set.stat_files.push(file),
            _ => {}
        }
    }
    sets.into_iter()
        .filter_map(|((source, _), set)| read_set(source, &set))
        .take(8)
        .collect()
}

fn read_text(file: &SaveFile) -> Option<String> {
    let bytes = file.read_prefix(MAX_FILE_BYTES).ok()?;
    Some(String::from_utf8_lossy(crate::bytes::strip_bom(&bytes)).into_owned())
}

fn read_set(source: &'static str, set: &Set) -> Option<SteamAchievements> {
    let mut listed = Vec::new();
    if let Some(file) = set.achievements {
        let text = read_text(file)?;
        listed = if file.relative_path.ends_with(".json") {
            from_json(&text)
        } else {
            from_ini(&text)
        };
    }
    let mut stats: Vec<Stat> = Vec::new();
    if let Some(text) = set.stats_ini.and_then(read_text) {
        stats.extend(ini_sections(&text).into_iter().flat_map(|(_, pairs)| {
            pairs.into_iter().filter_map(|(key, value)| {
                Some(Stat {
                    id: key,
                    value: value.trim().parse().ok()?,
                })
            })
        }));
    }
    for file in &set.stat_files {
        let Some(name) = file.relative_path.rsplit('/').next() else {
            continue;
        };
        let Ok(bytes) = file.read_prefix(4) else {
            continue;
        };
        if let Some(value) = crate::bytes::i32_le(&bytes, 0) {
            stats.push(Stat {
                id: name.to_owned(),
                value: i64::from(value),
            });
        }
    }
    stats.retain(|stat| {
        valid_id(&stat.id) && (i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(&stat.value)
    });
    stats.sort_by(|a, b| a.id.cmp(&b.id));
    stats.dedup_by(|a, b| a.id == b.id);
    stats.truncate(MAX_STATS);
    if set.achievements.is_none() && stats.is_empty() {
        return None;
    }
    listed.retain(|achievement| valid_id(&achievement.id));
    listed.truncate(MAX_ACHIEVEMENTS);
    let earned = listed.iter().filter(|entry| entry.earned).count() as u32;
    let total = listed.len() as u32;
    let achievements = listed
        .into_iter()
        .filter(|entry| entry.earned || entry.progress.is_some_and(|progress| progress > 0))
        .collect();
    Some(SteamAchievements {
        source,
        file: set.achievements.map(|file| file.relative_path.clone()),
        listed: total,
        earned,
        achievements,
        stats,
    })
}

fn from_json(text: &str) -> Vec<Achievement> {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    map.into_iter()
        .take(MAX_ACHIEVEMENTS)
        .map(|(id, entry)| {
            let number = |key: &str| entry.get(key).and_then(serde_json::Value::as_u64);
            let earned = entry
                .get("earned")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            Achievement {
                id,
                earned,
                earned_at: number("earned_time")
                    .filter(|time| (1..=u64::from(u32::MAX)).contains(time))
                    .and_then(|time| i64::try_from(time).ok()),
                progress: number("progress").and_then(|value| u32::try_from(value).ok()),
                max_progress: number("max_progress").and_then(|value| u32::try_from(value).ok()),
            }
        })
        .collect()
}

/// `[section]` and `key=value` lines, in file order.
fn ini_sections(text: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            if sections.len() >= MAX_ACHIEVEMENTS * 2 {
                break;
            }
            sections.push((name.trim().to_owned(), Vec::new()));
        } else if let Some((key, value)) = line.split_once('=')
            && let Some((_, pairs)) = sections.last_mut()
            && pairs.len() < MAX_STATS
        {
            pairs.push((key.trim().to_owned(), value.trim().to_owned()));
        }
    }
    sections
}

/// RUNE and OnlineFix: one section per achievement; RUNE adds a `[SteamAchievements]` index.
fn from_ini(text: &str) -> Vec<Achievement> {
    ini_sections(text)
        .into_iter()
        .filter(|(name, _)| name != "SteamAchievements")
        .map(|(id, pairs)| {
            let get = |key: &str| {
                pairs
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(key))
                    .map(|(_, value)| value.as_str())
            };
            let number = |key: &str| get(key).and_then(|value| value.parse::<u64>().ok());
            let earned = matches!(get("achieved"), Some("1" | "true"));
            Achievement {
                id,
                earned,
                earned_at: number("UnlockTime")
                    .or_else(|| number("timestamp"))
                    .filter(|time| (1..=u64::from(u32::MAX)).contains(time))
                    .and_then(|time| i64::try_from(time).ok()),
                progress: number("CurProgress").and_then(|value| u32::try_from(value).ok()),
                max_progress: number("MaxProgress")
                    .filter(|value| *value > 0)
                    .and_then(|value| u32::try_from(value).ok()),
            }
        })
        .collect()
}
