//! The `DSAV` container around every slot file, read from its fixed 36-byte
//! header only:
//!
//! | Offset | Size | Field |
//! |---|---|---|
//! | 0 | 4 | `DSAV` |
//! | 4 | 4 | header size, 36 |
//! | 8 | 2 | `ESaveVersion` |
//! | 10 | 2 | `EGameVersion` |
//! | 12 | 4 | header variant, 2 |
//! | 16 | 4 | logical offset of the `NAME` table |
//! | 20 | 4 | logical offset of the `DWNT` section directory |
//! | 24 | 4 | logical end: 36 + the uncompressed payload length |
//! | 28 | 4 | byte length of the `CHNK` area |
//! | 32 | 4 | `DSAV` |
//!
//! Then the `CHNK` records (tag, stored length, raw length, then one Oodle
//! block of at most 128 KiB raw; every non-last chunk is full) and a footer:
//! `VASD`, the chunk count, one (stored, raw) length pair per chunk, `VASD`.
//! The file ends there. Logical offsets count as if the decompressed payload
//! followed the header.
//!
//! Every chunk of every corpus file is Oodle Kraken (`8C 06`). Hydra ships no
//! Kraken decoder, so the payload (quests, facts, journal, character,
//! inventory) stays unread. Without the body, the footer's length is still
//! known: one chunk per started 128 KiB of payload, so the header and the
//! file length check each other.
//!
//! Checked on 1,659 corpus files: every header, `CHNK` walk and footer
//! agrees with this layout, and no file has trailing bytes.

use crate::bytes::{u16_le, u32_le};

pub const HEADER_BYTES: usize = 36;
const MAGIC: &[u8; 4] = b"DSAV";
const HEADER_VARIANT: u32 = 2;
const CHUNK_RAW_BYTES: u64 = 128 * 1024;
/// A chunk record before its data: tag, stored length, raw length.
const CHUNK_RECORD_BYTES: u64 = 12;
/// The smallest Oodle block: its 2-byte header.
const MIN_BLOCK_BYTES: u64 = 2;
/// Real payloads are 0.15-2.1 MB; this much would be hostile.
const MAX_PAYLOAD_BYTES: u64 = 256 * 1024 * 1024;

pub struct Header {
    pub save_version: u16,
    pub game_version: u16,
    pub uncompressed_bytes: u32,
    /// Offsets in order, and chunk area and footer exactly fill the file.
    pub consistent: bool,
}

/// Reads the header of a slot file `file_size` bytes long. `None` when the
/// bytes are not a `DSAV` header.
pub fn read_header(bytes: &[u8], file_size: u64) -> Option<Header> {
    if bytes.get(..4)? != MAGIC || bytes.get(32..HEADER_BYTES)? != MAGIC {
        return None;
    }
    if u32_le(bytes, 4)? != HEADER_BYTES as u32 || u32_le(bytes, 12)? != HEADER_VARIANT {
        return None;
    }
    let save_version = u16_le(bytes, 8)?;
    let game_version = u16_le(bytes, 10)?;
    // `Invalid` is 0 in both enums, and both are Blueprint enums, so bytes.
    if !(1..=255).contains(&save_version) || !(1..=255).contains(&game_version) {
        return None;
    }
    let names = u64::from(u32_le(bytes, 16)?);
    let directory = u64::from(u32_le(bytes, 20)?);
    let end = u64::from(u32_le(bytes, 24)?);
    let chunk_area = u64::from(u32_le(bytes, 28)?);
    let header = HEADER_BYTES as u64;
    if end < header {
        return None;
    }
    let payload = end - header;
    if payload > MAX_PAYLOAD_BYTES {
        return None;
    }
    let chunks = payload.div_ceil(CHUNK_RAW_BYTES);
    // Footer: `VASD`, the count, a pair per chunk, `VASD`.
    let footer = 4 + 4 + 8 * chunks + 4;
    let consistent = header < names
        && names <= directory
        && directory < end
        && chunk_area >= chunks * (CHUNK_RECORD_BYTES + MIN_BLOCK_BYTES)
        && header + chunk_area + footer == file_size;
    Some(Header {
        save_version,
        game_version,
        uncompressed_bytes: u32::try_from(payload).ok()?,
        consistent,
    })
}
