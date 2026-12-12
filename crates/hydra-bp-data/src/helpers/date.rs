//! Played time and relative dates.
//!
//! Relative dates print in the long style. The phrases come from
//! `data/relative-long.json`, exported from ICU (numbers, plural categories
//! and the phrases without a number included), for the app's languages.

use std::sync::OnceLock;

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use serde_json::Value;

/// "1 second played" up to "12 hours played" (English only). Zero shows
/// `zero_fallback` when given; under a second shows "1 second played".
pub fn format_played_time(milliseconds: Option<f64>, zero_fallback: Option<&str>) -> String {
    let safe = milliseconds.unwrap_or(0.0).max(0.0);
    if safe == 0.0
        && let Some(fallback) = zero_fallback.filter(|f| !f.is_empty())
    {
        return fallback.to_string();
    }
    let plural =
        |n: u64, one: &str, many: &str| format!("{n} {} played", if n == 1 { one } else { many });
    let total_seconds = (safe / 1000.0).floor() as u64;
    if total_seconds < 60 {
        return plural(total_seconds.max(1), "second", "seconds");
    }
    let total_minutes = total_seconds / 60;
    if total_minutes < 60 {
        return plural(total_minutes, "minute", "minutes");
    }
    plural(total_minutes / 60, "hour", "hours")
}

/// The value [`format_relative_date`] takes: a timestamp in milliseconds or
/// a string.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DateInput<'a> {
    Millis(f64),
    Text(&'a str),
}

/// "now", "5 minutes ago", "yesterday", "3 days ago", "last year" ... in
/// `locale` (default "en"). `None`, an unreadable date or an invalid
/// `now_ms` give `fallback` (default ""). A string without a zone counts as
/// UTC. A future date counts as now.
///
/// "yesterday" is checked against the real clock in the local time zone
/// (`now_ms` doesn't apply there).
pub fn format_relative_date(
    value: Option<DateInput>,
    locale: Option<&str>,
    fallback: Option<&str>,
    now_ms: f64,
) -> String {
    format_relative_date_with(value, locale, fallback, now_ms, is_yesterday)
}

fn format_relative_date_with(
    value: Option<DateInput>,
    locale: Option<&str>,
    fallback: Option<&str>,
    now_ms: f64,
    is_yesterday: impl Fn(f64) -> bool,
) -> String {
    let fallback = || fallback.unwrap_or_default().to_string();
    let Some(value) = value else {
        return fallback();
    };
    let date = match value {
        DateInput::Millis(ms) => Some(ms),
        DateInput::Text(text) => {
            let text = if is_iso_without_timezone(text) && !has_timezone_offset(text) {
                format!("{text}Z")
            } else {
                text.to_string()
            };
            parse_iso(&text)
        }
    };
    let Some(date) = date.filter(|d| d.is_finite()) else {
        return fallback();
    };
    if !now_ms.is_finite() {
        return fallback();
    }

    let table = RelativeTable::for_locale(locale.unwrap_or("en"));
    let diff_ms = (now_ms - date).max(0.0);
    let seconds = (diff_ms / 1000.0).floor() as u64;
    if seconds < 60 {
        return table.auto("second", 0);
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return table.past(minutes, "minute");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return table.past(hours, "hour");
    }
    if is_yesterday(date) {
        return table.auto("day", -1);
    }
    let days = hours / 24;
    if days < 30 {
        return table.past(days, "day");
    }
    let months = days / 30;
    if months < 12 {
        return table.past(months.max(1), "month");
    }
    let years = days / 365;
    if years == 1 {
        return table.auto("year", -1);
    }
    table.past(years, "year")
}

/// The local calendar day before today.
fn is_yesterday(date_ms: f64) -> bool {
    let Some(date) = Local.timestamp_millis_opt(date_ms as i64).single() else {
        return false;
    };
    let today = Local::now().date_naive();
    today.pred_opt() == Some(date.date_naive())
}

/// `^\d{4}-\d{2}-\d{2}(?:[T ][\d:.]+)?$`
fn is_iso_without_timezone(text: &str) -> bool {
    let bytes = text.as_bytes();
    let date_ok = bytes.len() >= 10
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == b'-'
        && bytes[8..10].iter().all(u8::is_ascii_digit);
    if !date_ok {
        return false;
    }
    match &bytes[10..] {
        [] => true,
        [b'T' | b' ', rest @ ..] => {
            !rest.is_empty()
                && rest
                    .iter()
                    .all(|b| b.is_ascii_digit() || *b == b':' || *b == b'.')
        }
        _ => false,
    }
}

/// `(?:Z|[+-]\d{2}:\d{2})$`, case-insensitive.
fn has_timezone_offset(text: &str) -> bool {
    if text.ends_with(['Z', 'z']) {
        return true;
    }
    let bytes = text.as_bytes();
    bytes.len() >= 6 && {
        let tail = &bytes[bytes.len() - 6..];
        matches!(tail[0], b'+' | b'-')
            && tail[1].is_ascii_digit()
            && tail[2].is_ascii_digit()
            && tail[3] == b':'
            && tail[4].is_ascii_digit()
            && tail[5].is_ascii_digit()
    }
}

/// Parses ISO 8601 calendar dates (`YYYY`, `YYYY-MM`, `YYYY-MM-DD`,
/// `YYYYMMDD`), an optional time after `T` or a space (`HH`, `HH:mm`,
/// `HH:mm:ss`, with or without colons, a `.` or `,` fraction on the last
/// part) and an optional zone (`Z`, `±HH`, `±HHmm`, `±HH:mm`). Without a
/// zone the time is local. Week and ordinal dates are not supported (none
/// reach Big Picture). `None` is an invalid date.
pub fn parse_iso(text: &str) -> Option<f64> {
    let (date_part, rest) = match text.find(['T', 't', ' ']) {
        Some(at) => (&text[..at], Some(&text[at + 1..])),
        None => {
            // "2024-01-02Z": the zone right after the date
            match text.find(['Z', 'z']) {
                Some(at) => (&text[..at], Some(&text[at..])),
                None => (text, None),
            }
        }
    };
    let date = parse_calendar_date(date_part)?;
    let (time, zone) = match rest {
        None => (NaiveTime::MIN, None),
        Some(rest) => {
            let zone_at = rest
                .char_indices()
                .find(|(i, c)| matches!(c, 'Z' | 'z') || (*i > 0 && matches!(c, '+' | '-')))
                .map(|(i, _)| i);
            let (time_text, zone_text) = match zone_at {
                Some(at) => (&rest[..at], Some(&rest[at..])),
                None => (rest, None),
            };
            let time = if time_text.is_empty() {
                NaiveTime::MIN
            } else {
                parse_time(time_text)?
            };
            let zone = match zone_text {
                Some(zone) => Some(parse_zone(zone)?),
                None => None,
            };
            (time, zone)
        }
    };
    let naive = NaiveDateTime::new(date, time);
    match zone {
        Some(offset_minutes) => {
            let utc = Utc.from_utc_datetime(&naive).timestamp_millis();
            Some((utc - offset_minutes * 60_000) as f64)
        }
        None => Local
            .from_local_datetime(&naive)
            .earliest()
            .map(|t| t.timestamp_millis() as f64),
    }
}

fn digits(text: &str) -> Option<u32> {
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

fn parse_calendar_date(text: &str) -> Option<NaiveDate> {
    let (year, month, day) = match text.len() {
        4 => (digits(text)?, 1, 1),
        7 if text.as_bytes()[4] == b'-' => (digits(&text[..4])?, digits(&text[5..])?, 1),
        8 => (
            digits(&text[..4])?,
            digits(&text[4..6])?,
            digits(&text[6..])?,
        ),
        10 if text.as_bytes()[4] == b'-' && text.as_bytes()[7] == b'-' => (
            digits(&text[..4])?,
            digits(&text[5..7])?,
            digits(&text[8..])?,
        ),
        _ => return None,
    };
    NaiveDate::from_ymd_opt(year as i32, month, day)
}

/// `HH[:mm[:ss]]` or `HH[mm[ss]]`, the last part with an optional fraction.
fn parse_time(text: &str) -> Option<NaiveTime> {
    let (whole, fraction) = match text.find(['.', ',']) {
        Some(at) => (&text[..at], Some(&text[at + 1..])),
        None => (text, None),
    };
    let parts: Vec<&str> = if whole.contains(':') {
        whole.split(':').collect()
    } else {
        whole
            .as_bytes()
            .chunks(2)
            .map(|c| std::str::from_utf8(c).unwrap_or(""))
            .collect()
    };
    if parts.is_empty() || parts.len() > 3 || parts.iter().any(|p| p.len() != 2) {
        return None;
    }
    let values: Vec<u32> = parts.iter().map(|p| digits(p)).collect::<Option<_>>()?;
    let fraction = match fraction {
        Some("") => 0.0,
        Some(f) => format!("0.{f}").parse::<f64>().ok()?,
        None => 0.0,
    };
    let mut seconds = f64::from(values[0]) * 3600.0;
    let unit = match values.len() {
        1 => 3600.0,
        2 => 60.0,
        _ => 1.0,
    };
    if let Some(minutes) = values.get(1) {
        seconds += f64::from(*minutes) * 60.0;
    }
    if let Some(secs) = values.get(2) {
        seconds += f64::from(*secs);
    }
    seconds += fraction * unit;
    // hours 0-24 (24 only as 24:00), minutes and seconds 0-59
    if values[0] > 24
        || values.get(1).is_some_and(|m| *m > 59)
        || values.get(2).is_some_and(|s| *s > 59)
        || (values[0] == 24 && seconds > 24.0 * 3600.0)
    {
        return None;
    }
    let millis = (seconds * 1000.0).round() as i64;
    let seconds_of_day = (millis / 1000).min(86_399) as u32;
    NaiveTime::from_num_seconds_from_midnight_opt(
        seconds_of_day,
        ((millis % 1000) as u32) * 1_000_000,
    )
}

/// The offset in minutes east of UTC.
fn parse_zone(text: &str) -> Option<i64> {
    if text.eq_ignore_ascii_case("z") {
        return Some(0);
    }
    let sign = match text.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let body = text[1..].replace(':', "");
    let (hours, minutes) = match body.len() {
        2 => (digits(&body)?, 0),
        4 => (digits(&body[..2])?, digits(&body[2..])?),
        _ => return None,
    };
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some(sign * i64::from(hours * 60 + minutes))
}

/// The local calendar date of a timestamp (for the page ports' own
/// day checks).
pub fn local_date(ms: f64) -> Option<(i32, u32, u32)> {
    let date = Local.timestamp_millis_opt(ms as i64).single()?.date_naive();
    Some((date.year(), date.month(), date.day()))
}

struct RelativeTable {
    entry: &'static Value,
}

fn relative_data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../../data/relative-long.json")).unwrap_or_default()
    })
}

impl RelativeTable {
    /// The exact language, else its base ("pt-PT" is its own; "es-419" is
    /// "es"), else English.
    fn for_locale(locale: &str) -> Self {
        let data = relative_data();
        let base = locale.split(['-', '_']).next().unwrap_or("en");
        let entry = data
            .get(locale)
            .or_else(|| data.get(base))
            .or_else(|| match base {
                "pt" => data.get("pt-BR"),
                _ => None,
            })
            .or_else(|| data.get("en"))
            .unwrap_or(&Value::Null);
        Self { entry }
    }

    /// The phrase without a number where there is one: "now", "yesterday",
    /// "last year".
    fn auto(&self, unit: &str, value: i64) -> String {
        self.entry["auto"][unit][value.to_string()]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| self.past(value.unsigned_abs(), unit))
    }

    /// `n` units ago, always with the number.
    fn past(&self, n: u64, unit: &str) -> String {
        let templates = &self.entry[unit];
        if let Some(exact) = templates[format!("={n}")].as_str() {
            return exact.to_string();
        }
        let category = self.plural_category(n);
        let template = templates[category]
            .as_str()
            .or_else(|| templates["other"].as_str())
            .unwrap_or("{n}");
        template.replace("{n}", &self.number(n))
    }

    fn plural_category(&self, n: u64) -> &'static str {
        let letters = self.entry["plural"].as_str().unwrap_or_default();
        let letter = (1..=999)
            .contains(&n)
            .then(|| letters.as_bytes().get(n as usize - 1).copied())
            .flatten()
            .unwrap_or(b'x');
        match letter {
            b'z' => "zero",
            b'o' => "one",
            b't' => "two",
            b'f' => "few",
            b'm' => "many",
            _ => "other",
        }
    }

    /// The number in the locale's numerals (the values here stay under
    /// 1000 but for years; no grouping).
    fn number(&self, n: u64) -> String {
        let numerals: Vec<char> = self.entry["digits"]
            .as_str()
            .unwrap_or("0123456789")
            .chars()
            .collect();
        n.to_string()
            .chars()
            .map(|c| {
                c.to_digit(10)
                    .and_then(|d| numerals.get(d as usize).copied())
                    .unwrap_or(c)
            })
            .collect()
    }
}
