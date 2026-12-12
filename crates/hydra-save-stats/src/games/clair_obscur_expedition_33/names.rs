//! Ids and enum indexes the save uses, with the names we can stand behind.
//! Blueprint enums are stored as `EnumName::NewEnumeratorN`, so only the
//! index `N` is in the file; the meaning of each index is noted with its
//! evidence.
//!
//! Sources (facts only, no code copied):
//! - CO-E33 Save Editor by Infarctus (GPL-3.0,
//!   https://github.com/Infarctus/CO-E33_Save_editor): `ECharacterAttribute`
//!   order, `E_jRPG_ItemType`, `E_WorldMapExplorationCapacity` display names.
//! - Clair Obscur Archipelago randomizer by Demorck (MIT,
//!   https://github.com/Demorck/ClairObscurArchipelagoRandomizer):
//!   `E_ExplorationCapacity` order and quest objective ids.
//! - E33-Randomizer by IhorChornyi314 (MIT,
//!   https://github.com/IhorChornyi314/E33-Randomizer,
//!   `enable_battle_challenge.py`): the `ActivatedChallengeIDs` ids and
//!   options.
//! - savecraft-client by joshsymonds (Apache-2.0,
//!   https://github.com/joshsymonds/savecraft-client, Clair Obscur parser):
//!   `E_GameDifficulty` order.
//! - UE SDK dump by NomadWithoutAHome (no license,
//!   https://github.com/NomadWithoutAHome/Unreal-Engine-Game-SDKs):
//!   `E_GameDifficulty` has three values.
//! - Fextralife wiki walkthrough for the act boundaries; its Bosses and
//!   Locations pages (facts) for boss and place names.
//! - Display names for items, Pictos, weapons and skills: `tables.rs`.
//! - Boss, region and merchant names: the Archipelago randomizer's
//!   `data/locations.json`, `Scripts/Constants/RegionConstants.lua` and
//!   `data/items.json` (MIT), checked against the wiki.
//! - Everything else from the corpus, as noted per item.

use std::cmp::Ordering;

use super::tables;

/// `E_QuestStatus` indexes. 1 and 2 follow from the main quest: completed
/// objectives are 2 and the one being played is 1. 4 marks the branch not
/// taken (`KillChalier` when `SpareChalier` is 2) and failed minigames.
pub const QUEST_IN_PROGRESS: u32 = 1;
pub const QUEST_COMPLETED: u32 = 2;

/// `E_jRPG_ItemType` indexes of `EquippedItemsPerSlot`: slot 0 holds the
/// weapon, slots 0 to 2 of type 10 the three Pictos.
pub const ITEM_TYPE_WEAPON: u32 = 0;
pub const ITEM_TYPE_PICTO: u32 = 10;

/// `Main_GoldenPath` objective `17_RenoirDefeated`.
pub const MAIN_OBJECTIVE_RENOIR_DEFEATED: u32 = 17;

pub fn quest_status(index: u32) -> &'static str {
    match index {
        0 => "not_started",
        QUEST_IN_PROGRESS => "in_progress",
        QUEST_COMPLETED => "completed",
        3 => "status_3",
        4 => "failed",
        _ => "unknown",
    }
}

/// The story act from the highest completed `Main_GoldenPath` objective
/// (`1_LumiereBeginning` ... `17_RenoirDefeated`). The wiki puts Spring
/// Meadows to Stone Wave Cliffs in Act I, the Forgotten Battlefield to the
/// Monolith in Act II, and the return to Lumiere (after the Manor interlude)
/// in Act III.
pub fn act(highest_completed: u32, ending_seen: bool) -> &'static str {
    if ending_seen {
        return "epilogue";
    }
    match highest_completed {
        0 => "prologue",
        // Spring Meadows to Stone Wave Cliffs.
        1..=6 => "act_1",
        // Forgotten Battlefield to the Monolith.
        7..=13 => "act_2",
        // Back in Lumière until Renoir falls.
        14..=16 => "act_3",
        _ => "epilogue",
    }
}

/// Character row names as snake_case ids. Gustave is `Frey` in the save.
pub fn character(id: &str) -> String {
    match id {
        "Frey" => "gustave".to_owned(),
        _ => snake_case(id),
    }
}

/// The `E_GameDifficulty` value the save class defaults to (Expert): Unreal
/// leaves it out of the file, so no save ever stores a 2.
pub const DIFFICULTY_CLASS_DEFAULT: u32 = 2;

/// `E_GameDifficulty` (3 values, `E_MAX` = 3 in the UE SDK dump): 0 Story,
/// 1 Expeditioner, 2 Expert, the order the savecraft E33 parser (Apache-2.0)
/// also uses. Most saves sit on 1.
pub fn difficulty(index: u32) -> String {
    match index {
        0 => "story".to_owned(),
        1 => "expeditioner".to_owned(),
        2 => "expert".to_owned(),
        _ => format!("difficulty_{index}"),
    }
}

/// `BATTLECHALLENGE_LIMITDAMAGE` options. Patch 1.3.0 notes: "Limit max
/// player damage to 99,999 or 999,999".
pub fn damage_limit(option: &str) -> Option<u32> {
    match option {
        "LIMIT_100K" => Some(99_999),
        "LIMIT_1M" => Some(999_999),
        _ => None,
    }
}

/// `BATTLECHALLENGE_ENEMYLIFEMULT` options `MULT_<n>`: x2, x5, x10, x20, x50
/// or x100 (patch 1.3.0).
pub fn hp_multiplier(option: &str) -> Option<u32> {
    let multiplier = option.strip_prefix("MULT_")?.parse().ok()?;
    [2, 5, 10, 20, 50, 100]
        .contains(&multiplier)
        .then_some(multiplier)
}

/// Mime encounters: world Mimes `..._BP_EnemyWorld_Mime[_<area>]_C_<guid>`
/// and the Chroma door Mimes `ChromaZone_Mime_<character>`.
pub fn is_mime(id: &str) -> bool {
    id.contains("_Mime_")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attribute {
    Vitality,
    Might,
    Agility,
    Defense,
    Luck,
}

/// `ECharacterAttribute` indexes in `AssignedAttributePoints`. Index 2 is
/// the unused Intelligence and 1 is Strength, shown as Might.
pub fn attribute(index: u32) -> Option<Attribute> {
    match index {
        0 => Some(Attribute::Vitality),
        1 => Some(Attribute::Might),
        3 => Some(Attribute::Agility),
        4 => Some(Attribute::Defense),
        5 => Some(Attribute::Luck),
        _ => None,
    }
}

/// `E_CharacterList` keys of `Relationship_Level`. Matched against the
/// `Relationship_<Name>` quests, whose `Relationship_LvlN` objectives track
/// the same level: every corpus save agrees. Indexes 0, 3, 6, 8 and 9 are in
/// every save but never leave 0, the enum's display names are not public
/// (the UE SDK dump only has `NewEnumeratorN`), and the camp screen shows
/// levels only for these five companions, so they stay unnamed.
pub fn relationship_character(index: u32) -> String {
    match index {
        1 => "lune".to_owned(),
        2 => "maelle".to_owned(),
        4 => "monoco".to_owned(),
        5 => "sciel".to_owned(),
        7 => "esquie".to_owned(),
        _ => format!("character_{index}"),
    }
}

/// `Relationship_<Name>` quest ids to the relationship id. Noco's track (a
/// side story of Monoco's) has a quest but no `Relationship_Level` entry.
pub const RELATIONSHIP_QUESTS: [(&str, &str); 6] = [
    ("Relationship_Lune", "lune"),
    ("Relationship_Maelle", "maelle"),
    ("Relationship_Monoco", "monoco"),
    ("Relationship_Sciel", "sciel"),
    ("Relationship_Esquie", "esquie"),
    ("Relationship_Noco", "noco"),
];

/// ASCII-case-insensitive order, the order the generated tables use.
fn cmp_ignore_case(a: &str, b: &str) -> Ordering {
    a.bytes()
        .map(|byte| byte.to_ascii_lowercase())
        .cmp(b.bytes().map(|byte| byte.to_ascii_lowercase()))
}

/// Row ids are FNames, which compare without case (`ThunderFall` in saves,
/// `Thunderfall` in the skill table).
fn find<'a, T>(table: &'a [T], id: &str, key: impl Fn(&T) -> &str) -> Option<&'a T> {
    let index = table
        .binary_search_by(|row| cmp_ignore_case(key(row), id))
        .ok()?;
    table.get(index)
}

/// English name of an inventory row (Pictos, weapons, journals, outfits...).
pub fn item_name(id: &str) -> Option<&'static str> {
    find(tables::ITEMS, id, |row| row.0).map(|row| row.1)
}

/// English name of a skill.
pub fn skill_name(id: &str) -> Option<&'static str> {
    find(tables::SKILLS, id, |row| row.0).map(|row| row.1)
}

/// A Picto's Lumina cost and the stats it gives.
pub fn picto_facts(id: &str) -> Option<(u32, Vec<&'static str>)> {
    let row = find(tables::PICTOS, id, |row| row.0)?;
    let stats = [
        (tables::STAT_HEALTH, "health"),
        (tables::STAT_DEFENSE, "defense"),
        (tables::STAT_SPEED, "speed"),
        (tables::STAT_CRITICAL_RATE, "critical_rate"),
    ]
    .iter()
    .filter(|(bit, _)| row.2 & bit != 0)
    .map(|(_, name)| *name)
    .collect();
    Some((u32::from(row.1), stats))
}

/// A Picto the tables know, so a Lumina rather than a weapon passive.
pub fn is_known_picto(id: &str) -> bool {
    find(tables::PICTOS, id, |row| row.0).is_some()
}

pub struct WeaponFacts {
    pub wielder: &'static str,
    pub element: Option<&'static str>,
    pub scaling: &'static [&'static str],
}

pub fn weapon_facts(id: &str) -> Option<WeaponFacts> {
    find(tables::WEAPONS, id, |row| row.0).map(|row| WeaponFacts {
        wielder: row.1,
        element: row.2,
        scaling: row.3,
    })
}

/// Named encounters (`BattledEnemies` keys) to the boss the game shows.
/// Names from the Archipelago randomizer's boss locations (MIT) and the
/// Fextralife Bosses page; the encounter ids name the boss themselves.
pub fn boss_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "LD_Battle_Eveque" => "Eveque",
        "LD_Battle_Goblu" => "Goblu",
        "LD_Battle_UltimateSakapate" => "Ultimate Sakapatate",
        "LD_Battle_Francois" => "Francois",
        "LD_Battle_Duallist" => "Dualliste",
        "LD_Battle_Monoco" => "Monoco",
        "LD_Battle_MirrorRenoir" => "Renoir",
        "LD_Battle_Sirene" => "Sirene",
        "LD_Battle_Visages" => "Visages",
        // The three Visages masks; the wiki names each by its Nevron.
        "LD_Battle_MaskAnger" => "Seething Boucheclier",
        "LD_Battle_MaskJoy" => "Jovial Moissonneuse",
        "LD_Battle_MaskSadness" => "Sorrowful Chapelier",
        "LD_Battle_Paintress" | "LD_Battle_PaintressIntro" => "The Paintress",
        "LD_Battle_Curator" => "The Curator",
        "LD_Battle_Gargant" => "Gargant",
        "LD_Battle_Osquio" => "Osquio",
        "LD_Battle_Serpenphare" => "Serpenphare",
        "LD_Battle_Sprong" => "Sprong",
        "LD_Battle_Stalact" => "Stalact",
        "LD_Battle_Tisseur" => "Tisseur",
        "LD_Battle_TwilightBossPotatobag" => "Ultimate Sakapatate (Endless Night Sanctuary)",
        "LD_Battle_YF_Glaise" => "Glaise",
        "LD_Battle_Orange_Scavenger" => "Scavenger",
        "LD_Battle_CleaWorkshopLampmaster" => "Lampmaster (Painting Workshop)",
        "LD_Duolliste" | "Boss_Duolliste_P1" => "Duollistes",
        "LD_Golgra_SacredRiver" => "Golgra (Sacred River)",
        "GV_Golgra" => "Golgra",
        "GV_Golgra_Monoco" => "Golgra (with Monoco)",
        "CFH_Boss_Clea" => "Clea",
        "CFH_Boss_Dualliste" => "Dualliste (Flying Manor)",
        "CFH_Boss_Eveque" => "Eveques (Flying Manor)",
        "CFH_Boss_Goblu" => "Goblu (Flying Manor)",
        "CFH_Boss_Lampmaster" => "Lampmaster (Flying Manor)",
        "Boss_Clea_ALPHA" => "Clea Unleashed",
        "Boss_SimonALPHA" => "Simon, the Divergent Star",
        "Boss_LampmasterALPHA" => "Chromatic Lampmaster",
        "Boss_Licornapied" => "Licornapieds",
        "Simon" => "Simon",
        "LumiereAct3_MaelleFinalBattle" => "Maelle",
        _ => return None,
    })
}

/// Gestral Village tournament and Dark Gestral Arena rounds.
pub fn arena_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "GV_Arena_Gestral_1" => "Gestral Tournament: Champion 1",
        "GV_Arena_Gestral_2" => "Gestral Tournament: Champion 2",
        "GV_Arena_Gestral_3" => "Gestral Tournament: Champion 3",
        "GV_Sciel_Arena" => "Gestral Tournament: Sciel",
        "DarkGestralArena_Round1" => "Dark Gestral Arena: Round 1",
        "DarkGestralArena_Round2" => "Dark Gestral Arena: Round 2",
        "DarkGestralArena_Round3" => "Dark Gestral Arena: Round 3",
        "DarkGestralArena_Round4" => "Dark Gestral Arena: Round 4",
        _ => return None,
    })
}

/// `Merchant_*` ids (shop unlock items and merchant duels) to the merchant
/// and where they stand, from the Archipelago randomizer's merchant items.
pub fn merchant_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "Merchant_GoblusLair" => "Noco (Flying Waters)",
        "Merchant_GestralVillage1" => "Jujubree (Gestral Village)",
        "Merchant_GestralVillage2" => "Eesda (Gestral Village)",
        "Merchant_GestralVillage3" => "Gestral Merchant (Sacred River)",
        "Merchant_SeaCliff" => "Jerijeri (Stone Wave Cliffs)",
        "Merchant_ForgottenBattlefield" => "Kasumi (Forgotten Battlefield)",
        "Merchant_OldLumiere" => "Mandelgo (Old Lumiere)",
        "Merchant_Visages" => "Blooraga (Visages)",
        "Merchant_Sirene" => "Klaudiso (Sirene)",
        "Merchant_Monolith" => "Mistra (The Monolith)",
        "Merchant_Lumiere" => "Cribappa (Lumiere)",
        "Merchant_YellowForest" => "Pinabby (Yellow Harvest)",
        "Merchant_OrangeForest" => "Persik (Falling Leaves)",
        "Merchant_MonocosMountain" => "Melosh (The Monolith)",
        "Merchant_Reacher" => "Eragol (The Reacher)",
        // The item is `CleaIsland`, the duel `CleasIsland`.
        "Merchant_CleaIsland" | "Merchant_CleasIsland" => "Fusoka (Flying Manor)",
        "Merchant_Optional3" => "Grour (Renoir's Drafts)",
        "Merchant_TwilightSanctuary" => "Anthonypo (Endless Night Sanctuary)",
        "Merchant_VersosDraft" => "Najabla (Verso's Drafts)",
        _ => return None,
    })
}

/// Level row names (`VisitedLevelRowNames`) and level assets (`MapToLoad`,
/// `LastUsedSavePoint.LevelAssetName`) to the place the game shows. Regions
/// and their assets from the Archipelago randomizer's `RegionConstants.lua`
/// (MIT); small levels from the Fextralife Locations page, where the row
/// name names the place.
pub fn level_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "AncientSanctuary" | "Level_AncientSanctuary_Main_V2" => "Ancient Sanctuary",
        "SideLevel_RedForest" | "Level_RedForest_Main" => "Crimson Forest",
        "SideLevel_TwilightSanctuary" | "Level_Side_TwilightSanctuary" => "Endless Night Sanctuary",
        "SideLevel_CleasTower_Entrance"
        | "SideLevel_CleasTower"
        | "CleasTower_GroundFloorEntrance"
        | "Level_Side_CleasTower" => "Endless Tower",
        "EsquieNest" | "LevelMain_EsquieNest" => "Esquie's Nest",
        "SideLevel_OrangeForest" | "Level_OraneForest_Main" => "Falling Leaves",
        "SideLevel_CleasFlyingHouse" | "Level_CleaFlyingHouse_Main" => "Flying Manor",
        "SideLevel_CleasWorkshop" | "Level_Side_CleasWorkShop_V2" => "Painting Workshop",
        "GoblusLair" | "Level_Goblu_Main_V5" => "Flying Waters",
        "ForgottenBattlefield" | "Level_Main_ForgottenBattlefield_V2" => "Forgotten Battlefield",
        "SidelLevel_FrozenHearts" | "Level_Side_FrozenHeart" => "Frozen Hearts",
        "GestralVillage" | "Level_Main_GestralVillage_V2" => "Gestral Village",
        "Lumiere" | "Level_Lumiere_Main_V2" => "Lumiere",
        "MonocoStation" | "Level_MonocoStation" => "Monoco's Station",
        "OldLumiere" | "Level_OldLumiere_Main" => "Old Lumiere",
        "Sirene" | "Level_Sirene_Main_V2" => "Sirene",
        "SeaCliff" | "Level_SeaCliff_Main_V2" => "Stone Wave Cliffs",
        "SideLevel_Reacher" | "Level_Reacher_Main_V2" => "The Reacher",
        "SideLevel_VersosDraft" | "Level_Side_VersosDraft" | "Level_Small_EsquieRealCousin" => {
            "Verso's Drafts"
        }
        "Visages" | "Level_Visages_Main_V1" => "Visages",
        "SideLevel_YellowForest" | "Level_YellowForest_Main" => "Yellow Harvest",
        "Camps" | "Level_Camp_Main" => "Camp",
        "WorldMap" | "Level_WorldMap_Main_V2" => "The Continent",
        "SmallLevel_CoastalCave" | "SmallLevel_CrulerBrulerWeaponry_Blockout" => "Coastal Cave",
        "SideLevel_AxonPath" | "Level_Monolith_Floor_1" => "Renoir's Drafts",
        "SmallLevel_Visages" | "SmallLevel_MF_Zone_01" => "Isle of the Eyes",
        "SpringMeadows" | "Level_SpringMeadows_Main_V2" => "Spring Meadows",
        "Monolith_Exterior_Peak"
        | "Monolith_Interior_Climb"
        | "Monolith_Interior_PaintressIntro"
        | "Level_Monolith_Exterior_Peak_Main"
        | "Level_Monolith_Interior_Climb_Main" => "The Monolith",
        "Manor" | "Manor_Main_WP" => "The Manor",
        "SideLevel_DarkShores" => "Dark Shores",
        "MiniLevel_BladesGraveyard" => "Blades' Graveyard",
        "MiniLevel_BoatGraveyardBlue" | "MiniLevel_BoatGraveyardPurple" => "Boat Graveyard",
        "MiniLevel_WhiteTree" => "White Tree",
        "SmallLevel_CaveAbbest" => "Abbest Cave",
        "SmallLevel_CavernCrusher" => "Crushing Cavern",
        "SmallLevel_Cemetery" => "Floating Cemetery",
        "SmallLevel_ChosenPath" => "The Chosen Path",
        "SmallLevel_DarkGestralArena" => "Dark Gestral Arena",
        "SmallLevel_FlyingCasinoEntrance" => "Flying Casino",
        "SmallLevel_GestralBeach" => "Gestral Beach",
        "SmallLevel_GestralHiddenArena" => "Hidden Gestral Arena",
        "SmallLevel_RedWoods" => "Red Woods",
        "SmallLevel_SacredRiver" => "Sacred River",
        "SmallLevel_SimonArea" => "The Abyss",
        "SmallLevel_SinisterCave" => "Sinister Cave",
        "SmallLevel_StoneQuarry" => "Stone Quarry",
        "SmallLevel_StonewaveCliffsCave" => "Stone Wave Cliffs Cave",
        "SmallLevel_TheCanvas" => "The Canvas",
        "SmallLevel_TheCarrousel" => "The Carousel",
        "SmallLevel_WhiteSands" => "White Sands",
        _ => return None,
    })
}

/// `Main_GoldenPath` objectives (`7_SeaCliff`) to the story step.
pub fn main_objective_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "1_LumiereBeginning" => "Lumiere: the Gommage",
        "2_SpringMeadow" => "Spring Meadows",
        "3_Goblu" => "Flying Waters",
        "4_AncientSanctuary" => "Ancient Sanctuary",
        "5_GestralVillage" => "Gestral Village",
        "6_EsquieNest" => "Esquie's Nest",
        "7_SeaCliff" => "Stone Wave Cliffs",
        "8_ForgottenBattlefield" => "Forgotten Battlefield",
        "9_MonocoStation" => "Monoco's Station",
        "10_OldLumiere" => "Old Lumiere",
        "11_Axon1" => "First Axon",
        "12_Axon2" => "Second Axon",
        "13_EnterTheMonolith" => "Enter the Monolith",
        "14_DefeatthePaintress" => "Defeat the Paintress",
        "15_ReturnToLumiereAfterMonolith" => "Return to Lumiere",
        "16_GoBackToLumiereAndDefeatRenoir" => "Defeat Renoir in Lumiere",
        "17_RenoirDefeated" => "Renoir defeated",
        _ => return None,
    })
}

/// `QuestStatuses` ids to a short English label. The game has no quest log,
/// so these are descriptions of what each tracker follows (quest groups
/// from the Archipelago randomizer's `QuestConstants.lua`, places, NPCs and
/// bosses from the Fextralife wiki), not in-game strings.
pub fn quest_name(id: &str) -> Option<&'static str> {
    if id.starts_with("MainPath_Ep") {
        return Some("Epilogue");
    }
    Some(match id {
        "Main_GoldenPath" => "Main story",
        "Main_ForcedCamps" => "Main story: camps",
        "Main_EsquieNestBringStone" => "Main story: bring Esquie his stone",
        "Main_ManorInterlude" => "Main story: Manor interlude",
        "Main_BeatingMirrorRenoirOldLumiere" => "Main story: Renoir in Old Lumiere",
        "Quests_LumiereAct1" => "Prologue: Lumiere",
        "SecondaryObjectives_MainPath" => "Main story: side objectives",
        "AxonsHearts" => "Axons' hearts",
        "LumiereAct3_Teleporter" => "Lumiere (Act III): teleporter",
        "GPE_ExplosionsLumiereAct3" => "Lumiere (Act III): explosions",
        "Camp_WriteInGustaveJournal" => "Camp: write in Gustave's journal",
        "TheExpeditionFestival" => "The Expedition Festival",
        "Festival_MaelleBattle" => "Expedition Festival: duel with Maelle",
        "TheGestralTournament" => "Gestral Village tournament",
        "GV_DefeatGolgraWithMonoco" => "Gestral Village: beat Golgra with Monoco",
        "DarkGestralArena_Golgra" => "Dark Gestral Arena",
        "Bonus_LostGestrals" => "Lost Gestrals",
        "Bonus_FlyingCasino" => "Flying Casino",
        "Bonus_WarriorForest" => "The Gestral warrior's forest",
        "Bonus_GustaveInvention" => "Gustave's invention",
        "Bonus_GustaveHomageEarlyUnlock" => "Homage to Gustave",
        "Bonus_JournalCollector" => "Expedition Journal collector",
        "Bonus_HuntingBoard" => "Hunting board",
        "Bonus_HiddenGestralArena" => "Hidden Gestral Arena",
        "Bonus_StrongestPunch" => "The strongest punch",
        "Bonus_HangingGestral" => "The hanging Gestral",
        "Bonus_GrandisFashion" => "Grandis fashion",
        "Bonus_GrandisDefense" => "Grandis defense",
        "Bonus_MonsterInBasement" => "The monster in the basement",
        "Bonus_ManBeforeFracture" => "The man before the Fracture",
        "Bonus_OldDoor" => "The old door",
        "Bonus_KeyOldLumiere" => "The Old Lumiere key",
        "Bonus_CrushingWalls" => "Crushing Cavern",
        "Bonus_GatesOfSkill" => "Gates of skill",
        "Bonus_CleaTowers" => "Clea's towers",
        "Bonus_Carrousel" => "The Carousel",
        "Bonus_ChosenPath" => "The Chosen Path",
        "Bonus_ChromaDoorMime" => "Chroma door Mimes",
        "Bonus_CoastalCave" => "Coastal Cave",
        "Bonus_AlphaEater" => "Chromatic Nevron eater",
        "Bonus_VD_DivingBoard" => "Verso's Drafts: diving board",
        "Bonus_VD_PirateShip" => "Verso's Drafts: pirate ship",
        "Bonus_VD_Ride" => "Verso's Drafts: ride",
        "Bonus_VD_WheeWhooBalance" => "Verso's Drafts: balance",
        "FacelessBoy_OrangeForest" => "The faceless boy (Falling Leaves)",
        "CleaWorkshopQuest" => "Clea's workshop",
        "CleasWorkshop_Deadzones" => "Clea's workshop: dead zones",
        "CleaFlyingHouse_4Statues" => "Flying Manor: four statues",
        "CleaTower_CleaDialogue" => "Endless Tower: talk to Clea",
        "RedForestStates" => "Crimson Forest",
        "MM_StalactStuck" => "Monoco's Station: stuck Stalact",
        "Relationship_Conditions" => "Relationship conditions",
        "Relationship_Lune" => "Relationship: Lune",
        "Relationship_Maelle" => "Relationship: Maelle",
        "Relationship_Monoco" => "Relationship: Monoco",
        "Relationship_Sciel" => "Relationship: Sciel",
        "Relationship_Esquie" => "Relationship: Esquie",
        "Relationship_Noco" => "Relationship: Noco",
        "Nevron_Benisseur" => "Nevron request: Benisseur",
        "Nevron_DanseuseDanceClass" => "Nevron request: Danseuse dance class",
        "Nevron_DemineurMissingMine" => "Nevron request: Demineur's missing mine",
        "Nevron_Hexga" => "Nevron request: Hexga",
        "Nevron_JarNeedLight" => "Nevron request: Jar needs light",
        "Nevron_JudgeOfMercy" => "Nevron request: Judge of Mercy",
        "Nevron_PortierDoorMaze" => "Nevron request: Portier door maze",
        "Nevron_SmallBourgeon" => "Nevron request: the small Bourgeon",
        "Nevron_Troubadour" => "Nevron request: Troubadour",
        "Nevron_WeaponlessChalier" => "Nevron request: weaponless Chalier",
        "Gestralbeach_BeachVolley" => "Gestral Beach: volleyball",
        "Gestralbeach_ClimbWall" => "Gestral Beach: climbing wall",
        "Gestralbeach_GestralRace" => "Gestral Beach: race",
        "Gestralbeach_OnlyUp" => "Gestral Beach: Only Up",
        "Gestralbeach_Wipeout" => "Gestral Beach: Wipeout",
        _ => return None,
    })
}

/// `E_ExplorationCapacity`: abilities in levels. 7 (camp) is also confirmed
/// by the E33 randomizer's save patcher; 6 is not named anywhere.
pub fn exploration_capacity(index: u32) -> String {
    match index {
        0 => "free_aim".to_owned(),
        1 => "attack_in_world".to_owned(),
        2 => "free_aim_teleport".to_owned(),
        3 => "overlay".to_owned(),
        4 => "game_menu".to_owned(),
        5 => "fast_travel".to_owned(),
        7 => "camp".to_owned(),
        _ => format!("capacity_{index}"),
    }
}

/// `E_WorldMapExplorationCapacity`: Esquie's world map abilities.
pub fn esquie_ability(index: u32) -> String {
    match index {
        0 => "mount".to_owned(),
        1 => "harden_lands".to_owned(),
        2 => "swim".to_owned(),
        3 => "swim_boost".to_owned(),
        4 => "fly".to_owned(),
        _ => format!("ability_{index}"),
    }
}

/// `DeluxeEdition` to `deluxe_edition`.
pub fn snake_case(id: &str) -> String {
    let mut out = String::with_capacity(id.len() + 4);
    let mut previous_lower = false;
    for ch in id.chars() {
        if ch.is_ascii_uppercase() {
            if previous_lower {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            previous_lower = false;
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch);
            previous_lower = true;
        } else {
            if !out.ends_with('_') && !out.is_empty() {
                out.push('_');
            }
            previous_lower = false;
        }
    }
    out
}

/// Weapons and Pictos share `WeaponProgressions`. Weapon ids are one
/// invented word whose ending names the wielder: `-am`/`-so` swords
/// (Gustave and Verso), `-im` Lune, `-um` Maelle, `-on`/`-an` Sciel, `-aro`
/// Monoco, with `_<n>` variants and `VD_<Character>_<n>` for Verso's Drafts.
/// Picto ids are English CamelCase (`AugmentedAttack`). Checked against every
/// equipped weapon and Lumina in the corpus.
pub fn looks_like_weapon(id: &str) -> bool {
    if id.starts_with("VD_") || id.starts_with("Debug") || id.contains("Weapon") {
        return true;
    }
    let base = match id.rsplit_once('_') {
        Some((base, number)) if number.bytes().all(|byte| byte.is_ascii_digit()) => base,
        _ => id,
    };
    let mut chars = base.chars();
    let one_word = chars.next().is_some_and(|first| first.is_ascii_uppercase())
        && chars.all(|ch| ch.is_ascii_lowercase());
    one_word
        && ["am", "so", "im", "um", "on", "an", "aro"]
            .iter()
            .any(|suffix| base.ends_with(suffix))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Journal,
    MusicRecord,
    Outfit,
    Haircut,
    MonocoFoot,
    GradientUnlock,
    Merchant,
    Key,
    /// Counted in `Materials` or `Collectibles` counters.
    Counted,
    Consumable,
    Other,
}

/// Groups `InventoryItems` ids by prefix and suffix.
pub fn item_kind(id: &str) -> ItemKind {
    let cosmetic = |prefix: &str| {
        id.strip_prefix(prefix).is_some_and(|rest| {
            rest.starts_with(|ch: char| ch.is_ascii_uppercase()) && rest.contains('_')
        })
    };
    if id.starts_with("Journal_") {
        ItemKind::Journal
    } else if id.starts_with("MusicRecord_") {
        ItemKind::MusicRecord
    } else if cosmetic("Skin") {
        ItemKind::Outfit
    } else if cosmetic("Face") {
        ItemKind::Haircut
    } else if id.len() > 4 && id.ends_with("Foot") {
        ItemKind::MonocoFoot
    } else if id.starts_with("GradientUnlock_") {
        ItemKind::GradientUnlock
    } else if id.starts_with("Merchant_") {
        ItemKind::Merchant
    } else if id.starts_with("Quest_") {
        ItemKind::Key
    } else if id.starts_with("UpgradeMaterial_")
        || id.starts_with("ChromaPack_")
        || id.starts_with("ConsumableUpgradeMaterial_")
        || matches!(
            id,
            "Consumable_LuminaPoint" | "Consumable_Respec" | "LostGestral" | "FestivalToken"
        )
    {
        ItemKind::Counted
    } else if id.starts_with("Consumable_") || id.ends_with("Shard") || id.ends_with("Consumable") {
        ItemKind::Consumable
    } else {
        ItemKind::Other
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encounter {
    Boss,
    Chromatic,
    Petank,
    Arena,
    MerchantDuel,
    Other,
}

/// Groups `BattledEnemies`/`EncounteredEnemies` ids. Named encounters are
/// level-design rows (`LD_Battle_Paintress`); world enemies are
/// `ObjectID_Enemy_<level>_<blueprint>_C_<guid>`, and Chromatic variants
/// carry `Alpha` in the blueprint name.
pub fn encounter_kind(id: &str) -> Encounter {
    if id.contains("Petank") {
        Encounter::Petank
    } else if id.starts_with("Merchant_") {
        Encounter::MerchantDuel
    } else if id.starts_with("GV_Arena_")
        || id.starts_with("GV_Sciel_Arena")
        || id.starts_with("DarkGestralArena_")
    {
        Encounter::Arena
    } else if is_boss(id) {
        Encounter::Boss
    } else if id.to_ascii_lowercase().contains("alpha") {
        Encounter::Chromatic
    } else {
        Encounter::Other
    }
}

fn is_boss(id: &str) -> bool {
    // The Paintress intro fight is scripted to be lost.
    if id == "LD_Battle_PaintressIntro" {
        return false;
    }
    id.starts_with("LD_Battle_")
        || id.starts_with("LD_Golgra")
        || id.starts_with("GV_Golgra")
        || id.starts_with("Boss_")
        || id.starts_with("CFH_Boss_")
        || matches!(
            id,
            "LD_Duolliste" | "Simon" | "LumiereAct3_MaelleFinalBattle"
        )
}
