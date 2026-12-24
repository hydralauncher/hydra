//! The `Intl.DateTimeFormat` output the leaderboards page shows, for UTC
//! dates: week ranges (`formatRange` with `{ day: "numeric", month: "short" }`),
//! month and weekday labels and the heatmap's cell dates. The patterns and
//! names come from ICU (data/intl-dates.json); Persian (`fa`) dates use the
//! Persian calendar.

use std::sync::OnceLock;

use chrono::{DateTime, Datelike};
use serde_json::Value;

static DATA: &str = include_str!("../data/intl-dates.json");

fn tables() -> &'static Value {
    static TABLES: OnceLock<Value> = OnceLock::new();
    TABLES.get_or_init(|| serde_json::from_str(DATA).unwrap_or_default())
}

/// The language's table: the exact code, then its base language, then `en`.
fn table(language: &str) -> &'static Value {
    let all = tables();
    let base = language.split(['-', '_']).next().unwrap_or("en");
    [language, base, "en"]
        .into_iter()
        .map(|code| &all[code])
        .find(|t| t.is_object())
        .unwrap_or(&Value::Null)
}

fn name(table: &Value, list: &str, index: usize) -> String {
    table[list][index].as_str().unwrap_or_default().to_string()
}

/// A calendar date: year, month (1-12), day (1-31), weekday (0 = Monday).
#[derive(Clone, Copy, Debug, PartialEq)]
struct CalendarDate {
    year: i64,
    month: usize,
    day: usize,
    weekday: usize,
}

fn gregorian(ms: i64) -> CalendarDate {
    let date = DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .date_naive();
    CalendarDate {
        year: date.year() as i64,
        month: date.month() as usize,
        day: date.day() as usize,
        weekday: date.weekday().num_days_from_monday() as usize,
    }
}

// jalaali-js (the algorithm ICU's Persian calendar agrees with for these years).
fn div(a: i64, b: i64) -> i64 {
    a / b
}

fn rem(a: i64, b: i64) -> i64 {
    a - (a / b) * b
}

const BREAKS: [i64; 20] = [
    -61, 9, 38, 199, 426, 686, 756, 818, 1111, 1181, 1210, 1635, 2060, 2097, 2192, 2262, 2324,
    2394, 2456, 3178,
];

/// (leap, gregorian year, March day of Farvardin 1) for a Persian year.
fn jal_cal(jy: i64) -> (i64, i64, i64) {
    let gy = jy + 621;
    let mut leap_j = -14;
    let mut jp = BREAKS[0];
    let mut jump = 0;
    for &jm in &BREAKS[1..] {
        jump = jm - jp;
        if jy < jm {
            break;
        }
        leap_j += div(jump, 33) * 8 + div(rem(jump, 33), 4);
        jp = jm;
    }
    let mut n = jy - jp;
    leap_j += div(n, 33) * 8 + div(rem(n, 33) + 3, 4);
    if rem(jump, 33) == 4 && jump - n == 4 {
        leap_j += 1;
    }
    let leap_g = div(gy, 4) - div((div(gy, 100) + 1) * 3, 4) - 150;
    let march = 20 + leap_j - leap_g;
    if jump - n < 6 {
        n = n - jump + div(jump + 4, 33) * 33;
    }
    let mut leap = rem(rem(n + 1, 33) - 1, 4);
    if leap == -1 {
        leap = 4;
    }
    (leap, gy, march)
}

/// Julian day number of a Gregorian date.
fn g2d(gy: i64, gm: i64, gd: i64) -> i64 {
    let d = div((gy + div(gm - 8, 6) + 100100) * 1461, 4) + div(153 * rem(gm + 9, 12) + 2, 5) + gd
        - 34840408;
    d - div(div(gy + 100100 + div(gm - 8, 6), 100) * 3, 4) + 752
}

fn persian(ms: i64) -> CalendarDate {
    let g = gregorian(ms);
    let jdn = g2d(g.year, g.month as i64, g.day as i64);
    let mut jy = g.year - 621;
    let (leap, _, march) = jal_cal(jy);
    let mut k = jdn - g2d(g.year, 3, march);
    let (month, day);
    if k >= 0 {
        if k <= 185 {
            month = 1 + div(k, 31);
            day = rem(k, 31) + 1;
            return CalendarDate {
                year: jy,
                month: month as usize,
                day: day as usize,
                weekday: g.weekday,
            };
        }
        k -= 186;
    } else {
        jy -= 1;
        k += 179;
        if leap == 1 {
            k += 1;
        }
    }
    month = 7 + div(k, 30);
    day = rem(k, 30) + 1;
    CalendarDate {
        year: jy,
        month: month as usize,
        day: day as usize,
        weekday: g.weekday,
    }
}

fn date_in(table: &Value, ms: i64) -> CalendarDate {
    if table["calendar"].as_str() == Some("persian") {
        persian(ms)
    } else {
        gregorian(ms)
    }
}

/// A number in the language's numerals (`digits`, e.g. "۰۱۲…" for fa).
fn digits(table: &Value, value: i64) -> String {
    let numerals: Vec<char> = table["digits"]
        .as_str()
        .unwrap_or("0123456789")
        .chars()
        .collect();
    value
        .to_string()
        .chars()
        .map(|c| {
            c.to_digit(10)
                .and_then(|d| numerals.get(d as usize).copied())
                .unwrap_or(c)
        })
        .collect()
}

fn fill(template: &str, values: &[(&str, String)]) -> String {
    let mut out = template.to_string();
    for (key, value) in values {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

/// `new Intl.DateTimeFormat(language, { day: "numeric", month: "short",
/// timeZone: "UTC" }).formatRange(start, end)`: "Nov 2 – 8".
pub fn week_range(language: &str, start_ms: i64, end_ms: i64) -> String {
    let table = table(language);
    let (a, b) = (date_in(table, start_ms), date_in(table, end_ms));
    let template = if a.year != b.year {
        "range_cross_year"
    } else if a.month != b.month {
        "range_cross"
    } else {
        "range_same"
    };
    let day = |d: usize| name(table, "range_days", d - 1);
    let month = |m: usize| name(table, "range_months", m - 1);
    fill(
        table[template].as_str().unwrap_or_default(),
        &[
            ("d1", day(a.day)),
            ("d2", day(b.day)),
            ("m1", month(a.month)),
            ("m2", month(b.month)),
            ("y1", digits(table, a.year)),
            ("y2", digits(table, b.year)),
        ],
    )
}

/// `{ month: "short", timeZone: "UTC" }`: "Nov".
pub fn month_short(language: &str, ms: i64) -> String {
    let table = table(language);
    name(table, "months", date_in(table, ms).month - 1)
}

/// `{ weekday: "short", timeZone: "UTC" }` for a weekday (0 = Monday): "Mon".
pub fn weekday_short(language: &str, weekday: usize) -> String {
    name(table(language), "weekdays", weekday.min(6))
}

/// `{ weekday: "short", day: "numeric", month: "short", timeZone: "UTC" }`:
/// "Sun, Nov 8".
pub fn day_label(language: &str, ms: i64) -> String {
    let table = table(language);
    let date = date_in(table, ms);
    fill(
        table["cell"].as_str().unwrap_or_default(),
        &[
            ("w", name(table, "cell_weekdays", date.weekday)),
            ("d", digits(table, date.day as i64)),
            ("m", name(table, "cell_months", date.month - 1)),
        ],
    )
}

/// Month and weekday names are lower case in some locales (pt-BR "nov."):
/// this upper-cases the first letter.
pub fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `{ weekday: "narrow" }` for a weekday (0 = Monday): "M".
pub fn weekday_narrow(language: &str, weekday: usize) -> String {
    name(table(language), "weekdays_narrow", weekday.min(6))
}

/// `{ weekday: "long" }` for a weekday (0 = Monday): "Monday".
pub fn weekday_long(language: &str, weekday: usize) -> String {
    name(table(language), "weekdays_long", weekday.min(6))
}

/// `{ hour: "2-digit", minute: "2-digit" }` for a wall-clock time:
/// "03:07 PM" (en), "15:07" (pt-BR).
pub fn hour_minute(language: &str, hour: u32, minute: u32) -> String {
    let table = table(language);
    let shown = match table["hour_cycle"].as_str().unwrap_or("h23") {
        "h12" => (hour + 11) % 12 + 1,
        "h11" => hour % 12,
        "h24" if hour == 0 => 24,
        _ => hour,
    };
    let pad = |n: u32| {
        let text = digits(table, n as i64);
        if n < 10 {
            format!("{}{text}", digits(table, 0))
        } else {
            text
        }
    };
    fill(
        table["hour_minute"].as_str().unwrap_or("{h}:{m}"),
        &[
            ("h", pad(shown)),
            ("m", pad(minute)),
            ("p", name(table, "day_periods", usize::from(hour >= 12))),
        ],
    )
}

/// `toLocaleDateString(language, { day: "numeric", month: "long", year:
/// "numeric", timeZone: "UTC" })`: "October 26, 2023".
pub fn date_long(language: &str, ms: i64) -> String {
    let table = table(language);
    let date = date_in(table, ms);
    fill(
        table["date_long"].as_str().unwrap_or("{m} {d}, {y}"),
        &[
            ("d", digits(table, date.day as i64)),
            ("m", name(table, "date_long_months", date.month - 1)),
            ("y", digits(table, date.year)),
        ],
    )
}

/// `new Intl.NumberFormat(language, { maximumFractionDigits: 0 }).format(n)`:
/// rounded half away from zero, grouped as the language groups (Big
/// Picture's numbers; [`crate::I18n::format_number`] keeps Intl's default
/// three fraction digits).
pub fn format_integer(language: &str, value: f64) -> String {
    if !value.is_finite() {
        return if value.is_nan() {
            "NaN".into()
        } else if value > 0.0 {
            "∞".into()
        } else {
            "-∞".into()
        };
    }
    let rounded = value.round();
    let locale = icu_locale_core::Locale::try_from_str(language)
        .or_else(|_| {
            icu_locale_core::Locale::try_from_str(language.split(['-', '_']).next().unwrap_or("en"))
        })
        .unwrap_or_else(|_| crate::locale("en"));
    match icu_decimal::DecimalFormatter::try_new(locale.into(), Default::default()) {
        Ok(formatter) => crate::format_decimal(&formatter, rounded),
        Err(_) => (rounded as i64).to_string(),
    }
}

static CURRENCIES: &str = include_str!("../data/intl-currencies.json");

fn currency_tables() -> &'static Value {
    static TABLES: OnceLock<Value> = OnceLock::new();
    TABLES.get_or_init(|| serde_json::from_str(CURRENCIES).unwrap_or_default())
}

/// `new Intl.NumberFormat(language, { style: "currency", currency })
/// .format(minor / 100)` for the currencies in data/intl-currencies.json, all
/// with two decimals: "R$ 80,54" (pt-BR), "2,99 €" (de), "$7.80" (en).
/// `None` for any other currency.
pub fn currency(language: &str, currency: &str, minor: i64) -> Option<String> {
    let all = currency_tables();
    let base = language.split(['-', '_']).next().unwrap_or("en");
    let template = [language, base, "en"]
        .into_iter()
        .find_map(|code| all[code][currency].as_str())?;
    let formatter =
        icu_decimal::DecimalFormatter::try_new(crate::locale(language).into(), Default::default())
            .or_else(|_| {
                icu_decimal::DecimalFormatter::try_new(
                    crate::locale("en").into(),
                    Default::default(),
                )
            })
            .ok()?;
    let mut amount = fixed_decimal::Decimal::from(minor);
    amount.multiply_pow10(-2);
    // "7.80", "46.00"
    amount.pad_end(-2);
    Some(fill(
        template,
        &[("n", formatter.format(&amount).to_string())],
    ))
}

/// `new Intl.RelativeTimeFormat(language, { numeric: "auto", style:
/// "short" }).format(value, unit)` for the past (`value` <= 0) in seconds,
/// minutes, hours or days: "now", "5 min. ago", "yesterday", "há 3 dias".
pub fn relative_short(language: &str, value: i64, unit: &str) -> String {
    let relative = &table(language)["relative_short"];
    if let Some(text) = relative["auto"][unit][value.to_string()].as_str() {
        return text.to_string();
    }
    let n = value.unsigned_abs() as f64;
    let rules = crate::plural_rules(language);
    let category = crate::category_name(crate::category(&rules, n));
    let templates = &relative[unit];
    let template = templates[category]
        .as_str()
        .or_else(|| templates["other"].as_str())
        .or_else(|| {
            templates
                .as_object()
                .and_then(|o| o.values().next())
                .and_then(Value::as_str)
        })
        .unwrap_or("{n}");
    let formatter =
        icu_decimal::DecimalFormatter::try_new(crate::locale(language).into(), Default::default())
            .or_else(|_| {
                icu_decimal::DecimalFormatter::try_new(
                    crate::locale("en").into(),
                    Default::default(),
                )
            });
    let number = match formatter {
        Ok(formatter) => crate::format_decimal(&formatter, n),
        Err(_) => (n as u64).to_string(),
    };
    fill(template, &[("n", number)])
}

static LOCALE_DATA: &str = include_str!("../data/intl-locale-dates.json");

fn locale_tables() -> &'static Value {
    static TABLES: OnceLock<Value> = OnceLock::new();
    TABLES.get_or_init(|| serde_json::from_str(LOCALE_DATA).unwrap_or_default())
}

/// The UI locale an OS locale picks: an exact match, else English /
/// Spanish / Portuguese / Chinese by region, else the language, else en-US.
pub fn ui_locale(os_locale: &str) -> String {
    let tables = locale_tables();
    let clean = os_locale
        .split(['.', '@'])
        .next()
        .unwrap_or_default()
        .replace('_', "-");
    if let Some(exact) = tables
        .as_object()
        .and_then(|o| o.keys().find(|k| k.eq_ignore_ascii_case(&clean)))
    {
        return exact.clone();
    }
    let mut subtags = clean.split('-');
    let language = subtags.next().unwrap_or_default().to_ascii_lowercase();
    let rest: Vec<String> = subtags.map(str::to_ascii_lowercase).collect();
    let script = rest.iter().find(|s| s.len() == 4).cloned();
    let region = rest
        .iter()
        .find(|s| s.len() == 2 || (s.len() == 3 && s.chars().all(|c| c.is_ascii_digit())))
        .cloned();
    let picked = match (language.as_str(), script.as_deref(), region.as_deref()) {
        ("en", _, None | Some("us")) => "en-US",
        ("en", _, _) => "en-GB",
        ("es", _, None | Some("es")) => "es",
        ("es", _, _) => "es-419",
        ("pt", _, Some("pt")) => "pt-PT",
        ("pt", _, _) => "pt-BR",
        ("zh", _, Some("hk" | "mo")) => "zh-HK",
        ("zh", Some("hant"), _) | ("zh", _, Some("tw")) => "zh-TW",
        ("zh", _, _) => "zh-CN",
        ("fr", _, Some("ca")) => "fr-CA",
        ("sr", Some("latn"), _) => "sr-Latn",
        ("no" | "nn", _, _) => "nb",
        ("tl", _, _) => "fil",
        ("iw", _, _) => "he",
        ("in", _, _) => "id",
        (other, _, _) => other,
    };
    if tables[picked].is_object() {
        picked.to_string()
    } else {
        "en-US".to_string()
    }
}

/// The local date in `ui_locale`'s numeric format ("11/3/2025"), with
/// `ui_locale` from [`ui_locale`]: `local_ms` is the instant shifted by the
/// local time zone's offset, so its UTC date is the local one.
pub fn date_numeric(ui_locale: &str, local_ms: i64) -> String {
    let tables = locale_tables();
    let table = if tables[ui_locale].is_object() {
        &tables[ui_locale]
    } else {
        &tables["en-US"]
    };
    let mut date = date_in(table, local_ms);
    if table["calendar"].as_str() == Some("buddhist") {
        date.year += 543;
    }
    let field = |value: usize, pad: &str| {
        let text = digits(table, value as i64);
        if table[pad].as_bool() == Some(true) && value < 10 {
            format!("{}{text}", digits(table, 0))
        } else {
            text
        }
    };
    fill(
        table["date_numeric"].as_str().unwrap_or("{m}/{d}/{y}"),
        &[
            ("d", field(date.day, "pad_day")),
            ("m", field(date.month, "pad_month")),
            ("y", digits(table, date.year)),
        ],
    )
}
