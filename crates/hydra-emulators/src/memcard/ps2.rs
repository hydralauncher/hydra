//! PS2 memory cards (`.ps2`): the reader, the ECC, the `.psu` export and
//! the writer. The format follows the public-domain mymc / mymcplus tools.
//!
//! Cluster addressing: ABSOLUTE clusters count from the card's first page
//! (the superblock's indirect-FAT list, the indirect-FAT contents, anything
//! read from the file); RELATIVE clusters count from `alloc_offset` (the root
//! directory cluster, directory entries' clusters, FAT next pointers).
//! FAT entries: bit 31 = allocated, the low 31 bits = the next relative
//! cluster, 0x7FFFFFFF = end of chain; bit 31 clear = free.
//!
//! The card is read whole (8 MB, 8.25 MB with ECC) and written back whole.

use std::fs;
use std::path::Path;

use super::{FormatState, ImportResult, latin1, sanitize_file_name, save_sku};

/// Directory-entry mode bits (DF).
pub mod df {
    pub const READ: u16 = 0x0001;
    pub const WRITE: u16 = 0x0002;
    pub const EXECUTE: u16 = 0x0004;
    pub const FILE: u16 = 0x0010;
    pub const DIR: u16 = 0x0020;
    pub const D0400: u16 = 0x0400;
    pub const HIDDEN: u16 = 0x2000;
    pub const EXISTS: u16 = 0x8000;
}

const MAGIC: &[u8] = b"Sony PS2 Memory Card Format ";
const SUPERBLOCK_BYTES: usize = 0x154;
pub const DIR_ENTRY_BYTES: usize = 512;

const FAT_ALLOCATED_BIT: u32 = 0x8000_0000;
const FAT_VALUE_MASK: u32 = 0x7fff_ffff;
const FAT_CHAIN_END: u32 = 0x7fff_ffff;
/// mymc: allocated end of chain / free
const FAT_END: u32 = 0xffff_ffff;
const FAT_FREE: u32 = 0x7fff_ffff;
const EMPTY_FILE_CLUSTER: u32 = 0xffff_ffff;

const MAX_CHAIN_STEPS: usize = 8192;
const MAX_DIR_ENTRIES: usize = 8192;
const MAX_SAVE_FILE_BYTES: usize = 16 * 1024 * 1024;

const DIR_MODE: u16 = df::READ | df::WRITE | df::EXECUTE | df::D0400 | df::DIR | df::EXISTS;
const DOTDOT_MODE: u16 = df::WRITE | df::EXECUTE | df::DIR | df::D0400 | df::HIDDEN | df::EXISTS;

const PSU_DATA_ALIGN: usize = 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Superblock {
    pub page_len: usize,
    pub pages_per_cluster: usize,
    pub pages_per_block: u16,
    pub clusters_per_card: u32,
    pub alloc_offset: u32,
    pub alloc_end: u32,
    pub root_dir_cluster: u32,
    pub ifc_list: [u32; 32],
    pub card_type: i8,
    pub card_flags: i8,
    pub cluster_size: usize,
    pub entries_per_cluster: usize,
}

#[derive(Clone, Debug)]
pub struct DirEntry {
    pub mode: u16,
    /// files: the byte length; directories: the entry count
    pub length: u32,
    /// relative
    pub cluster: u32,
    pub name: String,
    pub created_secs: i64,
    pub modified_secs: i64,
    pub created_raw: [u8; 8],
    pub modified_raw: [u8; 8],
}

impl DirEntry {
    fn is_dir(&self) -> bool {
        self.mode & df::DIR != 0
    }
    fn is_file(&self) -> bool {
        self.mode & df::FILE != 0
    }
    fn exists(&self) -> bool {
        self.mode & df::EXISTS != 0
    }
}

/// One game save folder (metadata only).
#[derive(Clone, Debug, PartialEq)]
pub struct Ps2Save {
    pub folder_name: String,
    pub sku: Option<String>,
    pub file_count: u32,
    pub size_bytes: u64,
    pub mode: u16,
    pub created_secs: i64,
    pub modified_secs: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ps2SaveFile {
    pub name: String,
    pub length: u32,
    pub mode: u16,
    pub created_raw: [u8; 8],
    pub modified_raw: [u8; 8],
    pub data: Vec<u8>,
}

/// A save folder's contents: the input of the `.psu` writer and the output
/// of its parser.
#[derive(Clone, Debug, PartialEq)]
pub struct Ps2SaveContents {
    pub folder_name: String,
    pub folder_mode: u16,
    pub folder_created_raw: [u8; 8],
    pub folder_modified_raw: [u8; 8],
    pub files: Vec<Ps2SaveFile>,
}

#[derive(Clone, Debug)]
pub struct Ps2CardInfo {
    pub has_ecc: bool,
    pub raw_page_size: usize,
    pub superblock: Superblock,
    pub saves: Vec<Ps2Save>,
}

fn u16_at(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

fn u32_at(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn put_u16(buf: &mut [u8], off: usize, v: u16) {
    buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn put_u32(buf: &mut [u8], off: usize, v: u32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

fn raw8(buf: &[u8], off: usize) -> [u8; 8] {
    let mut out = [0u8; 8];
    out.copy_from_slice(&buf[off..off + 8]);
    out
}

/// Days from 1970-01-01 to `y`-`m`-01 (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// [pad, sec, min, hour, day, month, year u16]; out-of-range hours and
/// minutes roll over.
fn parse_tod(raw: &[u8; 8]) -> i64 {
    let (sec, min, hour, day, month) = (
        raw[1] as i64,
        raw[2] as i64,
        raw[3] as i64,
        raw[4] as i64,
        raw[5] as i64,
    );
    let year = u16::from_le_bytes([raw[6], raw[7]]) as i64;
    if !(1980..=3000).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return 0;
    }
    (days_from_civil(year, month) + day - 1) * 86_400 + hour * 3600 + min * 60 + sec
}

pub fn parse_dir_entry(buf: &[u8], offset: usize) -> DirEntry {
    let created_raw = raw8(buf, offset + 0x08);
    let modified_raw = raw8(buf, offset + 0x18);
    let name = &buf[offset + 0x40..offset + 0x60];
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    DirEntry {
        mode: u16_at(buf, offset),
        length: u32_at(buf, offset + 0x04),
        cluster: u32_at(buf, offset + 0x10),
        name: latin1(&name[..end]),
        created_secs: parse_tod(&created_raw),
        modified_secs: parse_tod(&modified_raw),
        created_raw,
        modified_raw,
    }
}

pub fn read_superblock(card: &[u8]) -> Option<Superblock> {
    if card.len() < SUPERBLOCK_BYTES || &card[..MAGIC.len()] != MAGIC {
        return None;
    }
    let page_len = u16_at(card, 0x28) as usize;
    let pages_per_cluster = u16_at(card, 0x2a) as usize;
    if page_len == 0 || pages_per_cluster == 0 {
        return None;
    }
    let mut ifc_list = [0u32; 32];
    for (i, slot) in ifc_list.iter_mut().enumerate() {
        *slot = u32_at(card, 0x50 + i * 4);
    }
    let cluster_size = page_len * pages_per_cluster;
    Some(Superblock {
        page_len,
        pages_per_cluster,
        pages_per_block: u16_at(card, 0x2c),
        clusters_per_card: u32_at(card, 0x30),
        alloc_offset: u32_at(card, 0x34),
        alloc_end: u32_at(card, 0x38),
        root_dir_cluster: u32_at(card, 0x3c),
        ifc_list,
        card_type: card[0x150] as i8,
        card_flags: card[0x151] as i8,
        cluster_size,
        entries_per_cluster: cluster_size / 4,
    })
}

pub fn inspect(card: &Path) -> FormatState {
    use std::io::Read;
    let Ok(file) = fs::File::open(card) else {
        return FormatState::Unreadable;
    };
    let mut head = Vec::with_capacity(SUPERBLOCK_BYTES);
    if file
        .take(SUPERBLOCK_BYTES as u64)
        .read_to_end(&mut head)
        .is_err()
    {
        return FormatState::Unreadable;
    }
    if read_superblock(&head).is_some() {
        FormatState::Formatted
    } else {
        FormatState::Unformatted
    }
}

/// (has ECC, the on-disk page size).
pub fn detect_ecc(file_size: usize, sb: &Superblock) -> Option<(bool, usize)> {
    let spare = (sb.page_len / 128) * 4;
    let raw_ecc = sb.page_len + spare;
    let total_pages = sb.clusters_per_card as usize * sb.pages_per_cluster;
    if total_pages > 0 {
        if file_size == total_pages * raw_ecc {
            return Some((true, raw_ecc));
        }
        if file_size == total_pages * sb.page_len {
            return Some((false, sb.page_len));
        }
    }
    if raw_ecc > 0 && file_size % raw_ecc == 0 && file_size % sb.page_len != 0 {
        return Some((true, raw_ecc));
    }
    (file_size % sb.page_len == 0).then_some((false, sb.page_len))
}

// The ECC follows mymc's ps2mc_ecc.py. Each 128-byte chunk of a page gets
// a 3-byte Hamming code; the 16-byte spare holds four of them and zeros.

const CP_MASKS: [u8; 7] = [0x55, 0x33, 0x0f, 0x00, 0xaa, 0xcc, 0xf0];

fn parity(b: u8) -> u8 {
    (b.count_ones() & 1) as u8
}

fn column_parity_mask(b: u8) -> u8 {
    CP_MASKS
        .iter()
        .enumerate()
        .fold(0, |mask, (i, m)| mask | (parity(b & m) << i))
}

/// The ECC of one 128-byte chunk.
fn ecc_chunk(chunk: &[u8]) -> [u8; 3] {
    let mut column: u8 = 0x77;
    let mut line0: i32 = 0x7f;
    let mut line1: i32 = 0x7f;
    for (i, &b) in chunk.iter().enumerate() {
        column ^= column_parity_mask(b);
        if parity(b) == 1 {
            line0 ^= !(i as i32);
            line1 ^= i as i32;
        }
    }
    [column, (line0 & 0x7f) as u8, (line1 & 0xff) as u8]
}

/// 3 ECC bytes per 128-byte chunk, zero-padded to `spare_size` (16 for a
/// 512-byte page).
pub fn compute_page_spare(page: &[u8], spare_size: usize) -> Vec<u8> {
    let mut spare = vec![0u8; spare_size];
    for (i, chunk) in page.chunks_exact(128).enumerate() {
        let at = i * 3;
        if at + 3 > spare_size {
            break;
        }
        spare[at..at + 3].copy_from_slice(&ecc_chunk(chunk));
    }
    spare
}

/// An opened card image, for reading and writing.
struct Card {
    bytes: Vec<u8>,
    sb: Superblock,
    has_ecc: bool,
    raw_page_size: usize,
}

impl Card {
    fn from_bytes(bytes: Vec<u8>) -> Option<Card> {
        let sb = read_superblock(&bytes)?;
        let (has_ecc, raw_page_size) = detect_ecc(bytes.len(), &sb)?;
        Some(Card {
            bytes,
            sb,
            has_ecc,
            raw_page_size,
        })
    }

    fn open(path: &Path) -> Option<Card> {
        Card::from_bytes(fs::read(path).ok()?)
    }

    fn read_page(&self, page: usize) -> Vec<u8> {
        let mut out = vec![0u8; self.sb.page_len];
        let start = page * self.raw_page_size;
        if start < self.bytes.len() {
            let n = self.sb.page_len.min(self.bytes.len() - start);
            out[..n].copy_from_slice(&self.bytes[start..start + n]);
        }
        out
    }

    /// The page and, on ECC cards, its spare (the image grows when written
    /// past its end).
    fn write_page(&mut self, page: usize, data: &[u8]) {
        let start = page * self.raw_page_size;
        let end = start + self.raw_page_size.max(self.sb.page_len);
        if self.bytes.len() < end {
            self.bytes.resize(end, 0);
        }
        self.bytes[start..start + self.sb.page_len].copy_from_slice(&data[..self.sb.page_len]);
        if self.has_ecc {
            let spare_size = self.raw_page_size - self.sb.page_len;
            let spare = compute_page_spare(&data[..self.sb.page_len], spare_size);
            let at = start + self.sb.page_len;
            self.bytes[at..at + spare_size].copy_from_slice(&spare);
        }
    }

    fn read_cluster(&self, absolute: u64) -> Vec<u8> {
        let ppc = self.sb.pages_per_cluster;
        let mut out = Vec::with_capacity(self.sb.cluster_size);
        for p in 0..ppc {
            out.extend(self.read_page(absolute as usize * ppc + p));
        }
        out
    }

    fn write_cluster(&mut self, absolute: u64, data: &[u8]) {
        let ppc = self.sb.pages_per_cluster;
        let page_len = self.sb.page_len;
        for p in 0..ppc {
            self.write_page(
                absolute as usize * ppc + p,
                &data[p * page_len..(p + 1) * page_len],
            );
        }
    }

    fn abs(&self, relative: u32) -> u64 {
        self.sb.alloc_offset as u64 + relative as u64
    }

    /// The FAT slot of a relative cluster: (the FAT cluster, the slot).
    fn fat_slot(&self, relative: u32) -> Option<(u64, usize)> {
        let epc = self.sb.entries_per_cluster;
        let relative = relative as usize;
        let fat_slot = relative % epc;
        let selector = relative / epc;
        let indirect_slot = selector % epc;
        let indirect = *self.sb.ifc_list.get(selector / epc)?;
        let indirect = self.read_cluster(indirect as u64);
        Some((u32_at(&indirect, indirect_slot * 4) as u64, fat_slot))
    }

    /// 0 for a cluster past the indirect-FAT list.
    fn fat_entry(&self, relative: u32) -> u32 {
        self.fat_slot(relative)
            .map(|(fat, slot)| u32_at(&self.read_cluster(fat), slot * 4))
            .unwrap_or(0)
    }

    fn set_fat_entry(&mut self, relative: u32, value: u32) -> Result<(), String> {
        let (fat, slot) = self
            .fat_slot(relative)
            .ok_or_else(|| "FAT index out of range".to_string())?;
        let mut buf = self.read_cluster(fat);
        put_u32(&mut buf, slot * 4, value);
        self.write_cluster(fat, &buf);
        Ok(())
    }

    /// The relative clusters of a chain, at most `max`.
    fn chain(&self, start: u32, max: usize, steps: usize) -> Vec<u32> {
        let mut out = Vec::new();
        let mut current = start;
        for _ in 0..steps {
            if out.len() >= max || current >= self.sb.clusters_per_card {
                break;
            }
            let entry = self.fat_entry(current);
            if entry & FAT_ALLOCATED_BIT == 0 {
                break;
            }
            out.push(current);
            let next = entry & FAT_VALUE_MASK;
            if next == FAT_CHAIN_END || next == current {
                break;
            }
            current = next;
        }
        out
    }

    fn read_chain_bytes(&self, start: u32, length: u32) -> Vec<u8> {
        if length == 0 {
            return Vec::new();
        }
        let effective = (length as usize).min(MAX_SAVE_FILE_BYTES);
        let needed = effective.div_ceil(self.sb.cluster_size) + 1;
        let mut out = Vec::with_capacity(effective);
        for rel in self.chain(start, needed, MAX_CHAIN_STEPS) {
            if out.len() >= effective {
                break;
            }
            let cluster = self.read_cluster(self.abs(rel));
            let take = self.sb.cluster_size.min(effective - out.len());
            out.extend_from_slice(&cluster[..take]);
        }
        out
    }

    fn entries_per_dir_cluster(&self) -> usize {
        self.sb.cluster_size / DIR_ENTRY_BYTES
    }

    /// `count` entries and the directory's cluster chain.
    fn read_directory(&self, start: u32, count: u32) -> (Vec<DirEntry>, Vec<u32>) {
        let per = self.entries_per_dir_cluster();
        if per == 0 {
            return (Vec::new(), Vec::new());
        }
        let want = (count as usize).min(MAX_DIR_ENTRIES);
        let chain = self.chain(start, want.div_ceil(per), MAX_CHAIN_STEPS);
        let mut entries = Vec::with_capacity(want);
        for &rel in &chain {
            let cluster = self.read_cluster(self.abs(rel));
            let mut off = 0;
            while off + DIR_ENTRY_BYTES <= cluster.len() && entries.len() < want {
                entries.push(parse_dir_entry(&cluster, off));
                off += DIR_ENTRY_BYTES;
            }
            if entries.len() >= want {
                break;
            }
        }
        (entries, chain)
    }

    /// The root's entry count lives in its own "." entry.
    fn root_count(&self) -> u32 {
        let first = self.read_cluster(self.abs(self.sb.root_dir_cluster));
        parse_dir_entry(&first, 0).length
    }

    fn root_entries(&self) -> Vec<DirEntry> {
        self.read_directory(self.sb.root_dir_cluster, self.root_count())
            .0
    }

    fn save_files(&self, folder: &DirEntry) -> impl Iterator<Item = DirEntry> {
        self.read_directory(folder.cluster, folder.length)
            .0
            .into_iter()
            .filter(|c| c.exists() && c.is_file() && c.name != "." && c.name != "..")
    }

    fn list_saves(&self) -> Vec<Ps2Save> {
        self.root_entries()
            .into_iter()
            .filter(|e| e.exists() && e.is_dir() && !save_sku::is_system_save_folder(&e.name))
            .map(|entry| {
                let (mut file_count, mut size_bytes) = (0u32, 0u64);
                for child in self.save_files(&entry) {
                    file_count += 1;
                    size_bytes += child.length as u64;
                }
                Ps2Save {
                    sku: save_sku::extract_sku_from_save_folder(&entry.name),
                    folder_name: entry.name,
                    file_count,
                    size_bytes,
                    mode: entry.mode,
                    created_secs: entry.created_secs,
                    modified_secs: entry.modified_secs,
                }
            })
            .collect()
    }

    fn read_save_contents(&self, folder_name: &str) -> Option<Ps2SaveContents> {
        let folder = self
            .root_entries()
            .into_iter()
            .find(|e| e.exists() && e.is_dir() && e.name == folder_name)?;
        let files = self
            .save_files(&folder)
            .map(|child| Ps2SaveFile {
                data: self.read_chain_bytes(child.cluster, child.length),
                name: child.name,
                length: child.length,
                mode: child.mode,
                created_raw: child.created_raw,
                modified_raw: child.modified_raw,
            })
            .collect();
        Some(Ps2SaveContents {
            folder_name: folder.name,
            folder_mode: folder.mode,
            folder_created_raw: folder.created_raw,
            folder_modified_raw: folder.modified_raw,
            files,
        })
    }
}

/// None when the file isn't a readable PS2 card.
pub fn list_saves(path: &Path) -> Option<Ps2CardInfo> {
    let card = Card::open(path)?;
    Some(Ps2CardInfo {
        saves: card.list_saves(),
        has_ecc: card.has_ecc,
        raw_page_size: card.raw_page_size,
        superblock: card.sb,
    })
}

pub fn read_save_contents(path: &Path, folder_name: &str) -> Option<Ps2SaveContents> {
    Card::open(path)?.read_save_contents(folder_name)
}

/// A 512-byte directory entry (in a `.psu` and on the card).
struct EntryFields<'a> {
    mode: u16,
    length: u32,
    cluster: u32,
    dir_entry_index: u32,
    name: &'a str,
    created_raw: &'a [u8; 8],
    modified_raw: &'a [u8; 8],
}

fn write_entry(buf: &mut [u8], off: usize, e: &EntryFields) {
    buf[off..off + DIR_ENTRY_BYTES].fill(0);
    put_u16(buf, off, e.mode);
    put_u32(buf, off + 0x04, e.length);
    buf[off + 0x08..off + 0x10].copy_from_slice(e.created_raw);
    put_u32(buf, off + 0x10, e.cluster);
    put_u32(buf, off + 0x14, e.dir_entry_index);
    buf[off + 0x18..off + 0x20].copy_from_slice(e.modified_raw);
    // latin1: one byte per character
    let name: Vec<u8> = e.name.chars().map(|c| c as u32 as u8).take(32).collect();
    buf[off + 0x40..off + 0x40 + name.len()].copy_from_slice(&name);
}

fn record(mode: u16, length: u32, name: &str, created: &[u8; 8], modified: &[u8; 8]) -> Vec<u8> {
    let mut rec = vec![0u8; DIR_ENTRY_BYTES];
    write_entry(
        &mut rec,
        0,
        &EntryFields {
            mode,
            length,
            cluster: 0,
            dir_entry_index: 0,
            name,
            created_raw: created,
            modified_raw: modified,
        },
    );
    rec
}

/// The folder, ".", ".." records, then each file's record and its data
/// padded to 1024 bytes.
pub fn build_psu(contents: &Ps2SaveContents) -> Vec<u8> {
    let dir_mode = contents.folder_mode | df::DIR | df::EXISTS;
    let (created, modified) = (&contents.folder_created_raw, &contents.folder_modified_raw);
    let mut out = record(
        dir_mode,
        contents.files.len() as u32 + 2,
        &contents.folder_name,
        created,
        modified,
    );
    out.extend(record(dir_mode, 0, ".", created, modified));
    out.extend(record(dir_mode, 0, "..", created, modified));
    for file in &contents.files {
        out.extend(record(
            file.mode | df::FILE | df::EXISTS,
            file.length,
            &file.name,
            &file.created_raw,
            &file.modified_raw,
        ));
        out.extend_from_slice(&file.data);
        let pad = (PSU_DATA_ALIGN - file.data.len() % PSU_DATA_ALIGN) % PSU_DATA_ALIGN;
        out.resize(out.len() + pad, 0);
    }
    out
}

/// An exported save's file name.
pub fn psu_file_name(folder_name: &str) -> String {
    format!("{}.psu", sanitize_file_name(folder_name))
}

pub fn parse_psu(buf: &[u8]) -> Option<Ps2SaveContents> {
    if buf.len() < DIR_ENTRY_BYTES * 3 {
        return None;
    }
    let folder = parse_dir_entry(buf, 0);
    if !folder.is_dir() || folder.name.is_empty() {
        return None;
    }
    let mut files = Vec::new();
    let mut off = DIR_ENTRY_BYTES * 3;
    while off + DIR_ENTRY_BYTES <= buf.len() {
        let rec = parse_dir_entry(buf, off);
        off += DIR_ENTRY_BYTES;
        if !rec.is_file() {
            break;
        }
        let end = (off + rec.length as usize).min(buf.len());
        let data = buf[off.min(end)..end].to_vec();
        off += (rec.length as usize).div_ceil(PSU_DATA_ALIGN) * PSU_DATA_ALIGN;
        files.push(Ps2SaveFile {
            name: rec.name,
            mode: rec.mode,
            length: rec.length,
            created_raw: rec.created_raw,
            modified_raw: rec.modified_raw,
            data,
        });
    }
    Some(Ps2SaveContents {
        folder_name: folder.name,
        folder_mode: folder.mode,
        folder_created_raw: folder.created_raw,
        folder_modified_raw: folder.modified_raw,
        files,
    })
}

impl Card {
    fn find_free_clusters(&self, count: usize) -> Option<Vec<u32>> {
        let max = self
            .sb
            .clusters_per_card
            .saturating_sub(self.sb.alloc_offset);
        let mut out = Vec::with_capacity(count);
        for rel in 0..max {
            if out.len() >= count {
                break;
            }
            if self.fat_entry(rel) & FAT_ALLOCATED_BIT == 0 {
                out.push(rel);
            }
        }
        (out.len() == count).then_some(out)
    }

    fn set_chain(&mut self, rels: &[u32]) -> Result<(), String> {
        for (i, &rel) in rels.iter().enumerate() {
            let value = match rels.get(i + 1) {
                Some(next) => FAT_ALLOCATED_BIT | (next & FAT_VALUE_MASK),
                None => FAT_END,
            };
            self.set_fat_entry(rel, value)?;
        }
        Ok(())
    }

    fn free_chain(&mut self, start: u32) -> Result<(), String> {
        let steps = self.sb.clusters_per_card as usize + 1;
        for rel in self.chain(start, steps, steps) {
            self.set_fat_entry(rel, FAT_FREE)?;
        }
        Ok(())
    }

    fn import_folder(&mut self, psu: &Ps2SaveContents) -> Result<(), String> {
        let cluster_size = self.sb.cluster_size;
        let per = self.entries_per_dir_cluster();
        if per == 0 {
            return Err("Not a writable PS2 memory card".into());
        }
        let root_count = self.root_count();
        let (root_entries, root_chain) = {
            // one cluster more than needed is walked
            let want = root_count as usize;
            let steps = want.div_ceil(per).max(1) + 1;
            let chain = self.chain(self.sb.root_dir_cluster, steps, steps);
            let mut entries = Vec::new();
            for &rel in &chain {
                let cluster = self.read_cluster(self.abs(rel));
                let mut o = 0;
                while o + DIR_ENTRY_BYTES <= cluster.len() && entries.len() < want {
                    entries.push(parse_dir_entry(&cluster, o));
                    o += DIR_ENTRY_BYTES;
                }
            }
            (entries, chain)
        };
        if root_chain.is_empty() {
            return Err("Not a writable PS2 memory card".into());
        }
        let existing = root_entries
            .iter()
            .position(|e| e.exists() && e.is_dir() && e.name == psu.folder_name);
        if let Some(i) = existing {
            let old = root_entries[i].clone();
            let (children, _) = self.read_directory(old.cluster, old.length);
            for child in children {
                if child.is_file() && child.exists() && child.length > 0 {
                    self.free_chain(child.cluster)?;
                }
            }
            self.free_chain(old.cluster)?;
        }

        let entry_count = psu.files.len() + 2;
        let dir_clusters = entry_count.div_ceil(per);
        let file_clusters: Vec<usize> = psu
            .files
            .iter()
            .map(|f| (f.length as usize).div_ceil(cluster_size))
            .collect();
        let target_index = existing.unwrap_or(root_count as usize);
        let needs_root_growth = existing.is_none() && target_index % per == 0;
        let need =
            dir_clusters + file_clusters.iter().sum::<usize>() + usize::from(needs_root_growth);
        let free = self
            .find_free_clusters(need)
            .ok_or_else(|| "Not enough free space on the memory card".to_string())?;

        let mut cursor = dir_clusters;
        let dir_rels = free[..dir_clusters].to_vec();
        let file_rels: Vec<Vec<u32>> = file_clusters
            .iter()
            .map(|&n| {
                let rels = free[cursor..cursor + n].to_vec();
                cursor += n;
                rels
            })
            .collect();
        let root_growth = needs_root_growth.then(|| free[cursor]);

        self.set_chain(&dir_rels)?;
        for rels in file_rels.iter().filter(|r| !r.is_empty()) {
            self.set_chain(rels)?;
        }

        // the folder's directory: ".", "..", then the files
        let mut dir = vec![0u8; dir_clusters * cluster_size];
        let (created, modified) = (&psu.folder_created_raw, &psu.folder_modified_raw);
        write_entry(
            &mut dir,
            0,
            &EntryFields {
                mode: DIR_MODE,
                length: entry_count as u32,
                cluster: self.sb.root_dir_cluster,
                dir_entry_index: target_index as u32,
                name: ".",
                created_raw: created,
                modified_raw: modified,
            },
        );
        write_entry(
            &mut dir,
            DIR_ENTRY_BYTES,
            &EntryFields {
                mode: DOTDOT_MODE,
                length: 0,
                cluster: 0,
                dir_entry_index: 0,
                name: "..",
                created_raw: created,
                modified_raw: modified,
            },
        );
        for (i, file) in psu.files.iter().enumerate() {
            write_entry(
                &mut dir,
                (i + 2) * DIR_ENTRY_BYTES,
                &EntryFields {
                    mode: file.mode | df::FILE | df::EXISTS,
                    length: file.length,
                    cluster: file_rels[i].first().copied().unwrap_or(EMPTY_FILE_CLUSTER),
                    dir_entry_index: 0,
                    name: &file.name,
                    created_raw: &file.created_raw,
                    modified_raw: &file.modified_raw,
                },
            );
        }
        for (c, &rel) in dir_rels.iter().enumerate() {
            let at = self.abs(rel);
            self.write_cluster(at, &dir[c * cluster_size..(c + 1) * cluster_size]);
        }

        // the files' data
        for (file, rels) in psu.files.iter().zip(&file_rels) {
            for (c, &rel) in rels.iter().enumerate() {
                let mut cluster = vec![0u8; cluster_size];
                let start = (c * cluster_size).min(file.data.len());
                let end = ((c + 1) * cluster_size).min(file.data.len());
                cluster[..end - start].copy_from_slice(&file.data[start..end]);
                let at = self.abs(rel);
                self.write_cluster(at, &cluster);
            }
        }

        // the root directory's chain grows
        let mut root_chain = root_chain;
        if let Some(growth) = root_growth {
            self.set_fat_entry(growth, FAT_END)?;
            let last = *root_chain.last().unwrap_or(&root_chain[0]);
            self.set_fat_entry(last, FAT_ALLOCATED_BIT | (growth & FAT_VALUE_MASK))?;
            let at = self.abs(growth);
            self.write_cluster(at, &vec![0u8; cluster_size]);
            root_chain.push(growth);
        }

        // the folder's root entry, then the root count
        let cluster_idx = target_index / per;
        let rel = *root_chain
            .get(cluster_idx)
            .ok_or_else(|| "Not enough free space on the memory card".to_string())?;
        let at = self.abs(rel);
        let mut buf = self.read_cluster(at);
        write_entry(
            &mut buf,
            (target_index % per) * DIR_ENTRY_BYTES,
            &EntryFields {
                mode: psu.folder_mode | df::DIR | df::EXISTS,
                length: entry_count as u32,
                cluster: dir_rels[0],
                dir_entry_index: 0,
                name: &psu.folder_name,
                created_raw: created,
                modified_raw: modified,
            },
        );
        self.write_cluster(at, &buf);
        if existing.is_none() {
            let at = self.abs(root_chain[0]);
            let mut buf = self.read_cluster(at);
            put_u32(&mut buf, 0x04, root_count + 1);
            self.write_cluster(at, &buf);
        }
        Ok(())
    }
}

fn verify_imported(card: &Path, psu: &Ps2SaveContents) -> bool {
    let Some(info) = list_saves(card) else {
        return false;
    };
    if !info.saves.iter().any(|s| s.folder_name == psu.folder_name) {
        return false;
    }
    let Some(contents) = read_save_contents(card, &psu.folder_name) else {
        return false;
    };
    contents.files.len() == psu.files.len()
        && psu.files.iter().all(|f| {
            contents
                .files
                .iter()
                .find(|c| c.name == f.name)
                .is_some_and(|got| got.data.len() == f.length as usize && got.data == f.data)
        })
}

/// Writes a `.psu` folder into a card, replacing a folder with the same
/// name. The card is copied to `<card>.hydra-bak` first and put back on any
/// failure; the folder is read back before reporting success.
pub fn import_psu(card_path: &Path, psu_bytes: &[u8]) -> ImportResult {
    let Some(psu) = parse_psu(psu_bytes) else {
        return ImportResult::error("Invalid .psu data");
    };
    if inspect(card_path) == FormatState::Unformatted {
        return ImportResult::unformatted("The memory card is not formatted");
    }
    let backup = super::backup_path(card_path);
    if let Err(e) = fs::copy(card_path, &backup) {
        return ImportResult::error(format!("Could not back up card: {e}"));
    }
    let Some(mut card) = Card::open(card_path) else {
        let _ = fs::remove_file(&backup);
        return ImportResult::error("Not a writable PS2 memory card");
    };
    let restore = || {
        let _ = fs::copy(&backup, card_path);
        let _ = fs::remove_file(&backup);
    };
    let written = card
        .import_folder(&psu)
        .and_then(|()| fs::write(card_path, &card.bytes).map_err(|e| e.to_string()));
    if let Err(error) = written {
        restore();
        return ImportResult::error(error);
    }
    if !verify_imported(card_path, &psu) {
        restore();
        return ImportResult::error("Import verification failed");
    }
    let _ = fs::remove_file(&backup);
    ImportResult::ok(psu.folder_name)
}
