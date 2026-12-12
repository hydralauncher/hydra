//! Marvel's Spider-Man 2 (PC, Steam app 2651280).
//!
//! Files: `slot<N>-autosave.save`, `slot<N>-manual-<M>.save` (plus `.backupNN` copies, which
//! are older autosaves and are skipped) and the account-wide `prefs-autosave.save`, all in
//! `Documents/Marvel's Spider-Man 2/<user id>/`. Each is a DAT1 container (version 9, no
//! checksum) with one `Systems` tree per section: a map from the CRC-32 of a system name to
//! `{ SaveName, SaveData { Type, Obj } }`. Every field of interest is self-describing, so
//! this module only picks fields by name.
//!
//! Hash-keyed maps (collectible types, crime types, challenges, collectible instances) are
//! resolved by hashing names: either names the save itself spells out (reward and activity
//! ids) or the short lists below, all checked against the production corpus.
//!
//! Item config ids (the CRC-64 asset ids of `XP`, `SkillPoint` and the currency items) and
//! the district order were checked against the corpus; the item ids also appear in the
//! no-licence `data/catalogue.json` of github.com/jkk442/sm2-save-editor-site. Facts only.
//!
//! The hero's inventories (`HeroSystem.InventoryActors[].Inventories[]`) hold the owned items
//! by config asset id: perks (skills, suit tech, suit and visor mods and gadget upgrades are
//! all perks), slotted abilities, gadgets (`WeaponItemPrius`) and suits
//! (`VanityLoadoutItemPrius` with `Owned`). The equip inventory also holds the four ability
//! slots per hero (`PerHeroEquips`), the gadgets on the four face buttons
//! (`FaceButtonWeapons`) and the mods in the stat slots (`StatSlots`); the vanity-equip
//! inventory holds the suit each hero wears (`EquipmentByGroup`). Character groups:
//! `kCharacter1` Peter, `kCharacter2` Miles, `kCharacter3` Venom (its abilities are all
//! Venom's). Config names, and the hero each config is for, are facts from the
//! same no-licence catalogue (its `name` and `valid_characters`; no code or text copied); 87
//! of them were also confirmed independently by hashing `configs/equipment/<name>.config`.
//! An asset id is the CRC-64 (reflected ECMA-182 polynomial, seeded with the polynomial, no
//! final xor) of the lower-case asset path, shifted right by 2 with the top bit set.
//!
//! Achievement state files found in the snapshot (`achievements.ini` with `[name]` sections
//! holding `Achieved` and `UnlockTime`, or `achievements.json` with `{name: {earned,
//! earned_time}}`) are read as well.
//!
//! Fog-of-war map areas are keyed by 64-bit ids that are not name hashes and that no public
//! table lists, so they stay unnamed.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::bytes::strip_bom;
use crate::formats::insomniac_dat1::{Dat1, Object, Value, key_number, name_hash, snake_case};
use crate::source::SaveFile;

pub const GAME: crate::Game = crate::Game {
    slug: "marvels-spider-man-2",
    contract_version: 1,
    steam_app_ids: &["2651280"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// The second section holds the fog of war and destructibles.
const WORLD_SECTION: u32 = 0x3892_5ec8;

/// Base levels stop at 60; Ultimate Levels (NG+ only) add up to 9 more.
const BASE_MAX_LEVEL: i64 = 60;

/// District index used by `DistrictData`, `DistrictCompletionCount` and
/// `DistrictProgressionTierRewarded`. Derived from the Spider-Bot instance names
/// (`Midtown_01`, ...) found in each district's list. Indices 9 and 10 are always empty.
const DISTRICTS: [Option<&str>; 16] = [
    Some("midtown"),
    Some("hells_kitchen"),
    Some("greenwich"),
    Some("chinatown"),
    Some("financial_district"),
    Some("harlem"),
    Some("upper_east_side"),
    Some("upper_west_side"),
    Some("central_park"),
    None,
    None,
    Some("astoria"),
    Some("downtown_queens"),
    Some("little_odessa"),
    Some("williamsburg"),
    Some("downtown_brooklyn"),
];

/// `TypeSaveData` keys are the CRC-32 of these names.
const COLLECTIBLE_TYPES: [(&str, &str); 6] = [
    ("SpiderBots", "spider_bots"),
    ("Photos", "photo_ops"),
    ("Sandman", "sandman_memories"),
    ("ProwlerTech", "prowler_stashes"),
    ("Mysterium", "mysteriums"),
    ("TechCrates", "tech_crates"),
];

/// Crime type keys of `CrimePrefabActorSystem` are the CRC-32 of these enum names.
const CRIME_TYPES: [&str; 30] = [
    "kArmoredTruck",
    "kArmsDeal",
    "kAssault",
    "kBreakIn",
    "kCarChaseInProgress",
    "kCultistArson",
    "kCultistBranding",
    "kCultistSymbiote",
    "kCultistTanker",
    "kHelpCivilian",
    "kInitialAlly",
    "kKravenAmbush",
    "kKravenBeastPatrol",
    "kKravenBlockade",
    "kKravenChase",
    "kKravenDelivery",
    "kKravenJeep",
    "kKravenOutposted",
    "kKravenRiverPatrol",
    "kKravenVsSymbiote",
    "kKravenVtol",
    "kOnFootReinforcementCriminals",
    "kSpawnSymbiote",
    "kSymbioteBusAssault",
    "kSymbiotePatrol",
    "kSymbioteRescueCaptive",
    "kSymbioteRusher",
    "kSymbioteStoreFront",
    "kVehicleChaseCriminals",
    "kVehicleReinforcementCriminals",
];

/// `ItemConfigHash` of the general inventory items that carry a balance.
const ITEM_XP: u64 = 0xaa40_6aad_7f3c_6c12;
const ITEM_SKILL_POINT: u64 = 0xa647_bf58_3174_13f1;
const ITEM_TECH_PARTS: u64 = 0xa28b_fe32_1d99_8759;
const ITEM_RARE_TECH_PARTS: u64 = 0x8968_8422_aa24_2a27;
const ITEM_CITY_TOKENS: u64 = 0x87a9_d5e7_fbea_0d25;
/// Internally `Currency_Suit_Core`; the game shows it as Hero Tokens.
const ITEM_HERO_TOKENS: u64 = 0xb47b_e0d6_9cc9_c98a;
const ITEM_SYMBIOTE_REMNANTS: u64 = 0x8b33_3e27_0120_a204;

/// Achievement files past this size are not read; a full one is about 5 KB.
const MAX_ACHIEVEMENT_BYTES: u64 = 1024 * 1024;
/// The Steam version has 43 achievements (the full list written to `achievements.json`).
const MAX_ACHIEVEMENTS: usize = 43;

/// Perk, ability, gadget and suit config names by asset id, with the hero each is for
/// (facts from the jkk442 catalogue, see the module comment).
const CONFIG_NAMES: [(u64, &str, Option<&str>); 356] = [
    (0x8042_74c8_6454_6a1f, "WebShooter", Some("mary_jane")),
    (0x8082_1d0d_e936_2106, "Trip Wire", Some("both")),
    (0x80dd_90a3_c28c_634e, "DirectionalYank", None),
    (
        0x8168_19ce_093a_a216,
        "GADGET_SONIC_BURST_GOLDEN_SKIN",
        None,
    ),
    (0x81ab_1a4f_fff6_c04c, "PeterParker1", Some("peter")),
    (0x81b5_2df3_95d4_7f7e, "i30_Miles_ITSV_Suit", Some("miles")),
    (
        0x81f6_64a2_3cd6_a10b,
        "i30_Peter_Hooded_Scarlet_Suit",
        Some("peter"),
    ),
    (0x81f7_12ed_e549_d669, "SwingMomentumBoost_1", None),
    (
        0x81f8_f632_89d0_aec1,
        "IronLaunch_StatusSpread",
        Some("peter"),
    ),
    (0x8226_88ae_b677_b5bf, "LeapOffBounce", Some("both")),
    (0x8243_f456_6b22_bfd1, "Focused", None),
    (0x824d_cc99_fa0b_413c, "ConcussionBurst", Some("both")),
    (0x8276_27f2_a542_5dc2, "Miles Morales Body2", Some("miles")),
    (0x8280_6ebf_ce4e_7b3d, "StrongerParry", Some("both")),
    (0x8297_9c70_0157_cb1d, "Ground_Strike", None),
    (0x82b6_ea79_5c08_aaf6, "AerialEscapades", Some("both")),
    (
        0x82e3_bd36_a745_e154,
        "i30_Miles_Family_Suit",
        Some("miles"),
    ),
    (0x82eb_5b74_4c6c_8042, "Item", None),
    (0x8341_9255_b00a_7253, "Tough", None),
    (0x835c_5aeb_18e6_6ac5, "i30_FFHStealth_Suit", Some("peter")),
    (0x8369_ea4b_0743_939a, "Efficient", None),
    (0x836b_f8a8_7845_b3ac, "Encoded", Some("miles")),
    (0x8399_9ce3_cac1_526e, "GADGET_IMPACT_CAPACITY", None),
    (0x83f5_335b_af03_b855, "i30_Wraith_Suit", Some("peter")),
    (0x8400_07cf_ac66_d881, "GADGET_WEB_SHOOTER_WEB_CHUNK", None),
    (0x842e_2ae6_c0aa_b19e, "Iron Whiplash", Some("peter")),
    (0x842f_a6fa_8475_c675, "GADGET_SONIC_BURST_SHOCKWAVE", None),
    (0x8437_0d4b_4c4d_113e, "LifeLink", None),
    (0x8445_c6ee_f6c8_6c75, "i30_Peter_Fluro", Some("peter")),
    (0x8449_6d39_6a08_63ba, "Storm Bringer", Some("miles")),
    (0x8465_347a_909a_bade, "i30_WebbedBlack_Suit", Some("peter")),
    (0x8472_1246_b24e_bcc7, "ChargeJumpFastCharge", None),
    (0x848e_5a57_a4c9_38df, "GravityField", Some("both")),
    (0x84a4_0088_b64e_75ed, "WebBomb", Some("mary_jane")),
    (0x84a9_5c41_1a4e_8a0d, "BenchmarkCombatAbility", None),
    (0x84c2_e3d4_29cb_d885, "BlueVenomThunderClap", Some("miles")),
    (0x8505_27ff_12c0_f064, "Crossbow", None),
    (
        0x8535_446e_9860_86f6,
        "i30_Miles_Crimson_Suit",
        Some("miles"),
    ),
    (
        0x8543_3361_2535_8e7b,
        "i30_Miles_Kraven_Suit",
        Some("miles"),
    ),
    (0x855d_7316_ea03_3552, "Miles Morales Body2", Some("miles")),
    (
        0x861c_8277_d420_50a8,
        "StormBringerShockAndAwe",
        Some("miles"),
    ),
    (0x866c_89d2_1db9_d27b, "2099Suit", Some("peter")),
    (
        0x8672_4372_dbee_e691,
        "i30_Miles_Anniversary_Suit",
        Some("miles"),
    ),
    (0x8683_ecc7_2e7b_70b1, "BenchmarkLaunchOff", None),
    (
        0x86a4_0c2b_8c21_1f7b,
        "GADGET_WEB_GRABBER_INCREASE_RANGE",
        None,
    ),
    (0x86c8_d3b5_5cb4_7400, "Iron Chain Strike", Some("peter")),
    (0x8712_e98f_d065_1521, "i30_Kraven_Suit", Some("peter")),
    (
        0x8782_97a9_f98e_6cda,
        "GADGET_RICOCHET_WEB_KINETIC_TRANSLATION",
        None,
    ),
    (0x87c0_692e_5496_3479, "Venom Punch", Some("miles")),
    (
        0x87c7_10f3_f6e9_80fd,
        "i30_Peter_Hellfire_Suit",
        Some("peter"),
    ),
    (0x87e9_8520_f025_8ca7, "i30_Miles_Gift_Suit", Some("miles")),
    (0x8808_d693_4979_d19e, "TestGrenade", None),
    (0x8856_ae00_8be6_fa16, "ScareTactics", None),
    (0x8861_ec13_f965_a036, "FinisherGadgetGrab", Some("both")),
    (0x886b_e6cd_986a_a755, "i30_Miles_2099_Suit", Some("miles")),
    (0x88a3_0ed7_583b_78f9, "i30_Miles_2020_Suit", Some("miles")),
    (0x88db_7ed7_3834_e9e8, "TentaclePunch", Some("peter")),
    (0x8933_615b_ad23_d8de, "BounceUp", Some("both")),
    (0x8958_5f6d_398e_3df4, "Rifle", None),
    (0x897d_8574_784a_562a, "WebBlast", Some("both")),
    (0x8991_9f63_8239_21cc, "Item", None),
    (0x89ba_eeca_c067_f8f6, "FocusedParry", None),
    (0x89c0_f906_a88c_c529, "Apunkalyptic", Some("peter")),
    (0x8a38_b4f1_8a1f_0a85, "CultistIncinerator", None),
    (0x8a69_2590_bf86_edaa, "AntiVenom_Suit", Some("peter")),
    (
        0x8a6a_cbc5_242c_d428,
        "AirCounterPerfectDodge",
        Some("both"),
    ),
    (0x8a7e_4be8_8116_1cf7, "GADGET_SONIC_BURST_CAPACITY", None),
    (0x8b20_1668_7125_4898, "Momoko_Suit", Some("peter")),
    (0x8b48_6ddc_442e_9d2e, "SmokeGrenade", Some("both")),
    (0x8b84_4da8_2108_866f, "SymbioteSurge", Some("peter")),
    (0x8b91_ddb2_9abc_9c2b, "Iron Rush", Some("peter")),
    (0x8bca_5e35_4779_e22b, "Agimat", Some("miles")),
    (
        0x8c0e_6ded_3aad_5bd7,
        "SymbioteSurge_PowerSpike",
        Some("peter"),
    ),
    (
        0x8c8d_5d30_18de_a3e0,
        "MegaVenomBlastSelfCare",
        Some("miles"),
    ),
    (0x8cd9_1181_c347_f25d, "BenchmarkThrasher", None),
    (0x8d40_210f_de3c_2911, "ScienceMinigameItem", Some("both")),
    (0x8d6d_95f1_2f2f_dc03, "BioSiphon", Some("miles")),
    (0x8da5_a37e_82a3_bfc9, "Photo Gadget MJ", Some("other")),
    (0x8dd7_061c_5c8d_9f5a, "Stone_Monkey", Some("peter")),
    (
        0x8e7d_0b70_013c_0e75,
        "Benchmark_webshooter_recharge_2",
        None,
    ),
    (
        0x8ea4_1ded_54cc_22bc,
        "i30_Miles_Hellfire_Suit",
        Some("miles"),
    ),
    (0x8eb3_38c4_31d5_0651, "i30_Superior_Suit", Some("peter")),
    (0x8f80_32bd_9c35_f402, "VenomJump_Mastery", Some("miles")),
    (0x8fc7_9323_3b1e_25cc, "IronRush_Tornado", Some("peter")),
    (
        0x909c_66d7_41ea_e1c7,
        "i30_Miles_Evolve_Damaged_Suit",
        Some("miles"),
    ),
    (0x90ca_e726_98ae_5ff3, "RageWebShooter", Some("peter")),
    (0x9107_76d7_1878_7a92, "Swing_Kick_Combo", None),
    (0x910b_6bfa_24a8_f3e6, "PeterParker1", Some("peter")),
    (0x9118_f674_31e6_8a1d, "Tentacle Yank", Some("peter")),
    (0x9122_85d7_b534_0a90, "PerfectDodgeCooldown", Some("both")),
    (0x9126_2d3f_7d20_e0ae, "2099Suit", Some("peter")),
    (0x916b_1fa2_dc7d_8ac3, "ParryDisarmLight", Some("both")),
    (0x9173_e57b_2e5c_764f, "Item", None),
    (0x91a9_e78c_4154_606c, "Photo Gadget", Some("both")),
    (0x91d1_3ae5_40b0_6a33, "MaryJane1", Some("mary_jane")),
    (0x91e5_6be8_4127_2859, "LifeLink", None),
    (0x921b_1607_12e8_a897, "i30_Peter_Fly_Suit", Some("peter")),
    (
        0x9230_73ab_c3a7_17b7,
        "i30_Miles_UptownPride_Suit",
        Some("miles"),
    ),
    (0x9230_b125_b55a_4109, "GadgetProc", None),
    (0x9292_304a_53cd_8bb9, "AllSeeing", None),
    (0x92d6_767f_4ecc_1577, "SlingshotLaunch", None),
    (0x92f4_1e59_6251_1c54, "Wall_Thrash", None),
    (0x932a_e428_d6c9_6aca, "GooSlam", Some("venom")),
    (
        0x934a_72f9_053e_a5d4,
        "MegaVenomBlastBeaconOfMight",
        Some("miles"),
    ),
    (0x9362_8d70_73ae_5542, "GADGET_WEBSHOOTER_UPGRADES", None),
    (0x93d5_cddc_57c4_0b2e, "MaryJane1", Some("mary_jane")),
    (0x9402_c4b4_8adc_cc3f, "i30_Arachknight_Suit", Some("peter")),
    (0x9410_0746_beed_7905, "PeterParker1", Some("peter")),
    (
        0x9428_79b3_e43c_2250,
        "GADGET_SPIDER_ROCKETS_EXTRA_ROCKETS",
        None,
    ),
    (
        0x948c_0ca6_45f8_f995,
        "DistractionLureWeapon",
        Some("other"),
    ),
    (0x949b_a109_16a1_6717, "PeterParker1", Some("peter")),
    (0x94b8_c7cf_aef3_9a52, "Grounded", None),
    (0x94c0_c2ab_4ae5_3ff4, "Venom Dash", Some("miles")),
    (0x94cf_5b6a_8fc1_e747, "Double_Takedown", None),
    (0x950f_8c59_a7a7_8a3a, "WebShooter", Some("both")),
    (
        0x9523_97cd_a7f0_6a66,
        "GADGET_SPIDER_ROCKETS_HEAVY_KNOCKUP",
        None,
    ),
    (0x953a_b63d_5ba9_b5c3, "ChargeJump", None),
    (
        0x955d_5e45_8f31_a83e,
        "i30_Miles_Latinx_Suit",
        Some("miles"),
    ),
    (
        0x956b_1306_5389_382d,
        "GADGET_SPIDERROCKETS_CAPACITY_2",
        None,
    ),
    (0x9574_2e90_55b7_75d3, "Rifle", None),
    (0x95b9_9775_2e62_b987, "GroundMeleeDamage", None),
    (
        0x95d5_d65a_271f_3cfb,
        "GADGET_WEB_SHOOTER_GOLDEN_SKIN",
        None,
    ),
    (0x95f0_05eb_f04d_3689, "TheBestDefense", None),
    (0x95f3_f3f8_9da8_7ac3, "Rifle", None),
    (0x95f9_aa54_1e1a_b723, "Venom Jump", Some("miles")),
    (0x9613_fa85_eeef_8f2c, "Goonami", Some("venom")),
    (
        0x9621_6c79_37d7_bd7b,
        "i30_Miles_SpiderCat_Suit",
        Some("miles"),
    ),
    (0x9646_ac9a_8294_089a, "GoingCritical", Some("miles")),
    (
        0x96b5_cc98_7b23_49c9,
        "DistractionLureWeapon",
        Some("other"),
    ),
    (0x96cf_9952_f3b7_2010, "SymbioteStrike", Some("peter")),
    (
        0x96ee_8e56_d2d9_9d79,
        "i30_Miles_Evolve_Suit",
        Some("miles"),
    ),
    (
        0x96f3_6da3_66a1_7a04,
        "GADGET_WEB_GRABBER_GOLDEN_SKIN",
        None,
    ),
    (0x9712_84bc_89fd_79fa, "VenomPunch_WallSlam", Some("miles")),
    (0x9722_47e3_5a31_6fef, "AirLauncher", Some("peter")),
    (0x97c2_410b_72fd_16ea, "FloorIsLava", None),
    (0x97d6_27fe_fed3_ead4, "GADGET_WEB_GRABBER_REMIX", None),
    (
        0x97df_5fdc_56f8_9e0c,
        "GADGET_SPIDER_ROCKETS_EXTRA_ROCKETS",
        None,
    ),
    (0x97ea_8bef_7bd9_a479, "Rifle", None),
    (
        0x9805_e026_c55b_5f53,
        "i30_Miles_PurpleRain_Suit",
        Some("miles"),
    ),
    (0x9845_de95_0df6_15fb, "Item", None),
    (0x986d_f96d_f4a6_b9e2, "BonusAirDamage", None),
    (
        0x9882_00e0_37ae_151d,
        "i30_Miles_LifeStory_Suit",
        Some("miles"),
    ),
    (0x98a6_50ff_566d_65fe, "ResidualVenomRemix", Some("miles")),
    (0x98bf_be68_dee4_c9b8, "Venom Smash", Some("miles")),
    (0x98f7_19cd_1f51_ad1a, "Venom Loadout", Some("venom")),
    (
        0x9936_eef4_acf9_38a3,
        "i30_Miles_WhatIf_Suit",
        Some("miles"),
    ),
    (0x9a10_ac36_fe83_105e, "i30_NWH_Hybrid_Suit", Some("peter")),
    (
        0x9a46_910e_7094_eda1,
        "ChainLightning_PowerOverwhelming",
        Some("miles"),
    ),
    (
        0x9a4e_48cb_52f4_aa23,
        "i30_Miles_Mysterio_Suit",
        Some("miles"),
    ),
    (0x9a50_9734_e207_9608, "ElectricWeb", Some("both")),
    (0x9a6f_9fc6_f31b_d574, "25_century_suit", Some("peter")),
    (0x9b48_24a9_9c13_3275, "ClassicSuit", Some("peter")),
    (0x9b5a_4c9f_946c_2103, "AirSwap", Some("both")),
    (0x9b6b_f5fe_4dd8_879e, "FiredUp", Some("both")),
    (0x9bad_8033_d8ff_8b9c, "i30_Peter_Motochic", Some("peter")),
    (0x9c22_c9fa_5227_53f3, "Recycler", None),
    (0x9c49_745c_088d_5006, "ClassicSuit", Some("peter")),
    (0x9c4f_9cd5_83e4_2829, "Iron Web Launch", Some("peter")),
    (
        0x9cac_ee69_825f_a55d,
        "i30_Miles_ITSVCape_Suit",
        Some("miles"),
    ),
    (0x9d2b_58fc_91f9_ea54, "i30_Miles_End_Suit", Some("miles")),
    (
        0x9d31_ea12_429b_d524,
        "Miles Morales Street Clothes",
        Some("miles"),
    ),
    (
        0x9d47_47b4_0a0d_a5a0,
        "BlueVenomChainLightning",
        Some("miles"),
    ),
    (0x9d5e_56a3_6d76_4de9, "BlackSuit", Some("peter")),
    (0x9e46_b514_7b1c_d24a, "Rifle", None),
    (0x9e47_e2ee_4aa0_94a9, "Auranita", Some("peter")),
    (0x9e4f_39ae_4e52_c3fe, "AntiVenomTempest", Some("peter")),
    (0x9e9a_f5f6_f848_6724, "SlingshotFastCharge", None),
    (
        0x9e9e_ee04_8d40_7064,
        "SymbioteSurge_DontResist",
        Some("peter"),
    ),
    (0x9eaa_59b8_b973_cda1, "Tokusatsu", Some("miles")),
    (
        0x9eae_e087_e7a3_3927,
        "SymbioteSurge_ReadyToGlow",
        Some("peter"),
    ),
    (0x9f25_3c9a_5f12_4388, "PointLaunchBoost", None),
    (0x9f45_2a3d_6601_3461, "ConfidenceBoost", None),
    (0x9f4e_2ed4_1c8f_335e, "ReinforcedFiber", None),
    (0x9f70_ebde_ddf5_a5a4, "Iron Spider Barrage", Some("peter")),
    (0x9f87_d9b0_9f65_c1cf, "i30_Amazing_Suit", Some("peter")),
    (0x9f89_48fc_3c80_7ef7, "PeterParker1", Some("peter")),
    (0x9f92_2296_ed58_07f7, "Item", None),
    (
        0x9fac_6259_8a28_7c8d,
        "i30_Miles_ShadowSpider_Suit",
        Some("miles"),
    ),
    (0x9fbc_023e_6509_37fc, "Panther_Suit", Some("miles")),
    (0x9ff6_0226_3b1d_9d41, "TentaclePunch_Slam", Some("peter")),
    (0xa027_a864_0b91_acc8, "UltimateAssist", None),
    (0xa045_be3d_997d_c5c4, "ParryAmped", Some("both")),
    (0xa05a_fb3a_f5ce_d55f, "Tactical", Some("peter")),
    (
        0xa061_6113_e318_3374,
        "i30_IronSpiderArmor_Suit",
        Some("peter"),
    ),
    (0xa0a9_6cef_af7c_f0fb, "HeavyLifting", None),
    (0xa16e_63e1_4230_b1c1, "GADGET_RICOCHET_WEB_WEB_PUNCH", None),
    (
        0xa19d_ecff_da11_9983,
        "i30_Miles_Symbiote_Suit",
        Some("miles"),
    ),
    (
        0xa1bd_d518_64f4_38ee,
        "GADGET_SPIDER_ROCKETS_EXTRA_ROCKETS",
        None,
    ),
    (0xa1bf_a45b_086e_e16c, "Crossbow", None),
    (0xa1e7_9e52_d018_ca7c, "GADGET_WEB_GRABBER_HEAVE_HO", None),
    (
        0xa218_f705_d702_4e93,
        "IronBarrage_IronImpact",
        Some("peter"),
    ),
    (0xa234_b2c2_c815_7d97, "i31_Miles_Animated", Some("miles")),
    (
        0xa259_a6cc_3cc3_a751,
        "SymbioteSurge_AlienHarmony",
        Some("peter"),
    ),
    (0xa274_7bf6_3f91_5bab, "Biomechanical", Some("miles")),
    (0xa2d6_5d59_de1d_5e4a, "Taser", Some("mary_jane")),
    (0xa37e_0966_16d6_5fbf, "Taurin_Suit", Some("miles")),
    (0xa38c_89e4_c0fe_3c2a, "Peter Parker Young 1", Some("peter")),
    (0xa3a7_7847_d24a_9cb3, "Static_Boom", Some("miles")),
    (0xa3b5_c57d_ab06_eb41, "PeopleSucker", Some("peter")),
    (0xa3f9_0188_b16f_f0ad, "GADGET_SONIC_BURST_LURE", None),
    (
        0xa420_e668_a629_c559,
        "i30_Miles_Strike_Suit",
        Some("miles"),
    ),
    (0xa426_9198_b94c_29fe, "WebLine", None),
    (0xa452_5483_2795_8b96, "SpiderRockets", Some("both")),
    (0xa45b_2461_8094_95bf, "GADGET_WEB_GRABBER_BOMBARD", None),
    (0xa4c1_25c5_b355_69cc, "WingsuitDrag", None),
    (0xa4cc_e7af_6f1b_8d80, "Crossbow", None),
    (0xa515_df6c_442d_afa8, "i20_Peter_LastStand", Some("peter")),
    (0xa583_d66a_7b8a_da36, "Nova_Boost", Some("miles")),
    (
        0xa666_36fe_5ad4_21eb,
        "i30_Miles_SportsWear_Suit",
        Some("miles"),
    ),
    (0xa698_28e9_2561_9e5d, "WebBomb", Some("both")),
    (0xa6b5_2407_03aa_8028, "BlueVenomNova", Some("miles")),
    (0xa723_7ea8_6d26_1d69, "BenchmarkWebThrow", None),
    (0xa761_af80_4169_c5f2, "PeterParker1", Some("peter")),
    (0xa784_1384_8917_688c, "Technical", None),
    (0xa79c_6631_5b44_dd09, "Item", None),
    (0xa7fd_8e4f_88b8_7bea, "ParryWebbed", Some("both")),
    (0xa842_513a_8b2b_5eeb, "PeterParker1", Some("peter")),
    (0xa8a2_67f8_72ff_58d2, "Item", None),
    (0xa8e1_4599_ded2_e3fd, "SpikeBall", Some("peter")),
    (0xa936_fd5d_81b4_04d7, "Tentacle_Yank_Moar", Some("peter")),
    (
        0xa959_5dd7_f8fe_f84d,
        "MegaVenomBlastSelfCare",
        Some("miles"),
    ),
    (0xa973_ff90_ccb2_b1e1, "MaryJane1", Some("mary_jane")),
    (0xa974_b915_d318_44cb, "BenchmarkComboReward", None),
    (0xa9a8_2ace_78c0_a40c, "RicochetWeb", Some("both")),
    (
        0xaa2d_d770_aa68_c7fc,
        "GADGET_SPIDERROCKETS_CAPACITY_1",
        None,
    ),
    (0xaa37_1e41_74c6_880c, "LeadSoles", None),
    (0xaa97_09bc_61ea_5db7, "PeterParker1", Some("peter")),
    (0xaad1_30b4_e612_7aeb, "Item", None),
    (0xaaee_5966_d7f9_0f1a, "MegaVenomBlast", Some("miles")),
    (0xab29_147c_25e4_d269, "Garron", Some("miles")),
    (0xab2a_82a4_b970_6638, "WebFocus", None),
    (0xab67_5343_05da_6ae0, "Rifle", None),
    (
        0xab6d_8030_5291_5183,
        "i30_Miles_Updated_Suit",
        Some("miles"),
    ),
    (0xab8f_5c4a_037f_bb6e, "Punk", Some("peter")),
    (0xabc7_16bb_2895_4935, "StrongerWebs", None),
    (0xabc9_ef98_0d64_f316, "SwingLoop", None),
    (0xabef_5202_0140_9d81, "WingsuitLift", None),
    (0xabf2_e11b_0150_13ab, "i30_Miles_Metro_Suit", Some("miles")),
    (0xac32_3891_7d79_5c07, "Savvy", None),
    (0xac67_a75f_267a_4bbf, "Reduced Beetle Damage Perk", None),
    (0xac6e_099e_a855_9a09, "i30_Miles_Knull_Suit", Some("miles")),
    (0xac9e_1bff_7513_a98f, "Rifle", None),
    (0xacde_db26_e230_2200, "SymbioteSuit", Some("peter")),
    (0xacf7_8e30_98c2_73f0, "QuickRecovery", None),
    (0xacff_0940_e53c_5887, "i30_Miles_ProMa_Suit", Some("miles")),
    (0xad01_2889_6639_ab86, "Item", None),
    (0xad1b_9480_537a_ee45, "i30_NWH_Suit", Some("peter")),
    (0xad21_9179_4957_831c, "Makeshift", Some("peter")),
    (0xad69_68ce_9ac1_102a, "i30_Amazing2_Suit", Some("peter")),
    (0xad6d_75f5_dc28_fb54, "Miles Morales Body2", Some("miles")),
    (0xad7b_19e7_c763_e94c, "Item", None),
    (0xadcb_375f_a3cf_e0bb, "LeapOffPlus", None),
    (0xadfc_403c_ac06_f9be, "MaryJane1", Some("mary_jane")),
    (0xae16_da63_4b5b_f1d8, "VenomSmash_Jolt", Some("miles")),
    (0xae1a_6869_8d30_be9c, "BenchmarkOffTheWall", None),
    (0xae2b_3fa8_64a0_d311, "GADGET_RICOCHET_WEB_POTENCY", None),
    (0xae2e_79af_53c2_1b38, "Crossbow", None),
    (0xaea0_800c_43a9_dbf4, "Shield Drone", Some("both")),
    (0xaea3_00cc_9d43_c11a, "MaryJane1", Some("mary_jane")),
    (0xaea9_8d78_6d0a_aa47, "Trip Wire", Some("mary_jane")),
    (
        0xaef4_74f5_5403_6694,
        "GADGET_SONIC_BURST_MINE_DEPLOY",
        None,
    ),
    (0xaf0a_c808_a074_3469, "IronRush_Quake", Some("peter")),
    (0xaf20_fdb5_4bf0_cc8e, "Spike_Ball_Range", Some("peter")),
    (
        0xaf72_3d5a_bb08_424e,
        "AntiVenom_Damaged_Suit",
        Some("peter"),
    ),
    (0xaf83_2756_618e_a9f9, "Reduced Fire Damage Perk", None),
    (
        0xafaf_b899_138c_b433,
        "i30_Miles_Shield_Suit",
        Some("miles"),
    ),
    (0xafc0_c5c3_0b9c_0631, "Red_Spectre", Some("miles")),
    (0xafce_e044_22ac_0198, "Reduced Symbiote Damage Perk", None),
    (0xb046_59c4_6de6_8e96, "BenchmarkBlackbird", None),
    (
        0xb05b_26a4_73bd_e29e,
        "SymbioteStrike_GooTrain",
        Some("peter"),
    ),
    (0xb0e2_7db3_bbb9_818a, "SUIT_ITSVNOIR", Some("peter")),
    (0xb0e4_56b3_e0b9_ecf8, "MaryJane1", Some("mary_jane")),
    (0xb10e_5b4b_3d14_bde9, "MaryJane1", Some("mary_jane")),
    (0xb128_ffcb_968d_b933, "AntiVenomBomb", Some("peter")),
    (
        0xb13b_cf06_f8dd_f1a4,
        "Benchmark_webshooter_recharge_1",
        None,
    ),
    (
        0xb171_c283_b527_460b,
        "Photo Gadget (Auto Aim Mode)",
        Some("peter"),
    ),
    (0xb177_196a_ab6d_a557, "ThrowRockets", None),
    (0xb1c0_ed57_6de6_ea8f, "i30_CivilWar_Suit", Some("peter")),
    (0xb1ed_2cb9_cbc6_4292, "LifeLink", None),
    (
        0xb240_febc_b4a2_8235,
        "i30_Miles_Harlem_Suit",
        Some("miles"),
    ),
    (0xb274_0f2b_9093_7351, "Grounded", None),
    (0xb276_9135_b14d_0d19, "BenchmarkAirLauncher", None),
    (0xb28e_f44e_c77a_3bc0, "WingsuitSteering", None),
    (0xb3c3_b8f1_bc31_a434, "WebBlast", Some("mary_jane")),
    (0xb409_8afc_81c3_edfb, "Power Jump", Some("both")),
    (0xb413_cef3_158e_abe0, "i30_Miles_Ginga_Suit", Some("miles")),
    (0xb434_b378_47d7_efa7, "Item", None),
    (0xb45d_901b_df32_617c, "Item", None),
    (0xb4d7_1f1b_af46_5645, "Traversal Trick Charge", None),
    (0xb505_6fb3_95bf_c74f, "Rifle", None),
    (0xb525_a295_f2ac_b771, "SwingKickDamage", None),
    (0xb530_e203_d53c_652c, "Power Dash", Some("both")),
    (0xb58f_834a_6e68_062a, "WebShooter", None),
    (0xb593_aa0a_b6a6_0095, "WebSnatch", Some("both")),
    (0xb5c0_09d7_cda0_3e0d, "Scarlet", Some("peter")),
    (
        0xb5e1_c195_3b7e_acb4,
        "i30_ClassicBlack_Suit",
        Some("peter"),
    ),
    (0xb613_3dd1_2cc8_8825, "MaryJane1", Some("mary_jane")),
    (0xb645_bd00_bbc4_c5ed, "i30_LifeStory_Suit", Some("peter")),
    (0xb6ab_8e20_3387_642f, "Advanced Suit", Some("peter")),
    (0xb6c5_c279_a896_d94b, "TentaclePunch", Some("peter")),
    (0xb6f4_4f0b_9775_eeda, "Hero_Mod_Visor_EyesOnTarget", None),
    (0xb734_7d4f_2623_360b, "VenomDash_DoubleDash", Some("miles")),
    (0xb757_2af2_78ea_b1fb, "i30_NewF4_Suit", Some("peter")),
    (0xb760_003d_456b_9392, "i30_Miles_ATSV_Suit", Some("miles")),
    (0xb773_1a02_9342_24cb, "WebFX", None),
    (0xb780_58f8_a2db_4bd8, "SonicShotgun", Some("mary_jane")),
    (0xb7b4_399c_d396_4237, "ProwlerTechReward", Some("miles")),
    (
        0xb7b8_35c1_5f15_884c,
        "i30_Miles_DarkAges_Suit",
        Some("miles"),
    ),
    (0xb7cc_7cf8_4d85_0fe9, "Item", None),
    (0xb7e2_6367_d692_a3e2, "Web_Whip_Pitch", None),
    (0xb831_c2f4_1264_5de2, "GADGET_RICOCHET_WEB_WEB_PUNCH", None),
    (0xb8bb_f379_a68f_a0d0, "MCUSuit", Some("peter")),
    (0xb8c7_10fe_0291_60d2, "Reduced Fire Damage Perk 2", None),
    (
        0xb937_bab1_19ca_4dd6,
        "GADGET_SONIC_BURST_MINE_DEPLOY",
        None,
    ),
    (0xb96b_acdc_696e_e095, "IronShock_Overload", Some("peter")),
    (0xb995_9097_d806_e357, "ShockerBlast", Some("both")),
    (
        0xb9ce_cb80_2385_43ad,
        "IronBarrage_BruteForce",
        Some("peter"),
    ),
    (0xb9da_25db_e232_18ab, "ComboKing", None),
    (
        0xb9f5_86ba_328b_b251,
        "i30_Miles_Animated_Suit",
        Some("miles"),
    ),
    (0xba21_4c00_41d7_d5b2, "WingsuitDiveBoost", None),
    (0xba2b_42c1_f4a8_fee2, "Hailey", Some("other")),
    (0xba48_5d99_c372_adda, "TargetAcquisition", None),
    (0xba4a_02b4_5d9b_d104, "Reduced Symbiote Damage Perk", None),
    (0xba68_2b47_f21e_c14e, "WebStriker", None),
    (0xbad8_dcaf_961f_cbef, "i30_Webbed_Suit", Some("peter")),
    (
        0xbb41_fb87_fa29_9be6,
        "GADGET_RICOCHET_WEB_GOLDEN_SKIN",
        None,
    ),
    (
        0xbba6_efd8_afff_781f,
        "MegaVenomBlastRecharge",
        Some("miles"),
    ),
    (0xbbc8_f75f_c02e_c0d4, "Flashlight", Some("mary_jane")),
    (0xbbdd_dbca_f9f1_5b51, "Rifle", None),
    (
        0xbc05_4037_1fdb_7efe,
        "GADGET_RICOCHET_WEB_SPLIT_SHOT",
        None,
    ),
    (0xbc20_972f_ab2d_c7c5, "PeterParker1", Some("peter")),
    (0xbc41_5d78_9268_8108, "Crossbow", None),
    (0xbc46_538a_b3e8_76d2, "i30_Advanced_Suit", Some("peter")),
    (0xbc5f_f224_8f87_c0d6, "WebThrow", None),
    (0xbc63_439f_c5f3_29c3, "WebFX", None),
    (0xbcb4_1689_85b9_4dc7, "i30_NWHBlack_Suit", Some("peter")),
    (0xbd14_da80_01b1_5c3d, "Iron Shock", Some("peter")),
    (0xbd35_072d_7e01_14f0, "LifeLink", None),
    (0xbd7d_00bd_d77e_f8bc, "DirectionalYankSlam", None),
    (0xbd84_e99b_d1cd_5b10, "MCU_FFH", Some("peter")),
    (
        0xbdc6_885d_b4fe_7954,
        "GADGET_WEB_SHOOTER_SPLASH_ZONE",
        None,
    ),
    (0xbdf9_d238_213b_9178, "KnockoutCooldown", Some("both")),
    (0xbe68_f127_db03_7ff3, "i30_Miles_Fresh_Suit", Some("miles")),
    (0xbe6f_6603_b545_ad2b, "MaryJane1", Some("mary_jane")),
    (0xbe97_a6a2_eb12_e6bd, "PeterParker1", Some("peter")),
    (
        0xbe9a_2915_338b_e121,
        "i30_Miles_Advanced_Suit",
        Some("miles"),
    ),
    (
        0xbea7_5417_96d1_9a7d,
        "GADGET_SPIDER_ROCKETS_GOLDENSKIN",
        None,
    ),
    (0xbeb1_d69b_1ca8_29b8, "SwingMomentumBoost_1", None),
    (0xbee3_2d05_c33c_2bb9, "FocusedParry", None),
    (0xbef0_2d90_1fc7_4f2b, "SonicBurst", Some("both")),
    (0xbf25_bbe9_ed3a_1df6, "TetherWeb", Some("both")),
    (
        0xbf3b_b358_722b_15d7,
        "GADGET_WEB_SHOOTER_SPLASH_ZONE",
        None,
    ),
    (
        0xbf4e_9aea_d0f0_57ea,
        "i20r_Peter_Spiderverse",
        Some("peter"),
    ),
    (0xbf93_8539_162d_36c4, "Venom Mega Blast", Some("miles")),
    (0xbfb0_022f_898d_2f3b, "CornerTether", None),
    (
        0xbfd5_50d8_158b_beca,
        "i30_Miles_Classic_Suit",
        Some("miles"),
    ),
];

/// Reward-name prefixes that group side content. Order matters: the first match wins.
const ACTIVITY_GROUPS: [(&str, &str); 19] = [
    ("GP_A", "main_story"),
    ("BASE_HUNTER_", "hunter_bases"),
    ("BLIND_HUNTER_", "hunter_blinds"),
    ("SYMBIOTE_NEST_", "symbiote_nests"),
    ("MYSTERIO_", "mysterio_challenges"),
    ("FALCON_CHASE_", "flame_chases"),
    ("FNSM_", "fnsm_requests"),
    ("BVA_", "brooklyn_visions"),
    ("OW_EMF_", "emf_experiments"),
    ("OW_EMILYMAY_", "emf_experiments"),
    ("WRAITH_", "unidentified_targets"),
    ("HARLEM_", "harlem_cultural_museum"),
    ("OW_PHOTO_", "collectible_wrap_ups"),
    ("OW_PROWLERTECH_", "collectible_wrap_ups"),
    ("OW_SAND_", "collectible_wrap_ups"),
    ("OW_SPIDERBOT_", "collectible_wrap_ups"),
    ("SYMBIOTE_BASE_", "symbiote_nests"),
    ("Benchmark", "benchmarks"),
    ("k", "crime_firsts"),
];

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    slots: Vec<Slot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile: Option<Profile>,
    /// Steam achievement state written next to the game, when the snapshot has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    achievements: Option<Achievements>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Achievements {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    file: String,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["ini", "json"])))]
    format: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 43)))]
    unlocked: u32,
    /// Unlocked achievements by Steam API name, in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 43)))]
    entries: Vec<Achievement>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Achievement {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[ -~]{1,64}$")))]
    id: String,
    /// Unix seconds. The PC release is 2025-01-30; 2020-01-01 to 2100 is a sanity window
    /// for wrong clocks.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_577_836_800_u64, max = 4_102_444_800_u64))
    )]
    unlocked_at: Option<u64>,
}

/// An item config asset id, with its name and hero when the catalogue knows them.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct ConfigRef {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    id: String,
    /// Internal config name (`LifeLink`, `i30_Miles_ITSV_Suit`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[ -~]{1,64}$")))]
    name: Option<&'static str>,
    /// The hero the config is for.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["peter", "miles", "both", "mary_jane", "venom", "other"])))]
    hero: Option<&'static str>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Equipment {
    /// Per hero: the suit worn and the four combat ability slots.
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    heroes: Vec<HeroEquipment>,
    /// Gadgets on the four face buttons of the gadget wheel.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    gadgets: Vec<GadgetSlot>,
    /// Suit and visor mods in the stat slots, empty slots left out.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    mods: Vec<ConfigRef>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct HeroEquipment {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["peter", "miles", "venom", "character_4"])))]
    hero: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    suit: Option<ConfigRef>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    abilities: Vec<AbilitySlot>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct AbilitySlot {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4)))]
    slot: u32,
    ability: ConfigRef,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct GadgetSlot {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["square", "triangle", "circle", "cross"])))]
    button: &'static str,
    gadget: ConfigRef,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Profile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    new_game_plus_unlocked: Option<bool>,
    /// The game-complete popup was seen in the main menu, i.e. the story was finished once.
    #[serde(skip_serializing_if = "Option::is_none")]
    game_complete_seen: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 31)))]
    last_slot: Option<u32>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 31)))]
    slot: u32,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["autosave", "manual"])))]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    manual_index: Option<u32>,
    integrity: Integrity,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100.0)))]
    completion_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 360_000_000)))]
    playtime_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 360_000_000)))]
    speedrun_time_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    new_game_plus: Option<NewGamePlus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    difficulty: Option<Difficulty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hero: Option<Hero>,
    #[serde(skip_serializing_if = "Option::is_none")]
    currencies: Option<Currencies>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inventory: Option<Inventory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    equipment: Option<Equipment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    story: Option<Story>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 13)))]
    activities: Vec<ActivityGroup>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    collectibles: Vec<Collectible>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 14)))]
    districts: Vec<District>,
    #[serde(skip_serializing_if = "Option::is_none")]
    crimes: Option<Crimes>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    challenges: Vec<Challenge>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    awards: Vec<Award>,
    #[serde(skip_serializing_if = "Option::is_none")]
    map: Option<Map>,
    #[serde(skip_serializing_if = "Option::is_none")]
    landmarks: Option<Counted>,
    #[serde(skip_serializing_if = "Option::is_none")]
    entitlements: Option<Entitlements>,
    #[serde(skip_serializing_if = "Option::is_none")]
    podcasts: Option<Podcasts>,
}

/// `PodcastSystem`: one `PlayedState` per episode. State 7 is taken as played: its count
/// rises with playtime to the full list while state 4 falls to 0.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Podcasts {
    // The list holds 42 episodes in every corpus file; 100 is a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    played: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    total: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Integrity {
    /// The format has no checksum or signature; this is always false.
    #[cfg_attr(feature = "schemas", schemars(extend("const" = false)))]
    checksum_present: bool,
    /// DAT1 container version: 8 for Remastered, 9 for Spider-Man 2.
    #[cfg_attr(feature = "schemas", schemars(range(min = 9, max = 9)))]
    container_version: u32,
    /// The header's total size equals the file length.
    size_matches: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    sections_out_of_bounds: u32,
    /// How many of the expected systems decoded.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    systems_found: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct NewGamePlus {
    active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    unlocked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    count: Option<u64>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Difficulty {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["friendly_neighborhood", "friendly", "amazing", "spectacular", "ultimate"])))]
    overall: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["friendly_neighborhood", "friendly", "amazing", "spectacular", "ultimate"])))]
    enemy_damage: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["friendly_neighborhood", "friendly", "amazing", "spectacular", "ultimate"])))]
    enemy_health: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["friendly_neighborhood", "friendly", "amazing", "spectacular", "ultimate"])))]
    stealth_awareness: Option<&'static str>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Hero {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 69)))]
    level: Option<i64>,
    /// Levels past 60, earned in New Game+.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    ultimate_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    xp: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    skill_points_unspent: Option<u64>,
    /// The hero in control at the save point.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["peter", "miles", "mary_jane", "other"])))]
    active_hero: Option<&'static str>,
    /// Spider Assault energy (0-300 in the corpus).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 300.0)))]
    spider_assault_energy: Option<f64>,
    /// The suit the objective system restores for Peter (`PeteSuit`).
    #[serde(skip_serializing_if = "Option::is_none")]
    equipped_suit_peter: Option<ConfigRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    equipped_suit_miles: Option<ConfigRef>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Currencies {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    tech_parts: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    rare_tech_parts: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    city_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    hero_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    symbiote_remnants: Option<u64>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Inventory {
    /// Owned suits (vanity loadouts) in the unlocked-items inventory.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 130)))]
    suits_owned: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    suit_styles_owned: u32,
    /// Skills, suit tech and gadget upgrades: the game stores all three as perks.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 250)))]
    perks_owned: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 40)))]
    abilities_owned: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 30)))]
    gadgets_owned: u32,
    /// Item counts by item type (`PerkItemPrius`, ...), raw type names.
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 64, "propertyNames" = {"pattern": "^[A-Za-z0-9_]{1,64}$"}, "additionalProperties" = {"type": "integer", "minimum": 0, "maximum": 1000})))]
    by_type: BTreeMap<String, u32>,
    /// Owned perks, distinct, in id order: skills, suit tech, suit and visor mods and gadget
    /// upgrades (`GADGET_*`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 250)))]
    perks: Vec<ConfigRef>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 40)))]
    abilities: Vec<ConfigRef>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 30)))]
    gadgets: Vec<ConfigRef>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 130)))]
    suits: Vec<ConfigRef>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Story {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["act_1", "act_2", "act_3", "post_game"])))]
    act: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    campaign: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    checkpoint: Option<String>,
    /// Main missions whose completion reward was granted at least once.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 40)))]
    main_missions_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 40)))]
    main_missions_total: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 40), inner(regex(pattern = r"^GP_A[A-Za-z0-9_]{0,60}$")))
    )]
    completed_main_missions: Vec<String>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct ActivityGroup {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["hunter_bases", "hunter_blinds", "symbiote_nests", "mysterio_challenges", "flame_chases", "fnsm_requests", "brooklyn_visions", "emf_experiments", "unidentified_targets", "harlem_cultural_museum", "collectible_wrap_ups", "benchmarks", "crime_firsts"])))]
    group: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    total: u32,
    /// Each activity of the group by its reward name, in name order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 100)))]
    entries: Vec<ActivityEntry>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct ActivityEntry {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[ -~]{1,64}$")))]
    id: String,
    completed: bool,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Collectible {
    #[serde(rename = "type")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^(spider_bots|photo_ops|sandman_memories|prowler_stashes|mysteriums|tech_crates|\d{1,20})$"
        ))
    )]
    kind: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 250)))]
    collected: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 250)))]
    discovered: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 250)))]
    total: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct District {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["midtown", "hells_kitchen", "greenwich", "chinatown", "financial_district", "harlem", "upper_east_side", "upper_west_side", "central_park", "astoria", "downtown_queens", "little_odessa", "williamsburg", "downtown_brooklyn"])))]
    district: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    crimes_completed: Option<u64>,
    /// District completion reward tier, 0-3.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    progression_tier: Option<u64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    collectibles: Vec<Collectible>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Crimes {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    completed: u64,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    by_type: Vec<CrimeType>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct CrimeType {
    #[serde(rename = "type")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    kind: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    completed: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    spawned: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    last_engaged_level: Option<u64>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Challenge {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    best_score: i64,
    /// 0 none, 1 bronze, 2 silver, 3 gold.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    tier: u64,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Award {
    /// The Steam achievement API name (`AllPhotoLocations`, ...).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    progress: i64,
    unlocked: bool,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Map {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 27_594)))]
    revealed_cells: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 27_594)))]
    total_cells: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100.0)))]
    revealed_percent: f64,
    #[cfg_attr(feature = "schemas", schemars(length(max = 14)))]
    areas: Vec<MapArea>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct MapArea {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 27_594)))]
    revealed_cells: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 27_594)))]
    total_cells: u64,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Counted {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    discovered: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    on_map: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    total: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Entitlements {
    #[serde(skip_serializing_if = "Option::is_none")]
    digital_deluxe: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preorder: Option<bool>,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut slots: Vec<(Option<i64>, Slot)> = Vec::new();
    let mut profile = None;
    let mut achievements: Option<Achievements> = None;
    for file in files {
        let name = file.file_name();
        if name == "achievements.ini" || name == "achievements.json" {
            let Ok(bytes) = file.read_prefix(MAX_ACHIEVEMENT_BYTES) else {
                continue;
            };
            let parsed = if name.ends_with(".ini") {
                achievements_ini(&bytes, &file.relative_path)
            } else {
                achievements_json(&bytes, &file.relative_path)
            };
            if let Some(parsed) = parsed {
                let better = achievements
                    .as_ref()
                    .is_none_or(|current| parsed.entries.len() > current.entries.len());
                if better {
                    achievements = Some(parsed);
                }
            }
            continue;
        }
        let Some(stem) = name.strip_suffix(".save") else {
            continue;
        };
        if stem == "prefs-autosave" {
            let bytes = file
                .read_prefix(crate::formats::insomniac_dat1::MAX_FILE_BYTES)
                .ok()?;
            profile = read_profile(&bytes, &file.relative_path).or(profile);
            continue;
        }
        let Some((slot, manual_index)) = slot_kind(stem) else {
            continue;
        };
        let Ok(bytes) = file.read_prefix(crate::formats::insomniac_dat1::MAX_FILE_BYTES) else {
            continue;
        };
        let Some(parsed) = read_slot(&bytes, &file.relative_path, slot, manual_index) else {
            continue;
        };
        // Two copies of one file (two account folders): keep the newest.
        match slots.iter_mut().find(|(_, s)| s.file == parsed.file) {
            Some(existing) if existing.0 < file.modified_at_ms => {
                *existing = (file.modified_at_ms, parsed)
            }
            Some(_) => {}
            None => slots.push((file.modified_at_ms, parsed)),
        }
    }
    let achievements = achievements.filter(|a| !a.entries.is_empty());
    if slots.is_empty() && profile.is_none() && achievements.is_none() {
        return None;
    }
    let mut slots: Vec<Slot> = slots.into_iter().map(|(_, slot)| slot).collect();
    slots.sort_by_key(|a| (a.slot, a.manual_index));
    serde_json::to_value(Document {
        slots,
        profile,
        achievements,
    })
    .ok()
}

/// `[name]` sections with `Achieved=1` and `UnlockTime`; `[SteamAchievements]` only lists them.
fn achievements_ini(bytes: &[u8], file: &str) -> Option<Achievements> {
    let text = std::str::from_utf8(strip_bom(bytes)).ok()?;
    let mut entries: Vec<Achievement> = Vec::new();
    let mut current: Option<(&str, bool, Option<u64>)> = None;
    let finish = |current: Option<(&str, bool, Option<u64>)>, entries: &mut Vec<Achievement>| {
        if let Some((id, true, time)) = current {
            push_achievement(entries, id, time);
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if let Some(section) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            finish(current.take(), &mut entries);
            current = (section != "SteamAchievements").then_some((section, false, None));
            continue;
        }
        let (Some(entry), Some((key, value))) = (current.as_mut(), line.split_once('=')) else {
            continue;
        };
        match key.trim() {
            "Achieved" => entry.1 = value.trim() == "1",
            "UnlockTime" => entry.2 = value.trim().parse().ok(),
            _ => {}
        }
    }
    finish(current.take(), &mut entries);
    Some(Achievements {
        file: file.to_owned(),
        format: "ini",
        unlocked: u32::try_from(entries.len()).ok()?,
        entries,
    })
}

/// `{name: {earned, earned_time}}`.
fn achievements_json(bytes: &[u8], file: &str) -> Option<Achievements> {
    let value: serde_json::Value = serde_json::from_slice(strip_bom(bytes)).ok()?;
    let mut entries = Vec::new();
    for (id, state) in value.as_object()? {
        if state.get("earned").and_then(serde_json::Value::as_bool) == Some(true) {
            let time = state.get("earned_time").and_then(serde_json::Value::as_u64);
            push_achievement(&mut entries, id, time);
        }
    }
    Some(Achievements {
        file: file.to_owned(),
        format: "json",
        unlocked: u32::try_from(entries.len()).ok()?,
        entries,
    })
}

fn push_achievement(entries: &mut Vec<Achievement>, id: &str, time: Option<u64>) {
    let valid = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| (0x20..0x7f).contains(&b));
    if !valid || entries.len() >= MAX_ACHIEVEMENTS || entries.iter().any(|a| a.id == id) {
        return;
    }
    entries.push(Achievement {
        id: id.to_owned(),
        unlocked_at: time.filter(|t| (1_577_836_800..=4_102_444_800).contains(t)),
    });
}

/// `slot1-autosave` and `slot1-manual-0`.
fn slot_kind(stem: &str) -> Option<(u32, Option<u32>)> {
    let (slot, rest) = stem.strip_prefix("slot")?.split_once('-')?;
    let slot = slot.parse().ok()?;
    match rest {
        "autosave" => Some((slot, None)),
        _ => Some((slot, Some(rest.strip_prefix("manual-")?.parse().ok()?))),
    }
}

/// System name to its `SaveData.Obj`.
fn systems<'o, 'a>(objects: &'o [Object<'a>]) -> HashMap<&'a str, &'o Object<'a>> {
    let mut out = HashMap::new();
    for root in objects.iter().filter_map(|object| object.object("Systems")) {
        for system in root.objects() {
            let data = system
                .object("SaveData")
                .and_then(|data| data.object("Obj"));
            if let (Some(name), Some(data)) = (system.str("SaveName"), data) {
                out.entry(name).or_insert(data);
            }
        }
    }
    out
}

fn read_profile(bytes: &[u8], file: &str) -> Option<Profile> {
    let dat1 = Dat1::parse(bytes)?;
    let objects = dat1.objects_padded();
    let systems = systems(&objects);
    let prefs = systems.get("GamePrefsFile")?;
    Some(Profile {
        file: file.to_owned(),
        new_game_plus_unlocked: prefs.bool("NewGamePlusUnlocked"),
        game_complete_seen: prefs.bool("ViewedGameCompletePopupInLobby"),
        last_slot: prefs
            .str("LastSlot")
            .and_then(|slot| slot.strip_prefix("kSlot"))
            .and_then(|n| n.parse().ok()),
    })
}

fn read_slot(bytes: &[u8], file: &str, slot: u32, manual_index: Option<u32>) -> Option<Slot> {
    let dat1 = Dat1::parse(bytes)?;
    let objects = dat1.objects_padded();
    let systems = systems(&objects);
    let get = |name: &str| systems.get(name).copied();
    let names = NameTable::from_systems(&systems);

    let save_file = get("SaveFile");
    let integrity = Integrity {
        checksum_present: false,
        container_version: dat1.version,
        size_matches: dat1.size_matches(),
        sections_out_of_bounds: u32::try_from(dat1.sections_out_of_bounds).unwrap_or(u32::MAX),
        systems_found: u32::try_from(systems.len()).unwrap_or(u32::MAX),
    };

    let items = general_items(get("HeroSystem"));
    let level = get("HeroSystem")
        .and_then(|hero| hero.i64("DisplayLevel"))
        .filter(|level| *level > 0);
    let hero = get("HeroSystem").map(|hero_system| Hero {
        level,
        ultimate_level: level.map(|level| (level - BASE_MAX_LEVEL).max(0)),
        xp: items.get(&ITEM_XP).copied(),
        skill_points_unspent: items.get(&ITEM_SKILL_POINT).copied(),
        active_hero: active_hero(get("ObjectiveSystem"), hero_system),
        spider_assault_energy: hero_system.f64("SpiderAssaultEnergy").map(round1),
        equipped_suit_peter: equipped_suit(get("ObjectiveSystem"), "PeteSuit"),
        equipped_suit_miles: equipped_suit(get("ObjectiveSystem"), "MilesSuit"),
    });
    let currencies = get("HeroSystem").map(|_| Currencies {
        tech_parts: items.get(&ITEM_TECH_PARTS).copied(),
        rare_tech_parts: items.get(&ITEM_RARE_TECH_PARTS).copied(),
        city_tokens: items.get(&ITEM_CITY_TOKENS).copied(),
        hero_tokens: items.get(&ITEM_HERO_TOKENS).copied(),
        symbiote_remnants: items.get(&ITEM_SYMBIOTE_REMNANTS).copied(),
    });

    let new_game_plus = save_file.and_then(|save| {
        Some(NewGamePlus {
            active: save.bool("NewGamePlus")?,
            unlocked: save.bool("NewGamePlusUnlocked"),
            count: save.u64("NewGamePlusCount"),
        })
    });
    let difficulty = get("DifficultySystem").map(|system| Difficulty {
        overall: system.str("Difficulty").and_then(difficulty_name),
        enemy_damage: system
            .str("EnemyDamageDifficulty")
            .and_then(difficulty_name),
        enemy_health: system
            .str("EnemyHealthDifficulty")
            .and_then(difficulty_name),
        stealth_awareness: system
            .str("StealthAwarenessDifficulty")
            .and_then(difficulty_name),
    });

    let rewards = rewards(get("ProgressionRewardSystem"));
    let story = get("ObjectiveSystem").map(|objectives| story(objectives, save_file, &rewards));
    let activities = activity_groups(&rewards);
    let (collectibles, districts) = collectibles(get("CollectibleSystemGame"));

    let mut out = Slot {
        file: file.to_owned(),
        slot,
        kind: if manual_index.is_some() {
            "manual"
        } else {
            "autosave"
        },
        manual_index,
        integrity,
        completion_percent: save_file
            .and_then(|save| save.f64("GamePercent"))
            .and_then(completion_percent),
        playtime_seconds: get("DevstatsSegmentSystem").and_then(playthrough_seconds),
        speedrun_time_seconds: get("SpeedrunTimeKeeper")
            .and_then(|system| system.f64("SpeedrunTime"))
            .and_then(seconds),
        new_game_plus,
        difficulty,
        hero,
        currencies,
        inventory: get("HeroSystem").map(inventory),
        equipment: get("HeroSystem").and_then(equipment),
        story,
        activities,
        collectibles,
        districts,
        crimes: get("CrimePrefabActorSystem").map(crimes),
        challenges: get("ChallengeSystem")
            .map(|system| challenges(system, &names))
            .unwrap_or_default(),
        awards: get("AwardSystem").map(awards).unwrap_or_default(),
        map: fog_of_war(&dat1),
        landmarks: get("LandmarkSystem").map(landmarks),
        entitlements: get("EntitlementSystem").map(|system| Entitlements {
            digital_deluxe: system.bool("DDEWasGiven"),
            preorder: system.bool("PreorderWasGiven"),
        }),
        podcasts: get("PodcastSystem").and_then(podcasts),
    };
    add_district_progress(&mut out, &systems);
    Some(out)
}

/// CRC-32 to name, for every name the save itself spells out in reward and activity ids.
struct NameTable<'a> {
    names: HashMap<u32, &'a str>,
}

impl<'a> NameTable<'a> {
    fn from_systems(systems: &HashMap<&'a str, &Object<'a>>) -> Self {
        let mut names = HashMap::new();
        let mut add = |name: &'a str| {
            names.entry(name_hash(name.as_bytes())).or_insert(name);
        };
        if let Some(rewards) = systems
            .get("ProgressionRewardSystem")
            .and_then(|system| system.object("Rewards"))
        {
            rewards
                .objects()
                .filter_map(|reward| reward.str("SaveName"))
                .for_each(&mut add);
        }
        if let Some(activities) = systems
            .get("ActivitySystem")
            .and_then(|system| system.object("Activities"))
        {
            activities
                .objects()
                .filter_map(|activity| activity.str("ActivityId"))
                .for_each(&mut add);
        }
        Self { names }
    }

    fn get(&self, hash: u64) -> Option<&'a str> {
        self.names.get(&u32::try_from(hash).ok()?).copied()
    }
}

/// Balances of the general inventory (`GameGeneralInventorySave`), by item config id.
fn general_items(hero: Option<&Object<'_>>) -> HashMap<u64, u64> {
    let mut out = HashMap::new();
    for inventory in inventories(hero) {
        if inventory.str("Type") != Some("GameGeneralInventorySave") {
            continue;
        }
        for item in items(inventory) {
            let (Some(config), Some(count)) = (
                item.str("ItemConfigHash").and_then(key_number),
                item.u64("ItemCount"),
            ) else {
                continue;
            };
            let total = out.entry(config).or_insert(0u64);
            *total = total.saturating_add(count);
        }
    }
    out
}

/// Every `Inventory` object (`{ Type, Obj }`) of the hero.
fn inventories<'o, 'a>(hero: Option<&'o Object<'a>>) -> Vec<&'o Object<'a>> {
    let Some(actors) = hero.and_then(|hero| hero.array("InventoryActors")) else {
        return Vec::new();
    };
    actors
        .iter()
        .filter_map(Value::as_object)
        .filter_map(|actor| actor.array("Inventories"))
        .flatten()
        .filter_map(Value::as_object)
        .filter_map(|entry| entry.object("Inventory"))
        .collect()
}

/// The `Prius.Obj` of each item, with its `Prius.Type`.
fn items<'o, 'a>(inventory: &'o Object<'a>) -> impl Iterator<Item = &'o Object<'a>> {
    item_entries(inventory).map(|(_, obj)| obj)
}

fn item_entries<'o, 'a>(
    inventory: &'o Object<'a>,
) -> impl Iterator<Item = (&'a str, &'o Object<'a>)> {
    inventory
        .object("Obj")
        .and_then(|obj| obj.array("Items"))
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_object)
        .filter_map(|item| item.object("Prius"))
        .filter_map(|prius| Some((prius.str("Type")?, prius.object("Obj")?)))
}

fn inventory(hero: &Object<'_>) -> Inventory {
    let mut by_type = BTreeMap::new();
    // Distinct config ids: perks, abilities, gadgets, suits, suit styles. Owned suits can be
    // listed in both unlocked-items inventories, so items are counted once per config.
    let mut lists: [Vec<u64>; 5] = Default::default();
    for inventory in inventories(Some(hero)) {
        // The vanity-equip inventory mirrors the suit being worn; unlocks are counted from
        // the other inventories.
        let kind = inventory.str("Type").unwrap_or("");
        let counts = matches!(
            kind,
            "GameGeneralInventorySave" | "ItemInventorySave" | "GameEquipInventorySave"
        );
        for (item_type, item) in item_entries(inventory) {
            if item.bool("Owned") == Some(false) {
                continue;
            }
            *by_type.entry(item_type.to_owned()).or_insert(0u32) += 1;
            if !counts {
                continue;
            }
            let list = match item_type {
                "PerkItemPrius" | "DoublePerkItemPrius" => 0,
                "SlottedAbilityItemPrius" => 1,
                "WeaponItemPrius" if kind == "GameEquipInventorySave" => 2,
                "VanityLoadoutItemPrius" if kind == "ItemInventorySave" => 3,
                "VanityVariantItemPrius" if kind == "ItemInventorySave" => 4,
                _ => continue,
            };
            let id = item.str("ItemConfigHash").and_then(key_number);
            if let (Some(list), Some(id)) = (lists.get_mut(list), id)
                && !list.contains(&id)
                && list.len() < MAX_LIST
            {
                list.push(id);
            }
        }
    }
    let count = |ids: &Vec<u64>| u32::try_from(ids.len()).unwrap_or(u32::MAX);
    let [perks, abilities, gadgets, suits, styles] = lists;
    let named = |mut ids: Vec<u64>| {
        ids.sort_unstable();
        ids.into_iter().map(config_ref).collect::<Vec<_>>()
    };
    Inventory {
        suits_owned: count(&suits),
        suit_styles_owned: count(&styles),
        perks_owned: count(&perks),
        abilities_owned: count(&abilities),
        gadgets_owned: count(&gadgets),
        by_type,
        perks: named(perks),
        abilities: named(abilities),
        gadgets: named(gadgets),
        suits: named(suits),
    }
}

/// Stat slots read: the largest corpus save has 16, so 32 is a sanity bound.
const MAX_MODS: usize = 32;

/// Items kept per owned list; the schema bounds are lower per list and the count fields
/// stay exact.
const MAX_LIST: usize = 250;

fn config_ref(id: u64) -> ConfigRef {
    let known = CONFIG_NAMES.iter().find(|(config, _, _)| *config == id);
    ConfigRef {
        id: format!("{id:016x}"),
        name: known.map(|(_, name, _)| *name),
        hero: known.and_then(|(_, _, hero)| *hero),
    }
}

/// A config id field: a decimal or hex string, or a plain integer; 0 means empty.
fn config_id(object: &Object<'_>, field: &str) -> Option<u64> {
    object
        .str(field)
        .and_then(key_number)
        .or_else(|| object.u64(field))
        .filter(|id| *id != 0)
}

/// The objects of an array field.
fn object_array<'o, 'a>(
    object: &'o Object<'a>,
    field: &str,
) -> impl Iterator<Item = &'o Object<'a>> {
    object
        .array(field)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_object)
}

fn hero_group(group: &str) -> Option<&'static str> {
    Some(match group {
        "kCharacter1" => "peter",
        "kCharacter2" => "miles",
        "kCharacter3" => "venom",
        "kCharacter4" => "character_4",
        _ => return None,
    })
}

/// The equip and vanity-equip inventories: suit and ability slots per hero, the gadget wheel
/// and the mod slots.
fn equipment(hero: &Object<'_>) -> Option<Equipment> {
    let mut out = Equipment {
        heroes: Vec::new(),
        gadgets: Vec::new(),
        mods: Vec::new(),
    };
    let entry = |heroes: &mut Vec<HeroEquipment>, hero: &'static str| -> usize {
        match heroes.iter().position(|entry| entry.hero == hero) {
            Some(index) => index,
            None => {
                heroes.push(HeroEquipment {
                    hero,
                    suit: None,
                    abilities: Vec::new(),
                });
                heroes.len() - 1
            }
        }
    };
    for inventory in inventories(Some(hero)) {
        let Some(obj) = inventory.object("Obj") else {
            continue;
        };
        match inventory.str("Type") {
            Some("GameVanityEquipInventorySave") => {
                for group in object_array(obj, "EquipmentByGroup") {
                    let (Some(hero), Some(suit)) = (
                        group.str("CharacterGroup").and_then(hero_group),
                        config_id(group, "SuitItemConfigId"),
                    ) else {
                        continue;
                    };
                    let index = entry(&mut out.heroes, hero);
                    if let Some(slot) = out.heroes.get_mut(index) {
                        slot.suit = Some(config_ref(suit));
                    }
                }
            }
            Some("GameEquipInventorySave") => {
                for equips in object_array(obj, "PerHeroEquips") {
                    let Some(hero) = equips.str("CharacterGroup").and_then(hero_group) else {
                        continue;
                    };
                    let abilities: Vec<AbilitySlot> =
                        object_array(equips, "EquippedCombatAbilities")
                            .filter_map(|ability| {
                                let slot =
                                    ability.str("Slot")?.strip_prefix("kSlot")?.parse().ok()?;
                                let id = config_id(ability, "AbilityConfigId")?;
                                (1..=4).contains(&slot).then(|| AbilitySlot {
                                    slot,
                                    ability: config_ref(id),
                                })
                            })
                            .take(4)
                            .collect();
                    if abilities.is_empty() {
                        continue;
                    }
                    let index = entry(&mut out.heroes, hero);
                    if let Some(slot) = out.heroes.get_mut(index) {
                        slot.abilities = abilities;
                    }
                }
                for weapon in object_array(obj, "FaceButtonWeapons") {
                    let button = match weapon.str("Slot") {
                        Some("kSquare") => "square",
                        Some("kTriangle") => "triangle",
                        Some("kCircle") => "circle",
                        Some("kCross") => "cross",
                        _ => continue,
                    };
                    let Some(id) = config_id(weapon, "ItemConfig") else {
                        continue;
                    };
                    if out.gadgets.len() < 4 && out.gadgets.iter().all(|g| g.button != button) {
                        out.gadgets.push(GadgetSlot {
                            button,
                            gadget: config_ref(id),
                        });
                    }
                }
                for stat in object_array(obj, "StatSlots") {
                    if let Some(id) = config_id(stat, "ItemConfigId")
                        && out.mods.len() < MAX_MODS
                    {
                        out.mods.push(config_ref(id));
                    }
                }
            }
            _ => {}
        }
    }
    out.heroes.truncate(5);
    out.heroes.sort_by_key(|entry| entry.hero);
    let empty = out.heroes.is_empty() && out.gadgets.is_empty() && out.mods.is_empty();
    (!empty).then_some(out)
}

fn active_hero(objectives: Option<&Object<'_>>, hero: &Object<'_>) -> Option<&'static str> {
    let swap = objectives
        .and_then(|objectives| {
            objectives.path(&[
                "SystemData",
                "Obj",
                "CurrentOverridesRestorePoint",
                "OverrideTable",
            ])
        })
        .and_then(|table| {
            table.objects().find_map(|entry| {
                entry
                    .path(&["ActivationOverride", "Obj"])?
                    .str("HeroCharacter")
            })
        });
    if let Some(name) = swap {
        return Some(match name {
            "MilesMoralesHero" => "miles",
            name if name.starts_with("MilesMorales") => "miles",
            "Spider-Man" => "peter",
            name if name.starts_with("PeterParker") => "peter",
            name if name.starts_with("MaryJane") => "mary_jane",
            _ => "other",
        });
    }
    let group = inventories(Some(hero)).into_iter().find_map(|inventory| {
        inventory
            .path(&["Obj", "AbilityState"])?
            .str("CharacterGroup")
    })?;
    match group {
        "kCharacter1" => Some("peter"),
        "kCharacter2" => Some("miles"),
        _ => None,
    }
}

fn equipped_suit(objectives: Option<&Object<'_>>, field: &str) -> Option<ConfigRef> {
    let suit = objectives?.path(&["SystemData", "Obj", field])?;
    if suit.bool("Valid") != Some(true) {
        return None;
    }
    config_id(suit, "SuitItemConfig").map(config_ref)
}

fn difficulty_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "kSuperEasy" => "friendly_neighborhood",
        "kEasy" => "friendly",
        "kNormal" => "amazing",
        "kHard" => "spectacular",
        "kSuperHuman" => "ultimate",
        _ => return None,
    })
}

/// `GamePercent` is a 0..1 fraction.
fn completion_percent(value: f64) -> Option<f64> {
    (0.0..=1.0)
        .contains(&value)
        .then(|| (value * 1000.0).round() / 10.0)
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn seconds(value: f64) -> Option<u64> {
    (0.0..1e12).contains(&value).then_some(value as u64)
}

fn playthrough_seconds(segments: &Object<'_>) -> Option<u64> {
    segments
        .object("Segments")?
        .objects()
        .filter(|segment| segment.str("SegmentType") == Some("Playthrough"))
        .filter_map(|segment| segment.f64("Duration"))
        .filter_map(seconds)
        .max()
}

/// Reward name to "granted at least once".
fn rewards<'a>(system: Option<&Object<'a>>) -> Vec<(&'a str, bool)> {
    let Some(rewards) = system.and_then(|system| system.object("Rewards")) else {
        return Vec::new();
    };
    rewards
        .objects()
        .filter_map(|reward| {
            let granted = reward
                .path(&["Data", "Obj"])?
                .bool("HasBeenGrantedAtLeastOnce")?;
            Some((reward.str("SaveName")?, granted))
        })
        .collect()
}

fn story(
    objectives: &Object<'_>,
    save_file: Option<&Object<'_>>,
    rewards: &[(&str, bool)],
) -> Story {
    let data = objectives.path(&["SystemData", "Obj"]);
    let mut completed: Vec<String> = rewards
        .iter()
        .filter(|(name, granted)| *granted && name.starts_with("GP_A"))
        .map(|(name, _)| (*name).to_owned())
        .collect();
    completed.sort();
    Story {
        act: data
            .and_then(|data| data.str("CurrentAct"))
            .and_then(|act| {
                Some(match act {
                    "kAct1" => "act_1",
                    "kAct2" => "act_2",
                    "kAct3" => "act_3",
                    "kPostGP" => "post_game",
                    _ => return None,
                })
            }),
        campaign: data
            .and_then(|data| data.str("CurrentCampaign"))
            .map(snake_case),
        checkpoint: save_file
            .and_then(|save| save.str("CurrentCheckpointName"))
            .filter(|name| !name.is_empty())
            .map(str::to_owned),
        main_missions_completed: u32::try_from(completed.len()).unwrap_or(u32::MAX),
        main_missions_total: u32::try_from(
            rewards
                .iter()
                .filter(|(name, _)| name.starts_with("GP_A"))
                .count(),
        )
        .unwrap_or(u32::MAX),
        completed_main_missions: completed,
    }
}

fn activity_groups(rewards: &[(&str, bool)]) -> Vec<ActivityGroup> {
    let mut groups: Vec<ActivityGroup> = Vec::new();
    for (name, granted) in rewards {
        let Some((_, group)) = ACTIVITY_GROUPS.iter().find(|(prefix, _)| {
            name.starts_with(prefix)
                && (*prefix != "k" || name.chars().nth(1).is_some_and(|c| c.is_ascii_uppercase()))
        }) else {
            continue;
        };
        if *group == "main_story" {
            continue;
        }
        let index = match groups.iter().position(|entry| entry.group == *group) {
            Some(index) => index,
            None => {
                groups.push(ActivityGroup {
                    group,
                    completed: 0,
                    total: 0,
                    entries: Vec::new(),
                });
                groups.len() - 1
            }
        };
        let Some(entry) = groups.get_mut(index) else {
            continue;
        };
        entry.total += 1;
        entry.completed += u32::from(*granted);
        let printable = name.len() <= 64 && name.bytes().all(|b| (0x20..0x7f).contains(&b));
        if printable && entry.entries.len() < 100 {
            entry.entries.push(ActivityEntry {
                id: (*name).to_owned(),
                completed: *granted,
            });
        }
    }
    for group in &mut groups {
        group.entries.sort_by(|a, b| a.id.cmp(&b.id));
    }
    groups.sort_by_key(|group| group.group);
    groups
}

fn collectible_type_name(key: u64) -> Option<&'static str> {
    COLLECTIBLE_TYPES
        .iter()
        .find(|(name, _)| u64::from(name_hash(name.as_bytes())) == key)
        .map(|(_, id)| *id)
}

fn collectibles(system: Option<&Object<'_>>) -> (Vec<Collectible>, Vec<District>) {
    let Some(system) = system else {
        return (Vec::new(), Vec::new());
    };
    let mut totals = Vec::new();
    // Instance id to (type, completed, discovered).
    let mut instances: HashMap<(u64, u64), (bool, bool)> = HashMap::new();
    if let Some(types) = system.object("TypeSaveData") {
        for (key, entry) in types.entries() {
            let Some(type_key) = key_number(key) else {
                continue;
            };
            let kind = collectible_type_name(type_key)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{type_key}"));
            let mut collected = 0;
            let mut discovered = 0;
            let mut total = 0;
            if let Some(list) = entry.object("InstanceSaveData") {
                for (instance_key, instance) in list.entries() {
                    let done = instance.bool("Completed") == Some(true);
                    let seen = instance.bool("Discovered") == Some(true);
                    total += 1;
                    collected += u32::from(done);
                    discovered += u32::from(seen);
                    if let Some(id) = key_number(instance_key) {
                        instances.insert((type_key, id), (done, seen));
                    }
                }
            }
            totals.push(Collectible {
                kind,
                collected,
                discovered,
                total,
            });
        }
    }
    totals.sort_by(|a, b| a.kind.cmp(&b.kind));

    let mut districts = Vec::new();
    if let Some(list) = system.array("DistrictData") {
        for (index, district) in list.iter().enumerate() {
            let Some(Some(name)) = DISTRICTS.get(index) else {
                continue;
            };
            let Some(types) = district.as_object().and_then(|d| d.object("DistrictTypes")) else {
                continue;
            };
            let mut collectibles = Vec::new();
            for (key, entry) in types.entries() {
                let Some(type_key) = key_number(key) else {
                    continue;
                };
                let mut out = Collectible {
                    kind: collectible_type_name(type_key)
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("{type_key}")),
                    collected: 0,
                    discovered: 0,
                    total: 0,
                };
                for instance in entry.array("Instances").unwrap_or_default() {
                    let id = match instance {
                        Value::Text(text) => key_number(text),
                        other => other.as_u64(),
                    };
                    out.total += 1;
                    if let Some((done, seen)) = id.and_then(|id| instances.get(&(type_key, id))) {
                        out.collected += u32::from(*done);
                        out.discovered += u32::from(*seen);
                    }
                }
                collectibles.push(out);
            }
            collectibles.sort_by(|a, b| a.kind.cmp(&b.kind));
            districts.push(District {
                district: name,
                crimes_completed: None,
                progression_tier: None,
                collectibles,
            });
        }
    }
    (totals, districts)
}

fn crimes(system: &Object<'_>) -> Crimes {
    let mut by_type = Vec::new();
    let mut completed = 0u64;
    if let Some(types) = system.object("CommonTypeSaveData") {
        for (key, entry) in types.entries() {
            let Some(hash) = key_number(key) else {
                continue;
            };
            let kind = CRIME_TYPES
                .iter()
                .find(|name| u64::from(name_hash(name.as_bytes())) == hash)
                .map(|name| snake_case(name))
                .unwrap_or_else(|| format!("{hash}"));
            let done = entry.u64("CompleteCount").unwrap_or(0);
            completed = completed.saturating_add(done);
            by_type.push(CrimeType {
                kind,
                completed: done,
                spawned: entry.u64("PickCount").unwrap_or(0),
                last_engaged_level: entry.u64("LastEngagedLevel"),
            });
        }
    }
    by_type.sort_by(|a, b| a.kind.cmp(&b.kind));
    Crimes { completed, by_type }
}

fn challenges(system: &Object<'_>, names: &NameTable<'_>) -> Vec<Challenge> {
    let Some(scores) = system.object("BestScores") else {
        return Vec::new();
    };
    let mut out: Vec<Challenge> = scores
        .entries()
        .filter_map(|(key, entry)| {
            let hash = key_number(key)?;
            Some(Challenge {
                id: names
                    .get(hash)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{hash}")),
                best_score: entry.i64("Score").unwrap_or(0),
                tier: entry.u64("TierAwarded").unwrap_or(0),
            })
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn awards(system: &Object<'_>) -> Vec<Award> {
    let Some(awards) = system.object("Awards") else {
        return Vec::new();
    };
    let mut out: Vec<Award> = awards
        .objects()
        .filter_map(|award| {
            let save = award.path(&["AwardSave", "Obj"])?;
            Some(Award {
                id: award.str("CodeName")?.to_owned(),
                progress: save.i64("CurrentValue").unwrap_or(0),
                unlocked: save.bool("PrizeGiven").unwrap_or(false),
            })
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn landmarks(system: &Object<'_>) -> Counted {
    let mut out = Counted {
        discovered: 0,
        on_map: 0,
        total: 0,
    };
    for landmark in system
        .object("LandmarkData")
        .map(|data| data.objects().collect::<Vec<_>>())
        .unwrap_or_default()
    {
        out.total += 1;
        out.discovered += u32::from(landmark.bool("Discovered") == Some(true));
        out.on_map += u32::from(landmark.bool("OnMap") == Some(true));
    }
    out
}

/// Fog of war lives in the second section, with the destructibles.
fn fog_of_war(dat1: &Dat1<'_>) -> Option<Map> {
    let section = dat1.sections.iter().find(|s| s.tag == WORLD_SECTION)?;
    let mut budget = crate::formats::insomniac_dat1::Budget::new();
    let objects = dat1.objects_in_padded(section, &mut budget);
    let systems = systems(&objects);
    let areas = systems.get("FogOfWarSystem")?.object("MapAreas")?;
    let mut out = Map {
        revealed_cells: 0,
        total_cells: 0,
        revealed_percent: 0.0,
        areas: Vec::new(),
    };
    for (key, area) in areas.entries() {
        let cells = area
            .u64("ColumnCount")
            .unwrap_or(0)
            .saturating_mul(area.u64("RowCount").unwrap_or(0));
        let revealed: u64 = area
            .array("RevealedCellsBitSet")
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_u64)
            .map(|byte| u64::from((byte & 0xff).count_ones()))
            .sum();
        let revealed = revealed.min(cells);
        out.revealed_cells += revealed;
        out.total_cells += cells;
        out.areas.push(MapArea {
            id: key_number(key).map_or_else(|| key.to_owned(), |id| format!("{id:016x}")),
            revealed_cells: revealed,
            total_cells: cells,
        });
    }
    out.areas.sort_by(|a, b| a.id.cmp(&b.id));
    if out.total_cells > 0 {
        out.revealed_percent = round1(out.revealed_cells as f64 * 100.0 / out.total_cells as f64);
    }
    Some(out)
}

/// Adds crime and tier counts to the districts built from the collectibles.
fn add_district_progress(slot: &mut Slot, systems: &HashMap<&str, &Object<'_>>) {
    let crimes = systems
        .get("CrimePrefabActorSystem")
        .and_then(|system| system.array("DistrictCompletionCount"));
    let tiers = systems
        .get("OpenWorldActivitySystem")
        .and_then(|system| system.array("DistrictProgressionTierRewarded"));
    for (index, name) in DISTRICTS.iter().enumerate() {
        let Some(name) = name else { continue };
        let crimes = crimes
            .and_then(|list| list.get(index))
            .and_then(Value::as_u64);
        let tier = tiers
            .and_then(|list| list.get(index))
            .and_then(Value::as_u64);
        match slot.districts.iter_mut().find(|d| d.district == *name) {
            Some(district) => {
                district.crimes_completed = crimes;
                district.progression_tier = tier;
            }
            None if crimes.is_some() || tier.is_some() => slot.districts.push(District {
                district: name,
                crimes_completed: crimes,
                progression_tier: tier,
                collectibles: Vec::new(),
            }),
            None => {}
        }
    }
}

const PODCAST_PLAYED: u64 = 7;

fn podcasts(system: &Object<'_>) -> Option<Podcasts> {
    let states = system.array("PlayedState")?;
    let played = states
        .iter()
        .filter(|state| state.as_u64() == Some(PODCAST_PLAYED))
        .count();
    Some(Podcasts {
        played: u32::try_from(played).ok()?,
        total: u32::try_from(states.len()).ok()?,
    })
}
