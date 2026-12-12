//! SILENT HILL f (NeoBards / Konami, Unreal Engine 5.4.2, Steam 2947440).
//!
//! Saves live in `%LOCALAPPDATA%/SHf/Saved/SaveGames/<steam id>/`, all plain
//! GVAS files (object version 1012, no compression, encryption or
//! checksum):
//! - `SaveSlot<n>.sav` (`/Script/GameNoce.NoceSaveGame`, 0.15-7 MB): one
//!   save. Slots 100 to 102 are the game's rotating autosaves, the others
//!   manual saves.
//! - `SaveSlotSystem.sav` (`NoceSystemSaveGame`): settings and state shared
//!   by every slot.
//! - `SaveSlot_System.sav` holds only a settings flag and is not read.
//!
//! The newest slot (by `SaveDate`) is the playthrough. Only the first
//! kilobytes of each slot are read to find it; then that one file is read
//! in full (if it breaks off, the next newest). Files with the same
//! `SaveDate` and size are taken for copies of one save (the same file in
//! two folders) and count once, but each is kept: when the first fails the
//! full read, its copies are read before the next newest. `SaveGameName`
//! holds the Steam id and is never read. Fields that come from a nested
//! list (see below) are left out when that list does not read to its end.
//!
//! Play time, the progress tag, difficulties, the manual save count, the
//! clear flag and the endings bitmask are top-level fields. Most of the
//! rest sits in records whose `Data` byte array holds one serialized object
//! (control byte, tagged properties, the object guid flag and 0 or 4 more
//! bytes): the player state, its inventory component and the subsystems.
//! The achievement subsystem's `GameRecord` list is the game's own trophy
//! bookkeeping, one `NoceRecordStatus` per record with `CurrentCount` and
//! `TargetCount`. The megabytes of level actor state are skipped.
//!
//! Unreal writes a property only when it differs from the class default, so
//! a missing counter is 0 and a missing difficulty is `Easy` (value 0).
//!
//! Checked on real saves: the chapter in `GameProgressTag` equals the
//! highest completed `Progress_Ch<n>` record, or is one more; `GameplayTime`
//! equals the clock subsystem's `GameTimeSeconds` within a second;
//! `KillInLightRoomCh6_Easy` counts kills only when `ActionLevel` is absent
//! and `_Normal` only when it is `Normal`; the upgrade levels match the
//! `MaxHealth`/`MaxStamina`/`MaxSanity` records in 543 of 552 cases;
//! bosses' `Beat*` records complete only from the chapter of their fight;
//! `EndingClearedBit` 1 goes with a complete `ReachEndA` record, and no save
//! holds another bit or another complete `ReachEnd*` record. The save
//! format keeps no game-over count (`GameOverCount` is never written) and
//! no ending type of the round, and nothing names the chapters, so none of
//! these are read.
//!
//! Bit 0 of `EndingClearedBit` is named "Coming Home to Roost": the ending
//! every first playthrough reaches (PowerPyx, silenthillmemories.net, PC
//! Gamer), so the one ending every finished save holds. The other bits are
//! never set on real saves and get no name.
//!
//! Sources (facts only):
//! - descawed/shf-save-editor (no license,
//!   https://github.com/descawed/shf-save-editor): the file layout, the
//!   nested `Data` lists and their footers, and that a missing difficulty
//!   is the lowest.
//! - The game's SDK dump in hhkbble/refix (no license,
//!   https://github.com/hhkbble/refix): the save classes, `NoceRecordStatus`,
//!   the difficulty enums and `ENoceEndingType`.

mod document;

use std::collections::HashMap;

use crate::formats::gvas::{self, Property, PropertyList, SaveGame, Value, field};
use crate::source::SaveFile;
use document::*;

pub const GAME: crate::Game = crate::Game {
    slug: "silent-hill-f",
    contract_version: 1,
    steam_app_ids: &["2947440"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Slots seen are up to 7.1 MB. At most `MAX_FULL_READS` saves are read
/// this far (and their copies, only when a read fails).
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// System saves are under 8 KB.
const MAX_SYSTEM_BYTES: u64 = 1024 * 1024;
/// Enough for the header and `SaveDate` (under 2 KB in).
const PREFIX_BYTES: u64 = 16 * 1024;
/// Slot files considered in one snapshot.
const MAX_SLOTS: usize = 256;
/// Saves (distinct `SaveDate` and size) read in full before giving up on a
/// snapshot.
const MAX_FULL_READS: usize = 2;
/// Presumed copies kept per save, besides the first file seen: each is read
/// in full only when the files before it fail.
const MAX_COPIES: usize = 2;
/// Digits in a slot number (`SaveSlot0.sav` to `SaveSlot999.sav`).
const MAX_SLOT_DIGITS: usize = 3;
/// .NET ticks (100 ns) per second, the unit of `GameplayTime`.
const TICKS_PER_SECOND: f64 = 1e7;
/// Longest `GameProgressTag` kept (the schema's bound).
const MAX_TAG_LEN: usize = 128;
/// Digits of the chapter number in `Progress.Story.Ch<nn>`.
const MAX_CHAPTER_DIGITS: usize = 2;
/// Bytes some classes write after a nested list's `None` terminator (the
/// object guid flag and 0 or 4 more bytes): a list ending in more is not
/// used.
const NESTED_FOOTER_BYTES: usize = 4;
/// Bosses listed at most (the schema's bound).
const MAX_BOSSES: usize = 32;
/// Longest code `snake` accepts.
const MAX_CODE_LEN: usize = 48;
/// Room `snake` reserves for the underscores it inserts.
const SNAKE_EXTRA_CAPACITY: usize = 8;
/// Biggest nested `Data` list read (the inventory is about 15 KB, the
/// player state 85 KB, the achievement subsystem 87 KB).
const MAX_NESTED_BYTES: usize = 4 * 1024 * 1024;
/// Records looked at in one `GameRecord` list (115 in every save).
const MAX_RECORDS: usize = 1024;
/// `EndingClearedBit` bits that real saves tie to an ending (see `Endings`
/// in `document.rs`), as codes for the widget to name.
const ENDING_IDS: [(u32, &str); 1] = [(0, "coming_home_to_roost")];
const SLOT_CLASS: &str = "/Script/GameNoce.NoceSaveGame";
const SYSTEM_CLASS: &str = "/Script/GameNoce.NoceSystemSaveGame";
/// Top-level properties no field needs; the level actors are megabytes.
const SKIP: &[&str] = &[
    "LevelActorRecord",
    "HistoryProgressTag",
    "HistoryAdditionalProgressTag",
    "CheckPointProgressTag",
    "CheckPointRecord",
    "HinakoRecord",
    "ClawRecord",
];

/// One save: the first slot file seen with its `SaveDate` and size, and the
/// later ones that match it, which are presumed copies.
struct Candidate<'a> {
    file: &'a SaveFile,
    /// In snapshot order, at most `MAX_COPIES`.
    copies: Vec<&'a SaveFile>,
    ticks: i64,
}

impl<'a> Candidate<'a> {
    /// The first file, then its copies: the order they are read in full.
    fn files(&self) -> impl Iterator<Item = &'a SaveFile> + '_ {
        std::iter::once(self.file).chain(self.copies.iter().copied())
    }
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut slots: Vec<Candidate> = Vec::new();
    let mut systems: Vec<&SaveFile> = Vec::new();
    for file in files {
        let name = file.file_name();
        if slot_file(name).is_some() {
            if slots.len() >= MAX_SLOTS {
                continue;
            }
            let Some(ticks) = slot_date(file) else {
                continue;
            };
            // Copies of one file in two folders count once, but are kept: a
            // damaged copy can match the intact one up to here.
            match slots
                .iter_mut()
                .find(|seen| seen.ticks == ticks && seen.file.size == file.size)
            {
                Some(seen) if seen.copies.len() < MAX_COPIES => seen.copies.push(file),
                Some(_) => {}
                None => slots.push(Candidate {
                    file,
                    copies: Vec::new(),
                    ticks,
                }),
            }
        } else if name.eq_ignore_ascii_case("SaveSlotSystem.sav") && systems.len() < MAX_SLOTS {
            systems.push(file);
        }
    }
    if slots.is_empty() && systems.is_empty() {
        return None;
    }
    slots.sort_by(|a, b| {
        b.ticks
            .cmp(&a.ticks)
            .then(b.file.modified_at_ms.cmp(&a.file.modified_at_ms))
            .then(a.file.relative_path.cmp(&b.file.relative_path))
    });
    let saves = u32::try_from(slots.len()).unwrap_or(u32::MAX);
    let mut chosen_dir = None;
    let playthrough = slots
        .iter()
        .take(MAX_FULL_READS)
        .flat_map(Candidate::files)
        .find_map(|file| {
            let bytes = file.read_prefix(MAX_FILE_BYTES).ok()?;
            let save = read_gvas(
                &bytes,
                SLOT_CLASS,
                SKIP,
                &[
                    "SaveDate",
                    "GameProgressTag",
                    "PlayerStateRecord",
                    "SubsystemRecord",
                ],
            )?;
            chosen_dir = Some(file.parent_dir());
            Some(read_playthrough(file, &save, saves))
        });

    // The system save next to the chosen slot, else the newest.
    systems.sort_by(|a, b| {
        let near = |file: &SaveFile| Some(file.parent_dir()) == chosen_dir;
        near(b)
            .cmp(&near(a))
            .then(b.modified_at_ms.cmp(&a.modified_at_ms))
            .then(a.relative_path.cmp(&b.relative_path))
    });
    let system = systems.iter().take(MAX_FULL_READS).find_map(|file| {
        let bytes = file.read_prefix(MAX_SYSTEM_BYTES).ok()?;
        let save = read_gvas(&bytes, SYSTEM_CLASS, &[], &[])?;
        Some(System {
            endings_cleared: endings(save.get("EndingClearedBit")),
            integrity: Integrity {
                complete: save.complete,
                unknown_values: save.unknown_values,
                trailing_bytes: u64::try_from(save.trailing_bytes).unwrap_or(u64::MAX),
                nested_lists: 0,
                nested_incomplete: 0,
            },
        })
    });
    if playthrough.is_none() && system.is_none() {
        return None;
    }
    serde_json::to_value(Document {
        playthrough,
        system,
    })
    .ok()
}

/// `SaveSlot<n>.sav`.
fn slot_file(name: &str) -> Option<String> {
    let digits = strip_ci(name, "SaveSlot", ".sav")?;
    ((1..=MAX_SLOT_DIGITS).contains(&digits.len())
        && digits.bytes().all(|byte| byte.is_ascii_digit()))
    .then(|| format!("SaveSlot{digits}.sav"))
}

/// `text` without `prefix` and `suffix`, compared ignoring ASCII case.
fn strip_ci<'a>(text: &'a str, prefix: &str, suffix: &str) -> Option<&'a str> {
    let end = text.len().checked_sub(suffix.len())?;
    let head = text.get(..prefix.len())?;
    let tail = text.get(end..)?;
    if !head.eq_ignore_ascii_case(prefix) || !tail.eq_ignore_ascii_case(suffix) {
        return None;
    }
    text.get(prefix.len()..end)
}

/// `SaveDate` ticks from the first kilobytes of a slot.
fn slot_date(file: &SaveFile) -> Option<i64> {
    let prefix = file.read_prefix(PREFIX_BYTES).ok()?;
    if !gvas::is_gvas(&prefix) {
        return None;
    }
    let head = gvas::parse_skipping(&prefix, SKIP)?;
    if head.header.save_class != SLOT_CLASS {
        return None;
    }
    Some(head.get("SaveDate").and_then(Value::as_ticks).unwrap_or(0))
}

/// A save of `class` read to its last byte, with the `required` properties
/// (every real slot has them); byte arrays are kept whole.
fn read_gvas(bytes: &[u8], class: &str, skip: &[&str], required: &[&str]) -> Option<SaveGame> {
    if !gvas::is_gvas(bytes) {
        return None;
    }
    let save = gvas::parse_with_byte_arrays(bytes, skip)?;
    (save.complete
        && save.trailing_bytes == 0
        && save.header.save_class == class
        && required.iter().all(|name| save.get(name).is_some()))
    .then_some(save)
}

// ---- small readers ----

fn props(value: Option<&Value>) -> &[Property] {
    value.and_then(Value::as_struct).unwrap_or(&[])
}

fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_list).unwrap_or(&[])
}

fn count(value: Option<&Value>) -> u32 {
    value
        .and_then(Value::as_i64)
        .map_or(0, |value| u32::try_from(value.max(0)).unwrap_or(u32::MAX))
}

fn seconds(value: f64) -> u64 {
    if value.is_finite() && value > 0.0 {
        value.min(MAX_SECONDS as f64) as u64
    } else {
        0
    }
}

fn endings(value: Option<&Value>) -> Endings {
    let mask = value.and_then(Value::as_i64).unwrap_or(0) as u32;
    Endings {
        count: mask.count_ones(),
        bits: (0..u32::BITS)
            .filter(|bit| mask & (1 << bit) != 0)
            .collect(),
        ids: ENDING_IDS
            .iter()
            .filter(|(bit, _)| mask & (1 << bit) != 0)
            .map(|&(_, name)| name)
            .collect(),
    }
}

/// `OldDistrict` to `old_district`, `ENoceActionLevel::Normal` to
/// `normal`; `None` for anything that is not a short alphanumeric code.
fn snake(text: &str) -> Option<String> {
    let text = text.rsplit("::").next().unwrap_or(text);
    if text.is_empty()
        || text.len() > MAX_CODE_LEN
        || text == "None"
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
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

/// The `<nn>` of `Progress.Story.Ch<nn>...`.
fn chapter(tag: &str) -> Option<u32> {
    let rest = tag.strip_prefix("Progress.Story.Ch")?;
    let end = rest
        .bytes()
        .position(|byte| !byte.is_ascii_digit())
        .unwrap_or(rest.len());
    let digits = rest
        .get(..end)
        .filter(|digits| (1..=MAX_CHAPTER_DIGITS).contains(&digits.len()))?;
    digits.parse().ok().filter(|chapter| *chapter >= 1)
}

/// Reads the `Data` byte array of a record as a property list. A list
/// that breaks off, holds a value the reader cannot decode, or ends in more
/// than the footer some classes write (`NESTED_FOOTER_BYTES`) is not used: a
/// lost array would otherwise read as an empty one.
struct Nested {
    ue4: u32,
    ue5: u32,
    lists: u32,
    incomplete: u32,
    unknown: u32,
}

impl Nested {
    fn read(&mut self, record: &[Property]) -> Option<PropertyList> {
        let data = field(record, "Data")?.as_bytes()?;
        if data.is_empty() || data.len() > MAX_NESTED_BYTES {
            return None;
        }
        let list = gvas::parse_properties(data, self.ue4, self.ue5, true);
        self.lists = self.lists.saturating_add(1);
        match list {
            Some(list)
                if list.complete
                    && list.unknown_values == 0
                    && list.trailing_bytes <= NESTED_FOOTER_BYTES =>
            {
                Some(list)
            }
            other => {
                self.incomplete = self.incomplete.saturating_add(1);
                let unknown = other.map_or(0, |list| list.unknown_values);
                self.unknown = self.unknown.saturating_add(unknown);
                None
            }
        }
    }
}

fn class_is(record: &[Property], class: &str) -> bool {
    field(record, "Class")
        .and_then(Value::as_str)
        .and_then(|path| path.rsplit('.').next())
        .is_some_and(|name| name == class)
}

// ---- the playthrough ----

fn read_playthrough(file: &SaveFile, save: &SaveGame, saves: u32) -> Playthrough {
    let mut nested = Nested {
        ue4: save.header.ue4_version,
        ue5: save.header.ue5_version.unwrap_or(0),
        lists: 0,
        incomplete: 0,
        unknown: 0,
    };

    let player_record = props(save.get("PlayerStateRecord"));
    let player = nested.read(player_record);
    let inventory = list(field(player_record, "ComponentRecords"))
        .iter()
        .filter_map(Value::as_struct)
        .find(|record| class_is(record, "NocePlayerInventoryComponent"))
        .and_then(|record| nested.read(record));

    let subsystems: Vec<&[Property]> = list(save.get("SubsystemRecord"))
        .iter()
        .filter_map(Value::as_struct)
        .collect();
    let achievements = subsystems
        .iter()
        .find(|record| class_is(record, "NoceAchievementSubsystem"))
        .and_then(|record| nested.read(record));
    let clock = subsystems
        .iter()
        .find(|record| class_is(record, "NoceGameClockSubsystem"))
        .and_then(|record| nested.read(record));

    let records = game_records(achievements.as_ref());
    let progress = |name: &str| {
        records.get(name).map(|record| Progress {
            found: count(field(record, "CurrentCount")).min(MAX_PROGRESS),
            total: count(field(record, "TargetCount")).min(MAX_PROGRESS),
        })
    };
    let collections = (!records.is_empty()).then(|| Collections {
        hidden_omamori: progress("GetHiddenOmamoris"),
        drawn_omamori: progress("GetGachaOmamoris"),
        pockets: progress("GetAllPockets"),
    });
    let bosses_defeated = (!records.is_empty()).then(|| {
        let mut bosses: Vec<String> = records
            .iter()
            .filter(|(_, record)| {
                field(record, "IsCompleted")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            })
            .filter_map(|(name, _)| snake(name.strip_prefix("Beat")?))
            .collect();
        bosses.sort();
        bosses.truncate(MAX_BOSSES);
        bosses
    });

    let playtime = save
        .get("GameplayTime")
        .and_then(Value::as_ticks)
        .map(|ticks| seconds(ticks as f64 / TICKS_PER_SECOND))
        .or_else(|| {
            let list = clock.as_ref()?;
            Some(seconds(
                field(&list.properties, "GameTimeSeconds")?.as_f64()?,
            ))
        })
        .unwrap_or(0);
    let tag = save
        .get("GameProgressTag")
        .and_then(|tag| tag.get("TagName"))
        .and_then(Value::as_str)
        .filter(|tag| {
            (1..=MAX_TAG_LEN).contains(&tag.len())
                && tag
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.'))
        });
    // Only a missing property means the default: one that is there but
    // does not decode is left out, not taken for the lowest setting.
    let difficulty = |name: &str| match save.get(name) {
        None => Some("easy".to_owned()),
        Some(value) => value.as_str().and_then(snake),
    };
    let player_props = player.as_ref().map(|list| list.properties.as_slice());
    let upgrades = player_props.map(|player| Upgrades {
        health: count(field(player, "MaxHealthLevel")),
        stamina: count(field(player, "MaxStaminaLevel")),
        sanity: count(field(player, "MaxSanityLevel")),
    });
    let omamori_held = inventory.as_ref().map(|inventory| {
        u32::try_from(list(field(&inventory.properties, "Omamories")).len())
            .unwrap_or(u32::MAX)
            .min(MAX_PROGRESS)
    });

    Playthrough {
        file: slot_file(file.file_name()).unwrap_or_default(),
        saves,
        saved_at_local_ms: save
            .get("SaveDate")
            .and_then(Value::as_ticks)
            .filter(|&ticks| ticks > 0)
            .and_then(gvas::ticks_to_unix_ms),
        playtime_seconds: playtime,
        chapter: tag.and_then(chapter),
        progress_tag: tag.map(str::to_owned),
        location: save
            .get("LocationName")
            .and_then(Value::as_str)
            .and_then(snake),
        action_difficulty: difficulty("ActionLevel"),
        riddle_difficulty: difficulty("RiddleLevel"),
        manual_saves: count(save.get("ManualSaveCount")),
        clear_save: save
            .get("IsGameClearSaveGame")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        endings_cleared: endings(save.get("EndingClearedBit")),
        faith: player_props.map(|player| count(field(player, "FaithValue"))),
        upgrades,
        omamori_held,
        collections,
        bosses_defeated,
        integrity: Integrity {
            complete: save.complete,
            unknown_values: save.unknown_values.saturating_add(nested.unknown),
            trailing_bytes: u64::try_from(save.trailing_bytes).unwrap_or(u64::MAX),
            nested_lists: nested.lists,
            nested_incomplete: nested.incomplete,
        },
    }
}

/// The achievement subsystem's `GameRecord` entries by `RecordName`.
fn game_records(list: Option<&PropertyList>) -> HashMap<&str, &[Property]> {
    let mut records = HashMap::new();
    let Some(list) = list else {
        return records;
    };
    for record in list_of(&list.properties, "GameRecord")
        .iter()
        .take(MAX_RECORDS)
        .filter_map(Value::as_struct)
    {
        if let Some(name) = field(record, "RecordName").and_then(Value::as_str) {
            records.entry(name).or_insert(record);
        }
    }
    records
}

fn list_of<'a>(properties: &'a [Property], name: &str) -> &'a [Value] {
    list(field(properties, name))
}
