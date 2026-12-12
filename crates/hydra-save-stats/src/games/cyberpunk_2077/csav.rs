//! The CSAV container of `sav.dat`.
//!
//! Layout (all little-endian):
//! - `VASC` magic, save version `u32`, game version `u32`, game definition path
//!   (packed-length string, empty in every save seen), packed time `u32`,
//!   packed date `u32`, archive version `u32`.
//! - `FZLC` chunk table: count `u32`, then `(offset, compressed size,
//!   decompressed size)` per chunk, zero padded to a fixed number of entries.
//! - Chunks: `4ZLX`, decompressed size `u32`, one LZ4 block.
//! - `EDON` node table: packed count, then per node a packed-length name and
//!   `next`, `child`, `offset`, `size` (`i32` each). Offsets are into the
//!   decompressed data, which starts at the first chunk's file offset.
//! - Footer: node table offset `i32`, `ENOD`.
//!
//! Every node's data starts with its own index as `i32`. There is no checksum
//! or signature anywhere in the file.
//!
//! Sources (facts only, no code copied): RED Modding wiki "Save file: .dat"
//! (no license stated), CyberCAT (MIT), WolvenKit `WolvenKit.RED4/Save` (GPL-3.0,
//! read for field order only).

use crate::bytes::{i32_le, u32_le};
use crate::formats::lz4;

use super::text::{packed_int, packed_string};

const MAGIC: &[u8] = b"VASC";
const CHUNK_TABLE: &[u8] = b"FZLC";
const CHUNK_MAGIC: &[u8] = b"4ZLX";
const NODE_TABLE: &[u8] = b"EDON";
const FOOTER: &[u8] = b"ENOD";
const MAX_CHUNKS: usize = 4096;
/// The game writes 256 KiB chunks; anything far larger is not a real save.
const MAX_CHUNK_LEN: usize = 4 * 1024 * 1024;
/// Saves are capped at 15 MB on disk (patch 2.3) and decompress to a few
/// times that; this bounds memory on a hostile file.
const MAX_DATA_LEN: usize = 192 * 1024 * 1024;
/// A node descriptor takes at least 17 bytes, which bounds the count by the
/// file size too.
const MAX_NODES: usize = 2_000_000;

#[derive(Debug, Clone)]
pub struct Header {
    pub save_version: u32,
    pub game_version: u32,
    pub game_definition: String,
    pub clock: u32,
    pub date: u32,
    pub archive_version: u32,
}

impl Header {
    /// The save's wall-clock time as the game wrote it (local time of the PC,
    /// no zone), read as if it were UTC.
    pub fn saved_at_ms(&self) -> Option<i64> {
        let year = i64::from(self.date >> 20);
        let month = i64::from((self.date >> 15) % 32 + 1);
        let day = i64::from((self.date >> 10) % 32 + 1);
        let hour = i64::from(self.clock >> 22);
        let minute = i64::from((self.clock >> 16) & 63);
        let second = i64::from((self.clock >> 10) & 63);
        let millis = i64::from(self.clock & 1023);
        if !(2000..=2200).contains(&year)
            || !(1..=12).contains(&month)
            || !(1..=31).contains(&day)
            || hour > 23
            || minute > 59
            || second > 60
            || millis > 999
        {
            return None;
        }
        Some(civil_to_unix_ms(
            year, month, day, hour, minute, second, millis,
        ))
    }
}

/// Days from the civil date (Howard Hinnant's algorithm).
pub fn civil_to_unix_ms(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    millis: i64,
) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    ((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000 + millis
}

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub next: i32,
    pub child: i32,
    /// Offset into the decompressed data.
    pub offset: usize,
    pub size: usize,
}

struct Chunk {
    offset: usize,
    compressed: usize,
    decompressed: usize,
    start: usize,
}

/// Structural checks; the format has no checksum, so these are what a
/// hand-built or truncated file would most likely fail.
#[derive(Debug, Clone, Default)]
pub struct Checks {
    pub chunks_contiguous: bool,
    pub node_table_exact: bool,
    pub nodes_in_bounds: bool,
    pub chunks_decoded: u32,
    pub bad_chunks: u32,
    pub nodes_read: u32,
    pub bad_node_ids: u32,
}

pub struct Container<'a> {
    raw: &'a [u8],
    pub header: Header,
    chunks: Vec<Chunk>,
    pub nodes: Vec<Node>,
    cache: Vec<Option<Vec<u8>>>,
    pub data_len: usize,
    pub checks: Checks,
}

impl<'a> Container<'a> {
    pub fn open(raw: &'a [u8]) -> Option<Self> {
        if raw.get(..4)? != MAGIC {
            return None;
        }
        let save_version = u32_le(raw, 4)?;
        let game_version = u32_le(raw, 8)?;
        let mut cursor = 12;
        let game_definition = packed_string(raw, &mut cursor, 1024)?;
        let clock = u32_le(raw, cursor)?;
        let date = u32_le(raw, cursor + 4)?;
        let archive_version = u32_le(raw, cursor + 8)?;
        cursor += 12;
        let header = Header {
            save_version,
            game_version,
            game_definition,
            clock,
            date,
            archive_version,
        };

        if raw.get(cursor..cursor + 4)? != CHUNK_TABLE {
            return None;
        }
        let count = usize::try_from(u32_le(raw, cursor + 4)?).ok()?;
        if count == 0 || count > MAX_CHUNKS {
            return None;
        }
        let mut chunks = Vec::with_capacity(count);
        let mut start = 0usize;
        for index in 0..count {
            let entry = cursor + 8 + index * 12;
            let chunk = Chunk {
                offset: usize::try_from(u32_le(raw, entry)?).ok()?,
                compressed: usize::try_from(u32_le(raw, entry + 4)?).ok()?,
                decompressed: usize::try_from(u32_le(raw, entry + 8)?).ok()?,
                start,
            };
            if chunk.decompressed > MAX_CHUNK_LEN
                || chunk.offset.checked_add(chunk.compressed)? > raw.len()
            {
                return None;
            }
            start = start.checked_add(chunk.decompressed)?;
            chunks.push(chunk);
        }
        if start > MAX_DATA_LEN {
            return None;
        }
        let data_base = chunks.first()?.offset;
        let chunks_contiguous = chunks
            .windows(2)
            .all(|pair| pair[0].offset + pair[0].compressed == pair[1].offset);

        let footer = raw.len().checked_sub(8)?;
        if raw.get(footer + 4..)? != FOOTER {
            return None;
        }
        let table = usize::try_from(i32_le(raw, footer)?).ok()?;
        if raw.get(table..table.checked_add(4)?)? != NODE_TABLE {
            return None;
        }
        let mut cursor = table + 4;
        let node_count = usize::try_from(packed_int(raw, &mut cursor)?).ok()?;
        if node_count > MAX_NODES || node_count > raw.len() / 17 {
            return None;
        }
        let mut nodes = Vec::with_capacity(node_count);
        let mut nodes_in_bounds = true;
        for _ in 0..node_count {
            let name = packed_string(raw, &mut cursor, 256)?;
            let next = i32_le(raw, cursor)?;
            let child = i32_le(raw, cursor + 4)?;
            let offset = usize::try_from(i32_le(raw, cursor + 8)?)
                .ok()?
                .checked_sub(data_base)?;
            let size = usize::try_from(i32_le(raw, cursor + 12)?).ok()?;
            cursor += 16;
            if offset.checked_add(size).is_none_or(|end| end > start) {
                nodes_in_bounds = false;
            }
            nodes.push(Node {
                name,
                next,
                child,
                offset,
                size,
            });
        }
        let node_table_exact = cursor == footer;

        let cache = (0..chunks.len()).map(|_| None).collect();
        Some(Self {
            raw,
            header,
            chunks,
            nodes,
            cache,
            data_len: start,
            checks: Checks {
                chunks_contiguous,
                node_table_exact,
                nodes_in_bounds,
                ..Checks::default()
            },
        })
    }

    pub fn compressed_len(&self) -> usize {
        self.raw.len()
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    fn chunk(&mut self, index: usize) -> Option<&[u8]> {
        if self.cache.get(index)?.is_none() {
            let chunk = self.chunks.get(index)?;
            let body = self
                .raw
                .get(chunk.offset..chunk.offset.checked_add(chunk.compressed)?)?;
            let data = if body.get(..4) == Some(CHUNK_MAGIC)
                && u32_le(body, 4).and_then(|len| usize::try_from(len).ok())
                    == Some(chunk.decompressed)
            {
                lz4::decompress_block(body.get(8..)?, chunk.decompressed)
            } else if chunk.compressed == chunk.decompressed {
                // A chunk the writer stored without compression.
                Some(body.to_vec())
            } else {
                None
            };
            match data {
                Some(data) => {
                    self.checks.chunks_decoded += 1;
                    *self.cache.get_mut(index)? = Some(data);
                }
                None => {
                    self.checks.bad_chunks += 1;
                    return None;
                }
            }
        }
        self.cache.get(index)?.as_deref()
    }

    /// `len` decompressed bytes starting at `start`.
    pub fn data(&mut self, start: usize, len: usize) -> Option<Vec<u8>> {
        let end = start.checked_add(len)?;
        if end > self.data_len {
            return None;
        }
        let mut out = Vec::with_capacity(len);
        let first = self
            .chunks
            .iter()
            .position(|chunk| start < chunk.start + chunk.decompressed)?;
        for index in first..self.chunks.len() {
            let (chunk_start, chunk_len) = {
                let chunk = self.chunks.get(index)?;
                (chunk.start, chunk.decompressed)
            };
            if chunk_start >= end {
                break;
            }
            let from = start.saturating_sub(chunk_start);
            let to = (end - chunk_start).min(chunk_len);
            let data = self.chunk(index)?;
            out.extend_from_slice(data.get(from..to)?);
        }
        (out.len() == len).then_some(out)
    }

    /// The node's bytes, its own id included. Checks the id against its index.
    pub fn node_data(&mut self, index: usize) -> Option<Vec<u8>> {
        let (offset, size) = {
            let node = self.nodes.get(index)?;
            (node.offset, node.size)
        };
        let data = self.data(offset, size)?;
        self.checks.nodes_read += 1;
        if i32_le(&data, 0).and_then(|id| usize::try_from(id).ok()) != Some(index) {
            self.checks.bad_node_ids += 1;
            return None;
        }
        Some(data)
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.name == name)
    }

    /// Direct children of a node, in order.
    pub fn children(&self, index: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut child = self.nodes.get(index).map_or(-1, |node| node.child);
        while let Ok(next) = usize::try_from(child) {
            if out.len() >= self.nodes.len() || next <= index {
                break;
            }
            out.push(next);
            child = self.nodes.get(next).map_or(-1, |node| node.next);
        }
        out
    }

    /// The root nodes, following `next` from the first node.
    pub fn roots(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let mut current = if self.nodes.is_empty() { -1 } else { 0 };
        while let Ok(index) = usize::try_from(current) {
            if out.len() >= self.nodes.len() || out.last().is_some_and(|&last| index <= last) {
                break;
            }
            out.push(index);
            current = self.nodes.get(index).map_or(-1, |node| node.next);
        }
        out
    }

    /// The first child of `parent` named `name`.
    pub fn child(&self, parent: usize, name: &str) -> Option<usize> {
        self.children(parent)
            .into_iter()
            .find(|&index| self.nodes.get(index).is_some_and(|node| node.name == name))
    }
}
