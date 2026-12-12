//! The leaderboards page's races: the viewer against the player right ahead
//! of them on each board of the week, what it takes to pass, and the rows
//! listed around the two.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::leaderboards::{
    Board, Entry, Metric, MyGame, Request, Target, User, board_path, normalize_board,
    normalize_metrics,
};

/// Rows the board request returns from the top: the podium, and every friend
/// of a board short enough to list whole.
pub const TAKE: u32 = 8;
/// Players listed on each side of the viewer.
pub const NEIGHBORS: u32 = 2;
pub const PODIUM_SIZE: u32 = 3;
pub const SHORT_BOARD_SIZE: f64 = TAKE as f64;
pub const TOP_SIZE: u32 = 100;
/// The best share of a board that is shown as "Top N%" instead of a position.
const TOP_PERCENT_MAX: f64 = 25.0;
/// A gap is in reach when it takes at most this share of the time left in the
/// week, or of what the viewer already has.
const REACH_TIME_SHARE: f64 = 0.25;
const REACH_COUNT_SHARE: f64 = 0.5;
const REACH_COUNT_MIN: f64 = 3.0;
const TIE_BREAK_SECONDS: f64 = 60.0;
const TIE_BREAK_COUNT: f64 = 1.0;
pub const GAME_METRIC: &str = "playtime";
pub const STREAK_METRIC: &str = "streak";

/// `GET /leaderboards`: the metric catalogue and every board of the week.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bundle {
    pub metrics: Vec<Metric>,
    pub boards: HashMap<String, Board>,
}

/// Reads the `GET /leaderboards` response: the metrics and every readable
/// board.
pub fn normalize_bundle(response: &Value) -> Option<Bundle> {
    let boards = response.get("boards")?.as_object()?;
    Some(Bundle {
        metrics: normalize_metrics(response)?,
        boards: boards
            .iter()
            .filter_map(|(metric, board)| Some((metric.clone(), normalize_board(board)?)))
            .collect(),
    })
}

fn board_params(period_key: &'static str, scope: &str, take: u32) -> [(&'static str, String); 4] {
    [
        (period_key, "week".to_string()),
        ("scope", scope.to_string()),
        ("take", take.to_string()),
        ("neighbors", NEIGHBORS.to_string()),
    ]
}

/// The request for every board of the week.
pub fn bundle_request(scope: &str) -> Request {
    Request::new("/leaderboards", &board_params("window", scope, TAKE), true)
}

fn game_board_request(shop: &str, object_id: &str, scope: &str, take: u32) -> Request {
    Request::new(
        board_path(GAME_METRIC, Some((shop, object_id))),
        &board_params("range", scope, take),
        true,
    )
}

/// The request for one game's playtime board of the week.
pub fn game_request(shop: &str, object_id: &str, scope: &str) -> Request {
    game_board_request(shop, object_id, scope, TAKE)
}

/// The request for the top of one board, for the list the viewer asked to
/// see whole.
pub fn full_request(metric: &str, game: Option<(&str, &str)>, scope: &str) -> Request {
    match game {
        Some((shop, object_id)) => game_board_request(shop, object_id, scope, TOP_SIZE),
        None => Request::new(
            board_path(metric, None),
            &board_params("window", scope, TOP_SIZE),
            true,
        ),
    }
}

/// The viewer's games of the week, each with their place on its board.
pub fn my_games_request(scope: &str) -> Request {
    Request::new(
        "/leaderboards/me/games",
        &[("window", "week".to_string()), ("scope", scope.to_string())],
        true,
    )
}

/// `Alone`: no friend on the board. `Unranked`: the viewer is not on it.
/// `Solo`: the viewer is on it, but the player ahead is unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaceKind {
    Alone,
    Unranked,
    Solo,
    Lead,
    Tie,
    Behind,
    Outside,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Race {
    pub kind: RaceKind,
    /// The viewer's position; tied players share the better one.
    pub rank: u32,
    pub value: f64,
    pub total: f64,
    pub rival: Option<Target>,
    pub below: Option<Entry>,
    pub gap: f64,
    pub need: f64,
    pub reachable: bool,
    /// Set when the position reads better as "Top N%".
    pub top_percent: Option<f64>,
    /// Lower is closer; infinite when out of reach.
    pub score: f64,
}

impl Race {
    /// A face-off: the viewer and a rival, or the top 100's last place.
    pub fn is_race(&self) -> bool {
        matches!(
            self.kind,
            RaceKind::Lead | RaceKind::Tie | RaceKind::Behind | RaceKind::Outside
        )
    }

    /// Medals only mean something on a board with more players than medals.
    pub fn has_medals(&self) -> bool {
        self.total > PODIUM_SIZE as f64
    }
}

pub struct RaceInput<'a> {
    pub scope: &'a str,
    pub metric: &'a str,
    pub timed: bool,
    /// The viewer's (rank, value).
    pub viewer: Option<(u32, f64)>,
    /// Players near the viewer, in any order.
    pub players: Vec<&'a Entry>,
    pub cutoff: Option<&'a Target>,
    pub total: Option<f64>,
    pub seconds_left: f64,
}

fn top_percent(rank: u32, total: f64, scope: &str) -> Option<f64> {
    if scope != "global" || rank <= TOP_SIZE || total <= 0.0 {
        return None;
    }
    let percent = rank as f64 / total * 100.0;
    if percent > TOP_PERCENT_MAX {
        return None;
    }
    Some(if percent < 1.0 {
        ((percent * 10.0).ceil() / 10.0).max(0.1)
    } else {
        percent.ceil()
    })
}

fn rival_of(input: &RaceInput, rank: u32, value: f64) -> (RaceKind, Option<Target>) {
    let at = |wanted: u32| input.players.iter().find(|e| e.rank == wanted).copied();
    let target = |entry: &Entry| Target {
        rank: entry.rank,
        value: entry.value,
        user: Some(entry.user.clone()),
    };
    if input.scope == "global"
        && rank > TOP_SIZE
        && let Some(cutoff) = input.cutoff
    {
        return (RaceKind::Outside, Some(cutoff.clone()));
    }
    if let Some(above) = rank.checked_sub(1).and_then(at) {
        let kind = if above.value > value {
            RaceKind::Behind
        } else {
            RaceKind::Tie
        };
        return (kind, Some(target(above)));
    }
    let Some(below) = at(rank + 1).filter(|_| rank <= 1) else {
        return (RaceKind::Solo, None);
    };
    let kind = if value > below.value {
        RaceKind::Lead
    } else {
        RaceKind::Tie
    };
    (kind, Some(target(below)))
}

/// Tied players share the best place of their tie, the lowest rank reached
/// by stepping up through known players with the same value.
pub fn shared_rank(rank: u32, value: f64, players: &[(u32, f64)]) -> u32 {
    let mut shared = rank;
    while shared > 1
        && players
            .iter()
            .any(|&(other, other_value)| other == shared - 1 && other_value == value)
    {
        shared -= 1;
    }
    shared
}

/// The viewer's race on one board.
pub fn race(input: &RaceInput) -> Race {
    let base = Race {
        kind: RaceKind::Unranked,
        rank: 0,
        value: 0.0,
        total: 0.0,
        rival: None,
        below: None,
        gap: 0.0,
        need: 0.0,
        reachable: false,
        top_percent: None,
        score: f64::INFINITY,
    };
    let Some((viewer_rank, value)) = input.viewer else {
        return base;
    };
    let total = input.total.unwrap_or(0.0).max(viewer_rank as f64);
    if input.scope == "friends" && total < 2.0 {
        return Race {
            kind: RaceKind::Alone,
            rank: 1,
            value,
            total,
            ..base
        };
    }
    let known: Vec<(u32, f64)> = input
        .players
        .iter()
        .map(|entry| (entry.rank, entry.value))
        .chain(std::iter::once((viewer_rank, value)))
        .collect();
    let (kind, rival) = rival_of(input, viewer_rank, value);
    let rival = rival.map(|target| {
        if kind == RaceKind::Outside {
            return target;
        }
        Target {
            rank: shared_rank(target.rank, target.value, &known),
            ..target
        }
    });
    let gap = rival.as_ref().map_or(0.0, |r| (r.value - value).abs());
    let tie_break = if input.timed {
        TIE_BREAK_SECONDS
    } else {
        TIE_BREAK_COUNT
    };
    let need = if kind == RaceKind::Tie {
        tie_break
    } else {
        gap
    };
    let chase = matches!(kind, RaceKind::Behind | RaceKind::Tie | RaceKind::Outside);
    let limit = if input.timed {
        input.seconds_left * REACH_TIME_SHARE
    } else {
        REACH_COUNT_MIN.max(value * REACH_COUNT_SHARE)
    };
    let reachable = chase && input.metric != STREAK_METRIC && need <= limit;
    let rank = shared_rank(viewer_rank, value, &known);
    let score = match (reachable, kind) {
        (false, _) => f64::INFINITY,
        (true, RaceKind::Tie) => 0.0,
        (true, _) => need / value.max(1.0),
    };
    Race {
        kind,
        rank,
        value,
        total,
        rival,
        below: input
            .players
            .iter()
            .find(|e| e.rank == viewer_rank + 1)
            .map(|e| (*e).clone()),
        gap,
        need,
        reachable,
        top_percent: top_percent(viewer_rank, total, input.scope),
        score,
    }
}

/// The race on a metric's board, None without the board.
pub fn board_race(
    board: Option<&Board>,
    scope: &str,
    metric: &str,
    timed: bool,
    seconds_left: f64,
) -> Option<Race> {
    let board = board?;
    Some(race(&RaceInput {
        scope,
        metric,
        timed,
        viewer: board.viewer.map(|v| (v.rank, v.value)),
        players: board.entries.iter().chain(&board.neighbors).collect(),
        cutoff: board.cutoff.as_ref(),
        total: board.total,
        seconds_left,
    }))
}

/// The race on one of the viewer's games' playtime boards.
pub fn game_race(game: &MyGame, scope: &str, seconds_left: f64) -> Race {
    race(&RaceInput {
        scope,
        metric: GAME_METRIC,
        timed: true,
        viewer: game.value.map(|value| (game.rank, value)),
        players: game.neighbors.iter().collect(),
        cutoff: game.cutoff.as_ref(),
        total: game.total.map(|t| t as f64),
        seconds_left,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub entry: Entry,
    pub is_viewer: bool,
    pub gap_before: bool,
}

/// Tied players show the same place: `kept` with their shared ranks among
/// `known`, and a gap wherever ranks are skipped.
fn with_places(kept: &[&Entry], known: &[(u32, f64)], viewer: &User) -> Vec<Row> {
    kept.iter()
        .enumerate()
        .map(|(index, entry)| Row {
            entry: Entry {
                rank: shared_rank(entry.rank, entry.value, known),
                ..(*entry).clone()
            },
            is_viewer: entry.user.id == viewer.id,
            gap_before: index > 0 && kept[index - 1].rank + 1 < entry.rank,
        })
        .collect()
}

/// The rows of a board: the podium, then the viewer with the players around
/// them, with a gap wherever ranks are skipped. A board of friends short
/// enough is listed whole, and so is every player of `board` when `whole`.
/// A viewer without a place sees the top of the board.
pub fn rows(board: &Board, race: &Race, scope: &str, viewer: &User, whole: bool) -> Vec<Row> {
    let Some(standing) = board.viewer else {
        let mut top: Vec<&Entry> = board.entries.iter().collect();
        top.sort_by_key(|entry| entry.rank);
        let known: Vec<(u32, f64)> = top.iter().map(|e| (e.rank, e.value)).collect();
        return with_places(&top, &known, viewer);
    };
    let cutoff = board
        .cutoff
        .as_ref()
        .filter(|_| race.kind == RaceKind::Outside)
        .and_then(|target| {
            Some(Entry {
                rank: target.rank,
                value: target.value,
                user: target.user.clone()?,
            })
        });
    let own = Entry {
        rank: standing.rank,
        value: standing.value,
        user: viewer.clone(),
    };
    let short = whole || (scope == "friends" && race.total <= SHORT_BOARD_SIZE);
    let mut seen = HashSet::new();
    let players: Vec<&Entry> = std::iter::once(&own)
        .chain(&board.entries)
        .chain(&board.neighbors)
        .chain(&cutoff)
        .filter(|entry| seen.insert(entry.user.id.as_str()))
        .collect();
    let known: Vec<(u32, f64)> = players.iter().map(|e| (e.rank, e.value)).collect();
    let mut kept: Vec<&Entry> = players
        .into_iter()
        .filter(|entry| {
            short
                || entry.rank <= PODIUM_SIZE
                || entry.rank.abs_diff(standing.rank) <= NEIGHBORS
                || cutoff.as_ref().is_some_and(|c| c.user.id == entry.user.id)
        })
        .collect();
    kept.sort_by_key(|entry| entry.rank);
    with_places(&kept, &known, viewer)
}

/// The board to open first, the one where the least effort moves the viewer
/// up. None when no race is in reach.
pub fn closest(scores: impl IntoIterator<Item = Option<f64>>) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (index, score) in scores.into_iter().enumerate() {
        let score = score.unwrap_or(f64::INFINITY);
        if score < best.map_or(f64::INFINITY, |(_, best)| best) {
            best = Some((index, score));
        }
    }
    best.map(|(index, _)| index)
}
