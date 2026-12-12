//! One character slot (`USER_DATA000`-`USER_DATA009`, 0x280000 bytes after its MD5), read in
//! field order. The slot is a run of fixed blocks and length-prefixed blocks; one wrong length
//! shifts everything after it, so every length is bounded and checked against a known tag
//! (FACE, the tutorial chunk, the NetMan tag) where the format has one.

use crate::bytes::Reader;

const GAITEMS_OLD: usize = 5118;
const GAITEMS: usize = 5120;
/// Slots written by game versions up to this one hold two fewer gaitem records.
const LAST_OLD_GAITEM_VERSION: u32 = 81;

pub(super) const PGD_LEN: usize = 0x1B0;
const SP_EFFECTS: usize = 13;
const CHR_ASM_LEN: usize = 0x58;
const ARM_STYLE_LEN: usize = 0x1C;
const HELD_COMMON: usize = 0xA80;
const HELD_KEY: usize = 0x180;
const STORAGE_COMMON: usize = 0x780;
const STORAGE_KEY: usize = 0x80;
const SPELLS_LEN: usize = 0x74;
const EQUIPPED_ITEMS_LEN: usize = 0x8C;
const GESTURES_EQUIPPED_LEN: usize = 0x18;
const ARMAMENTS_AND_ITEMS_LEN: usize = 0x9C;
const PHYSICS_LEN: usize = 0xC;
const FACE_LEN: usize = 0x12F;
const GESTURES_LEN: usize = 0x100;
const HORSE_LEN: usize = 0x28;
const BLOODSTAIN_LEN: usize = 0x44;
const TROPHY_LEN: usize = 0x34;
const ITEM_HISTORY_LEN: usize = 14_000 * 8;
const TUTORIAL_TAG: u16 = 174;
pub(super) const EVENT_FLAGS_LEN: usize = 0x1BF99F;
const COORDS_LEN: usize = 0x3D;
const NET_MAN_TAG: u32 = 2;
const NET_MAN_LEN: usize = 0x20000;
const WEATHER_LEN: usize = 0xC;
const TIME_LEN: usize = 0xC;
const BASE_VERSION_LEN: usize = 0x10;
const PS5_ACTIVITY_LEN: usize = 0x20;
const DLC_LEN: usize = 0x32;
pub(super) const HASH_LEN: usize = 0x80;

/// Caps on the length-prefixed blocks, from the game's own buffers.
const MAX_LIST: u32 = 0x10000;
const MAX_CHUNK: u32 = 0x10000;
const WORLD_BLOCK_CAPS: [u32; 5] = [0x10000, 0x10000, 0x100000, 0x100000, 0x100000];

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Gaitem {
    pub handle: u32,
    pub item_id: u32,
    /// Ash of War gaitem handle on weapons.
    pub gem_handle: Option<u32>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct InventoryItem {
    pub handle: u32,
    pub quantity: u32,
}

#[derive(Debug, Default)]
pub(super) struct Inventory {
    pub common_count: u32,
    pub common: Vec<InventoryItem>,
    pub key_count: u32,
    pub key: Vec<InventoryItem>,
    pub next_equip_index: u32,
    pub next_acquisition: u32,
}

/// Everything up to and including the event flags. A slot that fails here is not read.
pub(super) struct Head<'a> {
    pub version: u32,
    pub map_id: [u8; 4],
    pub play_time_ms: u64,
    pub gaitems: Vec<Gaitem>,
    pub pgd: &'a [u8],
    pub sp_effects: Vec<(i32, f32)>,
    pub item_ids: &'a [u8],
    /// Gaitem handles of the equipped items, in the same slots as `item_ids`.
    pub item_handles: &'a [u8],
    pub arm_style: &'a [u8],
    pub held: Inventory,
    pub spells: &'a [u8],
    pub equipped_items: &'a [u8],
    pub gestures_equipped: &'a [u8],
    pub projectiles: Vec<(u32, u32)>,
    pub armaments_and_items: &'a [u8],
    pub physics: &'a [u8],
    pub storage: Inventory,
    pub gestures: &'a [u8],
    pub regions: Vec<u32>,
    pub horse: &'a [u8],
    pub has_bloodstain: u8,
    pub bloodstain: &'a [u8],
    pub clear_count: u32,
    pub menu: &'a [u8],
    pub trophy: &'a [u8],
    pub item_history_count: i64,
    pub item_history: &'a [u8],
    pub tutorial_count: u32,
    pub deaths: u32,
    pub post_map_load_chr_type: i32,
    pub in_online_session: u8,
    pub character_type_online: u32,
    pub last_rested_grace: u32,
    pub not_alone: u8,
    pub event_flags: &'a [u8],
    pub event_flags_terminator: u8,
    /// Position right after the event flag terminator.
    pub tail_at: usize,
}

/// Everything after the event flags. Optional: the world blocks before it vary by version.
pub(super) struct Tail<'a> {
    /// WorldGeomMan2: assets taken for good in every map visited. The other world blocks
    /// (field area, enemies and assets near the player, ground decals) reset on rest.
    pub world_geom2: &'a [u8],
    pub coords: &'a [u8],
    pub spawn_point: u32,
    pub weather: &'a [u8],
    pub time: &'a [u8],
    pub base_version: &'a [u8],
    pub steam_id: u64,
    pub ps5_activity: &'a [u8],
    pub dlc: &'a [u8],
    pub hash: &'a [u8],
}

pub(super) fn read_head(data: &[u8]) -> Option<Head<'_>> {
    let mut r = Reader::new(data);
    let version = r.u32()?;
    if version == 0 {
        return None;
    }
    let map_id: [u8; 4] = r.take(4)?.try_into().ok()?;
    let play_time_ms = r.u64()?;
    r.skip(0x10)?;

    let count = if version <= LAST_OLD_GAITEM_VERSION {
        GAITEMS_OLD
    } else {
        GAITEMS
    };
    let mut gaitems = Vec::new();
    for _ in 0..count {
        let handle = r.u32()?;
        let item_id = r.u32()?;
        let mut gem_handle = None;
        match handle >> 28 {
            0x8 => {
                r.skip(8)?;
                gem_handle = Some(r.u32()?);
                r.skip(1)?;
            }
            0x9 => r.skip(8)?,
            _ => {}
        }
        if handle != 0 && handle != u32::MAX {
            gaitems.push(Gaitem {
                handle,
                item_id,
                gem_handle,
            });
        }
    }

    let pgd = r.take(PGD_LEN)?;
    let mut sp_effects = Vec::new();
    for _ in 0..SP_EFFECTS {
        let id = r.i32()?;
        let remaining = r.f32()?;
        r.skip(8)?;
        if id > 0 {
            sp_effects.push((id, remaining));
        }
    }
    r.skip(CHR_ASM_LEN)?; // equip indexes
    let arm_style = r.take(ARM_STYLE_LEN)?;
    let item_ids = r.take(CHR_ASM_LEN)?;
    let item_handles = r.take(CHR_ASM_LEN)?;
    let held = inventory(&mut r, HELD_COMMON, HELD_KEY)?;
    let spells = r.take(SPELLS_LEN)?;
    let equipped_items = r.take(EQUIPPED_ITEMS_LEN)?;
    let gestures_equipped = r.take(GESTURES_EQUIPPED_LEN)?;
    let projectile_count = r.u32()?;
    if projectile_count > MAX_LIST {
        return None;
    }
    let mut projectiles = Vec::new();
    for _ in 0..projectile_count {
        projectiles.push((r.u32()?, r.u32()?));
    }
    let armaments_and_items = r.take(ARMAMENTS_AND_ITEMS_LEN)?;
    let physics = r.take(PHYSICS_LEN)?;
    let face = r.take(FACE_LEN)?;
    if face.get(4..8)? != b"FACE" {
        return None;
    }
    let storage = inventory(&mut r, STORAGE_COMMON, STORAGE_KEY)?;
    let gestures = r.take(GESTURES_LEN)?;
    let region_count = r.u32()?;
    if region_count > MAX_LIST {
        return None;
    }
    let mut regions = Vec::new();
    for _ in 0..region_count {
        regions.push(r.u32()?);
    }
    let horse = r.take(HORSE_LEN)?;
    let has_bloodstain = r.u8()?;
    let bloodstain = r.take(BLOODSTAIN_LEN)?;
    let clear_count = r.u32()?;
    r.skip(4)?;
    let menu = chunk(&mut r)?.1;
    let trophy = r.take(TROPHY_LEN)?;
    let item_history_count = r.i64()?;
    let item_history = r.take(ITEM_HISTORY_LEN)?;
    let (tag, tutorial) = chunk(&mut r)?;
    if tag != TUTORIAL_TAG {
        return None;
    }
    let tutorial_count = crate::bytes::u32_le(tutorial, 0).unwrap_or(0);
    r.skip(3)?;
    let deaths = r.u32()?;
    let post_map_load_chr_type = r.i32()?;
    let in_online_session = r.u8()?;
    let character_type_online = r.u32()?;
    let last_rested_grace = r.u32()?;
    let not_alone = r.u8()?;
    // An event countdown (1 = 10 s) and a per-area random roll: transient, not read.
    r.skip(8)?;
    let event_flags = r.take(EVENT_FLAGS_LEN)?;
    let event_flags_terminator = r.u8()?;

    Some(Head {
        version,
        map_id,
        play_time_ms,
        gaitems,
        pgd,
        sp_effects,
        item_ids,
        item_handles,
        arm_style,
        held,
        spells,
        equipped_items,
        gestures_equipped,
        projectiles,
        armaments_and_items,
        physics,
        storage,
        gestures,
        regions,
        horse,
        has_bloodstain,
        bloodstain,
        clear_count,
        menu,
        trophy,
        item_history_count,
        item_history,
        tutorial_count,
        deaths,
        post_map_load_chr_type,
        in_online_session,
        character_type_online,
        last_rested_grace,
        not_alone,
        event_flags,
        event_flags_terminator,
        tail_at: r.pos(),
    })
}

pub(super) fn read_tail<'a>(data: &'a [u8], head: &Head) -> Option<Tail<'a>> {
    let mut r = Reader::at(data, head.tail_at);
    let mut blocks = [&data[..0]; 5];
    for (block, cap) in blocks.iter_mut().zip(WORLD_BLOCK_CAPS) {
        let size = r.u32()?;
        if size > cap {
            return None;
        }
        *block = r.take(size as usize)?;
    }
    let coords = r.take(COORDS_LEN)?;
    r.skip(2)?;
    let spawn_point = r.u32()?;
    r.skip(4)?;
    // Versions 66 and 67 each added a field before NetMan; find the NetMan tag rather than
    // trusting the version alone, since tools disagree on where the cut-over is.
    let expected = usize::from(head.version >= 66) * 4 + usize::from(head.version >= 67);
    let base = r.pos();
    let extra = [expected, 5, 4, 0, 1]
        .into_iter()
        .find(|&extra| crate::bytes::u32_le(data, base + extra) == Some(NET_MAN_TAG))?;
    r.skip(extra)?;
    r.skip(4 + NET_MAN_LEN)?;
    let weather = r.take(WEATHER_LEN)?;
    let time = r.take(TIME_LEN)?;
    let base_version = r.take(BASE_VERSION_LEN)?;
    let steam_id = r.u64()?;
    let ps5_activity = r.take(PS5_ACTIVITY_LEN)?;
    let dlc = r.take(DLC_LEN)?;
    let hash = r.take(HASH_LEN)?;
    // The rest of the slot holds leftover buffer bytes from earlier saves, not data.
    Some(Tail {
        world_geom2: blocks[3],
        coords,
        spawn_point,
        weather,
        time,
        base_version,
        steam_id,
        ps5_activity,
        dlc,
        hash,
    })
}

fn inventory(r: &mut Reader, common: usize, key: usize) -> Option<Inventory> {
    let common_count = r.u32()?;
    let common = items(r, common)?;
    let key_count = r.u32()?;
    let key = items(r, key)?;
    Some(Inventory {
        common_count,
        common,
        key_count,
        key,
        next_equip_index: r.u32()?,
        next_acquisition: r.u32()?,
    })
}

fn items(r: &mut Reader, capacity: usize) -> Option<Vec<InventoryItem>> {
    let mut items = Vec::new();
    for _ in 0..capacity {
        let item = InventoryItem {
            handle: r.u32()?,
            quantity: r.u32()?,
        };
        // Acquisition sort index, used only for the menu's "order of acquisition".
        r.skip(4)?;
        if item.handle != 0 && item.handle != u32::MAX {
            items.push(item);
        }
    }
    Some(items)
}

/// A `u16 type, u16 version, u32 size` chunk; returns the type and its data.
fn chunk<'a>(r: &mut Reader<'a>) -> Option<(u16, &'a [u8])> {
    let tag = r.u16()?;
    r.skip(2)?;
    let size = r.u32()?;
    if size > MAX_CHUNK {
        return None;
    }
    Some((tag, r.take(size as usize)?))
}
