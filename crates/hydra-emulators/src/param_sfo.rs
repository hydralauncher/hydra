//! Values from a PARAM.SFO (PS3, PSP and PS4 games and saves): the `\0PSF`
//! header, the key and data tables, one 16-byte index entry per key (key
//! offset u16, format u16, used size u32, max size u32, data offset u32,
//! all little endian).
//!
//! `raw_value` gives a string value as stored (a PS4 CONTENT_ID such as
//! `UP9000-CUSA00552_00`); `value` gives it normalized as a serial
//! (`CUSA-00552`), which is what the LaunchBox lookup matches on.

use std::path::Path;

/// The header magic: `\0PSF`.
const MAGIC: u32 = 0x4653_5000;

fn le32(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn le16(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

/// The key's string, up to its first NUL and trimmed; None when the key is
/// missing, empty or runs past the data.
pub fn raw_value(data: &[u8], key: &str) -> Option<String> {
    if data.len() < 20 || le32(data, 0)? != MAGIC {
        return None;
    }
    let key_table = le32(data, 8)? as usize;
    let data_table = le32(data, 12)? as usize;
    let entries = le32(data, 16)? as usize;
    for i in 0..entries {
        let off = 20 + i * 16;
        if off + 16 > data.len() {
            break;
        }
        let key_offset = le16(data, off)? as usize;
        let used = le32(data, off + 4)? as usize;
        let data_offset = le32(data, off + 12)? as usize;
        let start = key_table + key_offset;
        if start > data.len() {
            continue;
        }
        let end = data[start..]
            .iter()
            .position(|&b| b == 0)
            .map_or(data.len(), |p| start + p);
        if &data[start..end] != key.as_bytes() {
            continue;
        }
        let value_start = data_table + data_offset;
        let value_end = value_start + used;
        if value_end > data.len() {
            return None;
        }
        let raw = &data[value_start..value_end];
        let raw = &raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())];
        // ASCII: one char per byte, the high bit unset
        let value: String = raw.iter().map(|&b| (b & 0x7f) as char).collect();
        let value = value.trim();
        return (!value.is_empty()).then(|| value.to_string());
    }
    None
}

/// The key's string normalized as a serial.
pub fn value(data: &[u8], key: &str) -> Option<String> {
    raw_value(data, key).map(|v| crate::sku::normalize(&v))
}

/// TITLE_ID, normalized.
pub fn title_id(data: &[u8]) -> Option<String> {
    value(data, "TITLE_ID")
}

/// A file's raw value, None when it can't be read.
pub fn read_raw_value(path: &Path, key: &str) -> Option<String> {
    raw_value(&std::fs::read(path).ok()?, key)
}

/// A file's normalized value, None when it can't be read.
pub fn read_value(path: &Path, key: &str) -> Option<String> {
    value(&std::fs::read(path).ok()?, key)
}
