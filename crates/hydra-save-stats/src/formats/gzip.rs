//! Gzip members (RFC 1952), as .NET's `GZipStream` writes them: a header,
//! a raw deflate stream, then CRC-32 and size. Unity games often compress
//! save blobs this way (Valheim's minimap data and world database).

use miniz_oxide::inflate::decompress_to_vec_with_limit;

const FLAG_HCRC: u8 = 0x02;
const FLAG_EXTRA: u8 = 0x04;
const FLAG_NAME: u8 = 0x08;
const FLAG_COMMENT: u8 = 0x10;

/// Inflates one gzip member. `None` when the header is not gzip, the
/// deflate stream is broken, or the output would pass `limit` bytes.
pub fn decompress(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    let start = deflate_start(data)?;
    decompress_to_vec_with_limit(data.get(start..)?, limit).ok()
}

/// Offset of the deflate stream after the gzip header and its optional fields.
fn deflate_start(data: &[u8]) -> Option<usize> {
    if data.get(..3)? != [0x1f, 0x8b, 0x08] {
        return None;
    }
    let flags = *data.get(3)?;
    let mut at = 10usize;
    if flags & FLAG_EXTRA != 0 {
        let len = usize::from(crate::bytes::u16_le(data, at)?);
        at = at.checked_add(2)?.checked_add(len)?;
    }
    for flag in [FLAG_NAME, FLAG_COMMENT] {
        if flags & flag != 0 {
            let end = data.get(at..)?.iter().position(|&byte| byte == 0)?;
            at = at.checked_add(end)?.checked_add(1)?;
        }
    }
    if flags & FLAG_HCRC != 0 {
        at = at.checked_add(2)?;
    }
    (at <= data.len()).then_some(at)
}
