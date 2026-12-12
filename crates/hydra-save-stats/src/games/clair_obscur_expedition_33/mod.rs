//! Clair Obscur: Expedition 33 (Sandfall Interactive, Unreal Engine 5.4).
//!
//! Saves live in `%LOCALAPPDATA%/Sandfall/Saved/SaveGames/<steam id>/`, all
//! plain GVAS files (no compression, encryption or checksum):
//! - `EXPEDITION_<n>.sav`: one save slot (`BP_SaveGameObject_V<N>_C`), the
//!   whole run state.
//! - `SavesContainer.sav`: the slot list with per-slot metadata (play time,
//!   save time, last map, NG+ count, backup names). Used to cross-check slots.
//! - `SharedGameUserSettings.sav`: options (language, accessibility).
//! - `PlatformSaveData.sav` holds the Steam id of the last loaded save and
//!   `EnhancedInputUserSettings.sav` key bindings; neither is read.
//!
//! Property names, enum indexes and row ids come from the saves themselves.
//! Display names come from public sources listed in `names.rs` and
//! `tables.rs`.

mod document;
mod names;
mod tables;

use std::collections::{BTreeMap, BTreeSet};

use crate::formats::gvas::{self, Property, SaveGame, Value, bp_enumerator_index, field};
use crate::source::SaveFile;
use document::*;

pub const GAME: crate::Game = crate::Game {
    slug: "clair-obscur-expedition-33",
    contract_version: 1,
    steam_app_ids: &["1903340"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Slot files are 50-500 KB; anything far bigger is not a save.
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut slots: Vec<(Vec<u8>, i64, Slot)> = Vec::new();
    let mut containers: Vec<(i64, SaveGame)> = Vec::new();
    let mut settings: Option<(i64, Settings)> = None;

    for file in files {
        // Backups are older copies of a slot already in the snapshot.
        if file.parent_dir().to_ascii_lowercase().contains("backup") {
            continue;
        }
        let name = file.file_name();
        let modified = file.modified_at_ms.unwrap_or(0);
        if let Some(index) = slot_index(name) {
            let Ok(bytes) = file.read_prefix(MAX_FILE_BYTES) else {
                continue;
            };
            let Some(save) = gvas::parse(&bytes) else {
                continue;
            };
            // `BP_SaveGameObject_V<N>_C` today; launch saves used the
            // `BP_jRPG_GameSave_C` class the game upgrades on load.
            let class = &save.header.save_class;
            if !class.contains("BP_SaveGameObject") && !class.contains("GameSave") {
                continue;
            }
            // Snapshots can hold one folder per Steam id; identical copies
            // count once.
            if slots.iter().any(|(seen, _, _)| *seen == bytes) {
                continue;
            }
            let slot = read_slot(&file.relative_path, index, &save);
            slots.push((bytes, modified, slot));
        } else if name.eq_ignore_ascii_case("SavesContainer.sav") {
            if let Some(save) = read_gvas(file) {
                containers.push((modified, save));
            }
        } else if name.eq_ignore_ascii_case("SharedGameUserSettings.sav")
            && settings.as_ref().is_none_or(|(at, _)| modified >= *at)
            && let Some(save) = read_gvas(file)
        {
            settings = Some((modified, read_settings(&save)));
        }
    }
    if slots.is_empty() && containers.is_empty() {
        return None;
    }

    let mut slots: Vec<(i64, Slot)> = slots
        .into_iter()
        .map(|(_, modified, slot)| (modified, slot))
        .collect();
    let mut best_container: Option<(usize, i64)> = None;
    for (modified, slot) in &mut slots {
        for (index, (_, container)) in containers.iter().enumerate() {
            if let Some(entry) = container_entry(container, slot) {
                slot.integrity.container_consistent = Some(entry_consistent(&entry, slot));
                slot.container = Some(entry);
                if best_container.is_none_or(|(_, at)| *modified > at) {
                    best_container = Some((index, *modified));
                }
                break;
            }
        }
    }
    // Newest slot first.
    slots.sort_by(|(a_at, a), (b_at, b)| {
        b.saved_at_local_ms
            .cmp(&a.saved_at_local_ms)
            .then(b_at.cmp(a_at))
            .then(a.slot_index.cmp(&b.slot_index))
    });

    let container = best_container
        .map(|(index, _)| index)
        .or_else(|| {
            containers
                .iter()
                .enumerate()
                .max_by_key(|(_, (at, _))| *at)
                .map(|(index, _)| index)
        })
        .and_then(|index| containers.get(index))
        .map(|(_, save)| save);
    let slots_in_use = container.and_then(|save| {
        let entries = save.get("SaveSlots")?.as_list()?;
        let used = entries
            .iter()
            .filter(|entry| {
                entry
                    .get("MainSave")
                    .and_then(Value::as_str)
                    .is_some_and(|name| !name.is_empty())
            })
            .count();
        u32::try_from(used).ok()
    });
    let settings = settings.map(|(_, settings)| settings);
    let profile = (slots_in_use.is_some() || settings.is_some()).then_some(Profile {
        slots_in_use,
        settings,
    });

    let document = Document {
        slots: slots.into_iter().map(|(_, slot)| slot).collect(),
        profile,
    };
    serde_json::to_value(document).ok()
}

fn read_gvas(file: &SaveFile) -> Option<SaveGame> {
    let bytes = file.read_prefix(MAX_FILE_BYTES).ok()?;
    gvas::parse(&bytes)
}

/// `EXPEDITION_<n>.sav` to `n`.
fn slot_index(name: &str) -> Option<u32> {
    let stem = name.strip_suffix(".sav")?;
    let digits = stem.strip_prefix("EXPEDITION_")?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

// ---- small readers over the property tree ----

fn get<'a>(properties: &'a [Property], name: &str) -> Option<&'a Value> {
    field(properties, name)
}

fn int(value: Option<&Value>) -> Option<i64> {
    value.and_then(Value::as_i64)
}

fn uint(value: Option<&Value>) -> u32 {
    int(value)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(0)
}

fn string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty() && *text != "None")
        .map(str::to_owned)
}

fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_list).unwrap_or(&[])
}

fn map(value: Option<&Value>) -> &[(Value, Value)] {
    value.and_then(Value::as_map).unwrap_or(&[])
}

fn strings(value: Option<&Value>) -> Vec<String> {
    list(value)
        .iter()
        .filter_map(|item| string(Some(item)))
        .collect()
}

fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

/// An id with its name from `lookup`.
fn named(id: String, lookup: fn(&str) -> Option<&'static str>) -> Named {
    let name = lookup(&id);
    Named { id, name }
}

/// A `GameplayTag` struct's `TagName`.
fn tag(value: Option<&Value>) -> Option<String> {
    string(value?.get("TagName"))
}

fn enum_index(value: Option<&Value>) -> Option<u32> {
    match value? {
        Value::Str(text) => bp_enumerator_index(text),
        Value::Byte(byte) => Some(u32::from(*byte)),
        _ => None,
    }
}

fn seconds(value: Option<&Value>) -> u64 {
    value
        .and_then(Value::as_f64)
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
        .map_or(0, |seconds| seconds as u64)
}

fn local_ms(value: Option<&Value>) -> Option<i64> {
    gvas::ticks_to_unix_ms(value?.as_ticks()?)
}

// ---- the slot ----

fn read_slot(file: &str, slot_index: u32, save: &SaveGame) -> Slot {
    let props = save.properties.as_slice();
    let engine = &save.header.engine;
    let changelist = engine.changelist & 0x7fff_ffff;
    let build = Build {
        engine: format!("{}.{}.{}", engine.major, engine.minor, engine.patch),
        changelist,
        save_object_version: save.class_version(),
    };

    let items = read_items(get(props, "InventoryItems"));
    let gear = read_gear(props);
    // Pictos the save tracks Lumina progress for: an equipped passive in
    // this set is a Lumina, not a weapon passive.
    let picto_ids: BTreeSet<String> = list(get(props, "PassiveEffectsProgressions"))
        .iter()
        .filter_map(|entry| string(entry.get("PassiveEffectName")))
        .collect();
    let characters = map(get(props, "CharactersCollection"))
        .iter()
        .filter_map(|(_, state)| read_character(state, &picto_ids))
        .collect();

    Slot {
        file: file.to_owned(),
        slot_index,
        build,
        saved_at_local_ms: local_ms(get(props, "SaveDateTime")),
        playtime_seconds: seconds(get(props, "TimePlayed")),
        new_game_plus: uint(get(props, "FinishedGameCount")),
        difficulty: read_difficulty(
            get(props, "GameDifficultyData"),
            save.header.save_class.contains("BP_SaveGameObject"),
        ),
        chroma: int(get(props, "Gold")).unwrap_or(0),
        story: read_story(props),
        location: read_location(props),
        party: list(get(props, "CurrentParty"))
            .iter()
            .filter_map(|slot| {
                Some(PartyMember {
                    character: names::character(&string(slot.get("CharacterHardcodedName"))?),
                    formation: enum_index(slot.get("Formation")).unwrap_or(0),
                })
            })
            .collect(),
        characters,
        inventory: read_inventory(&items, &gear),
        gear,
        collectibles: read_collectibles(&items, props),
        combat: read_combat(props),
        quests: read_quests(props),
        exploration: read_exploration(props),
        relationships: read_relationships(props),
        endless_tower: read_endless_tower(get(props, "BattleTowerSaveData")),
        world: read_world(props),
        entitlements: strings(
            get(props, "EntitlementData").and_then(|data| data.get("AddedEntitlementIDs")),
        )
        .iter()
        .map(|id| names::snake_case(id))
        .collect(),
        container: None,
        integrity: Integrity {
            has_checksum: false,
            complete: save.complete,
            unknown_values: save.unknown_values,
            trailing_bytes: count(save.trailing_bytes),
            main_objectives_in_order: main_objectives_in_order(props),
            won_not_encountered: won_not_encountered(props),
            container_consistent: None,
        },
    }
}

/// Unreal writes only the properties that differ from the class defaults.
/// Saves on Story (0) and Expeditioner (1) always carry both difficulty
/// fields and no save carries a 2, so the `BP_SaveGameObject` default is 2
/// (Expert): a missing field or struct means Expert. The legacy
/// `BP_jRPG_GameSave` class may have other defaults, so it gets none.
fn read_difficulty(data: Option<&Value>, current_class: bool) -> Option<Difficulty> {
    let default = current_class.then_some(names::DIFFICULTY_CLASS_DEFAULT);
    let field = |name: &str| data.and_then(|data| enum_index(data.get(name)));
    let current = field("CurrentDifficulty").or(default)?;
    let lowest = field("LowestDifficulty").or(default).unwrap_or(current);
    Some(Difficulty {
        current: names::difficulty(current),
        lowest: names::difficulty(lowest),
        challenges: read_challenges(data.and_then(|data| data.get("ActivatedChallengeIDs"))),
    })
}

/// `ActivatedChallengeIDs` (`Map<Name, Name>`), absent until a challenge is
/// set. Ids and options from the E33-Randomizer battle challenge script.
fn read_challenges(value: Option<&Value>) -> Option<Challenges> {
    let entries = map(value);
    if entries.is_empty() {
        return None;
    }
    let mut challenges = Challenges {
        damage_limit: None,
        enemy_hp_multiplier: None,
        other: Vec::new(),
    };
    for (id, option) in entries {
        let (Some(id), Some(option)) = (id.as_str(), option.as_str()) else {
            continue;
        };
        match (
            id,
            names::damage_limit(option),
            names::hp_multiplier(option),
        ) {
            ("BATTLECHALLENGE_LIMITDAMAGE", Some(limit), _) => {
                challenges.damage_limit = Some(limit);
            }
            ("BATTLECHALLENGE_ENEMYLIFEMULT", _, Some(multiplier)) => {
                challenges.enemy_hp_multiplier = Some(multiplier);
            }
            _ if challenges.other.len() < 16 => challenges.other.push(format!("{id}={option}")),
            _ => {}
        }
    }
    Some(challenges)
}

/// `QuestStatuses` entry: (status index, objectives as (name, status index)).
fn quest_parts(value: &Value) -> (u32, Vec<(String, u32)>) {
    let status = enum_index(value.get("QuestStatus")).unwrap_or(0);
    let objectives = map(value.get("ObjectivesStatus"))
        .iter()
        .filter_map(|(name, state)| Some((string(Some(name))?, enum_index(Some(state))?)))
        .collect();
    (status, objectives)
}

fn quest<'a>(props: &'a [Property], id: &str) -> Option<&'a Value> {
    map(get(props, "QuestStatuses"))
        .iter()
        .find(|(name, _)| name.as_str() == Some(id))
        .map(|(_, value)| value)
}

fn objective_completed(props: &[Property], quest_id: &str, objective: &str) -> bool {
    quest(props, quest_id).is_some_and(|value| {
        quest_parts(value)
            .1
            .iter()
            .any(|(name, status)| name == objective && *status == names::QUEST_COMPLETED)
    })
}

/// The last of `tiers` (objective, label) whose objective is completed.
fn best_tier(
    props: &[Property],
    quest_id: &str,
    tiers: &[(&str, &'static str)],
) -> Option<&'static str> {
    tiers
        .iter()
        .rev()
        .find(|(objective, _)| objective_completed(props, quest_id, objective))
        .map(|(_, label)| *label)
}

fn read_gestral_beach(props: &[Property]) -> GestralBeach {
    GestralBeach {
        race_medal: best_tier(
            props,
            "Gestralbeach_GestralRace",
            &[
                ("BronzeMedal", "bronze"),
                ("SilverMedal", "silver"),
                ("GoldMedal", "gold"),
            ],
        ),
        volleyball: best_tier(
            props,
            "Gestralbeach_BeachVolley",
            &[
                ("BeatEasyMode", "easy"),
                ("BeatMediumMode", "medium"),
                ("BeatHardMode", "hard"),
            ],
        ),
        climb_wall: objective_completed(props, "Gestralbeach_ClimbWall", "ReachTheTop"),
        only_up: objective_completed(props, "Gestralbeach_OnlyUp", "ReachTheTop"),
        wipeout: objective_completed(props, "Gestralbeach_Wipeout", "ReachTheFinalGestral"),
    }
}

/// The leading number of a main objective (`7_SeaCliff`).
fn objective_number(name: &str) -> Option<u32> {
    name.split_once('_')?.0.parse().ok()
}

/// The game completes main objectives one after another: completed ones are
/// `1..=n` and only `n + 1` can be in progress. A gap means an edited save.
fn main_objectives_in_order(props: &[Property]) -> Option<bool> {
    let (_, objectives) = quest_parts(quest(props, "Main_GoldenPath")?);
    let mut completed = Vec::new();
    let mut in_progress = Vec::new();
    for (name, status) in &objectives {
        let number = objective_number(name)?;
        match *status {
            names::QUEST_COMPLETED => completed.push(number),
            names::QUEST_IN_PROGRESS => in_progress.push(number),
            _ => {}
        }
    }
    completed.sort_unstable();
    let done = count(completed.len());
    let prefix = completed.iter().copied().eq(1..=done);
    Some(prefix && in_progress.iter().all(|number| *number == done + 1))
}

fn read_story(props: &[Property]) -> Story {
    let (_, objectives) = quest(props, "Main_GoldenPath")
        .map(quest_parts)
        .unwrap_or_default();
    let completed: BTreeSet<u32> = objectives
        .iter()
        .filter(|(_, status)| *status == names::QUEST_COMPLETED)
        .filter_map(|(name, _)| objective_number(name))
        .collect();
    let highest = completed.iter().next_back().copied().unwrap_or(0);
    let current_objective = objectives
        .iter()
        .filter(|(_, status)| *status == names::QUEST_IN_PROGRESS)
        .min_by_key(|(name, _)| objective_number(name).unwrap_or(u32::MAX))
        .map(|(name, _)| name.clone());

    // The epilogue quest's id has an accented i (`MainPath_Epílogue`).
    let epilogue = map(get(props, "QuestStatuses"))
        .iter()
        .find(|(name, _)| {
            name.as_str()
                .is_some_and(|id| id.starts_with("MainPath_Ep"))
        })
        .map(|(_, value)| quest_parts(value).1)
        .unwrap_or_default();
    let done = |id: &str| {
        epilogue
            .iter()
            .any(|(name, status)| name == id && *status == names::QUEST_COMPLETED)
    };
    let mut endings = Vec::new();
    if done("EpilogueMaelle") {
        endings.push("maelle");
    }
    if done("EpilogueVerso") {
        endings.push("verso");
    }
    let renoir_defeated = completed.contains(&names::MAIN_OBJECTIVE_RENOIR_DEFEATED);

    Story {
        act: names::act(highest, !endings.is_empty()),
        main_objectives_completed: count(completed.len()),
        main_objectives_total: count(objectives.len()),
        current_objective_name: current_objective
            .as_deref()
            .and_then(names::main_objective_name),
        current_objective,
        renoir_defeated,
        endings,
        cinematics_seen: map(get(props, "InteractedCinematics"))
            .iter()
            .filter(|(_, seen)| seen.as_bool() == Some(true))
            .filter_map(|(id, _)| string(Some(id)))
            .collect(),
    }
}

/// The highest `Relationship_LvlN` objective completed in `quest_id`.
fn relationship_quest_level(props: &[Property], quest_id: &str) -> Option<u32> {
    let (_, objectives) = quest_parts(quest(props, quest_id)?);
    Some(
        objectives
            .iter()
            .filter(|(_, status)| *status == names::QUEST_COMPLETED)
            .filter_map(|(name, _)| name.strip_prefix("Relationship_Lvl")?.parse().ok())
            .max()
            .unwrap_or(0),
    )
}

/// `Relationship_Level` entries, each with its quest's level, then the
/// tracks that only have a quest (Noco).
fn read_relationships(props: &[Property]) -> Vec<Relationship> {
    let quest_level = |character: &str| {
        names::RELATIONSHIP_QUESTS
            .iter()
            .find(|(_, who)| *who == character)
            .and_then(|(quest_id, _)| relationship_quest_level(props, quest_id))
    };
    let mut relationships: Vec<Relationship> = map(get(props, "Relationship_Level"))
        .iter()
        .filter_map(|(who, level)| {
            let character = names::relationship_character(enum_index(Some(who))?);
            Some(Relationship {
                quest_level: quest_level(&character),
                level: u32::try_from(level.as_i64()?).ok()?,
                character,
            })
        })
        .collect();
    for (quest_id, character) in names::RELATIONSHIP_QUESTS {
        if relationships
            .iter()
            .any(|entry| entry.character == character)
        {
            continue;
        }
        if let Some(level) = relationship_quest_level(props, quest_id) {
            relationships.push(Relationship {
                character: character.to_owned(),
                level,
                quest_level: Some(level),
            });
        }
    }
    relationships
}

fn read_location(props: &[Property]) -> Location {
    let last_flag = get(props, "LastUsedSavePoint").and_then(|point| {
        let level = string(point.get("LevelAssetName"))?;
        Some(SpawnPoint {
            level_name: names::level_name(&level),
            level,
            spawn_point: tag(point.get("SpawnPointTag"))?,
        })
    });
    let map = string(get(props, "MapToLoad")).unwrap_or_default();
    Location {
        map_name: names::level_name(&map),
        map,
        last_flag,
        return_spawn_point: tag(get(props, "ReturnSpawnPointTag")),
        world_character: string(get(props, "CurrentCharacterWorld"))
            .map(|id| names::character(&id)),
    }
}

fn read_character(state: &Value, picto_ids: &BTreeSet<String>) -> Option<Character> {
    let id = string(state.get("CharacterHardcodedName"))?;
    let mut attributes = Attributes {
        vitality: 0,
        might: 0,
        agility: 0,
        defense: 0,
        luck: 0,
        total: 0,
    };
    for (attribute, points) in map(state.get("AssignedAttributePoints")) {
        let points = points
            .as_i64()
            .and_then(|points| u32::try_from(points).ok())
            .unwrap_or(0);
        let slot = match enum_index(Some(attribute)).and_then(names::attribute) {
            Some(names::Attribute::Vitality) => &mut attributes.vitality,
            Some(names::Attribute::Might) => &mut attributes.might,
            Some(names::Attribute::Agility) => &mut attributes.agility,
            Some(names::Attribute::Defense) => &mut attributes.defense,
            Some(names::Attribute::Luck) => &mut attributes.luck,
            None => {
                attributes.total = attributes.total.saturating_add(points);
                continue;
            }
        };
        *slot = slot.saturating_add(points);
        attributes.total = attributes.total.saturating_add(points);
    }

    let mut weapon = None;
    let mut pictos: Vec<(i64, String)> = Vec::new();
    for (slot, item) in map(state.get("EquippedItemsPerSlot")) {
        let Some(item) = string(Some(item)) else {
            continue;
        };
        let index = int(slot.get("SlotIndex")).unwrap_or(0);
        match enum_index(slot.get("ItemType")) {
            Some(names::ITEM_TYPE_WEAPON) => weapon = Some(item),
            Some(names::ITEM_TYPE_PICTO) => pictos.push((index, item)),
            _ => {}
        }
    }
    pictos.sort();
    let customization = state.get("CharacterCustomization");

    // `EquippedPassiveEffects` holds the slotted Pictos' effects (free), the
    // Luminas bought with points, and the weapon's unlocked passives. Every
    // corpus character lists its slotted Pictos here, and every other id
    // outside the Picto set follows the equipped weapon.
    let mut luminas = Vec::new();
    let mut weapon_passives = Vec::new();
    for id in strings(state.get("EquippedPassiveEffects")) {
        if pictos.iter().any(|(_, slotted)| *slotted == id) {
            continue;
        }
        if picto_ids.contains(&id) || names::is_known_picto(&id) {
            luminas.push(Lumina {
                name: names::item_name(&id),
                cost: names::picto_facts(&id).map(|(cost, _)| cost),
                id,
            });
        } else {
            weapon_passives.push(id);
        }
    }
    let lumina_points_spent = luminas
        .iter()
        .try_fold(0u32, |total, lumina| total.checked_add(lumina.cost?));
    let skills = |name: &str| -> Vec<Named> {
        strings(state.get(name))
            .into_iter()
            .map(|id| named(id, names::skill_name))
            .collect()
    };

    Some(Character {
        character: names::character(&id),
        level: uint(state.get("CurrentLevel")),
        experience: int(state.get("CurrentExperience"))
            .and_then(|xp| u64::try_from(xp).ok())
            .unwrap_or(0),
        current_hp: state
            .get("CurrentHP")
            .and_then(Value::as_f64)
            .filter(|hp| hp.is_finite())
            .unwrap_or(0.0),
        attributes,
        lumina_from_consumables: uint(state.get("LuminaFromConsumables")),
        skills_unlocked: skills("UnlockedSkills"),
        skills_equipped: skills("EquippedSkills"),
        weapon: weapon.map(|id| named(id, names::item_name)),
        pictos: pictos
            .into_iter()
            .map(|(_, id)| named(id, names::item_name))
            .collect(),
        luminas,
        lumina_points_spent,
        weapon_passives,
        outfit: customization
            .and_then(|custom| string(custom.get("CharacterSkin")))
            .map(|id| named(id, names::item_name)),
        haircut: customization
            .and_then(|custom| string(custom.get("CharacterFace")))
            .map(|id| named(id, names::item_name)),
        excluded: state
            .get("IsExcluded")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn read_gear(props: &[Property]) -> Gear {
    // Battles per Picto, and the Luminas learned.
    let mut progress: BTreeMap<String, (u32, bool)> = BTreeMap::new();
    for entry in list(get(props, "PassiveEffectsProgressions")) {
        let Some(name) = string(entry.get("PassiveEffectName")) else {
            continue;
        };
        let battles = uint(entry.get("LearntSteps"));
        let learned = entry
            .get("IsLearnt")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        progress.insert(name, (battles, learned));
    }
    // Ids ever equipped as a weapon settle the kind for odd names.
    let mut equipped_weapons = BTreeSet::new();
    for (_, state) in map(get(props, "CharactersCollection")) {
        for (slot, item) in map(state.get("EquippedItemsPerSlot")) {
            if enum_index(slot.get("ItemType")) == Some(names::ITEM_TYPE_WEAPON)
                && let Some(item) = string(Some(item))
            {
                equipped_weapons.insert(item);
            }
        }
    }

    let mut weapons = Vec::new();
    let mut pictos = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in list(get(props, "WeaponProgressions")) {
        let Some(id) = string(entry.get("DefinitionID")) else {
            continue;
        };
        if !seen.insert(id.clone()) {
            continue;
        }
        let level = uint(entry.get("CurrentLevel"));
        let is_weapon = equipped_weapons.contains(&id)
            || (!progress.contains_key(&id) && names::looks_like_weapon(&id));
        if is_weapon {
            let facts = names::weapon_facts(&id);
            weapons.push(GearItem {
                name: names::item_name(&id),
                level,
                wielder: facts.as_ref().map(|facts| facts.wielder),
                element: facts.as_ref().and_then(|facts| facts.element),
                scaling: facts
                    .map(|facts| facts.scaling.to_vec())
                    .unwrap_or_default(),
                id,
            });
        } else {
            let (battles, lumina_learned) = progress
                .get(&id)
                .map_or((None, false), |(battles, learned)| {
                    (Some(*battles), *learned)
                });
            let (lumina_cost, stats) = names::picto_facts(&id).unzip();
            pictos.push(PictoItem {
                name: names::item_name(&id),
                level,
                battles,
                lumina_learned,
                lumina_cost,
                stats: stats.unwrap_or_default(),
                id,
            });
        }
    }
    Gear {
        weapons_owned: count(weapons.len()),
        pictos_owned: count(pictos.len()),
        luminas_learned: count(progress.values().filter(|(_, learned)| *learned).count()),
        max_weapon_level: weapons.iter().map(|item| item.level).max().unwrap_or(0),
        max_picto_level: pictos.iter().map(|item| item.level).max().unwrap_or(0),
        weapons,
        pictos,
    }
}

/// `InventoryItems`, id to count. Gear is in here too, with count 1.
fn read_items(value: Option<&Value>) -> BTreeMap<String, i64> {
    let mut items = BTreeMap::new();
    for (id, amount) in map(value) {
        if let (Some(id), Some(amount)) = (string(Some(id)), amount.as_i64()) {
            items.insert(id, amount);
        }
    }
    items
}

fn amount(items: &BTreeMap<String, i64>, id: &str) -> u32 {
    items
        .get(id)
        .and_then(|amount| u32::try_from(*amount).ok())
        .unwrap_or(0)
}

fn read_inventory(items: &BTreeMap<String, i64>, gear: &Gear) -> Inventory {
    let gear_ids: BTreeSet<&str> = gear
        .weapons
        .iter()
        .map(|item| item.id.as_str())
        .chain(gear.pictos.iter().map(|item| item.id.as_str()))
        .collect();
    let sum = |ids: &[&str]| {
        ids.iter()
            .fold(0u32, |total, id| total.saturating_add(amount(items, id)))
    };
    let materials = Materials {
        chroma_catalyst: amount(items, "UpgradeMaterial_Level1"),
        polished_chroma_catalyst: amount(items, "UpgradeMaterial_Level2"),
        resplendent_chroma_catalyst: amount(items, "UpgradeMaterial_Level3"),
        grandiose_chroma_catalyst: amount(items, "UpgradeMaterial_Level4"),
        perfect_chroma_catalyst: amount(items, "UpgradeMaterial_Level5"),
        colour_of_lumina: amount(items, "Consumable_LuminaPoint"),
        recoat: amount(items, "Consumable_Respec"),
        chroma_packs: sum(&[
            "ChromaPack_Regular",
            "ChromaPack_Large",
            "ChromaPack_ExtraLarge",
        ]),
        tint_upgrades: sum(&[
            "ConsumableUpgradeMaterial_Health",
            "ConsumableUpgradeMaterial_Revive",
        ]),
    };
    let mut consumables = Vec::new();
    let mut key_items = Vec::new();
    let mut other = Vec::new();
    for (id, &count) in items {
        if gear_ids.contains(id.as_str()) {
            continue;
        }
        let item = || ItemCount {
            id: id.clone(),
            name: names::item_name(id),
            count,
        };
        match names::item_kind(id) {
            names::ItemKind::Consumable => consumables.push(item()),
            names::ItemKind::Key => key_items.push(named(id.clone(), names::item_name)),
            names::ItemKind::Other => other.push(item()),
            // Gear, materials and collectibles have their own fields.
            _ => {}
        }
    }
    Inventory {
        materials,
        consumables,
        key_items,
        other,
        distinct_items: count(items.len()),
    }
}

fn read_collectibles(items: &BTreeMap<String, i64>, props: &[Property]) -> Collectibles {
    let mut collectibles = Collectibles {
        journals: Vec::new(),
        music_records: Vec::new(),
        outfits: 0,
        outfits_owned: Vec::new(),
        haircuts: 0,
        haircuts_owned: Vec::new(),
        monoco_feet: 0,
        monoco_feet_owned: Vec::new(),
        gradient_unlocks: 0,
        gradient_unlocks_owned: Vec::new(),
        lost_gestrals: quest(props, "Bonus_LostGestrals").map(quest_parts).map_or(
            0,
            |(_, objectives)| {
                count(
                    objectives
                        .iter()
                        .filter(|(name, status)| {
                            name.starts_with("FindLostGestral_")
                                && *status == names::QUEST_COMPLETED
                        })
                        .count(),
                )
            },
        ),
        lost_gestral_items: amount(items, "LostGestral"),
        festival_tokens: amount(items, "FestivalToken"),
        merchant_items: 0,
        merchant_items_owned: Vec::new(),
    };
    for (id, &held) in items {
        if held <= 0 {
            continue;
        }
        let item = || named(id.clone(), names::item_name);
        match names::item_kind(id) {
            names::ItemKind::Journal => collectibles.journals.push(item()),
            names::ItemKind::MusicRecord => {
                if let Some(number) = id.strip_prefix("MusicRecord_").and_then(|n| n.parse().ok()) {
                    collectibles.music_records.push(MusicRecord {
                        number,
                        name: names::item_name(id),
                    });
                }
            }
            names::ItemKind::Outfit => {
                collectibles.outfits += 1;
                collectibles.outfits_owned.push(item());
            }
            names::ItemKind::Haircut => {
                collectibles.haircuts += 1;
                collectibles.haircuts_owned.push(item());
            }
            names::ItemKind::MonocoFoot => {
                collectibles.monoco_feet += 1;
                collectibles.monoco_feet_owned.push(item());
            }
            names::ItemKind::GradientUnlock => {
                collectibles.gradient_unlocks += 1;
                collectibles.gradient_unlocks_owned.push(id.clone());
            }
            names::ItemKind::Merchant => {
                collectibles.merchant_items += 1;
                collectibles
                    .merchant_items_owned
                    .push(named(id.clone(), names::merchant_name));
            }
            _ => {}
        }
    }
    collectibles
        .music_records
        .sort_unstable_by_key(|record| record.number);
    collectibles
}

fn read_combat(props: &[Property]) -> Combat {
    let won: BTreeSet<String> = map(get(props, "BattledEnemies"))
        .iter()
        .filter(|(_, won)| won.as_bool() != Some(false))
        .filter_map(|(id, _)| string(Some(id)))
        .collect();
    let encountered: BTreeSet<String> = map(get(props, "EncounteredEnemies"))
        .iter()
        .filter_map(|(id, _)| string(Some(id)))
        .collect();

    // The prologue Mime in Lumière is only recorded as a quest objective.
    let prologue_mime = objective_completed(props, "Quests_LumiereAct1", "DefeatMime");
    let mut combat = Combat {
        encounters: count(encountered.union(&won).count()),
        encounters_won: count(won.len()),
        bosses_defeated: Vec::new(),
        bosses_not_defeated: Vec::new(),
        chromatic_defeated: 0,
        petanks_defeated: 0,
        mimes_defeated: count(won.iter().filter(|id| names::is_mime(id)).count())
            .saturating_add(u32::from(prologue_mime)),
        arena_wins: Vec::new(),
        merchant_duels_won: Vec::new(),
    };
    for id in &won {
        match names::encounter_kind(id) {
            names::Encounter::Boss => combat
                .bosses_defeated
                .push(named(id.clone(), names::boss_name)),
            names::Encounter::Chromatic => combat.chromatic_defeated += 1,
            names::Encounter::Petank => combat.petanks_defeated += 1,
            names::Encounter::Arena => combat.arena_wins.push(named(id.clone(), names::arena_name)),
            names::Encounter::MerchantDuel => combat
                .merchant_duels_won
                .push(named(id.clone(), names::merchant_name)),
            names::Encounter::Other => {}
        }
    }
    combat.bosses_not_defeated = encountered
        .iter()
        .filter(|id| !won.contains(*id) && names::encounter_kind(id) == names::Encounter::Boss)
        .map(|id| named(id.clone(), names::boss_name))
        .collect();
    combat
}

fn read_quests(props: &[Property]) -> Quests {
    let mut quests = Quests {
        completed: 0,
        in_progress: 0,
        list: Vec::new(),
        gestral_beaches_completed: Vec::new(),
        gestral_beach: read_gestral_beach(props),
    };
    for (id, state) in map(get(props, "QuestStatuses")) {
        let Some(id) = string(Some(id)) else {
            continue;
        };
        let (status, objectives) = quest_parts(state);
        let objectives_completed = count(
            objectives
                .iter()
                .filter(|(_, status)| *status == names::QUEST_COMPLETED)
                .count(),
        );
        match status {
            names::QUEST_COMPLETED => quests.completed += 1,
            names::QUEST_IN_PROGRESS => quests.in_progress += 1,
            _ => {}
        }
        let all_done = !objectives.is_empty()
            && objectives
                .iter()
                .all(|(_, status)| *status == names::QUEST_COMPLETED);
        if id.starts_with("Gestralbeach_") && (status == names::QUEST_COMPLETED || all_done) {
            quests.gestral_beaches_completed.push(id.clone());
        }
        let touched = status != 0 || objectives.iter().any(|(_, status)| *status != 0);
        if touched {
            quests.list.push(Quest {
                name: names::quest_name(&id),
                id,
                status: names::quest_status(status),
                objectives_completed,
                objectives_total: count(objectives.len()),
            });
        }
    }
    quests
}

fn read_exploration(props: &[Property]) -> Exploration {
    let mut flags = 0u32;
    let mut flag_levels = 0u32;
    for level in list(get(props, "UnlockedSpawnPoints")) {
        let tags = count(list(level.get("SpawnPointTags")).len());
        if tags > 0 {
            flags = flags.saturating_add(tags);
            flag_levels += 1;
        }
    }
    let progression = get(props, "ExplorationProgression");
    let indexes = |name: &str| -> Vec<u32> {
        let mut indexes: Vec<u32> = list(progression.and_then(|p| p.get(name)))
            .iter()
            .filter_map(|value| enum_index(Some(value)))
            .collect();
        indexes.sort_unstable();
        indexes.dedup();
        indexes
    };
    Exploration {
        visited_levels: strings(get(props, "VisitedLevelRowNames"))
            .into_iter()
            .map(|id| named(id, names::level_name))
            .collect(),
        flags_unlocked: flags,
        flag_levels,
        map_sections: count(list(get(props, "UnlockedMapSections")).len()),
        capacities: indexes("ExplorationCapacities")
            .into_iter()
            .map(names::exploration_capacity)
            .collect(),
        esquie_abilities: indexes("WorldMapCapacities")
            .into_iter()
            .map(names::esquie_ability)
            .collect(),
        free_aim_damage_level: int(progression.and_then(|p| p.get("FreeAimDamageLevel")))
            .and_then(|level| u32::try_from(level).ok()),
    }
}

fn read_endless_tower(value: Option<&Value>) -> Option<EndlessTower> {
    let data = value?;
    let mut battles_won = 0u32;
    let mut victories = 0u32;
    let mut highest_stage = 0u32;
    for (fight, wins) in map(data.get("BattleVictoryCount")) {
        let wins = wins
            .as_i64()
            .and_then(|wins| u32::try_from(wins).ok())
            .unwrap_or(0);
        if wins == 0 {
            continue;
        }
        battles_won += 1;
        victories = victories.saturating_add(wins);
        let stage = fight
            .as_str()
            .and_then(|fight| fight.split_once('_'))
            .and_then(|(stage, _)| stage.parse().ok())
            .unwrap_or(0);
        highest_stage = highest_stage.max(stage);
    }
    Some(EndlessTower {
        unlocked_battle_index: uint(data.get("UnlockedBattleIndex")),
        battles_won,
        victories,
        highest_stage,
    })
}

fn read_world(props: &[Property]) -> World {
    let interacted: Vec<&str> = map(get(props, "InteractedObjects"))
        .iter()
        .filter(|(_, done)| done.as_bool() == Some(true))
        .filter_map(|(id, _)| id.as_str())
        .collect();
    World {
        objects_interacted: count(interacted.len()),
        chests_opened: count(
            interacted
                .iter()
                .filter(|id| id.starts_with("ChestID_"))
                .count(),
        ),
        tutorials_seen: count(map(get(props, "InteractedTutorials")).len()),
        dialogues_seen: count(map(get(props, "InteractedDialogues")).len()),
        merchants_visited: count(map(get(props, "MerchantStates")).len()),
    }
}

// ---- other files ----

/// The `SavesContainer.sav` entry for `slot`: same main save name, then the
/// same save time or a play clock within a minute (several Steam id folders
/// can each have an `EXPEDITION_0`).
fn container_entry(container: &SaveGame, slot: &Slot) -> Option<ContainerEntry> {
    let stem = slot.file.rsplit('/').next()?.strip_suffix(".sav")?;
    list(container.get("SaveSlots")).iter().find_map(|entry| {
        if entry.get("MainSave").and_then(Value::as_str) != Some(stem) {
            return None;
        }
        let meta = entry.get("MetaData")?;
        let playtime = seconds(meta.get("TimePlayed"));
        let saved_at = local_ms(meta.get("SaveDateTime"));
        let same_time = saved_at.is_some() && saved_at == slot.saved_at_local_ms;
        if !same_time && playtime.abs_diff(slot.playtime_seconds) > 60 {
            return None;
        }
        Some(ContainerEntry {
            playtime_seconds: playtime,
            saved_at_local_ms: saved_at,
            last_map: string(meta.get("LastMap")),
            new_game_plus: uint(meta.get("FinishedGameCount")),
            party: list(meta.get("CurrentParty"))
                .iter()
                .filter_map(|member| string(member.get("CharacterHardcodedName")))
                .map(|id| names::character(&id))
                .collect(),
            backups: count(list(entry.get("BackupSaves")).len()),
        })
    })
}

/// The game writes the container right after the slot, so the copies agree
/// to the second in every corpus save.
fn entry_consistent(entry: &ContainerEntry, slot: &Slot) -> bool {
    let party: Vec<&str> = slot
        .party
        .iter()
        .map(|member| member.character.as_str())
        .collect();
    entry.saved_at_local_ms == slot.saved_at_local_ms
        && entry.playtime_seconds.abs_diff(slot.playtime_seconds) <= 5
        && entry.new_game_plus == slot.new_game_plus
        && entry.last_map.as_deref().unwrap_or("") == slot.location.map
        && entry.party.iter().map(String::as_str).eq(party)
}

/// Encounters marked won but never started. The game adds every fight to
/// `EncounteredEnemies` first; editors that add bosses often skip it.
fn won_not_encountered(props: &[Property]) -> u32 {
    let encountered: BTreeSet<&str> = map(get(props, "EncounteredEnemies"))
        .iter()
        .filter_map(|(id, _)| id.as_str())
        .collect();
    count(
        map(get(props, "BattledEnemies"))
            .iter()
            .filter_map(|(id, _)| id.as_str())
            .filter(|id| !encountered.contains(id))
            .count(),
    )
}

fn read_settings(save: &SaveGame) -> Settings {
    let engine = save.get("EngineSettingsData");
    let game = save.get("GameSettingsData");
    Settings {
        language: string(engine.and_then(|data| data.get("GameCulture"))),
        voice_language: string(engine.and_then(|data| data.get("AudioGameCulture"))),
        automatic_battle_qte: game
            .and_then(|data| data.get("bEnableAutomaticBattleQTE"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}
