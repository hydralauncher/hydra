//! Item display names and rarity, generated from bg3.wiki item pages: the
//! `Equipment page`, `Weapon page` and `Misc item page` infoboxes, whose
//! `uuid` (root template) and `stats` fields map to the page name and its
//! `rarity`. Facts only (bg3.wiki text is CC BY-NC-SA 4.0 / CC BY-SA 4.0; no
//! descriptions copied). Keys that name more than one item are left out.

use std::sync::OnceLock;

use super::document::Rarity;
use crate::table_data;

fn parse_rarity(code: &str) -> Option<Rarity> {
    match code {
        "C" => Some(Rarity::Common),
        "U" => Some(Rarity::Uncommon),
        "R" => Some(Rarity::Rare),
        "V" => Some(Rarity::VeryRare),
        "L" => Some(Rarity::Legendary),
        "S" => Some(Rarity::Story),
        _ => None,
    }
}

fn names() -> &'static [(&'static str, Option<Rarity>)] {
    static TABLE: OnceLock<Vec<(&'static str, Option<Rarity>)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        table_data::lines(include_str!("data/names.tsv"))
            .into_iter()
            .filter_map(|line| {
                let (name, rarity) = line.split_once('\t')?;
                Some((name, parse_rarity(rarity)))
            })
            .collect()
    })
}

fn templates() -> &'static [u128] {
    static TABLE: OnceLock<Vec<u128>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::u128_le(include_bytes!("data/templates.bin")))
}

fn template_names() -> &'static [u16] {
    static TABLE: OnceLock<Vec<u16>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::u16_le(include_bytes!("data/template_names.bin")))
}

fn by_id_table() -> &'static [(&'static str, u16)] {
    static TABLE: OnceLock<Vec<(&'static str, u16)>> = OnceLock::new();
    TABLE.get_or_init(|| table_data::str_u16(include_str!("data/by_id.tsv")))
}

fn name_at(index: u16) -> Option<(&'static str, Option<Rarity>)> {
    names().get(usize::from(index)).copied()
}

/// Looks up a root template UUID in its text form.
pub fn by_template(uuid: &str) -> Option<(&'static str, Option<Rarity>)> {
    if uuid.len() != 36 {
        return None;
    }
    let hex: String = uuid.chars().filter(|c| *c != '-').collect();
    let key = u128::from_str_radix(&hex, 16).ok()?;
    let at = templates().binary_search(&key).ok()?;
    template_names().get(at).and_then(|index| name_at(*index))
}

/// Looks up a stats id.
pub fn by_id(id: &str) -> Option<(&'static str, Option<Rarity>)> {
    let table = by_id_table();
    let at = table.binary_search_by(|entry| entry.0.cmp(id)).ok()?;
    table.get(at).and_then(|entry| name_at(entry.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_data::test_helpers::{assert_all_lines_parsed, assert_sorted_by_key};

    #[test]
    fn embedded_tables_integrity() {
        let raw_names = include_str!("data/names.tsv");
        let loaded_names = names();
        assert_all_lines_parsed(raw_names, loaded_names, 3926);
        assert!(loaded_names.iter().all(|(name, _)| !name.is_empty()));
        assert!(table_data::lines(raw_names).into_iter().all(|line| {
            let Some((_, code)) = line.split_once('\t') else {
                return false;
            };
            code.is_empty() || parse_rarity(code).is_some()
        }));

        assert_eq!(include_bytes!("data/templates.bin").len(), 4185 * 16);
        assert_eq!(include_bytes!("data/template_names.bin").len(), 4185 * 2);
        let tpl = templates();
        let tpl_names = template_names();
        assert_eq!(tpl.len(), 4185);
        assert_eq!(tpl_names.len(), 4185);
        assert_sorted_by_key(tpl, |&id| id);
        assert!(tpl_names.iter().all(|&idx| name_at(idx).is_some()));

        let ids = by_id_table();
        assert_all_lines_parsed(include_str!("data/by_id.tsv"), ids, 1235);
        assert_sorted_by_key(ids, |&(id, _)| id);
        assert!(ids.iter().all(|&(_, idx)| name_at(idx).is_some()));
    }
}
