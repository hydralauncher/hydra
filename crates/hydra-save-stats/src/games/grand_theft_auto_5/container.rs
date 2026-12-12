//! The PC `SGTA5nnnn` container, the same for Legacy and Enhanced: a plain 0x108-byte header,
//! then an AES-256-ECB body that decrypts to tagged blocks (`PSIN`, `PMAP`, `PSCH`, `PSIG`,
//! `CHKS`), each a 4-byte tag and a big-endian size that counts its own 8-byte head.
//!
//! Header: u32 BE version (1), UTF-16LE title at 0x004..0x104 (zero padded), u32 BE title hash
//! at 0x104: Jenkins one-at-a-time over the 256 title bytes as signed chars, seed 0x009DBEE6.
//! `CHKS` holds the length of everything up to its own end and a Jenkins hash (signed chars,
//! seed 0x3FAC7125) of those bytes with the length and hash words zeroed.
//!
//! Sources (facts only, no code copied): rkzofficial/gta5-save-converter README and RESEARCH
//! (no license): header layout, title hash seed, CHKS rule, the PC key; nikankad/GtaVEditor
//! `SgtaFile.cs`, `BlockContainer.cs` (Apache-2.0): block framing. The key is the one
//! Dxian998/RDR-Save-Crypto (MIT) publishes for RDR2 PC; hzhreal/HTOS lists it for both games.
//! All of this was checked on every save in the corpus, Legacy and Enhanced.

use serde::Serialize;

use crate::formats::aes::Aes256Decryptor;
use crate::formats::rage::{self, be32};

pub const HEADER_LEN: usize = 0x108;
const TITLE_HASH_AT: usize = 0x104;
const TITLE_SEED: u32 = 0x009d_bee6;
const CHKS_SEED: u32 = 0x3fac_7125;
/// The only header version PC saves have used.
pub const HEADER_VERSION: u32 = 1;
/// Real bodies have five blocks; this caps the walk on a hostile file.
const MAX_BLOCKS: usize = 16;

/// Game-wide AES-256 key of PC story saves (shared with RDR2 PC).
const PC_KEY: [u8; 32] = [
    0x46, 0xed, 0x8d, 0x3f, 0x94, 0x35, 0xe4, 0xec, 0x12, 0x2c, 0xb2, 0xe2, 0xaf, 0x97, 0xc5, 0x7e,
    0x4c, 0x5a, 0x8c, 0x30, 0x92, 0xc7, 0x84, 0x4e, 0x11, 0xc6, 0x86, 0xff, 0x41, 0xdf, 0x41, 0x0f,
];
static DECRYPTOR: Aes256Decryptor = Aes256Decryptor::new(&PC_KEY);

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The title hash at 0x104 matches the title (the game shows "(Backup)" when it does not).
    pub title_hash_valid: bool,
    /// The body decrypted to a `PSIN` block.
    pub body_decrypted: bool,
    /// `PSIN`, `PMAP`, `PSCH` and `CHKS` were all found, in order and inside the file.
    pub blocks_valid: bool,
    /// The `CHKS` length word equals the real data length.
    pub chks_length_valid: bool,
    /// The `CHKS` hash matches the data.
    pub chks_hash_valid: bool,
    /// Every check above passed.
    pub checksum_valid: bool,
}

pub struct Header {
    pub version: u32,
    pub title: Option<String>,
    pub title_hash_valid: bool,
}

pub fn header(bytes: &[u8]) -> Option<Header> {
    let version = be32(bytes, 0)?;
    let title_bytes = bytes.get(4..TITLE_HASH_AT)?;
    let title_hash_valid = be32(bytes, TITLE_HASH_AT)
        .is_some_and(|stored| rage::oaat(TITLE_SEED, &[title_bytes]) == stored);
    Some(Header {
        version,
        title: read_title(title_bytes),
        title_hash_valid,
    })
}

fn read_title(bytes: &[u8]) -> Option<String> {
    let units = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .take_while(|&unit| unit != 0);
    let title = char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .ok()?;
    let title = title.trim();
    (!title.is_empty() && !title.chars().any(char::is_control)).then(|| title.to_owned())
}

/// Where each block's payload sits inside the decrypted body.
#[derive(Debug, Clone, Copy, Default)]
pub struct Blocks {
    /// (start of the tag, total length including the 8-byte head)
    pub psin: Option<(usize, usize)>,
    pub pmap: Option<(usize, usize)>,
    pub psch: Option<(usize, usize)>,
}

pub struct Body {
    pub plain: Vec<u8>,
    pub blocks: Blocks,
    pub integrity: Integrity,
}

/// Decrypts and checks the body. `None` when the file is too short to hold one.
pub fn body(bytes: &[u8], title_hash_valid: bool) -> Option<Body> {
    let encrypted = bytes.get(HEADER_LEN..)?;
    if encrypted.len() < 16 {
        return None;
    }
    let mut plain = encrypted.to_vec();
    DECRYPTOR.decrypt_ecb(&mut plain);

    let mut blocks = Blocks::default();
    let mut chks = None;
    let mut at = 0;
    let mut order_ok = true;
    for _ in 0..MAX_BLOCKS {
        let (Some(tag), Some(size)) = (plain.get(at..at + 4), be32(&plain, at + 4)) else {
            break;
        };
        let size = size as usize;
        if size < 8 || size > plain.len() - at || !tag.iter().all(u8::is_ascii_uppercase) {
            break;
        }
        match tag {
            b"PSIN" => blocks.psin = Some((at, size)),
            b"PMAP" => {
                order_ok &= blocks.psin.is_some();
                blocks.pmap = Some((at, size));
            }
            b"PSCH" => {
                order_ok &= blocks.pmap.is_some();
                blocks.psch = Some((at, size));
            }
            b"CHKS" => {
                chks = Some((at, size));
                break;
            }
            _ => {}
        }
        at += size;
    }

    let body_decrypted = plain.starts_with(b"PSIN");
    let blocks_valid = order_ok
        && blocks.psin.is_some()
        && blocks.pmap.is_some()
        && blocks.psch.is_some()
        && chks.is_some_and(|(_, size)| size == 20);
    let (chks_length_valid, chks_hash_valid) = match chks {
        Some((record, 20)) => {
            let end = record + 20;
            let length_ok = be32(&plain, record + 8).is_some_and(|len| len as usize == end);
            let hash_ok = rage::checks(&plain, 0, CHKS_SEED)
                .iter()
                .any(|check| check.record == record && check.begin == 0 && check.valid);
            (length_ok, hash_ok)
        }
        _ => (false, false),
    };
    let integrity = Integrity {
        title_hash_valid,
        body_decrypted,
        blocks_valid,
        chks_length_valid,
        chks_hash_valid,
        checksum_valid: title_hash_valid
            && body_decrypted
            && blocks_valid
            && chks_length_valid
            && chks_hash_valid,
    };
    Some(Body {
        plain,
        blocks,
        integrity,
    })
}
