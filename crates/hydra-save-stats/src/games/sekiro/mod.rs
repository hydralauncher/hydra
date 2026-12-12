//! Sekiro: Shadows Die Twice. `S0000.sl2` is a BND4 archive of twelve entries:
//! ten character slots (USER_DATA000-009), the load menu (USER_DATA010) and
//! USER_DATA011 (one 0xFA000-byte section, tag 10000, not decoded). Each entry is
//! an MD5 of its data followed by plain little-endian data, no encryption.
//!
//! An entry's data is a chain of sections, `[tag][version][size][20 zero bytes]`
//! then `size` bytes, starting 4 bytes in and ending at tag 0xFFFFFFFF. The
//! sections are walked rather than read at fixed offsets because one of them
//! (1002, the player data) grew by 0x1010 bytes with the 1.05 update (older
//! saves carry version 105 and no section 1018), which moves every later
//! section. Slot sections used here:
//! - 1000 event flags: 166 categories of 0x500 bytes from data + 0x10. Group 0
//!   (ids below 10,000,000) holds one global category, groups 1, 2, 5, 6 and 7
//!   hold 33 each (first category global, then one per map). Inside a category
//!   the thousands digit picks a 128-byte block, and a flag is bit
//!   `31 - n % 32` of little-endian word `n / 32`. Arithmetic from
//!   FrankvdStam/SoulSplitter's memory reader (GPL-3.0, facts only); file layout
//!   from melloXIII/sekiro-save-analyzer (MIT) and darthdemono/sl2-analyzer
//!   (Apache-2.0).
//! - 1001 game info: journey (NG+) count, deaths, last idol, play time, map.
//! - 1002 player data: HP, Posture, Vitality, Attack Power, Sen, kills, skill
//!   experience. Fields from alfizari/Sekiro-Save-Editor (Apache-2.0),
//!   sl2-analyzer (Apache-2.0) and the PlayerGameData kill counter in
//!   uberhalit/SekiroFpsUnlockAndMore (MIT); the rest pinned on the corpus.
//! - 1003 items: 6144 item handles, then inventory (1792 rows), key items (512)
//!   and storage (2304), each row `[handle][item id][quantity][order]`.
//! - 1006 equipment: prosthetic tools, combat art, attire, quick items.
//! - 1007 obtained-goods log: a count, then up to 2048 `[0x40000000 | goods id][1]`
//!   rows sorted by id, one per goods id ever obtained. Pinned on the corpus: used-up
//!   Memories and given-away sake stay listed, and every held consumable, material,
//!   Memory, Remnant, sake and bait has a row.
//!
//! Item names (`names.rs`) and world pickup flags (`pickups.rs`) come from
//! darthdemono/sl2-analyzer `db_sdt/` (Apache-2.0); see those files.
//!
//! The menu entry holds the slot occupancy and one load-screen card per slot
//! (JKAnderson/SoulsTemplates `USER_DATA010_SDT.bt`, Apache-2.0).

mod names;
mod pickups;
mod tables;

use serde::Serialize;

use crate::bytes::{u16_le, u32_le, u64_le};
use crate::formats::bnd4;
use crate::{Game, SaveFile};

use tables::{Area, Boss, Ending, goods};

pub const GAME: Game = Game {
    slug: "sekiro",
    contract_version: 1,
    steam_app_ids: &["814380"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const SAVE_FILE_NAME: &str = "S0000.sl2";
const SLOT_COUNT: usize = 10;
const MENU_ENTRY: usize = 10;

const CHAIN_START: usize = 4;
const SECTION_HEADER_LEN: usize = 0x20;
const CHAIN_END: u32 = u32::MAX;
/// Slots carry 18 sections and the menu 5.
const MAX_SECTIONS: usize = 64;

const MENU_SLOTS_SECTION: u32 = 2;
const CARDS_AT: usize = 0x0C;
const CARD_LEN: usize = 0x218;
const CARD_PLAYTIME: usize = 0x28;
const CARD_MAP: usize = 0x30;
const CARD_SAVED_AT: usize = 0x200;
const CARD_VITALITY: usize = 0x210;
const CARD_ATTACK: usize = 0x214;

const FLAGS_SECTION: u32 = 1000;
const GAME_INFO_SECTION: u32 = 1001;
const PLAYER_SECTION: u32 = 1002;
const ITEMS_SECTION: u32 = 1003;
const NINJUTSU_SECTION: u32 = 1004;
const EQUIPMENT_SECTION: u32 = 1006;
const GOODS_LOG_SECTION: u32 = 1007;
/// Present only in saves written by version 1.05 or later.
const GOTY_SECTION: u32 = 1018;
const GOTY_PLAYER_VERSION: u32 = 106;

const FLAG_REGION_AT: usize = 0x10;
const FLAG_REGION_LEN_AT: usize = 0x0C;
const FLAG_CATEGORY_LEN: usize = 0x500;
const FLAG_BLOCK_LEN: usize = 128;
const FLAG_CATEGORIES: usize = 166;

const INFO_JOURNEY: usize = 0xE0;
const INFO_DEATHS: usize = 0xFC;
const INFO_RESPAWN_POINT: usize = 0x104;
const INFO_LAST_IDOL: usize = 0x114;
const INFO_PLAYTIME: usize = 0x12C;
const INFO_MAP: usize = 0x130;

const PLAYER_HP: usize = 0x4C0;
const PLAYER_POSTURE: usize = 0x4DC;
const PLAYER_VITALITY: usize = 0x4EC;
const PLAYER_ATTACK: usize = 0x4F0;
const PLAYER_SEN: usize = 0x524;
const PLAYER_SEN_EARNED: usize = 0x528;
const PLAYER_KILLS: usize = 0x584;
const PLAYER_GOURD_CHARGES: usize = 0x5B6;
const PLAYER_EMBLEM_LIMIT: usize = 0x5EE;
const PLAYER_SKILL_POINTS_EARNED: usize = 0x5FC;
const PLAYER_EXPERIENCE_TOTAL: usize = 0x600;
const PLAYER_EXPERIENCE: usize = 0x608;
const PLAYER_RESURRECTION_NODES: usize = 0x610;

const ITEMS_SECTION_LEN: usize = 0x6C18C;
const ITEM_LISTS: [(ItemLocation, usize, usize); 3] = [
    (ItemLocation::Inventory, 0x5A0F8, 1792),
    (ItemLocation::KeyItems, 0x610F8, 512),
    (ItemLocation::Storage, 0x6318C, 2304),
];
const ITEM_ROW_LEN: usize = 16;
const ITEM_ID_MASK: u32 = 0x0FFF_FFFF;

const GOODS_LOG_ROWS: usize = 2048;
const GOODS_LOG_ROW_LEN: usize = 8;
/// Category nibble of a goods id in the log (inventory rows use 0xB instead).
const GOODS_LOG_CATEGORY: u32 = 0x4;

const EQUIP_PROSTHETICS: [usize; 3] = [0x00, 0x08, 0x10];
const EQUIP_COMBAT_ART: usize = 0x04;
const EQUIP_ATTIRE: [usize; 4] = [0x30, 0x34, 0x38, 0x3C];
const EQUIP_QUICK_ITEMS: core::ops::Range<usize> = 0x64..0xA4;
/// The weapon row the game puts in an empty hand.
const EMPTY_HAND: u32 = 110_000;
const NINJUTSU_EQUIPPED: usize = 0x04;

const BASE_HP: u32 = 320;
const HP_PER_NECKLACE: u32 = 80;
const BASE_POSTURE: u32 = 120;
const POSTURE_PER_NECKLACE: u32 = 30;
const BEADS_PER_NECKLACE: u32 = 4;
const BASE_EMBLEM_LIMIT: u32 = 15;
/// Each Ceremonial Tanto use adds five emblems until the next rest, up to three times.
const TANTO_EMBLEMS: u32 = 5;
const TANTO_USES: u32 = 3;
/// Displayed Vitality is the stored value plus nine.
const VITALITY_OFFSET: u32 = 9;
/// Idol "found" flag to the idol's map entity, which the last-idol field stores.
const IDOL_ENTITY_OFFSET: i64 = 2950 - 10_000_000;
/// "Journey lap" flags: one global flag 50 + journey count, stopping at 57 (NG+7, where
/// difficulty stops rising). Elden Ring keeps the same flags; pinned on the corpus.
const LAP_FLAG_BASE: u32 = 50;
const LAST_LAP: u32 = 7;

const FILETIME_UNIX_EPOCH: u64 = 116_444_736_000_000_000;
const FILETIME_PER_SECOND: u64 = 10_000_000;

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 16)))]
    pub files: Vec<FileInfo>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 160)))]
    pub slots: Vec<Slot>,
}

/// One `S0000.sl2` (one per Steam account folder).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// Position among this snapshot's save files. Two Steam accounts on one PC
    /// give two files with the same relative path.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub file_index: u32,
    pub integrity: FileIntegrity,
    /// Slots the load menu shows.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub active_slots: u32,
    /// Slots deleted from the menu whose data is still in the file.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub deleted_slots_with_data: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileIntegrity {
    /// Every entry's leading MD5 matches its data.
    pub checksum_valid: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 12, max = 12)))]
    pub entries_checked: u32,
    /// Indexes of entries whose MD5 does not match (or that run past the file).
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(max = 11))))]
    pub bad_entries: Vec<u32>,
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
    /// The load card's save time, in the PC's local time zone (no offset stored).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^(2019|20[2-9]\d|21\d\d)-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])T([01]\d|2[0-3]):[0-5]\d:[0-5]\d$"
        ))
    )]
    pub saved_at_local: Option<String>,
    pub game_version: GameVersion,
    /// Version of the player data section (105 before 1.05, 106 after).
    #[cfg_attr(feature = "schemas", schemars(range(min = 105, max = 106)))]
    pub format_version: u32,
    pub playtime_seconds: u32,
    /// Completed journeys: 0 on the first playthrough, 1 in NG+ and so on.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub ng_cycle: u32,
    /// Death counter. Pinned on the corpus only: 0 on new characters and
    /// rising with play time; no public tool documents it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deaths: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_idol: Option<Named>,
    /// Map entity the character respawns at (an idol or a story spawn point).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4294967294_i64)))]
    pub respawn_point_id: Option<u32>,
    pub stats: Stats,
    pub difficulty: Difficulty,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    pub collection: Collection,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipment: Option<Equipment>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4608)))]
    pub items: Vec<Item>,
    pub integrity: SlotIntegrity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum GameVersion {
    /// Written by 1.04 or earlier (no Remnants or boss rematches).
    #[serde(rename = "pre_1_05")]
    Pre105,
    /// Written by 1.05 (the October 2020 free update) or later.
    #[serde(rename = "1_05_plus")]
    V105Plus,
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

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Counted {
    pub id: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 80)))]
    pub name: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub quantity: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Pool {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2240)))]
    pub current: u32,
    /// Current maximum, including temporary buffs.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2240)))]
    pub max: u32,
    /// Maximum from Prayer Necklaces alone.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1120)))]
    pub base: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hp: Option<Pool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posture: Option<Pool>,
    /// As the status screen shows it: 10 plus one per Prayer Necklace used.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 10, max = 20)))]
    pub vitality: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub prayer_necklaces_used: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub attack_power: Option<u32>,
    /// Sen carried (coin purses are items).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999999)))]
    pub sen: Option<u32>,
    /// Sen ever picked up; never goes down.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sen_earned_total: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kills: Option<u32>,
    /// Unspent skill points.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub skill_points: u32,
    /// Skill points ever earned, spent or not.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub skill_points_earned: Option<u32>,
    /// Progress towards the next skill point (halved on an unaided death).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub experience: Option<u32>,
    /// Experience ever gained, before death losses.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub experience_total: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 35)))]
    pub spirit_emblems: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub spirit_emblems_stored: u32,
    /// Carry limit right now: 15, one per emblem skill, five per Ceremonial Tanto use.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 15, max = 35)))]
    pub spirit_emblem_limit: Option<u32>,
    /// Healing Gourd charges after refills: 1 plus one per Gourd Seed given to Emma.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub healing_gourd_charges: Option<u32>,
    /// Charges left until the next rest.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub healing_gourd_remaining: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub resurrection_nodes: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub resurrection_charged: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub treasure_carp_scales: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Difficulty {
    /// Bell Demon held: the Sinister Burden is on.
    pub bell_demon: bool,
    /// Kuro's Charm held. In NG+ a missing charm means it was given back (harder).
    pub kuros_charm: bool,
}

/// Event flag progress. Bosses, minibosses and idols are per journey; endings,
/// Prayer Beads and Gourd Seeds carry over into NG+.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[cfg_attr(feature = "schemas", schemars(length(max = 15)))]
    pub bosses_defeated: Vec<Boss>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 15, max = 15)))]
    pub bosses_total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 37)))]
    pub minibosses_defeated: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 37, max = 37)))]
    pub minibosses_total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 55)))]
    pub idols_found: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 55, max = 55)))]
    pub idols_total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub endings: Vec<Ending>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 40)))]
    pub prayer_beads_collected: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 40, max = 40)))]
    pub prayer_beads_total: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub gourd_seeds_collected: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 9, max = 9)))]
    pub gourd_seeds_total: u32,
    /// The set journey lap flag minus 50: the journey count, capped at 7 by the game.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 7)))]
    pub lap_flag: Option<u32>,
    pub pickups: Pickups,
}

/// World item pickups (treasure, boss drops, gifts) whose pickup flag is set, out
/// of the 800 the table can read. Map pickups reset each journey; global ones
/// (flag below 10,000,000) survive New Game+.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Pickups {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 800)))]
    pub collected: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 800, max = 800)))]
    pub total: u32,
    /// Every map, in game order.
    #[cfg_attr(feature = "schemas", schemars(length(min = 9, max = 9)))]
    pub areas: Vec<AreaPickups>,
    /// The collected pickups, by map then flag.
    #[cfg_attr(feature = "schemas", schemars(length(max = 800)))]
    pub items: Vec<Pickup>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AreaPickups {
    pub area: Area,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 150)))]
    pub collected: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 150)))]
    pub total: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Pickup {
    /// The event flag the pickup sets.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99999999)))]
    pub flag: u32,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 80)))]
    pub name: &'static str,
    pub area: Area,
}

/// What the inventory says about progress.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 40)))]
    pub prayer_beads_held: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub gourd_seeds_held: u32,
    /// Boss Memories consumed for Attack Power, across all journeys.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 98)))]
    pub memories_consumed: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 17)))]
    pub memories_held: Vec<Counted>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 17)))]
    pub remnants: Vec<Counted>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 55)))]
    pub skills: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 55, max = 55)))]
    pub skills_total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 40)))]
    pub prosthetic_tools: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub prosthetic_base_tools: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 30)))]
    pub prosthetic_upgrades: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 40, max = 40)))]
    pub prosthetic_tools_total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub esoteric_texts: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub ninjutsu: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub attires: Vec<Named>,
    /// NPCs that have Dragonrot right now, one Rot Essence each.
    #[cfg_attr(feature = "schemas", schemars(length(max = 17)))]
    pub dragonrot: Vec<Named>,
    /// Goods ever obtained, one per id and sorted by id, kept after the item is
    /// used up or given away (section 1007). Covers consumables, materials,
    /// Memories, Remnants, sake and bait; key items are not logged.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub goods_obtained: Vec<Named>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    /// The three prosthetic slots (weapon ids); `None` is an empty slot.
    #[cfg_attr(feature = "schemas", schemars(length(min = 3, max = 3)))]
    pub prosthetic_tools: Vec<Option<Named>>,
    /// Weapon id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat_art: Option<Named>,
    /// Goods id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ninjutsu: Option<Named>,
    /// Head, body, arm and legs (protector ids).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub attire: Vec<Named>,
    /// Goods ids, in slot order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub quick_items: Vec<Named>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ItemCategory {
    Weapon,
    Protector,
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

/// One inventory row. Weapon rows include learned skills, combat arts and
/// prosthetic tools; protector rows are Wolf's body models.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 268435455)))]
    pub id: u32,
    /// English name; missing for internal rows the menus never show.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 80)))]
    pub name: Option<&'static str>,
    pub category: ItemCategory,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub quantity: u32,
    pub location: ItemLocation,
}

/// Checks a hand-edited save tends to break. `None` when an input is missing.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SlotIntegrity {
    /// Load card agrees with the slot on Attack Power, Vitality and map.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_matches: Option<bool>,
    /// Slot play time minus the load card's (the card is written a little earlier).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -4294967295_i64, max = 4294967295_i64)))]
    pub summary_playtime_lag_seconds: Option<i64>,
    /// Bead flags = 4 x necklaces used + beads held, and one necklace row per use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prayer_beads_consistent: Option<bool>,
    /// Seed flags = charges - 1 + seeds held.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gourd_seeds_consistent: Option<bool>,
    /// Base HP and Posture follow from Vitality.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vitality_consistent: Option<bool>,
    /// Memories consumed = Attack Power - 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attack_power_consistent: Option<bool>,
    /// Emblem limit = 15 + emblem skills (+ 5 per Tanto use).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emblem_limit_consistent: Option<bool>,
    /// The journey lap flag equals the journey count (capped at 7). Editors that change the
    /// count leave the flag behind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ng_cycle_matches_lap_flag: Option<bool>,
    /// Every held consumable, material, Memory, Remnant, sake and bait has a row in
    /// the obtained-goods log. A save editor that adds inventory rows leaves the log
    /// behind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held_goods_logged: Option<bool>,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut document = Document::default();
    for (file_index, file) in files
        .iter()
        .filter(|file| file.file_name().eq_ignore_ascii_case(SAVE_FILE_NAME))
        .enumerate()
    {
        let Ok(bytes) = file.read() else {
            continue;
        };
        if let Some((info, slots)) = read_file(file, file_index as u32, &bytes) {
            document.files.push(info);
            document.slots.extend(slots);
        }
    }
    if document.files.is_empty() {
        return None;
    }
    serde_json::to_value(document).ok()
}

fn read_file(file: &SaveFile, file_index: u32, bytes: &[u8]) -> Option<(FileInfo, Vec<Slot>)> {
    let entries = bnd4::entries(bytes)?;
    if entries.len() <= MENU_ENTRY {
        return None;
    }

    let mut payloads = Vec::with_capacity(entries.len());
    let mut bad_entries = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        match entry.bytes(bytes).and_then(bnd4::checked_payload) {
            Some((data, valid)) => {
                if !valid {
                    bad_entries.push(index as u32);
                }
                payloads.push(Some(data));
            }
            None => {
                bad_entries.push(index as u32);
                payloads.push(None);
            }
        }
    }

    let menu = payloads.get(MENU_ENTRY).copied().flatten().and_then(menu);
    let mut slots = Vec::new();
    let (mut active_slots, mut deleted) = (0, 0);
    for index in 0..SLOT_COUNT {
        let Some(data) = payloads.get(index).copied().flatten() else {
            continue;
        };
        let active = menu
            .as_ref()
            .is_some_and(|menu| menu.occupied.get(index) == Some(&1));
        let sections = sections(data);
        if !active {
            if !sections.is_empty() {
                deleted += 1;
            }
            continue;
        }
        active_slots += 1;
        let card = menu.as_ref().and_then(|menu| menu.card(index));
        if let Some(slot) = read_slot(file, file_index, index, &sections, card) {
            slots.push(slot);
        }
    }

    let info = FileInfo {
        file: file.relative_path.clone(),
        file_index,
        integrity: FileIntegrity {
            checksum_valid: bad_entries.is_empty(),
            entries_checked: entries.len() as u32,
            bad_entries,
        },
        active_slots,
        deleted_slots_with_data: deleted,
    };
    Some((info, slots))
}

#[derive(Clone, Copy)]
struct Section<'a> {
    tag: u32,
    version: u32,
    data: &'a [u8],
}

fn sections(payload: &[u8]) -> Vec<Section<'_>> {
    let mut found = Vec::new();
    // A chain opens with 0xFFFFFFFF; an unused slot is all zeros.
    if u32_le(payload, 0) != Some(CHAIN_END) {
        return found;
    }
    let mut at = CHAIN_START;
    while found.len() < MAX_SECTIONS {
        let (Some(tag), Some(version), Some(size)) = (
            u32_le(payload, at),
            u32_le(payload, at + 4),
            u32_le(payload, at + 8),
        ) else {
            break;
        };
        if tag == CHAIN_END {
            break;
        }
        let start = at + SECTION_HEADER_LEN;
        let Some(end) = usize::try_from(size)
            .ok()
            .and_then(|size| start.checked_add(size))
        else {
            break;
        };
        let Some(data) = payload.get(start..end) else {
            break;
        };
        found.push(Section { tag, version, data });
        at = end;
    }
    found
}

fn section<'a>(sections: &[Section<'a>], tag: u32) -> Option<Section<'a>> {
    sections.iter().find(|section| section.tag == tag).copied()
}

struct Menu<'a> {
    occupied: &'a [u8],
    cards: &'a [u8],
}

impl<'a> Menu<'a> {
    fn card(&self, index: usize) -> Option<&'a [u8]> {
        self.cards.get(index * CARD_LEN..(index + 1) * CARD_LEN)
    }
}

fn menu(payload: &[u8]) -> Option<Menu<'_>> {
    let slots = section(&sections(payload), MENU_SLOTS_SECTION)?.data;
    let occupied = slots.get(..SLOT_COUNT)?;
    if occupied.iter().any(|&flag| flag > 1) {
        return None;
    }
    Some(Menu {
        occupied,
        cards: slots.get(CARDS_AT..CARDS_AT + SLOT_COUNT * CARD_LEN)?,
    })
}

/// Item rows of one slot. A slot holds a few hundred, so lookups scan.
struct Inventory {
    items: Vec<Item>,
}

impl Inventory {
    fn quantity(&self, category: ItemCategory, id: u32) -> u32 {
        self.items
            .iter()
            .filter(|item| item.category == category && item.id == id)
            .fold(0u32, |sum, item| sum.saturating_add(item.quantity))
    }

    fn quantity_at(&self, location: ItemLocation, id: u32) -> u32 {
        self.items
            .iter()
            .filter(|item| {
                item.category == ItemCategory::Goods && item.location == location && item.id == id
            })
            .fold(0u32, |sum, item| sum.saturating_add(item.quantity))
    }

    fn has(&self, category: ItemCategory, id: u32) -> bool {
        self.items
            .iter()
            .any(|item| item.category == category && item.id == id)
    }

    fn named(&self, category: ItemCategory, table: &[(u32, &'static str)]) -> Vec<Named> {
        table
            .iter()
            .filter(|&&(id, _)| self.has(category, id))
            .map(|&(id, name)| Named {
                id,
                name: Some(name),
            })
            .collect()
    }

    fn counted(&self, table: &[(u32, &'static str)]) -> Vec<Counted> {
        table
            .iter()
            .filter_map(|&(id, name)| {
                let quantity = self.quantity(ItemCategory::Goods, id);
                self.has(ItemCategory::Goods, id)
                    .then_some(Counted { id, name, quantity })
            })
            .collect()
    }
}

fn read_items(section: Option<Section>) -> Inventory {
    let mut items = Vec::new();
    let Some(data) = section
        .filter(|section| section.data.len() == ITEMS_SECTION_LEN)
        .map(|section| section.data)
    else {
        return Inventory { items };
    };
    for (location, start, rows) in ITEM_LISTS {
        for row in 0..rows {
            let at = start + row * ITEM_ROW_LEN;
            let (Some(handle), Some(id), Some(quantity)) =
                (u32_le(data, at), u32_le(data, at + 4), u32_le(data, at + 8))
            else {
                break;
            };
            let category = match handle >> 28 {
                0x8 => ItemCategory::Weapon,
                0x9 => ItemCategory::Protector,
                0xB => ItemCategory::Goods,
                _ => continue,
            };
            let id = id & ITEM_ID_MASK;
            items.push(Item {
                id,
                name: item_name(category, id),
                category,
                quantity,
                location,
            });
        }
    }
    Inventory { items }
}

fn item_name(category: ItemCategory, id: u32) -> Option<&'static str> {
    let table: &[(u32, &'static str)] = match category {
        ItemCategory::Weapon => &names::WEAPONS,
        ItemCategory::Protector => &names::PROTECTORS,
        ItemCategory::Goods => &names::GOODS,
    };
    let index = table.binary_search_by_key(&id, |&(key, _)| key).ok()?;
    table.get(index).map(|&(_, name)| name)
}

fn named_item(category: ItemCategory, id: u32) -> Named {
    Named {
        id,
        name: item_name(category, id),
    }
}

/// The obtained-goods log, or `None` when the section is missing.
fn goods_obtained(section: Option<Section>) -> Option<Vec<Named>> {
    let data = section?.data;
    let count = usize::try_from(u32_le(data, 0)?).ok()?.min(GOODS_LOG_ROWS);
    Some(
        (0..count)
            .filter_map(|row| u32_le(data, 4 + row * GOODS_LOG_ROW_LEN))
            .filter(|&handle| handle >> 28 == GOODS_LOG_CATEGORY)
            .map(|handle| named_item(ItemCategory::Goods, handle & ITEM_ID_MASK))
            .collect(),
    )
}

/// Goods the log always lists while they are held (pinned on the corpus):
/// Spirit Emblems, consumables, Memories, Remnants, Dragon's Blood Droplets,
/// materials, sake, bait and Treasure Carp Scales, but not empty containers.
fn always_logged(id: u32) -> bool {
    matches!(
        id,
        1000 | 3000..=3999 | 5200..=5400 | 5600 | 6000..=6499 | 9100..=9105 | 9180..=9182 | 10000
    ) && !goods::EMPTY_CONTAINERS.contains(&id)
}

/// The event flag region of section 1000.
struct Flags<'a>(&'a [u8]);

impl<'a> Flags<'a> {
    fn new(section: Option<Section<'a>>) -> Option<Self> {
        let data = section?.data;
        let len = usize::try_from(u32_le(data, FLAG_REGION_LEN_AT)?).ok()?;
        if len != FLAG_CATEGORIES * FLAG_CATEGORY_LEN {
            return None;
        }
        Some(Self(
            data.get(FLAG_REGION_AT..FLAG_REGION_AT.checked_add(len)?)?,
        ))
    }

    fn get(&self, id: u32) -> Option<bool> {
        let group_base = match (id / 10_000_000) % 10 {
            0 => 0,
            1 => 1,
            2 => 34,
            5 => 67,
            6 => 100,
            7 => 133,
            _ => return None,
        };
        let area = (id / 100_000) % 100;
        let block = (id / 10_000) % 10;
        let category = if area >= 90 || area + block == 0 {
            0
        } else if group_base == 0 {
            // Group 0 keeps only its global category in the save.
            return None;
        } else {
            tables::MAPS
                .iter()
                .find(|&&((a, b), _, _)| u32::from(a) == area && u32::from(b) == block)?
                .2
        };
        let local = (id % 1000) as usize;
        let at = (group_base + category) * FLAG_CATEGORY_LEN
            + ((id / 1000) % 10) as usize * FLAG_BLOCK_LEN
            + local / 32 * 4;
        Some((u32_le(self.0, at)? >> (31 - local % 32)) & 1 == 1)
    }

    fn is_set(&self, id: u32) -> bool {
        self.get(id) == Some(true)
    }

    fn count(&self, ids: &[u32]) -> u32 {
        ids.iter().filter(|&&id| self.is_set(id)).count() as u32
    }
}

fn read_slot(
    file: &SaveFile,
    file_index: u32,
    index: usize,
    sections: &[Section],
    card: Option<&[u8]>,
) -> Option<Slot> {
    let info = section(sections, GAME_INFO_SECTION)?;
    let player = section(sections, PLAYER_SECTION)?;
    let info = info.data;
    let inventory = read_items(section(sections, ITEMS_SECTION));
    let flags = Flags::new(section(sections, FLAGS_SECTION));
    let p = player.data;

    let game_version =
        if section(sections, GOTY_SECTION).is_some() || player.version >= GOTY_PLAYER_VERSION {
            GameVersion::V105Plus
        } else {
            GameVersion::Pre105
        };

    let stored_vitality = u32_le(p, PLAYER_VITALITY);
    let vitality = stored_vitality.map(|value| value.saturating_add(VITALITY_OFFSET));
    let necklaces_used = stored_vitality.map(|value| value.saturating_sub(1));
    let attack_power = u32_le(p, PLAYER_ATTACK);
    let gourd_charges = p.get(PLAYER_GOURD_CHARGES).map(|&value| u32::from(value));
    let emblem_limit = u16_le(p, PLAYER_EMBLEM_LIMIT).map(u32::from);
    let playtime = u32_le(info, INFO_PLAYTIME)?;
    let ng_cycle = u32_le(info, INFO_JOURNEY)?;
    let map = u32_le(info, INFO_MAP);

    let stats = Stats {
        hp: pool(p, PLAYER_HP),
        posture: pool(p, PLAYER_POSTURE),
        vitality,
        prayer_necklaces_used: necklaces_used,
        attack_power,
        sen: u32_le(p, PLAYER_SEN),
        sen_earned_total: u32_le(p, PLAYER_SEN_EARNED),
        kills: u32_le(p, PLAYER_KILLS),
        skill_points: inventory.quantity_at(ItemLocation::Inventory, goods::SKILL_POINT),
        skill_points_earned: u32_le(p, PLAYER_SKILL_POINTS_EARNED),
        experience: u32_le(p, PLAYER_EXPERIENCE),
        experience_total: u32_le(p, PLAYER_EXPERIENCE_TOTAL),
        spirit_emblems: inventory.quantity_at(ItemLocation::Inventory, goods::SPIRIT_EMBLEM),
        spirit_emblems_stored: inventory.quantity_at(ItemLocation::Storage, goods::SPIRIT_EMBLEM),
        spirit_emblem_limit: emblem_limit,
        healing_gourd_charges: gourd_charges,
        healing_gourd_remaining: inventory
            .quantity_at(ItemLocation::Inventory, goods::HEALING_GOURD),
        resurrection_nodes: u32_le(p, PLAYER_RESURRECTION_NODES),
        resurrection_charged: inventory.quantity(ItemCategory::Goods, goods::REGENERATIVE_POWER),
        treasure_carp_scales: inventory.quantity(ItemCategory::Goods, goods::TREASURE_CARP_SCALE),
    };

    let beads_held = inventory.quantity(ItemCategory::Goods, goods::PRAYER_BEAD);
    let seeds_held = inventory.quantity(ItemCategory::Goods, goods::GOURD_SEED);
    let goods_log = goods_obtained(section(sections, GOODS_LOG_SECTION));
    let held_goods_logged = goods_log.as_ref().map(|log| {
        inventory
            .items
            .iter()
            .filter(|item| item.category == ItemCategory::Goods && always_logged(item.id))
            .all(|item| log.iter().any(|logged| logged.id == item.id))
    });
    let collection = collection(
        &inventory,
        beads_held,
        seeds_held,
        goods_log.unwrap_or_default(),
    );
    let progress = flags.as_ref().map(|flags| progress(flags, &inventory));

    let integrity = SlotIntegrity {
        summary_matches: card.map(|card| {
            u32_le(card, CARD_ATTACK) == attack_power
                && u32_le(card, CARD_VITALITY) == vitality
                && u32_le(card, CARD_MAP) == map
        }),
        summary_playtime_lag_seconds: card
            .and_then(|card| u32_le(card, CARD_PLAYTIME))
            .map(|card_playtime| i64::from(playtime) - i64::from(card_playtime)),
        prayer_beads_consistent: match (progress.as_ref(), necklaces_used) {
            (Some(progress), Some(used)) => {
                let necklace_rows = goods::PRAYER_NECKLACES
                    .filter(|&id| inventory.has(ItemCategory::Goods, id))
                    .count() as u32;
                Some(
                    u64::from(progress.prayer_beads_collected)
                        == u64::from(used) * u64::from(BEADS_PER_NECKLACE) + u64::from(beads_held)
                        && necklace_rows == used,
                )
            }
            _ => None,
        },
        gourd_seeds_consistent: match (progress.as_ref(), gourd_charges) {
            (Some(progress), Some(charges)) => Some(
                charges >= 1
                    && u64::from(progress.gourd_seeds_collected)
                        == u64::from(charges - 1) + u64::from(seeds_held),
            ),
            _ => None,
        },
        vitality_consistent: match (&stats.hp, &stats.posture, necklaces_used) {
            (Some(hp), Some(posture), Some(used)) => Some(
                u64::from(hp.base)
                    == u64::from(BASE_HP) + u64::from(used) * u64::from(HP_PER_NECKLACE)
                    && u64::from(posture.base)
                        == u64::from(BASE_POSTURE)
                            + u64::from(used) * u64::from(POSTURE_PER_NECKLACE),
            ),
            _ => None,
        },
        attack_power_consistent: attack_power
            .map(|power| power >= 1 && collection.memories_consumed == power - 1),
        emblem_limit_consistent: emblem_limit.map(|limit| {
            let skills = tables::EMBLEM_SKILLS
                .iter()
                .filter(|&&id| inventory.has(ItemCategory::Weapon, id))
                .count() as u32;
            let base = BASE_EMBLEM_LIMIT + skills;
            (0..=TANTO_USES).any(|uses| limit == base + uses * TANTO_EMBLEMS)
        }),
        ng_cycle_matches_lap_flag: progress
            .as_ref()
            .map(|progress| progress.lap_flag == Some(ng_cycle.min(LAST_LAP))),
        held_goods_logged,
    };

    Some(Slot {
        file: file.relative_path.clone(),
        file_index,
        slot: index as u32 + 1,
        saved_at_local: card
            .and_then(|card| u64_le(card, CARD_SAVED_AT))
            .and_then(filetime_text),
        game_version,
        format_version: player.version,
        playtime_seconds: playtime,
        ng_cycle,
        deaths: u32_le(info, INFO_DEATHS),
        location: map.filter(|&map| map != 0 && map != u32::MAX).map(location),
        last_idol: u32_le(info, INFO_LAST_IDOL).and_then(idol),
        respawn_point_id: u32_le(info, INFO_RESPAWN_POINT).filter(|&id| id != 0 && id != u32::MAX),
        stats,
        difficulty: Difficulty {
            bell_demon: inventory.has(ItemCategory::Goods, goods::BELL_DEMON),
            kuros_charm: inventory.has(ItemCategory::Goods, goods::KUROS_CHARM),
        },
        progress,
        collection,
        equipment: equipment(
            section(sections, EQUIPMENT_SECTION),
            section(sections, NINJUTSU_SECTION),
        ),
        // The game fills empty hands with a "bare hands" weapon row.
        items: inventory
            .items
            .into_iter()
            .filter(|item| !(item.category == ItemCategory::Weapon && item.id == EMPTY_HAND))
            .collect(),
        integrity,
    })
}

fn pool(data: &[u8], at: usize) -> Option<Pool> {
    Some(Pool {
        current: u32_le(data, at)?,
        max: u32_le(data, at + 4)?,
        base: u32_le(data, at + 8)?,
    })
}

fn collection(
    inventory: &Inventory,
    beads_held: u32,
    seeds_held: u32,
    goods_obtained: Vec<Named>,
) -> Collection {
    let prosthetic_tools = inventory.named(ItemCategory::Weapon, &tables::PROSTHETIC_TOOLS);
    let prosthetic_base_tools = prosthetic_tools
        .iter()
        .filter(|tool| tool.id % 1000 == 0)
        .count() as u32;
    Collection {
        prayer_beads_held: beads_held,
        gourd_seeds_held: seeds_held,
        memories_consumed: inventory.quantity(ItemCategory::Goods, goods::MEMORIES_CONSUMED),
        memories_held: inventory.counted(&tables::BOSS_MEMORIES),
        remnants: inventory.counted(&tables::REMNANTS),
        skills: inventory.named(ItemCategory::Weapon, &tables::SKILLS),
        skills_total: tables::SKILLS.len() as u32,
        prosthetic_upgrades: prosthetic_tools.len() as u32 - prosthetic_base_tools,
        prosthetic_base_tools,
        prosthetic_tools,
        prosthetic_tools_total: tables::PROSTHETIC_TOOLS.len() as u32,
        esoteric_texts: inventory.named(ItemCategory::Goods, &tables::ESOTERIC_TEXTS),
        ninjutsu: inventory.named(ItemCategory::Goods, &tables::NINJUTSU),
        attires: inventory.named(ItemCategory::Goods, &tables::ATTIRES),
        dragonrot: inventory.named(ItemCategory::Goods, &tables::ROT_ESSENCES),
        goods_obtained,
    }
}

fn progress(flags: &Flags, inventory: &Inventory) -> Progress {
    let minibosses_defeated = tables::MINIBOSSES
        .iter()
        .filter(|&&(id, _)| {
            flags.is_set(id)
                || tables::MINIBOSS_FALLBACKS
                    .iter()
                    .any(|&(miniboss, fallback, gate)| {
                        miniboss == id
                            && gate.is_none_or(|item| inventory.has(ItemCategory::Goods, item))
                            && flags.is_set(fallback)
                    })
        })
        .map(|&(id, name)| Named {
            id,
            name: Some(name),
        })
        .collect();
    Progress {
        bosses_defeated: tables::BOSSES
            .iter()
            .filter(|&&(id, _)| flags.is_set(id))
            .map(|&(_, boss)| boss)
            .collect(),
        bosses_total: tables::BOSSES.len() as u32,
        minibosses_defeated,
        minibosses_total: tables::MINIBOSSES.len() as u32,
        idols_found: tables::IDOLS
            .iter()
            .filter(|&&(id, _)| flags.is_set(id))
            .map(|&(id, name)| Named {
                id,
                name: Some(name),
            })
            .collect(),
        idols_total: tables::IDOLS.len() as u32,
        endings: tables::ENDINGS
            .iter()
            .filter(|&&(id, _)| flags.is_set(id))
            .map(|&(_, ending)| ending)
            .collect(),
        prayer_beads_collected: flags.count(&tables::PRAYER_BEAD_FLAGS),
        prayer_beads_total: tables::PRAYER_BEAD_FLAGS.len() as u32,
        gourd_seeds_collected: flags.count(&tables::GOURD_SEED_FLAGS),
        gourd_seeds_total: tables::GOURD_SEED_FLAGS.len() as u32,
        lap_flag: (0..=LAST_LAP)
            .rev()
            .find(|&lap| flags.is_set(LAP_FLAG_BASE + lap)),
        pickups: pickups(flags),
    }
}

fn pickups(flags: &Flags) -> Pickups {
    let items: Vec<Pickup> = pickups::PICKUPS
        .iter()
        .filter(|&&(flag, _, _)| flags.is_set(flag))
        .map(|&(flag, name, area)| Pickup { flag, name, area })
        .collect();
    let areas = tables::MAPS
        .iter()
        .map(|&(_, area, _)| AreaPickups {
            area,
            collected: items.iter().filter(|item| item.area == area).count() as u32,
            total: pickups::PICKUPS
                .iter()
                .filter(|&&(_, _, pickup_area)| pickup_area == area)
                .count() as u32,
        })
        .collect();
    Pickups {
        collected: items.len() as u32,
        total: pickups::PICKUPS.len() as u32,
        areas,
        items,
    }
}

fn equipment(section: Option<Section>, ninjutsu: Option<Section>) -> Option<Equipment> {
    let data = section?.data;
    let weapon = |at: usize| {
        u32_le(data, at)
            .filter(|&id| id != EMPTY_HAND && id != u32::MAX)
            .map(|id| named_item(ItemCategory::Weapon, id))
    };
    let prosthetic_tools = EQUIP_PROSTHETICS.iter().map(|&at| weapon(at)).collect();
    let attire = EQUIP_ATTIRE
        .iter()
        .filter_map(|&at| u32_le(data, at))
        .filter(|&id| id != u32::MAX)
        .map(|id| named_item(ItemCategory::Protector, id & ITEM_ID_MASK))
        .collect();
    let quick_items = EQUIP_QUICK_ITEMS
        .step_by(4)
        .filter_map(|at| u32_le(data, at))
        .filter(|&id| id != u32::MAX && id != 0)
        .map(|id| named_item(ItemCategory::Goods, id & ITEM_ID_MASK))
        .collect();
    Some(Equipment {
        prosthetic_tools,
        combat_art: weapon(EQUIP_COMBAT_ART),
        ninjutsu: ninjutsu
            .and_then(|section| u32_le(section.data, NINJUTSU_EQUIPPED))
            .filter(|&id| id != u32::MAX && id != 0)
            .map(|id| named_item(ItemCategory::Goods, id)),
        attire,
        quick_items,
    })
}

fn location(map: u32) -> Location {
    let [d, c, b, a] = map.to_le_bytes();
    Location {
        map_id: format!("m{a:02}_{b:02}_{c:02}_{d:02}"),
        area: tables::MAPS
            .iter()
            .find(|&&(key, _, _)| key == (a, b))
            .map(|&(_, area, _)| area),
    }
}

fn idol(entity: u32) -> Option<Named> {
    if entity == 0 || entity == u32::MAX {
        return None;
    }
    let name = tables::IDOLS
        .iter()
        .find(|&&(flag, _)| i64::from(flag) + IDOL_ENTITY_OFFSET == i64::from(entity))
        .map(|&(_, name)| name);
    Some(Named { id: entity, name })
}

/// A FILETIME as `YYYY-MM-DDTHH:MM:SS`, or `None` outside 2019-2199 (the game
/// came out in 2019).
fn filetime_text(filetime: u64) -> Option<String> {
    let seconds = filetime.checked_sub(FILETIME_UNIX_EPOCH)? / FILETIME_PER_SECOND;
    let days = i64::try_from(seconds / 86_400).ok()?;
    let rest = seconds % 86_400;
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    if !(2019..2200).contains(&year) {
        return None;
    }
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    ))
}
