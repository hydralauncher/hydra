use serde::Serialize;

#[cfg(feature = "schemas")]
pub use crate::games::atlus::counters::MAX_TALLY;
pub use crate::games::atlus::document::*;
pub use crate::games::atlus::persona::*;

#[cfg(feature = "schemas")]
pub type Document = crate::games::atlus::document::Document<SaveSet>;
pub type SocialStat = crate::games::atlus::persona::SocialStat<SocialStatKind>;
pub type Item = crate::games::atlus::persona::Item<ItemCategory>;
pub type Roster = crate::games::atlus::persona::Roster<Member, PartyMember, ItemCategory>;

pub const MAX_SLOT_NUMBER: u32 = 99;
#[cfg(feature = "schemas")]
pub const MAX_BYTE: u32 = 255;
pub const MAX_CONFIDANT_RANK: u32 = 10;
#[cfg(feature = "schemas")]
pub const MAX_CONFIDANT_POINTS: u32 = 65_535;
pub const MAX_PARTY: usize = 10;
pub const MAX_CONFIDANTS: usize = 25;
pub const MAX_ABILITIES: usize = 12;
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
#[cfg(feature = "schemas")]
pub const MAX_ACTIVITY_KINDS: usize = 255;
#[cfg(feature = "schemas")]
pub const MAX_DIARY_ENTRIES: usize = MAX_DAY_ACTIVITIES * MAX_DIARY_DAYS;
pub const MAX_ENEMIES: u32 = 783;
pub const MAX_CHALLENGES: usize = 16;
#[cfg(feature = "schemas")]
pub const MAX_CHALLENGE_REWARDS: u32 = 3;
#[cfg(feature = "schemas")]
pub const MAX_SOCIAL_STATS: usize = 5;
pub const MAX_SCORE: u32 = 99_999_999;
pub const MAX_AWARDS: usize = 80;
pub const MAX_AWARD_PROGRESS: u32 = 99_999_999;
pub const MAX_MEDALS: u32 = 99_999_999;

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
    Other,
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
pub enum Difficulty {
    Safe,
    Easy,
    Normal,
    Hard,
    Merciless,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Date {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_DAY)))]
    pub day_index: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_MONTH)))]
    pub month: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_MONTH_DAY)))]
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
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SOCIAL_STATS)))]
    pub social_stats: Vec<SocialStat>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_CONFIDANTS)))]
    pub confidants: Vec<Confidant>,
    #[serde(flatten)]
    pub roster: Roster,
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
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ACTIVITY_KINDS)))]
    pub activity_counts: Vec<ActivityCount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub records: Option<Records>,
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
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHALLENGES - 1)))]
    pub slot: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SCORE)))]
    pub high_score: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CHALLENGE_REWARDS)))]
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
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_BYTE)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub arcana: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_CONFIDANT_RANK)))]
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
    #[serde(flatten)]
    pub vitals: Vitals,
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
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_BYTE)))]
    pub field_major: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_BYTE)))]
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
pub struct ActivityCount {
    #[serde(flatten)]
    pub activity: Named,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_DIARY_ENTRIES)))]
    pub count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Records {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub enemies_defeated: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub enemies_ambushed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub weaknesses_exploited: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub surrounded_battles_won: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub savage_shadows_met: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub small_treasures_stolen: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub chests_opened: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub unlocked_chests_opened: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub technical_rank: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub room_workouts: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub gym_workouts: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub coffees_brewed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub coffee_facts_learned: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub curries_cooked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub curry_secrets_learned: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub crosswords_solved: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub batting_hits: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub home_runs: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub fish_caught: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub fishing_points: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub crane_game_attempts: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub temple_visits: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_TALLY)))]
    pub shady_commodities_spending: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PARTY)))]
    pub baton_passes: Vec<BatonPass>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BatonPass {
    pub member: PartyMember,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_TALLY)))]
    pub rank: u32,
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
