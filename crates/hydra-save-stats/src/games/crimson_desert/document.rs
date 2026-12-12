//! The Crimson Desert document. Bounds come from the corpus (40 real
//! snapshots) with headroom; see the module comment in `mod.rs`.

#[cfg(feature = "schemas")]
use schemars::JsonSchema;
use serde::Serialize;

#[cfg(feature = "schemas")]
use super::container::{VERSION_1, VERSION_2};
#[cfg(feature = "schemas")]
use super::reflect::MAX_BLOCKS;
#[cfg(feature = "schemas")]
use super::tables::{LAST_CHAPTER, MAIN_QUEST_COUNT};

/// Save folders (Steam accounts) read per snapshot.
pub const MAX_ACCOUNTS: usize = 16;
/// Slot folders listed per snapshot.
pub const MAX_SLOTS: usize = 256;
/// The highest slot number a folder name holds (four digits).
#[cfg(feature = "schemas")]
pub const MAX_SLOT: u32 = 9999;
/// Lobby save times kept, Unix-style seconds: 2025-01-01 up to 2100-01-01.
pub const MIN_SAVED_AT: i64 = 1_735_689_600;
pub const MAX_SAVED_AT: i64 = 4_102_444_800;
/// Knowledge entries; more is a broken list.
pub const MAX_KNOWLEDGE: u32 = 100_000;
/// In-game days on the world clock; more is a broken clock.
pub const MAX_WORLD_DAYS: u32 = 1_000_000;
/// Coins per place, in copper: far past anything the game can hold, so more
/// is a broken count.
pub const MAX_COPPER: u64 = 1_000_000_000_000;
/// Gold bars, the same way.
pub const MAX_GOLD_BARS: u64 = 1_000_000_000;
/// Skill points earned or unspent.
#[cfg(feature = "schemas")]
pub const MAX_SKILL_POINTS: u32 = 100_000;
/// The highest skill-point owner type kept, and so the most characters.
pub const MAX_OWNER: u8 = 7;
#[cfg(feature = "schemas")]
pub const MAX_CHARACTERS: usize = MAX_OWNER as usize + 1;
/// Skill nodes learned per character.
pub const MAX_SKILL_NODES: u32 = 10_000;
/// Skill points spent per character.
pub const MAX_POINTS_SPENT: u64 = 1_000_000;
/// Blocks the document decodes field by field (`BLOCKS` in `mod.rs`).
pub const MAX_BLOCKS_READ: usize = 5;
/// Mission rows without their array markers accepted per file (none on real
/// saves so far).
pub const MAX_DAMAGED_ROWS: u32 = 10_000;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Every save slot of the snapshot, newest first.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_SLOTS)))]
    pub slots: Vec<SlotInfo>,
    /// The newest slot's `save.save` that passed every check. Absent when no
    /// save of the snapshot did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<Save>,
    /// The game's difficulty setting (Settings > Play, game 1.04.00 up):
    /// `_gameDifficultyOption` in `user_engine_option_save.xml`, the options
    /// file every account on the PC shares. A setting, not part of any save:
    /// the player can change it at any time. The file keeps only the options
    /// changed from their defaults, so a valid file without it means Normal,
    /// the default and the only difficulty before 1.04.00. Absent without a
    /// valid options file, or when it holds a value not known here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
}

/// `EnumSelectGameDifficultyOption` `_select`: `Easy`, `Normal` or `Hard`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    /// `slot0` to `slot99`: the game's autosaves.
    Auto,
    /// `slot100` up: the player's own saves.
    Manual,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SlotInfo {
    /// Which save folder (one per Steam account) of the snapshot the slot is
    /// in, counted from 0 in snapshot order. The account id is never output.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ACCOUNTS)))]
    pub account: u32,
    /// The number in the slot folder's name (`slot<n>`).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT)))]
    pub slot: u32,
    pub kind: SlotKind,
    /// `lobby.save` `_generatedTime`: when the game wrote the slot, as the
    /// player's local clock read, in Unix-style seconds with no time zone.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = MIN_SAVED_AT, max = MAX_SAVED_AT)))]
    pub saved_at_local: Option<i64>,
    /// The slot has a `save.save`.
    pub has_save: bool,
    /// Why `save.save` gave nothing, when it was read and did not. Only the
    /// newest saves are read, until one passes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
    /// Why `lobby.save` gave nothing; the slot then has no `savedAtLocal`
    /// and sorts after the slots that do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lobby_failure: Option<Failure>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    /// No `SAVE` header, a header field out of range, or bytes past the
    /// payload.
    NotSave,
    /// Shorter than its header says.
    Truncated,
    /// The HMAC-SHA256 of the payload does not match: damaged, or edited
    /// without re-signing.
    Signature,
    /// The LZ4 block does not decode to the declared size.
    Decompress,
    /// The body's type table, block table or a block's fields break the
    /// layout.
    Body,
    Unreadable,
    /// Not read: larger than any real save, or past the snapshot's budget.
    Skipped,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Save {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ACCOUNTS)))]
    pub account: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT)))]
    pub slot: u32,
    pub kind: SlotKind,
    /// `InventoryItemContentsSaveData._savedGameVersion` as
    /// `major.minor.patch` (`2.06.01`). Saves from game versions before 1.08
    /// do not carry it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[0-9]{1,3}\.[0-9]{2}\.[0-9]{2}$"))
    )]
    pub game_version: Option<String>,
    pub story: Story,
    pub money: Money,
    pub skills: Skills,
    /// `KnowledgeSaveData._list`: knowledge entries learned.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_KNOWLEDGE)))]
    pub knowledge: u32,
    /// Whole in-game days since the world clock started:
    /// `TransformSaveData` `_fieldTimeRaw` of the field the player is in,
    /// over 75,600,000 units a day. Equals the game's own farm-day counter
    /// (`MercenaryClanSaveData._currentFarmUpdateDay`) on every real save.
    /// The world clock, not play time.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_WORLD_DAYS)))]
    pub world_days: Option<u32>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Story {
    /// The furthest chapter the story has opened: the highest chapter with
    /// a main quest available, under way or completed (states 2 to 6 in
    /// `QuestSaveData._questStateList`); the prologue before any is. Main
    /// quests open chapter by chapter, and a player is at most one chapter
    /// past their first one with a quest still to complete.
    pub chapter: Chapter,
    /// Main story quests completed (state 5, or 6), out of `questsTotal`. Each
    /// holds several of the game's on-screen story missions (168 in all).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAIN_QUEST_COUNT)))]
    pub quests_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = MAIN_QUEST_COUNT, max = MAIN_QUEST_COUNT)))]
    pub quests_total: u32,
    /// The epilogue's quest ("Journey's End") is completed.
    pub finished: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    /// 0 is the prologue, 1 to 12 the chapters, 13 the epilogue.
    #[cfg_attr(feature = "schemas", schemars(range(max = LAST_CHAPTER)))]
    pub number: u8,
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[A-Za-z' ]{1,32}$")))]
    pub title: &'static str,
}

/// Coins by where they are, in copper (100 copper = 1 silver): stacks of
/// item 1 (`Money_Copper`). The unit comes from the bank's own ledger
/// (`_currentDefaultMoneyCount`), which counts the banked coins plus
/// 50,000 per gold bar, and a gold bar is worth 500 silver.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Money {
    /// In the inventory (bag 2).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COPPER)))]
    pub carried_copper: u64,
    /// In the bank (bag 10).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COPPER)))]
    pub banked_copper: u64,
    /// In personal storage (bag 8).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COPPER)))]
    pub stored_copper: u64,
    /// Gold bars (item 53) in any bag; real saves keep them in the bank.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_GOLD_BARS)))]
    pub gold_bars: u64,
}

/// Abyss Artifacts spent on skills, from `KnowledgeSaveData`.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Skills {
    /// `_skillPointSaveDataList[]._elapsedSkillPoint` (game 2.00 up): skill
    /// points earned, the same for every character. Each character's spent
    /// plus unspent points add up to it on every real save.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SKILL_POINTS)))]
    pub points_earned: Option<u32>,
    /// One entry per character with skills or points.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_CHARACTERS)))]
    pub characters: Vec<CharacterSkills>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CharacterSkills {
    /// `_skillPointOwnerType`: 0 is Kliff (saves before 2.00 have only his
    /// skills, and 2.00 files them under 0); 1 and 2 are the other two
    /// playable characters, which one is which not known.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_OWNER)))]
    pub owner: u8,
    /// Skill nodes learned (`_skillLearnSaveDataList` rows).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SKILL_NODES)))]
    pub nodes: u32,
    /// Points spent on them (sum of `_usedArtifactCount`).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_POINTS_SPENT)))]
    pub points_spent: u64,
    /// `_currentSkillPoint` (game 2.00 up): points not spent yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SKILL_POINTS)))]
    pub points_unspent: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// Container version (2 on every real save).
    #[cfg_attr(feature = "schemas", schemars(range(min = VERSION_1, max = VERSION_2)))]
    pub container_version: u16,
    /// Blocks in the body's block table.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_BLOCKS)))]
    pub blocks: u32,
    /// Blocks decoded field by field: the five the document reads, when the
    /// save has them (early saves lack some).
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_BLOCKS_READ)))]
    pub blocks_read: u32,
    /// Mission rows the game wrote without their array markers, read up to
    /// their first variable-size field (see `reflect.rs`). None on real
    /// saves so far.
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_DAMAGED_ROWS)))]
    pub damaged_rows: u32,
}
