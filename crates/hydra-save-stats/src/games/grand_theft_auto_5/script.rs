//! The script globals (`g_savedGlobals`): one big structure the story scripts register for
//! saving, described member by member in the PSO schema with the scripts' own names
//! (`FLOW_STRUCT`, `SAVED_RANDOM_CHARACTERS`...). Every value sits in an 8-byte cell and
//! script arrays are structures with one member per element after an 8-byte size cell.
//!
//! Legacy builds register it as `standard_global_reg`; later Legacy builds and Enhanced use
//! another name, so it is found by its members, not by its name.
//!
//! Sources (facts only, no code copied): nikankad/GtaVEditor (Apache-2.0) `Data/PsoNames.txt`
//! for the script member names, and `StoryMissions.cs`, `StrangersAndFreaks.cs`,
//! `Collectibles.cs`, `Checklist.cs`, `Properties.cs`, `HeistCrew.cs`, `Unlocks.cs` for which
//! members hold what. Completion rules were then checked on the corpus: a Strangers and
//! Freaks record is passed when bit 3 of its flags is set (it always matches a completion
//! order and the game's own counter), not by the editor's rule.

use serde::Serialize;

use super::pso::{Node, Pso};
use super::stats::{self, Stats};
use super::tables::{
    CREW_ARRAYS, ENDINGS, FLOW_FLAGS, HEISTS, MISSIONS, PROPERTIES, REQUIRED_CATEGORIES, STRANGERS,
};
use crate::formats::rage::joaat;

const SCRIPT_DATA: u32 = 0x4b04_1fd7;
const REGISTRATION_DATA: u32 = 0x412d_dfe6;
/// Unnamed members found by their hash (names unknown).
const FIRST_BRIDGE_FLAGS: u32 = 0xf144_b45f;
const BASE_JUMPS_DONE: u32 = 0x6ec0_87bf;
const FLIGHT_SCHOOL: u32 = 0x93e8_fc1e;
const HEIST_END_SCREENS: u32 = 0x1764_751a;
/// Bound on members walked in any one script structure (the largest has 321).
const MAX_MEMBERS: usize = 1024;
const CHARACTERS: [&str; 3] = ["michael", "franklin", "trevor"];

fn h(name: &str) -> u32 {
    joaat(name)
}

/// The globals structure, or `None` when the save has no script data.
pub fn find<'p, 'a>(pso: &'p Pso<'a>) -> Option<Node<'p, 'a>> {
    let data = pso.root()?.child(SCRIPT_DATA)?;
    let names: Vec<u32> = data.member_names().take(MAX_MEMBERS).collect();
    names.into_iter().find_map(|name| {
        let globals = data.child(name)?.child(REGISTRATION_DATA)?;
        globals
            .member_names()
            .any(|member| member == h("FLOW_STRUCT"))
            .then_some(globals)
    })
}

fn round(value: f64, scale: f64) -> f64 {
    (value * scale).round() / scale
}

fn ints(node: Option<Node<'_, '_>>) -> Vec<i64> {
    node.map(|node| {
        node.scalars()
            .into_iter()
            .take(MAX_MEMBERS)
            .filter_map(|value| value.as_int())
            .collect()
    })
    .unwrap_or_default()
}

fn floats(node: Option<Node<'_, '_>>) -> Vec<f64> {
    node.map(|node| {
        node.scalars()
            .into_iter()
            .take(MAX_MEMBERS)
            .filter_map(|value| value.as_float())
            .map(|value| round(value, 1000.0))
            .collect()
    })
    .unwrap_or_default()
}

fn bit_indexes(words: &[i64], bits: impl Iterator<Item = usize>) -> Vec<u32> {
    let set = |bit: usize| {
        words
            .get(bit / 32)
            .is_some_and(|word| (*word as u32) >> (bit % 32) & 1 != 0)
    };
    bits.enumerate()
        .filter(|&(_, bit)| set(bit))
        .map(|(index, _)| index as u32)
        .collect()
}

macro_rules! script_value {
    ($node:expr, int, $name:literal) => {
        $node.int(h($name))
    };
    ($node:expr, float, $name:literal) => {
        $node.float(h($name)).map(|value| round(value, 1000.0))
    };
    ($node:expr, flag, $name:literal) => {
        $node.int(h($name)).map(|value| value != 0)
    };
    ($node:expr, secs, $name:literal) => {
        $node.int(h($name)).map(|ms| ms.max(0) / 1000)
    };
}

macro_rules! script_type {
    (int) => {
        i64
    };
    (float) => {
        f64
    };
    (flag) => {
        bool
    };
    (secs) => {
        i64
    };
}

/// A serde struct whose fields are named members of one script structure.
macro_rules! script_group {
    ($(#[$meta:meta])* $name:ident {
        $( $(#[$fmeta:meta])* $field:ident : $conv:ident ( $member:literal ) ),* $(,)?
    }) => {
        $(#[$meta])*
        #[derive(Debug, Default, Serialize)]
        #[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            $(
                $(#[$fmeta])*
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $field: Option<script_type!($conv)>,
            )*
        }

        impl $name {
            pub fn read(node: Option<Node<'_, '_>>) -> Option<Self> {
                let node = node?;
                let group = Self {
                    $( $field: script_value!(node, $conv, $member), )*
                };
                let any = false $( || group.$field.is_some() )*;
                any.then_some(group)
            }
        }
    };
}

// ---------------------------------------------------------------- story missions

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MissionRecord {
    /// The game's mission enum value (record position).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub index: u32,
    /// Mission code, lower-cased (`arm1`, `fh2b`...); missing for unused records.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9]{2,6}$")))]
    pub id: Option<String>,
    pub completed: bool,
    /// Position in the shared story and Strangers and Freaks completion order (from 0).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub order: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub fails: i64,
    /// Fails since the last checkpoint progress.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub fails_no_progress: i64,
    /// fStatCompletion: share of the mission's medal objectives met, 0 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub objectives_percent: Option<f64>,
    /// The FL_CO_<code> stat: a flag set of up to 7 bits the game writes when the mission
    /// is passed (most likely which medal objectives were met).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
    pub flow_bits: Option<i64>,
    /// iScore as stored; its packing is not decoded.
    pub score_raw: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Story {
    /// Mission records marked completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub missions_completed: u32,
    /// FLOW_CUSTOM_STRUCT.iMissionsCompleted, the game's own counter.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub missions_counter: Option<i64>,
    /// FLOW_CUSTOM_STRUCT.iMissionGolds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub gold_medals_counter: Option<i64>,
    /// FLOW_STRUCT.flowCompleted: the story flow has run to its end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow_completed: Option<bool>,
    /// The ending played, from which finale mission is completed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(kill_trevor|kill_michael|deathwish)$"))
    )]
    pub ending: Option<String>,
    /// INT_MISS_CHOICE_FINALE as stored (2 for the third ending; 0 before the choice).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ending_choice_raw: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 100)))]
    pub missions: Vec<MissionRecord>,
}

pub fn story(globals: &Node<'_, '_>, stats: &Stats) -> Option<Story> {
    let flow = globals.child(h("FLOW_STRUCT"))?;
    let records = flow.child(h("MF_MISSION_ARRAY"))?.structs();
    let missions: Vec<MissionRecord> = records
        .iter()
        .take(100)
        .enumerate()
        .map(|(index, (_, record))| MissionRecord {
            index: index as u32,
            id: MISSIONS.get(index).map(|id| (*id).to_owned()),
            completed: record.int(h("completed")).is_some_and(|value| value != 0),
            order: record
                .int(h("iCompletionOrder"))
                .filter(|order| *order >= 0),
            fails: record.int(h("missionFailsTotal")).unwrap_or(0),
            fails_no_progress: record.int(h("missionFailsNoProgress")).unwrap_or(0),
            objectives_percent: record
                .float(h("fStatCompletion"))
                .map(|value| round(value, 100.0)),
            flow_bits: MISSIONS
                .get(index)
                .and_then(|id| stats.int("", &format!("FL_CO_{id}")))
                .map(|value| value & 0xffff_ffff),
            score_raw: record.int(h("iScore")).unwrap_or(0),
        })
        .collect();
    let custom = globals.child(h("FLOW_CUSTOM_STRUCT"));
    let ending = ENDINGS
        .iter()
        .find(|(index, _)| missions.get(*index).is_some_and(|record| record.completed))
        .map(|(_, id)| (*id).to_owned());
    let controls = flow.path(&[h("MF_CONTROLS_STRUCT"), h("MF_CONTROL_INTIDS")]);
    Some(Story {
        missions_completed: missions.iter().filter(|record| record.completed).count() as u32,
        missions_counter: custom.and_then(|node| node.int(h("iMissionsCompleted"))),
        gold_medals_counter: custom.and_then(|node| node.int(h("iMissionGolds"))),
        flow_completed: flow.int(h("flowCompleted")).map(|value| value != 0),
        ending,
        ending_choice_raw: controls.and_then(|node| node.int(h("INT_MISS_CHOICE_FINALE"))),
        missions,
    })
}

// ---------------------------------------------------------------- strangers and freaks

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StrangerRecord {
    /// The record's script name without `RC_`, lower-cased (`epsilon_3`, `thelastone`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{3,20}$")))]
    pub id: String,
    pub completed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub order: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub fails_no_progress: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub objectives_percent: Option<f64>,
    /// RC_FLAGS as stored; bit 3 is "passed".
    pub flags: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StrangersAndFreaks {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 63)))]
    pub completed: u32,
    /// iRCMissionsCompleted, the game's own counter.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub counter: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 63)))]
    pub missions: Vec<StrangerRecord>,
}

pub fn strangers(globals: &Node<'_, '_>) -> Option<StrangersAndFreaks> {
    let records = globals.child(h("SAVED_RANDOM_CHARACTERS"))?;
    let missions: Vec<StrangerRecord> = STRANGERS
        .iter()
        .filter_map(|name| {
            let record = records.child(h(&format!("RC_{name}")))?;
            let flags = record.int(h("RC_FLAGS"))?;
            Some(StrangerRecord {
                id: name.to_ascii_lowercase(),
                completed: flags & 8 != 0,
                order: record
                    .int(h("RC_iCompletionOrder"))
                    .filter(|order| *order >= 0),
                fails_no_progress: record.int(h("RC_iFailsNoProgress")).unwrap_or(0),
                objectives_percent: record
                    .float(h("fStatCompletion"))
                    .map(|value| round(value, 100.0)),
                flags,
            })
        })
        .collect();
    Some(StrangersAndFreaks {
        completed: missions.iter().filter(|record| record.completed).count() as u32,
        counter: globals.int(h("iRCMissionsCompleted")),
        missions,
    })
}

// ---------------------------------------------------------------- 100% checklist

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChecklistGroup {
    /// CompPercentage_Grouping as stored.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub category: i64,
    /// Counts towards the completion percent (categories 1, 3, 7, 9, 11, 13).
    pub required: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub total: u32,
    /// Sum of the completed entries' weights.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub points: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub max_points: f64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Checklist {
    /// Game_Complete_Percentage, the script's copy of the completion percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub completion_percent: Option<f64>,
    /// Has_100_Percent_Been_Reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reached_100_percent: Option<bool>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub groups: Vec<ChecklistGroup>,
    /// Labels of the completed entries (`M_ARM1`, `SC_RC_EPS3`...).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 1024), inner(regex(pattern = r"^[A-Za-z0-9_]{1,31}$")))
    )]
    pub completed: Vec<String>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 1024), inner(regex(pattern = r"^[A-Za-z0-9_]{1,31}$")))
    )]
    pub incomplete: Vec<String>,
}

pub fn checklist(globals: &Node<'_, '_>) -> Option<Checklist> {
    let table = globals.child(h("COMP_PERCENT_SAVED_ARRAY"))?;
    let entries = table.child(h("struct_g_CompletionPercentage"))?.structs();
    let mut groups: Vec<ChecklistGroup> = Vec::new();
    let (mut completed, mut incomplete) = (Vec::new(), Vec::new());
    for (_, entry) in entries.iter().take(MAX_MEMBERS) {
        let Some(label) = entry.text(h("CompPercentage_Label"), 32) else {
            continue;
        };
        if !label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            continue;
        }
        let done = entry
            .int(h("Marked_as_Completed"))
            .is_some_and(|value| value != 0);
        let category = entry.int(h("CompPercentage_Grouping")).unwrap_or(-1);
        let weight = entry
            .float(h("CompPercentage_Weighting"))
            .unwrap_or(0.0)
            .clamp(0.0, 100.0);
        if (0..=64).contains(&category) {
            let index = match groups.iter().position(|group| group.category == category) {
                Some(index) => index,
                None => {
                    groups.push(ChecklistGroup {
                        category,
                        required: REQUIRED_CATEGORIES.contains(&category),
                        completed: 0,
                        total: 0,
                        points: 0.0,
                        max_points: 0.0,
                    });
                    groups.len() - 1
                }
            };
            if let Some(group) = groups.get_mut(index) {
                group.total += 1;
                group.max_points += weight;
                if done {
                    group.completed += 1;
                    group.points += weight;
                }
            }
        }
        if done {
            completed.push(label);
        } else {
            incomplete.push(label);
        }
    }
    groups.sort_by_key(|group| group.category);
    for group in &mut groups {
        group.points = round(group.points, 100.0).min(100.0);
        group.max_points = round(group.max_points, 100.0).min(100.0);
    }
    Some(Checklist {
        completion_percent: table
            .float(h("Game_Complete_Percentage"))
            .map(|value| round(value, 100.0)),
        reached_100_percent: table
            .int(h("Has_100_Percent_Been_Reached"))
            .map(|value| value != 0),
        groups,
        completed,
        incomplete,
    })
}

// ---------------------------------------------------------------- collectibles

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Found {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 70)))]
    pub found: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 70)))]
    pub total: u32,
    /// Which ones (0-based, in the game's own list order).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 70), inner(range(max = 69)))
    )]
    pub ids: Vec<u32>,
}

fn found(ids: Vec<u32>, total: u32) -> Found {
    Found {
        found: ids.len() as u32,
        total,
        ids,
    }
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    /// Packed story bools 705-754.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub letter_scraps: Option<Found>,
    /// Packed story bools 755-804.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spaceship_parts: Option<Found>,
    /// Packed story bools 805-814.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub epsilon_tracts: Option<Found>,
    /// Packed story bools 815-844.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nuclear_waste: Option<Found>,
    /// Packed story bools 845-874.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub submarine_pieces: Option<Found>,
    /// BRIDGES_FLOWN_UNDER_FLAGS*: the 50 bridge bits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bridges: Option<Found>,
    /// The 15 knife-flight bits of the same flags.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub knife_flights: Option<Found>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub for_sale_signs: Option<Found>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monkey_mosaics: Option<Found>,
    /// PEYOTE_PICKUP_OF_TYPE_FOUND: 15 land, 6 and 6 more.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peyote: Option<Found>,
    /// BASEJUMP_SAVED_STRUCT: the 13 parachute jumps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_jumps: Option<Found>,
    /// STUNT_JUMPS_iStuntJumpsCompleted (of 50).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    pub stunt_jumps: Option<i64>,
    /// WILDLIFE_PHOTOGRAPHY_FLAGS as stored.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wildlife_flags: Option<u32>,
}

/// Bits of BRIDGES_FLOWN_UNDER_FLAGS* used for knife flights, and the unused ones.
const KNIFE_BITS: [usize; 15] = [33, 34, 35, 36, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60];
const UNUSED_BRIDGE_BITS: [usize; 5] = [2, 8, 37, 65, 66];

pub fn collectibles(globals: &Node<'_, '_>, stats: &Stats) -> Collectibles {
    let packed = |first: usize, total: usize| {
        let ids: Option<Vec<u32>> = (0..total)
            .map(|index| stats::packed_bool(stats, first + index))
            .enumerate()
            .map(|(index, bit)| bit.map(|bit| bit.then_some(index as u32)))
            .collect::<Option<Vec<_>>>()
            .map(|bits| bits.into_iter().flatten().collect());
        ids.map(|ids| found(ids, total as u32))
    };
    let bridges = [
        globals.int(FIRST_BRIDGE_FLAGS),
        globals.int(h("BRIDGES_FLOWN_UNDER_FLAGS_2")),
        globals.int(h("BRIDGES_FLOWN_UNDER_FLAGS_3")),
    ];
    let bridges: Option<Vec<i64>> = bridges.into_iter().collect();
    let monkeys = globals.child(h("PHOTOGRAPHY_MONKEY_FLAGS")).map(|node| {
        [
            node.int(h("PHOTOGRAPHY_MONKEY_FLAGS_1")).unwrap_or(0),
            node.int(h("PHOTOGRAPHY_MONKEY_FLAGS_2")).unwrap_or(0),
        ]
    });
    let peyote = ints(globals.child(h("PEYOTE_PICKUP_OF_TYPE_FOUND")));
    Collectibles {
        letter_scraps: packed(705, 50),
        spaceship_parts: packed(755, 50),
        epsilon_tracts: packed(805, 10),
        nuclear_waste: packed(815, 30),
        submarine_pieces: packed(845, 30),
        bridges: bridges.as_ref().map(|words| {
            let bits = (0..70)
                .filter(|bit| !KNIFE_BITS.contains(bit) && !UNUSED_BRIDGE_BITS.contains(bit));
            found(bit_indexes(words, bits), 50)
        }),
        knife_flights: bridges
            .as_ref()
            .map(|words| found(bit_indexes(words, KNIFE_BITS.into_iter()), 15)),
        for_sale_signs: globals
            .int(h("FOR_SALE_SIGN_DESTROYED_FLAGS"))
            .map(|word| found(bit_indexes(&[word], 0..15), 15)),
        monkey_mosaics: monkeys.map(|words| found(bit_indexes(&words, 0..50), 50)),
        peyote: (peyote.len() >= 3).then(|| {
            let bits = (0..15).chain(32..38).chain(64..70);
            found(bit_indexes(&peyote, bits), 27)
        }),
        base_jumps: globals
            .child(h("BASEJUMP_SAVED_STRUCT"))
            .and_then(|node| node.int(BASE_JUMPS_DONE))
            .map(|word| found(bit_indexes(&[word], 0..13), 13)),
        stunt_jumps: globals
            .child(h("STUNT_JUMPS_SAVED_STRUCT"))
            .and_then(|node| node.int(h("STUNT_JUMPS_iStuntJumpsCompleted"))),
        wildlife_flags: globals
            .int(h("WILDLIFE_PHOTOGRAPHY_FLAGS"))
            .map(|word| word as u32),
    }
}

// ---------------------------------------------------------------- heists

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Heist {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(jewel_store|docks|rural_bank|agency|finale)$"))
    )]
    pub id: String,
    /// The approach picked, by the game's HEIST_CHOICE enum name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z_]{1,20}$")))]
    pub approach: Option<String>,
    /// INT_HEIST_CHOICE_* as stored (0 before the choice).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 64)))]
    pub approach_raw: Option<i64>,
    /// End screen: the take before losses, in dollars.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub potential_take: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub actual_take: Option<i64>,
    /// Michael's, Franklin's and Trevor's cut.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub player_takes: Vec<i64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub player_percents: Vec<f64>,
    /// Hired crew cuts, by crew slot.
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub crew_takes: Vec<i64>,
    /// Hired crew end state per slot, as stored.
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub crew_status: Vec<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CrewMember {
    /// The game's crew member enum value (1-13).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 31)))]
    pub id: u32,
    pub unlocked: bool,
    pub dead: bool,
    /// Skill level as stored (grows with heists the member survives).
    pub skill: i64,
    /// Packed per-member stats, as stored.
    pub stats_a: i64,
    pub stats_b: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CrewPick {
    /// The approach (`CREW_ARRAY_<name>`, lower-cased).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z_]{1,24}$")))]
    pub approach: String,
    /// Crew member ids per slot (0 = empty).
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub crew: Vec<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Heists {
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub heists: Vec<Heist>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub crew: Vec<CrewMember>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 9)))]
    pub crew_picks: Vec<CrewPick>,
    /// Crew_Used_Bitset as stored.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crew_used_bits: Option<u32>,
}

pub fn heists(globals: &Node<'_, '_>) -> Option<Heists> {
    let data = globals.child(h("HEIST_DATA_STRUCT"))?;
    let screens = data.child(HEIST_END_SCREENS);
    let controls = globals.path(&[
        h("FLOW_STRUCT"),
        h("MF_CONTROLS_STRUCT"),
        h("MF_CONTROL_INTIDS"),
    ]);
    let heists = HEISTS
        .iter()
        .map(|heist| {
            let screen = screens.and_then(|node| node.child(h(heist.end_screen)));
            let raw = controls.and_then(|node| node.int(h(heist.choice_int)));
            Heist {
                id: heist.id.to_owned(),
                approach: raw.and_then(|raw| {
                    heist
                        .approaches
                        .iter()
                        .find(|(value, _)| *value == raw)
                        .map(|(_, name)| (*name).to_owned())
                }),
                approach_raw: raw,
                potential_take: screen.and_then(|node| node.int(h("Potential_Take"))),
                actual_take: screen.and_then(|node| node.int(h("Actual_Take"))),
                player_takes: ints(
                    screen.and_then(|node| node.child(h("HEIST_END_SCREEN_PLAYER_TAKE"))),
                ),
                player_percents: floats(
                    screen.and_then(|node| node.child(h("HEIST_END_SCREEN_PLAYER_PERC"))),
                ),
                crew_takes: ints(
                    screen.and_then(|node| node.child(h("HEIST_END_SCREEN_CREW_TAKE"))),
                ),
                crew_status: ints(
                    screen.and_then(|node| node.child(h("HEIST_END_SCREEN_CREW_STATUS"))),
                ),
            }
        })
        .collect();
    let unlocked = data.int(h("Crew_Unlocked_Bitset")).unwrap_or(0) as u32;
    let dead = data.int(h("Crew_Dead_Bitset")).unwrap_or(0) as u32;
    let crew = data
        .child(h("HEIST_CREW_ACTIVE_DATA_ARRAY"))
        .map(|node| node.structs())
        .unwrap_or_default()
        .iter()
        .take(32)
        .enumerate()
        .skip(1)
        .map(|(id, (_, member))| CrewMember {
            id: id as u32,
            unlocked: unlocked >> id & 1 != 0,
            dead: dead >> id & 1 != 0,
            skill: member.int(h("Skill")).unwrap_or(0),
            stats_a: member.int(h("StatsA")).unwrap_or(0),
            stats_b: member.int(h("StatsB")).unwrap_or(0),
        })
        .collect();
    let picks = data.child(h("HEIST_SELECTED_CREW_ARRAY"));
    let crew_picks = CREW_ARRAYS
        .iter()
        .filter_map(|name| {
            let crew = ints(picks.and_then(|node| node.child(h(&format!("CREW_ARRAY_{name}")))));
            crew.iter().any(|id| *id != 0).then(|| CrewPick {
                approach: name.to_ascii_lowercase(),
                crew,
            })
        })
        .collect();
    Some(Heists {
        heists,
        crew,
        crew_picks,
        crew_used_bits: data.int(h("Crew_Used_Bitset")).map(|value| value as u32),
    })
}

// ---------------------------------------------------------------- businesses

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Property {
    /// `PROPERTY_<name>` lower-cased (`towing_impound`, `bar_hookies`...).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z_]{3,24}$")))]
    pub id: String,
    /// michael, franklin or trevor; missing when nobody owns it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(michael|franklin|trevor)$"))
    )]
    pub owner: Option<String>,
    /// propertyOwner as stored (145 = nobody).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_raw: Option<i64>,
    /// PROP_BOUGHT_<code>.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bought: Option<bool>,
    /// PROP_EARNED_<code>: income collected, dollars.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub earned: Option<i64>,
    /// PROP_MISSIONS_<code>: business missions done.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub missions: Option<i64>,
    /// The last weekly payment, dollars.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub last_income: Option<i64>,
}

pub fn properties(globals: &Node<'_, '_>, stats: &Stats) -> Vec<Property> {
    let owned = globals.path(&[h("PROPERTIES_SAVED_DATA"), h("OwnershipData")]);
    PROPERTIES
        .iter()
        .filter_map(|(name, code)| {
            let record = owned.and_then(|node| node.child(h(&format!("PROPERTY_{name}"))));
            let owner_raw = record.and_then(|node| node.int(h("propertyOwner")));
            let numbers = code.map(|code| stats::property(stats, code));
            let property = Property {
                id: name.to_ascii_lowercase(),
                owner: owner_raw
                    .and_then(|raw| usize::try_from(raw).ok())
                    .and_then(|index| CHARACTERS.get(index))
                    .map(|name| (*name).to_owned()),
                owner_raw,
                bought: numbers.as_ref().and_then(|numbers| numbers.bought),
                earned: numbers.as_ref().and_then(|numbers| numbers.earned),
                missions: numbers.as_ref().and_then(|numbers| numbers.missions),
                last_income: record.and_then(|node| node.int(h("lastincome"))),
            };
            (property.owner_raw.is_some() || property.bought.is_some()).then_some(property)
        })
        .collect()
}

// ---------------------------------------------------------------- activities

script_group! {
    DartsStats {
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        games: int("DARTS_iTotalDartGames"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        wins: int("DARTS_iDartGamesWon"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        losses: int("DARTS_iDartGamesLoss"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        darts_thrown: int("DARTS_iDartsThrown"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        bullseyes: int("DARTS_iNumBullseyes"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        one_eighties: int("DARTS_iNumOneEighties"),
        /// DARTS_fWinPct as stored (a 0-1 fraction).
        win_rate: float("DARTS_fWinPct"),
        average_darts_per_match: float("DARTS_fAvgDartsPerMatch"),
    }
}

script_group! {
    GolfStats {
        /// GOLF_iBestRound: fewest strokes in a 9-hole round.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        best_round: int("GOLF_iBestRound"),
        /// Metres.
        longest_drive: float("GOLF_fLongestDrive"),
        longest_putt: float("GOLF_fLongestPutt"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        rounds_played: int("GOLF_iNumRoundsPlayedSP"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        wins: int("GOLF_iNumGolfWins"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        holes_played: int("GOLF_iNumHolesPlayed"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        putts: int("GOLF_iNumPuttsTotal"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        fairway_drives: int("GOLF_iNumFairwayDrivesTotal"),
        average_putts: float("GOLF_fAveragePutts"),
        average_fairway_drives: float("GOLF_fAverageFairwayDrives"),
        /// GOLF_eUnlockedBuddies bitset.
        unlocked_buddies: int("GOLF_eUnlockedBuddies"),
    }
}

script_group! {
    TennisStats {
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        matches_won: int("TENNIS_iMatchesWon"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        matches_lost: int("TENNIS_iMatchesLost"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        sets_won: int("TENNIS_iSetsWon"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        sets_lost: int("TENNIS_iSetsLost"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        games_won: int("TENNIS_iGamesWon"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        games_lost: int("TENNIS_iGamesLost"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        points: int("TENNIS_iTotalPoints"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        aces: int("TENNIS_iTotalAces"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        aced: int("TENNIS_iTotalAced"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        faults: int("TENNIS_iTotalFaults"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        out_of_bounds: int("TENNIS_iTotalOOB"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        highest_deuce: int("TENNIS_iHighestDeuce"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        power_swings: int("TENNIS_iSwingsForStrength"),
    }
}

script_group! {
    /// Lester's five assassination missions: how many are done and each one's time, seconds.
    AssassinationStats {
        /// ASSASSIN_iCurRank: the next assassination to play, so the number done.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
        completed: int("ASSASSIN_iCurRank"),
        hotel_seconds: float("ASSASSIN_HotelMissionTime"),
        multi_target_seconds: float("ASSASSIN_MultiMissionTime"),
        vice_seconds: float("ASSASSIN_ViceMissionTime"),
        bus_seconds: float("ASSASSIN_BusMissionTime"),
        construction_seconds: float("ASSASSIN_ConstructionMissionTime"),
    }
}

script_group! {
    TowingStats {
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        jobs_completed: int("TOWING_iJobsCompleted"),
        abandoned_done: flag("TOWING_iAbandonCompleted"),
        train_done: flag("TOWING_iTrainCompleted"),
        handicapped_done: flag("TOWING_iHandiCompleted"),
        breakdown_done: flag("TOWING_iBreakDownCompleted"),
        accident_done: flag("TOWING_iAccidentCompleted"),
        rank: int("TOWING_iRank"),
    }
}

script_group! {
    /// Trevor's arms trafficking: ground and air ranks (5 jobs each for the checklist).
    TraffickingStats {
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
        ground_rank: int("TRAFFICKING_iGndRank"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
        air_rank: int("TRAFFICKING_SAVED_iAirRank"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        repeats_completed: int("TRAFFICKING_iNumRepeatComplete"),
    }
}

script_group! {
    /// Street races (Franklin) and sea races: unlocked and won bitsets, one bit per race.
    RaceStats {
        street_unlocked_bits: int("iStreetRaceUnlocked"),
        street_won_bits: int("iStreetRaceWon"),
    }
}

script_group! {
    /// Stock car races (Country Race): best time in milliseconds, races done.
    StockCarStats {
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
        current_race: int("COUNTRY_RACE_iCurrentRace"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        best_time_ms: int("COUNTRY_RACE_iBestTime"),
        stallion_unlocked: flag("COUNTRY_RACE_bStallionUnlocked"),
        gauntlet_unlocked: flag("COUNTRY_RACE_bGauntletUnlocked"),
        dominator_unlocked: flag("COUNTRY_RACE_bDominatorUnlocked"),
        buffalo_unlocked: flag("COUNTRY_RACE_bBuffaloUnlocked"),
        marshall_unlocked: flag("COUNTRY_RACE_bMarshallUnlocked"),
    }
}

script_group! {
    /// Story extras kept as plain script globals.
    ExtraProgress {
        /// EPSDESERT_DISTANCE_RUN: metres run in the desert for the Epsilon robes.
        epsilon_desert_meters: float("EPSDESERT_DISTANCE_RUN"),
        /// g_iCurrentEpsilonPayment: dollars donated so far.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        epsilon_donated: int("g_iCurrentEpsilonPayment"),
        epsilon_cash_stolen: flag("g_bStoleEpsilonCash"),
        /// EPSCAR_STAGE: Epsilon car deliveries bitset.
        epsilon_cars: int("EPSCAR_STAGE"),
        /// MURDER_MYSTERY_PROGRESS bitset (the Next-Gen murder mystery).
        murder_mystery_progress: int("MURDER_MYSTERY_PROGRESS"),
        peyote_progression_complete: flag("PEYOTE_PROGRESSION_COMPLETE"),
        /// HUNTING_HISCORE_FREE_MODE: free-mode hunting high score.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        hunting_high_score: int("HUNTING_HISCORE_FREE_MODE"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        hunting_gold_time_ms: int("HUNTING_LOWEST_TIME_GOLD"),
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
        rc_events: int("RC_EVENTS"),
    }
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Rampage {
    /// Rampage 1-5.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 5)))]
    pub number: u32,
    /// MedalIndex: -1 not played, 0 none, 1 bronze, 2 silver, 3 gold.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 3)))]
    pub medal: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 2147483647)))]
    pub high_score: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Lesson {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z_]{3,32}$")))]
    pub id: String,
    /// eMedal: 0 none, 1 bronze, 2 silver, 3 gold.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub medal: i64,
    pub passed: bool,
    /// ElapsedTime of the best attempt, seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_seconds: Option<f64>,
    /// LandingDistance (metres from the target).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub landing_distance: Option<f64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Course {
    /// Course index in the game's list.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 31)))]
    pub index: u32,
    /// Rank or medal as stored.
    pub rank: i64,
    /// Best time, seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_seconds: Option<f64>,
}

fn courses(ranks: Vec<i64>, times: Vec<f64>) -> Vec<Course> {
    ranks
        .into_iter()
        .enumerate()
        .take(32)
        .map(|(index, rank)| Course {
            index: index as u32,
            rank,
            time_seconds: times.get(index).copied().filter(|time| *time > 0.0),
        })
        .collect()
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Activities {
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub rampages: Vec<Rampage>,
    /// Triathlons (3).
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub triathlons: Vec<Course>,
    /// Off-road races, storage order; the per-race best place is in `offroadBestPlaces`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub offroad_races: Vec<Course>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub offroad_best_places: Vec<i64>,
    /// SPTT: stunt plane time trials (5).
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub stunt_plane_trials: Vec<Course>,
    /// iSeaRaceWon bitset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sea_races_won_bits: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub races: Option<RaceStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stock_car: Option<StockCarStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub darts: Option<DartsStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub golf: Option<GolfStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tennis: Option<TennisStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assassinations: Option<AssassinationStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub towing: Option<TowingStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trafficking: Option<TraffickingStats>,
    /// TAXI_MISSION_PASSED0-9: Taxi job passes by job type.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub taxi_jobs_passed: Vec<i64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub taxi_jobs_failed: Vec<i64>,
    /// Bail bond (Maude) failures by bounty, as stored.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub bail_bond_fails: Vec<i64>,
    /// Times each of the 19 stores was robbed.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub stores_robbed: Vec<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extras: Option<ExtraProgress>,
}

pub fn activities(globals: &Node<'_, '_>) -> Activities {
    let rampages = globals
        .path(&[h("RAMPAGE_SAVED_ARRAY"), h("structRampagePlayerData")])
        .map(|node| node.structs())
        .unwrap_or_default()
        .iter()
        .take(5)
        .enumerate()
        .map(|(index, (_, node))| Rampage {
            number: index as u32 + 1,
            medal: node.int(h("MedalIndex")).unwrap_or(-1),
            high_score: node.int(h("HighScore")).unwrap_or(-1),
        })
        .collect();
    let child = |a: &str, b: &str| globals.path(&[h(a), h(b)]);
    let taxi = ints(child("TAXI_SAVED_STRUCT", "TAXI_MISSION_ARRAY"));
    Activities {
        rampages,
        triathlons: courses(
            ints(child("TRIATHLON_SAVED_STRUCT", "TRI_RANKS")),
            floats(child("TRIATHLON_SAVED_STRUCT", "TRI_TIMES")),
        ),
        offroad_races: courses(
            ints(child("OFFROAD_SAVED_STRUCT", "OFFROAD_RANKS")),
            floats(child("OFFROAD_SAVED_STRUCT", "OFFROAD_TIMES")),
        ),
        offroad_best_places: ints(child("OFFROAD_SAVED_STRUCT", "OFFROAD_iBestPlaces")),
        stunt_plane_trials: courses(
            ints(child("SPTT_DATA_SAVED_STRUCT", "SPTT_RANKS")),
            floats(child("SPTT_DATA_SAVED_STRUCT", "SPTT_TIMES")),
        ),
        sea_races_won_bits: globals
            .child(h("SEA_RACE_SAVED_STRUCT"))
            .and_then(|node| node.int(h("iSeaRaceWon"))),
        races: RaceStats::read(globals.child(h("STREET_RACE_SAVED_STRUCT"))),
        stock_car: StockCarStats::read(globals.child(h("COUNTRY_RACE_SAVED_STRUCT"))),
        darts: DartsStats::read(globals.child(h("DARTS_SAVED_STRUCT"))),
        golf: GolfStats::read(globals.child(h("GOLF_SAVED_STRUCT"))),
        tennis: TennisStats::read(globals.child(h("TENNIS_SAVE_DATA"))),
        assassinations: AssassinationStats::read(globals.child(h("ASSASSIN_SAVED_STRUCT"))),
        towing: TowingStats::read(globals.child(h("TOWING_SAVED_STRUCT"))),
        trafficking: TraffickingStats::read(globals.child(h("TRAFFICKING_SAVED_STRUCT"))),
        taxi_jobs_passed: taxi.iter().step_by(2).take(16).copied().collect(),
        taxi_jobs_failed: taxi.iter().skip(1).step_by(2).take(16).copied().collect(),
        bail_bond_fails: ints(child("BAIL_BOND_SAVED_STRUCT", "BB_FailsNP"))
            .into_iter()
            .take(8)
            .collect(),
        stores_robbed: ints(child(
            "SHOPROBBERIES_SAVED_STRUCT",
            "ShopRob_NumTimesRobbed_Array",
        ))
        .into_iter()
        .take(32)
        .collect(),
        extras: ExtraProgress::read(Some(*globals)),
    }
}

/// Flight School lessons of one character (`structPilotSchool_p<n>`).
pub fn flight_school(globals: &Node<'_, '_>, character: usize) -> Vec<Lesson> {
    const LESSONS: [(&str, &str); 12] = [
        ("PSC_Takeoff", "takeoff"),
        ("PSC_Landing", "landing"),
        ("PSC_Inverted", "inverted"),
        ("PSC_Knifing", "knifing"),
        ("PSC_loopTheLoop", "loop_the_loop"),
        ("PSC_FlyLow", "fly_low"),
        ("PSC_DaringLanding", "daring_landing"),
        ("PSC_planeCourse", "plane_course"),
        ("PSC_heliCourse", "heli_course"),
        ("PSC_heliSpeedRun", "heli_speed_run"),
        ("PSC_parachuteOntoTarget", "parachute_onto_target"),
        ("PSC_chuteOntoMovingTarg", "chute_onto_moving_target"),
    ];
    let Some(school) = globals
        .child(FLIGHT_SCHOOL)
        .and_then(|node| node.child(h(&format!("structPilotSchool_p{character}"))))
    else {
        return Vec::new();
    };
    LESSONS
        .iter()
        .filter_map(|(member, id)| {
            let lesson = school.child(h(member))?;
            Some(Lesson {
                id: (*id).to_owned(),
                medal: lesson.int(h("eMedal"))?.clamp(0, 3),
                passed: lesson
                    .int(h("HasPassedLesson"))
                    .is_some_and(|value| value != 0),
                time_seconds: lesson
                    .float(h("ElapsedTime"))
                    .filter(|time| *time >= 0.0)
                    .map(|time| round(time, 1000.0)),
                landing_distance: lesson
                    .float(h("LandingDistance"))
                    .filter(|distance| *distance >= 0.0)
                    .map(|distance| round(distance, 1000.0)),
            })
        })
        .collect()
}

/// PP_INFO_STRUCT.PP_CURRENT_PED: 0 Michael, 1 Franklin, 2 Trevor.
pub fn current_character(globals: &Node<'_, '_>) -> Option<i64> {
    globals.child(h("PP_INFO_STRUCT"))?.int(h("PP_CURRENT_PED"))
}

pub fn save_version(globals: &Node<'_, '_>) -> Option<f64> {
    globals
        .float(h("fSaveVersion"))
        .map(|value| round(value, 1000.0))
}

pub fn character_name(index: i64) -> Option<&'static str> {
    usize::try_from(index)
        .ok()
        .and_then(|index| CHARACTERS.get(index).copied())
}

/// Story flow flags that are set (`MF_CONTROL_FLAGIDS`), by name without the `FLAG_`
/// prefix, lower-cased: unlocks (`air_veh_para_unlocked`), heist choices, events seen.
pub fn flow_flags(globals: &Node<'_, '_>) -> Vec<String> {
    let Some(flags) = globals.path(&[
        h("FLOW_STRUCT"),
        h("MF_CONTROLS_STRUCT"),
        h("MF_CONTROL_FLAGIDS"),
    ]) else {
        return Vec::new();
    };
    FLOW_FLAGS
        .iter()
        .filter(|name| flags.int(h(name)).is_some_and(|value| value != 0))
        .map(|name| name.trim_start_matches("FLAG_").to_ascii_lowercase())
        .collect()
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shops {
    /// Visits per shop type.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub barber_visits: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub clothes_shop_visits: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub tattoo_parlour_visits: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub mod_shop_visits: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub gun_shop_visits: Option<i64>,
    /// SHOP_TYPES_VISITED: one bit per shop type entered at least once.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u32)))]
    pub shop_types_visited_bits: Option<i64>,
    /// CONTENT_VEHICLES, CONTENT_WEAPONS, CONTENT_GAME...: how many DLC items of each kind
    /// the shops had registered at the last check (used to badge new stock), in the order
    /// vehicles, weapons, clothes, hairdos, tattoos, game.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6), inner(range(min = -1, max = 65535))))]
    pub dlc_content_counts: Vec<i64>,
}

pub fn shops(globals: &Node<'_, '_>) -> Option<Shops> {
    let shop = globals.child(h("SHOP_SAVED_DATA_STRUCT"))?;
    let count = |name: &str| shop.int(h(name)).map(|value| value.clamp(0, 100_000));
    Some(Shops {
        barber_visits: count("iHairdoShopVisits"),
        clothes_shop_visits: count("iClothesShopVisits"),
        tattoo_parlour_visits: count("iTattooShopVisits"),
        mod_shop_visits: count("iCarmodShopVisits"),
        gun_shop_visits: count("iGunShopVisits"),
        shop_types_visited_bits: shop
            .int(h("SHOP_TYPES_VISITED"))
            .map(|bits| i64::from(bits as u32)),
        dlc_content_counts: [
            "CONTENT_VEHICLES",
            "CONTENT_WEAPONS",
            "CONTENT_CLOTHES",
            "CONTENT_HAIRDOS",
            "CONTENT_TATTOOS",
            "CONTENT_GAME",
        ]
        .iter()
        .filter_map(|name| shop.int(h(name)).map(|value| value.clamp(-1, 65_535)))
        .collect(),
    })
}

/// Strippers and booty-call contacts in `BOOTY_CALLS` order.
const BOOTY_CALLS: [(&str, &str); 10] = [
    ("BC_STRIPPER_JULIET", "juliet"),
    ("BC_STRIPPER_NIKKI", "nikki"),
    ("BC_STRIPPER_CHASTITY", "chastity"),
    ("BC_STRIPPER_CHEETAH", "cheetah"),
    ("BC_STRIPPER_SAPPHIRE", "sapphire"),
    ("BC_STRIPPER_INFERNUS", "infernus"),
    ("BC_STRIPPER_FUFU", "fufu"),
    ("BC_STRIPPER_PEACH", "peach"),
    ("BC_TAXI_LIZ", "liz"),
    ("BC_HITCHER_GIRL", "ursula"),
];

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BootyCall {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z]{2,16}$")))]
    pub contact: String,
    /// How much she likes the character (the game unlocks the booty call at a threshold).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub like: i64,
    /// Her number is in the character's phone.
    pub unlocked: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StripClub {
    /// Vanilla Unicorn reputation (starts at 50).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub reputation: Option<i64>,
    /// Contacts with any like or an unlocked number.
    #[cfg_attr(feature = "schemas", schemars(length(max = 10)))]
    pub booty_calls: Vec<BootyCall>,
}

/// One character's strip club standing (`STRIP_CLUB_SAVED_ARRAY/SAVED_STRIP_CLUB_<NAME>`).
pub fn strip_club(globals: &Node<'_, '_>, character: &str) -> Option<StripClub> {
    let record = globals.path(&[
        h("STRIP_CLUB_SAVED_ARRAY"),
        h(&format!(
            "SAVED_STRIP_CLUB_{}",
            character.to_ascii_uppercase()
        )),
    ])?;
    let reputation = record
        .path(&[h("STRIP_CLUBS"), h("STRIP_CLUB_LOW")])
        .and_then(|club| club.int(h("stripClubReputation")))
        .map(|value| value.clamp(0, 100));
    let calls = record.child(h("BOOTY_CALLS"));
    let booty_calls = BOOTY_CALLS
        .iter()
        .filter_map(|(member, contact)| {
            let call = calls.as_ref()?.child(h(member))?;
            let like = call.int(h("bootyCallLike")).unwrap_or(0).clamp(0, 100_000);
            let unlocked = call.int(h("bootyCallActivated")).is_some_and(|on| on != 0);
            (like > 0 || unlocked).then(|| BootyCall {
                contact: (*contact).to_owned(),
                like,
                unlocked,
            })
        })
        .collect();
    Some(StripClub {
        reputation,
        booty_calls,
    })
}
