//! The engine's stat table (`CStatsSaveStructure`): typed arrays of (StatId, value) where a
//! StatId is a base hash and a permutation hash (0 when the stat has none), both the
//! lower-case Jenkins hash of the stat's script name. The game keeps thousands of them; this
//! module names the ones the Stats menu, the completion formula and leaderboards use.
//!
//! Stat names come from the build 1491.50 decompiled scripts (Halen84/RDR3-Decompiled-Scripts,
//! names only) and femga/rdr3_discoveries `AI/EVENTS/stat_values.lua` (names only); each was
//! confirmed by finding its hash in real saves. Units: money in cents, durations stored in
//! milliseconds, distances in metres, fish weights in pounds.

use std::collections::HashMap;

use serde::Serialize;

use crate::formats::rage::{Frame, Obj, joaat, joaat_lower};

/// Real saves hold about 3,000 stats; anything far above that is not a real table.
const MAX_STATS: usize = 65_536;

#[derive(Debug, Clone, Copy)]
enum Value {
    Int(i64),
    Float(f64),
}

#[derive(Default)]
pub struct Stats {
    values: HashMap<(u32, u32), Value>,
}

const STAT_ID: u32 = joaat("statId");
const BASE_ID: u32 = joaat("BaseId");
const PERMUTATION_ID: u32 = joaat("PermutationId");
const DATA: u32 = joaat("Data");
const DATA_HIGH: u32 = joaat("DataHigh");
const DATA_LOW: u32 = joaat("DataLow");

impl Stats {
    pub fn read(frame: &Frame<'_>) -> Option<Self> {
        let table = frame.first(joaat("CStatsSaveStructure"))?;
        let mut values = HashMap::new();
        for (array, kind) in [
            ("IntData", Kind::Number),
            ("FloatData", Kind::Float),
            ("BoolData", Kind::Number),
            ("UInt8Data", Kind::Number),
            ("UInt16Data", Kind::Number),
            ("UInt32Data", Kind::Number),
            ("UInt64Data", Kind::Wide),
            ("Int64Data", Kind::Wide),
        ] {
            let Some(entries) = table.array(joaat(array)) else {
                continue;
            };
            for entry in entries.objs().take(MAX_STATS) {
                let Some(id) = entry.obj(STAT_ID) else {
                    continue;
                };
                let (Some(base), Some(permutation)) = (id.u32(BASE_ID), id.u32(PERMUTATION_ID))
                else {
                    continue;
                };
                if let Some(value) = kind.read(&entry) {
                    values.entry((base, permutation)).or_insert(value);
                }
                if values.len() >= MAX_STATS {
                    break;
                }
            }
        }
        (!values.is_empty()).then_some(Self { values })
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn int(&self, base: u32, permutation: u32) -> Option<i64> {
        match self.values.get(&(base, permutation))? {
            Value::Int(value) => Some(*value),
            Value::Float(_) => None,
        }
    }

    /// Unix seconds; earlier than the PC release means unset.
    pub fn timestamp(&self, base: u32, permutation: u32) -> Option<i64> {
        self.int(base, permutation)
            .filter(|&seconds| seconds >= i64::from(super::container::MIN_TIMESTAMP))
    }

    /// Millisecond counters as whole seconds.
    pub fn secs(&self, base: u32, permutation: u32) -> Option<i64> {
        self.int(base, permutation).map(|ms| ms.max(0) / 1000)
    }

    pub fn float(&self, base: u32, permutation: u32) -> Option<f64> {
        match self.values.get(&(base, permutation))? {
            Value::Float(value) => Some((value * 1000.0).round() / 1000.0),
            Value::Int(_) => None,
        }
    }

    /// A stat that stores a hash in a signed int, as the unsigned hash.
    pub fn hash(&self, base: u32, permutation: u32) -> Option<u32> {
        self.int(base, permutation).map(|value| value as u32)
    }

    /// Integer values of one base stat, keyed by permutation (species, weapon, item...).
    pub fn ints_by_permutation(&self, base: u32) -> HashMap<u32, i64> {
        self.values
            .iter()
            .filter_map(|(&(stat, permutation), value)| match value {
                Value::Int(value) if stat == base && permutation != 0 => {
                    Some((permutation, *value))
                }
                _ => None,
            })
            .collect()
    }

    /// Float values of one base stat, keyed by permutation, rounded like `float`.
    pub fn floats_by_permutation(&self, base: u32) -> HashMap<u32, f64> {
        self.values
            .iter()
            .filter_map(|(&(stat, permutation), value)| match value {
                Value::Float(value) if stat == base && permutation != 0 => {
                    Some((permutation, (value * 1000.0).round() / 1000.0))
                }
                _ => None,
            })
            .collect()
    }

    /// Float distances as whole metres.
    pub fn meters(&self, base: u32, permutation: u32) -> Option<i64> {
        self.float(base, permutation)
            .map(|value| value.round() as i64)
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Number,
    Float,
    Wide,
}

impl Kind {
    fn read(self, entry: &Obj<'_, '_>) -> Option<Value> {
        Some(match self {
            Kind::Number => Value::Int(entry.number(DATA)?),
            Kind::Float => Value::Float(f64::from(entry.f32(DATA)?)),
            Kind::Wide => {
                let high = u64::from(entry.u32(DATA_HIGH)?);
                let low = u64::from(entry.u32(DATA_LOW)?);
                Value::Int(i64::try_from((high << 32) | low).ok()?)
            }
        })
    }
}

macro_rules! field_type {
    (hash) => {
        u32
    };
    (int) => {
        i64
    };
    (secs) => {
        i64
    };
    (timestamp) => {
        i64
    };
    (meters) => {
        i64
    };
    (float) => {
        f64
    };
}

macro_rules! permutation {
    () => {
        0
    };
    ($name:literal) => {
        const { joaat_lower($name) }
    };
}

/// A serde struct whose fields are each one named stat, read through `Stats::$conv`.
macro_rules! stat_group {
    ($(#[$meta:meta])* $name:ident {
        $( $(#[$fmeta:meta])* $field:ident : $conv:ident ( $base:literal $(, $perm:literal)? ) ),* $(,)?
    }) => {
        $(#[$meta])*
        #[derive(Debug, Default, Serialize, schemars::JsonSchema)]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            $(
                $(#[$fmeta])*
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $field: Option<field_type!($conv)>,
            )*
        }

        impl $name {
            pub fn read(stats: &Stats) -> Option<Self> {
                let group = Self {
                    $( $field: stats.$conv(const { joaat_lower($base) }, permutation!($($perm)?)), )*
                };
                let any = false $( || group.$field.is_some() )*;
                any.then_some(group)
            }
        }
    };
}

stat_group! {
    /// Play time as the game counts it. The two camera timers add up to the total exactly.
    TimeStats {
        /// TOTAL_PLAYING_TIME: real time played on this save, the Stats menu's playing time.
        #[schemars(range(min = 0, max = 2147483647))]
        playtime_seconds: secs("TOTAL_PLAYING_TIME"),
        #[schemars(range(min = 0, max = 2147483647))]
        first_person_seconds: secs("FIRST_PERSON_CAM_TIME"),
        #[schemars(range(min = 0, max = 2147483647))]
        third_person_seconds: secs("THIRD_PERSON_CAM_TIME"),
        #[schemars(range(min = 0, max = 2147483647))]
        longest_session_seconds: secs("LONGEST_PLAYING_TIME"),
        /// TOTAL_PLAYING_GAME_TIME: probably in-game clock time that passed. The game clock
        /// runs 30x real time but stops in missions, so this is 1.5x to 40x the playtime.
        #[schemars(range(min = 0, max = 2147483647))]
        in_game_seconds: secs("TOTAL_PLAYING_GAME_TIME"),
        /// _SAVESPTIMESTAMP: Unix seconds of the save, a few seconds from the header time.
        #[schemars(range(min = 1572912000, max = 4294967295u32))]
        saved_at: timestamp("_SAVESPTIMESTAMP"),
    }
}

stat_group! {
    /// Story progress counters from the stat table.
    MissionStats {
        /// COMPLETED/missions.
        #[schemars(range(min = 0, max = 2147483647))]
        completed: int("COMPLETED", "missions"),
        /// COMPLETED/REQUIRED_MISSIONS: missions the completion formula counts (107 in all).
        #[schemars(range(min = 0, max = 107))]
        required_completed: int("COMPLETED", "REQUIRED_MISSIONS"),
        #[schemars(range(min = 0, max = 6))]
        chapter1: int("COMPLETED", "MISSIONS_CHP1"),
        #[schemars(range(min = 0, max = 22))]
        chapter2: int("COMPLETED", "MISSIONS_CHP2"),
        #[schemars(range(min = 0, max = 19))]
        chapter3: int("COMPLETED", "MISSIONS_CHP3"),
        #[schemars(range(min = 0, max = 12))]
        chapter4: int("COMPLETED", "MISSIONS_CHP4"),
        #[schemars(range(min = 0, max = 6))]
        chapter5: int("COMPLETED", "MISSIONS_CHP5"),
        #[schemars(range(min = 0, max = 18))]
        chapter6: int("COMPLETED", "MISSIONS_CHP6"),
        /// MISSIONS_CHP7: the one finale mission that ends Arthur's story.
        #[schemars(range(min = 0, max = 1))]
        finale: int("COMPLETED", "MISSIONS_CHP7"),
        #[schemars(range(min = 0, max = 8))]
        epilogue1: int("COMPLETED", "MISSIONS_CHP8"),
        #[schemars(range(min = 0, max = 15))]
        epilogue2: int("COMPLETED", "MISSIONS_CHP9"),
        /// COMPLETED/RC_STRANDS: Stranger mission strands finished.
        #[schemars(range(min = 0, max = 2147483647))]
        strangers_completed: int("COMPLETED", "RC_STRANDS"),
        #[schemars(range(min = 0, max = 2147483647))]
        bounty_strands_completed: int("COMPLETED", "RC_STRANDS_BOUNTY"),
        /// COMPLETED/RC: single Stranger missions finished (a strand holds several).
        #[schemars(range(min = 0, max = 2147483647))]
        stranger_missions_completed: int("COMPLETED", "RC"),
        #[schemars(range(min = 0, max = 2147483647))]
        progressed: int("MISSIONS_PROGRESSED"),
        /// LAST_MISSION_NAME: lower-case Jenkins hash of the last mission id (e.g. "wnt1").
        last_mission_id: hash("LAST_MISSION_NAME"),
    }
}

stat_group! {
    MoneyStats {
        #[schemars(range(min = 0, max = 4294967295u32))]
        lifetime_earned_cents: int("LIFETIME_MONEY_EARNED"),
        #[schemars(range(min = 0, max = 4294967295u32))]
        lifetime_spent_cents: int("LIFETIME_MONEY_SPENT"),
        #[schemars(range(min = 0, max = 4294967295u32))]
        shop_spent_cents: int("LIFETIME_MONEY_SPENT_IN_SHOPS"),
        /// CAREER_CASH: the stat copy of carried cash; equals `cashCents` on unedited saves.
        #[schemars(range(min = 0, max = 2147483647))]
        cash_stat_cents: int("CAREER_CASH"),
        /// GANG_SAVINGS_CASH: the camp ledger balance (mirrored by a script global).
        #[schemars(range(min = 0, max = 2147483647))]
        camp_ledger_cents: int("GANG_SAVINGS_CASH"),
        /// CAMP_FUNDS_CASH: camp funds counter; its exact meaning next to the ledger is unproven.
        #[schemars(range(min = 0, max = 2147483647))]
        camp_funds_cents: int("CAMP_FUNDS_CASH"),
        #[schemars(range(min = 0, max = 2147483647))]
        robbed_cash_cents: int("ROBBED_CASH"),
        /// LOOTED/cash: cash taken from bodies and containers.
        #[schemars(range(min = 0, max = 2147483647))]
        looted_cash_cents: int("LOOTED", "cash"),
    }
}

stat_group! {
    HonorStats {
        /// HONOR_CURRENT: -320 (lowest) to 320 (highest).
        #[schemars(range(min = -320, max = 320))]
        current: int("HONOR_CURRENT"),
        #[schemars(range(min = 0, max = 2147483647))]
        positive_total: int("HONOR_POSITIVE_TOTAL"),
        #[schemars(range(min = 0, max = 2147483647))]
        negative_total: int("HONOR_NEGATIVE_TOTAL"),
        #[schemars(range(min = 0, max = 2147483647))]
        fame: int("FAME"),
    }
}

stat_group! {
    /// Core attributes. Rank is the core level (1 to 7 here), points the XP towards it.
    AttributeStats {
        #[schemars(range(min = 0, max = 7))]
        health_rank: int("rank", "health"),
        #[schemars(range(min = 0, max = 1100))]
        health_xp: int("points", "health"),
        #[schemars(range(min = 0, max = 7))]
        stamina_rank: int("rank", "STAMINA"),
        #[schemars(range(min = 0, max = 1100))]
        stamina_xp: int("points", "STAMINA"),
        #[schemars(range(min = 0, max = 7))]
        dead_eye_rank: int("rank", "special_ability"),
        #[schemars(range(min = 0, max = 1100))]
        dead_eye_xp: int("points", "special_ability"),
    }
}

stat_group! {
    BountyStats {
        #[schemars(range(min = 0, max = 2147483647))]
        current_cents: int("BOUNTY_CURRENT"),
        #[schemars(range(min = 0, max = 2147483647))]
        highest_cents: int("HIGHEST_BOUNTY"),
        #[schemars(range(min = 0, max = 2147483647))]
        career_cents: int("BOUNTY_CAREER"),
        #[schemars(range(min = 0, max = 2147483647))]
        evaded: int("BOUNTY_EVADED"),
        #[schemars(range(min = 0, max = 2147483647))]
        times_arrested: int("BUSTED"),
    }
}

stat_group! {
    CombatStats {
        #[schemars(range(min = 0, max = 2147483647))]
        kills: int("KILLS"),
        #[schemars(range(min = 0, max = 2147483647))]
        human_kills: int("KILLS", "human"),
        #[schemars(range(min = 0, max = 2147483647))]
        animal_kills: int("KILLS", "animal"),
        #[schemars(range(min = 0, max = 2147483647))]
        enemy_kills: int("KILLS", "enemy"),
        #[schemars(range(min = 0, max = 2147483647))]
        law_kills: int("KILLS", "law"),
        #[schemars(range(min = 0, max = 2147483647))]
        headshots: int("HEADSHOTS"),
        #[schemars(range(min = 0, max = 2147483647))]
        shots: int("SHOTS"),
        #[schemars(range(min = 0, max = 2147483647))]
        hits: int("HITS"),
        #[schemars(range(min = 0, max = 2147483647))]
        misses: int("MISSES"),
        /// WEAPON_ACCURACY: percent.
        #[schemars(range(min = 0, max = 100))]
        accuracy_percent: float("WEAPON_ACCURACY"),
        #[schemars(range(min = 0, max = 2147483647))]
        deaths: int("DEATHS"),
        #[schemars(range(min = 0, max = 2147483647))]
        suicides: int("SUICIDES"),
        #[schemars(range(min = 0, max = 2147483647))]
        executions: int("EXECUTIONS"),
        #[schemars(range(min = 0, max = 2147483647))]
        disarms: int("DISARMS"),
        #[schemars(range(min = 0, max = 2147483647))]
        perfect_disarms: int("PERFECT_DISARMS"),
        #[schemars(range(min = 0, max = 2147483647))]
        knockouts: int("KNOCKOUTS"),
        #[schemars(range(min = 0, max = 2147483647))]
        melee_counters: int("MELEE_COUNTERS"),
        #[schemars(range(min = 0, max = 2147483647))]
        hatshots: int("HATSHOTS"),
        #[schemars(range(min = 0, max = 2147483647))]
        best_kill_streak: int("STREAK_BEST", "KILLS"),
        #[schemars(range(min = 0, max = 2147483647))]
        longest_kill_meters: meters("FURTHEST_KILL"),
        #[schemars(range(min = 0))]
        damage_inflicted: float("DAMAGE_INFLICTED"),
        #[schemars(range(min = 0))]
        damage_taken: float("DAMAGE_TAKEN"),
        #[schemars(range(min = 0, max = 2147483647))]
        explosives_used: int("EXPLOSIVES_USED"),
        #[schemars(range(min = 0, max = 2147483647))]
        times_lassoed_someone: int("TIMES_LASSOED"),
        #[schemars(range(min = 0, max = 2147483647))]
        times_hogtied_someone: int("TIMES_HOGTIED"),
        #[schemars(range(min = 0, max = 2147483647))]
        dead_eye_uses: int("SPECIAL_ABILITY_ACTIVE_NUM"),
        #[schemars(range(min = 0, max = 2147483647))]
        dead_eye_seconds: secs("SPECIAL_ABILITY_ACTIVE_TIME"),
        #[schemars(range(min = 0, max = 2147483647))]
        health_core_emptied: int("HEALTHCORE_EMPTY_COUNT"),
        #[schemars(range(min = 0, max = 2147483647))]
        stamina_core_emptied: int("STAMINACORE_EMPTY_COUNT"),
        #[schemars(range(min = 0, max = 2147483647))]
        dead_eye_core_emptied: int("DEADEYECORE_EMPTY_COUNT"),
        /// KILLS/gun: kills with firearms (the weapon groups below add up to it).
        #[schemars(range(min = 0, max = 2147483647))]
        gun_kills: int("KILLS", "gun"),
        #[schemars(range(min = 0, max = 2147483647))]
        melee_kills: int("KILLS", "melee"),
        /// KILLS/civilian: people killed who were not enemies in a fight.
        #[schemars(range(min = 0, max = 2147483647))]
        civilian_kills: int("KILLS", "civilian"),
        #[schemars(range(min = 0, max = 2147483647))]
        best_headshot_streak: int("STREAK_BEST", "Headshot"),
        #[schemars(range(min = 0, max = 2147483647))]
        best_hit_streak: int("STREAK_BEST", "Hit"),
        #[schemars(range(min = 0, max = 2147483647))]
        hits_received: int("HITS_RECEIVED"),
        #[schemars(range(min = 0, max = 2147483647))]
        people_hurt: int("NUM_PEDS_HURT"),
        #[schemars(range(min = 0, max = 2147483647))]
        unarmed_hits: int("UNARMED_PED_HITS"),
        #[schemars(range(min = 0, max = 2147483647))]
        times_reloaded: int("TIMES_RELOADED"),
        #[schemars(range(min = 0, max = 2147483647))]
        weapon_switches: int("WEAPON_SWITCHES"),
        #[schemars(range(min = 0, max = 2147483647))]
        aiming_seconds: secs("TIME_AIMING_DOWN_SIGHTS"),
        /// FAVORITE_WEAPON: lower-case Jenkins hash of the weapon id (WEAPON_REVOLVER_...).
        #[schemars(range(min = 0, max = 4294967295u32))]
        favorite_weapon: hash("FAVORITE_WEAPON"),
        #[schemars(range(min = 0, max = 2147483647))]
        favorite_weapon_uses: int("FAVORITE_WEAPON_USEDCOUNT"),
        #[schemars(range(min = 0, max = 2147483647))]
        humans_set_on_fire: int("LIT_ON_FIRE", "humans"),
        #[schemars(range(min = 0, max = 2147483647))]
        animals_set_on_fire: int("LIT_ON_FIRE", "animals"),
        /// LOOTED/humans: bodies looted.
        #[schemars(range(min = 0, max = 2147483647))]
        bodies_looted: int("LOOTED", "humans"),
        #[schemars(range(min = 0, max = 2147483647))]
        lassoed_off_horse: int("TIMES_LASSOED_OFF_HORSE"),
        #[schemars(range(min = 0, max = 2147483647))]
        hogtied_from_horse: int("TIMES_HOGTIED_FROM_MOUNT"),
        /// TIMES_HOGTIED_ONTO_TRAIN_TRACKS (the "Dastardly" trophy act).
        #[schemars(range(min = 0, max = 2147483647))]
        hogtied_onto_train_tracks: int("TIMES_HOGTIED_ONTO_TRAIN_TRACKS"),
    }
}

stat_group! {
    HuntingStats {
        #[schemars(range(min = 0, max = 16))]
        legendary_animals_killed: int("KILLS", "LEGENDARY_ANIMALS"),
        #[schemars(range(min = 0, max = 2147483647))]
        legendary_animals_skinned: int("SKINNED", "LEGENDARY_ANIMALS"),
        #[schemars(range(min = 0, max = 2147483647))]
        carcasses_donated: int("CARCASSES_DONATED"),
        #[schemars(range(min = 0, max = 2147483647))]
        animals_stowed_on_horse: int("STOWED_HORSE", "ANIMALS"),
        #[schemars(range(min = 0, max = 2147483647))]
        fish_caught: int("FISH_CAUGHT"),
        #[schemars(range(min = 0, max = 2147483647))]
        fish_escaped: int("FISH_ESCAPED"),
        #[schemars(range(min = 0, max = 14))]
        legendary_fish_caught: int("LEGENDARY_FISH_CAUGHT"),
        /// BIGGEST_FISH_CAUGHT: pounds.
        #[schemars(range(min = 0))]
        biggest_fish_lbs: float("BIGGEST_FISH_CAUGHT"),
        #[schemars(range(min = 0))]
        total_fish_lbs: float("TOTAL_LBS_OF_FISH_CAUGHT"),
        /// CLAWS_COLLECTED (permutation-only stat).
        #[schemars(range(min = 0, max = 2147483647))]
        claws_collected: int("", "CLAWS_COLLECTED"),
        /// SKINNED_PELT_QUALITY/Perfect: perfect (three-star) pelts skinned.
        #[schemars(range(min = 0, max = 2147483647))]
        perfect_pelts: int("SKINNED_PELT_QUALITY", "Perfect"),
        #[schemars(range(min = 0, max = 2147483647))]
        good_pelts: int("SKINNED_PELT_QUALITY", "Good"),
        #[schemars(range(min = 0, max = 2147483647))]
        poor_pelts: int("SKINNED_PELT_QUALITY", "poor"),
        /// KILLS/predator: predators killed (part of the animal kills).
        #[schemars(range(min = 0, max = 2147483647))]
        predators_killed: int("KILLS", "predator"),
        #[schemars(range(min = 0, max = 2147483647))]
        birds_killed: int("KILLS", "Bird"),
    }
}

stat_group! {
    CrimeStats {
        #[schemars(range(min = 0, max = 2147483647))]
        coach_robberies: int("ROB_COMPLETED", "COACH"),
        #[schemars(range(min = 0, max = 2147483647))]
        home_robberies: int("ROB_COMPLETED", "HOME"),
        #[schemars(range(min = 0, max = 2147483647))]
        shop_robberies: int("ROB_COMPLETED", "SHOP"),
        #[schemars(range(min = 0, max = 2147483647))]
        train_robberies: int("ROB_COMPLETED", "TRAIN"),
        #[schemars(range(min = 0, max = 2147483647))]
        hold_ups: int("HOLD_UPS"),
        #[schemars(range(min = 0, max = 2147483647))]
        hold_ups_in_town: int("HOLD_UPS_IN_TOWN"),
        #[schemars(range(min = 0, max = 2147483647))]
        cash_registers_robbed: int("CASH_REGISTERS_ROBBED"),
        #[schemars(range(min = 0, max = 2147483647))]
        stolen_horses_sold: int("STOLEN_HORSES_SOLD"),
        #[schemars(range(min = 0, max = 2147483647))]
        stolen_wagons_sold: int("STOLEN_WAGONS_SOLD"),
        #[schemars(range(min = 0, max = 2147483647))]
        innocents_punched: int("NUM_INNOCENT_PEDS_PUNCHED"),
        #[schemars(range(min = 0, max = 2147483647))]
        people_antagonized: int("NUM_PEDS_ANTAGONIZED"),
        #[schemars(range(min = 0, max = 2147483647))]
        windows_broken: int("WINDOWS_BROKEN"),
        #[schemars(range(min = 0, max = 2147483647))]
        bank_robberies_started: int("BANK_ROBBERIES_STARTED"),
    }
}

stat_group! {
    /// Distances in metres.
    TravelStats {
        #[schemars(range(min = 0, max = 2147483647))]
        walking_meters: meters("DIST", "walking"),
        #[schemars(range(min = 0, max = 2147483647))]
        running_meters: meters("DIST", "running"),
        #[schemars(range(min = 0, max = 2147483647))]
        horseback_meters: meters("DIST", "mount"),
        #[schemars(range(min = 0, max = 2147483647))]
        wagon_meters: meters("DIST", "wagon"),
        #[schemars(range(min = 0, max = 2147483647))]
        coach_meters: meters("DIST", "COACH"),
        #[schemars(range(min = 0, max = 2147483647))]
        train_passenger_meters: meters("DIST_PASS_TYPE", "TRAIN"),
        #[schemars(range(min = 0, max = 2147483647))]
        swimming_meters: meters("DIST", "swimming"),
        #[schemars(range(min = 0, max = 2147483647))]
        rowboat_meters: meters("DIST", "rowboat"),
        #[schemars(range(min = 0, max = 2147483647))]
        canoe_meters: meters("DIST", "CANOE"),
        #[schemars(range(min = 0, max = 2147483647))]
        horseback_seconds: secs("time", "mount"),
        #[schemars(range(min = 0, max = 2147483647))]
        times_mounted: int("TIMES_ENTERED", "mount"),
        #[schemars(range(min = 0, max = 2147483647))]
        longest_freefall_meters: meters("LONGEST_SURVIVED_FREEFALL"),
        #[schemars(range(min = 0, max = 2147483647))]
        horses_reached_max_bond: int("", "HORSES_REACHED_MAX_BOND"),
        #[schemars(range(min = 0, max = 2147483647))]
        stable_visits: int("HORSE_STABLE_VISITS"),
        #[schemars(range(min = 0, max = 2147483647))]
        sprinting_meters: meters("DIST", "sprinting"),
        #[schemars(range(min = 0, max = 2147483647))]
        trolley_meters: meters("DIST", "Trolley"),
        #[schemars(range(min = 0, max = 2147483647))]
        walking_seconds: secs("time", "walking"),
        #[schemars(range(min = 0, max = 2147483647))]
        running_seconds: secs("time", "running"),
        #[schemars(range(min = 0, max = 2147483647))]
        sprinting_seconds: secs("time", "sprinting"),
        #[schemars(range(min = 0, max = 2147483647))]
        swimming_seconds: secs("time", "swimming"),
        #[schemars(range(min = 0, max = 2147483647))]
        survived_freefalls: int("SURVIVED_FREEFALLS"),
        #[schemars(range(min = 0, max = 2147483647))]
        horse_to_train_jumps: int("JUMPS_FROM_HORSE_TO", "Train"),
    }
}

stat_group! {
    /// Map progress counters: discovered areas per region, points of interest, encounters.
    ExplorationStats {
        /// DISCOVERED/areas: named map areas discovered.
        #[schemars(range(min = 0, max = 2147483647))]
        areas_discovered: int("DISCOVERED", "areas"),
        #[schemars(range(min = 0, max = 2147483647))]
        mountain_areas: int("DISCOVERED", "MOUNTAIN_AREAS"),
        #[schemars(range(min = 0, max = 2147483647))]
        plains_areas: int("DISCOVERED", "PLAINS_AREAS"),
        #[schemars(range(min = 0, max = 2147483647))]
        foothills_areas: int("DISCOVERED", "FOOTHILLS_AREAS"),
        #[schemars(range(min = 0, max = 2147483647))]
        lowlands_areas: int("DISCOVERED", "LOWLANDS_AREAS"),
        #[schemars(range(min = 0, max = 2147483647))]
        new_austin_areas: int("DISCOVERED", "NEW_AUSTIN_AREAS"),
        #[schemars(range(min = 0, max = 2147483647))]
        guarma_areas: int("DISCOVERED", "GUAMA_AREAS"),
        /// DISCOVERABLE_FOUND: points of interest found.
        #[schemars(range(min = 0, max = 2147483647))]
        discoverables_found: int("DISCOVERABLE_FOUND"),
        #[schemars(range(min = 0, max = 2147483647))]
        shacks_found: int("SHACK_FOUND"),
        /// UNIQUE_BEATS_COMPLETED: random encounters completed.
        #[schemars(range(min = 0, max = 2147483647))]
        random_encounters: int("UNIQUE_BEATS_COMPLETED"),
        #[schemars(range(min = 0, max = 2147483647))]
        gang_hideouts_cleared: int("GANG_HIDEOUT_COMPLETED"),
        #[schemars(range(min = 0, max = 2147483647))]
        gang_ambushes: int("GANG_AMBUSH_ENCOUNTERED"),
        #[schemars(range(min = 0, max = 2147483647))]
        special_ped_interactions: int("SPECIAL_PED_INTERACTION"),
    }
}

stat_group! {
    ActivityStats {
        #[schemars(range(min = 0, max = 2147483647))]
        baths_taken: int("BATHS_TAKEN"),
        #[schemars(range(min = 0, max = 2147483647))]
        shows_seen: int("SHOWS_SEEN"),
        #[schemars(range(min = 0, max = 2147483647))]
        theatre_visits: int("THEATRE_VISITS"),
        #[schemars(range(min = 0, max = 2147483647))]
        bar_drinks: int("BAR_DRINKS_CONSUMED"),
        #[schemars(range(min = 0, max = 2147483647))]
        bar_meals: int("BAR_MEALS_CONSUMED"),
        #[schemars(range(min = 0, max = 2147483647))]
        medicine_used: int("MEDICINE_ITEMS_USED"),
        #[schemars(range(min = 0, max = 2147483647))]
        dead_eye_items_used: int("DEADEYE_ITEMS_USED"),
        #[schemars(range(min = 0, max = 2147483647))]
        provisions_used: int("PROVISION_ITEMS_USED"),
        #[schemars(range(min = 0, max = 2147483647))]
        food_crafted: int("MADE_RECIPE_TYPE", "FOOD"),
        #[schemars(range(min = 0, max = 2147483647))]
        ammo_crafted: int("MADE_RECIPE_TYPE", "AMMO"),
        #[schemars(range(min = 0, max = 2147483647))]
        remedies_crafted: int("MADE_RECIPE_TYPE", "REMEDIES"),
        #[schemars(range(min = 0, max = 2147483647))]
        weapons_crafted: int("MADE_RECIPE_TYPE", "WEAPONS"),
        #[schemars(range(min = 0, max = 2147483647))]
        hunting_crafted: int("MADE_RECIPE_TYPE", "HUNTING"),
        #[schemars(range(min = 0, max = 2147483647))]
        horse_care_crafted: int("MADE_RECIPE_TYPE", "HORSE_CARE"),
        #[schemars(range(min = 0, max = 2147483647))]
        poker_played: int("ATTEMPTS", "POKER_HAND"),
        #[schemars(range(min = 0, max = 2147483647))]
        poker_won: int("WINS", "POKER_HAND"),
        #[schemars(range(min = 0, max = 2147483647))]
        blackjack_played: int("ATTEMPTS", "BLACKJACK"),
        #[schemars(range(min = 0, max = 2147483647))]
        blackjack_won: int("WINS", "BLACKJACK"),
        #[schemars(range(min = 0, max = 2147483647))]
        dominoes_played: int("ATTEMPTS", "DOMINOES_HAND"),
        #[schemars(range(min = 0, max = 2147483647))]
        dominoes_won: int("WINS", "DOMINOES_HAND"),
        #[schemars(range(min = 0, max = 2147483647))]
        five_finger_fillet_played: int("ATTEMPTS", "FIVE_FINGER"),
        #[schemars(range(min = 0, max = 2147483647))]
        five_finger_fillet_won: int("WINS", "FIVE_FINGER"),
        #[schemars(range(min = 0, max = 2147483647))]
        poker_lost: int("LOSSES", "POKER_HAND"),
        #[schemars(range(min = 0, max = 2147483647))]
        blackjack_lost: int("LOSSES", "BLACKJACK"),
        #[schemars(range(min = 0, max = 2147483647))]
        dominoes_lost: int("LOSSES", "DOMINOES_HAND"),
        #[schemars(range(min = 0, max = 2147483647))]
        five_finger_fillet_lost: int("LOSSES", "FIVE_FINGER"),
        #[schemars(range(min = 0, max = 2147483647))]
        poker_best_win_streak: int("BEST_WIN_STREAK", "POKER_HAND"),
        #[schemars(range(min = 0, max = 2147483647))]
        blackjack_best_win_streak: int("BEST_WIN_STREAK", "BLACKJACK"),
        #[schemars(range(min = 0, max = 2147483647))]
        dominoes_best_win_streak: int("BEST_WIN_STREAK", "DOMINOES_HAND"),
        #[schemars(range(min = 0, max = 2147483647))]
        five_finger_fillet_best_win_streak: int("BEST_WIN_STREAK", "FIVE_FINGER"),
    }
}

stat_group! {
    /// Raw values worth keeping for checks against the rest of the document.
    MiscStats {
        /// TOTAL_PROGRESS_MADE: the completion percent the pause menu shows (float).
        #[schemars(range(min = 0, max = 100))]
        total_progress_percent: float("TOTAL_PROGRESS_MADE"),
        /// TIMES_CHEATED: cheat code uses; 0 on every save seen.
        #[schemars(range(min = 0, max = 2147483647))]
        times_cheated: int("TIMES_CHEATED"),
        /// GAME_VERSION: an opaque hash of the build that last wrote the stats.
        #[schemars(range(min = 0, max = 4294967295u32))]
        game_version_hash: hash("GAME_VERSION"),
    }
}

/// One weapon group's counters (KILLS, HEADSHOTS, SHOTS and EXECUTIONS permuted by the group).
#[derive(Debug, Default, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WeaponGroup {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 2147483647))]
    pub kills: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 2147483647))]
    pub headshots: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 2147483647))]
    pub shots: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 2147483647))]
    pub executions: Option<i64>,
}

impl WeaponGroup {
    fn read(stats: &Stats, group: u32) -> Option<Self> {
        let out = Self {
            kills: stats.int(const { joaat_lower("KILLS") }, group),
            headshots: stats.int(const { joaat_lower("HEADSHOTS") }, group),
            shots: stats.int(const { joaat_lower("SHOTS") }, group),
            executions: stats.int(const { joaat_lower("EXECUTIONS") }, group),
        };
        (out.kills.is_some()
            || out.headshots.is_some()
            || out.shots.is_some()
            || out.executions.is_some())
        .then_some(out)
    }
}

/// Combat counters by weapon group, the way the game's stats split them (`group_revolver`...).
/// The six firearm groups add up to at most `combat.gunKills` (mounted guns are outside them),
/// all groups stay at or under `combat.kills`, and a group's headshots never exceed its kills.
/// The game keeps no shots for melee and thrown weapons and no melee headshots.
#[derive(Debug, Default, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WeaponStats {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revolver: Option<WeaponGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pistol: Option<WeaponGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeater: Option<WeaponGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rifle: Option<WeaponGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sniper: Option<WeaponGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shotgun: Option<WeaponGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bow: Option<WeaponGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thrown: Option<WeaponGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub melee: Option<WeaponGroup>,
}

impl WeaponStats {
    pub fn read(stats: &Stats) -> Option<Self> {
        let group = |name: &str| WeaponGroup::read(stats, joaat_lower(name));
        let out = Self {
            revolver: group("group_revolver"),
            pistol: group("group_pistol"),
            repeater: group("group_repeater"),
            rifle: group("group_rifle"),
            sniper: group("group_sniper"),
            shotgun: group("group_shotgun"),
            bow: group("group_bow"),
            thrown: group("group_thrown").map(|thrown| WeaponGroup {
                shots: None,
                ..thrown
            }),
            melee: group("group_melee").map(|melee| WeaponGroup {
                shots: None,
                headshots: None,
                ..melee
            }),
        };
        [
            &out.revolver,
            &out.pistol,
            &out.repeater,
            &out.rifle,
            &out.sniper,
            &out.shotgun,
            &out.bow,
            &out.thrown,
            &out.melee,
        ]
        .iter()
        .any(|group| group.is_some())
        .then_some(out)
    }
}
