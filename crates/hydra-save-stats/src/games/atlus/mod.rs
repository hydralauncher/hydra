use std::cmp::Reverse;

use serde::Serialize;

use crate::SaveFile;
use document::{Document, MAX_SAVE_SETS, MAX_SLOTS};

pub mod document;
#[cfg(any(feature = "persona-5-royal", feature = "persona-3-reload"))]
pub mod persona;
#[cfg(any(feature = "persona-5-royal", feature = "persona-3-reload"))]
pub mod table;

#[cfg(any(feature = "persona-5-royal", feature = "persona-3-reload"))]
pub use table::Table;

pub const MAX_PATH_CHARS: usize = 256;
const MIN_ID_DIGITS: usize = 10;
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

pub fn lookup<'a>(table: &'a [(u16, &'a str)], id: u16) -> Option<&'a str> {
    table
        .binary_search_by_key(&id, |(key, _)| *key)
        .ok()
        .map(|index| table[index].1)
}

pub fn lookup_u8(table: &[(u16, u8)], id: u16) -> Option<u8> {
    table
        .binary_search_by_key(&id, |(key, _)| *key)
        .ok()
        .map(|index| table[index].1)
}

pub fn half_width(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(ch as u32 - 0xFEE0).unwrap_or(ch),
            '\u{3000}' | '\u{3006}' => ' ',
            _ => ch,
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

pub fn clean_text(bytes: &[u8], max_chars: usize) -> Option<String> {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let text = std::str::from_utf8(&bytes[..end]).ok()?;
    let text: String = half_width(text)
        .chars()
        .filter(|ch| !ch.is_control())
        .take(max_chars)
        .collect();
    let text = text.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

pub fn mask_ids(path: &str) -> String {
    let path: String = path
        .chars()
        .take(MAX_PATH_CHARS)
        .map(|ch| if ch == '\\' { '/' } else { ch })
        .collect();
    let mut out = String::with_capacity(path.len());
    let mut rest = path.as_str();
    while let Some(start) = rest.find(|ch: char| ch.is_ascii_digit()) {
        let (text, tail) = rest.split_at(start);
        let run = tail
            .find(|ch: char| !ch.is_ascii_digit())
            .unwrap_or(tail.len());
        let (number, after) = tail.split_at(run);
        out.push_str(text);
        out.push_str(if number.len() >= MIN_ID_DIGITS {
            "<id>"
        } else {
            number
        });
        rest = after;
    }
    out.push_str(rest);
    out
}

pub fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET_BASIS, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

pub fn strip_suffix_ci<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = text.len().checked_sub(suffix.len())?;
    let (head, tail) = (text.get(..cut)?, text.get(cut..)?);
    tail.eq_ignore_ascii_case(suffix).then_some(head)
}

pub fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let (head, tail) = (text.get(..prefix.len())?, text.get(prefix.len()..)?);
    head.eq_ignore_ascii_case(prefix).then_some(tail)
}

pub fn digits(text: &str, max_len: usize) -> Option<u32> {
    (!text.is_empty() && text.len() <= max_len && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

pub struct Budget(pub u64);

impl Budget {
    pub fn read(&mut self, file: &SaveFile, limit: u64) -> Option<Vec<u8>> {
        if file.size > limit || file.size > self.0 {
            return None;
        }
        let bytes = file.read_prefix(limit).ok()?;
        self.0 = self.0.saturating_sub(bytes.len() as u64);
        Some(bytes)
    }

    pub fn read_head(&mut self, file: &SaveFile, limit: u64) -> Option<Vec<u8>> {
        if file.size.min(limit) > self.0 {
            return None;
        }
        let bytes = file.read_prefix(limit).ok()?;
        self.0 = self.0.saturating_sub(bytes.len() as u64);
        Some(bytes)
    }
}

pub type FolderKey = (String, Option<String>, String);

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

pub fn folder_key(file: &SaveFile, dir: &str) -> FolderKey {
    (
        file.raw_path.clone(),
        file.store_user_id.clone(),
        dir.to_owned(),
    )
}

pub type Groups<K, T> = Vec<(FolderKey, Vec<(K, T)>)>;

pub fn add_slot<K: PartialEq, T>(groups: &mut Groups<K, T>, key: FolderKey, slot: K, value: T) {
    let at = match groups.iter().position(|(k, _)| *k == key) {
        Some(at) => at,
        None if groups.len() < MAX_SAVE_SETS => {
            groups.push((key, Vec::new()));
            groups.len() - 1
        }
        None => return,
    };
    let slots = &mut groups[at].1;
    if slots.len() < MAX_SLOTS && !slots.iter().any(|(k, _)| *k == slot) {
        slots.push((slot, value));
    }
}

pub fn is_new_set(seen: &mut Vec<u64>, prints: &[u64]) -> bool {
    if prints.iter().all(|print| seen.contains(print)) {
        return false;
    }
    seen.extend_from_slice(prints);
    true
}

pub fn newest_first<K: Ord>(count: usize, key: impl Fn(usize) -> K) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by_key(|&i| Reverse(key(i)));
    order
}

pub fn finish<S: Serialize>(mut sets: Vec<(S, usize, i64)>) -> Option<serde_json::Value> {
    if sets.is_empty() {
        return None;
    }
    sets.sort_by_key(|(_, slots, newest)| (Reverse(*slots), Reverse(*newest)));
    serde_json::to_value(Document {
        save_sets: sets.into_iter().map(|(set, _, _)| set).collect(),
    })
    .ok()
}

pub fn threshold_rank(points: u32, thresholds: &[u32]) -> u8 {
    thresholds.iter().filter(|&&t| points >= t).count().max(1) as u8
}

#[cfg(test)]
pub mod test_bytes {
    pub fn put(bytes: &mut Vec<u8>, at: usize, value: &[u8]) {
        if bytes.len() < at + value.len() {
            bytes.resize(at + value.len(), 0);
        }
        bytes[at..at + value.len()].copy_from_slice(value);
    }

    pub fn put_u16(bytes: &mut Vec<u8>, at: usize, value: u16) {
        put(bytes, at, &value.to_le_bytes());
    }

    pub fn put_u32(bytes: &mut Vec<u8>, at: usize, value: u32) {
        put(bytes, at, &value.to_le_bytes());
    }

    pub fn assert_cuts_never_parse(full: &[u8], first_valid: usize, parse: impl Fn(&[u8]) -> bool) {
        for cut in 0..first_valid.min(full.len()) {
            assert!(!parse(&full[..cut]), "cut at {cut} parsed");
        }
    }
}
