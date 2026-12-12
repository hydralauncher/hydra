//! Readers for the script systems inside `ScriptableSystemsContainer` (a
//! package, see `package.rs`) and for a few small fixed-layout nodes.
//!
//! Classes and fields (names from the save's own name pool, types from
//! WolvenKit's RTTI dump):
//! - `PlayerDevelopmentData`: `proficiencies` (type, `currentLevel`,
//!   `currentExp`), `attributes` (`attributeName`, `value`), `devPoints`
//!   (type, `spent`, `unspent`), `attributesData[].unlockedPerks` (type,
//!   `currLevel`), `perkAreas[].boughtPerks` (1.x), `lifePath`,
//!   `highestCompletedMinigameLevel`.
//! - `DataTrackingSystem`: achievement counters (`killedEnemies`...).
//! - `EquipmentSystemPlayerData.equipment.equipAreas[]`: `areaType`,
//!   `equipSlots[].itemID.id`.
//! - `EquipmentSystemPlayerData.equipment.equipAreas[].equipSlots[].itemID`
//!   (`id`, `rngSeed`): matched to inventory items by record and seed.
//! - `CraftBook.knownRecipes`, `DistrictManager.visitedDistricts`,
//!   `FastTravelSystem.fastTravelNodes` -> `gameFastTravelPointData`
//!   (`pointRecord`, `isEP1`).
//!
//! A field missing from an object holds its default: 0, false, or the enum's
//! first value. The enum defaults below are those first values.

use crate::bytes::{f32_le, u32_le, u64_le};

use super::catalog::{fast_travel_name, fast_travel_point, item_name, perk_name};
use super::doc::{
    Achievement, Attributes, Character, Combat, Crafting, EquipArea, Equipment, FastTravelPoint,
    ItemRef, LifePath, Perk, Points, Skill, TweakRef, World,
};
use super::hash::{fnv1a64, tweak_name};
use super::package::{Obj, Package};
use super::tables::{ACHIEVEMENTS, DISTRICTS, MAP_DISTRICTS};

const PROFICIENCY_DEFAULT: &str = "Assault";
const DEV_POINT_DEFAULT: &str = "Attribute";
const ATTRIBUTE_DATA_DEFAULT: &str = "BodyAttributeData";
const NEW_PERK_DEFAULT: &str = "Body_Central_Milestone_1";
const LIFE_PATH_DEFAULT: &str = "Corporate";
const EQUIP_AREA_DEFAULT: &str = "AbilityCW";
const MAX_PERKS: usize = 512;
const MODERN_SKILLS: [&str; 6] = [
    "headhunter",
    "netrunner",
    "shinobi",
    "solo",
    "engineer",
    "relic",
];
const MAX_ACHIEVEMENTS: usize = 256;
const MAX_EQUIPPED: usize = 512;
/// The game has 239 fast-travel records.
const MAX_FAST_TRAVEL: usize = 239;

pub struct Systems<'a> {
    package: Package<'a>,
}

impl<'a> Systems<'a> {
    /// `node` is the whole node: id, package size, package.
    pub fn parse(node: &'a [u8]) -> Option<Self> {
        let size = usize::try_from(u32_le(node, 4)?).ok()?;
        let bytes = node.get(8..8usize.checked_add(size)?)?;
        Some(Self {
            package: Package::parse(bytes, true)?,
        })
    }

    /// The player's development data: owner entity hash 1, else the first.
    fn development(&self) -> Option<Obj<'_, 'a>> {
        let player = self
            .package
            .objects_of("PlayerDevelopmentData")
            .find(|data| data.obj("ownerID").and_then(|id| id.i64("hash")) == Some(1));
        player.or_else(|| self.package.first_of("PlayerDevelopmentData"))
    }

    /// `modern` is a 2.0+ save: the twelve old skills are then left at 1 by
    /// the game and are skipped.
    pub fn character(&self, modern: bool) -> Option<Character> {
        let data = self.development()?;
        let mut character = Character::default();

        if let Some(proficiencies) = data.array("proficiencies") {
            for proficiency in proficiencies.objects() {
                let kind = proficiency.name_of("type").unwrap_or(PROFICIENCY_DEFAULT);
                let level = proficiency
                    .i64("currentLevel")
                    .and_then(|level| u32::try_from(level).ok())
                    .unwrap_or(0);
                let experience = proficiency.i64("currentExp").unwrap_or(0);
                match kind {
                    "Level" => {
                        character.level = Some(level);
                        character.level_experience = Some(experience);
                    }
                    "StreetCred" => {
                        character.street_cred = Some(level);
                        character.street_cred_experience = Some(experience);
                    }
                    _ => {
                        if let Some(id) =
                            skill_id(kind).filter(|id| !modern || MODERN_SKILLS.contains(id))
                        {
                            character.skills.push(Skill {
                                id,
                                level,
                                experience,
                            });
                        }
                    }
                }
            }
        }

        if let Some(attributes) = data.array("attributes") {
            let mut out = Attributes::default();
            for attribute in attributes.objects() {
                let value = attribute
                    .i64("value")
                    .and_then(|value| u32::try_from(value).ok())
                    .unwrap_or(0);
                match attribute.name_of("attributeName") {
                    Some("Strength") => out.body = Some(value),
                    Some("Reflexes") => out.reflexes = Some(value),
                    Some("TechnicalAbility") => out.technical_ability = Some(value),
                    Some("Intelligence") => out.intelligence = Some(value),
                    Some("Cool") => out.cool = Some(value),
                    _ => {}
                }
            }
            character.attributes = out;
        }

        if let Some(points) = data.array("devPoints") {
            for point in points.objects() {
                let value = Points {
                    spent: point.i64("spent").unwrap_or(0),
                    unspent: point.i64("unspent").unwrap_or(0),
                };
                match point.name_of("type").unwrap_or(DEV_POINT_DEFAULT) {
                    "Attribute" => character.attribute_points = Some(value),
                    "Primary" => character.perk_points = Some(value),
                    "Espionage" => character.relic_points = Some(value),
                    _ => {}
                }
            }
        }

        if let Some(groups) = data.array("attributesData") {
            for group in groups.objects() {
                let _attribute = group.name_of("type").unwrap_or(ATTRIBUTE_DATA_DEFAULT);
                let Some(perks) = group.array("unlockedPerks") else {
                    continue;
                };
                for perk in perks.objects() {
                    if character.perks.len() >= MAX_PERKS {
                        break;
                    }
                    let id = perk.name_of("type").unwrap_or(NEW_PERK_DEFAULT);
                    let level = perk
                        .i64("currLevel")
                        .and_then(|level| u32::try_from(level).ok())
                        .unwrap_or(0);
                    if level == 0 {
                        continue;
                    }
                    // Edited saves repeat perks; keep one entry per id.
                    if let Some(known) = character.perks.iter_mut().find(|perk| perk.id == id) {
                        known.level = known.level.max(level);
                        continue;
                    }
                    if id.starts_with("Espionage_") {
                        character.relic_perk_count += 1;
                    }
                    character.perks.push(Perk {
                        id: id.to_owned(),
                        name: perk_name(id),
                        level,
                    });
                }
            }
        }
        character.perk_count = u32::try_from(character.perks.len()).unwrap_or(u32::MAX);

        if let Some(areas) = data.array("perkAreas") {
            let bought: usize = areas
                .objects()
                .filter_map(|area| area.array("boughtPerks"))
                .map(|perks| perks.len())
                .sum();
            if bought > 0 {
                character.legacy_perk_count = u32::try_from(bought).ok();
            }
        }

        character.life_path =
            LifePath::from_game(data.name_of("lifePath").unwrap_or(LIFE_PATH_DEFAULT));
        character.highest_breach_level = data.i64("highestCompletedMinigameLevel");
        Some(character)
    }

    pub fn combat(&self) -> Option<Combat> {
        let data = self.package.first_of("DataTrackingSystem")?;
        let count = |name: &str| {
            data.i64(name)
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(0)
        };
        Some(Combat {
            killed_enemies: count("killedEnemies"),
            downed_enemies: count("downedEnemies"),
            defeated_enemies: count("defeatedEnemies"),
            incapacitated_enemies: count("incapacitatedEnemies"),
            finished_enemies: count("finishedEnemies"),
            downed_with_ranged: count("downedWithRanged"),
            downed_with_melee: count("downedWithMelee"),
            downed_in_time_dilation: count("downedInTimeDilatation"),
            ranged_attacks: count("rangedAttacksMade"),
            melee_attacks: count("meleeAttacksMade"),
            ranged_kills: count("rangedKills"),
            melee_kills: count("meleeKills"),
            quickhacks: count("quickhacksMade"),
            distractions: count("distractionsMade"),
            legendary_items_crafted: count("legendaryItemsCrafted"),
            melee_light_hits_taken: count("npcMeleeLightAttackReceived"),
            melee_strong_hits_taken: count("npcMeleeStrongAttackReceived"),
            melee_attacks_blocked: count("npcMeleeBlockedAttacks"),
            melee_attacks_deflected: count("npcMeleeDeflectedAttacks"),
            bluelines_used: count("bluelinesUseCount"),
            melee_block_hits_taken: count("npcMeleeBlockAttackReceived"),
            // Quest facts, filled in from the facts table.
            melee_combo_finisher_hits: None,
            guard_breaks: None,
            dodges: None,
        })
    }

    fn player_equipment(&self) -> Option<Obj<'_, 'a>> {
        self.package
            .objects_of("EquipmentSystemPlayerData")
            .find(|data| data.obj("ownerID").and_then(|id| id.i64("hash")) == Some(1))
            .or_else(|| self.package.first_of("EquipmentSystemPlayerData"))
    }

    /// Every equipped item as (record, seed, equipment area), in every area.
    /// The in-hand (`RightArm`) and default-item slots use seed 1 and match
    /// no inventory item.
    pub fn equipped_items(&self) -> Vec<(u64, u32, String)> {
        let mut out = Vec::new();
        let Some(areas) = self
            .player_equipment()
            .and_then(|player| player.obj("equipment"))
            .and_then(|equipment| equipment.array("equipAreas"))
        else {
            return out;
        };
        for area in areas.objects() {
            let kind = area.name_of("areaType").unwrap_or(EQUIP_AREA_DEFAULT);
            for slot in area
                .array("equipSlots")
                .into_iter()
                .flat_map(|slots| slots.objects())
            {
                let Some(item) = slot.obj("itemID") else {
                    continue;
                };
                let id = item.tweak("id").unwrap_or(0);
                let seed = item
                    .i64("rngSeed")
                    .and_then(|seed| u32::try_from(seed).ok())
                    .unwrap_or(0);
                if id != 0 && out.len() < MAX_EQUIPPED {
                    out.push((id, seed, kind.to_owned()));
                }
            }
        }
        out
    }

    pub fn equipment(&self) -> Option<Equipment> {
        let player = self.player_equipment()?;
        let areas = player.obj("equipment")?.array("equipAreas")?;
        let mut equipment = Equipment::default();
        for area in areas.objects() {
            let kind = area.name_of("areaType").unwrap_or(EQUIP_AREA_DEFAULT);
            let items: Vec<ItemRef> = area
                .array("equipSlots")
                .into_iter()
                .flat_map(|slots| slots.objects())
                .filter_map(|slot| slot.obj("itemID")?.tweak("id"))
                .filter(|&id| id != 0)
                .map(|id| ItemRef {
                    id,
                    name: item_name(id),
                })
                .collect();
            if items.is_empty() {
                continue;
            }
            if kind.ends_with("CW") {
                equipment.cyberware_count += u32::try_from(items.len()).unwrap_or(0);
                equipment.cyberware.push(EquipArea {
                    area: kind.to_owned(),
                    items,
                });
            } else if kind.starts_with("Weapon") {
                equipment.weapons.extend(items);
            }
        }
        Some(equipment)
    }

    pub fn crafting(&self) -> Option<Crafting> {
        let book = self.package.first_of("CraftBook")?;
        let known = book
            .array("knownRecipes")
            .map_or(0, |recipes| recipes.len());
        Some(Crafting {
            known_recipes: u32::try_from(known).unwrap_or(u32::MAX),
        })
    }

    pub fn world(&self) -> World {
        let mut world = World::default();
        if let Some(districts) = self
            .package
            .first_of("DistrictManager")
            .and_then(|manager| manager.array("visitedDistricts"))
        {
            for id in districts.iter().filter_map(|value| value.tweak()) {
                let name = tweak_name(id, DISTRICTS);
                if name.is_some_and(|name| MAP_DISTRICTS.contains(&name)) {
                    world.map_districts_visited += 1;
                }
                world.visited_districts.push(TweakRef { id, name });
            }
        }
        if let Some(nodes) = self
            .package
            .first_of("FastTravelSystem")
            .and_then(|system| system.array("fastTravelNodes"))
        {
            for point in nodes.iter().filter_map(|value| value.obj()) {
                world.fast_travel_points += 1;
                if point.get("isEP1").and_then(|value| value.bool()) == Some(true) {
                    world.fast_travel_points_dogtown += 1;
                }
                if let Some(id) = point.tweak("pointRecord")
                    && world.fast_travel_unlocked.len() < MAX_FAST_TRAVEL
                {
                    world.fast_travel_unlocked.push(FastTravelPoint {
                        id,
                        record: fast_travel_point(id).map(|(record, _)| record),
                        name: fast_travel_name(id),
                    });
                }
            }
        }
        world
    }
}

/// 2.0 skills by their menu names; 1.x skills by theirs.
fn skill_id(proficiency: &str) -> Option<&'static str> {
    Some(match proficiency {
        "CoolSkill" => "headhunter",
        "IntelligenceSkill" => "netrunner",
        "ReflexesSkill" => "shinobi",
        "StrengthSkill" => "solo",
        "TechnicalAbilitySkill" => "engineer",
        "Gunslinger" => "handguns",
        "Assault" => "assault",
        "Demolition" => "annihilation",
        "Athletics" => "athletics",
        "Brawling" => "street_brawler",
        "ColdBlood" => "cold_blood",
        "Stealth" => "stealth",
        "Engineering" => "engineering",
        "Crafting" => "crafting",
        "Hacking" => "breach_protocol",
        "CombatHacking" => "quickhacking",
        "Kenjutsu" => "blades",
        // Phantom Liberty's Relic track; it levels with the Relic story.
        "Espionage" => "relic",
        _ => return None,
    })
}

/// `AchievementSystem`: count `u32`, then per achievement its name hash
/// `u64`, two unknown `u64`s (the second is the same in every entry of a
/// save and is left out), progress `f32` and an unknown `u32`.
pub fn achievements(node: &[u8]) -> Option<Vec<Achievement>> {
    let count = usize::try_from(u32_le(node, 4)?).ok()?;
    if count > MAX_ACHIEVEMENTS || 8 + count * 32 != node.len() {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let at = 8 + index * 32;
        let hash = u64_le(node, at)?;
        let progress = f64::from(f32_le(node, at + 24)?);
        let id = ACHIEVEMENTS
            .iter()
            .find(|name| fnv1a64(name) == hash)
            .map_or_else(|| format!("{hash:016x}"), |name| (*name).to_owned());
        out.push(Achievement {
            id,
            progress: if progress.is_finite() { progress } else { 0.0 },
        });
    }
    Some(out)
}

/// `ArcadeSystem`: count `u32`, then one `f32` high score per arcade game.
pub fn arcade(node: &[u8]) -> Option<Vec<f64>> {
    let count = usize::try_from(u32_le(node, 4)?).ok()?;
    if count > 64 || 8 + count * 4 != node.len() {
        return None;
    }
    (0..count)
        .map(|index| f32_le(node, 8 + index * 4).map(f64::from))
        .map(|score| score.map(|score| if score.is_finite() { score } else { 0.0 }))
        .collect()
}

/// `TimeSystem/"Core"`: unknown `u32`, then the game clock in seconds.
pub fn game_time(node: &[u8]) -> Option<u64> {
    u32_le(node, 8).map(u64::from)
}
