//! The PRAGMATA document. Bounds come from the game's own tables (the id
//! lists in `names.rs`, the counts on the public sample) with headroom for
//! updates and DLC; see the module comment in `mod.rs`.

#[cfg(feature = "schemas")]
use schemars::JsonSchema;
use serde::Serialize;

/// Internal id names (`It00025`, `chp_m020`, `ST1Cleared`).
#[cfg(feature = "schemas")]
const NAME: &str = r"^[A-Za-z0-9_]{1,64}$";
/// English names (`Upgrade Components`).
#[cfg(feature = "schemas")]
const LABEL: &str = r"^[A-Za-z0-9 &.,:'()+\-/!?]{1,64}$";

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
    /// Files that passed every slice check (their tree may still be bad).
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub decrypted_files: u32,
    /// Every save file of the set with its container checks.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub files: Vec<FileInfo>,
    /// `data00-1.bin`: account-wide records.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemSave>,
    /// `data000.bin`, `data001Slot.bin`, ..., by slot number.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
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
    /// `data000.bin` and `data001Slot.bin` up. Which slots the game fills
    /// on its own is not known, so slots are not split into auto and manual.
    Slot,
    /// Any other `.bin`.
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 260)))]
    pub file: String,
    pub kind: FileKind,
    /// The slot number in the file name (`-1` for the system save).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 999)))]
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
    /// 0x10 on every PRAGMATA save seen.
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
    /// Not read: far larger than any real save, or past the snapshot's read
    /// budget.
    Skipped,
}

/// A hashed id: `id` is the hash the game stores, `name` the internal name
/// when known, `label` its English name when a public table has it (only the
/// three currencies, see `labels.rs`).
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

// ----------------------------------------------------------------- system --

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SystemSave {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 260)))]
    pub file: String,
    /// `RegionSaveData._RegionHash` (`WW` on PC).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<IdRef>,
    /// `SaveApplicationVersionSaveData._ApplicationVersion`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub application_version: Option<u32>,
    /// `GameClock.SystemSaveData._SystemElapsedTime`: time the game has run
    /// on this account, all saves together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_elapsed_seconds: Option<u64>,
    /// `CampaignManager.SystemSaveData.IsNewGamePlusCleared`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_game_plus_cleared: Option<bool>,
    /// `CampaignManager.SystemSaveData.IsContinuePlusCleared`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub continue_plus_cleared: Option<bool>,
    /// `CampaignManager.SystemSaveData.TotalCampaignPlaythroughCount`: main
    /// campaign clears on this account. On real saves it is 0 without the
    /// `StoryCleared` achievement, at least 1 with it and 2 once Continue+ is
    /// cleared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub campaign_clears: Option<u32>,
    /// `AchievementManager._UnlockedAchievementTypeHashes`, in save order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub achievements: Vec<IdRef>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub achievements_unlocked: u32,
    /// Achievements the game has on Steam: 35 (Steam's own achievement page,
    /// and every emulator achievement file lists the same 35). Real saves
    /// hold 33 distinct ids between them, and at most 32 each.
    #[cfg_attr(feature = "schemas", schemars(range(min = 35, max = 35)))]
    pub achievements_total: u32,
    /// `ContentsManager._AcquireContentsHashes`: DLC the game has taken in
    /// (`DLC_0001`...).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub acquired_contents: Vec<IdRef>,
    /// `CampaignManager._PermanentAcquireContentsHashes`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub permanent_contents: Vec<IdRef>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<IdRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub application_version: Option<u32>,
    /// Unix seconds, from `SaveSlotHeaderData._SaveDate` (.NET ticks). The
    /// save stores no time zone; on the public sample it equals the file's
    /// local modification time, so it may be the player's local clock.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 946_684_800_i64, max = 4_102_444_800_i64))
    )]
    pub saved_at: Option<i64>,
    /// The play time the load screen shows (`_SavePlayActualTime`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub play_time_seconds: Option<u32>,
    /// `GameClock.GameSaveData`: the clocks play time comes from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock: Option<Clock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<IdRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty_level: Option<Difficulty>,
    /// `_InheritModeHash`: `NewGamePlus` or `ContinuePlus`; absent on a
    /// plain new game (`Invalid`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inherit_mode: Option<IdRef>,
    /// `_ClearedSave`: the game marks this save as made after a clear.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cleared_save: Option<bool>,
    /// The chapter caption on the load screen (`Chapter2_000`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_caption: Option<IdRef>,
    /// `CampaignManager._CurrentCampaignHash` (`Main`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub campaign: Option<IdRef>,
    pub progress: Progress,
    pub combat: Combat,
    pub currencies: Currencies,
    /// `_InventoryItems` the player holds at least one of.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub inventory: Vec<ItemStack>,
    /// `DatabaseManager` item counters, for every item with one above 0.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub items: Vec<ItemRecord>,
    /// The collectible kinds whose items are known, from the same counters.
    /// Absent when the save has no `DatabaseManager` section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collectibles: Option<Collectibles>,
    pub loadout: Loadout,
    /// `DatabaseManager` mission units: the training sims and the extra
    /// missions.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub missions: Vec<MissionRecord>,
    /// Missions cleared at least once.
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub missions_cleared: u32,
}

/// `GameClock.GameSaveData`, whole seconds.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Clock {
    /// `_GameElapsedTime`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_elapsed: Option<u32>,
    /// `_DemoSpendingTime` (time in demos, Capcom's word for cutscenes).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub demo: Option<u32>,
    /// `_PauseSpendingTime`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pause: Option<u32>,
    /// The header's play time equals game elapsed minus demo minus pause,
    /// to the microsecond, as the game computes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matches_header: Option<bool>,
}

/// The four campaign difficulties by internal name. The menu's names
/// (Easiest, Standard, Lunatic in guides) are not mapped: which internal
/// name each one is has not been confirmed (real saves show only `Easy` and
/// `Normal`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
    VeryHard,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// `ChapterManager.CurrentChapters`: the chapters running at the save.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub current_chapters: Vec<IdRef>,
    /// `ChapterManager.Datas`: every chapter and stage the save tracks
    /// (72 on the sample: `chp_m*` main chapters, `chp_s*` stages).
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub chapters: Vec<ChapterState>,
    /// `GuiManager.ReleasedAreaId`: map areas opened (`st1area00`...).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub areas_released: Vec<IdRef>,
    /// `CheckPointManager.ReleasedCheckPointHashs`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub checkpoints_released: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objectives: Option<ObjectiveCounts>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChapterState {
    pub chapter: IdRef,
    pub status: ChapterStatus,
    /// `StartedCount`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub started: i32,
    /// `ClearedCount`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub cleared: i32,
    /// Progress flags set, of `progress_flags` (`ProgressFlagDatas`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub progress_flags_set: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub progress_flags: u32,
}

/// `CurrentStatusHash`, by the game's name. On the sample `Start` marks the
/// chapters in progress, `Cleared` the finished ones, and `End` every
/// chapter not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChapterStatus {
    Start,
    Cleared,
    End,
    /// A value outside those three.
    Other,
}

/// `ObjectiveManager._Statuses` by `app.ObjectiveState`.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ObjectiveCounts {
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub total: u32,
    /// `Wait`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub waiting: u32,
    /// `Process`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub in_progress: u32,
    /// `End`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub ended: u32,
    /// `Stayback`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub stayback: u32,
    /// `Suspend`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub suspended: u32,
}

/// `DatabaseManager` character units.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Combat {
    /// Sum of `TotalKill` over every character but the player (`Ch01000`),
    /// whose own count is its deaths to enemies.
    pub kills: u32,
    /// `GameOccurrenceRecordManager` `DeadPlayer` count: the player's deaths
    /// of any cause. On real saves it never drops from one save of a player
    /// to a later one and is at least the player unit's `TotalKill`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deaths: Option<u32>,
    /// Characters with a kill or damage count above 0.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub characters: Vec<CharacterRecord>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CharacterRecord {
    pub character: IdRef,
    /// `TotalKill`: how many of this kind died. Each unit's kills split by
    /// weapon add up to it, and the weapons' own kill counters match. For the
    /// player (`Ch01000`) this is its deaths to enemies.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub kills: i32,
    /// `TotalDamage`: damage this kind took. Its split by weapon shows it on
    /// the sample: the player (`Ch01000`) took all of it from weapon id 0
    /// (enemy attacks), enemies from the player's weapons.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub damage_taken: i32,
}

/// The three currencies (inventory items). Absent when the item is not in
/// the inventory list.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Currencies {
    /// `It00025`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lunafilament: Option<Currency>,
    /// `It00034`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrade_components: Option<Currency>,
    /// `It00036`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pure_lunum: Option<Currency>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Currency {
    /// `_Quantity` in the inventory.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub balance: i32,
    /// `DatabaseManager` `TotalGet`. On almost every real save obtained minus
    /// spent is the balance; edited saves hold balances above it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub obtained: Option<i32>,
    /// `DatabaseManager` `TotalUse`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub spent: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemStack {
    pub item: IdRef,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub quantity: i32,
}

/// One `DatabaseManager` item unit. Weapons and gadgets are items, so their
/// kills and damage are here.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemRecord {
    pub item: IdRef,
    /// `TotalGet`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub obtained: i32,
    /// `TotalUse`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub used: i32,
    /// `TotalKill`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub kills: i32,
    /// `TotalDamage`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub damage_dealt: i32,
}

/// Collectibles by kind. An item counts as found once its `DatabaseManager`
/// `TotalGet` is above 0; each of these items is obtained at most once on
/// real saves. Only two of the guides' seven 100% kinds are here: the save
/// does not tell which items or props the others (Safe Boxes, Pure Lunum
/// pickups, Mods, Storage Expanders, Cartridge Holders) are.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    /// REMs (Read Earth Memories), the gifts for Diana found in the five
    /// sectors: the Earth items `It10010` to `It10025` (16; guides count 16
    /// in the sectors, the ones 100% sector progress needs). The item
    /// `It10000` is not one. No total: guides also count 7 more from
    /// Shelter upgrades (23), which are not these items, so "16 of 16"
    /// could read as all REMs to a player the game shows 16 of 23.
    pub rems: CollectibleCount,
    /// Training Data: `It30000` to `It30005`, the items the game's mission
    /// data opens the training sims with (three sims each).
    pub training_data: CollectibleCount,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CollectibleCount {
    /// Never above `total`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub found: u32,
    /// Absent when the kind's total is not settled.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 64)))]
    pub total: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Loadout {
    /// `WeaponManager._PurchaseWeapons`: every weapon and its `_Level`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub weapons: Vec<WeaponLevel>,
    /// `InventoryManager._Gadgets`: the filled gadget slots.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub gadgets: Vec<Gadget>,
    /// `InventoryManager._EquippedItem`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipped_item: Option<IdRef>,
    /// `EnhanceManager` `PossessionPerkUnits`: every perk and its `_Level`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub perks: Vec<PerkLevel>,
    /// `EquippedPassivePerkIDs`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub passive_perks: Vec<IdRef>,
    /// `EquippedActiveSkills`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub active_skills: Vec<ActiveSkill>,
    /// `EquippedHackingStyle`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hacking_style: Option<IdRef>,
    /// `CampaignManager._CurrentCostumeList`: what each character wears.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub costumes: Vec<CostumeWorn>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponLevel {
    pub weapon: IdRef,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub level: i32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Gadget {
    /// `_GadgetSlotType`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub slot: i32,
    pub item: IdRef,
    /// `_RemainingBulletNum`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub rounds: i32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PerkLevel {
    pub perk: IdRef,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub level: i32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ActiveSkill {
    pub perk: IdRef,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub quantity: i32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CostumeWorn {
    pub character: IdRef,
    pub costume: IdRef,
}

/// One `DatabaseManager` mission unit.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MissionRecord {
    pub mission: IdRef,
    /// Place in the game's mission menu (`MissionDisplayOrderArray`, the 30
    /// training sims).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 30)))]
    pub menu_position: Option<u32>,
    /// `IsExtraMission` in the game's mission data (10 missions).
    pub extra: bool,
    /// `TotalClear`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub clears: i32,
    /// `TotalFail`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub failures: i32,
}

// ------------------------------------------------------- emulator records --

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorAchievements {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 260)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub earned: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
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
