//! Enum names (from the game's RSZ/enum dumps) and the few display names the
//! stats need.

use serde::Serialize;

/// `chainsaw.CampaignManager.Difficulty`: Rank_10..Rank_40.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Assisted,
    Standard,
    Hardcore,
    Professional,
}

impl Difficulty {
    pub const ALL: [(i64, Difficulty); 4] = [
        (10, Difficulty::Assisted),
        (20, Difficulty::Standard),
        (30, Difficulty::Hardcore),
        (40, Difficulty::Professional),
    ];

    pub fn from_id(id: i64) -> Option<Difficulty> {
        Self::ALL
            .iter()
            .find(|(value, _)| *value == id)
            .map(|(_, difficulty)| *difficulty)
    }
}

/// `chainsaw.GameClearRankDefinition.GameClearRank`. The results screen
/// shows SS as "S+"; guides list S+, S, A and B as the ranks a clear gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ClearRank {
    D,
    C,
    B,
    A,
    S,
    Ss,
}

impl ClearRank {
    pub fn from_id(id: i64) -> Option<ClearRank> {
        Some(match id {
            1 => ClearRank::D,
            2 => ClearRank::C,
            3 => ClearRank::B,
            4 => ClearRank::A,
            5 => ClearRank::S,
            6 => ClearRank::Ss,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Campaign {
    /// Leon's story (`Campaign1001`).
    Main,
    /// Ada's Separate Ways DLC (`Campaign1011`, the `Cp1011` fields).
    SeparateWays,
    /// The Mercenaries (`Campaign1021`).
    Mercenaries,
}

/// Main-story chapter ids in play order (`cp10_chp1_1` .. `cp10_chp5_4`);
/// the position is the chapter number the game shows (checked against the
/// save detail text on the corpus).
pub const MAIN_CHAPTERS: [i64; 16] = [
    21100, 21200, 21300, 22100, 22200, 22300, 23100, 23200, 23300, 24100, 24200, 24300, 25100,
    25200, 25300, 25400,
];

/// Separate Ways chapter ids in play order (`cp11_chp0_1` .. `cp11_chp5_1`).
/// The game shows 7 chapters; these are its 9 stats sections.
pub const SEPARATE_WAYS_CHAPTERS: [i64; 9] = [
    30100, 31100, 31200, 32100, 32200, 33100, 33200, 34100, 35100,
];

/// `chainsaw.ChapterID` values of the two stories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
pub enum Chapter {
    #[serde(rename = "chapter_1")]
    Chapter1,
    #[serde(rename = "chapter_2")]
    Chapter2,
    #[serde(rename = "chapter_3")]
    Chapter3,
    #[serde(rename = "chapter_4")]
    Chapter4,
    #[serde(rename = "chapter_5")]
    Chapter5,
    #[serde(rename = "chapter_6")]
    Chapter6,
    #[serde(rename = "chapter_7")]
    Chapter7,
    #[serde(rename = "chapter_8")]
    Chapter8,
    #[serde(rename = "chapter_9")]
    Chapter9,
    #[serde(rename = "chapter_10")]
    Chapter10,
    #[serde(rename = "chapter_11")]
    Chapter11,
    #[serde(rename = "chapter_12")]
    Chapter12,
    #[serde(rename = "chapter_13")]
    Chapter13,
    #[serde(rename = "chapter_14")]
    Chapter14,
    #[serde(rename = "chapter_15")]
    Chapter15,
    #[serde(rename = "chapter_16")]
    Chapter16,
    #[serde(rename = "sw_chp0_1")]
    SeparateWays0x1,
    #[serde(rename = "sw_chp1_1")]
    SeparateWays1x1,
    #[serde(rename = "sw_chp1_2")]
    SeparateWays1x2,
    #[serde(rename = "sw_chp2_1")]
    SeparateWays2x1,
    #[serde(rename = "sw_chp2_2")]
    SeparateWays2x2,
    #[serde(rename = "sw_chp3_1")]
    SeparateWays3x1,
    #[serde(rename = "sw_chp3_2")]
    SeparateWays3x2,
    #[serde(rename = "sw_chp4_1")]
    SeparateWays4x1,
    #[serde(rename = "sw_chp4_2")]
    SeparateWays4x2,
    #[serde(rename = "sw_chp5_1")]
    SeparateWays5x1,
}

impl Chapter {
    pub fn from_id(id: i64) -> Option<Chapter> {
        use Chapter::*;
        const MAIN: [Chapter; 16] = [
            Chapter1, Chapter2, Chapter3, Chapter4, Chapter5, Chapter6, Chapter7, Chapter8,
            Chapter9, Chapter10, Chapter11, Chapter12, Chapter13, Chapter14, Chapter15, Chapter16,
        ];
        if let Some(index) = MAIN_CHAPTERS.iter().position(|chapter| *chapter == id) {
            return MAIN.get(index).copied();
        }
        Some(match id {
            30100 => SeparateWays0x1,
            31100 => SeparateWays1x1,
            31200 => SeparateWays1x2,
            32100 => SeparateWays2x1,
            32200 => SeparateWays2x2,
            33100 => SeparateWays3x1,
            33200 => SeparateWays3x2,
            34100 => SeparateWays4x1,
            34200 => SeparateWays4x2,
            35100 => SeparateWays5x1,
            _ => return None,
        })
    }
}

/// The chapter number the game shows for a main-story chapter id (1-16).
pub fn main_chapter_number(id: i64) -> Option<u32> {
    MAIN_CHAPTERS
        .iter()
        .position(|chapter| *chapter == id)
        .map(|index| index as u32 + 1)
}

/// `chainsaw.MercenariesDefine.StageKind` (`MerStage_00`-`03`), named in the
/// order of the stage select (Fandom wiki): Village, Castle, Island, Docks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MercenariesStage {
    Village,
    Castle,
    Island,
    Docks,
}

impl MercenariesStage {
    pub fn from_id(id: i64) -> Option<MercenariesStage> {
        Some(match id {
            0 => MercenariesStage::Village,
            1 => MercenariesStage::Castle,
            2 => MercenariesStage::Island,
            3 => MercenariesStage::Docks,
            _ => return None,
        })
    }
}

/// `chainsaw.MercenariesDefine.PlayerCharacterWithCostumeKind` (`Chi0_0`,
/// `Chi0_1`, `Chi1_0`, ... `Chi5_0`: character and costume), named in the
/// order of the character select (Fandom wiki).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MercenariesCharacter {
    Leon,
    LeonPinstripe,
    Luis,
    Krauser,
    Hunk,
    Ada,
    AdaDress,
    Wesker,
}

impl MercenariesCharacter {
    pub fn from_id(id: i64) -> Option<MercenariesCharacter> {
        use MercenariesCharacter::*;
        Some(match id {
            0 => Leon,
            1 => LeonPinstripe,
            2 => Luis,
            3 => Krauser,
            4 => Hunk,
            5 => Ada,
            6 => AdaDress,
            7 => Wesker,
            _ => return None,
        })
    }
}

/// `chainsaw.MercenariesDefine.ScoreRank`. The game shows SS as "S+" and SSS
/// as "S++" (200,000 S, 500,000 S+, 1,000,000 S++ on every stage).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MercenariesRank {
    C,
    B,
    A,
    S,
    Ss,
    Sss,
}

impl MercenariesRank {
    pub fn from_id(id: i64) -> Option<MercenariesRank> {
        use MercenariesRank::*;
        Some(match id {
            0 => C,
            1 => B,
            2 => A,
            3 => S,
            4 => Ss,
            5 => Sss,
            _ => return None,
        })
    }
}

/// What an item id is, from its `it_smNN` / `it_wpNNNN` asset family
/// (`chainsaw.ItemID` names; families checked against biorand's item list).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ItemCategory {
    /// `sm70`.
    Ammo,
    /// `sm71`: herbs, sprays, fish, eggs to eat.
    Recovery,
    /// `sm72`: scopes, stocks, lasers.
    Attachment,
    /// `sm73`: gunpowder and resources for crafting.
    Resource,
    /// `sm74`.
    KeyItem,
    /// `sm75`: treasures and gems.
    Treasure,
    /// `sm76`: treasures with gem sockets.
    CombinableTreasure,
    /// `sm77`: attache cases, maps, recipes, case perks.
    Unique,
    /// `sm79`.
    Charm,
    /// `wp`: guns, knives, grenades, throwable eggs.
    Weapon,
    Other,
}

/// `it_smNN_BBB_CC` ids are NN * 1,600,000 + BBB * 1,600 + CC * 16.
const FAMILY_SIZE: i64 = 1_600_000;
/// `it_wp4000_00_0`, the first weapon id.
pub const FIRST_WEAPON_ITEM: i64 = 274_835_456;
const WEAPON_ITEM_STEP: i64 = 1_600;
const FIRST_WEAPON_ID: i64 = 4000;

pub fn item_category(id: i64) -> ItemCategory {
    if id >= FIRST_WEAPON_ITEM {
        return ItemCategory::Weapon;
    }
    match id / FAMILY_SIZE {
        70 => ItemCategory::Ammo,
        71 => ItemCategory::Recovery,
        72 => ItemCategory::Attachment,
        73 => ItemCategory::Resource,
        74 => ItemCategory::KeyItem,
        75 => ItemCategory::Treasure,
        76 => ItemCategory::CombinableTreasure,
        77 => ItemCategory::Unique,
        79 => ItemCategory::Charm,
        _ => ItemCategory::Other,
    }
}

/// The item id of a `chainsaw.WeaponID` (`wp4000` is `it_wp4000_00_0`).
pub fn weapon_item(weapon_id: i64) -> Option<i64> {
    weapon_id
        .checked_sub(FIRST_WEAPON_ID)?
        .checked_mul(WEAPON_ITEM_STEP)?
        .checked_add(FIRST_WEAPON_ITEM)
}

/// Every `chainsaw.ItemID` (326), sorted by id: the English name (empty
/// for the 53 ids the game never names) and the cells the item takes in
/// the attache case, columns then rows, as the case shows it unturned
/// (0 when unknown).
///
/// Names and footprints are facts from the game's item catalog
/// (`_ItemDefine`: `ItemSizeKind`), as RE4CabbyCodes `items.h` lists them
/// (GPL-3.0; facts only, no code). Two names (Fuel, Flamethrower) come
/// from biorand/re4r `items.json` (MIT), which also gives the 326 ids.
/// Every corpus case fits its grid with no overlap using these footprints.
const ITEMS: &[(i64, &str, u8, u8)] = &[
    (112320000, "Explosive Arrows", 1, 4),
    (112480000, "Blast Arrows", 1, 2),
    (112480160, "", 1, 1),
    (112800000, "Handgun Ammo", 2, 1),
    (112801600, "Magnum Ammo", 2, 1),
    (112803200, "Shotgun Shells", 2, 1),
    (112804800, "Rifle Ammo", 2, 1),
    (112806400, "Submachine Gun Ammo", 2, 1),
    (112808000, "Bolts", 3, 1),
    (112809600, "", 3, 1),
    (112811200, "", 1, 1),
    (112812800, "", 1, 1),
    (112814400, "Fuel", 1, 3),
    (114080000, "Lord of the Waterway", 4, 2),
    (114400000, "Green Herb", 1, 2),
    (114400160, "", 1, 1),
    (114401600, "Red Herb", 1, 2),
    (114401760, "", 1, 1),
    (114403200, "Yellow Herb", 1, 2),
    (114404800, "Mixed Herb (G+G)", 1, 2),
    (114406400, "Mixed Herb (G+G+G)", 1, 2),
    (114408000, "Mixed Herb (G+R)", 1, 2),
    (114409600, "Mixed Herb (G+Y)", 1, 2),
    (114411200, "Mixed Herb (R+Y)", 1, 2),
    (114412800, "Mixed Herb (G+R+Y)", 1, 2),
    (114414400, "Mixed Herb (G+G+Y)", 1, 2),
    (114416000, "First Aid Spray", 1, 2),
    (114417600, "Black Bass", 3, 1),
    (114419200, "Lunker Bass", 4, 2),
    (114420800, "Black Bass (L)", 3, 2),
    (114422400, "Viper", 2, 1),
    (114424000, "Rhinoceros Beetle", 1, 1),
    (116000000, "Scope", 2, 1),
    (116001600, "Red9 Stock", 4, 1),
    (116003200, "High-power Scope", 3, 1),
    (116004800, "Biosensor Scope", 2, 2),
    (116006400, "TMP Stock", 1, 1),
    (116008000, "Laser Sight", 1, 1),
    (116009600, "Matilda Stock", 3, 1),
    (117600000, "Gunpowder", 1, 1),
    (117601600, "Resources (L)", 3, 1),
    (117603200, "Attachable Mines", 2, 1),
    (117604800, "Broken Knife", 1, 3),
    (117606400, "Resources (S)", 2, 1),
    (118880000, "", 1, 1),
    (118881600, "", 1, 1),
    (118883200, "", 1, 1),
    (118884800, "", 1, 1),
    (118886400, "", 1, 1),
    (118888000, "Red Ink", 1, 1),
    (118889600, "Gold Bottle", 1, 1),
    (118891200, "Blue Butterfly", 1, 1),
    (118892800, "", 1, 1),
    (118894400, "", 1, 1),
    (118896000, "", 1, 1),
    (118897600, "", 1, 1),
    (118899200, "", 1, 1),
    (118900800, "", 1, 1),
    (118902400, "", 1, 1),
    (118904000, "Rocket Launcher (Special)", 1, 1),
    (118905600, "Boat Key", 1, 1),
    (118907200, "Silver Bottle", 1, 1),
    (118908800, "", 1, 1),
    (118910400, "", 1, 1),
    (118912000, "Lithographic Stone A", 1, 1),
    (118913600, "Lithographic Stone B", 1, 1),
    (118915200, "Lithographic Stone C", 1, 1),
    (118916800, "Lithographic Stone D", 1, 1),
    (118918400, "", 1, 1),
    (118920000, "Hidden Key", 1, 1),
    (118921600, "Blue Moonstone", 1, 1),
    (118923200, "Power Unit", 1, 1),
    (119203200, "Hexagonal Emblem", 1, 1),
    (119204800, "Insignia Key", 1, 1),
    (119206400, "Halo Wheel", 1, 1),
    (119209600, "Crimson Lantern", 1, 1),
    (119211200, "Level 1 Keycard", 1, 1),
    (119212800, "Level 2 Keycard", 1, 1),
    (119214400, "Level 3 Keycard", 1, 1),
    (119217600, "Crystal Marble", 1, 1),
    (119219200, "Wrench", 1, 1),
    (119220800, "Salazar Family Insignia", 1, 1),
    (119222400, "Lion Head", 1, 1),
    (119224000, "Goat Head", 1, 1),
    (119225600, "Serpent Head", 1, 1),
    (119230400, "Blasphemer's Head", 1, 1),
    (119232000, "Apostate's Head", 1, 1),
    (119235200, "Wooden Cog", 1, 1),
    (119236800, "Dynamite", 1, 1),
    (119238400, "Luis's Key", 1, 1),
    (119244800, "Small Key", 1, 1),
    (119246400, "Checkpoint Crank", 1, 1),
    (119248000, "Hexagon Piece A", 1, 1),
    (119249600, "Hexagon Piece B", 1, 1),
    (119251200, "Hexagon Piece C", 1, 1),
    (119254400, "Dungeon Key", 1, 1),
    (119256000, "Old Wayshrine Key", 1, 1),
    (119257600, "Church Insignia", 1, 1),
    (119259200, "Water Scooter Key", 1, 1),
    (119260800, "Golden Sword", 1, 1),
    (119262400, "Iron Sword", 1, 1),
    (119265600, "Lithographic Stone A", 1, 1),
    (119267200, "Lithographic Stone B", 1, 1),
    (119268800, "Lithographic Stone C", 1, 1),
    (119270400, "Lithographic Stone D", 1, 1),
    (119273600, "Boat Fuel", 1, 1),
    (119275200, "Bunch of Keys", 1, 1),
    (119276800, "Cubic Device", 1, 1),
    (119278400, "Bloodied Sword", 1, 1),
    (119280000, "Rusted Sword", 1, 1),
    (119281600, "Hunter's Lodge Key", 1, 1),
    (119283200, "Unicorn Horn", 1, 1),
    (119284800, "Blue Dial", 1, 1),
    (119286400, "Silver Token", 1, 1),
    (119288000, "Gold Token", 1, 1),
    (119289600, "Wooden Planks", 1, 1),
    (119291200, "", 1, 1),
    (120480000, "Jacket", 1, 1),
    (120481600, "", 1, 1),
    (120483200, "Beret", 1, 1),
    (120484800, "Housekeeper's Barrette", 1, 1),
    (120486400, "Glasses", 1, 1),
    (120800000, "Spinel", 1, 1),
    (120801600, "Pearl Pendant", 1, 1),
    (120803200, "Dirty Pearl Pendant", 1, 1),
    (120809600, "Brass Pocket Watch", 1, 1),
    (120812800, "Elegant Headdress", 1, 1),
    (120814400, "Antique Pipe", 1, 1),
    (120816000, "Pearl Bangle", 1, 1),
    (120817600, "Red Gemstone Ring", 1, 1),
    (120819200, "Gold Bangle", 1, 1),
    (120820800, "Iluminados Pendant", 1, 1),
    (120822400, "Mirror with Pearls & Rubies", 1, 1),
    (120824000, "Golden Hourglass", 1, 1),
    (120825600, "Elegant Perfume Bottle", 1, 1),
    (120827200, "Elegant Chessboard", 1, 1),
    (120828800, "Staff of Royalty", 1, 1),
    (120830400, "Ruby", 1, 1),
    (120832000, "Emerald", 1, 1),
    (120833600, "Sapphire", 1, 1),
    (120835200, "Yellow Diamond", 1, 1),
    (120838400, "Alexandrite", 1, 1),
    (120840000, "Gold Bar", 1, 1),
    (120841600, "Gold Bar (L)", 1, 1),
    (120843200, "Gold Ingot", 1, 1),
    (120844800, "Depraved Idol", 1, 1),
    (120846400, "Vintage Compass", 1, 1),
    (120848000, "Justitia Statue", 1, 1),
    (120849600, "Crystal Ore", 1, 1),
    (120851200, "Ornate Beetle", 1, 1),
    (120852800, "Méndez's False Eye", 1, 1),
    (120854400, "Gold Monocle", 1, 1),
    (120856000, "Lip Rouge", 1, 1),
    (120857600, "Red Beryl", 1, 1),
    (120860800, "Antique Camera", 1, 1),
    (120864000, "Velvet Blue", 1, 1),
    (120865600, "Scratched Emerald", 1, 1),
    (120867200, "Exclusive Upgrade Ticket", 1, 1),
    (120960000, "", 1, 1),
    (122400000, "Elegant Mask", 1, 1),
    (122401600, "Flagon", 1, 1),
    (122403200, "Butterfly Lamp", 1, 1),
    (122404800, "Elegant Crown", 1, 1),
    (122406400, "Golden Lynx", 1, 1),
    (122408000, "Extravagant Clock", 1, 1),
    (122409600, "Splendid Bangle", 1, 1),
    (122411200, "Chalice of Atonement", 1, 1),
    (122412800, "Ornate Necklace", 1, 1),
    (122416000, "Elegant Bangle", 1, 1),
    (123683200, "Recipe: Blast Arrows", 1, 1),
    (123684800, "Attaché Case: Carbon", 1, 1),
    (123686400, "Attaché Case: Vintage", 1, 1),
    (123688000, "Treasure Maps: All", 1, 1),
    (123689600, "", 1, 1),
    (123691200, "", 1, 1),
    (123692800, "", 1, 1),
    (124000000, "Pesetas", 1, 1),
    (124001600, "Body Armor", 1, 1),
    (124003200, "Treasure Map: Village", 1, 1),
    (124004800, "Treasure Map: Castle", 1, 1),
    (124006400, "Treasure Map: Island", 1, 1),
    (124008000, "", 1, 1),
    (124160000, "Case Upgrade (7x10)", 1, 1),
    (124161600, "Case Upgrade (7x12)", 1, 1),
    (124163200, "Case Upgrade (8x12)", 1, 1),
    (124164800, "Case Upgrade (8x13)", 1, 1),
    (124166400, "Case Upgrade (9x13)", 1, 1),
    (124176000, "Attaché Case: Silver", 1, 1),
    (124177600, "Attaché Case: Black", 1, 1),
    (124179200, "Attaché Case: Leather", 1, 1),
    (124192000, "Attaché Case: Gold", 1, 1),
    (124193600, "Attaché Case: Classic", 1, 1),
    (124321600, "Recipe: Handgun Ammo", 1, 1),
    (124323200, "Recipe: Shotgun Shells", 1, 1),
    (124324800, "Recipe: Submachine Gun Ammo", 1, 1),
    (124326400, "Recipe: Rifle Ammo", 1, 1),
    (124328000, "Recipe: Magnum Ammo", 1, 1),
    (124329600, "Recipe: Bolts", 1, 1),
    (124331200, "Recipe: Bolts", 1, 1),
    (124332800, "", 1, 1),
    (124334400, "Recipe: Attachable Mines", 1, 1),
    (124336000, "Recipe: Heavy Grenade", 1, 1),
    (124337600, "Recipe: Flash Grenade", 1, 1),
    (124353600, "Recipe: Mixed Herb (G+G)", 1, 1),
    (124355200, "Recipe: Mixed Herb (G+R)", 1, 1),
    (124356800, "Recipe: Mixed Herb (G+Y)", 1, 1),
    (124358400, "Recipe: Mixed Herb (R+Y)", 1, 1),
    (124360000, "Recipe: Mixed Herb (G+G+G)", 1, 1),
    (124361600, "Recipe: Mixed Herb (G+G+Y)", 1, 1),
    (124363200, "Recipe: Mixed Herb (G+G+Y)", 1, 1),
    (124364800, "Recipe: Mixed Herb (G+R+Y)", 1, 1),
    (124366400, "Recipe: Mixed Herb (G+R+Y)", 1, 1),
    (124368000, "Recipe: Mixed Herb (G+R+Y)", 1, 1),
    (124640000, "Accessory: Hair Color (Red)", 1, 1),
    (124641600, "Accessory: Hair Color (Blue)", 1, 1),
    (124643200, "Accessory: Glasses (Wellington)", 1, 1),
    (124644800, "", 0, 0),
    (124646400, "Accessory: Stylish Mask", 1, 1),
    (124648000, "", 0, 0),
    (126880000, "Charm: Ada Wong (Special)", 1, 1),
    (127200000, "Charm: Don Jose", 1, 1),
    (127201600, "Charm: Don Diego", 1, 1),
    (127203200, "Charm: Don Esteban", 1, 1),
    (127204800, "Charm: Don Manuel", 1, 1),
    (127206400, "Charm: Isabel", 1, 1),
    (127208000, "Charm: Maria", 1, 1),
    (127209600, "Charm: Dr. Salvador", 1, 1),
    (127211200, "Charm: Bella Sisters", 1, 1),
    (127212800, "Charm: Don Pedro", 1, 1),
    (127214400, "Charm: Zealot w/ scythe", 1, 1),
    (127216000, "Charm: Zealot w/ shield", 1, 1),
    (127217600, "Charm: Zealot w/ bowgun", 1, 1),
    (127219200, "Charm: Leader zealot", 1, 1),
    (127220800, "Charm: Soldier w/ dynamite", 1, 1),
    (127222400, "Charm: Soldier w/ stun-rod", 1, 1),
    (127224000, "Charm: Soldier w/ hammer", 1, 1),
    (127225600, "Charm: J.J.", 1, 1),
    (127227200, "Charm: Leon w/ handgun", 1, 1),
    (127228800, "Charm: Leon w/ shotgun", 1, 1),
    (127230400, "Charm: Leon w/ rocket launcher", 1, 1),
    (127232000, "Charm: Merchant", 1, 1),
    (127233600, "Charm: Ashley Graham", 1, 1),
    (127235200, "Charm: Luis Sera", 1, 1),
    (127236800, "Charm: Ada Wong", 1, 1),
    (127238400, "Charm: Chicken", 1, 1),
    (127240000, "Charm: Black Bass", 1, 1),
    (127241600, "Charm: Rhinoceros Beetle", 1, 1),
    (127243200, "Charm: Iluminados Emblem", 1, 1),
    (127244800, "Charm: Striker", 1, 1),
    (127246400, "Charm: Cute Bear", 1, 1),
    (127360000, "Charm: Green Herb", 1, 1),
    (127361600, "Charm: Handgun Ammo", 1, 1),
    (274835456, "SG-09 R", 3, 2),
    (274837056, "Punisher", 3, 2),
    (274838656, "Red9", 3, 2),
    (274840256, "Blacktail", 2, 2),
    (274841856, "Matilda", 3, 2),
    (274843456, "Minecart Handgun", 1, 1),
    (274995456, "W-870", 8, 2),
    (274997056, "Riot Gun", 8, 2),
    (274998656, "Striker", 5, 2),
    (275155456, "TMP", 3, 2),
    (275157056, "Chicago Sweeper", 7, 3),
    (275158656, "LE 5", 6, 2),
    (275475456, "SR M1903", 9, 1),
    (275477056, "Stingray", 7, 2),
    (275478656, "CQBR Assault Rifle", 7, 2),
    (275635456, "Broken Butterfly", 3, 2),
    (275637056, "Killer7", 3, 2),
    (275638656, "Handcannon", 4, 2),
    (275795456, "Bolt Thrower", 4, 2),
    (275795616, "", 1, 1),
    (275957056, "Flamethrower", 6, 2),
    (275958656, "", 6, 2),
    (276115456, "", 5, 2),
    (276117056, "", 1, 1),
    (276275456, "Rocket Launcher", 8, 2),
    (276277056, "Rocket Launcher (Special)", 8, 2),
    (276278656, "Infinite Rocket Launcher", 8, 2),
    (276435456, "Combat Knife", 1, 3),
    (276437056, "Fighting Knife", 1, 4),
    (276438656, "Kitchen Knife", 1, 2),
    (276440256, "Boot Knife", 1, 2),
    (276441856, "", 1, 1),
    (276443456, "", 1, 1),
    (276445056, "Primal Knife", 1, 3),
    (276915456, "", 1, 1),
    (276917056, "", 1, 1),
    (276918656, "", 1, 1),
    (277075456, "Hand Grenade", 1, 1),
    (277077056, "Heavy Grenade", 1, 2),
    (277078656, "Flash Grenade", 1, 2),
    (277080256, "Chicken Egg", 1, 1),
    (277081856, "Brown Chicken Egg", 1, 1),
    (277083456, "Gold Chicken Egg", 1, 1),
    (277085056, "", 1, 1),
    (277086656, "", 1, 1),
    (277088256, "", 1, 1),
    (277235456, "", 1, 1),
    (277237056, "", 1, 1),
    (277238656, "", 1, 1),
    (278035456, "Sentinel Nine", 3, 2),
    (278037056, "Skull Shaker", 5, 1),
    (278195456, "Sawed-off W-870", 6, 2),
    (278197056, "Chicago Sweeper", 7, 3),
    (278198656, "Blast Crossbow", 5, 3),
    (278198816, "", 0, 0),
    (278200256, "Blacktail AC", 2, 2),
    (278201856, "TMP", 3, 2),
    (278203456, "Stingray", 7, 2),
    (278205056, "Rocket Launcher", 8, 2),
    (278206656, "Tactical Knife", 1, 3),
    (278208256, "Elite Knife", 1, 4),
    (278209856, "", 0, 0),
    (278213056, "Infinite Rocket Launcher", 8, 2),
    (278214656, "Punisher MC", 3, 2),
    (278216256, "Red9", 3, 2),
    (278217856, "SR M1903", 9, 1),
    (278515456, "XM96E1", 3, 2),
    (278517056, "Blacktail AC", 2, 2),
    (278518656, "", 3, 2),
    (278520256, "", 7, 3),
    (278520416, "", 1, 1),
    (278521856, "EJF-338 Compound Bow", 7, 3),
    (278522016, "", 1, 4),
    (278523456, "", 1, 4),
];

fn item_entry(id: i64) -> Option<&'static (i64, &'static str, u8, u8)> {
    let index = ITEMS.binary_search_by_key(&id, |entry| entry.0).ok()?;
    ITEMS.get(index)
}

/// The item's English name, when the game gives it one.
pub fn item_name(id: i64) -> Option<&'static str> {
    item_entry(id)
        .map(|entry| entry.1)
        .filter(|name| !name.is_empty())
}

/// Columns and rows the item takes in the attache case, unturned.
pub fn item_footprint(id: i64) -> Option<(u32, u32)> {
    let entry = item_entry(id)?;
    (entry.2 > 0 && entry.3 > 0).then(|| (u32::from(entry.2), u32::from(entry.3)))
}

/// `chainsaw.AttacheCaseSize`: the case size steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CaseSize {
    S,
    M,
    L,
    Xl,
    Xxl,
}

/// The widest case grid, in columns (XL and XXL).
pub const MAX_CASE_COLUMNS: u32 = 13;
/// The tallest case grid, in rows (XXL).
pub const MAX_CASE_ROWS: u32 = 9;

impl CaseSize {
    pub fn from_id(id: i32) -> Option<CaseSize> {
        Some(match id {
            0 => CaseSize::S,
            1 => CaseSize::M,
            2 => CaseSize::L,
            3 => CaseSize::Xl,
            4 => CaseSize::Xxl,
            _ => return None,
        })
    }

    /// Columns and rows of the grid. The merchant's upgrades read
    /// rows x columns: 7x10 (the starting case), 7x12, 8x12, 8x13, 9x13
    /// (biorand/re4r `items.json` case items, Evil Resource's case upgrade
    /// pages). On the corpus the items of each size reach exactly these
    /// edges.
    pub fn grid(self) -> (u32, u32) {
        match self {
            CaseSize::S => (10, 7),
            CaseSize::M => (12, 7),
            CaseSize::L => (12, 8),
            CaseSize::Xl => (13, 8),
            CaseSize::Xxl => (MAX_CASE_COLUMNS, MAX_CASE_ROWS),
        }
    }
}

/// What an attache case skin raises the drop rate of. The in-game
/// descriptions, as Evil Resource quotes them on each case's page; the
/// save does not hold the perk (it is in the game's
/// `AttacheCaseSkinEffectSingleSettingData`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CasePerk {
    /// Silver: "Increased drop rate for handgun ammo."
    HandgunAmmo,
    /// Black: "Increases the drop rate of resources (L)."
    LargeResources,
    /// Leather: "Increases the drop rate of red herbs."
    RedHerbs,
    /// Gold: "Increased drop rate for Pesetas."
    Pesetas,
    /// Classic: "Increased drop rate for gunpowder."
    Gunpowder,
    /// Carbon (Separate Ways): "Increases the drop rate of resources (S)."
    SmallResources,
    /// Vintage (Separate Ways): "Increases the drop rate of green herbs."
    GreenHerbs,
}

/// The attache case skins by item id.
const CASE_SKINS: [(i64, CasePerk); 7] = [
    (123_684_800, CasePerk::SmallResources),
    (123_686_400, CasePerk::GreenHerbs),
    (124_176_000, CasePerk::HandgunAmmo),
    (124_177_600, CasePerk::LargeResources),
    (124_179_200, CasePerk::RedHerbs),
    (124_192_000, CasePerk::Pesetas),
    (124_193_600, CasePerk::Gunpowder),
];

/// The perk of an attache case skin; `None` when the item is not one.
pub fn case_skin_perk(item_id: i64) -> Option<CasePerk> {
    CASE_SKINS
        .iter()
        .find(|(id, _)| *id == item_id)
        .map(|(_, perk)| *perk)
}

/// `chainsaw.CharacterKindID` of the characters with a case skin setting.
pub const LEON_KIND: i64 = 100_000;
pub const ASHLEY_KIND: i64 = 110_000;
pub const ADA_KIND: i64 = 380_000;
