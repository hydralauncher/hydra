//! LEGO Batman: Legacy of the Dark Knight (TT Games, Unreal Engine 5.6,
//! Steam 2215200).
//!
//! Saves live in `%LOCALAPPDATA%/Warner Bros. Interactive Entertainment/LEGO
//! Batman - Legacy of the Dark Knight/SaveGames/steam/<steam id>/`:
//! - `SaveSlot_<n>_TT.sav`: save slot `n` (the game has 4), 50 KB to 1.6 MB.
//! - `BackupCopy_SaveSlot_<n>_TT.sav`: the game's copy of the slot, byte
//!   for byte the same in every snapshot of the corpus. Read only when the
//!   slot file is missing or unreadable.
//! - `GlobalSaveSlot_TT.sav` and its `BackupCopy_`: settings, input
//!   bindings, UI flags and a copy of each slot's card. Not read: the slot
//!   files hold everything it has and more.
//! - `LocalBackup/steam/<id>/...`: the same files again (seen in one
//!   snapshot). Files in any folder other than `<platform>/<id>/` are read
//!   only for a slot no such folder of the same save location has a
//!   readable copy of.
//!
//! A snapshot may hold several save locations (`raw_path`) or accounts
//! (`store_user_id`, when the location template hides the id). Each one's
//! slots are read on their own, so separate playthroughs all count. Copies
//! of one save still count once: a file with the same bytes as one already
//! read (a folder backed up under a second location), and a playthrough
//! (`SaveId`) found again, which keeps its newest save. Every snapshot of
//! the corpus has one location and no account id, so this changes none of
//! them.
//!
//! Every file is encrypted whole with RC4 under one static 32-byte key, the
//! same for every copy of the game. Under it is a stock UE 5.6 `GVAS` save of
//! class `TtSaveSystem.TtSaveGame`, with no compression or checksum. The save
//! object holds only `SaveData`, the class names of its sub-objects; TT's
//! `TtSaveGame` serializes those sub-objects after it, one after another,
//! each laid out like the save object (see `gvas::parse_trailing_objects`).
//! Checked on all 202 save files of the 40-snapshot corpus (builds 1281204
//! and 1364061): every file decrypts, parses to the end with no value
//! skipped and has as many sub-objects as `SaveData` names (21 to 24).
//!
//! The stats come from three sub-objects:
//! - `TtSaveSingleSlotMetadata`: the slot card the load screen shows, an
//!   `InstancedStruct` of `FrontEndLoadSaveSlotData` with the play time,
//!   completion, story flag and current mission.
//! - `TtGameProgressSaveGame.SavedGameProgressEnumValues`: one entry per
//!   gameplay tag the player has made progress on, with its state as an enum
//!   name (`GameProgress.Definitions.GoldBricks.Story.00.04.01GB` =
//!   `ETtCollectableGameProgressState::Consumed`). Collectibles also carry
//!   other states (`Unlocked`), so entries are counted by state, never by
//!   presence. Each tag counts once.
//! - `DinnerCurrency_Studs.Saved_Total` and `DifficultySaveData`.
//!
//! The totals of the collectibles, vehicles, missions and chapters are the
//! number of tags of each kind the whole corpus knows. The corpus has one
//! 100% save (completion 1.0), and it has every one of them done, so they
//! are the game's totals and not just what players have reached. The
//! achievement total is the 52 achievement keys of the save's challenge
//! tracker (`TtChallengeSaveDataObject`), Steam's 64 without its 12 DLC
//! ones; the 100% save has 41, so they do not count towards completion.
//! Challenges get no total: the tracker lists 43, but only 39 distinct
//! `Challenges.<name>` tags occur on real saves, so it is not the set
//! counted.
//! The 7 saves with `bStoryComplete` set have all 68 missions and all 7
//! chapters; in every other save the finished chapters equal the card's
//! `ChapterIndex`. The achievements a save marks `Rewarded` equal the earned
//! count in the Steam emulator's `achievements.json` of the same snapshot
//! in 25 of the 26 snapshots that have one, and the tracker's own counter of
//! achievements earned (`TheHeroGothamDeserves`) on all 43 saves that have
//! it.
//!
//! `Collected` and `Unlocked` mean the same for every collectible kind of
//! `ETtCollectableGameProgressState`: a district's collectibles enter the
//! save as `Unlocked` when the district opens (13 stud caches with the
//! first, 65 with the next ones, 100 once all are open), and turn
//! `Collected` when picked up. The tracker's counters agree: its WayneTech,
//! vehicle, red brick and Bat token counters equal the `Collected` (or
//! `Collected` and `Consumed`) tags on every save that has them (19 to 33
//! saves each). Stud caches and Bat tokens are simply not needed for 100%:
//! the tracker's "all collectibles" goal (`WorldsGreatestDetective`) has
//! seven parts (WayneTech caches, puzzle rooms, red bricks, gold bricks,
//! suits, trophies and vehicles), all done on the 100% save, which
//! collected 59 of its 100 stud caches and 15 of its 65 Bat tokens. Purple
//! studs have one state only, `Collected`.
//!
//! Not read, because the corpus does not settle what they mean: crimes (14
//! crime types), the WayneTech chip wallet, DLC packs, the subtitle log and
//! the slot and save times (local time of unknown zone).
//!
//! Sources (facts only unless a file says otherwise):
//! - fisherjoey/tt-save-editor (MIT, https://github.com/fisherjoey/tt-save-editor):
//!   the RC4 key, the file names, the slot card and studs fields, and the
//!   collectible kinds with their totals, all checked again on the corpus.
//! - RealDarkCraft/LEGO-Batman-Legacy-of-the-Dark-Knight---Save-decryptor (no
//!   license; facts only): the same key, taken from the game executable.
//! - trumank/uesave issue #95: the sub-objects after the save object and
//!   the `InstancedStruct` layout.
//! - PowerPyx's trophy guide: the "collect all collectibles" breakdown (100
//!   suits, 200 WayneTech caches, 121 puzzle rooms, 170 Batcave trophies, 30
//!   gold bricks, 23 red bricks, 30 vehicles) and 100 suits for "Unlock All
//!   Suits"; Gaming ProMax and Brick Fanatics also give 100 suits.
//!   MapMaster's stud chest guide: 100 stud caches, the same per district as
//!   the save's tags.

mod document;

use crate::formats::gvas::{self, Native, Property, PropertyList, Value};
use crate::formats::rc4;
use crate::source::SaveFile;
use document::*;

pub const GAME: crate::Game = crate::Game {
    slug: "lego-batman-legacy-of-the-dark-knight",
    contract_version: 1,
    steam_app_ids: &["2215200"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// The game's RC4 key, from its executable (see the module comment).
const KEY: [u8; 32] = [
    0x21, 0x38, 0x11, 0x60, 0x17, 0x47, 0x2F, 0x53, 0x5D, 0x37, 0x24, 0x0E, 0x0E, 0x0F, 0x60, 0x43,
    0x2F, 0x0E, 0x3F, 0x0A, 0x27, 0x55, 0x4B, 0x0B, 0x4F, 0x59, 0x25, 0x38, 0x0B, 0x3A, 0x44, 0x17,
];
/// `GVAS` under the key: every save starts with these bytes.
const CIPHER_MAGIC: [u8; 4] = [0xE2, 0x89, 0x79, 0xBB];
const SAVE_CLASS: &str = "/Script/TtSaveSystem.TtSaveGame";
/// Slots of the corpus are 50 KB to 1.6 MB (the 100% save); anything far
/// bigger is not a save. The parsed tree takes about 10 times the file's
/// size on real saves (16 MB peak for the 1.6 MB one), so this also bounds
/// memory.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
/// Bytes read per snapshot, every copy tried included.
const MAX_SNAPSHOT_BYTES: u64 = 32 * 1024 * 1024;
/// Slot groups (location, account, folder, slot) looked at, read or not.
const MAX_GROUPS: usize = 64;
/// Progress entries looked at per save; the 100% save has about 4,200.
const MAX_PROGRESS: usize = 200_000;

/// File names: `SaveSlot_<n>_TT.sav` and `BackupCopy_SaveSlot_<n>_TT.sav`.
const SLOT_PREFIX: &str = "SaveSlot_";
const BACKUP_PREFIX: &str = "BackupCopy_";
const SLOT_SUFFIX: &str = "_TT.sav";
/// Digits of the `<n>` in a slot's file name (up to `MAX_SLOT_INDEX`).
const MAX_SLOT_DIGITS: usize = 2;
/// Longest `<id>` of a `<platform>/<id>` folder (a SteamID64 has 17
/// digits), in bytes.
const MAX_ACCOUNT_ID_LEN: usize = 64;

/// FNV-1a (64-bit) offset basis and prime.
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// The sub-objects the stats come from, by class name in `SaveData`.
const METADATA_CLASS: &str = "TtSaveSingleSlotMetadata";
const PROGRESS_CLASS: &str = "TtGameProgressSaveGame";
const STUDS_CLASS: &str = "DinnerCurrency_Studs";
const DIFFICULTY_CLASS: &str = "DifficultySaveData";
const TRACKER_CLASS: &str = "TtChallengeSaveDataObject";

/// `TotalPlaytime` is an `FTimespan`: ticks of 100 ns.
const TICKS_PER_SECOND: i64 = 10_000_000;
/// The header's changelist without its top bit, which UE sets on licensee
/// builds.
const CHANGELIST_MASK: u32 = 0x7FFF_FFFF;
/// `Percentage` is a share of 1; up to this is float rounding above 1, and
/// reads as 1.
const MAX_COMPLETION_SHARE: f64 = 1.0001;
/// Percent per unit share.
const PERCENT_PER_SHARE: f64 = 100.0;
/// Completion keeps two decimals: hundredths per percent.
const HUNDREDTHS_PER_PERCENT: f64 = 100.0;

const PROGRESS_PREFIX: &str = "GameProgress.Definitions.";
/// The challenge tracker's achievement keys: `Challenges.Achievements.<name>`.
const ACHIEVEMENT_TAG_PREFIX: &str = "Challenges.Achievements.";
/// Digits of a chapter (`Story.<cc>`) and of a mission (`<cc>.<mm>`).
const TAG_NUMBER_DIGITS: usize = 2;
/// Digits after the letter of a mission part (`00.04C02`), at most.
const MISSION_PART_MAX_DIGITS: usize = 2;

const CHAPTERS_TOTAL: u32 = 7;
const MISSIONS_TOTAL: u32 = 68;
const GOLD_BRICKS_TOTAL: u32 = 30;
const RED_BRICKS_TOTAL: u32 = 23;
const RIDDLER_TROPHIES_TOTAL: u32 = 121;
const WAYNE_TECH_CHIPS_TOTAL: u32 = 200;
const MICRO_BUILDS_TOTAL: u32 = 170;
const VEHICLES_TOTAL: u32 = 30;
/// Every save with all districts open lists exactly 100 (`Unlocked` or
/// `Collected`), as many per district as MapMaster's guide.
const STUD_CACHES_TOTAL: u32 = 100;
/// The suits of the all-suits achievement (see `suit_counter`).
const SUITS_TOTAL: u32 = 100;

/// The challenge tracker's counter for the all-suits achievement.
const SUITS_ACHIEVEMENT: &str = "ItsNotWhoIAmUnderneath";
/// What several of the tracker's counters hold once their achievement is
/// rewarded (seen 54 times on 7 counters, always `Rewarded`).
const COUNTER_DONE: i64 = i32::MAX as i64;

/// Which file of a slot a candidate is; `Main` is preferred.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Main,
    BackupCopy,
}

/// The save location (`raw_path`) and account (`store_user_id`) of a file.
/// `relative_path` is relative to its location only, so two locations, or
/// two accounts the template hides, can have the same folders.
type Root<'a> = (&'a str, Option<&'a str>);

struct Candidate<'a> {
    file: &'a SaveFile,
    root: Root<'a>,
    folder: String,
    /// The folder is `<platform>/<id>` (or the save folder itself).
    primary: bool,
    index: u32,
    kind: Kind,
}

/// A slot read, with what tells two copies of one playthrough apart.
struct Read {
    slot: Slot,
    /// `SaveId`, made when the playthrough starts.
    save_id: Option<[u8; 16]>,
    /// `SaveTime` ticks, the player's local time.
    save_time: i64,
}

/// What a snapshot may still read, and the files already read.
struct Budget {
    bytes_left: u64,
    seen: Vec<(usize, u64)>,
}

/// What one group of copies gave.
enum Outcome {
    Read(Box<Read>),
    /// The same bytes as a file already read: a copy of a slot counted.
    Duplicate,
    Unreadable,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut candidates: Vec<Candidate> = files
        .iter()
        .filter_map(|file| {
            let (kind, index) = classify(file.file_name())?;
            let folder = file.parent_dir().replace('\\', "/");
            Some(Candidate {
                file,
                root: (file.raw_path.as_str(), file.store_user_id.as_deref()),
                primary: is_primary_folder(&folder),
                folder,
                index,
                kind,
            })
        })
        .collect();
    // Primary folders first; within a group the slot file, then the newest.
    candidates.sort_by(|a, b| {
        (!a.primary, a.root, &a.folder, a.index, a.kind)
            .cmp(&(!b.primary, b.root, &b.folder, b.index, b.kind))
            .then_with(|| b.file.modified_at_ms.cmp(&a.file.modified_at_ms))
    });

    let mut budget = Budget {
        bytes_left: MAX_SNAPSHOT_BYTES,
        seen: Vec::new(),
    };
    let mut reads: Vec<Read> = Vec::new();
    // Slots each location and account has a copy of, read or duplicate.
    let mut covered: Vec<(Root, u32)> = Vec::new();
    let groups = candidates
        .chunk_by(|a, b| a.root == b.root && a.folder == b.folder && a.index == b.index)
        .take(MAX_GROUPS);
    for group in groups {
        if reads.len() >= MAX_SLOTS {
            break;
        }
        let Some(first) = group.first() else {
            continue;
        };
        // Another folder is a fallback only for a slot its location and
        // account have no copy of yet: primary folders come first, then the
        // others by name.
        if !first.primary && covered.contains(&(first.root, first.index)) {
            continue;
        }
        match read_group(group, &mut budget) {
            Outcome::Read(read) => {
                covered.push((first.root, first.index));
                keep(&mut reads, *read);
            }
            Outcome::Duplicate => covered.push((first.root, first.index)),
            Outcome::Unreadable => {}
        }
    }
    if reads.is_empty() {
        return None;
    }
    let mut slots: Vec<Slot> = reads.into_iter().map(|read| read.slot).collect();
    slots.sort_by_key(|slot| (slot.slot_index, slot.fallback_folder));
    serde_json::to_value(Document { slots }).ok()
}

/// Adds a slot. A playthrough copied into a second folder or location (one
/// `SaveId` in two folders, seen once in the corpus) counts once, as its
/// newest save.
fn keep(reads: &mut Vec<Read>, read: Read) {
    if let Some(id) = read.save_id
        && let Some(known) = reads.iter_mut().find(|known| known.save_id == Some(id))
    {
        if read.save_time > known.save_time {
            *known = read;
        }
        return;
    }
    reads.push(read);
}

/// The slot of one group of copies: the first that reads in full.
fn read_group(group: &[Candidate], budget: &mut Budget) -> Outcome {
    let mut outcome = Outcome::Unreadable;
    for candidate in group {
        let file = candidate.file;
        if file.size > MAX_FILE_BYTES || file.size > budget.bytes_left {
            continue;
        }
        let Ok(mut bytes) = file.read_prefix(MAX_FILE_BYTES + 1) else {
            continue;
        };
        let read = bytes.len() as u64;
        budget.bytes_left = budget.bytes_left.saturating_sub(read);
        if read > MAX_FILE_BYTES || !bytes.starts_with(&CIPHER_MAGIC) {
            continue;
        }
        let fingerprint = (bytes.len(), fnv1a(&bytes));
        // A copied folder, or one backed up under a second location, holds
        // the same slot twice.
        if budget.seen.contains(&fingerprint) {
            if candidate.kind == Kind::Main {
                return Outcome::Duplicate;
            }
            outcome = Outcome::Duplicate;
            continue;
        }
        rc4::apply(&KEY, &mut bytes);
        if let Some(read) = read_slot(&bytes, candidate) {
            budget.seen.push(fingerprint);
            return Outcome::Read(Box::new(read));
        }
    }
    outcome
}

/// `SaveSlot_<n>_TT.sav` and `BackupCopy_SaveSlot_<n>_TT.sav`, any case.
fn classify(name: &str) -> Option<(Kind, u32)> {
    let stem = strip_suffix_ci(name, SLOT_SUFFIX)?;
    let (stem, kind) = match strip_prefix_ci(stem, BACKUP_PREFIX) {
        Some(rest) => (rest, Kind::BackupCopy),
        None => (stem, Kind::Main),
    };
    Some((kind, digits(strip_prefix_ci(stem, SLOT_PREFIX)?)?))
}

/// `steam/<id>`, `epic/<id>` or the save folder itself.
fn is_primary_folder(folder: &str) -> bool {
    if folder.is_empty() {
        return true;
    }
    let Some((platform, id)) = folder.split_once('/') else {
        return false;
    };
    !platform.is_empty()
        && platform.bytes().all(|byte| byte.is_ascii_alphabetic())
        && !id.is_empty()
        && id.len() <= MAX_ACCOUNT_ID_LEN
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn digits(text: &str) -> Option<u32> {
    if text.is_empty()
        || text.len() > MAX_SLOT_DIGITS
        || !text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    text.parse().ok()
}

fn strip_suffix_ci<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = text.len().checked_sub(suffix.len())?;
    let (head, tail) = (text.get(..cut)?, text.get(cut..)?);
    tail.eq_ignore_ascii_case(suffix).then_some(head)
}

fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let (head, tail) = (text.get(..prefix.len())?, text.get(prefix.len()..)?);
    head.eq_ignore_ascii_case(prefix).then_some(tail)
}

/// FNV-1a, to tell identical files apart cheaply.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET_BASIS, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

// ---------------------------------------------------------------------------
// One slot

/// One decrypted save. `None` unless the file is a `TtSaveGame` that reads
/// to its last sub-object and has the slot card and the progress object.
fn read_slot(plain: &[u8], candidate: &Candidate) -> Option<Read> {
    let save = gvas::parse(plain)?;
    if save.header.save_class != SAVE_CLASS || !save.complete {
        return None;
    }
    let classes: Vec<&str> = list(save.get("SaveData"))
        .iter()
        .map(|entry| {
            field(Some(entry), "ClassName")
                .and_then(|path| field(Some(path), "AssetName"))
                .and_then(Value::as_str)
                .unwrap_or("")
        })
        .collect();
    if classes.is_empty() || classes.len() > MAX_RECORDS {
        return None;
    }
    let trailing = gvas::parse_trailing_objects(plain, &save, classes.len());
    if trailing.objects.len() != classes.len() {
        return None;
    }
    let record = |class: &str| -> Option<&PropertyList> {
        classes
            .iter()
            .position(|name| *name == class)
            .and_then(|index| trailing.objects.get(index))
    };
    // A value the reader skipped in a sub-object the stats come from would
    // read as missing progress: such a file gives nothing, and the backup
    // copy is tried. The other sub-objects may hold what they like.
    let used = [
        METADATA_CLASS,
        PROGRESS_CLASS,
        STUDS_CLASS,
        DIFFICULTY_CLASS,
    ];
    if used
        .iter()
        .any(|class| record(class).is_some_and(|list| list.unknown_values != 0))
    {
        return None;
    }
    let card = read_card(record(METADATA_CLASS)?)?;
    // Every save of the corpus has the array, a new one too.
    let entries = gvas::field(
        &record(PROGRESS_CLASS)?.properties,
        "SavedGameProgressEnumValues",
    )
    .filter(|entries| matches!(entries, Value::Array(_)))?;
    let counts = count_progress(entries);

    let studs = record(STUDS_CLASS)
        .and_then(|studs| number(gvas::field(&studs.properties, "Saved_Total")))
        .or_else(|| number(gvas::field(card, "StudsCollected")))
        .unwrap_or(0);
    let difficulty = record(DIFFICULTY_CLASS)
        .and_then(|data| gvas::field(&data.properties, "DifficultyLevel"))
        .and_then(Value::as_str)
        .and_then(enum_member);

    let engine = &save.header.engine;
    let unknown_values = trailing
        .objects
        .iter()
        .fold(save.unknown_values, |sum, object| {
            sum.saturating_add(object.unknown_values)
        });
    // Tags above a kind's total are cut, and counted here so that a game
    // update adding tags of a kind shows instead of vanishing.
    let mut clamped: u32 = 0;
    let mut count = |done: usize, total: u32| {
        let done = u32::try_from(done).unwrap_or(u32::MAX);
        clamped = clamped.saturating_add(done.saturating_sub(total));
        Count {
            done: done.min(total),
            total,
        }
    };
    let story = Story {
        chapters: count(counts.chapters, CHAPTERS_TOTAL),
        missions: count(counts.missions, MISSIONS_TOTAL),
    };
    let suits_rewarded = counts
        .achievements
        .iter()
        .any(|name| name == SUITS_ACHIEVEMENT);
    // The counter counts suit tags, so it can never exceed them.
    let suits = record(TRACKER_CLASS)
        .and_then(|tracker| suit_counter(tracker, suits_rewarded))
        .filter(|&done| done <= counts.characters)
        .map(|done| count(done, SUITS_TOTAL));
    let collectibles = Collectibles {
        gold_bricks: count(counts.gold_bricks, GOLD_BRICKS_TOTAL),
        red_bricks: count(counts.red_bricks, RED_BRICKS_TOTAL),
        riddler_trophies: count(counts.riddler_trophies, RIDDLER_TROPHIES_TOTAL),
        wayne_tech_chips: count(counts.wayne_tech_chips, WAYNE_TECH_CHIPS_TOTAL),
        micro_builds: count(counts.micro_builds, MICRO_BUILDS_TOTAL),
        stud_caches: count(counts.stud_caches, STUD_CACHES_TOTAL),
        suits,
    };
    let vehicles = count(counts.vehicles, VEHICLES_TOTAL);
    let mut earned = counts.achievements;
    clamped = clamped.saturating_add(
        u32::try_from(earned.len().saturating_sub(ACHIEVEMENTS_TOTAL as usize)).unwrap_or(u32::MAX),
    );
    earned.truncate(ACHIEVEMENTS_TOTAL as usize);
    let capped = |done: usize| u32::try_from(done).unwrap_or(u32::MAX).min(COUNT_CAP);
    let slot = Slot {
        slot_index: candidate.index,
        source: match candidate.kind {
            Kind::Main => "main",
            Kind::BackupCopy => "backup_copy",
        },
        fallback_folder: !candidate.primary,
        build: Build {
            engine: format!("{}.{}.{}", engine.major, engine.minor, engine.patch),
            changelist: engine.changelist & CHANGELIST_MASK,
        },
        playtime_seconds: gvas::field(card, "TotalPlaytime")
            .and_then(Value::as_ticks)
            .map_or(0, |ticks| (ticks.max(0) / TICKS_PER_SECOND) as u64)
            .min(MAX_PLAYTIME_SECONDS),
        completion_percent: gvas::field(card, "Percentage")
            .and_then(Value::as_f64)
            .filter(|share| share.is_finite() && (0.0..=MAX_COMPLETION_SHARE).contains(share))
            .map(|share| {
                (share.min(1.0) * (PERCENT_PER_SHARE * HUNDREDTHS_PER_PERCENT)).round()
                    / HUNDREDTHS_PER_PERCENT
            }),
        story_complete: gvas::field(card, "bStoryComplete")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        current_mission: gvas::field(card, "CurrentStoryMission")
            .and_then(tag_name)
            .and_then(|tag| tag.strip_prefix(PROGRESS_PREFIX))
            .and_then(id_of),
        studs: u64::try_from(studs).map_or(0, |studs| studs.min(MAX_STUDS)),
        story,
        collectibles,
        suits_unlocked: capped(counts.characters),
        bat_tokens: capped(counts.bat_tokens),
        purple_studs: capped(counts.purple_studs),
        ar_trials: ArTrials {
            completed: capped(counts.ar_completed),
            gold: capped(counts.ar_gold),
            silver: capped(counts.ar_silver),
            bronze: capped(counts.ar_bronze),
        },
        vehicles,
        challenges_completed: capped(counts.challenges),
        achievements: Achievements {
            count: earned.len() as u32,
            earned,
            total: ACHIEVEMENTS_TOTAL,
        },
        difficulty,
        integrity: Integrity {
            records: classes.len() as u32,
            unknown_values: unknown_values.min(MAX_INTEGRITY_COUNT),
            trailing_bytes: (trailing.trailing_bytes as u64).min(MAX_TRAILING_BYTES),
            clamped_tags: clamped.min(MAX_INTEGRITY_COUNT),
        },
    };
    Some(Read {
        slot,
        save_id: save.get("SaveId").and_then(Value::as_guid).copied(),
        save_time: save
            .get("SaveTime")
            .and_then(Value::as_ticks)
            .unwrap_or(i64::MIN),
    })
}

/// The slot card: `SlotMetaData.CustomMetaData[]`'s
/// `FrontEndLoadSaveSlotData` instance.
fn read_card(metadata: &PropertyList) -> Option<&[Property]> {
    let slot = gvas::field(&metadata.properties, "SlotMetaData");
    list(field(slot, "CustomMetaData"))
        .iter()
        .find_map(|item| match item {
            Value::Native(Native::Instanced {
                struct_path,
                properties,
            }) if struct_path.ends_with(".FrontEndLoadSaveSlotData") => Some(properties.as_slice()),
            _ => None,
        })
}

/// The suits the game counts for its all-suits achievement: the integer
/// progress of `Challenges.Achievements.ItsNotWhoIAmUnderneath` in the
/// challenge tracker's `SaveDataMap`. On real saves it rises with the suit
/// tags, 7 to 22 below their number (some suits do not count towards it),
/// and it is 100 on the one save that has the achievement `Rewarded`, the
/// 100% save. An empty entry (a save with no suit yet) is 0. `None` for
/// anything else, or a tracker with a value the reader skipped; the caller
/// also drops a value above the suit tags.
fn suit_counter(tracker: &PropertyList, rewarded: bool) -> Option<usize> {
    if tracker.unknown_values != 0 {
        return None;
    }
    let entries = gvas::field(&tracker.properties, "SaveDataMap")?.as_map()?;
    let (_, entry) = entries.iter().find(|(key, _)| {
        tag_name(key)
            .and_then(|tag| tag.strip_prefix(ACHIEVEMENT_TAG_PREFIX))
            .is_some_and(|name| name == SUITS_ACHIEVEMENT)
    })?;
    let Some(Value::Native(Native::Instanced {
        struct_path,
        properties,
    })) = entry.get("CurrentProgressValue")
    else {
        return None;
    };
    if struct_path.is_empty() {
        return (!rewarded).then_some(0);
    }
    if !struct_path.ends_with(".TtChallengeProgressValueInteger") {
        return None;
    }
    match number(gvas::field(properties, "IntegerValue"))? {
        COUNTER_DONE => rewarded.then_some(SUITS_TOTAL as usize),
        value => usize::try_from(value).ok(),
    }
}

// ---------------------------------------------------------------------------
// Progress entries

/// Distinct tags per kind, each in a state that means done.
#[derive(Default)]
struct Counts {
    chapters: usize,
    missions: usize,
    gold_bricks: usize,
    red_bricks: usize,
    riddler_trophies: usize,
    wayne_tech_chips: usize,
    micro_builds: usize,
    stud_caches: usize,
    bat_tokens: usize,
    purple_studs: usize,
    vehicles: usize,
    characters: usize,
    challenges: usize,
    /// AR trials with any medal, and with each.
    ar_completed: usize,
    ar_gold: usize,
    ar_silver: usize,
    ar_bronze: usize,
    /// Names, sorted and distinct.
    achievements: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Category {
    Chapter,
    Mission,
    GoldBrick,
    RedBrick,
    RiddlerTrophy,
    WayneTechChip,
    MicroBuild,
    StudCache,
    BatToken,
    PurpleStud,
    Vehicle,
    Character,
    Challenge,
    Achievement,
    ArTrialGold,
    ArTrialSilver,
    ArTrialBronze,
}

const COLLECTED: &str = "ETtCollectableGameProgressState::Collected";
const CONSUMED: &str = "ETtCollectableGameProgressState::Consumed";
/// `ETtChallengeMinigameGameProgressState::Completed<medal>`.
const AR_MEDAL: &str = "ETtChallengeMinigameGameProgressState::Completed";

/// The kind of a done entry: `tag` without the `GameProgress.Definitions.`
/// prefix, `state` the full enum value.
fn categorize(tag: &str, state: &str) -> Option<Category> {
    let collected = state == COLLECTED;
    let collected_or_spent = collected || state == CONSUMED;
    let (head, rest) = tag.split_once('.')?;
    match head {
        "Story" if rest.len() == TAG_NUMBER_DIGITS => (is_tag_number(rest)
            && state == "ETtGameProgressUnlock::Collected")
            .then_some(Category::Chapter),
        "Story" => (is_mission(rest) && state == "ETtMissionGameProgress::Complete")
            .then_some(Category::Mission),
        "GoldBricks" => collected_or_spent.then_some(Category::GoldBrick),
        "RedBricks" => collected_or_spent.then_some(Category::RedBrick),
        "RiddlerTrophies" => collected.then_some(Category::RiddlerTrophy),
        "WayneTechChips" => collected.then_some(Category::WayneTechChip),
        "MicroBuilds" | "Microbuilds" => collected.then_some(Category::MicroBuild),
        "StudCaches" => collected.then_some(Category::StudCache),
        "BatTokens" => collected.then_some(Category::BatToken),
        "PurpleStuds" => {
            (state == "EPurpleStudGameProgressState::Collected").then_some(Category::PurpleStud)
        }
        "ARVRTraining" => match state.strip_prefix(AR_MEDAL)? {
            "Gold" => Some(Category::ArTrialGold),
            "Silver" => Some(Category::ArTrialSilver),
            "Bronze" => Some(Category::ArTrialBronze),
            _ => None,
        },
        "ShopItems" => (rest.starts_with("Vehicles.") && collected).then_some(Category::Vehicle),
        "Characters" => matches!(
            state,
            "EDinnerCharacterGameProgressState::Unlocked"
                | "EDinnerCharacterGameProgressState::Viewed"
        )
        .then_some(Category::Character),
        "Challenges" => match rest.split_once('.') {
            Some(("Achievements", name)) => (!name.is_empty()
                && !name.contains('.')
                && state == "ETtChallengeGameProgressState::Rewarded")
                .then_some(Category::Achievement),
            Some(_) => None,
            None => matches!(
                state,
                "ETtChallengeGameProgressState::Completed"
                    | "ETtChallengeGameProgressState::Rewarded"
            )
            .then_some(Category::Challenge),
        },
        _ => None,
    }
}

/// A chapter or mission number: `TAG_NUMBER_DIGITS` digits.
fn is_tag_number(text: &str) -> bool {
    text.len() == TAG_NUMBER_DIGITS && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// `<cc>.<mm>` with an optional part: one letter and up to two digits
/// (`00.04C02`, `03.03b`).
fn is_mission(rest: &str) -> bool {
    let Some((chapter, mission)) = rest.split_once('.') else {
        return false;
    };
    let (Some(number), Some(part)) = (
        mission.get(..TAG_NUMBER_DIGITS),
        mission.get(TAG_NUMBER_DIGITS..),
    ) else {
        return false;
    };
    if !is_tag_number(chapter) || !is_tag_number(number) {
        return false;
    }
    let mut part = part.bytes();
    match part.next() {
        None => true,
        Some(letter) if letter.is_ascii_alphabetic() => {
            let tail: Vec<u8> = part.collect();
            tail.len() <= MISSION_PART_MAX_DIGITS && tail.iter().all(u8::is_ascii_digit)
        }
        Some(_) => false,
    }
}

/// Counts `SavedGameProgressEnumValues`.
fn count_progress(entries: &Value) -> Counts {
    let mut done: Vec<(Category, &str)> = Vec::new();
    for entry in list(Some(entries)).iter().take(MAX_PROGRESS) {
        let Some(state) = field(Some(entry), "SavedEnumNameValue").and_then(Value::as_str) else {
            continue;
        };
        let Some(tag) = field(Some(entry), "ProgressTag")
            .and_then(tag_name)
            .and_then(|tag| tag.strip_prefix(PROGRESS_PREFIX))
        else {
            continue;
        };
        if let Some(category) = categorize(tag, state) {
            done.push((category, tag));
        }
    }
    done.sort_unstable();
    done.dedup();
    let of = |category: Category| done.iter().filter(|(kind, _)| *kind == category).count();
    let mut trials: Vec<&str> = done
        .iter()
        .filter(|(kind, _)| {
            matches!(
                kind,
                Category::ArTrialGold | Category::ArTrialSilver | Category::ArTrialBronze
            )
        })
        .map(|(_, tag)| *tag)
        .collect();
    trials.sort_unstable();
    trials.dedup();
    Counts {
        chapters: of(Category::Chapter),
        missions: of(Category::Mission),
        gold_bricks: of(Category::GoldBrick),
        red_bricks: of(Category::RedBrick),
        riddler_trophies: of(Category::RiddlerTrophy),
        wayne_tech_chips: of(Category::WayneTechChip),
        micro_builds: of(Category::MicroBuild),
        stud_caches: of(Category::StudCache),
        bat_tokens: of(Category::BatToken),
        purple_studs: of(Category::PurpleStud),
        vehicles: of(Category::Vehicle),
        characters: of(Category::Character),
        challenges: of(Category::Challenge),
        ar_completed: trials.len(),
        ar_gold: of(Category::ArTrialGold),
        ar_silver: of(Category::ArTrialSilver),
        ar_bronze: of(Category::ArTrialBronze),
        achievements: done
            .iter()
            .filter(|(kind, _)| *kind == Category::Achievement)
            .filter_map(|(_, tag)| tag.rsplit('.').next().and_then(id_of))
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Value helpers

/// A field of a struct value.
fn field<'a>(value: Option<&'a Value>, name: &str) -> Option<&'a Value> {
    value?.get(name)
}

fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_list).unwrap_or(&[])
}

/// An integer value.
fn number(value: Option<&Value>) -> Option<i64> {
    value?.as_i64()
}

/// The `TagName` of a `GameplayTag` struct.
fn tag_name(value: &Value) -> Option<&str> {
    value.get("TagName")?.as_str()
}

/// A tag or name that fits the document's id pattern.
fn id_of(text: &str) -> Option<String> {
    let valid = !text.is_empty()
        && text.len() <= MAX_ID_LEN
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'));
    valid.then(|| text.to_owned())
}

/// `EDifficultySetting::VeryHard` as `very_hard`.
fn enum_member(value: &str) -> Option<String> {
    let (_, member) = value.rsplit_once("::")?;
    if member.is_empty()
        || member.len() > MAX_DIFFICULTY_LEN
        || !member.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return None;
    }
    // Only a result that fits is kept.
    let mut out = String::with_capacity(MAX_DIFFICULTY_LEN);
    for (index, ch) in member.chars().enumerate() {
        if ch.is_ascii_uppercase() && index > 0 {
            out.push('_');
        }
        out.push(ch.to_ascii_lowercase());
    }
    (out.len() <= MAX_DIFFICULTY_LEN).then_some(out)
}
