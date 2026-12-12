//! Packed binary sections of a Miles Morales slot save (layouts from corpus analysis; every
//! decoder below consumed its section exactly, or matched its stated counts, in all 69 corpus
//! slot saves).

use crate::bytes::{Reader, u32_le};

use super::names::DISTRICTS;

const MAX_ENTRIES: usize = 4096;
/// One (12-byte instance id, u32 type, u32 district) entry of a completed list.
const LIST_ENTRY: usize = 20;
/// Sanity cap on completed lists.
const MAX_COMPLETED: usize = 10_000;
const DISTRICT_COUNT: usize = DISTRICTS.len();

/// `Progression`: u8 version 12, u32 1, u32 hash, u32 XP, u32, u32, u32 (unknown, grows with
/// play in steps of 5), u32 unspent skill points, u32 count, then (u32 name CRC, u8 owned,
/// u8 flags, u8 purchasable, u8 seen) per unlockable.
///
/// The loadout follows: u32 slot count (12), one u64 item config id per slot (little-endian,
/// 0 when empty; the same id is stored big-endian in a hero inventory item), then one f32 per
/// slot, non-zero exactly where an id is set (meaning unknown, not read). A second copy of the
/// id table (equal to the first in most saves), a table of u32 hashes with one flag byte each
/// and a few values follow; their meaning is unknown and they are not read.
pub(super) struct Progression {
    pub xp: u32,
    pub skill_points: u32,
    pub entries: Vec<ProgressionEntry>,
    /// Config id per loadout slot (0 = empty); empty when the table does not decode.
    pub loadout: Vec<u64>,
}

/// Loadout slots seen in the game; a larger count is treated as a different layout.
const MAX_LOADOUT_SLOTS: usize = 32;

pub(super) struct ProgressionEntry {
    pub id: u32,
    pub owned: bool,
    pub flags: u8,
    pub purchasable: bool,
}

pub(super) fn progression(section: &[u8]) -> Option<Progression> {
    let mut reader = Reader::new(section);
    if reader.u8()? != 12 {
        return None;
    }
    reader.skip(8)?;
    let xp = reader.u32()?;
    reader.skip(12)?;
    let skill_points = reader.u32()?;
    let count = reader.u32()? as usize;
    if count > MAX_ENTRIES || count > reader.remaining() / 8 {
        return None;
    }
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let id = reader.u32()?;
        let owned = reader.u8()? == 1;
        let flags = reader.u8()?;
        let purchasable = reader.u8()? == 1;
        reader.u8()?;
        entries.push(ProgressionEntry {
            id,
            owned,
            flags,
            purchasable,
        });
    }
    let loadout = loadout(&mut reader).unwrap_or_default();
    Some(Progression {
        xp,
        skill_points,
        entries,
        loadout,
    })
}

fn loadout(reader: &mut Reader<'_>) -> Option<Vec<u64>> {
    let count = reader.u32()? as usize;
    if count == 0 || count > MAX_LOADOUT_SLOTS || count > reader.remaining() / 12 {
        return None;
    }
    let mut ids = Vec::with_capacity(count);
    for _ in 0..count {
        ids.push(reader.u64()?);
    }
    Some(ids)
}

/// `HeroSystem`: a run of inventories, each (u32 inventory type, u32 length, `TVNI`, u32 item
/// count, items as (u32 item type, u32 length, payload)). The main inventory (type
/// 0x78cb152e) ends with fixed (u64 config id, u32 count) slots after its items.
pub(super) struct Inventories<'a> {
    /// (inventory type, item type, payload) for every item.
    pub items: Vec<(u32, u32, &'a [u8])>,
    /// (inventory type, item count) per inventory, in file order.
    pub blocks: Vec<(u32, u32)>,
    /// Non-empty fixed slots of the main inventory: (config id, count).
    pub slots: Vec<(u64, u32)>,
}

const MAIN_INVENTORY: u32 = 0x78cb_152e;
const MAX_INVENTORIES: usize = 64;

pub(super) fn inventories(section: &[u8]) -> Option<Inventories<'_>> {
    let mut out = Inventories {
        items: Vec::new(),
        blocks: Vec::new(),
        slots: Vec::new(),
    };
    let mut at = 0usize;
    while out.blocks.len() < MAX_INVENTORIES {
        if section.get(at + 8..at + 12) != Some(b"TVNI") {
            break;
        }
        let kind = u32_le(section, at)?;
        let length = u32_le(section, at + 4)? as usize;
        let end = at.checked_add(8)?.checked_add(length)?;
        let block = section.get(at..end)?;
        let mut reader = Reader::at(block, 12);
        let count = reader.u32()? as usize;
        if count > MAX_ENTRIES || count > reader.remaining() / 8 {
            return None;
        }
        for _ in 0..count {
            let item_type = reader.u32()?;
            let len = reader.u32()? as usize;
            let payload = reader.take(len)?;
            out.items.push((kind, item_type, payload));
        }
        out.blocks
            .push((kind, u32::try_from(count).unwrap_or(u32::MAX)));
        if kind == MAIN_INVENTORY {
            while reader.remaining() >= 12 {
                let config = reader.u64()?;
                let value = reader.u32()?;
                if config != 0 && value != 0 {
                    out.slots.push((config, value));
                }
            }
        }
        at = end;
    }
    (!out.blocks.is_empty()).then_some(out)
}

/// Presence mask (two bytes when the first is 0xff), u64 instance id, config id (8 bytes,
/// big-endian), u32 count.
pub(super) fn item_config_and_count(payload: &[u8]) -> Option<(u64, u32)> {
    let mask = if payload.first()? == &0xff { 2 } else { 1 };
    let config = payload.get(mask + 8..mask + 16)?;
    let config = u64::from_be_bytes(config.try_into().ok()?);
    Some((config, u32_le(payload, mask + 16)?))
}

/// A prefab system: a header of `header_words` u32 that ends with (type count, district
/// count, 0, 0): `CollectiblePrefabSystem` is (1, 8, types, districts, 0, 0), the second
/// system (tag 0x4d5e1f34) is (2, -1, 0, 8, types, districts, 0, 0). Then per type (u32 type,
/// u32 0, u32 placed per district), u32 count and the completed prefabs as (12-byte instance
/// id, u32 type, u32 district).
pub(super) struct Prefabs {
    /// placed[type][district]
    pub placed: Vec<[u32; DISTRICT_COUNT]>,
    /// completed[type][district]
    pub completed: Vec<[u32; DISTRICT_COUNT]>,
}

const MAX_PREFAB_TYPES: usize = 64;

pub(super) fn prefabs(section: &[u8], header_words: usize) -> Option<Prefabs> {
    let mut reader = Reader::new(section);
    reader.skip(header_words.saturating_sub(4) * 4)?;
    let types = reader.u32()? as usize;
    let districts = reader.u32()? as usize;
    if types == 0 || types > MAX_PREFAB_TYPES || districts != DISTRICT_COUNT {
        return None;
    }
    reader.skip(8)?;
    let mut placed = vec![[0u32; DISTRICT_COUNT]; types];
    for _ in 0..types {
        let kind = reader.u32()? as usize;
        reader.u32()?;
        for district in 0..districts {
            let value = reader.u32()?;
            if let Some(cell) = placed.get_mut(kind).and_then(|row| row.get_mut(district)) {
                *cell = value;
            }
        }
    }
    let mut completed = vec![[0u32; DISTRICT_COUNT]; types];
    for (kind, district) in completed_list(&mut reader, types, districts)? {
        if let Some(cell) = completed
            .get_mut(kind)
            .and_then(|row| row.get_mut(district))
        {
            *cell = cell.saturating_add(1);
        }
    }
    Some(Prefabs { placed, completed })
}

/// Reads `u32 count` then the (instance id, type, district) entries; types and districts out
/// of range are dropped.
fn completed_list(
    reader: &mut Reader<'_>,
    types: usize,
    districts: usize,
) -> Option<Vec<(usize, usize)>> {
    let count = reader.u32()? as usize;
    if count > MAX_COMPLETED || count > reader.remaining() / LIST_ENTRY {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        reader.skip(12)?;
        let kind = reader.u32()? as usize;
        let district = reader.u32()? as usize;
        if kind < types && district < districts {
            out.push((kind, district));
        }
    }
    Some(out)
}

/// `RandomCrimeSystem` (version 11): u32 version, u32 completed total, u32 type count; per
/// type (u32 type, u32 completed, u32 unknown, f32 best seconds, u8 flag); a spawn table of
/// variable size; at the very end u32 count (= the completed total) and the completed crimes
/// as (12-byte instance id, u32 type, u32 district).
pub(super) struct Crimes {
    pub types: Vec<CrimeType>,
    /// completed per district
    pub by_district: [u32; DISTRICT_COUNT],
    pub completed: u32,
}

pub(super) struct CrimeType {
    pub index: u32,
    pub completed: u32,
    /// Seconds; the game writes 300 (never completed) or -1 (type not in use) as defaults.
    pub best_seconds: f32,
}

const MAX_CRIME_TYPES: usize = 64;

pub(super) fn crimes(section: &[u8]) -> Option<Crimes> {
    let mut reader = Reader::new(section);
    if reader.u32()? != 11 {
        return None;
    }
    let total = reader.u32()? as usize;
    let types = reader.u32()? as usize;
    if types > MAX_CRIME_TYPES || total > MAX_COMPLETED {
        return None;
    }
    let mut out = Crimes {
        types: Vec::with_capacity(types),
        by_district: [0; DISTRICT_COUNT],
        completed: 0,
    };
    for _ in 0..types {
        let index = reader.u32()?;
        let completed = reader.u32()?;
        reader.u32()?;
        let best_seconds = reader.f32()?;
        reader.u8()?;
        out.types.push(CrimeType {
            index,
            completed,
            best_seconds,
        });
    }
    let list_start = section
        .len()
        .checked_sub(4)?
        .checked_sub(total.checked_mul(LIST_ENTRY)?)?;
    if list_start < reader.pos() {
        return None;
    }
    let mut list = Reader::at(section, list_start);
    if list.u32()? as usize != total {
        return None;
    }
    for _ in 0..total {
        list.skip(16)?;
        let district = list.u32()? as usize;
        if let Some(cell) = out.by_district.get_mut(district) {
            *cell = cell.saturating_add(1);
        }
    }
    out.completed = u32::try_from(total).ok()?;
    Some(out)
}

/// `ChallengeSystem` (Spider-Training): u32 version 2, u32 count, then (u32 name CRC,
/// u32 best value, u8 tier, u8 flag).
pub(super) fn challenges(section: &[u8]) -> Option<Vec<(u32, u32, u8)>> {
    let mut reader = Reader::new(section);
    if reader.u32()? != 2 {
        return None;
    }
    let count = reader.u32()? as usize;
    if count > MAX_ENTRIES || count > reader.remaining() / 10 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let id = reader.u32()?;
        let value = reader.u32()?;
        let tier = reader.u8()?;
        reader.u8()?;
        out.push((id, value, tier));
    }
    Some(out)
}

/// `DistrictSystem`: u32 2, u32 district count, one u8 flag per district, one more u8.
pub(super) fn districts(section: &[u8]) -> Option<(u32, bool)> {
    let mut reader = Reader::new(section);
    if reader.u32()? != 2 || reader.u32()? as usize != DISTRICT_COUNT {
        return None;
    }
    let flags = reader.take(DISTRICT_COUNT)?;
    let extra = reader.u8()?;
    let unlocked = flags.iter().filter(|flag| **flag != 0).count();
    Some((u32::try_from(unlocked).ok()?, extra != 0))
}
