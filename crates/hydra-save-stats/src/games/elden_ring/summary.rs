//! `USER_DATA010`: account-wide data. Version, the account's SteamID (read only to compare
//! with each slot, never output), game options, the menu presets, then the load screen
//! summary of all ten slots.

use crate::bytes::{u32_le, u64_le};

pub(super) const SLOT_COUNT: usize = 10;
const SETTINGS_AT: usize = 0x0C;
const SETTINGS_LEN: usize = 0x140;
const ACTIVE_FLAGS: usize = SETTINGS_AT + SETTINGS_LEN + 0x1808;
const PROFILES: usize = ACTIVE_FLAGS + SLOT_COUNT;
const PROFILE_LEN: usize = 0x24C;

pub(super) struct Summary<'a> {
    pub version: u32,
    pub steam_id: u64,
    pub settings: &'a [u8],
    pub active: [u8; SLOT_COUNT],
    pub profiles: Vec<&'a [u8]>,
}

/// `data` is the entry without its MD5.
pub(super) fn read(data: &[u8]) -> Option<Summary<'_>> {
    let active: [u8; SLOT_COUNT] = data.get(ACTIVE_FLAGS..PROFILES)?.try_into().ok()?;
    if active.iter().any(|&flag| flag > 1) {
        return None;
    }
    let profiles = (0..SLOT_COUNT)
        .map(|index| data.get(PROFILES + index * PROFILE_LEN..PROFILES + (index + 1) * PROFILE_LEN))
        .collect::<Option<Vec<_>>>()?;
    Some(Summary {
        version: u32_le(data, 0)?,
        steam_id: u64_le(data, 4)?,
        settings: data.get(SETTINGS_AT..SETTINGS_AT + SETTINGS_LEN)?,
        active,
        profiles,
    })
}

/// One slot's load screen summary (0x24C bytes).
pub(super) struct Profile<'a> {
    pub name: &'a [u8],
    pub level: u32,
    pub seconds: u32,
    pub runes_memory: u32,
    pub map_id: [u8; 4],
    pub place_name_id: u32,
    pub body_type: u8,
    pub archetype: u8,
    pub gift: u8,
}

pub(super) fn profile(bytes: &[u8]) -> Option<Profile<'_>> {
    Some(Profile {
        name: bytes.get(..0x20)?,
        level: u32_le(bytes, 0x22)?,
        seconds: u32_le(bytes, 0x26)?,
        runes_memory: u32_le(bytes, 0x2A)?,
        map_id: bytes.get(0x2E..0x32)?.try_into().ok()?,
        place_name_id: u32_le(bytes, 0x32)?,
        body_type: *bytes.get(0x242)?,
        archetype: *bytes.get(0x243)?,
        gift: *bytes.get(0x244)?,
    })
}
