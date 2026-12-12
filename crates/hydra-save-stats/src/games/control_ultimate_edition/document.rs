//! The CONTROL Ultimate Edition document. Bounds are the corpus maxima with
//! headroom; see the module comment in `mod.rs` for how each field was
//! checked.

#[cfg(feature = "schemas")]
use schemars::JsonSchema;
use serde::Serialize;

/// The sector names files and Control Points use (`hub`, `maintenance`,
/// `awe`...), lowercased.
#[cfg(feature = "schemas")]
pub const SECTOR: &str = r"^[a-z0-9_]{1,32}$";

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One per save folder in the snapshot (Steam Cloud, an emulator's
    /// folder), the most recently written first.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 8)))]
    pub saves: Vec<Save>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Location {
    /// `userdata/<id>/870780/remote`.
    SteamUserdata,
    /// A Steam emulator's save folder.
    Emulator,
    Other,
}

/// The save a folder's player is at: slot 0, the game in progress.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Save {
    pub location: Location,
    /// The slot read: 0 unless slot 0 is missing or unreadable, then the
    /// newest readable slot.
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub slot: u32,
    /// Slots 1 to 10 in the folder: the checkpoints the game keeps at
    /// mission starts, one per slot, in story order.
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub checkpoint_slots: u32,
    /// The save holds no time of its own; this is the file's.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// `PlayerProperties.source`: the Source currency the player holds.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000_000)))]
    pub source: u64,
    pub ability_points: AbilityPoints,
    /// Missions (not Bureau Alerts) the mission manager marks completed.
    /// Absent when the mission record did not read.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub missions_completed: Option<u32>,
    /// `PlayerProperties.foundNarrativeObjects`: collectibles picked up
    /// (documents, recordings, hotline calls...).
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub collectibles_found: u32,
    pub control_points: ControlPoints,
    /// The powers the player has, in this order. Absent when the inventory
    /// record did not read.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub abilities: Option<Vec<Ability>>,
    /// The Service Weapon forms the player has, with the tier of each.
    /// Absent when the inventory record did not read.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub weapon_forms: Option<Vec<WeaponForm>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outfits: Option<Outfits>,
    /// The sector the save puts the player in (`_global`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SECTOR)))]
    pub current_sector: Option<String>,
    /// Sectors with a state file in the slot (`savegame-slot-NN_<sector>`):
    /// the game writes one once the player has been there. `foundation`
    /// and `awe` are the two expansions' sectors.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16), inner(regex(pattern = SECTOR))))]
    pub sectors: Vec<String>,
    pub integrity: Integrity,
}

/// `PlayerProperties` ability points. In every corpus save unspent plus
/// spent equals total.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AbilityPoints {
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub unspent: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub spent: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub total: u32,
}

/// `PlayerProperties.unlockedControlPoints`.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ControlPoints {
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub unlocked: u32,
    /// Unlocked Control Points by the sector each names, most first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub by_sector: Vec<SectorCount>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SectorCount {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SECTOR)))]
    pub sector: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1024)))]
    pub count: u32,
}

/// The six powers, by their in-game names (the save's `unlock_*` items:
/// `dodge` is Evade, `compel` is Seize).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Ability {
    Melee,
    Launch,
    Evade,
    Shield,
    Seize,
    Levitate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponForm {
    pub form: Form,
    /// The upgrade tier of the form (its `Weapon Player <form><tier>` item).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 3)))]
    pub tier: u8,
}

/// Service Weapon forms by their in-game names; the save's items are
/// `Pistol`, `Shotgun`, `SMG`, `Railgun`, `Rocket Launcher` and
/// `Sticky Grenade` (the AWE expansion's form).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Form {
    Grip,
    Shatter,
    Spin,
    Pierce,
    Charge,
    Surge,
}

/// The OUTFIT record: twelve outfits, each locked or unlocked.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Outfits {
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub unlocked: Vec<Outfit>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 12)))]
    pub unlocked_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worn: Option<Outfit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Outfit {
    Civilian,
    JanitorsAssistant,
    ExpeditionGear,
    AsynchronousSuit,
    DirectorsSuit,
    TacticalResponse,
    AstralDiveSuit,
    CandidateP7,
    OfficeAssistant,
    GoldenSuit,
    UrbanResponse,
    ExtradimensionalSuit,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// `_persistent` records that did not read to their exact end (their
    /// fields are absent). The slot is read only when its CRC-32 matches and
    /// its player record reads.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub records_unread: Vec<Record>,
    /// `_global` was present, its CRC-32 matched and it read to its end.
    pub global_read: bool,
    /// Slots of the folder skipped because their `_persistent` failed those
    /// checks.
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub slots_unreadable: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Record {
    Missions,
    Inventory,
    Outfits,
}
