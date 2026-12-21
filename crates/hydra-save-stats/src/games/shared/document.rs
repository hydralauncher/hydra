use serde::Serialize;

pub const MAX_SAVE_SETS: usize = 16;
pub const MAX_SLOTS: usize = 128;
#[cfg(feature = "schemas")]
pub const MAX_PATH_LEN: usize = 260;
pub const MAX_PLAY_TIME_SECONDS: u64 = 36_000_000;

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document<S> {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_SAVE_SETS)))]
    pub save_sets: Vec<S>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveSet<C, S> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<C>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SLOTS)))]
    pub slots: Vec<S>,
}

impl<C, S> SaveSet<C, S> {
    pub fn ranked(current: Option<C>, slots: Vec<S>, newest: i64) -> (Self, usize, i64) {
        let count = slots.len();
        (Self { current, slots }, count, newest)
    }
}
