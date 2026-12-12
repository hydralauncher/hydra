//! The document one snapshot produces.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Every save slot, newest file first. A snapshot can hold more than one
    /// save folder (Steam's `SaveGames`, GOG's `GOGSaveGames`, a folder the
    /// player added); a slot whose file appears twice counts once. Manual
    /// saves have no limit; past 256 slots the oldest are left out.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// From the file name: `manual` (`ManualSave<n>`), `auto`
    /// (`Autosave<n>`, a ring of 5), `quick` (`Quicksave<n>`, a ring of 5),
    /// `final_auto` (`FinalAutosave`, written by a quest's `Final` autosave
    /// step: the main finale's and side quests') or `return_to_safety`
    /// (`ReturnToSafetyAutosave`).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(manual|auto|quick|final_auto|return_to_safety)$"))
    )]
    pub kind: &'static str,
    /// The `<n>` of the file name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub index: Option<u32>,
    /// The `.sav` file's modification time on the player's machine.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// The container header's `ESaveVersion`, which the game bumps when its
    /// save layout changes: 134 on the 1.0.x builds (branch `patch2`), 136
    /// on update 1.1 (`patch3`), 142 on update 1.2 (`Patch4`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 255)))]
    pub save_version: u32,
    /// The container header's `EGameVersion` (5, `Patch2Hotfix1`, on every
    /// real save).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 255)))]
    pub game_version: u32,
    /// Size of the world state inside the Oodle Kraken chunks, which Hydra
    /// does not decompress (0.15-2.1 MB in the corpus).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 268_435_456)))]
    pub uncompressed_bytes: u32,
    /// The header's offsets and chunk area agree with the file length.
    pub container_consistent: bool,
    /// The save's `.meta` sidecar, when it sits next to the `.sav` and
    /// matches it (name, type, versions and time). The game writes one with
    /// every save, but the default Steam backup rule takes `*.sav` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<Meta>,
}

/// The save summary the game shows in its load menu (`FUISaveInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    /// `Date`: the game's save time, local wall-clock time with no zone,
    /// written as if it were UTC milliseconds.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub saved_at_local_ms: i64,
    /// `Day`: the in-game day. 0 on every save made during the prologue
    /// quests (`q000` to `q002`), 1 when Act 1 (`q101`) starts; never goes
    /// down across a player's saves.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub day: u32,
    /// `PlayTime`, in seconds.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 360_000_000)))]
    pub play_time_seconds: u32,
    /// `BuildVersion`: the changelist of the game build that wrote the save
    /// (256181, 256189 and 256914 in the corpus).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99_999_999)))]
    pub build_version: Option<u32>,
}
