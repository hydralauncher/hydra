//! The document types. Field meanings come from the game's own protobuf
//! message names (see `payload.rs`); units follow the crate rules: seconds,
//! 0-100 percentages, integer money, snake_case enums.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub slots: Vec<Slot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SlotSource {
    /// `SaveGames/<user>/ArchiveSaveFile.N.sav`.
    Main,
    /// No main file for this playthrough: the newest of the game's own
    /// rolling backups (`SaveGamesBackup/...`).
    Backup,
}

/// One save slot (`ArchiveSaveFile.N.sav`, N = 1..=10 in game).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub slot: u32,
    pub source: SlotSource,
    /// Unix seconds, written by the game on every save.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_724_025_600, max = 4_102_444_800_i64))
    )]
    pub saved_at: Option<i64>,
    /// Unix seconds, when the slot was first created.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_724_025_600, max = 4_102_444_800_i64))
    )]
    pub created_at: Option<i64>,
    /// Header `ArchiveVersion`: goes up by one on every save.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub save_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_version: Option<GameVersion>,
    pub integrity: Integrity,
    /// 1 = first playthrough (the save's `NewGamePlusCount` is one-based).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub journey: Option<u32>,
    /// `journey - 1`: 0 on the first playthrough, 1 in NG+ ...
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ng_plus_cycle: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playtime: Option<Playtime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 342)))]
    pub level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub experience: Option<Experience>,
    /// Will, the currency (`MoneyType.Spirit`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_647, max = 2_147_483_647)))]
    pub will: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sparks: Option<Sparks>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub talents: Vec<Talent>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub relics: Vec<Relic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter: Option<Chapter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shrines: Option<Shrines>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<MapExploration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deaths: Option<Deaths>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bosses: Option<Bosses>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 24)))]
    pub spells: Vec<Spell>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spirits: Option<Spirits>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipment: Option<Equipment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loadout: Option<Loadout>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub drinks: Vec<Named>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 29)))]
    pub soaks: Vec<Named>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 24)))]
    pub meditation_spots: Vec<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub journal: Option<Journal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub achievements: Option<Achievements>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endings: Option<Endings>,
    /// Features unlocked (account-wide copy, like `endings`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlocks: Option<Unlocks>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boss_rush: Option<BossRush>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inventory: Option<Inventory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<World>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backups: Option<Backups>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameVersion {
    /// Header `ProtocolTag`: save schema revision (`LatestVersionTag` is 12
    /// in the decompiled build; newer builds write higher values).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub protocol_tag: Option<u32>,
    /// Header `SaveBuildRevision`: the game build that last wrote the slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub saved_build: Option<u32>,
    /// Header `CreateBuildRevision`: the build that created the slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub created_build: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// `md5(payload + salt)` equals the header. The game rejects the slot
    /// otherwise; editors recompute it, so it only catches careless edits.
    pub checksum_valid: bool,
    pub encrypted: bool,
    /// The payload and its main containers (`RoleData`, `RoleCs`,
    /// `PersistentECSData` and its BGC/BPC parts) are well-formed protobuf.
    pub payload_complete: bool,
    /// The slot's shared-archive GUID matches the `ShareArchiveSaveFile.sav`
    /// next to it. Absent when there is no share file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share_file_linked: Option<bool>,
    /// Internal invariants a hand edit tends to break.
    pub checks: Checks,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    /// First journey: total deaths equal the per-chapter sum. NG+: the total
    /// (lifetime) is at least the per-chapter sum (current journey).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deaths_match_chapters: Option<bool>,
    /// Lifetime playtime is not below the current journey's and not above
    /// the sum of all journeys.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playtime_matches_journeys: Option<bool>,
    /// Every completed achievement has at least its required progress.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub achievements_consistent: Option<bool>,
    /// Every base spirit held is in the "With Full Spirit" progress list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spirits_recorded: Option<bool>,
    /// Journal entries are all classified by the four journal achievements.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub journal_classified: Option<bool>,
    /// Main slot is not behind any game backup of the same playthrough in
    /// playtime, save count or level.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_behind_backups: Option<bool>,
    /// Play time gained since each older backup is at most the real time
    /// between the two saves (header clocks) plus one hour of slack.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playtime_within_wall_clock: Option<bool>,
    /// The integer game-clock stamps (`areaEnteredAt`, `lastRestAt`) are not
    /// past the float lifetime play time; editing only the float breaks it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_clock_consistent: Option<bool>,
    /// The equipped stance and any spirit held are unlocked in `unlocks`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlocks_consistent: Option<bool>,
    /// Every Boss Rush record is at or below the slot's level and was set
    /// no later than the slot's save time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boss_rush_records_consistent: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Playtime {
    /// Lifetime play time (`SummaryStatics.GameTotalTime`).
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9_007_199_254_740_991_u64))
    )]
    pub total_seconds: u64,
    /// One entry per journey (`historyStatics`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub journeys: Vec<JourneyTime>,
    /// Current journey, per chapter (`chapterStatics`; ids 1 = prologue,
    /// 10..60 = chapters, 101 = after the final chapter).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub chapters: Vec<IdSeconds>,
    /// Current journey, per map (`consoleLevelStatics`, raw map ids).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub maps: Vec<IdSeconds>,
    /// Game clock (lifetime play seconds) when the player entered the
    /// current map area (`BPCPlayerRoleData.BeginAreaStayTime`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9_007_199_254_740_991_u64))
    )]
    pub area_entered_at: Option<u64>,
    /// Game clock at the last rest at a shrine (`LastRebirthPointTime`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9_007_199_254_740_991_u64))
    )]
    pub last_rest_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JourneyTime {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub journey: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9_007_199_254_740_991_u64))
    )]
    pub seconds: u64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IdSeconds {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 999)))]
    pub id: u32,
    /// Map name (`LevelDesc`), when the game text lists the id.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9_007_199_254_740_991_u64))
    )]
    pub seconds: u64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Experience {
    /// All experience earned this journey (`XpTotal`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9_007_199_254_740_991_u64))
    )]
    pub total: Option<u64>,
    /// Progress into the current level (`Xp`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9_007_199_254_740_991_u64))
    )]
    pub into_level: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Sparks {
    /// Unspent sparks (`TalenPoint`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 366)))]
    pub unspent: u32,
    /// Talents with at least one level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub talents_unlocked: u32,
    /// Sum of all talent levels.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 366)))]
    pub talent_levels: u32,
    /// Meditation spots that granted a spark.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 24)))]
    pub from_meditation: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Talent {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 999_999)))]
    pub id: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub level: u32,
    /// Spark-screen tree (`id / 100`), or what grants the talent: the save
    /// keeps relic nodes and the effects of worn gear in the same list.
    pub tree: TalentTree,
    /// The talent's name; for gear and relic effects, the name of the item
    /// or armor set that grants it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
    /// Item that grants the talent: a relic (4091..=4096) or the worn staff,
    /// curio, gourd or headgear (talent id - 90000, or 17000 + last digits).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 4091, max = 19_999)))]
    pub granted_by: Option<u32>,
}

/// Talent groups. The first sixteen are the Spark screen's trees (wiki
/// section first); the rest are talents the game adds itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TalentTree {
    /// Foundation: 1001xx.
    Stamina,
    /// Foundation: 1002xx.
    MartialArts,
    /// Foundation: 1003xx.
    Survival,
    /// Staff Stances, all stances: 1005xx.
    AllStances,
    /// Staff Stances: 1006xx.
    SmashStance,
    /// Staff Stances: 1007xx.
    PillarStance,
    /// Staff Stances: 1008xx.
    ThrustStance,
    /// Mysticism: 1009xx.
    Immobilize,
    /// Mysticism: 1013xx.
    RingOfFire,
    /// Mysticism: 1015xx.
    SpellBinder,
    /// Alteration: 1010xx.
    CloudStep,
    /// Alteration: 1011xx.
    RockSolid,
    /// Strand: 1012xx.
    APluckOfMany,
    /// Strand: 1014xx.
    LifeSavingStrand,
    /// Transformations, Might upgrades: 3010xx.
    TransformationUpgrades,
    /// Transformations, one talent per transformation: 3011xx.
    TransformationTalents,
    /// Relic (Six Senses) nodes 2001xx..2006xx; `xx04` is the relic itself.
    Relic,
    /// Worn staff: 105xxx.
    WeaponEffect,
    /// Worn curios: 106xxx.
    CurioEffect,
    /// Worn gourd: 108xxx.
    GourdEffect,
    /// Armor set bonus: 90SSxx, SS = set.
    ArmorSet,
    /// Worn headgear: 9070xx.
    HeadgearEffect,
    /// Not placed yet (for example 303xxx).
    Other,
}

/// Relic ("Six Senses") talents (`LegacyAbility`).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Relic {
    #[cfg_attr(feature = "schemas", schemars(range(min = 4091, max = 4096)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sparks: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub talents_active: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub talents: u32,
    /// The relic's upgrade nodes (`LegacyTalent`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub nodes: Vec<RelicNode>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RelicNode {
    #[cfg_attr(feature = "schemas", schemars(range(min = 200_101, max = 200_699)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    /// 0 = prologue, 1..=6 = chapters (`CurChapter` / 10).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub current: u32,
    /// Raw `CurChapter`: 1 = prologue, 10, 20 ... 60.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = [1, 10, 20, 30, 40, 50, 60])))]
    pub current_id: u32,
    /// Chapters whose end reward was collected (`ChapterStage.Awarded`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 6), inner(range(min = 1, max = 6)))
    )]
    pub rewarded: Vec<u32>,
    /// `GameCompelete` (sic): the final chapter was finished this journey.
    pub game_completed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// Raw map (level) id the player is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 999)))]
    pub map_id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub map_name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub map_area_id: Option<u32>,
    /// Furthest map reached (`MaxMapId`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 999)))]
    pub furthest_map_id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub furthest_map_name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub furthest_map_area_id: Option<u32>,
    /// Keeper's Shrine the player respawns at (`CurrentBirthPoint`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1000, max = 9999)))]
    pub shrine_id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub shrine_name: Option<&'static str>,
    /// Chapter of that shrine (shrine id / 1000 when 1..=6).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 6)))]
    pub shrine_chapter: Option<u32>,
    /// Maps that have a level archive (visited this journey).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 64), inner(range(min = 1, max = 999)))
    )]
    pub maps_visited: Vec<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shrines {
    /// Keeper's Shrines activated (`activedRebirthPointList`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub activated: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 128), inner(range(min = 1000, max = 9999)))
    )]
    pub ids: Vec<u32>,
    /// The same shrines with their names (`FUStRebirthPointDesc`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128), extend("items" = {"allOf": [{"$ref": "#/$defs/Named"}, {"type": "object", "additionalProperties": true, "properties": {"id": {"type": "integer", "minimum": 1000, "maximum": 9999}}}]})))]
    pub list: Vec<Named>,
    /// Shrines the story has sealed off (`blockedRebirthPointList`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 128), inner(range(min = 1000, max = 9999)))
    )]
    pub blocked: Vec<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapExploration {
    /// Map areas in the save: the game's fixed list, the same in every slot.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 478)))]
    pub areas: u32,
    /// Areas fully explored (`GeoAreaState` 2).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 478)))]
    pub explored: u32,
    /// Areas marked but not explored (`GeoAreaState` 1).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 478)))]
    pub discovered: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100.0)))]
    pub explored_percent: f64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Deaths {
    /// Lifetime deaths (`PlayerDeathCount`; not reset by NG+).
    pub total: u32,
    /// Current journey, per chapter (ids 10..60).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 6), extend("items" = {"allOf": [{"$ref": "#/$defs/IdCount"}, {"type": "object", "additionalProperties": true, "properties": {"id": {"type": "integer", "enum": [10, 20, 30, 40, 50, 60]}}}]})))]
    pub by_chapter: Vec<IdCount>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IdCount {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub id: u32,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bosses {
    /// Key monsters (bosses) met at least once (`keyMonsterMeetCount`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub encountered: u32,
    /// Fights started against key monsters, summed.
    pub fights: u32,
    /// Deaths during key-monster fights (`keyMonsterBattlePlayerDieTimes`).
    pub fight_deaths: u32,
    /// Key monsters the player died to at least once.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub fatal_bosses: u32,
    /// Units recorded dead in the visited maps' level archives
    /// (`deadUnitData`): bosses and enemies that stay dead until a reset.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65_535)))]
    pub dead_units: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Spell {
    #[cfg_attr(feature = "schemas", schemars(range(min = 5000, max = 5899)))]
    pub id: u32,
    pub kind: SpellKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SpellKind {
    Transformation,
    Mysticism,
    Body,
    Strand,
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Spirits {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 55)))]
    pub collected: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 55)))]
    pub list: Vec<SpiritEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 8000, max = 8599)))]
    pub equipped: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SpiritEntry {
    #[cfg_attr(feature = "schemas", schemars(range(min = 8000, max = 8599)))]
    pub id: u32,
    /// Id without the upgrade level (8000 + last two digits).
    #[cfg_attr(feature = "schemas", schemars(range(min = 8000, max = 8099)))]
    pub base_id: u32,
    /// Upgrade rank 1..=6 (1 = as absorbed): the hundreds digit of `id` + 1.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 6)))]
    pub rank: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Named {
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    /// Every equipment entry in the bag, duplicates included.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub pieces: u32,
    /// Body armor 10xxx..12xxx and headgear 17xxx, unique ids.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512), extend("items" = {"allOf": [{"$ref": "#/$defs/Named"}, {"type": "object", "additionalProperties": true, "properties": {"id": {"type": "integer", "minimum": 10000, "maximum": 17999}}}]})))]
    pub armor: Vec<Named>,
    /// Staffs and spears 15xxx.
    #[cfg_attr(feature = "schemas", schemars(length(max = 24), extend("items" = {"allOf": [{"$ref": "#/$defs/Named"}, {"type": "object", "additionalProperties": true, "properties": {"id": {"type": "integer", "minimum": 15000, "maximum": 15999}}}]})))]
    pub staffs: Vec<Named>,
    /// Curios 16xxx.
    #[cfg_attr(feature = "schemas", schemars(length(max = 40), extend("items" = {"allOf": [{"$ref": "#/$defs/Named"}, {"type": "object", "additionalProperties": true, "properties": {"id": {"type": "integer", "minimum": 16000, "maximum": 16999}}}]})))]
    pub curios: Vec<Named>,
    /// Gourds 18xxx.
    #[cfg_attr(feature = "schemas", schemars(length(max = 11), extend("items" = {"allOf": [{"$ref": "#/$defs/Named"}, {"type": "object", "additionalProperties": true, "properties": {"id": {"type": "integer", "minimum": 18000, "maximum": 18999}}}]})))]
    pub gourds: Vec<Named>,
    /// Vessels 19xxx.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4), extend("items" = {"allOf": [{"$ref": "#/$defs/Named"}, {"type": "object", "additionalProperties": true, "properties": {"id": {"type": "integer", "minimum": 19000, "maximum": 19999}}}]})))]
    pub vessels: Vec<Named>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub other: Vec<u32>,
    /// Staffs crafted or unlocked (`activatedWeaponIdList`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 24), inner(range(min = 15000, max = 15999)))
    )]
    pub staffs_unlocked: Vec<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Loadout {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 10000, max = 17999)))]
    pub head: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 10000, max = 17999)))]
    pub body: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 10000, max = 17999)))]
    pub arms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 10000, max = 17999)))]
    pub legs: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 18000, max = 18999)))]
    pub gourd: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 15000, max = 15999)))]
    pub weapon: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 19000, max = 19999)))]
    pub vessel: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 5), inner(range(min = 16000, max = 16999)))
    )]
    pub curios: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 8000, max = 8599)))]
    pub spirit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 2000, max = 2999)))]
    pub drink: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 4), inner(range(min = 2300, max = 2399)))
    )]
    pub soaks: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stance: Option<Stance>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 11), inner(range(min = 5000, max = 5899)))
    )]
    pub spells: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Stance {
    Smash,
    Pillar,
    Thrust,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    /// Journal entries unlocked (`monsterCollectionList`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 203)))]
    pub entries: u32,
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"count": {"type": "integer", "maximum": 90}, "total": {"type": "integer", "const": 90}}}])))]
    pub lesser_yaoguai: Progress,
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"count": {"type": "integer", "maximum": 55}, "total": {"type": "integer", "const": 55}}}])))]
    pub yaoguai_chiefs: Progress,
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"count": {"type": "integer", "maximum": 26}, "total": {"type": "integer", "const": 26}}}])))]
    pub yaoguai_kings: Progress,
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"count": {"type": "integer", "maximum": 32}, "total": {"type": "integer", "const": 32}}}])))]
    pub characters: Progress,
    /// Entries whose portrait is complete (`ECollectionPortraitStage`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 203)))]
    pub portraits_completed: u32,
    /// Entries with at least one story page unlocked.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 203)))]
    pub stories_unlocked: u32,
    /// Every unlocked entry (`monsterCollectionList`), in id order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 203)))]
    pub list: Vec<JournalEntry>,
}

/// One journal (Yaoguai Index) entry (`MonsterCollection`). The first digit
/// of the id is the chapter (7 and 8 are later additions).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    #[cfg_attr(feature = "schemas", schemars(range(min = 100_000, max = 999_999)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
    /// Journal tab, from the internal achievements 7401..=7404 whose
    /// requirement lists hold the entry. Absent if none does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<JournalCategory>,
    /// `ECollectionStage`: 0 = first sight, 1..=5 = story pages unlocked.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub story_stage: u32,
    /// `ECollectionPortraitStage` Completed.
    pub portrait_completed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum JournalCategory {
    /// Achievement 7401 (90 entries).
    LesserYaoguai,
    /// 7402 (55).
    YaoguaiChief,
    /// 7403 (26).
    YaoguaiKing,
    /// 7404 (32).
    Character,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub count: u32,
    /// Total the game asks for, read from the save's own achievement config.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievements {
    /// Platform achievements (81001..=81081) completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 81)))]
    pub completed: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 81)))]
    pub list: Vec<Achievement>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    #[cfg_attr(feature = "schemas", schemars(range(min = 81_001, max = 81_081)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
    pub completed: bool,
    /// Requirements met so far (progress achievements only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<u32>,
}

/// The game's two ending flags, kept under their own names because the
/// corpus does not settle which is which ending: `reachEndB` is set in every
/// save that also has the chapter 6 animation unlocked, `reachEndA` also
/// shows up in early-chapter saves of players who finished another slot.
/// Both live in the account-wide museum, so a slot carries the account's
/// flags, not its own.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Endings {
    pub reach_end_a: bool,
    pub reach_end_b: bool,
}

/// `GlobalData` flags that turn on a menu button once its feature is
/// unlocked. Account-wide like `Endings`.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Unlocks {
    /// `ShowSoulSkillBtn`: spirits.
    pub spirits: bool,
    /// `ShowFabaoBtn`: vessels.
    pub vessels: bool,
    /// `ShowJinDouYunBtn`: the Somersault Cloud.
    pub somersault_cloud: bool,
    /// `ShowPropStanceBtn`: pillar stance.
    pub pillar_stance: bool,
    /// `ShowPokeStanceBtn`: thrust stance.
    pub thrust_stance: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BossRush {
    /// Boss Rush battles fought (`RoleBossRush.BattleCount`).
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9_007_199_254_740_991_u64))
    )]
    pub battles: u64,
    /// Bosses available for a rematch (unlocked by beating them).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 87)))]
    pub rematch_unlocked: u32,
    /// Rematch bosses beaten at least once in Boss Rush.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 87)))]
    pub rematch_cleared: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 87)))]
    pub rematches: Vec<Rematch>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 9)))]
    pub gauntlets: Vec<Gauntlet>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Rematch {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub boss_id: u32,
    /// Highest challenge level cleared (`PassedMaxLevel`, 1..=3).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 3)))]
    pub highest_level: Option<u32>,
    /// Battles fought, all levels.
    pub battles: u32,
    /// Fastest recorded clear, seconds (fractional: speedrun times).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 86_400.0), extend("exclusiveMinimum" = 0)))]
    pub best_time_seconds: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best_score: Option<u32>,
    /// Best records the game keeps for this boss (`bestRecords`).
    #[serde(skip_serializing_if = "is_zero")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub records: u32,
    /// The fastest of those records in full.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fastest: Option<BossRushRecord>,
}

/// Continuous fights (several bosses in a row).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Gauntlet {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub group_id: u32,
    pub passed: bool,
    pub battles: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 86_400.0), extend("exclusiveMinimum" = 0)))]
    pub best_time_seconds: Option<f64>,
    #[serde(skip_serializing_if = "is_zero")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub records: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fastest: Option<BossRushRecord>,
}

/// Left out when 0 so documents from before `records` existed still match.
fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// One stored Boss Rush run (`BossRushBattleData`): time, the character as
/// it was, damage summary and what the player used.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BossRushRecord {
    /// `TotalTime`, seconds.
    #[cfg_attr(feature = "schemas", schemars(range(max = 86_400.0), extend("exclusiveMinimum" = 0)))]
    pub time_seconds: f64,
    /// `Score` as stored (no documented scale; sanity bound).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub score: Option<u32>,
    /// Character level when the record was set (`BossRushRoleBase.Level`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 342)))]
    pub level: Option<u32>,
    /// Unix seconds when the record was set (`ArchiveTime`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_724_025_600, max = 4_102_444_800_i64))
    )]
    pub recorded_at: Option<i64>,
    /// `BossRushDamageInfo`: damage dealt, the largest single hit and damage
    /// taken. No game cap; sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1_000_000_000.0)))]
    pub damage_dealt: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1_000_000_000.0)))]
    pub highest_hit: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1_000_000_000.0)))]
    pub damage_taken: Option<f64>,
    /// `BossRushBattleStyle` counters (sanity bounds): `RollCount`, items
    /// used (`ItemCount`), gourd drinks (`WineCount`) and spell casts (sum of
    /// `spellList`). `RollCount` stays far below the dodges a long fight
    /// takes, so it likely counts only some rolls; kept under its own name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub rolls: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub items_used: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub drinks: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub spell_casts: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    /// Item stacks in the bag (consumables, materials, key items).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub stacks: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub items: Vec<ItemStack>,
    /// Permanent attribute items used (`attrList`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub attribute_items: Vec<NamedCount>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NamedCount {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemStack {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub id: u32,
    /// Item name (`ItemDesc`); hidden quest-tracking items have none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
    pub count: u32,
    /// Extra copies kept in storage (`StoreNum`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub stored: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// Quest stages activated / finished (`RoleTask.questList`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub quest_stages_active: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub quest_stages_finished: u32,
    /// Hidden "surprise" events found, all chapters (`ChapterData.surpriseList`).
    pub surprises: u32,
    /// Garden plots planted (Zodiac Village).
    pub crops_planted: u32,
    /// Shop purchases recorded (`ShopBuyRecord`, summed counts).
    pub shop_purchases: u32,
    /// Chapter animations unlocked in this slot (`mvIdList`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 6), extend("items" = {"type": "integer", "enum": [1099, 2099, 3099, 4099, 5099, 6099]})))]
    pub chapter_animations: Vec<u32>,
    /// Every quest stage the slot has reached (`RoleTask.questList`), in id
    /// order. Raw ids: no public table names them. Seven-digit ids start
    /// with the id of their quest line (`id / 1000`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub quests: Vec<QuestProgress>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct QuestProgress {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub id: u32,
    pub stage: QuestStage,
}

/// `ResB1.QuestStage` (0 = Default is never stored).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum QuestStage {
    Activated,
    Finished,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Backups {
    /// Game-made backups of this playthrough in the snapshot.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_724_025_600, max = 4_102_444_800_i64))
    )]
    pub oldest_saved_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_724_025_600, max = 4_102_444_800_i64))
    )]
    pub newest_saved_at: Option<i64>,
    /// Backups whose MD5 did not match.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub checksum_failures: u32,
}

/// `ShareArchiveSaveFile.sav`: the account-wide museum (endings and
/// animations unlocked across all slots).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    pub checksum_valid: bool,
    pub endings: Endings,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlocks: Option<Unlocks>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 6), extend("items" = {"type": "integer", "enum": [1099, 2099, 3099, 4099, 5099, 6099]})))]
    pub chapter_animations: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64), inner(range(min = 1))))]
    pub soundtracks: Vec<u32>,
}
