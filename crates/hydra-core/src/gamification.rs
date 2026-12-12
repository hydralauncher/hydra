//! The profile's Missions tab data: the types of /profile/progress,
//! /profile/missions and /profile/trails, the colors, the streak stages and
//! days, the mission icons, the trails board's rules and the dev mock
//! (`HYDRA_GAMIFICATION_MOCK=1`, or `celebrate` to replay a trail level).

use serde::Deserialize;
use serde_json::{Value, json};

/// The feature flag that turns missions on.
pub const FEATURE: &str = "GAMIFICATION";

/// `HYDRA_GAMIFICATION_MOCK=1`: the flag on and every missions call
/// (reads, claims, swaps) answered from [`mock_answer`], never the API.
pub fn mocked() -> bool {
    std::env::var_os("HYDRA_GAMIFICATION_MOCK").is_some_and(|v| !v.is_empty() && v != "0")
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Mission {
    pub kind: String,
    pub slot: i64,
    pub key: String,
    pub group: String,
    pub category: String,
    /// "seconds" | "days" | "count"
    pub unit: String,
    pub target: f64,
    pub current: f64,
    pub is_complete: bool,
    pub is_claimed: bool,
    pub pending: i64,
    pub xp: i64,
    pub coins: i64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MissionPeriod {
    pub period: String,
    pub resets_at: String,
    pub missions: Vec<Mission>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Refresh {
    pub is_free_available: bool,
    pub price: i64,
}

/// GET /profile/missions.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Missions {
    pub cloud_boost_percent: Option<f64>,
    pub daily: MissionPeriod,
    pub weekly: MissionPeriod,
    pub refresh: Refresh,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TrailLevel {
    pub level: i64,
    pub threshold: f64,
    pub xp: i64,
    pub coins: i64,
    pub is_reached: bool,
    pub is_claimed: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Trail {
    pub key: String,
    pub group: String,
    pub current: f64,
    pub is_complete: bool,
    pub pending: i64,
    pub levels: Vec<TrailLevel>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LoginStreak {
    pub current: i64,
    pub record: i64,
    pub has_played_today: bool,
}

/// A passive XP source and today's progress on it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Passive {
    #[serde(rename = "type")]
    pub kind: String,
    pub xp: i64,
    pub daily_limit: i64,
    pub today: i64,
    pub pending: i64,
}

/// GET /profile/progress: level, XP, coins and the login streak.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Progress {
    pub level: i64,
    pub xp: i64,
    pub xp_to_next_level: Option<i64>,
    pub coins: i64,
    pub cloud_boost_percent: Option<f64>,
    pub login_streak: LoginStreak,
    pub passives: Vec<Passive>,
}

// ---- the trails board -------------------------------------------------------------

/// How a trail level shows on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailLevelState {
    Claimed,
    Claimable,
    Current,
    Locked,
}

/// How many of the trail's levels are reached.
pub fn count_reached(trail: &Trail) -> usize {
    trail.levels.iter().filter(|l| l.is_reached).count()
}

/// How far `current` is into the level, 0..1.
pub fn level_fraction(trail: &Trail, level: &TrailLevel, current: f64) -> f64 {
    let start = trail
        .levels
        .iter()
        .find(|l| l.level == level.level - 1)
        .map_or(0.0, |l| l.threshold);
    ((current - start) / (level.threshold - start)).clamp(0.0, 1.0)
}

/// A level's state from the trail's data.
pub fn real_state(trail: &Trail, level: &TrailLevel) -> TrailLevelState {
    if level.is_claimed {
        return TrailLevelState::Claimed;
    }
    if level.is_reached {
        return TrailLevelState::Claimable;
    }
    let first_locked = trail.levels.iter().find(|l| !l.is_reached);
    if first_locked.map(|l| l.level) == Some(level.level) {
        TrailLevelState::Current
    } else {
        TrailLevelState::Locked
    }
}

/// The level a trail opens on: the first claimable level, else the current
/// one, else the last.
pub fn default_level(trail: &Trail) -> i64 {
    trail
        .levels
        .iter()
        .find(|l| l.is_reached && !l.is_claimed)
        .or_else(|| trail.levels.iter().find(|l| !l.is_reached))
        .map_or(trail.levels.len() as i64, |l| l.level)
}

/// The trail the board opens on: the first with a claimable level, else the
/// one closest to its next level.
pub fn default_trail(trails: &[Trail]) -> Option<String> {
    if let Some(trail) = trails
        .iter()
        .find(|t| t.levels.iter().any(|l| l.is_reached && !l.is_claimed))
    {
        return Some(trail.key.clone());
    }
    let fraction = |trail: &Trail| {
        trail
            .levels
            .iter()
            .find(|l| !l.is_reached)
            .map_or(-1.0, |l| level_fraction(trail, l, trail.current))
    };
    // a stable sort by fraction, descending (the first of equals wins)
    let mut sorted: Vec<&Trail> = trails.iter().collect();
    sorted.sort_by(|a, b| {
        fraction(b)
            .partial_cmp(&fraction(a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    sorted.first().map(|t| t.key.clone())
}

/// The amount at `fraction` of a level, so texts match the bar while a
/// celebration replays old progress.
pub fn amount_at(trail: &Trail, level: &TrailLevel, fraction: f64) -> f64 {
    let start = trail
        .levels
        .iter()
        .find(|l| l.level == level.level - 1)
        .map_or(0.0, |l| l.threshold);
    ((start + fraction * (level.threshold - start)) * 10.0).round() / 10.0
}

/// One entry of the seen record (`hydra:gamification:trails-seen:<user>`).
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, Deserialize)]
pub struct SeenTrail {
    pub reached: usize,
    pub current: f64,
}

/// The seen record, keyed by trail.
pub type SeenTrails = std::collections::BTreeMap<String, SeenTrail>;

/// The seen record stored after a visit.
pub fn seen_record(trails: &[Trail]) -> SeenTrails {
    trails
        .iter()
        .map(|t| {
            (
                t.key.clone(),
                SeenTrail {
                    reached: count_reached(t),
                    current: t.current,
                },
            )
        })
        .collect()
}

/// A queued level celebration (the board's `Celebration` without its phase).
#[derive(Clone, Debug, PartialEq)]
pub struct QueuedCelebration {
    pub trail: String,
    pub level: i64,
    pub from_fraction: f64,
}

/// Every level reached since the last visit, in order: the first one fills
/// from where the bar was, the next ones from empty.
pub fn celebrations_since(seen: &SeenTrails, trails: &[Trail]) -> Vec<QueuedCelebration> {
    let mut queue = Vec::new();
    for trail in trails {
        let Some(before) = seen.get(&trail.key) else {
            continue;
        };
        let reached = count_reached(trail);
        for level in before.reached + 1..=reached {
            let Some(data) = trail.levels.iter().find(|l| l.level == level as i64) else {
                continue;
            };
            queue.push(QueuedCelebration {
                trail: trail.key.clone(),
                level: level as i64,
                from_fraction: if level == before.reached + 1 {
                    level_fraction(trail, data, before.current)
                } else {
                    0.0
                },
            });
        }
    }
    queue
}

/// `HYDRA_GAMIFICATION_MOCK=celebrate`: a seen record one level behind on
/// the first trail with a reached level (40% into it), so the board plays
/// a level celebration on every visit.
pub fn mock_seen(trails: &[Trail]) -> Option<SeenTrails> {
    if std::env::var("HYDRA_GAMIFICATION_MOCK").ok().as_deref() != Some("celebrate") {
        return None;
    }
    let mut seen = seen_record(trails);
    let trail = trails.iter().find(|t| count_reached(t) > 0)?;
    let reached = count_reached(trail);
    let level = trail.levels.iter().find(|l| l.level == reached as i64)?;
    let start = amount_at(trail, level, 0.0);
    seen.insert(
        trail.key.clone(),
        SeenTrail {
            reached: reached - 1,
            current: start + (level.threshold - start) * 0.4,
        },
    );
    Some(seen)
}

// ---- mission icons and texts ------------------------------------------------------

/// The mission's own icon, else its category's, else a star.
pub fn mission_icon(mission: &Mission) -> &'static str {
    match mission.key.as_str() {
        "daily.like_souvenirs" => return "heart",
        "daily.play_classic" | "weekly.classic_two_consoles" | "weekly.classic_3h" => {
            return "sand";
        }
        "weekly.play_four_days" | "weekly.play_every_day" => return "clock",
        "weekly.platinum_game" => return "crown",
        _ => {}
    }
    match mission.category.as_str() {
        "play" => "pad",
        "discovery" => "eye",
        "achievements" => "cup",
        "social" => "users",
        "content" => "pen",
        "library" => "star",
        "meta" => "bolt",
        _ => "star",
    }
}

/// A trail's icon.
pub fn trail_icon(key: &str) -> &'static str {
    match key {
        "playtime" => "clock",
        "achievements" => "cup",
        "souvenirs" => "camera",
        "friends" => "users",
        "reviews" => "pen",
        "likesReceived" => "heart",
        _ => "star",
    }
}

/// A mission's translation key, `mission_<key with _ for .>_<field>` (in
/// `user_profile`).
pub fn mission_text_key(mission: &Mission, field: &str) -> String {
    format!("mission_{}_{field}", mission.key.replace('.', "_"))
}

// ---- colors -----------------------------------------------------------------------

/// The palette's color stops.
pub const STOPS: [u32; 7] = [
    0x0e6b86, 0x16b2d6, 0x3ad1ff, 0x6a8cff, 0x8a6cff, 0xb05cff, 0xe3a8ff,
];
pub const PALETTE_COIN: u32 = 0x2f9bff;
pub const PALETTE_CLOUD: u32 = 0x16b195;
pub const PALETTE_FLAME: u32 = 0xff6a3c;
/// The color of dimmed art.
pub const DIM_COLOR: u32 = 0x6b6c72;
/// The bar track: white at this alpha.
pub const BAR_TRACK_ALPHA: f32 = 0.12;
pub const BAYER_4X4: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Mixes two colors, each channel rounded.
pub fn mix(from: u32, to: u32, amount: f32) -> u32 {
    let channel = |c: u32, shift: u32| ((c >> shift) & 0xff) as f32;
    [16, 8, 0].iter().fold(0, |acc, &shift| {
        let (a, b) = (channel(from, shift), channel(to, shift));
        let value = (a + (b - a) * amount).round().clamp(0.0, 255.0) as u32;
        acc | (value << shift)
    })
}

/// A color along the palette's stops after the first, 0..1.
pub fn ramp_color(fraction: f32) -> u32 {
    let stops = &STOPS[1..];
    let position = fraction.clamp(0.0, 0.9999) * (stops.len() - 1) as f32;
    let index = position.floor() as usize;
    mix(stops[index], stops[index + 1], position - index as f32)
}

// ---- the login streak -------------------------------------------------------------

/// The streak's stages: (key, minimum days).
pub const STREAK_STAGES: [(&str, i64); 6] = [
    ("none", 0),
    ("spark", 1),
    ("flame", 7),
    ("bonfire", 30),
    ("blue_flame", 100),
    ("legendary_flame", 365),
];

/// The stage a streak of `days` is in.
pub fn streak_stage_index(days: i64) -> usize {
    STREAK_STAGES
        .iter()
        .rposition(|(_, min)| days >= *min)
        .unwrap_or(0)
}

/// How many days the streak bar shows.
pub const STREAK_DAYS_SHOWN: usize = 7;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// One day on the streak bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreakDay {
    /// the day's UTC midnight, in ms
    pub date: i64,
    pub is_lit: bool,
    pub is_today: bool,
}

/// The streak bar's days: shorter streaks start at their first day so the
/// bar fills toward day 7; longer ones end today.
pub fn streak_days(streak: &LoginStreak, now_ms: i64) -> Vec<StreakDay> {
    let today = now_ms.div_euclid(DAY_MS) * DAY_MS;
    let end = if streak.has_played_today {
        today
    } else {
        today - DAY_MS
    };
    let start = end - (streak.current - 1) * DAY_MS;
    let first = if streak.current >= STREAK_DAYS_SHOWN as i64 {
        today - (STREAK_DAYS_SHOWN as i64 - 1) * DAY_MS
    } else if streak.current > 0 {
        start
    } else {
        today
    };
    (0..STREAK_DAYS_SHOWN as i64)
        .map(|index| {
            let day = first + index * DAY_MS;
            StreakDay {
                date: day,
                is_lit: streak.current > 0 && day >= start && day <= end,
                is_today: day == today,
            }
        })
        .collect()
}

// ---- the dev mock -----------------------------------------------------------------

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_default()
}

fn mission(
    kind: &str,
    slot: i64,
    key: &str,
    category: &str,
    unit: &str,
    state: (f64, f64, bool, bool),
) -> Value {
    let (current, target, complete, claimed) = state;
    json!({
        "kind": kind, "slot": slot, "key": key, "group": if kind == "daily" { "daily" } else { "medium" },
        "category": category, "unit": unit, "target": target, "current": current,
        "isComplete": complete, "isClaimed": claimed, "pending": if key == "daily.write_review" { 1 } else { 0 },
        "xp": if kind == "daily" { 40 } else { 150 }, "coins": if kind == "daily" { 10 } else { 50 },
    })
}

/// A mock trail: `(threshold, xp, coins)` per level, `reached` levels
/// reached and `claimed` of them claimed.
fn trail(
    key: &str,
    current: f64,
    levels: &[(f64, i64, i64)],
    reached: usize,
    claimed: usize,
) -> Value {
    let levels: Vec<Value> = levels
        .iter()
        .enumerate()
        .map(|(i, &(threshold, xp, coins))| {
            json!({
                "level": i + 1, "threshold": threshold, "xp": xp, "coins": coins,
                "isReached": i < reached, "isClaimed": i < claimed,
            })
        })
        .collect();
    json!({
        "key": key, "group": "trail", "current": current,
        "isComplete": reached == levels.len(), "pending": if key == "reviews" { 1 } else { 0 },
        "levels": levels,
    })
}

/// The mock's six trails: one with a claimable level, two in progress,
/// one with two claimable levels, one not started, one complete.
fn mock_trails() -> Value {
    let rewards = |thresholds: &[f64]| -> Vec<(f64, i64, i64)> {
        thresholds
            .iter()
            .enumerate()
            .map(|(i, &t)| (t, 50 * (i as i64 + 1), 10 * (i as i64 + 1)))
            .collect()
    };
    json!([
        trail(
            "playtime",
            137.5,
            &rewards(&[10.0, 50.0, 100.0, 250.0, 500.0, 1000.0]),
            3,
            2
        ),
        trail(
            "achievements",
            412.0,
            &rewards(&[10.0, 50.0, 100.0, 250.0, 500.0, 1000.0, 2500.0]),
            4,
            4
        ),
        trail(
            "souvenirs",
            3.0,
            &rewards(&[1.0, 10.0, 25.0, 50.0, 100.0]),
            1,
            1
        ),
        trail(
            "friends",
            12.0,
            &rewards(&[1.0, 5.0, 10.0, 25.0, 50.0]),
            3,
            1
        ),
        trail(
            "reviews",
            0.0,
            &rewards(&[1.0, 5.0, 10.0, 25.0, 50.0]),
            0,
            0
        ),
        trail(
            "likesReceived",
            1200.0,
            &rewards(&[10.0, 50.0, 100.0, 500.0, 1000.0]),
            5,
            5
        ),
    ])
}

/// The mock's answer to any gamification call, a frame call or a missions
/// one (None: not one of them).
pub fn mock_request(
    method: &str,
    path: &str,
    body: &Value,
    now_ms: i64,
) -> Option<Result<Value, crate::api::ApiError>> {
    crate::frames::mock_answer(method, path, body, now_ms)
        .or_else(|| mock_answer(method, path, now_ms).map(Ok))
}

/// The mock's answer to a missions call (None: not one of them).
pub fn mock_answer(method: &str, path: &str, now_ms: i64) -> Option<Value> {
    let path = path.split('?').next().unwrap_or_default();
    let day_end = (now_ms.div_euclid(DAY_MS) + 1) * DAY_MS;
    // HYDRA_GAMIFICATION_MOCK_STREAK=<days>: the streak (the pill's fire stages)
    let streak = std::env::var("HYDRA_GAMIFICATION_MOCK_STREAK")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(9);
    // HYDRA_GAMIFICATION_MOCK_COINS=<coins>: the balance (the shop's states)
    let coins = std::env::var("HYDRA_GAMIFICATION_MOCK_COINS")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(85);
    let coins = (coins - crate::frames::mock_spent()).max(0);
    let progress = json!({
        "level": 7, "xp": 1240, "xpToNextLevel": 2000, "coins": coins, "cloudBoostPercent": 20,
        "loginStreak": { "current": streak, "record": streak.max(21), "hasPlayedToday": true },
        "passives": [
            { "type": "session", "xp": 20, "dailyLimit": 3, "today": 1, "pending": 0 },
            { "type": "achievement", "xp": 5, "dailyLimit": 20, "today": 12, "pending": 0 },
            { "type": "souvenir", "xp": 10, "dailyLimit": 5, "today": 0, "pending": 0 },
            { "type": "review", "xp": 30, "dailyLimit": 1, "today": 0, "pending": 1 },
            { "type": "friend", "xp": 15, "dailyLimit": 3, "today": 0, "pending": 0 },
        ],
    });
    match (method, path) {
        ("get", "/profile/progress") => Some(progress),
        ("get", "/profile/missions") => Some(json!({
            "cloudBoostPercent": 20,
            "daily": {
                "period": "mock-day", "resetsAt": iso(day_end),
                "missions": [
                    mission("daily", 0, "daily.play_any_30m", "play", "seconds", (1080.0, 1800.0, false, false)),
                    mission("daily", 1, "daily.like_souvenirs", "social", "count", (2.0, 2.0, true, false)),
                    mission("daily", 2, "daily.write_review", "content", "count", (1.0, 1.0, true, true)),
                ],
            },
            "weekly": {
                "period": "mock-week", "resetsAt": iso(day_end + 3 * DAY_MS),
                "missions": [
                    mission("weekly", 0, "weekly.play_three_games", "play", "count", (1.0, 3.0, false, false)),
                    mission("weekly", 1, "weekly.play_four_days", "play", "days", (4.0, 4.0, true, false)),
                    mission("weekly", 2, "weekly.classic_3h", "play", "seconds", (3600.0, 10800.0, false, false)),
                    mission("weekly", 3, "weekly.platinum_game", "achievements", "count", (1.0, 1.0, true, true)),
                ],
            },
            "refresh": { "isFreeAvailable": false, "price": 25 },
        })),
        ("get", "/profile/trails") => Some(mock_trails()),
        // a trail claim levels up (the level-up overlay)
        ("post", path) if path.starts_with("/profile/trails/") => Some(json!({
            "wasClaimed": true, "xp": 150, "coins": 30,
            "progress": { "level": 8, "xp": 90, "xpToNextLevel": 2200, "coins": 115 },
        })),
        ("post", path) if path.starts_with("/profile/missions/") => {
            let progress = json!({ "level": 7, "xp": 1290, "xpToNextLevel": 2000, "coins": 95 });
            if path.ends_with("/refresh") {
                return Some(
                    json!({ "wasFree": false, "mission": mission("daily", 0, "daily.play_two_games", "play", "count", (0.0, 2.0, false, false)), "progress": progress }),
                );
            }
            Some(json!({ "wasClaimed": true, "xp": 40, "coins": 10, "progress": progress }))
        }
        _ => None,
    }
}
