//! The document one snapshot produces. Ids are the game's own aliases unless a
//! field says otherwise. Names are the official English names from the
//! sblade-explorer tables (see `tables.rs`); a name is absent when the tables
//! have none. Bounds are game limits where one is published and stated sanity
//! bounds where the game has none.

use serde::Serialize;

/// Ids and aliases: game row names such as `Quest_Epic_02` or `BS_Green_Suit`.
#[cfg(feature = "schemas")]
const ID: &str = r"^[A-Za-z0-9_.\-]{1,128}$";
/// Latest `FDateTime` we accept, in Unix milliseconds (year 2100).
#[cfg(feature = "schemas")]
const MAX_MS: i64 = 4_102_444_800_000;

/// A game alias with its English name.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Named {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One entry per `StellarBladeSave<NN>.sav` (the game has 5 slots; a
    /// snapshot can hold more than one Steam account folder).
    #[cfg_attr(feature = "schemas", schemars(length(max = 20)))]
    pub slots: Vec<Slot>,
    /// `StellarBladeSetting.sav`: options and Boss Challenge records, shared
    /// by every slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// Relative path, with the Steam id folder written as `<id>`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// The `NN` of `StellarBladeSave<NN>.sav`. `SaveSlotMaxCount` is 5.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub slot_index: u32,
    /// A `StellarBladeSaveDemo<NN>.sav` from the demo.
    pub demo: bool,
    /// Read from `Backup/..._Old.sav` because the main file was missing.
    pub from_backup: bool,
    pub build: Build,
    /// `DataMap_int64.DateTime`, the save time. The game writes local wall
    /// clock time with no zone; it is given as if it were UTC.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub saved_at_local_ms: Option<i64>,
    /// `NewGameCreateTime`: when this playthrough line was started.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub new_game_started_at_local_ms: Option<i64>,
    /// `DataMap_int64.SelectedTime`: when the slot was last loaded.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub selected_at_local_ms: Option<i64>,
    /// `DataMap_int32.PlayTime`, the in-game play clock. Sanity bound: the
    /// field is an i32.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub playtime_seconds: u64,
    /// `NewGamePlusPlayCount`: 0 first run, 1 NG+, 2 NG++. The game sets no
    /// published cap (new content stops at NG++); sanity bound 99.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub new_game_plus: u32,
    /// `GameDifficulty`: 0 story, 1 normal, 2 hard.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(story|normal|hard)$"))
    )]
    pub difficulty: Option<&'static str>,
    pub location: Location,
    pub eve: Eve,
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub equipment: Vec<EquippedItem>,
    /// `ItemQuickSlotArray` (6 slots), empty slots left out.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub quick_slots: Vec<Named>,
    pub skills: Skills,
    pub enhancements: Enhancements,
    pub inventory: Inventory,
    pub collectibles: Collectibles,
    pub combat: Combat,
    /// Album pages of bosses (Elite, Alpha and Elder Naytiba) unlocked, which
    /// happens when the boss is beaten.
    #[cfg_attr(feature = "schemas", schemars(length(max = 19)))]
    pub bosses: Vec<Boss>,
    pub quests: Quests,
    /// `GamePlayProgressRecordData`: per main-story mission, the tracked
    /// tasks (pickups, kills, triggers) done. Missions have no names of
    /// their own in the game tables; each carries its quest's name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub mission_records: Vec<MissionRecord>,
    pub achievements: Achievements,
    pub endings: Endings,
    pub fishing: Fishing,
    /// `NikkeStageInfo`: the NIKKE collaboration stages.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub nikke_stages: Vec<NikkeStage>,
    pub shops: Shops,
    /// `TheaterStorage.LevelSeqPlayingSet`: level sequences played, mostly
    /// dialogue and subtitle sequences (internal ids, so only the count).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub cutscenes_seen: u32,
    /// `SBHint.CompleteHintList` and `ActivateHintList` sizes.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub hints_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub hints_active: u32,
    /// `EventGiftInfo.GiftList`: patch and event gifts received.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    #[cfg_attr(feature = "schemas", schemars(inner(regex(pattern = ID))))]
    pub gifts: Vec<String>,
    pub training_room: TrainingRoom,
    /// `NewGamePlusBaseData`: the state carried from the end of the last
    /// finished run into this NG+ run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_game_plus_base: Option<NewGamePlusBase>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Build {
    /// Unreal Engine version from the GVAS header, `4.26.2`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^\d+\.\d+\.\d+$")))]
    pub engine: String,
    /// Engine changelist without the licensee bit.
    pub changelist: u32,
    /// `SaveFileVersionInfo` as `package.major.minor` (`2.9.3`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^\d{1,4}\.\d{1,4}\.\d{1,4}$"))
    )]
    pub save_version: Option<String>,
    /// `DataMap_int32.Version`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub data_version: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// `DataMap_FString.MapName`: the world map code (`E04`, `Matrix_XI`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub map: Option<String>,
    /// Stable id of that map: `nest`, `xion`, `eidos_7`, `wasteland`,
    /// `great_desert`, `star_descent`, `spire_4`, `eidos_9`, `matrix_11`,
    /// `altess_levoire`, `abyss_levoire`, `moonlit_valley`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub region: Option<&'static str>,
    /// English name of that map (`Great Desert`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub region_name: Option<&'static str>,
    /// `PlayerActor.ActorLocation`: Eve's position (x, y, z) in Unreal units
    /// (cm), rounded.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(min = -100000000, max = 100000000))))]
    pub position: Vec<i64>,
    /// `DataMap_FString.CampAlias`: the camp the game respawns at. Camp
    /// names come from `ZoneCampTable`; a spawn point that is not itself a
    /// camp has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camp: Option<Named>,
    /// `CampEnvSpawnAlias`: the last camp used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_camp: Option<Named>,
    /// `LastFullCampEnvSpawnAlias`: the last supply camp.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_supply_camp: Option<Named>,
    /// `LastSimplyCampEnvSpawnAlias`: the last simple camp.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_simple_camp: Option<Named>,
    /// `TetrapodCampEnvSpawnAlias`: the camp of the Tetrapod.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tetrapod_camp: Option<Named>,
}

/// `DataMap_SBActor.PlayerActor`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Eve {
    /// Current health. Max health is 2000 + 500 per Body level (6500 at
    /// Body 9); sanity bound 20000 leaves room for gear.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20000)))]
    pub hp: u32,
    /// Current shield. Sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20000)))]
    pub shield: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub stamina: u32,
    /// `BetaGauge`, `BurstGauge`, `TachyGauge`: current energy. Sanity
    /// bounds.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub beta_energy: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub burst_energy: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub tachy_energy: u32,
    /// `SP`: unspent skill points. Never above `skill_point_level`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub skill_points: u32,
    /// `SPLevel`: skill points earned so far plus one. No published cap;
    /// sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub skill_point_level: u32,
    /// `SPExp`: experience toward the next skill point.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000000)))]
    pub skill_point_exp: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub costume_index: u32,
    pub levels: Levels,
    /// `BodySuitSlotArray`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub suit_slots: Vec<Named>,
}

/// `LevelArray`, indexed by upgrade type. Caps from the PlayStation Blog NG+
/// post: Body 6 (9 in NG+), Beta 6 (9), Tumbler 5 (13), Weapon 15 (40).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Levels {
    /// Body Core upgrades (max health).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub body: u32,
    /// Beta Core upgrades (Beta energy).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub beta: u32,
    /// Tumbler Expansion Module upgrades (potion charges).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 13)))]
    pub tumbler: u32,
    /// Blood Edge level from Weapon Cores.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 40)))]
    pub weapon: u32,
    /// Extra gear sockets opened (3 in the base game; sanity bound 10).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub gear_sockets: u32,
    /// Second exospine slot opened.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub exospine_sockets: u32,
    /// The whole array, for entries not named above.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(max = 1000))))]
    pub raw: Vec<u32>,
}

/// One `Equipment` map entry: equipment slot to item instance.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EquippedItem {
    /// The map key (`ESBEquipType` value).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub slot: u32,
    /// `gear_1`..`gear_4`, `nano_suit`, `exospine_1`, `exospine_2`, `hair`,
    /// `earring`, `face_accessory`, `lily_outfit`, `adam_outfit`,
    /// `drone_skin`, from what the slots hold.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub kind: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub item: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    /// Gear rarity from the alias suffix (`_Common`, `_Uncommon`, `_Rare`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(common|uncommon|rare)$"))
    )]
    pub rarity: Option<&'static str>,
    /// `StatLevel`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub level: u32,
    /// `MatVarIndex`: colour variant.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub variant: u32,
    pub equipped: bool,
    pub favorite: bool,
}

/// `DataMap_SBAcquisitionSkill.AcquisitionSkillList`. Skill ids stay raw: no
/// public table maps `AcquisitionSkillTable` rows to their English names.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Skills {
    /// Skills learned, including the ones Eve starts with. The skill trophy
    /// counts 96 tree skills (108 with NG+); sanity bound 512.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub count: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    #[cfg_attr(feature = "schemas", schemars(inner(regex(pattern = ID))))]
    pub acquired: Vec<String>,
}

/// `PlayerActor.ItemEnhanceState`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Enhancements {
    /// `NanosuitEnhanceStateMap`: the nano suit recipes the shop has offered.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub nano_suit_recipes: Vec<NanoSuitRecipe>,
    /// The drone upgrades: every `DronEnhanceStateMap` key (the full tree
    /// once the drone menu has opened) plus any drone upgrade in the skill
    /// list. An upgrade is bought when its id is in the skill list.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub drone_upgrades: Vec<DroneUpgrade>,
    /// Drone upgrades bought.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub drone_upgrades_acquired: u32,
    /// `ExospineEnhanceStateMap`: exospines held and their level.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub exospines: Vec<Exospine>,
    /// `FlagStateInfoMap.UnlockDronNewGamePlusState`.
    pub drone_new_game_plus_unlocked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NanoSuitRecipe {
    /// The recipe key (`NanosuitMaking_<n>_<suit>_x<n>_Buy`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    /// The suit it makes.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub suit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    /// The suit is in the inventory or was obtained in this run.
    pub owned: bool,
    /// The map's value. The corpus never has it set on an owned suit, so it
    /// is likely the menu's "can make now" marker, not "made".
    pub flagged: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DroneUpgrade {
    /// `Drone_*` or `Bullet*Upgrade*` (the same id as the skill).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    /// The id is in `AcquisitionSkillList`.
    pub acquired: bool,
    /// The `DronEnhanceStateMap` value. The corpus never has it set on a
    /// bought upgrade, so it is likely the menu's "can buy now" marker.
    pub flagged: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Exospine {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    /// `bEnhance`.
    pub enhanced: bool,
    /// `EnhanceLevel`. Sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub level: Option<u32>,
}

/// `DataMap_SBItem.Item`. Item counts have no published cap; the bounds are
/// sanity bounds well above any normal run.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    /// `BetaCrystal`, shown as Gold.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999999)))]
    pub gold: u64,
    pub resources: Resources,
    /// Every `Inventory` entry in save order. The game has no inventory
    /// grid; the menus sort by category.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub items: Vec<InventoryItem>,
    /// `ItemOtaineSet`: every item alias ever obtained in this run.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub obtained: Vec<Named>,
    /// `HealItemSlotIndex`, `UtilItemSlotIndex`, `BulletItemSlotIndex`,
    /// `FishingItemSlotIndex`: the selected item of each wheel.
    pub selected_slots: SelectedSlots,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SelectedSlots {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub heal: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub utility: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub ammo: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub fishing: u32,
}

/// Named currencies and upgrade materials (official English names in the
/// comments).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Resources {
    /// `ETC_Item_VendingMachineCoin`: Vitcoin.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub vitcoin: u64,
    /// `Money_Nier`: Stellar Tear (NieR collaboration).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub stellar_tears: u64,
    /// `Money_Nikke`: Bone-Wrench (NIKKE collaboration).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub bone_wrenches: u64,
    /// `FishingPoint`: fishing points spent at Clyde.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub fishing_points: u64,
    /// `LowDensityWafer`: Nano Element.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub nano_elements: u64,
    /// `HighDensityWafer`: Advanced Nano Element.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub advanced_nano_elements: u64,
    /// `2DQuantumWafer`: Extreme Nano Element.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub extreme_nano_elements: u64,
    /// `ElastomerFiber`: Polymer Material.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub polymer_materials: u64,
    /// `PolymerOrganicFilm`: Advanced Polymer Material.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub advanced_polymer_materials: u64,
    /// `ECelluloseRayon`: Extreme Polymer Material.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub extreme_polymer_materials: u64,
    /// `Money_JunkIron_A`, `_B`, `_C`: Micro Drive, Micro Motor, Micro Coil.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub micro_drives: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub micro_motors: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99999999)))]
    pub micro_coils: u64,
    /// Unused cores: `BodyCore`, `betacore`, `BurstCore`, `WeaponCore`,
    /// `WeaponCore_Damaged`, `DroneCore` (Drone Upgrade Module), `GearCore`
    /// (Omnibolt), `TumblerCore` (Tumbler Expansion Module).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999)))]
    pub body_cores: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999)))]
    pub beta_cores: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999)))]
    pub burst_cores: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999)))]
    pub weapon_cores: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999)))]
    pub damaged_weapon_cores: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999)))]
    pub drone_upgrade_modules: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999)))]
    pub omnibolts: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999)))]
    pub tumbler_expansion_modules: u64,
    /// `SPInitializer`: skill reset items.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999)))]
    pub skill_resets: u64,
    /// `ResurrectionItem`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999)))]
    pub revival_items: u64,
}

/// One `Inventory` entry (`ItemInstance`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct InventoryItem {
    /// `ItemAlias`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    /// Gear rarity from the alias suffix.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(common|uncommon|rare)$"))
    )]
    pub rarity: Option<&'static str>,
    /// `ItemCount`. Sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999999)))]
    pub count: u64,
    /// `StatLevel` (gear and exospine upgrade level; 1 for other items).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub level: u32,
    /// `bFavorites`.
    pub favorite: bool,
}

/// An item or skill alias with a count.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemStack {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    /// Sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999999)))]
    pub count: u64,
}

/// Collection progress against the sblade-explorer catalog (stellarbladeguide
/// plus the game tables). An entry counts once any of its aliases is in
/// `ItemOtaineSet`, is an exospine held, or is named by a completed
/// achievement (`Acquire_Item_*`, `Ach_Album_Unlock_*`, camp activations).
/// Each category lists what was found and what is missing, in catalog
/// order.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    pub nano_suits: Progress,
    pub cans: Progress,
    /// Documents and memory sticks.
    pub records: Progress,
    pub passcodes: Progress,
    pub camps: Progress,
    pub hair: Progress,
    /// Glasses and face accessories.
    pub glasses: Progress,
    pub earrings: Progress,
    pub drone_skins: Progress,
    pub adam_outfits: Progress,
    pub lily_outfits: Progress,
    pub design_patterns: Progress,
    pub fish: Progress,
    /// Gear types (a gear and its MK2 count once).
    pub gear: Progress,
    pub exospines: Progress,
    /// Album: Naytiba pages.
    pub naytiba_album: Progress,
    /// Album: character pages.
    pub character_album: Progress,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// Never above `total`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 300)))]
    pub found: u32,
    /// Catalog entries, all cycles and DLCs.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 300)))]
    pub total: u32,
    /// Catalog entries of the base game (no NG+ or DLC tag).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 300)))]
    pub total_base_game: u32,
    /// The entries found (`found` of them).
    #[cfg_attr(feature = "schemas", schemars(length(max = 300)))]
    pub found_items: Vec<Collectible>,
    /// The entries not found yet, with where the guide places them.
    #[cfg_attr(feature = "schemas", schemars(length(max = 300)))]
    pub missing_items: Vec<Collectible>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectible {
    /// The catalog id: the item's main alias, or `Album_*` for album pages.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: &'static str,
    /// English name (passcodes are named by the code itself).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: &'static str,
    /// 0 base game, 1 first available in NG+, 2 in NG++.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub cycle: u8,
    /// Collaboration DLC.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^(nikke|nier)$")))]
    pub dlc: Option<&'static str>,
    /// Region (`Wasteland`) and spot (`Silent Street`), for missing entries
    /// when the guide names them in English.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub area: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub location: Option<&'static str>,
}

/// Counters the game keeps for trophies (`SBAchievement`, `Trophy_*`). The
/// game stops counting at the trophy target, so each bound is that target.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Combat {
    /// `Trophy_KillCharacter`: enemies killed, up to 1500.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1500)))]
    pub kills: Option<u32>,
    /// `Trophy_JustParry`: perfect parries, up to 300.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 300)))]
    pub perfect_parries: Option<u32>,
    /// `Trophy_JustEvade`: perfect dodges, up to 200.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    pub perfect_dodges: Option<u32>,
    /// `Trophy_CharKill_BetaSkill`, up to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub beta_skill_kills: Option<u32>,
    /// `Trophy_CharKill_BurstSkill`, up to 50.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    pub burst_skill_kills: Option<u32>,
    /// `Trophy_CharKill_TachySkill`, up to 50.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    pub tachy_skill_kills: Option<u32>,
    /// `Trophy_CharKill_RangeSkill`: kills with the drone gun, up to 150.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 150)))]
    pub ranged_kills: Option<u32>,
    /// `Trophy_CharKill_AssassinationSkills`, up to 50.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    pub assassinations: Option<u32>,
    /// `Trophy_KillCharacter_AllNative`: Naytiba types killed, of 67.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 67)))]
    pub naytiba_types_killed: Option<u32>,
    /// `Trophy_Open_AllBox`: supply boxes opened, up to 200.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    pub boxes_opened: Option<u32>,
    /// `Trophy_UseItem_Gold_At_Shop`: Gold spent in shops. Not capped by
    /// the game; sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub gold_spent: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Boss {
    /// The album alias suffix (`Opener`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: &'static str,
    /// Stable id from the English name (`abaddon`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub boss: &'static str,
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(elite|alpha|elder)$"))
    )]
    pub class: &'static str,
    /// English album name.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: &'static str,
}

/// `DataMap_SBQuest.Quest`. The three save lists (`ProgressQuestList`,
/// `CompleteQuestList`, `FailedQuestList`) are split into the quests the
/// player sees (`Quest_*`) and the game's internal condition quests (`CQ_*`:
/// passcode pickups, map markers, spawn checks).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quests {
    /// The first titled main quest in progress (`Quest_Epic_05`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_main: Option<Named>,
    /// Main quests (`Quest_Epic_*` without the hidden tracker) completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub main_completed: u32,
    /// Side quests (`Quest_Sub_*`) completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub side_completed: u32,
    /// Requests from the board (`Quest_Request_*`) completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub requests_completed: u32,
    /// Player quests per list.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub in_progress: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub failed: u32,
    /// `TrackingQuestAliases`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub tracked: Vec<Named>,
    /// Player quests of the three lists, in save order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub list: Vec<Quest>,
    /// Internal condition quests (`CQ_*` and any other non-`Quest_` row).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub conditions: Vec<Quest>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quest {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    /// English quest title. A `_hidden` variant takes its quest's title.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    /// `main` (`Quest_Epic_*`), `side` (`Quest_Sub_*`), `request`
    /// (`Quest_Request_*`), `hidden` (`Quest_Epic_Hidden`, an untitled
    /// main-story tracker), `condition` (`CQ_*`) or `other`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(main|side|request|hidden|condition|other)$"))
    )]
    pub kind: &'static str,
    /// The list it is in.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(in_progress|completed|failed)$"))
    )]
    pub status: &'static str,
    /// `QuestState` as stored: 1 in progress, 3 completed (2 shows up rarely
    /// in the in-progress list).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub state: u32,
    /// `LastUpdateTimestamp`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub updated_at_local_ms: Option<i64>,
    /// Task groups in `TaskGroup_Complete` state, of `task_groups`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub task_groups_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub task_groups: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MissionRecord {
    /// `RecordGroupName` (`Quest_Epic_02_M04`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    /// The quest part of the id (`Quest_Epic_02`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub quest: Option<String>,
    /// That quest's English title.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub quest_name: Option<&'static str>,
    /// The mission number within the quest (the `NN` of `_MNN`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub mission: Option<u32>,
    /// `bSuccessTask` entries set, of `tasks`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub tasks_done: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub tasks: u32,
}

/// `SBAchievement.AchievementList`: the game's own progress records (story
/// flags, album pages, trophies).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievements {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20000)))]
    pub records: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20000)))]
    pub completed: u32,
    /// `bRecievedReward` set.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20000)))]
    pub rewards_received: u32,
    /// The `Trophy_*` records: one per platform trophy plus helpers.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub trophies: Vec<Trophy>,
    /// Other records with a running count (`ProgressValue` above 1):
    /// `CollectCan_*`, `PhotoChallenge_*`, `Ach_ConsumeInShop_*`,
    /// `Kill_Character_By_*` and similar.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub counters: Vec<Trophy>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Trophy {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    /// `ProgressValue`: for trophies the game stops at the target, except for
    /// Gold spent.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub progress: u64,
    pub completed: bool,
}

/// `DataMap_int64.EndingTimeStamp_*`: when each ending was reached in this
/// run line. `kill_elder` is Return to the Colony, `kill_lily` Cost of Lost
/// Memories, `save_lily` Making New Memories.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Endings {
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^(kill_elder|kill_lily|save_lily)$")))
    )]
    pub reached: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub kill_elder_at_local_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub kill_lily_at_local_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub save_lily_at_local_ms: Option<i64>,
    /// `DataMap_int32.EndingCookieVideoIndex`: post-credits scene picked.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub post_credits_scene: Option<u32>,
}

/// `SBFishingLogBook`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Fishing {
    /// Species caught at least once (35 in the catalog).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub species: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000000)))]
    pub total_caught: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub log: Vec<FishRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FishRecord {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    /// `CatchCount`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub caught: u32,
    /// `MaxWeightRecord`, as the game shows it.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000000)))]
    pub max_weight: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NikkeStage {
    /// `StageAlias` (`Zone_NKGame_01`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    /// `bVictory`.
    pub cleared: bool,
    /// `PlayerAccumulatedDamage`: best damage score.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub damage: u64,
    /// `BestPlayTime`, in milliseconds (the game keeps float seconds).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 86400000)))]
    pub best_time_ms: Option<u64>,
    /// `CompleteEntryEnv`: the terminal the stage was cleared from.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub entry: Option<String>,
}

/// `SBShopHistory`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shops {
    /// `FriendShip`: shopkeeper affinity.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub friendship: Vec<Friendship>,
    /// `Purchase`: items bought per shop (shops and vending machines).
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub purchases: Vec<ShopPurchases>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Friendship {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub shop: String,
    /// `FriendShipLevel`. Sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub level: u32,
    /// `TotalFriendShip`: points earned.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000000)))]
    pub points: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ShopPurchases {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub shop: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub items: Vec<ItemStack>,
}

/// `TrainingRoomData`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TrainingRoom {
    /// `bFirstTrainingRoom`.
    pub visited: bool,
    /// `FirstTimeAcquisionSkill`: skills first tried there.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub skills: Vec<ItemStack>,
}

/// The `NewGamePlusBaseData` summary.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NewGamePlusBase {
    /// `bActive`.
    pub active: bool,
    /// `EndingCount`: endings reached before this run.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub ending_count: u32,
    /// Eve's `LevelArray` at the end of that run.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(max = 1000))))]
    pub levels: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub skill_point_level: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub skills: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub quests_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub items_obtained: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20000)))]
    pub achievements_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub cutscenes_seen: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999999999)))]
    pub gold: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// `evas` (the game's wrapper with a CRC-32) or `gvas` (bare, as old
    /// builds and some shared saves have).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^(evas|gvas)$")))]
    pub container: &'static str,
    /// EVAS version byte (1).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub container_version: Option<u32>,
    /// CRC-32 of the GVAS body against the EVAS trailer. `None` for bare
    /// GVAS, which has no checksum.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checksum_valid: Option<bool>,
    /// The save class is `/Script/SB.SBSaveGame` (or `SBSaveOption` for the
    /// settings file).
    pub expected_class: bool,
    /// The Steam id stored in the file (`OnlineAccountInfo`) equals the id
    /// of its account folder. False means the file came from another
    /// account (shared saves, Steam id editors). Absent when either id is
    /// missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_matches_folder: Option<bool>,
    /// All properties read up to the `None` terminator.
    pub complete: bool,
    /// Values the GVAS reader could not decode and skipped.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000000)))]
    pub unknown_values: u32,
    /// Bytes after the properties; 0 for the game's own files.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 67108864)))]
    pub trailing_bytes: u64,
}

/// `StellarBladeSetting.sav`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    pub from_backup: bool,
    /// `SaveFileVersionInfo` as `package.major.minor`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^\d{1,4}\.\d{1,4}\.\d{1,4}$"))
    )]
    pub save_version: Option<String>,
    /// `OnlineAccountInfo.OnlineStoreType` (`steam`). The account id next to
    /// it is never read out.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub store: Option<String>,
    /// `DataMap_FString.Language` and `Voice` (`pt-BR`, `ja`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$"))
    )]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$"))
    )]
    pub voice_language: Option<String>,
    /// `ReachedEnding`: an ending was seen on this PC.
    pub ending_reached: bool,
    /// `ReachedFusionEnding`.
    pub fusion_ending_reached: bool,
    /// `TrialCleared`: the demo was finished.
    pub demo_cleared: bool,
    pub options: Options,
    pub boss_challenge: BossChallenge,
    pub integrity: Integrity,
}

/// Gameplay options, as the raw option index the game stores.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Options {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub action_assist: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub qte_force_success: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub auto_lock_on: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub fishing_assist: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub puzzle_time_limit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub easy_platform_action: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub item_auto_interaction: Option<u32>,
    /// `EventContents`: event content toggle.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub event_contents: Option<u32>,
    /// `DLCContents`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub dlc_contents: Option<u32>,
}

/// `BossChallengeData`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BossChallenge {
    /// `bAvailableHardMode`, `bAvailableMaximumPreset`,
    /// `bAvailableNewGamePlusPreset`.
    pub hard_mode_available: bool,
    pub maximum_preset_available: bool,
    pub new_game_plus_preset_available: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub stages_unlocked: u32,
    /// Stages with at least one cleared record.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub stages_cleared: u32,
    /// `StageArray`: 21 stages in patch 1.x.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub stages: Vec<BossStage>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BossStage {
    /// `StageAlias` (`BC_DED_Boss_Opener`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    /// `bUnlock`.
    pub unlocked: bool,
    /// `BestRecordArray`: the best run per difficulty.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub records: Vec<BossRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BossRecord {
    /// `DifficultyType`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(story|normal|hard)$"))
    )]
    pub difficulty: &'static str,
    /// `BossChallengePresetType`: the loadout used.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^(last_save_slot|maximum|maximum_with_new_game_plus|minimum)$"
        ))
    )]
    pub preset: &'static str,
    /// `bClear`.
    pub cleared: bool,
    /// `TotalPlayTime` in milliseconds (the game keeps float seconds).
    /// Sanity bound 24 hours.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 86400000)))]
    pub time_ms: u64,
    /// `BossClearDate`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub cleared_at_local_ms: Option<i64>,
    /// `bEquipSuitItem`.
    pub suit_equipped: bool,
    /// `PlayerAccumulatedDamage`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000000)))]
    pub damage: u64,
    /// `PrefectParryCount`, `PerfectDodgeCount`, `TachyModePlayCount`,
    /// `UseBulletCount`, `UseGrenadeCategoryItemCount`,
    /// `UsePositionCategoryItemCount`. Sanity bounds.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub perfect_parries: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub perfect_dodges: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub tachy_modes: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub bullets_used: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub grenades_used: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub potions_used: u32,
}
