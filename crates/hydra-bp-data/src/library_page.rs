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

pub const CONSOLE_STORAGE_KEY: &str = "hydra:big-picture:library-console";

/// The tab with the concealed games: only the collection browser opens it.
pub const CONCEALED_TAB: &str = "concealed";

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

/// What the page shows of the library.
#[derive(Clone, Copy, Debug)]
pub struct View<'a> {
    pub tab: &'a str,
    pub search: &'a str,
    pub sort_by: SortOption,
    pub filter: SecondaryFilter,
    /// The chosen console: only its games show (empty: every game), as far
    /// as [`active_console`] has it.
    pub console: &'a str,
}

/// The page's data: indices point into `grouped` (into `concealed` while the
/// concealed games show).
#[derive(Clone, Debug, Default)]
pub struct PageData {
    pub grouped: Vec<Presentation>,
    pub concealed: Vec<Presentation>,
    pub filtered: Vec<usize>,
    pub counts: FilterCounts,
    pub last_played: Vec<usize>,
    /// The consoles with games in the library.
    pub consoles: Vec<String>,
    shows_concealed: bool,
}

impl PageData {
    fn source(&self) -> &[Presentation] {
        if self.shows_concealed {
            &self.concealed
        } else {
            &self.grouped
        }
    }

    pub fn filtered_rows(&self) -> impl Iterator<Item = &Presentation> {
        let source = self.source();
        self.filtered.iter().map(|&index| &source[index])
    }

    pub fn last_played_rows(&self) -> impl Iterator<Item = &Presentation> {
        self.last_played.iter().map(|&index| &self.grouped[index])
    }

    /// The row of a game, concealed or not.
    pub fn row(&self, game_id: &str) -> Option<&Presentation> {
        self.grouped
            .iter()
            .chain(&self.concealed)
            .find(|row| row.game.id() == game_id)
    }

    /// The games of a tab, the ones played last first (what a collection's
    /// card is made of).
    pub fn tab_rows(&self, tab: &str) -> Vec<&Presentation> {
        let mut rows: Vec<&Presentation> = if tab == CONCEALED_TAB {
            self.concealed.iter().collect()
        } else {
            let grouped = self.grouped.iter();
            grouped.filter(|row| matches_tab(&row.game, tab)).collect()
        };
        rows.sort_by(|a, b| sort_by_last_played(&a.game, &b.game));
        rows
    }
}

/// The consoles of the library's classics, by name.
fn consoles(library: &[Presentation]) -> Vec<String> {
    let mut consoles: Vec<String> = library
        .iter()
        .filter_map(|row| console_of(&row.game).map(str::to_string))
        .collect();
    consoles.sort_by(|a, b| compare_titles(a, b));
    consoles.dedup();
    consoles
}

/// The console a classic runs on.
pub fn console_of(game: &LibraryGame) -> Option<&str> {
    (game.shop() == "launchbox")
        .then(|| game.str("platform"))?
        .filter(|platform| !platform.is_empty())
}

/// The console the tab is filtered by: none for the moderns, nor when the
/// library has no game of it any more.
pub fn active_console<'a>(tab: &str, chosen: &'a str, consoles: &[String]) -> &'a str {
    if tab == "moderns" || !consoles.iter().any(|c| c == chosen) {
        ""
    } else {
        chosen
    }
}

pub fn page_data(
    library: &[LibraryGame],
    concealed: &[LibraryGame],
    running_ids: &[String],
    view: View,
) -> PageData {
    regroup(
        group_library_games(library, running_ids),
        group_library_games(concealed, running_ids),
        view,
    )
}

/// `page_data` over rows already grouped (the filters changed, the library
/// didn't).
pub fn regroup(grouped: Vec<Presentation>, concealed: Vec<Presentation>, view: View) -> PageData {
    let mut by_last_played: Vec<usize> = (0..grouped.len()).collect();
    by_last_played.sort_by(|&a, &b| sort_by_last_played(&grouped[a].game, &grouped[b].game));
    let last_played = by_last_played
        .into_iter()
        .filter(|&index| grouped[index].game.get("lastTimePlayed").is_some())
        .take(LAST_PLAYED_GAMES_COUNT)
        .collect();

    let mut data = PageData {
        counts: filter_counts(&grouped),
        filtered: Vec::new(),
        last_played,
        grouped,
        concealed,
        consoles: Vec::new(),
        shows_concealed: view.tab == CONCEALED_TAB,
    };
    data.consoles = consoles(&data.grouped);
    let console = active_console(view.tab, view.console, &data.consoles);
    let rows = data.source();
    let mut filtered: Vec<usize> = (0..rows.len())
        .filter(|&index| {
            let game = &rows[index].game;
            (data.shows_concealed || matches_tab(game, view.tab))
                && (console.is_empty() || console_of(game) == Some(console))
                && matches_secondary_filter(game, view.filter)
                && matches_search_query(game.title(), view.search)
        })
        .collect();
    filtered.sort_by(|&a, &b| compare_games(&rows[a].game, &rows[b].game, view.sort_by));
    data.filtered = filtered;
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn game(id: &str, shop: &str, platform: &str, played: Option<&str>) -> LibraryGame {
        let mut value = json!({
            "id": format!("{shop}:{id}"),
            "shop": shop,
            "objectId": id,
            "title": id,
            "platform": platform,
            "collectionIds": ["c1"],
        });
        if let Some(played) = played {
            value["lastTimePlayed"] = json!(played);
        }
        let Value::Object(map) = value else {
            unreachable!()
        };
        LibraryGame(map.into())
    }

    fn view<'a>(tab: &'a str, console: &'a str) -> View<'a> {
        View {
            tab,
            search: "",
            sort_by: SortOption::TitleAsc,
            filter: SecondaryFilter::AllGames,
            console,
        }
    }

    fn data(tab: &str, console: &str) -> PageData {
        let library = [
            game("a", "steam", "", None),
            game(
                "b",
                "launchbox",
                "Sony PSP",
                Some("2026-01-01T00:00:00.000Z"),
            ),
            game("c", "launchbox", "Nintendo 64", None),
        ];
        let concealed = [game("d", "steam", "", None)];
        page_data(&library, &concealed, &[], view(tab, console))
    }

    fn titles(data: &PageData) -> Vec<&str> {
        data.filtered_rows().map(|row| row.game.title()).collect()
    }

    #[test]
    fn a_console_shows_only_its_games() {
        assert_eq!(titles(&data("all", "")), ["a", "b", "c"]);
        assert_eq!(titles(&data("all", "Sony PSP")), ["b"]);
        assert_eq!(data("all", "").consoles, ["Nintendo 64", "Sony PSP"]);
    }

    #[test]
    fn a_console_without_games_or_the_moderns_shows_every_game() {
        let consoles = ["Sony PSP".to_string()];
        assert_eq!(active_console("all", "Sony PSP", &consoles), "Sony PSP");
        assert_eq!(active_console("moderns", "Sony PSP", &consoles), "");
        assert_eq!(active_console("all", "Nintendo 64", &consoles), "");
    }

    #[test]
    fn concealed_games_only_show_in_their_tab() {
        let data = data(CONCEALED_TAB, "");
        assert_eq!(titles(&data), ["d"]);
        assert_eq!(data.counts.all, 3);
        assert_eq!(data.row("steam:d").map(|r| r.game.title()), Some("d"));
    }

    #[test]
    fn a_card_shows_the_games_played_last_first() {
        let data = data("all", "");
        let rows: Vec<&str> = data.tab_rows("c1").iter().map(|r| r.game.title()).collect();
        assert_eq!(rows, ["b", "a", "c"]);
    }
}
