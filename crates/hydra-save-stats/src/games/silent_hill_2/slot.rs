//! `SaveGameData_<n>.sav`: Bloober's `VASb` container. A header with the
//! slot's summary (what the game's load menu shows), then a zlib stream that
//! inflates to a GVAS file of class `/Script/SHProto.SHSaveGame`.
//!
//! Header, little-endian (checked on every real save):
//! - `VASb`, u32 header size (the offset of `YDBx` minus 12), u32
//!   `0xDEAD0001`;
//! - FString class `/Script/SHProto.SHSaveGame`, u32 1;
//! - FString kind (`Autosave` or `SavePoint`), the playthrough id (16 bytes),
//!   i64 save time (`FDateTime` ticks, UTC), u32 (0), u32 thumbnail length
//!   and the thumbnail (0 on PC);
//! - u32 `0xDEAD0001`, i64 play time (`FTimespan` ticks), FString save point
//!   name, u8 `ECombatDifficulty`, u8 `EPuzzlesDifficulty`;
//! - `YDBx`, u32 compressed size (the rest of the file), u32 inflated size,
//!   then the zlib stream.
//!
//! The GVAS holds no tagged root properties: after the class comes a stream
//! of actor and component records, each an FString name, a u32 byte size and
//! that many bytes. The statistics are the record named
//! `StatisticsComponent`: the component's transform (ten doubles), 12 bytes
//! that are the same on every real save, then tagged property lists up to
//! the record's end, each ending in `None` and the object guid flag. The
//! first list is the component's own (`RegisteredEnding`) and has one more
//! u32 0 after it; the others are its value processors' (locked doors,
//! combat, distance, items investigated, items picked up). The record ends
//! within the first 0.5 MB of bodies of up to 6.4 MB, so the body is
//! inflated only as far as the record's end.

use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

use super::GUID_BYTES;
use super::document::{
    Difficulty, Failure, MAX_ACTIONS, MAX_DAMAGE, MAX_KILLS, MAX_MEMOS, MAX_METERS, MAX_WEAPONS,
    SlotKind, Statistics, WeaponKills,
};
use crate::bytes::{self, Reader};
use crate::formats::gvas::{self, Property, Value};

/// The file's first four bytes.
const MAGIC: &[u8] = b"VASb";
/// Offset of the u32 header size, right after the magic.
const HEADER_SIZE_AT: usize = 4;
/// Where the header size counts from: after the magic, the size and the
/// first marker. `YDBx` is this far past the size.
const HEADER_SIZE_FROM: usize = 12;
/// `YDBx`, the u32 compressed size and the u32 inflated size: the bytes
/// between the header and the zlib stream.
const BODY_FIELDS_BYTES: usize = 12;
/// The u32 after the header size, and again after the thumbnail.
const MARKER: u32 = 0xDEAD_0001;
/// The magic in front of the zlib body.
const BODY_MAGIC: &[u8] = b"YDBx";
/// The GVAS save class, in the header and in the inflated body.
const SAVE_CLASS: &str = "/Script/SHProto.SHSaveGame";
/// The u32 after the class; 1 on every real save.
const HEADER_VERSION: u32 = 1;
/// The header is about 150 bytes; a thumbnail would add to it.
const MAX_HEADER_BYTES: usize = 64 * 1024;
/// `ECombatDifficulty` and `EPuzzlesDifficulty`, indexed by the header's u8.
const DIFFICULTIES: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];
/// Real bodies inflate to at most 6.4 MB.
const MAX_INFLATED_BYTES: u32 = 32 << 20;
/// The record ends within the first 0.5 MB of every real body; the body is
/// never inflated past this much.
const MAX_SEARCH_BYTES: usize = 8 << 20;
/// Inflated in steps of this size while looking for the record.
const STEP: usize = 64 * 1024;
/// The record is about 2.5 KB with 68 memos.
const MAX_RECORD_BYTES: usize = 1 << 20;
/// Places the record's name is tried at; real files hold it once, but the
/// same string could also be an object path in an earlier record.
const MAX_RECORD_TRIES: usize = 4;
/// Property lists in the record: the component's own and one per value
/// processor (five on real saves).
const MAX_LISTS: usize = 16;
/// The record's name as an FString: u32 length 20, the name and its NUL.
const RECORD: &[u8] = b"\x14\x00\x00\x00StatisticsComponent\x00";
/// The u32 byte size after the record's name.
const RECORD_SIZE_BYTES: usize = size_of::<u32>();
/// The component's transform: rotation, translation and scale as doubles.
const TRANSFORM_BYTES: usize = 80;
/// The 12 bytes after the transform on every real save.
const AFTER_TRANSFORM: [u8; 12] = [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0x80, 0x3f];
/// The u32 0 after the component's own (first) property list.
const OWN_LIST_TAIL_BYTES: usize = size_of::<u32>();
/// `DistanceTravelled` is in centimetres (Unreal units).
const CM_PER_METER: u64 = 100;

#[derive(Debug, Clone)]
pub struct Header {
    pub kind: SlotKind,
    pub playthrough_id: [u8; GUID_BYTES],
    /// `FDateTime` ticks.
    pub saved_ticks: i64,
    /// `FTimespan` ticks.
    pub play_ticks: i64,
    pub save_point: String,
    pub combat: Option<Difficulty>,
    pub puzzle: Option<Difficulty>,
    /// Offset of the zlib stream.
    pub body_start: usize,
    pub inflated_len: u32,
}

/// The bytes the header takes, from the size field after the magic; `None`
/// when the file is not `VASb` or claims a header far larger than a real
/// one.
pub fn header_len(prefix: &[u8]) -> Option<usize> {
    if prefix.get(..MAGIC.len())? != MAGIC {
        return None;
    }
    let size = usize::try_from(bytes::u32_le(prefix, HEADER_SIZE_AT)?).ok()?;
    let len = size.checked_add(HEADER_SIZE_FROM + BODY_FIELDS_BYTES)?;
    (len <= MAX_HEADER_BYTES).then_some(len)
}

/// Reads and checks the header. `file_len` is the whole file's length; the
/// compressed size must account for the rest of it.
pub fn read_header(prefix: &[u8], file_len: u64) -> Option<Header> {
    let mut reader = Reader::new(prefix);
    if reader.take(MAGIC.len())? != MAGIC {
        return None;
    }
    let body_magic_at = usize::try_from(reader.u32()?)
        .ok()?
        .checked_add(HEADER_SIZE_FROM)?;
    if reader.u32()? != MARKER
        || gvas::fstring(&mut reader)? != SAVE_CLASS
        || reader.u32()? != HEADER_VERSION
    {
        return None;
    }
    let kind = match gvas::fstring(&mut reader)?.as_str() {
        "Autosave" => SlotKind::Autosave,
        "SavePoint" => SlotKind::SavePoint,
        _ => return None,
    };
    let playthrough_id: [u8; GUID_BYTES] = reader.take(GUID_BYTES)?.try_into().ok()?;
    let saved_ticks = reader.i64()?;
    let _unknown = reader.u32()?;
    let thumbnail = usize::try_from(reader.u32()?).ok()?;
    if thumbnail > MAX_HEADER_BYTES {
        return None;
    }
    reader.skip(thumbnail)?;
    if reader.u32()? != MARKER {
        return None;
    }
    let play_ticks = reader.i64()?;
    let save_point = gvas::fstring(&mut reader)?;
    let combat = difficulty(reader.u8()?);
    let puzzle = difficulty(reader.u8()?);
    if reader.pos() != body_magic_at || reader.take(BODY_MAGIC.len())? != BODY_MAGIC {
        return None;
    }
    let compressed = reader.u32()?;
    let inflated_len = reader.u32()?;
    let body_start = reader.pos();
    let rest = file_len.checked_sub(body_start as u64)?;
    if u64::from(compressed) != rest
        || inflated_len > MAX_INFLATED_BYTES
        || saved_ticks <= 0
        || play_ticks < 0
    {
        return None;
    }
    Some(Header {
        kind,
        playthrough_id,
        saved_ticks,
        play_ticks,
        save_point,
        combat,
        puzzle,
        body_start,
        inflated_len,
    })
}

fn difficulty(value: u8) -> Option<Difficulty> {
    DIFFICULTIES.get(usize::from(value)).copied()
}

// ----------------------------------------------------------------- inflate --

/// Inflates a zlib stream on demand into one growing buffer. The input is a
/// prefix of the file; when it runs out, `more` is asked once for the whole
/// file.
struct Inflater {
    state: Box<InflateState>,
    input: Vec<u8>,
    /// Bytes of `input` consumed so far (from the file's start).
    consumed: usize,
    input_complete: bool,
    out: Vec<u8>,
    /// Never inflate past the declared size.
    limit: usize,
    ended: bool,
}

impl Inflater {
    fn new(input: Vec<u8>, start: usize, input_complete: bool, limit: usize) -> Self {
        Self {
            state: InflateState::new_boxed(DataFormat::Zlib),
            input,
            consumed: start,
            input_complete,
            out: Vec::new(),
            limit,
            ended: false,
        }
    }

    /// Inflates until `want` bytes (at most the limit) are out or the stream
    /// ends. `Err` when the stream is broken or the file ends first.
    fn fill(
        &mut self,
        want: usize,
        more: &mut dyn FnMut() -> Option<Vec<u8>>,
    ) -> Result<(), Failure> {
        let want = want.min(self.limit);
        while self.out.len() < want && !self.ended {
            let start = self.out.len();
            let step = (want - start).max(STEP).min(self.limit - start);
            self.out.resize(start + step, 0);
            let input = self.input.get(self.consumed..).unwrap_or_default();
            let result = inflate(
                &mut self.state,
                input,
                &mut self.out[start..],
                MZFlush::None,
            );
            self.consumed += result.bytes_consumed;
            self.out.truncate(start + result.bytes_written);
            let progress = result.bytes_consumed != 0 || result.bytes_written != 0;
            match result.status {
                Ok(MZStatus::StreamEnd) => self.ended = true,
                Ok(_) if progress => {}
                Ok(_) | Err(MZError::Buf) => {
                    // Out of input: read the whole file once.
                    if self.input_complete || self.consumed < self.input.len() {
                        return Err(Failure::Inflate);
                    }
                    let whole = more().ok_or(Failure::Inflate)?;
                    if whole.len() <= self.input.len() {
                        return Err(Failure::Inflate);
                    }
                    self.input = whole;
                    self.input_complete = true;
                }
                Err(_) => return Err(Failure::Inflate),
            }
        }
        Ok(())
    }
}

// -------------------------------------------------------------- statistics --

/// Inflates the body as far as the `StatisticsComponent` record and reads
/// it. `prefix` is a prefix of the file (`complete` when it is all of it).
pub fn statistics(
    prefix: Vec<u8>,
    complete: bool,
    header: &Header,
    more: &mut dyn FnMut() -> Option<Vec<u8>>,
) -> Result<Statistics, Failure> {
    let limit = (header.inflated_len as usize).min(MAX_SEARCH_BYTES);
    let mut body = Inflater::new(prefix, header.body_start, complete, limit);
    body.fill(STEP, more)?;
    let (gvas_header, start) = gvas::read_header_len(&body.out).ok_or(Failure::Payload)?;
    if gvas_header.save_class != SAVE_CLASS {
        return Err(Failure::Payload);
    }

    let ue5 = gvas_header.ue5_version.unwrap_or(0);
    let mut from = start;
    for _ in 0..MAX_RECORD_TRIES {
        let at = loop {
            if let Some(at) = bytes::find(&body.out, RECORD, from) {
                break at;
            }
            if body.ended || body.out.len() >= limit {
                return Err(Failure::Statistics);
            }
            from = body.out.len().saturating_sub(RECORD.len() - 1).max(start);
            body.fill(body.out.len() + STEP, more)?;
        };
        let size_at = at + RECORD.len();
        let record_start = size_at + RECORD_SIZE_BYTES;
        body.fill(record_start, more)?;
        let record_end = bytes::u32_le(&body.out, size_at)
            .and_then(|size| usize::try_from(size).ok())
            .filter(|size| *size <= MAX_RECORD_BYTES)
            .map(|size| (record_start, record_start + size));
        if let Some((record_start, record_end)) = record_end {
            body.fill(record_end, more)?;
            let statistics = body
                .out
                .get(record_start..record_end)
                .and_then(|record| record_properties(record, gvas_header.ue4_version, ue5))
                .and_then(|properties| read(&properties));
            if let Some(statistics) = statistics {
                return Ok(statistics);
            }
        }
        // Not the record, only its name: look past it.
        from = at + 1;
    }
    Err(Failure::Statistics)
}

/// The property lists of the record, all of them, in order. `None` unless
/// they parse cleanly to the record's end.
fn record_properties(record: &[u8], ue4: u32, ue5: u32) -> Option<Vec<Property>> {
    if record.get(TRANSFORM_BYTES..TRANSFORM_BYTES + AFTER_TRANSFORM.len())? != AFTER_TRANSFORM {
        return None;
    }
    let mut pos = TRANSFORM_BYTES + AFTER_TRANSFORM.len();
    let mut properties = Vec::new();
    let mut lists = 0;
    while pos < record.len() {
        if lists >= MAX_LISTS {
            return None;
        }
        let rest = record.get(pos..)?;
        let list = gvas::parse_properties(rest, ue4, ue5, false)?;
        let consumed = rest.len().checked_sub(list.trailing_bytes)?;
        if !list.complete || list.unknown_values != 0 || consumed == 0 {
            return None;
        }
        pos += consumed;
        if lists == 0 {
            if bytes::u32_le(record, pos)? != 0 {
                return None;
            }
            pos += OWN_LIST_TAIL_BYTES;
        }
        properties.extend(list.properties);
        lists += 1;
    }
    (pos == record.len() && lists > 0).then_some(properties)
}

/// The statistics by property name. A known name with an unexpected type or
/// a negative count fails the whole record.
fn read(properties: &[Property]) -> Option<Statistics> {
    let find = |name: &str| {
        properties
            .iter()
            .find(|property| property.array_index == 0 && property.name == name)
    };
    let int = |name: &str, max: u32| -> Option<u32> {
        match find(name) {
            None => Some(0),
            Some(property) if property.type_name.name == "IntProperty" => {
                let value = property.value.as_i64()?;
                Some(u32::try_from(value).ok()?.min(max))
            }
            Some(_) => None,
        }
    };

    let damage = match find("ReceivedDamage") {
        None => 0,
        Some(property) if property.type_name.name == "FloatProperty" => {
            let value = property.value.as_f64().filter(|value| value.is_finite())?;
            if value < 0.0 {
                return None;
            }
            value.round().min(f64::from(MAX_DAMAGE)) as u32
        }
        Some(_) => return None,
    };

    let mut kills_by_weapon: Vec<WeaponKills> = Vec::new();
    if let Some(property) = find("WeaponToKillsMap") {
        let Value::Map(entries) = &property.value else {
            return None;
        };
        for (key, kills) in entries {
            let weapon = key.as_str()?;
            let kills = u32::try_from(kills.as_i64()?).ok()?.min(MAX_KILLS);
            if kills_by_weapon.len() >= MAX_WEAPONS {
                break;
            }
            if let Some(weapon) = super::name_id(weapon)
                && !kills_by_weapon.iter().any(|known| known.weapon == weapon)
            {
                kills_by_weapon.push(WeaponKills { weapon, kills });
            }
        }
        // Most kills first; the map's own order breaks ties.
        kills_by_weapon.sort_by_key(|entry| std::cmp::Reverse(entry.kills));
    }

    let mut memos: Vec<String> = Vec::new();
    if let Some(property) = find("MemosItemsPickedUp") {
        let Value::Array(items) = &property.value else {
            return None;
        };
        for item in items {
            let memo = item.as_str()?;
            if memos.len() >= MAX_MEMOS {
                break;
            }
            if let Some(memo) = super::name_id(memo)
                && !memos.contains(&memo)
            {
                memos.push(memo);
            }
        }
    }

    let distance_cm = int("DistanceTravelled", u32::MAX)?;
    Some(Statistics {
        melee_kills: int("MeleeWeaponKillcount", MAX_KILLS)?,
        ranged_kills: int("RangedWeaponKillcount", MAX_KILLS)?,
        kills_by_weapon,
        shots_fired: int("RangedShootsFired", MAX_ACTIONS)?,
        dodges: int("PerformedDodges", MAX_ACTIONS)?,
        glass_broken: int("BrokenGlass", MAX_KILLS)?,
        healing_items_used: int("HealsApplied", MAX_KILLS)?,
        damage_taken: damage,
        // Rounded to the nearest metre.
        distance_meters: ((u64::from(distance_cm) + CM_PER_METER / 2) / CM_PER_METER)
            .min(u64::from(MAX_METERS)) as u32,
        locked_doors_tried: int("AutoLockedDoorCheckAnimActionPlayedCount", MAX_KILLS)?,
        map_items_investigated: int("MapItemsInvestigated", MAX_ACTIONS)?,
        consumables_picked_up: int("ConsumableItemsPickedUp", MAX_KILLS)?,
        memo_count: memos.len() as u32,
        memos,
    })
}
