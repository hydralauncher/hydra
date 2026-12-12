//! Name lookups. Ids not listed stay raw in the document. The tables are
//! generated into `tables.rs` from the game's own text (sources in its
//! header).

use super::tables;

/// Looks `id` up in a table sorted by id.
pub fn lookup(table: &'static [(u32, &'static str)], id: u32) -> Option<&'static str> {
    table
        .binary_search_by_key(&id, |&(key, _)| key)
        .ok()
        .and_then(|index| table.get(index))
        .map(|&(_, name)| name)
}

/// Bag item, equipment, drink, soak, spell, spirit or relic.
pub fn item(id: u32) -> Option<&'static str> {
    lookup(tables::ITEMS, id)
}

/// Armor and headgear ids read `1SSTP` (set, tier, piece). Tiers of a piece
/// mostly share one name and the name tables keep each name once, so an
/// unlisted tier takes the nearest lower tier's name.
pub fn armor(id: u32) -> Option<&'static str> {
    let tier = id / 10 % 10;
    (0..=tier)
        .rev()
        .find_map(|lower| item(id - (tier - lower) * 10))
}

/// Spirits keep their name through upgrades (`id` = base + 100 * level).
pub fn spirit(id: u32, base_id: u32) -> Option<&'static str> {
    item(id).or_else(|| item(base_id))
}
