//! ELDEN RING (and Shadow of the Erdtree). `ER0000.sl2` is a BND4 binder with twelve entries,
//! each an MD5 of its data followed by plain little-endian data:
//!
//! - `USER_DATA000`-`USER_DATA009`: the ten character slots (0x280000 bytes each),
//! - `USER_DATA010`: account data (options and the load screen summary of every slot),
//! - `USER_DATA011`: the regulation (game balance params) the save was written with.
//!
//! Seamless Co-op writes the same format to `ER0000.co2`; the Convergence mod to `ER0000.cnv`.
//! `.bak` copies are Steam's and are skipped.
//!
//! What the save does not hold: a save timestamp and which ending was chosen (flags 20-24 stay
//! clear even after the credits). Event flag blocks 1-9 (flags 1000-9999) are stored at tree
//! positions 1-9 and are written: the 9xxx "boss defeated" flags read back on every slot and
//! match the Great Rune flags.
//!
//! Sources (facts only, no code copied):
//! - ClayAmore/ER-Save-Editor (Apache-2.0 / MIT): slot layout, PlayerGameData, equipment.
//! - ClayAmore/ER-Save-Lib and ClayAmore/EldenRingSaveTemplate (no license, facts only):
//!   full slot field order, version gates, PlayerGameDataHash, the event flag block tree.
//! - Hapfel1/er-save-manager (source-available; facts only): DLC-era field names, the
//!   PlayerGameDataHash algorithm, flag ids (from The Grand Archives Cheat Engine table):
//!   `event_flags.json` for the Ash of War, Crystal Tear, pot and Bell Bearing families,
//!   `boss_data.py` for the per-boss flags NG+ keeps; `npc_data.py` for the NPC flag blocks.
//! - `maps.rs`: Souls Modding wiki map names (CC BY-SA 3.0), kept with the user's approval.
//! - `names.rs`: item, gesture, grace, place, cookbook, Bell Bearing, summoning pool, region and
//!   NPC names (ER-Save-Editor, Apache-2.0 / MIT; er-save-manager, facts only). Its module
//!   comment lists which table comes from where.

mod items;
mod maps;
mod names;
mod slot;
mod summary;
mod tables;

use serde::Serialize;

use crate::Game;
use crate::bytes::{f32_le, i32_le, u16_le, u32_le, u64_le};
use crate::formats::bnd4;
use crate::source::SaveFile;

use self::items::Reinforce;
use self::slot::{Head, Tail};
use self::summary::SLOT_COUNT;

pub const GAME: Game = Game {
    slug: "elden-ring",
    contract_version: 1,
    steam_app_ids: &["1245620"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const ENTRY_HEADER_SIZE_AT: usize = 0x20;
const ENTRY_HEADER_SIZE: u64 = 0x20;
const SUMMARY_ENTRY: usize = 10;
const REGULATION_ENTRY: usize = 11;
/// Level is the attribute sum minus this, for every class.
const LEVEL_OFFSET: u32 = 79;
const EMPTY: u32 = u32::MAX;
const MAX_LEVEL: u32 = 713;

/// Runes to go from `level` to `level + 1`: floor((x + 0.1) * (level + 81)^2) + 1 with
/// x = max(0, (level - 11) * 0.02), in integers (Fextralife "Level" page).
fn level_cost(level: u32) -> u64 {
    let level = u64::from(level);
    let factor = 2 * level.saturating_sub(11) + 10;
    factor * (level + 81) * (level + 81) / 100 + 1
}

// ---------------------------------------------------------------- document

/// An item id (EquipParam row, category bits stripped) with its in-game name when known.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[cfg_attr(feature = "schemas", schemars(range(max = 0x0fff_ffff)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
}

/// A raw id or event flag with its name when known.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Named {
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
}

/// A Site of Grace: its unlock flag, name and the region the grace menu files it under.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Grace {
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub region: Option<&'static str>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One entry per save file (vanilla, Seamless Co-op, ...): account-wide data.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub files: Vec<FileDoc>,
    /// Every active character slot across those files.
    #[cfg_attr(feature = "schemas", schemars(length(max = 320)))]
    pub slots: Vec<SlotDoc>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileDoc {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// `vanilla`, `seamless_coop`, `convergence` or `convergence_seamless_coop`.
    #[cfg_attr(feature = "schemas", schemars(schema_with = "variant_schema"))]
    pub variant: &'static str,
    pub integrity: FileIntegrity,
    /// `USER_DATA010` version stamp; the game raises it when a newer build loads the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 10), extend("uniqueItems" = true), inner(range(max = 9))))]
    pub active_slots: Vec<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub regulation: Option<Regulation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileIntegrity {
    /// Every entry's stored MD5 matches its data.
    pub checksum_valid: bool,
    #[cfg_attr(feature = "schemas", schemars(length(min = 12, max = 12)))]
    pub entries: Vec<EntryCheck>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EntryCheck {
    /// Entry index: 0-9 `USER_DATA000`-`009` (slots), 10 the summary, 11 the regulation.
    #[cfg_attr(feature = "schemas", schemars(range(max = 11)))]
    pub index: u8,
    pub md5_valid: bool,
    /// The entry's data is all zero (a never used slot).
    pub empty: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Regulation {
    /// Regulation (calibration) version, e.g. 11711000 for 1.17.1.
    pub version: u32,
    /// `major.minor.patch` read from `version`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^\d{1,3}\.\d{1,2}\.\d$"))
    )]
    pub label: String,
    pub size: u32,
}

/// Game options (`USER_DATA010` CSSettings), raw menu values.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub camera_speed: u8,
    pub brightness: u8,
    pub master_volume: u8,
    pub music_volume: u8,
    pub sound_effects_volume: u8,
    pub voice_volume: u8,
    pub display_blood: u8,
    pub subtitles: u8,
    pub hud: u8,
    pub auto_lock_on: u8,
    pub cross_region_play: u8,
    pub voice_chat: u8,
    pub send_summon_sign: u8,
    pub launch_setting: u8,
    pub hdr: u8,
    pub performance_mode: u8,
    pub ray_tracing: u8,
    pub show_tutorials: u8,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SlotDoc {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(schema_with = "variant_schema"))]
    pub variant: &'static str,
    /// Slot index 0-9 as shown on the load screen.
    #[cfg_attr(feature = "schemas", schemars(range(max = 9)))]
    pub index: u8,
    /// Character name as typed by the player.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 16)))]
    pub name: Option<String>,
    /// `slot` when the character slot was read, `summary` when only the load screen summary was.
    #[cfg_attr(feature = "schemas", schemars(schema_with = "source_schema"))]
    pub source: &'static str,
    pub integrity: SlotIntegrity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<SlotVersion>,
    /// In-game play time of this character (the slot's own counter).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 4_294_967_295u64)))]
    pub playtime_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<SummaryDoc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<Character>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub online: Option<Online>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<Resources>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inventory: Option<InventoryDoc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(schema_with = "storage_schema"))]
    pub storage: Option<InventoryDoc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipment: Option<Equipment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<World>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dlc: Option<Dlc>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SlotIntegrity {
    /// The slot's stored MD5 matches its data.
    pub checksum_valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player_data_hash: Option<HashCheck>,
    /// The SteamID stamped in the slot equals the account's (a character imported from
    /// another account fails this unless the tool rewrote it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steam_id_matches_account: Option<bool>,
    /// Level equals the attribute sum minus 79, as every class starts and every level adds one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level_matches_attributes: Option<bool>,
    /// No attribute is below the class's starting value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attributes_at_least_class_base: Option<bool>,
    /// The runes every level since the class's starting level cost, plus the runes held, fit
    /// in the runes memory (every rune the character ever acquired).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runes_within_memory: Option<bool>,
    /// Level, runes memory and class in the load screen summary equal the slot's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_matches: Option<bool>,
    /// The playthrough lap flag (50 + cycle) agrees with the NG+ cycle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ng_cycle_matches_lap_flag: Option<bool>,
    /// Map fragment reveal flags agree with the map fragment items held.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_fragments_match_items: Option<bool>,
    /// The "obtained Memory Stone / Talisman Pouch" flags agree with the character's counts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_stones_match_flags: Option<bool>,
    /// Crystal Tear pickup flags agree with the tears held and stored.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crystal_tears_match_items: Option<bool>,
    /// Pot and bottle pickup flags agree with the empty containers held (the game keeps them
    /// as a carry limit, so crafting never uses them up).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pots_match_items: Option<bool>,
    /// Every field after the event flags was found where the format puts it.
    pub tail_read: bool,
    /// The byte after the event flags, always zero in game-written slots.
    pub event_flags_terminator_zero: bool,
}

/// The game's PlayerGameDataHash: an Adler-32 variant over level, attributes, class, runes
/// and equipped items, rewritten on every save. Editors that do not know it leave it stale.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HashCheck {
    /// Every written entry matches.
    pub valid: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub checked: u8,
    /// Entries that do not match the slot's values.
    #[cfg_attr(feature = "schemas", schemars(schema_with = "hash_fields_schema"))]
    pub mismatched: Vec<&'static str>,
    /// Entries left at zero (old slots).
    #[cfg_attr(feature = "schemas", schemars(schema_with = "hash_fields_schema"))]
    pub unwritten: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SlotVersion {
    /// Save format version the slot was last written with.
    pub save: u32,
    /// BaseVersion block (two copies and a "latest" flag), read with the slot tail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_copy: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_latest: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SummaryDoc {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 713)))]
    pub level: u32,
    pub playtime_seconds: u32,
    pub runes_memory: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^m(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)_(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)_(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)_(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)$"
        ))
    )]
    pub map_id: String,
    /// PlaceNameParam id shown on the load screen.
    pub place_name_id: u32,
    pub class_id: u8,
    pub keepsake_id: u8,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1)))]
    pub body_type: u8,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Character {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 713)))]
    pub level: u32,
    pub class_id: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(schema_with = "class_schema"))]
    pub class: Option<&'static str>,
    pub keepsake_id: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(schema_with = "keepsake_schema"))]
    pub keepsake: Option<&'static str>,
    /// 0 = body type B, 1 = body type A.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1)))]
    pub body_type: u8,
    pub voice_type: u8,
    pub attributes: Attributes,
    pub hp: Pool,
    pub fp: Pool,
    pub stamina: Pool,
    #[cfg_attr(feature = "schemas", schemars(range(max = 999_999_999)))]
    pub runes_held: u32,
    /// Runes acquired over the character's life (the game's "soul memory").
    pub runes_memory: u32,
    pub reached_max_runes_memory: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = 20)))]
    pub scadutree_blessing: u8,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub revered_spirit_ash_blessing: u8,
    #[cfg_attr(feature = "schemas", schemars(range(max = 14)))]
    pub crimson_flask_charges: u8,
    #[cfg_attr(feature = "schemas", schemars(range(max = 14)))]
    pub cerulean_flask_charges: u8,
    /// Memory Stones obtained (each adds a spell slot to the starting two).
    #[cfg_attr(feature = "schemas", schemars(range(max = 8)))]
    pub memory_stones: u8,
    /// Talisman Pouches obtained (each adds a talisman slot to the starting one).
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub talisman_pouches: u8,
    pub summon_spirit_level: u8,
    pub great_rune_active: bool,
    pub chr_type: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 13)))]
    pub sp_effects: Vec<i32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Attributes {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub vigor: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub mind: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub endurance: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub strength: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub dexterity: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub intelligence: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub faith: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub arcane: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Pool {
    pub current: u32,
    pub max: u32,
    pub base: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Online {
    /// Times this character was summoned into another world as a cooperator.
    pub summon_count: u32,
    pub coop_success_count: u32,
    pub invasion_success_count: u32,
    pub invaders_killed: u32,
    pub solo_breakin_point: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 25)))]
    pub matchmaking_weapon_level: u8,
    pub furled_finger_active: bool,
    pub white_cipher_ring: bool,
    pub blue_cipher_ring: bool,
    pub multiplay_role: u8,
    pub in_online_session: bool,
    pub not_alone: bool,
    pub character_type: u32,
    pub post_map_load_chr_type: i32,
    pub multiplayer_password_set: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = 5)))]
    pub group_passwords_set: u8,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// Completed playthroughs: 0 on the first journey, 1 on NG+.
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub ng_cycle: u32,
    /// The one-hot "playthrough lap" event flag (50 + cycle, up to 58) the game keeps with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 8)))]
    pub lap_flag: Option<u32>,
    pub deaths: u32,
    #[cfg_attr(feature = "schemas", schemars(schema_with = "story_schema"))]
    pub story: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(schema_with = "world_events_schema"))]
    pub world_events: Vec<&'static str>,
    /// Tools and multiplayer items obtained (event flags 60000-60310).
    #[cfg_attr(feature = "schemas", schemars(schema_with = "unlocks_schema"))]
    pub unlocks: Vec<&'static str>,
    pub great_runes: GreatRunes,
    #[cfg_attr(feature = "schemas", schemars(schema_with = "bosses_schema"))]
    pub bosses: Counted<&'static str>,
    #[cfg_attr(
        feature = "schemas",
        schemars(schema_with = "remembrance_bosses_schema")
    )]
    pub remembrance_bosses: Counted<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(schema_with = "graces_schema"))]
    pub graces: Counted<Grace>,
    #[cfg_attr(feature = "schemas", schemars(schema_with = "map_fragments_schema"))]
    pub map_fragments: Counted<&'static str>,
    /// Place names shown on the world map; `ids` are their flags.
    #[cfg_attr(feature = "schemas", schemars(schema_with = "places_schema"))]
    pub places_discovered: Counted<Named>,
    #[cfg_attr(feature = "schemas", schemars(schema_with = "cookbooks_schema"))]
    pub cookbooks: Counted<Named>,
    /// Martyr Effigies activated, named by where they stand (several share a place).
    #[cfg_attr(feature = "schemas", schemars(schema_with = "pools_schema"))]
    pub summoning_pools: Counted<Named>,
    #[cfg_attr(feature = "schemas", schemars(schema_with = "colosseums_schema"))]
    pub colosseums: Vec<&'static str>,
    #[cfg_attr(
        feature = "schemas",
        schemars(schema_with = "affinities_unlocked_schema")
    )]
    pub affinities_unlocked: Vec<&'static str>,
    /// Bosses defeated in this or any earlier journey (flags NG+ does not clear). Covers the 108
    /// bosses that have such a flag; `bosses` resets every cycle.
    #[cfg_attr(feature = "schemas", schemars(schema_with = "bosses_any_cycle_schema"))]
    pub bosses_any_cycle: Counted<&'static str>,
    /// Ashes of War ever obtained (the duplication menu's unlock flags).
    #[cfg_attr(feature = "schemas", schemars(schema_with = "ashes_of_war_schema"))]
    pub ashes_of_war: Counted<Named>,
    /// Crystal Tear pickups (a tear found in two places counts twice; the name says where).
    #[cfg_attr(feature = "schemas", schemars(schema_with = "crystal_tears_schema"))]
    pub crystal_tears: Counted<Named>,
    /// Bell Bearings handed to the Twin Maiden Husks.
    #[cfg_attr(feature = "schemas", schemars(schema_with = "bell_bearings_schema"))]
    pub bell_bearings: Counted<Named>,
    /// Every NPC with a life flag block, in block order.
    #[cfg_attr(feature = "schemas", schemars(schema_with = "npcs_schema"))]
    pub npcs: Vec<Npc>,
    pub pots: Pots,
    pub legendary: Legendary,
    pub items_discovered: ItemsDiscovered,
    /// PS5 activity cards (story, then six main bosses): 0 unavailable, 1 available, 2 done.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(min = 7, max = 7), inner(range(max = 2)))
    )]
    pub activities: Option<Vec<u8>>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 65_535)))]
    pub tutorials_seen: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GreatRunes {
    /// Count from the game's own "N or more" flags.
    #[cfg_attr(feature = "schemas", schemars(range(max = 7)))]
    pub acquired: u8,
    #[cfg_attr(feature = "schemas", schemars(range(max = 7)))]
    pub restored: u8,
    #[cfg_attr(feature = "schemas", schemars(schema_with = "great_runes_schema"))]
    pub acquired_ids: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(schema_with = "great_runes_schema"))]
    pub restored_ids: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Counted<T: Serialize> {
    pub found: u32,
    pub total: u32,
    pub base_found: u32,
    pub base_total: u32,
    pub dlc_found: u32,
    pub dlc_total: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<T>,
}

/// An NPC's state from its event flag block (base..=base+17, driven by common.emevd).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Npc {
    #[cfg_attr(feature = "schemas", schemars(schema_with = "npc_id_schema"))]
    pub id: &'static str,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: &'static str,
    /// The one-hot life state (base..=base+4): `alive`, `hostile` (can be absolved),
    /// `hostile_permanent`, `dead`, `other` (the fifth flag) or `unset` (none set yet).
    #[cfg_attr(feature = "schemas", schemars(schema_with = "npc_state_schema"))]
    pub state: &'static str,
    /// The quest location state: which of the 13 location flags (base+5..=base+17) is set, the
    /// highest when two are. Each NPC's script gives the numbers their meaning; they are not a
    /// progress scale.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 12)))]
    pub phase: Option<u8>,
    /// A Shadow of the Erdtree NPC charmed by Miquella that vanished after being hit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vanished: Option<bool>,
    pub dlc: bool,
}

/// Crafting containers collected, from their pickup and shop flags (kept in NG+).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Pots {
    /// Merchant Kale's three count as three once his stock counter is full, as one before.
    #[cfg_attr(feature = "schemas", schemars(range(max = 20)))]
    pub cracked_pots: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub ritual_pots: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub perfume_bottles: u32,
    /// Shadow of the Erdtree.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub hefty_cracked_pots: u32,
}

/// Legendary items ever acquired (TrophyEquipData bits, kept after the item is gone).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Legendary {
    #[cfg_attr(feature = "schemas", schemars(range(max = 9)))]
    pub armaments: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 7)))]
    pub spells: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 6)))]
    pub ashen_remains: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 8)))]
    pub talismans: u32,
}

/// Distinct item types ever picked up (GaitemGameData), by category.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemsDiscovered {
    #[cfg_attr(feature = "schemas", schemars(range(max = 14_000)))]
    pub total: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 14_000)))]
    pub weapons: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 14_000)))]
    pub armor: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 14_000)))]
    pub talismans: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 14_000)))]
    pub goods: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 14_000)))]
    pub ashes_of_war: u32,
}

/// Counts that matter for progress, over held and stored items together.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Resources {
    #[cfg_attr(feature = "schemas", schemars(range(max = 699)))]
    pub golden_seeds: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 699)))]
    pub sacred_tears: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 699)))]
    pub scadutree_fragments: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 699)))]
    pub revered_spirit_ashes: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 699)))]
    pub larval_tears: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 699)))]
    pub stonesword_keys: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 699)))]
    pub rune_arcs: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 699)))]
    pub dragon_hearts: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 699)))]
    pub lost_ashes_of_war: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 699)))]
    pub deathroot: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 8)))]
    pub memory_stones: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub talisman_pouches: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 12)))]
    pub crimson_flask_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 12)))]
    pub cerulean_flask_level: Option<u32>,
    pub wondrous_physick: bool,
    #[cfg_attr(feature = "schemas", schemars(schema_with = "great_runes_schema"))]
    pub great_runes: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(schema_with = "remembrances_schema"))]
    pub remembrances: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 24)))]
    pub map_fragments: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 5120)))]
    pub spells: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 5120)))]
    pub spirit_ashes: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub max_spirit_ash_level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 5120)))]
    pub crystal_tears: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 5120)))]
    pub weapons: u32,
    /// Highest upgrade on a standard (+25) and a somber (+10) weapon.
    #[cfg_attr(feature = "schemas", schemars(range(max = 25)))]
    pub max_weapon_level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub max_somber_weapon_level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 5120)))]
    pub armor: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 5120)))]
    pub talismans: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 5120)))]
    pub ashes_of_war: u32,
    /// Weapon ids the game does not have, or upgrades past the weapon's path.
    #[cfg_attr(feature = "schemas", schemars(range(max = 5120)))]
    pub invalid_weapons: u32,
    /// Items that exist only in the game files, never in legitimate play.
    #[cfg_attr(feature = "schemas", schemars(range(max = 5120)))]
    pub cut_content_items: u32,
    /// The same goods twice in one inventory (the game stacks them).
    #[cfg_attr(feature = "schemas", schemars(range(max = 5120)))]
    pub duplicate_goods: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct InventoryDoc {
    /// Distinct common and key item counts as the game keeps them.
    #[cfg_attr(feature = "schemas", schemars(range(max = 2688)))]
    pub common_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 384)))]
    pub key_count: u32,
    /// Next acquisition sort index: grows by one for every item stack ever added.
    pub acquisition_counter: u32,
    pub equip_index_counter: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 3072)))]
    pub weapons: Vec<Weapon>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 3072)))]
    pub armor: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 3072)))]
    pub talismans: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 3072)))]
    pub ashes_of_war: Vec<Item>,
    /// Goods: consumables, materials, spells, spirit ashes, Crystal Tears and more.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2688)))]
    pub goods: Vec<Stack>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 384)))]
    pub key_items: Vec<Stack>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Weapon {
    /// EquipParamWeapon id: base + affinity * 100 + level.
    pub id: u32,
    pub base_id: u32,
    /// Name of the base weapon, without affinity or level.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(schema_with = "affinity_schema"))]
    pub affinity: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 999)))]
    pub quantity: u32,
    /// The Ash of War fitted to the weapon (absent on weapons with a unique skill).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ash_of_war: Option<Item>,
}

/// An equipped weapon or shield: the inventory weapon fields without the quantity.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Armament {
    pub id: u32,
    pub base_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(schema_with = "affinity_schema"))]
    pub affinity: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub level: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ash_of_war: Option<Item>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stack {
    #[cfg_attr(feature = "schemas", schemars(range(max = 0x0fff_ffff)))]
    pub id: u32,
    /// For spirit ashes, the name of the +0 ash; `level` holds the upgrade.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 999)))]
    pub quantity: u32,
    /// Spirit ash upgrade level (the last two digits of the id).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub level: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    pub arm_style: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 2)))]
    pub active_left: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 2)))]
    pub active_right: u32,
    #[cfg_attr(feature = "schemas", schemars(length(min = 3, max = 3)))]
    pub right_hand: Vec<Option<Armament>>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 3, max = 3)))]
    pub left_hand: Vec<Option<Armament>>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 2, max = 2)))]
    pub arrows: Vec<Option<Item>>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 2, max = 2)))]
    pub bolts: Vec<Option<Item>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chest: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arms: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legs: Option<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 5, max = 5)))]
    pub talismans: Vec<Option<Item>>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 10, max = 10)))]
    pub quick_items: Vec<Option<Item>>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 6, max = 6)))]
    pub pouch: Vec<Option<Item>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub great_rune: Option<Item>,
    /// Memorized sorceries and incantations (goods ids).
    #[cfg_attr(feature = "schemas", schemars(length(min = 14, max = 14)))]
    pub spells: Vec<Option<Item>>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 2, max = 2)))]
    pub physick_tears: Vec<Option<Item>>,
    /// Gesture ids (even: the unlocked list's id without its low bit).
    #[cfg_attr(feature = "schemas", schemars(length(min = 6, max = 6)))]
    pub gestures: Vec<Option<Named>>,
    /// Ammo and throwables ever picked up (weapon ids, or 0x40000000 | goods id), for refills.
    #[cfg_attr(feature = "schemas", schemars(length(max = 65_536)))]
    pub acquired_projectiles: Vec<Named>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// Map the character was saved in, `mAA_BB_CC_DD`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^m(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)_(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)_(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)_(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)$"
        ))
    )]
    pub map_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(schema_with = "location_schema"))]
    pub location: Option<String>,
    pub realm_of_shadow: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(inner(range(min = -1_000_000.0, max = 1_000_000.0))))]
    pub position: Option<[f32; 3]>,
    /// Bonfire entity id of the last grace rested at, plus 1000.
    pub last_rested_grace: u32,
    /// The grace `last_rested_grace` points at (BonfireWarpParam entity ids, vanilla only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_grace: Option<Grace>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spawn_point_entity_id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_of_day: Option<TimeOfDay>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weather: Option<Weather>,
    pub torrent: Torrent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloodstain: Option<Bloodstain>,
    /// PlayRegionParam ids unlocked (multiplayer regions, opened by graces).
    #[cfg_attr(feature = "schemas", schemars(length(max = 65_536)))]
    pub unlocked_regions: Vec<Named>,
    /// Gesture ids (odd; the game clears the low bit once a gesture has been seen).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub gestures_unlocked: Vec<Named>,
    /// One-time gathering nodes taken for good (WorldGeomMan2 entries), over all maps visited.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permanent_pickups: Option<u32>,
    /// Maps with saved asset state (WorldGeomMan2 records).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maps_visited: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 100)))]
    pub map_markers: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub beacons: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TimeOfDay {
    #[cfg_attr(feature = "schemas", schemars(range(max = 23)))]
    pub hour: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 59)))]
    pub minute: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 59)))]
    pub second: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Weather {
    pub area_id: u16,
    pub kind: u16,
    pub timer: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Torrent {
    pub hp: i32,
    /// 1 inactive, 3 dead, 13 active.
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub state: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^m(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)_(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)_(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)_(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)$"
        ))
    )]
    pub map_id: Option<String>,
    /// Look chosen at a grace (flags 6700-6703); absent on slots older than the option.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(schema_with = "torrent_look_schema"))]
    pub appearance: Option<&'static str>,
    /// Spectral Steed Regalia obtained (flags 60101-60103), the looks besides `original`.
    #[cfg_attr(feature = "schemas", schemars(schema_with = "regalia_schema"))]
    pub regalia: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bloodstain {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 999_999_999)))]
    pub runes: i32,
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^m(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)_(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)_(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)_(?:25[0-5]|2[0-4]\d|1\d\d|\d\d)$"
        ))
    )]
    pub map_id: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Dlc {
    /// CSDlc byte 1. Tools call it the Shadow of the Erdtree entry flag, but the game sets it
    /// on characters with no DLC progress too, so it reads as "played with the DLC installed".
    pub shadow_of_the_erdtree: bool,
    pub preorder_the_ring: bool,
    pub preorder_ring_of_miquella: bool,
    pub tarnished_pack: bool,
    /// Bytes the game keeps zero; anything else stops the save from loading.
    pub unused_nonzero: bool,
    /// Event flag 62002: the Realm of Shadow map is shown (the character reached the DLC).
    pub realm_of_shadow_map: bool,
}

// ---------------------------------------------------------------- reading

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut saves: Vec<(&SaveFile, &'static str)> = files
        .iter()
        .filter_map(|file| Some((file, variant(file.file_name())?)))
        .collect();
    saves.sort_by(|a, b| a.0.relative_path.cmp(&b.0.relative_path));
    let mut doc = Document::default();
    for (file, variant) in saves {
        read_file(file, variant, &mut doc);
    }
    if doc.files.is_empty() {
        return None;
    }
    serde_json::to_value(doc).ok()
}

fn variant(file_name: &str) -> Option<&'static str> {
    match file_name.strip_prefix("ER0000.")? {
        "sl2" => Some("vanilla"),
        "co2" => Some("seamless_coop"),
        "cnv" => Some("convergence"),
        "cnv.co2" => Some("convergence_seamless_coop"),
        _ => None,
    }
}

fn read_file(file: &SaveFile, variant: &'static str, doc: &mut Document) -> Option<()> {
    let bytes = file.read().ok()?;
    // Saves use 0x20-byte entry headers; checking it first keeps a hostile header size away
    // from the shared reader's offset arithmetic.
    if u64_le(&bytes, ENTRY_HEADER_SIZE_AT) != Some(ENTRY_HEADER_SIZE) {
        return None;
    }
    let entries = bnd4::entries(&bytes)?;
    if entries.len() <= SUMMARY_ENTRY {
        return None;
    }
    let datas: Vec<Option<(&[u8], bool)>> = entries
        .iter()
        .map(|entry| bnd4::checked_payload(entry.bytes(&bytes)?))
        .collect();

    let summary = datas
        .get(SUMMARY_ENTRY)
        .copied()
        .flatten()
        .and_then(|(data, _)| summary::read(data));
    let regulation = datas
        .get(REGULATION_ENTRY)
        .copied()
        .flatten()
        .and_then(|(data, _)| regulation(data));
    let checks: Vec<EntryCheck> = datas
        .iter()
        .enumerate()
        .map(|(index, data)| EntryCheck {
            index: index as u8,
            md5_valid: data.is_some_and(|(_, valid)| valid),
            empty: data.is_some_and(|(data, _)| data.iter().all(|&byte| byte == 0)),
        })
        .collect();

    let active: Vec<u8> = summary.as_ref().map_or_else(Vec::new, |summary| {
        (0..SLOT_COUNT as u8)
            .filter(|&index| summary.active[usize::from(index)] == 1)
            .collect()
    });
    for &index in &active {
        let profile = summary
            .as_ref()
            .and_then(|summary| summary.profiles.get(usize::from(index)).copied());
        let data = datas.get(usize::from(index)).copied().flatten();
        let account_steam_id = summary.as_ref().map(|summary| summary.steam_id);
        if let Some(slot) = read_slot(file, variant, index, data, profile, account_steam_id) {
            doc.slots.push(slot);
        }
    }

    doc.files.push(FileDoc {
        file: file.relative_path.clone(),
        variant,
        integrity: FileIntegrity {
            checksum_valid: !checks.is_empty() && checks.iter().all(|check| check.md5_valid),
            entries: checks,
        },
        version: summary.as_ref().map(|summary| summary.version),
        active_slots: active,
        regulation,
        settings: summary
            .as_ref()
            .and_then(|summary| settings(summary.settings)),
    });
    Some(())
}

/// `USER_DATA011` starts with `" GER"` (REG reversed), a u32, the version and the size.
fn regulation(data: &[u8]) -> Option<Regulation> {
    if data.get(..4)? != b" GER" {
        return None;
    }
    let version = u32_le(data, 8)?;
    Some(Regulation {
        version,
        label: format!(
            "{}.{}.{}",
            version / 10_000_000,
            version / 100_000 % 100,
            version / 10_000 % 10
        ),
        size: u32_le(data, 12)?,
    })
}

fn settings(bytes: &[u8]) -> Option<Settings> {
    let at = |offset: usize| bytes.get(offset).copied();
    Some(Settings {
        camera_speed: at(0x00)?,
        brightness: at(0x02)?,
        music_volume: at(0x04)?,
        sound_effects_volume: at(0x05)?,
        voice_volume: at(0x06)?,
        display_blood: at(0x07)?,
        subtitles: at(0x08)?,
        hud: at(0x09)?,
        auto_lock_on: at(0x0C)?,
        cross_region_play: at(0x13)?,
        voice_chat: at(0x14)?,
        launch_setting: at(0x18)?,
        send_summon_sign: at(0x19)?,
        hdr: at(0x1B)?,
        performance_mode: at(0x1F)?,
        master_volume: at(0x20)?,
        ray_tracing: at(0x21)?,
        show_tutorials: at(0x2E)?,
    })
}

fn read_slot(
    file: &SaveFile,
    variant: &'static str,
    index: u8,
    data: Option<(&[u8], bool)>,
    profile: Option<&[u8]>,
    account_steam_id: Option<u64>,
) -> Option<SlotDoc> {
    let profile = profile.and_then(summary::profile);
    let head = data.and_then(|(data, _)| slot::read_head(data));
    let tail = data
        .zip(head.as_ref())
        .and_then(|((data, _), head)| slot::read_tail(data, head));
    let summary_doc = profile.as_ref().map(|p| SummaryDoc {
        level: p.level,
        playtime_seconds: p.seconds,
        runes_memory: p.runes_memory,
        map_id: map_name(p.map_id),
        place_name_id: p.place_name_id,
        class_id: p.archetype,
        keepsake_id: p.gift,
        body_type: p.body_type,
    });

    let mut doc = SlotDoc {
        file: file.relative_path.clone(),
        variant,
        index,
        name: profile.as_ref().and_then(|p| utf16_name(p.name)),
        source: "summary",
        integrity: SlotIntegrity {
            checksum_valid: data.is_some_and(|(_, valid)| valid),
            ..SlotIntegrity::default()
        },
        version: None,
        playtime_seconds: profile.as_ref().map(|p| u64::from(p.seconds)),
        summary: summary_doc,
        character: None,
        online: None,
        progress: None,
        resources: None,
        inventory: None,
        storage: None,
        equipment: None,
        world: None,
        dlc: None,
    };
    let Some(head) = head else {
        // A slot the game marks active but that cannot be read still has its summary.
        return profile.is_some().then_some(doc);
    };

    let pgd = head.pgd;
    let flags = Flags(head.event_flags);
    let convergence = variant.starts_with("convergence");
    let mut character = character(&head)?;
    if convergence {
        // Convergence has its own class and keepsake lists; keep the raw ids only.
        character.class = None;
        character.keepsake = None;
    }
    doc.source = "slot";
    doc.name = utf16_name(pgd.get(0x94..0xB4)?).or(doc.name);
    doc.playtime_seconds = Some(head.play_time_ms / 1000);

    let base = items::CLASS_BASE.get(usize::from(character.class_id));
    let a = &character.attributes;
    let attrs = [
        a.vigor,
        a.mind,
        a.endurance,
        a.strength,
        a.dexterity,
        a.intelligence,
        a.faith,
        a.arcane,
    ];
    let sum: u32 = attrs
        .iter()
        .fold(0u32, |sum, &value| sum.saturating_add(value));
    doc.integrity.level_matches_attributes =
        Some(sum.checked_sub(LEVEL_OFFSET) == Some(character.level));
    doc.integrity.attributes_at_least_class_base = base
        .filter(|_| !convergence)
        .map(|base| attrs.iter().zip(base).all(|(value, min)| value >= min));
    // Skipped once the game flags the runes memory as capped.
    let memory_capped = character.reached_max_runes_memory;
    doc.integrity.runes_within_memory =
        base.filter(|_| !convergence && !memory_capped).map(|base| {
            let start = base.iter().sum::<u32>().saturating_sub(LEVEL_OFFSET);
            let spent: u64 = (start..character.level.min(MAX_LEVEL))
                .map(level_cost)
                .sum();
            spent + u64::from(character.runes_held) <= u64::from(character.runes_memory)
        });
    doc.integrity.summary_matches = profile.as_ref().map(|p| {
        p.level == character.level
            && p.runes_memory == character.runes_memory
            && p.archetype == character.class_id
    });
    doc.integrity.player_data_hash = tail.as_ref().map(|tail| hash_check(&head, tail.hash));
    doc.integrity.steam_id_matches_account = tail
        .as_ref()
        .zip(account_steam_id)
        .map(|(tail, account)| tail.steam_id == account);
    doc.integrity.tail_read = tail.is_some();
    doc.integrity.event_flags_terminator_zero = head.event_flags_terminator == 0;
    doc.version = Some(SlotVersion {
        save: head.version,
        base_copy: tail.as_ref().and_then(|tail| u32_le(tail.base_version, 0)),
        base: tail.as_ref().and_then(|tail| u32_le(tail.base_version, 4)),
        is_latest: tail.as_ref().and_then(|tail| u32_le(tail.base_version, 8)),
    });

    let gaitems = Gaitems::new(&head.gaitems);
    // Convergence has its own item tables; vanilla names would be wrong for its ids.
    let namer = Namer {
        items: !convergence,
    };
    let held = inventory(&head.held, &gaitems, namer);
    let stored = inventory(&head.storage, &gaitems, namer);
    doc.resources = Some(resources(&head, &gaitems, convergence));
    doc.online = online(pgd, &head);
    doc.progress = Some(progress(&head, &flags, tail.as_ref()));
    doc.equipment = equipment(&head, &gaitems, namer);
    doc.world = Some(world(&head, tail.as_ref(), &flags, convergence));
    doc.dlc = tail.as_ref().and_then(|tail| dlc(tail.dlc, &flags));
    doc.inventory = Some(held);
    doc.storage = Some(stored);
    if let Some(progress) = &doc.progress {
        doc.integrity.ng_cycle_matches_lap_flag =
            Some(progress.lap_flag == Some(head.clear_count.min(8)));
        doc.integrity.map_fragments_match_items = doc
            .resources
            .as_ref()
            .filter(|_| !convergence)
            .map(|res| res.map_fragments == progress.map_fragments.found);
        doc.integrity.crystal_tears_match_items = doc
            .resources
            .as_ref()
            .filter(|_| !convergence)
            .map(|res| res.crystal_tears == progress.crystal_tears.found);
        doc.integrity.pots_match_items = (!convergence).then(|| {
            let held = |id: u32| {
                [doc.inventory.as_ref(), doc.storage.as_ref()]
                    .into_iter()
                    .flatten()
                    .flat_map(|inv| inv.goods.iter().chain(&inv.key_items))
                    .filter(|stack| stack.id == id)
                    .fold(0u32, |sum, stack| sum.saturating_add(stack.quantity))
            };
            let pots = &progress.pots;
            held(items::CRACKED_POT) == pots.cracked_pots
                && held(items::RITUAL_POT) == pots.ritual_pots
                && held(items::PERFUME_BOTTLE) == pots.perfume_bottles
                && held(items::HEFTY_CRACKED_POT) == pots.hefty_cracked_pots
        });
    }
    // Convergence hands these out on its own terms.
    doc.integrity.memory_stones_match_flags = (!convergence).then(|| {
        let count = |ids: core::ops::RangeInclusive<u32>| {
            ids.step_by(10).filter(|&flag| flags.get(flag)).count()
        };
        count(items::MEMORY_STONE_FLAGS) == usize::from(character.memory_stones)
            && count(items::TALISMAN_POUCH_FLAGS) == usize::from(character.talisman_pouches)
    });
    doc.character = Some(character);
    Some(doc)
}

// ---------------------------------------------------------------- character

fn character(head: &Head) -> Option<Character> {
    let pgd = head.pgd;
    let u32_at = |offset| u32_le(pgd, offset);
    let u8_at = |offset: usize| pgd.get(offset).copied();
    let class_id = u8_at(0xB7)?;
    let keepsake_id = u8_at(0xBB)?;
    let pool = |at: usize| {
        Some(Pool {
            current: u32_at(at)?,
            max: u32_at(at + 4)?,
            base: u32_at(at + 8)?,
        })
    };
    Some(Character {
        level: u32_at(0x60)?,
        class_id,
        class: items::CLASSES.get(usize::from(class_id)).copied(),
        keepsake_id,
        keepsake: items::KEEPSAKES.get(usize::from(keepsake_id)).copied(),
        body_type: u8_at(0xB6)?,
        voice_type: u8_at(0xBA)?,
        attributes: Attributes {
            vigor: u32_at(0x34)?,
            mind: u32_at(0x38)?,
            endurance: u32_at(0x3C)?,
            strength: u32_at(0x40)?,
            dexterity: u32_at(0x44)?,
            intelligence: u32_at(0x48)?,
            faith: u32_at(0x4C)?,
            arcane: u32_at(0x50)?,
        },
        hp: pool(0x08)?,
        fp: pool(0x14)?,
        stamina: pool(0x24)?,
        runes_held: u32_at(0x64)?,
        runes_memory: u32_at(0x68)?,
        reached_max_runes_memory: u8_at(0x101)? != 0,
        scadutree_blessing: u8_at(0xF4)?,
        revered_spirit_ash_blessing: u8_at(0xF5)?,
        crimson_flask_charges: u8_at(0xF9)?,
        cerulean_flask_charges: u8_at(0xFA)?,
        memory_stones: u8_at(0xBD)?,
        talisman_pouches: u8_at(0xBE)?,
        summon_spirit_level: u8_at(0xBF)?,
        great_rune_active: u8_at(0xF7)? != 0,
        chr_type: u32_at(0x90)?,
        sp_effects: head.sp_effects.iter().map(|&(id, _)| id).collect(),
    })
}

fn online(pgd: &[u8], head: &Head) -> Option<Online> {
    let u8_at = |offset: usize| pgd.get(offset).copied();
    let password_set = |at: usize| pgd.get(at..at + 2).is_some_and(|unit| unit != [0, 0]);
    Some(Online {
        summon_count: u32_le(pgd, 0xC0)?,
        coop_success_count: u32_le(pgd, 0xC4)?,
        invasion_success_count: u32_le(pgd, 0xE8)?,
        solo_breakin_point: u32_le(pgd, 0xEC)?,
        invaders_killed: u32_le(pgd, 0xF0)?,
        furled_finger_active: u8_at(0xD8)? != 0,
        matchmaking_weapon_level: u8_at(0xDA)?,
        white_cipher_ring: u8_at(0xDB)? != 0,
        blue_cipher_ring: u8_at(0xDC)? != 0,
        multiplay_role: u8_at(0xDD)?,
        in_online_session: head.in_online_session != 0,
        not_alone: head.not_alone != 0,
        character_type: head.character_type_online,
        post_map_load_chr_type: head.post_map_load_chr_type,
        multiplayer_password_set: password_set(0x110),
        group_passwords_set: (0..5)
            .filter(|&group| password_set(0x122 + group * 0x12))
            .count() as u8,
    })
}

// ---------------------------------------------------------------- integrity

const HASH_FIELDS: [(usize, &str); 10] = [
    (0, "level"),
    (1, "attributes"),
    (2, "class"),
    (3, "vow_type"),
    (5, "runes_held"),
    (6, "runes_memory"),
    (7, "weapons"),
    (8, "armor_and_talismans"),
    (9, "quick_items"),
    (10, "spells"),
];

fn hash_check(head: &Head, stored: &[u8]) -> HashCheck {
    let mut mismatched = Vec::new();
    let mut unwritten = Vec::new();
    let mut checked = 0;
    for (index, name) in HASH_FIELDS {
        let Some(stored) = u32_le(stored, index * 4) else {
            continue;
        };
        if stored == 0 {
            unwritten.push(name);
            continue;
        }
        checked += 1;
        if player_hash(head, index) != Some(stored) {
            mismatched.push(name);
        }
    }
    HashCheck {
        valid: mismatched.is_empty() && checked > 0,
        checked,
        mismatched,
        unwritten,
    }
}

/// Lo starts at 1 and adds every byte, hi adds lo after every byte; both mod 65521, then
/// `(lo | hi << 16) * 2`.
fn adler(bytes: &[u8]) -> u32 {
    let (mut lo, mut hi) = (1u32, 0u32);
    for &byte in bytes {
        lo = lo.wrapping_add(u32::from(byte));
        hi = hi.wrapping_add(lo);
    }
    ((lo % 0xFFF1) | ((hi % 0xFFF1) << 16)).wrapping_mul(2)
}

fn adler_u32s(values: impl IntoIterator<Item = u32>) -> u32 {
    let bytes: Vec<u8> = values.into_iter().flat_map(u32::to_le_bytes).collect();
    adler(&bytes)
}

fn player_hash(head: &Head, index: usize) -> Option<u32> {
    let pgd = head.pgd;
    let ids = |slots: &[usize]| -> Option<Vec<u32>> {
        slots
            .iter()
            .map(|&slot| u32_le(head.item_ids, slot * 4))
            .collect()
    };
    Some(match index {
        0 => adler(pgd.get(0x60..0x64)?),
        1 => adler(&[pgd.get(0x34..0x54)?, pgd.get(0x5C..0x60)?].concat()),
        2 => adler_u32s([u32::from(*pgd.get(0xB7)?)]),
        3 => adler(pgd.get(0xB8..0xB9)?),
        5 => adler(pgd.get(0x64..0x68)?),
        6 => adler(pgd.get(0x68..0x6C)?),
        7 => adler_u32s(ids(&[0, 2, 4, 1, 3, 5, 6, 8, 7, 9])?),
        8 => adler_u32s(ids(&[12, 13, 14, 15, 17, 18, 19, 20, 21])?),
        9 => {
            let values: Option<Vec<u32>> = (0..16)
                .map(|slot| u32_le(head.armaments_and_items, (22 + slot) * 4))
                .map(|id| {
                    id.map(|id| {
                        let base = id & 0x0FFF_FFFF;
                        if id & 0xF000_0000 == 0x4000_0000 && base != 0x0FFF_FFFF {
                            base
                        } else {
                            EMPTY
                        }
                    })
                })
                .collect();
            adler_u32s(values?)
        }
        10 => {
            let spells: Option<Vec<u32>> =
                (0..14).map(|slot| u32_le(head.spells, slot * 8)).collect();
            adler_u32s(spells?)
        }
        _ => return None,
    })
}

// ---------------------------------------------------------------- progress

struct Flags<'a>(&'a [u8]);

impl Flags<'_> {
    /// Event flag `id`: block `id / 1000` sits at its tree position times 125 bytes; bits run
    /// from the high bit down.
    fn get(&self, id: u32) -> bool {
        let block = id / 1000;
        let Ok(found) = tables::FLAG_BLOCKS.binary_search_by_key(&block, |&(block, _)| block)
        else {
            return false;
        };
        let Some(&(_, position)) = tables::FLAG_BLOCKS.get(found) else {
            return false;
        };
        let index = (id % 1000) as usize;
        let at = usize::from(position) * 125 + index / 8;
        self.0
            .get(at)
            .is_some_and(|byte| (byte >> (7 - index % 8)) & 1 == 1)
    }

    fn named(&self, names: &[(u32, &'static str)]) -> Vec<&'static str> {
        names
            .iter()
            .filter(|&&(id, _)| self.get(id))
            .map(|&(_, name)| name)
            .collect()
    }

    fn counted<T: Serialize + Copy>(
        &self,
        rows: impl Iterator<Item = (u32, bool, T)>,
        keep_ids: bool,
    ) -> Counted<T> {
        let mut counted = Counted {
            found: 0,
            total: 0,
            base_found: 0,
            base_total: 0,
            dlc_found: 0,
            dlc_total: 0,
            ids: Vec::new(),
        };
        for (flag, dlc, id) in rows {
            let found = self.get(flag);
            counted.total += 1;
            counted.found += u32::from(found);
            if dlc {
                counted.dlc_total += 1;
                counted.dlc_found += u32::from(found);
            } else {
                counted.base_total += 1;
                counted.base_found += u32::from(found);
            }
            if found && keep_ids {
                counted.ids.push(id);
            }
        }
        counted
    }
}

const STORY: &[(u32, &str)] = &[
    (102, "reached_limgrave"),
    (104, "reached_roundtable_hold"),
    (108, "received_frenzied_flame"),
    (110, "reached_forge_of_the_giants"),
    (114, "ranni_quest_ending"),
    (116, "frenzied_flame_nullified"),
    (118, "erdtree_on_fire"),
    (120, "watched_ending"),
    (130, "arrived_stormveil_castle"),
    (131, "arrived_castle_morne"),
    (132, "arrived_raya_lucaria"),
    (133, "arrived_ruin_strewn_precipice"),
    (134, "arrived_volcano_manor"),
    (136, "arrived_leyndell"),
    (137, "arrived_subterranean_shunning_grounds"),
    (138, "arrived_haligtree"),
];

const WORLD_EVENTS: &[(u32, &str)] = &[
    (300, "erdtree_burnt"),
    (310, "green_meteorite"),
    (311, "snowfield_meteorite"),
    (312, "plain_meteorite"),
    (320, "carian_study_hall_inverted"),
];

const UNLOCKS: &[(u32, &str)] = &[
    (60000, "sacred_flasks"),
    (60020, "flask_of_wondrous_physick"),
    (60100, "spectral_steed_whistle"),
    (60110, "spirit_calling_bell"),
    (60120, "crafting_kit"),
    (60140, "tailoring_tools"),
    (60150, "golden_tailoring_tools"),
    (60210, "tarnished_wizened_finger"),
    (60220, "tarnished_furled_finger"),
    (60230, "small_golden_effigy"),
    (60240, "duelists_furled_finger"),
    (60250, "small_red_effigy"),
    (60260, "recusant_finger"),
    (60270, "bloody_finger"),
    (60280, "white_cipher_ring"),
    (60290, "blue_cipher_ring"),
    (60300, "taunters_tongue"),
    (60310, "finger_severer"),
];

const GREAT_RUNE_FLAGS: [&str; 7] = [
    "godrick", "radahn", "morgott", "rykard", "mohg", "malenia", "unborn",
];

const COLOSSEUMS: &[(u32, &str)] = &[(60350, "caelid"), (60360, "limgrave"), (60370, "royal")];

/// Whetblade affinity unlocks (65600 + affinity * 10).
const AFFINITY_FLAGS: &[(u32, &str)] = &[
    (65610, "heavy"),
    (65620, "keen"),
    (65630, "quality"),
    (65640, "fire"),
    (65650, "flame_art"),
    (65660, "lightning"),
    (65670, "sacred"),
    (65680, "magic"),
    (65690, "cold"),
    (65700, "poison"),
    (65710, "blood"),
    (65720, "occult"),
];

fn progress(head: &Head, flags: &Flags, tail: Option<&Tail>) -> Progress {
    let great_runes = GreatRunes {
        acquired: (0..=7u32)
            .rev()
            .find(|&count| flags.get(180 + count))
            .unwrap_or(0) as u8,
        restored: (0..=7u32)
            .rev()
            .find(|&count| flags.get(160 + count))
            .unwrap_or(0) as u8,
        acquired_ids: (0..7u32)
            .filter(|&rune| flags.get(171 + rune))
            .filter_map(|rune| GREAT_RUNE_FLAGS.get(rune as usize).copied())
            .collect(),
        restored_ids: (0..7u32)
            .filter(|&rune| flags.get(191 + rune))
            .filter_map(|rune| GREAT_RUNE_FLAGS.get(rune as usize).copied())
            .collect(),
    };
    let activities = tail
        .and_then(|tail| tail.ps5_activity.get(..7))
        .filter(|cards| cards.iter().all(|&state| state <= 2))
        .map(<[u8]>::to_vec);
    Progress {
        ng_cycle: head.clear_count,
        lap_flag: (0..=8).rev().find(|&lap| flags.get(50 + lap)),
        deaths: head.deaths,
        story: flags.named(STORY),
        world_events: flags.named(WORLD_EVENTS),
        unlocks: flags.named(UNLOCKS),
        great_runes,
        bosses: flags.counted(
            tables::BOSSES
                .iter()
                .map(|&(flag, id, dlc)| (flag, dlc, id)),
            true,
        ),
        remembrance_bosses: flags.counted(
            items::REMEMBRANCES
                .iter()
                .map(|&(_, id, flag, dlc)| (flag, dlc, id)),
            true,
        ),
        graces: flags.counted(
            tables::GRACES
                .iter()
                .map(|&(flag, dlc)| (flag, dlc, grace(flag))),
            true,
        ),
        map_fragments: flags.counted(
            items::MAP_FRAGMENTS
                .iter()
                .map(|&(flag, _, id, dlc)| (flag, dlc, id)),
            true,
        ),
        places_discovered: flags.counted(
            tables::PLACE_NAMES
                .iter()
                .map(|&(flag, dlc)| (flag, dlc, named(names::places(), flag))),
            true,
        ),
        cookbooks: flags.counted(
            tables::COOKBOOKS
                .iter()
                .map(|&(flag, dlc)| (flag, dlc, named(names::cookbooks(), flag))),
            true,
        ),
        summoning_pools: flags.counted(
            tables::SUMMONING_POOLS
                .iter()
                .map(|&(flag, dlc)| (flag, dlc, named(names::summoning_pools(), flag))),
            true,
        ),
        colosseums: flags.named(COLOSSEUMS),
        affinities_unlocked: flags.named(AFFINITY_FLAGS),
        bosses_any_cycle: flags.counted(
            tables::BOSSES_ANY_CYCLE
                .iter()
                .map(|&(flag, id, dlc)| (flag, dlc, id)),
            true,
        ),
        ashes_of_war: flags.counted(
            items::ash_of_war_flags()
                .map(|(flag, dlc)| (flag, dlc, named(names::ashes_of_war(), flag))),
            true,
        ),
        crystal_tears: flags.counted(
            items::crystal_tear_flags()
                .map(|(flag, dlc)| (flag, dlc, named(names::crystal_tears(), flag))),
            true,
        ),
        bell_bearings: flags.counted(
            items::bell_bearing_flags()
                .map(|(flag, dlc)| (flag, dlc, named(names::bell_bearings(), flag))),
            true,
        ),
        npcs: npcs(flags),
        pots: pots(flags),
        legendary: legendary(head.trophy),
        items_discovered: items_discovered(head),
        activities,
        tutorials_seen: head.tutorial_count,
    }
}

fn pots(flags: &Flags) -> Pots {
    let count =
        |ids: &mut dyn Iterator<Item = u32>| ids.filter(|&flag| flags.get(flag)).count() as u32;
    // Kale's stock is a two-bit counter of pots sold; both bits set is all three.
    let kale = match (flags.get(items::KALE_POTS), flags.get(items::KALE_POTS + 1)) {
        (true, true) => 3,
        (false, false) => 0,
        _ => 1,
    };
    Pots {
        cracked_pots: count(&mut items::CRACKED_POT_FLAGS.into_iter()) + kale,
        ritual_pots: count(&mut items::RITUAL_POT_FLAGS.step_by(10)),
        perfume_bottles: count(&mut items::PERFUME_BOTTLE_FLAGS.step_by(10)),
        hefty_cracked_pots: count(&mut items::HEFTY_POT_FLAGS.step_by(10)),
    }
}

/// Life states by flag offset from the NPC's block base.
const NPC_STATES: [&str; 5] = ["alive", "hostile", "hostile_permanent", "dead", "other"];
/// Quest location flags follow the life state: base+5..=base+17.
const NPC_PHASES: u8 = 13;

fn npcs(flags: &Flags) -> Vec<Npc> {
    let mut list: Vec<Npc> = names::NPCS
        .iter()
        .map(|&(id, name, base, dlc, vanish)| Npc {
            id,
            name,
            state: NPC_STATES
                .iter()
                .zip(base..)
                .find(|&(_, flag)| flags.get(flag))
                .map_or("unset", |(&state, _)| state),
            phase: (0..NPC_PHASES)
                .rev()
                .find(|&phase| flags.get(base + 5 + u32::from(phase))),
            vanished: (!vanish.is_empty()).then(|| vanish.iter().any(|&flag| flags.get(flag))),
            dlc,
        })
        .collect();
    let (id, name, defeated) = names::ENSHA;
    list.push(Npc {
        id,
        name,
        state: if flags.get(defeated) { "dead" } else { "alive" },
        phase: None,
        vanished: None,
        dlc: false,
    });
    list
}

fn legendary(trophy: &[u8]) -> Legendary {
    let bits = |from: usize, to: usize, first: u32, count: u32| -> u32 {
        let set = trophy.get(from..to).unwrap_or(&[]);
        (first..first + count)
            .filter(|&bit| {
                set.get((bit / 8) as usize)
                    .is_some_and(|byte| byte >> (bit % 8) & 1 == 1)
            })
            .count() as u32
    };
    Legendary {
        armaments: bits(0x04, 0x14, 0, 9),
        spells: bits(0x14, 0x24, 0, 7),
        ashen_remains: bits(0x14, 0x24, 7, 6),
        talismans: bits(0x24, 0x34, 0, 8),
    }
}

fn items_discovered(head: &Head) -> ItemsDiscovered {
    let mut found = ItemsDiscovered {
        total: 0,
        weapons: 0,
        armor: 0,
        talismans: 0,
        goods: 0,
        ashes_of_war: 0,
    };
    let records = &head.item_history;
    let count = usize::try_from(head.item_history_count).unwrap_or(0);
    // Slots from older game versions keep 16-byte records; newer ones 8-byte records. Each
    // live record has `acquired == 1` and the live run is sorted, which tells them apart.
    let live = |stride: usize| -> Option<Vec<u32>> {
        let mut ids = Vec::new();
        for index in 0..count {
            let at = index.checked_mul(stride)?;
            let id = u32_le(records, at)?;
            if records.get(at + 4) != Some(&1) || ids.last().is_some_and(|&last| last > id) {
                return None;
            }
            ids.push(id);
        }
        Some(ids)
    };
    let Some(ids) = live(8).or_else(|| live(16)) else {
        return found;
    };
    for id in ids {
        found.total += 1;
        match id >> 28 {
            0x0 => found.weapons += 1,
            0x1 => found.armor += 1,
            0x2 => found.talismans += 1,
            0x4 => found.goods += 1,
            0x8 => found.ashes_of_war += 1,
            _ => {}
        }
    }
    found
}

// ---------------------------------------------------------------- items

struct Gaitems<'a> {
    sorted: Vec<&'a slot::Gaitem>,
}

impl<'a> Gaitems<'a> {
    fn new(gaitems: &'a [slot::Gaitem]) -> Self {
        let mut sorted: Vec<&slot::Gaitem> = gaitems.iter().collect();
        sorted.sort_by_key(|gaitem| gaitem.handle);
        Self { sorted }
    }

    fn get(&self, handle: u32) -> Option<&'a slot::Gaitem> {
        self.sorted
            .binary_search_by_key(&handle, |gaitem| gaitem.handle)
            .ok()
            .and_then(|index| self.sorted.get(index).copied())
    }
}

/// The Ash of War gem fitted to a weapon gaitem, as a gem item id.
fn gem_of(gaitem: &slot::Gaitem, gaitems: &Gaitems) -> Option<u32> {
    gaitem
        .gem_handle
        .filter(|&gem| gem != 0 && gem != EMPTY)
        .and_then(|gem| gaitems.get(gem))
        .map(|gem| gem.item_id & 0x0FFF_FFFF)
}

enum Entry {
    Weapon(Weapon),
    Armor(u32),
    Talisman(u32),
    Goods(u32),
    AshOfWar(u32),
}

fn classify(handle: u32, quantity: u32, gaitems: &Gaitems, namer: Namer) -> Option<Entry> {
    let low = handle & 0x0FFF_FFFF;
    Some(match handle >> 28 {
        0x8 => {
            let gaitem = gaitems.get(handle)?;
            let armament = namer.armament(gaitem.item_id, gem_of(gaitem, gaitems));
            Entry::Weapon(Weapon {
                id: armament.id,
                base_id: armament.base_id,
                name: armament.name,
                affinity: armament.affinity,
                level: armament.level,
                quantity,
                ash_of_war: armament.ash_of_war,
            })
        }
        0x9 => Entry::Armor(gaitems.get(handle)?.item_id & 0x0FFF_FFFF),
        0xA => Entry::Talisman(low),
        0xB => Entry::Goods(low),
        0xC => Entry::AshOfWar(gaitems.get(handle)?.item_id & 0x0FFF_FFFF),
        _ => return None,
    })
}

fn inventory(raw: &slot::Inventory, gaitems: &Gaitems, namer: Namer) -> InventoryDoc {
    let mut doc = InventoryDoc {
        common_count: raw.common_count,
        key_count: raw.key_count,
        acquisition_counter: raw.next_acquisition,
        equip_index_counter: raw.next_equip_index,
        weapons: Vec::new(),
        armor: Vec::new(),
        talismans: Vec::new(),
        ashes_of_war: Vec::new(),
        goods: Vec::new(),
        key_items: Vec::new(),
    };
    for (list, key) in [(&raw.common, false), (&raw.key, true)] {
        for item in list {
            match classify(item.handle, item.quantity, gaitems, namer) {
                Some(Entry::Weapon(weapon)) => doc.weapons.push(weapon),
                Some(Entry::Armor(id)) => doc.armor.push(namer.item(names::armor(), id)),
                Some(Entry::Talisman(id)) => doc.talismans.push(namer.item(names::talismans(), id)),
                Some(Entry::AshOfWar(id)) => doc.ashes_of_war.push(namer.item(names::gems(), id)),
                Some(Entry::Goods(id)) => {
                    let stack = Stack {
                        id,
                        name: namer.goods(id),
                        quantity: item.quantity,
                        level: items::spirit_ash(id).map(|(_, level)| level),
                    };
                    if key {
                        doc.key_items.push(stack);
                    } else {
                        doc.goods.push(stack);
                    }
                }
                None => {}
            }
        }
    }
    doc
}

fn resources(head: &Head, gaitems: &Gaitems, convergence: bool) -> Resources {
    let mut res = Resources {
        golden_seeds: 0,
        sacred_tears: 0,
        scadutree_fragments: 0,
        revered_spirit_ashes: 0,
        larval_tears: 0,
        stonesword_keys: 0,
        rune_arcs: 0,
        dragon_hearts: 0,
        lost_ashes_of_war: 0,
        deathroot: 0,
        memory_stones: 0,
        talisman_pouches: 0,
        crimson_flask_level: None,
        cerulean_flask_level: None,
        wondrous_physick: false,
        great_runes: Vec::new(),
        remembrances: Vec::new(),
        map_fragments: 0,
        spells: 0,
        spirit_ashes: 0,
        max_spirit_ash_level: 0,
        crystal_tears: 0,
        weapons: 0,
        max_weapon_level: 0,
        max_somber_weapon_level: 0,
        armor: 0,
        talismans: 0,
        ashes_of_war: 0,
        invalid_weapons: 0,
        cut_content_items: 0,
        duplicate_goods: 0,
    };
    for inventory in [&head.held, &head.storage] {
        let mut seen_goods: Vec<u32> = Vec::new();
        for item in inventory.common.iter().chain(&inventory.key) {
            // Names are not needed for the counts.
            let no_names = Namer { items: false };
            let Some(classified) = classify(item.handle, item.quantity, gaitems, no_names) else {
                continue;
            };
            let quantity = item.quantity;
            match classified {
                Entry::Weapon(weapon) => {
                    res.weapons += 1;
                    // Convergence has its own weapon table; only vanilla ids are known.
                    let reinforce = if convergence {
                        None
                    } else {
                        items::reinforce(weapon.base_id)
                    };
                    match reinforce {
                        Some(Reinforce::Standard) if weapon.level <= 25 => {
                            res.max_weapon_level = res.max_weapon_level.max(weapon.level);
                        }
                        Some(Reinforce::Somber) if weapon.level <= 10 => {
                            res.max_somber_weapon_level =
                                res.max_somber_weapon_level.max(weapon.level);
                        }
                        Some(Reinforce::None) if weapon.level == 0 => {}
                        None if convergence => {}
                        _ => res.invalid_weapons += 1,
                    }
                }
                Entry::Armor(id) => {
                    res.armor += 1;
                    res.cut_content_items += u32::from(items::CUT_ARMOR.contains(&id));
                }
                Entry::Talisman(id) => {
                    res.talismans += 1;
                    res.cut_content_items += u32::from(items::CUT_TALISMANS.contains(&id));
                }
                Entry::AshOfWar(_) => res.ashes_of_war += 1,
                Entry::Goods(id) => {
                    if seen_goods.contains(&id) {
                        res.duplicate_goods += 1;
                    } else {
                        seen_goods.push(id);
                    }
                    goods(&mut res, id, quantity);
                }
            }
        }
    }
    res
}

fn goods(res: &mut Resources, id: u32, quantity: u32) {
    let add = |counter: &mut u32| *counter = counter.saturating_add(quantity);
    match id {
        items::GOLDEN_SEED => add(&mut res.golden_seeds),
        items::SACRED_TEAR => add(&mut res.sacred_tears),
        items::SCADUTREE_FRAGMENT => add(&mut res.scadutree_fragments),
        items::REVERED_SPIRIT_ASH => add(&mut res.revered_spirit_ashes),
        items::LARVAL_TEAR => add(&mut res.larval_tears),
        items::STONESWORD_KEY => add(&mut res.stonesword_keys),
        items::RUNE_ARC => add(&mut res.rune_arcs),
        items::DRAGON_HEART => add(&mut res.dragon_hearts),
        items::LOST_ASHES_OF_WAR => add(&mut res.lost_ashes_of_war),
        items::DEATHROOT => add(&mut res.deathroot),
        items::MEMORY_STONE => add(&mut res.memory_stones),
        items::TALISMAN_POUCH => add(&mut res.talisman_pouches),
        _ => {}
    }
    if items::WONDROUS_PHYSICK.contains(&id) {
        res.wondrous_physick = true;
    }
    if let Some((crimson, level)) = items::flask(id) {
        let slot = if crimson {
            &mut res.crimson_flask_level
        } else {
            &mut res.cerulean_flask_level
        };
        *slot = Some(slot.map_or(level, |known| known.max(level)));
    }
    if let Some(&(_, _, name)) = items::GREAT_RUNES
        .iter()
        .find(|&&(restored, unpowered, _)| id == restored || id == unpowered)
        && !res.great_runes.contains(&name)
    {
        res.great_runes.push(name);
    }
    if let Some(&(_, name, _, _)) = items::REMEMBRANCES.iter().find(|&&(goods, ..)| goods == id) {
        res.remembrances.push(name);
    }
    if items::MAP_FRAGMENTS
        .iter()
        .any(|&(_, goods, ..)| goods == id)
    {
        res.map_fragments += 1;
    }
    if items::is_spell(id) {
        res.spells += 1;
    }
    if items::is_crystal_tear(id) {
        res.crystal_tears += 1;
    }
    if let Some((_, level)) = items::spirit_ash(id) {
        res.spirit_ashes += 1;
        res.max_spirit_ash_level = res.max_spirit_ash_level.max(level);
    }
}

// ---------------------------------------------------------------- equipment and world

fn slot_value(value: u32) -> Option<u32> {
    (value != EMPTY && value != 0).then_some(value)
}

fn equipment(head: &Head, gaitems: &Gaitems, namer: Namer) -> Option<Equipment> {
    let id = |slot: usize| u32_le(head.item_ids, slot * 4).and_then(slot_value);
    let named = |table, slots: &[usize]| {
        slots
            .iter()
            .map(|&slot| id(slot).map(|id| namer.item(table, id)))
            .collect::<Vec<_>>()
    };
    // The handle in the same slot leads to the weapon's gaitem and its Ash of War; it is used
    // only when that gaitem holds the equipped id.
    let hands = |slots: &[usize]| {
        slots
            .iter()
            .map(|&slot| {
                let id = id(slot)?;
                let gem = u32_le(head.item_handles, slot * 4)
                    .and_then(|handle| gaitems.get(handle))
                    .filter(|gaitem| gaitem.item_id == id)
                    .and_then(|gaitem| gem_of(gaitem, gaitems));
                Some(namer.armament(id, gem))
            })
            .collect::<Vec<_>>()
    };
    let goods = |bytes: &[u8], at: usize| {
        u32_le(bytes, at)
            .and_then(slot_value)
            .map(|handle| namer.goods_item(handle & 0x0FFF_FFFF))
    };
    Some(Equipment {
        arm_style: u32_le(head.arm_style, 0)?,
        active_left: u32_le(head.arm_style, 4)?,
        active_right: u32_le(head.arm_style, 8)?,
        left_hand: hands(&[0, 2, 4]),
        right_hand: hands(&[1, 3, 5]),
        arrows: named(names::weapons(), &[6, 8]),
        bolts: named(names::weapons(), &[7, 9]),
        head: id(12).map(|id| namer.item(names::armor(), id)),
        chest: id(13).map(|id| namer.item(names::armor(), id)),
        arms: id(14).map(|id| namer.item(names::armor(), id)),
        legs: id(15).map(|id| namer.item(names::armor(), id)),
        talismans: named(names::talismans(), &[17, 18, 19, 20, 21]),
        quick_items: (0..10)
            .map(|slot| goods(head.equipped_items, slot * 8))
            .collect(),
        pouch: (0..6)
            .map(|slot| goods(head.equipped_items, 0x54 + slot * 8))
            .collect(),
        great_rune: goods(head.equipped_items, 0x84),
        spells: (0..14).map(|slot| goods(head.spells, slot * 8)).collect(),
        physick_tears: (0..2).map(|slot| goods(head.physics, slot * 4)).collect(),
        gestures: (0..6)
            .map(|slot| {
                let id = u32_le(head.gestures_equipped, slot * 4).and_then(slot_value)?;
                Some(gesture(id))
            })
            .collect(),
        acquired_projectiles: head
            .projectiles
            .iter()
            .map(|&(id, _)| Named {
                id,
                name: if id >> 28 == 0x4 {
                    namer.goods(id & 0x0FFF_FFFF)
                } else {
                    namer.weapon(id)
                },
            })
            .collect(),
    })
}

/// Torrent looks by flag offset from 6700; the regalia flags (60101-60103) unlock the last three.
const TORRENT_LOOKS: [&str; 4] = [
    "original",
    "tree_sentinel",
    "carian_silver",
    "funereal_night",
];

fn world(head: &Head, tail: Option<&Tail>, flags: &Flags, convergence: bool) -> World {
    let coords = tail.map(|tail| tail.coords);
    let map_id = coords
        .and_then(|coords| coords.get(12..16)?.try_into().ok())
        .unwrap_or(head.map_id);
    let horse_map: [u8; 4] = head
        .horse
        .get(12..16)
        .and_then(|bytes| bytes.try_into().ok())
        .unwrap_or_default();
    let (map_markers, beacons) = markers(head.menu);
    let geom = tail.and_then(|tail| geom_records(tail.world_geom2));
    World {
        map_id: map_name(map_id),
        location: maps_location(map_id).map(slug),
        realm_of_shadow: matches!(map_id[3], 20..=29 | 61),
        position: coords.and_then(|coords| {
            Some([f32_le(coords, 0)?, f32_le(coords, 4)?, f32_le(coords, 8)?])
                .filter(|point| point.iter().all(|value| value.is_finite()))
        }),
        last_rested_grace: head.last_rested_grace,
        // Convergence moves graces, so only vanilla entity ids are known.
        last_grace: head
            .last_rested_grace
            .checked_sub(1000)
            .filter(|_| !convergence)
            .and_then(|entity| {
                let found = names::grace_entities()
                    .binary_search_by_key(&entity, |&(entity, _)| entity)
                    .ok()?;
                names::grace_entities().get(found)
            })
            .map(|&(_, flag)| grace(flag)),
        spawn_point_entity_id: tail.map(|tail| tail.spawn_point),
        time_of_day: tail.and_then(|tail| {
            Some(TimeOfDay {
                hour: u32_le(tail.time, 0)?,
                minute: u32_le(tail.time, 4)?,
                second: u32_le(tail.time, 8)?,
            })
        }),
        weather: tail.and_then(|tail| {
            Some(Weather {
                area_id: u16_le(tail.weather, 0)?,
                kind: u16_le(tail.weather, 2)?,
                timer: u32_le(tail.weather, 4)?,
            })
        }),
        torrent: Torrent {
            hp: i32_le(head.horse, 0x20).unwrap_or(0),
            state: u32_le(head.horse, 0x24).unwrap_or(0),
            map_id: (horse_map != [0xFF; 4]).then(|| map_name(horse_map)),
            appearance: TORRENT_LOOKS
                .iter()
                .zip(6700..)
                .find(|&(_, flag)| flags.get(flag))
                .map(|(&look, _)| look),
            regalia: TORRENT_LOOKS
                .iter()
                .skip(1)
                .zip(60101..)
                .filter(|&(_, flag)| flags.get(flag))
                .map(|(&look, _)| look)
                .collect(),
        },
        bloodstain: (head.has_bloodstain == 1)
            .then(|| {
                let runes = i32_le(head.bloodstain, 0x34)?;
                let map: [u8; 4] = head.bloodstain.get(0x38..0x3C)?.try_into().ok()?;
                (runes > 0).then(|| Bloodstain {
                    runes,
                    map_id: map_name(map),
                })
            })
            .flatten(),
        unlocked_regions: head
            .regions
            .iter()
            .map(|&id| named(names::regions(), id))
            .collect(),
        gestures_unlocked: (0..64)
            .filter_map(|slot| u32_le(head.gestures, slot * 4))
            .filter(|&id| id < EMPTY - 1)
            .map(|id| gesture(id | 1))
            .collect(),
        permanent_pickups: geom.map(|(_, entries)| entries),
        maps_visited: geom.map(|(maps, _)| maps),
        map_markers,
        beacons,
    }
}

/// WorldGeomMan2: `"FOEG"`, a version, then per map `map id, size (16 + 8n), n, u32` and n
/// 8-byte entries, ended by a map id of 0xFFFFFFFF. Returns (maps, entries).
fn geom_records(data: &[u8]) -> Option<(u32, u32)> {
    if data.get(..4)? != b"FOEG" {
        return None;
    }
    let (mut maps, mut entries) = (0u32, 0u32);
    let mut at = 8;
    while at + 16 <= data.len() {
        let map = u32_le(data, at)?;
        if map == EMPTY {
            return Some((maps, entries));
        }
        let size = u32_le(data, at + 4)? as usize;
        let count = u32_le(data, at + 8)?;
        if Some(size)
            != (count as usize)
                .checked_mul(8)
                .and_then(|len| len.checked_add(16))
        {
            return None;
        }
        maps += 1;
        entries = entries.saturating_add(count);
        at = at.checked_add(size)?;
    }
    None
}

/// Map markers and beacons placed on the world map (menu chunk layout version 2).
fn markers(menu: &[u8]) -> (Option<u32>, Option<u32>) {
    const BEACONS: usize = 0x108;
    const MARKERS: usize = 0x1A8;
    const RECORD: usize = 16;
    if u16_le(menu, 0) != Some(1) || u16_le(menu, 2) != Some(2) {
        return (None, None);
    }
    let used = |start: usize, count: usize| -> Option<u32> {
        let mut used = 0;
        for index in 0..count {
            used += u32::from(i32_le(menu, start + index * RECORD)? != -1);
        }
        Some(used)
    };
    (used(MARKERS, 100), used(BEACONS, 10))
}

fn dlc(bytes: &[u8], flags: &Flags) -> Option<Dlc> {
    Some(Dlc {
        preorder_the_ring: *bytes.first()? != 0,
        shadow_of_the_erdtree: *bytes.get(1)? != 0,
        preorder_ring_of_miquella: *bytes.get(2)? != 0,
        tarnished_pack: *bytes.get(3)? != 0,
        unused_nonzero: bytes.get(4..)?.iter().any(|&byte| byte != 0),
        realm_of_shadow_map: flags.get(62002),
    })
}

// ---------------------------------------------------------------- names

fn lookup(table: &'static [(u32, &'static str)], id: u32) -> Option<&'static str> {
    let found = table.binary_search_by_key(&id, |&(id, _)| id).ok()?;
    table.get(found).map(|&(_, name)| name)
}

fn named(table: &'static [(u32, &'static str)], id: u32) -> Named {
    Named {
        id,
        name: lookup(table, id),
    }
}

fn grace(flag: u32) -> Grace {
    let row = names::graces()
        .binary_search_by_key(&flag, |&(flag, ..)| flag)
        .ok()
        .and_then(|found| names::graces().get(found));
    Grace {
        id: flag,
        name: row.map(|&(_, name, _)| name),
        region: row.map(|&(.., region)| region),
    }
}

/// Gestures are odd in the unlocked list and even when equipped; the table keys the odd id.
fn gesture(id: u32) -> Named {
    Named {
        id,
        name: lookup(names::gestures(), id | 1),
    }
}

/// Item names; off for Convergence, whose item ids are its own.
#[derive(Clone, Copy)]
struct Namer {
    items: bool,
}

impl Namer {
    fn name(self, table: &'static [(u32, &'static str)], id: u32) -> Option<&'static str> {
        if self.items { lookup(table, id) } else { None }
    }

    fn item(self, table: &'static [(u32, &'static str)], id: u32) -> Item {
        Item {
            id,
            name: self.name(table, id),
        }
    }

    /// Weapon ids are base + affinity * 100 + level; the table names the base.
    fn weapon(self, id: u32) -> Option<&'static str> {
        self.name(names::weapons(), id - id % 10_000)
    }

    /// Spirit ashes are named by their +0 id.
    fn goods(self, id: u32) -> Option<&'static str> {
        let key = items::spirit_ash(id).map_or(id, |(base, _)| base);
        self.name(names::goods(), key)
    }

    fn goods_item(self, id: u32) -> Item {
        Item {
            id,
            name: self.goods(id),
        }
    }

    fn armament(self, id: u32, gem: Option<u32>) -> Armament {
        Armament {
            id,
            base_id: id - id % 10_000,
            name: self.weapon(id),
            affinity: items::AFFINITIES
                .get(((id % 10_000) / 100) as usize)
                .copied(),
            level: id % 100,
            ash_of_war: gem.map(|gem| self.item(names::gems(), gem)),
        }
    }
}

fn map_name(map: [u8; 4]) -> String {
    let [d, c, b, a] = map;
    format!("m{a:02}_{b:02}_{c:02}_{d:02}")
}

/// Location name for a map id stored as `[DD, CC, BB, AA]` (`mAA_BB_CC_DD`).
fn maps_location(map: [u8; 4]) -> Option<&'static str> {
    const OPEN_WORLDS: [(u8, &str); 2] = [(60, "The Lands Between"), (61, "Realm of Shadow")];
    let [tile, y, x, area] = map;
    match OPEN_WORLDS.iter().find(|&&(world, _)| world == area) {
        Some(&(_, world)) => {
            let region = maps::TILES
                .binary_search_by(|&(a, tx, ty, _)| (a, tx, ty).cmp(&(area, x, y)))
                .ok()
                .filter(|_| tile == 0)
                .and_then(|index| maps::TILES.get(index))
                .and_then(|&(.., region)| maps::REGIONS.get(usize::from(region)).copied());
            Some(region.unwrap_or(world))
        }
        None => maps::DUNGEONS
            .binary_search_by(|&(a, block, _)| (a, block).cmp(&(area, x)))
            .ok()
            .and_then(|index| maps::DUNGEONS.get(index))
            .map(|&(.., name)| name),
    }
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch != '\'' && !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_owned()
}

fn utf16_name(bytes: &[u8]) -> Option<String> {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|unit| u16::from_le_bytes(*unit))
        .take_while(|&unit| unit != 0)
        .collect();
    let name = String::from_utf16_lossy(&units).trim().to_owned();
    (!name.is_empty()).then_some(name)
}

// ---------------------------------------------------------------- schema bounds

#[cfg(feature = "schemas")]
use schemars::{Schema, SchemaGenerator, json_schema};
#[cfg(feature = "schemas")]
use serde_json::{Value, json};

#[cfg(feature = "schemas")]
fn names_enum(names: impl IntoIterator<Item = impl Into<String>>) -> Schema {
    let names: Vec<String> = names.into_iter().map(Into::into).collect();
    json_schema!({ "type": "string", "enum": names })
}

#[cfg(feature = "schemas")]
/// Each name at most once, so the list is bounded by the table it comes from.
fn names_list(names: impl IntoIterator<Item = impl Into<String>>) -> Schema {
    let names: Vec<String> = names.into_iter().map(Into::into).collect();
    json_schema!({
        "type": "array",
        "items": { "type": "string", "enum": names },
        "uniqueItems": true,
        "maxItems": names.len(),
    })
}

#[cfg(feature = "schemas")]
fn flag_names(table: &[(u32, &str)]) -> impl Iterator<Item = String> {
    table.iter().map(|&(_, name)| name.to_owned())
}

#[cfg(feature = "schemas")]
fn variant_schema(_: &mut SchemaGenerator) -> Schema {
    names_enum([
        "vanilla",
        "seamless_coop",
        "convergence",
        "convergence_seamless_coop",
    ])
}

#[cfg(feature = "schemas")]
fn source_schema(_: &mut SchemaGenerator) -> Schema {
    names_enum(["slot", "summary"])
}

#[cfg(feature = "schemas")]
fn class_schema(_: &mut SchemaGenerator) -> Schema {
    names_enum(items::CLASSES)
}

#[cfg(feature = "schemas")]
fn keepsake_schema(_: &mut SchemaGenerator) -> Schema {
    names_enum(items::KEEPSAKES)
}

#[cfg(feature = "schemas")]
fn affinity_schema(_: &mut SchemaGenerator) -> Schema {
    names_enum(items::AFFINITIES)
}

#[cfg(feature = "schemas")]
fn hash_fields_schema(_: &mut SchemaGenerator) -> Schema {
    names_list(HASH_FIELDS.iter().map(|&(_, name)| name))
}

#[cfg(feature = "schemas")]
fn story_schema(_: &mut SchemaGenerator) -> Schema {
    names_list(flag_names(STORY))
}

#[cfg(feature = "schemas")]
fn world_events_schema(_: &mut SchemaGenerator) -> Schema {
    names_list(flag_names(WORLD_EVENTS))
}

#[cfg(feature = "schemas")]
fn unlocks_schema(_: &mut SchemaGenerator) -> Schema {
    names_list(flag_names(UNLOCKS))
}

#[cfg(feature = "schemas")]
fn colosseums_schema(_: &mut SchemaGenerator) -> Schema {
    names_list(flag_names(COLOSSEUMS))
}

#[cfg(feature = "schemas")]
fn affinities_unlocked_schema(_: &mut SchemaGenerator) -> Schema {
    names_list(flag_names(AFFINITY_FLAGS))
}

#[cfg(feature = "schemas")]
fn great_runes_schema(_: &mut SchemaGenerator) -> Schema {
    names_list(items::GREAT_RUNES.iter().map(|&(.., name)| name))
}

#[cfg(feature = "schemas")]
fn remembrances_schema(_: &mut SchemaGenerator) -> Schema {
    // Items are held and stored copies, so a name can repeat.
    let names: Vec<&str> = items::REMEMBRANCES
        .iter()
        .map(|&(_, name, ..)| name)
        .collect();
    json_schema!({
        "type": "array",
        "items": { "type": "string", "enum": names },
        "maxItems": 5120,
    })
}

#[cfg(feature = "schemas")]
fn location_schema(_: &mut SchemaGenerator) -> Schema {
    let mut names: Vec<String> = maps::REGIONS
        .iter()
        .copied()
        .chain(maps::DUNGEONS.iter().map(|&(.., name)| name))
        .chain(["The Lands Between", "Realm of Shadow"])
        .map(slug)
        .collect();
    names.sort();
    names.dedup();
    names_enum(names)
}

#[cfg(feature = "schemas")]
/// `Counted<T>` with the totals of its table fixed and its ids limited to the table's.
fn counted_schema<T: Serialize + schemars::JsonSchema>(
    generator: &mut SchemaGenerator,
    rows: usize,
    dlc: usize,
    ids: Option<Value>,
) -> Schema {
    let base = rows - dlc;
    let found = |max: usize| json!({ "type": "integer", "maximum": max });
    let fixed = |value: usize| json!({ "type": "integer", "const": value });
    let mut properties = json!({
        "found": found(rows),
        "total": fixed(rows),
        "baseFound": found(base),
        "baseTotal": fixed(base),
        "dlcFound": found(dlc),
        "dlcTotal": fixed(dlc),
    });
    if let Some(items) = ids {
        properties["ids"] =
            json!({ "type": "array", "items": items, "maxItems": rows, "uniqueItems": true });
    }
    let mut schema = generator.subschema_for::<Counted<T>>();
    schema.insert("type".into(), "object".into());
    schema.insert("properties".into(), properties);
    // Only narrows what the referenced schema already allows.
    schema.insert("additionalProperties".into(), true.into());
    schema
}

#[cfg(feature = "schemas")]
fn name_ids(names: Vec<&str>) -> Option<Value> {
    Some(json!({ "type": "string", "enum": names }))
}

#[cfg(feature = "schemas")]
/// Objects whose `id` is one of the table's flags. The other fields are listed so the export's
/// closed objects keep them; the referenced item type bounds them.
fn flag_ids(flags: Vec<u32>) -> Option<Value> {
    Some(json!({
        "type": "object",
        "properties": {
            "id": { "type": "integer", "enum": flags },
            "name": { "type": "string" },
            "region": { "type": "string" },
        },
        "required": ["id"],
    }))
}

#[cfg(feature = "schemas")]
fn bosses_schema(generator: &mut SchemaGenerator) -> Schema {
    let rows = tables::BOSSES;
    let dlc = rows.iter().filter(|row| row.2).count();
    let ids = name_ids(rows.iter().map(|row| row.1).collect());
    counted_schema::<&'static str>(generator, rows.len(), dlc, ids)
}

#[cfg(feature = "schemas")]
fn bosses_any_cycle_schema(generator: &mut SchemaGenerator) -> Schema {
    let rows = tables::BOSSES_ANY_CYCLE;
    let dlc = rows.iter().filter(|row| row.2).count();
    let ids = name_ids(rows.iter().map(|row| row.1).collect());
    counted_schema::<&'static str>(generator, rows.len(), dlc, ids)
}

#[cfg(feature = "schemas")]
/// A flag table counted with its found flags listed: (flag, Shadow of the Erdtree) rows.
fn flag_family_schema<T: Serialize + schemars::JsonSchema>(
    generator: &mut SchemaGenerator,
    rows: impl Iterator<Item = (u32, bool)>,
) -> Schema {
    let (flags, dlc) = rows.fold((Vec::new(), 0), |(mut flags, dlc), (flag, is_dlc)| {
        flags.push(flag);
        (flags, dlc + usize::from(is_dlc))
    });
    let total = flags.len();
    counted_schema::<T>(generator, total, dlc, flag_ids(flags))
}

#[cfg(feature = "schemas")]
fn ashes_of_war_schema(generator: &mut SchemaGenerator) -> Schema {
    flag_family_schema::<Named>(generator, items::ash_of_war_flags())
}

#[cfg(feature = "schemas")]
fn crystal_tears_schema(generator: &mut SchemaGenerator) -> Schema {
    flag_family_schema::<Named>(generator, items::crystal_tear_flags())
}

#[cfg(feature = "schemas")]
fn bell_bearings_schema(generator: &mut SchemaGenerator) -> Schema {
    flag_family_schema::<Named>(generator, items::bell_bearing_flags())
}

#[cfg(feature = "schemas")]
fn remembrance_bosses_schema(generator: &mut SchemaGenerator) -> Schema {
    let rows = items::REMEMBRANCES;
    let dlc = rows.iter().filter(|row| row.3).count();
    let ids = name_ids(rows.iter().map(|row| row.1).collect());
    counted_schema::<&'static str>(generator, rows.len(), dlc, ids)
}

#[cfg(feature = "schemas")]
fn map_fragments_schema(generator: &mut SchemaGenerator) -> Schema {
    let rows = items::MAP_FRAGMENTS;
    let dlc = rows.iter().filter(|row| row.3).count();
    let ids = name_ids(rows.iter().map(|row| row.2).collect());
    counted_schema::<&'static str>(generator, rows.len(), dlc, ids)
}

#[cfg(feature = "schemas")]
fn graces_schema(generator: &mut SchemaGenerator) -> Schema {
    flag_family_schema::<Grace>(generator, tables::GRACES.iter().copied())
}

#[cfg(feature = "schemas")]
fn places_schema(generator: &mut SchemaGenerator) -> Schema {
    flag_family_schema::<Named>(generator, tables::PLACE_NAMES.iter().copied())
}

#[cfg(feature = "schemas")]
fn cookbooks_schema(generator: &mut SchemaGenerator) -> Schema {
    flag_family_schema::<Named>(generator, tables::COOKBOOKS.iter().copied())
}

#[cfg(feature = "schemas")]
fn pools_schema(generator: &mut SchemaGenerator) -> Schema {
    flag_family_schema::<Named>(generator, tables::SUMMONING_POOLS.iter().copied())
}

#[cfg(feature = "schemas")]
/// Every NPC once, in table order, Ensha last.
fn npcs_schema(generator: &mut SchemaGenerator) -> Schema {
    let count = names::NPCS.len() + 1;
    json_schema!({
        "type": "array",
        "items": generator.subschema_for::<Npc>(),
        "maxItems": count,
    })
}

#[cfg(feature = "schemas")]
fn npc_id_schema(_: &mut SchemaGenerator) -> Schema {
    names_enum(
        names::NPCS
            .iter()
            .map(|&(id, ..)| id)
            .chain([names::ENSHA.0]),
    )
}

#[cfg(feature = "schemas")]
fn npc_state_schema(_: &mut SchemaGenerator) -> Schema {
    names_enum(NPC_STATES.iter().copied().chain(["unset"]))
}

#[cfg(feature = "schemas")]
fn torrent_look_schema(_: &mut SchemaGenerator) -> Schema {
    names_enum(TORRENT_LOOKS)
}

#[cfg(feature = "schemas")]
fn regalia_schema(_: &mut SchemaGenerator) -> Schema {
    names_list(TORRENT_LOOKS.iter().skip(1).copied())
}

#[cfg(feature = "schemas")]
/// The storage box holds fewer items than the held inventory the type is bounded for.
fn storage_schema(generator: &mut SchemaGenerator) -> Schema {
    let list = |max: usize| json!({ "type": "array", "maxItems": max });
    let mut schema = generator.subschema_for::<InventoryDoc>();
    schema.insert("type".into(), "object".into());
    schema.insert("additionalProperties".into(), true.into());
    schema.insert(
        "properties".into(),
        json!({
            "commonCount": { "type": "integer", "maximum": 1920 },
            "keyCount": { "type": "integer", "maximum": 128 },
            "weapons": list(2048),
            "armor": list(2048),
            "talismans": list(2048),
            "ashesOfWar": list(2048),
            "goods": list(1920),
            "keyItems": list(128),
        }),
    );
    schema
}
