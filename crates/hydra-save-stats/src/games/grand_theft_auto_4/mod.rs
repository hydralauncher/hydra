//! Grand Theft Auto IV: The Complete Edition (Steam 12210), with The Lost and Damned and The
//! Ballad of Gay Tony.
//!
//! Saves are `SGTA400` to `SGTA415`, one file per slot, in
//! `Documents/Rockstar Games/GTA IV/Profiles/<id>` (Complete Edition), in
//! `AppData/Local/Rockstar Games/GTA IV/savegames/<id>` (Games for Windows Live builds) or in a
//! Social Club emulator folder. The three stories share the slot files; the header title,
//! the ExtraContent block and the last-mission stat say which story a save belongs to.
//!
//! A file is a 0x110-byte header (version, file size, script global count, `SAVE`, the last
//! mission's title as UTF-16), 32 `BLOCK` records, a 32-bit byte-sum checksum and `END\0`.
//! Nothing is compressed or encrypted. The Scripts block holds the mission script globals
//! (see `globals`); past them the game writes saved script threads and leftover memory,
//! which this module never reads.
//!
//! Sources (facts only, no code copied):
//! - GTAMods wiki "Saves (GTA 4)" (CC BY 4.0): header, block order and layouts, checksum rule.
//! - GTAMods wiki "List of statistics (GTA4)" (CC BY 4.0): stat ids for IV, TLAD and TBoGT.
//! - DK22Pac/plugin-sdk `plugin_IV/game_IV/CStats.h` (zlib): `STAT_*` names and ids.
//! - Zolika1351/iv-sdk `ScriptingEnums.h` (GPL-3.0, enum values only): weapon, weapon slot
//!   and weather ids.
//! - monstercameron/LibertyFlux `crates/formats/lf-save` (MIT): block names and order.
//! - gta.wiki "100% Completion in GTA IV" and the episode pages: collectible and jump counts.
//! - GTAIVMissionScripts, decompiled IV, TLAD and TBoGT scripts and text dumps (Unlicense):
//!   script global layouts, model hashes of the car generators, GXT text.
//! - Name tables and their sources are listed in `tables`.
//!
//! Checked on the corpus: the checksum rule holds on every file; the stunt jump flags agree
//! with stats 269 and 270; the safehouse town ids differ from the wiki's list (see `blocks`).

mod blocks;
mod container;
mod globals;
mod stats;
mod tables;
mod text;

use serde::Serialize;

use crate::{Game, SaveFile};
use blocks::{
    Clock, ExtraContent, GameLogic, Garages, Pickups, Player, Radio, Restarts, StuntJumps, World,
};
use container::{Format, Integrity, block};
use globals::Checklists;
use stats::{Episode, StatTable, Stats};

pub const GAME: Game = Game {
    slug: "grand-theft-auto-4",
    contract_version: 1,
    steam_app_ids: &["12210"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Real saves are 1.9 to 2.1 MB.
const MAX_SAVE_BYTES: u64 = 4 * 1024 * 1024;
const FILE_PREFIX: &str = "SGTA4";
/// Slots 0-15: the pause menu's twelve, then the autosaves.
const MAX_SLOT: u8 = 15;
const FIRST_AUTOSAVE: u8 = 12;
const MAX_SLOTS: usize = 48;
/// Script global counts of each story's main script (header word 2).
const TLAD_GLOBALS: u32 = 39_279;
/// ExtraContent active bits: 2 is The Lost and Damned; The Ballad of Gay Tony was never seen,
/// its pack ids are 3 and 4.
const TLAD_BIT: u8 = 2;
const TBOGT_BITS: [u8; 2] = [3, 4];

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 48)))]
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Storage {
    /// `Documents/Rockstar Games/GTA IV/Profiles`: Complete Edition with Social Club.
    RockstarProfiles,
    /// `AppData/Local/Rockstar Games/GTA IV/savegames`: Games for Windows Live builds.
    GfwlSavegames,
    /// A Social Club emulator's save folder, used by mod setups without the launcher.
    SocialClubEmulator,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    Manual,
    Autosave,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LastMission {
    /// The pause menu's save title: the last mission passed, in the game's language. The
    /// episodes prefix it (`TLAD - `).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub title: Option<String>,
    /// The same mission as a language-independent GXT key (stat 494: `M_29`, `E1M_3`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    pub gxt_key: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Collectible {
    /// IV: flying rats.
    Pigeons,
    /// TLAD and TBoGT.
    Seagulls,
}

/// The headline numbers in one shape for every story.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// The stats screen's game progress (stat 0, 133 or 187 by story).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub completion_percent: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub playing_time_seconds: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub missions_passed: i64,
    pub collectible: Collectible,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    pub collectibles_found: i64,
    /// 200 pigeons in IV, 50 seagulls in each episode.
    #[cfg_attr(feature = "schemas", schemars(range(min = 50, max = 200)))]
    pub collectibles_total: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// The save's file name (`SGTA400`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^SGTA4[0-9]{2}$")))]
    pub file: String,
    pub storage: Storage,
    #[cfg_attr(feature = "schemas", schemars(range(max = 15)))]
    pub slot: u8,
    pub kind: SlotKind,
    /// The file's modification time (the save holds no real-world date).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    pub episode: Episode,
    pub format: Format,
    pub integrity: Integrity,
    pub last_mission: LastMission,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock: Option<Clock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<World>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<Player>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra_content: Option<ExtraContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stunt_jumps: Option<StuntJumps>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub garages: Option<Garages>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restarts: Option<Restarts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_logic: Option<GameLogic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pickups: Option<Pickups>,
    /// IV's per-item lists kept in the script globals.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checklists: Option<Checklists>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radio: Option<Radio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<Stats>,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut slots: Vec<Slot> = files
        .iter()
        .filter_map(|file| {
            let slot = slot_number(file.file_name())?;
            if file.size > MAX_SAVE_BYTES {
                return None;
            }
            let bytes = file.read().ok()?;
            if bytes.len() as u64 > MAX_SAVE_BYTES {
                return None;
            }
            read_slot(file, slot, &bytes)
        })
        .collect();
    if slots.is_empty() {
        return None;
    }
    slots.sort_by(|a, b| {
        (a.storage, a.slot, a.file_modified_at_ms).cmp(&(b.storage, b.slot, b.file_modified_at_ms))
    });
    slots.truncate(MAX_SLOTS);
    serde_json::to_value(Document { slots }).ok()
}

/// `SGTA4nn` with `nn` from 00 to 15.
fn slot_number(file_name: &str) -> Option<u8> {
    let digits = file_name.strip_prefix(FILE_PREFIX)?;
    if digits.len() != 2 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let slot: u8 = digits.parse().ok()?;
    (slot <= MAX_SLOT).then_some(slot)
}

fn storage(file: &SaveFile) -> Storage {
    let path = format!("{}/{}", file.raw_path, file.relative_path)
        .replace('\\', "/")
        .to_ascii_lowercase();
    if path.contains("socialclub emu") || path.contains("goldberg") {
        Storage::SocialClubEmulator
    } else if path.contains("/gta iv/savegames") {
        Storage::GfwlSavegames
    } else if path.contains("/gta iv/profiles") {
        Storage::RockstarProfiles
    } else {
        Storage::Other
    }
}

fn read_slot(file: &SaveFile, slot: u8, bytes: &[u8]) -> Option<Slot> {
    let header = container::header(bytes)?;
    let mut parsed = container::walk(bytes, &header);
    let body = |index: usize| parsed.block(index).map(|block| block.body());

    let extra_content = body(block::EXTRA_CONTENT).and_then(blocks::extra_content);
    let table = parsed.block(block::STATS).and_then(StatTable::read);
    let last_mission_key = table.as_ref().and_then(stats::last_mission_key);
    let episode = detect_episode(
        header.title.as_deref(),
        extra_content.as_ref(),
        last_mission_key.as_deref(),
        header.global_variable_count,
    );

    let (clock, mut world) = match body(block::SIMPLE_VARS).and_then(blocks::simple_vars) {
        Some((clock, world)) => (Some(clock), Some(world)),
        None => (None, None),
    };
    if let Some(world) = world.as_mut() {
        world.car_generators_enabled = body(block::CAR_GENERATORS)
            .map(blocks::car_generators_enabled)
            .unwrap_or(0);
        world.ipl_loaded = body(block::IPL_STORE).map(blocks::ipl_loaded).unwrap_or(0);
        world.zones = body(block::ZONES).map_or(0, |b| blocks::first_word(b, 0));
        world.saved_blips = body(block::RADAR).map_or(0, |b| blocks::first_word(b, 0x0C));
        world.mission_objects = body(block::OBJECTS).map_or(0, |b| blocks::first_word(b, 0));
    }
    let stunt_jumps = body(block::STUNT_JUMPS).and_then(blocks::stunt_jumps);
    let radio = parsed
        .block(block::RADIO)
        .and_then(|radio| blocks::radio(radio.size, radio.body()));
    let player = body(block::PLAYER_INFO).and_then(blocks::player);
    let garages = body(block::GARAGES).and_then(|b| blocks::garages(b, episode));
    let restarts = body(block::RESTART).and_then(blocks::restarts);
    let game_logic = body(block::GAME_LOGIC).and_then(blocks::game_logic);
    let pickups = body(block::PICKUPS).and_then(|b| blocks::pickups(b, episode));
    let checklists = match episode {
        Episode::Iv => body(block::SCRIPTS).and_then(globals::checklists),
        _ => None,
    };
    let global_variable_count = body(block::SCRIPTS)
        .and_then(blocks::script_global_count)
        .unwrap_or(header.global_variable_count);

    let (stats, progress) = match table.as_ref() {
        Some(table) => {
            let read = stats::read(table, episode);
            parsed.integrity.non_finite_stats = read.non_finite;
            parsed.integrity.invalid_text_stats = read.invalid_texts;
            if let Some(jumps) = stunt_jumps.as_ref() {
                let travel = &read.stats.general.travel;
                parsed.integrity.stunt_jumps_match_stats = i64::from(jumps.found)
                    == travel.stunt_jumps_found
                    && jumps.completed_ids.len() as i64 == travel.stunt_jumps_completed;
            }
            let progress = progress(&read.stats, episode);
            if let Some(birds) = pickups.as_ref().and_then(|pickups| pickups.birds.as_ref()) {
                parsed.integrity.birds_match_stats = i64::from(birds.remaining)
                    + progress.collectibles_found
                    == i64::from(birds.total);
            }
            (Some(read.stats), Some(progress))
        }
        None => (None, None),
    };

    Some(Slot {
        file: file.file_name().to_owned(),
        storage: storage(file),
        slot,
        kind: if slot >= FIRST_AUTOSAVE {
            SlotKind::Autosave
        } else {
            SlotKind::Manual
        },
        file_modified_at_ms: file.modified_at_ms.filter(|&ms| ms >= 0),
        episode,
        format: Format {
            save_version: header.version,
            generation: parsed.generation,
            global_variable_count,
            file_size: bytes.len() as u64,
        },
        integrity: parsed.integrity,
        last_mission: LastMission {
            title: header.title,
            gxt_key: last_mission_key,
        },
        progress,
        clock,
        world,
        player,
        extra_content,
        stunt_jumps,
        garages,
        restarts,
        game_logic,
        pickups,
        checklists,
        radio,
        stats,
    })
}

/// The header title's episode prefix, then the active episode bits, then the last mission's
/// key prefix (`E1` is TLAD, `E2` TBoGT), then the script global count.
fn detect_episode(
    title: Option<&str>,
    extra: Option<&ExtraContent>,
    last_mission_key: Option<&str>,
    global_variable_count: u32,
) -> Episode {
    if let Some(title) = title {
        if title.starts_with("TLAD - ") {
            return Episode::Tlad;
        }
        if title.starts_with("TBoGT - ") {
            return Episode::Tbogt;
        }
    }
    if let Some(extra) = extra {
        if extra.active_bits.contains(&TLAD_BIT) {
            return Episode::Tlad;
        }
        if extra.active_bits.iter().any(|bit| TBOGT_BITS.contains(bit)) {
            return Episode::Tbogt;
        }
    }
    match last_mission_key {
        Some(key) if key.starts_with("E1") => Episode::Tlad,
        Some(key) if key.starts_with("E2") => Episode::Tbogt,
        _ if global_variable_count == TLAD_GLOBALS => Episode::Tlad,
        _ => Episode::Iv,
    }
}

fn progress(stats: &Stats, episode: Episode) -> Progress {
    let general = &stats.general;
    let (completion_percent, collectible, collectibles_found, collectibles_total) = match episode {
        Episode::Iv => (
            stats
                .iv
                .as_ref()
                .map_or(0.0, |iv| iv.progress.game_progress_percent),
            Collectible::Pigeons,
            general.life.pigeons_exterminated,
            200,
        ),
        Episode::Tlad => (
            stats
                .tlad
                .as_ref()
                .map_or(0.0, |tlad| tlad.game_progress_percent),
            Collectible::Seagulls,
            stats
                .tlad
                .as_ref()
                .map_or(0, |tlad| tlad.seagulls_exterminated),
            50,
        ),
        Episode::Tbogt => (
            stats
                .tbogt
                .as_ref()
                .map_or(0.0, |tbogt| tbogt.general.game_progress_percent),
            Collectible::Seagulls,
            stats
                .tbogt
                .as_ref()
                .map_or(0, |tbogt| tbogt.general.seagulls_exterminated),
            50,
        ),
    };
    Progress {
        completion_percent,
        playing_time_seconds: general.time.playing_time_seconds,
        missions_passed: general.missions.passed,
        collectible,
        collectibles_found,
        collectibles_total,
    }
}
