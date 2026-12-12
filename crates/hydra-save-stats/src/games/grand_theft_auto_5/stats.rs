//! The engine's stat table (`CStatsSaveStructure`): typed arrays of (NameHash, value), where
//! NameHash is the lower-case Jenkins hash of the stat name. Per-character stats carry an
//! `SP0_` (Michael), `SP1_` (Franklin) or `SP2_` (Trevor) prefix. A save holds about 3,200
//! stats; this module names about 1,600 of them and lists the rest by hash.
//!
//! Stat names and units come from nikankad/GtaVEditor `Data/StatNames.txt` (Apache-2.0,
//! names and labels only); each was confirmed by finding its hash in real saves. Times are
//! stored in milliseconds, distances in metres, money in dollars.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::pso::{Node, Pso, Value};
use super::tables::{RANGE_CHALLENGES, WEAPON_STATS, WEAPONS};
use crate::formats::rage::{joaat, joaat_lower};

/// Real saves hold about 3,200 stats; anything far above that is not a real table.
const MAX_STATS: usize = 65_536;
const MAX_OTHER_STATS: usize = 8192;
/// 2^53: the largest integer a JSON number keeps exactly.
const MAX_SAFE_INTEGER: u64 = 1 << 53;
pub const CHARACTER_PREFIXES: [&str; 3] = ["SP0_", "SP1_", "SP2_"];

#[derive(Debug, Clone, Copy)]
enum Raw {
    Int(i64),
    Wide(u64),
    Float(f32),
}

#[derive(Default)]
pub struct Stats {
    values: HashMap<u32, Raw>,
    /// Hashes in file order, so unnamed stats come out in a stable order.
    order: Vec<u32>,
}

fn id(prefix: &str, name: &str) -> u32 {
    joaat_lower(&format!("{prefix}{name}"))
}

impl Stats {
    pub fn read(pso: &Pso<'_>) -> Self {
        let mut stats = Self::default();
        let Some(table) = pso.first(joaat("CStatsSaveStructure")) else {
            return stats;
        };
        for array in [
            "IntData",
            "FloatData",
            "BoolData",
            "UInt8Data",
            "UInt16Data",
            "UInt32Data",
            "UInt64Data",
            "Int64Data",
        ] {
            let Some(entries) = table.array(joaat(array)) else {
                continue;
            };
            for entry in entries.nodes().take(MAX_STATS) {
                if stats.values.len() >= MAX_STATS {
                    break;
                }
                if let Some((hash, value)) = entry_value(&entry)
                    && stats.values.insert(hash, value).is_none()
                {
                    stats.order.push(hash);
                }
            }
        }
        stats
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    fn get(&self, prefix: &str, name: &str) -> Option<Raw> {
        self.values.get(&id(prefix, name)).copied()
    }

    pub fn int(&self, prefix: &str, name: &str) -> Option<i64> {
        match self.get(prefix, name)? {
            Raw::Int(value) => Some(value),
            Raw::Wide(value) => i64::try_from(value).ok(),
            Raw::Float(_) => None,
        }
    }

    /// Millisecond counters as whole seconds.
    pub fn secs(&self, prefix: &str, name: &str) -> Option<i64> {
        match self.get(prefix, name)? {
            Raw::Float(value) if value.is_finite() => {
                Some((f64::from(value).max(0.0) / 1000.0) as i64)
            }
            Raw::Float(_) => None,
            _ => self.int(prefix, name).map(|ms| ms.max(0) / 1000),
        }
    }

    pub fn ms(&self, prefix: &str, name: &str) -> Option<i64> {
        self.int(prefix, name)
    }

    pub fn float(&self, prefix: &str, name: &str) -> Option<f64> {
        match self.get(prefix, name)? {
            Raw::Float(value) if value.is_finite() => Some(round(f64::from(value), 1000.0)),
            _ => None,
        }
    }

    /// Distances in metres, to the centimetre.
    pub fn meters(&self, prefix: &str, name: &str) -> Option<f64> {
        match self.get(prefix, name)? {
            Raw::Float(value) if value.is_finite() => Some(round(f64::from(value), 100.0)),
            _ => None,
        }
    }

    /// A stat that stores a model, weapon or station hash.
    pub fn hash(&self, prefix: &str, name: &str) -> Option<u32> {
        match self.get(prefix, name)? {
            Raw::Int(value) => Some(value as u32),
            _ => None,
        }
    }

    pub fn flag(&self, prefix: &str, name: &str) -> Option<bool> {
        self.int(prefix, name).map(|value| value != 0)
    }

    /// A packed bitset stat.
    pub fn bits(&self, prefix: &str, name: &str) -> Option<u64> {
        match self.get(prefix, name)? {
            Raw::Wide(value) => Some(value),
            Raw::Int(value) => Some(value as u64),
            Raw::Float(_) => None,
        }
    }

    /// Non-zero stats whose names this module does not know, by hash.
    pub fn others(&self, known: &HashSet<u32>) -> Vec<RawStat> {
        self.order
            .iter()
            .filter(|hash| !known.contains(hash))
            .filter_map(|&hash| {
                let mut stat = RawStat {
                    id: hash,
                    value: None,
                    float: None,
                    hex: None,
                };
                match *self.values.get(&hash)? {
                    Raw::Int(0) | Raw::Wide(0) => return None,
                    Raw::Int(value) => stat.value = Some(value),
                    // JSON numbers lose precision past 2^53; big 64-bit stats are bitsets.
                    Raw::Wide(value) if value < MAX_SAFE_INTEGER => stat.value = Some(value as i64),
                    Raw::Wide(value) => stat.hex = Some(format!("{value:016x}")),
                    Raw::Float(value) if value == 0.0 || !value.is_finite() => return None,
                    Raw::Float(value) => stat.float = Some(round(f64::from(value), 1000.0)),
                }
                Some(stat)
            })
            .take(MAX_OTHER_STATS)
            .collect()
    }
}

fn round(value: f64, scale: f64) -> f64 {
    (value * scale).round() / scale
}

const NAME_HASH: u32 = joaat("NameHash");
const DATA: u32 = joaat("Data");
const DATA_HIGH: u32 = joaat("DataHigh");
const DATA_LOW: u32 = joaat("DataLow");

fn entry_value(entry: &Node<'_, '_>) -> Option<(u32, Raw)> {
    let hash = entry.int(NAME_HASH)? as u32;
    if let (Some(high), Some(low)) = (entry.int(DATA_HIGH), entry.int(DATA_LOW)) {
        let value = ((high as u64 & 0xffff_ffff) << 32) | (low as u64 & 0xffff_ffff);
        return Some((hash, Raw::Wide(value)));
    }
    Some(match entry.value(DATA)? {
        Value::Int(value) => (hash, Raw::Int(value)),
        Value::Float(value) => (hash, Raw::Float(value)),
    })
}

/// A stat this module has no name for.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RawStat {
    /// Lower-case Jenkins hash of the stat name.
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub float: Option<f64>,
    /// 64-bit values too big for a JSON number, as 16 hex digits.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub hex: Option<String>,
}

macro_rules! field_type {
    (int) => {
        i64
    };
    (secs) => {
        i64
    };
    (ms) => {
        i64
    };
    (float) => {
        f64
    };
    (meters) => {
        f64
    };
    (hash) => {
        u32
    };
    (flag) => {
        bool
    };
}

/// A serde struct whose fields are each one named stat, read through `Stats::$conv` with the
/// caller's prefix (`SPn_` for per-character groups, empty for game-wide ones).
macro_rules! stat_group {
    ($(#[$meta:meta])* $name:ident {
        $( $(#[$fmeta:meta])* $field:ident : $conv:ident ( $stat:literal ) ),* $(,)?
    }) => {
        $(#[$meta])*
        #[derive(Debug, Default, Serialize)]
        #[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            $(
                $(#[$fmeta])*
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $field: Option<field_type!($conv)>,
            )*
        }

        impl $name {
            pub const NAMES: &[&str] = &[$($stat),*];

            pub fn read(stats: &Stats, prefix: &str) -> Option<Self> {
                let group = Self {
                    $( $field: stats.$conv(prefix, $stat), )*
                };
                let any = false $( || group.$field.is_some() )*;
                any.then_some(group)
            }
        }
    };
}

stat_group! {
    /// Money per character, in dollars.
    MoneyStats {
        /// TOTAL_CASH: cash in hand. The game caps it at 2,147,483,647.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cash: int("TOTAL_CASH"),
        /// TOTAL_CASH_EARNED: wraps below zero when an overflow happens (cheated saves).
        #[cfg_attr(feature = "schemas", schemars(range(min = -2147483648i64, max = 2147483647)))]
        earned: int("TOTAL_CASH_EARNED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent: int("MONEY_TOTAL_SPENT"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        earned_from_missions: int("MONEY_MADE_FROM_MISSIONS"),
        /// Cash taken from people on the street.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        taken_from_peds: int("MONEY_MADE_FROM_RANDOM_PEDS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        picked_up: int("MONEY_PICKED_UP_ON_STREET"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_car_mods: int("MONEY_SPENT_CAR_MODS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_tattoos: int("MONEY_SPENT_ON_TATTOOS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_haircuts: int("MONEY_SPENT_ON_HAIRDOS"),
        /// Spent buying businesses.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_property: int("MONEY_SPENT_PROPERTY"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_clothes_shops: int("MONEY_SPENT_IN_CLOTHES"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_clothes: int("SP_MONEY_SPENT_ON_CLOTHES"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_strip_clubs: int("MONEY_SPENT_IN_STRIP_CLUBS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_taxis: int("MONEY_SPENT_ON_TAXIS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_cop_bribes: int("MONEY_SPENT_IN_COP_BRIBES"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_healthcare: int("MONEY_SPENT_ON_HEALTHCARE"),
        /// Spent at Ammu-Nation.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_guns: int("MONEY_SPENT_IN_BUYING_GUNS"),
        /// Spent on weapons, weapon mods and ammo.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_weapons: int("SP_MONEY_SPENT_ON_WEAPONS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spent_vehicles: int("SP_MONEY_SPENT_ON_VEHICLES"),
    }
}

stat_group! {
    /// The seven skills and the special ability, each 0 to 100 in the pause menu. `*MaxedAt`
    /// is this character's playtime (seconds) when the skill reached 100; only set once it
    /// has (checked: never above the character's playtime in any corpus save).
    SkillStats {
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
        stamina: int("STAMINA"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
        shooting: int("SHOOTING_ABILITY"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
        strength: int("STRENGTH"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
        stealth: int("STEALTH_ABILITY"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
        flying: int("FLYING_ABILITY"),
        /// WHEELIE_ABILITY: the Driving skill.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
        driving: int("WHEELIE_ABILITY"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
        lung_capacity: int("LUNG_CAPACITY"),
        /// SPECIAL_ABILITY_UNLOCKED: the special ability skill (bar length).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
        special_ability: int("SPECIAL_ABILITY_UNLOCKED"),
        /// SPECIAL_ABILITY: the meter's charge when saved (0 to 30 in the corpus).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
        special_ability_meter: int("SPECIAL_ABILITY"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        special_ability_uses: int("SPECIAL_ABILITY_ACTIVE_NUM"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        special_ability_seconds: secs("SPECIAL_ABILITY_ACTIVE_TIME"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483)))]
        stamina_maxed_at: secs("STAMINA_MAXED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483)))]
        shooting_maxed_at: secs("SHOOTING_ABILITY_MAXED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483)))]
        strength_maxed_at: secs("STRENGTH_MAXED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483)))]
        stealth_maxed_at: secs("STEALTH_ABILITY_MAXED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483)))]
        flying_maxed_at: secs("FLYING_ABILITY_MAXED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483)))]
        driving_maxed_at: secs("WHEELIE_ABILITY_MAXED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483)))]
        lung_capacity_maxed_at: secs("LUNG_CAPACITY_MAXED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483)))]
        special_ability_maxed_at: secs("SPECIAL_ABILITY_MAXED"),
    }
}

stat_group! {
    CombatStats {
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        kills: int("KILLS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        headshots: int("HEADSHOTS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        armed_kills: int("KILLS_ARMED"),
        /// Sanity bound: save editors write 2^28 - 1 here (the story has a few dozen
        /// stealth chances), so this flags edited saves.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000000)))]
        stealth_kills: int("KILLS_STEALTH"),
        /// KILLS_IN_FREE_AIM, which the game stores as a float.
        free_aim_kills: float("KILLS_IN_FREE_AIM"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        melee_counters: int("SUCCESSFUL_COUNTERS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        shots: int("SHOTS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        hits: int("HITS"),
        /// WEAPON_ACCURACY: percent on real saves; edited saves reach millions.
        accuracy: float("WEAPON_ACCURACY"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        mission_hits: int("HITS_MISSION"),
        /// Sanity bound: save editors write 2^28 - 1 here.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000000)))]
        ped_and_vehicle_hits: int("HITS_PEDS_VEHICLES"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        drive_by_kills: int("DB_KILLS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        drive_by_headshots: int("DB_HEADSHOTS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        drive_by_shots: int("DB_SHOTS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        drive_by_hits: int("DB_HITS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        drive_by_seconds: secs("DB_SHOTTIME"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        passenger_drive_by_kills: int("PASS_DB_KILLS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        passenger_drive_by_headshots: int("PASS_DB_HEADSHOTS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        passenger_drive_by_shots: int("PASS_DB_SHOTS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        passenger_drive_by_hits: int("PASS_DB_HITS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        passenger_drive_by_seconds: secs("PASS_DB_SHOTTIME"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        explosives_used: int("EXPLOSIVES_USED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        explosive_shots: int("EXPLOSIVE_DAMAGE_SHOTS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        explosive_hits: int("EXPLOSIVE_DAMAGE_HITS"),
        /// FAVORITE_WEAPON: lower-case Jenkins hash of the weapon name (e.g. WEAPON_PISTOL).
        favorite_weapon: hash("FAVORITE_WEAPON"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        favorite_weapon_seconds: secs("FAVORITE_WEAPON_HELDTIME"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        extinguisher_seconds: secs("EXTINGUISHER_HELDTIME"),
    }
}

stat_group! {
    CrimeStats {
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        busted: int("BUSTED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        times_wanted: int("NO_TIMES_WANTED_LEVEL"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        stars_attained: int("STARS_ATTAINED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        stars_evaded: int("STARS_EVADED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        five_star_seconds: secs("TOTAL_TIME_MAX_STARS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        chase_seconds: secs("TOTAL_CHASE_TIME"),
        longest_chase_seconds: secs("LONGEST_CHASE_TIME"),
        last_chase_seconds: secs("LAST_CHASE_TIME"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cops_killed: int("KILLS_COP"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        swat_killed: int("KILLS_SWAT"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        innocents_killed: int("KILLS_INNOCENTS"),
        /// TOTAL_LEGITIMATE_KILLS: kills of mission targets.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        legitimate_kills: int("TOTAL_LEGITIMATE_KILLS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        kills_by_others: int("KILLS_BY_OTHERS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        kills_since_checkpoint: int("KILLS_SINCE_LAST_CHECKPOINT"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        kills_since_safehouse: int("KILLS_SINCE_SAFEHOUSE_VISIT"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
        longest_killing_spree: int("LONGEST_KILLING_SPREE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        longest_killing_spree_seconds: secs("LONGEST_KILLING_SPREE_TIME"),
        /// Most cops killed in one rampage.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spree_cops_killed: int("COPS_KILLS_ON_SPREE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spree_peds_killed: int("PEDS_KILLS_ON_SPREE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spree_vehicles_destroyed: int("VEHICLES_DESTROYED_ON_SPREE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spree_cop_vehicles_destroyed: int("COP_VEHI_DESTROYED_ON_SPREE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        spree_tanks_destroyed: int("TANKS_DESTROYED_ON_SPREE"),
    }
}

stat_group! {
    /// Life, time and on-foot stats per character.
    GeneralStats {
        /// TOTAL_PLAYING_TIME: time played as this character. The three add up to PLAYING_TIME.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        playtime_seconds: secs("TOTAL_PLAYING_TIME"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        longest_session_seconds: secs("LONGEST_PLAYING_TIME"),
        /// TOTAL_SWITCHES: times the player switched to this character.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        switches_to: int("TOTAL_SWITCHES"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        missions_passed: int("MISSIONS_PASSED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        missions_failed: int("MISSIONS_FAILED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        deaths: int("DEATHS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        deaths_in_missions: int("DIED_IN_MISSION"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        deaths_drowning: int("DIED_IN_DROWNING"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        deaths_drowning_in_vehicle: int("DIED_IN_DROWNINGINVEHICLE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        deaths_explosion: int("DIED_IN_EXPLOSION"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        deaths_fall: int("DIED_IN_FALL"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        deaths_fire: int("DIED_IN_FIRE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        deaths_road: int("DIED_IN_ROAD"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        manual_saves: int("MANUAL_SAVED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        autosaves: int("AUTO_SAVED"),
        /// TIMES_CHEATED: cheat codes entered.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        times_cheated: int("TIMES_CHEATED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        times_drunk: int("SP_NUM_TIMES_DRUNK"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        photos_taken: int("NO_PHOTOS_TAKEN"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        lap_dances: int("LAP_DANCED_BOUGHT"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        fires_started: int("FIRES_STARTED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        fires_extinguished: int("FIRES_EXTINGUISHED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        weapon_pickups: int("NUM_WEAPON_PICKUPS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        health_pickups: int("NUM_HEALTH_PICKUPS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        armour_pickups: int("NUM_ARMOUR_PICKUPS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        ammo_pickups: int("NUM_AMMO_PICKUPS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cover_taken: int("ENTERED_COVER"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cover_shots: int("ENTERED_COVER_AND_SHOT"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        cover_seconds: secs("TIME_IN_COVER"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        crouched: int("CROUCHED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        crouched_shots: int("CROUCHED_AND_SHOT"),
        walk_meters: meters("DIST_WALKING"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        walk_seconds: secs("TIME_WALKING"),
        stealth_walk_meters: meters("DIST_WALK_ST"),
        /// Sanity bound of 100,000 km: save editors write 2^28 here.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000000)))]
        run_meters: meters("DIST_RUNNING"),
        swim_meters: meters("DIST_SWIMMING"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        swim_seconds: secs("TIME_SWIMMING"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        in_water_seconds: secs("TIME_IN_WATER"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        not_drowning_in_water_seconds: secs("TIME_NOTDROWNINWATER"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        underwater_seconds: secs("TIME_UNDERWATER"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        total_underwater_seconds: secs("TOTAL_TIME_UNDERWATER"),
        longest_skydive_meters: meters("LONGEST_SKYDIVE"),
        longest_survived_fall_meters: meters("LONGEST_SURVIVED_FREEFALL"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        longest_cinematic_drive_seconds: secs("LONGEST_CAM_TIME_DRIVING"),
    }
}

stat_group! {
    /// Driving, flying and vehicle destruction per character. Distances in metres, speeds in
    /// metres per second, short records in milliseconds.
    VehicleStats {
        car_meters: meters("DIST_CAR"),
        car_driven_meters: meters("DIST_DRIVING_CAR"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        car_seconds: secs("TIME_DRIVING_CAR"),
        bike_meters: meters("DIST_BIKE"),
        bike_driven_meters: meters("DIST_DRIVING_BIKE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        bike_seconds: secs("TIME_DRIVING_BIKE"),
        bicycle_meters: meters("DIST_BICYCLE"),
        bicycle_driven_meters: meters("DIST_DRIVING_BICYCLE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        bicycle_seconds: secs("TIME_DRIVING_BICYCLE"),
        quad_bike_meters: meters("DIST_QUADBIKE"),
        quad_bike_driven_meters: meters("DIST_DRIVING_QUADBIKE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        quad_bike_seconds: secs("TIME_DRIVING_QUADBIKE"),
        boat_meters: meters("DIST_BOAT"),
        boat_driven_meters: meters("DIST_DRIVING_BOAT"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        boat_seconds: secs("TIME_DRIVING_BOAT"),
        submarine_meters: meters("DIST_SUBMARINE"),
        submarine_driven_meters: meters("DIST_DRIVING_SUBMARINE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        submarine_seconds: secs("TIME_DRIVING_SUBMARINE"),
        heli_meters: meters("DIST_HELI"),
        heli_flown_meters: meters("DIST_DRIVING_HELI"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        heli_seconds: secs("TIME_DRIVING_HELI"),
        plane_meters: meters("DIST_PLANE"),
        plane_flown_meters: meters("DIST_DRIVING_PLANE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        plane_seconds: secs("TIME_DRIVING_PLANE"),
        /// FLIGHT_TIME: time airborne in any vehicle.
        flight_seconds: secs("FLIGHT_TIME"),
        /// Sanity bound: save editors write 2^28 - 1 here.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000000)))]
        plane_landings: int("PLANE_LANDINGS"),
        taxi_passenger_meters: meters("DIST_AS_PASSENGER_TAXI"),
        taxi_skipped_meters: meters("SKIPDIST_AS_PASSENGER_TAXI"),
        train_passenger_meters: meters("DIST_AS_PASSENGER_TRAIN"),
        fastest_speed: float("FASTEST_SPEED"),
        average_speed: float("AVERAGE_SPEED"),
        /// TOP_SPEED_CAR: model hash of the car that reached the fastest speed.
        fastest_car_model: hash("TOP_SPEED_CAR"),
        longest_drive_without_crash_meters: meters("LONGEST_DRIVE_NOCRASH"),
        longest_two_wheels_meters: meters("LONGEST_2WHEEL_DIST"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
        longest_two_wheels_ms: ms("LONGEST_2WHEEL_TIME"),
        longest_wheelie_meters: meters("LONGEST_WHEELIE_DIST"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
        longest_wheelie_ms: ms("LONGEST_WHEELIE_TIME"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        total_wheelie_seconds: secs("TOTAL_WHEELIE_TIME"),
        longest_stoppie_meters: meters("LONGEST_STOPPIE_DIST"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
        longest_stoppie_ms: ms("LONGEST_STOPPIE_TIME"),
        farthest_jump_meters: meters("FARTHEST_JUMP_DIST"),
        highest_jump_meters: meters("HIGHEST_JUMP_REACHED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        most_flips_in_one_jump: int("MOST_FLIPS_IN_ONE_JUMP"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        most_spins_in_one_jump: int("MOST_SPINS_IN_ONE_JUMP"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        air_launches: int("NUMBER_OF_AIR_LAUNCHES"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        air_launches_over_5s: int("AIR_LAUNCHES_OVER_5S"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        air_launches_over_5m: int("AIR_LAUNCHES_OVER_5M"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        air_launches_over_40m: int("AIR_LAUNCHES_OVER_40M"),
        /// HIGHEST_SKITTLES: most people knocked down at once.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        most_peds_run_down: int("HIGHEST_SKITTLES"),
        /// Sanity bound: save editors write 2^28 - 1 here.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000000)))]
        near_misses: int("NUMBER_NEAR_MISS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        bailed_out: int("BAILED_FROM_VEHICLE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        thrown_through_windscreen: int("THROWNTHROUGH_WINDSCREEN"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        large_accidents: int("LARGE_ACCIDENTS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        car_crashes: int("NUMBER_CRASHES_CARS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        bike_crashes: int("NUMBER_CRASHES_BIKES"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        quad_bike_crashes: int("NUMBER_CRASHES_QUADBIKES"),
        car_damage: float("TOTAL_DAMAGE_CARS"),
        bike_damage: float("TOTAL_DAMAGE_BIKES"),
        quad_bike_damage: float("TOTAL_DAMAGE_QUADBIKES"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cars_stolen: int("NUMBER_STOLEN_CARS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cop_vehicles_stolen: int("NUMBER_STOLEN_COP_VEHICLE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        bikes_stolen: int("NUMBER_STOLEN_BIKES"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        bicycles_stolen: int("NUMBER_STOLEN_BICYCLES"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        quad_bikes_stolen: int("NUMBER_STOLEN_QUADBIKES"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        boats_stolen: int("NUMBER_STOLEN_BOATS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        helis_stolen: int("NUMBER_STOLEN_HELIS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        planes_stolen: int("NUMBER_STOLEN_PLANES"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cars_wrecked: int("CARS_WRECKED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cop_cars_wrecked: int("CARS_COPS_WRECKED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cars_exploded: int("CARS_EXPLODED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cop_cars_exploded: int("CARS_COPS_EXPLODED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        bikes_exploded: int("BIKES_EXPLODED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        bicycles_exploded: int("BICYCLE_EXPLODED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        quad_bikes_exploded: int("QUADBIKE_EXPLODED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        boats_exploded: int("BOATS_EXPLODED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        submarines_exploded: int("SUBMARINE_EXPLODED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        helis_exploded: int("HELIS_EXPLODED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        planes_exploded: int("PLANES_EXPLODED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        trains_exploded: int("TRAIN_EXPLODED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        tires_shot: int("TIRES_POPPED_BY_GUNSHOT"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cars_repaired: int("NO_CARS_REPAIR"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        vehicles_resprayed: int("VEHICLES_SPRAYED"),
    }
}

stat_group! {
    /// Game-wide progress and time counters.
    ProgressStats {
        /// TOTAL_PROGRESS_MADE: the pause menu's 100% completion.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
        completion_percent: float("TOTAL_PROGRESS_MADE"),
        /// PLAYING_TIME: time played on this save, all characters.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        playtime_seconds: secs("PLAYING_TIME"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        last_session_seconds: secs("LAST_PLAYING_TIME"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        first_person_seconds: secs("FIRST_PERSON_CAM_TIME"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9007199254740i64)))]
        third_person_seconds: secs("THIRD_PERSON_CAM_TIME"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        stealth_seconds: secs("STEALTH_TIME"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
        stock_market_seconds: secs("TIME_SPENT_ON_STOCKMARKET"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483)))]
        phone_sleep_seconds: secs("SP_CELLPHONE_SLEEP_TIME"),
        /// NUM_GOLD_MEDALS_OBTAINED: story missions finished with a gold medal.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        mission_gold_medals: int("NUM_GOLD_MEDALS_OBTAINED"),
        /// NUM_DISCIPLINE_GOLD_EARNED: activities finished with a gold medal.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        activity_gold_medals: int("NUM_DISCIPLINE_GOLD_EARNED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        missions_skipped: int("TIMES_MISSION_SKIPPED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cutscenes_watched: int("CUTSCENES_WATCHED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cutscenes_skipped: int("CUTSCENES_SKIPPED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        mocap_cutscenes_watched: int("MOCAP_CUTSCENE_WATCHED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        mocap_cutscenes_skipped: int("MOCAP_CUTSCENE_SKIPPED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        character_switches: int("SP_TOTAL_SWITCHES"),
        /// Switches outside missions.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        free_switches: int("SP_AMBIENT_SWITCH_COUNT"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        vehicle_models_driven: int("SP_VEHICLE_MODELS_DRIVEN"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        rampages_completed: int("NUM_RAMPAGES_COMPLETED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        stock_car_races_completed: int("NUM_STOCK_RACES_COMPLETED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        trafficking_completed: int("NUM_TRAFFICKING_COMPLETED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        epsilon_steps: int("NUM_EPSILON_STEP"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        taxi_rides: int("SP_NUMBER_OF_TAXIS_USED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        chop_walks: int("SP_CHOP_WALK_DONE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        car_app_orders: int("SP_CAR_APP_ORDER_COUNT"),
        /// NUM_CASH_SPENT: dollars spent by all three characters.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        cash_spent: int("NUM_CASH_SPENT"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        stranger_wallets_recovered: int("RC_WALLETS_RECOVERED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        stranger_wallets_returned: int("RC_WALLETS_RETURNED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        event_wallets_recovered: int("RE_WALLETS_RECOVERED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        event_wallets_returned: int("RE_WALLETS_RETURNED"),
        /// SP_MOST_FAVORITE_STATION: lower-case hash of the radio station name.
        favorite_station: hash("SP_MOST_FAVORITE_STATION"),
        least_favorite_station: hash("SP_LEAST_FAVORITE_STATION"),
    }
}

stat_group! {
    /// Safehouse activities and hangouts, game-wide.
    LeisureStats {
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        beers: int("NUM_SH_BEER_DRUNK"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        bong_hits: int("NUM_SH_BONG_SMOKED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        sofa_sits: int("NUM_SH_SOFA_USED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        sofa_smokes: int("NUM_SH_SOFA_SMOKED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        tv_watched: int("NUM_SH_TV_WATCHED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        wine: int("NUM_SH_WINE_DRANK"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        wheatgrass: int("NUM_SH_WHEATGRASS"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        whiskey: int("NUM_SH_WHISKEY"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        gas_huffed: int("NUM_SH_GAS_HUFFED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        mr_raspberry_jam: int("NUM_SH_MR_JAM_USED"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        michael_asked_franklin: int("TIMES_M_INIT_F_BBUDDY"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        michael_asked_trevor: int("TIMES_M_INIT_T_BBUDDY"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        franklin_asked_michael: int("TIMES_F_INIT_M_BBUDDY"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        franklin_asked_trevor: int("TIMES_F_INIT_T_BBUDDY"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        trevor_asked_michael: int("TIMES_T_INIT_M_BBUDDY"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        trevor_asked_franklin: int("TIMES_T_INIT_F_BBUDDY"),
    }
}

stat_group! {
    /// Collectible counters the game keeps in stats (the script bitsets are in
    /// `collectibles`). Totals: 50, 50, 10, 30, 30, 27, 50, 20, 15, 50, 15.
    CollectibleStats {
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
        letter_scraps: int("NUM_HIDDEN_PACKAGES_0"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
        spaceship_parts: int("NUM_HIDDEN_PACKAGES_1"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
        epsilon_tracts: int("NUM_HIDDEN_PACKAGES_2"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 30)))]
        nuclear_waste: int("NUM_HIDDEN_PACKAGES_3"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 30)))]
        submarine_pieces: int("NUM_HIDDEN_PACKAGES_4"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 27)))]
        peyote: int("NUM_HIDDEN_PACKAGES_5"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
        monkey_mosaics: int("NUM_HIDDEN_PACKAGES_6"),
        /// Wildlife photography challenge (20 animals, added in the 2014 re-release).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
        wildlife_photos: int("NUM_HIDDEN_PACKAGES_7"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
        for_sale_signs: int("NUM_DESTROYED_SIGNS_0"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
        bridges_flown_under: int("SP_UNDER_THE_BRIDGE_COUNT"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
        knife_flights: int("SP_KNIFE_FLIGHTS_COUNT"),
    }
}

/// One weapon's stats for one character.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponStat {
    /// The stat prefix, lower-cased (`pistol`, `buzzard_rocket`...).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub kills: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub deaths: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub shots: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub hits: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub headshots: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
    pub held_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967)))]
    pub drive_by_held_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub ammo_bought: Option<i64>,
}

/// Every weapon with at least one non-zero stat, in the table order.
pub fn weapons(stats: &Stats, prefix: &str) -> Vec<WeaponStat> {
    WEAPONS
        .iter()
        .filter_map(|weapon| {
            let name = |suffix: &str| format!("{weapon}{suffix}");
            let [kills, deaths, shots, hits, headshots, held, db_held, ammo] =
                WEAPON_STATS.map(name);
            let stat = WeaponStat {
                id: weapon.to_ascii_lowercase(),
                kills: stats.int(prefix, &kills),
                deaths: stats.int(prefix, &deaths),
                shots: stats.int(prefix, &shots),
                hits: stats.int(prefix, &hits),
                headshots: stats.int(prefix, &headshots),
                held_seconds: stats.secs(prefix, &held),
                drive_by_held_seconds: stats.secs(prefix, &db_held),
                ammo_bought: stats.int(prefix, &ammo),
            };
            [
                stat.kills,
                stat.deaths,
                stat.shots,
                stat.hits,
                stat.headshots,
                stat.held_seconds,
                stat.drive_by_held_seconds,
                stat.ammo_bought,
            ]
            .iter()
            .any(|value| value.is_some_and(|value| value != 0))
            .then_some(stat)
        })
        .collect()
}

/// A shooting range challenge high score.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RangeScore {
    /// `pist1`...`rg4`: weapon class and challenge number.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z]{2,4}[1-4]$")))]
    pub challenge: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub high_score: i64,
}

/// Challenges with a high score above zero.
pub fn shooting_range(stats: &Stats, prefix: &str) -> Vec<RangeScore> {
    RANGE_CHALLENGES
        .iter()
        .filter_map(|challenge| {
            let high_score = stats.int(prefix, &format!("MG_RANGE_{challenge}_HISCORE"))?;
            (high_score != 0).then(|| RangeScore {
                challenge: challenge.to_ascii_lowercase(),
                high_score,
            })
        })
        .collect()
}

/// Business stats, keyed by the PROP_* code.
pub struct PropertyStats {
    pub bought: Option<bool>,
    pub earned: Option<i64>,
    pub missions: Option<i64>,
}

pub fn property(stats: &Stats, code: &str) -> PropertyStats {
    PropertyStats {
        bought: stats.flag("", &format!("PROP_BOUGHT_{code}")),
        earned: stats.int("", &format!("PROP_EARNED_{code}")),
        missions: stats.int("", &format!("PROP_MISSIONS_{code}")),
    }
}

/// The packed story bools (`SP_PSTAT_BOOL0`..`8`): bool index `i` is bit `(i - 705) % 64`
/// of `SP_PSTAT_BOOL<(i - 705) / 64>`.
pub fn packed_bool(stats: &Stats, index: usize) -> Option<bool> {
    let offset = index.checked_sub(705)?;
    let word = stats.bits("", &format!("SP_PSTAT_BOOL{}", offset / 64))?;
    Some(word >> (offset % 64) & 1 != 0)
}

/// Every stat hash this module names, so the rest can be listed raw.
pub fn known_ids() -> HashSet<u32> {
    let mut known = HashSet::new();
    let per_character: [&[&str]; 6] = [
        MoneyStats::NAMES,
        SkillStats::NAMES,
        CombatStats::NAMES,
        CrimeStats::NAMES,
        GeneralStats::NAMES,
        VehicleStats::NAMES,
    ];
    for prefix in CHARACTER_PREFIXES {
        for name in per_character.iter().flat_map(|names| names.iter()) {
            known.insert(id(prefix, name));
        }
        for weapon in WEAPONS {
            for suffix in WEAPON_STATS {
                known.insert(id(prefix, &format!("{weapon}{suffix}")));
            }
        }
        for challenge in RANGE_CHALLENGES {
            known.insert(id(prefix, &format!("MG_RANGE_{challenge}_HISCORE")));
        }
        for name in super::loadout::UNLOCK_STATS {
            known.insert(id(prefix, name));
        }
    }
    let global: [&[&str]; 3] = [
        ProgressStats::NAMES,
        LeisureStats::NAMES,
        CollectibleStats::NAMES,
    ];
    for name in global.iter().flat_map(|names| names.iter()) {
        known.insert(id("", name));
    }
    for (_, code) in super::tables::PROPERTIES {
        if let Some(code) = code {
            for kind in ["BOUGHT", "EARNED", "MISSIONS"] {
                known.insert(id("", &format!("PROP_{kind}_{code}")));
            }
        }
    }
    for mission in super::tables::MISSIONS {
        known.insert(id("", &format!("FL_CO_{mission}")));
    }
    for word in 0..9 {
        known.insert(id("", &format!("SP_PSTAT_BOOL{word}")));
    }
    known
}
