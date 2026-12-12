//! The document one snapshot produces. Ids are the game's own code names
//! (`WP_PC_HND_Rapier`, `CH03_boss_kill`, `LD_Station_S`) unless a field says
//! otherwise. Bounds are game limits with their source in the report; the
//! generous ones are sanity caps on counters the game never caps.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One per character (`SaveData-<n>`), newest save first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub slots: Vec<Slot>,
    /// `Account_<k>.sav`, the account-wide save.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
    /// `OptionSlot.sav`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
}

/// The newest copy of `SaveData-<n>_Character_<k>.sav`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// File name only; the folder above it can be a Steam id.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^SaveData-[0-9]{1,4}_Character_[0-9]{1,4}\.sav$"))
    )]
    pub file: String,
    /// The `<n>` of `SaveData-<n>`: the character.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub character_slot: u32,
    /// The `<k>` of `_Character_<k>`: the game writes two rotating copies.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub copy: u32,
    /// Copies of this character in the snapshot.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 16)))]
    pub copies: u32,
    /// `UtcDateTime`, the save time in UTC.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8640000000000000_i64))
    )]
    pub saved_at_ms: Option<i64>,
    pub build: Build,
    /// `ELGameDifficulty` as snake_case, from the account's entry for this
    /// character: `normal` (Legendary Stalker), `easy` (Awakened Puppet),
    /// `very_easy` (Butterfly's Guidance).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub difficulty: Option<String>,
    /// The top-level `GameDifficulty` byte, written only when not 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub difficulty_index: Option<u32>,
    /// `CharacterPlayTime`, the in-game clock.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295_i64)))]
    pub playtime_seconds: u64,
    /// `PlayerLevel`: 10 + attribute points spent. Cap 561: every style
    /// starts with 49 points and six attributes stop at 100.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 561)))]
    pub level: u32,
    /// `AcquisitionSoul`: Ergo held.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub ergo: i64,
    /// `NextLevelUpRequireSoul`: Ergo the next level costs.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub next_level_ergo: i64,
    /// `YouDieCount`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub deaths: u32,
    /// `TotalReceiveDamage`: damage taken over the run.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub damage_taken: i64,
    /// `NewGamePlus_Round`: 0 on the first journey, 1 on NG+. The game
    /// has no cap; 99 is a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub new_game_plus_round: u32,
    /// `DefaultStatCodeName`: `balance` (Path of the Cricket), `speed`
    /// (Path of the Bastard) or `attacker` (Path of the Sweeper).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub starting_style: Option<String>,
    pub attributes: Attributes,
    pub humanity: Humanity,
    pub vitals: Vitals,
    pub location: Location,
    /// `ErgoDropData`: Ergo dropped at the last death, not yet recovered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lost_ergo: Option<LostErgo>,
    pub p_organ: POrgan,
    pub weapons: Weapons,
    pub legion_arms: LegionArms,
    pub amulets: Amulets,
    pub equipment: Equipment,
    pub bosses: Bosses,
    pub story: Story,
    pub stargazers: Stargazers,
    pub collectibles: Collectibles,
    pub golden_tree: GoldenTree,
    pub completion: Completion,
    /// Every item stack except weapons and weapon parts.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub inventory: Vec<Item>,
    /// `DealedShopData`: products bought per shop.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub shops: Vec<Shop>,
    pub world: World,
    /// Running buffs: `PlayerAbnormals` and `SpecialBuffList` names.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub buffs: Vec<String>,
    /// `DLCSaveData_Character.AppliedDLCs`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub dlcs: Vec<Dlc>,
    /// `PatchRewardSaveData_Character`: patch gifts received (`Version_1300`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub patch_rewards: Vec<String>,
    /// The account's `CharacterStorageList` entry written with this copy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_entry: Option<StorageEntry>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Build {
    /// `4.27.2`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^\d+\.\d+\.\d+$")))]
    pub engine: String,
    /// The engine branch string (`PRE`, `Dev`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub branch: String,
    /// `Savedata_Version`, a packed version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_data_version: Option<u32>,
    /// `Savedata_Version` as `a.b.c.d`, one byte each from the top.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}$"))
    )]
    pub save_data_version_text: Option<String>,
}

/// `FirstStatSimpleList`: points spent on each attribute above the
/// starting style. An attribute stops at 100 and the lowest start is 5,
/// so at most 95 points go into one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Attributes {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 95)))]
    pub vitality: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 95)))]
    pub vigor: u32,
    /// Only the 2023 demo had Tenacity; release saves keep it at 0.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 95)))]
    pub tenacity: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 95)))]
    pub capacity: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 95)))]
    pub motivity: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 95)))]
    pub technique: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 95)))]
    pub advance: u32,
    /// Sum of all: `level - 10` in an untouched save; 600 - 49 at most.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 551)))]
    pub spent: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Humanity {
    /// `HumanityLevel`: 10 is the last level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub level: u32,
    /// `AcquisitionHumanity`: humanity gained toward the next level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub points: i64,
}

/// The `SecondStat_*` gauges at save time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Vitals {
    /// `SecondStat_HeadthPoint` (sic): current HP. The gauges are left out
    /// when the save omits them (the class default is unknown).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub hp: Option<i64>,
    /// `SecondStat_FrenzyPoint`: frenzy build-up.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub frenzy: Option<i64>,
    /// `SecondStat_SlaveMagazinePoint`: Legion gauge.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub legion: Option<i64>,
    /// `SecondStat_PulseRechargePoint`: Pulse Cell recharge gauge.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub pulse_recharge: Option<i64>,
    /// `bAttachedPCLamp`: P's lamp is on his belt.
    pub lamp_attached: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// `LatestPersistentLevelName` (`LV_Zone_S_P`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub level: Option<String>,
    /// `LatestLocationName`, the area shown on screen (`LD_Station_S`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub area: Option<String>,
    /// The region of that area (`Workshop Union`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub region: Option<&'static str>,
    /// `RegistTorsionCoilName`: the Stargazer last rested at.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub stargazer: Option<String>,
    /// That Stargazer's name (`Venigni Works Control Room`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub stargazer_name: Option<&'static str>,
    /// `RespawnTeleportObject`: where P respawns.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub respawn_stargazer: Option<String>,
    /// `DepartureTeleportObject`: the last Stargazer teleported from.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub departure_stargazer: Option<String>,
    /// `LatestTorsionCoilCategoty` (sic): the region group of that Stargazer.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub stargazer_category: Option<u32>,
    /// `WeatherCodeName` (`S_Night_Rainy`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub weather: Option<String>,
    /// `DLC_WeatherCodeName`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub dlc_weather: Option<String>,
    /// `LatestTransform.Translation`: x, y, z in Unreal units.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 3, max = 3)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(min = -10000000.0, max = 10000000.0))))]
    pub position: Option<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LostErgo {
    /// `RemainErgo`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub amount: i64,
    /// `BaseErgo`: what was dropped before any was stolen back.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub base: i64,
    /// `PersistentLevelName` of the drop.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub level: Option<String>,
}

/// `QuartzData`: the P-Organ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct POrgan {
    /// `ActivateQuartzSystem`: the P-Organ is unlocked.
    pub unlocked: bool,
    /// `CoreLevel`: P-Organ phases opened.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub phase: u32,
    /// `CoreLevelupType`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub levelup_type: u32,
    /// `EffectSaveDataList`: Quartz effects picked. Seven phases hold 88
    /// slots; the bound leaves room for two Overture upgrades each.
    #[cfg_attr(feature = "schemas", schemars(length(max = 264)))]
    pub effects: Vec<QuartzEffect>,
    /// Effects picked, the Quartz spent on them.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 264)))]
    pub effects_picked: u32,
    /// Unspent Quartz in the inventory.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub quartz_held: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct QuartzEffect {
    /// The `<n>` of `QuartzPocket_<n>`: the node on the organ (4 per
    /// phase, 7 phases).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 28)))]
    pub pocket: u32,
    /// `CL<tier>_<color>_<n>`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub effect: String,
    /// The ability's name (Fextralife P-Organ page).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
    /// Ability tier I-VII.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 7)))]
    pub tier: Option<u32>,
    /// `attack` (red), `survival` (blue), `ability` (green), `item` (yellow).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z]{1,16}$")))]
    pub kind: Option<&'static str>,
    /// `SlotIndex`: which of the pocket's effects (at most 21 slots per
    /// node over seven phases).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 21)))]
    pub slot: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Weapons {
    /// Assembled weapons (a handle with its blade).
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub assembled: Vec<Weapon>,
    /// Loose handles (`WP_PC_HND_*` without a blade).
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub handles: Vec<WeaponPart>,
    /// Loose blades (`WP_PC_BLD_*`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub blades: Vec<WeaponPart>,
    /// Highest blade upgrade over every weapon and blade.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub best_upgrade: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Weapon {
    /// The weapon's name when handle and blade come from the same weapon
    /// (`Wintry Rapier`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<String>,
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub handle: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub handle_name: Option<&'static str>,
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub blade: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub blade_name: Option<&'static str>,
    /// `SecondReinforceLevel`: the blade's `+N`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub upgrade: u32,
    /// `ReinforceLevel` of the handle.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub handle_upgrade: u32,
    /// `HandleCorrectionLevel_*`: crank steps per stat (can be negative).
    pub crank: Crank,
    /// `E_WEAPON_1` or `E_WEAPON_2` as `weapon_1`/`weapon_2` when equipped.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub equipped: Option<String>,
    /// `SharpnessPoint`: durability.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000000)))]
    pub durability: i64,
    /// Kept in the Hotel Krat storage box.
    pub in_storage: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Crank {
    #[cfg_attr(feature = "schemas", schemars(range(min = -10, max = 10)))]
    pub motivity: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = -10, max = 10)))]
    pub technique: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = -10, max = 10)))]
    pub advance: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponPart {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
    /// `ReinforceLevel`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub upgrade: u32,
    pub in_storage: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LegionArms {
    /// `SlaveArm_*` items owned (`SlaveArm_Normal` is Puppet String's
    /// base arm). 10 arms exist; 16 leaves room for id variants.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub owned: Vec<Named>,
    /// The arm in the `E_SLAVEARM` slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipped: Option<Named>,
    /// `SlaveArmTreeData.ActivatedSlaveArmTreeList`: upgrades bought,
    /// three levels for each of the 10 arms (`SA_Tree_Flamberge_1`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub upgrades: Vec<Named>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Amulets {
    /// `AC_*` items owned: 46 amulets and 15 upgraded copies.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub owned: Vec<Named>,
    /// Amulets in the four `E_GEAR_EAR_*` slots and `E_GEAR_WRIST`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub equipped: Vec<Named>,
}

/// A code name with its display name where a table has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Named {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    /// Every equipped item by `ELEquipSlotType` (`weapon_1`, `gear_ear_1`,
    /// `fream` (sic, the frame), `converter`, `liner`, `cartridge`,
    /// `grinder_unit_slot`, `monad_unit_slot`, costume slots).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub equipped: Vec<EquippedItem>,
    /// `EquipSlotSaveDatas` with `bUnlock`: slots opened so far (amulet
    /// slots 3 and 4, extra Legion Arm and weapon slots come later).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[a-z0-9_]{1,64}$")))
    )]
    pub unlocked_slots: Vec<String>,
    /// `EquipUseSlotSaveDatas` with `bUnlock`: quick item slots opened.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub quick_slots_unlocked: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EquippedItem {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub slot: String,
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bosses {
    /// Main story bosses beaten (`CH<nn>_boss_kill` completed).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14)))]
    pub main_killed: u32,
    /// Overture bosses beaten (`DLC_CH<nn>_*Boss_Kill` completed).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub dlc_killed: u32,
    /// The 13 main bosses in story order and whether each is beaten.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub main: Vec<MainBoss>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub killed: Vec<BossKill>,
    /// Other `CH<nn>_<who>_kill` quests completed: chapter fights that
    /// are not the chapter boss (`CH02_Madman_kill`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub other_kills: Vec<String>,
    /// `BossRoomSpotList`: boss arenas visited and whether cleared.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub rooms: Vec<BossRoom>,
    /// `PlayedBGMList`: boss and stalker themes heard (fights started).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub themes_heard: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BossKill {
    /// The quest id (`CH03_boss_kill`).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub id: String,
    /// Snake_case boss id where known (`kings_flame_fuoco`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub boss: Option<&'static str>,
    /// The boss's name (`King's Flame, Fuoco`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
    pub dlc: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MainBoss {
    /// The `<nn>` of `CH<nn>_boss_kill` (chapter 10 has no boss).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 14)))]
    pub stage: u32,
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub boss: &'static str,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: &'static str,
    pub killed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BossRoom {
    /// The level of `BossRoom-<level>-<n>` (`LV_Inner_Factory_DSN`).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub id: String,
    /// `BossIsDead`.
    pub cleared: bool,
    /// The boss fought in that arena, where known.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub boss: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Story {
    /// Endings reached this journey: `free_from_the_puppet_string`
    /// (`CH14_boss_kill_Ending_Good`) and `real_boy` (`_Ending_True`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[a-z0-9_]{1,64}$")))
    )]
    pub endings: Vec<&'static str>,
    /// `QuestList` totals by state.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub quests_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub quests_failed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub quests_in_progress: u32,
    /// NPC questlines: the `<Npc>_<step>` quests done and failed, per NPC.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub npc_quests: Vec<NpcQuest>,
    /// Chapter events done (`CH<nn>_*`, `DLC_CH*`): boss kills, arena
    /// deaths, chapter fights.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub chapter_events: Vec<String>,
    /// Tutorial and menu checks done (`Tutorial_*`, `DLC_Tuto_*`, `*_check`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub tutorials: Vec<String>,
    /// `LoadingScreen_*`: loading screen tips unlocked.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub loading_screens: Vec<String>,
    /// Other completed quests (world flags such as `HotelDoor_L01`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub other_completed: Vec<String>,
    /// Other failed quests.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub other_failed: Vec<String>,
    /// `WorldEventDataList`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub world_events: Vec<WorldEvent>,
    /// `GlobalVariableList`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub variables: Vec<Variable>,
    /// `CinematicSaveData.PlayedSequenceCodeNames`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub cinematics: Vec<String>,
    /// `CinematicSaveData.PlayedMovieCodeNames`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub movies: Vec<String>,
    /// `TutorialSaveData.DetailInfoList` entries.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub tutorials_seen: u32,
    /// `AfterStarterPack`: the starter pack gift was handed out.
    pub after_starter_pack: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NpcQuest {
    /// Snake_case of the quest prefix's NPC (`eugenie` for `BlackSmith_*`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub npc: &'static str,
    /// The NPC's name (Fextralife NPCs page) where the prefix is sure.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
    /// Steps done (`Sophia_S07`), in quest-list order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub completed: Vec<String>,
    /// Steps failed (the NPC died or the chance passed).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WorldEvent {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub id: String,
    /// `DetailIndex`.
    pub step: i32,
    /// `CallbackCount`.
    pub callbacks: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Variable {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub id: String,
    pub value: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stargazers {
    /// Stargazers lit (`TorsionCoilActivate`): 50 in the base game, 32 in
    /// Overture. Hotel Krat doors and the start point do not count.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 82)))]
    pub activated: u32,
    /// `TeleportObjectSpotList` entries: Stargazers the run knows of.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub list: Vec<Stargazer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stargazer {
    /// `TeleportObjectCodeName` (`LD_Hotel_Main`).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub id: String,
    /// The Stargazer's name (`Hotel Krat`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
    /// Its region (`Workshop Union`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub region: Option<&'static str>,
    /// A real Stargazer, not a Hotel Krat door or the start point.
    pub stargazer: bool,
    pub activated: bool,
    /// `StargazerType` as snake_case (`active_idle`, `none`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    /// Records owned: `Collection_Record_*` items and `CollectedRecordList`.
    /// 16 base and 8 Overture records exist.
    #[cfg_attr(feature = "schemas", schemars(length(max = 24)))]
    pub records: Vec<Named>,
    /// `PlayedRecordList`: records played on the gramophone.
    #[cfg_attr(feature = "schemas", schemars(length(max = 24)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub records_played: Vec<String>,
    /// `AcquiredHumanityRecordList`: records whose first play gave humanity.
    #[cfg_attr(feature = "schemas", schemars(length(max = 24)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub humanity_records: Vec<String>,
    /// `Gesture_*` items: 25 gestures plus system ones such as
    /// `Gesture_Interaction_Bottom`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub gestures: Vec<Named>,
    /// Costumes, hats, glasses and masks (`Costume_*`, `HatCostume_*`,
    /// `Head_*`, `Mask_*`): 58 exist with patches and Overture.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub outfits: Vec<Named>,
    /// `Collection_Letter_*`, `Collection_Dottedpaper_*` and other
    /// readables owned.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub letters: u32,
    /// `CheckedLettersPage` entries.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub letters_read: u32,
    /// `CH<nn>_Boss_Ergo` (special boss Ergo) held.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub boss_ergo: Vec<Item>,
    /// `Monad_Unit_*`: Wishstones (13 exist).
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub wishstones: Vec<Named>,
    /// `Epic_*`: trinkets and key curios.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub curios: Vec<Named>,
    /// `LastPlayedRecord`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub last_played_record: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GoldenTree {
    /// `IsPlayerReachedGoldenTree`: the Golden Lie tree was planted.
    pub reached: bool,
    /// `GoldenTreeHarvestableCount`: Gold Coin Fruit ready to pick; the
    /// tree holds 8.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8)))]
    pub harvestable: u32,
    /// `Exchange_GoldenFruit` held.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub fruit_held: u32,
}

/// Have and total for the collections with a known size (Fextralife counts,
/// base game and Overture together).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Completion {
    pub stargazers: Stargazers82,
    pub records: Records24,
    pub gestures: Gestures25,
    pub legion_arms: LegionArms10,
    pub wishstones: Wishstones13,
    pub main_bosses: MainBosses13,
    pub dlc_bosses: DlcBosses8,
    pub endings: Endings4,
}

/// One `Completion` entry: `have` of `total`.
macro_rules! progress {
    ($name:ident, $total:literal, $have_max:literal) => {
        #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
        #[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = $have_max)))]
            pub have: u32,
            #[cfg_attr(feature = "schemas", schemars(range(min = $total, max = $total)))]
            pub total: u32,
        }

        impl $name {
            pub fn new(have: u32) -> Self {
                Self {
                    have,
                    total: $total,
                }
            }
        }
    };
}

progress!(Stargazers82, 82, 82);
progress!(Records24, 24, 24);
// Gesture items include a few system ones beyond the 25 gestures.
progress!(Gestures25, 25, 32);
progress!(LegionArms10, 10, 16);
progress!(Wishstones13, 13, 16);
progress!(MainBosses13, 13, 13);
// Overture kill quests are counted, which may be more than one per boss.
progress!(DlcBosses8, 8, 16);
progress!(Endings4, 4, 4);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999)))]
    pub count: u32,
    /// Kept in the Hotel Krat storage box.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub in_storage: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shop {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub shop: String,
    /// `DealedProductDatas`: limited products bought.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub products_bought: u32,
}

/// `SpotSaveData`: the level actors the run has touched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// Entries per spot list (`NpcSpotList` is `npc`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub spots: Vec<SpotCount>,
    /// `NpcSpotList` entries with `IsDeadState`: enemies dead until the next
    /// Stargazer rest.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub npcs_dead: u32,
    /// `DestructionSpotList` entries crashed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub objects_destroyed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SpotCount {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub kind: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Dlc {
    /// Steam app id of the DLC (`2848330` is Overture).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub app_id: u32,
    /// The game's DLC code name (`DLC_1`, `Deluxe_1`).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub id: String,
}

/// One `CharacterStorageList` entry of the account save.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StorageEntry {
    /// The `<n>` of `CharacterName` `SaveData-<n>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub character_slot: Option<u32>,
    /// `SaveIndex`: the character copy this entry was written with.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub copy: u32,
    /// `CharacterLevel`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 561)))]
    pub level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295_i64)))]
    pub playtime_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8640000000000000_i64))
    )]
    pub saved_at_ms: Option<i64>,
    /// `NewGamePlus`: the journey number, 1 on the first playthrough.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub journey: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub difficulty: Option<String>,
    /// `LastLocation`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub area: Option<String>,
    /// `TeleportObjectName`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub stargazer: Option<String>,
    /// `EnterDLC`: the run has entered the Overture.
    pub entered_dlc: bool,
    /// `IsEnterBossChallenge`: saved inside Battle Memories.
    pub in_boss_challenge: bool,
    /// `IsActiveHotelB`.
    pub hotel_b_active: bool,
    pub after_starter_pack: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// GVAS saves carry no checksum or signature.
    pub has_checksum: bool,
    /// Every property up to the terminator was read.
    pub complete: bool,
    /// Values we could not decode and skipped by size.
    pub unknown_values: u32,
    /// Bytes after the save object (4 in every corpus file).
    pub trailing_bytes: u32,
    /// `level == 10 + attributes.spent`: levels are bought one attribute
    /// point at a time.
    pub level_matches_attributes: bool,
    /// The account entry written with this copy has the same level and play
    /// time (within 2 s).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_consistent: Option<bool>,
    /// The other copy is older or equal in play time, level and deaths.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copies_consistent: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^Account_[0-9]{1,4}\.sav$"))
    )]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8640000000000000_i64))
    )]
    pub saved_at_ms: Option<i64>,
    pub build: Build,
    /// `LastPlayCharacterName` as its `SaveData-<n>` number.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub last_character_slot: Option<u32>,
    /// `bIsNormalShutDown`: the game quit through its menu last time.
    pub normal_shutdown: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,32}$"))
    )]
    pub eula_version: Option<String>,
    /// `DLC_EULA_AgreeCodeNameList`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub dlc_eula_agreed: Vec<String>,
    /// `CharacterStorageList`: the character select screen.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub characters: Vec<StorageEntry>,
    /// `AchievementSaveData.StatusInfoList`: progress of multi-step
    /// achievements.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub achievements: Vec<Achievement>,
    /// `DLCSaveData_Account.AppliedDLCs`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub dlcs: Vec<Dlc>,
    /// `PatchRewardSaveData_Account`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$")))
    )]
    pub patch_rewards: Vec<String>,
    /// `ChallengeModeUnlockInfo_Account.BossChallengeUnlockRoundInfo`:
    /// Battle Memories bosses and the rounds unlocked for each.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub boss_challenges: Vec<BossChallenge>,
    /// `SequencePlayList` entries: cutscenes seen on this account.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub cinematics_seen: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    /// `AchievementCodeName` (`BRO_STARGAZER`).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub id: String,
    /// `AllComplete`.
    pub complete: bool,
    /// `StatusList` entries set.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub progress: u32,
    /// `StatusList` length.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BossChallenge {
    /// `BC_BOSS<n>` or `DLC_BC_BOSS<n>`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub id: String,
    /// `BossChallengeUnlockRoundInfo`: Battle Memories tiers open, 5 at most.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub rounds: u32,
}

/// `OptionSlot.sav`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_\-]{1,32}$"))
    )]
    pub language: Option<String>,
    pub auto_targeting: bool,
    pub tutorials: bool,
    pub blood: bool,
    pub camera_shake: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub keyboard_preset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub gamepad_preset: Option<String>,
    /// Remapped keyboard actions.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub custom_key_bindings: u32,
}
