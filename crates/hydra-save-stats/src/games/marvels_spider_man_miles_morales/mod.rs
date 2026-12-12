//! Marvel's Spider-Man: Miles Morales (PC, Steam app 1817190).
//!
//! Files: `slot<N>-s.save` (autosave of slot N), `slot<N>-s-manual-<M>.save` and the
//! account-wide `-userprefs.save`, in `Documents/Marvel's Spider-Man Miles Morales/<user id>/`
//! (`.backupNN` copies are skipped). Each is a DAT1 container (version 8, no checksum, the
//! declared size equals the file length) with 25 or 26 sections, one per game system, tagged
//! with the CRC-32 of the system name. The layout is the Remastered one with these
//! differences, all found by corpus analysis:
//!
//! - Serialized objects store one padding byte for zero-count fields that are not arrays
//!   (`PreorderWeaponInfo`), so they are read with `Dat1::objects_in_padded`. With that rule
//!   the checkpoint object has a stable `PlayerLevel` and the objective system decodes whole.
//! - `Progression` is version 12 (126 unlocks); see `binary.rs`.
//! - `MissionSystem` is a fixed stub; mission progress lives in the objective system
//!   (tag 0x21a6159f): `SystemData.Obj` (campaign, act) and a graph table whose mission nodes
//!   carry `SaveHash`, `MissionState` and `CompletedCount`, and whose objective nodes carry
//!   `ObjectiveState`.
//! - `ChallengeSystem` (Spider-Training) entries are 10 bytes (an extra flag byte).
//! - `RandomCrimeSystem` is version 11 with 16 crime type slots; its completed list sits at
//!   the end of the section.
//! - A second prefab system (tag 0x4d5e1f34) has 11 types with at most one placement each.
//!
//! Achievement state files found in the snapshot (`achievements.ini` with `[name]` sections
//! holding `Achieved` and `UnlockTime`, or `achievements.json` with `{name: {earned,
//! earned_time}}`) are read as well.
//!
//! Sources (facts only, no code copied): the container and object layout of
//! `formats/insomniac_dat1.rs`; unlock names partly match `tools/assets/perk_ids.txt` of
//! github.com/Masacaai/MSMR-Modding (GPL-3.0, names only); game limits from the guides listed
//! in the crate report (PowerPyx, GamePressure, TheSixthAxis, GamingBolt). In-game names of
//! unlocks: TheSixthAxis and GamesHedge skills guides, GamePressure suit list, Ginx suit
//! guide, GamingBolt gadget upgrade, suit mod and visor mod guide (see `names.rs`). Trophy
//! counter titles and targets: the Steam global achievements page of app 1817190.
//!
//! Item config ids (loadout slots, hero inventory items, `CurrentSuit`) are named through
//! tables of game-wide asset ids matched across the corpus saves, only where the match is
//! unique: owned-with (one unlock owned in exactly the saves holding the id), equipped-in
//! (one unlock of the loadout slot's category) and equipped-with (`CurrentSuit` worn with a
//! single slot-0 suit item). See `names::CONFIG_UNLOCKS` and `names::CURRENT_SUITS`.

mod binary;
mod names;

use serde::Serialize;

use crate::bytes::strip_bom;
use crate::formats::insomniac_dat1::{
    Budget, Dat1, MAX_FILE_BYTES, Object, Value, name_hash, snake_case,
};
use crate::source::SaveFile;

use names::{
    ACTIVITY_TOKENS, BENCHMARKS, Category, DISTRICTS, MISSIONS, SKILL_TREE_SIZE, SKILL_TREES,
    TECH_PARTS, TROPHIES, UNLOCK_TABLE_SIZE, UNLOCKS, collectible_kind, config_unlock,
    current_suit_unlock, loadout_kind, unlock_category, unlock_display_name,
};

pub const GAME: crate::Game = crate::Game {
    slug: "marvels-spider-man-miles-morales",
    contract_version: 1,
    steam_app_ids: &["1817190"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const SECTION_CHECKPOINT: u32 = 0xd436_a987;
const SECTION_SEGMENTS: u32 = 0x1cea_6ceb;
const SECTION_PROGRESSION: u32 = 0x586e_01a8;
const SECTION_HERO: u32 = 0x00d0_a9df;
const SECTION_OBJECTIVES: u32 = 0x21a6_159f;
const SECTION_CHALLENGES: u32 = 0x43e0_a1be;
const SECTION_LANDMARKS: u32 = 0xa026_eedb;
const SECTION_COMBAT_CHALLENGES: u32 = 0xcd38_88a8;
const SECTION_BENCHMARKS: u32 = 0x00d6_f8fc;
const SECTION_TROPHIES: u32 = 0xeccb_a896;
const SECTION_COLLECTIBLES: u32 = 0x0185_f188;
const SECTION_ACTIVITY_PREFABS: u32 = 0x4d5e_1f34;
const SECTION_CRIMES: u32 = 0xa2be_d772;
const SECTION_DISTRICTS: u32 = 0xb9c7_aeb6;

/// Inventory item types (CRC-32 of the class name).
const ITEM_PERK: u32 = 0xa7e9_7888;
const ITEM_WEAPON: u32 = 0xa89e_9c3c;
const ITEM_COUNTED: u32 = 0xc69d_8b53;
const ITEM_E31F: u32 = 0xe31f_b216;
const ITEM_7F81: u32 = 0x7f81_a0ae;

/// Unset combat challenge times are written as 1e30.
const NO_TIME: f64 = 1e29;
/// A crime type never completed keeps its best time at the default 300 s (or -1 when unused).
const CRIME_DEFAULT_TIME: f64 = 300.0;
/// Achievement files past this size are not read; a full one is about 5 KB.
const MAX_ACHIEVEMENT_BYTES: u64 = 1024 * 1024;
/// The game has 50 achievements.
const MAX_ACHIEVEMENTS: usize = 50;
const MAX_MISSIONS: usize = 128;

const DIFFICULTIES: [&str; 5] = [
    "friendly_neighborhood",
    "friendly",
    "amazing",
    "spectacular",
    "ultimate",
];

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    slots: Vec<Slot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile: Option<Profile>,
    /// Steam achievement state written next to the game, when the snapshot has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    achievements: Option<Achievements>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Profile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    new_game_plus_unlocked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 31)))]
    last_slot: Option<u64>,
    /// A linked PlayStation Network account grants bonus content.
    #[serde(skip_serializing_if = "Option::is_none")]
    psn_account_linked: Option<bool>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Achievements {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    file: String,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["ini", "json"])))]
    format: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    unlocked: u32,
    /// Unlocked achievements by Steam API name, in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 50)))]
    entries: Vec<Achievement>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Achievement {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[ -~]{1,64}$")))]
    id: String,
    /// Unix seconds. The PC release is 2022-11-18; 2020-01-01 to 2100 is a sanity window
    /// for wrong clocks.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_577_836_800_u64, max = 4_102_444_800_u64))
    )]
    unlocked_at: Option<u64>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 31)))]
    slot: u32,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["autosave", "manual"])))]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    manual_index: Option<u32>,
    /// The game's own save time, local time of the player's PC, to the minute.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])T([01]\d|2[0-3]):[0-5]\d$"
        ))
    )]
    saved_at: Option<String>,
    /// The title the load menu shows (the current mission or area, in the game's language).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    save_title: Option<String>,
    integrity: Integrity,
    started: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100.0)))]
    completion_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 360_000_000)))]
    playtime_seconds: Option<u64>,
    /// Level cap 20 in a first playthrough, 30 in New Game+.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 30)))]
    level: Option<u64>,
    /// XP stops at the level cap: 93,500 at level 20 in a first playthrough (every such
    /// corpus save), about 157k at level 30 in New Game+; 200,000 leaves room above that.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200_000)))]
    xp: Option<u64>,
    /// One point per level-up (29 at most) plus bonus points; 64 is a sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    skill_points_unspent: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["friendly_neighborhood", "friendly", "amazing", "spectacular", "ultimate"])))]
    difficulty: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["friendly_neighborhood", "friendly", "amazing", "spectacular", "ultimate"])))]
    lowest_difficulty: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    new_game_plus: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    new_game_plus_unlocked: Option<bool>,
    /// A New Game+ slot that has not left the prologue yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    new_game_plus_new_game: Option<bool>,
    /// `CurrentSuit` of the checkpoint, hex: an asset id of the worn suit. It is not the item
    /// id of loadout slot 0 (13 distinct values in the corpus against 12 slot-0 ids) and no
    /// public table names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    current_suit_id: Option<String>,
    /// The suit `currentSuitId` stands for (see `names::CURRENT_SUITS`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    current_suit: Option<&'static str>,
    /// Non-empty loadout slots of the progression system, in slot order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    loadout: Vec<LoadoutSlot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    story: Option<Story>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unlocks: Option<Unlocks>,
    #[serde(skip_serializing_if = "Option::is_none")]
    currencies: Option<Currencies>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inventory: Option<Inventory>,
    /// Open-world collectibles by prefab type, with placed and collected counts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    collectibles: Vec<Collectible>,
    /// The second prefab system: 10 one-off placements, one per type (most likely the
    /// Friendly Neighborhood app requests or the sound samples; both number 10).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    activity_prefabs: Vec<Collectible>,
    #[serde(skip_serializing_if = "Option::is_none")]
    crimes: Option<Crimes>,
    /// The nine Spider-Training challenges.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    spider_training: Vec<Challenge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    combat_challenges: Option<CombatChallenges>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    benchmarks: Vec<Benchmark>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    trophy_counters: Vec<TrophyCounter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    landmarks: Option<Landmarks>,
    #[serde(skip_serializing_if = "Option::is_none")]
    districts: Option<Districts>,
    /// Play-time segments the save keeps: the playthrough, the session and the mission,
    /// objective, crime or app task in progress (finished missions keep no time).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    segments: Vec<Segment>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct LoadoutSlot {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 31)))]
    slot: u32,
    /// What the slot holds, where the corpus verifies it (slots 0, 1, 2, 7 and 8).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["suit", "suit_mod", "visor_mod"])))]
    kind: Option<&'static str>,
    /// Item config asset id, hex; a hero inventory item carries the same id.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    config_id: String,
    /// Progression unlock the id stands for (see `names::CONFIG_UNLOCKS`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 125)))]
    unlock_index: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Segment {
    /// `SegmentType`, snake case.
    #[serde(rename = "type")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    kind: String,
    /// `SegmentName`: the internal mission, objective or crime name, or the segment kind.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_ .'-]{1,64}$"))
    )]
    name: String,
    /// `ParentSegmentName` (objectives name their mission).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_ .'-]{1,64}$"))
    )]
    parent: Option<String>,
    /// Seconds spent in the segment so far. 10,000,000 s (about 116 days) is a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 10_000_000.0)))]
    duration_seconds: f64,
    /// Playthrough clock when the segment started, seconds; same sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 10_000_000.0)))]
    start_seconds: f64,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Integrity {
    /// The format has no checksum or signature; this is always false.
    #[cfg_attr(feature = "schemas", schemars(extend("const" = false)))]
    checksum_present: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 8)))]
    container_version: u32,
    size_matches: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    sections: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    sections_out_of_bounds: u32,
    /// The sections this parser reads decoded with their declared counts.
    progression_decoded: bool,
    inventory_decoded: bool,
    objectives_decoded: bool,
    collectibles_decoded: bool,
    crimes_decoded: bool,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Story {
    /// `CurrentCampaign`, the campaign asset name (`kI31Base`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    campaign: Option<String>,
    /// `CurrentAct`; `act_any` is the prologue and the start of a New Game+ run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["act_any", "act_1", "act_2", "act_3", "post_game"])))]
    act: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    active_mission: Option<Named>,
    /// Main story missions (`GP_A<act>_*`, 19 named) completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    main_missions_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    main_missions_total: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    missions_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    missions_available: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    missions_total: u32,
    /// Mission nodes not inactive.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    missions: Vec<Mission>,
    /// Objective nodes of the mission graphs the save keeps (only active and recently
    /// played missions keep theirs).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    objectives_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    objectives_total: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Mission {
    /// CRC-32 of the internal mission name.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4_294_967_295_u32)))]
    id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["main", "spider_training", "base", "side", "collectible_quest"])))]
    group: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["available", "active", "complete_cleaning", "complete_finished"])))]
    state: &'static str,
    /// Times the mission was finished (replays count); no cap is known, 1000 is a sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    completed_count: Option<u64>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Named {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4_294_967_294_u32)))]
    id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Unlocks {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    owned: u32,
    /// Unlocked for purchase but not bought yet.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    purchasable: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    total: u32,
    /// Owned per category; only when the table has its known 126 entries.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 7)))]
    categories: Vec<CategoryProgress>,
    /// Skills owned per skill tree; only when the table has its known 126 entries.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    skill_trees: Vec<SkillTree>,
    /// Owned or purchasable entries only.
    #[cfg_attr(feature = "schemas", schemars(length(max = 400)))]
    entries: Vec<Unlock>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct CategoryProgress {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["skill_tree", "ability", "challenge_skill", "suit", "gadget", "visor_mod", "suit_mod"])))]
    category: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 26)))]
    owned: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 26)))]
    total: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct SkillTree {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["combat", "venom", "camouflage"])))]
    tree: &'static str,
    /// Each tree has 8 skills, one of them New Game+ only.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8)))]
    owned: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 8)))]
    total: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Unlock {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 399)))]
    index: u32,
    id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
    /// The in-game name (see `names::unlock_display_name` for how each is placed).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    display_name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["skill_tree", "ability", "challenge_skill", "suit", "gadget", "visor_mod", "suit_mod"])))]
    category: Option<&'static str>,
    owned: bool,
    purchasable: bool,
    /// Raw flag byte; 4 marks an unlock the game granted (story, New Game+ carry-over).
    flags: u8,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Currencies {
    /// Inferred from when the item first appears (see `names.rs`). No cap is published;
    /// 9,999 is a sanity bound (all upgrades together cost a few hundred).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9_999)))]
    activity_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9_999)))]
    tech_parts: Option<u32>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Inventory {
    /// Skills, mods and gadget upgrades the hero holds.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    perks: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    gadgets: u32,
    /// Item type 0xe31fb216 (one per owned suit and a few more).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    items_e31fb216: u32,
    /// Item type 0x7f81a0ae (grows with suits).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    items_7f81a0ae: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    total_items: u32,
    /// Items per inventory, in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    inventories: Vec<InventoryBlock>,
    /// Counted items (currencies and consumables).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    counted: Vec<CountedItem>,
    /// Non-empty fixed slots of the main inventory (gadget charges and similar).
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    slots: Vec<CountedItem>,
    /// Every item with a config id, in file order. Type 0x52901b7a inventory items
    /// (0xf6ad1389) use another layout and are only counted.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    items: Vec<HeroItem>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct HeroItem {
    /// Inventory type, hex.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{8}$")))]
    inventory: String,
    /// `perk` (skills, mods, gadget upgrades), `gadget`, `counted` (currencies), or the raw
    /// item type in hex (0xe31fb216 holds suits and gadgets, 0x7f81a0ae suits).
    #[serde(rename = "type")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(perk|gadget|counted|[0-9a-f]{8})$"))
    )]
    kind: String,
    /// Config asset id, hex.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    config_id: String,
    /// Progression unlock the id stands for (see `names::CONFIG_UNLOCKS`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 125)))]
    unlock_index: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
    /// Count of a counted item.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9_999)))]
    count: Option<u32>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct InventoryBlock {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{8}$")))]
    kind: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    items: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct CountedItem {
    /// The 8-byte config asset id, hex.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["activity_tokens", "tech_parts"])))]
    name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9_999)))]
    count: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Collectible {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 63)))]
    type_index: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["time_capsules", "underground_caches", "postcards"])))]
    kind: Option<&'static str>,
    /// The game has 69 collectibles in all; 100 per type is a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    collected: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    placed: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 9)))]
    districts: Vec<DistrictProgress>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct DistrictProgress {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["midtown", "hells_kitchen", "greenwich_village", "chinatown", "financial_district", "harlem", "upper_east_side", "upper_west_side", "central_park"])))]
    district: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    collected: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    placed: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Crimes {
    /// Completed crime instances; no game cap is known, so the bound is a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    completed: u32,
    /// Crime type slots with a completion or a best time, by raw type index.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    types: Vec<CrimeTypeProgress>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 9)))]
    districts: Vec<DistrictCrimes>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct CrimeTypeProgress {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 63)))]
    type_index: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    completed: u32,
    /// Fastest completion; the game writes 300 s until the first one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 300.0)))]
    best_seconds: Option<f64>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct DistrictCrimes {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["midtown", "hells_kitchen", "greenwich_village", "chinatown", "financial_district", "harlem", "upper_east_side", "upper_west_side", "central_park"])))]
    district: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    completed: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Challenge {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4_294_967_295_u32)))]
    id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
    /// Best result: seconds for traversal and stealth, a score for combat (corpus scale).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    best_value: u32,
    /// 0 none, 1 to 3 the medal tier.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    tier: u8,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct CombatChallenges {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    total: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    entries: Vec<CombatChallenge>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct CombatChallenge {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4_294_967_295_u32)))]
    id: u32,
    /// Enemy bases are `OM_BASE_*`; the faction crimes are `ROX ...` and `UND ...`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
    completed: bool,
    /// No game cap is known; one day is a sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 86_400.0)))]
    best_seconds: Option<f64>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32)))]
    objectives_completed: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Benchmark {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4_294_967_295_u32)))]
    id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1e15)))]
    value: f64,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct TrophyCounter {
    /// `NameHash` of the trophy.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4_294_967_295_u32)))]
    trophy_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    trophy: Option<&'static str>,
    /// The Steam achievement title.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    title: Option<&'static str>,
    /// The count the achievement asks for (Steam description).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100)))]
    target: Option<u32>,
    /// The counter field, snake case (`kill_count`, `enemy_count`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,48}$")))]
    counter: String,
    /// Counter trophies need 10 to 100; 1,000,000 is a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    value: u64,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Landmarks {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    discovered: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    on_map: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    total: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Districts {
    /// Districts open on the map (all nine open together once Act 1 ends).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    unlocked: u32,
    /// The byte after the district flags (meaning unknown).
    extra_flag: bool,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut slots: Vec<(Option<i64>, Slot)> = Vec::new();
    let mut profile = None;
    let mut achievements: Option<Achievements> = None;
    for file in files {
        let name = file.file_name();
        if name == "achievements.ini" || name == "achievements.json" {
            let Ok(bytes) = file.read_prefix(MAX_ACHIEVEMENT_BYTES) else {
                continue;
            };
            let parsed = if name.ends_with(".ini") {
                achievements_ini(&bytes, &file.relative_path)
            } else {
                achievements_json(&bytes, &file.relative_path)
            };
            if let Some(parsed) = parsed {
                let better = achievements
                    .as_ref()
                    .is_none_or(|current| parsed.entries.len() > current.entries.len());
                if better {
                    achievements = Some(parsed);
                }
            }
            continue;
        }
        let Some(stem) = name.strip_suffix(".save") else {
            continue;
        };
        let Ok(bytes) = file.read_prefix(MAX_FILE_BYTES) else {
            continue;
        };
        if stem == "-userprefs" {
            profile = read_profile(&bytes, &file.relative_path).or(profile);
            continue;
        }
        let Some((slot, manual_index)) = slot_kind(stem) else {
            continue;
        };
        let Some(parsed) = read_slot(&bytes, &file.relative_path, slot, manual_index) else {
            continue;
        };
        // Two copies of one file (two account folders): keep the newest.
        match slots.iter_mut().find(|(_, s)| s.file == parsed.file) {
            Some(existing) if existing.0 < file.modified_at_ms => {
                *existing = (file.modified_at_ms, parsed)
            }
            Some(_) => {}
            None => slots.push((file.modified_at_ms, parsed)),
        }
    }
    let achievements = achievements.filter(|a| !a.entries.is_empty());
    if slots.is_empty() && profile.is_none() && achievements.is_none() {
        return None;
    }
    let mut slots: Vec<Slot> = slots.into_iter().map(|(_, slot)| slot).collect();
    slots.sort_by_key(|a| (a.slot, a.manual_index));
    slots.truncate(64);
    serde_json::to_value(Document {
        slots,
        profile,
        achievements,
    })
    .ok()
}

/// `slot0-s` is the slot's autosave, `slot0-s-manual-2` a manual save of that slot.
fn slot_kind(stem: &str) -> Option<(u32, Option<u32>)> {
    let (slot, rest) = stem.strip_prefix("slot")?.split_once("-s")?;
    let slot = slot.parse().ok().filter(|slot| *slot < 32)?;
    match rest {
        "" => Some((slot, None)),
        _ => Some((
            slot,
            Some(
                rest.strip_prefix("-manual-")?
                    .parse()
                    .ok()
                    .filter(|index| *index < 100)?,
            ),
        )),
    }
}

fn read_profile(bytes: &[u8], file: &str) -> Option<Profile> {
    let dat1 = Dat1::parse(bytes)?;
    let objects = dat1.objects_padded();
    let prefs = objects
        .iter()
        .find(|object| object.get("NewGamePlusUnlocked").is_some())?;
    Some(Profile {
        file: file.to_owned(),
        new_game_plus_unlocked: prefs.bool("NewGamePlusUnlocked"),
        last_slot: prefs.u64("LastSlot").filter(|slot| *slot < 32),
        psn_account_linked: prefs.bool("PSNAccountLinked"),
    })
}

fn achievements_ini(bytes: &[u8], file: &str) -> Option<Achievements> {
    let text = std::str::from_utf8(strip_bom(bytes)).ok()?;
    let mut entries: Vec<Achievement> = Vec::new();
    let mut current: Option<(&str, bool, Option<u64>)> = None;
    let finish = |current: Option<(&str, bool, Option<u64>)>, entries: &mut Vec<Achievement>| {
        if let Some((id, true, time)) = current {
            push_achievement(entries, id, time);
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if let Some(section) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            finish(current.take(), &mut entries);
            current = (section != "SteamAchievements").then_some((section, false, None));
            continue;
        }
        let (Some(entry), Some((key, value))) = (current.as_mut(), line.split_once('=')) else {
            continue;
        };
        match key.trim() {
            "Achieved" => entry.1 = value.trim() == "1",
            "UnlockTime" => entry.2 = value.trim().parse().ok(),
            _ => {}
        }
    }
    finish(current.take(), &mut entries);
    Some(Achievements {
        file: file.to_owned(),
        format: "ini",
        unlocked: u32::try_from(entries.len()).ok()?,
        entries,
    })
}

fn achievements_json(bytes: &[u8], file: &str) -> Option<Achievements> {
    let value: serde_json::Value = serde_json::from_slice(strip_bom(bytes)).ok()?;
    let mut entries = Vec::new();
    for (id, state) in value.as_object()? {
        if state.get("earned").and_then(serde_json::Value::as_bool) == Some(true) {
            let time = state.get("earned_time").and_then(serde_json::Value::as_u64);
            push_achievement(&mut entries, id, time);
        }
    }
    Some(Achievements {
        file: file.to_owned(),
        format: "json",
        unlocked: u32::try_from(entries.len()).ok()?,
        entries,
    })
}

fn push_achievement(entries: &mut Vec<Achievement>, id: &str, time: Option<u64>) {
    let valid = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| (0x20..0x7f).contains(&b));
    if !valid || entries.len() >= MAX_ACHIEVEMENTS || entries.iter().any(|a| a.id == id) {
        return;
    }
    entries.push(Achievement {
        id: id.to_owned(),
        unlocked_at: time.filter(|t| (1_577_836_800..=4_102_444_800).contains(t)),
    });
}

fn section_objects<'a>(dat1: &Dat1<'a>, tag: u32) -> Vec<Object<'a>> {
    let Some(section) = dat1.sections.iter().find(|section| section.tag == tag) else {
        return Vec::new();
    };
    dat1.objects_in_padded(section, &mut Budget::new())
}

/// Decodes the section's objects and keeps the first one with `field`, by value.
fn first_object<'a>(dat1: &Dat1<'a>, tag: u32, field: &str) -> Option<Object<'a>> {
    section_objects(dat1, tag)
        .into_iter()
        .find(|object| object.get(field).is_some())
}

fn read_slot(bytes: &[u8], file: &str, slot: u32, manual_index: Option<u32>) -> Option<Slot> {
    let dat1 = Dat1::parse(bytes)?;
    let checkpoint_objects = section_objects(&dat1, SECTION_CHECKPOINT);
    let save = checkpoint_objects
        .iter()
        .find(|object| object.get("GamePercent").is_some());
    let segments = section_objects(&dat1, SECTION_SEGMENTS);
    let objective_system = section_objects(&dat1, SECTION_OBJECTIVES)
        .into_iter()
        .find(|object| {
            object.get("GraphDataTable").is_some() || object.get("SystemData").is_some()
        });

    let progression = dat1
        .section(SECTION_PROGRESSION)
        .and_then(binary::progression);
    let inventories = dat1.section(SECTION_HERO).and_then(binary::inventories);
    let collectibles = dat1
        .section(SECTION_COLLECTIBLES)
        .and_then(|section| binary::prefabs(section, 6));
    let activity_prefabs = dat1
        .section(SECTION_ACTIVITY_PREFABS)
        .and_then(|section| binary::prefabs(section, 8));
    let crimes = dat1.section(SECTION_CRIMES).and_then(binary::crimes);

    let active_mission = save
        .and_then(|save| save.u64("ActiveMissionHash"))
        .and_then(|hash| u32::try_from(hash).ok())
        .filter(|hash| *hash != 0 && *hash != u32::MAX)
        .map(|id| Named {
            id,
            name: mission_name(id),
        });
    let story = objective_system
        .as_ref()
        .map(|system| story(system, active_mission));

    let integrity = Integrity {
        checksum_present: false,
        container_version: dat1.version,
        size_matches: dat1.size_matches(),
        sections: u32::try_from(dat1.sections.len()).unwrap_or(u32::MAX),
        sections_out_of_bounds: u32::try_from(dat1.sections_out_of_bounds).unwrap_or(u32::MAX),
        progression_decoded: progression.is_some(),
        inventory_decoded: inventories.is_some(),
        objectives_decoded: story.is_some(),
        collectibles_decoded: collectibles.is_some(),
        crimes_decoded: crimes.is_some(),
    };
    let started = save.and_then(|save| save.bool("GameStarted")) == Some(true)
        || dat1.section(SECTION_HERO).is_some();
    let inventory = inventories
        .as_ref()
        .map(|inventories| inventory(inventories, progression.as_ref()));
    let currencies = inventory.as_ref().map(|inventory| Currencies {
        activity_tokens: counted(inventory, "activity_tokens"),
        tech_parts: counted(inventory, "tech_parts"),
    });

    Some(Slot {
        file: file.to_owned(),
        slot,
        kind: if manual_index.is_some() {
            "manual"
        } else {
            "autosave"
        },
        manual_index,
        saved_at: save
            .and_then(|save| save.u64("LastSaveTime"))
            .and_then(packed_time),
        save_title: save.and_then(save_title),
        integrity,
        started,
        completion_percent: save
            .and_then(|save| save.get("GamePercent"))
            .and_then(completion_percent),
        playtime_seconds: segments.iter().find_map(playthrough_seconds),
        level: save
            .and_then(|save| save.u64("PlayerLevel"))
            .filter(|level| *level > 0),
        xp: progression.as_ref().map(|p| u64::from(p.xp)),
        skill_points_unspent: progression.as_ref().map(|p| u64::from(p.skill_points)),
        difficulty: save
            .and_then(|save| save.u64("SlotDifficulty"))
            .and_then(difficulty_name),
        lowest_difficulty: save
            .and_then(|save| save.u64("LowestDifficultyEverSet"))
            .and_then(difficulty_name),
        new_game_plus: save.and_then(|save| save.bool("NewGamePlus")),
        new_game_plus_unlocked: save.and_then(|save| save.bool("NewGamePlusUnlocked")),
        new_game_plus_new_game: save.and_then(|save| save.bool("NewGamePlusNewGame")),
        current_suit_id: save
            .and_then(|save| save.u64("CurrentSuit"))
            .filter(|id| *id != 0)
            .map(|id| format!("{id:016x}")),
        current_suit: save
            .and_then(|save| save.u64("CurrentSuit"))
            .and_then(current_suit_unlock)
            .and_then(|index| unlock_label(progression.as_ref(), index)),
        loadout: progression.as_ref().map(loadout).unwrap_or_default(),
        story,
        unlocks: progression.as_ref().map(unlocks),
        currencies,
        inventory,
        collectibles: collectibles
            .as_ref()
            .map(|prefabs| prefab_progress(prefabs, collectible_kind))
            .unwrap_or_default(),
        activity_prefabs: activity_prefabs
            .as_ref()
            .map(|prefabs| prefab_progress(prefabs, |_| None))
            .unwrap_or_default(),
        crimes: crimes.as_ref().map(crime_progress),
        spider_training: dat1
            .section(SECTION_CHALLENGES)
            .and_then(binary::challenges)
            .map(spider_training)
            .unwrap_or_default(),
        combat_challenges: first_object(&dat1, SECTION_COMBAT_CHALLENGES, "Challenges")
            .and_then(combat_challenges),
        benchmarks: first_object(&dat1, SECTION_BENCHMARKS, "Benchmarks")
            .map(benchmarks)
            .unwrap_or_default(),
        trophy_counters: first_object(&dat1, SECTION_TROPHIES, "Trophies")
            .map(trophy_counters)
            .unwrap_or_default(),
        landmarks: first_object(&dat1, SECTION_LANDMARKS, "LandmarkData").and_then(landmarks),
        districts: dat1
            .section(SECTION_DISTRICTS)
            .and_then(binary::districts)
            .map(|(unlocked, extra_flag)| Districts {
                unlocked,
                extra_flag,
            }),
        segments: segments.iter().flat_map(segment_list).take(64).collect(),
    })
}

/// `year << 20 | month << 16 | day << 11 | hour << 6 | minute`, in the PC's local time.
fn packed_time(value: u64) -> Option<String> {
    let year = value >> 20;
    let month = (value >> 16) & 0xf;
    let day = (value >> 11) & 0x1f;
    let hour = (value >> 6) & 0x1f;
    let minute = value & 0x3f;
    let valid = (2020..=2100).contains(&year)
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60;
    valid.then(|| format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}"))
}

/// `SaveFilename` is a fixed 256-byte character array, NUL-terminated.
fn save_title(save: &Object<'_>) -> Option<String> {
    let chars = save.array("SaveFilename")?;
    let bytes: Vec<u8> = chars
        .iter()
        .map_while(|value| value.as_u64().and_then(|v| u8::try_from(v).ok()))
        .take_while(|byte| *byte != 0)
        .take(256)
        .collect();
    let text = std::str::from_utf8(&bytes).ok()?.trim();
    (!text.is_empty() && !text.chars().any(char::is_control)).then(|| text.to_owned())
}

/// `GamePercent` is a 0..1 float, written as the integer 0 or 1 at 0 % and 100 %.
fn completion_percent(value: &Value<'_>) -> Option<f64> {
    let value = match value {
        Value::Float(value) => *value,
        Value::Unsigned(value @ (0 | 1)) => *value as f64,
        _ => return None,
    };
    (0.0..=1.0)
        .contains(&value)
        .then(|| (value * 1000.0).round() / 10.0)
}

/// Segment names are game identifiers; anything else is dropped.
fn segment_text(text: &str) -> Option<String> {
    let valid = !text.is_empty()
        && text.len() <= 64
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " _.'-".contains(c));
    valid.then(|| text.to_owned())
}

fn segment_list(segments: &Object<'_>) -> Vec<Segment> {
    let Some(table) = segments.object("Segments") else {
        return Vec::new();
    };
    let seconds = |value: Option<f64>| {
        value
            .filter(|seconds| (0.0..=10_000_000.0).contains(seconds))
            .map(round2)
    };
    table
        .objects()
        .take(64)
        .filter_map(|segment| {
            let kind = match segment.str("SegmentType")? {
                "FNTask" => "fnsm_task".to_owned(),
                other => snake_case(other),
            };
            if kind.is_empty() || kind.len() > 32 {
                return None;
            }
            Some(Segment {
                kind,
                name: segment_text(segment.str("SegmentName")?)?,
                parent: segment.str("ParentSegmentName").and_then(segment_text),
                duration_seconds: seconds(segment.f64("Duration"))?,
                start_seconds: seconds(segment.f64("StartTime"))?,
            })
        })
        .collect()
}

fn loadout(progression: &binary::Progression) -> Vec<LoadoutSlot> {
    let known_layout = progression.entries.len() == UNLOCK_TABLE_SIZE;
    progression
        .loadout
        .iter()
        .enumerate()
        .take(32)
        .filter(|(_, config)| **config != 0)
        .map(|(slot, config)| {
            let index = known_layout.then(|| config_unlock(*config)).flatten();
            LoadoutSlot {
                slot: u32::try_from(slot).unwrap_or(u32::MAX),
                kind: known_layout.then(|| loadout_kind(slot)).flatten(),
                config_id: format!("{config:016x}"),
                unlock_index: index.and_then(|index| u32::try_from(index).ok()),
                name: index.and_then(|index| unlock_label(Some(progression), index)),
            }
        })
        .collect()
}

/// The display name of unlock `index`, else its recovered internal name; only for the known
/// 126-entry table, which the config id tables assume.
fn unlock_label(progression: Option<&binary::Progression>, index: usize) -> Option<&'static str> {
    let progression = progression.filter(|p| p.entries.len() == UNLOCK_TABLE_SIZE)?;
    unlock_display_name(index).or_else(|| {
        let id = progression.entries.get(index)?.id;
        UNLOCKS
            .iter()
            .find(|name| name_hash(name.as_bytes()) == id)
            .copied()
    })
}

fn playthrough_seconds(segments: &Object<'_>) -> Option<u64> {
    segments
        .object("Segments")?
        .objects()
        .filter(|segment| segment.str("SegmentType") == Some("Playthrough"))
        .filter_map(|segment| segment.f64("Duration"))
        .filter(|seconds| *seconds >= 0.0 && *seconds < 1e12)
        .map(|seconds| seconds as u64)
        .max()
}

fn difficulty_name(level: u64) -> Option<&'static str> {
    DIFFICULTIES.get(usize::try_from(level).ok()?).copied()
}

fn mission_name(id: u32) -> Option<&'static str> {
    MISSIONS
        .iter()
        .find(|name| name_hash(name.as_bytes()) == id)
        .copied()
}

fn mission_group(name: &str) -> Option<&'static str> {
    if name.starts_with("GP_A") {
        Some("main")
    } else if name.starts_with("CHALLENGE_SC_") {
        Some("spider_training")
    } else if name.starts_with("OM_BASE_") {
        Some("base")
    } else if name.starts_with("OM_SH_") {
        Some("side")
    } else if name.ends_with("_WRAP_UP") && name.starts_with("OM_") {
        Some("collectible_quest")
    } else {
        None
    }
}

fn mission_state(state: &str) -> Option<&'static str> {
    Some(match state {
        "kAvailable" => "available",
        "kActive" => "active",
        "kCompleteCleaning" => "complete_cleaning",
        "kCompleteFinished" => "complete_finished",
        _ => return None,
    })
}

fn act_name(act: &str) -> Option<&'static str> {
    Some(match act {
        "kActAny" => "act_any",
        "kAct1" => "act_1",
        "kAct2" => "act_2",
        "kAct3" => "act_3",
        "kPostGP" => "post_game",
        _ => return None,
    })
}

fn story(system: &Object<'_>, active_mission: Option<Named>) -> Story {
    let data = system.path(&["SystemData", "Obj"]);
    let mut missions = Vec::new();
    let mut missions_total = 0u32;
    let mut main_total = 0u32;
    let mut objectives_completed = 0u32;
    let mut objectives_total = 0u32;
    let graphs = system.object("GraphDataTable");
    for (_, graph) in graphs.into_iter().flat_map(Object::entries) {
        let nodes = graph.object("NodeDataTable");
        for (_, node) in nodes.into_iter().flat_map(Object::entries) {
            let Some(node) = node.path(&["NodeData", "Obj"]) else {
                continue;
            };
            if let Some(state) = node.str("ObjectiveState") {
                objectives_total = objectives_total.saturating_add(1);
                objectives_completed =
                    objectives_completed.saturating_add(u32::from(state == "kComplete"));
                continue;
            }
            let (Some(state), Some(id)) = (
                node.str("MissionState"),
                node.u64("SaveHash").and_then(|id| u32::try_from(id).ok()),
            ) else {
                continue;
            };
            if id == 0 {
                continue;
            }
            missions_total = missions_total.saturating_add(1);
            let name = mission_name(id);
            let group = name.and_then(mission_group);
            main_total = main_total.saturating_add(u32::from(group == Some("main")));
            let Some(state) = mission_state(state) else {
                continue;
            };
            if missions.len() < MAX_MISSIONS {
                missions.push(Mission {
                    id,
                    name,
                    group,
                    state,
                    completed_count: node.u64("CompletedCount").filter(|count| *count <= 1000),
                });
            }
        }
    }
    missions.sort_by_key(|mission| mission.id);
    let finished = |mission: &&Mission| mission.state.starts_with("complete");
    Story {
        campaign: data
            .and_then(|data| data.str("CurrentCampaign"))
            .filter(|text| {
                !text.is_empty()
                    && text.len() <= 64
                    && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
            .map(str::to_owned),
        act: data
            .and_then(|data| data.str("CurrentAct"))
            .and_then(act_name),
        active_mission,
        main_missions_completed: count(
            missions
                .iter()
                .filter(|m| m.group == Some("main"))
                .filter(finished),
        ),
        main_missions_total: main_total.min(MAX_MISSIONS as u32),
        missions_completed: count(missions.iter().filter(finished)),
        missions_available: count(missions.iter().filter(|m| m.state == "available")),
        missions_total: missions_total.min(MAX_MISSIONS as u32),
        missions,
        objectives_completed: objectives_completed.min(10_000),
        objectives_total: objectives_total.min(10_000),
    }
}

fn count<T>(items: impl Iterator<Item = T>) -> u32 {
    u32::try_from(items.count()).unwrap_or(u32::MAX)
}

fn unlocks(progression: &binary::Progression) -> Unlocks {
    let known_layout = progression.entries.len() == UNLOCK_TABLE_SIZE;
    let category_of = |index: usize| known_layout.then(|| unlock_category(index)).flatten();
    let mut out = Unlocks {
        owned: 0,
        purchasable: 0,
        total: 0,
        categories: Vec::new(),
        skill_trees: Vec::new(),
        entries: Vec::new(),
    };
    for (index, entry) in progression.entries.iter().enumerate().take(400) {
        out.total += 1;
        out.owned += u32::from(entry.owned);
        out.purchasable += u32::from(entry.purchasable && !entry.owned);
        if !entry.owned && !entry.purchasable {
            continue;
        }
        out.entries.push(Unlock {
            index: u32::try_from(index).unwrap_or(u32::MAX),
            id: entry.id,
            name: UNLOCKS
                .iter()
                .find(|name| name_hash(name.as_bytes()) == entry.id)
                .copied(),
            display_name: known_layout.then(|| unlock_display_name(index)).flatten(),
            category: category_of(index).map(Category::name),
            owned: entry.owned,
            purchasable: entry.purchasable,
            flags: entry.flags,
        });
    }
    if known_layout {
        out.categories =
            Category::ALL
                .into_iter()
                .map(|category| CategoryProgress {
                    category: category.name(),
                    owned: count(progression.entries.iter().enumerate().filter(
                        |(index, entry)| entry.owned && unlock_category(*index) == Some(category),
                    )),
                    total: category.size(),
                })
                .collect();
        out.skill_trees = SKILL_TREES
            .iter()
            .map(|(tree, first)| SkillTree {
                tree,
                owned: count(
                    progression
                        .entries
                        .iter()
                        .skip(*first)
                        .take(SKILL_TREE_SIZE)
                        .filter(|entry| entry.owned),
                ),
                total: SKILL_TREE_SIZE as u32,
            })
            .collect();
    }
    out
}

fn counted_name(config: u64) -> Option<&'static str> {
    match config {
        ACTIVITY_TOKENS => Some("activity_tokens"),
        TECH_PARTS => Some("tech_parts"),
        _ => None,
    }
}

fn inventory(
    inventories: &binary::Inventories<'_>,
    progression: Option<&binary::Progression>,
) -> Inventory {
    let mut out = Inventory {
        perks: 0,
        gadgets: 0,
        items_e31fb216: 0,
        items_7f81a0ae: 0,
        total_items: 0,
        inventories: inventories
            .blocks
            .iter()
            .take(64)
            .map(|(kind, items)| InventoryBlock {
                kind: format!("{kind:08x}"),
                items: (*items).min(1000),
            })
            .collect(),
        counted: Vec::new(),
        slots: Vec::new(),
        items: Vec::new(),
    };
    for (kind, item_type, payload) in &inventories.items {
        out.total_items = out.total_items.saturating_add(1);
        if out.items.len() < 1000 {
            out.items
                .extend(hero_item(*kind, *item_type, payload, progression));
        }
        match *item_type {
            ITEM_PERK => out.perks = out.perks.saturating_add(1),
            ITEM_WEAPON => out.gadgets = out.gadgets.saturating_add(1),
            ITEM_E31F => out.items_e31fb216 = out.items_e31fb216.saturating_add(1),
            ITEM_7F81 => out.items_7f81a0ae = out.items_7f81a0ae.saturating_add(1),
            ITEM_COUNTED => {
                let Some((config, value)) = binary::item_config_and_count(payload) else {
                    continue;
                };
                let id = format!("{config:016x}");
                if let Some(item) = out.counted.iter_mut().find(|item| item.id == id) {
                    item.count = item.count.saturating_add(value);
                } else if out.counted.len() < 64 {
                    out.counted.push(CountedItem {
                        id,
                        name: counted_name(config),
                        count: value,
                    });
                }
            }
            _ => {}
        }
    }
    out.counted.sort_by(|a, b| a.id.cmp(&b.id));
    out.slots = inventories
        .slots
        .iter()
        .take(128)
        .map(|(config, value)| CountedItem {
            id: format!("{config:016x}"),
            name: counted_name(*config),
            count: *value,
        })
        .collect();
    out
}

fn hero_item(
    inventory: u32,
    item_type: u32,
    payload: &[u8],
    progression: Option<&binary::Progression>,
) -> Option<HeroItem> {
    let kind = match item_type {
        ITEM_PERK => "perk".to_owned(),
        ITEM_WEAPON => "gadget".to_owned(),
        ITEM_COUNTED => "counted".to_owned(),
        ITEM_E31F | ITEM_7F81 => format!("{item_type:08x}"),
        _ => return None,
    };
    let (config, value) = binary::item_config_and_count(payload)?;
    let known_layout = progression.is_some_and(|p| p.entries.len() == UNLOCK_TABLE_SIZE);
    let index = known_layout.then(|| config_unlock(config)).flatten();
    Some(HeroItem {
        inventory: format!("{inventory:08x}"),
        kind,
        config_id: format!("{config:016x}"),
        unlock_index: index.and_then(|index| u32::try_from(index).ok()),
        name: index.and_then(|index| unlock_label(progression, index)),
        count: (item_type == ITEM_COUNTED).then(|| value.min(9_999)),
    })
}

fn counted(inventory: &Inventory, name: &str) -> Option<u32> {
    inventory
        .counted
        .iter()
        .find(|item| item.name == Some(name))
        .map(|item| item.count)
}

fn prefab_progress(
    prefabs: &binary::Prefabs,
    kind_of: impl Fn(usize) -> Option<&'static str>,
) -> Vec<Collectible> {
    let mut out = Vec::new();
    for (kind, (placed, collected)) in prefabs.placed.iter().zip(&prefabs.completed).enumerate() {
        let placed_total: u32 = placed.iter().fold(0, |sum, v| sum.saturating_add(*v));
        let collected_total: u32 = collected.iter().fold(0, |sum, v| sum.saturating_add(*v));
        if placed_total == 0 && collected_total == 0 {
            continue;
        }
        let Ok(type_index) = u32::try_from(kind) else {
            continue;
        };
        out.push(Collectible {
            type_index,
            kind: kind_of(kind),
            collected: collected_total,
            placed: placed_total,
            districts: DISTRICTS
                .iter()
                .zip(placed.iter().zip(collected))
                .filter(|(_, (placed, collected))| **placed > 0 || **collected > 0)
                .map(|(district, (placed, collected))| DistrictProgress {
                    district,
                    collected: *collected,
                    placed: *placed,
                })
                .collect(),
        });
    }
    out
}

fn crime_progress(crimes: &binary::Crimes) -> Crimes {
    Crimes {
        completed: crimes.completed,
        types: crimes
            .types
            .iter()
            .filter_map(|kind| {
                let seconds = f64::from(kind.best_seconds);
                let best = (seconds > 0.0 && seconds < CRIME_DEFAULT_TIME).then(|| round2(seconds));
                (kind.completed > 0 || best.is_some()).then_some(CrimeTypeProgress {
                    type_index: kind.index,
                    completed: kind.completed,
                    best_seconds: best,
                })
            })
            .collect(),
        districts: DISTRICTS
            .iter()
            .zip(crimes.by_district)
            .filter(|(_, completed)| *completed > 0)
            .map(|(district, completed)| DistrictCrimes {
                district,
                completed,
            })
            .collect(),
    }
}

fn spider_training(entries: Vec<(u32, u32, u8)>) -> Vec<Challenge> {
    let mut out: Vec<Challenge> = entries
        .into_iter()
        .filter(|(id, _, _)| *id != 0)
        .map(|(id, best_value, tier)| Challenge {
            id,
            name: mission_name(id),
            best_value,
            tier,
        })
        .collect();
    out.sort_by_key(|challenge| challenge.id);
    out
}

fn object_list<'o, 'a>(object: &'o Object<'a>, field: &str) -> Vec<&'o Object<'a>> {
    object
        .array(field)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_object)
        .collect()
}

fn combat_challenges(object: Object<'_>) -> Option<CombatChallenges> {
    let list = object_list(&object, "Challenges");
    let mut entries: Vec<CombatChallenge> = list
        .iter()
        .filter_map(|challenge| {
            let id = u32::try_from(challenge.u64("NameHash")?).ok()?;
            Some(CombatChallenge {
                id,
                name: mission_name(id),
                completed: challenge.bool("CompletedOnce") == Some(true),
                best_seconds: challenge
                    .f64("BestTime")
                    .filter(|seconds| (0.0..NO_TIME).contains(seconds))
                    .map(round2),
                objectives_completed: count(
                    object_list(challenge, "Objectives")
                        .iter()
                        .filter(|o| o.bool("CompletedOnce") == Some(true)),
                ),
            })
        })
        .filter(|challenge| challenge.id != 0)
        .collect();
    entries.sort_by_key(|challenge| challenge.id);
    Some(CombatChallenges {
        completed: count(
            list.iter()
                .filter(|c| c.bool("CompletedOnce") == Some(true)),
        ),
        total: u32::try_from(list.len()).ok()?,
        entries,
    })
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn benchmarks(object: Object<'_>) -> Vec<Benchmark> {
    let mut out: Vec<Benchmark> = object_list(&object, "Benchmarks")
        .into_iter()
        .filter_map(|benchmark| {
            let id = u32::try_from(benchmark.u64("SaveHash")?).ok()?;
            Some(Benchmark {
                id,
                name: BENCHMARKS
                    .iter()
                    .find(|name| name_hash(name.as_bytes()) == id)
                    .copied(),
                value: benchmark.f64("CurrentValue")?,
            })
        })
        .filter(|benchmark| benchmark.id != 0)
        .collect();
    out.sort_by_key(|benchmark| benchmark.id);
    out
}

fn trophy_counters(object: Object<'_>) -> Vec<TrophyCounter> {
    let mut out = Vec::new();
    for trophy in object_list(&object, "Trophies") {
        let (Some(id), Some(data)) = (
            trophy
                .u64("NameHash")
                .and_then(|id| u32::try_from(id).ok())
                .filter(|id| *id != 0),
            trophy.path(&["TrophyData", "Obj"]),
        ) else {
            continue;
        };
        for field in &data.fields {
            let value = match &field.value {
                Value::Array(items) => u64::try_from(items.len()).ok(),
                other => other.as_u64(),
            };
            let counter = snake_case(field.name);
            let (Some(value), false) = (value, counter.is_empty() || counter.len() > 48) else {
                continue;
            };
            let known = TROPHIES
                .iter()
                .find(|(name, _, _)| name_hash(name.as_bytes()) == id);
            out.push(TrophyCounter {
                trophy_id: id,
                trophy: known.map(|(name, _, _)| *name),
                title: known.map(|(_, title, _)| *title),
                target: known.and_then(|(_, _, target)| *target),
                counter,
                value,
            });
        }
    }
    out.sort_by(|a, b| (a.trophy_id, &a.counter).cmp(&(b.trophy_id, &b.counter)));
    out.truncate(64);
    out
}

fn landmarks(object: Object<'_>) -> Option<Landmarks> {
    let list = object_list(&object, "LandmarkData");
    Some(Landmarks {
        discovered: count(list.iter().filter(|l| l.bool("Discovered") == Some(true))),
        on_map: count(list.iter().filter(|l| l.bool("OnMap") == Some(true))),
        total: u32::try_from(list.len()).ok()?,
    })
}
