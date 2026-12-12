//! CONTROL Ultimate Edition (Remedy, Northlight engine, Steam 870780).
//!
//! Steam Cloud keeps flat files in `userdata/<id>/870780/remote/`; Steam
//! emulators keep the same files under their own folder, often in a
//! `remote/` subfolder. A slot is a set of `savegame-slot-NN_<kind>` files:
//! - `_persistent` (55 to 92 KB): the player-wide state, 11 typed records
//!   (see `persistent.rs`).
//! - `_global` (0.5 to 2.7 KB): where the save puts the player (spawn world,
//!   sector and Control Point), the story streaming states and a mission
//!   list.
//! - `_hub`, `_maintenance`, `_research`, `_containment`, `_foundation`,
//!   `_awe`, `_expedition`: one per sector the player has been to, with that
//!   sector's entity state (not decoded).
//! - `_meta` (16 or 32 bytes): `u32 1, u32 n, n × u64`; not read.
//!
//! Slot 0 is the game in progress. Slots 1 to 10 are the checkpoints the
//! game keeps at mission starts: in all 43 corpus folders slot 0 is the
//! newest file and has the highest value of every counter below, and slots
//! 1 to 10 are in story order (each one's completed missions, collectibles
//! and Control Points are subsets of the next one's). The document reads
//! slot 0, or the newest readable slot when slot 0 fails its checks. Two
//! folders whose slots read from the same `_persistent` bytes are copies of
//! one game: the copy that read furthest is kept (see `completeness`).
//!
//! Every file but `_meta` has the Northlight envelope (`formats::northlight`,
//! version 6) followed by its kind as a `u32`-length string. A slot is read
//! only when its `_persistent` CRC-32 matches and its player record reads to
//! its exact end; the other records are optional.
//!
//! Checked on the corpus (193 slots in 43 folders, 40 snapshots: every
//! envelope and CRC valid, every record version the same, every record read
//! to its exact end):
//! - ability points: unspent plus spent equals total in every save, and the
//!   total never drops from one checkpoint to the next;
//! - completed missions (state 2, not an alert), collectibles
//!   (`foundNarrativeObjects`) and Control Points only grow, as sets, from
//!   each checkpoint to the next and to slot 0;
//! - powers appear in story order (Melee from the first checkpoint, Launch
//!   from the second, Evade from the third, Levitate from the sixth for
//!   every player; Shield and Seize vary) and are never lost;
//! - weapon form items are one per form, the tier replacing the lower one;
//!   Grip is there from the start and Shatter is the second form;
//! - unlocked outfits only grow, and a new game has the four the Ultimate
//!   Edition gives everyone.
//!
//! Left out, for want of a meaning confirmed on real saves:
//! - the `PlayerProperties` `level` (0 to 11; 0 only in the 4 slots with no
//!   power yet). It never drops from one checkpoint to the next (150 of 150
//!   steps) and rises with the story, but the completed missions do not set
//!   it (10 of the 87 distinct sets of completed missions come with more
//!   than one level), nor do the sectors visited or the ability points; and
//!   guides give Jesse no level (only enemies show one), so nothing on
//!   screen confirms what it is;
//! - `progressionLevel` (1 to 4), which also grows with the story;
//! - `sectorsVisited`, `foundLocations` and `enemyTypesUnlocked` (growing
//!   sets of GIDs with no names);
//! - Bureau Alert states (alerts repeat, so their states go both ways);
//! - the TRIALS record (Board Countermeasures: its "completed" list shrinks
//!   between checkpoints);
//! - mods and resources (item names only in reg2k's table);
//! - the global variables (186 unnamed hashes);
//! - the LOOT_DROP record's final counter (an event count, about 365 per
//!   mission and up to 0.36 per second, not time).
//!
//! Control keeps no play time or save time in its files, and shows neither
//! (Continue loads slot 00; there is no save list): no value in any record,
//! `_global` or the global variables grows with wall-clock time, and
//! time-like values are as common just after a save as just before it.
//! Assist Mode is one global option in `preferences_data`, a positional
//! settings blob with no names (and an install id); it is not read.
//! No record names an achievement; in the corpus only Steam emulators' own
//! files (`achievements.ini`) hold any.
//!
//! Sources (facts only, no code copied): reg2k's Control save editor
//! (reg2k.github.io/control-save-editor-beta, no license): the envelope,
//! the record list, the layouts of PlayerProperties, MissionManager,
//! Inventory and Outfit, and the ids in `tables.rs`. atb00ker/savegame (MIT)
//! public saves, used to check the layouts.

mod document;
mod persistent;
mod tables;

use std::collections::BTreeMap;

use crate::bytes::Reader;
use crate::formats::northlight;
use crate::source::SaveFile;
use document::*;

pub const GAME: crate::Game = crate::Game {
    slug: "control-ultimate-edition",
    contract_version: 1,
    steam_app_ids: &["870780"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// The envelope version of every file this module reads.
const VERSION: u32 = 6;
/// Where the envelope keeps its CRC-32: after the two version words.
const ENVELOPE_CRC_OFFSET: usize = 8;
/// Files looked at per snapshot.
const MAX_FILES: usize = 4096;
/// Save folders per snapshot (the schema's bound).
const MAX_FOLDERS: usize = 8;
/// Files kept per slot: ten kinds are known (`_persistent`, `_global`,
/// `_meta` and seven sectors).
const MAX_PARTS_PER_SLOT: usize = 16;
/// Slots tried per folder before giving up.
const MAX_TRIES: usize = 12;
/// Highest slot number (two digits).
const MAX_SLOT: u32 = 99;
/// Slot 0: the game in progress; the others are mission checkpoints.
const IN_PROGRESS_SLOT: u32 = 0;
/// Digits of the slot number in `savegame-slot-NN`.
const MAX_SLOT_DIGITS: usize = 2;
/// `_persistent` is at most 92 KB in the corpus, `_global` at most 2.7 KB.
const MAX_PERSISTENT_BYTES: u64 = 1 << 20;
/// Largest `_global` read.
const MAX_GLOBAL_BYTES: u64 = 64 << 10;
/// Enough of a sector file for its envelope and name.
const SECTOR_PREFIX: u64 = 64;
/// Bytes one snapshot may read in all.
const MAX_SNAPSHOT_BYTES: u64 = 24 << 20;
/// Longest file kind and sector name kept.
const MAX_KIND_LEN: usize = 32;
/// `_global` strings between the spawn sector and the streaming states:
/// the Control Point and the three of the save point.
const GLOBAL_STRINGS_AFTER_SECTOR: usize = 4;
/// Bytes of one GID (`u64`), as `_global` lists its missions.
const GID_LEN: usize = size_of::<u64>();
/// An outfit entry's status for a locked outfit.
const OUTFIT_LOCKED: u32 = 0;
/// The schema's bounds: Source, each ability-point count, completed
/// missions, collectibles, Control Points (in all and per sector) and
/// sectors listed.
const MAX_SOURCE: u64 = 1_000_000_000;
const MAX_ABILITY_POINTS: u32 = 100_000;
const MAX_MISSIONS_COMPLETED: u32 = 1024;
const MAX_COLLECTIBLES: u32 = 4096;
const MAX_CONTROL_POINTS: u32 = 1024;
const MAX_CONTROL_POINT_SECTORS: usize = 16;
const MAX_SECTORS: usize = 16;

/// One file of a slot.
struct Part<'a> {
    file: &'a SaveFile,
    kind: String,
}

/// The slots of one folder, by number.
struct Folder<'a> {
    raw_path: &'a str,
    slots: BTreeMap<u32, Vec<Part<'a>>>,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    // One folder per save location, account and subfolder. The account id
    // only tells folders apart; it is never output.
    let mut folders: BTreeMap<(&str, Option<&str>, &str), Folder> = BTreeMap::new();
    for file in files.iter().take(MAX_FILES) {
        let Some((slot, kind)) = classify(file.file_name()) else {
            continue;
        };
        let key = (
            file.raw_path.as_str(),
            file.store_user_id.as_deref(),
            file.parent_dir(),
        );
        if !folders.contains_key(&key) && folders.len() >= MAX_FOLDERS {
            continue;
        }
        let folder = folders.entry(key).or_insert_with(|| Folder {
            raw_path: &file.raw_path,
            slots: BTreeMap::new(),
        });
        let parts = folder.slots.entry(slot).or_default();
        if parts.len() < MAX_PARTS_PER_SLOT && !parts.iter().any(|part| part.kind == kind) {
            parts.push(Part { file, kind });
        }
    }

    let mut budget = MAX_SNAPSHOT_BYTES;
    // A copied folder holds the same game twice, and one copy may lack a
    // file another has: of the copies of one `_persistent`, the one that
    // read furthest is kept, whichever folder comes first.
    let mut copies: Vec<((usize, u32), Save)> = Vec::new();
    for (fingerprint, save) in folders
        .values()
        .filter_map(|folder| read_folder(folder, &mut budget))
    {
        match copies.iter_mut().find(|(seen, _)| *seen == fingerprint) {
            Some((_, kept)) => {
                if completeness(&save) > completeness(kept) {
                    *kept = save;
                }
            }
            None => copies.push((fingerprint, save)),
        }
    }
    let mut saves: Vec<Save> = copies.into_iter().map(|(_, save)| save).collect();
    if saves.is_empty() {
        return None;
    }
    saves.sort_by_key(|save| std::cmp::Reverse(save.file_modified_at_ms));
    serde_json::to_value(Document { saves }).ok()
}

/// `savegame-slot-NN_<kind>`: slot and kind.
fn classify(name: &str) -> Option<(u32, String)> {
    let rest = name.strip_prefix("savegame-slot-")?;
    let (digits, kind) = rest.split_once('_')?;
    let valid_digits = (1..=MAX_SLOT_DIGITS).contains(&digits.len())
        && digits.bytes().all(|byte| byte.is_ascii_digit());
    let valid_kind = !kind.is_empty()
        && kind.len() <= MAX_KIND_LEN
        && kind
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'_');
    if !valid_digits || !valid_kind {
        return None;
    }
    let slot = digits.parse().ok().filter(|slot| *slot <= MAX_SLOT)?;
    Some((slot, kind.to_owned()))
}

fn location(raw_path: &str) -> Location {
    let lower = raw_path.to_ascii_lowercase();
    if lower.contains("/userdata/") {
        Location::SteamUserdata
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

fn part<'a>(parts: &'a [Part], kind: &str) -> Option<&'a SaveFile> {
    parts
        .iter()
        .find(|part| part.kind == kind)
        .map(|part| part.file)
}

/// Reads `file` whole, from the snapshot budget. `None` when it is bigger
/// than `limit`.
fn read(file: &SaveFile, limit: u64, budget: &mut u64) -> Option<Vec<u8>> {
    if file.size > limit {
        return None;
    }
    read_prefix(file, limit, budget)
}

/// Reads at most `limit` bytes of `file`, from the snapshot budget.
fn read_prefix(file: &SaveFile, limit: u64, budget: &mut u64) -> Option<Vec<u8>> {
    if file.size.min(limit) > *budget {
        return None;
    }
    let bytes = file.read_prefix(limit).ok()?;
    *budget = budget.saturating_sub(bytes.len() as u64);
    Some(bytes)
}

/// The folder's save, and the length and stored CRC-32 of the `_persistent`
/// it read, which copies of the folder share.
fn read_folder(folder: &Folder, budget: &mut u64) -> Option<((usize, u32), Save)> {
    // Slot 0 first, then the newest files.
    let mut order: Vec<(u32, &[Part])> = folder
        .slots
        .iter()
        .filter(|(_, parts)| part(parts, "persistent").is_some())
        .map(|(slot, parts)| (*slot, parts.as_slice()))
        .collect();
    order.sort_by_key(|(slot, parts)| {
        let modified = part(parts, "persistent").and_then(|file| file.modified_at_ms);
        (
            *slot != IN_PROGRESS_SLOT,
            std::cmp::Reverse(modified),
            std::cmp::Reverse(*slot),
        )
    });
    let checkpoint_slots = order
        .iter()
        .filter(|(slot, _)| *slot != IN_PROGRESS_SLOT)
        .count() as u32;

    let mut unreadable = 0u32;
    for (slot, parts) in order.into_iter().take(MAX_TRIES) {
        let Some(file) = part(parts, "persistent") else {
            continue;
        };
        let Some(bytes) = read(file, MAX_PERSISTENT_BYTES, budget) else {
            unreadable += 1;
            continue;
        };
        let Some(mut save) = read_slot(&bytes, parts, budget) else {
            unreadable += 1;
            continue;
        };
        // The stored CRC-32 has been checked, so it stands for the bytes.
        let fingerprint = (
            bytes.len(),
            crate::bytes::u32_le(&bytes, ENVELOPE_CRC_OFFSET).unwrap_or(0),
        );
        save.location = location(folder.raw_path);
        save.slot = slot;
        save.checkpoint_slots = checkpoint_slots.min(MAX_SLOT);
        save.file_modified_at_ms = file.modified_at_ms;
        save.integrity.slots_unreadable = unreadable;
        return Some((fingerprint, save));
    }
    None
}

/// How far a copy of a save read, compared field by field: its `_global`,
/// then more sector files, more checkpoint slots and fewer unreadable
/// slots. Copies of one `_persistent` read the same records.
fn completeness(save: &Save) -> (bool, usize, u32, std::cmp::Reverse<u32>) {
    (
        save.integrity.global_read,
        save.sectors.len(),
        save.checkpoint_slots,
        std::cmp::Reverse(save.integrity.slots_unreadable),
    )
}

/// One slot from its `_persistent` bytes and its other files. `None` unless
/// the envelope, the CRC, the record list and the player record check out.
fn read_slot(bytes: &[u8], parts: &[Part], budget: &mut u64) -> Option<Save> {
    let envelope = northlight::classic(bytes)?;
    if envelope.version != VERSION || !envelope.crc_valid {
        return None;
    }
    let records = persistent::records(bytes, envelope.body)?;
    let player = persistent::player(records.player?)?;

    let mut unread = Vec::new();
    let missions_completed = records.missions.and_then(persistent::missions_completed);
    if missions_completed.is_none() {
        unread.push(Record::Missions);
    }
    let inventory = records.inventory.and_then(persistent::inventory);
    if inventory.is_none() {
        unread.push(Record::Inventory);
    }
    let outfits = records
        .outfit
        .and_then(persistent::outfits)
        .and_then(|record| read_outfits(&record));
    if outfits.is_none() {
        unread.push(Record::Outfits);
    }

    let global = part(parts, "global").and_then(|file| read(file, MAX_GLOBAL_BYTES, budget));
    let current_sector = global.as_deref().and_then(global_sector);
    let mut sectors: Vec<String> = parts
        .iter()
        .filter(|part| !matches!(part.kind.as_str(), "persistent" | "global" | "meta"))
        .filter(|part| {
            read_prefix(part.file, SECTOR_PREFIX, budget)
                .is_some_and(|bytes| is_sector_file(&bytes, &part.kind))
        })
        .map(|part| part.kind.clone())
        .collect();
    sectors.sort();
    sectors.truncate(MAX_SECTORS);

    Some(Save {
        location: Location::Other,
        slot: 0,
        checkpoint_slots: 0,
        file_modified_at_ms: None,
        source: player.source.min(MAX_SOURCE),
        ability_points: AbilityPoints {
            unspent: player.ability_points_unspent.min(MAX_ABILITY_POINTS),
            spent: player.ability_points_spent.min(MAX_ABILITY_POINTS),
            total: player.ability_points_total.min(MAX_ABILITY_POINTS),
        },
        missions_completed: missions_completed.map(|count| count.min(MAX_MISSIONS_COMPLETED)),
        collectibles_found: player.collectibles.min(MAX_COLLECTIBLES),
        control_points: control_points(&player.control_point_sectors),
        abilities: inventory
            .as_ref()
            .map(|inventory| abilities(&inventory.active)),
        weapon_forms: inventory
            .as_ref()
            .map(|inventory| weapon_forms(&inventory.items)),
        outfits,
        integrity: Integrity {
            records_unread: unread,
            global_read: current_sector.is_some(),
            slots_unreadable: 0,
        },
        current_sector,
        sectors,
    })
}

/// A sector name as the document writes it: lowercase ASCII letters,
/// digits and `_`, at most `MAX_KIND_LEN` bytes.
fn sector_name(bytes: &[u8]) -> Option<String> {
    let valid = !bytes.is_empty()
        && bytes.len() <= MAX_KIND_LEN
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
    valid.then(|| String::from_utf8_lossy(bytes).to_ascii_lowercase())
}

/// The first bytes of a sector file: the envelope and the file's kind as
/// its name. The CRC needs the whole file, so it is not checked.
fn is_sector_file(prefix: &[u8], kind: &str) -> bool {
    let Some(envelope) = northlight::classic(prefix) else {
        return false;
    };
    let mut reader = Reader::at(prefix, envelope.body);
    envelope.version == VERSION
        && persistent::string(&mut reader).is_some_and(|name| name == kind.as_bytes())
}

/// `_global`: three strings (spawn world, sector, Control Point), three more
/// (the save point), `u32 n` × `{ u64, string }` (streaming states) and
/// `u32 m` × `u64` (missions). The spawn sector, when the whole file reads
/// to its end with a valid CRC.
fn global_sector(bytes: &[u8]) -> Option<String> {
    let envelope = northlight::classic(bytes)?;
    if envelope.version != VERSION || !envelope.crc_valid {
        return None;
    }
    let mut reader = Reader::at(bytes, envelope.body);
    if persistent::string(&mut reader)? != b"global" {
        return None;
    }
    persistent::string(&mut reader)?;
    let sector = persistent::string(&mut reader)?;
    for _ in 0..GLOBAL_STRINGS_AFTER_SECTOR {
        persistent::string(&mut reader)?;
    }
    let states = reader.u32()?;
    for _ in 0..states {
        reader.u64()?;
        persistent::string(&mut reader)?;
    }
    let missions = usize::try_from(reader.u32()?).ok()?;
    reader.skip(missions.checked_mul(GID_LEN)?)?;
    if reader.remaining() != 0 {
        return None;
    }
    sector_name(sector)
}

fn control_points(sectors: &[String]) -> ControlPoints {
    let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
    for sector in sectors {
        if sector_name(sector.as_bytes()).is_some() {
            *counts.entry(sector).or_default() += 1;
        }
    }
    let mut by_sector: Vec<SectorCount> = counts
        .into_iter()
        .map(|(sector, count)| SectorCount {
            sector: sector.to_owned(),
            count: count.min(MAX_CONTROL_POINTS),
        })
        .collect();
    by_sector.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.sector.cmp(&b.sector)));
    by_sector.truncate(MAX_CONTROL_POINT_SECTORS);
    ControlPoints {
        unlocked: (sectors.len() as u32).min(MAX_CONTROL_POINTS),
        by_sector,
    }
}

fn abilities(active: &[u64]) -> Vec<Ability> {
    let mut found: Vec<Ability> = active
        .iter()
        .filter_map(|gid| tables::ability(*gid))
        .collect();
    found.sort();
    found.dedup();
    found
}

/// One entry per form, at the highest tier held.
fn weapon_forms(items: &[u64]) -> Vec<WeaponForm> {
    let mut forms: Vec<WeaponForm> = Vec::new();
    for (form, tier) in items.iter().filter_map(|gid| tables::weapon_form(*gid)) {
        match forms.iter_mut().find(|known| known.form == form) {
            Some(known) => known.tier = known.tier.max(tier),
            None => forms.push(WeaponForm { form, tier }),
        }
    }
    forms.sort_by_key(|weapon| weapon.form);
    forms
}

/// Unlocked outfits (status not 0) and the one worn. `None` when the record
/// holds an outfit id the table does not know.
fn read_outfits(record: &persistent::OutfitRecord) -> Option<Outfits> {
    let mut unlocked = Vec::new();
    for (id, status) in &record.outfits {
        let outfit = tables::outfit(*id)?;
        if *status != OUTFIT_LOCKED && !unlocked.contains(&outfit) {
            unlocked.push(outfit);
        }
    }
    Some(Outfits {
        unlocked_count: unlocked.len() as u32,
        unlocked,
        worn: tables::outfit(record.current),
    })
}
