//! `settings.jkr`: game-wide state shared by the three profiles. Sound,
//! graphics, window and display settings are left out: they describe the
//! machine, not play.

use serde::Serialize;

use super::{AchievementRef, Source, finite, int, refs, tables, text, true_keys};
use crate::formats::lua_table::Table;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(flatten)]
    pub source: Source,
    /// `version`, like `1.0.1o-FULL`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub game_version: Option<String>,
    /// `profile`: the profile slot in use.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 3)))]
    pub active_profile: Option<i64>,
    /// `language`, like `en-us` or `pt_BR`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub language: Option<String>,
    /// `ACHIEVEMENTS_EARNED`: the game's own record of achievements earned
    /// on this machine (`ante_up` ...). Nothing is recorded while an Unlock
    /// All profile is in use.
    #[cfg_attr(feature = "schemas", schemars(length(max = 31)))]
    pub achievements_earned: Vec<AchievementRef>,
    /// Ids in `achievementsEarned` the vanilla game does not have.
    #[cfg_attr(feature = "schemas", schemars(range(max = 256)))]
    pub unknown_achievements: u64,
    /// `tutorial_complete`.
    pub tutorial_complete: bool,
    /// `GAMESPEED`: 0.5, 1, 2 or 4.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.5, max = 4)))]
    pub game_speed: Option<f64>,
    /// `DEMO.total_uptime`: seconds of the last session. The full game
    /// resets it at every launch, so it is not lifetime play time.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub session_uptime_seconds: Option<i64>,
}

pub fn read(source: Source, table: &Table) -> Settings {
    let mut achievements_earned = true_keys(table.table("ACHIEVEMENTS_EARNED"), 256);
    achievements_earned.sort();
    let unknown_achievements = achievements_earned
        .iter()
        .filter(|id| tables::achievement_name(id).is_none())
        .count() as u64;
    Settings {
        source,
        game_version: text(table, "version"),
        active_profile: int(table, "profile"),
        language: text(table, "language"),
        achievements_earned: refs(achievements_earned, AchievementRef::new),
        unknown_achievements,
        tutorial_complete: table.bool("tutorial_complete").unwrap_or(false),
        game_speed: finite(table, "GAMESPEED"),
        session_uptime_seconds: table
            .table("DEMO")
            .and_then(|demo| finite(demo, "total_uptime"))
            .map(|seconds| seconds.floor() as i64),
    }
}
