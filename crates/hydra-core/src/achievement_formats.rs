use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::achievement_files::Unlock;

pub const CRC32_PREFIX: &str = "crc32:";

pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_NEMIRTINGAS_ROWS: usize = 10_000;
const MAX_EXTERNAL_ID_LENGTH: usize = 512;

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

pub fn modified_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or_else(now_ms, |d| d.as_millis() as i64)
}

pub fn decode_text(bytes: &[u8]) -> String {
    let utf16 = |bytes: &[u8], big_endian: bool| {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| {
                if big_endian {
                    u16::from_be_bytes([pair[0], pair[1]])
                } else {
                    u16::from_le_bytes([pair[0], pair[1]])
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        return utf16(rest, false);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        return utf16(rest, true);
    }
    let odd_nuls = bytes.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
    if bytes.len() >= 4 && odd_nuls * 2 >= bytes.len() / 2 {
        return utf16(bytes, false);
    }
    let text = String::from_utf8_lossy(bytes).into_owned();
    match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    }
}

pub fn read_stable(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    let before = std::fs::symlink_metadata(path).ok()?;
    if !before.is_file() || before.len() > max_bytes {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let after = std::fs::metadata(path).ok()?;
    let unchanged = before.len() == after.len()
        && before.modified().ok() == after.modified().ok()
        && bytes.len() as u64 == after.len();
    unchanged.then_some(bytes)
}

fn truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes"
    )
}

fn epoch_ms(value: f64) -> i64 {
    if !value.is_finite() || value <= 0.0 {
        0
    } else if value < 10_000_000_000.0 {
        (value * 1000.0) as i64
    } else {
        value as i64
    }
}

pub fn process_sections(
    ini: &BTreeMap<String, BTreeMap<String, String>>,
    fallback_ms: i64,
) -> Vec<Unlock> {
    const ACHIEVED: [&str; 5] = ["achieved", "unlocked", "earned", "unlock", "haveachieved"];
    const TIME: [&str; 6] = [
        "unlocktime",
        "unlock_time",
        "earned_time",
        "timestamp",
        "time",
        "haveachievedtime",
    ];
    ini.iter()
        .filter(|(name, _)| !name.trim().is_empty())
        .filter_map(|(name, section)| {
            let lower: HashMap<String, &String> = section
                .iter()
                .map(|(k, v)| (k.to_ascii_lowercase(), v))
                .collect();
            let achieved = ACHIEVED
                .iter()
                .find_map(|k| lower.get(*k))
                .is_some_and(|v| truthy(v));
            if !achieved {
                return None;
            }
            let time = TIME
                .iter()
                .find_map(|k| lower.get(*k))
                .and_then(|v| v.trim().parse::<f64>().ok())
                .map(epoch_ms)
                .filter(|t| *t > 0)
                .unwrap_or(fallback_ms);
            Some(Unlock {
                name: name.clone(),
                unlock_time: time,
            })
        })
        .collect()
}

pub fn process_epic_ini_sections(
    ini: &BTreeMap<String, BTreeMap<String, String>>,
    fallback_ms: i64,
) -> Vec<Unlock> {
    let listed: Vec<Unlock> = ini
        .iter()
        .filter(|(section, _)| section.trim().eq_ignore_ascii_case("achievements"))
        .flat_map(|(_, entries)| entries.iter())
        .filter(|(_, value)| value.trim().eq_ignore_ascii_case("unlocked") || truthy(value))
        .map(|(name, _)| Unlock {
            name: name.clone(),
            unlock_time: fallback_ms,
        })
        .collect();
    if listed.is_empty() {
        process_sections(ini, fallback_ms)
    } else {
        listed
    }
}

const STATS_BIN_COUNT_BYTES: usize = 4;
const STATS_BIN_RECORD_BYTES: usize = 24;
const STATS_BIN_FIELD_BYTES: usize = 4;
const STATS_BIN_CRC_AT: usize = 0;
const STATS_BIN_TIME_AT: usize = 8;
const STATS_BIN_ACHIEVED_AT: usize = 20;
const STATS_BIN_ACHIEVED: i32 = 1;

fn stats_bin_field(record: &[u8], at: usize) -> Option<[u8; STATS_BIN_FIELD_BYTES]> {
    record.get(at..at + STATS_BIN_FIELD_BYTES)?.try_into().ok()
}

pub fn process_stats_bin(bytes: &[u8], modified: i64) -> Option<Vec<Unlock>> {
    let count = i32::from_le_bytes(stats_bin_field(bytes, 0)?);
    let body = &bytes[STATS_BIN_COUNT_BYTES..];
    if count < 0
        || !body.len().is_multiple_of(STATS_BIN_RECORD_BYTES)
        || body.len() / STATS_BIN_RECORD_BYTES != count as usize
    {
        return None;
    }
    Some(
        body.chunks_exact(STATS_BIN_RECORD_BYTES)
            .filter_map(|record| {
                let crc = u32::from_le_bytes(stats_bin_field(record, STATS_BIN_CRC_AT)?);
                let time = i32::from_le_bytes(stats_bin_field(record, STATS_BIN_TIME_AT)?);
                let achieved = i32::from_le_bytes(stats_bin_field(record, STATS_BIN_ACHIEVED_AT)?);
                (achieved == STATS_BIN_ACHIEVED).then(|| Unlock {
                    name: format!("{CRC32_PREFIX}{crc:08x}"),
                    unlock_time: if time > 0 {
                        epoch_ms(f64::from(time))
                    } else {
                        modified
                    },
                })
            })
            .collect(),
    )
}

pub fn split_trailing_number(name: &str) -> Option<(&str, u64)> {
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 || digits == name.len() {
        return None;
    }
    let (prefix, number) = name.split_at(name.len() - digits);
    Some((prefix, number.parse().ok()?))
}

pub fn crc32_name(name: &str) -> String {
    format!("{CRC32_PREFIX}{:08x}", crc32fast::hash(name.as_bytes()))
}

pub fn process_galaxy_json(value: &Value, fallback_ms: i64) -> Vec<Unlock> {
    let unlock = |name: &str, item: &Value| -> Option<Unlock> {
        let number = |keys: &[&str]| {
            keys.iter().find_map(|k| match item.get(*k)? {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => s.trim().parse().ok(),
                Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
                _ => None,
            })
        };
        let time = number(&[
            "unlock_time",
            "UnlockTime",
            "unlockTime",
            "earned_time",
            "timestamp",
            "time",
        ])
        .map(epoch_ms)
        .unwrap_or(0);
        let flagged = number(&["unlocked", "Unlocked", "achieved", "Achieved", "earned"])
            .is_some_and(|v| v == 1.0);
        (!name.trim().is_empty() && (flagged || time > 0)).then(|| Unlock {
            name: name.to_string(),
            unlock_time: if time > 0 { time } else { fallback_ms },
        })
    };
    match value {
        Value::Object(map) => map
            .iter()
            .filter_map(|(name, item)| unlock(name, item))
            .collect(),
        Value::Array(rows) => rows
            .iter()
            .filter_map(|item| {
                let name = ["name", "Name", "id", "AchievementId", "achievementId"]
                    .iter()
                    .find_map(|k| item.get(*k).and_then(Value::as_str))?;
                unlock(name, item)
            })
            .collect(),
        _ => Vec::new(),
    }
}

#[derive(Clone, Debug)]
enum Kv {
    Node(Vec<(String, Kv)>),
    Text(String),
    Int(i64),
    Float(f32),
}

struct KvReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl KvReader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.offset)?;
        self.offset += 1;
        Some(byte)
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let slice = self.bytes.get(self.offset..self.offset + N)?;
        self.offset += N;
        slice.try_into().ok()
    }

    fn string(&mut self) -> Option<String> {
        let rest = self.bytes.get(self.offset..)?;
        let end = rest.iter().position(|b| *b == 0)?;
        let text = String::from_utf8_lossy(&rest[..end]).into_owned();
        self.offset += end + 1;
        Some(text)
    }

    fn children(&mut self, depth: usize) -> Option<Vec<(String, Kv)>> {
        if depth > 64 {
            return None;
        }
        let mut children = Vec::new();
        loop {
            let kind = match self.byte() {
                Some(kind) => kind,
                None => return Some(children),
            };
            if kind == 0x08 || kind == 0x0b {
                return Some(children);
            }
            let key = self.string()?;
            let value = match kind {
                0x00 => Kv::Node(self.children(depth + 1)?),
                0x01 => Kv::Text(self.string()?),
                0x02 | 0x04 | 0x06 => Kv::Int(i64::from(i32::from_le_bytes(self.take()?))),
                0x03 => Kv::Float(f32::from_le_bytes(self.take()?)),
                0x07 | 0x0a => Kv::Int(i64::from_le_bytes(self.take()?)),
                _ => return None,
            };
            children.push((key, value));
        }
    }
}

fn parse_kv(bytes: &[u8]) -> Option<Kv> {
    let mut reader = KvReader { bytes, offset: 0 };
    Some(Kv::Node(reader.children(0)?))
}

impl Kv {
    fn child(&self, name: &str) -> Option<&Kv> {
        match self {
            Kv::Node(children) => children
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v),
            _ => None,
        }
    }

    fn int(&self) -> Option<i64> {
        match self {
            Kv::Int(n) => Some(*n),
            Kv::Float(f) => Some(f.to_bits() as i64),
            Kv::Text(t) => t.trim().parse().ok(),
            Kv::Node(_) => None,
        }
    }

    fn text(&self) -> Option<&str> {
        match self {
            Kv::Text(t) => Some(t),
            _ => None,
        }
    }

    fn walk<'a>(&'a self, key: &'a str, visit: &mut impl FnMut(&'a str, &'a Kv)) {
        visit(key, self);
        if let Kv::Node(children) = self {
            for (k, v) in children {
                v.walk(k, visit);
            }
        }
    }
}

struct UserStat {
    data: u32,
    times: HashMap<u32, i64>,
}

fn user_stats(root: &Kv) -> HashMap<u32, UserStat> {
    let mut stats = HashMap::new();
    root.walk("", &mut |key, node| {
        let (Ok(id), Some(data)) = (key.parse::<u32>(), node.child("data").and_then(Kv::int))
        else {
            return;
        };
        let times = ["AchievementTimes", "AchievementsTimes", "achievement_times"]
            .iter()
            .find_map(|name| node.child(name))
            .map(|times| match times {
                Kv::Node(children) => children
                    .iter()
                    .filter_map(|(bit, ts)| Some((bit.parse().ok()?, ts.int()?)))
                    .collect(),
                _ => HashMap::new(),
            })
            .unwrap_or_default();
        stats.insert(
            id,
            UserStat {
                data: data as u32,
                times,
            },
        );
    });
    stats
}

fn schema_bits(root: &Kv) -> Vec<(String, u32, u32)> {
    let mut found = Vec::new();
    root.walk("", &mut |key, node| {
        let (Ok(stat), Some(Kv::Node(bits))) = (key.parse::<u32>(), node.child("bits")) else {
            return;
        };
        for (bit_key, bit) in bits {
            let Some(name) = bit.child("name").and_then(Kv::text) else {
                continue;
            };
            let index = bit
                .child("bit")
                .and_then(Kv::int)
                .map(|b| b as u32)
                .or_else(|| bit_key.parse().ok());
            if let Some(index) = index.filter(|i| *i < 32) {
                found.push((name.to_string(), stat, index));
            }
        }
    });
    found
}

pub fn process_steam_stats(stats_path: &Path) -> Option<Vec<Unlock>> {
    let file_name = stats_path.file_name()?.to_string_lossy().into_owned();
    let app_id = file_name
        .strip_suffix(".bin")?
        .rsplit('_')
        .next()?
        .to_string();
    let schema_path = stats_path
        .parent()?
        .join(format!("UserGameStatsSchema_{app_id}.bin"));
    let schema = parse_kv(&std::fs::read(schema_path).ok()?)?;
    let user = parse_kv(&read_stable(stats_path, MAX_FILE_BYTES)?)?;
    let stats = user_stats(&user);
    Some(
        schema_bits(&schema)
            .into_iter()
            .filter_map(|(name, stat, bit)| {
                let stat = stats.get(&stat)?;
                ((stat.data >> bit) & 1 == 1).then(|| Unlock {
                    name,
                    unlock_time: stat
                        .times
                        .get(&bit)
                        .map(|t| epoch_ms(*t as f64))
                        .unwrap_or(0),
                })
            })
            .collect(),
    )
}

fn valid_external_id(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= MAX_EXTERNAL_ID_LENGTH
        && !value.chars().any(|c| (c as u32) < 32)
}

pub fn process_nemirtingas_epic(bytes: &[u8], now: i64) -> Option<Vec<Unlock>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let rows: Value = serde_json::from_str(text).ok()?;
    let rows = rows.as_array()?;
    if rows.len() > MAX_NEMIRTINGAS_ROWS {
        return None;
    }
    let mut seen = std::collections::HashSet::new();
    let mut unlocks = Vec::new();
    for row in rows {
        let row = row.as_object()?;
        let id = row.get("AchievementId")?.as_str()?;
        let seconds = row.get("UnlockTime")?.as_i64()?;
        if !valid_external_id(id) || !seen.insert(id.to_string()) || seconds < 0 {
            return None;
        }
        if seconds == 0 {
            continue;
        }
        let unlock_time = seconds.checked_mul(1000)?;
        if unlock_time > now {
            return None;
        }
        unlocks.push(Unlock {
            name: id.to_string(),
            unlock_time,
        });
    }
    Some(unlocks)
}
