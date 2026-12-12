//! `-header`, version 16 (every corpus file). Offsets from the file start:
//! the envelope, `u32 16`, `u64` save time (Unix seconds), `u32` save
//! counter, 8 unknown bytes, `u8` slot, `u32` play time in seconds, the
//! jump point (`u32 len` + UTF-8), `u64` bundle id, `u32` return point,
//! 3 flag bytes, `u16` New Game+ playthrough, 4 unknown bytes, then
//! `u32 n` and `n` applied-entitlement ids, ending exactly at the end.

use crate::bytes::Reader;
use crate::formats::northlight;

/// The header's own version word, after the envelope.
const VERSION: u32 = 16;
/// Unknown bytes between the save counter and the slot.
const UNKNOWN_AFTER_COUNTER_LEN: usize = 8;
/// After the jump point: `u64` bundle id.
const BUNDLE_ID_LEN: usize = 8;
/// `u32` return point.
const RETURN_POINT_LEN: usize = 4;
/// Flag bytes (not decoded).
const FLAGS_LEN: usize = 3;
/// `u16` New Game+ playthrough (0 on every corpus header).
const NEW_GAME_PLUS_LEN: usize = 2;
/// Unknown bytes before the entitlement list.
const UNKNOWN_BEFORE_ENTITLEMENTS_LEN: usize = 4;
/// Bytes of one applied-entitlement id (`u32`).
const ENTITLEMENT_LEN: usize = 4;
/// Longest jump point in the corpus: about 110 bytes.
const MAX_JUMP_POINT: usize = 1024;
/// Entitlement ids: at most 7 in the corpus.
const MAX_ENTITLEMENTS: u32 = 256;

pub struct Header {
    pub saved_at: u64,
    pub save_counter: u32,
    pub slot: u8,
    pub play_time_seconds: u32,
    pub jump_point: String,
}

pub fn read(data: &[u8]) -> Option<Header> {
    let envelope = northlight::rmdb(data)?;
    if envelope.version != super::ENVELOPE_VERSION || !envelope.crc_valid {
        return None;
    }
    let mut reader = Reader::at(data, envelope.body);
    if reader.u32()? != VERSION {
        return None;
    }
    let saved_at = reader.u64()?;
    let save_counter = reader.u32()?;
    reader.skip(UNKNOWN_AFTER_COUNTER_LEN)?;
    let slot = reader.u8()?;
    let play_time_seconds = reader.u32()?;
    let len = usize::try_from(reader.u32()?).ok()?;
    if len > MAX_JUMP_POINT {
        return None;
    }
    let jump_point = String::from_utf8_lossy(reader.take(len)?).into_owned();
    reader.skip(
        BUNDLE_ID_LEN
            + RETURN_POINT_LEN
            + FLAGS_LEN
            + NEW_GAME_PLUS_LEN
            + UNKNOWN_BEFORE_ENTITLEMENTS_LEN,
    )?;
    let entitlements = reader.u32()?;
    if entitlements > MAX_ENTITLEMENTS {
        return None;
    }
    reader.skip(entitlements as usize * ENTITLEMENT_LEN)?;
    (reader.remaining() == 0).then_some(Header {
        saved_at,
        save_counter,
        slot,
        play_time_seconds,
        jump_point,
    })
}
