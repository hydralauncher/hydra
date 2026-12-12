//! Vehicle model names by model hash (joaat of the lower-case model id).
//!
//! Generated from nikankad/GtaVEditor `Data/VehicleData.txt` (Apache-2.0,
//! https://github.com/nikankad/GtaVEditor): 767 road vehicles with their in-game names and
//! classes. Aircraft, boats, cycles and work vehicles it leaves out were added from the
//! game's model ids and in-game names. Paint names come from the same repository's
//! `Data/Paints.txt` (Apache-2.0).

use std::sync::OnceLock;

use crate::table_data;

pub const CLASSES: [&str; 22] = [
    "Motorcycles",
    "Compacts",
    "Muscle",
    "Industrial",
    "Vans",
    "Off-Road",
    "Sedans",
    "SUVs",
    "Sports",
    "Sports Classics",
    "Commercial",
    "Super",
    "Emergency",
    "Military",
    "Coupes",
    "Open Wheel",
    "Service",
    "Utility",
    "Planes",
    "Helicopters",
    "Boats",
    "Cycles",
];

pub const PAINTS: [&str; 161] = [
    "Black (Metallic)",
    "Graphite (Metallic)",
    "Black Steel (Metallic)",
    "Dark Steel (Metallic)",
    "Silver (Metallic)",
    "Bluish Silver (Metallic)",
    "Rolled Steel (Metallic)",
    "Shadow Silver (Metallic)",
    "Stone Silver (Metallic)",
    "Midnight Silver (Metallic)",
    "Cast Iron Silver (Metallic)",
    "Anthracite Gray (Metallic)",
    "Black (Matte)",
    "Gray (Matte)",
    "Light Gray (Matte)",
    "Black (Util)",
    "Black Poly (Util)",
    "Dark Silver (Util)",
    "Silver (Util)",
    "Gun Metal (Util)",
    "Shadow Silver (Util)",
    "Black (Worn)",
    "Graphite (Worn)",
    "Silver Grey (Worn)",
    "Silver (Worn)",
    "Blue Silver (Worn)",
    "Shadow Silver (Worn)",
    "Red (Metallic)",
    "Torino Red (Metallic)",
    "Formula Red (Metallic)",
    "Blaze Red (Metallic)",
    "Grace Red (Metallic)",
    "Garnet Red (Metallic)",
    "Sunset Red (Metallic)",
    "Cabernet Red (Metallic)",
    "Candy Red (Metallic)",
    "Sunrise Orange (Metallic)",
    "Gold (Metallic)",
    "Orange (Metallic)",
    "Red (Matte)",
    "Dark Red (Matte)",
    "Orange (Matte)",
    "Yellow (Matte)",
    "Red (Util)",
    "Bright Red (Util)",
    "Garnet Red (Util)",
    "Red (Worn)",
    "Golden Red (Worn)",
    "Dark Red (Worn)",
    "Dark Green (Metallic)",
    "Racing Green (Metallic)",
    "Sea Green (Metallic)",
    "Olive Green (Metallic)",
    "Bright Green (Metallic)",
    "Gasoline Green (Metallic)",
    "Lime Green (Matte)",
    "Dark Green (Util)",
    "Green (Util)",
    "Dark Green (Worn)",
    "Green (Worn)",
    "Sea Wash (Worn)",
    "Galaxy Blue (Metallic)",
    "Dark Blue (Metallic)",
    "Saxon Blue (Metallic)",
    "Blue (Metallic)",
    "Mariner Blue (Metallic)",
    "Harbor Blue (Metallic)",
    "Diamond Blue (Metallic)",
    "Surf Blue (Metallic)",
    "Nautical Blue (Metallic)",
    "Ultra Blue (Metallic)",
    "Schafter Purple (Metallic)",
    "Spinnaker Purple (Metallic)",
    "Racing Blue (Metallic)",
    "Light Blue (Metallic)",
    "Dark Blue (Util)",
    "Midnight Blue (Util)",
    "Blue (Util)",
    "Sea Foam Blue (Util)",
    "Lightning Blue (Util)",
    "Maui Blue Poly (Util)",
    "Bright Blue/Slate Blue (Util)",
    "Dark Blue (Matte)",
    "Blue (Matte)",
    "Midnight Blue (Matte)",
    "Dark Blue (Worn)",
    "Blue (Worn)",
    "Baby Blue (Worn)",
    "Yellow (Metallic)",
    "Race Yellow (Metallic)",
    "Bronze (Metallic)",
    "Dew Yellow/Yellow Bird (Metallic)",
    "Lime Green (Metallic)",
    "Champagne (Metallic)",
    "Feltzer Brown (Metallic)",
    "Creek Brown (Metallic)",
    "Chocolate Brown (Metallic)",
    "Maple Brown (Metallic)",
    "Saddle Brown (Metallic)",
    "Straw Brown (Metallic)",
    "Moss Brown (Metallic)",
    "Bison Brown (Metallic)",
    "WoodBeech Brown (Metallic)",
    "BeechWood Brown (Metallic)",
    "Sienna Brown (Metallic)",
    "Sandy Brown (Metallic)",
    "Bleached Brown (Metallic)",
    "Cream (Metallic)",
    "Brown (Util)",
    "Medium Brown (Util)",
    "Light Brown (Util)",
    "Ice White (Metallic)",
    "Frost White (Metallic)",
    "Honey Beige (Worn)",
    "Brown (Worn)",
    "Dark Brown (Worn)",
    "Straw Beige (Worn)",
    "Brushed Steel",
    "Brushed Black Steel",
    "Brushed Aluminium",
    "Chrome",
    "Off White (Worn)",
    "Off White (Util)",
    "Orange (Worn)",
    "Light Orange (Worn)",
    "Pea Green/Securicor Green (Metallic)",
    "Taxi Yellow (Worn)",
    "Police Blue (Util)",
    "Green (Matte)",
    "Brown (Matte)",
    "Orange 2 (Worn)",
    "Ice White (Matte)",
    "White (Worn)",
    "Olive Army Green (Worn)",
    "Pure White",
    "Hot Pink",
    "Salmon Pink",
    "Pfister Pink (Metallic)",
    "Bright Orange",
    "Green Bright",
    "Fluorescent Blue",
    "Midnight Blue (Metallic)",
    "Midnight Purple (Metallic)",
    "Wine Red (Metallic)",
    "Hunter Green",
    "Bright Purple (Metallic)",
    "Midnight Purple / V Dark Blue (Metallic)",
    "Carbon Black (Metallic)",
    "Schafter Purple (Matte)",
    "Midnight Purple (Matte)",
    "Lava Red (Metallic)",
    "Forest Green (Matte)",
    "Olive Drab (Matte)",
    "Dark Earth (Matte)",
    "Desert Tan (Matte)",
    "Foliage Green (Matte)",
    "Alloy",
    "Epsilon Blue",
    "Pure Gold",
    "Brushed Gold",
    "MP100",
];

/// (model hash, name, class index), sorted by hash.
pub fn vehicles() -> &'static [(u32, &'static str, u8)] {
    static TABLE: OnceLock<Vec<(u32, &'static str, u8)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        table_data::lines(include_str!("data/vehicles.tsv"))
            .into_iter()
            .filter_map(|line| {
                let mut parts = line.splitn(3, '\t');
                let hash = parts.next()?.parse().ok()?;
                let class = parts.next()?.parse().ok()?;
                let name = parts.next()?;
                Some((hash, name, class))
            })
            .collect()
    })
}

/// (model hash, mod part, first kit index), sorted by (hash, part).
pub fn mod_starts() -> &'static [(u32, u8, u16)] {
    static TABLE: OnceLock<Vec<(u32, u8, u16)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        include_bytes!("data/mod_starts.bin")
            .chunks_exact(7)
            .map(|c| {
                (
                    u32::from_le_bytes(c[0..4].try_into().unwrap()),
                    c[4],
                    u16::from_le_bytes(c[5..7].try_into().unwrap()),
                )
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
        let rows = vehicles();
        assert_all_lines_parsed(include_str!("data/vehicles.tsv"), rows, 859);
        assert_sorted_by_key(rows, |&(hash, ..)| hash);
        assert!(
            rows.iter()
                .all(|&(_, name, class)| !name.is_empty() && usize::from(class) < CLASSES.len())
        );

        assert_eq!(include_bytes!("data/mod_starts.bin").len(), 8325 * 7);
        let starts = mod_starts();
        assert_eq!(starts.len(), 8325);
        assert_sorted_by_key(starts, |&(hash, part, _)| (hash, part));
    }
}
