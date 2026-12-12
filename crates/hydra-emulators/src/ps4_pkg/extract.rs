//! The game image of a PKG, written out as a folder.
//!
//! - OuterImage: the PFS image at the header's offset, XTS-encrypted per 4
//!   KiB sector (its seed at 0x370 is read as stored); the inner image
//!   starts at a `PFSC` magic, looked for from 0x20000 every 0x10000.
//! - InnerImage (PFSC): blocks of 4 KiB to 1 MiB, each stored whole, empty
//!   (zeros) or zlib-compressed, through an offset table.
//! - PfsTree: the superblock (magic 20130315, the signed / 64-bit mode, the
//!   block size, the superroot inode), inodes (size, block count, the first
//!   two block pointers), directory entries; the game is under `uroot`.
//!   Files must be contiguous.
//! - The system entries (id 0x400 and up, with a name) go to `sce_sys`,
//!   decrypted when they are under derived key 3.
//!
//! A shard extracts only its share of the files (split by size the same way
//! in every worker), so several workers can split a PKG.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use super::crypto::{self, Keys};
use super::info::{self, Error, Info, read_exactly};
use super::xts::{SECTOR_SIZE, SectorDecryptor};

const ENTRY_KEYS_ID: u32 = 0x10;
const IMAGE_KEY_ID: u32 = 0x20;
const FIRST_GAME_DATA_ENTRY_ID: u32 = 0x400;
const PFS_SEED_OFFSET: u64 = 0x370;
const PFSC_MAGIC: u32 = 0x4353_4650;
const PFSC_SCAN_START: u64 = 0x20000;
const PFSC_SCAN_STEP: u64 = 0x10000;
const PFS_MAGIC: u64 = 20130315;
const MIN_PFSC_BLOCK_SIZE: u64 = 0x1000;
const MAX_PFSC_BLOCK_SIZE: u64 = 0x100000;
const PFS_MODE_SIGNED: u16 = 0x1;
const PFS_MODE_64BIT: u16 = 0x2;
const INODE_HEADER_SIZE: usize = 0x64;
const DIRENT_HEADER_SIZE: usize = 0x10;
const DIRENT_FILE: u32 = 2;
const DIRENT_DIRECTORY: u32 = 3;
/// A flat block's marker: a pointer of all ones.
const FLAT_BLOCK: u64 = u64::MAX;

#[derive(Clone, Copy, Debug)]
pub struct Progress {
    /// Bytes written by this shard, out of the bytes this shard writes.
    pub written_bytes: u64,
    pub total_bytes: u64,
    /// Bytes of every file in the PKG.
    pub pkg_bytes: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Shard {
    pub index: usize,
    pub count: usize,
}

/// `on_progress` may stop the extraction (a cancel, no disk space) by
/// returning an error.
pub struct Options<'a> {
    pub pkg_path: &'a Path,
    pub output_directory: &'a Path,
    pub keys: &'a Keys,
    pub shard: Shard,
    pub on_progress: &'a mut dyn FnMut(Progress) -> Result<(), Error>,
}

pub struct Extracted {
    pub info: Info,
    pub total_bytes: u64,
    pub file_count: usize,
}

#[derive(Clone, Copy, Debug)]
struct Inode {
    size: u64,
    blocks: u32,
    first_block: u64,
    second_block: u64,
}

struct PfsFile {
    relative_path: PathBuf,
    inode: Inode,
}

fn le16(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn le32(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn le64(data: &[u8], at: usize) -> u64 {
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&data[at..at + 8]);
    u64::from_le_bytes(bytes)
}

/// One path component, never `.`, `..` or a separator. On Windows also
/// never a `:`: `PathBuf::join` replaces the whole path with a
/// drive-relative name like `C:evil`, so such a name would write outside
/// the output folder.
pub(crate) fn is_safe_name(name: &str) -> bool {
    let mut components = Path::new(name).components();
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
        && !(cfg!(windows) && name.contains(':'))
        && matches!(
            (components.next(), components.next()),
            (Some(std::path::Component::Normal(_)), None)
        )
}

struct OuterImage<'a> {
    file: &'a File,
    info: &'a Info,
    decryptor: SectorDecryptor,
}

impl<'a> OuterImage<'a> {
    fn new(file: &'a File, info: &'a Info, ekpfs: &[u8]) -> Result<Self, Error> {
        let seed = read_exactly(file, info.pfs_image_offset + PFS_SEED_OFFSET, 16)?;
        Ok(OuterImage {
            file,
            info,
            decryptor: crypto::sector_decryptor(ekpfs, &seed),
        })
    }

    /// The decrypted bytes `[offset, offset + length)` of the image.
    fn read(&self, offset: u64, length: u64) -> Result<Vec<u8>, Error> {
        let sector = SECTOR_SIZE as u64;
        let start = offset - offset % sector;
        let end = offset
            .checked_add(length)
            .and_then(|end| end.checked_add(sector - 1))
            .map(|end| end / sector * sector)
            .ok_or_else(|| Error::unsupported("PKG range is out of the file"))?;
        let position = self
            .info
            .pfs_image_offset
            .checked_add(start)
            .ok_or_else(|| Error::unsupported("PKG range is out of the file"))?;
        let mut data = read_exactly(self.file, position, end - start)?;
        self.decryptor.decrypt(&mut data, start / sector)?;
        let from = (offset - start) as usize;
        data.drain(..from);
        data.truncate(length as usize);
        Ok(data)
    }

    fn find_pfsc(&self) -> Result<u64, Error> {
        let mut offset = PFSC_SCAN_START;
        while offset < self.info.pfs_image_size {
            if le32(&self.read(offset, 4)?, 0) == PFSC_MAGIC {
                return Ok(offset);
            }
            offset += PFSC_SCAN_STEP;
        }
        Err(Error::unsupported(
            "Could not find the game image in the PKG",
        ))
    }
}

struct InnerImage<'a> {
    outer: OuterImage<'a>,
    pfsc_offset: u64,
    block_size: u64,
    block_offsets: Vec<u64>,
    cached: Option<(usize, Vec<u8>)>,
}

impl<'a> InnerImage<'a> {
    fn new(outer: OuterImage<'a>, pfsc_offset: u64) -> Result<Self, Error> {
        let header = outer.read(pfsc_offset, 0x30)?;
        let block_size = le64(&header, 0x10);
        if !(MIN_PFSC_BLOCK_SIZE..=MAX_PFSC_BLOCK_SIZE).contains(&block_size) {
            return Err(Error::unsupported("Unexpected PFS block size"));
        }
        let table_offset = le64(&header, 0x18);
        let data_length = le64(&header, 0x28);
        let block_count = data_length.div_ceil(block_size);
        let table_length = block_count
            .checked_add(1)
            .and_then(|count| count.checked_mul(8))
            .ok_or_else(|| Error::unsupported("PKG range is out of the file"))?;
        let table_start = pfsc_offset
            .checked_add(table_offset)
            .ok_or_else(|| Error::unsupported("PKG range is out of the file"))?;
        let table = outer.read(table_start, table_length)?;
        let block_offsets = table
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| u64::from_le_bytes(*b))
            .collect();
        Ok(InnerImage {
            outer,
            pfsc_offset,
            block_size,
            block_offsets,
            cached: None,
        })
    }

    fn block(&mut self, index: usize) -> Result<&[u8], Error> {
        if self.cached.as_ref().is_some_and(|(i, _)| *i == index) {
            return Ok(&self.cached.as_ref().expect("cached block").1);
        }
        let (Some(&start), Some(&end)) = (
            self.block_offsets.get(index),
            self.block_offsets.get(index + 1),
        ) else {
            return Err(Error::unsupported(format!("Missing PFS block {index}")));
        };
        if end < start || end - start > self.block_size {
            return Err(Error::unsupported(format!("Bad PFS block {index}")));
        }
        let stored = self.outer.read(self.pfsc_offset + start, end - start)?;
        let block_size = self.block_size as usize;
        let block = if stored.len() == block_size {
            stored
        } else if stored.is_empty() {
            vec![0u8; block_size]
        } else {
            // inflated up to the block size: more is an error
            let mut inflated = Vec::with_capacity(block_size);
            flate2::read::ZlibDecoder::new(stored.as_slice())
                .take(block_size as u64 + 1)
                .read_to_end(&mut inflated)
                .map_err(|e| Error::failed(format!("PFS block {index}: {e}")))?;
            if inflated.len() > block_size {
                return Err(Error::failed(format!(
                    "PFS block {index} inflates past its size"
                )));
            }
            inflated
        };
        // A short block would leave the rest of the output uninitialized.
        if block.len() != block_size {
            return Err(Error::unsupported(format!("Bad PFS block {index}")));
        }
        self.cached = Some((index, block));
        Ok(&self.cached.as_ref().expect("cached block").1)
    }

    fn read(&mut self, offset: u64, length: u64) -> Result<Vec<u8>, Error> {
        // a range past the last block names the first missing block before
        // anything is allocated for it
        let blocks = self.block_offsets.len().saturating_sub(1) as u64;
        let limit = blocks.saturating_mul(self.block_size);
        if offset.checked_add(length).is_none_or(|end| end > limit) {
            let missing = offset.max(limit) / self.block_size;
            return Err(Error::unsupported(format!("Missing PFS block {missing}")));
        }
        let mut output = Vec::with_capacity(length as usize);
        while (output.len() as u64) < length {
            let position = offset + output.len() as u64;
            let index = (position / self.block_size) as usize;
            let in_block = (position % self.block_size) as usize;
            let count = (self.block_size as usize - in_block).min(length as usize - output.len());
            let block = self.block(index)?;
            output.extend_from_slice(&block[in_block..in_block + count]);
        }
        Ok(output)
    }
}

struct DirEntry {
    inode: u32,
    kind: u32,
    name: String,
}

struct PfsTree<'a> {
    image: InnerImage<'a>,
    block_size: u64,
    inode_size: usize,
    first_block_offset: usize,
    pointer_size: usize,
    pointer_stride: usize,
    inodes_per_block: u64,
    superroot_inode: u64,
}

impl<'a> PfsTree<'a> {
    fn new(mut image: InnerImage<'a>) -> Result<Self, Error> {
        let superblock = image.read(0, 0x50)?;
        if le64(&superblock, 0x08) != PFS_MAGIC {
            return Err(Error::unsupported("Unexpected PFS superblock"));
        }
        let mode = le16(&superblock, 0x1c);
        let signed = mode & PFS_MODE_SIGNED != 0;
        let wide = mode & PFS_MODE_64BIT != 0;
        let pointer_size = if wide { 8 } else { 4 };
        let digest_size = if signed { 32 } else { 0 };
        let pointer_stride = digest_size + pointer_size;
        let inode_size = INODE_HEADER_SIZE + 17 * pointer_stride;
        let block_size = le32(&superblock, 0x20) as u64;
        let inodes_per_block = block_size / inode_size as u64;
        if inodes_per_block == 0 {
            return Err(Error::unsupported("Unexpected PFS superblock"));
        }
        Ok(PfsTree {
            image,
            block_size,
            inode_size,
            first_block_offset: INODE_HEADER_SIZE + digest_size,
            pointer_size,
            pointer_stride,
            inodes_per_block,
            superroot_inode: le64(&superblock, 0x48),
        })
    }

    fn read_pointer(&self, raw: &[u8], offset: usize) -> u64 {
        if self.pointer_size == 8 {
            le64(raw, offset)
        } else {
            match le32(raw, offset) {
                u32::MAX => FLAT_BLOCK,
                value => value as u64,
            }
        }
    }

    fn inode(&mut self, number: u64) -> Result<Inode, Error> {
        let block = 1 + number / self.inodes_per_block;
        let offset = block
            .checked_mul(self.block_size)
            .and_then(|o| o.checked_add((number % self.inodes_per_block) * self.inode_size as u64))
            .ok_or_else(|| Error::unsupported("Unexpected PFS inode"))?;
        let raw = self.image.read(offset, self.inode_size as u64)?;
        Ok(Inode {
            size: le64(&raw, 0x08),
            blocks: le32(&raw, 0x60),
            first_block: self.read_pointer(&raw, self.first_block_offset),
            second_block: self.read_pointer(&raw, self.first_block_offset + self.pointer_stride),
        })
    }

    fn assert_contiguous(inode: &Inode) -> Result<(), Error> {
        if inode.blocks > 1
            && inode.second_block != 0
            && inode.second_block != FLAT_BLOCK
            && Some(inode.second_block) != inode.first_block.checked_add(1)
        {
            return Err(Error::unsupported(
                "PKG has a fragmented file, which is not supported",
            ));
        }
        Ok(())
    }

    /// The byte offset of an inode's data.
    fn data_offset(&self, inode: &Inode) -> Result<u64, Error> {
        inode
            .first_block
            .checked_mul(self.block_size)
            .ok_or_else(|| Error::unsupported("Unexpected PFS inode"))
    }

    fn entries(&mut self, inode: &Inode) -> Result<Vec<DirEntry>, Error> {
        Self::assert_contiguous(inode)?;
        let start = self.data_offset(inode)?;
        let data = self
            .image
            .read(start, inode.blocks as u64 * self.block_size)?;
        let block_size = self.block_size as usize;
        let mut entries = Vec::new();
        for block in 0..inode.blocks as usize {
            let block_start = block * block_size;
            let mut offset = 0usize;
            while offset + DIRENT_HEADER_SIZE <= block_size {
                let position = block_start + offset;
                let inode_number = le32(&data, position);
                let kind = le32(&data, position + 4);
                let name_length = le32(&data, position + 8) as usize;
                let entry_size = le32(&data, position + 12) as usize;
                if inode_number == 0 || entry_size == 0 {
                    break;
                }
                let name_start = (position + DIRENT_HEADER_SIZE).min(data.len());
                let name_end = (name_start + name_length).min(data.len());
                entries.push(DirEntry {
                    inode: inode_number,
                    kind,
                    name: String::from_utf8_lossy(&data[name_start..name_end]).into_owned(),
                });
                offset += entry_size;
            }
        }
        Ok(entries)
    }

    /// The files and folders under `uroot`.
    fn files(&mut self) -> Result<(Vec<PfsFile>, Vec<PathBuf>), Error> {
        let superroot = self.inode(self.superroot_inode)?;
        let uroot = self
            .entries(&superroot)?
            .into_iter()
            .find(|e| e.kind == DIRENT_DIRECTORY && e.name == "uroot")
            .ok_or_else(|| Error::unsupported("PKG has no game root"))?;
        let mut files = Vec::new();
        let mut directory_paths = Vec::new();
        let mut directories = vec![(uroot.inode, PathBuf::new())];
        let mut visited = HashSet::new();
        while let Some((inode_number, relative)) = directories.pop() {
            if !visited.insert(inode_number) {
                continue;
            }
            let inode = self.inode(inode_number as u64)?;
            for entry in self.entries(&inode)? {
                if entry.kind != DIRENT_FILE && entry.kind != DIRENT_DIRECTORY {
                    continue;
                }
                if !is_safe_name(&entry.name) {
                    return Err(Error::unsupported(format!(
                        "PKG has an unsafe file name: {}",
                        entry.name
                    )));
                }
                let relative_path = relative.join(&entry.name);
                if entry.kind == DIRENT_DIRECTORY {
                    directories.push((entry.inode, relative_path.clone()));
                    directory_paths.push(relative_path);
                } else {
                    files.push(PfsFile {
                        relative_path,
                        inode: self.inode(entry.inode as u64)?,
                    });
                }
            }
        }
        Ok((files, directory_paths))
    }

    fn copy_file(
        &mut self,
        file: &PfsFile,
        target: &Path,
        on_bytes: &mut dyn FnMut(u64) -> Result<(), Error>,
    ) -> Result<(), Error> {
        Self::assert_contiguous(&file.inode)?;
        let mut output = File::create(target)?;
        let start = self.data_offset(&file.inode)?;
        let mut done = 0u64;
        while done < file.inode.size {
            let count = self.block_size.min(file.inode.size - done);
            output.write_all(&self.image.read(start + done, count)?)?;
            done += count;
            on_bytes(count)?;
        }
        Ok(())
    }
}

/// The named system entries into `sce_sys`.
fn write_system_entries(
    file: &File,
    info: &Info,
    dk3: &[u8],
    system_directory: &Path,
) -> Result<(), Error> {
    for entry in &info.entries {
        let Some(name) = entry.name.as_deref() else {
            continue;
        };
        if entry.id < FIRST_GAME_DATA_ENTRY_ID {
            continue;
        }
        if entry.is_encrypted && !crypto::can_decrypt_entry(entry) {
            continue;
        }
        if !name.split('/').all(is_safe_name) {
            continue;
        }
        let target = name
            .split('/')
            .fold(system_directory.to_path_buf(), |path, part| path.join(part));
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if !entry.is_encrypted {
            std::fs::write(&target, read_exactly(file, entry.offset, entry.size)?)?;
            continue;
        }
        let aligned = entry.size.div_ceil(16) * 16;
        let data = read_exactly(file, entry.offset, aligned)?;
        let mut plain = crypto::decrypt_entry(entry, dk3, &data)?;
        plain.truncate(entry.size as usize);
        std::fs::write(&target, plain)?;
    }
    Ok(())
}

fn require_entry(info: &Info, id: u32) -> Result<&info::Entry, Error> {
    info.entry(id)
        .ok_or_else(|| Error::unsupported(format!("PKG has no entry {id}")))
}

/// dk3, the tree, its files and its folders.
type Listing<'a> = (Vec<u8>, PfsTree<'a>, Vec<PfsFile>, Vec<PathBuf>);

fn list_files<'a>(file: &'a File, info: &'a Info, keys: &Keys) -> Result<Listing<'a>, Error> {
    let entry_keys = require_entry(info, ENTRY_KEYS_ID)?;
    let image_key = require_entry(info, IMAGE_KEY_ID)?;
    let dk3 = crypto::decrypt_dk3(
        &read_exactly(file, entry_keys.offset, entry_keys.size)?,
        keys,
    )?;
    let ekpfs = crypto::decrypt_ekpfs(
        image_key,
        &dk3,
        &read_exactly(file, image_key.offset, image_key.size)?,
        keys,
    )?;
    let outer = OuterImage::new(file, info, &ekpfs)?;
    let pfsc = outer.find_pfsc()?;
    let mut tree = PfsTree::new(InnerImage::new(outer, pfsc)?)?;
    let (files, directories) = tree.files()?;
    Ok((dk3, tree, files, directories))
}

/// The files split by size the same way in every worker.
fn pick_shard(files: Vec<PfsFile>, shard: Shard) -> Vec<PfsFile> {
    if shard.count <= 1 {
        return files;
    }
    let mut loads = vec![0u64; shard.count];
    let mut by_size: Vec<(usize, PfsFile)> = files.into_iter().enumerate().collect();
    by_size.sort_by(|(ao, a), (bo, b)| b.inode.size.cmp(&a.inode.size).then(ao.cmp(bo)));
    let mut picked = Vec::new();
    for (_, file) in by_size {
        let lightest = (0..loads.len())
            .min_by_key(|&i| (loads[i], i))
            .expect("at least one shard");
        loads[lightest] += file.inode.size;
        if lightest == shard.index {
            picked.push(file);
        }
    }
    picked
}

pub fn extract(options: Options<'_>) -> Result<Extracted, Error> {
    let Options {
        pkg_path,
        output_directory,
        keys,
        shard,
        on_progress,
    } = options;
    let file = File::open(pkg_path)?;
    let info = info::read_info_from_file(&file)?;
    if info.is_delta_patch {
        return Err(Error::unsupported("Delta patches are not supported"));
    }
    let (total_bytes, file_count) = {
        let (dk3, mut tree, files, directories) = list_files(&file, &info, keys)?;
        let pkg_bytes: u64 = files.iter().map(|f| f.inode.size).sum();
        let shard_files = pick_shard(files, shard);
        let total_bytes: u64 = shard_files.iter().map(|f| f.inode.size).sum();
        let mut written_bytes = 0u64;
        on_progress(Progress {
            written_bytes,
            total_bytes,
            pkg_bytes,
        })?;
        std::fs::create_dir_all(output_directory)?;
        if shard.index == 0 {
            write_system_entries(&file, &info, &dk3, &output_directory.join("sce_sys"))?;
        }
        for directory in &directories {
            std::fs::create_dir_all(output_directory.join(directory))?;
        }
        for pfs_file in &shard_files {
            let target = output_directory.join(&pfs_file.relative_path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            tree.copy_file(pfs_file, &target, &mut |count| {
                written_bytes += count;
                on_progress(Progress {
                    written_bytes,
                    total_bytes,
                    pkg_bytes,
                })
            })?;
        }
        (total_bytes, shard_files.len())
    };
    Ok(Extracted {
        info,
        total_bytes,
        file_count,
    })
}
