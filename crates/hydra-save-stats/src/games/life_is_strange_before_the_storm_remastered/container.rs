use serde_json::Value;

use crate::formats::md5;

const KEY: [u8; 32] = [
    0x42, 0x31, 0xf8, 0x5b, 0xca, 0x13, 0x25, 0x36, 0x52, 0xa1, 0x08, 0x7b, 0xda, 0x14, 0x26, 0x37,
    0x62, 0xc1, 0x78, 0x9b, 0xaa, 0x11, 0x23, 0x34, 0x32, 0x21, 0xe8, 0x3b, 0xba, 0x12, 0x24, 0x35,
];
const MAGIC: [u8; 4] = [0x51, 0x37, 0x6e, 0xaa];
const CONTENT_AT: usize = 20;

fn xor(bytes: &[u8], from: usize) -> Vec<u8> {
    bytes
        .iter()
        .zip(KEY.iter().cycle().skip(from % KEY.len()))
        .map(|(byte, key)| byte ^ key)
        .collect()
}

pub fn open(bytes: &[u8]) -> Option<Value> {
    let digest = bytes
        .strip_prefix(&MAGIC)?
        .get(..CONTENT_AT - MAGIC.len())?;
    let content = xor(bytes.get(CONTENT_AT..)?, CONTENT_AT);
    if md5::digest(&content) != digest {
        return None;
    }
    serde_json::from_slice(&content).ok()
}

#[cfg(test)]
pub fn seal(content: &[u8]) -> Vec<u8> {
    let mut bytes = MAGIC.to_vec();
    bytes.extend(md5::digest(content));
    bytes.extend(xor(content, CONTENT_AT));
    bytes
}
