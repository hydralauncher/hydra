//! The keys of a fake PKG.
//!
//! - dk3: the entry keys entry (0x10) holds RSA-2048 blocks; the fourth
//!   (derived key 3) opens with `pkgDerivedKey3`.
//! - An encrypted entry: AES-128-CBC with a key and IV from
//!   SHA-256(the entry's 32 table bytes ‖ dk3).
//! - EKPFS: the image key entry (0x20), decrypted that way, is an RSA block
//!   for the `fake` key.
//! - The game image: AES-128-XTS (`xts`) with both keys from
//!   HMAC-SHA256(EKPFS, 1u32 LE ‖ the image's seed).
//!
//! The keys come from the Hydra API (`keys`), never from the code.

use aes::Aes128;
use cbc::cipher::{BlockDecryptMut, KeyIvInit};
use hmac::{Hmac, Mac};
use num_bigint::BigUint;
use sha2::{Digest, Sha256};

use super::info::{Entry, Error, ErrorCode};

const RSA_SIZE: usize = 256;
const DK3_KEY_INDEX: u32 = 3;

/// Hex strings.
#[derive(Clone)]
pub struct RsaKey {
    pub modulus: String,
    pub private_exponent: String,
}

/// Never printed: Debug shows nothing of them.
#[derive(Clone)]
pub struct Keys {
    pub pkg_derived_key3: RsaKey,
    pub fake: RsaKey,
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Keys([REDACTED])")
    }
}

fn bad_keys(message: &str) -> Error {
    Error::new(ErrorCode::BadKeys, message)
}

/// The raw RSA operation and the PKCS#1 v1.5 type 2 padding.
fn rsa_decrypt(key: &RsaKey, cipher: &[u8]) -> Result<Vec<u8>, Error> {
    if cipher.is_empty() {
        // an empty block is a plain failure, not bad keys
        return Err(Error::failed("PKG key block is empty"));
    }
    let parse = |hex: &str| BigUint::parse_bytes(hex.as_bytes(), 16);
    let (Some(exponent), Some(modulus)) = (parse(&key.private_exponent), parse(&key.modulus))
    else {
        return Err(bad_keys("PKG keys are not hexadecimal"));
    };
    if modulus.bits() == 0 {
        return Err(bad_keys("PKG key block has an unexpected padding"));
    }
    let message = BigUint::from_bytes_be(cipher).modpow(&exponent, &modulus);
    let bytes = message.to_bytes_be();
    // left-padded with zeros to the key size
    let mut block = vec![0u8; RSA_SIZE.saturating_sub(bytes.len())];
    block.extend_from_slice(&bytes);
    if block.first() != Some(&0) || block.get(1) != Some(&2) {
        // Wrong keys decrypt to noise, so this is how bad keys show up.
        return Err(bad_keys("PKG key block has an unexpected padding"));
    }
    let Some(separator) = block[2..].iter().position(|&b| b == 0).map(|p| p + 2) else {
        return Err(bad_keys("PKG key block has no separator"));
    };
    Ok(block[separator + 1..].to_vec())
}

fn first_32(mut data: Vec<u8>) -> Vec<u8> {
    data.truncate(32);
    data
}

/// SHA-256 of the entry's table bytes and dk3.
fn entry_cipher_key(entry: &Entry, dk3: &[u8]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(entry.raw);
    hash.update(dk3);
    hash.finalize().into()
}

/// The key is the hash's second half, the IV its first; no padding, so the
/// data must be whole blocks.
fn aes_cbc_decrypt(cipher_key: &[u8; 32], data: &[u8]) -> Result<Vec<u8>, Error> {
    if !data.len().is_multiple_of(16) {
        return Err(Error::failed("wrong final block length"));
    }
    let decryptor = cbc::Decryptor::<Aes128>::new_from_slices(&cipher_key[16..], &cipher_key[..16])
        .map_err(|_| Error::failed("Invalid PKG entry key"))?;
    let mut buffer = data.to_vec();
    decryptor
        .decrypt_padded_mut::<cbc::cipher::block_padding::NoPadding>(&mut buffer)
        .map_err(|_| Error::failed("wrong final block length"))?;
    Ok(buffer)
}

/// The entry keys' derived key 3 slot.
pub(crate) fn decrypt_dk3(entry_keys: &[u8], keys: &Keys) -> Result<Vec<u8>, Error> {
    let start = (32 + 7 * 32 + DK3_KEY_INDEX as usize * RSA_SIZE).min(entry_keys.len());
    let end = (start + RSA_SIZE).min(entry_keys.len());
    rsa_decrypt(&keys.pkg_derived_key3, &entry_keys[start..end]).map(first_32)
}

/// Only entries under derived key 3 can be opened.
pub(crate) fn can_decrypt_entry(entry: &Entry) -> bool {
    entry.key_index == DK3_KEY_INDEX
}

pub(crate) fn decrypt_entry(entry: &Entry, dk3: &[u8], data: &[u8]) -> Result<Vec<u8>, Error> {
    aes_cbc_decrypt(&entry_cipher_key(entry, dk3), data)
}

pub(crate) fn decrypt_ekpfs(
    image_key_entry: &Entry,
    dk3: &[u8],
    image_key: &[u8],
    keys: &Keys,
) -> Result<Vec<u8>, Error> {
    let wrapped = aes_cbc_decrypt(&entry_cipher_key(image_key_entry, dk3), image_key)?;
    rsa_decrypt(&keys.fake, &wrapped).map(first_32)
}

/// The XTS keys for the game image.
pub(crate) fn sector_decryptor(ekpfs: &[u8], seed: &[u8]) -> super::xts::SectorDecryptor {
    let mut mac =
        <Hmac<Sha256> as Mac>::new_from_slice(ekpfs).expect("HMAC takes a key of any size");
    mac.update(&1u32.to_le_bytes());
    mac.update(seed);
    let digest = mac.finalize().into_bytes();
    let mut tweak_key = [0u8; 16];
    let mut data_key = [0u8; 16];
    tweak_key.copy_from_slice(&digest[..16]);
    data_key.copy_from_slice(&digest[16..32]);
    super::xts::SectorDecryptor::new(&tweak_key, &data_key)
}
