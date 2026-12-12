//! `savegame-slot-NN_persistent`: the player-wide state, a list of typed
//! records. Every reader checks each count against the bytes left and must
//! end exactly at its record's end, or the record counts as unread.
//!
//! After the envelope and the name (`u32 len`, `persistent`): `u8 scope`
//! (0), `u32` (0), `u32 count`, then `count` records `{ u32 uid low, u32
//! type, u32 size, size bytes }`. Records are looked up by type, not
//! position.

use crate::bytes::Reader;

use super::tables;

/// The scope byte after the name.
const PERSISTENT_SCOPE: u8 = 0;
/// The engine's `VersionData` after its version: four constant `u32` words.
const VERSION_DATA_TAIL_LEN: usize = 16;
/// Bytes of one GID (`u64`).
const GID_LEN: usize = size_of::<u64>();
/// `PlayerProperties` object versions read; fields are gated at 19, 20 and
/// 21 (21 on every corpus save).
const PLAYER_MIN_VERSION: u32 = 19;
const PLAYER_MAX_VERSION: u32 = 21;
/// From this version the player record has the previous location.
const PREVIOUS_LOCATION_SINCE: u32 = 19;
/// From this version it has a second byte after Control Points upgraded.
const SECOND_UPGRADE_BYTE_SINCE: u32 = 20;
/// From this version it has the spent ability points' high-water mark.
const SPENT_HIGH_WATER_SINCE: u32 = 21;
/// Bytes of one enemy type id (`u32`).
const ENEMY_TYPE_LEN: usize = size_of::<u32>();
/// One UI tag: `{ u32, u64, u32 }`.
const UI_TAG_LEN: usize = 16;
/// `MissionManager` object version, and each mission's.
const MISSION_MANAGER_VERSION: u32 = 3;
const MISSION_VERSION: u32 = 4;
/// A mission's state when completed.
const MISSION_COMPLETED: u32 = 2;
/// From this alert-timer version the timer ends with a `u8`.
const ALERT_TIMER_FLAG_SINCE: u32 = 2;
/// `Inventory` object version.
const INVENTORY_VERSION: u32 = 4;
/// One held item: 32 bytes, its GID at byte 4.
const ITEM_LEN: usize = 32;
const ITEM_GID_OFFSET: usize = 4;
/// One active persisting item: 16 bytes, its GID first.
const ACTIVE_ITEM_LEN: usize = 16;
/// One equipped item.
const EQUIPPED_ITEM_LEN: usize = 12;
/// `Outfit` object version.
const OUTFIT_VERSION: u32 = 3;
/// One outfit entry: 12 bytes, `u32` id at byte 4 and `u32` status at
/// byte 8.
const OUTFIT_ENTRY_LEN: usize = 12;
const OUTFIT_ID_OFFSET: usize = 4;
const OUTFIT_STATUS_OFFSET: usize = 8;
/// Records in a real file: 11.
const MAX_RECORDS: u32 = 64;
/// Longest string in the corpus: about 90 bytes.
const MAX_STRING: usize = 1024;
/// Missions in the corpus: at most 65; steps per mission at most a few
/// dozen.
const MAX_MISSIONS: u32 = 4096;
const MAX_STEPS: u32 = 1024;
/// Bytes of one mission step.
const STEP_LEN: usize = 44;
/// Distinct collectibles kept to count; the corpus has at most 384.
const MAX_COLLECTIBLES: usize = 65_536;
/// Control Points kept; the schema counts at most 1024.
const MAX_CONTROL_POINTS: usize = 4096;
/// Outfit entries read: every corpus save lists 12.
const MAX_OUTFITS: usize = 64;

/// The records the document uses, each as raw bytes.
pub struct Records<'a> {
    pub player: Option<&'a [u8]>,
    pub missions: Option<&'a [u8]>,
    pub inventory: Option<&'a [u8]>,
    pub outfit: Option<&'a [u8]>,
}

/// The record list starting at `body` (after the envelope). `None` unless
/// the name is `persistent`, the scope byte is 0 and the records end
/// exactly at the end of the file.
pub fn records(data: &[u8], body: usize) -> Option<Records<'_>> {
    let mut reader = Reader::at(data, body);
    if string(&mut reader)? != b"persistent" || reader.u8()? != PERSISTENT_SCOPE {
        return None;
    }
    reader.u32()?;
    let count = reader.u32()?;
    if count > MAX_RECORDS {
        return None;
    }
    let mut found = Records {
        player: None,
        missions: None,
        inventory: None,
        outfit: None,
    };
    for _ in 0..count {
        reader.u32()?;
        let kind = reader.u32()?;
        let size = usize::try_from(reader.u32()?).ok()?;
        let bytes = reader.take(size)?;
        let slot = match kind {
            tables::PLAYER_PROPERTIES => &mut found.player,
            tables::MISSION_MANAGER => &mut found.missions,
            tables::INVENTORY => &mut found.inventory,
            tables::OUTFIT => &mut found.outfit,
            _ => continue,
        };
        // A type twice is not a file the game wrote.
        if slot.replace(bytes).is_some() {
            return None;
        }
    }
    (reader.remaining() == 0).then_some(found)
}

/// `u32 len` and that many bytes.
pub fn string<'a>(reader: &mut Reader<'a>) -> Option<&'a [u8]> {
    let len = usize::try_from(reader.u32()?).ok()?;
    if len > MAX_STRING {
        return None;
    }
    reader.take(len)
}

/// Skips `count` elements of `size` bytes after checking they fit.
fn skip_array(reader: &mut Reader, size: usize) -> Option<u32> {
    let count = reader.u32()?;
    reader.skip(usize::try_from(count).ok()?.checked_mul(size)?)?;
    Some(count)
}

/// The engine's `VersionData`: the object version and four constant words.
fn version_data(reader: &mut Reader) -> Option<u32> {
    let version = reader.u32()?;
    reader.skip(VERSION_DATA_TAIL_LEN)?;
    Some(version)
}

/// `u32 version, u32 value`.
fn osp_int(reader: &mut Reader) -> Option<u32> {
    reader.u32()?;
    reader.u32()
}

pub struct Player {
    pub source: u64,
    pub ability_points_unspent: u32,
    pub ability_points_spent: u32,
    pub ability_points_total: u32,
    pub collectibles: u32,
    /// The sector string of each unlocked Control Point.
    pub control_point_sectors: Vec<String>,
}

/// `PlayerProperties`, object versions 19 to 21 (21 on every corpus save;
/// fields are gated at 19, 20 and 21).
pub fn player(record: &[u8]) -> Option<Player> {
    let mut reader = Reader::new(record);
    let version = version_data(&mut reader)?;
    if !(PLAYER_MIN_VERSION..=PLAYER_MAX_VERSION).contains(&version) {
        return None;
    }
    let source = reader.u64()?;
    let unspent = reader.u32()?;
    skip_array(&mut reader, GID_LEN)?; // sectors visited
    skip_array(&mut reader, ENEMY_TYPE_LEN)?; // enemy types
    reader.u64()?; // current sector
    let collectibles = distinct_gids(&mut reader)?;
    let points = reader.u32()?;
    let mut sectors = Vec::new();
    for _ in 0..points {
        reader.u64()?;
        reader.u32()?;
        string(&mut reader)?; // world
        let sector = string(&mut reader)?;
        string(&mut reader)?; // name
        if sectors.len() < MAX_CONTROL_POINTS {
            sectors.push(String::from_utf8_lossy(sector).to_ascii_lowercase());
        }
    }
    reader.u64()?; // last used Control Point
    reader.u32()?; // UI tags: version, then { u32, u64, u32 }
    skip_array(&mut reader, UI_TAG_LEN)?;
    osp_int(&mut reader)?; // progression level
    skip_array(&mut reader, GID_LEN)?; // found locations
    reader.u64()?; // current location
    if version >= PREVIOUS_LOCATION_SINCE {
        reader.u64()?; // previous location
    }
    let spent = reader.u32()?;
    if version >= SPENT_HIGH_WATER_SINCE {
        reader.u32()?; // spent high-water mark
    }
    osp_int(&mut reader)?; // level
    let total = osp_int(&mut reader)?;
    reader.u8()?; // Control Points upgraded
    if version >= SECOND_UPGRADE_BYTE_SINCE {
        reader.u8()?;
    }
    (reader.remaining() == 0).then_some(Player {
        source,
        ability_points_unspent: unspent,
        ability_points_spent: spent,
        ability_points_total: total,
        collectibles,
        control_point_sectors: sectors,
    })
}

/// A GID array's distinct entries, counted.
fn distinct_gids(reader: &mut Reader) -> Option<u32> {
    let count = usize::try_from(reader.u32()?).ok()?;
    let bytes = reader.take(count.checked_mul(GID_LEN)?)?;
    if count > MAX_COLLECTIBLES {
        return None;
    }
    let mut gids: Vec<u64> = bytes
        .as_chunks::<GID_LEN>()
        .0
        .iter()
        .map(|gid| u64::from_le_bytes(*gid))
        .collect();
    gids.sort_unstable();
    gids.dedup();
    u32::try_from(gids.len()).ok()
}

/// `MissionManager` (version 3, each mission version 4): the distinct
/// missions that are not Bureau Alerts and whose state is 2 (completed).
pub fn missions_completed(record: &[u8]) -> Option<u32> {
    let mut reader = Reader::new(record);
    if version_data(&mut reader)? != MISSION_MANAGER_VERSION {
        return None;
    }
    let count = reader.u32()?;
    if count > MAX_MISSIONS {
        return None;
    }
    let mut completed: Vec<u64> = Vec::new();
    for _ in 0..count {
        if reader.u32()? != MISSION_VERSION {
            return None;
        }
        let gid = reader.u64()?;
        let steps = reader.u32()?;
        if steps > MAX_STEPS {
            return None;
        }
        reader.skip(usize::try_from(steps).ok()?.checked_mul(STEP_LEN)?)?;
        let state = reader.u32()?;
        reader.u8()?; // active
        let alert = reader.u8()?;
        reader.u32()?; // alert duration
        string(&mut reader)?;
        reader.u64()?;
        string(&mut reader)?;
        string(&mut reader)?;
        reader.u64()?;
        if alert == 0 && state == MISSION_COMPLETED {
            completed.push(gid);
        }
    }
    reader.u64()?; // current alert mission
    let timer = reader.u32()?;
    reader.u32()?; // time left
    if timer >= ALERT_TIMER_FLAG_SINCE {
        reader.u8()?;
    }
    skip_array(&mut reader, GID_LEN)?; // blocked alert missions
    if reader.remaining() != 0 {
        return None;
    }
    completed.sort_unstable();
    completed.dedup();
    u32::try_from(completed.len()).ok()
}

pub struct Inventory {
    /// Item GIDs held.
    pub items: Vec<u64>,
    /// "Active persisting items": powers and skill upgrades.
    pub active: Vec<u64>,
}

/// `Inventory`, object version 4 (bare, no `VersionData`).
pub fn inventory(record: &[u8]) -> Option<Inventory> {
    let mut reader = Reader::new(record);
    if reader.u32()? != INVENTORY_VERSION {
        return None;
    }
    let count = usize::try_from(reader.u32()?).ok()?;
    let entries = reader.take(count.checked_mul(ITEM_LEN)?)?;
    let items = entries
        .as_chunks::<ITEM_LEN>()
        .0
        .iter()
        .filter_map(|entry| {
            let gid = entry.get(ITEM_GID_OFFSET..ITEM_GID_OFFSET + GID_LEN)?;
            gid.try_into().ok().map(u64::from_le_bytes)
        })
        .collect();
    reader.u32()?; // equipped weapon index
    let count = usize::try_from(reader.u32()?).ok()?;
    let entries = reader.take(count.checked_mul(ACTIVE_ITEM_LEN)?)?;
    let active = entries
        .as_chunks::<ACTIVE_ITEM_LEN>()
        .0
        .iter()
        .filter_map(|entry| {
            entry
                .get(..GID_LEN)?
                .try_into()
                .ok()
                .map(u64::from_le_bytes)
        })
        .collect();
    skip_array(&mut reader, EQUIPPED_ITEM_LEN)?; // equipped items
    reader.u8()?;
    (reader.remaining() == 0).then_some(Inventory { items, active })
}

pub struct OutfitRecord {
    pub current: u32,
    /// Outfit id and status (0 locked).
    pub outfits: Vec<(u32, u32)>,
}

/// `Outfit`, object version 3.
pub fn outfits(record: &[u8]) -> Option<OutfitRecord> {
    let mut reader = Reader::new(record);
    if version_data(&mut reader)? != OUTFIT_VERSION {
        return None;
    }
    let current = reader.u32()?;
    reader.u32()?; // script override
    let count = usize::try_from(reader.u32()?).ok()?;
    let entries = reader.take(count.checked_mul(OUTFIT_ENTRY_LEN)?)?;
    let outfits = entries
        .as_chunks::<OUTFIT_ENTRY_LEN>()
        .0
        .iter()
        .take(MAX_OUTFITS)
        .filter_map(|entry| {
            let id = entry.get(OUTFIT_ID_OFFSET..OUTFIT_STATUS_OFFSET)?;
            let status = entry.get(OUTFIT_STATUS_OFFSET..OUTFIT_ENTRY_LEN)?;
            Some((
                u32::from_le_bytes(id.try_into().ok()?),
                u32::from_le_bytes(status.try_into().ok()?),
            ))
        })
        .collect();
    (reader.remaining() == 0).then_some(OutfitRecord { current, outfits })
}
