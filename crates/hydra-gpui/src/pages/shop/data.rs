use std::cmp::Ordering;

use hydra_core::frames::{AssetType, ShopCollection, ShopFrame};
use unicode_normalization::UnicodeNormalization;

const NEW_FRAME_DAYS: i64 = 14;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    All,
    Animated,
    Static,
    NotOwned,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::All, Tab::Animated, Tab::Static, Tab::NotOwned];

    pub fn key(self) -> &'static str {
        match self {
            Tab::All => "all",
            Tab::Animated => "animated",
            Tab::Static => "static",
            Tab::NotOwned => "not_owned",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Tab::All => "octicons/apps",
            Tab::Animated => "octicons/play",
            Tab::Static => "octicons/image",
            Tab::NotOwned => "octicons/tag",
        }
    }

    pub fn matches(self, frame: &ShopFrame) -> bool {
        match self {
            Tab::Animated => frame.asset_type == AssetType::Video,
            Tab::Static => frame.asset_type == AssetType::Image,
            Tab::NotOwned => !frame.is_owned,
            Tab::All => true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Updated,
    Oldest,
    NameAsc,
    NameDesc,
}

impl Sort {
    pub const ALL: [Sort; 4] = [Sort::Updated, Sort::Oldest, Sort::NameAsc, Sort::NameDesc];

    pub fn key(self) -> &'static str {
        match self {
            Sort::Updated => "updated",
            Sort::Oldest => "oldest",
            Sort::NameAsc => "name_asc",
            Sort::NameDesc => "name_desc",
        }
    }

    pub fn parse(key: &str) -> Option<Sort> {
        Sort::ALL.into_iter().find(|s| s.key() == key)
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Sort::Updated | Sort::NameDesc => "octicons/sort-desc",
            Sort::Oldest | Sort::NameAsc => "octicons/sort-asc",
        }
    }

    fn compare(self, a: &ShopCollection, b: &ShopCollection) -> Ordering {
        match self {
            Sort::NameAsc => hydra_core::library::locale_compare(&a.title, &b.title),
            Sort::NameDesc => hydra_core::library::locale_compare(&b.title, &a.title),
            Sort::Updated => updated_time(b).cmp(&updated_time(a)),
            Sort::Oldest => updated_time(a).cmp(&updated_time(b)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FrameState {
    Owned,
    Short,
    Buy,
}

pub fn frame_state(frame: &ShopFrame, coins: i64) -> FrameState {
    if frame.is_owned {
        FrameState::Owned
    } else if frame.price > coins {
        FrameState::Short
    } else {
        FrameState::Buy
    }
}

fn millis(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|t| t.timestamp_millis())
}

pub fn is_new(frame: &ShopFrame, now_ms: i64) -> bool {
    millis(&frame.released_at).is_some_and(|released| now_ms - released < NEW_FRAME_DAYS * DAY_MS)
}

fn updated_time(collection: &ShopCollection) -> i64 {
    collection
        .updated_at
        .as_deref()
        .or(collection.released_at.as_deref())
        .and_then(millis)
        .unwrap_or(0)
}

pub fn normalize(text: &str) -> String {
    text.nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
}

pub fn sorted(collections: &[ShopCollection], sort: Sort) -> Vec<usize> {
    let mut order: Vec<usize> = (0..collections.len()).collect();
    order.sort_by(|&a, &b| sort.compare(&collections[a], &collections[b]));
    order
}

pub fn matches_search(collection: &ShopCollection, frame: &ShopFrame, term: &str) -> bool {
    term.is_empty()
        || normalize(&collection.title).contains(term)
        || normalize(&frame.name).contains(term)
}
