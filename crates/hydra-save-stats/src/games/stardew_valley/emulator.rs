//! Steam achievements kept by crack emulators beside the game: Goldberg
//! (`achievements.json`: `{"<api name>": {"earned", "earned_time"}}`),
//! CODEX/RUNE (`achievements.ini`: `[<api name>]` with `Achieved` and
//! `UnlockTime`) and OnlineFix (`Stats/Achievements.ini`: `achieved` and
//! `timestamp`). Stardew's Steam api names are the `Data/Achievements` keys
//! plus `a0` and `Achievement_*` for the Steam-only ones; the latter are
//! named from the api name.

use serde::Serialize;
use serde_json::Value;

use super::tables;
use crate::SaveFile;

const MAX_FILE_BYTES: u64 = 256 * 1024;
const MAX_ENTRIES: usize = 256;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorAchievements {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["goldberg", "codex", "onlinefix"])))]
    pub source: &'static str,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = 256)))]
    pub earned_count: u32,
    /// Every achievement the file lists.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub achievements: Vec<EmulatorAchievement>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorAchievement {
    /// Steam api name.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub name: Option<String>,
    pub earned: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub earned_at_ms: Option<i64>,
    /// CODEX `CurProgress` / `MaxProgress` for counted achievements.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_progress: Option<i64>,
}

/// The emulator file with the most earned achievements.
pub fn read(files: &[SaveFile]) -> Option<EmulatorAchievements> {
    files
        .iter()
        .filter(|file| file.size <= MAX_FILE_BYTES)
        .filter_map(|file| {
            let name = file.file_name().to_ascii_lowercase();
            let raw = file.raw_path.to_ascii_lowercase();
            let source = if name == "achievements.json" && raw.contains("goldberg") {
                "goldberg"
            } else if name == "achievements.ini" && raw.contains("onlinefix") {
                "onlinefix"
            } else if name == "achievements.ini" {
                "codex"
            } else {
                return None;
            };
            let bytes = file.read().ok()?;
            let text = String::from_utf8_lossy(crate::bytes::strip_bom(&bytes)).into_owned();
            let achievements = if source == "goldberg" {
                read_goldberg(&text)?
            } else {
                read_ini(&text)
            };
            // An empty file (`[SteamAchievements] Count=0`) says nothing.
            if achievements.is_empty() {
                return None;
            }
            Some(EmulatorAchievements {
                source,
                file: file.relative_path.clone(),
                earned_count: achievements.iter().filter(|a| a.earned).count() as u32,
                achievements,
            })
        })
        .max_by_key(|found| (found.earned_count, found.achievements.len()))
}

fn named(id: &str) -> Option<String> {
    if let Ok(number) = id.parse::<i32>() {
        return tables::ACHIEVEMENTS
            .iter()
            .find(|(key, _)| *key == number)
            .map(|(_, name)| (*name).to_owned());
    }
    // `Achievement_FullHouse` becomes `full_house`.
    let words = id.strip_prefix("Achievement_")?;
    let mut name = String::new();
    for ch in words.chars().take(64) {
        if ch.is_ascii_uppercase() && !name.is_empty() {
            name.push('_');
        }
        if ch.is_ascii_alphanumeric() {
            name.push(ch.to_ascii_lowercase());
        }
    }
    (!name.is_empty()).then_some(name)
}

fn unix_seconds_to_ms(seconds: i64) -> Option<i64> {
    (seconds > 0).then(|| seconds.saturating_mul(1000))
}

fn read_goldberg(text: &str) -> Option<Vec<EmulatorAchievement>> {
    let value: Value = serde_json::from_str(text).ok()?;
    let map = value.as_object()?;
    Some(
        map.iter()
            .take(MAX_ENTRIES)
            .filter(|(id, _)| !id.is_empty() && id.len() <= 128)
            .map(|(id, entry)| EmulatorAchievement {
                id: id.clone(),
                name: named(id),
                earned: entry
                    .get("earned")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                earned_at_ms: entry
                    .get("earned_time")
                    .and_then(Value::as_i64)
                    .and_then(unix_seconds_to_ms),
                progress: None,
                max_progress: None,
            })
            .collect(),
    )
}

/// `[section]` blocks of `key=value` lines; one block per achievement.
fn read_ini(text: &str) -> Vec<EmulatorAchievement> {
    let mut out: Vec<EmulatorAchievement> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(section) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if out.len() >= MAX_ENTRIES {
                break;
            }
            let id = section.trim();
            // Section headers that are not achievements (`SteamAchievements`).
            if id.is_empty() || id.len() > 128 || id.eq_ignore_ascii_case("SteamAchievements") {
                continue;
            }
            out.push(EmulatorAchievement {
                id: id.to_owned(),
                name: named(id),
                earned: false,
                earned_at_ms: None,
                progress: None,
                max_progress: None,
            });
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Some(current) = out.last_mut() else {
            continue;
        };
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "achieved" => current.earned = matches!(value, "1" | "true" | "True"),
            "unlocktime" | "timestamp" => {
                current.earned_at_ms = value.parse::<i64>().ok().and_then(unix_seconds_to_ms);
            }
            "curprogress" => current.progress = value.parse().ok(),
            "maxprogress" => current.max_progress = value.parse().ok(),
            _ => {}
        }
    }
    out
}
