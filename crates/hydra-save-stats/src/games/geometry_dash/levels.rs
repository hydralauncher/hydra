//! Level records (`GJGameLevel`, `kCEK` 4) as the save stores them: the
//! official levels in `GLM_01`, saved online levels in `GLM_03`, daily, weekly
//! and event levels in `GLM_10`, gauntlet levels in `GLM_16`.
//!
//! Key meanings come from gd-docs `resources/client/level.md` (MIT) and gd.py
//! `gd/api/levels.py` (MIT); the leaderboard seed formula from gd-docs and
//! gd.py `gd/encoding.py`. The platformer seed (`k111`) is not checked: the
//! documented formula matches only about one record in ten in real saves.

use serde::Serialize;

use super::codec::Dict;

/// Lengths as `k23` stores them; 5 marks a platformer level.
const LENGTHS: [&str; 6] = ["tiny", "short", "medium", "long", "xl", "platformer"];

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayedLevel {
    /// `k1`. Level ids are server ids; official levels use 1-22, 3001 and
    /// 5001-5004.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub id: i64,
    /// `k74`: daily (1-99999), weekly (100000-199999) or event (200000+) id.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub timely_id: Option<i64>,
    /// `k26`: stars (moons for a platformer level) the level rewards.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub stars: Option<i64>,
    /// What `stars` pays: platformer levels pay moons.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["stars", "moons"])))]
    pub reward_unit: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["na", "auto", "easy", "normal", "hard", "harder", "insane", "easy_demon", "medium_demon", "hard_demon", "insane_demon", "extreme_demon"])))]
    pub difficulty: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["tiny", "short", "medium", "long", "xl", "platformer"])))]
    pub length: Option<&'static str>,
    /// `k75`: 1 epic, 2 legendary, 3 mythic.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["epic", "legendary", "mythic"])))]
    pub special_rating: Option<&'static str>,
    /// `k27` feature score above zero.
    pub featured: bool,
    /// `k18`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub attempts: i64,
    /// `k36`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub jumps: i64,
    /// `k19`: best normal mode run, percent.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub normal_percent: i64,
    /// `k20`: best practice mode run, percent.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub practice_percent: i64,
    /// `k71`: percent up to which mana orbs were paid out.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub orb_percent: Option<i64>,
    /// `k90`: the record sent to the level leaderboard.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub leaderboard_percent: Option<i64>,
    /// `k85`: clicks in the best run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub best_clicks: Option<i64>,
    /// `k86`: length of the best run, seconds. Real saves hold some negative
    /// values; they still feed the `k87` seed as stored.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2147483648, max = 2147483647)))]
    pub best_run_seconds: Option<i64>,
    /// `k107`: best platformer time, milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub best_time_ms: Option<i64>,
    /// `k108`: best platformer points.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2147483648, max = 2147483647)))]
    pub best_points: Option<i64>,
    /// `k64`: coins the level has.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub coins: Option<i64>,
    /// `k65`: the level's coins are verified (silver).
    pub coins_verified: bool,
    /// Coins of this level found in `GS_3` (verified) and `GS_4` (pending).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub coins_collected: u32,
    /// Listed in `GS_completed`.
    pub completed: bool,
    /// `k82`.
    pub favorite: bool,
    /// `k88`: how many new best runs led to the normal mode record.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub record_steps: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks: Option<LevelChecks>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LevelChecks {
    /// `k87` equals the classic leaderboard seed of clicks, record and time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leaderboard_seed_valid: Option<bool>,
    /// The `k88` steps add up to the normal mode record (`k19`) or to the
    /// leaderboard record (`k90`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_steps_match: Option<bool>,
}

/// Per-level lookups the record needs from elsewhere in the save.
pub struct LevelContext<'a> {
    pub completed: &'a dyn Fn(i64) -> bool,
    pub coins_collected: &'a dyn Fn(i64) -> u32,
}

pub fn played_level(level: &Dict<'_>, context: &LevelContext<'_>) -> Option<PlayedLevel> {
    let id = level.int("k1")?;
    let normal_percent = level.int("k19").unwrap_or(0);
    let steps = level.text("k88").map(|text| record_steps(&text));
    let checks = LevelChecks {
        leaderboard_seed_valid: leaderboard_seed_valid(level),
        record_steps_match: steps_match(steps.as_deref(), normal_percent, level.int("k90")),
    };
    let has_checks = checks.leaderboard_seed_valid.is_some() || checks.record_steps_match.is_some();
    Some(PlayedLevel {
        id,
        timely_id: level.int("k74").filter(|value| *value > 0),
        stars: level.int("k26"),
        reward_unit: level.int("k26").filter(|stars| *stars > 0).map(|_| {
            if level.int("k23") == Some(5) {
                "moons"
            } else {
                "stars"
            }
        }),
        difficulty: difficulty(level),
        length: level
            .int("k23")
            .and_then(|value| usize::try_from(value).ok())
            .and_then(|value| LENGTHS.get(value).copied()),
        special_rating: match level.int("k75") {
            Some(1) => Some("epic"),
            Some(2) => Some("legendary"),
            Some(3) => Some("mythic"),
            _ => None,
        },
        featured: level.int("k27").is_some_and(|score| score > 0),
        attempts: level.int("k18").unwrap_or(0),
        jumps: level.int("k36").unwrap_or(0),
        normal_percent,
        practice_percent: level.int("k20").unwrap_or(0),
        orb_percent: level.int("k71"),
        leaderboard_percent: level.int("k90"),
        best_clicks: level.int("k85"),
        best_run_seconds: level.int("k86"),
        best_time_ms: level.int("k107").filter(|value| *value > 0),
        best_points: level.int("k108").filter(|value| *value != 0),
        coins: level.int("k64"),
        coins_verified: level.flag("k65"),
        coins_collected: (context.coins_collected)(id),
        completed: (context.completed)(id),
        favorite: level.flag("k82"),
        record_steps: steps.map(|steps| steps.len().min(100) as u32),
        checks: has_checks.then_some(checks),
    })
}

/// Face difficulty the way the level browser shows it.
pub fn difficulty(level: &Dict<'_>) -> Option<&'static str> {
    if level.flag("k33") {
        return Some("auto");
    }
    if level.flag("k25") {
        return Some(match level.int("k76").unwrap_or(0) {
            3 => "easy_demon",
            4 => "medium_demon",
            5 => "insane_demon",
            6 => "extreme_demon",
            _ => "hard_demon",
        });
    }
    let ratings = level.int("k9")?;
    let sum = level.int("k10").unwrap_or(0);
    if ratings <= 0 {
        return Some("na");
    }
    Some(match sum / ratings {
        1 => "easy",
        2 => "normal",
        3 => "hard",
        4 => "harder",
        5 => "insane",
        _ => "na",
    })
}

/// `k88` steps against the records. `None` when there are no steps.
pub fn steps_match(
    steps: Option<&[i64]>,
    normal_percent: i64,
    leaderboard_percent: Option<i64>,
) -> Option<bool> {
    let steps = steps.filter(|steps| !steps.is_empty())?;
    let sum: i64 = steps.iter().sum();
    Some(sum == normal_percent || Some(sum) == leaderboard_percent)
}

/// `k88`: comma separated gains of each new best run.
pub fn record_steps(text: &str) -> Vec<i64> {
    text.split(',')
        .filter(|part| !part.is_empty())
        .take(128)
        .filter_map(|part| part.trim().parse().ok())
        .collect()
}

/// gd-docs `level.md`: `1482 * check + (clicks + 3991) * (record + 8354)
/// + (seconds + 4085)^2 - 50028039`.
fn leaderboard_seed_valid(level: &Dict<'_>) -> Option<bool> {
    let seed = level.int("k87")?;
    let clicks = i128::from(level.int("k85").unwrap_or(0));
    let record = i128::from(level.int("k90").unwrap_or(0));
    let seconds = i128::from(level.int("k86").unwrap_or(0)) + 4085;
    let check = i128::from(level.flag("k89"));
    let expected =
        1482 * check + (clicks + 3991) * (record + 8354) + seconds * seconds - 50_028_039;
    Some(expected == i128::from(seed))
}
