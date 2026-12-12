//! The document one snapshot produces. Ids are the game's own names unless a
//! field says otherwise.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One per `profile.sav`, newest first. A snapshot can hold one save
    /// folder per Steam account, and the snapshot does not say which folder
    /// a file came from.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub profiles: Vec<Profile>,
    /// Every compressed world save, newest file first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub slots: Vec<Slot>,
    /// Assist options from `GameUserSettings.ini`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
}

/// `profile.sav` (`PlayerSaveProfileBP_C`): account-wide data the game keeps
/// outside the world saves.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    pub build: Build,
    /// `Version`, the profile layout version (131 on PC).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100_000)))]
    pub version: Option<i64>,
    /// `SaveDateTime`: local wall-clock time with no zone, written as if it
    /// were UTC milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub saved_at_local_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_beaten_game_on_hard_mode: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_played_introduction_cinematic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handled_first_boot_display: Option<bool>,
    /// `Debug_UXTestingBuildActive`; false in every retail save.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debug_ux_testing_build: Option<bool>,
    /// `PlayerRegion`: the region of the last loaded world save (`cascade`,
    /// `belknap`, `lost_lake`, `crater_lake`, `farewell`, `unknown`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub player_region: Option<String>,
    /// The native trophy table after the tagged properties, in Steam
    /// achievement order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub trophies: Vec<Trophy>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub trophies_unlocked: u32,
    /// Skills unlocked, from the counter of the three skill trophies ("Unlock
    /// 15/30/45 skills"). The counter stops at 45, the last target, and
    /// keeps the best world save of the profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 45)))]
    pub skills_unlocked: Option<u32>,
    /// Collectibles found, from the counter of the two collectible trophies
    /// ("over 50%/75% of the collectibles"). The counter stops at 181, the
    /// last target, and keeps the best world save of the profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 181)))]
    pub collectibles_found: Option<u32>,
    pub stats: StatTrackers,
    /// `LastBikeLoadout`: the bike of the last loaded world save.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_bike_loadout: Option<BikeLoadout>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicle: Option<Vehicle>,
    /// `DLCSaveData`: the Challenges mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub challenges: Option<Challenges>,
    /// `ArcadeSaveData`: Horde Assault.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horde_assault: Option<HordeAssault>,
    pub loading_tips: LoadingTips,
    /// `ModifiedEntries`: profile options changed from their defaults.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub profile_settings: Vec<ProfileSetting>,
    /// `WeaponLockerTagNames`, from the second property block.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$")))
    )]
    pub weapon_locker: Vec<String>,
    /// Lengths of lists that are empty in every corpus file.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub photo_mode_presets: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub database_records: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub actor_records: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
    pub integrity: ProfileIntegrity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Build {
    /// `4.11.1`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^\d{1,3}\.\d{1,3}\.\d{1,3}$"))
    )]
    pub engine: String,
    /// Bend's save game version in the GVAS header (34).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub save_game_version: u32,
    /// UE4 object version (500).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 2000)))]
    pub ue4_version: u32,
}

/// One row of the trophy table: id, progress, target, unlocked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Trophy {
    /// `Trophy.Bronze.TreadSoftly`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^Trophy\.[A-Za-z]{1,16}\.[A-Za-z0-9_]{1,64}$"))
    )]
    pub id: String,
    /// Snake case of the Steam display name (`ghost_of_farewell`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub achievement: Option<&'static str>,
    /// The Steam achievement api name (`DG1_ACH_19`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^DG1_ACH_\d{1,3}$")))]
    pub steam_achievement: Option<&'static str>,
    /// Counter toward the target. One-off trophies hold 1 (or 100) once
    /// earned. A counter stops at its target; an earned trophy keeps it.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20_000)))]
    pub progress: i64,
    /// 0 for one-off trophies; the largest is Make it Rain's 20,000 credits.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = [0, 3, 4, 5, 10, 12, 15, 30, 45, 48, 50, 100, 121, 181, 200, 541, 989, 3000, 20000])))]
    pub target: i64,
    pub unlocked: bool,
}

/// `StatTracker_*` blocks: one per game mode.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StatTrackers {
    /// `StatTracker_Story`: the story mode run of the last loaded save.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story: Option<StatTracker>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permadeath: Option<StatTracker>,
    /// `StatTracker_PermadeathAct`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permadeath_act: Option<StatTracker>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed_run: Option<StatTracker>,
}

/// `SavePlayerStatTracker`. Counters are i32 in the save.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StatTracker {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub freaker_kills: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub melee_kills: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub headshots: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub stealth_takedowns: Option<i64>,
    /// `NearFatalEncounters`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub near_fatal_encounters: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub medkits_used: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub bullets_fired: Option<i64>,
    /// `BulletsPawnImpacted`: bullets that hit a character.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub bullets_hit: Option<i64>,
    /// `Accuracy`: 100 x hit / fired, 100 when nothing was fired.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub accuracy_percent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BikeLoadout {
    /// `Item.BikePart.<Slot>.<N>` entries of `_bp`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub parts: Vec<BikePart>,
    /// Other `_bp` entries (`Item.BikePart.Repair`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$")))
    )]
    pub other: Vec<String>,
    /// `_pt`, `_bt`, `_tt`: paint, base and decal theme ids.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$"))
    )]
    pub paint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$"))
    )]
    pub base: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$"))
    )]
    pub decal: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BikePart {
    /// The part slot in snake case (`engine`, `nitrous`, `front_tire`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub slot: String,
    /// The mechanic menu: `performance`, `visual`, or `other` for pieces no
    /// shop sells (seats, mirrors, rear wheel).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(performance|visual|other)$"))
    )]
    pub category: &'static str,
    /// The shop name (`Engine 2`, `Alt Frame 1`, `No Nitrous`). `None` for
    /// `other` pieces and for numbers past the shop list.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// The upgrade tier: 0 for the stock part, N for `Engine N` and
    /// `Alt Frame N`. `None` when `name` is `None` and for the Death
    /// Stranding tanks.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub tier: Option<u32>,
    /// The raw trailing number: 1 is the stock part, then the shop list in
    /// order.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub variant: u32,
}

/// `VehicleDetails`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Vehicle {
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub bike_part_versions: Vec<i64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$")))
    )]
    pub bike_skins: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Challenges {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$"))
    )]
    pub equipped_character: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$"))
    )]
    pub equipped_bike_skin: Option<String>,
    /// `EquippedRingA`, `EquippedRingB`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$")))
    )]
    pub equipped_rings: Vec<String>,
    /// `UnlockedChallenges` (`DLC.CHALLENGE.TimeTrial`, `Arcade`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$")))
    )]
    pub unlocked: Vec<String>,
    /// `Scores`, challenge id to score (empty in every corpus file).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub scores: Vec<NamedValue>,
    /// `OwnedItems`, item id to count.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub owned_items: Vec<NamedValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HordeAssault {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub xp: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$"))
    )]
    pub equipped_character: Option<String>,
    /// Three slots; `Arcade.Modifier.None` when empty.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$")))
    )]
    pub equipped_modifiers: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub owned_items: Vec<NamedValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NamedValue {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$"))
    )]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub value: i64,
}

/// Loading-screen tip ids the profile keeps, in file order. The list does
/// not follow progress: in the corpus, lists of 150+ ids occur on profiles
/// with no story trophy, finished profiles often hold none, and the
/// top-numbered tips (`BikeStorage3`, `RangedWpnTier3`) appear on profiles
/// with a stock bike and no skill. The number suffix counts the tips about
/// one mechanic (`BikeCrashing1`, `BikeCrashing2`); it is not an upgrade or
/// skill tier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LoadingTips {
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_]{1,64}$")))
    )]
    pub story: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_]{1,64}$")))
    )]
    pub dlc: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_]{1,64}$")))
    )]
    pub horde_assault: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProfileSetting {
    /// `EPlayerSaveProfileType` value in snake case
    /// (`game_hard_core_survival_mode`, `game_reticle_friction`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub setting: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1_000_000, max = 1_000_000)))]
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    /// `SaveGameSize`: the byte size the game computed for the profile,
    /// usually that of the previous write.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16_777_216)))]
    pub save_game_size: Option<i64>,
    /// `ESaveGameType` in snake case (`player_profile`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub save_game_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProfileIntegrity {
    /// Every property block and the trophy table read to the end of file.
    pub complete: bool,
    /// Values skipped because their layout was not understood.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub unknown_values: u32,
    /// Story accuracy equals 100 x hit / fired (100 with nothing fired).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accuracy_consistent: Option<bool>,
    /// Every trophy's progress is within its target and its unlocked flag
    /// matches its progress.
    pub trophies_consistent: bool,
}

/// One compressed world save. Its content (story, skills, bike, camps,
/// hordes) is Oodle Kraken data that Hydra cannot read; see `container.rs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// `manual` (`slotNN`), `autosave`, `checkpoint`, `mission_start`,
    /// `main_menu` or `horde_assault` (`arcademode`).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^(manual|autosave|checkpoint|mission_start|main_menu|horde_assault|other)$"
        ))
    )]
    pub kind: &'static str,
    /// The `NN` of `slotNN.sav` or `autosaveNN.sav`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub index: Option<u32>,
    /// The file's modification time on the player's machine; the game's own
    /// save time is inside the compressed data.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^(oodle_kraken|oodle_mermaid|oodle_leviathan|oodle|zlib|none|unknown)$"
        ))
    )]
    pub compression: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_073_741_824)))]
    pub compressed_bytes: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_073_741_824)))]
    pub uncompressed_bytes: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8192)))]
    pub chunks: u32,
    /// Chunks Oodle kept uncompressed (incompressible data such as the
    /// screenshot).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8192)))]
    pub stored_chunks: u32,
    /// Package tag, totals, chunk table and file length agree.
    pub container_consistent: bool,
}

/// Gameplay assists from `[/Script/Engine.GameUserSettings]`; raw option
/// indexes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// `GameSpeed`, the accessibility game speed option index.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32)))]
    pub game_speed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aim_snap: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32)))]
    pub aim_stickiness: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32)))]
    pub aim_friction: Option<u32>,
    /// `bAutoCompleteReactionEventsEnabled`: quick-time events finish
    /// themselves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_complete_reaction_events: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_assist: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeated_button_hold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub interface_language: Option<u32>,
}
