//! `metadata.<n>.json`: the summary the game shows in the load menu, written
//! next to every `sav.dat` (`{"RootType": "saveMetadataContainer", "Data":
//! {"metadata": {...}}}`). Field names follow the game's `saveMetadata` class.
//! `userName` and `visitID` are left out on purpose (account name and a
//! per-launch id).

use serde_json::{Map, Value};

use crate::bytes::strip_bom;
use crate::source::SaveFile;

use super::csav::civil_to_unix_ms;
use super::doc::{
    Attributes, Difficulty, Gender, LegacySkills, LifePath, LocKey, Metadata, Position,
    QuestProgress, SetFact,
};
use super::tables::classify_quest;

const MAX_METADATA_BYTES: u64 = 1024 * 1024;
const MAX_QUEST_IDS: usize = 4096;
const MAX_FLAGS: usize = 256;
/// The game's first level and street cred level; 0 means the save left it
/// unset.
const MIN_LEVEL: u32 = 1;
const MIN_STREET_CRED: u32 = 1;

pub fn is_metadata_file(name: &str) -> bool {
    name.strip_prefix("metadata.")
        .and_then(|rest| rest.strip_suffix(".json"))
        .is_some_and(|version| {
            !version.is_empty() && version.bytes().all(|byte| byte.is_ascii_digit())
        })
}

pub fn read(file: &SaveFile) -> Option<Metadata> {
    let bytes = file.read_prefix(MAX_METADATA_BYTES).ok()?;
    let mut root: Value = serde_json::from_slice(strip_bom(&bytes)).ok()?;
    let Value::Object(meta) = root.pointer_mut("/Data/metadata")?.take() else {
        return None;
    };
    Some(from_map(&meta))
}

fn from_map(meta: &Map<String, Value>) -> Metadata {
    let num = |key: &str| {
        meta.get(key)
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
    };
    let int = |key: &str| num(key).map(|value| value.round() as i64);
    let uint = |key: &str| int(key).and_then(|value| u32::try_from(value).ok());
    let text = |key: &str| {
        meta.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    let flag = |key: &str| meta.get(key).and_then(Value::as_bool);
    let seconds = |key: &str| num(key).filter(|v| *v >= 0.0).map(|v| v.floor() as u64);

    let finished: Vec<&str> = text("finishedQuests")
        .map(|list| list.split_whitespace().take(MAX_QUEST_IDS).collect())
        .unwrap_or_default();

    Metadata {
        playthrough_id: text("playthroughID").and_then(hex_id),
        point_of_no_return_id: text("pointOfNoReturnId").and_then(hex_id),
        save_version: uint("saveVersion"),
        game_version: uint("gameVersion"),
        build_patch: text("buildPatch").map(str::to_owned),
        saved_at_ms: text("timestampString").and_then(parse_timestamp),
        level: uint("level").filter(|&level| level >= MIN_LEVEL),
        street_cred: uint("streetCred").filter(|&street_cred| street_cred >= MIN_STREET_CRED),
        play_time_seconds: seconds("playTime"),
        playthrough_time_seconds: seconds("playthroughTime"),
        life_path: text("lifePath").and_then(LifePath::from_game),
        difficulty: text("difficulty").and_then(Difficulty::from_game),
        body_gender: text("bodyGender").and_then(Gender::from_game),
        brain_gender: text("brainGender").and_then(Gender::from_game),
        attributes: Attributes {
            body: uint("strength"),
            reflexes: uint("reflexes"),
            technical_ability: uint("technicalAbility"),
            intelligence: uint("intelligence"),
            cool: uint("cool"),
        },
        legacy_skills: LegacySkills {
            handguns: uint("gunslinger"),
            assault: uint("assault"),
            annihilation: uint("demolition"),
            athletics: uint("athletics"),
            street_brawler: uint("brawling"),
            cold_blood: uint("coldBlood"),
            stealth: uint("stealth"),
            engineering: uint("engineering"),
            crafting: uint("crafting"),
            breach_protocol: uint("hacking"),
            quickhacking: uint("combatHacking"),
        },
        location: text("locationName").and_then(LocKey::parse),
        main_quest: text("mainQuest").and_then(LocKey::parse),
        tracked_quest: text("trackedQuest").and_then(LocKey::parse),
        tracked_objective: text("trackedQuestEntry")
            .filter(|path| path.contains('/'))
            .map(|path| path.chars().take(256).collect()),
        quest_phase: text("debugString").map(|phase| phase.chars().take(128).collect()),
        finished_quests: QuestProgress::from_ids(finished.iter().copied(), classify_quest),
        finished_quest_ids: finished.iter().map(|id| (*id).to_owned()).collect(),
        flags: meta
            .get("facts")
            .and_then(Value::as_array)
            .map(|facts| {
                facts
                    .iter()
                    .filter_map(Value::as_str)
                    .filter_map(SetFact::parse)
                    .take(MAX_FLAGS)
                    .collect()
            })
            .unwrap_or_default(),
        position: meta
            .get("playerPosition")
            .and_then(Value::as_object)
            .and_then(|position| {
                let axis = |key: &str| {
                    position
                        .get(key)
                        .and_then(Value::as_f64)
                        .filter(|v| v.is_finite())
                };
                Some(Position {
                    x: axis("X")?,
                    y: axis("Y")?,
                    z: axis("Z")?,
                })
            }),
        expansions: meta
            .get("additionalContentIds")
            .and_then(Value::as_array)
            .map(|ids| {
                ids.iter()
                    .filter_map(Value::as_str)
                    .take(16)
                    .map(|id| id.to_ascii_lowercase())
                    .collect()
            })
            .unwrap_or_default(),
        is_modded: flag("isModded"),
        is_forced: flag("isForced"),
        is_checkpoint: flag("isCheckpoint"),
        is_point_of_no_return: flag("isPointOfNoReturn"),
        is_end_game_save: flag("isEndGameSave"),
        file_size: int("fileSize").and_then(|size| u64::try_from(size).ok()),
        build_id: text("buildID").map(|id| id.chars().take(128).collect()),
        initial_build_id: text("initialBuildID").map(|id| id.chars().take(128).collect()),
    }
}

/// Lowercase hex ids (playthrough, point of no return) as the game writes them.
fn hex_id(text: &str) -> Option<String> {
    (text.len() <= 32 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| text.to_ascii_lowercase())
}

/// `HH:MM:SS, D.MM.YYYY` local time, read as UTC.
fn parse_timestamp(text: &str) -> Option<i64> {
    let (time, date) = text.split_once(',')?;
    let mut time = time.trim().split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (time.next()??, time.next()??, time.next()??);
    let mut date = date.trim().split('.').map(|part| part.parse::<i64>().ok());
    let (day, month, year) = (date.next()??, date.next()??, date.next()??);
    if !(2000..=2200).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    Some(civil_to_unix_ms(year, month, day, hour, minute, second, 0))
}
