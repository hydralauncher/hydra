//! Names of the enum values Onimusha: Way of the Sword stores, generated from
//! seifhassine/REasy's `oniwots_enums.json` (MIT; the values are game facts).
//! Plain `Int32` id fields hold the `_Fixed` values, not ordinals: every item
//! id universal-save-editor reads from real saves is an `ItemEnum.ID_Fixed`
//! value, and charm ids are `AmuletEnum.SERIES_Fixed` values. Each enum
//! table is sorted by value and leaves out `INVALID` and `MAX`; the
//! collection tables (Mysteries of Kyoto to standard charms) are subsets of
//! those enums, picked by what real saves show, as each comment says.

/// `ItemEnum.ID_Fixed.INVALID`: an unused `_Items` or `Cosmetics` entry.
pub const ITEM_NONE: i32 = 46;
/// `AmuletEnum.SERIES_Fixed.INVALID`: an unused `_Amulets` entry.
pub const CHARM_NONE: i32 = 325704896;
/// `AchievementEnum.ID_Fixed.INVALID`.
pub const ACHIEVEMENT_NONE: i32 = 30894;
/// `SUB_IDBit.INVALID`: bit 0 of the mask.
pub const MYSTERY_INVALID_BIT: u64 = 1;
/// The game's achievements (Steam's list is the same 52 names).
pub const ACHIEVEMENTS_TOTAL: i32 = 52;
/// `AchievementEnum.ID`, the `EnumId` of the account's `_Achievement`
/// entries: ordinal `n` (1 to 52) is `ACHIEVEMENT_<n>`; 0 is `INVALID`.
pub const ACHIEVEMENT_ORDINALS: core::ops::RangeInclusive<i32> = 1..=ACHIEVEMENTS_TOTAL;

/// `app.MissionDef.IDBit` of the eight `MS_1#####` missions: the Mysteries of
/// Kyoto. On every real account, "Demystified" (all Mysteries) is earned
/// exactly when a slot has all eight cleared, and "Mystery Solved" (the first)
/// exactly when a slot has one.
pub const MYSTERIES_OF_KYOTO: &[(usize, &str)] = &[
    (24, "MS_100200"),
    (27, "MS_105000"),
    (45, "MS_100201"),
    (46, "MS_100202"),
    (48, "MS_105005"),
    (49, "MS_100100"),
    (50, "MS_105003"),
    (75, "MS_100401"),
];
/// The Mysteries of Kyoto: 8.
#[cfg(feature = "schemas")]
pub const MYSTERIES_TOTAL: usize = MYSTERIES_OF_KYOTO.len();

/// `app.MissionDef.IDBit` of the eighteen `MS_2#####` missions: the Chance
/// Encounters. On every real account, "No Job Too Small" (all of them) is
/// earned exactly when a slot has all eighteen cleared, and "Life-Saver" (the
/// first) exactly when a slot has one.
pub const CHANCE_ENCOUNTERS: &[(usize, &str)] = &[
    (44, "MS_205000"),
    (55, "MS_205001"),
    (56, "MS_205002"),
    (57, "MS_205003"),
    (58, "MS_205004"),
    (59, "MS_215000"),
    (60, "MS_215001"),
    (70, "MS_255000"),
    (71, "MS_255001"),
    (74, "MS_230200"),
    (76, "MS_230400"),
    (77, "MS_230401"),
    (78, "MS_230600"),
    (79, "MS_230700"),
    (80, "MS_205005"),
    (81, "MS_255002"),
    (82, "MS_255003"),
    (83, "MS_255004"),
];
/// The Chance Encounters: 18.
#[cfg(feature = "schemas")]
pub const CHANCE_ENCOUNTERS_TOTAL: usize = CHANCE_ENCOUNTERS.len();

/// `ItemEnum.ID_Fixed` of the seven Oni Armaments (six armaments and the Oni
/// bow, the items boyl/onimusha-achievement-tracker checks for "Oni Armory").
/// On every real account, "Oni Armory" is earned exactly when a slot holds
/// all seven.
pub const ONI_ARMAMENTS: &[(i32, &str)] = &[
    (22816, "PLSKILL_00"),
    (19861, "PLSKILL_01"),
    (19338, "PLSKILL_02"),
    (8413, "PLSKILL_03"),
    (7374, "PLSKILL_04"),
    (12633, "PLSKILL_05"),
    (-1482218624, "event_trial_04"),
];
/// The Oni Armaments: 7.
#[cfg(feature = "schemas")]
pub const ONI_ARMAMENTS_TOTAL: usize = ONI_ARMAMENTS.len();

/// `ItemEnum.ID_Fixed` of the 23 Genma notes. The one real account with
/// "Genma-ologist" holds exactly these 23 on a slot; no other account holds
/// all of them. `ENEMYBOOK_023` is in no real save.
pub const GENMA_NOTES: &[(i32, &str)] = &[
    (3833, "ENEMYBOOK_000"),
    (10971, "ENEMYBOOK_001"),
    (25805, "ENEMYBOOK_002"),
    (21211, "ENEMYBOOK_003"),
    (31352, "ENEMYBOOK_004"),
    (11076, "ENEMYBOOK_005"),
    (14445, "ENEMYBOOK_006"),
    (9253, "ENEMYBOOK_007"),
    (2212, "ENEMYBOOK_008"),
    (21723, "ENEMYBOOK_009"),
    (24444, "ENEMYBOOK_010"),
    (336, "ENEMYBOOK_011"),
    (14467, "ENEMYBOOK_012"),
    (22384, "ENEMYBOOK_013"),
    (13047, "ENEMYBOOK_014"),
    (27860, "ENEMYBOOK_015"),
    (23589, "ENEMYBOOK_016"),
    (22649, "ENEMYBOOK_017"),
    (20845, "ENEMYBOOK_018"),
    (1199, "ENEMYBOOK_019"),
    (8085, "ENEMYBOOK_020"),
    (9109, "ENEMYBOOK_021"),
    (15301, "ENEMYBOOK_022"),
];
/// The Genma notes: 23.
#[cfg(feature = "schemas")]
pub const GENMA_NOTES_TOTAL: usize = GENMA_NOTES.len();

/// `AmuletEnum.SERIES_Fixed` of the 15 charms the game hands out in play,
/// sorted. Real saves hold 20 series: these and the five that the bonus
/// content (`_ExtraContent` `AMULET_000` to `005`) grants. On every real
/// account, "Charmed Life" (all charms at the maximum level) is earned exactly
/// when a slot has all 15 at level 3.
pub const STANDARD_CHARMS: &[i32] = &[
    -2055518080, // RIKIDO_HEAL_BUFF
    -1786341248, // SKILL_GAUGE_BUFF
    -1086777216, // SOULBOOST_TIME_BUFF
    -986953408,  // HEAL_BUFF
    -101436872,  // REDSOUL_BUFF
    -82133712,   // SOULBOOST_GAUGE_BUFF
    8878,        // MIASMA_DMG_DEC
    11331,       // NORMAL_DMG_INC
    13748,       // RANDOM_SET_UP
    22226,       // DEBUFF_EM_DMG_INC
    367406080,   // ISSEN_DMG_BUFF
    618666944,   // HP_GAUGE_RED_BUFF
    691663040,   // SKILL_DMG_BUFF
    1280708096,  // KAKUSEI_GAUGE_BUFF
    2021962368,  // RANBU_GAUGE_BUFF
];
/// The standard charms: 15.
#[cfg(feature = "schemas")]
pub const STANDARD_CHARMS_TOTAL: usize = STANDARD_CHARMS.len();
/// The highest charm level. On every real account, "A Real Charmer" (a charm
/// at the maximum level) is earned exactly when a slot has a level-3 charm.
pub const CHARM_MAX_LEVEL: i32 = 3;

/// `app.ItemEnum.ID_Fixed`: `_Items[].ItemID` and the `Cosmetics` list.
pub const ITEM: &[(i32, &str)] = &[
    (-2003256576, "PLGROWTH_005"),
    (-1992338176, "MEDICINE_BAG05_LV01"),
    (-1978673280, "PLGROWTH_021"),
    (-1844962432, "MEDICINE_BAG04_LV02"),
    (-1773206400, "STAGE204_ITEM002"),
    (-1594280960, "COLLECTION_000"),
    (-1482218624, "event_trial_04"),
    (-1441837696, "PLGROWTH_017"),
    (-1349562112, "PLGROWTH_024"),
    (-1110076672, "MEDICINE_BAG04_LV03"),
    (-1101782912, "MEDICINE_BAG01_LV03"),
    (-1075612032, "PLGROWTH_016"),
    (-1014532928, "MEDICINE_BAG02_LV01"),
    (-888237440, "PLGROWTH_018"),
    (-801449600, "MEDICINE_BAG01_LV02"),
    (-765729792, "MEDICINE_BAG03_LV03"),
    (-749388992, "MEDICINE_BAG01_LV01"),
    (-737941312, "PLGROWTH_014"),
    (-522056192, "CONSUME_000"),
    (-485378368, "PLGROWTH_025"),
    (-228832000, "MEDICINE_BAG04_LV01"),
    (-162064320, "STAGE100_ITEM001"),
    (-111058624, "PLGROWTH_002"),
    (-104668000, "PLGROWTH_012"),
    (336, "ENEMYBOOK_011"),
    (413, "BODYSKIN_07"),
    (415, "DLC_CLOAKSKIN_02"),
    (1199, "ENEMYBOOK_019"),
    (1330, "VIRTUAL_ITEM_AMULET"),
    (1593, "CONSUME_024"),
    (2212, "ENEMYBOOK_008"),
    (2901, "PLGROWTH_026"),
    (3191, "STAGE213_ITEM000"),
    (3314, "GAUNTLETSKIN_DEFAULT"),
    (3821, "TREASUREMAP_02"),
    (3833, "ENEMYBOOK_000"),
    (5862, "ENEMYBOOK_023"),
    (5932, "BODYSKIN_04"),
    (6729, "PLGROWTH_HP_COMMON_02"),
    (6891, "CONSUME_028"),
    (7374, "PLSKILL_04"),
    (7434, "CONSUME_026"),
    (7568, "PLGROWTH_HP_COMMON_03"),
    (7749, "DLC_CLOAKSKIN_00"),
    (8085, "ENEMYBOOK_020"),
    (8133, "CLOAKSKIN_00"),
    (8259, "DLC_NPCSKIN_04"),
    (8413, "PLSKILL_03"),
    (8874, "SWORDSKIN_01"),
    (8949, "NPCSKIN_DEFAULT00"),
    (8950, "VIRTUAL_ITEM_MEDICINE_BAG"),
    (8973, "PLGROWTH_ONI_KEY_01"),
    (9109, "ENEMYBOOK_021"),
    (9253, "ENEMYBOOK_007"),
    (9254, "NPCSKIN_DEFAULT01"),
    (9487, "TREASUREMAP_00"),
    (9523, "DLC_NPCSKIN_03"),
    (9549, "CLOAKSKIN_04"),
    (10152, "DLC_NPCSKIN_06"),
    (10773, "DLC_SWORDSKIN_03"),
    (10971, "ENEMYBOOK_001"),
    (11032, "CONSUME_012"),
    (11076, "ENEMYBOOK_005"),
    (11088, "PLGROWTH_028"),
    (11192, "PLGROWTH_ONI_COMMON_01"),
    (12039, "CONSUME_029"),
    (12129, "DLC_SWORDSKIN_05"),
    (12597, "CONSUME_009"),
    (12633, "PLSKILL_05"),
    (13047, "ENEMYBOOK_014"),
    (13169, "CLOAKSKIN_03"),
    (13810, "CLOAKSKIN_09"),
    (14134, "BODYSKIN_00"),
    (14276, "PLGROWTH_ATK_COMMON_03"),
    (14370, "CLOAKSKIN_DEFAULT"),
    (14381, "BODYSKIN_02"),
    (14445, "ENEMYBOOK_006"),
    (14467, "ENEMYBOOK_012"),
    (14487, "PLGROWTH_HP_KEY_01"),
    (14847, "DLC_BODYSKIN_00"),
    (15298, "DLC_NPCSKIN_05"),
    (15301, "ENEMYBOOK_022"),
    (15452, "CONSUME_027"),
    (15508, "PLGROWTH_ATK_COMMON_01"),
    (15658, "CONSUME_004"),
    (15668, "PLGROWTH_ONI_COMMON_03"),
    (16266, "DLC_BODYSKIN_01"),
    (16329, "CONSUME_001"),
    (16424, "PLGROWTH_ATK_COMMON_02"),
    (16477, "CLOAKSKIN_07"),
    (16480, "PLGROWTH_027"),
    (16820, "SWORDSKIN_06"),
    (16890, "CONSUME_025"),
    (16965, "SWORDSKIN_05"),
    (17135, "SWORDSKIN_03"),
    (17210, "CONSUME_003"),
    (17802, "SWORDSKIN_DEFAULT"),
    (18151, "STAGE100_ITEM004"),
    (18152, "BODYSKIN_05"),
    (18329, "CLOAKSKIN_10"),
    (19198, "CONSUME_021"),
    (19338, "PLSKILL_02"),
    (19411, "CONSUME_018"),
    (19861, "PLSKILL_01"),
    (20080, "CONSUME_008"),
    (20119, "DLC_NPCSKIN_02"),
    (20845, "ENEMYBOOK_018"),
    (20903, "DLC_NPCSKIN_07"),
    (21211, "ENEMYBOOK_003"),
    (21678, "DLC_SWORDSKIN_01"),
    (21723, "ENEMYBOOK_009"),
    (22003, "SWORDSKIN_04"),
    (22384, "ENEMYBOOK_013"),
    (22388, "VIRTUAL_ITEM_SKILLTREE"),
    (22649, "ENEMYBOOK_017"),
    (22774, "TREASUREMAP_01"),
    (22816, "PLSKILL_00"),
    (23169, "BODYSKIN_DEFAULT"),
    (23317, "DLC_CLOAKSKIN_01"),
    (23589, "ENEMYBOOK_016"),
    (24143, "BODYSKIN_03"),
    (24318, "CLOAKSKIN_11"),
    (24444, "ENEMYBOOK_010"),
    (24482, "PLGROWTH_029"),
    (25002, "STAGE209_ITEM000"),
    (25049, "CONSUME_023"),
    (25428, "DLC_NPCSKIN_01"),
    (25805, "ENEMYBOOK_002"),
    (26418, "DLC_SWORDSKIN_04"),
    (26615, "MEDICINE"),
    (26655, "CLOAKSKIN_05"),
    (26749, "DLC_NPCSKIN_00"),
    (27243, "TREASUREMAP_04"),
    (27248, "VIRTUAL_ITEM_TREASURE"),
    (27324, "CONSUME_007"),
    (27768, "SWORDSKIN_02"),
    (27860, "ENEMYBOOK_015"),
    (28035, "CONSUME_031"),
    (28160, "CLOAKSKIN_02"),
    (28336, "CONSUME_030"),
    (28559, "PLGROWTH_030"),
    (28576, "DLC_SWORDSKIN_02"),
    (28716, "CLOAKSKIN_13"),
    (28806, "CONSUME_005"),
    (28924, "BODYSKIN_06"),
    (29243, "DLC_GAUNTLETSKIN_00"),
    (29547, "CONSUME_017"),
    (29992, "DLC_SWORDSKIN_00"),
    (30419, "CLOAKSKIN_06"),
    (30505, "CLOAKSKIN_01"),
    (31281, "CLOAKSKIN_08"),
    (31352, "ENEMYBOOK_004"),
    (31493, "TREASUREMAP_03"),
    (31697, "CONSUME_010"),
    (32279, "CONSUME_002"),
    (32509, "BODYSKIN_01"),
    (32699, "SWORDSKIN_00"),
    (32727, "PLGROWTH_HP_COMMON_01"),
    (32093748, "PLGROWTH_013"),
    (32464588, "MEDICINE_BAG03_LV01"),
    (306689792, "STAGE100_ITEM003"),
    (311043712, "PLGROWTH_022"),
    (338378368, "STAGE204_ITEM001"),
    (474871936, "PLGROWTH_000"),
    (648391360, "MEDICINE_BAG03_LV02"),
    (700669120, "MEDICINE_BAG00"),
    (773190208, "PLGROWTH_020"),
    (808782848, "MEDICINE_BAG02_LV03"),
    (817697408, "PLGROWTH_011"),
    (1032730752, "MEDICINE_BAG02_LV02"),
    (1070175040, "MEDICINE_BAG05_LV02"),
    (1080394368, "PLGROWTH_003"),
    (1206092032, "STAGE100_ITEM002"),
    (1544132352, "PLGROWTH_001"),
    (1665598592, "PLGROWTH_023"),
    (1697319168, "PLGROWTH_019"),
    (1914396800, "MEDICINE_BAG05_LV03"),
    (2065609216, "PLGROWTH_015"),
];

/// `app.AmuletEnum.SERIES_Fixed`: `_Amulets[].SeriesId`.
pub const CHARM_SERIES: &[(i32, &str)] = &[
    (-2055656576, "RANBU_GAUGE_RED_BUFF"),
    (-2055518080, "RIKIDO_HEAL_BUFF"),
    (-1972128256, "SKILL_GAUGE_RED_BUFF"),
    (-1786341248, "SKILL_GAUGE_BUFF"),
    (-1476630528, "RIKIDO_DMG_BUFF"),
    (-1422146560, "ATTACK3_DMG_BUFF"),
    (-1316590080, "ATTACK4_DMG_BUFF"),
    (-1297274624, "INCINE_TIME_RED_BUFF"),
    (-1086777216, "SOULBOOST_TIME_BUFF"),
    (-1063346176, "RIKIDO_GAUGE_RED_BUFF"),
    (-986953408, "HEAL_BUFF"),
    (-817409728, "BOW_TAME_BUFF"),
    (-101436872, "REDSOUL_BUFF"),
    (-82133712, "SOULBOOST_GAUGE_BUFF"),
    (4638, "SKILL_GAUGE_NO_USE_RATE"),
    (6763, "SKILL_AND_ONI_GAUGE_BUFF"),
    (8738, "OTHER_AMULET_LV_UP"),
    (8878, "MIASMA_DMG_DEC"),
    (9061, "ALWAYS_REGENERATION"),
    (9575, "SPECIAL_SKILL_DAMAGE_UP"),
    (10733, "SOUL_ABSORB_BONUS_EASY"),
    (11331, "NORMAL_DMG_INC"),
    (13748, "RANDOM_SET_UP"),
    (14163, "DEBUFF_TIME_INC"),
    (16714, "DEBUFF_ATTACK_DMG"),
    (21703, "PURSUIT_UP"),
    (22226, "DEBUFF_EM_DMG_INC"),
    (22346, "GENERATE_SOUL_EASY"),
    (23381, "NO_USE_ITEM_RATE"),
    (102994864, "KAKUSEI_DMG_BUFF"),
    (157499808, "DMG_BUFF"),
    (193973104, "JUST_BUFF"),
    (254432400, "SOULBOOST_DMG_BUFF"),
    (367406080, "ISSEN_DMG_BUFF"),
    (618666944, "HP_GAUGE_RED_BUFF"),
    (691663040, "SKILL_DMG_BUFF"),
    (753474688, "FULLKAKUSEI_TIME_BUFF"),
    (1086087936, "BUIKAKUSEI_GAUGE_RED_BUFF"),
    (1181262208, "YELLOWSOUL_BUFF"),
    (1269819008, "SOUL_REL_BUFF"),
    (1280708096, "KAKUSEI_GAUGE_BUFF"),
    (1326566272, "RANBU_DMG_BUFF"),
    (1846584704, "HEALINGBOOST"),
    (2021962368, "RANBU_GAUGE_BUFF"),
    (2062614016, "BREAK_DMG_BUFF"),
];

/// `app.AchievementEnum.ID_Fixed`: `_Achievement[].FixedId`.
pub const ACHIEVEMENT: &[(i32, &str)] = &[
    (862, "ACHIEVEMENT_001"),
    (921, "ACHIEVEMENT_023"),
    (1180, "ACHIEVEMENT_020"),
    (2442, "ACHIEVEMENT_038"),
    (3644, "ACHIEVEMENT_012"),
    (3727, "ACHIEVEMENT_035"),
    (4368, "ACHIEVEMENT_009"),
    (6128, "ACHIEVEMENT_027"),
    (6718, "ACHIEVEMENT_034"),
    (7648, "ACHIEVEMENT_049"),
    (9095, "ACHIEVEMENT_010"),
    (9799, "ACHIEVEMENT_021"),
    (10482, "ACHIEVEMENT_022"),
    (11521, "ACHIEVEMENT_046"),
    (11528, "ACHIEVEMENT_039"),
    (11843, "ACHIEVEMENT_037"),
    (12637, "ACHIEVEMENT_050"),
    (12943, "ACHIEVEMENT_013"),
    (13124, "ACHIEVEMENT_043"),
    (13288, "ACHIEVEMENT_029"),
    (13368, "ACHIEVEMENT_041"),
    (14995, "ACHIEVEMENT_011"),
    (16835, "ACHIEVEMENT_018"),
    (17631, "ACHIEVEMENT_008"),
    (18334, "ACHIEVEMENT_014"),
    (20203, "ACHIEVEMENT_030"),
    (20503, "ACHIEVEMENT_024"),
    (20641, "ACHIEVEMENT_007"),
    (21763, "ACHIEVEMENT_051"),
    (21941, "ACHIEVEMENT_016"),
    (23210, "ACHIEVEMENT_031"),
    (23663, "ACHIEVEMENT_025"),
    (23760, "ACHIEVEMENT_005"),
    (23884, "ACHIEVEMENT_033"),
    (23909, "ACHIEVEMENT_015"),
    (24328, "ACHIEVEMENT_042"),
    (24335, "ACHIEVEMENT_052"),
    (24751, "ACHIEVEMENT_002"),
    (26160, "ACHIEVEMENT_040"),
    (26527, "ACHIEVEMENT_006"),
    (26866, "ACHIEVEMENT_032"),
    (26896, "ACHIEVEMENT_026"),
    (27639, "ACHIEVEMENT_028"),
    (28240, "ACHIEVEMENT_003"),
    (28309, "ACHIEVEMENT_004"),
    (28664, "ACHIEVEMENT_045"),
    (29030, "ACHIEVEMENT_048"),
    (29679, "ACHIEVEMENT_017"),
    (30036, "ACHIEVEMENT_047"),
    (30874, "ACHIEVEMENT_044"),
    (30924, "ACHIEVEMENT_019"),
    (31606, "ACHIEVEMENT_036"),
];

/// `app.MysteryDef.SUB_IDBit` masks: `ReleasedSubMysteryFlags`, the Lion
/// Dogs.
pub const SUB_MYSTERY: &[(u64, &str)] = &[
    (0x2, "STAGE100_00"),
    (0x4, "STAGE100_01"),
    (0x8, "STAGE100_02"),
    (0x10, "STAGE100_12"),
    (0x20, "STAGE203_02"),
    (0x40, "STAGE100_17"),
    (0x80, "STAGE100_18"),
    (0x100, "STAGE203_00"),
    (0x200, "STAGE209_03"),
    (0x400, "STAGE209_04"),
    (0x800, "STAGE209_05"),
    (0x1000, "STAGE211_00"),
    (0x2000, "STAGE211_01"),
    (0x4000, "STAGE211_02"),
    (0x8000, "STAGE100_03"),
    (0x10000, "STAGE100_06"),
    (0x20000, "STAGE100_10"),
    (0x40000, "STAGE100_09"),
    (0x80000, "STAGE100_14"),
    (0x100000, "STAGE100_13"),
    (0x200000, "STAGE201_00"),
    (0x400000, "STAGE209_02"),
    (0x800000, "STAGE100_04"),
    (0x1000000, "STAGE100_07"),
    (0x2000000, "STAGE100_19"),
    (0x4000000, "STAGE201_01"),
    (0x8000000, "STAGE100_05"),
    (0x10000000, "STAGE100_08"),
    (0x20000000, "STAGE100_11"),
    (0x40000000, "STAGE100_15"),
    (0x80000000, "STAGE100_20"),
    (0x100000000, "STAGE201_02"),
    (0x200000000, "STAGE203_01"),
    (0x400000000, "STAGE100_16"),
    (0x800000000, "STAGE209_00"),
    (0x1000000000, "STAGE209_01"),
];
/// The Lion Dogs: 36.
#[cfg(feature = "schemas")]
pub const LION_DOGS_TOTAL: usize = SUB_MYSTERY.len();
