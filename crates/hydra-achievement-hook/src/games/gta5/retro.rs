use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use super::super::save::{self, ends_with_segment};
use crate::log::info;
use crate::natives::{self, Handler};

const MISSIONS: [(u32, i32); 16] = [
    (0, 1),
    (20, 2),
    (45, 3),
    (46, 4),
    (24, 5),
    (25, 5),
    (27, 5),
    (90, 6),
    (74, 7),
    (75, 7),
    (38, 8),
    (93, 9),
    (69, 10),
    (70, 10),
    (84, 11),
    (85, 11),
];
const RC_COMPLETED: i32 = 1 << 3;
const RAMPAGES: [&str; 5] = [
    "RC_RAMPAGE_1",
    "RC_RAMPAGE_2",
    "RC_RAMPAGE_3",
    "RC_RAMPAGE_4",
    "RC_RAMPAGE_5",
];
const GOLD: i32 = 3;
const FIRST_PLACE: i32 = 1;
const BAIL_BOND_MISSIONS: u32 = 4;
const BRIDGES_AND_KNIFE_FLIGHTS: u32 = 65;
const NUCLEAR_WASTE: std::ops::Range<u64> = 815..845;
const FOG_REVEALED: f32 = 0.975;
const GOLD_MEDALS: i32 = 70;
const CASH_SPENT: i64 = 200_000_000;
const DELIVERED_CULT_DESTROYED: i32 = 1000;
const DIRECTOR_LAUNCHES: &str = "DirMode_LaunchCount";
const DIRECTOR_LAUNCHES_REGULAR: i32 = 5;
const DIRECTOR_LAUNCHES_DEVOTED: i32 = 10;
const TRAFFICKING_TOP_RANK: i32 = 5;
const STUNT_JUMPS: i32 = 50;
const SEA_RACES: i32 = 0b1111;
const STREET_RACES: i32 = 0b1_1111;
const SPECIAL_CHARACTERS: i32 = 0x1DFF;
const STORY_CHARACTERS: i32 = 0x0FFF_7FFF;
const ANIMALS: i32 = 0x1F_FFFF;
const TRAVEL_LOCATIONS: i32 = 0x3FFF_FFFF;
const MOD_SLOTS: [u64; 19] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 23, 24,
];
const TOGGLE_MODS: [(u64, &str); 3] = [(18, "turbo"), (20, "tyre smoke"), (22, "xenon lights")];
const NO_MOD: i32 = -1;
const NATIVE_HASHES: [(&str, &[u64]); 16] = [
    (
        "STAT_GET_INT",
        &[0xDF7F_1632_3520_B858, 0x767F_BC2A_C802_EF3D],
    ),
    (
        "GET_PACKED_STAT_BOOL_CODE",
        &[0xA6D3_C217_63E2_5496, 0xDA7E_BFC4_9AE3_F1B0],
    ),
    (
        "GET_MINIMAP_FOW_DISCOVERY_RATIO",
        &[0x6FF6_9BB9_3DBF_AF25, 0xE013_0B41_D3CF_4574],
    ),
    (
        "PLAYER_PED_ID",
        &[0x4A8C_381C_258A_124D, 0xD809_58FC_74E9_88A6],
    ),
    ("GET_VEHICLE_PED_IS_IN", &[0x6EF0_3BE6_4E05_8E2F]),
    ("DOES_ENTITY_EXIST", &[0xFC8B_FE4B_4117_7C22]),
    ("IS_VEHICLE_DRIVEABLE", &[0xD9F5_E1FE_FD13_29E4]),
    ("GET_NUM_MOD_KITS", &[0x90E3_EAFF_8AAA_1A42]),
    ("GET_VEHICLE_MOD_KIT", &[0xA9DF_DFED_1231_1CA7]),
    ("GET_NUM_VEHICLE_MODS", &[0x5B59_C12A_0215_7D00]),
    ("GET_VEHICLE_MOD", &[0x94C9_CD3D_6680_8551]),
    ("IS_TOGGLE_MOD_ON", &[0x1D5A_6656_29D4_17A7]),
    ("GET_VEHICLE_TYRES_CAN_BURST", &[0xE6BE_8A52_5BA6_BD44]),
    ("GET_VEHICLE_WINDOW_TINT", &[0xDA63_CE76_F9AA_B439]),
    ("GET_ENTITY_MODEL", &[0x4B42_3FAA_24E8_ABF0]),
    ("IS_THIS_MODEL_A_BIKE", &[0x78B0_50AF_BA6D_1517]),
];

type CheckedVehicles = HashSet<(i32, Vec<String>)>;

static CHECKED_VEHICLES: Mutex<Option<CheckedVehicles>> = Mutex::new(None);

pub(super) struct Natives {
    handlers: HashMap<&'static str, Handler>,
}

impl Natives {
    pub(super) fn resolve(find: impl Fn(u64) -> Option<usize>) -> Natives {
        let handlers = NATIVE_HASHES
            .iter()
            .filter_map(|(name, hashes)| {
                hashes.iter().find_map(|hash| find(*hash)).map(|address| {
                    (*name, unsafe {
                        std::mem::transmute::<usize, Handler>(address)
                    })
                })
            })
            .collect();
        Natives { handlers }
    }

    pub(super) fn missing(&self) -> Vec<&'static str> {
        NATIVE_HASHES
            .iter()
            .map(|(name, _)| *name)
            .filter(|name| !self.handlers.contains_key(name))
            .collect()
    }

    fn call(&self, name: &str, arguments: &[u64]) -> Option<u64> {
        let handler = self.handlers.get(name)?;
        Some(unsafe { natives::call(*handler, arguments) })
    }

    fn int(&self, name: &str, arguments: &[u64]) -> Option<i32> {
        self.call(name, arguments).map(|value| value as u32 as i32)
    }

    fn flag(&self, name: &str, arguments: &[u64]) -> Option<bool> {
        self.int(name, arguments).map(|value| value != 0)
    }
}

type SavedRule = (i32, &'static str, fn() -> bool);
type NativeRule = (i32, &'static str, fn(&Natives) -> bool);

pub(super) const SAVED: [SavedRule; 21] = [
    (13, "the save reached 100% completion", career_criminal),
    (15, "the save has a finished taxi fare", taxi),
    (16, "the save has both trafficking ranks", trafficking),
    (
        17,
        "the save has a gold in all six disciplines",
        disciplines,
    ),
    (18, "the save has Omega's last mission done", || {
        rc("RC_OMEGA_2")
    }),
    (19, "the save has Dreyfuss' mission done", || {
        rc("RC_DREYFUSS_1")
    }),
    (21, "the save has every rampage done", || {
        RAMPAGES.iter().all(|name| rc(name))
    }),
    (22, "the save has 50 stunt jumps", stunt_jumps),
    (23, "the save has the last Epsilon mission done", || {
        rc("RC_EPSILON_8")
    }),
    (26, "the save has a delivery to the Altruists", altruists),
    (28, "the save shows a stock market profit", stock_profit),
    (30, "the save has a bail jumper delivered alive", bail_bond),
    (32, "the save has every bridge and knife flight", bridges),
    (60, "the save has Director Mode opened 5 times", || {
        at_least(DIRECTOR_LAUNCHES, DIRECTOR_LAUNCHES_REGULAR)
    }),
    (61, "the save has Director Mode opened 10 times", || {
        at_least(DIRECTOR_LAUNCHES, DIRECTOR_LAUNCHES_DEVOTED)
    }),
    (
        62,
        "the save has every special character unlocked in Director Mode",
        || director_unlocked("BitsetCharacterSpecialUnlock", SPECIAL_CHARACTERS),
    ),
    (63, "the save has Director Mode opened", || {
        at_least(DIRECTOR_LAUNCHES, 1)
    }),
    (
        64,
        "the save has every animal unlocked in Director Mode",
        || director_unlocked("BitsetCharacterAnimalUnlock", ANIMALS),
    ),
    (
        65,
        "the save has every story character unlocked in Director Mode",
        || director_unlocked("BitsetCharacterStoryUnlock", STORY_CHARACTERS),
    ),
    (
        67,
        "the save has every Director Mode location revealed",
        || director_unlocked("BitsetTravelLocationRevealed", TRAVEL_LOCATIONS),
    ),
    (
        69,
        "the save has every animal unlocked in Director Mode",
        || director_unlocked("BitsetCharacterAnimalUnlock", ANIMALS),
    ),
];

pub(super) const NATIVE: [NativeRule; 5] = [
    (12, "the stats show 70 gold medals", gold_medals),
    (14, "the map is fully revealed", sightseer),
    (
        20,
        "the stats show every nuclear waste barrel",
        nuclear_waste,
    ),
    (27, "the stats show $200 million spent", cash_spent),
    (
        31,
        "the player's vehicle has every Los Santos Customs upgrade",
        fully_modded,
    ),
];

pub(super) fn missions() -> impl Iterator<Item = (u32, i32, bool)> {
    MISSIONS.iter().map(|(mission, id)| {
        let completed = save::int(&format!("MF_MISSION_STRUCT_{mission}/completed"))
            .is_some_and(|value| value != 0);
        (*mission, *id, completed)
    })
}

fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn at_least(name: &str, minimum: i32) -> bool {
    save::int(name).is_some_and(|value| value >= minimum)
}

fn any_leaf(filter: impl Fn(&str) -> bool, wanted: i32) -> bool {
    save::ints(|path| filter(leaf(path))).contains(&wanted)
}

fn rc(name: &str) -> bool {
    save::int(&format!("{name}/RC_FLAGS")).is_some_and(|flags| flags & RC_COMPLETED != 0)
}

fn career_criminal() -> bool {
    at_least("Has_100_Percent_Been_Reached", 1)
}

fn taxi() -> bool {
    at_least("TAXI_STAT0", 1)
        || save::ints(|path| leaf(path).starts_with("TAXI_MISSION_PASSED"))
            .iter()
            .any(|value| *value != 0)
}

fn trafficking() -> bool {
    at_least("TRAFFICKING_iGndRank", TRAFFICKING_TOP_RANK)
        && at_least("TRAFFICKING_SAVED_iAirRank", TRAFFICKING_TOP_RANK)
}

fn disciplines() -> bool {
    let pilot_school = save::ints(|path| {
        path.contains("structPilotSchool_p") && ends_with_segment(path, "eMedal")
    })
    .contains(&GOLD);
    let shooting_range = any_leaf(
        |name| name.starts_with("SRANGE_ROUND") && name.ends_with("_MEDAL"),
        GOLD,
    );
    let sea_race = save::int("iSeaRaceWon").is_some_and(|won| won & SEA_RACES != 0);
    let street_race = save::int("iStreetRaceWon").is_some_and(|won| won & STREET_RACES != 0);
    let off_road = any_leaf(
        |name| name.starts_with("OFFROAD_Race") && name.ends_with("Best"),
        FIRST_PLACE,
    );
    let triathlon = any_leaf(|name| name.starts_with("TRI_RANKS_BestRank_"), FIRST_PLACE);
    pilot_school && shooting_range && sea_race && street_race && off_road && triathlon
}

fn stunt_jumps() -> bool {
    at_least("STUNT_JUMPS_iStuntJumpsCompleted", STUNT_JUMPS)
}

fn director_unlocked(name: &str, wanted: i32) -> bool {
    at_least(DIRECTOR_LAUNCHES, 1)
        && save::int(&format!("DIRECTOR_SAVED_STRUCT/{name}"))
            .is_some_and(|bits| bits & wanted == wanted)
}

fn altruists() -> bool {
    save::int("RE_NUMBER_OF_PEDS_DELIVERED")
        .is_some_and(|delivered| delivered > 0 && delivered != DELIVERED_CULT_DESTROYED)
}

fn stock_profit() -> bool {
    at_least("Profloss", 1)
}

fn bail_bond() -> bool {
    save::int("BAIL_BOND_SAVED_STRUCT/Launcher_Bit_Flags").is_some_and(|flags| {
        (0..BAIL_BOND_MISSIONS).any(|mission| {
            flags & (1 << mission) != 0 && flags & (1 << (mission + BAIL_BOND_MISSIONS)) == 0
        })
    })
}

fn bridges() -> bool {
    let flown: u32 = [
        "BRIDGES_FLOWN_UNDER_FLAGS",
        "BRIDGES_FLOWN_UNDER_FLAGS_2",
        "BRIDGES_FLOWN_UNDER_FLAGS_3",
    ]
    .iter()
    .filter_map(|name| save::int(name))
    .map(i32::count_ones)
    .sum();
    flown >= BRIDGES_AND_KNIFE_FLIGHTS
}

fn stat(natives: &Natives, name: &str) -> Option<i32> {
    let mut value: i32 = 0;
    let found = natives.flag(
        "STAT_GET_INT",
        &[
            u64::from(natives::joaat(name)),
            &mut value as *mut i32 as u64,
            u64::MAX,
        ],
    )?;
    found.then_some(value)
}

fn gold_medals(natives: &Natives) -> bool {
    stat(natives, "num_gold_medals_obtained").is_some_and(|golds| golds >= GOLD_MEDALS)
}

fn sightseer(natives: &Natives) -> bool {
    natives
        .call("GET_MINIMAP_FOW_DISCOVERY_RATIO", &[])
        .is_some_and(|ratio| f32::from_bits(ratio as u32) >= FOG_REVEALED)
}

fn nuclear_waste(natives: &Natives) -> bool {
    NUCLEAR_WASTE.clone().all(|index| {
        natives
            .flag("GET_PACKED_STAT_BOOL_CODE", &[index, 0])
            .unwrap_or(false)
    })
}

fn cash_spent(natives: &Natives) -> bool {
    let spent: i64 = [
        "sp0_money_total_spent",
        "sp1_money_total_spent",
        "sp2_money_total_spent",
    ]
    .iter()
    .filter_map(|name| stat(natives, name))
    .map(i64::from)
    .sum();
    spent >= CASH_SPENT
}

fn current_vehicle(natives: &Natives) -> Option<u64> {
    let ped = natives.int("PLAYER_PED_ID", &[])?;
    let vehicle = natives.int("GET_VEHICLE_PED_IS_IN", &[ped as u32 as u64, 0])?;
    if vehicle <= 0 {
        return None;
    }
    let vehicle = vehicle as u32 as u64;
    (natives.flag("DOES_ENTITY_EXIST", &[vehicle])?
        && natives.flag("IS_VEHICLE_DRIVEABLE", &[vehicle, 0])?)
    .then_some(vehicle)
}

fn missing_upgrades(natives: &Natives, vehicle: u64) -> Option<Vec<String>> {
    if natives.int("GET_NUM_MOD_KITS", &[vehicle])? <= 0
        || natives.int("GET_VEHICLE_MOD_KIT", &[vehicle])? == NO_MOD
    {
        return Some(vec!["a mod kit".to_string()]);
    }
    let mut missing = Vec::new();
    let mut moddable = 0;
    for slot in MOD_SLOTS {
        if natives.int("GET_NUM_VEHICLE_MODS", &[vehicle, slot])? <= 0 {
            continue;
        }
        moddable += 1;
        if natives.int("GET_VEHICLE_MOD", &[vehicle, slot])? == NO_MOD {
            missing.push(format!("slot {slot}"));
        }
    }
    if moddable == 0 {
        missing.push("any moddable part".to_string());
    }
    for (slot, label) in TOGGLE_MODS {
        if !natives.flag("IS_TOGGLE_MOD_ON", &[vehicle, slot])? {
            missing.push(label.to_string());
        }
    }
    if natives.flag("GET_VEHICLE_TYRES_CAN_BURST", &[vehicle])? {
        missing.push("bulletproof tyres".to_string());
    }
    let model = natives.int("GET_ENTITY_MODEL", &[vehicle])? as u32 as u64;
    if !natives.flag("IS_THIS_MODEL_A_BIKE", &[model])?
        && natives.int("GET_VEHICLE_WINDOW_TINT", &[vehicle])? <= 0
    {
        missing.push("window tint".to_string());
    }
    Some(missing)
}

fn fully_modded(natives: &Natives) -> bool {
    let Some(vehicle) = current_vehicle(natives) else {
        return false;
    };
    let Some(missing) = missing_upgrades(natives, vehicle) else {
        return false;
    };
    if missing.is_empty() {
        return true;
    }
    let model = natives
        .int("GET_ENTITY_MODEL", &[vehicle])
        .unwrap_or_default();
    let fresh = CHECKED_VEHICLES
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get_or_insert_with(HashSet::new)
        .insert((model, missing.clone()));
    if fresh {
        info!(
            "Los Santos Customs check on vehicle model {:#x}: missing {}",
            model as u32,
            missing.join(", ")
        );
    }
    false
}
