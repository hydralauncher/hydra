//! World-fact keys and section ids the document names.
//!
//! Fact keys are CityHash64 of the facts' record ids (`wf_<16 hex>`); the
//! keys, the fact names and the currency names are from
//! tgbender/control-resonant-save-editor (MIT, `progression` and
//! `identified_items` maps). District and graph ids are FNV-1a-32 of the
//! internal name with every byte OR'ed with 0x20, computed here from the
//! names (facts from SonOfSaris/CRStatsPage, no license, and the MIT editor).

use super::document::{Resonant, Zone};

/// FNV-1a-32 offset basis: the hash of no bytes.
const FNV_OFFSET_BASIS: u32 = 0x811C_9DC5;
/// FNV-1a-32 prime, multiplied in after each byte.
const FNV_PRIME: u32 = 0x0100_0193;
/// The bit OR'ed into each byte before hashing (ASCII lowercase for
/// letters).
const CASE_BIT: u8 = 0x20;

/// FNV-1a-32 over the bytes of `name`, each OR'ed with `CASE_BIT`
/// (lowercase for letters), as the game hashes its section ids.
pub const fn id(name: &str) -> u32 {
    let bytes = name.as_bytes();
    let mut hash: u32 = FNV_OFFSET_BASIS;
    let mut index = 0;
    while index < bytes.len() {
        hash ^= (bytes[index] | CASE_BIT) as u32;
        hash = hash.wrapping_mul(FNV_PRIME);
        index += 1;
    }
    hash
}

pub const TALENTS_GRAPH: u32 = id("Talents");

/// `ability_unlocks/<name>_unlocked` flags, by ability name.
pub const ABILITIES: [(u64, &str); 20] = [
    (0xAAE5_E45E_09A9_43B4, "air_dodge"),
    (0x548C_5199_D2D6_BF9F, "astral_construct_summon"),
    (0x55F0_52DC_0F9F_F225, "barrage"),
    (0xA65A_E557_9F4A_09BE, "collapse_push"),
    (0x3D9F_D10A_035E_AD72, "dash"),
    (0x44E0_C3C1_27B7_05DF, "dodge"),
    (0x3F33_5A82_62D8_FCC0, "flame_wave"),
    (0xCC47_38AE_3443_0BB1, "gravity_anomaly"),
    (0xAF80_3FD1_3C6B_285A, "ground_slam"),
    (0x8D6F_4BFE_B003_1D90, "heat_aura"),
    (0x0BBB_6718_553B_F47B, "jump"),
    (0xB2AC_12C9_C9D4_99C7, "needles"),
    (0x6D37_AAD9_DC78_D3AA, "perfect_dodge"),
    (0x2405_0CE7_DC5E_7734, "reach"),
    (0x1167_D390_0FB6_C359, "seekers"),
    (0x83F3_CB8A_3667_AF88, "seize"),
    (0xBF34_7DE9_048C_94D5, "shield"),
    (0x1CE8_8C14_776A_5A63, "sunder"),
    (0x76DD_B539_072A_E8F4, "surge"),
    (0xC386_CB9C_D50E_C1F1, "turret_summon"),
];

/// `quests/resonants/defeated_<boss>_resonant` flags.
pub const RESONANTS: [(u64, Resonant); 6] = [
    (0xFA50_2E8D_9D53_E49C, Resonant::Astral),
    (0x675A_A21E_E458_3AC3, Resonant::Dancer),
    (0xF03F_D30A_D3EF_507A, Resonant::Debris),
    (0x2740_1A81_74AE_C358, Resonant::Heat),
    (0xD9AC_B550_1D73_D9CE, Resonant::Mold),
    (0x616C_B0EE_4B17_7014, Resonant::Psychic),
];
/// `quests/resonants/defeated_all_resonants`.
pub const ALL_RESONANTS: u64 = 0xB18D_6B4B_9A91_3D7F;

/// Per zone: the `map_unlocks/map_unlocked_zone_<zone>` flag and the
/// district section id (`<zone>_district`; the evacuation zone's is
/// `zone_hiss`).
pub const ZONES: [(Zone, u64, u32); 7] = [
    (
        Zone::Downtown,
        0xE60A_A43B_F31D_17D3,
        id("downtown_district"),
    ),
    (
        Zone::Frontline,
        0xF0D5_38CB_E424_C5CD,
        id("frontline_district"),
    ),
    (Zone::Hiss, 0xC230_E596_6A02_9601, id("zone_hiss")),
    (Zone::Mold, 0x7486_AB7E_9542_06B9, id("mold_district")),
    (Zone::Pattern, 0x03BF_FDB5_0F12_FED8, id("pattern_district")),
    (Zone::Twisted, 0x33F5_1471_1577_4286, id("twisted_district")),
    (
        Zone::Undercity,
        0x00D2_578F_453B_9A18,
        id("undercity_district"),
    ),
];

/// `currency/general/cash`: Source.
pub const SOURCE: u64 = 0x1E32_CDB1_862A_A913;
/// `currency/general/talent_points`.
pub const TALENT_POINTS: u64 = 0x4A29_A12B_B3EB_C356;
/// `currency/special_material/combat_essence`: Power Upgrade Points.
pub const POWER_UPGRADE_POINTS: u64 = 0xE695_B0BE_9FE3_A3BE;
/// `currency/special_material/life_essence`: Health Upgrade Points.
pub const HEALTH_UPGRADE_POINTS: u64 = 0x5C1A_7E52_2995_AFA1;
/// `currency/special_material/respec_items`: Reset Items.
pub const RESET_ITEMS: u64 = 0x69CB_479D_A32F_0045;
/// `currency/special_material/aberrant_shards`: Living Shards.
pub const LIVING_SHARDS: u64 = 0xF3E7_08BD_9390_6554;
/// `currency/special_material/resonant_token`: Resonant Tokens.
pub const RESONANT_TOKENS: u64 = 0xC987_0F3D_E2B2_0F9C;

/// Crafting materials: key, the fact's last segment and the item name.
pub const MATERIALS: [(u64, &str, &str); 21] = [
    (
        0xA7C7_16A1_6536_93E1,
        "common_material_a",
        "Corrupted Element",
    ),
    (0x9F6E_42F5_CD97_D449, "common_material_b", "Distorted Form"),
    (
        0x828C_9CBD_9A6E_8D11,
        "common_material_c",
        "Warped Resonance",
    ),
    (0x2B54_CF77_BDED_2E8F, "common_material_d", "Edible Glob"),
    (0x673E_857A_B638_5207, "common_material_e", "Fungal Growth"),
    (0xB076_1420_D9A3_0847, "common_material_f", "Thriving Spore"),
    (0x5478_9FF7_96E3_D42F, "common_material_g", "Ordered Image"),
    (
        0x05A3_CB2A_7990_8E9D,
        "common_material_h",
        "Patterned Thought",
    ),
    (
        0x9010_DE74_F749_4E28,
        "common_material_i",
        "Undefined Reading",
    ),
    (0xFF4A_8966_1846_975B, "rare_material_a", "Aberrant Slivers"),
    (
        0x509A_35E4_0F88_054B,
        "rare_material_b",
        "Aberrant Splinter",
    ),
    (
        0xA046_08C2_5B3F_DBA7,
        "rare_material_c",
        "Aberrant Fragment",
    ),
    (0xFFCE_72E1_D6BF_389E, "rare_material_d", "Aberrant Shard"),
    (0xC4BD_725F_3F62_78E5, "rare_material_e", "Aberrant Cuts"),
    (0xB05D_A09E_8543_F38A, "rare_material_f", "Aberrant Remnant"),
    (0x9FDD_CFA0_5D61_8794, "charm_component_a", "Nostalgic Echo"),
    (0xE35C_E2C3_B106_3120, "charm_component_b", "Quiet Echo"),
    (0x5CB3_F179_5376_4F0E, "charm_component_c", "Violent Echo"),
    (0x70E4_C94E_4460_1B52, "charm_component_d", "Mourning Echo"),
    (0x3484_AEA8_A081_E812, "charm_component_e", "Panicked Echo"),
    (0x120D_84BF_C002_6E94, "charm_component_f", "Odd Echo"),
];
