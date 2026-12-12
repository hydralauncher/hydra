//! BND4, the FromSoftware archive that holds `.sl2` saves (Dark Souls III,
//! Sekiro, Elden Ring). Header layout from JKAnderson/SoulsTemplates `BND4.bt`
//! (Apache-2.0): magic `BND4`, the entry count at 0x0C, the entry header size
//! at 0x20 and one header per entry from 0x40 holding a u64 size at +0x08, a
//! u32 offset at +0x10 and a u32 name offset at +0x14. Save entries are stored
//! uncompressed.

use crate::bytes::{u32_le, u64_le};

const MAGIC: &[u8] = b"BND4";
const COUNT_AT: usize = 0x0C;
const ENTRY_HEADER_SIZE_AT: usize = 0x20;
const ENTRIES_AT: usize = 0x40;
const ENTRY_SIZE_AT: usize = 0x08;
const ENTRY_OFFSET_AT: usize = 0x10;
/// Saves carry a dozen entries; more means this is not a save.
const MAX_ENTRIES: usize = 64;
const MD5_LEN: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub offset: usize,
    pub size: usize,
}

impl Entry {
    /// The entry's bytes, or `None` when the header points past the file.
    pub fn bytes(self, file: &[u8]) -> Option<&[u8]> {
        file.get(self.offset..self.offset.checked_add(self.size)?)
    }
}

/// Every entry header. `None` unless the magic, the entry count and the
/// header size look like a BND4; entries may still point past a truncated
/// file, which `Entry::bytes` reports.
pub fn entries(file: &[u8]) -> Option<Vec<Entry>> {
    if file.get(..MAGIC.len())? != MAGIC {
        return None;
    }
    let count = usize::try_from(u32_le(file, COUNT_AT)?).ok()?;
    let header_size = usize::try_from(u64_le(file, ENTRY_HEADER_SIZE_AT)?).ok()?;
    if count == 0 || count > MAX_ENTRIES || header_size < ENTRY_OFFSET_AT + 4 {
        return None;
    }
    (0..count)
        .map(|index| {
            // A hostile header size must not overflow the entry position.
            let at = index.checked_mul(header_size)?.checked_add(ENTRIES_AT)?;
            Some(Entry {
                size: usize::try_from(u64_le(file, at.checked_add(ENTRY_SIZE_AT)?)?).ok()?,
                offset: usize::try_from(u32_le(file, at.checked_add(ENTRY_OFFSET_AT)?)?).ok()?,
            })
        })
        .collect()
}

/// Splits an entry into its leading MD5 and the data it covers, and checks
/// the hash.
pub fn checked_payload(entry: &[u8]) -> Option<(&[u8], bool)> {
    let (stored, data) = entry.split_at_checked(MD5_LEN)?;
    Some((data, super::md5::digest(data) == stored))
}
