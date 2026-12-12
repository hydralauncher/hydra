//! The body inside a `SAVE` container: Pearl Abyss's reflection serializer,
//! which writes its own type table, so one reader walks every patch's saves
//! and fields are found by name.
//!
//! Layout (little-endian):
//! - `FF FF`, u32 metadata version (4), u64 reflection hash, u32
//!   serialization version (15), u16 type count.
//! - Per type: name, u16 field count, then per field its name, its type
//!   name, u16 kind, u16 size and u32 flags. Strings are a u32 length and
//!   that many bytes.
//! - u32 object-name count (0), u32 block count, u32 body length.
//! - One 20-byte entry per block: u32 type, eight `FF` bytes, u32 offset, u32
//!   size. Blocks follow one another and end at the end of the body.
//!
//! Field encoding by kind (absent fields of kinds 0, 1, 2, 4 and 5 take no
//! bytes):
//!
//! | Kind | What           | Absent | Present                                |
//! |------|----------------|--------|----------------------------------------|
//! | 0, 2 | fixed, enum    |        | `size` bytes                           |
//! | 1    | inline array   |        | u32 count, count × `size` bytes        |
//! | 3    | array          | `01`   | `00`, u32 count, count × `size` bytes  |
//! | 4    | object         |        | object                                 |
//! | 5    | optional       |        | `01`, object                           |
//! | 6    | object list    | `01`   | `00`, u32 count, 13 zero bytes, objects|
//! | 7    | indexed list   | `01`   | `00`, u32 count, `00`, u32 next id, 8 zero bytes, objects |
//!
//! A block is a u16 mask size, the presence mask (one bit per field), u32 0,
//! then its fields. An object is a u16 mask size, the mask, u16 type, `00`,
//! an 8-byte id (all `FF` outside indexed lists), the u32 offset of its
//! payload (the next byte), then the payload: u32 0, the fields, u32 payload
//! size. Every byte is accounted for.
//!
//! Released game versions wrote some `MissionStateData` rows without the
//! markers of their absent arrays; only the payload size ends them. Such a
//! row keeps the fixed fields before its first variable-size one and is
//! counted as damaged.
//!
//! The layout follows geonuz/crimson-desert-save-editor (MIT,
//! `ParcReader.cs`), with the header from LukeFZ/pycrimson (MIT); the code is
//! our own.

use crate::bytes::Reader;

/// The `FF FF` that opens a body.
const MARKER: u16 = 0xFFFF;
/// The header's metadata version.
const METADATA_VERSION: u32 = 4;
/// The header's serialization version.
const SERIALIZATION_VERSION: u32 = 15;
/// Types in the type table; real saves declare a few hundred.
const MAX_TYPES: usize = 2048;
/// Fields per type.
const MAX_FIELDS: usize = 512;
/// Bytes per type, field or object name.
const MAX_NAME: usize = 256;
/// Entries in the object-name table (0 on real saves).
const MAX_OBJECT_NAMES: usize = 4096;
/// Entries in the block table.
pub const MAX_BLOCKS: usize = 65_536;
/// Bytes per block-table entry: u32 type, eight `FF` bytes, u32 offset, u32
/// size.
const BLOCK_ENTRY: usize = 20;
/// The eight `FF` bytes of every block-table entry.
const BLOCK_ENTRY_FILL: u64 = u64::MAX;
/// Objects nested in objects.
const MAX_DEPTH: u32 = 64;

/// Field kinds as the type table declares them (see the table above).
pub const KIND_FIXED: u16 = 0;
pub const KIND_INLINE_ARRAY: u16 = 1;
pub const KIND_ENUM: u16 = 2;
pub const KIND_ARRAY: u16 = 3;
pub const KIND_OBJECT: u16 = 4;
pub const KIND_OPTIONAL: u16 = 5;
pub const KIND_LIST: u16 = 6;
pub const KIND_INDEXED_LIST: u16 = 7;
/// The size [`Body::field`] is given for an object or list field (kinds 4
/// to 7), whose declared size it does not check.
pub const UNSIZED: u16 = 0;

/// Presence-mask bits per byte, one bit per field.
const BITS_PER_BYTE: usize = 8;
/// The u16 mask size before every mask, in bytes.
const MASK_SIZE_BYTES: usize = size_of::<u16>();
/// The u32 0 after a block's mask and at the start of an object's payload,
/// in bytes.
const LEAD_ZERO: usize = size_of::<u32>();
/// The u32 payload size that ends an object, in bytes.
const TRAILER: usize = size_of::<u32>();
/// The u32 element count of an array, in bytes.
const COUNT_BYTES: usize = size_of::<u32>();
/// An object's header after its mask: u16 type, a `00` byte at 2, the 8-byte
/// id at 3, the u32 offset of its payload at 11; 15 bytes in all.
const OBJECT_ZERO_AT: usize = 2;
const OBJECT_ID_AT: usize = 3;
const OBJECT_ID_BYTES: usize = 8;
const OBJECT_PAYLOAD_AT: usize = 11;
const OBJECT_HEADER: usize = 15;
/// Every byte of an object's id outside indexed lists.
const BLANK_ID_BYTE: u8 = 0xFF;
/// The byte before an array or list (kinds 3, 6 and 7) that is absent, and
/// the one before it when present.
const ARRAY_ABSENT: u8 = 1;
const ARRAY_PRESENT: u8 = 0;
/// The byte before a present optional object (kind 5).
const OPTIONAL_PRESENT: u8 = 1;
/// Bytes a list element takes at least (an object with an empty mask).
const MIN_OBJECT: usize = 18;
/// A list's header: the `00` marker, its u32 count at byte 1, then 13 zero
/// bytes from byte 5. An indexed list has a `00` at byte 5, its u32 next id,
/// and 8 zero bytes from byte 10.
const LIST_HEADER: usize = 18;
const LIST_COUNT_AT: usize = 1;
const LIST_TAIL_AT: usize = 5;
const INDEXED_LIST_ZEROS_AT: usize = 10;
const DAMAGED_ROW_TYPE: &str = "MissionStateData";
/// A damaged row's size is looked for this far; a real row is under 200
/// bytes.
const MAX_DAMAGED_ROW: usize = 4096;
/// Rows reserved up front for a list; longer ones grow as read.
const MAX_LIST_RESERVE: usize = 4096;

pub struct Type<'a> {
    pub name: &'a str,
    pub fields: Vec<Field<'a>>,
}

impl Type<'_> {
    fn mask_size(&self) -> usize {
        self.fields.len().div_ceil(BITS_PER_BYTE)
    }
}

pub struct Field<'a> {
    pub name: &'a str,
    pub kind: u16,
    pub size: u16,
}

#[derive(Debug, Clone, Copy)]
pub struct Block {
    pub ty: u16,
    pub offset: usize,
    pub size: usize,
}

pub struct Body<'a> {
    pub bytes: &'a [u8],
    pub types: Vec<Type<'a>>,
    pub blocks: Vec<Block>,
}

/// Reads the header, the type table and the block table; checks that the
/// blocks tile the body.
pub fn parse(bytes: &[u8]) -> Option<Body<'_>> {
    let mut reader = Reader::new(bytes);
    if reader.u16()? != MARKER || reader.u32()? != METADATA_VERSION {
        return None;
    }
    reader.u64()?;
    if reader.u32()? != SERIALIZATION_VERSION {
        return None;
    }
    let type_count = usize::from(reader.u16()?);
    if type_count == 0 || type_count > MAX_TYPES {
        return None;
    }
    let mut types = Vec::with_capacity(type_count);
    for _ in 0..type_count {
        let name = string(&mut reader)?;
        let field_count = usize::from(reader.u16()?);
        if field_count > MAX_FIELDS {
            return None;
        }
        let mut fields = Vec::with_capacity(field_count);
        for _ in 0..field_count {
            let name = string(&mut reader)?;
            // The field's type name; kind and size say all the reader needs.
            string(&mut reader)?;
            let kind = reader.u16()?;
            let size = reader.u16()?;
            reader.u32()?;
            if kind > KIND_INDEXED_LIST || (matches!(kind, KIND_FIXED | KIND_ENUM) && size == 0) {
                return None;
            }
            fields.push(Field { name, kind, size });
        }
        types.push(Type { name, fields });
    }
    let names = usize::try_from(reader.u32()?).ok()?;
    if names > MAX_OBJECT_NAMES {
        return None;
    }
    for _ in 0..names {
        string(&mut reader)?;
    }
    let block_count = usize::try_from(reader.u32()?).ok()?;
    let length = usize::try_from(reader.u32()?).ok()?;
    if block_count == 0
        || block_count > MAX_BLOCKS
        || length != bytes.len()
        || block_count > reader.remaining() / BLOCK_ENTRY
    {
        return None;
    }
    let mut end = reader.pos().checked_add(block_count * BLOCK_ENTRY)?;
    let mut blocks = Vec::with_capacity(block_count);
    for _ in 0..block_count {
        let ty = reader.u32()?;
        if reader.u64()? != BLOCK_ENTRY_FILL {
            return None;
        }
        let offset = usize::try_from(reader.u32()?).ok()?;
        let size = usize::try_from(reader.u32()?).ok()?;
        let ty = u16::try_from(ty)
            .ok()
            .filter(|&ty| usize::from(ty) < types.len())?;
        if offset != end || size == 0 || size > bytes.len().checked_sub(offset)? {
            return None;
        }
        blocks.push(Block { ty, offset, size });
        end = offset + size;
    }
    (end == bytes.len()).then_some(Body {
        bytes,
        types,
        blocks,
    })
}

fn string<'a>(reader: &mut Reader<'a>) -> Option<&'a str> {
    let len = usize::try_from(reader.u32()?).ok()?;
    if len > MAX_NAME {
        return None;
    }
    std::str::from_utf8(reader.take(len)?).ok()
}

/// One decoded field.
#[derive(Debug, Default)]
pub enum Value<'a> {
    #[default]
    Absent,
    /// Kinds 0 and 2.
    Fixed(&'a [u8]),
    /// Kinds 1 and 3 (checked, not kept: no array is read).
    Array,
    /// Kinds 4 and 5.
    Object(Box<Object<'a>>),
    /// Kinds 6 and 7.
    List(Vec<Object<'a>>),
    /// An object (count 1) or list walked and checked but not kept: its
    /// field is not one the reader asked for.
    Skipped(u32),
}

/// A row read without its array markers (see the module comment) holds
/// only the fixed fields before its first variable-size field.
#[derive(Debug)]
pub struct Object<'a> {
    pub ty: u16,
    /// One per field of the type, in schema order.
    pub values: Vec<Value<'a>>,
}

impl<'a> Body<'a> {
    pub fn type_index(&self, name: &str) -> Option<u16> {
        self.types
            .iter()
            .position(|ty| ty.name == name)
            .and_then(|index| u16::try_from(index).ok())
    }

    /// Index of field `name` in type `ty` when it has the expected kind (0
    /// and 2 count as one) and, for kinds 0 to 3, the expected size.
    pub fn field(&self, ty: u16, name: &str, kind: u16, size: u16) -> Option<usize> {
        let fields = &self.types.get(usize::from(ty))?.fields;
        let index = fields.iter().position(|field| field.name == name)?;
        let field = &fields[index];
        let fixed = |kind: u16| matches!(kind, KIND_FIXED | KIND_ENUM);
        let same_kind = field.kind == kind || (fixed(kind) && fixed(field.kind));
        let same_size = kind > KIND_ARRAY || field.size == size;
        (same_kind && same_size).then_some(index)
    }

    /// Decodes the block of type `name`: `Some(None)` when the body has
    /// none. Objects and lists are kept only under fields named in `keep`;
    /// the rest are walked and checked the same way, then dropped. `None`
    /// when the block breaks the layout or the type has several blocks (one
    /// on every real save).
    pub fn read_block(
        &self,
        name: &str,
        keep: &[&str],
        budget: &mut Budget,
    ) -> Option<Option<Object<'a>>> {
        let Some(ty) = self.type_index(name) else {
            return Some(None);
        };
        let mut blocks = self.blocks.iter().filter(|block| block.ty == ty);
        let Some(block) = blocks.next() else {
            return Some(None);
        };
        if blocks.next().is_some() {
            return None;
        }
        let mut walker = Walker {
            body: self,
            budget,
            keep,
        };
        walker.block(*block).map(Some)
    }
}

/// Caps on one file's decoding: objects walked, values built and damaged
/// rows accepted. `values` bounds memory: every built object takes one value
/// per field its type declares, which the file chooses.
pub struct Budget {
    pub objects: usize,
    pub values: usize,
    pub damaged_rows: u32,
}

struct Walker<'b, 'a> {
    body: &'b Body<'a>,
    budget: &'b mut Budget,
    keep: &'b [&'b str],
}

impl<'a> Walker<'_, 'a> {
    fn bytes(&self) -> &'a [u8] {
        self.body.bytes
    }

    fn u16(&self, at: usize) -> Option<u16> {
        crate::bytes::u16_le(self.body.bytes, at)
    }

    fn u32(&self, at: usize) -> Option<usize> {
        crate::bytes::u32_le(self.body.bytes, at).and_then(|value| usize::try_from(value).ok())
    }

    fn block(&mut self, block: Block) -> Option<Object<'a>> {
        let ty = self.body.types.get(usize::from(block.ty))?;
        let end = block.offset.checked_add(block.size)?;
        let mask_size = ty.mask_size();
        if usize::from(self.u16(block.offset)?) != mask_size {
            return None;
        }
        let mask = block.offset + MASK_SIZE_BYTES;
        if self.u32(mask.checked_add(mask_size)?)? != 0 {
            return None;
        }
        let (values, stop) =
            self.fields(block.ty, mask, mask + mask_size + LEAD_ZERO, end, 0, true)?;
        (stop == end).then_some(Object {
            ty: block.ty,
            values,
        })
    }

    /// An object header at `start`: type, mask offset and payload offset.
    fn header(&self, start: usize, limit: usize, indexed: bool) -> Option<(u16, usize, usize)> {
        let mask_size = usize::from(self.u16(start)?);
        let mask = start + MASK_SIZE_BYTES;
        let header = mask.checked_add(mask_size)?;
        let payload = header.checked_add(OBJECT_HEADER)?;
        if payload.checked_add(LEAD_ZERO)? > limit {
            return None;
        }
        let ty = self.u16(header)?;
        let definition = self.body.types.get(usize::from(ty))?;
        let bytes = self.bytes();
        let id = header + OBJECT_ID_AT;
        let id_blank = bytes
            .get(id..id + OBJECT_ID_BYTES)?
            .iter()
            .all(|&b| b == BLANK_ID_BYTE);
        let valid = mask_size == definition.mask_size()
            && *bytes.get(header + OBJECT_ZERO_AT)? == 0
            && (indexed || id_blank)
            && self.u32(header + OBJECT_PAYLOAD_AT)? == payload
            && self.u32(payload)? == 0;
        valid.then_some((ty, mask, payload))
    }

    fn object(
        &mut self,
        start: usize,
        limit: usize,
        indexed: bool,
        depth: u32,
        build: bool,
    ) -> Option<(Object<'a>, usize)> {
        if depth >= MAX_DEPTH {
            return None;
        }
        self.budget.objects = self.budget.objects.checked_sub(1)?;
        let (ty, mask, payload) = self.header(start, limit, indexed)?;
        let (values, end) = self.fields(ty, mask, payload + LEAD_ZERO, limit, depth, build)?;
        if end.checked_add(TRAILER)? > limit || self.u32(end)? != end - payload {
            return None;
        }
        Some((Object { ty, values }, end + TRAILER))
    }

    /// A row written without its absent-array markers: ends at the first
    /// u32 equal to its payload size.
    fn damaged_row(
        &mut self,
        start: usize,
        limit: usize,
        build: bool,
    ) -> Option<(Object<'a>, usize)> {
        let (ty, mask, payload) = self.header(start, limit, false)?;
        if self.body.types.get(usize::from(ty))?.name != DAMAGED_ROW_TYPE {
            return None;
        }
        self.budget.damaged_rows = self.budget.damaged_rows.checked_sub(1)?;
        let mut end = payload + LEAD_ZERO;
        let scan_limit = limit.min(end.checked_add(MAX_DAMAGED_ROW)?);
        loop {
            if end.checked_add(TRAILER)? > scan_limit {
                return None;
            }
            if self.u32(end)? == end - payload {
                break;
            }
            end += 1;
        }
        if !build {
            return Some((
                Object {
                    ty,
                    values: Vec::new(),
                },
                end + TRAILER,
            ));
        }
        let definition = self.body.types.get(usize::from(ty))?;
        self.budget.values = self.budget.values.checked_sub(definition.fields.len())?;
        let mut values = Vec::with_capacity(definition.fields.len());
        let mut cursor = payload + LEAD_ZERO;
        let mut lost = false;
        for (index, field) in definition.fields.iter().enumerate() {
            let present = self.bit(mask, index)?;
            if !present || lost {
                values.push(Value::Absent);
                continue;
            }
            let size = usize::from(field.size);
            if !matches!(field.kind, KIND_FIXED | KIND_ENUM) || cursor + size > end {
                lost = true;
                values.push(Value::Absent);
                continue;
            }
            values.push(Value::Fixed(self.bytes().get(cursor..cursor + size)?));
            cursor += size;
        }
        Some((Object { ty, values }, end + TRAILER))
    }

    fn bit(&self, mask: usize, index: usize) -> Option<bool> {
        let byte = self.bytes().get(mask + index / BITS_PER_BYTE)?;
        Some(byte & (1 << (index % BITS_PER_BYTE)) != 0)
    }

    fn marker(&self, at: usize, limit: usize, expected: u8) -> Option<usize> {
        (at < limit && *self.bytes().get(at)? == expected).then_some(at + 1)
    }

    fn fields(
        &mut self,
        ty: u16,
        mask: usize,
        mut cursor: usize,
        limit: usize,
        depth: u32,
        build: bool,
    ) -> Option<(Vec<Value<'a>>, usize)> {
        let body = self.body;
        let definition = body.types.get(usize::from(ty))?;
        if build {
            self.budget.values = self.budget.values.checked_sub(definition.fields.len())?;
        }
        let mut values = Vec::with_capacity(if build { definition.fields.len() } else { 0 });
        for (index, field) in definition.fields.iter().enumerate() {
            let size = usize::from(field.size);
            if !self.bit(mask, index)? {
                if matches!(field.kind, KIND_ARRAY | KIND_LIST | KIND_INDEXED_LIST) {
                    cursor = self.marker(cursor, limit, ARRAY_ABSENT)?;
                }
                if build {
                    values.push(Value::Absent);
                }
                continue;
            }
            let keep = build && self.keep.contains(&field.name);
            let value = match field.kind {
                KIND_FIXED | KIND_ENUM => {
                    let end = cursor.checked_add(size).filter(|&end| end <= limit)?;
                    let value = Value::Fixed(self.bytes().get(cursor..end)?);
                    cursor = end;
                    value
                }
                KIND_INLINE_ARRAY | KIND_ARRAY => {
                    if field.kind == KIND_ARRAY {
                        cursor = self.marker(cursor, limit, ARRAY_PRESENT)?;
                    }
                    let count = self.u32(cursor)?;
                    let start = cursor.checked_add(COUNT_BYTES)?;
                    let end = count
                        .checked_mul(size)
                        .and_then(|len| start.checked_add(len))
                        .filter(|&end| end <= limit)?;
                    cursor = end;
                    Value::Array
                }
                KIND_OBJECT | KIND_OPTIONAL => {
                    if field.kind == KIND_OPTIONAL {
                        cursor = self.marker(cursor, limit, OPTIONAL_PRESENT)?;
                    }
                    let (object, end) = self.object(cursor, limit, false, depth + 1, keep)?;
                    cursor = end;
                    if keep {
                        Value::Object(Box::new(object))
                    } else {
                        Value::Skipped(1)
                    }
                }
                KIND_LIST | KIND_INDEXED_LIST => {
                    let indexed = field.kind == KIND_INDEXED_LIST;
                    let (list, end) = self.list(cursor, limit, indexed, depth, keep)?;
                    cursor = end;
                    list
                }
                _ => return None,
            };
            if build {
                values.push(value);
            }
        }
        Some((values, cursor))
    }

    /// A list: its objects when `build`, else only its count.
    fn list(
        &mut self,
        start: usize,
        limit: usize,
        indexed: bool,
        depth: u32,
        build: bool,
    ) -> Option<(Value<'a>, usize)> {
        let header_end = start.checked_add(LIST_HEADER).filter(|&end| end <= limit)?;
        let header = self.bytes().get(start..header_end)?;
        let count = self.u32(start + LIST_COUNT_AT)?;
        let blank = if indexed {
            header[LIST_TAIL_AT] == 0 && header[INDEXED_LIST_ZEROS_AT..].iter().all(|&b| b == 0)
        } else {
            header[LIST_TAIL_AT..].iter().all(|&b| b == 0)
        };
        if header[0] != ARRAY_PRESENT
            || !blank
            || count > (limit - header_end) / MIN_OBJECT
            || count > self.budget.objects
        {
            return None;
        }
        let mut cursor = header_end;
        let mut list = Vec::with_capacity(if build {
            count.min(MAX_LIST_RESERVE)
        } else {
            0
        });
        for _ in 0..count {
            let (object, end) = match self.object(cursor, limit, indexed, depth + 1, build) {
                Some(found) => found,
                None if !indexed => self.damaged_row(cursor, limit, build)?,
                None => return None,
            };
            if build {
                list.push(object);
            }
            cursor = end;
        }
        let value = if build {
            Value::List(list)
        } else {
            Value::Skipped(u32::try_from(count).ok()?)
        };
        Some((value, cursor))
    }
}

impl<'a> Value<'a> {
    pub fn fixed(&self) -> Option<&'a [u8]> {
        match self {
            Self::Fixed(bytes) => Some(bytes),
            _ => None,
        }
    }

    /// An unsigned integer of 1, 2, 4 or 8 bytes.
    pub fn uint(&self) -> Option<u64> {
        const WIDTHS: [usize; 4] = [
            size_of::<u8>(),
            size_of::<u16>(),
            size_of::<u32>(),
            size_of::<u64>(),
        ];
        let bytes = self.fixed()?;
        let mut wide = [0u8; size_of::<u64>()];
        wide.get_mut(..bytes.len())?.copy_from_slice(bytes);
        WIDTHS
            .contains(&bytes.len())
            .then(|| u64::from_le_bytes(wide))
    }

    pub fn list(&self) -> &[Object<'a>] {
        match self {
            Self::List(list) => list,
            _ => &[],
        }
    }

    /// Elements of a list, kept or not.
    pub fn count(&self) -> usize {
        match self {
            Self::List(list) => list.len(),
            Self::Skipped(count) => *count as usize,
            _ => 0,
        }
    }

    pub fn object(&self) -> Option<&Object<'a>> {
        match self {
            Self::Object(object) => Some(object),
            _ => None,
        }
    }
}

impl<'a> Object<'a> {
    pub fn value(&self, index: Option<usize>) -> &Value<'a> {
        const ABSENT: &Value<'static> = &Value::Absent;
        index
            .and_then(|index| self.values.get(index))
            .unwrap_or(ABSENT)
    }
}
