//! English names for PRAGMATA ids, by internal name. Only the three currency
//! items have a public, licensed mapping: jestelf/PragmataTrainer (MIT)
//! `Currencies` keys them by id (0x84C2F1F3, 0x0B30CA95, 0x7D9B1F63), and
//! JKamsker/PS5SaveGame-Toolkit's reference pack gives the same three names.
//! Every other id keeps its internal name only. Sorted by internal name.

pub const LABELS: &[(&str, &str)] = &[
    ("It00025", "Lunafilament"),
    ("It00034", "Upgrade Components"),
    ("It00036", "Pure Lunum"),
];
