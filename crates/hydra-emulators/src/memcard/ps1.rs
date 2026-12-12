//! PS1 memory cards: the reader, the `.mcs` export and the writer.
//!
//! A PS1 card is a flat 128 KB image: 16 blocks of 8 KB, each 64 frames of
//! 128 bytes. Block 0 is the directory (frame 0 starts with "MC", frames
//! 1..15 describe the data blocks); blocks 1..15 hold the saves, a save
//! chaining across blocks. Container formats wrap the image behind a fixed
//! header (.vgs 64, .vmp 128, DexDrive .gme 3904 bytes).
//!
//! Directory entry (128 bytes): 0x00 u32 state (0x51 first / 0x52 middle /
//! 0x53 last in use, 0xA0.. free), 0x04 u32 size in bytes (first block),
//! 0x08 u16 link (next block - 1, 0xFFFF = last), 0x0A the 20-byte name,
//! 0x7F the XOR checksum of bytes 0x00..0x7E.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::{FormatState, js_trim, latin1, sanitize_file_name, save_sku};

pub const FRAME_BYTES: usize = 128;
pub const BLOCK_BYTES: usize = 8192;
pub const DATA_BLOCKS: usize = 15;
pub const CARD_BYTES: usize = BLOCK_BYTES * 16;
const FILENAME_OFFSET: usize = 0x0a;
const FILENAME_MAX: usize = 20;
const LINK_OFFSET: usize = 0x08;
const LINK_END: u16 = 0xffff;
const FREE_BLOCK_MASK: u32 = 0xf0;

const IN_USE_FIRST: u32 = 0x51;
const IN_USE_MIDDLE: u32 = 0x52;
const IN_USE_LAST: u32 = 0x53;
const FREE_FRESH: u32 = 0xa0;

const MAGIC: &[u8] = b"MC";
/// Raw (.mcd/.mcr/.mc) 0, .vgs 64, .vmp 128, DexDrive (.gme) 3904.
const HEADER_OFFSET_CANDIDATES: [usize; 4] = [0, 64, 128, 3904];

/// One save on the card (metadata only).
#[derive(Clone, Debug, PartialEq)]
pub struct Ps1Save {
    /// The on-card identifier, e.g. "BASCUS-94163DRAKAN".
    pub identifier: String,
    /// "SCUS-94163", or None when unrecognized.
    pub sku: Option<String>,
    pub first_block: usize,
    pub block_count: usize,
    pub size_bytes: u32,
}

/// A save's contents: the input of the `.mcs` writer.
#[derive(Clone, Debug, PartialEq)]
pub struct Ps1SaveContents {
    pub identifier: String,
    /// The first block's 128-byte directory frame, verbatim.
    pub header_frame: Vec<u8>,
    /// The data blocks in chain order, 8 KB each.
    pub blocks: Vec<Vec<u8>>,
}

#[derive(Clone, Debug)]
pub struct Ps1CardInfo {
    pub data_offset: usize,
    pub saves: Vec<Ps1Save>,
}

fn u16_at(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

fn u32_at(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

/// Where the raw image starts inside the file.
pub fn find_data_offset(buf: &[u8], file_size: usize) -> Option<usize> {
    HEADER_OFFSET_CANDIDATES.into_iter().find(|&off| {
        off + BLOCK_BYTES <= file_size
            && off + MAGIC.len() <= buf.len()
            && &buf[off..off + MAGIC.len()] == MAGIC
    })
}

/// Reads `len` bytes at `offset`; past the end of the file reads zeros.
fn read_at(file: &mut fs::File, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    file.seek(SeekFrom::Start(offset))?;
    let mut filled = 0;
    while filled < len {
        match file.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(buf)
}

fn probe(file: &mut fs::File, size: usize) -> std::io::Result<Vec<u8>> {
    let len = size.min(HEADER_OFFSET_CANDIDATES[3] + BLOCK_BYTES);
    read_at(file, 0, len)
}

pub fn inspect(card: &Path) -> FormatState {
    let Ok(mut file) = fs::File::open(card) else {
        return FormatState::Unreadable;
    };
    let Ok(size) = file.metadata().map(|m| m.len() as usize) else {
        return FormatState::Unreadable;
    };
    if size < BLOCK_BYTES {
        return FormatState::Unformatted;
    }
    match probe(&mut file, size) {
        Ok(buf) if find_data_offset(&buf, size).is_some() => FormatState::Formatted,
        Ok(_) => FormatState::Unformatted,
        Err(_) => FormatState::Unreadable,
    }
}

fn read_filename(frame: &[u8]) -> String {
    let raw = &frame[FILENAME_OFFSET..FILENAME_OFFSET + FILENAME_MAX];
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    js_trim(&latin1(&raw[..end])).to_string()
}

fn frame(directory: &[u8], block: usize) -> &[u8] {
    &directory[block * FRAME_BYTES..(block + 1) * FRAME_BYTES]
}

fn state(directory: &[u8], block: usize) -> u32 {
    u32_at(directory, block * FRAME_BYTES) & 0xff
}

/// Follows the link field from a first block (link + 1 = next block).
fn chain_from(directory: &[u8], first_block: usize) -> Vec<usize> {
    let mut chain = vec![first_block];
    let mut current = first_block;
    for _ in 0..DATA_BLOCKS {
        let link = u16_at(directory, current * FRAME_BYTES + LINK_OFFSET);
        if link == LINK_END {
            break;
        }
        let next = link as usize + 1;
        if !(1..=DATA_BLOCKS).contains(&next) || chain.contains(&next) {
            break;
        }
        chain.push(next);
        current = next;
    }
    chain
}

/// The chain, or the contiguous blocks when the chain is corrupt.
fn block_chain(directory: &[u8], first_block: usize, size_bytes: u32) -> Vec<usize> {
    let expected = (size_bytes as usize)
        .div_ceil(BLOCK_BYTES)
        .max(1)
        .min(DATA_BLOCKS);
    let chain = chain_from(directory, first_block);
    if chain.len() != expected {
        return (first_block..=DATA_BLOCKS).take(expected).collect();
    }
    chain
}

struct Card {
    file: fs::File,
    data_offset: usize,
    directory: Vec<u8>,
}

impl Card {
    fn open(path: &Path) -> Option<Card> {
        let mut file = fs::File::open(path).ok()?;
        let size = file.metadata().ok()?.len() as usize;
        if size < BLOCK_BYTES {
            return None;
        }
        let buf = probe(&mut file, size).ok()?;
        let data_offset = find_data_offset(&buf, size)?;
        let directory = read_at(&mut file, data_offset as u64, BLOCK_BYTES).ok()?;
        Some(Card {
            file,
            data_offset,
            directory,
        })
    }

    fn list_saves(&self) -> Vec<Ps1Save> {
        let mut saves = Vec::new();
        for block in 1..=DATA_BLOCKS {
            if state(&self.directory, block) != IN_USE_FIRST {
                continue;
            }
            let frame = frame(&self.directory, block);
            let size_bytes = u32_at(frame, 0x04);
            let identifier = read_filename(frame);
            if identifier.is_empty() {
                continue;
            }
            let block_count = block_chain(&self.directory, block, size_bytes).len();
            saves.push(Ps1Save {
                sku: save_sku::extract_sku_from_save_folder(&identifier),
                identifier,
                first_block: block,
                block_count,
                size_bytes,
            });
        }
        saves
    }

    fn read_save_contents(&mut self, identifier: &str) -> Option<Ps1SaveContents> {
        for block in 1..=DATA_BLOCKS {
            if state(&self.directory, block) != IN_USE_FIRST {
                continue;
            }
            let frame = frame(&self.directory, block).to_vec();
            if read_filename(&frame) != identifier {
                continue;
            }
            let chain = block_chain(&self.directory, block, u32_at(&frame, 0x04));
            let mut blocks = Vec::with_capacity(chain.len());
            for b in chain {
                let offset = (self.data_offset + b * BLOCK_BYTES) as u64;
                blocks.push(read_at(&mut self.file, offset, BLOCK_BYTES).ok()?);
            }
            return Some(Ps1SaveContents {
                identifier: identifier.to_string(),
                header_frame: frame,
                blocks,
            });
        }
        None
    }
}

/// None when the file isn't a readable PS1 card.
pub fn list_saves(path: &Path) -> Option<Ps1CardInfo> {
    let card = Card::open(path)?;
    Some(Ps1CardInfo {
        data_offset: card.data_offset,
        saves: card.list_saves(),
    })
}

pub fn read_save_contents(path: &Path, identifier: &str) -> Option<Ps1SaveContents> {
    Card::open(path)?.read_save_contents(identifier)
}

/// The header frame and the blocks.
pub fn build_mcs(contents: &Ps1SaveContents) -> Vec<u8> {
    let mut out = contents.header_frame.clone();
    for block in &contents.blocks {
        out.extend_from_slice(block);
    }
    out
}

/// An exported save's file name.
pub fn mcs_file_name(identifier: &str) -> String {
    format!("{}.mcs", sanitize_file_name(identifier))
}

pub fn parse_mcs(buf: &[u8]) -> Option<Ps1SaveContents> {
    if buf.len() < FRAME_BYTES + BLOCK_BYTES || (buf.len() - FRAME_BYTES) % BLOCK_BYTES != 0 {
        return None;
    }
    let header_frame = buf[..FRAME_BYTES].to_vec();
    let identifier = read_filename(&header_frame);
    if identifier.is_empty() {
        return None;
    }
    let blocks = buf[FRAME_BYTES..]
        .chunks(BLOCK_BYTES)
        .map(<[u8]>::to_vec)
        .collect();
    Some(Ps1SaveContents {
        identifier,
        header_frame,
        blocks,
    })
}

/// XOR of bytes 0x00..0x7E, stored at 0x7F.
fn write_frame_checksum(directory: &mut [u8], block: usize) {
    let base = block * FRAME_BYTES;
    let xor = directory[base..base + FRAME_BYTES - 1]
        .iter()
        .fold(0u8, |acc, b| acc ^ b);
    directory[base + FRAME_BYTES - 1] = xor;
}

fn free_frame(directory: &mut [u8], block: usize) {
    let base = block * FRAME_BYTES;
    directory[base..base + FRAME_BYTES].fill(0);
    directory[base..base + 4].copy_from_slice(&FREE_FRESH.to_le_bytes());
    write_frame_checksum(directory, block);
}

/// Copies what fits.
fn copy_into(dest: &mut [u8], at: usize, src: &[u8]) {
    if at >= dest.len() {
        return;
    }
    let n = src.len().min(dest.len() - at);
    dest[at..at + n].copy_from_slice(&src[..n]);
}

/// `card` starts at the raw image (block 0 = the directory).
fn apply_mcs(card: &mut [u8], mcs: &Ps1SaveContents) -> Result<(), String> {
    for block in 1..=DATA_BLOCKS {
        if state(card, block) != IN_USE_FIRST || read_filename(frame(card, block)) != mcs.identifier
        {
            continue;
        }
        for b in chain_from(card, block) {
            free_frame(card, b);
        }
    }
    let need = mcs.blocks.len();
    let free: Vec<usize> = (1..=DATA_BLOCKS)
        .filter(|&b| state(card, b) & FREE_BLOCK_MASK == FREE_FRESH)
        .take(need)
        .collect();
    if free.len() < need {
        return Err("Not enough free blocks on the memory card".into());
    }
    for (i, &block) in free.iter().enumerate() {
        let base = block * FRAME_BYTES;
        card[base..base + FRAME_BYTES].fill(0);
        if i == 0 {
            card[base..base + FRAME_BYTES].copy_from_slice(&mcs.header_frame[..FRAME_BYTES]);
            card[base..base + 4].copy_from_slice(&IN_USE_FIRST.to_le_bytes());
        } else {
            let state = if i == need - 1 {
                IN_USE_LAST
            } else {
                IN_USE_MIDDLE
            };
            card[base..base + 4].copy_from_slice(&state.to_le_bytes());
        }
        let link = if i == need - 1 {
            LINK_END
        } else {
            (free[i + 1] - 1) as u16
        };
        card[base + LINK_OFFSET..base + LINK_OFFSET + 2].copy_from_slice(&link.to_le_bytes());
        write_frame_checksum(card, block);
        copy_into(card, block * BLOCK_BYTES, &mcs.blocks[i]);
    }
    Ok(())
}

fn verify_imported(card: &Path, mcs: &Ps1SaveContents) -> bool {
    let Some(info) = list_saves(card) else {
        return false;
    };
    if !info.saves.iter().any(|s| s.identifier == mcs.identifier) {
        return false;
    }
    read_save_contents(card, &mcs.identifier).is_some_and(|c| c.blocks == mcs.blocks)
}

/// Writes a `.mcs` save into a card, replacing a save with the same
/// identifier. The card is copied to `<card>.hydra-bak` first and put back
/// on any failure; the save is read back before reporting success.
pub fn import_mcs(card: &Path, mcs_bytes: &[u8]) -> super::ImportResult {
    use super::ImportResult;
    let Some(mcs) = parse_mcs(mcs_bytes) else {
        return ImportResult::error("Invalid .mcs data");
    };
    if inspect(card) == FormatState::Unformatted {
        return ImportResult::unformatted("The memory card is not formatted");
    }
    let backup = super::backup_path(card);
    if let Err(e) = fs::copy(card, &backup) {
        return ImportResult::error(format!("Could not back up card: {e}"));
    }
    let restore = || {
        let _ = fs::copy(&backup, card);
        let _ = fs::remove_file(&backup);
    };
    let written = (|| -> Result<(), ImportResult> {
        let mut bytes = fs::read(card).map_err(|e| ImportResult::error(e.to_string()))?;
        let len = bytes.len();
        let Some(offset) = find_data_offset(&bytes, len) else {
            return Err(ImportResult::unformatted("Not a writable PS1 memory card"));
        };
        apply_mcs(&mut bytes[offset..], &mcs).map_err(ImportResult::error)?;
        fs::write(card, &bytes).map_err(|e| ImportResult::error(e.to_string()))
    })();
    if let Err(result) = written {
        restore();
        return result;
    }
    if !verify_imported(card, &mcs) {
        restore();
        return ImportResult::error("Import verification failed");
    }
    let _ = fs::remove_file(&backup);
    ImportResult::ok(mcs.identifier)
}
