//! The checksum the game puts on every slot and on the file footer: CRC-32 with
//! polynomial 0x04C11DB7, MSB first, initial value 0 and no final XOR. Table
//! and loop are the textbook ones; the parameters were checked against the
//! table in dubiousnerd/re4vr-save-editor (MIT) and on every corpus slot.

const POLY: u32 = 0x04C1_1DB7;

const TABLE: [u32; 256] = table();

const fn table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut crc = (index as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ POLY
            } else {
                crc << 1
            };
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
}

pub fn crc32(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0u32, |crc, &byte| {
        TABLE[usize::from((crc >> 24) as u8 ^ byte)] ^ (crc << 8)
    })
}
