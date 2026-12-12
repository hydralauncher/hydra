//! Insomniac DAT1 containers (`1TAD`), as used by the PC saves of Marvel's Spider-Man
//! Remastered (container version 8) and Marvel's Spider-Man 2 (version 9).
//!
//! Layout: magic `1TAD`, u32 version, u32 total size, u16 section count, u16 extra count, then
//! one (u32 tag, u32 offset, u32 size) entry per section and 8 bytes per extra entry. The bytes
//! between that table and the first section are a string table of NUL-terminated field names.
//! A section tag is the Insomniac CRC-32 of the system name it holds (`LandmarkSystem`,
//! `HeroSystem`, ...). There is no checksum or signature anywhere in the file.
//!
//! Sections hold either packed binary (Remastered only) or Insomniac's self-describing
//! serialized objects: u32 0, u32 magic 0x03150044, u32 field count, u32 byte length of what
//! follows, then one (u32 name hash, u16 flags, u8, u8 type) per field, one u32 name offset per
//! field, and the values (4-aligned start, otherwise packed). `flags >> 4` is the item count;
//! bit 0 marks an array. Integers are written in the smallest type that fits the value, so the
//! same field can be u8 in one save and u64 in another.
//!
//! Sources (facts only, no code copied): the type codes and string header (u32 length, u32
//! CRC-32, u64 CRC-64, bytes, NUL, 4-align) match Overstrike's `SerializedSection.cs`
//! (github.com/Tkachov/Overstrike, GPL-3.0); the zero-count array padding matches the
//! no-licence `sm2save.js` of github.com/jkk442/sm2-save-editor-site; the name-hash CRC and the
//! object walk come from Hydra's own earlier save-insights parser. Everything was checked
//! against the production corpus.

use crate::bytes::{u16_le, u32_le, u64_le};

/// Saves past this size are not read; real ones are under 1.1 MB.
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_SECTIONS: usize = 1024;
const MAX_DEPTH: usize = 64;
/// Total values one file may decode to; a real Spider-Man 2 save has about 1.2 million.
const MAX_VALUES: usize = 4_000_000;
/// Longest field name read, NUL included; a longer one reads as empty.
const MAX_NAME_BYTES: usize = 256;
const OBJECT_MAGIC: u32 = 0x0315_0044;

/// The CRC-32 Insomniac uses for name hashes: reflected polynomial 0xEDB88320, seeded with the
/// polynomial itself, no final xor.
pub fn name_hash(bytes: &[u8]) -> u32 {
    let mut crc = 0xedb8_8320u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    crc
}

#[derive(Debug, Clone, Copy)]
pub struct Section {
    pub tag: u32,
    pub start: usize,
    pub end: usize,
}

pub struct Dat1<'a> {
    pub bytes: &'a [u8],
    pub version: u32,
    /// The size the header declares, which equals the file length in every intact save.
    pub declared_size: u32,
    pub sections: Vec<Section>,
    /// Sections whose (offset, size) point outside the file; they are left out of `sections`.
    pub sections_out_of_bounds: usize,
    strings: (usize, usize),
}

impl<'a> Dat1<'a> {
    pub fn parse(bytes: &'a [u8]) -> Option<Self> {
        if bytes.get(..4)? != b"1TAD" {
            return None;
        }
        let version = u32_le(bytes, 4)?;
        let declared_size = u32_le(bytes, 8)?;
        let count = usize::from(u16_le(bytes, 12)?);
        let extra = usize::from(u16_le(bytes, 14)?);
        if count == 0 || count > MAX_SECTIONS || extra > MAX_SECTIONS {
            return None;
        }
        let table_end = 16 + count * 12 + extra * 8;
        let mut first_offset = bytes.len();
        let mut sections = Vec::with_capacity(count);
        let mut sections_out_of_bounds = 0;
        for index in 0..count {
            let entry = 16 + index * 12;
            let tag = u32_le(bytes, entry)?;
            let start = u32_le(bytes, entry + 4)? as usize;
            let size = u32_le(bytes, entry + 8)? as usize;
            match start.checked_add(size) {
                Some(end) if start >= table_end && end <= bytes.len() => {
                    first_offset = first_offset.min(start);
                    sections.push(Section { tag, start, end });
                }
                _ => sections_out_of_bounds += 1,
            }
        }
        sections.sort_unstable_by_key(|section| section.start);
        (table_end <= first_offset).then_some(Self {
            bytes,
            version,
            declared_size,
            sections,
            sections_out_of_bounds,
            strings: (table_end, first_offset),
        })
    }

    pub fn size_matches(&self) -> bool {
        usize::try_from(self.declared_size).ok() == Some(self.bytes.len())
    }

    pub fn section(&self, tag: u32) -> Option<&'a [u8]> {
        let section = self.sections.iter().find(|section| section.tag == tag)?;
        self.bytes.get(section.start..section.end)
    }

    fn name(&self, offset: usize) -> &'a str {
        let (start, end) = self.strings;
        if offset < start || offset >= end {
            return "";
        }
        // Field names are short; the cap keeps a file that points many fields
        // at one huge name from rescanning it for each field.
        let tail = self
            .bytes
            .get(offset..end.min(offset.saturating_add(MAX_NAME_BYTES)))
            .unwrap_or_default();
        let len = tail.iter().position(|&byte| byte == 0).unwrap_or(0);
        std::str::from_utf8(tail.get(..len).unwrap_or_default()).unwrap_or("")
    }

    /// Every serialized object at the top level of one section. A section may start with a
    /// small binary header; an object that fails to decode is skipped and the scan then finds
    /// the objects nested in it.
    pub fn objects_in(&self, section: &Section, budget: &mut Budget) -> Vec<Object<'a>> {
        let mut objects = Vec::new();
        let mut at = section.start;
        while at + 16 <= section.end {
            if u32_le(self.bytes, at) == Some(0) && u32_le(self.bytes, at + 4) == Some(OBJECT_MAGIC)
            {
                let mut decoder = Decoder { dat1: self, budget };
                if let Some((object, end)) =
                    decoder.object(at, 0).filter(|(_, end)| *end <= section.end)
                {
                    objects.push(object);
                    at = end.max(at + 4);
                    continue;
                }
            }
            at += 4;
        }
        objects
    }

    /// All serialized objects of all sections, in file order.
    pub fn objects(&self) -> Vec<Object<'a>> {
        let mut budget = Budget::new();
        let mut out = Vec::new();
        for section in &self.sections {
            out.extend(self.objects_in(section, &mut budget));
        }
        out
    }
}

/// Caps the number of values decoded from one file.
pub struct Budget(usize);

impl Budget {
    pub fn new() -> Self {
        Self(MAX_VALUES)
    }
}

impl Default for Budget {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug)]
pub enum Value<'a> {
    Unsigned(u64),
    Signed(i64),
    Float(f64),
    Bool(bool),
    Text(&'a str),
    Object(Object<'a>),
    Array(Vec<Value<'a>>),
    Null,
}

impl<'a> Value<'a> {
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Value::Unsigned(value) => Some(value as f64),
            Value::Signed(value) => Some(value as f64),
            Value::Float(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Value::Unsigned(value) => i64::try_from(value).ok(),
            Value::Signed(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match *self {
            Value::Unsigned(value) => Some(value),
            Value::Signed(value) => u64::try_from(value).ok(),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Value::Bool(value) => Some(value),
            Value::Unsigned(value) => Some(value != 0),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&'a str> {
        match self {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&Object<'a>> {
        match self {
            Value::Object(object) => Some(object),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct Field<'a> {
    pub name: &'a str,
    pub value: Value<'a>,
}

#[derive(Debug, Default)]
pub struct Object<'a> {
    pub fields: Vec<Field<'a>>,
}

impl<'a> Object<'a> {
    pub fn get(&self, name: &str) -> Option<&Value<'a>> {
        self.fields
            .iter()
            .find(|field| field.name == name)
            .map(|field| &field.value)
    }

    pub fn object(&self, name: &str) -> Option<&Object<'a>> {
        self.get(name)?.as_object()
    }

    /// An array field; a single object stored where an array is expected counts as one item.
    pub fn array(&self, name: &str) -> Option<&[Value<'a>]> {
        match self.get(name)? {
            Value::Array(items) => Some(items),
            other => Some(std::slice::from_ref(other)),
        }
    }

    pub fn objects(&self) -> impl Iterator<Item = &Object<'a>> {
        self.fields
            .iter()
            .filter_map(|field| field.value.as_object())
    }

    /// Child objects with their field names (map-like objects keyed by a hash).
    pub fn entries(&self) -> impl Iterator<Item = (&'a str, &Object<'a>)> {
        self.fields
            .iter()
            .filter_map(|field| Some((field.name, field.value.as_object()?)))
    }

    pub fn f64(&self, name: &str) -> Option<f64> {
        self.get(name)?.as_f64().filter(|value| value.is_finite())
    }

    pub fn i64(&self, name: &str) -> Option<i64> {
        self.get(name)?.as_i64()
    }

    pub fn u64(&self, name: &str) -> Option<u64> {
        self.get(name)?.as_u64()
    }

    pub fn bool(&self, name: &str) -> Option<bool> {
        self.get(name)?.as_bool()
    }

    pub fn str(&self, name: &str) -> Option<&'a str> {
        self.get(name)?.as_str()
    }

    /// The object at the end of a path of field names.
    pub fn path(&self, names: &[&str]) -> Option<&Object<'a>> {
        names
            .iter()
            .try_fold(self, |object, name| object.object(name))
    }
}

struct Decoder<'d, 'a, 'b> {
    dat1: &'d Dat1<'a>,
    budget: &'b mut Budget,
}

impl<'a> Decoder<'_, 'a, '_> {
    fn object(&mut self, at: usize, depth: usize) -> Option<(Object<'a>, usize)> {
        let bytes = self.dat1.bytes;
        if depth > MAX_DEPTH || u32_le(bytes, at)? != 0 || u32_le(bytes, at + 4)? != OBJECT_MAGIC {
            return None;
        }
        let count = u32_le(bytes, at + 8)? as usize;
        let start = at + 16;
        let end = start.checked_add(u32_le(bytes, at + 12)? as usize)?;
        if end > bytes.len() || count > (end - start) / 12 {
            return None;
        }
        let mut cursor = align4(start + count * 12);
        let mut fields = Vec::with_capacity(count);
        for index in 0..count {
            let entry = start + index * 8;
            let flags = u16_le(bytes, entry + 4)?;
            let kind = *bytes.get(entry + 7)?;
            let name_offset = u32_le(bytes, start + count * 8 + index * 4)? as usize;
            let name = self.dat1.name(name_offset);
            let items = usize::from(flags >> 4);
            let value = if items == 0 && flags & 1 != 0 {
                // A zero-length array still writes one value as padding.
                cursor = self.value(cursor, kind, depth)?.1;
                Value::Array(Vec::new())
            } else if flags & 1 != 0 || items != 1 {
                let mut values = Vec::with_capacity(items.min(end.saturating_sub(cursor)));
                for _ in 0..items {
                    let (value, next) = self.value(cursor, kind, depth)?;
                    values.push(value);
                    cursor = next;
                }
                Value::Array(values)
            } else {
                let (value, next) = self.value(cursor, kind, depth)?;
                cursor = next;
                value
            };
            if cursor > end {
                return None;
            }
            fields.push(Field { name, value });
        }
        Some((Object { fields }, end))
    }

    fn value(&mut self, at: usize, kind: u8, depth: usize) -> Option<(Value<'a>, usize)> {
        self.budget.0 = self.budget.0.checked_sub(1)?;
        let bytes = self.dat1.bytes;
        let byte = |at: usize| bytes.get(at).copied();
        Some(match kind {
            0x00 => (Value::Unsigned(u64::from(byte(at)?)), at + 1),
            0x01 => (Value::Unsigned(u64::from(u16_le(bytes, at)?)), at + 2),
            0x02 => (Value::Unsigned(u64::from(u32_le(bytes, at)?)), at + 4),
            0x03 | 0x11 => (Value::Unsigned(u64_le(bytes, at)?), at + 8),
            0x04 => (Value::Signed(i64::from(byte(at)? as i8)), at + 1),
            0x05 => (Value::Signed(i64::from(u16_le(bytes, at)? as i16)), at + 2),
            0x06 => (Value::Signed(i64::from(u32_le(bytes, at)? as i32)), at + 4),
            0x07 => (Value::Signed(u64_le(bytes, at)? as i64), at + 8),
            0x08 => (
                Value::Float(f64::from(f32::from_bits(u32_le(bytes, at)?))),
                at + 4,
            ),
            0x09 => (Value::Float(f64::from_bits(u64_le(bytes, at)?)), at + 8),
            0x0a => {
                let len = u32_le(bytes, at)? as usize;
                let text = bytes.get(at.checked_add(16)?..at.checked_add(16)?.checked_add(len)?)?;
                let text = std::str::from_utf8(text).unwrap_or("");
                (Value::Text(text), at + align4(16 + len + 1))
            }
            0x0d => {
                let (object, end) = self.object(at, depth + 1)?;
                (Value::Object(object), end)
            }
            0x0f => (Value::Bool(byte(at)? != 0), at + 1),
            0x13 => (Value::Null, at + 1),
            _ => return None,
        })
    }
}

fn align4(value: usize) -> usize {
    (value + 3) & !3
}

/// Parses the leading decimal or `0x` hex number of a map key (`"3324242380"`,
/// `"0x000000008d52526b"`).
pub fn key_number(key: &str) -> Option<u64> {
    match key.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => key.parse().ok(),
    }
}

/// `kSuperHuman` to `super_human`, `AllPhotoLocations` to `all_photo_locations`.
pub fn snake_case(text: &str) -> String {
    let text = text
        .strip_prefix('k')
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()))
        .unwrap_or(text);
    let mut out = String::with_capacity(text.len() + 8);
    let mut previous: Option<char> = None;
    for c in text.chars() {
        if c.is_ascii_uppercase() {
            let after_lower =
                previous.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit());
            if after_lower && !out.ends_with('_') {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
        previous = Some(c);
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// Decoding that also consumes the padding value of zero-count fields that are not arrays.
///
/// Marvel's Spider-Man: Miles Morales writes fields such as `PreorderWeaponInfo` with flags 0
/// (no item, not an array) and type 0x13 (null), and still stores one padding byte for them,
/// like a zero-length array. `objects_in` treats such a field as an empty array without
/// reading that byte, which shifts every later value of the object (and makes nested
/// objects after it fail to decode). These functions read the padding for every zero-count
/// field; the field decodes as `Value::Null` (not an array) or an empty array.
impl<'a> Dat1<'a> {
    /// Like `objects_in`, with the zero-count padding rule above.
    pub fn objects_in_padded(&self, section: &Section, budget: &mut Budget) -> Vec<Object<'a>> {
        let mut objects = Vec::new();
        let mut at = section.start;
        while at + 16 <= section.end {
            if u32_le(self.bytes, at) == Some(0) && u32_le(self.bytes, at + 4) == Some(OBJECT_MAGIC)
            {
                let mut decoder = PaddedDecoder { dat1: self, budget };
                if let Some((object, end)) =
                    decoder.object(at, 0).filter(|(_, end)| *end <= section.end)
                {
                    objects.push(object);
                    at = end.max(at + 4);
                    continue;
                }
            }
            at += 4;
        }
        objects
    }

    /// Like `objects`, with the zero-count padding rule above.
    pub fn objects_padded(&self) -> Vec<Object<'a>> {
        let mut budget = Budget::new();
        let mut out = Vec::new();
        for section in &self.sections {
            out.extend(self.objects_in_padded(section, &mut budget));
        }
        out
    }
}

struct PaddedDecoder<'d, 'a, 'b> {
    dat1: &'d Dat1<'a>,
    budget: &'b mut Budget,
}

impl<'a> PaddedDecoder<'_, 'a, '_> {
    fn object(&mut self, at: usize, depth: usize) -> Option<(Object<'a>, usize)> {
        let bytes = self.dat1.bytes;
        if depth > MAX_DEPTH || u32_le(bytes, at)? != 0 || u32_le(bytes, at + 4)? != OBJECT_MAGIC {
            return None;
        }
        let count = u32_le(bytes, at + 8)? as usize;
        let start = at + 16;
        let end = start.checked_add(u32_le(bytes, at + 12)? as usize)?;
        if end > bytes.len() || count > (end - start) / 12 {
            return None;
        }
        let mut cursor = align4(start + count * 12);
        let mut fields = Vec::with_capacity(count);
        for index in 0..count {
            let entry = start + index * 8;
            let flags = u16_le(bytes, entry + 4)?;
            let kind = *bytes.get(entry + 7)?;
            let name_offset = u32_le(bytes, start + count * 8 + index * 4)? as usize;
            let name = self.dat1.name(name_offset);
            let items = usize::from(flags >> 4);
            let value = if items == 0 {
                // Zero items, array or not: one value is still written as padding.
                cursor = self.value(cursor, kind, depth)?.1;
                if flags & 1 != 0 {
                    Value::Array(Vec::new())
                } else {
                    Value::Null
                }
            } else if flags & 1 != 0 || items != 1 {
                let mut values = Vec::with_capacity(items.min(end.saturating_sub(cursor)));
                for _ in 0..items {
                    let (value, next) = self.value(cursor, kind, depth)?;
                    values.push(value);
                    cursor = next;
                }
                Value::Array(values)
            } else {
                let (value, next) = self.value(cursor, kind, depth)?;
                cursor = next;
                value
            };
            if cursor > end {
                return None;
            }
            fields.push(Field { name, value });
        }
        Some((Object { fields }, end))
    }

    fn value(&mut self, at: usize, kind: u8, depth: usize) -> Option<(Value<'a>, usize)> {
        if kind == 0x0d {
            self.budget.0 = self.budget.0.checked_sub(1)?;
            let (object, end) = self.object(at, depth + 1)?;
            return Some((Value::Object(object), end));
        }
        // Every other type has no nesting; the plain decoder reads it the same way.
        Decoder {
            dat1: self.dat1,
            budget: self.budget,
        }
        .value(at, kind, depth)
    }
}
