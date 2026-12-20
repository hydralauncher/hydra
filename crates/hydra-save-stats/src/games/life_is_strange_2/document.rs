use serde::Serialize;

pub use crate::games::life_is_strange::*;
pub use crate::games::shared::document::*;

#[cfg(feature = "schemas")]
pub type Document = crate::games::shared::document::Document<SaveSet>;
pub type SaveSet = crate::games::shared::document::SaveSet<Current, Slot>;

pub const MAX_SLOT_NUMBER: u32 = 99;
pub const EPISODES: usize = 5;
#[cfg(feature = "schemas")]
pub const MAX_EPISODE: u32 = EPISODES as u32;
pub const MAX_CHECKPOINTS: usize = 256;
pub const MAX_ITEMS: usize = 128;
pub const MAX_DRAWINGS: usize = 64;
pub const MAX_DOCUMENTS: usize = 1024;
pub const MAX_SCENES: usize = 128;
pub const MAX_CHARACTERS: usize = 64;
pub const MAX_LOOK_PARTS: usize = 64;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PATH_LEN)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT_NUMBER)))]
    pub slot: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(equal = DATE_LEN)))]
    pub saved_on: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_NAME_LEN)))]
    pub chapter: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_EPISODE)))]
    pub episodes_finished: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Current {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT_NUMBER)))]
    pub slot: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_with_pauses_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_NAME_LEN)))]
    pub chapter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub scene: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ending: Option<Ending>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub playthrough: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(equal = DATE_LEN)))]
    pub captain_spirit_save_from: Option<String>,
    pub totals: Activity,
    #[cfg_attr(feature = "schemas", schemars(length(equal = EPISODES)))]
    pub episodes: Vec<Episode>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_CHECKPOINTS)))]
    pub checkpoints: Vec<Checkpoint>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SCENES)))]
    pub scenes: Vec<Scene>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ITEMS)))]
    pub sean_items: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ITEMS)))]
    pub daniel_items: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_DRAWINGS)))]
    pub drawings: Vec<Drawing>,
    pub souvenirs: Souvenirs,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_DOCUMENTS)))]
    pub documents: Vec<DocumentRead>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_CHARACTERS)))]
    pub looks: Vec<Look>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub texts_read: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub journal_pages_seen: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub tutorials_seen: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub map_places_seen: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub story_facts_set: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    Redemption,
    BloodBrothers,
    LoneWolf,
    PartingWays,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Interaction {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub total: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub unique: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub looked: Interaction,
    pub inspected: Interaction,
    pub picked_up: Interaction,
    pub conversations: Interaction,
    pub daniel_interactions: Interaction,
    pub powers_used: Interaction,
    pub souvenirs_found: Interaction,
    pub zen_moments: Interaction,
    pub other_interactions: Interaction,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub journal_opened: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub dynamic_dialogue_answers: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub drawing_sequences: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub daniel_called: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub zen_seconds: u64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Episode {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT_LEN)))]
    pub title: &'static str,
    pub finished: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_with_pauses_seconds: u64,
    #[serde(flatten)]
    pub activity: Activity,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub scene: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub reached_at_seconds: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub documents_read: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub souvenirs: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub items_carried: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub powers_used: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub cinematics_watched: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_NAME_LEN)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub quantity: u32,
    pub is_new: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Drawing {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub areas: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub areas_finished: u32,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Souvenirs {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub collected: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub collected_in_collectible_mode: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub equipped: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub not_viewed: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DocumentRead {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_NAME_LEN)))]
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Look {
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub character: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_LOOK_PARTS), inner(length(max = MAX_NAME_LEN))))]
    pub parts: Vec<String>,
}
