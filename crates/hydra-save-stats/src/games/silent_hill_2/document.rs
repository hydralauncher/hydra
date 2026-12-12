//! The SILENT HILL 2 document. Ids are the game's own: save point names
//! (`M_Woodside_1F`), weapon row names (`IronPipe`), memo item names
//! (`EcFW_FlowerShopNote`) and achievement ids (`ReachSilentHill`). Bounds are
//! sanity bounds well above what real saves hold; see the module comment in
//! `mod.rs` for what is left out and why.
//!
//! Unreal leaves a property out of a save while it holds its default, so a
//! statistic that is missing from a slot reads as 0.

#[cfg(feature = "schemas")]
use schemars::JsonSchema;
use serde::Serialize;

/// Internal names: save points, weapons, memos (`End_Bliss_Nathan_Note_NG+`),
/// achievements. The 64 is `super::MAX_NAME_BYTES`.
#[cfg(feature = "schemas")]
const NAME: &str = r"^[A-Za-z0-9_+.\-]{1,64}$";

// ----------------------------------------------------------------- bounds --
// Shared by the schema and the parser, which caps or drops values past them.

/// Save sets per document (save folders per snapshot).
pub const MAX_SAVE_SETS: usize = 16;
/// Slots per save set. The game numbers slots 0 to 12 on real saves.
pub const MAX_SLOTS: usize = 64;
/// Highest slot number: the file name's number has at most three digits.
#[cfg(feature = "schemas")]
pub const MAX_SLOT_NUMBER: u32 = 999;
/// Files listed per save set: up to `MAX_SLOTS` slots and the two
/// account-wide files, with room to spare.
#[cfg(feature = "schemas")]
pub const MAX_FILES_LISTED: usize = 80;
/// Longest masked relative path, in characters (Windows `MAX_PATH`).
#[cfg(feature = "schemas")]
pub const MAX_PATH_LEN: usize = 260;
/// Play time cap, in seconds (10,000 hours).
pub const MAX_PLAY_TIME_SECONDS: u64 = 36_000_000;
/// Playthrough records kept from `PersistentData.sav`.
pub const MAX_PLAYTHROUGHS: usize = 64;
/// Highest index into `progress.playthroughs`.
#[cfg(feature = "schemas")]
pub const MAX_PLAYTHROUGH_INDEX: u32 = MAX_PLAYTHROUGHS as u32 - 1;
/// Deaths per playthrough.
pub const MAX_DEATHS: u32 = 1_000_000;
/// Kills, and the other counters that rise about as slowly (glass, heals,
/// locked doors, consumables).
pub const MAX_KILLS: u32 = 1_000_000;
/// Counters that rise faster than kills (shots, dodges, map views).
pub const MAX_ACTIONS: u32 = 10_000_000;
/// Damage taken, in the game's health points.
pub const MAX_DAMAGE: u32 = 100_000_000;
/// Distance travelled, in metres.
pub const MAX_METERS: u32 = 100_000_000;
/// Weapons in `killsByWeapon`.
pub const MAX_WEAPONS: usize = 64;
/// Memos kept, and the highest memo count.
pub const MAX_MEMOS: usize = 256;
/// `ESHEndingType` values with a `bHasSeen<Ending>Ending` flag.
pub const MAX_ENDINGS: usize = 8;
/// Achievements listed and kept from `UcaSave.sav` (31 on real saves).
pub const MAX_ACHIEVEMENTS: usize = 64;

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One per save folder in the snapshot (one per account), the folder
    /// with the most slots first. A folder whose files are all copies of an
    /// earlier folder's is left out.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_SAVE_SETS)))]
    pub save_sets: Vec<SaveSet>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveSet {
    /// The statistics of the newest slot (by its save time) that has
    /// readable statistics: the playthrough as the game's results screen
    /// counts it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<Current>,
    /// Every `SaveGameData_<n>.sav` whose header reads, by slot number.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SLOTS)))]
    pub slots: Vec<Slot>,
    /// `PersistentData.sav`: what the game keeps across slots.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    /// `UcaSave.sav`: the game's own achievement record.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub achievements: Option<Achievements>,
    /// Every file read, with the check it failed.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_FILES_LISTED)))]
    pub files: Vec<FileInfo>,
}

// ------------------------------------------------------------------ slots --

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    /// `Autosave` (slots 0 to 2 on every real save).
    Autosave,
    /// `SavePoint`: saved by the player at a save point (slot 3 up).
    SavePoint,
}

/// `ECombatDifficulty` and `EPuzzlesDifficulty`, by the game's enum names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

/// The header of one `SaveGameData_<n>.sav`.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_PATH_LEN)))]
    pub file: String,
    /// The `n` of the file name.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT_NUMBER)))]
    pub slot: u32,
    pub kind: SlotKind,
    /// When the slot was saved (UTC), Unix milliseconds. Absent when the
    /// header's time does not convert.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_at_ms: Option<i64>,
    /// Play time of the playthrough at this save.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: u64,
    /// Absent for a value outside the enum.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat_difficulty: Option<Difficulty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub puzzle_difficulty: Option<Difficulty>,
    /// The save point (or autosave point) name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub save_point: Option<String>,
    /// Index into `progress.playthroughs` of the playthrough this slot
    /// belongs to. Absent when `PersistentData.sav` has no record of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAYTHROUGH_INDEX)))]
    pub playthrough: Option<u32>,
}

// ---------------------------------------------------------------- current --

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Current {
    /// The slot the statistics come from.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT_NUMBER)))]
    pub slot: u32,
    /// When the slot was saved (UTC), Unix milliseconds; absent when the
    /// header's time does not convert.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_at_ms: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat_difficulty: Option<Difficulty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub puzzle_difficulty: Option<Difficulty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub save_point: Option<String>,
    /// Index into `progress.playthroughs`, as on the slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAYTHROUGH_INDEX)))]
    pub playthrough: Option<u32>,
    /// `bIsNewGamePlus` of that playthrough.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_game_plus: Option<bool>,
    /// `DeathCount` of that playthrough, named so in the game's SDK. The
    /// game shows no death count to compare with; real values rise with play
    /// time and damage taken. It is kept with the playthrough, not in the
    /// slot, so it can include deaths after this save.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_DEATHS)))]
    pub deaths: Option<u32>,
    pub statistics: Statistics,
}

/// The slot's `StatisticsComponent`: the counters the results screen shows.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Statistics {
    /// `MeleeWeaponKillcount`.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_KILLS)))]
    pub melee_kills: u32,
    /// `RangedWeaponKillcount`.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_KILLS)))]
    pub ranged_kills: u32,
    /// `WeaponToKillsMap`, most kills first. On every real save the kills add
    /// up to `meleeKills + rangedKills`.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_WEAPONS)))]
    pub kills_by_weapon: Vec<WeaponKills>,
    /// `RangedShootsFired`.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ACTIONS)))]
    pub shots_fired: u32,
    /// `PerformedDodges`.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ACTIONS)))]
    pub dodges: u32,
    /// `BrokenGlass`.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_KILLS)))]
    pub glass_broken: u32,
    /// `HealsApplied`: healing items used.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_KILLS)))]
    pub healing_items_used: u32,
    /// `ReceivedDamage`, rounded.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_DAMAGE)))]
    pub damage_taken: u32,
    /// `DistanceTravelled`, stored in centimetres (Unreal units; real saves
    /// average 3 to 6 km per hour of play), here in metres.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_METERS)))]
    pub distance_meters: u32,
    /// `AutoLockedDoorCheckAnimActionPlayedCount`: times a locked door was
    /// tried.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_KILLS)))]
    pub locked_doors_tried: u32,
    /// `MapItemsInvestigated`, under the game's own name: the results
    /// screen shows it as `SeenMaps`, but what it counts is not confirmed.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ACTIONS)))]
    pub map_items_investigated: u32,
    /// `ConsumableItemsPickedUp`.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_KILLS)))]
    pub consumables_picked_up: u32,
    /// `MemosItemsPickedUp`: the memos picked up, in pick-up order.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_MEMOS)))]
    #[cfg_attr(feature = "schemas", schemars(inner(regex(pattern = NAME))))]
    pub memos: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_MEMOS)))]
    pub memo_count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponKills {
    /// The weapon's row name (`WoodenPlank`, `IronPipe`, `Pistol`, ...).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub weapon: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_KILLS)))]
    pub kills: u32,
}

// --------------------------------------------------------------- progress --

/// `ESHEndingType`, by the game's own names. Each variant's doc gives the
/// ending's display name where the game's own data confirms it: the
/// `bHasSeen<X>Ending` flag, the enum value and the `Ending<X>` achievement
/// all name the same ending. The game has no canonical ending, so none of
/// them is shown as the "true" one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// Display name "Leave".
    Leave,
    /// Display name "In Water".
    InWater,
    /// Display name "Maria".
    Maria,
    /// `TrueLeave`. Bliss and Stillness, the two endings the remake added,
    /// are this flag and `true_in_water`; which flag is which is not
    /// confirmed, so it has no display name.
    TrueLeave,
    /// `TrueInWater`: one of Bliss and Stillness, as with `true_leave`. No
    /// display name.
    TrueInWater,
    /// Display name "Rebirth".
    Rebirth,
    /// `DogEnding`; display name "Dog".
    Dog,
    /// `UFOEnding`; display name "UFO".
    Ufo,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// `bHasEverFinishedGame`.
    pub finished_game: bool,
    /// The `bHasSeen<Ending>Ending` flags that are set, in the order above.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ENDINGS)))]
    pub endings_seen: Vec<Ending>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ENDINGS)))]
    pub endings_seen_count: u32,
    /// The game's playthrough records, in file order (oldest first on every
    /// real save). The game drops old ones: some slots belong to a
    /// playthrough without a record.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PLAYTHROUGHS)))]
    pub playthroughs: Vec<Playthrough>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Playthrough {
    /// `DateTime`: when the playthrough started (UTC), Unix milliseconds. On
    /// every real save it is before the playthrough's first slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at_ms: Option<i64>,
    /// `bIsNewGamePlus`.
    pub new_game_plus: bool,
    /// `DeathCount`.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_DEATHS)))]
    pub deaths: u32,
    /// The playthrough the game continues (`LastPlaythroughId`).
    pub last_played: bool,
}

// ----------------------------------------------------------- achievements --

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievements {
    /// The ids flagged unlocked, in the file's order.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ACHIEVEMENTS)))]
    #[cfg_attr(feature = "schemas", schemars(inner(regex(pattern = NAME))))]
    pub unlocked: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ACHIEVEMENTS)))]
    pub unlocked_count: u32,
    /// Achievements the file lists (31 on every real save).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ACHIEVEMENTS)))]
    pub total: u32,
}

// ------------------------------------------------------------------ files --

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    /// `SaveGameData_<n>.sav`.
    Slot,
    /// `PersistentData.sav`.
    Persistent,
    /// `UcaSave.sav`.
    Achievements,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_PATH_LEN)))]
    pub file: String,
    pub kind: FileKind,
    #[cfg_attr(feature = "schemas", schemars(range(max = crate::source::MAX_READ_BYTES)))]
    pub size: u64,
    /// Whether the slot's statistics were read (slots only, and only the
    /// slots tried for `current`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub statistics_read: Option<bool>,
    /// The first check the file failed; a file with a failure gives
    /// nothing (a slot whose statistics fail keeps its header).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    /// Not read: far larger than any real save, or past the snapshot's read
    /// budget.
    Skipped,
    Unreadable,
    /// A slot whose `VASb` header (magic, markers, class, version, sizes)
    /// does not check out.
    Header,
    /// The zlib body broke off or did not inflate.
    Inflate,
    /// The inflated body is not a GVAS of the save class.
    Payload,
    /// No `StatisticsComponent` record, or one that does not parse to its
    /// end.
    Statistics,
    /// A GVAS file of the wrong class, or whose properties break off.
    Gvas,
    /// The game's own block after the GVAS header or properties (`_DTP`,
    /// `VHCA`) does not parse to the end of the file.
    Block,
}
