//! One save folder: `info.sii` (the load menu's summary) and `game.sii` (the economy).

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use super::profile::{Mod, split_mod};
use super::{MAX_FILE_BYTES, SlotFiles, percent, round, tables};
use crate::SaveFile;
use crate::formats::scs_sii::{self, Decoded, Document, Encoding, Unit, Value};

const MAX_LIST: usize = 50_000;
const MAX_DEPENDENCIES: usize = 4096;
const MAX_DEPENDENCY_SETS: usize = 256;
/// Parts, wheels and add-ons a truck or trailer may carry.
const MAX_PARTS: usize = 1024;
/// Entries a profit log keeps (up to 26 in the corpus); generous.
const MAX_PROFIT_ENTRIES: usize = 1024;
/// The classes of `game.sii` this reader looks at; job offers, economy events, cargo models and
/// route data are walked over without being stored.
const GAME_CLASSES: &[&str] = &[
    "economy",
    "bank",
    "bank_loan",
    "player",
    "garage",
    "vehicle",
    "vehicle_accessory",
    "vehicle_addon_accessory",
    "vehicle_wheel_accessory",
    "vehicle_paint_job_accessory",
    "vehicle_drv_plate_accessory",
    "trailer",
    "trailer_def",
    "trailer_utilization_log",
    "profit_log",
    "profit_log_entry",
    "driver_ai",
    "driver_player",
    "company",
    "bus_stop",
    "delivery_log",
    "delivery_log_entry",
    "ferry_log",
    "ferry_log_entry",
    "police_offence_log",
    "police_offence_log_entry",
    "game_progress",
    "transport_data",
    "player_job",
    "bus_job_log",
    "bus_job_log_entry",
];

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Save {
    /// The save folder's name (`1`, `autosave`, `autosave_drive_3`, `multiplayer_backup`).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub slot: String,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["manual", "autosave", "autosave_drive", "autosave_job", "multiplayer_backup", "quicksave", "other"])))]
    pub kind: &'static str,
    /// The profile's newest save: the one with the lists in `detail`.
    pub latest: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<SaveInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<GameState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Detail>,
}

/// `info.sii`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveInfo {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// The name the player gave the save; autosaves have none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub name: Option<String>,
    /// `file_time`: when the game wrote the save, Unix seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295i64)))]
    pub saved_at: Option<i64>,
    /// Save format version (62 to 105 in the corpus; 105 is game 1.62).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub format_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub info_version: Option<u32>,
    /// `time`: the in-game clock, minutes since the career began.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_game_minute: Option<u32>,
    /// `info_players_experience`: truck and coach XP together, as the load menu shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub experience: Option<u64>,
    /// `info_money_account`, the same as `game.money`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1_000_000_000_000i64, max = 1_000_000_000_000i64)))]
    pub money: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visited_cities: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlocked_dealers: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlocked_recruitments: Option<u32>,
    /// `info_explored_ratio`: share of the road network driven.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub explored_percent: Option<f64>,
    /// DLC and mods the save needs (`dependencies[]`), kept once per profile in
    /// `dependencySets`; this is the index of this save's set.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub dependency_set: Option<u32>,
    #[serde(skip)]
    pub dependencies: Vec<Dependency>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub dlc_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub mod_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    /// `dlc` (owned map or truck DLC), `rdlc` (a DLC given away, such as Rocket League), `mod`.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["dlc", "rdlc", "mod", "other"])))]
    pub kind: &'static str,
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub name: Option<String>,
}

/// How `game.sii` was stored.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileFormat {
    /// `ScsC` (AES-256-CBC and zlib), how the game writes saves. Save editors usually write
    /// plain text instead.
    pub encrypted: bool,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["binary", "text"])))]
    pub encoding: &'static str,
    /// BSII format version, 1 to 3.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 3)))]
    pub binary_version: Option<u32>,
    /// PKCS#7 padding well formed after decryption (always true when not encrypted).
    pub padding_valid: bool,
    /// Inflated size equals the size in the `ScsC` header (always true when not encrypted).
    pub size_matches: bool,
}

/// `game.sii`: the economy's state and counters.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameState {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    pub format: FileFormat,
    /// `bank.money_account`. Sanity bound: one trillion either way. A full fleet (every garage
    /// large, five hired trucks each) earning all day for 10,000 hours of play stays far below.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1_000_000_000_000i64, max = 1_000_000_000_000i64)))]
    pub money: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bank: Option<Bank>,
    /// Truck XP (`experience_points`).
    pub experience: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 631_628)))]
    pub level: u32,
    /// XP earned into the current level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6800)))]
    pub level_progress_xp: u32,
    pub skills: Skills,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coach: Option<CoachCareer>,
    /// The headquarters' city token.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub hq_city: Option<String>,
    /// `game_time`: the in-game clock, minutes since the career began.
    pub in_game_minute: u32,
    /// `game_time` / 1440.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_982_616)))]
    pub game_day: u32,
    /// Real time played, from `total_real_time` (older saves) or `total_real_times_by_mode[]`.
    pub real_time_seconds: u64,
    /// Kilometres driven, from `total_distance` (older saves) or `total_distances_by_mode[]`.
    pub distance_km: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by_mode: Option<ByMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fuel_litres: Option<u32>,
    /// Money spent on fuel.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fuel_cost: Option<i64>,
    pub counters: Counters,
    pub streaks: Streaks,
    pub map: MapProgress,
    pub fleet: Fleet,
    pub deliveries: Deliveries,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transport_progress: Option<TransportProgress>,
    pub fines: Fines,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<PlayerState>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bank {
    /// The most the bank lends (`loan_limit`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loan_limit: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub loans: u32,
    /// Sum of what is still owed on the loans.
    pub loan_balance: i64,
    pub overdraft: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overdraft_warnings: Option<u32>,
}

/// Truck skills: each 0 to 6 (`max_rank` in `def/skill_data.sii`); ADR is a set of six classes.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Skills {
    /// ADR classes as a bit set, one bit per class.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 63)))]
    pub adr: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub adr_classes: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub long_distance: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub high_value_cargo: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub fragile_cargo: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub just_in_time: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub ecodriving: u32,
    /// Skill points spent: one per ADR class and per skill rank. The game gives one per level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 36)))]
    pub points_spent: u32,
}

/// The coach career (Coaches update): its own XP, skills (0 to 3 each) and totals. Older saves
/// only have the totals.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CoachCareer {
    pub experience: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 631_628)))]
    pub level: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skills: Option<CoachSkills>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance_km: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_jobs: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancelled_jobs: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passengers: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stops: Option<u32>,
    /// `bus_game_time`, in-game minutes, here in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_game_time_seconds: Option<u64>,
    /// `bus_playing_time`, real minutes, here in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub real_time_seconds: Option<u64>,
}

/// In game: Longer Duties, Demanding Timetables, Premium Service, Cushioned Journey, Passenger
/// Favourite and Ecodriving.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CoachSkills {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub long_duty: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub tight_schedule: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub satisfaction_decrease: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub low_acceleration: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub satisfaction_increase: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub ecodriving: u32,
}

/// `total_*_by_mode[]`: truck, coach, then the third mode (the save's vehicle modes are truck,
/// bus and car). Durations in seconds.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ByMode {
    pub truck_distance_km: u32,
    pub coach_distance_km: u32,
    pub car_distance_km: u32,
    pub truck_real_time_seconds: u64,
    pub coach_real_time_seconds: u64,
    pub car_real_time_seconds: u64,
    pub truck_in_game_time_seconds: u64,
    pub coach_in_game_time_seconds: u64,
    pub car_in_game_time_seconds: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Counters {
    pub service_visits: u32,
    pub gas_station_visits: u32,
    pub emergency_calls: u32,
    pub ai_crashes: u32,
    pub truck_color_changes: u32,
    pub red_light_fines: u32,
    pub cancelled_jobs: u32,
    pub screenshots: u32,
    pub trucks_bought_online: u32,
    /// Deliveries in a row without cargo damage.
    pub undamaged_cargo_streak: u32,
}

/// Distance records in km: the current run and the best (`*_counter`, `*_max`).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Streaks {
    pub clean_km: u32,
    pub clean_best_km: u32,
    pub no_cargo_damage_km: u32,
    pub no_cargo_damage_best_km: u32,
    pub no_violation_km: u32,
    pub no_violation_best_km: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapProgress {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50_000)))]
    pub visited_cities: u32,
    /// Sum of `visited_cities_count[]`.
    pub city_visits: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50_000)))]
    pub unlocked_dealers: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50_000)))]
    pub unlocked_recruitments: u32,
    /// `discovered_items[]`: map road items driven over.
    pub discovered_road_items: u32,
    /// Viewpoints found (`discovered_cutscene_items_states[]` 1 or 2).
    pub viewpoints_found: u32,
    /// Viewpoints watched (state 2), what Career Progress counts.
    pub viewpoints_watched: u32,
    /// Depots discovered (`company.discovered`) out of `companies`.
    pub companies_discovered: u32,
    pub companies: u32,
    pub bus_stops_discovered: u32,
    pub bus_stops: u32,
    /// Garage units, owned or not: one per city with a garage.
    pub garage_cities: u32,
    /// Ferry and train connections used (`ferry_log` entries) and the trips over them.
    pub ferry_connections: u32,
    pub ferry_trips: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Fleet {
    pub tiny_garages: u32,
    pub small_garages: u32,
    pub large_garages: u32,
    /// Owned garages with a status this reader does not know.
    pub other_garages: u32,
    pub truck_slots: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50_000)))]
    pub trucks: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50_000)))]
    pub trailers: u32,
    /// Hired drivers (`driver_ai` among the player's drivers).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50_000)))]
    pub hired_drivers: u32,
    /// Coaches owned (Coaches update).
    pub coaches: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Deliveries {
    /// Jobs finished, as the delivery log counts them (`cached_jobs_count`).
    pub total: u32,
    /// Entries the log keeps (free roaming included).
    pub log_entries: u32,
    pub quick_jobs: u32,
    pub freight_market: u32,
    pub external_contracts: u32,
    pub special_transport: u32,
    pub free_roam: u32,
    /// Sums over the cargo-carrying log entries.
    pub log_income: i64,
    pub log_xp: i64,
    pub log_distance_km: i64,
    /// `transported_cargo_types[]`.
    pub cargo_types: u32,
}

/// `game_progress`: the totals the game keeps for achievements.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TransportProgress {
    pub all: TransportTotals,
    pub undamaged: TransportTotals,
    pub clean: TransportTotals,
    /// `owned_trucks[]`: truck models ever owned.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub owned_truck_models: Vec<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TransportTotals {
    pub distance_km: u32,
    /// `time`, in-game minutes, here in seconds.
    pub in_game_time_seconds: u64,
    pub money: i64,
    /// Sum of `count_per_adr[]`.
    pub count: u64,
    /// Depots delivered to (`docks[]`).
    pub docks: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Fines {
    pub count: u64,
    pub amount: i64,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub by_kind: Vec<FineKind>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FineKind {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["crash", "avoid_sleeping", "wrong_way", "speeding_camera", "no_lights", "red_signal", "speeding", "avoid_weighing", "illegal_trailer", "avoid_inspection", "illegal_border_crossing", "hard_shoulder_violation", "damaged_vehicle_usage", "generic", "unknown"])))]
    pub kind: &'static str,
    pub count: u64,
    pub amount: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    /// Minutes driven since the last sleep, here in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driving_time_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since_break_seconds: Option<u64>,
    /// Kilometres driven without a job (`free_roam_distance`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_roam_km: Option<u32>,
    /// `discovary_distance` (sic): kilometres of newly discovered road.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discovery_km: Option<f64>,
    pub on_job: bool,
}

/// The lists, for the newest save only.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub visited_cities: Vec<CityVisits>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub unlocked_dealers: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub unlocked_recruitments: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub cargo_types: Vec<String>,
    /// Owned garages.
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub garages: Vec<Garage>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub trucks: Vec<Truck>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub trailers: Vec<Trailer>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub drivers: Vec<Driver>,
    /// The delivery log, oldest first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub deliveries: Vec<Delivery>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub ferries: Vec<Ferry>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub offences: Vec<Offence>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub loans: Vec<Loan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_job: Option<Job>,
    /// Depots delivered to, as `game_progress` tracks them for achievements (`docks[]` and
    /// `count_per_dock[]` of the all, undamaged and clean totals). `count_per_dock` was 1 for
    /// every corpus entry, so read it as "delivered here", not a lifetime count.
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub delivered_depots: Vec<DepotDeliveries>,
    /// Depots found on the map (`company.discovered`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub discovered_depots: Vec<Depot>,
    /// Bus stops found on the map (`bus_stop.discovered`), as `city` or `city.stop`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 50_000)))]
    pub discovered_bus_stops: Vec<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Depot {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub company: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub city: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DepotDeliveries {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub company: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub city: Option<String>,
    /// `count_per_dock` of the all-deliveries total.
    pub count: u32,
    /// The same depot's count in the undamaged total (no cargo damage).
    pub undamaged: u32,
    /// The same depot's count in the clean total (no damage, no fines).
    pub clean: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CityVisits {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub city: String,
    pub visits: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Garage {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub city: String,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["tiny", "small", "large", "unknown"])))]
    pub size: &'static str,
    pub status: u32,
    pub slots: u32,
    pub trucks: u32,
    pub drivers: u32,
    pub trailers: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub productivity: Option<f64>,
}

/// A profit log (`profit_log`): totals over the entries it keeps, and the entries.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Earnings {
    pub revenue: i64,
    pub wages: i64,
    pub maintenance: i64,
    pub fuel: i64,
    pub distance_km: i64,
    /// Cargoes delivered over those entries.
    pub cargoes: i64,
    /// `stats_data[]` in file order (oldest first; the newest is today). An entry is a job or a
    /// stretch of driving, stamped with its in-game day, so a day can have several.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub entries: Vec<ProfitEntry>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProfitEntry {
    /// `timestamp_day`: in-game day number.
    pub day: u32,
    pub revenue: i64,
    pub wages: i64,
    pub maintenance: i64,
    pub fuel: i64,
    pub distance_km: u32,
    /// `distance_on_job`: the distance was driven on jobs.
    pub on_job: bool,
    pub cargoes: u32,
    /// The job's cargo and route, when the entry is a job.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub cargo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub source_company: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub source_city: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub target_company: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub target_city: Option<String>,
}

/// How a truck or owned trailer is built: one id per part, the file name of the part's
/// definition (`/def/vehicle/truck/<model>/engine/d13k500.sii` gives `d13k500`). The ids are the
/// game's own; many engine ids carry the power (`d13k500`: 500 hp).
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VehicleConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub engine: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub transmission: Option<String>,
    /// Axle layout for trucks (`6x2`), the frame for trailers.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub chassis: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub cabin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub interior: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub head_lights: Option<String>,
    /// Other main parts (a trailer's body, ...), by the folder they sit in.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub parts: Vec<Part>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paint_job: Option<PaintJob>,
    /// Tyres, rims, hubs, nuts and covers (`f_tire`, `r_disc`, ...).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub wheels: Vec<Part>,
    /// Tuning add-ons (`accessory/<group>/<id>`, badges); the text of a name plate is left out.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub addons: Vec<Addon>,
    /// Sum of the parts' `refund`: what the game pays back for them on a sale.
    pub refund_total: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Part {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub slot: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub id: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Addon {
    /// The definition folder below the model (`accessory/f_grill`, `badge`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub group: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub id: String,
    /// `slot_name`: where on the vehicle it sits.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub slot: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PaintJob {
    /// `color0`..`color3` are the plain colours; other ids are paint designs.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_color: Option<Color>,
    /// A design's three mask colours, flake and flip colours.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask_red: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask_green: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask_blue: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flake: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flip: Option<Color>,
}

/// A colour as the game stores it: linear RGB, each 0 to 1.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Color {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub r: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub g: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub b: f64,
}

/// The trip computer: distance, time and fuel since its last reset.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Trip {
    pub distance_km: u32,
    pub time_seconds: u64,
    pub fuel_litres: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Truck {
    /// `brand.model` from the vehicle's `data.sii` accessory (`volvo.fh16_2012`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub model: Option<String>,
    /// The licence plate's country token (the plate text is left out).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub plate_country: Option<String>,
    pub odometer_km: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub fuel_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wear: Option<Wear>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub garage_city: Option<String>,
    /// The player drives it.
    pub player: bool,
    /// A hired driver drives it.
    pub hired_driver: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub earnings: Option<Earnings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<VehicleConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trip: Option<Trip>,
    /// `integrity_odometer`: a second odometer the game keeps (km; meaning not documented).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integrity_odometer_km: Option<u32>,
    /// `purchase_time`: in-game minute it was bought (0 for trucks from before the field).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purchased_at_game_minute: Option<u32>,
    /// `license_plate_type` (raw token).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub plate_type: Option<String>,
}

/// Wear in percent (0 new, 100 worn out); `unfixable` is what a garage cannot repair.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Wear {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub engine: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub transmission: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub cabin: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub body: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub chassis: Option<f64>,
    /// The most worn wheel.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub wheels: Option<f64>,
    /// The most worn part, unfixable wear included.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub unfixable: Option<f64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Trailer {
    /// `brand.model` of an owned trailer (`scs.box`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub body_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32)))]
    pub axles: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub chain_type: Option<String>,
    pub odometer_km: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wear: Option<Wear>,
    /// From its utilization log.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cargoes_transported: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance_km: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight_transported_kg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<VehicleConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trip: Option<Trip>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integrity_odometer_km: Option<u32>,
    /// Cargo loaded now (`cargo_mass`, kg) and its damage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cargo_mass_kg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub cargo_damage_percent: Option<f64>,
    /// `is_private`.
    pub private: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Driver {
    /// The game's driver id (`driver.245`); names come from the game's data.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub hometown: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub current_city: Option<String>,
    pub experience: u32,
    pub skills: Skills,
    /// `state` (raw: 1, 2, 4 and 2^31+1 in the corpus; not documented).
    pub state: u32,
    /// `training_policy` (raw).
    pub training_policy: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub earnings: Option<Earnings>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Delivery {
    /// `params[0]`: in-game minute it ended.
    pub ended_at_game_minute: i64,
    /// `params[15]`.
    pub started_at_game_minute: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub source_company: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub source_city: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub target_company: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub target_city: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub cargo: Option<String>,
    pub xp: i64,
    pub income: i64,
    pub distance_km: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub cargo_damage_percent: Option<f64>,
    /// `brand.model` of the truck used.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub truck: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["quick_job", "freight_market", "external_contract", "free_roam", "special_transport", "other"])))]
    pub kind: &'static str,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Ferry {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub port: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub connection: String,
    pub uses: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_visit_game_minute: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Offence {
    pub game_minute: u32,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["crash", "avoid_sleeping", "wrong_way", "speeding_camera", "no_lights", "red_signal", "speeding", "avoid_weighing", "illegal_trailer", "avoid_inspection", "illegal_border_crossing", "hard_shoulder_violation", "damaged_vehicle_usage", "generic", "unknown"])))]
    pub kind: &'static str,
    pub fine: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Loan {
    /// Still owed.
    pub amount: i64,
    pub original_amount: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub interest_rate_percent: Option<f64>,
    /// `duration` (raw; 5 and 10 in the corpus).
    pub duration: u32,
    pub taken_at_game_minute: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Job {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub cargo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub source_company: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub source_city: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub target_company: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub target_city: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planned_distance_km: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub urgency: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at_game_minute: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub units: Option<u32>,
    pub cargo_market: bool,
    pub special_transport: bool,
    /// Fines collected on this job so far.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fines: Option<i64>,
}

/// Reads every save folder of a profile, newest first; the newest gets the lists. Also returns
/// the distinct dependency lists the saves point at. `game.sii` is decoded one save at a time
/// and only the newest save's document is kept for the lists, so memory stays at one save.
pub fn read_saves(slots: &BTreeMap<String, SlotFiles>) -> (Vec<Save>, Vec<Vec<Dependency>>) {
    // The game's own copies (`game_backup.sii`, `info_backup.sii`) stand in for a missing or
    // unreadable file.
    let infos: Vec<(&String, &SlotFiles, Option<SaveInfo>, i64)> = slots
        .iter()
        .map(|(slot, files)| {
            let info = files
                .info
                .and_then(read_info)
                .or_else(|| files.info_backup.and_then(read_info));
            let order = info
                .as_ref()
                .and_then(|info| info.saved_at)
                .map(|seconds| seconds.saturating_mul(1000))
                .or_else(|| {
                    [files.info, files.game, files.info_backup, files.game_backup]
                        .into_iter()
                        .flatten()
                        .find_map(|file| file.modified_at_ms)
                })
                .unwrap_or(0);
            (slot, files, info, order)
        })
        .collect();
    let newest = infos
        .iter()
        .enumerate()
        .max_by_key(|(index, entry)| (entry.3, std::cmp::Reverse(*index)))
        .map(|(index, _)| index);
    let mut read: Vec<(Save, Option<Document>, i64)> = infos
        .into_iter()
        .enumerate()
        .filter_map(|(index, (slot, files, info, order))| {
            let decoded = [files.game, files.game_backup]
                .into_iter()
                .flatten()
                .find_map(|file| Some((file, decode_game(file)?)));
            if info.is_none() && decoded.is_none() {
                return None;
            }
            let game = decoded
                .as_ref()
                .and_then(|(file, decoded)| game_state(file, decoded));
            let save = Save {
                kind: tables::save_kind(slot),
                slot: slot.clone(),
                latest: false,
                info,
                game,
                detail: None,
            };
            let document = decoded
                .filter(|_| Some(index) == newest)
                .map(|(_, decoded)| decoded.document);
            Some((save, document, order))
        })
        .collect();
    read.sort_by_key(|entry| std::cmp::Reverse(entry.2));
    let mut saves = Vec::with_capacity(read.len());
    let mut sets: Vec<Vec<Dependency>> = Vec::new();
    for (index, (mut save, document, _)) in read.into_iter().enumerate() {
        if index == 0 {
            save.latest = true;
            save.detail = document.as_ref().and_then(detail);
        }
        if let Some(info) = save.info.as_mut() {
            let list = std::mem::take(&mut info.dependencies);
            let position = match sets.iter().position(|set| *set == list) {
                Some(position) => Some(position),
                None if sets.len() < MAX_DEPENDENCY_SETS => {
                    sets.push(list);
                    Some(sets.len() - 1)
                }
                None => None,
            };
            info.dependency_set = position.and_then(|position| u32::try_from(position).ok());
        }
        saves.push(save);
    }
    (saves, sets)
}

fn decode_game(file: &SaveFile) -> Option<Decoded> {
    let bytes = file.read_prefix(MAX_FILE_BYTES).ok()?;
    scs_sii::decode(&bytes, &|class| GAME_CLASSES.contains(&class))
}

fn text(unit: &Unit, field: &str) -> Option<String> {
    unit.text(field)
        .filter(|text| !text.is_empty() && *text != "null")
        .map(str::to_owned)
}

fn u32_of(unit: &Unit, field: &str) -> Option<u32> {
    u32::try_from(unit.uint(field)?).ok()
}

fn count(unit: &Unit, field: &str) -> u32 {
    u32_of(unit, field).unwrap_or(0)
}

fn len(items: &[Value]) -> u32 {
    u32::try_from(items.len()).unwrap_or(u32::MAX)
}

fn u32_items(unit: &Unit, field: &str) -> Vec<u32> {
    unit.items(field)
        .iter()
        .map(|value| {
            value
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0)
        })
        .collect()
}

fn read_info(file: &SaveFile) -> Option<SaveInfo> {
    let bytes = file.read_prefix(MAX_FILE_BYTES).ok()?;
    let decoded = scs_sii::decode(&bytes, &|class| class == "save_container")?;
    let unit = decoded.document.first("save_container")?;
    let dependencies: Vec<Dependency> = unit
        .items("dependencies")
        .iter()
        .filter_map(Value::as_str)
        .take(MAX_DEPENDENCIES)
        .map(|entry| {
            let (kind, rest) = entry.split_once('|').unwrap_or(("", entry));
            let Mod { id, name } = split_mod(rest);
            Dependency {
                kind: match kind {
                    "dlc" => "dlc",
                    "rdlc" => "rdlc",
                    "mod" => "mod",
                    _ => "other",
                },
                id,
                name,
            }
        })
        .collect();
    let of_kind = |kind: &str| {
        dependencies
            .iter()
            .filter(|dependency| dependency.kind == kind)
            .count() as u32
    };
    Some(SaveInfo {
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        name: text(unit, "name"),
        saved_at: unit.int("file_time").and_then(super::unix_seconds),
        format_version: u32_of(unit, "version"),
        info_version: u32_of(unit, "info_version"),
        in_game_minute: u32_of(unit, "time"),
        experience: unit.uint("info_players_experience"),
        money: unit.int("info_money_account").and_then(crate::safe_i64),
        visited_cities: u32_of(unit, "info_visited_cities"),
        unlocked_dealers: u32_of(unit, "info_unlocked_dealers"),
        unlocked_recruitments: u32_of(unit, "info_unlocked_recruitments"),
        explored_percent: unit.float("info_explored_ratio").and_then(percent),
        dlc_count: of_kind("dlc") + of_kind("rdlc"),
        mod_count: of_kind("mod"),
        dependency_set: None,
        dependencies,
    })
}

fn skills(unit: &Unit) -> Skills {
    let adr = count(unit, "adr");
    let ranks = [
        count(unit, "long_dist"),
        count(unit, "heavy"),
        count(unit, "fragile"),
        count(unit, "urgent"),
        count(unit, "mechanical"),
    ];
    let adr_classes = adr.count_ones();
    Skills {
        adr,
        adr_classes,
        long_distance: ranks[0],
        high_value_cargo: ranks[1],
        fragile_cargo: ranks[2],
        just_in_time: ranks[3],
        ecodriving: ranks[4],
        points_spent: ranks
            .iter()
            .fold(adr_classes, |sum, rank| sum.saturating_add(*rank)),
    }
}

fn coach(economy: &Unit) -> Option<CoachCareer> {
    let experience = u32_of(economy, "bus_experience_points")?;
    let skills = economy.has("long_duty").then(|| CoachSkills {
        long_duty: count(economy, "long_duty"),
        tight_schedule: count(economy, "tight_schedule"),
        satisfaction_decrease: count(economy, "satisfaction_decrease"),
        low_acceleration: count(economy, "low_acceleration"),
        satisfaction_increase: count(economy, "satisfaction_increase"),
        ecodriving: count(economy, "ecodriving"),
    });
    Some(CoachCareer {
        experience,
        level: tables::level(u64::from(experience)).0,
        skills,
        distance_km: u32_of(economy, "bus_total_distance"),
        finished_jobs: u32_of(economy, "bus_finished_job_count"),
        cancelled_jobs: u32_of(economy, "bus_cancelled_job_count"),
        passengers: u32_of(economy, "bus_total_passengers"),
        stops: u32_of(economy, "bus_total_stops"),
        in_game_time_seconds: economy.uint("bus_game_time").map(|m| m.saturating_mul(60)),
        real_time_seconds: economy
            .uint("bus_playing_time")
            .map(|m| m.saturating_mul(60)),
    })
}

fn by_mode(economy: &Unit) -> Option<ByMode> {
    let distance = u32_items(economy, "total_distances_by_mode");
    if distance.is_empty() {
        return None;
    }
    let real = u32_items(economy, "total_real_times_by_mode");
    let game = u32_items(economy, "total_game_times_by_mode");
    let at = |list: &[u32], index: usize| list.get(index).copied().unwrap_or(0);
    let seconds = |list: &[u32], index: usize| u64::from(at(list, index)) * 60;
    Some(ByMode {
        truck_distance_km: at(&distance, 0),
        coach_distance_km: at(&distance, 1),
        car_distance_km: at(&distance, 2),
        truck_real_time_seconds: seconds(&real, 0),
        coach_real_time_seconds: seconds(&real, 1),
        car_real_time_seconds: seconds(&real, 2),
        truck_in_game_time_seconds: seconds(&game, 0),
        coach_in_game_time_seconds: seconds(&game, 1),
        car_in_game_time_seconds: seconds(&game, 2),
    })
}

fn sum(items: &[u32]) -> u64 {
    items.iter().map(|value| u64::from(*value)).sum()
}

/// A delivery log entry's `params[]`, by position.
struct LogEntry<'a> {
    params: &'a [Value],
}

impl LogEntry<'_> {
    fn text(&self, index: usize) -> &str {
        self.params.get(index).and_then(Value::as_str).unwrap_or("")
    }

    fn number(&self, index: usize) -> i64 {
        self.text(index).trim().parse().unwrap_or(0)
    }

    fn kind(&self) -> &'static str {
        tables::job_kind(self.text(18))
    }
}

fn log_entries<'a>(document: &'a Document, economy: &'a Unit) -> Vec<LogEntry<'a>> {
    document
        .link(economy, "delivery_log")
        .map(|log| {
            document
                .links(log, "entries")
                .take(MAX_LIST)
                .map(|entry| LogEntry {
                    params: entry.items("params"),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn transport_totals(unit: Option<&Unit>) -> TransportTotals {
    let Some(unit) = unit else {
        return TransportTotals {
            distance_km: 0,
            in_game_time_seconds: 0,
            money: 0,
            count: 0,
            docks: 0,
        };
    };
    TransportTotals {
        distance_km: count(unit, "distance"),
        in_game_time_seconds: u64::from(count(unit, "time")) * 60,
        money: unit.int("money").and_then(crate::safe_i64).unwrap_or(0),
        count: sum(&u32_items(unit, "count_per_adr")),
        docks: len(unit.items("docks")),
    }
}

fn game_state(file: &SaveFile, decoded: &Decoded) -> Option<GameState> {
    let document = &decoded.document;
    let economy = document.first("economy")?;
    let bank = document.link(economy, "bank");
    let player = document.link(economy, "player");

    let experience = count(economy, "experience_points");
    let (level, level_xp) = tables::level(u64::from(experience));
    let in_game_minute = count(economy, "game_time");

    let modes = by_mode(economy);
    let real_minutes = u64::from(count(economy, "total_real_time"))
        .max(sum(&u32_items(economy, "total_real_times_by_mode")));
    let distance_km = u64::from(count(economy, "total_distance"))
        .max(sum(&u32_items(economy, "total_distances_by_mode")));

    let entries = log_entries(document, economy);
    let of_kind = |kind: &str| entries.iter().filter(|entry| entry.kind() == kind).count() as u32;
    let carrying = || entries.iter().filter(|entry| entry.kind() != "free_roam");
    let delivery_log = document.link(economy, "delivery_log");
    let deliveries = Deliveries {
        total: delivery_log.map_or(0, |log| count(log, "cached_jobs_count")),
        log_entries: len(delivery_log.map_or(&[], |log| log.items("entries"))),
        quick_jobs: of_kind("quick_job"),
        freight_market: of_kind("freight_market"),
        external_contracts: of_kind("external_contract"),
        special_transport: of_kind("special_transport"),
        free_roam: of_kind("free_roam"),
        log_income: carrying().map(|entry| entry.number(5)).sum(),
        log_xp: carrying().map(|entry| entry.number(4)).sum(),
        log_distance_km: carrying().map(|entry| entry.number(6)).sum(),
        cargo_types: len(economy.items("transported_cargo_types")),
    };

    let states = u32_items(economy, "discovered_cutscene_items_states");
    let companies: Vec<&Unit> = document.all("company").collect();
    let bus_stops: Vec<&Unit> = document.all("bus_stop").collect();
    let ferries: Vec<&Unit> = document
        .link(economy, "ferry_log")
        .map(|log| document.links(log, "entries").collect())
        .unwrap_or_default();
    let map = MapProgress {
        visited_cities: len(economy.items("visited_cities")),
        city_visits: sum(&u32_items(economy, "visited_cities_count")),
        unlocked_dealers: len(economy.items("unlocked_dealers")),
        unlocked_recruitments: len(economy.items("unlocked_recruitments")),
        discovered_road_items: len(economy.items("discovered_items")),
        viewpoints_found: states.iter().filter(|state| **state >= 1).count() as u32,
        viewpoints_watched: states.iter().filter(|state| **state == 2).count() as u32,
        companies_discovered: companies
            .iter()
            .filter(|company| company.boolean("discovered") == Some(true))
            .count() as u32,
        companies: len_of(&companies),
        bus_stops_discovered: bus_stops
            .iter()
            .filter(|stop| stop.boolean("discovered") == Some(true))
            .count() as u32,
        bus_stops: len_of(&bus_stops),
        garage_cities: document.all("garage").count() as u32,
        ferry_connections: len_of(&ferries),
        ferry_trips: ferries
            .iter()
            .map(|entry| u64::from(count(entry, "use_count")))
            .sum(),
    };

    let mut fleet = Fleet {
        tiny_garages: 0,
        small_garages: 0,
        large_garages: 0,
        other_garages: 0,
        truck_slots: 0,
        trucks: player.map_or(0, |player| len(player.items("trucks"))),
        trailers: player.map_or(0, |player| len(player.items("trailers"))),
        hired_drivers: player.map_or(0, |player| {
            document
                .links(player, "drivers")
                .filter(|driver| driver.class == "driver_ai")
                .count() as u32
        }),
        coaches: player.map_or(0, |player| len(player.items("buses"))),
    };
    for garage in document.all("garage") {
        match garage.uint("status").unwrap_or(0) {
            0 => continue,
            6 => fleet.tiny_garages += 1,
            2 => fleet.small_garages += 1,
            3 => fleet.large_garages += 1,
            _ => fleet.other_garages += 1,
        }
        fleet.truck_slots = fleet
            .truck_slots
            .saturating_add(len(garage.items("vehicles")));
    }

    let transport_progress =
        document
            .link(economy, "game_progress")
            .map(|progress| TransportProgress {
                all: transport_totals(document.link(progress, "generic_transports")),
                undamaged: transport_totals(document.link(progress, "undamaged_transports")),
                clean: transport_totals(document.link(progress, "clean_transports")),
                owned_truck_models: progress
                    .items("owned_trucks")
                    .iter()
                    .filter_map(Value::as_str)
                    .take(4096)
                    .map(|model| model.trim_start_matches("vehicle.").to_owned())
                    .collect(),
            });

    let fines = fines(document, economy);
    let loans: Vec<&Unit> = bank
        .map(|bank| document.links(bank, "loans").collect())
        .unwrap_or_default();

    Some(GameState {
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        format: FileFormat {
            encrypted: decoded.envelope.encrypted,
            encoding: match decoded.encoding {
                Encoding::Binary => "binary",
                Encoding::Text => "text",
            },
            binary_version: decoded.binary_version,
            padding_valid: decoded.envelope.padding_valid,
            size_matches: decoded.envelope.size_matches,
        },
        money: bank
            .and_then(|bank| bank.int("money_account"))
            .and_then(crate::safe_i64),
        bank: bank.map(|bank| Bank {
            loan_limit: bank.int("loan_limit"),
            loans: len_of(&loans),
            loan_balance: loans
                .iter()
                .map(|loan| loan.int("amount").unwrap_or(0))
                .fold(0i64, i64::saturating_add),
            overdraft: bank.boolean("overdraft").unwrap_or(false),
            overdraft_warnings: u32_of(bank, "overdraft_warn_count"),
        }),
        experience,
        level,
        level_progress_xp: u32::try_from(level_xp).unwrap_or(u32::MAX),
        skills: skills(economy),
        coach: coach(economy),
        hq_city: player.and_then(|player| text(player, "hq_city")),
        in_game_minute,
        game_day: in_game_minute / 1440,
        real_time_seconds: real_minutes.saturating_mul(60),
        distance_km,
        by_mode: modes,
        fuel_litres: u32_of(economy, "total_fuel_litres"),
        fuel_cost: economy.int("total_fuel_price"),
        counters: Counters {
            service_visits: count(economy, "service_visit_count"),
            gas_station_visits: count(economy, "gas_station_visit_count"),
            emergency_calls: count(economy, "emergency_call_count"),
            ai_crashes: count(economy, "ai_crash_count"),
            truck_color_changes: count(economy, "truck_color_change_count"),
            red_light_fines: count(economy, "red_light_fine_count"),
            cancelled_jobs: count(economy, "cancelled_job_count"),
            screenshots: count(economy, "total_screeshot_count"),
            trucks_bought_online: count(economy, "trucks_bought_online"),
            undamaged_cargo_streak: count(economy, "undamaged_cargo_row"),
        },
        streaks: Streaks {
            clean_km: count(economy, "clean_distance_counter"),
            clean_best_km: count(economy, "clean_distance_max"),
            no_cargo_damage_km: count(economy, "no_cargo_damage_distance_counter"),
            no_cargo_damage_best_km: count(economy, "no_cargo_damage_distance_max"),
            no_violation_km: count(economy, "no_violation_distance_counter"),
            no_violation_best_km: count(economy, "no_violation_distance_max"),
        },
        map,
        fleet,
        deliveries,
        transport_progress,
        fines,
        player: player.map(|player| PlayerState {
            driving_time_seconds: player.uint("driving_time").map(|m| m.saturating_mul(60)),
            since_break_seconds: player
                .uint("time_since_mandatory_break")
                .map(|m| m.saturating_mul(60)),
            free_roam_km: u32_of(player, "free_roam_distance"),
            discovery_km: player
                .float("discovary_distance")
                .and_then(|km| round(km, 1)),
            on_job: document.link(player, "current_job").is_some(),
        }),
    })
}

fn len_of<T>(items: &[T]) -> u32 {
    u32::try_from(items.len()).unwrap_or(u32::MAX)
}

fn fines(document: &Document, economy: &Unit) -> Fines {
    let Some(log) = document.link(economy, "police_offence_log") else {
        return Fines {
            count: 0,
            amount: 0,
            by_kind: Vec::new(),
        };
    };
    let counts = log.items("offence_total_counts");
    let amounts = log.items("offence_total_fines");
    let by_kind: Vec<FineKind> = counts
        .iter()
        .enumerate()
        .take(64)
        .filter_map(|(index, count)| {
            let count = count.as_u64().unwrap_or(0);
            let amount = amounts.get(index).and_then(Value::as_i64).unwrap_or(0);
            (count > 0 || amount != 0).then(|| FineKind {
                kind: tables::offence(index),
                count,
                amount,
            })
        })
        .collect();
    Fines {
        count: by_kind.iter().map(|kind| kind.count).sum(),
        amount: by_kind
            .iter()
            .map(|kind| kind.amount)
            .fold(0i64, i64::saturating_add),
        by_kind,
    }
}

fn earnings(document: &Document, log: Option<&Unit>) -> Option<Earnings> {
    let log = log?;
    let mut total = Earnings::default();
    for entry in document.links(log, "stats_data").take(MAX_PROFIT_ENTRIES) {
        let number = |field: &str| entry.int(field).unwrap_or(0);
        total.revenue = total.revenue.saturating_add(number("revenue"));
        total.wages = total.wages.saturating_add(number("wage"));
        total.maintenance = total.maintenance.saturating_add(number("maintenance"));
        total.fuel = total.fuel.saturating_add(number("fuel"));
        total.distance_km = total.distance_km.saturating_add(number("distance"));
        total.cargoes = total.cargoes.saturating_add(number("cargo_count"));
        let token = |field: &str| {
            text(entry, field).map(|value| value.trim_start_matches("cargo.").to_owned())
        };
        total.entries.push(ProfitEntry {
            day: count(entry, "timestamp_day"),
            revenue: number("revenue"),
            wages: number("wage"),
            maintenance: number("maintenance"),
            fuel: number("fuel"),
            distance_km: count(entry, "distance"),
            on_job: entry.boolean("distance_on_job").unwrap_or(false),
            cargoes: count(entry, "cargo_count"),
            cargo: token("cargo"),
            source_company: token("source_company"),
            source_city: token("source_city"),
            target_company: token("destination_company"),
            target_city: token("destination_city"),
        });
    }
    Some(total)
}

/// `/def/vehicle/<...>/<folder>/<id>.sii` as the folders after `/def/vehicle/` and the id.
fn def_path(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("/def/vehicle/")?;
    let (folders, file) = rest.rsplit_once('/')?;
    let id = file.strip_suffix(".sii").unwrap_or(file);
    (!id.is_empty()).then_some((folders, id))
}

/// The folders below a vehicle's own folder (`truck/<model>/accessory/x` gives `accessory/x`).
fn below_model(folders: &str) -> &str {
    let mut parts = folders.splitn(3, '/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some("truck" | "trailer_owned" | "trailer" | "bus"), Some(_), Some(rest)) => rest,
        _ => folders,
    }
}

fn color(unit: &Unit, field: &str) -> Option<Color> {
    let values = unit.get(field)?.floats();
    let channel = |index: usize| {
        values
            .get(index)
            .copied()
            .filter(|value| (0.0..=1.0).contains(value))
            .and_then(|value| round(value, 4))
    };
    Some(Color {
        r: channel(0)?,
        g: channel(1)?,
        b: channel(2)?,
    })
}

/// The parts, paint, wheels and add-ons of a truck or owned trailer (`accessories[]`).
fn vehicle_config(document: &Document, vehicle: &Unit) -> Option<VehicleConfig> {
    let mut config = VehicleConfig::default();
    let mut any = false;
    for accessory in document.links(vehicle, "accessories").take(MAX_PARTS * 3) {
        config.refund_total = config
            .refund_total
            .saturating_add(accessory.int("refund").unwrap_or(0));
        let Some((folders, id)) = accessory.text("data_path").and_then(def_path) else {
            continue;
        };
        let folder = folders.rsplit('/').next().unwrap_or(folders);
        let id_owned = id.to_owned();
        any = true;
        match accessory.class.as_str() {
            "vehicle_accessory" => {
                if id == "data" {
                    continue;
                }
                let slot = match folder {
                    "engine" => &mut config.engine,
                    "transmission" => &mut config.transmission,
                    "chassis" => &mut config.chassis,
                    "cabin" => &mut config.cabin,
                    "interior" => &mut config.interior,
                    "head_light" => &mut config.head_lights,
                    _ => {
                        if config.parts.len() < MAX_PARTS {
                            config.parts.push(Part {
                                slot: folder.to_owned(),
                                id: id_owned,
                            });
                        }
                        continue;
                    }
                };
                *slot = Some(id_owned);
            }
            "vehicle_paint_job_accessory" => {
                config.paint_job = Some(PaintJob {
                    id: id_owned,
                    base_color: color(accessory, "base_color"),
                    mask_red: color(accessory, "mask_r_color"),
                    mask_green: color(accessory, "mask_g_color"),
                    mask_blue: color(accessory, "mask_b_color"),
                    flake: color(accessory, "flake_color"),
                    flip: color(accessory, "flip_color"),
                });
            }
            "vehicle_wheel_accessory" => {
                if config.wheels.len() < MAX_PARTS {
                    config.wheels.push(Part {
                        slot: folder.to_owned(),
                        id: id_owned,
                    });
                }
            }
            _ => {
                if config.addons.len() < MAX_PARTS {
                    config.addons.push(Addon {
                        group: below_model(folders).to_owned(),
                        id: id_owned,
                        slot: text(accessory, "slot_name"),
                    });
                }
            }
        }
    }
    any.then_some(config)
}

fn trip(unit: &Unit) -> Option<Trip> {
    Some(Trip {
        distance_km: u32_of(unit, "trip_distance_km")?,
        time_seconds: unit.uint("trip_time_min")?.saturating_mul(60),
        fuel_litres: u32_of(unit, "trip_fuel_l").unwrap_or(0),
    })
}

/// `brand.model` from the accessory whose definition is `/def/vehicle/<kind>/<model>/data.sii`.
fn model(document: &Document, vehicle: &Unit) -> Option<String> {
    document
        .links(vehicle, "accessories")
        .find_map(|accessory| {
            let path = accessory.text("data_path")?;
            let rest = path.strip_prefix("/def/vehicle/")?;
            let (_, rest) = rest.split_once('/')?;
            let model = rest.strip_suffix("/data.sii")?;
            (!model.contains('/') && !model.is_empty()).then(|| model.to_owned())
        })
}

fn wear(unit: &Unit) -> Option<Wear> {
    let part = |field: &str| unit.float(field);
    let wheels = |field: &str| {
        unit.items(field)
            .iter()
            .filter_map(Value::as_f64)
            .fold(None, |max: Option<f64>, value| {
                Some(max.map_or(value, |max| max.max(value)))
            })
    };
    // Unfixable wear is part of the total: the worst part counts both.
    let unfixable = [
        "engine_wear_unfixable",
        "transmission_wear_unfixable",
        "cabin_wear_unfixable",
        "chassis_wear_unfixable",
        "trailer_body_wear_unfixable",
    ]
    .iter()
    .filter_map(|field| part(field))
    .chain(wheels("wheels_wear_unfixable"))
    .fold(None, |max: Option<f64>, value| {
        Some(max.map_or(value, |max| max.max(value)))
    });
    let wear = Wear {
        engine: part("engine_wear").and_then(percent),
        transmission: part("transmission_wear").and_then(percent),
        cabin: part("cabin_wear").and_then(percent),
        body: part("trailer_body_wear").and_then(percent),
        chassis: part("chassis_wear").and_then(percent),
        wheels: wheels("wheels_wear").and_then(percent),
        unfixable: unfixable.and_then(percent),
    };
    let any = wear.engine.is_some()
        || wear.cabin.is_some()
        || wear.body.is_some()
        || wear.chassis.is_some()
        || wear.wheels.is_some();
    any.then_some(wear)
}

/// The city of `company.volatile.<company>.<city>` and the company token.
fn company_city(id: &str) -> (Option<String>, Option<String>) {
    let rest = id.strip_prefix("company.volatile.").unwrap_or(id);
    match rest.split_once('.') {
        Some((company, city)) => (
            (!company.is_empty()).then(|| company.to_owned()),
            (!city.is_empty()).then(|| city.to_owned()),
        ),
        None => ((!rest.is_empty()).then(|| rest.to_owned()), None),
    }
}

fn strings(unit: &Unit, field: &str) -> Vec<String> {
    unit.items(field)
        .iter()
        .filter_map(Value::as_str)
        .filter(|text| !text.is_empty())
        .take(MAX_LIST)
        .map(str::to_owned)
        .collect()
}

fn detail(document: &Document) -> Option<Detail> {
    let economy = document.first("economy")?;
    let player = document.link(economy, "player");

    let visits = u32_items(economy, "visited_cities_count");
    let visited_cities = economy
        .items("visited_cities")
        .iter()
        .enumerate()
        .take(MAX_LIST)
        .filter_map(|(index, city)| {
            Some(CityVisits {
                city: city.as_str()?.to_owned(),
                visits: visits.get(index).copied().unwrap_or(0),
            })
        })
        .collect();

    // Which garage holds a truck, and whether a driver shares its slot.
    let mut truck_garage: HashMap<&str, (&str, bool)> = HashMap::new();
    let mut garages = Vec::new();
    for garage in document.all("garage") {
        let status = garage.uint("status").unwrap_or(0);
        if status == 0 {
            continue;
        }
        let city = garage.id.strip_prefix("garage.").unwrap_or(&garage.id);
        let vehicles = garage.items("vehicles");
        let drivers = garage.items("drivers");
        let filled = |items: &[Value]| {
            items
                .iter()
                .filter(|item| item.as_str().is_some_and(|id| id != "null"))
                .count() as u32
        };
        for (index, vehicle) in vehicles.iter().enumerate() {
            if let Some(id) = vehicle.as_str().filter(|id| *id != "null") {
                let driven = drivers
                    .get(index)
                    .and_then(Value::as_str)
                    .is_some_and(|driver| driver != "null");
                truck_garage.insert(id, (city, driven));
            }
        }
        if garages.len() < MAX_LIST {
            garages.push(Garage {
                city: city.to_owned(),
                size: tables::garage_size(status),
                status: u32::try_from(status).unwrap_or(u32::MAX),
                slots: len(vehicles),
                trucks: filled(vehicles),
                drivers: filled(drivers),
                trailers: filled(garage.items("trailers")),
                productivity: garage.float("productivity").and_then(|p| round(p, 3)),
            });
        }
    }

    let player_truck = player
        .and_then(|player| text(player, "assigned_truck").or_else(|| text(player, "my_truck")));
    let trucks = player
        .map(|player| {
            let logs = player.items("truck_profit_logs");
            player
                .items("trucks")
                .iter()
                .enumerate()
                .take(MAX_LIST)
                .filter_map(|(index, id)| {
                    let id = id.as_str()?;
                    let truck = document.unit(id)?;
                    let slot = truck_garage.get(id);
                    let log = logs
                        .get(index)
                        .and_then(Value::as_str)
                        .and_then(|log| document.unit(log));
                    Some(Truck {
                        model: model(document, truck),
                        plate_country: truck
                            .text("license_plate")
                            .and_then(|plate| plate.rsplit_once('|'))
                            .map(|(_, country)| country.to_owned())
                            .filter(|country| !country.is_empty()),
                        odometer_km: count(truck, "odometer"),
                        fuel_percent: truck.float("fuel_relative").and_then(percent),
                        wear: wear(truck),
                        garage_city: slot.map(|(city, _)| (*city).to_owned()),
                        player: player_truck.as_deref() == Some(id),
                        hired_driver: slot.is_some_and(|(_, driven)| *driven)
                            && player_truck.as_deref() != Some(id),
                        earnings: earnings(document, log),
                        config: vehicle_config(document, truck),
                        trip: trip(truck),
                        integrity_odometer_km: u32_of(truck, "integrity_odometer"),
                        purchased_at_game_minute: u32_of(truck, "purchase_time")
                            .filter(|minute| *minute > 0),
                        plate_type: text(truck, "license_plate_type"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let trailers = player
        .map(|player| {
            let logs = player.items("trailer_utilization_logs");
            let defs = player.items("trailer_defs");
            player
                .items("trailers")
                .iter()
                .enumerate()
                .take(MAX_LIST)
                .filter_map(|(index, id)| {
                    let trailer = document.unit(id.as_str()?)?;
                    let def = document.link(trailer, "trailer_definition").or_else(|| {
                        defs.get(index)
                            .and_then(Value::as_str)
                            .and_then(|def| document.unit(def))
                    });
                    let log = logs
                        .get(index)
                        .and_then(Value::as_str)
                        .and_then(|log| document.unit(log));
                    Some(Trailer {
                        model: model(document, trailer),
                        body_type: def.and_then(|def| text(def, "body_type")),
                        axles: def.and_then(|def| u32_of(def, "axles")),
                        chain_type: def.and_then(|def| text(def, "chain_type")),
                        odometer_km: count(trailer, "odometer"),
                        wear: wear(trailer),
                        cargoes_transported: log
                            .and_then(|log| u32_of(log, "total_transported_cargoes")),
                        distance_km: log.and_then(|log| u32_of(log, "total_driven_distance_km")),
                        weight_transported_kg: log
                            .and_then(|log| log.float("total_transported_weight"))
                            .and_then(|kg| round(kg, 1)),
                        config: vehicle_config(document, trailer),
                        trip: trip(trailer),
                        integrity_odometer_km: u32_of(trailer, "integrity_odometer"),
                        cargo_mass_kg: trailer
                            .float("cargo_mass")
                            .filter(|kg| *kg > 0.0)
                            .and_then(|kg| round(kg, 1)),
                        cargo_damage_percent: trailer
                            .float("cargo_damage")
                            .filter(|damage| *damage > 0.0)
                            .and_then(percent),
                        private: trailer.boolean("is_private").unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let drivers = player
        .map(|player| {
            document
                .links(player, "drivers")
                .filter(|driver| driver.class == "driver_ai")
                .take(MAX_LIST)
                .map(|driver| Driver {
                    id: driver.id.clone(),
                    hometown: text(driver, "hometown"),
                    current_city: text(driver, "current_city"),
                    experience: count(driver, "experience_points"),
                    skills: skills(driver),
                    state: count(driver, "state"),
                    training_policy: count(driver, "training_policy"),
                    earnings: earnings(document, document.link(driver, "profit_log")),
                })
                .collect()
        })
        .unwrap_or_default();

    let deliveries = log_entries(document, economy)
        .iter()
        .map(|entry| {
            let (source_company, source_city) = company_city(entry.text(1));
            let (target_company, target_city) = company_city(entry.text(2));
            let damage = entry.text(7).trim().parse::<f64>().ok();
            Delivery {
                ended_at_game_minute: entry.number(0),
                started_at_game_minute: entry.number(15),
                source_company,
                source_city,
                target_company,
                target_city,
                cargo: entry
                    .text(3)
                    .strip_prefix("cargo.")
                    .filter(|cargo| !cargo.is_empty())
                    .map(str::to_owned),
                xp: entry.number(4),
                income: entry.number(5),
                distance_km: entry.number(6),
                cargo_damage_percent: damage.and_then(percent),
                truck: Some(entry.text(16).trim_start_matches("vehicle.").to_owned())
                    .filter(|truck| !truck.is_empty()),
                kind: entry.kind(),
            }
        })
        .collect();

    let ferries = document
        .link(economy, "ferry_log")
        .map(|log| {
            document
                .links(log, "entries")
                .take(MAX_LIST)
                .map(|entry| Ferry {
                    port: entry.text("ferry").unwrap_or_default().to_owned(),
                    connection: entry.text("connection").unwrap_or_default().to_owned(),
                    uses: count(entry, "use_count"),
                    last_visit_game_minute: u32_of(entry, "last_visit"),
                })
                .collect()
        })
        .unwrap_or_default();

    let offences = document
        .link(economy, "police_offence_log")
        .map(|log| {
            document
                .links(log, "detailed_history_entries")
                .take(MAX_LIST)
                .map(|entry| Offence {
                    game_minute: count(entry, "game_time"),
                    kind: entry
                        .int("type")
                        .and_then(|kind| usize::try_from(kind).ok())
                        .map_or("unknown", tables::offence),
                    fine: entry.int("fine").unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default();

    let loans = document
        .link(economy, "bank")
        .map(|bank| {
            document
                .links(bank, "loans")
                .take(1024)
                .map(|loan| Loan {
                    amount: loan.int("amount").unwrap_or(0),
                    original_amount: loan.int("original_amount").unwrap_or(0),
                    interest_rate_percent: loan.float("interest_rate").and_then(percent),
                    duration: count(loan, "duration"),
                    taken_at_game_minute: count(loan, "time_stamp"),
                })
                .collect()
        })
        .unwrap_or_default();

    let current_job = player
        .and_then(|player| document.link(player, "current_job"))
        .map(|job| {
            let (source_company, source_city) =
                company_city(job.text("source_company").unwrap_or(""));
            let (target_company, target_city) =
                company_city(job.text("target_company").unwrap_or(""));
            Job {
                cargo: job
                    .text("cargo")
                    .map(|cargo| cargo.trim_start_matches("cargo.").to_owned())
                    .filter(|cargo| !cargo.is_empty() && cargo != "null"),
                source_company,
                source_city,
                target_company,
                target_city,
                planned_distance_km: u32_of(job, "planned_distance_km"),
                urgency: u32_of(job, "urgency"),
                started_at_game_minute: u32_of(job, "start_time"),
                units: u32_of(job, "units_count"),
                cargo_market: job.boolean("is_cargo_market_job").unwrap_or(false),
                special_transport: text(job, "special").is_some(),
                fines: job.int("total_fines"),
            }
        });

    Some(Detail {
        visited_cities,
        unlocked_dealers: strings(economy, "unlocked_dealers"),
        unlocked_recruitments: strings(economy, "unlocked_recruitments"),
        cargo_types: strings(economy, "transported_cargo_types"),
        garages,
        trucks,
        trailers,
        drivers,
        deliveries,
        ferries,
        offences,
        loans,
        current_job,
        delivered_depots: depots(document, economy),
        discovered_depots: document
            .all("company")
            .filter(|company| company.boolean("discovered") == Some(true))
            .take(MAX_LIST)
            .filter_map(|company| {
                let (company, city) = company_city(&company.id);
                Some(Depot {
                    company: company?,
                    city,
                })
            })
            .collect(),
        discovered_bus_stops: document
            .all("bus_stop")
            .filter(|stop| stop.boolean("discovered") == Some(true))
            .take(MAX_LIST)
            .map(|stop| {
                stop.id
                    .strip_prefix("bus_stop.")
                    .unwrap_or(&stop.id)
                    .to_owned()
            })
            .collect(),
    })
}

/// Depots delivered to, from the three `transport_data` totals, highest count first.
fn depots(document: &Document, economy: &Unit) -> Vec<DepotDeliveries> {
    let Some(progress) = document.link(economy, "game_progress") else {
        return Vec::new();
    };
    let per_dock = |field: &str| -> HashMap<&str, u32> {
        let Some(totals) = document.link(progress, field) else {
            return HashMap::new();
        };
        let counts = u32_items(totals, "count_per_dock");
        totals
            .items("docks")
            .iter()
            .take(MAX_LIST)
            .enumerate()
            .filter_map(|(index, dock)| {
                Some((dock.as_str()?, counts.get(index).copied().unwrap_or(0)))
            })
            .collect()
    };
    let undamaged = per_dock("undamaged_transports");
    let clean = per_dock("clean_transports");
    let mut list: Vec<DepotDeliveries> = per_dock("generic_transports")
        .into_iter()
        .filter(|(dock, _)| !dock.is_empty())
        .map(|(dock, count)| {
            let (company, city) = company_city(dock);
            DepotDeliveries {
                company: company.unwrap_or_default(),
                city,
                count,
                undamaged: undamaged.get(dock).copied().unwrap_or(0),
                clean: clean.get(dock).copied().unwrap_or(0),
            }
        })
        .collect();
    list.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.company.cmp(&b.company))
            .then_with(|| a.city.cmp(&b.city))
    });
    list
}
