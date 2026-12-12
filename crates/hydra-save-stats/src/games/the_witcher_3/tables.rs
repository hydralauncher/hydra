//! Readable names for a few raw ids. Ids without a confirmed name stay raw.

use super::doc::RawId;

/// World id from its `.w2w` path: the folder name, so the winter White
/// Orchard (`levels\prolog_village_winter\prolog_village.w2w`) stays apart.
pub fn world(path: &str) -> Option<RawId> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    let mut parts = path.rsplit(['\\', '/']);
    let file = parts.next().unwrap_or(path);
    let id = match parts.next() {
        Some(folder) if !folder.is_empty() => folder,
        _ => file.split_once('.').map_or(file, |(stem, _)| stem),
    };
    let name = match id {
        "kaer_morhen" => "Kaer Morhen",
        "prolog_village" => "White Orchard",
        "prolog_village_winter" => "White Orchard (winter)",
        "novigrad" => "Velen and Novigrad",
        "skellige" => "Skellige",
        "wyzima_castle" => "Royal Palace in Vizima",
        "island_of_mist" => "Isle of Mists",
        "the_spiral" => "The Spiral",
        "bob" => "Toussaint",
        _ => "",
    };
    Some(RawId {
        id: id.chars().take(256).collect(),
        name: (!name.is_empty()).then(|| name.to_owned()),
    })
}

pub fn content(id: &str) -> RawId {
    let name = match id {
        "ep1" => "Hearts of Stone",
        "bob_000_000" => "Blood and Wine",
        _ => "",
    };
    RawId {
        id: id.chars().take(256).collect(),
        name: (!name.is_empty()).then(|| name.to_owned()),
    }
}

/// `itemSlots` indexes, named where the equipped item matched the slot on
/// the corpus (swords, armour pieces, bombs, crossbow, bolts, potions and
/// skill mutagens line up with `EEquipmentSlots`).
pub fn equipment_slot(index: usize) -> Option<&'static str> {
    Some(match index {
        1 => "silver_sword",
        2 => "steel_sword",
        3 => "armor",
        4 => "boots",
        5 => "pants",
        6 => "gloves",
        7 => "bomb_1",
        8 => "bomb_2",
        9 => "crossbow",
        10 => "quick_slot_1",
        11 => "quick_slot_2",
        14 => "potion_1",
        15 => "potion_2",
        17 => "bolts",
        22 => "skill_mutagen_1",
        23 => "skill_mutagen_2",
        24 => "skill_mutagen_3",
        25 => "skill_mutagen_4",
        30 => "potion_3",
        31 => "potion_4",
        _ => return None,
    })
}

/// Witcher school gear by item name: a school word and a gear word.
pub fn is_witcher_gear(item: &str) -> bool {
    let lower = item.to_ascii_lowercase();
    let school = ["lynx", "gryphon", "bear", "wolf", "manticore", "viper"]
        .iter()
        .any(|word| lower.contains(word));
    let gear = ["armor", "boots", "pants", "gloves", "sword", "crossbow"]
        .iter()
        .any(|word| lower.contains(word));
    school && gear && !lower.contains("schematic")
}
