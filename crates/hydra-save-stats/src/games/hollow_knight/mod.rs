//! Hollow Knight (Steam 367520).
//!
//! Files, all in `%UserProfile%/AppData/LocalLow/Team Cherry/Hollow Knight`:
//! - `user1.dat` ... `user4.dat`: the four save slots. Each is Team Cherry's
//!   container (`formats::team_cherry`): a BinaryFormatter string record of
//!   base64 text that is AES-256-ECB with a fixed key. Inside is the JSON of
//!   the game's `SaveGameData`: `playerData` (about 1,500 fields of the
//!   `PlayerData` class) and `sceneData` (per-room objects: broken walls,
//!   picked items, geo rocks). There is no checksum and no save timestamp, so
//!   the file's own time is the slot's time.
//! - `user<N>_<version>.dat`: the game keeps the last save each game version
//!   wrote. Summarized in `backups`.
//! - `shared.dat` (and `shared.dat.bak`), patch 1.5.12459 and later: the same
//!   container holding `{ "pairs": [{ "Key", "Value" }] }`, the old
//!   PlayerPrefs: unlocked achievements, the menu style, Steel Soul and
//!   Godseeker unlocks.
//! - Steam emulator files some snapshots carry (`GSE Saves/367520/
//!   achievements.json`, CODEX/RUNE `achievements.ini`): achievement unlocks
//!   and times. Read into `emulator`. The GSE `playtime.txt` is skipped: its
//!   number does not follow the slots' play time in any one unit.
//!
//! Every `playerData` field ends up in the document: the typed sections name
//! the ones that matter for stats, and every other field the slot holds that
//! is not at its zero value is listed under `other` by its PlayerData name.
//!
//! Sources (facts only, no code copied):
//! - Container layout and key: bloodorca/hollow (no license),
//!   betorzdev/hallownest-calculator `js/savefile.js` (MIT).
//! - PlayerData field list and types: ShootMe/LiveSplit.HollowKnight
//!   `PlayerData/V1512459.txt` (MIT).
//! - Field meanings, starting values (journal kill targets, charm costs), the
//!   112% formula (`CountGameCompletion`, `CountCharms`), the geo cap
//!   (`AddGeo`) and journal counting: decompiled `PlayerData.cs` as published
//!   in github.com/ayushpaharia/hollow-knight-code and
//!   github.com/AminSedaghaty/HK-Source (no license; game facts).
//! - Journal order and English names, `MapZone` order: hkviz/hkviz-web
//!   `src/lib/game-data/hollow-data/*.generated.ts` (no license; game data).
//! - Collectible catalogue, Hall of Gods statue keys, charm forms, the 63
//!   achievement keys, the Great Slash / Dash Slash field swap and
//!   `royalCharmState` values: betorzdev/hallownest-calculator (MIT).
//! - Seer reward order: homothetyhk/HollowKnight.ItemChanger `Enums.cs`
//!   (LGPL-2.1; only the order of the names is used).
//! - `CurrentMaxHealth` as the Modding API's field: hk-modding/api (MIT).
//! - The rooms each area map covers (`map.areas`): `PlayerData.InitMapBools`
//!   in the decompiled code above (game facts).
//! - Which keys belong to which character (`npcs`): hallownest-calculator
//!   `js/people.js` (MIT) and SirCabby/HKCabbyCodes `NpcFlagPatch.cs` (no
//!   license; only the grouping is used).
//! - Limits: hollowknight.wiki (Millibelle, Rancid Egg, Completion pages) and
//!   the decompiled code above.

mod npcs;
mod tables;

use std::cell::RefCell;
use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::formats::team_cherry;
use crate::{Game, SaveFile};
use tables::How;

pub const GAME: Game = Game {
    slug: "hollow-knight",
    contract_version: 1,
    steam_app_ids: &["367520"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Real slots are 70 to 250 KiB; anything far bigger is not a save.
const MAX_SAVE_BYTES: u64 = 16 * 1024 * 1024;
/// `shared.dat` and the emulator files are a few KiB.
const MAX_SMALL_BYTES: u64 = 1024 * 1024;
/// Caps every list walked so a hostile file cannot blow up the document.
const MAX_LIST: usize = 1024;
/// Caps the `sceneData` entries walked (real saves hold a few thousand).
const MAX_SCENE_ITEMS: usize = 50_000;

#[cfg(feature = "schemas")]
const SCENE_RE: &str = r"^[A-Za-z0-9_]{1,64}$";
#[cfg(feature = "schemas")]
const LABEL_RE: &str = r"^[A-Za-z0-9_ ().'&-]{1,64}$";
#[cfg(feature = "schemas")]
const KEY_RE: &str = r"^[A-Za-z_][A-Za-z0-9_]{0,63}$";
#[cfg(feature = "schemas")]
const VERSION_RE: &str = r"^[0-9]{1,5}(\.[0-9]{1,6}){1,4}$";
#[cfg(feature = "schemas")]
const ZONE_RE: &str = r"^[a-z0-9_]{1,32}$";

// ---------------------------------------------------------------------------
// Document
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// `user1.dat` ... `user4.dat`, in slot order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub slots: Vec<Slot>,
    /// The per-version copies (`user<N>_<version>.dat`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub backups: Vec<Backup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared: Option<Shared>,
    /// Steam emulator records found next to the saves.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub emulator: Vec<EmulatorFile>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4)))]
    pub slot: u8,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// The save holds no timestamp of its own; this is the file's.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// Game version that wrote the slot (`version`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = VERSION_RE)))]
    pub version: Option<String>,
    /// `profileID`, the slot number the game recorded.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub profile_id: i64,
    /// `playTime`, whole seconds.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 36_000_000)))]
    pub play_time_seconds: i64,
    /// `completionPercentage`, the figure the save menu shows.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 112)))]
    pub completion_percent: f64,
    /// The same figure recounted from the fields with the game's formula.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 112)))]
    pub completion_recount: i64,
    /// `permadeathMode`: 0 normal, 1 Steel Soul, 2 Steel Soul after the
    /// Knight died (the slot can no longer be played).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub permadeath_mode: i64,
    /// `bossRushMode`: a Godseeker mode file (Godhome only).
    pub godseeker_mode: bool,
    pub integrity: Integrity,
    pub health: Health,
    pub soul: Soul,
    pub geo: Geo,
    /// Where the shade waits, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shade: Option<Shade>,
    pub location: Location,
    pub nail: Nail,
    pub spells: Spells,
    pub items: Items,
    pub charms: Charms,
    pub bosses: Bosses,
    pub essence: Essence,
    pub grubs: Grubs,
    pub colosseum: Colosseum,
    pub grimm_troupe: GrimmTroupe,
    pub godhome: Godhome,
    pub delicate_flower: DelicateFlower,
    pub map: MapProgress,
    pub travel: Travel,
    pub npcs: npcs::Npcs,
    pub journal: Journal,
    pub collectibles: Collectibles,
    pub scenes: SceneSummary,
    pub other: OtherFields,
}

/// Checks a game-written slot passes. A false value means an edited or a
/// modded save, or a file another tool wrote.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// False for a plain JSON file (decrypted by an editor, or a console copy).
    pub encrypted: bool,
    pub length_valid: bool,
    pub trailer_valid: bool,
    pub padding_valid: bool,
    /// `completionPercentage` equals the recount.
    pub completion_matches_recount: bool,
    /// `charmsOwned` equals the count of owned charms (`CountCharms`).
    pub charms_owned_matches: bool,
    /// `charmSlotsFilled` equals the cost of the equipped charms.
    pub notches_used_match: bool,
    /// `nailDamage` is 5 plus 4 per nail upgrade.
    pub nail_damage_matches: bool,
    /// `profileID` equals the slot of the file name.
    pub profile_id_matches_slot: bool,
    /// Developer switches that are on (never set by the shipped game).
    #[cfg_attr(feature = "schemas", schemars(length(max = 6), extend("items" = {"enum": ["awardAllAchievements", "isInvincible", "infiniteAirJump", "invinciTest", "fillJournal", "betaEnd"]})))]
    pub debug_flags: Vec<&'static str>,
    /// The Modding API wrote this slot (`CurrentMaxHealth` or `modData`).
    pub modding_api: bool,
    /// Mods the Modding API recorded in the file.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub loaded_mods: u32,
    /// Top-level keys besides `playerData` and `sceneData` and the Modding
    /// API's own.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub unknown_top_level_keys: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Health {
    /// `health`: masks filled at the save (full on a bench).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 11)))]
    pub masks: i64,
    /// `maxHealth`: masks including Fragile / Unbreakable Heart.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 11)))]
    pub max_masks: i64,
    /// `maxHealthBase`: 5 plus one per four mask shards.
    #[cfg_attr(feature = "schemas", schemars(range(min = 5, max = 9)))]
    pub base_masks: i64,
    /// `maxHealthCap`, the game's constant 9.
    #[cfg_attr(feature = "schemas", schemars(range(min = 5, max = 9)))]
    pub mask_cap: i64,
    /// `heartPieces`: shards toward the next mask.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub mask_shards_held: i64,
    /// Shards found in total: four per extra mask plus the loose ones.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub mask_shards_collected: i64,
    /// `healthBlue`: Lifeblood masks at the save.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub lifeblood_masks: i64,
    /// `joniHealthBlue`: Lifeblood masks from Joni's Blessing.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub joni_lifeblood_masks: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Soul {
    /// `MPCharge`: soul in the main vessel.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub soul: i64,
    /// `maxMP`: 99, or 66 while the shade holds part of the vessel.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub max_soul: i64,
    /// `MPReserve`: soul in the extra vessels.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub reserve_soul: i64,
    /// `MPReserveMax`: 33 per extra Soul Vessel.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99), extend("multipleOf" = 33)))]
    pub reserve_max: i64,
    /// `vesselFragments`: fragments toward the next vessel.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub vessel_fragments_held: i64,
    /// Fragments found in total: three per vessel plus the loose ones.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub vessel_fragments_collected: i64,
    /// `soulLimited`: the shade is out, the vessel is cracked.
    pub soul_limited: bool,
    /// `focusMP_amount`: soul one heal costs.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub focus_cost: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Geo {
    /// `geo`; `PlayerData.AddGeo` caps it at 9,999,999.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9_999_999)))]
    pub geo: i64,
    /// `geoPool`: geo the shade carries.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9_999_999)))]
    pub shade_geo: i64,
    pub bank: Bank,
    /// `fountainGeo`: geo thrown into the Ancient Basin fountain (3,000
    /// summons the vessel fragment).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3000)))]
    pub fountain_geo: i64,
}

/// Millibelle's bank.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bank {
    /// `bankerAccountPurchased`.
    pub account_opened: bool,
    /// `bankerBalance`. Deposits stop at 4,500 but real saves hold other
    /// values once she has robbed the Knight, so only a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = -9_999_999, max = 9_999_999)))]
    pub balance: i64,
    /// `bankerTheft`: 0 until Millibelle robs the Knight, then 1 or 2.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub theft: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shade {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCENE_RE)))]
    pub scene: String,
    /// `shadeMapZone`, the `MapZone` name in lower case.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ZONE_RE)))]
    pub map_zone: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = -100_000, max = 100_000)))]
    pub x: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -100_000, max = 100_000)))]
    pub y: f64,
    /// `shadeHealth`: hits it takes.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub health: i64,
    /// `shadeMP`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub soul: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub fireball_level: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub quake_level: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub scream_level: i64,
    /// `shadeSpecialType`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub special_type: i64,
    /// `shadeMapPos`: where the map draws the shade, in map units.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_position: Option<MapPoint>,
}

/// A point on the in-game map, in the map's own units (about ±20 across the
/// kingdom).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
pub struct MapPoint {
    #[cfg_attr(feature = "schemas", schemars(range(min = -1000, max = 1000)))]
    pub x: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1000, max = 1000)))]
    pub y: f64,
}

/// A point inside a room, in Unity units.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
pub struct RoomPoint {
    #[cfg_attr(feature = "schemas", schemars(range(min = -100_000, max = 100_000)))]
    pub x: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -100_000, max = 100_000)))]
    pub y: f64,
}

/// A `GlobalEnums` value with its name when known.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EnumValue {
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 1000)))]
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ZONE_RE)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// `respawnScene`: the room the Knight wakes in.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCENE_RE)))]
    pub respawn_scene: Option<String>,
    /// `respawnMarkerName`: the bench or marker object.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = LABEL_RE)))]
    pub respawn_marker: Option<String>,
    /// `respawnType`: 1 a bench, 0 a marker.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub respawn_type: i64,
    /// `atBench`.
    pub at_bench: bool,
    /// `mapZone`: the area of the respawn point.
    pub map_zone: EnumValue,
    /// `currentArea`, raw. It is not a `MapZone` value (it pairs with
    /// Dirtmouth at 1, the Crossroads at 2 and Greenpath at 3) and no public
    /// source lists its values.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub current_area: i64,
    /// `environmentType`: footstep and particle set of the room.
    pub environment: EnumValue,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Nail {
    /// `nailDamage`: 5, 9, 13, 17 or 21.
    #[cfg_attr(feature = "schemas", schemars(range(min = 5, max = 21)))]
    pub damage: i64,
    /// `nailSmithUpgrades`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub upgrades: i64,
    /// `honedNail`.
    pub honed: bool,
    /// `beamDamage`: Grubberfly's Elegy beam.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub beam_damage: i64,
    /// `hasCyclone`.
    pub cyclone_slash: bool,
    /// `hasDashSlash`: the game's name for Great Slash.
    pub great_slash: bool,
    /// `hasUpwardSlash`: the game's name for Dash Slash.
    pub dash_slash: bool,
    /// `hasAllNailArts`.
    pub all_nail_arts: bool,
}

/// Spell levels: 0 none, 1 base, 2 upgraded.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Spells {
    /// `fireballLevel`: Vengeful Spirit, then Shade Soul.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub vengeful_spirit: i64,
    /// `quakeLevel`: Desolate Dive, then Descending Dark.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub desolate_dive: i64,
    /// `screamLevel`: Howling Wraiths, then Abyss Shriek.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub howling_wraiths: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Items {
    /// Equipment and key items held.
    #[cfg_attr(feature = "schemas", schemars(length(max = 24), extend("items" = {"enum": tables::KEY_ITEM_IDS.as_slice()})))]
    pub key_items: Vec<&'static str>,
    /// `gaveSlykey`: the Shopkeeper's Key went back to Sly.
    pub shopkeepers_key_used: bool,
    /// `usedWhiteKey`: the Elegant Key opened the Mansion.
    pub elegant_key_used: bool,
    /// `simpleKeys` held; four exist.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub simple_keys: i64,
    /// `rancidEggs` held: 21 in the world plus Tuk's, who sells only below 80.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 101)))]
    pub rancid_eggs: i64,
    /// `ore`: Pale Ore held; six exist.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub pale_ore: i64,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub relics: Vec<Relic>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Relic {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["wanderers_journal", "hallownest_seal", "kings_idol", "arcane_egg"])))]
    pub id: &'static str,
    /// `trinket<N>`: held now.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 17)))]
    pub held: i64,
    /// `soldTrinket<N>`: sold to Lemm.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 17)))]
    pub sold: i64,
    /// `foundTrinket<N>`: picked one up at least once.
    pub found: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Charms {
    /// `charmSlots`: notches, 3 at the start and 11 at most.
    #[cfg_attr(feature = "schemas", schemars(range(min = 3, max = 11)))]
    pub notches: i64,
    /// `charmSlotsFilled`: notches the equipped charms use (one overcharm
    /// can push it past the notches).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub notches_used: i64,
    /// `charmsOwned` as the game last counted it.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 40)))]
    pub owned_count: i64,
    /// `overcharmed`.
    pub overcharmed: bool,
    /// `canOvercharm`.
    pub can_overcharm: bool,
    /// `royalCharmState`: 1-2 White Fragment, 3 Kingsoul, 4 Void Heart.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub royal_charm_state: i64,
    /// `salubraBlessing`.
    pub salubra_blessing: bool,
    /// `equippedCharms`: charm numbers in the order worn.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 40), inner(range(min = 1, max = 40)))
    )]
    pub equipped_order: Vec<i64>,
    /// All 40 charms.
    #[cfg_attr(feature = "schemas", schemars(length(max = 40)))]
    pub list: Vec<Charm>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Charm {
    /// The game's charm number.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 40)))]
    pub number: u8,
    /// The charm's current form.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = tables::CHARM_FORMS.as_slice())))]
    pub id: &'static str,
    /// `gotCharm_<N>`.
    pub owned: bool,
    /// `equippedCharm_<N>`.
    pub equipped: bool,
    /// `charmCost_<N>` in notches.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub cost: i64,
    /// `newCharm_<N>`: not looked at in the inventory yet.
    pub new: bool,
    /// `brokenCharm_<N>` (fragile charms only).
    pub broken: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bosses {
    /// Bosses beaten, by their own flags.
    #[cfg_attr(feature = "schemas", schemars(length(max = 37), extend("items" = {"enum": tables::BOSS_IDS.as_slice()})))]
    pub defeated: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 37)))]
    pub defeated_count: u32,
    pub dreamers: Dreamers,
    #[cfg_attr(feature = "schemas", schemars(length(max = 7)))]
    pub warrior_dreams: Vec<WarriorDream>,
    /// `whiteDefenderDefeats`: the fight repeats, so this keeps counting.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub white_defender_defeats: i64,
    /// `greyPrinceDefeats`: his level rises to 10, the count goes on.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub grey_prince_defeats: i64,
    /// `unchainedHollowKnight`: all three Dreamers fallen.
    pub hollow_knight_unchained: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Dreamers {
    /// `lurienDefeated`.
    pub lurien: bool,
    /// `monomonDefeated`.
    pub monomon: bool,
    /// `hegemolDefeated`: Herrah.
    pub herrah: bool,
    /// `guardiansDefeated`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub count: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WarriorDream {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = tables::DREAM_WARRIOR_IDS.as_slice())))]
    pub id: &'static str,
    /// 0 not beaten, 1 beaten, 2 beaten and its essence taken.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub state: i64,
    /// `<NAME>_encountered`.
    pub encountered: bool,
    /// `killedGhost<X>`: the journal entry.
    pub journal: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Essence {
    /// `dreamOrbs`. Dream-nailing ordinary enemies keeps giving essence, so
    /// there is no cap; this is a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999_999)))]
    pub essence: i64,
    /// `dreamOrbsSpent`, raw (real saves hold negative values).
    #[cfg_attr(feature = "schemas", schemars(range(min = -999_999, max = 999_999)))]
    pub essence_spent: i64,
    /// Seer rewards taken, in essence order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 10), extend("items" = {"enum": tables::SEER_REWARD_IDS.as_slice()})))]
    pub seer_rewards: Vec<&'static str>,
    /// `mothDeparted`: the Seer ascended (2,400 essence).
    pub seer_ascended: bool,
    /// `scenesEncounteredDreamPlantC`: Whispering Roots completed.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32), inner(regex(pattern = SCENE_RE))))]
    pub roots_completed: Vec<String>,
    /// `scenesEncounteredDreamPlant`: Whispering Roots found.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32)))]
    pub roots_found: u32,
    /// The Dreamgate, when one is placed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCENE_RE)))]
    pub dreamgate_scene: Option<String>,
    /// `dreamGateX`, `dreamGateY`: the Dreamgate inside its room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dreamgate_position: Option<RoomPoint>,
    /// `dreamgateMapPos`: the Dreamgate on the map.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dreamgate_map_position: Option<MapPoint>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Grubs {
    /// `grubsCollected`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 46)))]
    pub rescued: i64,
    /// `grubRewards`: grubs the Grubfather has paid for.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 46)))]
    pub rewards: i64,
    /// `finalGrubRewardCollected`.
    pub final_reward: bool,
    /// `scenesGrubRescued`: rooms where a grub was freed.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64), inner(regex(pattern = SCENE_RE))))]
    pub scenes: Vec<String>,
}

/// The three trials of the Colosseum of Fools.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Colosseum {
    pub warrior_opened: bool,
    pub warrior_completed: bool,
    pub conqueror_opened: bool,
    pub conqueror_completed: bool,
    pub fool_opened: bool,
    pub fool_completed: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GrimmTroupe {
    /// `nightmareLanternLit`.
    pub lantern_lit: bool,
    /// `troupeInTown`.
    pub troupe_in_town: bool,
    /// `grimmChildLevel`: 1-4 Grimmchild, 5 Carefree Melody (banished).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub grimmchild_level: i64,
    /// `flamesCollected` toward the current level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub flames_held: i64,
    /// `scenesFlameCollected`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32), inner(regex(pattern = SCENE_RE))))]
    pub flame_scenes: Vec<String>,
    /// `killedGrimm`.
    pub grimm_defeated: bool,
    /// `killedNightmareGrimm`.
    pub nightmare_king_defeated: bool,
    /// `destroyedNightmareLantern`: the troupe banished.
    pub banished: bool,
    /// `gotBrummsFlame`.
    pub brumm_flame: bool,
    /// `gotGrimmNotch`.
    pub grimm_notch: bool,
    /// `divineInTown`.
    pub divine_in_town: bool,
    /// `nightmareLanternAppeared`.
    pub lantern_appeared: bool,
    /// `grimmchildAwoken`.
    pub grimmchild_awoken: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Godhome {
    /// `godseekerUnlocked`.
    pub godseeker_awake: bool,
    /// `hasGodfinder`: the Godtuner.
    pub godtuner: bool,
    /// `ordealAchieved`: the Eternal Ordeal's goal reached.
    pub eternal_ordeal: bool,
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub pantheons: Vec<Pantheon>,
    /// Hall of Gods statues with any progress.
    #[cfg_attr(feature = "schemas", schemars(length(max = 45)))]
    pub statues: Vec<Statue>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 45)))]
    pub statues_attuned: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 45)))]
    pub statues_ascended: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 45)))]
    pub statues_radiant: u32,
    /// `unlockedBossScenes`: boss scenes opened in the Hall.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64), inner(regex(pattern = LABEL_RE))))]
    pub unlocked_boss_scenes: Vec<String>,
    /// `currentBossSequence`: the last pantheon run the game recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_run: Option<PantheonRun>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Pantheon {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = tables::PANTHEONS.as_slice())))]
    pub id: &'static str,
    pub can_unlock: bool,
    pub unlocked: bool,
    pub completed: bool,
    /// Completed with all four bindings at once.
    pub all_bindings: bool,
    /// Completed without taking a hit.
    pub no_hits: bool,
    pub bound_nail: bool,
    pub bound_shell: bool,
    pub bound_charms: bool,
    pub bound_soul: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Statue {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = tables::STATUE_IDS.as_slice())))]
    pub id: &'static str,
    pub seen: bool,
    pub unlocked: bool,
    /// `completedTier1`.
    pub attuned: bool,
    /// `completedTier2`.
    pub ascended: bool,
    /// `completedTier3`.
    pub radiant: bool,
    /// `usingAltVersion`: the lever or dreamcatcher variant is selected.
    pub alt_version: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PantheonRun {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = tables::PANTHEONS.as_slice())))]
    pub pantheon: Option<&'static str>,
    /// Bitmask of the bindings chosen.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub bindings: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 360_000)))]
    pub timer_seconds: f64,
    pub knight_damaged: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DelicateFlower {
    /// `hasXunFlower`.
    pub held: bool,
    /// `xunFlowerBroken`.
    pub broken: bool,
    /// `xunFlowerBrokeTimes`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub times_broken: i64,
    /// `xunFlowerGiven`: given to the Grey Mourner.
    pub given_to_grey_mourner: bool,
    /// `xunRewardGiven`.
    pub mourner_reward: bool,
    pub given_to_elderbug: bool,
    pub given_to_godseeker: bool,
    pub given_to_oro: bool,
    pub given_to_white_lady: bool,
    pub given_to_emilitia: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapProgress {
    /// `hasMap`.
    pub has_map: bool,
    /// `mapAllRooms`.
    pub all_rooms: bool,
    #[cfg_attr(feature = "schemas", schemars(length(max = 14), extend("items" = {"enum": ["dirtmouth", "forgotten_crossroads", "greenpath", "fog_canyon", "queens_gardens", "fungal_wastes", "city_of_tears", "royal_waterways", "crystal_peak", "deepnest", "howling_cliffs", "kingdoms_edge", "resting_grounds", "ancient_basin"]})))]
    pub area_maps: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 11), extend("items" = {"enum": ["bench", "cocoon", "whispering_root", "guardian", "black_egg", "vendor", "hot_spring", "stag_station", "tram", "warriors_grave", "grub"]})))]
    pub pins: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 20), extend("items" = {"enum": ["dirtmouth", "forgotten_crossroads", "greenpath", "fungal_wastes", "the_hive", "infected_crossroads", "city_of_tears", "crystal_peak", "queens_gardens", "fog_canyon", "deepnest", "resting_grounds", "royal_waterways", "ancient_basin", "kingdoms_edge", "white_palace", "howling_cliffs", "the_abyss", "godhome", "crystal_peak_lift"]})))]
    pub areas_visited: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub markers: Vec<Marker>,
    /// `scenesVisited`: every room entered.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024), inner(regex(pattern = SCENE_RE))))]
    pub scenes_visited: Vec<String>,
    /// `scenesMapped`: rooms drawn on the map. The game seeds it with the
    /// rooms no area map covers (houses, dream rooms, cinematics).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024), inner(regex(pattern = SCENE_RE))))]
    pub scenes_mapped: Vec<String>,
    /// Map completion per area map, over the rooms the game ties to it.
    #[cfg_attr(feature = "schemas", schemars(length(max = 14)))]
    pub areas: Vec<MapArea>,
    /// Rooms the area maps cover, all areas.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 334)))]
    pub rooms_total: u32,
    /// Of those, the ones drawn.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 334)))]
    pub rooms_mapped: u32,
    /// `roomsMapped` over `roomsTotal`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub mapped_percent: f64,
    /// `scenesEncounteredBench`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub benches_seen: u32,
    /// `scenesEncounteredCocoon`: Lifeblood cocoons seen.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub cocoons_seen: u32,
}

/// One area map's rooms.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapArea {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["dirtmouth", "forgotten_crossroads", "greenpath", "fog_canyon", "queens_gardens", "fungal_wastes", "city_of_tears", "royal_waterways", "crystal_peak", "deepnest", "howling_cliffs", "kingdoms_edge", "resting_grounds", "ancient_basin"])))]
    pub id: &'static str,
    /// `map<Area>`: the area's map is bought.
    pub map_owned: bool,
    /// Rooms the game ties to this map.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 64)))]
    pub rooms: u32,
    /// Of those, the ones entered (`scenesVisited`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub rooms_visited: u32,
    /// Of those, the ones drawn (`scenesMapped`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub rooms_mapped: u32,
    /// `roomsMapped` over `rooms`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub mapped_percent: f64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["shell", "scarab", "token", "gleaming"])))]
    pub id: &'static str,
    /// `hasMarker_<c>`.
    pub owned: bool,
    /// `spareMarkers_<c>`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub spare: i64,
    /// `placedMarkers_<c>`: markers on the map.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub placed: u32,
    /// Where they sit on the map, in placing order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub positions: Vec<MapPoint>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Travel {
    /// Stag stations opened.
    #[cfg_attr(feature = "schemas", schemars(length(max = 11), extend("items" = {"enum": ["dirtmouth", "forgotten_crossroads", "greenpath", "queens_station", "queens_gardens", "city_storerooms", "kings_station", "resting_grounds", "distant_village", "hidden_station", "stag_nest"]})))]
    pub stations: Vec<&'static str>,
    /// `stationsOpened`, the game's counter.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 11)))]
    pub stations_opened: i64,
    /// `stagPosition`: the station the stag waits at, -1 before the first.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 20)))]
    pub stag_position: i64,
    /// `openedTramLower`: the Deepnest-Basin line.
    pub tram_lower_opened: bool,
    /// `openedTramRestingGrounds`: the Crossroads-Resting Grounds line.
    pub tram_upper_opened: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub tram_lower_position: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub tram_upper_position: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    /// `hasJournal`.
    pub has_journal: bool,
    /// `journalEntriesCompleted` as the game last counted it.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 164)))]
    pub entries_completed: i64,
    /// `journalNotesCompleted`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 164)))]
    pub notes_completed: i64,
    /// `journalEntriesTotal`: 146 plus the entries that only show once met.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 164)))]
    pub entries_total: i64,
    /// Entries with any progress.
    #[cfg_attr(feature = "schemas", schemars(length(max = 169)))]
    pub entries: Vec<JournalEntry>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = tables::JOURNAL_IDS.as_slice())))]
    pub id: &'static str,
    /// `killed<X>`: the entry is unlocked.
    pub killed: bool,
    /// Kills the Hunter's notes take: the value the game starts `kills<X>` at.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 45)))]
    pub kills_required: i64,
    /// Kills counted so far; the count stops at `killsRequired`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 45)))]
    pub kills: i64,
    /// `kills<X>`: kills still needed for the Hunter's notes.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 45)))]
    pub kills_left: i64,
    /// Unlocked with no kills left.
    pub notes: bool,
    /// `newData<X>`: not read in the journal yet.
    pub new: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    #[cfg_attr(feature = "schemas", schemars(length(max = 15)))]
    pub kinds: Vec<KindCount>,
    /// Every collectible taken, from the catalogue.
    #[cfg_attr(feature = "schemas", schemars(length(max = 202), extend("items" = {"enum": tables::COLLECTIBLE_IDS.as_slice()})))]
    pub found: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct KindCount {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["grub", "mask_shard", "vessel_fragment", "pale_ore", "charm_notch", "simple_key", "rancid_egg", "wanderers_journal", "hallownest_seal", "kings_idol", "arcane_egg", "whispering_root", "grimmkin_flame", "map", "stag"])))]
    pub kind: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 46)))]
    pub found: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 46)))]
    pub total: u32,
}

/// `sceneData`: the state of objects room by room.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SceneSummary {
    /// Rooms with any stored object.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50_000)))]
    pub rooms: u32,
    /// `persistentBoolItems`: walls, levers, items and one-off enemies.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50_000)))]
    pub objects: u32,
    /// Of those, the ones broken, pulled or taken.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50_000)))]
    pub objects_activated: u32,
    /// `persistentIntItems`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50_000)))]
    pub counters: u32,
    /// `geoRocks` seen.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50_000)))]
    pub geo_rocks: u32,
    /// Geo rocks with no hits left.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50_000)))]
    pub geo_rocks_broken: u32,
}

/// Every other `playerData` field that is not at its zero value, by its
/// PlayerData name: NPC conversations, doors, levers, walls and the like.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OtherFields {
    /// Booleans that are true.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2000), inner(regex(pattern = KEY_RE))))]
    pub flags: Vec<String>,
    /// Integers that are not 0.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub ints: Vec<NamedInt>,
    /// Decimals that are not 0.
    #[cfg_attr(feature = "schemas", schemars(length(max = 200)))]
    pub floats: Vec<NamedFloat>,
    /// Strings that are not empty.
    #[cfg_attr(feature = "schemas", schemars(length(max = 200)))]
    pub strings: Vec<NamedText>,
    /// Lists and objects the typed sections do not read, with their size.
    #[cfg_attr(feature = "schemas", schemars(length(max = 200)))]
    pub lists: Vec<NamedCount>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
pub struct NamedInt {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = KEY_RE)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648i64, max = 2_147_483_647i64)))]
    pub value: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
pub struct NamedFloat {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = KEY_RE)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1.0e9, max = 1.0e9)))]
    pub value: f64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
pub struct NamedText {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = KEY_RE)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = LABEL_RE)))]
    pub value: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
pub struct NamedCount {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = KEY_RE)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub items: u32,
}

/// One `user<N>_<version>.dat` copy.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4)))]
    pub slot: u8,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// The version in the file name.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = VERSION_RE)))]
    pub file_version: String,
    /// False when the file did not decode.
    pub readable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = VERSION_RE)))]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 36_000_000)))]
    pub play_time_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 112)))]
    pub completion_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub permadeath_mode: Option<i64>,
    /// The Modding API wrote this copy.
    pub modding_api: bool,
    /// The slot's own `user<N>.dat` is in the snapshot too.
    pub slot_present: bool,
}

/// `shared.dat`: settings and unlocks shared by every slot.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shared {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    pub encrypted: bool,
    pub trailer_valid: bool,
    pub padding_valid: bool,
    /// Achievements the game recorded as unlocked.
    #[cfg_attr(feature = "schemas", schemars(length(max = 63), extend("items" = {"enum": tables::ACHIEVEMENTS.as_slice()})))]
    pub achievements: Vec<&'static str>,
    /// `menuStyle`: the title screen style picked.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub menu_style: Option<i64>,
    /// `steelSoulMenu`: Steel Soul offered on the new game menu.
    pub steel_soul_unlocked: bool,
    /// `RecBossRushMode`: Godseeker mode offered on the new game menu.
    pub godseeker_mode_unlocked: bool,
    /// Other keys, raw.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub other: Vec<NamedText>,
}

/// One Steam emulator file.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorFile {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["gse_achievements", "codex_achievements", "rune_achievements"])))]
    pub kind: &'static str,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// Achievements marked earned.
    #[cfg_attr(feature = "schemas", schemars(length(max = 63)))]
    pub achievements: Vec<EmulatorAchievement>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorAchievement {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = tables::ACHIEVEMENTS.as_slice())))]
    pub id: &'static str,
    /// Unix seconds of the unlock, when recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000i64))
    )]
    pub unlocked_at: Option<i64>,
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

fn parse(files: &[SaveFile]) -> Option<Value> {
    let mut slot_files: [Option<&SaveFile>; 4] = [None; 4];
    let mut backup_files: Vec<(u8, String, &SaveFile)> = Vec::new();
    let mut shared: Option<&SaveFile> = None;
    let mut shared_bak: Option<&SaveFile> = None;
    let mut emulator_files: Vec<(&'static str, &SaveFile)> = Vec::new();
    for file in files {
        let name = file.file_name();
        let lower = name.to_ascii_lowercase();
        if let Some(index) = main_slot(&lower) {
            let Some(entry) = slot_files.get_mut(index) else {
                continue;
            };
            if entry.is_none_or(|current| file.modified_at_ms > current.modified_at_ms) {
                *entry = Some(file);
            }
        } else if let Some((slot, version)) = backup_slot(&lower) {
            backup_files.push((slot, version, file));
        } else if lower == "shared.dat" {
            shared = Some(file);
        } else if lower == "shared.dat.bak" {
            shared_bak = Some(file);
        } else if let Some(kind) = emulator_kind(file, &lower) {
            emulator_files.push((kind, file));
        }
    }

    let slots: Vec<Slot> = slot_files
        .iter()
        .enumerate()
        .filter_map(|(index, file)| read_slot(index, (*file)?))
        .collect();
    let mut backups: Vec<Backup> = backup_files
        .iter()
        .take(64)
        .map(|(slot, version, file)| {
            let present = slot_files
                .get(usize::from(*slot) - 1)
                .is_some_and(Option::is_some);
            read_backup(*slot, version, file, present)
        })
        .collect();
    backups.sort_by(|a, b| (a.slot, &a.file).cmp(&(b.slot, &b.file)));
    let shared = shared.or(shared_bak).and_then(read_shared);
    let emulator: Vec<EmulatorFile> = emulator_files
        .iter()
        .take(8)
        .filter_map(|(kind, file)| read_emulator(kind, file))
        .collect();

    // Emulator files alone count only when they hold an unlock.
    let unlocks = emulator.iter().any(|file| !file.achievements.is_empty());
    if slots.is_empty() && backups.is_empty() && shared.is_none() && !unlocks {
        return None;
    }
    serde_json::to_value(Document {
        slots,
        backups,
        shared,
        emulator,
    })
    .ok()
}

/// `user1.dat` ... `user4.dat` to a 0-based index.
fn main_slot(lower: &str) -> Option<usize> {
    let digit = lower.strip_prefix("user")?.strip_suffix(".dat")?;
    match digit {
        "1" => Some(0),
        "2" => Some(1),
        "3" => Some(2),
        "4" => Some(3),
        _ => None,
    }
}

/// `user<N>_<version>.dat` to the slot and the version.
fn backup_slot(name: &str) -> Option<(u8, String)> {
    let rest = name.strip_prefix("user")?.strip_suffix(".dat")?;
    let (digit, version) = rest.split_once('_')?;
    let slot = match digit {
        "1" => 1,
        "2" => 2,
        "3" => 3,
        "4" => 4,
        _ => return None,
    };
    is_version(version).then(|| (slot, version.to_owned()))
}

fn is_version(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    (2..=5).contains(&parts.len())
        && parts.first().is_some_and(|part| part.len() <= 5)
        && parts.iter().skip(1).all(|part| part.len() <= 6)
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn emulator_kind(file: &SaveFile, lower: &str) -> Option<&'static str> {
    let raw = file.raw_path.to_ascii_lowercase();
    match lower {
        "achievements.json" if raw.contains("gse saves") => Some("gse_achievements"),
        "achievements.ini" if raw.contains("/codex/") => Some("codex_achievements"),
        "achievements.ini" if raw.contains("/rune/") => Some("rune_achievements"),
        _ => None,
    }
}

fn read_small(file: &SaveFile, limit: u64) -> Option<Vec<u8>> {
    if file.size > limit {
        return None;
    }
    let bytes = file.read_prefix(limit + 1).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

struct Opened {
    root: Map<String, Value>,
    container: team_cherry::Decoded,
}

fn open(file: &SaveFile, limit: u64) -> Option<Opened> {
    let bytes = read_small(file, limit)?;
    let container = team_cherry::decode(&bytes)?;
    let root = match serde_json::from_slice::<Value>(&container.payload).ok()? {
        Value::Object(map) => map,
        _ => return None,
    };
    Some(Opened { root, container })
}

// ---------------------------------------------------------------------------
// PlayerData access
// ---------------------------------------------------------------------------

/// `playerData` with a record of every key read, so the fields no typed
/// section reads can be listed under `other`.
struct Pd<'a> {
    map: &'a Map<String, Value>,
    used: RefCell<BTreeSet<&'a str>>,
}

impl<'a> Pd<'a> {
    fn new(map: &'a Map<String, Value>) -> Self {
        Self {
            map,
            used: RefCell::new(BTreeSet::new()),
        }
    }

    fn get(&self, key: &str) -> Option<&'a Value> {
        let (name, value) = self.map.get_key_value(key)?;
        self.used.borrow_mut().insert(name.as_str());
        Some(value)
    }

    fn flag(&self, key: &str) -> bool {
        self.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    fn int(&self, key: &str) -> i64 {
        self.get(key).and_then(as_int).unwrap_or(0)
    }

    fn float(&self, key: &str) -> f64 {
        self.get(key)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
    }

    fn text(&self, key: &str) -> Option<&'a str> {
        self.get(key).and_then(Value::as_str)
    }

    fn list(&self, key: &str) -> &'a [Value] {
        let items = self
            .get(key)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        items.get(..MAX_LIST).unwrap_or(items)
    }

    fn object(&self, key: &str) -> Option<&'a Map<String, Value>> {
        self.get(key).and_then(Value::as_object)
    }

    /// Strings of a list that look like room names.
    fn scenes(&self, key: &str, max: usize) -> Vec<String> {
        self.list(key)
            .iter()
            .filter_map(Value::as_str)
            .filter(|scene| is_scene(scene))
            .take(max)
            .map(str::to_owned)
            .collect()
    }

    fn ids(&self, table: &[(&'static str, &'static str)]) -> Vec<&'static str> {
        table
            .iter()
            .filter(|(_, key)| self.flag(key))
            .map(|(id, _)| *id)
            .collect()
    }
}

fn as_int(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| {
        let float = value.as_f64()?;
        (float.is_finite() && float.fract() == 0.0 && float.abs() < 9.0e15).then_some(float as i64)
    })
}

fn obj_flag(map: Option<&Map<String, Value>>, key: &str) -> bool {
    map.and_then(|map| map.get(key))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn is_scene(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn is_label(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b" _().'&-".contains(&byte))
}

fn is_key(text: &str) -> bool {
    let mut bytes = text.bytes();
    (1..=64).contains(&text.len())
        && bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn scene_opt(text: Option<&str>) -> Option<String> {
    text.filter(|scene| is_scene(scene) && *scene != "None")
        .map(str::to_owned)
}

fn count_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn enum_value(id: i64, names: &[&'static str]) -> EnumValue {
    EnumValue {
        id,
        name: usize::try_from(id)
            .ok()
            .and_then(|index| names.get(index).copied()),
    }
}

// ---------------------------------------------------------------------------
// Slots
// ---------------------------------------------------------------------------

fn read_slot(index: usize, file: &SaveFile) -> Option<Slot> {
    let opened = open(file, MAX_SAVE_BYTES)?;
    let player = opened.root.get("playerData")?.as_object()?;
    let pd = Pd::new(player);
    let scene_data = opened.root.get("sceneData");
    let slot_number = u8::try_from(index + 1).unwrap_or(1);
    Some(build_slot(slot_number, file, &opened, &pd, scene_data))
}

fn build_slot(
    slot: u8,
    file: &SaveFile,
    opened: &Opened,
    pd: &Pd,
    scene_data: Option<&Value>,
) -> Slot {
    let picked = activated_objects(scene_data);
    let completion_percent = pd.float("completionPercentage");
    let completion_recount = completion_recount(pd);
    let profile_id = pd.int("profileID");
    let charms = charms(pd);
    let nail = nail(pd);

    let integrity = Integrity {
        encrypted: opened.container.encrypted,
        length_valid: opened.container.integrity.length_valid,
        trailer_valid: opened.container.integrity.trailer_valid,
        padding_valid: opened.container.integrity.padding_valid,
        completion_matches_recount: (completion_percent - completion_recount as f64).abs() < 0.01,
        charms_owned_matches: charms.owned_count == owned_recount(pd),
        notches_used_match: charms.notches_used == notches_recount(&charms),
        nail_damage_matches: nail.damage == nail.upgrades.saturating_mul(4).saturating_add(5),
        profile_id_matches_slot: profile_id == i64::from(slot),
        debug_flags: tables::DEBUG_FLAGS
            .iter()
            .copied()
            .filter(|key| pd.flag(key))
            .collect(),
        modding_api: pd.get("CurrentMaxHealth").is_some()
            || opened.root.contains_key("modData")
            || opened.root.contains_key("LoadedMods"),
        loaded_mods: loaded_mods(&opened.root),
        unknown_top_level_keys: count_u32(
            opened
                .root
                .keys()
                .filter(|key| {
                    !matches!(
                        key.as_str(),
                        "playerData" | "sceneData" | "modData" | "LoadedMods" | "Name"
                    )
                })
                .count(),
        ),
    };

    let mut built = Slot {
        slot,
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        version: pd
            .text("version")
            .filter(|text| is_version(text))
            .map(str::to_owned),
        profile_id,
        play_time_seconds: pd.float("playTime").floor() as i64,
        completion_percent,
        completion_recount,
        permadeath_mode: pd.int("permadeathMode"),
        godseeker_mode: pd.flag("bossRushMode"),
        integrity,
        health: health(pd),
        soul: soul(pd),
        geo: geo(pd),
        shade: shade(pd),
        location: location(pd),
        nail,
        spells: Spells {
            vengeful_spirit: pd.int("fireballLevel"),
            desolate_dive: pd.int("quakeLevel"),
            howling_wraiths: pd.int("screamLevel"),
        },
        items: items(pd),
        charms,
        bosses: bosses(pd),
        essence: essence(pd),
        grubs: Grubs {
            rescued: pd.int("grubsCollected"),
            rewards: pd.int("grubRewards"),
            final_reward: pd.flag("finalGrubRewardCollected"),
            scenes: pd.scenes("scenesGrubRescued", 64),
        },
        colosseum: Colosseum {
            warrior_opened: pd.flag("colosseumBronzeOpened"),
            warrior_completed: pd.flag("colosseumBronzeCompleted"),
            conqueror_opened: pd.flag("colosseumSilverOpened"),
            conqueror_completed: pd.flag("colosseumSilverCompleted"),
            fool_opened: pd.flag("colosseumGoldOpened"),
            fool_completed: pd.flag("colosseumGoldCompleted"),
        },
        grimm_troupe: grimm_troupe(pd),
        godhome: godhome(pd),
        delicate_flower: DelicateFlower {
            held: pd.flag("hasXunFlower"),
            broken: pd.flag("xunFlowerBroken"),
            times_broken: pd.int("xunFlowerBrokeTimes"),
            given_to_grey_mourner: pd.flag("xunFlowerGiven"),
            mourner_reward: pd.flag("xunRewardGiven"),
            given_to_elderbug: pd.flag("elderbugGaveFlower"),
            given_to_godseeker: pd.flag("givenGodseekerFlower"),
            given_to_oro: pd.flag("givenOroFlower"),
            given_to_white_lady: pd.flag("givenWhiteLadyFlower"),
            given_to_emilitia: pd.flag("givenEmilitiaFlower"),
        },
        map: map_progress(pd),
        travel: travel(pd),
        npcs: npcs::read(pd),
        journal: journal(pd),
        collectibles: collectibles(pd, &picked),
        scenes: scene_summary(scene_data),
        other: OtherFields {
            flags: Vec::new(),
            ints: Vec::new(),
            floats: Vec::new(),
            strings: Vec::new(),
            lists: Vec::new(),
        },
    };
    // Last, so it sees every key the sections above read.
    built.other = other_fields(pd);
    built
}

fn loaded_mods(root: &Map<String, Value>) -> u32 {
    let Some(mods) = root.get("LoadedMods") else {
        return 0;
    };
    let keys = mods
        .get("_keys")
        .and_then(Value::as_array)
        .map(Vec::len)
        .or_else(|| mods.as_object().map(Map::len))
        .or_else(|| mods.as_array().map(Vec::len))
        .unwrap_or(0);
    count_u32(keys)
}

fn health(pd: &Pd) -> Health {
    let base_masks = pd.int("maxHealthBase");
    let mask_shards_held = pd.int("heartPieces");
    Health {
        masks: pd.int("health"),
        max_masks: pd.int("maxHealth"),
        base_masks,
        mask_cap: pd.int("maxHealthCap"),
        mask_shards_held,
        mask_shards_collected: base_masks
            .saturating_sub(5)
            .saturating_mul(4)
            .saturating_add(mask_shards_held),
        lifeblood_masks: pd.int("healthBlue"),
        joni_lifeblood_masks: pd.int("joniHealthBlue"),
    }
}

fn soul(pd: &Pd) -> Soul {
    let reserve_max = pd.int("MPReserveMax");
    let vessel_fragments_held = pd.int("vesselFragments");
    Soul {
        soul: pd.int("MPCharge"),
        max_soul: pd.int("maxMP"),
        reserve_soul: pd.int("MPReserve"),
        reserve_max,
        vessel_fragments_held,
        vessel_fragments_collected: (reserve_max / 33)
            .saturating_mul(3)
            .saturating_add(vessel_fragments_held),
        soul_limited: pd.flag("soulLimited"),
        focus_cost: pd.int("focusMP_amount"),
    }
}

fn geo(pd: &Pd) -> Geo {
    Geo {
        geo: pd.int("geo"),
        shade_geo: pd.int("geoPool"),
        bank: Bank {
            account_opened: pd.flag("bankerAccountPurchased"),
            balance: pd.int("bankerBalance"),
            theft: pd.int("bankerTheft"),
        },
        fountain_geo: pd.int("fountainGeo"),
    }
}

fn shade(pd: &Pd) -> Option<Shade> {
    let scene = scene_opt(pd.text("shadeScene"));
    let zone = pd.text("shadeMapZone");
    let x = pd.float("shadePositionX");
    let y = pd.float("shadePositionY");
    let health = pd.int("shadeHealth");
    let soul = pd.int("shadeMP");
    let fireball_level = pd.int("shadeFireballLevel");
    let quake_level = pd.int("shadeQuakeLevel");
    let scream_level = pd.int("shadeScreamLevel");
    let special_type = pd.int("shadeSpecialType");
    let map_position = map_point(pd.object("shadeMapPos"));
    Some(Shade {
        scene: scene?,
        map_zone: zone
            .filter(|zone| !zone.is_empty() && zone.len() <= 32)
            .map(str::to_ascii_lowercase)
            .filter(|zone| {
                zone.bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            }),
        x,
        y,
        health,
        soul,
        fireball_level,
        quake_level,
        scream_level,
        special_type,
        map_position,
    })
}

/// A `{x, y, z}` map vector. The game parks unused ones at -10000.
fn map_point(map: Option<&Map<String, Value>>) -> Option<MapPoint> {
    let map = map?;
    let axis = |key: &str| {
        map.get(key)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite() && value.abs() < 1000.0)
    };
    Some(MapPoint {
        x: axis("x")?,
        y: axis("y")?,
    })
}

fn location(pd: &Pd) -> Location {
    Location {
        respawn_scene: scene_opt(pd.text("respawnScene")),
        respawn_marker: pd
            .text("respawnMarkerName")
            .filter(|marker| is_label(marker))
            .map(str::to_owned),
        respawn_type: pd.int("respawnType"),
        at_bench: pd.flag("atBench"),
        map_zone: enum_value(pd.int("mapZone"), &tables::MAP_ZONES),
        current_area: pd.int("currentArea"),
        environment: enum_value(pd.int("environmentType"), &tables::ENVIRONMENTS),
    }
}

fn nail(pd: &Pd) -> Nail {
    Nail {
        damage: pd.int("nailDamage"),
        upgrades: pd.int("nailSmithUpgrades"),
        honed: pd.flag("honedNail"),
        beam_damage: pd.int("beamDamage"),
        cyclone_slash: pd.flag("hasCyclone"),
        great_slash: pd.flag("hasDashSlash"),
        dash_slash: pd.flag("hasUpwardSlash"),
        all_nail_arts: pd.flag("hasAllNailArts"),
    }
}

fn items(pd: &Pd) -> Items {
    Items {
        key_items: pd.ids(&tables::KEY_ITEMS),
        shopkeepers_key_used: pd.flag("gaveSlykey"),
        elegant_key_used: pd.flag("usedWhiteKey"),
        simple_keys: pd.int("simpleKeys"),
        rancid_eggs: pd.int("rancidEggs"),
        pale_ore: pd.int("ore"),
        relics: tables::RELICS
            .iter()
            .map(|(id, held, found, sold, _)| Relic {
                id,
                held: pd.int(held),
                sold: pd.int(sold),
                found: pd.flag(found),
            })
            .collect(),
    }
}

fn charm_form(pd: &Pd, number: usize) -> &'static str {
    let base = tables::CHARMS
        .get(number.wrapping_sub(1))
        .copied()
        .unwrap_or("kingsoul");
    match number {
        23 if pd.flag("fragileHealth_unbreakable") => "unbreakable_heart",
        24 if pd.flag("fragileGreed_unbreakable") => "unbreakable_greed",
        25 if pd.flag("fragileStrength_unbreakable") => "unbreakable_strength",
        36 => match pd.int("royalCharmState") {
            4 => "void_heart",
            3 => "kingsoul",
            _ => "white_fragment",
        },
        40 if pd.int("grimmChildLevel") >= 5 => "carefree_melody",
        _ => base,
    }
}

fn charms(pd: &Pd) -> Charms {
    let list = (1..=40usize)
        .map(|number| Charm {
            number: u8::try_from(number).unwrap_or(0),
            id: charm_form(pd, number),
            owned: pd.flag(&format!("gotCharm_{number}")),
            equipped: pd.flag(&format!("equippedCharm_{number}")),
            cost: pd.int(&format!("charmCost_{number}")),
            new: pd.flag(&format!("newCharm_{number}")),
            broken: (23..=25).contains(&number) && pd.flag(&format!("brokenCharm_{number}")),
        })
        .collect();
    Charms {
        notches: pd.int("charmSlots"),
        notches_used: pd.int("charmSlotsFilled"),
        owned_count: pd.int("charmsOwned"),
        overcharmed: pd.flag("overcharmed"),
        can_overcharm: pd.flag("canOvercharm"),
        royal_charm_state: pd.int("royalCharmState"),
        salubra_blessing: pd.flag("salubraBlessing"),
        equipped_order: pd
            .list("equippedCharms")
            .iter()
            .filter_map(as_int)
            .take(40)
            .collect(),
        list,
    }
}

/// `PlayerData.CountCharms`: gotCharm 1-35 and 37-40, and the 36th once
/// whole (`royalCharmState` above 2).
fn owned_recount(pd: &Pd) -> i64 {
    let owned = (1..=40)
        .filter(|number| *number != 36)
        .filter(|number| pd.flag(&format!("gotCharm_{number}")))
        .count();
    let royal = i64::from(pd.int("royalCharmState") > 2);
    i64::try_from(owned).unwrap_or(0) + royal
}

/// `PlayerData.CalculateNotchesUsed`.
fn notches_recount(charms: &Charms) -> i64 {
    charms
        .list
        .iter()
        .filter(|charm| charm.equipped)
        .map(|charm| charm.cost)
        .fold(0i64, i64::saturating_add)
}

/// `PlayerData.CountGameCompletion`.
fn completion_recount(pd: &Pd) -> i64 {
    let one = |key: &str| i64::from(pd.flag(key));
    let mut total = owned_recount(pd);
    for key in [
        "killedFalseKnight",
        "hornet1Defeated",
        "hornetOutskirtsDefeated",
        "killedMantisLord",
        "killedMageLord",
        "killedDungDefender",
        "killedBlackKnight",
        "killedInfectedKnight",
        "killedMimicSpider",
        "killedMegaJellyfish",
        "killedTraitorLord",
        "killedJarCollector",
        "killedBigFly",
        "killedMawlek",
        "killedHiveKnight",
        "colosseumBronzeCompleted",
        "colosseumSilverCompleted",
        "colosseumGoldCompleted",
        "killedGhostAladar",
        "killedGhostHu",
        "killedGhostXero",
        "killedGhostMarkoth",
        "killedGhostNoEyes",
        "killedGhostMarmu",
        "killedGhostGalien",
        "hasCyclone",
        "hasDashSlash",
        "hasUpwardSlash",
        "lurienDefeated",
        "hegemolDefeated",
        "monomonDefeated",
        "hasDreamNail",
        "dreamNailUpgraded",
        "mothDeparted",
        "killedGrimm",
        "hasGodfinder",
    ] {
        total += one(key);
    }
    for key in [
        "hasDash",
        "hasWalljump",
        "hasDoubleJump",
        "hasAcidArmour",
        "hasSuperDash",
        "hasShadowDash",
        "hasKingsBrand",
    ] {
        total += 2 * one(key);
    }
    for key in [
        "fireballLevel",
        "quakeLevel",
        "screamLevel",
        "nailSmithUpgrades",
    ] {
        total = total.saturating_add(pd.int(key));
    }
    total = total.saturating_add(pd.int("maxHealthBase").saturating_sub(5));
    total += match pd.int("MPReserveMax") {
        33 => 1,
        66 => 2,
        99 => 3,
        _ => 0,
    };
    if pd.flag("killedNightmareGrimm") || pd.flag("destroyedNightmareLantern") {
        total += 1;
    }
    for tier in 1..=4 {
        total += i64::from(obj_flag(
            pd.object(&format!("bossDoorStateTier{tier}")),
            "completed",
        ));
    }
    total
}

fn bosses(pd: &Pd) -> Bosses {
    let defeated = pd.ids(&tables::BOSSES);
    Bosses {
        defeated_count: count_u32(defeated.len()),
        defeated,
        dreamers: Dreamers {
            lurien: pd.flag("lurienDefeated"),
            monomon: pd.flag("monomonDefeated"),
            herrah: pd.flag("hegemolDefeated"),
            count: pd.int("guardiansDefeated"),
        },
        warrior_dreams: tables::DREAM_WARRIORS
            .iter()
            .map(|(id, state, encountered, _, journal)| WarriorDream {
                id,
                state: pd.int(state),
                encountered: pd.flag(encountered),
                journal: pd.flag(&format!("killed{journal}")),
            })
            .collect(),
        white_defender_defeats: pd.int("whiteDefenderDefeats"),
        grey_prince_defeats: pd.int("greyPrinceDefeats"),
        hollow_knight_unchained: pd.flag("unchainedHollowKnight"),
    }
}

fn essence(pd: &Pd) -> Essence {
    let dreamgate = pd.flag("hasDreamGate") && pd.text("dreamGateScene").is_some_and(is_scene);
    let gate_x = pd.float("dreamGateX");
    let gate_y = pd.float("dreamGateY");
    let gate_map = map_point(pd.object("dreamgateMapPos"));
    Essence {
        essence: pd.int("dreamOrbs"),
        essence_spent: pd.int("dreamOrbsSpent"),
        seer_rewards: pd.ids(&tables::SEER_REWARDS),
        seer_ascended: pd.flag("mothDeparted"),
        roots_completed: pd.scenes("scenesEncounteredDreamPlantC", 32),
        roots_found: count_u32(pd.list("scenesEncounteredDreamPlant").len()),
        dreamgate_scene: pd
            .flag("hasDreamGate")
            .then(|| scene_opt(pd.text("dreamGateScene")))
            .flatten(),
        dreamgate_position: dreamgate.then_some(RoomPoint {
            x: gate_x,
            y: gate_y,
        }),
        dreamgate_map_position: gate_map.filter(|_| dreamgate),
    }
}

fn grimm_troupe(pd: &Pd) -> GrimmTroupe {
    GrimmTroupe {
        lantern_lit: pd.flag("nightmareLanternLit"),
        troupe_in_town: pd.flag("troupeInTown"),
        grimmchild_level: pd.int("grimmChildLevel"),
        flames_held: pd.int("flamesCollected"),
        flame_scenes: pd.scenes("scenesFlameCollected", 32),
        grimm_defeated: pd.flag("killedGrimm"),
        nightmare_king_defeated: pd.flag("killedNightmareGrimm"),
        banished: pd.flag("destroyedNightmareLantern"),
        brumm_flame: pd.flag("gotBrummsFlame"),
        grimm_notch: pd.flag("gotGrimmNotch"),
        divine_in_town: pd.flag("divineInTown"),
        lantern_appeared: pd.flag("nightmareLanternAppeared"),
        grimmchild_awoken: pd.flag("grimmchildAwoken"),
    }
}

fn godhome(pd: &Pd) -> Godhome {
    let pantheons = tables::PANTHEONS
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let door = pd.object(&format!("bossDoorStateTier{}", index + 1));
            Pantheon {
                id,
                can_unlock: obj_flag(door, "canUnlock"),
                unlocked: obj_flag(door, "unlocked"),
                completed: obj_flag(door, "completed"),
                all_bindings: obj_flag(door, "allBindings"),
                no_hits: obj_flag(door, "noHits"),
                bound_nail: obj_flag(door, "boundNail"),
                bound_shell: obj_flag(door, "boundShell"),
                bound_charms: obj_flag(door, "boundCharms"),
                bound_soul: obj_flag(door, "boundSoul"),
            }
        })
        .collect();
    let statues: Vec<Statue> = tables::STATUES
        .iter()
        .filter_map(|(key, id)| {
            let state = pd.object(&format!("statueState{key}"));
            let statue = Statue {
                id,
                seen: obj_flag(state, "hasBeenSeen"),
                unlocked: obj_flag(state, "isUnlocked"),
                attuned: obj_flag(state, "completedTier1"),
                ascended: obj_flag(state, "completedTier2"),
                radiant: obj_flag(state, "completedTier3"),
                alt_version: obj_flag(state, "usingAltVersion"),
            };
            (statue.seen || statue.unlocked || statue.attuned || statue.alt_version)
                .then_some(statue)
        })
        .collect();
    let last_run = pd.object("currentBossSequence").and_then(|run| {
        let door = run.get("playerData").and_then(Value::as_str)?;
        let tier = door.strip_prefix("bossDoorStateTier")?;
        let pantheon = tier
            .parse::<usize>()
            .ok()
            .and_then(|tier| tables::PANTHEONS.get(tier.wrapping_sub(1)).copied());
        Some(PantheonRun {
            pantheon,
            bindings: run.get("bindings").and_then(as_int).unwrap_or(0),
            timer_seconds: run
                .get("timer")
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite())
                .unwrap_or(0.0),
            knight_damaged: run
                .get("knightDamaged")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
    });
    Godhome {
        godseeker_awake: pd.flag("godseekerUnlocked"),
        godtuner: pd.flag("hasGodfinder"),
        eternal_ordeal: pd.flag("ordealAchieved"),
        pantheons,
        statues_attuned: count_u32(statues.iter().filter(|statue| statue.attuned).count()),
        statues_ascended: count_u32(statues.iter().filter(|statue| statue.ascended).count()),
        statues_radiant: count_u32(statues.iter().filter(|statue| statue.radiant).count()),
        statues,
        unlocked_boss_scenes: pd
            .list("unlockedBossScenes")
            .iter()
            .filter_map(Value::as_str)
            .filter(|scene| is_label(scene))
            .take(64)
            .map(str::to_owned)
            .collect(),
        last_run,
    }
}

fn map_progress(pd: &Pd) -> MapProgress {
    let markers = [
        ("shell", "r"),
        ("scarab", "b"),
        ("token", "y"),
        ("gleaming", "w"),
    ]
    .iter()
    .map(|(id, colour)| {
        let placed = pd.list(&format!("placedMarkers_{colour}"));
        Marker {
            id,
            owned: pd.flag(&format!("hasMarker_{colour}")),
            spare: pd.int(&format!("spareMarkers_{colour}")),
            placed: count_u32(placed.len()),
            positions: placed
                .iter()
                .take(6)
                .filter_map(|point| map_point(point.as_object()))
                .collect(),
        }
    })
    .collect();
    let visited: BTreeSet<&str> = pd
        .list("scenesVisited")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let mapped: BTreeSet<&str> = pd
        .list("scenesMapped")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let areas: Vec<MapArea> = tables::AREA_MAPS
        .iter()
        .enumerate()
        .map(|(index, (id, key))| {
            let rooms = || {
                tables::MAP_ROOMS
                    .iter()
                    .filter(move |(_, area)| *area == index)
            };
            let total = rooms().count();
            let drawn = rooms().filter(|(scene, _)| mapped.contains(scene)).count();
            MapArea {
                id,
                map_owned: pd.flag(key),
                rooms: count_u32(total),
                rooms_visited: count_u32(
                    rooms().filter(|(scene, _)| visited.contains(scene)).count(),
                ),
                rooms_mapped: count_u32(drawn),
                mapped_percent: percent(drawn, total),
            }
        })
        .collect();
    let rooms_mapped = tables::MAP_ROOMS
        .iter()
        .filter(|(scene, _)| mapped.contains(scene))
        .count();
    MapProgress {
        has_map: pd.flag("hasMap"),
        all_rooms: pd.flag("mapAllRooms"),
        area_maps: pd.ids(&tables::AREA_MAPS),
        pins: pd.ids(&tables::PINS),
        areas_visited: pd.ids(&tables::AREAS),
        markers,
        scenes_visited: pd.scenes("scenesVisited", 1024),
        scenes_mapped: pd.scenes("scenesMapped", 1024),
        areas,
        rooms_total: count_u32(tables::MAP_ROOMS.len()),
        rooms_mapped: count_u32(rooms_mapped),
        mapped_percent: percent(rooms_mapped, tables::MAP_ROOMS.len()),
        benches_seen: count_u32(pd.list("scenesEncounteredBench").len()),
        cocoons_seen: count_u32(pd.list("scenesEncounteredCocoon").len()),
    }
}

/// `part` of `whole` as a 0-100 number with one decimal.
fn percent(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        return 0.0;
    }
    let tenths = (part.min(whole) * 1000 + whole / 2) / whole;
    tenths as f64 / 10.0
}

fn travel(pd: &Pd) -> Travel {
    Travel {
        stations: pd.ids(&tables::STATIONS),
        stations_opened: pd.int("stationsOpened"),
        stag_position: pd.int("stagPosition"),
        tram_lower_opened: pd.flag("openedTramLower"),
        tram_upper_opened: pd.flag("openedTramRestingGrounds"),
        tram_lower_position: pd.int("tramLowerPosition"),
        tram_upper_position: pd.int("tramRestingGroundsPosition"),
    }
}

fn journal(pd: &Pd) -> Journal {
    let entries = tables::JOURNAL
        .iter()
        .filter_map(|entry| {
            let killed = pd.flag(&format!("killed{}", entry.key));
            let kills_left = pd.int(&format!("kills{}", entry.key));
            let new = pd.flag(&format!("newData{}", entry.key));
            let touched = killed || new || kills_left != entry.kills_for_notes;
            touched.then_some(JournalEntry {
                id: entry.id,
                killed,
                kills_required: entry.kills_for_notes,
                kills: entry
                    .kills_for_notes
                    .saturating_sub(kills_left)
                    .clamp(0, entry.kills_for_notes),
                kills_left,
                notes: killed && kills_left <= 0,
                new,
            })
        })
        .collect();
    Journal {
        has_journal: pd.flag("hasJournal"),
        entries_completed: pd.int("journalEntriesCompleted"),
        notes_completed: pd.int("journalNotesCompleted"),
        entries_total: pd.int("journalEntriesTotal"),
        entries,
    }
}

/// `sceneData.persistentBoolItems` that are activated, as (room, object).
fn activated_objects(scene_data: Option<&Value>) -> BTreeSet<(String, String)> {
    scene_list(scene_data, "persistentBoolItems")
        .iter()
        .filter(|item| item.get("activated").and_then(Value::as_bool) == Some(true))
        .filter_map(|item| {
            let scene = item.get("sceneName")?.as_str()?;
            let id = item.get("id")?.as_str()?;
            Some((scene.to_owned(), id.to_owned()))
        })
        .collect()
}

fn scene_list<'a>(scene_data: Option<&'a Value>, key: &str) -> &'a [Value] {
    let items = scene_data
        .and_then(|data| data.get(key))
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    items.get(..MAX_SCENE_ITEMS).unwrap_or(items)
}

fn scene_summary(scene_data: Option<&Value>) -> SceneSummary {
    let bools = scene_list(scene_data, "persistentBoolItems");
    let ints = scene_list(scene_data, "persistentIntItems");
    let rocks = scene_list(scene_data, "geoRocks");
    let rooms: BTreeSet<&str> = bools
        .iter()
        .chain(ints)
        .chain(rocks)
        .filter_map(|item| item.get("sceneName").and_then(Value::as_str))
        .collect();
    SceneSummary {
        rooms: count_u32(rooms.len()),
        objects: count_u32(bools.len()),
        objects_activated: count_u32(
            bools
                .iter()
                .filter(|item| item.get("activated").and_then(Value::as_bool) == Some(true))
                .count(),
        ),
        counters: count_u32(ints.len()),
        geo_rocks: count_u32(rocks.len()),
        geo_rocks_broken: count_u32(
            rocks
                .iter()
                .filter(|item| item.get("hitsLeft").and_then(as_int) == Some(0))
                .count(),
        ),
    }
}

fn collectibles(pd: &Pd, picked: &BTreeSet<(String, String)>) -> Collectibles {
    let roots = pd.scenes("scenesEncounteredDreamPlantC", 64);
    let flames = pd.scenes("scenesFlameCollected", 64);
    let grub_rewards = pd.int("grubRewards");
    // Once the ritual is over every flame was taken, whatever the list says;
    // not after a banishment, when the rest were never taken.
    let ritual_done = pd.int("grimmChildLevel") == 4 || pd.flag("killedNightmareGrimm");
    let has_object = |scene: &str, id: &str| picked.contains(&(scene.to_owned(), id.to_owned()));
    let found: Vec<&tables::Collectible> = tables::COLLECTIBLES
        .iter()
        .filter(|item| match item.how {
            How::Object(id) => has_object(item.scene, id),
            How::Flag(key) => pd.flag(key),
            How::Seer(key) => pd.flag(key),
            How::Grubs(count) => {
                grub_rewards >= count || has_object("Crossroads_38", &format!("Reward {count}"))
            }
            How::Root => {
                has_object(item.scene, "Dream Plant") || roots.iter().any(|s| s == item.scene)
            }
            How::Flame => ritual_done || flames.iter().any(|s| s == item.scene),
        })
        .collect();
    let kinds = tables::KINDS
        .iter()
        .map(|(kind, name)| KindCount {
            kind: name,
            found: count_u32(found.iter().filter(|item| item.kind == *kind).count()),
            total: count_u32(
                tables::COLLECTIBLES
                    .iter()
                    .filter(|item| item.kind == *kind)
                    .count(),
            ),
        })
        .collect();
    Collectibles {
        kinds,
        found: found.iter().map(|item| item.id).collect(),
    }
}

fn other_fields(pd: &Pd) -> OtherFields {
    let used = pd.used.borrow();
    let mut other = OtherFields {
        flags: Vec::new(),
        ints: Vec::new(),
        floats: Vec::new(),
        strings: Vec::new(),
        lists: Vec::new(),
    };
    for (key, value) in pd.map {
        if used.contains(key.as_str()) || !is_key(key) {
            continue;
        }
        match value {
            Value::Bool(true) if other.flags.len() < 2000 => other.flags.push(key.clone()),
            Value::Number(number) => {
                if let Some(int) = number.as_i64() {
                    if int != 0 && other.ints.len() < 1000 {
                        other.ints.push(NamedInt {
                            id: key.clone(),
                            value: int,
                        });
                    }
                } else if let Some(float) = number.as_f64()
                    && float != 0.0
                    && float.is_finite()
                    && other.floats.len() < 200
                {
                    other.floats.push(NamedFloat {
                        id: key.clone(),
                        value: float,
                    });
                }
            }
            Value::String(text) if is_label(text) && other.strings.len() < 200 => {
                other.strings.push(NamedText {
                    id: key.clone(),
                    value: text.clone(),
                });
            }
            Value::Array(items) if !items.is_empty() && other.lists.len() < 200 => {
                other.lists.push(NamedCount {
                    id: key.clone(),
                    items: count_u32(items.len()),
                });
            }
            Value::Object(map) if other.lists.len() < 200 => {
                other.lists.push(NamedCount {
                    id: key.clone(),
                    items: count_u32(map.len()),
                });
            }
            _ => {}
        }
    }
    other
}

// ---------------------------------------------------------------------------
// Backups, shared.dat and emulator files
// ---------------------------------------------------------------------------

fn read_backup(slot: u8, version: &str, file: &SaveFile, slot_present: bool) -> Backup {
    let mut backup = Backup {
        slot,
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        file_version: version.to_owned(),
        readable: false,
        version: None,
        play_time_seconds: None,
        completion_percent: None,
        permadeath_mode: None,
        modding_api: false,
        slot_present,
    };
    let Some(opened) = open(file, MAX_SAVE_BYTES) else {
        return backup;
    };
    let Some(player) = opened.root.get("playerData").and_then(Value::as_object) else {
        return backup;
    };
    let float = |key: &str| {
        player
            .get(key)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
    };
    backup.readable = true;
    backup.version = player
        .get("version")
        .and_then(Value::as_str)
        .filter(|text| is_version(text))
        .map(str::to_owned);
    backup.play_time_seconds = float("playTime").map(|seconds| seconds.floor() as i64);
    backup.completion_percent = float("completionPercentage");
    backup.permadeath_mode = player.get("permadeathMode").and_then(as_int);
    backup.modding_api = player.contains_key("CurrentMaxHealth")
        || opened.root.contains_key("modData")
        || opened.root.contains_key("LoadedMods");
    backup
}

fn read_shared(file: &SaveFile) -> Option<Shared> {
    let opened = open(file, MAX_SMALL_BYTES)?;
    let pairs = opened.root.get("pairs")?.as_array()?;
    let mut achievements = BTreeSet::new();
    let mut shared = Shared {
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        encrypted: opened.container.encrypted,
        trailer_valid: opened.container.integrity.trailer_valid,
        padding_valid: opened.container.integrity.padding_valid,
        achievements: Vec::new(),
        menu_style: None,
        steel_soul_unlocked: false,
        godseeker_mode_unlocked: false,
        other: Vec::new(),
    };
    for pair in pairs.iter().take(MAX_LIST) {
        let Some(key) = pair.get("Key").and_then(Value::as_str) else {
            continue;
        };
        let value = pair.get("Value").and_then(Value::as_str).unwrap_or("");
        let on = value.trim() == "1";
        if let Some(id) = tables::ACHIEVEMENTS.iter().find(|id| **id == key) {
            if on {
                achievements.insert(*id);
            }
            continue;
        }
        match key {
            "menuStyle" => shared.menu_style = value.trim().parse().ok(),
            "steelSoulMenu" => shared.steel_soul_unlocked = on,
            "RecBossRushMode" => shared.godseeker_mode_unlocked = on,
            _ if is_key(key) && is_label(value) && shared.other.len() < 64 => {
                shared.other.push(NamedText {
                    id: key.to_owned(),
                    value: value.to_owned(),
                });
            }
            _ => {}
        }
    }
    // In the game's list order.
    shared.achievements = tables::ACHIEVEMENTS
        .iter()
        .copied()
        .filter(|id| achievements.contains(id))
        .collect();
    Some(shared)
}

fn read_emulator(kind: &'static str, file: &SaveFile) -> Option<EmulatorFile> {
    let bytes = read_small(file, MAX_SMALL_BYTES)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut out = EmulatorFile {
        kind,
        file: file.relative_path.clone(),
        achievements: Vec::new(),
    };
    match kind {
        "gse_achievements" => {
            let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
            let map = root.as_object()?;
            for id in tables::ACHIEVEMENTS {
                let Some(entry) = map.get(id) else {
                    continue;
                };
                if entry.get("earned").and_then(Value::as_bool) != Some(true) {
                    continue;
                }
                let time = entry.get("earned_time").and_then(as_int);
                out.achievements.push(EmulatorAchievement {
                    id,
                    unlocked_at: time.filter(|time| *time > 0),
                });
            }
        }
        _ => {
            for (id, fields) in ini_sections(&text) {
                let Some(id) = tables::ACHIEVEMENTS
                    .iter()
                    .copied()
                    .find(|known| *known == id)
                else {
                    continue;
                };
                let field = |name: &str| {
                    fields
                        .iter()
                        .find(|(key, _)| key.eq_ignore_ascii_case(name))
                        .and_then(|(_, value)| value.trim().parse::<i64>().ok())
                };
                if field("Achieved") != Some(1) {
                    continue;
                }
                out.achievements.push(EmulatorAchievement {
                    id,
                    unlocked_at: field("UnlockTime").filter(|time| *time > 0),
                });
            }
        }
    }
    Some(out)
}

/// `[SECTION]` headers with their `key=value` lines.
fn ini_sections(text: &str) -> Vec<(&str, Vec<(&str, &str)>)> {
    let mut sections: Vec<(&str, Vec<(&str, &str)>)> = Vec::new();
    for line in text.lines().take(10_000) {
        let line = line.trim();
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            if sections.len() >= MAX_LIST {
                break;
            }
            sections.push((name.trim(), Vec::new()));
        } else if let Some((key, value)) = line.split_once('=')
            && let Some((_, fields)) = sections.last_mut()
            && fields.len() < 64
        {
            fields.push((key.trim(), value.trim()));
        }
    }
    sections
}
