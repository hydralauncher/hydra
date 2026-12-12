//! Game-wide constants for Cuphead: level, item and map ids, shop prices and
//! the coin ids the game hard-codes.
//!
//! The numeric values are the game's own enum values (`Levels`, `Weapon`,
//! `Super`, `Charm`, `Scenes`, `LevelScoringData.Grade`, `Level.Mode`,
//! `MapCastleZones.Zone`, `BlurGamma.Filter`), the prices come from
//! `WeaponProperties.GetValue` and the coin ids from `PlayerData.IsDLCCoin` and
//! `ChessCastleLevel.Coins`. They were read as facts from public decompiled
//! listings of the game (github.com/EKQRCalamity/Assemblies-Unity-Games,
//! `Cuphead/`, no license) and checked against the item names in
//! github.com/myekul/cuphead-save-editor (no license, `maps.js`). No code was
//! copied.

/// Where a level sits in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Tutorial,
    Boss,
    RunAndGun,
    MiniBoss,
    Mausoleum,
    Chess,
    SecretBoss,
    Hub,
    Unused,
}

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::Tutorial => "tutorial",
            Kind::Boss => "boss",
            Kind::RunAndGun => "run_and_gun",
            Kind::MiniBoss => "mini_boss",
            Kind::Mausoleum => "mausoleum",
            Kind::Chess => "chess",
            Kind::SecretBoss => "secret_boss",
            Kind::Hub => "hub",
            Kind::Unused => "unused",
        }
    }

    /// The game only computes a grade and a time for these (`Level.zHack_OnWin`
    /// skips the Dice Palace mini bosses, tutorials and hubs never end in a win).
    pub fn graded(self) -> bool {
        matches!(
            self,
            Kind::Boss | Kind::RunAndGun | Kind::Mausoleum | Kind::Chess | Kind::SecretBoss
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Isle {
    One,
    Two,
    Three,
    Hell,
    Four,
}

impl Isle {
    pub const ALL: [Isle; 5] = [Isle::One, Isle::Two, Isle::Three, Isle::Hell, Isle::Four];

    pub fn id(self) -> &'static str {
        match self {
            Isle::One => "inkwell_isle_1",
            Isle::Two => "inkwell_isle_2",
            Isle::Three => "inkwell_isle_3",
            Isle::Hell => "inkwell_hell",
            Isle::Four => "inkwell_isle_4",
        }
    }
}

pub struct LevelInfo {
    pub id: i64,
    pub name: &'static str,
    pub kind: Kind,
    pub isle: Option<Isle>,
    pub plane: bool,
    pub dlc: bool,
}

const fn level(
    id: i64,
    name: &'static str,
    kind: Kind,
    isle: Option<Isle>,
    plane: bool,
    dlc: bool,
) -> LevelInfo {
    LevelInfo {
        id,
        name,
        kind,
        isle,
        plane,
        dlc,
    }
}

use Isle::{Four, Hell, One, Three, Two};
use Kind::{Boss, Chess, Hub, MiniBoss, RunAndGun, SecretBoss, Tutorial, Unused};

pub const TUTORIAL: i64 = 0;
pub const CHALICE_TUTORIAL: i64 = 1_580_294_079;
pub const KING_DICE: i64 = 1_465_296_077;
pub const DEVIL: i64 = 1_466_688_317;
pub const SALTBAKER: i64 = 1_573_044_456;
pub const GRAVEYARD: i64 = 1_616_405_510;
pub const MAUSOLEUM: i64 = 1_481_199_742;

/// Every value of the game's `Levels` enum (70 in the current version, the
/// same count as `levelObjects` in every save).
pub const LEVELS: &[LevelInfo] = &[
    level(TUTORIAL, "tutorial", Tutorial, Some(One), false, false),
    level(
        1_504_847_973,
        "plane_tutorial",
        Tutorial,
        Some(One),
        true,
        false,
    ),
    level(
        1_484_633_053,
        "elder_kettle_house",
        Hub,
        Some(One),
        false,
        false,
    ),
    // Inkwell Isle I.
    level(6, "the_root_pack", Boss, Some(One), false, false),
    level(
        1_450_863_107,
        "goopy_le_grande",
        Boss,
        Some(One),
        false,
        false,
    ),
    level(1_449_745_424, "hilda_berg", Boss, Some(One), true, false),
    level(
        1_450_266_910,
        "cagney_carnation",
        Boss,
        Some(One),
        false,
        false,
    ),
    level(7, "ribby_and_croaks", Boss, Some(One), false, false),
    level(
        1_464_969_490,
        "forest_follies",
        RunAndGun,
        Some(One),
        false,
        false,
    ),
    level(
        1_464_969_491,
        "treetop_trouble",
        RunAndGun,
        Some(One),
        false,
        false,
    ),
    // Inkwell Isle II.
    level(
        1_451_300_935,
        "baroness_von_bon_bon",
        Boss,
        Some(Two),
        false,
        false,
    ),
    level(
        1_456_125_457,
        "beppi_the_clown",
        Boss,
        Some(Two),
        false,
        false,
    ),
    level(
        1_460_200_177,
        "djimmi_the_great",
        Boss,
        Some(Two),
        true,
        false,
    ),
    level(
        1_432_722_919,
        "grim_matchstick",
        Boss,
        Some(Two),
        false,
        false,
    ),
    level(1_428_495_827, "wally_warbles", Boss, Some(Two), true, false),
    level(
        1_499_704_951,
        "funfair_fever",
        RunAndGun,
        Some(Two),
        false,
        false,
    ),
    level(
        1_496_818_712,
        "funhouse_frazzle",
        RunAndGun,
        Some(Two),
        false,
        false,
    ),
    // Inkwell Isle III.
    level(
        1_429_976_377,
        "rumor_honeybottoms",
        Boss,
        Some(Three),
        false,
        false,
    ),
    level(2, "captain_brineybeard", Boss, Some(Three), false, false),
    level(
        1_456_740_288,
        "sally_stageplay",
        Boss,
        Some(Three),
        false,
        false,
    ),
    level(
        1_430_652_919,
        "werner_werman",
        Boss,
        Some(Three),
        false,
        false,
    ),
    level(
        1_452_935_394,
        "dr_kahls_robot",
        Boss,
        Some(Three),
        true,
        false,
    ),
    level(1_446_558_823, "cala_maria", Boss, Some(Three), true, false),
    level(5, "phantom_express", Boss, Some(Three), false, false),
    level(
        1_464_969_492,
        "perilous_piers",
        RunAndGun,
        Some(Three),
        false,
        false,
    ),
    level(
        1_464_969_493,
        "rugged_ridge",
        RunAndGun,
        Some(Three),
        false,
        false,
    ),
    // Inkwell Hell: King Dice, his nine mini bosses and the Devil.
    level(1_495_090_481, "die_house", Hub, Some(Hell), false, false),
    level(KING_DICE, "king_dice", Boss, Some(Hell), false, false),
    level(
        1_458_719_430,
        "tipsy_troop",
        MiniBoss,
        Some(Hell),
        false,
        false,
    ),
    level(
        1_458_336_090,
        "chips_bettigan",
        MiniBoss,
        Some(Hell),
        false,
        false,
    ),
    level(
        1_458_551_456,
        "mr_wheezy",
        MiniBoss,
        Some(Hell),
        false,
        false,
    ),
    level(
        1_458_062_114,
        "pip_and_dot",
        MiniBoss,
        Some(Hell),
        false,
        false,
    ),
    level(
        1_459_928_905,
        "hopus_pocus",
        MiniBoss,
        Some(Hell),
        false,
        false,
    ),
    level(
        1_463_479_514,
        "phear_lap",
        MiniBoss,
        Some(Hell),
        true,
        false,
    ),
    level(
        1_459_105_708,
        "pirouletta",
        MiniBoss,
        Some(Hell),
        false,
        false,
    ),
    level(
        1_468_483_834,
        "mangosteen",
        MiniBoss,
        Some(Hell),
        false,
        false,
    ),
    level(
        1_464_322_003,
        "mr_chimes",
        MiniBoss,
        Some(Hell),
        true,
        false,
    ),
    level(DEVIL, "the_devil", Boss, Some(Hell), false, false),
    // One id covers the three mausoleums (I, II, III play as Simple, Regular, Expert).
    level(MAUSOLEUM, "mausoleum", Kind::Mausoleum, None, false, false),
    // Inkwell Isle IV (The Delicious Last Course).
    level(
        CHALICE_TUTORIAL,
        "chalice_tutorial",
        Tutorial,
        Some(Four),
        false,
        true,
    ),
    level(
        1_566_994_171,
        "saltbakers_kitchen",
        Hub,
        Some(Four),
        false,
        true,
    ),
    level(
        1_523_429_320,
        "glumstone_the_giant",
        Boss,
        Some(Four),
        false,
        true,
    ),
    level(
        1_518_081_307,
        "moonshine_mob",
        Boss,
        Some(Four),
        false,
        true,
    ),
    level(
        1_511_943_573,
        "the_howling_aces",
        Boss,
        Some(Four),
        true,
        true,
    ),
    level(
        1_527_591_209,
        "mortimer_freeze",
        Boss,
        Some(Four),
        false,
        true,
    ),
    level(
        1_530_096_313,
        "esther_winchester",
        Boss,
        Some(Four),
        true,
        true,
    ),
    level(SALTBAKER, "chef_saltbaker", Boss, Some(Four), false, true),
    level(1_624_358_789, "kings_leap", Hub, Some(Four), false, true),
    level(1_562_078_899, "the_pawns", Chess, Some(Four), false, true),
    level(1_560_339_521, "the_knight", Chess, Some(Four), false, true),
    level(1_526_556_188, "the_bishop", Chess, Some(Four), false, true),
    level(1_560_855_325, "the_rook", Chess, Some(Four), false, true),
    level(1_561_124_831, "the_queen", Chess, Some(Four), false, true),
    level(
        GRAVEYARD,
        "angel_and_demon",
        SecretBoss,
        Some(Four),
        false,
        true,
    ),
    // Cut or debug levels that still have an entry in every save.
    level(1, "test", Unused, None, false, false),
    level(1_429_603_775, "flying_test", Unused, None, true, false),
    level(3, "bat", Unused, None, false, false),
    level(8, "airship_jelly", Unused, None, false, false),
    level(1_459_338_579, "airship_stork", Unused, None, false, false),
    level(1_459_489_001, "airship_crab", Unused, None, false, false),
    level(1_459_950_766, "airship_clam", Unused, None, false, false),
    level(
        1_458_289_179,
        "dice_palace_card",
        Unused,
        None,
        false,
        false,
    ),
    level(
        1_458_559_869,
        "dice_palace_test",
        Unused,
        None,
        false,
        false,
    ),
    level(
        1_459_444_983,
        "dice_palace_pachinko",
        Unused,
        None,
        false,
        false,
    ),
    level(
        1_463_124_738,
        "dice_palace_light",
        Unused,
        None,
        false,
        false,
    ),
    level(1_469_187_579, "retro_arcade", Unused, None, false, false),
    level(1_553_597_811, "tower_of_power", Unused, None, false, true),
    level(1_557_479_427, "chess_bold_a", Unused, None, false, true),
    level(1_571_650_861, "chess_bold_b", Unused, None, false, true),
    level(1_562_579_243, "chess_king", Unused, None, false, true),
];

pub fn level_info(id: i64) -> Option<&'static LevelInfo> {
    LEVELS.iter().find(|level| level.id == id)
}

/// `Level.world1BossLevels` .. `world3BossLevels`: the 17 bosses that hold a
/// soul contract.
pub const CONTRACT_BOSSES: [i64; 17] = [
    6,
    1_450_863_107,
    1_449_745_424,
    1_450_266_910,
    7,
    1_451_300_935,
    1_456_125_457,
    1_460_200_177,
    1_432_722_919,
    1_428_495_827,
    1_429_976_377,
    2,
    1_456_740_288,
    1_430_652_919,
    1_452_935_394,
    1_446_558_823,
    5,
];

/// `Level.worldDLCBossLevels`: each gives one of Saltbaker's ingredients.
pub const DLC_BOSSES: [i64; 5] = [
    1_511_943_573,
    1_530_096_313,
    1_523_429_320,
    1_518_081_307,
    1_527_591_209,
];

/// `Level.platformingLevels`.
pub const RUN_AND_GUNS: [i64; 6] = [
    1_464_969_490,
    1_464_969_491,
    1_499_704_951,
    1_496_818_712,
    1_464_969_492,
    1_464_969_493,
];

/// `Level.kingOfGamesLevels`.
pub const CHESS: [i64; 5] = [
    1_562_078_899,
    1_560_339_521,
    1_526_556_188,
    1_560_855_325,
    1_561_124_831,
];

/// `Level.chaliceLevels`: the bosses Ms. Chalice's fan counts.
pub const CHALICE_BOSSES: [i64; 25] = [
    6,
    1_450_863_107,
    1_449_745_424,
    1_450_266_910,
    7,
    1_451_300_935,
    1_456_125_457,
    1_460_200_177,
    1_432_722_919,
    1_428_495_827,
    1_429_976_377,
    2,
    1_456_740_288,
    1_430_652_919,
    1_452_935_394,
    1_446_558_823,
    5,
    KING_DICE,
    DEVIL,
    1_511_943_573,
    1_530_096_313,
    1_523_429_320,
    1_518_081_307,
    1_527_591_209,
    SALTBAKER,
];

/// Broken Relic points per boss won with it equipped
/// (`PlayerData.CurseCharmValue`), over the 34 levels the completion screen
/// counts.
pub fn curse_charm_value(id: i64) -> f64 {
    let Some(level) = level_info(id) else {
        return 0.0;
    };
    match (level.kind, level.isle) {
        _ if id == DEVIL || id == SALTBAKER => 4.0,
        _ if id == KING_DICE => 1.0,
        (Kind::MiniBoss, _) => 1.0,
        (Kind::Boss, Some(Isle::One)) => 2.0,
        (Kind::Boss, Some(Isle::Two)) => 2.5,
        (Kind::Boss, Some(Isle::Three)) => 3.0,
        (Kind::Boss, Some(Isle::Four)) => 3.0,
        _ => 0.0,
    }
}

/// `WeaponProperties.CharmCurse.levelThreshold`.
pub const CURSE_LEVEL_THRESHOLDS: [i64; 5] = [0, 4, 8, 12, 16];

/// `LevelScoringData.Grade`.
pub const GRADES: [&str; 14] = [
    "d_minus", "d", "d_plus", "c_minus", "c", "c_plus", "b_minus", "b", "b_plus", "a_minus", "a",
    "a_plus", "s", "p",
];
pub const GRADE_B_PLUS: i64 = 8;
pub const GRADE_A_MINUS: i64 = 9;
pub const GRADE_A_PLUS: i64 = 11;
pub const GRADE_S: i64 = 12;
pub const GRADE_P: i64 = 13;

/// `Level.Mode`.
pub const DIFFICULTIES: [&str; 3] = ["simple", "regular", "expert"];
pub const REGULAR: i64 = 1;
pub const EXPERT: i64 = 2;

/// `Unity float.MaxValue`, the "never finished" best time.
pub const NO_TIME: f64 = 3.0e38;

/// Item ids of the game's `Weapon`, `Super` and `Charm` enums.
pub struct ItemInfo {
    pub id: i64,
    pub name: &'static str,
    /// Coins it costs in Porkrind's shop, `None` when it is never sold (gifts,
    /// Mausoleum rewards and cut items).
    pub price: Option<i64>,
    /// Whether a normal game can put it in the inventory.
    pub obtainable: bool,
}

const fn item(id: i64, name: &'static str, price: Option<i64>, obtainable: bool) -> ItemInfo {
    ItemInfo {
        id,
        name,
        price,
        obtainable,
    }
}

/// `int.MaxValue`, the game's "nothing equipped".
pub const NONE_ITEM: i64 = 2_147_483_647;

pub const WEAPONS: &[ItemInfo] = &[
    item(1_456_773_641, "peashooter", None, true),
    item(1_456_773_649, "spread", Some(4), true),
    item(1_460_621_839, "chaser", Some(4), true),
    item(1_467_024_095, "lobber", Some(4), true),
    item(1_466_416_941, "charge", Some(4), true),
    item(1_466_518_900, "roundabout", Some(4), true),
    item(1_487_081_743, "converge", Some(4), true),
    item(1_568_276_855, "twist_up", Some(4), true),
    item(1_614_768_724, "crackshot", Some(4), true),
    item(1_457_006_169, "plane_peashooter", None, true),
    item(1_492_758_857, "plane_mini_bomb", None, true),
    item(1_527_492_226, "plane_chalice_three_way", None, false),
    item(1_600_944_454, "plane_chalice_bomb", None, false),
    item(1_458_758_183, "arc", None, false),
    item(1_465_906_052, "exploder", None, false),
    item(1_563_259_543, "accuracy", None, false),
    item(1_563_358_771, "firecracker", None, false),
    item(1_563_526_243, "firecracker_b", None, false),
    item(1_568_714_115, "pushback", None, false),
    item(1_614_768_813, "splitter", None, false),
    item(1_472_466_748, "plane_laser", None, false),
    item(1_471_278_573, "arcade_peashooter", None, false),
    item(1_519_641_729, "arcade_rocket_peashooter", None, false),
];

pub const SUPERS: &[ItemInfo] = &[
    item(1_456_815_409, "energy_beam", None, true),
    item(1_495_012_282, "invincibility", None, true),
    item(1_467_617_939, "giant_ghost", None, true),
    item(1_529_501_404, "chalice_super_iii", None, false),
    item(1_550_226_058, "chalice_vertical_beam", None, false),
    item(1_550_562_928, "chalice_shield", None, false),
    item(1_578_382_486, "chalice_bounce", None, false),
    item(1_501_504_900, "plane_mega_bomb", None, false),
    item(1_527_516_502, "plane_chalice_bomb_super", None, false),
];

/// Mausoleum I, II and III rewards (`MausoleumLevel.Start`).
pub const MAUSOLEUM_SUPERS: [i64; 3] = [1_456_815_409, 1_495_012_282, 1_467_617_939];

pub const CHARMS: &[ItemInfo] = &[
    item(1_460_832_742, "heart", Some(3), true),
    item(1_500_641_115, "twin_heart", Some(5), true),
    item(1_460_880_866, "coffee", Some(3), true),
    item(1_461_001_046, "smoke_bomb", Some(3), true),
    item(1_487_051_212, "p_sugar", Some(3), true),
    item(1_500_621_999, "whetstone", Some(3), true),
    item(1_568_891_766, "heart_ring", Some(3), true),
    item(1_569_309_672, "relic", Some(1), true),
    item(1_522_153_206, "astral_cookie", None, true),
    item(1_487_056_728, "pit_saver", None, false),
    item(1_524_642_046, "directional_dash", None, false),
    item(1_569_242_756, "charm_ex", None, false),
    item(1_621_851_089, "float", None, false),
];

pub fn find_item(table: &'static [ItemInfo], id: i64) -> Option<&'static ItemInfo> {
    table.iter().find(|item| item.id == id)
}

/// `Scenes` values of the world maps.
pub fn map_name(scene: i64) -> Option<&'static str> {
    match scene {
        3 => Some("inkwell_isle_1"),
        4 => Some("inkwell_isle_2"),
        5 => Some("inkwell_isle_3"),
        6 => Some("inkwell_hell"),
        68 => Some("inkwell_isle_4"),
        _ => None,
    }
}

/// `MapCastleZones.Zone`: where the King's Leap ladder stands.
pub fn chess_zone_name(zone: i64) -> Option<&'static str> {
    match zone {
        0 => Some("none"),
        1 => Some("old_man"),
        2 => Some("rum_runners"),
        3 => Some("cowgirl"),
        4 => Some("dog_fight"),
        5 => Some("snow_cult"),
        6 => Some("dock"),
        _ => None,
    }
}

/// `BlurGamma.Filter`.
pub fn filter_name(filter: i64) -> Option<&'static str> {
    match filter {
        0 => Some("none"),
        1 => Some("two_strip"),
        2 => Some("black_and_white"),
        3 => Some("chalice"),
        _ => None,
    }
}

/// Coins the game counts as DLC (`PlayerData.IsDLCCoin`): the Chalice
/// tutorial coin, the four Inkwell Isle IV map coins and the eleven King's
/// Leap coins.
pub const DLC_MAP_COINS: [&str; 4] = [
    "619e92f1-e0fd-4f6e-9c2d-5ce5dbaf393f",
    "3367b9b0-da35-4c81-a895-2720862b5b1b",
    "7f3422f5-6650-497f-9c35-9735b64100d6",
    "9970ad6a-560a-4ae3-9d15-a6b636b67024",
];
pub const CHALICE_TUTORIAL_COIN: &str =
    "scene_level_chalice_tutorial::Level_Coin :: 578c0218-df9e-4cdd-932a-a1277b5b7129";

/// `ChessCastleLevel.Coins`: what each King's Leap champion pays out.
pub const CHESS_COINS: [(i64, &[&str]); 5] = [
    (
        1_562_078_899,
        &[
            "a37b3d37-a32e-4b88-a583-34489496494d",
            "25f15554-d229-4330-96cc-ac8a13c18ea0",
        ],
    ),
    (
        1_560_339_521,
        &[
            "eacf4228-e200-4839-9d79-3439cfcc5824",
            "47f7edb1-b5c5-4afb-9acb-a46f5e6df557",
        ],
    ),
    (
        1_526_556_188,
        &[
            "3826615a-498b-4158-af7b-0d01acbc18c8",
            "d52b1cc6-414c-4a7c-9f8a-250316566d58",
        ],
    ),
    (
        1_560_855_325,
        &[
            "fc2c48cd-5dec-472a-ae18-dccfc94232c6",
            "16732bc8-7230-467a-a9ac-ff9c62ab7657",
        ],
    ),
    (
        1_561_124_831,
        &[
            "e0c6e8bc-0c56-4e52-a9a1-c53887f5ca4c",
            "19090606-09e8-4e56-92ac-e08200926b94",
            "39bfe6d8-0dbc-4886-9998-52c67b57969e",
        ],
    ),
];

/// Level coins are named `<scene>::<object>` (`LevelCoin.GlobalID`); the scene
/// says which run 'n gun level the coin is in.
pub const RUN_AND_GUN_COIN_SCENES: [(&str, i64); 6] = [
    ("scene_level_platforming_1_1F", 1_464_969_490),
    ("scene_level_platforming_1_2F", 1_464_969_491),
    ("scene_level_platforming_2_1F", 1_499_704_951),
    ("scene_level_platforming_2_2F", 1_496_818_712),
    ("scene_level_platforming_3_1F", 1_464_969_492),
    ("scene_level_platforming_3_2F", 1_464_969_493),
];
pub const TUTORIAL_COIN_SCENE: &str = "scene_level_tutorial";

/// Coin totals: 6 x 5 run 'n gun coins, 1 tutorial coin and 9 map coins in the
/// base game (40); 11 King's Leap coins, 1 Chalice tutorial coin and 4 map
/// coins in the DLC (16).
pub const BASE_COINS: u32 = 40;
pub const BASE_MAP_COINS: u32 = 9;
pub const DLC_COINS: u32 = 16;
pub const COINS_PER_RUN_AND_GUN: u32 = 5;

/// The game's 42 Steam achievements: API name (`LocalAchievementsManager.Achievement`
/// and `OnlineAchievementData`), our id (the Steam title in snake_case) and whether
/// it came with The Delicious Last Course. Titles and order are Steam's own, from
/// steamcommunity.com/stats/268910/achievements and the public
/// `ISteamUserStats/GetGlobalAchievementPercentagesForApp` list (facts).
pub const ACHIEVEMENTS: [(&str, &str, bool); 42] = [
    ("DefeatBoss", "taking_names", false),
    ("CompleteWorld1", "a_walk_in_the_park", false),
    ("CompleteWorld2", "a_day_at_the_fair", false),
    ("CompleteWorld3", "a_trip_downtown", false),
    ("CompleteDicePalace", "casino_night", false),
    ("CompleteDevil", "swing_you_sinner", false),
    ("BadEnding", "selling_out", false),
    ("SRank", "put_on_a_show", false),
    ("ARankWorld1", "sheriff", false),
    ("ARankWorld2", "boss", false),
    ("ARankWorld3", "mayor", false),
    ("ARankWorld4", "king", false),
    ("GoodEnding", "souls_saved", false),
    ("NewGamePlus", "beat_the_devil_at_his_own_game", false),
    ("BoughtAllItems", "butter_and_egg_man", false),
    ("FoundSecretPassage", "cutting_corners", false),
    ("ExWin", "ceramic_strike", false),
    ("SuperWin", "porcelain_power", false),
    ("SmallPlaneOnlyWin", "bravo_zulu_p_26", false),
    ("UnlockedAllSupers", "magician_lord", false),
    ("NoHitsTaken", "perfect_run", false),
    ("FoundAllLevelMoney", "coffers_full", false),
    ("ParryChain", "bouncing_ball", false),
    ("ParryApprentice", "parry_persistance", false),
    ("ParryMaster", "parry_performance", false),
    ("NoHitsTakenDicePalace", "rolling_sixes", false),
    ("FoundAllMoney", "high_roller", false),
    ("PacifistRun", "pacifist", false),
    ("CompleteWorldDLC", "a_vacation_in_the_wilds", true),
    ("ARankWorldDLC", "ranger", true),
    ("DefeatBossAsChalice", "alive_and_kicking", true),
    ("DefeatXBossesAsChalice", "decadent", true),
    ("ChaliceSuperWin", "the_golden_touch", true),
    ("DefeatBossDLCWeapon", "the_latest_sensation", true),
    ("DefeatAllKOG", "checkmate", true),
    ("DefeatKOGGauntlet", "a_kings_admiration", true),
    ("DefeatSaltbaker", "compliments_to_the_chef", true),
    ("SRankAnyDLC", "cooked_to_perfection", true),
    ("DefeatBossNoMinions", "the_high_hat", true),
    ("HP9", "hearty", true),
    (
        "DefeatDevilPhase2",
        "a_horrible_night_to_have_a_curse",
        true,
    ),
    ("Paladin", "paladin", true),
];

/// Dialoguer global floats the game's scripts read or write, by index. The
/// indices are literals in the scripts except where noted as a script field
/// default (a scene could override those, but the values seen fit).
pub const DIALOGUE_FLOATS: [(u32, &str); 27] = [
    // `MapNPCAxeman` default: 1 once every Isle I boss is beaten.
    (3, "axeman"),
    // `MapNPCCoinMoneyman` default: 1 once his hidden coins are found.
    (4, "coin_moneyman"),
    // `MapShmupTutorialBridgeActivator` default: 1 once the plane tutorial bridge is built.
    (5, "plane_tutorial_bridge"),
    // `MapNPCAppletraveller` (Mac) default.
    (6, "apple_traveller"),
    // `MapNPCCircusgirl` default: 1 secret passage found, 2 her coin given.
    (7, "circus_girl"),
    // `MapNPCBarbershop` / `MapNPCLostBarbershop` default: above 0 once reunited.
    (10, "barbershop_quartet"),
    // `MapNPCQuadratus` default.
    (11, "quadratus"),
    // 1 once the Mausoleum has been beaten.
    (12, "fish_girl"),
    // `MapNPCCanteen` default: 1 once he gave the plane bomb.
    (13, "canteen"),
    // `MausoleumLevel`: +1 per Mausoleum won.
    (14, "mausoleum_wins"),
    // `MapNPCQuadratus`: 1 when the death count was a square above 48.
    (15, "quadratus_square_deaths"),
    // `DiceGateLevel`: Isle I gate, 1 closed after the Die House, 2 open.
    (16, "dice_gate_isle_1"),
    // `DiceGateLevel`: 1 once the gate past Isle II is open.
    (17, "dice_gate_isle_2"),
    // `MapNPCTurtle` default: 1 with two P ranks, 2 with all six.
    (19, "turtle"),
    // `MapNPCProfessional` default: 1, 2, 3 at 5, 10, 15 A- grades.
    (20, "professional"),
    // `MapNPCBoatman`: 1 once Inkwell Isle IV has been visited.
    (22, "boatman"),
    // `KitchenLevel`: 0 until Saltbaker's first-visit talk.
    (23, "saltbaker_kitchen"),
    // `MapNPCNewsieCat`: 1 Isle I done, 2 Devil beaten, 3 a DLC boss beaten.
    (24, "newsie_cat"),
    // `MapNPCChaliceFanB`: 1 talked to, 2 every boss beaten as Ms. Chalice.
    (25, "chalice_fan"),
    // `MapNPCCompetition`: a copy of `curseCharmPuzzleOrder`.
    (26, "graveyard_puzzle_1"),
    (27, "graveyard_puzzle_2"),
    (28, "graveyard_puzzle_3"),
    // `ChessCastleLevel`: King of Games dialogue state (6 final).
    (36, "king_of_games"),
    // `ChessCastleLevel`: King of Games rematch wins.
    (37, "king_of_games_victories"),
    // `MapNPCNewsieCat`: 1 once his coin is given.
    (39, "newsie_cat_coin"),
    // `MapNPCGraveyardGhost`: 1 relic held, 2 relic at full power.
    (41, "graveyard_ghost"),
    // `ChessCastleLevel`: King of Games after-fight state, -3 to 0.
    (42, "king_of_games_victory_state"),
];
