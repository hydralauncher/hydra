pub mod counters;
pub mod document;
#[cfg(any(feature = "persona-5-royal", feature = "persona-3-reload"))]
pub mod persona;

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

pub fn threshold_rank(points: u32, thresholds: &[u32]) -> u8 {
    thresholds.iter().filter(|&&t| points >= t).count().max(1) as u8
}
