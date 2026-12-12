//! Dark Souls: Remastered. `DRAKS0005.sl2` (and the `.co2` backup or renamed copies) is a
//! BND4 archive of eleven entries: ten character slots (USER_DATA000-009) and the system
//! entry (USER_DATA010). Each entry is an MD5 of the rest, a 16-byte IV, then AES-128-CBC
//! data under one fixed game-wide key. The plaintext starts with a u32 length (0x60000) and
//! ends with PKCS#7 padding; every offset below counts from the length word.
//!
//! A character slot:
//! - 0x04 save format (0x46 or 0x47; 0x46 slots carry no creation time), 0x08 the current
//!   map as bytes `DD CC BB AA`, 0x0C in-game time in milliseconds.
//! - 0x10 a table of ten `(offset, size)` sections. S1 is the player data and ends with the
//!   learned gestures and the visited play regions; S3 is the last death (bloodstain);
//!   S4 holds the cycle (NG+) count; S5 is the event flags (a u32 header, then the flag
//!   bits), with the death counter and the last warp point just before it; S8 is a chain of
//!   `[type][size]` blocks where type 8 is the bonfire list.
//! - S3, packed from byte 5: the bloodstain position (three f32) and rotation (three f32),
//!   the death position and the camera rotation, then from 0x35 an unused -1, the humanity
//!   and souls left at the bloodstain (-1 once picked up), and the bloodstain map as bytes
//!   `DD CC BB AA` (all -1 before the first death).
//! - Player data from 0x64: HP and stamina pools, the eight attributes, humanity, level,
//!   souls, the souls-earned total, the name (13 UTF-16 units), gender, class, physique,
//!   gift, online counters, resistances, covenant, Estus level and the creation time and
//!   version. Then equipment indexes and ids from 0x298, the inventory (2048 rows of 28
//!   bytes) from 0x360, attuned spells from 0xE364 and the Bottomless Box (2048 rows of 32
//!   bytes) from 0xE490.
//! - Event flags: id `GAAASNNN` (group, area, section, number) is bit `31 - NNN % 32` of the
//!   little-endian word at `group base + area index * 0x500 + section * 128 + NNN / 32 * 4`.
//!
//! The system entry holds the last loaded slot and one load-menu card per slot (name, level,
//! play time, souls earned, map), which the game writes separately from the slot.
//!
//! Achievement files from Steam emulators (Goldberg `achievements.json`, CODEX and
//! OnlineFix `.ini`) are read too. Display settings, key bindings, network settings and
//! `steam_autocloud.vdf` (an account id) are not gameplay and are skipped.
//!
//! Sources (facts only, no code copied):
//! - Container, key, MD5 and IV: pawREP/Dark-Souls-Remastered-SL2-Unpacker (MIT) and
//!   alfizari/Dark-Souls-Remastered-Save-Editor (Apache-2.0); BND4 headers as in `bnd4.rs`.
//! - Player data names: tarvitz/dsfp (MIT), JohrnaJohrna/RemasterCETable (PlayerGameData,
//!   GameDataMan; memory offset + 0x50 = save offset), DavidBarscheski/DSR-Switch-Save-Editor
//!   `SAVE_FORMAT.md` (MIT, inventory rows) and CapitaineToinon/dsr-savefiles (in-game time).
//! - Event flag arithmetic: FrankvdStam/SoulSplitter (GPL-3.0, facts only), the same
//!   formula darthdemono/sl2-analyzer `tools/gen_ds1_known_flags.py` (Apache-2.0) uses.
//!   Flag, bonfire, gesture and item tables and their sources: `tables.rs`, `items.rs`.
//! - Section table, deaths, cycle count, bonfire list, visited regions, gestures, Estus
//!   level, covenant history, the last death and the system cards were pinned on the
//!   corpus.

mod items;
mod tables;

use serde::Serialize;
use serde_json::Value;

use crate::bytes::{u16_le, u32_le, u64_le};
use crate::formats::aes::Aes128Decryptor;
use crate::formats::bnd4;
use crate::{Game, SaveFile};

use tables::{
    AREA_COUNT, ASYLUM_CELL_NAME, ASYLUM_CELL_WARPS, Area, BONFIRES, BOSSES, BonfireState, Boss,
    CLASSES, COVENANTS, Class, Covenant, GIFTS, Gender, Gesture, Gift, INFUSIONS, Infusion,
    NPC_COUNT, NPC_FLAGS, Npc, NpcEvent, NpcFlag, NpcState, PHYSIQUES, PROGRESS, Physique,
    Progress,
};

pub const GAME: Game = Game {
    slug: "dark-souls-remastered",
    contract_version: 1,
    steam_app_ids: &["570940"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Fixed key every PC copy uses (published by the save tools above).
const KEY: [u8; 16] = [
    0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF, 0xFE, 0xDC, 0xBA, 0x98, 0x76, 0x54, 0x32, 0x10,
];
const DECRYPTOR: Aes128Decryptor = Aes128Decryptor::new(&KEY);

const MAIN_FILE_NAME: &str = "draks0005.sl2";
const ENTRY_COUNT: usize = 11;
const SLOT_COUNT: usize = 10;
const SYSTEM_ENTRY: usize = 10;
const IV_LEN: usize = 16;
const BLOCK_LEN: usize = 16;
/// Entries hold 0x60010 bytes of ciphertext; anything far larger is not a save.
const MAX_CIPHER_LEN: usize = 0x80000;
/// Achievement files are a few KiB.
const MAX_ACHIEVEMENT_FILE: u64 = 1 << 20;
const MAX_FILES: usize = 16;

// Slot header.
const SAVE_FORMAT: usize = 0x04;
const MAP: usize = 0x08;
const PLAY_TIME_MS: usize = 0x0C;
const SECTION_TABLE: usize = 0x10;
const SECTIONS: usize = 10;

// Player data.
const HP: usize = 0x64;
const STAMINA: usize = 0x80;
const VITALITY: usize = 0x90;
const ATTUNEMENT: usize = 0x98;
const ENDURANCE: usize = 0xA0;
const STRENGTH: usize = 0xA8;
const DEXTERITY: usize = 0xB0;
const INTELLIGENCE: usize = 0xB8;
const FAITH: usize = 0xC0;
const HUMANITY: usize = 0xD4;
const RESISTANCE: usize = 0xD8;
const LEVEL: usize = 0xE0;
const SOULS: usize = 0xE4;
const SOULS_EARNED: usize = 0xE8;
const FORM: usize = 0xF4;
const FORM_HOLLOW: u32 = 8;
const NAME: usize = 0xF8;
const NAME_UNITS: usize = 14;
const GENDER: usize = 0x11A;
const CLASS: usize = 0x11E;
const PHYSIQUE: usize = 0x11F;
const GIFT: usize = 0x120;
const MULTIPLAYER_COUNT: usize = 0x124;
const COOP_SUCCESSES: usize = 0x128;
const INVASION_SUCCESSES: usize = 0x12C;
const POISON_RESIST: usize = 0x150;
const BLEED_RESIST: usize = 0x154;
const TOXIC_RESIST: usize = 0x158;
const CURSE_RESIST: usize = 0x15C;
const COVENANT: usize = 0x163;
const CURSE_STATE: usize = 0x167;
const ESTUS_LEVEL: usize = 0x16A;
const COVENANT_HISTORY: usize = 0x170;
const CREATED_AT: usize = 0x1A0;
const CREATED_VERSION: usize = 0x1A8;
const CREATED_VERSION_LEN: usize = 8;

// Equipped item ids.
const EQUIP_LEFT_1: usize = 0x304;
const EQUIP_RIGHT_1: usize = 0x308;
const EQUIP_LEFT_2: usize = 0x30C;
const EQUIP_RIGHT_2: usize = 0x310;
const EQUIP_ARROWS_1: usize = 0x314;
const EQUIP_BOLTS_1: usize = 0x318;
const EQUIP_ARROWS_2: usize = 0x31C;
const EQUIP_BOLTS_2: usize = 0x320;
const EQUIP_HEAD: usize = 0x324;
const EQUIP_BODY: usize = 0x328;
const EQUIP_HANDS: usize = 0x32C;
const EQUIP_LEGS: usize = 0x330;
const EQUIP_RING_LEFT: usize = 0x338;
const EQUIP_RING_RIGHT: usize = 0x33C;
const EQUIP_QUICK_ITEMS: usize = 0x340;
const QUICK_ITEM_SLOTS: usize = 5;

const INVENTORY: usize = 0x360;
const INVENTORY_ROWS: usize = 2048;
const INVENTORY_ROW_LEN: usize = 28;
const ATTUNEMENT_SLOTS_AT: usize = 0xE364;
const ATTUNEMENT_SLOTS: usize = 12;
const BOX: usize = 0xE490;
const BOX_ROWS: usize = 2048;
const BOX_ROW_LEN: usize = 32;

// Tail of the player data section.
const GESTURES_AT: usize = 0x1E498;
const GESTURE_COUNT: usize = 15;
const REGION_COUNT: usize = 0x1E4D8;
const REGIONS: usize = 0x1E4DC;
const MAX_REGIONS: usize = 512;
/// Player data size without the visited-region list.
const PLAYER_SECTION_BASE: usize = 0x1E480;

// Section indexes and fixed relations between them (checked on every corpus slot).
const S_ALL: usize = 0;
const S_PLAYER: usize = 1;
const S_EXTRA: usize = 2;
const S_DEATH_SPOT: usize = 3;
const S_CYCLE: usize = 4;
const S_FLAGS: usize = 5;
const S_MAP_STATE: usize = 6;
const S_NET: usize = 8;
const S_TAIL: usize = 9;
const PLAYER_SECTION_AT: usize = 0x5C;
const ALL_EXTRA_LEN: usize = 0xCE1;
const DEATH_SPOT_AFTER_PLAYER: usize = 0x40;
const DEATH_SPOT_LEN: usize = 0x8E;
const CYCLE_AFTER_PLAYER: usize = 0xCE;
const CYCLE_LEN: usize = 8;
const EXTRA_AFTER_PLAYER: usize = 0xD6;
const EXTRA_LEN: usize = 0x40;
const FLAGS_LEN: usize = 0x16D01;
const NET_LEN: usize = 0x20004;
const TAIL_LEN: usize = 0x2C;
const CYCLE_COUNT_AT: usize = 4;
/// The death counter and the last warp point sit just before the flag section.
const DEATHS_BEFORE_FLAGS: usize = 0x0D;
// Last death (S3), packed from byte 5.
const DEATH_BLOODSTAIN_POSITION: usize = 0x05;
const DEATH_POSITION: usize = 0x1D;
const DEATH_HUMANITY: usize = 0x39;
const DEATH_SOULS: usize = 0x3D;
const DEATH_MAP: usize = 0x41;
/// Map coordinates stay within a few thousand units; anything past this is not a position.
const MAX_COORDINATE: f32 = 10_000.0;
const WARP_BEFORE_FLAGS: usize = 0x05;
const FLAG_BITS_AT: usize = 4;

const NET_CHAIN_AT: usize = 8;
const NET_CHAIN_END: u32 = 0xFFFF;
const NET_BONFIRES: u32 = 8;
const MAX_NET_BLOCKS: usize = 64;
const BONFIRE_ROW_LEN: usize = 20;
/// Every block ends with an 8-byte trailer the rows do not use.
const NET_BLOCK_TRAILER: usize = 8;
const MAX_BONFIRES: usize = 128;

const FLAG_GROUPS: [(u32, usize); 5] = [(0, 0), (1, 0x500), (5, 0x5F00), (6, 0xB900), (7, 0x11300)];
const FLAG_AREAS: [u32; 18] = [
    0, 100, 101, 102, 110, 120, 121, 130, 131, 132, 140, 141, 150, 151, 160, 170, 180, 181,
];
const FLAG_AREA_LEN: usize = 0x500;
const FLAG_SECTION_LEN: usize = 128;

// System entry.
const LAST_SLOT: usize = 0x49;
const NO_SLOT: u8 = 0xFF;
const CARDS_AT: usize = 0xC0;
const CARD_LEN: usize = 0x190;
const CARD_NAME: usize = 0x04;
const CARD_LEVEL: usize = 0x28;
const CARD_PLAY_TIME: usize = 0x2C;
const CARD_SOULS_EARNED: usize = 0x30;
const CARD_MAP: usize = 0x34;
const CARD_PLACE: usize = 0x38;

// Item kinds as the inventory stores them.
const KIND_WEAPON: u32 = 0x0000_0000;
const KIND_ARMOR: u32 = 0x1000_0000;
const KIND_RING: u32 = 0x2000_0000;
const KIND_GOODS: u32 = 0x4000_0000;
const KIND_MASK: u32 = 0xF000_0000;
const EMPTY: u32 = u32::MAX;
/// Bare hands and the four "no armor" pieces the game keeps as items.
const FISTS: u32 = 900_000;
const NO_ARMOR: [u32; 4] = [900_000, 901_000, 902_000, 903_000];
const PYROMANCY_FLAME: u32 = 1_330_000;
const PYROMANCY_FLAME_ASCENDED: u32 = 1_332_000;
const FLAME_LEVEL_STEP: u32 = 100;
const MAX_FLAME_LEVEL: u32 = 15;
const ESTUS_EMPTY: u32 = 200;
const ESTUS_LAST: u32 = 215;

const FILETIME_UNIX_EPOCH: u64 = 116_444_736_000_000_000;
const FILETIME_PER_SECOND: u64 = 10_000_000;
const ACHIEVEMENT_PREFIX: &str = "ACHIEVEMENT_FRPG_ACHIEVEMENTS_";
const ACHIEVEMENT_COUNT: u32 = 41;

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 16)))]
    pub files: Vec<FileInfo>,
    /// Every character, in file then slot order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 160)))]
    pub slots: Vec<Slot>,
    /// Slots holding data but no character (every attribute 0, no name).
    #[cfg_attr(feature = "schemas", schemars(length(max = 160)))]
    pub blank_slots: Vec<BlankSlot>,
    /// Steam-emulator achievement files; empty for a store copy.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub achievements: Vec<AchievementFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FileVariant {
    /// `DRAKS0005.sl2`, the file the game loads.
    Save,
    /// `DRAKS0005.co2`, the backup the game keeps next to it.
    Backup,
    /// Any other `.sl2`, such as a copy the player made.
    Copy,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    /// File name only: the folder above it is the Steam account id.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub file: String,
    /// Position among this snapshot's save files (sorted by path); several Steam accounts
    /// give several files with the same name.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub file_index: u32,
    pub variant: FileVariant,
    /// The file's last write time (Unix ms); the slots carry no save time of their own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_modified_at_ms: Option<i64>,
    pub integrity: FileIntegrity,
    /// Slots that hold any data (characters and blank slots).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub used_slots: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub menu: Option<Menu>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileIntegrity {
    /// Every entry's leading MD5 matches its IV and ciphertext.
    pub checksum_valid: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 11, max = 11)))]
    pub entries_checked: u32,
    /// Indexes of entries whose MD5 does not match (or that run past the file).
    #[cfg_attr(feature = "schemas", schemars(length(max = 11)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(max = 10))))]
    pub bad_entries: Vec<u32>,
    /// Every entry decrypts to a 0x60000 length word and valid PKCS#7 padding.
    pub decryption_valid: bool,
}

/// The system entry (USER_DATA010).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Menu {
    /// Slot the game loaded last (1-10).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub last_slot: Option<u32>,
    /// Load-menu cards. The game updates them on its own schedule, so they can trail the slot.
    #[cfg_attr(feature = "schemas", schemars(length(max = 10)))]
    pub cards: Vec<MenuCard>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MenuCard {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub slot: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 13)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 713)))]
    pub level: u32,
    pub play_time_seconds: u32,
    pub souls_earned_total: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^m\d{2}_\d{2}_\d{2}_\d{2}$"))
    )]
    pub map_id: Option<String>,
    /// Location name id the card shows (map * 100 + block * 10 + part, for example 1020
    /// for Firelink Shrine).
    pub place_id: u32,
    /// The slot it describes holds data. A card without one belongs to a deleted character.
    pub slot_has_data: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BlankSlot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub file_index: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub slot: u32,
    pub play_time_seconds: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub file_index: u32,
    /// 1-10, the load menu position.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub slot: u32,
    /// The file's last write time (Unix ms).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_modified_at_ms: Option<i64>,
    /// Character creation time in the PC's local time zone (no offset stored).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^(2018|2019|20[2-9]\d|21\d\d)-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])T([01]\d|2[0-3]):[0-5]\d:[0-5]\d$"
        ))
    )]
    pub created_at_local: Option<String>,
    /// Game version that created the character, such as `1.03.1`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^\d{1,2}\.\d{1,2}(\.\d{1,2})?$"))
    )]
    pub created_with_version: Option<String>,
    /// Slot data format: 70 or 71 (71 adds the creation time and version).
    #[cfg_attr(feature = "schemas", schemars(range(min = 70, max = 71)))]
    pub save_format: u32,
    pub play_time_seconds: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 13)))]
    pub name: String,
    pub gender: Gender,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<Class>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub physique: Option<Physique>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gift: Option<Gift>,
    // Fextralife "Level": Sorcerer reaches 713, the highest of any class.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 713)))]
    pub level: u32,
    pub attributes: Attributes,
    /// Souls held. The HUD shows nine digits.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999_999_999)))]
    pub souls: u32,
    /// Souls ever earned (never decreases).
    pub souls_earned_total: u32,
    /// Soft humanity (the counter on the HUD).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub humanity: u32,
    pub hollow: bool,
    /// Under the Curse status (max HP halved).
    pub cursed: bool,
    pub hp: Pool,
    pub stamina: Pool,
    pub resistances: Resistances,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub covenant: Option<Covenant>,
    /// Covenants this character has belonged to (one bit each, the current one included).
    #[cfg_attr(feature = "schemas", schemars(length(max = 10)))]
    pub covenant_history: Vec<Covenant>,
    pub online: Online,
    /// Completed cycles: 0 on the first playthrough, 1 in NG+ and so on. Difficulty stops
    /// rising at NG+6 but the count keeps going; 999 is a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub ng_cycle: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deaths: Option<u32>,
    pub estus: Estus,
    pub location: Location,
    /// Where the character respawns: the last bonfire rested at (or the Asylum cell).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_bonfire: Option<Named>,
    /// Souls and humanity left at the bloodstain, and where the character last died.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_death: Option<LastDeath>,
    /// Every bonfire the save keeps a record for, lit or not.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub bonfires: Vec<Bonfire>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub bonfires_lit: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub bonfires_kindled: u32,
    /// Named bonfires in the game (the base game, the DLC and the Remastered addition).
    #[cfg_attr(feature = "schemas", schemars(range(min = 44, max = 44)))]
    pub bonfires_total: u32,
    /// Bosses killed in the current cycle (the flags reset on NG+).
    #[cfg_attr(feature = "schemas", schemars(length(max = 26)))]
    pub bosses_defeated: Vec<Boss>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 26)))]
    pub bosses_defeated_count: u32,
    /// Bosses in the game, the DLC included.
    #[cfg_attr(feature = "schemas", schemars(range(min = 26, max = 26)))]
    pub bosses_total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 36)))]
    pub progress: Vec<Progress>,
    /// NPCs with a known fate or questline step, in table order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 11)))]
    pub npcs: Vec<NpcStatus>,
    /// Play regions entered, in first-visit order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub regions_visited: Vec<Region>,
    /// Areas of the visited regions, in first-visit order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 17)))]
    pub areas_visited: Vec<Area>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 17, max = 17)))]
    pub areas_total: u32,
    /// Gestures known, in the save's order (the first six are known from the start).
    #[cfg_attr(feature = "schemas", schemars(length(max = 15)))]
    pub gestures_learned: Vec<Gesture>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 15, max = 15)))]
    pub gestures_total: u32,
    pub equipment: Equipment,
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub attuned_spells: Vec<AttunedSpell>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub inventory: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub bottomless_box: Vec<Item>,
    pub integrity: SlotIntegrity,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Attributes {
    // Fextralife "Stats": attributes go up to 99; the lowest starting value of any class is 8.
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 99)))]
    pub vitality: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 99)))]
    pub attunement: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 99)))]
    pub endurance: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 99)))]
    pub strength: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 99)))]
    pub dexterity: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 99)))]
    pub resistance: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 99)))]
    pub intelligence: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 99)))]
    pub faith: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Pool {
    // HP: 1,900 at 99 Vitality, times the Ring of Favor and Protection (+20%), Tiny Being's
    // Ring (+5%) and Mask of the Mother (+10%) at most. Stamina: 160 at 40 Endurance, +20%.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2634)))]
    pub current: u32,
    /// Maximum right now (rings, armor and the Curse change it).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2634)))]
    pub max: u32,
    /// Maximum from attributes alone.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1900)))]
    pub base_max: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Resistances {
    pub poison: u32,
    pub bleed: u32,
    pub toxic: u32,
    pub curse: u32,
}

/// Online counters from PlayerGameData (RemasterCETable names).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Online {
    pub multiplayer_count: u32,
    pub coop_successes: u32,
    pub invasion_successes: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Estus {
    /// Flask reinforcement from Fire Keeper Souls (Fextralife "Estus Flask": up to +7).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub level: u32,
    /// Charges left in the flask; absent before the flask is picked up.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub charges: Option<u32>,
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

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bonfire {
    /// Bonfire entity id.
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 80)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<Area>,
    pub state: BonfireState,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NpcStatus {
    pub npc: Npc,
    /// From the NPC's hostile and dead flags (dead wins); absent for NPCs the tables only
    /// know a questline step for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<NpcState>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub events: Vec<NpcEvent>,
}

/// The game keeps one death: the latest. Its bloodstain lies on the last solid ground the
/// character stood on, so after a fall it sits above the death position.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LastDeath {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^m\d{2}_\d{2}_\d{2}_\d{2}$"))
    )]
    pub map_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<Area>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloodstain_position: Option<Position>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub death_position: Option<Position>,
    /// Souls waiting at the bloodstain; absent once picked up (or lost to a new death).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999_999_999)))]
    pub souls: Option<u32>,
    /// Soft humanity waiting at the bloodstain (the counter caps at 99).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub humanity: Option<u32>,
}

/// World coordinates in the map's own frame. No published limit; the bound is a sanity
/// bound well past the largest map.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Position {
    #[cfg_attr(feature = "schemas", schemars(range(min = -10_000.0, max = 10_000.0)))]
    pub x: f32,
    #[cfg_attr(feature = "schemas", schemars(range(min = -10_000.0, max = 10_000.0)))]
    pub y: f32,
    #[cfg_attr(feature = "schemas", schemars(range(min = -10_000.0, max = 10_000.0)))]
    pub z: f32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Region {
    /// Play region id (`AAB` + region number, for example 1012xx in the Undead Parish).
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<Area>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right_hand_1: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right_hand_2: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_hand_1: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_hand_2: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrows_1: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrows_2: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bolts_1: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bolts_2: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hands: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legs: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ring_left: Option<Gear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ring_right: Option<Gear>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub quick_items: Vec<Gear>,
}

/// An equipped item.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Gear {
    /// Raw id, upgrade and infusion digits included.
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 80)))]
    pub name: Option<&'static str>,
    // Fextralife "Upgrades": +15 for regular weapons and the Pyromancy Flame, +10 armor.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub upgrade: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub infusion: Option<Infusion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Weapon,
    Armor,
    Ring,
    Goods,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub kind: ItemKind,
    /// Raw id, upgrade and infusion digits included.
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 80)))]
    pub name: Option<&'static str>,
    /// Stack size: 99 for goods, 999 for arrows and bolts.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub quantity: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub upgrade: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub infusion: Option<Infusion>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AttunedSpell {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 12)))]
    pub slot: u32,
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 80)))]
    pub name: Option<&'static str>,
    /// Stored cast counter, kept raw: on the corpus it is always a multiple of three and
    /// reads as three times the casts the spell's menu entry lists.
    pub uses: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SlotIntegrity {
    /// Level equals the attribute sum minus the class's fixed gap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level_matches_attributes: Option<bool>,
    /// The section table keeps the fixed sizes and order every game-written slot has.
    pub sections_valid: bool,
    /// The Estus item in the inventory carries the same reinforcement as the counter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estus_matches_level: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AchievementSource {
    Goldberg,
    Codex,
    OnlineFix,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AchievementFile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub file: String,
    pub source: AchievementSource,
    /// Steam lists 41 achievements for the game.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 41)))]
    pub unlocked_count: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 41)))]
    pub unlocked: Vec<Achievement>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    /// The `NN` of `ACHIEVEMENT_FRPG_ACHIEVEMENTS_NN`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 40)))]
    pub index: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub unlocked_at_ms: Option<i64>,
}

fn parse(files: &[SaveFile]) -> Option<Value> {
    let mut saves: Vec<(&SaveFile, FileVariant)> = files
        .iter()
        .filter_map(|file| Some((file, variant(file.file_name())?)))
        .collect();
    saves.sort_by(|a, b| a.0.relative_path.cmp(&b.0.relative_path));

    let mut document = Document::default();
    for (file, variant) in saves {
        if document.files.len() >= MAX_FILES {
            break;
        }
        let Ok(bytes) = file.read() else {
            continue;
        };
        let file_index = document.files.len() as u32;
        if let Some(info) = read_file(file, file_index, variant, &bytes, &mut document) {
            document.files.push(info);
        }
    }
    if document.files.is_empty() {
        return None;
    }
    for file in files {
        if document.achievements.len() >= 8 {
            break;
        }
        if let Some(achievements) = read_achievements(file) {
            document.achievements.push(achievements);
        }
    }
    serde_json::to_value(document).ok()
}

fn variant(file_name: &str) -> Option<FileVariant> {
    let lower = file_name.to_ascii_lowercase();
    if lower == MAIN_FILE_NAME {
        Some(FileVariant::Save)
    } else if lower.ends_with(".co2") {
        Some(FileVariant::Backup)
    } else if lower.ends_with(".sl2") {
        Some(FileVariant::Copy)
    } else {
        None
    }
}

/// Decrypted entries of one save file.
struct Entries {
    plain: Vec<Option<Vec<u8>>>,
    bad_checksums: Vec<u32>,
    decryption_valid: bool,
}

fn decrypt_file(bytes: &[u8]) -> Option<Entries> {
    let entries = bnd4::entries(bytes)?;
    if entries.len() != ENTRY_COUNT {
        return None;
    }
    let mut out = Entries {
        plain: Vec::with_capacity(ENTRY_COUNT),
        bad_checksums: Vec::new(),
        decryption_valid: true,
    };
    for (index, entry) in entries.iter().enumerate() {
        let Some((data, checksum_ok)) = entry.bytes(bytes).and_then(bnd4::checked_payload) else {
            out.bad_checksums.push(index as u32);
            out.decryption_valid = false;
            out.plain.push(None);
            continue;
        };
        if !checksum_ok {
            out.bad_checksums.push(index as u32);
        }
        match decrypt_entry(data) {
            Some((plain, valid)) => {
                out.decryption_valid &= valid;
                out.plain.push(Some(plain));
            }
            None => {
                out.decryption_valid = false;
                out.plain.push(None);
            }
        }
    }
    Some(out)
}

/// IV + ciphertext to plaintext, and whether the length word and padding check out.
fn decrypt_entry(data: &[u8]) -> Option<(Vec<u8>, bool)> {
    let (iv, cipher) = data.split_at_checked(IV_LEN)?;
    if cipher.is_empty() || cipher.len() % BLOCK_LEN != 0 || cipher.len() > MAX_CIPHER_LEN {
        return None;
    }
    let iv: [u8; IV_LEN] = iv.try_into().ok()?;
    let mut plain = cipher.to_vec();
    DECRYPTOR.decrypt_cbc(&iv, &mut plain);
    let length = usize::try_from(u32_le(&plain, 0)?).ok()?;
    let pad = usize::from(*plain.last()?);
    let padding = plain
        .len()
        .checked_sub(pad)
        .and_then(|start| plain.get(start..));
    let valid = (1..=BLOCK_LEN).contains(&pad)
        && padding.is_some_and(|tail| tail.iter().all(|&byte| usize::from(byte) == pad))
        && length.checked_add(4 + pad) == Some(plain.len());
    Some((plain, valid))
}

fn read_file(
    file: &SaveFile,
    file_index: u32,
    variant: FileVariant,
    bytes: &[u8],
    document: &mut Document,
) -> Option<FileInfo> {
    let entries = decrypt_file(bytes)?;
    let name = file.file_name().to_owned();
    let mut used_slots = 0;
    let mut has_data = [false; SLOT_COUNT];
    for (index, used) in has_data.iter_mut().enumerate() {
        let Some(plain) = entries.plain.get(index).and_then(Option::as_deref) else {
            continue;
        };
        if !slot_in_use(plain) {
            continue;
        }
        *used = true;
        used_slots += 1;
        let slot_number = index as u32 + 1;
        match read_slot(plain) {
            Some(character) => document.slots.push(Slot {
                file: name.clone(),
                file_index,
                slot: slot_number,
                file_modified_at_ms: file.modified_at_ms,
                ..character
            }),
            None => document.blank_slots.push(BlankSlot {
                file: name.clone(),
                file_index,
                slot: slot_number,
                play_time_seconds: play_time_seconds(plain),
            }),
        }
    }
    let menu = entries
        .plain
        .get(SYSTEM_ENTRY)
        .and_then(Option::as_deref)
        .map(|plain| read_menu(plain, &has_data));
    Some(FileInfo {
        file: name,
        file_index,
        variant,
        file_modified_at_ms: file.modified_at_ms,
        integrity: FileIntegrity {
            checksum_valid: entries.bad_checksums.is_empty(),
            entries_checked: ENTRY_COUNT as u32,
            bad_entries: entries.bad_checksums,
            decryption_valid: entries.decryption_valid,
        },
        used_slots,
        menu,
    })
}

fn slot_in_use(plain: &[u8]) -> bool {
    plain
        .get(SAVE_FORMAT..NAME)
        .is_some_and(|header| header.iter().any(|&byte| byte != 0))
}

fn play_time_seconds(plain: &[u8]) -> u32 {
    u32_le(plain, PLAY_TIME_MS).unwrap_or(0) / 1000
}

fn read_u32(plain: &[u8], at: usize) -> u32 {
    u32_le(plain, at).unwrap_or(0)
}

fn byte(plain: &[u8], at: usize) -> u8 {
    plain.get(at).copied().unwrap_or(0)
}

/// `(offset, size)` of a section, when it lies inside the entry.
fn section(plain: &[u8], index: usize) -> Option<(usize, usize)> {
    let at = SECTION_TABLE + index * 8;
    let offset = usize::try_from(u32_le(plain, at)?).ok()?;
    let size = usize::try_from(u32_le(plain, at + 4)?).ok()?;
    (offset.checked_add(size)? <= plain.len()).then_some((offset, size))
}

fn sections_valid(plain: &[u8]) -> bool {
    let table: Option<Vec<(usize, usize)>> = (0..SECTIONS).map(|i| section(plain, i)).collect();
    let Some(table) = table else {
        return false;
    };
    let get = |i: usize| table.get(i).copied().unwrap_or((0, 0));
    let (all_at, all_len) = get(S_ALL);
    let (player_at, player_len) = get(S_PLAYER);
    let player_end = player_at + player_len;
    let (flags_at, flags_len) = get(S_FLAGS);
    let (net_at, net_len) = get(S_NET);
    all_at == PLAYER_SECTION_AT
        && player_at == PLAYER_SECTION_AT
        && player_len >= PLAYER_SECTION_BASE
        && (player_len - PLAYER_SECTION_BASE).is_multiple_of(4)
        && all_len == player_len + ALL_EXTRA_LEN
        && get(S_DEATH_SPOT) == (player_end + DEATH_SPOT_AFTER_PLAYER, DEATH_SPOT_LEN)
        && get(S_CYCLE) == (player_end + CYCLE_AFTER_PLAYER, CYCLE_LEN)
        && get(S_EXTRA) == (player_end + EXTRA_AFTER_PLAYER, EXTRA_LEN)
        && flags_at == all_at + all_len
        && flags_len == FLAGS_LEN
        && get(S_MAP_STATE).0 == flags_at + flags_len
        && net_len == NET_LEN
        && get(S_TAIL) == (net_at + net_len, TAIL_LEN)
}

fn utf16_text(bytes: &[u8], at: usize, max_units: usize) -> String {
    let units = (0..max_units)
        .map_while(|i| u16_le(bytes, at + 2 * i))
        .take_while(|&unit| unit != 0);
    char::decode_utf16(units)
        .map(|unit| match unit {
            Ok(c) if !c.is_control() => c,
            _ => char::REPLACEMENT_CHARACTER,
        })
        .collect()
}

fn map_id(plain: &[u8], at: usize) -> Option<(String, Option<Area>)> {
    let [part, sub, block, map]: [u8; 4] = plain.get(at..at + 4)?.try_into().ok()?;
    if map == 0 || [part, sub, block, map].iter().any(|&digit| digit > 99) {
        return None;
    }
    Some((
        format!("m{map:02}_{block:02}_{sub:02}_{part:02}"),
        tables::area(u32::from(map), u32::from(block)),
    ))
}

fn read_slot(plain: &[u8]) -> Option<Slot> {
    let attributes = Attributes {
        vitality: read_u32(plain, VITALITY),
        attunement: read_u32(plain, ATTUNEMENT),
        endurance: read_u32(plain, ENDURANCE),
        strength: read_u32(plain, STRENGTH),
        dexterity: read_u32(plain, DEXTERITY),
        resistance: read_u32(plain, RESISTANCE),
        intelligence: read_u32(plain, INTELLIGENCE),
        faith: read_u32(plain, FAITH),
    };
    let attribute_sum: u64 = [
        attributes.vitality,
        attributes.attunement,
        attributes.endurance,
        attributes.strength,
        attributes.dexterity,
        attributes.resistance,
        attributes.intelligence,
        attributes.faith,
    ]
    .iter()
    .map(|&value| u64::from(value))
    .sum();
    let name = utf16_text(plain, NAME, NAME_UNITS);
    // A slot written before character creation finished: no name and no attributes.
    if attribute_sum == 0 && name.is_empty() {
        return None;
    }

    let class = CLASSES.get(usize::from(byte(plain, CLASS))).copied();
    let level = read_u32(plain, LEVEL);
    let level_matches_attributes = class.map(|class| {
        let (base_level, base_sum) = class.base();
        attribute_sum + u64::from(base_level) == u64::from(level) + u64::from(base_sum)
    });

    let sections_ok = sections_valid(plain);
    let player = section(plain, S_PLAYER);
    let flags = section(plain, S_FLAGS);
    let ng_cycle = section(plain, S_CYCLE)
        .and_then(|(at, _)| u32_le(plain, at + CYCLE_COUNT_AT))
        .unwrap_or(0);
    let deaths = flags.and_then(|(at, _)| u32_le(plain, at.checked_sub(DEATHS_BEFORE_FLAGS)?));
    let last_bonfire = flags
        .and_then(|(at, _)| u32_le(plain, at.checked_sub(WARP_BEFORE_FLAGS)?))
        .filter(|&warp| warp != 0 && warp != EMPTY)
        .map(last_bonfire);
    let flag_bits = flags.and_then(|(at, len)| plain.get(at + FLAG_BITS_AT..at + len));

    let bosses_defeated: Vec<Boss> = BOSSES
        .iter()
        .filter(|(flag, _)| flag_bits.and_then(|bits| event_flag(bits, *flag)) == Some(true))
        .map(|(_, boss)| *boss)
        .collect();
    let progress: Vec<Progress> = PROGRESS
        .iter()
        .filter(|(flag, _)| flag_bits.and_then(|bits| event_flag(bits, *flag)) == Some(true))
        .map(|(_, progress)| *progress)
        .collect();
    let npcs = flag_bits.map(npcs).unwrap_or_default();
    let regions_visited = player
        .map(|(at, len)| regions(plain, at + len))
        .unwrap_or_default();
    let mut areas_visited: Vec<Area> = Vec::new();
    for area in regions_visited.iter().filter_map(|region| region.area) {
        if !areas_visited.contains(&area) {
            areas_visited.push(area);
        }
    }

    let bonfires = section(plain, S_NET)
        .map(|(at, len)| bonfires(plain, at, len))
        .unwrap_or_default();
    let bonfires_lit = bonfires
        .iter()
        .filter(|bonfire| bonfire.state != BonfireState::Discovered)
        .count() as u32;
    let bonfires_kindled = bonfires
        .iter()
        .filter(|bonfire| {
            matches!(
                bonfire.state,
                BonfireState::Kindled1 | BonfireState::Kindled2 | BonfireState::Kindled3
            )
        })
        .count() as u32;

    let inventory = inventory(plain);
    let estus_level = u32::from(byte(plain, ESTUS_LEVEL));
    let estus_item = inventory_rows(plain)
        .find(|row| row.kind == KIND_GOODS && (ESTUS_EMPTY..=ESTUS_LAST).contains(&row.id));
    let estus = Estus {
        level: estus_level,
        // The flask item is id 200 + 2 * level, plus one while it holds charges.
        charges: estus_item.map(|row| {
            if (row.id - ESTUS_EMPTY) % 2 == 1 {
                row.quantity
            } else {
                0
            }
        }),
    };
    let estus_matches_level = estus_item.map(|row| (row.id - ESTUS_EMPTY) / 2 == estus_level);

    let (map_id, area) = map_id(plain, MAP).unwrap_or_else(|| ("m00_00_00_00".to_owned(), None));
    let covenant_history = covenant_history(read_u32(plain, COVENANT_HISTORY));

    Some(Slot {
        file: String::new(),
        file_index: 0,
        slot: 1,
        file_modified_at_ms: None,
        created_at_local: u64_le(plain, CREATED_AT).and_then(filetime_text),
        created_with_version: version_text(plain),
        save_format: read_u32(plain, SAVE_FORMAT),
        play_time_seconds: play_time_seconds(plain),
        name,
        gender: if byte(plain, GENDER) == 1 {
            Gender::Male
        } else {
            Gender::Female
        },
        class,
        physique: PHYSIQUES.get(usize::from(byte(plain, PHYSIQUE))).copied(),
        gift: GIFTS.get(usize::from(byte(plain, GIFT))).copied(),
        level,
        attributes,
        souls: read_u32(plain, SOULS),
        souls_earned_total: read_u32(plain, SOULS_EARNED),
        humanity: read_u32(plain, HUMANITY),
        hollow: read_u32(plain, FORM) == FORM_HOLLOW,
        cursed: byte(plain, CURSE_STATE) != 0,
        hp: pool(plain, HP),
        stamina: pool(plain, STAMINA),
        resistances: Resistances {
            poison: read_u32(plain, POISON_RESIST),
            bleed: read_u32(plain, BLEED_RESIST),
            toxic: read_u32(plain, TOXIC_RESIST),
            curse: read_u32(plain, CURSE_RESIST),
        },
        covenant: COVENANTS.get(usize::from(byte(plain, COVENANT))).copied(),
        covenant_history,
        online: Online {
            multiplayer_count: read_u32(plain, MULTIPLAYER_COUNT),
            coop_successes: read_u32(plain, COOP_SUCCESSES),
            invasion_successes: read_u32(plain, INVASION_SUCCESSES),
        },
        ng_cycle,
        deaths,
        estus,
        location: Location { map_id, area },
        last_bonfire,
        last_death: section(plain, S_DEATH_SPOT).and_then(|(at, len)| last_death(plain, at, len)),
        bonfires_lit,
        bonfires_kindled,
        bonfires_total: BONFIRES.len() as u32,
        bonfires,
        bosses_defeated_count: bosses_defeated.len() as u32,
        bosses_defeated,
        bosses_total: BOSSES.len() as u32,
        progress,
        npcs,
        regions_visited,
        areas_visited,
        areas_total: AREA_COUNT,
        gestures_learned: gestures(plain),
        gestures_total: tables::GESTURES.len() as u32,
        equipment: equipment(plain),
        attuned_spells: attuned_spells(plain),
        inventory,
        bottomless_box: bottomless_box(plain),
        integrity: SlotIntegrity {
            level_matches_attributes,
            sections_valid: sections_ok,
            estus_matches_level,
        },
    })
}

fn pool(plain: &[u8], at: usize) -> Pool {
    Pool {
        current: read_u32(plain, at),
        max: read_u32(plain, at + 4),
        base_max: read_u32(plain, at + 8),
    }
}

fn covenant_history(mask: u32) -> Vec<Covenant> {
    COVENANTS
        .iter()
        .enumerate()
        .filter(|(bit, _)| mask & (1 << bit) != 0)
        .map(|(_, covenant)| *covenant)
        .collect()
}

fn last_bonfire(warp: u32) -> Named {
    let name = if ASYLUM_CELL_WARPS.contains(&warp) {
        Some(ASYLUM_CELL_NAME)
    } else {
        warp.checked_sub(1000).and_then(tables::bonfire_name)
    };
    Named { id: warp, name }
}

/// One event flag, or `None` when the id is outside the save's flag table.
fn event_flag(bits: &[u8], id: u32) -> Option<bool> {
    let group = id / 10_000_000;
    let area = id / 10_000 % 1000;
    let section = (id / 1000 % 10) as usize;
    let number = id % 1000;
    let group_at = FLAG_GROUPS
        .iter()
        .find(|(candidate, _)| *candidate == group)?
        .1;
    let area_index = FLAG_AREAS.iter().position(|&candidate| candidate == area)?;
    let at = group_at
        + area_index * FLAG_AREA_LEN
        + section * FLAG_SECTION_LEN
        + (number / 32) as usize * 4;
    let word = u32_le(bits, at)?;
    Some(word & (0x8000_0000 >> (number % 32)) != 0)
}

/// The bonfire block of the S8 chain: rows of `[0][0x0B][entity id][state][flags]`.
fn bonfires(plain: &[u8], net_at: usize, net_len: usize) -> Vec<Bonfire> {
    let end = net_at + net_len;
    let mut at = net_at + NET_CHAIN_AT;
    let mut found = Vec::new();
    for _ in 0..MAX_NET_BLOCKS {
        let (Some(kind), Some(len)) = (u32_le(plain, at), u32_le(plain, at + 4)) else {
            break;
        };
        if kind == NET_CHAIN_END {
            break;
        }
        let len = len as usize;
        let Some(next) = (at + 8).checked_add(len).filter(|&next| next <= end) else {
            break;
        };
        if kind == NET_BONFIRES {
            let rows = len.saturating_sub(NET_BLOCK_TRAILER) / BONFIRE_ROW_LEN;
            for row in 0..rows.min(MAX_BONFIRES) {
                let row_at = at + 8 + row * BONFIRE_ROW_LEN;
                let (Some(id), Some(state)) =
                    (u32_le(plain, row_at + 8), u32_le(plain, row_at + 12))
                else {
                    break;
                };
                if let Some(state) = tables::bonfire_state(state) {
                    found.push(Bonfire {
                        id,
                        name: tables::bonfire_name(id),
                        area: tables::bonfire_area(id),
                        state,
                    });
                }
            }
        }
        at = next;
    }
    found
}

/// Visited play-region ids: a count and the ids, ending where the player data ends.
fn regions(plain: &[u8], player_end: usize) -> Vec<Region> {
    let Some(count) = u32_le(plain, REGION_COUNT) else {
        return Vec::new();
    };
    let count = (count as usize).min(MAX_REGIONS);
    if REGIONS + count * 4 > player_end {
        return Vec::new();
    }
    (0..count)
        .filter_map(|i| u32_le(plain, REGIONS + i * 4))
        // The list opens with a 0 entry on some characters; it is not a region.
        .filter(|&id| id != 0)
        .map(|id| Region {
            id,
            area: tables::area(id / 10_000, id / 1000 % 10),
        })
        .collect()
}

/// Fifteen `(u16 value, u16 index)` pairs; the value is `2 * (index + 1)`, plus one when
/// the gesture is learned.
fn gestures(plain: &[u8]) -> Vec<Gesture> {
    (0..GESTURE_COUNT)
        .filter_map(|i| {
            let value = u16_le(plain, GESTURES_AT + i * 4)?;
            let index = u16_le(plain, GESTURES_AT + i * 4 + 2)?;
            if value & 1 == 0 {
                return None;
            }
            tables::GESTURES.get(usize::from(index)).copied()
        })
        .collect()
}

/// Each tracked NPC with its state and the questline steps whose flags are set.
fn npcs(bits: &[u8]) -> Vec<NpcStatus> {
    let mut out: Vec<NpcStatus> = Vec::with_capacity(NPC_COUNT);
    for &(flag, npc, kind) in &NPC_FLAGS {
        let set = event_flag(bits, flag) == Some(true);
        let index = match out.iter().position(|status| status.npc == npc) {
            Some(index) => index,
            None => {
                out.push(NpcStatus {
                    npc,
                    state: None,
                    events: Vec::new(),
                });
                out.len() - 1
            }
        };
        let Some(status) = out.get_mut(index) else {
            continue;
        };
        match kind {
            NpcFlag::Dead | NpcFlag::Hostile => {
                let state = match (kind, set, status.state) {
                    (_, _, Some(NpcState::Dead)) => NpcState::Dead,
                    (NpcFlag::Dead, true, _) => NpcState::Dead,
                    (NpcFlag::Hostile, true, _) => NpcState::Hostile,
                    (_, _, Some(previous)) => previous,
                    _ => NpcState::Alive,
                };
                status.state = Some(state);
            }
            NpcFlag::Event(event) if set => status.events.push(event),
            NpcFlag::Event(_) => {}
        }
    }
    // NPCs known only by a questline step say nothing until that step happens.
    out.retain(|status| status.state.is_some() || !status.events.is_empty());
    out
}

fn position(plain: &[u8], at: usize) -> Option<Position> {
    let coordinate = |offset: usize| {
        let value = f32::from_bits(u32_le(plain, at + offset)?);
        (value.is_finite() && value.abs() <= MAX_COORDINATE).then_some(value)
    };
    let (x, y, z) = (coordinate(0)?, coordinate(4)?, coordinate(8)?);
    // All zero means the record was never written.
    (x != 0.0 || y != 0.0 || z != 0.0).then_some(Position { x, y, z })
}

/// The S3 record: `None` before the first death.
fn last_death(plain: &[u8], at: usize, len: usize) -> Option<LastDeath> {
    let record = plain.get(at..at + len)?;
    let amount = |offset: usize| u32_le(record, offset).filter(|&value| value != EMPTY);
    let (map_id, area) = match map_id(record, DEATH_MAP) {
        Some((map_id, area)) => (Some(map_id), area),
        None => (None, None),
    };
    let death = LastDeath {
        map_id,
        area,
        bloodstain_position: position(record, DEATH_BLOODSTAIN_POSITION),
        death_position: position(record, DEATH_POSITION),
        souls: amount(DEATH_SOULS),
        humanity: amount(DEATH_HUMANITY),
    };
    let empty = death.map_id.is_none()
        && death.bloodstain_position.is_none()
        && death.death_position.is_none()
        && death.souls.is_none();
    (!empty).then_some(death)
}

#[derive(Clone, Copy)]
struct Row {
    kind: u32,
    id: u32,
    quantity: u32,
}

fn inventory_rows(plain: &[u8]) -> impl Iterator<Item = Row> + '_ {
    (0..INVENTORY_ROWS).filter_map(move |i| {
        let at = INVENTORY + i * INVENTORY_ROW_LEN;
        let kind = u32_le(plain, at)?;
        if kind == EMPTY {
            return None;
        }
        Some(Row {
            kind,
            id: u32_le(plain, at + 4)?,
            quantity: u32_le(plain, at + 8)?,
        })
    })
}

fn inventory(plain: &[u8]) -> Vec<Item> {
    inventory_rows(plain)
        .filter_map(|row| item(row.kind, row.id, row.quantity))
        .collect()
}

/// Bottomless Box rows: `[0][kind | id][handle][u16 quantity][u16 1][durability]...`.
fn bottomless_box(plain: &[u8]) -> Vec<Item> {
    (0..BOX_ROWS)
        .filter_map(|i| {
            let at = BOX + i * BOX_ROW_LEN;
            let kind_id = u32_le(plain, at + 4)?;
            if kind_id == EMPTY {
                return None;
            }
            let quantity = u32::from(u16_le(plain, at + 12)?);
            item(kind_id & KIND_MASK, kind_id & !KIND_MASK, quantity)
        })
        .collect()
}

fn item(kind: u32, id: u32, quantity: u32) -> Option<Item> {
    let kind = match kind {
        KIND_WEAPON => ItemKind::Weapon,
        KIND_ARMOR => ItemKind::Armor,
        KIND_RING => ItemKind::Ring,
        KIND_GOODS => ItemKind::Goods,
        _ => return None,
    };
    // Bare hands and "no armor" are placeholders, not items the player owns.
    if (kind == ItemKind::Weapon && id == FISTS)
        || (kind == ItemKind::Armor && NO_ARMOR.contains(&id))
    {
        return None;
    }
    let gear = gear(kind, id);
    Some(Item {
        kind,
        id,
        name: gear.name,
        quantity,
        upgrade: gear.upgrade,
        infusion: gear.infusion,
    })
}

/// Splits upgrade and infusion digits off a raw id and names the base item.
fn gear(kind: ItemKind, id: u32) -> Gear {
    let (base, upgrade, infusion) = match kind {
        ItemKind::Weapon => {
            let flame = [PYROMANCY_FLAME, PYROMANCY_FLAME_ASCENDED]
                .into_iter()
                .find(|&flame| (flame..=flame + MAX_FLAME_LEVEL * FLAME_LEVEL_STEP).contains(&id));
            match flame {
                // The flames count levels in hundreds.
                Some(flame) => (flame, Some((id - flame) / FLAME_LEVEL_STEP), None),
                // A few rows sit in the hundreds of a unique weapon's range; they have no
                // infusion.
                None if id % 1000 >= 100
                    && items::lookup(&items::WEAPONS, id - id % 100).is_some() =>
                {
                    (id - id % 100, Some(id % 100), None)
                }
                // The hundreds digit is the infusion; plain (normal) weapons leave it out.
                None => (
                    id - id % 1000,
                    Some(id % 100),
                    INFUSIONS
                        .get((id % 1000 / 100) as usize)
                        .copied()
                        .filter(|&infusion| infusion != Infusion::Normal),
                ),
            }
        }
        ItemKind::Armor => (id - id % 1000, Some(id % 1000), None),
        ItemKind::Ring | ItemKind::Goods => (id, None, None),
    };
    let name = match kind {
        ItemKind::Weapon => items::lookup(&items::WEAPONS, base),
        ItemKind::Armor => items::lookup(&items::ARMOR, base),
        ItemKind::Ring => items::lookup(&items::RINGS, base),
        ItemKind::Goods => items::lookup(&items::GOODS, base).or_else(|| {
            (ESTUS_EMPTY..=ESTUS_LAST)
                .contains(&base)
                .then_some("Estus Flask")
        }),
    };
    Gear {
        id,
        name,
        upgrade,
        infusion,
    }
}

fn equipped(plain: &[u8], at: usize, kind: ItemKind) -> Option<Gear> {
    let id = u32_le(plain, at)?;
    let placeholder = match kind {
        ItemKind::Weapon => id == FISTS,
        ItemKind::Armor => NO_ARMOR.contains(&id),
        ItemKind::Ring | ItemKind::Goods => false,
    };
    (id != EMPTY && !placeholder).then(|| gear(kind, id))
}

fn equipment(plain: &[u8]) -> Equipment {
    let weapon = |at| equipped(plain, at, ItemKind::Weapon);
    let armor = |at| equipped(plain, at, ItemKind::Armor);
    Equipment {
        right_hand_1: weapon(EQUIP_RIGHT_1),
        right_hand_2: weapon(EQUIP_RIGHT_2),
        left_hand_1: weapon(EQUIP_LEFT_1),
        left_hand_2: weapon(EQUIP_LEFT_2),
        arrows_1: weapon(EQUIP_ARROWS_1),
        arrows_2: weapon(EQUIP_ARROWS_2),
        bolts_1: weapon(EQUIP_BOLTS_1),
        bolts_2: weapon(EQUIP_BOLTS_2),
        head: armor(EQUIP_HEAD),
        body: armor(EQUIP_BODY),
        hands: armor(EQUIP_HANDS),
        legs: armor(EQUIP_LEGS),
        ring_left: equipped(plain, EQUIP_RING_LEFT, ItemKind::Ring),
        ring_right: equipped(plain, EQUIP_RING_RIGHT, ItemKind::Ring),
        quick_items: (0..QUICK_ITEM_SLOTS)
            .filter_map(|i| equipped(plain, EQUIP_QUICK_ITEMS + i * 4, ItemKind::Goods))
            .collect(),
    }
}

fn attuned_spells(plain: &[u8]) -> Vec<AttunedSpell> {
    (0..ATTUNEMENT_SLOTS)
        .filter_map(|i| {
            let at = ATTUNEMENT_SLOTS_AT + i * 8;
            let id = u32_le(plain, at)?;
            if id == EMPTY {
                return None;
            }
            Some(AttunedSpell {
                slot: i as u32 + 1,
                id,
                name: items::lookup(&items::GOODS, id),
                uses: u32_le(plain, at + 4)?,
            })
        })
        .collect()
}

fn read_menu(plain: &[u8], has_data: &[bool; SLOT_COUNT]) -> Menu {
    let last = byte(plain, LAST_SLOT);
    let cards = (0..SLOT_COUNT)
        .filter_map(|index| {
            let at = CARDS_AT + index * CARD_LEN;
            let name = utf16_text(plain, at + CARD_NAME, NAME_UNITS);
            let level = u32_le(plain, at + CARD_LEVEL)?;
            let play_time_seconds = u32_le(plain, at + CARD_PLAY_TIME)?;
            if name.is_empty() && level == 0 && play_time_seconds == 0 {
                return None;
            }
            Some(MenuCard {
                slot: index as u32 + 1,
                name,
                level,
                play_time_seconds,
                souls_earned_total: u32_le(plain, at + CARD_SOULS_EARNED)?,
                map_id: map_id(plain, at + CARD_MAP).map(|(id, _)| id),
                place_id: u32_le(plain, at + CARD_PLACE)?,
                slot_has_data: has_data.get(index).copied().unwrap_or(false),
            })
        })
        .collect();
    Menu {
        last_slot: (last != NO_SLOT && usize::from(last) < SLOT_COUNT)
            .then_some(u32::from(last) + 1),
        cards,
    }
}

fn version_text(plain: &[u8]) -> Option<String> {
    let raw = plain.get(CREATED_VERSION..CREATED_VERSION + CREATED_VERSION_LEN)?;
    let text: String = raw
        .iter()
        .take_while(|&&byte| byte != 0)
        .map(|&byte| char::from(byte))
        .collect();
    let valid = !text.is_empty()
        && text.chars().all(|c| c.is_ascii_digit() || c == '.')
        && text.chars().next().is_some_and(|c| c.is_ascii_digit());
    valid.then_some(text)
}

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
    // The Remastered release (May 2018) is the earliest real creation time.
    if !(2018..2200).contains(&year) {
        return None;
    }
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    ))
}

fn read_achievements(file: &SaveFile) -> Option<AchievementFile> {
    let name = file.file_name().to_ascii_lowercase();
    let in_stats = file.parent_dir().eq_ignore_ascii_case("stats");
    let source = match name.as_str() {
        "achievements.json" => AchievementSource::Goldberg,
        "achievements.ini" if in_stats => AchievementSource::OnlineFix,
        "achievements.ini" => AchievementSource::Codex,
        _ => return None,
    };
    if file.size > MAX_ACHIEVEMENT_FILE {
        return None;
    }
    let bytes = file.read().ok()?;
    let text = String::from_utf8_lossy(crate::bytes::strip_bom(&bytes)).into_owned();
    let (found, mut unlocked) = match source {
        AchievementSource::Goldberg => goldberg(&text)?,
        AchievementSource::Codex | AchievementSource::OnlineFix => ini_achievements(&text),
    };
    // A file that names none of this game's achievements belongs to another game.
    if !found {
        return None;
    }
    unlocked.sort_by_key(|achievement| achievement.index);
    unlocked.dedup_by_key(|achievement| achievement.index);
    Some(AchievementFile {
        file: file.relative_path.clone(),
        source,
        unlocked_count: unlocked.len() as u32,
        unlocked,
    })
}

fn achievement_index(name: &str) -> Option<u32> {
    let index: u32 = name.trim().strip_prefix(ACHIEVEMENT_PREFIX)?.parse().ok()?;
    (index < ACHIEVEMENT_COUNT).then_some(index)
}

fn unix_seconds_to_ms(seconds: i64) -> Option<i64> {
    (seconds > 0).then(|| seconds.saturating_mul(1000))
}

/// Goldberg: `{ "NAME": { "earned": bool, "earned_time": seconds } }`.
fn goldberg(text: &str) -> Option<(bool, Vec<Achievement>)> {
    let value: Value = serde_json::from_str(text).ok()?;
    let mut found = false;
    let mut unlocked = Vec::new();
    for (name, entry) in value.as_object()? {
        let Some(index) = achievement_index(name) else {
            continue;
        };
        found = true;
        if entry.get("earned").and_then(Value::as_bool) == Some(true) {
            unlocked.push(Achievement {
                index,
                unlocked_at_ms: entry
                    .get("earned_time")
                    .and_then(Value::as_i64)
                    .and_then(unix_seconds_to_ms),
            });
        }
    }
    Some((found, unlocked))
}

/// CODEX (`[NAME]` with `Achieved=1`, `UnlockTime=`) and OnlineFix (`achieved=true`,
/// `timestamp=`) both keep one section per achievement.
fn ini_achievements(text: &str) -> (bool, Vec<Achievement>) {
    let mut found = false;
    let mut unlocked = Vec::new();
    let mut current: Option<IniEntry> = None;
    for line in text.lines().take(10_000) {
        let line = line.trim();
        if let Some(section) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            finish(current.take(), &mut unlocked);
            current = achievement_index(section).map(|index| (index, false, None));
            found |= current.is_some();
            continue;
        }
        let (Some(entry), Some((key, value))) = (current.as_mut(), line.split_once('=')) else {
            continue;
        };
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "achieved" => entry.1 = value == "1" || value.eq_ignore_ascii_case("true"),
            "unlocktime" | "timestamp" => entry.2 = value.parse().ok(),
            _ => {}
        }
    }
    finish(current.take(), &mut unlocked);
    (found, unlocked)
}

/// Achievement index, achieved, unlock time in Unix seconds.
type IniEntry = (u32, bool, Option<i64>);

fn finish(entry: Option<IniEntry>, unlocked: &mut Vec<Achievement>) {
    if let Some((index, true, time)) = entry {
        unlocked.push(Achievement {
            index,
            unlocked_at_ms: time.and_then(unix_seconds_to_ms),
        });
    }
}
