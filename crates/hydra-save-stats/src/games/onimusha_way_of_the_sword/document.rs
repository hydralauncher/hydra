//! The Onimusha: Way of the Sword document. Bounds come from the game's own
//! tables (the enums in `names.rs`) and the save's list sizes (500 item
//! entries per slot) with headroom for updates and DLC; see the module comment
//! in `mod.rs` for what is left out and why.

#[cfg(feature = "schemas")]
use schemars::JsonSchema;
use serde::Serialize;

#[cfg(feature = "schemas")]
use super::names;

/// Internal enum names (`PLSKILL_00`, `ACHIEVEMENT_015`, `STAGE100_03`).
#[cfg(feature = "schemas")]
const NAME: &str = r"^[A-Za-z0-9_]{1,64}$";
/// English names (`Get Stuffed`).
#[cfg(feature = "schemas")]
const LABEL: &str = r"^[A-Za-z0-9 &.,:'()+\-/!?]{1,64}$";

// ----------------------------------------------------------------- bounds --
// The schema and the parser use the same constants, so the two stay in step;
// game totals are in `names.rs`.

/// Save sets in one document: one per save location and account.
pub const MAX_SETS: usize = 16;
/// Files kept in one save set, and so its decrypted files and saves.
pub const MAX_FILES_PER_SET: usize = 64;
/// Characters of a file's relative path (Windows `MAX_PATH`).
pub const MAX_PATH_CHARS: usize = 260;
/// Highest number in a save file name: `data###Slot.bin` has three digits.
#[cfg(feature = "schemas")]
pub const MAX_FILE_NUMBER: i32 = 999;
/// Sanity bound of a file's slice counts; a real save has 45.
#[cfg(feature = "schemas")]
pub const MAX_SLICES: u32 = 4096;
/// `_UserSaveData` entries counted.
pub const MAX_SLOT_ENTRIES: usize = 256;
/// `_UserSaveData` entries in use read (real saves have 21 entries).
pub const MAX_SLOTS: usize = 64;
/// `_Achievement` entries read (the game has 52).
pub const MAX_ACHIEVEMENTS: usize = 64;
/// `Cosmetics` entries kept.
pub const MAX_COSMETICS: usize = 256;
/// The difficulties: Story, Action and Carnage.
pub const DIFFICULTY_COUNT: usize = 3;
/// Sanity bound of a slot's play time, in seconds: 100,000 hours.
pub const MAX_PLAY_SECONDS: u64 = 360_000_000;
/// Most red souls believed (a hidden number; a larger value is left out).
pub const MAX_SOULS: i64 = 1_000_000_000;
/// Most clears believed (a hidden number; a larger value is left out).
pub const MAX_CLEARS: i64 = 999;
/// Bits a bitset may declare (`_StoryFlag`, the largest, has 628), so the
/// most flags one can have set.
pub const MAX_BITS: usize = 4096;
/// Array lengths counted (not copied) are capped here.
pub const MAX_COUNTED: usize = 4096;
/// `_Items` entries kept (`_Items` holds 500 entries per slot).
pub const MAX_ITEMS: usize = 512;
/// `_Amulets` entries kept.
pub const MAX_CHARMS: usize = 256;
/// Lion Dog names kept (the game has `names::LION_DOGS_TOTAL`).
#[cfg(feature = "schemas")]
pub const MAX_LION_DOGS: usize = 64;
/// Load-screen text parts longer than this are dropped.
pub const MAX_TEXT_CHARS: usize = 128;

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One per save location in the snapshot (Steam Cloud folder per account,
    /// emulator folder), in snapshot order.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_SETS)))]
    pub save_sets: Vec<SaveSet>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveSet {
    pub location: Location,
    /// Which candidate id opened the files. The id itself is never output.
    pub key_source: KeySource,
    /// Files whose every slice passed its CityHash64 (their tree may still
    /// be bad).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_FILES_PER_SET)))]
    pub decrypted_files: u32,
    /// Every `data###Slot.bin` of the set with its container checks.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_FILES_PER_SET)))]
    pub files: Vec<FileInfo>,
    /// The files that passed every check, by file number.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_FILES_PER_SET)))]
    pub saves: Vec<SaveData>,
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
    /// Found by searching the 32-bit account space (the save carries no id).
    Recovered,
    /// No candidate opened any file.
    None,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_PATH_CHARS)))]
    pub file: String,
    /// The number in the file name (`data000Slot.bin` is 0).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_FILE_NUMBER)))]
    pub number: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = crate::source::MAX_READ_BYTES)))]
    pub size: u64,
    pub integrity: Integrity,
}

/// The checks a file must pass, in order; the first one that fails is the
/// `failure`, and a file with a failure gives no save.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// `DSSS` magic, version 2, flavor 0x10, a footer.
    pub container_valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flavor: Option<u32>,
    /// Plain length the footer declares.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = crate::source::MAX_READ_BYTES)))]
    pub declared_length: Option<u64>,
    /// The file is exactly as long as Onimusha's seed lays out the declared
    /// length (slice sizes come from the seed, not the key).
    pub layout_valid: bool,
    /// murmur3_32 of the file against its last 4 bytes. Needs no key.
    pub signature_valid: bool,
    /// Every slice's CityHash64 matched with one candidate's key.
    pub decrypted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLICES)))]
    pub slices_verified: Option<u32>,
    /// Slices whose header ElGamal `c1` values are the game encoder's
    /// constant (g^20 mod p).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLICES)))]
    pub slices_elgamal_valid: Option<u32>,
    /// The object tree parsed and ended exactly at the end of the body.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree_valid: Option<bool>,
    /// The tree holds an `app.savedata.cSaveDataRoot` with its system data
    /// and a slot list of `cUserSaveData`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_valid: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    /// Not a DSSS file of flavor 0x10.
    NotMandarin,
    /// The file length does not match Onimusha's slice layout.
    Layout,
    /// The trailing murmur3 does not match: changed after the game wrote it.
    Signature,
    /// No candidate id passed the first slice's CityHash64.
    NoMatchingKey,
    /// The key matched but a later slice's CityHash64 failed.
    SliceChecksum,
    /// A slice header's ElGamal `c1` is not the encoder's constant.
    ElGamal,
    Truncated,
    /// Decrypted, but the object tree did not parse to the end of the body.
    Tree,
    /// The tree is not an Onimusha save root.
    Root,
    Unreadable,
    /// Not read: far larger than any real save, or past the snapshot's read
    /// budget.
    Skipped,
}

/// An enum value as the save stores it: `id` is the stored value, `name` the
/// internal name when known, `label` its English name when a source has it
/// (achievements, and the six Lion Dog sword skins in `cosmetics`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IdRef {
    pub id: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = LABEL)))]
    pub label: Option<&'static str>,
}

/// One decrypted `data###Slot.bin`: account-wide data and the slots.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveData {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_PATH_CHARS)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_FILE_NUMBER)))]
    pub number: i32,
    pub profile: Profile,
    /// Entries in `_UserSaveData`, used or not.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT_ENTRIES)))]
    pub slot_entries: u32,
    /// The entries in use (`_ResourceData.PlayTime` above 0), in save order.
    /// Real saves have 21 entries: 20 manual slots, then the autosave.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SLOTS)))]
    pub slots: Vec<Slot>,
}

// ---------------------------------------------------------------- profile --

/// `_SystemSaveData._Data`: what the account keeps across slots.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// The achievements the account has earned. Absent when no
    /// `_Achievement` entry has an `EnumId` from 1 to 52.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub achievements: Option<Achievements>,
    /// `_Achievement`: the account's progress on the counting achievements,
    /// in save order: the entries with a `FixedId`, which real saves give
    /// only to the same 17 (`ACHIEVEMENT_020` and `037` to `052`).
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ACHIEVEMENTS)))]
    pub counting_achievements: Vec<CountingAchievement>,
    /// `_System.ClearedDifficulties` (a hidden number): the difficulties the
    /// account has finished the game on, as a mask with bit 0 Story, bit 1
    /// Action and bit 2 Carnage. Absent when another bit is set.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = DIFFICULTY_COUNT)))]
    pub cleared_difficulties: Option<Vec<Difficulty>>,
    /// `_System.Cosmetics`: the looks Change Appearance offers (sword, outfit
    /// and cloak skins, DLC skins included), shared by every slot. Item ids;
    /// empty entries left out. Grows with progress on real saves. The six
    /// sword skins the Lion Dog reports give (`SWORDSKIN_00` to `_05`, one
    /// per six reported) have their English `label`.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_COSMETICS)))]
    pub cosmetics: Vec<IdRef>,
}

/// `_Achievement` holds one entry per achievement, `EnumId` 1 to 52
/// (`app.AchievementEnum.ID`: `ACHIEVEMENT_001` to `052`), whose `IsUnlocked`
/// is set once the account earns it. On the 35 real accounts that also have
/// a Steam emulator's achievement file, the two earned sets are equal on 30;
/// on the other 5, one set holds the other (one file was started over or
/// written later). "Peerless" (all the others) is set only on the account
/// that has the other 51.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievements {
    /// Earned, by `EnumId`, in game order. Here `id` is the `EnumId` (in
    /// `countingAchievements` it is the `FixedId`).
    #[cfg_attr(feature = "schemas", schemars(length(max = names::ACHIEVEMENTS_TOTAL)))]
    pub earned: Vec<IdRef>,
    #[cfg_attr(feature = "schemas", schemars(range(max = names::ACHIEVEMENTS_TOTAL)))]
    pub count: u32,
    /// 52, the game's achievements (Steam's list has the same 52 names).
    #[cfg_attr(feature = "schemas", schemars(range(min = names::ACHIEVEMENTS_TOTAL, max = names::ACHIEVEMENTS_TOTAL)))]
    pub total: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CountingAchievement {
    /// `FixedId`.
    pub achievement: IdRef,
    /// `IsUnlocked`. On real saves it is set exactly when `count` reaches the
    /// achievement's target.
    pub unlocked: bool,
    /// `Count`: the running total (30 townspeople, 50 Issen...). Absent for
    /// the three "at once" achievements (`ACHIEVEMENT_050` to `052`), whose
    /// count is not a running total: it is 0 on almost every unlocked entry
    /// of real saves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
}

/// A difficulty, from its GUID in `_System.Difficulties` or its bit in
/// `ClearedDifficulties`. Each GUID matched the difficulty the slot's load
/// screen names on every real slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Story,
    Action,
    Carnage,
}

// ------------------------------------------------------------------- slot --

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// Position in `_UserSaveData`: 0 to 19 are the manual slots 1 to 20,
    /// 20 the autosave.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT_ENTRIES - 1)))]
    pub index: u32,
    /// The autosave: the `Subtitle` number is 101 (manual slots show their
    /// slot number, 1 to 20). On real saves that is always the last entry (20
    /// of the 21); for a `Subtitle` without a number, the last entry is taken.
    pub autosave: bool,
    /// `_System.Difficulties[index]`. Absent for a GUID that is not one of
    /// the three.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    pub load_screen: LoadScreen,
    /// `_ResourceData.PlayTime` in seconds: the stored value is seconds
    /// times 2^24, and equals the load screen's play time on every real
    /// slot. Absent when the low 24 bits are not 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_SECONDS)))]
    pub play_time_seconds: Option<u64>,
    /// `_ResourceData.SoulAmount` (a hidden number): red souls, the currency.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SOULS)))]
    pub red_souls: Option<u64>,
    /// `_UserSystemParam.ClearCount` (a hidden number): times this slot has
    /// finished the game. On real saves never above the number of
    /// `clearedDifficulties`, and above 0 on some slot exactly when the
    /// account has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CLEARS)))]
    pub clear_count: Option<u64>,
    /// Flags set in `_StoryParam._MissionClearFlag`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_BITS)))]
    pub missions_cleared: Option<u32>,
    /// The Mysteries of Kyoto among those flags (the eight `MS_1#####`
    /// missions). Absent like `missionsCleared`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mysteries_of_kyoto: Option<Missions>,
    /// The Chance Encounters among those flags (the eighteen `MS_2#####`
    /// missions). Absent like `missionsCleared`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chance_encounters: Option<Missions>,
    /// `_PlayerStatus.ActivatedNodes`: skill tree nodes learned.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNTED)))]
    pub skill_nodes_activated: u32,
    /// `_PlayerStatus.ActivatedEnhancementStage`: equipment enhancement
    /// stages reached.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNTED)))]
    pub enhancement_stages_activated: u32,
    /// `_Items`: every used entry (on hand, in storage, or a key item with no
    /// count).
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ITEMS)))]
    pub items: Vec<ItemStack>,
    /// The Oni Armaments among `items` (six armaments and the Oni bow).
    pub oni_armaments: Collection,
    /// The Genma notes among `items`.
    pub genma_notes: Collection,
    /// `_Amulets`: every charm held.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_CHARMS)))]
    pub charms: Vec<Charm>,
    /// The 15 charms the game hands out in play (not the five bonus-content
    /// ones), from `charms`.
    pub standard_charms: StandardCharms,
    /// `_MysteryParam.ReleasedSubMysteryFlags` (`SUB_IDBit`): the Lion Dogs
    /// released, by `app.MysteryDef` name. The game has 36.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_LION_DOGS), inner(regex(pattern = NAME))))]
    pub lion_dogs_released: Option<Vec<&'static str>>,
    /// The Lion Dogs as counts. Absent when `ReleasedSubMysteryFlags` or
    /// `ReportSubMysteryFlags` is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lion_dogs: Option<LionDogs>,
    /// Flags set in `_ReleasedWarpMirror._ReleasedIndex`: warp mirrors
    /// released.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_BITS)))]
    pub warp_mirrors_released: Option<u32>,
    /// Flags set in `_MapCache._VisitArea`: map areas visited.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_BITS)))]
    pub areas_visited: Option<u32>,
}

/// The slot's load-screen text as the game wrote it, in the player's game
/// language: `Subtitle` is "slot number, place" and `Detail` is "save date,
/// play time, difficulty, objective", tab-separated. The slot number, play
/// time and difficulty are in the fields above. A part is absent when the
/// text does not have exactly that many parts, or when the part is empty,
/// too long or holds control characters.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LoadScreen {
    /// Absent when the game wrote none, as on most autosaves.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_TEXT_CHARS)))]
    pub place: Option<String>,
    /// The save date, local time, as `YYYY-MM-DDTHH:MM:SS`. The game writes
    /// `MM/DD/YYYY HH:MM:SS` in every language; absent when the text has
    /// another shape.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}$"))
    )]
    pub saved_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_TEXT_CHARS)))]
    pub objective: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemStack {
    /// `ItemID` (`app.ItemEnum.ID_Fixed`).
    pub item: IdRef,
    /// `EquipNum`: the game's "On Hand".
    pub on_hand: u32,
    /// `BoxNum`: the game's "In Storage".
    pub in_storage: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Charm {
    /// `SeriesId` (`app.AmuletEnum.SERIES_Fixed`).
    pub series: IdRef,
    /// `Level`, as stored: 1 to 3 on real saves, 3 being the maximum ("A
    /// Real Charmer", a charm at the maximum level, is earned exactly when a
    /// slot has a level-3 charm on every real account).
    pub level: i32,
    /// `EquipSlot` is a slot (not -1).
    pub equipped: bool,
}

/// Missions of one kind cleared on the slot. Each kind's "all of them"
/// achievement is earned exactly when a slot has every flag of its kind, and
/// its "first one" achievement exactly when a slot has one, on every real
/// account.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Missions {
    /// `app.MissionDef.ID` names, in flag order.
    #[cfg_attr(feature = "schemas", schemars(length(max = names::CHANCE_ENCOUNTERS_TOTAL), inner(regex(pattern = NAME))))]
    pub cleared: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(max = names::CHANCE_ENCOUNTERS_TOTAL)))]
    pub count: u32,
    /// 8 Mysteries of Kyoto, or 18 Chance Encounters.
    #[cfg_attr(feature = "schemas", schemars(range(
        min = names::MYSTERIES_TOTAL,
        max = names::CHANCE_ENCOUNTERS_TOTAL
    )))]
    pub total: u32,
}

/// Items of one collection held (an `_Items` entry of the id, whatever its
/// count). The collection's achievement ("Oni Armory", "Genma-ologist") is
/// earned exactly when a slot holds all of them, on every real account.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    /// Internal item names (`PLSKILL_00`, `ENEMYBOOK_000`), in id order.
    #[cfg_attr(feature = "schemas", schemars(length(max = names::GENMA_NOTES_TOTAL), inner(regex(pattern = NAME))))]
    pub held: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(max = names::GENMA_NOTES_TOTAL)))]
    pub count: u32,
    /// 7 Oni Armaments, or 23 Genma notes.
    #[cfg_attr(feature = "schemas", schemars(range(min = names::ONI_ARMAMENTS_TOTAL, max = names::GENMA_NOTES_TOTAL)))]
    pub total: u32,
}

/// The standard charms: held, and at level 3 ("Charmed Life" is earned
/// exactly when a slot has all 15 at level 3, on every real account).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StandardCharms {
    #[cfg_attr(feature = "schemas", schemars(range(max = names::STANDARD_CHARMS_TOTAL)))]
    pub held: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = names::STANDARD_CHARMS_TOTAL)))]
    pub max_level: u32,
    /// 15.
    #[cfg_attr(feature = "schemas", schemars(range(
        min = names::STANDARD_CHARMS_TOTAL,
        max = names::STANDARD_CHARMS_TOTAL
    )))]
    pub total: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LionDogs {
    /// The names in `lionDogsReleased`. "No Dog Left Behind" (the first) is
    /// earned exactly when a slot has one, and "For the Love of Dog" (all)
    /// exactly when a slot has 36, on every real account.
    #[cfg_attr(feature = "schemas", schemars(range(max = names::LION_DOGS_TOTAL)))]
    pub released: u32,
    /// `ReportSubMysteryFlags`: the released Lion Dogs the player has reported
    /// (always among the released on real saves). Every six reported give a
    /// sword skin (see `cosmetics`).
    #[cfg_attr(feature = "schemas", schemars(range(max = names::LION_DOGS_TOTAL)))]
    pub reported: u32,
    /// 36.
    #[cfg_attr(feature = "schemas", schemars(range(min = names::LION_DOGS_TOTAL, max = names::LION_DOGS_TOTAL)))]
    pub total: u32,
}
