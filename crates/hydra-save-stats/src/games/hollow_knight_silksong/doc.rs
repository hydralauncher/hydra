//! The document's types. Bounds are game limits (see the module docs for
//! sources) or, where the game has none, generous sanity bounds.

use serde::Serialize;

/// A raw save id (scene name, tool id, quest id, flag name).
const ID: &str = r"^[A-Za-z0-9_ ()&'.,-]{1,64}$";
/// A playerData field name.
const FIELD: &str = r"^[A-Za-z][A-Za-z0-9_]{0,63}$";
const SNAKE: &str = r"^[a-z0-9_]{1,48}$";
/// A display name the game shows (area, character, map).
const NAME: &str = r"^[A-Za-z0-9' &-]{1,48}$";
const DATE: &str = r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$";
const VERSION: &str = r"^[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,6}$";

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One per save profile (`userN.dat`, 1 to 4 per save folder); a profile
    /// whose main file is gone comes from its newest backup or auto save.
    #[schemars(length(max = 32))]
    pub slots: Vec<Slot>,
    /// `shared.dat`, one per save folder: achievements and account-wide unlocks.
    #[schemars(length(max = 8))]
    pub shared: Vec<Shared>,
    /// Achievement and stat files a Steam emulator wrote next to the game.
    #[schemars(length(max = 4))]
    pub emulator_stats: Vec<EmulatorStats>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// Path below the save folder, the account folder replaced by `<storeUserId>`.
    #[schemars(length(min = 1, max = 256))]
    pub file: String,
    /// Which save folder (account) of the snapshot, in folder name order.
    #[schemars(range(max = 7))]
    pub root: u32,
    /// Profile number 1 to 4 (`userN.dat`).
    #[schemars(range(min = 1, max = 4))]
    pub slot: u32,
    pub source: SlotSource,
    /// `profileID` inside the save; equals `slot` for a game-written file.
    #[schemars(range(min = 0, max = 4))]
    pub profile_id: i64,
    /// Game version that wrote the save (`version`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = VERSION))]
    pub game_version: Option<String>,
    /// `RevisionBreak`: save format revision.
    #[schemars(range(min = 0, max = 1_000_000))]
    pub revision_break: i64,
    /// `date`, the local day of the last save (the game keeps no time of day).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = DATE))]
    pub saved_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 8_640_000_000_000_000i64))]
    pub file_modified_at_ms: Option<i64>,
    /// `playTime`, whole seconds.
    #[schemars(range(max = 315_360_000))]
    pub play_time_seconds: u64,
    pub completion: Completion,
    pub game_mode: GameMode,
    /// Steel Soul save that died (`permadeathMode` 2): the game no longer loads it.
    pub steel_soul_broken: bool,
    /// `bossRushMode`.
    pub boss_rush_mode: bool,
    pub progress: Progress,
    pub location: Location,
    pub currency: Currency,
    pub health: Health,
    pub silk: Silk,
    pub needle: Needle,
    /// Movement and story abilities owned, stable ids.
    #[schemars(length(max = 16), inner(regex(pattern = SNAKE)))]
    pub abilities: Vec<&'static str>,
    pub crests: Crests,
    pub tools: Tools,
    pub quests: Quests,
    pub journal: Journal,
    pub bosses: Checklist,
    pub collectibles: Collectibles,
    pub map: Map,
    pub travel: Travel,
    /// Characters met and their story state; only those with any.
    #[schemars(length(max = 80))]
    pub npcs: Vec<Npc>,
    pub bellhome: Bellhome,
    pub inventory: Inventory,
    pub minigames: Minigames,
    pub world: World,
    /// Pickups the game timestamps (`StoryEvents`), in save order.
    #[schemars(length(max = 128))]
    pub story_events: Vec<StoryEvent>,
    /// Auto saves of this profile (`Restore_PointsN/`), by number: up to 99
    /// rotating ones and 99 kept ones.
    #[schemars(length(max = 198))]
    pub restore_points: Vec<RestorePoint>,
    /// `userN.dat.bakN` and the per-version copies `userN_<version>.dat`.
    #[schemars(length(max = 16))]
    pub backups: Vec<Backup>,
    /// Every playerData bool that is true, by field name (all of them, so
    /// quest and NPC progress the typed fields skip is kept).
    #[schemars(length(max = 2000), inner(regex(pattern = FIELD)))]
    pub flags: Vec<String>,
    /// Every playerData int that is not zero, by field name.
    #[schemars(length(max = 500))]
    pub counters: Vec<Counter>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, Copy, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SlotSource {
    /// `userN.dat`.
    Main,
    /// `userN.dat.bakN`, the copy taken before the last save.
    Backup,
    /// `userN_<version>.dat`, the copy taken before a game update's first save.
    VersionBackup,
    /// The newest auto save, when no other copy of the profile is left.
    RestorePoint,
}

#[derive(Debug, Clone, Copy, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GameMode {
    Classic,
    SteelSoul,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Completion {
    /// `completionPercentage`, the game's own figure (whole numbers, max 100).
    #[schemars(range(min = 0, max = 100))]
    pub percent: f64,
    /// `PlayerData.CountGameCompletion` redone from the save's fields.
    #[schemars(range(min = 0, max = 100))]
    pub computed_percent: u32,
    pub breakdown: CompletionBreakdown,
    /// `ConstructedFarsight`: the save menu shows the percentage.
    pub shown_in_menu: bool,
}

/// The parts `CountGameCompletion` adds up, one percent each.
#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CompletionBreakdown {
    /// Tool groups and silk skills unlocked (51 + 6).
    #[schemars(range(max = 57))]
    pub tools: u32,
    /// Base crests unlocked beyond Hunter.
    #[schemars(range(max = 6))]
    pub crests: u32,
    #[schemars(range(max = 4))]
    pub needle_upgrades: u32,
    #[schemars(range(max = 4))]
    pub crafting_kit_upgrades: u32,
    #[schemars(range(max = 4))]
    pub tool_pouch_upgrades: u32,
    #[schemars(range(max = 3))]
    pub silk_hearts: u32,
    /// Needolin, Swift Step, Cling Grip, Clawline, Silk Soar, Needle Strike,
    /// Sylphsong and Everbloom.
    #[schemars(range(max = 8))]
    pub abilities: u32,
    /// Extra masks (`maxHealthBase - 5`).
    #[schemars(range(max = 5))]
    pub masks: u32,
    /// Extra silk (`silkMax - 9`).
    #[schemars(range(max = 9))]
    pub silk: u32,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// 1 to 3: `act2Started`, then `blackThreadWorld`.
    #[schemars(range(min = 1, max = 3))]
    pub act: u32,
    /// Endings seen on this profile (`CompletedEndings` flags).
    #[schemars(length(max = 4))]
    pub endings: Vec<Ending>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_ending: Option<Ending>,
    /// `CompletedEndings` as stored (bit flags, 0 to 15).
    #[schemars(range(min = 0, max = 15))]
    pub endings_raw: i64,
    /// The Citadel melodies learned.
    #[schemars(length(max = 3), inner(regex(pattern = SNAKE)))]
    pub melodies: Vec<&'static str>,
    /// The Act 3 hearts taken.
    #[schemars(length(max = 4), inner(regex(pattern = SNAKE)))]
    pub hearts: Vec<&'static str>,
    /// `gainedCurse`: the Witch's curse was taken.
    pub cursed: bool,
    /// Act 3 and its opening scene played (`act3_enclaveWakeSceneCompleted`).
    pub act3_intro_done: bool,
}

#[derive(Debug, Clone, Copy, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    WeaverQueen,
    TwistedChild,
    SnaredSilk,
    SisterOfTheVoid,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// `mapZone` of the respawn point.
    pub map_zone: NamedInt,
    /// `extraRestZone`, set when resting somewhere outside the map zones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra_rest_zone: Option<NamedInt>,
    /// `respawnScene`: the scene of the bench or respawn point.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = ID))]
    pub respawn_scene: Option<String>,
    /// `currentArea`, the area text shown last.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = ID))]
    pub current_area: Option<String>,
    /// `atBench`: saved at a bench.
    pub at_bench: bool,
}

/// An enum value with its stable name when known.
#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NamedInt {
    #[schemars(range(min = 0, max = 1000))]
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = SNAKE))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Currency {
    /// `geo`. The game sets no rosary cap, so `Gameplay.GetCurrencyCap` falls
    /// back to 9,999,999.
    #[schemars(range(max = 9_999_999))]
    pub rosaries: i64,
    /// `ShellShards`: every way the game adds shards caps them at 400 plus
    /// 25% per Tool Pouch upgrade, so 800 at most (`PlayerData.AddShards`).
    #[schemars(range(max = 800))]
    pub shell_shards: i64,
    /// The cap `Gameplay.GetCurrencyCap` gives at this Tool Pouch level.
    #[schemars(range(min = 400, max = 800))]
    pub shell_shard_cap: i64,
    /// Rosaries banked in rosary strings and necklaces (`Rosary_Set_*`
    /// collectables worth 30, 60, 120, 220 and 340).
    #[schemars(range(max = 10_000_000))]
    pub rosaries_in_strings: i64,
    /// Shell shards banked in bundles (`Shard Pouch` 80, `Fixer Idol` 60,
    /// `Great Shard` 140, `Pristine Core` 220).
    #[schemars(range(max = 10_000_000))]
    pub shards_in_bundles: i64,
    /// The cocoon left at the last death, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cocoon: Option<Cocoon>,
    /// Rosaries and shards waiting in the Crawbell (`CrawbellCurrency`).
    #[schemars(range(max = 100_000))]
    pub crawbell_rosaries: i64,
    #[schemars(range(max = 100_000))]
    pub crawbell_shell_shards: i64,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Cocoon {
    #[schemars(regex(pattern = ID))]
    pub scene: String,
    /// `HeroCorpseMoneyPool`: the rosaries held at death.
    #[schemars(range(max = 9_999_999))]
    pub rosaries: i64,
    /// `HeroCorpseType` flag 1: the Dead Bug's Purse kept half.
    pub purse_split: bool,
    /// `HeroCorpseType` flag 2: died cursed.
    pub cursed: bool,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CountedId {
    #[schemars(regex(pattern = ID))]
    pub id: String,
    #[schemars(range(min = 0, max = 9999))]
    pub count: i64,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    /// `maxHealthBase`: 5 to start, one more per four Mask Shards.
    #[schemars(range(min = 5, max = 10))]
    pub max_masks: i64,
    /// Mask Shards collected: `(maxHealthBase - 5) * 4 + heartPieces`.
    #[schemars(range(max = 20))]
    pub mask_shards: i64,
    /// `heartPieces`: shards toward the next mask.
    #[schemars(range(max = 3))]
    pub pending_shards: i64,
    /// `health` at the save (the game refills it on load).
    #[schemars(range(max = 10))]
    pub current: i64,
    /// `healthBlue`: Plasmium (lifeblood) masks.
    #[schemars(range(max = 20))]
    pub lifeblood: i64,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Silk {
    /// `silkMax`: 9 to start, one more per two Spool Fragments.
    #[schemars(range(min = 9, max = 18))]
    pub spool_size: i64,
    /// Spool Fragments collected: `(silkMax - 9) * 2 + silkSpoolParts`.
    #[schemars(range(max = 18))]
    pub spool_fragments: i64,
    /// `silkSpoolParts`: a fragment waiting for its pair.
    #[schemars(range(max = 1))]
    pub pending_fragments: i64,
    /// `silkRegenMax`: Silk Hearts bound.
    #[schemars(range(max = 3))]
    pub silk_hearts: i64,
    /// `IsSilkSpoolBroken`: the spool broke at a death and was not mended.
    pub spool_broken: bool,
    /// `silk` at the save. The game stores it unclamped (values above the
    /// spool are seen), so the bound is a sanity bound.
    #[schemars(range(max = 1000))]
    pub current: i64,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Needle {
    /// `nailUpgrades`: 0 to 4.
    #[schemars(range(max = 4))]
    pub upgrades: i64,
    #[schemars(regex(pattern = SNAKE))]
    pub name: &'static str,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Crests {
    /// `CurrentCrestID`, raw.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = ID))]
    pub current: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = ID))]
    pub previous: Option<String>,
    /// Every crest the save knows, with its equipped tools.
    #[schemars(length(max = 24))]
    pub list: Vec<Crest>,
    /// Base crests unlocked (Hunter, Reaper, Wanderer, Beast, Witch,
    /// Architect, Shaman).
    #[schemars(range(max = 7))]
    pub base_unlocked: u32,
    /// `UnlockedExtraYellowSlot` and `UnlockedExtraBlueSlot` (Vesticrest).
    pub extra_yellow_slot: bool,
    pub extra_blue_slot: bool,
    /// Tools in the Vesticrest slots (`ExtraToolEquips`).
    #[schemars(length(max = 4))]
    pub extra_equipped: Vec<SlotTool>,
    /// Memory Lockets held, not yet used on a crest (`Crest Socket Unlocker`).
    #[schemars(range(max = 20))]
    pub unused_memory_lockets: i64,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Crest {
    #[schemars(regex(pattern = ID))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = SNAKE))]
    pub name: Option<&'static str>,
    pub unlocked: bool,
    /// Slots opened on this crest.
    #[schemars(range(max = 16))]
    pub slots_unlocked: u32,
    /// Tool ids equipped, in slot order.
    #[schemars(length(max = 16), inner(regex(pattern = ID)))]
    pub equipped: Vec<String>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlotTool {
    #[schemars(regex(pattern = ID))]
    pub slot: String,
    #[schemars(regex(pattern = ID))]
    pub tool: String,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Tools {
    /// Tools and silk skills the save lists, unlocked or not.
    #[schemars(length(max = 96))]
    pub list: Vec<Tool>,
    #[schemars(range(max = 96))]
    pub unlocked: u32,
    /// Silk skills unlocked, stable ids.
    #[schemars(length(max = 6), inner(regex(pattern = SNAKE)))]
    pub silk_skills: Vec<&'static str>,
    /// `ToolPouchUpgrades`: 0 to 4.
    #[schemars(range(max = 4))]
    pub pouch_upgrades: i64,
    /// `ToolKitUpgrades` (Crafting Kit): 0 to 4.
    #[schemars(range(max = 4))]
    pub crafting_kit_upgrades: i64,
    /// Refillable tools (`ToolLiquids`).
    #[schemars(length(max = 8))]
    pub liquids: Vec<Liquid>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    #[schemars(regex(pattern = ID))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = SNAKE))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<ToolKindId>,
    pub unlocked: bool,
    /// `AmountLeft`: uses left before the next bench refill.
    #[schemars(range(min = 0, max = 999))]
    pub amount_left: i64,
}

#[derive(Debug, Clone, Copy, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolKindId {
    SilkSkill,
    Red,
    Blue,
    Yellow,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Liquid {
    #[schemars(regex(pattern = ID))]
    pub id: String,
    #[schemars(range(min = 0, max = 99))]
    pub refills_left: i64,
    pub used_extra: bool,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Quests {
    /// `QuestCompletionData`, every quest the save has touched.
    #[schemars(length(max = 128))]
    pub list: Vec<Quest>,
    /// Main quests completed.
    #[schemars(range(max = 128))]
    pub main_completed: u32,
    /// Wishes (side quests) completed.
    #[schemars(range(max = 128))]
    pub wishes_completed: u32,
    /// Wishes accepted and not yet completed.
    #[schemars(range(max = 128))]
    pub wishes_active: u32,
    /// `QuestRumourData`: wishes heard of on the boards.
    #[schemars(length(max = 128), inner(regex(pattern = ID)))]
    pub rumours: Vec<String>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Quest {
    #[schemars(regex(pattern = ID))]
    pub id: String,
    /// `main` or the wish type (`hunt`, `gather`, `courier`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = SNAKE))]
    pub kind: Option<&'static str>,
    pub seen: bool,
    pub accepted: bool,
    pub completed: bool,
    /// `WasEverCompleted`: completed once, even if the quest restarted.
    pub ever_completed: bool,
    /// `CompletedCount`: repeatable courier runs count up.
    #[schemars(range(min = 0, max = 9999))]
    pub completed_count: i64,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    /// `EnemyJournalKillData`, one entry per enemy met.
    #[schemars(length(max = 300))]
    pub entries: Vec<JournalEntry>,
    #[schemars(range(max = 300))]
    pub encountered: u32,
    /// Entries at or past their kill target.
    #[schemars(range(max = 300))]
    pub completed: u32,
    /// Completed entries among the 230 the journal needs.
    #[schemars(range(max = 230))]
    pub required_completed: u32,
    #[schemars(range(max = 230))]
    pub required_total: u32,
    /// Sum of all kills.
    #[schemars(range(max = 100_000_000))]
    pub total_kills: i64,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    #[schemars(regex(pattern = ID))]
    pub id: String,
    #[schemars(range(min = 0, max = 1_000_000))]
    pub kills: i64,
    /// Kills the entry needs to complete, when the enemy is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 100))]
    pub kills_required: Option<u32>,
    pub seen: bool,
}

/// A fixed list of things to find; `items` holds the ids found.
#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Checklist {
    #[schemars(range(max = 64))]
    pub found: u32,
    #[schemars(range(max = 64))]
    pub total: u32,
    #[schemars(length(max = 64), inner(regex(pattern = SNAKE)))]
    pub items: Vec<&'static str>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    pub mask_shards: Checklist,
    pub spool_fragments: Checklist,
    pub memory_lockets: Checklist,
    pub craftmetal: Checklist,
    pub silkeaters: Checklist,
    pub keys: Checklist,
    pub mossberries: Checklist,
    pub pale_oil: Checklist,
    pub fleas: Checklist,
    pub mementos: Checklist,
    /// Relics found (`Relics`): `collected`, then `deposited` at the Relic board.
    #[schemars(length(max = 48))]
    pub relics: Vec<Relic>,
    /// Materium entries collected (`MateriumCollected`), raw ids.
    #[schemars(length(max = 64), inner(regex(pattern = ID)))]
    pub materium: Vec<String>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Relic {
    #[schemars(regex(pattern = ID))]
    pub id: String,
    pub collected: bool,
    pub deposited: bool,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Map {
    /// `scenesVisited`: every scene and room part entered, in save order.
    /// About 830 pieces are on the map; memories, arenas and interiors are not.
    #[schemars(length(max = 2000), inner(regex(pattern = ID)))]
    pub scenes_visited: Vec<String>,
    /// `scenesMapped`: map pieces drawn, in save order (835 exist).
    #[schemars(length(max = 1000), inner(regex(pattern = ID)))]
    pub scenes_mapped: Vec<String>,
    /// Map progress per map zone, every zone that has rooms.
    #[schemars(length(max = 42))]
    pub areas: Vec<AreaMap>,
    /// Area maps owned (`Has<Area>Map`).
    #[schemars(length(max = 28))]
    pub maps: Vec<MapItem>,
    /// Areas entered at least once (`visited<Area>`), raw flag names.
    #[schemars(length(max = 64), inner(regex(pattern = FIELD)))]
    pub areas_visited: Vec<String>,
    /// Map pin sets bought (`hasPin<Kind>`).
    #[schemars(length(max = 12), inner(regex(pattern = FIELD)))]
    pub pins: Vec<&'static str>,
    /// Markers placed by the player, all colours.
    #[schemars(range(max = 1000))]
    pub markers_placed: u32,
    /// `mapAllRooms`: a debug switch that reveals the whole map.
    pub all_rooms_debug: bool,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AreaMap {
    /// `MapZone` id.
    #[schemars(regex(pattern = SNAKE))]
    pub id: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = NAME))]
    pub name: Option<&'static str>,
    /// Map pieces in this zone (the largest, the Citadel, has 87).
    #[schemars(range(max = 200))]
    pub rooms_total: u32,
    #[schemars(range(max = 200))]
    pub rooms_mapped: u32,
    #[schemars(range(max = 200))]
    pub rooms_visited: u32,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapItem {
    /// The `Has<Area>Map` flag.
    #[schemars(regex(pattern = FIELD))]
    pub id: &'static str,
    #[schemars(regex(pattern = NAME))]
    pub name: &'static str,
}

/// One character's story state. `flags` and `values` are the playerData
/// fields that track the character, raw (their names say what they mean:
/// `garmondSeenInSong02`, `pilbyFriendship`).
#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Npc {
    #[schemars(regex(pattern = SNAKE))]
    pub id: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = NAME))]
    pub name: Option<&'static str>,
    /// Any of the character's `met`, `meet` or `introduced` flags is set.
    pub met: bool,
    /// Met again in Act 3 (a `...Act3` met flag).
    pub met_act3: bool,
    /// A `...Killed` flag is set.
    pub killed: bool,
    /// Items bought from this character (`Purchased*`, `MerchantEnclave*`).
    #[schemars(length(max = 8), inner(regex(pattern = SNAKE)))]
    pub purchases: Vec<&'static str>,
    /// The character's playerData bools that are true.
    #[schemars(length(max = 64), inner(regex(pattern = FIELD)))]
    pub flags: Vec<String>,
    /// The character's playerData ints that are not zero.
    #[schemars(length(max = 16))]
    pub values: Vec<Counter>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Travel {
    /// `UnlockedFastTravel`: the Bellway network is open.
    pub bellways_open: bool,
    /// Bellway stations opened beyond the first (all ten unlock `BELLWAYS_FULL`).
    #[schemars(length(max = 10), inner(regex(pattern = SNAKE)))]
    pub bellways: Vec<&'static str>,
    /// Ventrica stations opened (all six unlock `TUBES_FULL`).
    #[schemars(length(max = 6), inner(regex(pattern = SNAKE)))]
    pub ventricas: Vec<&'static str>,
    /// `FastTravelNPCLocation`: where the Bell Beast waits.
    #[schemars(range(min = 0, max = 64))]
    pub bell_beast_station: i64,
    /// `CaravanTroupeLocation`: where the Flea Caravan has moved to.
    pub flea_caravan: NamedInt,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Bellhome {
    /// `BelltownHouseState`.
    pub state: NamedInt,
    pub paint: NamedInt,
    pub furnishings: Checklist,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    /// `Collectables` with a non-zero amount, raw ids.
    #[schemars(length(max = 128))]
    pub items: Vec<CountedId>,
    /// Mementos deposited at the Bellhome, raw ids.
    #[schemars(length(max = 16), inner(regex(pattern = ID)))]
    pub mementos_deposited: Vec<String>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Minigames {
    /// Flea Festival best scores.
    #[schemars(range(max = 10_000))]
    pub flea_juggling_best: i64,
    #[schemars(range(max = 10_000))]
    pub flea_bouncing_best: i64,
    #[schemars(range(max = 10_000))]
    pub flea_dodging_best: i64,
    /// `pinGalleriesCompleted`: Loddie's pin challenges cleared.
    #[schemars(range(max = 16))]
    pub pin_galleries_completed: i64,
    /// `SprintMasterCurrentRace`: Sprintmaster races won so far.
    #[schemars(range(max = 16))]
    pub sprintmaster_race: i64,
    pub sprintmaster_extra_race_won: bool,
    /// `CompletedWeaveSprintChallenge` and its fastest tier.
    pub weave_sprint_completed: bool,
    pub weave_sprint_max: bool,
    /// `HalfwayDrinksPurchased` at the Halfway Home.
    #[schemars(range(max = 10_000))]
    pub halfway_drinks: i64,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// `sceneData.persistentBools` set to true: broken walls, opened gates,
    /// picked items.
    #[schemars(range(max = 20_000))]
    pub persistent_bools_set: u32,
    #[schemars(range(max = 20_000))]
    pub persistent_ints: u32,
    /// Rosary deposits (`geoRocks`) mined out.
    #[schemars(range(max = 1000))]
    pub rosary_rocks_mined: u32,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StoryEvent {
    pub kind: StoryEventKind,
    #[schemars(regex(pattern = ID))]
    pub scene: String,
    /// Play time at the pickup, whole seconds.
    #[schemars(range(max = 315_360_000))]
    pub play_time_seconds: u64,
}

#[derive(Debug, Clone, Copy, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StoryEventKind {
    MaskShard,
    SpoolFragment,
    SimpleKey,
    MemoryLocket,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestorePoint {
    #[schemars(length(min = 1, max = 256))]
    pub file: String,
    /// `number`, also in the file name: 1 to 99.
    #[schemars(range(min = 1, max = 99))]
    pub number: i64,
    /// `NODEL` file: an act start the game never rotates out.
    pub permanent: bool,
    /// What triggered the auto save (`AutoSaveName`).
    pub milestone: NamedInt,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = VERSION))]
    pub game_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = DATE))]
    pub saved_on: Option<String>,
    /// Both containers (the file and the save nested in it) are as the game
    /// writes them.
    pub container_valid: bool,
    /// The wrapper's `date`, `version`, `number` and `identifier` agree with
    /// the nested save and the file name.
    pub consistent: bool,
    pub summary: Summary,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    #[schemars(length(min = 1, max = 256))]
    pub file: String,
    pub source: SlotSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = VERSION))]
    pub game_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = DATE))]
    pub saved_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 8_640_000_000_000_000i64))]
    pub file_modified_at_ms: Option<i64>,
    pub container_valid: bool,
    pub summary: Summary,
}

/// The headline numbers of an older copy of the profile.
#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    #[schemars(range(max = 315_360_000))]
    pub play_time_seconds: u64,
    #[schemars(range(min = 0, max = 100))]
    pub completion_percent: f64,
    #[schemars(range(min = 1, max = 3))]
    pub act: u32,
    #[schemars(range(max = 9_999_999))]
    pub rosaries: i64,
    #[schemars(range(max = 800))]
    pub shell_shards: i64,
    #[schemars(range(min = 5, max = 10))]
    pub max_masks: i64,
    #[schemars(range(min = 9, max = 18))]
    pub spool_size: i64,
    #[schemars(range(max = 4))]
    pub needle_upgrades: i64,
    #[schemars(range(max = 300))]
    pub journal_entries: u32,
    #[schemars(range(max = 96))]
    pub tools_unlocked: u32,
    pub map_zone: NamedInt,
    pub game_mode: GameMode,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Counter {
    #[schemars(regex(pattern = FIELD))]
    pub id: String,
    #[schemars(range(min = -2_147_483_648i64, max = 2_147_483_647i64))]
    pub value: i64,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// Header, trailer, base64 and padding exactly as the game writes them.
    pub container_valid: bool,
    /// The stored completion equals the recount from the save's own fields.
    /// A few real saves store one point more than the recount (cause
    /// unknown), so treat a mismatch as a soft signal.
    pub completion_matches: bool,
    /// Shell shards within the pouch cap (`ShellShards <= shellShardCap`).
    pub shell_shards_within_cap: bool,
    /// Story event times never go backwards and never pass the save's play time.
    pub story_events_ordered: bool,
    /// Mask Shard and Spool Fragment pickups recorded in `StoryEvents` match
    /// the counts; `None` when the save predates `StoryEvents`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story_events_match_counts: Option<bool>,
    /// Restore points and backups have no more play time than the save.
    /// Loading an older auto save from the menu breaks this legitimately.
    pub older_copies_behind: bool,
    /// `profileID` equals the slot of the file name.
    pub profile_id_matches: bool,
    /// Debug switches the shipped game never sets (`isInvincible`,
    /// `infiniteAirJump`, `mapAllRooms`).
    pub debug_switches_off: bool,
    /// playerData fields in the file (about 1,300; grows with game versions).
    #[schemars(range(max = 5000))]
    pub field_count: u32,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Shared {
    #[schemars(length(min = 1, max = 256))]
    pub file: String,
    #[schemars(range(max = 7))]
    pub root: u32,
    /// Achievements the game has recorded as unlocked, raw ids
    /// (`DEFEATED_BELLBEAST`, ...). 52 on Steam.
    #[schemars(length(max = 64), inner(regex(pattern = r"^[A-Z][A-Z0-9_]{1,47}$")))]
    pub achievements: Vec<String>,
    /// `RecPermadeathMode`: Steel Soul mode unlocked.
    pub steel_soul_unlocked: bool,
    /// `MapPinVisibilityState`: 0 pins and key, 1 pins, 2 neither.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 2))]
    pub map_pin_visibility: Option<i64>,
    /// `ENDING_B`: Act 2 was reached on some profile (unlocks the Citadel
    /// of Song menu style; not an achievement).
    pub act2_reached: bool,
    /// `unlockedMenuStyle`: the menu style picked last.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = ID))]
    pub menu_style: Option<String>,
    /// Keys set to 1 that this parser does not know, raw.
    #[schemars(length(max = 64), inner(regex(pattern = FIELD)))]
    pub other_flags: Vec<String>,
    pub container_valid: bool,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EmulatorStats {
    #[schemars(length(min = 1, max = 256))]
    pub file: String,
    #[schemars(length(max = 64))]
    pub achievements: Vec<EmulatorAchievement>,
    #[schemars(length(max = 64))]
    pub stats: Vec<Counter>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EmulatorAchievement {
    #[schemars(regex(pattern = r"^[A-Z][A-Z0-9_]{1,47}$"))]
    pub id: String,
    /// Unix seconds of the unlock, when the file has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 8_640_000_000_000i64))]
    pub unlocked_at: Option<i64>,
}
