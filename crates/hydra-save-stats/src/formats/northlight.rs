//! The envelope Remedy's Northlight engine puts on each save file: two equal
//! version words and a CRC-32 over everything after the checksum. Nothing is
//! compressed or encrypted.
//!
//! - Control (2019, Ultimate Edition): `u32 version`, `u32 version`,
//!   `u32 crc32(bytes 12..)`, then the body. Every corpus file but `_meta`
//!   has it (version 6).
//! - CONTROL Resonant: `RMDB`, `u32 version`, `u32 version`,
//!   `u32 crc32(bytes 16..)`, then the body (version 2 on every corpus
//!   file).
//!
//! The checksum is CRC-32 (IEEE): reflected polynomial 0xEDB88320, initial
//! value and final xor 0xFFFFFFFF. Checked on every corpus file of both
//! games; the envelope layouts come from reg2k's Control save editor (no
//! license; facts only) and tgbender/control-resonant-save-editor (MIT).

use crate::bytes::u32_le;

const RMDB_MAGIC: &[u8; 4] = b"RMDB";
/// Control (2019): `u32` version, its copy and the CRC-32 from byte 0; the
/// body (and the CRC's range) starts after them.
const CLASSIC_VERSION_AT: usize = 0;
const CLASSIC_VERSION_COPY_AT: usize = 4;
const CLASSIC_CRC_AT: usize = 8;
const CLASSIC_BODY_AT: usize = 12;
/// CONTROL Resonant: the same three words after the magic.
const RMDB_VERSION_AT: usize = RMDB_MAGIC.len();
const RMDB_VERSION_COPY_AT: usize = 8;
const RMDB_CRC_AT: usize = 12;
const RMDB_BODY_AT: usize = 16;
/// CRC-32 (IEEE) reflected polynomial.
const CRC32_POLYNOMIAL: u32 = 0xEDB8_8320;
/// One table entry per byte value.
const TABLE_LEN: usize = 256;

/// What the envelope says about one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Envelope {
    /// The version word (both copies are equal, or there is no envelope).
    pub version: u32,
    /// The stored CRC-32 matches the bytes after it.
    pub crc_valid: bool,
    /// Where the body starts.
    pub body: usize,
}

/// The Control (2019) envelope: `u32 v, u32 v, u32 crc` at 0. `None` when
/// the file is shorter than that or the two version words differ.
pub fn classic(data: &[u8]) -> Option<Envelope> {
    let version = u32_le(data, CLASSIC_VERSION_AT)?;
    if u32_le(data, CLASSIC_VERSION_COPY_AT)? != version {
        return None;
    }
    let stored = u32_le(data, CLASSIC_CRC_AT)?;
    Some(Envelope {
        version,
        crc_valid: crc32(data.get(CLASSIC_BODY_AT..)?) == stored,
        body: CLASSIC_BODY_AT,
    })
}

/// The CONTROL Resonant envelope: `RMDB`, `u32 v, u32 v, u32 crc`. `None`
/// when the magic is missing, the file is shorter than that or the two
/// version words differ.
pub fn rmdb(data: &[u8]) -> Option<Envelope> {
    if data.get(..RMDB_MAGIC.len())? != RMDB_MAGIC {
        return None;
    }
    let version = u32_le(data, RMDB_VERSION_AT)?;
    if u32_le(data, RMDB_VERSION_COPY_AT)? != version {
        return None;
    }
    let stored = u32_le(data, RMDB_CRC_AT)?;
    Some(Envelope {
        version,
        crc_valid: crc32(data.get(RMDB_BODY_AT..)?) == stored,
        body: RMDB_BODY_AT,
    })
}

const TABLE: [u32; TABLE_LEN] = table();

const fn table() -> [u32; TABLE_LEN] {
    let mut table = [0u32; TABLE_LEN];
    let mut index = 0;
    while index < TABLE_LEN {
        let mut crc = index as u32;
        let mut bit = 0;
        while bit < u8::BITS {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ CRC32_POLYNOMIAL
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

/// CRC-32 (IEEE, the zlib and gzip one).
pub fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(u32::MAX, |crc, &byte| {
        TABLE[usize::from(crc as u8 ^ byte)] ^ (crc >> 8)
    })
}
