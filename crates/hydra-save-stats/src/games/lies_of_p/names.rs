//! Names for the game's code names. Ids without a known name stay raw.
//!
//! Sources (facts only, no code):
//! - Item names: `item_names.rs`, the id-to-name pairs of the Lies of P Save
//!   Editor by xcier (https://github.com/xcier/Lies-of-P-Save-Editor, no
//!   license), plus a few gestures and costumes matched by hand to the
//!   Fextralife Gestures and Costumes pages.
//! - P-Organ abilities: the Fextralife P-Organ page lists four abilities per
//!   type and tier. `CL<tier>_<COLOR>_<n>` is the `(n - 1) % 4`-th of that
//!   tier and type (RED attack, BLUE survival, GREEN ability, YELLOW item);
//!   the editor's `SpecialBuff_CL*` names agree with that order.
//! - Bosses, NPCs, Stargazers, regions: Fextralife Bosses, NPCs and
//!   Stargazers pages. Stargazer code names come from the teleport list of
//!   LiesofP-UltimateAccess by mattdavida (MIT,
//!   https://github.com/mattdavida/LiesofP-UltimateAccess); each name is
//!   matched to an id by its words and by the order both lists share.
//!
//! Main boss numbering: the `CH<nn>` of the `CH<nn>_boss_kill` quests is the
//! same stage number as the `CH<nn>_Boss_Ergo` items, whose descriptions name
//! the boss, and as the `ch<n>_Boss_*` themes in `PlayedBGMList`. Corpus
//! saves confirm 01-05 against the boss arenas cleared. Chapter 10 has no
//! boss. `CH14` is the fight that ends in the Good and True endings: the
//! Nameless Puppet.

use super::item_names::ITEMS;

/// The main bosses: stage, snake_case id, name.
pub const MAIN_BOSSES: [(u32, &str, &str); 13] = [
    (1, "parade_master", "Parade Master"),
    (2, "scrapped_watchman", "Scrapped Watchman"),
    (3, "kings_flame_fuoco", "King's Flame, Fuoco"),
    (4, "fallen_archbishop_andreus", "Fallen Archbishop Andreus"),
    (
        5,
        "eldest_of_the_black_rabbit_brotherhood",
        "Eldest of the Black Rabbit Brotherhood",
    ),
    (6, "romeo_king_of_puppets", "Romeo, King of Puppets"),
    (7, "champion_victor", "Champion Victor"),
    (
        8,
        "green_monster_of_the_swamp",
        "Green Monster of the Swamp",
    ),
    (9, "black_rabbit_brotherhood", "Black Rabbit Brotherhood"),
    (11, "corrupted_parade_master", "Corrupted Parade Master"),
    (12, "laxasia_the_complete", "Laxasia the Complete"),
    (13, "simon_manus", "Simon Manus, Awakened God"),
    (14, "nameless_puppet", "Nameless Puppet"),
];

/// Snake_case id and name of main boss stage `CH<nn>`.
pub fn main_boss(stage: u32) -> Option<(&'static str, &'static str)> {
    MAIN_BOSSES
        .iter()
        .find(|(number, _, _)| *number == stage)
        .map(|(_, boss, name)| (*boss, *name))
}

/// Boss arena level (`BossRoom-<level>-<n>`) to its main boss stage. 01-05
/// are checked on the corpus (the arena clears with that boss's kill quest);
/// 06 and 07 follow the story order and the level name.
pub fn boss_room(level: &str) -> Option<u32> {
    Some(match level {
        "LD_Outer_Station_DSN" => 1,
        "LV_Inner_UpperStreet_DSN" => 2,
        "LV_Inner_Factory_DSN" => 3,
        "LV_Inner_Cathedral_DSN" => 4,
        "LV_Krat_Old_Town_DSN" => 5,
        "LV_Krat_EastEndWard_DSN" => 6,
        "LV_Outer_Exhibition_DSN" => 7,
        _ => return None,
    })
}

/// Endings from the `CH14_boss_kill_Ending_*` quests (Fextralife: Endings).
pub fn ending(suffix: &str) -> Option<&'static str> {
    Some(match suffix {
        "Good" => "free_from_the_puppet_string",
        "True" => "real_boy",
        _ => return None,
    })
}

/// `ELFirstStat::E_VITALITY` to its attribute.
pub enum Attribute {
    Vitality,
    Vigor,
    Tenacity,
    Capacity,
    Motivity,
    Technique,
    Advance,
}

pub fn attribute(value: &str) -> Option<Attribute> {
    let (_, label) = value.rsplit_once("::").unwrap_or(("", value));
    Some(match label {
        "E_VITALITY" => Attribute::Vitality,
        "E_VIGOR" => Attribute::Vigor,
        "E_TENACITY" => Attribute::Tenacity,
        "E_CAPACITY" => Attribute::Capacity,
        "E_MOTIVITY" => Attribute::Motivity,
        "E_TECHNIQUE" => Attribute::Technique,
        "E_ADVANCE" => Attribute::Advance,
        _ => return None,
    })
}

/// `Enum::E_SOME_VALUE` or `Enum::SomeValue` to `some_value`.
pub fn enum_snake(value: &str) -> String {
    let (_, label) = value.rsplit_once("::").unwrap_or(("", value));
    let label = label.strip_prefix("E_").unwrap_or(label);
    snake_case(label)
}

/// `VeryEasy` and `VERY_EASY` to `very_easy`; anything outside
/// `[A-Za-z0-9_]` is dropped.
pub fn snake_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 4);
    let mut previous_lower = false;
    for ch in text.chars() {
        if ch.is_ascii_uppercase() {
            if previous_lower && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            previous_lower = false;
        } else if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            previous_lower = true;
        } else if ch == '_' || ch == ' ' || ch == '-' {
            if !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            previous_lower = false;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out.truncate(64);
    out
}

/// `NpcSpotList` to `npc`, `PropItemSpotList` to `prop_item`.
pub fn spot_kind(list: &str) -> String {
    snake_case(list.strip_suffix("SpotList").unwrap_or(list))
}

/// What an inventory code name is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Handle,
    Blade,
    LegionArm,
    Amulet,
    Record,
    Gesture,
    Outfit,
    Letter,
    BossErgo,
    Wishstone,
    Curio,
    Quartz,
    GoldCoinFruit,
    Other,
}

pub fn category(id: &str) -> Category {
    let starts = |prefix: &str| id.starts_with(prefix);
    if starts("WP_PC_HND_") {
        Category::Handle
    } else if starts("WP_PC_BLD_") {
        Category::Blade
    } else if starts("SlaveArm_") {
        Category::LegionArm
    } else if starts("AC_") {
        Category::Amulet
    } else if starts("Collection_Record_") {
        Category::Record
    } else if starts("Gesture_") {
        Category::Gesture
    } else if starts("Costume_") || starts("HatCostume_") || starts("Head_") || starts("Mask_") {
        Category::Outfit
    } else if starts("Collection_") {
        Category::Letter
    } else if starts("CH") && id.ends_with("_Boss_Ergo") {
        Category::BossErgo
    } else if starts("Monad_Unit_") {
        Category::Wishstone
    } else if starts("Epic_") {
        Category::Curio
    } else if id.eq_ignore_ascii_case("Quartz") {
        Category::Quartz
    } else if id == "Exchange_GoldenFruit" {
        Category::GoldCoinFruit
    } else {
        Category::Other
    }
}

/// Display name of an item code name.
pub fn item(id: &str) -> Option<&'static str> {
    if let Ok(index) = ITEMS.binary_search_by(|(key, _)| (*key).cmp(id)) {
        return ITEMS.get(index).map(|(_, name)| *name);
    }
    WIKI_ITEMS
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, name)| *name)
}

/// Gestures and costumes the editor leaves unnamed, matched by the words of
/// the id to the Fextralife Gestures and Costumes pages.
const WIKI_ITEMS: [(&str, &str); 20] = [
    ("Costume_Alidoro", "Treasure Hunter's Hunting Apparel"),
    ("Costume_GuanYu", "Armor of The Honorable"),
    ("Gesture_Anger", "Anger"),
    ("Gesture_Boast", "Swagger"),
    ("Gesture_Clap", "Clap"),
    ("Gesture_Fear", "Fear"),
    ("Gesture_Hi", "Greet"),
    ("Gesture_Joy", "Happy"),
    ("Gesture_Pray", "Pray"),
    ("Gesture_Provoke", "Taunt"),
    ("Gesture_Sad", "Sad"),
    ("Gesture_Show_Cloth", "Show Off Clothes"),
    ("Gesture_Sitdown", "Sit"),
    ("HatCostume_AlchemistHat", "Alchemist's Hat"),
    ("HatCostume_Alidoro", "Treasure Hunter's Mask"),
    ("HatCostume_GuanYu", "Bandana of The Honorable"),
    ("HatCostume_RedHat", "Winter Festival Peaked Hat"),
    ("HatCostume_ReindeerHorn", "Earnest Reindeer's Antlers"),
    ("Head_Glassess_Emerald", "Illusory Emerald Glasses"),
    ("Head_Glassess_RudolfNose", "Midwinter Night's Red Nose"),
];

/// The weapon a handle and a blade make when both come from the same weapon:
/// "Wintry Rapier's Handle" and "Wintry Rapier's Blade" make "Wintry Rapier".
pub fn weapon(handle: Option<&str>, blade: Option<&str>) -> Option<String> {
    let base = |name: &str| -> String {
        let mut base = name;
        for suffix in ["Handle", "Blade", "Head"] {
            if let Some(stripped) = base.strip_suffix(suffix) {
                base = stripped.trim_end();
                break;
            }
        }
        base.strip_suffix("'s").unwrap_or(base).to_owned()
    };
    let (handle, blade) = (base(handle?), base(blade?));
    (!handle.is_empty() && handle == blade).then_some(handle)
}

/// A P-Organ ability: tier, kind and name.
pub struct Quartz {
    pub tier: u32,
    pub kind: &'static str,
    pub name: &'static str,
}

const QUARTZ_KINDS: [(&str, &str); 4] = [
    ("RED", "attack"),
    ("BLUE", "survival"),
    ("GREEN", "ability"),
    ("YELLOW", "item"),
];

/// `CL<tier>_<COLOR>_<n>` to its ability.
pub fn quartz(code: &str) -> Option<Quartz> {
    let rest = code.strip_prefix("CL")?;
    let (tier, rest) = rest.split_once('_')?;
    let (color, number) = rest.split_once('_')?;
    let tier: u32 = tier.parse().ok()?;
    let number: u32 = number.parse().ok()?;
    let kind_index = QUARTZ_KINDS.iter().position(|(key, _)| *key == color)?;
    let (_, kind) = QUARTZ_KINDS.get(kind_index)?;
    // Numbers run on across tiers: tier 2 holds 5 to 8.
    let first = tier.checked_sub(1)?.checked_mul(4)?.checked_add(1)?;
    if !(first..first + 4).contains(&number) {
        return None;
    }
    let names = P_ORGAN.get(usize::try_from(tier - 1).ok()?)?;
    let name = names
        .get(kind_index)?
        .get(usize::try_from(number - first).ok()?)?;
    Some(Quartz { tier, kind, name })
}

/// Fextralife P-Organ page: per tier, the attack, survival, ability and item
/// abilities in page order.
const P_ORGAN: [[[&str; 4]; 4]; 7] = [
    [
        [
            "Enhance Charge Stagger ATK 1",
            "Enhance Fatal Attack ATK 1",
            "Enhance Fable Arts ATK 1",
            "Increase Staggered Duration 1",
        ],
        [
            "Enhance Guard Regain Recovery 1",
            "Enhance Fatal Attack Pulse Cell Charge",
            "Lower Damage when Discharged 1",
            "Lower Damage while Dodging 1",
        ],
        [
            "Charge Legion when eliminating an enemy 1",
            "Lowers Charge Attack Stamina Consumption 1",
            "Perfect Guard Fable Charge Enhance 1",
            "Increase Weapon Durability Recovery Speed 1",
        ],
        [
            "Legion Magazine Effect Enhance 1",
            "Increases Ergo upon eliminating an enemy 1",
            "Increases Consumable possession limit 1",
            "Increases Throwing Object possession limit 1",
        ],
    ],
    [
        [
            "Enhances Weapon ATK when Durability is at maximum 1",
            "Enhance Weapon ATK when Discharged 1",
            "Enhance Ambush Stagger ATK 1",
            "Enhance Perfect Guard Destruction 1",
        ],
        [
            "Enhance Pulse Cell Recovery 1",
            "Lowers Guard Regain reduction 1",
            "Lowers Damage of Charge Attack / Fable Arts",
            "Enhance Attribute Resistance 1",
        ],
        [
            "Lower Legion Consumption in a Crisis 1",
            "Reduces Stamina consumption from Dash",
            "Lowers Weapon Durability Consumption for Ambush Attacks",
            "Lower Stamina Consumption when Discharged",
        ],
        [
            "Increase Consumable Effect Duration 1",
            "Increases Special Grindstone Effect Duration 1",
            "Lower Ergo Loss upon death 1",
            "Enhance Fable Catalyst Effect 1",
        ],
    ],
    [
        [
            "Enhance Condensed Legion Arm ATK 1",
            "Increases Fable Arts Effect Duration 1",
            "Enhance Perfect Guard Destruction 2",
            "Enhance Charge Stagger ATK 2",
        ],
        [
            "Enhance Special Resistance 1",
            "Increase Pulse Cells 3",
            "Lowers Guard Regain reduction 2",
            "Lower Damage when Discharged 2",
        ],
        [
            "Lowers Weapon Durability Consumption when Weight Increases",
            "Lowers Damage temporarily when using the Wishstone",
            "Charge Fable when reviving",
            "Naturally recovers Durability of inactive weapons 1",
        ],
        [
            "Reduces item prices 1",
            "Legion Magazine Effect Enhance 2",
            "Increase max Gold Coin Fruit 1",
            "Increases Ergo upon eliminating an enemy 2",
        ],
    ],
    [
        [
            "Enhance Fable Arts ATK 2",
            "Lower Weapon Durability Consumption 1",
            "Lowers natural recovery upon weapon attack 1",
            "Enhance Weapon ATK when Discharged 2",
        ],
        [
            "Perfect Guard Guard Regain Recovery",
            "Enhance Attribute Resistance 2",
            "Auto Charge Pulse when Discharged",
            "Increase Pulse Cells 4",
        ],
        [
            "Charge Legion when eliminating an enemy 2",
            "Fatal Attack Fable Charger",
            "Lower Legion Consumption in a Crisis 2",
            "Special Grindstone Weapon Durability Recovery",
        ],
        [
            "Increase max Gold Coin Fruit 2",
            "Increases Consumable possession limit 2",
            "Increases Throwing Object possession limit 2",
            "Increase Consumable Effect Duration 2",
        ],
    ],
    [
        [
            "Increases Fable Arts Effect Duration 2",
            "Increase Staggered Duration 2",
            "Enhance Stagger ATK from Behind",
            "Enhance Fatal Attack ATK 2",
        ],
        [
            "Enhance Special Resistance 2",
            "Lower Damage while Dodging 2",
            "Increase Pulse Cells 5",
            "Enhance Guard Regain Recovery 2",
        ],
        [
            "Auto Charge Legion",
            "Lowers Charge Attack Stamina Consumption 2",
            "Perfect Guard Fable Charge Enhance 2",
            "Increase Weapon Durability Recovery Speed 2",
        ],
        [
            "Increase max Gold Coin Fruit 3",
            "Charge Fable upon Pulse Cell use",
            "Lower Ergo Loss upon death 2",
            "Enhance Fable Catalyst Effect 2",
        ],
    ],
    [
        [
            "Enhances Weapon ATK when Durability is at maximum 2",
            "Enhances Condensed Legion Arm ATK 2",
            "Enhance Ambush Stagger ATK 2",
            "Enhances ATK when HP is at maximum",
        ],
        [
            "Lowers Guard damage in discharged state",
            "Lowers Fury Attack damage",
            "Increase Pulse Cells 6",
            "Enhance Deflection Recovery",
        ],
        [
            "Lowers Weapon Durability consumption of stabbing weapons",
            "Lowers Weapon Durability consumption of slashing weapons",
            "Increase Weapon Durability Recovery Speed 3",
            "Naturally recovers Durability of inactive weapons 2",
        ],
        [
            "Legion Magazine Effect Enhance 3",
            "Increases Consumable possession limit 3",
            "Increases Throwing Object possession limit 3",
            "Increases Ergo upon eliminating an enemy 3",
        ],
    ],
    [
        [
            "Lowers natural recovery upon weapon attack 2",
            "Enhances Charge ATK",
            "Lower Weapon Durability Consumption 2",
            "Enhance ATK from Behind",
        ],
        [
            "Reduces Stamina consumption of Dodge when Discharged",
            "Complete recovery of Guard Regain upon guarding a Fury Attack",
            "Enhances attribute status ailment recovery",
            "Enhances special status ailment recovery",
        ],
        [
            "Charges Legion Arm Fable",
            "Perfect Guard No Stamina",
            "Charge Legion when eliminating an enemy 3",
            "Perfect Guard Fable Charge Enhance 3",
        ],
        [
            "Lower Ergo Loss upon death 3",
            "Charges Legion upon Pulse Cell use",
            "Increases Special Grindstone Effect Duration 2",
            "Reduces item prices 2",
        ],
    ],
];

/// What a quest id is.
pub enum QuestKind {
    Npc(&'static str, Option<&'static str>),
    Chapter,
    Tutorial,
    LoadingScreen,
    Other,
}

/// Quest prefix (before the first `_`) to NPC id and name. The name is set
/// only where the prefix is clearly that Fextralife NPC.
const NPCS: [(&str, &str, Option<&str>); 29] = [
    ("Alidoro", "alidoro", Some("Alidoro")),
    ("Antonia", "antonia", Some("Antonia")),
    (
        "BlackMarket",
        "black_market_trader",
        Some("Malum District Black Market Trader"),
    ),
    ("BlackRabbit", "black_rabbit", None),
    // The Hotel Krat blacksmith.
    ("BlackSmith", "eugenie", Some("Eugénie")),
    ("Boy", "boy", None),
    ("Butler", "butler", None),
    ("Cat", "black_cat", Some("Black Cat")),
    ("Cecile", "cecile", Some("Cecile")),
    ("ExiledLady", "exiled_lady", None),
    ("Fox", "red_fox", Some("Red Fox")),
    ("Gemini", "gemini", Some("Gemini")),
    ("Geppetto", "geppetto", Some("Geppetto")),
    ("Giangio", "giangio", Some("Giangio")),
    ("GoldTree", "gold_coin_tree", Some("Gold Coin Tree")),
    ("Madman", "madman", None),
    ("Maidpuppet", "maid_puppet", None),
    ("Merchant", "merchant", None),
    ("Monard", "monard", None),
    ("Phone", "phone", None),
    ("Pilgrim", "pilgrim", None),
    ("Police", "police", None),
    ("RecordPlayer", "record_player", None),
    // The Hotel Krat shop.
    ("ShopKeeper", "polendina", Some("Polendina")),
    ("Sophia", "sophia", Some("Sophia")),
    ("Survivor", "survivor", Some("Survivor")),
    ("Venigni", "venigni", Some("Venigni")),
    ("WhiteLady", "white_lady", Some("White Lady")),
    (
        "Window",
        "old_lady_at_the_window",
        Some("Old Lady at the Window"),
    ),
];

pub fn quest_kind(id: &str) -> QuestKind {
    let prefix = id.split('_').next().unwrap_or(id);
    if let Some((_, npc, name)) = NPCS.iter().find(|(key, _, _)| *key == prefix) {
        return QuestKind::Npc(npc, *name);
    }
    if id.starts_with("LoadingScreen_") {
        return QuestKind::LoadingScreen;
    }
    let is_chapter = id
        .strip_prefix("DLC_")
        .unwrap_or(id)
        .strip_prefix("CH")
        .is_some_and(|rest| {
            rest.len() >= 2 && rest.bytes().take(2).all(|byte| byte.is_ascii_digit())
        });
    if is_chapter {
        return QuestKind::Chapter;
    }
    let lower = id.to_ascii_lowercase();
    if lower.starts_with("tutorial_")
        || lower.starts_with("qst_")
        || lower.contains("tuto")
        || lower.ends_with("_check")
    {
        return QuestKind::Tutorial;
    }
    QuestKind::Other
}

/// Stargazer code name to its name on the Fextralife Stargazers page. In
/// every region the corpus reaches (Station Plaza to Estella Opera House)
/// the order the saves list the Stargazers in is the page's order.
const STARGAZERS: [(&str, &str); 67] = [
    ("DLC_LD_Krat_Zoo_BossRoom", "Markiona's Birdcage"),
    ("DLC_LD_Krat_Zoo_FirstEntry", "Strange Forest"),
    ("DLC_LD_Krat_Zoo_Garden", "Carnival Garden"),
    ("DLC_LD_Krat_Zoo_GreenHouse", "Greenhouse Interior"),
    ("DLC_LD_Krat_Zoo_Main", "Hall of Adventure"),
    ("DLC_LD_Krat_Zoo_RainForest", "Jungle Zone Walkway"),
    ("DLC_LD_Krat_Zoo_Savana", "Savanna Experience Center"),
    ("DLC_LD_Krat_Zoo_Tram", "Zoo Tram Station"),
    ("DLC_LD_TwilightHotel", "Eventide Hotel Krat"),
    ("DLC_LD_Underground_Lab_Control", "Security Area"),
    ("DLC_LD_Underground_Lab_ControlRoom", "Coolant Control Room"),
    (
        "DLC_LD_Underground_Lab_Enterance",
        "Zelator Underground Facility",
    ),
    ("DLC_LD_Underground_Lab_Laboratory", "Elixir Research Zone"),
    ("DLC_LD_Underground_Ruin_Boss", "Destroyed Tram Station"),
    (
        "DLC_LD_Underground_Ruin_BossRoom",
        "Sealed Arm of God's Altar",
    ),
    ("DLC_LD_Underground_Ruin_Dock", "Pistris Harbor"),
    (
        "DLC_LD_Underground_Ruin_Enterance",
        "Ancient Ruins Excavation Site",
    ),
    ("DLC_LD_Underground_Ruin_GreenHunter", "Closed Mine Tunnel"),
    ("DLC_LD_Underground_Ruin_Mine", "Ergo Mining Site"),
    ("DLC_LD_Winter_Sea_BeachCave", "Coastal Cave Hideout"),
    ("DLC_LD_Winter_Sea_Enterance", "Sea Cliffs"),
    ("DLC_LD_Winter_Sea_Forest", "Pleroma Forest Cave"),
    ("DLC_LD_Winter_Sea_FrozenSea", "Frozen Coast"),
    ("DLC_LD_Winter_Sea_LightHouse", "Krat Lighthouse"),
    ("DLC_LD_Winter_Sea_Mansion", "Monad Charity House"),
    ("DLC_LD_Winter_Sea_Mansion_2F", "Rose Garden Entrance"),
    (
        "DLC_LD_Winter_Sea_Mansion_Basement",
        "Monad Charity House Cellar",
    ),
    ("DLC_LD_Winter_Sea_Mansion_Library", "Valentinus's Study"),
    ("LD_Arcade_S", "Lorenzini Arcade"),
    ("LD_Boutique_Apt", "Inside the House on Elysion Boulevard"),
    ("LD_Boutique_S", "Elysion Boulevard Entrance"),
    ("LD_Cathrdal_BossRoom", "Archbishop's Altar"),
    ("LD_Cathrdal_Library", "St. Frangelico Cathedral Library"),
    ("LD_Cathrdal_Road", "Path of Misery"),
    ("LD_Cathrdal_S", "St. Frangelico Cathedral Chapel"),
    ("LD_Cathrdal_Village", "Moonlight Town"),
    (
        "LD_CultureStreet_Opera_BossRoom",
        "Estella Opera House Stage",
    ),
    ("LD_CultureStreet_Opera_S", "Estella Opera House Entrance"),
    ("LD_CultureStreet_S", "Rosa Isabelle Street Entrance"),
    ("LD_CultureStreet_Subway", "Rosa Isabelle Street Culvert"),
    ("LD_ExhibitionHall_Pieta", "Saintess of Mercy Statue"),
    ("LD_Factory_BossRoom", "Center of Venigni Works"),
    ("LD_Factory_Channel", "Workshop Union Culvert"),
    ("LD_Factory_ControlRoom", "Venigni Works Control Room"),
    ("LD_Factory_S", "Workshop Union Entrance"),
    ("LD_Hotel_Main", "Hotel Krat"),
    ("LD_Monastery_A_BlackBeach", "Black Seaside"),
    ("LD_Monastery_A_BossRoomReady", "Ascension Bridge"),
    ("LD_Monastery_A_BrokenTower", "Arche Abbey Broken Rift"),
    ("LD_Monastery_A_Enterance", "Arche Abbey Entrance"),
    ("LD_Monastery_A_OuterWall", "Arche Abbey Outer Wall"),
    ("LD_Monastery_A_SeedRoom", "Arche Abbey Prayer Room"),
    (
        "LD_Monastery_B_6F",
        "Arche Abbey Upper Part - Internal Bridge",
    ),
    ("LD_Monastery_B_BossRoom", "Arche Abbey Cradle of the Gods"),
    ("LD_Monastery_B_HiddenBossRoom", "Under the Abyss"),
    (
        "LD_Monastery_B_InnerTower",
        "Arche Abbey Upper Part - Inside",
    ),
    ("LD_OldTown_BossRoom", "Malum District Town Hall"),
    ("LD_OldTown_Pilgrimage", "Path of the Pilgrim"),
    ("LD_OldTown_S", "Malum District"),
    ("LD_Puppet_Grave_BossRoom", "Barren Swamp Nest"),
    ("LD_Puppet_Grave_Bridge", "Barren Swamp Bridge"),
    ("LD_Puppet_Grave_Mine", "Hermit's Cave"),
    ("LD_Puppet_Grave_S", "Barren Swamp Entrance"),
    ("LD_Puppet_Grave_Swamp", "Barren Swamp"),
    ("LD_Puppet_Grave_Valley", "Barren Swamp Ravine"),
    ("LD_Station_Festival", "Cerasani Alley"),
    ("LD_Station_Plaza", "Krat Central Station Plaza"),
];

/// Stargazers named by the words they share with their id on the second
/// half of the list (Krat Central Station, Elysion Boulevard, Relic).
const STARGAZERS_MORE: [(&str, &str); 9] = [
    ("LD_Station_Breakdown", "Collapsed Street"),
    ("LD_Station_House", "Abandoned Apartment"),
    ("LD_Station_Lobby", "Krat Central Station Lobby"),
    ("LD_Station_Platform", "Krat Central Station Platform"),
    ("LD_Station_Street", "Krat Central Station Street"),
    ("LD_TownHall_BossRoom", "Krat City Hall Courtyard"),
    ("LD_TownHall_Road", "Krat City Hall"),
    (
        "LD_Underdark_Ruin_BossRoom",
        "Relic of Trismegistus Combat Field",
    ),
    (
        "LD_Underdark_Ruin_Enterance",
        "Relic of Trismegistus Entrance",
    ),
];

pub fn stargazer(id: &str) -> Option<&'static str> {
    STARGAZERS
        .iter()
        .chain(STARGAZERS_MORE.iter())
        .find(|(key, _)| *key == id)
        .map(|(_, name)| *name)
}

/// Region (Fextralife Stargazers page headings) of a level-design id
/// (`LD_Factory_Channel`, `LD_Boutique_Street`).
pub fn region(id: &str) -> Option<&'static str> {
    let rest = id.strip_prefix("DLC_").unwrap_or(id);
    let rest = rest.strip_prefix("LD_")?;
    const REGIONS: [(&str, &str); 19] = [
        ("Station_Plaza", "Station Plaza"),
        ("Station_Festival", "Station Plaza"),
        ("Station_BossRoom", "Station Plaza"),
        ("Station", "Krat Central Station"),
        ("Hotel", "Hotel Krat"),
        ("Boutique", "Elysion Boulevard"),
        ("TownHall", "Elysion Boulevard"),
        ("Factory", "Workshop Union"),
        ("Cathrdal", "St. Frangelico Cathedral"),
        ("OldTown", "Malum District"),
        ("CultureStreet", "Estella Opera House"),
        ("ExhibitionHall", "Grand Exhibition"),
        ("Arcade", "Grand Exhibition"),
        ("Puppet_Grave", "Barren Swamp"),
        ("Underdark_Ruin", "Relic of Trismegistus"),
        ("Monastery", "Arche Abbey"),
        ("Krat_Zoo", "Krat Zoo"),
        ("Underground_Lab", "Zelator Underground Facility"),
        ("Underground_Ruin", "Ancient Ruins Excavation Site"),
    ];
    if let Some(rest) = rest.strip_prefix("Winter_Sea") {
        return Some(if rest.starts_with("_Mansion") {
            "Monad Charity House"
        } else {
            "Sea Cliffs"
        });
    }
    REGIONS
        .iter()
        .find(|(key, _)| {
            rest.strip_prefix(key)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with('_'))
        })
        .map(|(_, region)| *region)
}
