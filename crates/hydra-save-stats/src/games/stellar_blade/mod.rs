//! Stellar Blade (Shift Up, Unreal Engine 4.26, PC port 2025).
//!
//! Saves live in `%LOCALAPPDATA%/SB/Saved/SaveGames/<steam id>/`:
//! - `StellarBladeSave<NN>.sav` (`StellarBladeSaveDemo<NN>.sav` for the demo):
//!   one save slot, class `/Script/SB.SBSaveGame`.
//! - `StellarBladeSetting.sav`: options and Boss Challenge records, class
//!   `/Script/SB.SBGameOptionSaveData`.
//! - `Backup/<name>_Old.sav`: the game's previous copy of each file. Read only
//!   when the main file is missing.
//!
//! Each file is an EVAS wrapper: `EVAS`, a version byte (1), three padding
//! bytes, a plain GVAS body (old-style property tags) and the CRC-32 of the
//! body, little endian. The game refuses a file whose CRC does not match.
//! Saves shared online are sometimes bare GVAS without the wrapper; those
//! parse too, with no checksum to check.
//!
//! Not read: `DekCNS.sav` (written by the Custom Nanosuit System mod), the
//! config `.ini` files, and `GSE Saves` (a Steam emulator's achievement
//! copy). `DataMap_SBEnv` (about 80% of a save: per-zone object states) and
//! `LevelActorStorage` are skipped while parsing; their progress is mirrored
//! in the achievement records this module reads.
//!
//! Sources (facts only, no code copied):
//! - sblade-explorer by perillaroc (Apache-2.0,
//!   https://github.com/perillaroc/sblade-explorer): property layout, how
//!   achievements map to obtained items, difficulty values, the collectible
//!   catalog (`data/catalog.json`) and the English names mined from the game
//!   tables (`data/raw/game/name_map.json`) in `tables.rs`.
//! - Not named, for want of a public table: skills (`AcquisitionSkillTable`
//!   rows), drone upgrades (they are skills), achievement records and
//!   missions (each mission carries its quest's title).
//! - Stellar Blade Online (https://github.com/StellarBladeOnline/stellar-blade-online,
//!   own license; its docs were read for facts): the EVAS wrapper and
//!   CRC-32, `SaveSlotMaxCount` 5.
//! - stellar-blade-macos-save-editor by wuxiao00j (no license stated; read
//!   for field names only): `SaveParser.swift`.
//! - PlayStation Blog, "Stellar Blade New Game Plus mode available on
//!   launch" (2024-04-25): upgrade caps in NG+.
//! - The `LevelArray` order (body, beta, tumbler, weapon, gear sockets,
//!   exospine socket) was matched on the corpus against max health and the
//!   upgrade trophies, and checked on a public 100% save (lecher-wang/
//!   Stellar-Blade-100-completion-save-file), which sits exactly at the caps.

mod document;
// Generated data with one row per line; see the generator note in the file.
#[rustfmt::skip]
mod tables;

use crate::bytes::u32_le;
use crate::formats::gvas::{self, Native, Property, Value, field};
use crate::source::SaveFile;
use document::*;

pub const GAME: crate::Game = crate::Game {
    slug: "stellar-blade",
    contract_version: 1,
    steam_app_ids: &["3489700"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// A full late-game save is about 15 MB.
const MAX_FILE_BYTES: u64 = 48 * 1024 * 1024;

/// Top-level properties a stats reader never needs (see the module comment).
const SKIPPED: &[&str] = &["DataMap_SBEnv", "LevelActorStorage"];

const SAVE_CLASS: &str = "/Script/SB.SBSaveGame";
const SETTING_CLASS: &str = "/Script/SB.SBGameOptionSaveData";

/// One file that may hold a slot or the settings.
struct Candidate<'a> {
    file: &'a SaveFile,
    /// The account folder, the same for a file and its backup.
    folder: String,
    backup: bool,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut slot_files: Vec<(u32, bool, Candidate)> = Vec::new();
    let mut setting_files: Vec<Candidate> = Vec::new();
    for file in files {
        let name = file.file_name();
        let Some(stem) = strip_suffix_ci(name, ".sav") else {
            continue;
        };
        let (stem, backup) = match strip_suffix_ci(stem, "_Old") {
            Some(stem) => (stem, true),
            None => (stem, false),
        };
        let parent = file.parent_dir().replace('\\', "/");
        let in_backup_dir = parent
            .rsplit('/')
            .next()
            .is_some_and(|last| last.eq_ignore_ascii_case("backup"));
        // `_Old` files only count inside `Backup`, and only `_Old` files do.
        if backup != in_backup_dir {
            continue;
        }
        let folder = if in_backup_dir {
            parent
                .rsplit_once('/')
                .map_or(String::new(), |(head, _)| head.to_owned())
        } else {
            parent
        };
        let candidate = Candidate {
            file,
            folder,
            backup,
        };
        if let Some((index, demo)) = slot_of(stem) {
            slot_files.push((index, demo, candidate));
        } else if stem.eq_ignore_ascii_case("StellarBladeSetting") {
            setting_files.push(candidate);
        }
    }
    slot_files.sort_by(|a, b| {
        (&a.2.folder, a.0, a.1, a.2.backup).cmp(&(&b.2.folder, b.0, b.1, b.2.backup))
    });

    let mut slots = Vec::new();
    let mut seen: Vec<(usize, u32)> = Vec::new();
    // Slots already read; their backups are older copies.
    let mut done: Vec<(&str, u32, bool)> = Vec::new();
    for (index, demo, candidate) in &slot_files {
        let key = (candidate.folder.as_str(), *index, *demo);
        if candidate.backup && done.contains(&key) {
            continue;
        }
        let Ok(bytes) = candidate.file.read_prefix(MAX_FILE_BYTES) else {
            continue;
        };
        let Some(wrapper) = unwrap(&bytes) else {
            continue;
        };
        // A copied account folder holds the same bytes twice.
        let fingerprint = (bytes.len(), crc32(&bytes));
        if seen.contains(&fingerprint) {
            done.push(key);
            continue;
        }
        let Some(save) = gvas::parse_skipping(wrapper.body, SKIPPED) else {
            continue;
        };
        if save.header.save_class != SAVE_CLASS && save.get("DataMap_SBActor").is_none() {
            continue;
        }
        seen.push(fingerprint);
        done.push(key);
        slots.push(read_slot(candidate, *index, *demo, &wrapper, &save));
    }

    // The newest readable settings file wins; backups only when no main
    // settings file is readable.
    let profile = newest_profile(setting_files.iter().filter(|candidate| !candidate.backup))
        .or_else(|| newest_profile(setting_files.iter().filter(|candidate| candidate.backup)));

    if slots.is_empty() && profile.is_none() {
        return None;
    }
    let document = Document { slots, profile };
    serde_json::to_value(document).ok()
}

fn newest_profile<'a>(candidates: impl Iterator<Item = &'a Candidate<'a>>) -> Option<Profile> {
    let mut best: Option<(i64, Profile)> = None;
    for candidate in candidates {
        let modified = candidate.file.modified_at_ms.unwrap_or(0);
        if best.as_ref().is_some_and(|(at, _)| *at >= modified) {
            continue;
        }
        let Ok(bytes) = candidate.file.read_prefix(MAX_FILE_BYTES) else {
            continue;
        };
        let Some(wrapper) = unwrap(&bytes) else {
            continue;
        };
        let Some(save) = gvas::parse(wrapper.body) else {
            continue;
        };
        if save.header.save_class != SETTING_CLASS && save.get("BossChallengeData").is_none() {
            continue;
        }
        best = Some((modified, read_profile(candidate, &wrapper, &save)));
    }
    best.map(|(_, profile)| profile)
}

fn strip_suffix_ci<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = text.len().checked_sub(suffix.len())?;
    let (head, tail) = (text.get(..cut)?, text.get(cut..)?);
    tail.eq_ignore_ascii_case(suffix).then_some(head)
}

/// `StellarBladeSave<NN>` or `StellarBladeSaveDemo<NN>`: slot index and demo.
fn slot_of(stem: &str) -> Option<(u32, bool)> {
    let (rest, demo) = match stem.strip_prefix("StellarBladeSaveDemo") {
        Some(rest) => (rest, true),
        None => (stem.strip_prefix("StellarBladeSave")?, false),
    };
    if rest.is_empty() || rest.len() > 3 || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((rest.parse().ok()?, demo))
}

/// Writes runs of ten or more digits (Steam ids) as `<id>`.
fn mask_ids(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut digits = String::new();
    let flush = |digits: &mut String, out: &mut String| {
        if digits.len() >= 10 {
            out.push_str("<id>");
        } else {
            out.push_str(digits);
        }
        digits.clear();
    };
    for ch in path.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else {
            flush(&mut digits, &mut out);
            out.push(if ch == '\\' { '/' } else { ch });
        }
    }
    flush(&mut digits, &mut out);
    out
}

// ---------------------------------------------------------------------------
// EVAS wrapper

struct Wrapper<'a> {
    body: &'a [u8],
    kind: &'static str,
    version: Option<u32>,
    checksum_valid: Option<bool>,
}

fn unwrap(bytes: &[u8]) -> Option<Wrapper<'_>> {
    if bytes.starts_with(b"EVAS") {
        let end = bytes.len().checked_sub(4)?;
        let body = bytes.get(8..end)?;
        let stored = u32_le(bytes, end)?;
        return Some(Wrapper {
            body,
            kind: "evas",
            version: bytes.get(4).map(|&v| u32::from(v)),
            checksum_valid: Some(crc32(body) == stored),
        });
    }
    gvas::is_gvas(bytes).then_some(Wrapper {
        body: bytes,
        kind: "gvas",
        version: None,
        checksum_valid: None,
    })
}

/// CRC-32 (IEEE 802.3, reflected, polynomial 0xEDB88320).
fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut crc = i as u32;
            let mut bit = 0;
            while bit < 8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
                bit += 1;
            }
            table[i] = crc;
            i += 1;
        }
        table
    };
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc = TABLE[((crc ^ u32::from(byte)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

fn integrity(
    candidate: &Candidate,
    wrapper: &Wrapper,
    save: &gvas::SaveGame,
    class: &str,
) -> Integrity {
    Integrity {
        container: wrapper.kind,
        container_version: wrapper.version,
        checksum_valid: wrapper.checksum_valid,
        expected_class: save.header.save_class == class,
        account_matches_folder: account_matches_folder(candidate, save),
        complete: save.complete,
        unknown_values: save.unknown_values,
        trailing_bytes: save.trailing_bytes as u64,
    }
}

/// Whether `OnlineAccountInfo.OnlineAccountID` (the Steam id the game wrote)
/// is the id of the folder the file sits in. Only the comparison leaves this
/// function; the ids never do. `None` when either side has no id.
fn account_matches_folder(candidate: &Candidate, save: &gvas::SaveGame) -> Option<bool> {
    let stored = get(save.get("OnlineAccountInfo"), "OnlineAccountID")?.as_str()?;
    if stored.is_empty() || !stored.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // The folder is `<id>` or a copy such as `<id> - Copy`.
    let folder = candidate.folder.rsplit('/').next()?;
    let digits = folder
        .find(|ch: char| !ch.is_ascii_digit())
        .map_or(folder, |end| folder.get(..end).unwrap_or(""));
    if digits.len() < 10 {
        return None;
    }
    Some(digits == stored)
}

// ---------------------------------------------------------------------------
// Value helpers

fn get<'a>(value: Option<&'a Value>, name: &str) -> Option<&'a Value> {
    value?.get(name)
}

/// The value under a name key of a `MapProperty`.
fn entry<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    value?
        .as_map()?
        .iter()
        .find(|(k, _)| k.as_str() == Some(key))
        .map(|(_, v)| v)
}

fn entries(value: Option<&Value>) -> &[(Value, Value)] {
    value.and_then(Value::as_map).unwrap_or(&[])
}

fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_list).unwrap_or(&[])
}

fn int(value: Option<&Value>) -> Option<i64> {
    value?.as_i64()
}

fn float(value: Option<&Value>) -> Option<f64> {
    value?.as_f64().filter(|v| v.is_finite())
}

fn flag(value: Option<&Value>) -> bool {
    value.and_then(Value::as_bool).unwrap_or(false)
}

/// A non-negative count as `u32` (negative and absent read as 0).
fn count(value: Option<i64>) -> u32 {
    value.map_or(0, |v| u32::try_from(v.max(0)).unwrap_or(u32::MAX))
}

fn count64(value: Option<i64>) -> u64 {
    value.map_or(0, |v| u64::try_from(v).unwrap_or(0))
}

/// A float stat rounded to a non-negative integer.
fn rounded(value: Option<f64>) -> u32 {
    value.map_or(0, |v| v.max(0.0).round().min(f64::from(u32::MAX)) as u32)
}

/// Float seconds as integer milliseconds.
fn millis(value: Option<f64>) -> Option<u64> {
    let seconds = value?;
    (seconds >= 0.0).then(|| (seconds * 1000.0).round().min(u64::MAX as f64) as u64)
}

/// A game name; `None` and empty names mean unset.
fn name(value: Option<&Value>) -> Option<String> {
    value?
        .as_str()
        .filter(|text| !text.is_empty() && *text != "None")
        .map(str::to_owned)
}

fn names(value: Option<&Value>) -> Vec<String> {
    list(value)
        .iter()
        .filter_map(|item| name(Some(item)))
        .collect()
}

/// `FDateTime` ticks as Unix milliseconds; 0 means never.
fn ticks_ms(value: Option<&Value>) -> Option<i64> {
    let ticks = int(value).or_else(|| value?.as_ticks())?;
    gvas::ticks_to_unix_ms(ticks).filter(|ms| *ms >= 0)
}

/// The part after `::` of an enum value.
fn enum_label(value: &str) -> &str {
    value.rsplit_once("::").map_or(value, |(_, label)| label)
}

fn save_version(value: Option<&Value>) -> Option<String> {
    let part = |name: &str| int(get(get(value, name), "Value"));
    Some(format!(
        "{}.{}.{}",
        part("PackageVersion")?,
        part("MajorVersion")?,
        part("MinerVersion")?
    ))
}

// ---------------------------------------------------------------------------
// Slot

fn read_slot(
    candidate: &Candidate,
    index: u32,
    demo: bool,
    wrapper: &Wrapper,
    save: &gvas::SaveGame,
) -> Slot {
    let props = &save.properties;
    let top = |name: &str| field(props, name);
    let ints = top("DataMap_int32");
    let longs = top("DataMap_int64");
    let strings = top("DataMap_FString");
    let actor = entry(top("DataMap_SBActor"), "PlayerActor");
    let item = entry(top("DataMap_SBItem"), "Item");
    let quest = entry(top("DataMap_SBQuest"), "Quest");
    let skill = entry(top("DataMap_SBAcquisitionSkill"), "AcquisitionSkill");
    let achievement_list = list(get(top("SBAchievement"), "AchievementList"));

    let achievements = read_achievements(achievement_list);
    let obtained = names(get(item, "ItemOtaineSet"));
    let items = inventory_items(item);
    let skills: Vec<String> = list(get(skill, "AcquisitionSkillList"))
        .iter()
        .filter_map(|entry| name(entry.get("AcquisitionSkillAlias")))
        .collect();
    let owns = |alias: &str| {
        obtained.iter().any(|id| id == alias) || items.iter().any(|stack| stack.id == alias)
    };
    let enhancements = read_enhancements(get(actor, "ItemEnhanceState"), &skills, &owns);
    let fishing = read_fishing(get(top("SBFishingLogBook"), "FishingLogList"));

    let engine = &save.header.engine;
    let difficulty = match int(entry(ints, "GameDifficulty")) {
        Some(0) => Some("story"),
        Some(1) => Some("normal"),
        Some(2) => Some("hard"),
        _ => None,
    };

    Slot {
        file: mask_ids(&candidate.file.relative_path),
        slot_index: index,
        demo,
        from_backup: candidate.backup,
        build: Build {
            engine: format!("{}.{}.{}", engine.major, engine.minor, engine.patch),
            changelist: engine.changelist & 0x7FFF_FFFF,
            save_version: save_version(top("SaveFileVersionInfo")),
            data_version: int(entry(ints, "Version")).map(|v| count(Some(v))),
        },
        saved_at_local_ms: ticks_ms(entry(longs, "DateTime")),
        new_game_started_at_local_ms: ticks_ms(top("NewGameCreateTime")),
        selected_at_local_ms: ticks_ms(entry(longs, "SelectedTime")),
        playtime_seconds: count64(int(entry(ints, "PlayTime"))),
        new_game_plus: count(int(entry(ints, "NewGamePlusPlayCount"))),
        difficulty,
        location: read_location(strings, actor),
        eve: read_eve(actor),
        equipment: read_equipment(get(actor, "Equipment")),
        quick_slots: names(get(actor, "ItemQuickSlotArray"))
            .into_iter()
            .map(named)
            .collect(),
        skills: Skills {
            count: skills.len() as u32,
            acquired: skills,
        },
        inventory: read_inventory(item, items, &obtained),
        collectibles: read_collectibles(&obtained, &enhancements, &fishing, achievement_list),
        enhancements,
        combat: read_combat(&achievements.trophies),
        bosses: read_bosses(achievement_list),
        quests: read_quests(quest),
        mission_records: read_mission_records(get(
            top("GamePlayProgressRecordData"),
            "ProgressRecordGroup",
        )),
        achievements,
        endings: read_endings(ints, longs),
        fishing,
        nikke_stages: read_nikke(get(top("NikkeStageInfo"), "NikkeStageInfoList")),
        shops: read_shops(top("SBShopHistory")),
        cutscenes_seen: list(get(top("TheaterStorage"), "LevelSeqPlayingSet")).len() as u32,
        hints_completed: list(get(top("SBHint"), "CompleteHintList")).len() as u32,
        hints_active: list(get(top("SBHint"), "ActivateHintList")).len() as u32,
        gifts: names(get(top("EventGiftInfo"), "GiftList")),
        training_room: read_training_room(top("TrainingRoomData")),
        new_game_plus_base: read_new_game_plus_base(top("NewGamePlusBaseData")),
        integrity: integrity(candidate, wrapper, save, SAVE_CLASS),
    }
}

fn read_location(strings: Option<&Value>, actor: Option<&Value>) -> Location {
    let map = name(entry(strings, "MapName"));
    let region = map.as_deref().and_then(region_of);
    let position = match get(actor, "ActorLocation") {
        Some(Value::Native(Native::Floats(xyz))) if xyz.len() == 3 => xyz
            .iter()
            .map(|v| if v.is_finite() { v.round() as i64 } else { 0 })
            .collect(),
        _ => Vec::new(),
    };
    Location {
        map,
        region: region.map(|(id, _)| id),
        region_name: region.map(|(_, name)| name),
        position,
        camp: camp(entry(strings, "CampAlias")),
        last_camp: camp(get(actor, "CampEnvSpawnAlias")),
        last_supply_camp: camp(get(actor, "LastFullCampEnvSpawnAlias")),
        last_simple_camp: camp(get(actor, "LastSimplyCampEnvSpawnAlias")),
        tetrapod_camp: camp(get(actor, "TetrapodCampEnvSpawnAlias")),
    }
}

/// Stable id and English name of a `MapName` code.
fn region_of(map: &str) -> Option<(&'static str, &'static str)> {
    let lookup = |code: &str| {
        tables::REGIONS
            .iter()
            .find(|(known, _, _)| known.eq_ignore_ascii_case(code))
            .map(|(_, region, name)| (*region, *name))
    };
    lookup(map).or_else(|| lookup(map.split_once('_')?.0))
}

/// A camp spawn alias (`WLA_30_EnvS_008`); `ZoneCampTable` names the camp by
/// its activation state `ChangeState_ZoneEnv_<alias>_Camp`.
fn camp(value: Option<&Value>) -> Option<Named> {
    let id = name(value)?;
    let name = tables::name_of(&format!("ChangeState_ZoneEnv_{id}_Camp"));
    Some(Named { id, name })
}

/// An alias with its English name.
fn named(id: String) -> Named {
    Named {
        name: tables::name_of(&id),
        id,
    }
}

/// Gear rarity from the alias suffix: `Gear_<stat>_<rarity>[_MK2]`.
fn rarity_of(id: &str) -> Option<&'static str> {
    if !id.starts_with("Gear_") {
        return None;
    }
    let base = strip_suffix_ci(id, "_MK2").unwrap_or(id);
    let (_, tier) = base.rsplit_once('_')?;
    ["common", "uncommon", "rare"]
        .into_iter()
        .find(|known| known.eq_ignore_ascii_case(tier))
}

fn read_eve(actor: Option<&Value>) -> Eve {
    let levels: Vec<u32> = list(get(actor, "LevelArray"))
        .iter()
        .take(16)
        .map(|level| count(level.as_i64()))
        .collect();
    let level = |index: usize| levels.get(index).copied().unwrap_or(0);
    Eve {
        hp: rounded(float(get(actor, "HP"))),
        shield: rounded(float(get(actor, "Shield"))),
        stamina: rounded(float(get(actor, "Stamina"))),
        beta_energy: count(int(get(actor, "BetaGauge"))),
        burst_energy: count(int(get(actor, "BurstGauge"))),
        tachy_energy: count(int(get(actor, "TachyGauge"))),
        skill_points: count(int(get(actor, "SP"))),
        skill_point_level: count(int(get(actor, "SPLevel"))),
        skill_point_exp: count(int(get(actor, "SPExp"))),
        costume_index: count(int(get(actor, "CostumeIndex"))),
        levels: Levels {
            body: level(1),
            beta: level(2),
            tumbler: level(3),
            weapon: level(4),
            gear_sockets: level(5),
            exospine_sockets: level(6),
            raw: levels,
        },
        suit_slots: names(get(actor, "BodySuitSlotArray"))
            .into_iter()
            .map(named)
            .collect(),
    }
}

/// The kind of an equipment slot, from what each key held across saves.
fn slot_kind(slot: i64) -> Option<&'static str> {
    Some(match slot {
        1 => "gear_1",
        2 => "gear_2",
        3 => "gear_3",
        4 => "gear_4",
        5 => "nano_suit",
        6 => "exospine_1",
        7 => "exospine_2",
        8 => "hair",
        10 => "earring",
        11 => "face_accessory",
        15 => "lily_outfit",
        16 => "adam_outfit",
        17 => "drone_skin",
        _ => return None,
    })
}

fn read_equipment(map: Option<&Value>) -> Vec<EquippedItem> {
    entries(map)
        .iter()
        .take(64)
        .filter_map(|(key, value)| {
            let slot = key.as_i64()?;
            let item = name(value.get("ItemAlias"))?;
            Some(EquippedItem {
                slot: count(Some(slot)),
                kind: slot_kind(slot),
                name: tables::name_of(&item),
                rarity: rarity_of(&item),
                item,
                level: count(int(value.get("StatLevel"))),
                variant: count(int(value.get("MatVarIndex"))),
                equipped: flag(value.get("Equiped")),
                favorite: flag(value.get("bFavorites")),
            })
        })
        .collect()
}

/// Drone upgrades are skills named `Drone_*` or `Bullet<ammo>Upgrade*`, the
/// same ids `DronEnhanceStateMap` is keyed by.
fn is_drone_upgrade(id: &str) -> bool {
    id.starts_with("Drone_") || (id.starts_with("Bullet") && id.contains("Upgrade"))
}

/// The suit alias in a recipe key `NanosuitMaking_<n>_<suit>_x<n>_Buy`.
fn recipe_suit(key: &str) -> Option<&str> {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let (number, rest) = key.strip_prefix("NanosuitMaking_")?.split_once('_')?;
    let (suit, amount) = rest.strip_suffix("_Buy")?.rsplit_once("_x")?;
    (digits(number) && digits(amount) && !suit.is_empty()).then_some(suit)
}

/// `ItemEnhanceState`. The bool values of the drone and nano suit maps never
/// mark a bought upgrade or an owned suit in the corpus, so what was bought
/// comes from the skill list and the items held.
fn read_enhancements(
    state: Option<&Value>,
    skills: &[String],
    owns: &dyn Fn(&str) -> bool,
) -> Enhancements {
    let learned = |id: &str| skills.iter().any(|skill| skill == id);
    let mut drone_upgrades: Vec<DroneUpgrade> = entries(get(state, "DronEnhanceStateMap"))
        .iter()
        .take(64)
        .filter_map(|(key, value)| {
            let id = name(Some(key))?;
            Some(DroneUpgrade {
                acquired: learned(&id),
                flagged: value.as_bool() == Some(true),
                id,
            })
        })
        .collect();
    // Saves from before the drone menu opened have no map; the skills
    // still say what was bought.
    for skill in skills.iter().filter(|id| is_drone_upgrade(id)) {
        if drone_upgrades.len() < 64 && !drone_upgrades.iter().any(|known| known.id == *skill) {
            drone_upgrades.push(DroneUpgrade {
                id: skill.clone(),
                acquired: true,
                flagged: false,
            });
        }
    }
    let nano_suit_recipes = entries(get(state, "NanosuitEnhanceStateMap"))
        .iter()
        .take(512)
        .filter_map(|(key, value)| {
            let id = name(Some(key))?;
            let suit = recipe_suit(&id).map(str::to_owned);
            Some(NanoSuitRecipe {
                name: suit.as_deref().and_then(tables::name_of),
                owned: suit.as_deref().is_some_and(owns),
                flagged: value.as_bool() == Some(true),
                suit,
                id,
            })
        })
        .collect();
    let exospines = entries(get(state, "ExospineEnhanceStateMap"))
        .iter()
        .take(32)
        .filter_map(|(key, value)| {
            let id = name(Some(key))?;
            Some(Exospine {
                name: tables::name_of(&id),
                id,
                enhanced: flag(value.get("bEnhance")),
                level: int(value.get("EnhanceLevel")).map(|v| count(Some(v))),
            })
        })
        .collect();
    let drone_ng_plus = entry(get(state, "FlagStateInfoMap"), "UnlockDronNewGamePlusState");
    Enhancements {
        nano_suit_recipes,
        drone_upgrades_acquired: drone_upgrades
            .iter()
            .filter(|upgrade| upgrade.acquired)
            .count() as u32,
        drone_upgrades,
        exospines,
        drone_new_game_plus_unlocked: flag(get(drone_ng_plus, "bFlag")),
    }
}

/// Every `Inventory` entry, in save order.
fn inventory_items(item: Option<&Value>) -> Vec<InventoryItem> {
    list(get(item, "Inventory"))
        .iter()
        .take(2048)
        .filter_map(|object| {
            let instance = object.get("ItemInstance");
            let id = name(get(instance, "ItemAlias"))?;
            Some(InventoryItem {
                name: tables::name_of(&id),
                rarity: rarity_of(&id),
                count: count64(int(get(instance, "ItemCount"))),
                level: count(int(get(instance, "StatLevel"))),
                favorite: flag(get(instance, "bFavorites")),
                id,
            })
        })
        .collect()
}

/// The count of one alias over all inventory entries.
fn amount_of(items: &[InventoryItem], alias: &str) -> u64 {
    items
        .iter()
        .filter(|stack| stack.id.eq_ignore_ascii_case(alias))
        .fold(0u64, |sum, stack| sum.saturating_add(stack.count))
}

fn read_inventory(
    item: Option<&Value>,
    items: Vec<InventoryItem>,
    obtained: &[String],
) -> Inventory {
    let amount = |alias: &str| amount_of(&items, alias);
    let resources = Resources {
        vitcoin: amount("ETC_Item_VendingMachineCoin"),
        stellar_tears: amount("Money_Nier"),
        bone_wrenches: amount("Money_Nikke"),
        fishing_points: amount("FishingPoint"),
        nano_elements: amount("LowDensityWafer"),
        advanced_nano_elements: amount("HighDensityWafer"),
        extreme_nano_elements: amount("2DQuantumWafer"),
        polymer_materials: amount("ElastomerFiber"),
        advanced_polymer_materials: amount("PolymerOrganicFilm"),
        extreme_polymer_materials: amount("ECelluloseRayon"),
        micro_drives: amount("Money_JunkIron_A"),
        micro_motors: amount("Money_JunkIron_B"),
        micro_coils: amount("Money_JunkIron_C"),
        body_cores: amount("BodyCore"),
        beta_cores: amount("BetaCore"),
        burst_cores: amount("BurstCore"),
        weapon_cores: amount("WeaponCore"),
        damaged_weapon_cores: amount("WeaponCore_Damaged"),
        drone_upgrade_modules: amount("DroneCore"),
        omnibolts: amount("GearCore"),
        tumbler_expansion_modules: amount("TumblerCore"),
        skill_resets: amount("SPInitializer"),
        revival_items: amount("ResurrectionItem"),
    };
    let slot = |name: &str| count(int(get(item, name)));
    Inventory {
        gold: amount("BetaCrystal"),
        resources,
        items,
        obtained: obtained.iter().cloned().map(named).collect(),
        selected_slots: SelectedSlots {
            heal: slot("HealItemSlotIndex"),
            utility: slot("UtilItemSlotIndex"),
            ammo: slot("BulletItemSlotIndex"),
            fishing: slot("FishingItemSlotIndex"),
        },
    }
}

// ---------------------------------------------------------------------------
// Achievements, collectibles, bosses

/// One `AchievementList` entry: alias, progress, completed, reward taken.
fn achievement(value: &Value) -> Option<(&str, i64, bool, bool)> {
    let alias = value.get("AchievementAlias")?.as_str()?;
    Some((
        alias,
        int(value.get("ProgressValue")).unwrap_or(0),
        flag(value.get("bCompleted")),
        flag(value.get("bRecievedReward")),
    ))
}

fn read_achievements(records: &[Value]) -> Achievements {
    let mut completed = 0;
    let mut rewards = 0;
    let mut trophies = Vec::new();
    let mut counters = Vec::new();
    for (alias, progress, done, reward) in records.iter().filter_map(achievement) {
        completed += u32::from(done);
        rewards += u32::from(reward);
        let record = || Trophy {
            id: alias.to_owned(),
            progress: count64(Some(progress)),
            completed: done,
        };
        if alias.starts_with("Trophy_") {
            if trophies.len() < 128 {
                trophies.push(record());
            }
        } else if progress > 1 && counters.len() < 256 {
            counters.push(record());
        }
    }
    Achievements {
        records: records.len() as u32,
        completed,
        rewards_received: rewards,
        trophies,
        counters,
    }
}

fn read_combat(trophies: &[Trophy]) -> Combat {
    let progress = |id: &str| {
        trophies
            .iter()
            .find(|trophy| trophy.id == id)
            .map(|trophy| trophy.progress)
    };
    let small = |id: &str| progress(id).map(|v| u32::try_from(v).unwrap_or(u32::MAX));
    Combat {
        kills: small("Trophy_KillCharacter"),
        perfect_parries: small("Trophy_JustParry"),
        perfect_dodges: small("Trophy_JustEvade"),
        beta_skill_kills: small("Trophy_CharKill_BetaSkill"),
        burst_skill_kills: small("Trophy_CharKill_BurstSkill"),
        tachy_skill_kills: small("Trophy_CharKill_TachySkill"),
        ranged_kills: small("Trophy_CharKill_RangeSkill"),
        assassinations: small("Trophy_CharKill_AssassinationSkills"),
        naytiba_types_killed: small("Trophy_KillCharacter_AllNative"),
        boxes_opened: small("Trophy_Open_AllBox"),
        gold_spent: progress("Trophy_UseItem_Gold_At_Shop"),
    }
}

/// The item alias a completed achievement stands for, as sblade-explorer
/// derives it: drop a known prefix and any number of known suffixes, then
/// keep collectible aliases only (camps by their activation record).
fn derived_alias(alias: &str) -> Option<&str> {
    const PREFIXES: [&str; 2] = ["Ach_Album_Unlock_", "Acquire_Item_"];
    const SUFFIXES: [&str; 6] = [
        "_NotMaintainNewGamePlus",
        "_NotMaintain",
        "_RealEnding",
        "_Maintain",
        "_Popup",
        "_Used",
    ];
    const KEEP: [&str; 13] = [
        "BS_",
        "Can_",
        "Hair_",
        "Earring_",
        "FaceAccessory_",
        "DroneSeal_",
        "DesignPattern_",
        "Fish_",
        "AdamCostume_",
        "LilyCostume_",
        "Gear_",
        "Item_Records_",
        "ChangeState_ZoneEnv_",
    ];
    let mut base = PREFIXES
        .iter()
        .find_map(|prefix| alias.strip_prefix(prefix))
        .unwrap_or(alias);
    // Each pass removes at least one suffix, so this ends.
    while let Some(rest) = SUFFIXES.iter().find_map(|suffix| base.strip_suffix(suffix)) {
        base = rest;
    }
    if base.is_empty() || !KEEP.iter().any(|prefix| base.starts_with(prefix)) {
        return None;
    }
    if base.starts_with("ChangeState_ZoneEnv_") && !base.ends_with("_Camp") {
        return None;
    }
    Some(base)
}

fn read_collectibles(
    obtained: &[String],
    enhancements: &Enhancements,
    fishing: &Fishing,
    achievements: &[Value],
) -> Collectibles {
    let mut owned: std::collections::HashSet<&str> = obtained.iter().map(String::as_str).collect();
    owned.extend(enhancements.exospines.iter().map(|spine| spine.id.as_str()));
    // The fishing log keeps species caught after NG+ clears the item set.
    owned.extend(
        fishing
            .log
            .iter()
            .filter(|fish| fish.caught > 0)
            .map(|fish| fish.id.as_str()),
    );
    for (alias, _, done, _) in achievements.iter().filter_map(achievement) {
        if !done {
            continue;
        }
        // Album pages are matched by their full alias.
        if alias.starts_with("Ach_Album_Unlock_") {
            owned.insert(alias);
        }
        if let Some(base) = derived_alias(alias) {
            owned.insert(base);
        }
    }
    let progress = |entries: &'static [tables::Entry]| {
        let mut found_items = Vec::new();
        let mut missing_items = Vec::new();
        for entry in entries.iter().take(300) {
            let found = entry.aliases.iter().any(|alias| owned.contains(alias));
            // Where to look only matters for what is still missing.
            let item = Collectible {
                id: entry.id,
                name: entry.name,
                cycle: entry.cycle,
                dlc: entry.dlc,
                area: entry.area.filter(|_| !found),
                location: entry.location.filter(|_| !found),
            };
            if found {
                found_items.push(item);
            } else {
                missing_items.push(item);
            }
        }
        Progress {
            found: found_items.len() as u32,
            total: entries.len() as u32,
            total_base_game: entries
                .iter()
                .filter(|entry| entry.cycle == 0 && entry.dlc.is_none())
                .count() as u32,
            found_items,
            missing_items,
        }
    };
    Collectibles {
        nano_suits: progress(tables::NANO_SUITS),
        cans: progress(tables::CANS),
        records: progress(tables::RECORDS),
        passcodes: progress(tables::PASSCODES),
        camps: progress(tables::CAMPS),
        hair: progress(tables::HAIR),
        glasses: progress(tables::GLASSES),
        earrings: progress(tables::EARRINGS),
        drone_skins: progress(tables::DRONE_SKINS),
        adam_outfits: progress(tables::ADAM_OUTFITS),
        lily_outfits: progress(tables::LILY_OUTFITS),
        design_patterns: progress(tables::DESIGN_PATTERNS),
        fish: progress(tables::FISH),
        gear: progress(tables::GEAR),
        exospines: progress(tables::EXOSPINES),
        naytiba_album: progress(tables::NAYTIBA_ALBUM),
        character_album: progress(tables::CHARACTER_ALBUM),
    }
}

fn read_bosses(achievements: &[Value]) -> Vec<Boss> {
    tables::BOSSES
        .iter()
        .filter(|(suffix, _, _, _)| {
            achievements
                .iter()
                .filter_map(achievement)
                .any(|(alias, _, done, _)| {
                    done && alias
                        .strip_prefix("Ach_Album_Unlock_")
                        .is_some_and(|rest| rest == *suffix)
                })
        })
        .map(|&(id, boss, class, name)| Boss {
            id,
            boss,
            class,
            name,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Quests

/// `main`, `side`, `request`, `hidden`, `condition` or `other` from the
/// alias prefix.
fn quest_kind(id: &str) -> &'static str {
    if id.starts_with("Quest_Epic_Hidden") {
        "hidden"
    } else if id.starts_with("Quest_Epic_") {
        "main"
    } else if id.starts_with("Quest_Sub_") {
        "side"
    } else if id.starts_with("Quest_Request_") {
        "request"
    } else if id.starts_with("CQ_") {
        "condition"
    } else {
        "other"
    }
}

/// English quest title; a `_hidden` variant takes its quest's title.
fn quest_name(id: &str) -> Option<&'static str> {
    tables::name_of(id).or_else(|| strip_suffix_ci(id, "_hidden").and_then(tables::name_of))
}

fn read_quests(quest: Option<&Value>) -> Quests {
    let mut list_out = Vec::new();
    let mut conditions = Vec::new();
    let mut counts = [0u32; 3];
    let mut kind_completed = [0u32; 3];
    let mut current_main: Option<String> = None;
    for (index, (field_name, status)) in [
        ("ProgressQuestList", "in_progress"),
        ("CompleteQuestList", "completed"),
        ("FailedQuestList", "failed"),
    ]
    .into_iter()
    .enumerate()
    {
        for value in list(get(quest, field_name)) {
            let Some(id) = name(value.get("QuestAlias")) else {
                continue;
            };
            let kind = quest_kind(&id);
            let player = id.starts_with("Quest_");
            if player && let Some(slot) = counts.get_mut(index) {
                *slot += 1;
            }
            if status == "completed" {
                let column = match kind {
                    "main" => Some(0),
                    "side" => Some(1),
                    "request" => Some(2),
                    _ => None,
                };
                if let Some(slot) = column.and_then(|column| kind_completed.get_mut(column)) {
                    *slot += 1;
                }
            }
            if kind == "main"
                && status == "in_progress"
                && current_main.as_ref().is_none_or(|current| id < *current)
            {
                current_main = Some(id.clone());
            }
            let groups = list(value.get("QuestTaskGroupList"));
            let done = groups
                .iter()
                .filter(|group| {
                    group
                        .get("TaskGroupState")
                        .and_then(Value::as_str)
                        .is_some_and(|state| enum_label(state) == "TaskGroup_Complete")
                })
                .count();
            let target = if player {
                &mut list_out
            } else {
                &mut conditions
            };
            if target.len() < 1024 {
                target.push(Quest {
                    name: quest_name(&id),
                    kind,
                    id,
                    status,
                    state: count(int(value.get("QuestState"))),
                    updated_at_local_ms: ticks_ms(value.get("LastUpdateTimestamp")),
                    task_groups_completed: done as u32,
                    task_groups: groups.len() as u32,
                });
            }
        }
    }
    let [in_progress, completed, failed] = counts;
    let [main_completed, side_completed, requests_completed] = kind_completed;
    let titled = |id: String| Named {
        name: quest_name(&id),
        id,
    };
    Quests {
        current_main: current_main.map(titled),
        main_completed,
        side_completed,
        requests_completed,
        completed,
        in_progress,
        failed,
        tracked: names(get(quest, "TrackingQuestAliases"))
            .into_iter()
            .map(titled)
            .collect(),
        list: list_out,
        conditions,
    }
}

fn read_mission_records(groups: Option<&Value>) -> Vec<MissionRecord> {
    entries(groups)
        .iter()
        .take(128)
        .filter_map(|(key, group)| {
            let id = name(group.get("RecordGroupName")).or_else(|| name(Some(key)))?;
            let mut done = 0u32;
            let mut tasks = 0u32;
            for (_, task_group) in entries(group.get("RecordTaskGroupMap")) {
                for task in list(task_group.get("TaskDataList")) {
                    tasks = tasks.saturating_add(1);
                    done = done.saturating_add(u32::from(flag(task.get("bSuccessTask"))));
                }
            }
            // `Quest_Epic_02_M04` is mission 4 of `Quest_Epic_02`.
            let split = id.rsplit_once("_M").filter(|(quest, number)| {
                !quest.is_empty()
                    && (1..=2).contains(&number.len())
                    && number.bytes().all(|byte| byte.is_ascii_digit())
            });
            Some(MissionRecord {
                quest: split.map(|(quest, _)| quest.to_owned()),
                quest_name: split.and_then(|(quest, _)| quest_name(quest)),
                mission: split.and_then(|(_, number)| number.parse().ok()),
                id,
                tasks_done: done,
                tasks,
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Endings, fishing, NIKKE, shops, training room, NG+

fn read_endings(ints: Option<&Value>, longs: Option<&Value>) -> Endings {
    let at = |key: &str| ticks_ms(entry(longs, key));
    let kill_elder = at("EndingTimeStamp_KillElder");
    let kill_lily = at("EndingTimeStamp_KillLily");
    let save_lily = at("EndingTimeStamp_SaveLily");
    let mut reached = Vec::new();
    for (id, time) in [
        ("kill_elder", kill_elder),
        ("kill_lily", kill_lily),
        ("save_lily", save_lily),
    ] {
        if time.is_some() {
            reached.push(id);
        }
    }
    Endings {
        reached,
        kill_elder_at_local_ms: kill_elder,
        kill_lily_at_local_ms: kill_lily,
        save_lily_at_local_ms: save_lily,
        post_credits_scene: int(entry(ints, "EndingCookieVideoIndex")).map(|v| count(Some(v))),
    }
}

fn read_fishing(log: Option<&Value>) -> Fishing {
    let records: Vec<FishRecord> = list(log)
        .iter()
        .take(64)
        .filter_map(|fish| {
            let id = name(fish.get("FishAlias"))?;
            Some(FishRecord {
                name: tables::name_of(&id),
                id,
                caught: count(int(fish.get("CatchCount"))),
                // Two decimals drop the float32 noise.
                max_weight: float(fish.get("MaxWeightRecord"))
                    .map_or(0.0, |weight| (weight.max(0.0) * 100.0).round() / 100.0),
            })
        })
        .collect();
    Fishing {
        species: records.iter().filter(|fish| fish.caught > 0).count() as u32,
        total_caught: records
            .iter()
            .fold(0u32, |sum, fish| sum.saturating_add(fish.caught)),
        log: records,
    }
}

fn read_nikke(stages: Option<&Value>) -> Vec<NikkeStage> {
    list(stages)
        .iter()
        .filter_map(|stage| {
            let best = float(stage.get("BestPlayTime")).filter(|seconds| *seconds > 0.0);
            Some(NikkeStage {
                id: name(stage.get("StageAlias"))?,
                cleared: flag(stage.get("bVictory")),
                damage: count64(int(stage.get("PlayerAccumulatedDamage"))),
                best_time_ms: millis(best),
                entry: name(stage.get("CompleteEntryEnv")),
            })
        })
        .collect()
}

fn read_shops(history: Option<&Value>) -> Shops {
    let friendship = entries(get(history, "FriendShip"))
        .iter()
        .filter_map(|(key, value)| {
            Some(Friendship {
                shop: name(Some(key))?,
                level: count(int(value.get("FriendShipLevel"))),
                points: u64::from(rounded(float(value.get("TotalFriendShip")))),
            })
        })
        .collect();
    let purchases = entries(get(history, "Purchase"))
        .iter()
        .filter_map(|(key, value)| {
            let items = list(value.get("Array"))
                .iter()
                .take(256)
                .filter_map(|item| {
                    let id = name(item.get("ItemAlias"))?;
                    Some(ItemStack {
                        name: tables::name_of(&id),
                        id,
                        count: count64(int(item.get("PurchaseCount"))),
                    })
                })
                .collect();
            Some(ShopPurchases {
                shop: name(Some(key))?,
                items,
            })
        })
        .collect();
    Shops {
        friendship,
        purchases,
    }
}

fn read_training_room(room: Option<&Value>) -> TrainingRoom {
    TrainingRoom {
        visited: flag(get(room, "bFirstTrainingRoom")),
        skills: entries(get(room, "FirstTimeAcquisionSkill"))
            .iter()
            .filter_map(|(key, value)| {
                Some(ItemStack {
                    id: name(Some(key))?,
                    name: None,
                    count: count64(value.as_i64()),
                })
            })
            .collect(),
    }
}

fn read_new_game_plus_base(base: Option<&Value>) -> Option<NewGamePlusBase> {
    let base = base?;
    let actor = base.get("ActorSaveData");
    let completed_achievements = list(get(base.get("AchievementSaveData"), "AchievementList"))
        .iter()
        .filter_map(achievement)
        .filter(|(_, _, done, _)| *done)
        .count();
    let items = base.get("ItemSaveData");
    let held = inventory_items(items);
    let gold = held
        .iter()
        .any(|stack| stack.id == "BetaCrystal")
        .then(|| amount_of(&held, "BetaCrystal"));
    let has_data = actor.is_some() || items.is_some();
    let active = flag(base.get("bActive"));
    if !active && !has_data {
        return None;
    }
    Some(NewGamePlusBase {
        active,
        ending_count: count(int(base.get("EndingCount"))),
        levels: list(get(actor, "LevelArray"))
            .iter()
            .take(16)
            .map(|level| count(level.as_i64()))
            .collect(),
        skill_point_level: int(get(actor, "SPLevel")).map(|v| count(Some(v))),
        skills: list(get(base.get("AcquisitionSkill"), "AcquisitionSkillList")).len() as u32,
        quests_completed: list(get(base.get("QuestData"), "CompleteQuestList")).len() as u32,
        items_obtained: list(get(items, "ItemOtaineSet")).len() as u32,
        achievements_completed: completed_achievements as u32,
        cutscenes_seen: list(get(base.get("TheaterData"), "LevelSeqPlayingSet")).len() as u32,
        gold,
    })
}

// ---------------------------------------------------------------------------
// Settings

fn read_profile(candidate: &Candidate, wrapper: &Wrapper, save: &gvas::SaveGame) -> Profile {
    let props: &[Property] = &save.properties;
    let top = |name: &str| field(props, name);
    let ints = top("DataMap_int32");
    let bools = top("DataMap_bool");
    let strings = top("DataMap_FString");
    let option = |key: &str| int(entry(ints, key)).map(|v| count(Some(v)));
    let store = get(top("OnlineAccountInfo"), "OnlineStoreType")
        .and_then(Value::as_str)
        .map(enum_label)
        .filter(|label| !label.is_empty() && label.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map(|label| label.to_ascii_lowercase());
    let language = |key: &str| {
        name(entry(strings, key)).filter(|code| {
            code.len() <= 16 && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    };
    Profile {
        file: mask_ids(&candidate.file.relative_path),
        from_backup: candidate.backup,
        save_version: save_version(top("SaveFileVersionInfo")),
        store,
        language: language("Language"),
        voice_language: language("Voice"),
        ending_reached: option("ReachedEnding").is_some_and(|v| v > 0),
        fusion_ending_reached: option("ReachedFusionEnding").is_some_and(|v| v > 0),
        demo_cleared: flag(entry(bools, "TrialCleared")),
        options: Options {
            action_assist: option("ActionAssist"),
            qte_force_success: option("QTEForceSuccess"),
            auto_lock_on: option("AutoLockOn"),
            fishing_assist: option("FishingAssist"),
            puzzle_time_limit: option("PuzzleTimeLimit"),
            easy_platform_action: option("Accessibility_EasyPlatformAction"),
            item_auto_interaction: option("ItemAutoInteraction"),
            event_contents: option("EventContents"),
            dlc_contents: option("DLCContents"),
        },
        boss_challenge: read_boss_challenge(top("BossChallengeData")),
        integrity: integrity(candidate, wrapper, save, SETTING_CLASS),
    }
}

fn read_boss_challenge(data: Option<&Value>) -> BossChallenge {
    let stages: Vec<BossStage> = list(get(data, "StageArray"))
        .iter()
        .filter_map(|stage| {
            let records = list(stage.get("BestRecordArray"))
                .iter()
                .take(8)
                .map(read_boss_record)
                .collect();
            Some(BossStage {
                id: name(stage.get("StageAlias"))?,
                unlocked: flag(stage.get("bUnlock")),
                records,
            })
        })
        .collect();
    BossChallenge {
        hard_mode_available: flag(get(data, "bAvailableHardMode")),
        maximum_preset_available: flag(get(data, "bAvailableMaximumPreset")),
        new_game_plus_preset_available: flag(get(data, "bAvailableNewGamePlusPreset")),
        stages_unlocked: stages.iter().filter(|stage| stage.unlocked).count() as u32,
        stages_cleared: stages
            .iter()
            .filter(|stage| stage.records.iter().any(|record| record.cleared))
            .count() as u32,
        stages,
    }
}

fn read_boss_record(record: &Value) -> BossRecord {
    let label = |key: &str| {
        record
            .get(key)
            .and_then(Value::as_str)
            .map(enum_label)
            .unwrap_or("")
    };
    let difficulty = match label("DifficultyType") {
        "HardMode" => "hard",
        "StoryMode" | "EasyMode" => "story",
        _ => "normal",
    };
    let preset = match label("BossChallengePresetType") {
        "Maximum" => "maximum",
        "MaximumWithNewGamePlus" => "maximum_with_new_game_plus",
        "Minimum" => "minimum",
        _ => "last_save_slot",
    };
    let number = |key: &str| count(int(record.get(key)));
    BossRecord {
        difficulty,
        preset,
        cleared: flag(record.get("bClear")),
        time_ms: millis(float(record.get("TotalPlayTime"))).unwrap_or(0),
        cleared_at_local_ms: ticks_ms(record.get("BossClearDate")),
        suit_equipped: flag(record.get("bEquipSuitItem")),
        damage: u64::from(rounded(float(record.get("PlayerAccumulatedDamage")))),
        perfect_parries: number("PrefectParryCount"),
        perfect_dodges: number("PerfectDodgeCount"),
        tachy_modes: number("TachyModePlayCount"),
        bullets_used: number("UseBulletCount"),
        grenades_used: number("UseGrenadeCategoryItemCount"),
        potions_used: number("UsePositionCategoryItemCount"),
    }
}
