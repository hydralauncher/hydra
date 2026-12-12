//! Achievement and stat files of Steam emulators used by cracked copies
//! (OnlineFix `Stats/Achievements.ini` and `Stats/Stats.ini`; RUNE
//! `achievements.ini` and `stats.ini`). Steam keeps these server-side for
//! real copies, so they only show up here. Other emulator files (file maps,
//! server lists, settings) hold names or addresses and are not read.

use std::collections::BTreeMap;

use super::doc::{Achievement, SteamEmulator, Tally};
use crate::SaveFile;

const MAX_INI_BYTES: u64 = 1 << 20;
const MAX_ENTRIES: usize = 256;
const UNLOCK_MIN: i64 = 1_612_224_000;
const UNLOCK_MAX: i64 = 4_102_444_800;

enum Kind {
    Achievements,
    Stats,
}

fn kind(file: &SaveFile) -> Option<Kind> {
    match file.relative_path.to_ascii_lowercase().as_str() {
        "stats/achievements.ini" | "achievements.ini" => Some(Kind::Achievements),
        "stats/stats.ini" | "stats.ini" => Some(Kind::Stats),
        _ => None,
    }
}

pub fn parse(files: &[SaveFile]) -> Option<SteamEmulator> {
    let mut emulator = SteamEmulator::default();
    for file in files {
        let Some(kind) = kind(file) else {
            continue;
        };
        if file.size > MAX_INI_BYTES || file.raw_path.to_ascii_lowercase().contains("irongate") {
            continue;
        }
        let Ok(bytes) = file.read() else {
            continue;
        };
        let sections = sections(&decode(&bytes));
        match kind {
            Kind::Achievements => achievements(&sections, &mut emulator.achievements),
            Kind::Stats => stats(&sections, &mut emulator.stats),
        }
        if emulator.files.len() < 8 {
            emulator.files.push(file.relative_path.clone());
        }
    }
    emulator.achievements.sort_by(|a, b| a.id.cmp(&b.id));
    emulator.achievements.dedup_by(|a, b| a.id == b.id);
    (!emulator.achievements.is_empty() || !emulator.stats.is_empty()).then_some(emulator)
}

/// UTF-8 or UTF-16 (with a byte order mark) text.
fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(crate::bytes::strip_bom(bytes)).into_owned(),
    }
}

fn utf16(bytes: &[u8], word: fn([u8; 2]) -> u16) -> String {
    let units = bytes.as_chunks::<2>().0.iter().map(|pair| word(*pair));
    char::decode_utf16(units)
        .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

type Sections = Vec<(String, Vec<(String, String)>)>;

fn sections(text: &str) -> Sections {
    let mut sections: Sections = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            if sections.len() >= MAX_ENTRIES * 2 {
                break;
            }
            sections.push((name.trim().to_owned(), Vec::new()));
        } else if let (Some((key, value)), Some((_, entries))) =
            (line.split_once('='), sections.last_mut())
            && entries.len() < MAX_ENTRIES
        {
            entries.push((key.trim().to_owned(), value.trim().to_owned()));
        }
    }
    sections
}

fn is_api_name(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// A section per achievement: `achieved=true`/`Achieved=1` and an unlock
/// time (`timestamp` or `UnlockTime`, Unix seconds).
fn achievements(sections: &Sections, out: &mut Vec<Achievement>) {
    for (id, entries) in sections {
        if !is_api_name(id) || id.eq_ignore_ascii_case("SteamAchievements") {
            continue;
        }
        let value = |name: &str| {
            entries
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.as_str())
        };
        let achieved = value("achieved").is_some_and(|flag| {
            flag.eq_ignore_ascii_case("true") || flag.parse::<i64>().is_ok_and(|n| n != 0)
        });
        if !achieved || out.len() >= MAX_ENTRIES {
            continue;
        }
        let unlocked_at = value("timestamp")
            .or_else(|| value("UnlockTime"))
            .and_then(|time| time.parse::<i64>().ok())
            .filter(|time| (UNLOCK_MIN..=UNLOCK_MAX).contains(time));
        out.push(Achievement {
            id: id.clone(),
            unlocked_at,
        });
    }
}

/// `[Stats]` or `[UserStats]`: `Name=value` per Steam stat.
fn stats(sections: &Sections, out: &mut BTreeMap<String, Tally>) {
    for (name, entries) in sections {
        if !name.eq_ignore_ascii_case("Stats") && !name.eq_ignore_ascii_case("UserStats") {
            continue;
        }
        for (key, value) in entries {
            let Ok(number) = value.parse::<f64>() else {
                continue;
            };
            if is_api_name(key) && number.is_finite() && out.len() < MAX_ENTRIES {
                out.insert(key.clone(), Tally(number));
            }
        }
    }
}
