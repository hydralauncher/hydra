use serde::Serialize;

pub const MAX_SAVE_SETS: usize = 16;
pub const MAX_SLOTS: usize = 64;
pub const MAX_SLOT_NUMBER: u32 = 9999;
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
pub const MAX_PERSONA_SLOTS: usize = 12;
pub const MAX_SKILLS: usize = 8;
#[cfg(feature = "schemas")]
pub const MAX_SPECIAL_SKILLS: usize = 10;
#[cfg(feature = "schemas")]
pub const MAX_PARTY: usize = 12;
pub const MAX_SOCIAL_LINKS: usize = 22;
pub const MAX_COMPENDIUM: usize = 464;
pub const MAX_ITEMS: usize = 8192;
#[cfg(feature = "schemas")]
pub const MAX_ITEM_COUNT: u32 = 255;
pub const MAX_RECENT_ITEMS: usize = 30;
#[cfg(feature = "schemas")]
pub const MAX_REQUESTS: usize = 128;
pub const MAX_MOON_AGE: u32 = 30;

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
pub enum Difficulty {
    Peaceful,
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
    Am,
    Noon,
    Pm,
    AfterSchool,
    Night,
    DarkHour,
    Midnight,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Story {
    Main,
    EpisodeAigis,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Date {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 12)))]
    pub month: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 31)))]
    pub day: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekday: Option<Weekday>,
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
    pub story: Story,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_at_ms: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_MOON_AGE)))]
    pub moon_age: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_LEVEL)))]
    pub level: u32,
    pub cleared: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub first_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub last_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Current {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT_NUMBER)))]
    pub slot: u32,
    pub story: Story,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_MONEY)))]
    pub money: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_DAY)))]
    pub day_index: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub social_stats: Vec<SocialStat>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SOCIAL_LINKS)))]
    pub social_links: Vec<SocialLink>,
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
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_MONEY)))]
    pub job_earnings: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SocialStatKind {
    Academics,
    Charm,
    Courage,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SocialStat {
    pub stat: SocialStatKind,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SOCIAL_POINTS)))]
    pub points: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 6)))]
    pub rank: u8,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SOCIAL_POINTS)))]
    pub next_rank_at: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SocialLink {
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub arcana: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub rank: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PartyMember {
    Protagonist,
    Yukari,
    Junpei,
    Akihiko,
    Mitsuru,
    Fuuka,
    Aigis,
    Koromaru,
    Ken,
    Shinjiro,
    Metis,
    AigisEpisode,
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
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_HP)))]
    pub hp_bonus: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_HP)))]
    pub sp_bonus: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SPECIAL_SKILLS)))]
    pub theurgies: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SPECIAL_SKILLS)))]
    pub traits: Vec<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persona: Option<Persona>,
    pub equipment: Equipment,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armor: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footwear: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accessory: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub costume: Option<Item>,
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
    Weapon,
    Armor,
    Footwear,
    Accessory,
    Consumable,
    KeyItem,
    Material,
    SkillCard,
    Costume,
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
    #[cfg_attr(feature = "schemas", schemars(range(max = 2_000_000)))]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RequestStatus {
    InProgress,
    Completed,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Request {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 999)))]
    pub number: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub title: String,
    pub status: RequestStatus,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Requests {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_REQUESTS)))]
    pub total: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_REQUESTS)))]
    pub completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_REQUESTS)))]
    pub in_progress: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_REQUESTS)))]
    pub started: Vec<Request>,
}
