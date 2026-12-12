//! Mortal Shell II (Cold Symmetry, Unreal Engine 5.6, Steam 2584270).
//!
//! Checked on 40 real snapshots (December 2026): every slot file parses to
//! its last byte with the layout in `container.rs`.
//!
//! Saves live in `%LOCALAPPDATA%/MortalShell2/Saved/SaveGames/`:
//! - `WorldState_<n>.sav` (about 40 KB to 1 MB): save slot `n`, a GVAS file
//!   of class `/Script/Sparta.SpartaSaveGame` (no compression, encryption or
//!   checksum) followed by the game's list of save objects.
//! - `WorldState_Backup_<n>_<k>.sav` and `SpartaLastGood_<n>.sav` (and its
//!   `.bak`): older copies of slot `n` in the same format, read only when the
//!   slot file is missing or breaks off.
//! - `Demo_WorldState_<n>.sav`: a demo slot, same format, marked `demo`. The
//!   demo keeps no play time and has no New Game+.
//! - Not read: `WorldState_<n>.sav.bak` and `WorldState_Backup_<n>_<k>.sav.bak`
//!   (older copies again), `MetaSaveGame.sav` (tutorials shown, intro
//!   watched, the recovery slot), `SpartaGameSettings.sav` (options),
//!   `EnhancedInputUserSettings.sav` and Steam emulator files.
//!
//! For each slot the slot file wins. The other copies are read only when it
//! is missing, is not GVAS of the save class, or breaks off; then the newest
//! (by modification time) complete copy wins. Identical bytes in two folders
//! count once.
//!
//! The stats come from three save objects of each file: the player save
//! object (`BP_SpartaPlayerSaveObject`), the tarstone component's data
//! (`TarstoneSaveData`) and the progression component's data
//! (`BPSO_Progression`). Unreal leaves a property out while it holds its
//! default, so a missing counter or flag reads as 0 or false.
//!
//! Checked on the corpus, across each slot's copies ordered by save time:
//! deaths, play time, level and earned achievements never go down; play time
//! never grows faster than the wall clock between two copies; `NewGamePlus`
//! is 1 only on saves that have all ten boss achievements, and the beacon
//! lists start over when it goes from 0 to 1; cleansed beacons are always
//! among the reached ones.
//!
//! Of the inventory (`DropItems`, item class to count), only the ova and the
//! map pieces are read: the counts the game's achievements check.
//!
//! Not read: `TotalBossesDefeated` (no real save has it), the cumulative
//! gold, gloom and glimpses (`CumulativeGold` is below the gold held in some
//! saves, so "earned" is not proven), `SurpriseEggsFound` (it holds false
//! entries whose meaning is unknown; the ova come from the ovum item),
//! `LastSaveDateTime` (some saves write it an hour off the file time), shell
//! memories (`MemoriesWatched` and `MemoryProgress` do not agree with each
//! other, so what the memories achievement counts is not settled), the rest
//! of the inventory, current gear, skins and masks, quest flags and the
//! platform game library.
//!
//! Sources (facts only unless a file says otherwise):
//! - KalilaViolette/mortalshell2-mods (MIT,
//!   https://github.com/KalilaViolette/mortalshell2-mods): the player save
//!   fields, the tarstone component fields, the completion totals, how the
//!   game counts ova and map pieces, and the name tables in `tables.rs`.
//! - Steam's achievement list for the game (`GetGlobalAchievementPercentages`
//!   for 2584270): 53 achievements, the save's ids, each earned by at least
//!   6% of players, including the 11 that no real save records.
//! - jay-daniels/MortalShell2DeathCounter (MIT,
//!   https://github.com/jay-daniels/MortalShell2DeathCounter,
//!   `save_reader.py`): `TotalDeaths` is an `IntProperty` written with the
//!   UE 5.4+ tag layout, and the file is not compressed.
//! - ADG08/ms2-checklist (no license; facts only, no code,
//!   https://github.com/ADG08/ms2-checklist, `src/parser/extract.ts`): the
//!   save class and that `CurrentSpawnLocation` is a string table text.

mod container;
mod document;
// One row per line, partly generated; see the note in the file.
#[rustfmt::skip]
mod tables;

use std::cmp::Reverse;

use crate::formats::gvas::{self, Property, Value};
use crate::source::SaveFile;
use document::*;

pub const GAME: crate::Game = crate::Game {
    slug: "mortal-shell-2",
    contract_version: 1,
    steam_app_ids: &["2584270"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// The save class of every slot file and copy.
const SAVE_CLASS: &str = "/Script/Sparta.SpartaSaveGame";
/// Real slot files are up to about 1 MB; anything far bigger is not a save.
/// The parsed tree takes a few times the file size.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
/// Copies of one slot read at most (the slot file, the last-good pair and
/// the game's backups).
const MAX_TRIES: usize = 8;
/// Slot groups (folder, demo, slot) looked at, read or not.
const MAX_GROUPS: usize = 64;
/// Bytes one snapshot may read in all; the biggest real snapshot reads
/// about 7.4 MB.
const MAX_SNAPSHOT_BYTES: u64 = 32 * 1024 * 1024;
/// Digits of a slot or backup number in a file name (up to
/// `MAX_FILE_INDEX`).
const MAX_INDEX_DIGITS: usize = 2;
/// Runs of this many digits or more in a path are Steam ids.
const MIN_ID_DIGITS: usize = 10;
/// The 64-bit FNV-1a offset basis (the starting hash).
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// The 64-bit FNV-1a prime.
const FNV_PRIME: u64 = 0x0100_0000_01b3;
/// Entries of one map or array property looked at.
const MAX_ENTRIES: usize = 4096;
/// `EarnedAchievements` keys looked at.
const MAX_ACHIEVEMENT_KEYS: usize = 512;
/// Digits of an achievement id (`001`).
const ACHIEVEMENT_ID_DIGITS: usize = 3;
/// Unlocked tags collected before they are sorted into groups.
const MAX_UNLOCKED: usize = 512;
/// `PlayedLuteTracks` keys looked at.
const MAX_LUTE_KEYS: usize = 256;

/// Which copy of a slot a file is. The order is the preference when two
/// fallback copies have the same modification time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Main,
    LastGood,
    LastGoodBak,
    Backup(u32),
}

impl Kind {
    fn source(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::LastGood => "last_good",
            Self::LastGoodBak => "last_good_bak",
            Self::Backup(_) => "backup",
        }
    }
}

struct Candidate<'a> {
    file: &'a SaveFile,
    /// Save root, account and folder: copies of one slot share all three.
    /// Two roots or accounts with the same slot are separate saves; a
    /// folder copied into both is still read once (`seen`).
    root: (&'a str, Option<&'a str>),
    folder: String,
    index: u32,
    demo: bool,
    kind: Kind,
}

impl Candidate<'_> {
    /// The slot file first, then the newest copy.
    fn preference(&self) -> (bool, Reverse<i64>, Kind) {
        (
            self.kind != Kind::Main,
            Reverse(self.file.modified_at_ms.unwrap_or(i64::MIN)),
            self.kind,
        )
    }
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut candidates: Vec<Candidate> = files
        .iter()
        .filter_map(|file| {
            let (kind, index, demo) = classify(file.file_name())?;
            Some(Candidate {
                file,
                root: (file.raw_path.as_str(), file.store_user_id.as_deref()),
                folder: file.parent_dir().replace('\\', "/"),
                index,
                demo,
                kind,
            })
        })
        .collect();
    candidates.sort_by(|a, b| {
        (a.root, &a.folder, a.demo, a.index)
            .cmp(&(b.root, &b.folder, b.demo, b.index))
            .then_with(|| a.preference().cmp(&b.preference()))
    });

    let mut slots = Vec::new();
    let mut seen: Vec<(usize, u64)> = Vec::new();
    let mut budget = MAX_SNAPSHOT_BYTES;
    let groups = candidates
        .chunk_by(|a, b| {
            a.root == b.root && a.folder == b.folder && a.demo == b.demo && a.index == b.index
        })
        .take(MAX_GROUPS);
    for group in groups {
        if slots.len() >= MAX_SLOTS {
            break;
        }
        if let Some(slot) = read_group(group, &mut seen, &mut budget) {
            slots.push(slot);
        }
    }
    if slots.is_empty() {
        return None;
    }
    serde_json::to_value(Document { slots }).ok()
}

/// The slot of one group of copies: the first complete read in preference
/// order, else the first read that broke off.
fn read_group(group: &[Candidate], seen: &mut Vec<(usize, u64)>, budget: &mut u64) -> Option<Slot> {
    let mut broken: Option<(Slot, (usize, u64))> = None;
    for candidate in group.iter().take(MAX_TRIES) {
        if candidate.file.size > MAX_FILE_BYTES || candidate.file.size > *budget {
            continue;
        }
        let Ok(bytes) = candidate.file.read_prefix(MAX_FILE_BYTES.min(*budget)) else {
            continue;
        };
        *budget = budget.saturating_sub(bytes.len() as u64);
        if !gvas::is_gvas(&bytes) {
            continue;
        }
        let fingerprint = (bytes.len(), fnv1a(&bytes));
        // A copied folder holds the same slot twice.
        if seen.contains(&fingerprint) {
            if candidate.kind == Kind::Main {
                return None;
            }
            continue;
        }
        let Some(file) = container::read(&bytes, SAVE_CLASS) else {
            continue;
        };
        let slot = read_slot(candidate, &file);
        if file.complete {
            seen.push(fingerprint);
            return Some(slot);
        }
        if broken.is_none() {
            broken = Some((slot, fingerprint));
        }
    }
    let (slot, fingerprint) = broken?;
    seen.push(fingerprint);
    Some(slot)
}

/// `[Demo_]WorldState_<n>.sav`, `[Demo_]WorldState_Backup_<n>_<k>.sav`,
/// `[Demo_]SpartaLastGood_<n>.sav[.bak]`: kind, slot and demo.
fn classify(name: &str) -> Option<(Kind, u32, bool)> {
    let (name, bak) = match strip_suffix_ci(name, ".bak") {
        Some(rest) => (rest, true),
        None => (name, false),
    };
    let stem = strip_suffix_ci(name, ".sav").or(bak.then_some(name))?;
    let (stem, demo) = match strip_prefix_ci(stem, "Demo_") {
        Some(rest) => (rest, true),
        None => (stem, false),
    };
    if let Some(rest) = strip_prefix_ci(stem, "WorldState_Backup_") {
        let (slot, copy) = rest.split_once('_')?;
        return (!bak).then_some((Kind::Backup(digits(copy)?), digits(slot)?, demo));
    }
    if let Some(rest) = strip_prefix_ci(stem, "WorldState_") {
        return (!bak).then_some((Kind::Main, digits(rest)?, demo));
    }
    let rest = strip_prefix_ci(stem, "SpartaLastGood_")?;
    let kind = if bak {
        Kind::LastGoodBak
    } else {
        Kind::LastGood
    };
    Some((kind, digits(rest)?, demo))
}

fn digits(text: &str) -> Option<u32> {
    if text.is_empty()
        || text.len() > MAX_INDEX_DIGITS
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

/// Writes runs of ten or more digits (Steam ids) as `<id>`.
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

// ---------------------------------------------------------------------------
// Value helpers

/// A property by name (`gvas::field`).
fn get<'a>(properties: &'a [Property], name: &str) -> Option<&'a Value> {
    gvas::field(properties, name)
}

/// A field of a struct value.
fn field<'a>(value: Option<&'a Value>, name: &str) -> Option<&'a Value> {
    get(value?.as_struct()?, name)
}

fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_list).unwrap_or(&[])
}

fn entries(value: Option<&Value>) -> &[(Value, Value)] {
    value.and_then(Value::as_map).unwrap_or(&[])
}

/// An integer property.
fn number(value: Option<&Value>) -> Option<i64> {
    value?.as_i64()
}

/// A count clamped to `0..=max`.
fn clamp(value: Option<i64>, max: u32) -> u32 {
    value.map_or(0, |value| {
        u32::try_from(value.clamp(0, i64::from(max))).unwrap_or(0)
    })
}

fn flag(value: Option<&Value>) -> bool {
    value.and_then(Value::as_bool).unwrap_or(false)
}

/// The keys of a map whose value is true.
fn true_keys(value: Option<&Value>) -> impl Iterator<Item = &Value> {
    entries(value)
        .iter()
        .filter(|(_, value)| value.as_bool() == Some(true))
        .map(|(key, _)| key)
}

/// A name, or the `TagName` of a `GameplayTag` struct.
fn tag_text(value: &Value) -> Option<&str> {
    match value {
        Value::Str(text) => Some(text),
        value => get(value.as_struct()?, "TagName")?.as_str(),
    }
}

/// A tag, class or UniqueID that fits the document's id pattern.
fn id_of(text: &str) -> Option<String> {
    let valid = !text.is_empty()
        && text.len() <= MAX_ID_CHARS
        && text != "None"
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'));
    valid.then(|| text.to_owned())
}

/// Readable text: printable, at most [`MAX_TEXT_CHARS`] characters, not
/// `None`.
fn printable(text: &str) -> Option<String> {
    let text = text.trim();
    let valid = !text.is_empty() && text != "None" && !text.chars().any(char::is_control);
    valid.then(|| text.chars().take(MAX_TEXT_CHARS).collect())
}

/// The class name at the end of an object path
/// (`/Game/.../ID_Melee_InflictBleed.ID_Melee_InflictBleed_C`), in the
/// table's spelling when the table knows it.
fn class_id(value: &Value) -> Option<String> {
    let path = value.as_str()?;
    let name = path.rsplit(['.', '/', ':']).next()?;
    if let Some((class, _, _)) = tables::tarstone(name) {
        return Some(class.to_owned());
    }
    id_of(name)
}

// ---------------------------------------------------------------------------
// Slot

fn read_slot(candidate: &Candidate, file: &container::File) -> Slot {
    let header = &file.header;
    let engine = &header.engine;
    Slot {
        file: mask_ids(&candidate.file.relative_path),
        slot_index: candidate.index,
        demo: candidate.demo,
        source: candidate.kind.source(),
        backup_index: match candidate.kind {
            Kind::Backup(copy) => Some(copy),
            _ => None,
        },
        build: Build {
            engine: format!("{}.{}.{}", engine.major, engine.minor, engine.patch),
            branch: engine
                .branch
                .chars()
                .filter(|ch| !ch.is_control())
                .take(MAX_BRANCH_CHARS)
                .collect(),
            save_game_version: header.save_game_version.min(MAX_SAVE_GAME_VERSION),
            ue4_version: header.ue4_version.min(MAX_UE4_VERSION),
            ue5_version: header
                .ue5_version
                .filter(|version| (MIN_UE5_VERSION..=MAX_UE5_VERSION).contains(version)),
        },
        player: file
            .player
            .as_deref()
            .filter(|player| has_data(player))
            .map(|player| read_player(player, file.progression.as_deref(), candidate.demo)),
        tarstones: file
            .tarstones
            .as_deref()
            .filter(|tarstones| has_data(tarstones))
            .map(read_tarstones),
        integrity: Integrity {
            complete: file.complete,
            objects: file.objects.min(MAX_OBJECTS),
            unknown_values: file.unknown_values.min(MAX_UNKNOWN_VALUES),
            trailing_bytes: (file.trailing_bytes as u64).min(crate::source::MAX_READ_BYTES),
        },
    }
}

/// A save object with more than its saved flag (`bHasBeenSaved`, which the
/// demo writes).
fn has_data(properties: &[Property]) -> bool {
    properties
        .iter()
        .any(|property| property.name != "bHasBeenSaved")
}

fn read_player(properties: &[Property], progression: Option<&[Property]>, demo: bool) -> Player {
    let top = |name: &str| get(properties, name);

    let mut earned: Vec<String> = true_keys(top("EarnedAchievements"))
        .filter_map(Value::as_str)
        .filter(|id| {
            id.len() == ACHIEVEMENT_ID_DIGITS && id.bytes().all(|byte| byte.is_ascii_digit())
        })
        .map(str::to_owned)
        .take(MAX_ACHIEVEMENT_KEYS)
        .collect();
    earned.sort();
    earned.dedup();
    earned.truncate(MAX_EARNED);
    let number_of = |id: &String| id.parse::<u32>().ok();
    let lockout = flag(top("SlayerSealLockout"));
    let counted = earned
        .iter()
        .filter_map(number_of)
        .filter(|number| {
            tables::ACHIEVEMENT_IDS.contains(number) && *number != tables::UNUSED_ACHIEVEMENT_ID
        })
        .count() as u32;
    let bosses = earned
        .iter()
        .filter_map(number_of)
        .filter(|number| tables::BOSS_ACHIEVEMENTS.contains(number))
        .count() as u32;

    let mut unlocked: Vec<String> = Vec::new();
    for key in true_keys(top("EquipmentUnlockState")).take(MAX_ENTRIES) {
        if unlocked.len() >= MAX_UNLOCKED {
            break;
        }
        if let Some(tag) = tag_text(key).and_then(id_of)
            && !unlocked.contains(&tag)
        {
            unlocked.push(tag);
        }
    }

    Player {
        deaths: clamp(number(top("TotalDeaths")), MAX_DEATHS),
        play_time_seconds: (!demo).then(|| {
            top("TotalPlayTimeSeconds")
                .and_then(Value::as_f64)
                .filter(|seconds| {
                    seconds.is_finite() && (0.0..=MAX_PLAY_SECONDS as f64).contains(seconds)
                })
                .map_or(0, |seconds| seconds as u64)
        }),
        new_game_plus: (!demo).then(|| clamp(number(top("NewGamePlus")), MAX_NEW_GAME_PLUS)),
        level: progression.map(|list| clamp(number(get(list, "CurrentLevel")), MAX_LEVEL)),
        achievements: Achievements {
            earned,
            count: counted.min(tables::ACHIEVEMENTS_TOTAL),
            total: tables::ACHIEVEMENTS_TOTAL,
        },
        bosses: (!lockout).then_some(Bosses {
            defeated: bosses.min(tables::BOSSES_TOTAL),
            total: tables::BOSSES_TOTAL,
        }),
        slayer_seal_lockout: lockout,
        weapon_levels: read_weapon_levels(top("WeaponStats"), &unlocked),
        unlocks: read_unlocks(&unlocked),
        beacons: Beacons {
            cleansed_count: 0,
            reached_count: 0,
            cleansed: beacon_ids(top("CleansedLandingAreas")),
            reached: beacon_ids(top("UnlockedLandingAreas")),
            current_spawn: top("CurrentSpawnLocation").and_then(spawn_text),
        }
        .counted(),
        lute_tracks: read_lute_tracks(top("PlayedLuteTracks")),
        ova: Ova {
            count: clamp(
                item_count(top("DropItems"), tables::OVUM_ITEM),
                tables::OVA_TOTAL,
            ),
            total: tables::OVA_TOTAL,
        },
        map_pieces: read_map_pieces(top("DropItems")),
    }
}

/// The count of an item class in `DropItems` (a map of item class path to
/// count), or `None` when the map has no such key.
fn item_count(items: Option<&Value>, class: &str) -> Option<i64> {
    entries(items)
        .iter()
        .take(MAX_ENTRIES)
        .find(|(key, _)| item_class(key).is_some_and(|name| name.eq_ignore_ascii_case(class)))
        .and_then(|(_, count)| number(Some(count)))
}

/// The class name at the end of an object path (`.../ID_Ovum.ID_Ovum_C`).
fn item_class(value: &Value) -> Option<&str> {
    value.as_str()?.rsplit(['.', '/', ':']).next()
}

fn read_map_pieces(items: Option<&Value>) -> MapPieces {
    let held: Vec<&'static str> = tables::MAP_PIECES
        .iter()
        .copied()
        .filter(|class| item_count(items, class).is_some_and(|count| count > 0))
        .collect();
    MapPieces {
        count: held.len() as u32,
        total: tables::MAP_PIECES_TOTAL,
        held,
    }
}

impl Beacons {
    fn counted(mut self) -> Self {
        self.cleansed_count = self.cleansed.len() as u32;
        self.reached_count = self.reached.len() as u32;
        self
    }
}

/// `CurrentSpawnLocation`: a text from the landing area or location string
/// table, as its key.
fn spawn_text(value: &Value) -> Option<String> {
    match value {
        Value::Text(text) => printable(text.display()?),
        _ => None,
    }
}

fn read_unlocks(unlocked: &[String]) -> Unlocks {
    let group = || UnlockGroup {
        unlocked: Vec::new(),
        count: 0,
        total: tables::UNLOCK_GROUP_TOTAL,
    };
    let (mut shells, mut weapons, mut sidearms) = (group(), group(), group());
    let mut seals = Vec::new();
    let mut other = Vec::new();
    let push = |group: &mut UnlockGroup, id: &str, name: Option<&'static str>| {
        if group.unlocked.len() < MAX_GROUP_UNLOCKS {
            group.count += u32::from(name.is_some());
            group.unlocked.push(Named {
                id: id.to_owned(),
                name,
            });
        }
    };
    for tag in unlocked {
        if strip_prefix_ci(tag, "CharacterId.Player.Shell.").is_some() {
            push(&mut shells, tag, tables::shell_name(tag));
        } else if let Some((name, sidearm)) = tables::weapon(tag) {
            let group = if sidearm { &mut sidearms } else { &mut weapons };
            push(group, tag, Some(name));
        } else if strip_prefix_ci(tag, "Weapon.Seal.").is_some() {
            if seals.len() < MAX_SEALS {
                seals.push(tag.clone());
            }
        } else if other.len() < MAX_OTHER_UNLOCKS {
            other.push(tag.clone());
        }
    }
    for group in [&mut shells, &mut weapons, &mut sidearms] {
        group.count = group.count.min(group.total);
    }
    Unlocks {
        shells,
        weapons,
        sidearms,
        seals,
        other,
    }
}

fn read_weapon_levels(stats: Option<&Value>, unlocked: &[String]) -> Vec<WeaponLevel> {
    let mut levels: Vec<WeaponLevel> = Vec::new();
    for (key, value) in entries(stats) {
        if levels.len() >= MAX_WEAPON_LEVELS {
            break;
        }
        let Some(id) = tag_text(key).and_then(id_of) else {
            continue;
        };
        if levels.iter().any(|known| known.id == id) {
            continue;
        }
        let level = entries(field(Some(value), "PermanentStats"))
            .iter()
            .find(|(stat, _)| tag_text(stat) == Some(tables::WEAPON_LEVEL_STAT))
            .and_then(|(_, level)| number(Some(level)));
        let known = tables::weapon(&id);
        levels.push(WeaponLevel {
            name: known.map(|(name, _)| name),
            kind: known.map(|(_, sidearm)| if sidearm { "sidearm" } else { "weapon" }),
            level: clamp(level, MAX_WEAPON_LEVEL),
            unlocked: unlocked.iter().any(|tag| tag.eq_ignore_ascii_case(&id)),
            id,
        });
    }
    levels
}

fn beacon_ids(value: Option<&Value>) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for item in list(value).iter().take(MAX_ENTRIES) {
        if ids.len() >= MAX_BEACONS {
            break;
        }
        if let Some(id) = item.as_str().and_then(id_of)
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    }
    ids
}

fn read_lute_tracks(value: Option<&Value>) -> LuteTracks {
    let mut played: Vec<String> = Vec::new();
    for key in true_keys(value).take(MAX_LUTE_KEYS) {
        if played.len() >= MAX_LUTE_TRACKS {
            break;
        }
        if let Some(track) = key.as_str().and_then(printable)
            && !played.contains(&track)
        {
            played.push(track);
        }
    }
    LuteTracks {
        count: played.len() as u32,
        played,
        total: tables::LUTE_TRACKS_TOTAL,
    }
}

// ---------------------------------------------------------------------------
// Tarstones

fn read_tarstones(properties: &[Property]) -> Tarstones {
    let mut owned: Vec<Tarstone> = Vec::new();
    for (key, data) in entries(get(properties, "TarstoneLevels")) {
        if owned.len() >= MAX_TARSTONES {
            break;
        }
        let Some(id) = class_id(key) else {
            continue;
        };
        if owned.iter().any(|stone| stone.id == id) {
            continue;
        }
        let known = tables::tarstone(&id);
        let optional = |name: &str| {
            number(field(Some(data), name)).map(|value| clamp(Some(value), MAX_TARSTONE_COUNTER))
        };
        owned.push(Tarstone {
            name: known.map(|(_, name, _)| name),
            group: known.map(|(_, _, group)| group),
            // Stored 0 to 2, shown as Lv.1 to Lv.3.
            level: clamp(number(field(Some(data), "Level")), MAX_TARSTONE_LEVEL - 1) + 1,
            exp: clamp(number(field(Some(data), "exp")), MAX_TARSTONE_EXP),
            durability: optional("Durability"),
            stacks: optional("Stacks"),
            id,
        });
    }
    let mut builds: Vec<TarstoneBuild> = Vec::new();
    for (key, build) in entries(get(properties, "TarstoneBuilds")) {
        if builds.len() >= MAX_BUILDS {
            break;
        }
        let Some(id) = tag_text(key).and_then(id_of) else {
            continue;
        };
        if builds.iter().any(|known| known.weapon.id == id) {
            continue;
        }
        builds.push(TarstoneBuild {
            weapon: Named {
                name: tables::weapon(&id)
                    .map(|(name, _)| name)
                    .or_else(|| tables::shell_name(&id)),
                id,
            },
            sockets: sockets(list(field(Some(build), "Tarstones")), MAX_BUILD_SOCKETS),
        });
    }
    Tarstones {
        count: owned.len() as u32,
        owned,
        total_for_achievement: tables::TARSTONES_FOR_ACHIEVEMENT,
        builds,
        support: sockets(
            list(get(properties, "TarstoneSupportBuild")),
            MAX_SUPPORT_SOCKETS,
        ),
    }
}

/// The filled sockets of a build (an array of stone classes; an empty
/// socket is a null object).
fn sockets(stones: &[Value], cap: usize) -> Vec<Socket> {
    stones
        .iter()
        .take(cap)
        .enumerate()
        .filter_map(|(slot, stone)| {
            let id = class_id(stone)?;
            Some(Socket {
                slot: slot as u32,
                stone: Named {
                    name: tables::tarstone(&id).map(|(_, name, _)| name),
                    id,
                },
            })
        })
        .collect()
}
