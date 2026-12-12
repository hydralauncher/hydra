//! The Glacier engine save container and its tagged binary serializer.
//!
//! Every save is a folder with two files. `index.save` is an `SSaveGameHeader`
//! and `data.save` is a zlib stream; both are XORed with the 8 little-endian
//! bytes of the owner's SteamID64. The key is recovered from the known type
//! name at the start of `index.save`, so the parser never needs (or emits) the
//! account id.
//!
//! Both plaintexts use the same serializer: a 4-byte format tag (3), then a
//! type reference and the value. A type is defined inline the first time it is
//! used (kind 1 struct, 2 array, 3 primitive) and referenced by index after
//! (kind 0). A string whose length has the high bit set is new; otherwise the
//! length is an index into the strings read so far. Struct fields are keyed by
//! the CRC-32 of the field name (`nVersion`, `nCrc32`, `m_bValue`, ...).
//! `ZDynamicObject` wraps a `ZVariant` (an inline type reference plus value),
//! and an array of `SDynamicObjectKeyValuePair` is a string-keyed object.

/// `nFourCC`: the bytes `74MH`.
pub const FOURCC: u32 = 0x484d_3437;

const INDEX_TYPE_NAME: &[u8] = b"SSaveGameHeader";
/// Format tag (4), type kind (1), name length (4).
const INDEX_TYPE_NAME_AT: usize = 9;
const MAX_DEPTH: usize = 64;
/// Values and text a hostile file may make us build; real saves are far
/// below both (a finished game's slot is about 70 KiB of payload).
const MAX_NODES: usize = 2_000_000;
const MAX_TEXT_BYTES: usize = 32 * 1024 * 1024;

// SSaveGameHeader fields (CRC-32 of the field name).
const FIELD_FOURCC: u32 = 0xbb93_0157;
const FIELD_VERSION: u32 = 0x4d8e_58c1;
const FIELD_CRC32: u32 = 0x2b74_c4ce;
const FIELD_SIZE: u32 = 0x9696_6a79;
const FIELD_TIMESTAMP: u32 = 0x2c4b_0382;
const FIELD_METADATA: u32 = 0x1650_f97c;
// SSaveGameMetaData fields.
const FIELD_TITLE: u32 = 0x67c1_c70f;
const FIELD_SAVE_TYPE: u32 = 0x8794_52db;
const FIELD_SLOT: u32 = 0xcd58_6e74;
const FIELD_REQUIREMENTS: u32 = 0xcf4b_f964;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// String-keyed object (`TArray<SDynamicObjectKeyValuePair>`).
    Object(Vec<(String, Value)>),
    Array(Vec<Value>),
    /// A typed struct, fields keyed by name hash.
    Struct(Vec<(u32, Value)>),
    Text(String),
    Number(f64),
    Bool(bool),
    /// `void`: a field with no payload.
    Void,
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn field(&self, hash: u32) -> Option<&Value> {
        match self {
            Value::Struct(fields) => fields
                .iter()
                .find(|(field, _)| *field == hash)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(number) if number.is_finite() => Some(*number),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// Array items; empty for anything else.
    pub fn items(&self) -> &[Value] {
        match self {
            Value::Array(items) => items,
            _ => &[],
        }
    }

    /// Object entries; empty for anything else.
    pub fn entries(&self) -> &[(String, Value)] {
        match self {
            Value::Object(entries) => entries,
            _ => &[],
        }
    }

    pub fn number(&self, key: &str) -> Option<f64> {
        self.get(key)?.as_number()
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_text()
    }

    pub fn flag(&self, key: &str) -> Option<bool> {
        self.get(key)?.as_bool()
    }

    pub fn list(&self, key: &str) -> &[Value] {
        self.get(key).map_or(&[], Value::items)
    }
}

/// Recovers the XOR key from the plaintext type name every `index.save` starts
/// with. The 15 known bytes cover all 8 key positions; the name length before
/// them must decode too, which rejects any file that is not a header.
pub fn derive_key(index: &[u8]) -> Option<[u8; 8]> {
    let mut key: [Option<u8>; 8] = [None; 8];
    for (offset, &plain) in INDEX_TYPE_NAME.iter().enumerate() {
        let at = INDEX_TYPE_NAME_AT + offset;
        let byte = index.get(at)? ^ plain;
        match key[at % 8] {
            Some(known) if known != byte => return None,
            _ => key[at % 8] = Some(byte),
        }
    }
    let key = key.map(|byte| byte.unwrap_or(0));
    let name_len = (INDEX_TYPE_NAME.len() as u32 | 0x8000_0000).to_le_bytes();
    for (offset, &expected) in name_len.iter().enumerate() {
        let at = INDEX_TYPE_NAME_AT - 4 + offset;
        if index.get(at)? ^ key[at % 8] != expected {
            return None;
        }
    }
    Some(key)
}

pub fn xor(bytes: &[u8], key: &[u8; 8]) -> Vec<u8> {
    bytes
        .iter()
        .zip(key.iter().cycle())
        .map(|(byte, key)| byte ^ key)
        .collect()
}

/// XOR-decodes and inflates `data.save`. `None` when the key is wrong (no zlib
/// header) or the stream is damaged or larger than `limit`.
pub fn inflate(raw: &[u8], key: &[u8; 8], limit: usize) -> Option<Vec<u8>> {
    let plain = xor(raw, key);
    let (&cmf, &flg) = (plain.first()?, plain.get(1)?);
    if cmf & 0x0f != 8 || (u16::from(cmf) * 256 + u16::from(flg)) % 31 != 0 {
        return None;
    }
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&plain, limit).ok()
}

/// The decoded `SSaveGameHeader`.
#[derive(Debug, Clone, Default)]
pub struct Header {
    pub fourcc: Option<u32>,
    /// Game build as `major * 1_000_000 + minor * 1_000 + patch`.
    pub version: Option<u32>,
    pub crc32: Option<u32>,
    /// Inflated size of `data.save`.
    pub size: Option<u32>,
    /// Unix seconds.
    pub timestamp: Option<i64>,
    /// Localization key of the save's title (`UI_SAVETYPE_AUTOSAVE`).
    pub title: Option<String>,
    /// `ESaveType_AutoSave`, `ESaveType_LocalProfile`, ...
    pub save_type: Option<String>,
    pub slot: Option<u32>,
    pub requirements: Option<usize>,
}

pub fn read_header(plain: &[u8]) -> Option<Header> {
    let root = parse_document(plain)?;
    if !matches!(root, Value::Struct(_)) {
        return None;
    }
    let integer = |hash: u32| root.field(hash).and_then(Value::as_number);
    let metadata = root.field(FIELD_METADATA);
    let meta_text = |hash: u32| {
        metadata
            .and_then(|metadata| metadata.field(hash))
            .and_then(Value::as_text)
            .map(str::to_owned)
    };
    Some(Header {
        fourcc: integer(FIELD_FOURCC).and_then(to_u32),
        version: integer(FIELD_VERSION).and_then(to_u32),
        crc32: integer(FIELD_CRC32).and_then(to_u32),
        size: integer(FIELD_SIZE).and_then(to_u32),
        timestamp: integer(FIELD_TIMESTAMP).map(|seconds| seconds as i64),
        title: meta_text(FIELD_TITLE),
        save_type: meta_text(FIELD_SAVE_TYPE),
        slot: metadata
            .and_then(|metadata| metadata.field(FIELD_SLOT))
            .and_then(Value::as_number)
            .and_then(to_u32),
        requirements: metadata
            .and_then(|metadata| metadata.field(FIELD_REQUIREMENTS))
            .map(|list| list.items().len()),
    })
}

fn to_u32(value: f64) -> Option<u32> {
    (value >= 0.0 && value <= f64::from(u32::MAX)).then_some(value as u32)
}

#[derive(Clone, Copy)]
enum Primitive {
    Variant,
    Text,
    Bool,
    Void,
    F64,
    F32,
    I64,
    U64,
    I32,
    U32,
    I16,
    U16,
    I8,
    U8,
    Unknown,
}

impl Primitive {
    fn from_name(name: &str) -> Self {
        match name {
            "ZVariant" => Primitive::Variant,
            "ZString" => Primitive::Text,
            "bool" => Primitive::Bool,
            "void" => Primitive::Void,
            "float64" => Primitive::F64,
            "float32" => Primitive::F32,
            "int64" => Primitive::I64,
            "uint64" => Primitive::U64,
            "int32" => Primitive::I32,
            "uint32" => Primitive::U32,
            "int16" => Primitive::I16,
            "uint16" => Primitive::U16,
            "int8" => Primitive::I8,
            "uint8" => Primitive::U8,
            // Enums are stored by name.
            _ if name.starts_with('E') => Primitive::Text,
            _ => Primitive::Unknown,
        }
    }
}

#[derive(Clone)]
enum Shape {
    Struct(Vec<(u32, usize)>),
    Dynamic(usize),
    Pair(usize, usize),
    Array(usize),
    Primitive(Primitive),
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    strings: Vec<String>,
    types: Vec<Shape>,
    nodes: usize,
    text_bytes: usize,
}

/// Parses one serialized value (after the 4-byte format tag).
pub fn parse_document(bytes: &[u8]) -> Option<Value> {
    let mut reader = Reader {
        bytes,
        at: 4,
        strings: Vec::new(),
        types: Vec::new(),
        nodes: 0,
        text_bytes: 0,
    };
    let root = reader.type_ref(0)?;
    reader.value(root, 0)
}

impl Reader<'_> {
    fn take(&mut self, len: usize) -> Option<&[u8]> {
        let end = self.at.checked_add(len)?;
        let slice = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(slice)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.at)
    }

    /// Counts one more value; `None` once a hostile file asks for too many.
    fn node(&mut self) -> Option<()> {
        self.nodes += 1;
        (self.nodes <= MAX_NODES).then_some(())
    }

    fn string(&mut self) -> Option<String> {
        let header = self.u32()?;
        let text = if header & 0x8000_0000 == 0 {
            self.strings.get(header as usize)?.clone()
        } else {
            let len = (header & 0x7fff_ffff) as usize;
            let text = String::from_utf8_lossy(self.take(len)?).into_owned();
            self.strings.push(text.clone());
            text
        };
        // A back-reference copies the text, so cap what references can build.
        self.text_bytes = self.text_bytes.saturating_add(text.len());
        (self.text_bytes <= MAX_TEXT_BYTES).then_some(text)
    }

    fn type_ref(&mut self, depth: usize) -> Option<usize> {
        if depth > MAX_DEPTH {
            return None;
        }
        let [kind] = self.array()?;
        if kind == 0 {
            let index = self.u32()? as usize;
            return (index < self.types.len()).then_some(index);
        }
        let name = self.string()?;
        let index = self.types.len();
        self.types.push(Shape::Primitive(Primitive::Unknown));
        let shape = match kind {
            1 => {
                self.u32()?;
                let count = self.u32()? as usize;
                if count > self.remaining() {
                    return None;
                }
                let mut fields = Vec::with_capacity(count);
                for _ in 0..count {
                    let hash = self.u32()?;
                    fields.push((hash, self.type_ref(depth + 1)?));
                }
                match (name.as_str(), fields.as_slice()) {
                    ("ZDynamicObject", [(_, value)]) => Shape::Dynamic(*value),
                    ("SDynamicObjectKeyValuePair", [(_, key), (_, value)]) => {
                        Shape::Pair(*key, *value)
                    }
                    _ => Shape::Struct(fields),
                }
            }
            2 => Shape::Array(self.type_ref(depth + 1)?),
            3 => Shape::Primitive(Primitive::from_name(&name)),
            _ => return None,
        };
        *self.types.get_mut(index)? = shape;
        Some(index)
    }

    fn value(&mut self, type_index: usize, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.node()?;
        match self.types.get(type_index)?.clone() {
            Shape::Dynamic(inner) => self.value(inner, depth + 1),
            Shape::Struct(fields) => {
                let mut values = Vec::with_capacity(fields.len());
                for (hash, field_type) in fields {
                    values.push((hash, self.value(field_type, depth + 1)?));
                }
                Some(Value::Struct(values))
            }
            Shape::Pair(key, value) => Some(Value::Object(vec![self.pair(key, value, depth)?])),
            Shape::Array(element) => {
                let count = self.u32()? as usize;
                if count > self.remaining() {
                    return None;
                }
                if let Some(Shape::Pair(key, value)) = self.types.get(element).cloned() {
                    let mut entries = Vec::with_capacity(count);
                    for _ in 0..count {
                        entries.push(self.pair(key, value, depth)?);
                    }
                    return Some(Value::Object(entries));
                }
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    items.push(self.value(element, depth + 1)?);
                }
                Some(Value::Array(items))
            }
            Shape::Primitive(primitive) => self.primitive(primitive, depth),
        }
    }

    fn pair(&mut self, key: usize, value: usize, depth: usize) -> Option<(String, Value)> {
        self.node()?;
        let Value::Text(key) = self.value(key, depth + 1)? else {
            return None;
        };
        Some((key, self.value(value, depth + 1)?))
    }

    fn primitive(&mut self, primitive: Primitive, depth: usize) -> Option<Value> {
        let number = match primitive {
            Primitive::Variant => {
                let inner = self.type_ref(depth + 1)?;
                return self.value(inner, depth + 1);
            }
            Primitive::Text => return self.string().map(Value::Text),
            Primitive::Bool => return self.array::<1>().map(|[byte]| Value::Bool(byte != 0)),
            Primitive::Void => return Some(Value::Void),
            Primitive::Unknown => return None,
            Primitive::F64 => f64::from_le_bytes(self.array()?),
            Primitive::F32 => f64::from(f32::from_le_bytes(self.array()?)),
            Primitive::I64 => i64::from_le_bytes(self.array()?) as f64,
            Primitive::U64 => u64::from_le_bytes(self.array()?) as f64,
            Primitive::I32 => f64::from(i32::from_le_bytes(self.array()?)),
            Primitive::U32 => f64::from(u32::from_le_bytes(self.array()?)),
            Primitive::I16 => f64::from(i16::from_le_bytes(self.array()?)),
            Primitive::U16 => f64::from(u16::from_le_bytes(self.array()?)),
            Primitive::I8 => f64::from(i8::from_le_bytes(self.array()?)),
            Primitive::U8 => f64::from(u8::from_le_bytes(self.array()?)),
        };
        Some(Value::Number(number))
    }
}
