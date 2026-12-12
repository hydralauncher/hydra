//! The Last of Us Part II Remastered (Steam 2531310).
//!
//! Saves live in `Documents/The Last of Us Part II/<id>/savedata`, one
//! folder per slot, each with `USR-DATA` (the save), `params.json` (a copy
//! of the header text) and `ICN-ID`:
//! - `SAVEFILE0A`: the story autosave; `SAVEFILE5A`: the Chronological mode
//!   autosave.
//! - `SAVEFILENN`: numbered saves, 00-49 for the story and 50-99 for
//!   Chronological. Manual saves and autosave backups (`createType` 5) share
//!   the numbers; the menu shows NN mod 50 + 1.
//! - `SAVEFILER0A`: No Return, which the engine calls `rogue`.
//! - `SAVEFILE0P`: the profile.
//! - `backup/USR-DATA.0A_bak0`... (`R0A` for No Return): older copies of the
//!   autosaves. They are read only when the snapshot has no live file for
//!   that autosave.
//!
//! `USR-DATA` is the Part I container in `formats::nd_save` (backups use its
//! 0xEA93 variant). A file whose stored length or CRC fails gives nothing.
//! A story slot's tree has Part I's layout: `globals` (mode, difficulty,
//! section, play time, speedrun and New Game+ state), `settings` (options,
//! assists) and `checkpoint`: the stat table, the task graph, Ellie's and
//! Abby's inventories and upgrades and the collectible bit masks. The No
//! Return slot adds a root map `rogue` with the run in progress and the
//! best-run boards. The profile keeps lifetime trophy counters, the union of
//! collectibles over every playthrough, completion difficulties and Extras
//! unlocks.
//!
//! The detail text ends with a hex code: difficulty (0x40 set on permadeath
//! saves), section, part, a constant 3, flags (0x04 story done, 0x08
//! autosave backup, 0x40 Chronological, 0x80 No Return), collectibles found
//! and play time in seconds. While a story is in progress its first line is
//! the section's title in the game's language ("Santa Barbara - The Beach").
//!
//! The slot's stat table carries over into a New Game+ or chapter-select
//! run from the save it started from, so its counts and times can run past
//! the slot's own play time; on New Game+ the shot counters start again.
//!
//! Not read, because nothing ties the values to a meaning: which collectible
//! type each `treasuresFound` bit is (the profile's type counters pin down
//! only a few bits across real profiles), which skill each
//! `playerUpgrades.bits` bit is, section names by index (the save holds only
//! their string ids), the journal page ids, the No Return encounter list and
//! the No Return keys whose names are unknown (run counts, if the save keeps
//! any). Also left out after checking real saves: `kill-melee-chain-max`
//! (only ever 0 or 1), `zoom-count` (thousands on saves with a few dozen
//! shots, 0 on others), `time-playing-sr-chapter` (close to the whole play
//! time, with speedrun mode off on every save) and the Extras weapon and
//! podcast masks (never set). They stay in the raw stat list where they are
//! stats.
//!
//! Sources (facts only, no code copied):
//! - github.com/icemesh/StringId and icemesh/t2-dc-disasm (MIT): string ids
//!   are 64-bit FNV-1a, and the TLOU2 string-id list the key and stat names
//!   resolve from. deepqntm/dconstruct: the engine calls No Return `rogue`.
//! - github.com/bucanero/save-decrypters (GPL-3.0): the CRC-32C at 0x590.
//! - github.com/Nemirtingas/games-infos-datas (no license): the Steam
//!   achievement and stat schema of app 2531310, whose achievement
//!   thresholds give the profile counters' totals. Steam's achievement page
//!   for the app gives the same 45 achievements.
//!
//! Key names were also confirmed by hashing candidate names against the ids
//! in real saves (`rogue`, `run-duration`, `character-look`,
//! `local-daily-scores`, `trophy-coins-found`...).
//!
//! Checked on 40 real player snapshots (232 story slots, 40 profiles, 8 No
//! Return slots): every container and checksum, the detail code against the
//! tree, the trophy mask bit order against an emulator's achievement list,
//! the profile's Steam stats against an emulator's stat file, and the
//! profile counters against their totals (the highest real values equal
//! them).

mod tables;

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use serde_json::Value as Json;

use crate::formats::nd_save::{self, Array, Container, Map, Value, sid};
use crate::{Game, SaveFile};

pub const GAME: Game = Game {
    slug: "the-last-of-us-part-2-remastered",
    contract_version: 1,
    steam_app_ids: &["2531310"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Real slots are about 4.5 MiB and the profile about 220 KiB.
const MAX_SAVE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SMALL_FILE_BYTES: u64 = 256 * 1024;
/// Snapshot entries looked at; real snapshots have a few hundred.
const MAX_FILES: usize = 4096;
const MAX_SLOTS: usize = 64;
/// Save files read in one parse (each up to `MAX_SAVE_BYTES`).
const MAX_READS: usize = 80;
/// The stat table has 1648 buckets.
const MAX_STATS: usize = 4096;
const MAX_PROFILE_STATS: usize = 2048;
const MAX_ITEMS: usize = 128;
const MAX_WEAPONS: usize = 32;
const MAX_MANUALS: usize = 16;
const MAX_TREASURE_WORDS: usize = 6;
const MAX_TREASURE_FLAGS: usize = 384;
const MAX_TASKS: usize = 4096;
const MAX_ROGUE_KEYS: usize = 256;
const MAX_BOARDS: usize = 8;
const MAX_RUNS: usize = 32;
/// Records inside lists (stat buckets, items, runs, tasks) have 2 to 13
/// keys; a shared node with thousands would make every lookup slow.
const MAX_RECORD_KEYS: usize = 32;
/// Characters kept of a relative file path.
const MAX_PATH_CHARS: usize = 512;
/// Characters kept of the container's subtitle, icon name and detail lines.
const MAX_SUBTITLE_CHARS: usize = 256;
const MAX_ICON_CHARS: usize = 128;
const MAX_LINE_CHARS: usize = 128;
/// `cur-chapter-index` once the story is done; sections are 0-45.
const STORY_SECTIONS: u8 = 46;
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
    /// Story and Chronological saves: story first, autosaves first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub slots: Vec<Slot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_return: Option<NoReturn>,
    /// How many achievements the game has, for the `achievements` lists.
    pub achievement_totals: AchievementTotals,
}

/// The game's Steam achievement list, whose order is the bit order of every
/// `trophies` mask. Steam's own page gives the same total.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AchievementTotals {
    #[cfg_attr(feature = "schemas", schemars(range(min = 45, max = 45)))]
    pub all: u32,
    /// Bits 28-43, the No Return achievements. Twelve name No Return in
    /// their Steam text; the other four (good_riddance, team_ellie,
    /// team_abby, true_strength) are its bosses, challenge tracks and
    /// encounter ranks, and on real saves are only ever set alongside the
    /// twelve.
    #[cfg_attr(feature = "schemas", schemars(range(min = 16, max = 16)))]
    pub no_return: u32,
    /// The rest: the story, Grounded, permadeath and Chronological ones.
    #[cfg_attr(feature = "schemas", schemars(range(min = 29, max = 29)))]
    pub story: u32,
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
    /// `SAVEFILE` + `0A`/`5A` for the autosaves or the two-digit number.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^SAVEFILE[0-9][0-9A]$"))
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
    /// Read from a `backup/` copy because the snapshot has no live file for
    /// this autosave.
    pub from_backup: bool,
    /// `createType` 5 is an autosave backup; numbered folders otherwise hold
    /// manual saves (`createType` 0, or 6 on some made after the story was
    /// finished) and the autosave folders hold autosaves (0).
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["autosave", "autosave_backup", "manual"])))]
    pub kind: &'static str,
    /// Number of a numbered save as the menu shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 50)))]
    pub slot_number: Option<u8>,
    /// `story-index`: 0 the original order, 1 Chronological.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["original", "chronological"])))]
    pub mode: &'static str,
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
    /// `ng-plus-mode` or `is-ng-plus`.
    pub new_game_plus: bool,
    pub speedrun: Speedrun,
    pub permadeath: Permadeath,
    pub combat: Combat,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collectibles: Option<Collectibles>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ellie: Option<Character>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub abby: Option<Character>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tasks: Option<Tasks>,
    /// Achievements set in the save's `trophies` mask.
    #[cfg_attr(feature = "schemas", schemars(length(max = 45), extend("uniqueItems" = true), extend("items" = {"enum": ["every_last_one_of_them", "what_i_had_to_do", "survival_expert", "arms_master", "archivist", "master_set", "numismatist", "prepared_for_the_worst", "mechanist", "specialist", "safecracker", "sightseer", "journeyman", "survival_training", "high_caliber", "in_the_field", "tools_of_the_trade", "tinkerer", "apprentice", "starter_set", "mint_condition", "looks_good_on_you", "sharpshooter", "put_my_name_up", "relic_of_the_sages", "so_great_and_small", "dig_two_graves", "you_cant_stop_this", "mixed_bag", "become_the_hunter", "got_your_back", "burglar", "roll_call", "modded", "risk_taker", "good_riddance", "team_ellie", "team_abby", "true_strength", "may_your_survival_be_long", "may_your_death_be_swift", "this_make_you_all_nostalgic", "biology_lesson", "queen_firefly", "i_would_do_it_all_over_again"]})))]
    pub achievements: Vec<&'static str>,
    /// Accessibility options on in this save that make play easier.
    #[cfg_attr(feature = "schemas", schemars(length(max = 22), extend("uniqueItems" = true), extend("items" = {"enum": ["lock_on_aim", "auto_aim", "auto_aim_throwables", "invisible_while_prone", "infinite_breath", "slow_motion", "slow_motion_on", "skip_puzzles", "no_enemy_flank", "reduced_enemy_accuracy", "reduced_enemy_perception", "ally_auto_escape", "no_hostage_escape", "combat_tuning", "navigation_assistance", "auto_traversal", "auto_collect", "aiming_melee", "melee_auto_combos", "evasive_dodge", "ledge_guard", "minigame_accessibility"]})))]
    pub assists_enabled: Vec<&'static str>,
    /// Every non-zero entry of the stat table whose name we know.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub stats: Vec<StatEntry>,
    /// Non-zero entries of the stat table whose name we do not know.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub unnamed_stats: u32,
    pub checks: Checks,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Header {
    /// Localized menu subtitle ("CURRENT AUTOSAVE", "MANUAL SAVE").
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub subtitle: String,
    /// Menu picture: `N.png` for section N-1, `0.png` once done,
    /// `SPDLC1_N.png` for Chronological, `47.png`/`48.png` for No Return.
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
    /// Low six bits of the first byte: same scale as `difficulty.raw` (6
    /// grounded); in the profile, the hardest difficulty the story was
    /// finished on.
    pub difficulty: u8,
    /// Bit 0x40 of the first byte: set on every real permadeath save and on
    /// no other.
    pub permadeath: bool,
    /// Section index, 46 once done (as `cur-chapter-index`).
    pub section: u8,
    /// Part of the story ("Seattle Day 1"...) in the order of the save's
    /// mode; 0xFF once done and in No Return.
    pub part: u8,
    /// 3 in every slot seen.
    pub marker: u8,
    /// Besides the named bits: 0x01 and 0x20 together on New Game+ saves
    /// (all of them on real saves), 0x02 on permadeath saves.
    pub flags: u16,
    pub completed: bool,
    pub backup: bool,
    pub chronological: bool,
    pub no_return: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 384)))]
    pub collectibles: u16,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub play_time_seconds: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The file is a `backup/` copy (magic 0xEA93), which stores no CRC.
    pub backup_copy: bool,
    /// CRC-32C at 0x590 matches the bytes it covers. Absent for a backup
    /// copy; always true otherwise, since a file that fails gives nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checksum_valid: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295u32)))]
    pub stored_crc32c: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295u32)))]
    pub computed_crc32c: Option<u32>,
    /// The stored length fits the file and matches the tree's own length.
    /// Always true: a file that fails gives nothing.
    pub length_valid: bool,
    /// Bytes after the checksummed range; 36 in game-written live files, 0
    /// in backups.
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
    /// `cur-chapter-index`: 0-45 while playing, 46 once done.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 46)))]
    pub section_index: u8,
    /// The section's title from the menu text, in the game's language
    /// ("Seattle Day 3 - The Flooded City"); only while the story is in
    /// progress.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub section_title: Option<String>,
    /// Part of the story from the detail code, in the order of the save's
    /// mode; absent once done.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 254)))]
    pub part_index: Option<u8>,
    /// The story of this save is finished.
    pub completed: bool,
    pub chapter_select: bool,
    /// `create-chapter-index`: the section a chapter-select run started at.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 45)))]
    pub start_section_index: Option<u8>,
    /// `task-subnode-fullname`: the checkpoint task the save resumes at.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub current_task: Option<String>,
    /// `checkpoint.game-completed`: the story completion this save knows of.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded"])))]
    pub story_completed_on: Option<&'static str>,
    /// `checkpoint.spdlc1-completed`, the completion of story index 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded"])))]
    pub chronological_completed_on: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Difficulty {
    /// From `game-difficulty-v2`, the engine's difficulty name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded", "custom"])))]
    pub id: Option<&'static str>,
    /// `game-difficulty`: 0 very light, 2 moderate, 3 hard, 4 survivor, 6
    /// grounded seen.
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
    pub used_modifiers: bool,
    /// `speed-run-is-reliable`.
    pub reliable: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Permadeath {
    /// `permadeath-toggle`; 0 off.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub mode: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub life_count: i64,
    /// `permadeath-time-lost`, read as milliseconds like `time-playing`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub time_lost_seconds: u32,
}

/// The named stats of the slot's stat table that matter for play. On New
/// Game+ and chapter-select saves they include the run the save started
/// from.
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
    /// `distance-driving` (horse and boat), raw engine units.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295u32)))]
    pub distance_driving: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StatEntry {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = -9_007_199_254_740_991i64, max = 9_007_199_254_740_991i64)))]
    pub value: i64,
}

/// Collectibles of every type together: artifacts, journal entries, trading
/// cards, coins and training manuals. Which bit is which type is not known.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    /// Bits set in `treasuresFound`. The menu's "Collectibles N" (the detail
    /// code's count) is the same on most real slots and up to 2 more on the
    /// rest, so this is a floor of what the menu shows.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 384)))]
    pub found: u32,
    /// Bits set in `treasuresExamined` (items read in the inventory).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 384)))]
    pub examined: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Character {
    #[cfg_attr(feature = "schemas", schemars(range(min = -1000, max = 100_000)))]
    pub health: i64,
    /// Supplements held (`player-upgrade-supplements`), spent on skills.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub supplements: Option<i64>,
    /// Parts held, spent on weapon upgrades.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub parts: Option<i64>,
    /// The inventory of timeline 0, the one in play.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub inventory: Vec<Item>,
    /// Upgrades bought at workbenches, per weapon.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub weapon_upgrades: Vec<WeaponUpgrades>,
    /// Training manuals read (`playerUpgrades.manuals`, `upgrade-manual-*`):
    /// each opens one branch of the skill tree.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub training_manuals: Vec<RawId>,
    /// Set bits of `playerUpgrades.bits`, the skills bought with
    /// supplements. Which skill each bit is, is not known.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 256), inner(range(min = 0, max = 255)))
    )]
    pub upgrade_bits: Vec<u16>,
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
    /// Upgrades bought.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub upgrades: u8,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 64), inner(range(min = 0, max = 63)))
    )]
    pub upgrade_bits: Vec<u8>,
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
    /// `none` for tasks that have no difficulty.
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
    /// Detail code agrees with the tree: same difficulty and section, play
    /// time within one second below, collectibles equal or up to two above
    /// (real saves show 0, 1 and once 2 above the bit count).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail_code_matches: Option<bool>,
    /// Stat `time-playing` is not above `globals.time-playing`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stat_time_within_play_time: Option<bool>,
    /// `hit-ratio` within one point of shots hit over shots fired.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accuracy_matches_shots: Option<bool>,
    /// Hits not above shots, and headshot hits not above hits except on New
    /// Game+, where the shot counters start again and headshot hits carry
    /// over.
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
    /// `game-completed` bit mask: difficulties the story was finished on.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6), extend("uniqueItems" = true), extend("items" = {"enum": ["very_light", "light", "moderate", "hard", "survivor", "grounded"]})))]
    pub story_completed_on: Vec<&'static str>,
    /// `spdlc1-completed` bit mask, the same for Chronological mode.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6), extend("uniqueItems" = true), extend("items" = {"enum": ["very_light", "light", "moderate", "hard", "survivor", "grounded"]})))]
    pub chronological_completed_on: Vec<&'static str>,
    pub new_game_plus_completed: bool,
    /// `max-completed-task-subnode`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub furthest_task: Option<String>,
    /// `treasures`: collectibles ever picked up, over every save.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 384)))]
    pub collectibles_found: Option<u32>,
    pub counters: ProfileCounters,
    /// The game's totals for the counters, so they read "x of N".
    pub totals: ProfileTotals,
    /// Safes opened (`safes-found` bits; the game has 14 safes).
    #[cfg_attr(feature = "schemas", schemars(length(max = 32), extend("uniqueItems" = true), inner(range(min = 0, max = 31))))]
    pub safes: Vec<u16>,
    /// Workbenches found (`workbenches-found` bits).
    #[cfg_attr(feature = "schemas", schemars(length(max = 32), extend("uniqueItems" = true), inner(range(min = 0, max = 31))))]
    pub workbenches: Vec<u16>,
    /// `trophy-craft-everything` bits: which craftable item types were crafted.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32), extend("uniqueItems" = true), inner(range(min = 0, max = 31))))]
    pub items_crafted: Vec<u16>,
    /// `collectibles.weapons`: the weapons the High Caliber achievement counts.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub weapons: Vec<ProfileWeapon>,
    pub skill_tree_complete: bool,
    pub all_guns_found: bool,
    pub first_weapon_upgrade: bool,
    pub all_guns_fully_upgraded: bool,
    /// Profile stats Steam reads for achievement progress, by achievement.
    #[cfg_attr(feature = "schemas", schemars(length(max = 40)))]
    pub steam_stats: Vec<SteamStat>,
    pub unlocks: Unlocks,
    /// Every non-zero profile stat whose name we know: at most one per
    /// known name (112), as on slots.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub stats: Vec<StatEntry>,
    /// Non-zero profile stats whose name we do not know (Steam stats aside).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub unnamed_stats: u32,
}

/// Lifetime counters from the profile's `stats` map.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProfileCounters {
    /// `trophy-artifacts-found`: artifacts and journal entries together
    /// (the Archivist achievement).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub artifacts_and_journal_entries: Option<u32>,
    /// The Master Set achievement's stat.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub trading_cards: Option<u32>,
    /// `trophy-coins-found`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub coins: Option<u32>,
    /// `trophy-manuals-found`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub training_manuals: Option<u32>,
    /// The Prepared For the Worst achievement's stat.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub workbenches: Option<u32>,
    /// The Survival Expert achievement's stat: player upgrades learned.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub player_upgrades: Option<u32>,
    /// `trophy-all-locations-visited` (the Sightseer achievement).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub locations_visited: Option<u32>,
    /// `pick-up-treasure`: collectibles picked up, all types.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub collectibles_picked_up: Option<u32>,
    /// Weapons marked found in `collectibles.weapons`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32)))]
    pub weapons_found: u32,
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

/// Totals for the profile counters: the thresholds of the "find all",
/// "learn all", "visit every" and "craft every" achievements in the game's
/// Steam schema. On real profiles each counter's highest value equals its
/// total, and none passes it. Safes and weapons (the schema gives no count)
/// and the all-types `collectiblesFound` (it holds more bits than the four
/// collectible counters add up to) have no total.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProfileTotals {
    /// Archivist: artifacts and journal entries.
    #[cfg_attr(feature = "schemas", schemars(range(min = 148, max = 148)))]
    pub artifacts_and_journal_entries: u32,
    /// Master Set.
    #[cfg_attr(feature = "schemas", schemars(range(min = 48, max = 48)))]
    pub trading_cards: u32,
    /// Numismatist.
    #[cfg_attr(feature = "schemas", schemars(range(min = 32, max = 32)))]
    pub coins: u32,
    /// Journeyman.
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 8)))]
    pub training_manuals: u32,
    /// Prepared For the Worst.
    #[cfg_attr(feature = "schemas", schemars(range(min = 25, max = 25)))]
    pub workbenches: u32,
    /// Survival Expert.
    #[cfg_attr(feature = "schemas", schemars(range(min = 50, max = 50)))]
    pub player_upgrades: u32,
    /// Sightseer: locations in downtown Seattle.
    #[cfg_attr(feature = "schemas", schemars(range(min = 10, max = 10)))]
    pub locations_visited: u32,
    /// Tools of the Trade: craftable item types, for `itemsCrafted`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 13, max = 13)))]
    pub items_crafted: u32,
}

const PROFILE_TOTALS: ProfileTotals = ProfileTotals {
    artifacts_and_journal_entries: 148,
    trading_cards: 48,
    coins: 32,
    training_manuals: 8,
    workbenches: 25,
    player_upgrades: 50,
    locations_visited: 10,
    items_crafted: 13,
};

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProfileWeapon {
    pub weapon: RawId,
    pub found: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SteamStat {
    /// The achievement this stat drives.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["every_last_one_of_them", "what_i_had_to_do", "survival_expert", "arms_master", "archivist", "master_set", "numismatist", "prepared_for_the_worst", "mechanist", "specialist", "safecracker", "sightseer", "journeyman", "high_caliber", "tools_of_the_trade", "tinkerer", "looks_good_on_you", "sharpshooter", "put_my_name_up", "relic_of_the_sages", "so_great_and_small", "dig_two_graves", "you_cant_stop_this", "mixed_bag", "become_the_hunter", "got_your_back", "burglar", "roll_call", "modded", "risk_taker", "good_riddance", "team_ellie", "team_abby", "true_strength", "may_your_survival_be_long", "may_your_death_be_swift", "this_make_you_all_nostalgic", "biology_lesson", "queen_firefly", "i_would_do_it_all_over_again"])))]
    pub achievement: &'static str,
    /// Steam's stat API name: the hex string id of the profile stat.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub api_name: String,
    /// A count or a bit mask, as the game keeps it.
    #[cfg_attr(feature = "schemas", schemars(range(min = -9_007_199_254_740_991i64, max = 9_007_199_254_740_991i64)))]
    pub value: i64,
    /// The value Steam gets: `value`, or for the six stats kept as a bit
    /// mask (tools_of_the_trade, modded, roll_call, good_riddance,
    /// team_ellie, team_abby) its set-bit count.
    #[cfg_attr(feature = "schemas", schemars(range(min = -9_007_199_254_740_991i64, max = 9_007_199_254_740_991i64)))]
    pub steam_value: i64,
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
}

/// The No Return slot (`SAVEFILER0A`).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NoReturn {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^SAVEFILER[0-9]A$")))]
    pub folder: String,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// Read from a `backup/` copy because the snapshot has no live file.
    pub from_backup: bool,
    pub header: Header,
    pub integrity: Integrity,
    /// The difficulty of the run in progress or the last one.
    pub difficulty: Difficulty,
    /// `globals.time-playing`: the run in progress only.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub run_play_time_seconds: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_run: Option<CurrentRun>,
    /// The run boards the game keeps, best first (by date for
    /// `local-daily-scores`). Two of them have no name we know.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub leaderboards: Vec<Leaderboard>,
    /// Achievements set in the save's `trophies` mask.
    #[cfg_attr(feature = "schemas", schemars(length(max = 45), extend("uniqueItems" = true), extend("items" = {"enum": ["every_last_one_of_them", "what_i_had_to_do", "survival_expert", "arms_master", "archivist", "master_set", "numismatist", "prepared_for_the_worst", "mechanist", "specialist", "safecracker", "sightseer", "journeyman", "survival_training", "high_caliber", "in_the_field", "tools_of_the_trade", "tinkerer", "apprentice", "starter_set", "mint_condition", "looks_good_on_you", "sharpshooter", "put_my_name_up", "relic_of_the_sages", "so_great_and_small", "dig_two_graves", "you_cant_stop_this", "mixed_bag", "become_the_hunter", "got_your_back", "burglar", "roll_call", "modded", "risk_taker", "good_riddance", "team_ellie", "team_abby", "true_strength", "may_your_survival_be_long", "may_your_death_be_swift", "this_make_you_all_nostalgic", "biology_lesson", "queen_firefly", "i_would_do_it_all_over_again"]})))]
    pub achievements: Vec<&'static str>,
}

/// `rogue`: the run in progress.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CurrentRun {
    /// `run-active`.
    pub active: bool,
    /// `rogue-character`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub character_index: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["ellie", "abby", "dina", "joel", "tommy", "jesse", "manny", "mel", "bill"])))]
    pub character: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub encounter_depth: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub total_score: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub currency: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Leaderboard {
    /// The board's key in `rogue`.
    pub board: RawId,
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub runs: Vec<Run>,
}

/// One finished run on a board.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Run {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub score: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub character_index: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["ellie", "abby", "dina", "joel", "tommy", "jesse", "manny", "mel", "bill"])))]
    pub character: Option<&'static str>,
    /// On the 0-5 scale.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["very_light", "light", "moderate", "hard", "survivor", "grounded"])))]
    pub difficulty: Option<&'static str>,
    /// `run-type`: 2 for daily runs; 0 and 1 are not told apart.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub run_type: i64,
    pub daily: bool,
    /// `date`, days since 1970-01-01 in the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$"))
    )]
    pub date: Option<String>,
    /// `run-duration`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub duration_seconds: u32,
}

// ------------------------------------------------------------------- parse

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum FolderKind {
    Profile,
    /// `SAVEFILE<digit>A`, or `SAVEFILER<digit>A` for No Return.
    Autosave {
        no_return: bool,
        story: u8,
    },
    /// `SAVEFILE<NN>`.
    Numbered(u8),
}

/// `SAVEFILE` + `R`? + digit + `A` or `P`, or `SAVEFILE` + two digits.
fn folder_kind(folder: &str) -> Option<FolderKind> {
    let rest = folder
        .get(..8)
        .filter(|prefix| prefix.eq_ignore_ascii_case("SAVEFILE"))
        .and_then(|_| folder.get(8..))?;
    let (no_return, rest) = match rest.strip_prefix(['R', 'r']) {
        Some(rest) => (true, rest),
        None => (false, rest),
    };
    match *rest.as_bytes() {
        [story, b'A' | b'a'] if story.is_ascii_digit() => Some(FolderKind::Autosave {
            no_return,
            story: story - b'0',
        }),
        [story, b'P' | b'p'] if story.is_ascii_digit() && !no_return => Some(FolderKind::Profile),
        [tens, ones] if tens.is_ascii_digit() && ones.is_ascii_digit() && !no_return => {
            Some(FolderKind::Numbered((tens - b'0') * 10 + (ones - b'0')))
        }
        _ => None,
    }
}

/// `USR-DATA.<slot>_bak<n>` to the live folder it copies and n.
fn backup_of(name: &str) -> Option<(String, u32)> {
    let rest = name
        .get(..9)
        .filter(|prefix| prefix.eq_ignore_ascii_case("USR-DATA."))
        .and_then(|_| name.get(9..))?;
    // ASCII lowercasing keeps byte offsets.
    let at = rest.to_ascii_lowercase().rfind("_bak")?;
    let (slot, number) = (rest.get(..at)?, rest.get(at + 4..)?);
    if number.is_empty() || number.len() > 3 || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let folder = format!("SAVEFILE{}", slot.to_ascii_uppercase());
    matches!(folder_kind(&folder), Some(FolderKind::Autosave { .. }))
        .then(|| Some((folder, number.parse().ok()?)))
        .flatten()
}

/// The file a slot is read from.
struct Source<'a> {
    data: &'a SaveFile,
    params: Option<&'a SaveFile>,
    from_backup: bool,
}

enum SaveRead {
    Story(Box<Slot>),
    NoReturn(Box<NoReturn>),
}

/// The save root and Steam account a file belongs to.
fn account_of(file: &SaveFile) -> (&str, Option<&str>) {
    (file.raw_path.as_str(), file.store_user_id.as_deref())
}

fn parse(files: &[SaveFile]) -> Option<Json> {
    // Each Steam account (and each save root) has its own `SAVEFILE0A` and
    // profile. Only the account with the newest save file is read, so one
    // account's profile is never combined with another's slots.
    let account = files
        .iter()
        .take(MAX_FILES)
        .filter(|file| {
            let name = file.file_name();
            name.eq_ignore_ascii_case("USR-DATA") || backup_of(name).is_some()
        })
        .max_by_key(|file| file.modified_at_ms)
        .map(account_of)?;

    // The newest live file per slot folder (some snapshots hold the save
    // folder twice under different prefixes), the params beside it, and the
    // newest backup per autosave.
    let mut live: BTreeMap<String, &SaveFile> = BTreeMap::new();
    let mut params: Vec<&SaveFile> = Vec::new();
    let mut backups: BTreeMap<String, (&SaveFile, u32)> = BTreeMap::new();
    for file in files
        .iter()
        .take(MAX_FILES)
        .filter(|file| account_of(file) == account)
    {
        let name = file.file_name();
        let folder = file.parent_dir().rsplit('/').next().unwrap_or_default();
        if name.eq_ignore_ascii_case("USR-DATA") {
            if folder_kind(folder).is_some() {
                let entry = live.entry(folder.to_ascii_uppercase()).or_insert(file);
                if file.modified_at_ms > entry.modified_at_ms {
                    *entry = file;
                }
            }
        } else if name.eq_ignore_ascii_case("params.json") {
            if folder_kind(folder).is_some() {
                params.push(file);
            }
        } else if let Some((folder, number)) = backup_of(name) {
            let entry = backups.entry(folder).or_insert((file, number));
            // Newest first; between equal times, the lowest number.
            if (file.modified_at_ms, std::cmp::Reverse(number))
                > (entry.0.modified_at_ms, std::cmp::Reverse(entry.1))
            {
                *entry = (file, number);
            }
        }
    }

    // Profile, then autosaves, then numbered saves, so the cap drops the
    // least useful.
    let mut order: Vec<(FolderKind, &str)> = live
        .keys()
        .chain(backups.keys().filter(|folder| !live.contains_key(*folder)))
        .filter_map(|folder| Some((folder_kind(folder)?, folder.as_str())))
        .collect();
    order.sort_unstable();

    let mut profile: Option<Profile> = None;
    let mut slots: Vec<Slot> = Vec::new();
    let mut no_return: Option<NoReturn> = None;
    for (kind, folder) in order.into_iter().take(MAX_READS) {
        let source = match live.get(folder) {
            Some(data) => Source {
                data,
                params: params
                    .iter()
                    .copied()
                    .find(|p| p.parent_dir() == data.parent_dir()),
                from_backup: false,
            },
            None => match backups.get(folder) {
                Some((data, _)) => Source {
                    data,
                    params: None,
                    from_backup: true,
                },
                None => continue,
            },
        };
        if kind == FolderKind::Profile {
            if profile.is_none() {
                profile = read_profile(&source);
            }
            continue;
        }
        if slots.len() >= MAX_SLOTS {
            break;
        }
        match read_save(folder, kind, &source) {
            Some(SaveRead::Story(slot)) => slots.push(*slot),
            Some(SaveRead::NoReturn(read)) if no_return.is_none() => no_return = Some(*read),
            Some(SaveRead::NoReturn(_)) | None => {}
        }
    }

    slots.sort_by_key(|slot| {
        (
            slot.mode != "original",
            slot.kind != "autosave",
            slot.slot_number,
        )
    });
    if profile.is_none() && slots.is_empty() && no_return.is_none() {
        return None;
    }
    let all = count_of(&tables::ACHIEVEMENTS);
    let no_return_all = tables::ACHIEVEMENTS
        .get(tables::NO_RETURN_ACHIEVEMENTS)
        .map_or(0, count_of);
    serde_json::to_value(Document {
        profile,
        slots,
        no_return,
        achievement_totals: AchievementTotals {
            all,
            no_return: no_return_all,
            story: all.saturating_sub(no_return_all),
        },
    })
    .ok()
}

// ----------------------------------------------------------------- shared

fn read_bytes(file: &SaveFile, limit: u64) -> Option<Vec<u8>> {
    if file.size > limit {
        return None;
    }
    let bytes = file.read_prefix(limit + 1).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

/// A live file or a `backup/` copy, whichever magic the bytes carry (a
/// player may have renamed a backup into a slot folder). A file whose stored
/// length or, for a live file, CRC fails gives nothing; every real save
/// passes both.
fn open(bytes: &[u8]) -> Option<(Container<'_>, bool)> {
    let (container, backup_copy) = match nd_save::read(bytes) {
        Some(container) => (container, false),
        None => (nd_save::read_backup(bytes)?, true),
    };
    (container.length_valid && (backup_copy || container.checksum_valid()))
        .then_some((container, backup_copy))
}

fn read_params_detail(file: &SaveFile) -> Option<String> {
    let bytes = read_bytes(file, MAX_SMALL_FILE_BYTES)?;
    let json: Json = serde_json::from_slice(crate::bytes::strip_bom(&bytes)).ok()?;
    json.get("detail")?.as_str().map(str::to_owned)
}

fn integrity(container: &Container, backup_copy: bool, params: Option<&SaveFile>) -> Integrity {
    Integrity {
        backup_copy,
        checksum_valid: (!backup_copy).then(|| container.checksum_valid()),
        stored_crc32c: (!backup_copy).then_some(container.stored_crc),
        computed_crc32c: container.computed_crc,
        length_valid: container.length_valid,
        trailer_bytes: u32::try_from(container.trailer_len)
            .unwrap_or(u32::MAX)
            .min(33_554_432),
        params_detail_matches: params
            .and_then(read_params_detail)
            .map(|detail| detail == container.detail),
    }
}

fn header(container: &Container) -> Header {
    Header {
        subtitle: clip(&container.subtitle, MAX_SUBTITLE_CHARS),
        icon: clip(&container.icon, MAX_ICON_CHARS),
        detail_code: parse_detail_code(&container.detail),
        format: container.format,
    }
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
    let first = byte(0)?;
    Some(DetailCode {
        raw: code.to_ascii_uppercase(),
        difficulty: first & 0x3F,
        permadeath: first & 0x40 != 0,
        section: byte(1)?,
        part: byte(2)?,
        marker: byte(3)?,
        flags,
        completed: flags & 0x0004 != 0,
        backup: flags & 0x0008 != 0,
        chronological: flags & 0x0040 != 0,
        no_return: flags & 0x0080 != 0,
        collectibles: u16::from_be_bytes([byte(6)?, byte(7)?]).min(384),
        play_time_seconds: u32::from_be_bytes([byte(8)?, byte(9)?, byte(10)?, byte(11)?])
            .min(100_000_000),
    })
}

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

fn item_id(id: u64) -> RawId {
    RawId {
        id: hex(id),
        name: tables::item_name(id),
    }
}

/// Milliseconds to whole seconds, clamped to the schema's sanity bound.
fn seconds(ms: i64) -> u32 {
    u32::try_from((ms.max(0) / 1000).min(100_000_000)).unwrap_or(0)
}

fn small(value: i64) -> Option<u32> {
    u32::try_from(value).ok()
}

fn count_of<T>(list: &[T]) -> u32 {
    u32::try_from(list.len()).unwrap_or(u32::MAX)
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

fn achievements_from(root: &Map) -> Vec<&'static str> {
    let words = words(list(root, "trophies"), 1);
    bit_indices(words.into_iter(), tables::ACHIEVEMENTS.len())
        .into_iter()
        .filter_map(|bit| tables::achievement_id(usize::from(bit)))
        .collect()
}

fn scale_name(value: i64) -> Option<&'static str> {
    usize::try_from(value)
        .ok()
        .and_then(|index| tables::DIFFICULTY_SCALE.get(index).copied())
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
                4 => Some("survivor"),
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

fn read_assists(settings: &Map) -> Vec<&'static str> {
    tables::ASSISTS
        .iter()
        .filter(|(key, _)| int(settings, key).is_some_and(|v| v != 0))
        .map(|(_, id)| *id)
        .collect()
}

// -------------------------------------------------------------------- slots

fn read_save(folder: &str, kind: FolderKind, source: &Source) -> Option<SaveRead> {
    let bytes = read_bytes(source.data, MAX_SAVE_BYTES)?;
    let (container, backup_copy) = open(&bytes)?;
    let root = container.tree.root()?;
    let globals = child(&root, "globals")?;
    let no_return = matches!(
        kind,
        FolderKind::Autosave {
            no_return: true,
            ..
        }
    ) || int(&globals, "story-index") == Some(2);
    if no_return {
        let read = read_no_return(folder, source, &container, backup_copy, &root, &globals);
        Some(SaveRead::NoReturn(Box::new(read)))
    } else {
        let slot = read_story(
            folder,
            kind,
            source,
            &container,
            backup_copy,
            &root,
            &globals,
        )?;
        Some(SaveRead::Story(Box::new(slot)))
    }
}

/// A story or Chronological slot.
fn read_story(
    folder: &str,
    kind: FolderKind,
    source: &Source,
    container: &Container,
    backup_copy: bool,
    root: &Map,
    globals: &Map,
) -> Option<Slot> {
    let checkpoint = child(root, "checkpoint")?;
    let settings = child(root, "settings");
    let create_type = int(root, "createType").unwrap_or(0);
    let chronological = match int(globals, "story-index") {
        Some(index) => index == 1,
        None => match kind {
            FolderKind::Autosave { story, .. } => story == 5,
            FolderKind::Numbered(number) => number >= 50,
            FolderKind::Profile => false,
        },
    };
    let header = header(container);

    let stats = read_stat_table(&checkpoint);
    let stat = |name: &str| stats.values.get(&sid(name)).copied();
    let play_ms = int(globals, "time-playing").unwrap_or(0).max(0);
    let new_game_plus = flag(globals, "ng-plus-mode") || flag(globals, "is-ng-plus");

    let gameplay = child(&checkpoint, "gameplay").or_else(|| child(&checkpoint, "gameplayEnc"));
    let treasure_bits = |key: &str| {
        let words = words(gameplay.and_then(|g| list(&g, key)), MAX_TREASURE_WORDS);
        bit_indices(words.into_iter(), MAX_TREASURE_FLAGS)
    };
    let found = treasure_bits("treasuresFound");
    let collectibles = gameplay.map(|_| Collectibles {
        found: count_of(&found),
        examined: count_of(&treasure_bits("treasuresExamined")),
    });

    let progress = read_progress(globals, &checkpoint, &header, &container.detail);
    let combat = read_combat(&stat);
    let build = int(&checkpoint, "buildNumber");
    let character = |name: &str| {
        gameplay
            .and_then(|g| child(&g, name))
            .map(|c| read_character(&c))
    };
    let checks = Checks {
        detail_code_matches: header.detail_code.as_ref().map(|code| {
            let play = i64::from(code.play_time_seconds) - play_ms / 1000;
            let extra = i64::from(code.collectibles) - i64::from(count_of(&found));
            i64::from(code.difficulty) == int(globals, "game-difficulty").unwrap_or(-1)
                && code.section == progress.section_index
                && (-1..=0).contains(&play)
                && (0..=2).contains(&extra)
        }),
        stat_time_within_play_time: stat("time-playing")
            .map(|time| time <= play_ms.saturating_add(1000)),
        accuracy_matches_shots: match (stat("hit-ratio"), stat("shots-hit"), stat("shots-fired")) {
            (Some(ratio), Some(hit), Some(fired)) if fired > 0 => {
                Some(ratio.abs_diff(hit.saturating_mul(100) / fired) <= 1)
            }
            _ => None,
        },
        hits_within_shots: match (
            stat("shots-hit-headshot"),
            stat("shots-hit"),
            stat("shots-fired"),
        ) {
            (Some(head), Some(hit), Some(fired)) => {
                Some((new_game_plus || head <= hit) && hit <= fired)
            }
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
        accessibility_cheats_used: int(&checkpoint, "a11yCheatsUsed")
            .unwrap_or(0)
            .clamp(0, 4_294_967_295),
    };

    let slot = Slot {
        folder: folder.to_owned(),
        file: clip(&source.data.relative_path, MAX_PATH_CHARS),
        file_modified_at_ms: source.data.modified_at_ms,
        from_backup: source.from_backup,
        kind: match (create_type, kind) {
            (5, _) => "autosave_backup",
            (6, _) | (_, FolderKind::Numbered(_)) => "manual",
            _ => "autosave",
        },
        slot_number: match kind {
            FolderKind::Numbered(number) => Some(number % 50 + 1),
            _ => None,
        },
        mode: if chronological {
            "chronological"
        } else {
            "original"
        },
        create_type: create_type.clamp(0, 255),
        build_number: build
            .and_then(|b| u32::try_from(b).ok())
            .filter(|b| (1..=100_000_000).contains(b)),
        integrity: integrity(container, backup_copy, source.params),
        header,
        progress,
        difficulty: read_difficulty(globals),
        play_time_seconds: seconds(play_ms),
        new_game_plus,
        speedrun: Speedrun {
            enabled: flag(globals, "speed-run-toggle"),
            used_modifiers: flag(globals, "speed-run-used-mods"),
            reliable: flag(globals, "speed-run-is-reliable"),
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
            time_lost_seconds: seconds(int(globals, "permadeath-time-lost").unwrap_or(0)),
        },
        combat,
        collectibles,
        ellie: character("ellie"),
        abby: character("abby"),
        tasks: child(&checkpoint, "tasks").map(|t| read_tasks(&t)),
        achievements: achievements_from(root),
        assists_enabled: settings.map(|s| read_assists(&s)).unwrap_or_default(),
        stats: stats.entries,
        unnamed_stats: stats.unnamed.min(4096),
        checks,
    };
    Some(slot)
}

fn read_progress(globals: &Map, checkpoint: &Map, header: &Header, detail: &str) -> Progress {
    let index = int(globals, "cur-chapter-index").unwrap_or(0);
    let index = u8::try_from(index.clamp(0, i64::from(STORY_SECTIONS))).unwrap_or(0);
    let code = header.detail_code.as_ref();
    let in_progress = code.is_some_and(|code| code.part != 0xFF && !code.no_return);
    let start = int(globals, "create-chapter-index")
        .filter(|&value| value != NO_INDEX && (0..i64::from(STORY_SECTIONS)).contains(&value))
        .and_then(|value| u8::try_from(value).ok());
    let completion = |key: &str| int(checkpoint, key).and_then(scale_name);
    Progress {
        section_index: index,
        section_title: in_progress
            .then(|| detail.lines().next().map(str::trim))
            .flatten()
            .filter(|line| !line.is_empty() && !line.starts_with('['))
            .map(|line| clip(line, MAX_LINE_CHARS)),
        part_index: code.map(|code| code.part).filter(|&part| part != 0xFF),
        completed: index >= STORY_SECTIONS,
        chapter_select: flag(globals, "is-chapter-select"),
        start_section_index: start,
        current_task: raw(globals, "task-subnode-fullname")
            .filter(|&id| id != 0)
            .map(hex),
        story_completed_on: completion("game-completed"),
        chronological_completed_on: completion("spdlc1-completed"),
    }
}

struct StatTable {
    values: HashMap<u64, i64>,
    entries: Vec<StatEntry>,
    unnamed: u32,
}

/// `checkpoint.stats.statInfo`: a hash table of `{statId, value}` buckets.
fn read_stat_table(checkpoint: &Map) -> StatTable {
    let mut table = StatTable {
        values: HashMap::new(),
        entries: Vec::new(),
        unnamed: 0,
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
        match tables::stat_name(id) {
            Some(name) => table.entries.push(StatEntry {
                id: hex(id),
                name,
                value: value.clamp(-9_007_199_254_740_991, 9_007_199_254_740_991),
            }),
            None => table.unnamed = table.unnamed.saturating_add(1),
        }
    }
    table.entries.sort_by_key(|entry| entry.name);
    table
}

fn read_combat(stat: &impl Fn(&str) -> Option<i64>) -> Combat {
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
        best_kill_streak: count("kill-no-death-chain-max", 1_000_000),
        current_kill_streak: count("kill-no-death-chain", 1_000_000),
        best_headshot_streak: count("kill-headshot-max-chain", 1_000_000),
        best_stealth_streak: count("kill-melee-stealth-chain-max", 1_000_000),
        most_kills_one_explosion: count("kill-explosion-max-at-once", 1000),
        deaths: count("death-count", 1_000_000),
        task_deaths: count("task-death-count", 1_000_000),
        shots_fired: count("shots-fired", 100_000_000),
        shots_hit: count("shots-hit", 100_000_000),
        headshot_hits: count("shots-hit-headshot", 100_000_000),
        accuracy_percent: count("hit-ratio", 100),
        reloads: count("reload-count", 100_000_000),
        shoulder_swaps: count("gun-side-switch-count", 100_000_000),
        unscoped_sniper_shots: count("unzoomed-sniper-shots", 100_000_000),
        damage_taken: count("damage-taken", 1_000_000_000),
        ammo_pickups: count("pickup-ammo-count", 100_000_000),
        time_running_seconds: time("time-running"),
        time_in_air_seconds: time("time-in-air"),
        time_standing_still_seconds: time("time-standing-still"),
        distance_running: count("distance-running", 4_294_967_295),
        distance_driving: count("distance-driving", 4_294_967_295),
    }
}

fn read_character(character: &Map) -> Character {
    let in_play = list(character, "perTimelineValid")
        .and_then(|a| a.get(0))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let inventory = list(character, "invChk")
        .filter(|_| in_play)
        .and_then(|timelines| timelines.get(0))
        .and_then(|inventory| inventory.as_map())
        .and_then(|m| list(&m, "items"))
        .map(read_items)
        .unwrap_or_default();
    let held = |name: &str| {
        let id = hex(sid(name));
        inventory
            .iter()
            .find(|item| item.item.id == id)
            .map(|item| item.amount.max(0))
    };
    let upgrades = list(character, "playerUpgrades")
        .and_then(|a| a.get(0))
        .and_then(|v| v.as_map());
    let training_manuals = upgrades
        .and_then(|u| list(&u, "manuals"))
        .map(|a| {
            a.iter(MAX_MANUALS)
                .filter_map(|v| v.as_u64())
                .filter(|&id| id != 0)
                .map(item_id)
                .collect()
        })
        .unwrap_or_default();
    Character {
        health: int(character, "health").unwrap_or(0).clamp(-1000, 100_000),
        supplements: held("player-upgrade-supplements").map(|v| v.min(100_000)),
        parts: held("parts").map(|v| v.min(100_000)),
        inventory,
        weapon_upgrades: read_weapon_upgrades(character),
        training_manuals,
        upgrade_bits: bit_indices(
            words(upgrades.and_then(|u| list(&u, "bits")), 4).into_iter(),
            256,
        ),
    }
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
            let bits: Vec<u8> = bit_indices(std::iter::once(raw(&entry, "bits").unwrap_or(0)), 64)
                .into_iter()
                .filter_map(|b| u8::try_from(b).ok())
                .collect();
            Some(WeaponUpgrades {
                weapon: item_id(id),
                upgrades: u8::try_from(bits.len()).unwrap_or(u8::MAX),
                upgrade_bits: bits,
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

// ---------------------------------------------------------------- no return

fn read_no_return(
    folder: &str,
    source: &Source,
    container: &Container,
    backup_copy: bool,
    root: &Map,
    globals: &Map,
) -> NoReturn {
    let rogue = child(root, "rogue");
    NoReturn {
        folder: folder.to_owned(),
        file: clip(&source.data.relative_path, MAX_PATH_CHARS),
        file_modified_at_ms: source.data.modified_at_ms,
        from_backup: source.from_backup,
        header: header(container),
        integrity: integrity(container, backup_copy, source.params),
        difficulty: read_difficulty(globals),
        run_play_time_seconds: seconds(int(globals, "time-playing").unwrap_or(0)),
        current_run: rogue.map(|rogue| {
            let character = int(&rogue, "rogue-character");
            let bounded = |key: &str, max: i64| int(&rogue, key).map(|v| v.clamp(0, max));
            CurrentRun {
                active: flag(&rogue, "run-active"),
                character_index: character.and_then(|c| u8::try_from(c).ok()),
                character: character.and_then(tables::no_return_character),
                encounter_depth: bounded("encounter-depth", 1000),
                total_score: bounded("total-score", 100_000_000),
                currency: bounded("currency", 100_000_000),
            }
        }),
        leaderboards: rogue.map(|r| read_leaderboards(&r)).unwrap_or_default(),
        achievements: achievements_from(root),
    }
}

/// Every array in `rogue` whose records are runs (`score` and `run-type`).
fn read_leaderboards(rogue: &Map) -> Vec<Leaderboard> {
    let mut boards = Vec::new();
    for (key, value) in rogue.entries().take(MAX_ROGUE_KEYS) {
        let Some(array) = value.as_array() else {
            continue;
        };
        let is_board = array.get(0).and_then(record).is_some_and(|first| {
            get(&first, "score").is_some() && get(&first, "run-type").is_some()
        });
        if !is_board {
            continue;
        }
        let runs = array.iter(MAX_RUNS).filter_map(read_run).collect();
        boards.push(Leaderboard {
            board: RawId {
                id: hex(key),
                name: (key == sid("local-daily-scores")).then_some("local-daily-scores"),
            },
            runs,
        });
        if boards.len() >= MAX_BOARDS {
            break;
        }
    }
    boards
}

fn read_run(value: Value) -> Option<Run> {
    let run = record(value)?;
    let score = int(&run, "score")?;
    let days = int(&run, "date").unwrap_or(0);
    // Empty places of a board are all zero.
    if score <= 0 && days == 0 {
        return None;
    }
    let character = int(&run, "character").unwrap_or(0);
    let run_type = int(&run, "run-type").unwrap_or(0).clamp(0, 255);
    Some(Run {
        score: score.clamp(0, 100_000_000),
        character_index: u8::try_from(character).ok()?,
        character: tables::no_return_character(character),
        difficulty: int(&run, "difficulty").and_then(scale_name),
        run_type,
        daily: run_type == 2,
        date: date_from_days(days),
        duration_seconds: int(&run, "run-duration")
            .and_then(|v| small(v.max(0)))
            .unwrap_or(0)
            .min(100_000_000),
    })
}

/// Days since 1970-01-01 to `YYYY-MM-DD` (Howard Hinnant's algorithm).
fn date_from_days(days: i64) -> Option<String> {
    // 0 is an empty field; 2,932,896 is 9999-12-31.
    if !(1..=2_932_896).contains(&days) {
        return None;
    }
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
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
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

// ------------------------------------------------------------------ profile

fn read_profile(source: &Source) -> Option<Profile> {
    let bytes = read_bytes(source.data, MAX_SAVE_BYTES)?;
    let (container, backup_copy) = open(&bytes)?;
    let root = container.tree.root()?;
    let globals = child(&root, "globals")?;
    let stats = child(&root, "stats");
    let stat_by_id = |id: u64| stats.and_then(|s| s.get(id)).and_then(|v| v.as_i64());
    let stat = |key: &str| stat_by_id(sid(key));
    let counter =
        |value: Option<i64>, max: i64| value.filter(|v| *v >= 0).and_then(|v| small(v.min(max)));
    let mask = |key: &str| bit_indices(std::iter::once(stat(key).unwrap_or(0) as u64), 32);
    let set = |key: &str| stat(key).is_some_and(|v| v != 0);

    let treasures: Option<Vec<u16>> = list(&root, "treasures").map(|flags| {
        flags
            .iter(MAX_TREASURE_FLAGS)
            .enumerate()
            .filter(|(_, v)| v.as_i64().is_some_and(|v| v != 0))
            .filter_map(|(index, _)| u16::try_from(index).ok())
            .collect()
    });

    let weapons: Vec<ProfileWeapon> = child(&root, "collectibles")
        .and_then(|c| list(&c, "weapons"))
        .map(|a| {
            a.iter(MAX_WEAPONS)
                .filter_map(|entry| {
                    let entry = record(entry)?;
                    let id = raw(&entry, "name").filter(|&id| id != 0)?;
                    Some(ProfileWeapon {
                        weapon: item_id(id),
                        found: flag(&entry, "found"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut steam_stats = Vec::new();
    let mut named = Vec::new();
    let mut unnamed = 0u32;
    if let Some(stats) = stats {
        for (id, value) in stats.entries().take(MAX_PROFILE_STATS) {
            let Some(value) = value.as_i64() else {
                continue;
            };
            let value = value.clamp(-9_007_199_254_740_991, 9_007_199_254_740_991);
            let steam = tables::steam_stat(id);
            if let Some(achievement) = steam
                && !steam_stats
                    .iter()
                    .any(|s: &SteamStat| s.achievement == achievement)
            {
                let steam_value = match u64::try_from(value) {
                    Ok(bits) if tables::MASK_STEAM_STATS.contains(&id) => {
                        i64::from(bits.count_ones())
                    }
                    _ => value,
                };
                steam_stats.push(SteamStat {
                    achievement,
                    api_name: hex(id),
                    value,
                    steam_value,
                });
            }
            if value == 0 || named.iter().any(|s: &StatEntry| s.id == hex(id)) {
                continue;
            }
            match tables::stat_name(id) {
                Some(name) => named.push(StatEntry {
                    id: hex(id),
                    name,
                    value,
                }),
                None if steam.is_none() => unnamed = unnamed.saturating_add(1),
                None => {}
            }
        }
    }
    steam_stats.sort_by_key(|s| {
        tables::STEAM_STATS
            .iter()
            .position(|(_, name)| *name == s.achievement)
    });
    named.sort_by_key(|entry| entry.name);

    let completed_on = |key: &str| {
        let bits = int(&globals, key).filter(|v| *v > 0).unwrap_or(0) as u64;
        bit_indices(std::iter::once(bits), tables::DIFFICULTY_SCALE.len())
            .into_iter()
            .filter_map(|bit| tables::DIFFICULTY_SCALE.get(usize::from(bit)).copied())
            .collect::<Vec<_>>()
    };

    let profile = Profile {
        file: clip(&source.data.relative_path, MAX_PATH_CHARS),
        file_modified_at_ms: source.data.modified_at_ms,
        integrity: integrity(&container, backup_copy, source.params),
        story_completed_on: completed_on("game-completed"),
        chronological_completed_on: completed_on("spdlc1-completed"),
        new_game_plus_completed: flag(&globals, "ng-plus-completed"),
        furthest_task: raw(&globals, "max-completed-task-subnode")
            .filter(|&id| id != 0)
            .map(hex),
        collectibles_found: treasures.as_ref().map(|t| count_of(t)),
        counters: ProfileCounters {
            artifacts_and_journal_entries: counter(stat("trophy-artifacts-found"), 1000),
            trading_cards: counter(stat_by_id(tables::TRADING_CARDS_STAT), 1000),
            coins: counter(stat("trophy-coins-found"), 1000),
            training_manuals: counter(stat("trophy-manuals-found"), 1000),
            workbenches: counter(stat_by_id(tables::WORKBENCHES_STAT), 1000),
            player_upgrades: counter(stat_by_id(tables::PLAYER_UPGRADES_STAT), 1000),
            locations_visited: counter(stat("trophy-all-locations-visited"), 1000),
            collectibles_picked_up: counter(stat("pick-up-treasure"), 100_000),
            weapons_found: u32::try_from(weapons.iter().filter(|w| w.found).count()).unwrap_or(0),
            kills: counter(stat("kill-total-profile"), 100_000_000),
            games_finished: counter(stat("trophy-finish-game"), 100_000),
            grounded_finished: counter(stat("trophy-finish-grounded"), 100_000),
            permadeath_finished: counter(stat("trophy-finish-permadeath"), 100_000),
        },
        totals: PROFILE_TOTALS,
        safes: mask("safes-found"),
        workbenches: mask("workbenches-found"),
        items_crafted: mask("trophy-craft-everything"),
        weapons,
        skill_tree_complete: set("trophy-complete-skill-tree"),
        all_guns_found: set("trophy-find-all-guns"),
        first_weapon_upgrade: set("trophy-first-weapon-upgrade"),
        all_guns_fully_upgraded: set("trophy-fully-upgrade-all-guns"),
        steam_stats,
        unlocks: read_unlocks(&globals),
        stats: named,
        unnamed_stats: unnamed.min(4096),
    };
    Some(profile)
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
    }
}
