//! native/hydra-native ps4_xts.rs: AES-128-XTS decryption of a PKG's game
//! image, in whole 4 KiB sectors. The `aes` crate picks the CPU's AES
//! instructions at run time (its default features), which is what lets the
//! extraction run at disk speed.

use aes::Aes128;
use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};

use super::info::Error;

pub(crate) const SECTOR_SIZE: usize = 0x1000;
const BLOCK_SIZE: usize = 16;
const BLOCKS_PER_SECTOR: usize = SECTOR_SIZE / BLOCK_SIZE;

type Block = GenericArray<u8, aes::cipher::consts::U16>;

pub(crate) struct SectorDecryptor {
    tweak: Aes128,
    data: Aes128,
}

fn xor(target: &mut [u8; BLOCK_SIZE], a: &[u8], b: &[u8; BLOCK_SIZE]) {
    for ((out, x), y) in target.iter_mut().zip(a).zip(b) {
        *out = x ^ y;
    }
}

impl SectorDecryptor {
    pub(crate) fn new(tweak_key: &[u8; 16], data_key: &[u8; 16]) -> SectorDecryptor {
        SectorDecryptor {
            tweak: Aes128::new(GenericArray::from_slice(tweak_key)),
            data: Aes128::new(GenericArray::from_slice(data_key)),
        }
    }

    /// decrypt_sectors: whole sectors in place. `first_sector` is the number
    /// of the first sector in `data`, counted from the start of the image.
    pub(crate) fn decrypt(&self, data: &mut [u8], first_sector: u64) -> Result<(), Error> {
        if !data.len().is_multiple_of(SECTOR_SIZE) {
            return Err(Error::failed(format!(
                "PKG data of {} bytes is not made of whole sectors",
                data.len()
            )));
        }
        let mut tweaks = [[0u8; BLOCK_SIZE]; BLOCKS_PER_SECTOR];
        let mut blocks = [Block::default(); BLOCKS_PER_SECTOR];
        let (sectors, _) = data.as_chunks_mut::<SECTOR_SIZE>();
        for (index, sector) in sectors.iter_mut().enumerate() {
            let mut first = Block::default();
            first[..8].copy_from_slice(&(first_sector + index as u64).to_le_bytes());
            self.tweak.encrypt_block(&mut first);

            // Each block's tweak is the previous one multiplied by x in GF(2^128).
            let mut tweak = u128::from_le_bytes(first.into());
            for slot in tweaks.iter_mut() {
                *slot = tweak.to_le_bytes();
                let carry = tweak >> 127;
                tweak = (tweak << 1) ^ (carry * 0x87);
            }

            // P = D(C ^ T) ^ T, the blocks decrypted together so AES-NI
            // pipelines them
            let (cipher, _) = sector.as_chunks_mut::<BLOCK_SIZE>();
            for ((block, cipher), tweak) in blocks.iter_mut().zip(cipher.iter()).zip(&tweaks) {
                let mut mixed = [0u8; BLOCK_SIZE];
                xor(&mut mixed, cipher, tweak);
                block.copy_from_slice(&mixed);
            }
            self.data.decrypt_blocks(&mut blocks);
            for ((block, plain), tweak) in blocks.iter().zip(cipher.iter_mut()).zip(&tweaks) {
                xor(plain, block, tweak);
            }
        }
        Ok(())
    }
}
