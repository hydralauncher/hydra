//! The document one snapshot produces. Ids are the game's own: gameplay tags
//! (`Weapon.MartyrsBlade`), item classes (`ID_Melee_InflictBleed_C`),
//! achievement ids (`001`) and beacon UniqueIDs. Names are the English names
//! of `tables.rs`; a name is absent when the table has none. Bounds are game
//! totals where the achievement table gives one, and stated sanity bounds
//! elsewhere.
//!
//! Unreal leaves a property out of a save while it holds its class default,
//! so a counter or flag that is missing from the player save object reads as
//! 0 or false.

use serde::Serialize;

#[cfg(feature = "schemas")]
use super::tables;

/// Tags, classes and UniqueIDs: `CharacterId.Player.Shell.Tiel`,
/// `ID_Support_GoldBoost_C`.
#[cfg(feature = "schemas")]
const ID: &str = r"^[A-Za-z0-9_.\-]{1,128}$";

// ---------------------------------------------------------------------------
// Bounds. The schema and the parser use the same constants, so the two stay
// in step; game totals are in `tables.rs`.

/// Longest id kept: the `{1,128}` of `ID`.
pub const MAX_ID_CHARS: usize = 128;
/// Longest name or save text (spawn location, lute track) kept.
pub const MAX_TEXT_CHARS: usize = 128;
/// Slot entries in one document. The game has 3 slots; a snapshot can hold
/// the save folder root and a Steam id folder, and demo slots count apart.
pub const MAX_SLOTS: usize = 24;
/// Characters of a slot's relative path.
pub const MAX_PATH_CHARS: usize = 512;
/// Highest slot (`n`) or backup (`k`) number in a file name: two digits.
#[cfg(feature = "schemas")]
pub const MAX_FILE_INDEX: u32 = 99;
/// Characters of the build branch kept.
pub const MAX_BRANCH_CHARS: usize = 64;
/// Sanity bound of `SaveGameFileVersion`.
pub const MAX_SAVE_GAME_VERSION: u32 = 1000;
/// Sanity bound of the UE4 object version.
pub const MAX_UE4_VERSION: u32 = 100_000;
/// Lowest UE5 object version (UE5 numbers them from 1000).
pub const MIN_UE5_VERSION: u32 = 1000;
/// Highest UE5 object version believed.
pub const MAX_UE5_VERSION: u32 = 1999;
/// Sanity bound of `TotalDeaths`.
pub const MAX_DEATHS: u32 = 10_000_000;
/// Sanity bound of the play time, in seconds: 100,000 hours.
pub const MAX_PLAY_SECONDS: u64 = 360_000_000;
/// Sanity bound of the New Game+ cycle.
pub const MAX_NEW_GAME_PLUS: u32 = 99;
/// Sanity bound of `CurrentLevel`.
pub const MAX_LEVEL: u32 = 999;
/// Earned achievement ids kept.
pub const MAX_EARNED: usize = 64;
/// Tags kept in each unlock group (shells, weapons, sidearms).
pub const MAX_GROUP_UNLOCKS: usize = 64;
/// `Weapon.Seal.*` tags kept.
pub const MAX_SEALS: usize = 64;
/// Other unlocked tags kept.
pub const MAX_OTHER_UNLOCKS: usize = 256;
/// Weapons with a Tarforge level kept.
pub const MAX_WEAPON_LEVELS: usize = 64;
/// Sanity bound of a Tarforge level (real saves go up to 21).
pub const MAX_WEAPON_LEVEL: u32 = 99;
/// Landing areas kept in each beacon list.
pub const MAX_BEACONS: usize = 256;
/// Lute tracks kept.
pub const MAX_LUTE_TRACKS: usize = 32;
/// Owned tarstones kept.
pub const MAX_TARSTONES: usize = 128;
/// Sanity bound of a tarstone's level as shown (stored level plus one).
pub const MAX_TARSTONE_LEVEL: u32 = 10;
/// Sanity bound of a tarstone's tempering experience.
pub const MAX_TARSTONE_EXP: u32 = 100_000_000;
/// Sanity bound of a tarstone's durability and stacks.
pub const MAX_TARSTONE_COUNTER: u32 = 1_000_000;
/// Tarstone builds kept.
pub const MAX_BUILDS: usize = 64;
/// Sockets read in one weapon or shell build.
pub const MAX_BUILD_SOCKETS: usize = 8;
/// Sockets read in the support build.
pub const MAX_SUPPORT_SOCKETS: usize = 16;
/// Highest socket position, from 0: the support build has the most sockets.
#[cfg(feature = "schemas")]
pub const MAX_SOCKET_SLOT: usize = MAX_SUPPORT_SOCKETS - 1;
/// Save objects read in one file; real files have up to about 5,600.
pub const MAX_OBJECTS: u32 = 65_536;
/// Sanity bound of the values the GVAS reader skipped.
pub const MAX_UNKNOWN_VALUES: u32 = 1_000_000;

/// A tag or class with its English name.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Named {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_TEXT_CHARS)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One entry per save slot and folder: `WorldState_<n>.sav`, or the
    /// newest readable fallback copy of it (`SpartaLastGood_<n>.sav`,
    /// `WorldState_Backup_<n>_<k>.sav`) when the main file is missing or
    /// unreadable. Demo slots (`Demo_WorldState_<n>.sav`) are entries of
    /// their own. The game has 3 slots; a snapshot can hold the save folder
    /// root and a Steam id folder.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_SLOTS)))]
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// Relative path, with a Steam id folder written as `<id>`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_PATH_CHARS)))]
    pub file: String,
    /// The `n` of `WorldState_<n>.sav`. The game has slots 0 to 2; sanity
    /// bound 99.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_FILE_INDEX)))]
    pub slot_index: u32,
    /// From the demo (`Demo_` file name prefix).
    pub demo: bool,
    /// Which file the slot was read from: `main` (`WorldState_<n>.sav`),
    /// `last_good` (`SpartaLastGood_<n>.sav`), `last_good_bak` (its `.bak`
    /// copy) or `backup` (`WorldState_Backup_<n>_<k>.sav`).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(main|last_good|last_good_bak|backup)$"))
    )]
    pub source: &'static str,
    /// The `k` of `WorldState_Backup_<n>_<k>.sav`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_FILE_INDEX)))]
    pub backup_index: Option<u32>,
    pub build: Build,
    /// The player save object (`BP_SpartaPlayerSaveObject`). Absent when the
    /// file has none, or it holds nothing but its saved flag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<Player>,
    /// The tarstone component's save object (`TarstoneSaveData`). Absent
    /// like `player`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tarstones: Option<Tarstones>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Build {
    /// Unreal Engine version from the GVAS header (`5.6.1`).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^\d{1,5}\.\d{1,5}\.\d{1,5}$"))
    )]
    pub engine: String,
    /// Build branch from the header (`++Sparta-Depot+Main+CL<n>+<n>`), cut
    /// to 64 characters.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_BRANCH_CHARS)))]
    pub branch: String,
    /// `SaveGameFileVersion` (3 for UE5).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_SAVE_GAME_VERSION)))]
    pub save_game_version: u32,
    /// UE4 object version (522 for UE5 builds).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_UE4_VERSION)))]
    pub ue4_version: u32,
    /// UE5 object version (1017 for 5.6). Absent in UE4-style headers.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = MIN_UE5_VERSION, max = MAX_UE5_VERSION)))]
    pub ue5_version: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Player {
    /// `TotalDeaths`. Sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_DEATHS)))]
    pub deaths: u32,
    /// `TotalPlayTimeSeconds`, whole seconds. On the corpus it never goes
    /// down from one copy of a slot to a newer one, and never grows faster
    /// than the time between their saves. Absent for a demo slot: the demo
    /// does not keep it. Sanity bound 100,000 hours.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_PLAY_SECONDS)))]
    pub play_time_seconds: Option<u64>,
    /// `NewGamePlus`: the New Game+ cycle, 0 on a first run. Real saves have
    /// 0 and 1, and 1 only with all ten boss achievements. Absent for a demo
    /// slot. Sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_NEW_GAME_PLUS)))]
    pub new_game_plus: Option<u32>,
    /// `CurrentLevel` of the progression component's save object
    /// (`BPSO_Progression`): the level its skill points come from (the
    /// points assigned and still available never add up to more). Never goes
    /// down across copies of a slot. Absent when the file has no such
    /// object. Sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_LEVEL)))]
    pub level: Option<u32>,
    pub achievements: Achievements,
    /// Absent when `slayerSealLockout` is set: no achievement is earned
    /// then, so the boss achievements stop counting bosses.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bosses: Option<Bosses>,
    /// `SlayerSealLockout`: the Slayer Seal was used, which turns
    /// achievements off for this save. Real locked-out saves keep the
    /// achievements earned before and earn no more.
    pub slayer_seal_lockout: bool,
    /// `EquipmentUnlockState`: equipment whose flag is true.
    pub unlocks: Unlocks,
    /// `WeaponStats[tag].PermanentStats["UpgradeStat.Weapon.Level"]`: the
    /// Tarforge level of every weapon and sidearm the save has stats for.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_WEAPON_LEVELS)))]
    pub weapon_levels: Vec<WeaponLevel>,
    pub beacons: Beacons,
    pub lute_tracks: LuteTracks,
    pub ova: Ova,
    pub map_pieces: MapPieces,
}

/// `DropItems["ID_Ovum_C"]`: ova collected, the ovum item's count, which the
/// game checks for its "every ovum" achievement (one the save's achievement
/// record does not hold; see `Achievements`). On the corpus it never goes
/// down from one copy of a slot to a newer one, except where New Game+
/// starts, which starts it over. A demo slot counts the demo's ova.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Ova {
    /// Never above `total`; real saves reach it.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = tables::OVA_TOTAL)))]
    pub count: u32,
    /// 196.
    #[cfg_attr(feature = "schemas", schemars(range(min = tables::OVA_TOTAL, max = tables::OVA_TOTAL)))]
    pub total: u32,
}

/// `DropItems` keys of the map piece items: the map pieces held. They are
/// kept through New Game+ and never go down across copies on the corpus.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapPieces {
    /// Item classes (`ID_MapPiece_City_1_C` ... `_City_6_C`,
    /// `ID_MapPiece_Forest_1_C` ... `_Forest_5_C`), in that order.
    #[cfg_attr(feature = "schemas", schemars(length(max = tables::MAP_PIECES_TOTAL)))]
    #[cfg_attr(feature = "schemas", schemars(inner(regex(pattern = ID))))]
    pub held: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = tables::MAP_PIECES_TOTAL)))]
    pub count: u32,
    /// 11.
    #[cfg_attr(feature = "schemas", schemars(range(min = tables::MAP_PIECES_TOTAL, max = tables::MAP_PIECES_TOTAL)))]
    pub total: u32,
}

/// `EarnedAchievements`: a map of achievement id to earned. It is the save's
/// own record and does not hold every achievement: 11 of the 53 ids (`018`,
/// `019`, `039`, `040`, `044`, `046` to `050`, `053`) are in no real save,
/// although Steam reports each as earned by 6 to 37% of players, and slots
/// that hold a whole collection (all 196 ova, the 11 map pieces, the five
/// lute tracks, every shell, weapon or sidearm) never have them. `count` can
/// therefore be below what the platform shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievements {
    /// Three-digit ids whose value is true, sorted. The game's are `001` to
    /// `054` without `030` (demo saves also have `055`). Kept through New
    /// Game+.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_EARNED)))]
    #[cfg_attr(feature = "schemas", schemars(inner(regex(pattern = r"^\d{3}$"))))]
    pub earned: Vec<String>,
    /// Earned ids from `001` to `054` other than `030`; never above `total`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = tables::ACHIEVEMENTS_TOTAL)))]
    pub count: u32,
    /// 53: Steam's list for the game has the same 53 ids.
    #[cfg_attr(feature = "schemas", schemars(range(min = tables::ACHIEVEMENTS_TOTAL, max = tables::ACHIEVEMENTS_TOTAL)))]
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bosses {
    /// Boss achievements (`020` to `029`, one per boss, the tenth is the
    /// final boss) earned. The save has no boss tally of its own: no real
    /// save holds `TotalBossesDefeated`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = tables::BOSSES_TOTAL)))]
    pub defeated: u32,
    /// 10.
    #[cfg_attr(feature = "schemas", schemars(range(min = tables::BOSSES_TOTAL, max = tables::BOSSES_TOTAL)))]
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Unlocks {
    /// `CharacterId.Player.Shell.*` keys.
    pub shells: UnlockGroup,
    /// Melee `Weapon.*` keys.
    pub weapons: UnlockGroup,
    /// Sidearm `Weapon.*` keys.
    pub sidearms: UnlockGroup,
    /// `Weapon.Seal.*` keys (`Weapon.Seal.Default`, `Weapon.Seal.Slayer`...).
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SEALS)))]
    #[cfg_attr(feature = "schemas", schemars(inner(regex(pattern = ID))))]
    pub seals: Vec<String>,
    /// Every other key whose flag is true (unknown `Weapon.*` tags included).
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_OTHER_UNLOCKS)))]
    #[cfg_attr(feature = "schemas", schemars(inner(regex(pattern = ID))))]
    pub other: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct UnlockGroup {
    /// In save order. Only the tags the achievement counts have a name.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_GROUP_UNLOCKS)))]
    pub unlocked: Vec<Named>,
    /// Unlocked tags the achievement counts; never above `total`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = tables::UNLOCK_GROUP_TOTAL)))]
    pub count: u32,
    /// 8.
    #[cfg_attr(feature = "schemas", schemars(range(min = tables::UNLOCK_GROUP_TOTAL, max = tables::UNLOCK_GROUP_TOTAL)))]
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponLevel {
    /// The weapon tag (`Weapon.MartyrsBlade`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_TEXT_CHARS)))]
    pub name: Option<&'static str>,
    /// `weapon` or `sidearm`; absent for a tag the table does not know.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^(weapon|sidearm)$")))]
    pub kind: Option<&'static str>,
    /// Tarforge level, 0 when the stat is absent. Real saves go up to 21;
    /// sanity bound 99.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_WEAPON_LEVEL)))]
    pub level: u32,
    /// Its `EquipmentUnlockState` flag is true.
    pub unlocked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Beacons {
    /// `CleansedLandingAreas`: landing area names (`LandingArea_...`,
    /// `LZ_...`), in save order. Always among `reached` on real saves. Both
    /// lists start over in New Game+.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_BEACONS)))]
    #[cfg_attr(feature = "schemas", schemars(inner(regex(pattern = ID))))]
    pub cleansed: Vec<String>,
    /// Never above 256 (the list's cap). Real saves have up to 60, so this
    /// is not the "every beacon" achievement's count (46).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_BEACONS)))]
    pub cleansed_count: u32,
    /// `UnlockedLandingAreas`: landing areas reached.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_BEACONS)))]
    #[cfg_attr(feature = "schemas", schemars(inner(regex(pattern = ID))))]
    pub reached: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_BEACONS)))]
    pub reached_count: u32,
    /// `CurrentSpawnLocation`: where the player respawns, as the key of its
    /// text in the game's landing area or location string table.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_TEXT_CHARS)))]
    pub current_spawn: Option<String>,
}

/// `PlayedLuteTracks`: a map of track to played.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LuteTracks {
    /// Keys whose value is true, as the save writes them (`0` to `4`).
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_LUTE_TRACKS)))]
    #[cfg_attr(feature = "schemas", schemars(inner(length(min = 1, max = MAX_TEXT_CHARS))))]
    pub played: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_LUTE_TRACKS)))]
    pub count: u32,
    /// 5.
    #[cfg_attr(feature = "schemas", schemars(range(min = tables::LUTE_TRACKS_TOTAL, max = tables::LUTE_TRACKS_TOTAL)))]
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Tarstones {
    /// `TarstoneLevels`: a stone is owned when it is a key there.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TARSTONES)))]
    pub owned: Vec<Tarstone>,
    /// Owned stones. Real saves have up to 69.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_TARSTONES)))]
    pub count: u32,
    /// 73, what the "every tarstone" achievement asks for.
    #[cfg_attr(feature = "schemas", schemars(range(min = tables::TARSTONES_FOR_ACHIEVEMENT, max = tables::TARSTONES_FOR_ACHIEVEMENT)))]
    pub total_for_achievement: u32,
    /// `TarstoneBuilds`: the stones socketed in each weapon, shell
    /// (`CharacterId.Player.Shell.*`) and dark form, one entry per key the
    /// save has, empty builds included.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_BUILDS)))]
    pub builds: Vec<TarstoneBuild>,
    /// `TarstoneSupportBuild`: the support sockets.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SUPPORT_SOCKETS)))]
    pub support: Vec<Socket>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Tarstone {
    /// Item class (`ID_Melee_InflictBleed_C`). Stones added by updates have
    /// no name or group.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = ID)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_TEXT_CHARS)))]
    pub name: Option<&'static str>,
    /// `melee_combat`, `melee_infusion`, `melee_ability`, `sidearm_combat`,
    /// `sidearm_infusion`, `sidearm_ability`, `support` or `fragile`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z_]{1,32}$")))]
    pub group: Option<&'static str>,
    /// The level the game shows: stored `Level` (0 to `TarstoneMaxLevel`,
    /// which is 2) plus one. Sanity bound 10.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_TARSTONE_LEVEL)))]
    pub level: u32,
    /// `exp`, tempering experience. Sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_TARSTONE_EXP)))]
    pub exp: u32,
    /// `Durability`, when the save has it. Sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_TARSTONE_COUNTER)))]
    pub durability: Option<u32>,
    /// `Stacks`, when the save has it. Sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_TARSTONE_COUNTER)))]
    pub stacks: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TarstoneBuild {
    pub weapon: Named,
    /// Filled sockets only.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_BUILD_SOCKETS)))]
    pub sockets: Vec<Socket>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Socket {
    /// Socket position, from 0. Real builds have up to 3 sockets, the
    /// support build 4.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_SOCKET_SLOT)))]
    pub slot: u32,
    pub stone: Named,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The whole file read: the save object, every save object after it and
    /// the trailer, to the last byte.
    pub complete: bool,
    /// Save objects read. Real files have up to about 5,600.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_OBJECTS)))]
    pub objects: u32,
    /// Values the GVAS reader could not decode and skipped. 0 on every real
    /// file.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_UNKNOWN_VALUES)))]
    pub unknown_values: u32,
    /// Bytes left where the reading stopped; 0 when `complete`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = crate::source::MAX_READ_BYTES)))]
    pub trailing_bytes: u64,
}
