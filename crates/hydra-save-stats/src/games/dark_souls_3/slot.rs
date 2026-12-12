//! One character slot: the header, the player block found by walking the item
//! handles, and the event flags. Offsets are explained in the module above.

use serde::Serialize;

use crate::bytes::{u16_le, u32_le};

use super::Card;
use super::names::{GESTURES, armor, goods, lookup, rings, weapons};
use super::tables::{
    AREAS, ASHEN_GRAVE, Area, BONFIRES, BOSSES, Boss, BossInfo, CLASSES, COVENANT_RANK_REWARDS,
    COVENANTS, Class, Covenant, DLC_OWNED, Dlc, ENDINGS, Ending, GIFTS, Gift, INFUSIONS, Infusion,
    LORDS_OF_CINDER,
};
use super::world::{NPC_REWARDS, NPCS, NpcFlags, UNIQUE_ENEMIES, WORLD_PICKUPS};

const HEADER_VERSION: usize = 0x04;
const HEADER_MAP: usize = 0x08;
const HEADER_PLAYTIME_MS: usize = 0x0C;
const HEADER_JOURNEY_BLOCK: usize = 0x30;
const HEADER_FLAGS_BLOCK: usize = 0x38;
const HEADER_FLAGS_LEN: usize = 0x3C;
/// Header block offsets count from after the plaintext's length prefix.
const BLOCK_BASE: usize = 4;
/// The journey block is `[0][journey]`.
const JOURNEY_AT: usize = 4;
/// Read back from the start of the flag region.
const DEATHS_BEFORE_FLAGS: usize = 0x15;
const RESPAWN_BEFORE_FLAGS: usize = 0x0D;
const OUTSIDE_FIRELINK_BEFORE_FLAGS: usize = 0x04;

const HANDLES_AT: usize = 0x70;
const HANDLE_COUNT: usize = 6144;
const HANDLE_SHORT: usize = 8;
/// Weapon (top nibble 8) and armour (9) handles carry 52 more bytes.
const HANDLE_LONG: usize = 60;

// Player block.
const HP: usize = 0x08;
const FP: usize = 0x14;
const STAMINA: usize = 0x24;
/// Vigor, Attunement, Endurance, Strength, Dexterity, Intelligence, Faith, Luck, Vitality.
const ATTRIBUTES: [usize; 9] = [0x34, 0x38, 0x3C, 0x40, 0x44, 0x48, 0x4C, 0x50, 0x5C];
/// Every class's level equals its attribute sum minus 89.
const LEVEL_OFFSET: u32 = 89;
const LEVEL: usize = 0x60;
const SOULS: usize = 0x64;
const SOUL_MEMORY: usize = 0x68;
const NAME: usize = 0x78;
const NAME_LEN: usize = 32;
const GENDER: usize = 0x9A;
const CLASS: usize = 0x9E;
const GIFT: usize = 0xA0;
const BLUE_SENTINEL_POINTS: usize = 0xA1;
const MAX_REINFORCEMENT: usize = 0xA3;
/// Darkmoon, Sunlight, Mound-makers, Spears, Fingers, Watchdogs, Aldrich.
const COVENANT_POINTS: usize = 0xBD;
const RESIST_POISON: usize = 0xD0;
const RESIST_BLEED: usize = 0xD4;
const RESIST_CURSE: usize = 0xDC;
const RESIST_FROST: usize = 0xE0;
const HOLLOWING: usize = 0xEE;
const EMBERED: usize = 0xF0;
const ESTUS_CHARGES: usize = 0xF2;
const ASHEN_CHARGES: usize = 0xF3;
const HOLLOW: usize = 0xFC;
const YOEL_LEVELS: usize = 0xFF;
/// A character that never entered the world holds 99 here.
const YOEL_MAX: u32 = 5;
const WAY_OF_BLUE_POINTS: usize = 0x104;
/// LW1 RW1 LW2 RW2 LW3 RW3, arrow 1, bolt 1, arrow 2, bolt 2, two unused, head,
/// chest, arms, legs, unused, rings 1-4, covenant.
const EQUIPPED_IDS: usize = 0x264;
const EQUIPPED_COUNT: usize = 22;
const INVENTORY: usize = 0x31C;
const INVENTORY_ROWS: usize = 0x780;
const KEY_ITEMS: usize = 0x7B20;
const KEY_ITEM_ROWS: usize = 0x80;
const ITEM_ROW_LEN: usize = 16;
const SPELLS: usize = 0x8B28;
const SPELL_SLOTS: usize = 14;
const QUICK_ITEMS: usize = 0x8B9C;
const QUICK_ITEM_SLOTS: usize = 10;
const TOOL_BELT: usize = 0x8BF0;
const TOOL_BELT_SLOTS: usize = 5;
/// A list of `[item id][flag]` rows whose length moves everything after it.
const ITEM_LOG_COUNT: usize = 0x8C40;
const ITEM_LOG_ROW: usize = 8;
const MAX_ITEM_LOG: usize = 0x4000;
const STORAGE_AFTER_LOG: usize = 0x18C;
const STORAGE_ROWS: usize = 0x880;
const GESTURES_AFTER_STORAGE: usize = 0x0C;
const GESTURE_SLOTS: usize = 41;
const MAX_REGIONS: usize = 512;
/// The journey count sits this far after the play region list.
const JOURNEY_AFTER_REGIONS: usize = 0x92;

const ITEM_ID_MASK: u32 = 0x0FFF_FFFF;
const FISTS: u32 = 110_000;
const INFUSABLE_FROM: u32 = 1_000_000;
const ESTUS_FLASKS: core::ops::RangeInclusive<u32> = 150..=171;
const ASHEN_FLASKS: core::ops::RangeInclusive<u32> = 190..=211;
/// 3 Estus and 1 Ashen at the start, one more per Estus Shard (11).
const FLASK_CHARGES_START: u32 = 4;
const FLASK_CHARGES_MAX: u32 = 15;

const FLAG_CATEGORY_LEN: usize = 0x500;
const FLAG_BLOCK_LEN: usize = 128;
const FLAG_CATEGORIES: usize = 166;
/// First category of flag groups 0, 1 and 5: group 0 holds one category, groups 1, 2,
/// 5, 6 and 7 hold 33 each (a global one, then one per map).
const FLAG_GROUP_0: usize = 0;
const FLAG_GROUP_1: usize = 1;
const FLAG_GROUP_5: usize = 67;
const MS_PER_SECOND: u32 = 1000;
/// The PC release (2016-04-12) and 2100-01-01, in Unix ms.
const FIRST_SAVE_MS: i64 = 1_460_419_200_000;
const LAST_SAVE_MS: i64 = 4_102_444_800_000;

pub(super) struct Context<'a> {
    pub file: &'a str,
    pub file_index: u32,
    pub index: usize,
    pub last_played: bool,
    pub modified_at_ms: Option<i64>,
    pub card: Option<Card>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub file_index: u32,
    /// 1-10, the load menu position.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub slot: u32,
    /// The slot the game loads by default.
    pub last_played: bool,
    /// The save stores no save time. The game rewrites the whole file whenever the
    /// slot in play saves, so the file's modification time (Unix ms, from the
    /// snapshot) is given on the last played slot only.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1460419200000_i64, max = 4102444800000_i64))
    )]
    pub saved_at_ms: Option<i64>,
    /// The name the player typed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 16)))]
    pub name: Option<String>,
    /// Stored as u32 milliseconds, so it tops out at 4,294,967 seconds (49.7 days).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
    pub playtime_seconds: u32,
    /// Completed journeys: 0 on the first playthrough, 1 in NG+ and so on.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub ng_cycle: u32,
    /// Death counter. Pinned on the corpus only: 0 on new characters, rising with
    /// play time, 1 for a character with one death and no bonfire rested at.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000000)))]
    pub deaths: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    /// Where the character respawns: the last bonfire used, or the Ashen Grave
    /// before the first one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub respawn_bonfire: Option<Named>,
    /// The last bonfire used other than Firelink Shrine (equal to the respawn
    /// bonfire unless that is the shrine).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_bonfire_outside_firelink: Option<Named>,
    pub character: Character,
    pub stats: Stats,
    pub estus: Estus,
    pub covenants: Covenants,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    pub equipment: Equipment,
    /// Attuned spells (goods ids), in slot order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 14)))]
    pub spells: Vec<ItemRef>,
    /// Goods on the quick item bar, in slot order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 10)))]
    pub quick_items: Vec<ItemRef>,
    /// Goods on the tool belt, in slot order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub tool_belt: Vec<ItemRef>,
    /// Gestures learned, in menu order.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 41)))]
    pub gestures: Option<Vec<Gesture>>,
    /// Play regions entered (`AABRRR`: map AA, block B, region RRR), in visit order.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(min = 1, max = 999999))))]
    pub play_regions: Option<Vec<u32>>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4224)))]
    pub items: Vec<Item>,
    pub integrity: SlotIntegrity,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// `mAA_BB_CC_DD`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^m\d{2}_\d{2}_\d{2}_\d{2}$"))
    )]
    pub map_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<Area>,
    /// Place name text id from the load card (when the card shows the same map).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 999999)))]
    pub place_name_id: Option<u32>,
}

/// An item id without its category bits, with its English name when a table has it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemRef {
    #[cfg_attr(feature = "schemas", schemars(range(max = 268435455)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 80)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Gesture {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 41)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 40)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Named {
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 80)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Character {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<Class>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burial_gift: Option<Gift>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gender: Option<Gender>,
    /// Kindled with an Ember (more HP, can summon).
    pub embered: bool,
    /// Hollowing level (dark sigil deaths).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub hollowing: u32,
    /// The hollow look is showing.
    pub hollow: bool,
    /// Free levels Yoel of Londor can still grant.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub yoel_levels_remaining: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Gender {
    Female,
    Male,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    /// Soul level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 802)))]
    pub level: u32,
    pub attributes: Attributes,
    /// Souls held.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999999)))]
    pub souls: u32,
    /// Souls ever gained.
    pub soul_memory: u32,
    pub hp: Pool,
    pub fp: Pool,
    pub stamina: Pool,
    pub resistances: Resistances,
    /// Highest reinforcement reached on a regular weapon (unlocks Blacksmith stock).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub max_weapon_reinforcement: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Attributes {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub vigor: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub attunement: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub endurance: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub vitality: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub strength: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub dexterity: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub intelligence: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub faith: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub luck: u32,
}

/// Current value, maximum with rings and ember, and base maximum from attributes.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Pool {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub current: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub max: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub base: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Resistances {
    /// Poison and toxic.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub poison: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub bleed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub curse: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub frost: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Estus {
    /// Charges given to the Estus Flask.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub estus_charges: u32,
    /// Charges given to the Ashen Estus Flask.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub ashen_charges: u32,
    /// Estus Shards used (charges beyond the starting 4).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 11)))]
    pub shards_used: u32,
    /// Flask reinforcement (+0 to +10, one per Undead Bone Shard).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub estus_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub ashen_level: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Covenants {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipped: Option<Covenant>,
    /// Covenants whose emblem the character ever picked up.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 9)))]
    pub joined: Option<Vec<Covenant>>,
    /// Items offered toward each covenant's rank (10 and 30 rank up).
    pub points: CovenantPoints,
    /// Rank in each covenant that hands out rank rewards (Sunlight, Mound-makers, Watchdogs,
    /// Aldrich and Rosaria's Fingers), for those joined or ranked: 0 until the rank 1 reward
    /// (10 offerings), 1 until the rank 2 reward (30 offerings), then 2. Read from the reward
    /// flags, which stay set after leaving the covenant.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub ranks: Option<Vec<CovenantRank>>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CovenantRank {
    pub covenant: Covenant,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub rank: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CovenantPoints {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub blade_of_the_darkmoon: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub warrior_of_sunlight: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub mound_makers: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub spears_of_the_church: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub rosarias_fingers: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub watchdogs_of_farron: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub aldrich_faithful: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub blue_sentinels: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub way_of_blue: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// Bosses dead in the current journey.
    #[cfg_attr(feature = "schemas", schemars(length(max = 25)))]
    pub bosses_defeated: Vec<Boss>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 25)))]
    pub bosses_defeated_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 25, max = 25)))]
    pub bosses_total: u32,
    /// Bosses that stand in the way of the ending or of a DLC's end, dead this journey.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 17)))]
    pub required_bosses_defeated: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 17, max = 17)))]
    pub required_bosses_total: u32,
    /// Ashes of Ariandel and The Ringed City bosses dead this journey.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub dlc_bosses_defeated: u32,
    /// Bosses beaten in any journey (their victory flag survives NG+).
    #[cfg_attr(feature = "schemas", schemars(length(max = 25)))]
    pub bosses_ever_defeated: Vec<Boss>,
    /// Lords of Cinder whose cinders sit on their Firelink throne.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub lords_of_cinder: Vec<Boss>,
    /// Endings reached in any journey.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub endings: Vec<Ending>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 77)))]
    pub bonfires_lit: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 77)))]
    pub bonfires_lit_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 77, max = 77)))]
    pub bonfires_total: u32,
    /// Areas with a lit bonfire or an entered play region.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub areas_visited: Vec<Area>,
    /// DLCs installed when the character last loaded.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2)))]
    pub dlc_installed: Vec<Dlc>,
    /// One-off items lying in the world that were picked up.
    pub world_pickups: AreaTally,
    /// Enemies that never respawn (bosses, crystal lizards, mimics...) killed.
    pub unique_enemies_killed: AreaTally,
    /// NPC rewards and gifts received (item lot flag, "NPC: item").
    #[cfg_attr(feature = "schemas", schemars(length(max = 98)))]
    pub npc_rewards: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 98)))]
    pub npc_rewards_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 98, max = 98)))]
    pub npc_rewards_total: u32,
    /// Every NPC whose state the flags keep, in flag order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 38)))]
    pub npcs: Vec<NpcState>,
    /// NPCs whose dead flag is set.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 38)))]
    pub npcs_killed: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NpcState {
    /// English name; absent for blocks known only by character id.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 40)))]
    pub name: Option<&'static str>,
    /// The game's character (entity) ids the state covers, one per place the NPC appears.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 14)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(range(min = 1000000, max = 9999999)))
    )]
    pub character_ids: Vec<u32>,
    /// First event flag of the NPC's state block.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1000, max = 1999)))]
    pub flag_base: u32,
    pub state: NpcStatus,
    /// Which of the block's 15 step flags is set: where the NPC stands in its questline.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14)))]
    pub step: Option<u32>,
    /// What the step means, where The Grand Archives names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 60)))]
    pub step_label: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum NpcStatus {
    /// No status flag set yet (the NPC was never loaded).
    NotSet,
    Alive,
    /// The first of the two hostility flags (The Grand Archives calls it "attacked").
    Attacked,
    Hostile,
    Dead,
}

/// How many flags of a list are set, overall and per area.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AreaTally {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 937)))]
    pub count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 937)))]
    pub total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub by_area: Vec<AreaCount>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AreaCount {
    pub area: Area,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 937)))]
    pub count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 937)))]
    pub total: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    /// Right hand slots 1-3; `None` is empty (fists).
    #[cfg_attr(feature = "schemas", schemars(length(min = 3, max = 3)))]
    pub right_hand: Vec<Option<Weapon>>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 3, max = 3)))]
    pub left_hand: Vec<Option<Weapon>>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 2, max = 2)))]
    pub arrows: Vec<Option<ItemRef>>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 2, max = 2)))]
    pub bolts: Vec<Option<ItemRef>>,
    /// Armour (ids 900000, 901000, 902000 and 903000 are the unnamed bare-skin pieces worn
    /// when the slot is empty).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<ItemRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chest: Option<ItemRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arms: Option<ItemRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legs: Option<ItemRef>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 4, max = 4)))]
    pub rings: Vec<Option<ItemRef>>,
}

/// A weapon id split into its parts: `id = baseId + 100 * infusion step + upgrade`.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Weapon {
    #[cfg_attr(feature = "schemas", schemars(range(max = 268435455)))]
    pub id: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 268435455)))]
    pub base_id: u32,
    /// The game's name for this weapon and infusion, without the "+N".
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 80)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub infusion: Option<Infusion>,
    /// Reinforcement (+0 to +10; boss and unique weapons stop at +5).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub upgrade: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ItemCategory {
    Weapon,
    Armor,
    Ring,
    Goods,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ItemLocation {
    Inventory,
    KeyItems,
    Storage,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Item id without its category bits (weapons include infusion and level).
    #[cfg_attr(feature = "schemas", schemars(range(max = 268435455)))]
    pub id: u32,
    /// English name (weapons: with the infusion, without the "+N"). Absent for the bare-skin
    /// armour pieces, a hidden system item (goods 94) and mod items.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 80)))]
    pub name: Option<&'static str>,
    pub category: ItemCategory,
    /// The bottomless box holds up to 600 of a consumable.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub quantity: u32,
    pub location: ItemLocation,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub infusion: Option<Infusion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub upgrade: Option<u32>,
}

/// Checks a hand-edited save tends to break. `None` when an input is missing.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SlotIntegrity {
    /// Level = attribute sum - 89, true for every class.
    pub level_matches_attributes: bool,
    /// No attribute below the class's starting value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attributes_at_least_class_base: Option<bool>,
    /// The load card shows the slot's name and level.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_matches: Option<bool>,
    /// Slot play time minus the load card's (the card is written a little earlier).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -4294967295_i64, max = 4294967295_i64)))]
    pub summary_playtime_lag_seconds: Option<i64>,
    /// Estus plus Ashen Estus charges between 4 and 15.
    pub flask_charges_valid: bool,
    /// Both flasks carry the same reinforcement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flask_levels_match: Option<bool>,
    /// The journey count found by walking the player block agrees with the header.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_consistent: Option<bool>,
}

/// A slot ever used carries its header; an unused one is zeros.
pub(super) fn has_data(data: &[u8]) -> bool {
    u32_le(data, HEADER_VERSION).is_some_and(|version| version != 0)
}

pub(super) fn utf16_name(bytes: &[u8]) -> Option<String> {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .take_while(|&unit| unit != 0)
        .collect();
    let name = String::from_utf16_lossy(&units);
    (!name.trim().is_empty()).then_some(name)
}

pub(super) fn read(data: &[u8], context: &Context) -> Option<Slot> {
    if !has_data(data) {
        return None;
    }
    let player = player_block(data)?;
    let p = data.get(player..)?;
    let flags = Flags::new(data);
    let flags_at = block(data, HEADER_FLAGS_BLOCK);
    let before_flags = |back: usize| {
        flags_at
            .and_then(|at| at.checked_sub(back))
            .and_then(|at| u32_le(data, at))
    };

    let attributes: Vec<u32> = ATTRIBUTES
        .iter()
        .map(|&at| u32_le(p, at))
        .collect::<Option<_>>()?;
    let level = u32_le(p, LEVEL)?;
    let class_index = usize::from(*p.get(CLASS)?);
    let class = CLASSES.get(class_index);
    let byte = |at: usize| p.get(at).map_or(0, |&value| u32::from(value));

    let mut items = read_items(p);
    let (estus_level, ashen_level) = flask_levels(&items);
    let estus_charges = byte(ESTUS_CHARGES);
    let ashen_charges = byte(ASHEN_CHARGES);
    let charges = estus_charges + ashen_charges;

    let equipped: Vec<u32> = (0..EQUIPPED_COUNT)
        .map(|slot| u32_le(p, EQUIPPED_IDS + slot * 4).unwrap_or(u32::MAX))
        .collect();
    let equipped_id = |slot: usize| {
        equipped
            .get(slot)
            .copied()
            .filter(|&id| id != u32::MAX && id != 0)
    };

    let after_log = item_log_end(p);
    let storage_at = after_log.and_then(|end| end.checked_add(STORAGE_AFTER_LOG));
    if let Some(at) = storage_at {
        read_rows(p, at + 4, STORAGE_ROWS, ItemLocation::Storage, &mut items);
    }
    let gestures_at = storage_at
        .and_then(|at| at.checked_add(4 + STORAGE_ROWS * ITEM_ROW_LEN + GESTURES_AFTER_STORAGE));
    let gestures = gestures_at.and_then(|at| read_gestures(p, at));
    let regions_at = gestures_at.and_then(|at| at.checked_add(GESTURE_SLOTS * 4));
    let regions = regions_at.and_then(|at| read_regions(p, at));
    let journey_at = block(data, HEADER_JOURNEY_BLOCK).and_then(|at| at.checked_add(JOURNEY_AT));
    let layout_consistent = regions.as_ref().zip(journey_at).map(|((_, end), journey)| {
        end.checked_add(player + JOURNEY_AFTER_REGIONS) == Some(journey)
    });
    let regions = regions.map(|(list, _)| list);

    let map = u32_le(data, HEADER_MAP).filter(|&map| map != 0);
    let card = context.card.as_ref();
    let name = utf16_name(p.get(NAME..NAME + NAME_LEN)?);

    let progress = flags
        .as_ref()
        .map(|flags| progress(flags, regions.as_deref()));
    let joined = flags.as_ref().map(|flags| {
        COVENANTS
            .iter()
            .filter(|&&(_, _, flag)| flags.is_set(flag))
            .map(|&(covenant, _, _)| covenant)
            .collect()
    });
    let ranks = flags.as_ref().map(|flags| {
        COVENANTS
            .iter()
            .filter(|(covenant, _, _)| COVENANT_RANK_REWARDS.contains(covenant))
            .filter_map(|&(covenant, _, joined)| {
                let rank = (1..=2u32)
                    .rev()
                    .find(|&rank| flags.is_set(joined + rank))
                    .unwrap_or(0);
                (rank > 0 || flags.is_set(joined)).then_some(CovenantRank { covenant, rank })
            })
            .collect()
    });

    let integrity = SlotIntegrity {
        level_matches_attributes: attributes.iter().sum::<u32>().checked_sub(LEVEL_OFFSET)
            == Some(level),
        attributes_at_least_class_base: class.map(|(_, _, base)| {
            attributes
                .iter()
                .zip(base.iter())
                .all(|(value, base)| value >= base)
        }),
        summary_matches: card.map(|card| card.name == name && card.level == Some(level)),
        summary_playtime_lag_seconds: card.and_then(|card| {
            let slot = i64::from(u32_le(data, HEADER_PLAYTIME_MS)? / MS_PER_SECOND);
            Some(slot - i64::from(card.playtime_seconds?))
        }),
        flask_charges_valid: (FLASK_CHARGES_START..=FLASK_CHARGES_MAX).contains(&charges),
        flask_levels_match: estus_level
            .zip(ashen_level)
            .map(|(estus, ashen)| estus == ashen),
        layout_consistent,
    };

    let [
        vigor,
        attunement,
        endurance,
        strength,
        dexterity,
        intelligence,
        faith,
        luck,
        vitality,
    ] = attributes.as_slice()
    else {
        return None;
    };

    Some(Slot {
        file: context.file.to_owned(),
        file_index: context.file_index,
        slot: context.index as u32 + 1,
        last_played: context.last_played,
        saved_at_ms: context
            .modified_at_ms
            .filter(|_| context.last_played)
            .filter(|ms| (FIRST_SAVE_MS..=LAST_SAVE_MS).contains(ms)),
        name,
        playtime_seconds: u32_le(data, HEADER_PLAYTIME_MS)? / MS_PER_SECOND,
        ng_cycle: journey_at.and_then(|at| u32_le(data, at))?,
        deaths: before_flags(DEATHS_BEFORE_FLAGS),
        location: map.and_then(|map| location(map, card)),
        respawn_bonfire: before_flags(RESPAWN_BEFORE_FLAGS).and_then(bonfire),
        last_bonfire_outside_firelink: before_flags(OUTSIDE_FIRELINK_BEFORE_FLAGS)
            .and_then(bonfire),
        character: Character {
            class: class.map(|&(class, _, _)| class),
            burial_gift: GIFTS.get(usize::from(*p.get(GIFT)?)).copied(),
            gender: match p.get(GENDER) {
                Some(0) => Some(Gender::Female),
                Some(1) => Some(Gender::Male),
                _ => None,
            },
            embered: byte(EMBERED) != 0,
            hollowing: u32::from(u16_le(p, HOLLOWING)?),
            hollow: byte(HOLLOW) != 0,
            yoel_levels_remaining: Some(byte(YOEL_LEVELS)).filter(|&left| left <= YOEL_MAX),
        },
        stats: Stats {
            level,
            attributes: Attributes {
                vigor: *vigor,
                attunement: *attunement,
                endurance: *endurance,
                vitality: *vitality,
                strength: *strength,
                dexterity: *dexterity,
                intelligence: *intelligence,
                faith: *faith,
                luck: *luck,
            },
            souls: u32_le(p, SOULS)?,
            soul_memory: u32_le(p, SOUL_MEMORY)?,
            hp: pool(p, HP)?,
            fp: pool(p, FP)?,
            stamina: pool(p, STAMINA)?,
            resistances: Resistances {
                poison: u32_le(p, RESIST_POISON)?,
                bleed: u32_le(p, RESIST_BLEED)?,
                curse: u32_le(p, RESIST_CURSE)?,
                frost: u32_le(p, RESIST_FROST)?,
            },
            max_weapon_reinforcement: byte(MAX_REINFORCEMENT),
        },
        estus: Estus {
            estus_charges,
            ashen_charges,
            shards_used: charges.saturating_sub(FLASK_CHARGES_START),
            estus_level,
            ashen_level,
        },
        covenants: Covenants {
            equipped: equipped_id(21).and_then(|id| {
                COVENANTS
                    .iter()
                    .find(|&&(_, item, _)| item == id & ITEM_ID_MASK)
                    .map(|&(covenant, _, _)| covenant)
            }),
            joined,
            ranks,
            points: CovenantPoints {
                blade_of_the_darkmoon: byte(COVENANT_POINTS),
                warrior_of_sunlight: byte(COVENANT_POINTS + 1),
                mound_makers: byte(COVENANT_POINTS + 2),
                spears_of_the_church: byte(COVENANT_POINTS + 3),
                rosarias_fingers: byte(COVENANT_POINTS + 4),
                watchdogs_of_farron: byte(COVENANT_POINTS + 5),
                aldrich_faithful: byte(COVENANT_POINTS + 6),
                blue_sentinels: byte(BLUE_SENTINEL_POINTS),
                way_of_blue: byte(WAY_OF_BLUE_POINTS),
            },
        },
        progress,
        equipment: Equipment {
            right_hand: [1, 3, 5]
                .map(|slot| equipped_id(slot).and_then(weapon))
                .into(),
            left_hand: [0, 2, 4]
                .map(|slot| equipped_id(slot).and_then(weapon))
                .into(),
            arrows: [6, 8]
                .map(|slot| equipped_id(slot).map(|id| item_ref(ItemCategory::Weapon, id)))
                .into(),
            bolts: [7, 9]
                .map(|slot| equipped_id(slot).map(|id| item_ref(ItemCategory::Weapon, id)))
                .into(),
            head: equipped_id(12).map(|id| item_ref(ItemCategory::Armor, id)),
            chest: equipped_id(13).map(|id| item_ref(ItemCategory::Armor, id)),
            arms: equipped_id(14).map(|id| item_ref(ItemCategory::Armor, id)),
            legs: equipped_id(15).map(|id| item_ref(ItemCategory::Armor, id)),
            rings: [17, 18, 19, 20]
                .map(|slot| equipped_id(slot).map(|id| item_ref(ItemCategory::Ring, id)))
                .into(),
        },
        spells: spells(p),
        quick_items: goods_slots(p, QUICK_ITEMS, QUICK_ITEM_SLOTS),
        tool_belt: goods_slots(p, TOOL_BELT, TOOL_BELT_SLOTS),
        gestures,
        play_regions: regions,
        items,
        integrity,
    })
}

/// Plaintext position of a header block (offset words count past the length prefix).
fn block(data: &[u8], header_at: usize) -> Option<usize> {
    usize::try_from(u32_le(data, header_at)?)
        .ok()?
        .checked_add(BLOCK_BASE)
}

/// Walks the item handles to the player block.
fn player_block(data: &[u8]) -> Option<usize> {
    let mut at = HANDLES_AT;
    for _ in 0..HANDLE_COUNT {
        let handle = u32_le(data, at)?;
        at += match handle >> 28 {
            0x8 | 0x9 => HANDLE_LONG,
            _ => HANDLE_SHORT,
        };
    }
    Some(at)
}

fn pool(p: &[u8], at: usize) -> Option<Pool> {
    Some(Pool {
        current: u32_le(p, at)?,
        max: u32_le(p, at + 4)?,
        base: u32_le(p, at + 8)?,
    })
}

fn location(map: u32, card: Option<&Card>) -> Option<Location> {
    let [dd, cc, bb, aa] = map.to_le_bytes();
    if [aa, bb, cc, dd].iter().any(|&part| part > 99) {
        return None;
    }
    let area = AREAS
        .iter()
        .find(|&&(_, a, b, _, _)| a == u32::from(aa) && b == u32::from(bb))
        .map(|&(area, ..)| area);
    Some(Location {
        map_id: format!("m{aa:02}_{bb:02}_{cc:02}_{dd:02}"),
        area,
        place_name_id: card
            .filter(|card| card.map == Some(map))
            .and_then(|card| card.place_name)
            .filter(|&id| (1..=999_999).contains(&id)),
    })
}

fn bonfire(entity: u32) -> Option<Named> {
    if entity == u32::MAX || entity == 0 {
        return None;
    }
    let name = BONFIRES
        .iter()
        .find(|&&(_, id, _)| id == entity)
        .map(|&(_, _, name)| name)
        .or((entity == ASHEN_GRAVE.0).then_some(ASHEN_GRAVE.1));
    Some(Named { id: entity, name })
}

fn weapon(id: u32) -> Option<Weapon> {
    let id = id & ITEM_ID_MASK;
    if id == FISTS {
        return None;
    }
    let (infusion, upgrade) = weapon_parts(id);
    Some(Weapon {
        id,
        base_id: if id >= INFUSABLE_FROM {
            id - id % 10_000
        } else {
            id
        },
        name: item_name(ItemCategory::Weapon, id),
        infusion,
        upgrade: upgrade.unwrap_or(0),
    })
}

/// Infusion and reinforcement of a melee weapon, shield or catalyst id.
fn weapon_parts(id: u32) -> (Option<Infusion>, Option<u32>) {
    if id < INFUSABLE_FROM {
        return (None, None);
    }
    let step = (id % 10_000 / 100) as usize;
    let infusion = step
        .checked_sub(1)
        .and_then(|index| INFUSIONS.get(index))
        .copied();
    (infusion, Some(id % 100).filter(|&level| level <= 10))
}

/// English name of an item id without its category bits. Weapon tables hold each infusion at
/// +0, so the reinforcement is dropped before the lookup.
fn item_name(category: ItemCategory, id: u32) -> Option<&'static str> {
    match category {
        ItemCategory::Weapon if id >= INFUSABLE_FROM => lookup(weapons(), id - id % 100),
        ItemCategory::Weapon => lookup(weapons(), id),
        ItemCategory::Armor => lookup(armor(), id),
        ItemCategory::Ring => lookup(rings(), id),
        ItemCategory::Goods => lookup(goods(), id),
    }
}

fn item_ref(category: ItemCategory, id: u32) -> ItemRef {
    let id = id & ITEM_ID_MASK;
    ItemRef {
        id,
        name: item_name(category, id),
    }
}

fn read_items(p: &[u8]) -> Vec<Item> {
    let mut items = Vec::new();
    read_rows(
        p,
        INVENTORY,
        INVENTORY_ROWS,
        ItemLocation::Inventory,
        &mut items,
    );
    read_rows(
        p,
        KEY_ITEMS,
        KEY_ITEM_ROWS,
        ItemLocation::KeyItems,
        &mut items,
    );
    items
}

fn read_rows(p: &[u8], start: usize, rows: usize, location: ItemLocation, items: &mut Vec<Item>) {
    for row in 0..rows {
        let at = start + row * ITEM_ROW_LEN;
        let (Some(handle), Some(raw), Some(quantity)) =
            (u32_le(p, at), u32_le(p, at + 4), u32_le(p, at + 8))
        else {
            break;
        };
        if handle == 0 || raw == u32::MAX {
            continue;
        }
        let category = match raw >> 28 {
            0x0 => ItemCategory::Weapon,
            0x1 => ItemCategory::Armor,
            0x2 => ItemCategory::Ring,
            0x4 => ItemCategory::Goods,
            _ => continue,
        };
        let id = raw & ITEM_ID_MASK;
        let (infusion, upgrade) = if category == ItemCategory::Weapon {
            weapon_parts(id)
        } else {
            (None, None)
        };
        items.push(Item {
            id,
            name: item_name(category, id),
            category,
            quantity,
            location,
            infusion,
            upgrade,
        });
    }
}

/// Flask reinforcement from the flask item ids (two ids per level: empty, then filled).
fn flask_levels(items: &[Item]) -> (Option<u32>, Option<u32>) {
    let level = |range: &core::ops::RangeInclusive<u32>| {
        items
            .iter()
            .find(|item| item.category == ItemCategory::Goods && range.contains(&item.id))
            .map(|item| (item.id - range.start()) / 2)
    };
    (level(&ESTUS_FLASKS), level(&ASHEN_FLASKS))
}

fn spells(p: &[u8]) -> Vec<ItemRef> {
    (0..SPELL_SLOTS)
        .filter_map(|slot| u32_le(p, SPELLS + slot * 8))
        .filter(|&id| id != u32::MAX && id != 0)
        .map(|id| item_ref(ItemCategory::Goods, id))
        .collect()
}

/// `[goods handle][inventory index]` pairs; goods handles are 0xB0000000 | id.
fn goods_slots(p: &[u8], start: usize, slots: usize) -> Vec<ItemRef> {
    (0..slots)
        .filter_map(|slot| u32_le(p, start + slot * 8))
        .filter(|&handle| handle >> 28 == 0xB && handle & ITEM_ID_MASK != ITEM_ID_MASK)
        .map(|handle| item_ref(ItemCategory::Goods, handle))
        .collect()
}

/// End of the item log, whose length moves the storage box and what follows.
fn item_log_end(p: &[u8]) -> Option<usize> {
    let count = usize::try_from(u32_le(p, ITEM_LOG_COUNT)?).ok()?;
    if count > MAX_ITEM_LOG {
        return None;
    }
    let end = ITEM_LOG_COUNT + 4 + count * ITEM_LOG_ROW;
    (end <= p.len()).then_some(end)
}

/// 41 words `[slot][2 * gesture id + learned]`.
fn read_gestures(p: &[u8], at: usize) -> Option<Vec<Gesture>> {
    let mut learned = Vec::new();
    for slot in 0..GESTURE_SLOTS {
        let value = u32_le(p, at + slot * 4)? & 0xFFFF;
        let id = value >> 1;
        if value & 1 == 1 && (1..=GESTURE_SLOTS as u32).contains(&id) {
            learned.push(Gesture {
                id,
                name: (id as usize)
                    .checked_sub(1)
                    .and_then(|index| GESTURES.get(index))
                    .copied(),
            });
        }
    }
    Some(learned)
}

/// The play region list and where it ends.
fn read_regions(p: &[u8], at: usize) -> Option<(Vec<u32>, usize)> {
    let count = usize::try_from(u32_le(p, at)?).ok()?;
    if count > MAX_REGIONS {
        return None;
    }
    let list = (0..count)
        .map(|index| u32_le(p, at + 4 + index * 4))
        .collect::<Option<Vec<u32>>>()?;
    Some((list, at + 4 + count * 4))
}

fn progress(flags: &Flags, regions: Option<&[u32]>) -> Progress {
    let defeated: Vec<&BossInfo> = BOSSES
        .iter()
        .filter(|boss| flags.is_set(boss.defeated))
        .collect();
    let bosses_defeated: Vec<Boss> = defeated.iter().map(|boss| boss.boss).collect();
    let npcs = npc_states(flags);
    let npc_rewards: Vec<Named> = NPC_REWARDS
        .iter()
        .filter(|&&(flag, _)| flags.is_set(flag))
        .map(|&(flag, name)| Named {
            id: flag,
            name: Some(name),
        })
        .collect();
    let bonfires_lit: Vec<Named> = BONFIRES
        .iter()
        .filter(|&&(flag, _, _)| flags.is_set(flag))
        .map(|&(_, entity, name)| Named {
            id: entity,
            name: Some(name),
        })
        .collect();
    let areas_visited: Vec<Area> = AREAS
        .iter()
        .filter(|&&(_, aa, b, _, _)| {
            let lit = BONFIRES.iter().any(|&(flag, _, _)| {
                (flag / 100_000) % 100 == aa && (flag / 10_000) % 10 == b && flags.is_set(flag)
            });
            let entered = regions.is_some_and(|regions| {
                regions
                    .iter()
                    .any(|&region| region / 10_000 == aa && (region / 1000) % 10 == b)
            });
            lit || entered
        })
        .map(|&(area, ..)| area)
        .collect();
    Progress {
        bosses_defeated_count: bosses_defeated.len() as u32,
        bosses_defeated,
        bosses_total: BOSSES.len() as u32,
        required_bosses_defeated: defeated.iter().filter(|boss| boss.required).count() as u32,
        required_bosses_total: BOSSES.iter().filter(|boss| boss.required).count() as u32,
        dlc_bosses_defeated: defeated.iter().filter(|boss| boss.dlc.is_some()).count() as u32,
        bosses_ever_defeated: BOSSES
            .iter()
            .filter(|boss| flags.is_set(boss.victory))
            .map(|boss| boss.boss)
            .collect(),
        lords_of_cinder: LORDS_OF_CINDER
            .iter()
            .filter(|&&(_, flag)| flags.is_set(flag))
            .map(|&(boss, _)| boss)
            .collect(),
        endings: ENDINGS
            .iter()
            .filter(|&&(_, flag)| flags.is_set(flag))
            .map(|&(ending, _)| ending)
            .collect(),
        bonfires_lit_count: bonfires_lit.len() as u32,
        bonfires_lit,
        bonfires_total: BONFIRES.len() as u32,
        areas_visited,
        dlc_installed: DLC_OWNED
            .iter()
            .filter(|&&(_, flag)| flags.is_set(flag))
            .map(|&(dlc, _)| dlc)
            .collect(),
        world_pickups: tally(flags, &WORLD_PICKUPS),
        unique_enemies_killed: tally(flags, &UNIQUE_ENEMIES),
        npc_rewards_count: npc_rewards.len() as u32,
        npc_rewards,
        npc_rewards_total: NPC_REWARDS.len() as u32,
        npcs_killed: npcs
            .iter()
            .filter(|npc| npc.state == NpcStatus::Dead)
            .count() as u32,
        npcs,
    }
}

/// Every NPC state block: the one set status flag (dead wins over hostile over attacked over
/// alive) and the one set step flag.
fn npc_states(flags: &Flags) -> Vec<NpcState> {
    NPCS.iter()
        .map(|npc| {
            let (base, alive, steps) = match npc.flags {
                NpcFlags::Block { base } => (base, base + 15, Some(base)),
                NpcFlags::Short { base } => (base, base, None),
            };
            let state = [
                (alive + 3, NpcStatus::Dead),
                (alive + 2, NpcStatus::Hostile),
                (alive + 1, NpcStatus::Attacked),
                (alive, NpcStatus::Alive),
            ]
            .into_iter()
            .find(|&(flag, _)| flags.is_set(flag))
            .map_or(NpcStatus::NotSet, |(_, state)| state);
            let step = steps.and_then(|first| (0..15).find(|&step| flags.is_set(first + step)));
            NpcState {
                name: npc.name,
                character_ids: npc.characters.to_vec(),
                flag_base: base,
                state,
                step,
                step_label: step.and_then(|step| {
                    npc.steps
                        .iter()
                        .find(|&&(known, _)| known == step)
                        .map(|&(_, label)| label)
                }),
            }
        })
        .collect()
}

/// Counts the set flags of a list, grouped by the area of each flag's map.
fn tally(flags: &Flags, ids: &[u32]) -> AreaTally {
    let area_of = |id: u32| {
        AREAS
            .iter()
            .find(|&&(_, aa, b, _, _)| (id / 100_000) % 100 == aa && (id / 10_000) % 10 == b)
            .map(|&(area, ..)| area)
    };
    let mut by_area: Vec<AreaCount> = Vec::new();
    let mut count = 0;
    for &id in ids {
        let set = flags.is_set(id);
        count += u32::from(set);
        let Some(area) = area_of(id) else {
            continue;
        };
        match by_area.iter_mut().find(|entry| entry.area == area) {
            Some(entry) => {
                entry.total += 1;
                entry.count += u32::from(set);
            }
            None => by_area.push(AreaCount {
                area,
                count: u32::from(set),
                total: 1,
            }),
        }
    }
    AreaTally {
        count,
        total: ids.len() as u32,
        by_area,
    }
}

/// The event flag region.
struct Flags<'a>(&'a [u8]);

impl<'a> Flags<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        let at = block(data, HEADER_FLAGS_BLOCK)?;
        let len = usize::try_from(u32_le(data, HEADER_FLAGS_LEN)?).ok()?;
        // The region is the categories plus one trailing byte.
        if len != FLAG_CATEGORIES * FLAG_CATEGORY_LEN + 1 {
            return None;
        }
        Some(Self(data.get(at..at.checked_add(len)?)?))
    }

    /// Only groups 0, 1 and 5 are read: every flag used here lives in them.
    fn get(&self, id: u32) -> Option<bool> {
        let group = match id / 10_000_000 {
            0 => FLAG_GROUP_0,
            1 => FLAG_GROUP_1,
            5 => FLAG_GROUP_5,
            _ => return None,
        };
        let area = (id / 100_000) % 100;
        let block = (id / 10_000) % 10;
        let category = if area >= 90 || area + block == 0 {
            0
        } else if group == FLAG_GROUP_0 {
            return None;
        } else {
            AREAS
                .iter()
                .find(|&&(_, a, b, _, _)| a == area && b == block)?
                .3
        };
        let local = (id % 1000) as usize;
        let at = (group + category) * FLAG_CATEGORY_LEN
            + ((id / 1000) % 10) as usize * FLAG_BLOCK_LEN
            + local / 32 * 4;
        Some((u32_le(self.0, at)? >> (31 - local % 32)) & 1 == 1)
    }

    fn is_set(&self, id: u32) -> bool {
        self.get(id) == Some(true)
    }
}
