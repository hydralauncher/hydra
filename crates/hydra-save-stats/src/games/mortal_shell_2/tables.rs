//! Name tables. Each row is one line; the tarstone rows are generated (see
//! below), so the file is kept out of rustfmt.
//!
//! Source: KalilaViolette/mortalshell2-mods (MIT, Copyright (c) 2026 Kalila
//! Violette, https://github.com/KalilaViolette/mortalshell2-mods, commit
//! 52ef7de), whose data files are "generated from the game's own exported
//! data":
//! - `MortalShell2Codex/Scripts/Data/Tarstones.lua`: every tarstone's item
//!   class (the `TarstoneLevels` key), English name and group. The rows below
//!   were converted from it line by line by a script.
//! - `MortalShell2Codex/Scripts/Data/Forge.lua`: weapon and sidearm tags,
//!   names and kinds.
//! - `MortalShell2Checklist/Scripts/Memories.lua`: shell `CharacterId` tags
//!   and the names the game shows (`Thorn` is Sariel, `KnightLady` is
//!   Proxima, `Necrophage.Default` is Lazlo).
//! - `MortalShell2Checklist/Scripts/Checklist.lua`: the completion totals,
//!   which are the achievement table's `NumberRequiredToUnlock`, and that the
//!   game counts ova as ovum items held (`GetOvumAmountFromItemManager`) and
//!   map pieces by their item classes (`ID_MapPiece_<City|Forest>_<n>`).

/// Achievements the save can earn: ids `001` to `054` without `030`, the
/// same 53 names as Steam's list for the game.
pub const ACHIEVEMENTS_TOTAL: u32 = 53;
/// The game's achievement ids, `001` to `054` (one of them unused).
pub const ACHIEVEMENT_IDS: std::ops::RangeInclusive<u32> = 1..=54;
/// The id in `ACHIEVEMENT_IDS` with no achievement: `030`.
pub const UNUSED_ACHIEVEMENT_ID: u32 = 30;
/// Achievements `020` to `029`: one per boss, the tenth is the final boss.
pub const BOSS_ACHIEVEMENTS: std::ops::RangeInclusive<u32> = 20..=29;
/// Bosses, one achievement each.
pub const BOSSES_TOTAL: u32 = 10;
/// Lute tracks the lute achievement asks for.
pub const LUTE_TRACKS_TOTAL: u32 = 5;
/// Shells, melee weapons and sidearms the collection achievements count:
/// eight of each (`SHELLS`, and the two halves of `WEAPONS`).
pub const UNLOCK_GROUP_TOTAL: u32 = 8;
/// Tarstones the achievement asks for. The table below has 77; real saves
/// also hold 6 stones added by later updates, which have no name here.
pub const TARSTONES_FOR_ACHIEVEMENT: u32 = 73;
/// The weapon level stat in `WeaponStats[..].PermanentStats`.
pub const WEAPON_LEVEL_STAT: &str = "UpgradeStat.Weapon.Level";
/// Ova the "every ovum" achievement asks for. The ovum item's count reaches
/// exactly this on real saves and never more.
pub const OVA_TOTAL: u32 = 196;
/// The ovum item class (`DropItems` key), the count the game checks.
pub const OVUM_ITEM: &str = "ID_Ovum_C";

/// The eleven map piece item classes (`DropItems` keys) the map pieces
/// achievement counts: six from the city, five from the forest. Real saves
/// hold no other `ID_MapPiece_` class.
pub const MAP_PIECES: &[&str] = &[
    "ID_MapPiece_City_1_C",
    "ID_MapPiece_City_2_C",
    "ID_MapPiece_City_3_C",
    "ID_MapPiece_City_4_C",
    "ID_MapPiece_City_5_C",
    "ID_MapPiece_City_6_C",
    "ID_MapPiece_Forest_1_C",
    "ID_MapPiece_Forest_2_C",
    "ID_MapPiece_Forest_3_C",
    "ID_MapPiece_Forest_4_C",
    "ID_MapPiece_Forest_5_C",
];
/// Map pieces the achievement counts.
pub const MAP_PIECES_TOTAL: u32 = MAP_PIECES.len() as u32;

/// `EquipmentUnlockState` keys of the eight shells the achievement counts.
pub const SHELLS: &[(&str, &str)] = &[
    ("CharacterId.Player.Shell.Necrophage.Default", "Lazlo"),
    ("CharacterId.Player.Shell.Tiel", "Tiel"),
    ("CharacterId.Player.Shell.Smert", "Smert"),
    ("CharacterId.Player.Shell.Eredrim", "Eredrim"),
    ("CharacterId.Player.Shell.Genessa", "Genessa"),
    ("CharacterId.Player.Shell.Gragu", "Gragu"),
    ("CharacterId.Player.Shell.Thorn", "Sariel"),
    ("CharacterId.Player.Shell.KnightLady", "Proxima"),
];

/// Weapon tags: tag, English name, and whether it is a sidearm.
pub const WEAPONS: &[(&str, &str, bool)] = &[
    ("Weapon.MartyrsBlade", "Great Martyr's Blade", false),
    ("Weapon.DaggerAxe", "Axe & Dagger", false),
    ("Weapon.HadernsSword", "The Iconoclast", false),
    ("Weapon.ClockworkScythe", "Clockwork Scythe", false),
    ("Weapon.BlackNeedle", "Black Needle", false),
    ("Weapon.HeavyHammer", "Obsidian Hammer", false),
    ("Weapon.BattleAxe", "Veteran's Battle Axe", false),
    ("Weapon.Axatana", "Axatana", false),
    ("Weapon.Crossbow", "Forgotten Crossbow", true),
    ("Weapon.NailShotgun", "Naylshotte", true),
    ("Weapon.Trebuchaxe", "Salvaged Trebuchaxe", true),
    ("Weapon.ParasiteGun", "Caged Hystrix", true),
    ("Weapon.CursedChild", "Cursed Child", true),
    ("Weapon.Ballistazooka", "Ballistazooka", true),
    ("Weapon.MachineGun", "Triarch Repeater", true),
    ("Weapon.Lute.Simple", "Troubadour's Lute", true),
];

/// Every tarstone: item class, English name, group (`melee_combat`,
/// `melee_infusion`, `melee_ability`, `sidearm_combat`, `sidearm_infusion`,
/// `sidearm_ability`, `support`, `fragile`).
pub const TARSTONES: &[(&str, &str, &str)] = &[
    (
        "ID_Melee_InflictPerforation_C",
        "Wounding Stone",
        "melee_combat",
    ),
    ("ID_Melee_CriticalFlow_C", "Grudge Stone", "melee_combat"),
    (
        "ID_Melee_DualWieldProficiency_C",
        "Duality Stone",
        "melee_combat",
    ),
    ("ID_Melee_Unyielding_C", "Unyielding Stone", "melee_combat"),
    (
        "ID_Melee_GrantLeechOnKill_C",
        "Parasitic Stone",
        "melee_combat",
    ),
    ("ID_Melee_GrantWarpOnHit_C", "Thief's Stone", "melee_combat"),
    (
        "ID_Melee_LightAttackFinisher_Break_C",
        "Stillblade's Stone",
        "melee_combat",
    ),
    (
        "ID_Melee_LightAttackFinisher_Resolve_C",
        "Zealot's Stone",
        "melee_combat",
    ),
    (
        "ID_Melee_HeavyAttackFinisher_Critical_C",
        "Clerik's Stone",
        "melee_combat",
    ),
    (
        "ID_Melee_HeavyAttackFinisher_Weak_C",
        "Tyrant's Stone",
        "melee_combat",
    ),
    (
        "ID_Melee_InflictBleed_C",
        "Arbiter's Prize",
        "melee_infusion",
    ),
    (
        "ID_Melee_InflictPoison_C",
        "Serpent Stone",
        "melee_infusion",
    ),
    (
        "ID_Melee_InflictLightning_C",
        "Voltaic Crown",
        "melee_infusion",
    ),
    (
        "ID_Melee_InflictFrost_C",
        "Warden's Stone",
        "melee_infusion",
    ),
    (
        "ID_Melee_InflictCurse_C",
        "Curseblood Stone",
        "melee_infusion",
    ),
    (
        "ID_Melee_InflictPhantom_C",
        "Nightgrasp Stone",
        "melee_infusion",
    ),
    ("ID_Melee_InflictStasis_C", "Torpor Stone", "melee_infusion"),
    (
        "ID_Melee_InflictTrauma_C",
        "Wretchcaller's Stone",
        "melee_infusion",
    ),
    (
        "ID_Melee_InflictBurn_C",
        "Inflamed Clawstone",
        "melee_infusion",
    ),
    (
        "ID_Melee_LightHoldAttack_C",
        "Acolyte's Stone",
        "melee_ability",
    ),
    (
        "ID_Melee_HeavyHoldAttack_C",
        "Unwieldy Stone",
        "melee_ability",
    ),
    (
        "ID_Melee_WeaponAbility_DeadlyFlurry_C",
        "Magdalena's Memento",
        "melee_ability",
    ),
    (
        "ID_Melee_WeaponAbility_SpiralSurge_C",
        "Captive's Scabstone",
        "melee_ability",
    ),
    (
        "ID_Melee_WeaponAbility_StormStrike_C",
        "Conqueror's Reward",
        "melee_ability",
    ),
    (
        "ID_Melee_WeaponAbility_HomingThrow_C",
        "Infused Stone",
        "melee_ability",
    ),
    (
        "ID_Melee_WeaponAbility_PlummetStrike_C",
        "Shrike Stone",
        "melee_ability",
    ),
    (
        "ID_Melee_WeaponAbility_HeavyStomps_C",
        "Colossus Stone",
        "melee_ability",
    ),
    (
        "ID_Melee_WeaponAbility_WeaponThrow_C",
        "Lost Clotstone",
        "melee_ability",
    ),
    (
        "ID_Melee_WeaponAbility_ClockworkChainsaw_C",
        "Scholar's Wormstone",
        "melee_ability",
    ),
    (
        "ID_Melee_WeaponAbility_ClockworkGrinder_C",
        "Clockwork Shardstone",
        "melee_ability",
    ),
    (
        "ID_Melee_WeaponAbility_Katanas_C",
        "Hexapod Core",
        "melee_ability",
    ),
    (
        "ID_Sidearm_InflictFragile_C",
        "Enfeebling Stone",
        "sidearm_combat",
    ),
    (
        "ID_Sidearm_RepulsiveShot_C",
        "Shuddering Stone",
        "sidearm_combat",
    ),
    (
        "ID_Sidearm_AttractionShot_C",
        "Pulse Stone",
        "sidearm_combat",
    ),
    (
        "ID_Sidearm_PiercingShot_C",
        "Ironpiercer's Stone",
        "sidearm_combat",
    ),
    ("ID_Sidearm_Scattershot_C", "Myriad Stone", "sidearm_combat"),
    (
        "ID_Sidearm_ConcurrentCrossfire_C",
        "Splitting Stone",
        "sidearm_combat",
    ),
    (
        "ID_Sidearm_InflictBreakOnCriticalHit_C",
        "Rupturing Stone",
        "sidearm_combat",
    ),
    (
        "ID_Sidearm_Boombastic_C",
        "Blackblood Stone",
        "sidearm_combat",
    ),
    ("ID_Sidearm_Corrosion_C", "Corroded Stone", "sidearm_combat"),
    ("ID_Sidearm_Spiraling_C", "Squall Stone", "sidearm_combat"),
    (
        "ID_Sidearm_Quickcharge_C",
        "Charged Stone",
        "sidearm_combat",
    ),
    (
        "ID_Sidearm_Chainburst_C",
        "Unstable Stone",
        "sidearm_combat",
    ),
    (
        "ID_Sidearm_ExplosiveReaction_C",
        "Volatile Fragment",
        "sidearm_combat",
    ),
    (
        "ID_Sidearm_InflictPoison_C",
        "Hag Stone",
        "sidearm_infusion",
    ),
    (
        "ID_Sidearm_InflictBurn_C",
        "Emberseed Stone",
        "sidearm_infusion",
    ),
    (
        "ID_Sidearm_InflictBleed_C",
        "Viletongue Hedron",
        "sidearm_infusion",
    ),
    (
        "ID_Sidearm_InflictLightning_C",
        "Voltaic Amber",
        "sidearm_infusion",
    ),
    (
        "ID_Sidearm_InflictFrost_C",
        "Frostshard Stone",
        "sidearm_infusion",
    ),
    (
        "ID_Sidearm_InflictPhantom_C",
        "Monarch's Vestige",
        "sidearm_infusion",
    ),
    (
        "ID_Sidearm_InflictCurse_C",
        "Accursed Stone",
        "sidearm_infusion",
    ),
    (
        "ID_Sidearm_InflictTrauma_C",
        "Weeping Stone",
        "sidearm_infusion",
    ),
    ("ID_Sidearm_Slingshot_C", "Solnir Shard", "sidearm_ability"),
    (
        "ID_Sidearm_Deadshot_C",
        "Confessor's Keepsake",
        "sidearm_ability",
    ),
    (
        "ID_Sidearm_QuickShooting_C",
        "Fusillade Stone",
        "sidearm_ability",
    ),
    (
        "ID_Sidearm_ClusterBomb_C",
        "Barrage Stone",
        "sidearm_ability",
    ),
    (
        "ID_Sidearm_Tiltshot_C",
        "Tarred Fragment",
        "sidearm_ability",
    ),
    (
        "ID_Sidearm_Bombardment_C",
        "Fulminant Stone",
        "sidearm_ability",
    ),
    (
        "ID_Sidearm_ThreadweaverShot_C",
        "Strange Remnant",
        "sidearm_ability",
    ),
    (
        "ID_Sidearm_StickyBomb_C",
        "Infested Stone",
        "sidearm_ability",
    ),
    (
        "ID_Sidearm_AllySummon_C",
        "Summoning Stone",
        "sidearm_ability",
    ),
    ("ID_Sidearm_LuteRiff_C", "Hand of Rock", "sidearm_ability"),
    (
        "ID_Melee_Generic_CritChance_C",
        "Auspicious Stone",
        "support",
    ),
    (
        "ID_Melee_Generic_CritBonus_C",
        "Headsman's Stone",
        "support",
    ),
    (
        "ID_Support_OnSidearmKill_GainResolve_C",
        "Devout Stone",
        "support",
    ),
    (
        "ID_Support_OnKill_PoiseDamage_C",
        "Shattering Stone",
        "support",
    ),
    ("ID_Melee_Generic_Crazed_C", "Berserker's Stone", "support"),
    (
        "ID_Sidearm_Generic_CriticalHitChance_C",
        "Marksman's Stone",
        "support",
    ),
    (
        "ID_Sidearm_Generic_CriticalHitDamage_C",
        "Deadeye Stone",
        "support",
    ),
    (
        "ID_Sidearm_Generic_PoiseDamage_C",
        "Siegebreaker's Stone",
        "support",
    ),
    ("ID_Sidearm_Generic_Crazed_C", "Spite Stone", "support"),
    (
        "ID_Support_OnKill_DamageReduction_C",
        "Bulwark Stone",
        "support",
    ),
    ("ID_Support_RiposteDamage_C", "Retribution Stone", "support"),
    ("ID_Support_GloomBoost_C", "Gloombound Stone", "fragile"),
    ("ID_Support_GoldBoost_C", "Justiciar's Stone", "fragile"),
    ("ID_Support_DungeonRespawn_C", "Egon's Stone", "fragile"),
    ("ID_Support_Glimpse_C", "Glimpse Stone", "fragile"),
];

pub fn shell_name(tag: &str) -> Option<&'static str> {
    SHELLS
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(tag))
        .map(|(_, name)| *name)
}

/// Name and whether it is a sidearm.
pub fn weapon(tag: &str) -> Option<(&'static str, bool)> {
    WEAPONS
        .iter()
        .find(|(known, _, _)| known.eq_ignore_ascii_case(tag))
        .map(|(_, name, sidearm)| (*name, *sidearm))
}

/// Canonical class, name and group of a tarstone class (`ID_..._C`).
pub fn tarstone(class: &str) -> Option<(&'static str, &'static str, &'static str)> {
    TARSTONES
        .iter()
        .find(|(known, _, _)| known.eq_ignore_ascii_case(class))
        .copied()
}
