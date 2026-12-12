//! Names for the ids the save stores. Item ids follow the engine's item enum
//! (re4_tweaks `item.h`, zlib); item and room names are the game's English
//! names, written here by hand. Categories group items the way the inventory
//! screen does and were set per id from those names, then checked on the
//! corpus (weapon rows pack tune-up levels, file rows carry a read order).

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SaveKind {
    /// Saved at a typewriter.
    Typewriter,
    /// The save offered at the end of a chapter.
    ChapterEnd,
    /// The clear save offered after the ending.
    GameClear,
}

pub fn save_kind(id: i32) -> Option<SaveKind> {
    match id {
        1 => Some(SaveKind::Typewriter),
        2 => Some(SaveKind::ChapterEnd),
        3 => Some(SaveKind::GameClear),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Scenario {
    /// Leon's story.
    MainStory,
    /// Ada's side story.
    SeparateWays,
}

pub fn scenario(chapter_id: u8) -> Option<Scenario> {
    match chapter_id {
        0..=18 => Some(Scenario::MainStory),
        20..=24 => Some(Scenario::SeparateWays),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
pub enum Chapter {
    #[serde(rename = "chapter_1_1")]
    C1x1,
    #[serde(rename = "chapter_1_2")]
    C1x2,
    #[serde(rename = "chapter_1_3")]
    C1x3,
    #[serde(rename = "chapter_2_1")]
    C2x1,
    #[serde(rename = "chapter_2_2")]
    C2x2,
    #[serde(rename = "chapter_2_3")]
    C2x3,
    #[serde(rename = "chapter_3_1")]
    C3x1,
    #[serde(rename = "chapter_3_2")]
    C3x2,
    #[serde(rename = "chapter_3_3")]
    C3x3,
    #[serde(rename = "chapter_3_4")]
    C3x4,
    #[serde(rename = "chapter_4_1")]
    C4x1,
    #[serde(rename = "chapter_4_2")]
    C4x2,
    #[serde(rename = "chapter_4_3")]
    C4x3,
    #[serde(rename = "chapter_4_4")]
    C4x4,
    #[serde(rename = "chapter_5_1")]
    C5x1,
    #[serde(rename = "chapter_5_2")]
    C5x2,
    #[serde(rename = "chapter_5_3")]
    C5x3,
    #[serde(rename = "chapter_5_4")]
    C5x4,
    #[serde(rename = "final_chapter")]
    Final,
    /// Separate Ways chapters 1-5.
    #[serde(rename = "separate_ways_1")]
    Sw1,
    #[serde(rename = "separate_ways_2")]
    Sw2,
    #[serde(rename = "separate_ways_3")]
    Sw3,
    #[serde(rename = "separate_ways_4")]
    Sw4,
    #[serde(rename = "separate_ways_5")]
    Sw5,
}

const CHAPTERS: [Chapter; 19] = [
    Chapter::C1x1,
    Chapter::C1x2,
    Chapter::C1x3,
    Chapter::C2x1,
    Chapter::C2x2,
    Chapter::C2x3,
    Chapter::C3x1,
    Chapter::C3x2,
    Chapter::C3x3,
    Chapter::C3x4,
    Chapter::C4x1,
    Chapter::C4x2,
    Chapter::C4x3,
    Chapter::C4x4,
    Chapter::C5x1,
    Chapter::C5x2,
    Chapter::C5x3,
    Chapter::C5x4,
    Chapter::Final,
];

const SEPARATE_WAYS: [Chapter; 5] = [
    Chapter::Sw1,
    Chapter::Sw2,
    Chapter::Sw3,
    Chapter::Sw4,
    Chapter::Sw5,
];

pub fn chapter(id: u8) -> Option<Chapter> {
    let id = usize::from(id);
    CHAPTERS
        .get(id)
        .or_else(|| {
            id.checked_sub(20)
                .and_then(|index| SEPARATE_WAYS.get(index))
        })
        .copied()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    /// "Amateur" (the PS2 and later easiest setting).
    Amateur,
    Easy,
    Normal,
    Professional,
}

pub fn difficulty(id: u8) -> Option<Difficulty> {
    match id {
        1 => Some(Difficulty::Amateur),
        3 => Some(Difficulty::Easy),
        5 => Some(Difficulty::Normal),
        6 => Some(Difficulty::Professional),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Character {
    Leon,
    /// Saved during the castle section where Ashley is played.
    Ashley,
    Ada,
    Hunk,
    Krauser,
    Wesker,
    LeonAndAshley,
}

pub fn character(id: u8) -> Option<Character> {
    match id {
        0 => Some(Character::Leon),
        1 => Some(Character::Ashley),
        2 => Some(Character::Ada),
        3 => Some(Character::Hunk),
        4 => Some(Character::Krauser),
        5 => Some(Character::Wesker),
        6 => Some(Character::LeonAndAshley),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Costume {
    /// Leon's chapter 1 jacket.
    Jacket,
    /// Leon without the jacket.
    Normal,
    /// Leon with the armor vest.
    Vest,
    /// Leon's "Special 1" R.P.D. uniform.
    Rpd,
    /// Leon's "Special 2" gangster suit.
    Mafia,
    /// Ada's Resident Evil 2 outfit.
    Re2,
    /// Ada's spy outfit.
    Spy,
    /// A second id for Ada's Resident Evil 2 outfit.
    Re2Alt,
    /// Ada's red dress (her Separate Ways default).
    RedDress,
    /// Ashley's "Special 1" costume, when she is the one played.
    Popstar,
    /// Ashley's "Special 2" armor, when she is the one played.
    Armor,
}

pub fn costume(character: Option<Character>, id: u8) -> Option<Costume> {
    match (character?, id) {
        (Character::Leon | Character::LeonAndAshley, 0) => Some(Costume::Jacket),
        (Character::Leon | Character::LeonAndAshley, 1) => Some(Costume::Normal),
        (Character::Leon | Character::LeonAndAshley, 2) => Some(Costume::Vest),
        (Character::Leon | Character::LeonAndAshley, 3) => Some(Costume::Rpd),
        (Character::Leon | Character::LeonAndAshley, 4) => Some(Costume::Mafia),
        (Character::Ada, 0) => Some(Costume::Re2),
        (Character::Ada, 1) => Some(Costume::Spy),
        (Character::Ada, 2) => Some(Costume::Re2Alt),
        (Character::Ada, 3) => Some(Costume::RedDress),
        (Character::Ashley, 0) => Some(Costume::Normal),
        (Character::Ashley, 1) => Some(Costume::Popstar),
        (Character::Ashley, 2) => Some(Costume::Armor),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PartnerCostume {
    Normal,
    /// "Special 1".
    Popstar,
    /// "Special 2", the armor that blocks damage.
    Armor,
}

pub fn partner_costume(id: u8) -> Option<PartnerCostume> {
    match id {
        0 => Some(PartnerCostume::Normal),
        1 => Some(PartnerCostume::Popstar),
        2 => Some(PartnerCostume::Armor),
        _ => None,
    }
}

/// The extras bits (`flags_EXTRA`), most significant bit first. Names and
/// meanings: re4_tweaks `GameFlags.h` / `GameFlags.cpp` (zlib).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Unlock {
    /// Leon's "Special 1" costume and the Extras menu.
    SpecialCostume,
    ProfessionalDifficulty,
    /// Handcannon sold by the merchant.
    Handcannon,
    /// Chicago Typewriter sold by the merchant.
    ChicagoTypewriter,
    MercenariesAda,
    MercenariesHunk,
    MercenariesKrauser,
    MercenariesWesker,
    AssignmentAda,
    TheMercenaries,
    /// `EXT_ASHLEY_ARMOR`: no use found on UHD (the GameCube prototype used it
    /// for Assignment Ada ending movies).
    AshleyArmor,
    SeparateWays,
    /// Leon's "Special 2" gangster costume.
    MafiaCostume,
    /// P.R.L. 412 sold by the merchant.
    Prl412,
    /// Chicago Typewriter in Separate Ways.
    AdaChicagoTypewriter,
    AdasReport,
}

const UNLOCKS: [Unlock; 16] = [
    Unlock::SpecialCostume,
    Unlock::ProfessionalDifficulty,
    Unlock::Handcannon,
    Unlock::ChicagoTypewriter,
    Unlock::MercenariesAda,
    Unlock::MercenariesHunk,
    Unlock::MercenariesKrauser,
    Unlock::MercenariesWesker,
    Unlock::AssignmentAda,
    Unlock::TheMercenaries,
    Unlock::AshleyArmor,
    Unlock::SeparateWays,
    Unlock::MafiaCostume,
    Unlock::Prl412,
    Unlock::AdaChicagoTypewriter,
    Unlock::AdasReport,
];

pub fn unlocks(flags: u32) -> Vec<Unlock> {
    UNLOCKS
        .iter()
        .enumerate()
        .filter(|&(bit, _)| flags & (0x8000_0000 >> bit) != 0)
        .map(|(_, &unlock)| unlock)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MercenariesStage {
    Pueblo,
    Castle,
    Base,
    Waterworld,
}

pub const MERCENARIES_STAGES: [MercenariesStage; 4] = [
    MercenariesStage::Pueblo,
    MercenariesStage::Castle,
    MercenariesStage::Base,
    MercenariesStage::Waterworld,
];

/// In the engine's order (`MercSysWork::mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MercenariesCharacter {
    Leon,
    Ada,
    Krauser,
    Hunk,
    Wesker,
}

pub const MERCENARIES_CHARACTERS: [MercenariesCharacter; 5] = [
    MercenariesCharacter::Leon,
    MercenariesCharacter::Ada,
    MercenariesCharacter::Krauser,
    MercenariesCharacter::Hunk,
    MercenariesCharacter::Wesker,
];

/// The three best-clear-time records the profile keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ClearMode {
    /// Leon's story on Normal (Easy clears are not recorded).
    Normal,
    /// Leon's story on Professional.
    Professional,
    SeparateWays,
}

pub const CLEAR_MODES: [ClearMode; 3] = [
    ClearMode::Normal,
    ClearMode::Professional,
    ClearMode::SeparateWays,
];

/// The four Shooting Range games.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ShootingGame {
    A,
    B,
    C,
    D,
}

pub const SHOOTING_GAMES: [ShootingGame; 4] = [
    ShootingGame::A,
    ShootingGame::B,
    ShootingGame::C,
    ShootingGame::D,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Weapon,
    Ammo,
    Grenade,
    Recovery,
    /// Scopes, stocks and the silencer.
    WeaponPart,
    /// Sold to the merchant, including gems and gem sockets.
    Treasure,
    KeyItem,
    File,
    TreasureMap,
    AttacheCase,
    BottleCap,
    /// Pickups that only exist in The Mercenaries.
    Mercenaries,
}

/// Weapons whose inventory row packs tune-up levels and loaded rounds.
const TUNED_WEAPONS: [u16; 33] = [
    3, 16, 33, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 50, 52, 54, 55, 62, 64, 65,
    71, 81, 82, 83, 107, 108, 148, 153, 171,
];

pub fn is_weapon(id: u16) -> bool {
    TUNED_WEAPONS.contains(&id)
}

pub fn category(id: u16) -> Option<Category> {
    use Category::*;
    Some(match id {
        _ if is_weapon(id) => Weapon,
        13 | 23 | 53 | 56 | 109 => Weapon,
        0 | 4 | 7 | 17 | 24 | 26 | 32 | 70 | 106 | 114 | 160 => Ammo,
        1 | 2 | 14 => Grenade,
        5 | 6 | 8..=10 | 18..=22 | 25 | 28 | 149 | 151 | 168 => Recovery,
        34 | 63 | 66..=69 | 170 | 197 => WeaponPart,
        86..=104
        | 112
        | 113
        | 119
        | 137
        | 138
        | 143..=145
        | 147
        | 150
        | 152
        | 154..=159
        | 161
        | 184..=194
        | 198..=219 => Treasure,
        72..=80 | 172..=183 | 244..=253 | 262..=266 => File,
        84 | 85 | 169 | 267..=271 => TreasureMap,
        124..=127 => AttacheCase,
        220..=243 => BottleCap,
        115 | 117 => Mercenaries,
        11
        | 12
        | 15
        | 27
        | 29..=31
        | 49
        | 51
        | 57..=61
        | 105
        | 110
        | 111
        | 116
        | 118
        | 120..=123
        | 128..=136
        | 139..=142
        | 146
        | 162..=167
        | 195
        | 196
        | 254 => KeyItem,
        _ => return None,
    })
}

/// The four attache cases. The case grid is the largest case item the
/// character holds (`SubScreenRoomInit`), S when none is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CaseSize {
    S,
    M,
    L,
    Xl,
}

/// The widest case grid, in columns (XL).
pub const MAX_CASE_COLUMNS: u32 = 15;
/// The tallest case grid, in rows (L and XL).
pub const MAX_CASE_ROWS: u32 = 8;

impl CaseSize {
    /// The case item ids 0x7C-0x7F.
    pub fn from_item(id: u16) -> Option<CaseSize> {
        match id {
            124 => Some(CaseSize::S),
            125 => Some(CaseSize::M),
            126 => Some(CaseSize::L),
            127 => Some(CaseSize::Xl),
            _ => None,
        }
    }

    /// Columns and rows of the grid (`pzlPlayer::init`: S 10x6, M 11x7,
    /// L 12x8, XL 15x8; SirCabby's notes give the same).
    pub fn grid(self) -> (u32, u32) {
        match self {
            CaseSize::S => (10, 6),
            CaseSize::M => (11, 7),
            CaseSize::L => (12, 8),
            CaseSize::Xl => (MAX_CASE_COLUMNS, MAX_CASE_ROWS),
        }
    }
}

/// The piece an item takes in the case, unturned: (columns, rows). Every
/// piece is a rectangle. Values are the executable's piece table (64 ids) as
/// SirCabby/RE4OGCabbyCodes `src/items.h` lists it (GPL-3.0, facts only),
/// and match the GameCube `piece_info` table in adonis-singh/re4 on all 58
/// ids both have (facts only). Items with no piece (key items, treasures,
/// the "w/" weapon ids) never sit on the grid.
pub fn footprint(id: u16) -> Option<(u32, u32)> {
    Some(match id {
        8..=10 => (1, 1),
        1 | 2 | 5 | 6 | 12 | 14 | 18..=22 | 25 | 28 | 168 => (1, 2),
        56 | 149 => (1, 3),
        0 | 4 | 7 | 24 | 26 | 32 | 63 | 70 | 106 => (2, 1),
        34 | 67 | 170 => (2, 2),
        151 => (2, 6),
        66 | 68 | 69 | 197 => (3, 1),
        33 | 35 | 39 | 48 | 64 => (3, 2),
        17 | 114 => (4, 1),
        37 | 41 | 42 | 55 | 62 => (4, 2),
        3 | 45 | 54 => (5, 2),
        16 => (5, 3),
        71 => (6, 2),
        47 => (7, 2),
        52 | 65 | 82 | 83 => (7, 3),
        23 | 44 | 53 | 109 | 148 => (8, 2),
        46 => (9, 1),
        _ => return None,
    })
}

/// Steam achievement display names by API name `ACHIEVEMENT_<n>`, n = 1-12.
/// The Steam Community page gives names with unlock rates; Steam's
/// `GetGlobalAchievementPercentagesForApp` gives API names with the same
/// rates (all twelve distinct), which joins the two. The result is story
/// order.
pub const ACHIEVEMENTS: [&str; 12] = [
    "It Begins With a Ring",
    "Do Not Shoot the Water!",
    "A Rock and a Hard Place",
    "Secure the Ballistics",
    "A Bloodline Severed",
    "A Terrifying Assassin",
    "The Castellan Falls",
    "The Ties That Bind",
    "We're Going Home",
    "A Heart of Steel",
    "What Are They Worth?",
    "The S Stands for Stylish!!",
];

pub fn item_name(id: u16) -> Option<&'static str> {
    ITEM_NAMES
        .get(usize::from(id))
        .copied()
        .filter(|name| !name.is_empty())
}

/// Indexed by item id; empty where the id has no known in-game name.
const ITEM_NAMES: [&str; 272] = [
    "Magnum Ammo",
    "Hand Grenade",
    "Incendiary Grenade",
    "Matilda",
    "Handgun Ammo",
    "First Aid Spray",
    "Green Herb",
    "Rifle Ammo",
    "Chicken Egg",
    "Brown Chicken Egg",
    "Gold Chicken Egg",
    "Luis' Drug",
    "Plaga Sample",
    "Krauser's Knife",
    "Flash Grenade",
    "Salazar Family Insignia",
    "Bowgun",
    "Bowgun Bolts",
    "Green Herb (x2)",
    "Green Herb (x3)",
    "Mixed Herbs (G+R)",
    "Mixed Herbs (G+R+Y)",
    "Mixed Herbs (G+Y)",
    "Rocket Launcher (Special)",
    "Shotgun Shells",
    "Red Herb",
    "Handcannon Ammo",
    "Hourglass w/ Gold Decor (Key Item)",
    "Yellow Herb",
    "Stone Tablet",
    "Lion Ornament",
    "Goat Ornament",
    "TMP Ammo",
    "Punisher",
    "Scope (P.R.L. 412)",
    "Handgun",
    "Handgun w/ Silencer",
    "Red9",
    "Red9 w/ Stock",
    "Blacktail",
    "",
    "Broken Butterfly",
    "Killer7",
    "",
    "Shotgun",
    "Striker",
    "Rifle",
    "Rifle (Semi-Auto)",
    "TMP",
    "Activation Key (Blue)",
    "TMP w/ Stock",
    "Activation Key (Red)",
    "Chicago Typewriter",
    "Rocket Launcher",
    "Mine Thrower",
    "Handcannon",
    "Combat Knife",
    "Serpent Ornament",
    "Moonstone (Right Half)",
    "Insignia Key",
    "Round Insignia",
    "False Eye",
    "Custom TMP",
    "Silencer (Handgun)",
    "Punisher",
    "P.R.L. 412",
    "Stock (Red9)",
    "Stock (TMP)",
    "Scope (Rifle)",
    "Scope (Semi-Auto Rifle)",
    "Mine-Darts",
    "Shotgun (Ada)",
    "Capture Luis Sera",
    "Target Practice",
    "Luis' Memo",
    "Castellan Memo",
    "Female Intruder",
    "Butler's Memo",
    "Sample Retrieved",
    "Ritual Preparation",
    "Luis' Memo 2",
    "Rifle (Semi-Auto) w/ Infrared Scope",
    "Krauser's Bow",
    "Chicago Typewriter (Ada)",
    "Treasure Map (Castle)",
    "Treasure Map (Island)",
    "Velvet Blue",
    "Spinel",
    "Pearl Pendant",
    "Brass Pocket Watch",
    "Elegant Headdress",
    "Antique Pipe",
    "Gold Bangle w/ Pearls",
    "Amber Ring",
    "Beerstein",
    "Green Catseye",
    "Red Catseye",
    "Yellow Catseye",
    "Beerstein w/ (G)",
    "Beerstein w/ (R)",
    "Beerstein w/ (Y)",
    "Beerstein w/ (G,R)",
    "Beerstein w/ (G,Y)",
    "Beerstein w/ (R,Y)",
    "Beerstein w/ (G,R,Y)",
    "Moonstone (Left Half)",
    "Chicago Typewriter Ammo",
    "Rifle w/ Scope",
    "Rifle (Semi-Auto) w/ Scope",
    "Infinite Launcher",
    "King's Grail",
    "Queen's Grail",
    "Staff of Royalty",
    "Gold Bars",
    "Arrows",
    "Bonus Time",
    "Emergency Lock Card Key",
    "Bonus Points",
    "Green Catseye (Key Item)",
    "Ruby",
    "Treasure Box S",
    "Treasure Box L",
    "Blue Moonstone",
    "Key to the Mine",
    "Attache Case S",
    "Attache Case M",
    "Attache Case L",
    "Attache Case XL",
    "Golden Sword",
    "Iron Key",
    "Stone of Sacrifice",
    "Storage Room Card Key",
    "Freezer Card Key",
    "Piece of the Holy Beast, Panther",
    "Piece of the Holy Beast, Serpent",
    "Piece of the Holy Beast, Eagle",
    "Jet-ski Key",
    "Dirty Pearl Pendant",
    "Dirty Brass Pocket Watch",
    "Old Key",
    "Camp Key",
    "Dynamite",
    "Lift Activation Key",
    "Gold Bangle",
    "Elegant Perfume Bottle",
    "Mirror w/ Pearls & Rubies",
    "Waste Disposal Card Key",
    "Elegant Chessboard",
    "Riot Gun",
    "Black Bass",
    "Hourglass w/ Gold Decor",
    "Black Bass (L)",
    "Illuminados Pendant",
    "Rifle w/ Infrared Scope",
    "Crown",
    "Crown Jewel",
    "Royal Insignia",
    "Crown with Jewels",
    "Crown with an Insignia",
    "Salazar Family Crown",
    "Rifle Ammo (Infrared)",
    "Emerald",
    "Bottle Caps",
    "Gallery Key",
    "Emblem (Right Half)",
    "Emblem (Left Half)",
    "Hexagonal Emblem",
    "Castle Gate Key",
    "Mixed Herbs (R+Y)",
    "Treasure Map (Village)",
    "Scope (Mine Thrower)",
    "Mine Thrower w/ Scope",
    "Playing Manual 1",
    "Info on Ashley",
    "Playing Manual 2",
    "Alert Order",
    "About the Blue Medallions",
    "Chief's Note",
    "Closure of the Church",
    "Anonymous Letter",
    "Playing Manual 3",
    "Sera and the 3rd Party",
    "Two Routes",
    "Village's Last Defense",
    "Butterfly Lamp",
    "Green Eye",
    "Red Eye",
    "Blue Eye",
    "Butterfly Lamp w/ (G)",
    "Butterfly Lamp w/ (R)",
    "Butterfly Lamp w/ (B)",
    "Butterfly Lamp w/ (G,R)",
    "Butterfly Lamp w/ (G,B)",
    "Butterfly Lamp w/ (R,B)",
    "Butterfly Lamp w/ (R,G,B)",
    "Prison Key",
    "Platinum Sword",
    "Infrared Scope",
    "Elegant Mask",
    "Green Gem",
    "Red Gem",
    "Purple Gem",
    "Elegant Mask w/ (G)",
    "Elegant Mask w/ (R)",
    "Elegant Mask w/ (P)",
    "Elegant Mask w/ (G,R)",
    "Elegant Mask w/ (G,P)",
    "Elegant Mask w/ (R,P)",
    "Elegant Mask w/ (R,G,P)",
    "Golden Lynx",
    "Green Stone of Judgement",
    "Red Stone of Faith",
    "Blue Stone of Treason",
    "Golden Lynx w/ (G)",
    "Golden Lynx w/ (R)",
    "Golden Lynx w/ (B)",
    "Golden Lynx w/ (G,R)",
    "Golden Lynx w/ (G,B)",
    "Golden Lynx w/ (R,B)",
    "Golden Lynx w/ (R,G,B)",
    "Bottle Cap: Leon w/ Rocket Launcher",
    "Bottle Cap: Leon w/ Shotgun",
    "Bottle Cap: Leon w/ Handgun",
    "Bottle Cap: Ashley Graham",
    "Bottle Cap: Luis Sera",
    "Bottle Cap: Don Jose",
    "Bottle Cap: Don Diego",
    "Bottle Cap: Don Esteban",
    "Bottle Cap: Don Manuel",
    "Bottle Cap: Dr. Salvador",
    "Bottle Cap: Merchant",
    "Bottle Cap: Zealot w/ Scythe",
    "Bottle Cap: Zealot w/ Shield",
    "Bottle Cap: Zealot w/ Bowgun",
    "Bottle Cap: Leader Zealot",
    "Bottle Cap: Soldier w/ Dynamite",
    "Bottle Cap: Soldier w/ Stun-rod",
    "Bottle Cap: Soldier w/ Hammer",
    "Bottle Cap: Isabel",
    "Bottle Cap: Maria",
    "Bottle Cap: Ada Wong",
    "Bottle Cap: Bella Sisters",
    "Bottle Cap: Don Pedro",
    "Bottle Cap: J.J.",
    "Letter from Ada",
    "Luis' Memo 3",
    "Paper Airplane",
    "Our Plan",
    "Luis' Memo 4",
    "Krauser's Note",
    "Luis' Memo 5",
    "Our Mission",
    "",
    "",
    "Tactical Vest",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "Mission Directives 1",
    "Mission Directives 2",
    "Mission Directives 3",
    "Mission Directives 4",
    "Mission Directives 5",
    "Treasure Map (Mission 1)",
    "Treasure Map (Mission 2)",
    "Treasure Map (Mission 3)",
    "Treasure Map (Mission 4)",
    "Treasure Map (Mission 5)",
];

pub fn room_name(id: u16) -> Option<&'static str> {
    ROOM_NAMES
        .binary_search_by_key(&id, |&(room, _)| room)
        .ok()
        .and_then(|index| ROOM_NAMES.get(index))
        .map(|&(_, name)| name)
}

/// `0x100 * stage + room`, sorted. Stage 1 village, 2 castle, 3 island,
/// 4 extra modes, 5 Separate Ways.
const ROOM_NAMES: [(u16, &str); 149] = [
    (0x100, "Woods"),
    (0x101, "Village"),
    (0x102, "Underpass"),
    (0x103, "Farm"),
    (0x104, "Quarry"),
    (0x105, "Chief's House"),
    (0x106, "Old House"),
    (0x107, "Valley"),
    (0x108, "Graveyard"),
    (0x109, "Checkpoint"),
    (0x10a, "Swamp"),
    (0x10b, "Lake"),
    (0x10c, "Waterfall"),
    (0x10d, "Merchant's Cave"),
    (0x10e, "Canal"),
    (0x10f, "Gondola"),
    (0x111, "Village (Night)"),
    (0x112, "Underpass (Night)"),
    (0x113, "Farm (Night)"),
    (0x117, "Church"),
    (0x118, "Graveyard (Night)"),
    (0x119, "Checkpoint (Night)"),
    (0x11a, "Swamp (Night)"),
    (0x11b, "Lake (Night)"),
    (0x11c, "Cabin"),
    (0x11d, "Split Road"),
    (0x11e, "Split Road (El Gigante)"),
    (0x11f, "Barn (Mendez)"),
    (0x120, "Opening"),
    (0x200, "Road to the Castle"),
    (0x201, "Castle Entrance"),
    (0x202, "Catapult Road"),
    (0x203, "Castle Gate"),
    (0x204, "Main Corridor"),
    (0x205, "Sewers"),
    (0x206, "Audience Hall"),
    (0x207, "Barracks"),
    (0x208, "Water Hall"),
    (0x209, "Reception Room"),
    (0x20a, "Hallway"),
    (0x20b, "Hedge Maze"),
    (0x20c, "Gallery"),
    (0x20d, "Butler's Quarters"),
    (0x20e, "Spare Room"),
    (0x20f, "Second Gallery"),
    (0x210, "Lava Room"),
    (0x211, "Main Hall"),
    (0x212, "Armory"),
    (0x213, "Novistador Nest"),
    (0x214, "Clock Tower (Outside)"),
    (0x215, "False Bottom Room"),
    (0x216, "Armor Room"),
    (0x217, "Clock Tower"),
    (0x218, "Garrador Room"),
    (0x219, "Trolley Room"),
    (0x21a, "Dungeon"),
    (0x21b, "Mine Cart Ride"),
    (0x21d, "Novistador Ravine"),
    (0x220, "Merchant Area"),
    (0x221, "Verdugo"),
    (0x222, "Dragon Room"),
    (0x223, "Mine Shaft"),
    (0x224, "El Gigante Furnace"),
    (0x225, "Dungeon Entrance"),
    (0x226, "Salazar Statue Room"),
    (0x227, "Tower"),
    (0x228, "Salazar"),
    (0x229, "Spike Pit"),
    (0x22a, "Tower Exterior"),
    (0x22b, "Castle Exit"),
    (0x22c, "Shooting Range"),
    (0x300, "Island"),
    (0x301, "Island Upper Level"),
    (0x303, "Kitchen"),
    (0x304, "Cellar"),
    (0x305, "Locker Room"),
    (0x306, "Main Hall"),
    (0x307, "Operating Room"),
    (0x308, "Freezer"),
    (0x309, "Lab Office"),
    (0x30a, "Communications Tower"),
    (0x30b, "Waste Disposal"),
    (0x30c, "Ashley's Cell"),
    (0x30d, "Employee Area"),
    (0x30e, "Reading Room"),
    (0x30f, "Truck Room"),
    (0x310, "Waste Disposal (Lower)"),
    (0x311, "Cooling System"),
    (0x312, "Merchant Room"),
    (0x315, "After the Truck"),
    (0x316, "Chapel"),
    (0x317, "Krauser Knife Fight"),
    (0x318, "Laser Room"),
    (0x31a, "Cave Entrance"),
    (0x31b, "U-3"),
    (0x31c, "Krauser"),
    (0x31d, "Passage"),
    (0x320, "Military Complex"),
    (0x321, "Mike's Helicopter"),
    (0x325, "Ada Cutscene"),
    (0x326, "Prison"),
    (0x327, "Courtyard"),
    (0x329, "Ashley's Parasite Removal"),
    (0x330, "Leon's Parasite Removal"),
    (0x331, "Final Merchant"),
    (0x332, "Saddler"),
    (0x333, "Jet Ski Escape"),
    (0x400, "The Mercenaries: Pueblo"),
    (0x402, "The Mercenaries: Castle"),
    (0x403, "The Mercenaries: Base"),
    (0x404, "The Mercenaries: Waterworld"),
    (0x405, "Assignment Ada"),
    (0x406, "Assignment Ada"),
    (0x40a, "Assignment Ada"),
    (0x40b, "Assignment Ada"),
    (0x40c, "Assignment Ada"),
    (0x40d, "Assignment Ada"),
    (0x40e, "Assignment Ada"),
    (0x40f, "Assignment Ada"),
    (0x410, "Assignment Ada"),
    (0x411, "Assignment Ada"),
    (0x500, "Separate Ways: Village"),
    (0x501, "Separate Ways: Underpass"),
    (0x502, "Separate Ways: Church"),
    (0x503, "Separate Ways: Inside the Church"),
    (0x504, "Separate Ways: Village After the Bell"),
    (0x505, "Separate Ways: Farm"),
    (0x506, "Separate Ways: Chief's House"),
    (0x507, "Separate Ways: Old House"),
    (0x508, "Separate Ways: Gondola"),
    (0x509, "Separate Ways: Cabin"),
    (0x50a, "Separate Ways: Split Road"),
    (0x50b, "Separate Ways: Barn"),
    (0x50c, "Separate Ways: Castle Main Hall"),
    (0x50d, "Separate Ways: Castle Hallway"),
    (0x50e, "Separate Ways: Hedge Maze"),
    (0x50f, "Separate Ways: Gallery"),
    (0x510, "Separate Ways: Second Gallery"),
    (0x511, "Separate Ways: Communications Tower"),
    (0x512, "Separate Ways: Truck Route"),
    (0x513, "Separate Ways: Boat"),
    (0x515, "Separate Ways: Truck Crash"),
    (0x516, "Separate Ways: Island Chapel"),
    (0x517, "Separate Ways: Krauser Knife Fight"),
    (0x518, "Separate Ways: Military Complex"),
    (0x519, "Separate Ways: Mike's Helicopter"),
    (0x51b, "Separate Ways: Prison"),
    (0x51c, "Separate Ways: Courtyard"),
    (0x51e, "Separate Ways: Saddler"),
];
