//! Name tables generated from public data; do not edit by hand.
//!
//! - Item display names (en-us), item categories and fixed qualities:
//!   CyberCAT-SimpleGUI `CP2077SaveEditor/Resources/DisplayNames.json` and
//!   `ItemClasses.json`, perk names: `Perks.json`, fast-travel point records:
//!   `FastTravel.json` (github.com/Deweh/CyberCAT-SimpleGUI at
//!   ae454ebfcc664601b253064636593d4f35d24b0b, MIT, notice below). Names longer
//!   than 96 characters are shard texts and are left out.
//! - Attachment slot record names: CDPR-Modding-Documentation/Cyberpunk-Tweaks
//!   `attachment_slot/*.tweak` at 0f39f780c92ca389f97fc19cb5ba3c10ba32dd7d (record names
//!   only, as facts).
//! - Quest titles: RED Modding wiki "Reference: Quest Ids"
//!   (wiki.redmodding.org, journal quest data, facts). A save lists quest ids
//!   (`q001`); a title belongs to an id when its journal quest is named the
//!   id or starts with the id and `_` (`q001_intro`).
//! - Fast-travel names: cyberscript77 wiki `fasttravel-position.md` (marker
//!   names, facts), joined to `FastTravel.json` by marker ref; kept only for
//!   records with their own marker whose name the Fandom district lists also
//!   give word for word.
//!
//! TweakDB ids are CRC-32 of the record name plus its length in bits 32..40.
//!
//! MIT License
//!
//! Copyright (c) 2021 DeweySalt
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.

use std::sync::OnceLock;

use crate::table_data;

pub const ITEM_KINDS: [&str; 12] = [
    "Clothing",
    "General",
    "Weapon",
    "Cyberware",
    "ItemRecipe",
    "Item",
    "WeaponMod",
    "Part",
    "Consumable",
    "Gadget",
    "UIGlamdocCustomizationItem",
    "WeaponItem",
];

pub const ITEM_QUALITIES: [&str; 11] = [
    "Common",
    "CommonPlus",
    "Uncommon",
    "UncommonPlus",
    "Rare",
    "RarePlus",
    "Epic",
    "EpicPlus",
    "Legendary",
    "LegendaryPlus",
    "LegendaryPlusPlus",
];

pub static ITEM_INFO: &[u8] = include_bytes!("data/item_info.bin");

pub static ITEM_NAMES: &str = include_str!("data/item_names.txt");

pub fn item_ids() -> &'static [u64] {
    static TABLE: OnceLock<Vec<u64>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::u64_le(include_bytes!("data/item_ids.bin")))
}

pub fn item_name_ends() -> &'static [u32] {
    static TABLE: OnceLock<Vec<u32>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::u32_le(include_bytes!("data/item_name_ends.bin")))
}

pub fn perk_names() -> &'static [(&'static str, &'static str)] {
    static TABLE: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::str_pairs(include_str!("data/perk_names.tsv")))
}

pub fn fast_travel_points() -> &'static [(u64, &'static str, bool)] {
    static TABLE: OnceLock<Vec<(u64, &'static str, bool)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        table_data::lines(include_str!("data/fast_travel_points.tsv"))
            .into_iter()
            .filter_map(|line| {
                let mut parts = line.splitn(3, '\t');
                let id = parts.next()?.parse().ok()?;
                let expansion = parts.next()? == "1";
                let name = parts.next()?;
                Some((id, name, expansion))
            })
            .collect()
    })
}

pub fn fast_travel_names() -> &'static [(u64, &'static str)] {
    static TABLE: OnceLock<Vec<(u64, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::u64_str(include_str!("data/fast_travel_names.tsv")))
}

pub fn quest_titles() -> &'static [(&'static str, &'static str)] {
    static TABLE: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::str_pairs(include_str!("data/quest_titles.tsv")))
}

pub fn attachment_slots() -> &'static [(u64, &'static str)] {
    static TABLE: OnceLock<Vec<(u64, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::u64_str(include_str!("data/attachment_slots.tsv")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_data::test_helpers::{assert_all_lines_parsed, assert_sorted_by_key};

    #[test]
    fn embedded_tables_integrity() {
        assert_eq!(include_bytes!("data/item_ids.bin").len(), 11462 * 8);
        assert_eq!(include_bytes!("data/item_name_ends.bin").len(), 11462 * 4);
        assert_eq!(ITEM_INFO.len(), 11462);

        let ids = item_ids();
        let ends = item_name_ends();
        assert_eq!(ids.len(), 11462);
        assert_eq!(ends.len(), 11462);
        assert_sorted_by_key(ids, |&id| id);
        assert_sorted_by_key(ends, |&end| end);
        assert_eq!(*ends.last().unwrap() as usize, ITEM_NAMES.len());
        assert!(
            ends.iter()
                .all(|&end| ITEM_NAMES.is_char_boundary(end as usize))
        );
        assert!(ITEM_INFO.iter().all(|&info| {
            usize::from(info & 0x0f) <= ITEM_KINDS.len()
                && usize::from(info >> 4) <= ITEM_QUALITIES.len()
        }));

        let perks = perk_names();
        assert_all_lines_parsed(include_str!("data/perk_names.tsv"), perks, 191);
        assert_sorted_by_key(perks, |&(k, _)| k);

        let raw_ft = include_str!("data/fast_travel_points.tsv");
        let ft = fast_travel_points();
        assert_all_lines_parsed(raw_ft, ft, 232);
        assert_sorted_by_key(ft, |&(id, ..)| id);
        assert!(
            table_data::lines(raw_ft)
                .into_iter()
                .all(|line| matches!(line.split('\t').nth(1), Some("0" | "1")))
        );

        let ft_names = fast_travel_names();
        assert_all_lines_parsed(include_str!("data/fast_travel_names.tsv"), ft_names, 108);
        assert_sorted_by_key(ft_names, |&(id, _)| id);

        let quests = quest_titles();
        assert_all_lines_parsed(include_str!("data/quest_titles.tsv"), quests, 310);
        assert_sorted_by_key(quests, |&(k, _)| k);

        let slots = attachment_slots();
        assert_all_lines_parsed(include_str!("data/attachment_slots.tsv"), slots, 164);
        assert_sorted_by_key(slots, |&(id, _)| id);
    }
}
