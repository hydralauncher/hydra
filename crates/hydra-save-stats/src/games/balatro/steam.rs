//! Steam achievement state stored next to the game by Steam API replacements:
//! `achievements.ini` (`[BAL_01]` sections with `Achieved=` and
//! `UnlockTime=` in Unix seconds) and `achievements.json` (`{"BAL_01":
//! {"earned": true, "earned_time": <Unix seconds>}}`). The ids are Steam's
//! API names; the game's own record is `settings.jkr`'s
//! `ACHIEVEMENTS_EARNED`.

use serde::Serialize;

use super::{Source, tables};

const MAX_ACHIEVEMENTS: usize = 256;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SteamAchievements {
    #[serde(flatten)]
    pub source: Source,
    /// Achievements marked earned, sorted by id.
    #[cfg_attr(feature = "schemas", schemars(length(max = 31)))]
    pub unlocked: Vec<SteamAchievement>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SteamAchievement {
    /// Steam API name, `BAL_01` ...
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub id: String,
    /// The game's id for it (`ante_up` ...), when `id` is `BAL_01`..`BAL_31`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub achievement: Option<&'static str>,
    /// `Ante Up!` ... `Completionist++`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub unlocked_at_ms: Option<i64>,
}

pub fn read_ini(source: Source, text: &[u8]) -> Option<SteamAchievements> {
    let text = String::from_utf8_lossy(text);
    let mut unlocked = Vec::new();
    let mut section: Option<Section> = None;
    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            finish(section.take(), &mut unlocked);
            if unlocked.len() >= MAX_ACHIEVEMENTS {
                break;
            }
            section = valid_id(name).then(|| (name.to_owned(), false, None));
        } else if let (Some(current), Some((key, value))) = (section.as_mut(), line.split_once('='))
        {
            match key.trim() {
                "Achieved" => current.1 = value.trim() == "1",
                "UnlockTime" => current.2 = unix_ms(value.trim().parse().ok()),
                _ => {}
            }
        }
    }
    finish(section, &mut unlocked);
    if unlocked.is_empty() && !text.contains('[') {
        return None;
    }
    unlocked.sort_by(|a, b| a.id.cmp(&b.id));
    Some(SteamAchievements { source, unlocked })
}

/// An `[id]` section being read: id, `Achieved=1`, unlock time.
type Section = (String, bool, Option<i64>);

fn finish(section: Option<Section>, list: &mut Vec<SteamAchievement>) {
    if let Some((id, true, time)) = section {
        let achievement = tables::achievement_for_steam(&id);
        list.push(SteamAchievement {
            achievement,
            name: achievement.and_then(tables::achievement_name),
            id,
            unlocked_at_ms: time,
        });
    }
}

pub fn read_json(source: Source, text: &[u8]) -> Option<SteamAchievements> {
    let value: serde_json::Value = serde_json::from_slice(text).ok()?;
    let mut unlocked: Vec<SteamAchievement> = value
        .as_object()?
        .iter()
        .filter(|(id, entry)| valid_id(id) && entry["earned"].as_bool() == Some(true))
        .take(MAX_ACHIEVEMENTS)
        .map(|(id, entry)| {
            let achievement = tables::achievement_for_steam(id);
            SteamAchievement {
                achievement,
                name: achievement.and_then(tables::achievement_name),
                id: id.clone(),
                unlocked_at_ms: unix_ms(entry["earned_time"].as_i64()),
            }
        })
        .collect();
    unlocked.sort_by(|a, b| a.id.cmp(&b.id));
    Some(SteamAchievements { source, unlocked })
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Unix seconds to milliseconds; 0 means "no time recorded".
fn unix_ms(seconds: Option<i64>) -> Option<i64> {
    seconds
        .filter(|seconds| *seconds > 0 && *seconds < 8_640_000_000_000)
        .map(|seconds| seconds * 1000)
}
