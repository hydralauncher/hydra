//! File header, as documented by the MIT-licensed `ghostoftsushima-save-converter`
//! (KOVRlN, TECHNICAL.md) and confirmed on every story save in the corpus:
//! `u32 magic 0x14E, u32 content size, u32 checksum, u32 format version`
//! (46 old PS4, 48 PS4, 49 PC). From version 48 a platform block holds a build
//! hash at 0x180 and the platform marker at 0x188; PC adds one more constant at
//! 0x190 and game data starts at 0x198. PS4 files are zero-padded past the
//! content size; PC files are not.
//!
//! The Legends profile (`user.sav`) has only `u32 magic, u32 version`, so the
//! same blocks sit 8 bytes earlier.

use serde::Serialize;

use crate::bytes::{u32_le, u64_le};

pub const MAGIC: u32 = 0x14e;
const STORY_HEADER: usize = 16;
const PROFILE_HEADER: usize = 8;
/// Offsets of the platform block in a story save (version 48 and later).
const BUILD_HASH_AT: usize = 0x180;
const PLATFORM_AT: usize = 0x188;
const PC_DATA_AT: usize = 0x198;
const PS4_DATA_AT: usize = 0x190;
const V46_DATA_AT: usize = 0x30;
/// Platform marker values from the converter's notes (game constants).
const PC_MARKER: u64 = 0x105d_5e39_6b10_cfd5;
const PS4_MARKER: u64 = 0x4744_ed45_6a51_8a7e;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Story,
    Profile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Pc,
    Ps4,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Format {
    /// Always 334 (`0x14E`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 334, max = 334)))]
    pub magic: u32,
    /// Save format version: 46 (PS4 before an update), 48 (PS4), 49 (PC).
    /// Game updates can write others.
    pub format_version: u32,
    /// Meaningful bytes as the header claims (story saves only).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8388608)))]
    pub content_size: Option<u32>,
    /// Platform the save was last written for, from the marker at 0x188.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
    /// Build hash at 0x180 (the same on PC and PS4; changes with game builds).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub build_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// Stored checksum equals `sum(bytes[16..content]) + content + magic +
    /// version` (wrapping `u32`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checksum_valid: Option<bool>,
    /// Content size equals the file size, or only zero padding follows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_valid: Option<bool>,
    /// The content ends with the engine's `0xDEADFEED` word.
    pub end_marker_valid: bool,
    /// Every section this parser knows was read in order without a gap.
    pub fully_parsed: bool,
}

pub struct Header {
    pub layout: Layout,
    pub format: Format,
    pub checksum_valid: Option<bool>,
    pub size_valid: Option<bool>,
    /// First byte of game data.
    pub body_at: usize,
    /// End of meaningful content (file end for PC saves).
    pub content_end: usize,
}

pub fn read(bytes: &[u8]) -> Option<Header> {
    if u32_le(bytes, 0)? != MAGIC {
        return None;
    }
    let second = u32_le(bytes, 4)?;
    let content = usize::try_from(second).ok()?;
    // A story save's second word is its content size; a profile's is the version.
    if content >= STORY_HEADER && content <= bytes.len() && content > 0x1000 {
        let stored = u32_le(bytes, 8)?;
        let version = u32_le(bytes, 12)?;
        let (body_at, platform, build_hash) = platform_block(bytes, version, 0);
        let padded_ok = bytes
            .get(content..)
            .is_some_and(|rest| rest.iter().all(|&b| b == 0));
        return Some(Header {
            layout: Layout::Story,
            format: Format {
                magic: MAGIC,
                format_version: version,
                content_size: Some(second),
                platform,
                build_hash,
            },
            checksum_valid: Some(stored == checksum(bytes, content, version)?),
            size_valid: Some(padded_ok),
            body_at,
            content_end: content,
        });
    }
    let version = second;
    if !(40..=200).contains(&version) {
        return None;
    }
    let shift = STORY_HEADER - PROFILE_HEADER;
    let (body_at, platform, build_hash) = platform_block(bytes, version, shift);
    Some(Header {
        layout: Layout::Profile,
        format: Format {
            magic: MAGIC,
            format_version: version,
            content_size: None,
            platform,
            build_hash,
        },
        checksum_valid: None,
        size_valid: None,
        body_at,
        content_end: bytes.len(),
    })
}

/// Where game data starts and what the platform block says. `shift` is how
/// many bytes earlier the block sits (8 in a profile).
fn platform_block(
    bytes: &[u8],
    version: u32,
    shift: usize,
) -> (usize, Option<Platform>, Option<String>) {
    if version < 48 {
        return (V46_DATA_AT - shift, None, None);
    }
    let build_hash =
        u64_le(bytes, BUILD_HASH_AT - shift).map(|h| format!("{:016x}", h.swap_bytes()));
    match u64_le(bytes, PLATFORM_AT - shift) {
        Some(PC_MARKER) => (PC_DATA_AT - shift, Some(Platform::Pc), build_hash),
        Some(PS4_MARKER) => (PS4_DATA_AT - shift, Some(Platform::Ps4), build_hash),
        _ => (PC_DATA_AT - shift, None, build_hash),
    }
}

fn checksum(bytes: &[u8], content: usize, version: u32) -> Option<u32> {
    let body = bytes.get(STORY_HEADER..content)?;
    let sum = body
        .iter()
        .fold(0u32, |acc, &b| acc.wrapping_add(u32::from(b)));
    let content = u32::try_from(content).ok()?;
    Some(
        sum.wrapping_add(content)
            .wrapping_add(MAGIC)
            .wrapping_add(version),
    )
}
