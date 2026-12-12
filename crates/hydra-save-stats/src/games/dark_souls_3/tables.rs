//! Names for the ids the save stores. Event flag ids come from the flag lists in
//! The-Grand-Archives/Dark-Souls-III-CT-TGA and darthdemono/sl2-analyzer `db_ds3`
//! (Apache-2.0), which agree; class base stats from the Fextralife wiki.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Knight,
    Mercenary,
    Warrior,
    Herald,
    Thief,
    Assassin,
    Sorcerer,
    Pyromancer,
    Cleric,
    Deprived,
}

/// In the save's order, with each class's starting level and attributes in storage order
/// (Vigor, Attunement, Endurance, Strength, Dexterity, Intelligence, Faith, Luck, Vitality).
pub const CLASSES: [(Class, u32, [u32; 9]); 10] = [
    (Class::Knight, 9, [12, 10, 11, 13, 12, 9, 9, 7, 15]),
    (Class::Mercenary, 8, [11, 12, 11, 10, 16, 10, 8, 9, 10]),
    (Class::Warrior, 7, [14, 6, 12, 16, 9, 8, 9, 11, 11]),
    (Class::Herald, 9, [12, 10, 9, 12, 11, 8, 13, 11, 12]),
    (Class::Thief, 5, [10, 11, 10, 9, 13, 10, 8, 14, 9]),
    (Class::Assassin, 10, [10, 14, 11, 10, 14, 11, 9, 10, 10]),
    (Class::Sorcerer, 6, [9, 16, 9, 7, 12, 16, 7, 12, 7]),
    (Class::Pyromancer, 8, [11, 12, 10, 12, 9, 14, 14, 7, 8]),
    (Class::Cleric, 7, [10, 14, 9, 12, 8, 7, 16, 13, 7]),
    (Class::Deprived, 1, [10, 10, 10, 10, 10, 10, 10, 10, 10]),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Gift {
    None,
    LifeRing,
    DivineBlessing,
    HiddenBlessing,
    BlackFirebomb,
    FireGem,
    SovereignlessSouvenir,
    RustedCoin,
    CrackedRedEyeOrb,
    YoungWhiteBranch,
}

/// The character creation order.
pub const GIFTS: [Gift; 10] = [
    Gift::None,
    Gift::LifeRing,
    Gift::DivineBlessing,
    Gift::HiddenBlessing,
    Gift::BlackFirebomb,
    Gift::FireGem,
    Gift::SovereignlessSouvenir,
    Gift::RustedCoin,
    Gift::CrackedRedEyeOrb,
    Gift::YoungWhiteBranch,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Covenant {
    BladeOfTheDarkmoon,
    WatchdogsOfFarron,
    AldrichFaithful,
    WarriorOfSunlight,
    MoundMakers,
    WayOfBlue,
    BlueSentinels,
    RosariasFingers,
    SpearsOfTheChurch,
}

/// Covenant item id (an accessory, the low 28 bits of the equip slot) and the event
/// flag set when its emblem was first picked up (sl2-analyzer `covenants.json`).
pub const COVENANTS: [(Covenant, u32, u32); 9] = [
    (Covenant::BladeOfTheDarkmoon, 10000, 6750),
    (Covenant::WatchdogsOfFarron, 10020, 6720),
    (Covenant::AldrichFaithful, 10030, 6730),
    (Covenant::WarriorOfSunlight, 10040, 6700),
    (Covenant::MoundMakers, 10050, 6710),
    (Covenant::WayOfBlue, 10060, 6770),
    (Covenant::BlueSentinels, 10070, 6740),
    (Covenant::RosariasFingers, 10080, 6760),
    (Covenant::SpearsOfTheChurch, 10090, 6830),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Dlc {
    AshesOfAriandel,
    TheRingedCity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Boss {
    IudexGundyr,
    VordtOfTheBorealValley,
    CurseRottedGreatwood,
    CrystalSage,
    DeaconsOfTheDeep,
    AbyssWatchers,
    HighLordWolnir,
    OldDemonKing,
    PontiffSulyvahn,
    AldrichDevourerOfGods,
    YhormTheGiant,
    DancerOfTheBorealValley,
    OceirosTheConsumedKing,
    ChampionGundyr,
    AncientWyvern,
    NamelessKing,
    DragonslayerArmour,
    LothricYoungerPrince,
    SoulOfCinder,
    ChampionsGravetender,
    SisterFriede,
    DemonPrince,
    HalflightSpearOfTheChurch,
    DarkeaterMidir,
    SlaveKnightGael,
}

pub struct BossInfo {
    pub boss: Boss,
    /// Per-journey "defeated" flag in the boss's map; cleared by a new journey.
    pub defeated: u32,
    /// Common "victory" flag that survives a new journey.
    pub victory: u32,
    pub required: bool,
    pub dlc: Option<Dlc>,
}

const fn boss(
    boss: Boss,
    defeated: u32,
    victory: u32,
    required: bool,
    dlc: Option<Dlc>,
) -> BossInfo {
    BossInfo {
        boss,
        defeated,
        victory,
        required,
        dlc,
    }
}

/// The 19 bosses of the base game and the 6 of the two DLCs, in the usual route order.
pub const BOSSES: [BossInfo; 25] = [
    boss(Boss::IudexGundyr, 14000800, 6319, true, None),
    boss(Boss::VordtOfTheBorealValley, 13000800, 6301, true, None),
    boss(Boss::CurseRottedGreatwood, 13100800, 6303, false, None),
    boss(Boss::CrystalSage, 13300850, 6306, true, None),
    boss(Boss::DeaconsOfTheDeep, 13500800, 6311, true, None),
    boss(Boss::AbyssWatchers, 13300800, 6307, true, None),
    boss(Boss::HighLordWolnir, 13800800, 6315, true, None),
    boss(Boss::OldDemonKing, 13800830, 6317, false, None),
    boss(Boss::PontiffSulyvahn, 13700850, 6313, true, None),
    boss(Boss::AldrichDevourerOfGods, 13700800, 6314, true, None),
    boss(Boss::YhormTheGiant, 13900800, 6318, true, None),
    boss(Boss::DancerOfTheBorealValley, 13000890, 6300, true, None),
    boss(Boss::OceirosTheConsumedKing, 13000830, 6302, false, None),
    boss(Boss::ChampionGundyr, 14000830, 6320, false, None),
    boss(Boss::AncientWyvern, 13200800, 6305, false, None),
    boss(Boss::NamelessKing, 13200850, 6304, false, None),
    boss(Boss::DragonslayerArmour, 13010800, 6308, true, None),
    boss(Boss::LothricYoungerPrince, 13410830, 6309, true, None),
    boss(Boss::SoulOfCinder, 14100800, 6321, true, None),
    boss(
        Boss::ChampionsGravetender,
        14500860,
        6323,
        false,
        Some(Dlc::AshesOfAriandel),
    ),
    boss(
        Boss::SisterFriede,
        14500800,
        6322,
        true,
        Some(Dlc::AshesOfAriandel),
    ),
    boss(
        Boss::DemonPrince,
        15000800,
        6324,
        true,
        Some(Dlc::TheRingedCity),
    ),
    boss(
        Boss::HalflightSpearOfTheChurch,
        15100800,
        6325,
        true,
        Some(Dlc::TheRingedCity),
    ),
    boss(
        Boss::DarkeaterMidir,
        15100850,
        6326,
        false,
        Some(Dlc::TheRingedCity),
    ),
    boss(
        Boss::SlaveKnightGael,
        15110800,
        6327,
        true,
        Some(Dlc::TheRingedCity),
    ),
];

/// The four Lords of Cinder and the flag set when their cinders sit on the Firelink throne.
pub const LORDS_OF_CINDER: [(Boss, u32); 4] = [
    (Boss::AbyssWatchers, 14000125),
    (Boss::AldrichDevourerOfGods, 14000123),
    (Boss::YhormTheGiant, 14000127),
    (Boss::LothricYoungerPrince, 14000121),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    LinkTheFirstFlame,
    UsurpationOfFire,
    EndOfFire,
    EndOfFireFireKeeperSlain,
}

/// One byte of ending flags (sl2-analyzer `endings.json`): three pinned by playing one save to
/// each ending, Usurpation of Fire by elimination.
pub const ENDINGS: [(Ending, u32); 4] = [
    (Ending::LinkTheFirstFlame, 9920),
    (Ending::UsurpationOfFire, 9921),
    (Ending::EndOfFire, 9922),
    (Ending::EndOfFireFireKeeperSlain, 9923),
];

/// Flags the game sets on a character once the DLC is installed.
pub const DLC_OWNED: [(Dlc, u32); 2] = [(Dlc::AshesOfAriandel, 6951), (Dlc::TheRingedCity, 6952)];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Area {
    HighWallOfLothric,
    LothricCastle,
    UndeadSettlement,
    ArchdragonPeak,
    RoadOfSacrifices,
    GrandArchives,
    CathedralOfTheDeep,
    IrithyllOfTheBorealValley,
    CatacombsOfCarthus,
    IrithyllDungeon,
    CemeteryOfAsh,
    KilnOfTheFirstFlame,
    PaintedWorldOfAriandel,
    DregHeap,
    RingedCity,
    FilianoresRest,
}

/// Map `mAA_BB` of each area, its event flag category inside a flag group (0 is the group's
/// global category, then one per map in the game's world block order; m30_00 is 2) and the
/// DLC it belongs to.
pub const AREAS: [(Area, u32, u32, usize, Option<Dlc>); 16] = [
    (Area::HighWallOfLothric, 30, 0, 2, None),
    (Area::LothricCastle, 30, 1, 3, None),
    (Area::UndeadSettlement, 31, 0, 4, None),
    (Area::ArchdragonPeak, 32, 0, 6, None),
    (Area::RoadOfSacrifices, 33, 0, 8, None),
    (Area::GrandArchives, 34, 1, 10, None),
    (Area::CathedralOfTheDeep, 35, 0, 11, None),
    (Area::IrithyllOfTheBorealValley, 37, 0, 14, None),
    (Area::CatacombsOfCarthus, 38, 0, 15, None),
    (Area::IrithyllDungeon, 39, 0, 16, None),
    (Area::CemeteryOfAsh, 40, 0, 17, None),
    (Area::KilnOfTheFirstFlame, 41, 0, 18, None),
    (
        Area::PaintedWorldOfAriandel,
        45,
        0,
        19,
        Some(Dlc::AshesOfAriandel),
    ),
    (Area::DregHeap, 50, 0, 22, Some(Dlc::TheRingedCity)),
    (Area::RingedCity, 51, 0, 23, Some(Dlc::TheRingedCity)),
    (Area::FilianoresRest, 51, 1, 24, Some(Dlc::TheRingedCity)),
];

/// Every bonfire: its "lit" flag (77: SoulSplitter's list as sl2-analyzer ships it, matching
/// The Grand Archives table), its map entity id (what the save stores as the respawn point,
/// from The Grand Archives "Last Bonfire" list) and its name.
pub const BONFIRES: [(u32, u32, &str); 77] = [
    (14000000, 4002950, "Firelink Shrine"),
    (14000001, 4002951, "Cemetery of Ash"),
    (14000002, 4002952, "Iudex Gundyr"),
    (14000003, 4002953, "Untended Graves"),
    (14000004, 4002954, "Champion Gundyr"),
    (13000009, 3002950, "High Wall of Lothric"),
    (13000005, 3002955, "Tower on the Wall"),
    (13000002, 3002952, "Vordt of the Boreal Valley"),
    (13000004, 3002954, "Dancer of the Boreal Valley"),
    (13000001, 3002951, "Oceiros, the Consumed King"),
    (13100004, 3102954, "Foot of the High Wall"),
    (13100000, 3102950, "Undead Settlement"),
    (13100003, 3102953, "Dilapidated Bridge"),
    (13100002, 3102952, "Cliff Underside"),
    (13100001, 3102951, "Pit of Hollows"),
    (13300006, 3302956, "Road of Sacrifices"),
    (13300000, 3302950, "Halfway Fortress"),
    (13300007, 3302957, "Crucifixion Woods"),
    (13300002, 3302952, "Crystal Sage"),
    (13300003, 3302953, "Farron Keep"),
    (13300004, 3302954, "Keep Ruins"),
    (13300008, 3302958, "Farron Keep Perimeter"),
    (13300005, 3302955, "Old Wolf of Farron"),
    (13300001, 3302951, "Abyss Watchers"),
    (13500003, 3502953, "Cathedral of the Deep"),
    (13500000, 3502950, "Cleansing Chapel"),
    (13500002, 3502952, "Rosaria's Bed Chamber"),
    (13500001, 3502951, "Deacons of the Deep"),
    (13800006, 3802956, "Catacombs of Carthus"),
    (13800000, 3802950, "High Lord Wolnir"),
    (13800001, 3802951, "Abandoned Tomb"),
    (13800002, 3802952, "Old King's Antechamber"),
    (13800003, 3802953, "Demon Ruins"),
    (13800004, 3802954, "Old Demon King"),
    (13700007, 3702957, "Irithyll of the Boreal Valley"),
    (13700004, 3702954, "Central Irithyll"),
    (13700000, 3702950, "Church of Yorshka"),
    (13700005, 3702955, "Distant Manor"),
    (13700001, 3702951, "Pontiff Sulyvahn"),
    (13700006, 3702956, "Water Reserve"),
    (13700003, 3702953, "Anor Londo"),
    (13700008, 3702958, "Prison Tower"),
    (13700002, 3702952, "Aldrich, Devourer of Gods"),
    (13900000, 3902950, "Irithyll Dungeon"),
    (13900002, 3902952, "Profaned Capital"),
    (13900001, 3902951, "Yhorm the Giant"),
    (13010000, 3012950, "Lothric Castle"),
    (13010002, 3012952, "Dragon Barracks"),
    (13010001, 3012951, "Dragonslayer Armour"),
    (13410001, 3412951, "Grand Archives"),
    (13410000, 3412950, "Twin Princes"),
    (13200000, 3202950, "Archdragon Peak"),
    (13200003, 3202953, "Dragon-Kin Mausoleum"),
    (13200002, 3202952, "Great Belfry"),
    (13200001, 3202951, "Nameless King"),
    (14100000, 4102950, "Flameless Shrine"),
    (14100001, 4102951, "Kiln of the First Flame"),
    (14500001, 4502951, "Snowfield"),
    (14500002, 4502952, "Rope Bridge Cave"),
    (14500003, 4502953, "Corvian Settlement"),
    (14500004, 4502954, "Snowy Mountain Pass"),
    (14500005, 4502955, "Ariandel Chapel"),
    (14500000, 4502950, "Sister Friede"),
    (14500007, 4502957, "Depths of the Painting"),
    (14500006, 4502956, "Champion's Gravetender"),
    (15000001, 5002951, "The Dreg Heap"),
    (15000002, 5002952, "Earthen Peak Ruins"),
    (15000003, 5002953, "Within the Earthen Peak Ruins"),
    (15000000, 5002950, "The Demon Prince"),
    (15100002, 5102952, "Mausoleum Lookout"),
    (15100003, 5102953, "Ringed Inner Wall"),
    (15100004, 5102954, "Ringed City Streets"),
    (15100005, 5102955, "Shared Grave"),
    (15100000, 5102950, "Church of Filianore"),
    (15100001, 5102951, "Darkeater Midir"),
    (15110001, 5112951, "Filianore's Rest"),
    (15110000, 5112950, "Slave Knight Gael"),
];

/// The respawn point of a new character until it rests at its first bonfire (The Grand
/// Archives "Last Bonfire" list).
pub const ASHEN_GRAVE: (u32, &str) = (4002950 + 9, "Ashen Grave");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Infusion {
    Heavy,
    Sharp,
    Refined,
    Simple,
    Crystal,
    Fire,
    Chaos,
    Lightning,
    Deep,
    Dark,
    Poison,
    Blood,
    Raw,
    Blessed,
    Hollow,
}

/// A weapon id is its base id plus 100 per infusion step plus its reinforcement level; the
/// order matches the weapon list sl2-analyzer ships (`db_weapons.json`, Apache-2.0).
pub const INFUSIONS: [Infusion; 15] = [
    Infusion::Heavy,
    Infusion::Sharp,
    Infusion::Refined,
    Infusion::Simple,
    Infusion::Crystal,
    Infusion::Fire,
    Infusion::Chaos,
    Infusion::Lightning,
    Infusion::Deep,
    Infusion::Dark,
    Infusion::Poison,
    Infusion::Blood,
    Infusion::Raw,
    Infusion::Blessed,
    Infusion::Hollow,
];

/// Covenants whose rank rewards sl2-analyzer pinned (`covenants.json`): the rank 1 reward flag
/// is the join flag + 1 and the rank 2 reward flag the join flag + 2.
pub const COVENANT_RANK_REWARDS: [Covenant; 5] = [
    Covenant::WarriorOfSunlight,
    Covenant::MoundMakers,
    Covenant::WatchdogsOfFarron,
    Covenant::AldrichFaithful,
    Covenant::RosariasFingers,
];
