//! Grand Theft Auto V story mode, Legacy (Steam 271590) and Enhanced (Steam 3240220). Both
//! write the same `SGTA5nnnn` saves (slots 0-14 manual, 15 the autosave, each with an
//! optional `.bak` of its previous version) into `Documents/Rockstar Games/GTA V` or
//! `GTAV Enhanced/Profiles/<profile id>/`; Enhanced reads Legacy saves unchanged.
//! `PGTA5nnnn` files are Snapmatic photos; `cfg.dat`, `pc_settings.bin` and the XML files
//! are settings. GTA Online progress lives on Rockstar's servers, not in these files.
//!
//! A save is a plain header (title, title hash) and an AES-256-ECB body with a game-wide
//! key that holds one PSO document: the engine's structures (stats, player, garages, clock)
//! and the story scripts' saved globals (missions, Strangers and Freaks, collectibles, 100%
//! checklist, heists, businesses, activities), all named by the embedded schema.
//!
//! Profile folders are named by a Rockstar account id, so the document carries only the
//! file name and a profile index (0 = the profile with the newest save), never the path.
//!
//! Sources, facts only (no code copied), and their licenses: see `container.rs`, `pso.rs`,
//! `stats.rs`, `script.rs`, `engine.rs`, `loadout.rs`, `vehicles.rs` and `tables.rs`. In
//! short: rkzofficial/gta5-save-converter (no license), nikankad/GtaVEditor (Apache-2.0; also
//! the vehicle, paint and clothing name tables), alexguirre/rage-parser-dumps (MIT),
//! Dxian998/RDR-Save-Crypto (MIT, the shared PC key), hzhreal/HTOS (GPL-3.0, only the fact
//! that GTA V and RDR2 PC share the key and header size).

mod catalog;
mod clothing_names;
mod container;
mod engine;
mod loadout;
mod pso;
mod script;
mod stats;
mod tables;
mod title;
mod vehicle_names;
mod vehicles;

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::Game;
use crate::source::SaveFile;

use catalog::Catalog;
pub use container::Integrity;
use engine::{Player, VehicleUsage, World};
use loadout::{OwnedWeapon, Tattoos, WardrobeSlot, WornItem};
use script::{
    Activities, Checklist, Collectibles, Heists, Lesson, Property, Shops, Story,
    StrangersAndFreaks, StripClub,
};
use stats::{
    CHARACTER_PREFIXES, CollectibleStats, CombatStats, CrimeStats, GeneralStats, LeisureStats,
    MoneyStats, ProgressStats, RangeScore, RawStat, SkillStats, Stats, VehicleStats, WeaponStat,
};
use tables::RADIO_STATIONS;
use vehicles::Vehicle;

pub const GAME: Game = Game {
    slug: "grand-theft-auto-5",
    contract_version: 1,
    steam_app_ids: &["271590", "3240220"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const SAVE_PREFIX: &str = "SGTA5";
const PHOTO_PREFIX: &str = "PGTA5";
const AUTOSAVE_SLOT: u32 = 15;
/// Saves are about 0.5 MB; anything this big is not one.
const MAX_SAVE_BYTES: u64 = 16 * 1024 * 1024;
/// Stray copies of profile folders happen; more than this is not a real install.
const MAX_PROFILES: usize = 8;
const CHARACTER_IDS: [&str; 3] = ["michael", "franklin", "trevor"];

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub slots: Vec<Slot>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 8)))]
    pub profiles: Vec<Profile>,
    /// Names for the vehicle, paint, clothing and weapon ids the slots use.
    pub catalog: Catalog,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Edition {
    Legacy,
    Enhanced,
    Unknown,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// 0 is the profile folder with the newest save.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub index: u32,
    /// Which game's folder holds it (`GTA V` or `GTAV Enhanced`).
    pub edition: Edition,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub slots: u32,
    /// Snapmatic photo files (`PGTA5nnnn`) in the folder; the game keeps at most 96.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub photos: u32,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    Manual,
    Autosave,
    Unknown,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Character {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(michael|franklin|trevor)$"))
    )]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub money: Option<MoneyStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skills: Option<SkillStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub general: Option<GeneralStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat: Option<CombatStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crime: Option<CrimeStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicles: Option<VehicleStats>,
    /// Weapons with any non-zero stat.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub weapons: Vec<WeaponStat>,
    /// Shooting range challenges with a high score.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub shooting_range: Vec<RangeScore>,
    /// Flight School lessons (Franklin's are the story ones).
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub flight_school: Vec<Lesson>,
    /// Health when last played, percent of the maximum.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub health_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub armour: Option<i64>,
    /// Weapons carried, with ammo, attachments and tint.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub loadout: Vec<OwnedWeapon>,
    /// Weapon picked in each weapon wheel slot (ids).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 8), inner(regex(pattern = r"^[a-z0-9_]{2,32}$")))
    )]
    pub weapon_wheel: Vec<String>,
    /// Weapons Ammu-Nation sells to this character (ids; `unlock_<n>` for unknown numbers).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 96), inner(regex(pattern = r"^[a-z0-9_]{2,32}$")))
    )]
    pub gun_shop_unlocks: Vec<String>,
    /// Clothes and props worn now.
    #[cfg_attr(feature = "schemas", schemars(length(max = 21)))]
    pub outfit: Vec<WornItem>,
    /// Hairstyle and beard the character keeps (item numbers in the `hair` and `beard`
    /// slots of `catalog.clothing`; the worn hair can differ under a hat or mask).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub hair_item: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub beard_item: Option<i64>,
    /// Every clothing item, hairstyle and prop owned, by slot.
    #[cfg_attr(feature = "schemas", schemars(length(max = 13)))]
    pub wardrobe: Vec<WardrobeSlot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tattoos: Option<Tattoos>,
    /// Personal car and bike, and the last cars garaged and modded.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub personal_vehicles: Vec<Vehicle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strip_club: Option<StripClub>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// File name only (`SGTA50000`); the folder is named by an account id.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^SGTA5[0-9]{4}(\.bak)?$"))
    )]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub profile: u32,
    /// The file's slot number (SGTA5<nnnn>).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub slot: u32,
    pub kind: SlotKind,
    /// Read from the `.bak` copy because the slot's main file is missing.
    pub backup: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
    pub header_version: u32,
    /// The load-menu title, in the game's language.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub title_mission: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub title_completion_percent: Option<f64>,
    /// The save time from the title: PC local time, no zone.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^20[0-9]{2}-[01][0-9]-[0-3][0-9]T[0-2][0-9]:[0-5][0-9]:[0-5][0-9]$"
        ))
    )]
    pub saved_at_local: Option<String>,
    pub integrity: Integrity,
    /// Set when everything below the save's header (title, time, integrity) is the same as
    /// in an earlier slot of this document: that slot's index in `slots`. The fields are
    /// then left out here; copies of one save in many slots are common.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 127)))]
    pub same_as: Option<u32>,
    /// fSaveVersion of the script data (1.7 in every corpus save).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub save_version: Option<f64>,
    /// Size of the script globals in bytes: it grows with game updates, so it tells builds
    /// apart (Legacy 1.0-era saves are smaller than current Legacy and Enhanced ones).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16777216)))]
    pub script_data_bytes: Option<u32>,
    /// TOTAL_PROGRESS_MADE, the pause menu's completion percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub completion_percent: Option<f64>,
    /// PLAYING_TIME: all three characters together.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
    pub playtime_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<Player>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<World>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<ProgressStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story: Option<Story>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strangers_and_freaks: Option<StrangersAndFreaks>,
    /// The 100% checklist as the game tracks it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checklist: Option<Checklist>,
    /// Which collectibles are found, from the script bitsets and packed stats.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collectibles: Option<Collectibles>,
    /// The game's own collectible counters (stats).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collectible_counts: Option<CollectibleStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heists: Option<Heists>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub properties: Vec<Property>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activities: Option<Activities>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leisure: Option<LeisureStats>,
    /// In-game names of `progress.favoriteStation` and `progress.leastFavoriteStation`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 48)))]
    pub favorite_station_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 48)))]
    pub least_favorite_station_name: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    /// Story flow flags that are set (unlocks, choices, events seen), by script name.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 256), inner(regex(pattern = r"^[a-z0-9_]{2,48}$")))
    )]
    pub flow_flags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shops: Option<Shops>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    /// Michael, Franklin and Trevor, in that order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub characters: Vec<Character>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    /// Cars in the safehouse garages, with their look and mods.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub garage_vehicles: Vec<Vehicle>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    /// Vehicles bought for properties (hangar, helipad, marina, garage spaces).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub property_vehicles: Vec<Vehicle>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub vehicle_records: Vec<VehicleUsage>,
    /// SpVehiclesDriven entries (vehicle models driven, the list behind the stat).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65535)))]
    pub vehicle_models_listed: Option<u32>,
    /// Content packs present when saved (title updates and DLC).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65535)))]
    pub installed_packages: Option<u32>,
    /// Stat records in the save (about 3,200).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub stat_records: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    /// Non-zero stats without a known name, by hash, in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8192)))]
    pub other_stats: Vec<RawStat>,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let folders = pick_folders(files);
    let mut slots = Vec::new();
    let mut profiles = Vec::new();
    for (index, folder) in folders.iter().enumerate() {
        let index = index as u32;
        let read: Vec<Slot> = folder
            .slots
            .iter()
            .filter_map(|(number, file, backup)| read_slot(*number, file, *backup, index))
            .collect();
        profiles.push(Profile {
            index,
            edition: folder.edition,
            slots: read.len() as u32,
            photos: folder.photos,
        });
        slots.extend(read);
    }
    if slots.is_empty() {
        return None;
    }
    let catalog = catalog::build(&slots);
    let mut document = serde_json::to_value(Document {
        slots,
        profiles,
        catalog,
    })
    .ok()?;
    if let Some(slots) = document
        .get_mut("slots")
        .and_then(|slots| slots.as_array_mut())
    {
        share_bodies(slots);
    }
    Some(document)
}

/// `SGTA5nnnn` or `SGTA5nnnn.bak`: the slot number and whether it is the backup copy.
fn slot_number(file_name: &str) -> Option<(u32, bool)> {
    let (stem, backup) = match file_name.strip_suffix(".bak") {
        Some(stem) => (stem, true),
        None => (file_name, false),
    };
    let digits = stem.strip_prefix(SAVE_PREFIX)?;
    if digits.len() != 4 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((digits.parse().ok()?, backup))
}

struct Folder<'f> {
    edition: Edition,
    photos: u32,
    newest: Option<i64>,
    slots: Vec<(u32, &'f SaveFile, bool)>,
}

fn edition(file: &SaveFile) -> Edition {
    let path = format!("{}/{}", file.raw_path, file.relative_path);
    if path.contains("GTAV Enhanced") {
        Edition::Enhanced
    } else if path.contains("GTA V") {
        Edition::Legacy
    } else {
        Edition::Unknown
    }
}

/// Every profile folder with a save, newest first. In each, a slot uses its main file, or its
/// `.bak` when the main file is missing.
fn pick_folders(files: &[SaveFile]) -> Vec<Folder<'_>> {
    type Slots<'f> = BTreeMap<u32, (Option<&'f SaveFile>, Option<&'f SaveFile>)>;
    let mut folders: BTreeMap<(&str, &str, u32), (Slots<'_>, u32)> = BTreeMap::new();
    // Profile folders are named by an account id the snapshot may hide, so two profiles can
    // arrive with the same path. The n-th file with a given path goes to the n-th copy.
    let mut seen: HashMap<(&str, &str), u32> = HashMap::new();
    for file in files {
        let copy = seen
            .entry((file.raw_path.as_str(), file.relative_path.as_str()))
            .or_insert(0);
        let key = (file.raw_path.as_str(), file.parent_dir(), *copy);
        *copy += 1;
        if key.2 as usize >= MAX_PROFILES {
            continue;
        }
        if file.file_name().starts_with(PHOTO_PREFIX) {
            folders.entry(key).or_default().1 += 1;
            continue;
        }
        if file.size > MAX_SAVE_BYTES {
            continue;
        }
        let Some((number, backup)) = slot_number(file.file_name()) else {
            continue;
        };
        let entry = folders.entry(key).or_default().0.entry(number).or_default();
        if backup {
            entry.1 = Some(file);
        } else {
            entry.0 = Some(file);
        }
    }
    let mut out: Vec<Folder<'_>> = folders
        .into_values()
        .filter(|(slots, _)| !slots.is_empty())
        .map(|(slots, photos)| {
            let slots: Vec<(u32, &SaveFile, bool)> = slots
                .into_iter()
                .filter_map(|(number, (main, bak))| match (main, bak) {
                    (Some(main), _) => Some((number, main, false)),
                    (None, Some(bak)) => Some((number, bak, true)),
                    (None, None) => None,
                })
                .collect();
            Folder {
                edition: slots
                    .first()
                    .map_or(Edition::Unknown, |(_, file, _)| edition(file)),
                photos,
                newest: slots
                    .iter()
                    .filter_map(|(_, file, _)| file.modified_at_ms)
                    .max(),
                slots,
            }
        })
        .collect();
    out.sort_by_key(|folder| std::cmp::Reverse(folder.newest));
    out.truncate(MAX_PROFILES);
    out
}

fn read_slot(number: u32, file: &SaveFile, backup: bool, profile: u32) -> Option<Slot> {
    let bytes = file.read().ok()?;
    let header = container::header(&bytes)?;
    let parsed_title = header.title.as_deref().map(title::parse);
    let mut slot = Slot {
        file: file.file_name().to_owned(),
        profile,
        slot: number,
        kind: match number {
            AUTOSAVE_SLOT => SlotKind::Autosave,
            0..AUTOSAVE_SLOT => SlotKind::Manual,
            _ => SlotKind::Unknown,
        },
        backup,
        header_version: header.version,
        title: header
            .title
            .clone()
            .filter(|title| title.chars().count() <= 128),
        title_mission: parsed_title
            .as_ref()
            .and_then(|title| title.mission.clone()),
        title_completion_percent: parsed_title.as_ref().and_then(|title| title.percent),
        saved_at_local: parsed_title.and_then(|title| title.saved_at_local),
        integrity: Integrity {
            title_hash_valid: header.title_hash_valid,
            ..Integrity::default()
        },
        same_as: None,
        save_version: None,
        script_data_bytes: None,
        completion_percent: None,
        playtime_seconds: None,
        player: None,
        world: None,
        progress: None,
        story: None,
        strangers_and_freaks: None,
        checklist: None,
        collectibles: None,
        collectible_counts: None,
        heists: None,
        properties: Vec::new(),
        activities: None,
        leisure: None,
        characters: Vec::new(),
        garage_vehicles: Vec::new(),
        property_vehicles: Vec::new(),
        favorite_station_name: None,
        least_favorite_station_name: None,
        flow_flags: Vec::new(),
        shops: None,
        vehicle_records: Vec::new(),
        vehicle_models_listed: None,
        installed_packages: None,
        stat_records: None,
        other_stats: Vec::new(),
    };
    if header.version != container::HEADER_VERSION {
        return Some(slot);
    }
    let Some(body) = container::body(&bytes, header.title_hash_valid) else {
        return Some(slot);
    };
    slot.integrity = body.integrity.clone();
    let blocks = body.blocks;
    let (Some(psin), Some(pmap), Some(psch)) = (blocks.psin, blocks.pmap, blocks.psch) else {
        return Some(slot);
    };
    let Some(document) = pso::Pso::parse(&body.plain, psin, pmap, psch) else {
        return Some(slot);
    };
    read_document(&mut slot, &document);
    Some(slot)
}

/// Slot keys that describe the file rather than the save's contents.
const SLOT_HEADER: [&str; 11] = [
    "file",
    "profile",
    "slot",
    "kind",
    "backup",
    "headerVersion",
    "title",
    "titleMission",
    "titleCompletionPercent",
    "savedAtLocal",
    "integrity",
];

/// Leaves out the contents of slots that repeat an earlier slot's, pointing at it instead
/// (`sameAs`), so many copies of one save don't multiply the document's size.
fn share_bodies(slots: &mut [serde_json::Value]) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (index, slot) in slots.iter_mut().enumerate() {
        let Some(fields) = slot.as_object_mut() else {
            continue;
        };
        let body: serde_json::Map<String, serde_json::Value> = fields
            .iter()
            .filter(|(key, _)| !SLOT_HEADER.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        if body.is_empty() {
            continue;
        }
        let Ok(key) = serde_json::to_string(&body) else {
            continue;
        };
        match seen.get(&key) {
            Some(&first) => {
                fields.retain(|key, _| SLOT_HEADER.contains(&key.as_str()));
                fields.insert("sameAs".to_owned(), serde_json::Value::from(first));
            }
            None => {
                seen.insert(key, index);
            }
        }
    }
}

/// What one character carries, wears and keeps, from the script data.
fn character_items(globals: &pso::Node<'_, '_>, index: usize, id: &str) -> Character {
    let (health_percent, armour) = loadout::health_and_armour(globals, index);
    let (hair_item, beard_item) = loadout::stored_hair_and_beard(globals, index);
    Character {
        id: id.to_owned(),
        health_percent: health_percent.map(|value| value.clamp(0.0, 100.0)),
        armour: armour.map(|value| value.clamp(0, 100)),
        loadout: loadout::weapons(globals, index),
        weapon_wheel: loadout::weapon_wheel(globals, index),
        outfit: loadout::outfit(globals, index),
        hair_item,
        beard_item,
        wardrobe: loadout::wardrobe(globals, index),
        tattoos: loadout::tattoos(globals, index),
        personal_vehicles: vehicles::personal(globals, index, id),
        strip_club: script::strip_club(globals, id),
        ..Character::default()
    }
}

fn read_document(slot: &mut Slot, document: &pso::Pso<'_>) {
    let stats = Stats::read(document);
    let globals = script::find(document);
    let progress = ProgressStats::read(&stats, "");

    slot.completion_percent = progress
        .as_ref()
        .and_then(|progress| progress.completion_percent)
        .map(|value| (value * 100.0).round() / 100.0);
    slot.playtime_seconds = progress
        .as_ref()
        .and_then(|progress| progress.playtime_seconds);
    slot.progress = progress;
    slot.world = engine::world(document);
    slot.player = engine::player(
        document,
        globals
            .as_ref()
            .and_then(|globals| script::current_character(globals)),
    );
    slot.collectible_counts = CollectibleStats::read(&stats, "");
    slot.leisure = LeisureStats::read(&stats, "");
    let station = |hash: Option<u32>| {
        let hash = hash?;
        RADIO_STATIONS
            .iter()
            .find(|(id, _)| crate::formats::rage::joaat_lower(id) == hash)
            .map(|(_, name)| (*name).to_owned())
    };
    if let Some(progress) = &slot.progress {
        slot.favorite_station_name = station(progress.favorite_station);
        slot.least_favorite_station_name = station(progress.least_favorite_station);
    }
    slot.garage_vehicles = vehicles::garages(document);
    slot.vehicle_records = engine::vehicle_records(document);
    slot.vehicle_models_listed = engine::vehicles_driven(document);
    slot.installed_packages = engine::installed_packages(document);
    slot.stat_records = (stats.len() > 0).then(|| stats.len() as u32);
    slot.other_stats = stats.others(&stats::known_ids());

    if let Some(globals) = &globals {
        slot.save_version = script::save_version(globals);
        slot.script_data_bytes = u32::try_from(globals.size()).ok();
        slot.story = script::story(globals, &stats);
        slot.strangers_and_freaks = script::strangers(globals);
        slot.checklist = script::checklist(globals);
        slot.collectibles = Some(script::collectibles(globals, &stats));
        slot.heists = script::heists(globals);
        slot.properties = script::properties(globals, &stats);
        slot.activities = Some(script::activities(globals));
        slot.flow_flags = script::flow_flags(globals);
        slot.shops = script::shops(globals);
        slot.property_vehicles = vehicles::property(globals);
    }
    slot.characters = CHARACTER_PREFIXES
        .iter()
        .zip(CHARACTER_IDS)
        .enumerate()
        .map(|(index, (prefix, id))| Character {
            id: id.to_owned(),
            money: MoneyStats::read(&stats, prefix),
            skills: SkillStats::read(&stats, prefix),
            general: GeneralStats::read(&stats, prefix),
            combat: CombatStats::read(&stats, prefix),
            crime: CrimeStats::read(&stats, prefix),
            vehicles: VehicleStats::read(&stats, prefix),
            weapons: stats::weapons(&stats, prefix),
            shooting_range: stats::shooting_range(&stats, prefix),
            flight_school: globals
                .as_ref()
                .map(|globals| script::flight_school(globals, index))
                .unwrap_or_default(),
            gun_shop_unlocks: loadout::gun_shop_unlocks(&stats, prefix),
            ..globals
                .as_ref()
                .map(|globals| character_items(globals, index, id))
                .unwrap_or_default()
        })
        .filter(|character| {
            character.money.is_some()
                || character.skills.is_some()
                || character.general.is_some()
                || !character.flight_school.is_empty()
        })
        .collect();
}
