//! Big Picture's play time, number and date formats.
//!
//! The translated strings are the UI's (`tr("big_picture.<key>")` with the
//! count); this says which key and which count, and formats the numbers and
//! dates.
//!
//! The formatting itself is the shared one (`hydra_i18n::date`,
//! `hydra_i18n::intl`); what stays here is where Big Picture formats
//! differently from the main window:
//! - the play time has a seconds step and its own keys (the main window's
//!   starts at minutes);
//! - the date patterns treat every language that starts with "en" as
//!   English (the main window compares with "en" exactly, so "en-US" gets
//!   the day-first pattern there);
//! - relative dates know seven locales, every other language is English;
//! - numbers have no fraction digits.

pub use hydra_core::profile::MAX_MINUTES_TO_SHOW_IN_PLAYTIME;

/// The play time label's translation key and count.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayTimeLabel {
    /// "playtime_seconds" | "playtime_minutes" | "playtime_hours", in the
    /// `big_picture` namespace (plural forms `_one` / `_other`).
    pub key: &'static str,
    pub count: f64,
    /// The hours count formatted for the language (the `formattedCount`
    /// option; the shipped strings use `{{count}}`).
    pub formatted_count: Option<String>,
}

/// Rounds a count to a whole number (half up for positive values).
fn to_fixed_0(value: f64) -> f64 {
    value.round()
}

/// Seconds under a minute (at least 1), minutes under two hours, then
/// hours.
pub fn play_time_label(language: &str, seconds: f64) -> PlayTimeLabel {
    if seconds > 0.0 && seconds < 60.0 {
        return PlayTimeLabel {
            key: "playtime_seconds",
            count: seconds.round().max(1.0),
            formatted_count: None,
        };
    }
    let minutes = seconds / 60.0;
    if minutes < MAX_MINUTES_TO_SHOW_IN_PLAYTIME {
        return PlayTimeLabel {
            key: "playtime_minutes",
            count: to_fixed_0(minutes),
            formatted_count: None,
        };
    }
    let hours = to_fixed_0(minutes / 60.0);
    PlayTimeLabel {
        key: "playtime_hours",
        count: hours,
        formatted_count: Some(format_number(language, hours)),
    }
}

/// The number without fraction digits, in the language's format
/// (`hydra_i18n::intl::format_integer`).
pub fn format_number(language: &str, value: f64) -> String {
    hydra_i18n::intl::format_integer(language, value)
}

/// The language the shared date patterns read: they compare with "en"
/// exactly, while Big Picture treats every "en" language as English.
fn pattern_language(language: &str) -> &str {
    if language.starts_with("en") {
        "en"
    } else {
        language
    }
}

/// The locale relative distances are formatted in. Only Big Picture's seven
/// languages have one; every other language gets English.
pub fn date_locale(language: &str) -> &'static str {
    for (prefix, locale) in [
        ("ru", "ru"),
        ("pt", "pt-BR"),
        ("es", "es"),
        ("fr", "fr"),
        ("el", "el"),
        ("vi", "vi"),
    ] {
        if language.starts_with(prefix) {
            return locale;
        }
    }
    "en"
}

/// "MM-dd-yyyy" in English, "dd/MM/yyyy" otherwise; local time.
pub fn format_date(language: &str, date_ms: i64) -> String {
    hydra_i18n::date::format_date(pattern_language(language), date_ms)
}

pub fn format_date_time(language: &str, date_ms: i64) -> String {
    hydra_i18n::date::format_date_time(pattern_language(language), date_ms)
}

/// "h:mm a" in English, "HH:mm" otherwise.
pub fn format_time(language: &str, date_ms: i64) -> String {
    hydra_i18n::date::format_pattern(
        date_ms,
        if language.starts_with("en") {
            "h:mm a"
        } else {
            "HH:mm"
        },
    )
}

/// The distance between the two dates in [`date_locale`].
pub fn format_distance(language: &str, date_ms: i64, base_ms: i64, add_suffix: bool) -> String {
    hydra_i18n::date::format_distance(date_locale(language), date_ms, base_ms, add_suffix)
}

/// The distance from `now - millis` to `base`.
pub fn format_diff_in_millis(
    language: &str,
    millis: i64,
    base_ms: i64,
    now_ms: i64,
    add_suffix: bool,
) -> String {
    format_distance(language, now_ms - millis, base_ms, add_suffix)
}
