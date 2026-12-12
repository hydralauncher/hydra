//! Capcom RE Engine saves protected with "Mandarin" (Resident Evil Requiem,
//! PRAGMATA, Onimusha: Way of the Sword): the DSSS container, its per-player
//! encryption and the serialized object tree inside.
//!
//! A file as stored:
//!
//! | offset     | content                                                     |
//! |------------|-------------------------------------------------------------|
//! | 0x00       | `DSSS`                                                      |
//! | 0x04       | u32 version (2)                                             |
//! | 0x08       | u32 flavor: 0x10 plain body, 0x18 deflate-wrapped body      |
//! | 0x0C       | u32, not used by the reader                                 |
//! | 0x10       | slices, back to back, up to the footer                      |
//! | len - 0x8C | 0x80 bytes, an RSA-encrypted value the reader never needs   |
//! | len - 0x0C | u64 length of the plain body                                |
//! | len - 0x04 | u32 murmur3_32 (seed 0xFFFFFFFF) of every byte before it    |
//!
//! The body is cut into slices of 1..8 units of 0x4000 bytes. A splitmix64
//! stream seeded with a per-game constant gives the slice sizes; the stream
//! is then shifted by the player's SteamID64, so only the owner's id opens the
//! file. Each slice is a 0x210-byte header XORed with the stream (four
//! ElGamal pairs, then a CityHash64 of the slice's plain bytes at 0x200, then
//! 8 bytes the reader does not use) and
//! the slice data under AES-128-OFB with a key and IV drawn from the stream.
//! The CityHash64 is the only check that needs the key: it tells a wrong id
//! from a right one, and a damaged slice from a good one.
//!
//! The plain body is a list of top-level objects that runs to its end: u32
//! native hash, then a class. A class is u32 field count, u32 type hash
//! (murmur3 of the UTF-8 type name), then its fields. A field is u32 name hash
//! (murmur3 of the UTF-8 field name), i32 type code, the value, then padding
//! to 4. Every alignment counts from the start of the file, not of the body,
//! and fixed-size structs align to their own size even when it is not a
//! power of two (24-byte positions), using the mask `!(size - 1)`.
//!
//! Sources, re-implemented from their facts:
//! - mi5hmash/MandarinJuice (MIT): the header, footer, flavors, slice layout,
//!   the splitmix64 stream, the Requiem seed constant, AES-128-OFB, the
//!   CityHash64 slice check and the deflate wrapper.
//!   <https://github.com/mi5hmash/MandarinJuice>
//! - google/cityhash (MIT): CityHash64 v1.1. <https://github.com/google/cityhash>
//! - FIPS-197: AES-128.
//! - kvasszn/ree-save-editor (GPL-3.0, facts only, no code taken): the type
//!   codes, the alignment rules, the array header and the 0xFFEEFFEE hash
//!   list before class arrays. <https://github.com/kvasszn/ree-save-editor>
//! - Checked on the corpus: the file-relative alignment, the CityHash64 of
//!   every slice (MandarinJuice checks only the first), the ElGamal c1 of
//!   every slice header (g^20 mod p with MandarinJuice's p and g) and the
//!   signature.
//!
//! Games differ in the seed and in how the account shifts the stream.
//! Requiem and PRAGMATA add `!SteamID64` ([`decrypt`], [`recover_account`]).
//! Onimusha adds `!(account id)`, the low 32 bits of the SteamID64 alone
//! (MandarinJuice's "ParseVariant 1"; [`decrypt_account`],
//! [`recover_account_id`]). Checked on MandarinJuice's
//! `encrypted-v1-steam.bin` test vector (made with Onimusha's profile): it
//! decrypts byte for byte to `decrypted.bin`.

use crate::bytes::{u32_le, u64_le};

pub const MAGIC: &[u8; 4] = b"DSSS";
pub const HEADER_LEN: usize = 0x10;
pub const FOOTER_LEN: usize = 0x8C;
pub const FLAVOR_PLAIN: u32 = 0x10;
pub const FLAVOR_DEFLATE: u32 = 0x18;
pub const SIGNATURE_SEED: u32 = 0xFFFF_FFFF;
/// SteamID64 of account id 0 (public universe, individual account).
pub const STEAM_ID64_BASE: u64 = 0x0110_0001_0000_0000;
/// Resident Evil Requiem's stream seed (MandarinJuice's game profile).
pub const SEED_REQUIEM: u64 = 0x61F6_8686_99C1_4DFA;
/// PRAGMATA's stream seed: MandarinJuice's "PRAGMATA v1" profile (flavor
/// 0x10, the SteamID64 shift Requiem uses), the same value in
/// kvasszn/ree-save-editor's `game.rs` and JKamsker/PS5SaveGame-Toolkit's
/// notes. Checked on a public PC save: every slice's CityHash64 matches.
pub const SEED_PRAGMATA: u64 = 0x7DA2_4A9E_1479_F3D7;
/// Onimusha: Way of the Sword's stream seed: MandarinJuice's "Onimusha Way of
/// the Sword v1" profile (flavor 0x10, the account-id shift of
/// [`decrypt_account`]), the same value in Lucasifium/universal-save-editor.
pub const SEED_ONIMUSHA: u64 = 0xA235_A081_8E21_A7A6;

const SLICE_UNIT: usize = 0x4000;
const SLICE_HEADER_LEN: usize = 0x210;
const SLICE_CHECKSUM_AT: usize = 0x200;
/// Far above any real body (the largest seen is under 1 MiB); bounds the
/// slice table and the plain buffer.
const MAX_PLAIN_LEN: u64 = 64 << 20;
/// The deflate wrapper: u64 packed size + 0x10, u32 1, u32 packed size,
/// u64 plain size, then raw deflate.
const DEFLATE_HEADER_LEN: usize = 24;

#[derive(Debug, Clone, Copy)]
pub struct Header {
    pub version: u32,
    pub flavor: u32,
}

/// The fixed header, or `None` when the file is not a DSSS container.
pub fn header(file: &[u8]) -> Option<Header> {
    if file.get(..4)? != MAGIC {
        return None;
    }
    Some(Header {
        version: u32_le(file, 4)?,
        flavor: u32_le(file, 8)?,
    })
}

/// Whether the flavor is one this module decrypts.
pub fn is_mandarin(header: &Header) -> bool {
    header.flavor == FLAVOR_PLAIN || header.flavor == FLAVOR_DEFLATE
}

/// The plain body length the footer declares.
pub fn declared_len(file: &[u8]) -> Option<u64> {
    if file.len() < HEADER_LEN + FOOTER_LEN {
        return None;
    }
    u64_le(file, file.len() - 12)
}

/// Standard 32-bit murmur3 (x86_32).
pub fn murmur3_32(data: &[u8], seed: u32) -> u32 {
    let mut hash = seed;
    let (chunks, tail) = data.as_chunks::<4>();
    for chunk in chunks {
        hash = murmur_round(hash, u32::from_le_bytes(*chunk));
    }
    let mut k = 0u32;
    for (i, byte) in tail.iter().enumerate() {
        k ^= u32::from(*byte) << (8 * i);
    }
    murmur_finish(hash, k, !tail.is_empty(), data.len())
}

const MURMUR_C1: u32 = 0xcc9e_2d51;
const MURMUR_C2: u32 = 0x1b87_3593;

const fn murmur_round(hash: u32, k: u32) -> u32 {
    let k = k
        .wrapping_mul(MURMUR_C1)
        .rotate_left(15)
        .wrapping_mul(MURMUR_C2);
    (hash ^ k)
        .rotate_left(13)
        .wrapping_mul(5)
        .wrapping_add(0xe654_6b64)
}

const fn murmur_finish(mut hash: u32, tail: u32, has_tail: bool, len: usize) -> u32 {
    if has_tail {
        hash ^= tail
            .wrapping_mul(MURMUR_C1)
            .rotate_left(15)
            .wrapping_mul(MURMUR_C2);
    }
    hash ^= len as u32;
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xc2b2_ae35);
    hash ^ (hash >> 16)
}

/// murmur3 of an ASCII name as UTF-8 (`utf16 = false`, field and type names)
/// or as UTF-16LE (`utf16 = true`, the `app.*ID.Hash` enum values), usable in
/// constants.
pub const fn name_hash_const(name: &str, utf16: bool) -> u32 {
    let bytes = name.as_bytes();
    let len = if utf16 { bytes.len() * 2 } else { bytes.len() };
    let mut hash = SIGNATURE_SEED;
    let mut i = 0;
    while i + 4 <= len {
        let k = name_byte(bytes, i, utf16)
            | name_byte(bytes, i + 1, utf16) << 8
            | name_byte(bytes, i + 2, utf16) << 16
            | name_byte(bytes, i + 3, utf16) << 24;
        hash = murmur_round(hash, k);
        i += 4;
    }
    let mut tail = 0u32;
    let mut shift = 0;
    let has_tail = i < len;
    while i < len {
        tail |= name_byte(bytes, i, utf16) << shift;
        shift += 8;
        i += 1;
    }
    murmur_finish(hash, tail, has_tail, len)
}

/// Byte `i` of an ASCII name, or of its UTF-16LE form.
const fn name_byte(bytes: &[u8], i: usize, utf16: bool) -> u32 {
    let index = if utf16 { i / 2 } else { i };
    if (utf16 && i % 2 == 1) || index >= bytes.len() {
        0
    } else {
        bytes[index] as u32
    }
}

/// Field and type name hash.
pub fn name_hash(name: &str) -> u32 {
    murmur3_32(name.as_bytes(), SIGNATURE_SEED)
}

/// Whether the trailing murmur3 matches the rest of the file. Needs no key.
pub fn signature_valid(file: &[u8]) -> bool {
    let Some(split) = file.len().checked_sub(4) else {
        return false;
    };
    let (data, stored) = file.split_at(split);
    u32_le(stored, 0) == Some(murmur3_32(data, SIGNATURE_SEED))
}

/// A store user id as Steam saves it (the 32-bit `userdata` folder name or a
/// SteamID64) turned into the SteamID64 the key derives from.
pub fn steam_id64(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() || text.len() > 20 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value: u64 = text.parse().ok()?;
    if value == 0 {
        None
    } else if value <= u64::from(u32::MAX) {
        Some(STEAM_ID64_BASE | value)
    } else if value >> 32 == STEAM_ID64_BASE >> 32 {
        Some(value)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecryptError {
    /// Not a DSSS file of a Mandarin flavor.
    NotMandarin,
    /// The footer's length does not fit the file, or the slices overrun it.
    Truncated,
    /// The first slice's CityHash64 fails: a different player's id.
    KeyMismatch,
    /// A later slice's CityHash64 fails: the file was changed or damaged.
    SliceChecksum,
    /// The deflate wrapper of flavor 0x18 does not unpack.
    Inflate,
}

#[derive(Debug, Clone)]
pub struct Plain {
    pub body: Vec<u8>,
    /// Slices whose CityHash64 matched (all of them on success).
    pub slices: u32,
    /// Slices whose four ElGamal `c1` values equal g^20 mod p, the value the
    /// game's encoder writes.
    pub elgamal_valid: u32,
    pub deflated: bool,
}

/// Decrypts the file with one player's SteamID64. `stream_seed` is the game's
/// constant ([`SEED_REQUIEM`]).
pub fn decrypt(file: &[u8], stream_seed: u64, steam_id64: u64) -> Result<Plain, DecryptError> {
    let header = header(file).ok_or(DecryptError::NotMandarin)?;
    if !is_mandarin(&header) {
        return Err(DecryptError::NotMandarin);
    }
    let plain_len = declared_len(file).ok_or(DecryptError::Truncated)?;
    if plain_len > MAX_PLAIN_LEN {
        return Err(DecryptError::Truncated);
    }
    let plain_len = plain_len as usize;
    let data = file
        .get(HEADER_LEN..file.len() - FOOTER_LEN)
        .ok_or(DecryptError::Truncated)?;
    // Slices store at least the plain bytes, so a longer claim is a lie;
    // checking first keeps the buffer bounded by the file.
    if plain_len > data.len() {
        return Err(DecryptError::Truncated);
    }

    // The slice table: sizes come first in the stream, one per possible slice.
    let slice_count = plain_len.div_ceil(SLICE_UNIT);
    let mut state = stream_seed;
    let mut sizes = Vec::with_capacity(slice_count);
    for _ in 0..slice_count {
        sizes.push((state & 7) as usize + 1);
        state = splitmix_next(state);
    }
    state = state.wrapping_add(!steam_id64);

    let mut body = Vec::with_capacity(plain_len);
    let mut pos = 0usize;
    let mut verified = 0u32;
    let mut elgamal_valid = 0u32;
    for (index, units) in sizes.into_iter().enumerate() {
        let remaining = plain_len - body.len();
        if remaining == 0 {
            break;
        }
        let stored = units * SLICE_UNIT;
        let slice = pos
            .checked_add(SLICE_HEADER_LEN + stored)
            .and_then(|end| data.get(pos..end))
            .ok_or(DecryptError::Truncated)?;
        let mut key = [0u8; 16];
        let mut iv = [0u8; 16];
        for (k, v) in key.iter_mut().zip(iv.iter_mut()) {
            state = splitmix_next(state);
            *k = state as u8;
            *v = (state >> 8) as u8;
        }
        let mut slice_header = [0u8; SLICE_HEADER_LEN];
        for (out, byte) in slice_header.iter_mut().zip(slice) {
            state = splitmix_next(state);
            *out = byte ^ state as u8;
        }
        let real = stored.min(remaining);
        let start = body.len();
        body.extend_from_slice(
            slice
                .get(SLICE_HEADER_LEN..SLICE_HEADER_LEN + real)
                .unwrap_or(&[]),
        );
        let plain = body.get_mut(start..).unwrap_or_default();
        aes128_ofb(&key, &iv, plain);
        let expected = u64_le(&slice_header, SLICE_CHECKSUM_AT);
        if expected != Some(city_hash64(plain)) {
            return Err(if index == 0 {
                DecryptError::KeyMismatch
            } else {
                DecryptError::SliceChecksum
            });
        }
        verified += 1;
        if slice_header
            .as_chunks::<ELGAMAL_PAIR_LEN>()
            .0
            .iter()
            .all(|pair| pair.get(..ELGAMAL_C1_LEN) == Some(&ELGAMAL_C1[..]))
        {
            elgamal_valid += 1;
        }
        pos += SLICE_HEADER_LEN + stored;
    }
    if body.len() != plain_len {
        return Err(DecryptError::Truncated);
    }
    if header.flavor == FLAVOR_DEFLATE {
        body = inflate(&body).ok_or(DecryptError::Inflate)?;
    }
    Ok(Plain {
        body,
        slices: verified,
        elgamal_valid,
        deflated: header.flavor == FLAVOR_DEFLATE,
    })
}

/// Bytes of known plaintext at the start of the first slice header: it is the
/// four ElGamal pairs, so its first bytes equal [`ELGAMAL_C1`]. The stream's
/// low byte at steps 17..17+N must equal `file[0x10 + j] ^ ELGAMAL_C1[j]`,
/// which rejects almost every wrong id without touching AES or CityHash.
const RECOVER_KNOWN_BYTES: usize = 8;
/// One past the largest Steam account id (ids are 32-bit).
const MAX_ACCOUNT_ID: u64 = 1 << 32;

/// Recovers the SteamID64 that decrypts `file` by trying account ids in
/// `accounts` (each becomes `STEAM_ID64_BASE + acc`). A cheap 8-byte stream
/// check rejects almost every id; a survivor is confirmed with a full
/// [`decrypt`] (every slice's CityHash64), so a hit is never a false positive.
/// Returns the SteamID64 for the caller to use as a decryption input, or
/// `None` if no id in the range works.
///
/// Single-threaded, bounded by the range and the file, no panic; the whole
/// 32-bit space takes minutes. The caller passes low ids first. The returned
/// id is a decryption input only: it must never reach a document, a report
/// or a log.
pub fn recover_account(
    file: &[u8],
    stream_seed: u64,
    accounts: core::ops::Range<u64>,
) -> Option<u64> {
    let (base_state, want) = known_stream_bytes(file, stream_seed)?;
    let start = accounts.start.min(MAX_ACCOUNT_ID);
    let end = accounts.end.min(MAX_ACCOUNT_ID);
    for account in start..end {
        let id = STEAM_ID64_BASE + account;
        if stream_matches(base_state.wrapping_add(!id), &want)
            && decrypt(file, stream_seed, id).is_ok()
        {
            return Some(id);
        }
    }
    None
}

/// Decrypts a file whose stream is shifted by `!(account id)` rather than
/// `!SteamID64` (Onimusha). `account_id` is the low 32 bits of the owner's
/// SteamID64 (the Steam `userdata` folder name); the high word plays no part.
pub fn decrypt_account(
    file: &[u8],
    stream_seed: u64,
    account_id: u32,
) -> Result<Plain, DecryptError> {
    // `!u64::from(id)` is `0xFFFF_FFFF_0000_0000 | !id`, MandarinJuice's
    // "ParseVariant 1" term.
    decrypt(file, stream_seed, u64::from(account_id))
}

/// The length a container made with `stream_seed` has for a plain body of
/// `plain_len` bytes: header, each slice the body needs (its header and all
/// its units, the last one padded), footer. The slice sizes come from the
/// seed alone, so this needs no key; `None` past the size this module reads.
pub fn container_len(stream_seed: u64, plain_len: u64) -> Option<u64> {
    if plain_len > MAX_PLAIN_LEN {
        return None;
    }
    let unit = SLICE_UNIT as u64;
    let mut state = stream_seed;
    let mut covered = 0u64;
    let mut len = (HEADER_LEN + FOOTER_LEN) as u64;
    // At most MAX_PLAIN_LEN / SLICE_UNIT rounds: each covers a unit or more.
    while covered < plain_len {
        let units = (state & 7) + 1;
        state = splitmix_next(state);
        len += SLICE_HEADER_LEN as u64 + units * unit;
        covered += units * unit;
    }
    Some(len)
}

/// [`recover_account`] for files [`decrypt_account`] opens (Onimusha): tries
/// the account ids in `accounts` themselves, each as `!(account id)`, with the
/// same 8-byte stream check, and confirms a survivor with a full
/// [`decrypt_account`], so a hit is never a false positive. Returns the 32-bit
/// account id, or `None` if no id in the range works.
///
/// Single-threaded, bounded by the range and the file, no panic; the whole
/// 32-bit space takes minutes. The caller passes low ids first. The returned
/// id is a decryption input only: it must never reach a document, a report
/// or a log.
pub fn recover_account_id(
    file: &[u8],
    stream_seed: u64,
    accounts: core::ops::Range<u64>,
) -> Option<u32> {
    let (base_state, want) = known_stream_bytes(file, stream_seed)?;
    let start = accounts.start.min(MAX_ACCOUNT_ID);
    let end = accounts.end.min(MAX_ACCOUNT_ID);
    for account in start..end {
        if !stream_matches(base_state.wrapping_add(!account), &want) {
            continue;
        }
        let Ok(id) = u32::try_from(account) else {
            continue;
        };
        if decrypt_account(file, stream_seed, id).is_ok() {
            return Some(id);
        }
    }
    None
}

/// A fingerprint of the key `file` is encrypted with, read without the key:
/// the stream state the body's size gives, mixed with the stream bytes the
/// first slice header's known plaintext reveals. Two files share it when
/// they have the same slice count and the same key (bar a 2^-64
/// coincidence), and the account searches ([`recover_account`],
/// [`recover_account_id`]) then end the same way for both. A caller can
/// remember the fingerprint of a file a whole-space search failed on (an
/// Epic copy, whose key is no Steam account) and skip that search next time.
/// Like an account id it can be searched back to its owner's account: keep
/// it local, never log or send it.
pub fn key_fingerprint(file: &[u8], stream_seed: u64) -> Option<u64> {
    let (base_state, want) = known_stream_bytes(file, stream_seed)?;
    Some(splitmix_next(base_state ^ u64::from_le_bytes(want)))
}

/// The stream state after the slice-size steps (before the account shift)
/// and the low stream bytes the first slice header's known plaintext gives
/// (see [`RECOVER_KNOWN_BYTES`]). `None` when the file is not a Mandarin
/// container with a body.
fn known_stream_bytes(file: &[u8], stream_seed: u64) -> Option<(u64, [u8; RECOVER_KNOWN_BYTES])> {
    let header = header(file)?;
    if !is_mandarin(&header) {
        return None;
    }
    let plain_len = declared_len(file)?;
    if plain_len == 0 || plain_len > MAX_PLAIN_LEN {
        return None;
    }
    let slice_count = (plain_len as usize).div_ceil(SLICE_UNIT);
    let mut base_state = stream_seed;
    for _ in 0..slice_count {
        base_state = splitmix_next(base_state);
    }
    let cipher = file.get(HEADER_LEN..HEADER_LEN + RECOVER_KNOWN_BYTES)?;
    let mut want = [0u8; RECOVER_KNOWN_BYTES];
    for (slot, (byte, key)) in want.iter_mut().zip(cipher.iter().zip(&ELGAMAL_C1)) {
        *slot = byte ^ key;
    }
    Some((base_state, want))
}

/// Whether the stream started at `state` (already shifted by the account)
/// has the low bytes `want` at steps 17 and on: 16 steps make the first
/// slice's key and IV, then one step per header byte.
#[inline]
fn stream_matches(mut state: u64, want: &[u8; RECOVER_KNOWN_BYTES]) -> bool {
    for _ in 0..17 {
        state = splitmix_next(state);
    }
    let Some((first, rest)) = want.split_first() else {
        return false;
    };
    if state as u8 != *first {
        return false;
    }
    rest.iter().all(|byte| {
        state = splitmix_next(state);
        state as u8 == *byte
    })
}

fn inflate(wrapped: &[u8]) -> Option<Vec<u8>> {
    let packed = u32_le(wrapped, 12)? as usize;
    let plain = u64_le(wrapped, 16)?;
    if plain > MAX_PLAIN_LEN {
        return None;
    }
    let stream = wrapped.get(DEFLATE_HEADER_LEN..DEFLATE_HEADER_LEN.checked_add(packed)?)?;
    let out = miniz_oxide::inflate::decompress_to_vec_with_limit(stream, plain as usize).ok()?;
    (out.len() as u64 == plain).then_some(out)
}

/// One splitmix64 step where the output replaces the state, as Mandarin does.
#[inline]
const fn splitmix_next(state: u64) -> u64 {
    let mut z = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

// -------------------------------------------------------- ElGamal header --

/// A slice header opens with four ElGamal pairs (64-byte c1, 64-byte c2,
/// little-endian). The encoder always uses k = 20, so every c1 is g^20 mod p.
const ELGAMAL_PAIR_LEN: usize = 128;
const ELGAMAL_C1_LEN: usize = 64;
/// p and g of MandarinJuice's game profile ("PrivateKey1" and
/// "PrivateKey3"), as little-endian 64-bit limbs.
const ELGAMAL_P: [u64; 4] = [
    0x25b7_a072_b96f_3bf3,
    0x82e1_2918_395c_e415,
    0x44d3_640a_dc9b_8aad,
    0x1737_86ab_10c8_794d,
];
const ELGAMAL_G: [u64; 4] = [
    0xc568_cefc_4a54_6fe6,
    0x8575_277b_a0b9_07ef,
    0x31e8_7613_b61d_4a34,
    0x15f7_445f_bd9f_3bf7,
];
const ELGAMAL_K: u32 = 20;

/// g^20 mod p as 64 little-endian bytes, computed at compile time.
const ELGAMAL_C1: [u8; ELGAMAL_C1_LEN] = {
    let value = mod_pow(ELGAMAL_G, ELGAMAL_K, ELGAMAL_P);
    let mut bytes = [0u8; ELGAMAL_C1_LEN];
    let mut i = 0;
    while i < 32 {
        bytes[i] = (value[i / 8] >> (8 * (i % 8))) as u8;
        i += 1;
    }
    bytes
};

const fn ge256(a: [u64; 4], b: [u64; 4]) -> bool {
    let mut i = 4;
    while i > 0 {
        i -= 1;
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

/// (a + b) mod m for a, b < m < 2^255 (the sum cannot overflow 256 bits).
const fn add_mod(a: [u64; 4], b: [u64; 4], m: [u64; 4]) -> [u64; 4] {
    let mut sum = [0u64; 4];
    let mut carry = 0u64;
    let mut i = 0;
    while i < 4 {
        let (s1, c1) = a[i].overflowing_add(b[i]);
        let (s2, c2) = s1.overflowing_add(carry);
        sum[i] = s2;
        carry = (c1 as u64) + (c2 as u64);
        i += 1;
    }
    if ge256(sum, m) {
        let mut borrow = 0u64;
        let mut j = 0;
        while j < 4 {
            let (d1, b1) = sum[j].overflowing_sub(m[j]);
            let (d2, b2) = d1.overflowing_sub(borrow);
            sum[j] = d2;
            borrow = (b1 as u64) + (b2 as u64);
            j += 1;
        }
    }
    sum
}

/// (a * b) mod m by double-and-add over the bits of b.
const fn mul_mod(a: [u64; 4], b: [u64; 4], m: [u64; 4]) -> [u64; 4] {
    let mut result = [0u64; 4];
    let mut bit = 256;
    while bit > 0 {
        bit -= 1;
        result = add_mod(result, result, m);
        if (b[bit / 64] >> (bit % 64)) & 1 == 1 {
            result = add_mod(result, a, m);
        }
    }
    result
}

const fn mod_pow(base: [u64; 4], exponent: u32, m: [u64; 4]) -> [u64; 4] {
    let mut result = [1u64, 0, 0, 0];
    let mut bit = 32;
    while bit > 0 {
        bit -= 1;
        result = mul_mod(result, result, m);
        if (exponent >> bit) & 1 == 1 {
            result = mul_mod(result, base, m);
        }
    }
    result
}

// ---------------------------------------------------------------- AES-128 --

const fn xtime(byte: u8) -> u8 {
    (byte << 1) ^ if byte & 0x80 != 0 { 0x1B } else { 0 }
}

const fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut product = 0u8;
    while b != 0 {
        if b & 1 != 0 {
            product ^= a;
        }
        a = xtime(a);
        b >>= 1;
    }
    product
}

/// The AES S-box, built from its definition (inverse in GF(2^8), then the
/// affine map) instead of a pasted table.
const SBOX: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let x = i as u8;
        // x^254 is the multiplicative inverse (0 stays 0).
        let mut inverse = 1u8;
        let mut base = x;
        let mut exponent = 254u32;
        while exponent > 0 {
            if exponent & 1 == 1 {
                inverse = gf_mul(inverse, base);
            }
            base = gf_mul(base, base);
            exponent >>= 1;
        }
        table[i] = inverse
            ^ inverse.rotate_left(1)
            ^ inverse.rotate_left(2)
            ^ inverse.rotate_left(3)
            ^ inverse.rotate_left(4)
            ^ 0x63;
        i += 1;
    }
    table
};

fn sub(byte: u8) -> u8 {
    SBOX[usize::from(byte)]
}

/// The 11 round keys of AES-128.
fn expand_key(key: &[u8; 16]) -> [[u8; 16]; 11] {
    let mut words = [[0u8; 4]; 44];
    for (word, chunk) in words.iter_mut().zip(key.as_chunks::<4>().0) {
        *word = *chunk;
    }
    let mut rcon = 1u8;
    for i in 4..44 {
        let mut temp = words[i - 1];
        if i % 4 == 0 {
            temp = [
                sub(temp[1]) ^ rcon,
                sub(temp[2]),
                sub(temp[3]),
                sub(temp[0]),
            ];
            rcon = xtime(rcon);
        }
        let previous = words[i - 4];
        words[i] = [
            previous[0] ^ temp[0],
            previous[1] ^ temp[1],
            previous[2] ^ temp[2],
            previous[3] ^ temp[3],
        ];
    }
    let mut rounds = [[0u8; 16]; 11];
    for (round, group) in rounds.iter_mut().zip(words.as_chunks::<4>().0) {
        for (out, byte) in round.iter_mut().zip(group.iter().flatten()) {
            *out = *byte;
        }
    }
    rounds
}

fn encrypt_block(rounds: &[[u8; 16]; 11], block: &mut [u8; 16]) {
    xor_into(block, &rounds[0]);
    for (round, key) in rounds.iter().enumerate().skip(1) {
        // SubBytes and ShiftRows: byte (column c, row r) comes from column c + r.
        let mut shifted = [0u8; 16];
        for (i, out) in shifted.iter_mut().enumerate() {
            let (column, row) = (i / 4, i % 4);
            *out = sub(block[((column + row) % 4) * 4 + row]);
        }
        if round < 10 {
            for column in shifted.as_chunks_mut::<4>().0 {
                let [a0, a1, a2, a3] = *column;
                let all = a0 ^ a1 ^ a2 ^ a3;
                column[0] ^= all ^ xtime(a0 ^ a1);
                column[1] ^= all ^ xtime(a1 ^ a2);
                column[2] ^= all ^ xtime(a2 ^ a3);
                column[3] ^= all ^ xtime(a3 ^ a0);
            }
        }
        *block = shifted;
        xor_into(block, key);
    }
}

fn xor_into(block: &mut [u8; 16], key: &[u8; 16]) {
    for (byte, k) in block.iter_mut().zip(key) {
        *byte ^= k;
    }
}

/// AES-128 in OFB mode, in place (the same call encrypts and decrypts).
fn aes128_ofb(key: &[u8; 16], iv: &[u8; 16], data: &mut [u8]) {
    let rounds = expand_key(key);
    let mut stream = *iv;
    for chunk in data.chunks_mut(16) {
        encrypt_block(&rounds, &mut stream);
        for (byte, k) in chunk.iter_mut().zip(stream) {
            *byte ^= k;
        }
    }
}

// ------------------------------------------------------------ CityHash64 --

const K0: u64 = 0xc3a5_c85c_97cb_3127;
const K1: u64 = 0xb492_b66f_be98_f273;
const K2: u64 = 0x9ae1_6a3b_2f90_404f;
const K_MUL: u64 = 0x9ddf_ea08_eb38_2d69;

/// Every caller reads inside the slice by construction; 0 keeps a bug from
/// becoming a panic.
fn fetch64(s: &[u8], at: usize) -> u64 {
    u64_le(s, at).unwrap_or(0)
}

fn fetch32(s: &[u8], at: usize) -> u64 {
    u64::from(u32_le(s, at).unwrap_or(0))
}

fn shift_mix(v: u64) -> u64 {
    v ^ (v >> 47)
}

fn hash_len16(u: u64, v: u64, mul: u64) -> u64 {
    let mut a = (u ^ v).wrapping_mul(mul);
    a ^= a >> 47;
    let mut b = (v ^ a).wrapping_mul(mul);
    b ^= b >> 47;
    b.wrapping_mul(mul)
}

fn hash_len0to16(s: &[u8]) -> u64 {
    let len = s.len();
    let n = len as u64;
    if len >= 8 {
        let mul = K2.wrapping_add(n * 2);
        let a = fetch64(s, 0).wrapping_add(K2);
        let b = fetch64(s, len - 8);
        let c = b.rotate_right(37).wrapping_mul(mul).wrapping_add(a);
        let d = a.rotate_right(25).wrapping_add(b).wrapping_mul(mul);
        return hash_len16(c, d, mul);
    }
    if len >= 4 {
        let mul = K2.wrapping_add(n * 2);
        let a = fetch32(s, 0);
        return hash_len16(n.wrapping_add(a << 3), fetch32(s, len - 4), mul);
    }
    match (s.first(), s.get(len >> 1), s.last()) {
        (Some(&a), Some(&b), Some(&c)) => {
            let y = u32::from(a).wrapping_add(u32::from(b) << 8);
            let z = (len as u32).wrapping_add(u32::from(c) << 2);
            shift_mix(u64::from(y).wrapping_mul(K2) ^ u64::from(z).wrapping_mul(K0))
                .wrapping_mul(K2)
        }
        _ => K2,
    }
}

fn hash_len17to32(s: &[u8]) -> u64 {
    let len = s.len();
    let mul = K2.wrapping_add(len as u64 * 2);
    let a = fetch64(s, 0).wrapping_mul(K1);
    let b = fetch64(s, 8);
    let c = fetch64(s, len - 8).wrapping_mul(mul);
    let d = fetch64(s, len - 16).wrapping_mul(K2);
    hash_len16(
        a.wrapping_add(b)
            .rotate_right(43)
            .wrapping_add(c.rotate_right(30))
            .wrapping_add(d),
        a.wrapping_add(b.wrapping_add(K2).rotate_right(18))
            .wrapping_add(c),
        mul,
    )
}

fn hash_len33to64(s: &[u8]) -> u64 {
    let len = s.len();
    let mul = K2.wrapping_add(len as u64 * 2);
    let a = fetch64(s, 0).wrapping_mul(K2);
    let b = fetch64(s, 8);
    let c = fetch64(s, len - 24);
    let d = fetch64(s, len - 32);
    let e = fetch64(s, 16).wrapping_mul(K2);
    let f = fetch64(s, 24).wrapping_mul(9);
    let g = fetch64(s, len - 8);
    let h = fetch64(s, len - 16).wrapping_mul(mul);
    let u = a
        .wrapping_add(g)
        .rotate_right(43)
        .wrapping_add(b.rotate_right(30).wrapping_add(c).wrapping_mul(9));
    let v = (a.wrapping_add(g) ^ d).wrapping_add(f).wrapping_add(1);
    let w = u
        .wrapping_add(v)
        .wrapping_mul(mul)
        .swap_bytes()
        .wrapping_add(h);
    let x = e.wrapping_add(f).rotate_right(42).wrapping_add(c);
    let y = v
        .wrapping_add(w)
        .wrapping_mul(mul)
        .swap_bytes()
        .wrapping_add(g)
        .wrapping_mul(mul);
    let z = e.wrapping_add(f).wrapping_add(c);
    let a = x
        .wrapping_add(z)
        .wrapping_mul(mul)
        .wrapping_add(y)
        .swap_bytes()
        .wrapping_add(b);
    let b = shift_mix(
        z.wrapping_add(a)
            .wrapping_mul(mul)
            .wrapping_add(d)
            .wrapping_add(h),
    )
    .wrapping_mul(mul);
    b.wrapping_add(x)
}

fn weak_hash32(s: &[u8], at: usize, mut a: u64, mut b: u64) -> (u64, u64) {
    let w = fetch64(s, at);
    let x = fetch64(s, at + 8);
    let y = fetch64(s, at + 16);
    let z = fetch64(s, at + 24);
    a = a.wrapping_add(w);
    b = b.wrapping_add(a).wrapping_add(z).rotate_right(21);
    let c = a;
    a = a.wrapping_add(x).wrapping_add(y);
    b = b.wrapping_add(a.rotate_right(44));
    (a.wrapping_add(z), b.wrapping_add(c))
}

/// CityHash64 v1.1.
pub fn city_hash64(s: &[u8]) -> u64 {
    let len = s.len();
    if len <= 16 {
        return hash_len0to16(s);
    }
    if len <= 32 {
        return hash_len17to32(s);
    }
    if len <= 64 {
        return hash_len33to64(s);
    }
    let n = len as u64;
    let mut x = fetch64(s, len - 40);
    let mut y = fetch64(s, len - 16).wrapping_add(fetch64(s, len - 56));
    let mut z = hash_len16(
        fetch64(s, len - 48).wrapping_add(n),
        fetch64(s, len - 24),
        K_MUL,
    );
    let mut v = weak_hash32(s, len - 64, n, z);
    let mut w = weak_hash32(s, len - 32, y.wrapping_add(K1), x);
    x = x.wrapping_mul(K1).wrapping_add(fetch64(s, 0));
    let mut at = 0usize;
    let mut left = (len - 1) & !63;
    while left > 0 {
        x = x
            .wrapping_add(y)
            .wrapping_add(v.0)
            .wrapping_add(fetch64(s, at + 8))
            .rotate_right(37)
            .wrapping_mul(K1);
        y = y
            .wrapping_add(v.1)
            .wrapping_add(fetch64(s, at + 48))
            .rotate_right(42)
            .wrapping_mul(K1);
        x ^= w.1;
        y = y.wrapping_add(v.0).wrapping_add(fetch64(s, at + 40));
        z = z.wrapping_add(w.0).rotate_right(33).wrapping_mul(K1);
        v = weak_hash32(s, at, v.1.wrapping_mul(K1), x.wrapping_add(w.0));
        w = weak_hash32(
            s,
            at + 32,
            z.wrapping_add(w.1),
            y.wrapping_add(fetch64(s, at + 16)),
        );
        std::mem::swap(&mut z, &mut x);
        at += 64;
        left -= 64;
    }
    hash_len16(
        hash_len16(v.0, w.0, K_MUL)
            .wrapping_add(shift_mix(y).wrapping_mul(K1))
            .wrapping_add(z),
        hash_len16(v.1, w.1, K_MUL).wrapping_add(x),
        K_MUL,
    )
}

// ----------------------------------------------------------- object tree --

/// One value of the object tree.
#[derive(Debug, Clone)]
pub enum Value {
    Bool(bool),
    /// Signed integers and enums.
    Int(i64),
    /// Unsigned integers and characters.
    UInt(u64),
    Float(f64),
    String(String),
    /// Fixed-size structs the tree does not describe (vectors, GUIDs,
    /// nullables).
    Bytes(Vec<u8>),
    Class(Class),
    Array(Vec<Value>),
}

#[derive(Debug, Clone)]
pub struct Field {
    pub hash: u32,
    pub value: Value,
}

#[derive(Debug, Clone)]
pub struct Class {
    /// murmur3 of the type name; 0 for an empty (null) slot.
    pub hash: u32,
    pub fields: Vec<Field>,
}

/// A top-level object of the body.
#[derive(Debug, Clone)]
pub struct Object {
    pub native_hash: u32,
    pub class: Class,
}

impl Class {
    pub fn is(&self, type_name: &str) -> bool {
        self.hash == name_hash(type_name)
    }

    pub fn field(&self, hash: u32) -> Option<&Value> {
        self.fields
            .iter()
            .find(|f| f.hash == hash)
            .map(|f| &f.value)
    }

    /// The field with this name.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.field(name_hash(name))
    }

    pub fn class(&self, name: &str) -> Option<&Class> {
        self.get(name)?.as_class()
    }

    pub fn array(&self, name: &str) -> Option<&[Value]> {
        self.get(name)?.as_array()
    }

    /// The classes of an array field (null slots skipped).
    pub fn classes(&self, name: &str) -> impl Iterator<Item = &Class> {
        self.array(name)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_class)
    }

    pub fn int(&self, name: &str) -> Option<i64> {
        self.get(name)?.as_i64()
    }

    pub fn uint(&self, name: &str) -> Option<u64> {
        self.get(name)?.as_u64()
    }

    pub fn float(&self, name: &str) -> Option<f64> {
        self.get(name)?.as_f64()
    }

    pub fn bool(&self, name: &str) -> Option<bool> {
        self.get(name)?.as_bool()
    }

    pub fn string(&self, name: &str) -> Option<&str> {
        self.get(name)?.as_str()
    }

    pub fn bytes(&self, name: &str) -> Option<&[u8]> {
        self.get(name)?.as_bytes()
    }
}

impl Value {
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(v) => Some(*v),
            Value::UInt(v) => i64::try_from(*v).ok(),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Value::UInt(v) => Some(*v),
            Value::Int(v) => u64::try_from(*v).ok(),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Float(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Bytes(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_class(&self) -> Option<&Class> {
        match self {
            Value::Class(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(v) => Some(v),
            _ => None,
        }
    }
}

/// Parses a plain body into its top-level objects. `base` is the body's
/// offset in the file (alignment counts from the file start; 0x10 for
/// Mandarin files). `None` when the tree is malformed or does not end
/// exactly at the end of the body.
pub fn parse_objects(body: &[u8], base: usize) -> Option<Vec<Object>> {
    parse_body(body, base, false)
}

/// [`parse_objects`] for bodies that carry pictures (Onimusha's slot
/// thumbnails, most of its 3 MB body): every array of 1-byte integers (u8 or
/// s8) comes back as one [`Value::Bytes`] holding its raw bytes and costs one
/// value of the budget, instead of one value per byte. Everything else reads
/// as in [`parse_objects`].
pub fn parse_objects_packed(body: &[u8], base: usize) -> Option<Vec<Object>> {
    parse_body(body, base, true)
}

fn parse_body(body: &[u8], base: usize, pack_bytes: bool) -> Option<Vec<Object>> {
    let mut parser = Parser {
        data: body,
        pos: 0,
        base,
        budget: body.len().min(MAX_VALUES),
        pack_bytes,
    };
    let mut objects = Vec::new();
    while parser.pos + 8 <= body.len() {
        let native_hash = parser.u32()?;
        let class = parser.class(0)?;
        objects.push(Object { native_hash, class });
    }
    (parser.pos == body.len()).then_some(objects)
}

/// Deeper than any real save (9 levels in Requiem); keeps hostile input off
/// the stack.
const MAX_DEPTH: usize = 32;
const TYPE_ARRAY: i32 = -1;
const TYPE_BOOL: i32 = 2;
const TYPE_S8: i32 = 3;
const TYPE_U8: i32 = 4;
const TYPE_STRING: i32 = 15;
const TYPE_STRUCT: i32 = 16;
const TYPE_CLASS: i32 = 17;
/// Marks the hash list some class arrays carry before their items.
const CLASS_HASH_LIST: u32 = 0xFFEE_FFEE;
/// Largest fixed-size struct accepted (real ones are at most 32 bytes).
const MAX_STRUCT: usize = 4096;
/// Values one body may hold. A real 600 KiB slot has about 35,000; the cap
/// keeps a hostile body of 1-byte array items from costing gigabytes.
const MAX_VALUES: usize = 2_000_000;

struct Parser<'a> {
    data: &'a [u8],
    pos: usize,
    base: usize,
    /// Values left before the parse gives up.
    budget: usize,
    /// Arrays of 1-byte integers read as one `Value::Bytes`.
    pack_bytes: bool,
}

impl Parser<'_> {
    fn spend(&mut self) -> Option<()> {
        self.budget = self.budget.checked_sub(1)?;
        Some(())
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    /// The game's alignment: `(at + to - 1) & !(to - 1)` in file offsets. For
    /// sizes that are not powers of two the mask clears a few low bits; the
    /// result is still never before `at`.
    fn align(&mut self, to: usize) -> Option<()> {
        if to <= 1 {
            return Some(());
        }
        let at = self.pos.checked_add(self.base)?;
        let aligned = (at.checked_add(to - 1)? & !(to - 1)).checked_sub(self.base)?;
        if aligned < self.pos || aligned > self.data.len() {
            return None;
        }
        self.pos = aligned;
        Some(())
    }

    fn take(&mut self, len: usize) -> Option<&[u8]> {
        let end = self.pos.checked_add(len)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(bytes)
    }

    fn u32(&mut self) -> Option<u32> {
        let v = u32_le(self.data, self.pos)?;
        self.pos += 4;
        Some(v)
    }

    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }

    fn class(&mut self, depth: usize) -> Option<Class> {
        if depth > MAX_DEPTH {
            return None;
        }
        let count = self.u32()? as usize;
        let hash = self.u32()?;
        // Every field takes at least 8 bytes, which bounds the allocation.
        if count > self.remaining() / 8 {
            return None;
        }
        let mut fields = Vec::with_capacity(count);
        self.spend()?;
        for _ in 0..count {
            self.spend()?;
            let field_hash = self.u32()?;
            let kind = self.i32()?;
            let value = self.value(kind, depth)?;
            self.align(4)?;
            fields.push(Field {
                hash: field_hash,
                value,
            });
        }
        Some(Class { hash, fields })
    }

    fn value(&mut self, kind: i32, depth: usize) -> Option<Value> {
        match kind {
            TYPE_ARRAY => self.array(depth),
            TYPE_CLASS => self.class(depth + 1).map(Value::Class),
            TYPE_STRING => self.string().map(Value::String),
            _ => {
                self.align(4)?;
                let size = self.u32()? as usize;
                self.sized(kind, size)
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        self.align(4)?;
        let chars = self.u32()? as usize;
        let bytes = self.take(chars.checked_mul(2)?)?;
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let text = String::from_utf16_lossy(&units);
        Some(text.trim_end_matches('\0').to_owned())
    }

    fn array(&mut self, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.align(4)?;
        let member_kind = self.i32()?;
        let member_size = self.u32()? as usize;
        let len = self.u32()? as usize;
        let of_classes = self.i32()? == 1;
        let min_item = if of_classes {
            8
        } else if member_kind == TYPE_STRING {
            4
        } else {
            member_size
        };
        if min_item == 0 || len > self.remaining() / min_item {
            return None;
        }
        if self.pack_bytes
            && !of_classes
            && member_size == 1
            && matches!(member_kind, TYPE_S8 | TYPE_U8)
        {
            // 1-byte items need no alignment, so they lie back to back.
            self.spend()?;
            let bytes = self.take(len)?.to_vec();
            self.align(4)?;
            return Some(Value::Bytes(bytes));
        }
        if of_classes && u32_le(self.data, self.pos) == Some(CLASS_HASH_LIST) {
            self.take(len.checked_mul(4)?.checked_add(4)?)?;
        }
        let mut items = Vec::with_capacity(len.min(self.budget));
        for _ in 0..len {
            self.spend()?;
            let item = if of_classes {
                Value::Class(self.class(depth + 1)?)
            } else if member_kind == TYPE_STRING {
                Value::String(self.string()?)
            } else if member_kind == TYPE_CLASS || member_kind == TYPE_ARRAY {
                return None;
            } else {
                self.sized(member_kind, member_size)?
            };
            items.push(item);
        }
        self.align(4)?;
        Some(Value::Array(items))
    }

    /// A fixed-size value, aligned to its own size.
    fn sized(&mut self, kind: i32, size: usize) -> Option<Value> {
        if size == 0 || size > MAX_STRUCT {
            return None;
        }
        self.align(size)?;
        let bytes = self.take(size)?;
        if kind == TYPE_STRUCT {
            return Some(Value::Bytes(bytes.to_vec()));
        }
        if !matches!(size, 1 | 2 | 4 | 8) {
            return None;
        }
        let mut raw = [0u8; 8];
        if let Some(dst) = raw.get_mut(..size) {
            dst.copy_from_slice(bytes);
        }
        let unsigned = u64::from_le_bytes(raw);
        // Sign-extend from the stored width.
        let signed = if size < 8 {
            let shift = 64 - 8 * size as u32;
            ((unsigned << shift) as i64) >> shift
        } else {
            unsigned as i64
        };
        let value = match (kind, size) {
            (TYPE_BOOL, 1) => Value::Bool(unsigned != 0),
            // Enums and signed integers.
            (1 | 3 | 5 | 7 | 9, _) => Value::Int(signed),
            // Unsigned integers and characters.
            (4 | 6 | 8 | 10 | 13 | 14, _) => Value::UInt(unsigned),
            (11, 4) => Value::Float(f64::from(f32::from_bits(unsigned as u32))),
            (12, 8) => Value::Float(f64::from_bits(unsigned)),
            _ => return None,
        };
        Some(value)
    }
}
