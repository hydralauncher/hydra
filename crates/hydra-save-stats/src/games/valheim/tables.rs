//! Id tables: skills, minimap pin types, biomes, stat sets and boss keys,
//! and lookups into the generated name tables (`names.rs`, `items.rs`).

use std::sync::OnceLock;

use super::doc::{Biome, StatSetId};
use super::items::ITEM_PREFABS;
use super::names::{item_stats as raw_item_stats, prefabs, tokens};
use super::zpack::stable_hash;

/// Names a prefab hash from the prefab and item tables (hashes computed
/// once).
pub fn prefab_by_hash(hash: i32) -> Option<&'static str> {
    static TABLE: OnceLock<Vec<(i32, &'static str)>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table: Vec<(i32, &'static str)> = prefabs()
            .iter()
            .map(|&(name, _)| name)
            .chain(ITEM_PREFABS.iter().copied())
            .map(|name| (stable_hash(name), name))
            .collect();
        table.sort_unstable();
        table.dedup_by_key(|entry| entry.0);
        table
    });
    let index = table.binary_search_by_key(&hash, |&(key, _)| key).ok()?;
    table.get(index).map(|&(_, name)| name)
}

/// English name of a prefab name or a `$` localisation token. Both tables
/// are sorted by key.
pub fn english_name(id: &str) -> Option<&'static str> {
    let table = if id.starts_with('$') {
        tokens()
    } else {
        prefabs()
    };
    let index = table.binary_search_by(|&(key, _)| key.cmp(id)).ok()?;
    table
        .get(index)
        .map(|&(_, name)| name)
        .filter(|name| !name.is_empty())
}

pub struct ItemStats {
    pub max_quality: u32,
    pub max_stack: u32,
    pub durability: f64,
    pub durability_per_level: f64,
}

/// Upgrade, stack and durability limits of an item prefab.
pub fn item_stats(prefab: &str) -> Option<ItemStats> {
    let table = raw_item_stats();
    let index = table.binary_search_by(|&(key, ..)| key.cmp(prefab)).ok()?;
    let &(_, max_quality, max_stack, durability, durability_per_level) = table.get(index)?;
    Some(ItemStats {
        max_quality,
        max_stack,
        durability: f64::from(durability),
        durability_per_level: f64::from(durability_per_level),
    })
}

/// `Skills.SkillType` (fch-decoder `names.go`, MIT).
pub fn skill_name(id: i32) -> Option<&'static str> {
    Some(match id {
        1 => "swords",
        2 => "knives",
        3 => "clubs",
        4 => "polearms",
        5 => "spears",
        6 => "blocking",
        7 => "axes",
        8 => "bows",
        9 => "elemental_magic",
        10 => "blood_magic",
        11 => "unarmed",
        12 => "pickaxes",
        13 => "wood_cutting",
        14 => "crossbows",
        100 => "jump",
        101 => "sneak",
        102 => "run",
        103 => "swim",
        104 => "fishing",
        105 => "cooking",
        106 => "farming",
        107 => "crafting",
        108 => "dodge",
        110 => "ride",
        _ => return None,
    })
}

/// `Minimap.PinType`.
pub fn pin_name(id: i32) -> Option<&'static str> {
    Some(match id {
        0 => "fire",
        1 => "house",
        2 => "hammer",
        3 => "dot",
        4 => "death",
        5 => "bed",
        6 => "cave",
        7 => "shout",
        8 => "none",
        9 => "boss",
        10 => "player",
        11 => "random_event",
        12 => "ping",
        13 => "event_area",
        14 => "hildir_1",
        15 => "hildir_2",
        16 => "hildir_3",
        _ => return None,
    })
}

/// `Heightmap.Biome` flags, as player data before version 33 stores them.
pub fn biome_from_flag(flag: i32) -> Option<Biome> {
    Some(match flag {
        1 => Biome::Meadows,
        2 => Biome::Swamp,
        4 => Biome::Mountain,
        8 => Biome::BlackForest,
        16 => Biome::Plains,
        32 => Biome::Ashlands,
        64 => Biome::DeepNorth,
        256 => Biome::Ocean,
        512 => Biome::Mistlands,
        _ => return None,
    })
}

/// Player data 33+ stores biome names: `$biome_*` tokens or the display name
/// in the player's language. English, Portuguese and Spanish names are
/// matched (letters outside ASCII are dropped first, so `Pântano` reads as
/// `pntano`); other languages stay unnamed.
pub fn biome_from_name(name: &str) -> Option<Biome> {
    let key: String = name
        .trim_start_matches("$biome_")
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    Some(match key.as_str() {
        "meadows" | "prado" | "praderas" => Biome::Meadows,
        "swamp" | "pntano" | "pantano" => Biome::Swamp,
        "mountain" | "montanha" | "montaa" => Biome::Mountain,
        "blackforest" | "florestanegra" | "bosquenegro" => Biome::BlackForest,
        "plains" | "plancies" | "llanuras" => Biome::Plains,
        "ashlands" => Biome::Ashlands,
        "deepnorth" => Biome::DeepNorth,
        "ocean" | "oceano" | "ocano" => Biome::Ocean,
        "mistlands" => Biome::Mistlands,
        _ => return None,
    })
}

/// Stat set index (`DifficultyRequirement`) to id; 0 is the raw set.
pub fn stat_set(index: usize) -> Option<StatSetId> {
    Some(match index {
        1 => StatSetId::Any,
        2 => StatSetId::Hammer,
        3 => StatSetId::Casual,
        4 => StatSetId::VeryEasy,
        5 => StatSetId::Easy,
        6 => StatSetId::Normal,
        7 => StatSetId::Hard,
        8 => StatSetId::VeryHard,
        9 => StatSetId::Hardcore,
        _ => return None,
    })
}

/// Prefabs counted in world objects.
pub const TOMBSTONE_PREFABS: &[&str] = &["Player_tombstone"];
pub const PORTAL_PREFABS: &[&str] = &["portal_wood", "portal_stone", "portal"];
/// ZDO key a placed piece stores its builder's player id under.
pub const CREATOR_KEY: &str = "creator";

/// Length of a game day in seconds (`EnvMan.m_dayLengthSec`).
pub const DAY_SECONDS: f64 = 1800.0;

/// Object keys (`ZDOVars`): a container's inventory, the tame flag and the
/// taming timers.
pub const ITEMS_KEY: &str = "items";
pub const TAMED_KEY: &str = "tamed";
pub const TAME_TIME_LEFT_KEY: &str = "TameTimeLeft";
pub const TAME_LAST_FEEDING_KEY: &str = "TameLastFeeding";
