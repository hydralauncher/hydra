//! Ghost of Tsushima DIRECTOR'S CUT (Nixxes PC port, Steam 2215430).
//!
//! Story saves live in `<winDocuments>/Ghost of Tsushima DIRECTOR'S CUT/<storeUserId>`:
//! `auto.sav`, `manual_NNNN.sav` and the rolling `backup_NN.sav`, each a
//! complete save of about 280-350 KB. The same folder can hold `user.sav`, a
//! Legends-only profile. A decrypted PS4 save works on PC after a header
//! change, so this is the engine's own little-endian stream: no compression,
//! no encryption, a byte-sum checksum in the header and `0xDEADFEED` at the end.
//!
//! Sections in order (see each module): header and schema hashes, player-state
//! slots (script variables, fog of war, region flags, traders, progression
//! counters), the world-state node table with its name hashes, the player
//! record (difficulty, horse, world, clock), the Legends profile, cosmetics,
//! loadout, gear table, presets, ammo, materials and currencies.
//! Collectibles and the ownership of upgradeable armour come from groups of
//! world-state nodes (see `world`).
//!
//! Sources (facts only, no code copied):
//! - `ghostoftsushima-save-converter` by KOVRlN (MIT), TECHNICAL.md: header
//!   fields, checksum formula, format versions, platform markers.
//! - Apollo `PS4/CUSA11456.savepatch` (GPL-3.0; facts only): key names such
//!   as `NGPFlowers` and `LegendsInvestment`, and the node offsets and counts
//!   of its collectible and armour cheats that place those node groups.
//! - PowerPyx collectibles guide: banner, artifact, record and cricket totals.
//! - The earlier `save-insights` parser (same team, MIT): player-record offsets.
//! - <https://github.com/jim-ww/gotmod> (GPL-3.0; facts only): the New Game+
//!   flag's place before the player record and the `* 101` name hash.
//! - Trophy guides on powerpyx.com and the Fextralife wiki: collectible
//!   totals used as bounds in `record::Challenges`.
//! - Everything else was decoded from the save files themselves, including
//!   the `chlg_sp_*` stat names (found by hashing candidate names).

mod header;
mod record;
mod slots;
mod stream;
mod world;

use serde::Serialize;

use crate::Game;
use crate::source::SaveFile;

use header::{Format, Integrity};
use record::{AchievementStat, Challenges, Character, Equipment, Legends, Resources};
use slots::PlayerState;
use world::{Collections, WorldState};

pub const GAME: Game = Game {
    slug: "ghost-of-tsushima",
    contract_version: 1,
    steam_app_ids: &["2215430"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_SAVE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SLOTS: usize = 256;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One entry per story save file, newest file first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub slots: Vec<Slot>,
    /// The Legends-only profile (`user.sav`), when the snapshot has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    Auto,
    Manual,
    Backup,
    /// Any other `.sav` name, such as a copy the player made.
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    pub kind: SlotKind,
    /// `manual_0003` is 3, `backup_05` is 5.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999)))]
    pub number: Option<u32>,
    /// File modification time from the snapshot (the save has no own timestamp
    /// besides the run start).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4102444800000_i64)))]
    pub saved_at_ms: Option<i64>,
    pub format: Format,
    pub integrity: Integrity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<Character>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player_state: Option<PlayerState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_state: Option<WorldState>,
    /// Collectibles from the world state (banners, artifacts, records,
    /// singing crickets).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collections: Option<Collections>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legends: Option<Legends>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipment: Option<Equipment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<Resources>,
    /// The trophy/achievement stat table (hashed names; 18 of 20 named).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub achievement_stats: Vec<AchievementStat>,
    /// The named stats of that table as typed, bounded fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub challenges: Option<Challenges>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4102444800000_i64)))]
    pub saved_at_ms: Option<i64>,
    pub format: Format,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legends: Option<Legends>,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut slots = Vec::new();
    let mut profile: Option<Profile> = None;
    for file in files {
        let name = file.file_name().to_ascii_lowercase();
        if !name.ends_with(".sav") || slots.len() >= MAX_SLOTS {
            continue;
        }
        let Ok(bytes) = file.read_prefix(MAX_SAVE_BYTES) else {
            continue;
        };
        let Some(head) = header::read(&bytes) else {
            continue;
        };
        match head.layout {
            header::Layout::Story => {
                if let Some(slot) = read_story(file, &name, &bytes, head) {
                    slots.push(slot);
                }
            }
            header::Layout::Profile => {
                let candidate = Profile {
                    file: file.relative_path.clone(),
                    saved_at_ms: file.modified_at_ms,
                    format: head.format,
                    legends: record::read_profile_legends(&bytes, head.body_at),
                };
                let newer = profile
                    .as_ref()
                    .is_none_or(|old| old.saved_at_ms < candidate.saved_at_ms);
                if newer {
                    profile = Some(candidate);
                }
            }
        }
    }
    if slots.is_empty() && profile.is_none() {
        return None;
    }
    slots.sort_by(|a, b| {
        b.saved_at_ms
            .cmp(&a.saved_at_ms)
            .then_with(|| a.file.cmp(&b.file))
    });
    serde_json::to_value(Document { slots, profile }).ok()
}

fn read_story(file: &SaveFile, name: &str, bytes: &[u8], head: header::Header) -> Option<Slot> {
    let (kind, number) = slot_name(name);
    let parsed_slots = slots::read(bytes, head.body_at);
    let world_from = parsed_slots.end.unwrap_or(head.body_at);
    let world = world::read(bytes, world_from);
    let record_from = world.as_ref().map_or(world_from, |w| w.end);
    let record = record::read(bytes, record_from);
    let end = head.content_end;
    let end_marker_valid = bytes.get(end.saturating_sub(4)..end) == Some(&stream::END_MARKER[..]);
    let fully_parsed = parsed_slots.end.is_some()
        && world.as_ref().is_some_and(|w| w.names_consistent)
        && record.as_ref().is_some_and(|r| r.complete);
    if parsed_slots.state.is_none() && world.is_none() && record.is_none() {
        return None;
    }
    let (character, legends, mut equipment, resources, achievement_stats, challenges) = match record
    {
        Some(record) => (
            Some(record.character),
            record.legends,
            record.equipment,
            record.resources,
            record.achievement_stats,
            record.challenges,
        ),
        None => (None, None, None, None, Vec::new(), None),
    };
    let (world_state, collections) = match world {
        Some(world) => {
            if let Some(equipment) = equipment.as_mut() {
                equipment.upgradeable_gear = world.gear_ownership;
            }
            (Some(world.state), world.collections)
        }
        None => (None, None),
    };
    Some(Slot {
        file: file.relative_path.clone(),
        kind,
        number,
        saved_at_ms: file.modified_at_ms,
        format: head.format,
        integrity: Integrity {
            checksum_valid: head.checksum_valid,
            size_valid: head.size_valid,
            end_marker_valid,
            fully_parsed,
        },
        character,
        player_state: parsed_slots.state,
        world_state,
        collections,
        legends,
        equipment,
        resources,
        achievement_stats,
        challenges,
    })
}

fn slot_name(name: &str) -> (SlotKind, Option<u32>) {
    let Some(stem) = name.strip_suffix(".sav") else {
        return (SlotKind::Other, None);
    };
    if stem == "auto" {
        return (SlotKind::Auto, None);
    }
    let Some((prefix, digits)) = stem.split_once('_') else {
        return (SlotKind::Other, None);
    };
    let numbered =
        !digits.is_empty() && digits.len() <= 6 && digits.bytes().all(|b| b.is_ascii_digit());
    let kind = match prefix {
        "manual" if numbered => SlotKind::Manual,
        "backup" if numbered => SlotKind::Backup,
        _ => return (SlotKind::Other, None),
    };
    (kind, digits.parse().ok())
}
