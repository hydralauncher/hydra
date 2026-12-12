//! Chat timestamps and text helpers. A timestamp with an offset or `Z` is
//! absolute, a date-only one is UTC, and a date-time without an offset is
//! local time.

use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone, Utc};

/// `text` as a time in `tz`; None when it isn't one of those forms.
pub fn parse_in<Tz: TimeZone>(text: &str, tz: &Tz) -> Option<DateTime<Tz>> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(date) = DateTime::parse_from_rfc3339(text) {
        return Some(date.with_timezone(tz));
    }
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        let midnight = date.and_hms_opt(0, 0, 0)?;
        return Some(Utc.from_utc_datetime(&midnight).with_timezone(tz));
    }
    for format in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"] {
        if let Ok(local) = NaiveDateTime::parse_from_str(text, format) {
            return tz.from_local_datetime(&local).earliest();
        }
    }
    None
}

/// `text` as Unix milliseconds; None when it doesn't parse.
pub fn parse_ms(text: &str) -> Option<i64> {
    parse_in(text, &chrono::Local).map(|date| date.timestamp_millis())
}

/// Whether `a` is later than `b`; false when either doesn't parse.
pub(crate) fn is_after(a: &str, b: &str) -> bool {
    matches!((parse_ms(a), parse_ms(b)), (Some(a), Some(b)) if a > b)
}

/// Oldest first, for sorting; a time that doesn't parse compares equal.
pub(crate) fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    match (parse_ms(a), parse_ms(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => std::cmp::Ordering::Equal,
    }
}

/// Rounds to the nearest whole number; halves round up, toward +∞.
pub(crate) fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// The whitespace JavaScript's `\s` matches and its `trim` removes: the API
/// trims and counts messages that way.
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// Trims [`is_js_whitespace`] from both ends.
pub fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_whitespace)
}

/// Collapses each whitespace run to one space and trims both ends.
pub fn collapse_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_space = false;
    for c in text.chars() {
        if is_js_whitespace(c) {
            in_space = true;
            continue;
        }
        if in_space && !out.is_empty() {
            out.push(' ');
        }
        in_space = false;
        out.push(c);
    }
    out
}

/// The length in UTF-16 code units, as the API counts it.
pub fn js_length(text: &str) -> usize {
    text.encode_utf16().count()
}
