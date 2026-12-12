//! The CONTROL Resonant document. Bounds are the corpus maxima with
//! headroom; see the module comment in `mod.rs` for how each field was
//! checked.

#[cfg(feature = "schemas")]
use schemars::JsonSchema;
use serde::Serialize;

/// Internal names (`zone_downtown`, `perfect_dodge`, `common_material_a`).
#[cfg(feature = "schemas")]
pub const NAME: &str = r"^[a-z0-9_]{1,64}$";
/// English item names from the public table (`Corrupted Element`).
#[cfg(feature = "schemas")]
pub const LABEL: &str = r"^[A-Za-z ]{1,40}$";

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One per save slot (a playthrough) and save folder, the most recently
    /// saved first.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 16)))]
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Location {
    /// `userdata/<id>/3669870/remote`.
    SteamUserdata,
    /// A Steam emulator's save folder.
    Emulator,
    /// GOG Galaxy's cloud-save folder.
    GogGalaxy,
    Other,
}

/// What wrote the save the slot is read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SaveKind {
    /// `auto-<0-9>`: the ring of ten autosaves.
    Autosave,
    /// `key-<id>`: the save the game makes at a story key moment.
    KeyMoment,
    /// `return`: a return point later autosaves refer to.
    ReturnPoint,
}

/// One slot, read from its newest save (highest save counter).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    pub location: Location,
    /// The slot number (file name and header agree).
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub slot: u32,
    pub kind: SaveKind,
    /// Header save time, Unix seconds (UTC).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 946_684_800_i64, max = 4_102_444_800_i64))
    )]
    pub saved_at: Option<i64>,
    /// Header play time.
    pub play_time_seconds: u32,
    /// Header save counter: saves made in this slot.
    pub saves_made: u32,
    /// The first part of the save's jump point: the zone or level the
    /// player is in (`zone_downtown`, `dungeon_watchtower`,
    /// `oldest_house_interior`...).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub area: Option<String>,
    /// Distinct key-moment saves in the slot (17 different ones in the
    /// corpus, each tied to one story point).
    #[cfg_attr(feature = "schemas", schemars(range(max = 256)))]
    pub key_moments: u32,
    /// The slot has the key-moment save whose jump point is in the
    /// `epilogue` quest (in the corpus, only slots at world level 8 or 9
    /// with five or six Resonants defeated).
    pub epilogue_reached: bool,
    /// From the same save's `persi-global`. Absent when no save of the slot
    /// has one that reads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// The save's world level: the u32 after the fact tables (the MIT
    /// editor's "active world level"). On real saves it is 0 in the opening
    /// and goes straight to 2 with or before the first Resonant (Debris)
    /// defeat (never 1: so did all 6 slots seen leaving 0); then it rises
    /// one step at a time and never drops. Every later Resonant defeat
    /// raises it, in the same save or the next one (58 of 58), and some
    /// story points raise it with no defeat (14 steps). So it is one more
    /// than the Resonants defeated in most saves (461 of 670), and 9 only
    /// with all six. The game shows no such number (guides describe the
    /// Resonant Cycles without one; enemies show a Power Level), so this is
    /// the save's own count, not a level the player sees.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 100)))]
    pub world_level: Option<u32>,
    /// Talents bought: the nodes of the Talents graph.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub talents: Option<u32>,
    /// The seven zones.
    #[cfg_attr(feature = "schemas", schemars(length(max = 7)))]
    pub zones: Vec<ZoneState>,
    /// Resonants (bosses) defeated.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub resonants_defeated: Vec<Resonant>,
    /// `quests/resonants/defeated_all_resonants`.
    pub all_resonants_defeated: bool,
    /// `ability_unlocks/*` flags that are set, by ability name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 20), inner(regex(pattern = NAME))))]
    pub abilities: Vec<&'static str>,
    pub currencies: Currencies,
    /// Crafting materials held, by fact name and item name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 21)))]
    pub materials: Vec<Material>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Downtown,
    /// Shown as Central.
    Frontline,
    /// The evacuation zone.
    Hiss,
    Mold,
    Pattern,
    Twisted,
    Undercity,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ZoneState {
    pub zone: Zone,
    /// `map_unlocks/map_unlocked_zone_<zone>`.
    pub map_unlocked: bool,
    /// The zone's district level and XP. Absent when the sections after
    /// the fact tables did not read.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 100)))]
    pub level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000_000)))]
    pub xp: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Resonant {
    Astral,
    Dancer,
    Debris,
    Heat,
    Mold,
    Psychic,
}

/// Balances; a currency the save does not list is 0.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Currencies {
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000_000)))]
    pub source: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000_000)))]
    pub talent_points: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000_000)))]
    pub power_upgrade_points: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000_000)))]
    pub health_upgrade_points: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000_000)))]
    pub reset_items: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000_000)))]
    pub living_shards: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000_000)))]
    pub resonant_tokens: u64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Material {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = NAME)))]
    pub id: &'static str,
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = LABEL)))]
    pub name: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1_000_000_000)))]
    pub count: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// Saves of the slot whose header passed every check (envelope, CRC,
    /// version 16, slot number, exact end).
    #[cfg_attr(feature = "schemas", schemars(range(max = 256)))]
    pub saves_read: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 256)))]
    pub saves_unreadable: u32,
    /// The `persi-global` read is not the newest save's: that one failed
    /// its checks, so the newest save whose file passed was used.
    pub older_save: bool,
    /// The sections after the fact tables (world level, graphs, ability
    /// loadout, districts, outfit) read; the fields from them are absent
    /// otherwise.
    pub sections_read: bool,
}
