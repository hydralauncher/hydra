//! Engine-side save structures (parser names from alexguirre/rage-parser-dumps, MIT):
//! `CSimpleVariablesSaveStructure` (clock, weather, map fog), `CPlayerPedSaveStructure`,
//! `CStatsSaveStructure.vehicleRecords` and `CExtraContentSaveStructure`.
//! The ped's GamerIdHigh/Low and the SpSessionId words are account and session ids and are
//! never read.

use serde::Serialize;

use super::pso::{Node, Pso};
use super::script::character_name;
use crate::formats::rage::{joaat, joaat_lower};

/// The map fog grid is 128 x 128 cells.
const FOG_CELLS: usize = 16_384;
const MAX_VEHICLE_RECORDS: usize = 64;

fn h(name: &str) -> u32 {
    joaat(name)
}

fn round(value: f64, scale: f64) -> f64 {
    (value * scale).round() / scale
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameClock {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 23)))]
    pub hour: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 59)))]
    pub minute: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 59)))]
    pub second: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 31)))]
    pub day: u32,
    /// 1-12 (the game stores 0-11).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 12)))]
    pub month: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 9999)))]
    pub year: u32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_clock: Option<GameClock>,
    /// Real milliseconds per in-game minute (2,000 in normal play).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ms_per_game_minute: Option<i64>,
    /// Weather type indexes (the game's weather list order), before and after the blend.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weather_from: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weather_to: Option<i64>,
    /// MaximumWantedLevel: the highest wanted level allowed (5 in normal play).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub max_wanted_level: Option<i64>,
    /// Share of the 128 x 128 map fog grid the player has uncovered, percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub map_revealed_percent: Option<f64>,
    /// moneyCheated: cash added by cheats (never seen non-zero).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub money_cheated: Option<i64>,
}

pub fn world(pso: &Pso<'_>) -> Option<World> {
    let vars = pso.first(h("CSimpleVariablesSaveStructure"))?;
    let clock = (|| {
        let get = |name: &str| {
            vars.int(h(name))
                .and_then(|value| u32::try_from(value).ok())
        };
        let clock = GameClock {
            hour: get("GameClockHour")?,
            minute: get("GameClockMinute")?,
            second: get("GameClockSecond")?,
            day: get("GameClockDay")?,
            month: get("GameClockMonth")?.checked_add(1)?,
            year: get("GameClockYear")?,
        };
        (clock.hour < 24
            && clock.minute < 60
            && clock.second < 60
            && (1..=31).contains(&clock.day)
            && (1..=12).contains(&clock.month)
            && (1..=9999).contains(&clock.year))
        .then_some(clock)
    })();
    let fog = vars
        .array(h("fogOfWar"))
        .and_then(|array| array.bytes())
        .filter(|cells| cells.len() == FOG_CELLS)
        .map(|cells| {
            let lit = cells.iter().filter(|cell| **cell != 0).count();
            round(lit as f64 * 100.0 / FOG_CELLS as f64, 10.0)
        });
    Some(World {
        game_clock: clock,
        ms_per_game_minute: vars.int(h("MillisecondsPerGameMinute")),
        weather_from: vars.int(h("OldWeatherType")),
        weather_to: vars.int(h("NewWeatherType")),
        max_wanted_level: vars.int(h("MaximumWantedLevel")),
        map_revealed_percent: fog,
        money_cheated: vars.int(h("moneyCheated")),
    })
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Player {
    /// The character in control when saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(michael|franklin|trevor)$"))
    )]
    pub character: Option<String>,
    /// ModelHashKey: the player model hash (other values mean a non-story model).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65535)))]
    pub max_health: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armour: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65535)))]
    pub max_armour: Option<i64>,
    /// World position (x, y, z), metres.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 3, max = 3)))]
    pub position: Option<Vec<f64>>,
}

const MODELS: [(u32, &str); 3] = [
    (joaat_lower("player_zero"), "michael"),
    (joaat_lower("player_one"), "franklin"),
    (joaat_lower("player_two"), "trevor"),
];

pub fn player(pso: &Pso<'_>, script_character: Option<i64>) -> Option<Player> {
    let ped = pso.first(h("CPlayerPedSaveStructure"))?;
    let model = ped.int(h("ModelHashKey")).map(|value| value as u32);
    let by_model = model.and_then(|model| {
        MODELS
            .iter()
            .find(|(hash, _)| *hash == model)
            .map(|(_, name)| *name)
    });
    Some(Player {
        character: by_model
            .or_else(|| script_character.and_then(character_name))
            .map(str::to_owned),
        model,
        health: ped.float(h("fHealth")).map(|value| round(value, 10.0)),
        max_health: ped.int(h("MaxHealth")),
        armour: ped.float(h("nArmour")).map(|value| round(value, 10.0)),
        max_armour: ped.int(h("MaxArmour")),
        position: ped
            .vec3(h("Position"))
            .map(|xyz| xyz.iter().map(|value| round(*value, 10.0)).collect()),
    })
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VehicleUsage {
    /// VehicleId: lower-case hash of the vehicle model name (named in `catalog.vehicles`).
    pub model: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(michael|franklin|trevor)$"))
    )]
    pub character: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
    pub driven_seconds: i64,
    pub distance_meters: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
    pub times_driven: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
    pub times_stolen: i64,
    /// HighestSpeed, metres per second.
    pub highest_speed: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
    pub spins: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
    pub flips: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
    pub wheelies: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
    pub air_launches: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
    pub large_accidents: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
    pub peds_run_down: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
    pub in_vehicle_seconds: i64,
}

/// `vehicleRecords`: per-model driving records the game keeps for its "favourite vehicle"
/// stats (20 slots, used ones only).
pub fn vehicle_records(pso: &Pso<'_>) -> Vec<VehicleUsage> {
    let Some(records) = pso
        .first(h("CStatsSaveStructure"))
        .and_then(|node| node.array(h("vehicleRecords")))
    else {
        return Vec::new();
    };
    let int = |node: &Node<'_, '_>, name: &str| node.int(h(name)).unwrap_or(0);
    let float = |node: &Node<'_, '_>, name: &str| {
        node.float(h(name))
            .map(|value| round(value, 100.0))
            .unwrap_or(0.0)
    };
    records
        .nodes()
        .take(MAX_VEHICLE_RECORDS)
        .filter_map(|record| {
            let model = record.int(h("VehicleId"))? as u32;
            (model != 0).then(|| VehicleUsage {
                model,
                character: record
                    .int(h("CharacterId"))
                    .and_then(character_name)
                    .map(str::to_owned),
                driven_seconds: int(&record, "TimeDriven").max(0) / 1000,
                distance_meters: float(&record, "DistDriven"),
                times_driven: int(&record, "NumDriven"),
                times_stolen: int(&record, "NumStolen"),
                highest_speed: float(&record, "HighestSpeed"),
                spins: int(&record, "NumSpins"),
                flips: int(&record, "NumFlips"),
                wheelies: int(&record, "NumWheelies"),
                air_launches: int(&record, "NumAirLaunches"),
                large_accidents: int(&record, "NumLargeAccidents"),
                peds_run_down: int(&record, "NumPedsRundown"),
                in_vehicle_seconds: int(&record, "TimeSpentInVehicle").max(0) / 1000,
            })
        })
        .collect()
}

/// Content packs present when saved (`CExtraContentSaveStructure.InstalledPackages`).
pub fn installed_packages(pso: &Pso<'_>) -> Option<u32> {
    let array = pso
        .first(h("CExtraContentSaveStructure"))?
        .array(h("InstalledPackages"))?;
    Some(array.count as u32)
}

/// `SpVehiclesDriven`: vehicle models driven, as hashes.
pub fn vehicles_driven(pso: &Pso<'_>) -> Option<u32> {
    let array = pso
        .first(h("CStatsSaveStructure"))?
        .array(h("SpVehiclesDriven"))?;
    Some(array.u32s().len() as u32)
}
