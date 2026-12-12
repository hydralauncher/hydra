//! Enums and id tables for Dark Souls: Remastered. Item names live in `items.rs`.
//!
//! Sources (facts only, no code copied):
//! - Classes, gifts, physiques, covenants: tarvitz/dsfp `character.bt` (MIT) and the
//!   JohrnaJohrna/RemasterCETable covenant list; class base stats from the Fextralife
//!   "Classes" page (the level gaps match darthdemono/sl2-analyzer `sl2/ds1.py`, Apache-2.0).
//! - Progress and NPC flags, bonfire names: darthdemono/sl2-analyzer
//!   `games/fromsoftware/db_ds1/{known_flags,world_events,bonfires}.json` (Apache-2.0), as
//!   `(offset, mask)` pairs turned into flag ids with the arithmetic in `mod.rs`.
//! - Boss defeat flags: FrankvdStam/SoulSplitter `SoulMemory/DarkSouls1/Boss.cs` (GPL-3.0,
//!   ids only); twelve of them match sl2-analyzer `boss_flags.json`.
//! - Gestures: see `GESTURES`.
//! - Map ids and area names: Grimrukh/soulstruct `darksouls1ptde/maps/constants.py`.
//! - Infusion digit of weapon ids: SoulSplitter `ItemInfusion`; sl2-analyzer
//!   `MeleeWeapons.json` lists the same order.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Gender {
    Female,
    Male,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Warrior,
    Knight,
    Wanderer,
    Thief,
    Bandit,
    Hunter,
    Sorcerer,
    Pyromancer,
    Cleric,
    Deprived,
}

pub const CLASSES: [Class; 10] = [
    Class::Warrior,
    Class::Knight,
    Class::Wanderer,
    Class::Thief,
    Class::Bandit,
    Class::Hunter,
    Class::Sorcerer,
    Class::Pyromancer,
    Class::Cleric,
    Class::Deprived,
];

impl Class {
    /// Starting level and the sum of the eight starting attributes. Soul level is always
    /// `sum of attributes - (base sum - base level)`, so the gap is fixed per class.
    pub const fn base(self) -> (u32, u32) {
        match self {
            Class::Warrior => (4, 86),
            Class::Knight => (5, 86),
            Class::Wanderer => (3, 86),
            Class::Thief => (5, 86),
            Class::Bandit => (4, 86),
            Class::Hunter => (4, 86),
            Class::Sorcerer => (3, 82),
            Class::Pyromancer => (1, 84),
            Class::Cleric => (2, 84),
            Class::Deprived => (6, 88),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Physique {
    Average,
    Slim,
    VerySlim,
    Large,
    VeryLarge,
    LargeUpperBody,
    LargeLowerBody,
    TopHeavy,
    TinyHead,
}

pub const PHYSIQUES: [Physique; 9] = [
    Physique::Average,
    Physique::Slim,
    Physique::VerySlim,
    Physique::Large,
    Physique::VeryLarge,
    Physique::LargeUpperBody,
    Physique::LargeLowerBody,
    Physique::TopHeavy,
    Physique::TinyHead,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Gift {
    None,
    GoddesssBlessing,
    BlackFirebomb,
    TwinHumanities,
    Binoculars,
    Pendant,
    MasterKey,
    TinyBeingsRing,
    OldWitchsRing,
}

pub const GIFTS: [Gift; 9] = [
    Gift::None,
    Gift::GoddesssBlessing,
    Gift::BlackFirebomb,
    Gift::TwinHumanities,
    Gift::Binoculars,
    Gift::Pendant,
    Gift::MasterKey,
    Gift::TinyBeingsRing,
    Gift::OldWitchsRing,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Covenant {
    None,
    WayOfWhite,
    PrincesssGuard,
    WarriorOfSunlight,
    Darkwraith,
    PathOfTheDragon,
    GravelordServant,
    ForestHunter,
    DarkmoonBlade,
    ChaosServant,
}

pub const COVENANTS: [Covenant; 10] = [
    Covenant::None,
    Covenant::WayOfWhite,
    Covenant::PrincesssGuard,
    Covenant::WarriorOfSunlight,
    Covenant::Darkwraith,
    Covenant::PathOfTheDragon,
    Covenant::GravelordServant,
    Covenant::ForestHunter,
    Covenant::DarkmoonBlade,
    Covenant::ChaosServant,
];

/// The map an `mAA_BB` id belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Area {
    Depths,
    UndeadBurgParish,
    FirelinkShrine,
    PaintedWorldOfAriamis,
    DarkrootGardenBasin,
    OolacileChasmOfTheAbyss,
    Catacombs,
    TombOfTheGiants,
    GreatHollowAshLake,
    BlighttownQuelaagsDomain,
    DemonRuinsLostIzalith,
    SensFortress,
    AnorLondo,
    NewLondoRuins,
    DukesArchives,
    KilnOfTheFirstFlame,
    NorthernUndeadAsylum,
}

/// Number of `Area` variants.
pub const AREA_COUNT: u32 = 17;

pub fn area(map: u32, block: u32) -> Option<Area> {
    Some(match (map, block) {
        (10, 0) => Area::Depths,
        (10, 1) => Area::UndeadBurgParish,
        (10, 2) => Area::FirelinkShrine,
        (11, 0) => Area::PaintedWorldOfAriamis,
        (12, 0) => Area::DarkrootGardenBasin,
        (12, 1) => Area::OolacileChasmOfTheAbyss,
        (13, 0) => Area::Catacombs,
        (13, 1) => Area::TombOfTheGiants,
        (13, 2) => Area::GreatHollowAshLake,
        (14, 0) => Area::BlighttownQuelaagsDomain,
        (14, 1) => Area::DemonRuinsLostIzalith,
        (15, 0) => Area::SensFortress,
        (15, 1) => Area::AnorLondo,
        (16, 0) => Area::NewLondoRuins,
        (17, 0) => Area::DukesArchives,
        (18, 0) => Area::KilnOfTheFirstFlame,
        (18, 1) => Area::NorthernUndeadAsylum,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Boss {
    AsylumDemon,
    BellGargoyles,
    TaurusDemon,
    CapraDemon,
    GapingDragon,
    ChaosWitchQuelaag,
    GreatGreyWolfSif,
    CrossbreedPriscilla,
    Pinwheel,
    GravelordNito,
    IronGolem,
    OrnsteinAndSmough,
    FourKings,
    SeathTheScaleless,
    GwynLordOfCinder,
    BedOfChaos,
    CeaselessDischarge,
    CentipedeDemon,
    DemonFiresage,
    MoonlightButterfly,
    DarkSunGwyndolin,
    StrayDemon,
    SanctuaryGuardian,
    KnightArtorias,
    ManusFatherOfTheAbyss,
    BlackDragonKalameet,
}

/// Boss defeat event flags. They clear when a new cycle (NG+) starts.
pub const BOSSES: [(u32, Boss); 26] = [
    (16, Boss::AsylumDemon),
    (3, Boss::BellGargoyles),
    (11_010_901, Boss::TaurusDemon),
    (11_010_902, Boss::CapraDemon),
    (2, Boss::GapingDragon),
    (9, Boss::ChaosWitchQuelaag),
    (5, Boss::GreatGreyWolfSif),
    (4, Boss::CrossbreedPriscilla),
    (6, Boss::Pinwheel),
    (7, Boss::GravelordNito),
    (11, Boss::IronGolem),
    (12, Boss::OrnsteinAndSmough),
    (13, Boss::FourKings),
    (14, Boss::SeathTheScaleless),
    (15, Boss::GwynLordOfCinder),
    (10, Boss::BedOfChaos),
    (11_410_900, Boss::CeaselessDischarge),
    (11_410_901, Boss::CentipedeDemon),
    (11_410_410, Boss::DemonFiresage),
    (11_200_900, Boss::MoonlightButterfly),
    (11_510_900, Boss::DarkSunGwyndolin),
    (11_810_900, Boss::StrayDemon),
    (11_210_000, Boss::SanctuaryGuardian),
    (11_210_001, Boss::KnightArtorias),
    (11_210_002, Boss::ManusFatherOfTheAbyss),
    (11_210_004, Boss::BlackDragonKalameet),
];

/// Named world-state flags (story items, doors, levers, fog gates, covenants joined).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    BellOfAwakeningUndeadParish,
    BellOfAwakeningBlighttown,
    LordvesselReceived,
    LordvesselReceivedGwynevereAlive,
    LordvesselReceivedDarkAnorLondo,
    AnorLondoDoorToGwynevere,
    AnorLondoElevatorActive,
    AnorLondoFogGateRafters,
    AnorLondoFogGateArchers,
    DarkrootGardenCrestOfArtoriasDoor,
    DarkrootGardenSifDoor,
    DemonRuinsShortcutToLostIzalith,
    AsylumCellDoor,
    AsylumDemonDoor,
    AsylumBigPilgrimDoor,
    AsylumFogGate,
    CatacombsEntranceLever,
    DukesArchivesFirstLever,
    DukesArchivesSecondLever,
    DukesArchivesFogGate,
    NewLondoRuinsSealOpened,
    SensFortressFogGate1,
    SensFortressFogGate2,
    WarpToAnorLondoCutscene,
    /// Kalameet's death scene for a fight without Gough's help (sl2-analyzer name).
    GoughlessKalameetDeath,
    HellkiteDrakeKilled,
    EverlastingDragonKilled,
    CovenantJoinedWayOfWhite,
    CovenantJoinedPrincesssGuard,
    CovenantJoinedWarriorOfSunlight,
    CovenantJoinedDarkwraith,
    CovenantJoinedPathOfTheDragon,
    CovenantJoinedGravelordServant,
    CovenantJoinedForestHunter,
    CovenantJoinedDarkmoonBlade,
    CovenantJoinedChaosServant,
}

/// sl2-analyzer `known_flags.json` as flag ids, except the two kills, which come from its
/// `world_events.json` ("Hellkite dies", "meditating dragon already dead"). Its "Boss
/// Fight" arena and cutscene flags are left out: they clear once the fight ends (all of
/// them read 0 on every corpus slot, including slots past those bosses).
pub const PROGRESS: [(u32, Progress); 36] = [
    (11_010_700, Progress::BellOfAwakeningUndeadParish),
    (11_400_200, Progress::BellOfAwakeningBlighttown),
    (50_000_090, Progress::LordvesselReceived),
    (11_510_592, Progress::LordvesselReceivedGwynevereAlive),
    (11_510_400, Progress::LordvesselReceivedDarkAnorLondo),
    (11_510_110, Progress::AnorLondoDoorToGwynevere),
    (11_510_220, Progress::AnorLondoElevatorActive),
    (11_510_090, Progress::AnorLondoFogGateRafters),
    (11_510_091, Progress::AnorLondoFogGateArchers),
    (61_200_500, Progress::DarkrootGardenCrestOfArtoriasDoor),
    (61_200_501, Progress::DarkrootGardenSifDoor),
    (11_410_340, Progress::DemonRuinsShortcutToLostIzalith),
    (11_810_103, Progress::AsylumCellDoor),
    (11_810_112, Progress::AsylumDemonDoor),
    (11_810_110, Progress::AsylumBigPilgrimDoor),
    (11_810_090, Progress::AsylumFogGate),
    (11_300_900, Progress::CatacombsEntranceLever),
    (11_705_091, Progress::DukesArchivesFirstLever),
    (11_705_090, Progress::DukesArchivesSecondLever),
    (11_700_083, Progress::DukesArchivesFogGate),
    (11_600_200, Progress::NewLondoRuinsSealOpened),
    (11_500_090, Progress::SensFortressFogGate1),
    (11_500_091, Progress::SensFortressFogGate2),
    (11_500_210, Progress::WarpToAnorLondoCutscene),
    (11_210_063, Progress::GoughlessKalameetDeath),
    (11_015_310, Progress::HellkiteDrakeKilled),
    (11_320_800, Progress::EverlastingDragonKilled),
    (851, Progress::CovenantJoinedWayOfWhite),
    (852, Progress::CovenantJoinedPrincesssGuard),
    (853, Progress::CovenantJoinedWarriorOfSunlight),
    (854, Progress::CovenantJoinedDarkwraith),
    (855, Progress::CovenantJoinedPathOfTheDragon),
    (856, Progress::CovenantJoinedGravelordServant),
    (857, Progress::CovenantJoinedForestHunter),
    (858, Progress::CovenantJoinedDarkmoonBlade),
    (859, Progress::CovenantJoinedChaosServant),
];

/// NPCs whose fate or questline step a public flag table names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Npc {
    DuskOfOolacile,
    SiegmeyerOfCatarina,
    KnightLautrecOfCarim,
    OswaldOfCarim,
    ShivasBodyguard,
    BigHatLogan,
    /// Petrus, Reah, Vince and Nico: the game turns the four hostile together.
    ThorolundParty,
    /// Fire Keeper of the Anor Londo bonfire; killing her puts it out.
    DarkmoonKnightess,
    Andre,
    CrestfallenMerchant,
    GiantBlacksmith,
}

pub const NPC_COUNT: usize = 11;

/// What one NPC flag records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NpcFlag {
    Hostile,
    Dead,
    Event(NpcEvent),
}

/// Questline steps beyond hostile or dead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum NpcEvent {
    /// Spoken to for the first time.
    Met,
    /// Dusk freed from the Golden Crystal Golem.
    Rescued,
    /// Dusk agreed to answer summons after the rescue.
    Summonable,
    /// Lautrec killed when he invades in Anor Londo.
    KilledAsInvader,
}

/// NPC flags. Names: sl2-analyzer `known_flags.json` (met, rescued, summonable and the dead
/// flags) and `world_events.json`, whose names are FromSoft's own Japanese event names
/// ("Dusk dies", "Logan turns hostile through dialogue", "White party hostile",
/// "Darkmoon knight dies, bonfire unusable", "Lautrec dies (Anor Londo)", "ronin hostile").
/// Siegmeyer's and Lautrec's hostile flags sit just before their dead flags and are among
/// the flags the Absolution event resets.
pub const NPC_FLAGS: [(u32, Npc, NpcFlag); 20] = [
    (1121, Npc::DuskOfOolacile, NpcFlag::Event(NpcEvent::Rescued)),
    (
        1122,
        Npc::DuskOfOolacile,
        NpcFlag::Event(NpcEvent::Summonable),
    ),
    (1125, Npc::DuskOfOolacile, NpcFlag::Dead),
    (1512, Npc::SiegmeyerOfCatarina, NpcFlag::Hostile),
    (1513, Npc::SiegmeyerOfCatarina, NpcFlag::Dead),
    (1574, Npc::KnightLautrecOfCarim, NpcFlag::Hostile),
    (1575, Npc::KnightLautrecOfCarim, NpcFlag::Dead),
    (
        8102,
        Npc::KnightLautrecOfCarim,
        NpcFlag::Event(NpcEvent::KilledAsInvader),
    ),
    (1702, Npc::OswaldOfCarim, NpcFlag::Dead),
    (1763, Npc::ShivasBodyguard, NpcFlag::Hostile),
    (1764, Npc::ShivasBodyguard, NpcFlag::Dead),
    (11_700_595, Npc::BigHatLogan, NpcFlag::Hostile),
    (1176, Npc::ThorolundParty, NpcFlag::Hostile),
    (1197, Npc::ThorolundParty, NpcFlag::Hostile),
    (1213, Npc::ThorolundParty, NpcFlag::Hostile),
    (1223, Npc::ThorolundParty, NpcFlag::Hostile),
    (151, Npc::DarkmoonKnightess, NpcFlag::Dead),
    (71_010_000, Npc::Andre, NpcFlag::Event(NpcEvent::Met)),
    (
        71_500_001,
        Npc::CrestfallenMerchant,
        NpcFlag::Event(NpcEvent::Met),
    ),
    (
        71_510_000,
        Npc::GiantBlacksmith,
        NpcFlag::Event(NpcEvent::Met),
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum NpcState {
    /// Neither the hostile nor the dead flag is set.
    Alive,
    Hostile,
    Dead,
}

/// The fifteen gestures in the order the save lists them. Joy (8) and Prayer (13) are
/// pinned on the corpus: every Knight starts with 13 and no Knight with 8, every other
/// class the reverse. tarvitz/dsfp (MIT) notes Shrug at 9 and Look Skyward at 10. The rest
/// follow the gesture menu order of the darksouls.wikidot.com and Fextralife "Gestures"
/// pages, which agree with those four.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Gesture {
    PointForward,
    PointUp,
    PointDown,
    Beckon,
    Wave,
    Bow,
    ProperBow,
    Hurrah,
    Joy,
    Shrug,
    LookSkyward,
    WellWhatIsIt,
    Prostration,
    Prayer,
    PraiseTheSun,
}

pub const GESTURES: [Gesture; 15] = [
    Gesture::PointForward,
    Gesture::PointUp,
    Gesture::PointDown,
    Gesture::Beckon,
    Gesture::Wave,
    Gesture::Bow,
    Gesture::ProperBow,
    Gesture::Hurrah,
    Gesture::Joy,
    Gesture::Shrug,
    Gesture::LookSkyward,
    Gesture::WellWhatIsIt,
    Gesture::Prostration,
    Gesture::Prayer,
    Gesture::PraiseTheSun,
];

/// Bonfire entity ids and their English names (sl2-analyzer `bonfires.json`, plus the
/// Catacombs bonfire Remastered added, which Fextralife's "Bonfire" page lists). The warp
/// target the save keeps as the last rested bonfire is the entity id plus 1000.
pub const BONFIRES: [(u32, &str); 44] = [
    (1_001_960, "Depths"),
    (1_011_961, "Undead Burg (Sunlight Altar)"),
    (1_011_962, "Undead Burg"),
    (1_011_964, "Undead Parish"),
    (1_021_960, "Firelink Shrine"),
    (1_101_960, "Painted World of Ariamis"),
    (1_201_961, "Darkroot Garden"),
    (1_211_950, "Chasm of the Abyss"),
    (1_211_961, "Oolacile Sanctuary"),
    (1_211_962, "Oolacile Township"),
    (1_211_963, "Sanctuary Garden"),
    (1_211_964, "Oolacile Township Dungeon"),
    (1_301_960, "Catacombs"),
    (1_301_961, "Catacombs (second bonfire)"),
    (1_301_962, "Catacombs (Remastered)"),
    (1_311_950, "Altar of the Gravelord"),
    (1_311_960, "Tomb of the Giants (second bonfire)"),
    (1_311_961, "Tomb of the Giants (Patches)"),
    (1_321_960, "Ash Lake (Stone Dragon)"),
    (1_321_961, "Ash Lake"),
    (1_321_962, "The Great Hollow"),
    (1_401_960, "Daughter of Chaos"),
    (1_401_961, "Blighttown (swamp)"),
    (1_401_962, "Blighttown (catwalk)"),
    (1_411_950, "Lost Izalith (Bed of Chaos)"),
    (1_411_960, "Lost Izalith (illusory wall)"),
    (1_411_961, "Demon Ruins (entrance)"),
    (1_411_962, "Demon Ruins (staircase)"),
    (1_411_963, "Demon Ruins (Firesage)"),
    (1_411_964, "Lost Izalith (lava field)"),
    (1_501_961, "Sen's Fortress"),
    (1_511_950, "Chamber of the Princess"),
    (1_511_960, "Anor Londo"),
    (1_511_961, "Anor Londo (Solaire)"),
    (1_511_962, "Darkmoon Tomb"),
    (1_601_950, "The Abyss"),
    (1_601_961, "Darkroot Basin"),
    (1_701_950, "Crystal Cave"),
    (1_701_960, "Duke's Archives (second bonfire)"),
    (1_701_961, "Duke's Archives (prison)"),
    (1_701_962, "Duke's Archives (entrance)"),
    (1_801_960, "Firelink Altar"),
    (1_811_960, "Northern Undead Asylum (courtyard)"),
    (1_811_961, "Northern Undead Asylum (interior)"),
];

/// Respawn points that are not `bonfire + 1000`: the cell a new character wakes in.
pub const ASYLUM_CELL_WARPS: [u32; 2] = [1_812_100, 1_812_900];
pub const ASYLUM_CELL_NAME: &str = "Northern Undead Asylum (cell)";

pub fn bonfire_name(id: u32) -> Option<&'static str> {
    BONFIRES
        .iter()
        .find(|(bonfire, _)| *bonfire == id)
        .map(|(_, name)| *name)
}

/// Entity ids start with the map and block: 1011962 is in m10_01.
pub fn bonfire_area(id: u32) -> Option<Area> {
    area(id / 100_000, id / 10_000 % 10)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BonfireState {
    /// Seen but not yet lit.
    Discovered,
    Lit,
    /// Kindled once (10 Estus); Fire Keeper bonfires start here.
    Kindled1,
    Kindled2,
    /// Kindled three times (20 Estus).
    Kindled3,
}

pub fn bonfire_state(raw: u32) -> Option<BonfireState> {
    Some(match raw {
        0 => BonfireState::Discovered,
        10 => BonfireState::Lit,
        20 => BonfireState::Kindled1,
        30 => BonfireState::Kindled2,
        40 => BonfireState::Kindled3,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Infusion {
    Normal,
    Crystal,
    Lightning,
    Raw,
    Magic,
    Enchanted,
    Divine,
    Occult,
    Fire,
    Chaos,
}

pub const INFUSIONS: [Infusion; 10] = [
    Infusion::Normal,
    Infusion::Crystal,
    Infusion::Lightning,
    Infusion::Raw,
    Infusion::Magic,
    Infusion::Enchanted,
    Infusion::Divine,
    Infusion::Occult,
    Infusion::Fire,
    Infusion::Chaos,
];
