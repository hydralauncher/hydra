//! The document Baldur's Gate 3 saves turn into. Bounds are the game's own
//! limits (bg3.wiki) or generous sanity caps where the game has none.

use serde::Serialize;

#[cfg(feature = "schemas")]
const UUID: &str = r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$";
/// Script and level ids: letters, digits and underscores.
#[cfg(feature = "schemas")]
const SCRIPT_ID: &str = r"^[A-Za-z0-9_]+$";
#[cfg(feature = "schemas")]
const SNAKE: &str = r"^[a-z0-9_]+$";
/// Display names: any text without control characters.
#[cfg(feature = "schemas")]
const DISPLAY_NAME: &str = r"^[^\x00-\x1F]+$";
/// Template names: ids, a few with spaces, dots or dashes.
#[cfg(feature = "schemas")]
const TEMPLATE_NAME: &str = r"^[A-Za-z0-9_ .\-]+$";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SaveKind {
    Manual,
    Quick,
    Auto,
}

/// The part of the story a level belongs to, from its id prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Act {
    Menu,
    Prologue,
    Act1,
    Act2,
    Act3,
    Finale,
    Epilogue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DifficultyMode {
    Explorer,
    Balanced,
    Tactician,
    Honour,
    Custom,
    Unknown,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One entry per `.lsv` save package.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2000)))]
    pub slots: Vec<Save>,
    /// One entry per `profileN.lsf` (account-wide profile data).
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub profiles: Vec<Profile>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_modified_at_ms: Option<i64>,
    /// Tutorial pop-ups the profile has already seen.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10000)))]
    pub tutorial_entries_shown: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tutorial_completed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_sign_up_dlcs: Option<bool>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub unlocked_dlc_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub twitch_drops_received: u32,
    /// Honour-mode sessions whose single save was disabled.
    #[cfg_attr(feature = "schemas", schemars(range(max = 100000)))]
    pub disabled_single_save_sessions: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Save {
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_modified_at_ms: Option<i64>,
    /// The name the save list shows (automatic or typed by the player).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub save_name: Option<String>,
    /// When the game wrote the save, Unix seconds (`meta.lsf` SaveTime).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_577_836_800, max = 4_102_444_800i64))
    )]
    pub saved_at: Option<i64>,
    /// From `meta.lsf` SaveGameType.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_kind: Option<SaveKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub save_game_type: Option<i64>,
    /// The game's running save counter (`SaveGameID`; -1 when unset).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 100_000_000)))]
    pub save_number: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[0-9]+(\.[0-9]+){1,3}$"), length(max = 32))
    )]
    pub game_version: Option<String>,
    /// Store the save was made on (`steam`, `galaxy`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SNAKE), length(max = 32)))]
    pub platform: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub original_platform: Option<i64>,
    /// Random id of the playthrough; every save of one campaign shares it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = UUID)))]
    pub campaign_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    /// Time played in this campaign (`meta.lsf` TimeStamp, equal to the
    /// journal's CurrentGameTime). 10,000 hours is a sanity cap.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 36_000_000)))]
    pub playtime_seconds: Option<i64>,
    /// Level id, e.g. `WLD_Main_A`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub level: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub act: Option<Act>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub sub_region: Option<String>,
    /// The party leader's name as the save list shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub leader_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tutorial_finished: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_unofficial_mods: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crossplay: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_single_save: Option<bool>,
    /// Modules loaded with the save, the game's own included.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub mods: Vec<Mod>,
    /// `SaveInfo.json` "Active Party": party members and followers.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub active_party: Vec<ActiveMember>,
    /// The player-controlled party from the entity store.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub characters: Vec<Character>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story: Option<StoryStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<World>,
    pub integrity: Integrity,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Difficulty {
    pub mode: DifficultyMode,
    /// The ids `SaveInfo.json` lists, e.g. `DifficultyMedium`, `RulesetLarian`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16), inner(regex(pattern = SCRIPT_ID), length(max = 64))))]
    pub ids: Vec<String>,
    /// Rulesets from `meta.lsf` (`DIFFICULTY_MEDIUM`, `RULESET_LARIAN`, ...).
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub rulesets: Vec<RawId>,
    /// Custom-mode modifiers (ruleset modifier UUID and its value).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub custom_modifiers: Vec<RulesetModifier>,
    /// What an Honour run became after it failed; absent when it did not.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = UUID)))]
    pub dishonor_selection: Option<String>,
    /// `meta.lsf` Difficulty byte, meaning unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub level: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RulesetModifier {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = UUID)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 64)))]
    pub name: Option<String>,
    /// 1 bool, 2 int, 3 float, 4 string (from the stored value type).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub kind: i64,
    pub value: serde_json::Value,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Mod {
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = UUID)))]
    pub uuid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub folder: Option<String>,
    /// major.minor.revision.build from Version64.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$"), length(max = 64))
    )]
    pub version: Option<String>,
    /// mod.io publish handle; 0 for the game's own modules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publish_handle: Option<u64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ActiveMember {
    /// Origin id (`Generic` for a custom character, or a companion).
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub origin: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub race: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 30)))]
    pub level: i64,
    /// Total experience. Level 12 needs 100,000 (bg3.wiki "Experience"), but
    /// the game keeps counting past it; 2,000,000 is a sanity cap.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_000_000)))]
    pub experience: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_000_000)))]
    pub experience_current_level: i64,
    /// Class and subclass ids, one per class (multiclass up to 12).
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub classes: Vec<ActiveClass>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub sub_region: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ActiveClass {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub class: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub subclass: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Character {
    /// Script name without its GUID, e.g. `S_Player_Karlach`; custom
    /// characters use their race template name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub id: Option<String>,
    pub avatar: bool,
    /// Character name from character creation (typed by the player for a
    /// custom character).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub name: Option<String>,
    /// Level cap is 12 (bg3.wiki "Level"); 20 leaves room for mods.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 20)))]
    pub level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub available_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_000_000)))]
    pub experience: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub abilities: Option<Abilities>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1000, max = 10000)))]
    pub hit_points: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub max_hit_points: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub classes: Vec<ClassLevel>,
    /// One entry per level taken, in order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 20)))]
    pub level_ups: Vec<LevelUp>,
    /// Ability scores picked at character creation (point buy).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creation_abilities: Option<Abilities>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub race: Option<RawId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<RawId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<RawId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deity: Option<RawId>,
    /// Illithid powers unlocked (one tadpole or more each).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64), inner(regex(pattern = SCRIPT_ID), length(max = 128))))]
    pub illithid_powers: Vec<String>,
    pub tadpoled: bool,
    pub half_illithid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub tadpole_tree_state: Option<i64>,
    /// Gold the character carries, bags included. 1,000,000 is a sanity cap.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub gold: i64,
    /// In the active party; false for recruited companions elsewhere.
    pub in_party: bool,
    /// At camp (`camp.v1.PresenceComponent`).
    pub at_camp: bool,
    /// Worn and wielded items, by equipment slot.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub equipment: Vec<Item>,
    /// Everything else the character carries, in slot order; bag contents
    /// sit under their bag.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub inventory: Vec<Item>,
    /// Skill proficiencies: the background's two plus every skill picked at
    /// character creation and level-up. Proficiencies that come from race
    /// features or items are not stored in the save.
    #[cfg_attr(feature = "schemas", schemars(length(max = 18)))]
    pub skill_proficiencies: Vec<Skill>,
    /// Skills with expertise (double proficiency).
    #[cfg_attr(feature = "schemas", schemars(length(max = 18)))]
    pub expertise: Vec<Skill>,
    /// Spells picked at creation and level-up, after later swaps.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512), inner(regex(pattern = SCRIPT_ID), length(max = 128))))]
    pub learned_spells: Vec<String>,
    /// Passives picked at creation and level-up (fighting styles,
    /// manoeuvres, invocations, ...), after later swaps.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512), inner(regex(pattern = SCRIPT_ID), length(max = 128))))]
    pub selected_passives: Vec<String>,
    /// Spells and actions the character can use now: prepared spells, class
    /// and item actions (`spell.v0.SpellBookPrepares`). The actions every
    /// character has (jump, shove, dash, ...) are left out.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024), inner(regex(pattern = SCRIPT_ID), length(max = 128))))]
    pub prepared_spells: Vec<String>,
    /// Action resources: spell slots per level, class charges (rage, ki,
    /// sorcery points, ...), actions and movement.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub resources: Vec<ActionResource>,
}

/// An item. `stats` is the game's item id (`WPN_Longsword`,
/// `ARM_Boots_Leather`, `MAG_...`); display names and rarity live in game
/// files outside the save.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// English name from bg3.wiki, by root template or stats id.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = DISPLAY_NAME), length(max = 128)))]
    pub name: Option<&'static str>,
    /// Rarity as bg3.wiki gives it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarity: Option<Rarity>,
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub stats: String,
    /// The item's template (`CurrentTemplate`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = UUID)))]
    pub template: Option<String>,
    /// Name of a template the save carries itself (letters, keys and other
    /// story items whose stats id is generic).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = TEMPLATE_NAME), length(max = 256)))]
    pub template_name: Option<String>,
    /// Stack size; 1 for an item that does not stack.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1_000_000)))]
    pub quantity: i64,
    /// Set when the item is worn or wielded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equip_slot: Option<EquipSlot>,
    /// The item's slot in its inventory record: the equipment slot when
    /// equipped, else its place in the container.
    #[cfg_attr(feature = "schemas", schemars(range(min = -32768, max = 32767)))]
    pub slot: i64,
    /// One of a kind (`ItemType` Unique).
    #[serde(skip_serializing_if = "is_false")]
    pub unique: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub story_item: bool,
    /// What a bag or container holds.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub contents: Vec<Item>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    VeryRare,
    Legendary,
    Story,
}

/// Equipment slots in the game's order (bg3-newage).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EquipSlot {
    Helmet,
    Body,
    Cloak,
    MeleeMainHand,
    MeleeOffHand,
    RangedMainHand,
    RangedOffHand,
    Ring1,
    Underwear,
    Boots,
    Gloves,
    Amulet,
    Ring2,
    Wings,
    Horns,
    Overhead,
    Instrument,
    CampBody,
    CampShoes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Skill {
    Deception,
    Intimidation,
    Performance,
    Persuasion,
    Acrobatics,
    SleightOfHand,
    Stealth,
    Arcana,
    History,
    Investigation,
    Nature,
    Religion,
    Athletics,
    AnimalHandling,
    Insight,
    Medicine,
    Perception,
    Survival,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Ability {
    Strength,
    Dexterity,
    Constitution,
    Intelligence,
    Wisdom,
    Charisma,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ActionResource {
    pub resource: RawId,
    /// Spell level for spell slots, else 0.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub level: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100_000.0)))]
    pub amount: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100_000.0)))]
    pub max: f64,
    /// When it refills, if one of the common cases.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refill: Option<Refill>,
    /// The game's replenish value (low 16 bits): 2 every turn, 8 on a long
    /// rest, 16 on a short rest, 1 for one-off reaction toggles.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub replenish: i64,
}

/// Read from the corpus: action points refill each turn, spell slots and
/// rage on a long rest, warlock slots, ki and channel divinity on a short
/// rest, as bg3.wiki describes each resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Refill {
    Turn,
    ShortRest,
    LongRest,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Abilities {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 30)))]
    pub strength: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 30)))]
    pub dexterity: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 30)))]
    pub constitution: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 30)))]
    pub intelligence: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 30)))]
    pub wisdom: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 30)))]
    pub charisma: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ClassLevel {
    pub class: RawId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subclass: Option<RawId>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub level: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LevelUp {
    pub class: RawId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subclass: Option<RawId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feat: Option<RawId>,
    /// Every choice made at this level.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub choices: Vec<LevelUpChoice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChoiceKind {
    AbilityIncrease,
    RacialBonus,
    Skill,
    Expertise,
    Spell,
    Passive,
    Equipment,
}

/// One selector of a level-up: what kind of pick, the game's selector id
/// when it has one (`FightingStyle`, `Maneuvers`, `FeatASI`, ...), and the
/// picks.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LevelUpChoice {
    pub kind: ChoiceKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 64)))]
    pub selector: Option<String>,
    /// Ability points (`ability_increase`, `racial_bonus`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub abilities: Vec<AbilityBonus>,
    /// `skill` and `expertise` picks.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 18)))]
    pub skills: Vec<Skill>,
    /// Spell, passive or equipment ids.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64), inner(regex(pattern = SCRIPT_ID), length(max = 128))))]
    pub picks: Vec<String>,
    /// Earlier picks given up for new ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub swaps: Vec<Swap>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AbilityBonus {
    pub ability: Ability,
    #[cfg_attr(feature = "schemas", schemars(range(min = -10, max = 10)))]
    pub amount: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Swap {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub from: String,
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub to: String,
}

/// A game UUID and its name when this parser knows it.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RawId {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = UUID)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub name: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StoryStats {
    /// The story file's version header, e.g. "1.15".
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[0-9]+\.[0-9]+$"), length(max = 16))
    )]
    pub version: String,
    /// Act the story scripts track (`Tutorial`, `Act1`, `Act2`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 64)))]
    pub current_act: Option<String>,
    /// Achievements this campaign unlocked (Steam API ids, `BG3_QuestNN`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 128), inner(regex(pattern = SCRIPT_ID), length(max = 64))))]
    pub achievements: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub achievement_progress: Vec<AchievementProgress>,
    /// Every script counter (`DB_GlobalCounter`), e.g. `Camp_Rest_Count`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub counters: Vec<Counter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub long_rests: Option<i64>,
    /// Companion approval of each avatar, -100 to 100 (bg3.wiki "Approval").
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub approval: Vec<Approval>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub romance: Vec<Romance>,
    /// Tadpoles consumed per character (`DB_GLO_Tadpoled_Count`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub tadpoles: Vec<CharacterCount>,
    /// Background (inspiration) goals completed per character.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub background_goals: Vec<CharacterGoals>,
    /// Characters in the active party (`DB_Players`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64), inner(regex(pattern = SCRIPT_ID), length(max = 128))))]
    pub party: Vec<String>,
    /// Everyone who joined the team (`DB_PartOfTheTeam`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256), inner(regex(pattern = SCRIPT_ID), length(max = 128))))]
    pub team: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64), inner(regex(pattern = SCRIPT_ID), length(max = 128))))]
    pub avatars: Vec<String>,
    /// Characters and creatures the story marks dead (`DB_Dead`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub dead_count: u64,
    /// Characters and creatures defeated (`DB_Defeated`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub defeated_count: u64,
    /// Camp night events played (`DB_CampNight_Completed`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub camp_nights_completed: u64,
    /// Their ids, e.g. `NIGHT_AstarionHungerC_SneakOff`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096), inner(regex(pattern = SCRIPT_ID), length(max = 128))))]
    pub camp_nights: Vec<String>,
    /// Books read (`DB_Achievements_BG3_Quest43_BookRead`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub books_read: u64,
    /// Their book ids, e.g. `GEN_Planes_CityofJudgment`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096), inner(regex(pattern = SCRIPT_ID), length(max = 128))))]
    pub books: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub goal_count: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub database_count: u64,
    /// The whole story file was walked.
    pub complete: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AchievementProgress {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 64)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1_000_000, max = 1_000_000)))]
    pub value: i64,
    /// Set when the game tracks the progress per character.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub character: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Counter {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub id: String,
    /// Script counters have no game limit; a billion is a sanity cap.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1_000_000_000, max = 1_000_000_000)))]
    pub value: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub character: String,
    /// Index into `story.avatars` (0 in single player).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 63)))]
    pub avatar: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = -100, max = 100)))]
    pub value: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Romance {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub character: String,
    pub dating: bool,
    pub partnered: bool,
    pub was_partnered: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CharacterCount {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub character: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub count: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CharacterGoals {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub character: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub count: i64,
    /// Goal ids, e.g. `Act1_Acolyte_Resurrect`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256), inner(regex(pattern = SCRIPT_ID), length(max = 128))))]
    pub goals: Vec<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// In-game days passed (camp long rests advance it).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub days_passed: Option<i64>,
    /// Camp supply value in the camp chest.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub camp_supplies: Option<i64>,
    /// Gold carried by the whole player party.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000_000)))]
    pub party_gold: Option<i64>,
    /// Journal quests the party has progress in.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub quests: Vec<Quest>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 2048)))]
    pub quests_completed: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 2048)))]
    pub quests_closed: u64,
    /// Recipes known to the party.
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub recipes_known: u64,
    /// Their ids (`party.v1.RecipesComponent`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096), inner(regex(pattern = SCRIPT_ID), length(max = 128))))]
    pub recipes: Vec<String>,
    /// Contents of the Traveller's Chest (the item with
    /// `camp.v1.ChestComponent`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 8192)))]
    pub camp_chest: Vec<Item>,
    /// Crimes the crime system registered (its id counter).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000_000)))]
    pub crimes_registered: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub gossips_completed: u64,
    /// Their ids (raw gossip UUIDs; the game data that names them is not in
    /// the save).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096), inner(regex(pattern = UUID))))]
    pub gossips: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 1_000_000)))]
    pub dialog_log_entries: u64,
    /// Global story flags currently set.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub global_flags_set: u64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub custom_books: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quest {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 128)))]
    pub id: String,
    pub unlocked: bool,
    /// The journal no longer tracks it (finished or failed).
    pub closed: bool,
    /// The current objective is the quest's `_COMPLETION` entry.
    pub completed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = SCRIPT_ID), length(max = 160)))]
    pub objective: Option<String>,
    /// Journal steps unlocked so far.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub steps: u32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The package MD5 in the `.lsv` header matches its members.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_md5_valid: Option<bool>,
    /// The entity store's MurmurHash3 checksum matches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity_store_checksum_valid: Option<bool>,
    /// Package format version (18 since release).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub package_version: u32,
    /// LSF format version of `Globals.lsf`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub lsf_version: Option<u32>,
    /// Members missing from the package.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 8), inner(length(max = 64)))
    )]
    pub missing_members: Vec<String>,
}
