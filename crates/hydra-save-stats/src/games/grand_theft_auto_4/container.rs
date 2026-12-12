//! The `SGTA4xx` container: a 0x110-byte header, 32 `BLOCK` records, a byte-sum checksum
//! and an `END` marker.

use serde::Serialize;

use crate::bytes::u32_le;

pub const HEADER_LEN: usize = 0x110;
/// Blocks a save always holds; the last thirteen are empty (9 bytes each).
pub const BLOCK_COUNT: usize = 32;
const BLOCK_MAGIC: &[u8] = b"BLOCK";
/// `BLOCK` plus the size dword.
pub const BLOCK_HEADER: usize = 9;
const FIRST_EMPTY_BLOCK: usize = 19;
const END_MAGIC: &[u8] = b"END\0";
/// Mission titles are 128 UTF-16 code units.
const TITLE_UNITS: usize = 128;

/// Block indices in file order (GTAMods wiki, cross-checked against the executable's block
/// name table by LibertyFlux).
pub mod block {
    pub const SIMPLE_VARS: usize = 0;
    pub const PLAYER_INFO: usize = 1;
    pub const EXTRA_CONTENT: usize = 2;
    pub const SCRIPTS: usize = 3;
    pub const GARAGES: usize = 4;
    pub const GAME_LOGIC: usize = 5;
    pub const PICKUPS: usize = 7;
    pub const RESTART: usize = 8;
    pub const RADAR: usize = 9;
    pub const ZONES: usize = 10;
    pub const CAR_GENERATORS: usize = 12;
    pub const STATS: usize = 13;
    pub const IPL_STORE: usize = 14;
    pub const STUNT_JUMPS: usize = 15;
    pub const RADIO: usize = 16;
    pub const OBJECTS: usize = 17;
}

/// Radar block sizes: the Complete Edition widened each saved blip's sprite name from
/// char[30] to wchar_t[60], 150 blips times 30 bytes.
const RADAR_GFWL: u32 = 15_025;
const RADAR_CE: u32 = 19_525;
/// Stats block sizes before and after CE 1.2.0.43 added three dwords and three radio stations.
pub const STATS_V1: u32 = 0x1729;
pub const STATS_V2: u32 = 0x1741;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Generation {
    /// Games for Windows Live builds (1.0.x IV, 1.1.x EFLC).
    Gfwl,
    /// Complete Edition before 1.2.0.43: wide blip names, old stats block.
    CompleteEditionEarly,
    /// Complete Edition 1.2.0.43 and newer.
    CompleteEdition,
    Unknown,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Format {
    /// Header word 0, `SAVEGAME_VERSION_NUMBER` from the game's `version.txt` (57 on every
    /// build seen).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub save_version: u32,
    pub generation: Generation,
    /// Header word 2: script global variables saved (65055 for IV, 39279 for TLAD).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1048576)))]
    pub global_variable_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4194304)))]
    pub file_size: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The stored checksum equals the byte sum of everything before it, with the header's
    /// size word set to the checksum offset plus 8 (the GTAMods rule: older builds append 12
    /// bytes after the checksum and only then write the real size).
    pub checksum_valid: bool,
    pub stored_checksum: u32,
    pub computed_checksum: u32,
    /// The header's size word equals the file length.
    pub size_field_matches_file: bool,
    /// `BLOCK` records walked before the checksum (always 32).
    #[cfg_attr(feature = "schemas", schemars(range(max = 32)))]
    pub block_count: u32,
    /// All 32 blocks are present and the thirteen unused ones are empty.
    pub blocks_valid: bool,
    pub end_marker_present: bool,
    /// Bytes after `END\0`: 0 on the Complete Edition, 12 on Games for Windows Live builds.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4194304)))]
    pub trailing_bytes: u32,
    /// Float stats that are NaN or infinite (emitted as 0).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1460)))]
    pub non_finite_stats: u32,
    /// Text stats that are not a plain GXT key (emitted as absent).
    #[cfg_attr(feature = "schemas", schemars(range(max = 27)))]
    pub invalid_text_stats: u32,
    /// The StuntJumps block's found and completed flags agree with stats 269 and 270.
    pub stunt_jumps_match_stats: bool,
    /// The pigeons or seagulls left in the Pickups block plus the extermination stat make
    /// the story's total.
    pub birds_match_stats: bool,
}

pub struct Header {
    pub version: u32,
    pub size_field: u32,
    pub global_variable_count: u32,
    pub title: Option<String>,
}

pub fn header(bytes: &[u8]) -> Option<Header> {
    if bytes.get(0x0C..0x10)? != b"SAVE" {
        return None;
    }
    let units: Vec<u16> = bytes
        .get(0x10..HEADER_LEN)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .take_while(|&unit| unit != 0)
        .take(TITLE_UNITS)
        .collect();
    let title = String::from_utf16_lossy(&units)
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>();
    let title = title.trim();
    Some(Header {
        version: u32_le(bytes, 0)?,
        size_field: u32_le(bytes, 4)?,
        global_variable_count: u32_le(bytes, 8)?,
        title: (!title.is_empty()).then(|| title.to_owned()),
    })
}

/// One block: `payload` starts at the size dword, where the wiki's offsets start for every
/// block but SimpleVars.
pub struct Block<'a> {
    pub size: u32,
    pub payload: &'a [u8],
}

impl<'a> Block<'a> {
    /// The bytes after `BLOCK` and the size dword.
    pub fn body(&self) -> &'a [u8] {
        self.payload.get(4..).unwrap_or_default()
    }
}

pub struct Container<'a> {
    pub blocks: Vec<Block<'a>>,
    pub generation: Generation,
    pub integrity: Integrity,
}

impl<'a> Container<'a> {
    pub fn block(&self, index: usize) -> Option<&Block<'a>> {
        self.blocks.get(index)
    }
}

pub fn walk<'a>(bytes: &'a [u8], header: &Header) -> Container<'a> {
    let mut blocks = Vec::with_capacity(BLOCK_COUNT);
    let mut pos = HEADER_LEN;
    while blocks.len() < BLOCK_COUNT && bytes.get(pos..pos + BLOCK_MAGIC.len()) == Some(BLOCK_MAGIC)
    {
        let Some(size) = u32_le(bytes, pos + BLOCK_MAGIC.len()) else {
            break;
        };
        let end = pos.saturating_add(size as usize);
        if (size as usize) < BLOCK_HEADER {
            break;
        }
        let Some(payload) = bytes.get(pos + BLOCK_MAGIC.len()..end) else {
            break;
        };
        blocks.push(Block { size, payload });
        pos = end;
    }

    let stored = u32_le(bytes, pos);
    let computed = checksum(bytes, pos);
    let end_marker_present = bytes.get(pos + 4..pos + 8) == Some(END_MAGIC);
    let blocks_valid = blocks.len() == BLOCK_COUNT
        && blocks
            .iter()
            .skip(FIRST_EMPTY_BLOCK)
            .all(|block| block.size as usize == BLOCK_HEADER);
    let size_of = |index: usize| blocks.get(index).map(|block| block.size);
    let generation = match (size_of(block::RADAR), size_of(block::STATS)) {
        (Some(RADAR_GFWL), _) => Generation::Gfwl,
        (Some(RADAR_CE), Some(STATS_V1)) => Generation::CompleteEditionEarly,
        (Some(RADAR_CE), Some(STATS_V2)) => Generation::CompleteEdition,
        _ => Generation::Unknown,
    };
    let integrity = Integrity {
        checksum_valid: stored.is_some() && stored == computed,
        stored_checksum: stored.unwrap_or(0),
        computed_checksum: computed.unwrap_or(0),
        size_field_matches_file: header.size_field as usize == bytes.len(),
        block_count: blocks.len() as u32,
        blocks_valid,
        end_marker_present,
        trailing_bytes: if end_marker_present {
            u32::try_from(bytes.len().saturating_sub(pos + 8)).unwrap_or(u32::MAX)
        } else {
            0
        },
        non_finite_stats: 0,
        invalid_text_stats: 0,
        stunt_jumps_match_stats: false,
        birds_match_stats: false,
    };
    Container {
        blocks,
        generation,
        integrity,
    }
}

/// Byte sum of `bytes[..at]` with the size word (offset 4) replaced by `at + 8`, the size the
/// file has when the checksum is computed.
fn checksum(bytes: &[u8], at: usize) -> Option<u32> {
    let data = bytes.get(..at)?;
    let byte_sum = |bytes: &[u8]| {
        bytes
            .iter()
            .fold(0u32, |sum, &byte| sum.wrapping_add(u32::from(byte)))
    };
    let size = u32::try_from(at.checked_add(8)?).ok()?.to_le_bytes();
    let stored_size = data.get(4..8)?;
    Some(
        byte_sum(data)
            .wrapping_sub(byte_sum(stored_size))
            .wrapping_add(byte_sum(&size)),
    )
}
