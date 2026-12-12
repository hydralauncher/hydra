//! Lightweight parsers for static lookup tables embedded with `include_str!` /
//! `include_bytes!`. Keeping large generated name dictionaries out of `.rs`
//! source cuts `hydra-save-stats` compile time and `.rlib` size without
//! changing runtime output (each table parses lazily once via `OnceLock`,
//! slicing `&'static str` directly out of the binary's read-only data section).

#![allow(dead_code)]

pub(crate) fn lines(raw: &'static str) -> Vec<&'static str> {
    let raw = raw.strip_suffix('\n').unwrap_or(raw);
    let raw = raw.strip_suffix('\r').unwrap_or(raw);
    if raw.is_empty() {
        return Vec::new();
    }
    raw.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

pub(crate) fn str_pairs(raw: &'static str) -> Vec<(&'static str, &'static str)> {
    lines(raw)
        .into_iter()
        .filter_map(|line| line.split_once('\t'))
        .collect()
}

pub(crate) fn str_u16(raw: &'static str) -> Vec<(&'static str, u16)> {
    lines(raw)
        .into_iter()
        .filter_map(|line| {
            let (k, v) = line.split_once('\t')?;
            Some((k, v.parse().ok()?))
        })
        .collect()
}

pub(crate) fn u32_str(raw: &'static str) -> Vec<(u32, &'static str)> {
    lines(raw)
        .into_iter()
        .filter_map(|line| {
            let (k, v) = line.split_once('\t')?;
            Some((k.parse().ok()?, v))
        })
        .collect()
}

pub(crate) fn u32_str_str(raw: &'static str) -> Vec<(u32, &'static str, &'static str)> {
    lines(raw)
        .into_iter()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let k = parts.next()?.parse().ok()?;
            let a = parts.next()?;
            let b = parts.next()?;
            Some((k, a, b))
        })
        .collect()
}

pub(crate) fn u32_u32(raw: &'static str) -> Vec<(u32, u32)> {
    lines(raw)
        .into_iter()
        .filter_map(|line| {
            let (k, v) = line.split_once('\t')?;
            Some((k.parse().ok()?, v.parse().ok()?))
        })
        .collect()
}

pub(crate) fn u64_str(raw: &'static str) -> Vec<(u64, &'static str)> {
    lines(raw)
        .into_iter()
        .filter_map(|line| {
            let (k, v) = line.split_once('\t')?;
            Some((k.parse().ok()?, v))
        })
        .collect()
}

pub(crate) fn u64_le(bytes: &[u8]) -> Vec<u64> {
    bytes
        .chunks_exact(8)
        .map(|chunk| u64::from_le_bytes(chunk.try_into().unwrap()))
        .collect()
}

pub(crate) fn u32_le(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap()))
        .collect()
}

pub(crate) fn u16_le(bytes: &[u8]) -> Vec<u16> {
    bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes(chunk.try_into().unwrap()))
        .collect()
}

pub(crate) fn u128_le(bytes: &[u8]) -> Vec<u128> {
    bytes
        .chunks_exact(16)
        .map(|chunk| u128::from_le_bytes(chunk.try_into().unwrap()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_data_files_integrity() {
        // Terraria
        let t_items = lines(include_str!("games/terraria/data/items.txt"));
        assert_eq!(t_items.len(), 6196);
        assert_eq!(t_items[1], "Iron Pickaxe");
        let t_keys = str_u16(include_str!("games/terraria/data/item_keys.tsv"));
        assert_eq!(t_keys.len(), 6195);
        assert!(t_keys.windows(2).all(|w| w[0].0 <= w[1].0));

        // Baldur's Gate 3
        assert_eq!(
            lines(include_str!("games/baldurs_gate_3/data/names.tsv")).len(),
            3926
        );
        let bg3_tpl = u128_le(include_bytes!("games/baldurs_gate_3/data/templates.bin"));
        let bg3_tn = u16_le(include_bytes!(
            "games/baldurs_gate_3/data/template_names.bin"
        ));
        assert_eq!(bg3_tpl.len(), 4185);
        assert_eq!(bg3_tn.len(), 4185);
        assert!(bg3_tpl.windows(2).all(|w| w[0] <= w[1]));
        let bg3_ids = str_u16(include_str!("games/baldurs_gate_3/data/by_id.tsv"));
        assert_eq!(bg3_ids.len(), 1235);
        assert!(bg3_ids.windows(2).all(|w| w[0].0 <= w[1].0));

        // GTA V
        assert_eq!(
            lines(include_str!("games/grand_theft_auto_5/data/vehicles.tsv")).len(),
            859
        );
        assert_eq!(
            include_bytes!("games/grand_theft_auto_5/data/mod_starts.bin").len(),
            8325 * 7
        );
        assert_eq!(
            lines(include_str!("games/grand_theft_auto_5/data/clothing.tsv")).len(),
            1754
        );

        // Elden Ring
        let er_w = u32_str(include_str!("games/elden_ring/data/weapons.tsv"));
        assert_eq!(er_w[0], (110000, "Unarmed"));
        assert!(er_w.windows(2).all(|w| w[0].0 <= w[1].0));
        assert!(!u32_str_str(include_str!("games/elden_ring/data/graces.tsv")).is_empty());
        assert!(!u32_u32(include_str!("games/elden_ring/data/grace_entities.tsv")).is_empty());

        // Valheim
        assert_eq!(
            str_pairs(include_str!("games/valheim/data/prefabs.tsv")).len(),
            2236
        );
        assert_eq!(
            str_pairs(include_str!("games/valheim/data/tokens.tsv")).len(),
            1577
        );
        assert_eq!(
            lines(include_str!("games/valheim/data/item_stats.tsv")).len(),
            808
        );

        // Cyberpunk 2077
        let cp_ids = u64_le(include_bytes!("games/cyberpunk_2077/data/item_ids.bin"));
        let cp_ends = u32_le(include_bytes!(
            "games/cyberpunk_2077/data/item_name_ends.bin"
        ));
        let cp_names = include_str!("games/cyberpunk_2077/data/item_names.txt");
        assert_eq!(cp_ids.len(), 11462);
        assert_eq!(cp_ends.len(), 11462);
        assert_eq!(
            include_bytes!("games/cyberpunk_2077/data/item_info.bin").len(),
            11462
        );
        assert_eq!(cp_names.len(), *cp_ends.last().unwrap() as usize);
        assert!(cp_ids.windows(2).all(|w| w[0] <= w[1]));

        // RDR2
        assert_eq!(
            lines(include_str!("games/red_dead_redemption_2/data/items.txt")).len(),
            3554
        );

        // Dark Souls 3
        assert_eq!(
            u32_str(include_str!("games/dark_souls_3/data/weapons.tsv")).len(),
            2457
        );
        assert_eq!(
            u32_str(include_str!("games/dark_souls_3/data/armor.tsv")).len(),
            399
        );
        assert_eq!(
            u32_str(include_str!("games/dark_souls_3/data/rings.tsv")).len(),
            126
        );
        assert_eq!(
            u32_str(include_str!("games/dark_souls_3/data/goods.tsv")).len(),
            420
        );

        // Stellar Blade
        assert_eq!(
            str_pairs(include_str!("games/stellar_blade/data/names.tsv")).len(),
            1498
        );
    }
}
