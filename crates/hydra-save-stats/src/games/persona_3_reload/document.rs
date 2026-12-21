use serde::Serialize;

#[cfg(feature = "schemas")]
pub use crate::games::atlus::counters::MAX_TALLY;
pub use crate::games::atlus::document::*;
pub use crate::games::atlus::persona::*;

#[cfg(feature = "schemas")]
pub type Document = crate::games::atlus::document::Document<SaveSet>;
pub type SaveSet = crate::games::atlus::document::SaveSet<Current, Slot>;
pub type SocialStat = crate::games::atlus::persona::SocialStat<SocialStatKind>;
pub type Item = crate::games::atlus::persona::Item<ItemCategory>;
pub type Roster = crate::games::atlus::persona::Roster<Member, PartyMember, ItemCategory>;

pub const MAX_SLOT_NUMBER: u32 = 9999;
#[cfg(feature = "schemas")]
pub const MAX_SPECIAL_SKILLS: usize = 10;
pub const MAX_SOCIAL_LINKS: usize = 22;
pub const MAX_SOCIAL_LINK_RANK: u32 = 10;
pub const MAX_ACTIVE_PARTY: usize = 10;
#[cfg(feature = "schemas")]
pub const MAX_SOCIAL_STATS: usize = 3;
pub const MAX_DIARY_DAYS: usize = 365;
#[cfg(feature = "schemas")]
pub const MAX_HANGOUTS: usize = 2 * MAX_DIARY_DAYS;
#[cfg(feature = "schemas")]
pub const MAX_REQUEST_NUMBER: u32 = 999;
#[cfg(feature = "schemas")]
pub const MAX_REQUEST_TITLE: usize = 128;
#[cfg(feature = "schemas")]
pub const MAX_REQUESTS: usize = 128;
pub const MAX_MOON_AGE: u32 = 30;
#[cfg(feature = "schemas")]
pub const MAX_SHIFTS: u32 = 3 * MAX_TALLY;
#[cfg(feature = "schemas")]
pub const MAX_PLACES: usize = 16;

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

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Date {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_MONTH)))]
    pub month: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_MONTH_DAY)))]
    pub day: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekday: Option<Weekday>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_of_day: Option<TimeOfDay>,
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
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SOCIAL_STATS)))]
    pub social_stats: Vec<SocialStat>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SOCIAL_LINKS)))]
    pub social_links: Vec<SocialLink>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_HANGOUTS)))]
    pub hangouts: Vec<Hangout>,
    #[serde(flatten)]
    pub roster: Roster,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requests: Option<Requests>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_MONEY)))]
    pub job_earnings: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub records: Option<Records>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Records {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub enemies_defeated: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub all_out_attacks: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub advantage_battles: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub shuffle_arcana_cards: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub shuffle_personas: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub personas_fused: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub chests_opened: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub highest_floor: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub messages_answered: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub crane_game_attempts: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub fortunes_told: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SHIFTS)))]
    pub part_time_shifts: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PLACES)))]
    pub places_used: Vec<PlaceUse>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlaceUse {
    pub place: Place,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_TALLY)))]
    pub times: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Place {
    SchoolStore,
    FlowerShop,
    Octopia,
    AntiqueShop,
    Drugstore,
    WilduckBurger,
    Hagakure,
    Arcade,
    Computer,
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
pub struct SocialLink {
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub arcana: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_SOCIAL_LINK_RANK)))]
    pub rank: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_HANGOUTS)))]
    pub days_spent: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum HangoutTime {
    Daytime,
    Evening,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Hangout {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_DAY)))]
    pub day_index: u32,
    pub time: HangoutTime,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub arcana: String,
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
    #[serde(flatten)]
    pub vitals: Vitals,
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
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_REQUEST_NUMBER)))]
    pub number: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_REQUEST_TITLE)))]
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
