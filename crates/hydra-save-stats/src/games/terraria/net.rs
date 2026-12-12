//! What .NET's `BinaryWriter` puts on disk, read back over the crate's bounds-checked cursor:
//! booleans are one byte, strings carry a 7-bit varint byte length then UTF-8, and
//! `DateTime.ToBinary()` keeps the kind in the top two bits.

use crate::bytes::Reader;
use crate::formats::aes::Aes128Decryptor;

/// `"relogic"` in the low seven bytes of the metadata word; the eighth is the file type.
const RELOGIC_MAGIC: u64 = 0x0063_6967_6f6c_6572;
/// Ticks (100 ns) from 0001-01-01 to the Unix epoch.
const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
const TICKS_PER_MS: i64 = 10_000;
const TICKS_MASK: u64 = 0x3fff_ffff_ffff_ffff;

pub const FILE_TYPE_MAP: u8 = 1;
pub const FILE_TYPE_WORLD: u8 = 2;
pub const FILE_TYPE_PLAYER: u8 = 3;

pub fn bool(reader: &mut Reader) -> Option<bool> {
    reader.u8().map(|byte| byte != 0)
}

pub fn i16(reader: &mut Reader) -> Option<i16> {
    reader.u16().map(|value| value as i16)
}

/// A `BinaryWriter.Write(string)`. Longer than `max_len` bytes is treated as corrupt.
pub fn string(reader: &mut Reader, max_len: usize) -> Option<String> {
    let mut len: usize = 0;
    for shift in [0u32, 7, 14, 21, 28] {
        let byte = reader.u8()?;
        len |= usize::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            if len > max_len {
                return None;
            }
            return Some(String::from_utf8_lossy(reader.take(len)?).into_owned());
        }
    }
    None
}

/// `DateTime.ToBinary()` to Unix milliseconds. Local and UTC values both keep UTC ticks under
/// the kind bits; zero means "never written".
pub fn date_time_ms(binary: i64) -> Option<i64> {
    let ticks = (binary as u64 & TICKS_MASK) as i64;
    (ticks > UNIX_EPOCH_TICKS).then(|| (ticks - UNIX_EPOCH_TICKS) / TICKS_PER_MS)
}

/// The `FileMetadata` block every Re-Logic file starts with after its version.
#[derive(Debug, Clone, Copy)]
pub struct Metadata {
    pub file_type: u8,
    /// Bumped on every save.
    pub revision: u32,
    pub favorite: bool,
}

pub fn metadata(reader: &mut Reader) -> Option<Metadata> {
    let word = reader.u64()?;
    if word & 0x00ff_ffff_ffff_ffff != RELOGIC_MAGIC {
        return None;
    }
    let revision = reader.u32()?;
    let flags = reader.u64()?;
    Some(Metadata {
        file_type: (word >> 56) as u8,
        revision,
        favorite: flags & 1 == 1,
    })
}

/// CBC-decrypts the whole blocks of `bytes` and strips PKCS#7 padding when it is well formed.
/// Returns the plain bytes and whether the padding was valid.
pub fn decrypt(aes: &Aes128Decryptor, iv: &[u8; 16], bytes: &[u8]) -> Option<(Vec<u8>, bool)> {
    let mut data = bytes.get(..bytes.len() / 16 * 16)?.to_vec();
    if data.is_empty() {
        return None;
    }
    aes.decrypt_cbc(iv, &mut data);
    let pad = usize::from(*data.last()?);
    let valid = (1..=16).contains(&pad)
        && data
            .get(data.len().saturating_sub(pad)..)
            .is_some_and(|tail| tail.iter().all(|&byte| usize::from(byte) == pad));
    if valid {
        data.truncate(data.len() - pad);
    }
    Some((data, valid))
}
