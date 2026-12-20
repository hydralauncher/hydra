use serde::Serialize;

pub use crate::games::life_is_strange::*;
pub use crate::games::shared::document::*;

#[cfg(feature = "schemas")]
pub type Document = crate::games::shared::document::Document<SaveSet>;
pub type SaveSet = crate::games::shared::document::SaveSet<Current, Slot>;

pub const EPISODES: usize = 4;
#[cfg(feature = "schemas")]
pub const MAX_EPISODE: u32 = EPISODES as u32;
pub const MAX_CHECKPOINTS: usize = 128;
pub const MAX_CHOICES: usize = 128;
pub const MAX_TEXTS: usize = 512;
pub const MAX_DOCUMENTS: usize = 512;
pub const MAX_BIOS: usize = 64;
pub const MAX_MARKS: usize = 64;
#[cfg(feature = "schemas")]
pub const MAX_BACKTALKS: usize = 16;
#[cfg(feature = "schemas")]
pub const MAX_OPTION: u32 = 99;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PATH_LEN)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(equal = DATE_LEN)))]
    pub saved_on: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_EPISODE)))]
    pub episodes_finished: u32,
    pub story_complete: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Current {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub play_time_seconds: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_PLAY_TIME_SECONDS)))]
    pub game_clock_seconds: u64,
    pub story_complete: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub last_checkpoint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub objective: Option<String>,
    pub totals: Activity,
    #[cfg_attr(feature = "schemas", schemars(length(equal = EPISODES)))]
    pub episodes: Vec<Episode>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_CHECKPOINTS)))]
    pub checkpoints: Vec<Checkpoint>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_CHOICES)))]
    pub choices: Vec<Choice>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_BACKTALKS)))]
    pub backtalks: Vec<Backtalk>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_MARKS)))]
    pub marks: Vec<Mark>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXTS)))]
    pub texts: Vec<TextMessage>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_DOCUMENTS)))]
    pub documents: Vec<DocumentFound>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_BIOS), inner(length(max = MAX_TEXT_LEN))))]
    pub biographies: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub items: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub story_variables: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub story_variables_set: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Counters {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub hints: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub characters_met: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub backtalk_challenges: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub graffiti: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    #[serde(flatten)]
    pub counters: Counters,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub texts_received: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub texts_read: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub journal_pages: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COUNT)))]
    pub documents_found: u32,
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
    pub id: String,
    #[serde(flatten)]
    pub counters: Counters,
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
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT_LEN)))]
    pub topic: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Backtalk {
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT_LEN)))]
    pub opponent: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_OPTION)))]
    pub result: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_OPTION)))]
    pub option: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TextMessage {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: String,
    pub read: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DocumentFound {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_EPISODE)))]
    pub episode: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ID_LEN)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT_LEN)))]
    pub place: Option<String>,
}
