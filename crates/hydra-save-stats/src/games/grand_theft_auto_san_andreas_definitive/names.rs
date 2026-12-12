//! Id tables: ped types, radio stations, weapons, races, story strands and
//! safehouses. Enum orders come from gta-reversed (`ePedType`, `eRadioID`,
//! `eWeaponType`, `eStats`); strand launch values and safehouse indexes from
//! clokyyyy/GTA-Trilogy-Definitive-Edition-SE `SanAndreasCatalogue` (MIT).
//! Lookups into the generated tables of `catalog.rs` sit at the end.

use super::catalog;

/// `ePedType`, 32 entries. Gangs 1-8 are Ballas, Grove Street Families,
/// Vagos, Rifa, Da Nang Boys, Mafia, Triads and Aztecas; 9 and 10 are unused.
pub const PED_TYPES: [&str; 32] = [
    "player1",
    "player2",
    "player_network",
    "player_unused",
    "civ_male",
    "civ_female",
    "cop",
    "ballas",
    "grove_street",
    "vagos",
    "rifa",
    "da_nang_boys",
    "mafia",
    "triads",
    "aztecas",
    "gang9",
    "gang10",
    "dealer",
    "medic",
    "fireman",
    "criminal",
    "bum",
    "prostitute",
    "special",
    "mission1",
    "mission2",
    "mission3",
    "mission4",
    "mission5",
    "mission6",
    "mission7",
    "mission8",
];

/// `eRadioID` 0-13.
pub const RADIO_STATIONS: [&str; 14] = [
    "emergency",
    "playback_fm",
    "k_rose",
    "k_dst",
    "bounce_fm",
    "sf_ur",
    "radio_los_santos",
    "radio_x",
    "csr_103_9",
    "k_jah_west",
    "master_sounds_98_3",
    "wctr",
    "user_tracks",
    "off",
];

/// `eWeaponType` 0-46.
pub const WEAPONS: [&str; 47] = [
    "unarmed",
    "brass_knuckles",
    "golf_club",
    "nightstick",
    "knife",
    "baseball_bat",
    "shovel",
    "pool_cue",
    "katana",
    "chainsaw",
    "purple_dildo",
    "dildo",
    "vibrator",
    "silver_vibrator",
    "flowers",
    "cane",
    "grenade",
    "tear_gas",
    "molotov",
    "rocket",
    "heat_seeking_rocket",
    "freefall_bomb",
    "pistol",
    "silenced_pistol",
    "desert_eagle",
    "shotgun",
    "sawn_off_shotgun",
    "combat_shotgun",
    "micro_smg",
    "smg",
    "ak47",
    "m4",
    "tec9",
    "country_rifle",
    "sniper_rifle",
    "rocket_launcher",
    "heat_seeking_rocket_launcher",
    "flamethrower",
    "minigun",
    "satchel_charge",
    "detonator",
    "spraycan",
    "fire_extinguisher",
    "camera",
    "night_vision",
    "thermal_vision",
    "parachute",
];

/// The player's fighting style (`eFightingStyle`), as the gyms teach them.
pub fn fighting_style(id: u8) -> Option<&'static str> {
    Some(match id {
        4 => "standard",
        5 => "boxing",
        6 => "kung_fu",
        7 => "kickboxing",
        15 => "default",
        16 => "elbows",
        _ => return None,
    })
}

/// `eLevelName`, the island the player is on.
pub fn level(id: u32) -> Option<&'static str> {
    Some(match id {
        0 => "countryside",
        1 => "los_santos",
        2 => "san_fierro",
        3 => "las_venturas",
        _ => return None,
    })
}

pub struct RaceStats {
    pub id: &'static str,
    pub position: Option<u16>,
    pub time: Option<u16>,
    pub lap: Option<u16>,
    /// A few race times are float stats.
    pub float_time: bool,
}

const fn race(id: &'static str, position: u16, time: u16) -> RaceStats {
    RaceStats {
        id,
        position: Some(position),
        time: Some(time),
        lap: None,
        float_time: false,
    }
}

const fn timed(id: &'static str, time: u16) -> RaceStats {
    RaceStats {
        id,
        position: None,
        time: Some(time),
        lap: None,
        float_time: false,
    }
}

/// Every race record in CStats. Times are seconds.
pub const RACES: [RaceStats; 29] = [
    RaceStats {
        id: "eight_track",
        position: Some(172),
        time: Some(48),
        lap: Some(212),
        float_time: true,
    },
    RaceStats {
        id: "dirt_track",
        position: Some(221),
        time: Some(220),
        lap: Some(219),
        float_time: false,
    },
    RaceStats {
        id: "bmx_challenge",
        position: None,
        time: Some(49),
        lap: None,
        float_time: true,
    },
    timed("nrg500_challenge", 222),
    race("lowrider_race", 258, 259),
    race("little_loop", 260, 261),
    race("backroad_wanderer", 262, 263),
    race("city_circuit", 264, 265),
    race("vinewood", 266, 267),
    race("freeway", 268, 269),
    race("into_the_country", 270, 271),
    race("badlands_a", 272, 273),
    race("badlands_b", 274, 275),
    race("dirtbike_danger", 276, 277),
    race("bandito_county", 278, 279),
    race("go_go_kart", 280, 281),
    race("san_fierro_fastlane", 282, 283),
    race("san_fierro_hills", 284, 285),
    race("country_endurance", 286, 287),
    race("sf_to_lv", 288, 289),
    race("dam_rider", 290, 291),
    race("desert_tricks", 292, 293),
    race("lv_ringroad", 294, 295),
    timed("world_war_aces", 296),
    timed("barnstorming", 297),
    timed("military_service", 298),
    timed("chopper_checkpoint", 299),
    timed("whirly_bird_waypoint", 300),
    timed("heli_hell", 301),
];

/// Names of int stats 302-342 that still read as mission flags in the
/// Definitive Edition (gta-reversed `eStats`). The others keep only their id.
pub fn flag_stat_name(id: u16) -> Option<&'static str> {
    Some(match id {
        302 => "drive_thru",
        303 => "management_issues",
        304 => "555_we_tip",
        305 => "yay_ka_boom_boom",
        306 => "fish_in_a_barrel",
        307 => "breaking_the_bank_at_caligulas",
        308 => "a_home_in_the_hills",
        310 => "robbing_uncle_sam",
        311 => "mike_toreno",
        312 => "architectural_espionage",
        313 => "jizzy",
        314 => "reuniting_the_families",
        315 => "small_town_bank",
        316 => "photo_opportunity",
        317 => "don_peyote",
        318 => "local_liquor_store",
        319 => "badlands",
        335 => "riot",
        338 => "are_you_going_to_san_fierro",
        339 => "high_noon",
        340 => "the_green_sabre",
        _ => return None,
    })
}

/// One story strand: its script counter and each mission's launch value.
/// A mission is passed once the counter is above its launch value.
pub struct StrandDef {
    pub id: &'static str,
    pub counter: &'static str,
    pub missions: &'static [(&'static str, i64)],
}

pub const STRANDS: [StrandDef; 25] = [
    StrandDef {
        id: "intro",
        counter: "FLAG_INTRO_MISSION_COUNTER",
        missions: &[("big_smoke", 0), ("ryder", 1)],
    },
    StrandDef {
        id: "sweet",
        counter: "FLAG_SWEET_MISSION_COUNTER",
        missions: &[
            ("tagging_up_turf", 0),
            ("cleaning_the_hood", 1),
            ("drive_thru", 2),
            ("nines_and_aks", 3),
            ("drive_by", 4),
            ("sweets_girl", 5),
            ("cesar_vialpando", 6),
            ("doberman", 7),
            ("los_sepulcros", 8),
        ],
    },
    StrandDef {
        id: "ryder",
        counter: "FLAG_RYDER_MISSION_COUNTER",
        missions: &[
            ("home_invasion", 0),
            ("catalyst", 1),
            ("robbing_uncle_sam", 2),
        ],
    },
    StrandDef {
        id: "smoke",
        counter: "FLAG_SMOKE_MISSION_COUNTER",
        missions: &[
            ("og_loc", 0),
            ("running_dog", 1),
            ("wrong_side_of_the_tracks", 2),
            ("just_business", 3),
        ],
    },
    StrandDef {
        id: "og_loc",
        counter: "FLAG_STRAP_MISSION_COUNTER",
        missions: &[
            ("lifes_a_beach", 0),
            ("madd_doggs_rhymes", 1),
            ("management_issues", 2),
            ("house_party", 4),
        ],
    },
    StrandDef {
        id: "crash",
        counter: "FLAG_CRASH_MISSION_COUNTER",
        missions: &[("burning_desire", 0), ("gray_imports", 1)],
    },
    StrandDef {
        id: "cesar",
        counter: "FLAG_CESAR_MISSION_COUNTER",
        missions: &[("high_stakes_lowrider", 0)],
    },
    StrandDef {
        id: "los_santos_finale",
        counter: "FLAG_LA1FIN1_MISSION_COUNTER",
        missions: &[("reuniting_the_families", 0), ("the_green_sabre", 1)],
    },
    StrandDef {
        id: "badlands",
        counter: "FLAG_BCRASH_MISSION_COUNTER",
        missions: &[("badlands", 0)],
    },
    StrandDef {
        id: "truth",
        counter: "FLAG_TRUTH_MISSION_COUNTER",
        missions: &[("body_harvest", 0), ("are_you_going_to_san_fierro", 1)],
    },
    StrandDef {
        id: "cesar_badlands",
        counter: "FLAG_BCESAR_MISSION_COUNTER",
        missions: &[("wu_zi_mu", 1), ("farewell_my_love", 9)],
    },
    StrandDef {
        id: "garage",
        counter: "FLAG_GARAGE_MISSION_COUNTER",
        missions: &[("wear_flowers_in_your_hair", 0), ("deconstruction", 1)],
    },
    StrandDef {
        id: "crash_san_fierro",
        counter: "FLAG_SCRASH_MISSION_COUNTER",
        missions: &[("555_we_tip", 0), ("snail_trail", 1)],
    },
    StrandDef {
        id: "woozie",
        counter: "FLAG_WUZI_MISSION_COUNTER",
        missions: &[
            ("mountain_cloud_boys", 0),
            ("ran_fa_li", 1),
            ("lure", 2),
            ("amphibious_assault", 3),
            ("the_da_nang_thang", 4),
        ],
    },
    StrandDef {
        id: "wang_cars",
        counter: "FLAG_STEAL_MISSION_COUNTER",
        missions: &[
            ("zeroing_in", 0),
            ("test_drive", 1),
            ("customs_fast_track", 2),
            ("puncture_wounds", 3),
        ],
    },
    StrandDef {
        id: "zero",
        counter: "FLAG_ZERO_MISSION_COUNTER",
        missions: &[("air_raid", 0), ("supply_lines", 1), ("new_model_army", 2)],
    },
    StrandDef {
        id: "syndicate",
        counter: "FLAG_SYND_MISSION_COUNTER",
        missions: &[
            ("photo_opportunity", 0),
            ("jizzy", 2),
            ("t_bone_mendez", 3),
            ("mike_toreno", 4),
            ("outrider", 5),
            ("ice_cold_killa", 6),
            ("pier_69", 7),
            ("torenos_last_flight", 8),
            ("yay_ka_boom_boom", 9),
        ],
    },
    StrandDef {
        id: "desert",
        counter: "FLAG_DESERT_MISSION_COUNTER",
        missions: &[
            ("monster", 0),
            ("highjack", 1),
            ("interdiction", 2),
            ("verdant_meadows", 3),
            ("learning_to_fly", 4),
            ("n_o_e", 5),
            ("stowaway", 6),
            ("black_project", 7),
            ("green_goo", 8),
        ],
    },
    StrandDef {
        id: "casino",
        counter: "FLAG_CASINO_MISSION_COUNTER",
        missions: &[
            ("fender_ketchup", 0),
            ("explosive_situation", 1),
            ("youve_had_your_chips", 2),
            ("don_peyote", 3),
            ("intensive_care", 4),
            ("the_meat_business", 5),
            ("fish_in_a_barrel", 6),
            ("freefall", 7),
            ("saint_marks_bistro", 8),
        ],
    },
    StrandDef {
        id: "crash_las_venturas",
        counter: "FLAG_VCRASH_MISSION_COUNTER",
        missions: &[("misappropriation", 0), ("high_noon", 1)],
    },
    StrandDef {
        id: "madd_dogg",
        counter: "FLAG_DOC_MISSION_COUNTER",
        missions: &[("madd_dogg", 0)],
    },
    StrandDef {
        id: "heist",
        counter: "FLAG_HEIST_MISSION_COUNTER",
        missions: &[
            ("architectural_espionage", 0),
            ("key_to_her_heart", 1),
            ("dam_and_blast", 2),
            ("cop_wheels", 3),
            ("up_up_and_away", 4),
            ("breaking_the_bank_at_caligulas", 5),
        ],
    },
    StrandDef {
        id: "mansion",
        counter: "FLAG_MANSION_MISSION_COUNTER",
        missions: &[
            ("a_home_in_the_hills", 0),
            ("vertical_bird", 1),
            ("home_coming", 2),
            ("cut_throat_business", 3),
        ],
    },
    StrandDef {
        id: "grove",
        counter: "FLAG_GROVE_MISSION_COUNTER",
        missions: &[("beat_down_on_b_dup", 0), ("grove_4_life", 1)],
    },
    StrandDef {
        id: "riot",
        counter: "FLAG_RIOT_MISSION_COUNTER",
        missions: &[("riot", 0), ("los_desperados", 1), ("end_of_the_line", 4)],
    },
];

/// Catalina's robberies, each with its own passed flag.
pub const CATALINA_ROBBERIES: [(&str, &str); 4] = [
    ("local_liquor_store", "FLAG_CAT_MISSION1_PASSED"),
    ("small_town_bank", "FLAG_CAT_MISSION2_PASSED"),
    ("tanker_commander", "FLAG_CAT_MISSION3_PASSED"),
    ("against_all_odds", "FLAG_CAT_MISSION4_PASSED"),
];

/// Buyable safehouses: index into `ALREADY_BOUGHT_HOUSE` and a stable id.
pub const SAFEHOUSES: [(usize, &str); 29] = [
    (3, "santa_maria_beach"),
    (26, "jefferson_motel"),
    (12, "mulholland"),
    (10, "el_corona"),
    (15, "verona_beach"),
    (30, "willowfield"),
    (25, "dillimore"),
    (8, "palomino_creek"),
    (31, "blueberry"),
    (22, "angel_pine"),
    (19, "whetstone"),
    (18, "chinatown"),
    (20, "doherty"),
    (13, "paradiso"),
    (14, "hashbury"),
    (11, "calton_heights"),
    (21, "queens"),
    (5, "fort_carson"),
    (23, "el_quebrados"),
    (24, "las_barrancas"),
    (9, "redsands_west"),
    (6, "prickle_pine"),
    (7, "whitewood_estates"),
    (4, "rockshore_west"),
    (29, "creek"),
    (16, "camels_toe_suite"),
    (17, "come_a_lot_suite"),
    (27, "old_venturas_strip_suite"),
    (28, "clowns_pocket_suite"),
];

/// Vehicle model name for ids 400-611.
pub fn vehicle(model_id: u16) -> Option<&'static str> {
    let index = usize::from(model_id).checked_sub(400)?;
    catalog::VEHICLES.get(index).copied()
}

/// `carcols.dat` colour (name, sRGB) for a colour id.
pub fn car_colour(id: u8) -> Option<(&'static str, &'static str)> {
    catalog::CAR_COLOURS.get(usize::from(id)).copied()
}

/// Tuning part (model, part, name) for a component id 1000-1193.
pub fn car_mod(id: u16) -> Option<(&'static str, &'static str, &'static str)> {
    let index = usize::from(id).checked_sub(1000)?;
    catalog::CAR_MODS.get(index).copied()
}

/// Clothes texture or model name for a clothes key.
pub fn clothes(key: u32) -> Option<&'static str> {
    let index = catalog::CLOTHES_KEYS
        .binary_search_by_key(&key, |&(k, _)| k)
        .ok()?;
    catalog::CLOTHES_KEYS.get(index).map(|&(_, name)| name)
}

/// Shop item (category, name) for a SHOPPING bought-flag index.
pub fn shop_item(index: usize) -> Option<(&'static str, &'static str)> {
    catalog::SHOP_ITEMS.get(index).copied()
}

/// `CStoredCar` bomb type (gta-reversed `CVehicle::m_nBombOnBoard`).
pub const BOMB_TYPES: [&str; 6] = [
    "none",
    "timed",
    "ignition",
    "remote",
    "timed_armed",
    "ignition_armed",
];

/// The worn-clothes slots of `CPedClothesDesc`: (slot, texture index,
/// model index). Textures follow `eClothesTexturePart` with the tattoo
/// places from the `shopping.dat` tattoo types; models follow
/// `eClothesModelPart` (gta-reversed). Hands have a model only, tattoos a
/// texture only.
pub const CLOTHES_SLOTS: [(&str, Option<usize>, Option<usize>); 19] = [
    ("torso", Some(0), Some(0)),
    ("head", Some(1), Some(1)),
    ("hands", None, Some(2)),
    ("legs", Some(2), Some(3)),
    ("feet", Some(3), Some(4)),
    ("tattoo_left_upper_arm", Some(4), None),
    ("tattoo_left_lower_arm", Some(5), None),
    ("tattoo_right_upper_arm", Some(6), None),
    ("tattoo_right_lower_arm", Some(7), None),
    ("tattoo_upper_back", Some(8), None),
    ("tattoo_left_chest", Some(9), None),
    ("tattoo_right_chest", Some(10), None),
    ("tattoo_stomach", Some(11), None),
    ("tattoo_lower_back", Some(12), None),
    ("necklace", Some(13), Some(5)),
    ("watch", Some(14), Some(6)),
    ("glasses", Some(15), Some(7)),
    ("hat", Some(16), Some(8)),
    ("extra", Some(17), Some(9)),
];

/// The safehouse garage behind each stored-car garage index, from
/// gta-reversed `CGarages::FindSafeHouseIndexForGarageType` (which gta-reversed
/// marks as unverified). The parked positions on the samples agree for
/// indexes 0, 1, 3, 4, 5, 7, 8, 11, 15, 16, 17 and 19; cars under 12-14 sat
/// all over the map, so those stay unnamed.
pub const GARAGE_SAFEHOUSES: [Option<&str>; 20] = [
    Some("ganton"),
    Some("santa_maria_beach"),
    Some("rockshore_west"),
    Some("fort_carson"),
    Some("verdant_meadows"),
    Some("dillimore"),
    Some("prickle_pine"),
    Some("whitewood_estates"),
    Some("palomino_creek"),
    Some("redsands_west"),
    Some("el_corona"),
    Some("mulholland"),
    None,
    None,
    None,
    Some("calton_heights"),
    Some("paradiso"),
    Some("doherty"),
    Some("hashbury"),
    Some("verdant_meadows_hangar"),
];
