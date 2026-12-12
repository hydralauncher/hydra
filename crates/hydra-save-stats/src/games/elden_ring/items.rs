//! Item ids the document names. Ids are EquipParam row ids from the game's regulation, as
//! listed by er-save-manager's item tables and ER-Save-Editor's databases; only facts (ids)
//! are taken. Everything else is emitted as raw ids.

use super::tables;

/// Starting classes by `archetype`. 10 and 11 are the two classes of the Tarnished pack
/// (er-save-manager `starting_classes.py`).
pub(super) const CLASSES: [&str; 12] = [
    "vagabond",
    "warrior",
    "hero",
    "bandit",
    "astrologer",
    "prophet",
    "confessor",
    "samurai",
    "prisoner",
    "wretch",
    "idus_knight",
    "heavy_knight",
];

/// Base attributes per class (vigor, mind, endurance, strength, dexterity, intelligence,
/// faith, arcane), from CharaInitParam via er-save-manager. Every class starts at
/// level = sum - 79.
pub(super) const CLASS_BASE: [[u32; 8]; 12] = [
    [15, 10, 11, 14, 13, 9, 9, 7],
    [11, 12, 11, 10, 16, 10, 8, 9],
    [14, 9, 12, 16, 9, 7, 8, 11],
    [10, 11, 10, 9, 13, 9, 8, 14],
    [9, 15, 9, 8, 12, 16, 7, 9],
    [10, 14, 8, 11, 10, 7, 16, 10],
    [10, 13, 10, 12, 12, 9, 14, 9],
    [12, 11, 13, 12, 15, 9, 8, 8],
    [11, 12, 11, 11, 14, 14, 6, 9],
    [10, 10, 10, 10, 10, 10, 10, 10],
    [10, 12, 11, 13, 15, 8, 11, 6],
    [14, 8, 17, 15, 11, 7, 8, 9],
];

/// Keepsakes by stored value (CharMakeMenuListItemParam rows 100300-100309).
pub(super) const KEEPSAKES: [&str; 10] = [
    "none",
    "crimson_amber_medallion",
    "lands_between_rune",
    "golden_seed",
    "fanged_imp_ashes",
    "cracked_pot",
    "stonesword_key",
    "bewitching_branch",
    "boiled_prawn",
    "shabriris_woe",
];

/// Weapon affinity by `(id % 10000) / 100`.
pub(super) const AFFINITIES: [&str; 13] = [
    "standard",
    "heavy",
    "keen",
    "quality",
    "fire",
    "flame_art",
    "lightning",
    "sacred",
    "magic",
    "cold",
    "poison",
    "blood",
    "occult",
];

/// Great Runes (goods), restored and unpowered, by the boss that drops them.
pub(super) const GREAT_RUNES: &[(u32, u32, &str)] = &[
    (191, 8148, "godrick"),
    (192, 8149, "radahn"),
    (193, 8150, "morgott"),
    (194, 8151, "rykard"),
    (195, 8152, "mohg"),
    (196, 8153, "malenia"),
    (10080, 10080, "unborn"),
];

/// Remembrances (goods) and the boss flag of the boss that drops them; `true` marks Shadow of
/// the Erdtree.
pub(super) const REMEMBRANCES: &[(u32, &str, u32, bool)] = &[
    (2950, "grafted", 10000800, false),
    (2951, "starscourge", 1252380800, false),
    (2952, "omen_king", 11000800, false),
    (2953, "blasphemous", 16000800, false),
    (2954, "rot_goddess", 15000800, false),
    (2955, "blood_lord", 12050800, false),
    (2956, "black_blade", 13000800, false),
    (2957, "hoarah_loux", 11050800, false),
    (2958, "dragonlord", 13000830, false),
    (2959, "full_moon_queen", 14000800, false),
    (2960, "lichdragon", 12030850, false),
    (2961, "fire_giant", 1252520800, false),
    (2962, "regal_ancestor", 12090800, false),
    (2963, "elden", 19000800, false),
    (2964, "naturalborn", 12040800, false),
    (2002900, "wild_boar_rider", 2049480800, true),
    (2002901, "impaler", 21010800, true),
    (2002902, "shadow_sunflower", 2050480800, true),
    (2002903, "twin_moon_knight", 2048440800, true),
    (2002904, "saint_of_the_bud", 2044450800, true),
    (2002905, "dancing_lion", 20000800, true),
    (2002907, "god_and_a_lord", 20010800, true),
    (2002908, "lord_of_frenzied_flame", 28000800, true),
    (2002909, "mother_of_fingers", 25000800, true),
    (2002910, "putrescence", 22000800, true),
];

/// Map fragments: reveal flag, goods id, stable id, Shadow of the Erdtree. The reveal flags
/// are WorldMapPieceParam open flags (er-save-manager `map_pieces.py`).
pub(super) const MAP_FRAGMENTS: &[(u32, u32, &str, bool)] = &[
    (62010, 8600, "limgrave_west", false),
    (62011, 8601, "weeping_peninsula", false),
    (62012, 8602, "limgrave_east", false),
    (62020, 8603, "liurnia_east", false),
    (62021, 8604, "liurnia_north", false),
    (62022, 8605, "liurnia_west", false),
    (62030, 8606, "altus_plateau", false),
    (62031, 8607, "leyndell_royal_capital", false),
    (62032, 8608, "mt_gelmir", false),
    (62040, 8609, "caelid", false),
    (62041, 8610, "dragonbarrow", false),
    (62050, 8611, "mountaintops_of_the_giants_west", false),
    (62051, 8612, "mountaintops_of_the_giants_east", false),
    (62052, 8618, "consecrated_snowfield", false),
    (62060, 8613, "ainsel_river", false),
    (62061, 8614, "lake_of_rot", false),
    (62062, 8616, "mohgwyn_palace", false),
    (62063, 8615, "siofra_river", false),
    (62064, 8617, "deeproot_depths", false),
    (62080, 2008600, "gravesite_plain", true),
    (62081, 2008601, "scadu_altus", true),
    (62082, 2008602, "southern_shore", true),
    (62083, 2008603, "rauh_ruins", true),
    (62084, 2008604, "abyss", true),
];

pub(super) const GOLDEN_SEED: u32 = 10010;
pub(super) const SACRED_TEAR: u32 = 10020;
pub(super) const MEMORY_STONE: u32 = 10030;
pub(super) const TALISMAN_POUCH: u32 = 10040;
pub(super) const DRAGON_HEART: u32 = 10060;
pub(super) const LOST_ASHES_OF_WAR: u32 = 10070;
pub(super) const SCADUTREE_FRAGMENT: u32 = 2010000;
pub(super) const REVERED_SPIRIT_ASH: u32 = 2010100;
pub(super) const LARVAL_TEAR: u32 = 8185;
pub(super) const STONESWORD_KEY: u32 = 8000;
pub(super) const RUNE_ARC: u32 = 190;
pub(super) const DEATHROOT: u32 = 2090;
pub(super) const WONDROUS_PHYSICK: [u32; 2] = [250, 251];

// Pickup and unlock flags of NG+-persistent collectibles, from The Grand Archives Cheat Engine
// table as listed in er-save-manager `event_flags.json` (facts only). Each family is a run of
// flags: (first, last, step), with ids skipped where the table has no entry.

/// Ash of War "obtained" flags (they fill Smithing Master Hewg's duplication menu): 91 base
/// game flags 65810-65901 (65817 unused) and 25 Shadow of the Erdtree flags 65910-65934.
pub(super) fn ash_of_war_flags() -> impl Iterator<Item = (u32, bool)> {
    (65810..=65901)
        .filter(|&flag| flag != 65817)
        .map(|flag| (flag, false))
        .chain((65910..=65934).map(|flag| (flag, true)))
}

/// Crystal Tear pickup flags: 32 base game pickups 65000-65310 (the Crimson, Cerulean and
/// Ruptured tears each have two) and 8 Shadow of the Erdtree tears 65400-65470.
pub(super) fn crystal_tear_flags() -> impl Iterator<Item = (u32, bool)> {
    (65000..=65310)
        .step_by(10)
        .map(|flag| (flag, false))
        .chain((65400..=65470).step_by(10).map(|flag| (flag, true)))
}

/// Bell Bearings handed to the Twin Maiden Husks (shop unlocked): 52 base game flags and 10
/// Shadow of the Erdtree flags (11109790-11109799), all in the Roundtable Hold block.
pub(super) fn bell_bearing_flags() -> impl Iterator<Item = (u32, bool)> {
    (11109710..=11109765)
        .filter(|&flag| !matches!(flag, 11109714 | 11109734 | 11109749 | 11109750))
        .map(|flag| (flag, false))
        .chain((11109790..=11109799).map(|flag| (flag, true)))
}

/// Cracked Pot pickups (18 flags for 20 pots). Merchant Kale sells three under one shop
/// stock counter, `KALE_POTS` and the bit after it (er-save-manager `shop_stock.csv`).
pub(super) const CRACKED_POT_FLAGS: [u32; 17] = [
    66000, 66010, 66020, 66060, 66070, 66080, 66090, 66100, 66110, 66120, 66130, 66140, 66150,
    66160, 66170, 66180, 66190,
];
pub(super) const KALE_POTS: u32 = 66030;
pub(super) const CRACKED_POT: u32 = 9500;
pub(super) const RITUAL_POT: u32 = 9501;
pub(super) const PERFUME_BOTTLE: u32 = 9510;
pub(super) const HEFTY_CRACKED_POT: u32 = 2009500;
/// Ritual Pot, Perfume Bottle and Hefty Cracked Pot (Shadow of the Erdtree) pickups: ten each.
pub(super) const RITUAL_POT_FLAGS: core::ops::RangeInclusive<u32> = 66400..=66490;
pub(super) const PERFUME_BOTTLE_FLAGS: core::ops::RangeInclusive<u32> = 66700..=66790;
pub(super) const HEFTY_POT_FLAGS: core::ops::RangeInclusive<u32> = 66900..=66990;

/// "Obtained Memory Stone n" (60400-60470) and "Obtained Talisman Pouch n" (60500-60520).
pub(super) const MEMORY_STONE_FLAGS: core::ops::RangeInclusive<u32> = 60400..=60470;
pub(super) const TALISMAN_POUCH_FLAGS: core::ops::RangeInclusive<u32> = 60500..=60520;

/// Items with no legitimate source in the unmodded game (er-save-manager `CutContent`):
/// armor ids, then talisman ids.
pub(super) const CUT_ARMOR: &[u32] = &[1930300, 1950100, 1950200, 1950300, 1970100];
pub(super) const CUT_TALISMANS: &[u32] = &[6100];

/// Flask of Crimson Tears is 1000-1025 and Cerulean 1050-1075: two ids per upgrade level.
pub(super) fn flask(goods: u32) -> Option<(bool, u32)> {
    match goods {
        1000..=1025 => Some((true, (goods - 1000) / 2)),
        1050..=1075 => Some((false, (goods - 1050) / 2)),
        _ => None,
    }
}

/// Spirit ash goods: base game 200000-299999, Shadow of the Erdtree 2200000-2299999, with the
/// upgrade level in the last two digits.
pub(super) fn spirit_ash(goods: u32) -> Option<(u32, u32)> {
    matches!(goods, 200_000..=299_999 | 2_200_000..=2_299_999)
        .then_some((goods - goods % 100, goods % 100))
}

/// Sorceries and incantations (goods): 4000-7999 and 2004000-2007999.
pub(super) fn is_spell(goods: u32) -> bool {
    matches!(goods, 4000..=7999 | 2_004_000..=2_007_999)
}

/// Crystal Tears (goods) for the Flask of Wondrous Physick.
pub(super) fn is_crystal_tear(goods: u32) -> bool {
    matches!(goods, 11000..=11099 | 2_011_000..=2_011_099)
}

pub(super) enum Reinforce {
    Standard,
    Somber,
    None,
}

/// The fists every character holds in empty weapon slots.
pub(super) const UNARMED: u32 = 110_000;

/// Upgrade path of a weapon base id; `None` for ids the game does not have.
pub(super) fn reinforce(base: u32) -> Option<Reinforce> {
    if base == UNARMED {
        Some(Reinforce::None)
    } else if tables::WEAPONS_STANDARD.binary_search(&base).is_ok() {
        Some(Reinforce::Standard)
    } else if tables::WEAPONS_SOMBER.binary_search(&base).is_ok() {
        Some(Reinforce::Somber)
    } else if tables::WEAPONS_NONE.binary_search(&base).is_ok() {
        Some(Reinforce::None)
    } else {
        None
    }
}
