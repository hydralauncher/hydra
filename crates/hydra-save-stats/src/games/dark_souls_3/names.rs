//! English names of item ids, without their category bits.
//!
//! Generated from darthdemono/sl2-analyzer `db_ds3/{weapons,bolts,armors,rings,goods,spells}.json`
//! (Apache-2.0, Copyright 2026 Jubair Hasan (DarthDemono); its names come from soulsmods/Paramdex),
//! plus the rows of The-Grand-Archives Dark-Souls-III-CT-TGA `ITEM_ID` list that sl2-analyzer
//! lacks (Estus and Ashen Estus levels, covenant emblems, gesture items, a few armour pieces;
//! names are facts). Where the two disagree on a spelling, the in-game English wins. Debug
//! items are left out. Weapon rows are kept per infusion at +0, since the game names infused
//! weapons irregularly ("Sharp Lothric Sword" for Lothric Knight Sword).

use std::sync::OnceLock;

use crate::table_data;

pub fn weapons() -> &'static [(u32, &'static str)] {
    static TABLE: OnceLock<Vec<(u32, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::u32_str(include_str!("data/weapons.tsv")))
}

pub fn armor() -> &'static [(u32, &'static str)] {
    static TABLE: OnceLock<Vec<(u32, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::u32_str(include_str!("data/armor.tsv")))
}

pub fn rings() -> &'static [(u32, &'static str)] {
    static TABLE: OnceLock<Vec<(u32, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::u32_str(include_str!("data/rings.tsv")))
}

pub fn goods() -> &'static [(u32, &'static str)] {
    static TABLE: OnceLock<Vec<(u32, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::u32_str(include_str!("data/goods.tsv")))
}

pub const GESTURES: [&str; 33] = [
    "Point forward",
    "Point up",
    "Point down",
    "Wave",
    "Beckon",
    "Call over",
    "Welcome",
    "Applause",
    "Quiet Resolve",
    "Jump for joy",
    "Joy",
    "Rejoice",
    "Hurrah!",
    "Praise the Sun",
    "My thanks!",
    "Bow",
    "Proper bow",
    "Dignified bow",
    "Duel bow",
    "Legion Etiquette",
    "Darkmoon Loyalty",
    "By my sword",
    "Prayer",
    "Silent Ally",
    "Rest",
    "Collapse",
    "Patches Squat",
    "Prostration",
    "Toast",
    "Sleep",
    "Curl up",
    "Stretch out",
    "Path of the Dragon",
];

pub fn lookup(table: &[(u32, &'static str)], id: u32) -> Option<&'static str> {
    table
        .binary_search_by_key(&id, |&(key, _)| key)
        .ok()
        .and_then(|index| table.get(index))
        .map(|&(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_data::test_helpers::{assert_all_lines_parsed, assert_sorted_by_key};

    #[test]
    fn embedded_tables_integrity() {
        for (raw, loaded, expected) in [
            (include_str!("data/weapons.tsv"), weapons(), 2457),
            (include_str!("data/armor.tsv"), armor(), 399),
            (include_str!("data/rings.tsv"), rings(), 126),
            (include_str!("data/goods.tsv"), goods(), 420),
        ] {
            assert_all_lines_parsed(raw, loaded, expected);
            assert_sorted_by_key(loaded, |&(id, _)| id);
        }
    }
}
