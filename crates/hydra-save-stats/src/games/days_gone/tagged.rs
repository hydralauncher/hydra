//! Bend's Unreal Engine 4.11 fork writes `GVAS` files that the shared
//! `formats::gvas` reader cannot open, so this is a small reader for exactly
//! that dialect. Every difference was checked byte by byte on real
//! `profile.sav` files:
//! - The header is `GVAS`, the save game version (34), the UE4 object version
//!   (500), the engine version and branch, then the save class. There is no
//!   custom version table, although 34 is above the engine's own versions.
//! - Tags are the pre-UE5 layout `Name, Type, Size, ArrayIndex` plus the
//!   type fields, with no property guid byte (object version below 503).
//! - `MapProperty` tags carry no key or value type (below 509), so map
//!   entries are read by trying the layouts Bend uses and keeping the one
//!   that fills the tag exactly.
//! - Arrays of structs carry no inner tag: each element is a tagged property
//!   list ending in `None`. An inner tag is still accepted when one follows.
//!
//! Layout facts (tag fields and object version numbers) come from CUE4Parse
//! (Apache-2.0, https://github.com/FabianFG/CUE4Parse) and uesave by trumank
//! (MIT, https://github.com/trumank/uesave-rs); no code copied.

use crate::bytes::Reader;

/// Bend's profile nests three levels; anything deeper is hostile.
const MAX_DEPTH: usize = 16;
/// Object version that adds the property guid byte to every tag.
const UE4_PROPERTY_GUID_IN_PROPERTY_TAG: u32 = 503;
/// Object version that adds key and value types to map and set tags.
const UE4_PROPERTY_TAG_SET_MAP_SUPPORT: u32 = 509;
/// Object version that adds the struct guid to struct tags.
const UE4_STRUCT_GUID_IN_PROPERTY_TAG: u32 = 441;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub save_game_version: u32,
    pub ue4_version: u32,
    pub engine: String,
    pub save_class: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub name: String,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Float(f64),
    Byte(u8),
    /// Str, Name, Object and enum values (`EnumName::Value`).
    Str(String),
    Struct(Vec<Property>),
    /// `DateTime`/`Timespan` ticks.
    Ticks(i64),
    /// Vector, Rotator, Quat, LinearColor and the like.
    Floats(Vec<f64>),
    Array(Vec<Value>),
    /// A raw byte array (thumbnails), kept as its length.
    Bytes(usize),
    Map(Vec<(Value, Value)>),
    /// Skipped by its tag size.
    Unknown,
}

impl Value {
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Self::Int(value) => Some(value),
            Self::Byte(value) => Some(i64::from(value)),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Self::Float(value) => Some(value),
            Self::Int(value) => Some(value as f64),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Self::Bool(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_struct(&self) -> Option<&[Property]> {
        match self {
            Self::Struct(fields) => Some(fields),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Value]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&[(Value, Value)]> {
        match self {
            Self::Map(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        field(self.as_struct()?, name)
    }
}

pub fn field<'a>(properties: &'a [Property], name: &str) -> Option<&'a Value> {
    properties
        .iter()
        .find(|property| property.name == name)
        .map(|property| &property.value)
}

/// What one reader pass left behind, for the integrity block.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stats {
    /// Values skipped because their layout was not understood.
    pub unknown_values: u32,
}

pub struct Parser<'a> {
    reader: Reader<'a>,
    ue4: u32,
    depth: usize,
    pub stats: Stats,
}

impl<'a> Parser<'a> {
    /// Reads the header; the parser then stands at the first property.
    pub fn new(bytes: &'a [u8]) -> Option<(Header, Self)> {
        let mut reader = Reader::new(bytes);
        if reader.take(4)? != b"GVAS" {
            return None;
        }
        let save_game_version = reader.u32()?;
        let ue4_version = reader.u32()?;
        // Engine versions 2 and 3 are the stock layouts with custom versions
        // (and a UE5 version for 3); Bend writes its own 34 without either.
        if save_game_version == 3 {
            reader.u32()?;
        }
        let major = reader.u16()?;
        let minor = reader.u16()?;
        let patch = reader.u16()?;
        let _changelist = reader.u32()?;
        let _branch = fstring(&mut reader)?;
        if matches!(save_game_version, 2 | 3) {
            let _format = reader.u32()?;
            let count = usize::try_from(reader.u32()?).ok()?;
            reader.skip(count.checked_mul(20)?)?;
        }
        let save_class = fstring(&mut reader)?;
        let header = Header {
            save_game_version,
            ue4_version,
            engine: format!("{major}.{minor}.{patch}"),
            save_class,
        };
        let parser = Self {
            reader,
            ue4: ue4_version,
            depth: 0,
            stats: Stats::default(),
        };
        Some((header, parser))
    }

    pub fn remaining(&self) -> usize {
        self.reader.remaining()
    }

    pub fn u32(&mut self) -> Option<u32> {
        self.reader.u32()
    }

    pub fn i32(&mut self) -> Option<i32> {
        self.reader.i32()
    }

    pub fn string(&mut self) -> Option<String> {
        fstring(&mut self.reader)
    }

    /// Tagged properties up to `None`. `None` on a broken tag; `out` keeps
    /// what came before it.
    pub fn properties_into(&mut self, out: &mut Vec<Property>) -> Option<()> {
        self.depth += 1;
        let result = (|| {
            if self.depth > MAX_DEPTH {
                return None;
            }
            while let Some(tag) = self.tag()? {
                out.push(self.tagged_value(tag)?);
            }
            Some(())
        })();
        self.depth -= 1;
        result
    }

    fn properties(&mut self) -> Option<Vec<Property>> {
        let mut out = Vec::new();
        self.properties_into(&mut out)?;
        Some(out)
    }

    fn tag(&mut self) -> Option<Option<Tag>> {
        let name = self.string()?;
        if name == "None" || name.is_empty() {
            return Some(None);
        }
        let kind = self.string()?;
        let size = usize::try_from(self.reader.i32()?).ok()?;
        let _array_index = self.reader.u32()?;
        let mut tag = Tag {
            name,
            kind,
            inner: String::new(),
            size,
            bool_value: false,
        };
        match tag.kind.as_str() {
            "StructProperty" => {
                tag.inner = self.string()?;
                if self.ue4 >= UE4_STRUCT_GUID_IN_PROPERTY_TAG {
                    self.reader.skip(16)?;
                }
            }
            "BoolProperty" => tag.bool_value = self.reader.u8()? != 0,
            "ByteProperty" | "EnumProperty" | "ArrayProperty" => tag.inner = self.string()?,
            "SetProperty" if self.ue4 >= UE4_PROPERTY_TAG_SET_MAP_SUPPORT => {
                tag.inner = self.string()?;
            }
            "MapProperty" if self.ue4 >= UE4_PROPERTY_TAG_SET_MAP_SUPPORT => {
                // Typed maps come from newer forks only; their entries are
                // read the same way as untyped ones.
                self.string()?;
                self.string()?;
            }
            _ => {}
        }
        if self.ue4 >= UE4_PROPERTY_GUID_IN_PROPERTY_TAG && self.reader.u8()? != 0 {
            self.reader.skip(16)?;
        }
        Some(Some(tag))
    }

    fn tagged_value(&mut self, tag: Tag) -> Option<Property> {
        let start = self.reader.pos();
        let end = start.checked_add(tag.size)?;
        if tag.size > self.reader.remaining() {
            return None;
        }
        let value = if tag.kind == "BoolProperty" {
            Value::Bool(tag.bool_value)
        } else {
            let value = self.nested(|parser| parser.value(&tag));
            match value {
                Some(value) if self.reader.pos() == end => value,
                _ => {
                    self.stats.unknown_values += 1;
                    Value::Unknown
                }
            }
        };
        self.reader.seek(end)?;
        Some(Property {
            name: tag.name,
            value,
        })
    }

    fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        self.depth += 1;
        let result = if self.depth > MAX_DEPTH {
            None
        } else {
            read(self)
        };
        self.depth -= 1;
        result
    }

    fn value(&mut self, tag: &Tag) -> Option<Value> {
        match tag.kind.as_str() {
            "ByteProperty" | "EnumProperty" if tag.size == 1 => {
                Some(Value::Byte(self.reader.u8()?))
            }
            "StructProperty" => self.struct_value(&tag.inner, Some(tag.size)),
            "ArrayProperty" => self.array(tag),
            "MapProperty" => self.map(tag.size),
            kind => self.scalar(kind),
        }
    }

    /// A value whose width comes from its type alone.
    fn scalar(&mut self, kind: &str) -> Option<Value> {
        let reader = &mut self.reader;
        Some(match kind {
            "BoolProperty" => Value::Bool(reader.u8()? != 0),
            "Int8Property" => Value::Int(i64::from(reader.u8()? as i8)),
            "Int16Property" => Value::Int(i64::from(reader.u16()? as i16)),
            "UInt16Property" => Value::Int(i64::from(reader.u16()?)),
            "IntProperty" => Value::Int(i64::from(reader.i32()?)),
            "UInt32Property" => Value::Int(i64::from(reader.u32()?)),
            "Int64Property" => Value::Int(reader.i64()?),
            "FloatProperty" => Value::Float(f64::from(reader.f32()?)),
            "DoubleProperty" => Value::Float(reader.f64()?),
            "StrProperty"
            | "NameProperty"
            | "ObjectProperty"
            | "ClassProperty"
            | "WeakObjectProperty"
            | "SoftObjectProperty"
            | "AssetObjectProperty"
            | "ByteProperty"
            | "EnumProperty" => Value::Str(fstring(reader)?),
            _ => return None,
        })
    }

    fn struct_value(&mut self, name: &str, size: Option<usize>) -> Option<Value> {
        let floats = |count: usize| (count, size.is_none_or(|size| size == count * 4));
        let value = match name {
            "DateTime" | "Timespan" => Value::Ticks(self.reader.i64()?),
            "Vector" | "Rotator" => self.floats(floats(3))?,
            "Vector2D" => self.floats(floats(2))?,
            "Quat" | "LinearColor" | "Vector4" | "Plane" => self.floats(floats(4))?,
            "Color" => {
                self.reader.skip(4)?;
                Value::Unknown
            }
            "Guid" => {
                self.reader.skip(16)?;
                Value::Unknown
            }
            _ => Value::Struct(self.properties()?),
        };
        Some(value)
    }

    fn floats(&mut self, (count, fits): (usize, bool)) -> Option<Value> {
        if !fits {
            return None;
        }
        let mut values = Vec::with_capacity(count);
        for _ in 0..count {
            values.push(f64::from(self.reader.f32()?));
        }
        Some(Value::Floats(values))
    }

    fn count(&mut self, min_bytes: usize) -> Option<usize> {
        let count = usize::try_from(self.reader.i32()?).ok()?;
        (count <= self.reader.remaining() / min_bytes.max(1)).then_some(count)
    }

    fn array(&mut self, tag: &Tag) -> Option<Value> {
        let count = self.count(1)?;
        let mut items = Vec::with_capacity(count.min(1024));
        match tag.inner.as_str() {
            "ByteProperty" if tag.size == count.checked_add(4)? => {
                self.reader.skip(count)?;
                return Some(Value::Bytes(count));
            }
            "StructProperty" => {
                let struct_name = self.inner_struct_tag(&tag.name)?;
                for _ in 0..count {
                    let before = self.reader.pos();
                    let item = self.nested(|parser| match &struct_name {
                        Some(name) => parser.struct_value(name, None),
                        None => parser.properties().map(Value::Struct),
                    })?;
                    if self.reader.pos() == before {
                        return None;
                    }
                    items.push(item);
                }
            }
            inner => {
                for _ in 0..count {
                    let before = self.reader.pos();
                    items.push(self.scalar(inner)?);
                    if self.reader.pos() == before {
                        return None;
                    }
                }
            }
        }
        Some(Value::Array(items))
    }

    /// Stock UE4 writes one tag naming the element struct before struct
    /// array elements; Bend's fork does not. A tag is recognized by the array
    /// name followed by `StructProperty`.
    fn inner_struct_tag(&mut self, array_name: &str) -> Option<Option<String>> {
        let mut probe = self.reader.clone();
        let is_tag = fstring(&mut probe).is_some_and(|name| name == array_name)
            && fstring(&mut probe).is_some_and(|kind| kind == "StructProperty");
        if !is_tag {
            return Some(None);
        }
        let tag = self.tag()?.filter(|tag| !tag.inner.is_empty())?;
        Some(Some(tag.inner))
    }

    /// Untyped map: the removed count, the entry count, then entries. Bend's
    /// maps seen so far are `Name -> Int`; other layouts are tried in turn
    /// and the one that ends exactly at the tag end wins.
    fn map(&mut self, size: usize) -> Option<Value> {
        let start = self.reader.pos();
        let end = start.checked_add(size)?;
        for layout in [
            MapLayout::NameInt,
            MapLayout::NameStruct,
            MapLayout::NameName,
            MapLayout::IntInt,
            MapLayout::NameBool,
        ] {
            self.reader.seek(start)?;
            let unknown = self.stats.unknown_values;
            if let Some(entries) = self.map_entries(layout)
                && self.reader.pos() == end
            {
                return Some(Value::Map(entries));
            }
            self.stats.unknown_values = unknown;
        }
        None
    }

    fn map_entries(&mut self, layout: MapLayout) -> Option<Vec<(Value, Value)>> {
        if self.reader.i32()? != 0 {
            // Removed keys only appear in delta saves.
            return None;
        }
        let count = self.count(5)?;
        let mut entries = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            let entry = match layout {
                MapLayout::NameInt => (self.string_value()?, self.scalar("IntProperty")?),
                MapLayout::NameStruct => (
                    self.string_value()?,
                    Value::Struct(self.nested(Self::properties)?),
                ),
                MapLayout::NameName => (self.string_value()?, self.string_value()?),
                MapLayout::IntInt => (self.scalar("IntProperty")?, self.scalar("IntProperty")?),
                MapLayout::NameBool => (self.string_value()?, Value::Bool(self.reader.u8()? != 0)),
            };
            entries.push(entry);
        }
        Some(entries)
    }

    /// A non-empty printable FString, the shape of every name key.
    fn string_value(&mut self) -> Option<Value> {
        let text = self.string()?;
        let printable = !text.is_empty() && text.chars().all(|c| !c.is_control());
        printable.then_some(Value::Str(text))
    }
}

#[derive(Clone, Copy)]
enum MapLayout {
    NameInt,
    NameStruct,
    NameName,
    IntInt,
    NameBool,
}

struct Tag {
    name: String,
    kind: String,
    /// Struct name, enum name or array element type.
    inner: String,
    size: usize,
    bool_value: bool,
}

/// An `FString`: i32 length with the terminator; negative means UTF-16.
pub fn fstring(reader: &mut Reader) -> Option<String> {
    let len = reader.i32()?;
    if len == 0 {
        return Some(String::new());
    }
    if len > 0 {
        let bytes = reader.take(usize::try_from(len).ok()?)?;
        let bytes = bytes.strip_suffix(&[0]).unwrap_or(bytes);
        Some(bytes.iter().map(|&byte| char::from(byte)).collect())
    } else {
        let units = usize::try_from(len.checked_neg()?).ok()?;
        let bytes = reader.take(units.checked_mul(2)?)?;
        let mut code_units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        if code_units.last() == Some(&0) {
            code_units.pop();
        }
        Some(
            char::decode_utf16(code_units)
                .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect(),
        )
    }
}

/// Unix milliseconds of an `FDateTime` tick count.
pub fn ticks_to_unix_ms(ticks: i64) -> Option<i64> {
    const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
    if ticks <= 0 {
        return None;
    }
    Some(ticks.checked_sub(UNIX_EPOCH_TICKS)? / 10_000)
}
