//! Story-mode clothes the shops sell, with their in-game names.
//!
//! Generated from nikankad/GtaVEditor `Data/ClothingItems.txt` (Apache-2.0,
//! https://github.com/nikankad/GtaVEditor). The item number is also the item's bit in
//! the wardrobe bitsets; slot 14 means a prop, worn at the given anchor.

use std::sync::OnceLock;

use crate::table_data;

pub type ClothingRow = (u8, u8, u16, i8, u16, u16, &'static str);

/// (character, slot, item, anchor, drawable, texture, name), sorted by (character, slot, item).
pub fn clothing() -> &'static [ClothingRow] {
    static TABLE: OnceLock<Vec<ClothingRow>> = OnceLock::new();
    TABLE.get_or_init(|| {
        table_data::lines(include_str!("data/clothing.tsv"))
            .into_iter()
            .filter_map(|line| {
                let mut parts = line.splitn(7, '\t');
                Some((
                    parts.next()?.parse().ok()?,
                    parts.next()?.parse().ok()?,
                    parts.next()?.parse().ok()?,
                    parts.next()?.parse().ok()?,
                    parts.next()?.parse().ok()?,
                    parts.next()?.parse().ok()?,
                    parts.next()?,
                ))
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_data::test_helpers::{assert_all_lines_parsed, assert_sorted_by_key};

    #[test]
    fn embedded_tables_integrity() {
        let rows = clothing();
        assert_all_lines_parsed(include_str!("data/clothing.tsv"), rows, 1754);
        assert_sorted_by_key(rows, |&(c, s, i, ..)| (c, s, i));
    }
}
