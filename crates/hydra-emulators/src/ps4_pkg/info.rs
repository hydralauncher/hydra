//! What a PS4 PKG is, from its header (big endian: the `\x7FCNT` magic, the
//! entry count at 0x10 and table offset at 0x18, the content id at 0x40,
//! the flags at 0x78, the PFS image's offset and size at 0x410 / 0x418) and
//! its entry table (32 bytes per entry: id, name offset, the encrypted
//! flag, the key index, offset, size). The kind and version come from the
//! param.sfo entry (0x1000).

use std::fmt;
use std::fs::File;
use std::path::Path;

const PKG_MAGIC: u32 = 0x7f43_4e54;
const HEADER_SIZE: u64 = 0x1000;
const ENTRY_SIZE: usize = 32;
const ENTRY_NAMES_ID: u32 = 0x200;
pub(crate) const PARAM_SFO_ID: u32 = 0x1000;
const FIRST_NAMED_ENTRY_ID: u32 = 0x1000;
const DELTA_PATCH_FLAG: u32 = 0x4100_0000;
/// Real PKGs have a few dozen entries; a header claiming more is malformed.
const MAX_PKG_ENTRIES: u32 = 4096;

/// The system entries without a name in the table.
fn fixed_entry_name(id: u32) -> Option<&'static str> {
    Some(match id {
        0x400 => "license.dat",
        0x401 => "license.info",
        0x402 => "nptitle.dat",
        0x403 => "npbind.dat",
        0x404 => "selfinfo.dat",
        0x406 => "imageinfo.dat",
        0x407 => "target-deltainfo.dat",
        0x408 => "origin-deltainfo.dat",
        0x409 => "psreserved.dat",
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    NotPs4Pkg,
    UnsupportedPkg,
    NoSpace,
    MissingBaseGame,
    OtherGame,
    NotNewer,
    KeysUnavailable,
    BadKeys,
    Cancelled,
    Failed,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::NotPs4Pkg => "not_ps4_pkg",
            ErrorCode::UnsupportedPkg => "unsupported_pkg",
            ErrorCode::NoSpace => "no_space",
            ErrorCode::MissingBaseGame => "missing_base_game",
            ErrorCode::OtherGame => "other_game",
            ErrorCode::NotNewer => "not_newer",
            ErrorCode::KeysUnavailable => "keys_unavailable",
            ErrorCode::BadKeys => "bad_keys",
            ErrorCode::Cancelled => "cancelled",
            ErrorCode::Failed => "failed",
        }
    }
}

/// A code and a message for the log. Anything else that goes wrong (a disk
/// error) is `Failed`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub code: ErrorCode,
    pub message: String,
}

impl Error {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Error {
        Error {
            code,
            message: message.into(),
        }
    }

    pub(crate) fn unsupported(message: impl Into<String>) -> Error {
        Error::new(ErrorCode::UnsupportedPkg, message)
    }

    pub(crate) fn failed(message: impl Into<String>) -> Error {
        Error::new(ErrorCode::Failed, message)
    }

    pub(crate) fn cancelled() -> Error {
        Error::new(ErrorCode::Cancelled, "Extraction cancelled")
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.code.as_str())
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Error {
        Error::failed(error.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Game,
    Patch,
    Addon,
    Other,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Game => "game",
            Kind::Patch => "patch",
            Kind::Addon => "addon",
            Kind::Other => "other",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: u32,
    pub name: Option<String>,
    pub is_encrypted: bool,
    pub key_index: u32,
    pub offset: u64,
    pub size: u64,
    /// The entry's 32 bytes in the table (its cipher key hashes them).
    pub raw: [u8; ENTRY_SIZE],
}

#[derive(Clone, Debug)]
pub struct Info {
    pub content_id: String,
    /// The nine characters of the content id after its publisher prefix
    /// (`CUSA00552`).
    pub title_id: String,
    pub kind: Kind,
    pub is_delta_patch: bool,
    /// APP_VER normalized (`0109`), as `param_sfo::value` gives it.
    pub app_version: Option<String>,
    pub pfs_image_offset: u64,
    pub pfs_image_size: u64,
    pub entries: Vec<Entry>,
}

impl Info {
    pub(crate) fn entry(&self, id: u32) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }
}

/// A positional read that leaves the file's cursor alone (each worker opens
/// the PKG itself anyway).
fn read_at(file: &File, buffer: &mut [u8], position: u64) -> std::io::Result<usize> {
    #[cfg(windows)]
    {
        std::os::windows::fs::FileExt::seek_read(file, buffer, position)
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::FileExt::read_at(file, buffer, position)
    }
}

/// A range of the PKG, refusing ranges past its end before allocating.
pub(crate) fn read_exactly(file: &File, position: u64, length: u64) -> Result<Vec<u8>, Error> {
    let size = file.metadata()?.len();
    if position.checked_add(length).is_none_or(|end| end > size) {
        return Err(Error::unsupported("PKG range is out of the file"));
    }
    let mut buffer = vec![0u8; length as usize];
    let mut read = 0usize;
    while read < buffer.len() {
        let count = read_at(file, &mut buffer[read..], position + read as u64)?;
        if count == 0 {
            return Err(Error::failed("Unexpected end of PKG file"));
        }
        read += count;
    }
    Ok(buffer)
}

fn be32(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn be64(data: &[u8], at: usize) -> u64 {
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&data[at..at + 8]);
    u64::from_be_bytes(bytes)
}

/// The name at `offset`, up to its NUL; None when empty or past the names.
fn read_c_string(buffer: &[u8], offset: usize) -> Option<String> {
    let rest = buffer.get(offset..).filter(|rest| !rest.is_empty())?;
    let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
    let name = String::from_utf8_lossy(&rest[..end]).into_owned();
    (!name.is_empty()).then_some(name)
}

/// `gd` a game, `gp` an update, `ac` an add-on.
fn kind_from_category(category: Option<&str>) -> Kind {
    let value: String = category
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_alphabetic)
        .collect::<String>()
        .to_lowercase();
    if value.starts_with("gd") {
        Kind::Game
    } else if value.starts_with("gp") {
        Kind::Patch
    } else if value.starts_with("ac") {
        Kind::Addon
    } else {
        Kind::Other
    }
}

fn read_entries(file: &File, header: &[u8]) -> Result<Vec<Entry>, Error> {
    let count = be32(header, 0x10);
    let table_offset = be32(header, 0x18) as u64;
    if count > MAX_PKG_ENTRIES {
        return Err(Error::unsupported("PKG has too many entries"));
    }
    let table = read_exactly(file, table_offset, count as u64 * ENTRY_SIZE as u64)?;
    let raw_entries: Vec<(Entry, u32)> = table
        .as_chunks::<ENTRY_SIZE>()
        .0
        .iter()
        .map(|raw| {
            (
                Entry {
                    id: be32(raw, 0),
                    name: None,
                    is_encrypted: be32(raw, 8) & 0x8000_0000 != 0,
                    key_index: (be32(raw, 12) & 0xf000) >> 12,
                    offset: be32(raw, 16) as u64,
                    size: be32(raw, 20) as u64,
                    raw: *raw,
                },
                be32(raw, 4),
            )
        })
        .collect();
    let names = match raw_entries.iter().find(|(e, _)| e.id == ENTRY_NAMES_ID) {
        Some((names, _)) => read_exactly(file, names.offset, names.size)?,
        None => Vec::new(),
    };
    Ok(raw_entries
        .into_iter()
        .map(|(mut entry, name_offset)| {
            entry.name = if entry.id >= FIRST_NAMED_ENTRY_ID {
                read_c_string(&names, name_offset as usize)
            } else {
                fixed_entry_name(entry.id).map(str::to_string)
            };
            entry
        })
        .collect())
}

pub(crate) fn read_info_from_file(file: &File) -> Result<Info, Error> {
    let header = read_exactly(file, 0, HEADER_SIZE)?;
    if be32(&header, 0) != PKG_MAGIC {
        return Err(Error::new(ErrorCode::NotPs4Pkg, "Not a PS4 PKG"));
    }
    // latin1, up to the first NUL
    let raw_id = &header[0x40..0x64];
    let raw_id = &raw_id[..raw_id.iter().position(|&b| b == 0).unwrap_or(raw_id.len())];
    let content_id: String = raw_id.iter().map(|&b| b as char).collect();
    let title_id: String = content_id.chars().skip(7).take(9).collect();
    let bytes = title_id.as_bytes();
    let valid = bytes.len() == 9
        && bytes[..4].iter().all(u8::is_ascii_uppercase)
        && bytes[4..].iter().all(u8::is_ascii_digit);
    if !valid {
        return Err(Error::new(
            ErrorCode::NotPs4Pkg,
            format!("Unexpected content id {content_id}"),
        ));
    }
    let entries = read_entries(file, &header)?;
    let param_sfo = match entries.iter().find(|e| e.id == PARAM_SFO_ID) {
        Some(entry) => Some(read_exactly(file, entry.offset, entry.size)?),
        None => None,
    };
    let value = |key: &str| {
        param_sfo
            .as_deref()
            .and_then(|sfo| crate::param_sfo::value(sfo, key))
    };
    Ok(Info {
        kind: kind_from_category(value("CATEGORY").as_deref()),
        app_version: value("APP_VER"),
        is_delta_patch: be32(&header, 0x78) & DELTA_PATCH_FLAG == DELTA_PATCH_FLAG,
        pfs_image_offset: be64(&header, 0x410),
        pfs_image_size: be64(&header, 0x418),
        content_id,
        title_id,
        entries,
    })
}

pub fn read_info(pkg: &Path) -> Result<Info, Error> {
    read_info_from_file(&File::open(pkg)?)
}
