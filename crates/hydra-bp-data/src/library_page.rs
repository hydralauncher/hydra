//! The library page's tabs, secondary filters, sorting, fuzzy search,
//! counts and the hero's last played games.

use std::cmp::Ordering;

use hydra_core::library::{LibraryGame, Presentation, compare_titles, group_library_games};
use serde_json::Value;

use crate::helpers::date::parse_iso;

pub const BUILTIN_TABS: [&str; 5] = ["all", "moderns", "classics", "favorites", "completed"];

pub const VIEW_MODE_STORAGE_KEY: &str = "hydra:big-picture:library-view-mode";
pub const SORT_BY_STORAGE_KEY: &str = "hydra:big-picture:library-sort-by";
pub const SECONDARY_FILTER_STORAGE_KEY: &str = "hydra:big-picture:library-filter-by";
pub const TAB_STORAGE_KEY: &str = "hydra:big-picture:library-tab";

pub const LAST_PLAYED_GAMES_COUNT: usize = 3;

pub fn is_builtin_tab(value: &str) -> bool {
    BUILTIN_TABS.contains(&value)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    Grid,
    List,
}

impl ViewMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "grid" => Some(ViewMode::Grid),
            "list" => Some(ViewMode::List),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ViewMode::Grid => "grid",
            ViewMode::List => "list",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortOption {
    #[default]
    LastPlayed,
    Playtime,
    TitleAsc,
    TitleDesc,
    AddedDesc,
    AddedAsc,
}

impl SortOption {
    pub const ALL: [SortOption; 6] = [
        SortOption::LastPlayed,
        SortOption::Playtime,
        SortOption::TitleAsc,
        SortOption::TitleDesc,
        SortOption::AddedDesc,
        SortOption::AddedAsc,
    ];

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|option| option.as_str() == value)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SortOption::LastPlayed => "last_played",
            SortOption::Playtime => "playtime",
            SortOption::TitleAsc => "title_asc",
            SortOption::TitleDesc => "title_desc",
            SortOption::AddedDesc => "added_desc",
            SortOption::AddedAsc => "added_asc",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SecondaryFilter {
    #[default]
    AllGames,
    Installed,
    NotInstalled,
    NeverPlayed,
}

impl SecondaryFilter {
    pub const ALL: [SecondaryFilter; 4] = [
        SecondaryFilter::AllGames,
        SecondaryFilter::Installed,
        SecondaryFilter::NotInstalled,
        SecondaryFilter::NeverPlayed,
    ];

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|option| option.as_str() == value)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SecondaryFilter::AllGames => "all_games",
            SecondaryFilter::Installed => "installed",
            SecondaryFilter::NotInstalled => "not_installed",
            SecondaryFilter::NeverPlayed => "never_played",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FilterCounts {
    pub all: usize,
    pub moderns: usize,
    pub classics: usize,
    pub favorites: usize,
    pub completed: usize,
}

/// The date in milliseconds, None when unreadable.
fn date_timestamp(game: &LibraryGame, key: &str) -> Option<f64> {
    match game.get(key)? {
        Value::String(text) if !text.is_empty() => parse_iso(text),
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

fn compare_game_titles(a: &LibraryGame, b: &LibraryGame) -> Ordering {
    compare_titles(a.title(), b.title())
}

fn difference(value: f64) -> Ordering {
    value.partial_cmp(&0.0).unwrap_or(Ordering::Equal)
}

pub fn sort_by_last_played(a: &LibraryGame, b: &LibraryGame) -> Ordering {
    let a_last = date_timestamp(a, "lastTimePlayed");
    let b_last = date_timestamp(b, "lastTimePlayed");
    if let (Some(a_last), Some(b_last)) = (a_last, b_last) {
        let diff = difference(b_last - a_last);
        if diff != Ordering::Equal {
            return diff;
        }
    }
    if a_last.is_some() {
        return Ordering::Less;
    }
    if b_last.is_some() {
        return Ordering::Greater;
    }
    compare_game_titles(a, b)
}

pub fn is_completed(game: &LibraryGame) -> bool {
    let count = game.number("achievementCount").unwrap_or(0.0);
    count > 0.0 && game.number("unlockedAchievementCount").unwrap_or(0.0) >= count
}

pub fn count_games_in_collection(library: &[Presentation], collection_id: &str) -> usize {
    library
        .iter()
        .filter(|row| {
            row.game
                .collection_ids()
                .iter()
                .any(|id| id == collection_id)
        })
        .count()
}

/// The query's letters in order inside the title.
pub fn matches_search_query(title: &str, query: &str) -> bool {
    let query: Vec<char> = query.trim().to_lowercase().chars().collect();
    if query.is_empty() {
        return true;
    }
    let mut index = 0;
    for ch in title.to_lowercase().chars() {
        if index == query.len() {
            break;
        }
        if ch == query[index] {
            index += 1;
        }
    }
    index == query.len()
}

pub fn matches_tab(game: &LibraryGame, tab: &str) -> bool {
    match tab {
        "moderns" => game.shop() != "launchbox",
        "classics" => game.shop() == "launchbox",
        "favorites" => game.flag("favorite"),
        "completed" => is_completed(game),
        "all" => true,
        collection => game.collection_ids().iter().any(|id| id == collection),
    }
}

pub fn filter_counts(library: &[Presentation]) -> FilterCounts {
    let mut counts = FilterCounts {
        all: library.len(),
        ..FilterCounts::default()
    };
    for row in library {
        let game = &row.game;
        if game.shop() == "launchbox" {
            counts.classics += 1;
        } else {
            counts.moderns += 1;
        }
        if game.flag("favorite") {
            counts.favorites += 1;
        }
        if is_completed(game) {
            counts.completed += 1;
        }
    }
    counts
}

pub fn is_playable(game: &LibraryGame) -> bool {
    if game.shop() == "launchbox" {
        return game
            .get("discs")
            .and_then(Value::as_array)
            .is_some_and(|discs| !discs.is_empty());
    }
    game.flag("executablePath")
}

pub fn matches_secondary_filter(game: &LibraryGame, filter: SecondaryFilter) -> bool {
    match filter {
        SecondaryFilter::AllGames => true,
        SecondaryFilter::Installed => is_playable(game),
        SecondaryFilter::NotInstalled => !is_playable(game),
        SecondaryFilter::NeverPlayed => game.displayed_play_time() <= 0.0,
    }
}

/// The sort's comparator.
pub fn compare_games(a: &LibraryGame, b: &LibraryGame, sort_by: SortOption) -> Ordering {
    match sort_by {
        SortOption::LastPlayed => sort_by_last_played(a, b),
        SortOption::Playtime => {
            let diff = difference(b.displayed_play_time() - a.displayed_play_time());
            if diff != Ordering::Equal {
                diff
            } else {
                compare_game_titles(a, b)
            }
        }
        SortOption::TitleAsc => compare_game_titles(a, b),
        SortOption::TitleDesc => compare_game_titles(b, a),
        SortOption::AddedDesc | SortOption::AddedAsc => {
            let a_added = date_timestamp(a, "addedToLibraryAt");
            let b_added = date_timestamp(b, "addedToLibraryAt");
            match (a_added, b_added) {
                (Some(a_added), Some(b_added)) => {
                    let diff = if sort_by == SortOption::AddedDesc {
                        difference(b_added - a_added)
                    } else {
                        difference(a_added - b_added)
                    };
                    if diff != Ordering::Equal {
                        diff
                    } else {
                        compare_game_titles(a, b)
                    }
                }
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => compare_game_titles(a, b),
            }
        }
    }
}

pub fn hero_playtime_label(play_time_ms: Option<f64>) -> String {
    match play_time_ms {
        Some(ms) if ms != 0.0 && !ms.is_nan() => {
            let hours = (ms / 3_600_000.0).round().max(1.0);
            format!("{hours}h")
        }
        _ => "0h".to_string(),
    }
}

/// The page's data: indices point into `grouped`.
#[derive(Clone, Debug, Default)]
pub struct PageData {
    pub grouped: Vec<Presentation>,
    pub filtered: Vec<usize>,
    pub counts: FilterCounts,
    pub last_played: Vec<usize>,
}

impl PageData {
    pub fn filtered_rows(&self) -> impl Iterator<Item = &Presentation> {
        self.filtered.iter().map(|&index| &self.grouped[index])
    }

    pub fn filtered_row(&self, index: usize) -> &Presentation {
        &self.grouped[self.filtered[index]]
    }

    pub fn last_played_rows(&self) -> impl Iterator<Item = &Presentation> {
        self.last_played.iter().map(|&index| &self.grouped[index])
    }
}

pub fn page_data(
    library: &[LibraryGame],
    running_ids: &[String],
    tab: &str,
    search: &str,
    sort_by: SortOption,
    filter: SecondaryFilter,
) -> PageData {
    let grouped = group_library_games(library, running_ids);
    regroup(grouped, tab, search, sort_by, filter)
}

/// `page_data` over rows already grouped (the filters changed, the library
/// didn't).
pub fn regroup(
    grouped: Vec<Presentation>,
    tab: &str,
    search: &str,
    sort_by: SortOption,
    filter: SecondaryFilter,
) -> PageData {
    let mut by_last_played: Vec<usize> = (0..grouped.len()).collect();
    by_last_played.sort_by(|&a, &b| sort_by_last_played(&grouped[a].game, &grouped[b].game));
    let last_played = by_last_played
        .into_iter()
        .filter(|&index| grouped[index].game.get("lastTimePlayed").is_some())
        .take(LAST_PLAYED_GAMES_COUNT)
        .collect();

    let mut filtered: Vec<usize> = (0..grouped.len())
        .filter(|&index| {
            let game = &grouped[index].game;
            matches_tab(game, tab)
                && matches_secondary_filter(game, filter)
                && matches_search_query(game.title(), search)
        })
        .collect();
    filtered.sort_by(|&a, &b| compare_games(&grouped[a].game, &grouped[b].game, sort_by));

    PageData {
        counts: filter_counts(&grouped),
        filtered,
        last_played,
        grouped,
    }
}
