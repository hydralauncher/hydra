//! The Witcher 3 stats document.
//!
//! Bounds are game limits where one exists (level 100 with Blood and Wine,
//! 70 without; 12 mutations plus the master one; u16 counters in the
//! inventory) and generous sanity bounds elsewhere.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Saves decoded in full: the newest save of each playthrough, newest
    /// playthrough first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub slots: Vec<Slot>,
    /// Every save file from a light read (header blocks only), newest first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub saves: Vec<SaveEntry>,
    /// `.sav` files in the snapshot (can exceed `saves` when capped).
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000)))]
    pub save_files: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
}

/// A raw game id with a readable name when one is known.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RawId {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<String>,
}

/// From the file name prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SaveKind {
    Manual,
    Auto,
    Quick,
    Checkpoint,
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveEntry {
    /// File name, e.g. `ManualSave_52586_7ea4c400_1030937.sav`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 255)))]
    pub file: String,
    pub kind: SaveKind,
    /// The game's own save time, from the file name (local wall clock read
    /// as UTC).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1420070400000_i64, max = 4102444800000_i64))
    )]
    pub saved_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4102444800000_i64)))]
    pub file_modified_at_ms: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4294967295_u64)))]
    pub size_bytes: u64,
    /// The first id in the file name: a key of the quest tracked at save time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracked_quest_key: Option<u32>,
    /// The container, footer and tables decoded.
    pub readable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{1,32}$")))]
    pub playthrough_id: Option<String>,
    /// Time of the playthrough's first history entry (the new game); tells
    /// playthroughs apart on 1.x saves without `playthroughId`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1420070400000_i64, max = 4102444800000_i64))
    )]
    pub playthrough_started_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub save_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub game_version: Option<u32>,
    /// Entries in the playthrough's save history.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000000)))]
    pub history_entries: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 315360000)))]
    pub play_time_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 315360000)))]
    pub engine_time_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000000000_u64)))]
    pub game_clock_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<RawId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_game_plus_unlocked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_game_plus_active: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modded: Option<bool>,
    /// This save is also in `slots`.
    pub deep: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 255)))]
    pub file: String,
    pub kind: SaveKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1420070400000_i64, max = 4102444800000_i64))
    )]
    pub saved_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4102444800000_i64)))]
    pub file_modified_at_ms: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4294967295_u64)))]
    pub size_bytes: u64,
    pub integrity: Integrity,
    pub version: Version,
    pub playthrough: Playthrough,
    pub time: Times,
    pub location: Location,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<Character>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inventory: Option<Inventory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horse: Option<Horse>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub journal: Option<Journal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gwent: Option<Gwent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facts: Option<Facts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<MapState>,
    pub story: Story,
    pub dlc: Dlc,
    pub new_game_plus: NewGamePlus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mods: Option<Mods>,
}

/// The format has no checksum; these are the structural checks instead.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4096)))]
    pub chunks: u32,
    /// Every LZ4 chunk decoded to exactly its declared size.
    pub chunks_ok: bool,
    /// The chunk table's end offsets match the running file offset (all but
    /// the last, which the game leaves 0 or stale) and the last chunk ends
    /// at the file end.
    pub chunk_offsets_consistent: bool,
    /// `SC` / `SE` footer markers and table offsets in order.
    pub footer_ok: bool,
    /// The name table ends with its `ENOD` marker.
    pub names_terminated: bool,
    /// The `RB` block table lists exactly the top-level blocks.
    pub block_table_matches: bool,
    /// Every variable-table span lies inside the payload.
    pub spans_in_bounds: bool,
    /// Top-level spans cover the payload end to end.
    pub top_level_tiles: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4000000)))]
    pub variables: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub names: u32,
    /// The player and facts streams start with `SXAP` and the payload's own
    /// three version ints (entities of unloaded areas may keep older ones).
    pub stream_headers_match: bool,
    /// Save-history times never go backwards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_monotonic: Option<bool>,
    /// `saveInfo.count` equals the number of history entries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_count_matches: Option<bool>,
    /// The newest history time is within a second of the file-name stamp.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_matches_file_name: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facts_complete: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inventory_complete: Option<bool>,
    pub player_found: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Version {
    /// `SAV3` header: 64 on 1.x, 66-68 on 4.x/5.x.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub save_version: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub game_version: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100000)))]
    pub build_version: u32,
    /// Build the playthrough started on (4.x and later).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub initial_build: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Playthrough {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{1,32}$")))]
    pub id: Option<String>,
    /// Time of the first history entry (the new game).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1420070400000_i64, max = 4102444800000_i64))
    )]
    pub started_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history: Option<SaveHistory>,
}

/// `saveInfo` keeps one (time, type, version) entry per save and load of
/// the playthrough.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveHistory {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000000)))]
    pub entries: u32,
    /// Type 1: the new game.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub new_games: u32,
    /// Type 2: a save of any kind.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub saves: u32,
    /// Type 3: a load.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub loads: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub other: u32,
    /// Distinct save versions in history order (patch changes).
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub save_versions: Vec<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Times {
    /// `gameProp.GameTime`: runs at wall-clock rate while the game runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 315360000)))]
    pub play_time_seconds: Option<u64>,
    /// `gameProp.EngineTime`: runs slower than `playTimeSeconds` (paused
    /// time is not counted).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 315360000)))]
    pub engine_time_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_clock: Option<GameClock>,
    /// Game-clock time the last dialogue or cutscene ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000000000_u64)))]
    pub last_scene_game_seconds: Option<u64>,
}

/// The in-world clock (`timeManger.time`).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameClock {
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000000000_u64)))]
    pub total_seconds: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1157407)))]
    pub days_elapsed: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 23)))]
    pub hour: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 59)))]
    pub minute: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Location {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<RawId>,
    /// `EZoneName` value.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub loading_screen: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub quest_loading_video: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
    /// Player template file stem (`player` for Geralt).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub player_template: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_horse: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_boat: Option<bool>,
    /// Worlds the map manager marks as visited.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub visited_worlds: Vec<RawId>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Position {
    #[cfg_attr(feature = "schemas", schemars(range(min = -100000.0, max = 100000.0)))]
    pub x: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -100000.0, max = 100000.0)))]
    pub y: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -100000.0, max = 100000.0)))]
    pub z: f64,
}

/// Menu names for `EDifficultyMode` (Easy, Medium, Hard, Hardcore).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    JustTheStory,
    StoryAndSword,
    BloodAndBrokenBones,
    DeathMarch,
}

impl Difficulty {
    pub fn from_game(name: &str) -> Option<Self> {
        Some(match name {
            "EDM_Easy" => Self::JustTheStory,
            "EDM_Medium" => Self::StoryAndSword,
            "EDM_Hard" => Self::BloodAndBrokenBones,
            "EDM_Hardcore" => Self::DeathMarch,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Points {
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000000)))]
    pub free: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000000)))]
    pub used: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 200000000)))]
    pub total: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stat {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1000000.0, max = 1000000.0)))]
    pub current: Option<f64>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000000.0)))]
    pub max: f64,
}

/// `pathPointsSpent`, indexed by `ESkillPath`.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PathPoints {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub combat: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub signs: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub alchemy: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub general: i32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Character {
    /// 70 without Blood and Wine, 100 with it.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100)))]
    pub level: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub experience: Option<Points>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_points: Option<Points>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vitality: Option<Stat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamina: Option<Stat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toxicity: Option<Stat>,
    /// Adrenaline points (`BCS_Focus`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adrenaline: Option<Stat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_points: Option<PathPoints>,
    /// Skills with a level above 0 (`ESkill` ids).
    #[cfg_attr(feature = "schemas", schemars(length(max = 400)))]
    pub skills: Vec<Skill>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub skill_slots: Vec<SkillSlot>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub mutagen_slots: Vec<MutagenSlot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mutations: Option<Mutations>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10000)))]
    pub known_schematics: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10000)))]
    pub known_recipes: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10000)))]
    pub books_read: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10000)))]
    pub unlocked_appearances: u32,
    /// Crafting schematics known (`craftingSchematics`, item names).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 10000), inner(length(min = 1, max = 128)))
    )]
    pub schematics: Vec<String>,
    /// Alchemy recipes known (`alchemyRecipes`, item names).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 10000), inner(length(min = 1, max = 128)))
    )]
    pub recipes: Vec<String>,
    /// Books read (`booksRead`, item names).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 10000), inner(length(min = 1, max = 128)))
    )]
    pub books: Vec<String>,
    /// Hair and beard styles unlocked (`unlockedAppearances`).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 10000), inner(length(min = 1, max = 128)))
    )]
    pub appearances: Vec<String>,
    /// Sign selected on the quick menu (`equippedSign`, `ST_*`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub equipped_sign: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_tattoo: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_demon_mark: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_scar: Option<bool>,
    /// Raw `immortalityFlags` of the player entity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub immortality_flags: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 5)))]
    pub level: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SkillSlot {
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub slot: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub skill: Option<String>,
    pub unlocked: bool,
    /// Character level that opens the slot; absent for slots opened by
    /// mutation research. Mods that add slots push it past 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub unlock_level: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MutagenSlot {
    #[cfg_attr(feature = "schemas", schemars(range(max = 16)))]
    pub slot: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub item: Option<String>,
    /// Mods that add mutagen slots push it past 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub unlock_level: Option<u32>,
}

/// Blood and Wine mutations: 12 plus the master mutation.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Mutations {
    /// `isMutationSystemEnabled`: the mutation menu was unlocked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 13)))]
    pub researched: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 13)))]
    pub started: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub list: Vec<Mutation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub equipped: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Mutation {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub id: String,
    /// Every required mutagen colour and the skill points are spent.
    pub researched: bool,
    /// Share of the required mutagens and skill points spent, 0-100.
    #[cfg_attr(feature = "schemas", schemars(range(max = 100)))]
    pub progress: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    /// Every item record decoded and the end marker found.
    pub complete: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = 65535)))]
    pub records: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4294967295_u64)))]
    pub total_quantity: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 2147483647)))]
    pub crowns: u32,
    /// Gwent card items carried (`gwint_card_*`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 65535)))]
    pub gwent_card_items: u32,
    /// Items carrying the NG+ adjustment modifier.
    #[cfg_attr(feature = "schemas", schemars(range(max = 65535)))]
    pub new_game_plus_items: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub equipped: Vec<EquippedItem>,
    /// Distinct witcher-school gear item names carried.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub witcher_gear: Vec<String>,
    /// `amountOfSetPiecesEquipped`, indexed by set type.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub set_pieces_equipped: Vec<i32>,
    /// Every item record in save order (the list holds at most 65535).
    #[cfg_attr(feature = "schemas", schemars(length(max = 65535)))]
    pub items: Vec<Item>,
}

/// One inventory record.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Item name, the game's item id (`Bear Armor 3`, `Crowns`).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub item: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4294967295_u64)))]
    pub quantity: u32,
    /// Durability points; absent for items without wear. Most gear tops
    /// out at 100, some pieces at 200 or more, so the bound is a sanity cap.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub durability: Option<f64>,
    /// Upgrade sockets opened on the item (up to 3).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 3)))]
    pub sockets: Option<u32>,
    /// Socketed runes and glyphs (item names), in socket order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 3), inner(length(min = 1, max = 128)))
    )]
    pub upgrades: Vec<String>,
    /// Runeword or glyphword enchantment (`Runeword 2`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub enchantment: Option<String>,
    /// Dye applied, when not the default.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub dye: Option<String>,
    /// `itemSlots` index when the item is equipped.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 63)))]
    pub equipped_slot: Option<u32>,
    /// Body mount category when the item is worn or held (`armor`,
    /// `steelsword`, `hair`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub mounted: Option<String>,
    /// Item modifiers (`ammo_current`, `ItemDurabilityModified`, quest tags).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub modifiers: Vec<Counter>,
    /// Rolled abilities of crafted and looted gear (`autogen_steel_dmg`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 64), inner(length(min = 1, max = 128)))
    )]
    pub abilities: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EquippedItem {
    /// Index into `itemSlots` (`EEquipmentSlots`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 63)))]
    pub slot: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub slot_name: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub item: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Horse {
    pub inventory_complete: bool,
    /// Saddle, saddlebags, blinders, trophy and the bag's contents.
    #[cfg_attr(feature = "schemas", schemars(length(max = 65535)))]
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EntryStatus {
    Active,
    Success,
    Failed,
    Inactive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Content {
    Base,
    HeartsOfStone,
    BloodAndWine,
    FreeDlc,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum QuestKind {
    Main,
    Secondary,
    Minor,
    Contract,
    TreasureHunt,
    Gwent,
    HorseRace,
    Fistfight,
    LivingWorld,
    PlaceOfInterest,
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quest {
    /// Journal file stem, e.g. `q106findkeira`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    /// Journal category file stem, e.g. `questact2`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub category: String,
    /// Quest log title, from a public quest table.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub title: Option<String>,
    /// Suggested level from the game's quest-level table.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100)))]
    pub suggested_level: Option<u32>,
    pub content: Content,
    pub kind: QuestKind,
    pub status: EntryStatus,
    /// This quest's objectives by status (journal entries below its phases).
    pub objectives: StatusCounts,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StatusCounts {
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub active: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub success: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub failed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub inactive: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct KindCounts {
    pub content: Content,
    pub kind: QuestKind,
    pub counts: StatusCounts,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    #[cfg_attr(feature = "schemas", schemars(length(max = 3000)))]
    pub quests: Vec<Quest>,
    pub quest_totals: StatusCounts,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub quest_kinds: Vec<KindCounts>,
    /// Entries below quest level (phases and objectives).
    pub objective_totals: StatusCounts,
    /// Unlocked bestiary entries.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub bestiary: Vec<JournalFile>,
    /// Unlocked character entries.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub characters: Vec<JournalFile>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000)))]
    pub storybook_entries: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000)))]
    pub tutorial_entries: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000)))]
    pub glossary_entries: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000)))]
    pub other_entries: u32,
    /// All `SJournalEntryStatus` records.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub entries: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub tracked_quest: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub objective_counters: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub hunting_clues: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub monsters_known: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub advanced_info_entries: u32,
}

/// A bestiary or character entry and how much of it is unlocked.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JournalFile {
    /// Journal file stem (`bestiaryghoul`, `ciri`).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    /// Unlocked sub-entries: description paragraphs, weaknesses, clues.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10000)))]
    pub details: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum GwentFaction {
    Neutral,
    NorthernRealms,
    Nilfgaard,
    Scoiatael,
    Monsters,
    Skellige,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum GwentCardKind {
    Unit,
    Hero,
    Special,
    Leader,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CardCount {
    /// Card index in the game's Gwent card table.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub id: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub copies: i32,
    /// Card name from the public card table.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faction: Option<GwentFaction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<GwentCardKind>,
    /// Base strength of unit and hero cards.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 15)))]
    pub strength: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Deck {
    #[cfg_attr(feature = "schemas", schemars(range(max = 16)))]
    pub index: u32,
    pub unlocked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub leader: Option<i32>,
    /// The leader card's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub leader_name: Option<String>,
    /// The leader card's faction.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faction: Option<GwentFaction>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub cards: u32,
    /// The deck's cards with copies, in deck order of first copy.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub card_list: Vec<CardCount>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Gwent {
    /// Collection cards including copies.
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000)))]
    pub cards: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub unique_cards: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub leaders: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub selected_faction: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub decks: Vec<Deck>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub collection: Vec<CardCount>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 100)))]
    pub leader_collection: Vec<CardCount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tutorials_done: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deck_tutorials_done: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Counter {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = -10000000, max = 10000000)))]
    pub value: i64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Facts {
    pub complete: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = 2000000)))]
    pub count: u32,
    /// Value records across all facts.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10000000)))]
    pub records: u32,
    /// Achievement progress counters (`ach_*`, `statistic_*`, `statistics_*`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub achievement_stats: Vec<Counter>,
    /// Gwent facts: difficulty, tournament, won games.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub gwent: Vec<Counter>,
    /// Epilogue facts of the base game and both expansions (`q505_*`,
    /// `q605_*`, `q705_*`, combat-hit facts left out).
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub epilogue: Vec<Counter>,
    /// Distinct `actor_*_was_killed` facts.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub actors_killed: u32,
    /// Distinct `actor_mh*_was_killed` facts (contract monsters).
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000)))]
    pub contract_monsters_killed: u32,
    /// Distinct `*_nest_destr` / `*_nest_destroyed` facts.
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000)))]
    pub nests_destroyed: u32,
    /// Distinct `BookReadState_*` facts: every readable the game marked
    /// read, notes and letters included (the player's `booksRead` list only
    /// holds books).
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000)))]
    pub readables_read: u32,
    /// Distinct `*_liberated` facts (freed places of interest).
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000)))]
    pub places_liberated: u32,
    /// Wins and losses in races, fistfights, Gwent and other contests
    /// (`*_won`, `*_lost`, `*_race_first`, `*_defeated_in_gwint`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub contests: Vec<Counter>,
    /// Actors with a `actor_<id>_was_killed` fact set (named enemies).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 10000), inner(length(min = 1, max = 256)))
    )]
    pub killed: Vec<String>,
    /// Monster nests destroyed (fact names).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 10000), inner(length(min = 1, max = 256)))
    )]
    pub nests: Vec<String>,
    /// Places liberated (fact names without `_liberated`).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 10000), inner(length(min = 1, max = 256)))
    )]
    pub liberated: Vec<String>,
    /// Readables marked read (`BookReadState_<id>`, the id).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 100000), inner(length(min = 1, max = 256)))
    )]
    pub readables: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapState {
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub known_pins: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub discovered_pins: u32,
    /// Pins the game switched off (cleared places).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub disabled_pins: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub discovered_agents: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub discovered_paths: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub user_pins: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub quest_pin_states: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub custom_entity_pins: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000000)))]
    pub custom_agent_pins: u32,
    /// Map pin tags known (seen on the map), save order.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 100000), inner(length(min = 1, max = 128)))
    )]
    pub known_pin_tags: Vec<String>,
    /// Map pin tags discovered (visited).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 100000), inner(length(min = 1, max = 128)))
    )]
    pub discovered_pin_tags: Vec<String>,
    /// Map pin tags switched off (cleared nests, camps and treasure).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 100000), inner(length(min = 1, max = 128)))
    )]
    pub disabled_pin_tags: Vec<String>,
    /// NPC tags discovered (merchants and quest givers found).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 100000), inner(length(min = 1, max = 128)))
    )]
    pub discovered_agent_tags: Vec<String>,
    /// Custom entity and agent pins by type (`MonsterNest`, `QuestAvailable`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub custom_pin_types: Vec<Counter>,
    /// Discovered shopkeepers by type across worlds (`Blacksmith`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub shopkeepers: Vec<Counter>,
    /// Cached quest map pins by type across worlds (`TreasureQuest`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub quest_pin_types: Vec<Counter>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Story {
    /// A `q502*` main quest succeeded (the last base-game main quest
    /// entry; matches `NewGamePlus.Enable` on every corpus save).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_story_completed: Option<bool>,
    /// Quests of the epilogue category (`questactepilogue`); the id names
    /// the ending reached.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub epilogue: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hearts_of_stone: Option<Expansion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blood_and_wine: Option<Expansion>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Expansion {
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub main_quests_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub main_quests_seen: u32,
    /// The final main quest (`q605*` / `q705*`) succeeded.
    pub completed: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Dlc {
    /// `AdditionalContent` names.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub installed: Vec<RawId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_tainted_flags: Option<u32>,
    /// Indexes of the `contentN` flags set in `AdditionalSaveInfo`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub content_flags: Vec<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NewGamePlus {
    /// `NewGamePlus.Enable`: NG+ unlocked by finishing the game.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlocked: Option<bool>,
    /// `NewGamePlus.active`: this playthrough is an NG+.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    /// Fact `NewGamePlus` above 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fact: Option<bool>,
    /// Fact `FinalNewGamePlusLevel`: level carried into the NG+.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub level: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Mods {
    pub modded: bool,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub list: Vec<ModEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ModEntry {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub name: String,
    /// mod.io id, -1 for local mods.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 9007199254740991_i64)))]
    pub id: Option<i64>,
}

/// From `user.settings` / `dx12user.settings` and `mods.settings`.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub file: String,
    /// `[Gameplay] Difficulty` as stored.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 4)))]
    pub difficulty: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 16)))]
    pub text_language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 16)))]
    pub speech_language: Option<String>,
    /// `[DLC] DlcEnabled_*` ids set to true.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub dlc_enabled: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mods_enabled: Option<bool>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub mods: Vec<SettingsMod>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SettingsMod {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1000000, max = 1000000)))]
    pub priority: Option<i64>,
}
