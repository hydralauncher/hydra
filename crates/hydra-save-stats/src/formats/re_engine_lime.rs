//! Capcom RE Engine "Lime" saves: the DSSS container RE4 (2023) and later RE
//! Engine games write, encrypted with a key bound to the player's account.
//!
//! A file as stored:
//!
//! | offset        | content                                                  |
//! |---------------|----------------------------------------------------------|
//! | 0x00          | `DSSS`, u32 version (2), u32 flags (0x10), u32 unused     |
//! | 0x10          | segments of 0x1220 bytes, see below                      |
//! | end - 0x8C    | 0x80 random bytes, i64 plain length, u32 murmur3          |
//!
//! A segment holds 4 key banks of 0x80 bytes (a 64-byte header, then a 64-byte
//! key fragment, both little-endian integers), 0x1000 bytes of AES-128-OFB
//! data and the SHA3-256 of that segment's plain data. The murmur3 (x86_32,
//! seed 0xFFFFFFFF) covers every byte before it.
//!
//! Each fragment is `x * r` where `r` is a per-bank random number and `x` is
//! `H ^ !account_id mod P`, `H` a fixed public value and `P` a fixed prime.
//! The low 64 bits of `r` from banks 0-3 are the AES key (banks 0-1) and IV
//! (banks 2-3). So `x` can come from the player's own account id (the Steam
//! `userdata` folder name), or as the greatest common divisor of all the
//! file's fragments, which needs no id at all. A candidate `x` is accepted
//! only when the SHA3-256 of the decrypted segment matches. The account id
//! is a decryption input only: nothing here returns it or anything that
//! would reveal it.
//!
//! Sources, re-implemented from their facts (no code copied):
//! - mi5hmash/LimebrellaSharp (MIT): the container layout, the key bank
//!   scheme, the constants `P`, `H`'s base and exponent, AES-OFB and the
//!   SHA3-256 segment digest. <https://github.com/mi5hmash/LimebrellaSharp>
//! - The greatest-common-divisor route is our own observation, checked on
//!   every file of the RE4 corpus.
//! - AES (FIPS-197), SHA3 (FIPS-202) and murmur3 are public standards.

use crate::bytes::{u32_le, u64_le};

pub const MAGIC: &[u8; 4] = b"DSSS";
pub const VERSION: u32 = 2;
pub const FLAGS_LIME: u32 = 0x10;
const HEADER_LEN: usize = 0x10;
const BANKS: usize = 4;
const BANK_LEN: usize = 0x80;
const FRAGMENT_AT: usize = 0x40;
const DATA_LEN: usize = 0x1000;
const DIGEST_LEN: usize = 0x20;
const SEGMENT_LEN: usize = BANKS * BANK_LEN + DATA_LEN + DIGEST_LEN;
const FOOTER_LEN: usize = 0x80 + 8 + 4;
pub const SIGNATURE_SEED: u32 = 0xFFFF_FFFF;
/// SteamID64 of account id 0; a larger value is a SteamID64.
const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;

/// `P` and `H`'s base as little-endian bytes (LimebrellaSharp's constants).
const PRIME: [u8; 32] = [
    0xf3, 0x3b, 0x6f, 0xb9, 0x72, 0xa0, 0xb7, 0x25, 0x15, 0xe4, 0x5c, 0x39, 0x18, 0x29, 0xe1, 0x82,
    0xad, 0x8a, 0x9b, 0xdc, 0x0a, 0x64, 0xd3, 0x44, 0x4d, 0x79, 0xc8, 0x10, 0xab, 0x86, 0x37, 0x17,
];
const GENERATOR: [u8; 32] = [
    0xe6, 0x6f, 0x54, 0x4a, 0xfc, 0xce, 0x68, 0xc5, 0xef, 0x07, 0xb9, 0xa0, 0x7b, 0x27, 0x75, 0x85,
    0x34, 0x4a, 0x1d, 0xb6, 0x13, 0x76, 0xe8, 0x31, 0xf7, 0x3b, 0x9f, 0xbd, 0x5f, 0x44, 0xf7, 0x15,
];
/// `H = GENERATOR ^ 0x14 mod P`.
const GENERATOR_EXPONENT: u64 = 0x14;

/// The file starts with the Lime header: `DSSS`, version 2, flags 0x10.
pub fn is_lime(file: &[u8]) -> bool {
    file.get(..4) == Some(MAGIC.as_slice())
        && u32_le(file, 4) == Some(VERSION)
        && u32_le(file, 8) == Some(FLAGS_LIME)
}

/// Standard 32-bit murmur3 (x86_32).
pub fn murmur3_32(data: &[u8], seed: u32) -> u32 {
    const C1: u32 = 0xcc9e_2d51;
    const C2: u32 = 0x1b87_3593;
    let mut hash = seed;
    let (chunks, tail) = data.as_chunks::<4>();
    for chunk in chunks {
        let k = u32::from_le_bytes(*chunk)
            .wrapping_mul(C1)
            .rotate_left(15)
            .wrapping_mul(C2);
        hash = (hash ^ k)
            .rotate_left(13)
            .wrapping_mul(5)
            .wrapping_add(0xe654_6b64);
    }
    if !tail.is_empty() {
        let k = tail
            .iter()
            .enumerate()
            .fold(0u32, |k, (i, byte)| k | u32::from(*byte) << (8 * i));
        hash ^= k.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
    }
    // The length is mixed in modulo 2^32, like the reference implementation.
    hash ^= data.len() as u32;
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xc2b2_ae35);
    hash ^ (hash >> 16)
}

/// A parsed (still encrypted) container.
pub struct Container<'a> {
    segments: Vec<Segment<'a>>,
    plain_len: usize,
    /// The murmur3 footer matches the file as stored.
    pub footer_valid: bool,
}

struct Segment<'a> {
    fragments: [Big; BANKS],
    data: &'a [u8],
    digest: &'a [u8],
}

/// The per-file secret every key fragment is a multiple of.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Secret(Big);

/// Where a working secret came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySource {
    /// Derived from the account id the snapshot names.
    StoreUserId,
    /// The greatest common divisor of the file's key fragments.
    KeyFragments,
}

/// A decrypted container.
pub struct Decrypted {
    /// Plain data, cut to the stored plain length.
    pub body: Vec<u8>,
    pub segments: u32,
    /// Segments whose SHA3-256 digest matches after decryption.
    pub segments_valid: u32,
}

/// Splits a container into segments. `None` when it is not a Lime container
/// or its length does not fit the layout.
pub fn parse(file: &[u8]) -> Option<Container<'_>> {
    if !is_lime(file) {
        return None;
    }
    let body_len = file.len().checked_sub(HEADER_LEN + FOOTER_LEN)?;
    if body_len == 0 || body_len % SEGMENT_LEN != 0 {
        return None;
    }
    let count = body_len / SEGMENT_LEN;
    let mut segments = Vec::with_capacity(count);
    for index in 0..count {
        let at = HEADER_LEN + index * SEGMENT_LEN;
        let segment = file.get(at..at + SEGMENT_LEN)?;
        let mut fragments = [Big::ZERO; BANKS];
        for (bank, fragment) in fragments.iter_mut().enumerate() {
            let from = bank * BANK_LEN + FRAGMENT_AT;
            *fragment = Big::from_le_bytes(segment.get(from..from + 64)?);
        }
        segments.push(Segment {
            fragments,
            data: segment.get(BANKS * BANK_LEN..BANKS * BANK_LEN + DATA_LEN)?,
            digest: segment.get(BANKS * BANK_LEN + DATA_LEN..)?,
        });
    }
    let footer = HEADER_LEN + body_len;
    let plain_len = usize::try_from(u64_le(file, footer + 0x80)?).ok()?;
    if plain_len > count * DATA_LEN {
        return None;
    }
    let signed = file.get(..file.len() - 4)?;
    let footer_valid = u32_le(file, file.len() - 4) == Some(murmur3_32(signed, SIGNATURE_SEED));
    Some(Container {
        segments,
        plain_len,
        footer_valid,
    })
}

/// The secret for an account, from a Steam `userdata` folder name (the
/// 32-bit account id) or a SteamID64. `None` when the text is neither.
pub fn secret_from_account(store_user_id: &str) -> Option<Secret> {
    let number: u64 = store_user_id.trim().parse().ok()?;
    let account = if number >= STEAM_ID64_BASE {
        number - STEAM_ID64_BASE
    } else {
        number
    };
    if account > u64::from(u32::MAX) {
        return None;
    }
    let prime = Big::from_le_bytes(&PRIME);
    let base = Big::from_le_bytes(&GENERATOR).pow_mod(GENERATOR_EXPONENT, &prime)?;
    base.pow_mod(!account, &prime).map(Secret)
}

impl Container<'_> {
    /// The secret as the greatest common divisor of every key fragment.
    /// `None` when that divisor is not a working key.
    pub fn secret_from_fragments(&self) -> Option<Secret> {
        let prime = Big::from_le_bytes(&PRIME);
        let mut divisor = Big::ZERO;
        for segment in &self.segments {
            for fragment in &segment.fragments {
                divisor = divisor.gcd(fragment);
            }
            // Fragments of one segment can share a small extra factor; stop
            // folding as soon as the divisor works.
            if divisor < prime && self.accepts(Secret(divisor)) {
                return Some(Secret(divisor));
            }
        }
        None
    }

    /// The first segment's fragments are multiples of the secret and it
    /// decrypts to its stored digest.
    pub fn accepts(&self, secret: Secret) -> bool {
        let Some(first) = self.segments.first() else {
            return false;
        };
        if secret.0.is_zero()
            || first.fragments.iter().any(|fragment| {
                fragment
                    .div_rem(&secret.0)
                    .is_none_or(|(_, rest)| !rest.is_zero())
            })
        {
            return false;
        }
        let mut plain = [0u8; DATA_LEN];
        decrypt_segment(first, secret, &mut plain);
        sha3_256(&plain).as_slice() == first.digest
    }

    /// Decrypts every segment with an accepted secret.
    pub fn decrypt(&self, secret: Secret) -> Decrypted {
        let mut body = Vec::with_capacity(self.segments.len() * DATA_LEN);
        let mut segments_valid = 0u32;
        let mut plain = [0u8; DATA_LEN];
        for segment in &self.segments {
            decrypt_segment(segment, secret, &mut plain);
            if sha3_256(&plain).as_slice() == segment.digest {
                segments_valid += 1;
            }
            body.extend_from_slice(&plain);
        }
        body.truncate(self.plain_len);
        Decrypted {
            body,
            segments: self.segments.len() as u32,
            segments_valid,
        }
    }
}

fn decrypt_segment(segment: &Segment, secret: Secret, out: &mut [u8; DATA_LEN]) {
    let mut words = [0u64; BANKS];
    for (word, fragment) in words.iter_mut().zip(&segment.fragments) {
        *word = fragment.exact_quotient_low64(&secret.0);
    }
    let mut key = [0u8; 16];
    key[..8].copy_from_slice(&words[0].to_le_bytes());
    key[8..].copy_from_slice(&words[1].to_le_bytes());
    let mut stream = [0u8; 16];
    stream[..8].copy_from_slice(&words[2].to_le_bytes());
    stream[8..].copy_from_slice(&words[3].to_le_bytes());
    let round_keys = aes128_expand(&key);
    for (chunk, cipher) in out
        .as_chunks_mut::<16>()
        .0
        .iter_mut()
        .zip(segment.data.as_chunks::<16>().0)
    {
        aes128_encrypt_block(&round_keys, &mut stream);
        for ((plain, c), k) in chunk.iter_mut().zip(cipher).zip(&stream) {
            *plain = c ^ k;
        }
    }
}

// ---- 512-bit unsigned integers -------------------------------------------

const LIMBS: usize = 8;

/// A 512-bit unsigned integer, little-endian 64-bit limbs.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Big([u64; LIMBS]);

impl Big {
    const ZERO: Big = Big([0; LIMBS]);

    /// Up to 64 little-endian bytes.
    fn from_le_bytes(bytes: &[u8]) -> Big {
        let mut limbs = [0u64; LIMBS];
        for (index, byte) in bytes.iter().take(LIMBS * 8).enumerate() {
            limbs[index / 8] |= u64::from(*byte) << (8 * (index % 8));
        }
        Big(limbs)
    }

    fn is_zero(&self) -> bool {
        self.0.iter().all(|limb| *limb == 0)
    }

    fn bits(&self) -> u32 {
        for (index, limb) in self.0.iter().enumerate().rev() {
            if *limb != 0 {
                return index as u32 * 64 + (64 - limb.leading_zeros());
            }
        }
        0
    }

    fn bit(&self, index: u32) -> bool {
        let limb = (index / 64) as usize;
        self.0
            .get(limb)
            .is_some_and(|word| word >> (index % 64) & 1 == 1)
    }

    fn trailing_zeros(&self) -> u32 {
        for (index, limb) in self.0.iter().enumerate() {
            if *limb != 0 {
                return index as u32 * 64 + limb.trailing_zeros();
            }
        }
        LIMBS as u32 * 64
    }

    fn shr(&self, by: u32) -> Big {
        let (words, bits) = ((by / 64) as usize, by % 64);
        let mut out = [0u64; LIMBS];
        for (index, limb) in out.iter_mut().enumerate() {
            let low = self.0.get(index + words).copied().unwrap_or(0);
            let high = self.0.get(index + words + 1).copied().unwrap_or(0);
            *limb = if bits == 0 {
                low
            } else {
                (low >> bits) | (high << (64 - bits))
            };
        }
        Big(out)
    }

    fn shl1(&mut self) {
        let mut carry = 0;
        for limb in &mut self.0 {
            let next = *limb >> 63;
            *limb = (*limb << 1) | carry;
            carry = next;
        }
    }

    /// `self - other`; the caller makes sure `self >= other`.
    fn sub_assign(&mut self, other: &Big) {
        let mut borrow = false;
        for (limb, sub) in self.0.iter_mut().zip(other.0) {
            let (value, under) = limb.overflowing_sub(sub);
            let (value, under_borrow) = value.overflowing_sub(u64::from(borrow));
            *limb = value;
            borrow = under || under_borrow;
        }
    }

    /// Binary greatest common divisor.
    fn gcd(&self, other: &Big) -> Big {
        if self.is_zero() {
            return *other;
        }
        if other.is_zero() {
            return *self;
        }
        let shift = self.trailing_zeros().min(other.trailing_zeros());
        let mut a = self.shr(self.trailing_zeros());
        let mut b = *other;
        // Each round removes at least one bit from `b`.
        for _ in 0..2 * LIMBS * 64 {
            b = b.shr(b.trailing_zeros());
            if a > b {
                std::mem::swap(&mut a, &mut b);
            }
            b.sub_assign(&a);
            if b.is_zero() {
                break;
            }
        }
        let mut out = a;
        for _ in 0..shift {
            out.shl1();
        }
        out
    }

    /// Quotient and remainder. `None` for a zero divisor or one wider than
    /// 511 bits (the remainder must fit after a shift).
    fn div_rem(&self, divisor: &Big) -> Option<(Big, Big)> {
        if divisor.is_zero() || divisor.bits() > 511 {
            return None;
        }
        let mut quotient = Big::ZERO;
        let mut rest = Big::ZERO;
        for index in (0..self.bits()).rev() {
            rest.shl1();
            if self.bit(index) {
                rest.0[0] |= 1;
            }
            if rest >= *divisor {
                rest.sub_assign(divisor);
                if let Some(limb) = quotient.0.get_mut((index / 64) as usize) {
                    *limb |= 1 << (index % 64);
                }
            }
        }
        Some((quotient, rest))
    }

    /// The low 64 bits of `self / divisor` when the division is exact, using
    /// the 2-adic inverse of the divisor's odd part.
    fn exact_quotient_low64(&self, divisor: &Big) -> u64 {
        let shift = divisor.trailing_zeros();
        let odd = divisor.shr(shift).0[0];
        let mut inverse: u64 = 1;
        // Newton's iteration doubles the correct low bits each round.
        for _ in 0..6 {
            inverse = inverse.wrapping_mul(2u64.wrapping_sub(odd.wrapping_mul(inverse)));
        }
        self.shr(shift).0[0].wrapping_mul(inverse)
    }

    /// `self * other mod modulus` for operands below a 256-bit modulus.
    fn mul_mod(&self, other: &Big, modulus: &Big) -> Option<Big> {
        let mut product = [0u64; LIMBS];
        for i in 0..LIMBS / 2 {
            let mut carry: u128 = 0;
            for j in 0..LIMBS / 2 {
                let at = i + j;
                let value = u128::from(self.0[i]) * u128::from(other.0[j])
                    + u128::from(product[at])
                    + carry;
                product[at] = value as u64;
                carry = value >> 64;
            }
            product[i + LIMBS / 2] = carry as u64;
        }
        Big(product).div_rem(modulus).map(|(_, rest)| rest)
    }

    fn pow_mod(&self, exponent: u64, modulus: &Big) -> Option<Big> {
        if modulus.bits() > 256 {
            return None;
        }
        let mut result = Big::ZERO;
        result.0[0] = 1;
        let mut base = self.div_rem(modulus)?.1;
        let mut exponent = exponent;
        while exponent > 0 {
            if exponent & 1 == 1 {
                result = result.mul_mod(&base, modulus)?;
            }
            base = base.mul_mod(&base, modulus)?;
            exponent >>= 1;
        }
        Some(result)
    }
}

impl PartialOrd for Big {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Big {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.iter().rev().cmp(other.0.iter().rev())
    }
}

// ---- AES-128, encryption direction only (OFB needs no decryption) --------

const fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut product = 0;
    while b != 0 {
        if b & 1 != 0 {
            product ^= a;
        }
        a = (a << 1) ^ if a & 0x80 != 0 { 0x1b } else { 0 };
        b >>= 1;
    }
    product
}

/// The S-box from its definition: the GF(2^8) inverse, then the affine map.
const SBOX: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut index = 0;
    while index < 256 {
        let value = index as u8;
        // a^254 is the inverse of a (and 0 for 0).
        let mut inverse = 1u8;
        let mut power = 0;
        while power < 254 {
            inverse = gf_mul(inverse, value);
            power += 1;
        }
        if value == 0 {
            inverse = 0;
        }
        table[index] = inverse
            ^ inverse.rotate_left(1)
            ^ inverse.rotate_left(2)
            ^ inverse.rotate_left(3)
            ^ inverse.rotate_left(4)
            ^ 0x63;
        index += 1;
    }
    table
};

fn aes128_expand(key: &[u8; 16]) -> [[u8; 16]; 11] {
    let mut round_keys = [[0u8; 16]; 11];
    round_keys[0] = *key;
    let mut rcon = 1u8;
    for round in 1..11 {
        let previous = round_keys[round - 1];
        let mut word = [previous[13], previous[14], previous[15], previous[12]];
        for byte in &mut word {
            *byte = SBOX[usize::from(*byte)];
        }
        word[0] ^= rcon;
        rcon = gf_mul(rcon, 2);
        let mut next = [0u8; 16];
        for at in 0..16 {
            let before = if at < 4 { word[at] } else { next[at - 4] };
            next[at] = previous[at] ^ before;
        }
        round_keys[round] = next;
    }
    round_keys
}

fn aes128_encrypt_block(round_keys: &[[u8; 16]; 11], block: &mut [u8; 16]) {
    let mut state = *block;
    for (byte, key) in state.iter_mut().zip(&round_keys[0]) {
        *byte ^= key;
    }
    for (round, round_key) in round_keys.iter().enumerate().skip(1) {
        // SubBytes and ShiftRows: row r moves r columns left.
        let mut shifted = [0u8; 16];
        for column in 0..4 {
            for row in 0..4 {
                shifted[column * 4 + row] =
                    SBOX[usize::from(state[((column + row) % 4) * 4 + row])];
            }
        }
        if round < 10 {
            for column in shifted.as_chunks_mut::<4>().0 {
                let [a, b, c, d] = [column[0], column[1], column[2], column[3]];
                column[0] = gf_mul(a, 2) ^ gf_mul(b, 3) ^ c ^ d;
                column[1] = a ^ gf_mul(b, 2) ^ gf_mul(c, 3) ^ d;
                column[2] = a ^ b ^ gf_mul(c, 2) ^ gf_mul(d, 3);
                column[3] = gf_mul(a, 3) ^ b ^ c ^ gf_mul(d, 2);
            }
        }
        for (byte, key) in shifted.iter_mut().zip(round_key) {
            *byte ^= key;
        }
        state = shifted;
    }
    *block = state;
}

// ---- SHA3-256 --------------------------------------------------------------

const KECCAK_ROUNDS: [u64; 24] = [
    0x0000_0000_0000_0001,
    0x0000_0000_0000_8082,
    0x8000_0000_0000_808a,
    0x8000_0000_8000_8000,
    0x0000_0000_0000_808b,
    0x0000_0000_8000_0001,
    0x8000_0000_8000_8081,
    0x8000_0000_0000_8009,
    0x0000_0000_0000_008a,
    0x0000_0000_0000_0088,
    0x0000_0000_8000_8009,
    0x0000_0000_8000_000a,
    0x0000_0000_8000_808b,
    0x8000_0000_0000_008b,
    0x8000_0000_0000_8089,
    0x8000_0000_0000_8003,
    0x8000_0000_0000_8002,
    0x8000_0000_0000_0080,
    0x0000_0000_0000_800a,
    0x8000_0000_8000_000a,
    0x8000_0000_8000_8081,
    0x8000_0000_0000_8080,
    0x0000_0000_8000_0001,
    0x8000_0000_8000_8008,
];
/// Rotation of lane x + 5y.
const KECCAK_ROTATIONS: [u32; 25] = [
    0, 1, 62, 28, 27, 36, 44, 6, 55, 20, 3, 10, 43, 25, 39, 41, 45, 15, 21, 8, 18, 2, 61, 56, 14,
];
const SHA3_256_RATE: usize = 136;

fn keccak_f(state: &mut [u64; 25]) {
    for round_constant in KECCAK_ROUNDS {
        let mut parity = [0u64; 5];
        for (x, value) in parity.iter_mut().enumerate() {
            *value = state[x] ^ state[x + 5] ^ state[x + 10] ^ state[x + 15] ^ state[x + 20];
        }
        for x in 0..5 {
            let mix = parity[(x + 4) % 5] ^ parity[(x + 1) % 5].rotate_left(1);
            for y in 0..5 {
                state[x + 5 * y] ^= mix;
            }
        }
        // Rho and pi: lane (x, y) moves to (y, 2x + 3y).
        let mut moved = [0u64; 25];
        for x in 0..5 {
            for y in 0..5 {
                let from = x + 5 * y;
                moved[y + 5 * ((2 * x + 3 * y) % 5)] =
                    state[from].rotate_left(KECCAK_ROTATIONS[from]);
            }
        }
        for y in 0..5 {
            for x in 0..5 {
                state[x + 5 * y] =
                    moved[x + 5 * y] ^ (!moved[(x + 1) % 5 + 5 * y] & moved[(x + 2) % 5 + 5 * y]);
            }
        }
        state[0] ^= round_constant;
    }
}

pub fn sha3_256(data: &[u8]) -> [u8; 32] {
    let mut state = [0u64; 25];
    let absorb = |state: &mut [u64; 25], block: &[u8]| {
        for (lane, bytes) in state.iter_mut().zip(block.as_chunks::<8>().0) {
            *lane ^= u64::from_le_bytes(*bytes);
        }
        keccak_f(state);
    };
    let (blocks, rest) = data.as_chunks::<SHA3_256_RATE>();
    for block in blocks {
        absorb(&mut state, block);
    }
    let mut last = [0u8; SHA3_256_RATE];
    last[..rest.len()].copy_from_slice(rest);
    last[rest.len()] ^= 0x06;
    last[SHA3_256_RATE - 1] ^= 0x80;
    absorb(&mut state, &last);
    let mut digest = [0u8; 32];
    for (bytes, lane) in digest.as_chunks_mut::<8>().0.iter_mut().zip(state) {
        bytes.copy_from_slice(&lane.to_le_bytes());
    }
    digest
}
