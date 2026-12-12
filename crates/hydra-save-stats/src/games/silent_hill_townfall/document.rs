//! The document one snapshot produces. Code names are snake_case forms of
//! the game's own values (`StoryMode` becomes `story_mode`).

use serde::Serialize;

#[cfg(feature = "schemas")]
use super::{CHARACTERS, MAX_KILL_TYPES, MAX_SAVES, missions::MISSIONS};

/// The latest date a JavaScript `Date` holds, in Unix milliseconds.
#[cfg(feature = "schemas")]
const MAX_DATE_MS: i64 = 8_640_000_000_000_000;
/// Play times, durations and distances are clamped to `u32::MAX` whole
/// units.
pub(super) const MAX_AMOUNT: u64 = u32::MAX as u64;
/// Counters are Unreal `int32` values.
#[cfg(feature = "schemas")]
const MAX_COUNT: u32 = i32::MAX as u32;
/// Story missions in the game.
#[cfg(feature = "schemas")]
const MISSION_COUNT: usize = MISSIONS.len();
/// Bound on a mission id.
#[cfg(feature = "schemas")]
const MAX_MISSION_ID: u32 = 100_000;
/// Bound on a mission name's length.
#[cfg(feature = "schemas")]
const MAX_MISSION_NAME_LEN: usize = 64;
/// Kill-by-type entries at most: `MAX_KILL_TYPES` per character.
#[cfg(feature = "schemas")]
const MAX_KILLS_BY_TYPE: usize = CHARACTERS.len() * MAX_KILL_TYPES as usize;
/// Bound on a collectible count; the reader clamps to it so an edited save
/// still gives a document the schema accepts.
pub(super) const MAX_PROGRESS: u32 = 4096;
/// Bound on values the GVAS reader skipped.
#[cfg(feature = "schemas")]
const MAX_UNKNOWN_VALUES: u32 = 1_000_000;
/// Bound on bytes after the save object (64 MiB).
#[cfg(feature = "schemas")]
const MAX_TRAILING_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// The newest game save (`SaveGame.sav` or `SaveGameSlot<n>.sav`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playthrough: Option<Playthrough>,
    /// `ProfileData.sav`: totals over every playthrough on this profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lifetime: Option<Lifetime>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Playthrough {
    /// File name only (`SaveGame.sav` is the autosave the game continues
    /// from; `SaveGameSlot<n>.sav` are manual saves).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^SaveGame(Slot\d{1,3})?\.sav$"))
    )]
    pub file: String,
    /// Game save files in the snapshot (distinct contents).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_SAVES)))]
    pub saves: u32,
    /// `SaveDateTimeTicks`: local wall-clock time with no zone, written as
    /// if it were UTC milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_DATE_MS)))]
    pub saved_at_local_ms: Option<i64>,
    /// `TotalTimePlayed`, the in-game play clock.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_AMOUNT)))]
    pub playtime_seconds: u64,
    /// `LowestDifficulty_CurrentPlaythrough`: the easiest combat difficulty
    /// used in this playthrough (`story_mode`, `normal`, `hard`,
    /// `nightmare`). The meaning is read from the key's name, and real saves
    /// behave so: along a playthrough's saves it only ever goes down (from
    /// `normal` to `story_mode`), and it is never above the profile's
    /// current setting (`lifetime.difficulty`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub lowest_difficulty: Option<String>,
    /// `LowestPuzzleDifficulty_CurrentPlaythrough` (`hinted`, `normal`), the
    /// same for puzzles: it only goes down along a playthrough, and is below
    /// the current setting on saves whose player raised it again.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub lowest_puzzle_difficulty: Option<String>,
    /// `TFPC_PlayerCharacterType`: who the player controls at the save
    /// (`simon`, `simon_final_stage`, `richard`, `zoe`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub character: Option<String>,
    /// The current mission (`TimePlayed_CurrentMissionID`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mission: Option<Mission>,
    /// Story missions whose `TFMM_Mission<id>_SaveState` is `Completed`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MISSION_COUNT)))]
    pub missions_completed: u32,
    /// Story missions in the game, counting the `Ending` and `End Credits`
    /// logic missions (19).
    #[cfg_attr(feature = "schemas", schemars(range(min = MISSION_COUNT, max = MISSION_COUNT)))]
    pub missions_total: u32,
    /// `Deaths_CurrentPlaythrough`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub deaths: u32,
    /// `TFPC_NumTimesSpotted`: times enemies spotted the player.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub times_spotted: u32,
    pub combat: Combat,
    pub activity: Activity,
    pub collectibles: Collectibles,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Mission {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MISSION_ID)))]
    pub id: u32,
    /// Place in the story (1 to 19); absent for ids outside the story table.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MISSION_COUNT)))]
    pub order: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_MISSION_NAME_LEN)))]
    pub name: Option<&'static str>,
}

/// Combat counters (`TFPC_*` in a game save, `Total_*` in the profile).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Combat {
    /// `NumEnemiesKilled`: every kill, at least the sum of Simon's and
    /// Richard's.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub enemies_killed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub enemies_killed_by_simon: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub enemies_killed_by_richard: u32,
    /// `NumEnemiesOfTypeKilledBy<character>_<n>_Type`/`_Count`; per
    /// character these add up to its kill count.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_KILLS_BY_TYPE)))]
    pub kills_by_type: Vec<KillsByType>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub pistol_shots: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub flare_gun_shots: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub shotgun_shots: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub plank_swings: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub pipe_swings: u32,
    /// `NumGrapplesEscaped`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub grapples_escaped: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct KillsByType {
    /// The game's enemy type (`fearful`, `sorrowful`, `motionless`,
    /// `fallen`, `wall`, `enraged`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub enemy: String,
    /// `simon` or `richard`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^(simon|richard)$")))]
    pub by: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    /// `NumSavesCreated`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub saves_created: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub health_items_used: u32,
    /// `NumCannulaRefills`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub cannula_refills: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub items_crafted: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub objects_thrown: u32,
    /// `NumEnemiesDistractedByNoiseMaker`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub enemies_distracted_by_noise_maker: u32,
    /// `NumEnemiesDistractedByThrowable`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub enemies_distracted_by_throwable: u32,
    /// `NumEnvDistractions`: environment distractions set off.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub environment_distractions: u32,
    /// `DistanceWalked` (stored in centimetres).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_AMOUNT)))]
    pub distance_walked_meters: u64,
    /// `DistanceRun` (stored in centimetres).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_AMOUNT)))]
    pub distance_run_meters: u64,
    /// `TimeSpentHiding`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_AMOUNT)))]
    pub time_hiding_seconds: u64,
}

/// Collected and total counts. Totals are the game's (the Townfall
/// collectible checker's tables); every id the saves hold is in them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    /// Distinct `DiscoveriesFound_<n>` ids (documents).
    pub documents: Progress,
    /// Distinct `WaypointSignalsTuned_<n>` ids (CRTV signals).
    pub waypoint_signals: Progress,
    /// Distinct `TransceiversTuned_<n>` ids (VHF transceivers).
    pub transceivers: Progress,
    /// Distinct `ResourceContainersUnlocked_<n>` ids (lock boxes).
    pub lock_boxes: Progress,
    /// Bits 1 to 13 of `PhoneNumbersCalledBitmask`.
    pub phone_numbers: Progress,
    /// `TFPC_NumSpecialCollectablesFound` (strange postcards). Game saves
    /// only: the profile keeps no total.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strange_postcards: Option<Progress>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_PROGRESS)))]
    pub found: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_PROGRESS)))]
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Lifetime {
    /// `SaveDateTimeTicks`, as in [`Playthrough::saved_at_local_ms`].
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_DATE_MS)))]
    pub saved_at_local_ms: Option<i64>,
    /// `Total_TimePlayed` over every playthrough.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_AMOUNT)))]
    pub playtime_seconds: u64,
    /// `TimePlayed_TotalRecord`: the play time of the profile's record
    /// finished playthrough; absent (-1 in the file) until an ending is
    /// reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_AMOUNT)))]
    pub record_playtime_seconds: Option<u64>,
    /// `Total_EndingsAchievedBitmask`.
    pub endings: Endings,
    /// `UnlockedNewGamePlus`: set once an ending is reached.
    pub new_game_plus_unlocked: bool,
    /// `DifficultyType`: the current combat difficulty setting.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub difficulty: Option<String>,
    /// `PuzzleDifficultyType`: the current puzzle difficulty setting.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub puzzle_difficulty: Option<String>,
    pub combat: Combat,
    pub activity: Activity,
    pub collectibles: Collectibles,
    pub integrity: Integrity,
}

/// Endings reached, as the game's bit numbers.
///
/// The main playthrough's ending follows its ending score
/// (`BPGVM_EndingScore`) against the save's own thresholds,
/// `BPGVM_BadEnding` (0) and `BPGVM_GoodEnding` (20); guides call the
/// endings "Abandoned" (below 0), "Forever" (0 to 19) and "Justice" (above
/// that). On real saves bit 1 is set exactly where the finished run's score is
/// below 0 (9 profiles) and bit 2 where it is above 20 (1 profile), so bit 1
/// is "Abandoned" and bit 2 "Justice". No other bit occurs; "Forever" and
/// the two New Game+ endings ("Dog", "Sci-fi") have no confirmed bit.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Endings {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = u32::BITS)))]
    pub count: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = u32::BITS), inner(range(min = 0, max = u32::BITS - 1))))]
    pub bits: Vec<u32>,
    /// Codes of the set bits whose ending is confirmed (bits 1 and 2), in bit
    /// order, as snake_case of the guides' names (`justice` for "Justice"),
    /// for the widget to show in the player's language. A set bit without a
    /// code is counted in `count` only.
    #[cfg_attr(feature = "schemas", schemars(length(max = u32::BITS), inner(regex(pattern = r"^[a-z0-9_]{1,64}$"))))]
    pub ids: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The save object was read up to its `None` terminator.
    pub complete: bool,
    /// Values the GVAS reader could not decode and skipped.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_UNKNOWN_VALUES)))]
    pub unknown_values: u32,
    /// Bytes after the save object (0 for every save seen).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_TRAILING_BYTES)))]
    pub trailing_bytes: u64,
}
