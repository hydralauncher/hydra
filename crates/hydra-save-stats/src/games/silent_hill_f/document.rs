//! The document one snapshot produces. Code names are snake_case forms of
//! the game's own values (`ENoceActionLevel::Normal` becomes `normal`).

use serde::Serialize;

#[cfg(feature = "schemas")]
use super::{MAX_BOSSES, MAX_SLOTS};

/// The latest date a JavaScript `Date` holds, in Unix milliseconds.
#[cfg(feature = "schemas")]
const MAX_DATE_MS: i64 = 8_640_000_000_000_000;
/// Play times are clamped to `u32::MAX` seconds.
pub(super) const MAX_SECONDS: u64 = u32::MAX as u64;
/// Counters are Unreal `int32` values.
#[cfg(feature = "schemas")]
const MAX_COUNT: u32 = i32::MAX as u32;
/// Chapter numbers have at most two digits.
#[cfg(feature = "schemas")]
const MAX_CHAPTER: u32 = 99;
/// Bound on a shrine upgrade level (the game's go up to 6).
#[cfg(feature = "schemas")]
const MAX_UPGRADE_LEVEL: u32 = 255;
/// Bound on omamori held and on a record's counts; the readers clamp to it
/// so an edited save still gives a document the schema accepts.
pub(super) const MAX_PROGRESS: u32 = 4096;
/// Bound on values the GVAS reader skipped.
#[cfg(feature = "schemas")]
const MAX_UNKNOWN_VALUES: u32 = 1_000_000;
/// Bound on bytes after the save object (64 MiB).
#[cfg(feature = "schemas")]
const MAX_TRAILING_BYTES: u64 = 64 * 1024 * 1024;
/// Bound on the nested lists read from one save (4 are read).
#[cfg(feature = "schemas")]
const MAX_NESTED_LISTS: u32 = 16;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// The newest slot (`SaveSlot<n>.sav`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playthrough: Option<Playthrough>,
    /// `SaveSlotSystem.sav`: state shared by every slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<System>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Playthrough {
    /// File name only (slots 100 to 102 are the game's rotating autosaves).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^SaveSlot\d{1,3}\.sav$"))
    )]
    pub file: String,
    /// Slot files in the snapshot (distinct contents).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_SLOTS)))]
    pub saves: u32,
    /// `SaveDate`: local wall-clock time with no zone, written as if it were
    /// UTC milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_DATE_MS)))]
    pub saved_at_local_ms: Option<i64>,
    /// `GameplayTime`, the in-game play clock (the game clock subsystem's
    /// `GameTimeSeconds` when a new-game save has none yet).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_SECONDS)))]
    pub playtime_seconds: u64,
    /// The `Ch<nn>` of `GameProgressTag` (`Progress.Story.Ch05...`). The save
    /// a finished game writes to start the next round from (`clearSave`) is
    /// at chapter 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_CHAPTER)))]
    pub chapter: Option<u32>,
    /// `GameProgressTag`, the game's story position tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_.]{1,128}$"))
    )]
    pub progress_tag: Option<String>,
    /// `LocationName`: the game's code name for where the save was made
    /// (`torii`, `old_district`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub location: Option<String>,
    /// `ActionLevel` (combat difficulty) as snake_case; real saves hold
    /// `casual`, `easy` and `normal`. A save without the property is at
    /// `easy`, the game's default; one whose value does not decode leaves
    /// this out.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub action_difficulty: Option<String>,
    /// `RiddleLevel` (puzzle difficulty) as snake_case; real saves hold
    /// `easy`, `normal` and `hard`. Missing means `easy`, as above.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub riddle_difficulty: Option<String>,
    /// `ManualSaveCount`: manual saves made in this round.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub manual_saves: u32,
    /// `IsGameClearSaveGame`: the save written after the credits, from
    /// which the next round starts.
    pub clear_save: bool,
    /// `EndingClearedBit`: endings cleared before or in this round. Not
    /// empty on a new-game-plus round.
    pub endings_cleared: Endings,
    /// `FaithValue`: faith, the currency spent at shrines. Edited saves can
    /// hold any value. Absent, like the other fields from nested lists, when
    /// the list could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_COUNT)))]
    pub faith: Option<u32>,
    /// Shrine upgrades bought, from the player state.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrades: Option<Upgrades>,
    /// Omamori charms held (`Omamories` in the inventory).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_PROGRESS)))]
    pub omamori_held: Option<u32>,
    /// Collection records the game keeps for its trophies. They carry over
    /// into the next round.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collections: Option<Collections>,
    /// Bosses whose `Beat<name>` record is complete, as code names (`miko`,
    /// `saishu`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_BOSSES)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[a-z0-9_]{1,64}$")))
    )]
    pub bosses_defeated: Option<Vec<String>>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Upgrades {
    /// `MaxHealthLevel` (0 to 6).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_UPGRADE_LEVEL)))]
    pub health: u32,
    /// `MaxStaminaLevel` (0 to 6).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_UPGRADE_LEVEL)))]
    pub stamina: u32,
    /// `MaxSanityLevel` (0 to 6).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_UPGRADE_LEVEL)))]
    pub sanity: u32,
}

/// `CurrentCount` and `TargetCount` of the game's own records.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collections {
    /// `GetHiddenOmamoris`: hidden omamori found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_omamori: Option<Progress>,
    /// `GetGachaOmamoris`: omamori drawn at the shrine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawn_omamori: Option<Progress>,
    /// `GetAllPockets`: omamori pockets (equipment slots) found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pockets: Option<Progress>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_PROGRESS)))]
    pub found: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_PROGRESS)))]
    pub total: u32,
}

/// Endings as the game's bit numbers.
///
/// Bit 0 is ending A, "Coming Home to Roost": on real saves it is set
/// exactly when the `ReachEndA` record is complete, and A is the first of the
/// game's ending types (`ENoceEndingType::TypeA_Massacre`). Every first
/// playthrough ends in "Coming Home to Roost", so every save of a finished
/// game holds that ending, and real saves hold no bit but 0. The other four
/// endings (`ReachEndB` to `D`, `ReachEndUFO`) are never reached on real
/// saves, so their bits have no name.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Endings {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = u32::BITS)))]
    pub count: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = u32::BITS), inner(range(min = 0, max = u32::BITS - 1))))]
    pub bits: Vec<u32>,
    /// Codes of the set bits whose ending is confirmed (bit 0 only), in bit
    /// order, as snake_case of the guides' names (`justice` for "Justice"),
    /// for the widget to show in the player's language. A set bit without a
    /// code is counted in `count` only.
    #[cfg_attr(feature = "schemas", schemars(length(max = u32::BITS), inner(regex(pattern = r"^[a-z0-9_]{1,64}$"))))]
    pub ids: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct System {
    /// `EndingClearedBit`, as in [`Playthrough::endings_cleared`].
    pub endings_cleared: Endings,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The save object was read up to its `None` terminator.
    pub complete: bool,
    /// Values the GVAS reader could not decode and skipped, in the save
    /// object and the nested lists read.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_UNKNOWN_VALUES)))]
    pub unknown_values: u32,
    /// Bytes after the save object (0 for every save seen).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_TRAILING_BYTES)))]
    pub trailing_bytes: u64,
    /// `Data` byte arrays read as nested property lists (player state,
    /// inventory, achievement and clock subsystems).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_NESTED_LISTS)))]
    pub nested_lists: u32,
    /// Nested lists that did not read cleanly to their end; their fields are
    /// left out.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_NESTED_LISTS)))]
    pub nested_incomplete: u32,
}
