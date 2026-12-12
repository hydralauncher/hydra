//! The file around the stats. Checked on every slot file of 40 real
//! snapshots (228 game saves and 3 demo saves, UE 5.6.1, object version
//! 1017, branches `++Sparta-Depot+Day1`, `+Release`, `+Main` and `+Demo`):
//!
//! | part | content |
//! |---|---|
//! | header | stock GVAS: `SaveGameFileVersion` 3 with the UE5 object version, class `/Script/Sparta.SpartaSaveGame` |
//! | save object | control byte, tagged properties to `None`, u32 object guid flag: the level actors' state (`ActorInts`, `ActorBools`...) |
//! | u32 | number of save objects (up to about 5,600) |
//! | each save object | FString class path, 16-byte guid, u32 0, then the object as `UObject::Serialize` writes it: control byte, tagged properties to `None`, u32 object guid flag |
//! | trailer | u32 0, then one more object the same way (the player's live state; empty in most files) |
//!
//! Nothing follows the trailer. A save object has no size field, so every
//! one is read to find the next. The stats are in three of them, one of each
//! class per file: the player save object, the tarstone component's data and
//! the progression component's data.

use super::document::MAX_OBJECTS;
use crate::bytes::Reader;
use crate::formats::gvas::{self, Header, Property};

/// The player save object's class.
pub const PLAYER_CLASS: &str =
    "/Game/Sparta/Core/Player/Save/BP_SpartaPlayerSaveObject.BP_SpartaPlayerSaveObject_C";
/// The tarstone component's save object class.
pub const TARSTONE_CLASS: &str = "/Script/Sparta.TarstoneSaveData";
/// The progression component's save object class.
pub const PROGRESSION_CLASS: &str = "/Game/Sparta/SaveObjects/BPSO_Progression.BPSO_Progression_C";

/// A u32 field: a length prefix, the 0 after a guid, an object guid flag.
const U32_BYTES: usize = size_of::<u32>();
/// A save object's guid.
const GUID_BYTES: usize = 16;
/// The control byte before an object's tagged properties.
const CONTROL_BYTES: usize = 1;
/// `None` as an FString: its u32 length, then `None` and a null.
const NONE_BYTES: usize = U32_BYTES + b"None\0".len();
/// A class path (its length at least), a guid, the u32, a control byte,
/// `None` and the guid flag.
const MIN_OBJECT_BYTES: usize =
    U32_BYTES + GUID_BYTES + U32_BYTES + CONTROL_BYTES + NONE_BYTES + U32_BYTES;
/// Class paths are object paths (`/Game/...`, `/Script/...`); the longest
/// real one has 111 characters.
const MAX_CLASS_CHARS: usize = 512;
/// The bytes a class path may hold: printable ASCII, no space.
const CLASS_PATH_BYTES: std::ops::RangeInclusive<u8> = b'!'..=b'~';

pub struct File {
    pub header: Header,
    /// The whole file read: the save object, every save object, the trailer,
    /// and no byte after it.
    pub complete: bool,
    /// Save objects read.
    pub objects: u32,
    /// Values the GVAS reader could not decode, anywhere in the file.
    pub unknown_values: u32,
    /// Bytes left where the reading stopped (0 when `complete`).
    pub trailing_bytes: usize,
    /// The properties of the first save object of each class the document
    /// reads.
    pub player: Option<Vec<Property>>,
    pub tarstones: Option<Vec<Property>>,
    pub progression: Option<Vec<Property>>,
}

/// Reads a GVAS file whose save class is `class`. `None` when the bytes are
/// not GVAS, the header is unreadable or the class is another. A file that
/// breaks off returns what it read, with `complete: false`.
pub fn read(bytes: &[u8], class: &str) -> Option<File> {
    let save = gvas::parse(bytes)?;
    if save.header.save_class != class {
        return None;
    }
    let ue4 = save.header.ue4_version;
    let ue5 = save.header.ue5_version.unwrap_or(0);
    let mut file = File {
        header: save.header,
        complete: false,
        objects: 0,
        unknown_values: save.unknown_values,
        trailing_bytes: save.trailing_bytes,
        player: None,
        tarstones: None,
        progression: None,
    };
    if !save.complete {
        return Some(file);
    }
    let start = bytes.len().saturating_sub(save.trailing_bytes);
    let mut reader = Reader::at(bytes, start);
    read_objects(&mut reader, ue4, ue5, &mut file);
    file.trailing_bytes = reader.remaining();
    Some(file)
}

/// The object list and the trailer. Stops at the first part that does not
/// read; `file.complete` is set only when everything did and nothing is left.
fn read_objects(reader: &mut Reader, ue4: u32, ue5: u32, file: &mut File) -> Option<()> {
    let count = usize::try_from(reader.u32()?).ok()?;
    if count > MAX_OBJECTS as usize || count > reader.remaining() / MIN_OBJECT_BYTES {
        return None;
    }
    for _ in 0..count {
        let class = class_path(reader)?;
        reader.skip(GUID_BYTES)?;
        if reader.u32()? != 0 {
            return None;
        }
        let properties = object(reader, ue4, ue5, file)?;
        file.objects += 1;
        let slot = match class.as_str() {
            PLAYER_CLASS => &mut file.player,
            TARSTONE_CLASS => &mut file.tarstones,
            PROGRESSION_CLASS => &mut file.progression,
            _ => continue,
        };
        if slot.is_none() {
            *slot = Some(properties);
        }
    }
    if reader.u32()? != 0 {
        return None;
    }
    object(reader, ue4, ue5, file)?;
    file.complete = reader.remaining() == 0;
    Some(())
}

/// One serialized object: control byte, tagged properties to `None`, object
/// guid flag. `None` unless it reads to `None`.
fn object(reader: &mut Reader, ue4: u32, ue5: u32, file: &mut File) -> Option<Vec<Property>> {
    let rest = reader.take(reader.remaining())?;
    let list = gvas::parse_properties(rest, ue4, ue5, true)?;
    let consumed = rest.len().checked_sub(list.trailing_bytes)?;
    *reader = Reader::at(rest, consumed);
    file.unknown_values = file.unknown_values.saturating_add(list.unknown_values);
    (list.complete && consumed > 0).then_some(list.properties)
}

/// A save object's class: an object path of printable ASCII.
fn class_path(reader: &mut Reader) -> Option<String> {
    let path = gvas::fstring(reader)?;
    let valid = path.starts_with('/')
        && path.len() <= MAX_CLASS_CHARS
        && path.bytes().all(|byte| CLASS_PATH_BYTES.contains(&byte));
    valid.then_some(path)
}
