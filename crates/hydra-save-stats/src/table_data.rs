//! Lightweight parsers for static lookup tables embedded with `include_str!` /
//! `include_bytes!`. Keeping large generated name dictionaries out of `.rs`
//! source cuts `hydra-save-stats` compile time and `.rlib` size without
//! changing runtime output (each table parses lazily once via `OnceLock`,
//! slicing `&'static str` directly out of the binary's read-only data section).

#![allow(dead_code)]

pub(crate) fn lines(raw: &'static str) -> Vec<&'static str> {
    let raw = raw.strip_suffix('\n').unwrap_or(raw);
    let raw = raw.strip_suffix('\r').unwrap_or(raw);
    if raw.is_empty() {
        return Vec::new();
    }
    raw.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

pub(crate) fn str_pairs(raw: &'static str) -> Vec<(&'static str, &'static str)> {
    lines(raw)
        .into_iter()
        .filter_map(|line| line.split_once('\t'))
        .collect()
}

pub(crate) fn str_u16(raw: &'static str) -> Vec<(&'static str, u16)> {
    lines(raw)
        .into_iter()
        .filter_map(|line| {
            let (k, v) = line.split_once('\t')?;
            Some((k, v.parse().ok()?))
        })
        .collect()
}

pub(crate) fn u32_str(raw: &'static str) -> Vec<(u32, &'static str)> {
    lines(raw)
        .into_iter()
        .filter_map(|line| {
            let (k, v) = line.split_once('\t')?;
            Some((k.parse().ok()?, v))
        })
        .collect()
}

pub(crate) fn u32_str_str(raw: &'static str) -> Vec<(u32, &'static str, &'static str)> {
    lines(raw)
        .into_iter()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let k = parts.next()?.parse().ok()?;
            let a = parts.next()?;
            let b = parts.next()?;
            Some((k, a, b))
        })
        .collect()
}

pub(crate) fn u32_u32(raw: &'static str) -> Vec<(u32, u32)> {
    lines(raw)
        .into_iter()
        .filter_map(|line| {
            let (k, v) = line.split_once('\t')?;
            Some((k.parse().ok()?, v.parse().ok()?))
        })
        .collect()
}

pub(crate) fn u64_str(raw: &'static str) -> Vec<(u64, &'static str)> {
    lines(raw)
        .into_iter()
        .filter_map(|line| {
            let (k, v) = line.split_once('\t')?;
            Some((k.parse().ok()?, v))
        })
        .collect()
}

pub(crate) fn u64_le(bytes: &[u8]) -> Vec<u64> {
    bytes
        .chunks_exact(8)
        .map(|chunk| u64::from_le_bytes(chunk.try_into().unwrap()))
        .collect()
}

pub(crate) fn u32_le(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap()))
        .collect()
}

pub(crate) fn u16_le(bytes: &[u8]) -> Vec<u16> {
    bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes(chunk.try_into().unwrap()))
        .collect()
}

pub(crate) fn u128_le(bytes: &[u8]) -> Vec<u128> {
    bytes
        .chunks_exact(16)
        .map(|chunk| u128::from_le_bytes(chunk.try_into().unwrap()))
        .collect()
}

#[cfg(test)]
pub(crate) mod test_helpers {
    use super::lines;

    pub(crate) fn assert_all_lines_parsed<T>(raw: &'static str, parsed: &[T], expected: usize) {
        let raw_count = lines(raw).len();
        assert_eq!(
            parsed.len(),
            raw_count,
            "loader dropped {} of {} raw lines",
            raw_count.saturating_sub(parsed.len()),
            raw_count
        );
        assert_eq!(parsed.len(), expected);
    }

    pub(crate) fn assert_sorted_by_key<T, K: Ord>(rows: &[T], mut key: impl FnMut(&T) -> K) {
        assert!(rows.windows(2).all(|w| key(&w[0]) <= key(&w[1])));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_handles_crlf_and_trailing_newline() {
        assert_eq!(lines(""), Vec::<&str>::new());
        assert_eq!(lines("\n"), Vec::<&str>::new());
        assert_eq!(lines("\r\n"), Vec::<&str>::new());
        assert_eq!(lines("a\nb\n"), vec!["a", "b"]);
        assert_eq!(lines("a\r\nb\r\n"), vec!["a", "b"]);
        assert_eq!(lines("\na\n\nb\n"), vec!["", "a", "", "b"]);
    }
}
