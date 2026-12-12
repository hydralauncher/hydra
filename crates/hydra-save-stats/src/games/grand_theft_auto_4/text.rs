//! Fixed-size ASCII strings. Only identifier-like text passes, so stray memory the game
//! writes into a buffer never reaches the document.

/// A GXT text key: 1-64 ASCII letters, digits or underscores.
pub fn gxt_key(bytes: &[u8]) -> Option<String> {
    (!bytes.is_empty()
        && bytes.len() <= 64
        && bytes
            .iter()
            .all(|&byte| byte.is_ascii_alphanumeric() || byte == b'_'))
    .then(|| String::from_utf8_lossy(bytes).into_owned())
}

/// A NUL-terminated name in a fixed buffer: printable ASCII up to the first NUL, trimmed.
pub fn ascii_name(buffer: &[u8]) -> Option<String> {
    let end = buffer
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(buffer.len());
    let text = buffer.get(..end)?;
    if text.is_empty() || !text.iter().all(|&byte| (0x20..0x7F).contains(&byte)) {
        return None;
    }
    let text = String::from_utf8_lossy(text).trim().to_owned();
    (!text.is_empty()).then_some(text)
}
