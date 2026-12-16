use serde::Serialize;

pub const MAX_SAVE_SETS: usize = 16;
pub const MAX_SLOTS: usize = 64;
pub const MAX_SLOT_NUMBER: u32 = 99;
#[cfg(feature = "schemas")]
pub const MAX_PATH_LEN: usize = 260;
pub const MAX_TEXT: usize = 64;
pub const MAX_PLAY_TIME_SECONDS: u64 = 36_000_000;
pub const MAX_DAY: u32 = 400;
pub const MAX_LEVEL: u32 = 99;
pub const MAX_MONEY: u32 = 9_999_999;
pub const MAX_EXPERIENCE: u32 = 99_999_999;
pub const MAX_HP: u32 = 9_999;
pub const MAX_STAT: u32 = 255;
pub const MAX_SOCIAL_POINTS: u32 = 9_999;
#[cfg(feature = "schemas")]
pub const MAX_CONFIDANT_POINTS: u32 = 65_535;
pub const MAX_PERSONA_SLOTS: usize = 12;
pub const MAX_SKILLS: usize = 8;
pub const MAX_PARTY: usize = 10;
pub const MAX_CONFIDANTS: usize = 25;
pub const MAX_ABILITIES: usize = 12;
pub const MAX_COMPENDIUM: usize = 464;
pub const MAX_ITEMS: usize = 4096;
#[cfg(feature = "schemas")]
pub const MAX_ITEM_COUNT: u32 = 255;
pub const MAX_RECENT_ITEMS: usize = 30;
#[cfg(feature = "schemas")]
pub const MAX_NEW_GAME_PLUS: u32 = 255;
pub const MAX_REQUESTS: u32 = 100;
#[cfg(feature = "schemas")]
pub const MAX_MEMENTOS_PATHS: u32 = 10;
pub const MAX_BOOKS: usize = 128;
pub const MAX_PLACES: usize = 64;
pub const MAX_VISITS: u32 = 99_999;
#[cfg(feature = "schemas")]
pub const MAX_DIARY_DAYS: usize = 366;
pub const MAX_DAY_ACTIVITIES: usize = 2;
pub const MAX_ENEMIES: u32 = 783;
pub const MAX_CHALLENGES: usize = 16;
pub const MAX_SCORE: u32 = 99_999_999;
pub const MAX_AWARDS: usize = 80;
pub const MAX_AWARD_PROGRESS: u32 = 99_999_999;
pub const MAX_MEDALS: u32 = 99_999_999;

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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thieves_den: Option<ThievesDen>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ThievesDen {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_MEDALS)))]
    pub points: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_AWARDS)))]
    pub awards_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_AWARDS)))]
    pub awards: Vec<Award>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AwardCategory {
    SchoolLife,
    Confidant,
    Battle,
    Phantom,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Award {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_AWARDS)))]
    pub id: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: String,
    pub category: AwardCategory,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_AWARD_PROGRESS)))]
    pub progress: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_AWARD_PROGRESS)))]
    pub target: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_MEDALS)))]
    pub medals: u32,
    pub completed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Safe,
    Easy,
    Normal,
    Hard,
    Merciless,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TimeOfDay {
    EarlyMorning,
    Morning,
    Lunchtime,
    Afternoon,
    AfterSchool,
    Evening,
    LateNight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Weekday {
    Sunday,
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Date {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_DAY)))]
    pub day_index: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 12)))]
    pub month: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 31)))]
    pub day: u32,
    pub weekday: Weekday,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_of_day: Option<TimeOfDay>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_PATH_LEN)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT_NUMBER)))]
    pub slot: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_at_ms: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: u64,
    pub date: Date,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_LEVEL)))]
    pub level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_NEW_GAME_PLUS)))]
    pub new_game_plus: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub first_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub last_name: Option<String>,
    pub checksums_match: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Current {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT_NUMBER)))]
    pub slot: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub team_name: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_MONEY)))]
    pub money: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_DAY)))]
    pub day_index: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub social_stats: Vec<SocialStat>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_CONFIDANTS)))]
    pub confidants: Vec<Confidant>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PARTY)))]
    pub party: Vec<Member>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PARTY)))]
    pub active_party: Vec<PartyMember>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PERSONA_SLOTS)))]
    pub persona_stock: Vec<Persona>,
    pub compendium: Compendium,
    pub inventory: Inventory,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_RECENT_ITEMS)))]
    pub recent_items: Vec<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requests: Option<Requests>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_MEMENTOS_PATHS)))]
    pub mementos_paths_unlocked: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_BOOKS)))]
    pub books_finished: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PLACES)))]
    pub places_visited: Vec<PlaceVisit>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_DIARY_DAYS)))]
    pub diary: Vec<DiaryDay>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ENEMIES)))]
    pub shadows_analyzed: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_CHALLENGES)))]
    pub challenge_battles: Vec<ChallengeBattle>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Requests {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_REQUESTS)))]
    pub known: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_REQUESTS)))]
    pub completed: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChallengeBattle {
    #[cfg_attr(feature = "schemas", schemars(range(max = 15)))]
    pub slot: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SCORE)))]
    pub high_score: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub rewards_claimed: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SocialStatKind {
    Knowledge,
    Charm,
    Proficiency,
    Guts,
    Kindness,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SocialStat {
    pub stat: SocialStatKind,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SOCIAL_POINTS)))]
    pub points: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 5)))]
    pub rank: u8,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SOCIAL_POINTS)))]
    pub next_rank_at: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PartyMember {
    Joker,
    Ryuji,
    Morgana,
    Ann,
    Yusuke,
    Makoto,
    Haru,
    Futaba,
    Akechi,
    Kasumi,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Confidant {
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub arcana: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub rank: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CONFIDANT_POINTS)))]
    pub points: u32,
    pub romance: bool,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ABILITIES)))]
    pub abilities: Vec<String>,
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
    pub sp: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persona: Option<Persona>,
    pub equipment: Equipment,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub melee: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ranged: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armor: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accessory: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outfit: Option<Item>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlaceVisit {
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub field_major: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub field_minor: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub area: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub place: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_VISITS)))]
    pub visits: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DiaryDay {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_DAY)))]
    pub day_index: u32,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_DAY_ACTIVITIES)))]
    pub activities: Vec<Named>,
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

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PersonaStats {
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
pub struct Persona {
    #[cfg_attr(feature = "schemas", schemars(range(max = 65535)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub arcana: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_LEVEL)))]
    pub level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_EXPERIENCE)))]
    pub experience: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "trait")]
    pub trait_: Option<Named>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SKILLS)))]
    pub skills: Vec<Named>,
    pub stats: PersonaStats,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stat_boosts: Option<PersonaStats>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Compendium {
    #[cfg_attr(feature = "schemas", schemars(range(max = 464)))]
    pub registered: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_COMPENDIUM)))]
    pub personas: Vec<Named>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ItemCategory {
    Melee,
    Armor,
    Accessory,
    Consumable,
    KeyItem,
    Treasure,
    SkillCard,
    Outfit,
    Ranged,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[cfg_attr(feature = "schemas", schemars(range(max = 65535)))]
    pub id: u32,
    pub category: ItemCategory,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OwnedItem {
    #[serde(flatten)]
    pub item: Item,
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
    #[cfg_attr(feature = "schemas", schemars(length(max = 9)))]
    pub categories: Vec<CategoryTotal>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ITEMS)))]
    pub items: Vec<OwnedItem>,
}
