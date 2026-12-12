//! Rockstar RAGE save building blocks shared by RDR2 and GTA V style saves: Jenkins
//! one-at-a-time hashes, the `RSAV` chunk directory with its `CHKS` checksums, and PSO frames
//! (`PSIN` data, `PMAP` block map, `PSCH` schema, `PSIG`). A PSO frame describes itself: every
//! structure, member, type and offset is in its schema, keyed by name hashes, so readers look
//! values up by name instead of by fixed offsets.
//!
//! Sources (format facts only, no code copied):
//! - Dxian998/RDR-Save-Crypto (MIT): RSAV header and the signed-byte Jenkins checksum.
//! - JuliPodie/rdr2-savegame-reader `Rdr2PcSaveCodec.cs` (MIT): CHKS seed 0x3FAC7125 and region.
//! - alexguirre/rage-parser-dumps (MIT): parMemberType and subtype numbering for RDR3.
//! - DanCarrillo11/UniversalSaveEditor docs/RDR2_FIELDS.md (GPL-3.0, facts only): PMAP origin,
//!   the 0x40 offset-extension bit and the extended pointer layout.

use std::collections::HashMap;
use std::sync::Arc;

/// Most blocks, structures and members a frame may declare; real saves use far fewer.
const MAX_BLOCKS: usize = 8192;
const MAX_STRUCTS: usize = 8192;
const MAX_MEMBERS: usize = 4096;
/// Most RSAV chunks; RDR2 writes one code chunk and nine script chunks.
const MAX_CHUNKS: usize = 64;
/// Schema member hash that marks the element description of the array that follows it.
const ARRAY_ITEM: u32 = 0x100;

/// Case-sensitive Jenkins one-at-a-time hash (parser structure and member names).
pub const fn joaat(text: &str) -> u32 {
    oaat_final(oaat_update(0, text.as_bytes(), false))
}

/// Lower-case Jenkins hash, how RAGE names items, stats, missions and models.
pub const fn joaat_lower(text: &str) -> u32 {
    oaat_final(oaat_update(0, text.as_bytes(), true))
}

const fn oaat_update(mut hash: u32, bytes: &[u8], lower: bool) -> u32 {
    let mut i = 0;
    while i < bytes.len() {
        let byte = if lower {
            bytes[i].to_ascii_lowercase()
        } else {
            bytes[i]
        };
        // Rockstar adds each byte as a signed char.
        hash = hash.wrapping_add(byte as i8 as i32 as u32);
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
        i += 1;
    }
    hash
}

const fn oaat_final(mut hash: u32) -> u32 {
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash.wrapping_add(hash << 15)
}

/// Signed-byte one-at-a-time over several parts, finalized once.
pub fn oaat(seed: u32, parts: &[&[u8]]) -> u32 {
    oaat_final(
        parts
            .iter()
            .fold(seed, |hash, part| oaat_update(hash, part, false)),
    )
}

/// One more finalize round on top of a running hash (the RDR2 header checksum chains two).
pub fn oaat_continue(hash: u32, part: &[u8]) -> u32 {
    oaat_final(oaat_update(hash, part, false))
}

pub fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        bytes.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

pub fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

pub fn be64(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(
        bytes.get(at..at.checked_add(8)?)?.try_into().ok()?,
    ))
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    crate::bytes::u32_le(bytes, at)
}

const CHKS_TAG: &[u8; 8] = b"CHKS\0\0\0\x14";
const CHKS_LEN: usize = 20;

/// One `CHKS` record: the region it covers ends with the record itself.
#[derive(Debug, Clone, Copy)]
pub struct Check {
    pub begin: usize,
    pub record: usize,
    pub valid: bool,
}

/// Finds every `CHKS` record after `from` and verifies it with `seed`. The region is the
/// `len` bytes that end with the record, hashed with the record's length and value zeroed.
pub fn checks(data: &[u8], from: usize, seed: u32) -> Vec<Check> {
    let mut out = Vec::new();
    let mut at = from;
    while out.len() < MAX_CHUNKS {
        let Some(record) = crate::bytes::find(data, CHKS_TAG, at) else {
            break;
        };
        let end = record + CHKS_LEN;
        let (Some(len), Some(stored), Some(tail)) = (
            be32(data, record + 8),
            be32(data, record + 12),
            data.get(record + 16..end),
        ) else {
            break;
        };
        let Some(begin) = end.checked_sub(len as usize).filter(|&b| b >= from) else {
            at = end;
            continue;
        };
        let Some(head) = data.get(begin..record + 8) else {
            break;
        };
        let value = oaat(seed, &[head, &[0; 8], tail]);
        out.push(Check {
            begin,
            record,
            valid: value == stored,
        });
        at = end;
    }
    out
}

/// One chunk of an `RSAV` directory: `CODE` (the engine's own state) or `Snnn` (a script's).
#[derive(Debug, Clone, Copy)]
pub struct Chunk {
    /// Where the chunk's PSO frame starts.
    pub payload: usize,
}

#[derive(Debug, Clone)]
pub struct Rsav {
    pub version: u32,
    pub chunks: Vec<Chunk>,
    /// Every chunk sits inside the file between its start and end tags.
    pub well_formed: bool,
}

/// Reads the `RSAV` directory at `base` (all little-endian, offsets relative to `base`).
pub fn rsav(data: &[u8], base: usize) -> Option<Rsav> {
    if data.get(base..base.checked_add(4)?)? != b"RSAV" {
        return None;
    }
    let version = le32(data, base + 4)?;
    let code_offset = le32(data, base + 8)? as usize;
    let code_len = le32(data, base + 12)? as usize;
    let count = le32(data, base + 16)? as usize;
    if count > MAX_CHUNKS {
        return None;
    }
    let mut entries = vec![(code_offset, code_len)];
    for n in 0..count {
        let slot = base + 20 + n * 16;
        entries.push((
            le32(data, slot + 8)? as usize,
            le32(data, slot + 12)? as usize,
        ));
    }
    let mut chunks = Vec::with_capacity(entries.len());
    let mut well_formed = true;
    for (n, (offset, len)) in entries.into_iter().enumerate() {
        let begin = base.checked_add(offset)?;
        let payload = begin.checked_add(16)?;
        let end = payload.checked_add(len)?;
        let (open, close): (&[u8], &[u8]) = if n == 0 {
            (b"CODE", b"ENDC")
        } else {
            (b"S", b"ENDS")
        };
        let tags_ok = data
            .get(begin..payload)
            .is_some_and(|tag| tag.starts_with(open))
            && data
                .get(end..end.saturating_add(16))
                .is_some_and(|tag| tag.starts_with(close));
        data.get(payload..end)?;
        well_formed &= tags_ok;
        chunks.push(Chunk { payload });
    }
    Some(Rsav {
        version,
        chunks,
        well_formed,
    })
}

#[derive(Debug, Clone, Copy)]
pub struct Member {
    pub hash: u32,
    pub kind: u8,
    pub sub: u8,
    pub offset: usize,
    pub reference: u32,
}

impl Member {
    /// The low six bits of the subtype byte are the parser subtype; 0x40 extends the offset.
    fn subtype(&self) -> u8 {
        self.sub & 0x3f
    }
}

#[derive(Debug, Clone)]
pub struct Struct {
    pub size: usize,
    /// Shared by every structure whose schema entry points at the same description.
    pub members: Arc<[Member]>,
}

#[derive(Debug, Clone, Copy)]
pub struct Block {
    pub type_hash: u32,
    pub start: usize,
    pub len: usize,
}

/// parMemberType values (RDR3 numbering).
pub mod kind {
    pub const BOOL: u8 = 0;
    pub const CHAR: u8 = 1;
    pub const UCHAR: u8 = 2;
    pub const SHORT: u8 = 3;
    pub const USHORT: u8 = 4;
    pub const INT: u8 = 5;
    pub const UINT: u8 = 6;
    pub const FLOAT: u8 = 7;
    pub const VECTOR3: u8 = 9;
    pub const STRING: u8 = 11;
    pub const STRUCT: u8 = 12;
    pub const ARRAY: u8 = 13;
    pub const ENUM: u8 = 14;
    pub const INT64: u8 = 31;
    pub const UINT64: u8 = 32;
}

/// One PSO frame. Offsets in `blocks` are absolute positions in the decrypted save.
pub struct Frame<'a> {
    data: &'a [u8],
    pub blocks: Vec<Block>,
    pub structs: HashMap<u32, Struct>,
    pub root: Option<usize>,
}

fn section(data: &[u8], at: usize, end: usize, tag: &[u8; 4]) -> Option<(usize, usize)> {
    if data.get(at..at.checked_add(4)?)? != tag {
        return None;
    }
    let size = be32(data, at + 4)? as usize;
    (size >= 8 && size <= end.checked_sub(at)?).then_some((at, size))
}

impl<'a> Frame<'a> {
    /// Parses the frame that starts at `start` (its `PSIN` tag) and ends before `end`.
    pub fn parse(data: &'a [u8], start: usize, end: usize) -> Option<Self> {
        if end > data.len() {
            return None;
        }
        let (_, psin_len) = section(data, start, end, b"PSIN")?;
        let (map_at, map_len) = section(data, start + psin_len, end, b"PMAP")?;
        let (schema_at, schema_len) = section(data, map_at + map_len, end, b"PSCH")?;

        let root = be32(data, map_at + 8)? as usize;
        let mut count = usize::from(be16(data, map_at + 12)?);
        let mut head = 16;
        if count == 0 {
            count = usize::from(be16(data, map_at + 16)?);
            head = 24;
        }
        if count > MAX_BLOCKS || head + count * 16 > map_len {
            return None;
        }
        let mut blocks = Vec::with_capacity(count);
        for n in 0..count {
            let entry = map_at + head + n * 16;
            let offset = be32(data, entry + 4)? as usize;
            let len = be32(data, entry + 12)? as usize;
            // Block offsets count from the PSIN tag and must stay inside PSIN.
            if offset < 8 || offset > psin_len || len > psin_len - offset {
                return None;
            }
            blocks.push(Block {
                type_hash: be32(data, entry)?,
                start: start + offset,
                len,
            });
        }

        let n = be32(data, schema_at + 8)? as usize;
        if n > MAX_STRUCTS || 12 + n * 8 > schema_len {
            return None;
        }
        let mut structs = HashMap::with_capacity(n);
        // Descriptions already read, by offset. Real schemas never overlap descriptions, so
        // their members fit in the schema; the budget stops a file that points many
        // structures at overlapping copies of one large description.
        let mut described: HashMap<usize, Arc<[Member]>> = HashMap::new();
        let mut budget = schema_len / 12;
        for i in 0..n {
            let index = schema_at + 12 + i * 8;
            let hash = be32(data, index)?;
            let offset = be32(data, index + 4)? as usize;
            if offset.checked_add(12)? > schema_len {
                return None;
            }
            let at = schema_at + offset;
            let desc = be32(data, at)?;
            // The top byte is 0 for structures and 1 for enums; enums are not needed.
            if desc >> 24 != 0 {
                continue;
            }
            let fields = (desc & 0xffff) as usize;
            if fields > MAX_MEMBERS || offset + 12 + fields * 12 > schema_len {
                return None;
            }
            if let Some(members) = described.get(&offset) {
                structs.insert(
                    hash,
                    Struct {
                        size: be32(data, at + 4)? as usize,
                        members: Arc::clone(members),
                    },
                );
                continue;
            }
            budget = budget.checked_sub(fields)?;
            let mut members = Vec::with_capacity(fields);
            for j in 0..fields {
                let m = at + 12 + j * 12;
                let sub = *data.get(m + 5)?;
                members.push(Member {
                    hash: be32(data, m)?,
                    kind: *data.get(m + 4)?,
                    sub,
                    offset: usize::from(be16(data, m + 6)?) | (usize::from(sub & 0x40) << 10),
                    reference: be32(data, m + 8)?,
                });
            }
            let members: Arc<[Member]> = members.into();
            described.insert(offset, Arc::clone(&members));
            structs.insert(
                hash,
                Struct {
                    size: be32(data, at + 4)? as usize,
                    members,
                },
            );
        }
        Some(Self {
            data,
            blocks,
            structs,
            root: (1..=count).contains(&root).then(|| root - 1),
        })
    }

    /// The first instance of a structure type, found through the block map.
    pub fn first(&self, type_hash: u32) -> Option<Obj<'_, 'a>> {
        let def = self.structs.get(&type_hash)?;
        let block = self
            .blocks
            .iter()
            .find(|block| block.type_hash == type_hash && block.len >= def.size)?;
        Some(Obj {
            frame: self,
            type_hash,
            at: block.start,
        })
    }

    /// Every instance of a structure type in the block map, bounded by `MAX_BLOCKS` per block.
    pub fn all(&self, type_hash: u32) -> Vec<Obj<'_, 'a>> {
        let Some(def) = self.structs.get(&type_hash).filter(|def| def.size > 0) else {
            return Vec::new();
        };
        self.blocks
            .iter()
            .filter(|block| block.type_hash == type_hash)
            .flat_map(|block| {
                (0..(block.len / def.size).min(MAX_BLOCKS)).map(move |n| Obj {
                    frame: self,
                    type_hash,
                    at: block.start + n * def.size,
                })
            })
            .collect()
    }

    pub fn root(&self) -> Option<Obj<'_, 'a>> {
        let block = self.blocks.get(self.root?)?;
        self.structs.get(&block.type_hash)?;
        Some(Obj {
            frame: self,
            type_hash: block.type_hash,
            at: block.start,
        })
    }

    /// Follows an 8-byte PSO pointer: the big-endian word holds the 1-based block in its low
    /// 12 bits and the low 12 offset bits in its top 12; the little-endian word after it holds
    /// the rest of the offset. Returns the target block and the absolute target position.
    fn pointer(&self, at: usize) -> Option<(Block, usize)> {
        let word = be32(self.data, at)?;
        let index = (word & 0xfff) as usize;
        if index == 0 {
            return None;
        }
        let high = le32(self.data, at + 4)? as usize;
        let offset = (word >> 20) as usize | high.checked_shl(12)?;
        let block = *self.blocks.get(index - 1)?;
        (offset <= block.len).then_some((block, block.start + offset))
    }

    fn element_size(&self, item: &Member) -> Option<usize> {
        Some(match item.kind {
            kind::BOOL | kind::CHAR | kind::UCHAR => 1,
            kind::SHORT | kind::USHORT => 2,
            kind::INT | kind::UINT | kind::FLOAT => 4,
            kind::INT64 | kind::UINT64 => 8,
            kind::VECTOR3 => 16,
            kind::STRING => match item.subtype() {
                7..=12 => 4,
                13 => 2,
                _ => return None,
            },
            kind::ENUM => match item.subtype() {
                0 => 8,
                1 => 4,
                2 => 2,
                _ => 1,
            },
            kind::STRUCT => match item.subtype() {
                0 => self.structs.get(&item.reference)?.size,
                _ => 8,
            },
            _ => return None,
        })
    }
}

/// A structure instance inside a frame.
#[derive(Clone, Copy)]
pub struct Obj<'f, 'a> {
    frame: &'f Frame<'a>,
    pub type_hash: u32,
    at: usize,
}

/// An array member: `count` elements of `item`, `stride` bytes apart from `base`.
#[derive(Clone, Copy)]
pub struct Array<'f, 'a> {
    frame: &'f Frame<'a>,
    item: Member,
    base: usize,
    stride: usize,
    pub count: usize,
}

impl<'f, 'a> Obj<'f, 'a> {
    /// Absolute position of the instance in the decrypted save.
    pub fn position(&self) -> usize {
        self.at
    }

    fn def(&self) -> Option<&'f Struct> {
        self.frame.structs.get(&self.type_hash)
    }

    /// The member called `name` (case-sensitive parser name) and its absolute position.
    fn member(&self, name: u32) -> Option<(usize, Member)> {
        let member = self
            .def()?
            .members
            .iter()
            .find(|member| member.hash == name && member.hash != ARRAY_ITEM)?;
        Some((self.at.checked_add(member.offset)?, *member))
    }

    fn data(&self) -> &'a [u8] {
        self.frame.data
    }

    pub fn u8(&self, name: u32) -> Option<u8> {
        let (at, member) = self.member(name)?;
        matches!(member.kind, kind::BOOL | kind::UCHAR | kind::CHAR)
            .then(|| self.data().get(at).copied())?
    }

    pub fn bool(&self, name: u32) -> Option<bool> {
        self.u8(name).map(|value| value != 0)
    }

    /// A 32-bit member read as unsigned: UINT, INT, hash strings and 32-bit enums.
    pub fn u32(&self, name: u32) -> Option<u32> {
        let (at, member) = self.member(name)?;
        let ok = match member.kind {
            kind::INT | kind::UINT | kind::FLOAT => true,
            kind::STRING => (7..=12).contains(&member.subtype()),
            kind::ENUM => member.subtype() == 1,
            _ => false,
        };
        ok.then(|| be32(self.data(), at))?
    }

    /// Any integer member (bool, 8 to 64 bits, enums) widened to i64; UINT stays unsigned.
    pub fn number(&self, name: u32) -> Option<i64> {
        let (at, member) = self.member(name)?;
        let data = self.data();
        Some(match member.kind {
            kind::BOOL | kind::UCHAR => i64::from(*data.get(at)?),
            kind::CHAR => i64::from(*data.get(at)? as i8),
            kind::SHORT => i64::from(be16(data, at)? as i16),
            kind::USHORT => i64::from(be16(data, at)?),
            kind::INT => i64::from(be32(data, at)? as i32),
            kind::UINT => i64::from(be32(data, at)?),
            kind::INT64 | kind::UINT64 => be64(data, at)? as i64,
            kind::ENUM => match member.subtype() {
                0 => be64(data, at)? as i64,
                1 => i64::from(be32(data, at)? as i32),
                2 => i64::from(be16(data, at)? as i16),
                _ => i64::from(*data.get(at)? as i8),
            },
            _ => return None,
        })
    }

    pub fn f32(&self, name: u32) -> Option<f32> {
        let (at, member) = self.member(name)?;
        (member.kind == kind::FLOAT)
            .then(|| be32(self.data(), at).map(f32::from_bits))?
            .filter(|value| value.is_finite())
    }

    pub fn i64(&self, name: u32) -> Option<i64> {
        let (at, member) = self.member(name)?;
        matches!(member.kind, kind::INT64 | kind::UINT64)
            .then(|| be64(self.data(), at).map(|value| value as i64))?
    }

    /// An inline structure member or the target of a structure pointer member.
    pub fn obj(&self, name: u32) -> Option<Obj<'f, 'a>> {
        let (at, member) = self.member(name)?;
        if member.kind != kind::STRUCT {
            return None;
        }
        if member.subtype() == 0 {
            let def = self.frame.structs.get(&member.reference)?;
            self.data().get(at..at.checked_add(def.size)?)?;
            return Some(Obj {
                frame: self.frame,
                type_hash: member.reference,
                at,
            });
        }
        let (block, target) = self.frame.pointer(at)?;
        let def = self.frame.structs.get(&block.type_hash)?;
        (target.checked_add(def.size)? <= block.start + block.len).then_some(Obj {
            frame: self.frame,
            type_hash: block.type_hash,
            at: target,
        })
    }

    /// An array member. Element descriptions sit in the schema entry the array references.
    pub fn array(&self, name: u32) -> Option<Array<'f, 'a>> {
        let def = self.def()?;
        let (at, member) = self.member(name)?;
        if member.kind != kind::ARRAY {
            return None;
        }
        let item = *def.members.get((member.reference & 0xffff) as usize)?;
        if item.hash != ARRAY_ITEM {
            return None;
        }
        let stride = self.frame.element_size(&item)?;
        let (base, count) = match member.subtype() {
            // atArray: pointer, u16 count, u16 capacity.
            0 => {
                let count = usize::from(be16(self.data(), at + 8)?);
                if count == 0 {
                    return Some(Array::empty(self.frame, item, stride));
                }
                let (block, target) = self.frame.pointer(at)?;
                let room = (block.start + block.len - target) / stride.max(1);
                (target, count.min(room))
            }
            // atArray with 32-bit count.
            5 => {
                let count = be32(self.data(), at + 8)? as usize;
                if count == 0 {
                    return Some(Array::empty(self.frame, item, stride));
                }
                let (block, target) = self.frame.pointer(at)?;
                let room = (block.start + block.len - target) / stride.max(1);
                (target, count.min(room))
            }
            // Fixed arrays keep their elements inline; the count is in the reference.
            1 | 4 => (at, (member.reference >> 16) as usize),
            _ => return None,
        };
        let count = count.min(self.data().len().saturating_sub(base) / stride.max(1));
        Some(Array {
            frame: self.frame,
            item,
            base,
            stride,
            count,
        })
    }
}

impl<'f, 'a> Array<'f, 'a> {
    fn empty(frame: &'f Frame<'a>, item: Member, stride: usize) -> Self {
        Self {
            frame,
            item,
            base: 0,
            stride,
            count: 0,
        }
    }

    /// Structure elements, following pointers for pointer arrays.
    pub fn objs(&self) -> impl Iterator<Item = Obj<'f, 'a>> + '_ {
        (0..self.count).filter_map(move |n| {
            let at = self.base + n * self.stride;
            if self.item.kind != kind::STRUCT {
                return None;
            }
            if self.item.subtype() == 0 {
                return Some(Obj {
                    frame: self.frame,
                    type_hash: self.item.reference,
                    at,
                });
            }
            let (block, target) = self.frame.pointer(at)?;
            let def = self.frame.structs.get(&block.type_hash)?;
            (target + def.size <= block.start + block.len).then_some(Obj {
                frame: self.frame,
                type_hash: block.type_hash,
                at: target,
            })
        })
    }

    /// 32-bit scalar elements (UINT, INT and hash strings).
    pub fn u32s(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.count).filter_map(move |n| {
            (self.stride == 4)
                .then(|| be32(self.frame.data, self.base + n * self.stride))
                .flatten()
        })
    }

    /// Byte elements.
    pub fn bytes(&self) -> Option<&'a [u8]> {
        (self.stride == 1).then(|| {
            self.frame
                .data
                .get(self.base..self.base + self.count)
                .unwrap_or_default()
        })
    }
}
