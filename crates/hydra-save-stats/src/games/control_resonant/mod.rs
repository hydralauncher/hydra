//! CONTROL Resonant (Remedy, Northlight engine, Steam 3669870).
//!
//! Steam Cloud keeps flat files in `userdata/<id>/3669870/remote/`; Steam
//! emulators and GOG Galaxy keep the same names in their own folders. A
//! slot is one playthrough (`slot-<n>`); each of its saves is four files
//! `slot-<n>_<save>-<part>`, where `<save>` is `auto-<0-9>` (a ring of ten
//! autosaves), `key-<id>` (one per story key moment) or `return` (a return
//! point), and `<part>` is:
//! - `header` (117 to 246 bytes): save time, save counter, slot, play time,
//!   jump point (see `header.rs`);
//! - `persi-global` (13 to 79 KB): world facts and progression sections
//!   (see `global.rs`);
//! - `player` (68 bytes) and `bundle-container` (1 to 63 KB): not decoded.
//!
//! Every part has the Northlight envelope (`formats::northlight`, `RMDB`
//! version 2). A slot is read from its newest save, the one with the
//! highest save counter; when that save's `persi-global` fails its checks,
//! the next newest one that passes is used. Two folders whose slots share
//! the newest save, or the save read, are copies of one slot: the copy that
//! read furthest is kept (see `completeness`). macOS `._` resource files
//! are ignored. `preferences_data` and `preferences_savegame` (settings,
//! including Assist Mode) are not read.
//!
//! Checked on the corpus (670 saves in 46 slots, 40 snapshots: every
//! envelope and CRC valid, every header version 16 with its slot equal to
//! the file name's, every `persi-global` 23/4 with sorted fact tables and
//! every section walk complete):
//! - the save counter is unique in a slot, and play time and save time never
//!   decrease with it; between consecutive saves play time grows by no more
//!   than the save time plus a minute in 615 of 624 pairs, and by at most
//!   1.5 times the save time in the rest (short gaps);
//! - the header time is the file's modification time within 10 seconds for
//!   509 of 670 saves, exactly one hour off for 155 (the time zone of the
//!   recorded modification time) and further off for 6 (files copied later);
//! - world level, every district's level and XP, and the Talents graph's
//!   node set never decrease with the save counter; every Talents node is a
//!   named talent (`t_*`) in the MIT editor's table, and the graph's other
//!   list is always empty;
//! - world level goes from 0 straight to 2, with or before the first
//!   (Debris) defeat (6 of 6 slots), then up one step at a time: in the
//!   same save as each later Resonant defeat or the next one (58 of 58),
//!   and at some story points with no defeat (14 steps);
//! - a Resonant's `defeated` flag never appears without its boss ability's
//!   `unlocked` flag (the Debris one's ability came first in 7 saves), and
//!   `defeated_all_resonants` is set exactly when all six are;
//! - map unlock flags never clear. The flags of dodge, air dodge, dash,
//!   jump, surge and perfect dodge never clear; the other abilities' did in
//!   5 of 624 consecutive pairs, each time with another one set, so
//!   `abilities` is the set the save has at that point;
//! - the 17 key-moment ids are the same for every player, and each one's
//!   jump points name one story quest. The `epilogue` one is in 6 slots,
//!   all at world level 8 or 9 with at least five Resonants defeated: the
//!   same 6 slots whose newest save has the final mission's
//!   `quests/final_fight/completed_final_fight` fact.
//!
//! Left out, for want of a meaning confirmed on real saves: the New Game+
//! playthrough word (0 on every corpus header), the header flag bytes and
//! applied entitlements, the Melee graph (its lists shrink between saves in
//! 18 and 28 of 624 pairs), the ability loadout, the outfit section, the
//! narrative objects (collectibles and enemy research share one list), the
//! reward section (SHÜM scores) and every other world fact (quests, tasks,
//! encounters, artifacts, outfits): their names are only in a table
//! without a license. That table's main-story missions are not counted
//! either: it lists 26 where guides count 23 main quests, and some of its
//! tests stand in for a mission (a keycard picked up, a boss's opening
//! flag). No known fact is an achievement; in the corpus only Steam
//! emulators' own files (`achievements.ini`) hold any.
//!
//! Sources (facts only, no code copied):
//! - tgbender/control-resonant-save-editor (MIT): the envelope, the fact
//!   tables, the head of the progression sections, and the fact keys and
//!   names in `tables.rs`.
//! - SonOfSaris/CRStatsPage (no license): the header layout, the district
//!   section and its ids, the zone names, and the final mission's fact the
//!   epilogue check above uses.
//! - Gh0stR1pp3r/control-resonant-save-patcher (no license): the header
//!   version and its entitlement tail.

mod document;
mod global;
mod header;
mod tables;

use std::collections::BTreeMap;

use crate::source::SaveFile;
use document::*;

pub const GAME: crate::Game = crate::Game {
    slug: "control-resonant",
    contract_version: 1,
    steam_app_ids: &["3669870"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// The RMDB envelope version of every file this module reads.
const ENVELOPE_VERSION: u32 = 2;
/// Where the RMDB envelope keeps its CRC-32: after the magic and the two
/// version words.
const ENVELOPE_CRC_OFFSET: usize = 12;
/// Files looked at per snapshot.
const MAX_FILES: usize = 8192;
/// Slots per snapshot, counting each folder's apart (the schema's bound).
const MAX_SLOTS: usize = 16;
/// Saves kept per slot: ten autosaves, a return point and 17 key moments
/// in the corpus.
const MAX_SAVES_PER_SLOT: usize = 64;
/// Highest slot number (two digits).
const MAX_SLOT: u32 = 99;
/// Digits of the slot number in `slot-<n>`.
const MAX_SLOT_DIGITS: usize = 2;
/// Digits of the number in `auto-<n>` and `key-<id>`.
const MAX_SAVE_ID_DIGITS: usize = 10;
/// Headers are at most 246 bytes in the corpus, `persi-global` 79 KB.
const MAX_HEADER_BYTES: u64 = 4096;
/// Largest `persi-global` read.
const MAX_GLOBAL_BYTES: u64 = 2 << 20;
/// `persi-global` files tried per slot, newest first.
const MAX_GLOBAL_TRIES: usize = 4;
/// Bytes one snapshot may read in all.
const MAX_SNAPSHOT_BYTES: u64 = 32 << 20;
/// Save times kept, Unix seconds: 2000-01-01 to 2100-01-01 UTC (the
/// schema's bounds).
const MIN_SAVED_AT: i64 = 946_684_800;
const MAX_SAVED_AT: i64 = 4_102_444_800;
/// An area name's longest form, as `document::NAME` allows.
const MAX_AREA_LEN: usize = 64;
/// The schema's bounds: key-moment saves in a slot, world and district
/// levels, district XP and Talents nodes.
const MAX_KEY_MOMENTS: u32 = 256;
const MAX_LEVEL: u32 = 100;
const MAX_XP: u32 = 100_000_000;
const MAX_TALENTS: u32 = 1024;
/// Counted values are capped at the schema's bound.
const MAX_COUNT: f64 = 1e9;

#[derive(Default)]
struct SaveFiles<'a> {
    header: Option<&'a SaveFile>,
    global: Option<&'a SaveFile>,
}

struct SlotFiles<'a> {
    raw_path: &'a str,
    slot: u32,
    saves: BTreeMap<String, SaveFiles<'a>>,
}

enum Part {
    Header,
    Global,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    // One group per save location, account, subfolder and slot. The account
    // id only tells groups apart; it is never output.
    let mut groups: BTreeMap<(&str, Option<&str>, &str, u32), SlotFiles> = BTreeMap::new();
    for file in files.iter().take(MAX_FILES) {
        let Some((slot, save, part)) = classify(file.file_name()) else {
            continue;
        };
        let key = (
            file.raw_path.as_str(),
            file.store_user_id.as_deref(),
            file.parent_dir(),
            slot,
        );
        if !groups.contains_key(&key) && groups.len() >= MAX_SLOTS {
            continue;
        }
        let group = groups.entry(key).or_insert_with(|| SlotFiles {
            raw_path: &file.raw_path,
            slot,
            saves: BTreeMap::new(),
        });
        if !group.saves.contains_key(save) && group.saves.len() >= MAX_SAVES_PER_SLOT {
            continue;
        }
        let entry = group.saves.entry(save.to_owned()).or_default();
        match part {
            Part::Header => entry.header = Some(file),
            Part::Global => entry.global = Some(file),
        }
    }

    let mut budget = MAX_SNAPSHOT_BYTES;
    // A copied folder holds the same slot twice, and one copy may lack a
    // file another has: of the copies of one slot, the one that read
    // furthest is kept, whichever folder comes first.
    let mut copies: Vec<(Vec<u32>, Slot)> = Vec::new();
    for (fingerprints, slot) in groups
        .values()
        .filter_map(|group| read_slot(group, &mut budget))
    {
        let copy = copies
            .iter_mut()
            .find(|(seen, _)| fingerprints.iter().any(|print| seen.contains(print)));
        match copy {
            Some((seen, kept)) => {
                seen.extend(fingerprints);
                if completeness(&slot) > completeness(kept) {
                    *kept = slot;
                }
            }
            None => copies.push((fingerprints.to_vec(), slot)),
        }
    }
    let mut slots: Vec<Slot> = copies.into_iter().map(|(_, slot)| slot).collect();
    if slots.is_empty() {
        return None;
    }
    slots.sort_by_key(|slot| std::cmp::Reverse(slot.saved_at));
    serde_json::to_value(Document { slots }).ok()
}

/// `slot-<n>_<save>-header` or `slot-<n>_<save>-persi-global`: slot, save
/// and part. Other parts and `._` resource files are not read.
fn classify(name: &str) -> Option<(u32, &str, Part)> {
    let rest = name.strip_prefix("slot-")?;
    let (digits, rest) = rest.split_once('_')?;
    if !(1..=MAX_SLOT_DIGITS).contains(&digits.len())
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let slot: u32 = digits.parse().ok().filter(|slot| *slot <= MAX_SLOT)?;
    let (save, part) = if let Some(save) = rest.strip_suffix("-header") {
        (save, Part::Header)
    } else {
        (rest.strip_suffix("-persi-global")?, Part::Global)
    };
    save_kind(save)?;
    Some((slot, save, part))
}

/// `auto-<n>`, `key-<id>` or `return`.
fn save_kind(save: &str) -> Option<SaveKind> {
    let number = |text: &str| {
        (1..=MAX_SAVE_ID_DIGITS).contains(&text.len())
            && text.bytes().all(|byte| byte.is_ascii_digit())
    };
    if save == "return" {
        Some(SaveKind::ReturnPoint)
    } else if save.strip_prefix("auto-").is_some_and(number) {
        Some(SaveKind::Autosave)
    } else if save.strip_prefix("key-").is_some_and(number) {
        Some(SaveKind::KeyMoment)
    } else {
        None
    }
}

fn location(raw_path: &str) -> Location {
    let lower = raw_path.to_ascii_lowercase();
    if lower.contains("/userdata/") {
        Location::SteamUserdata
    } else if lower.contains("gog.com/galaxy") {
        Location::GogGalaxy
    } else if [
        "gse saves",
        "goldberg",
        "/codex/",
        "/rune/",
        "steamemu",
        "/empress/",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        Location::Emulator
    } else {
        Location::Other
    }
}

/// Reads `file` whole from the snapshot budget, unless it is bigger than
/// `limit`.
fn read(file: &SaveFile, limit: u64, budget: &mut u64) -> Option<Vec<u8>> {
    if file.size > limit || file.size > *budget {
        return None;
    }
    let bytes = file.read_prefix(limit).ok()?;
    *budget = budget.saturating_sub(bytes.len() as u64);
    Some(bytes)
}

struct ReadHeader<'a> {
    kind: SaveKind,
    header: header::Header,
    fingerprint: u32,
    global: Option<&'a SaveFile>,
}

/// The slot, and the header fingerprints of its newest save and of the save
/// it is read from: a copy of the slot shares one of them.
fn read_slot(group: &SlotFiles, budget: &mut u64) -> Option<([u32; 2], Slot)> {
    let mut integrity = Integrity::default();
    let mut headers: Vec<ReadHeader> = Vec::new();
    for (save, files) in &group.saves {
        let Some(file) = files.header else {
            continue;
        };
        let read_header = read(file, MAX_HEADER_BYTES, budget).and_then(|bytes| {
            let header = header::read(&bytes)?;
            (u32::from(header.slot) == group.slot).then(|| ReadHeader {
                kind: save_kind(save).unwrap_or(SaveKind::Autosave),
                header,
                // The checked CRC-32 stands for the bytes.
                fingerprint: crate::bytes::u32_le(&bytes, ENVELOPE_CRC_OFFSET).unwrap_or(0),
                global: files.global,
            })
        });
        match read_header {
            Some(read_header) => headers.push(read_header),
            None => integrity.saves_unreadable += 1,
        }
    }
    integrity.saves_read = headers.len() as u32;
    if headers.is_empty() {
        return None;
    }
    headers.sort_by_key(|read| std::cmp::Reverse((read.header.save_counter, read.header.saved_at)));

    let key_moments: Vec<&ReadHeader> = headers
        .iter()
        .filter(|read| read.kind == SaveKind::KeyMoment)
        .collect();
    let epilogue_reached = key_moments
        .iter()
        .any(|read| read.header.jump_point.contains("/epilogue/"));

    // The newest save whose `persi-global` reads, else the newest header.
    let mut chosen = 0;
    let mut progress = None;
    for (index, read_header) in headers.iter().enumerate().take(MAX_GLOBAL_TRIES) {
        let global = read_header
            .global
            .and_then(|file| read(file, MAX_GLOBAL_BYTES, budget))
            .and_then(|bytes| global::read(&bytes));
        if let Some(global) = global {
            chosen = index;
            integrity.sections_read = global.sections.is_some();
            progress = Some(progress_of(&global));
            break;
        }
    }
    integrity.older_save = chosen != 0;
    let read_from = headers.get(chosen)?;
    let fingerprints = [headers.first()?.fingerprint, read_from.fingerprint];

    let header = &read_from.header;
    let slot = Slot {
        location: location(group.raw_path),
        slot: group.slot,
        kind: read_from.kind,
        saved_at: i64::try_from(header.saved_at)
            .ok()
            .filter(|time| (MIN_SAVED_AT..=MAX_SAVED_AT).contains(time)),
        play_time_seconds: header.play_time_seconds,
        saves_made: header.save_counter,
        area: area(&header.jump_point),
        key_moments: (key_moments.len() as u32).min(MAX_KEY_MOMENTS),
        epilogue_reached,
        progress,
        integrity,
    };
    Some((fingerprints, slot))
}

/// How far a copy of a slot read, compared field by field: a
/// `persi-global` that read, its sections, the newest save's own
/// `persi-global` rather than an older one, then more readable headers.
fn completeness(slot: &Slot) -> (bool, bool, bool, u32) {
    (
        slot.progress.is_some(),
        slot.integrity.sections_read,
        !slot.integrity.older_save,
        slot.integrity.saves_read,
    )
}

/// The first segment of a jump point (`/zone_downtown/quests/...`), when it
/// is a plain internal name.
fn area(jump_point: &str) -> Option<String> {
    let first = jump_point.trim_start_matches('/').split('/').next()?;
    let valid = !first.is_empty()
        && first.len() <= MAX_AREA_LEN
        && first
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    valid.then(|| first.to_ascii_lowercase())
}

/// A numeric fact as a count: finite, at least 0, rounded, capped. Absent
/// facts are 0, their default.
fn amount(global: &global::Global, key: u64) -> u64 {
    global
        .number(key)
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map_or(0, |value| value.round().min(MAX_COUNT) as u64)
}

fn progress_of(global: &global::Global) -> Progress {
    let sections = global.sections.as_ref();
    let zones = tables::ZONES
        .iter()
        .map(|(zone, map_flag, district)| {
            let state = sections
                .and_then(|sections| sections.districts.iter().find(|(id, _, _)| id == district));
            ZoneState {
                zone: *zone,
                map_unlocked: global.flag(*map_flag),
                level: state.map(|(_, level, _)| (*level).min(MAX_LEVEL)),
                xp: state.map(|(_, _, xp)| (*xp).min(MAX_XP)),
            }
        })
        .collect();
    let materials = tables::MATERIALS
        .iter()
        .filter_map(|(key, id, name)| {
            let count = amount(global, *key);
            (count > 0).then_some(Material { id, name, count })
        })
        .collect();
    Progress {
        world_level: sections.map(|sections| sections.world_level.min(MAX_LEVEL)),
        talents: sections
            .and_then(|sections| sections.talents)
            .map(|talents| talents.min(MAX_TALENTS)),
        zones,
        resonants_defeated: tables::RESONANTS
            .iter()
            .filter(|(key, _)| global.flag(*key))
            .map(|(_, resonant)| *resonant)
            .collect(),
        all_resonants_defeated: global.flag(tables::ALL_RESONANTS),
        abilities: tables::ABILITIES
            .iter()
            .filter(|(key, _)| global.flag(*key))
            .map(|(_, name)| *name)
            .collect(),
        currencies: Currencies {
            source: amount(global, tables::SOURCE),
            talent_points: amount(global, tables::TALENT_POINTS),
            power_upgrade_points: amount(global, tables::POWER_UPGRADE_POINTS),
            health_upgrade_points: amount(global, tables::HEALTH_UPGRADE_POINTS),
            reset_items: amount(global, tables::RESET_ITEMS),
            living_shards: amount(global, tables::LIVING_SHARDS),
            resonant_tokens: amount(global, tables::RESONANT_TOKENS),
        },
        materials,
    }
}
