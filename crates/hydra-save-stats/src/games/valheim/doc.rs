//! The Valheim document. Bounds are game limits where the game has one, the
//! limits of the save format otherwise (u8 grid slots, u16 stacks in the
//! compact inventory), and generous sanity bounds only where neither exists;
//! each is named next to the field.

use std::collections::BTreeMap;

use serde::Serialize;

pub use super::stats::PlayerStats;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One entry per character (a `.fch` and its `.old` and backup copies),
    /// in snapshot order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub characters: Vec<Character>,
    /// One entry per world: a classic `.fwl`/`.db` pair or a 1.0 world folder.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub worlds: Vec<World>,
    /// Steam achievements and stats as a Steam emulator stored them (cracked
    /// copies only; Steam itself keeps these online).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steam_emulator: Option<SteamEmulator>,
}

/// Where the snapshot found the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Location {
    /// `characters_local`/`worlds_local`: saves kept on this PC only.
    Local,
    /// `characters`/`worlds` next to them: the folders game versions before
    /// local and cloud saves were split used.
    Legacy,
    /// Steam's own `userdata/<user>/892970/remote` copy (Steam Cloud).
    SteamCloud,
    /// Folders a Steam emulator redirects saves to (cracked copies).
    Emulator,
}

/// Which copy of the save was decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// The live save.
    Main,
    /// `.old`: the previous save, kept when the game writes a new one.
    Previous,
    /// A game backup (`_backup_...`), decoded because no live save was found.
    Backup,
}

/// The other copies of the same save the snapshot holds.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Backups {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4096)))]
    pub count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub oldest_modified_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub newest_modified_at_ms: Option<i64>,
    /// Character copies whose SHA-512 did not match (always 0 for worlds,
    /// which carry no hash).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub checksum_failures: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The trailing SHA-512 matches the payload.
    pub checksum_valid: bool,
    /// Every byte of the payload and the player data was decoded.
    pub fully_decoded: bool,
}

// ---------------------------------------------------------------- characters

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Character {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    pub location: Location,
    pub source: SourceKind,
    /// The save holds no save time of its own; this is the file's.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    pub integrity: Integrity,
    /// `PlayerProfile` version: 46 is Valheim 1.0, 47 1.0.20 and later.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub profile_version: u32,
    /// The name the player typed (the game allows 3 to 15 characters).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub name: String,
    /// The game's "cheater" mark: set once devcommands were used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used_cheats: Option<bool>,
    /// Creation time, Unix seconds (profile version 38+).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_612_224_000_i64, max = 4_102_444_800_i64))
    )]
    pub created_at: Option<i64>,
    /// Still to spawn for the first time (intro not played).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_spawn: Option<bool>,
    /// Sum of the seconds played per world (`knownWorlds`), profile 38+.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_296_i64)))]
    pub playtime_seconds: Option<f64>,
    /// Every counter of the raw stat set (all play, cheats included).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<PlayerStats>,
    /// The raw set's named tallies (kills per enemy, crafts per item, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracking: Option<Tracking>,
    /// Profile 46+: the per-difficulty stat sets achievements read (empty
    /// sets are left out). Counters and tallies go to the set of the world
    /// difficulty being played; enemy kills also go to every set from
    /// `casual` up to it. `any` holds most play but not always all of it.
    /// Every set stays at or below the raw set.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 9)))]
    pub difficulty_sets: Vec<DifficultySet>,
    /// Per-world data in file order, without the world id and positions.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub worlds: Vec<CharacterWorld>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<PlayerData>,
    /// English names for the ids used above (known recipes and materials,
    /// trophies, tallies of kills, pickups, crafts, foods and pieces), by
    /// id or `$` token; ids the tables lack (mods) are left out.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 16_384, "propertyNames" = {"maxLength": 160})))]
    pub names: BTreeMap<String, DisplayName>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backups: Option<Backups>,
}

/// An English name from the Jotunn tables (`names.rs`).
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(transparent)]
pub struct DisplayName(
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))] pub &'static str,
);

/// `DifficultyRequirement`, the index of a stat set in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum StatSetId {
    Any,
    Hammer,
    Casual,
    VeryEasy,
    Easy,
    Normal,
    Hard,
    VeryHard,
    Hardcore,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DifficultySet {
    pub set: StatSetId,
    pub stats: PlayerStats,
    pub tracking: Tracking,
}

/// A float tally the game only adds to.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(transparent)]
pub struct Tally(
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16_777_216)))] pub f64,
);

/// Game ids as the save spells them (`$enemy_greydwarf`, `$item_wood`,
/// `defeated_eikthyr`, `enemydamage 150`).
pub type TallyMap = BTreeMap<String, Tally>;

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Tracking {
    /// Seconds played per world, by world name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub known_worlds: Vec<KnownWorld>,
    /// Global keys and world modifiers seen in worlds played.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 1024, "propertyNames" = {"maxLength": 160})))]
    pub world_keys: TallyMap,
    /// Console and chat commands used, by command word (emotes count too;
    /// `devcommands`, `spawn` and friends are cheats).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 1024, "propertyNames" = {"maxLength": 96})))]
    pub commands: TallyMap,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enemy_kills: Option<EnemyKills>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 4096, "propertyNames" = {"maxLength": 96})))]
    pub items_picked_up: TallyMap,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 4096, "propertyNames" = {"maxLength": 96})))]
    pub items_crafted: TallyMap,
    /// Profile 46+: plants and bushes harvested, by pickable.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 4096, "propertyNames" = {"maxLength": 96})))]
    pub pickables: TallyMap,
    /// Profile 46+: foods eaten (The Gourmet achievement).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 4096, "propertyNames" = {"maxLength": 96})))]
    pub foods_eaten: TallyMap,
    /// Profile 46+: build pieces placed.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 4096, "propertyNames" = {"maxLength": 96})))]
    pub pieces_placed: TallyMap,
    /// Entries left out: over-long keys, keys with control characters or
    /// mod JSON, and non-finite values.
    #[serde(skip_serializing_if = "is_zero_u32")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub dropped_entries: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct KnownWorld {
    /// The world name the player typed (a server's world for multiplayer).
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16_777_216)))]
    pub seconds: f64,
}

/// Kills per enemy (`$enemy_*`), split the way the game splits them.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EnemyKills {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 4096, "propertyNames" = {"maxLength": 96})))]
    pub total: TallyMap,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 4096, "propertyNames" = {"maxLength": 96})))]
    pub unarmed: TallyMap,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 4096, "propertyNames" = {"maxLength": 96})))]
    pub magic: TallyMap,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 4096, "propertyNames" = {"maxLength": 96})))]
    pub ranged: TallyMap,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 4096, "propertyNames" = {"maxLength": 96})))]
    pub melee: TallyMap,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CharacterWorld {
    pub has_custom_spawn_point: bool,
    pub has_logout_point: bool,
    /// Profile 30+.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_death_point: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<MapSummary>,
}

/// The explored minimap of one world.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapSummary {
    /// `Minimap.MAPVERSION` (7+ compress the data).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100)))]
    pub version: u32,
    /// Fog-of-war texture side, 2048 in the game.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4096)))]
    pub texture_size: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16_777_216)))]
    pub explored_pixels: u32,
    /// Share of the texture explored, 0 to 100. The world disc covers about
    /// 57% of the texture, so a fully explored world shows about 57.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub explored_percent: f64,
    /// Version 5+: pixels other players shared through cartography tables.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16_777_216)))]
    pub shared_explored_pixels: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub pin_count: u32,
    /// Pins crossed out by the player.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub checked_pins: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub pins_by_type: Vec<PinCount>,
    /// Version 4+: the player shares their position on the map.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_position: Option<bool>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PinCount {
    /// `Minimap.PinType`.
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub id: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100_000)))]
    pub count: u32,
}

// --------------------------------------------------------------- player data

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayerData {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub version: u32,
    /// Sanity bound: base 25 plus three foods and buffs stays far below.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub max_health: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -10_000, max = 10_000)))]
    pub health: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub max_stamina: f64,
    /// Player data 26+.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -10_000, max = 10_000)))]
    pub stamina: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub max_eitr: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -10_000, max = 10_000)))]
    pub eitr: Option<f64>,
    /// Player data up to 27 kept the first-spawn flag here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_spawn: Option<bool>,
    /// 999999 until the first death.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_296_i64)))]
    pub time_since_death_seconds: f64,
    /// Active Forsaken power (`GP_Eikthyr`, ...); none when empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub guardian_power: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1_000_000, max = 1_000_000)))]
    pub guardian_power_cooldown_seconds: f64,
    pub inventory: Inventory,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 4096), inner(length(min = 1, max = 96)))
    )]
    pub known_recipes: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub known_stations: Vec<Station>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 4096), inner(length(min = 1, max = 96)))
    )]
    pub known_materials: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub shown_tutorials: u32,
    /// Per-character keys: Forsaken powers unlocked (`GP_*`), boss and quest
    /// keys, trader upgrades (`invrows 5`, `invslot1`).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 4096), inner(length(min = 1, max = 96)))
    )]
    pub uniques: Vec<String>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 4096), inner(length(min = 1, max = 96)))
    )]
    pub trophies: Vec<String>,
    /// Biomes discovered, as stored (player data 33+ stores display names,
    /// sometimes translated; earlier versions store biome flags).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub known_biome_count: u32,
    /// The discovered biomes that could be named.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub known_biomes: Vec<Biome>,
    /// Lore and tutorial texts read.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub known_texts: u32,
    pub appearance: Appearance,
    /// Three food slots.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub active_foods: Vec<Food>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub skills_version: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub skills: Vec<Skill>,
    /// Keys of the player custom data (mods store their data here).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 256), inner(length(min = 1, max = 96)))
    )]
    pub custom_data_keys: Vec<String>,
    /// Player data 33+: size of the saved build menu state.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 67_108_864)))]
    pub build_menu_bytes: Option<u32>,
    /// Player data 34+: saved rare-drop counters.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub drop_counters: Option<u32>,
    /// Player data 34+: Forge of Potential upgrade seeds saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub upgrade_seeds: Option<u32>,
    /// Strings left out of the lists above (over-long or control characters).
    #[serde(skip_serializing_if = "is_zero_u32")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub dropped_entries: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    /// 101 to 106: named records; 109+: compact records with prefab hashes.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub version: u32,
    /// Grid rows: the `invrows N` unique (Haldor's pocket upgrades) clamped
    /// to 9 as the game does, else the 4 a character starts with.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 9)))]
    pub rows: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub items: Vec<Item>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Prefab name; for 109+ records only when the hash is a known item.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub prefab: Option<String>,
    /// Inventory 109+: `GetStableHashCode` of the prefab name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub prefab_hash: Option<i32>,
    /// English name (Jotunn item table).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// Highest upgrade level of this item (fch-decoder item table; the
    /// table tops out at 5).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub max_quality: Option<u32>,
    /// Largest stack of this item.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 999)))]
    pub max_stack: Option<u32>,
    /// Single-stack items: durability when fully repaired at this quality
    /// (the item's base plus its per-level step for each level above 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub max_durability: Option<f64>,
    /// Coins stack to 999, the largest stack in the game.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub stack: u32,
    /// Upgrade level; the compact record stores a u16.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65_535)))]
    pub quality: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = -21_474_837, max = 21_474_837)))]
    pub durability: f64,
    /// Grid column: the inventory is 8 wide.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub x: i32,
    /// Grid row: at most 9 rows (`Player.SetInventorySize` clamps to 9).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8)))]
    pub y: i32,
    pub equipped: bool,
    #[serde(skip_serializing_if = "is_zero_i32")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub variant: i32,
    /// Inventory 105+: world level the item was made at.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub world_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picked_up: Option<bool>,
    /// Inventory 109+: the game marked the item as made or spawned with cheats.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cheated: Option<bool>,
    /// A crafter is recorded (the crafter's name is left out).
    pub crafted: bool,
    #[serde(skip_serializing_if = "is_zero_u32")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32_767)))]
    pub custom_data: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Station {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// Sanity bound: the forge, the highest station, has seven levels.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 64)))]
    pub level: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Biome {
    Meadows,
    Swamp,
    Mountain,
    BlackForest,
    Plains,
    Ashlands,
    DeepNorth,
    Ocean,
    Mistlands,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Appearance {
    #[cfg_attr(feature = "schemas", schemars(length(max = 96)))]
    pub beard: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 96)))]
    pub hair: String,
    #[cfg_attr(feature = "schemas", schemars(length(min = 3, max = 3)))]
    pub skin_color: Vec<f64>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 3, max = 3)))]
    pub hair_color: Vec<f64>,
    /// 0 male, 1 female.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub model: i32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Food {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// Player data 25+: seconds of the food left.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -100_000, max = 100_000)))]
    pub time_left_seconds: Option<f64>,
    /// Player data before 25: remaining health and stamina of the food.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -10_000, max = 10_000)))]
    pub health: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -10_000, max = 10_000)))]
    pub stamina: Option<f64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    /// `Skills.SkillType`; mods add their own ids.
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub id: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'static str>,
    /// Skills cap at level 100.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub level: f64,
    /// Experience toward the next level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub accumulator: f64,
    /// Progress to the next level as the skills screen shows it: the
    /// accumulator over `floor(level + 1)^1.5 / 2 + 0.5`, capped at 100;
    /// 0 at level 100.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub progress_percent: f64,
}

// -------------------------------------------------------------------- worlds

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum WorldFormat {
    /// `<world>.fwl` and `<world>.db` (before 1.0).
    Classic,
    /// 1.0: a `<world>/` folder with `_main.N.fwl2`, `.db2`, `.chunks` and
    /// one `.chunk` file per map region.
    Chunked,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// The metadata file (`.fwl` or `.fwl2`).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    pub format: WorldFormat,
    pub location: Location,
    pub source: SourceKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// Chunked worlds: the save counter `N` of `_main.N.*`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub save_generation: Option<u32>,
    /// Chunked worlds: the `.ok` marker of a finished save is present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub complete: Option<bool>,
    /// World format version (`Version.m_worldVersion`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub version: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub seed_name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub seed: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub world_gen_version: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_db: Option<bool>,
    /// World modifiers chosen at creation (`preset ...`, `nomap`,
    /// `enemydamage 150`, ...).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 256), inner(length(min = 1, max = 160)))
    )]
    pub starting_keys: Vec<String>,
    /// The `preset` key split into its five modifiers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<Preset>,
    /// Chunked worlds: players recorded in the world (their platform ids and
    /// names are left out).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub player_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub db: Option<WorldDb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backups: Option<Backups>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub combat: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub death_penalty: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub resources: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub raids: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub portals: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WorldDb {
    /// `.db` or `.db2`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub version: u32,
    /// The whole file was read and decoded. Databases over 64 MiB are only
    /// read for their header (clock and object count).
    pub fully_decoded: bool,
    /// World clock (`ZNet.m_netTime`), seconds.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1e12)))]
    pub net_time_seconds: f64,
    /// In-game day: the clock over the 1800-second day.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000_000)))]
    pub day: u64,
    /// Objects in the world (`ZDO`s).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub objects: Option<u32>,
    /// Objects that record their builder: pieces players placed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub built_pieces: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub tombstones: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub portals: Option<u32>,
    /// Pieces players placed, per prefab (objects that record a builder),
    /// most placed first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub built_by_type: Vec<PrefabCount>,
    /// Creatures tamed or being tamed, per prefab.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub tamed: Vec<TamedCount>,
    /// Objects with a saved inventory, and what they hold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub containers: Option<Containers>,
    /// Chunked worlds: region files, and the ones missing from the snapshot.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65_536)))]
    pub chunks: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65_536)))]
    pub missing_chunks: Option<u32>,
    /// Global keys: bosses defeated, events unlocked, world modifiers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 1024), inner(length(min = 1, max = 160)))
    )]
    pub global_keys: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bosses: Option<Bosses>,
    /// Map zones (64 m squares) generated so far.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub generated_zones: Option<u32>,
    /// Points of interest placed at world creation, and how many of them
    /// sit in generated zones.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub locations: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub generated_locations: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub random_event: Option<RandomEvent>,
}

/// A world object type: the prefab name the tables give its hash, and its
/// English name.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PrefabCount {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub prefab: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// `GetStableHashCode` of the prefab name.
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub prefab_hash: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 2_147_483_647)))]
    pub count: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TamedCount {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub prefab: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub prefab_hash: i32,
    /// The `tamed` flag is set.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub tamed: u32,
    /// Not tamed yet but fed (`TameTimeLeft` or `TameLastFeeding` set).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub taming: u32,
}

/// Who put a container in the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ContainerKind {
    /// Placed by a player (records a builder): chests, carts, ships.
    Built,
    /// A player's death bag.
    Tombstone,
    /// Placed by world generation: dungeon, camp and shipwreck chests.
    World,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Containers {
    /// Per kind and prefab.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub by_type: Vec<ContainerType>,
    /// Everything stored, per kind, item and quality.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16_384)))]
    pub items: Vec<StoredItem>,
    /// Inventories that did not decode.
    #[serde(skip_serializing_if = "is_zero_u32")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub unreadable: u32,
    /// Container types and item rows past the list caps (not output).
    #[serde(skip_serializing_if = "is_zero_u32")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub omitted: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ContainerType {
    pub kind: ContainerKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub prefab: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub prefab_hash: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 2_147_483_647)))]
    pub count: u32,
    /// Of those, holding nothing.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub empty: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StoredItem {
    pub kind: ContainerKind,
    /// Item prefab, when the record names it or the tables know the hash.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub prefab: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub prefab_hash: i32,
    /// Upgrade level; the compact record stores a u16.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65_535)))]
    pub quality: u32,
    /// Items summed over every stack.
    pub stack: u32,
    /// Inventory slots holding it.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 2_147_483_647)))]
    pub slots: u32,
}

/// The seven Forsaken (`defeated_*` global keys).
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bosses {
    pub eikthyr: bool,
    pub elder: bool,
    pub bonemass: bool,
    pub moder: bool,
    pub yagluth: bool,
    pub queen: bool,
    pub fader: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub defeated: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RandomEvent {
    /// Seconds since the last raid check.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1e9, max = 1e9)))]
    pub timer_seconds: f64,
    /// The raid running when the world was saved (`army_eikthyr`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub active: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1e9, max = 1e9)))]
    pub active_seconds: Option<f64>,
}

// ------------------------------------------------------------ steam emulator

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SteamEmulator {
    #[cfg_attr(
        feature = "schemas",
        schemars(length(min = 1, max = 8), inner(length(min = 1, max = 512)))
    )]
    pub files: Vec<String>,
    /// Unlocked achievements by API name (Valheim has 50 or so).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub achievements: Vec<Achievement>,
    /// Steam stats the game uploads.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 256, "propertyNames" = {"pattern": "^[A-Za-z0-9_]{1,64}$"})))]
    pub stats: BTreeMap<String, Tally>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_612_224_000_i64, max = 4_102_444_800_i64))
    )]
    pub unlocked_at: Option<i64>,
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

fn is_zero_i32(value: &i32) -> bool {
    *value == 0
}
