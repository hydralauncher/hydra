use crate::SaveFile;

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
    let mut out = String::with_capacity(path.len());
    let mut digits = String::new();
    let flush = |digits: &mut String, out: &mut String| {
        if digits.len() >= MIN_ID_DIGITS {
            out.push_str("<id>");
        } else {
            out.push_str(digits);
        }
        digits.clear();
    };
    for ch in path.chars().take(MAX_PATH_CHARS) {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else {
            flush(&mut digits, &mut out);
            out.push(if ch == '\\' { '/' } else { ch });
        }
    }
    flush(&mut digits, &mut out);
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

pub type FolderKey = (String, Option<String>);

pub fn folder_key(file: &SaveFile) -> FolderKey {
    (file.raw_path.clone(), file.store_user_id.clone())
}

pub fn threshold_rank(points: u32, thresholds: &[u32]) -> u8 {
    thresholds.iter().filter(|&&t| points >= t).count().max(1) as u8
}
