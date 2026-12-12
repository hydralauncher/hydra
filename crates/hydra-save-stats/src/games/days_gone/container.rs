//! The compressed wrapper around Days Gone's world saves (`slotNN.sav`,
//! `autosaveNN.sav`, `checkpoint.sav`, ...): the magic `pmOc`, the
//! uncompressed size as a u32, then Unreal's `FArchive::SerializeCompressed`
//! layout:
//! - `PACKAGE_FILE_TAG` (0x9E2A83C1) and the chunk size (128 KiB), as i64s,
//! - the compressed and uncompressed totals, as i64s,
//! - one (compressed, uncompressed) i64 pair per chunk,
//! - then every chunk's compressed bytes.
//!
//! Every chunk in the corpus is an Oodle Kraken block (`8C 06`, or `CC 06`
//! for a block Oodle stored raw). Hydra does not ship an Oodle decoder, so the
//! save inside (a GVAS file with the whole world state) stays unread; this
//! only reads and checks the wrapper. The raw blocks in the corpus all hold
//! the save's PNG thumbnail.
//!
//! Sources (layout facts only, no code copied): Unreal Engine's
//! `FArchive::SerializeCompressed` as mirrored by CUE4Parse (Apache-2.0,
//! https://github.com/FabianFG/CUE4Parse); the Oodle block header bits (low
//! nibble 0xC, bit 6 stored raw, second byte the codec id with 6 = Kraken,
//! 10 = Mermaid/Selkie, 12 = Leviathan) from the header parser of ooz by
//! powzix (GPL-3.0, https://github.com/powzix/ooz), constants only.

use crate::bytes::{u32_le, u64_le};

const MAGIC: &[u8; 4] = b"pmOc";
const PACKAGE_FILE_TAG: u64 = 0x9E2A_83C1;
/// The fixed part before the chunk table.
const HEADER_BYTES: usize = 40;
/// A 1 GiB world save would be hostile; real ones unpack to 1-8 MiB.
const MAX_UNCOMPRESSED: u64 = 1 << 30;

pub struct Container {
    pub uncompressed_bytes: u64,
    pub compressed_bytes: u64,
    pub chunk_size: u64,
    pub chunks: u32,
    /// Chunks Oodle stored without compression.
    pub stored_chunks: u32,
    pub compression: &'static str,
    /// Tag, totals, chunk table and file length all agree.
    pub consistent: bool,
}

pub fn is_container(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

pub fn read(bytes: &[u8]) -> Option<Container> {
    if !is_container(bytes) {
        return None;
    }
    let outer_size = u64::from(u32_le(bytes, 4)?);
    let tag = u64_le(bytes, 8)?;
    let chunk_size = u64_le(bytes, 16)?;
    let compressed_total = u64_le(bytes, 24)?;
    let uncompressed_total = u64_le(bytes, 32)?;
    if chunk_size == 0 || uncompressed_total > MAX_UNCOMPRESSED {
        return None;
    }
    let chunk_count = uncompressed_total.div_ceil(chunk_size);
    let chunk_count = usize::try_from(chunk_count).ok()?;
    // Each table entry is 16 bytes; the table must fit in the file.
    if chunk_count > bytes.len().saturating_sub(HEADER_BYTES) / 16 {
        return None;
    }
    let mut table_ok = true;
    let (mut compressed_sum, mut uncompressed_sum) = (0u64, 0u64);
    let mut data = HEADER_BYTES.checked_add(chunk_count * 16)?;
    let mut compression = None;
    let mut stored_chunks = 0u32;
    for index in 0..chunk_count {
        let entry = HEADER_BYTES + index * 16;
        let compressed = u64_le(bytes, entry)?;
        let uncompressed = u64_le(bytes, entry + 8)?;
        let last = index + 1 == chunk_count;
        if uncompressed > chunk_size || (!last && uncompressed != chunk_size) {
            table_ok = false;
        }
        compressed_sum = compressed_sum.saturating_add(compressed);
        uncompressed_sum = uncompressed_sum.saturating_add(uncompressed);
        let codec = oodle_block(bytes, data);
        if codec.is_some_and(|(_, stored)| stored) {
            stored_chunks += 1;
        }
        compression.get_or_insert(match codec {
            Some((name, _)) => name,
            None if bytes.get(data) == Some(&0x78) => "zlib",
            None => "unknown",
        });
        data = data.saturating_add(usize::try_from(compressed).unwrap_or(usize::MAX));
    }
    let consistent = tag == PACKAGE_FILE_TAG
        && table_ok
        && outer_size == uncompressed_total
        && compressed_sum == compressed_total
        && uncompressed_sum == uncompressed_total
        && data == bytes.len();
    Some(Container {
        uncompressed_bytes: uncompressed_total,
        compressed_bytes: compressed_total,
        chunk_size,
        chunks: u32::try_from(chunk_count).ok()?,
        stored_chunks,
        compression: compression.unwrap_or("unknown"),
        consistent,
    })
}

/// The codec of an Oodle block header at `at`, and whether the block is
/// stored raw.
fn oodle_block(bytes: &[u8], at: usize) -> Option<(&'static str, bool)> {
    let first = *bytes.get(at)?;
    let second = *bytes.get(at.checked_add(1)?)?;
    // Low nibble 0xC is the magic; bits 4 and 5 are always clear.
    if first & 0x3f != 0x0c {
        return None;
    }
    let name = match second & 0x7f {
        6 => "oodle_kraken",
        10 => "oodle_mermaid",
        12 => "oodle_leviathan",
        _ => "oodle",
    };
    Some((name, first & 0x40 != 0))
}
