//! SII unit files of SCS Software's games (Euro Truck Simulator 2, American Truck Simulator):
//! profiles, saves and their `info.sii`.
//!
//! A file is one of three forms, possibly wrapped:
//! - `ScsC`: a 56-byte header (magic, a 32-byte HMAC, a 16-byte IV, the inflated size as a
//!   little-endian u32) followed by AES-256-CBC ciphertext with PKCS#7 padding, under one fixed
//!   key for every install; the plaintext is a zlib stream holding one of the forms below.
//! - `BSII`: binary SII, versions 1 to 3. Structure blocks declare a class and its typed fields;
//!   data blocks carry one unit each: its id, then its values in declared order.
//! - `SiiNunit`: text SII, `class : id { field: value }`, arrays as `name: count` followed by
//!   `name[i]: value` (or `name[]: value`).
//!
//! All three decode into the same [`Document`] of units, so callers read fields by name whatever
//! the form. The HMAC key is not public, so the HMAC is not checked; the padding, the zlib
//! Adler-32 and the inflated size are.
//!
//! Sources (format facts only, no code copied):
//! - TheLazyTomcat/SII_Decrypt `Documents/Binary SII - Format.txt` and `Types.txt` (MPL-2.0):
//!   the BSII block layout, every value type, the 38-character token encoding and its spare
//!   top bit, nameless ids and the version 1 / 2+ difference of placements.
//! - Trucky/sii-decrypt-ts (MIT): the `ScsC` header offsets, AES-256-CBC with the public key,
//!   zlib, and the int16 value types (0x29, 0x2A) and array of vec2s (0x08).
//! - leonlarsson/truck-save-editor `crates/sii` (MIT): the text form (escapes, `&` float bits,
//!   `name[]` appends, comments).

use std::borrow::Cow;
use std::collections::HashMap;

use super::aes::Aes256Decryptor;
use crate::bytes::Reader;

const SCSC_MAGIC: &[u8] = b"ScsC";
const BSII_MAGIC: &[u8] = b"BSII";
const TEXT_MAGIC: &[u8] = b"SiiNunit";
const SCSC_HEADER: usize = 56;

/// The key every SCS game uses for `ScsC` files (public; from Trucky/sii-decrypt-ts).
const KEY: [u8; 32] = [
    0x2a, 0x5f, 0xcb, 0x17, 0x91, 0xd2, 0x2f, 0xb6, 0x02, 0x45, 0xb3, 0xd8, 0x36, 0x9e, 0xd0, 0xb2,
    0xc2, 0x73, 0x71, 0x56, 0x3f, 0xbf, 0x1f, 0x3c, 0x9e, 0xdf, 0x6b, 0x11, 0x82, 0x5a, 0x5d, 0x0a,
];
const DECRYPTOR: Aes256Decryptor = Aes256Decryptor::new(&KEY);

/// Inflated saves are a few MiB in binary and up to tens of MiB as text; anything past this is
/// not a save.
pub const MAX_INFLATED_BYTES: usize = 128 * 1024 * 1024;
/// Values (array elements included) one document may store. A real `game.sii` keeps well under
/// a million in the classes a reader asks for; the cap bounds memory on hostile input, where a
/// one-byte bool or a text array index could otherwise cost a stored value each.
const MAX_VALUES: usize = 4_000_000;
/// Caps so a hostile file cannot make the decoder loop or allocate without end.
const MAX_UNITS: usize = 4_000_000;
const MAX_FIELDS: usize = 4096;
/// Field declarations across all binary structs; real files declare a few thousand.
const MAX_FIELD_DEFS: usize = 262_144;
const MAX_STRUCTS: usize = 65_536;
const MAX_ORDINALS: usize = 65_536;
/// Highest array index the text form may name; real arrays stay far below.
const MAX_TEXT_INDEX: usize = 1_000_000;

const TOKEN_CHARS: &[u8; 37] = b"0123456789abcdefghijklmnopqrstuvwxyz_";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Text,
    Binary,
}

/// How the file was wrapped, and what of it could be checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Envelope {
    /// `ScsC`: encrypted and compressed, the way the game writes saves.
    pub encrypted: bool,
    /// Encrypted files: the PKCS#7 padding after decryption was well formed.
    pub padding_valid: bool,
    /// Encrypted files: the inflated size matched the header's.
    pub size_matches: bool,
}

/// One value. Text files give every value as [`Value::Text`]; the accessors parse on demand, so
/// callers need not care which form a file had.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Int(i64),
    UInt(u64),
    Float(f32),
    Bool(bool),
    Floats(Vec<f32>),
    Ints(Vec<i32>),
    Array(Vec<Value>),
}

impl Value {
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(value) => Some(*value),
            Value::UInt(value) => i64::try_from(*value).ok(),
            Value::Bool(value) => Some(i64::from(*value)),
            Value::Text(text) => text.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Value::Int(value) => u64::try_from(*value).ok(),
            Value::UInt(value) => Some(*value),
            Value::Bool(value) => Some(u64::from(*value)),
            Value::Text(text) => text.trim().parse().ok(),
            _ => None,
        }
    }

    /// Floats, also written as `&` and their bits in hex by the text form.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Float(value) => Some(f64::from(*value)),
            Value::Int(value) => Some(*value as f64),
            Value::UInt(value) => Some(*value as f64),
            Value::Text(text) => parse_float(text),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(value) => Some(*value),
            Value::Int(value) => Some(*value != 0),
            Value::UInt(value) => Some(*value != 0),
            Value::Text(text) => match text.trim() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The items of an array; empty for anything else (an empty text array keeps only its
    /// count line).
    pub fn items(&self) -> &[Value] {
        match self {
            Value::Array(items) => items,
            _ => &[],
        }
    }

    /// The components of a vector value, from either form.
    pub fn floats(&self) -> Vec<f64> {
        match self {
            Value::Floats(values) => values.iter().map(|value| f64::from(*value)).collect(),
            Value::Ints(values) => values.iter().map(|value| f64::from(*value)).collect(),
            Value::Text(text) => text
                .trim_matches(|c| c == '(' || c == ')')
                .split([',', ';'])
                .filter_map(parse_float)
                .collect(),
            _ => Vec::new(),
        }
    }
}

fn parse_float(text: &str) -> Option<f64> {
    let text = text.trim();
    match text.strip_prefix('&') {
        Some(bits) => u32::from_str_radix(bits, 16)
            .ok()
            .map(|bits| f64::from(f32::from_bits(bits))),
        None => text.parse().ok(),
    }
}

/// One unit: `class : id { fields }`.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    pub class: String,
    pub id: String,
    pub fields: Vec<(String, Value)>,
}

impl Unit {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value)
    }

    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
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

    pub fn boolean(&self, name: &str) -> Option<bool> {
        self.get(name)?.as_bool()
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.get(name)?.as_str()
    }

    pub fn items(&self, name: &str) -> &[Value] {
        self.get(name).map_or(&[], Value::items)
    }
}

/// The units of one file, in file order, findable by id.
#[derive(Debug, Clone, Default)]
pub struct Document {
    pub units: Vec<Unit>,
    index: HashMap<String, usize>,
}

impl Document {
    fn push(&mut self, unit: Unit) {
        self.index
            .entry(unit.id.clone())
            .or_insert(self.units.len());
        self.units.push(unit);
    }

    pub fn unit(&self, id: &str) -> Option<&Unit> {
        self.units.get(*self.index.get(id)?)
    }

    pub fn first(&self, class: &str) -> Option<&Unit> {
        self.units.iter().find(|unit| unit.class == class)
    }

    pub fn all<'a>(&'a self, class: &'a str) -> impl Iterator<Item = &'a Unit> + 'a {
        self.units.iter().filter(move |unit| unit.class == class)
    }

    /// The unit a field of `from` points at (`null` and dangling links give `None`).
    pub fn link(&self, from: &Unit, field: &str) -> Option<&Unit> {
        self.unit(from.text(field)?)
    }

    /// The units an array field of `from` points at, skipping `null` and dangling links.
    pub fn links<'a>(&'a self, from: &'a Unit, field: &str) -> impl Iterator<Item = &'a Unit> + 'a {
        from.items(field)
            .iter()
            .filter_map(|item| self.unit(item.as_str()?))
    }
}

/// A decoded file.
#[derive(Debug, Clone)]
pub struct Decoded {
    pub envelope: Envelope,
    pub encoding: Encoding,
    /// BSII format version (1 to 3); `None` for text.
    pub binary_version: Option<u32>,
    pub document: Document,
}

/// Decodes a file in any form, keeping only the units whose class `keep` accepts (the others are
/// walked over without being stored). `None` when the bytes are not an SII file.
pub fn decode(bytes: &[u8], keep: &dyn Fn(&str) -> bool) -> Option<Decoded> {
    let (envelope, plain) = unwrap(bytes)?;
    if plain.starts_with(BSII_MAGIC) {
        let (binary_version, document) = parse_binary(&plain, keep)?;
        return Some(Decoded {
            envelope,
            encoding: Encoding::Binary,
            binary_version: Some(binary_version),
            document,
        });
    }
    let text = String::from_utf8_lossy(crate::bytes::strip_bom(&plain));
    let document = parse_text(&text, keep)?;
    Some(Decoded {
        envelope,
        encoding: Encoding::Text,
        binary_version: None,
        document,
    })
}

/// Removes the `ScsC` wrapping when there is one. `None` when the bytes are neither wrapped nor
/// a known SII form.
pub fn unwrap(bytes: &[u8]) -> Option<(Envelope, Cow<'_, [u8]>)> {
    if !bytes.starts_with(SCSC_MAGIC) {
        let body = crate::bytes::strip_bom(bytes);
        if body.starts_with(BSII_MAGIC) || body.trim_ascii_start().starts_with(TEXT_MAGIC) {
            let envelope = Envelope {
                encrypted: false,
                padding_valid: true,
                size_matches: true,
            };
            return Some((envelope, Cow::Borrowed(bytes)));
        }
        return None;
    }
    let iv: [u8; 16] = bytes.get(36..52)?.try_into().ok()?;
    let size = usize::try_from(crate::bytes::u32_le(bytes, 52)?).ok()?;
    let cipher = bytes.get(SCSC_HEADER..)?;
    if cipher.is_empty() || cipher.len() % 16 != 0 {
        return None;
    }
    let mut data = cipher.to_vec();
    DECRYPTOR.decrypt_cbc(&iv, &mut data);
    let padding = usize::from(*data.last()?);
    let padding_valid = (1..=16).contains(&padding)
        && data
            .get(data.len() - padding..)
            .is_some_and(|tail| tail.iter().all(|byte| usize::from(*byte) == padding));
    if padding_valid {
        data.truncate(data.len() - padding);
    }
    let plain =
        miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&data, MAX_INFLATED_BYTES).ok()?;
    let envelope = Envelope {
        encrypted: true,
        padding_valid,
        size_matches: plain.len() == size,
    };
    Some((envelope, Cow::Owned(plain)))
}

/// Decodes a 64-bit token: base 38 over `0-9a-z_`, least significant digit first. The top bit
/// is the game's own flag, not part of the token.
pub fn decode_token(value: u64) -> String {
    let mut value = value & 0x7fff_ffff_ffff_ffff;
    let mut token = String::new();
    while value != 0 {
        let digit = (value % 38) as usize;
        value /= 38;
        if let Some(c) = digit
            .checked_sub(1)
            .and_then(|index| TOKEN_CHARS.get(index))
        {
            token.push(char::from(*c));
        }
    }
    token
}

/// A nameless id the way the text form writes it: `_nameless.` and the number in hex, in
/// dot-separated groups of four digits counted from the right.
fn nameless(value: u64) -> String {
    let hex = format!("{value:x}");
    let mut groups: Vec<&str> = Vec::new();
    let mut end = hex.len();
    while end > 0 {
        let start = end.saturating_sub(4);
        groups.push(hex.get(start..end).unwrap_or(""));
        end = start;
    }
    groups.reverse();
    format!("_nameless.{}", groups.join("."))
}

struct FieldDef {
    name: String,
    kind: u32,
    ordinals: Vec<(u32, String)>,
}

struct StructDef {
    class: String,
    keep: bool,
    fields: Vec<FieldDef>,
}

fn read_string(reader: &mut Reader) -> Option<String> {
    let len = usize::try_from(reader.u32()?).ok()?;
    Some(String::from_utf8_lossy(reader.take(len)?).into_owned())
}

fn skip_string(reader: &mut Reader) -> Option<()> {
    let len = usize::try_from(reader.u32()?).ok()?;
    reader.skip(len)
}

fn read_id(reader: &mut Reader) -> Option<String> {
    let parts = reader.u8()?;
    match parts {
        0 => Some("null".to_owned()),
        0xff => Some(nameless(reader.u64()?)),
        _ => {
            let mut id = String::new();
            for index in 0..parts {
                if index > 0 {
                    id.push('.');
                }
                id.push_str(&decode_token(reader.u64()?));
            }
            Some(id)
        }
    }
}

fn skip_id(reader: &mut Reader) -> Option<()> {
    match reader.u8()? {
        0xff => reader.skip(8),
        parts => reader.skip(8 * usize::from(parts)),
    }
}

/// Bytes of one fixed-size value of a scalar type, or `None` for strings and ids.
fn fixed_size(kind: u32, version: u32) -> Option<usize> {
    Some(match kind {
        0x03 => 8,
        0x05 => 4,
        0x07 => 8,
        0x09 | 0x11 => 12,
        0x17 => 16,
        0x19 if version == 1 => 28,
        0x19 => 32,
        0x25 | 0x27 | 0x2f | 0x37 => 4,
        0x29 | 0x2b => 2,
        0x31 | 0x33 => 8,
        0x35 => 1,
        _ => return None,
    })
}

/// The element type of an array type.
fn element_kind(kind: u32) -> Option<u32> {
    match kind {
        0x02 | 0x04 | 0x06 | 0x08 | 0x0a | 0x12 | 0x18 | 0x1a | 0x26 | 0x28 | 0x2a | 0x2c
        | 0x32 | 0x34 | 0x36 => Some(kind - 1),
        0x3a | 0x3c | 0x3e => Some(0x39),
        _ => None,
    }
}

fn is_id(kind: u32) -> bool {
    matches!(kind, 0x39 | 0x3b | 0x3d)
}

fn known_scalar(kind: u32, version: u32) -> bool {
    kind == 0x01 || is_id(kind) || fixed_size(kind, version).is_some()
}

fn read_floats(reader: &mut Reader, count: usize) -> Option<Vec<f32>> {
    (0..count).map(|_| reader.f32()).collect()
}

fn read_scalar(
    reader: &mut Reader,
    kind: u32,
    version: u32,
    ordinals: &[(u32, String)],
) -> Option<Value> {
    Some(match kind {
        0x01 => Value::Text(read_string(reader)?),
        0x03 => Value::Text(decode_token(reader.u64()?)),
        0x05 => Value::Float(reader.f32()?),
        0x07 => Value::Floats(read_floats(reader, 2)?),
        0x09 => Value::Floats(read_floats(reader, 3)?),
        0x11 => Value::Ints((0..3).map(|_| reader.i32()).collect::<Option<_>>()?),
        0x17 => Value::Floats(read_floats(reader, 4)?),
        0x19 if version == 1 => Value::Floats(read_floats(reader, 7)?),
        0x19 => Value::Floats(read_placement(reader)?),
        0x25 => Value::Int(i64::from(reader.i32()?)),
        0x27 | 0x2f => Value::UInt(u64::from(reader.u32()?)),
        0x29 => Value::Int(i64::from(reader.u16()? as i16)),
        0x2b => Value::UInt(u64::from(reader.u16()?)),
        0x31 => Value::Int(reader.i64()?),
        0x33 => Value::UInt(reader.u64()?),
        0x35 => Value::Bool(reader.u8()? != 0),
        0x37 => {
            let ordinal = reader.u32()?;
            match ordinals.iter().find(|(key, _)| *key == ordinal) {
                Some((_, name)) => Value::Text(name.clone()),
                None => Value::UInt(u64::from(ordinal)),
            }
        }
        kind if is_id(kind) => Value::Text(read_id(reader)?),
        _ => return None,
    })
}

/// A placement (position and rotation) of format version 2+: the fourth float holds the
/// coarse parts of x and z, 12 bits each, which the text form folds back in and leaves out.
fn read_placement(reader: &mut Reader) -> Option<Vec<f32>> {
    let raw = read_floats(reader, 8)?;
    let bias = raw.get(3).map_or(0, |value| *value as i32);
    let coarse = |bits: i32| (((bits & 0xfff) - 2048) << 9) as f32;
    let mut out = Vec::with_capacity(7);
    out.push(raw.first()? + coarse(bias));
    out.push(*raw.get(1)?);
    out.push(raw.get(2)? + coarse(bias >> 12));
    out.extend_from_slice(raw.get(4..)?);
    Some(out)
}

fn read_value(
    reader: &mut Reader,
    kind: u32,
    version: u32,
    ordinals: &[(u32, String)],
    budget: &mut usize,
) -> Option<Value> {
    let Some(element) = element_kind(kind) else {
        *budget = budget.checked_sub(1)?;
        return read_scalar(reader, kind, version, ordinals);
    };
    let count = usize::try_from(reader.u32()?).ok()?;
    // Every element takes at least one byte, so a count past the bytes left is corrupt.
    if count > reader.remaining() {
        return None;
    }
    *budget = budget.checked_sub(count.max(1))?;
    let mut items = Vec::with_capacity(count);
    for _ in 0..count {
        items.push(read_scalar(reader, element, version, ordinals)?);
    }
    Some(Value::Array(items))
}

fn skip_value(reader: &mut Reader, kind: u32, version: u32) -> Option<()> {
    let Some(element) = element_kind(kind) else {
        return skip_scalar(reader, kind, version);
    };
    let count = usize::try_from(reader.u32()?).ok()?;
    if count > reader.remaining() {
        return None;
    }
    match fixed_size(element, version) {
        Some(size) => reader.skip(count.checked_mul(size)?),
        None => (0..count).try_for_each(|_| skip_scalar(reader, element, version)),
    }
}

fn skip_scalar(reader: &mut Reader, kind: u32, version: u32) -> Option<()> {
    if kind == 0x01 {
        return skip_string(reader);
    }
    if is_id(kind) {
        return skip_id(reader);
    }
    reader.skip(fixed_size(kind, version)?)
}

fn parse_binary(bytes: &[u8], keep: &dyn Fn(&str) -> bool) -> Option<(u32, Document)> {
    let mut reader = Reader::new(bytes);
    reader.skip(4)?;
    let version = reader.u32()?;
    if !(1..=3).contains(&version) {
        return None;
    }
    let mut structs: HashMap<u32, StructDef> = HashMap::new();
    let mut document = Document::default();
    let mut budget = MAX_VALUES;
    let mut declared = 0usize;
    let mut blocks = 0usize;
    while reader.remaining() > 0 {
        blocks += 1;
        if blocks > MAX_UNITS + MAX_STRUCTS {
            return None;
        }
        let block = reader.u32()?;
        if block == 0 {
            if reader.u8()? == 0 {
                break;
            }
            let id = reader.u32()?;
            let class = read_string(&mut reader)?;
            let mut fields = Vec::new();
            loop {
                let kind = reader.u32()?;
                if kind == 0 {
                    break;
                }
                let name = read_string(&mut reader)?;
                let mut ordinals = Vec::new();
                if kind == 0x37 {
                    let count = usize::try_from(reader.u32()?).ok()?;
                    if count > MAX_ORDINALS {
                        return None;
                    }
                    for _ in 0..count {
                        let key = reader.u32()?;
                        ordinals.push((key, read_string(&mut reader)?));
                    }
                }
                let element = element_kind(kind).unwrap_or(kind);
                declared += 1;
                if fields.len() >= MAX_FIELDS
                    || declared > MAX_FIELD_DEFS
                    || !known_scalar(element, version)
                {
                    return None;
                }
                fields.push(FieldDef {
                    name,
                    kind,
                    ordinals,
                });
            }
            if id == 0 || structs.len() >= MAX_STRUCTS {
                return None;
            }
            let keep = keep(&class);
            structs.insert(
                id,
                StructDef {
                    class,
                    keep,
                    fields,
                },
            );
            continue;
        }
        let def = structs.get(&block)?;
        if !def.keep {
            skip_id(&mut reader)?;
            for field in &def.fields {
                skip_value(&mut reader, field.kind, version)?;
            }
            continue;
        }
        if document.units.len() >= MAX_UNITS {
            return None;
        }
        let id = read_id(&mut reader)?;
        let mut values = Vec::with_capacity(def.fields.len());
        for field in &def.fields {
            let value = read_value(
                &mut reader,
                field.kind,
                version,
                &field.ordinals,
                &mut budget,
            )?;
            values.push((field.name.clone(), value));
        }
        document.push(Unit {
            class: def.class.clone(),
            id,
            fields: values,
        });
    }
    Some((version, document))
}

/// A quoted text value's contents with `\"`, `\\`, `\n`, `\t` and `\xNN` resolved; bare values
/// as they are.
fn unquote(raw: &str) -> String {
    let raw = raw.trim();
    let Some(inner) = raw.strip_prefix('"') else {
        return raw.to_owned();
    };
    let inner = inner.strip_suffix('"').unwrap_or(inner);
    if !inner.contains('\\') {
        return inner.to_owned();
    }
    let mut bytes = Vec::with_capacity(inner.len());
    let mut rest = inner.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        rest = tail;
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        let Some((&escape, tail)) = rest.split_first() else {
            bytes.push(b'\\');
            break;
        };
        rest = tail;
        match escape {
            b'n' => bytes.push(b'\n'),
            b't' => bytes.push(b'\t'),
            b'x' => {
                let hex = rest.get(..2).and_then(|hex| std::str::from_utf8(hex).ok());
                match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                    Some(value) => {
                        bytes.push(value);
                        rest = rest.get(2..).unwrap_or(&[]);
                    }
                    None => bytes.push(b'x'),
                }
            }
            other => bytes.push(other),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Splits `class : id {` into its class and id.
fn unit_header(line: &str) -> Option<(&str, &str, bool)> {
    let (class, rest) = line.split_once(':')?;
    let rest = rest.trim();
    let opened = rest.ends_with('{');
    let id = rest.trim_end_matches('{').trim();
    let class = class.trim();
    if class.is_empty() || id.is_empty() || class.contains(char::is_whitespace) {
        return None;
    }
    Some((class, id, opened))
}

/// Adds one `name: value` line to a unit; `None` once the document's value budget is spent.
fn add_text_field(unit: &mut Unit, name: &str, raw: &str, budget: &mut usize) -> Option<()> {
    *budget = budget.checked_sub(1)?;
    let value = Value::Text(unquote(raw));
    let Some((base, index)) = name.strip_suffix(']').and_then(|name| name.split_once('[')) else {
        if unit.fields.len() < MAX_FIELDS {
            unit.fields.push((name.to_owned(), value));
        }
        return Some(());
    };
    let index = if index.trim().is_empty() {
        None
    } else {
        match index.trim().parse::<usize>() {
            Ok(index) if index <= MAX_TEXT_INDEX => Some(index),
            _ => return Some(()),
        }
    };
    // The array is the latest field with this name: its count line, or an array started already.
    let slot = unit.fields.iter().rposition(|(field, _)| field == base);
    let position = match slot {
        Some(position) => position,
        None if unit.fields.len() < MAX_FIELDS => {
            unit.fields
                .push((base.to_owned(), Value::Array(Vec::new())));
            unit.fields.len() - 1
        }
        None => return Some(()),
    };
    let (_, field) = unit.fields.get_mut(position)?;
    if !matches!(field, Value::Array(_)) {
        *field = Value::Array(Vec::new());
    }
    let Value::Array(items) = field else {
        return Some(());
    };
    match index {
        None => items.push(value),
        Some(index) if index < items.len() => {
            if let Some(item) = items.get_mut(index) {
                *item = value;
            }
        }
        Some(index) => {
            // Indices arrive in order; a gap (never seen in real files) is filled with blanks,
            // each counted against the budget.
            *budget = budget.checked_sub(index - items.len())?;
            items.resize(index, Value::Text(String::new()));
            items.push(value);
        }
    }
    Some(())
}

fn parse_text(text: &str, keep: &dyn Fn(&str) -> bool) -> Option<Document> {
    let mut lines = text.lines();
    let first = lines
        .by_ref()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    if !first.starts_with("SiiNunit") {
        return None;
    }
    let mut document = Document::default();
    let mut budget = MAX_VALUES;
    // `Some` while inside a unit; the bool says whether the unit is kept.
    let mut current: Option<(Unit, bool)> = None;
    let mut in_comment = false;
    for line in lines {
        let line = line.trim();
        if in_comment {
            if line.contains("*/") {
                in_comment = false;
            }
            continue;
        }
        if line.starts_with("/*") {
            in_comment = !line.contains("*/");
            continue;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") || line == "{" {
            continue;
        }
        if line == "}" {
            match current.take() {
                Some((unit, true)) => {
                    if document.units.len() >= MAX_UNITS {
                        return None;
                    }
                    document.push(unit);
                }
                Some((_, false)) => {}
                // The closing brace of the whole file.
                None => break,
            }
            continue;
        }
        match current.as_mut() {
            None => {
                let Some((class, id, _)) = unit_header(line) else {
                    continue;
                };
                let kept = keep(class);
                let unit = Unit {
                    class: class.to_owned(),
                    id: id.to_owned(),
                    fields: Vec::new(),
                };
                current = Some((unit, kept));
            }
            Some((_, false)) => {}
            Some((unit, true)) => {
                let Some((name, raw)) = line.split_once(':') else {
                    continue;
                };
                add_text_field(unit, name.trim(), raw, &mut budget)?;
            }
        }
    }
    Some(document)
}
