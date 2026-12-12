//! The `SNFHFZLC` outer file: a chunk table, then raw LZ4 blocks that each
//! decode on their own (no shared dictionary), so the payload can be decoded
//! one chunk at a time.
//!
//! ```text
//! 0   "SNFHFZLC"
//! 8   u32 chunk count
//! 12  u32 data start (3084 on every save seen)
//! 16  count x { u32 compressed size, u32 decompressed size, u32 end offset }
//!     raw LZ4 blocks from `data start`, in table order
//! ```
//!
//! Offsets stored inside the payload are file offsets that count the
//! container header, so `base` (the data start) is kept next to the bytes.

use crate::bytes::u32_le;
use crate::formats::lz4;

const MAGIC: &[u8; 8] = b"SNFHFZLC";
/// Healthy saves have 1-18 chunks of 1 MiB; a damaged 5.0.0c save had 266.
const MAX_CHUNKS: usize = 4096;
/// The largest payload seen is about 14 MiB; anything far past it is hostile.
const MAX_PAYLOAD: usize = 160 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
struct Chunk {
    file_start: usize,
    file_end: usize,
    start: usize,
    end: usize,
}

/// The decoded payload, possibly with chunks left undecoded (zero bytes).
pub struct Payload<'f> {
    file: &'f [u8],
    chunks: Vec<Chunk>,
    present: Vec<bool>,
    pub bytes: Vec<u8>,
    /// File offset of the first chunk; payload offsets are file offsets.
    pub base: usize,
    pub chunk_count: usize,
    /// Every chunk decoded so far gave exactly its declared size.
    pub chunks_ok: bool,
    /// The chunk table's end offsets equal the running file offset (except
    /// the last, which is 0 or stale) and the chunks end at the file end.
    pub end_offsets_consistent: bool,
}

impl<'f> Payload<'f> {
    pub fn open(file: &'f [u8]) -> Option<Self> {
        if file.get(..8)? != MAGIC {
            return None;
        }
        let count = usize::try_from(u32_le(file, 8)?).ok()?;
        let base = usize::try_from(u32_le(file, 12)?).ok()?;
        if count == 0 || count > MAX_CHUNKS || base > file.len() {
            return None;
        }
        let mut chunks = Vec::with_capacity(count);
        let (mut file_at, mut at) = (base, 0usize);
        let mut end_offsets_consistent = true;
        for index in 0..count {
            let record = 16 + index * 12;
            let compressed = usize::try_from(u32_le(file, record)?).ok()?;
            let decompressed = usize::try_from(u32_le(file, record + 4)?).ok()?;
            let end_offset = usize::try_from(u32_le(file, record + 8)?).ok()?;
            let file_end = file_at.checked_add(compressed)?;
            let end = at.checked_add(decompressed)?;
            // LZ4 expands at most 255 to 1, so the declared size is bounded
            // by the file as well as by the cap.
            if file_end > file.len() || end > MAX_PAYLOAD || end > file.len().saturating_mul(255) {
                return None;
            }
            // The last entry is 0 or stale on real saves; the others are exact.
            if end_offset != file_end && index + 1 != count {
                end_offsets_consistent = false;
            }
            chunks.push(Chunk {
                file_start: file_at,
                file_end,
                start: at,
                end,
            });
            file_at = file_end;
            at = end;
        }
        // The table must fit before the data it describes.
        if 16 + count * 12 > base {
            return None;
        }
        end_offsets_consistent &= file_at == file.len();
        Some(Self {
            file,
            present: vec![false; chunks.len()],
            bytes: vec![0; at],
            chunks,
            base,
            chunk_count: count,
            chunks_ok: true,
            end_offsets_consistent,
        })
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Decodes every chunk that overlaps `start..end`. False when one fails.
    pub fn ensure(&mut self, start: usize, end: usize) -> bool {
        let mut ok = true;
        for index in 0..self.chunks.len() {
            let Some(chunk) = self.chunks.get(index).copied() else {
                break;
            };
            if chunk.end <= start || chunk.start >= end {
                continue;
            }
            if self.present.get(index).copied().unwrap_or(true) {
                continue;
            }
            let decoded = self
                .file
                .get(chunk.file_start..chunk.file_end)
                .and_then(|src| lz4::decompress_block(src, chunk.end - chunk.start));
            match (decoded, self.bytes.get_mut(chunk.start..chunk.end)) {
                (Some(block), Some(target)) if block.len() == target.len() => {
                    target.copy_from_slice(&block);
                    if let Some(flag) = self.present.get_mut(index) {
                        *flag = true;
                    }
                }
                _ => {
                    self.chunks_ok = false;
                    ok = false;
                }
            }
        }
        ok
    }

    pub fn ensure_all(&mut self) -> bool {
        self.ensure(0, self.bytes.len())
    }

    /// Every byte of `start..end` comes from a decoded chunk.
    pub fn has(&self, start: usize, end: usize) -> bool {
        if start > end || end > self.bytes.len() {
            return false;
        }
        self.chunks
            .iter()
            .zip(&self.present)
            .filter(|(chunk, _)| chunk.end > start && chunk.start < end)
            .all(|(_, present)| *present)
    }

    /// File offset (as stored in the payload) to payload index.
    pub fn rel(&self, offset: u32) -> Option<usize> {
        usize::try_from(offset)
            .ok()?
            .checked_sub(self.base)
            .filter(|&at| at <= self.bytes.len())
    }
}
