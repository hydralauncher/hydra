//! AES-256 ECB decryption (FIPS-197), written here so the crate needs no crypto dependency.
//! Rockstar's RAGE saves encrypt their bodies with one fixed key per game and platform, so the
//! key schedule is built once at compile time and only the inverse cipher is needed.

const SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

const INV_SBOX: [u8; 256] = {
    let mut inv = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        inv[SBOX[i] as usize] = i as u8;
        i += 1;
    }
    inv
};

const fn xtime(byte: u8) -> u8 {
    (byte << 1) ^ if byte & 0x80 != 0 { 0x1b } else { 0 }
}

const fn gmul(mut a: u8, mut b: u8) -> u8 {
    let mut product = 0;
    while b != 0 {
        if b & 1 != 0 {
            product ^= a;
        }
        a = xtime(a);
        b >>= 1;
    }
    product
}

/// InvSubBytes followed by the first column of InvMixColumns, one word per input byte.
const TD0: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let s = INV_SBOX[i];
        table[i] = (gmul(s, 14) as u32) << 24
            | (gmul(s, 9) as u32) << 16
            | (gmul(s, 13) as u32) << 8
            | gmul(s, 11) as u32;
        i += 1;
    }
    table
};

const fn td(index: usize, byte: u32) -> u32 {
    TD0[(byte & 0xff) as usize].rotate_right(8 * index as u32)
}

const fn sub_word(word: u32) -> u32 {
    (SBOX[(word >> 24) as usize] as u32) << 24
        | (SBOX[((word >> 16) & 0xff) as usize] as u32) << 16
        | (SBOX[((word >> 8) & 0xff) as usize] as u32) << 8
        | SBOX[(word & 0xff) as usize] as u32
}

/// InvMixColumns of one round-key word: the S-box cancels the inverse S-box inside `TD0`.
const fn inv_mix_word(word: u32) -> u32 {
    td(0, SBOX[(word >> 24) as usize] as u32)
        ^ td(1, SBOX[((word >> 16) & 0xff) as usize] as u32)
        ^ td(2, SBOX[((word >> 8) & 0xff) as usize] as u32)
        ^ td(3, SBOX[(word & 0xff) as usize] as u32)
}

const ROUNDS: usize = 14;
const WORDS: usize = 4 * (ROUNDS + 1);

/// Round keys for the equivalent inverse cipher, in the order decryption uses them.
pub struct Aes256Decryptor {
    keys: [u32; WORDS],
}

impl Aes256Decryptor {
    pub const fn new(key: &[u8; 32]) -> Self {
        let mut enc = [0u32; WORDS];
        let mut i = 0;
        while i < 8 {
            enc[i] =
                u32::from_be_bytes([key[4 * i], key[4 * i + 1], key[4 * i + 2], key[4 * i + 3]]);
            i += 1;
        }
        let mut rcon: u32 = 1;
        while i < WORDS {
            let mut temp = enc[i - 1];
            if i % 8 == 0 {
                temp = sub_word(temp.rotate_left(8)) ^ (rcon << 24);
                rcon = xtime(rcon as u8) as u32;
            } else if i % 8 == 4 {
                temp = sub_word(temp);
            }
            enc[i] = enc[i - 8] ^ temp;
            i += 1;
        }
        let mut keys = [0u32; WORDS];
        let mut round = 0;
        while round <= ROUNDS {
            let mut column = 0;
            while column < 4 {
                let word = enc[4 * (ROUNDS - round) + column];
                keys[4 * round + column] = if round == 0 || round == ROUNDS {
                    word
                } else {
                    inv_mix_word(word)
                };
                column += 1;
            }
            round += 1;
        }
        Self { keys }
    }

    /// Decrypts every whole 16-byte block in place; a trailing partial block is left as is.
    pub fn decrypt_ecb(&self, data: &mut [u8]) {
        for block in data.as_chunks_mut::<16>().0 {
            self.decrypt_block(block);
        }
    }

    /// Decrypts every whole 16-byte block in place in CBC mode; a trailing partial block is
    /// left as is.
    pub fn decrypt_cbc(&self, iv: &[u8; 16], data: &mut [u8]) {
        let mut previous = *iv;
        for block in data.as_chunks_mut::<16>().0 {
            let cipher = *block;
            self.decrypt_block(block);
            for (byte, chain) in block.iter_mut().zip(previous) {
                *byte ^= chain;
            }
            previous = cipher;
        }
    }

    fn decrypt_block(&self, block: &mut [u8; 16]) {
        let k = &self.keys;
        let mut s = [0u32; 4];
        for (c, (word, chunk)) in s.iter_mut().zip(block.as_chunks::<4>().0).enumerate() {
            *word = u32::from_be_bytes(*chunk) ^ k[c];
        }
        for round in 1..ROUNDS {
            let mut t = [0u32; 4];
            for (c, out) in t.iter_mut().enumerate() {
                *out = td(0, s[c] >> 24)
                    ^ td(1, s[(c + 3) % 4] >> 16)
                    ^ td(2, s[(c + 2) % 4] >> 8)
                    ^ td(3, s[(c + 1) % 4])
                    ^ k[4 * round + c];
            }
            s = t;
        }
        let inv = |value: u32, shift: u32| {
            u32::from(INV_SBOX[((value >> shift) & 0xff) as usize]) << shift
        };
        for (c, chunk) in block.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let out = (inv(s[c], 24)
                | inv(s[(c + 3) % 4], 16)
                | inv(s[(c + 2) % 4], 8)
                | inv(s[(c + 1) % 4], 0))
                ^ k[4 * ROUNDS + c];
            chunk.copy_from_slice(&out.to_be_bytes());
        }
    }
}

const ROUNDS_128: usize = 10;
const WORDS_128: usize = 4 * (ROUNDS_128 + 1);

/// AES-128 round keys for the equivalent inverse cipher (Easy Save 3 uses AES-128-CBC).
pub struct Aes128Decryptor {
    keys: [u32; WORDS_128],
}

impl Aes128Decryptor {
    pub const fn new(key: &[u8; 16]) -> Self {
        let mut enc = [0u32; WORDS_128];
        let mut i = 0;
        while i < 4 {
            enc[i] =
                u32::from_be_bytes([key[4 * i], key[4 * i + 1], key[4 * i + 2], key[4 * i + 3]]);
            i += 1;
        }
        let mut rcon: u32 = 1;
        while i < WORDS_128 {
            let mut temp = enc[i - 1];
            if i % 4 == 0 {
                temp = sub_word(temp.rotate_left(8)) ^ (rcon << 24);
                rcon = xtime(rcon as u8) as u32;
            }
            enc[i] = enc[i - 4] ^ temp;
            i += 1;
        }
        let mut keys = [0u32; WORDS_128];
        let mut round = 0;
        while round <= ROUNDS_128 {
            let mut column = 0;
            while column < 4 {
                let word = enc[4 * (ROUNDS_128 - round) + column];
                keys[4 * round + column] = if round == 0 || round == ROUNDS_128 {
                    word
                } else {
                    inv_mix_word(word)
                };
                column += 1;
            }
            round += 1;
        }
        Self { keys }
    }

    /// Decrypts every whole 16-byte block in place as CBC with `iv`; a trailing partial block is
    /// left as is.
    pub fn decrypt_cbc(&self, iv: &[u8; 16], data: &mut [u8]) {
        let mut previous = *iv;
        for block in data.as_chunks_mut::<16>().0 {
            let cipher = *block;
            inv_cipher(&self.keys, ROUNDS_128, block);
            for (byte, mask) in block.iter_mut().zip(previous) {
                *byte ^= mask;
            }
            previous = cipher;
        }
    }
}

/// The equivalent inverse cipher for any key size, given round keys in decryption order.
fn inv_cipher(k: &[u32], rounds: usize, block: &mut [u8; 16]) {
    let key = |index: usize| k.get(index).copied().unwrap_or(0);
    let mut s = [0u32; 4];
    for (c, (word, chunk)) in s.iter_mut().zip(block.as_chunks::<4>().0).enumerate() {
        *word = u32::from_be_bytes(*chunk) ^ key(c);
    }
    for round in 1..rounds {
        let mut t = [0u32; 4];
        for (c, out) in t.iter_mut().enumerate() {
            *out = td(0, s[c] >> 24)
                ^ td(1, s[(c + 3) % 4] >> 16)
                ^ td(2, s[(c + 2) % 4] >> 8)
                ^ td(3, s[(c + 1) % 4])
                ^ key(4 * round + c);
        }
        s = t;
    }
    let inv =
        |value: u32, shift: u32| u32::from(INV_SBOX[((value >> shift) & 0xff) as usize]) << shift;
    for (c, chunk) in block.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let out = (inv(s[c], 24)
            | inv(s[(c + 3) % 4], 16)
            | inv(s[(c + 2) % 4], 8)
            | inv(s[(c + 1) % 4], 0))
            ^ key(4 * rounds + c);
        chunk.copy_from_slice(&out.to_be_bytes());
    }
}

/// The plaintext without its PKCS#7 padding, or `None` when the padding is malformed (the usual
/// sign of a wrong key or a file that was not encrypted).
pub fn strip_pkcs7(data: &[u8]) -> Option<&[u8]> {
    let pad = usize::from(*data.last()?);
    if pad == 0 || pad > 16 || pad > data.len() {
        return None;
    }
    let (body, padding) = data.split_at(data.len() - pad);
    padding
        .iter()
        .all(|&byte| usize::from(byte) == pad)
        .then_some(body)
}
