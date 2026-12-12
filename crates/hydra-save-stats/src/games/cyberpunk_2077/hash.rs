//! The three hashes REDengine 4 saves key things by.
//!
//! - TweakDB ids (items, vehicles, districts): CRC-32 of the record name in the
//!   low 32 bits and the name length in the next 8 bits.
//! - Quest facts: FNV-1a 32 of the fact name.
//! - Class, property and type names in `PersistencySystem2` and the
//!   `AchievementSystem` node: FNV-1a 64 of the name.

pub const fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    let mut rest = bytes;
    while let [byte, tail @ ..] = rest {
        crc ^= *byte as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
            bit += 1;
        }
        rest = tail;
    }
    !crc
}

pub const fn tweak_db_id(name: &str) -> u64 {
    crc32(name.as_bytes()) as u64 | ((name.len() as u64 & 0xff) << 32)
}

pub const fn fnv1a32(name: &str) -> u32 {
    let mut hash = 0x811c_9dc5u32;
    let mut rest = name.as_bytes();
    while let [byte, tail @ ..] = rest {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
        rest = tail;
    }
    hash
}

pub const fn fnv1a64(name: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut rest = name.as_bytes();
    while let [byte, tail @ ..] = rest {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        rest = tail;
    }
    hash
}

/// The name in `names` whose TweakDB id is `id`.
pub fn tweak_name(id: u64, names: &'static [&'static str]) -> Option<&'static str> {
    names.iter().copied().find(|name| tweak_db_id(name) == id)
}
