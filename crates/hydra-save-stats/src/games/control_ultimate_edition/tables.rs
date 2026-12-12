//! Ids the document names. Record type hashes, item GIDs and outfit ids are
//! facts from reg2k's Control save editor (no license; its name table,
//! read for facts only, no code copied). Each id here was seen in the corpus
//! except `Sticky Grenade 3`.

use super::document::{Ability, Form, Outfit};

/// `_persistent` record types: the high half of a record's uid.
pub const PLAYER_PROPERTIES: u32 = 0x6697_76BF;
pub const MISSION_MANAGER: u32 = 0x3584_A4C3;
pub const INVENTORY: u32 = 0xC9F8_6520;
pub const OUTFIT: u32 = 0xC823_EADF;

/// INVENTORY "active persisting items" that are the six powers
/// (`unlock_melee`, `unlock_launch`, `unlock_dodge`, `unlock_shield`,
/// `unlock_compel`, `unlock_levitate`).
const ABILITIES: [(u64, Ability); 6] = [
    (0x3EBE_E072_733C_804D, Ability::Melee),
    (0x104F_9551_F082_404D, Ability::Launch),
    (0x3AE6_84B9_75D8_804D, Ability::Evade),
    (0x226E_730F_0015_404D, Ability::Shield),
    (0x0261_E8A8_54FD_404D, Ability::Seize),
    (0x3668_0ABB_6624_C04D, Ability::Levitate),
];

/// INVENTORY items `Weapon Player <form><tier>`.
const WEAPON_FORMS: [(u64, Form, u8); 18] = [
    (0x0A92_3040_682D_8054, Form::Grip, 1),
    (0x307B_FCBB_BD8F_4054, Form::Grip, 2),
    (0x235E_C2E3_4BB9_C054, Form::Grip, 3),
    (0x1BA2_AE67_DC15_C054, Form::Shatter, 1),
    (0x194B_FCC9_2D8C_0054, Form::Shatter, 2),
    (0x111B_9AAA_A656_4054, Form::Shatter, 3),
    (0x20C8_2ABE_9174_4054, Form::Spin, 1),
    (0x1E68_1BAE_C41A_C054, Form::Spin, 2),
    (0x3C0C_85CA_089E_C054, Form::Spin, 3),
    (0x075C_0254_6383_8054, Form::Pierce, 1),
    (0x29B4_8DEB_CEDC_C054, Form::Pierce, 2),
    (0x06A3_D419_0FA5_0054, Form::Pierce, 3),
    (0x2FA4_FAE7_0369_8054, Form::Charge, 1),
    (0x38DB_CC4B_F8EC_C054, Form::Charge, 2),
    (0x011D_25F6_A50C_8054, Form::Charge, 3),
    (0x3D76_2E44_9EAC_8054, Form::Surge, 1),
    (0x34D9_A102_0911_8054, Form::Surge, 2),
    (0x3CE6_15C0_707C_4054, Form::Surge, 3),
];

/// OUTFIT ids. Every corpus save lists these twelve in this order; a new
/// game has Civilian, Tactical Response, Astral Dive Suit and Urban
/// Response unlocked (the pre-order and deluxe outfits the Ultimate Edition
/// gives everyone).
const OUTFITS: [(u32, Outfit); 12] = [
    (2_548_037_289, Outfit::Civilian),
    (2_298_332_541, Outfit::JanitorsAssistant),
    (1_617_010_995, Outfit::ExpeditionGear),
    (2_320_418_848, Outfit::AsynchronousSuit),
    (2_272_681_173, Outfit::DirectorsSuit),
    (2_756_377_209, Outfit::TacticalResponse),
    (2_961_567_163, Outfit::AstralDiveSuit),
    (2_294_418_169, Outfit::CandidateP7),
    (2_872_220_490, Outfit::OfficeAssistant),
    (515_893_914, Outfit::GoldenSuit),
    (3_404_528_982, Outfit::UrbanResponse),
    (2_729_692_526, Outfit::ExtradimensionalSuit),
];

pub fn ability(gid: u64) -> Option<Ability> {
    ABILITIES
        .iter()
        .find(|(id, _)| *id == gid)
        .map(|(_, ability)| *ability)
}

pub fn weapon_form(gid: u64) -> Option<(Form, u8)> {
    WEAPON_FORMS
        .iter()
        .find(|(id, _, _)| *id == gid)
        .map(|(_, form, tier)| (*form, *tier))
}

pub fn outfit(id: u32) -> Option<Outfit> {
    OUTFITS
        .iter()
        .find(|(known, _)| *known == id)
        .map(|(_, outfit)| *outfit)
}
