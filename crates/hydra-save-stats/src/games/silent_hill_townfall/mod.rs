//! SILENT HILL: Townfall (Screen Burn / Annapurna, Unreal Engine 5.6.1,
//! Steam 1636440).
//!
//! Saves live in `%LOCALAPPDATA%/Townfall/Saved/SaveGames/`. Every file is a
//! plain GVAS file (object version 1017, no compression, encryption or
//! checksum) of class `/Script/NCSaveGameCore.SaveData`:
//! - `SaveGame.sav`: the autosave the game continues from.
//! - `SaveGameSlot<n>.sav`: manual saves.
//! - `ProfileData.sav`: lifetime totals for the profile.
//! - `DisplaySettings.sav` (same class) and `EnhancedInputUserSettings.sav`
//!   hold settings and are not read.
//!
//! The save object has `SaveDateTimeTicks` (local time), `TotalTimePlayed`
//! (game saves only) and four maps from name to value: `SavedBoolMap`,
//! `SavedIntMap`, `SavedFloatMap` and `SavedStringMap`. Game saves keep the
//! current playthrough's counters under `TFPC_*` keys; the profile keeps
//! the same counters summed over every playthrough under `Total_*` keys.
//! Unreal writes a map entry only once it is set, so a missing counter is 0.
//!
//! The newest game save (by `SaveDateTimeTicks`) is the playthrough. Only
//! the first few kilobytes of each are read to find it; then that one file
//! is read in full; if it breaks off or holds a value the reader cannot
//! decode (which would lose a whole map), the next newest. Snapshots can hold
//! stale copies of the same files in a second folder; the save clock picks
//! the live one. Files with the same save clock, play time and size are taken
//! for copies of one save and count once, but each is kept: when the first
//! fails the full read, its copies are read before the next newest. Steam
//! emulator copies (`remote/savegame.sav`) are not GVAS and are skipped.
//!
//! Checked on real saves: every profile total is at least the newest game
//! save's counter; per character the kills by enemy type add up to that
//! character's kill count; counters never go down between saves of one
//! playthrough; `UnlockedNewGamePlus` is set exactly when the endings
//! bitmask is not 0; the lowest difficulties of a playthrough only go down
//! and never exceed the current setting. The per-mission record times are
//! not known and are not read.
//!
//! Ending names: the game saves keep the ending score (`BPGVM_EndingScore`,
//! the sum of four `BPGVM_Weighted*` terms on every real save) and its
//! thresholds (`BPGVM_BadEnding` 0, `BPGVM_GoodEnding` 20). The score is
//! filled in during the last playable mission (`Returning`; 0 in every
//! earlier save), and on every real profile with an ending the finished
//! run's score matches the bit: below 0 with bit 1, the guides' "Abandoned";
//! above 20 with bit 2, "Justice". The other bits are never set and get no
//! name. The score itself is not output.
//!
//! Sources:
//! - mbouron/townfall-save-editor (MIT-0,
//!   https://github.com/mbouron/townfall-save-editor): the file layout, the
//!   key prefixes, the distance unit and the mission table in
//!   `missions.rs`. No code is taken from it.
//! - Gluitina/silenthill-townfall-collectible-checker (no license; facts
//!   only, https://github.com/Gluitina/silenthill-townfall-collectible-checker):
//!   the collectible totals and that postcards are the special
//!   collectables.
//! - PowerPyx's endings guide (the ending names and score bands) and
//!   KeenGamer's (the same names; discoveries raise the score and kills
//!   lower it, as the save's weighted terms do).

mod document;
mod missions;

use std::collections::{BTreeSet, HashMap};

use crate::formats::gvas::{self, SaveGame, Value};
use crate::source::SaveFile;
use document::*;

pub const GAME: crate::Game = crate::Game {
    slug: "silent-hill-townfall",
    contract_version: 1,
    steam_app_ids: &["1636440"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Game saves are 0.2-1.5 MB (after 21 hours); anything far bigger is not
/// one. At most `MAX_FULL_READS` saves are read this far (and their copies,
/// only when a read fails).
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// Profiles are under 16 KB.
const MAX_PROFILE_BYTES: u64 = 1024 * 1024;
/// Enough for the header, `SaveDateTimeTicks` and `TotalTimePlayed`.
const PREFIX_BYTES: u64 = 8 * 1024;
/// Game saves considered in one snapshot.
const MAX_SAVES: usize = 64;
/// Saves (distinct save clock, play time and size) read in full before
/// giving up on a snapshot.
const MAX_FULL_READS: usize = 3;
/// Presumed copies kept per save, besides the first file seen: each is read
/// in full only when the files before it fail.
const MAX_COPIES: usize = 2;
/// Kill-by-type entries per character.
const MAX_KILL_TYPES: u32 = 16;
/// The characters with kill counters: the name in the keys and the code
/// written out.
const CHARACTERS: [(&str, &str); 2] = [("Simon", "simon"), ("Richard", "richard")];
/// Distinct ids counted per collectible kind.
const MAX_IDS: usize = 4096;
const SAVE_CLASS: &str = "/Script/NCSaveGameCore.SaveData";
/// The start of a manual save's name, `SaveGameSlot<n>.sav`.
const SLOT_PREFIX: &str = "SaveGameSlot";
/// Digits in a manual save's slot number.
const MAX_SLOT_DIGITS: usize = 3;
/// Digits of a `TimePlayed_CurrentMissionID` read as a mission id.
const MAX_MISSION_ID_DIGITS: usize = 5;
/// Distances are stored in centimetres, Unreal's unit.
const CM_PER_METRE: f64 = 100.0;
/// `PhoneNumbersCalledBitmask` keeps the phone numbers in bits 1 to
/// `PHONE_NUMBERS_TOTAL`; bit 0 is not one of them.
const PHONE_FIRST_BIT: u32 = 1;
/// The phone-number bits once shifted down by `PHONE_FIRST_BIT` (`0x1fff`).
const PHONE_BITS: u32 = (1 << PHONE_NUMBERS_TOTAL) - 1;
/// Collectibles counted by distinct id, by key (`<prefix><kind><n>`), in
/// the order of `Collectibles`.
const ID_KINDS: [&str; 4] = [
    "DiscoveriesFound_",
    "WaypointSignalsTuned_",
    "TransceiversTuned_",
    "ResourceContainersUnlocked_",
];
/// Longest code `snake` accepts.
const MAX_CODE_LEN: usize = 48;
/// Room `snake` reserves for the underscores it inserts.
const SNAKE_EXTRA_CAPACITY: usize = 8;
/// `Total_EndingsAchievedBitmask` bits that real saves tie to an ending by
/// its score (see `Endings` in `document.rs`), as codes for the widget to
/// name.
const ENDING_IDS: [(u32, &str); 2] = [(1, "abandoned"), (2, "justice")];

// Collectible totals from the checker's tables. Public guides (PowerPyx,
// allthings.how) give the same: 85 documents, 15 strange postcards, 13
// phone numbers, 7 lock boxes, and 19 "CRTV signals", which are the 10
// waypoint signals and 9 transceivers together (139 collectibles in all).
const DOCUMENTS_TOTAL: u32 = 85;
const WAYPOINT_SIGNALS_TOTAL: u32 = 10;
const TRANSCEIVERS_TOTAL: u32 = 9;
const LOCK_BOXES_TOTAL: u32 = 7;
const PHONE_NUMBERS_TOTAL: u32 = 13;
const POSTCARDS_TOTAL: u32 = 15;

/// One save: the first file seen with its save clock, play time and size,
/// and the later ones that match it, which are presumed copies.
struct Candidate<'a> {
    file: &'a SaveFile,
    /// In snapshot order, at most `MAX_COPIES`.
    copies: Vec<&'a SaveFile>,
    ticks: i64,
    playtime: f64,
}

impl<'a> Candidate<'a> {
    /// The first file, then its copies: the order they are read in full.
    fn files(&self) -> impl Iterator<Item = &'a SaveFile> + '_ {
        std::iter::once(self.file).chain(self.copies.iter().copied())
    }
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut profiles: Vec<Candidate> = Vec::new();
    for file in files {
        let name = file.file_name();
        let is_game = game_file(name).is_some();
        if !is_game && !name.eq_ignore_ascii_case("ProfileData.sav") {
            continue;
        }
        let list = if is_game {
            &mut candidates
        } else {
            &mut profiles
        };
        if list.len() >= MAX_SAVES {
            continue;
        }
        let Ok(prefix) = file.read_prefix(PREFIX_BYTES) else {
            continue;
        };
        if !gvas::is_gvas(&prefix) {
            continue;
        }
        let Some(head) = gvas::parse(&prefix) else {
            continue;
        };
        if head.header.save_class != SAVE_CLASS {
            continue;
        }
        let ticks = head
            .get("SaveDateTimeTicks")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let playtime = head
            .get("TotalTimePlayed")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        // Copies of one file in two folders count once, but are kept: a
        // damaged copy can match the intact one up to here.
        match list.iter_mut().find(|seen| {
            seen.ticks == ticks
                && seen.playtime.to_bits() == playtime.to_bits()
                && seen.file.size == file.size
        }) {
            Some(seen) if seen.copies.len() < MAX_COPIES => seen.copies.push(file),
            Some(_) => {}
            None => list.push(Candidate {
                file,
                copies: Vec::new(),
                ticks,
                playtime,
            }),
        }
    }
    if candidates.is_empty() && profiles.is_empty() {
        return None;
    }
    newest_first(&mut candidates);
    newest_first(&mut profiles);

    let saves = u32::try_from(candidates.len()).unwrap_or(u32::MAX);
    let playthrough = candidates
        .iter()
        .take(MAX_FULL_READS)
        .flat_map(Candidate::files)
        .find_map(|file| {
            let save = read_full(
                file,
                MAX_FILE_BYTES,
                &["SavedBoolMap"],
                &["SavedIntMap", "SavedFloatMap", "SavedStringMap"],
            )?;
            Some(read_playthrough(file, &save, saves))
        });
    let lifetime = profiles
        .iter()
        .take(MAX_FULL_READS)
        .flat_map(Candidate::files)
        .find_map(|file| {
            let save = read_full(
                file,
                MAX_PROFILE_BYTES,
                &[],
                &["SavedFloatMap", "SavedStringMap"],
            )?;
            Some(read_lifetime(&save))
        });
    if playthrough.is_none() && lifetime.is_none() {
        return None;
    }
    serde_json::to_value(Document {
        playthrough,
        lifetime,
    })
    .ok()
}

fn newest_first(list: &mut [Candidate]) {
    list.sort_by(|a, b| {
        b.ticks
            .cmp(&a.ticks)
            .then(b.file.modified_at_ms.cmp(&a.file.modified_at_ms))
            .then(a.file.relative_path.cmp(&b.file.relative_path))
    });
}

/// `SaveGame.sav` or `SaveGameSlot<n>.sav`, spelled as the game spells
/// it; `None` for any other name.
fn game_file(name: &str) -> Option<String> {
    let stem = strip_suffix_ci(name, ".sav")?;
    if stem.eq_ignore_ascii_case("SaveGame") {
        return Some("SaveGame.sav".to_owned());
    }
    let digits = stem
        .get(..SLOT_PREFIX.len())
        .filter(|head| head.eq_ignore_ascii_case(SLOT_PREFIX))
        .and_then(|_| stem.get(SLOT_PREFIX.len()..))?;
    ((1..=MAX_SLOT_DIGITS).contains(&digits.len())
        && digits.bytes().all(|byte| byte.is_ascii_digit()))
    .then(|| format!("{SLOT_PREFIX}{digits}.sav"))
}

fn strip_suffix_ci<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = text.len().checked_sub(suffix.len())?;
    let (stem, tail) = (text.get(..cut)?, text.get(cut..)?);
    tail.eq_ignore_ascii_case(suffix).then_some(stem)
}

/// A whole save that passes every check: read to its last byte, every value
/// decoded, the save clock and the `required` maps present (every real save
/// has them). Every value sits in the four maps, so an unreadable value
/// would lose a whole map and leave counters reading 0: such a file fails.
fn read_full(file: &SaveFile, limit: u64, skip: &[&str], required: &[&str]) -> Option<SaveGame> {
    let bytes = file.read_prefix(limit).ok()?;
    if !gvas::is_gvas(&bytes) {
        return None;
    }
    let save = gvas::parse_skipping(&bytes, skip)?;
    let present = |name: &str| save.get(name).is_some();
    (save.complete
        && save.unknown_values == 0
        && save.trailing_bytes == 0
        && save.header.save_class == SAVE_CLASS
        && present("SaveDateTimeTicks")
        && required.iter().all(|name| present(name)))
    .then_some(save)
}

// ---- the four maps ----

#[derive(Default)]
struct Maps<'a> {
    ints: HashMap<&'a str, i64>,
    floats: HashMap<&'a str, f64>,
    strings: HashMap<&'a str, &'a str>,
    bools: HashMap<&'a str, bool>,
}

impl<'a> Maps<'a> {
    fn of(save: &'a SaveGame) -> Self {
        let mut maps = Maps::default();
        for (key, value) in entries(save, "SavedIntMap") {
            if let Some(value) = value.as_i64() {
                maps.ints.insert(key, value);
            }
        }
        for (key, value) in entries(save, "SavedFloatMap") {
            if let Some(value) = value.as_f64() {
                maps.floats.insert(key, value);
            }
        }
        for (key, value) in entries(save, "SavedStringMap") {
            if let Some(value) = value.as_str() {
                maps.strings.insert(key, value);
            }
        }
        for (key, value) in entries(save, "SavedBoolMap") {
            if let Some(value) = value.as_bool() {
                maps.bools.insert(key, value);
            }
        }
        maps
    }

    fn count(&self, key: &str) -> u32 {
        self.ints
            .get(key)
            .map_or(0, |&value| u32::try_from(value.max(0)).unwrap_or(u32::MAX))
    }

    /// A non-negative float (seconds), in whole units.
    fn amount(&self, key: &str) -> u64 {
        whole(self.floats.get(key).copied())
    }

    /// A distance (stored in centimetres), in whole metres.
    fn metres(&self, key: &str) -> u64 {
        whole(self.floats.get(key).map(|cm| cm / CM_PER_METRE))
    }

    fn code(&self, key: &str) -> Option<String> {
        self.strings.get(key).and_then(|value| snake(value))
    }
}

/// A finite value above 0 in whole units, clamped to `MAX_AMOUNT`; else 0.
fn whole(value: Option<f64>) -> u64 {
    value
        .filter(|value| value.is_finite() && *value > 0.0)
        .map_or(0, |value| value.min(MAX_AMOUNT as f64) as u64)
}

fn entries<'a>(save: &'a SaveGame, name: &str) -> impl Iterator<Item = (&'a str, &'a Value)> {
    save.get(name)
        .and_then(Value::as_map)
        .unwrap_or(&[])
        .iter()
        .filter_map(|(key, value)| Some((key.as_str()?, value)))
}

/// `StoryMode` to `story_mode`; `None` for anything that is not a short
/// alphanumeric code (an enum prefix such as `EType::` is dropped).
fn snake(text: &str) -> Option<String> {
    let text = text.rsplit("::").next().unwrap_or(text);
    if text.is_empty()
        || text.len() > MAX_CODE_LEN
        || text == "None"
        || !text.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return None;
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len() + SNAKE_EXTRA_CAPACITY);
    for (index, &byte) in bytes.iter().enumerate() {
        if byte.is_ascii_uppercase() && index > 0 {
            let before = bytes.get(index - 1).copied().unwrap_or(b'_');
            let after = bytes.get(index + 1).copied().unwrap_or(b'_');
            if before.is_ascii_lowercase()
                || before.is_ascii_digit()
                || (before.is_ascii_uppercase() && after.is_ascii_lowercase())
            {
                out.push('_');
            }
        }
        out.push(char::from(byte.to_ascii_lowercase()));
    }
    Some(out)
}

fn local_ms(ticks: Option<i64>) -> Option<i64> {
    gvas::ticks_to_unix_ms(ticks.filter(|&ticks| ticks > 0)?)
}

fn integrity(save: &SaveGame) -> Integrity {
    Integrity {
        complete: save.complete,
        unknown_values: save.unknown_values,
        trailing_bytes: u64::try_from(save.trailing_bytes).unwrap_or(u64::MAX),
    }
}

// ---- documents ----

fn read_playthrough(file: &SaveFile, save: &SaveGame, saves: u32) -> Playthrough {
    let maps = Maps::of(save);
    let mission = maps
        .strings
        .get("TimePlayed_CurrentMissionID")
        .filter(|text| {
            (1..=MAX_MISSION_ID_DIGITS).contains(&text.len())
                && text.bytes().all(|b| b.is_ascii_digit())
        })
        .and_then(|text| text.parse::<u32>().ok())
        .map(|id| {
            let known = missions::mission(id);
            Mission {
                id,
                order: known.map(|(order, _)| order),
                name: known.map(|(_, name)| name),
            }
        });
    let missions_completed = missions::MISSIONS
        .iter()
        .filter(|(id, _, _)| {
            maps.strings
                .get(format!("TFMM_Mission{id}_SaveState").as_str())
                .is_some_and(|state| *state == "Completed")
        })
        .count();
    Playthrough {
        file: game_file(file.file_name()).unwrap_or_default(),
        saves,
        saved_at_local_ms: local_ms(save.get("SaveDateTimeTicks").and_then(Value::as_i64)),
        playtime_seconds: whole(save.get("TotalTimePlayed").and_then(Value::as_f64)),
        lowest_difficulty: maps.code("LowestDifficulty_CurrentPlaythrough"),
        lowest_puzzle_difficulty: maps.code("LowestPuzzleDifficulty_CurrentPlaythrough"),
        character: maps.code("TFPC_PlayerCharacterType"),
        mission,
        missions_completed: u32::try_from(missions_completed).unwrap_or(0),
        missions_total: u32::try_from(missions::MISSIONS.len()).unwrap_or(0),
        deaths: maps.count("Deaths_CurrentPlaythrough"),
        times_spotted: maps.count("TFPC_NumTimesSpotted"),
        combat: combat(&maps, "TFPC_"),
        activity: activity(&maps, "TFPC_"),
        collectibles: collectibles(&maps, "TFPC_", true),
        integrity: integrity(save),
    }
}

fn read_lifetime(save: &SaveGame) -> Lifetime {
    let maps = Maps::of(save);
    let mask = maps
        .ints
        .get("Total_EndingsAchievedBitmask")
        .map_or(0, |&mask| mask as u32);
    let record = maps
        .floats
        .get("TimePlayed_TotalRecord")
        .copied()
        .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
        .map(|seconds| seconds.min(MAX_AMOUNT as f64) as u64);
    Lifetime {
        saved_at_local_ms: local_ms(save.get("SaveDateTimeTicks").and_then(Value::as_i64)),
        playtime_seconds: maps.amount("Total_TimePlayed"),
        record_playtime_seconds: record,
        endings: Endings {
            count: mask.count_ones(),
            bits: (0..u32::BITS)
                .filter(|bit| mask & (1 << bit) != 0)
                .collect(),
            ids: ENDING_IDS
                .iter()
                .filter(|(bit, _)| mask & (1 << bit) != 0)
                .map(|&(_, name)| name)
                .collect(),
        },
        new_game_plus_unlocked: maps
            .bools
            .get("UnlockedNewGamePlus")
            .copied()
            .unwrap_or(false),
        difficulty: maps.code("DifficultyType"),
        puzzle_difficulty: maps.code("PuzzleDifficultyType"),
        combat: combat(&maps, "Total_"),
        activity: activity(&maps, "Total_"),
        collectibles: collectibles(&maps, "Total_", false),
        integrity: integrity(save),
    }
}

fn combat(maps: &Maps, prefix: &str) -> Combat {
    let count = |name: &str| maps.count(&format!("{prefix}{name}"));
    let mut kills_by_type = Vec::new();
    for (character, by) in CHARACTERS {
        for index in 0..MAX_KILL_TYPES {
            let key = format!("{prefix}NumEnemiesOfTypeKilledBy{character}_{index}");
            let Some(enemy) = maps.code(&format!("{key}_Type")) else {
                continue;
            };
            kills_by_type.push(KillsByType {
                enemy,
                by,
                count: maps.count(&format!("{key}_Count")),
            });
        }
    }
    Combat {
        enemies_killed: count("NumEnemiesKilled"),
        enemies_killed_by_simon: count("NumEnemiesKilledBySimon"),
        enemies_killed_by_richard: count("NumEnemiesKilledByRichard"),
        kills_by_type,
        pistol_shots: count("NumPistolShotsFired"),
        flare_gun_shots: count("NumFlareGunShotsFired"),
        shotgun_shots: count("NumShotgunShotsFired"),
        plank_swings: count("NumPlankSwings"),
        pipe_swings: count("NumPipeSwings"),
        grapples_escaped: count("NumGrapplesEscaped"),
    }
}

fn activity(maps: &Maps, prefix: &str) -> Activity {
    let count = |name: &str| maps.count(&format!("{prefix}{name}"));
    Activity {
        saves_created: count("NumSavesCreated"),
        health_items_used: count("NumHealthItemsUsed"),
        cannula_refills: count("NumCannulaRefills"),
        items_crafted: count("NumItemsCrafted"),
        objects_thrown: count("NumObjectsThrown"),
        enemies_distracted_by_noise_maker: count("NumEnemiesDistractedByNoiseMaker"),
        enemies_distracted_by_throwable: count("NumEnemiesDistractedByThrowable"),
        environment_distractions: count("NumEnvDistractions"),
        distance_walked_meters: maps.metres(&format!("{prefix}DistanceWalked")),
        distance_run_meters: maps.metres(&format!("{prefix}DistanceRun")),
        time_hiding_seconds: maps.amount(&format!("{prefix}TimeSpentHiding")),
    }
}

fn collectibles(maps: &Maps, prefix: &str, game: bool) -> Collectibles {
    let mut found: [BTreeSet<&str>; ID_KINDS.len()] = Default::default();
    for (key, value) in &maps.strings {
        let Some(rest) = key.strip_prefix(prefix) else {
            continue;
        };
        for (kind, set) in ID_KINDS.iter().zip(found.iter_mut()) {
            let Some(index) = rest.strip_prefix(kind) else {
                continue;
            };
            if !index.is_empty()
                && index.bytes().all(|byte| byte.is_ascii_digit())
                && !value.is_empty()
                && set.len() < MAX_IDS
            {
                set.insert(value);
            }
        }
    }
    let progress = |found: u32, total: u32| Progress {
        found: found.min(MAX_PROGRESS),
        total,
    };
    let distinct = |set: &BTreeSet<&str>| u32::try_from(set.len()).unwrap_or(u32::MAX);
    let phones = maps
        .ints
        .get(&*format!("{prefix}PhoneNumbersCalledBitmask"))
        .map_or(0, |&mask| ((mask as u32) >> PHONE_FIRST_BIT) & PHONE_BITS);
    let [documents, signals, transceivers, boxes] = &found;
    Collectibles {
        documents: progress(distinct(documents), DOCUMENTS_TOTAL),
        waypoint_signals: progress(distinct(signals), WAYPOINT_SIGNALS_TOTAL),
        transceivers: progress(distinct(transceivers), TRANSCEIVERS_TOTAL),
        lock_boxes: progress(distinct(boxes), LOCK_BOXES_TOTAL),
        phone_numbers: progress(phones.count_ones(), PHONE_NUMBERS_TOTAL),
        strange_postcards: game.then(|| {
            progress(
                maps.count("TFPC_NumSpecialCollectablesFound"),
                POSTCARDS_TOTAL,
            )
        }),
    }
}
