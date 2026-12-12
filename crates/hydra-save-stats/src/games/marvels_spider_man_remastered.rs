//! Marvel's Spider-Man Remastered (PC, Steam app 1817070).
//!
//! Files: `slot<N>-s.save` (autosave of slot N), `slot<N>-s-manual-<M>.save` and the
//! account-wide `-userprefs.save`, in `Documents/Marvel's Spider-Man Remastered/<user id>/`.
//! Each is a DAT1 container (version 8, no checksum) with about 25 sections, one per game
//! system; the section tag is the CRC-32 of the system name. About half the sections are
//! serialized objects, the rest packed binary decoded here from corpus analysis:
//!
//! - `Progression`: u8 version 9, u32 1, u32 hash, u32 XP, u32 0, u32 1, u32 (unknown, grows
//!   with play), u32 unspent skill points, u32 count, then (u32 name CRC, u8 owned, u8 flags,
//!   u8 purchasable, u8 seen) per unlockable: skills, suits, suit powers, suit mods, gadget
//!   upgrades.
//! - `HeroSystem`: u32 type, u32 length, `TVNI`, u32 count, then per item u32 item type,
//!   u32 length, and a payload of a presence mask (one byte, two when the first is 0xff),
//!   u64 instance id, the 8-byte config asset id, u32 count.
//! - `MissionSystem`: `XFSM`, u32 version 35, u8, u32 count, then per mission (u32 name CRC,
//!   u32 state, u32 objective bit mask, u8, u8). The list is sorted by mission name.
//! - `ChallengeSystem`: u32 version, u32 count, then (u32 name CRC, u32 best score, u8 medal).
//! - `CollectiblePrefabSystem`: u32 1, u32 8, u32 type count, u32 district count, u32 0, u32 0;
//!   per type (u32 type, u32 0, u32 placed per district); then u32 count and the collected
//!   prefabs as (12-byte instance id, u32 type, u32 district).
//! - `RandomCrimeSystem`: u32 version, u32 (unknown), u32 type count; per crime type (u32 type,
//!   u32 completed, u32 unknown, f32 best time, u8 flag); a spawn table (u32 version, u32 type
//!   count, u32 district count, u32 queue length, u32 recent spawn count, the queue as u32
//!   types, recent spawns as (u32 type, 3 f32 position), per type (u32 type, u32, u32 per
//!   district)); then u32 count and the completed crimes as (12-byte instance id, u32 type,
//!   u32 district). The completed list matches the per-type counts in every corpus file.
//!
//! `Progression` ends with the suit loadout: u32 8 and 8 little-endian config ids (slot 0 the
//! suit, slot 1 the suit power, slots 2-4 the suit mods, the rest empty), the same table again,
//! then flags and a u32 list not decoded here. `HeroSystem` holds five inventories
//! (`GameGeneralInventory`, `SunsetMissionInventory`, `GameEquipInventory`,
//! `SunsetVanityInventory`, `SunsetVanityEquippedInventory`), then u32 3, the
//! `HeroCharacterManager` block (u32 2, u32 count, (u32 character name CRC, u64 actor id) per
//! character, u8) and a `CHCH` chunk. The general inventory ends with (u64 gadget config id,
//! u32 ammo) pairs; the equip inventory ends with 34 bytes whose u64 at offset 12 is the
//! selected gadget.
//!
//! The checkpoint object stores one padding byte for its zero-count `PreorderWeaponInfo`
//! field, so every section is read with `Dat1::objects_in_padded`. Read without it, every
//! field after that one is shifted by one position (the field order differs between saves),
//! which earlier made the level, difficulty and New Game+ flags look like they moved between
//! fields.
//!
//! Config ids are the engine's asset ids: the CRC-64 (reflected ECMA polynomial, seeded with
//! the polynomial, no final xor) of the lower-case asset path, shifted right by 2 with the top
//! bit set. This module names them by hashing public asset paths (`configs/equipment/
//! wpn_<gadget>_item.config` and `configs/equipment/skill_<name>.config`); the hash itself was
//! confirmed on the CRC-64 of 41 serialized strings and the paths on the corpus ids. Configs
//! with no known path are named after the unlock that grants them when a cross-save match is
//! unique (see `MATCHED_ITEMS`).
//!
//! Name sources (facts only): mission and unlock names were recovered by hashing candidate
//! names against the corpus. Unlock and config names partly come from
//! `tools/assets/perk_ids.txt` of github.com/Masacaai/MSMR-Modding (GPL-3.0, names only), the
//! loadout slot order (suit, power, mods) from that repository's notes (facts only), and
//! candidate words from the config names of the Spider-Man 2 catalogue below. Currency and
//! ammo config ids also appear in the no-licence catalogue of
//! github.com/jkk442/sm2-save-editor-site (Spider-Man 2 kept the Remastered asset paths). Mission, challenge and benchmark names were matched
//! against `recon/save_key_names_4.0630.txt`, `recon/enums_4.0630.txt` and
//! `recon/ddl_types_4.0630.txt` of the same MSMR-Modding repository; the district, crime type
//! and collectible type enum names come from `enums_4.0630.txt` (GPL-3.0, names only, no code).

use serde::Serialize;

use crate::bytes::{Reader, strip_bom, u32_le, u64_le};
use crate::formats::insomniac_dat1::{Budget, Dat1, MAX_FILE_BYTES, Object, Value, name_hash};
use crate::source::SaveFile;

pub const GAME: crate::Game = crate::Game {
    slug: "marvels-spider-man-remastered",
    contract_version: 1,
    steam_app_ids: &["1817070"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const SECTION_CHECKPOINT: u32 = 0xd436_a987;
const SECTION_SEGMENTS: u32 = 0x1cea_6ceb;
const SECTION_PROGRESSION: u32 = 0x586e_01a8;
const SECTION_HERO: u32 = 0x00d0_a9df;
const SECTION_MISSIONS: u32 = 0xeb36_4589;
const SECTION_CHALLENGES: u32 = 0x43e0_a1be;
const SECTION_TOWERS: u32 = 0x4e21_7848;
const SECTION_LANDMARKS: u32 = 0xa026_eedb;
const SECTION_COMBAT_CHALLENGES: u32 = 0xcd38_88a8;
const SECTION_BENCHMARKS: u32 = 0x00d6_f8fc;
const SECTION_TROPHIES: u32 = 0xeccb_a896;
const SECTION_COLLECTIBLES: u32 = 0x0185_f188;
const SECTION_CRIMES: u32 = 0xa2be_d772;

const MAX_ENTRIES: usize = 4096;
const MISSION_COMPLETE: u32 = 4;

/// Unset combat challenge times are written as 1e30.
const NO_TIME: f64 = 1e29;
/// A crime type never completed keeps its best time at -1 or at the default 300 s.
const CRIME_DEFAULT_TIME: f64 = 300.0;

/// `DistrictName` enum, in index order.
const DISTRICTS: [&str; 9] = [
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

/// `CollectibleType` enum, in index order. The names are the engine's own; type 8 holds 54
/// placed items whose per-district counts match the backpack guides, so it is most likely the
/// backpacks despite its name.
const COLLECTIBLE_TYPES: [&str; 17] = [
    "sub_prefab",
    "pigeon_chase",
    "investigation",
    "memories",
    "silver_loot",
    "gold_loot",
    "emerald_loot",
    "spider_harvest",
    "spider_bot",
    "black_cat",
    "mysterio",
    "harrassers",
    "ctns1_collectible",
    "ctns2_collectible",
    "ctns3_collectible",
    "ctns3b_collectible",
    "ctns3c_collectible",
];

/// `CrimeType` enum, in index order.
const CRIME_TYPES: [&str; 67] = [
    "invalid",
    "mission",
    "police_shootout",
    "purse_snatch",
    "purse_snatch_sequence",
    "assault",
    "break_in",
    "drug_deal_with_car",
    "drug_deal_no_car",
    "van_escape",
    "robbery",
    "chase_in_progress",
    "checkpoint",
    "rooftop_observation",
    "apc_patrol",
    "mugging",
    "mass_arrest",
    "demon_chase",
    "armored_car",
    "demon_shootout",
    "heli_assault",
    "bomb_building",
    "vehicle_bomb",
    "demon_bus",
    "police_kidnap",
    "police_ambush",
    "riot",
    "prisoner_vs_apc",
    "food_raid",
    "prisoner_bus",
    "jet_pack_ambush",
    "drone_patrol",
    "thg_kidnap",
    "demon_rooftop_ambush",
    "demon_sbl_roof_assault",
    "demon_chkpnt_assault",
    "thg_car_crash",
    "prs_joy_ride",
    "ctns_sbc_spider_bot",
    "ctns_sbc_crime_02",
    "ctns_hh_witness_escort",
    "ctns_hh_crime_02",
    "ctns_sb_crime_01",
    "ctns_sb_crime_02",
    "ctns_police_shootout",
    "ctns_assault",
    "ctns_break_in",
    "ctns_drug_deal_with_car",
    "ctns_drug_deal_no_car",
    "ctns_police_van_escape",
    "ctns_robbery",
    "ctns_chase_in_progress",
    "ctns_mass_arrest",
    "ctns_sable_shootout",
    "ctns_mugging",
    "ctns_armored_car",
    "ctns_bomb_building",
    "ctns_vehicle_bomb",
    "ctns_bus_hostages",
    "ctns_police_ambush",
    "ctns_riot",
    "ctns_food_raid",
    "ctns_kidnapping",
    "ctns_rooftop_ambush",
    "ctns_car_crash",
    "ctns_faction_car_chase",
    "ctns_faction_rooftop_shootout",
];

/// Benchmark `SaveHash` names (CRC-32 match; the `Benchmark*Prius` config class names).
const BENCHMARKS: [&str; 20] = [
    "BenchmarkActiveFinisher",
    "BenchmarkElectrifiedEnemy",
    "BenchmarkFreeFallDistance",
    "BenchmarkFullHealthKill",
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

/// Inventory item types (CRC-32 of the class name): `PerkItemPrius`, `WeaponItemPrius`,
/// `SunsetItemPrius` (tokens and ammo), `TechItemPrius`, `LoadoutRewardItemPrius`,
/// `VanityItemPrius`.
const ITEM_PERK: u32 = 0xa7e9_7888;
const ITEM_WEAPON: u32 = 0xa89e_9c3c;
const ITEM_COUNTED: u32 = 0xc69d_8b53;
const ITEM_E31F: u32 = 0xe31f_b216;
const ITEM_7F81: u32 = 0x7f81_a0ae;
const ITEM_VANITY: u32 = 0xf6ad_1389;

/// Inventory chunks of `HeroSystem` (CRC-32 of the inventory class name): general, mission,
/// equip, vanity and equipped vanity, in this order in every corpus save.
const INVENTORY_CHUNKS: usize = 5;
const INVENTORY_EQUIP: u32 = 0x62d7_31c8;
/// CRC-32 of `Spider-Man`, the hero entry of the character manager.
const CHARACTER_SPIDER_MAN: u32 = 0x42e1_4ae8;
/// Distinct inventory items kept (the schema bound).
const MAX_ITEMS: usize = 1000;
/// Characters in the manager: 15 in every corpus save.
const MAX_CHARACTERS: usize = 64;
/// Suit loadout slots in `Progression`: 8 in every corpus save.
const MAX_LOADOUT_SLOTS: usize = 16;

/// Achievement files past this size are not read; a full one is about 8 KB.
const MAX_ACHIEVEMENT_BYTES: u64 = 1024 * 1024;
/// The Steam version has 78 achievements (the full list written to `achievements.json`).
const MAX_ACHIEVEMENTS: usize = 78;

const ASSET_POLY: u64 = 0xc96c_5795_d787_0f42;

/// Continues the engine's CRC-64 (reflected ECMA-182 polynomial, no final xor) over the
/// lower-case bytes.
const fn crc64(mut crc: u64, bytes: &[u8]) -> u64 {
    let mut i = 0;
    while i < bytes.len() {
        crc ^= bytes[i].to_ascii_lowercase() as u64;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ ASSET_POLY
            } else {
                crc >> 1
            };
            bit += 1;
        }
        i += 1;
    }
    crc
}

/// The asset id of `configs/equipment/<name>.config`: the CRC-64 above, seeded with the
/// polynomial, shifted right by 2 with the top bit set.
const fn equipment(name: &'static str) -> (u64, &'static str) {
    let crc = crc64(ASSET_POLY, b"configs/equipment/");
    let crc = crc64(crc, name.as_bytes());
    let crc = crc64(crc, b".config");
    ((crc >> 2) | (1 << 63), name)
}

/// Perk and gadget configs named by asset path (CRC-64 match against the corpus ids): `skill_*`
/// are skills, suit powers (`skill_power_*`) and suit mods, `wpn_*` and `gdgt_*` gadgets.
const ITEM_NAMES: [(u64, &str); 62] = [
    equipment("gdgt_distractionlure_item"),
    equipment("gdgt_photogadget_item"),
    equipment("skill_air_tricks"),
    equipment("skill_battletech"),
    equipment("skill_bio_scanner"),
    equipment("skill_blur_projector_perk"),
    equipment("skill_bunker_buster"),
    equipment("skill_chain_finisher"),
    equipment("skill_charge_jump"),
    equipment("skill_combo_booster"),
    equipment("skill_counter_throw"),
    equipment("skill_discharge_power_cells"),
    equipment("skill_double_damage"),
    equipment("skill_electric_defense"),
    equipment("skill_gadget_refill"),
    equipment("skill_ground_pound_damage"),
    equipment("skill_healing_factor"),
    equipment("skill_insulated_fibers"),
    equipment("skill_iron_arms"),
    equipment("skill_last_stand"),
    equipment("skill_life_support"),
    equipment("skill_noir_suit_power"),
    equipment("skill_perfect_dodge"),
    equipment("skill_perfect_dodge_ko"),
    equipment("skill_perfect_hit"),
    equipment("skill_perk_vengeance"),
    equipment("skill_power_death_blossom"),
    equipment("skill_power_electric_blast"),
    equipment("skill_power_electric_punch"),
    equipment("skill_power_fill_focus_meter"),
    equipment("skill_power_lowgravity"),
    equipment("skill_power_negative_blast"),
    equipment("skill_power_spider_bot"),
    equipment("skill_proximity_sensor"),
    equipment("skill_quick_recovery"),
    equipment("skill_reduced_bullet_damage"),
    equipment("skill_scare_tactics"),
    equipment("skill_spin_cycle"),
    equipment("skill_stealth_cocoon"),
    equipment("skill_stealth_strike"),
    equipment("skill_stun_immunity"),
    equipment("skill_surprise_attack"),
    equipment("skill_threat_sensor"),
    equipment("skill_throw_rockets"),
    equipment("skill_vibranium_alloy"),
    equipment("skill_weapon_yank_heavy"),
    equipment("skill_weapon_yank_light"),
    equipment("skill_weapon_yank_throw"),
    equipment("skill_web_cascade"),
    equipment("skill_webbed_striker"),
    equipment("skill_webblast_knockback"),
    equipment("skill_winged_striker"),
    equipment("skill_xpbooster"),
    equipment("wpn_airlauncher_item"),
    equipment("wpn_electricweb_item"),
    equipment("wpn_impactweb_item"),
    equipment("wpn_proximitymine_item"),
    equipment("wpn_shockerblast_item"),
    equipment("wpn_spiderdrone_item"),
    equipment("wpn_webblast_item"),
    equipment("wpn_webbomb_item"),
    equipment("wpn_webshooter_item"),
];

/// Item configs with no known path, named after the unlock that grants them. Matched across
/// the corpus saves: the item is held in exactly the saves where the unlock is owned, and no
/// other unlock and no other item of the same kind has that pattern. The same method gave the
/// right name for all 27 items that also have a path name. The ids are the game's own asset
/// ids, the same for every player.
const MATCHED_ITEMS: [(u64, &str); 22] = [
    (0x8ab8_3d28_e412_142d, "SUIT_RESILIENT"), // loadout reward
    (0x99dd_9a12_2d63_babc, "AirYank"),        // perk
    (0x9aa1_583b_79bf_2323, "BlastOff"),       // perk
    (0xbb75_24c6_e062_6321, "CollateralDamage"), // perk
    (0xaeb9_4623_04ed_f8f4, "DEFENSE_BALLISTIC"), // perk
    (0x8e35_08a5_3dbd_000c, "DEFENSE_GEL_PADDING"), // perk
    (0x8420_2970_91b7_9d05, "Finishers"),      // perk
    (0x9322_01fd_57a9_b094, "GADGET_BOMB_RECHARGE II"), // perk
    (0x8765_c057_24fd_95bb, "GADGET_ELECTRIC_RECHARGE"), // perk
    (0x9477_18d3_bd9d_dca0, "GADGET_IMPACT_RECHARGE"), // perk
    (0x8297_9c70_0157_cb1d, "Ground_Strike"),  // perk
    (0x84a2_bd3d_7c01_d35a, "HazardZone"),     // perk
    (0x8f69_dad9_732c_230d, "Point Launch Boost"), // perk
    (0xa0a1_6a7c_5936_40cb, "QuickGlide"),     // perk
    (0x973f_e12d_1e69_fd33, "Swing Kick"),     // perk
    (0x84e5_e365_ae25_a0e7, "WebGrab"),        // perk
    (0x844a_6769_40ce_711f, "GADGET_BOMB"),    // tech
    (0xb537_9d42_6a80_edcf, "GADGET_ELECTRIC"), // tech
    (0xb06f_3ad1_01c3_f72d, "GADGET_MINE"),    // tech
    (0x9bd0_b8c6_44e9_ae59, "SUIT_RESILIENT"), // tech
    (0xb3a7_be42_9245_b3b9, "ShockerBlast"),   // tech
    (0xadae_e08b_d1d2_69dd, "SpiderDrone"),    // tech
];

/// Counted items: the six token currencies (internal names) and gadget ammo.
const COUNTED_ITEMS: [(u64, &str); 13] = [
    (0x9245_3b45_c4aa_b55f, "token_battery"),
    (0x880d_4f9f_8732_b182, "token_microchips"),
    (0xbd2b_928b_34e5_7585, "token_armor"),
    (0xb0cd_5867_26ee_cf10, "token_traversal"),
    (0x89e6_9a8d_1d66_f952, "token_bio"),
    (0x88a9_46f6_01ac_fae8, "token_fiberoptics"),
    (0xa460_7519_0d30_49ac, "ammo_web_blast"),
    (0xa813_0ab0_deac_cb4f, "ammo_electric_web"),
    (0x9b2b_1d44_c9a0_bc2b, "ammo_web_bomb"),
    (0x8ca2_7088_a148_27da, "ammo_trip_mine"),
    (0xa698_5817_dfc9_2605, "ammo_distraction_lure"),
    (0x9dcb_488c_8c1f_cc42, "ammo_shocker_blast"),
    (0xaac3_b26e_4a22_2053, "ammo_air_launcher"),
];

/// Mission names (CRC-32 match against the corpus). Every id in the mission list is named.
/// Challenge and combat challenge ids are mission names too.
const MISSIONS: [&str; 249] = [
    "CHALLENGE_BC_COMBAT_01",
    "CHALLENGE_BC_COMBAT_02",
    "CHALLENGE_BC_DRONE_01",
    "CHALLENGE_BC_EMP_01",
    "CHALLENGE_BC_EMP_02",
    "CHALLENGE_BC_EMP_03",
    "CHALLENGE_BC_GADGET_01",
    "CHALLENGE_BC_GADGET_02",
    "CHALLENGE_BC_GADGET_03",
    "CHALLENGE_HH_BOMB_01",
    "CHALLENGE_HH_CAR_01",
    "CHALLENGE_HH_CAR_02",
    "CHALLENGE_HH_COMBAT_01",
    "CHALLENGE_HH_COMBAT_02",
    "CHALLENGE_HH_DRONE_01",
    "CHALLENGE_HH_DRONE_02",
    "CHALLENGE_HH_GADGET_01",
    "CHALLENGE_HH_GADGET_02",
    "CHALLENGE_HH_STEALTH_01",
    "CHALLENGE_HH_STEALTH_02",
    "CHALLENGE_SS_BOMB_01",
    "CHALLENGE_SS_BOMB_02",
    "CHALLENGE_SS_COMBAT_01",
    "CHALLENGE_SS_COMBAT_02",
    "CHALLENGE_SS_GADGET_01",
    "CHALLENGE_SS_GADGET_02",
    "CHALLENGE_SS_SPIDERBOT_01",
    "CHALLENGE_SS_STEALTH_01",
    "CRIME_CHINATOWN_TEST",
    "CTNS_BC_00_PROLOGUE",
    "CTNS_BC_01_INTRO",
    "CTNS_BC_02_CHASE_02",
    "CTNS_BC_02_DECOY",
    "CTNS_BC_02_INVESTIGATE_01",
    "CTNS_BC_03_MJSTEALTH",
    "CTNS_BC_03_SMBCAT",
    "CTNS_BC_04_FINALE",
    "CTNS_BC_BUBBLE_ANGRY_MJ",
    "CTNS_BC_BUBBLE_MJ_DECRYPTS",
    "CTNS_BC_CRIMEINTRO",
    "CTNS_BC_PIZZA",
    "CTNS_BC_QUEST",
    "CTNS_BC_QUEST_FINAL",
    "CTNS_BC_TM_INTRO",
    "CTNS_BC_TM_WRAPUP",
    "CTNS_HH_BAR",
    "CTNS_HH_BASE_FINAL",
    "CTNS_HH_BASE_INTRO",
    "CTNS_HH_BUBBLE_YURI_01",
    "CTNS_HH_BUBBLE_YURI_02",
    "CTNS_HH_BUBBLE_YURI_03",
    "CTNS_HH_CRIMEINTRO",
    "CTNS_HH_FINALE",
    "CTNS_HH_FINDLOCATION",
    "CTNS_HH_INTRO",
    "CTNS_HH_LASTSTAND",
    "CTNS_HH_LOCKUP",
    "CTNS_HH_PROLOGUE",
    "CTNS_HH_TM_INTRO",
    "CTNS_HH_TM_WRAPUP",
    "CTNS_SS_BUBBLE_01",
    "CTNS_SS_BUBBLE_01_PART_2",
    "CTNS_SS_BUBBLE_03",
    "CTNS_SS_CHASE",
    "CTNS_SS_COLLECTIBLE_QUEST_FINALE",
    "CTNS_SS_COLLECTIBLE_QUEST_INTRO",
    "CTNS_SS_CRIMEINTRO",
    "CTNS_SS_DISASTER",
    "CTNS_SS_FINALE",
    "CTNS_SS_INFILTRATION",
    "CTNS_SS_INTRO",
    "CTNS_SS_QUEST_INTRO",
    "CTNS_SS_QUEST_WRAPUP",
    "CTNS_SS_SB_INTRO",
    "CTNS_SS_SB_MILES_BUBBLE",
    "CTNS_SS_SB_WRAPUP",
    "Core_Tech_Demo",
    "ENCOUNTERS_PROTOTYPE_TEST",
    "GP_A1_BLACK_CAT_INTRO",
    "GP_A1_CITYHALL",
    "GP_A1_CONSTRUCTION",
    "GP_A1_CRIME",
    "GP_A1_EVICTED",
    "GP_A1_FISK",
    "GP_A1_GALLERY",
    "GP_A1_HANDOFF",
    "GP_A1_INSPECTION",
    "GP_A1_LANDMARK_INTRO",
    "GP_A1_LANDMARK_INTRO_POST",
    "GP_A1_RESEARCH_INTRO",
    "GP_A1_RESTAURANT",
    "GP_A1_SHELTER",
    "GP_A1_SHIPYARD",
    "GP_A1_SHUTDOWN",
    "GP_A1_SUIT_CRAFTING",
    "GP_A1_SWING_TUTORIAL",
    "GP_A1_TASKMASTER_INTRO",
    "GP_A2_AUNTMAY",
    "GP_A2_AUNTMAY_POST",
    "GP_A2_BLACKOUT",
    "GP_A2_BUSINESSES",
    "GP_A2_DINNER",
    "GP_A2_ESU",
    "GP_A2_ESU_POST",
    "GP_A2_FUNERAL",
    "GP_A2_GCT",
    "GP_A2_HEALTH",
    "GP_A2_MILES",
    "GP_A2_NEWDAY",
    "GP_A2_NEWDAY_POST",
    "GP_A2_OTTOLEAVES",
    "GP_A2_PENTHOUSE",
    "GP_A2_PENTHOUSE_POST",
    "GP_A2_PRISON",
    "GP_A2_TRUCK",
    "GP_A3_BIOTECH",
    "GP_A3_MAYDIES",
    "GP_A3_MAYSICK",
    "GP_A3_NORMANAPT",
    "GP_A3_NYPD",
    "GP_A3_OTTOFIGHT",
    "GP_A3_PRIS_BASE_INTRO",
    "GP_A3_QUARANTINE",
    "OM_02_PIGEON",
    "OM_02_PIGEON_COLLECT",
    "OM_BASE_DEMON_CHINATOWN",
    "OM_BASE_DEMON_EASTHARLEM",
    "OM_BASE_DEMON_HARLEM",
    "OM_BASE_DEMON_HELLSKITCH",
    "OM_BASE_DEMON_UPPERWEST",
    "OM_BASE_FISK_FINANCIAL_DIST",
    "OM_BASE_FISK_GREENWICH",
    "OM_BASE_FISK_HARLEM",
    "OM_BASE_FISK_UPPEREAST",
    "OM_BASE_FISK_UPPERWEST",
    "OM_BASE_FISK_UPPERWEST_NORTH",
    "OM_BASE_HH_FINANCIAL_DIST",
    "OM_BASE_HH_GREENWICH",
    "OM_BASE_HH_HARLEM",
    "OM_BASE_HH_HELLSKITCH",
    "OM_BASE_PO_CHINATOWN",
    "OM_BASE_PO_GREENWICH",
    "OM_BASE_PO_MIDTOWN",
    "OM_BASE_PRISONER_CHINATOWN",
    "OM_BASE_PRISONER_CLINTON",
    "OM_BASE_PRISONER_FINANCIAL_DIST",
    "OM_BASE_PRISONER_HARLEM",
    "OM_BASE_SABLE_CENTRAL_PARK",
    "OM_BASE_SABLE_HARLEM",
    "OM_BASE_SABLE_MIDTOWN",
    "OM_BASE_SABLE_UPPERWEST",
    "OM_CHIN_ACID_O32",
    "OM_CHIN_COMBAT_PLANT",
    "OM_CHIN_SMOG_Q36",
    "OM_COLLECT_BLACKCAT_FINAL",
    "OM_DEMONS_STORY_LI",
    "OM_DEMONS_STORY_TAIL",
    "OM_FID_WS_FREQUENCY_L44",
    "OM_FID_WS_WEBLESS_L44",
    "OM_FIND_CORRUPTED_01",
    "OM_FIND_CORRUPTED_02",
    "OM_FIND_CORRUPTED_03",
    "OM_FIND_CORRUPTED_04",
    "OM_FIND_CORRUPTED_05",
    "OM_FISK_BASE_INTRO_02",
    "OM_GREN_FISH_G33",
    "OM_GREN_WS_SPIDERBOT_2_J35",
    "OM_HAR_WS_INVISIBLE",
    "OM_HAR_WS_SEISMIC_2_J08",
    "OM_HAR_WS_STEAM_E08",
    "OM_HEK_WS_SMOG_2_E29",
    "OM_MICHAELS_03_OSCORP",
    "OM_MID_WS_ASBESTOS_O28",
    "OM_MID_WS_MIGRATION_J22",
    "OM_MID_WS_PIGEON_O23",
    "OM_MID_WS_UPLINK_I29",
    "OM_MJ_INVESTIGATES_STEALTH",
    "OM_MJ_INVESTIGATES_STEALTH_POST",
    "OM_NYPD_FIN_01",
    "OM_NYPD_FIN_02",
    "OM_NYPD_HAR_01",
    "OM_NYPD_HAR_02",
    "OM_NYPD_HEL_02",
    "OM_UES_WS_DIVE_02_L18",
    "OM_UWS_WS_SEMIPRO_G16",
    "OM_UWS_WS_UPLINK_2_D19",
    "TEMP_COMBAT_CAPTURES",
    "TEMP_MARKETING",
    "TEST_CAR_TAKEDOWN_QUICK",
    "TEST_CITY_LOADER",
    "TEST_CTNS_BOMB_CHALLENGE",
    "TEST_CTNS_CAR_CHALLENGE",
    "TEST_CTNS_DRONE_CHALLENGE",
    "TEST_CTNS_STEALTH_CHALLENGE",
    "TEST_CTNS_TM_PROTOTYPES",
    "TEST_MJ_PHOTO_BOUNTY",
    "TEST_PHOTO_VIGNETTES",
    "TEST_START_MENU",
    "TK_BOMB_000",
    "TK_BOMB_001",
    "TK_BOMB_002",
    "TK_BOMB_003",
    "TK_BOMB_004",
    "TK_BOMB_005",
    "TK_BOMB_006",
    "TK_BOSS_FINALE",
    "TK_BOSS_INTRO",
    "TK_COMBAT_001",
    "TK_COMBAT_002",
    "TK_COMBAT_003",
    "TK_COMBAT_004",
    "TK_COMBAT_005",
    "TK_COMBAT_006",
    "TK_COMBAT_007",
    "TK_COMBAT_008",
    "TK_COMBAT_INTRO",
    "TK_DRONE_000",
    "TK_DRONE_001",
    "TK_DRONE_002",
    "TK_DRONE_003",
    "TK_DRONE_004",
    "TK_DRONE_005",
    "TK_DRONE_006",
    "TK_DRONE_INTRO",
    "TK_STEALTH_000",
    "TK_STEALTH_001",
    "TK_STEALTH_002",
    "TK_STEALTH_003",
    "TK_STEALTH_004",
    "TK_STEALTH_005",
    "TK_STEALTH_006",
    "TK_STEALTH_INTRO",
    "TK_TRAV_001",
    "TK_TRAV_002",
    "TK_TRAV_003",
    "TK_TRAV_004",
    "TK_TRAV_005",
    "TK_TRAV_006",
    "TK_TRAV_INTRO",
    "V10_SHOCKER_BANK",
    "V10_SHOCKER_BANK_POST",
    "V10_SHOCKER_CHASE1",
    "VN_ELECTRO_FIGHT",
    "VN_RHINO_FIGHT",
    "VN_RHINO_MILES",
    "VN_SCORPION_02",
    "VN_TOMBSTONE_FIGHT",
    "VN_TOMBSTONE_TRACK1",
    "VN_TOMBSTONE_TRACK3",
];

/// Unlockable names recovered by CRC-32 match of candidate names against the corpus ids.
/// Names are internal: `SUIT_*` are suits, `POWER_*` suit powers, `GADGET_*` gadget
/// upgrades, `DEFENSE_*` suit mods, the rest skills and suit mods.
const UNLOCKS: [&str; 124] = [
    "AirLauncher",
    "AirMarshal",
    "AirTricks",
    "AirYank",
    "Battle Tech",
    "BioMesh",
    "BioScanner",
    "BlastOff",
    "BlurProjector",
    "BunkerBuster",
    "ChainFinisher",
    "ChargeJump",
    "CollateralDamage",
    "ComboBooster",
    "ConcussionPunch",
    "CounterThrow",
    "DeathBlossom",
    "DEFENSE_BALLISTIC",
    "DEFENSE_GEL_PADDING",
    "DefenseShield",
    "DischargePowerCells",
    "DoubleDamage",
    "ElectricBlast",
    "ElectricPunch",
    "FinalSuitPower",
    "Finishers",
    "GADGET_BOMB",
    "GADGET_BOMB_RADIUS",
    "GADGET_BOMB_RADIUS II",
    "GADGET_BOMB_RECHARGE II",
    "GADGET_BOMB_RECHARGE III",
    "GADGET_ELECTRIC",
    "GADGET_ELECTRIC_RADIUS",
    "GADGET_ELECTRIC_RECHARGE",
    "GADGET_ELECTRIC_RECHARGE II",
    "GADGET_IMPACT_CAPACITY",
    "GADGET_IMPACT_CAPACITY II",
    "GADGET_IMPACT_RECHARGE",
    "GADGET_IMPACT_RECHARGE II",
    "GADGET_MINE",
    "GADGET_MINE_RECHARGE",
    "GADGET_MINE_RECHARGE II",
    "GadgetRefill",
    "Ground_Strike",
    "GroundPoundDamage",
    "HazardZone",
    "HealingFactor",
    "Holo Decoy",
    "IronArms",
    "LastStand",
    "LifeSupport",
    "LongStrike",
    "LowGravity",
    "NegativeBlast",
    "NoirSuitPower",
    "Overpowered",
    "PerfectDodge",
    "PerfectDodgeKO",
    "PerfectHit",
    "Point Launch Boost",
    "POWER_KINETIC",
    "POWER_STORMBOLT",
    "ProximitySensor",
    "QuickGlide",
    "QuickRecovery",
    "Quip",
    "ReducedBulletDamage",
    "RockNRoll",
    "ScareTactics",
    "ShockerBlast",
    "SpiderBro",
    "SpiderDrone",
    "SpinCycle",
    "StealthCocoon",
    "StealthStrike",
    "StunImmunity",
    "SUIT_2099",
    "SUIT_2099_WHITE",
    "SUIT_AMAZING",
    "SUIT_ANTIOCK",
    "SUIT_BLACK",
    "SUIT_CLASSIC",
    "SUIT_CLASSIC_DAMAGED",
    "SUIT_ELECTRO",
    "SUIT_FFHSTEALTH",
    "SUIT_FINAL",
    "SUIT_I20",
    "SUIT_IRON",
    "SUIT_IRONSPIDER",
    "SUIT_MAKESHIFT",
    "SUIT_MCU",
    "SUIT_NOIR",
    "SUIT_NWH",
    "SUIT_NWHBLACK",
    "SUIT_PUNK",
    "SUIT_RESILIENT",
    "SUIT_SCARLET",
    "SUIT_SPIDERVERSE",
    "SUIT_SPIRIT",
    "SUIT_STEALTH",
    "SUIT_UK",
    "SUIT_UPGRADED",
    "SUIT_VINTAGE",
    "SUIT_WEBBED",
    "SUIT_WRESTLER",
    "SurpriseAttack",
    "Swing Kick",
    "ThreatSensor",
    "ThrowRockets",
    "Velocity",
    "Vengeance",
    "VibraniumAlloy",
    "WeaponYankHeavy",
    "WeaponYankLight",
    "WeaponYankThrow",
    "WebbedStriker",
    "WebblastKnockback",
    "WebCascade",
    "WebGrab",
    "WebShooter",
    "WebStrikeRange",
    "WingedStriker",
    "WreckingBall",
    "XPBooster",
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
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 78)))]
    unlocked: u32,
    /// Unlocked achievements by Steam API name, in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 78)))]
    entries: Vec<Achievement>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Achievement {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[ -~]{1,64}$")))]
    id: String,
    /// Unix seconds. The PC release is 2022-08-12; 2020-01-01 to 2100 is a sanity window
    /// for wrong clocks.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_577_836_800_u64, max = 4_102_444_800_u64))
    )]
    unlocked_at: Option<u64>,
}

/// An item config asset id, with the config's file name (or the granting unlock's name) when
/// this module knows it.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct ConfigItem {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[ -~]{1,64}$")))]
    name: Option<&'static str>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Loadout {
    /// Suit slot of the loadout (a `TechItemPrius` config of the equip inventory).
    #[serde(skip_serializing_if = "Option::is_none")]
    suit: Option<ConfigItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    suit_power: Option<ConfigItem>,
    /// The three suit mod slots, empty slots left out.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    suit_mods: Vec<ConfigItem>,
    /// The gadget selected on the gadget wheel.
    #[serde(skip_serializing_if = "Option::is_none")]
    selected_gadget: Option<ConfigItem>,
    /// Actor asset id of the `Spider-Man` character: the model of the suit worn, hex.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    suit_actor_id: Option<String>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct InventoryItem {
    /// `perk`: skills, suit powers, suit mods and gadget upgrades; `tech`: suits and suit
    /// parts; `loadout_reward`, `weapon`: gadgets; `vanity`.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["perk", "tech", "loadout_reward", "weapon", "vanity"])))]
    kind: &'static str,
    /// The config asset id, hex.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    id: String,
    /// The config's file name or, for ids matched across saves, the granting unlock's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[ -~]{1,64}$")))]
    name: Option<&'static str>,
    /// Items are held once or twice; 99 is a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    count: u32,
    /// Also held by the equip inventory (`GameEquipInventory`): gadgets on the wheel and the
    /// active suit, skills and perks.
    in_equip_inventory: bool,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Profile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    new_game_plus_unlocked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 31)))]
    last_slot: Option<u64>,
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
    /// The game's own save time, local time of the player's PC, to the minute.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])T([01]\d|2[0-3]):[0-5]\d$"
        ))
    )]
    saved_at: Option<String>,
    integrity: Integrity,
    /// A brand-new slot (before the prologue) has no hero, missions or progress sections.
    started: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100.0)))]
    completion_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 360_000_000)))]
    playtime_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 50)))]
    level: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3_000_000)))]
    xp: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 56)))]
    skill_points_unspent: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["friendly_neighborhood", "friendly", "amazing", "spectacular", "ultimate"])))]
    difficulty: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["friendly_neighborhood", "friendly", "amazing", "spectacular", "ultimate"])))]
    lowest_difficulty: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    new_game_plus: Option<bool>,
    /// Mirrors the profile flag: set once the story is finished on this account.
    #[serde(skip_serializing_if = "Option::is_none")]
    new_game_plus_unlocked: Option<bool>,
    /// A New Game+ slot that has not left the prologue yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    new_game_plus_new_game: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    loadout: Option<Loadout>,
    #[serde(skip_serializing_if = "Option::is_none")]
    story: Option<Story>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unlocks: Option<Unlocks>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inventory: Option<Inventory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    towers: Option<Towers>,
    #[serde(skip_serializing_if = "Option::is_none")]
    landmarks: Option<Landmarks>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 31)))]
    challenges: Vec<Challenge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    combat_challenges: Option<CombatChallenges>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 27)))]
    benchmarks: Vec<Benchmark>,
    #[serde(skip_serializing_if = "Option::is_none")]
    trophy_counters: Option<TrophyCounters>,
    #[serde(skip_serializing_if = "Option::is_none")]
    puzzles: Option<Puzzles>,
    /// Open-world collectibles with placed items, by `CollectibleType`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 17)))]
    collectibles: Vec<Collectible>,
    #[serde(skip_serializing_if = "Option::is_none")]
    crimes: Option<Crimes>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Collectible {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    type_index: u32,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 32)))]
    kind: &'static str,
    // No hard cap per type: the placed counts are 54, 12, 11 and 440 in every corpus file;
    // 1000 is a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    collected: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    placed: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 9)))]
    districts: Vec<DistrictProgress>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct DistrictProgress {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["midtown", "hells_kitchen", "greenwich_village", "chinatown", "financial_district", "harlem", "upper_east_side", "upper_west_side", "central_park"])))]
    district: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    collected: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    placed: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Crimes {
    /// Completed crime instances (each spawn point once); no game cap is known, so the bound
    /// is a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    completed: u32,
    /// Crime types with a completion or a best time.
    #[cfg_attr(feature = "schemas", schemars(length(max = 67)))]
    types: Vec<CrimeTypeProgress>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 9)))]
    districts: Vec<DistrictCrimes>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct CrimeTypeProgress {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 66)))]
    type_index: u32,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 40)))]
    name: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    completed: u32,
    /// Fastest completion; the game writes 300 s (or -1) until the first completion.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 300.0)))]
    best_seconds: Option<f64>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct DistrictCrimes {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["midtown", "hells_kitchen", "greenwich_village", "chinatown", "financial_district", "harlem", "upper_east_side", "upper_west_side", "central_park"])))]
    district: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    completed: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Integrity {
    /// The format has no checksum or signature; this is always false.
    #[cfg_attr(feature = "schemas", schemars(extend("const" = false)))]
    checksum_present: bool,
    /// DAT1 container version: 8 for Remastered, 9 for Spider-Man 2.
    #[cfg_attr(feature = "schemas", schemars(range(min = 8, max = 8)))]
    container_version: u32,
    size_matches: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    sections: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    sections_out_of_bounds: u32,
    /// The packed binary sections this parser reads decoded with their declared counts.
    progression_decoded: bool,
    inventory_decoded: bool,
    missions_decoded: bool,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Story {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["act_1", "act_2", "act_3"])))]
    act: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    active_mission: Option<Named>,
    /// Main story missions (`GP_A<act>_...`; 45 in the mission list, all named) completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 45)))]
    main_missions_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 45)))]
    main_missions_total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(min = 3, max = 3)))]
    act_missions: Vec<ActProgress>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    missions_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    missions_available: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    missions_total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 400)))]
    missions: Vec<Mission>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct ActProgress {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["act_1", "act_2", "act_3"])))]
    act: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 45)))]
    completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 45)))]
    total: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Mission {
    /// CRC-32 of the internal mission name.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4_294_967_295_u32)))]
    id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
    /// 0 inactive (left out of the list), 1 available, 2 active, 3 finishing, 4 completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4)))]
    state: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Named {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4_294_967_294_u32)))]
    id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Unlocks {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    owned: u32,
    /// Unlocked for purchase but not bought yet.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    purchasable: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    total: u32,
    /// Owned or purchasable entries only.
    #[cfg_attr(feature = "schemas", schemars(length(max = 400)))]
    entries: Vec<Unlock>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Unlock {
    id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
    owned: bool,
    purchasable: bool,
    flags: u8,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Inventory {
    /// Skills, suit powers, suit mods and gadget upgrades the hero holds (`PerkItemPrius`,
    /// distinct over the general and equip inventories).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    perks: u32,
    /// Gadgets held, web shooter and photo gadget included (`WeaponItemPrius`, distinct). The
    /// gadgets on the wheel are in the equip inventory only.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    gadgets: u32,
    /// `TechItemPrius` items, distinct (the suit slot of the loadout is one of them).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    items_e31fb216: u32,
    /// `LoadoutRewardItemPrius` items, distinct.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    items_7f81a0ae: u32,
    /// Distinct items of all inventories, counted tokens and ammo included.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    total_items: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    counted: Vec<CountedItem>,
    /// Every distinct item of the hero's inventories except the counted tokens and ammo.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    items: Vec<InventoryItem>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct CountedItem {
    /// The 8-byte config asset id, hex.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 32)))]
    name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9_999)))]
    count: u64,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Towers {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 26)))]
    activated: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 26)))]
    available: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 26)))]
    locked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 26)))]
    total: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Landmarks {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 113)))]
    discovered: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 113)))]
    on_map: u32,
    /// Map points of interest the list tracks (landmarks, photo ops and more).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 113)))]
    total: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Challenge {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4_294_967_295_u32)))]
    id: u32,
    /// Taskmaster (`TK_*`) or Screwball (`CHALLENGE_*`) mission name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000_000)))]
    best_score: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    medal: u8,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct CombatChallenges {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 55)))]
    completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 55)))]
    total: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 55)))]
    entries: Vec<CombatChallenge>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct CombatChallenge {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4_294_967_295_u32)))]
    id: u32,
    /// Enemy bases are `OM_BASE_*` missions; the unnamed ones track crimes.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
    completed: bool,
    /// No game cap is known; one day is a sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 86_400.0)))]
    best_seconds: Option<f64>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Benchmark {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4_294_967_295_u32)))]
    id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1e15)))]
    value: f64,
}

#[derive(Serialize, Default)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct TrophyCounters {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295_u32)))]
    car_takedowns: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295_u32)))]
    emotes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295_u32)))]
    fast_travels: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295_u32)))]
    flocks_disturbed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295_u32)))]
    kill_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295_u32)))]
    pairs_webbed_together: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967_295_u32)))]
    perfect_dodges: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    suits_equipped: Option<u64>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
struct Puzzles {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    circuit_sets_unlocked: u32,
    /// Circuit puzzle levels completed (set bits of each set's completion flags).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    circuit_levels_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    spectrograph_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    spectrograph_optional_completed: u32,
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
        let Ok(bytes) = file.read_prefix(MAX_FILE_BYTES) else {
            continue;
        };
        if stem == "-userprefs" {
            profile = read_profile(&bytes, &file.relative_path).or(profile);
            continue;
        }
        let Some((slot, manual_index)) = slot_kind(stem) else {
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

/// `slot0-s` is the slot's autosave, `slot0-s-manual-2` a manual save of that slot.
fn slot_kind(stem: &str) -> Option<(u32, Option<u32>)> {
    let (slot, rest) = stem.strip_prefix("slot")?.split_once("-s")?;
    let slot = slot.parse().ok()?;
    match rest {
        "" => Some((slot, None)),
        _ => Some((slot, Some(rest.strip_prefix("-manual-")?.parse().ok()?))),
    }
}

fn read_profile(bytes: &[u8], file: &str) -> Option<Profile> {
    let dat1 = Dat1::parse(bytes)?;
    let objects = dat1.objects_padded();
    let prefs = objects
        .iter()
        .find(|object| object.get("NewGamePlusUnlocked").is_some())?;
    Some(Profile {
        file: file.to_owned(),
        new_game_plus_unlocked: prefs.bool("NewGamePlusUnlocked"),
        last_slot: prefs.u64("LastSlot"),
    })
}

fn section_objects<'a>(dat1: &Dat1<'a>, tag: u32) -> Vec<Object<'a>> {
    let Some(section) = dat1.sections.iter().find(|section| section.tag == tag) else {
        return Vec::new();
    };
    dat1.objects_in_padded(section, &mut Budget::new())
}

fn read_slot(bytes: &[u8], file: &str, slot: u32, manual_index: Option<u32>) -> Option<Slot> {
    let dat1 = Dat1::parse(bytes)?;
    let checkpoint_objects = section_objects(&dat1, SECTION_CHECKPOINT);
    let save = checkpoint_objects
        .iter()
        .find(|object| object.get("GamePercent").is_some());
    let segments = section_objects(&dat1, SECTION_SEGMENTS);

    let progression = dat1.section(SECTION_PROGRESSION).and_then(progression);
    let hero = dat1.section(SECTION_HERO).and_then(hero);
    let missions = dat1.section(SECTION_MISSIONS).and_then(missions);
    let started = dat1.section(SECTION_HERO).is_some() || dat1.section(SECTION_MISSIONS).is_some();

    let integrity = Integrity {
        checksum_present: false,
        container_version: dat1.version,
        size_matches: dat1.size_matches(),
        sections: u32::try_from(dat1.sections.len()).unwrap_or(u32::MAX),
        sections_out_of_bounds: u32::try_from(dat1.sections_out_of_bounds).unwrap_or(u32::MAX),
        progression_decoded: progression.is_some(),
        inventory_decoded: hero.is_some(),
        missions_decoded: missions.is_some(),
    };

    let active_mission = save
        .and_then(|save| save.u64("ActiveMissionHash"))
        .and_then(|hash| u32::try_from(hash).ok())
        .filter(|hash| *hash != 0 && *hash != u32::MAX)
        .map(|id| Named {
            id,
            name: mission_name(id),
        });
    let story = missions.map(|missions| story(missions, active_mission));

    let (xp, skill_points, unlocks, loadout_slots) = match progression {
        Some(p) => (Some(p.xp), Some(p.skill_points), Some(p.unlocks), p.loadout),
        None => (None, None, None, Vec::new()),
    };
    let (inventory, selected_gadget, suit_actor) = match hero {
        Some(hero) => (Some(hero.inventory), hero.selected_gadget, hero.suit_actor),
        None => (None, None, None),
    };
    let loadout = loadout(&loadout_slots, selected_gadget, suit_actor);

    Some(Slot {
        file: file.to_owned(),
        slot,
        kind: if manual_index.is_some() {
            "manual"
        } else {
            "autosave"
        },
        manual_index,
        saved_at: save
            .and_then(|save| save.u64("LastSaveTime"))
            .and_then(packed_time),
        integrity,
        started,
        completion_percent: save
            .and_then(|save| save.get("GamePercent"))
            .and_then(completion_percent),
        playtime_seconds: segments.iter().find_map(playthrough_seconds),
        level: save
            .and_then(|save| save.u64("PlayerLevel"))
            .filter(|level| *level > 0),
        xp: xp.filter(|_| started),
        skill_points_unspent: skill_points.filter(|_| started),
        difficulty: save
            .and_then(|save| save.u64("SlotDifficulty"))
            .and_then(difficulty_name),
        lowest_difficulty: save
            .and_then(|save| save.u64("LowestDifficultyEverSet"))
            .and_then(difficulty_name),
        new_game_plus: save.and_then(|save| save.bool("NewGamePlus")),
        new_game_plus_unlocked: save.and_then(|save| save.bool("NewGamePlusUnlocked")),
        new_game_plus_new_game: save.and_then(|save| save.bool("NewGamePlusNewGame")),
        loadout: loadout.filter(|_| started),
        story,
        unlocks: unlocks.filter(|_| started),
        inventory,
        towers: first_object(&dat1, SECTION_TOWERS, "TowerData").and_then(towers),
        landmarks: first_object(&dat1, SECTION_LANDMARKS, "LandmarkData").and_then(landmarks),
        challenges: dat1
            .section(SECTION_CHALLENGES)
            .and_then(challenges)
            .unwrap_or_default(),
        combat_challenges: first_object(&dat1, SECTION_COMBAT_CHALLENGES, "Challenges")
            .and_then(combat_challenges),
        benchmarks: first_object(&dat1, SECTION_BENCHMARKS, "Benchmarks")
            .map(benchmarks)
            .unwrap_or_default(),
        trophy_counters: first_object(&dat1, SECTION_TROPHIES, "Trophies").map(trophy_counters),
        puzzles: checkpoint_objects.iter().find_map(puzzles),
        collectibles: dat1
            .section(SECTION_COLLECTIBLES)
            .and_then(collectibles)
            .unwrap_or_default(),
        crimes: dat1.section(SECTION_CRIMES).and_then(crimes),
    })
}

/// Decodes the section's objects and keeps the first one with `field`, by value.
fn first_object<'a>(dat1: &Dat1<'a>, tag: u32, field: &str) -> Option<Object<'a>> {
    section_objects(dat1, tag)
        .into_iter()
        .find(|object| object.get(field).is_some())
}

/// `year << 20 | month << 16 | day << 11 | hour << 6 | minute`, in the PC's local time.
fn packed_time(value: u64) -> Option<String> {
    let year = value >> 20;
    let month = (value >> 16) & 0xf;
    let day = (value >> 11) & 0x1f;
    let hour = (value >> 6) & 0x1f;
    let minute = value & 0x3f;
    let valid = (2018..=2100).contains(&year)
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60;
    valid.then(|| format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}"))
}

/// `GamePercent` is a 0..1 float; a slot that never started stores the integer 0.
fn completion_percent(value: &Value<'_>) -> Option<f64> {
    match value {
        Value::Float(value) if (0.0..=1.0).contains(value) => Some((value * 1000.0).round() / 10.0),
        Value::Unsigned(0) | Value::Signed(0) => Some(0.0),
        _ => None,
    }
}

fn playthrough_seconds(segments: &Object<'_>) -> Option<u64> {
    segments
        .object("Segments")?
        .objects()
        .filter(|segment| segment.str("SegmentType") == Some("Playthrough"))
        .filter_map(|segment| segment.f64("Duration"))
        .filter(|seconds| *seconds >= 0.0 && *seconds < 1e12)
        .map(|seconds| seconds as u64)
        .max()
}

fn difficulty_name(level: u64) -> Option<&'static str> {
    Some(match level {
        0 => "friendly_neighborhood",
        1 => "friendly",
        2 => "amazing",
        3 => "spectacular",
        4 => "ultimate",
        _ => return None,
    })
}

fn mission_name(id: u32) -> Option<&'static str> {
    MISSIONS
        .iter()
        .find(|name| name_hash(name.as_bytes()) == id)
        .copied()
}

fn unlock_name(id: u32) -> Option<&'static str> {
    UNLOCKS
        .iter()
        .find(|name| name_hash(name.as_bytes()) == id)
        .copied()
}

struct ProgressionData {
    xp: u64,
    skill_points: u64,
    unlocks: Unlocks,
    /// The suit loadout slots: suit, suit power, three suit mods, three unused.
    loadout: Vec<u64>,
}

fn progression(section: &[u8]) -> Option<ProgressionData> {
    let mut reader = Reader::new(section);
    if reader.u8()? != 9 {
        return None;
    }
    reader.skip(8)?;
    let xp = reader.u32()?;
    reader.skip(12)?;
    let skill_points = reader.u32()?;
    let count = reader.u32()? as usize;
    if count > MAX_ENTRIES || count > reader.remaining() / 8 {
        return None;
    }
    let mut unlocks = Unlocks {
        owned: 0,
        purchasable: 0,
        total: 0,
        entries: Vec::with_capacity(count),
    };
    for _ in 0..count {
        let id = reader.u32()?;
        let owned = reader.u8()? == 1;
        let flags = reader.u8()?;
        let purchasable = reader.u8()? == 1;
        reader.u8()?;
        unlocks.total += 1;
        unlocks.owned += u32::from(owned);
        unlocks.purchasable += u32::from(purchasable && !owned);
        if !owned && !purchasable {
            continue;
        }
        unlocks.entries.push(Unlock {
            id,
            name: unlock_name(id),
            owned,
            purchasable,
            flags,
        });
    }
    unlocks.entries.sort_by_key(|unlock| unlock.id);
    Some(ProgressionData {
        xp: u64::from(xp),
        skill_points: u64::from(skill_points),
        unlocks,
        loadout: loadout_slots(&mut reader).unwrap_or_default(),
    })
}

/// u32 slot count, then one u64 config id per slot (0 when empty).
fn loadout_slots(reader: &mut Reader<'_>) -> Option<Vec<u64>> {
    let count = reader.u32()? as usize;
    if count > MAX_LOADOUT_SLOTS {
        return None;
    }
    (0..count).map(|_| reader.u64()).collect()
}

fn loadout(
    slots: &[u64],
    selected_gadget: Option<u64>,
    suit_actor: Option<u64>,
) -> Option<Loadout> {
    let slot = |index: usize| slots.get(index).copied().filter(|id| *id != 0);
    let loadout = Loadout {
        suit: slot(0).map(config_item),
        suit_power: slot(1).map(config_item),
        suit_mods: (2..5).filter_map(slot).map(config_item).collect(),
        selected_gadget: selected_gadget.filter(|id| *id != 0).map(config_item),
        suit_actor_id: suit_actor
            .filter(|id| *id != 0)
            .map(|id| format!("{id:016x}")),
    };
    let empty = loadout.suit.is_none()
        && loadout.suit_power.is_none()
        && loadout.suit_mods.is_empty()
        && loadout.selected_gadget.is_none()
        && loadout.suit_actor_id.is_none();
    (!empty).then_some(loadout)
}

fn config_item(id: u64) -> ConfigItem {
    ConfigItem {
        id: format!("{id:016x}"),
        name: item_name(id),
    }
}

fn item_name(id: u64) -> Option<&'static str> {
    ITEM_NAMES
        .iter()
        .chain(MATCHED_ITEMS.iter())
        .find(|(config, _)| *config == id)
        .map(|(_, name)| *name)
}

struct HeroData {
    inventory: Inventory,
    selected_gadget: Option<u64>,
    suit_actor: Option<u64>,
}

/// One inventory chunk: u32 class CRC, u32 length, then `TVNI`, u32 count, the items and a
/// trailer that differs per inventory.
struct InventoryChunk<'a> {
    class: u32,
    items: Vec<(u32, &'a [u8])>,
    trailer: &'a [u8],
}

fn inventory_chunk<'a>(reader: &mut Reader<'a>) -> Option<InventoryChunk<'a>> {
    let class = reader.u32()?;
    let length = reader.u32()? as usize;
    let mut body = Reader::new(reader.take(length)?);
    if body.take(4)? != b"TVNI" {
        return None;
    }
    let count = body.u32()? as usize;
    if count > MAX_ENTRIES || count > body.remaining() / 8 {
        return None;
    }
    let mut items = Vec::with_capacity(count);
    for _ in 0..count {
        let item_type = body.u32()?;
        let len = body.u32()? as usize;
        items.push((item_type, body.take(len)?));
    }
    let trailer = body.take(body.remaining())?;
    Some(InventoryChunk {
        class,
        items,
        trailer,
    })
}

fn hero(section: &[u8]) -> Option<HeroData> {
    let mut reader = Reader::new(section);
    // The general inventory comes first and is required; the others are read when present.
    let mut chunks = vec![inventory_chunk(&mut reader)?];
    for _ in 1..INVENTORY_CHUNKS {
        let Some(chunk) = inventory_chunk(&mut reader) else {
            break;
        };
        chunks.push(chunk);
    }
    let suit_actor = (chunks.len() == INVENTORY_CHUNKS)
        .then(|| suit_actor(&mut reader))
        .flatten();
    let selected_gadget = chunks
        .iter()
        .find(|chunk| chunk.class == INVENTORY_EQUIP)
        .and_then(|chunk| u64_le(chunk.trailer, 12));

    let mut inventory = Inventory {
        perks: 0,
        gadgets: 0,
        items_e31fb216: 0,
        items_7f81a0ae: 0,
        total_items: 0,
        counted: Vec::new(),
        items: Vec::new(),
    };
    for chunk in &chunks {
        let equip = chunk.class == INVENTORY_EQUIP;
        for (item_type, payload) in &chunk.items {
            let Some((config, count)) = item_config_and_count(*item_type, payload) else {
                continue;
            };
            let id = format!("{config:016x}");
            if *item_type == ITEM_COUNTED {
                if inventory.counted.iter().any(|item| item.id == id) {
                    continue;
                }
                inventory.total_items += 1;
                inventory.counted.push(CountedItem {
                    name: COUNTED_ITEMS
                        .iter()
                        .find(|(counted, _)| *counted == config)
                        .map(|(_, name)| *name),
                    id,
                    count: u64::from(count),
                });
                continue;
            }
            let Some(kind) = item_kind(*item_type) else {
                continue;
            };
            if let Some(item) = inventory
                .items
                .iter_mut()
                .find(|item| item.kind == kind && item.id == id)
            {
                item.in_equip_inventory |= equip;
                item.count = item.count.max(count);
                continue;
            }
            if inventory.items.len() >= MAX_ITEMS {
                continue;
            }
            inventory.total_items += 1;
            match *item_type {
                ITEM_PERK => inventory.perks += 1,
                ITEM_WEAPON => inventory.gadgets += 1,
                ITEM_E31F => inventory.items_e31fb216 += 1,
                ITEM_7F81 => inventory.items_7f81a0ae += 1,
                _ => {}
            }
            inventory.items.push(InventoryItem {
                kind,
                name: item_name(config),
                id,
                count,
                in_equip_inventory: equip,
            });
        }
    }
    inventory.counted.sort_by(|a, b| a.id.cmp(&b.id));
    inventory
        .items
        .sort_by(|a, b| (a.kind, &a.id).cmp(&(b.kind, &b.id)));
    Some(HeroData {
        inventory,
        selected_gadget,
        suit_actor,
    })
}

fn item_kind(item_type: u32) -> Option<&'static str> {
    Some(match item_type {
        ITEM_PERK => "perk",
        ITEM_WEAPON => "weapon",
        ITEM_E31F => "tech",
        ITEM_7F81 => "loadout_reward",
        ITEM_VANITY => "vanity",
        _ => return None,
    })
}

/// After the inventories: u32, u32, u32 count, then (u32 character name CRC, u64 actor id).
fn suit_actor(reader: &mut Reader<'_>) -> Option<u64> {
    reader.skip(8)?;
    let count = reader.u32()? as usize;
    if count > MAX_CHARACTERS {
        return None;
    }
    for _ in 0..count {
        let character = reader.u32()?;
        let actor = reader.u64()?;
        if character == CHARACTER_SPIDER_MAN {
            return Some(actor);
        }
    }
    None
}

/// Presence mask (two bytes for perks, gadgets and vanity items, one for the rest), u64
/// instance id, the big-endian config id, u32 count.
fn item_config_and_count(item_type: u32, payload: &[u8]) -> Option<(u64, u32)> {
    let mask = match item_type {
        ITEM_PERK | ITEM_WEAPON | ITEM_VANITY => 2,
        _ => 1,
    };
    let config = payload.get(mask + 8..mask + 16)?;
    let config = u64::from_be_bytes(config.try_into().ok()?);
    let count = u32_le(payload, mask + 16)?;
    Some((config, count))
}

struct MissionEntry {
    id: u32,
    state: u32,
}

fn missions(section: &[u8]) -> Option<Vec<MissionEntry>> {
    let mut reader = Reader::new(section);
    if reader.take(4)? != b"XFSM" {
        return None;
    }
    reader.u32()?;
    reader.u8()?;
    let count = reader.u32()? as usize;
    if count > MAX_ENTRIES || count > reader.remaining() / 14 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let id = reader.u32()?;
        let state = reader.u32()?;
        reader.skip(6)?;
        if id != 0 {
            out.push(MissionEntry { id, state });
        }
    }
    Some(out)
}

fn act_of(name: &str) -> Option<&'static str> {
    if name.starts_with("GP_A1_") {
        Some("act_1")
    } else if name.starts_with("GP_A2_") {
        Some("act_2")
    } else if name.starts_with("GP_A3_") {
        Some("act_3")
    } else {
        None
    }
}

/// The list is sorted by name, so an unnamed entry between two named entries of the same act
/// belongs to that act.
fn mission_acts(missions: &[MissionEntry]) -> Vec<Option<&'static str>> {
    let named: Vec<Option<Option<&'static str>>> = missions
        .iter()
        .map(|mission| mission_name(mission.id).map(act_of))
        .collect();
    let mut acts = Vec::with_capacity(missions.len());
    for (index, entry) in named.iter().enumerate() {
        let act = match entry {
            Some(act) => *act,
            None => {
                let before = named[..index].iter().rev().find_map(|e| *e);
                let after = named
                    .get(index + 1..)
                    .unwrap_or_default()
                    .iter()
                    .find_map(|e| *e);
                match (before, after) {
                    (Some(a), Some(b)) if a == b => a,
                    _ => None,
                }
            }
        };
        acts.push(act);
    }
    acts
}

fn story(missions: Vec<MissionEntry>, active_mission: Option<Named>) -> Story {
    let acts = mission_acts(&missions);
    let mut act_missions: Vec<ActProgress> = ["act_1", "act_2", "act_3"]
        .into_iter()
        .map(|act| ActProgress {
            act,
            completed: 0,
            total: 0,
        })
        .collect();
    for (mission, act) in missions.iter().zip(&acts) {
        if let Some(progress) = act_missions.iter_mut().find(|p| Some(p.act) == *act) {
            progress.total += 1;
            progress.completed += u32::from(mission.state == MISSION_COMPLETE);
        }
    }
    let current_act = active_mission
        .as_ref()
        .and_then(|mission| mission.name)
        .and_then(act_of)
        .or_else(|| {
            // Otherwise the latest act with a completed mission.
            act_missions
                .iter()
                .rev()
                .find(|progress| progress.completed > 0)
                .map(|progress| progress.act)
        });
    Story {
        act: current_act,
        active_mission,
        main_missions_completed: act_missions.iter().map(|p| p.completed).sum(),
        main_missions_total: act_missions.iter().map(|p| p.total).sum(),
        act_missions,
        missions_completed: count(&missions, |m| m.state == MISSION_COMPLETE),
        missions_available: count(&missions, |m| m.state == 1),
        missions_total: u32::try_from(missions.len()).unwrap_or(u32::MAX),
        missions: missions
            .iter()
            .filter(|mission| mission.state != 0)
            .map(|mission| Mission {
                id: mission.id,
                name: mission_name(mission.id),
                state: mission.state,
            })
            .collect(),
    }
}

fn count<T>(items: &[T], predicate: impl Fn(&T) -> bool) -> u32 {
    u32::try_from(items.iter().filter(|item| predicate(item)).count()).unwrap_or(u32::MAX)
}

fn challenges(section: &[u8]) -> Option<Vec<Challenge>> {
    let mut reader = Reader::new(section);
    reader.u32()?;
    let count = reader.u32()? as usize;
    if count > MAX_ENTRIES || count > reader.remaining() / 9 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let id = reader.u32()?;
        out.push(Challenge {
            id,
            name: mission_name(id),
            best_score: reader.u32()?,
            medal: reader.u8()?,
        });
    }
    out.sort_by_key(|challenge| challenge.id);
    Some(out)
}

fn object_list<'o, 'a>(object: &'o Object<'a>, field: &str) -> Vec<&'o Object<'a>> {
    object
        .array(field)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_object)
        .collect()
}

fn towers(object: Object<'_>) -> Option<Towers> {
    let list = object_list(&object, "TowerData");
    let state = |name: &str| count(&list, |tower| tower.str("State") == Some(name));
    Some(Towers {
        activated: state("kActivated"),
        available: state("kAvailable"),
        locked: state("kLocked"),
        total: u32::try_from(list.len()).ok()?,
    })
}

fn landmarks(object: Object<'_>) -> Option<Landmarks> {
    let list = object_list(&object, "LandmarkData");
    Some(Landmarks {
        discovered: count(&list, |l| l.bool("Discovered") == Some(true)),
        on_map: count(&list, |l| l.bool("OnMap") == Some(true)),
        total: u32::try_from(list.len()).ok()?,
    })
}

fn combat_challenges(object: Object<'_>) -> Option<CombatChallenges> {
    let list = object_list(&object, "Challenges");
    let mut entries: Vec<CombatChallenge> = list
        .iter()
        .filter_map(|challenge| {
            let id = u32::try_from(challenge.u64("NameHash")?).ok()?;
            Some(CombatChallenge {
                id,
                name: mission_name(id),
                completed: challenge.bool("CompletedOnce") == Some(true),
                best_seconds: challenge
                    .f64("BestTime")
                    .filter(|seconds| (0.0..NO_TIME).contains(seconds))
                    .map(round2),
            })
        })
        .filter(|challenge| challenge.id != 0)
        .collect();
    entries.sort_by_key(|challenge| challenge.id);
    Some(CombatChallenges {
        completed: count(&list, |c| c.bool("CompletedOnce") == Some(true)),
        total: u32::try_from(list.len()).ok()?,
        entries,
    })
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn benchmarks(object: Object<'_>) -> Vec<Benchmark> {
    let mut out: Vec<Benchmark> = object_list(&object, "Benchmarks")
        .into_iter()
        .filter_map(|benchmark| {
            let id = u32::try_from(benchmark.u64("SaveHash")?).ok()?;
            Some(Benchmark {
                id,
                name: BENCHMARKS
                    .iter()
                    .find(|name| name_hash(name.as_bytes()) == id)
                    .copied(),
                value: benchmark.f64("CurrentValue")?,
            })
        })
        .collect();
    out.sort_by_key(|benchmark| benchmark.id);
    out
}

fn trophy_counters(object: Object<'_>) -> TrophyCounters {
    let mut out = TrophyCounters::default();
    for trophy in object_list(&object, "Trophies") {
        let Some(data) = trophy.path(&["TrophyData", "Obj"]) else {
            continue;
        };
        for field in &data.fields {
            // `SuitsEquipped` is a list of suit hashes, written as a bare value when it
            // holds one suit; the other counters are plain numbers.
            let value = match (&field.value, field.name) {
                (Value::Array(items), _) => u64::try_from(items.len()).ok(),
                (other, "SuitsEquipped") => Some(u64::from(other.as_u64().is_some_and(|v| v != 0))),
                (other, _) => other.as_u64(),
            };
            let slot = match field.name {
                "CarTakedowns" => &mut out.car_takedowns,
                "Emotes" => &mut out.emotes,
                "FastTravels" => &mut out.fast_travels,
                "FlocksDisturbed" => &mut out.flocks_disturbed,
                "KillCount" => &mut out.kill_count,
                "PairsWebbedTogether" => &mut out.pairs_webbed_together,
                "PerfectDodges" => &mut out.perfect_dodges,
                "SuitsEquipped" => &mut out.suits_equipped,
                _ => continue,
            };
            *slot = value;
        }
    }
    out
}

fn puzzles(save: &Object<'_>) -> Option<Puzzles> {
    let circuit = save.object("CircuitPuzzleSave")?;
    let sets = object_list(circuit, "Sets");
    let completed = |name: &str| {
        save.object(name)
            .map(|puzzle| {
                count(&object_list(puzzle, "Puzzles"), |p| {
                    p.bool("Completed") == Some(true)
                })
            })
            .unwrap_or(0)
    };
    Some(Puzzles {
        circuit_sets_unlocked: count(&sets, |set| set.u64("LevelUnlockedFlags").unwrap_or(0) != 0),
        circuit_levels_completed: sets
            .iter()
            .filter_map(|set| set.u64("LevelCompletedFlags"))
            .map(|flags| flags.count_ones())
            .sum(),
        spectrograph_completed: completed("SpectrographGlobalPuzzleSave"),
        spectrograph_optional_completed: completed("SpectrographOptionalPuzzleSave"),
    })
}

/// One (12-byte instance id, u32 type, u32 district) entry of a completed list.
const LIST_ENTRY: usize = 20;
/// Matches the sanity bound of the completed counts.
const MAX_COMPLETED: usize = 10_000;

/// Reads `u32 count` then the (instance id, type, district) entries; types and districts out
/// of range are dropped.
fn completed_list(
    reader: &mut Reader<'_>,
    types: usize,
    districts: usize,
) -> Option<Vec<(usize, usize)>> {
    let count = reader.u32()? as usize;
    if count > MAX_COMPLETED || count > reader.remaining() / LIST_ENTRY {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        reader.skip(12)?;
        let kind = reader.u32()? as usize;
        let district = reader.u32()? as usize;
        if kind < types && district < districts {
            out.push((kind, district));
        }
    }
    Some(out)
}

fn collectibles(section: &[u8]) -> Option<Vec<Collectible>> {
    let mut reader = Reader::new(section);
    reader.skip(8)?;
    let types = reader.u32()? as usize;
    let districts = reader.u32()? as usize;
    if types != COLLECTIBLE_TYPES.len() || districts != DISTRICTS.len() {
        return None;
    }
    reader.skip(8)?;
    let mut placed = [[0u32; 9]; 17];
    for _ in 0..types {
        let kind = reader.u32()? as usize;
        reader.u32()?;
        for district in 0..districts {
            let value = reader.u32()?;
            if let Some(cell) = placed.get_mut(kind).and_then(|row| row.get_mut(district)) {
                *cell = value;
            }
        }
    }
    let mut collected = [[0u32; 9]; 17];
    for (kind, district) in completed_list(&mut reader, types, districts)? {
        if let Some(cell) = collected
            .get_mut(kind)
            .and_then(|row| row.get_mut(district))
        {
            *cell = cell.saturating_add(1);
        }
    }
    let mut out = Vec::new();
    for (kind, name) in COLLECTIBLE_TYPES.iter().enumerate() {
        let (Some(placed), Some(collected)) = (placed.get(kind), collected.get(kind)) else {
            continue;
        };
        let placed_total: u32 = placed.iter().fold(0, |sum, v| sum.saturating_add(*v));
        let collected_total: u32 = collected.iter().fold(0, |sum, v| sum.saturating_add(*v));
        if placed_total == 0 && collected_total == 0 {
            continue;
        }
        out.push(Collectible {
            type_index: u32::try_from(kind).ok()?,
            kind: name,
            collected: collected_total,
            placed: placed_total,
            districts: DISTRICTS
                .iter()
                .zip(placed.iter().zip(collected))
                .filter(|(_, (placed, collected))| **placed > 0 || **collected > 0)
                .map(|(district, (placed, collected))| DistrictProgress {
                    district,
                    collected: *collected,
                    placed: *placed,
                })
                .collect(),
        });
    }
    Some(out)
}

fn crimes(section: &[u8]) -> Option<Crimes> {
    let mut reader = Reader::new(section);
    reader.skip(8)?;
    let types = reader.u32()? as usize;
    if types != CRIME_TYPES.len() {
        return None;
    }
    let mut best = [None; 67];
    for _ in 0..types {
        let kind = reader.u32()? as usize;
        reader.skip(8)?;
        let seconds = f64::from(reader.f32()?);
        reader.u8()?;
        if let Some(cell) = best.get_mut(kind) {
            *cell = Some(seconds)
                .filter(|seconds| *seconds > 0.0 && *seconds < CRIME_DEFAULT_TIME)
                .map(round2);
        }
    }
    // Spawn table: version, type count, district count, queue length, recent spawn count.
    reader.u32()?;
    let table_types = reader.u32()? as usize;
    let districts = reader.u32()? as usize;
    let queue = reader.u32()? as usize;
    let recent = reader.u32()? as usize;
    if table_types != types || districts != DISTRICTS.len() {
        return None;
    }
    reader.skip(queue.checked_mul(4)?)?;
    reader.skip(recent.checked_mul(16)?)?;
    reader.skip(table_types.checked_mul(8 + 4 * districts)?)?;

    let mut by_type = [0u32; 67];
    let mut by_district = [0u32; 9];
    let list = completed_list(&mut reader, types, districts)?;
    for (kind, district) in &list {
        if let Some(cell) = by_type.get_mut(*kind) {
            *cell = cell.saturating_add(1);
        }
        if let Some(cell) = by_district.get_mut(*district) {
            *cell = cell.saturating_add(1);
        }
    }
    let types = CRIME_TYPES
        .iter()
        .zip(by_type.iter().zip(best))
        .enumerate()
        .filter(|(_, (_, (completed, best)))| **completed > 0 || best.is_some())
        .filter_map(|(index, (name, (completed, best)))| {
            Some(CrimeTypeProgress {
                type_index: u32::try_from(index).ok()?,
                name,
                completed: *completed,
                best_seconds: best,
            })
        })
        .collect();
    Some(Crimes {
        completed: u32::try_from(list.len()).ok()?,
        types,
        districts: DISTRICTS
            .iter()
            .zip(by_district)
            .filter(|(_, completed)| *completed > 0)
            .map(|(district, completed)| DistrictCrimes {
                district,
                completed,
            })
            .collect(),
    })
}
