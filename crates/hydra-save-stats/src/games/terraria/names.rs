//! Display names for the game's raw ids, generated from the Terraria Wiki ID tables
//! (https://terraria.wiki.gg/wiki/Item_IDs, /Prefix_IDs, /Buff_IDs, /Wall_IDs and
//! /Tile_IDs/Part1 to Part9; wiki content is CC BY-SA 3.0, only the id-to-name facts are used).
//! Read 2026-12-08, covering 1.4.5.8: items 1-6195, prefixes 1-97, buffs 1-400, walls 1-366,
//! tiles 0-753 (tiles carry the game's internal names: one tile id spans many items). Platform
//! notes such as "(Desktop, Console and Mobile versions)" are stripped; items and buffs with no
//! official name keep the internal name. The Item IDs page also gives each item's internal name
//! (the key Journey research is saved under) and the item each pre-1.3 negative network id
//! became. Cross-checked against TEdit's `Data/items.json` (MS-PL): the internal names agree
//! but one renamed placeholder; 27 display names differ, mostly where the game renamed an item.

use std::sync::OnceLock;

use crate::table_data;

pub fn item(id: i32) -> Option<&'static str> {
    static TABLE: OnceLock<Vec<&'static str>> = OnceLock::new();
    lookup(
        TABLE.get_or_init(|| table_data::lines(include_str!("data/items.txt"))),
        id,
    )
}

pub fn prefix(id: u8) -> Option<&'static str> {
    static TABLE: OnceLock<Vec<&'static str>> = OnceLock::new();
    lookup(
        TABLE.get_or_init(|| table_data::lines(include_str!("data/prefixes.txt"))),
        i32::from(id),
    )
}

pub fn buff(id: i32) -> Option<&'static str> {
    static TABLE: OnceLock<Vec<&'static str>> = OnceLock::new();
    lookup(
        TABLE.get_or_init(|| table_data::lines(include_str!("data/buffs.txt"))),
        id,
    )
}

pub fn tile(id: u16) -> Option<&'static str> {
    static TABLE: OnceLock<Vec<&'static str>> = OnceLock::new();
    lookup(
        TABLE.get_or_init(|| table_data::lines(include_str!("data/tiles.txt"))),
        i32::from(id),
    )
}

pub fn wall(id: u16) -> Option<&'static str> {
    static TABLE: OnceLock<Vec<&'static str>> = OnceLock::new();
    lookup(
        TABLE.get_or_init(|| table_data::lines(include_str!("data/walls.txt"))),
        i32::from(id),
    )
}

/// `ItemID` from the internal name Journey research is saved under.
pub fn item_by_key(key: &str) -> Option<i32> {
    static TABLE: OnceLock<Vec<(&'static str, u16)>> = OnceLock::new();
    let table = TABLE.get_or_init(|| table_data::str_u16(include_str!("data/item_keys.tsv")));
    let index = table.binary_search_by(|(probe, _)| probe.cmp(&key)).ok()?;
    table.get(index).map(|(_, id)| i32::from(*id))
}

/// Turns a pre-1.3 negative network id into the item it became (`ItemID.FromNetId`).
pub fn net_item(id: i32) -> i32 {
    if id >= 0 {
        return id;
    }
    let mapped = usize::try_from(id.unsigned_abs())
        .ok()
        .and_then(|index| LEGACY_ITEMS.get(index));
    mapped.map_or(id, |&item| i32::from(item))
}

fn lookup(table: &[&'static str], id: i32) -> Option<&'static str> {
    let name = *table.get(usize::try_from(id).ok()?)?;
    (!name.is_empty()).then_some(name)
}

/// Item for each pre-1.3 network id, index = -id (0 unused).
static LEGACY_ITEMS: [u16; 49] = [
    0, 3521, 3520, 3519, 3518, 3517, 3516, 3515, 3514, 3513, 3512, 3511, 3510, 3509, 3508, 3507,
    3506, 3505, 3504, 3769, 3768, 3767, 3766, 3765, 3764, 3503, 3502, 3501, 3500, 3499, 3498, 3497,
    3496, 3495, 3494, 3493, 3492, 3491, 3490, 3489, 3488, 3487, 3486, 3485, 3484, 3483, 3482, 3481,
    3480,
];
