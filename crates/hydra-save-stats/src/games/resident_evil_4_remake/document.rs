//! The document this module emits. Bounds are the game's own limits where one
//! is known, otherwise a stated sanity bound.
//!
//! Units: clocks in whole seconds; chapter and clear records in milliseconds
//! (leaderboards rank by them); the game stores microseconds.

use serde::Serialize;

use super::tables::{
    Campaign, CasePerk, CaseSize, Chapter, ClearRank, Difficulty, ItemCategory,
    MercenariesCharacter, MercenariesRank, MercenariesStage,
};
#[cfg(feature = "schemas")]
use super::tables::{MAX_CASE_COLUMNS, MAX_CASE_ROWS};

/// 999:59:59, the game's cap on a run's clock (RE4CabbyCodes `kPlayTimeMax`).
#[cfg(feature = "schemas")]
const MAX_RUN_SECONDS: u64 = 999 * 3600 + 59 * 60 + 59;
#[cfg(feature = "schemas")]
const MAX_RUN_MS: u64 = MAX_RUN_SECONDS * 1000 + 999;
/// 9999:59:59, the most the results screen shows for the profile's total
/// play time.
#[cfg(feature = "schemas")]
const MAX_PROFILE_SECONDS: u64 = 9999 * 3600 + 59 * 60 + 59;
#[cfg(feature = "schemas")]
const MAX_PROFILE_MS: u64 = MAX_PROFILE_SECONDS * 1000 + 999;
/// `ChainsawSaveDataDefinition.SAVE_COUNT_MAX`.
#[cfg(feature = "schemas")]
const MAX_SAVES: u32 = 99_999;
/// What one chapter's results hold (`GameStatsDefinition`): 9,999 kills,
/// deaths and hits taken, 999,999 shots.
#[cfg(feature = "schemas")]
const MAX_CHAPTER_COUNT: u32 = 9_999;
#[cfg(feature = "schemas")]
const MAX_CHAPTER_SHOTS: u32 = 999_999;
/// No cap found for grapple uses; a sanity bound per chapter.
#[cfg(feature = "schemas")]
const MAX_CHAPTER_HOOK_SHOTS: u32 = 99_999;
/// A run's totals add up at most 16 finished chapters and the current one.
#[cfg(feature = "schemas")]
const RUN_CHAPTERS: u32 = 17;

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub integrity: Integrity,
    /// `data00-1.bin`: what the whole profile shares. When a snapshot holds
    /// more than one copy, the newest valid one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemSave>,
    /// Every story save: `data000.bin` (auto save), `data001Slot.bin` to
    /// `data020Slot.bin`, `data100Slot.bin` (Separate Ways auto save) and
    /// `data101Slot.bin` up.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub slots: Vec<Slot>,
}

// ---- integrity ---------------------------------------------------------------

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// Every save file decrypted, every segment digest and murmur3 footer
    /// matched, and every object tree parsed to its last byte.
    pub checksum_valid: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub files_checked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub files_valid: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub files: Vec<FileCheck>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileCheck {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    pub kind: FileKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_modified_at_ms: Option<i64>,
    /// The file is a Lime container (DSSS version 2, flags 0x10).
    pub container_valid: bool,
    /// The murmur3 footer over the stored file matches.
    pub footer_valid: bool,
    /// Where the working key came from; absent when no key worked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_source: Option<KeySource>,
    /// The key derived from the account the snapshot was uploaded from
    /// opens this file. `false` means the file was written by another
    /// account (copied in, or a Steam emulator id); absent when the snapshot
    /// names no account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store_account_matches: Option<bool>,
    /// 0x1220-byte segments; 16 MiB files at most.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub segments: u32,
    /// Segments whose SHA3-256 digest matches after decryption.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub segments_valid: u32,
    /// The object tree parsed and ended exactly at the plain length.
    pub tree_valid: bool,
    /// `GameSaveValidateData` / `SystemSaveValidateData`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validate: Option<ValidateData>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    System,
    AutoSave,
    Slot,
    SeparateWaysAutoSave,
    SeparateWaysSlot,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum KeySource {
    /// The Steam account the snapshot names (its `userdata` folder).
    StoreUserId,
    /// The greatest common divisor of the file's key fragments.
    KeyFragments,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ValidateData {
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub version: u32,
    /// `RegionType` (5 on every Steam save seen).
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 100)))]
    pub region_type: i32,
    /// `CeroType` (Japanese rating build).
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 100)))]
    pub cero_type: i32,
    /// `IsOverPlayGo`.
    pub over_play_go: bool,
}

// ---- shared pieces -------------------------------------------------------------

/// A `chainsaw.ChapterID` with its name when it is one of the stories'.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChapterRef {
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 99_999)))]
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<Chapter>,
    /// The chapter number the game shows (main story only).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 16)))]
    pub number: Option<u32>,
}

/// `chainsaw.ChapterStatsRecordSave`: one chapter's results screen.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChapterStats {
    pub chapter: ChapterRef,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    /// `_ChapterLapTime`: time spent in the chapter.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_RUN_MS)))]
    pub lap_time_ms: u64,
    /// `_TotalPlayTime`: the profile's total play time (the system clock,
    /// the results screen's TOTAL PLAY TIME) when the chapter ended.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PROFILE_MS)))]
    pub total_play_time_ms: u64,
    #[serde(flatten)]
    pub combat: Combat,
    /// `_SaveCount`; absent when the game stored -1 (not tracked).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SAVES)))]
    pub saves: Option<u32>,
}

/// One chapter's combat counters (results screen).
#[derive(Debug, Default, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Combat {
    /// `_KillCount`.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHAPTER_COUNT)))]
    pub kills: u32,
    /// `_Death`.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHAPTER_COUNT)))]
    pub deaths: u32,
    /// `_HitAttempt`: shots fired (accuracy denominator).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHAPTER_SHOTS)))]
    pub shots: u32,
    /// `_HitSuccess`: shots that hit.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHAPTER_SHOTS)))]
    pub hits: u32,
    /// `_DamageCount`: times the player took damage.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHAPTER_COUNT)))]
    pub damage_taken: u32,
    /// `_HookShotCount`: grapple uses (Separate Ways).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHAPTER_HOOK_SHOTS)))]
    pub hook_shots: u32,
}

/// A run's combat counters: the sum of its chapters' `Combat`.
#[derive(Debug, Default, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CombatTotals {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHAPTER_COUNT * RUN_CHAPTERS)))]
    pub kills: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHAPTER_COUNT * RUN_CHAPTERS)))]
    pub deaths: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHAPTER_SHOTS * RUN_CHAPTERS)))]
    pub shots: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHAPTER_SHOTS * RUN_CHAPTERS)))]
    pub hits: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHAPTER_COUNT * RUN_CHAPTERS)))]
    pub damage_taken: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHAPTER_HOOK_SHOTS * RUN_CHAPTERS)))]
    pub hook_shots: u32,
}

/// `chainsaw.CampaignStatsRecordSave`: a cleared run kept as a best record.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RunRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    /// `_GameClearTime`: the clear time on the results screen.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_RUN_MS)))]
    pub clear_time_ms: u64,
    /// `_Saves`.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SAVES)))]
    pub saves: u32,
    /// `_Playthrough`: 1 for a first run, 2 and up for runs started from
    /// clear data.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9_999)))]
    pub playthrough: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank: Option<ClearRank>,
    /// `_TotalPlayTime`: the profile's total play time at the clear; absent
    /// when 0 (older game versions).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_PROFILE_MS)))]
    pub total_play_time_ms: Option<u64>,
    #[serde(flatten)]
    pub totals: CombatTotals,
    /// Per chapter of the run, in play order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub chapters: Vec<ChapterStats>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemRef {
    /// `chainsaw.ItemID`.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 999_999_999)))]
    pub id: i64,
    pub category: ItemCategory,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub name: Option<&'static str>,
}

// ---- system save -----------------------------------------------------------------

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SystemSave {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_modified_at_ms: Option<i64>,
    /// `GameClock._SystemElapsedTime`: time the game has run on this
    /// profile, menus included.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PROFILE_SECONDS)))]
    pub running_seconds: Option<u64>,
    /// `ChainsawGameClock.SystemElapsedTimerList`: time spent per mode.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub mode_seconds: Vec<ModeTime>,
    /// `ChainsawGameClock.MainCampaignRealTimeSave`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PROFILE_SECONDS)))]
    pub main_real_time_seconds: Option<u64>,
    /// The main story's clears and best records.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main: Option<CampaignProgress>,
    /// Separate Ways' clears and best records.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub separate_ways: Option<CampaignProgress>,
    /// `InfoSaveData1011.bOpenGame`: Separate Ways is installed and opened.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub separate_ways_unlocked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub castellans: Option<Castellans>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub challenges: Option<Challenges>,
    /// `SaveRecordExShopList`: the Extra Content shop (bonuses bought with CP).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bonus_shop: Option<BonusShop>,
    /// `GuiCostumeManager`: unlocked costumes (`chainsaw.CostumeCharacter`,
    /// 30 values: 0 default, 100-119 main story, 200-221 Separate Ways,
    /// 300-301 Mercenaries).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 30), inner(range(max = 301)))
    )]
    pub costumes_unlocked: Vec<u32>,
    /// Unlocked accessories (`chainsaw.CostumeAccessory`, 49 values: 0 none,
    /// 1000-1029 main story, 2000-2017 Separate Ways).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 49), inner(range(max = 2017)))
    )]
    pub accessories_unlocked: Vec<u32>,
    /// `FileManager._EverReadIDs`: documents read on any save
    /// (`chainsaw.DocumentID`, 234 values up to 20131).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 234), inner(range(max = 20_131)))
    )]
    pub files_read: Vec<u32>,
    /// `InventoryManager.SystemSaveData.ItemGetDatas`: profile-wide items
    /// (bonus attache cases and the like) the player has received.
    #[cfg_attr(feature = "schemas", schemars(length(max = 326)))]
    pub profile_items: Vec<ItemRef>,
    /// `ShootingGalleryManager.SystemSaveData`: best result per gallery
    /// stage (12 games, 1-A to 4-C).
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub shooting_gallery: Vec<GalleryBest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mercenaries: Option<Mercenaries>,
    /// `SaveLoadMenuGuiManagerSystemSaveData.SaveSlotInfos`: what the load
    /// menu shows for each slot (a cross-check for the slot files).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub load_menu: Vec<LoadMenuEntry>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ModeTime {
    pub mode: Campaign,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PROFILE_SECONDS)))]
    pub seconds: u64,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CampaignProgress {
    /// `_Rank_NNClearNum`: clears per difficulty.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub clears: Vec<DifficultyClears>,
    /// Sum of `clears`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 399_996)))]
    pub total_clears: u32,
    /// `_ClearedCampaignGuids`: distinct cleared runs the profile remembers.
    #[cfg_attr(feature = "schemas", schemars(range(max = 9_999)))]
    pub cleared_runs: u32,
    /// `_CountStartNewGame`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 99_999)))]
    pub new_games_started: Option<u32>,
    /// `_CountStartNextRound`: runs started from clear data (New Game+).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 99_999)))]
    pub new_game_plus_started: Option<u32>,
    /// `_MostProceedChapter`: the furthest chapter reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub furthest_chapter: Option<ChapterRef>,
    /// `_BestChapterStatsHistory`: best results per chapter and difficulty
    /// (16 chapters x 4 difficulties at most).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub best_chapters: Vec<ChapterStats>,
    /// `_BestCampaignStatsHistory`: best cleared run per difficulty.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub best_runs: Vec<RunRecord>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DifficultyClears {
    pub difficulty: Difficulty,
    #[cfg_attr(feature = "schemas", schemars(range(max = 99_999)))]
    pub clears: u32,
}

/// Clockwork Castellans (`GmSrRamon`, Ramon Salazar figures).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Castellans {
    /// `GameStatsManager._ChapterFigures`: chapters whose castellan is
    /// destroyed.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub chapters: Vec<ChapterRef>,
    /// `GimmickManager.SystemSaveData`: destroyed castellan gimmicks.
    #[cfg_attr(feature = "schemas", schemars(range(max = 16)))]
    pub destroyed: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Challenges {
    /// `_ExPoint`: CP (challenge points) left to spend. CP only comes from
    /// one-time challenges: about 59,900 main story + 31,600 Separate Ways.
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub points: u32,
    /// Completed challenges, main story list (`SaveRecordList`, 111 records;
    /// the menu lists 101, the rest are hidden).
    #[cfg_attr(feature = "schemas", schemars(range(max = 111)))]
    pub main_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 111)))]
    pub main_total: u32,
    /// Completed challenges, Separate Ways list (`SaveRecordList_Cp11`, 60
    /// records; the menu lists 49).
    #[cfg_attr(feature = "schemas", schemars(range(max = 60)))]
    pub separate_ways_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 60)))]
    pub separate_ways_total: u32,
    /// Every challenge that is completed or has progress.
    #[cfg_attr(feature = "schemas", schemars(length(max = 171)))]
    pub records: Vec<ChallengeRecord>,
}

/// `chainsaw.GameRecordData`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChallengeRecord {
    /// `chainsaw.GameRecordID`: 0-110 main story, 200-259 Separate Ways.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 259)))]
    pub id: u32,
    /// `_IsUnlock`: the challenge is completed.
    pub completed: bool,
    /// `_Count`: progress of counting challenges.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub count: i64,
    /// `_ProgressBitFlag`: progress of checklist challenges.
    pub progress_bits: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BonusShop {
    /// Bonuses unlocked in the shop (`chainsaw.ExShopBonusID`: 434 values).
    #[cfg_attr(feature = "schemas", schemars(range(max = 434)))]
    pub available: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 434)))]
    pub purchased: u32,
    /// `chainsaw.ExShopBonusID` of purchased bonuses.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 434), inner(range(max = 433)))
    )]
    pub purchased_ids: Vec<u32>,
}

/// `chainsaw.ShootingGalleryManager.SystemHighScoreData`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GalleryBest {
    /// `Stage`: gallery stage index (0-11).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 11)))]
    pub stage: u32,
    /// `PlaceId`: the shooting range the score was set at (an internal
    /// scene name such as `st57_101_cp10_chp1_3`).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 64), regex(pattern = r"^[A-Za-z0-9_]*$"))
    )]
    pub place: String,
    /// No cap found (S-rank goals are 5,000-18,000); a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub high_score: u64,
    pub cleared: bool,
    /// `IsAllCoin`: every coin target was hit.
    pub all_coins: bool,
    /// `BestRank`, stored as text ("0"-"3").
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub best_rank: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Mercenaries {
    /// `InfoSaveData1021.bOpenGame`.
    pub opened: bool,
    /// `UnlockCharaKinds`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub characters_unlocked: Vec<MercenariesCharacter>,
    /// `UnlockStageKinds`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub stages_unlocked: Vec<MercenariesStage>,
    /// `ResultSaveData1021.HighScores`: best result per stage and character.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub high_scores: Vec<MercenariesScore>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MercenariesScore {
    pub stage: MercenariesStage,
    pub character: MercenariesCharacter,
    /// The score counter's cap (RE4CabbyCodes `kMercScoreMax`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 9_999_999)))]
    pub score: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank: Option<MercenariesRank>,
    /// Stages hold 150 enemies (Fandom wiki); the Docks count is
    /// unconfirmed, so a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(max = 999)))]
    pub max_combo: u32,
    /// `SendRanking`: the score was sent to the online ranking.
    pub sent_to_ranking: bool,
}

/// `chainsaw.gui.SaveSlotInfo`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LoadMenuEntry {
    /// `SlotIndex`: 0 auto save, 1-20 slots, 100 Separate Ways auto save,
    /// 101 and up Separate Ways slots.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 199)))]
    pub slot_index: u32,
    pub chapter: ChapterRef,
    /// `Stage`: `chainsaw.StageID` of the save point.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 999_999)))]
    pub stage: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SAVES)))]
    pub save_count: u32,
    /// `MainCampaignClearCount`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 9_999)))]
    pub clear_count: u32,
    /// `JustMainCampaignCleared`: a clear save made at the ending.
    pub just_cleared: bool,
    /// `JustChapterCleared`: saved on a chapter's results screen.
    pub just_chapter_cleared: bool,
}

// ---- story slots -----------------------------------------------------------------

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// The game keeps no save date in the file; this is the file's time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_modified_at_ms: Option<i64>,
    pub campaign: Campaign,
    /// The load-menu slot number (1-20), 0 for the auto save.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub slot: u32,
    pub auto_save: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    /// The chapter the save is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter: Option<ChapterRef>,
    /// `_InitialSettings._Chapter`: where this run (or chapter select) began.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_chapter: Option<ChapterRef>,
    /// Cleared runs carried by this save; the game's "Playthroughs" count
    /// is this plus one.
    #[cfg_attr(feature = "schemas", schemars(range(max = 9_999)))]
    pub clears: u32,
    /// `clears + 1`, the run number (New Game+ when above 1).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10_000)))]
    pub playthrough: u32,
    /// `_JustClear._MainCampaign`: the clear save made at the ending.
    pub just_cleared: bool,
    /// `_SaveCount`: saves so far in this run (shown as "Times Saved").
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SAVES)))]
    pub save_count: u32,
    /// `_ChapterSaves`: saves per chapter.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub chapter_saves: Vec<ChapterCount>,
    /// The play time the game shows: elapsed minus cutscenes and pauses.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_RUN_SECONDS)))]
    pub play_time_seconds: u64,
    pub clock: Clock,
    /// Results-screen counters of this run so far: finished chapters plus
    /// the current one.
    pub totals: CombatTotals,
    /// Hits / shots * 100, when any shot was fired.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100.0)))]
    pub accuracy_percent: Option<f64>,
    /// `_CurrentChapterStatsHistorySave`: finished chapters of this run.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub chapters: Vec<ChapterStats>,
    /// `_OngoingSave`: the chapter in progress.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_chapter: Option<OngoingChapter>,
    /// `InventoryManager.PTAS` (`GuiMaxValueDefinition.PTAS_MAX` 999,999,999).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 999_999_999)))]
    pub pesetas: Option<u32>,
    /// `InGameShopManager.SpinelCount` (capped at 9,999).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 9_999)))]
    pub spinels: Option<u32>,
    /// `PlayerBaseBackup` / `PartnerBaseBackup`: health and place of the
    /// player characters and partners.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub characters: Vec<CharacterState>,
    /// Attache case contents per owner.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub inventories: Vec<Inventory>,
    /// `ArmouryManager.ArmouryItems`: weapons in the storage.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub stored_weapons: Vec<Weapon>,
    /// Other items in the storage (attachments, armor); `count` is the
    /// stack size there.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub stored_items: Vec<ItemStack>,
    /// `ItemGetDataList`: every item kind picked up in this run
    /// (`chainsaw.ItemID` has 326 items).
    #[cfg_attr(feature = "schemas", schemars(length(max = 326)))]
    pub items_obtained: Vec<ItemRef>,
    /// Treasure and gem kinds among `items_obtained` (52 such item ids).
    #[cfg_attr(feature = "schemas", schemars(range(max = 52)))]
    pub treasures_obtained: u32,
    /// `InGameShopManager.WeaponCustomMaxRecord`: weapons upgraded to the
    /// maximum.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub fully_upgraded_weapons: Vec<ItemRef>,
    /// `InGameShopRewardSaveDatas` with progress: spinel rewards bought.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub spinel_rewards_bought: u32,
    /// `IsTreasureCombined`: a gem was set into a treasure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub treasure_combined: Option<bool>,
    /// `CharmManager.GameSaveRecordList`: the charms hung on the attache
    /// case, one record per hook (3 hooks; empty hooks left out).
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub case_charms: Vec<CaseCharm>,
    /// `CharmManager.LotteryTable._CurrnetCount`: draws per charm gacha
    /// table.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(max = 100_000))))]
    pub charm_draws: Vec<u32>,
    /// `QuestManager.QuestOrderSaves`: merchant requests given so far (19
    /// in the main story, 7 in Separate Ways).
    #[cfg_attr(feature = "schemas", schemars(length(max = 19)))]
    pub requests: Vec<Request>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 19)))]
    pub requests_completed: u32,
    /// `ShootingGalleryManager._RecordDataList`: this run's gallery results
    /// (12 games).
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub shooting_gallery: Vec<GalleryStage>,
    /// `GameRecordManager.GameSaveRecordList`: per-run challenge counters.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub challenge_counters: Vec<ChallengeCounter>,
    /// `LevelMapDataManager.Detected`: map areas revealed.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub map_areas_revealed: u32,
    /// `GameRankSystem`: the hidden dynamic difficulty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamic_difficulty: Option<DynamicDifficulty>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChapterCount {
    pub chapter: ChapterRef,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SAVES)))]
    pub count: u32,
}

/// `share.GameClock.GameSaveData`.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Clock {
    /// `_GameElapsedTime`.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_RUN_SECONDS)))]
    pub elapsed_seconds: u64,
    /// `_DemoSpendingTime`: cutscenes.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_RUN_SECONDS)))]
    pub cutscene_seconds: u64,
    /// `_InventorySpendingTime`: inside the attache case.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_RUN_SECONDS)))]
    pub inventory_seconds: u64,
    /// `_PauseSpendingTime`.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_RUN_SECONDS)))]
    pub pause_seconds: u64,
    /// `PlaythroughStatsSave._TotalPlaythoughTime`, when set: only on
    /// New Game+ saves, and it can pass `elapsed_seconds`, so it seems to
    /// add up the earlier runs too.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_PROFILE_SECONDS)))]
    pub playthrough_seconds: Option<u64>,
}

/// `chainsaw.OngoingStatsSave`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OngoingChapter {
    /// `_ChapterStartTime`: the run clock when the chapter began.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_RUN_MS)))]
    pub started_at_ms: u64,
    #[serde(flatten)]
    pub combat: Combat,
    /// `_BossLapSaves`: boss fights of this chapter.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub boss_fights: Vec<BossFight>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BossFight {
    /// `chainsaw.CharacterKindID` of the boss.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 9_999_999)))]
    pub boss: i64,
    /// The run clock when the fight began.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_RUN_MS)))]
    pub started_at_ms: u64,
    /// Absent while the fight is unfinished.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_RUN_MS)))]
    pub ended_at_ms: Option<u64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CharacterState {
    pub role: Role,
    /// Index of the character's context id (4 Leon and 5 Ashley as player).
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 999_999)))]
    pub context: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -100_000, max = 100_000)))]
    pub hp: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub max_hp: i32,
    /// `_CurrentStageID`.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 999_999)))]
    pub stage: i64,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Player,
    Partner,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    Leon,
    Ashley,
    Ada,
}

/// The four inventories one owner has (`ContextID` group 0-3): the attache
/// case grid (`weapons` and `items` with `inCase`), then the key item,
/// treasure and unique lists, which take no room in the case.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    /// `ContextID._Index` of the inventory (4000 Leon, 4100 Ashley, 4200
    /// Ada; 6300 holds only a Red9 on every corpus save, owner unknown).
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 999_999)))]
    pub owner_index: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<Owner>,
    /// `InventorySize.CurrInventorySize`: attache case size step
    /// (`chainsaw.AttacheCaseSize`, S 0 to XXL 4).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 16)))]
    pub case_size: Option<i32>,
    /// The case grid for `case_size`, when it is a known step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case_grid: Option<CaseGrid>,
    /// `AttacheCaseGameSaveData.SkinSettingSaveData`: the skin this
    /// owner's case wears.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skin: Option<CaseSkin>,
    /// Case skins among this owner's unique items: every skin unlocked.
    #[cfg_attr(feature = "schemas", schemars(length(max = 7)))]
    pub skins_owned: Vec<CaseSkin>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub weapons: Vec<Weapon>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub items: Vec<ItemStack>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub key_items: Vec<ItemStack>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub treasures: Vec<Treasure>,
    /// Unique items (attache cases, maps, recipes, charms).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub uniques: Vec<ItemStack>,
}

/// The attache case grid of one size step.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CaseGrid {
    pub size: CaseSize,
    /// S 10, M 12, L 12, XL 13, XXL 13.
    #[cfg_attr(feature = "schemas", schemars(range(min = 10, max = MAX_CASE_COLUMNS)))]
    pub columns: u32,
    /// S 7, M 7, L 8, XL 8, XXL 9.
    #[cfg_attr(feature = "schemas", schemars(range(min = 7, max = MAX_CASE_ROWS)))]
    pub rows: u32,
    /// Cells covered by the items on the grid (their footprints).
    #[cfg_attr(feature = "schemas", schemars(range(max = 117)))]
    pub cells_used: u32,
}

/// An attache case skin and its perk.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CaseSkin {
    pub item: ItemRef,
    /// What the skin raises the drop rate of; absent when the item is not
    /// a known skin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub perk: Option<CasePerk>,
}

/// One charm hook on the case.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CaseCharm {
    /// The hook (record index), 0-2.
    #[cfg_attr(feature = "schemas", schemars(range(max = 2)))]
    pub hook: u32,
    pub charm: ItemRef,
}

/// Columns and rows of cells an item takes. Unturned, items are 1-9
/// columns (the longest rifles and launchers) by 1-4 rows; turned, the two
/// swap.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Footprint {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 9)))]
    pub columns: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 9)))]
    pub rows: u32,
}

/// Where an item sits on the case grid (`InventoryItemSaveData`).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CasePosition {
    /// `SlotIndex.Column` of the top-left cell: 0 is the left edge.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 12)))]
    pub column: u32,
    /// `SlotIndex.Row` of the top-left cell: 0 is the top edge.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8)))]
    pub row: u32,
    /// `CurrDirection` (`chainsaw.ItemDirection`): 0 unturned, 90 turned a
    /// quarter (`Rot_090`), which swaps the footprint's columns and rows.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 90)))]
    pub rotation: u32,
    /// The cells covered as placed (the footprint, swapped when turned);
    /// absent when the item's footprint is unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub covers: Option<Footprint>,
}

/// A place in the key item or treasure list (`SlotIndex`). Key items fill
/// one row; treasures fill 3 rows, column by column.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ListSlot {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub row: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub column: u32,
}

/// `InventoryEquipSaveData`: the hand an item is equipped in
/// (`chainsaw.EquipType`, by `EquipInfos` index).
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EquipSlot {
    /// The gun in hand.
    Main,
    /// The knife.
    Sub,
    StealthKill,
}

/// `InventoryShortcutSaveData`: a quick-select slot an item is on.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shortcut {
    /// `ShortcutType`: 0 and 2 the two weapon wheels, 1 the knife.
    #[cfg_attr(feature = "schemas", schemars(range(max = 2)))]
    pub set: u32,
    pub direction: ShortcutDirection,
}

/// `chainsaw.ShortcutDirection`.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ShortcutDirection {
    Left,
    Right,
    Down,
    Up,
    Center,
    OuterLeft,
    OuterRight,
    OuterDown,
    OuterUp,
}

/// Where an item is: on the case grid, or in a list.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    /// On the attache case grid (`SlotType` Default). False for stored,
    /// key, treasure and unique items, and for `Instance` slots.
    pub in_case: bool,
    /// The item's own footprint, unturned, from the game's item catalog.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footprint: Option<Footprint>,
    /// Its cell on the case grid, when `in_case`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<CasePosition>,
    /// Its place in the key item or treasure list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_slot: Option<ListSlot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipped: Option<EquipSlot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<Shortcut>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemStack {
    pub item: ItemRef,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99_999)))]
    pub count: i32,
    #[serde(flatten)]
    pub placement: Placement,
}

/// `chainsaw.WeaponItem`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Weapon {
    pub item: ItemRef,
    #[serde(flatten)]
    pub placement: Placement,
    /// `_CurrentAmmoCount`: rounds loaded.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99_999)))]
    pub ammo: i32,
    /// `_CurrentAmmo`: item id of the loaded ammo, when any.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999_999_999)))]
    pub ammo_item: Option<i64>,
    /// `_CurrentDurability` (knives).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub durability: i32,
    /// `_CurrentCondition` has `ItemConditionFlag.Broken` (a knife at 0
    /// durability).
    pub broken: bool,
    /// `_CurrentTacticalAmmoCount`, when not 0. Meaning unconfirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99_999)))]
    pub tactical_ammo: Option<i32>,
    /// `_CustomLevelInWeapon`: upgrade levels, 0-based (the shop shows
    /// level + 1).
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub upgrades: Vec<Upgrade>,
    /// `_LimitBreakLevelInWeapon`: the exclusive upgrade, once bought.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclusive_upgrade: Option<ExclusiveUpgrade>,
    /// `_CurrentWeaponPartsCustom`: the attachments fitted to this weapon.
    /// A fitted attachment has no cell of its own; a loose one is an item
    /// on the grid.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub attachments: Vec<ItemRef>,
    /// `ArmouryItemSaveData.CurrVirtualStackCount` for stored weapons.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99_999)))]
    pub stored_count: Option<i32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Upgrade {
    pub kind: UpgradeKind,
    /// 0-based; most stats have 5 levels, Blacktail AC reload speed has 6.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub level: u32,
}

/// `chainsaw.CommonCustomCategory` and `chainsaw.IndividualCustomCategory`.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum UpgradeKind {
    Firepower,
    Stabilization,
    AmmoCapacity,
    ShotgunSpread,
    CriticalRate,
    Penetration,
    UsableAmmo,
    Reload,
    Repair,
    Polish,
    Durability,
    ReloadSpeed,
    RateOfFire,
    AmmoCost,
    FlameDistance,
    Other,
}

/// `chainsaw.LimitBreakCustomCategory`.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ExclusiveUpgrade {
    CriticalRate,
    Firepower,
    ShotgunSpread,
    Penetration,
    AmmoCapacity,
    RateOfFire,
    Durability,
    QuickReload,
    CombatSpeed,
    Unbreakable,
    BlastRange,
    Other,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Treasure {
    pub item: ItemRef,
    /// Gems set into a combinable treasure (`_CombinedItemId`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub gems: Vec<ItemRef>,
    #[serde(flatten)]
    pub placement: Placement,
}

/// `chainsaw.QuestManager.QuestOrderSaveData`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Request {
    /// `chainsaw.QuestID`: 10001-10030 main story, 11001-11030 Separate Ways.
    #[cfg_attr(feature = "schemas", schemars(range(min = 10_001, max = 11_030)))]
    pub id: u32,
    /// Every task of the request is done.
    pub completed: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = 16)))]
    pub tasks: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 16)))]
    pub tasks_completed: u32,
    /// `_HasFoundStrongEnemy`.
    pub found_target: bool,
}

/// `chainsaw.ShootingGalleryManager.RecordData`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GalleryStage {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 11)))]
    pub stage: u32,
    pub unlocked: bool,
    pub cleared: bool,
    /// `_ClearRank` (0 none, 1-3).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub clear_rank: u32,
    /// `_RewardRank`: the best reward token earned (0-3).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub reward_rank: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub high_score: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub displayed_high_score: u32,
    /// `_DefeatNum`: targets hit in the best run.
    #[cfg_attr(feature = "schemas", schemars(range(max = 9_999)))]
    pub targets_hit: u32,
    /// `_RemainingTime`: seconds left in the best run.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 3600.0)))]
    pub remaining_seconds: f64,
    /// `_IsMedalAllDefeat`: every skull target was hit (the gold token).
    pub all_targets: bool,
}

/// `chainsaw.GameRecordGameSaveData`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChallengeCounter {
    /// The challenge (`chainsaw.GameRecordID`) this counter feeds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 259)))]
    pub challenge: Option<u32>,
    /// `_RecordParamID`.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 999)))]
    pub param: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub count: i64,
    /// `_Unattainable`: bits the run can no longer reach.
    pub unattainable_bits: u32,
}

/// `chainsaw.GameRankSystem.GameRankSaveData`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DynamicDifficulty {
    #[cfg_attr(feature = "schemas", schemars(range(min = -100_000.0, max = 100_000.0)))]
    pub action_point: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -100_000.0, max = 1_000_000.0)))]
    pub item_point: f64,
    /// `RankPointKillCount`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub kill_count: u32,
    /// `IsInfiniteSavePoint`.
    pub infinite_save_points: bool,
}
