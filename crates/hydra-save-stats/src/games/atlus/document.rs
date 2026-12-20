use serde::Serialize;

pub const MAX_SAVE_SETS: usize = 16;
pub const MAX_SLOTS: usize = 128;
#[cfg(feature = "schemas")]
pub const MAX_PATH_LEN: usize = 260;
pub const MAX_TEXT: usize = 64;
pub const MAX_PLAY_TIME_SECONDS: u64 = 36_000_000;
pub const MAX_STAT: u32 = 255;
#[cfg(feature = "schemas")]
pub const MAX_ID: u32 = 65_535;
#[cfg(any(
    feature = "schemas",
    feature = "persona-3-reload",
    feature = "metaphor-refantazio"
))]
pub const MAX_MONTH: u32 = 12;
#[cfg(any(
    feature = "schemas",
    feature = "persona-3-reload",
    feature = "metaphor-refantazio"
))]
pub const MAX_MONTH_DAY: u32 = 31;
pub const MAX_ITEMS: usize = 8192;
#[cfg(feature = "schemas")]
pub const MAX_ITEM_TOTAL: u32 = 2_000_000;
#[cfg(feature = "schemas")]
pub const MAX_CATEGORIES: usize = 16;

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

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Named {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ID)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: Option<String>,
}

impl Named {
    pub fn from_table(table: &[(u16, &str)], id: u16) -> Self {
        Self {
            id: u32::from(id),
            name: super::lookup(table, id).map(str::to_owned),
        }
    }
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

impl Stats {
    pub fn capped(values: &[u32]) -> Self {
        let [strength, magic, endurance, agility, luck] =
            [0, 1, 2, 3, 4].map(|i| values.get(i).copied().unwrap_or(0).min(MAX_STAT));
        Self {
            strength,
            magic,
            endurance,
            agility,
            luck,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CategoryTotal<C> {
    pub category: C,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ITEMS)))]
    pub distinct: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ITEM_TOTAL)))]
    pub total: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Inventory<C, I> {
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_CATEGORIES)))]
    pub categories: Vec<CategoryTotal<C>>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_ITEMS)))]
    pub items: Vec<I>,
}

impl<C, I> Default for Inventory<C, I> {
    fn default() -> Self {
        Self {
            categories: Vec::new(),
            items: Vec::new(),
        }
    }
}
