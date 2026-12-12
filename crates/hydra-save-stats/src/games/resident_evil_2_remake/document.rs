//! The RE2R stats document. Bounds are game limits where the game has one
//! (sources in the module comment of `mod.rs`), otherwise generous sanity caps.

#[cfg(feature = "schemas")]
use schemars::JsonSchema;
use serde::Serialize;

/// Ten years: a sanity cap for any stored duration.
#[cfg(feature = "schemas")]
pub const MAX_SECONDS: u64 = 315_360_000;
/// 2019-01-01T00:00:00Z, the month the game came out.
pub const MIN_UNIX_MS: i64 = 1_546_300_800_000;
/// 2100-01-01T00:00:00Z.
pub const MAX_UNIX_MS: i64 = 4_102_444_800_000;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub integrity: Integrity,
    /// Other folders in the snapshot that hold RE2R saves (an emulator's or a
    /// second account's). Only the most recently written folder is read.
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub other_save_folders: u32,
    /// `data00-1.bin`: records, unlocks and everything kept across games.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemSave>,
    /// `data021Slot.bin`: The Ghost Survivors.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ghost_survivors: Option<GhostSurvivors>,
    /// The auto save (`data000.bin`) and the manual slots (`data001Slot.bin`
    /// to `data020Slot.bin`), in slot order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 21)))]
    pub slots: Vec<Slot>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// Every file read has a valid murmur3 signature.
    pub checksum_valid: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = 23)))]
    pub files_checked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 23)))]
    pub files_valid: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 23)))]
    pub files: Vec<FileCheck>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileCheck {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 260)))]
    pub file: String,
    pub kind: FileKind,
    /// The murmur3 signature in the last 4 bytes matches the file.
    pub signature_valid: bool,
    /// The encrypted `DSSSDSSS` block decrypts with the game's key.
    pub key_valid: bool,
    /// The object tree parses and ends exactly at the signature.
    pub tree_valid: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub container_version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub file_modified_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    System,
    GhostSurvivors,
    AutoSave,
    ManualSave,
}

/// A raw game id with its name when known.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RawId {
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 1023)))]
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
}

/// `MainFlowManager.ScenarioType`. `leon_b`/`claire_b` are the 2nd runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Scenario {
    LeonA,
    ClaireA,
    LeonB,
    ClaireB,
    /// The 4th Survivor.
    Hunk,
    /// The Tofu Survivor.
    Tofu,
    /// The Ghost Survivors hub.
    GhostSurvivors,
    ForgottenSoldier,
    Runaway,
    NoTimeToMourn,
    NoWayOut,
}

/// `MainFlowManager.Difficulty`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Assisted,
    Standard,
    Hardcore,
}

/// `RecordManager.RANK`.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Rank {
    SPlus,
    S,
    A,
    B,
    C,
}

// ---------------------------------------------------------------- system save

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SystemSave {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 260)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// Time the game has been running, title screen and menus included
    /// (`GameClock._SystemElapsedTime`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SECONDS)))]
    pub game_running_seconds: Option<u64>,
    /// `RegionType`: 1 Japan, 2 USA, 3 Europe, 4 Asia.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<RawId>,
    /// The first new game was a Leon scenario (`IsFirstPlayLeon`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_play_leon: Option<bool>,
    /// The id the next new game gets; it counts the new games started.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub latest_game_id: Option<i64>,
    /// `IsClearedGameImmediately` as stored.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cleared_game_immediately: Option<bool>,
    /// Last time RE.NET was reached (`LastReNetOnTicks`, read as UTC).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = MIN_UNIX_MS, max = MAX_UNIX_MS)))]
    pub last_re_net_on_at_ms: Option<i64>,
    /// Every scenario and difficulty with a clear, a time, a save count or a
    /// rank (`IsClearedGame`, `ClearTime`, `SaveCount`, `ClearRank`, 7
    /// scenarios x 3 difficulties).
    #[cfg_attr(feature = "schemas", schemars(length(max = 21)))]
    pub clears: Vec<ScenarioClear>,
    /// Distinct main campaigns cleared (Leon A, Claire A, Leon B, Claire B)
    /// on any difficulty.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4)))]
    pub main_campaigns_cleared: u32,
    pub the_4th_survivor: ExtraClear,
    /// The Tofu Survivor and its four unlockable variants.
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub tofu: Vec<TofuClear>,
    /// All 91 records in `RecordId` order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 91)))]
    pub records: Vec<RecordEntry>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 91)))]
    pub records_cleared: u32,
    /// Unlocked rewards (`IsOpenedReward`), in `RewardId` order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 132)))]
    pub rewards: Vec<RewardEntry>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 132)))]
    pub rewards_unlocked: u32,
    /// Items ever obtained (`GetItemList`, by `Item.ID`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 297)))]
    pub items_obtained: Vec<RawId>,
    /// Weapons ever obtained (`GetWeaponList`, by `WeaponType`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 383)))]
    pub weapons_obtained: Vec<RawId>,
    /// File ids ever picked up (`GetFileList`, `File.ID` order).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 90), inner(range(max = 90)))
    )]
    pub files_obtained: Vec<u32>,
    /// Mr. Raccoon figures destroyed, by `RaccoonID` (15 in the main game).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 20), inner(range(max = 19)))
    )]
    pub mr_raccoons_destroyed: Vec<u32>,
    /// Safes and dial locks opened, by `RecordDialLock`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub locks_opened: Vec<RawId>,
    /// Hidden items found from the photo hints ("Treasure Hunter").
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 2)))]
    pub treasures_found: Option<u32>,
    /// The costume picked for each character.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub costumes_selected: Vec<CostumeChoice>,
    /// Costume entries marked as seen in the costume menu.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub costumes_seen: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ScenarioClear {
    pub scenario: Scenario,
    pub difficulty: Difficulty,
    pub cleared: bool,
    /// The best ranked clear time (play time without cutscenes and pauses).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SECONDS)))]
    pub best_time_seconds: Option<u64>,
    /// Saves made in the best run; the game counts at most 999.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 999)))]
    pub save_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank: Option<Rank>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExtraClear {
    pub cleared: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SECONDS)))]
    pub best_time_seconds: Option<u64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TofuClear {
    pub tofu: TofuType,
    pub cleared: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SECONDS)))]
    pub best_time_seconds: Option<u64>,
}

/// `MainFlowManager.TofuType`.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TofuType {
    Tofu,
    Konjac,
    UiroMochi,
    Flan,
    Annin,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RecordEntry {
    /// `RecordId`: 0 is RECORD_001.
    #[cfg_attr(feature = "schemas", schemars(range(max = 90)))]
    pub id: u32,
    /// `None` for the hidden records.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
    /// `RecordProgressNumber`: the count, time or step total the record checks.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000_000)))]
    pub progress: i64,
    pub cleared: bool,
    /// Cleared and not yet looked at in the records menu.
    pub is_new: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RewardEntry {
    /// `RewardId`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 132)))]
    pub id: u32,
    pub kind: RewardKind,
    /// Index within its kind (`COSTUME_03` is 3).
    #[cfg_attr(feature = "schemas", schemars(range(max = 77)))]
    pub index: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
    /// Not yet looked at in the menu.
    pub is_new: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RewardKind {
    Mode,
    Costume,
    Weapon,
    ConceptArt,
    Figure,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CostumeChoice {
    pub survivor: RawId,
    pub costume: RawId,
}

// -------------------------------------------------------- the ghost survivors

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GhostSurvivors {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 260)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// Runs started (`RoguePlayCount`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub play_count: Option<u32>,
    /// The four stories, in `LostType` order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub stories: Vec<GhostStory>,
    /// No Time to Mourn routes cleared ("Sewer Explorer" needs both).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 2)))]
    pub no_time_to_mourn_routes_cleared: Option<u32>,
    /// `DefeatEnemyCount_Normal` and `_Training` as stored at the end of a run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub enemies_defeated: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub enemies_defeated_training: Option<u32>,
    /// `UseHandGunBulletCount_Normal` and `_Training` ("Gunslinger").
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub handgun_shots: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub handgun_shots_training: Option<u32>,
    /// `RogueRaccoonFigureCount`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 20)))]
    pub mr_raccoons_count: Option<u32>,
    /// Ghost Survivors Mr. Raccoons destroyed, by `RaccoonID`.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 20), inner(range(max = 19)))
    )]
    pub mr_raccoons_destroyed: Vec<u32>,
    /// All 15 records in `RogueRecordId` order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 15)))]
    pub records: Vec<GhostRecord>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 15)))]
    pub records_cleared: u32,
    /// Accessories unlocked (`IsOpenedRogueReward`, by `RogueRewardId`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 15)))]
    pub accessories_unlocked: Vec<RawId>,
    /// Accessories worn (`AccessoryEquipSettings`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub accessories_equipped: Vec<AccessoryChoice>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GhostStory {
    pub story: Scenario,
    pub cleared: bool,
    pub cleared_training: bool,
    /// Best clear time, normal and training.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SECONDS)))]
    pub best_time_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SECONDS)))]
    pub best_time_training_seconds: Option<u64>,
    /// The story's special condition met (`IsSpecialClearedRogue`).
    pub special_cleared: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GhostRecord {
    #[cfg_attr(feature = "schemas", schemars(range(max = 14)))]
    pub id: u32,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: &'static str,
    pub cleared: bool,
    pub is_new: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AccessoryChoice {
    pub survivor: RawId,
    /// `SurvivorDefine.Accessory`.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 1023)))]
    pub accessory: i64,
}

// ---------------------------------------------------------------- game slots

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 260)))]
    pub file: String,
    /// 0 is the auto save, 1-20 the manual slots.
    #[cfg_attr(feature = "schemas", schemars(range(max = 20)))]
    pub slot: u32,
    pub kind: FileKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// The game's save time, PC local time with no zone.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^20\d\d-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])T([01]\d|2[0-3]):[0-5]\d:[0-5]\d$"
        ))
    )]
    pub saved_at_local: Option<String>,
    /// `GimmickUtilManager.FirstSavedTimeStamp`, PC local time with no zone.
    /// Runs saved in one sitting share it, so it seems to mark the first save
    /// since the game was started.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^20\d\d-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])T([01]\d|2[0-3]):[0-5]\d:[0-5]\d$"
        ))
    )]
    pub first_saved_at_local: Option<String>,
    /// When this run started (`GameStartTicks`, UTC).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = MIN_UNIX_MS, max = MAX_UNIX_MS)))]
    pub game_started_at_ms: Option<i64>,
    /// First save of this run (`FirstSaveTicks`, UTC).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = MIN_UNIX_MS, max = MAX_UNIX_MS)))]
    pub first_save_at_ms: Option<i64>,
    /// Game language when saved, from the save menu text (`en`, `es`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z]{2,3}([-_][A-Za-z0-9]{2,8})?$"))
    )]
    pub language: Option<String>,
    /// The save menu's slot title and detail lines, in the game's language.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub menu_title: Option<String>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 16), inner(length(max = 256)))
    )]
    pub menu_details: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<Scenario>,
    /// The character played (`SurvivorTypeValue`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survivor: Option<RawId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    /// Saves made in this run; the game stops counting at 999.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 999)))]
    pub save_count: Option<u32>,
    /// The run's id within this profile; saves of one run share it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub game_id: Option<i64>,
    /// `Location.ID`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<RawId>,
    /// `Map.ID` of the room.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1023)))]
    pub area_id: Option<i64>,
    /// The story step (`ScenarioDefine.ScenarioNo`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter: Option<Chapter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub play_time: Option<PlayTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accuracy: Option<Accuracy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamic_difficulty: Option<DynamicDifficulty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_records: Option<RunRecords>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<PlayerStats>,
    /// Characters with a state in this run (`PlayerList`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 14)))]
    pub characters: Vec<CharacterState>,
    /// One inventory per character played in this run.
    #[cfg_attr(feature = "schemas", schemars(length(max = 14)))]
    pub inventories: Vec<Inventory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_box: Option<ItemBox>,
    /// Item pick-ups counted for the run (`GetItemCount`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub item_pickups: Option<u32>,
    /// Costumes worn in this run.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub costumes: Vec<CostumeChoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enemies: Option<Enemies>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<MapProgress>,
    /// The partner following the player (`ActivePartner`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partner: Option<RawId>,
    /// Tutorials already shown (`IsDispTutorial`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 61)))]
    pub tutorials_shown: Option<u32>,
    /// The last file read (`readFileId`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1023)))]
    pub last_read_file_id: Option<i64>,
    /// `RegionType` of the game that wrote the save.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<RawId>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 42)))]
    pub id: i64,
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^s0[1-5]_\d{4}$")))]
    pub code: &'static str,
}

/// `GameClock` times for the run.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayTime {
    /// The time the results screen ranks: elapsed minus cutscenes and pauses
    /// (`ActualRecordTime`; inventory time counts).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SECONDS)))]
    pub record_seconds: u64,
    /// Elapsed minus cutscenes, inventory and pauses (`ActualPlayingTime`).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SECONDS)))]
    pub playing_seconds: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SECONDS)))]
    pub elapsed_seconds: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SECONDS)))]
    pub cutscene_seconds: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SECONDS)))]
    pub inventory_seconds: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SECONDS)))]
    pub pause_seconds: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Accuracy {
    /// `Accuracy.FireCount`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub shots_fired: u32,
    /// `Accuracy.ContactCount`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub hits: u32,
    /// Hits per shot, 0-100 (a shotgun blast can hit more than once).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 10_000.0)))]
    pub hit_percent: Option<f64>,
}

/// `GameRankSystem`: the hidden adaptive difficulty.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DynamicDifficulty {
    /// `GameRank`, `RankNo` 0-19.
    #[cfg_attr(feature = "schemas", schemars(range(max = 19)))]
    pub rank: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1_000_000.0, max = 1_000_000.0)))]
    pub rank_points: f64,
}

/// Run counters the records and the clear rank check.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RunRecords {
    /// Item box openings ("Minimalist" needs none).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub item_box_openings: u32,
    /// Recovery items used ("Frugalist" needs none).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub healing_items_used: u32,
    /// Weapon uses in Ada's segment other than the EMF Visualizer
    /// (`NumberOfRecord053`, "One Slick Super-spy").
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub ada_weapon_uses: u32,
    /// A bonus (infinite) weapon was used.
    pub used_special_weapon: bool,
    pub used_aim_assist: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayerStats {
    /// `PlayerType`: 0 Leon, 1000 Claire, 2000 Ada, 3000 Sherry.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 99_999)))]
    pub player_type: i64,
    /// `TotalMovingDistance`, in metres.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100_000_000.0)))]
    pub distance_meters: f64,
    /// `Pedometer` ("A Small Carbon Footprint" needs 14000 or fewer).
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000_000)))]
    pub steps: u32,
    /// `DamagedNumber`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub times_damaged: u32,
    /// `CounterAttackNumber`: sub-weapon counterattacks.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub counterattacks: u32,
    /// Weapons fired or swung in this run (`UseWeapons`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 383)))]
    pub weapons_used: Vec<RawId>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CharacterState {
    pub survivor: RawId,
    /// Health; 1200 is full for the main characters.
    #[cfg_attr(feature = "schemas", schemars(range(min = -100_000, max = 100_000)))]
    pub hp: i64,
    pub poisoned: bool,
    /// Weapons the character holds outside the inventory grid.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub owned_weapons: Vec<WeaponState>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponState {
    pub weapon: RawId,
    /// Upgrade bits (`WeaponParts`: A 1, B 2, C 4).
    #[cfg_attr(feature = "schemas", schemars(range(max = 7)))]
    pub parts: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub survivor: RawId,
    /// Usable slots: 8 at the start, up to 20 with hip pouches.
    #[cfg_attr(feature = "schemas", schemars(range(max = 20)))]
    pub slot_count: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 20)))]
    pub items: Vec<Stack>,
    /// The main and sub weapon last held (`_MainData`, `_SubData`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_weapon: Option<RawId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub_weapon: Option<RawId>,
    /// Weapons on the four d-pad shortcuts (`_ShortcutDataList`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub shortcut_weapons: Vec<RawId>,
}

/// One inventory or item box stack.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stack {
    /// Grid slot (inventory) or box position (item box).
    #[cfg_attr(feature = "schemas", schemars(range(max = 399)))]
    pub slot: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<RawId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon: Option<RawId>,
    /// Items in the stack, or rounds loaded in a weapon (-1: none to count).
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 1_000_000)))]
    pub count: i64,
    /// Upgrade bits on a weapon (`WeaponParts`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 7)))]
    pub parts: Option<u32>,
    /// The ammo item a weapon is loaded with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ammo: Option<RawId>,
    /// The item a stack carries inside it (an unopened safe's or box's contents).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub additional_item: Option<RawId>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemBox {
    /// Filled positions; the box holds up to 400.
    #[cfg_attr(feature = "schemas", schemars(range(max = 400)))]
    pub used: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 400)))]
    pub items: Vec<Stack>,
    /// `ItemBoxSortOrder`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub sort_order: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Enemies {
    /// `TotalEnemyKillCount`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub killed: u32,
    /// Enemies the save keeps a state for (`EnemySaveData`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub tracked: u32,
    /// Tracked enemies by `EnemyDefine.KindID`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub tracked_by_kind: Vec<KindCount>,
}

/// Tracked enemies of one kind.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct KindCount {
    /// `EnemyDefine.KindID`.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 1023)))]
    pub kind: i64,
    /// The enemy's file code, such as `em3000`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^em\d{4}$")))]
    pub code: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub tracked: u32,
    /// Tracked enemies with no hit points left, whatever killed them. This counts more
    /// than `killed`, which only counts the player's kills.
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub dead: u32,
}

/// Map screen progress.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapProgress {
    /// Rooms entered (`MapClearingResultManager` `Arrived`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub rooms_visited: u32,
    /// Rooms the map tracks for this run.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub rooms_tracked: u32,
    /// Visited rooms with nothing left to pick up (drawn blue).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub rooms_cleared: u32,
    /// Room pick-ups taken, of those tracked.
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub pickups_taken: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub pickups_tracked: u32,
    /// Map floors unlocked (`openedFloor`, 33 floors).
    #[cfg_attr(feature = "schemas", schemars(range(max = 33)))]
    pub floors_opened: u32,
    /// Typewriters, item boxes and maps marked on the map.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub typewriters_found: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub item_boxes_found: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub maps_found: u32,
    /// Windows marked on the map, and those boarded up.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub windows_found: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub windows_boarded: u32,
    /// Puzzles and other objects marked on the map.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub objects_marked: u32,
}
