//! `achievements.dat`, written when the game runs without Steam achievements (non-Steam builds
//! and tModLoader): AES-128-CBC with key and IV both the ASCII bytes of `RELOGIC-TERRARIA`
//! around a BSON document `{ NAME: { "Conditions": { CONDITION: { "Completed": bool,
//! "Value"?: number } } } }` (`AchievementManager.Save`). The Steam build keeps
//! `achievements-steam.dat` instead, keyed by the account's SteamID, which is not read.

use serde::Serialize;
use serde_json::{Map, Value};

use crate::bytes::Reader;
use crate::formats::aes::Aes128Decryptor;

use super::net;

const KEY: [u8; 16] = *b"RELOGIC-TERRARIA";
const AES: Aes128Decryptor = Aes128Decryptor::new(&KEY);
pub const MAX_ACHIEVEMENT_BYTES: u64 = 1024 * 1024;
const MAX_DEPTH: usize = 8;
const MAX_ELEMENTS: usize = 20_000;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievements {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// Saved by tModLoader (its own folder).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tmodloader: bool,
    /// Achievements with every condition met; the game has 137 in 1.4.5.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 300)))]
    pub completed: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 300)))]
    pub list: Vec<Achievement>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    /// The game's internal achievement name, such as `TIMBER`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[A-Z0-9_]{1,64}$")))]
    pub name: String,
    pub completed: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub conditions_met: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub conditions: u32,
    /// Counter of a progress achievement (an int or float condition), when saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000_000)))]
    pub value: Option<f64>,
}

pub fn read(bytes: &[u8], file: String, modified: Option<i64>) -> Option<Achievements> {
    let (data, padding_valid) = net::decrypt(&AES, &KEY, bytes)?;
    if !padding_valid {
        return None;
    }
    let mut budget = MAX_ELEMENTS;
    let root = document(&mut Reader::new(&data), 0, &mut budget)?;
    let mut list = Vec::new();
    for (name, entry) in root {
        let valid_name = !name.is_empty()
            && name.len() <= 64
            && name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
        let conditions = entry.get("Conditions").and_then(Value::as_object);
        let (Some(conditions), true) = (conditions, valid_name) else {
            continue;
        };
        if conditions.is_empty() {
            continue;
        }
        let met = conditions
            .values()
            .filter(|c| c.get("Completed").and_then(Value::as_bool) == Some(true))
            .count();
        let value = conditions
            .values()
            .find_map(|c| c.get("Value").and_then(Value::as_f64))
            .filter(|v| v.is_finite());
        list.push(Achievement {
            name,
            completed: met == conditions.len(),
            conditions_met: met as u32,
            conditions: conditions.len() as u32,
            value,
        });
    }
    if list.is_empty() {
        return None;
    }
    Some(Achievements {
        file,
        file_modified_at_ms: modified,
        tmodloader: false,
        completed: list.iter().filter(|a| a.completed).count() as u32,
        list,
    })
}

/// One BSON document (spec bsonspec.org): i32 size, typed elements, then a zero byte.
fn document(r: &mut Reader, depth: usize, budget: &mut usize) -> Option<Map<String, Value>> {
    if depth > MAX_DEPTH {
        return None;
    }
    let start = r.pos();
    let size = usize::try_from(r.i32()?).ok().filter(|&n| n >= 5)?;
    let end = start.checked_add(size)?;
    let mut out = Map::new();
    loop {
        let kind = r.u8()?;
        if kind == 0 {
            break;
        }
        *budget = budget.checked_sub(1)?;
        let name = cstring(r)?;
        let value = match kind {
            0x01 => Value::from(r.f64()?),
            0x02 => {
                let len = usize::try_from(r.i32()?).ok().filter(|&n| n >= 1)?;
                let text = r.take(len)?;
                Value::from(String::from_utf8_lossy(text.get(..len - 1)?).into_owned())
            }
            0x03 => Value::Object(document(r, depth + 1, budget)?),
            0x04 => Value::Array(
                document(r, depth + 1, budget)?
                    .into_iter()
                    .map(|(_, v)| v)
                    .collect(),
            ),
            0x05 => {
                let len = usize::try_from(r.i32()?).ok()?;
                r.skip(1 + len)?;
                Value::Null
            }
            0x07 => {
                r.skip(12)?;
                Value::Null
            }
            0x08 => Value::from(r.u8()? != 0),
            0x09 | 0x11 | 0x12 => Value::from(r.i64()?),
            0x0a => Value::Null,
            0x10 => Value::from(r.i32()?),
            _ => return None,
        };
        out.insert(name, value);
    }
    (r.pos() == end).then_some(out)
}

fn cstring(r: &mut Reader) -> Option<String> {
    let mut bytes = Vec::new();
    loop {
        let byte = r.u8()?;
        if byte == 0 {
            return Some(String::from_utf8_lossy(&bytes).into_owned());
        }
        if bytes.len() >= 256 {
            return None;
        }
        bytes.push(byte);
    }
}
