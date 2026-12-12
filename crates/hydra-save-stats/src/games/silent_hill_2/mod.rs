//! SILENT HILL 2 (the 2024 remake; Bloober Team, Unreal Engine 5.1, Steam
//! 2124490).
//!
//! Saves live in `%LOCALAPPDATA%/SilentHill2/Saved/SaveGames/<id>/`:
//! - `SaveGameData_<n>.sav`: one slot each (slots 0 to 2 are the autosaves,
//!   3 up the save points), a `VASb` header with the load menu's summary and
//!   a zlib body holding the world state (see `slot.rs`).
//! - `PersistentData.sav`: endings seen, whether the game was ever finished,
//!   and one record per playthrough with its death count and New Game+ flag
//!   (see `persistent.rs`).
//! - `UcaSave.sav`: the game's achievement record (see `persistent.rs`).
//! - `PlayerProfile.sav` (settings) and `InputRebinding.sav` (key bindings)
//!   are not read, nor are Steam emulator files.
//!
//! Every slot's header is read (a 4 KB prefix each). The newest slot by its
//! save time is the "current" one: its body is inflated only as far as the
//! `StatisticsComponent` record, which holds the counters of the game's
//! results screen (kills, shots, dodges, healing, damage, distance, locked
//! doors, map views, items, memos). Deaths are not in the slots: the game
//! keeps them in `PersistentData.sav`, per playthrough, so they survive a
//! reload; a slot is tied to its playthrough record by the playthrough id
//! in its header (an input only; never output). When the newest slot's
//! statistics do not read, the next newest is tried, up to three.
//!
//! Files are grouped per save folder (one per account): the snapshot's save
//! location and store user id. A folder whose files are all byte-identical
//! copies of another's is left out.
//!
//! Checked on the real corpus (256 slots in 40 snapshots): every header
//! check, the record's framing and lists ending exactly at the record's
//! end, kills by weapon adding up to melee plus ranged kills, counters that
//! do not go down along a playthrough's slots (except across a reload), the
//! playthrough record's start time being before its first slot, and the
//! ending flags agreeing with the ending achievements.
//!
//! Left out, because real saves do not back their meaning: `RegisteredEnding`
//! (the playthrough's ending; `Invalid` on every real slot, none saved after
//! the credits), the radio flags, the per-slot achievement counters (`GHCA`
//! at the body's end), the `UcaSave` counters and collections (they stop at
//! the achievement's target or can be reset), `CollectedItems` and the world
//! state, and menu names for the difficulties and save points.
//!
//! Endings are output as `ESHEndingType` codes. Six have a display name
//! (see `Ending` in `document.rs`): their flag, enum value and `Ending<X>`
//! achievement name the same ending, real saves never hold an ending
//! achievement without its flag, and the `UcaSave` seen-endings collection
//! stores the same enum values (1 Leave, 2 In Water, 3 Maria, 13 Rebirth,
//! 14 Dog). `TrueLeave` and `TrueInWater` are the remake's two new
//! endings, Bliss and Stillness (`USHCustomSaveStatics` has
//! `HasSeenBlissEnding` and `HasSeenStillnessEnding`), but nothing in the
//! saves or the reflected classes ties either name to either flag (the one
//! real save folder with either flag has both), so neither gets a name.
//!
//! Sources (facts only): Kein/SHProto (no license stated; the reflected
//! classes `USHCharacterPlayStatisticsComponent`, its value processors,
//! `USHPersistentSaveData`, `USHPlaythroughPersistentData`,
//! `FGameSaveSlotInfo`, `FSHGameplayStatisticsData` and the enums);
//! Alexsander720/continue (GPL-3.0, facts only, no code: that the body is
//! zlib after `YDBx` and that the statistics are found by name). The
//! container, record and block layouts are our own reading of public sample
//! saves and the real corpus.

mod document;
mod persistent;
mod slot;

use std::cmp::Reverse;

use crate::{Game, SaveFile};
use document::*;

pub const GAME: Game = Game {
    slug: "silent-hill-2",
    contract_version: 1,
    steam_app_ids: &["2124490"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Files looked at per snapshot.
const MAX_FILES: usize = 1024;
/// Real slots are at most 1.1 MB.
const MAX_SLOT_FILE_BYTES: u64 = 8 << 20;
/// Real `PersistentData.sav` and `UcaSave.sav` files are at most 4 KB.
const MAX_SMALL_FILE_BYTES: u64 = 1 << 20;
/// Bytes one snapshot may read in all.
const MAX_SNAPSHOT_BYTES: u64 = 128 << 20;
/// Read of every slot for its header.
const HEADER_PREFIX: u64 = 4096;
/// Read of the current slot for its statistics. The record ends within the
/// first 29 KB of every real file; the whole file is read when it does not.
const STATISTICS_PREFIX: u64 = 64 * 1024;
/// Slots tried, newest first, for the current statistics.
const MAX_STATISTICS_TRIES: usize = 3;

/// An `FGuid` (the playthrough id), in bytes.
const GUID_BYTES: usize = 16;
/// Longest internal name, in bytes (the document's `NAME` pattern).
const MAX_NAME_BYTES: usize = 64;
/// Digits of a slot file's number, so it is at most `MAX_SLOT_NUMBER`.
const MAX_SLOT_DIGITS: usize = 3;
/// A run of this many digits or more in a path is an id (Steam ids have 17).
const MIN_ID_DIGITS: usize = 10;
/// Characters of a relative path looked at; within `MAX_PATH_LEN`.
const MAX_PATH_CHARS: usize = 256;
/// 64-bit FNV-1a offset basis.
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// 64-bit FNV-1a prime.
const FNV_PRIME: u64 = 0x0100_0000_01b3;
/// Fingerprint tag of `PersistentData.sav`; the tags keep equal bytes in
/// files of different roles apart.
const PERSISTENT_TAG: u64 = 1;
/// Fingerprint tag of `UcaSave.sav`.
const ACHIEVEMENTS_TAG: u64 = 2;
/// Fingerprint tag of slot 0; each slot adds its number.
const SLOT_TAG_BASE: u64 = 3;
/// `FTimespan` ticks per second (100 ns ticks).
const TICKS_PER_SECOND: i64 = 10_000_000;

/// An internal name that fits the document's pattern.
fn name_id(text: &str) -> Option<String> {
    let valid = !text.is_empty()
        && text.len() <= MAX_NAME_BYTES
        && text != "None"
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'+' | b'.' | b'-'));
    valid.then(|| text.to_owned())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Slot(u32),
    Persistent,
    Achievements,
}

/// `SaveGameData_<n>.sav`, `PersistentData.sav`, `UcaSave.sav`.
fn classify(name: &str) -> Option<Role> {
    let stem = strip_suffix_ci(name, ".sav")?;
    if stem.eq_ignore_ascii_case("PersistentData") {
        return Some(Role::Persistent);
    }
    if stem.eq_ignore_ascii_case("UcaSave") {
        return Some(Role::Achievements);
    }
    let digits = strip_prefix_ci(stem, "SaveGameData_")?;
    let valid = !digits.is_empty()
        && digits.len() <= MAX_SLOT_DIGITS
        && digits.bytes().all(|b| b.is_ascii_digit());
    valid.then(|| digits.parse().ok().map(Role::Slot)).flatten()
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

/// Writes runs of `MIN_ID_DIGITS` or more digits (Steam ids) as `<id>`.
fn mask_ids(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut digits = String::new();
    let flush = |digits: &mut String, out: &mut String| {
        if digits.len() >= MIN_ID_DIGITS {
            out.push_str("<id>");
        } else {
            out.push_str(digits);
        }
        digits.clear();
    };
    for ch in path.chars().take(MAX_PATH_CHARS) {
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

/// FNV-1a of `bytes` started from the offset basis mixed with `tag`, to
/// tell identical files apart cheaply.
fn fingerprint(tag: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET_BASIS ^ tag, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

/// What one snapshot may still read.
struct Budget(u64);

impl Budget {
    fn read(&mut self, file: &SaveFile, limit: u64) -> Result<Vec<u8>, Failure> {
        if limit.min(file.size) > self.0 {
            return Err(Failure::Skipped);
        }
        let bytes = file.read_prefix(limit).map_err(|_| Failure::Unreadable)?;
        self.0 = self.0.saturating_sub(bytes.len() as u64);
        Ok(bytes)
    }
}

/// The files of one save folder.
struct Folder<'a> {
    key: (&'a str, Option<&'a str>, &'a str),
    slots: Vec<(u32, &'a SaveFile)>,
    persistent: Option<&'a SaveFile>,
    achievements: Option<&'a SaveFile>,
}

/// A slot whose header read.
struct ReadSlot<'a> {
    file: &'a SaveFile,
    number: u32,
    header: slot::Header,
}

/// A folder after its headers and small files were read.
struct ReadFolder<'a> {
    set: SaveSet,
    slots: Vec<ReadSlot<'a>>,
    records: Vec<persistent::Record>,
    /// One per file read: a hash of its role and the bytes read.
    fingerprints: Vec<u64>,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut folders: Vec<Folder> = Vec::new();
    for file in files.iter().take(MAX_FILES) {
        let Some(role) = classify(file.file_name()) else {
            continue;
        };
        let key = (
            file.raw_path.as_str(),
            file.store_user_id.as_deref(),
            file.parent_dir(),
        );
        let index = match folders.iter().position(|folder| folder.key == key) {
            Some(index) => index,
            None if folders.len() < MAX_SAVE_SETS => {
                folders.push(Folder {
                    key,
                    slots: Vec::new(),
                    persistent: None,
                    achievements: None,
                });
                folders.len() - 1
            }
            None => continue,
        };
        let folder = &mut folders[index];
        match role {
            Role::Slot(number) => {
                if folder.slots.len() < MAX_SLOTS && !folder.slots.iter().any(|(n, _)| *n == number)
                {
                    folder.slots.push((number, file));
                }
            }
            Role::Persistent => {
                folder.persistent.get_or_insert(file);
            }
            Role::Achievements => {
                folder.achievements.get_or_insert(file);
            }
        }
    }

    let mut budget = Budget(MAX_SNAPSHOT_BYTES);
    let mut read: Vec<ReadFolder> = folders
        .iter()
        .map(|folder| read_folder(folder, &mut budget))
        .filter(|folder| !folder.set.files.is_empty())
        .collect();
    // The most complete folder first, then the most recently saved.
    read.sort_by_key(|folder| {
        let newest = folder.slots.iter().map(|s| s.header.saved_ticks).max();
        (Reverse(folder.slots.len()), Reverse(newest))
    });

    let mut seen: Vec<u64> = Vec::new();
    let mut document = Document::default();
    for mut folder in read {
        if !folder.fingerprints.is_empty()
            && folder.fingerprints.iter().all(|print| seen.contains(print))
        {
            continue;
        }
        seen.extend(&folder.fingerprints);
        folder.set.current = current(&mut folder, &mut budget);
        document.save_sets.push(folder.set);
    }
    if document.save_sets.is_empty() {
        return None;
    }
    serde_json::to_value(document).ok()
}

fn file_info(file: &SaveFile, kind: FileKind) -> FileInfo {
    FileInfo {
        file: mask_ids(&file.relative_path),
        kind,
        size: file.size.min(crate::source::MAX_READ_BYTES),
        statistics_read: None,
        failure: None,
    }
}

fn read_folder<'a>(folder: &Folder<'a>, budget: &mut Budget) -> ReadFolder<'a> {
    let mut out = ReadFolder {
        set: SaveSet::default(),
        slots: Vec::new(),
        records: Vec::new(),
        fingerprints: Vec::new(),
    };

    if let Some(file) = folder.persistent {
        let mut info = file_info(file, FileKind::Persistent);
        let result = small_file(file, budget).and_then(|bytes| {
            out.fingerprints.push(fingerprint(PERSISTENT_TAG, &bytes));
            persistent::read_persistent(&bytes)
        });
        match result {
            Ok(data) => {
                out.set.progress = Some(progress(&data));
                out.records = data.records;
            }
            Err(failure) => info.failure = Some(failure),
        }
        out.set.files.push(info);
    }

    if let Some(file) = folder.achievements {
        let mut info = file_info(file, FileKind::Achievements);
        let result = small_file(file, budget).and_then(|bytes| {
            out.fingerprints.push(fingerprint(ACHIEVEMENTS_TAG, &bytes));
            persistent::read_achievements(&bytes)
        });
        match result {
            Ok(achievements) => out.set.achievements = Some(achievements),
            Err(failure) => info.failure = Some(failure),
        }
        out.set.files.push(info);
    }

    let mut slots = folder.slots.clone();
    slots.sort_by_key(|(number, _)| *number);
    for (number, file) in slots {
        let mut info = file_info(file, FileKind::Slot);
        match slot_header(file, budget) {
            Ok((header, bytes)) => {
                out.fingerprints
                    .push(fingerprint(SLOT_TAG_BASE + u64::from(number), &bytes) ^ file.size);
                out.set.slots.push(Slot {
                    file: info.file.clone(),
                    slot: number,
                    kind: header.kind,
                    saved_at_ms: crate::formats::gvas::ticks_to_unix_ms(header.saved_ticks),
                    play_time_seconds: seconds(header.play_ticks),
                    combat_difficulty: header.combat,
                    puzzle_difficulty: header.puzzle,
                    save_point: name_id(&header.save_point),
                    playthrough: playthrough_index(&out.records, &header.playthrough_id),
                });
                out.slots.push(ReadSlot {
                    file,
                    number,
                    header,
                });
            }
            Err(failure) => info.failure = Some(failure),
        }
        out.set.files.push(info);
    }
    out
}

fn small_file(file: &SaveFile, budget: &mut Budget) -> Result<Vec<u8>, Failure> {
    if file.size > MAX_SMALL_FILE_BYTES {
        return Err(Failure::Skipped);
    }
    budget.read(file, MAX_SMALL_FILE_BYTES)
}

/// The header prefix of a slot, read and checked.
fn slot_header(file: &SaveFile, budget: &mut Budget) -> Result<(slot::Header, Vec<u8>), Failure> {
    if file.size > MAX_SLOT_FILE_BYTES {
        return Err(Failure::Skipped);
    }
    let mut bytes = budget.read(file, HEADER_PREFIX)?;
    let len = slot::header_len(&bytes).ok_or(Failure::Header)?;
    if len > bytes.len() {
        if len as u64 > file.size {
            return Err(Failure::Header);
        }
        bytes = budget.read(file, len as u64)?;
    }
    let header = slot::read_header(&bytes, file.size).ok_or(Failure::Header)?;
    bytes.truncate(len);
    Ok((header, bytes))
}

/// `FTimespan` ticks as whole seconds, capped at the document's bound.
fn seconds(ticks: i64) -> u64 {
    (u64::try_from(ticks / TICKS_PER_SECOND).unwrap_or(0)).min(MAX_PLAY_TIME_SECONDS)
}

fn playthrough_index(records: &[persistent::Record], id: &[u8; GUID_BYTES]) -> Option<u32> {
    records
        .iter()
        .position(|record| record.id.as_ref() == Some(id))
        .and_then(|index| u32::try_from(index).ok())
}

fn progress(data: &persistent::Persistent) -> Progress {
    let playthroughs: Vec<Playthrough> = data
        .records
        .iter()
        .take(MAX_PLAYTHROUGHS)
        .map(|record| Playthrough {
            started_at_ms: record
                .started_ticks
                .and_then(crate::formats::gvas::ticks_to_unix_ms),
            new_game_plus: record.new_game_plus,
            deaths: record.deaths.min(MAX_DEATHS),
            last_played: record.id.is_some() && record.id == data.last_playthrough,
        })
        .collect();
    Progress {
        finished_game: data.finished,
        endings_seen_count: data.endings.len() as u32,
        endings_seen: data.endings.clone(),
        playthroughs,
    }
}

/// The statistics of the newest slot that has readable ones.
fn current(folder: &mut ReadFolder, budget: &mut Budget) -> Option<Current> {
    let mut order: Vec<usize> = (0..folder.slots.len()).collect();
    order.sort_by_key(|&i| {
        let slot = &folder.slots[i];
        (
            Reverse(slot.header.saved_ticks),
            Reverse(slot.header.play_ticks),
            slot.number,
        )
    });
    for &i in order.iter().take(MAX_STATISTICS_TRIES) {
        let slot = &folder.slots[i];
        let result = read_statistics(slot, budget);
        if let Some(info) = folder.set.files.iter_mut().find(|info| {
            info.kind == FileKind::Slot && info.file == mask_ids(&slot.file.relative_path)
        }) {
            info.statistics_read = Some(result.is_ok());
            if let Err(failure) = result {
                info.failure = Some(failure);
            }
        }
        let Ok(statistics) = result else {
            continue;
        };
        let header = &slot.header;
        let playthrough = playthrough_index(&folder.records, &header.playthrough_id);
        let record = playthrough.and_then(|index| folder.records.get(index as usize));
        return Some(Current {
            slot: slot.number,
            saved_at_ms: crate::formats::gvas::ticks_to_unix_ms(header.saved_ticks),
            play_time_seconds: seconds(header.play_ticks),
            combat_difficulty: header.combat,
            puzzle_difficulty: header.puzzle,
            save_point: name_id(&header.save_point),
            playthrough,
            new_game_plus: record.map(|record| record.new_game_plus),
            deaths: record.map(|record| record.deaths.min(MAX_DEATHS)),
            statistics,
        });
    }
    None
}

fn read_statistics(slot: &ReadSlot, budget: &mut Budget) -> Result<Statistics, Failure> {
    let file = slot.file;
    let prefix = budget.read(file, STATISTICS_PREFIX.min(file.size))?;
    let complete = prefix.len() as u64 >= file.size;
    let mut more = || budget.read(file, file.size).ok();
    slot::statistics(prefix, complete, &slot.header, &mut more)
}
