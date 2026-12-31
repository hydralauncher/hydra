//! The profile's Missions tab data: the types of /profile/progress,
//! /profile/missions and /profile/trails, the colors, the streak stages and
//! days, the mission icons and the trails board's rules.

use serde::Deserialize;

/// The feature flag that turns missions on.
pub const FEATURE: &str = "GAMIFICATION";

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
