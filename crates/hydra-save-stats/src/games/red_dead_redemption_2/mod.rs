//! Red Dead Redemption 2 (PC story mode). Saves are `SRDR3nnnn` files: slots 0-14 are manual
//! saves, 15 the autosave, each with an optional `.bak` copy of its previous version. `PRDR3*`
//! files are photo-mode pictures and `ProfileSettings`, `Player` and `cfg.dat` are settings.
//!
//! The body is AES-256-ECB with a fixed PC key and decrypts to an `RSAV` directory of ten PSO
//! frames: the engine's own state (`CODE`) and nine script chunks (`S000`-`S008`). This module
//! reads the engine frame through its embedded schema: stats, missions, challenges,
//! compendium, collectables, inventory, map and version. The script chunks hold the script
//! globals (camp upgrades, dreamcatchers, legendary animal state...) as structures whose names
//! are hashes no public table resolves, so they are only checksummed, not read.
//!
//! Sources, all used for facts only (no code copied):
//! - golubaca compendium.json, MIT: compendium order and display names of animals, fish and
//!   plants, and the animal and fish type ids used by per-species stats.
//! - Evasion3356/Rampagio, MIT: item catalog (`ItemCatalog.inc`, `catalog_sp_items.json`) and
//!   horse models (`HorseModels.inc`), for item, weapon, component and coat names.
//! - Dxian998/RDR-Save-Crypto, MIT: PC AES key, header size, RSAV layout.
//! - JuliPodie/rdr2-savegame-reader, MIT: header checksum, CHKS seed and region.
//! - alexguirre/rage-parser-dumps, MIT: parser structure/member names and types (b1491.50).
//! - DanCarrillo11/UniversalSaveEditor docs/RDR2_FIELDS.md, GPL-3.0: PMAP origin, pointer and
//!   offset-extension bits, CURRENCY_CASH/SLOTID_CURRENCY cash record, GANG_SAVINGS_CASH.
//! - Halen84/RDR3-Decompiled-Scripts (b1491.50, no license, names and constants only): stat,
//!   journal, collectable and challenge ids; the completion formula's chapter mission totals.
//! - femga/rdr3_discoveries (no license, names only): stat, challenge and compendium ids.
//! - creativewild parsed game data `collectibles_ymt.xml` (no license, names and order only):
//!   collectable ids and their order.
//! - Lucasifium/universal-save-editor `src/fmt/rdr.rs`, GPL-3.0: cross-check of the key, the
//!   CHKS seed, the frame order and the cash and honor ranges.

mod container;
mod names;
mod sections;
mod stats;
mod title;

use std::collections::BTreeMap;

use serde::Serialize;

use crate::Game;
use crate::source::SaveFile;

pub use container::Integrity;
use sections::{
    Challenges, Collectibles, Compendium, GameClock, Inventory, Map, MissionRecords, Player,
    Version,
};
use stats::{
    ActivityStats, AttributeStats, BountyStats, CombatStats, CrimeStats, ExplorationStats,
    HonorStats, HuntingStats, MiscStats, MissionStats, MoneyStats, Stats, TimeStats, TravelStats,
    WeaponStats,
};

pub const GAME: Game = Game {
    slug: "red-dead-redemption-2",
    contract_version: 1,
    steam_app_ids: &["1174180"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const SAVE_PREFIX: &str = "SRDR3";
const AUTOSAVE_SLOT: u32 = 15;
/// Saves are 0.6-1 MB; anything this big is not one.
const MAX_SAVE_BYTES: u64 = 16 * 1024 * 1024;
/// Missions per internal chapter in the completion formula (chapters 1-6, finale, epilogue
/// parts 1 and 2), from the weights in the build 1491.50 completion script.
const CHAPTER_MISSIONS: [u32; 9] = [6, 22, 19, 12, 6, 18, 1, 8, 15];

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 16)))]
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    Manual,
    Autosave,
    Unknown,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Chapter {
    #[serde(rename = "chapter_1")]
    Chapter1,
    #[serde(rename = "chapter_2")]
    Chapter2,
    #[serde(rename = "chapter_3")]
    Chapter3,
    #[serde(rename = "chapter_4")]
    Chapter4,
    #[serde(rename = "chapter_5")]
    Chapter5,
    #[serde(rename = "chapter_6")]
    Chapter6,
    #[serde(rename = "epilogue_1")]
    Epilogue1,
    #[serde(rename = "epilogue_2")]
    Epilogue2,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Missions {
    /// The story missions' share of the completion percent (0 to 50): each internal chapter
    /// is worth 50/9 points split evenly over its missions.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    pub story_completion_points: Option<f64>,
    #[serde(flatten)]
    pub stats: Option<MissionStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub records: Option<MissionRecords>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Money {
    /// CURRENCY_CASH in SLOTID_CURRENCY: cash carried, in cents.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub cash_cents: Option<i64>,
    #[serde(flatten)]
    pub stats: Option<MoneyStats>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bounty {
    /// CBountySaveStructure.CurrentBounty, in cents.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub active_cents: Option<i64>,
    #[serde(flatten)]
    pub stats: Option<BountyStats>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Cheats {
    /// CSimpleVariablesSaveStructure.moneyCheated.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub money_cheated: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub times_cheated: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// The file's slot number (SRDR3<nnnn>).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub slot: u32,
    pub kind: SlotKind,
    /// Read from the `.bak` copy because the slot's main file is missing.
    pub backup: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 255)))]
    pub header_version: u32,
    /// Header save time, Unix seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1572912000, max = 4294967295u32))
    )]
    pub saved_at: Option<i64>,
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
    pub integrity: Integrity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rsav_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<Version>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<Player>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter: Option<Chapter>,
    /// TOTAL_PROGRESS_MADE, the pause menu's completion percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub completion_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub playtime_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_clock: Option<GameClock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<TimeStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub money: Option<Money>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub honor: Option<HonorStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attributes: Option<AttributeStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missions: Option<Missions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub challenges: Option<Challenges>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compendium: Option<Compendium>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collectibles: Option<Collectibles>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<Map>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exploration: Option<ExplorationStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inventory: Option<Inventory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounty: Option<Bounty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat: Option<CombatStats>,
    /// Kills, headshots, shots and executions per weapon group.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapons: Option<WeaponStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hunting: Option<HuntingStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crime: Option<CrimeStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub travel: Option<TravelStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activities: Option<ActivityStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cheats: Option<Cheats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub misc: Option<MiscStats>,
    /// Per-species hunting, fishing and gathering records from the stat table.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub species: Option<sections::Species>,
    /// Stat records in the save (about 3,000), most of them not named here.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub stat_records: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub journal_entries: Option<u32>,
    /// SUnlockInfo records (catalog unlocks).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub unlocks: Option<u32>,
    /// CExtraContentSaveStructure.InstalledPackages (content packs present when saved).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub installed_packages: Option<u32>,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let slots = pick_slots(files)
        .into_iter()
        .filter_map(|(number, file, backup)| read_slot(number, file, backup))
        .collect::<Vec<_>>();
    if slots.is_empty() {
        return None;
    }
    serde_json::to_value(Document { slots }).ok()
}

/// `SRDR3nnnn` or `SRDR3nnnn.bak`: the slot number and whether it is the backup copy.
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

/// Stray copies of the profile folder are common, so only the folder with the newest save
/// counts. In it each slot uses its main file, or its `.bak` when the main file is missing.
fn pick_slots(files: &[SaveFile]) -> Vec<(u32, &SaveFile, bool)> {
    type Slots<'f> = BTreeMap<u32, (Option<&'f SaveFile>, Option<&'f SaveFile>)>;
    let mut folders: BTreeMap<(&str, &str), Slots<'_>> = BTreeMap::new();
    for file in files {
        if file.size > MAX_SAVE_BYTES {
            continue;
        }
        let Some((number, backup)) = slot_number(file.file_name()) else {
            continue;
        };
        let entry = folders
            .entry((file.raw_path.as_str(), file.parent_dir()))
            .or_default()
            .entry(number)
            .or_default();
        if backup {
            entry.1 = Some(file);
        } else {
            entry.0 = Some(file);
        }
    }
    let newest = |slots: &Slots<'_>| {
        slots
            .values()
            .filter_map(|(main, bak)| main.or(*bak))
            .filter_map(|file| {
                let header = file.read_prefix(container::HEADER_LEN as u64).ok()?;
                container::header(&header)?
                    .timestamp
                    .or(file.modified_at_ms.map(|ms| ms / 1000))
            })
            .max()
    };
    folders
        .into_iter()
        .map(|((_, dir), slots)| (newest(&slots), dir.matches('/').count(), slots))
        .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
        .map(|(_, _, slots)| {
            slots
                .into_iter()
                .filter_map(|(number, (main, bak))| match (main, bak) {
                    (Some(main), _) => Some((number, main, false)),
                    (None, Some(bak)) => Some((number, bak, true)),
                    (None, None) => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn read_slot(number: u32, file: &SaveFile, backup: bool) -> Option<Slot> {
    let bytes = file.read().ok()?;
    let header = container::header(&bytes)?;
    let (title_mission, title_completion_percent) = header
        .title
        .as_deref()
        .map(title::split)
        .unwrap_or_default();
    let mut slot = Slot {
        file: file.relative_path.clone(),
        slot: number,
        kind: match number {
            AUTOSAVE_SLOT => SlotKind::Autosave,
            0..AUTOSAVE_SLOT => SlotKind::Manual,
            _ => SlotKind::Unknown,
        },
        backup,
        header_version: header.version,
        saved_at: header.timestamp,
        title: header.title.clone(),
        title_mission,
        title_completion_percent,
        integrity: Integrity {
            header_checksum_valid: header.checksum_valid,
            ..Integrity::default()
        },
        rsav_version: None,
        version: None,
        player: None,
        chapter: None,
        completion_percent: None,
        playtime_seconds: None,
        game_clock: None,
        time: None,
        money: None,
        honor: None,
        attributes: None,
        missions: None,
        challenges: None,
        compendium: None,
        collectibles: None,
        map: None,
        exploration: None,
        inventory: None,
        bounty: None,
        combat: None,
        weapons: None,
        hunting: None,
        crime: None,
        travel: None,
        activities: None,
        cheats: None,
        misc: None,
        species: None,
        stat_records: None,
        journal_entries: None,
        unlocks: None,
        installed_packages: None,
    };
    if header.version != container::HEADER_VERSION {
        return Some(slot);
    }
    let Some(body) = container::body(bytes, header.checksum_valid) else {
        return Some(slot);
    };
    slot.integrity = body.integrity.clone();
    slot.rsav_version = body.rsav_version;
    let frames = body.frames();
    let Some(code) = frames.first() else {
        return Some(slot);
    };
    read_code_frame(&mut slot, code, &body.plain);
    Some(slot)
}

fn read_code_frame(slot: &mut Slot, code: &crate::formats::rage::Frame<'_>, plain: &[u8]) {
    let stats = Stats::read(code).unwrap_or_default();
    let mission_stats = MissionStats::read(&stats);
    let misc = MiscStats::read(&stats);
    let journal = sections::journal(code);
    let time = TimeStats::read(&stats);
    let inventory = sections::inventory(code, plain);
    let vars = sections::simple_variables(code);

    slot.version = sections::version(code);
    slot.player = sections::player(code);
    slot.chapter = chapter(
        mission_stats.as_ref(),
        journal.as_ref().map_or(0, |journal| journal.camp_chapters),
    );
    slot.completion_percent = misc
        .as_ref()
        .and_then(|misc| misc.total_progress_percent)
        .map(|value| (value * 100.0).round() / 100.0);
    slot.playtime_seconds = time.as_ref().and_then(|time| time.playtime_seconds);
    slot.time = time;
    slot.money = Some(Money {
        cash_cents: inventory.as_ref().and_then(|read| read.cash_cents),
        stats: MoneyStats::read(&stats),
    })
    .filter(|money| money.cash_cents.is_some() || money.stats.is_some());
    slot.honor = HonorStats::read(&stats);
    slot.attributes = AttributeStats::read(&stats);
    slot.missions = Some(Missions {
        story_completion_points: mission_stats.as_ref().map(story_points),
        stats: mission_stats,
        records: sections::missions(code),
    })
    .filter(|missions| missions.stats.is_some() || missions.records.is_some());
    slot.challenges = sections::challenges(code);
    slot.compendium = sections::compendium(code);
    slot.collectibles = sections::collectibles(code);
    let map = sections::map(code);
    slot.map = (map.locations.is_some() || map.fog_revealed_percent.is_some()).then_some(map);
    slot.exploration = ExplorationStats::read(&stats);
    slot.inventory = inventory.map(|read| read.inventory);
    slot.bounty = Some(Bounty {
        active_cents: sections::current_bounty(code),
        stats: BountyStats::read(&stats),
    })
    .filter(|bounty| bounty.active_cents.is_some() || bounty.stats.is_some());
    slot.combat = CombatStats::read(&stats);
    slot.weapons = WeaponStats::read(&stats);
    slot.hunting = HuntingStats::read(&stats);
    slot.crime = CrimeStats::read(&stats);
    slot.travel = TravelStats::read(&stats);
    slot.activities = ActivityStats::read(&stats);
    slot.cheats = Some(Cheats {
        money_cheated: vars.as_ref().and_then(|vars| vars.money_cheated),
        times_cheated: misc.as_ref().and_then(|misc| misc.times_cheated),
    })
    .filter(|cheats| cheats.money_cheated.is_some() || cheats.times_cheated.is_some());
    slot.game_clock = vars.and_then(|vars| vars.clock);
    slot.misc = misc;
    slot.species = sections::species(&stats);
    slot.stat_records = (stats.len() > 0).then(|| stats.len() as u32);
    slot.journal_entries = journal.map(|journal| journal.entries);
    slot.unlocks = sections::unlocks(code);
    slot.installed_packages = sections::installed_packages(code);
}

fn chapter_counts(missions: &MissionStats) -> [Option<i64>; 9] {
    [
        missions.chapter1,
        missions.chapter2,
        missions.chapter3,
        missions.chapter4,
        missions.chapter5,
        missions.chapter6,
        missions.finale,
        missions.epilogue1,
        missions.epilogue2,
    ]
}

fn story_points(missions: &MissionStats) -> f64 {
    let points: f64 = chapter_counts(missions)
        .iter()
        .zip(CHAPTER_MISSIONS)
        .map(|(done, total)| {
            let done = done.unwrap_or(0).clamp(0, i64::from(total)) as f64;
            done / f64::from(total) * 50.0 / 9.0
        })
        .sum();
    (points * 100.0).round() / 100.0
}

/// The chapter the save is in: the latest internal chapter with a completed mission, moved
/// on by one when the next chapter's camp-arrival journal entry is already written (chapters
/// start before their first mission ends). Internal chapter 7 is the single finale mission,
/// after which the epilogue has begun.
fn chapter(missions: Option<&MissionStats>, camp_chapters: u16) -> Option<Chapter> {
    let mut chapter = chapter_counts(missions?)
        .iter()
        .enumerate()
        .filter(|(_, count)| count.is_some_and(|count| count > 0))
        .map(|(index, _)| index as u32 + 1)
        .max()
        .unwrap_or(1);
    if camp_chapters & (1 << (chapter + 1)) != 0 {
        chapter += 1;
    }
    Some(match chapter {
        1 => Chapter::Chapter1,
        2 => Chapter::Chapter2,
        3 => Chapter::Chapter3,
        4 => Chapter::Chapter4,
        5 => Chapter::Chapter5,
        6 => Chapter::Chapter6,
        7 | 8 => Chapter::Epilogue1,
        _ => Chapter::Epilogue2,
    })
}
