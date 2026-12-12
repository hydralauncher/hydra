//! Engine structures of the code frame, read through their PSO schema by name. Structure and
//! member names are RAGE parser names (alexguirre/rage-parser-dumps, MIT, build 1491.50);
//! item, mission and collectable keys are lower-case Jenkins hashes of game ids taken from the
//! build 1491.50 decompiled scripts (names only). Name tables and their sources are in `names`.
//!
//! Collectable lists keep a fixed order in every save of builds 1207 to 1491: the turn-in list
//! holds bones, rock carvings, orchids, 144 cigarette cards, legendary fishing spots and fish,
//! gator egg nests, taxidermy orders, 6 unnamed keys, taxidermy marital items and exotics
//! stages. Every key except the cards and the 6 is matched by hash; the card block is known by
//! its position (144 = 12 sets of 12, and found counts follow the card documents held).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use serde::Serialize;

use super::names::{self, Entry};
use crate::formats::rage::{Array, Frame, Obj, joaat, joaat_lower, kind};

/// Bound on how many records of one list are walked.
const MAX_RECORDS: usize = 65_536;

macro_rules! h {
    ($name:literal) => {
        const { joaat($name) }
    };
}

macro_rules! id {
    ($name:literal) => {
        const { joaat_lower($name) }
    };
}

/// A stable snake_case name, or `0x` and the 8-digit key when the key has no public name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Name(Cow<'static, str>);

#[cfg(feature = "schemas")]
impl schemars::JsonSchema for Name {
    fn schema_name() -> Cow<'static, str> {
        "Rdr2Name".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": "^([a-z0-9_]{1,80}|0x[0-9a-f]{8})$",
        })
    }
}

impl Name {
    fn known(name: &'static str) -> Self {
        Self(Cow::Borrowed(name))
    }

    fn owned(name: String) -> Self {
        Self(Cow::Owned(name))
    }

    fn raw(key: u32) -> Self {
        Self(Cow::Owned(format!("0x{key:08x}")))
    }
}

/// Item ids by hash, from the item catalog.
fn item_name(id: u32) -> Option<Name> {
    static TABLE: OnceLock<HashMap<u32, &'static str>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        crate::table_data::lines(names::ITEMS_RAW)
            .into_iter()
            .map(|name| (joaat_lower(name), name))
            .collect()
    });
    table.get(&id).map(|&name| Name::known(name))
}

/// Names the keys of a compendium list. A key matched by hash takes its entry's name. When the
/// list has the table's length and every matched key sits at its table position, the other keys
/// take the name at their position. Anything else keeps its raw key.
fn entry_names(table: &[Entry], keys: &[u32]) -> Vec<Name> {
    let hashes: Vec<Option<u32>> = table.iter().map(|entry| entry.0.map(joaat_lower)).collect();
    let in_order = keys.len() == table.len()
        && keys
            .iter()
            .zip(&hashes)
            .all(|(key, hash)| hash.is_none_or(|hash| hash == *key));
    keys.iter()
        .enumerate()
        .map(|(at, &key)| {
            let by_key = hashes.iter().position(|hash| *hash == Some(key));
            by_key
                .or_else(|| in_order.then_some(at))
                .and_then(|n| table.get(n)?.1)
                .map_or_else(|| Name::raw(key), Name::known)
        })
        .collect()
}

/// The records of a compendium list with their names.
fn named_records<'f, 'a>(list: Option<Array<'f, 'a>>, table: &[Entry]) -> Vec<(Name, Obj<'f, 'a>)> {
    let Some(list) = list else {
        return Vec::new();
    };
    let records: Vec<Obj<'f, 'a>> = list.objs().take(MAX_RECORDS).collect();
    let keys: Vec<u32> = records
        .iter()
        .map(|record| record.u32(h!("name")).unwrap_or(0))
        .collect();
    entry_names(table, &keys).into_iter().zip(records).collect()
}

/// Names of the records whose `flag` is set, at most `cap` (the page count the schema allows).
fn flagged(records: &[(Name, Obj<'_, '_>)], flag: u32, cap: usize) -> Vec<Name> {
    records
        .iter()
        .filter(|(_, record)| record.bool(flag).unwrap_or(false))
        .map(|(name, _)| name.clone())
        .take(cap)
        .collect()
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Version {
    /// CMasterVersionSaveStructure.labeledBuildVersion, e.g. 1491.5 for build 1491.50.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1000, max = 10000)))]
    pub build: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub save_version: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub script_version: i64,
}

pub fn version(frame: &Frame<'_>) -> Option<Version> {
    let master = frame.first(h!("CMasterVersionSaveStructure"))?;
    Some(Version {
        build: (f64::from(master.f32(h!("labeledBuildVersion"))?) * 100.0).round() / 100.0,
        save_version: master.number(h!("saveVersion"))?,
        script_version: master.number(h!("scriptVersion"))?,
    })
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameClock {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1899, max = 9999)))]
    pub year: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 12)))]
    pub month: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 31)))]
    pub day: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 23)))]
    pub hour: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 59)))]
    pub minute: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 59)))]
    pub second: i64,
}

pub struct SimpleVariables {
    pub clock: Option<GameClock>,
    pub money_cheated: Option<i64>,
}

pub fn simple_variables(frame: &Frame<'_>) -> Option<SimpleVariables> {
    let vars = frame.first(h!("CSimpleVariablesSaveStructure"))?;
    let clock = (|| {
        Some(GameClock {
            year: vars.number(h!("GameClockYear"))?,
            month: vars.number(h!("GameClockMonth"))?,
            day: vars.number(h!("GameClockDay"))?,
            hour: vars.number(h!("GameClockHour"))?,
            minute: vars.number(h!("GameClockMinute"))?,
            second: vars.number(h!("GameClockSecond"))?,
        })
    })();
    Some(SimpleVariables {
        clock,
        money_cheated: vars.number(h!("moneyCheated")),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Character {
    Arthur,
    John,
    Other,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Player {
    pub character: Character,
    /// Model hash when the model is neither Arthur (player_zero) nor John (player_three).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub health: Option<f64>,
}

pub fn player(frame: &Frame<'_>) -> Option<Player> {
    let ped = frame.first(h!("CPlayerPedSaveStructure"))?;
    let model = ped.u32(h!("ModelHashKey"))?;
    let character = match model {
        m if m == id!("player_zero") => Character::Arthur,
        m if m == id!("player_three") => Character::John,
        _ => Character::Other,
    };
    Some(Player {
        character,
        model: (character == Character::Other).then_some(model),
        health: ped
            .f32(h!("fHealth"))
            .map(|value| (f64::from(value) * 10.0).round() / 10.0),
    })
}

/// Mission records by medal. eMissionRating: INCOMPLETE 0, SKIPPED 1, COMPLETE 2, BRONZE 3,
/// SILVER 4, GOLD 5.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MissionRecords {
    /// Missions in CSaveMissions (story and stranger missions the player has started).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub recorded: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub incomplete: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub skipped: u32,
    /// Passed with no medal level stored.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub completed_no_medal: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub bronze: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub silver: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub gold: u32,
    /// Passed in any way (rating 2 to 5).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub passed: u32,
}

pub fn missions(frame: &Frame<'_>) -> Option<MissionRecords> {
    let list = frame.first(h!("CSaveMissions"))?.array(h!("missions"))?;
    let mut out = MissionRecords::default();
    for mission in list.objs().take(MAX_RECORDS) {
        out.recorded += 1;
        match mission.number(h!("rating")) {
            Some(0) => out.incomplete += 1,
            Some(1) => out.skipped += 1,
            Some(2) => out.completed_no_medal += 1,
            Some(3) => out.bronze += 1,
            Some(4) => out.silver += 1,
            Some(5) => out.gold += 1,
            _ => {}
        }
    }
    out.passed = out.completed_no_medal + out.bronze + out.silver + out.gold;
    Some(out)
}

/// The nine story challenge lines, rank 0 to 10 each.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Challenges {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub bandit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub explorer: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub gambler: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub herbalist: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub horseman: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub master_hunter: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub sharpshooter: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub survivalist: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub weapons_expert: Option<u32>,
    /// Sum of the nine ranks (0 to 90).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 90)))]
    pub total_ranks: u32,
    /// Lines at rank 10, the "complete all challenges" count of the completion formula.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub lines_completed: u32,
}

pub fn challenges(frame: &Frame<'_>) -> Option<Challenges> {
    let list = frame
        .first(h!("CSaveChallenges"))?
        .array(h!("savedChallenges"))?;
    let mut out = Challenges::default();
    let mut any = false;
    for challenge in list.objs().take(MAX_RECORDS) {
        if challenge.type_hash != h!("CSaveChallengeLinear") {
            continue;
        }
        let (Some(name), Some(rank)) = (challenge.u32(h!("name")), challenge.u32(h!("rank")))
        else {
            continue;
        };
        let slot = match name {
            n if n == id!("SP_CHAL_BAND_ROOT") => &mut out.bandit,
            n if n == id!("SP_CHAL_EXPL_ROOT") => &mut out.explorer,
            n if n == id!("SP_CHAL_GAMB_ROOT") => &mut out.gambler,
            n if n == id!("SP_CHAL_HERB_ROOT") => &mut out.herbalist,
            n if n == id!("SP_CHAL_HORSE_ROOT") => &mut out.horseman,
            n if n == id!("SP_CHAL_HUNT_ROOT") => &mut out.master_hunter,
            n if n == id!("SP_CHAL_SHOT_ROOT") => &mut out.sharpshooter,
            n if n == id!("SP_CHAL_SURV_ROOT") => &mut out.survivalist,
            n if n == id!("SP_CHAL_WEAP_ROOT") => &mut out.weapons_expert,
            _ => continue,
        };
        if slot.is_none() {
            *slot = Some(rank);
            out.total_ranks = out.total_ranks.saturating_add(rank);
            out.lines_completed += u32::from(rank >= 10);
            any = true;
        }
    }
    any.then_some(out)
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: u32,
    pub total: u32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GangRecords {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub gangs: u32,
    pub camps_found: u32,
    pub hideouts_found: u32,
    pub ambushes_survived: u32,
    pub unique_encounters: u32,
    pub bounties_captured: u32,
    pub members_killed: u32,
}

/// Compendium entries. "Studied" is the schema's wasObserved flag.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Compendium {
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"done": {"type": "integer", "maximum": 178}, "total": {"type": "integer", "maximum": 178}})))]
    pub animals_discovered: Progress,
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"done": {"type": "integer", "maximum": 178}, "total": {"type": "integer", "maximum": 178}})))]
    pub animals_studied: Progress,
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"done": {"type": "integer", "maximum": 43}, "total": {"type": "integer", "maximum": 43}})))]
    pub plants_studied: Progress,
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"done": {"type": "integer", "maximum": 30}, "total": {"type": "integer", "maximum": 30}})))]
    pub fish_studied: Progress,
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"done": {"type": "integer", "maximum": 19}, "total": {"type": "integer", "maximum": 19}})))]
    pub horses_studied: Progress,
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"done": {"type": "integer", "maximum": 64}, "total": {"type": "integer", "maximum": 64}})))]
    pub weapons_owned: Progress,
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"done": {"type": "integer", "maximum": 79}, "total": {"type": "integer", "maximum": 79}})))]
    pub equipment_owned: Progress,
    /// Sum of numBroken over horse breeds.
    pub horses_broken: u32,
    /// Highest bond level reached with any breed (0 to 4).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub highest_bonding_level: u32,
    pub gangs: GangRecords,
    /// Animal pages discovered, by name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 178)))]
    pub discovered_animals: Vec<Name>,
    /// Animal pages studied, by name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 178)))]
    pub studied_animals: Vec<Name>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 43)))]
    pub studied_plants: Vec<Name>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 30)))]
    pub studied_fish: Vec<Name>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 19)))]
    pub studied_horses: Vec<Name>,
    /// Weapon pages owned at least once. Eight pages have no public key and stay raw.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub owned_weapons: Vec<Name>,
    /// Equipment pages owned, by item id.
    #[cfg_attr(feature = "schemas", schemars(length(max = 79)))]
    pub owned_equipment: Vec<Name>,
    /// Fish species caught, with the catch per bait or lure.
    #[cfg_attr(feature = "schemas", schemars(length(max = 30)))]
    pub fish_caught: Vec<FishCatches>,
    /// Horse breeds with a record: broken, bonded or coats ridden.
    #[cfg_attr(feature = "schemas", schemars(length(max = 19)))]
    pub horse_breeds: Vec<HorseBreed>,
    /// The gang pages, in compendium order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub gang_records: Vec<GangRecord>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FishCatches {
    pub name: Name,
    /// Sum of the catches below.
    pub caught: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub lures: Vec<LureCatch>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LureCatch {
    /// Bait or lure item id.
    pub lure: Name,
    pub caught: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HorseBreed {
    pub name: Name,
    pub studied: bool,
    pub broken: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub highest_bonding_level: u32,
    /// Coats ridden (common and uncommon), by horse model without its `a_c_horse_` prefix.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub coats_ridden: Vec<Name>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GangRecord {
    /// Game gang id without `GANG_`: exconfed, odriscoll, inbred, savages, ranchers, banditos.
    pub name: Name,
    pub camps_found: u32,
    pub hideouts_found: u32,
    pub ambushes_survived: u32,
    pub unique_encounters: u32,
    pub bounties_captured: u32,
    pub members_killed: u32,
}

fn coat_name(key: u32) -> Name {
    static TABLE: OnceLock<HashMap<u32, &'static str>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        names::HORSE_COATS
            .iter()
            .map(|&model| {
                let coat = model.strip_prefix("a_c_horse_").unwrap_or(model);
                (joaat_lower(model), coat)
            })
            .collect()
    });
    table
        .get(&key)
        .map_or_else(|| Name::raw(key), |&coat| Name::known(coat))
}

fn count(list: Option<Array<'_, '_>>, flag: u32) -> Progress {
    let Some(list) = list else {
        return Progress::default();
    };
    let mut out = Progress::default();
    for item in list.objs().take(MAX_RECORDS) {
        out.total += 1;
        out.done += u32::from(item.bool(flag).unwrap_or(false));
    }
    out
}

pub fn compendium(frame: &Frame<'_>) -> Option<Compendium> {
    let arrays = frame
        .first(h!("CSaveCompendium"))?
        .obj(h!("compendiumArrays"))?;
    let animals = arrays.array(h!("animalItems"));
    let mut out = Compendium {
        animals_discovered: count(animals, h!("wasDiscovered")),
        animals_studied: count(animals, h!("wasObserved")),
        plants_studied: count(arrays.array(h!("herbItems")), h!("wasObserved")),
        fish_studied: count(arrays.array(h!("fishItems")), h!("wasObserved")),
        horses_studied: count(arrays.array(h!("horseItems")), h!("wasObserved")),
        weapons_owned: count(arrays.array(h!("weaponItems")), h!("hasOwned")),
        equipment_owned: count(arrays.array(h!("equipmentItems")), h!("owned")),
        ..Compendium::default()
    };
    let animals = named_records(animals, &names::ANIMALS);
    out.discovered_animals = flagged(&animals, h!("wasDiscovered"), 178);
    out.studied_animals = flagged(&animals, h!("wasObserved"), 178);
    let plants = named_records(arrays.array(h!("herbItems")), &names::PLANTS);
    out.studied_plants = flagged(&plants, h!("wasObserved"), 43);
    let weapons = named_records(arrays.array(h!("weaponItems")), &names::WEAPONS);
    out.owned_weapons = flagged(&weapons, h!("hasOwned"), 64);
    let equipment = named_records(arrays.array(h!("equipmentItems")), &names::EQUIPMENT);
    out.owned_equipment = flagged(&equipment, h!("owned"), 79);

    let fish = named_records(arrays.array(h!("fishItems")), &names::FISH);
    out.studied_fish = flagged(&fish, h!("wasObserved"), 30);
    for (name, item) in &fish {
        let lures: Vec<LureCatch> = item
            .array(h!("lures"))
            .into_iter()
            .flat_map(|list| list.objs().take(MAX_RECORDS).collect::<Vec<_>>())
            .filter_map(|lure| {
                let caught = clamp_u32(lure.number(h!("numCaught")).unwrap_or(0));
                let id = lure.u32(h!("lureName")).unwrap_or(0);
                (caught > 0).then(|| LureCatch {
                    lure: item_name(id).unwrap_or_else(|| Name::raw(id)),
                    caught,
                })
            })
            .take(32)
            .collect();
        if !lures.is_empty() && out.fish_caught.len() < 30 {
            out.fish_caught.push(FishCatches {
                name: name.clone(),
                caught: lures
                    .iter()
                    .fold(0u32, |sum, lure| sum.saturating_add(lure.caught)),
                lures,
            });
        }
    }

    let horses = named_records(arrays.array(h!("horseItems")), &names::HORSE_BREEDS);
    out.studied_horses = flagged(&horses, h!("wasObserved"), 19);
    for (name, item) in &horses {
        let broken = clamp_u32(item.number(h!("numBroken")).unwrap_or(0));
        let level = clamp_u32(item.number(h!("highestBondingLevel")).unwrap_or(0));
        out.horses_broken = out.horses_broken.saturating_add(broken);
        out.highest_bonding_level = out.highest_bonding_level.max(level);
        let coats_ridden: Vec<Name> = [h!("commonCoatsRode"), h!("uncommonCoatsRode")]
            .into_iter()
            .filter_map(|member| item.array(member))
            .flat_map(|list| list.u32s().take(64).collect::<Vec<_>>())
            .take(64)
            .map(coat_name)
            .collect();
        let studied = item.bool(h!("wasObserved")).unwrap_or(false);
        if (studied || broken > 0 || level > 0 || !coats_ridden.is_empty())
            && out.horse_breeds.len() < 19
        {
            out.horse_breeds.push(HorseBreed {
                name: name.clone(),
                studied,
                broken,
                highest_bonding_level: level,
                coats_ridden,
            });
        }
    }

    for (name, item) in named_records(arrays.array(h!("gangItems")), &names::GANGS) {
        let len = |member: u32| item.array(member).map_or(0, |list| list.count as u32);
        let num = |member: u32| clamp_u32(item.number(member).unwrap_or(0));
        let record = GangRecord {
            name,
            camps_found: len(h!("campsFound")),
            hideouts_found: len(h!("hideoutsFound")),
            ambushes_survived: num(h!("ambushesSurvived")),
            unique_encounters: num(h!("uniqueEncounters")),
            bounties_captured: num(h!("bountiesCaptured")),
            members_killed: num(h!("gangMembersKilled")),
        };
        let g = &mut out.gangs;
        g.gangs += 1;
        g.camps_found = g.camps_found.saturating_add(record.camps_found);
        g.hideouts_found = g.hideouts_found.saturating_add(record.hideouts_found);
        g.ambushes_survived = g.ambushes_survived.saturating_add(record.ambushes_survived);
        g.unique_encounters = g.unique_encounters.saturating_add(record.unique_encounters);
        g.bounties_captured = g.bounties_captured.saturating_add(record.bounties_captured);
        g.members_killed = g.members_killed.saturating_add(record.members_killed);
        if out.gang_records.len() < 6 {
            out.gang_records.push(record);
        }
    }
    Some(out)
}

fn clamp_u32(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}

/// One collectable family. `found` counts items found (state 1 or 2), `turnedIn` items handed
/// in (state 2, eCollectableUniqueFindAndTurnInState).
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub found: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turned_in: Option<u32>,
    pub total: u32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    /// BONE_00..BONE_29.
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 30}, "turnedIn": {"type": "integer", "maximum": 30}, "total": {"type": "integer", "maximum": 30}})))]
    pub dinosaur_bones: Collection,
    /// ROCK_00_GRZ..ROCK_09_ROA.
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 10}, "turnedIn": {"type": "integer", "maximum": 10}, "total": {"type": "integer", "maximum": 10}})))]
    pub rock_carvings: Collection,
    /// TREASURE_HUNT_LOOT_01..24 (treasure map rewards).
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 24}, "turnedIn": {"type": "integer", "maximum": 24}, "total": {"type": "integer", "maximum": 24}})))]
    pub treasures: Collection,
    /// LEGENDARY_FISH_01..14.
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 14}, "turnedIn": {"type": "integer", "maximum": 14}, "total": {"type": "integer", "maximum": 14}})))]
    pub legendary_fish: Collection,
    /// LEGENDARY_FISHING_SPOT_01..14.
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 14}, "turnedIn": {"type": "integer", "maximum": 14}, "total": {"type": "integer", "maximum": 14}})))]
    pub legendary_fishing_spots: Collection,
    /// TAXIDERMY_ORDER_01..05.
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 5}, "turnedIn": {"type": "integer", "maximum": 5}, "total": {"type": "integer", "maximum": 5}})))]
    pub taxidermy_orders: Collection,
    /// EXOTIC_STAGE_01..06 (Algernon Wasp's exotics requests).
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 6}, "turnedIn": {"type": "integer", "maximum": 6}, "total": {"type": "integer", "maximum": 6}})))]
    pub exotics_stages: Collection,
    /// The 144 cigarette cards (12 sets of 12).
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 144}, "turnedIn": {"type": "integer", "maximum": 144}, "total": {"type": "integer", "maximum": 144}})))]
    pub cigarette_cards: Collection,
    /// The 180 wild orchids of the "Duchesses and Other Animals" quest (ORCHID_*).
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 180}, "turnedIn": {"type": "integer", "maximum": 180}, "total": {"type": "integer", "maximum": 180}})))]
    pub orchids: Collection,
    /// GATOR_EGG_NEST_01..19.
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 19}, "turnedIn": {"type": "integer", "maximum": 19}, "total": {"type": "integer", "maximum": 19}})))]
    pub gator_egg_nests: Collection,
    /// WILDERNESS_CHEST_01..82.
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 82}, "turnedIn": {"type": "integer", "maximum": 82}, "total": {"type": "integer", "maximum": 82}})))]
    pub wilderness_chests: Collection,
    /// Every unique "find and turn in" collectable.
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 435}, "turnedIn": {"type": "integer", "maximum": 435}, "total": {"type": "integer", "maximum": 435}})))]
    pub all_turn_in: Collection,
    /// Every unique "find and keep" collectable (treasure map loot and wilderness chests).
    #[cfg_attr(feature = "schemas", schemars(extend("type" = "object", "properties" = {"found": {"type": "integer", "maximum": 106}, "turnedIn": {"type": "integer", "maximum": 106}, "total": {"type": "integer", "maximum": 106}})))]
    pub all_keep: Collection,
    /// GATOR_EGGS, a repeatable find-and-turn-in collectable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gator_eggs: Option<Repeatable>,
    /// CAROLINA_PARAKEETS, a repeatable find-and-turn-in collectable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carolina_parakeets: Option<Repeatable>,
    /// Every unique collectable found (state 1 or 2), by lower-case game key. Cigarette cards
    /// have no public key names: they are `cigarette_card_` and their 8-digit key.
    #[cfg_attr(feature = "schemas", schemars(length(max = 541)))]
    pub found_items: Vec<Name>,
    /// The turn-in collectables handed in (state 2).
    #[cfg_attr(feature = "schemas", schemars(length(max = 435)))]
    pub turned_in_items: Vec<Name>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Repeatable {
    pub found: u32,
    pub turned_in: u32,
}

/// Position of the cigarette card block in the turn-in list.
const CARDS: std::ops::Range<usize> = 220..364;
const TURN_IN_LEN: usize = 435;

/// Game keys of the turn-in list in save order; `None` where no public key is known.
fn turn_in_keys() -> &'static [Option<String>] {
    static TABLE: OnceLock<Vec<Option<String>>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut keys: Vec<Option<String>> = Vec::with_capacity(TURN_IN_LEN);
        keys.extend((0..30).map(|n| Some(format!("bone_{n:02}"))));
        for rock in [
            "rock_00_grz",
            "rock_01_grz",
            "rock_02_cml",
            "rock_03_cml",
            "rock_04_bgv",
            "rock_05_bgv",
            "rock_06_hrt",
            "rock_07_hrt",
            "rock_08_roa",
            "rock_09_roa",
        ] {
            keys.push(Some(rock.to_owned()));
        }
        for (orchid, count) in [
            ("dragons", 10),
            ("queens", 10),
            ("rat_tail", 20),
            ("sparrows", 25),
            ("lady_slipper", 15),
            ("acunas_star", 10),
            ("cigar", 10),
            ("clamshell", 10),
            ("ghost", 10),
            ("lady_night", 20),
            ("moccasin", 20),
            ("spider", 10),
            ("night_scented", 10),
        ] {
            keys.extend((1..=count).map(|n| Some(format!("orchid_{orchid}_{n:02}"))));
        }
        keys.extend(CARDS.map(|_| None));
        keys.extend((1..=14).map(|n| Some(format!("legendary_fishing_spot_{n:02}"))));
        keys.extend((1..=14).map(|n| Some(format!("legendary_fish_{n:02}"))));
        keys.extend((1..=19).map(|n| Some(format!("gator_egg_nest_{n:02}"))));
        keys.extend((1..=5).map(|n| Some(format!("taxidermy_order_{n:02}"))));
        keys.extend((0..6).map(|_| None));
        keys.extend((1..=7).map(|n| Some(format!("taxidermy_marital_{n:02}"))));
        keys.extend((1..=6).map(|n| Some(format!("exotic_stage_{n:02}"))));
        keys
    })
}

/// Every known collectable key by hash: the turn-in list, the keep list and the repeatables.
fn collectable_name(key: u32) -> Option<&'static str> {
    static TABLE: OnceLock<HashMap<u32, String>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let keep = (1..=24)
            .map(|n| format!("treasure_hunt_loot_{n:02}"))
            .chain((1..=82).map(|n| format!("wilderness_chest_{n:02}")));
        turn_in_keys()
            .iter()
            .flatten()
            .cloned()
            .chain(keep)
            .chain(["gator_eggs".to_owned(), "carolina_parakeets".to_owned()])
            .map(|name| (joaat_lower(&name), name))
            .collect()
    });
    table.get(&key).map(String::as_str)
}

/// The family a collectable belongs to, by key prefix.
fn family<'c>(out: &'c mut Collectibles, name: &str) -> Option<&'c mut Collection> {
    Some(match name {
        n if n.starts_with("bone_") => &mut out.dinosaur_bones,
        n if n.starts_with("rock_") => &mut out.rock_carvings,
        n if n.starts_with("orchid_") => &mut out.orchids,
        n if n.starts_with("cigarette_card_") => &mut out.cigarette_cards,
        n if n.starts_with("legendary_fishing_spot_") => &mut out.legendary_fishing_spots,
        n if n.starts_with("legendary_fish_") => &mut out.legendary_fish,
        n if n.starts_with("gator_egg_nest_") => &mut out.gator_egg_nests,
        n if n.starts_with("taxidermy_order_") => &mut out.taxidermy_orders,
        n if n.starts_with("exotic_stage_") => &mut out.exotics_stages,
        n if n.starts_with("treasure_hunt_loot_") => &mut out.treasures,
        n if n.starts_with("wilderness_chest_") => &mut out.wilderness_chests,
        _ => return None,
    })
}

fn add(entry: &mut Collection, found: bool, turned_in: Option<bool>) {
    entry.total += 1;
    entry.found += u32::from(found);
    if let Some(turned_in) = turned_in {
        *entry.turned_in.get_or_insert(0) += u32::from(turned_in);
    }
}

pub fn collectibles(frame: &Frame<'_>) -> Option<Collectibles> {
    let arrays = frame
        .first(h!("CSaveCollectables"))?
        .obj(h!("collectableArrays"))?;
    let mut out = Collectibles::default();
    if let Some(list) = arrays.array(h!("uniqueFindAndTurnInItems")) {
        let records: Vec<Obj<'_, '_>> = list.objs().take(MAX_RECORDS).collect();
        let keys: Vec<Option<u32>> = records.iter().map(|item| item.u32(h!("key"))).collect();
        // The card block is only trusted when every named key sits at its usual position.
        let in_order = keys.len() == TURN_IN_LEN
            && keys.iter().zip(turn_in_keys()).all(|(key, name)| {
                name.as_ref()
                    .is_none_or(|name| *key == Some(joaat_lower(name)))
            });
        for (at, (item, key)) in records.iter().zip(keys).enumerate() {
            let state = item.number(h!("state")).unwrap_or(0);
            let (found, turned_in) = (state >= 1, state >= 2);
            add(&mut out.all_turn_in, found, Some(turned_in));
            let Some(key) = key else {
                continue;
            };
            let name = match collectable_name(key) {
                Some(name) => Name::known(name),
                None if in_order && CARDS.contains(&at) => {
                    Name::owned(format!("cigarette_card_{key:08x}"))
                }
                None => Name::raw(key),
            };
            if let Some(entry) = family(&mut out, &name.0) {
                add(entry, found, Some(turned_in));
            }
            if found && out.found_items.len() < 541 {
                out.found_items.push(name.clone());
            }
            if turned_in && out.turned_in_items.len() < TURN_IN_LEN {
                out.turned_in_items.push(name);
            }
        }
    }
    if let Some(list) = arrays.array(h!("uniquefindAndKeepItems")) {
        for item in list.objs().take(MAX_RECORDS) {
            let found = item.bool(h!("found")).unwrap_or(false);
            add(&mut out.all_keep, found, None);
            let Some(key) = item.u32(h!("key")) else {
                continue;
            };
            let name = collectable_name(key).map_or_else(|| Name::raw(key), Name::known);
            if let Some(entry) = family(&mut out, &name.0) {
                add(entry, found, None);
            }
            if found && out.found_items.len() < 541 {
                out.found_items.push(name);
            }
        }
    }
    if let Some(list) = arrays.array(h!("infinateFindAndTurnInItem")) {
        for item in list.objs().take(MAX_RECORDS) {
            let counts = Repeatable {
                found: clamp_u32(item.number(h!("foundCount")).unwrap_or(0)),
                turned_in: clamp_u32(item.number(h!("turnedInCount")).unwrap_or(0)),
            };
            let key = item.u32(h!("key"));
            if key == Some(id!("GATOR_EGGS")) {
                out.gator_eggs = Some(counts);
            } else if key == Some(id!("CAROLINA_PARAKEETS")) {
                out.carolina_parakeets = Some(counts);
            }
        }
    }
    Some(out)
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Map {
    /// CMapDiscoverablesSaveStructure: map locations discovered and their total.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("type" = ["object", "null"], "properties" = {"done": {"type": "integer", "maximum": 1690}, "total": {"type": "integer", "maximum": 1690}})))]
    pub locations: Option<Progress>,
    /// Share of the main fog-of-war buffer revealed, 0 to 100. The buffer covers the whole map
    /// square, sea included, so normal play tops out near 30.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub fog_revealed_percent: Option<f64>,
    /// The same for the second fog buffer (finer grid, purpose unproven).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub secondary_fog_revealed_percent: Option<f64>,
}

pub fn map(frame: &Frame<'_>) -> Map {
    let locations = frame
        .first(h!("CMapDiscoverablesSaveStructure"))
        .and_then(|map| {
            let done = map.array(h!("Discovered"))?.count as u32;
            let left = map.array(h!("NotYetDiscovered"))?.count as u32;
            Some(Progress {
                done,
                total: done.saturating_add(left),
            })
        });
    let fogs: Vec<Obj<'_, '_>> = frame.all(h!("CFogOfWarSaveStructure"));
    // The root names the main buffer "FogOfWar"; the other one is unnamed.
    let main = frame
        .root()
        .and_then(|root| root.obj(h!("FogOfWar")))
        .or_else(|| fogs.first().copied());
    let revealed = |fog: &Obj<'_, '_>| {
        let packed = fog.array(h!("fogOfWarPackedArray"))?.bytes()?;
        if packed.is_empty() {
            return None;
        }
        // Each byte packs two 4-bit cells; any non-zero cell is revealed.
        let cells: u64 = packed
            .iter()
            .map(|&byte| u64::from(byte & 0x0f != 0) + u64::from(byte >> 4 != 0))
            .sum();
        Some((cells as f64 * 10_000.0 / (packed.len() as f64 * 2.0)).round() / 100.0)
    };
    let main_revealed = main.as_ref().and_then(revealed);
    let main_at = main.as_ref().map(Obj::position);
    let secondary = fogs
        .iter()
        .find(|fog| Some(fog.position()) != main_at)
        .and_then(revealed);
    Map {
        locations,
        fog_revealed_percent: main_revealed,
        secondary_fog_revealed_percent: secondary,
    }
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Horse {
    /// Horse item id (lower-case Jenkins hash of e.g. HORSE_BREED_ARABIAN_WHITE).
    pub breed: u32,
    /// The horse item id in lower case: breed and coat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<Name>,
    /// The name the player gave the horse, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub nickname: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub bonding_xp: i64,
    /// In the active-horse slot.
    pub active: bool,
    /// Inventory slot: active_horse, stabled_horse_01, stabled_horse_02 or temporary_horse.
    pub slot: Name,
    /// Tack and other records whose parent is this horse, by item id (quantity is always 1).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub tack: Vec<Name>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Lower-case Jenkins hash of the item id.
    pub id: u32,
    /// The item id in lower case, when the catalog has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<Name>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub quantity: i64,
}

impl Item {
    /// The item's name, or its raw id when it has none.
    fn label(self) -> Name {
        self.name.unwrap_or_else(|| Name::raw(self.id))
    }
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Weapon {
    /// Lower-case Jenkins hash of the weapon id.
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<Name>,
    /// Wear shown on the weapon card, 0 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub degradation_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub permanent_degradation_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub soot_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub rust_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub dirt_percent: Option<f64>,
    pub favourite: bool,
    /// Components fitted to this weapon (records whose parent is the weapon), by item id.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub components: Vec<Name>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    /// Item records in the inventory the game uses (player or backup).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub items: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub weapon_items: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub clothing_items: u32,
    /// Distinct weapon types in ownedWeapons.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65536)))]
    pub weapons_owned: u32,
    /// PROVISION_GOLDBAR_SMALL quantity (the story mode Gold Bar).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub gold_bars: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub gold_nuggets: i64,
    pub using_backup: bool,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub horses: Vec<Horse>,
    /// Distinct weapon types in ownedWeapons, by weapon id.
    #[cfg_attr(feature = "schemas", schemars(length(max = 65536)))]
    pub owned_weapons: Vec<Name>,
    /// Weapon records (the weapons carried and stored), with their wear.
    #[cfg_attr(feature = "schemas", schemars(length(max = 65536)))]
    pub weapons: Vec<Weapon>,
    /// Clothing records (the wardrobe), by item id. Clothing quantity is always 1.
    #[cfg_attr(feature = "schemas", schemars(length(max = 65536)))]
    pub clothing: Vec<Name>,
    /// Every other item record: provisions, documents, kit, ammo, money and so on.
    #[cfg_attr(feature = "schemas", schemars(length(max = 65536)))]
    pub other_items: Vec<Item>,
}

pub struct InventoryRead {
    pub inventory: Inventory,
    pub cash_cents: Option<i64>,
}

/// Horses a save may plausibly list; more is a broken record list.
const MAX_HORSES: usize = 64;
/// Components or tack records kept under one weapon or horse.
const MAX_CHILDREN: usize = 256;

/// A record that other records can name as their parent.
enum Parent {
    Weapon(usize),
    Horse(usize),
}

fn percent(value: Option<f32>) -> Option<f64> {
    value
        .filter(|value| (0.0..=1.0).contains(value))
        .map(|value| (f64::from(value) * 10_000.0).round() / 100.0)
}

/// A fixed-size text member (parser string subtype 0), read up to its first NUL.
fn fixed_text(frame: &Frame<'_>, plain: &[u8], item: &Obj<'_, '_>, member: u32) -> Option<String> {
    let def = frame.structs.get(&item.type_hash)?;
    let field = def.members.iter().find(|field| {
        field.hash == member && field.kind == kind::STRING && field.sub & 0x3f == 0
    })?;
    // The text runs to the next member or the end of the structure.
    let end = def
        .members
        .iter()
        .map(|other| other.offset)
        .filter(|&offset| offset > field.offset)
        .min()
        .unwrap_or(def.size)
        .min(def.size);
    let start = item.position().checked_add(field.offset)?;
    let len = end.checked_sub(field.offset)?.min(64);
    let bytes = plain.get(start..start.checked_add(len)?)?;
    let text = bytes.split(|&byte| byte == 0).next()?;
    let text = std::str::from_utf8(text).ok()?.trim();
    (!text.is_empty() && !text.chars().any(char::is_control)).then(|| text.to_owned())
}

fn horse_slot(slot: u32) -> Name {
    match slot {
        s if s == id!("SLOTID_ACTIVE_HORSE") => Name::known("active_horse"),
        s if s == id!("SLOTID_STABLED_HORSE_01") => Name::known("stabled_horse_01"),
        s if s == id!("SLOTID_STABLED_HORSE_02") => Name::known("stabled_horse_02"),
        s if s == id!("SLOTID_TEMPORARY_HORSE") => Name::known("temporary_horse"),
        s => Name::raw(s),
    }
}

pub fn inventory(frame: &Frame<'_>, plain: &[u8]) -> Option<InventoryRead> {
    let root = frame.first(h!("CPedInventorySaveStructure"))?;
    let using_backup = root.bool(h!("usingBackupInventory")).unwrap_or(false);
    let side = root.obj(if using_backup {
        h!("backupInventory")
    } else {
        h!("playerInventory")
    })?;
    let mut out = Inventory {
        using_backup,
        ..Inventory::default()
    };
    let mut cash = None;
    if let Some(list) = side.array(h!("items")) {
        let records: Vec<Obj<'_, '_>> = list.objs().take(MAX_RECORDS).collect();
        // Weapons and horses first, so that records naming them as parent can nest under them.
        let mut parents: HashMap<i64, Parent> = HashMap::new();
        for item in &records {
            let item_id = item.u32(h!("ItemId")).unwrap_or(0);
            let guid = item.i64(h!("Guid")).unwrap_or(0);
            let slot = item.u32(h!("SlotId")).unwrap_or(0);
            if item.type_hash == h!("CPedInventorySaveStructure__WeaponItem") {
                out.weapon_items += 1;
                if guid != 0 {
                    parents.insert(guid, Parent::Weapon(out.weapons.len()));
                }
                out.weapons.push(Weapon {
                    id: item_id,
                    name: item_name(item_id),
                    degradation_percent: percent(item.f32(h!("Degradation"))),
                    permanent_degradation_percent: percent(item.f32(h!("PermanentDegradation"))),
                    soot_percent: percent(item.f32(h!("Soot"))),
                    rust_percent: percent(item.f32(h!("Rust"))),
                    dirt_percent: percent(item.f32(h!("Dirt"))),
                    favourite: item.bool(h!("IsFavourite")).unwrap_or(false),
                    components: Vec::new(),
                });
            } else if item.type_hash == h!("CPedInventorySaveStructure__HorseItem")
                && out.horses.len() < MAX_HORSES
            {
                if guid != 0 {
                    parents.insert(guid, Parent::Horse(out.horses.len()));
                }
                // UNNAMED_HORSE is the game's placeholder until the player names the horse.
                let nickname = fixed_text(frame, plain, item, h!("Name"))
                    .filter(|text| text != "UNNAMED_HORSE");
                out.horses.push(Horse {
                    breed: item_id,
                    name: item_name(item_id),
                    nickname,
                    bonding_xp: item.number(h!("BondingXp")).unwrap_or(0),
                    active: slot == id!("SLOTID_ACTIVE_HORSE"),
                    slot: horse_slot(slot),
                    tack: Vec::new(),
                });
            }
        }
        for item in &records {
            out.items += 1;
            let item_id = item.u32(h!("ItemId")).unwrap_or(0);
            let slot = item.u32(h!("SlotId")).unwrap_or(0);
            let quantity = item.i64(h!("Quantity")).unwrap_or(0).max(0);
            match item_id {
                i if i == id!("CURRENCY_CASH") && slot == id!("SLOTID_CURRENCY") => {
                    cash = Some(cash.unwrap_or(0i64).saturating_add(quantity));
                }
                i if i == id!("PROVISION_GOLDBAR_SMALL") => {
                    out.gold_bars = out.gold_bars.saturating_add(quantity)
                }
                i if i == id!("PROVISION_GOLD_NUGGET") => {
                    out.gold_nuggets = out.gold_nuggets.saturating_add(quantity)
                }
                _ => {}
            }
            let entry = Item {
                id: item_id,
                name: item_name(item_id),
                quantity,
            };
            match item.type_hash {
                t if t == h!("CPedInventorySaveStructure__WeaponItem")
                    || t == h!("CPedInventorySaveStructure__HorseItem") => {}
                t if t == h!("CPedInventorySaveStructure__ClothingItem") => {
                    out.clothing_items += 1;
                    out.clothing.push(entry.label());
                }
                _ => {
                    let parent = item
                        .i64(h!("ParentGuid"))
                        .filter(|&guid| guid != 0)
                        .and_then(|guid| parents.get(&guid));
                    let list = match parent {
                        Some(&Parent::Weapon(n)) => {
                            out.weapons.get_mut(n).map(|w| &mut w.components)
                        }
                        Some(&Parent::Horse(n)) => out.horses.get_mut(n).map(|h| &mut h.tack),
                        None => None,
                    };
                    match list {
                        Some(list) if list.len() < MAX_CHILDREN => list.push(entry.label()),
                        _ => out.other_items.push(entry),
                    }
                }
            }
        }
    }
    if let Some(weapons) = side.array(h!("ownedWeapons")) {
        let mut seen = HashSet::new();
        for weapon in weapons.u32s().take(MAX_RECORDS) {
            if seen.insert(weapon) {
                out.owned_weapons
                    .push(item_name(weapon).unwrap_or_else(|| Name::raw(weapon)));
            }
        }
        out.weapons_owned = seen.len() as u32;
    }
    Some(InventoryRead {
        inventory: out,
        cash_cents: cash,
    })
}

pub fn current_bounty(frame: &Frame<'_>) -> Option<i64> {
    frame
        .first(h!("CBountySaveStructure"))?
        .number(h!("CurrentBounty"))
}

pub struct Journal {
    pub entries: u32,
    /// Bit n set when the camp-arrival entry of internal chapter n is written (2, 3, 4, 6,
    /// 8 and 9 have one).
    pub camp_chapters: u16,
}

pub fn journal(frame: &Frame<'_>) -> Option<Journal> {
    let list = frame
        .first(h!("CSaveJournal"))?
        .array(h!("writtenJournalEntries"))?;
    let camps = [
        (id!("JOURNAL_CHAP2_HORSESHOE"), 2),
        (id!("JOURNAL_CHAP3_CLEMENS"), 3),
        (id!("JOURNAL_CHAP4_SHADYBELLE"), 4),
        (id!("JOURNAL_CHAP6_BEAVERHOLLOW"), 6),
        (id!("JOURNAL_CHAP8_PRONGHORN"), 8),
        (id!("JOURNAL_CHAP9_BEECHERSHOPE"), 9),
    ];
    let mut out = Journal {
        entries: 0,
        camp_chapters: 0,
    };
    for entry in list.objs().take(MAX_RECORDS) {
        out.entries += 1;
        if let Some(name) = entry.u32(h!("name"))
            && let Some(&(_, chapter)) = camps.iter().find(|(hash, _)| *hash == name)
        {
            out.camp_chapters |= 1 << chapter;
        }
    }
    Some(out)
}

pub fn unlocks(frame: &Frame<'_>) -> Option<u32> {
    let list = frame
        .first(h!("CUnlockSaveStructureSP"))?
        .array(h!("UnlockItemList"))?;
    Some(list.count as u32)
}

pub fn installed_packages(frame: &Frame<'_>) -> Option<u32> {
    let list = frame
        .first(h!("CExtraContentSaveStructure"))?
        .array(h!("InstalledPackages"))?;
    Some(list.count as u32)
}

/// Per-species records from the stat table: stats whose permutation is an animal or fish type
/// (`AT_*`) or a plant (`HERB_*`). The game keeps zero entries for most species; only non-zero
/// values are listed.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Species {
    /// Animals with a kill, skin, track, donation, cooking or plucking record.
    #[cfg_attr(feature = "schemas", schemars(length(max = 178)))]
    pub animals: Vec<AnimalRecord>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 30)))]
    pub fish: Vec<FishRecord>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 43)))]
    pub plants: Vec<PlantRecord>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AnimalRecord {
    pub name: Name,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub killed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skinned: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracked: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carcasses_donated: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cooked: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plucked: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FishRecord {
    pub name: Name,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caught: Option<u32>,
    /// Heaviest catch in pounds (sanity bound; legendary fish stay under 50 lb).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub biggest_lbs: Option<f64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlantRecord {
    pub name: Name,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picked: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eaten: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used_in_recipe: Option<u32>,
}

pub fn species(stats: &super::stats::Stats) -> Option<Species> {
    let counts = |base: u32| -> HashMap<u32, u32> {
        stats
            .ints_by_permutation(base)
            .into_iter()
            .filter(|&(_, value)| value > 0)
            .map(|(permutation, value)| (permutation, clamp_u32(value)))
            .collect()
    };
    let killed = counts(id!("KILLED"));
    let skinned = counts(id!("SKINNED"));
    let tracked = counts(id!("TRACKED"));
    let donated = counts(id!("CARCASS_DONATED"));
    let cooked = counts(id!("COOKED"));
    let plucked = counts(id!("PLUCKED"));
    let caught = counts(id!("CAUGHT"));
    let biggest = stats.floats_by_permutation(id!("BIGGEST_CAUGHT"));
    let picked = counts(id!("PICK"));
    let eaten = counts(id!("EATEN"));
    let recipe = counts(id!("USED_IN_RECIPE"));

    let mut out = Species::default();
    // Fish types are the last 30 entries of the species table.
    let fish_start = names::SPECIES.len().saturating_sub(30);
    for (at, &(key, name)) in names::SPECIES.iter().enumerate() {
        let hash = joaat_lower(key);
        let name = Name::known(name);
        if at >= fish_start {
            let record = FishRecord {
                name,
                caught: caught.get(&hash).copied(),
                biggest_lbs: biggest
                    .get(&hash)
                    .copied()
                    .filter(|lbs| *lbs > 0.0 && *lbs <= 1000.0),
            };
            if record.caught.is_some() || record.biggest_lbs.is_some() {
                out.fish.push(record);
            }
            continue;
        }
        let record = AnimalRecord {
            name,
            killed: killed.get(&hash).copied(),
            skinned: skinned.get(&hash).copied(),
            tracked: tracked.get(&hash).copied(),
            carcasses_donated: donated.get(&hash).copied(),
            cooked: cooked.get(&hash).copied(),
            plucked: plucked.get(&hash).copied(),
        };
        let any = [
            record.killed,
            record.skinned,
            record.tracked,
            record.carcasses_donated,
            record.cooked,
            record.plucked,
        ]
        .iter()
        .any(Option::is_some);
        if any {
            out.animals.push(record);
        }
    }
    for entry in &names::PLANTS {
        let (Some(key), Some(name)) = (entry.0, entry.1) else {
            continue;
        };
        let hash = joaat_lower(key);
        let record = PlantRecord {
            name: Name::known(name),
            picked: picked.get(&hash).copied(),
            eaten: eaten.get(&hash).copied(),
            used_in_recipe: recipe.get(&hash).copied(),
        };
        if record.picked.is_some() || record.eaten.is_some() || record.used_in_recipe.is_some() {
            out.plants.push(record);
        }
    }
    let empty = out.animals.is_empty() && out.fish.is_empty() && out.plants.is_empty();
    (!empty).then_some(out)
}
