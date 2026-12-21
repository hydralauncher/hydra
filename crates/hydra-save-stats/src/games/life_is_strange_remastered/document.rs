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
pub const MAX_PHOTOS: usize = 50;
pub const MAX_PERCENT: f64 = 100.0;
#[cfg(feature = "schemas")]
pub const MAX_CHOICES: usize = 96;
#[cfg(feature = "schemas")]
pub const MAX_SCENES: usize = 96;
#[cfg(feature = "schemas")]
pub const MAX_MOMENTS: usize = 64;
#[cfg(feature = "schemas")]
pub const MAX_CHARACTERS: usize = 64;
pub const MAX_PLACES: usize = 256;
pub const MAX_DOCUMENTS: usize = 2048;
pub const MAX_PAGES: u32 = 64;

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
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT_LEN)))]
    pub scene: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_EPISODE)))]
    pub episodes_finished: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Day {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Current {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SLOT_NUMBER)))]
    pub slot: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT_LEN)))]
    pub scene: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub checkpoint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<Day>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub play_sessions: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub checkpoints_reached: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub events_recorded: u32,
    pub totals: Activity,
    #[cfg_attr(feature = "schemas", schemars(length(equal = EPISODES)))]
    pub episodes: Vec<Episode>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SCENES)))]
    pub scenes: Vec<Scene>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_CHOICES)))]
    pub choices: Vec<Choice>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_MOMENTS)))]
    pub moments: Vec<Moment>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PHOTOS)))]
    pub photos: Vec<Photo>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_CHARACTERS)))]
    pub characters: Vec<Character>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PLACES)))]
    pub places: Vec<Place>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_DOCUMENTS)))]
    pub documents: Vec<DocumentRead>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub rewinds: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub hints: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PHOTOS)))]
    pub photos_found: u32,
    pub interactions: Interactions,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub conversation_lines: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub texts_received: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub texts_read: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub journal_entries: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_DOCUMENTS)))]
    pub documents_read: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub pages_read: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Interactions {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub looked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub used: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub talked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub taken: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub photographed: u32,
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
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = MAX_PERCENT)))]
    pub percent: f64,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub playthroughs: u32,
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
pub struct Scene {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: &'static str,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT_LEN)))]
    pub name: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub reached_at_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub seconds_spent: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub rewinds: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub hints: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChoiceKind {
    Major,
    Minor,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: u32,
    pub kind: ChoiceKind,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: &'static str,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub outcome: &'static str,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT_LEN)))]
    pub text: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Moment {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: &'static str,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT_LEN)))]
    pub text: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Photo {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Character {
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT_LEN)))]
    pub name: &'static str,
    pub in_journal: bool,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub looked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub talked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub conversation_lines: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub texts_received: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub texts_read: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Place {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: String,
    pub interactions: Interactions,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DocumentRead {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PAGES)))]
    pub pages: u32,
}
