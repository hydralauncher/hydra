//! The `.meta` sidecar the game writes next to every slot file: a JSON
//! object `{"Meta": {...}}` with the `ESaveMetadataKey` names as keys,
//! pretty-printed with tabs and CRLF, UTF-8 without a BOM on every corpus
//! file. A BOM, UTF-16LE with a BOM and trailing NULs are accepted too.
//!
//! Keys on every one of the 520 corpus files: `Day`, `Quest` (a GUID, or
//! empty), `ActiveQuests` (always `Dawnwalker_main_s;
//! Dawnwalker_main_s_notpausable`), `Source` (the developer name of the quest
//! node that triggered the save, or empty), `SourceLocation` (numbers and a
//! bracketed area tag, or empty), `WasSavingLocked` (0 or 1), `PlayTime`,
//! `SaveName` (the file stem), `Date`, `Type`, `BuildVersion`, `GameVersion`,
//! `SaveVersion` and `TypeString`. Only the ones the document uses are read.

use serde_json::{Map, Value};

/// What a `.meta` file says about its save.
pub struct Meta {
    pub save_name: String,
    /// `ESaveType`: Manual 0, Auto 1, FinalAuto 2, ReturnToSafetyAuto 3,
    /// Debug 4, Quick 5.
    pub save_type: i64,
    pub save_version: i64,
    pub game_version: i64,
    pub saved_at_local_ms: i64,
    pub day: u32,
    pub play_time_seconds: u32,
    pub build_version: Option<u32>,
}

/// 100,000 hours.
const MAX_PLAY_SECONDS: i64 = 360_000_000;
const MAX_DAY: i64 = 999;

pub fn read(bytes: &[u8]) -> Option<Meta> {
    let text = decode(bytes)?;
    let root: Value =
        serde_json::from_str(text.trim_end_matches(['\0', ' ', '\t', '\r', '\n'])).ok()?;
    let meta = root.get("Meta")?.as_object()?;
    let save_type = int(meta, "Type")?;
    if let Some(name) = meta.get("TypeString")
        && name.as_str()? != type_name(save_type)?
    {
        return None;
    }
    let day = int(meta, "Day").filter(|day| (0..=MAX_DAY).contains(day))?;
    let play_time =
        int(meta, "PlayTime").filter(|seconds| (0..=MAX_PLAY_SECONDS).contains(seconds))?;
    let build_version = match meta.get("BuildVersion") {
        None => None,
        Some(value) => Some(
            value
                .as_i64()
                .filter(|build| (1..=99_999_999).contains(build))
                .and_then(|build| u32::try_from(build).ok())?,
        ),
    };
    Some(Meta {
        save_name: meta.get("SaveName")?.as_str()?.to_owned(),
        save_type,
        save_version: int(meta, "SaveVersion")?,
        game_version: int(meta, "GameVersion")?,
        saved_at_local_ms: date_ms(meta.get("Date")?.as_str()?)?,
        day: u32::try_from(day).ok()?,
        play_time_seconds: u32::try_from(play_time).ok()?,
        build_version,
    })
}

fn int(meta: &Map<String, Value>, key: &str) -> Option<i64> {
    meta.get(key)?.as_i64()
}

fn type_name(save_type: i64) -> Option<&'static str> {
    Some(match save_type {
        0 => "Manual",
        1 => "Auto",
        2 => "FinalAuto",
        3 => "ReturnToSafetyAuto",
        4 => "Debug",
        5 => "Quick",
        _ => return None,
    })
}

/// UTF-8 (with or without a BOM) or UTF-16LE with a BOM.
fn decode(bytes: &[u8]) -> Option<std::borrow::Cow<'_, str>> {
    if let Some(utf16) = bytes.strip_prefix(b"\xff\xfe") {
        // An odd last byte is dropped; the JSON then ends early and fails.
        let (pairs, _) = utf16.as_chunks::<2>();
        let units = pairs.iter().map(|pair| u16::from_le_bytes(*pair));
        let text: String = char::decode_utf16(units)
            .collect::<Result<String, _>>()
            .ok()?;
        return Some(text.into());
    }
    std::str::from_utf8(crate::bytes::strip_bom(bytes))
        .ok()
        .map(Into::into)
}

/// `FDateTime`'s default text form, `YYYY.MM.DD-hh.mm.ss`: its length, each
/// separator with its byte offset, and the byte span of each number.
const DATE_TEXT_LEN: usize = 19;
const DATE_SEPARATORS: [(usize, u8); 5] =
    [(4, b'.'), (7, b'.'), (10, b'-'), (13, b'.'), (16, b'.')];
const DATE_YEAR: (usize, usize) = (0, 4);
const DATE_MONTH: (usize, usize) = (5, 7);
const DATE_DAY: (usize, usize) = (8, 10);
const DATE_HOUR: (usize, usize) = (11, 13);
const DATE_MINUTE: (usize, usize) = (14, 16);
const DATE_SECOND: (usize, usize) = (17, 19);
/// Years a game-written save date can carry.
const DATE_YEARS: core::ops::RangeInclusive<i64> = 2000..=2200;
/// The year the millisecond clock counts from.
const EPOCH_YEAR: i64 = 1970;
const DAYS_PER_YEAR: i64 = 365;
/// Days in each month of a common year; February gains a day in leap years.
const DAYS_IN_MONTH: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
const FEBRUARY: i64 = 2;
/// Gregorian leap years: every 4th year, except centuries not divisible by 400.
const LEAP_CYCLE_YEARS: i64 = 4;
const CENTURY_YEARS: i64 = 100;
const LEAP_CENTURY_CYCLE_YEARS: i64 = 400;
const HOURS_PER_DAY: i64 = 24;
const MINUTES_PER_HOUR: i64 = 60;
const SECONDS_PER_MINUTE: i64 = 60;
const MS_PER_SECOND: i64 = 1000;

fn is_leap(year: i64) -> bool {
    year % LEAP_CYCLE_YEARS == 0
        && (year % CENTURY_YEARS != 0 || year % LEAP_CENTURY_CYCLE_YEARS == 0)
}

/// Leap years from year 1 up to, not including, `year` (positive).
fn leap_years_before(year: i64) -> i64 {
    let last = year - 1;
    last / LEAP_CYCLE_YEARS - last / CENTURY_YEARS + last / LEAP_CENTURY_CYCLE_YEARS
}

/// `FDateTime`'s default text form, `2026.09.20-21.14.03`, to milliseconds
/// since 1970 on the same (unzoned) clock.
fn date_ms(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != DATE_TEXT_LEN {
        return None;
    }
    if DATE_SEPARATORS.iter().any(|&(at, byte)| bytes[at] != byte) {
        return None;
    }
    let number = |(from, to): (usize, usize)| -> Option<i64> {
        let digits = text.get(from..to)?;
        if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok()
    };
    let (year, month, day) = (number(DATE_YEAR)?, number(DATE_MONTH)?, number(DATE_DAY)?);
    let (hour, minute, second) = (
        number(DATE_HOUR)?,
        number(DATE_MINUTE)?,
        number(DATE_SECOND)?,
    );
    let month_index = usize::try_from(month.checked_sub(1)?).ok()?;
    let leap_day = |m: i64| i64::from(m == FEBRUARY && is_leap(year));
    let month_days = DAYS_IN_MONTH.get(month_index)? + leap_day(month);
    let valid = DATE_YEARS.contains(&year)
        && (1..=month_days).contains(&day)
        && hour < HOURS_PER_DAY
        && minute < MINUTES_PER_HOUR
        && second < SECONDS_PER_MINUTE;
    if !valid {
        return None;
    }
    let days_before_month: i64 = (1..month)
        .zip(DAYS_IN_MONTH)
        .map(|(m, days)| days + leap_day(m))
        .sum();
    let days = (year - EPOCH_YEAR) * DAYS_PER_YEAR + leap_years_before(year)
        - leap_years_before(EPOCH_YEAR)
        + days_before_month
        + day
        - 1;
    let minutes = (days * HOURS_PER_DAY + hour) * MINUTES_PER_HOUR + minute;
    Some((minutes * SECONDS_PER_MINUTE + second) * MS_PER_SECOND)
}
