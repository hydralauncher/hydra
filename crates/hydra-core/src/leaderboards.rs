//! The leaderboards page's data rules: request paths, response normalizers,
//! the table rows, the week, the play-activity heatmap, badges and the game
//! page card, plus the 60s response cache the page reads through.

use std::collections::{HashMap, HashSet, VecDeque};

use chrono::{DateTime, Datelike};
use serde_json::Value;

pub const TAKE: u32 = 100;
pub const PAGE_STEP: usize = 10;
pub const PLAY_ACTIVITY_WEEKS: u32 = 53;
/// Older backends cap play activity at 26 weeks and answer 400 above it.
pub const PLAY_ACTIVITY_FALLBACK_WEEKS: u32 = 26;
pub const BADGES_PAGE_SIZE: usize = 8;
pub const FRIEND_STREAK_PAGE_SIZE: usize = 6;
/// Play time under this many minutes shows in minutes, longer in hours.
pub const MAX_MINUTES_TO_SHOW_IN_PLAYTIME: f64 = 120.0;
pub const DAY_MS: i64 = 86_400_000;
pub const DAYS_PER_WEEK: usize = 7;
const WEEK_MS: i64 = 7 * DAY_MS;
const MIN_PROGRESS: u32 = 4;
const FRACTIONAL_HOURS_LIMIT: f64 = 10.0;
const PLAY_LEVEL_LOW_SECONDS: f64 = 3600.0;
const PLAY_LEVEL_HIGH_SECONDS: f64 = 3.0 * 3600.0;
const HEATMAP_MONTH_MIN_WEEKS: usize = 3;
const HEATMAP_MONTH_END_WEEKS: usize = 2;
// Keep in sync with the activity graph
// (crates/hydra-gpui/src/pages/leaderboards/stats.rs).
const HEATMAP_DAY_LABELS_WIDTH: f64 = 36.0;
const HEATMAP_GAP: f64 = 6.0;
const HEATMAP_MIN_CELL_SIZE: f64 = 12.0;
const HEATMAP_MAX_CELL_SIZE: f64 = 32.0;
/// Merged into "reviews" by the API (hydra-api#858), so it is never listed.
const EXCLUDED_METRICS: [&str; 1] = ["review_upvotes"];

/// Links that tag the board request they open.
pub const LEADERBOARD_REQUEST_SOURCES: [&str; 1] = ["rank_notification"];
pub const PERIODS: [&str; 2] = ["week", "all"];
pub const SCOPES: [&str; 2] = ["global", "friends"];
pub const TABS: [&str; 3] = ["ranking", "games", "stats"];

// ---- values -------------------------------------------------------------

fn record(value: &Value) -> Option<&serde_json::Map<String, Value>> {
    value.as_object()
}

/// A finite JSON number.
fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite())
}

/// A positive whole number that fits a u32.
fn positive_integer(value: &Value) -> Option<u32> {
    number(value)
        .filter(|n| *n > 0.0 && n.fract() == 0.0 && *n <= u32::MAX as f64)
        .map(|n| n as u32)
}

/// A number of zero or more, else `fallback`.
fn non_negative(value: &Value, fallback: f64) -> f64 {
    number(value).filter(|n| *n >= 0.0).unwrap_or(fallback)
}

/// A non-empty string.
fn string_or_none(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(str::to_string)
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// Percent-encodes all but ASCII letters, digits and `-_.!~*'()`.
pub fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

// ---- types --------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct User {
    pub id: String,
    pub display_name: String,
    pub profile_image_url: Option<String>,
    pub background_image_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub rank: u32,
    pub value: f64,
    pub user: User,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewer {
    pub rank: u32,
    pub value: f64,
    /// The game board's cut to the top (rank, value), when the API sends it.
    pub to_top: Option<(u32, f64)>,
}

/// A position to reach: the player right ahead, or the last of the top 100
/// (whose player the API may leave out).
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub rank: u32,
    pub value: f64,
    pub user: Option<User>,
}

/// A board: the global one, or a game's on the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Board {
    pub entries: Vec<Entry>,
    pub viewer: Option<Viewer>,
    pub period_start: Option<String>,
    pub period_end: Option<String>,
    pub total: Option<f64>,
    /// The players right around the viewer (`viewer.neighbors`); empty from
    /// an API that does not send them.
    pub neighbors: Vec<Entry>,
    /// The last position of the top 100 (`viewer.toTop`), for a viewer
    /// outside it.
    pub cutoff: Option<Target>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Duration,
    Count,
    Days,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Metric {
    pub id: String,
    pub value_type: ValueType,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MyGame {
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub cover_image_url: Option<String>,
    pub hero_image_url: Option<String>,
    pub rank: u32,
    pub previous_rank: Option<u32>,
    /// Players on the board; None while the API does not know it.
    pub total: Option<u64>,
    pub leader: Option<User>,
    /// The viewer's value on the board; None from an API that does not send it.
    pub value: Option<f64>,
    /// The players right above and right below the viewer, when there are any.
    pub neighbors: Vec<Entry>,
    /// The last position of the top 100, for a viewer outside it.
    pub cutoff: Option<Target>,
}

impl MyGame {
    /// `shop:objectId`
    pub fn key(&self) -> String {
        game_key(&self.shop, &self.object_id)
    }
}

pub fn game_key(shop: &str, object_id: &str) -> String {
    format!("{shop}:{object_id}")
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayDay {
    pub date: String,
    pub seconds: f64,
    pub games: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayActivity {
    /// Weeks the API answered for, which can be fewer than asked for.
    pub weeks: u32,
    pub current_streak: f64,
    pub best_streak: f64,
    pub played_today: bool,
    pub days: Vec<PlayDay>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FriendStreak {
    pub user: User,
    pub days: f64,
    pub best_days: f64,
    pub active: bool,
    pub online: bool,
}

pub const BADGE_KINDS: [&str; 5] = [
    "top_percent",
    "weekly_leader",
    "top_rank",
    "friends_podium",
    "streak_record",
];
pub const BADGE_TIERS: [&str; 4] = ["gold", "silver", "bronze", "streak"];

/// The badge a locked game badge leads to ("Top 10", "Top 5%").
#[derive(Clone, Debug, PartialEq)]
pub struct BadgeTarget {
    pub kind: String,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Badge {
    pub id: String,
    pub kind: String,
    pub tier: String,
    pub metric: Option<String>,
    pub scope: String,
    pub game_title: Option<String>,
    pub cover_image_url: Option<String>,
    pub value: f64,
    pub week: Option<u32>,
    pub current_rank: Option<u32>,
    pub earned_at: Option<String>,
    pub progress: Option<(f64, f64)>,
    pub target: Option<BadgeTarget>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Badges {
    pub earned: f64,
    pub total: f64,
    pub badges: Vec<Badge>,
}

// ---- requests -----------------------------------------------------------

/// A board's API path: the global one, or a game's.
pub fn board_path(metric: &str, game: Option<(&str, &str)>) -> String {
    match game {
        Some((shop, object_id)) => format!(
            "/games/{shop}/{}/leaderboards/{}",
            encode_uri_component(object_id),
            encode_uri_component(metric)
        ),
        None => format!("/leaderboards/{}", encode_uri_component(metric)),
    }
}

/// A GET the page makes: path, params and whether it needs the session.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub path: String,
    pub params: Vec<(String, String)>,
    pub needs_auth: bool,
}

impl Request {
    pub fn new(path: impl Into<String>, params: &[(&str, String)], needs_auth: bool) -> Self {
        Request {
            path: path.into(),
            params: params
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
            needs_auth,
        }
    }

    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// The cache key: `account|path?sorted params|auth=bool`.
    pub fn key(&self, account_id: Option<&str>) -> String {
        let mut params: Vec<String> = self
            .params
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        params.sort();
        format!(
            "{}|{}?{}|auth={}",
            account_id.unwrap_or("guest"),
            self.path,
            params.join("&"),
            self.needs_auth
        )
    }
}

/// The request for a scope's metrics.
pub fn metrics_request(scope: &str) -> Request {
    Request::new(
        "/leaderboards/metrics",
        &[("scope", scope.to_string())],
        false,
    )
}

/// The Leaderboards page on a game's board. It has one board per game, its
/// playtime of the week.
pub fn game_page_link(shop: &str, object_id: &str, scope: &str) -> String {
    let pairs = [
        ("tab", "games"),
        ("shop", shop),
        ("objectId", object_id),
        ("scope", scope),
    ];
    let query: Vec<String> = pairs
        .iter()
        .map(|(k, v)| format!("{k}={}", search_param(v)))
        .collect();
    format!("/leaderboards?{}", query.join("&"))
}

/// A query value, form-encoded (spaces as `+`).
fn search_param(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

// ---- normalizers --------------------------------------------------------

/// A board's user (empty strings read as missing).
pub fn normalize_user(value: &Value) -> Option<User> {
    let object = record(value)?;
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    Some(User {
        id: id.to_string(),
        display_name: text(object.get("displayName").unwrap_or(&Value::Null)),
        profile_image_url: string_or_none(object.get("profileImageUrl").unwrap_or(&Value::Null)),
        background_image_url: string_or_none(
            object.get("backgroundImageUrl").unwrap_or(&Value::Null),
        ),
    })
}

fn entry_value(object: &serde_json::Map<String, Value>) -> Option<f64> {
    object.get("value").and_then(number).filter(|n| *n >= 0.0)
}

fn normalize_entry(value: &Value) -> Option<Entry> {
    let object = record(value)?;
    let user = normalize_user(object.get("user")?)?;
    let rank = positive_integer(object.get("rank")?)?;
    let value = entry_value(object)?;
    Some(Entry { rank, value, user })
}

fn normalize_viewer(value: &Value) -> Option<Viewer> {
    let object = record(value)?;
    let to_top = object
        .get("toTop")
        .and_then(record)
        .and_then(|target| Some((positive_integer(target.get("rank")?)?, entry_value(target)?)));
    Some(Viewer {
        rank: positive_integer(object.get("rank")?)?,
        value: entry_value(object)?,
        to_top,
    })
}

/// Entries sorted by rank, one per user.
fn normalize_entries(value: Option<&Value>) -> Vec<Entry> {
    value
        .and_then(Value::as_array)
        .map(|raw| entries_of(raw))
        .unwrap_or_default()
}

fn entries_of(raw: &[Value]) -> Vec<Entry> {
    let mut entries: Vec<Entry> = raw.iter().filter_map(normalize_entry).collect();
    entries.sort_by_key(|e| e.rank);
    let mut seen = HashSet::new();
    entries.retain(|e| seen.insert(e.user.id.clone()));
    entries
}

/// The cutoff: `toTop` with the player in it, when the API sends one.
fn normalize_cutoff(value: Option<&Value>) -> Option<Target> {
    let target = value.and_then(record)?;
    Some(Target {
        rank: positive_integer(target.get("rank")?)?,
        value: number(target.get("value")?)?,
        user: target.get("user").and_then(normalize_user),
    })
}

/// A board response: entries sorted by rank, one per user. None for a
/// malformed response.
pub fn normalize_board(response: &Value) -> Option<Board> {
    let object = record(response)?;
    let raw = object
        .get("entries")
        .filter(|v| !v.is_null())
        .or_else(|| object.get("users"))?
        .as_array()?;
    let entries = entries_of(raw);

    let field = |name: &str| object.get(name).filter(|v| !v.is_null());
    let viewer = object.get("viewer").unwrap_or(&Value::Null);
    Some(Board {
        entries,
        viewer: normalize_viewer(viewer),
        period_start: field("weekStart")
            .or_else(|| field("periodStart"))
            .and_then(string_or_none),
        period_end: field("weekEnd")
            .or_else(|| field("periodEnd"))
            .and_then(string_or_none),
        total: object.get("total").and_then(number).filter(|n| *n >= 0.0),
        neighbors: normalize_entries(record(viewer).and_then(|v| v.get("neighbors"))),
        cutoff: normalize_cutoff(record(viewer).and_then(|v| v.get("toTop"))),
    })
}

/// The metrics: in order, unique, without excluded metrics.
pub fn normalize_metrics(response: &Value) -> Option<Vec<Metric>> {
    let items = match record(response) {
        Some(object) => object.get("metrics")?,
        None => response,
    }
    .as_array()?;
    let mut seen = HashSet::new();
    Some(
        items
            .iter()
            .filter_map(|item| {
                let object = record(item)?;
                let id = object.get("id")?.as_str().filter(|s| !s.is_empty())?;
                if EXCLUDED_METRICS.contains(&id) || !seen.insert(id.to_string()) {
                    return None;
                }
                let value_type = match object.get("valueType").and_then(Value::as_str) {
                    Some("duration") => ValueType::Duration,
                    Some("days") => ValueType::Days,
                    _ => ValueType::Count,
                };
                Some(Metric {
                    id: id.to_string(),
                    value_type,
                    label: object
                        .get("label")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(id)
                        .to_string(),
                })
            })
            .collect(),
    )
}

/// The viewer's game boards.
pub fn normalize_my_games(response: &Value) -> Option<Vec<MyGame>> {
    let items = match record(response) {
        Some(object) => object.get("games")?,
        None => response,
    }
    .as_array()?;
    Some(
        items
            .iter()
            .filter_map(|item| {
                let object = record(item)?;
                let field = |name: &str| object.get(name).unwrap_or(&Value::Null);
                let rank = positive_integer(field("rank"))?;
                let shop = field("shop").as_str()?;
                let object_id = field("objectId").as_str()?;
                // A total below the rank is as good as unknown.
                let total = number(field("total"))
                    .filter(|t| *t >= rank as f64)
                    .map(|t| t.floor() as u64);
                Some(MyGame {
                    shop: shop.to_string(),
                    object_id: object_id.to_string(),
                    title: text(field("title")),
                    cover_image_url: string_or_none(field("coverImageUrl")),
                    hero_image_url: string_or_none(field("heroImageUrl")),
                    rank,
                    previous_rank: positive_integer(field("previousRank")),
                    total,
                    leader: normalize_user(field("leader")),
                    value: number(field("value")),
                    neighbors: normalize_entries(object.get("neighbors")),
                    cutoff: normalize_cutoff(object.get("toTop")).map(|target| Target {
                        user: None,
                        ..target
                    }),
                })
            })
            .collect(),
    )
}

/// The viewer's play activity: streaks and seconds per day.
pub fn normalize_play_activity(response: &Value, weeks: u32) -> Option<PlayActivity> {
    let object = record(response)?;
    let days = object.get("days")?.as_array()?;
    let field = |name: &str| object.get(name).unwrap_or(&Value::Null);
    Some(PlayActivity {
        weeks,
        current_streak: non_negative(field("currentStreak"), 0.0),
        best_streak: non_negative(field("bestStreak"), 0.0),
        played_today: field("playedToday").as_bool() == Some(true),
        days: days
            .iter()
            .filter_map(|day| {
                let day = record(day)?;
                Some(PlayDay {
                    date: day.get("date")?.as_str()?.to_string(),
                    seconds: non_negative(day.get("seconds").unwrap_or(&Value::Null), 0.0),
                    games: day
                        .get("games")
                        .and_then(Value::as_array)
                        .map(|games| {
                            games
                                .iter()
                                .filter_map(|g| g.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default(),
                })
            })
            .collect(),
    })
}

/// Friends' streaks: active first, then by days.
pub fn normalize_friend_streaks(response: &Value) -> Option<Vec<FriendStreak>> {
    let items = match record(response) {
        Some(object) => object.get("friends")?,
        None => response,
    }
    .as_array()?;
    let mut list: Vec<FriendStreak> = items
        .iter()
        .filter_map(|item| {
            let object = record(item)?;
            let field = |name: &str| object.get(name).unwrap_or(&Value::Null);
            Some(FriendStreak {
                user: normalize_user(field("user"))?,
                days: non_negative(field("days"), 0.0),
                best_days: non_negative(field("bestDays"), 0.0),
                active: field("active").as_bool() == Some(true),
                online: field("online").as_bool() == Some(true),
            })
        })
        .collect();
    list.sort_by(|a, b| {
        b.active.cmp(&a.active).then(
            b.days
                .partial_cmp(&a.days)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    Some(list)
}

fn is_top_badge_kind(kind: &str) -> bool {
    kind == "top_rank" || kind == "top_percent"
}

/// A locked badge's target: `target` when the API sends it, else the locked
/// badge itself (its kind and threshold describe the next badge).
fn badge_target(item: &serde_json::Map<String, Value>) -> Option<BadgeTarget> {
    if item.get("earnedAt").and_then(string_or_none).is_some() {
        return None;
    }
    let explicit = item.get("target").and_then(record);
    let source = explicit.unwrap_or(item);
    let kind = source.get("kind")?.as_str()?;
    if !is_top_badge_kind(kind) {
        return None;
    }
    let threshold = non_negative(source.get("threshold").unwrap_or(&Value::Null), 0.0);
    let value = if explicit.is_some() {
        non_negative(source.get("value").unwrap_or(&Value::Null), threshold)
    } else {
        threshold
    };
    (value != 0.0).then(|| BadgeTarget {
        kind: kind.to_string(),
        value,
    })
}

/// The viewer's badges and how many are earned.
pub fn normalize_badges(response: &Value) -> Option<Badges> {
    let object = record(response)?;
    let items = object.get("badges")?.as_array()?;
    let badges: Vec<Badge> = items
        .iter()
        .filter_map(|item| {
            let item = record(item)?;
            let field = |name: &str| item.get(name).unwrap_or(&Value::Null);
            let id = field("id").as_str()?;
            let kind = field("kind").as_str().filter(|k| BADGE_KINDS.contains(k))?;
            let progress = record(field("progress")).map(|p| {
                let current = non_negative(p.get("current").unwrap_or(&Value::Null), 0.0);
                let target = non_negative(p.get("target").unwrap_or(&Value::Null), 1.0);
                (current, if target == 0.0 { 1.0 } else { target })
            });
            Some(Badge {
                id: id.to_string(),
                kind: kind.to_string(),
                tier: field("tier")
                    .as_str()
                    .filter(|t| BADGE_TIERS.contains(t))
                    .unwrap_or("gold")
                    .to_string(),
                metric: string_or_none(field("metric")),
                scope: if field("scope").as_str() == Some("friends") {
                    "friends".into()
                } else {
                    "global".into()
                },
                game_title: string_or_none(field("gameTitle")),
                cover_image_url: string_or_none(field("coverImageUrl")),
                // The N of "Top N" is `threshold`; `value` is the viewer's value.
                value: if is_top_badge_kind(kind) {
                    non_negative(field("threshold"), 0.0)
                } else {
                    non_negative(field("value"), 0.0)
                },
                week: positive_integer(field("week")),
                current_rank: positive_integer(field("currentRank")),
                earned_at: string_or_none(field("earnedAt")),
                progress,
                target: badge_target(item),
            })
        })
        .collect();
    let earned_count = badges.iter().filter(|b| b.earned_at.is_some()).count() as f64;
    let count = badges.len() as f64;
    Some(Badges {
        earned: non_negative(object.get("earned").unwrap_or(&Value::Null), earned_count),
        total: non_negative(object.get("total").unwrap_or(&Value::Null), count),
        badges,
    })
}

/// A badge's progress, 0..=100.
pub fn badge_progress(badge: &Badge) -> f64 {
    match badge.progress {
        Some((current, target)) => (current / target * 100.0).round().min(100.0),
        None => 0.0,
    }
}

// ---- boards -------------------------------------------------------------

/// A row of the table.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub entry: Entry,
    pub is_viewer: bool,
    pub gap_before: bool,
    pub progress: u32,
}

fn progress(value: f64, top: f64) -> u32 {
    if top <= 0.0 {
        return MIN_PROGRESS;
    }
    ((value / top * 100.0).round() as u32).clamp(MIN_PROGRESS, 100)
}

/// The viewer's entry: their row on the board, else the board's `viewer`.
pub fn viewer_entry(board: &Board, viewer: Option<&User>) -> Option<Entry> {
    let viewer = viewer?;
    if let Some(listed) = board.entries.iter().find(|e| e.user.id == viewer.id) {
        return Some(listed.clone());
    }
    board.viewer.map(|v| Entry {
        rank: v.rank,
        value: v.value,
        user: viewer.clone(),
    })
}

/// The table: the first `size` entries, then the viewer's own row when they
/// are not among them.
pub fn build_rows(board: &Board, viewer: Option<&User>, size: usize) -> Vec<Row> {
    let top = board.entries.first().map(|e| e.value).unwrap_or(0.0);
    let viewer_id = viewer.map(|v| v.id.as_str());
    let to_row = |entry: &Entry, gap_before: bool| Row {
        entry: entry.clone(),
        is_viewer: Some(entry.user.id.as_str()) == viewer_id,
        gap_before,
        progress: progress(entry.value, top),
    };
    let mut rows: Vec<Row> = board
        .entries
        .iter()
        .take(size)
        .map(|e| to_row(e, false))
        .collect();
    let Some(own) = viewer_entry(board, viewer) else {
        return rows;
    };
    if rows.iter().any(|r| r.is_viewer) {
        return rows;
    }
    let last_rank = rows.last().map(|r| r.entry.rank).unwrap_or(0);
    rows.push(to_row(&own, own.rank > last_rank + 1));
    rows
}

// ---- values -------------------------------------------------------------

/// A duration's unit and amount: minutes under `max_minutes`, else hours
/// (one decimal under 10 h).
pub fn duration_parts(seconds: f64, max_minutes: f64) -> (&'static str, f64) {
    let minutes = seconds / 60.0;
    if minutes < max_minutes {
        let amount = if seconds > 0.0 {
            minutes.round().max(1.0)
        } else {
            0.0
        };
        return ("minutes", amount);
    }
    let hours = minutes / 60.0;
    let amount = if hours < FRACTIONAL_HOURS_LIMIT {
        (hours * 10.0).round() / 10.0
    } else {
        hours.round()
    };
    ("hours", amount)
}

/// A rank's medal tier.
pub fn rank_tier(rank: u32) -> &'static str {
    match rank {
        1 => "gold",
        2 => "silver",
        3 => "bronze",
        4..=10 => "top10",
        _ => "default",
    }
}

pub fn is_medal_tier(tier: &str) -> bool {
    matches!(tier, "gold" | "silver" | "bronze")
}

// ---- week ---------------------------------------------------------------

/// The UTC week: Monday 00:00 UTC to the next Monday, in ms.
pub fn utc_week_range(now_ms: i64) -> (i64, i64) {
    let day_start = now_ms.div_euclid(DAY_MS) * DAY_MS;
    let weekday = DateTime::from_timestamp_millis(day_start)
        .map(|d| d.weekday().num_days_from_monday() as i64)
        .unwrap_or(0);
    let start = day_start - weekday * DAY_MS;
    (start, start + WEEK_MS)
}

/// An API date (RFC 3339), in ms since the epoch.
pub fn parse_date(text: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|d| d.timestamp_millis())
}

/// The week shown: the board's period, else the current UTC week.
pub fn resolve_week_range(board: Option<&Board>, now_ms: i64) -> (i64, i64) {
    let (fallback_start, fallback_end) = utc_week_range(now_ms);
    let start = board
        .and_then(|b| b.period_start.as_deref())
        .and_then(parse_date);
    let end = board
        .and_then(|b| b.period_end.as_deref())
        .and_then(parse_date);
    (start.unwrap_or(fallback_start), end.unwrap_or(fallback_end))
}

/// The time left: (days, hours, minutes), never negative.
pub fn countdown_parts(end_ms: i64, now_ms: i64) -> (i64, i64, i64) {
    let total_minutes = (end_ms - now_ms).max(0) / 60_000;
    (
        total_minutes / 1440,
        (total_minutes % 1440) / 60,
        total_minutes % 60,
    )
}

// ---- play activity ------------------------------------------------------

/// A day's heat: 0 none, 1 under an hour, 2 under three hours, 3 more.
pub fn play_level(seconds: f64) -> u8 {
    if seconds <= 0.0 {
        0
    } else if seconds < PLAY_LEVEL_LOW_SECONDS {
        1
    } else if seconds < PLAY_LEVEL_HIGH_SECONDS {
        2
    } else {
        3
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HeatCell {
    /// 00:00 UTC of the day, in ms.
    pub date_ms: i64,
    pub seconds: f64,
    pub games: Vec<String>,
    pub level: u8,
    pub is_future: bool,
    pub is_today: bool,
    pub is_yesterday: bool,
}

/// The UTC date, `YYYY-MM-DD`.
pub fn iso_day(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms)
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

/// The heatmap: `weeks` columns of seven days, ending in the current week.
pub fn build_heatmap(days: &[PlayDay], now_ms: i64, weeks: u32) -> Vec<HeatCell> {
    let by_date: HashMap<&str, &PlayDay> = days
        .iter()
        .map(|d| (d.date.get(..10).unwrap_or(&d.date), d))
        .collect();
    let (current_week, _) = utc_week_range(now_ms);
    let first_day = current_week - (weeks as i64 - 1) * WEEK_MS;
    let today = iso_day(now_ms);
    let yesterday = iso_day(now_ms - DAY_MS);
    (0..weeks as i64 * 7)
        .map(|index| {
            let date_ms = first_day + index * DAY_MS;
            let key = iso_day(date_ms);
            let day = by_date.get(key.as_str());
            let seconds = day.map(|d| d.seconds).unwrap_or(0.0);
            HeatCell {
                date_ms,
                seconds,
                games: day.map(|d| d.games.clone()).unwrap_or_default(),
                level: play_level(seconds),
                is_future: key > today,
                is_today: key == today,
                is_yesterday: key == yesterday,
            }
        })
        .collect()
}

/// The month labels: (week, date) of each month's first week, without labels
/// too close to the next one or to the end of the grid.
pub fn heatmap_months(cells: &[HeatCell]) -> Vec<(usize, i64)> {
    let weeks = cells.len() / 7;
    let month_of = |ms: i64| {
        DateTime::from_timestamp_millis(ms)
            .map(|d| d.month())
            .unwrap_or(0)
    };
    let mut months = Vec::new();
    for week in 0..weeks {
        let date = cells[week * 7].date_ms;
        if week > 0 && month_of(cells[(week - 1) * 7].date_ms) == month_of(date) {
            continue;
        }
        months.push((week, date));
    }
    months
        .iter()
        .enumerate()
        .filter(|(index, (week, _))| {
            let next = months.get(index + 1).map(|(w, _)| *w).unwrap_or(weeks);
            weeks - week >= HEATMAP_MONTH_END_WEEKS
                && (*week > 0 || next >= HEATMAP_MONTH_MIN_WEEKS)
        })
        .map(|(_, month)| *month)
        .collect()
}

/// The heatmap's totals: (seconds, played days).
pub fn sum_heatmap(cells: &[HeatCell]) -> (f64, usize) {
    cells.iter().fold((0.0, 0), |(seconds, days), cell| {
        (
            seconds + cell.seconds,
            days + usize::from(cell.seconds > 0.0),
        )
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeatTotal {
    None,
    Minutes(f64),
    Hours(f64),
}

/// The total shown: under an hour in minutes, so it never reads "0 h".
pub fn heatmap_total(seconds: f64, days: usize) -> HeatTotal {
    if days == 0 {
        return HeatTotal::None;
    }
    let minutes = (seconds / 60.0).round().max(1.0);
    if minutes < 60.0 {
        return HeatTotal::Minutes(minutes);
    }
    HeatTotal::Hours((seconds / 3600.0).round())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeatmapLayout {
    pub weeks: usize,
    pub cell_size: f64,
    pub width: f64,
}

/// The heatmap's size: cells grow up to a limit; a narrow card shows fewer
/// weeks.
pub fn heatmap_layout(width: Option<f64>, total_weeks: usize) -> HeatmapLayout {
    let available = width.unwrap_or(0.0) - HEATMAP_DAY_LABELS_WIDTH;
    let fit = ((available + HEATMAP_GAP) / (HEATMAP_MIN_CELL_SIZE + HEATMAP_GAP)).floor();
    let weeks = (total_weeks as f64).min(fit).max(1.0) as usize;
    let cell_size = ((available - HEATMAP_GAP * (weeks as f64 - 1.0)) / weeks as f64)
        .floor()
        .clamp(HEATMAP_MIN_CELL_SIZE, HEATMAP_MAX_CELL_SIZE);
    HeatmapLayout {
        weeks,
        cell_size,
        width: HEATMAP_DAY_LABELS_WIDTH + weeks as f64 * (cell_size + HEATMAP_GAP) - HEATMAP_GAP,
    }
}

// ---- the game page card -------------------------------------------------

/// Rows on the game page card.
pub const CARD_SIZE: usize = 5;
/// The metrics the card knows.
pub const CARD_METRICS: [&str; 4] = ["playtime", "sessions", "souvenirs", "streak"];

/// The stores whose games have boards.
pub fn is_leaderboard_shop(shop: &str) -> bool {
    matches!(shop, "steam" | "epic" | "launchbox")
}

/// The card's metrics the API serves, else playtime.
pub fn served_metrics(served: Option<&[String]>) -> Vec<&'static str> {
    let list: Vec<&'static str> = CARD_METRICS
        .iter()
        .copied()
        .filter(|metric| served.is_some_and(|ids| ids.iter().any(|id| id == metric)))
        .collect();
    if list.is_empty() {
        vec!["playtime"]
    } else {
        list
    }
}

/// The request for the card's board.
pub fn card_request(
    shop: &str,
    object_id: &str,
    metric: &str,
    period: &str,
    scope: &str,
    logged_in: bool,
) -> Request {
    Request::new(
        board_path(metric, Some((shop, object_id))),
        &[
            ("take", TAKE.to_string()),
            ("range", period.to_string()),
            ("scope", scope.to_string()),
        ],
        logged_in,
    )
}

#[derive(Clone, Debug, PartialEq)]
pub enum Nudge {
    Leading,
    Behind {
        gap: f64,
        target: User,
        target_rank: u32,
    },
    ToTop {
        gap: f64,
        rank: u32,
    },
}

/// What the viewer needs for the next place, or for the top N (global
/// boards) when the players right above are not listed.
pub fn nudge(board: &Board, viewer: Option<&User>, scope: &str) -> Option<Nudge> {
    let own = viewer_entry(board, viewer)?;
    if own.rank == 1 {
        return Some(Nudge::Leading);
    }
    let ahead: Vec<&Entry> = board
        .entries
        .iter()
        .filter(|e| e.rank < own.rank && e.user.id != own.user.id)
        .collect();
    if ahead.is_empty() || ahead.len() < own.rank as usize - 1 {
        let to_top = if scope == "global" {
            board.viewer.and_then(|v| v.to_top)
        } else {
            None
        };
        let (rank, value) = to_top.filter(|(rank, _)| *rank < own.rank)?;
        let gap = value - own.value;
        return (gap > 0.0).then_some(Nudge::ToTop { gap, rank });
    }
    let above = ahead[ahead.len() - 1];
    let gap = above.value - own.value;
    (gap > 0.0).then(|| Nudge::Behind {
        gap,
        target: above.user.clone(),
        target_rank: above.rank,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardState {
    Hidden,
    Loading,
    Error,
    Ready,
    EmptyWeek,
    EmptyAll,
    EmptyFriends,
    Solo,
}

/// What the card shows.
pub fn card_state(
    is_eligible: bool,
    has_error: bool,
    board: Option<&Board>,
    period: &str,
    scope: &str,
    viewer_id: Option<&str>,
) -> CardState {
    if !is_eligible {
        return CardState::Hidden;
    }
    if has_error {
        return CardState::Error;
    }
    let Some(board) = board else {
        return CardState::Loading;
    };
    let others = board
        .entries
        .iter()
        .filter(|e| Some(e.user.id.as_str()) != viewer_id)
        .count();
    if scope == "friends" && others == 0 {
        return CardState::EmptyFriends;
    }
    if !board.entries.is_empty() {
        return if viewer_id.is_some() && others == 0 {
            CardState::Solo
        } else {
            CardState::Ready
        };
    }
    if period == "week" {
        CardState::EmptyWeek
    } else {
        CardState::EmptyAll
    }
}

// ---- response cache -----------------------------------------------------

pub const RESPONSE_CACHE_TTL_MS: i64 = 60_000;
pub const MAX_CACHED_RESPONSES: usize = 200;

/// Responses by request key for 60s, at most 200, the oldest dropped first.
/// `clear` bumps the generation so a request that started before it does
/// not store its answer.
#[derive(Default)]
pub struct ResponseCache {
    entries: HashMap<String, (i64, Value)>,
    order: VecDeque<String>,
    generation: u64,
}

impl ResponseCache {
    pub fn peek(&mut self, key: &str, now_ms: i64) -> Option<Value> {
        let (at, response) = self.entries.get(key)?;
        if now_ms - at < RESPONSE_CACHE_TTL_MS {
            return Some(response.clone());
        }
        // kept for `peek_stale`; the 200 cap drops the oldest
        None
    }

    /// The last response for `key`, whatever its age: what a view shows
    /// while it asks again.
    pub fn peek_stale(&self, key: &str) -> Option<Value> {
        self.entries.get(key).map(|(_, response)| response.clone())
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Stores a response that a request started in `generation` received.
    pub fn store(&mut self, key: &str, response: Value, now_ms: i64, generation: u64) {
        if generation != self.generation {
            return;
        }
        self.remove(key);
        self.entries.insert(key.to_string(), (now_ms, response));
        self.order.push_back(key.to_string());
        while self.entries.len() > MAX_CACHED_RESPONSES {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }

    fn remove(&mut self, key: &str) {
        if self.entries.remove(key).is_some() {
            self.order.retain(|k| k != key);
        }
    }

    pub fn evict(&mut self, key: &str) {
        self.remove(key);
    }

    /// Drops every cached response for a path, whatever its params.
    pub fn evict_path(&mut self, path: &str) {
        let needle = format!("|{path}?");
        let keys: Vec<String> = self
            .entries
            .keys()
            .filter(|k| k.contains(&needle))
            .cloned()
            .collect();
        for key in keys {
            self.remove(&key);
        }
    }

    pub fn clear(&mut self) {
        self.generation += 1;
        self.entries.clear();
        self.order.clear();
    }
}
