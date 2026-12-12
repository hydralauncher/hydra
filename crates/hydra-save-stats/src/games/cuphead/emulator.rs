//! Steam stats and achievements that Steam emulators keep in their own folders.
//! A real Steam install keeps both on Steam's servers, so only emulator
//! installs have these files, and nothing stops the player from editing them.
//!
//! CODEX and RUNE (`Documents/Steam/CODEX/268910`, `.../RUNE/268910`):
//! `stats.ini` has `[UserStats]` with `ApiName=value`, and `achievements.ini`
//! has one `[ApiName]` section per achievement (`Achieved`, `CurProgress`,
//! `MaxProgress`, `UnlockTime` in Unix seconds) plus a `[SteamAchievements]`
//! index. Goldberg (`AppData/Roaming/Goldberg SteamEmu Saves/268910`):
//! `stats/<api name lower-cased>` holds one 4-byte little-endian value (int32,
//! float32 for `HangTime`), and `achievements.json` maps each API name to
//! `{ "earned", "earned_time" }`.
//!
//! The game sets four Steam stats (decompiled `Level`, `LevelPlayerMotor`,
//! `PlayerStatsManager` and `OnlineInterfaceSteam`; its string stats are
//! no-ops on Steam):
//! - `Parries`: +1 per parry, over every slot.
//! - `HangTime`: seconds in the air, set whenever a landing beats the longest
//!   air time so far in the current level. So it holds the longest hang of the
//!   last level played, not the best ever.
//! - `ARanks` and `BossesDefeatedNormal`: recounted from the current slot after
//!   every level won.
//!
//! Only these files are opened, by exact name. The emulators' id and settings
//! files are never read.

use serde::Serialize;
use serde_json::Value;

use super::{MAX_TIME_SECONDS, Slot, tables};
use crate::SaveFile;

const MAX_TEXT_BYTES: u64 = 64 * 1024;
const MAX_FOLDERS: usize = 4;
const MAX_ACHIEVEMENTS: usize = 64;
const MAX_ID_LEN: usize = 64;
/// Goldberg's stat file names: the API names lower-cased.
const STAT_FILES: [&str; 4] = ["parries", "hangtime", "aranks", "bossesdefeatednormal"];

/// One emulator folder of the snapshot.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorFolder {
    /// Which emulator wrote it, from the folder name.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["codex", "rune", "goldberg", "other"])))]
    pub emulator: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<EmulatorStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub achievements: Option<EmulatorAchievements>,
}

/// The game's Steam stats as the emulator stored them.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorStats {
    /// `stats.ini`, or the `stats/<name>` files.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(min = 1, max = 5), inner(length(min = 1, max = 512)))
    )]
    pub files: Vec<String>,
    /// Steam stat `Parries`: every parry ever made, over all slots.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub parries: Option<i64>,
    /// Steam stat `HangTime` in milliseconds: the longest time in the air in
    /// the last level played.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 86400000)))]
    pub hang_time_ms: Option<u64>,
    /// Steam stat `ARanks`: Isle I-III bosses, King Dice, the Devil and the
    /// six run 'n guns with A- or better in the slot last won in, 0 to 25.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 25)))]
    pub a_ranks: Option<i64>,
    /// Steam stat `BossesDefeatedNormal`: Isle I-III bosses beaten on Regular
    /// or Expert in the slot last won in, 0 to 17.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 17)))]
    pub bosses_defeated_normal: Option<i64>,
    /// A slot of this snapshot has the same `ARanks` and
    /// `BossesDefeatedNormal` (its `aRankOrBetter` and `soulContracts`), as
    /// after a win in that slot. Absent unless both stats are present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matches_slot: Option<bool>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorAchievements {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// The game's achievements marked earned, out of 42.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 42)))]
    pub earned: u32,
    /// Every achievement the file lists, in Steam's order, unknown ids last.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub entries: Vec<EmulatorAchievement>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorAchievement {
    /// Steam API name, as the file has it.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    pub id: String,
    /// The Steam title in snake_case, for the game's 42 achievements.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["taking_names", "a_walk_in_the_park", "a_day_at_the_fair", "a_trip_downtown", "casino_night", "swing_you_sinner", "selling_out", "put_on_a_show", "sheriff", "boss", "mayor", "king", "souls_saved", "beat_the_devil_at_his_own_game", "butter_and_egg_man", "cutting_corners", "ceramic_strike", "porcelain_power", "bravo_zulu_p_26", "magician_lord", "perfect_run", "coffers_full", "bouncing_ball", "parry_persistance", "parry_performance", "rolling_sixes", "high_roller", "pacifist", "a_vacation_in_the_wilds", "ranger", "alive_and_kicking", "decadent", "the_golden_touch", "the_latest_sensation", "checkmate", "a_kings_admiration", "compliments_to_the_chef", "cooked_to_perfection", "the_high_hat", "hearty", "a_horrible_night_to_have_a_curse", "paladin"])))]
    pub name: Option<&'static str>,
    /// Came with The Delicious Last Course.
    pub dlc: bool,
    pub earned: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub earned_at_ms: Option<i64>,
    /// Counted achievements only (the two parry ones): progress and goal.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub progress: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100)))]
    pub max_progress: Option<i64>,
}

/// Files of one emulator folder.
struct Folder<'a> {
    key: String,
    emulator: &'static str,
    stats_ini: Option<&'a SaveFile>,
    stat_files: Vec<(&'static str, &'a SaveFile)>,
    achievements: Option<(&'a SaveFile, bool)>,
}

pub fn read(files: &[SaveFile], slots: &[Slot]) -> Vec<EmulatorFolder> {
    let mut folders: Vec<Folder> = Vec::new();
    for file in files {
        let name = file.file_name().to_ascii_lowercase();
        let dir = file.parent_dir().to_ascii_lowercase();
        let in_stats_dir = dir.rsplit('/').next() == Some("stats");
        let stat = STAT_FILES
            .iter()
            .find(|stat| in_stats_dir && **stat == name)
            .copied();
        // Group by the emulator folder: the stat files sit one level down.
        let base = if stat.is_some() {
            dir.strip_suffix("stats")
                .unwrap_or("")
                .trim_end_matches('/')
        } else if matches!(
            name.as_str(),
            "stats.ini" | "achievements.ini" | "achievements.json"
        ) {
            dir.as_str()
        } else {
            continue;
        };
        let key = format!("{}|{}", file.raw_path, base);
        let index = match folders.iter().position(|folder| folder.key == key) {
            Some(index) => index,
            None => {
                if folders.len() >= MAX_FOLDERS {
                    continue;
                }
                folders.push(Folder {
                    emulator: emulator_of(&file.raw_path, &file.relative_path),
                    key,
                    stats_ini: None,
                    stat_files: Vec::new(),
                    achievements: None,
                });
                folders.len() - 1
            }
        };
        let Some(folder) = folders.get_mut(index) else {
            continue;
        };
        match (name.as_str(), stat) {
            (_, Some(stat)) => folder.stat_files.push((stat, file)),
            ("stats.ini", _) => folder.stats_ini = Some(file),
            ("achievements.ini", _) => folder.achievements = Some((file, false)),
            // Goldberg keeps its list in JSON; an ini in the same folder wins.
            ("achievements.json", _) if folder.achievements.is_none() => {
                folder.achievements = Some((file, true));
            }
            _ => {}
        }
    }
    let mut out: Vec<EmulatorFolder> = folders
        .into_iter()
        .filter_map(|folder| {
            let stats = read_stats(&folder, slots);
            let achievements = folder
                .achievements
                .and_then(|(file, json)| read_achievements(file, json));
            (stats.is_some() || achievements.is_some()).then_some(EmulatorFolder {
                emulator: folder.emulator,
                stats,
                achievements,
            })
        })
        .collect();
    out.sort_by_key(|folder| folder.emulator);
    out
}

/// The emulator from a folder segment of the save location.
fn emulator_of(raw_path: &str, relative_path: &str) -> &'static str {
    let segments = || raw_path.split('/').chain(relative_path.split('/'));
    let has = |name: &str| segments().any(|segment| segment.eq_ignore_ascii_case(name));
    if has("codex") {
        "codex"
    } else if has("rune") {
        "rune"
    } else if segments().any(|segment| {
        let segment = segment.to_ascii_lowercase();
        segment.contains("goldberg") || segment == "gse saves"
    }) {
        "goldberg"
    } else {
        "other"
    }
}

fn read_text(file: &SaveFile) -> Option<String> {
    if file.size > MAX_TEXT_BYTES {
        return None;
    }
    let bytes = file.read_prefix(MAX_TEXT_BYTES).ok()?;
    Some(String::from_utf8_lossy(crate::bytes::strip_bom(&bytes)).into_owned())
}

#[derive(Default)]
struct StatValues {
    parries: Option<i64>,
    hang_time_ms: Option<u64>,
    a_ranks: Option<i64>,
    bosses_defeated_normal: Option<i64>,
}

impl StatValues {
    fn any(&self) -> bool {
        self.parries.is_some()
            || self.hang_time_ms.is_some()
            || self.a_ranks.is_some()
            || self.bosses_defeated_normal.is_some()
    }
}

fn read_stats(folder: &Folder, slots: &[Slot]) -> Option<EmulatorStats> {
    let mut values = StatValues::default();
    let mut files = Vec::new();
    if let Some(file) = folder.stats_ini
        && let Some(text) = read_text(file)
    {
        for line in text.lines().take(1024) {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim().to_ascii_lowercase().as_str() {
                "parries" => values.parries = ini_int(value),
                "hangtime" => values.hang_time_ms = value.parse().ok().and_then(seconds_to_ms),
                "aranks" => values.a_ranks = ini_int(value),
                "bossesdefeatednormal" => values.bosses_defeated_normal = ini_int(value),
                _ => continue,
            }
        }
        if values.any() {
            files.push(file.relative_path.clone());
        }
    }
    for (stat, file) in &folder.stat_files {
        let Some(bytes) = file.read_prefix(8).ok().filter(|bytes| bytes.len() == 4) else {
            continue;
        };
        // The ini wins when a folder somehow has both.
        let read = match *stat {
            "parries" if values.parries.is_none() => {
                values.parries = crate::bytes::i32_le(&bytes, 0).map(i64::from);
                true
            }
            "hangtime" if values.hang_time_ms.is_none() => {
                values.hang_time_ms = crate::bytes::f32_le(&bytes, 0)
                    .map(f64::from)
                    .and_then(seconds_to_ms);
                true
            }
            "aranks" if values.a_ranks.is_none() => {
                values.a_ranks = crate::bytes::i32_le(&bytes, 0).map(i64::from);
                true
            }
            "bossesdefeatednormal" if values.bosses_defeated_normal.is_none() => {
                values.bosses_defeated_normal = crate::bytes::i32_le(&bytes, 0).map(i64::from);
                true
            }
            _ => false,
        };
        if read && !files.contains(&file.relative_path) {
            files.push(file.relative_path.clone());
        }
    }
    if !values.any() {
        return None;
    }
    files.sort();
    let matches_slot =
        values
            .a_ranks
            .zip(values.bosses_defeated_normal)
            .map(|(a_ranks, bosses)| {
                slots.iter().any(|slot| {
                    i64::from(slot.progress.a_rank_or_better) == a_ranks
                        && i64::from(slot.progress.soul_contracts) == bosses
                })
            });
    Some(EmulatorStats {
        files,
        parries: values.parries,
        hang_time_ms: values.hang_time_ms,
        a_ranks: values.a_ranks,
        bosses_defeated_normal: values.bosses_defeated_normal,
        matches_slot,
    })
}

/// An int stat; some emulators write ints as `12.000000`.
fn ini_int(value: &str) -> Option<i64> {
    value.parse::<i64>().ok().or_else(|| {
        let float = value.parse::<f64>().ok()?;
        (float.is_finite() && float.fract() == 0.0 && float.abs() <= 1.0e15).then_some(float as i64)
    })
}

fn seconds_to_ms(seconds: f64) -> Option<u64> {
    (seconds.is_finite() && (0.0..=MAX_TIME_SECONDS).contains(&seconds))
        .then(|| (seconds * 1000.0).round() as u64)
}

/// Unix seconds to milliseconds; 0 means "no time recorded".
fn unix_ms(seconds: i64) -> Option<i64> {
    (seconds > 0 && seconds < 8_640_000_000_000).then(|| seconds * 1000)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn new_entry(id: &str) -> EmulatorAchievement {
    let known = tables::ACHIEVEMENTS.iter().find(|(api, _, _)| *api == id);
    EmulatorAchievement {
        id: id.to_owned(),
        name: known.map(|(_, name, _)| *name),
        dlc: known.is_some_and(|(_, _, dlc)| *dlc),
        earned: false,
        earned_at_ms: None,
        progress: None,
        max_progress: None,
    }
}

fn read_achievements(file: &SaveFile, json: bool) -> Option<EmulatorAchievements> {
    let text = read_text(file)?;
    let mut entries = if json {
        read_json(&text)?
    } else {
        read_ini(&text)
    };
    entries.sort_by(|a, b| {
        let rank = |entry: &EmulatorAchievement| {
            tables::ACHIEVEMENTS
                .iter()
                .position(|(api, _, _)| *api == entry.id)
                .unwrap_or(usize::MAX)
        };
        rank(a).cmp(&rank(b)).then_with(|| a.id.cmp(&b.id))
    });
    let earned = entries
        .iter()
        .filter(|entry| entry.earned && entry.name.is_some())
        .count();
    Some(EmulatorAchievements {
        file: file.relative_path.clone(),
        earned: u32::try_from(earned).unwrap_or(u32::MAX),
        entries,
    })
}

/// `[ApiName]` sections of `key=value` lines. A repeated section updates the
/// first one.
fn read_ini(text: &str) -> Vec<EmulatorAchievement> {
    let mut entries: Vec<EmulatorAchievement> = Vec::new();
    let mut current: Option<usize> = None;
    let mut max_progress: Vec<Option<i64>> = Vec::new();
    for line in text.lines().take(4096) {
        let line = line.trim();
        if let Some(section) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let id = section.trim();
            current = None;
            // `[SteamAchievements]` is the emulator's own index, not an achievement.
            if !valid_id(id) || id.eq_ignore_ascii_case("SteamAchievements") {
                continue;
            }
            current = entries.iter().position(|entry| entry.id == id);
            if current.is_none() && entries.len() < MAX_ACHIEVEMENTS {
                entries.push(new_entry(id));
                max_progress.push(None);
                current = Some(entries.len() - 1);
            }
            continue;
        }
        let (Some(index), Some((key, value))) = (current, line.split_once('=')) else {
            continue;
        };
        let (Some(entry), Some(max)) = (entries.get_mut(index), max_progress.get_mut(index)) else {
            continue;
        };
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "achieved" => entry.earned = matches!(value, "1" | "true" | "True"),
            "unlocktime" => entry.earned_at_ms = value.parse().ok().and_then(unix_ms),
            "curprogress" => entry.progress = value.parse().ok(),
            "maxprogress" => *max = value.parse().ok(),
            _ => {}
        }
    }
    for (entry, max) in entries.iter_mut().zip(max_progress) {
        set_progress(entry, max);
    }
    entries
}

/// Progress only means something on counted achievements (goal above 0).
fn set_progress(entry: &mut EmulatorAchievement, max: Option<i64>) {
    match max.filter(|max| *max > 0) {
        Some(max) => entry.max_progress = Some(max),
        None => entry.progress = None,
    }
}

fn read_json(text: &str) -> Option<Vec<EmulatorAchievement>> {
    let value: Value = serde_json::from_str(text).ok()?;
    Some(
        value
            .as_object()?
            .iter()
            .filter(|(id, _)| valid_id(id))
            .take(MAX_ACHIEVEMENTS)
            .map(|(id, item)| {
                let mut entry = new_entry(id);
                entry.earned = item.get("earned").and_then(Value::as_bool) == Some(true);
                entry.earned_at_ms = item
                    .get("earned_time")
                    .and_then(Value::as_i64)
                    .and_then(unix_ms);
                entry.progress = item.get("progress").and_then(Value::as_i64);
                let max = item.get("max_progress").and_then(Value::as_i64);
                set_progress(&mut entry, max);
                entry
            })
            .collect(),
    )
}
