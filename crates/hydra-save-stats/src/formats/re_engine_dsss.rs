//! Capcom RE Engine save files: the "DSSS" container and the serialized object
//! tree inside it.
//!
//! A file as stored:
//!
//! | offset   | content                                                        |
//! |----------|----------------------------------------------------------------|
//! | 0x00     | `DSSS`                                                         |
//! | 0x04     | u32 version (2)                                                |
//! | 0x08     | u32 flags: bit 0 encrypted, bit 1 carries an account id        |
//! | 0x0C     | u32 cipher option (3 = "AutoStrong")                           |
//! | 0x10     | 8 bytes, `DSSSDSSS` once decrypted                             |
//! | 0x18     | 8 bytes, the account id once decrypted (never read here)       |
//! | 0x20     | the body, Blowfish-CBC with a zero IV over whole 8-byte blocks |
//! | len - 4  | u32 murmur3_32 (seed 0xFFFFFFFF) of every byte before it       |
//!
//! "AutoStrong" is Blowfish run on little-endian words with expanded tables
//! that are the same for every player of a game (RE2R, RE3R, RE7 and RE8 each
//! have their own), so the caller hands in the tables.
//!
//! The body is a list of top-level objects that runs to the signature: u32
//! native hash, then a class. A class is u32 field count, u32 type hash
//! (murmur3 of the type name), then its fields. A field is u32 name hash
//! (murmur3 of the field name), i32 type code, the value, then padding to 4.
//!
//! Sources, re-implemented from their facts:
//! - mi5hmash/AutostrongSharp (MIT): the header, the Blowfish variant, the
//!   signature. <https://github.com/mi5hmash/AutostrongSharp>
//! - ree-save-editor (GPL-3.0, facts only, no code taken): CBC from 0x20 with a
//!   zero IV, the type codes, the alignment rules, the array header and the
//!   0xFFEEFFEE hash list before class arrays.
//!   <https://github.com/kvasszn/ree-save-editor>

use crate::bytes::u32_le;

pub const MAGIC: &[u8; 4] = b"DSSS";
const INNER_MAGIC: &[u8; 8] = b"DSSSDSSS";
const BODY_START: usize = 0x20;
pub const SIGNATURE_SEED: u32 = 0xFFFF_FFFF;

/// Expanded Blowfish tables: the P-array and the four S-boxes, S0..S3 in order.
pub struct BlowfishKey {
    pub p: [u32; 18],
    pub s: [u32; 1024],
}

#[derive(Debug, Clone, Copy)]
pub struct Header {
    pub version: u32,
    pub flags: u32,
    pub cipher: u32,
}

/// The fixed header, or `None` when the file is not a DSSS container.
pub fn header(file: &[u8]) -> Option<Header> {
    if file.get(..4)? != MAGIC {
        return None;
    }
    Some(Header {
        version: u32_le(file, 4)?,
        flags: u32_le(file, 8)?,
        cipher: u32_le(file, 12)?,
    })
}

/// Standard 32-bit murmur3 (x86_32).
pub fn murmur3_32(data: &[u8], seed: u32) -> u32 {
    const C1: u32 = 0xcc9e_2d51;
    const C2: u32 = 0x1b87_3593;
    let mut hash = seed;
    let (chunks, tail) = data.as_chunks::<4>();
    for chunk in chunks {
        let mut k = u32::from_le_bytes(*chunk);
        k = k.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
        hash ^= k;
        hash = hash
            .rotate_left(13)
            .wrapping_mul(5)
            .wrapping_add(0xe654_6b64);
    }
    if !tail.is_empty() {
        let mut k = 0u32;
        for (i, byte) in tail.iter().enumerate() {
            k |= u32::from(*byte) << (8 * i);
        }
        hash ^= k.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
    }
    // The length is mixed in modulo 2^32, like the reference implementation.
    hash ^= data.len() as u32;
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xc2b2_ae35);
    hash ^ (hash >> 16)
}

/// murmur3 of a type or field name, the way the object tree names them.
pub fn name_hash(name: &str) -> u32 {
    murmur3_32(name.as_bytes(), SIGNATURE_SEED)
}

/// The stored signature matches the file as stored.
pub fn signature_valid(file: &[u8]) -> bool {
    let Some(split) = file.len().checked_sub(4) else {
        return false;
    };
    let (data, stored) = file.split_at(split);
    u32_le(stored, 0) == Some(murmur3_32(data, SIGNATURE_SEED))
}

fn feistel(key: &BlowfishKey, v: u32) -> u32 {
    let s = &key.s;
    let a = s[(v >> 24) as usize];
    let b = s[256 + ((v >> 16) & 0xff) as usize];
    let c = s[512 + ((v >> 8) & 0xff) as usize];
    let d = s[768 + (v & 0xff) as usize];
    (b.wrapping_add(a) ^ c).wrapping_add(d)
}

fn decrypt_block(key: &BlowfishKey, block: [u8; 8]) -> [u8; 8] {
    let mut left = u32::from_le_bytes([block[0], block[1], block[2], block[3]]);
    let mut right = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    left ^= key.p[17];
    for round in (1..17).rev() {
        let next = feistel(key, left) ^ key.p[round] ^ right;
        right = left;
        left = next;
    }
    right ^= key.p[0];
    let mut out = [0u8; 8];
    out[..4].copy_from_slice(&right.to_le_bytes());
    out[4..].copy_from_slice(&left.to_le_bytes());
    out
}

fn block_at(data: &[u8], at: usize) -> Option<[u8; 8]> {
    data.get(at..at.checked_add(8)?)?.try_into().ok()
}

/// A decrypted container.
pub struct Decrypted {
    pub header: Header,
    /// The murmur3 signature matches the file as stored.
    pub signature_valid: bool,
    /// The encrypted `DSSSDSSS` block decrypts with this key.
    pub key_valid: bool,
    /// Plain body: file bytes from 0x20 up to the signature.
    pub body: Vec<u8>,
}

/// Decrypts an encrypted container. `None` when the file is not one, is too
/// short, or the key does not fit it.
pub fn decrypt(file: &[u8], key: &BlowfishKey) -> Option<Decrypted> {
    let header = header(file)?;
    let body_end = file.len().checked_sub(4)?;
    if body_end < BODY_START {
        return None;
    }
    let key_valid = decrypt_block(key, block_at(file, 0x10)?) == *INNER_MAGIC;
    let cipher = file.get(BODY_START..body_end)?;
    let mut body = Vec::with_capacity(cipher.len());
    let mut previous = [0u8; 8];
    let (blocks, rest) = cipher.as_chunks::<8>();
    for block in blocks {
        let plain = decrypt_block(key, *block);
        body.extend(plain.iter().zip(previous.iter()).map(|(p, c)| p ^ c));
        previous = *block;
    }
    // A partial last block is stored in the clear.
    body.extend_from_slice(rest);
    Some(Decrypted {
        header,
        signature_valid: signature_valid(file),
        key_valid,
        body,
    })
}

/// One value of the object tree.
#[derive(Debug, Clone)]
pub enum Value {
    Bool(bool),
    /// Signed integers and enums.
    Int(i64),
    /// Unsigned integers and characters.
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
    /// murmur3 of the type name; 0 for an empty (null) slot.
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
            .find(|f| f.hash == hash)
            .map(|f| &f.value)
    }

    /// The field with this name.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.field(name_hash(name))
    }

    /// The first of several names a field has had across game versions.
    pub fn get_any(&self, names: &[&str]) -> Option<&Value> {
        names.iter().find_map(|name| self.get(name))
    }

    pub fn class(&self, name: &str) -> Option<&Class> {
        self.get(name)?.as_class()
    }

    pub fn array(&self, name: &str) -> Option<&[Value]> {
        self.get(name)?.as_array()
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

    /// Every class below this one (itself included) of the given type,
    /// depth first.
    pub fn find_all<'a>(&'a self, type_name: &str, out: &mut Vec<&'a Class>) {
        let hash = name_hash(type_name);
        self.collect(hash, out);
    }

    fn collect<'a>(&'a self, hash: u32, out: &mut Vec<&'a Class>) {
        if self.hash == hash {
            out.push(self);
        }
        for field in &self.fields {
            field.value.collect(hash, out);
        }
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

    fn collect<'a>(&'a self, hash: u32, out: &mut Vec<&'a Class>) {
        match self {
            Value::Class(class) => class.collect(hash, out),
            Value::Array(items) => {
                for item in items {
                    item.collect(hash, out);
                }
            }
            _ => {}
        }
    }
}

/// Parses the plain body into its top-level objects. `None` when the tree is
/// malformed or does not end exactly at the end of the body (a wrong key or a
/// damaged file).
pub fn parse_objects(body: &[u8]) -> Option<Vec<Object>> {
    let mut parser = Parser { data: body, pos: 0 };
    let mut objects = Vec::new();
    while parser.pos + 8 <= body.len() {
        let native_hash = parser.u32()?;
        let class = parser.class(0)?;
        objects.push(Object { native_hash, class });
    }
    (parser.pos == body.len()).then_some(objects)
}

/// Deeper than any real save (6 levels in RE2R); keeps hostile input off the stack.
const MAX_DEPTH: usize = 32;
const TYPE_ARRAY: i32 = -1;
const TYPE_BOOL: i32 = 2;
const TYPE_STRING: i32 = 15;
const TYPE_STRUCT: i32 = 16;
const TYPE_CLASS: i32 = 17;
/// Marks the hash list some class arrays carry before their items.
const CLASS_HASH_LIST: u32 = 0xFFEE_FFEE;

struct Parser<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn align(&mut self, to: usize) -> Option<()> {
        let aligned = self.pos.checked_add(to - 1)? & !(to - 1);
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
        let v = u32_le(self.data, self.pos)?;
        self.pos += 4;
        Some(v)
    }

    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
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
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let text = String::from_utf16_lossy(&units);
        Some(text.trim_end_matches('\0').to_owned())
    }

    fn array(&mut self, depth: usize) -> Option<Value> {
        self.align(4)?;
        let member_kind = self.i32()?;
        let member_size = self.u32()? as usize;
        let len = self.u32()? as usize;
        let of_classes = self.i32()? == 1;
        let min_item = if of_classes || member_kind == TYPE_CLASS {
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
        if size == 0 || !size.is_power_of_two() {
            return None;
        }
        self.align(size)?;
        let bytes = self.take(size)?;
        let mut raw = [0u8; 8];
        if let Some(dst) = raw.get_mut(..size) {
            dst.copy_from_slice(bytes);
        }
        let unsigned = u64::from_le_bytes(raw);
        // Sign-extend from the stored width.
        let signed = if size < 8 {
            let shift = 64 - 8 * size as u32;
            ((unsigned << shift) as i64) >> shift
        } else {
            unsigned as i64
        };
        let value = match (kind, size) {
            (TYPE_BOOL, 1) => Value::Bool(bytes.first().is_some_and(|b| *b != 0)),
            // Enums and signed integers.
            (1 | 3 | 5 | 7 | 9, 1 | 2 | 4 | 8) => Value::Int(signed),
            // Unsigned integers and characters.
            (4 | 6 | 8 | 10 | 13 | 14, 1 | 2 | 4 | 8) => Value::UInt(unsigned),
            (11, 4) => Value::Float(f64::from(f32::from_bits(unsigned as u32))),
            (12, 8) => Value::Float(f64::from_bits(unsigned)),
            (TYPE_STRUCT, _) => Value::Bytes(bytes.to_vec()),
            _ => return None,
        };
        Some(value)
    }
}
