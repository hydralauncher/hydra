//! GTA V's PSO document (the decrypted save body): `PSIN` holds the data, `PMAP` cuts it into
//! typed blocks and `PSCH` describes every structure (member name hashes, types, offsets), so
//! values are found by name, not by fixed offsets. Names are case-sensitive Jenkins hashes:
//! engine structures use their parser names (`CStatsSaveStructure`), script data the names
//! the scripts registered (`FLOW_STRUCT`).
//!
//! This differs from the RDR2 frames in `formats::rage`: a pointer is one big-endian word with
//! the 1-based block in its low 12 bits and the offset in its high 20 bits, and the top two
//! bits of a member's subtype byte are bits 16-17 of its offset.
//!
//! Sources (facts only, no code copied): nikankad/GtaVEditor `Pso.cs` (Apache-2.0) for the
//! PMAP/PSCH layout, pointers and offset bits; alexguirre/rage-parser-dumps (MIT) for engine
//! structure and member names. Member type numbers were checked against the corpus.

use std::collections::HashMap;

use crate::formats::rage::be32;

/// Real saves have about 40 blocks and 430 structures.
const MAX_BLOCKS: usize = 4096;
const MAX_STRUCTS: usize = 8192;
const MAX_MEMBERS: usize = 8192;
/// Member hash that marks an array's element description.
const ARRAY_ITEM: u32 = 0x100;

/// parMemberType numbers as GTA V saves use them.
mod kind {
    pub const BOOL: u8 = 0;
    pub const I8: u8 = 1;
    pub const U8: u8 = 2;
    pub const I16: u8 = 3;
    pub const U16: u8 = 4;
    pub const I32: u8 = 5;
    pub const U32: u8 = 6;
    pub const F32: u8 = 7;
    pub const VEC2: u8 = 8;
    pub const VEC3: u8 = 9;
    pub const VEC4: u8 = 10;
    pub const STRING: u8 = 11;
    pub const STRUCT: u8 = 12;
    pub const ARRAY: u8 = 13;
    pub const ENUM: u8 = 14;
    pub const FLAGS: u8 = 15;
    pub const MAP: u8 = 16;
}

/// Bound on map entries read (vehicle mod maps hold 50).
const MAX_MAP_ENTRIES: usize = 256;

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    crate::formats::rage::be16(bytes, at)
}

#[derive(Debug, Clone, Copy)]
struct Member {
    hash: u32,
    kind: u8,
    sub: u8,
    offset: usize,
    reference: u32,
}

#[derive(Debug, Clone)]
struct StructDef {
    size: usize,
    members: Vec<Member>,
}

#[derive(Debug, Clone, Copy)]
struct Block {
    type_hash: u32,
    start: usize,
    len: usize,
}

pub struct Pso<'a> {
    /// The `PSIN` block from its tag on; block offsets count from the tag.
    data: &'a [u8],
    blocks: Vec<Block>,
    structs: HashMap<u32, StructDef>,
    root: usize,
}

impl<'a> Pso<'a> {
    /// `psin`, `pmap` and `psch` are (tag position, total length) inside `body`.
    pub fn parse(
        body: &'a [u8],
        psin: (usize, usize),
        pmap: (usize, usize),
        psch: (usize, usize),
    ) -> Option<Self> {
        let data = body.get(psin.0..psin.0.checked_add(psin.1)?)?;
        let map = body.get(pmap.0..pmap.0.checked_add(pmap.1)?)?;
        let schema = body.get(psch.0..psch.0.checked_add(psch.1)?)?;

        let root = be32(map, 8)? as usize;
        let count = usize::from(be16(map, 12)?);
        if count > MAX_BLOCKS || 16 + count * 16 > map.len() {
            return None;
        }
        let mut blocks = Vec::with_capacity(count);
        for n in 0..count {
            let entry = 16 + n * 16;
            let start = be32(map, entry + 4)? as usize;
            let len = be32(map, entry + 12)? as usize;
            if start < 8 || start > data.len() || len > data.len() - start {
                return None;
            }
            blocks.push(Block {
                type_hash: be32(map, entry)?,
                start,
                len,
            });
        }
        if !(1..=count).contains(&root) {
            return None;
        }

        let n = be32(schema, 8)? as usize;
        if n > MAX_STRUCTS || 12 + n * 8 > schema.len() {
            return None;
        }
        let mut structs = HashMap::with_capacity(n);
        let mut budget = MAX_MEMBERS * 16;
        for i in 0..n {
            let hash = be32(schema, 12 + i * 8)?;
            let at = be32(schema, 16 + i * 8)? as usize;
            let head = be32(schema, at)?;
            // The top byte is 0 for structures and 1 for enums; enums are not needed.
            if head >> 24 != 0 {
                continue;
            }
            let fields = (head & 0xffff) as usize;
            if fields > MAX_MEMBERS || fields > budget || at + 12 + fields * 12 > schema.len() {
                return None;
            }
            budget -= fields;
            let mut members = Vec::with_capacity(fields);
            for j in 0..fields {
                let m = at + 12 + j * 12;
                let sub = *schema.get(m + 5)?;
                members.push(Member {
                    hash: be32(schema, m)?,
                    kind: *schema.get(m + 4)?,
                    sub: sub & 0x3f,
                    offset: usize::from(be16(schema, m + 6)?) | usize::from(sub >> 6) << 16,
                    reference: be32(schema, m + 8)?,
                });
            }
            structs.insert(
                hash,
                StructDef {
                    size: be32(schema, at + 4)? as usize,
                    members,
                },
            );
        }
        Some(Self {
            data,
            blocks,
            structs,
            root: root - 1,
        })
    }

    pub fn root(&self) -> Option<Node<'_, 'a>> {
        let block = self.blocks.get(self.root)?;
        self.node(block.type_hash, block.start, block.start + block.len)
    }

    /// The first instance of a structure type, found through the block map.
    pub fn first(&self, type_hash: u32) -> Option<Node<'_, 'a>> {
        let block = self.blocks.iter().find(|b| b.type_hash == type_hash)?;
        self.node(type_hash, block.start, block.start + block.len)
    }

    fn node(&self, type_hash: u32, at: usize, limit: usize) -> Option<Node<'_, 'a>> {
        let def = self.structs.get(&type_hash)?;
        (at.checked_add(def.size)? <= limit.min(self.data.len())).then_some(Node {
            pso: self,
            def,
            at,
        })
    }

    /// An 8-byte pointer: block (1-based) in the low 12 bits of the first big-endian word,
    /// offset inside that block in its high 20 bits. Returns the block and target position.
    fn pointer(&self, at: usize) -> Option<(Block, usize)> {
        let word = be32(self.data, at)?;
        let index = (word & 0xfff) as usize;
        let block = *self.blocks.get(index.checked_sub(1)?)?;
        let offset = (word >> 12) as usize;
        (offset <= block.len).then_some((block, block.start + offset))
    }

    fn element_size(&self, item: &Member) -> Option<usize> {
        Some(match item.kind {
            kind::BOOL | kind::I8 | kind::U8 => 1,
            kind::I16 | kind::U16 => 2,
            kind::I32 | kind::U32 | kind::F32 | kind::ENUM | kind::FLAGS => 4,
            kind::VEC2 => 8,
            kind::VEC3 | kind::VEC4 => 16,
            kind::STRUCT if item.sub == 0 => self.structs.get(&item.reference)?.size,
            kind::STRUCT => 8,
            _ => return None,
        })
    }
}

/// A structure instance.
#[derive(Clone, Copy)]
pub struct Node<'p, 'a> {
    pso: &'p Pso<'a>,
    def: &'p StructDef,
    at: usize,
}

/// A scalar member value.
#[derive(Debug, Clone, Copy)]
pub enum Value {
    Int(i64),
    Float(f32),
}

impl Value {
    pub fn as_int(self) -> Option<i64> {
        match self {
            Value::Int(value) => Some(value),
            Value::Float(_) => None,
        }
    }

    pub fn as_float(self) -> Option<f64> {
        match self {
            Value::Float(value) if value.is_finite() => Some(f64::from(value)),
            _ => None,
        }
    }
}

impl<'p, 'a> Node<'p, 'a> {
    /// The structure's size in bytes.
    pub fn size(&self) -> usize {
        self.def.size
    }

    fn member(&self, name: u32) -> Option<(usize, Member)> {
        let member = self
            .def
            .members
            .iter()
            .find(|member| member.hash == name && member.hash != ARRAY_ITEM)?;
        Some((self.at.checked_add(member.offset)?, *member))
    }

    fn scalar(&self, at: usize, member: &Member) -> Option<Value> {
        let data = self.pso.data;
        Some(match member.kind {
            kind::BOOL | kind::U8 => Value::Int(i64::from(*data.get(at)?)),
            kind::I8 => Value::Int(i64::from(*data.get(at)? as i8)),
            kind::I16 => Value::Int(i64::from(be16(data, at)? as i16)),
            kind::U16 => Value::Int(i64::from(be16(data, at)?)),
            kind::I32 | kind::ENUM => Value::Int(i64::from(be32(data, at)? as i32)),
            kind::U32 | kind::FLAGS => Value::Int(i64::from(be32(data, at)?)),
            kind::F32 => Value::Float(f32::from_bits(be32(data, at)?)),
            _ => return None,
        })
    }

    pub fn value(&self, name: u32) -> Option<Value> {
        let (at, member) = self.member(name)?;
        self.scalar(at, &member)
    }

    /// Any integer member widened to i64 (u32 stays unsigned).
    pub fn int(&self, name: u32) -> Option<i64> {
        self.value(name)?.as_int()
    }

    pub fn float(&self, name: u32) -> Option<f64> {
        self.value(name)?.as_float()
    }

    /// A vector member's first three components.
    pub fn vec3(&self, name: u32) -> Option<[f64; 3]> {
        let (at, member) = self.member(name)?;
        if !matches!(member.kind, kind::VEC3 | kind::VEC4) {
            return None;
        }
        let mut out = [0.0; 3];
        for (n, value) in out.iter_mut().enumerate() {
            let float = f32::from_bits(be32(self.pso.data, at + n * 4)?);
            *value = f64::from(float.is_finite().then_some(float)?);
        }
        Some(out)
    }

    /// An inline text member (script `TEXT_LABEL`s): printable ASCII up to the first zero, at
    /// most `max` bytes.
    pub fn text(&self, name: u32, max: usize) -> Option<String> {
        let (at, member) = self.member(name)?;
        if member.kind != kind::STRING || member.sub != 0 {
            return None;
        }
        let bytes = self.pso.data.get(at..)?;
        let bytes = &bytes[..bytes.len().min(max)];
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let text = bytes.get(..end)?;
        (!text.is_empty() && text.iter().all(|b| b.is_ascii_graphic() || *b == b' '))
            .then(|| String::from_utf8_lossy(text).into_owned())
    }

    /// An inline structure member or the target of a structure pointer.
    pub fn child(&self, name: u32) -> Option<Node<'p, 'a>> {
        let (at, member) = self.member(name)?;
        if member.kind != kind::STRUCT {
            return None;
        }
        if member.sub == 0 {
            return self.pso.node(member.reference, at, self.pso.data.len());
        }
        let (block, target) = self.pso.pointer(at)?;
        self.pso
            .node(block.type_hash, target, block.start + block.len)
    }

    /// A map of hash keys to byte values (`atBinaryMap`, as vehicle mods use): the entry
    /// pointer sits 8 bytes into the member and the u16 count 16 bytes in; each 8-byte entry
    /// is a big-endian key and a value byte.
    pub fn byte_map(&self, name: u32) -> Vec<(u32, u8)> {
        let Some((at, member)) = self.member(name) else {
            return Vec::new();
        };
        if member.kind != kind::MAP {
            return Vec::new();
        }
        let data = self.pso.data;
        let (Some(count), Some((block, target))) = (
            at.checked_add(16).and_then(|count_at| be16(data, count_at)),
            at.checked_add(8)
                .and_then(|pointer_at| self.pso.pointer(pointer_at)),
        ) else {
            return Vec::new();
        };
        let room = (block.start + block.len).saturating_sub(target) / 8;
        (0..usize::from(count).min(room).min(MAX_MAP_ENTRIES))
            .filter_map(|n| {
                let entry = target + n * 8;
                Some((be32(data, entry)?, *data.get(entry + 4)?))
            })
            .collect()
    }

    /// Follows a path of member names.
    pub fn path(&self, names: &[u32]) -> Option<Node<'p, 'a>> {
        names.iter().try_fold(*self, |node, &name| node.child(name))
    }

    /// Every member in storage order (array element descriptions left out).
    fn ordered(&self) -> Vec<Member> {
        let mut members: Vec<Member> = self
            .def
            .members
            .iter()
            .filter(|member| member.hash != ARRAY_ITEM)
            .copied()
            .collect();
        members.sort_by_key(|member| member.offset);
        members
    }

    /// Scalar members in storage order: how scripts store fixed arrays (one member per
    /// element, often with no known name).
    pub fn scalars(&self) -> Vec<Value> {
        self.ordered()
            .iter()
            .filter_map(|member| self.scalar(self.at.checked_add(member.offset)?, member))
            .collect()
    }

    /// Inline structure members in storage order, with their name hashes.
    pub fn structs(&self) -> Vec<(u32, Node<'p, 'a>)> {
        self.ordered()
            .iter()
            .filter(|member| member.kind == kind::STRUCT && member.sub == 0)
            .filter_map(|member| {
                let node = self.pso.node(
                    member.reference,
                    self.at.checked_add(member.offset)?,
                    self.pso.data.len(),
                )?;
                Some((member.hash, node))
            })
            .collect()
    }

    /// Names of every member (array element descriptions left out).
    pub fn member_names(&self) -> impl Iterator<Item = u32> + '_ {
        self.def
            .members
            .iter()
            .map(|member| member.hash)
            .filter(|&hash| hash != ARRAY_ITEM)
    }

    /// A dynamic array (`atArray`: pointer, u16 count) or an inline fixed array.
    pub fn array(&self, name: u32) -> Option<Array<'p, 'a>> {
        let (at, member) = self.member(name)?;
        if member.kind != kind::ARRAY {
            return None;
        }
        let item = *self.def.members.get((member.reference & 0xffff) as usize)?;
        if item.hash != ARRAY_ITEM {
            return None;
        }
        let stride = self.pso.element_size(&item)?.max(1);
        let (base, count) = match member.sub {
            0 => {
                let count = usize::from(be16(self.pso.data, at + 8)?);
                if count == 0 {
                    (0, 0)
                } else {
                    let (block, target) = self.pso.pointer(at)?;
                    (
                        target,
                        count.min((block.start + block.len - target) / stride),
                    )
                }
            }
            1 | 4 => (at, (member.reference >> 16) as usize),
            _ => return None,
        };
        let count = count.min(self.pso.data.len().saturating_sub(base) / stride);
        Some(Array {
            pso: self.pso,
            item,
            base,
            stride,
            count,
        })
    }
}

#[derive(Clone, Copy)]
pub struct Array<'p, 'a> {
    pso: &'p Pso<'a>,
    item: Member,
    base: usize,
    stride: usize,
    pub count: usize,
}

impl<'p, 'a> Array<'p, 'a> {
    /// Structure elements (inline or through pointers).
    pub fn nodes(&self) -> impl Iterator<Item = Node<'p, 'a>> + '_ {
        (0..self.count).filter_map(move |n| {
            let at = self.base + n * self.stride;
            if self.item.kind != kind::STRUCT {
                return None;
            }
            if self.item.sub == 0 {
                return self.pso.node(self.item.reference, at, self.pso.data.len());
            }
            let (block, target) = self.pso.pointer(at)?;
            self.pso
                .node(block.type_hash, target, block.start + block.len)
        })
    }

    /// Byte elements.
    pub fn bytes(&self) -> Option<&'a [u8]> {
        if self.stride != 1 || !matches!(self.item.kind, kind::U8 | kind::I8 | kind::BOOL) {
            return None;
        }
        self.pso.data.get(self.base..self.base + self.count)
    }

    /// 32-bit unsigned elements.
    pub fn u32s(&self) -> Vec<u32> {
        if self.stride != 4 || !matches!(self.item.kind, kind::U32 | kind::I32) {
            return Vec::new();
        }
        (0..self.count)
            .filter_map(|n| be32(self.pso.data, self.base + n * 4))
            .collect()
    }
}
