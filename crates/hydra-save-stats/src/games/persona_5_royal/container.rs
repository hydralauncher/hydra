use crate::bytes::{u16_le, u32_le};
use crate::formats::aes::Aes256Decryptor;

const KEY: [u8; 32] = [
    0xde, 0x53, 0x99, 0x4b, 0x49, 0x18, 0x4a, 0x83, 0x8e, 0xb6, 0x40, 0xb8, 0x73, 0xb2, 0x03, 0x7e,
    0xf3, 0x57, 0x9f, 0x12, 0x29, 0xad, 0x43, 0xd3, 0x95, 0x41, 0x95, 0x0b, 0x7c, 0x81, 0x24, 0x5d,
];
const MAGIC: &[u8; 4] = b"DATA";
const OUTER: usize = 0x20;
const META: usize = 0x20;
const ENCRYPTED: u32 = 1 << 31;
const HEADER_COMPRESSED: u32 = 1;
const DATA_COMPRESSED: u32 = 2;
pub const HEADER_LEN: usize = 0x190;
const MAX_DATA: usize = 4 << 20;
pub const PAYLOAD_VERSION: u32 = 0x31;
pub const SYSTEM_VERSION: u32 = 7;
const BLOCK_START: usize = 0x10;
const BLOCK_END: u32 = 0xffff_ffff;
const MAX_BLOCKS: usize = 512;

pub struct Opened {
    pub header: Vec<u8>,
    pub data: Vec<u8>,
    pub timestamp: u32,
    pub checksums_match: bool,
}

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04c1_1db7
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn align16(value: usize) -> usize {
    (value + 15) & !15
}

fn inflate(bytes: &[u8], limit: usize) -> Option<Vec<u8>> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(bytes, limit).ok()
}

pub fn open(raw: &[u8], header_len: usize) -> Option<Opened> {
    if raw.len() < OUTER + META || &raw[..4] != MAGIC {
        return None;
    }
    let file_crc = u32_le(raw, 4)?;
    let timestamp = u32_le(raw, 8)?;
    let flags = u32_le(raw, 12)?;
    let mut body = raw[OUTER..].to_vec();
    if flags & ENCRYPTED != 0 {
        let iv: [u8; 16] = raw[16..32].try_into().ok()?;
        Aes256Decryptor::new(&KEY).decrypt_cbc(&iv, &mut body);
    }
    let header_size = usize::from(u16_le(&body, 0)?);
    let header_size_packed = usize::from(u16_le(&body, 2)?);
    let data_size = u32_le(&body, 4)? as usize;
    let data_size_packed = u32_le(&body, 8)? as usize;
    let save_flags = u32_le(&body, 12)?;
    let data_crc = u32_le(&body, 16)?;
    if data_size > MAX_DATA {
        return None;
    }
    let header_end = if save_flags & HEADER_COMPRESSED != 0 {
        header_size_packed
    } else {
        header_size
    };
    let header_bytes = body.get(META..header_end.checked_sub(OUTER)?)?;
    let header = if save_flags & HEADER_COMPRESSED != 0 {
        inflate(header_bytes, HEADER_LEN)?
    } else {
        header_bytes.to_vec()
    };
    let data_start = align16(header_end).checked_sub(OUTER)?;
    let data = if save_flags & DATA_COMPRESSED != 0 {
        inflate(
            body.get(data_start..data_start.checked_add(data_size_packed)?)?,
            MAX_DATA,
        )?
    } else {
        body.get(data_start..data_start.checked_add(data_size)?)?
            .to_vec()
    };
    if data.len() != data_size || header.len() < header_len {
        return None;
    }
    let checksums_match = crc32(&raw[8..]) == file_crc && crc32(&data) == data_crc;
    Some(Opened {
        header,
        data,
        timestamp,
        checksums_match,
    })
}

pub struct Blocks<'a> {
    data: &'a [u8],
    list: Vec<(u32, usize, usize)>,
}

impl<'a> Blocks<'a> {
    pub fn read(data: &'a [u8], version: u32) -> Option<Self> {
        if u32_le(data, 0)? != version {
            return None;
        }
        let mut list = Vec::new();
        let mut at = BLOCK_START;
        while list.len() < MAX_BLOCKS {
            let id = u32_le(data, at)?;
            if id == BLOCK_END {
                return Some(Self { data, list });
            }
            let size = u32_le(data, at + 4)? as usize;
            let start = at.checked_add(16)?;
            let end = start.checked_add(size)?;
            if end > data.len() {
                return None;
            }
            list.push((id, start, size));
            at = align16(end);
        }
        None
    }

    pub fn get(&self, id: u32) -> Option<&'a [u8]> {
        self.list
            .iter()
            .find(|(block, _, _)| *block == id)
            .and_then(|&(_, start, size)| self.data.get(start..start + size))
    }
}

#[cfg(test)]
pub mod fixtures {
    use super::{BLOCK_END, BLOCK_START, META, OUTER, align16, crc32};
    use crate::games::shared::test_bytes::{put, put_u16, put_u32};

    pub fn blocks(version: u32, list: &[(u32, Vec<u8>)]) -> Vec<u8> {
        let mut data = vec![0; BLOCK_START];
        put_u32(&mut data, 0, version);
        for (id, bytes) in list {
            let at = data.len();
            put_u32(&mut data, at, *id);
            put_u32(&mut data, at + 4, bytes.len() as u32);
            put(&mut data, at + 16, bytes);
            data.resize(align16(data.len()), 0);
        }
        let at = data.len();
        put_u32(&mut data, at, BLOCK_END);
        data.resize(align16(data.len()), 0);
        data
    }

    pub fn container(header: &[u8], data: &[u8], timestamp: u32) -> Vec<u8> {
        let header_end = OUTER + META + header.len();
        let data_start = align16(header_end);
        let mut raw = b"DATA".to_vec();
        put_u32(&mut raw, 8, timestamp);
        put_u16(&mut raw, OUTER, header_end as u16);
        put_u16(&mut raw, OUTER + 2, header_end as u16);
        put_u32(&mut raw, OUTER + 4, data.len() as u32);
        put_u32(&mut raw, OUTER + 8, data.len() as u32);
        put_u32(&mut raw, OUTER + 16, crc32(data));
        put(&mut raw, OUTER + META, header);
        put(&mut raw, data_start, data);
        let file_crc = crc32(&raw[8..]);
        put_u32(&mut raw, 4, file_crc);
        raw
    }
}
