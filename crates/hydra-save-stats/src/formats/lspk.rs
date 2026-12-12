//! Larian LSPK packages (`.pak`, and the `.lsv` saves of Baldur's Gate 3 and
//! Divinity: Original Sin 2).
//!
//! Layout from LSLib (github.com/Norbyte/lslib, MIT): `LSLib/LS/PackageFormat.cs`,
//! `PackageReader.cs`, `PackageWriter.cs` and `Enums/Compression.cs`. Versions
//! 15, 16 (Baldur's Gate 3 early access) and 18 (release) keep the header at
//! offset 0 and an LZ4-compressed file table; member data is stored raw or
//! compressed with zlib, LZ4 or zstd (low nibble of the entry flags).
//!
//! The header MD5 is the digest of every member's uncompressed bytes,
//! concatenated in the order the members sit in the file, with 1 added to each
//! digest byte (`ComputeArchiveHash`). Checked on real saves: the table order
//! does not work, the physical order does.

use std::io::Read;

use crate::bytes::{u16_le, u32_le, u64_le};
use crate::formats::{lz4, md5};

const MAGIC: &[u8; 4] = b"LSPK";
/// A save holds about a dozen members; game paks hold tens of thousands.
const MAX_ENTRIES: usize = 65_536;

#[derive(Debug, Clone)]
pub struct Package<'a> {
    pub version: u32,
    pub flags: u8,
    pub priority: u8,
    pub md5: [u8; 16],
    pub num_parts: u16,
    pub entries: Vec<Entry>,
    bytes: &'a [u8],
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub offset: u64,
    pub archive_part: u32,
    /// Low nibble: 0 none, 1 zlib, 2 LZ4, 3 zstd; high nibble: level.
    pub flags: u8,
    pub size_on_disk: u64,
    pub uncompressed_size: u64,
}

impl Entry {
    pub fn method(&self) -> u8 {
        self.flags & 0x0f
    }
}

pub fn parse(bytes: &[u8]) -> Option<Package<'_>> {
    if bytes.get(..4)? != MAGIC {
        return None;
    }
    let version = u32_le(bytes, 4)?;
    let (list_offset, flags, priority, md5_at, num_parts) = match version {
        15 => (u64_le(bytes, 8)?, *bytes.get(20)?, *bytes.get(21)?, 22, 1),
        16 | 18 => (
            u64_le(bytes, 8)?,
            *bytes.get(20)?,
            *bytes.get(21)?,
            22,
            u16_le(bytes, 38)?,
        ),
        _ => return None,
    };
    let md5: [u8; 16] = bytes.get(md5_at..md5_at + 16)?.try_into().ok()?;
    let list_offset = usize::try_from(list_offset).ok()?;
    let count = usize::try_from(u32_le(bytes, list_offset)?).ok()?;
    let compressed_len = usize::try_from(u32_le(bytes, list_offset + 4)?).ok()?;
    if count > MAX_ENTRIES {
        return None;
    }
    let entry_size = if version == 18 { 272 } else { 296 };
    let compressed = bytes.get(list_offset + 8..(list_offset + 8).checked_add(compressed_len)?)?;
    let table = lz4::decompress_block(compressed, count.checked_mul(entry_size)?)?;
    let mut entries = Vec::with_capacity(count);
    for raw in table.chunks_exact(entry_size) {
        let name_end = raw[..256].iter().position(|&b| b == 0).unwrap_or(256);
        let name = String::from_utf8_lossy(&raw[..256][..name_end]).into_owned();
        let entry = if version == 18 {
            Entry {
                name,
                offset: u64::from(u32_le(raw, 256)?) | (u64::from(u16_le(raw, 260)?) << 32),
                archive_part: u32::from(raw[262]),
                flags: raw[263],
                size_on_disk: u64::from(u32_le(raw, 264)?),
                uncompressed_size: u64::from(u32_le(raw, 268)?),
            }
        } else {
            Entry {
                name,
                offset: u64_le(raw, 256)?,
                size_on_disk: u64_le(raw, 264)?,
                uncompressed_size: u64_le(raw, 272)?,
                archive_part: u32_le(raw, 280)?,
                flags: u8::try_from(u32_le(raw, 284)? & 0xff).ok()?,
            }
        };
        entries.push(entry);
    }
    Some(Package {
        version,
        flags,
        priority,
        md5,
        num_parts,
        entries,
        bytes,
    })
}

impl<'a> Package<'a> {
    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
    }

    /// The member's stored bytes, or `None` when they live in another part file.
    pub fn raw(&self, entry: &Entry) -> Option<&'a [u8]> {
        if entry.archive_part != 0 {
            return None;
        }
        let start = usize::try_from(entry.offset).ok()?;
        let len = if entry.method() == 0 || entry.size_on_disk == 0 {
            entry.uncompressed_size.max(entry.size_on_disk)
        } else {
            entry.size_on_disk
        };
        self.bytes
            .get(start..start.checked_add(usize::try_from(len).ok()?)?)
    }

    /// The member's uncompressed bytes; `None` past `max_len` or on bad data.
    pub fn extract(&self, entry: &Entry, max_len: usize) -> Option<Vec<u8>> {
        let raw = self.raw(entry)?;
        let size = usize::try_from(entry.uncompressed_size).ok()?;
        if size > max_len {
            return None;
        }
        decompress(entry.method(), raw, size, false)
    }

    /// Recomputes the header MD5 from every member. `None` when a member
    /// cannot be read (another part file, bad data, over `max_len`).
    pub fn md5_matches(&self, max_len: usize) -> Option<bool> {
        let mut order: Vec<&Entry> = self.entries.iter().collect();
        order.sort_by_key(|entry| entry.offset);
        let mut hasher = md5::Hasher::default();
        for entry in order {
            hasher.update(&self.extract(entry, max_len)?);
        }
        let digest = hasher.finish().map(|byte| byte.wrapping_add(1));
        Some(digest == self.md5)
    }
}

/// Larian's shared decompressor: `method` is the low nibble of the flags;
/// `framed` picks the LZ4 frame format (LSF "chunked" sections) over a bare
/// block. The output must be exactly `size` bytes.
pub fn decompress(method: u8, raw: &[u8], size: usize, framed: bool) -> Option<Vec<u8>> {
    match method {
        0 => raw.get(..size).map(<[u8]>::to_vec),
        1 => miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(raw, size)
            .ok()
            .filter(|out| out.len() == size),
        2 if framed => lz4::decompress_frame(raw, size),
        2 => lz4::decompress_block(raw, size),
        3 => zstd(raw, size),
        _ => None,
    }
}

fn zstd(raw: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut source = raw;
    // The window never needs to exceed the output; this caps the allocation a
    // hostile header could ask for.
    let window = u64::try_from(size).ok()?.max(1 << 20);
    let decoder =
        ruzstd::decoding::StreamingDecoder::new_with_max_window_size(&mut source, window).ok()?;
    let mut out = Vec::with_capacity(size);
    decoder
        .take(u64::try_from(size).ok()?.checked_add(1)?)
        .read_to_end(&mut out)
        .ok()?;
    (out.len() == size).then_some(out)
}
