//! The document one snapshot produces. Ids are the game's own gameplay tag
//! names without their `GameProgress.Definitions.` prefix (`Story.03.06`)
//! or the last tag segment (`BoyWonder`). Totals are the game's, checked on
//! the corpus (see the module comment).
//!
//! Progress the player has not made is not written to the save, so a counter
//! whose entries are missing reads as 0.

use serde::Serialize;

/// Tags and tag segments: `Story.06.01C`, `BoyWonder`.
#[cfg(feature = "schemas")]
const ID: &str = r"^[A-Za-z0-9_.\-]{1,128}$";
/// Longest id `ID` takes, in bytes.
pub const MAX_ID_LEN: usize = 128;
/// Longest `difficulty`, in bytes (the pattern's `{1,32}`).
pub const MAX_DIFFICULTY_LEN: usize = 32;

/// Slots one document holds, every save location and account together;
/// the game has 4 per account.
pub const MAX_SLOTS: usize = 16;
/// Sanity bound of a slot's `n` (two digits); the game uses 0 to 3.
#[cfg(feature = "schemas")]
pub const MAX_SLOT_INDEX: u32 = 99;
/// Sanity bound of the play time: 100,000 hours, in seconds.
pub const MAX_PLAYTIME_SECONDS: u64 = 360_000_000;
/// Completion is a percent.
#[cfg(feature = "schemas")]
pub const MAX_PERCENT: f64 = 100.0;
/// Sanity bound of the studs held.
pub const MAX_STUDS: u64 = 1_000_000_000_000;
/// Sanity bound of counts without a known total, and of any total.
pub const COUNT_CAP: u32 = 1000;
/// The base achievements the save tracks (Steam's 64 without the 12 DLC
/// ones).
pub const ACHIEVEMENTS_TOTAL: u32 = 52;
/// Sub-objects a save may list; the corpus has 21 to 24.
pub const MAX_RECORDS: usize = 64;
/// Sanity bound of the integrity counters (skipped values, clamped tags).
pub const MAX_INTEGRITY_COUNT: u32 = 1_000_000;
/// Sanity bound of `trailingBytes`: a whole file at most, 4 MiB.
pub const MAX_TRAILING_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One entry per save slot (`SaveSlot_<n>_TT.sav`) and Steam id folder,
    /// in slot order. The game has 4 slots.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_SLOTS)))]
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// The `n` of `SaveSlot_<n>_TT.sav`: 0 to 3 in the game; sanity bound
    /// 99.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_SLOT_INDEX)))]
    pub slot_index: u32,
    /// `main` (`SaveSlot_<n>_TT.sav`) or `backup_copy`
    /// (`BackupCopy_SaveSlot_<n>_TT.sav`, read only when the main file is
    /// missing or unreadable).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(main|backup_copy)$"))
    )]
    pub source: &'static str,
    /// Read from a folder other than `<platform>/<id>/` (the game's
    /// `LocalBackup/` folder, or a folder the player renamed), because no
    /// such folder held a readable copy of this slot.
    pub fallback_folder: bool,
    pub build: Build,
    /// `TotalPlaytime` on the slot card, the in-game clock. Sanity bound
    /// 100,000 hours.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_PLAYTIME_SECONDS)))]
    pub playtime_seconds: u64,
    /// `Percentage` on the slot card, the game's completion as a percent
    /// with two decimals. The game stores points out of 1,520 as 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = MAX_PERCENT)))]
    pub completion_percent: Option<f64>,
    /// `bStoryComplete` on the slot card: the story's last mission is done.
    pub story_complete: bool,
    /// `CurrentStoryMission` on the slot card: the story mission the slot
    /// is at (`Story.03.06`); after the story, its last one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub current_mission: Option<String>,
    /// `DinnerCurrency_Studs.Saved_Total`: the studs the player holds (the
    /// slot card's `StudsCollected` is the same number). Sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_STUDS)))]
    pub studs: u64,
    pub story: Story,
    pub collectibles: Collectibles,
    /// `Characters.<hero>.<suit>` unlocked (`Unlocked` or `Viewed`): suits
    /// of the playable heroes, not heroes (the corpus knows 128 such tags
    /// for 9 heroes, 40 of them Batman's). No total: the 100% save has 122,
    /// including suits the game does not count towards its 100 (see
    /// `collectibles.suits`). Sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = COUNT_CAP)))]
    pub suits_unlocked: u32,
    /// `BatTokens.*` collected (`Collected`; the rest of a district's are
    /// `Unlocked` once it opens). Equals the tracker's own counter for them
    /// (`Challenges.Achievements.AsASymbolICanBeIncorruptible`) on every
    /// save that has it. No total: the save lists 65 once every district is
    /// open, and they are not needed for 100% (the 100% save has 15).
    /// Sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = COUNT_CAP)))]
    pub bat_tokens: u32,
    /// `PurpleStuds.*` collected (`Collected`, the only state real saves
    /// hold), in story missions and the open world. No total: the corpus
    /// knows 55 and the 100% save has 45. Sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = COUNT_CAP)))]
    pub purple_studs: u32,
    pub ar_trials: ArTrials,
    /// `ShopItems.Vehicles.*` whose state is `Collected`: the vehicles the
    /// player owns, out of 30.
    pub vehicles: Count,
    /// `Challenges.<name>` completed (`Completed` or `Rewarded`). No total:
    /// the save's challenge tracker lists 43, but only 39 such names occur
    /// on real saves and the 100% save has 34, so the tracker is not the
    /// set counted here. Sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = COUNT_CAP)))]
    pub challenges_completed: u32,
    pub achievements: Achievements,
    /// `DifficultySaveData.DifficultyLevel` as snake_case (`medium`,
    /// `hard`). Absent when the save leaves the setting at its default,
    /// which the file does not name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub difficulty: Option<String>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Build {
    /// Unreal Engine version from the save header (`5.6.1`).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^\d{1,5}\.\d{1,5}\.\d{1,5}$"))
    )]
    pub engine: String,
    /// The game build's changelist from the header, which the save also
    /// keeps as `BuildVersion` (1281204 at launch). Changes with patches.
    pub changelist: u32,
}

/// A number done out of the game's total.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Count {
    /// Never above `total`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = COUNT_CAP)))]
    pub done: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = COUNT_CAP)))]
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Story {
    /// Chapters (`Story.<cc>`, 00 to 06) whose state is `Collected`: those
    /// finished. Equals the slot card's `ChapterIndex` until the story is
    /// complete, then 7.
    pub chapters: Count,
    /// Story missions (`Story.<cc>.<mm>` with an optional part such as `B`
    /// or `A01`, each with a title of its own) whose state is `Complete`.
    /// The story has 68.
    pub missions: Count,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    /// `GoldBricks.*` collected or spent (`Collected`, `Consumed`): 30.
    pub gold_bricks: Count,
    /// `RedBricks.*` collected or spent (`Collected`, `Consumed`): 23.
    pub red_bricks: Count,
    /// `RiddlerTrophies.*` collected: 121.
    pub riddler_trophies: Count,
    /// `WayneTechChips.*` collected: 200. Chips held to spend are a
    /// separate wallet, not read.
    pub wayne_tech_chips: Count,
    /// `MicroBuilds.*` and `Microbuilds.*` (the game spells both) trophies
    /// collected: 170.
    pub micro_builds: Count,
    /// `StudCaches.*` collected (`Collected`): 100, as many as the save
    /// lists (`Unlocked` or `Collected`) once every district is open. Not
    /// needed for 100%: the 100% save has 59.
    pub stud_caches: Count,
    /// The suits the game counts for its all-suits achievement, out of
    /// 100: that achievement's counter in the challenge tracker
    /// (`Challenges.Achievements.ItsNotWhoIAmUnderneath`), not the suit tags
    /// (`suitsUnlocked`, 7 to 22 more). It is 100 on the save that has the
    /// achievement. Absent when the tracker does not read, or its counter
    /// is above the suit tags.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suits: Option<Count>,
}

/// AR trials (`ARVRTraining.*`) finished, by the medal the save keeps for
/// each (`CompletedGold`, `CompletedSilver`, `CompletedBronze`). The
/// minigame record (`TtChallengeMinigameSaveData`) has a best time for
/// exactly these trials on every save. No total: the save knows 32, two of
/// them done on no real save, and guides give 28 or 30.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ArTrials {
    /// Trials with any medal, each once: `gold` + `silver` + `bronze` on
    /// every real save.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = COUNT_CAP)))]
    pub completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = COUNT_CAP)))]
    pub gold: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = COUNT_CAP)))]
    pub silver: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = COUNT_CAP)))]
    pub bronze: u32,
}

/// `Challenges.Achievements.<name>`: the game's own record of its 52 base
/// achievements, per slot.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievements {
    /// Names whose state is `Rewarded`, sorted (`BoyWonder`).
    #[cfg_attr(feature = "schemas", schemars(length(max = ACHIEVEMENTS_TOTAL)))]
    #[cfg_attr(feature = "schemas", schemars(inner(regex(pattern = ID))))]
    pub earned: Vec<String>,
    /// `earned`'s length, never above `total`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = ACHIEVEMENTS_TOTAL)))]
    pub count: u32,
    /// 52; the 12 DLC achievements on Steam are not in the save.
    #[cfg_attr(feature = "schemas", schemars(range(min = ACHIEVEMENTS_TOTAL, max = ACHIEVEMENTS_TOTAL)))]
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// Sub-objects the save lists in `SaveData` (21 to 24 in the corpus).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_RECORDS)))]
    pub records: u32,
    /// Values the GVAS reader could not decode and skipped, in the save
    /// object and its sub-objects. 0 on every file of the corpus.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_INTEGRITY_COUNT)))]
    pub unknown_values: u32,
    /// Bytes after the last sub-object. 0 on every file of the corpus.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_TRAILING_BYTES)))]
    pub trailing_bytes: u64,
    /// Done tags (and suit counter units) above a kind's total, cut from
    /// its `done`, summed over all kinds with a total and the achievements.
    /// 0 on every save of the corpus: anything else means a game update
    /// added tags of a kind, and its total needs a look.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_INTEGRITY_COUNT)))]
    pub clamped_tags: u32,
}
