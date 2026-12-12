//! The `SAVE` container of `save.save` and `lobby.save`: a 0x80-byte header,
//! then the payload, ChaCha20-encrypted under a fixed key, signed with an
//! HMAC-SHA256 of the decrypted payload and, when flag 0x2 is set, one raw
//! LZ4 block.
//!
//! Header (little-endian):
//!
//! | Offset | Size | Field                                              |
//! |--------|------|----------------------------------------------------|
//! | 0x00   | 4    | `SAVE`                                             |
//! | 0x04   | 2    | container version (1 or 2; each has its own key)   |
//! | 0x06   | 2    | header size, 0x80                                  |
//! | 0x08   | 4    | unknown (not checked)                              |
//! | 0x0C   | 4    | flags; 0x2 = LZ4                                   |
//! | 0x10   | 2    | unknown, 0                                         |
//! | 0x12   | 4    | decompressed size                                  |
//! | 0x16   | 4    | stored payload size; file = 0x80 + this            |
//! | 0x1A   | 16   | ChaCha20 state words 12 to 15 (counter and nonce)  |
//! | 0x2A   | 32   | HMAC-SHA256 of the decrypted, still packed payload |
//! | 0x4A   | 54   | reserved, sometimes non-zero (not checked)         |

use crate::bytes::{u16_le, u32_le};
use crate::formats::{lz4, sha256};

const MAGIC: &[u8; 4] = b"SAVE";
/// Header bytes before the payload.
pub const HEADER_SIZE: usize = 0x80;
/// Header field offsets (see the table above).
const VERSION_AT: usize = 0x04;
const HEADER_SIZE_AT: usize = 0x06;
const FLAGS_AT: usize = 0x0C;
const DECOMPRESSED_SIZE_AT: usize = 0x12;
const STORED_SIZE_AT: usize = 0x16;
/// ChaCha20 state words 12 to 15 (counter and nonce): offset and bytes.
const IV_AT: usize = 0x1A;
const IV_BYTES: usize = 16;
/// HMAC-SHA256 of the decrypted, still packed payload: offset and bytes.
const SIGNATURE_AT: usize = 0x2A;
const SIGNATURE_BYTES: usize = 32;
/// The flag of an LZ4-packed payload.
const FLAG_LZ4: u32 = 0x2;
/// The container versions; each has its own key.
pub const VERSION_1: u16 = 1;
pub const VERSION_2: u16 = 2;

/// ChaCha20 key bytes.
const KEY_BYTES: usize = 32;
/// Key bytes derived from `BASE`; the last one stays 0.
const KEY_MATERIAL: usize = KEY_BYTES - 1;
/// The key is `BASE ^ (prefix || "PRIVATE_HMAC_SECRET_CHECK")` over 31 bytes,
/// then a zero byte; the prefix depends on the container version.
const BASE: [u8; KEY_MATERIAL] = [
    0xC4, 0x1B, 0x8E, 0x73, 0x0D, 0xF2, 0x59, 0xA6, 0x37, 0xCC, 0x04, 0xE9, 0xB1, 0x2F, 0x96, 0x68,
    0xDA, 0x10, 0x7A, 0x85, 0x3E, 0x61, 0xF9, 0x22, 0x4D, 0xB8, 0x0A, 0xD7, 0x5C, 0x13, 0xEF,
];
const SUFFIX: &[u8] = b"PRIVATE_HMAC_SECRET_CHECK";
const PREFIX_V1: &[u8] = b"^Qgbrm/.#@`zsr]\\@rvfal#\"";
const PREFIX_V2: &[u8] = b"^Pearl--#Abyss__@!!";
const KEY_V1: [u8; KEY_BYTES] = derive_key(PREFIX_V1);
const KEY_V2: [u8; KEY_BYTES] = derive_key(PREFIX_V2);

/// ChaCha20's constant words, "expand 32-byte k" (RFC 8439, 2.3).
const CHACHA_CONSTANTS: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];
/// ChaCha20 state: 16 words, the constants, the key from word 4, the stored
/// counter and nonce from word 12.
const STATE_WORDS: usize = 16;
const KEY_WORD: usize = 4;
const COUNTER_WORD: usize = 12;
/// Bytes per state word.
const WORD_BYTES: usize = size_of::<u32>();
/// Keystream bytes per block.
const CHACHA_BLOCK: usize = 64;
/// Double rounds (a column and a diagonal round each): 20 rounds.
const DOUBLE_ROUNDS: usize = 10;
/// State words of each quarter round: the four columns, then the four
/// diagonals.
const QUARTER_ROUNDS: [[usize; 4]; 8] = [
    [0, 4, 8, 12],
    [1, 5, 9, 13],
    [2, 6, 10, 14],
    [3, 7, 11, 15],
    [0, 5, 10, 15],
    [1, 6, 11, 12],
    [2, 7, 8, 13],
    [3, 4, 9, 14],
];
/// The quarter round's four left rotations, in bits.
const ROTATIONS: [u32; 4] = [16, 12, 8, 7];

const fn derive_key(prefix: &[u8]) -> [u8; KEY_BYTES] {
    let mut key = [0u8; KEY_BYTES];
    let mut i = 0;
    while i < KEY_MATERIAL {
        let material = if i < prefix.len() {
            prefix[i]
        } else {
            SUFFIX[i - prefix.len()]
        };
        key[i] = BASE[i] ^ material;
        i += 1;
    }
    key
}

/// Why a container gave nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// No `SAVE` magic, a header field out of range, or bytes past the
    /// payload.
    NotSave,
    /// The file is shorter than its header says.
    Truncated,
    /// The HMAC does not match: damaged or edited without re-signing.
    Signature,
    /// The LZ4 block does not decode to the declared size.
    Decompress,
}

/// What the header says, for the document.
#[derive(Debug, Clone, Copy)]
pub struct Header {
    pub version: u16,
    pub compressed: bool,
    pub stored_size: u32,
    pub decompressed_size: u32,
}

pub fn header(bytes: &[u8], max_decompressed: usize) -> Result<Header, Error> {
    if bytes.get(..MAGIC.len()) != Some(MAGIC) {
        return Err(Error::NotSave);
    }
    let version = u16_le(bytes, VERSION_AT).ok_or(Error::NotSave)?;
    let header_size = u16_le(bytes, HEADER_SIZE_AT).ok_or(Error::NotSave)?;
    if !matches!(version, VERSION_1 | VERSION_2) || usize::from(header_size) != HEADER_SIZE {
        return Err(Error::NotSave);
    }
    if bytes.len() < HEADER_SIZE {
        return Err(Error::Truncated);
    }
    let flags = u32_le(bytes, FLAGS_AT).ok_or(Error::NotSave)?;
    let decompressed_size = u32_le(bytes, DECOMPRESSED_SIZE_AT).ok_or(Error::NotSave)?;
    let stored_size = u32_le(bytes, STORED_SIZE_AT).ok_or(Error::NotSave)?;
    let compressed = flags & FLAG_LZ4 != 0;
    if usize::try_from(decompressed_size).map_or(true, |size| size > max_decompressed)
        || (!compressed && stored_size != decompressed_size)
    {
        return Err(Error::NotSave);
    }
    Ok(Header {
        version,
        compressed,
        stored_size,
        decompressed_size,
    })
}

/// Checks and opens a container: the plain body, `max_decompressed` bytes at
/// most. The file must end where the payload ends.
pub fn open(bytes: &[u8], max_decompressed: usize) -> Result<(Header, Vec<u8>), Error> {
    let header = header(bytes, max_decompressed)?;
    let stored = usize::try_from(header.stored_size).map_err(|_| Error::NotSave)?;
    let payload = bytes
        .get(HEADER_SIZE..HEADER_SIZE.checked_add(stored).ok_or(Error::NotSave)?)
        .ok_or(Error::Truncated)?;
    if bytes.len() != HEADER_SIZE + stored {
        return Err(Error::NotSave);
    }
    let key = if header.version == VERSION_1 {
        &KEY_V1
    } else {
        &KEY_V2
    };
    let iv: [u8; IV_BYTES] = bytes
        .get(IV_AT..IV_AT + IV_BYTES)
        .and_then(|iv| iv.try_into().ok())
        .ok_or(Error::NotSave)?;
    let mut plain = payload.to_vec();
    chacha20(key, &iv, &mut plain);
    let signature = bytes
        .get(SIGNATURE_AT..SIGNATURE_AT + SIGNATURE_BYTES)
        .ok_or(Error::NotSave)?;
    if sha256::hmac(key, &plain) != signature {
        return Err(Error::Signature);
    }
    let size = usize::try_from(header.decompressed_size).map_err(|_| Error::NotSave)?;
    let body = if header.compressed {
        lz4::decompress_block(&plain, size).ok_or(Error::Decompress)?
    } else {
        plain
    };
    Ok((header, body))
}

/// ChaCha20 (20 rounds) with the 16 stored bytes as state words 12 to 15.
/// The block counter in word 12 carries into word 13, as the game's does.
fn chacha20(key: &[u8; KEY_BYTES], iv: &[u8; IV_BYTES], data: &mut [u8]) {
    let mut state = [0u32; STATE_WORDS];
    state[..CHACHA_CONSTANTS.len()].copy_from_slice(&CHACHA_CONSTANTS);
    let key_words = key.as_chunks::<WORD_BYTES>().0;
    for (word, bytes) in state[KEY_WORD..COUNTER_WORD].iter_mut().zip(key_words) {
        *word = u32::from_le_bytes(*bytes);
    }
    let iv_words = iv.as_chunks::<WORD_BYTES>().0;
    for (word, bytes) in state[COUNTER_WORD..].iter_mut().zip(iv_words) {
        *word = u32::from_le_bytes(*bytes);
    }
    for chunk in data.chunks_mut(CHACHA_BLOCK) {
        let mut x = state;
        for _ in 0..DOUBLE_ROUNDS {
            for [a, b, c, d] in QUARTER_ROUNDS {
                quarter(&mut x, a, b, c, d);
            }
        }
        let mut stream = [0u8; CHACHA_BLOCK];
        let stream_words = stream.as_chunks_mut::<WORD_BYTES>().0;
        for ((out, word), initial) in stream_words.iter_mut().zip(x).zip(state) {
            *out = word.wrapping_add(initial).to_le_bytes();
        }
        for (byte, key) in chunk.iter_mut().zip(stream) {
            *byte ^= key;
        }
        state[COUNTER_WORD] = state[COUNTER_WORD].wrapping_add(1);
        if state[COUNTER_WORD] == 0 {
            state[COUNTER_WORD + 1] = state[COUNTER_WORD + 1].wrapping_add(1);
        }
    }
}

fn quarter(x: &mut [u32; STATE_WORDS], a: usize, b: usize, c: usize, d: usize) {
    let [r1, r2, r3, r4] = ROTATIONS;
    x[a] = x[a].wrapping_add(x[b]);
    x[d] = (x[d] ^ x[a]).rotate_left(r1);
    x[c] = x[c].wrapping_add(x[d]);
    x[b] = (x[b] ^ x[c]).rotate_left(r2);
    x[a] = x[a].wrapping_add(x[b]);
    x[d] = (x[d] ^ x[a]).rotate_left(r3);
    x[c] = x[c].wrapping_add(x[d]);
    x[b] = (x[b] ^ x[c]).rotate_left(r4);
}
