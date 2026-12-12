//! Named CStats fields, grouped. Generated from a table of stat ids (names
//! from gta-reversed `eStats.h`, caps from `CStats::IsStatCapped`); edit the
//! table, not this file, when a field changes.

#[cfg(feature = "schemas")]
use schemars::JsonSchema;
use serde::Serialize;

use super::blocks::StatsBlock;
use super::doc::{FlagStat, PedKills, Race, RadioListen};

/// Every CStats value. Stat ids are in the field docs.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub body: Body,
    pub skills: Skills,
    pub weapon_skills: WeaponSkills,
    pub respect: Respect,
    pub travel: Travel,
    pub money: Money,
    pub combat: Combat,
    pub crime: Crime,
    pub missions: Missions,
    pub jobs: Jobs,
    pub minigames: Minigames,
    pub stunts: Stunts,
    pub girlfriends: Girlfriends,
    pub territory: Territory,
    pub world: World,
    /// Street, air, dirt-track and stadium race records.
    #[cfg_attr(feature = "schemas", schemars(length(max = 40)))]
    pub races: Vec<Race>,
    /// Kills per ped type (`PedsKilledOfThisType`), all 32 types in order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub kills_by_ped_type: Vec<PedKills>,
    /// Radio listening time per station (`FavoriteRadioStationList`, stored in ms).
    #[cfg_attr(feature = "schemas", schemars(length(max = 14)))]
    pub radio_listen_time: Vec<RadioListen>,
    /// Int stats 302-343. In the Definitive Edition these hold 0/1 progress
    /// flags, so the PC names of ids 320-337 no longer fit; named ones carry
    /// their gta-reversed name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 42)))]
    pub flag_stats: Vec<FlagStat>,
}

/// Body, fitness and gym stats.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Body {
    /// Fat, capped at 1000 by CStats::IncrementStat. Stat 21.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub fat: f64,
    /// Stamina, capped at 1000. Stat 22.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub stamina: f64,
    /// Muscle, capped at 1000. Stat 23.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub muscle: f64,
    /// Max health stat, capped at 1000. Stat 24.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub max_health: f64,
    /// Sex appeal, capped at 1000. Stat 25.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub sex_appeal: f64,
    /// Appearance, capped at 1000. Stat 80.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub appearance: f64,
    /// Lung capacity, capped at 1000. Stat 225.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub lung_capacity: i64,
    /// Luck, capped at 1000. Stat 233.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub luck: i64,
    /// Energy, capped at 1000. Stat 165.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub energy: i64,
    /// Armor stat, capped at 1000. Stat 164.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub armor: i64,
    /// Calories. Stat 245.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub calories: i64,
    /// Body type id. Stat 199.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub body_type: i64,
    /// Gym visits. Stat 198.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub times_visited_gym: i64,
    /// Meals eaten. Stat 200.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub meals_eaten: i64,
    /// Heaviest bench press weight (lb, as the gym shows it). Stat 46.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100_000.0)))]
    pub heaviest_bench_press: f64,
    /// Heaviest dumbbell weight. Stat 47.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100_000.0)))]
    pub heaviest_dumbbells: f64,
    /// Lightest weight. Stat 50.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100_000.0)))]
    pub lightest_weight: f64,
    /// Treadmill distance. Stat 28.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub distance_on_treadmill: f64,
    /// Exercise bike distance. Stat 29.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub distance_on_exercise_bike: f64,
    /// Longest treadmill session. Stat 44.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub longest_treadmill_seconds: i64,
    /// Longest exercise bike session. Stat 45.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub longest_exercise_bike_seconds: i64,
}

/// Vehicle skills and gambling skill.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Skills {
    /// Driving skill, capped at 1000. Stat 160.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub driving: i64,
    /// Flying skill, capped at 1000. Stat 223.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub flying: i64,
    /// Motorbike skill, capped at 1000. Stat 229.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub bike: i64,
    /// Cycling skill, capped at 1000. Stat 230.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub cycling: i64,
    /// Gambling skill (not capped). Stat 81.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub gambling: f64,
}

/// Weapon skills, 0-1000 (hitman at 1000).
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponSkills {
    /// Pistol skill; 1000 is hitman. Stat 69.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub pistol: f64,
    /// Silenced pistol skill. Stat 70.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub silenced_pistol: f64,
    /// Desert Eagle skill. Stat 71.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub desert_eagle: f64,
    /// Shotgun skill. Stat 72.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub shotgun: f64,
    /// Sawn-off shotgun skill. Stat 73.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub sawn_off_shotgun: f64,
    /// Combat shotgun skill. Stat 74.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub combat_shotgun: f64,
    /// Micro SMG / Tec-9 skill. Stat 75.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub machine_pistol: f64,
    /// SMG skill. Stat 76.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub smg: f64,
    /// AK-47 skill. Stat 77.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub ak47: f64,
    /// M4 skill. Stat 78.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub m4: f64,
    /// Rifle skill. Stat 79.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub rifle: f64,
}

/// Respect stats.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Respect {
    /// Total respect (not capped). Stat 64.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub total: f64,
    /// Girlfriend respect, capped at 1000. Stat 65.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub girlfriend: f64,
    /// Clothes respect, capped at 1000. Stat 66.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub clothes: f64,
    /// Fitness respect, capped at 1000. Stat 67.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub fitness: f64,
    /// Respect from missions and gang activity. Stat 68.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub missions: f64,
    /// Mission respect points earned. Stat 224.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub mission_progress: i64,
    /// Mission respect points available. Stat 228.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub mission_progress_total: i64,
}

/// Distances (metres) and vehicle times.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Travel {
    /// Distance on foot. Stat 3.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub on_foot: f64,
    /// Distance by car. Stat 4.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub by_car: f64,
    /// Distance by motorbike. Stat 5.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub by_motorbike: f64,
    /// Distance by boat. Stat 6.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub by_boat: f64,
    /// Distance by golf cart. Stat 7.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub by_golf_cart: f64,
    /// Distance by helicopter. Stat 8.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub by_helicopter: f64,
    /// Distance by plane. Stat 9.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub by_plane: f64,
    /// Distance swimming. Stat 26.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub swimming: f64,
    /// Distance by bicycle. Stat 27.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub by_bicycle: f64,
    /// Longest wheelie distance. Stat 10.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub longest_wheelie_distance: f64,
    /// Longest stoppie distance. Stat 11.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub longest_stoppie_distance: f64,
    /// Longest distance on two wheels. Stat 12.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub longest_two_wheels_distance: f64,
    /// Longest wheelie time. Stat 17.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub longest_wheelie_seconds: i64,
    /// Longest stoppie time. Stat 18.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub longest_stoppie_seconds: i64,
    /// Longest time on two wheels. Stat 19.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub longest_two_wheels_seconds: i64,
    /// Flight time (stored in milliseconds). Stat 169.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub flight_seconds: i64,
    /// Jetpack time (stored in milliseconds). Stat 173.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub jetpack_seconds: i64,
    /// Time spent underwater. Stat 63.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub underwater_seconds: i64,
}

/// Money spent and earned, whole dollars.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Money {
    /// Spent on weapons. Stat 13.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub weapons: i64,
    /// Spent on clothes. Stat 14.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub fashion: i64,
    /// Spent on property. Stat 15.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub property: i64,
    /// Spent on repairs and resprays. Stat 16.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub auto_repair_and_painting: i64,
    /// Spent on food. Stat 20.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub food: i64,
    /// Spent on tattoos. Stat 30.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub tattoos: i64,
    /// Spent at barbers. Stat 31.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub hairdressing: i64,
    /// Spent on girlfriends. Stat 32.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub girlfriends: i64,
    /// Spent on prostitutes. Stat 33.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub prostitutes: i64,
    /// Spent on furniture. Stat 34.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub furniture: i64,
    /// Spent gambling. Stat 35.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub spent_gambling: i64,
    /// Made from pimping. Stat 36.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub made_from_pimping: i64,
    /// Won gambling. Stat 37.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub won_gambling: i64,
    /// Biggest gambling win. Stat 38.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub biggest_gambling_win: i64,
    /// Biggest gambling loss. Stat 39.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub biggest_gambling_loss: i64,
    /// Largest burglary haul. Stat 40.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub largest_burglary_swag: i64,
    /// Made from burglary. Stat 41.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub made_from_burglary: i64,
    /// Spent building property. Stat 42.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub spent_building_property: i64,
    /// Wage bill. Stat 53.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub wage_bill: i64,
    /// Spent at strip clubs. Stat 54.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub strip_clubs: i64,
    /// Spent on car mods. Stat 55.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub car_modification: i64,
    /// Spent on drugs. Stat 61.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub drugs: i64,
    /// Total shopping spend. Stat 62.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 1_000_000_000_000_i64))
    )]
    pub total_shopping: i64,
    /// Cost of property damaged. Stat 125.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub property_damaged: i64,
    /// Taxi fares earned. Stat 149.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub made_in_taxi: i64,
    /// Trucking earnings. Stat 162.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub made_in_truck: i64,
    /// Quarry earnings. Stat 201.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub made_in_quarry: i64,
}

/// Kills, destruction and shooting.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Combat {
    /// People killed by others. Stat 120.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub people_wasted_by_others: i64,
    /// People the player killed. Stat 121.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub people_wasted: i64,
    /// Road vehicles destroyed. Stat 122.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub road_vehicles_destroyed: i64,
    /// Boats destroyed. Stat 123.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub boats_destroyed: i64,
    /// Planes and helicopters destroyed. Stat 124.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub aircraft_destroyed: i64,
    /// Bullets fired. Stat 126.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub bullets_fired: i64,
    /// Kilograms of explosives used. Stat 127.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub explosives_used_kg: i64,
    /// Bullets that hit. Stat 128.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub bullets_hit: i64,
    /// Tires popped with gunfire. Stat 129.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub tires_popped: i64,
    /// Headshots. Stat 130.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub headshots: i64,
    /// Total legitimate kills. Stat 177.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub legitimate_kills: i64,
    /// Kills since the last checkpoint (folded into legitimate kills on save). Stat 176.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub kills_since_last_checkpoint: i64,
    /// Recruited gang members killed. Stat 163.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub recruited_gang_members_killed: i64,
    /// Enemy gang members killed. Stat 239.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub enemy_gang_members_killed: i64,
    /// Friendly gang members killed. Stat 240.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub friendly_gang_members_killed: i64,
    /// Fires started. Stat 216.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub fires_started: i64,
    /// Times drowned. Stat 170.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub times_drowned: i64,
}

/// Police, wanted level and cheats.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Crime {
    /// Wanted stars attained. Stat 131.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub wanted_stars_attained: i64,
    /// Wanted stars evaded. Stat 132.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub wanted_stars_evaded: i64,
    /// Times busted. Stat 133.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub times_busted: i64,
    /// Hospital visits (times wasted). Stat 135.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub hospital_visits: i64,
    /// Police bribes collected. Stat 182.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub police_bribes: i64,
    /// Cars stolen. Stat 183.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub cars_stolen: i64,
    /// Vehicle resprays. Stat 138.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub vehicle_resprays: i64,
    /// Cheat codes entered. Stat 137.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub times_cheated: i64,
    /// Longest chase with five or more stars. Stat 51.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub longest_five_star_chase_seconds: i64,
    /// Last chase with five or more stars. Stat 52.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub last_five_star_chase_seconds: i64,
}

/// Mission and rampage counters.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Missions {
    /// Mission attempts. Stat 146.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub attempts: i64,
    /// Missions passed. Stat 147.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub passed: i64,
    /// Missions in the game. Stat 148.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub total: i64,
    /// Rampages attempted. Stat 167.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub rampages_attempted: i64,
    /// Rampages passed. Stat 168.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub rampages_passed: i64,
    /// Assassinations. Stat 155.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub assassinations: i64,
    /// Longest mission. Stat 58.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub longest_mission_seconds: i64,
    /// Quickest mission. Stat 59.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub quickest_mission_seconds: i64,
    /// Average mission time. Stat 60.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub average_mission_seconds: i64,
    /// Time spent shopping. Stat 56.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub shopping_seconds: i64,
    /// Time spent gambling. Stat 57.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub gambling_seconds: i64,
}

/// Vehicle sub-missions, side jobs and businesses.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Jobs {
    /// Taxi passengers dropped off. Stat 150.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub passengers_dropped_off: i64,
    /// People saved as paramedic. Stat 151.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub people_saved_in_ambulance: i64,
    /// Criminals killed on vigilante. Stat 152.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub criminals_killed_on_vigilante: i64,
    /// Fires extinguished. Stat 153.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub fires_extinguished: i64,
    /// Courier packages delivered. Stat 154.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub packages_delivered: i64,
    /// Highest vigilante level (12 completes it). Stat 157.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub highest_vigilante_level: i64,
    /// Highest paramedic level (12 completes it). Stat 158.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub highest_paramedic_level: i64,
    /// Highest firefighter level (12 completes it). Stat 159.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub highest_firefighter_level: i64,
    /// Trucking missions passed. Stat 161.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub truck_missions_passed: i64,
    /// Girls pimped. Stat 171.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub girls_pimped: i64,
    /// Pimping level (10 completes it). Stat 210.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub pimping_level: i64,
    /// Most cars parked in valet parking. Stat 175.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub most_cars_parked_valet: i64,
    /// Time to complete the quarry missions. Stat 202.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub quarry_seconds: i64,
    /// Ammu-Nation challenge levels (3 rounds of 4). Stat 174.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 12)))]
    pub shooting_range_levels_passed: i64,
    /// Vehicles exported. Stat 213.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub vehicles_exported: i64,
    /// Vehicles imported. Stat 214.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub vehicles_imported: i64,
    /// Houses burgled. Stat 191.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub houses_burgled: i64,
    /// Safes cracked. Stat 192.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub safes_cracked: i64,
    /// Burglar status. Stat 193.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub burglar_status: i64,
    /// Stolen items sold. Stat 194.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub stolen_items_sold: i64,
    /// Drugs sold. Stat 217.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub drugs_sold: i64,
    /// Drugs bought. Stat 218.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub drugs_bought: i64,
}

/// Minigames, rampages and two-player records.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Minigames {
    /// Last dance score. Stat 156.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub last_dance_score: i64,
    /// Eight balls potted in pool. Stat 195.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub pool_eight_balls: i64,
    /// Pool wins. Stat 196.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub pool_wins: i64,
    /// Pool losses. Stat 197.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub pool_losses: i64,
    /// Highest basketball score. Stat 215.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub highest_basketball_score: i64,
    /// Furthest basketball hoop. Stat 2.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1.0e12)))]
    pub furthest_hoop: f64,
    /// Kickstart best score. Stat 211.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub kickstart_best_score: i64,
    /// Blood Bowl kills. Stat 178.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub bloodring_kills: i64,
    /// Time in the Blood Bowl. Stat 179.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub bloodring_seconds: i64,
    /// Keepie-uppy best. Stat 251.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub keepie_uppy_best: i64,
    /// Furniture purchased. Stat 203.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub furniture_purchased: i64,
    /// Favourite console game id. Stat 204.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub favorite_console_game: i64,
    /// Best civilian peds killed on a rampage. Stat 205.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub rampage_civilians_killed: i64,
    /// Best police peds killed on a rampage. Stat 206.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub rampage_police_killed: i64,
    /// Best civilian vehicles destroyed on a rampage. Stat 207.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub rampage_civilian_vehicles: i64,
    /// Best police vehicles destroyed on a rampage. Stat 208.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub rampage_police_vehicles: i64,
    /// Best tanks destroyed on a rampage. Stat 209.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub rampage_tanks: i64,
    /// Two-player rampage best. Stat 246.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub two_player_rampage_seconds: i64,
    /// Two-player car rampage best. Stat 247.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub two_player_car_rampage_seconds: i64,
    /// Two-player on-foot rampage best. Stat 248.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub two_player_on_foot_rampage_seconds: i64,
    /// Two-player chopper rampage best. Stat 249.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub two_player_chopper_rampage_seconds: i64,
    /// Two-player bike rampage best. Stat 250.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub two_player_bike_rampage_seconds: i64,
}

/// Insane stunts and unique stunt jumps.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stunts {
    /// Longest insane stunt jump. Stat 139.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub max_insane_jump_distance: i64,
    /// Highest insane stunt jump. Stat 140.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub max_insane_jump_height: i64,
    /// Most flips in an insane stunt. Stat 141.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub max_insane_jump_flips: i64,
    /// Most rotation in an insane stunt (degrees). Stat 142.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub max_insane_jump_rotation: i64,
    /// Best insane stunt: 1 single, 2 double, 3 triple, 4 quadruple. Stat 143.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub best_insane_stunt: i64,
    /// Unique stunt jumps found (70). Stat 144.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 70)))]
    pub unique_jumps_found: i64,
    /// Unique stunt jumps completed (70). Stat 145.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 70)))]
    pub unique_jumps_done: i64,
}

/// Girlfriend progress and dating.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Girlfriends {
    /// Denise progress, 0-100. Stat 252.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub progress_denise: i64,
    /// Michelle progress. Stat 253.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub progress_michelle: i64,
    /// Helena progress. Stat 254.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub progress_helena: i64,
    /// Barbara progress. Stat 255.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub progress_barbara: i64,
    /// Katie progress. Stat 256.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub progress_katie: i64,
    /// Millie progress. Stat 257.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub progress_millie: i64,
    /// Current girlfriends. Stat 184.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub current_girlfriends: i64,
    /// Girls dated. Stat 186.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub girls_dated: i64,
    /// Disastrous dates. Stat 185.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub disastrous_dates: i64,
    /// Times scored with a girl. Stat 187.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub times_scored: i64,
    /// Successful dates. Stat 188.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub successful_dates: i64,
    /// Girls dumped. Stat 189.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub girls_dumped: i64,
    /// Prostitutes visited. Stat 190.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub prostitutes_visited: i64,
}

/// Gang territory counters.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Territory {
    /// Territories taken over. Stat 234.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub taken_over: i64,
    /// Territories lost. Stat 235.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub lost: i64,
    /// Territories held now. Stat 236.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 380)))]
    pub held: i64,
    /// Most territories held. Stat 237.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 380)))]
    pub highest_held: i64,
    /// Gang members recruited. Stat 238.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub gang_members_recruited: i64,
}

/// Other counters.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// In-game days passed. Stat 134.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub days_passed: i64,
    /// Safehouse visits. Stat 136.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub safehouse_visits: i64,
    /// Photographs taken. Stat 166.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub photographs_taken: i64,
    /// No-more-hurricanes flag. Stat 180.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub no_more_hurricanes: i64,
    /// Game gore rating. Stat 226.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub gore_rating: i64,
    /// Game sex rating. Stat 227.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub sex_rating: i64,
}

impl Stats {
    pub fn read(
        s: &StatsBlock,
        races: Vec<Race>,
        kills_by_ped_type: Vec<PedKills>,
        radio_listen_time: Vec<RadioListen>,
        flag_stats: Vec<FlagStat>,
    ) -> Self {
        Self {
            body: Body {
                fat: s.float(21),
                stamina: s.float(22),
                muscle: s.float(23),
                max_health: s.float(24),
                sex_appeal: s.float(25),
                appearance: s.float(80),
                lung_capacity: s.int(225),
                luck: s.int(233),
                energy: s.int(165),
                armor: s.int(164),
                calories: s.int(245),
                body_type: s.int(199),
                times_visited_gym: s.int(198),
                meals_eaten: s.int(200),
                heaviest_bench_press: s.float(46),
                heaviest_dumbbells: s.float(47),
                lightest_weight: s.float(50),
                distance_on_treadmill: s.float(28),
                distance_on_exercise_bike: s.float(29),
                longest_treadmill_seconds: s.rounded(44),
                longest_exercise_bike_seconds: s.rounded(45),
            },
            skills: Skills {
                driving: s.int(160),
                flying: s.int(223),
                bike: s.int(229),
                cycling: s.int(230),
                gambling: s.float(81),
            },
            weapon_skills: WeaponSkills {
                pistol: s.float(69),
                silenced_pistol: s.float(70),
                desert_eagle: s.float(71),
                shotgun: s.float(72),
                sawn_off_shotgun: s.float(73),
                combat_shotgun: s.float(74),
                machine_pistol: s.float(75),
                smg: s.float(76),
                ak47: s.float(77),
                m4: s.float(78),
                rifle: s.float(79),
            },
            respect: Respect {
                total: s.float(64),
                girlfriend: s.float(65),
                clothes: s.float(66),
                fitness: s.float(67),
                missions: s.float(68),
                mission_progress: s.int(224),
                mission_progress_total: s.int(228),
            },
            travel: Travel {
                on_foot: s.float(3),
                by_car: s.float(4),
                by_motorbike: s.float(5),
                by_boat: s.float(6),
                by_golf_cart: s.float(7),
                by_helicopter: s.float(8),
                by_plane: s.float(9),
                swimming: s.float(26),
                by_bicycle: s.float(27),
                longest_wheelie_distance: s.float(10),
                longest_stoppie_distance: s.float(11),
                longest_two_wheels_distance: s.float(12),
                longest_wheelie_seconds: s.rounded(17),
                longest_stoppie_seconds: s.rounded(18),
                longest_two_wheels_seconds: s.rounded(19),
                flight_seconds: s.millis_as_seconds(169),
                jetpack_seconds: s.millis_as_seconds(173),
                underwater_seconds: s.rounded(63),
            },
            money: Money {
                weapons: s.rounded(13),
                fashion: s.rounded(14),
                property: s.rounded(15),
                auto_repair_and_painting: s.rounded(16),
                food: s.rounded(20),
                tattoos: s.rounded(30),
                hairdressing: s.rounded(31),
                girlfriends: s.rounded(32),
                prostitutes: s.rounded(33),
                furniture: s.rounded(34),
                spent_gambling: s.rounded(35),
                made_from_pimping: s.rounded(36),
                won_gambling: s.rounded(37),
                biggest_gambling_win: s.rounded(38),
                biggest_gambling_loss: s.rounded(39),
                largest_burglary_swag: s.rounded(40),
                made_from_burglary: s.rounded(41),
                spent_building_property: s.rounded(42),
                wage_bill: s.rounded(53),
                strip_clubs: s.rounded(54),
                car_modification: s.rounded(55),
                drugs: s.rounded(61),
                total_shopping: s.rounded(62),
                property_damaged: s.int(125),
                made_in_taxi: s.int(149),
                made_in_truck: s.int(162),
                made_in_quarry: s.int(201),
            },
            combat: Combat {
                people_wasted_by_others: s.int(120),
                people_wasted: s.int(121),
                road_vehicles_destroyed: s.int(122),
                boats_destroyed: s.int(123),
                aircraft_destroyed: s.int(124),
                bullets_fired: s.int(126),
                explosives_used_kg: s.int(127),
                bullets_hit: s.int(128),
                tires_popped: s.int(129),
                headshots: s.int(130),
                legitimate_kills: s.int(177),
                kills_since_last_checkpoint: s.int(176),
                recruited_gang_members_killed: s.int(163),
                enemy_gang_members_killed: s.int(239),
                friendly_gang_members_killed: s.int(240),
                fires_started: s.int(216),
                times_drowned: s.int(170),
            },
            crime: Crime {
                wanted_stars_attained: s.int(131),
                wanted_stars_evaded: s.int(132),
                times_busted: s.int(133),
                hospital_visits: s.int(135),
                police_bribes: s.int(182),
                cars_stolen: s.int(183),
                vehicle_resprays: s.int(138),
                times_cheated: s.int(137),
                longest_five_star_chase_seconds: s.rounded(51),
                last_five_star_chase_seconds: s.rounded(52),
            },
            missions: Missions {
                attempts: s.int(146),
                passed: s.int(147),
                total: s.int(148),
                rampages_attempted: s.int(167),
                rampages_passed: s.int(168),
                assassinations: s.int(155),
                longest_mission_seconds: s.rounded(58),
                quickest_mission_seconds: s.rounded(59),
                average_mission_seconds: s.rounded(60),
                shopping_seconds: s.rounded(56),
                gambling_seconds: s.rounded(57),
            },
            jobs: Jobs {
                passengers_dropped_off: s.int(150),
                people_saved_in_ambulance: s.int(151),
                criminals_killed_on_vigilante: s.int(152),
                fires_extinguished: s.int(153),
                packages_delivered: s.int(154),
                highest_vigilante_level: s.int(157),
                highest_paramedic_level: s.int(158),
                highest_firefighter_level: s.int(159),
                truck_missions_passed: s.int(161),
                girls_pimped: s.int(171),
                pimping_level: s.int(210),
                most_cars_parked_valet: s.int(175),
                quarry_seconds: s.int(202),
                shooting_range_levels_passed: s.int(174),
                vehicles_exported: s.int(213),
                vehicles_imported: s.int(214),
                houses_burgled: s.int(191),
                safes_cracked: s.int(192),
                burglar_status: s.int(193),
                stolen_items_sold: s.int(194),
                drugs_sold: s.int(217),
                drugs_bought: s.int(218),
            },
            minigames: Minigames {
                last_dance_score: s.int(156),
                pool_eight_balls: s.int(195),
                pool_wins: s.int(196),
                pool_losses: s.int(197),
                highest_basketball_score: s.int(215),
                furthest_hoop: s.float(2),
                kickstart_best_score: s.int(211),
                bloodring_kills: s.int(178),
                bloodring_seconds: s.int(179),
                keepie_uppy_best: s.int(251),
                furniture_purchased: s.int(203),
                favorite_console_game: s.int(204),
                rampage_civilians_killed: s.int(205),
                rampage_police_killed: s.int(206),
                rampage_civilian_vehicles: s.int(207),
                rampage_police_vehicles: s.int(208),
                rampage_tanks: s.int(209),
                two_player_rampage_seconds: s.int(246),
                two_player_car_rampage_seconds: s.int(247),
                two_player_on_foot_rampage_seconds: s.int(248),
                two_player_chopper_rampage_seconds: s.int(249),
                two_player_bike_rampage_seconds: s.int(250),
            },
            stunts: Stunts {
                max_insane_jump_distance: s.int(139),
                max_insane_jump_height: s.int(140),
                max_insane_jump_flips: s.int(141),
                max_insane_jump_rotation: s.int(142),
                best_insane_stunt: s.int(143),
                unique_jumps_found: s.int(144),
                unique_jumps_done: s.int(145),
            },
            girlfriends: Girlfriends {
                progress_denise: s.int(252),
                progress_michelle: s.int(253),
                progress_helena: s.int(254),
                progress_barbara: s.int(255),
                progress_katie: s.int(256),
                progress_millie: s.int(257),
                current_girlfriends: s.int(184),
                girls_dated: s.int(186),
                disastrous_dates: s.int(185),
                times_scored: s.int(187),
                successful_dates: s.int(188),
                girls_dumped: s.int(189),
                prostitutes_visited: s.int(190),
            },
            territory: Territory {
                taken_over: s.int(234),
                lost: s.int(235),
                held: s.int(236),
                highest_held: s.int(237),
                gang_members_recruited: s.int(238),
            },
            world: World {
                days_passed: s.int(134),
                safehouse_visits: s.int(136),
                photographs_taken: s.int(166),
                no_more_hurricanes: s.int(180),
                gore_rating: s.int(226),
                sex_rating: s.int(227),
            },
            races,
            kills_by_ped_type,
            radio_listen_time,
            flag_stats,
        }
    }
}
