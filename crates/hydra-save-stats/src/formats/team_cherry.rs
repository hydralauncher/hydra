//! Team Cherry's save container, shared by Hollow Knight (`user1.dat` ...
//! `user4.dat`, `shared.dat`) and Hollow Knight: Silksong.
//!
//! A save file is one .NET `BinaryFormatter` stream holding a single string:
//! the 17-byte serialization header (root id 1, header id -1, version 1.0), a
//! `BinaryObjectString` record (0x06, object id), the string's 7-bit encoded
//! length, the string itself and the `MessageEnd` byte (0x0B). The string is
//! base64 of the JSON text encrypted with AES-256 in ECB mode and PKCS#7
//! padding, under one fixed key both games share for every player and version.
//! Silksong's restore points nest a second container inside the JSON as a
//! base64 byte array.
//!
//! Sources (facts only, no code copied): the key and layout as used by
//! github.com/Br3zzly/silksong-completionist `src/utils/codec.ts` (MIT),
//! github.com/zohnannor/hk-save-logger (MIT or Apache-2.0),
//! betorzdev/hallownest-calculator `js/savefile.js` (MIT) and
//! bloodorca/hollow `src/functions.js` (no license file), and the
//! `BinaryFormatter` record layout from Microsoft's [MS-NRBF] specification.

use crate::formats::aes::Aes256Decryptor;

/// The game-wide key of both games (`UKu52ePUBwetZ9wNX88o54dnfKRu0T1l`).
const KEY: Aes256Decryptor = Aes256Decryptor::new(b"UKu52ePUBwetZ9wNX88o54dnfKRu0T1l");

/// `SerializationHeaderRecord`: record type 0, root id 1, header id -1, major 1, minor 0.
const HEADER: [u8; 17] = [
    0x00, 0x01, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00,
];
const OBJECT_STRING: u8 = 0x06;
const MESSAGE_END: u8 = 0x0B;

/// The decrypted payload and what the wrapper looked like.
pub struct Decoded {
    /// The save's JSON text, padding removed.
    pub payload: Vec<u8>,
    /// False when the file was plain JSON and needed no decryption (only
    /// [`decode`] accepts those).
    pub encrypted: bool,
    pub integrity: ContainerIntegrity,
}

/// Every check a game-written file passes; a tool that rebuilt the file by
/// hand may get one of them wrong. A plain JSON file passes them all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainerIntegrity {
    /// The serialization header and string record are exactly what the game writes.
    pub header_valid: bool,
    /// The string length prefix matches the bytes that follow.
    pub length_valid: bool,
    /// One `MessageEnd` byte follows the string and nothing else.
    pub trailer_valid: bool,
    /// The base64 text is canonical (no whitespace, correct `=` padding).
    pub base64_canonical: bool,
    /// The last block carries valid PKCS#7 padding; false points at a wrong
    /// key or a damaged file.
    pub padding_valid: bool,
}

impl ContainerIntegrity {
    const PLAIN: Self = Self {
        header_valid: true,
        length_valid: true,
        trailer_valid: true,
        base64_canonical: true,
        padding_valid: true,
    };

    pub fn all_valid(&self) -> bool {
        self.header_valid
            && self.length_valid
            && self.trailer_valid
            && self.base64_canonical
            && self.padding_valid
    }
}

/// Decodes one save file: the container, or a save that is already plain
/// JSON (decrypted by an editor, or a console copy), passed through as it is
/// and reported as not encrypted. A container whose length prefix runs past
/// the end of the file is decoded from the bytes there are, with
/// `length_valid` false. `None` when the bytes are neither, or the base64 or
/// AES blocks inside are broken.
pub fn decode(bytes: &[u8]) -> Option<Decoded> {
    if !is_container(bytes) {
        return plain_json(bytes);
    }
    decode_record(bytes)
}

/// Decodes one container and nothing else: no plain JSON, and a length prefix
/// that runs past the end of the bytes is a failure.
pub fn decode_container(bytes: &[u8]) -> Option<Decoded> {
    decode_record(bytes).filter(|decoded| decoded.integrity.length_valid)
}

fn is_container(bytes: &[u8]) -> bool {
    bytes
        .strip_prefix(&HEADER)
        .and_then(|rest| rest.first())
        .is_some_and(|&record| record == OBJECT_STRING)
}

fn decode_record(bytes: &[u8]) -> Option<Decoded> {
    let rest = bytes.strip_prefix(&HEADER)?;
    let (&record, rest) = rest.split_first()?;
    if record != OBJECT_STRING {
        return None;
    }
    let header_valid = rest.get(..4)? == [1, 0, 0, 0];
    let (length, used) = read_7bit_length(rest.get(4..)?)?;
    let body = rest.get(4 + used..)?;
    let text_len = length.min(body.len());
    let text = body.get(..text_len)?;
    let tail = body.get(text_len..).unwrap_or(&[]);
    let length_valid = length == text_len;
    let trailer_valid = length_valid && tail == [MESSAGE_END];
    let (mut data, base64_canonical) = decode_base64(text)?;
    if data.is_empty() || !data.len().is_multiple_of(16) {
        return None;
    }
    KEY.decrypt_ecb(&mut data);
    let padding_valid = strip_pkcs7(&mut data);
    Some(Decoded {
        payload: data,
        encrypted: true,
        integrity: ContainerIntegrity {
            header_valid,
            length_valid,
            trailer_valid,
            base64_canonical,
            padding_valid,
        },
    })
}

fn plain_json(bytes: &[u8]) -> Option<Decoded> {
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let first = text.iter().find(|byte| !byte.is_ascii_whitespace())?;
    (*first == b'{').then(|| Decoded {
        payload: text.to_vec(),
        encrypted: false,
        integrity: ContainerIntegrity::PLAIN,
    })
}

/// The .NET `BinaryWriter` 7-bit length prefix: at most 5 bytes for an i32.
fn read_7bit_length(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut value: u64 = 0;
    for (index, &byte) in bytes.iter().take(5).enumerate() {
        value |= u64::from(byte & 0x7F) << (7 * index);
        if byte & 0x80 == 0 {
            let value = u32::try_from(value).ok()?;
            return Some((usize::try_from(value).ok()?, index + 1));
        }
    }
    None
}

/// Removes PKCS#7 padding in place; on bad padding the data is left whole and
/// `false` comes back.
fn strip_pkcs7(data: &mut Vec<u8>) -> bool {
    let Some(&last) = data.last() else {
        return false;
    };
    let pad = usize::from(last);
    if pad == 0 || pad > 16 || pad > data.len() {
        return false;
    }
    let start = data.len() - pad;
    let valid = data
        .get(start..)
        .is_some_and(|tail| tail.iter().all(|&byte| byte == last));
    if valid {
        data.truncate(start);
    }
    valid
}

/// Standard base64 (RFC 4648 alphabet). Whitespace is skipped; the flag says
/// whether the text was canonical (no whitespace, `=` padding to a multiple
/// of four, nothing after the padding). `None` on any other character.
pub fn decode_base64(text: &[u8]) -> Option<(Vec<u8>, bool)> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut canonical = text.len().is_multiple_of(4);
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    let mut padding = 0usize;
    for &byte in text {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                padding += 1;
                continue;
            }
            b' ' | b'\t' | b'\r' | b'\n' => {
                canonical = false;
                continue;
            }
            _ => return None,
        };
        if padding > 0 {
            // Data after padding.
            canonical = false;
        }
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    if padding > 2 {
        canonical = false;
    }
    Some((out, canonical))
}
