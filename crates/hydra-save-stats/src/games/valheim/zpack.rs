//! Reads Valheim's `ZPackage` encoding: little-endian numbers, .NET
//! `BinaryWriter` strings (7-bit length prefix, UTF-8), `bool` as one byte,
//! and the 1- or 2-byte item counts of newer versions.

use crate::bytes::Reader;

/// Strings longer than this are not names or ids; reading one fails.
const MAX_STRING: usize = 1 << 20;

/// `GetStableHashCode`, the hash Valheim uses for prefab and key names
/// (over UTF-16 code units, two interleaved djb2 sums).
pub fn stable_hash(text: &str) -> i32 {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut first: i32 = 5381;
    let mut second: i32 = 5381;
    let mut index = 0;
    while let Some(&unit) = units.get(index) {
        if unit == 0 {
            break;
        }
        first = (first.wrapping_shl(5).wrapping_add(first)) ^ i32::from(unit);
        match units.get(index + 1) {
            Some(&next) if next != 0 => {
                second = (second.wrapping_shl(5).wrapping_add(second)) ^ i32::from(next);
            }
            _ => break,
        }
        index += 2;
    }
    first.wrapping_add(second.wrapping_mul(1_566_083_941))
}

#[derive(Debug, Clone)]
pub struct Pkg<'a> {
    reader: Reader<'a>,
}

impl<'a> Pkg<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            reader: Reader::new(bytes),
        }
    }

    pub fn at(bytes: &'a [u8], pos: usize) -> Self {
        Self {
            reader: Reader::at(bytes, pos),
        }
    }

    pub fn pos(&self) -> usize {
        self.reader.pos()
    }

    pub fn remaining(&self) -> usize {
        self.reader.remaining()
    }

    pub fn at_end(&self) -> bool {
        self.reader.remaining() == 0
    }

    pub fn skip(&mut self, len: usize) -> Option<()> {
        self.reader.skip(len)
    }

    pub fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        self.reader.take(len)
    }

    pub fn u8(&mut self) -> Option<u8> {
        self.reader.u8()
    }

    pub fn bool(&mut self) -> Option<bool> {
        self.reader.u8().map(|byte| byte != 0)
    }

    pub fn u16(&mut self) -> Option<u16> {
        self.reader.u16()
    }

    pub fn i32(&mut self) -> Option<i32> {
        self.reader.i32()
    }

    pub fn u32(&mut self) -> Option<u32> {
        self.reader.u32()
    }

    pub fn i64(&mut self) -> Option<i64> {
        self.reader.i64()
    }

    pub fn f32(&mut self) -> Option<f32> {
        self.reader.f32()
    }

    pub fn f64(&mut self) -> Option<f64> {
        self.reader.f64()
    }

    /// A list count. Fails when negative or when `count` items of at least
    /// `min_item_bytes` each cannot fit in what is left.
    pub fn count(&mut self, min_item_bytes: usize) -> Option<usize> {
        let count = usize::try_from(self.reader.i32()?).ok()?;
        (count.checked_mul(min_item_bytes.max(1))? <= self.remaining()).then_some(count)
    }

    /// A length-prefixed byte array (`ZPackage.Write(byte[])`).
    pub fn byte_array(&mut self) -> Option<&'a [u8]> {
        let len = usize::try_from(self.reader.i32()?).ok()?;
        self.take(len)
    }

    /// The raw bytes of a 7-bit-length-prefixed string.
    pub fn string_bytes(&mut self) -> Option<&'a [u8]> {
        let mut len: usize = 0;
        let mut shift = 0;
        loop {
            let byte = self.u8()?;
            len |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                break;
            }
            shift += 7;
            if shift > 28 {
                return None;
            }
        }
        if len > MAX_STRING {
            return None;
        }
        self.take(len)
    }

    pub fn string(&mut self) -> Option<String> {
        self.string_bytes()
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
    }

    pub fn skip_string(&mut self) -> Option<()> {
        self.string_bytes().map(|_| ())
    }

    /// `ZPackage.ReadNumItems`: world version 33+ stores counts of 128 and up
    /// in two bytes; before that the count was a .NET `ReadChar` (UTF-8).
    pub fn num_items(&mut self, world_version: u32) -> Option<usize> {
        let first = self.u8()?;
        if world_version >= 33 {
            if first & 0x80 == 0 {
                return Some(usize::from(first));
            }
            let second = self.u8()?;
            return Some((usize::from(first & 0x7f) << 8) | usize::from(second));
        }
        let (extra, mut value) = match first {
            0x00..=0x7f => return Some(usize::from(first)),
            0xc0..=0xdf => (1, u32::from(first & 0x1f)),
            0xe0..=0xef => (2, u32::from(first & 0x0f)),
            0xf0..=0xf7 => (3, u32::from(first & 0x07)),
            _ => return None,
        };
        for _ in 0..extra {
            value = (value << 6) | u32::from(self.u8()? & 0x3f);
        }
        usize::try_from(value).ok()
    }

    /// The compact inventory's item counts: one byte, or two when the high
    /// bit is set.
    pub fn short_count(&mut self) -> Option<usize> {
        let first = self.u8()?;
        if first & 0x80 == 0 {
            return Some(usize::from(first));
        }
        let second = self.u8()?;
        Some((usize::from(first & 0x7f) << 8) | usize::from(second))
    }
}

/// A float32 as the document carries it: non-finite values (a corrupt
/// save) become 0.
pub fn finite(value: f32) -> f64 {
    if value.is_finite() {
        f64::from(value)
    } else {
        0.0
    }
}

/// Keeps game ids and typed names that are short and free of control
/// characters; anything else is left out of the document.
pub fn clean(text: &str, max_chars: usize) -> Option<String> {
    let count = text.chars().count();
    (count > 0 && count <= max_chars && !text.chars().any(char::is_control))
        .then(|| text.to_owned())
}

/// Standard base64 with optional `=` padding (`ZPackage.GetBase64`, which
/// containers used for their inventory before 1.0). Any other byte fails.
pub fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let body = text
        .strip_suffix(b"==")
        .or_else(|| text.strip_suffix(b"="))
        .unwrap_or(text);
    let mut out = Vec::with_capacity(body.len() / 4 * 3 + 3);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for &byte in body {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = ((acc << 6) | u32::from(value)) & 0xff_ffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).ok()?);
        }
    }
    Some(out)
}
