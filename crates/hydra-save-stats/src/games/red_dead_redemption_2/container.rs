//! The PC `SRDR3nnnn` container: a plain 0x110-byte header, then an AES-256-ECB body that
//! decrypts to an `RSAV` directory of PSO frames, each closed by a `CHKS` checksum.
//!
//! Header: u32 BE version (4), UTF-16LE title at 0x004..0x104, u32 BE Unix time at 0x104,
//! u32 at 0x108, u32 BE checksum at 0x10C. The checksum is Jenkins one-at-a-time (signed bytes,
//! seed 0) over the byte-reversed version word, finalized, then continued over the two
//! byte-reversed words at 0x104 and 0x108 and finalized again.
//!
//! Sources: Dxian998/RDR-Save-Crypto (MIT) for the fixed PC body key and header size;
//! JuliPodie/rdr2-savegame-reader `Rdr2PcSaveCodec.cs` (MIT) for the header checksum and the
//! CHKS seed. Both were checked against every save in the corpus.

use serde::Serialize;

use crate::formats::aes::Aes256Decryptor;
use crate::formats::rage::{self, Frame};

pub const HEADER_LEN: usize = 0x110;
const TIMESTAMP_AT: usize = 0x104;
const CHECKSUM_AT: usize = 0x10c;
/// The only header version PC saves have used since release.
pub const HEADER_VERSION: u32 = 4;
const CHKS_SEED: u32 = 0x3fac_7125;
/// PC release day; older header times are not real.
pub(super) const MIN_TIMESTAMP: u32 = 1_572_912_000;

/// Game-wide AES-256 key for PC story saves, published by Dxian998/RDR-Save-Crypto (MIT).
const PC_KEY: [u8; 32] = [
    0x46, 0xed, 0x8d, 0x3f, 0x94, 0x35, 0xe4, 0xec, 0x12, 0x2c, 0xb2, 0xe2, 0xaf, 0x97, 0xc5, 0x7e,
    0x4c, 0x5a, 0x8c, 0x30, 0x92, 0xc7, 0x84, 0x4e, 0x11, 0xc6, 0x86, 0xff, 0x41, 0xdf, 0x41, 0x0f,
];
static DECRYPTOR: Aes256Decryptor = Aes256Decryptor::new(&PC_KEY);

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The header checksum at 0x10C matches the version and timestamp words.
    pub header_checksum_valid: bool,
    /// The body decrypted to an `RSAV` directory.
    pub body_decrypted: bool,
    /// `RSAV` chunk tags and offsets are consistent.
    pub directory_valid: bool,
    /// Number of `CHKS` records found (10 on every save seen: one code and nine script chunks).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub chunk_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub chunks_valid: u32,
    /// Every check above passed.
    pub checksum_valid: bool,
}

pub struct Header {
    pub version: u32,
    pub title: Option<String>,
    pub timestamp: Option<i64>,
    pub checksum_valid: bool,
}

pub fn header(bytes: &[u8]) -> Option<Header> {
    let version = rage::be32(bytes, 0)?;
    if !(1..0x100).contains(&version) {
        return None;
    }
    let checksum_valid = match (
        bytes.get(0..4),
        bytes.get(TIMESTAMP_AT..TIMESTAMP_AT + 4),
        bytes.get(TIMESTAMP_AT + 4..CHECKSUM_AT),
        rage::be32(bytes, CHECKSUM_AT),
    ) {
        (Some(version_word), Some(time_word), Some(next_word), Some(stored)) => {
            let reversed = |word: &[u8]| word.iter().rev().copied().collect::<Vec<u8>>();
            let first = rage::oaat(0, &[&reversed(version_word)]);
            let date = [reversed(time_word), reversed(next_word)].concat();
            rage::oaat_continue(first, &date) == stored
        }
        _ => false,
    };
    Some(Header {
        version,
        title: read_title(bytes),
        timestamp: rage::be32(bytes, TIMESTAMP_AT)
            .filter(|&seconds| seconds >= MIN_TIMESTAMP)
            .map(i64::from),
        checksum_valid,
    })
}

fn read_title(header: &[u8]) -> Option<String> {
    let end = header.len().min(TIMESTAMP_AT);
    let units = header
        .get(4..end)?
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

/// The decrypted save: the original header followed by the plain body.
pub struct Body {
    pub plain: Vec<u8>,
    pub rsav_version: Option<u32>,
    pub integrity: Integrity,
    /// (start, end) of each PSO frame, code frame first.
    frames: Vec<(usize, usize)>,
}

impl Body {
    pub fn frames(&self) -> Vec<Frame<'_>> {
        self.frames
            .iter()
            .filter_map(|&(start, end)| Frame::parse(&self.plain, start, end))
            .collect()
    }
}

/// Decrypts and checks the body. `None` when it is not an RDR2 PC body at all.
pub fn body(mut bytes: Vec<u8>, header_valid: bool) -> Option<Body> {
    let body = bytes.get_mut(HEADER_LEN..)?;
    if body.len() < 16 {
        return None;
    }
    DECRYPTOR.decrypt_ecb(body);
    let rsav = rage::rsav(&bytes, HEADER_LEN)?;
    let checks = rage::checks(&bytes, HEADER_LEN, CHKS_SEED);
    let chunks_valid = checks.iter().filter(|check| check.valid).count();
    // Each chunk's frame runs from the chunk payload start to its CHKS record.
    let frames: Vec<(usize, usize)> = rsav
        .chunks
        .iter()
        .filter_map(|chunk| {
            checks
                .iter()
                .find(|check| check.begin == chunk.payload)
                .map(|check| (chunk.payload, check.record))
        })
        .collect();
    let directory_valid = rsav.well_formed && frames.len() == rsav.chunks.len();
    let integrity = Integrity {
        header_checksum_valid: header_valid,
        body_decrypted: true,
        directory_valid,
        chunk_count: checks.len() as u32,
        chunks_valid: chunks_valid as u32,
        checksum_valid: header_valid
            && directory_valid
            && !checks.is_empty()
            && chunks_valid == checks.len(),
    };
    Some(Body {
        plain: bytes,
        rsav_version: Some(rsav.version),
        integrity,
        frames,
    })
}
