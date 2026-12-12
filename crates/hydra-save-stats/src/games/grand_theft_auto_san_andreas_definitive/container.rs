//! The Definitive Edition save container: fixed header, MD5 seal, the chain of
//! named sections and the zlib-compressed script symbol table (METADATA) that
//! names every script global.
//!
//! Layout (offsets from the file start):
//!
//! ```text
//! 0x00 u32  magic 00 FF 00 FF
//! 0x04 u32  save revision (33 and 41 seen)
//! 0x08 [16] seal: MD5(zeros(24) || file[24..]), stored plain or byte-inverted
//! 0x18 u32  save revision again
//! 0x1C i64  Unreal FDateTime of the save, 100 ns ticks since 0001-01-01
//! 0x24 u32  length of the GXT key below, NUL included
//! 0x28 str  GXT key of the last mission passed
//!      u32 x2 save revision twice more
//!      sections: u32 nameLength, NAME\0, payload up to the next section
//! ```

use std::collections::HashMap;

use crate::bytes::{f32_le, find, i32_le, u32_le};
use crate::formats::md5;

/// Unreal's `PACKAGE_FILE_TAG`, the start of every compressed record.
const PACKAGE_FILE_TAG: [u8; 4] = [0xC1, 0x83, 0x2A, 0x9E];
/// Real symbol tables expand to about 1.2 MiB; the globals come first.
const MAX_METADATA_BYTES: usize = 16 * 1024 * 1024;
/// Real tables hold about 3,700 globals.
const MAX_GLOBALS: usize = 20_000;
const MAX_RECORDS: usize = 256;

/// The sections in file order. SEARCHLIGHTS only exists from revision 41.
pub const SECTIONS: [&str; 29] = [
    "SIMPLE_VARIABLES",
    "METADATA",
    "SCRIPTS",
    "POOLS",
    "GARAGES",
    "GAMELOGIC",
    "PATHS",
    "PICKUPS",
    "RESTART",
    "RADAR",
    "ZONES",
    "GANGS",
    "CARGENERATORS",
    "PLAYERINFO",
    "STATS",
    "SETPIECES",
    "STREAMING",
    "PEDTYPE",
    "TAGS",
    "IPLS",
    "SHOPPING",
    "GANGWARS",
    "STUNTJUMPS",
    "ENTRYEXIT",
    "RADIO",
    "USER_3DMARKERS",
    "POSTEFFECTS",
    "BRIEFS",
    "SEARCHLIGHTS",
];

pub struct Header {
    pub revision: u32,
    /// Header revision, its copy at 0x18 and the two copies after the key agree.
    pub revision_repeated: bool,
    pub saved_ticks: i64,
    pub mission_key: Option<String>,
    pub raw_mission_key: Vec<u8>,
}

pub fn read_header(data: &[u8]) -> Option<(Header, usize)> {
    if data.get(..4)? != [0x00, 0xFF, 0x00, 0xFF] {
        return None;
    }
    let revision = u32_le(data, 0x04)?;
    let key_len = usize::try_from(u32_le(data, 0x24)?).ok()?;
    if !(1..=64).contains(&key_len) {
        return None;
    }
    let raw_mission_key = data.get(0x28..0x28 + key_len)?.to_vec();
    let end = 0x28 + key_len;
    let revision_repeated = u32_le(data, 0x18)? == revision
        && u32_le(data, end)? == revision
        && u32_le(data, end + 4)? == revision;
    let header = Header {
        revision,
        revision_repeated,
        saved_ticks: i64::from_le_bytes(data.get(0x1C..0x24)?.try_into().ok()?),
        mission_key: gxt_key(&raw_mission_key),
        raw_mission_key,
    };
    Some((header, end + 8))
}

/// A GXT key: upper-case ASCII, digits and `_`, NUL-terminated.
pub fn gxt_key(raw: &[u8]) -> Option<String> {
    let text = raw.split(|&byte| byte == 0).next()?;
    let valid = (1..=15).contains(&text.len())
        && text
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || *byte == b'_');
    valid.then(|| String::from_utf8_lossy(text).into_owned())
}

/// Which form of the seal the file carries, `None` when neither matches.
pub fn seal_variant(data: &[u8]) -> Option<&'static str> {
    let stored = data.get(8..24)?;
    let mut sealed = data.to_vec();
    sealed.get_mut(..24)?.fill(0);
    let digest = md5::digest(&sealed);
    if stored == digest {
        return Some("plain");
    }
    let inverted = digest.map(|byte| !byte);
    (stored == inverted).then_some("inverted")
}

/// One located section: where its payload starts and ends.
#[derive(Clone, Copy)]
pub struct Section {
    pub start: usize,
    pub end: usize,
}

/// Finds each section name in its known order, so a stray copy of a name
/// inside a payload is never taken for a later section.
pub fn sections(data: &[u8], from: usize) -> HashMap<&'static str, Section> {
    let mut found: Vec<(&'static str, usize, usize)> = Vec::with_capacity(SECTIONS.len());
    let mut cursor = from;
    for name in SECTIONS {
        let Ok(len) = u32::try_from(name.len() + 1) else {
            continue;
        };
        let mut pattern = len.to_le_bytes().to_vec();
        pattern.extend_from_slice(name.as_bytes());
        pattern.push(0);
        if let Some(at) = find(data, &pattern, cursor) {
            let payload = at + pattern.len();
            found.push((name, at, payload));
            cursor = payload;
        }
    }
    let mut out = HashMap::with_capacity(found.len());
    for (index, &(name, _, start)) in found.iter().enumerate() {
        let end = found.get(index + 1).map_or(data.len(), |next| next.1);
        out.insert(name, Section { start, end });
    }
    out
}

/// Inflates the METADATA records until the global variable list has been
/// seen, then returns the text so far.
pub fn metadata_text(data: &[u8], section: Section) -> Option<String> {
    let payload = data.get(section.start..section.end)?;
    let declared = usize::try_from(u32_le(payload, 0)?).ok()?;
    if declared > payload.len().saturating_sub(4) {
        return None;
    }
    let mut cursor = 4usize;
    let mut text = Vec::new();
    for _ in 0..MAX_RECORDS {
        if payload.get(cursor..cursor + 4)? != PACKAGE_FILE_TAG {
            break;
        }
        let block_size = i64_at(payload, cursor + 8)?;
        let compressed = i64_at(payload, cursor + 16)?;
        let decompressed = i64_at(payload, cursor + 24)?;
        if block_size <= 0 || compressed < 0 || decompressed < 0 {
            return None;
        }
        let (unpacked_total, block_len) = (
            u64::try_from(decompressed).ok()?,
            u64::try_from(block_size).ok()?,
        );
        let blocks = usize::try_from(unpacked_total.div_ceil(block_len)).ok()?;
        if blocks > MAX_RECORDS {
            return None;
        }
        let mut stream = cursor.checked_add(32 + 16 * blocks)?;
        for block in 0..blocks {
            let entry = cursor + 32 + 16 * block;
            let packed = usize::try_from(i64_at(payload, entry)?).ok()?;
            let unpacked = usize::try_from(i64_at(payload, entry + 8)?).ok()?;
            if text.len().checked_add(unpacked)? > MAX_METADATA_BYTES {
                return None;
            }
            let input = payload.get(stream..stream.checked_add(packed)?)?;
            let chunk =
                miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(input, unpacked).ok()?;
            text.extend_from_slice(&chunk);
            stream += packed;
        }
        cursor = stream;
        if find(&text, b"//EndGlobalvariables", 0).is_some() {
            break;
        }
    }
    // The text carries its own u32 length prefix.
    let body = text.get(4..)?;
    Some(body.iter().map(|&byte| char::from(byte)).collect())
}

fn i64_at(bytes: &[u8], at: usize) -> Option<i64> {
    Some(i64::from_le_bytes(
        bytes.get(at..at.checked_add(8)?)?.try_into().ok()?,
    ))
}

#[derive(Clone, Copy)]
pub struct Global {
    pub count: usize,
    pub index: usize,
    pub is_float: bool,
}

/// The script globals of one save, located through its own symbol table so
/// offsets that move between game patches are never hard-coded.
pub struct Globals<'a> {
    space: &'a [u8],
    qualified: HashMap<String, Global>,
    /// Bare name to global, `None` when several scopes declare it.
    bare: HashMap<String, Option<Global>>,
}

impl<'a> Globals<'a> {
    /// `scripts` is the SCRIPTS payload: u32 variable space size, 8 opaque
    /// bytes, then the variable space itself.
    pub fn new(text: &str, scripts: &'a [u8]) -> Option<Self> {
        let declared = usize::try_from(u32_le(scripts, 0)?).ok()?;
        let space = scripts.get(12..)?;
        let space = space.get(..declared.saturating_sub(8).min(space.len()))?;
        let mut qualified = HashMap::new();
        let mut bare: HashMap<String, Option<Global>> = HashMap::new();
        let mut inside = false;
        for line in text.lines() {
            let line = line.trim();
            if let Some(directive) = line.strip_prefix("//") {
                if directive.starts_with("Globalvariables") {
                    inside = true;
                } else if directive.starts_with("EndGlobalvariables") {
                    break;
                }
                continue;
            }
            if !inside || qualified.len() >= MAX_GLOBALS {
                continue;
            }
            let mut parts = line.split(',');
            let (Some(scope), Some(name), Some(count), Some(index), Some(_used), Some(kind)) = (
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
            ) else {
                continue;
            };
            let (Ok(count), Ok(index)) = (count.trim().parse::<usize>(), index.trim().parse())
            else {
                continue;
            };
            let global = Global {
                count: count.max(1),
                index,
                is_float: kind.trim() == "1",
            };
            let (scope, name) = (scope.trim(), name.trim());
            qualified.insert(format!("{scope}.{name}"), global);
            bare.entry(name.to_owned())
                .and_modify(|slot| *slot = None)
                .or_insert(Some(global));
        }
        (!qualified.is_empty()).then_some(Self {
            space,
            qualified,
            bare,
        })
    }

    /// `SCOPE.NAME`, or a bare name that only one scope declares.
    pub fn find(&self, name: &str) -> Option<Global> {
        self.qualified
            .get(name)
            .copied()
            .or_else(|| self.bare.get(name).copied().flatten())
    }

    fn at(&self, global: Global, element: usize) -> Option<usize> {
        (element < global.count).then_some(())?;
        let at = global.index.checked_add(element.checked_mul(4)?)?;
        (at.checked_add(4)? <= self.space.len()).then_some(at)
    }

    /// The value as a number, whatever its declared type.
    pub fn number(&self, name: &str, element: usize) -> Option<f64> {
        let global = self.find(name)?;
        let at = self.at(global, element)?;
        if global.is_float {
            f32_le(self.space, at)
                .filter(|value| value.is_finite())
                .map(f64::from)
        } else {
            i32_le(self.space, at).map(f64::from)
        }
    }

    pub fn int(&self, name: &str) -> Option<i64> {
        let global = self.find(name)?;
        let at = self.at(global, 0)?;
        if global.is_float {
            return None;
        }
        i32_le(self.space, at).map(i64::from)
    }

    /// Every element of an integer array global.
    pub fn ints(&self, name: &str) -> Option<Vec<i64>> {
        let global = self.find(name)?;
        if global.is_float || global.count > 256 {
            return None;
        }
        (0..global.count)
            .map(|element| {
                let at = self.at(global, element)?;
                i32_le(self.space, at).map(i64::from)
            })
            .collect()
    }

    /// The compiler always emits `ONE_SIXTEENTH = 0.0625` first; reading it
    /// back proves the variable space base is right.
    pub fn anchor_valid(&self) -> bool {
        self.number("MAIN.ONE_SIXTEENTH", 0) == Some(0.0625)
    }
}
