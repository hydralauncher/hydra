//! Unreal Engine `USaveGame` files (`GVAS` magic), as written by
//! `UGameplayStatics::SaveGameToSlot`: a header, then the save object's tagged
//! properties until `None`.
//!
//! Two property tag layouts exist:
//! - UE4 and UE5 before object version 1012: `Name, Type, Size, ArrayIndex`,
//!   then type-specific fields (struct name and guid, enum name, inner types),
//!   then an optional property guid.
//! - UE5 object version 1012 (`PROPERTY_TAG_COMPLETE_TYPE_NAME`) and later:
//!   `Name`, the full type as a tree of `(name, child count)` nodes, `Size`, a
//!   flags byte, then optional array index, property guid and extensions. Bools
//!   live in the flags; the tree carries struct and enum paths so containers of
//!   structs need no inner tag.
//!
//! Names are written as strings because save games go through
//! `FObjectAndNameAsStringProxyArchive`. Values with a size we cannot decode
//! are skipped by their tag size and kept as `Value::Unknown`, so one odd
//! property never loses the rest of the file.
//!
//! Sources (layout facts only, no code copied): uesave by trumank (MIT,
//! https://github.com/trumank/uesave-rs) for the header and the 5.4+ tag;
//! CUE4Parse (Apache-2.0, https://github.com/FabianFG/CUE4Parse,
//! `FPropertyTag`, `ObjectVersion`) for the flag bits, the extension fields
//! and the object version numbers; UeSaveGame by CrystalFerrai (Apache-2.0)
//! for the byte after the class name. The new layout was checked byte by
//! byte on Clair Obscur: Expedition 33 saves (UE 5.4.4, object version 1012).
//! The old layout is implemented from the same sources and only checked on
//! hand-built files.

use crate::bytes::Reader;

/// Containers and structs nest deeper than this only in hostile files.
const MAX_DEPTH: usize = 48;
/// A property type tree is a handful of nodes (`MapProperty(K, V)` with struct
/// paths is about seven).
const MAX_TYPE_NODES: usize = 64;

/// UE5 object version that adds the tag extension byte and the object's
/// serialization control byte.
const UE5_PROPERTY_TAG_EXTENSION: u32 = 1011;
/// UE5 object version that switches tags to the full type name tree.
const UE5_PROPERTY_TAG_COMPLETE_TYPE_NAME: u32 = 1012;
/// UE5 object version from which vectors, rotators and quats are doubles.
const UE5_LARGE_WORLD_COORDINATES: u32 = 1004;
/// UE5 object version from which soft object paths are package, asset and
/// sub-path instead of one asset path and a sub-path.
const UE5_SOFT_OBJECT_PATH_TOP_LEVEL: u32 = 1007;
/// UE4 object versions that add tag fields.
const UE4_ARRAY_PROPERTY_INNER_TAGS: u32 = 282;
const UE4_STRUCT_GUID_IN_PROPERTY_TAG: u32 = 441;
const UE4_PROPERTY_GUID_IN_PROPERTY_TAG: u32 = 503;

/// New-format tag flags.
const FLAG_HAS_ARRAY_INDEX: u8 = 0x01;
const FLAG_HAS_PROPERTY_GUID: u8 = 0x02;
const FLAG_HAS_PROPERTY_EXTENSIONS: u8 = 0x04;
const FLAG_BINARY_OR_NATIVE: u8 = 0x08;
const FLAG_BOOL_TRUE: u8 = 0x10;
const FLAG_SKIPPED: u8 = 0x20;
/// Extension bit that adds the overridable-operation fields.
const EXTENSION_OVERRIDABLE: u8 = 0x02;
/// An `FGuid`: four `u32`s.
const OBJECT_GUID_BYTES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineVersion {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
    /// The build's changelist; licensee builds set the top bit.
    pub changelist: u32,
    pub branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// `SaveGameFileVersion`: 1 initial, 2 adds custom versions, 3 adds the
    /// UE5 object version.
    pub save_game_version: u32,
    pub ue4_version: u32,
    pub ue5_version: Option<u32>,
    pub engine: EngineVersion,
    pub custom_versions: Vec<([u8; 16], i32)>,
    /// The save object's class path, for example
    /// `/Game/Save/BP_SaveGame.BP_SaveGame_C`.
    pub save_class: String,
}

/// A property type: `IntProperty`, or `MapProperty(NameProperty,
/// StructProperty(S_Data(/Game/Path), <guid>))`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TypeName {
    pub name: String,
    pub params: Vec<TypeName>,
}

impl TypeName {
    fn leaf(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            params: Vec::new(),
        }
    }

    fn param(&self, index: usize) -> Option<&TypeName> {
        self.params.get(index)
    }

    /// The struct name of a `StructProperty`, the enum of an
    /// `EnumProperty`/`ByteProperty`.
    pub fn first_param_name(&self) -> Option<&str> {
        self.params
            .first()
            .map(|param| param.name.as_str())
            .filter(|name| *name != "None")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub name: String,
    pub array_index: u32,
    pub type_name: TypeName,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Text {
    /// Culture-invariant or empty text.
    Invariant(Option<String>),
    /// Localized text with its source string.
    Base {
        namespace: String,
        key: String,
        source: String,
    },
    StringTable {
        table: String,
        key: String,
    },
    /// Upper/lower-case transform of another text.
    Transformed(Box<Text>),
}

impl Text {
    pub fn display(&self) -> Option<&str> {
        match self {
            Self::Invariant(text) => text.as_deref(),
            Self::Base { source, .. } => Some(source),
            Self::StringTable { key, .. } => Some(key),
            Self::Transformed(inner) => inner.display(),
        }
    }
}

/// Structs with a native binary layout instead of tagged properties.
#[derive(Debug, Clone, PartialEq)]
pub enum Native {
    /// Vector, Vector2D, Vector4, Rotator (pitch, yaw, roll), Quat (x, y, z,
    /// w), LinearColor, Plane, Box (min xyz, max xyz).
    Floats(Vec<f64>),
    /// IntPoint, IntVector, FrameNumber.
    Ints(Vec<i64>),
    /// Color as BGRA.
    Color([u8; 4]),
    Guid([u8; 16]),
    /// DateTime and Timespan: 100 ns ticks (DateTime counts from 0001-01-01).
    Ticks(i64),
    GameplayTags(Vec<String>),
    SoftObjectPath(SoftObjectPath),
    /// A native struct we do not know, kept only as its length.
    Opaque(usize),
    /// `FInstancedStruct`: the path of the struct it holds and that struct's
    /// tagged properties; an empty instance has an empty path. Decoded only
    /// by [`parse_from`], [`parse_properties`] and [`parse_trailing_objects`];
    /// [`parse`] keeps the length only, as `Opaque`.
    Instanced {
        struct_path: String,
        properties: Vec<Property>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SoftObjectPath {
    /// `/Game/Maps/Level` (UE5) or the whole `/Game/Maps/Level.Level` (UE4).
    pub package: String,
    pub asset: String,
    pub sub_path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    Byte(u8),
    /// Str, Name, Object, Class, Enum and enum-backed Byte values. Enum values
    /// look like `EnumName::Value`.
    Str(String),
    Text(Text),
    SoftObject(SoftObjectPath),
    Struct(Vec<Property>),
    Native(Native),
    Array(Vec<Value>),
    Set(Vec<Value>),
    Map(Vec<(Value, Value)>),
    /// Serialized but skipped by the engine (new-format `SkippedSerialize`).
    Skipped,
    /// A value we could not decode, skipped by its tag size (bytes).
    Unknown(usize),
    /// A byte array (`ArrayProperty` of plain `ByteProperty`, 5.4+ tag
    /// layout) kept whole. Only [`parse_with_byte_arrays`] produces it; the
    /// other readers give an `Array` of `Byte` values.
    Bytes(Vec<u8>),
}

impl Value {
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Self::Int(value) => Some(value),
            Self::UInt(value) => i64::try_from(value).ok(),
            Self::Byte(value) => Some(i64::from(value)),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Self::Float(value) => Some(value),
            Self::Int(value) => Some(value as f64),
            Self::UInt(value) => Some(value as f64),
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

    /// Array and set elements.
    pub fn as_list(&self) -> Option<&[Value]> {
        match self {
            Self::Array(items) | Self::Set(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&[(Value, Value)]> {
        match self {
            Self::Map(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn as_ticks(&self) -> Option<i64> {
        match self {
            Self::Native(Native::Ticks(ticks)) => Some(*ticks),
            _ => None,
        }
    }

    pub fn as_guid(&self) -> Option<&[u8; 16]> {
        match self {
            Self::Native(Native::Guid(guid)) => Some(guid),
            _ => None,
        }
    }

    /// A field of a tagged struct value (see [`field`]).
    pub fn get(&self, name: &str) -> Option<&Value> {
        field(self.as_struct()?, name)
    }
}

/// Finds a property by name. Blueprint struct fields are stored with a suffix
/// (`CurrentLevel_49_97AB711D48E18088A93C8DADFD96F854`); `name` matches both
/// the plain name and that suffixed form.
pub fn field<'a>(properties: &'a [Property], name: &str) -> Option<&'a Value> {
    properties
        .iter()
        .find(|property| property.array_index == 0 && name_matches(&property.name, name))
        .map(|property| &property.value)
}

/// True when `stored` is `wanted` or `wanted` plus a Blueprint field suffix
/// `_<number>_<32 hex digits>`.
pub fn name_matches(stored: &str, wanted: &str) -> bool {
    let Some(rest) = stored.strip_prefix(wanted) else {
        return false;
    };
    if rest.is_empty() {
        return true;
    }
    let Some(rest) = rest.strip_prefix('_') else {
        return false;
    };
    let Some((number, hex)) = rest.split_once('_') else {
        return false;
    };
    !number.is_empty()
        && number.bytes().all(|byte| byte.is_ascii_digit())
        && hex.len() == 32
        && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The index `N` of a Blueprint enum value `EnumName::NewEnumeratorN`.
pub fn bp_enumerator_index(value: &str) -> Option<u32> {
    let (_, label) = value.rsplit_once("::").unwrap_or(("", value));
    label.strip_prefix("NewEnumerator")?.parse().ok()
}

#[derive(Debug, Clone, PartialEq)]
pub struct SaveGame {
    pub header: Header,
    pub properties: Vec<Property>,
    /// Values skipped as `Value::Unknown`, anywhere in the tree.
    pub unknown_values: u32,
    /// Bytes after the properties and the object guid flag. Zero for a plain
    /// save object; native data follows for some classes.
    pub trailing_bytes: usize,
    /// False when the properties ended early (truncated or unreadable data).
    pub complete: bool,
}

impl SaveGame {
    pub fn get(&self, name: &str) -> Option<&Value> {
        field(&self.properties, name)
    }

    /// The `N` of a `..._VN_C` save class, which games bump when the save
    /// layout changes.
    pub fn class_version(&self) -> Option<u32> {
        let class = self.header.save_class.strip_suffix("_C")?;
        let (_, version) = class.rsplit_once("_V")?;
        version.parse().ok()
    }
}

pub fn is_gvas(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GVAS")
}

/// Reads the header only.
pub fn read_header(bytes: &[u8]) -> Option<Header> {
    let mut reader = Reader::new(bytes);
    header(&mut reader)
}

/// [`read_header`], with the offset of the first byte after the header (the
/// end of the save class name), for games that write their own data there
/// instead of tagged properties.
pub fn read_header_len(bytes: &[u8]) -> Option<(Header, usize)> {
    let mut reader = Reader::new(bytes);
    let header = header(&mut reader)?;
    Some((header, reader.pos()))
}

/// Reads a whole save file. `None` when the header is unreadable; a file that
/// breaks off later still returns what was read, with `complete: false`.
pub fn parse(bytes: &[u8]) -> Option<SaveGame> {
    let mut reader = Reader::new(bytes);
    let header = header(&mut reader)?;
    let mut parser = Parser {
        reader,
        ue4: header.ue4_version,
        ue5: header.ue5_version.unwrap_or(0),
        unknown: 0,
        depth: 0,
        instanced_structs: false,
        byte_arrays: false,
    };
    if parser.ue5 >= UE5_PROPERTY_TAG_EXTENSION {
        let control = parser.reader.u8()?;
        if control & EXTENSION_OVERRIDABLE != 0 {
            parser.reader.u8()?;
        }
    }
    let mut properties = Vec::new();
    let complete = parser.properties_into(&mut properties).is_some();
    let mut trailing_bytes = parser.reader.remaining();
    if complete {
        // UObject::Serialize writes a "has object guid" bool after the
        // properties, then the guid when it is set.
        if let Some(has_guid) = parser.reader.u32() {
            if has_guid != 0 {
                parser.reader.skip(16);
            }
            trailing_bytes = parser.reader.remaining();
        }
    }
    Some(SaveGame {
        header,
        properties,
        unknown_values: parser.unknown,
        trailing_bytes,
        complete,
    })
}

/// Like [`parse`], but top-level properties named in `skip` are stepped over
/// by their tag size and kept as `Value::Skipped`. Some games keep megabytes
/// of world state in one property a stats reader never needs; skipping it
/// saves the time and memory of decoding it.
pub fn parse_skipping(bytes: &[u8], skip: &[&str]) -> Option<SaveGame> {
    let mut reader = Reader::new(bytes);
    let header = header(&mut reader)?;
    let mut parser = Parser {
        reader,
        ue4: header.ue4_version,
        ue5: header.ue5_version.unwrap_or(0),
        unknown: 0,
        // The same depth `properties_into` gives top-level values.
        depth: 1,
        instanced_structs: false,
        byte_arrays: false,
    };
    if parser.ue5 >= UE5_PROPERTY_TAG_EXTENSION {
        let control = parser.reader.u8()?;
        if control & EXTENSION_OVERRIDABLE != 0 {
            parser.reader.u8()?;
        }
    }
    let mut properties = Vec::new();
    let complete = loop {
        let Some(tag) = parser.tag() else {
            break false;
        };
        let Some(tag) = tag else {
            break true;
        };
        if skip.contains(&tag.name.as_str()) {
            let end = parser.reader.pos().checked_add(tag.size);
            match end {
                Some(end) if tag.size <= parser.reader.remaining() => {
                    if parser.reader.seek(end).is_none() {
                        break false;
                    }
                }
                _ => break false,
            }
            properties.push(Property {
                name: tag.name,
                array_index: tag.array_index,
                type_name: tag.type_name,
                value: Value::Skipped,
            });
            continue;
        }
        match parser.tagged_value(tag) {
            Some(property) => properties.push(property),
            None => break false,
        }
    };
    let mut trailing_bytes = parser.reader.remaining();
    // The object guid flag, as in `parse`.
    if complete && let Some(has_guid) = parser.reader.u32() {
        if has_guid != 0 {
            parser.reader.skip(16);
        }
        trailing_bytes = parser.reader.remaining();
    }
    Some(SaveGame {
        header,
        properties,
        unknown_values: parser.unknown,
        trailing_bytes,
        complete,
    })
}

/// Like [`parse_skipping`], for a header the caller read itself because the
/// game writes its own fields around the stock ones: the save object's
/// properties (with their serialization control byte) start at `start` and
/// are read with `header`'s object versions. Unlike [`parse`] and
/// [`parse_skipping`], this also decodes `InstancedStruct` values (see
/// [`Native::Instanced`]).
pub fn parse_from(bytes: &[u8], header: Header, start: usize, skip: &[&str]) -> Option<SaveGame> {
    parse_object(bytes, header, start, skip, false)
}

/// Like [`parse_skipping`], but every byte array (`ArrayProperty` of plain
/// `ByteProperty`) in a file with the 5.4+ tag layout comes back whole as
/// [`Value::Bytes`] instead of one `Value::Byte` per byte, and
/// `InstancedStruct` values are decoded as in [`parse_from`]. For games that
/// keep sub-objects as serialized byte arrays, which [`parse_properties`]
/// can then read.
pub fn parse_with_byte_arrays(bytes: &[u8], skip: &[&str]) -> Option<SaveGame> {
    let mut reader = Reader::new(bytes);
    let header = header(&mut reader)?;
    let start = reader.pos();
    parse_object(bytes, header, start, skip, true)
}

fn parse_object(
    bytes: &[u8],
    header: Header,
    start: usize,
    skip: &[&str],
    byte_arrays: bool,
) -> Option<SaveGame> {
    let mut reader = Reader::new(bytes);
    reader.seek(start)?;
    let mut parser = Parser {
        reader,
        ue4: header.ue4_version,
        ue5: header.ue5_version.unwrap_or(0),
        unknown: 0,
        // The same depth `properties_into` gives top-level values.
        depth: 1,
        instanced_structs: true,
        byte_arrays,
    };
    if parser.ue5 >= UE5_PROPERTY_TAG_EXTENSION {
        let control = parser.reader.u8()?;
        if control & EXTENSION_OVERRIDABLE != 0 {
            parser.reader.u8()?;
        }
    }
    let mut properties = Vec::new();
    let complete = parser.top_level_into(&mut properties, skip);
    let (trailing_bytes, complete) = parser.object_guid_flag(complete);
    Some(SaveGame {
        header,
        properties,
        unknown_values: parser.unknown,
        trailing_bytes,
        complete,
    })
}

/// A tagged property list read without a file header (see
/// [`parse_properties`] and [`parse_trailing_objects`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PropertyList {
    pub properties: Vec<Property>,
    /// Values skipped as `Value::Unknown`, anywhere in the list.
    pub unknown_values: u32,
    /// Bytes after `None` and the object guid flag.
    pub trailing_bytes: usize,
    /// False when the list ended early (truncated or unreadable data).
    pub complete: bool,
}

/// Reads a bare tagged property list: an object serialized with
/// `FObjectAndNameAsStringProxyArchive` but without the GVAS header, as some
/// games keep sub-objects in byte arrays. `ue4` and `ue5` are the object
/// versions of the file the bytes came from (0 for none). `control_byte` says
/// whether the list starts with the serialization control byte
/// `UObject::Serialize` writes from UE5 object version 1011; a list written
/// by `UObject::Serialize` also ends with the object guid flag, which is read
/// when present. Decodes `InstancedStruct` values like [`parse_from`].
/// `None` only when the control byte is missing.
pub fn parse_properties(
    bytes: &[u8],
    ue4: u32,
    ue5: u32,
    control_byte: bool,
) -> Option<PropertyList> {
    let mut parser = Parser {
        reader: Reader::new(bytes),
        ue4,
        ue5,
        unknown: 0,
        depth: 1,
        instanced_structs: true,
        byte_arrays: false,
    };
    if control_byte && ue5 >= UE5_PROPERTY_TAG_EXTENSION {
        let control = parser.reader.u8()?;
        if control & EXTENSION_OVERRIDABLE != 0 {
            parser.reader.u8()?;
        }
    }
    let mut properties = Vec::new();
    let complete = parser.top_level_into(&mut properties, &[]);
    let (trailing_bytes, complete) = parser.object_guid_flag(complete);
    Some(PropertyList {
        properties,
        unknown_values: parser.unknown,
        trailing_bytes,
        complete,
    })
}

/// Objects serialized after the save object (see [`parse_trailing_objects`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrailingObjects {
    pub objects: Vec<PropertyList>,
    /// Bytes left after the last object read.
    pub trailing_bytes: usize,
}

/// Reads objects a save class serializes one after another after its own
/// properties, as TT Games' `TtSaveGame` does with one object per `SaveData`
/// entry (uesave issue #95, facts only). Each is laid out like the save
/// object: the control byte, tagged properties to `None`, the object guid
/// flag. `save` is the result of [`parse`], [`parse_skipping`] or
/// [`parse_from`] on the same `bytes`; reading starts where it ended
/// (`trailing_bytes` from the end). Reads at most `max` objects and stops at
/// the first that does not parse to `None`, and at an object without
/// properties that does not spell `None` out (zero padding reads as one).
/// Decodes `InstancedStruct` values like [`parse_from`].
pub fn parse_trailing_objects(bytes: &[u8], save: &SaveGame, max: usize) -> TrailingObjects {
    let mut start = bytes.len().saturating_sub(save.trailing_bytes);
    let mut objects = Vec::new();
    if save.complete {
        let ue4 = save.header.ue4_version;
        let ue5 = save.header.ue5_version.unwrap_or(0);
        while objects.len() < max {
            let Some(rest) = bytes.get(start..).filter(|rest| !rest.is_empty()) else {
                break;
            };
            let Some(object) = parse_properties(rest, ue4, ue5, true) else {
                break;
            };
            let consumed = rest.len().saturating_sub(object.trailing_bytes);
            if !object.complete
                || consumed == 0
                || (object.properties.is_empty() && !starts_with_none(rest, ue5))
            {
                break;
            }
            start += consumed;
            objects.push(object);
        }
    }
    TrailingObjects {
        objects,
        trailing_bytes: bytes.len().saturating_sub(start),
    }
}

/// Whether an object's properties, after its control byte, start with the
/// `None` terminator.
fn starts_with_none(object: &[u8], ue5: u32) -> bool {
    const NONE: &[u8] = b"\x05\0\0\0None\0";
    let mut start = 0;
    if ue5 >= UE5_PROPERTY_TAG_EXTENSION {
        let Some(&control) = object.first() else {
            return false;
        };
        start = if control & EXTENSION_OVERRIDABLE != 0 {
            2
        } else {
            1
        };
    }
    object
        .get(start..)
        .is_some_and(|properties| properties.starts_with(NONE))
}

fn header(reader: &mut Reader) -> Option<Header> {
    if reader.take(4)? != b"GVAS" {
        return None;
    }
    let save_game_version = reader.u32()?;
    let ue4_version = reader.u32()?;
    let ue5_version = if save_game_version >= 3 {
        Some(reader.u32()?)
    } else {
        None
    };
    let engine = EngineVersion {
        major: reader.u16()?,
        minor: reader.u16()?,
        patch: reader.u16()?,
        changelist: reader.u32()?,
        branch: fstring(reader)?,
    };
    let mut custom_versions = Vec::new();
    if save_game_version >= 2 {
        let _format = reader.u32()?;
        let count = reader.u32()? as usize;
        // Each entry is a 16-byte guid and an i32.
        if count > reader.remaining() / 20 {
            return None;
        }
        for _ in 0..count {
            let guid: [u8; 16] = reader.take(16)?.try_into().ok()?;
            custom_versions.push((guid, reader.i32()?));
        }
    }
    let save_class = fstring(reader)?;
    Some(Header {
        save_game_version,
        ue4_version,
        ue5_version,
        engine,
        custom_versions,
        save_class,
    })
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
        // Narrow FStrings hold Latin-1 code points.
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

/// What the tag says about the value that follows it.
struct Tag {
    name: String,
    type_name: TypeName,
    size: usize,
    array_index: u32,
    bool_value: bool,
    native: bool,
    skipped: bool,
}

/// Whether a value is a property's own value (with a tag) or an element of an
/// array, set or map.
#[derive(Clone, Copy)]
enum Slot {
    Tagged { size: usize, native: bool },
    Element,
}

struct Parser<'a> {
    reader: Reader<'a>,
    ue4: u32,
    ue5: u32,
    unknown: u32,
    depth: usize,
    /// Decode `InstancedStruct` values. Off for [`parse`] and
    /// [`parse_skipping`], so their results stay as they were.
    instanced_structs: bool,
    /// Keep plain byte arrays whole as `Value::Bytes`. On only for
    /// [`parse_with_byte_arrays`].
    byte_arrays: bool,
}

impl Parser<'_> {
    fn new_tags(&self) -> bool {
        self.ue5 >= UE5_PROPERTY_TAG_COMPLETE_TYPE_NAME
    }

    fn large_world(&self) -> bool {
        self.ue5 >= UE5_LARGE_WORLD_COORDINATES
    }

    fn string(&mut self) -> Option<String> {
        fstring(&mut self.reader)
    }

    /// Reads tagged properties up to `None` into `out`. `None` on a broken
    /// tag; `out` keeps what came before.
    fn properties_into(&mut self, out: &mut Vec<Property>) -> Option<()> {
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

    /// The top-level loop of [`parse_from`] and [`parse_properties`]: tagged
    /// properties up to `None` into `out`, those named in `skip` stepped over
    /// as `Value::Skipped`. False when the list broke off.
    fn top_level_into(&mut self, out: &mut Vec<Property>, skip: &[&str]) -> bool {
        loop {
            let Some(tag) = self.tag() else {
                return false;
            };
            let Some(tag) = tag else {
                return true;
            };
            if skip.contains(&tag.name.as_str()) {
                let end = self.reader.pos().checked_add(tag.size);
                match end {
                    Some(end) if tag.size <= self.reader.remaining() => {
                        if self.reader.seek(end).is_none() {
                            return false;
                        }
                    }
                    _ => return false,
                }
                out.push(Property {
                    name: tag.name,
                    array_index: tag.array_index,
                    type_name: tag.type_name,
                    value: Value::Skipped,
                });
                continue;
            }
            match self.tagged_value(tag) {
                Some(property) => out.push(property),
                None => return false,
            }
        }
    }

    /// After a complete property list, `UObject::Serialize` writes a "has
    /// object guid" bool and the guid when it is set. Returns the bytes left
    /// and whether the object is still complete: a missing flag or a guid
    /// cut short means the file broke off.
    fn object_guid_flag(&mut self, complete: bool) -> (usize, bool) {
        if !complete {
            return (self.reader.remaining(), false);
        }
        let read = match self.reader.u32() {
            Some(0) => true,
            Some(_) => self.reader.skip(OBJECT_GUID_BYTES).is_some(),
            None => false,
        };
        (self.reader.remaining(), read)
    }

    /// `Some(None)` at the `None` terminator.
    fn tag(&mut self) -> Option<Option<Tag>> {
        let name = self.string()?;
        if name == "None" || name.is_empty() {
            return Some(None);
        }
        if self.new_tags() {
            let mut nodes = 0;
            let type_name = self.type_name(&mut nodes)?;
            let size = usize::try_from(self.reader.i32()?).ok()?;
            let flags = self.reader.u8()?;
            let array_index = if flags & FLAG_HAS_ARRAY_INDEX != 0 {
                self.reader.u32()?
            } else {
                0
            };
            if flags & FLAG_HAS_PROPERTY_GUID != 0 {
                self.reader.skip(16)?;
            }
            if flags & FLAG_HAS_PROPERTY_EXTENSIONS != 0 {
                self.extensions()?;
            }
            Some(Some(Tag {
                name,
                type_name,
                size,
                array_index,
                bool_value: flags & FLAG_BOOL_TRUE != 0,
                native: flags & FLAG_BINARY_OR_NATIVE != 0,
                skipped: flags & FLAG_SKIPPED != 0,
            }))
        } else {
            let kind = self.string()?;
            let size = usize::try_from(self.reader.i32()?).ok()?;
            let array_index = self.reader.u32()?;
            let mut type_name = TypeName::leaf(&kind);
            let mut bool_value = false;
            match kind.as_str() {
                "StructProperty" => {
                    let struct_name = self.string()?;
                    if self.ue4 >= UE4_STRUCT_GUID_IN_PROPERTY_TAG {
                        self.reader.skip(16)?;
                    }
                    type_name.params.push(TypeName::leaf(&struct_name));
                }
                "BoolProperty" => bool_value = self.reader.u8()? != 0,
                "ByteProperty" | "EnumProperty" => {
                    let enum_name = self.string()?;
                    type_name.params.push(TypeName::leaf(&enum_name));
                }
                "ArrayProperty" | "SetProperty" | "OptionalProperty" => {
                    if kind != "ArrayProperty" || self.ue4 >= UE4_ARRAY_PROPERTY_INNER_TAGS {
                        let inner = self.string()?;
                        type_name.params.push(TypeName::leaf(&inner));
                    }
                }
                "MapProperty" => {
                    let key = self.string()?;
                    let value = self.string()?;
                    type_name.params.push(TypeName::leaf(&key));
                    type_name.params.push(TypeName::leaf(&value));
                }
                _ => {}
            }
            if self.ue4 >= UE4_PROPERTY_GUID_IN_PROPERTY_TAG && self.reader.u8()? != 0 {
                self.reader.skip(16)?;
            }
            if self.ue5 >= UE5_PROPERTY_TAG_EXTENSION {
                self.extensions()?;
            }
            Some(Some(Tag {
                name,
                type_name,
                size,
                array_index,
                bool_value,
                native: false,
                skipped: false,
            }))
        }
    }

    fn extensions(&mut self) -> Option<()> {
        let extensions = self.reader.u8()?;
        if extensions & EXTENSION_OVERRIDABLE != 0 {
            // Overridable operation (u8) and the experimental-logic bool,
            // which FArchive writes as four bytes.
            self.reader.u8()?;
            self.reader.u32()?;
        }
        Some(())
    }

    fn type_name(&mut self, nodes: &mut usize) -> Option<TypeName> {
        *nodes += 1;
        if *nodes > MAX_TYPE_NODES {
            return None;
        }
        let name = self.string()?;
        let count = usize::try_from(self.reader.i32()?).ok()?;
        if count > MAX_TYPE_NODES {
            return None;
        }
        let mut params = Vec::with_capacity(count);
        for _ in 0..count {
            params.push(self.type_name(nodes)?);
        }
        Some(TypeName { name, params })
    }

    /// Reads one tagged value; a value we cannot decode is skipped by size.
    /// The value cannot read past its declared size, so a size that is too
    /// small cannot make nested values parse the tags that follow.
    fn tagged_value(&mut self, tag: Tag) -> Option<Property> {
        let start = self.reader.pos();
        let end = start.checked_add(tag.size)?;
        if tag.size > self.reader.remaining() {
            return None;
        }
        let outer = self.reader.clone();
        self.reader = outer.limited(end)?;
        let value = if tag.skipped {
            Value::Skipped
        } else if tag.type_name.name == "BoolProperty" {
            Value::Bool(tag.bool_value)
        } else {
            let slot = Slot::Tagged {
                size: tag.size,
                native: tag.native,
            };
            match self.value(&tag.type_name, slot) {
                Some(value) if self.reader.pos() == end => value,
                _ => {
                    self.unknown += 1;
                    Value::Unknown(tag.size)
                }
            }
        };
        self.reader = outer;
        self.reader.seek(end)?;
        Some(Property {
            name: tag.name,
            array_index: tag.array_index,
            type_name: tag.type_name,
            value,
        })
    }

    fn value(&mut self, type_name: &TypeName, slot: Slot) -> Option<Value> {
        self.depth += 1;
        let result = if self.depth > MAX_DEPTH {
            None
        } else {
            self.value_inner(type_name, slot)
        };
        self.depth -= 1;
        result
    }

    fn value_inner(&mut self, type_name: &TypeName, slot: Slot) -> Option<Value> {
        let reader = &mut self.reader;
        Some(match type_name.name.as_str() {
            "BoolProperty" => Value::Bool(reader.u8()? != 0),
            "Int8Property" => Value::Int(i64::from(reader.u8()? as i8)),
            "Int16Property" => Value::Int(i64::from(reader.u16()? as i16)),
            "IntProperty" => Value::Int(i64::from(reader.i32()?)),
            "Int64Property" => Value::Int(reader.i64()?),
            "UInt16Property" => Value::UInt(u64::from(reader.u16()?)),
            "UInt32Property" => Value::UInt(u64::from(reader.u32()?)),
            "UInt64Property" => Value::UInt(reader.u64()?),
            "FloatProperty" => Value::Float(f64::from(reader.f32()?)),
            "DoubleProperty" => Value::Float(reader.f64()?),
            "StrProperty" | "NameProperty" | "ObjectProperty" | "ClassProperty"
            | "InterfaceProperty" | "WeakObjectProperty" | "EnumProperty" => {
                Value::Str(self.string()?)
            }
            "SoftObjectProperty" | "SoftClassProperty" => Value::SoftObject(self.soft_path()?),
            "ByteProperty" => self.byte(type_name, slot)?,
            "TextProperty" => Value::Text(self.text(0)?),
            "StructProperty" => self.struct_value(type_name.first_param_name(), slot)?,
            "ArrayProperty" => match type_name.param(0) {
                Some(inner)
                    if self.byte_arrays
                        && self.new_tags()
                        && inner.name == "ByteProperty"
                        && inner.first_param_name().is_none() =>
                {
                    let count = self.count(1)?;
                    Value::Bytes(self.reader.take(count)?.to_vec())
                }
                _ => Value::Array(self.array(type_name, slot)?),
            },
            "SetProperty" => {
                let inner = type_name.param(0)?;
                let removed = self.count(1)?;
                for _ in 0..removed {
                    self.element(inner)?;
                }
                let count = self.count(1)?;
                let mut items = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    items.push(self.element(inner)?);
                }
                Value::Set(items)
            }
            "MapProperty" => {
                let key_type = type_name.param(0)?;
                let value_type = type_name.param(1)?;
                let removed = self.count(1)?;
                for _ in 0..removed {
                    self.element(key_type)?;
                }
                let count = self.count(2)?;
                let mut entries = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    let key = self.element(key_type)?;
                    let value = self.element(value_type)?;
                    entries.push((key, value));
                }
                Value::Map(entries)
            }
            _ => return None,
        })
    }

    /// One array, set or map element; every element must consume bytes so a
    /// count can never outrun the file.
    fn element(&mut self, type_name: &TypeName) -> Option<Value> {
        let before = self.reader.pos();
        let value = self.value(type_name, Slot::Element)?;
        (self.reader.pos() > before).then_some(value)
    }

    /// An element count, checked against the bytes left (each element takes at
    /// least `min_bytes`).
    fn count(&mut self, min_bytes: usize) -> Option<usize> {
        let count = usize::try_from(self.reader.i32()?).ok()?;
        (count <= self.reader.remaining() / min_bytes.max(1)).then_some(count)
    }

    fn byte(&mut self, type_name: &TypeName, slot: Slot) -> Option<Value> {
        let has_enum = type_name.first_param_name().is_some();
        let as_name = match slot {
            Slot::Tagged { size, .. } => size != 1,
            Slot::Element if self.new_tags() => has_enum,
            // Old tags do not name the enum of container elements: an enum
            // byte is written as its name, a plain byte as one byte.
            Slot::Element => self.looks_like_fstring(),
        };
        if as_name {
            Some(Value::Str(self.string()?))
        } else {
            Some(Value::Byte(self.reader.u8()?))
        }
    }

    /// True when the next bytes are a plausible short narrow FString ending
    /// in NUL.
    fn looks_like_fstring(&self) -> bool {
        let mut probe = self.reader.clone();
        let Some(len) = probe.i32() else {
            return false;
        };
        if !(2..=1024).contains(&len) {
            return false;
        }
        let Some(bytes) = probe.take(len as usize) else {
            return false;
        };
        match bytes.split_last() {
            Some((0, text)) => text.iter().all(|byte| (0x20..0x7f).contains(byte)),
            _ => false,
        }
    }

    fn soft_path(&mut self) -> Option<SoftObjectPath> {
        if self.ue5 >= UE5_SOFT_OBJECT_PATH_TOP_LEVEL {
            Some(SoftObjectPath {
                package: self.string()?,
                asset: self.string()?,
                sub_path: self.string()?,
            })
        } else {
            Some(SoftObjectPath {
                package: self.string()?,
                asset: String::new(),
                sub_path: self.string()?,
            })
        }
    }

    fn text(&mut self, depth: usize) -> Option<Text> {
        if depth > 8 {
            return None;
        }
        let _flags = self.reader.u32()?;
        let history = self.reader.u8()? as i8;
        match history {
            -1 => {
                let has_string = self.reader.u32()? != 0;
                Some(Text::Invariant(if has_string {
                    Some(self.string()?)
                } else {
                    None
                }))
            }
            0 => Some(Text::Base {
                namespace: self.string()?,
                key: self.string()?,
                source: self.string()?,
            }),
            10 => {
                let inner = self.text(depth + 1)?;
                let _transform = self.reader.u8()?;
                Some(Text::Transformed(Box::new(inner)))
            }
            11 => Some(Text::StringTable {
                table: self.string()?,
                key: self.string()?,
            }),
            // Format and number histories carry argument lists we do not
            // need; the tag size skips them.
            _ => None,
        }
    }

    fn array(&mut self, type_name: &TypeName, slot: Slot) -> Option<Vec<Value>> {
        let inner = type_name.param(0)?;
        let count = self.count(1)?;
        let mut items = Vec::with_capacity(count.min(4096));
        if !self.new_tags() && inner.name == "StructProperty" {
            // Old tags write one inner tag naming the struct before the
            // elements.
            let inner_tag = self.tag()?;
            let struct_name = inner_tag
                .as_ref()
                .and_then(|tag| tag.type_name.first_param_name())
                .map(str::to_owned);
            for _ in 0..count {
                let before = self.reader.pos();
                items.push(self.struct_value(struct_name.as_deref(), Slot::Element)?);
                if self.reader.pos() == before {
                    return None;
                }
            }
            return Some(items);
        }
        if !self.new_tags() && inner.name == "ByteProperty" {
            // The tag size tells raw bytes (4 + count) from enum names.
            if let Slot::Tagged { size, .. } = slot {
                if size == count.checked_add(4)? {
                    let bytes = self.reader.take(count)?;
                    return Some(bytes.iter().map(|&byte| Value::Byte(byte)).collect());
                }
                for _ in 0..count {
                    items.push(Value::Str(self.string()?));
                }
                return Some(items);
            }
        }
        for _ in 0..count {
            items.push(self.element(inner)?);
        }
        Some(items)
    }

    fn struct_value(&mut self, struct_name: Option<&str>, slot: Slot) -> Option<Value> {
        let (native_flag, size) = match slot {
            Slot::Tagged { size, native } => (native, Some(size)),
            Slot::Element => (false, None),
        };
        // New tags flag native layouts; elsewhere the struct name decides.
        let known_native = struct_name.and_then(|name| self.native_kind(name));
        if self.new_tags() && matches!(slot, Slot::Tagged { .. }) {
            if native_flag {
                return match known_native {
                    Some(kind) => Some(Value::Native(self.native(kind, size)?)),
                    None => {
                        self.reader.skip(size?)?;
                        Some(Value::Native(Native::Opaque(size?)))
                    }
                };
            }
            return Some(Value::Struct(self.properties()?));
        }
        if let Some(kind) = known_native {
            return Some(Value::Native(self.native(kind, size)?));
        }
        if struct_name.is_some() {
            return Some(Value::Struct(self.properties()?));
        }
        // Old-format map and set elements do not name their struct: try
        // tagged properties, then a guid (the usual native map key).
        let start = self.reader.pos();
        let unknown_before = self.unknown;
        if let Some(fields) = self.properties() {
            return Some(Value::Struct(fields));
        }
        self.unknown = unknown_before;
        self.reader.seek(start)?;
        let guid: [u8; 16] = self.reader.take(16)?.try_into().ok()?;
        Some(Value::Native(Native::Guid(guid)))
    }

    fn native_kind(&self, name: &str) -> Option<NativeKind> {
        if self.instanced_structs && name == "InstancedStruct" {
            return Some(NativeKind::Instanced);
        }
        let wide = self.large_world();
        Some(match name {
            "Vector" | "Vector3d" | "Rotator" => NativeKind::Floats(3, wide),
            "Vector3f" | "Rotator3f" => NativeKind::Floats(3, false),
            "Vector2D" => NativeKind::Floats(2, wide),
            "Vector2f" => NativeKind::Floats(2, false),
            "Vector4" | "Vector4d" | "Quat" | "Plane" => NativeKind::Floats(4, wide),
            "Vector4f" | "Quat4f" => NativeKind::Floats(4, false),
            "LinearColor" => NativeKind::Floats(4, false),
            "Box" => NativeKind::Box(3, wide),
            "Box2D" => NativeKind::Box(2, wide),
            "IntPoint" => NativeKind::Ints(2),
            "IntVector" => NativeKind::Ints(3),
            "IntVector4" => NativeKind::Ints(4),
            "FrameNumber" => NativeKind::Ints(1),
            "Color" => NativeKind::Color,
            "Guid" => NativeKind::Guid,
            "DateTime" | "Timespan" => NativeKind::Ticks,
            "GameplayTagContainer" => NativeKind::GameplayTags,
            "SoftObjectPath" | "SoftClassPath" => NativeKind::SoftObjectPath,
            _ => return None,
        })
    }

    fn native(&mut self, kind: NativeKind, size: Option<usize>) -> Option<Native> {
        let start = self.reader.pos();
        // A fixed layout whose length disagrees with the size is another
        // layout (for example floats in an old file): keep the length only.
        if let (Some(size), Some(len)) = (size, kind.fixed_len())
            && len != size
        {
            self.reader.seek(start.checked_add(size)?)?;
            return Some(Native::Opaque(size));
        }
        let reader = &mut self.reader;
        let float = |reader: &mut Reader, wide: bool| -> Option<f64> {
            if wide {
                reader.f64()
            } else {
                reader.f32().map(f64::from)
            }
        };
        let native = match kind {
            NativeKind::Floats(count, wide) => {
                let mut values = Vec::with_capacity(count);
                for _ in 0..count {
                    values.push(float(reader, wide)?);
                }
                Native::Floats(values)
            }
            NativeKind::Box(dims, wide) => {
                let mut values = Vec::with_capacity(dims * 2);
                for _ in 0..dims * 2 {
                    values.push(float(reader, wide)?);
                }
                let _is_valid = reader.u8()?;
                Native::Floats(values)
            }
            NativeKind::Ints(count) => {
                let mut values = Vec::with_capacity(count);
                for _ in 0..count {
                    values.push(i64::from(reader.i32()?));
                }
                Native::Ints(values)
            }
            NativeKind::Color => Native::Color(reader.take(4)?.try_into().ok()?),
            NativeKind::Guid => Native::Guid(reader.take(16)?.try_into().ok()?),
            NativeKind::Ticks => Native::Ticks(reader.i64()?),
            NativeKind::GameplayTags => {
                let count = self.count(4)?;
                let mut tags = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    tags.push(self.string()?);
                }
                Native::GameplayTags(tags)
            }
            NativeKind::SoftObjectPath => Native::SoftObjectPath(self.soft_path()?),
            NativeKind::Instanced => match self.instanced() {
                Some(native) => native,
                // A tagged instance we cannot read keeps its length, as
                // `parse` keeps every instance.
                None => {
                    let size = size?;
                    self.reader.seek(start.checked_add(size)?)?;
                    return Some(Native::Opaque(size));
                }
            },
        };
        // A size that disagrees means another layout (for example floats in
        // an old file): keep the length only.
        if let Some(size) = size
            && self.reader.pos() != start.checked_add(size)?
        {
            self.reader.seek(start.checked_add(size)?)?;
            return Some(Native::Opaque(size));
        }
        Some(native)
    }

    /// `FInstancedStruct` as UE 5.6 writes it to a save game: the struct
    /// path, the serialized size, then that many bytes of tagged properties
    /// to `None` (no bytes for an empty instance). From LEGO Batman: Legacy
    /// of the Dark Knight (UE 5.6.1) as uesave issue #95 reads it (facts
    /// only).
    fn instanced(&mut self) -> Option<Native> {
        let struct_path = self.string()?;
        let size = usize::try_from(self.reader.i32()?).ok()?;
        if size > self.reader.remaining() {
            return None;
        }
        let end = self.reader.pos().checked_add(size)?;
        let mut properties = Vec::new();
        if size > 0 {
            let outer = self.reader.clone();
            let unknown_before = self.unknown;
            self.reader = outer.limited(end)?;
            let read = self.properties();
            let reached = self.reader.pos();
            self.reader = outer;
            match read {
                Some(read) if reached == end => properties = read,
                _ => {
                    // The caller keeps the instance as its length.
                    self.unknown = unknown_before;
                    return None;
                }
            }
            self.reader.seek(end)?;
        }
        Some(Native::Instanced {
            struct_path,
            properties,
        })
    }
}

#[derive(Debug, Clone, Copy)]
enum NativeKind {
    /// Count of components, and whether they are doubles.
    Floats(usize, bool),
    /// Dimensions and doubles: min, max and an IsValid byte.
    Box(usize, bool),
    Ints(usize),
    Color,
    Guid,
    Ticks,
    GameplayTags,
    SoftObjectPath,
    Instanced,
}

impl NativeKind {
    /// Bytes the layout always takes; `None` for layouts that hold strings.
    fn fixed_len(self) -> Option<usize> {
        let float = |wide: bool| if wide { 8 } else { 4 };
        Some(match self {
            Self::Floats(count, wide) => count * float(wide),
            Self::Box(dims, wide) => dims * 2 * float(wide) + 1,
            Self::Ints(count) => count * 4,
            Self::Color => 4,
            Self::Guid => 16,
            Self::Ticks => 8,
            Self::GameplayTags | Self::SoftObjectPath | Self::Instanced => return None,
        })
    }
}

/// Unix milliseconds of an `FDateTime` tick count. The game decides whether
/// the clock was local or UTC.
pub fn ticks_to_unix_ms(ticks: i64) -> Option<i64> {
    /// Ticks between 0001-01-01 and 1970-01-01.
    const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
    if ticks <= 0 {
        return None;
    }
    Some(ticks.checked_sub(UNIX_EPOCH_TICKS)? / 10_000)
}
