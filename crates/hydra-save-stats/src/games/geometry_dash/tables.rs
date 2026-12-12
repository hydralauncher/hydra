//! Fixed game data: official levels, stat ids, shard and path names.
//!
//! Level ids, stars and difficulties come from the Geometry Dash Wiki "Main
//! Levels" and "Tower" pages (spin-off ids 1001-1003 Meltdown, 2001-2010
//! World, 4001-4003 SubZero appear in PC saves too); stat ids from gd-docs `GS_Value.md` (MIT),
//! cross-checked with the Geode mod slideglide/More-Garage-Stats (MIT) where
//! the two disagree with gd.py on the shard order.

pub struct OfficialLevel {
    pub id: i64,
    pub slug: &'static str,
    /// Stars for a classic level, moons for a Tower level. `None` for the
    /// mobile spin-off levels and the unreleased Explorers: the PC game only
    /// plays them through mods, and what they pay there is not documented.
    pub stars: Option<u32>,
    pub difficulty: &'static str,
    pub platformer: bool,
}

const fn classic(
    id: i64,
    slug: &'static str,
    stars: u32,
    difficulty: &'static str,
) -> OfficialLevel {
    OfficialLevel {
        id,
        slug,
        stars: Some(stars),
        difficulty,
        platformer: false,
    }
}

const fn tower(id: i64, slug: &'static str, moons: u32, difficulty: &'static str) -> OfficialLevel {
    OfficialLevel {
        id,
        slug,
        stars: Some(moons),
        difficulty,
        platformer: true,
    }
}

const fn other(id: i64, slug: &'static str) -> OfficialLevel {
    OfficialLevel {
        id,
        slug,
        stars: None,
        difficulty: "unknown",
        platformer: false,
    }
}

pub const OFFICIAL_LEVELS: &[OfficialLevel] = &[
    classic(1, "stereo_madness", 1, "easy"),
    classic(2, "back_on_track", 2, "easy"),
    classic(3, "polargeist", 3, "normal"),
    classic(4, "dry_out", 4, "normal"),
    classic(5, "base_after_base", 5, "hard"),
    classic(6, "cant_let_go", 6, "hard"),
    classic(7, "jumper", 7, "harder"),
    classic(8, "time_machine", 8, "harder"),
    classic(9, "cycles", 9, "harder"),
    classic(10, "xstep", 10, "insane"),
    classic(11, "clutterfunk", 11, "insane"),
    classic(12, "theory_of_everything", 12, "insane"),
    classic(13, "electroman_adventures", 10, "insane"),
    classic(14, "clubstep", 14, "demon"),
    classic(15, "electrodynamix", 12, "insane"),
    classic(16, "hexagon_force", 12, "insane"),
    classic(17, "blast_processing", 10, "harder"),
    classic(18, "theory_of_everything_2", 14, "demon"),
    classic(19, "geometrical_dominator", 10, "harder"),
    classic(20, "deadlocked", 15, "demon"),
    classic(21, "fingerdash", 12, "insane"),
    classic(22, "dash", 12, "insane"),
    other(23, "explorers"),
    other(1001, "the_seven_seas"),
    other(1002, "viking_arena"),
    other(1003, "airborne_robots"),
    other(2001, "payload"),
    other(2002, "beast_mode"),
    other(2003, "machina"),
    other(2004, "years"),
    other(2005, "frontlines"),
    other(2006, "space_pirates"),
    other(2007, "striker"),
    other(2008, "embers"),
    other(2009, "round_1"),
    other(2010, "monster_dance_off"),
    classic(3001, "the_challenge", 3, "hard"),
    other(4001, "press_start"),
    other(4002, "nock_em"),
    other(4003, "power_trip"),
    tower(5001, "the_tower", 5, "normal"),
    tower(5002, "the_sewers", 6, "hard"),
    tower(5003, "the_cellar", 7, "harder"),
    tower(5004, "the_secret_hollow", 7, "harder"),
];

pub fn official_level(id: i64) -> Option<&'static OfficialLevel> {
    OFFICIAL_LEVELS.iter().find(|level| level.id == id)
}

/// The ten shard kinds with their `GS_value` stat, and the path of the same
/// element with its progress stat (`GS_26` holds the active one).
pub struct Element {
    pub slug: &'static str,
    pub shard_stat: &'static str,
    pub path_stat: i64,
}

pub const ELEMENTS: [Element; 10] = [
    Element {
        slug: "fire",
        shard_stat: "18",
        path_stat: 30,
    },
    Element {
        slug: "ice",
        shard_stat: "19",
        path_stat: 31,
    },
    Element {
        slug: "poison",
        shard_stat: "17",
        path_stat: 32,
    },
    Element {
        slug: "shadow",
        shard_stat: "16",
        path_stat: 33,
    },
    Element {
        slug: "lava",
        shard_stat: "20",
        path_stat: 34,
    },
    Element {
        slug: "earth",
        shard_stat: "23",
        path_stat: 35,
    },
    Element {
        slug: "blood",
        shard_stat: "24",
        path_stat: 36,
    },
    Element {
        slug: "metal",
        shard_stat: "25",
        path_stat: 37,
    },
    Element {
        slug: "light",
        shard_stat: "26",
        path_stat: 38,
    },
    Element {
        slug: "soul",
        shard_stat: "27",
        path_stat: 39,
    },
];

/// `GS_value` stat ids this module names; any other numeric id lands in
/// `otherStats`.
pub const NAMED_STATS: &[&str] = &[
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17",
    "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31", "32", "33",
    "34", "35", "36", "37", "38", "39", "40", "41", "42", "43",
];

/// Icon kit unlock prefixes in `valueKeeper`, with the icon count of the
/// current game (Geometry Dash Wiki "Customization", Update 2.2).
pub struct IconKind {
    pub slug: &'static str,
    pub prefix: &'static str,
    pub total: u32,
}

pub const ICON_KINDS: [IconKind; 13] = [
    IconKind {
        slug: "cube",
        prefix: "i_",
        total: 485,
    },
    IconKind {
        slug: "ship",
        prefix: "ship_",
        total: 169,
    },
    IconKind {
        slug: "ball",
        prefix: "ball_",
        total: 118,
    },
    IconKind {
        slug: "ufo",
        prefix: "bird_",
        total: 149,
    },
    IconKind {
        slug: "wave",
        prefix: "dart_",
        total: 96,
    },
    IconKind {
        slug: "robot",
        prefix: "robot_",
        total: 68,
    },
    IconKind {
        slug: "spider",
        prefix: "spider_",
        total: 69,
    },
    IconKind {
        slug: "swing",
        prefix: "swing_",
        total: 43,
    },
    IconKind {
        slug: "jetpack",
        prefix: "jetpack_",
        total: 8,
    },
    IconKind {
        slug: "death_effect",
        prefix: "death_",
        total: 20,
    },
    IconKind {
        slug: "trail",
        prefix: "special_",
        total: 7,
    },
    IconKind {
        slug: "ship_fire",
        prefix: "shipstreak_",
        total: 6,
    },
    IconKind {
        slug: "color",
        prefix: "c0_",
        total: 107,
    },
];

/// `unlockValueKeeper` flags (gd.py `unlock_values.py`, MIT).
pub const UNLOCK_FLAGS: &[(&str, &str)] = &[
    ("ugv_1", "the_challenge_unlocked"),
    ("ugv_2", "glubfub_hint_1"),
    ("ugv_3", "glubfub_hint_2"),
    ("ugv_4", "the_challenge_completed"),
    ("ugv_5", "treasure_room_unlocked"),
    ("ugv_6", "chamber_of_time_unlocked"),
    ("ugv_7", "chamber_of_time_discovered"),
    ("ugv_8", "master_emblem_shown"),
    ("ugv_9", "gatekeeper_dialog"),
    ("ugv_10", "scratch_dialog"),
    ("ugv_11", "secret_shop_unlocked"),
    ("ugv_12", "demon_guardian_dialog"),
    ("ugv_13", "demon_guardian_freed"),
    ("ugv_14", "demon_key_1"),
    ("ugv_15", "demon_key_2"),
    ("ugv_16", "demon_key_3"),
    ("ugv_17", "shopkeeper_dialog"),
    ("ugv_18", "world_online_levels"),
    ("ugv_19", "demon_guardian_discovered"),
    ("ugv_20", "community_shop_unlocked"),
    ("ugv_21", "potbor_dialog"),
    ("ugv_22", "youtube_chest_unlocked"),
    ("ugv_23", "facebook_chest_unlocked"),
    ("ugv_24", "twitter_chest_unlocked"),
    // 25-37 from gd-docs `gv.md` (MIT).
    ("ugv_25", "explorers_unlocked"),
    ("ugv_26", "twitch_chest_unlocked"),
    ("ugv_27", "discord_chest_unlocked"),
    ("ugv_28", "clicked_the_tower"),
    ("ugv_29", "entered_the_tower"),
    ("ugv_30", "accepted_terms_of_service"),
    ("ugv_31", "zolguroth_encountered"),
    ("ugv_32", "reddit_chest_unlocked"),
    ("ugv_33", "tower_floor_1_completed"),
    ("ugv_34", "diamond_shop_unlocked"),
    ("ugv_35", "mechanic_unlocked"),
    ("ugv_36", "mechanic_dialog"),
    ("ugv_37", "diamond_shopkeeper_dialog"),
];

/// Unlock types as the game numbers them: 1-12 from gd-docs `shop.md`
/// (MIT), 13-15 from Geode's `UnlockType` enum. They key shop listings and
/// icon rewards in chests.
pub fn unlock_kind(unlock_type: i64) -> Option<&'static str> {
    Some(match unlock_type {
        1 => "cube",
        2 => "color",
        3 => "color_2",
        4 => "ship",
        5 => "ball",
        6 => "ufo",
        7 => "wave",
        8 => "robot",
        9 => "spider",
        10 => "trail",
        11 => "death_effect",
        12 => "special_item",
        13 => "swing",
        14 => "jetpack",
        15 => "ship_fire",
        _ => return None,
    })
}

/// Special items (unlock type 12). 4 is the Master Emblem (gd-docs
/// `shop.md`); 17-21 are the `GS_28` items in gd-docs `GS_Value.md`; 6-15
/// are the ten Paths sold in the paths shop, in path stat order.
pub fn special_item(id: u32) -> Option<&'static str> {
    Some(match id {
        4 => "master_emblem",
        6 => "path_of_fire",
        7 => "path_of_ice",
        8 => "path_of_poison",
        9 => "path_of_shadow",
        10 => "path_of_lava",
        11 => "path_of_earth",
        12 => "path_of_blood",
        13 => "path_of_metal",
        14 => "path_of_light",
        15 => "path_of_souls",
        17 => "music_unlocker",
        18 => "robot_animation_slow",
        19 => "robot_animation_fast",
        20 => "spider_animation_fast",
        21 => "music_customizer",
        _ => return None,
    })
}

/// Reward item types inside chest objects (gd-docs `kCEK.md`).
pub fn reward_item(kind: i64) -> Option<&'static str> {
    Some(match kind {
        1 => "fire_shard",
        2 => "ice_shard",
        3 => "poison_shard",
        4 => "shadow_shard",
        5 => "lava_shard",
        6 => "demon_key",
        7 => "orbs",
        8 => "diamonds",
        9 => "icon",
        10 => "earth_shard",
        11 => "blood_shard",
        12 => "metal_shard",
        13 => "light_shard",
        14 => "soul_shard",
        15 => "gold_key",
        _ => return None,
    })
}

/// `GS_21` four-digit chest ids (gd-docs `GS_Value.md`). 12-21 were ad chests
/// of the free versions.
pub fn special_chest(id: i64) -> Option<&'static str> {
    Some(match id {
        1 => "the_challenge",
        2 => "demon_guardian",
        3 => "chamber_of_time",
        4 => "treasure_room_50_keys",
        5 => "treasure_room_100_keys",
        6 => "treasure_room_200_keys",
        7 => "youtube",
        8 => "twitter",
        9 => "facebook",
        10 => "twitch",
        11 => "discord",
        12..=21 => "free_version_ad",
        22 => "zolguroth",
        23 => "help_button",
        24 => "reddit",
        _ => return None,
    })
}
