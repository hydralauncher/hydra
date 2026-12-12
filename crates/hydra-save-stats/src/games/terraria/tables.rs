//! Small id tables. Only what the document names; everything else stays a raw id.

/// File format release to the first game version that writes it (TEdit `versions.json`).
const RELEASES: &[(u32, &str)] = &[
    (194, "1.3.5.3"),
    (225, "1.4.0.1"),
    (226, "1.4.0.2"),
    (227, "1.4.0.3"),
    (228, "1.4.0.4"),
    (230, "1.4.0.5"),
    (232, "1.4.1"),
    (233, "1.4.1.1"),
    (234, "1.4.1.2"),
    (235, "1.4.2"),
    (236, "1.4.2.1"),
    (237, "1.4.2.2"),
    (238, "1.4.2.3"),
    (242, "1.4.3"),
    (243, "1.4.3.1"),
    (244, "1.4.3.2"),
    (245, "1.4.3.3"),
    (246, "1.4.3.4"),
    (247, "1.4.3.5"),
    (248, "1.4.3.6"),
    (269, "1.4.4"),
    (270, "1.4.4.1"),
    (271, "1.4.4.2"),
    (272, "1.4.4.3"),
    (273, "1.4.4.4"),
    (274, "1.4.4.5"),
    (275, "1.4.4.6"),
    (276, "1.4.4.7"),
    (277, "1.4.4.8"),
    (278, "1.4.4.8.1"),
    (279, "1.4.4.9"),
    (315, "1.4.5.0"),
    (316, "1.4.5.3"),
    (317, "1.4.5.4"),
    (318, "1.4.5.5"),
    (319, "1.4.5.6"),
    (325, "1.4.5.7"),
    (326, "1.4.5.8"),
    (329, "1.4.6.0"),
];

pub fn game_version(release: u32) -> Option<&'static str> {
    RELEASES
        .iter()
        .find(|(known, _)| *known == release)
        .map(|(_, version)| *version)
}

/// Coin item ids and their value in copper.
pub const COINS: [(i32, i64); 4] = [(71, 1), (72, 100), (73, 10_000), (74, 1_000_000)];

pub fn coin_value(id: i32, stack: i64) -> i64 {
    COINS
        .iter()
        .find(|(coin, _)| *coin == id)
        .map_or(0, |(_, value)| value.saturating_mul(stack.max(0)))
}

/// Town NPCs and the rescuable "bound" NPCs a world saves (`NPCID`).
const NPCS: &[(i32, &str)] = &[
    (17, "merchant"),
    (18, "nurse"),
    (19, "arms_dealer"),
    (20, "dryad"),
    (22, "guide"),
    (37, "old_man"),
    (38, "demolitionist"),
    (54, "clothier"),
    (105, "bound_goblin"),
    (106, "bound_wizard"),
    (107, "goblin_tinkerer"),
    (108, "wizard"),
    (123, "bound_mechanic"),
    (124, "mechanic"),
    (142, "santa_claus"),
    (160, "truffle"),
    (178, "steampunker"),
    (207, "dye_trader"),
    (208, "party_girl"),
    (209, "cyborg"),
    (227, "painter"),
    (228, "witch_doctor"),
    (229, "pirate"),
    (353, "stylist"),
    (354, "webbed_stylist"),
    (368, "travelling_merchant"),
    (369, "angler"),
    (376, "sleeping_angler"),
    (441, "tax_collector"),
    (453, "skeleton_merchant"),
    (548, "eternia_crystal"),
    (550, "tavernkeep"),
    (579, "unconscious_tavernkeep"),
    (588, "golfer"),
    (589, "golfer_rescue"),
    (633, "zoologist"),
    (637, "town_cat"),
    (638, "town_dog"),
    (656, "town_bunny"),
    (663, "princess"),
    (670, "town_slime_blue"),
    (678, "town_slime_green"),
    (679, "town_slime_old"),
    (680, "town_slime_purple"),
    (681, "town_slime_rainbow"),
    (682, "town_slime_red"),
    (683, "town_slime_yellow"),
    (684, "town_slime_copper"),
    (685, "bound_town_slime_old"),
];

pub fn npc_name(id: i32) -> Option<&'static str> {
    NPCS.iter()
        .find(|(known, _)| *known == id)
        .map(|(_, name)| *name)
}

/// The ore a world generated in each tier, from the saved tile id.
pub fn ore_name(tile: i32) -> Option<&'static str> {
    Some(match tile {
        7 => "copper",
        166 => "tin",
        6 => "iron",
        167 => "lead",
        9 => "silver",
        168 => "tungsten",
        8 => "gold",
        169 => "platinum",
        107 => "cobalt",
        221 => "palladium",
        108 => "mythril",
        222 => "orichalcum",
        111 => "adamantite",
        223 => "titanium",
        _ => return None,
    })
}

pub fn invasion_name(id: i32) -> Option<&'static str> {
    Some(match id {
        0 => "none",
        1 => "goblin_army",
        2 => "frost_legion",
        3 => "pirate_invasion",
        4 => "martian_madness",
        _ => return None,
    })
}

/// `TileEntityID`.
pub fn tile_entity_name(id: u8) -> Option<&'static str> {
    Some(match id {
        0 => "training_dummy",
        1 => "item_frame",
        2 => "logic_sensor",
        3 => "display_doll",
        4 => "weapon_rack",
        5 => "hat_rack",
        6 => "food_platter",
        7 => "teleportation_pylon",
        8 => "dead_cells_display_jar",
        9 => "kite_anchor",
        10 => "critter_anchor",
        _ => return None,
    })
}

/// `BannerSystem.BannerToItem`: the banner item for a banner id (1 to 292). Banner ids came in
/// blocks over the game's updates, each block mapping onto a run of item ids.
pub fn banner_item(banner: u16) -> Option<i32> {
    let banner = i32::from(banner);
    Some(match banner {
        292 => 5673,
        291 => 5672,
        290 => 5651,
        289 => 5352,
        276..=288 => 4965 + banner - 276,
        274..=275 => 4687 + banner - 274,
        273 => 4602,
        267..=272 => 4541 + banner - 267,
        257..=266 => 3837 + banner - 257,
        252..=256 => 3789 + banner - 252,
        251 => 3780,
        249..=250 => 3593 + banner - 249,
        186..=248 => 3390 + banner - 186,
        88..=185 => 2897 + banner - 88,
        1..=87 => 1615 + banner - 1,
        _ => return None,
    })
}

/// `TELogicSensor.LogicCheckType`.
pub fn logic_sensor_name(id: u8) -> Option<&'static str> {
    Some(match id {
        0 => "none",
        1 => "day",
        2 => "night",
        3 => "player_above",
        4 => "water",
        5 => "lava",
        6 => "honey",
        7 => "liquid",
        _ => return None,
    })
}
