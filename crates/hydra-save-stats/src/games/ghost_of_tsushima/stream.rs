//! Low-level reads shared by the Ghost of Tsushima sections: length-prefixed
//! strings, bounded counts, the engine's marker words and its name hash.

use crate::bytes::{Reader, find};

/// `0xBADBAD13` little-endian: the engine writes it between some sections.
pub const MARKER: [u8; 4] = [0x13, 0xad, 0xdb, 0xba];
/// `0xDEADFEED` little-endian: the last four bytes of a complete save.
pub const END_MARKER: [u8; 4] = [0xed, 0xfe, 0xad, 0xde];
/// Longest string the format uses is an item id of a few dozen bytes; anything
/// longer means the cursor is misaligned.
pub const MAX_STRING: usize = 256;

/// A `u32` length then that many bytes. Some strings count their NUL.
pub fn string<'a>(r: &mut Reader<'a>) -> Option<&'a [u8]> {
    let len = usize::try_from(r.u32()?).ok()?;
    if len > MAX_STRING {
        return None;
    }
    r.take(len)
}

/// The string as UTF-8 text without trailing NULs.
pub fn text(r: &mut Reader) -> Option<String> {
    let raw = string(r)?;
    let trimmed = trim_nul(raw);
    std::str::from_utf8(trimmed).ok().map(str::to_owned)
}

pub fn trim_nul(raw: &[u8]) -> &[u8] {
    let end = raw.iter().rposition(|&b| b != 0).map_or(0, |at| at + 1);
    raw.get(..end).unwrap_or(raw)
}

/// A `u32` element count that must fit in what is left, given the smallest
/// size one element can have. Stops hostile counts from driving long loops.
pub fn count(r: &mut Reader, min_element: usize) -> Option<usize> {
    let n = usize::try_from(r.u32()?).ok()?;
    let needed = n.checked_mul(min_element.max(1))?;
    (needed <= r.remaining()).then_some(n)
}

/// Every position of `needle` at or after `from`, capped so a file full of one
/// pattern cannot make the scan quadratic in output size.
pub fn find_all(haystack: &[u8], needle: &[u8], from: usize, cap: usize) -> Vec<usize> {
    let mut hits = Vec::new();
    let mut at = from;
    while hits.len() < cap {
        match find(haystack, needle, at) {
            Some(hit) => {
                hits.push(hit);
                at = hit + 1;
            }
            None => break,
        }
    }
    hits
}

/// The engine's 64-bit name hash: ASCII-lowercased bytes, `h = h * 101 + c`
/// from 0, wrapping. Stat, node and script-variable names are stored this
/// way; it reproduces the stat table's ids and node names such as `t_start`.
pub fn name_hash(name: &str) -> u64 {
    name.bytes().fold(0u64, |h, c| {
        h.wrapping_mul(101)
            .wrapping_add(u64::from(c.to_ascii_lowercase()))
    })
}

/// `CamelCase` or `Mixed_ids` to `snake_case` for stable enum-like ids.
pub fn snake(id: &str) -> String {
    let mut out = String::with_capacity(id.len() + 8);
    let mut prev_lower = false;
    for ch in id.chars() {
        if ch.is_ascii_uppercase() {
            if prev_lower {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower = false;
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        } else {
            if !out.ends_with('_') && !out.is_empty() {
                out.push('_');
            }
            prev_lower = false;
        }
    }
    out.trim_end_matches('_').to_owned()
}
