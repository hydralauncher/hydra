//! Naughty Dog PC save container (`USR-DATA`), as The Last of Us Part I and
//! Part II Remastered write it. The PC port keeps the PlayStation save-data
//! layout: a 0x9A8 byte header with the slot's title, subtitle, detail text
//! and icon name, then a typed tree of maps and arrays. Nothing is
//! compressed or encrypted.
//!
//! Header: u16 0xEA92 at 0, title at 0x10, subtitle at 0x90, icon file name
//! at 0x510 (0x80 bytes each, NUL padded), CRC-32C at 0x590 over the bytes
//! from 0x594 for the length stored at 0x594 minus 4, a format word at 0x598
//! and the detail text at 0x5A4 (0x400 bytes). The tree starts at 0x9A8 and
//! every offset in it is relative to that point.
//!
//! Tree nodes: a map is `u8 6, u8, u16, u32 count, u64 values, u64 types,
//! u64 keys`; an array is `u8 5, u8, u16, u32 count, u64 values, u64 types,
//! u64 0`. Values are 8 bytes each with one type byte each: 1 integer, 2 f32
//! in the low half, 3 bool, 5 array offset, 6 map offset. Map keys are string
//! ids: 64-bit FNV-1a of the key text.
//!
//! Sources (facts only, no code copied): CRC-32C at 0x590 from
//! github.com/bucanero/apollo-patches and bucanero/save-decrypters
//! (GPL-3.0); the FNV-1a string id from github.com/icemesh/StringId (MIT);
//! the node layout was worked out from the files themselves.

use crate::bytes::{u16_le, u32_le, u64_le};

pub const MAGIC: u16 = 0xEA92;
pub const BODY_START: usize = 0x9A8;
const TITLE: (usize, usize) = (0x10, 0x80);
const SUBTITLE: (usize, usize) = (0x90, 0x80);
const ICON: (usize, usize) = (0x510, 0x80);
const CRC_AT: usize = 0x590;
const LENGTH_AT: usize = 0x594;
const FORMAT_AT: usize = 0x598;
const DETAIL: (usize, usize) = (0x5A4, 0x400);
/// The biggest node in real saves has 1520 entries. The cap also bounds the
/// linear key scan of `Map::get`.
const MAX_NODE_LEN: usize = 1 << 16;
const MAP_TAG: u8 = 6;
const ARRAY_TAG: u8 = 5;

/// 64-bit FNV-1a, the engine's string id. `const` so name tables hold text,
/// not magic numbers.
pub const fn sid(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
    let mut index = 0;
    while index < bytes.len() {
        hash ^= bytes[index] as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
        index += 1;
    }
    hash
}

const fn crc32c_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut crc = index as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0x82F6_3B78
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
}

const CRC32C_TABLE: [u32; 256] = crc32c_table();

/// CRC-32C (Castagnoli), reflected, init and final xor 0xFFFFFFFF.
pub fn crc32c(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in data {
        let slot = usize::from((crc as u8) ^ byte);
        crc = CRC32C_TABLE.get(slot).copied().unwrap_or(0) ^ (crc >> 8);
    }
    !crc
}

/// The fixed header plus the tree bytes.
pub struct Container<'a> {
    pub title: String,
    pub subtitle: String,
    pub icon: String,
    pub detail: String,
    /// 0x1B for game slots and 9 for the profile in every file seen.
    pub format: u32,
    pub stored_crc: u32,
    pub computed_crc: Option<u32>,
    /// The stored length fits the file and matches the tree's own length.
    pub length_valid: bool,
    /// Bytes after the checksummed range; 36 zero bytes in game-written files.
    pub trailer_len: usize,
    pub tree: Tree<'a>,
}

impl Container<'_> {
    pub fn checksum_valid(&self) -> bool {
        self.computed_crc == Some(self.stored_crc)
    }
}

pub fn read(data: &[u8]) -> Option<Container<'_>> {
    if u16_le(data, 0)? != MAGIC {
        return None;
    }
    read_layout(data)
}

/// A copy The Last of Us Part II Remastered keeps in `backup/`
/// (`USR-DATA.0A_bak0`...): the live file with this magic, its CRC field
/// zeroed and no trailer. So `stored_crc` is 0 and `checksum_valid` is false
/// even for an intact copy; `computed_crc` still equals the live file's CRC
/// when both hold the same save.
pub const BACKUP_MAGIC: u16 = 0xEA93;

pub fn read_backup(data: &[u8]) -> Option<Container<'_>> {
    if u16_le(data, 0)? != BACKUP_MAGIC {
        return None;
    }
    read_layout(data)
}

/// Everything after the magic, which live files and backups share.
fn read_layout(data: &[u8]) -> Option<Container<'_>> {
    if data.len() < BODY_START + 0x40 {
        return None;
    }
    let stored_crc = u32_le(data, CRC_AT)?;
    let length = usize::try_from(u32_le(data, LENGTH_AT)?).ok()?;
    let crc_end = LENGTH_AT
        .checked_add(length)
        .and_then(|end| end.checked_sub(4));
    let checked = crc_end.and_then(|end| data.get(LENGTH_AT..end));
    let computed_crc = checked.map(crc32c);
    let body_end = crc_end.filter(|end| *end > BODY_START && *end <= data.len());
    let body = data.get(BODY_START..body_end.unwrap_or(data.len()))?;
    let tree_len = u32_le(body, 0x38).and_then(|len| usize::try_from(len).ok());
    let length_valid = body_end.is_some() && tree_len == Some(body.len());
    Some(Container {
        title: text(data, TITLE),
        subtitle: text(data, SUBTITLE),
        icon: text(data, ICON),
        detail: text(data, DETAIL),
        format: u32_le(data, FORMAT_AT)?,
        stored_crc,
        computed_crc,
        length_valid,
        trailer_len: body_end.map_or(0, |end| data.len().saturating_sub(end)),
        tree: Tree { body },
    })
}

/// NUL-terminated UTF-8 inside a fixed field.
fn text(data: &[u8], (at, len): (usize, usize)) -> String {
    let field = data.get(at..at.saturating_add(len)).unwrap_or_default();
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(field.get(..end).unwrap_or_default()).into_owned()
}

#[derive(Clone, Copy)]
pub struct Tree<'a> {
    body: &'a [u8],
}

impl<'a> Tree<'a> {
    /// The first element of the top-level array, the save's root map.
    pub fn root(&self) -> Option<Map<'a>> {
        node(self.body, 0)?.as_array()?.get(0)?.as_map()
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Value<'a> {
    Int(u64),
    Float(f32),
    Bool(bool),
    Array(Array<'a>),
    Map(Map<'a>),
    Other(u8, u64),
}

impl<'a> Value<'a> {
    /// Integers and bools as a signed number.
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Value::Int(raw) => Some(raw as i64),
            Value::Bool(flag) => Some(i64::from(flag)),
            _ => None,
        }
    }

    /// The raw 64 bits of an integer, for string ids and bit masks.
    pub fn as_u64(&self) -> Option<u64> {
        match *self {
            Value::Int(raw) => Some(raw),
            Value::Bool(flag) => Some(u64::from(flag)),
            _ => None,
        }
    }

    pub fn as_f32(&self) -> Option<f32> {
        match *self {
            Value::Float(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Value::Bool(flag) => Some(flag),
            Value::Int(raw) => Some(raw != 0),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<Map<'a>> {
        match *self {
            Value::Map(map) => Some(map),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<Array<'a>> {
        match *self {
            Value::Array(array) => Some(array),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Map<'a> {
    body: &'a [u8],
    len: usize,
    values: usize,
    types: usize,
    keys: usize,
}

impl<'a> Map<'a> {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn key(&self, index: usize) -> Option<u64> {
        (index < self.len).then_some(())?;
        u64_le(self.body, self.keys.checked_add(index.checked_mul(8)?)?)
    }

    pub fn value(&self, index: usize) -> Option<Value<'a>> {
        (index < self.len).then_some(())?;
        value(self.body, self.values, self.types, index)
    }

    pub fn get(&self, key: u64) -> Option<Value<'a>> {
        (0..self.len)
            .find(|&index| self.key(index) == Some(key))
            .and_then(|index| self.value(index))
    }

    pub fn entries(&self) -> impl Iterator<Item = (u64, Value<'a>)> + '_ {
        (0..self.len).filter_map(|index| Some((self.key(index)?, self.value(index)?)))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Array<'a> {
    body: &'a [u8],
    len: usize,
    values: usize,
    types: usize,
}

impl<'a> Array<'a> {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn get(&self, index: usize) -> Option<Value<'a>> {
        (index < self.len).then_some(())?;
        value(self.body, self.values, self.types, index)
    }

    /// At most `limit` elements, so a hostile count cannot make a long walk.
    pub fn iter(&self, limit: usize) -> impl Iterator<Item = Value<'a>> + '_ {
        (0..self.len.min(limit)).filter_map(|index| self.get(index))
    }
}

fn value(body: &[u8], values: usize, types: usize, index: usize) -> Option<Value<'_>> {
    let kind = *body.get(types.checked_add(index)?)?;
    let raw = u64_le(body, values.checked_add(index.checked_mul(8)?)?)?;
    Some(match kind {
        1 => Value::Int(raw),
        2 => Value::Float(f32::from_bits(raw as u32)),
        3 => Value::Bool(raw != 0),
        5 | 6 => node(body, raw).unwrap_or(Value::Other(kind, raw)),
        _ => Value::Other(kind, raw),
    })
}

fn node(body: &[u8], offset: u64) -> Option<Value<'_>> {
    let at = usize::try_from(offset).ok()?;
    let tag = *body.get(at)?;
    let len = usize::try_from(u32_le(body, at.checked_add(4)?)?).ok()?;
    if len > MAX_NODE_LEN {
        return None;
    }
    let values = usize::try_from(u64_le(body, at.checked_add(8)?)?).ok()?;
    let types = usize::try_from(u64_le(body, at.checked_add(16)?)?).ok()?;
    let fits = |start: usize, width: usize| {
        start
            .checked_add(len.checked_mul(width)?)
            .is_some_and(|end| end <= body.len())
            .then_some(())
    };
    fits(values, 8)?;
    fits(types, 1)?;
    match tag {
        MAP_TAG => {
            let keys = usize::try_from(u64_le(body, at.checked_add(24)?)?).ok()?;
            fits(keys, 8)?;
            Some(Value::Map(Map {
                body,
                len,
                values,
                types,
                keys,
            }))
        }
        ARRAY_TAG => Some(Value::Array(Array {
            body,
            len,
            values,
            types,
        })),
        _ => None,
    }
}
