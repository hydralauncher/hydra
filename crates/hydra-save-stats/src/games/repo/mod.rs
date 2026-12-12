//! R.E.P.O. (Steam 3241660), semiwork's co-op extraction game.
//!
//! Every file is Easy Save 3 (`formats::easy_save_3`) under `%UserProfile%/AppData/LocalLow/
//! semiwork/Repo`:
//! - `saves/<folder>/<folder>.es3`: one run, written by the host when a level or the shop ends.
//!   The folder is `REPO_SAVE_yyyy_MM_dd_HH_mm_ss` (when the run started). Before each write the
//!   game renames the old file to `<folder>_BACKUP<n>.es3` with a rising `n` and never deletes
//!   backups, so the backups are the run's history. Encrypted with one game-wide password.
//! - `MetaSave.es3` (+ `MetaSave_BACKUP*.es3`): account-wide cosmetics, encrypted.
//!   `MetaSaveModded.es3` is the REPOLib mod's copy for modded cosmetics.
//! - `SettingsData.es3`: settings plus `RunsPlayed` and tutorial counters, plain JSON.
//! - Key bindings and `CurrentLocale.es3` hold no gameplay data and are skipped.
//!
//! A run save keeps `teamName`, `dateAndTime`, `timePlayed`, `playerNames` (SteamID to Steam
//! name), `saveVersion` and `dictionaryOfDictionaries`: `runStats` plus per-item dictionaries
//! keyed by item id and per-player dictionaries keyed by SteamID. Dictionaries the game strips
//! drop their zero entries, so a missing entry means 0. SteamIDs and Steam names never reach the
//! document: players are listed in file order.
//!
//! Sources (facts only, no code copied):
//! - The password and key derivation: github.com/rosseto-rafael/repo-save-editor
//!   (`src/lib/encryption-key.ts`, no license file) and github.com/erenkarakal/REPO-Save-Editor
//!   (MIT).
//! - Field meanings, item names, item caps and the cosmetic catalog:
//!   github.com/Firetoox/REPO-Save-Editor (MIT, `lib/model.js`, `lib/catalog.js`,
//!   `lib/cosmetics.json`), github.com/Yoruxyv/RepoDitor (MIT, `docs/research/
//!   reverse-engineering.md`: zero-based level, `save level`, battery entries, Int32 limit),
//!   github.com/luccasfr/repo-save-editor (no license: max health 100 + 20 per upgrade).
//! - Game logic read for facts in decompiled snapshots: github.com/dwgx/Rep0S2cLeak and
//!   github.com/notorious-b-i-g/Repo_source- (`StatsManager`, `RunManager`, `ChargingStation`,
//!   `ShopManager`, `ItemBattery`) and the member dump in github.com/lyricss1/RepoMayhem (MIT,
//!   `research/fulldump.txt`: `SaveLevel` and `Rarity` enums, `MetaManager` fields).

mod tables;

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::formats::easy_save_3::{self, OrderedMap, Typed};
use crate::{Game, SaveFile};

pub const GAME: Game = Game {
    slug: "repo",
    contract_version: 1,
    steam_app_ids: &["3241660"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// The Easy Save 3 password every R.E.P.O. save editor uses (`StatsManager.totallyNormalString`).
const PASSWORD: &[u8] = b"Why would you want to cheat?... :o It's no fun. :') :'D";
/// Run saves are a few KiB; anything far bigger is not one.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 16 * 1024 * 1024;
const MAX_SAVES: usize = 64;
/// Backups pile up without limit; only the newest are read.
const MAX_HISTORY: usize = 128;
const MAX_PLAYERS: usize = 256;
const MAX_LIST: usize = 2048;
const MAX_NAMED: usize = 256;
const MAX_ID_CHARS: usize = 128;
const SAVE_PREFIX: &str = "REPO_SAVE_";
const INVENTORY_SPOTS: [&str; 3] = [
    "playerInventorySpot1",
    "playerInventorySpot2",
    "playerInventorySpot3",
];

/// Per-player upgrade dictionaries the game writes, with the shop item that raises each.
const UPGRADES: [(&str, Option<&str>); 13] = [
    ("playerUpgradeHealth", Some("Item Upgrade Player Health")),
    ("playerUpgradeStamina", Some("Item Upgrade Player Energy")),
    (
        "playerUpgradeExtraJump",
        Some("Item Upgrade Player Extra Jump"),
    ),
    (
        "playerUpgradeLaunch",
        Some("Item Upgrade Player Tumble Launch"),
    ),
    ("playerUpgradeRange", Some("Item Upgrade Player Grab Range")),
    (
        "playerUpgradeStrength",
        Some("Item Upgrade Player Grab Strength"),
    ),
    // No shop item raises Throw in the current catalog.
    ("playerUpgradeThrow", None),
    (
        "playerUpgradeSpeed",
        Some("Item Upgrade Player Sprint Speed"),
    ),
    (
        "playerUpgradeCrouchRest",
        Some("Item Upgrade Player Crouch Rest"),
    ),
    (
        "playerUpgradeTumbleWings",
        Some("Item Upgrade Player Tumble Wings"),
    ),
    (
        "playerUpgradeTumbleClimb",
        Some("Item Upgrade Player Tumble Climb"),
    ),
    (
        "playerUpgradeDeathHeadBattery",
        Some("Item Upgrade Death Head Battery"),
    ),
    (
        "playerUpgradeMapPlayerCount",
        Some("Item Upgrade Map Player Count"),
    ),
];

/// Other dictionaries the game writes (or wrote in older versions).
const KNOWN_DICTIONARIES: [&str; 13] = [
    "runStats",
    "itemsPurchased",
    "itemsPurchasedTotal",
    "itemsUpgradesPurchased",
    "itemBatteryUpgrades",
    "playerHealth",
    "playerHasCrown",
    "item",
    "itemStatBattery",
    "playerColor",
    "playerInventorySpot1",
    "playerInventorySpot2",
    "playerInventorySpot3",
];

const KNOWN_RUN_STATS: [&str; 7] = [
    "level",
    "currency",
    "lives",
    "chargingStationCharge",
    "chargingStationChargeTotal",
    "totalHaul",
    "save level",
];

const KNOWN_TOP_KEYS: [&str; 7] = [
    "teamName",
    "teamNameChanged",
    "dateAndTime",
    "timePlayed",
    "playerNames",
    "dictionaryOfDictionaries",
    "saveVersion",
];

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One entry per run (save folder), in folder-name order, so oldest first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub saves: Vec<RunSave>,
    pub profile: Profile,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RunSave {
    /// The file read: `<folder>/<folder>.es3`, or the newest backup when that is missing or
    /// unreadable.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    pub from_backup: bool,
    /// When the run was created, from the folder name (the player's local time).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}$"))
    )]
    pub created_at: Option<String>,
    /// `dateAndTime`: the day of the last save, local time.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^\d{4}-\d{2}-\d{2}$")))]
    pub save_date: Option<String>,
    /// `saveVersion`, 1 in current builds; absent in older ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub save_version: Option<i64>,
    /// The name the team gave the run (the game shows it in the save list).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 100)))]
    pub team_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_name_changed: Option<bool>,
    /// `timePlayed`: seconds spent in levels, shop and lobby (menus excluded), floored.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 315_360_000)))]
    pub time_played_seconds: i64,
    pub run: Run,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub players: Vec<Player>,
    /// Items with any purchase, ownership or price state, in save order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub items: Vec<ItemStock>,
    /// Physical items the team owns (`item`, keys `<id>/<n>`), in save order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub item_instances: Vec<ItemInstance>,
    pub totals: Totals,
    /// Backup files in the folder (`_BACKUP<n>`), all of them, read or not.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub backups: u32,
    /// The run over time: the newest backups in order, then the main file.
    #[cfg_attr(feature = "schemas", schemars(length(max = 129)))]
    pub history: Vec<HistoryEntry>,
    pub format: SaveFormat,
    pub checks: Checks,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Run {
    /// `runStats.level`: levels completed this run; the game shows this + 1 as the level.
    /// Runs have no last level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub levels_completed: i64,
    /// `currency`: money to spend, in thousands of dollars ($K, as the shop shows it).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub currency_k: i64,
    /// `totalHaul`: $K extracted over the whole run.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub total_haul_k: i64,
    /// `lives`, 3 at the start of a run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub lives: Option<i64>,
    /// `chargingStationCharge`: power crystals in the truck's charging station (max 10).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub charging_station_crystals: Option<i64>,
    /// `chargingStationChargeTotal`: charge left in the station, 0-100.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub charging_station_charge: Option<i64>,
    /// `save level`: where loading the save resumes (`RunManager.SaveLevel`): 1 the shop, 0 the
    /// next level (older builds name 0 `Lobby`), 2 the lobby (newer builds).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["level", "shop", "lobby", "unknown"])))]
    pub resume_at: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648i64, max = 2_147_483_647)))]
    pub resume_at_raw: Option<i64>,
    /// `runStats` keys this parser does not know, raw.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub other_stats: Vec<NamedValue>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Player {
    /// Position in the save: `playerNames` order (join order), then ids found only in other
    /// dictionaries.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub index: u32,
    /// The save holds a name for this player (the name itself is never output).
    pub named: bool,
    /// `playerHealth`: health when the save was written.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200_100)))]
    pub health: Option<i64>,
    /// 100 plus 20 per health upgrade.
    #[cfg_attr(feature = "schemas", schemars(range(min = 100, max = 200_100)))]
    pub max_health: i64,
    /// `playerHasCrown`: won the last arena.
    pub has_crown: bool,
    /// `playerColor`: body colour index (-1 not picked). Current builds do not save it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 255)))]
    pub color: Option<i64>,
    /// `playerInventorySpot1`..`3`: the three carry slots. Current builds do not save them;
    /// present only when the save has at least one of the dictionaries.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub inventory: Option<Vec<InventorySlot>>,
    pub upgrades: Upgrades,
    /// Sum of the upgrade levels above.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 130_000)))]
    pub upgrade_levels: i64,
    /// Non-zero values from per-player dictionaries the game does not write (mods).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub modded_upgrades: Vec<NamedValue>,
}

/// One carry slot.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct InventorySlot {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 3)))]
    pub slot: u32,
    pub empty: bool,
    /// The game stores the item's name hashed (.NET `string.GetHashCode`), not the name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648i64, max = 2_147_483_647)))]
    pub item_hash: Option<i64>,
}

/// Upgrade levels, one per `playerUpgrade*` dictionary. The game has no cap; 10000 is a
/// sanity bound far beyond any run.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Upgrades {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub health: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub stamina: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub extra_jump: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub tumble_launch: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub range: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub strength: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub throw: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub sprint_speed: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub crouch_rest: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub tumble_wings: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub tumble_climb: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub death_head_battery: i64,
    /// The shop sells this upgrade once per run.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub map_player_count: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemStock {
    /// The game's item id (`Item Gun Handgun`).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(min = 1, max = 128), regex(pattern = r"^[^\x00-\x1f]+$"))
    )]
    pub id: String,
    /// In-game name when the item is in the vanilla catalog.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["gun", "melee", "grenade", "mine", "drone", "staff", "heal", "gear", "vehicle", "upgrade"])))]
    pub category: Option<&'static str>,
    /// `itemsPurchased`: bought and not used up (in the truck or carried).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub owned: i64,
    /// `itemsPurchasedTotal`: bought over the whole run.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub purchased_total: i64,
    /// `itemsUpgradesPurchased`: purchases that raise the price of an upgrade item.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub upgrades_purchased: i64,
    /// `itemBatteryUpgrades`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub battery_upgrades: i64,
    /// Physical copies in `item`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2048)))]
    pub instances: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemInstance {
    #[cfg_attr(
        feature = "schemas",
        schemars(length(min = 1, max = 128), regex(pattern = r"^[^\x00-\x1f]+$"))
    )]
    pub id: String,
    /// The `<n>` of `<id>/<n>`: numbers grow with every copy bought.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub number: i64,
    /// The value stored in `item`: the item's position in the game's item list (-1 unknown).
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 100_000)))]
    pub type_index: i64,
    /// `itemStatBattery`, 0-100; absent means full (the game drops the entry on recharge).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub battery: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub players: u32,
    /// Sum of `itemsPurchased`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_000_000)))]
    pub items_owned: i64,
    /// Sum of `itemsPurchasedTotal`: everything bought this run.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub items_purchased: i64,
    /// Upgrade items bought this run (`itemsPurchasedTotal` of the vanilla upgrade items).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub upgrades_purchased: i64,
    /// Sum of every player's upgrade levels.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 33_280_000)))]
    pub player_upgrade_levels: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub crown_holders: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// The `_BACKUP<n>` number; absent for the main file, which is the newest.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000_000)))]
    pub backup: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^\d{4}-\d{2}-\d{2}$")))]
    pub save_date: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 315_360_000)))]
    pub time_played_seconds: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub levels_completed: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub currency_k: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub total_haul_k: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub players: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub items_purchased: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveFormat {
    /// The game always encrypts run saves; a plain one was written by something else.
    pub encrypted: bool,
    pub gzipped: bool,
    /// The text keeps Easy Save's own JSON layout (`"key" : value`). Editors that
    /// re-serialize the JSON lose it.
    pub easy_save_layout: bool,
    /// Dictionaries the game does not write, from mods.
    #[cfg_attr(
        feature = "schemas",
        schemars(
            length(max = 256),
            inner(length(min = 1, max = 128), regex(pattern = r"^[^\x00-\x1f]+$"))
        )
    )]
    pub unknown_dictionaries: Vec<String>,
    /// Top-level keys the game does not write.
    #[cfg_attr(
        feature = "schemas",
        schemars(
            length(max = 256),
            inner(length(min = 1, max = 128), regex(pattern = r"^[^\x00-\x1f]+$"))
        )
    )]
    pub unknown_keys: Vec<String>,
    /// Mod items or mod dictionaries are present.
    pub modded: bool,
    /// Files of this run that could not be decoded.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub unreadable_files: u32,
}

/// Invariants a save written by the unmodded game keeps; false means edited or modded.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    /// For each upgrade item: the players' levels plus unused copies equal the copies bought.
    pub upgrades_match_purchases: bool,
    /// `itemsPurchased` and `itemsUpgradesPurchased` never exceed `itemsPurchasedTotal`.
    pub purchases_within_totals: bool,
    /// Owned counts within each vanilla item's `maxAmount`.
    pub owned_within_item_caps: bool,
    /// No purchases of items the game marks work in progress (its shop never sells them).
    pub no_unsold_items: bool,
    /// Money left is at most the money extracted.
    pub currency_within_haul: bool,
    /// Every player's health is at most 100 + 20 per health upgrade.
    pub health_within_max: bool,
    pub at_most_one_crown: bool,
    /// From backups to the main file, level, haul, time played and purchases never go down.
    pub history_monotonic: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cosmetics: Option<Cosmetics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modded_cosmetics: Option<ModdedCosmetics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
}

/// `MetaSave.es3`: cosmetics, shared by every run on this account.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Cosmetics {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// `MetaSave.es3` was missing or unreadable and a backup was read.
    pub from_backup: bool,
    pub encrypted: bool,
    pub easy_save_layout: bool,
    /// `cosmeticUnlocks`: owned cosmetics in file order (unlock order), named.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub unlocked: Vec<CosmeticRef>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2048)))]
    pub unlocked_count: u32,
    /// Owned share of the 557 cosmetics of the current game, 0-100.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub collection_percent: f64,
    pub unlocked_by_rarity: RarityCounts,
    pub unlocked_by_category: CategoryCounts,
    /// `cosmeticHistory`: ids already seen in the cosmetics menu (no "new" badge); a subset of
    /// `unlocked`, where the names are.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 2048), inner(range(min = 0, max = 100_000)))
    )]
    pub history: Vec<i64>,
    /// `cosmeticEquipped`: what the player wears now.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub equipped: Vec<CosmeticRef>,
    /// `cosmeticTokens`: unspent cosmetic machine tokens, by rarity.
    pub tokens: RarityCounts,
    /// `colorsEquipped`: palette colour per cosmetic type, in `SemiFunc.CosmeticType` order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub colors_equipped: Vec<TypeColor>,
    /// Saved outfits (non-empty `cosmeticPresets` / `colorPresets` slots).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub presets: Vec<Preset>,
    /// Preset slots in the file, saved or empty.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub preset_slots: u32,
    pub checks: CosmeticChecks,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RarityCounts {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub common: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub uncommon: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub rare: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub ultra_rare: u32,
    /// Ids or values outside the known table.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub unknown: u32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CategoryCounts {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2048)))]
    pub arms: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2048)))]
    pub body: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2048)))]
    pub head: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2048)))]
    pub legs: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2048)))]
    pub unknown: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 63)))]
    pub slot: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub cosmetics: Vec<CosmeticRef>,
    /// Colours by `SemiFunc.CosmeticType` index, like `colorsEquipped`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64), inner(range(min = -1, max = 255))))]
    pub colors: Vec<i64>,
}

/// A cosmetic id with its entry in the 557-cosmetic table (absent for ids the table lacks, such
/// as cosmetics from a newer build).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CosmeticRef {
    /// Position in `MetaManager.cosmeticAssets`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub id: i64,
    /// In-game name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// Where it is worn (`Hat`, `Armwear Left`, `Face Upper`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub slot: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["arms", "body", "head", "legs"])))]
    pub area: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["common", "uncommon", "rare", "ultraRare"])))]
    pub rarity: Option<&'static str>,
    /// The colour menu can tint it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colorable: Option<bool>,
}

/// One `colorsEquipped` entry.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TypeColor {
    /// `SemiFunc.CosmeticType` name; absent past the 33 known types.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 32)))]
    pub cosmetic_type: Option<&'static str>,
    /// Palette colour index (-1 none).
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 255)))]
    pub color: i64,
}

/// Invariants the game keeps in `MetaSave.es3`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CosmeticChecks {
    pub equipped_owned: bool,
    pub history_owned: bool,
    pub presets_owned: bool,
    pub no_duplicates: bool,
    /// Every id is in the 557-entry table.
    pub known_ids: bool,
}

/// `MetaSaveModded.es3`, written by the REPOLib mod: mod cosmetics by asset id (`<mod>:<name>`;
/// equipped also lists vanilla ones as `vanilla:<id>`).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ModdedCosmetics {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub unlocked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub history: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub equipped: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(
            length(max = 2048),
            inner(length(min = 1, max = 128), regex(pattern = r"^[^\x00-\x1f]+$"))
        )
    )]
    pub unlocked_assets: Vec<String>,
    #[cfg_attr(
        feature = "schemas",
        schemars(
            length(max = 2048),
            inner(length(min = 1, max = 128), regex(pattern = r"^[^\x00-\x1f]+$"))
        )
    )]
    pub history_assets: Vec<String>,
    #[cfg_attr(
        feature = "schemas",
        schemars(
            length(max = 2048),
            inner(length(min = 1, max = 128), regex(pattern = r"^[^\x00-\x1f]+$"))
        )
    )]
    pub equipped_assets: Vec<String>,
}

/// `SettingsData.es3`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// `RunsPlayed`: runs started on this machine.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub runs_played: Option<i64>,
    /// `TutorialPlayed`: 1 once the tutorial was finished.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub tutorial_played: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub splash_screen_count: Option<i64>,
    /// `PlayerBodyColor`: the player's colour index.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 255)))]
    pub body_color: Option<i64>,
    /// How often each tutorial tip and cosmetics pop-up was shown (`Tutorial*`, `Popup*`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub tips: Vec<NamedValue>,
    /// Every other setting, raw (audio, graphics, controls, accessibility).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub options: Vec<NamedValue>,
}

/// A raw key and its integer value.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NamedValue {
    #[cfg_attr(
        feature = "schemas",
        schemars(length(min = 1, max = 128), regex(pattern = r"^[^\x00-\x1f]+$"))
    )]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648i64, max = 2_147_483_647)))]
    pub value: i64,
}

// Raw shapes of the files. Unknown keys are ignored here and listed separately.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunFile {
    team_name: Option<Typed<Value>>,
    team_name_changed: Option<Typed<Value>>,
    date_and_time: Option<Typed<Value>>,
    time_played: Option<Typed<Value>>,
    player_names: Option<Typed<OrderedMap<Value>>>,
    dictionary_of_dictionaries: Option<Typed<OrderedMap<OrderedMap<Value>>>>,
    save_version: Option<Typed<Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MetaFile {
    colors_equipped: Option<Typed<Vec<Value>>>,
    color_presets: Option<Typed<Vec<Value>>>,
    cosmetic_presets: Option<Typed<Vec<Value>>>,
    cosmetic_equipped: Option<Typed<Vec<Value>>>,
    cosmetic_history: Option<Typed<Vec<Value>>>,
    cosmetic_unlocks: Option<Typed<Vec<Value>>>,
    cosmetic_tokens: Option<Typed<Vec<Value>>>,
}

#[derive(Deserialize)]
struct SettingsFile {
    #[serde(rename = "Settings")]
    settings: Option<Typed<SettingsValue>>,
    #[serde(rename = "PlayerBodyColor")]
    body_color: Option<Typed<Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingsValue {
    settings_value: Option<OrderedMap<Value>>,
}

/// A file of a save folder and its `_BACKUP<n>` number (`None` for the main file).
type Member<'a> = (Option<u32>, &'a SaveFile);

/// One decoded file.
struct Loaded<T> {
    file: SaveFile,
    data: T,
    encrypted: bool,
    gzipped: bool,
    layout: bool,
    top_keys: Vec<String>,
}

fn parse(files: &[SaveFile]) -> Option<Value> {
    let mut runs: BTreeMap<(String, String), Vec<Member>> = BTreeMap::new();
    let mut meta: Vec<&SaveFile> = Vec::new();
    let mut meta_modded: Vec<&SaveFile> = Vec::new();
    let mut settings: Vec<&SaveFile> = Vec::new();
    for file in files {
        let name = file.file_name();
        let Some(stem) = strip_suffix_ignore_case(name, ".es3") else {
            continue;
        };
        let (base, backup) = split_backup(stem);
        match base {
            "MetaSave" => meta.push(file),
            "MetaSaveModded" => meta_modded.push(file),
            "SettingsData" => settings.push(file),
            "CurrentKeyBindings" | "DefaultKeyBindings" | "CurrentLocale" => {}
            _ if is_run_file(file) => runs
                .entry((file.parent_dir().to_owned(), base.to_owned()))
                .or_default()
                .push((backup, file)),
            _ => {}
        }
    }

    let saves: Vec<RunSave> = runs
        .into_iter()
        .take(MAX_SAVES)
        .filter_map(|((folder, _), group)| read_run(&folder, group))
        .collect();
    let profile = Profile {
        cosmetics: read_cosmetics(&meta),
        modded_cosmetics: read_modded_cosmetics(&meta_modded),
        settings: read_settings(&settings),
    };
    if saves.is_empty()
        && profile.cosmetics.is_none()
        && profile.modded_cosmetics.is_none()
        && profile.settings.is_none()
    {
        return None;
    }
    serde_json::to_value(Document { saves, profile }).ok()
}

fn strip_suffix_ignore_case<'a>(name: &'a str, suffix: &str) -> Option<&'a str> {
    let split = name.len().checked_sub(suffix.len())?;
    let (stem, tail) = (name.get(..split)?, name.get(split..)?);
    tail.eq_ignore_ascii_case(suffix).then_some(stem)
}

/// `<base>_BACKUP<n>` to (`base`, n); `MetaSave_BACKUP` without a number counts as 0.
fn split_backup(stem: &str) -> (&str, Option<u32>) {
    if let Some((base, digits)) = stem.rsplit_once("_BACKUP") {
        if digits.is_empty() {
            return (base, Some(0));
        }
        if digits.bytes().all(|byte| byte.is_ascii_digit())
            && let Ok(number) = digits.parse::<u32>()
        {
            return (base, Some(number));
        }
    }
    (stem, None)
}

/// Run saves live under `saves/`; their folder is `REPO_SAVE_<date>`.
fn is_run_file(file: &SaveFile) -> bool {
    let raw = file.raw_path.trim_end_matches(['/', '\\']);
    raw.rsplit(['/', '\\'])
        .next()
        .is_some_and(|last| last.eq_ignore_ascii_case("saves"))
        || file.relative_path.contains(SAVE_PREFIX)
}

fn load<T: for<'de> Deserialize<'de>>(file: &SaveFile) -> Option<Loaded<T>> {
    if file.size > MAX_FILE_BYTES {
        return None;
    }
    let bytes = file.read_prefix(MAX_FILE_BYTES + 1).ok()?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    let decoded = easy_save_3::decode(&bytes, Some(PASSWORD), MAX_TEXT_BYTES)?;
    let text = decoded
        .text
        .strip_prefix(b"\xEF\xBB\xBF")
        .unwrap_or(&decoded.text);
    let data: T = serde_json::from_slice(text).ok()?;
    let top_keys = serde_json::from_slice::<OrderedMap<serde::de::IgnoredAny>>(text)
        .map(|map| map.0.into_iter().map(|(key, _)| key).collect())
        .unwrap_or_default();
    Some(Loaded {
        file: file.clone(),
        data,
        encrypted: decoded.encrypted,
        gzipped: decoded.gzipped,
        layout: contains(text, b"\" : "),
        top_keys,
    })
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// Reads the newest files of one save folder: backups by number, then the main file.
fn read_run(folder: &str, mut group: Vec<Member>) -> Option<RunSave> {
    group.sort_by_key(|(backup, _)| backup.map_or(u64::MAX, u64::from));
    let backups = group.iter().filter(|(backup, _)| backup.is_some()).count();
    let skip = group.len().saturating_sub(MAX_HISTORY + 1);
    let mut unreadable = 0u32;
    let mut loaded: Vec<(Option<u32>, Loaded<RunFile>)> = Vec::new();
    for (backup, file) in group.into_iter().skip(skip) {
        match load::<RunFile>(file) {
            Some(data) if data.data.dictionary_of_dictionaries.is_some() => {
                loaded.push((backup, data));
            }
            _ => unreadable += 1,
        }
    }
    let history: Vec<HistoryEntry> = loaded
        .iter()
        .map(|(backup, data)| history_entry(*backup, data))
        .collect();
    let (backup, current) = loaded.pop()?;
    Some(build_run(
        folder,
        backup.is_some(),
        &current,
        u32::try_from(backups).unwrap_or(u32::MAX),
        history,
        unreadable,
    ))
}

fn history_entry(backup: Option<u32>, data: &Loaded<RunFile>) -> HistoryEntry {
    let view = RunView::new(&data.data);
    HistoryEntry {
        file: data.file.relative_path.clone(),
        backup,
        file_modified_at_ms: data.file.modified_at_ms,
        save_date: save_date(&data.data),
        time_played_seconds: time_played(&data.data),
        levels_completed: view.stat("level").unwrap_or(0),
        currency_k: view.stat("currency").unwrap_or(0),
        total_haul_k: view.stat("totalHaul").unwrap_or(0),
        players: u32::try_from(view.player_ids().len()).unwrap_or(u32::MAX),
        items_purchased: view.sum("itemsPurchasedTotal"),
    }
}

/// Lookups over one run file's dictionaries. Values are hashed once so lookups stay linear in
/// the file size even for hostile files with huge dictionaries.
struct RunView<'a> {
    file: &'a RunFile,
    dictionaries: Option<&'a OrderedMap<OrderedMap<Value>>>,
    index: HashMap<&'a str, HashMap<&'a str, i64>>,
}

impl<'a> RunView<'a> {
    fn new(file: &'a RunFile) -> Self {
        let dictionaries = file
            .dictionary_of_dictionaries
            .as_ref()
            .map(|typed| &typed.value);
        let mut index: HashMap<&str, HashMap<&str, i64>> = HashMap::new();
        for (name, map) in dictionaries.into_iter().flat_map(|map| map.0.iter()) {
            // The first copy of a duplicated key wins, as in `OrderedMap::get`.
            if index.contains_key(name.as_str()) {
                continue;
            }
            let slot = index.entry(name.as_str()).or_default();
            for (key, value) in &map.0 {
                if let Some(value) = value.as_i64() {
                    slot.entry(key.as_str()).or_insert(value);
                }
            }
        }
        Self {
            file,
            dictionaries,
            index,
        }
    }

    fn dictionary(&self, name: &str) -> Option<&'a OrderedMap<Value>> {
        self.dictionaries?.get(name)
    }

    fn entries(&self, name: &str) -> impl Iterator<Item = (&'a str, i64)> + use<'a> {
        self.dictionary(name)
            .into_iter()
            .flat_map(|map| map.0.iter())
            .filter_map(|(key, value)| Some((key.as_str(), value.as_i64()?)))
    }

    fn value(&self, dictionary: &str, key: &str) -> Option<i64> {
        self.index.get(dictionary)?.get(key).copied()
    }

    fn stat(&self, key: &str) -> Option<i64> {
        self.value("runStats", key)
    }

    fn sum(&self, dictionary: &str) -> i64 {
        self.entries(dictionary)
            .fold(0i64, |total, (_, value)| total.saturating_add(value))
    }

    /// SteamIDs in file order: names first (join order), then ids only other per-player
    /// dictionaries hold.
    fn player_ids(&self) -> Vec<&'a str> {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut ids: Vec<&str> = Vec::new();
        let named = self
            .file
            .player_names
            .as_ref()
            .into_iter()
            .flat_map(|typed| typed.value.0.iter().map(|(key, _)| key.as_str()));
        let others = self
            .dictionaries
            .into_iter()
            .flat_map(|map| map.0.iter())
            .filter(|(name, _)| is_player_dictionary(name))
            .flat_map(|(_, map)| map.0.iter().map(|(key, _)| key.as_str()));
        for id in named.chain(others) {
            if ids.len() >= MAX_PLAYERS {
                break;
            }
            if seen.insert(id) {
                ids.push(id);
            }
        }
        ids
    }
}

fn is_player_dictionary(name: &str) -> bool {
    name.starts_with("player") || name.starts_with("appliedPlayer")
}

fn save_date(file: &RunFile) -> Option<String> {
    let text = file.date_and_time.as_ref()?.value.as_str()?;
    is_date(text).then(|| text.to_owned())
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

fn time_played(file: &RunFile) -> i64 {
    file.time_played
        .as_ref()
        .and_then(|typed| typed.value.as_f64())
        .filter(|seconds| seconds.is_finite())
        .map_or(0, |seconds| seconds.floor() as i64)
}

/// `REPO_SAVE_yyyy_MM_dd_HH_mm_ss` to `yyyy-MM-ddTHH:mm:ss`.
fn created_at(folder: &str) -> Option<String> {
    let name = folder.rsplit('/').next()?;
    let digits = name.strip_prefix(SAVE_PREFIX)?;
    let parts: Vec<&str> = digits.split('_').collect();
    let [year, month, day, hour, minute, second] = parts.as_slice() else {
        return None;
    };
    let widths = [
        (year, 4),
        (month, 2),
        (day, 2),
        (hour, 2),
        (minute, 2),
        (second, 2),
    ];
    if !widths
        .iter()
        .all(|(part, width)| part.len() == *width && part.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    Some(format!("{year}-{month}-{day}T{hour}:{minute}:{second}"))
}

fn build_run(
    folder: &str,
    from_backup: bool,
    current: &Loaded<RunFile>,
    backups: u32,
    history: Vec<HistoryEntry>,
    unreadable_files: u32,
) -> RunSave {
    let file = &current.data;
    let view = RunView::new(file);

    let other_stats: Vec<NamedValue> = view
        .entries("runStats")
        .filter(|(key, _)| !KNOWN_RUN_STATS.contains(key))
        .filter_map(|(key, value)| named_value(key, value))
        .take(MAX_NAMED)
        .collect();
    let resume_raw = view.stat("save level");
    let run = Run {
        levels_completed: view.stat("level").unwrap_or(0),
        currency_k: view.stat("currency").unwrap_or(0),
        total_haul_k: view.stat("totalHaul").unwrap_or(0),
        lives: view.stat("lives"),
        charging_station_crystals: view.stat("chargingStationCharge"),
        charging_station_charge: view.stat("chargingStationChargeTotal"),
        resume_at: resume_raw.map(|value| match value {
            0 => "level",
            1 => "shop",
            2 => "lobby",
            _ => "unknown",
        }),
        resume_at_raw: resume_raw,
        other_stats,
    };

    let ids = view.player_ids();
    let named: HashSet<&str> = file
        .player_names
        .as_ref()
        .map(|typed| typed.value.0.iter().map(|(key, _)| key.as_str()).collect())
        .unwrap_or_default();
    let health: HashMap<&str, i64> = view.entries("playerHealth").collect();
    let crowns: HashMap<&str, i64> = view.entries("playerHasCrown").collect();
    let colors: HashMap<&str, i64> = view.entries("playerColor").collect();
    let spots: Vec<Option<HashMap<&str, i64>>> = INVENTORY_SPOTS
        .iter()
        .map(|name| view.dictionary(name).map(|_| view.entries(name).collect()))
        .collect();
    let has_inventory = spots.iter().any(Option::is_some);
    let upgrade_maps: Vec<HashMap<&str, i64>> = UPGRADES
        .iter()
        .map(|(name, _)| view.entries(name).collect())
        .collect();
    let modded_dictionaries: Vec<(&str, &HashMap<&str, i64>)> = view
        .dictionaries
        .into_iter()
        .flat_map(|map| map.0.iter())
        .map(|(name, _)| name.as_str())
        .filter(|name| {
            is_player_dictionary(name)
                && !UPGRADES.iter().any(|(known, _)| known == name)
                && !KNOWN_DICTIONARIES.contains(name)
        })
        .filter_map(|name| Some((name, view.index.get(name)?)))
        .take(MAX_NAMED)
        .collect();

    let players: Vec<Player> = ids
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let level = |slot: usize| {
                upgrade_maps
                    .get(slot)
                    .and_then(|map| map.get(id))
                    .copied()
                    .unwrap_or(0)
            };
            let upgrades = Upgrades {
                health: level(0),
                stamina: level(1),
                extra_jump: level(2),
                tumble_launch: level(3),
                range: level(4),
                strength: level(5),
                throw: level(6),
                sprint_speed: level(7),
                crouch_rest: level(8),
                tumble_wings: level(9),
                tumble_climb: level(10),
                death_head_battery: level(11),
                map_player_count: level(12),
            };
            let upgrade_levels =
                (0..UPGRADES.len()).fold(0i64, |sum, slot| sum.saturating_add(level(slot)));
            let modded_upgrades = modded_dictionaries
                .iter()
                .filter_map(|(name, map)| {
                    let value = map.get(id).copied().filter(|value| *value != 0)?;
                    named_value(name, value)
                })
                .take(64)
                .collect();
            Player {
                index: u32::try_from(index).unwrap_or(u32::MAX),
                named: named.contains(id),
                health: health.get(id).copied(),
                max_health: upgrades.health.saturating_mul(20).saturating_add(100),
                has_crown: crowns.get(id).is_some_and(|value| *value != 0),
                color: colors.get(id).copied(),
                inventory: has_inventory.then(|| inventory(&spots, id)),
                upgrades,
                upgrade_levels,
                modded_upgrades,
            }
        })
        .collect();

    let (items, item_instances) = read_items(&view);
    let unknown_dictionaries: Vec<String> = view
        .dictionaries
        .into_iter()
        .flat_map(|map| map.0.iter())
        .map(|(name, _)| name.as_str())
        .filter(|name| {
            !KNOWN_DICTIONARIES.contains(name) && !UPGRADES.iter().any(|(known, _)| known == name)
        })
        .filter_map(clean_id)
        .take(MAX_NAMED)
        .collect();
    let unknown_keys: Vec<String> = current
        .top_keys
        .iter()
        .map(String::as_str)
        .filter(|key| !KNOWN_TOP_KEYS.contains(key))
        .filter_map(clean_id)
        .take(MAX_NAMED)
        .collect();
    let modded = !unknown_dictionaries.is_empty() || items.iter().any(|item| item.name.is_none());

    let checks = run_checks(&view, &run, &players, &history);
    let totals = Totals {
        players: u32::try_from(players.len()).unwrap_or(u32::MAX),
        items_owned: view.sum("itemsPurchased"),
        items_purchased: view.sum("itemsPurchasedTotal"),
        upgrades_purchased: UPGRADES
            .iter()
            .filter_map(|(_, item)| view.value("itemsPurchasedTotal", (*item)?))
            .fold(0i64, i64::saturating_add),
        player_upgrade_levels: players.iter().fold(0i64, |sum, player| {
            sum.saturating_add(player.upgrade_levels)
        }),
        crown_holders: u32::try_from(players.iter().filter(|player| player.has_crown).count())
            .unwrap_or(u32::MAX),
    };

    RunSave {
        file: current.file.relative_path.clone(),
        file_modified_at_ms: current.file.modified_at_ms,
        from_backup,
        created_at: created_at(folder),
        save_date: save_date(file),
        save_version: file
            .save_version
            .as_ref()
            .and_then(|typed| typed.value.as_i64()),
        team_name: file
            .team_name
            .as_ref()
            .and_then(|typed| typed.value.as_str())
            .map(|name| name.chars().take(100).collect()),
        team_name_changed: file
            .team_name_changed
            .as_ref()
            .and_then(|typed| typed.value.as_bool()),
        time_played_seconds: time_played(file),
        run,
        players,
        items,
        item_instances,
        totals,
        backups,
        history,
        format: SaveFormat {
            encrypted: current.encrypted,
            gzipped: current.gzipped,
            easy_save_layout: current.layout,
            unknown_dictionaries,
            unknown_keys,
            modded,
            unreadable_files,
        },
        checks,
    }
}

/// A missing entry means an empty slot (the game writes -1 for empty).
fn inventory(spots: &[Option<HashMap<&str, i64>>], id: &str) -> Vec<InventorySlot> {
    spots
        .iter()
        .zip(1u32..)
        .map(|(spot, slot)| {
            let hash = spot
                .as_ref()
                .and_then(|map| map.get(id).copied())
                .filter(|value| *value != -1);
            InventorySlot {
                slot,
                empty: hash.is_none(),
                item_hash: hash,
            }
        })
        .collect()
}

fn named_value(id: &str, value: i64) -> Option<NamedValue> {
    Some(NamedValue {
        id: clean_id(id)?,
        value,
    })
}

/// Keys go into the document only when short and free of control characters.
fn clean_id(id: &str) -> Option<String> {
    let ok = !id.is_empty()
        && id.chars().count() <= MAX_ID_CHARS
        && !id.chars().any(|c| u32::from(c) < 0x20);
    ok.then(|| id.to_owned())
}

fn read_items(view: &RunView) -> (Vec<ItemStock>, Vec<ItemInstance>) {
    let battery: HashMap<&str, i64> = view.entries("itemStatBattery").collect();
    let mut instances: Vec<ItemInstance> = Vec::new();
    let mut copies: HashMap<&str, u32> = HashMap::new();
    for (key, type_index) in view.entries("item") {
        let Some((base, number)) = key.rsplit_once('/') else {
            continue;
        };
        let Ok(number) = number.parse::<i64>() else {
            continue;
        };
        let Some(id) = clean_id(base) else {
            continue;
        };
        *copies.entry(base).or_default() += 1;
        if instances.len() < MAX_LIST {
            instances.push(ItemInstance {
                id,
                number,
                type_index,
                battery: battery.get(key).copied(),
            });
        }
    }

    // Item ids in save order across the item dictionaries.
    let mut order: Vec<&str> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let sources = [
        "itemsPurchasedTotal",
        "itemsPurchased",
        "itemsUpgradesPurchased",
        "itemBatteryUpgrades",
    ];
    for source in sources {
        for (key, _) in view.entries(source) {
            if seen.insert(key) {
                order.push(key);
            }
        }
    }
    for instance in &instances {
        if seen.insert(instance.id.as_str()) {
            order.push(instance.id.as_str());
        }
    }
    let value = |dictionary: &str, id: &str| view.value(dictionary, id).unwrap_or(0);
    let items: Vec<ItemStock> = order
        .into_iter()
        .filter_map(|id| {
            let owned = value("itemsPurchased", id);
            let purchased_total = value("itemsPurchasedTotal", id);
            let upgrades_purchased = value("itemsUpgradesPurchased", id);
            let battery_upgrades = value("itemBatteryUpgrades", id);
            let count = copies.get(id).copied().unwrap_or(0);
            let empty = owned == 0
                && purchased_total == 0
                && upgrades_purchased == 0
                && battery_upgrades == 0
                && count == 0;
            if empty {
                return None;
            }
            let info = item_info(id);
            Some(ItemStock {
                id: clean_id(id)?,
                name: info.map(|info| info.name),
                category: info.map(|info| info.category),
                owned,
                purchased_total,
                upgrades_purchased,
                battery_upgrades,
                instances: count,
            })
        })
        .take(MAX_LIST)
        .collect();
    (items, instances)
}

fn item_info(id: &str) -> Option<&'static tables::ItemInfo> {
    tables::ITEMS.iter().find(|item| item.id == id)
}

fn run_checks(view: &RunView, run: &Run, players: &[Player], history: &[HistoryEntry]) -> Checks {
    let upgrade_sums: Vec<i64> = UPGRADES
        .iter()
        .map(|(name, _)| {
            view.entries(name)
                .fold(0i64, |sum, (_, value)| sum.saturating_add(value))
        })
        .collect();
    let upgrades_match_purchases = UPGRADES.iter().zip(&upgrade_sums).all(|((_, item), sum)| {
        let Some(item) = item else {
            return true;
        };
        let owned = view.value("itemsPurchased", item).unwrap_or(0);
        let total = view.value("itemsPurchasedTotal", item).unwrap_or(0);
        sum.saturating_add(owned) == total
    });
    let purchases_within_totals =
        ["itemsPurchased", "itemsUpgradesPurchased"]
            .iter()
            .all(|dictionary| {
                view.entries(dictionary)
                    .all(|(id, value)| value <= view.value("itemsPurchasedTotal", id).unwrap_or(0))
            });
    let owned_within_item_caps = view
        .entries("itemsPurchased")
        .all(|(id, owned)| item_info(id).is_none_or(|info| owned <= i64::from(info.max_amount)));
    let no_unsold_items = ["itemsPurchased", "itemsPurchasedTotal"]
        .iter()
        .all(|dictionary| {
            view.entries(dictionary)
                .all(|(id, value)| value == 0 || item_info(id).is_none_or(|info| !info.wip))
        });
    let health_within_max = players.iter().all(|player| {
        player
            .health
            .is_none_or(|health| health <= player.max_health)
    });
    let history_monotonic = history.windows(2).all(|pair| {
        let [before, after] = pair else {
            return true;
        };
        after.levels_completed >= before.levels_completed
            && after.total_haul_k >= before.total_haul_k
            && after.time_played_seconds >= before.time_played_seconds
            && after.items_purchased >= before.items_purchased
    });
    Checks {
        upgrades_match_purchases,
        purchases_within_totals,
        owned_within_item_caps,
        no_unsold_items,
        currency_within_haul: run.currency_k <= run.total_haul_k,
        health_within_max,
        at_most_one_crown: players.iter().filter(|player| player.has_crown).count() <= 1,
        history_monotonic,
    }
}

/// Picks the main file when it reads, else the newest readable backup.
fn pick<T: for<'de> Deserialize<'de>>(files: &[&SaveFile]) -> Option<(Loaded<T>, bool)> {
    let mut ranked: Vec<(Option<u32>, &SaveFile)> = files
        .iter()
        .map(|file| {
            let stem = strip_suffix_ignore_case(file.file_name(), ".es3").unwrap_or_default();
            (split_backup(stem).1, *file)
        })
        .collect();
    // Main file first, then backups newest first (by file time, then number).
    ranked.sort_by_key(|(backup, file)| {
        (
            backup.is_some(),
            std::cmp::Reverse(file.modified_at_ms),
            std::cmp::Reverse(*backup),
        )
    });
    ranked
        .into_iter()
        .take(MAX_HISTORY)
        .find_map(|(backup, file)| Some((load::<T>(file)?, backup.is_some())))
}

fn int_list(list: Option<&Typed<Vec<Value>>>) -> Vec<i64> {
    list.map(|typed| {
        typed
            .value
            .iter()
            .filter_map(Value::as_i64)
            .take(MAX_LIST)
            .collect()
    })
    .unwrap_or_default()
}

fn read_cosmetics(files: &[&SaveFile]) -> Option<Cosmetics> {
    let (loaded, from_backup) = pick::<MetaFile>(files)?;
    let meta = &loaded.data;
    meta.cosmetic_unlocks.as_ref()?;
    let unlocked = int_list(meta.cosmetic_unlocks.as_ref());
    let history = int_list(meta.cosmetic_history.as_ref());
    let equipped = int_list(meta.cosmetic_equipped.as_ref());
    let colors_equipped: Vec<TypeColor> = int_list(meta.colors_equipped.as_ref())
        .into_iter()
        .take(64)
        .enumerate()
        .map(|(index, color)| TypeColor {
            cosmetic_type: tables::COSMETIC_TYPES.get(index).copied(),
            color,
        })
        .collect();

    let owned: HashSet<i64> = unlocked.iter().copied().collect();
    let mut by_rarity = RarityCounts::default();
    let mut by_category = CategoryCounts::default();
    let mut known_owned = 0u32;
    for id in &owned {
        let Some(info) = cosmetic_info(*id) else {
            by_rarity.unknown += 1;
            by_category.unknown += 1;
            continue;
        };
        known_owned += 1;
        count_rarity(&mut by_rarity, i64::from(info.rarity));
        match info.area {
            tables::Area::Arms => by_category.arms += 1,
            tables::Area::Body => by_category.body += 1,
            tables::Area::Head => by_category.head += 1,
            tables::Area::Legs => by_category.legs += 1,
        }
    }
    let mut tokens = RarityCounts::default();
    for rarity in int_list(meta.cosmetic_tokens.as_ref()) {
        count_rarity(&mut tokens, rarity);
    }

    let cosmetic_presets = meta
        .cosmetic_presets
        .as_ref()
        .map(|typed| typed.value.as_slice())
        .unwrap_or_default();
    let color_presets = meta
        .color_presets
        .as_ref()
        .map(|typed| typed.value.as_slice())
        .unwrap_or_default();
    let slots = cosmetic_presets.len().max(color_presets.len()).min(64);
    let as_ints = |value: Option<&Value>, cap: usize| -> Vec<i64> {
        value
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Value::as_i64).take(cap).collect())
            .unwrap_or_default()
    };
    let presets: Vec<Preset> = (0..slots)
        .filter_map(|slot| {
            let cosmetics = as_ints(cosmetic_presets.get(slot), 256);
            let colors = as_ints(color_presets.get(slot), 64);
            if cosmetics.is_empty() && colors.is_empty() {
                return None;
            }
            Some(Preset {
                slot: u32::try_from(slot).unwrap_or(u32::MAX),
                cosmetics: cosmetics.into_iter().map(cosmetic_ref).collect(),
                colors,
            })
        })
        .collect();

    let checks = CosmeticChecks {
        equipped_owned: equipped.iter().all(|id| owned.contains(id)),
        history_owned: history.iter().all(|id| owned.contains(id)),
        presets_owned: presets.iter().all(|preset| {
            preset
                .cosmetics
                .iter()
                .all(|cosmetic| owned.contains(&cosmetic.id))
        }),
        no_duplicates: owned.len() == unlocked.len()
            && history.iter().collect::<HashSet<_>>().len() == history.len(),
        known_ids: unlocked
            .iter()
            .chain(&history)
            .chain(&equipped)
            .all(|id| cosmetic_info(*id).is_some()),
    };
    let collection_percent = f64::from(known_owned) * 100.0 / tables::COSMETIC_COUNT as f64;
    Some(Cosmetics {
        file: loaded.file.relative_path.clone(),
        file_modified_at_ms: loaded.file.modified_at_ms,
        from_backup,
        encrypted: loaded.encrypted,
        easy_save_layout: loaded.layout,
        unlocked_count: u32::try_from(unlocked.len()).unwrap_or(u32::MAX),
        unlocked: unlocked.into_iter().map(cosmetic_ref).collect(),
        collection_percent: (collection_percent * 100.0).round() / 100.0,
        unlocked_by_rarity: by_rarity,
        unlocked_by_category: by_category,
        history,
        equipped: equipped.into_iter().map(cosmetic_ref).collect(),
        tokens,
        colors_equipped,
        presets,
        preset_slots: u32::try_from(slots).unwrap_or(u32::MAX),
        checks,
    })
}

fn cosmetic_info(id: i64) -> Option<&'static tables::CosmeticInfo> {
    tables::COSMETICS.get(usize::try_from(id).ok()?)
}

fn cosmetic_ref(id: i64) -> CosmeticRef {
    let info = cosmetic_info(id);
    CosmeticRef {
        id,
        name: info.map(|info| info.name),
        slot: info.map(|info| info.slot),
        area: info.map(|info| match info.area {
            tables::Area::Arms => "arms",
            tables::Area::Body => "body",
            tables::Area::Head => "head",
            tables::Area::Legs => "legs",
        }),
        rarity: info.and_then(|info| match info.rarity {
            0 => Some("common"),
            1 => Some("uncommon"),
            2 => Some("rare"),
            3 => Some("ultraRare"),
            _ => None,
        }),
        colorable: info.map(|info| info.colorable),
    }
}

fn count_rarity(counts: &mut RarityCounts, rarity: i64) {
    match rarity {
        0 => counts.common += 1,
        1 => counts.uncommon += 1,
        2 => counts.rare += 1,
        3 => counts.ultra_rare += 1,
        _ => counts.unknown += 1,
    }
}

fn read_modded_cosmetics(files: &[&SaveFile]) -> Option<ModdedCosmetics> {
    let (loaded, _) = pick::<MetaFile>(files)?;
    let count = |list: Option<&Typed<Vec<Value>>>| {
        list.map_or(0, |typed| {
            u32::try_from(typed.value.len()).unwrap_or(u32::MAX)
        })
    };
    let meta = &loaded.data;
    Some(ModdedCosmetics {
        file: loaded.file.relative_path.clone(),
        unlocked: count(meta.cosmetic_unlocks.as_ref()),
        history: count(meta.cosmetic_history.as_ref()),
        equipped: count(meta.cosmetic_equipped.as_ref()),
        unlocked_assets: string_list(meta.cosmetic_unlocks.as_ref()),
        history_assets: string_list(meta.cosmetic_history.as_ref()),
        equipped_assets: string_list(meta.cosmetic_equipped.as_ref()),
    })
}

fn string_list(list: Option<&Typed<Vec<Value>>>) -> Vec<String> {
    list.map(|typed| {
        typed
            .value
            .iter()
            .filter_map(Value::as_str)
            .filter_map(clean_id)
            .take(MAX_LIST)
            .collect()
    })
    .unwrap_or_default()
}

fn read_settings(files: &[&SaveFile]) -> Option<Settings> {
    let (loaded, _) = pick::<SettingsFile>(files)?;
    let values = loaded
        .data
        .settings
        .as_ref()?
        .value
        .settings_value
        .as_ref()?;
    let get = |key: &str| values.get(key).and_then(Value::as_i64);
    let mut tips = Vec::new();
    let mut options = Vec::new();
    for (key, value) in &values.0 {
        let Some(value) = value.as_i64() else {
            continue;
        };
        if matches!(
            key.as_str(),
            "RunsPlayed" | "TutorialPlayed" | "SplashScreenCount"
        ) {
            continue;
        }
        let target = if key.starts_with("Tutorial") || key.starts_with("Popup") {
            &mut tips
        } else {
            &mut options
        };
        if target.len() < MAX_NAMED
            && let Some(entry) = named_value(key, value)
        {
            target.push(entry);
        }
    }
    Some(Settings {
        file: loaded.file.relative_path.clone(),
        file_modified_at_ms: loaded.file.modified_at_ms,
        runs_played: get("RunsPlayed"),
        tutorial_played: get("TutorialPlayed"),
        splash_screen_count: get("SplashScreenCount"),
        body_color: loaded
            .data
            .body_color
            .as_ref()
            .and_then(|typed| match &typed.value {
                Value::String(text) => text.trim().parse::<i64>().ok(),
                other => other.as_i64(),
            }),
        tips,
        options,
    })
}
