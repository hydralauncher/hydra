//! The Resident Evil Requiem document. Bounds come from the game's own tables
//! (the `app.*ID` enums in `names.rs`) with headroom for updates and DLC, or
//! from sources named next to them; see the module comment in `mod.rs`.

#[cfg(feature = "schemas")]
use schemars::JsonSchema;
use serde::Serialize;

/// Read-only regex for internal enum names (`cp_A000`, `ID0010`, `it10_02_000`).
#[cfg(feature = "schemas")]
const NAME: &str = r"^[A-Za-z0-9_]{1,64}$";
/// English item and character names (`Body Armor Lv.II`, `S&S M232`).
#[cfg(feature = "schemas")]
const LABEL: &str = r"^[A-Za-z0-9 &.,:'()+\-/!?#★]{1,64}$";
/// `SocketA` to `SocketZ`: where a part fits on a weapon.
#[cfg(feature = "schemas")]
const SOCKET: &str = r"^Socket[A-Z]$";
/// The largest case grid: Leon's case after its one upgrade, 13 columns by
/// 8 rows (Game8, "Case Upgrade (8x13)"). It bounds every hand board: Grace's
/// layout is not published, but she holds at most 16 cells.
#[cfg(feature = "schemas")]
const MAX_CASE_COLUMN: i32 = 12;
#[cfg(feature = "schemas")]
const MAX_CASE_ROW: i32 = 7;

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One per save location in the snapshot (Steam Cloud folder per account,
    /// emulator folder), in snapshot order.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 16)))]
    pub save_sets: Vec<SaveSet>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveSet {
    pub location: Location,
    /// Which candidate id opened the files. The id itself is never output.
    pub key_source: KeySource,
    #[cfg_attr(feature = "schemas", schemars(range(max = 128)))]
    pub decrypted_files: u32,
    /// Every save file of the set with its container checks.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub files: Vec<FileInfo>,
    /// `data00-1.bin`: account-wide progress.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
    /// `data00-20.bin`: the Leon Must Die Forever mode's system file
    /// ("SystemSaveData(LMDF)").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leon_must_die_forever: Option<LmdfProfile>,
    /// `data000.bin`, `data001Slot.bin`, `data010Slot.bin`..., in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub slots: Vec<Slot>,
    /// The emulator's own achievement file, when the set has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emulator_achievements: Option<EmulatorAchievements>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Location {
    SteamUserdata,
    EmulatorSaves,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum KeySource {
    /// The snapshot's own store user id.
    StoreUserId,
    /// An id from an emulator config file in the same snapshot.
    EmulatorConfig,
    /// Found by searching the account space (the save carries no id).
    Recovered,
    /// No candidate opened any file.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    /// `data00-1.bin`.
    System,
    /// `data00-20.bin` (Leon Must Die Forever).
    SystemLmdf,
    /// `data000.bin` and `data001Slot.bin`.
    AutoSave,
    /// `data010Slot.bin` and up.
    ManualSave,
    /// Any other `.bin` (`data200Slot.bin`).
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 260)))]
    pub file: String,
    pub kind: FileKind,
    /// The slot number in the file name (`-1` system, `-20` system extra).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -20, max = 999)))]
    pub slot: Option<i32>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 67_108_864)))]
    pub size: u64,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// `DSSS` magic, version 2, a Mandarin flavor.
    pub container_valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flavor: Option<u32>,
    /// murmur3_32 of the file against its last 4 bytes. Needs no key.
    pub signature_valid: bool,
    /// Plain length the footer declares.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 67_108_864)))]
    pub declared_length: Option<u64>,
    pub decrypted: bool,
    /// Slices whose CityHash64 matched (all of them once decrypted).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub slices_verified: Option<u32>,
    /// Slices whose header ElGamal `c1` values are the game encoder's
    /// constant (g^20 mod p).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub slices_elgamal_valid: Option<u32>,
    /// The object tree parsed and ended exactly at the end of the body.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree_valid: Option<bool>,
    /// The file's own `SaveFileDetail.Slot` equals the slot in its name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail_slot_matches: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    NotMandarin,
    Truncated,
    /// No candidate id passed the first slice's CityHash64.
    NoMatchingKey,
    /// The key matched but a later slice's CityHash64 failed.
    SliceChecksum,
    Inflate,
    /// Decrypted, but the object tree did not parse.
    Tree,
    Unreadable,
}

/// A hashed enum value: `id` is the hash the game stores, `name` the
/// internal enum name when known, `label` its English name when a public
/// table has it (items and characters, see `labels.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IdRef {
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = LABEL)))]
    pub label: Option<&'static str>,
}

/// Header every file starts with (`app.SystemSaveSlotHeader` /
/// `app.GameSaveSlotHeader`).
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveHeader {
    /// Unix seconds, from `_LastUpdatedTimeTicks` (.NET ticks).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 946_684_800_i64, max = 4_102_444_800_i64))
    )]
    pub saved_at: Option<i64>,
    /// Save counter the game keeps per file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serial_number: Option<u32>,
    /// Raw game build number (`_ApplicationVersion`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub application_version: Option<u32>,
}

// ---------------------------------------------------------------- profile --

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 260)))]
    pub file: String,
    pub header: SaveHeader,
    /// `GameDataManager.TotalClearCount`: campaign clears on this account.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub total_clear_count: Option<i32>,
    /// `GameDataManager.NewGameCount`: new games started.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub new_game_count: Option<i32>,
    /// Best clear time per difficulty (4 difficulties).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub best_times: Vec<BestTime>,
    /// CP (`AchievementManager.ClearPoint`). 62 challenges pay 297,000 CP
    /// in all (50 story + 11 Leon Must Die Forever, gamertagmythras).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 297_000)))]
    pub clear_points: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection_branch_bits: Option<u64>,
    /// In-game challenges (`bo60_00_*` story, `bo60_10_*` Leon Must Die
    /// Forever; 62 ids), merged from the system and progress lists by id.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub challenges: Vec<Challenge>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 62)))]
    pub challenges_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub bonus_contents: Vec<BonusContent>,
    /// Concept art (`bo30_*`, 56 in the story; more for Leon Must Die
    /// Forever).
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub artworks: Vec<Purchasable>,
    /// Models (`bo20_*`, 53 ids).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub figures: Vec<Purchasable>,
    /// Special-content options (infinite ammo and the like) and their
    /// unlocked choices.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub special_options: Vec<SpecialOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ex_shop: Option<ExShop>,
    /// Files read, per player board (75 files in the story).
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub collected_files: Vec<CollectedFiles>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub opened_file_sections: u32,
    /// Mr. Raccoon memoriams (`GmFragileSymbolPlaceID`, 26 ids; guides
    /// count 25).
    #[cfg_attr(feature = "schemas", schemars(length(max = 26)))]
    pub mr_raccoons: Vec<PlaceState>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 26)))]
    pub mr_raccoons_destroyed: u32,
    /// Total time the game ran, all saves (`GameClock` `SystemElapsedTime`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_elapsed_seconds: Option<u64>,
    /// Items and money carried into the next playthrough.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub carry_over: Vec<CarryOverBoard>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub carry_over_shop_items: u32,
    /// `AnalysisLogManagerApp._EndingBranch`: last ending reached (raw).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ending_branch: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wesker_flag: Option<i64>,
    /// Activated extra content (DLC) elements.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub extra_content: Vec<IdRef>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub tips_opened: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub game_over_tips_opened: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BestTime {
    pub difficulty: IdRef,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty_level: Option<Difficulty>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 359_999_999)))]
    pub seconds: u32,
}

/// The four difficulties, mapped from `ID0010`..`ID0040` in menu order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Casual,
    StandardModern,
    StandardClassic,
    Insanity,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Challenge {
    pub id: IdRef,
    pub completed: bool,
    /// CP for this challenge already paid out.
    pub reward_received: bool,
    pub hidden: bool,
    /// Progress counter toward the goal, when the challenge counts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<u32>,
    /// Steps done of a multi-step challenge (`LinkIDTableSavedata`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 256)))]
    pub steps_completed: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BonusContent {
    pub id: IdRef,
    pub completed: bool,
    pub unlocked: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Purchasable {
    pub id: IdRef,
    /// Can be bought with CP.
    pub purchase_unlocked: bool,
    pub purchased: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SpecialOption {
    pub option: IdRef,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<IdRef>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub choices: Vec<OptionChoice>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OptionChoice {
    pub id: IdRef,
    pub unlocked: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExShop {
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub items: Vec<ExShopItem>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 512)))]
    pub items_received: u32,
    /// Counters that unlock shop items.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub unlock_progress: Vec<UnlockProgress>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExShopItem {
    pub id: IdRef,
    pub purchase_unlocked: bool,
    pub acquisition_unlocked: bool,
    pub received: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct UnlockProgress {
    pub id: IdRef,
    pub progress: u32,
    pub completed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Board {
    None,
    Common,
    User00,
    User01,
    User02,
    User03,
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CollectedFiles {
    pub user: Board,
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub files: Vec<IdRef>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlaceState {
    pub place: IdRef,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CarryOverBoard {
    /// `Hand`, `ItemBox`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub board: Option<String>,
    pub user: Board,
    /// -1 when nothing is carried.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 99)))]
    pub level: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 99_999_999)))]
    pub money: i32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub items: Vec<ItemStack>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemStack {
    pub item: IdRef,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999_999)))]
    pub stock: i32,
}

// ---------------------------------------------------------- extra profile --

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LmdfProfile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 260)))]
    pub file: String,
    pub header: SaveHeader,
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub artworks: Vec<Purchasable>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ex_shop: Option<ExShop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub_game: Option<SubGame>,
}

/// `SubGame1Manager`: Leon Must Die Forever, one score table per setting.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SubGame {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_time_title: Option<bool>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub stages: Vec<SubGameStage>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SubGameStage {
    /// Raw setting id (a `SpecialContentsConfigID`-style hash, name unknown).
    pub config: u32,
    /// One entry per Forever rank (1-5), in order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub scores: Vec<SubGameScore>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SubGameScore {
    /// Position in the table, 1-based (Forever rank 1-5, inferred).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8)))]
    pub rank: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e9)))]
    pub kill_score: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e9)))]
    pub time_bonus_score: f64,
    /// Raw `BestTotalTime` (0 = none; unit unknown).
    pub best_total_time: u64,
}

// ------------------------------------------------------------------- slot --

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 260)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub slot: i32,
    pub auto_save: bool,
    pub header: SaveHeader,
    /// Saves made in this playthrough (`_SaveCount`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 99_999)))]
    pub save_count: Option<u32>,
    /// Manual saves (`SaveServiceManagerBehaviorApp._ManualSaveCount`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99_999)))]
    pub manual_save_count: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<IdRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty_level: Option<Difficulty>,
    /// The character the player controls at the save.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<IdRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objective: Option<IdRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 9999)))]
    pub objective_count: Option<u32>,
    /// Save location shown on the load screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<IdRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<IdRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_region: Option<u32>,
    pub new_game_plus: bool,
    pub ready_for_new_game_plus: bool,
    /// Clears carried by this playthrough (`GameDataManager.ClearCount`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub clear_count: Option<i32>,
    pub play_time: PlayTime,
    pub progress: Progress,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub analytics: Option<Analytics>,
    /// Player characters' state, in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub players: Vec<PlayerState>,
    /// Kills credited to the players' weapons.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub kills: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000_000)))]
    pub shots_fired: u32,
    /// Item boards (hands, item boxes) per character.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub inventory: Vec<InventoryBoard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<ItemRecords>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shop: Option<ShopTotals>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub objectives: Vec<Objective>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub quests: Vec<Quest>,
    /// Map knowledge per character.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub map: Vec<MapState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversations: Option<Conversations>,
    /// Safes (5 in the game) and BSAA containers (3-4).
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub safes: Vec<PlaceState>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub containers: Vec<PlaceState>,
    /// Dynamic difficulty rank points per character (`RankManager`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub ranks: Vec<RankPoints>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub tips_opened: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub tutorials_seen: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub investigations: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub movies_played: u32,
}

/// `GameClock` timers, whole seconds.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayTime {
    /// `GameElapsedTime`: total in-game time; the others below break it
    /// down (whether the results clock subtracts any of them is unconfirmed).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_system: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loading: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_menu: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pause: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movie: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_load: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo_mode: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tutorial: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level_progress: Option<IdRef>,
    /// Current stage asset (`st30_005`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub stage: Option<String>,
    /// Last story event seen (`_EventIDName`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub event: Option<String>,
    /// Current file section (`app.FileSectionID`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_section: Option<IdRef>,
    /// Raw hash of the running main game mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_game: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 16)))]
    pub ending_branch_index: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub one_side_mode: Option<bool>,
    /// Raw hash of the scenario time of day.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario_time: Option<u32>,
    /// Level flow units the game tracks, and how many have moved past step 0.
    #[cfg_attr(feature = "schemas", schemars(range(max = 65_536)))]
    pub flow_units: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 65_536)))]
    pub flow_units_started: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 65_536)))]
    pub timeline_events_ended: u32,
}

/// The game's own analytics counters (`AnalysisLogManagerApp`).
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Analytics {
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub battles: Vec<BattleRecord>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub game_overs: Vec<GameOverRecord>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub deaths: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub crafts: Vec<CraftRecord>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub items_crafted: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enemy_counts: Option<EnemyCounts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_counts: Option<ItemCounts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level_progress: Option<IdRef>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BattleRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<IdRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enemy: Option<IdRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon: Option<IdRef>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub attacks: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub defeats: i32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameOverRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<IdRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enemy: Option<IdRef>,
    /// Raw cause-of-death hash.
    pub cause: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub count: i32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CraftRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<IdRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<IdRef>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub count: i32,
}

/// Encounters with named enemy types (field names are the game's).
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EnemyCounts {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub double: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub switch: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub singer: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub fat: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub irritation: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub tyrant: i32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemCounts {
    /// Saves that used up save ink.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub save_ink_used: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub credits_spent: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub credits_earned: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub blood_collected: i32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    /// Body model id (100, 200, ...); which character it is was not confirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub hp: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub max_hp: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub hp_level: Option<i32>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub weapons: Vec<WeaponStats>,
    /// Rounds used (`_ConsumptionAmmoCount`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000_000)))]
    pub ammo_used: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 256)))]
    pub permanent_abilities: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponStats {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon: Option<IdRef>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub equipped: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000_000)))]
    pub shots: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub kills: i32,
}

/// One item board (`app.Inventory.SaveData`). A `Hand` board is the grid a
/// character carries; an `ItemBox` is a list; `ShareItemBox` is empty in
/// every corpus save.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct InventoryBoard {
    pub user: Board,
    /// Whose board it is: `user_00` grows by hip pouch levels (Grace's), and
    /// `user_01` by the one case upgrade and holds the weapon parts (Leon's).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<Owner>,
    /// `Hand`, `ItemBox`, `ShareItemBox`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub board: Option<String>,
    /// `_UnlockLevel`: Grace's hip pouches (0-4, four pouches) or Leon's case
    /// upgrade (0-1, one upgrade). Sources: Vandal, Evil Resource, Game8.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub unlock_level: i32,
    /// The grid at this unlock level, when public sources give it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case_grid: Option<CaseGrid>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99_999_999)))]
    pub money: i32,
    /// `_PanelItems` that sit on the board itself: every entry without
    /// `_IsDynamicInternalPanel`. Parts fitted to a weapon are under that
    /// weapon's `attachments`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub items: Vec<InventoryItem>,
    /// `_InternalPanelItems`: kept in a panel of their own, off the grid. On
    /// every corpus save this is Leon's body armor (`it10_30_*`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub internal_items: Vec<InventoryItem>,
    /// Inner-panel entries (`_IsDynamicInternalPanel`) that no
    /// `_PanelAttachments` record fits to a weapon, so their parent is not
    /// in the save. Scopes and charms on the corpus.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub unlinked_parts: Vec<Part>,
    /// Key items kept outside the grid.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub archive: Vec<ItemStack>,
    /// `_Equips`: the filled equip slots.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2)))]
    pub equipped: Vec<Equipped>,
    /// `_Shortcuts`: the filled d-pad slots.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub shortcuts: Vec<Shortcut>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    Grace,
    Leon,
}

/// A hand board's size at its unlock level. Grace starts with 8 slots and
/// each of four hip pouches adds 2 (Vandal, Evil Resource, Nerdschalk); her
/// layout in columns and rows is not published. Leon's upgraded case is 13
/// columns by 8 rows (Game8); his starting size is not reliably published
/// (a preview's 7x10 does not fit the saves), so it is left out.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CaseGrid {
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 104)))]
    pub cells: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 13)))]
    pub columns: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8)))]
    pub rows: Option<u32>,
}

/// Where an item sits (`_Position`, a `via.Int2`, and `_RotateTypeName`).
/// On a hand board it is the item's top-left cell; for a weapon part it is
/// relative to the weapon's own inner panel. Item footprints are not in the
/// save and no public table has them, so the cells an item covers are not
/// given.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CasePosition {
    /// 0 is the left edge.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CASE_COLUMN)))]
    pub column: i32,
    /// 0 is the top edge.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CASE_ROW)))]
    pub row: i32,
    /// Degrees turned (`app.InventoryPanelRotateType` None, Rot90, Rot180,
    /// Rot270); absent for a name the game does not define.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = [0, 90, 180, 270])))]
    pub rotation: Option<u16>,
}

/// One `app.Inventory.PanelItemSaveData`.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct InventoryItem {
    /// Its index in `_PanelItems` (in `_InternalPanelItems` for an internal
    /// item): what `equipped`, `shortcuts` and the save's attachment records
    /// point at.
    #[cfg_attr(feature = "schemas", schemars(range(max = 511)))]
    pub index: u32,
    pub item: IdRef,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999_999)))]
    pub stock: i32,
    /// `_StoreOrder`: the order the item was put on the board.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99_999)))]
    pub store_order: i32,
    /// On a hand board's grid.
    pub in_case: bool,
    /// Its cell, when `in_case`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<CasePosition>,
    /// Its place in an item box list (`_Position` y; x is always 0 there).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 511)))]
    pub list_slot: Option<i32>,
    /// Ammo loaded in a weapon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loaded: Option<LoadedAmmo>,
    /// `_PanelAttachments` fitted to this weapon, one per socket.
    #[cfg_attr(feature = "schemas", schemars(length(max = 26)))]
    pub attachments: Vec<Attachment>,
    /// `_StorageItems`: what a blood collector, transfusion bag or tracker
    /// holds, one entry per stored stack.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub stored: Vec<ItemStack>,
}

/// A part fitted to a weapon (`app.Inventory.PanelAttachmentSaveData`).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    /// `_AttachTargetSocketName`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SOCKET)))]
    pub socket: String,
    /// `_Level`: the part's upgrade level, 1-3 (weapons upgrade to level 3:
    /// Vandal).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 3)))]
    pub level: i32,
    /// `_ItemIDName`, or the part's own panel entry when that is known.
    pub item: IdRef,
    /// `_ItemIndex`: the part's own entry in `_PanelItems`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 511)))]
    pub index: Option<u32>,
    /// Its place on the weapon's inner panel.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<CasePosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99_999)))]
    pub store_order: Option<i32>,
}

/// An inner-panel entry with no attachment record.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Part {
    #[cfg_attr(feature = "schemas", schemars(range(max = 511)))]
    pub index: u32,
    pub item: IdRef,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999_999)))]
    pub stock: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99_999)))]
    pub store_order: i32,
    /// Relative to the inner panel it sits in.
    pub position: CasePosition,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LoadedAmmo {
    pub item: IdRef,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999_999)))]
    pub stock: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub chamber: i32,
}

/// `app.Inventory.EquipSaveData`.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipped {
    pub slot: EquipSlot,
    /// `_ItemIndex`: the item's `index` on this board.
    #[cfg_attr(feature = "schemas", schemars(range(max = 511)))]
    pub index: u32,
    /// `_ItemIDName`.
    pub item: IdRef,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EquipSlot {
    Primary,
    Secondary,
}

/// `app.Inventory.ShortcutSaveData`: a d-pad slot.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shortcut {
    pub slot: ShortcutSlot,
    /// `_ItemIndex`: the item's `index` on this board.
    #[cfg_attr(feature = "schemas", schemars(range(max = 511)))]
    pub index: u32,
    /// `_ItemIDName`.
    pub item: IdRef,
}

/// `Equip_Up` to `Equip_Right2`: each d-pad direction has two slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ShortcutSlot {
    Up,
    Up2,
    Down,
    Down2,
    Left,
    Left2,
    Right,
    Right2,
}

/// `app.ItemManager.SaveData`: the item and recipe ids a run has collected.
/// The id tables hold 414 items, 41 recipes and 31 recipe sections; the
/// bounds leave room for updates.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemRecords {
    /// `_PickedupItemHashes`: item kinds picked up.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub picked_up: Vec<IdRef>,
    /// `_AcquiredItemHashes`: item kinds obtained by any means.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub acquired: Vec<IdRef>,
    /// `_ForceUsedItemHashes`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub force_used: Vec<IdRef>,
    /// `_UnlockedCraftRecipeIDHashes`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub craft_recipes_unlocked: Vec<IdRef>,
    /// `_NewCraftRecipeIDHashes`: unlocked, not yet viewed.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub craft_recipes_new: Vec<IdRef>,
    /// `_OpenedCraftRecipeSectionIDHashes`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub craft_sections_opened: Vec<IdRef>,
    /// World items the save tracks (`_ItemBackups`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub world_items: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ShopTotals {
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub shops: u32,
    /// Shop entries bought at least once.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub entries_bought: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub purchases: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Objective {
    pub id: IdRef,
    pub achieved: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub count: i32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quest {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub id: String,
    pub is_new: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapState {
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub areas_unlocked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub floors_unlocked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub sections_known: u32,
    /// Sections by the game's status value (raw), sorted by status.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub sections_by_status: Vec<StatusCount>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub areas_entered: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub floors_entered: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub sections_entered: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StatusCount {
    pub status: i64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub count: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Conversations {
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub known: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub started: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub finished: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RankPoints {
    /// `RankManager.RankType`: 0 = cp_A000, 1 = cp_A100, 2 = cp_A200.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub rank_type: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<IdRef>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub points: i32,
}

// ------------------------------------------------------- emulator records --

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorAchievements {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 260)))]
    pub file: String,
    /// Steam lists 49 achievements.
    #[cfg_attr(feature = "schemas", schemars(range(max = 49)))]
    pub earned: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 49)))]
    pub entries: Vec<AchievementEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AchievementEntry {
    /// The achievement's API name as the file keys it.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub id: String,
    pub earned: bool,
    /// Unix seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 946_684_800_i64, max = 4_102_444_800_i64))
    )]
    pub earned_at: Option<i64>,
}
