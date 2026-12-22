//! The files PS4 ports keep their trophies in (the `trophies` entry of
//! recompilation-meta.json), read as Hydra unlocks and rewritten without the
//! trophies of a reset.
//!
//! - `bitmask` (SpartanPort's trophies.dat): one bit per trophy in the
//!   first 16 bytes, no times (read as now).
//! - `id-time-lines` (Bloodborne, CTR): `<id> <unix seconds>` lines.
//! - `jsonl` (bbport): one `{ trophy_id, unlocked_at }` event per line.
//! - `earned-json` (inFAMOUS Second Son): `{ earned: [{ id, time }] }`.
//! - `log` (Shadow of the Colossus): `Runtime: trophy N unlocked` lines in
//!   the port's log (read by `recompilation_trophy_watcher`).
//!
//! The catalogue names a PS4 game's trophies by id ("0" is the platinum).

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use hydra_core::achievement_store::StoredUnlock;
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    /// "bitmask", "earned-json", "id-time-lines", "jsonl" or "log".
    pub kind: String,
    /// Per system (`win32` / `linux`); `{titleId}` is the chosen game's.
    #[serde(default)]
    pub path: HashMap<String, String>,
    /// The log's rotated copies, oldest last.
    #[serde(default)]
    pub history: Vec<String>,
    /// The port never unlocks the platinum: Hydra grants it once every
    /// other trophy is unlocked.
    #[serde(default)]
    pub grant_platinum: bool,
    /// Other files the port keeps its trophies in, cleared on a reset.
    #[serde(default)]
    pub reset_files: HashMap<String, Vec<String>>,
}

impl Source {
    pub fn path_template(&self) -> Option<&str> {
        self.path
            .get(crate::recompilation::platform_key())
            .map(String::as_str)
    }

    pub fn path_template_for(&self, slug: &str) -> Option<&str> {
        self.path
            .get(crate::recompilation_proton::port_platform(slug).key())
            .map(String::as_str)
    }
}

/// The port's trophy source, None without one.
pub fn source(slug: &str) -> Option<Source> {
    crate::recompilation::meta_json()
        .get(slug)?
        .get("trophies")
        .filter(|t| !t.is_null())
        .and_then(|t| serde_json::from_value(t.clone()).ok())
}

pub const PLATINUM_TROPHY: &str = "0";

const BITMASK_BYTES: usize = 16;

fn regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("trophy regex"))
}

fn id_time_line(line: &str) -> Option<(String, i64)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let caps = regex(&RE, r"^\s*(\d+)\s+(\d+)\s*$").captures(line)?;
    let id: u64 = caps[1].parse().ok()?;
    let seconds: i64 = caps[2].parse().ok()?;
    Some((id.to_string(), seconds.saturating_mul(1000)))
}

fn log_line_id(line: &str) -> Option<u64> {
    static RE: OnceLock<Regex> = OnceLock::new();
    regex(&RE, r"Runtime: trophy (\d+)(?: \(platinum\))? unlocked")
        .captures(line)?
        .get(1)?
        .as_str()
        .parse()
        .ok()
}

/// The unlocks in first-seen order, each with its earliest time.
#[derive(Default)]
struct Earliest(Vec<(String, i64)>);

impl Earliest {
    fn keep(&mut self, name: String, time: i64) {
        match self.0.iter_mut().find(|(n, _)| *n == name) {
            Some((_, known)) => *known = (*known).min(time),
            None => self.0.push((name, time)),
        }
    }

    fn into_unlocks(self) -> Vec<StoredUnlock> {
        self.0
            .into_iter()
            .map(|(name, time)| StoredUnlock::new(name, time))
            .collect()
    }
}

/// One bit per trophy in the first 16 bytes, timed `now`.
pub fn parse_bitmask(data: &[u8], now: i64) -> Vec<StoredUnlock> {
    let bytes = &data[..data.len().min(BITMASK_BYTES)];
    (0..bytes.len() * 8)
        .filter(|id| bytes[id >> 3] & (1 << (id & 7)) != 0)
        .map(|id| StoredUnlock::new(id.to_string(), now))
        .collect()
}

pub fn parse_id_time_lines(contents: &str) -> Vec<StoredUnlock> {
    let mut unlocks = Earliest::default();
    for (id, time) in contents.split('\n').filter_map(id_time_line) {
        unlocks.keep(id, time);
    }
    unlocks.into_unlocks()
}

/// The JSON value as an integer, when it is a whole number.
fn integer(value: &Value) -> Option<i64> {
    let number = value.as_f64()?;
    (number.fract() == 0.0 && number.is_finite()).then_some(number as i64)
}

/// The times the ports write, in milliseconds (ISO 8601 / RFC 3339; without
/// an offset, local time).
fn parse_date(text: &str) -> Option<i64> {
    use chrono::TimeZone;
    if let Ok(date) = chrono::DateTime::parse_from_rfc3339(text) {
        return Some(date.timestamp_millis());
    }
    for format in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(text, format) {
            return chrono::Local
                .from_local_datetime(&naive)
                .earliest()
                .map(|d| d.timestamp_millis());
        }
    }
    // a date alone is UTC midnight
    chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|d| d.and_utc().timestamp_millis())
}

/// Repeated events once, with the earliest date.
pub fn parse_json_lines(contents: &str) -> Vec<StoredUnlock> {
    let mut unlocks = Earliest::default();
    for line in contents.split('\n').filter(|l| !l.trim().is_empty()) {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let id = event.get("trophy_id").and_then(integer);
        let time = event.get("unlocked_at").and_then(|at| match at {
            Value::String(text) => parse_date(text),
            other => parse_date(&other.to_string()),
        });
        if let (Some(id), Some(time)) = (id, time) {
            unlocks.keep(id.to_string(), time);
        }
    }
    unlocks.into_unlocks()
}

/// The trophy ids the port logged, in order.
pub fn parse_log_lines(contents: &str) -> Vec<u64> {
    contents.split('\n').filter_map(log_line_id).collect()
}

/// No trophy unlocked.
pub fn empty_bitmask() -> Vec<u8> {
    vec![0; BITMASK_BYTES]
}

/// The log without its trophy lines; every other line stays as it was.
pub fn strip_log_lines(contents: &str) -> String {
    contents
        .split('\n')
        .filter(|line| log_line_id(line).is_none())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The unlocks the catalogue knows (any case).
pub fn keep_catalogue_trophies(
    unlocks: Vec<StoredUnlock>,
    catalogue_names: &[String],
) -> Vec<StoredUnlock> {
    let names: HashSet<String> = catalogue_names.iter().map(|n| n.to_uppercase()).collect();
    unlocks
        .into_iter()
        .filter(|u| names.contains(&u.name.to_uppercase()))
        .collect()
}

/// The platinum ("0") once every other catalogue trophy is unlocked, at the
/// latest unlock's time.
pub fn with_hydra_platinum(
    mut unlocks: Vec<StoredUnlock>,
    catalogue_names: &[String],
    already_unlocked: &[StoredUnlock],
) -> Vec<StoredUnlock> {
    if !catalogue_names.iter().any(|n| n == PLATINUM_TROPHY) {
        return unlocks;
    }
    let unlocked: HashSet<&str> = already_unlocked
        .iter()
        .chain(unlocks.iter())
        .map(|u| u.name.as_str())
        .collect();
    if unlocked.contains(PLATINUM_TROPHY) {
        return unlocks;
    }
    let others: Vec<&String> = catalogue_names
        .iter()
        .filter(|n| *n != PLATINUM_TROPHY)
        .collect();
    if others.is_empty() || !others.iter().all(|n| unlocked.contains(n.as_str())) {
        return unlocks;
    }
    let time = already_unlocked
        .iter()
        .chain(unlocks.iter())
        .map(|u| u.unlock_time)
        .max()
        .unwrap_or_default();
    unlocks.push(StoredUnlock::new(PLATINUM_TROPHY, time));
    unlocks
}

/// The ids trimmed and uppercased.
fn id_set<'a>(ids: impl IntoIterator<Item = &'a String>) -> HashSet<String> {
    ids.into_iter().map(|id| id.trim().to_uppercase()).collect()
}

/// These trophies' bits cleared, the length kept.
pub fn remove_from_bitmask(data: &[u8], ids: &[String]) -> Vec<u8> {
    let mut output = data.to_vec();
    for id in id_set(ids) {
        let Ok(bit) = id.parse::<usize>() else {
            continue;
        };
        if bit >= BITMASK_BYTES * 8 || bit >> 3 >= output.len() {
            continue;
        }
        output[bit >> 3] &= !(1 << (bit & 7));
    }
    output
}

pub fn remove_from_id_time_lines(contents: &str, ids: &[String]) -> String {
    let remove = id_set(ids);
    contents
        .split('\n')
        .filter(|line| {
            static RE: OnceLock<Regex> = OnceLock::new();
            match regex(&RE, r"^\s*(\d+)\s+(\d+)\s*$").captures(line) {
                Some(caps) => !remove.contains(&caps[1]),
                None => true,
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// An entry's trophy id as text (a whole number without a fraction,
/// "undefined" when missing), for the ids a reset compares.
fn js_string(value: Option<&Value>) -> String {
    match value {
        None => "undefined".into(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(n)) => match integer(&Value::Number(n.clone())) {
            Some(i) => i.to_string(),
            None => n.to_string(),
        },
        Some(other) => other.to_string(),
    }
}

/// The events of these trophies dropped.
pub fn remove_from_json_lines(contents: &str, ids: &[String]) -> String {
    let remove = id_set(ids);
    contents
        .split('\n')
        .filter(|line| {
            if line.trim().is_empty() {
                return true;
            }
            match serde_json::from_str::<Value>(line) {
                Ok(event) => !remove.contains(&js_string(event.get("trophy_id")).to_uppercase()),
                Err(_) => true,
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// One-id-per-line lists (bbport's unlocked.txt).
pub fn remove_from_id_lines(contents: &str, ids: &[String]) -> String {
    let remove = id_set(ids);
    contents
        .split('\n')
        .filter(|line| !remove.contains(&line.trim().to_uppercase()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `{ earned: [...] , ... }`, None otherwise.
fn parse_earned_ledger(contents: &str) -> Option<serde_json::Map<String, Value>> {
    match serde_json::from_str::<Value>(contents).ok()? {
        Value::Object(ledger) if ledger.get("earned").is_some_and(Value::is_array) => Some(ledger),
        _ => None,
    }
}

pub fn parse_earned_json(contents: &str) -> Vec<StoredUnlock> {
    let mut unlocks = Earliest::default();
    let ledger = parse_earned_ledger(contents);
    for entry in ledger
        .as_ref()
        .and_then(|l| l.get("earned"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = entry.get("id").and_then(integer);
        let time = entry.get("time").and_then(Value::as_f64);
        if let (Some(id), Some(time)) = (id, time) {
            unlocks.keep(id.to_string(), (time * 1000.0) as i64);
        }
    }
    unlocks.into_unlocks()
}

/// Rewritten (2-space JSON and a newline) only when an entry went.
pub fn remove_from_earned_json(contents: &str, ids: &[String]) -> String {
    let Some(mut ledger) = parse_earned_ledger(contents) else {
        return contents.to_string();
    };
    let remove = id_set(ids);
    let earned = ledger
        .get("earned")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let kept: Vec<Value> = earned
        .iter()
        .filter(|entry| !remove.contains(&js_string(entry.get("id")).to_uppercase()))
        .cloned()
        .collect();
    if kept.len() == earned.len() {
        return contents.to_string();
    }
    ledger.insert("earned".into(), Value::Array(kept));
    format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(ledger)).unwrap_or_default()
    )
}
