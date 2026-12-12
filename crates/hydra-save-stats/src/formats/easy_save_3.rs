//! Easy Save 3 (`.es3`), the save asset many Unity games use (Moodkie's "Easy Save - The Complete
//! Save Game & Data Serializer System").
//!
//! An encrypted file is a random 16-byte IV followed by AES-128-CBC ciphertext with PKCS#7
//! padding. The key is PBKDF2-HMAC-SHA1(password, salt = IV, 100 iterations, 16 bytes), .NET's
//! `Rfc2898DeriveBytes(password, iv, 100).GetBytes(16)`. The plaintext, or the whole file when it
//! is not encrypted, is ES3's JSON text, optionally gzip-compressed. Each top-level key maps to
//! `{ "__type": "<.NET type>", "value": ... }`; .NET dictionaries become JSON objects in insertion
//! order, which `OrderedMap` keeps. There is no MAC or checksum: a wrong key shows up as bad
//! padding or text that is not JSON.
//!
//! Format facts from the Easy Save 3 documentation (docs.moodkie.com) and from the MIT-licensed
//! readers in github.com/Firetoox/REPO-Save-Editor (`lib/es3.js`) and
//! github.com/rosseto-rafael/repo-save-editor (`src/lib/es3-crypto.ts`); no code copied.

use std::fmt;
use std::marker::PhantomData;

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};

use super::aes::{Aes128Decryptor, strip_pkcs7};
use super::sha1::pbkdf2_hmac_sha1;

const IV_LEN: usize = 16;
/// Easy Save 3's default `Rfc2898DeriveBytes` iteration count.
const KDF_ITERATIONS: u32 = 100;

/// A decoded file: ES3's JSON text and how it was stored.
pub struct Decoded {
    pub text: Vec<u8>,
    pub encrypted: bool,
    pub gzipped: bool,
}

/// Decrypts (when `password` opens it) and unpacks one `.es3` file. Encryption is tried first
/// because a random IV can start with `{` too; a file that does not decrypt to JSON is read as
/// plain text. `max_text` caps the decompressed size.
pub fn decode(file: &[u8], password: Option<&[u8]>, max_text: usize) -> Option<Decoded> {
    if let Some(password) = password
        && let Some(plain) = decrypt(file, password)
        && let Some((text, gzipped)) = unpack(&plain, max_text)
    {
        return Some(Decoded {
            text,
            encrypted: true,
            gzipped,
        });
    }
    let (text, gzipped) = unpack(file, max_text)?;
    Some(Decoded {
        text,
        encrypted: false,
        gzipped,
    })
}

/// AES-128-CBC decryption with the ES3 key derivation; `None` when the size or padding is wrong.
pub fn decrypt(file: &[u8], password: &[u8]) -> Option<Vec<u8>> {
    if file.len() < 2 * IV_LEN || !(file.len() - IV_LEN).is_multiple_of(16) {
        return None;
    }
    let (iv, body) = file.split_first_chunk::<IV_LEN>()?;
    let mut key = [0u8; 16];
    pbkdf2_hmac_sha1(password, iv, KDF_ITERATIONS, &mut key);
    let mut data = body.to_vec();
    Aes128Decryptor::new(&key).decrypt_cbc(iv, &mut data);
    let length = strip_pkcs7(&data)?.len();
    data.truncate(length);
    Some(data)
}

/// Gunzips when the data starts with the gzip magic, then checks that it is JSON object text.
fn unpack(data: &[u8], max_text: usize) -> Option<(Vec<u8>, bool)> {
    let (text, gzipped) = if data.starts_with(&[0x1f, 0x8b]) {
        (gunzip(data, max_text)?, true)
    } else {
        if data.len() > max_text {
            return None;
        }
        (data.to_vec(), false)
    };
    let body = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&text);
    let first = body.iter().find(|byte| !byte.is_ascii_whitespace())?;
    (*first == b'{').then_some((text, gzipped))
}

/// One gzip member (RFC 1952): header, raw deflate data, and the length trailer.
pub fn gunzip(data: &[u8], max_out: usize) -> Option<Vec<u8>> {
    const FHCRC: u8 = 0x02;
    const FEXTRA: u8 = 0x04;
    const FNAME: u8 = 0x08;
    const FCOMMENT: u8 = 0x10;
    let header = data.get(..10)?;
    if header.get(..3)? != [0x1f, 0x8b, 8] {
        return None;
    }
    let flags = *header.get(3)?;
    let mut pos = 10usize;
    if flags & FEXTRA != 0 {
        let length = u16::from_le_bytes(*data.get(pos..)?.first_chunk::<2>()?);
        pos = pos.checked_add(2 + usize::from(length))?;
    }
    for flag in [FNAME, FCOMMENT] {
        if flags & flag != 0 {
            let end = data.get(pos..)?.iter().position(|&byte| byte == 0)?;
            pos = pos.checked_add(end + 1)?;
        }
    }
    if flags & FHCRC != 0 {
        pos = pos.checked_add(2)?;
    }
    let body = data.get(pos..)?;
    let text = miniz_oxide::inflate::decompress_to_vec_with_limit(body, max_out).ok()?;
    // The trailer's ISIZE is the uncompressed length modulo 2^32.
    let trailer = data
        .len()
        .checked_sub(4)
        .and_then(|start| data.get(start..))?;
    let size = u32::from_le_bytes(*trailer.first_chunk::<4>()?);
    (size == text.len() as u32).then_some(text)
}

/// An ES3 entry: the .NET type name and the value.
#[derive(Deserialize)]
pub struct Typed<T> {
    #[serde(rename = "__type", default)]
    pub type_name: Option<String>,
    pub value: T,
}

/// A JSON object read in file order (ES3 writes .NET dictionaries in insertion order).
pub struct OrderedMap<V>(pub Vec<(String, V)>);

impl<V> OrderedMap<V> {
    pub fn get(&self, key: &str) -> Option<&V> {
        self.0
            .iter()
            .find_map(|(name, value)| (name == key).then_some(value))
    }
}

impl<V> Default for OrderedMap<V> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<'de, V: Deserialize<'de>> Deserialize<'de> for OrderedMap<V> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct OrderedVisitor<V>(PhantomData<V>);

        impl<'de, V: Deserialize<'de>> Visitor<'de> for OrderedVisitor<V> {
            type Value = OrderedMap<V>;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry::<String, V>()? {
                    entries.push(entry);
                }
                Ok(OrderedMap(entries))
            }
        }

        deserializer.deserialize_map(OrderedVisitor(PhantomData))
    }
}
