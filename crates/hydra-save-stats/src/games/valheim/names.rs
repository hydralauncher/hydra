//! Names for Valheim ids, generated from two MIT-licensed tables:
//! - github.com/Valheim-Modding/Jotunn `JotunnLib/Documentation/data`
//!   (`prefabs/prefab-list.md`, `objects/item-list.md`,
//!   `pieces/piece-list.md`; generated there from Valheim 1.0.7 and 1.0.12):
//!   prefab names of pieces, containers, items and creatures, and the
//!   English names of their `$` tokens.
//! - github.com/lanchelms/fch-decoder `items.tsv`: per item the highest
//!   upgrade level, the largest stack, and durability at level 1 and per level.

use std::sync::OnceLock;

use crate::table_data;

/// Prefab name and English name (empty when the table has none).
pub fn prefabs() -> &'static [(&'static str, &'static str)] {
    static TABLE: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::str_pairs(include_str!("data/prefabs.tsv")))
}

/// Localisation `$` token and English name.
pub fn tokens() -> &'static [(&'static str, &'static str)] {
    static TABLE: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::str_pairs(include_str!("data/tokens.tsv")))
}

pub type ItemStatRow = (&'static str, u32, u32, f32, f32);

/// (prefab, max_quality, max_stack, durability, durability_per_level).
pub fn item_stats() -> &'static [ItemStatRow] {
    static TABLE: OnceLock<Vec<ItemStatRow>> = OnceLock::new();
    TABLE.get_or_init(|| {
        table_data::lines(include_str!("data/item_stats.tsv"))
            .into_iter()
            .filter_map(|line| {
                let mut parts = line.splitn(5, '\t');
                Some((
                    parts.next()?,
                    parts.next()?.parse().ok()?,
                    parts.next()?.parse().ok()?,
                    parts.next()?.parse().ok()?,
                    parts.next()?.parse().ok()?,
                ))
            })
            .collect()
    })
}
