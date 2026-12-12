//! Schedule I (Steam 3164500).
//!
//! The game (Unity, Mono) keeps up to five slots in
//! `%UserProfile%/AppData/LocalLow/TVGS/Schedule I/Saves/<SteamID>/SaveGame_N/`.
//! Each slot is a folder of plain, pretty-printed JSON files written by the
//! game's `ISaveable` classes: no compression, encryption or checksum. Every
//! file carries `DataType`, `DataVersion` and the `GameVersion` that wrote it,
//! and the game rewrites every file on each save. Some records hold more
//! JSON as strings (`NPCs.json` `BaseData`, item slots in `ItemSet.Items`).
//!
//! Layouts: 0.4 and later write one `NPCs.json` and one file per property
//! (`Properties/RV.json`, `Businesses/Car Wash.json`); earlier versions wrote
//! one folder per NPC (`NPCs/<Name>/NPC.json`, `Relationship.json`, ...) and
//! per business (`Businesses/<Name>/Business.json`, `Objects/<id>/Data.json`).
//! Both are read. `Players/Player_0` is the host; co-op players get
//! `Players/Player_<SteamID>`, so players are emitted as a list without the
//! folder name, and `PlayerCode` (a SteamID) is never read.
//!
//! The format knowledge comes from these public sources (facts only, no code
//! copied):
//! - The save data classes, enums and constants of the game
//!   (`ScheduleOne.Persistence.Datas.*`, `LevelManager`, `ATMInterface`,
//!   `CashInstance`, `ProductManager`, `Dealer`, `Customer`,
//!   `NPCRelationData`, `EffectMixCalculator`, `TrashManager`,
//!   `SaveManager`) in
//!   github.com/Skippeh/ScheduleOne_UnityProject (stripped scripts, no
//!   license) and github.com/RicardoPoleo/scheduleone (decompiled 0.3, no
//!   license): field names, enum orders, the rank XP formula and the limits.
//! - github.com/Epic-Oreo/schedule1_editor (no license) and
//!   github.com/Rainnny7/schedule-one-editor (MIT): file names, rank tiers.
//! - schedule1wiki.org and guides: business prices and laundering capacity,
//!   packaging sizes (baggie 1, jar 5, brick 20).
//! - Base products (`items.rs`): names and drug types from
//!   schedule1wiki.org/drugs (no effects on meth and cocaine); the one
//!   effect of each starting strain from player guides and the Steam
//!   community forum (facts only). The base shroom's effects are not
//!   documented and stay unknown.
//!
//! Not read: positions, appearance, message texts, employee names
//! (game-generated), station settings (targets, thresholds, routes),
//! delivery contents, and the contents of trash bins and trash bags.
//! Files that mods add (`Modded/`, `Backpack.json`, `*.bak`, ...) are counted
//! in `format.moddedFiles` and otherwise ignored.

mod doc;
mod items;
mod json;
mod sections;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::{Game, SaveFile};
use doc::{
    Clothing, Document, Format, Integrity, Player, Property, PropertySummary, Slot, Totals, World,
};
use items::{Names, Stock};
use json::{Stash, array_of, bool_of, cents, get, int_of, nested, str_of, text, walk_stash};
use sections::{NpcParts, PropertyParts};

pub const GAME: Game = Game {
    slug: "schedule-1",
    contract_version: 1,
    steam_app_ids: &["3164500"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// The biggest real files (`Products.json`, `NPCs.json`, `Graffiti.json`)
/// are under 1 MiB; anything past this is not a save.
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SLOTS: usize = 64;
const MAX_ROOTS: usize = 16;
const MAX_PLAYERS: usize = 16;
const MAX_PROPERTIES: usize = 64;
/// `SaveManager.SAVE_SLOT_COUNT`: the game never opens `SaveGame_6` and up.
const SLOT_COUNT: u32 = 5;

/// Top-level files the game writes into a slot folder.
const TOP_FILES: [&str; 19] = [
    "Game.json",
    "Metadata.json",
    "Money.json",
    "Rank.json",
    "Time.json",
    "Variables.json",
    "Quests.json",
    "NPCs.json",
    "Products.json",
    "Law.json",
    "Cartel.json",
    "Deliveries.json",
    "GenericSaveables.json",
    "Graffiti.json",
    "OwnedVehicles.json",
    "Sewer.json",
    "Shops.json",
    "Trash.json",
    "WorldStorageEntities.json",
];
const PLAYER_FILES: [&str; 5] = [
    "Player.json",
    "Inventory.json",
    "Clothing.json",
    "Appearance.json",
    "Variables.json",
];

/// A file and its path inside the slot folder.
type Named<'a> = (String, &'a SaveFile);
/// A file, its path inside the slot folder and how well it fits a copy.
type Scored<'a> = (String, &'a SaveFile, (u8, i64));

fn parse(files: &[SaveFile]) -> Option<Value> {
    // Files of one slot folder, keyed by save root template and slot number.
    let mut buckets: BTreeMap<(String, String, u32), Vec<Named<'_>>> = BTreeMap::new();
    for file in files {
        let Some((prefix, slot, inner)) = split_slot_path(&file.relative_path) else {
            continue;
        };
        if !(1..=SLOT_COUNT).contains(&slot) {
            continue;
        }
        buckets
            .entry((file.raw_path.clone(), prefix, slot))
            .or_default()
            .push((inner, file));
    }
    let mut slots = Vec::new();
    for ((_, _, slot), candidates) in buckets {
        let roots = split_roots(candidates);
        let copies = u32::try_from(roots.len()).unwrap_or(1);
        for (copy_index, root) in roots.into_iter().enumerate() {
            if slots.len() >= MAX_SLOTS {
                break;
            }
            let copy_index = u32::try_from(copy_index).unwrap_or(0);
            if let Some(built) = build_slot(slot, copies, copy_index, root) {
                slots.push(built);
            }
        }
    }
    if slots.is_empty() {
        return None;
    }
    slots.sort_by_key(|slot| (slot.slot, slot.copy_index));
    let mut document = serde_json::to_value(Document { slots }).ok()?;
    saturate_integers(&mut document);
    Some(document)
}

/// Every integer here is a count, cents or a seed, and sums of edited values
/// can pass [`crate::MAX_SAFE_INTEGER`]: the API refuses the whole document
/// then, so they saturate there instead.
fn saturate_integers(value: &mut Value) {
    const LIMIT: i64 = crate::MAX_SAFE_INTEGER as i64;
    match value {
        Value::Number(number) => {
            let integer = number
                .as_i64()
                .or_else(|| number.as_u64().map(|_| i64::MAX));
            if let Some(integer) =
                integer.filter(|integer| integer.unsigned_abs() > crate::MAX_SAFE_INTEGER)
            {
                *number = integer.clamp(-LIMIT, LIMIT).into();
            }
        }
        Value::Array(items) => items.iter_mut().for_each(saturate_integers),
        Value::Object(fields) => fields.values_mut().for_each(saturate_integers),
        _ => {}
    }
}

/// `SaveGame_3/Players/Player_0/Inventory.json` to `("", 3,
/// "Players/Player_0/Inventory.json")`.
fn split_slot_path(relative: &str) -> Option<(String, u32, String)> {
    let mut prefix: Vec<&str> = Vec::new();
    let mut parts = relative.split('/');
    for part in parts.by_ref() {
        if let Some(number) = part.strip_prefix("SaveGame_")
            && !number.is_empty()
            && number.len() <= 4
            && number.bytes().all(|byte| byte.is_ascii_digit())
        {
            let slot = number.parse().ok()?;
            let inner: Vec<&str> = parts.collect();
            if inner.is_empty() || inner.iter().any(|part| part.is_empty()) {
                return None;
            }
            return Some((prefix.join("/"), slot, inner.join("/")));
        }
        prefix.push(part);
    }
    None
}

/// The files of one copy of a slot folder.
struct Root<'a> {
    files: Vec<(String, &'a SaveFile)>,
    duplicates: u32,
}

/// Reads `"GameVersion": "..."` from the head of a file; the game writes it
/// third in every record.
fn sniff_version(file: &SaveFile) -> Option<String> {
    let head = file.read_prefix(1024).ok()?;
    let key = b"\"GameVersion\"";
    let start = head.windows(key.len()).position(|window| window == key)? + key.len();
    let rest = head.get(start..)?;
    let open = rest.iter().position(|&byte| byte == b'"')?;
    if rest
        .get(..open)?
        .iter()
        .any(|&byte| byte != b':' && !byte.is_ascii_whitespace())
    {
        return None;
    }
    let value = rest.get(open + 1..)?;
    let close = value.iter().position(|&byte| byte == b'"')?;
    Some(text(&String::from_utf8_lossy(value.get(..close)?)))
}

/// A snapshot can hold one slot folder several times, one per save root
/// (several Steam accounts), and the file list does not say which file came
/// from which root. One copy per `Metadata.json`; every other file goes to
/// the copy whose `GameVersion` it shares, then whose metadata was written
/// closest in time (the game writes a slot's files together).
fn split_roots(candidates: Vec<(String, &SaveFile)>) -> Vec<Root<'_>> {
    let mut metas: Vec<&SaveFile> = candidates
        .iter()
        .filter(|(inner, _)| inner == "Metadata.json")
        .map(|(_, file)| *file)
        .take(MAX_ROOTS)
        .collect();
    metas.sort_by_key(|file| std::cmp::Reverse(file.modified_at_ms));
    let anchors: Vec<(Option<String>, Option<i64>)> = metas
        .iter()
        .map(|file| (sniff_version(file), file.modified_at_ms))
        .collect();
    let root_count = anchors.len().max(1);
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for (inner, _) in &candidates {
        *counts.entry(inner.as_str()).or_insert(0) += 1;
    }
    let needs_scoring = root_count > 1 || counts.values().any(|&count| count > 1);
    // Best root and score for every candidate; lower scores fit better.
    let mut assigned: Vec<Vec<Scored<'_>>> = (0..root_count).map(|_| Vec::new()).collect();
    for (inner, file) in candidates {
        let (root, score) = if needs_scoring {
            let version = sniff_version(file);
            let mut best = (0, (u8::MAX, i64::MAX));
            for (index, (anchor_version, anchor_time)) in anchors.iter().enumerate() {
                let matches = version.is_some() && version == *anchor_version;
                let distance = match (file.modified_at_ms, anchor_time) {
                    (Some(at), Some(anchor)) => at.saturating_sub(*anchor).saturating_abs(),
                    _ => i64::MAX,
                };
                let score = (u8::from(!matches), distance);
                if score < best.1 {
                    best = (index, score);
                }
            }
            if anchors.is_empty() {
                // No metadata: prefer the newest copy.
                let age = file
                    .modified_at_ms
                    .map_or(i64::MAX, |at| i64::MAX.saturating_sub(at));
                best = (0, (0, age));
            }
            best
        } else {
            (0, (0, 0))
        };
        if let Some(list) = assigned.get_mut(root) {
            list.push((inner, file, score));
        }
    }
    assigned
        .into_iter()
        .map(|list| {
            let total = list.len();
            let mut kept: Vec<Scored<'_>> = Vec::new();
            for (inner, file, score) in list {
                match kept.iter_mut().find(|(seen, _, _)| *seen == inner) {
                    Some(entry) if score < entry.2 => *entry = (inner, file, score),
                    Some(_) => {}
                    None => kept.push((inner, file, score)),
                }
            }
            let duplicates = u32::try_from(total - kept.len()).unwrap_or(0);
            Root {
                files: kept
                    .into_iter()
                    .map(|(inner, file, _)| (inner, file))
                    .collect(),
                duplicates,
            }
        })
        .filter(|root| !root.files.is_empty())
        .collect()
}

/// Loads JSON files of one slot and remembers which versions wrote them.
struct Reader<'a> {
    files: Vec<(String, &'a SaveFile)>,
    versions: Vec<String>,
    read: u32,
    unreadable: u32,
}

impl<'a> Reader<'a> {
    fn find(&self, inner: &str) -> Option<&'a SaveFile> {
        self.files
            .iter()
            .find(|(name, _)| name == inner)
            .map(|(_, file)| *file)
    }

    fn load(&mut self, file: &SaveFile) -> Option<Value> {
        let value = read_json(file);
        match &value {
            Some(value) => {
                self.read += 1;
                if let Some(version) = str_of(value, "GameVersion") {
                    self.versions.push(text(version));
                }
            }
            None => self.unreadable += 1,
        }
        value
    }

    fn load_named(&mut self, inner: &str) -> Option<Value> {
        let file = self.find(inner)?;
        self.load(file)
    }
}

fn read_json(file: &SaveFile) -> Option<Value> {
    if file.size > MAX_FILE_BYTES {
        return None;
    }
    let bytes = file.read_prefix(MAX_FILE_BYTES + 1).ok()?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    serde_json::from_slice::<Value>(body)
        .ok()
        .filter(Value::is_object)
}

/// Where a file sits in the slot folder.
enum Place {
    Top,
    Player {
        folder: String,
    },
    Property {
        business: bool,
    },
    LegacyProperty {
        business: bool,
        folder: String,
        rest: String,
    },
    LegacyNpc {
        folder: String,
        name: String,
    },
    LegacyStorage,
    LegacyTrash {
        generator: bool,
    },
    Modded,
    Unknown,
}

/// Files that mods add next to the game's own (`.bak` copies included).
fn is_mod_file(name: &str) -> bool {
    name.ends_with(".bak")
        || name.starts_with("BaseBuilder.")
        || name.starts_with("Chassis.")
        || matches!(
            name,
            "Backpack.json" | "DeliveryAppPlusPlus.json" | "SpecialCustomers.json"
        )
}

fn place(inner: &str) -> Place {
    let parts: Vec<&str> = inner.split('/').collect();
    match parts.as_slice() {
        [name] if TOP_FILES.contains(name) => Place::Top,
        ["Modded", ..] => Place::Modded,
        [.., name] if *name == "__folder_managed_by_vortex" => Place::Modded,
        ["Players", folder, name] if PLAYER_FILES.contains(name) => Place::Player {
            folder: (*folder).to_owned(),
        },
        [kind @ ("Properties" | "Businesses"), name] if name.ends_with(".json") => {
            Place::Property {
                business: *kind == "Businesses",
            }
        }
        [kind @ ("Properties" | "Businesses"), folder, rest @ ..] if !rest.is_empty() => {
            Place::LegacyProperty {
                business: *kind == "Businesses",
                folder: (*folder).to_owned(),
                rest: rest.join("/"),
            }
        }
        ["NPCs", folder, name] if name.ends_with(".json") => Place::LegacyNpc {
            folder: (*folder).to_owned(),
            name: (*name).to_owned(),
        },
        ["WorldStorageEntities", name] if name.ends_with(".json") => Place::LegacyStorage,
        ["Trash", "Trash.json"] => Place::LegacyTrash { generator: false },
        ["Trash", _, name] if name.starts_with("Generator_") && name.ends_with(".json") => {
            Place::LegacyTrash { generator: true }
        }
        [.., name] if is_mod_file(name) => Place::Modded,
        _ => Place::Unknown,
    }
}

fn count_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn build_slot(slot: u32, copies: u32, copy_index: u32, root: Root<'_>) -> Option<Slot> {
    let duplicates = root.duplicates;
    let mut reader = Reader {
        files: root.files,
        versions: Vec::new(),
        read: 0,
        unreadable: 0,
    };

    // Sort the files by where they sit.
    let mut player_folders: Vec<String> = Vec::new();
    let mut current_properties: Vec<(bool, &SaveFile)> = Vec::new();
    let mut legacy_properties: BTreeMap<(bool, String), Vec<(String, &SaveFile)>> = BTreeMap::new();
    let mut legacy_npcs: Vec<(String, Vec<(String, &SaveFile)>)> = Vec::new();
    let mut legacy_storage: Vec<&SaveFile> = Vec::new();
    let mut legacy_trash: Vec<(bool, &SaveFile)> = Vec::new();
    let (mut modded_files, mut unknown_files) = (0_u32, 0_u32);
    for (inner, file) in &reader.files {
        match place(inner) {
            Place::Top => {}
            Place::Player { folder } => {
                if !player_folders.contains(&folder) {
                    player_folders.push(folder);
                }
            }
            Place::Property { business } => current_properties.push((business, file)),
            Place::LegacyProperty {
                business,
                folder,
                rest,
            } => legacy_properties
                .entry((business, folder))
                .or_default()
                .push((rest, file)),
            Place::LegacyNpc { folder, name } => {
                match legacy_npcs.iter_mut().find(|(seen, _)| *seen == folder) {
                    Some((_, list)) => list.push((name, file)),
                    None => legacy_npcs.push((folder, vec![(name, file)])),
                }
            }
            Place::LegacyStorage => legacy_storage.push(file),
            Place::LegacyTrash { generator } => legacy_trash.push((generator, file)),
            Place::Modded => modded_files += 1,
            Place::Unknown => unknown_files += 1,
        }
    }
    // The host first, the others in file order.
    if let Some(host) = player_folders
        .iter()
        .position(|folder| folder == "Player_0")
    {
        let folder = player_folders.remove(host);
        player_folders.insert(0, folder);
    }

    let meta_file = reader.find("Metadata.json");
    let metadata = reader
        .load_named("Metadata.json")
        .map(|value| sections::metadata(&value));
    let game = reader
        .load_named("Game.json")
        .map(|value| sections::game(&value));
    let time = reader
        .load_named("Time.json")
        .map(|value| sections::time(&value));
    let money = reader
        .load_named("Money.json")
        .map(|value| sections::money(&value));
    let rank = reader
        .load_named("Rank.json")
        .and_then(|value| sections::rank(&value));
    let law = reader
        .load_named("Law.json")
        .and_then(|value| sections::law(&value));
    let cartel = reader
        .load_named("Cartel.json")
        .map(|value| sections::cartel(&value));
    let sewer = reader
        .load_named("Sewer.json")
        .map(|value| sections::sewer(&value));
    let (products, sales) = match reader.load_named("Products.json") {
        Some(value) => (Some(sections::products(&value)), sections::sales(&value)),
        None => (None, None),
    };
    let names: Names = items::product_names(
        products
            .as_ref()
            .map_or(&[][..], |products| products.created.as_slice()),
    );
    let mut stock = Stock::default();
    let quests = reader
        .load_named("Quests.json")
        .map(|value| sections::quests(&value));
    let deliveries = reader
        .load_named("Deliveries.json")
        .map(|value| sections::deliveries(&value));
    let (stats, other_variables) = match reader.load_named("Variables.json") {
        Some(value) => {
            let (stats, other) = sections::global_stats(&sections::variables(&value));
            (Some(stats), other)
        }
        None => (None, Vec::new()),
    };

    // NPCs: one file since 0.4, one folder each before.
    let mut dealer_stash = Stash::default();
    let mut has_current = false;
    let mut has_legacy = !legacy_npcs.is_empty() || !legacy_properties.is_empty();
    let npcs = match reader.load_named("NPCs.json") {
        Some(value) => {
            has_current = true;
            let parts: Vec<NpcParts> = array_of(&value, "NPCs")
                .iter()
                .take(1024)
                .filter_map(|entry| {
                    let base = get(entry, "BaseData").and_then(nested)?;
                    let extras = array_of(entry, "AdditionalDatas")
                        .iter()
                        .take(32)
                        .filter_map(|extra| {
                            let name = str_of(extra, "Name")?;
                            let contents = get(extra, "Contents").and_then(nested)?;
                            Some((name.to_owned(), contents))
                        })
                        .collect();
                    Some(NpcParts { base, extras })
                })
                .collect();
            Some(sections::npcs(
                &parts,
                &mut dealer_stash,
                &names,
                &mut stock,
            ))
        }
        None if !legacy_npcs.is_empty() => {
            let mut parts = Vec::new();
            for (_, list) in legacy_npcs.iter().take(1024) {
                let mut base = None;
                let mut extras = Vec::new();
                for (name, file) in list.iter().take(32) {
                    let Some(value) = reader.load(file) else {
                        continue;
                    };
                    match name.strip_suffix(".json") {
                        Some("NPC") => base = Some(value),
                        Some(stem) => extras.push((stem.to_owned(), value)),
                        None => {}
                    }
                }
                if let Some(base) = base {
                    parts.push(NpcParts { base, extras });
                }
            }
            Some(sections::npcs(
                &parts,
                &mut dealer_stash,
                &names,
                &mut stock,
            ))
        }
        None => None,
    };

    // Properties and businesses.
    let mut properties: Vec<Property> = Vec::new();
    let mut property_stash = Stash::default();
    for (business, file) in current_properties.iter().take(MAX_PROPERTIES) {
        has_current = true;
        let Some(base) = reader.load(file) else {
            continue;
        };
        let parts = PropertyParts {
            business: *business,
            base,
            objects: Vec::new(),
        };
        if let Some((property, stash)) = sections::property(&parts, &names) {
            if properties.iter().any(|seen| seen.code == property.code) {
                continue;
            }
            property_stash.merge(&stash);
            for container in &property.containers {
                stock.add_all(&container.items);
            }
            properties.push(property);
        }
    }
    for ((business, _), list) in legacy_properties.iter() {
        if properties.len() >= MAX_PROPERTIES {
            break;
        }
        let mut base = None;
        let mut objects = Vec::new();
        for (rest, file) in list.iter().take(100_000) {
            let is_base = matches!(rest.as_str(), "Business.json" | "Property.json");
            let is_object = rest.starts_with("Objects/") && rest.ends_with("/Data.json");
            if !is_base && !is_object {
                continue;
            }
            let Some(value) = reader.load(file) else {
                continue;
            };
            if is_base {
                base = Some(value);
            } else {
                objects.push(value);
            }
        }
        let Some(base) = base else {
            continue;
        };
        let parts = PropertyParts {
            business: *business,
            base,
            objects,
        };
        if let Some((property, stash)) = sections::property(&parts, &names) {
            // A 0.4 file for the same property wins over a stale folder.
            if properties.iter().any(|seen| seen.code == property.code) {
                continue;
            }
            property_stash.merge(&stash);
            for container in &property.containers {
                stock.add_all(&container.items);
            }
            properties.push(property);
        }
    }
    let property_summary = PropertySummary {
        owned_properties: count_u32(
            properties
                .iter()
                .filter(|property| property.owned && property.kind == "property")
                .count(),
        ),
        owned_businesses: count_u32(
            properties
                .iter()
                .filter(|property| property.owned && property.kind == "business")
                .count(),
        ),
        employees: count_u32(
            properties
                .iter()
                .map(|property| property.employees.len())
                .sum(),
        ),
        objects: properties.iter().fold(0_u32, |sum, property| {
            sum.saturating_add(property.object_count)
        }),
        laundering_cents: properties
            .iter()
            .flat_map(|property| &property.laundering)
            .fold(0_i64, |sum, operation| {
                sum.saturating_add(operation.amount_cents.max(0))
            }),
        growing_by_seed: growing_by_seed(&properties),
    };

    let mut vehicle_stash = Stash::default();
    let vehicles = reader
        .load_named("OwnedVehicles.json")
        .map(|value| sections::vehicles(&value, &mut vehicle_stash, &names, &mut stock));

    // World state.
    let mut world_stash = Stash::default();
    let mut world = World {
        graffiti_surfaces: None,
        graffiti_finished: None,
        cartel_graffiti: None,
        trash_items: None,
        trash_generators: None,
        world_objects: None,
        world_objects_broken: None,
        storage_entities: None,
        storage: Vec::new(),
    };
    if let Some(value) = reader.load_named("Graffiti.json") {
        let surfaces = array_of(&value, "SpraySurfaces");
        world.graffiti_surfaces = Some(count_u32(surfaces.len()));
        world.graffiti_finished = Some(count_u32(
            surfaces
                .iter()
                .filter(|surface| bool_of(surface, "HasDrawingBeenFinalized") == Some(true))
                .count(),
        ));
        world.cartel_graffiti = Some(count_u32(
            surfaces
                .iter()
                .filter(|surface| bool_of(surface, "ContainsCartelGraffiti") == Some(true))
                .count(),
        ));
    }
    if let Some(value) = reader.load_named("Trash.json") {
        world.trash_items = Some(count_u32(array_of(&value, "Items").len()));
        world.trash_generators = Some(count_u32(array_of(&value, "Generators").len()));
    } else if !legacy_trash.is_empty() {
        // Before 0.4: `Trash/Trash.json` and one file per generator.
        let mut generators = 0;
        for (generator, file) in legacy_trash.iter().take(10_000) {
            let Some(value) = reader.load(file) else {
                continue;
            };
            if *generator {
                generators += 1;
            } else {
                world.trash_items = Some(count_u32(array_of(&value, "Items").len()));
            }
        }
        world.trash_generators = Some(generators);
    }
    if let Some(value) = reader.load_named("GenericSaveables.json") {
        let saveables = array_of(&value, "Saveables");
        world.world_objects = Some(count_u32(saveables.len()));
        world.world_objects_broken = Some(count_u32(
            saveables
                .iter()
                .filter(|saveable| {
                    array_of(saveable, "boolValues").iter().any(|entry| {
                        str_of(entry, "key") == Some("broken")
                            && bool_of(entry, "value") == Some(true)
                    })
                })
                .count(),
        ));
    }
    if let Some(value) = reader.load_named("WorldStorageEntities.json") {
        let entities = array_of(&value, "Entities");
        world.storage_entities = Some(count_u32(entities.len()));
        for (index, entity) in entities.iter().enumerate().take(100_000) {
            walk_stash(entity, &mut world_stash);
            if let Some(entity) = nested(entity) {
                push_stash(&mut world.storage, index, &entity, &names, &mut stock);
            }
        }
    } else if !legacy_storage.is_empty() {
        let mut entities = 0;
        for (index, file) in legacy_storage.iter().enumerate().take(100_000) {
            if let Some(value) = reader.load(file) {
                entities += 1;
                walk_stash(&value, &mut world_stash);
                push_stash(&mut world.storage, index, &value, &names, &mut stock);
            }
        }
        world.storage_entities = Some(entities);
    }
    let shops = reader
        .load_named("Shops.json")
        .map(|value| items::shops(&value))
        .unwrap_or_default();

    // Players.
    let mut players = Vec::new();
    let mut player_stash = Stash::default();
    let mut cash_on_hand = 0_i64;
    for folder in player_folders.iter().take(MAX_PLAYERS) {
        let path = |name: &str| format!("Players/{folder}/{name}");
        let player = reader.load_named(&path("Player.json"));
        let inventory = reader.load_named(&path("Inventory.json"));
        let clothing = reader.load_named(&path("Clothing.json"));
        let variables = reader.load_named(&path("Variables.json"));
        if reader.find(&path("Appearance.json")).is_some() {
            // Cosmetic only; parsed so a broken file still counts.
            reader.load_named(&path("Appearance.json"));
        }
        if player.is_none() && inventory.is_none() && variables.is_none() {
            continue;
        }
        let (inventory_items, cash) = match &inventory {
            Some(inventory) => {
                walk_stash(inventory, &mut player_stash);
                items::slot_items(inventory, &names)
            }
            None => (Vec::new(), None),
        };
        let inventory_items: Vec<doc::Item> = inventory_items.into_iter().take(64).collect();
        stock.add_all(&inventory_items);
        let cash_cents = cash.map(cents);
        cash_on_hand = cash_on_hand.saturating_add(cash_cents.unwrap_or(0));
        let clothing = clothing
            .map(|value| {
                array_of(&value, "Items")
                    .iter()
                    .take(64)
                    .filter_map(json::parse_item)
                    .map(|item| Clothing {
                        id: item.id,
                        color: item.color,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (stats, other_variables) = match variables {
            Some(value) => {
                let (stats, other) = sections::player_stats(&sections::variables(&value));
                (Some(stats), other)
            }
            None => (None, Vec::new()),
        };
        players.push(Player {
            host: folder == "Player_0",
            intro_completed: player
                .as_ref()
                .and_then(|value| bool_of(value, "IntroCompleted")),
            cash_cents,
            inventory: inventory_items,
            clothing,
            stats,
            other_variables,
        });
    }

    if reader.read == 0 {
        return None;
    }
    has_legacy |= !legacy_storage.is_empty() || !legacy_trash.is_empty();
    let layout = match (has_current, has_legacy) {
        (true, true) => "mixed",
        (false, true) => "legacy",
        _ => "current",
    };
    let last_save_version = metadata
        .as_ref()
        .map(|metadata| metadata.last_save_version.clone())
        .filter(|version| !version.is_empty());
    let stale_files = last_save_version.as_ref().map_or(0, |last| {
        count_u32(
            reader
                .versions
                .iter()
                .filter(|version| *version != last)
                .count(),
        )
    });
    let game_versions: Vec<String> = reader
        .versions
        .iter()
        .cloned()
        .collect::<BTreeSet<String>>()
        .into_iter()
        .take(32)
        .collect();

    let totals = Totals {
        cash_on_hand_cents: cash_on_hand,
        stored_cash_cents: cents(property_stash.cash + vehicle_stash.cash + world_stash.cash),
        dealer_cash_cents: npcs.as_ref().map_or(0, |npcs| {
            npcs.list
                .iter()
                .filter_map(|npc| npc.dealer.as_ref())
                .filter(|dealer| dealer.recruited)
                .fold(0_i64, |sum, dealer| {
                    sum.saturating_add(dealer.cash_cents.max(0))
                })
        }),
        product_units: [
            &player_stash,
            &property_stash,
            &vehicle_stash,
            &world_stash,
            &dealer_stash,
        ]
        .iter()
        .fold(0_i64, |sum, stash| sum.saturating_add(stash.product_units)),
    };
    let integrity = Integrity {
        files_consistent: last_save_version.is_some() && stale_files == 0,
        xp_consistent: rank.as_ref().map(|rank| {
            let tier_ok = if rank.rank_index < 10 {
                (1..=5).contains(&rank.tier)
            } else {
                rank.tier >= 1
            };
            tier_ok
                && rank.xp >= 0
                && rank.xp < rank.xp_for_next_tier
                && rank.total_xp == rank.expected_total_xp
        }),
        weekly_deposit_within_limit: money
            .as_ref()
            .and_then(|money| money.weekly_deposit_sum_cents)
            .map(|sum| (0..=1_000_000).contains(&sum)),
        networth_covers_online_balance: money
            .as_ref()
            .map(|money| money.networth_cents >= money.online_balance_cents),
    };
    let format = Format {
        layout,
        files_read: reader.read,
        stale_files,
        duplicate_files: duplicates,
        modded_files,
        unknown_files,
        unreadable_files: reader.unreadable,
        game_versions,
    };
    let anchor = meta_file.or_else(|| reader.files.first().map(|(_, file)| *file))?;
    Some(Slot {
        slot,
        copies,
        copy_index,
        file: anchor.relative_path.chars().take(512).collect(),
        file_modified_at_ms: anchor.modified_at_ms,
        format,
        game,
        metadata,
        time,
        money,
        rank,
        law,
        cartel,
        sewer,
        products,
        sales,
        quests,
        npcs,
        properties,
        property_summary,
        vehicles,
        deliveries,
        world,
        stats,
        other_variables,
        players,
        shops,
        stock: stock.entries(&names),
        totals,
        integrity,
    })
}

/// Pots and beds growing, by seed or spawn id, most first.
fn growing_by_seed(properties: &[Property]) -> Vec<doc::IdCount> {
    let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
    for seed in properties
        .iter()
        .flat_map(|property| &property.plants)
        .filter_map(|plant| plant.seed.as_deref())
    {
        if counts.len() < 256 || counts.contains_key(seed) {
            *counts.entry(seed).or_insert(0) += 1;
        }
    }
    let mut list: Vec<doc::IdCount> = counts
        .into_iter()
        .map(|(id, count)| doc::IdCount {
            id: id.to_owned(),
            count,
        })
        .collect();
    list.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.id.cmp(&b.id)));
    list
}

/// Adds a world stash that holds something (`WorldStorageEntityData`).
fn push_stash(
    list: &mut Vec<doc::WorldStash>,
    index: usize,
    entity: &Value,
    names: &Names,
    stock: &mut Stock,
) {
    if list.len() >= 1024 {
        return;
    }
    let Some(contents) = get(entity, "Contents").and_then(nested) else {
        return;
    };
    let (items, cash) = items::slot_items(&contents, names);
    if items.is_empty() && cash.is_none() {
        return;
    }
    stock.add_all(&items);
    list.push(doc::WorldStash {
        index: u32::try_from(index).unwrap_or(u32::MAX),
        last_change_day: get(entity, "LastContentChangeTime")
            .and_then(|at| int_of(at, "elapsedDays"))
            .filter(|day| *day >= 0),
        cash_cents: cash.map(cents),
        items,
    });
}
