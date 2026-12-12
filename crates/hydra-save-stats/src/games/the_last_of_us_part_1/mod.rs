//! The Last of Us Part I, with Left Behind (Steam 1888930).
//!
//! Saves live in `Saved Games/The Last of Us Part I/users/<id>/savedata`,
//! one folder per slot: `SAVEFILE0A` is the main story autosave,
//! `SAVEFILE00`, `SAVEFILE01`... its manual and backup saves, `SAVEFILE5A`
//! and `SAVEFILE50`... the same for Left Behind, and `SAVEFILE0P` the
//! profile. Each folder holds `USR-DATA` (the save), `params.json` (a copy
//! of the header text) and `ICN-ID`. `USR-DATA` is the Naughty Dog container
//! in `formats::nd_save`: a header with the menu text and a CRC-32C, then a
//! typed tree keyed by string ids.
//!
//! A slot's tree has `globals` (difficulty, section, play time, speedrun and
//! permadeath state), `settings` (options, assists) and `checkpoint`: the
//! stat table, the task graph, both characters' inventories and upgrades,
//! the collectible bit masks and one record per story section. The profile
//! keeps lifetime trophy counters, the union of collectibles over every
//! playthrough, completion difficulties and Extras unlocks.
//!
//! The detail text ends with a hex code: difficulty, section, chapter, a
//! constant 3, flags (0x04 completed-game autosave, 0x08 backup),
//! collectibles found and play time in seconds.
//!
//! Sources (facts only, no code copied):
//! - github.com/icemesh/StringId (MIT): string ids are 64-bit FNV-1a.
//! - github.com/icemesh/t1x-dc-disasm and the TLOU2 sidbase (MIT): the
//!   names that the key and item hashes resolve to.
//! - github.com/bucanero/apollo-patches, bucanero/save-decrypters (GPL-3.0):
//!   the CRC-32C at 0x590.
//! - github.com/Nemirtingas/games-infos-datas (no license): the Steam
//!   achievement and stat schema of app 1888930.
//! - PowerPyx trophy and collectible guides: counts per collectible type.
//! - thelastofus.fandom.com collectible tables (wiki facts): training
//!   manual titles and where each is found.
//! - GameWith and Digital Trends skill guides (facts): the 15 skill levels.
//!
//! Joel's upgrade bits were split by matching them against the manual items
//! he carries; the skill bits are the 15 left over. Extra stat names were
//! found by hashing names built from the sidbase words and checking them
//! against the ids in the corpus.
//!
//! Also read: the Goldberg and CODEX/RUNE Steam emulator files some players
//! keep next to the save (achievement flags with unlock times, stat values),
//! and `screeninfo.cfg` (display options).

mod tables;

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use serde_json::Value as Json;

use crate::formats::nd_save::{self, Array, Map, Value, sid};
use crate::{Game, SaveFile};
use tables::StatNames;

pub const GAME: Game = Game {
    slug: "the-last-of-us-part-1",
    contract_version: 1,
    steam_app_ids: &["1888930"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Real slots are about 4.5 MiB and the profile about 1 MiB.
const MAX_SAVE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SMALL_FILE_BYTES: u64 = 256 * 1024;
const MAX_SLOTS: usize = 64;
/// The stat table has 1520 buckets.
const MAX_STATS: usize = 2048;
const MAX_ITEMS: usize = 128;
const MAX_WEAPONS: usize = 32;
const MAX_TIMELINES: usize = 3;
const MAX_TREASURE_WORDS: usize = 6;
const MAX_TREASURE_FLAGS: usize = 384;
const MAX_SECTION_RECORDS: usize = 48;
const MAX_TASKS: usize = 4096;
const MAX_EMULATOR_FILES: usize = 128;
const MAX_PROFILE_STATS: usize = 512;
/// Records inside lists (stat buckets, items, tasks) have 2 to 6 keys; a
/// shared node with thousands would make every lookup in a long list slow.
const MAX_RECORD_KEYS: usize = 32;
/// Section index past the last section once a story is done.
const MAIN_SECTIONS: u8 = 29;
const LEFT_BEHIND_SECTIONS: u8 = 6;
const NO_INDEX: i64 = 0xFFFF_FFFF;
const TASK_DONE: i64 = 4;
const TASK_ACTIVE: i64 = 3;

// ---------------------------------------------------------------- document

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
    /// Main story and Left Behind saves, autosaves first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub slots: Vec<Slot>,
    /// Steam emulator achievement and stat files found with the save.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub achievement_files: Vec<AchievementFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen_settings: Option<ScreenSettings>,
}

/// A string id with its name when we know the text it hashes.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RawId {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// `SAVEFILE` + story digit (0 main, 5 Left Behind) + `A` for the
    /// autosave or the manual slot number from 0.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^SAVEFILE[0-9][0-9A-Z]{1,2}$"))
    )]
    pub folder: String,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// The save holds no wall-clock time of its own; this is the file's.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["autosave", "manual"])))]
    pub kind: &'static str,
    /// Manual slot number as the menu shows it, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100)))]
    pub manual_slot: Option<u8>,
    /// `createType` 5: a copy the game makes of the autosave when a story is
    /// finished or a chapter is replayed.
    pub backup: bool,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["main", "left_behind"])))]
    pub story: &'static str,
    /// `createType`: 0 normal, 5 backup.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub create_type: i64,
    /// Executable build that wrote the save.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100_000_000)))]
    pub build_number: Option<u32>,
    pub header: Header,
    pub integrity: Integrity,
    pub progress: Progress,
    pub difficulty: Difficulty,
    /// `globals.time-playing`, milliseconds in the file.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub play_time_seconds: u32,
    pub speedrun: Speedrun,
    pub permadeath: Permadeath,
    pub new_game_plus: bool,
    pub bonuses: Bonuses,
    pub combat: Combat,
    /// Numbers of the optional conversations heard (`optional-conversation-N`
    /// stats above zero).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64), inner(range(min = 1, max = 64)), extend("uniqueItems" = true)))]
    pub optional_conversations: Vec<u8>,
    /// Numbers of the Left Behind optional conversations heard
    /// (`dlc-optional-conversation-N` stats above zero).
    #[cfg_attr(feature = "schemas", schemars(length(max = 32), inner(range(min = 1, max = 32)), extend("uniqueItems" = true)))]
    pub left_behind_conversations: Vec<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collectibles: Option<Collectibles>,
    /// One record per section reached, with the build that reached it.
    #[cfg_attr(feature = "schemas", schemars(length(max = 48)))]
    pub sections: Vec<SectionRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joel: Option<Character>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ellie: Option<Character>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tasks: Option<Tasks>,
    /// Trophies this save has earned (`trophies` bit mask).
    #[cfg_attr(feature = "schemas", schemars(length(max = 29), extend("uniqueItems" = true), extend("items" = {"enum": ["it_cant_be_for_nothing", "no_matter_what", "dont_go", "look_for_the_light", "endure_and_survive", "chronicles", "getting_to_know_you", "thats_all_i_got", "something_to_fight_for", "combat_ready", "master_of_unlocking", "prepared_for_the_worst", "sticky_fingers", "sharpest_tool_in_the_shed", "build_em_up_break_em_down", "fallen_firefly", "self_help", "savage_starlight_fan", "geared_up", "in_memoriam", "lights_out", "waterlogged", "left_hanging", "whos_a_good_boy", "nobodys_perfect", "brick_master", "angel_knives", "skillz", "live_bait"]})))]
    pub achievements: Vec<&'static str>,
    /// Accessibility options on in this save that make play easier.
    #[cfg_attr(feature = "schemas", schemars(length(max = 22), extend("uniqueItems" = true), extend("items" = {"enum": ["lock_on_aim", "auto_aim", "auto_aim_throwables", "invisible_while_prone", "infinite_breath", "slow_motion", "slow_motion_on", "skip_puzzles", "no_enemy_flank", "reduced_enemy_accuracy", "reduced_enemy_perception", "ally_auto_escape", "no_hostage_escape", "combat_tuning", "navigation_assistance", "auto_traversal", "auto_collect", "aiming_melee", "melee_auto_combos", "evasive_dodge", "ledge_guard", "minigame_accessibility"]})))]
    pub assists_enabled: Vec<&'static str>,
    /// Every non-zero entry of the stat table, named where we know the name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub stats: Vec<StatEntry>,
    pub checks: Checks,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Header {
    /// Localized menu subtitle (the slot label, for example "Autosave").
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub subtitle: String,
    /// Menu picture: `N.png` for section N-1, `0.png` once done,
    /// `SPDLC1_N.png` for Left Behind.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub icon: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail_code: Option<DetailCode>,
    /// Format word at 0x598: 27 for slots, 9 for the profile.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295u32)))]
    pub format: u32,
}

/// The hex code at the end of the menu detail text.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DetailCode {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9A-F]{24}$")))]
    pub raw: String,
    /// Same scale as `difficulty.raw`; 0xFF in most profiles.
    pub difficulty: u8,
    /// Section index; the last section, not one past it, once done.
    pub section: u8,
    /// Chapter index (main story) or section index (Left Behind); 0xFF once
    /// Left Behind is done.
    pub chapter: u8,
    /// 3 in every slot seen.
    pub marker: u8,
    pub flags: u16,
    pub completed_game_autosave: bool,
    pub backup: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 384)))]
    pub collectibles: u16,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub play_time_seconds: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// CRC-32C at 0x590 matches the bytes it covers.
    pub checksum_valid: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295u32)))]
    pub stored_crc32c: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295u32)))]
    pub computed_crc32c: Option<u32>,
    /// The stored length fits the file and matches the tree's own length.
    pub length_valid: bool,
    /// Bytes after the checksummed range; 36 in every game-written file.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 33_554_432)))]
    pub trailer_bytes: u32,
    /// `params.json` carries the same detail text as the header.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params_detail_matches: Option<bool>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// `cur-chapter-index`: 0-28 main, 0-5 Left Behind, 29 or 6 once done.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 29)))]
    pub section_index: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["Prologue", "20 Years Later", "Beyond The Wall", "The Slums", "The Cargo", "Outside", "Downtown", "Museum", "The Capitol Building", "The Woods", "Safehouse", "Graveyard", "High School Escape", "Alone and Forsaken", "Hotel Lobby", "Financial District", "Escape the City", "Sewers", "Suburbs", "Hydroelectric Dam", "Ranch House", "Go Big Horns", "Science Building", "The Hunt", "Cabin Resort", "Highway Exit", "Underground Tunnel", "The Hospital", "Epilogue", "Back in a Flash", "Mallrats", "So Close", "Fun and Games", "The Enemy of My Enemy", "Escape from Liberty Gardens"])))]
    pub section: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 11)))]
    pub chapter_index: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["Hometown", "The Quarantine Zone", "The Outskirts", "Bill's Town", "Pittsburgh", "The Suburbs", "Tommy's Dam", "The University", "Lakeside Resort", "Bus Depot", "The Firefly Lab", "Jackson"])))]
    pub chapter: Option<&'static str>,
    /// The story of this save is finished.
    pub completed: bool,
    /// `create-chapter-index`: the section a chapter-select run started at.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 28)))]
    pub start_section_index: Option<u8>,
    pub chapter_select: bool,
    /// `task-subnode-fullname`: the checkpoint task the save resumes at.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub current_task: Option<String>,
    /// `checkpoint.game-completed`: the main story completion this save
    /// knows of (set in Left Behind saves too).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded"])))]
    pub main_story_completed_on: Option<&'static str>,
    /// `checkpoint.spdlc1-completed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded"])))]
    pub left_behind_completed_on: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Difficulty {
    /// From `game-difficulty-v2`, the engine's difficulty name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded", "custom"])))]
    pub id: Option<&'static str>,
    /// `game-difficulty`: 1 light, 2 moderate, 3 hard, 6 grounded seen.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub raw: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axes: Option<DifficultyAxes>,
    /// `asked-difficulty-change-count`: times the game offered a lower
    /// difficulty after deaths.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub change_prompts: u32,
}

/// The five custom-difficulty axes on the 0-5 scale.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DifficultyAxes {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded"])))]
    pub player: &'static str,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded"])))]
    pub enemies: &'static str,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded"])))]
    pub allies: &'static str,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded"])))]
    pub stealth: &'static str,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded"])))]
    pub resources: &'static str,
    /// Axes differ from each other.
    pub mixed: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Speedrun {
    /// `speed-run-toggle`: speedrun mode on.
    pub enabled: bool,
    /// `time-playing-sr-chapter`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub section_time_seconds: u32,
    pub used_modifiers: bool,
    /// `speed-run-is-reliable`.
    pub reliable: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Permadeath {
    /// `permadeath-toggle`; 0 off. Other values are not in the corpus.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub mode: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub life_count: i64,
    /// `permadeath-time-lost`, read as milliseconds like `time-playing`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub time_lost_seconds: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bonuses {
    pub preorder: bool,
    pub deluxe_edition: bool,
}

/// The named stats that matter for play. The game keeps no kill count per
/// enemy type or per weapon under a name we know; such counters, if any,
/// are among the unnamed `stats` entries.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Combat {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub kills: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub melee_kills: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub stealth_kills: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub gun_kills: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub headshot_kills: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub explosion_kills: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub pipe_kills: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub human_shield_executions: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub bow_stealth_kills: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub machete_stealth_kills: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub strangle_kills: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub stalker_stealth_kills: Option<u32>,
    /// `kill-no-death-chain-max`: most kills between two deaths.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub best_kill_streak: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub current_kill_streak: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub best_headshot_streak: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub best_melee_streak: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub best_stealth_streak: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub most_kills_one_explosion: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub deaths: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub task_deaths: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub shots_fired: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub shots_hit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub headshot_hits: Option<u32>,
    /// `hit-ratio`, the game's own accuracy.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub accuracy_percent: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub reloads: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub scope_zooms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub shoulder_swaps: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub unscoped_sniper_shots: Option<u32>,
    /// `damage-taken`, in the game's health units.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000_000)))]
    pub damage_taken: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub ammo_pickups: Option<u32>,
    /// Shiv doors opened in this playthrough (the stat Steam reads for
    /// Master of Unlocking).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 13)))]
    pub shiv_doors_opened: Option<u32>,
    /// `finish-game`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub times_finished: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub time_running_seconds: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub time_in_air_seconds: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub time_standing_still_seconds: Option<u32>,
    /// `distance-running`, raw engine units.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295u32)))]
    pub distance_running: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StatEntry {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = -9_007_199_254_740_991i64, max = 9_007_199_254_740_991i64)))]
    pub value: i64,
}

/// Collectible bits split by type. Bit ranges were matched against the
/// profile's trophy counters; indices are within each type.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    /// Every bit set, all types.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 384)))]
    pub total: u32,
    /// Bits in the "examined" mask (items read in the inventory).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 384)))]
    pub examined: Option<u32>,
    /// Main story artifacts and notes: bits 0-83. The game counts 83 of
    /// them; which bit it skips is not known.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 84)))]
    pub artifacts_found: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 84), inner(range(min = 0, max = 83)))
    )]
    pub artifacts: Vec<u16>,
    /// Bits 84-113.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 30)))]
    pub firefly_pendants_found: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 30), inner(range(min = 0, max = 29)))
    )]
    pub firefly_pendants: Vec<u16>,
    /// Bits 114-125.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 12)))]
    pub training_manuals_found: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 12), inner(range(min = 0, max = 11)))
    )]
    pub training_manuals: Vec<u16>,
    /// The manuals in `training_manuals`, named.
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub training_manual_details: Vec<TrainingManual>,
    /// Bits 126-139; the 13 comics plus bit 128, which the comic counter
    /// skips.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14)))]
    pub comics_found: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 14), inner(range(min = 0, max = 13)))
    )]
    pub comics: Vec<u16>,
    /// Bits 140-144; index N is the tool for workbench level N + 1.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub workbench_tools_found: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 5), inner(range(min = 0, max = 4)))
    )]
    pub workbench_tools: Vec<u16>,
    /// Bits 145-158.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14)))]
    pub left_behind_artifacts_found: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 14), inner(range(min = 0, max = 13)))
    )]
    pub left_behind_artifacts: Vec<u16>,
    /// Bits past 158; none in any save seen.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 225), inner(range(min = 159, max = 383)))
    )]
    pub other_bits: Vec<u16>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SectionRecord {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 47)))]
    pub index: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["Prologue", "20 Years Later", "Beyond The Wall", "The Slums", "The Cargo", "Outside", "Downtown", "Museum", "The Capitol Building", "The Woods", "Safehouse", "Graveyard", "High School Escape", "Alone and Forsaken", "Hotel Lobby", "Financial District", "Escape the City", "Sewers", "Suburbs", "Hydroelectric Dam", "Ranch House", "Go Big Horns", "Science Building", "The Hunt", "Cabin Resort", "Highway Exit", "Underground Tunnel", "The Hospital", "Epilogue", "Back in a Flash", "Mallrats", "So Close", "Fun and Games", "The Enemy of My Enemy", "Escape from Liberty Gardens"])))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100_000_000)))]
    pub build_number: u32,
    /// Collectible bits set when the section started.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 384)))]
    pub collectibles_at_start: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Character {
    #[cfg_attr(feature = "schemas", schemars(range(min = -1000, max = 100_000)))]
    pub health: i64,
    /// Inventories of the timelines the save marks valid; timeline 0 is
    /// the one in play.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub inventories: Vec<Inventory>,
    /// Supplements held (`t1x-player-upgrade-supplements`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub supplements: Option<i64>,
    /// Parts held (`t1x-parts`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub parts: Option<i64>,
    /// `tool-level`: workbench tool level.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub tool_level: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub weapon_upgrades: Vec<WeaponUpgrades>,
    /// Set bits of `playerUpgrades.bits`: skills, training manual upgrades
    /// and two starting bits.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 256), inner(range(min = 0, max = 255)))
    )]
    pub skill_bits: Vec<u16>,
    /// Joel's `skill_bits` sorted by what set them (Joel only; Ellie's bits
    /// use another layout).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrades: Option<JoelUpgrades>,
    /// `playerUpgrades.manuals` when any is set (all zero in every save seen).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 16), inner(range(min = -9_007_199_254_740_991i64, max = 9_007_199_254_740_991i64))))]
    pub manual_values: Vec<i64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub melee_weapons: Vec<MeleeWeapon>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TrainingManual {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 11)))]
    pub index: u8,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["health-kit-1", "health-kit-2", "shiv-1", "shiv-2", "melee-1", "melee-2", "molotov-1", "molotov-2", "bomb-1", "bomb-2", "smoke-bomb-1", "smoke-bomb-2"])))]
    pub manual: &'static str,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["Health: Splinting", "Health: Sterilization", "Shiv: Sharpening", "Shiv: Reinforcement", "Melee: Knots", "Melee: Techniques", "Molotov: Construction", "Molotov: Deployment", "Bomb: Containment", "Bomb: Shrapnel", "Smoke: Chemistry", "Smoke: Shaping"])))]
    pub title: &'static str,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JoelUpgrades {
    /// Skill levels bought with supplements; 15 is the whole tree.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub skill_levels: u8,
    /// The skill-level bits set. Which skill each bit is, is not known.
    #[cfg_attr(feature = "schemas", schemars(length(max = 15), extend("uniqueItems" = true), extend("items" = {"enum": [0, 3, 4, 5, 6, 14, 15, 19, 20, 21, 22, 23, 26, 27, 28]})))]
    pub skill_bits: Vec<u8>,
    /// Upgrades from training manuals.
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub manual_upgrades: Vec<ManualUpgrade>,
    /// Bits 9 and 16, set when Joel first gets his backpack.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2), extend("uniqueItems" = true), extend("items" = {"enum": [9, 16]})))]
    pub starting_bits: Vec<u8>,
    /// Set bits outside the known layout; none in any save seen.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 227), inner(range(min = 0, max = 255)))
    )]
    pub other_bits: Vec<u16>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ManualUpgrade {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = [1, 2, 7, 8, 10, 11, 12, 13, 17, 18, 24, 25])))]
    pub bit: u8,
    /// The manual; `bomb-or-smoke-bomb-*` where the two cannot be told apart.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["shiv-1", "shiv-2", "health-kit-1", "health-kit-2", "molotov-1", "molotov-2", "melee-1", "melee-2", "bomb-or-smoke-bomb-1", "bomb-or-smoke-bomb-2"])))]
    pub manual: &'static str,
    /// The manual's in-game title, when the manual is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["Health: Splinting", "Health: Sterilization", "Shiv: Sharpening", "Shiv: Reinforcement", "Melee: Knots", "Melee: Techniques", "Molotov: Construction", "Molotov: Deployment"])))]
    pub title: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub timeline: u8,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub items: Vec<Item>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub item: RawId,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 100_000)))]
    pub amount: i64,
    /// Rounds in the weapon.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub loaded_ammo: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ammo: Option<RawId>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponUpgrades {
    pub weapon: RawId,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 64), inner(range(min = 0, max = 63)))
    )]
    pub upgrade_bits: Vec<u8>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MeleeWeapon {
    pub weapon: RawId,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 1000)))]
    pub health: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 1000)))]
    pub initial_health: i64,
    /// -1 when not upgraded.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 1000)))]
    pub upgrade_health: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295i64)))]
    pub upgrade_bits: i64,
}

/// The checkpoint task graph.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Tasks {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub total: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub active: u32,
    /// Sum of per-task attempt counters (checkpoint restarts included).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub attempts: u32,
    /// Tasks with more than one attempt.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub retried: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub most_attempts: u32,
    /// Completed tasks by `maxDiff`, the hardest difficulty each was done on;
    /// `none` for menu tasks that have no difficulty.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub completed_by_difficulty: Vec<DifficultyCount>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DifficultyCount {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded", "none"])))]
    pub difficulty: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub count: u32,
}

/// Invariants a game-written save keeps.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    /// Detail code agrees with the tree: same difficulty, play time within
    /// one second below, collectibles equal or one above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail_code_matches: Option<bool>,
    /// Stat `time-playing` is not above `globals.time-playing`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stat_time_within_play_time: Option<bool>,
    /// `hit-ratio` within one point of shots hit over shots fired.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accuracy_matches_shots: Option<bool>,
    /// Headshot hits not above hits, hits not above shots.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hits_within_shots: Option<bool>,
    /// Melee plus gun plus explosion kills not above total kills.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kills_within_total: Option<bool>,
    /// Current kill streak not above the best, best not above kills, best
    /// stealth streak not above stealth kills, stealth kills not above
    /// melee kills.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub streaks_consistent: Option<bool>,
    /// No collectible bit outside the known ranges.
    pub collectible_bits_known: bool,
    /// Section build numbers never go down in play order and none is newer
    /// than the save's own build.
    pub section_builds_ordered: bool,
    /// Section records run from 0 without gaps and their collectible counts
    /// never go down or pass the current total.
    pub section_records_consistent: bool,
    /// The profile in the same snapshot holds every collectible bit and
    /// trophy of this save and at least its kills. Absent without a profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matches_profile: Option<bool>,
    /// Joel's training manual upgrades are exactly the manuals found.
    /// Absent in Left Behind, New Game+ and chapter select, where no save
    /// confirms the rule.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manual_upgrades_match_manuals: Option<bool>,
    /// `checkpoint.a11yCheatsUsed`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295i64)))]
    pub accessibility_cheats_used: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    pub integrity: Integrity,
    /// `patch-number`: the last game patch that wrote the profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub patch_number: Option<i64>,
    /// `game-completed` bit mask: difficulties the main story was finished on.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6), extend("uniqueItems" = true), extend("items" = {"enum": ["very_light", "light", "moderate", "hard", "survivor", "grounded"]})))]
    pub main_story_completed_on: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 6), extend("uniqueItems" = true), extend("items" = {"enum": ["very_light", "light", "moderate", "hard", "survivor", "grounded"]})))]
    pub left_behind_completed_on: Vec<&'static str>,
    pub new_game_plus_completed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub furthest_task: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub furthest_task_left_behind: Option<String>,
    /// `treasures`: every collectible ever picked up, over all saves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collectibles: Option<Collectibles>,
    pub counters: ProfileCounters,
    /// Shiv doors opened, 1-13 (`shiv-doors-found` bits).
    #[cfg_attr(feature = "schemas", schemars(length(max = 13), extend("uniqueItems" = true), inner(range(min = 1, max = 13))))]
    pub shiv_doors: Vec<u16>,
    /// Safes opened (`safes-found` bits, from 0; the game has 4 safes).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4), extend("uniqueItems" = true), inner(range(min = 0, max = 3))))]
    pub safes: Vec<u16>,
    /// Workbenches found (`workbenches-found` bits 1-11; the game has 11).
    #[cfg_attr(feature = "schemas", schemars(length(max = 11), extend("uniqueItems" = true), inner(range(min = 1, max = 11))))]
    pub workbenches: Vec<u16>,
    /// Optional conversations heard (`optional-convos-found-1..3` bits).
    #[cfg_attr(feature = "schemas", schemars(length(max = 96), extend("uniqueItems" = true), inner(range(min = 0, max = 95))))]
    pub optional_conversations: Vec<u16>,
    /// `jokes-found` bits.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32), extend("uniqueItems" = true), inner(range(min = 0, max = 31))))]
    pub jokes: Vec<u16>,
    /// `joke-section-N` flags set.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8), extend("uniqueItems" = true), inner(range(min = 1, max = 8))))]
    pub joke_sections: Vec<u8>,
    /// `trophy-craft-everything` bits: which of the 6 craftable item types
    /// were crafted.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6), extend("uniqueItems" = true), inner(range(min = 0, max = 5))))]
    pub items_crafted: Vec<u16>,
    pub skill_tree_complete: bool,
    pub all_guns_found: bool,
    pub first_weapon_upgrade: bool,
    pub all_guns_fully_upgraded: bool,
    /// Profile stats Steam reads for achievement progress.
    #[cfg_attr(feature = "schemas", schemars(length(max = 26)))]
    pub steam_stats: Vec<SteamStat>,
    /// `npTrophies`: trophies earned.
    #[cfg_attr(feature = "schemas", schemars(length(max = 29), extend("uniqueItems" = true), extend("items" = {"enum": ["it_cant_be_for_nothing", "no_matter_what", "dont_go", "look_for_the_light", "endure_and_survive", "chronicles", "getting_to_know_you", "thats_all_i_got", "something_to_fight_for", "combat_ready", "master_of_unlocking", "prepared_for_the_worst", "sticky_fingers", "sharpest_tool_in_the_shed", "build_em_up_break_em_down", "fallen_firefly", "self_help", "savage_starlight_fan", "geared_up", "in_memoriam", "lights_out", "waterlogged", "left_hanging", "whos_a_good_boy", "nobodys_perfect", "brick_master", "angel_knives", "skillz", "live_bait"]})))]
    pub achievements: Vec<&'static str>,
    /// `npLocalTrophies`: trophies the game has recorded locally.
    #[cfg_attr(feature = "schemas", schemars(length(max = 29), extend("uniqueItems" = true), extend("items" = {"enum": ["it_cant_be_for_nothing", "no_matter_what", "dont_go", "look_for_the_light", "endure_and_survive", "chronicles", "getting_to_know_you", "thats_all_i_got", "something_to_fight_for", "combat_ready", "master_of_unlocking", "prepared_for_the_worst", "sticky_fingers", "sharpest_tool_in_the_shed", "build_em_up_break_em_down", "fallen_firefly", "self_help", "savage_starlight_fan", "geared_up", "in_memoriam", "lights_out", "waterlogged", "left_hanging", "whos_a_good_boy", "nobodys_perfect", "brick_master", "angel_knives", "skillz", "live_bait"]})))]
    pub local_achievements: Vec<&'static str>,
    pub unlocks: Unlocks,
    /// Every non-zero profile stat, named where we know the name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub stats: Vec<StatEntry>,
}

/// Lifetime counters from the profile's `stats` map.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProfileCounters {
    /// `trophy-artifacts-found`: main and Left Behind artifacts, of 97.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 97)))]
    pub artifacts: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 30)))]
    pub firefly_pendants: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 13)))]
    pub comics: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 12)))]
    pub training_manuals: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub workbench_tools: Option<u32>,
    /// `trophy-collectibles-found`: all types together.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 157)))]
    pub collectibles: Option<u32>,
    /// `kill-total-profile`: kills over every save.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub kills: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub games_finished: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub grounded_finished: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub permadeath_finished: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SteamStat {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["all_trophies", "finish_main_story", "finish_left_behind", "firefly_pendants", "comics", "artifacts", "optional_conversations", "jokes", "training_manuals", "weapon_fully_upgraded", "shiv_doors", "workbenches", "safes", "workbench_tools", "melee_upgraded_and_broken", "items_crafted", "franks_note", "spotlight_generator", "sewer_ride", "ellie_left_hanging", "pet_buckley", "arcade_game", "brick_contest", "black_fang", "water_gun_fight", "live_bait"])))]
    pub id: &'static str,
    /// Steam's stat API name: the hex string id of the profile stat.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub api_name: String,
    /// Not clamped: some counters pass the Steam maximum.
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648i64, max = 2_147_483_647i64)))]
    pub value: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100)))]
    pub steam_max: i64,
}

/// Extras unlocked with points. Lists are set bit indices of each mask.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Unlocks {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub points_spent: Option<i64>,
    pub bonus_points_refunded: bool,
    pub dlc_bonuses_enabled: bool,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 64), inner(range(min = 0, max = 63)))
    )]
    pub gameplay_modifiers: Vec<u16>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 64), inner(range(min = 0, max = 63)))
    )]
    pub weapons: Vec<u16>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 128), inner(range(min = 0, max = 127)))
    )]
    pub skins: Vec<u16>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 128), inner(range(min = 0, max = 127)))
    )]
    pub concept_art: Vec<u16>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 256), inner(range(min = 0, max = 255)))
    )]
    pub gallery_characters: Vec<u16>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 128), inner(range(min = 0, max = 127)))
    )]
    pub camera_filters: Vec<u16>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 64), inner(range(min = 0, max = 63)))
    )]
    pub podcast_docs: Vec<u16>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AchievementFile {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["goldberg", "codex", "rune", "other"])))]
    pub source: &'static str,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(min = 1, max = 128), inner(length(min = 1, max = 512)))
    )]
    pub files: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 29)))]
    pub achievements: Vec<EarnedAchievement>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 26)))]
    pub stats: Vec<SteamStatValue>,
    /// Entries whose name is not in the game's Steam schema.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub unknown_entries: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EarnedAchievement {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["it_cant_be_for_nothing", "no_matter_what", "dont_go", "look_for_the_light", "endure_and_survive", "chronicles", "getting_to_know_you", "thats_all_i_got", "something_to_fight_for", "combat_ready", "master_of_unlocking", "prepared_for_the_worst", "sticky_fingers", "sharpest_tool_in_the_shed", "build_em_up_break_em_down", "fallen_firefly", "self_help", "savage_starlight_fan", "geared_up", "in_memoriam", "lights_out", "waterlogged", "left_hanging", "whos_a_good_boy", "nobodys_perfect", "brick_master", "angel_knives", "skillz", "live_bait"])))]
    pub id: &'static str,
    pub earned: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub earned_at_ms: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SteamStatValue {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["all_trophies", "finish_main_story", "finish_left_behind", "firefly_pendants", "comics", "artifacts", "optional_conversations", "jokes", "training_manuals", "weapon_fully_upgraded", "shiv_doors", "workbenches", "safes", "workbench_tools", "melee_upgraded_and_broken", "items_crafted", "franks_note", "spotlight_generator", "sewer_ride", "ellie_left_hanging", "pet_buckley", "arcade_game", "brick_contest", "black_fang", "water_gun_fight", "live_bait"])))]
    pub id: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648i64, max = 2_147_483_647i64)))]
    pub value: i64,
}

/// `screeninfo.cfg`, the PC display options.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ScreenSettings {
    /// `DeviceLastVersionPlayed`: game patch number.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub last_version_played: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub window_mode: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32_768)))]
    pub width: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32_768)))]
    pub height: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub graphics_preset: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub scaling_mode: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub frame_generation_mode: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 4.0)))]
    pub render_scale: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub framerate_cap: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hdr_enabled: Option<bool>,
}

// ------------------------------------------------------------------- parse

fn parse(files: &[SaveFile]) -> Option<Json> {
    // Newest copy per relative path, then group the save folders.
    let mut newest: BTreeMap<&str, &SaveFile> = BTreeMap::new();
    for file in files {
        let entry = newest.entry(file.relative_path.as_str()).or_insert(file);
        if file.modified_at_ms > entry.modified_at_ms {
            *entry = file;
        }
    }
    let mut folders: BTreeMap<String, (Option<&SaveFile>, Option<&SaveFile>)> = BTreeMap::new();
    let mut screen = None;
    let mut emulator: Vec<&SaveFile> = Vec::new();
    for file in newest.values().copied() {
        let name = file.file_name();
        let folder = file.parent_dir().rsplit('/').next().unwrap_or_default();
        if emulator_source(file).is_some() {
            if emulator.len() < MAX_EMULATOR_FILES {
                emulator.push(file);
            }
        } else if name.eq_ignore_ascii_case("screeninfo.cfg") {
            screen = Some(file);
        } else if folder_kind(folder).is_some() {
            let entry = folders.entry(folder.to_ascii_uppercase()).or_default();
            if name == "USR-DATA" {
                entry.0 = Some(file);
            } else if name.eq_ignore_ascii_case("params.json") {
                entry.1 = Some(file);
            }
        }
    }

    let names = StatNames::new();
    let mut profile = None;
    let mut slots = Vec::new();
    for (folder, (data, params)) in &folders {
        let Some(data) = data else { continue };
        let Some(kind) = folder_kind(folder) else {
            continue;
        };
        if kind == FolderKind::Profile {
            if profile.is_none() {
                profile = read_profile(data, *params, &names);
            }
        } else if slots.len() < MAX_SLOTS
            && let Some(slot) = read_slot(folder, kind, data, *params, &names)
        {
            slots.push(slot);
        }
    }
    if let Some(profile) = &profile {
        for slot in &mut slots {
            slot.checks.matches_profile = Some(matches_profile(slot, profile));
        }
    }
    slots.sort_by_key(|slot| {
        (
            slot.story != "main",
            slot.kind != "autosave",
            slot.manual_slot,
        )
    });

    let achievement_files = read_emulator_files(&emulator);
    let screen_settings = screen.and_then(read_screen_settings);
    if profile.is_none() && slots.is_empty() && achievement_files.is_empty() {
        return None;
    }
    serde_json::to_value(Document {
        profile,
        slots,
        achievement_files,
        screen_settings,
    })
    .ok()
}

/// Collectible bits back on the one 0-383 scale.
fn collectible_bits(collectibles: &Collectibles) -> Vec<u16> {
    let groups: [(&Vec<u16>, u16); 6] = [
        (&collectibles.artifacts, 0),
        (&collectibles.firefly_pendants, 84),
        (&collectibles.training_manuals, 114),
        (&collectibles.comics, 126),
        (&collectibles.workbench_tools, 140),
        (&collectibles.left_behind_artifacts, 145),
    ];
    let mut bits: Vec<u16> = groups
        .iter()
        .flat_map(|(list, start)| list.iter().map(move |index| index.saturating_add(*start)))
        .collect();
    bits.extend(collectibles.other_bits.iter().copied());
    bits
}

/// The profile only ever gains: every slot's collectibles and trophies are
/// in it, and its lifetime kill count is at least the slot's.
fn matches_profile(slot: &Slot, profile: &Profile) -> bool {
    let bits_ok = match (&slot.collectibles, &profile.collectibles) {
        (Some(slot_bits), Some(profile_bits)) => {
            let known = collectible_bits(profile_bits);
            collectible_bits(slot_bits)
                .iter()
                .all(|bit| known.contains(bit))
        }
        (Some(slot_bits), None) => slot_bits.total == 0,
        _ => true,
    };
    let trophies_ok = slot
        .achievements
        .iter()
        .all(|id| profile.achievements.contains(id) || profile.local_achievements.contains(id));
    let kills_ok = match (slot.combat.kills, profile.counters.kills) {
        (Some(slot_kills), Some(profile_kills)) => slot_kills <= profile_kills,
        _ => true,
    };
    bits_ok && trophies_ok && kills_ok
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FolderKind {
    Profile,
    Autosave,
    Manual(u8),
}

/// `SAVEFILE` + story digit + `A`, `P` or a manual slot number.
fn folder_kind(folder: &str) -> Option<FolderKind> {
    let rest = folder
        .get(..8)
        .filter(|prefix| prefix.eq_ignore_ascii_case("SAVEFILE"))
        .and_then(|_| folder.get(8..))?;
    let mut chars = rest.chars();
    chars.next().filter(char::is_ascii_digit)?;
    let suffix = chars.as_str();
    match suffix {
        "A" | "a" => Some(FolderKind::Autosave),
        "P" | "p" => Some(FolderKind::Profile),
        _ if (1..=2).contains(&suffix.len()) && suffix.bytes().all(|b| b.is_ascii_digit()) => {
            suffix.parse::<u8>().ok().map(FolderKind::Manual)
        }
        _ => None,
    }
}

fn read_bytes(file: &SaveFile, limit: u64) -> Option<Vec<u8>> {
    if file.size > limit {
        return None;
    }
    let bytes = file.read_prefix(limit + 1).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn read_params_detail(file: &SaveFile) -> Option<String> {
    let bytes = read_bytes(file, MAX_SMALL_FILE_BYTES)?;
    let json: Json = serde_json::from_slice(crate::bytes::strip_bom(&bytes)).ok()?;
    json.get("detail")?.as_str().map(str::to_owned)
}

fn integrity(container: &nd_save::Container, params: Option<&SaveFile>) -> Integrity {
    Integrity {
        checksum_valid: container.checksum_valid(),
        stored_crc32c: container.stored_crc,
        computed_crc32c: container.computed_crc,
        length_valid: container.length_valid,
        trailer_bytes: u32::try_from(container.trailer_len).unwrap_or(u32::MAX),
        params_detail_matches: params
            .and_then(read_params_detail)
            .map(|detail| detail == container.detail),
    }
}

// --------------------------------------------------------------- tree reads

fn get<'a>(map: &Map<'a>, key: &str) -> Option<Value<'a>> {
    map.get(sid(key))
}

fn int(map: &Map, key: &str) -> Option<i64> {
    get(map, key)?.as_i64()
}

fn raw(map: &Map, key: &str) -> Option<u64> {
    get(map, key)?.as_u64()
}

fn flag(map: &Map, key: &str) -> bool {
    get(map, key)
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

fn child<'a>(map: &Map<'a>, key: &str) -> Option<Map<'a>> {
    get(map, key)?.as_map()
}

fn list<'a>(map: &Map<'a>, key: &str) -> Option<Array<'a>> {
    get(map, key)?.as_array()
}

/// A list element that is a small map.
fn record(value: Value) -> Option<Map> {
    value.as_map().filter(|map| map.len() <= MAX_RECORD_KEYS)
}

fn hex(id: u64) -> String {
    format!("{id:016x}")
}

fn raw_id(id: u64, name: Option<&'static str>) -> RawId {
    RawId { id: hex(id), name }
}

fn item_id(id: u64) -> RawId {
    raw_id(id, tables::item_name(id))
}

/// Milliseconds to whole seconds, clamped to the schema's sanity bound.
fn seconds(ms: i64) -> u32 {
    u32::try_from((ms.max(0) / 1000).min(100_000_000)).unwrap_or(0)
}

fn small(value: i64) -> Option<u32> {
    u32::try_from(value).ok()
}

fn bit_indices(words: impl Iterator<Item = u64>, limit: usize) -> Vec<u16> {
    let mut out = Vec::new();
    for (word_index, word) in words.enumerate() {
        for bit in 0..64 {
            let index = word_index * 64 + bit;
            if index >= limit {
                return out;
            }
            if word >> bit & 1 == 1 {
                out.push(u16::try_from(index).unwrap_or(u16::MAX));
            }
        }
    }
    out
}

fn words(array: Option<Array>, limit: usize) -> Vec<u64> {
    array
        .map(|array| array.iter(limit).filter_map(|v| v.as_u64()).collect())
        .unwrap_or_default()
}

fn achievements_from(words: &[u64]) -> Vec<&'static str> {
    bit_indices(words.iter().copied(), 64)
        .into_iter()
        .filter_map(|bit| tables::achievement_id(usize::from(bit)))
        .collect()
}

fn scale_name(value: i64) -> Option<&'static str> {
    usize::try_from(value)
        .ok()
        .and_then(|index| tables::DIFFICULTY_SCALE.get(index).copied())
}

// -------------------------------------------------------------------- slots

fn read_slot(
    folder: &str,
    kind: FolderKind,
    data: &SaveFile,
    params: Option<&SaveFile>,
    names: &StatNames,
) -> Option<Slot> {
    let bytes = read_bytes(data, MAX_SAVE_BYTES)?;
    let container = nd_save::read(&bytes)?;
    let root = container.tree.root()?;
    let globals = child(&root, "globals")?;
    let checkpoint = child(&root, "checkpoint")?;
    let settings = child(&root, "settings");

    let create_type = int(&root, "createType").unwrap_or(0);
    let story_digit = folder.as_bytes().get(8).copied();
    let story_index =
        int(&globals, "story-index").unwrap_or(if story_digit == Some(b'5') { 1 } else { 0 });
    let left_behind = story_index == 1;
    let detail_code = parse_detail_code(&container.detail);

    let stats = read_stat_table(&checkpoint, names);
    let stat = |name: &str| stats.values.get(&sid(name)).copied();
    let play_ms = int(&globals, "time-playing").unwrap_or(0).max(0);

    let gameplay = child(&checkpoint, "gameplay").or_else(|| child(&checkpoint, "gameplayEnc"));
    let found_words = words(
        gameplay.and_then(|g| list(&g, "treasuresFound")),
        MAX_TREASURE_WORDS,
    );
    let examined_words = words(
        gameplay.and_then(|g| list(&g, "treasuresExamined")),
        MAX_TREASURE_WORDS,
    );
    let collectibles = gameplay.map(|_| {
        let bits = bit_indices(found_words.iter().copied(), MAX_TREASURE_FLAGS);
        let examined = bit_indices(examined_words.iter().copied(), MAX_TREASURE_FLAGS);
        collectibles_from(&bits, Some(examined.len()))
    });

    let progress = read_progress(&globals, &checkpoint, left_behind);
    let sections = read_sections(&checkpoint, left_behind);
    let stat_by_id = |id: u64| stats.values.get(&id).copied();
    let combat = read_combat(&stat, &stat_by_id);
    let build = int(&checkpoint, "buildNumber").filter(|&build| build > 0);
    let joel = gameplay
        .and_then(|g| child(&g, "joel"))
        .map(|c| read_character(&c, true));
    let ellie = gameplay
        .and_then(|g| child(&g, "ellie"))
        .map(|c| read_character(&c, false))
        .filter(|c| !c.inventories.is_empty() || !c.weapon_upgrades.is_empty());
    let plain_run =
        !left_behind && !flag(&globals, "ng-plus-mode") && !flag(&globals, "is-chapter-select");
    let checks = Checks {
        detail_code_matches: detail_code.as_ref().map(|code| {
            let bits = collectibles.as_ref().map_or(0, |c| c.total);
            let play = i64::from(code.play_time_seconds) - play_ms / 1000;
            let found = i64::from(code.collectibles) - i64::from(bits);
            i64::from(code.difficulty) == int(&globals, "game-difficulty").unwrap_or(-1)
                && (-1..=0).contains(&play)
                && (0..=1).contains(&found)
        }),
        stat_time_within_play_time: stat("time-playing").map(|time| time <= play_ms + 1000),
        accuracy_matches_shots: match (stat("hit-ratio"), stat("shots-hit"), stat("shots-fired")) {
            (Some(ratio), Some(hit), Some(fired)) if fired > 0 => {
                Some((ratio - hit.saturating_mul(100) / fired).abs() <= 1)
            }
            _ => None,
        },
        hits_within_shots: match (
            stat("shots-hit-headshot"),
            stat("shots-hit"),
            stat("shots-fired"),
        ) {
            (Some(head), Some(hit), Some(fired)) => Some(head <= hit && hit <= fired),
            _ => None,
        },
        kills_within_total: stat("kill-total").map(|total| {
            ["kill-melee", "kill-gun-combat", "kill-explosion"]
                .iter()
                .filter_map(|name| stat(name))
                .fold(0i64, i64::saturating_add)
                <= total
        }),
        streaks_consistent: stat("kill-total").map(|total| {
            let get = |name: &str| stat(name).unwrap_or(0);
            get("kill-no-death-chain") <= get("kill-no-death-chain-max")
                && get("kill-no-death-chain-max") <= total
                && get("kill-melee-stealth-chain-max") <= get("kill-melee-stealth")
                && get("kill-melee-stealth") <= get("kill-melee")
        }),
        collectible_bits_known: collectibles
            .as_ref()
            .is_none_or(|c| c.other_bits.is_empty()),
        section_builds_ordered: sections
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a.build_number <= b.build_number))
            && sections
                .iter()
                .all(|section| build.is_none_or(|build| i64::from(section.build_number) <= build)),
        section_records_consistent: sections
            .iter()
            .enumerate()
            .all(|(index, section)| usize::from(section.index) == index)
            && sections.windows(2).all(
                |pair| matches!(pair, [a, b] if a.collectibles_at_start <= b.collectibles_at_start),
            )
            && sections.iter().all(|section| {
                section.collectibles_at_start <= collectibles.as_ref().map_or(0, |c| c.total)
            }),
        matches_profile: None,
        manual_upgrades_match_manuals: match (&joel, &collectibles) {
            (Some(joel), Some(collectibles)) if plain_run => joel
                .upgrades
                .as_ref()
                .map(|upgrades| manuals_match(upgrades, collectibles)),
            _ => None,
        },
        accessibility_cheats_used: int(&checkpoint, "a11yCheatsUsed").unwrap_or(0).max(0),
    };

    Some(Slot {
        folder: folder.to_owned(),
        file: data.relative_path.clone(),
        file_modified_at_ms: data.modified_at_ms,
        kind: if kind == FolderKind::Autosave {
            "autosave"
        } else {
            "manual"
        },
        manual_slot: match kind {
            FolderKind::Manual(number) => number.checked_add(1),
            _ => None,
        },
        backup: create_type == 5,
        story: if left_behind { "left_behind" } else { "main" },
        create_type: create_type.clamp(0, 255),
        build_number: build.and_then(|b| u32::try_from(b).ok()),
        header: Header {
            subtitle: clip(&container.subtitle, 256),
            icon: clip(&container.icon, 128),
            detail_code,
            format: container.format,
        },
        integrity: integrity(&container, params),
        progress,
        difficulty: read_difficulty(&globals),
        play_time_seconds: seconds(play_ms),
        speedrun: Speedrun {
            enabled: flag(&globals, "speed-run-toggle"),
            section_time_seconds: seconds(int(&globals, "time-playing-sr-chapter").unwrap_or(0)),
            used_modifiers: flag(&globals, "speed-run-used-mods"),
            reliable: flag(&globals, "speed-run-is-reliable"),
        },
        permadeath: Permadeath {
            mode: settings
                .and_then(|s| int(&s, "permadeath-toggle"))
                .unwrap_or(0)
                .clamp(0, 15),
            life_count: settings
                .and_then(|s| int(&s, "permadeath-life-count"))
                .unwrap_or(0)
                .clamp(0, 1000),
            time_lost_seconds: seconds(int(&globals, "permadeath-time-lost").unwrap_or(0)),
        },
        new_game_plus: flag(&globals, "ng-plus-mode"),
        bonuses: Bonuses {
            preorder: flag(&globals, "preorder-bonus"),
            deluxe_edition: flag(&globals, "deluxe-edition-bonus"),
        },
        combat,
        optional_conversations: stats.conversations.clone(),
        left_behind_conversations: stats.left_behind_conversations.clone(),
        collectibles,
        sections,
        joel,
        ellie,
        tasks: child(&checkpoint, "tasks").map(|t| read_tasks(&t)),
        achievements: achievements_from(&words(list(&root, "trophies"), 2)),
        assists_enabled: settings.map(|s| read_assists(&s)).unwrap_or_default(),
        stats: stats.entries,
        checks,
    })
}

fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn parse_detail_code(detail: &str) -> Option<DetailCode> {
    let start = detail.rfind('[')?;
    let code = detail.get(start + 1..start + 25)?;
    if detail.get(start + 25..start + 26) != Some("]")
        || !code.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let byte = |index: usize| {
        code.get(index * 2..index * 2 + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
    };
    let flags = u16::from_be_bytes([byte(4)?, byte(5)?]);
    Some(DetailCode {
        raw: code.to_ascii_uppercase(),
        difficulty: byte(0)?,
        section: byte(1)?,
        chapter: byte(2)?,
        marker: byte(3)?,
        flags,
        completed_game_autosave: flags & 0x0004 != 0,
        backup: flags & 0x0008 != 0,
        collectibles: u16::from_be_bytes([byte(6)?, byte(7)?]).min(384),
        play_time_seconds: u32::from_be_bytes([byte(8)?, byte(9)?, byte(10)?, byte(11)?])
            .min(100_000_000),
    })
}

fn read_progress(globals: &Map, checkpoint: &Map, left_behind: bool) -> Progress {
    let index = int(globals, "cur-chapter-index").unwrap_or(0);
    let end = if left_behind {
        LEFT_BEHIND_SECTIONS
    } else {
        MAIN_SECTIONS
    };
    let index = u8::try_from(index.clamp(0, i64::from(end))).unwrap_or(0);
    let (section, chapter_index) = section_info(index, left_behind);
    let start = int(globals, "create-chapter-index")
        .filter(|&value| value != NO_INDEX && (0..i64::from(MAIN_SECTIONS)).contains(&value))
        .and_then(|value| u8::try_from(value).ok());
    let completion = |key: &str| int(checkpoint, key).and_then(scale_name);
    Progress {
        section_index: index,
        section,
        chapter_index,
        chapter: chapter_index.and_then(|c| tables::CHAPTERS.get(usize::from(c)).copied()),
        completed: index == end,
        start_section_index: start,
        chapter_select: flag(globals, "is-chapter-select"),
        current_task: raw(globals, "task-subnode-fullname")
            .filter(|&id| id != 0)
            .map(hex),
        main_story_completed_on: completion("game-completed"),
        left_behind_completed_on: completion("spdlc1-completed"),
    }
}

fn section_info(index: u8, left_behind: bool) -> (Option<&'static str>, Option<u8>) {
    if left_behind {
        let name = tables::LEFT_BEHIND_SECTIONS
            .get(usize::from(index))
            .copied();
        (name, None)
    } else {
        match tables::SECTIONS.get(usize::from(index)) {
            Some((chapter, name)) => (Some(name), Some(*chapter)),
            None => (None, None),
        }
    }
}

fn read_difficulty(globals: &Map) -> Difficulty {
    let axis = |key: &str| int(globals, key).and_then(scale_name);
    let axes = match (
        axis("player-game-difficulty"),
        axis("enemies-game-difficulty"),
        axis("allies-game-difficulty"),
        axis("stealth-game-difficulty"),
        axis("resources-game-difficulty"),
    ) {
        (Some(player), Some(enemies), Some(allies), Some(stealth), Some(resources)) => {
            let all = [player, enemies, allies, stealth, resources];
            Some(DifficultyAxes {
                player,
                enemies,
                allies,
                stealth,
                resources,
                mixed: all.iter().any(|&axis| axis != player),
            })
        }
        _ => None,
    };
    let number = int(globals, "game-difficulty").unwrap_or(0);
    Difficulty {
        id: raw(globals, "game-difficulty-v2")
            .and_then(tables::difficulty_name)
            .or(match number {
                0 => Some("very_light"),
                1 => Some("light"),
                2 => Some("moderate"),
                3 => Some("hard"),
                6 => Some("grounded"),
                _ => None,
            })
            .filter(|id| tables::DIFFICULTY_IDS.contains(id)),
        raw: number.clamp(0, 15),
        axes,
        change_prompts: int(globals, "asked-difficulty-change-count")
            .and_then(small)
            .unwrap_or(0)
            .min(100_000),
    }
}

struct StatTable {
    values: HashMap<u64, i64>,
    entries: Vec<StatEntry>,
    conversations: Vec<u8>,
    left_behind_conversations: Vec<u8>,
}

/// `checkpoint.stats.statInfo`: a hash table of `{statId, value}` buckets.
fn read_stat_table(checkpoint: &Map, names: &StatNames) -> StatTable {
    let mut table = StatTable {
        values: HashMap::new(),
        entries: Vec::new(),
        conversations: Vec::new(),
        left_behind_conversations: Vec::new(),
    };
    let Some(info) = child(checkpoint, "stats")
        .or_else(|| child(checkpoint, "statsEnc"))
        .and_then(|stats| list(&stats, "statInfo"))
    else {
        return table;
    };
    for bucket in info.iter(MAX_STATS) {
        let Some(bucket) = record(bucket) else {
            continue;
        };
        let (Some(id), Some(value)) = (raw(&bucket, "statId"), int(&bucket, "value")) else {
            continue;
        };
        if id == 0 || table.values.contains_key(&id) {
            continue;
        }
        table.values.insert(id, value);
        if value == 0 {
            continue;
        }
        if let Some((left_behind, number)) = names.conversation(id)
            && value > 0
        {
            if left_behind {
                table.left_behind_conversations.push(number);
            } else {
                table.conversations.push(number);
            }
        }
        table.entries.push(StatEntry {
            id: hex(id),
            name: stat_name(names, id),
            value: value.clamp(-9_007_199_254_740_991, 9_007_199_254_740_991),
        });
    }
    table.entries.sort_by(|a, b| {
        (a.name.is_none(), &a.name, &a.id).cmp(&(b.name.is_none(), &b.name, &b.id))
    });
    table.conversations.sort_unstable();
    table.left_behind_conversations.sort_unstable();
    table
}

/// The stat's engine name, else `steam:<id>` for a Steam stat.
fn stat_name(names: &StatNames, id: u64) -> Option<String> {
    names
        .name(id)
        .map(str::to_owned)
        .or_else(|| tables::steam_stat(id).map(|(name, _)| format!("steam:{name}")))
}

fn read_combat(
    stat: &impl Fn(&str) -> Option<i64>,
    stat_by_id: &impl Fn(u64) -> Option<i64>,
) -> Combat {
    let count = |name: &str, max: i64| {
        stat(name)
            .filter(|v| *v >= 0)
            .map(|v| small(v.min(max)).unwrap_or(0))
    };
    let time = |name: &str| stat(name).map(seconds);
    Combat {
        kills: count("kill-total", 1_000_000),
        melee_kills: count("kill-melee", 1_000_000),
        stealth_kills: count("kill-melee-stealth", 1_000_000),
        gun_kills: count("kill-gun-combat", 1_000_000),
        headshot_kills: count("kill-headshot", 1_000_000),
        explosion_kills: count("kill-explosion", 1_000_000),
        pipe_kills: count("kill-pipe", 1_000_000),
        human_shield_executions: count("kill-human-shield-execute", 1_000_000),
        bow_stealth_kills: count("kill-bow-stealth", 1_000_000),
        machete_stealth_kills: count("kill-machete-stealth", 1_000_000),
        strangle_kills: count("kill-melee-strangle", 1_000_000),
        stalker_stealth_kills: count("kill-stealth-stalker", 1_000_000),
        best_kill_streak: count("kill-no-death-chain-max", 1_000_000),
        current_kill_streak: count("kill-no-death-chain", 1_000_000),
        best_headshot_streak: count("kill-headshot-max-chain", 1_000_000),
        best_melee_streak: count("kill-melee-chain-max", 1_000_000),
        best_stealth_streak: count("kill-melee-stealth-chain-max", 1_000_000),
        most_kills_one_explosion: count("kill-explosion-max-at-once", 1000),
        deaths: count("death-count", 1_000_000),
        task_deaths: count("task-death-count", 1_000_000),
        shots_fired: count("shots-fired", 100_000_000),
        shots_hit: count("shots-hit", 100_000_000),
        headshot_hits: count("shots-hit-headshot", 100_000_000),
        accuracy_percent: count("hit-ratio", 100),
        reloads: count("reload-count", 100_000_000),
        scope_zooms: count("zoom-count", 100_000_000),
        shoulder_swaps: count("gun-side-switch-count", 100_000_000),
        unscoped_sniper_shots: count("unzoomed-sniper-shots", 100_000_000),
        damage_taken: count("damage-taken", 1_000_000_000),
        ammo_pickups: count("pickup-ammo-count", 100_000_000),
        shiv_doors_opened: stat_by_id(tables::SHIV_DOORS_STAT)
            .map(|v| v.clamp(0, 13))
            .and_then(small),
        times_finished: count("finish-game", 10_000),
        time_running_seconds: time("time-running"),
        time_in_air_seconds: time("time-in-air"),
        time_standing_still_seconds: time("time-standing-still"),
        distance_running: count("distance-running", 4_294_967_295),
    }
}

fn collectibles_from(bits: &[u16], examined: Option<usize>) -> Collectibles {
    let group = |start: u16, end: u16| -> Vec<u16> {
        bits.iter()
            .filter(|&&bit| (start..=end).contains(&bit))
            .map(|&bit| bit - start)
            .collect()
    };
    let artifacts = group(0, 83);
    let pendants = group(84, 113);
    let manuals = group(114, 125);
    let comics = group(126, 139);
    let tools = group(140, 144);
    let left_behind = group(145, 158);
    let len = |list: &Vec<u16>| u32::try_from(list.len()).unwrap_or(0);
    Collectibles {
        total: u32::try_from(bits.len()).unwrap_or(0),
        examined: examined.and_then(|n| u32::try_from(n).ok()),
        artifacts_found: len(&artifacts),
        artifacts,
        firefly_pendants_found: len(&pendants),
        firefly_pendants: pendants,
        training_manuals_found: len(&manuals),
        training_manual_details: manuals
            .iter()
            .filter_map(|&index| {
                let (manual, title) = tables::TRAINING_MANUALS.get(usize::from(index))?;
                Some(TrainingManual {
                    index: u8::try_from(index).ok()?,
                    manual,
                    title,
                })
            })
            .collect(),
        training_manuals: manuals,
        comics_found: len(&comics),
        comics,
        workbench_tools_found: len(&tools),
        workbench_tools: tools,
        left_behind_artifacts_found: len(&left_behind),
        left_behind_artifacts: left_behind,
        other_bits: bits.iter().copied().filter(|&bit| bit > 158).collect(),
    }
}

/// `checkpoint.chapter`: per-section arrays; a non-zero build number marks a
/// section the player reached.
fn read_sections(checkpoint: &Map, left_behind: bool) -> Vec<SectionRecord> {
    let Some(chapter) = child(checkpoint, "chapter") else {
        return Vec::new();
    };
    let count = int(&chapter, "numChapters")
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0)
        .min(MAX_SECTION_RECORDS);
    let builds = list(&chapter, "buildNumbers");
    let found = list(&chapter, "treasures-found");
    let mut out = Vec::new();
    for index in 0..count {
        let Some(build) = builds
            .and_then(|b| b.get(index))
            .and_then(|v| v.as_i64())
            .and_then(|b| u32::try_from(b).ok())
            .filter(|&b| (1..=100_000_000).contains(&b))
        else {
            continue;
        };
        let bits = found
            .and_then(|f| f.get(index))
            .and_then(|v| v.as_array())
            .map(|words| {
                words
                    .iter(MAX_TREASURE_WORDS)
                    .filter_map(|w| w.as_u64())
                    .map(u64::count_ones)
                    .sum::<u32>()
            })
            .unwrap_or(0);
        let index = u8::try_from(index).unwrap_or(0);
        out.push(SectionRecord {
            index,
            name: section_info(index, left_behind).0,
            build_number: build,
            collectibles_at_start: bits.min(384),
        });
    }
    out
}

fn read_character(character: &Map, joel: bool) -> Character {
    let valid: Vec<bool> = list(character, "perTimelineValid")
        .map(|a| {
            a.iter(MAX_TIMELINES)
                .map(|v| v.as_bool().unwrap_or(false))
                .collect()
        })
        .unwrap_or_default();
    let mut inventories = Vec::new();
    if let Some(timelines) = list(character, "invChk") {
        for (timeline, inventory) in timelines.iter(MAX_TIMELINES).enumerate() {
            if !valid.get(timeline).copied().unwrap_or(false) {
                continue;
            }
            let items = inventory
                .as_map()
                .and_then(|m| list(&m, "items"))
                .map(read_items)
                .unwrap_or_default();
            if !items.is_empty() {
                inventories.push(Inventory {
                    timeline: u8::try_from(timeline).unwrap_or(0),
                    items,
                });
            }
        }
    }
    let held = |name: &str| {
        let id = sid(name);
        inventories
            .first()
            .filter(|inventory| inventory.timeline == 0)
            .and_then(|inventory| inventory.items.iter().find(|item| item.item.id == hex(id)))
            .map(|item| item.amount.max(0))
    };
    let upgrades = list(character, "playerUpgrades")
        .and_then(|a| a.get(0))
        .and_then(|v| v.as_map());
    let skill_words = words(upgrades.and_then(|u| list(&u, "bits")), 4);
    let skill_bits = bit_indices(skill_words.into_iter(), 256);
    let manual_values: Vec<i64> = upgrades
        .and_then(|u| list(&u, "manuals"))
        .map(|a| a.iter(16).filter_map(|v| v.as_i64()).collect())
        .unwrap_or_default();
    Character {
        health: int(character, "health").unwrap_or(0).clamp(-1000, 100_000),
        supplements: held("t1x-player-upgrade-supplements").map(|v| v.min(100_000)),
        parts: held("t1x-parts").map(|v| v.min(100_000)),
        tool_level: held("tool-level").map(|v| v.min(10)),
        inventories,
        weapon_upgrades: read_weapon_upgrades(character),
        upgrades: joel.then(|| joel_upgrades(&skill_bits)),
        skill_bits,
        manual_values: if manual_values.iter().any(|&v| v != 0) {
            manual_values
                .into_iter()
                .map(|v| v.clamp(-9_007_199_254_740_991, 9_007_199_254_740_991))
                .collect()
        } else {
            Vec::new()
        },
        melee_weapons: read_melee(character),
    }
}

/// Joel's manual upgrades against the manuals found, as multisets. Bomb and
/// smoke bomb fold together because their upgrade bits are not told apart.
fn manuals_match(upgrades: &JoelUpgrades, collectibles: &Collectibles) -> bool {
    let fold = |manual: &str| -> String {
        match manual
            .strip_prefix("smoke-bomb-")
            .or(manual.strip_prefix("bomb-"))
        {
            Some(level) if !manual.starts_with("bomb-or-") => {
                format!("bomb-or-smoke-bomb-{level}")
            }
            _ => manual.to_owned(),
        }
    };
    let mut held: Vec<String> = upgrades
        .manual_upgrades
        .iter()
        .map(|u| fold(u.manual))
        .collect();
    let mut found: Vec<String> = collectibles
        .training_manual_details
        .iter()
        .map(|m| fold(m.manual))
        .collect();
    held.sort_unstable();
    found.sort_unstable();
    held == found
}

/// Sort Joel's upgrade bits by what set them.
fn joel_upgrades(bits: &[u16]) -> JoelUpgrades {
    let mut upgrades = JoelUpgrades {
        skill_levels: 0,
        skill_bits: Vec::new(),
        manual_upgrades: Vec::new(),
        starting_bits: Vec::new(),
        other_bits: Vec::new(),
    };
    for &bit in bits {
        let small = u8::try_from(bit).ok();
        if let Some(b) = small.filter(|b| tables::JOEL_SKILL_BITS.contains(b)) {
            upgrades.skill_bits.push(b);
        } else if let Some((b, manual)) = small.and_then(|b| {
            tables::JOEL_MANUAL_BITS
                .iter()
                .find(|(known, _)| *known == b)
                .copied()
        }) {
            upgrades.manual_upgrades.push(ManualUpgrade {
                bit: b,
                manual,
                title: tables::manual_title(manual),
            });
        } else if let Some(b) = small.filter(|b| tables::JOEL_STARTING_BITS.contains(b)) {
            upgrades.starting_bits.push(b);
        } else {
            upgrades.other_bits.push(bit);
        }
    }
    upgrades.skill_levels = u8::try_from(upgrades.skill_bits.len()).unwrap_or(0);
    upgrades
}

fn read_items(items: Array) -> Vec<Item> {
    items
        .iter(MAX_ITEMS)
        .filter_map(|item| {
            let item = record(item)?;
            let id = raw(&item, "name").filter(|&id| id != 0)?;
            let loaded = int(&item, "numAmmo").unwrap_or(0);
            Some(Item {
                item: item_id(id),
                amount: int(&item, "amount").unwrap_or(0).clamp(-1, 100_000),
                loaded_ammo: (loaded != 0).then_some(loaded.clamp(0, 10_000)),
                ammo: raw(&item, "ammoName").filter(|&a| a != 0).map(item_id),
            })
        })
        .collect()
}

fn read_weapon_upgrades(character: &Map) -> Vec<WeaponUpgrades> {
    let Some(upgrades) = list(character, "weaponUpgrades")
        .and_then(|a| a.get(0))
        .and_then(|v| v.as_map())
        .and_then(|m| list(&m, "upgrades"))
    else {
        return Vec::new();
    };
    upgrades
        .iter(MAX_WEAPONS)
        .filter_map(|entry| {
            let entry = record(entry)?;
            let id = raw(&entry, "id").filter(|&id| id != 0)?;
            let bits = raw(&entry, "bits").unwrap_or(0);
            Some(WeaponUpgrades {
                weapon: item_id(id),
                upgrade_bits: bit_indices(std::iter::once(bits), 64)
                    .into_iter()
                    .filter_map(|b| u8::try_from(b).ok())
                    .collect(),
            })
        })
        .collect()
}

fn read_melee(character: &Map) -> Vec<MeleeWeapon> {
    let Some(weapons) = list(character, "meleeWeaponData")
        .and_then(|a| a.get(0))
        .and_then(|v| v.as_map())
        .and_then(|m| list(&m, "persData"))
    else {
        return Vec::new();
    };
    weapons
        .iter(MAX_WEAPONS)
        .filter_map(|entry| {
            let entry = record(entry)?;
            let id = raw(&entry, "id").filter(|&id| id != 0)?;
            let health = |key: &str| int(&entry, key).unwrap_or(0).clamp(-1, 1000);
            Some(MeleeWeapon {
                weapon: item_id(id),
                health: health("health"),
                initial_health: health("initialHealth"),
                upgrade_health: health("upgradeHealth"),
                upgrade_bits: int(&entry, "upgradeBits")
                    .unwrap_or(0)
                    .clamp(0, 4_294_967_295),
            })
        })
        .collect()
}

fn read_tasks(tasks: &Map) -> Tasks {
    let count = |key: &str| {
        int(tasks, key)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
            .min(MAX_TASKS)
    };
    let (mut completed, mut active) = (0u32, 0u32);
    let mut by_difficulty: BTreeMap<usize, u32> = BTreeMap::new();
    if let Some(subnodes) = list(tasks, "subnodes") {
        for node in subnodes.iter(count("numSubnodes")) {
            let Some(node) = record(node) else { continue };
            match int(&node, "status") {
                Some(TASK_DONE) => {
                    completed += 1;
                    let level = int(&node, "maxDiff")
                        .and_then(|d| usize::try_from(d).ok())
                        .filter(|&d| d < tables::DIFFICULTY_SCALE.len())
                        .unwrap_or(tables::DIFFICULTY_SCALE.len());
                    *by_difficulty.entry(level).or_default() += 1;
                }
                Some(TASK_ACTIVE) => active += 1,
                _ => {}
            }
        }
    }
    let (mut attempts, mut retried, mut most) = (0u32, 0u32, 0u32);
    if let Some(entries) = list(tasks, "attempts") {
        for entry in entries.iter(count("numAttempts")) {
            let Some(n) = record(entry)
                .and_then(|m| int(&m, "attempts"))
                .and_then(small)
            else {
                continue;
            };
            attempts = attempts.saturating_add(n);
            if n > 1 {
                retried += 1;
            }
            most = most.max(n);
        }
    }
    Tasks {
        total: u32::try_from(count("numSubnodes")).unwrap_or(0),
        completed,
        active,
        attempts: attempts.min(100_000_000),
        retried,
        most_attempts: most.min(1_000_000),
        completed_by_difficulty: by_difficulty
            .into_iter()
            .map(|(level, count)| DifficultyCount {
                difficulty: tables::DIFFICULTY_SCALE
                    .get(level)
                    .copied()
                    .unwrap_or("none"),
                count,
            })
            .collect(),
    }
}

fn read_assists(settings: &Map) -> Vec<&'static str> {
    tables::ASSISTS
        .iter()
        .filter(|(key, _)| int(settings, key).is_some_and(|v| v != 0))
        .map(|(_, id)| *id)
        .collect()
}

// ------------------------------------------------------------------ profile

fn read_profile(data: &SaveFile, params: Option<&SaveFile>, names: &StatNames) -> Option<Profile> {
    let bytes = read_bytes(data, MAX_SAVE_BYTES)?;
    let container = nd_save::read(&bytes)?;
    let root = container.tree.root()?;
    let globals = child(&root, "globals")?;
    let stats = child(&root, "stats");
    let stat = |key: &str| stats.and_then(|s| int(&s, key));
    let counter = |key: &str| stat(key).filter(|v| *v >= 0).and_then(small);
    let mask = |key: &str, width: usize| {
        bit_indices(std::iter::once(stat(key).unwrap_or(0) as u64), width)
    };

    let collectibles = list(&root, "treasures").map(|flags| {
        let bits: Vec<u16> = flags
            .iter(MAX_TREASURE_FLAGS)
            .enumerate()
            .filter(|(_, v)| v.as_i64().is_some_and(|v| v != 0))
            .filter_map(|(index, _)| u16::try_from(index).ok())
            .collect();
        collectibles_from(&bits, None)
    });

    let mut conversations = Vec::new();
    for (block, key) in [
        "optional-convos-found-1",
        "optional-convos-found-2",
        "optional-convos-found-3",
    ]
    .iter()
    .enumerate()
    {
        let word = stat(key).unwrap_or(0) as u64 & 0xFFFF_FFFF;
        for bit in bit_indices(std::iter::once(word), 32) {
            conversations.push(bit + u16::try_from(block * 32).unwrap_or(0));
        }
    }

    let mut steam_stats = Vec::new();
    let mut raw_stats = Vec::new();
    if let Some(stats) = stats {
        for (id, value) in stats.entries().take(MAX_PROFILE_STATS) {
            let Some(value) = value.as_i64() else {
                continue;
            };
            if let Some((name, max)) = tables::steam_stat(id) {
                steam_stats.push(SteamStat {
                    id: name,
                    api_name: hex(id),
                    value: value.clamp(-2_147_483_648, 2_147_483_647),
                    steam_max: max,
                });
            }
            if value != 0 {
                raw_stats.push(StatEntry {
                    id: hex(id),
                    name: stat_name(names, id),
                    value: value.clamp(-9_007_199_254_740_991, 9_007_199_254_740_991),
                });
            }
        }
    }
    steam_stats.sort_by_key(|s| s.id);
    raw_stats.sort_by(|a, b| {
        (a.name.is_none(), &a.name, &a.id).cmp(&(b.name.is_none(), &b.name, &b.id))
    });

    let completed_on = |key: &str| {
        let bits = int(&globals, key).filter(|v| *v > 0).unwrap_or(0) as u64;
        bit_indices(std::iter::once(bits), tables::DIFFICULTY_SCALE.len())
            .into_iter()
            .filter_map(|bit| tables::DIFFICULTY_SCALE.get(usize::from(bit)).copied())
            .collect::<Vec<_>>()
    };
    let task = |key: &str| raw(&globals, key).filter(|&id| id != 0).map(hex);

    Some(Profile {
        file: data.relative_path.clone(),
        file_modified_at_ms: data.modified_at_ms,
        integrity: integrity(&container, params),
        patch_number: int(&globals, "patch-number").map(|v| v.clamp(0, 100_000)),
        main_story_completed_on: completed_on("game-completed"),
        left_behind_completed_on: completed_on("spdlc1-completed"),
        new_game_plus_completed: flag(&globals, "ng-plus-completed"),
        furthest_task: task("max-completed-task-subnode"),
        furthest_task_left_behind: task("max-completed-task-subnode-dlc"),
        collectibles,
        counters: ProfileCounters {
            artifacts: counter("trophy-artifacts-found"),
            firefly_pendants: counter("trophy-pendants-found"),
            comics: counter("trophy-comics-found"),
            training_manuals: counter("trophy-manuals-found"),
            workbench_tools: counter("trophy-all-workbench-tools"),
            collectibles: counter("trophy-collectibles-found"),
            kills: counter("kill-total-profile").map(|v| v.min(100_000_000)),
            games_finished: counter("trophy-finish-game").map(|v| v.min(100_000)),
            grounded_finished: counter("trophy-finish-grounded").map(|v| v.min(100_000)),
            permadeath_finished: counter("trophy-finish-permadeath").map(|v| v.min(100_000)),
        },
        shiv_doors: mask("shiv-doors-found", 13)
            .into_iter()
            .map(|b| b + 1)
            .collect(),
        safes: mask("safes-found", 32),
        workbenches: mask("workbenches-found", 32),
        optional_conversations: conversations,
        jokes: mask("jokes-found", 32),
        joke_sections: (1..=5u8)
            .filter(|n| stat(&format!("joke-section-{n}")).is_some_and(|v| v != 0))
            .collect(),
        items_crafted: mask("trophy-craft-everything", 32),
        skill_tree_complete: stat("trophy-complete-skill-tree").is_some_and(|v| v != 0),
        all_guns_found: stat("trophy-find-all-guns").is_some_and(|v| v != 0),
        first_weapon_upgrade: stat("trophy-first-weapon-upgrade").is_some_and(|v| v != 0),
        all_guns_fully_upgraded: stat("trophy-fully-upgrade-all-guns").is_some_and(|v| v != 0),
        steam_stats,
        achievements: achievements_from(&words(list(&root, "npTrophies"), 2)),
        local_achievements: achievements_from(&words(list(&root, "npLocalTrophies"), 2)),
        unlocks: read_unlocks(&globals),
        stats: raw_stats,
    })
}

fn read_unlocks(globals: &Map) -> Unlocks {
    // A mask may be split over several keys (`name`, `name-2`, ...), 64 bits each.
    let mask = |keys: &[&str], width: usize| {
        let words: Vec<u64> = keys
            .iter()
            .map(|key| match get(globals, key) {
                Some(Value::Array(array)) => array.get(0).and_then(|v| v.as_u64()).unwrap_or(0),
                Some(value) => value.as_u64().unwrap_or(0),
                None => 0,
            })
            .collect();
        bit_indices(words.into_iter(), width)
    };
    let skins = list(globals, "unlocked-skins")
        .map(|a| bit_indices(a.iter(2).filter_map(|v| v.as_u64()), 128))
        .unwrap_or_default();
    Unlocks {
        points_spent: int(globals, "unlock-points-spent").map(|v| v.clamp(0, 1_000_000)),
        bonus_points_refunded: flag(globals, "bonus-points-refunded"),
        dlc_bonuses_enabled: flag(globals, "dlc-bonuses-enabled"),
        gameplay_modifiers: mask(&["unlocked-gameplay-mods"], 64),
        weapons: mask(&["unlocked-weapons"], 64),
        skins,
        concept_art: mask(
            &["unlocked-concept-images", "unlocked-concept-images-2"],
            128,
        ),
        gallery_characters: mask(
            &[
                "unlocked-gallery-characters",
                "unlocked-gallery-characters-2",
                "unlocked-gallery-characters-3",
                "unlocked-gallery-characters-4",
            ],
            256,
        ),
        camera_filters: mask(
            &["unlocked-camera-filters", "unlocked-camera-filters-2"],
            128,
        ),
        podcast_docs: mask(&["unlocked-podcast-docs"], 64),
    }
}

// ---------------------------------------------------------------- emulators

fn emulator_source(file: &SaveFile) -> Option<&'static str> {
    let path = file.raw_path.to_ascii_lowercase();
    if path.contains("goldberg") {
        Some("goldberg")
    } else if path.contains("/codex/") || path.ends_with("/codex") {
        Some("codex")
    } else if path.contains("/rune/") || path.ends_with("/rune") {
        Some("rune")
    } else if path.contains("/documents/steam/") {
        Some("other")
    } else {
        None
    }
}

#[derive(Default)]
struct EmulatorData {
    files: Vec<String>,
    achievements: BTreeMap<&'static str, (bool, Option<i64>)>,
    stats: BTreeMap<&'static str, i64>,
    unknown: u32,
}

fn read_emulator_files(files: &[&SaveFile]) -> Vec<AchievementFile> {
    let mut sources: BTreeMap<&'static str, EmulatorData> = BTreeMap::new();
    for file in files {
        let Some(source) = emulator_source(file) else {
            continue;
        };
        let name = file.file_name().to_ascii_lowercase();
        let parent = file.parent_dir().rsplit('/').next().unwrap_or_default();
        let Some(bytes) = read_bytes(file, MAX_SMALL_FILE_BYTES) else {
            continue;
        };
        let data = sources.entry(source).or_default();
        let before = (data.achievements.len(), data.stats.len(), data.unknown);
        if name == "achievements.json" {
            read_goldberg_achievements(&bytes, data);
        } else if parent.eq_ignore_ascii_case("stats") {
            let id = u64::from_str_radix(&name, 16)
                .ok()
                .filter(|_| name.len() == 16);
            match (
                id.and_then(tables::steam_stat),
                crate::bytes::i32_le(&bytes, 0),
            ) {
                (Some((stat, _)), Some(value)) if bytes.len() == 4 => {
                    data.stats.insert(stat, i64::from(value));
                }
                _ => data.unknown = data.unknown.saturating_add(1),
            }
        } else if name == "stats.ini" || name == "achievements.ini" {
            read_ini(&bytes, data);
        } else {
            continue;
        }
        let after = (data.achievements.len(), data.stats.len(), data.unknown);
        if (before != after || name.ends_with(".ini")) && data.files.len() < 128 {
            data.files.push(clip(&file.relative_path, 512));
        }
    }
    sources
        .into_iter()
        .filter(|(_, data)| !data.files.is_empty())
        .map(|(source, data)| AchievementFile {
            source,
            files: data.files,
            achievements: data
                .achievements
                .into_iter()
                .map(|(id, (earned, at))| EarnedAchievement {
                    id,
                    earned,
                    earned_at_ms: at,
                })
                .collect(),
            stats: data
                .stats
                .into_iter()
                .map(|(id, value)| SteamStatValue {
                    id,
                    value: value.clamp(-2_147_483_648, 2_147_483_647),
                })
                .collect(),
            unknown_entries: data.unknown.min(10_000),
        })
        .collect()
}

/// Goldberg's `achievements.json`: `{ "<api name>": { "earned", "earned_time" } }`.
fn read_goldberg_achievements(bytes: &[u8], data: &mut EmulatorData) {
    let Ok(Json::Object(entries)) = serde_json::from_slice::<Json>(crate::bytes::strip_bom(bytes))
    else {
        return;
    };
    for (api, entry) in entries.iter().take(256) {
        let Some(id) = tables::achievement_by_api_name(api) else {
            data.unknown = data.unknown.saturating_add(1);
            continue;
        };
        let earned = entry.get("earned").and_then(Json::as_bool).unwrap_or(false);
        let at = entry
            .get("earned_time")
            .and_then(Json::as_i64)
            .filter(|&t| t > 0 && t < 8_640_000_000_000)
            .map(|t| t * 1000);
        data.achievements
            .insert(id, (earned, at.filter(|_| earned)));
    }
}

/// CODEX and RUNE ini files: `[UserStats]` with `<api name>=<value>`, and
/// `[<achievement api name>]` sections with `Achieved` and `UnlockTime`.
fn read_ini(bytes: &[u8], data: &mut EmulatorData) {
    let text = String::from_utf8_lossy(crate::bytes::strip_bom(bytes));
    let mut section = String::new();
    for line in text.lines().take(4096) {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_owned();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if section.eq_ignore_ascii_case("UserStats") {
            let id = u64::from_str_radix(key, 16)
                .ok()
                .filter(|_| key.len() == 16);
            match (id.and_then(tables::steam_stat), value.parse::<i64>()) {
                (Some((stat, _)), Ok(value)) => {
                    data.stats.insert(stat, value);
                }
                _ => data.unknown = data.unknown.saturating_add(1),
            }
        } else if let Some(id) = tables::achievement_by_api_name(&section) {
            let entry = data.achievements.entry(id).or_insert((false, None));
            if key.eq_ignore_ascii_case("Achieved") {
                entry.0 = value == "1" || value.eq_ignore_ascii_case("true");
            } else if key.eq_ignore_ascii_case("UnlockTime") {
                entry.1 = value
                    .parse::<i64>()
                    .ok()
                    .filter(|&t| t > 0 && t < 8_640_000_000_000)
                    .map(|t| t * 1000);
            }
        }
    }
}

// ------------------------------------------------------------------- screen

fn read_screen_settings(file: &SaveFile) -> Option<ScreenSettings> {
    let bytes = read_bytes(file, MAX_SMALL_FILE_BYTES)?;
    let text = String::from_utf8_lossy(crate::bytes::strip_bom(&bytes)).into_owned();
    let mut values: HashMap<&str, &str> = HashMap::new();
    for line in text.lines().take(512) {
        if let Some((key, value)) = line.split_once('=') {
            values.insert(key.trim(), value.trim());
        }
    }
    let int = |key: &str, max: i64| {
        values
            .get(key)
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| (0..=max).contains(v))
    };
    let float = |key: &str, max: f64| {
        values
            .get(key)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && (0.0..=max).contains(v))
    };
    let settings = ScreenSettings {
        last_version_played: int("DeviceLastVersionPlayed", 100_000),
        window_mode: int("WindowMode", 16),
        width: int("WindowWidth", 32_768),
        height: int("WindowHeight", 32_768),
        graphics_preset: int("GraphicsPreset", 16),
        scaling_mode: int("ScalingMode", 16),
        frame_generation_mode: int("FrameGenerationMode", 16),
        render_scale: float("RenderScale", 4.0),
        framerate_cap: float("FramerateCap", 1000.0),
        hdr_enabled: int("HDREnabled", 1).map(|v| v == 1),
    };
    let any = settings.last_version_played.is_some() || settings.window_mode.is_some();
    any.then_some(settings)
}
