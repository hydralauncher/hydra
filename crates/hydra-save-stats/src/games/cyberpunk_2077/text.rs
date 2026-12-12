//! REDengine's packed integers and length-prefixed strings.

/// Packed int: the first byte holds the sign (0x80), a continue bit (0x40)
/// and 6 value bits; later bytes hold 7 value bits and a continue bit (0x80).
pub fn packed_int(bytes: &[u8], cursor: &mut usize) -> Option<i64> {
    let first = *bytes.get(*cursor)?;
    *cursor += 1;
    let mut value = i64::from(first & 0x3f);
    let mut shift = 6;
    let mut more = first & 0x40 != 0;
    while more {
        if shift > 34 {
            return None;
        }
        let byte = *bytes.get(*cursor)?;
        *cursor += 1;
        value |= i64::from(byte & 0x7f) << shift;
        shift += 7;
        more = byte & 0x80 != 0;
    }
    Some(if first & 0x80 != 0 { -value } else { value })
}

/// A string prefixed by a packed int: negative means that many UTF-8 bytes,
/// positive that many UTF-16 code units.
pub fn packed_string(bytes: &[u8], cursor: &mut usize, max_len: usize) -> Option<String> {
    let prefix = packed_int(bytes, cursor)?;
    let len = usize::try_from(prefix.unsigned_abs()).ok()?;
    if len > max_len {
        return None;
    }
    if prefix < 0 {
        let raw = bytes.get(*cursor..cursor.checked_add(len)?)?;
        *cursor += len;
        Some(String::from_utf8_lossy(raw).into_owned())
    } else {
        let raw = bytes.get(*cursor..cursor.checked_add(len.checked_mul(2)?)?)?;
        *cursor += len * 2;
        let units: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}
