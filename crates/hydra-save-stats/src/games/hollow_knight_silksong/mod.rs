//! Hollow Knight: Silksong (Steam 1030300).
//!
//! The game saves to `%UserProfile%/AppData/LocalLow/Team Cherry/Hollow Knight
//! Silksong/<account>/`, where `<account>` is the Steam id, another store's
//! user id, or `default`. Each folder holds:
//! - `user1.dat` to `user4.dat`, the four profiles;
//! - `userN.dat.bak1`, the copy taken just before each save;
//! - `userN_<version>.dat`, the copy taken at the first save after a game update;
//! - `Restore_PointsN/restoreDataM.dat` and `NODELrestoreDataM.dat` (M 1 to
//!   99), the auto saves the "Restore" menu lists; `NODEL` ones are act starts
//!   the game never rotates out;
//! - `shared.dat`, achievements and account-wide unlocks.
//!
//! Every `.dat` is the Team Cherry container (`formats::team_cherry`). Profiles
//! hold `{ playerData, sceneData }` as Unity `JsonUtility` JSON. A restore
//! point holds `{ data, date, version, number, identifier }`, where `data` is
//! base64 of a second container with `{ saveGameData, date, version,
//! autoSaveName }`. `shared.dat` holds `{ pairs: [{ Key, Value }] }`. No file
//! carries a checksum.
//!
//! Steam emulators leave `achievements.ini` and `stats.ini` (RUNE) or
//! `Stats/Achievements.ini` and `Stats/Stats.ini` (OnlineFix); those are read
//! too. `AppConfig.ini`, `Player.log` and `steam_autocloud.vdf` hold no
//! progress and are skipped.
//!
//! Sources (facts only, no code copied):
//! - github.com/Br3zzly/silksong-completionist (MIT): container key and
//!   layout, the completion checklists, tool colours.
//! - Decompiled game classes in github.com/CardiaDarkhill/LegacyoftheAbyss
//!   (no license): `PlayerData.CountGameCompletion`, `Gameplay` currency
//!   caps, `AutoSaveName`, `GlobalEnums`, `PlayerStory`, `RestorePointData`.
//! - github.com/hkviz/hkviz-web (no license): game data dumps for journal
//!   kill targets, quest types and enum values.
//! - The Silksong wiki page "Save Data (Silksong)" (CC BY-SA, facts only):
//!   file layout and `shared.dat` keys.

mod doc;
mod player;
mod tables;

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use crate::formats::team_cherry;
use crate::{Game, SaveFile};
use doc::{
    Backup, Counter, Document, EmulatorAchievement, EmulatorStats, RestorePoint, Shared, Slot,
    SlotSource,
};
use player::{FileInfo, Save};

pub const GAME: Game = Game {
    slug: "hollow-knight-silksong",
    contract_version: 1,
    steam_app_ids: &["1030300"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Finished profiles are about 400 KiB and auto saves under 1 MiB.
const MAX_SAVE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_INI_BYTES: u64 = 256 * 1024;
/// All auto saves of a snapshot together; past this they are skipped.
const RESTORE_POINT_BUDGET: u64 = 512 * 1024 * 1024;
const MAX_ROOTS: usize = 8;
const MAX_PROFILES: u32 = 4;
/// The game numbers auto saves 1 to 99, in two series (`NODEL` and not).
const MAX_RESTORE_NUMBER: u32 = 99;
const MAX_RESTORE_POINTS: usize = 198;
const MAX_BACKUPS: usize = 16;
const MAX_INI_LINES: usize = 10_000;
/// Play time is a float the game rounds on display; allow a second of slack
/// when comparing copies.
const PLAY_TIME_SLACK: u64 = 1;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Main,
    Backup,
    VersionBackup,
    RestorePoint { number: u32, permanent: bool },
}

struct ProfileFile<'a> {
    file: &'a SaveFile,
    kind: Kind,
}

#[derive(Default)]
struct RootFiles<'a> {
    profiles: BTreeMap<u32, Vec<ProfileFile<'a>>>,
    shared: Option<&'a SaveFile>,
}

fn parse(files: &[SaveFile]) -> Option<Value> {
    let mut roots: BTreeMap<(&str, &str), RootFiles> = BTreeMap::new();
    let mut emulator: BTreeMap<(&str, &str), Vec<&SaveFile>> = BTreeMap::new();
    for file in files {
        let name = file.file_name();
        let lower = name.to_ascii_lowercase();
        if lower == "achievements.ini" || lower == "stats.ini" {
            emulator
                .entry((file.raw_path.as_str(), file.parent_dir()))
                .or_default()
                .push(file);
            continue;
        }
        let (root, rest) = split_root(file.parent_dir());
        if name == "shared.dat" && rest.is_empty() {
            let entry = roots.entry((file.raw_path.as_str(), root)).or_default();
            entry.shared = Some(file);
            continue;
        }
        let Some((profile, kind)) = classify(name, rest) else {
            continue;
        };
        roots
            .entry((file.raw_path.as_str(), root))
            .or_default()
            .profiles
            .entry(profile)
            .or_default()
            .push(ProfileFile { file, kind });
    }

    let mut budget = RESTORE_POINT_BUDGET;
    let mut slots = Vec::new();
    let mut shared = Vec::new();
    for (index, ((_, root_dir), root)) in roots.iter().take(MAX_ROOTS).enumerate() {
        let root_index = u32::try_from(index).unwrap_or(u32::MAX);
        for (profile, files) in &root.profiles {
            if let Some(slot) = read_profile(root_index, root_dir, *profile, files, &mut budget) {
                slots.push(slot);
            }
        }
        if let Some(file) = root.shared
            && let Some(doc) = read_shared(root_index, root_dir, file)
        {
            shared.push(doc);
        }
    }
    let emulator_stats: Vec<EmulatorStats> = emulator
        .values()
        .filter_map(|files| read_emulator(files))
        .take(4)
        .collect();
    if slots.is_empty() && shared.is_empty() && emulator_stats.is_empty() {
        return None;
    }
    serde_json::to_value(Document {
        slots,
        shared,
        emulator_stats,
    })
    .ok()
}

/// Splits `<account>/Restore_Points1` into the account folder and the rest.
/// Saves written straight into the game folder have no account folder.
fn split_root(dir: &str) -> (&str, &str) {
    if dir.is_empty() || dir.starts_with("Restore_Points") {
        return ("", dir);
    }
    dir.split_once('/').unwrap_or((dir, ""))
}

/// Profile number and kind from the file name and the folder below the root.
fn classify(name: &str, rest: &str) -> Option<(u32, Kind)> {
    if let Some(profile) = rest.strip_prefix("Restore_Points") {
        let profile = small_number(profile)?;
        let (permanent, number) = match name.strip_prefix("NODELrestoreData") {
            Some(number) => (true, number),
            None => (false, name.strip_prefix("restoreData")?),
        };
        let number = small_number(number.strip_suffix(".dat")?)
            .filter(|number| (1..=MAX_RESTORE_NUMBER).contains(number))?;
        return valid_profile(profile)
            .map(|profile| (profile, Kind::RestorePoint { number, permanent }));
    }
    if !rest.is_empty() {
        return None;
    }
    let tail = name.strip_prefix("user")?;
    let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
    let profile = valid_profile(small_number(tail.get(..digits)?)?)?;
    let suffix = tail.get(digits..)?;
    let kind = if suffix == ".dat" {
        Kind::Main
    } else if suffix
        .strip_prefix(".dat.bak")
        .is_some_and(|n| small_number(n).is_some())
    {
        Kind::Backup
    } else if suffix
        .strip_prefix('_')
        .and_then(|version| version.strip_suffix(".dat"))
        .and_then(player::clean_version)
        .is_some()
    {
        Kind::VersionBackup
    } else {
        return None;
    };
    Some((profile, kind))
}

fn small_number(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 4 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn valid_profile(profile: u32) -> Option<u32> {
    (1..=MAX_PROFILES).contains(&profile).then_some(profile)
}

/// The path the document shows: the account folder (a store user id or a
/// user name) becomes `<storeUserId>`; `default` stays.
fn public_path(root_dir: &str, relative_path: &str) -> String {
    if root_dir.is_empty() || root_dir == "default" {
        return relative_path.to_owned();
    }
    match relative_path.strip_prefix(root_dir) {
        Some(rest) => format!("<storeUserId>{rest}"),
        None => relative_path.to_owned(),
    }
}

fn read_bytes(file: &SaveFile, max: u64) -> Option<Vec<u8>> {
    if file.size > max {
        return None;
    }
    let bytes = file.read_prefix(max + 1).ok()?;
    (bytes.len() as u64 <= max).then_some(bytes)
}

/// A decoded profile copy: the parsed JSON and whether its container was clean.
struct Decoded {
    json: Value,
    container_valid: bool,
}

fn decode_save(file: &SaveFile) -> Option<Decoded> {
    let bytes = read_bytes(file, MAX_SAVE_BYTES)?;
    let decoded = team_cherry::decode_container(&bytes)?;
    let json: Value = serde_json::from_slice(&decoded.payload).ok()?;
    Save::new(&json)?;
    Some(Decoded {
        json,
        container_valid: decoded.integrity.all_valid(),
    })
}

fn read_profile(
    root: u32,
    root_dir: &str,
    profile: u32,
    files: &[ProfileFile<'_>],
    budget: &mut u64,
) -> Option<Slot> {
    // The main file first, then backups newest first.
    let mut copies: Vec<&ProfileFile<'_>> = files
        .iter()
        .filter(|entry| !matches!(entry.kind, Kind::RestorePoint { .. }))
        .collect();
    copies.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then(b.file.modified_at_ms.cmp(&a.file.modified_at_ms))
    });
    copies.truncate(MAX_BACKUPS + 1);

    let mut chosen: Option<(&ProfileFile<'_>, Decoded)> = None;
    let mut backups = Vec::new();
    for entry in copies {
        let Some(decoded) = decode_save(entry.file) else {
            continue;
        };
        if chosen.is_none() {
            chosen = Some((entry, decoded));
            continue;
        }
        let Some(save) = Save::new(&decoded.json) else {
            continue;
        };
        backups.push(Backup {
            file: public_path(root_dir, &entry.file.relative_path),
            source: source_of(entry.kind),
            game_version: save.version(),
            saved_on: save.saved_on(),
            file_modified_at_ms: entry.file.modified_at_ms,
            container_valid: decoded.container_valid,
            summary: save.summary(),
        });
    }

    let mut points: Vec<(&ProfileFile<'_>, u32, bool)> = files
        .iter()
        .filter_map(|entry| match entry.kind {
            Kind::RestorePoint { number, permanent } => Some((entry, number, permanent)),
            _ => None,
        })
        .collect();
    points.sort_by_key(|(_, number, permanent)| (*number, *permanent));
    points.truncate(MAX_RESTORE_POINTS);
    let mut restore_points = Vec::new();
    let mut newest_point: Option<(i64, &ProfileFile<'_>, Value, bool)> = None;
    for (entry, number, permanent) in points {
        let Some(size) = budget.checked_sub(entry.file.size) else {
            continue;
        };
        *budget = size;
        let Some(point) = read_restore_point(root_dir, entry.file, number, permanent) else {
            continue;
        };
        // Only needed when no profile copy is left.
        if chosen.is_none() {
            let newer = newest_point
                .as_ref()
                .is_none_or(|(time, _, _, _)| point.play_time > *time);
            if newer {
                newest_point = Some((
                    point.play_time,
                    entry,
                    point.save,
                    point.doc.container_valid,
                ));
            }
        }
        restore_points.push(point.doc);
    }

    let (mut slot, slot_play_time) = match chosen {
        Some((entry, decoded)) => {
            let save = Save::new(&decoded.json)?;
            let info = FileInfo {
                file: public_path(root_dir, &entry.file.relative_path),
                root,
                slot: profile,
                source: source_of(entry.kind),
                modified_at_ms: entry.file.modified_at_ms,
                container_valid: decoded.container_valid,
            };
            (save.build(info), save.play_time_seconds())
        }
        None => {
            let (_, entry, json, container_valid) = newest_point?;
            let save = Save::new(&json)?;
            let info = FileInfo {
                file: public_path(root_dir, &entry.file.relative_path),
                root,
                slot: profile,
                source: SlotSource::RestorePoint,
                modified_at_ms: entry.file.modified_at_ms,
                container_valid,
            };
            (save.build(info), save.play_time_seconds())
        }
    };
    let limit = slot_play_time.saturating_add(PLAY_TIME_SLACK);
    slot.integrity.older_copies_behind = backups
        .iter()
        .map(|backup| backup.summary.play_time_seconds)
        .chain(
            restore_points
                .iter()
                .map(|point| point.summary.play_time_seconds),
        )
        .all(|time| time <= limit);
    slot.backups = backups;
    slot.restore_points = restore_points;
    Some(slot)
}

fn source_of(kind: Kind) -> SlotSource {
    match kind {
        Kind::Main => SlotSource::Main,
        Kind::Backup => SlotSource::Backup,
        Kind::VersionBackup => SlotSource::VersionBackup,
        Kind::RestorePoint { .. } => SlotSource::RestorePoint,
    }
}

#[derive(Deserialize)]
struct RestoreOuter {
    data: String,
    #[serde(default)]
    date: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    number: Option<i64>,
    #[serde(default)]
    identifier: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RestoreInner {
    save_game_data: Value,
    #[serde(default)]
    date: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    auto_save_name: Option<i64>,
}

struct ReadPoint {
    doc: RestorePoint,
    play_time: i64,
    /// `{ playerData, sceneData }`, kept for a slot rebuilt from an auto save.
    save: Value,
}

fn read_restore_point(
    root_dir: &str,
    file: &SaveFile,
    number: u32,
    permanent: bool,
) -> Option<ReadPoint> {
    let bytes = read_bytes(file, MAX_SAVE_BYTES)?;
    let outer = team_cherry::decode_container(&bytes)?;
    let outer_json: RestoreOuter = serde_json::from_slice(&outer.payload).ok()?;
    let (nested, nested_canonical) = team_cherry::decode_base64(outer_json.data.as_bytes())?;
    let inner = team_cherry::decode_container(&nested)?;
    let inner_json: RestoreInner = serde_json::from_slice(&inner.payload).ok()?;
    let player = inner_json
        .save_game_data
        .get("playerData")
        .and_then(Value::as_object)?;
    let save = Save::player_only(player);
    let milestone = player::named(
        inner_json.auto_save_name.unwrap_or(0),
        tables::AUTO_SAVE_NAMES,
    );
    let identifier_matches = match (&outer_json.identifier, milestone.name) {
        (Some(identifier), Some(name)) => identifier.eq_ignore_ascii_case(name),
        (None, _) => true,
        (Some(_), None) => false,
    };
    let consistent = outer_json.date == inner_json.date
        && outer_json.version == inner_json.version
        && outer_json.number == Some(i64::from(number))
        && identifier_matches;
    let doc = RestorePoint {
        file: public_path(root_dir, &file.relative_path),
        number: i64::from(number),
        permanent,
        milestone,
        game_version: inner_json
            .version
            .as_deref()
            .and_then(player::clean_version),
        saved_on: inner_json.date.as_deref().and_then(player::iso_date),
        container_valid: outer.integrity.all_valid()
            && inner.integrity.all_valid()
            && nested_canonical,
        consistent,
        summary: save.summary(),
    };
    let play_time = i64::try_from(save.play_time_seconds()).unwrap_or(i64::MAX);
    Some(ReadPoint {
        doc,
        play_time,
        save: inner_json.save_game_data,
    })
}

#[derive(Deserialize)]
struct SharedJson {
    #[serde(default)]
    pairs: Vec<SharedPair>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SharedPair {
    key: String,
    #[serde(default)]
    value: String,
}

fn read_shared(root: u32, root_dir: &str, file: &SaveFile) -> Option<Shared> {
    let bytes = read_bytes(file, MAX_SAVE_BYTES)?;
    let decoded = team_cherry::decode_container(&bytes)?;
    let json: SharedJson = serde_json::from_slice(&decoded.payload).ok()?;
    let mut values: BTreeMap<&str, &str> = BTreeMap::new();
    for pair in json.pairs.iter().take(4096) {
        values.insert(pair.key.as_str(), pair.value.as_str());
    }
    let is_set = |key: &str| values.get(key).is_some_and(|value| *value == "1");
    let achievements = tables::ACHIEVEMENTS
        .iter()
        .filter(|id| is_set(id))
        .map(|id| (*id).to_owned())
        .collect();
    let known = |key: &str| {
        tables::ACHIEVEMENTS.contains(&key)
            || matches!(
                key,
                "ENDING_B" | "RecPermadeathMode" | "MapPinVisibilityState" | "unlockedMenuStyle"
            )
    };
    let other_flags = values
        .iter()
        .filter(|(key, value)| **value == "1" && !known(key))
        .filter_map(|(key, _)| clean_flag_name(key))
        .take(64)
        .collect();
    Some(Shared {
        file: public_path(root_dir, &file.relative_path),
        root,
        achievements,
        steel_soul_unlocked: is_set("RecPermadeathMode"),
        map_pin_visibility: values
            .get("MapPinVisibilityState")
            .and_then(|value| value.parse::<i64>().ok())
            .filter(|value| (0..=2).contains(value)),
        act2_reached: is_set("ENDING_B"),
        menu_style: values
            .get("unlockedMenuStyle")
            .and_then(|value| player::clean_id(value)),
        other_flags,
        container_valid: decoded.integrity.all_valid(),
    })
}

fn clean_flag_name(text: &str) -> Option<String> {
    let mut chars = text.chars();
    let ok = text.len() <= 64
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    ok.then(|| text.to_owned())
}

fn is_achievement_id(text: &str) -> bool {
    let mut chars = text.chars();
    (2..=48).contains(&text.len())
        && chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// RUNE (`[ID]` with `Achieved=1` and `UnlockTime`) and OnlineFix (`[ID]`
/// with `achieved=true` and `timestamp`) achievement files, and their stat
/// files (`[UserStats]` or `[Stats]`, `NAME=value`).
fn read_emulator(files: &[&SaveFile]) -> Option<EmulatorStats> {
    let mut achievements: Vec<EmulatorAchievement> = Vec::new();
    let mut stats = Vec::new();
    let mut names = Vec::new();
    for file in files.iter().take(4) {
        let Some(bytes) = read_bytes(file, MAX_INI_BYTES) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let text = text.trim_start_matches('\u{feff}');
        let is_stats = file.file_name().eq_ignore_ascii_case("stats.ini");
        names.push(file.relative_path.as_str());
        let mut section = String::new();
        let mut achieved = false;
        let mut unlocked_at = None;
        let mut flush = |section: &str, achieved: bool, unlocked_at: Option<i64>| {
            if achieved && is_achievement_id(section) && achievements.len() < 64 {
                achievements.push(EmulatorAchievement {
                    id: section.to_owned(),
                    unlocked_at,
                });
            }
        };
        for line in text.lines().take(MAX_INI_LINES) {
            let line = line.trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                if !is_stats {
                    flush(&section, achieved, unlocked_at);
                }
                section = name.trim().chars().take(64).collect();
                achieved = false;
                unlocked_at = None;
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            if is_stats {
                let stats_section = section.eq_ignore_ascii_case("UserStats")
                    || section.eq_ignore_ascii_case("Stats");
                if stats_section
                    && stats.len() < 64
                    && let (Some(id), Ok(value)) = (clean_flag_name(key), value.parse::<i64>())
                    && i32::try_from(value).is_ok()
                {
                    stats.push(Counter { id, value });
                }
            } else if key.eq_ignore_ascii_case("achieved") {
                achieved = value == "1" || value.eq_ignore_ascii_case("true");
            } else if key.eq_ignore_ascii_case("unlocktime")
                || key.eq_ignore_ascii_case("timestamp")
            {
                unlocked_at = value.parse::<i64>().ok().filter(|time| *time > 0);
            }
        }
        if !is_stats {
            flush(&section, achieved, unlocked_at);
        }
    }
    if achievements.is_empty() && stats.is_empty() {
        return None;
    }
    names.sort_unstable();
    Some(EmulatorStats {
        file: names.join(", "),
        achievements,
        stats,
    })
}
