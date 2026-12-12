//! The Cyberpunk 2077 stats document.

use serde::Serialize;

/// Top level: every save folder in brief, the selected saves in depth, and
/// totals across all of them.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Saves read in depth (`sav.dat` decoded), newest first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 24)))]
    pub slots: Vec<Slot>,
    /// Every save folder from its metadata only, newest first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub saves: Vec<SaveEntry>,
    pub profile: Profile,
    /// Name and category of every item record listed in the slots'
    /// inventories, stashes and mods, once per document, sorted by id.
    /// Records the public tables do not know are left out.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16384)))]
    pub catalog: Vec<CatalogItem>,
    /// Titles of the quest ids in the slots' `finishedQuestIds`, once per
    /// document, sorted by id. Ids without a known title are left out.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub quests: Vec<QuestTitle>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct QuestTitle {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    pub id: String,
    /// English journal titles (RED Modding wiki "Reference: Quest Ids"). One
    /// save id can cover several journal quests: `q001` is The Rescue, The
    /// Ripperdoc and The Ride.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 16)))]
    #[cfg_attr(feature = "schemas", schemars(inner(length(min = 1, max = 96))))]
    pub titles: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CatalogItem {
    /// TweakDB id of the item record.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1099511627775_i64)))]
    pub id: u64,
    /// English display name (CyberCAT-SimpleGUI `DisplayNames.json`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
    /// The record's item category (CyberCAT-SimpleGUI `ItemClasses.json`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<ItemKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    Manual,
    Auto,
    Quick,
    PointOfNoReturn,
    EndGame,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveEntry {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub folder: String,
    pub kind: SlotKind,
    pub index: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{1,32}$")))]
    pub playthrough_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1606780800000_i64, max = 4102444800000_i64))
    )]
    pub saved_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 60)))]
    pub level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 50)))]
    pub street_cred: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 315360000)))]
    pub play_time_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub game_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub finished_quests: Option<u32>,
    /// `metadata.fileSize` equals the size of the folder's `sav.dat`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_size_matches: Option<bool>,
    /// This save is also in `slots`.
    pub deep: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// `ManualSave-3/sav.dat` (or the metadata file when `sav.dat` is missing).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub folder: String,
    pub kind: SlotKind,
    pub index: u32,
    /// The game's own save time (local wall clock read as UTC).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1606780800000_i64, max = 4102444800000_i64))
    )]
    pub saved_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save: Option<SaveData>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LifePath {
    Corpo,
    Nomad,
    StreetKid,
}

impl LifePath {
    pub fn from_game(text: &str) -> Option<Self> {
        Some(match text {
            "Corporate" | "Corpo" => Self::Corpo,
            "Nomad" => Self::Nomad,
            "StreetKid" => Self::StreetKid,
            _ => return None,
        })
    }
}

/// The game's internal names are shifted from the menu: `Story` is the
/// menu's Easy, `Easy` is Normal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
    VeryHard,
}

impl Difficulty {
    pub fn from_game(text: &str) -> Option<Self> {
        Some(match text {
            "Story" => Self::Easy,
            "Easy" => Self::Normal,
            "Hard" => Self::Hard,
            "VeryHard" => Self::VeryHard,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Gender {
    Male,
    Female,
}

impl Gender {
    pub fn from_game(text: &str) -> Option<Self> {
        Some(match text {
            "Male" => Self::Male,
            "Female" => Self::Female,
            _ => return None,
        })
    }
}

/// A localization key (`LocKey#12345`); the text lives in the game's string
/// tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LocKey {
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991_i64))
    )]
    pub loc_key: u64,
}

impl LocKey {
    pub fn parse(text: &str) -> Option<Self> {
        let key = text.strip_prefix("LocKey#")?.parse().ok()?;
        Some(Self {
            loc_key: crate::safe_u64(key)?,
        })
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Attributes {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 3, max = 20)))]
    pub body: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 3, max = 20)))]
    pub reflexes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 3, max = 20)))]
    pub technical_ability: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 3, max = 20)))]
    pub intelligence: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 3, max = 20)))]
    pub cool: Option<u32>,
}

/// The twelve pre-2.0 skills the metadata still carries (1..=20).
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LegacySkills {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub handguns: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub assault: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub annihilation: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub athletics: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub street_brawler: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub cold_blood: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub stealth: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub engineering: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub crafting: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub breach_protocol: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub quickhacking: Option<u32>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// One `name=value` entry of the metadata's headline facts.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SetFact {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2147483648_i64, max = 2147483647_i64)))]
    pub value: i64,
}

impl SetFact {
    pub fn parse(text: &str) -> Option<Self> {
        let (name, value) = text.split_once('=')?;
        let name = name.trim();
        if name.is_empty() || name.len() > 96 {
            return None;
        }
        Some(Self {
            name: name.to_owned(),
            value: value.trim().parse().ok()?,
        })
    }
}

/// Quest category, from the id prefix the game uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestKind {
    Main,
    Side,
    Gig,
    Activity,
    Other,
}

/// Finished quest counts by category. `phantomLiberty` counts the subset
/// that belongs to the expansion.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct QuestProgress {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub total: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub main: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    pub side: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub gigs: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    pub activities: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    pub other: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 300)))]
    pub phantom_liberty: u32,
}

impl QuestProgress {
    pub fn from_ids<'a>(
        ids: impl Iterator<Item = &'a str>,
        classify: fn(&str) -> (QuestKind, bool),
    ) -> Self {
        let mut out = Self::default();
        let mut seen = std::collections::BTreeSet::new();
        for id in ids {
            if !seen.insert(id) {
                continue;
            }
            let (kind, expansion) = classify(id);
            out.total += 1;
            match kind {
                QuestKind::Main => out.main += 1,
                QuestKind::Side => out.side += 1,
                QuestKind::Gig => out.gigs += 1,
                QuestKind::Activity => out.activities += 1,
                QuestKind::Other => out.other += 1,
            }
            if expansion {
                out.phantom_liberty += 1;
            }
        }
        out
    }
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{1,32}$")))]
    pub playthrough_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{1,32}$")))]
    pub point_of_no_return_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub save_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub game_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub build_patch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1606780800000_i64, max = 4102444800000_i64))
    )]
    pub saved_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 60)))]
    pub level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 50)))]
    pub street_cred: Option<u32>,
    /// Time played on this character, as the load menu shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 315360000)))]
    pub play_time_seconds: Option<u64>,
    /// Same clock, but kept across reloads of older saves.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 315360000)))]
    pub playthrough_time_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub life_path: Option<LifePath>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_gender: Option<Gender>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brain_gender: Option<Gender>,
    pub attributes: Attributes,
    pub legacy_skills: LegacySkills,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<LocKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_quest: Option<LocKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracked_quest: Option<LocKey>,
    /// Journal path of the tracked objective.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub tracked_objective: Option<String>,
    /// The quest phase the save was made in.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub quest_phase: Option<String>,
    pub finished_quests: QuestProgress,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    #[cfg_attr(feature = "schemas", schemars(inner(length(max = 64))))]
    pub finished_quest_ids: Vec<String>,
    /// The headline story facts the game copies into the metadata.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub flags: Vec<SetFact>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
    /// Expansions active in the save (`ep1` is Phantom Liberty).
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    #[cfg_attr(feature = "schemas", schemars(inner(length(max = 16))))]
    pub expansions: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_modded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_forced: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_checkpoint: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_point_of_no_return: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_end_game_save: Option<bool>,
    /// Size of `sav.dat` when the game wrote it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 67108864)))]
    pub file_size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub build_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub initial_build_id: Option<String>,
}

/// A TweakDB record id (CRC-32 of the record name plus its length, so it
/// fits in 40 bits) with the name when this crate knows it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TweakRef {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1099511627775_i64)))]
    pub id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveData {
    pub container: ContainerInfo,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<Character>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub money: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inventory: Option<InventorySummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipment: Option<Equipment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story: Option<Story>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat: Option<Combat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<World>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crafting: Option<Crafting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicles: Option<Vehicles>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 58)))]
    pub achievements: Option<Vec<Achievement>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(min = 0))))]
    pub arcade_high_scores: Option<Vec<f64>>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ContainerInfo {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub save_version: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub game_version: u32,
    /// `2.31` style label for known game versions.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub game_version_label: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub archive_version: u32,
    /// Game definition path from the header; empty in every save seen.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub game_definition: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 67108864)))]
    pub compressed_bytes: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 201326592)))]
    pub decompressed_bytes: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub chunk_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2000000)))]
    pub node_count: u32,
    /// The top-level nodes in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub nodes: Vec<NodeInfo>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NodeInfo {
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 201326592)))]
    pub size: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2000000)))]
    pub children: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Character {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 60)))]
    pub level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub level_experience: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 50)))]
    pub street_cred: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub street_cred_experience: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub life_path: Option<LifePath>,
    pub attributes: Attributes,
    /// The 2.0 skills (`headhunter`, `netrunner`, `shinobi`, `solo`,
    /// `engineer`) and, in 1.x saves, the twelve old skills.
    #[cfg_attr(feature = "schemas", schemars(length(max = 18)))]
    pub skills: Vec<Skill>,
    /// 2.0 perks bought, as the game's perk ids (`Body_Central_Perk_1_1`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 194)))]
    pub perks: Vec<Perk>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 194)))]
    pub perk_count: u32,
    /// Phantom Liberty Relic perks (the `Espionage_` ids).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub relic_perk_count: u32,
    /// Pre-2.0 perks bought (`perkAreas`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    pub legacy_perk_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "properties": {"spent": {"type": "integer", "maximum": 81}, "unspent": {"type": "integer", "maximum": 81}}, "additionalProperties": true}])))]
    pub attribute_points: Option<Points>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "properties": {"spent": {"type": "integer", "maximum": 237}, "unspent": {"type": "integer", "maximum": 100}}, "additionalProperties": true}])))]
    pub perk_points: Option<Points>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "properties": {"spent": {"type": "integer", "maximum": 15}, "unspent": {"type": "integer", "maximum": 15}}, "additionalProperties": true}])))]
    pub relic_points: Option<Points>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub highest_breach_level: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["headhunter", "netrunner", "shinobi", "solo", "engineer", "relic", "handguns", "assault", "annihilation", "athletics", "street_brawler", "cold_blood", "stealth", "engineering", "crafting", "breach_protocol", "quickhacking", "blades"])))]
    pub id: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 60)))]
    pub level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub experience: i64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Perk {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    pub id: String,
    /// English menu name (CyberCAT-SimpleGUI `Perks.json`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 3)))]
    pub level: u32,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Points {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub spent: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub unspent: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct InventorySummary {
    /// Item entries across V's own inventory.
    pub player_items: u32,
    pub stash_items: u32,
    pub gear_items: u32,
    pub stack_items: u32,
    pub quest_items: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub sub_inventories: Vec<SubInventorySummary>,
    pub components: Components,
    /// Every item in V's inventory (sub-inventory 1), in save order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 10000)))]
    pub items: Vec<InventoryItem>,
    /// Every item in the stash (sub-inventory 1000000), in save order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 10000)))]
    pub stash: Vec<InventoryItem>,
}

/// One inventory entry. Its name and category are in the document's
/// `catalog`. Defaults are left out: `quantity` 1, flags false.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct InventoryItem {
    /// TweakDB id of the item record.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1099511627775_i64)))]
    pub id: u64,
    /// Stack size; left out when 1.
    #[serde(skip_serializing_if = "is_one")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub quantity: u32,
    /// Tier, for records with a fixed tier: the record's tier plus the
    /// constant tier modifiers the save holds (upgrades). Left out when the
    /// game rolls the tier from its loot curves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<Quality>,
    /// `+` (1) or `++` (2) on top of `quality`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 2)))]
    pub plus: Option<u8>,
    /// Times upgraded at a crafting bench (`WasItemUpgraded`). Tier 1 to
    /// Tier 5++ is 10 steps.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub upgrades: Option<u32>,
    /// An iconic weapon: it has the iconic mod slot.
    #[serde(skip_serializing_if = "is_false")]
    pub iconic: bool,
    /// Crafted by V (`IsItemCrafted`).
    #[serde(skip_serializing_if = "is_false")]
    pub crafted: bool,
    /// Quest item flag.
    #[serde(skip_serializing_if = "is_false")]
    pub quest: bool,
    /// The equipment areas it is equipped in (`OuterChest`, `Weapon`,
    /// `WeaponWheel`, `EyesCW`...); a weapon is often in two.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_]{1,64}$")))
    )]
    pub equipped: Vec<String>,
    /// Attached mods, scopes, muzzles and cyberware parts. The weapon's fixed
    /// receiver, barrel, magazine, stock and grip are left out, and so is an
    /// iconic weapon's own mod (see `iconic`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub mods: Vec<ItemMod>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemMod {
    /// Attachment slot record without `AttachmentSlots.` (`Scope`,
    /// `PowerModule`, `IconicWeaponModLegendary`...).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    pub slot: Option<&'static str>,
    /// The slot's TweakDB id, only when its name is not known.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1099511627775_i64)))]
    pub slot_id: Option<u64>,
    /// TweakDB id of the attached item record (named in `catalog`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1099511627775_i64)))]
    pub id: u64,
}

/// `ItemClasses.json` `Type`: the record's `itemCategory`, else its class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Clothing,
    General,
    Weapon,
    Cyberware,
    Recipe,
    Item,
    WeaponMod,
    Part,
    Consumable,
    Gadget,
    /// `UIGlamdocCustomizationItem`: cyberware appearance options.
    Glamdoc,
    WeaponItem,
}

impl ItemKind {
    pub fn from_class(text: &str) -> Option<Self> {
        Some(match text {
            "Clothing" => Self::Clothing,
            "General" => Self::General,
            "Weapon" => Self::Weapon,
            "Cyberware" => Self::Cyberware,
            "ItemRecipe" => Self::Recipe,
            "Item" => Self::Item,
            "WeaponMod" => Self::WeaponMod,
            "Part" => Self::Part,
            "Consumable" => Self::Consumable,
            "Gadget" => Self::Gadget,
            "UIGlamdocCustomizationItem" => Self::Glamdoc,
            "WeaponItem" => Self::WeaponItem,
            _ => return None,
        })
    }
}

/// Item tier: Tier 1 (common) to Tier 5 (legendary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    Common,
    Uncommon,
    Rare,
    Epic,
    Legendary,
}

impl Quality {
    pub const ALL: [Self; 5] = [
        Self::Common,
        Self::Uncommon,
        Self::Rare,
        Self::Epic,
        Self::Legendary,
    ];

    /// A `gamedataQuality` name (`RarePlus`) as tier and plus level.
    pub fn from_record(text: &str) -> Option<(Self, u8)> {
        let (base, plus) = if let Some(base) = text.strip_suffix("PlusPlus") {
            (base, 2)
        } else if let Some(base) = text.strip_suffix("Plus") {
            (base, 1)
        } else {
            (text, 0)
        };
        let quality = match base {
            "Common" => Self::Common,
            "Uncommon" => Self::Uncommon,
            "Rare" => Self::Rare,
            "Epic" => Self::Epic,
            "Legendary" => Self::Legendary,
            _ => return None,
        };
        Some((quality, plus))
    }
}

fn is_one(value: &u32) -> bool {
    *value == 1
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SubInventorySummary {
    /// Decimal string: entity hashes do not fit a JSON number.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^\d{1,20}$")))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<&'static str>,
    pub items: u32,
}

/// Crafting and upgrade components held by V (2.0 tiers).
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Components {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub item_t1: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub item_t2: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub item_t3: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub item_t4: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub item_t5: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub upgrade_t3: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub upgrade_t4: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub upgrade_t5: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub quickhack_t2: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub quickhack_t3: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub quickhack_t4: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub quickhack_t5: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    /// Equipped cyberware per body area (`EyesCW`, `ArmsCW`...).
    #[cfg_attr(feature = "schemas", schemars(length(max = 47)))]
    pub cyberware: Vec<EquipArea>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub cyberware_count: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub weapons: Vec<ItemRef>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EquipArea {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub area: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub items: Vec<ItemRef>,
}

/// An item record id with its English display name (CyberCAT-SimpleGUI
/// `DisplayNames.json`). The full entry, with tier and mods, is the
/// inventory item marked `equipped`.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemRef {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1099511627775_i64)))]
    pub id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 96)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// Arasaka, epilogue "Where Is My Mind?".
    TheDevil,
    /// Aldecaldos, "All Along the Watchtower".
    TheStar,
    /// Rogue or Johnny alone, "Path of Glory".
    TheSun,
    /// Johnny keeps the body, "New Dawn Fades".
    Temperance,
    /// Phantom Liberty, "Things Done Changed".
    TheTower,
    /// Suicide, "Path of Least Resistance".
    PathOfLeastResistance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Apartment {
    Northside,
    Japantown,
    Glen,
    CorpoPlaza,
}

/// Story state from the quest facts.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Story {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200000)))]
    pub fact_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub fact_tables: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    #[cfg_attr(feature = "schemas", schemars(extend("uniqueItems" = true)))]
    pub endings: Vec<Ending>,
    pub point_of_no_return_reached: bool,
    /// Base-game main jobs with a `_done` fact.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub main_jobs_done: u32,
    pub phantom_liberty: PhantomLiberty,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    #[cfg_attr(feature = "schemas", schemars(extend("uniqueItems" = true)))]
    pub apartments_bought: Vec<Apartment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 17)))]
    pub cyberpsychos_killed: Option<u32>,
    /// `ow_psychos_done`: cyberpsycho sightings finished, killed or not. The quest sets it when
    /// the job is done, so it can trail `cyberpsychosKilled` for a moment after a kill.
    /// Psycho Killer: 17 sightings.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 17)))]
    pub cyberpsychos_done: Option<u32>,
    /// Gigs counted per district by the fixers' loops (`<district>_sts_counter`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gigs: Option<DistrictGigs>,
    /// Gigs and hustles counted towards each district achievement (`<district>_achievement`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district_activities: Option<DistrictActivities>,
    /// `mq033_grafitti_counter`: tarot graffiti scanned for Fool on the Hill. The deck has 22
    /// cards (the Major Arcana).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 22)))]
    pub tarot_graffiti: Option<u32>,
    /// `carbought_counter`: vehicles bought from the Autofixer site. Sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub cars_bought: Option<u32>,
    /// `courier_missions_done`: Phantom Liberty courier (vehicle drop) jobs paid; the script adds 1
    /// per `sa_ep1_courier_tier*` reward. Sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub courier_jobs_done: Option<u32>,
    /// `number_of_ripperdocs_visited`: ripperdocs whose shop V has opened. Sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub ripperdocs_visited: Option<u32>,
    /// Lifepath from the prologue facts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub life_path: Option<LifePath>,
    /// Romances completed (`sq030_judy_lover`, `sq027_panam_lover`,
    /// `sq029_river_lover`, `sq028_kerry_lover`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    #[cfg_attr(feature = "schemas", schemars(extend("uniqueItems" = true)))]
    pub romances: Vec<Romance>,
    /// Story outcome facts that are set, by their game name, from a fixed
    /// list of choice facts (who lived, who V sided with, romance choices).
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub choices: Vec<StoryFact>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Romance {
    Judy,
    Panam,
    River,
    Kerry,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StoryFact {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4294967295_i64)))]
    pub value: u32,
}

/// Gigs counted per district (finished, or failed for the few gigs that count both).
/// Sanity bound per district: the game has about 80 gigs in all.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DistrictGigs {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub watson: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub westbrook: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub city_center: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub heywood: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub santo_domingo: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub badlands: Option<u32>,
    /// `ep1_sts_counter`: Mr. Hands' gigs in Dogtown.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub dogtown: Option<u32>,
}

/// District achievement counters (Yip Man, Little Tokyo, Bladerunner, Like Father Like Son,
/// Trade Union, No Man's Land, This Is Pacifica): gigs plus hustles. Always at or above the
/// district's gig count. Sanity bound.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DistrictActivities {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub watson: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub westbrook: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub city_center: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub heywood: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub santo_domingo: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub badlands: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 512)))]
    pub pacifica: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PhantomLiberty {
    pub installed: bool,
    pub active: bool,
    /// PL main jobs (`q301`..`q307`) done.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub main_jobs_done: u32,
    pub finished: bool,
}

/// Running counters the game keeps for achievements (`DataTrackingSystem`), plus a few
/// gameplay counters the scripts keep as quest facts (`gmpl_*`). The `npcMelee*` counters
/// count hits that NPCs took or blocked, nearly all of them from V.
/// `rangedKills`, `meleeKills` and `distractions` are never written by the game scripts and
/// stay 0.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Combat {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub killed_enemies: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub downed_enemies: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub defeated_enemies: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub incapacitated_enemies: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub finished_enemies: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub downed_with_ranged: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub downed_with_melee: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub downed_in_time_dilation: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub ranged_attacks: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub melee_attacks: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub ranged_kills: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub melee_kills: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub quickhacks: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub distractions: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub legendary_items_crafted: u32,
    /// `npcMeleeLightAttackReceived`: light melee hits that NPCs took.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub melee_light_hits_taken: u32,
    /// `npcMeleeStrongAttackReceived`: strong melee hits that NPCs took.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub melee_strong_hits_taken: u32,
    /// `npcMeleeBlockedAttacks`: melee attacks that NPCs blocked.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub melee_attacks_blocked: u32,
    /// `npcMeleeDeflectedAttacks`: melee attacks that NPCs deflected.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub melee_attacks_deflected: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub bluelines_used: u32,
    /// `npcMeleeBlockAttackReceived`: block-attack melee hits that NPCs took.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub melee_block_hits_taken: u32,
    /// `gmpl_npc_hit_by_melee_combofinal`: combo-finisher melee hits that NPCs took.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub melee_combo_finisher_hits: Option<u32>,
    /// `gmpl_npc_guardbreak`: NPC guards broken.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub guard_breaks: Option<u32>,
    /// `gmpl_player_dodged`: dodges (and dashes) V made.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub dodges: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// In-game clock in seconds since the story start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_time_seconds: Option<u64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 126)))]
    pub visited_districts: Vec<TweakRef>,
    /// Visited districts that are one of the 19 map districts or 6 regions.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 19)))]
    pub map_districts_visited: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 239)))]
    pub fast_travel_points: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub fast_travel_points_dogtown: u32,
    /// The unlocked fast-travel points, in save order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 239)))]
    pub fast_travel_unlocked: Vec<FastTravelPoint>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FastTravelPoint {
    /// TweakDB id of the `FastTravelPoints.*` record.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1099511627775_i64)))]
    pub id: u64,
    /// Record name without `FastTravelPoints.`: district and sub-district
    /// codes, then the kind (`dataterm`, `metro_ftp`) and number, e.g.
    /// `wat_kab_dataterm_06` (CyberCAT-SimpleGUI `FastTravel.json`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,96}$"))
    )]
    pub record: Option<&'static str>,
    /// English map name, where two public lists agree on it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Crafting {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 996)))]
    pub known_recipes: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Vehicles {
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub owned: Vec<TweakRef>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    /// The game's achievement id (`TheFool`), or the hash in hex.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 32)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub progress: f64,
}

/// The format has no checksum or signature; these are structural checks and
/// cross-checks between `sav.dat` and its metadata file.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    pub has_checksum: bool,
    pub chunks_contiguous: bool,
    pub node_table_exact: bool,
    pub nodes_in_bounds: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub chunks_decoded: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub bad_chunks: u32,
    pub nodes_read: u32,
    pub bad_node_ids: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inventory_consistent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facts_sorted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persistency_walked: Option<bool>,
    /// 2.0+: every `StatsSystem` modifier record parsed to its buffer's end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats_walked: Option<bool>,
    /// `metadata.fileSize` equals the `sav.dat` size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata_file_size_matches: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata_versions_match: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata_time_matches: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata_level_matches: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata_street_cred_matches: Option<bool>,
    /// The five attributes in the metadata equal the save's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata_attributes_match: Option<bool>,
    /// 2.0+ only: the five attributes plus unspent attribute points equal
    /// level + 21 (3 per attribute and 7 free at creation, 1 per level up).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attribute_points_consistent: Option<bool>,
}

/// Totals across every save folder.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub save_count: u32,
    pub playthrough_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 60)))]
    pub max_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 50)))]
    pub max_street_cred: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 315360000)))]
    pub max_play_time_seconds: Option<u64>,
    /// Distinct quest ids finished in any save.
    pub distinct_finished_quests: QuestProgress,
    /// Endings seen in any save: epilogue quests in any metadata, plus the
    /// facts of the saves read in depth.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    #[cfg_attr(feature = "schemas", schemars(extend("uniqueItems" = true)))]
    pub endings: Vec<Ending>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647_i64)))]
    pub max_money: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub latest_game_version: Option<u32>,
    pub phantom_liberty: bool,
    pub modded: bool,
}
