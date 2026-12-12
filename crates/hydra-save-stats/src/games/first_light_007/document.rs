//! The document's `serde` types. Bounds are game limits where one is known
//! (collectible totals, difficulty, achievements) and generous sanity bounds
//! elsewhere; see the module docs for sources.

use serde::Serialize;

/// 2100-01-01: no real save is newer.
#[cfg(feature = "schemas")]
const MAX_MS: i64 = 4_102_444_800_000;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Best-of view over every file below, for leaderboards.
    pub summary: Summary,
    /// Story save slots (`KntSlotSaveFile-N`), every copy in every location.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub slots: Vec<Slot>,
    /// Campaign profile (`KntProfileSaveFile`) and its rolling backups
    /// (`KntProfileSaveFile-BCK-N`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub profiles: Vec<Profile>,
    /// Account profile (`LocalProfile`): stats, achievements, menu flags.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub local_profiles: Vec<LocalProfile>,
    /// Settings (`SystemData`), summarized.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub system_data: Vec<SystemData>,
    /// Achievement and stat files written by Steam emulators next to the saves.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub emulator_files: Vec<EmulatorFiles>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Newest `SSaveGameHeader` time over all files.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 4_102_444_800_000_i64))
    )]
    pub last_saved_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}$"))
    )]
    pub game_version: Option<String>,
    /// Campaign playtime of the newest main profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 315_360_000)))]
    pub playtime_seconds: Option<u64>,
    /// Highest story chapter with an unlocked checkpoint.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 17)))]
    pub highest_chapter: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 17)))]
    pub chapters_reached: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub checkpoints_unlocked: Option<u32>,
    /// Collectibles picked up (any copy of the newest main profile).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 92)))]
    pub collectibles_found: Option<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 92, max = 92)))]
    pub collectibles_total: u32,
    /// The story was finished: a slot marked finished, the "story complete"
    /// screen seen, or the final story achievement unlocked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story_completed: Option<bool>,
    /// Difficulty of the newest story slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    /// Outfit worn in the newest story slot (template name).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,96}$")))]
    pub current_outfit: Option<String>,
    /// Gadgets equipped in the newest story slot, by slot.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 8), inner(regex(pattern = r"^[a-z0-9_]{1,96}$")))
    )]
    pub equipped_gadgets: Vec<String>,
    /// The gadget-use stat with the highest count.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z]{1,32}$")))]
    pub most_used_gadget: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 38)))]
    pub achievements_unlocked: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub achievements_total: Option<u32>,
}

/// Which copy of the save folder a file came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Location {
    /// `Steam/userdata/<id>/3768760/remote`.
    Steam,
    /// `Documents/Steam/RUNE/3768760` (RUNE emulator).
    Rune,
    /// `AppData/Roaming/GSE Saves/3768760` (Goldberg emulator).
    Goldberg,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SaveType {
    AutoSave,
    QuickSave,
    ManualSave,
    LocalProfile,
    SystemData,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Novice,
    Intended,
    Purist,
}

/// The `index.save` header and how well the folder decoded.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Header {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub index_file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_type: Option<SaveType>,
    /// Localization key of the save title, e.g. `UI_SAVETYPE_AUTOSAVE`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{0,64}$"))
    )]
    pub title_key: Option<String>,
    /// `nSlot` of the save metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub slot_index: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}$"))
    )]
    pub game_version: Option<String>,
    /// `major * 1_000_000 + minor * 1_000 + patch`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_000_000, max = 999_999_999))
    )]
    pub game_version_code: Option<u32>,
    /// Entries of the metadata's `aRequirements` (content the save needs).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub requirements: Option<u32>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// `nFourCC` is `74MH`.
    pub fourcc_valid: bool,
    /// `data.save` inflated and parsed completely.
    pub payload_decoded: bool,
    /// The inflated size equals the header's `nSize`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload_size_matches: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 33_554_432)))]
    pub payload_bytes: Option<u32>,
    /// The header's `nCrc32`, as stored. The game's exact CRC input is not
    /// known, so it is not verified (see the module docs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stored_crc32: Option<u32>,
    /// `data.save` needed the XOR key of another folder in the same location
    /// (its own `index.save` was missing or unreadable).
    pub borrowed_key: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// `remote/KntSlotSaveFile-N/data.save`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    pub location: Location,
    /// N of `KntSlotSaveFile-N`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub slot: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub saved_at_ms: Option<i64>,
    pub header: Header,
    /// The resume point (`Spawnpoint`): where "continue" puts the player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<GameState>,
    /// The last checkpoint (`Checkpoint`): where a retry puts the player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<GameState>,
    /// The campaign profile as it was when this slot was saved (`ProfileInSlot`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<CampaignProfile>,
}

/// One restorable game state of a slot.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameState {
    /// The state's own format version, e.g. `1.0`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub format_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub saved_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    /// 0 Novice, 1 Intended, 2 Purist.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub difficulty_id: Option<u32>,
    /// The story was finished in this slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_session_data: Option<bool>,
    /// `Agency`: a per-state number of unknown meaning (0 to 6 seen).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1_000_000.0, max = 1_000_000.0)))]
    pub agency: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub scene: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<Checkpoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub spawnpoint_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub outfit_set: Option<String>,
    /// Template name of the outfit set (Bond-Hashes, see `names.rs`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,96}$")))]
    pub outfit_set_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub outfit: Option<String>,
    /// Template name of the outfit worn, e.g. `outfit_<mission>_hero_bond_...`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,96}$")))]
    pub outfit_name: Option<String>,
    /// Picked-up firearms carried into this state.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub firearms: Vec<Firearm>,
    /// Reserve ammunition per ammo type (8 types).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 16), inner(range(min = 0, max = 100_000)))
    )]
    pub player_ammunition: Vec<u32>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub resources: Vec<Resource>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub attached_gadgets: Vec<AttachedGadget>,
    /// Items the player carries (quest items such as keycards, set-piece and
    /// throwable items).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub attached_items: Vec<AttachedItem>,
    /// `GadgetUpgrades` entries. Upgrades are bought in Tactical Simulation;
    /// the list was empty in every save seen.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub gadget_upgrades: u32,
    /// Ids found in `GadgetUpgrades` entries, in file order.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 256), inner(regex(pattern = r"^[0-9]{1,20}$")))
    )]
    pub gadget_upgrade_ids: Vec<String>,
    /// The objective tree flattened in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub objectives: Vec<Objective>,
    /// Objective totals by level and status.
    pub objective_counts: ObjectiveCounts,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracked_objective: Option<TrackedObjective>,
    /// Level entity counts (`ItemsAndNPCs`); absent at a checkpoint start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<World>,
    /// Saved per-entity states (`SaveEntityAspects`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub entity_aspects: u32,
    /// Intel entities of the level (`SaveEntityAspects` with an intel type).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub intel: Vec<IntelEntity>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AttachedItem {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub id: String,
    /// Template name, e.g. `quest_item_<mission>_<item>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,96}$")))]
    pub name: Option<String>,
    /// Spawned at runtime rather than placed in the level.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamically_spawned: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IntelEntity {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub id: String,
    /// `EKntIntelType` without the prefix (`Hint` seen).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    pub intel_type: String,
    /// `m_active`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
}

/// Objective totals of one level of the tree.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ObjectiveTally {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub total: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub active: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub open: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub failed: u32,
    /// Any other state value.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub other: u32,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ObjectiveCounts {
    pub objectives: ObjectiveTally,
    pub sub_objectives: ObjectiveTally,
    pub opportunities: ObjectiveTally,
    pub opportunity_steps: ObjectiveTally,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    /// Checkpoint id, `<MissionCodename>_<Checkpoint>`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[ -~]{1,128}$")))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[ -~]{1,64}$")))]
    pub mission: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 17)))]
    pub chapter: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub chapter_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Firearm {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub id: String,
    /// Template name, e.g. `firearm_instance_servicepistol_a`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,96}$")))]
    pub name: Option<String>,
    /// Rounds loaded.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub ammo: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub state: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamically_spawned: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub value: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AttachedGadget {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub id: String,
    /// Template name, e.g. `gadget_instance_laser`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,96}$")))]
    pub name: Option<String>,
    /// Gadget slot, 0 to 3 (four slots at most).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub slot: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamically_spawned: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveLevel {
    Objective,
    SubObjective,
    Opportunity,
    OpportunityStep,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Objective {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub id: String,
    pub level: ObjectiveLevel,
    /// Raw state (see `status`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub state: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<ObjectiveStatus>,
}

/// 4 is completed (every finished opportunity step) and 2 is active (the
/// tracked objective). 1 (listed, not finished, not tracked) and 3 (failed)
/// are inferred.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveStatus {
    Open,
    Active,
    Failed,
    Completed,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TrackedObjective {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub objective: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub objective_state: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub opportunity: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub items: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub items_despawned: u32,
    /// Items in the player's inventory (attached to the player).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub items_carried: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub items_equipped: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub npcs: u32,
    /// NPCs dead in the current level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub npcs_dead: u32,
    /// Placed entities removed from the level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub despawned: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub ai_groups: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub reinforcement_requesters: u32,
}

/// The campaign profile: `KntProfileSaveFile` and the `ProfileInSlot` copy.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CampaignProfile {
    /// Campaign playtime as the game counts it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 315_360_000)))]
    pub playtime_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub selected_slot: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graphics_reset: Option<bool>,
    /// Checkpoints unlocked for chapter select, in unlock order.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 1024), inner(regex(pattern = r"^[ -~]{1,128}$")))
    )]
    pub unlocked_checkpoints: Vec<String>,
    /// Story chapters with at least one unlocked checkpoint, ascending.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 17), inner(range(min = 1, max = 17)))
    )]
    pub chapters_reached: Vec<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 17)))]
    pub highest_chapter: Option<u8>,
    /// Mission codenames in first-unlock order.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 64), inner(regex(pattern = r"^[ -~]{1,64}$")))
    )]
    pub missions: Vec<String>,
    /// Each story slot with data: when and where it was saved.
    #[cfg_attr(feature = "schemas", schemars(length(max = 100)))]
    pub slots_with_data: Vec<SlotInfo>,
    /// Collectible ids picked up (game-wide, kept across slots).
    #[cfg_attr(
        feature = "schemas",
        schemars(
            length(max = 92),
            inner(regex(
                pattern = r"^[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}$"
            ))
        )
    )]
    pub unlocked_collectibles: Vec<String>,
    /// Unlocked collectibles whose kind is known (see `tables.rs`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 92)))]
    pub known_collectibles: Vec<KnownCollectible>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub campaign_skins: Vec<Skin>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub tac_sim_skins: Vec<Skin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub tac_sim_outfit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub customize_outfit: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub customize_outfit_def: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SlotInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub slot: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub saved_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<Checkpoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub spawnpoint_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub difficulty_id: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Skin {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub item: Option<String>,
    /// Template name of the gadget or firearm the skin is for.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,96}$")))]
    pub item_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9]{1,20}$")))]
    pub skin: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// `remote/KntProfileSaveFile[-BCK-N]/data.save`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    pub location: Location,
    /// N of `-BCK-N`; absent for the main profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub backup: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub saved_at_ms: Option<i64>,
    pub header: Header,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub campaign: Option<CampaignProfile>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LocalProfile {
    /// `remote/LocalProfile/data.save`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    pub location: Location,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub saved_at_ms: Option<i64>,
    pub header: Header,
    /// `Version` of the profile layout (3 seen).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub format_version: Option<u32>,
    /// The game's Steam stats, named.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<GameStats>,
    /// Every stat as stored, including the ones without a known name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub raw_stats: Vec<RawStat>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub achievements: Vec<Achievement>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub achievements_unlocked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub inventory_items: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub online_inventory_items: u32,
    /// The "story complete" screens seen (`Main` after the credits).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 16), inner(regex(pattern = r"^[A-Za-z0-9_]{1,64}$")))
    )]
    pub story_complete_seen: Vec<String>,
    /// Items whose "new" tag was dismissed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub new_items_seen: Option<u32>,
    /// Size of the checkpoint history kept for the menus.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub checkpoint_history: Option<u32>,
    /// The remaining menu and consent flags (`CustomProfileData`), values only
    /// when they are booleans or numbers.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub flags: Vec<ProfileFlag>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProfileFlag {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.\-]{1,128}$"))
    )]
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synced: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RawStat {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65_535)))]
    pub id: u32,
    /// 1 integer, 2 float (Steam stat types).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub kind: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1_000_000_000.0, max = 1_000_000_000.0)))]
    pub value: Option<f64>,
}

/// Named Steam stats. Collectible totals are game limits; gadget uses have no
/// cap and get a sanity bound.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameStats {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 92)))]
    pub collectibles: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 36)))]
    pub playing_cards: Option<u32>,
    /// MI6 files.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 23)))]
    pub intel: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14)))]
    pub mementos: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub postcards: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub legacy_items: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000_000)))]
    pub gadget_watch_uses: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000_000)))]
    pub gadget_laser_uses: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000_000)))]
    pub gadget_dart_uses: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000_000)))]
    pub gadget_blast_uses: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000_000)))]
    pub gadget_smoke_uses: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000_000)))]
    pub gadget_shockwave_uses: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000_000)))]
    pub gadget_missile_uses: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000_000)))]
    pub gadget_explosive_uses: Option<u32>,
    /// Distinct gadget types used.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub gadget_types_used: Option<u32>,
    /// TacSim clearance level.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub tac_sim_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub tac_sim_missions_done: Option<u32>,
    /// TacSim "Rose Tigerbeetle" split times 1 to 6, as stored (floats).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 6), inner(range(min = 0.0, max = 10_000_000.0)))
    )]
    pub tac_sim_split_times: Vec<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    /// NN of `KNT_Achievement_NN`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 63)))]
    pub number: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<String>,
    pub unlocked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirmed_by_server: Option<bool>,
    /// 0 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100.0)))]
    pub progress: Option<f64>,
    /// Emulator files only: when it was unlocked.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub unlocked_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SystemData {
    /// `remote/SystemData/data.save`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    pub location: Location,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MS)))]
    pub saved_at_ms: Option<i64>,
    pub header: Header,
    /// Menu options stored.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub options: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub audio_profiles: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub hud_profiles: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EmulatorKind {
    /// `achievements.ini` / `stats.ini` (RUNE).
    Rune,
    /// `achievements.json` / `stats/<name>` (Goldberg / GSE).
    Goldberg,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorFiles {
    pub kind: EmulatorKind,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 8), inner(length(min = 1, max = 512)))
    )]
    pub files: Vec<String>,
    /// Achievements the file lists, unlocked or not.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub achievements: Vec<Achievement>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub achievements_unlocked: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<GameStats>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
/// No postcard id is proven yet, so there is no `postcard` variant.
pub enum CollectibleKind {
    PlayingCard,
    Intel,
    Memento,
    LegacyItem,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct KnownCollectible {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}$"
        ))
    )]
    pub id: String,
    pub kind: CollectibleKind,
}
