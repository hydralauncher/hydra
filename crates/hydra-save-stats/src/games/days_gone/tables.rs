//! Name tables. The profile's trophy table lists the 66 trophies in the
//! order of the Steam achievement schema (api names `DG1_ACH_0` up to
//! `DG1_ACH_66`, where `DG1_ACH_60` is the platinum "One Percenter", which the
//! save does not store). Display names and targets come from
//! https://steamcommunity.com/stats/1259420/achievements; every target with a
//! Steam progress bar matches the target stored in the save.

pub struct TrophyInfo {
    /// The save's id without the `Trophy.<Tier>.` prefix.
    pub key: &'static str,
    pub steam_api_name: &'static str,
    /// Snake case of the Steam display name.
    pub achievement: &'static str,
}

const fn trophy(
    key: &'static str,
    steam_api_name: &'static str,
    achievement: &'static str,
) -> TrophyInfo {
    TrophyInfo {
        key,
        steam_api_name,
        achievement,
    }
}

pub const TROPHIES: &[TrophyInfo] = &[
    trophy("CRW", "DG1_ACH_0", "just_a_flesh_wound"),
    trophy("TUB", "DG1_ACH_1", "special_delivery"),
    trophy("FIN", "DG1_ACH_2", "the_ends_and_the_means"),
    trophy("TLL", "DG1_ACH_3", "lost_and_found"),
    trophy("COB1", "DG1_ACH_4", "brothers_in_arm"),
    trophy("AON2", "DG1_ACH_5", "take_back_your_name"),
    trophy("RNA1", "DG1_ACH_6", "riding_nomad"),
    trophy("TCA1", "DG1_ACH_7", "hold_on_tight"),
    trophy("CLO5", "DG1_ACH_8", "its_getting_cold_outside"),
    trophy("LRH1", "DG1_ACH_9", "morior_invictus"),
    trophy("KillSkizzo", "DG1_ACH_10", "ive_been_waiting_for_this"),
    trophy("DaysDone", "DG1_ACH_11", "days_done"),
    trophy("AmbushComplete", "DG1_ACH_12", "ambush_camp_hunter"),
    trophy(
        "InfestationComplete",
        "DG1_ACH_13",
        "infestation_exterminator",
    ),
    trophy("MarauderComplete", "DG1_ACH_14", "marauder_camp_hunter"),
    trophy("NEROComplete", "DG1_ACH_15", "worlds_end"),
    trophy("HordeComplete", "DG1_ACH_16", "one_down"),
    trophy("TheDrifter", "DG1_ACH_17", "farewell_drift"),
    trophy("ThisIsAKnife", "DG1_ACH_18", "this_is_a_knife"),
    trophy("TreadSoftly", "DG1_ACH_19", "ghost_of_farewell"),
    trophy("OldReliable", "DG1_ACH_20", "old_reliable"),
    trophy(
        "VarietySpiceLife",
        "DG1_ACH_21",
        "variety_is_the_spice_of_life",
    ),
    trophy("FillMeUpWithoutGas", "DG1_ACH_22", "farewell_original"),
    trophy("MuchMoreToCome", "DG1_ACH_23", "first_time_buyer"),
    trophy("SlipSlideAway", "DG1_ACH_24", "burnout_apocalypse"),
    trophy("ItsMyBike", "DG1_ACH_25", "the_art_of_bike_repair"),
    trophy("GraveRobber", "DG1_ACH_26", "youve_got_red_on_you"),
    trophy("LendMeYourEars", "DG1_ACH_27", "lend_me_your_ears"),
    trophy("NotTheFirst", "DG1_ACH_28", "finders_keepers"),
    trophy("HalfWayThere", "DG1_ACH_29", "wannabe_fortune_hunter"),
    trophy("AlmostThere", "DG1_ACH_30", "the_broken_roadshow"),
    trophy("SomehowSurvived", "DG1_ACH_31", "surviving_isnt_living"),
    trophy("Feelingit", "DG1_ACH_32", "better_living_through_chemistry"),
    trophy("LetsGetSwell", "DG1_ACH_33", "performance_enhanced"),
    trophy("FriendsForever", "DG1_ACH_34", "best_friends_forever"),
    trophy(
        "IdBuyThatForADollar",
        "DG1_ACH_35",
        "best_friends_forever_for_life",
    ),
    trophy("Somethingaire", "DG1_ACH_36", "make_it_rain"),
    trophy("Safe", "DG1_ACH_37", "welcome_to_the_party_pal"),
    trophy("Provider", "DG1_ACH_38", "kitchen_courier"),
    trophy("FeelThePower", "DG1_ACH_39", "dont_stop_me_now"),
    trophy("WhatShouldIPick", "DG1_ACH_40", "im_out_of_control"),
    trophy("MakinSomeHeadway", "DG1_ACH_41", "theres_no_stopping_me"),
    trophy("NothingCanStopMe", "DG1_ACH_42", "mr_fahrenheit"),
    trophy("KickRocks", "DG1_ACH_43", "go_kick_rocks"),
    trophy("OnceYouPop", "DG1_ACH_44", "diy_oregonian"),
    trophy("SurvivorModeComplete", "DG1_ACH_45", "surviving_is_living"),
    trophy("HordeMinute", "DG1_ACH_46", "days_gone_in_60_seconds"),
    trophy("FirstBronze", "DG1_ACH_47", "participation_award"),
    trophy("FirstSilver", "DG1_ACH_48", "second_the_best"),
    trophy("FirstGold", "DG1_ACH_49", "golden_boy"),
    trophy("GoldSkinEquipped", "DG1_ACH_50", "i_make_this_look_good"),
    trophy("UpgradePatchRing", "DG1_ACH_51", "worthy"),
    trophy("GoldAllChallenges", "DG1_ACH_52", "gold_team_rules"),
    trophy("MedalAllSubChallenges", "DG1_ACH_53", "you_done_good_kid"),
    trophy("SpendMoney", "DG1_ACH_54", "dolla_dolla_bills_yall"),
    trophy("MaxRank", "DG1_ACH_55", "lost_and_damned"),
    trophy("AllPatches", "DG1_ACH_56", "gotta_patch_em_all"),
    trophy("NewGamePlusComplete", "DG1_ACH_57", "one_more_ride"),
    trophy("Hard2Complete", "DG1_ACH_58", "2_days_2_done"),
    trophy("MB150Ammo", "DG1_ACH_59", "logans_shadow"),
    trophy("BiggerHorde", "DG1_ACH_61", "more_freakers_more_problems"),
    trophy("Prestige", "DG1_ACH_62", "im_on_top_of_the_world"),
    trophy("Survive15Mins", "DG1_ACH_63", "freakshow"),
    trophy("MaxLevel", "DG1_ACH_64", "survivor"),
    trophy("Permadeath", "DG1_ACH_65", "dead_dont_ride"),
    trophy("SarahsGift", "DG1_ACH_66", "sarahs_gift"),
];

pub fn trophy_info(id: &str) -> Option<&'static TrophyInfo> {
    let key = id.rsplit('.').next()?;
    TROPHIES.iter().find(|info| info.key == key)
}

/// A bike part as the mechanic sells it: the shop menu, the part name and
/// the upgrade tier.
pub struct BikePartInfo {
    /// `performance`, `visual` or `other` (pieces no shop lists).
    pub category: &'static str,
    pub name: Option<&'static str>,
    /// 0 for the stock part, N for `Engine N` or `Alt Frame N`. `None` for
    /// the Death Stranding tanks, which are not upgrade tiers.
    pub tier: Option<u32>,
}

/// One shop entry: the part name and its tier.
type Part = (&'static str, Option<u32>);

const ENGINE: &[Part] = &[
    ("Standard Engine", Some(0)),
    ("Engine 1", Some(1)),
    ("Engine 2", Some(2)),
    ("Engine 3", Some(3)),
];
const EXHAUST: &[Part] = &[
    ("Standard Exhaust", Some(0)),
    ("Exhaust 1", Some(1)),
    ("Exhaust 2", Some(2)),
];
const STORAGE: &[Part] = &[
    ("No Storage", Some(0)),
    ("Saddlebags 1", Some(1)),
    ("Saddlebags 2", Some(2)),
    ("Saddlebags 3", Some(3)),
    ("Saddlebags 4", Some(4)),
];
const TANK: &[Part] = &[
    ("Standard Tank", Some(0)),
    ("Gas Tank 1", Some(1)),
    ("Gas Tank 2", Some(2)),
    ("Gas Tank 3", Some(3)),
    ("Gas Tank 4", Some(4)),
    ("Gas Tank 5", Some(5)),
    ("Death Stranding Tank", None),
    ("Death Stranding BB Tank", None),
];
const FRAME: &[Part] = &[
    ("Standard Frame", Some(0)),
    ("Frame 1", Some(1)),
    ("Alt Frame 1", Some(1)),
    ("Frame 2", Some(2)),
    ("Alt Frame 2", Some(2)),
    ("Frame 3", Some(3)),
    ("Alt Frame 3", Some(3)),
];
const SUSPENSION: &[Part] = &[
    ("Standard Suspension", Some(0)),
    ("Suspension 1", Some(1)),
    ("Suspension 2", Some(2)),
];
const NITROUS: &[Part] = &[
    ("No Nitrous", Some(0)),
    ("Nitrous 1", Some(1)),
    ("Nitrous 2", Some(2)),
    ("Nitrous 3", Some(3)),
];
const TIRES: &[Part] = &[
    ("Standard Tires", Some(0)),
    ("Tire 1", Some(1)),
    ("Alt Tire 1", Some(1)),
    ("Tire 2", Some(2)),
    ("Alt Tire 2", Some(2)),
    ("Tire 3", Some(3)),
];
const FORKS: &[Part] = &[("Standard Fork", Some(0)), ("Fork 1", Some(1))];
const RADIATOR: &[Part] = &[("Stock Radiator", Some(0)), ("Radiator 1", Some(1))];
const HEADLIGHT: &[Part] = &[
    ("Standard Headlight", Some(0)),
    ("Headlight 1", Some(1)),
    ("Headlight 2", Some(2)),
    ("Headlight 3", Some(3)),
    ("Headlight 4", Some(4)),
];
const WHEELS: &[Part] = &[
    ("Standard Wheel", Some(0)),
    ("Wheel 1", Some(1)),
    ("Wheel 2", Some(2)),
    ("Wheel 3", Some(3)),
    ("Wheel 4", Some(4)),
];
const EXHAUST_TIP: &[Part] = &[
    ("No Exhaust Tip", Some(0)),
    ("Exhaust Tip 1", Some(1)),
    ("Exhaust Tip 2", Some(2)),
    ("Exhaust Tip 3", Some(3)),
    ("Exhaust Tip 4", Some(4)),
    ("Exhaust Tip 5", Some(5)),
];
const HANDLEBAR: &[Part] = &[("Stock Handlebar", Some(0)), ("Handlebar 1", Some(1))];
const BRAKES: &[Part] = &[
    ("Standard Brake", Some(0)),
    ("Brake 1", Some(1)),
    ("Brake 2", Some(2)),
];
const FENDER: &[Part] = &[
    ("Stock Fender", Some(0)),
    ("Fender 1", Some(1)),
    ("Fender 2", Some(2)),
    ("Fender 3", Some(3)),
    ("Fender 4", Some(4)),
];
const SHROUD: &[Part] = &[
    ("Stock Shroud", Some(0)),
    ("Shroud 1", Some(1)),
    ("Shroud 2", Some(2)),
];

/// Names a bike part id `Item.BikePart.<Slot>.<N>`, given the slot in snake
/// case (`front_tire`). N is 1-based and counts
/// the shop list in order, stock part first. Shop lists, menus and part
/// names are facts from gamerant.com
/// days-gone-how-to-change-bike-skins-customization-upgrades (the
/// Remastered mechanic menus); the defaults "No Storage", "No Nitrous" and
/// "No Exhaust Tip" come from samurai-gamers.com days-gone/bike-upgrades-list.
/// Stock parts neither page names are called "Stock". In the corpus the
/// highest N of every slot equals the length of its list. The order of the
/// `Alt` parts and of the two Death Stranding tanks follows the guide and is
/// not checked against the game. `WheelFront`, `FrontTire` and `FrontBrake`
/// carry the wheel, tire and brake upgrades; their rear twins are always 1
/// in the corpus.
pub fn bike_part(slot: &str, variant: u32) -> BikePartInfo {
    let (category, list): (&'static str, &[Part]) = match slot {
        "engine" => ("performance", ENGINE),
        "exhaust" => ("performance", EXHAUST),
        "storage" => ("performance", STORAGE),
        "tank" => ("performance", TANK),
        "frame" => ("performance", FRAME),
        "suspension" => ("performance", SUSPENSION),
        "nitrous" => ("performance", NITROUS),
        "front_tire" => ("performance", TIRES),
        "front_forks" => ("performance", FORKS),
        "radiator" => ("performance", RADIATOR),
        "headlight" => ("visual", HEADLIGHT),
        "wheel_front" => ("visual", WHEELS),
        "exhaust_tip" => ("visual", EXHAUST_TIP),
        "handlebars" => ("visual", HANDLEBAR),
        "front_brake" => ("visual", BRAKES),
        "front_fender" => ("visual", FENDER),
        "shroud" => ("visual", SHROUD),
        _ => ("other", &[]),
    };
    let entry = usize::try_from(variant)
        .ok()
        .and_then(|variant| variant.checked_sub(1))
        .and_then(|index| list.get(index));
    BikePartInfo {
        category,
        name: entry.map(|(name, _)| *name),
        tier: entry.and_then(|(_, tier)| *tier),
    }
}

/// `ERegions` values (`REGION_LOSTLAKE`) as snake case.
pub fn region(value: &str) -> String {
    let name = value.rsplit("::").next().unwrap_or(value);
    let name = name.strip_prefix("REGION_").unwrap_or(name);
    match name {
        "LOSTLAKE" => "lost_lake".to_owned(),
        "CRATERLAKE" => "crater_lake".to_owned(),
        "IRONBUTTE" => "iron_butte".to_owned(),
        "HIGHWAY97" => "highway_97".to_owned(),
        _ => snake(name),
    }
}

/// `FrontBrakeCaliper` or `Game_ReticleFriction` as snake case, limited to
/// `[a-z0-9_]`.
pub fn snake(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut previous_lower = false;
    for c in text.chars() {
        if c.is_ascii_uppercase() {
            if previous_lower && !out.ends_with('_') {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
            previous_lower = false;
        } else if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            previous_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        } else {
            if !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            previous_lower = false;
        }
    }
    let trimmed = out.trim_matches('_');
    trimmed.chars().take(64).collect()
}
