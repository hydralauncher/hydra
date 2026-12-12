//! The serialized object tree inside a decrypted RE Engine save body.
//!
//! The body is a list of top-level objects that runs to its end: u32 native
//! hash, then a class. A class is u32 field count, u32 type hash (murmur3 of
//! the type name, seed 0xFFFFFFFF), then its fields. A field is u32 name hash
//! (murmur3 of the field name), i32 type code, the value, then padding to 4.
//!
//! Type codes: -1 array, 2 bool, 1/3/5/7/9 signed integers and enums,
//! 4/6/8/10/13/14 unsigned integers, 11 f32, 12 f64, 15 UTF-16 string,
//! 16 fixed-size struct (vectors, GUIDs), 17 class.
//! - A sized value is u32 size, then the value aligned to its size.
//! - A string is u32 character count, then the characters.
//! - An array is i32 member type, u32 member size, u32 length, i32 "of
//!   classes" flag, an optional 0xFFEEFFEE marker plus one type hash per item,
//!   then the items.
//!
//! Alignment counts from the start of the file, not of the body, so callers
//! pass where the body starts in the file (`base`). The game aligns with
//! `(pos + size - 1) & !(size - 1)` even for sizes that are not a power of
//! two (48-byte structs), and this parser does the same.
//!
//! The API matches `re_engine_dsss.rs` from the RE2 (2019) module (same
//! `Value`/`Class` accessors) so the two can share one tree reader; this one
//! adds the base offset and the non-power-of-two struct sizes.
//!
//! Sources (facts only, no code copied): kvasszn/ree-save-editor (GPL-3.0):
//! the type codes, the array header and the 0xFFEEFFEE hash list.
//! <https://github.com/kvasszn/ree-save-editor>. The file-relative alignment
//! and the 48-byte struct rule were found on the RE4 corpus.

use crate::bytes::u32_le;
use crate::formats::re_engine_lime::murmur3_32;

const NAME_SEED: u32 = 0xFFFF_FFFF;
/// Deeper than any real save (8 levels in RE4); keeps hostile input off the stack.
const MAX_DEPTH: usize = 32;
/// Larger fixed-size values do not occur; a bigger size means a broken tree.
const MAX_VALUE_SIZE: usize = 4096;
const TYPE_ARRAY: i32 = -1;
const TYPE_BOOL: i32 = 2;
const TYPE_F32: i32 = 11;
const TYPE_F64: i32 = 12;
const TYPE_STRING: i32 = 15;
const TYPE_STRUCT: i32 = 16;
const TYPE_CLASS: i32 = 17;
/// Marks the hash list some class arrays carry before their items.
const CLASS_HASH_LIST: u32 = 0xFFEE_FFEE;

/// murmur3 of a type or field name, the way the tree names them.
pub fn name_hash(name: &str) -> u32 {
    murmur3_32(name.as_bytes(), NAME_SEED)
}

/// One value of the object tree.
#[derive(Debug, Clone)]
pub enum Value {
    Bool(bool),
    /// Signed integers and enums.
    Int(i64),
    /// Unsigned integers.
    UInt(u64),
    Float(f64),
    String(String),
    /// Fixed-size structs the tree does not describe (vectors, GUIDs, ...).
    Bytes(Vec<u8>),
    Class(Class),
    Array(Vec<Value>),
}

#[derive(Debug, Clone)]
pub struct Field {
    pub hash: u32,
    pub value: Value,
}

#[derive(Debug, Clone)]
pub struct Class {
    /// murmur3 of the type name; 0 for an empty (null) item.
    pub hash: u32,
    pub fields: Vec<Field>,
}

/// A top-level object of the body.
#[derive(Debug, Clone)]
pub struct Object {
    pub native_hash: u32,
    pub class: Class,
}

impl Class {
    pub fn is(&self, type_name: &str) -> bool {
        self.hash == name_hash(type_name)
    }

    pub fn field(&self, hash: u32) -> Option<&Value> {
        self.fields
            .iter()
            .find(|field| field.hash == hash)
            .map(|field| &field.value)
    }

    /// The field with this name.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.field(name_hash(name))
    }

    pub fn class(&self, name: &str) -> Option<&Class> {
        self.get(name)?.as_class()
    }

    pub fn array(&self, name: &str) -> Option<&[Value]> {
        self.get(name)?.as_array()
    }

    /// The class items of an array field (null items skipped).
    pub fn classes<'a>(&'a self, name: &str) -> impl Iterator<Item = &'a Class> + 'a {
        self.array(name)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_class)
            .filter(|class| class.hash != 0)
    }

    pub fn int(&self, name: &str) -> Option<i64> {
        self.get(name)?.as_i64()
    }

    pub fn uint(&self, name: &str) -> Option<u64> {
        self.get(name)?.as_u64()
    }

    pub fn float(&self, name: &str) -> Option<f64> {
        self.get(name)?.as_f64()
    }

    pub fn bool(&self, name: &str) -> Option<bool> {
        self.get(name)?.as_bool()
    }

    pub fn string(&self, name: &str) -> Option<&str> {
        self.get(name)?.as_str()
    }
}

impl Value {
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(v) => Some(*v),
            Value::Int(v) => Some(*v != 0),
            Value::UInt(v) => Some(*v != 0),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(v) => Some(*v),
            Value::UInt(v) => i64::try_from(*v).ok(),
            Value::Bool(v) => Some(i64::from(*v)),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Value::UInt(v) => Some(*v),
            Value::Int(v) => u64::try_from(*v).ok(),
            Value::Bool(v) => Some(u64::from(*v)),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Float(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Bytes(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_class(&self) -> Option<&Class> {
        match self {
            Value::Class(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(v) => Some(v),
            _ => None,
        }
    }
}

/// Parses a plain body into its top-level objects. `base` is the body's
/// offset in the file (alignment is file-relative). `None` when the tree is
/// malformed or does not end exactly at the end of the body (a wrong key or a
/// damaged file).
pub fn parse_objects(body: &[u8], base: usize) -> Option<Vec<Object>> {
    let mut parser = Parser {
        data: body,
        pos: 0,
        base,
    };
    let mut objects = Vec::new();
    while parser.pos + 8 <= body.len() {
        let native_hash = parser.u32()?;
        let class = parser.class(0)?;
        objects.push(Object { native_hash, class });
    }
    (parser.pos == body.len()).then_some(objects)
}

struct Parser<'a> {
    data: &'a [u8],
    pos: usize,
    base: usize,
}

impl Parser<'_> {
    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    /// Moves to the next file offset `(at + size - 1) & !(size - 1)`.
    fn align(&mut self, size: usize) -> Option<()> {
        if size <= 1 {
            return Some(());
        }
        let at = self.pos.checked_add(self.base)?;
        let aligned = (at.checked_add(size - 1)? & !(size - 1)).checked_sub(self.base)?;
        if aligned > self.data.len() {
            return None;
        }
        self.pos = aligned;
        Some(())
    }

    fn take(&mut self, len: usize) -> Option<&[u8]> {
        let end = self.pos.checked_add(len)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(bytes)
    }

    fn u32(&mut self) -> Option<u32> {
        let value = u32_le(self.data, self.pos)?;
        self.pos += 4;
        Some(value)
    }

    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|value| value as i32)
    }

    fn class(&mut self, depth: usize) -> Option<Class> {
        if depth > MAX_DEPTH {
            return None;
        }
        let count = self.u32()? as usize;
        let hash = self.u32()?;
        // Every field takes at least 8 bytes, which bounds the allocation.
        if count > self.remaining() / 8 {
            return None;
        }
        let mut fields = Vec::with_capacity(count);
        for _ in 0..count {
            let field_hash = self.u32()?;
            let kind = self.i32()?;
            let value = self.value(kind, depth)?;
            self.align(4)?;
            fields.push(Field {
                hash: field_hash,
                value,
            });
        }
        Some(Class { hash, fields })
    }

    fn value(&mut self, kind: i32, depth: usize) -> Option<Value> {
        match kind {
            TYPE_ARRAY => self.array(depth),
            TYPE_CLASS => self.class(depth + 1).map(Value::Class),
            TYPE_STRING => self.string().map(Value::String),
            _ => {
                self.align(4)?;
                let size = self.u32()? as usize;
                self.sized(kind, size)
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        self.align(4)?;
        let chars = self.u32()? as usize;
        let bytes = self.take(chars.checked_mul(2)?)?;
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        Some(
            String::from_utf16_lossy(&units)
                .trim_end_matches('\0')
                .to_owned(),
        )
    }

    fn array(&mut self, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.align(4)?;
        let member_kind = self.i32()?;
        let member_size = self.u32()? as usize;
        let len = self.u32()? as usize;
        let of_classes = self.i32()? == 1;
        let min_item = if of_classes {
            8
        } else if member_kind == TYPE_STRING {
            4
        } else {
            member_size
        };
        if min_item == 0 || len > self.remaining() / min_item {
            return None;
        }
        if of_classes && u32_le(self.data, self.pos) == Some(CLASS_HASH_LIST) {
            self.take(len.checked_mul(4)?.checked_add(4)?)?;
        }
        let mut items = Vec::with_capacity(len);
        for _ in 0..len {
            let item = if of_classes {
                Value::Class(self.class(depth + 1)?)
            } else if member_kind == TYPE_STRING {
                Value::String(self.string()?)
            } else {
                self.sized(member_kind, member_size)?
            };
            items.push(item);
        }
        self.align(4)?;
        Some(Value::Array(items))
    }

    /// A fixed-size value, aligned to its own size.
    fn sized(&mut self, kind: i32, size: usize) -> Option<Value> {
        if size == 0 || size > MAX_VALUE_SIZE || (!size.is_power_of_two() && kind != TYPE_STRUCT) {
            return None;
        }
        self.align(size)?;
        let bytes = self.take(size)?;
        if kind == TYPE_STRUCT || size > 8 {
            return Some(Value::Bytes(bytes.to_vec()));
        }
        let mut raw = [0u8; 8];
        raw.get_mut(..size)?.copy_from_slice(bytes);
        let unsigned = u64::from_le_bytes(raw);
        let shift = 64 - 8 * size as u32;
        // Sign-extend from the stored width.
        let signed = ((unsigned << shift) as i64) >> shift;
        Some(match kind {
            TYPE_BOOL => Value::Bool(unsigned != 0),
            1 | 3 | 5 | 7 | 9 => Value::Int(signed),
            TYPE_F32 if size == 4 => Value::Float(f64::from(f32::from_bits(unsigned as u32))),
            TYPE_F64 if size == 8 => Value::Float(f64::from_bits(unsigned)),
            _ => Value::UInt(unsigned),
        })
    }
}
