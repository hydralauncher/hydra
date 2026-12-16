use serde::Serialize;

pub const MAX_SAVE_SETS: usize = 16;
pub const MAX_SLOTS: usize = 128;
pub const MAX_SLOT_NUMBER: u32 = 9999;
#[cfg(feature = "schemas")]
pub const MAX_PATH_LEN: usize = 260;
pub const MAX_TEXT: usize = 64;
pub const MAX_PLAY_TIME_SECONDS: u64 = 36_000_000;
pub const MAX_DAY: u32 = 4096;
pub const MAX_LEVEL: u32 = 99;
pub const MAX_MONEY: u32 = 99_999_999;
pub const MAX_EXPERIENCE: u32 = 999_999_999;
pub const MAX_HP: u32 = 9_999;
#[cfg(feature = "schemas")]
pub const MAX_STAT: u32 = 255;
#[cfg(feature = "schemas")]
pub const MAX_VIRTUE_POINTS: u32 = 65_535;
#[cfg(feature = "schemas")]
pub const MAX_PARTY: usize = 7;
pub const MAX_ACTIVE_PARTY: usize = 4;
pub const MAX_ARCHETYPES: usize = 64;
pub const MAX_ARCHETYPE_RANK: u32 = 99;
#[cfg(feature = "schemas")]
pub const MAX_FOLLOWERS: usize = 14;
pub const MAX_FOLLOWER_RANK: u32 = 8;
pub const MAX_ITEMS: usize = 2048;
#[cfg(feature = "schemas")]
pub const MAX_ITEM_COUNT: u32 = 255;
pub const MAX_QUESTS: usize = 135;
pub const MAX_QUEST_STEP: u32 = 255;
pub const MAX_COUNT: u32 = 99_999_999;
pub const MAX_ELECTION_RANK: u32 = 99_998;
#[cfg(feature = "schemas")]
pub const MAX_MILESTONES: u32 = 64;

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_SAVE_SETS)))]
    pub save_sets: Vec<SaveSet>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveSet {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<Current>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SLOTS)))]
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Weekday {
    Flamesday,
    Watersday,
    Arboursday,
    Metalsday,
    Idlesday,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Date {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_DAY)))]
    pub day_index: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 12)))]
    pub month: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 31)))]
    pub day: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekday: Option<Weekday>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_PATH_LEN)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT_NUMBER)))]
    pub slot: u32,
    pub demo: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_at_ms: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: u64,
    pub date: Date,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_LEVEL)))]
    pub level: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Current {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT_NUMBER)))]
    pub slot: u32,
    pub demo: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_MONEY)))]
    pub money: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_MONEY)))]
    pub mag: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub virtues: Vec<Virtue>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_FOLLOWERS)))]
    pub followers: Vec<Follower>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PARTY)))]
    pub party: Vec<Member>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ACTIVE_PARTY)))]
    pub active_party: Vec<PartyMember>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 256)))]
    pub archetypes_unlocked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 256)))]
    pub archetypes_mastered: u32,
    pub inventory: Inventory,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub new_game_plus_cycle: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_QUESTS)))]
    pub quests: Vec<Quest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub records: Option<Records>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milestones: Option<Milestones>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Storyteller,
    Easy,
    Normal,
    Hard,
    Regicide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum QuestKind {
    Side,
    Bounty,
    Main,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum QuestStatus {
    InProgress,
    ReadyToReport,
    Completed,
    Skipped,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quest {
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub id: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: String,
    pub kind: QuestKind,
    pub status: QuestStatus,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_QUEST_STEP)))]
    pub step: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accepted: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub bounty_target: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Records {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub enemies_defeated: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub weaknesses_exploited: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub ailments_inflicted: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub one_turn_kills: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub pinches_overcome: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub knockouts_suffered: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub elementa_defeated: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub synthesis_skills_used: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub money_spent_on_skills: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub bounties_defeated: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub quests_accepted: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub quests_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub glossary_entries: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub items_obtained: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub gallica_consultations: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub solo_reading_sessions: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub activist_donations: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub mag_from_choices: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub mag_banked_in_face_stones: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub mag_spent_on_gauntlet_runner: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_ELECTION_RANK)))]
    pub election_rank: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_ELECTION_RANK)))]
    pub previous_election_rank: Option<u32>,
    pub growth_item_boosts: Stats,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_MILESTONES)))]
    pub done: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_MILESTONES)))]
    pub total: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Milestones {
    pub story: Progress,
    pub coliseum_ranks: Progress,
    pub coliseum_champion: bool,
    pub gauntlet_duels_won: Progress,
    pub debates_won: Progress,
    pub relics_found: Progress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum VirtueKind {
    Courage,
    Wisdom,
    Tolerance,
    Eloquence,
    Imagination,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Virtue {
    pub virtue: VirtueKind,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_VIRTUE_POINTS)))]
    pub points: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 5)))]
    pub rank: u8,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_VIRTUE_POINTS)))]
    pub next_rank_at: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Follower {
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_FOLLOWER_RANK)))]
    pub rank: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub archetype: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PartyMember {
    Protagonist,
    Strohl,
    Hulkenberg,
    Heismay,
    Junah,
    Eupha,
    Basilio,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_STAT)))]
    pub strength: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_STAT)))]
    pub magic: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_STAT)))]
    pub endurance: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_STAT)))]
    pub agility: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_STAT)))]
    pub luck: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Archetype {
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ARCHETYPE_RANK)))]
    pub rank: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Named {
    #[cfg_attr(feature = "schemas", schemars(range(max = 65535)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armor: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub_armor: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accessory: Option<Named>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub member: PartyMember,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_LEVEL)))]
    pub level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_EXPERIENCE)))]
    pub experience: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_HP)))]
    pub hp: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_HP)))]
    pub max_hp: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_HP)))]
    pub mp: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_HP)))]
    pub max_mp: u32,
    pub stats: Stats,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon_archetype: Option<Archetype>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ARCHETYPES)))]
    pub archetypes: Vec<Archetype>,
    pub equipment: Equipment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ItemCategory {
    Weapon,
    Armor,
    SubArmor,
    Accessory,
    Consumable,
    Treasure,
    Ingredient,
    Food,
    Material,
    KeyItem,
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OwnedItem {
    #[cfg_attr(feature = "schemas", schemars(range(max = 65535)))]
    pub id: u32,
    pub category: ItemCategory,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_ITEM_COUNT)))]
    pub count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CategoryTotal {
    pub category: ItemCategory,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ITEMS)))]
    pub distinct: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub total: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    #[cfg_attr(feature = "schemas", schemars(length(max = 11)))]
    pub categories: Vec<CategoryTotal>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ITEMS)))]
    pub items: Vec<OwnedItem>,
}
