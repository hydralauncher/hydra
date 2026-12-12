//! Name tables. Internal names were recovered by hashing candidate names (Insomniac CRC-32)
//! against the ids in the corpus; an id without a match keeps its raw value in the document.
//! Display names come from public guides (facts only) and are placed by table position where
//! the position is verified (see `unlock_display_name`).

/// Unlock categories, from the position of the id in the game's fixed progression table and
/// the counts the guides give (3 skill trees of 8, 9 Spider-Training skills, 19 suits plus a
/// default, 4 gadgets with 4 upgrades each, 13 visor mods, 14 suit mods). Suits also match the
/// suit item count of the hero inventory in every corpus save.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Category {
    SkillTree,
    Ability,
    ChallengeSkill,
    Suit,
    Gadget,
    VisorMod,
    SuitMod,
}

impl Category {
    pub(super) const ALL: [Category; 7] = [
        Category::SkillTree,
        Category::Ability,
        Category::ChallengeSkill,
        Category::Suit,
        Category::Gadget,
        Category::VisorMod,
        Category::SuitMod,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Category::SkillTree => "skill_tree",
            Category::Ability => "ability",
            Category::ChallengeSkill => "challenge_skill",
            Category::Suit => "suit",
            Category::Gadget => "gadget",
            Category::VisorMod => "visor_mod",
            Category::SuitMod => "suit_mod",
        }
    }

    /// Entries of the category in the progression table.
    pub(super) fn size(self) -> u32 {
        match self {
            Category::SkillTree => 24,
            Category::Ability => 26,
            Category::ChallengeSkill => 9,
            Category::Suit => 20,
            Category::Gadget => 20,
            Category::VisorMod => 13,
            Category::SuitMod => 14,
        }
    }
}

/// Entries in the progression table of every corpus save; the categories below assume it.
pub(super) const UNLOCK_TABLE_SIZE: usize = 126;

/// The category of the unlock at `index` of a 126-entry progression table: 0-23 skill trees,
/// 24-49 base abilities, 50-58 Spider-Training skills, 59-78 suits, 79-88 and 116-125
/// gadgets and their upgrades, 89-101 visor mods, 102-115 suit mods. Recovered names agree
/// (`VenomJumpPower` at 9, `UnseenForce` at 23, `WebShooter` at 79, `HoloDrone` at 84,
/// `GravityPull` at 121, `HealthOnHit` at 104).
pub(super) fn unlock_category(index: usize) -> Option<Category> {
    Some(match index {
        0..=23 => Category::SkillTree,
        24..=49 => Category::Ability,
        50..=58 => Category::ChallengeSkill,
        59..=78 => Category::Suit,
        79..=88 | 116..=125 => Category::Gadget,
        89..=101 => Category::VisorMod,
        102..=115 => Category::SuitMod,
        _ => return None,
    })
}

/// Unlock names recovered from the corpus (CRC-32 match).
pub(super) const UNLOCKS: [&str; 45] = [
    "AirMarshal",
    "AirTricks",
    "AirYank",
    "BunkerBuster",
    "CamoVenomTransfer",
    "ChargeJump",
    "CollateralDamage",
    "CombatSpreadTheLoveUpgrade",
    "ComboBooster",
    "Finishers",
    "FocusOnFinisher",
    "GADGET_IMPACT_CAPACITY I",
    "GADGET_IMPACT_CAPACITY II",
    "GADGET_IMPACT_RECHARGE II",
    "GhostStrike",
    "GravityPull",
    "GroundPoundDamage",
    "HealthOnHit",
    "HoloDrone",
    "LastStand",
    "PerfectDodgeKO",
    "PerfectHit",
    "Point Launch Boost",
    "QuickGlide",
    "QuickRecovery",
    "Reclaimer",
    "ScareTactics",
    "SpinCycle",
    "StealthStrike",
    "SurpriseAttack",
    "ThreatSensor",
    "ThrowRockets",
    "UnseenForce",
    "VenomBlastHoldPower",
    "VenomDashPower",
    "VenomHealthShield",
    "VenomJumpPower",
    "VenomOverclock",
    "VenomSmashUpgrade",
    "WeaponYankHeavy",
    "WeaponYankLight",
    "WeaponYankThrow",
    "WebShooter",
    "WebYankOpportunist",
    "WingedStriker",
];

/// `DistrictName` enum, in index order (the Remastered order; Miles Morales keeps the same
/// nine districts and the same table sizes).
pub(super) const DISTRICTS: [&str; 9] = [
    "midtown",
    "hells_kitchen",
    "greenwich_village",
    "chinatown",
    "financial_district",
    "harlem",
    "upper_east_side",
    "upper_west_side",
    "central_park",
];

/// Mission names (`SaveHash` of the mission nodes, `NameHash` of combat challenges and the
/// Spider-Training challenge ids). 37 of the 46 mission nodes are named.
pub(super) const MISSIONS: [&str; 39] = [
    "CHALLENGE_SC_BOSS_001",
    "CHALLENGE_SC_COMBAT_001",
    "CHALLENGE_SC_COMBAT_002",
    "CHALLENGE_SC_COMBAT_003",
    "CHALLENGE_SC_STEALTH_001",
    "CHALLENGE_SC_STEALTH_002",
    "CHALLENGE_SC_STEALTH_003",
    "CHALLENGE_SC_TRAVERSAL_001",
    "CHALLENGE_SC_TRAVERSAL_002",
    "CHALLENGE_SC_TRAVERSAL_003",
    "GP_A1_BRIDGE",
    "GP_A1_DINNER",
    "GP_A1_GANKE_INTRO",
    "GP_A1_MASS_TRANSIT",
    "GP_A1_MEET_PHIN",
    "GP_A1_ROXXON_PLAZA",
    "GP_A1_SPIDERTRAINING",
    "GP_A1_WINTERBREAK",
    "GP_A2_BELLYOFTHEBEAST",
    "GP_A2_CAPTURED",
    "GP_A2_HOMETOMOM",
    "GP_A2_KEEPFIGHTING",
    "GP_A2_OPERA",
    "GP_A2_PHIN_INVESTIGATE",
    "GP_A2_POSTCARD_INTRO",
    "GP_A2_PROWLER_INTRO",
    "GP_A3_FINALE",
    "GP_A3_HALLOFSCIENCE",
    "GP_A3_PROWLER_WRAP_UP",
    "OM_BASE_ECHO_GREENWICH",
    "OM_BASE_ECHO_UPPEREAST",
    "OM_BASE_ECHO_UPPERWEST_NORTH",
    "OM_POSTCARD_WRAP_UP",
    "OM_SH_BUSINESSES",
    "OM_SH_FEAST",
    "OM_SH_KINGSDAY",
    "OM_TIME_CAPSULE_WRAP_UP",
    "ROX Shootout",
    "UND Supply Theft",
];

/// Benchmark `SaveHash` names: the Remastered set plus the two camouflage benchmarks.
pub(super) const BENCHMARKS: [&str; 22] = [
    "BenchmarkActiveFinisher",
    "BenchmarkElectrifiedEnemy",
    "BenchmarkFreeFallDistance",
    "BenchmarkFullHealthKill",
    "BenchmarkInvisibleTakedown",
    "BenchmarkInvisibleTime",
    "BenchmarkParkourChain",
    "BenchmarkPerfectDodge",
    "BenchmarkPerfectHit",
    "BenchmarkPlummetingBot",
    "BenchmarkPointLaunch",
    "BenchmarkSwingKick",
    "BenchmarkSyncedThrow",
    "BenchmarkTripMineEnemy",
    "BenchmarkWallCornerSling",
    "BenchmarkWallRunDistance",
    "BenchmarkWallStickEnemy",
    "BenchmarkWallTopCrest",
    "BenchmarkWebStun",
    "BenchmarkWebThrowEnemy",
    "BenchmarkYankToAir",
    "BenchmarkYankToGround",
];

/// Trophy counters: `NameHash` name (CRC-32 match), the Steam achievement it tracks and the
/// count the achievement asks for. Each counter matches its achievement in every corpus
/// snapshot that has an achievement file (counter at or past the target exactly when the
/// achievement is unlocked). Titles and targets: the Steam global achievements page of app
/// 1817190 (facts only).
pub(super) const TROPHIES: [(&str, &str, Option<u32>); 8] = [
    ("CeilingTakedowns", "From the Rafters", Some(25)),
    ("CompetitiveSpirit", "Competitive Spirit", None),
    ("InvisibleTakedowns", "Invisible Spider", Some(50)),
    ("NeverGiveUp", "Never Give Up", None),
    ("StealthKills", "Nowhere to Hide", Some(100)),
    ("TrapKills", "Trapped", Some(50)),
    ("VenomTakedowns", "Overcharge", Some(100)),
    ("WallTakedown", "Climbing the Walls", Some(25)),
];

/// The three skill trees of eight skills, in table order. The boundaries are verified by the
/// recovered names (`WebYankOpportunist` 1, `CombatSpreadTheLoveUpgrade` 3, `FocusOnFinisher`
/// 5 in combat; `VenomJumpPower` 9, `VenomSmashUpgrade` 14, `LastStand` 15 in venom;
/// `UnseenForce` 23 in camouflage) and by the one New Game+-only skill each tree has
/// (6, 15, 23).
pub(super) const SKILL_TREES: [(&str, usize); 3] =
    [("combat", 0), ("venom", 8), ("camouflage", 16)];
pub(super) const SKILL_TREE_SIZE: usize = 8;

/// Display name of the unlock at `index` of the 126-entry table, where its position is
/// verified. Every list below follows the guide order and is pinned by several independent
/// checks that all agree:
///
/// - recovered internal names (for example `GhostStrike` 97, `HoloDrone` 84, `GravityPull` 121);
/// - each suit and the mod it grants are owned in exactly the same corpus saves (suit 61 with
///   suit mod 109, 63-112, 64-95, 65-97, 66-99, 67-111, 68-110, 69-114, 70-108, 75-98,
///   77-113), as the Ginx suit guide pairs them;
/// - the six New Game+ entries of the GamingBolt lists (Increased Capacity II, Fatal
///   Exception, Venom Recharge, Gravity Reach, Threat Sensors, Venom Shield) are exactly the
///   entries owned only in New Game+ saves (83, 88, 120, 125, 101, 115);
/// - the `TrapKills` trophy counter (Trapped: Remote Mine defeats) is non-zero exactly in the
///   saves that own entry 116;
/// - skills: the lowest level at which each skill is owned in the corpus matches the guide's
///   level for the entries named by level (Energy Syphon 3, Venom Rocket 16), and the three
///   New Game+-only skills are the only entries owned only in New Game+ saves.
///
/// Skills whose position the checks do not pin (2, 4, 10, 11, 16-22) and the 26 base
/// abilities stay unnamed. Entry 78 is a twentieth suit entry owned in every save; no guide
/// lists it.
///
/// Sources (facts only): TheSixthAxis skills guide and GamesHedge skills guide (skill names
/// and levels), GamePressure suit list (suit order), Ginx suit guide (suit unlocks and mods),
/// GamingBolt gadget upgrade, suit mod and visor mod guide (names, order, New Game+ entries).
pub(super) fn unlock_display_name(index: usize) -> Option<&'static str> {
    Some(match index {
        0 => "Energy Syphon",
        1 => "Web Yank Opportunist",
        3 => "Spread the Love",
        5 => "Final Countdown",
        6 => "Let's Go!",
        7 => "Gunslinger",
        8 => "Venom Smash",
        9 => "Venom Jump",
        12 => "Venom Dash Launcher",
        13 => "Venom Rocket",
        14 => "Miles Smash!",
        15 => "Bio-Electric Instincts",
        23 => "Unseen Force",
        50 => "Spin Cycle",
        51 => "Payback",
        52 => "Air Marshal",
        53 => "Point Launch Boost",
        54 => "Quick Recovery",
        55 => "Quick Zip",
        56 => "Silent Step",
        57 => "Scare Tactics",
        58 => "Surprise Attack",
        59 => "Sportswear Suit",
        60 => "Great Responsibility Suit",
        61 => "Homemade Suit",
        62 => "T.R.A.C.K. Suit",
        63 => "Animated Suit",
        64 => "Brooklyn Visions Academy Suit",
        65 => "Crimson Cowl Suit",
        66 => "S.T.R.I.K.E. Suit",
        67 => "The End Suit",
        68 => "Miles Morales 2099 Suit",
        69 => "Into the Spider-Verse Suit",
        70 => "Classic Suit",
        71 => "Uptown Pride Suit",
        72 => "Winter Suit",
        73 => "Miles Morales 2020 Suit",
        74 => "Programmable Matter Suit",
        75 => "Purple Reign Suit",
        76 => "Bodega Cat Suit",
        77 => "Spider-Training Suit",
        79 => "Web Shooters",
        80 => "Web Shooters: Increased Capacity I",
        81 => "Web Shooters: Improved Recharge Time",
        82 => "Web Shooters: Web Bomb",
        83 => "Web Shooters: Increased Capacity II",
        84 => "Holo Drone",
        85 => "Holo Drone: Tough Drone",
        86 => "Holo Drone: Increased Capacity",
        87 => "Holo Drone: Increased Duration",
        88 => "Holo Drone: Fatal Exception",
        89 => "Optic Triangulation",
        90 => "Perfect Sight",
        91 => "An Eye for Supplies",
        92 => "Eyes on Target",
        93 => "Residual Venom",
        94 => "Eyes in the Back of My Head",
        95 => "Trick Master",
        96 => "Untrackable",
        97 => "Ghost Strike",
        98 => "Reclaimer",
        99 => "Venom Overclock",
        100 => "Bam! Pow! Wham!",
        101 => "Threat Sensors",
        102 => "Unbreakable",
        103 => "Untouchable",
        104 => "Induction Mesh",
        105 => "Venom Momentum",
        106 => "Hidden Fury",
        107 => "Deep Pockets",
        108 => "Zap Slap",
        109 => "Power Pitcher",
        110 => "Venom Suppression Resistance",
        111 => "Steady Focus",
        112 => "Stronger Webs",
        113 => "Power Transfer",
        114 => "Vibe the Verse",
        115 => "Venom Shield",
        116 => "Remote Mine",
        117 => "Remote Mine: Live Wire",
        118 => "Remote Mine: Increased Capacity",
        119 => "Remote Mine: Raw Energy",
        120 => "Remote Mine: Venom Recharge",
        121 => "Gravity Well",
        122 => "Gravity Well: Increased Capacity",
        123 => "Gravity Well: Gravity Disarm",
        124 => "Gravity Well: Gravity Boost",
        125 => "Gravity Well: Gravity Reach",
        _ => return None,
    })
}

/// Loadout slot kinds, by slot index: slot 0 always holds a suit item, slots 1 and 2 suit
/// mods and slots 7 and 8 visor mods (each id is owned in exactly the saves that own an
/// unlock of that category). The other slots are empty in every corpus save.
pub(super) fn loadout_kind(slot: usize) -> Option<&'static str> {
    match slot {
        0 => Some("suit"),
        1 | 2 => Some("suit_mod"),
        7 | 8 => Some("visor_mod"),
        _ => None,
    }
}

/// Counted inventory items with an inferred name: the config id seen from the first minutes
/// of play is taken as Activity Tokens, the one that appears later (with the Underground
/// caches) as Tech Parts. Both are the only counted items in the 1..200 range.
pub(super) const ACTIVITY_TOKENS: u64 = 0x923d_fbb3_baac_c5d5;
pub(super) const TECH_PARTS: u64 = 0x823a_6e29_f278_5bd0;

/// Collectible type names where the placed counts and the unlocking mission agree with the
/// guides: 15 time capsules in the world (16 with the story one, from the Phin investigation
/// on), 34 Underground caches (35 with type 4's single cache), 8 postcards (after
/// `GP_A2_POSTCARD_INTRO`). Types 1 (7 placed, post-game) and 5 (5 placed) stay unnamed.
pub(super) fn collectible_kind(index: usize) -> Option<&'static str> {
    match index {
        2 => Some("time_capsules"),
        3 => Some("underground_caches"),
        6 => Some("postcards"),
        _ => None,
    }
}

/// Item config ids (asset ids the game fixes, the same in every player's save) and the index
/// of the unlock each stands for. Matched across the corpus saves; an id is listed only when
/// the match is unique:
///
/// - owned-with: exactly one unlock is owned in exactly the saves whose hero inventory holds
///   the id (59 ids, each seen in at least 4 saves);
/// - equipped-in: for an id seen in a loadout slot, exactly one unlock of the slot's category
///   (suit, suit mod, visor mod) is owned in exactly the saves that hold it (13 more ids).
///
/// Ids that tie between two or more unlocks stay unnamed. Sorted by id.
pub(super) const CONFIG_UNLOCKS: [(u64, u8); 72] = [
    (0x8133_8113_5a2c_c078, 52),
    (0x81bb_02b5_4b8b_8a60, 15),
    (0x8215_161a_1cff_cf66, 113),
    (0x8525_1f10_abc2_6385, 74),
    (0x873b_5fc6_e01d_0d8c, 80),
    (0x87b5_88e5_7a03_9ed9, 56),
    (0x88b1_be30_26ba_3e87, 119),
    (0x8957_b7cd_7ffa_fc8b, 82),
    (0x8969_65fe_fed2_0746, 95),
    (0x89ee_ea3f_75f6_f989, 60),
    (0x8aab_e8f7_ed1b_4985, 87),
    (0x8ab4_9e78_8411_73d8, 47),
    (0x8c10_999a_1ebf_9344, 16),
    (0x8c31_8e21_cad4_2d62, 17),
    (0x8cca_398c_6b79_52e3, 5),
    (0x8ce4_7108_d69d_6d05, 14),
    (0x8db2_d146_4f06_df98, 104),
    (0x8ea4_d5d9_05e8_079f, 21),
    (0x8f08_f9c2_4902_1a7b, 90),
    (0x8f69_dad9_732c_230d, 53),
    (0x8faf_6263_2e6c_c627, 20),
    (0x91c2_37a1_cb45_f658, 76),
    (0x9420_4d94_fca5_812e, 72),
    (0x9472_56b7_17ce_013c, 0),
    (0x9477_18d3_bd9d_dca0, 81),
    (0x952c_a4fd_5752_c10f, 91),
    (0x9664_cdeb_8997_ca47, 85),
    (0x966e_1cad_1fbe_1418, 49),
    (0x9680_d360_5e2d_1412, 77),
    (0x96b3_77c1_6329_c288, 18),
    (0x992d_64a1_ef75_4e0d, 94),
    (0x997a_c808_0bea_4c18, 60),
    (0x99b9_fe8f_c778_724e, 23),
    (0x9a22_e4a7_ad7c_2227, 103),
    (0x9aba_5065_19c6_b864, 97),
    (0x9bb4_3ae6_29d5_844b, 75),
    (0x9df3_273f_e012_a09d, 110),
    (0x9e49_97c9_841d_8a0c, 19),
    (0x9e68_570f_410e_ee9e, 6),
    (0x9e9c_4b93_3ab3_0b53, 93),
    (0x9eaf_09e1_27f1_45ca, 71),
    (0x9f40_d4d8_4326_3cb3, 116),
    (0x9f67_f0a0_8dfd_9d82, 50),
    (0xa05e_3fc0_8298_fd30, 4),
    (0xa3f4_e8a1_a910_317a, 9),
    (0xa4da_e0d7_c432_1b98, 76),
    (0xa5e4_8480_6323_8a1e, 99),
    (0xab1d_8339_0f26_71fb, 12),
    (0xabcf_0325_3b7f_4726, 105),
    (0xabdb_6660_1af4_efd9, 124),
    (0xac9a_a705_ecd3_5132, 67),
    (0xad8e_1ef4_4f28_0f5b, 116),
    (0xaf91_ae1b_629b_5767, 13),
    (0xb0fa_447f_70ce_374f, 84),
    (0xb203_f852_35fb_0af0, 74),
    (0xb28e_29a6_2a92_8f5d, 22),
    (0xb343_90b5_be77_d5cc, 70),
    (0xb4e7_fc15_eb0a_b8ae, 114),
    (0xb5ad_0191_ba29_052e, 102),
    (0xb687_ae45_2a51_34c3, 89),
    (0xb6f4_4f0b_9775_eeda, 92),
    (0xb829_06d6_926d_7d37, 84),
    (0xb91a_664f_5224_14ab, 109),
    (0xb96a_7ff4_32fd_7754, 42),
    (0xb98a_8260_666c_a2e6, 72),
    (0xba65_9ce7_9a98_8533, 3),
    (0xba91_fede_46bc_ceca, 108),
    (0xbb75_24c6_e062_6321, 7),
    (0xbc28_a07f_05a5_de69, 71),
    (0xbc5a_74a3_1bca_ced9, 111),
    (0xbceb_696a_ec2d_80b2, 107),
    (0xbffa_bec5_3bcc_759f, 106),
];

/// `CurrentSuit` ids and the suit unlock they stand for (equipped-with): across the corpus
/// each id is worn with a single loadout slot-0 suit item, in at least two saves, and that
/// item is named by `CONFIG_UNLOCKS`. Sorted by id.
pub(super) const CURRENT_SUITS: [(u64, u8); 7] = [
    (0x862b_46ec_6c4d_dcd0, 76),
    (0x94dc_ef9f_c150_a771, 60),
    (0x96ce_2742_6a7b_a3fc, 72),
    (0x9b0d_27b7_9fb4_5f3a, 77),
    (0xa22f_60bd_4024_63f6, 70),
    (0xa53b_473b_4cbc_f203, 71),
    (0xbed6_9865_0413_aa96, 75),
];

fn lookup(table: &[(u64, u8)], id: u64) -> Option<usize> {
    table
        .binary_search_by_key(&id, |(key, _)| *key)
        .ok()
        .and_then(|at| table.get(at))
        .map(|(_, index)| usize::from(*index))
}

/// Unlock index of an item config id (see `CONFIG_UNLOCKS`).
pub(super) fn config_unlock(id: u64) -> Option<usize> {
    lookup(&CONFIG_UNLOCKS, id)
}

/// Suit unlock index of a `CurrentSuit` id (see `CURRENT_SUITS`).
pub(super) fn current_suit_unlock(id: u64) -> Option<usize> {
    lookup(&CURRENT_SUITS, id)
}
