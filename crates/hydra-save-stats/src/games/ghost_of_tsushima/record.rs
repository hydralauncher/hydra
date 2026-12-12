//! The player record and everything after it: difficulty, horse, character,
//! world, the run clock, the Legends profile, cosmetics, the equipped gear,
//! the gear table with upgrade levels, gear presets, ammo, materials and
//! currencies, then a hash-count log and the closing `0xDEADFEED`.
//!
//! The record opens with `MARKER, u32 0, difficulty, build name` ("Ship"),
//! then fixed gaps between length-prefixed strings. The Legends lists and the
//! gear tables are found again by their first entry names, which are game
//! constants, because the Legends class loadouts between them are not decoded.

use serde::Serialize;

use super::stream::{MARKER, count, find_all, name_hash, snake, string, text, trim_nul};
use super::world::GearOwnership;
use crate::bytes::{Reader, find, u32_le};

const AFTER_BUILD: usize = 4 + 37;
const AFTER_HORSE: usize = 15;
const AFTER_CHARACTER: usize = 32;
const WORLD_TO_CLOCK: usize = 0x5b;
const CLOCK_TO_IDS: usize = 2 + 8;
const IDS_TO_LEGENDS: usize = 28;
/// How far ahead a re-anchored list may start.
const SEARCH_WINDOW: usize = 256 * 1024;

/// 2020-01-01 and 2100-01-01 as microseconds since 0001-01-01.
const STARTED_MIN_US: u64 = 63_713_433_600_000_000;
const STARTED_MAX_US: u64 = 66_238_041_600_000_000;
/// 1970-01-01 as microseconds since 0001-01-01.
const UNIX_EPOCH_US: u64 = 62_135_596_800_000_000;
const MAX_SECONDS: f32 = 100_000_000.0;
const MAX_DAYS: u32 = 1_000_000;

const PERKS_FIRST: &[u8] = b"\x0c\x00\x00\x00BurningBlade";
const COSMETICS_FIRST: &[u8] = b"\x10\x00\x00\x00HalfMaskKamakura";
const MODES_FIRST: &[u8] = b"\x05\x00\x00\x00Story";
const NIL: &str = "Nil";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
    Lethal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum World {
    Tsushima,
    IkiIsland,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CharacterModel {
    /// `hero`: Jin as an adult.
    Adult,
    /// `young_hero`: the young Jin of the prologue and the Iki flashbacks.
    Young,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Character {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    /// Seconds the game credits to each difficulty. Always below the run
    /// playtime (time with no difficulty applied is not counted).
    pub difficulty_seconds: DifficultySeconds,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<World>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character_model: Option<CharacterModel>,
    /// The horse id as stored (every save seen has `white`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub horse: Option<String>,
    /// Build configuration string next to the difficulty (`ship`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub build_config: Option<String>,
    /// When this run started, player local time read as UTC, Unix ms.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1577836800000_i64, max = 4102444800000_i64))
    )]
    pub run_started_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000000)))]
    pub playtime_seconds: Option<u64>,
    /// In-game day, 1 on the first day.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000000)))]
    pub in_game_day: Option<u32>,
    /// In-game clock, minutes after midnight.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1439)))]
    pub time_of_day_minutes: Option<u32>,
    /// `u32` ids the game appends to a list as a run progresses (never
    /// shrinks); likely discovered places or journal entries.
    pub progress_ids: u32,
    /// The run is a New Game+ playthrough: the byte before the two
    /// back-to-back markers 36 bytes ahead of the record. Absent in prologue
    /// saves, which lack that block.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_game_plus: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DifficultySeconds {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000000)))]
    pub easy: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000000)))]
    pub normal: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000000)))]
    pub hard: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000000)))]
    pub lethal: u64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Legends {
    /// Per difficulty tier: distinct missions cleared and total clears.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub tiers: Vec<LegendsTier>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000000)))]
    pub essence: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000000)))]
    pub crystal: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000000)))]
    pub blessing: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 120)))]
    pub perks_unlocked: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 120)))]
    pub perks: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 481)))]
    pub cosmetics_owned: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 481)))]
    pub cosmetics: Option<u32>,
    /// Game ids of the unlocked perks, in the game's list order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 120)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[A-Za-z0-9_]{1,64}$")))
    )]
    pub unlocked_perks: Vec<String>,
    /// Owned cosmetics, in the game's list order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 481)))]
    pub owned_cosmetics: Vec<LegendsCosmetic>,
    /// Legends modes with the two bytes stored per mode (255 = never played).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 16)))]
    pub modes: Vec<LegendsMode>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LegendsTier {
    /// `bronze`, `silver`, `gold`, `nightmare`, `raid_izu`, `platinum`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(bronze|silver|gold|nightmare|raid_izu|platinum)$"))
    )]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub missions: u32,
    pub clears: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LegendsCosmetic {
    /// The game's cosmetic id (`Warrior01`, `HalfMaskKamakura`, ...).
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    pub id: String,
    /// The second byte of the row: 0 on the class defaults and some owned
    /// items, 1 on the rest (likely a "new" marker; not confirmed).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub flag: u8,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LegendsMode {
    /// `story`, `survival`, `raid_chapter1`..`3`, `teamfight`, `trials`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^(story|survival|raid_chapter1|raid_chapter2|raid_chapter3|teamfight|trials)$"
        ))
    )]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 254)))]
    pub first: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 254)))]
    pub second: Option<u8>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    /// Equipped item per slot (game ids; empty slots left out).
    #[cfg_attr(feature = "schemas", schemars(length(max = 25)))]
    pub loadout: Vec<Equipped>,
    /// Gear table rows that differ from the default row: upgraded, dyed,
    /// ammo chosen or flagged. Ids are the game's item ids.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub gear: Vec<Gear>,
    /// Rows in the gear table (336 on the final patch).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub gear_definitions: u32,
    /// Rows with an upgrade level above 0.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub upgraded_items: u32,
    /// Saved gear presets.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub presets: u32,
    /// Ownership of the 9 armour sets and the longbow that have an upgrade
    /// track in the world state. The gear table has no owned flag; other
    /// gear (charms, hats, masks, sword kits) is owned through world-state
    /// nodes this parser cannot name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 10)))]
    pub upgradeable_gear: Vec<GearOwnership>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipped {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub slot: String,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub item: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Gear {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    /// Upgrade level as stored (0 = base).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub level: u32,
    /// A dye or variant hash is set.
    pub dyed: bool,
    /// Ammo or sub-item chosen for this weapon.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub ammo: Option<String>,
    /// The two trailing bytes of the row when not zero; meaning not confirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<[u8; 2]>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Resources {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999999)))]
    pub supplies: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub flowers: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999999)))]
    pub hide: Option<u32>,
    /// New Game+ currency.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999999)))]
    pub ngp_flowers: Option<u32>,
    /// Legends Survival currency.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999999)))]
    pub survival_currency: Option<u32>,
    /// Crafting materials held (game ids, held ones only).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub materials: Vec<Material>,
    /// Ammo and tools unlocked, with their level and the four stored counts.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub ammo: Vec<Ammo>,
    /// The `(u64 hash, u32 count)` log after the consumables. Keys are the
    /// engine's name hash of world entities shared by every player; once it
    /// holds 2,048 entries each new key evicts an old one, so it is a recent
    /// history, not an inventory.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2048)))]
    pub item_log_entries: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000000000)))]
    pub item_log_total: u64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Material {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^Ingred.{0,250}$")))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 500)))]
    pub amount: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Ammo {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    /// First value: 0 while locked, then the upgrade level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 5)))]
    pub level: u32,
    /// The other four values (current and capacity pairs, as stored).
    #[cfg_attr(feature = "schemas", schemars(inner(range(max = 999))))]
    pub counts: [u32; 4],
}

/// One entry of the stat table behind trophy and achievement progress: 20
/// counters keyed by a hashed name. A stat can run one ahead of the matching
/// progression counter (the counter moves when the reward is granted).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AchievementStat {
    /// The stat's `u64` name hash as hex, bytes in file order.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[0-9a-f]{16}$")))]
    pub id: String,
    /// Stable meaning of the stat, for stats whose game name is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^(hot_springs|bamboo_strikes|inari_shrines|charmed_deer|charmed_cats|charmed_monkeys|haiku|lighthouses|pillars_of_honor|duels|bokken_duels|archery_challenges|animal_sanctuaries|memories|hut_builder|cosmetics|wind_cosmetic_shrines|assassinations)$"
        ))
    )]
    pub name: Option<String>,
    /// The game's own stat name, recovered from the hash (`chlg_sp_*`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^chlg_[a-z0-9_]{1,59}$"))
    )]
    pub key: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000000)))]
    pub value: u32,
}

/// The game's challenge stat names (`id` is their `name_hash`) and the stable
/// name the document uses. Found by hashing candidate names: the hash is a
/// 64-bit polynomial, so a match on all 64 bits is not a coincidence.
const KNOWN_STATS: [(&str, &str); 18] = [
    ("chlg_sp_complete_onsen", "hot_springs"),
    ("chlg_sp_chop_bamboo", "bamboo_strikes"),
    ("chlg_sp_honor_fox_shrines", "inari_shrines"),
    ("chlg_sp_charm_deer", "charmed_deer"),
    ("chlg_sp_charm_cats", "charmed_cats"),
    ("chlg_sp_charm_monkeys", "charmed_monkeys"),
    ("chlg_sp_complete_haikus", "haiku"),
    ("chlg_sp_complete_lighthouse", "lighthouses"),
    ("chlg_sp_complete_sword_kit_shrine", "pillars_of_honor"),
    ("chlg_sp_complete_duel", "duels"),
    ("chlg_sp_complete_bokken_duel", "bokken_duels"),
    ("chlg_sp_complete_archery_game", "archery_challenges"),
    ("chlg_sp_charm_all_animals", "animal_sanctuaries"),
    ("chlg_sp_complete_memories", "memories"),
    ("chlg_sp_hut_builder", "hut_builder"),
    ("chlg_sp_complete_cosmetics", "cosmetics"),
    (
        "chlg_sp_complete_wind_cosmetic_shrine",
        "wind_cosmetic_shrines",
    ),
    ("chlg_sp_assassinate_guilt", "assassinations"),
];

/// The named challenge stats as typed fields, so each carries the game's
/// own total as its bound. Tsushima + Iki Island counts unless noted.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Challenges {
    /// Hot springs bathed in (18 + 2).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub hot_springs: Option<u32>,
    /// Bamboo strikes completed (16 + 4).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub bamboo_strikes: Option<u32>,
    /// Inari shrines (fox dens) followed (49, all on Tsushima).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 49)))]
    pub inari_shrines: Option<u32>,
    /// Haiku composed (19 + 3).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 22)))]
    pub haiku: Option<u32>,
    /// Lighthouses rekindled (8 + 2).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub lighthouses: Option<u32>,
    /// Pillars of Honor (sword kit shrines) found: 23 + 3, some guides count
    /// 4 on Iki, so 27.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 27)))]
    pub pillars_of_honor: Option<u32>,
    /// `chlg_sp_complete_duel`. Stops at 5 in the corpus while the duel
    /// trophy asks for 25, so it counts a subset; bounded by those 25.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 25)))]
    pub duels: Option<u32>,
    /// Hidden Cove tournament bokken duels won (Iki, 4).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub bokken_duels: Option<u32>,
    /// Archery challenges completed (Iki, 8).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8)))]
    pub archery_challenges: Option<u32>,
    /// Animal sanctuaries completed (Iki, 9 = 3 deer + 3 cat + 3 monkey).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub animal_sanctuaries: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub charmed_deer: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub charmed_cats: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub charmed_monkeys: Option<u32>,
    /// Memories of Your Father completed (Iki, 5).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub memories: Option<u32>,
    /// `chlg_sp_hut_builder` (Iki only in the corpus; total not documented,
    /// sanity bound).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub hut_builder: Option<u32>,
    /// `chlg_sp_complete_cosmetics`: cosmetics collected (no documented
    /// total; sanity bound).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub cosmetics: Option<u32>,
    /// `chlg_sp_complete_wind_cosmetic_shrine` (0 in every save seen; sanity
    /// bound).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub wind_cosmetic_shrines: Option<u32>,
    /// `chlg_sp_assassinate_guilt`: grows through a run into the hundreds,
    /// so it counts assassinations (the name is the game's; the meaning is
    /// read from it). No cap exists; sanity bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub assassinations: Option<u32>,
}

impl Challenges {
    fn from_stats(stats: &[AchievementStat]) -> Option<Self> {
        let mut out = Challenges::default();
        let mut any = false;
        for stat in stats {
            let slot = match stat.name.as_deref() {
                Some("hot_springs") => &mut out.hot_springs,
                Some("bamboo_strikes") => &mut out.bamboo_strikes,
                Some("inari_shrines") => &mut out.inari_shrines,
                Some("haiku") => &mut out.haiku,
                Some("lighthouses") => &mut out.lighthouses,
                Some("pillars_of_honor") => &mut out.pillars_of_honor,
                Some("duels") => &mut out.duels,
                Some("bokken_duels") => &mut out.bokken_duels,
                Some("archery_challenges") => &mut out.archery_challenges,
                Some("animal_sanctuaries") => &mut out.animal_sanctuaries,
                Some("charmed_deer") => &mut out.charmed_deer,
                Some("charmed_cats") => &mut out.charmed_cats,
                Some("charmed_monkeys") => &mut out.charmed_monkeys,
                Some("memories") => &mut out.memories,
                Some("hut_builder") => &mut out.hut_builder,
                Some("cosmetics") => &mut out.cosmetics,
                Some("wind_cosmetic_shrines") => &mut out.wind_cosmetic_shrines,
                Some("assassinations") => &mut out.assassinations,
                _ => continue,
            };
            *slot = Some(stat.value);
            any = true;
        }
        any.then_some(out)
    }
}
const TAIL_RECORD: usize = 36;
const MAX_STATS: usize = 256;

pub struct Record {
    pub character: Character,
    pub achievement_stats: Vec<AchievementStat>,
    pub challenges: Option<Challenges>,
    pub legends: Option<Legends>,
    pub equipment: Option<Equipment>,
    pub resources: Option<Resources>,
    /// Every section after the record parsed and ended on the marker.
    pub complete: bool,
}

pub fn read(bytes: &[u8], from: usize) -> Option<Record> {
    let (character, legends_at) = find_map(bytes, from, 32, |at| read_character(bytes, at))?;
    let mut complete = true;
    let (tiers, currencies, after) = match read_tiers(bytes, legends_at) {
        Some(parsed) => parsed,
        None => {
            complete = false;
            (Vec::new(), Vec::new(), legends_at)
        }
    };
    let mut legends = Legends {
        tiers,
        essence: currency(&currencies, "Essence"),
        crystal: currency(&currencies, "Crystal"),
        blessing: currency(&currencies, "Blessing"),
        perks_unlocked: None,
        perks: None,
        cosmetics_owned: None,
        cosmetics: None,
        unlocked_perks: Vec::new(),
        owned_cosmetics: Vec::new(),
        modes: Vec::new(),
    };
    let after_perks = read_perks(bytes, after, &mut legends);
    let after_cosmetics = after_perks.and_then(|at| read_cosmetics(bytes, at, &mut legends));
    let tail = after_cosmetics.and_then(|at| read_gear(bytes, at, &mut legends));
    let (equipment, resources, stats_at) = match tail {
        Some((equipment, resources, at)) => (Some(equipment), Some(resources), Some(at)),
        None => {
            complete = false;
            (None, None, None)
        }
    };
    let achievement_stats = stats_at
        .and_then(|at| read_stats(bytes, at))
        .unwrap_or_default();
    Some(Record {
        character,
        challenges: Challenges::from_stats(&achievement_stats),
        achievement_stats,
        legends: Some(legends),
        equipment,
        resources,
        complete,
    })
}

/// Legends block of the profile file (`user.sav`): the tier list, currencies,
/// perks and cosmetics, found by their first entries.
pub fn read_profile_legends(bytes: &[u8], from: usize) -> Option<Legends> {
    let tiers_at = find(bytes, b"\x06\x00\x00\x00\x06\x00\x00\x00Bronze", from)?;
    let (tiers, currencies, after) = read_tiers(bytes, tiers_at)?;
    let mut legends = Legends {
        tiers,
        essence: currency(&currencies, "Essence"),
        crystal: currency(&currencies, "Crystal"),
        blessing: currency(&currencies, "Blessing"),
        perks_unlocked: None,
        perks: None,
        cosmetics_owned: None,
        cosmetics: None,
        unlocked_perks: Vec::new(),
        owned_cosmetics: Vec::new(),
        modes: Vec::new(),
    };
    if let Some(at) = read_perks(bytes, after, &mut legends) {
        read_cosmetics(bytes, at, &mut legends);
    }
    Some(legends)
}

/// Tries `parse` at every marker after `from` and keeps the first success.
fn find_map<T>(
    bytes: &[u8],
    from: usize,
    cap: usize,
    parse: impl Fn(usize) -> Option<T>,
) -> Option<T> {
    find_all(bytes, &MARKER, from, cap)
        .into_iter()
        .find_map(|hit| parse(hit + MARKER.len()))
}

fn read_character(bytes: &[u8], at: usize) -> Option<(Character, usize)> {
    let mut r = Reader::at(bytes, at);
    if r.u32()? != 0 {
        return None;
    }
    let difficulty_raw = text(&mut r)?;
    let difficulty = match difficulty_raw.as_str() {
        "Easy" => Some(Difficulty::Easy),
        "Medium" => Some(Difficulty::Normal),
        "Hard" => Some(Difficulty::Hard),
        "Nightmare" => Some(Difficulty::Lethal),
        _ => None,
    };
    let build = text(&mut r)?;
    if difficulty.is_none() && difficulty_raw.is_empty() {
        return None;
    }
    r.skip(AFTER_BUILD)?;
    let entries = count(&mut r, 8)?;
    if entries == 0 || entries > 8 {
        return None;
    }
    let mut seconds = DifficultySeconds::default();
    for _ in 0..entries {
        let name = string(&mut r)?;
        let value = r.f32()?;
        let value = if (0.0..MAX_SECONDS).contains(&value) {
            value as u64
        } else {
            0
        };
        match name {
            b"Easy" => seconds.easy = value,
            b"Medium" => seconds.normal = value,
            b"Hard" => seconds.hard = value,
            b"Nightmare" => seconds.lethal = value,
            _ => {}
        }
    }
    // A fresh save has all zeros; then only a known difficulty name proves
    // this marker opens the record.
    let all_zero =
        seconds.easy == 0 && seconds.normal == 0 && seconds.hard == 0 && seconds.lethal == 0;
    if all_zero && difficulty.is_none() {
        return None;
    }
    r.skip(5)?;
    let horse = text(&mut r)?;
    r.skip(AFTER_HORSE)?;
    let model = string(&mut r)?;
    let character_model = match trim_nul(model) {
        b"hero" => Some(CharacterModel::Adult),
        b"young_hero" => Some(CharacterModel::Young),
        _ => None,
    };
    r.skip(AFTER_CHARACTER)?;
    let world = match string(&mut r)? {
        b"tsu" => Some(World::Tsushima),
        b"iki" => Some(World::IkiIsland),
        _ => None,
    };
    r.skip(WORLD_TO_CLOCK)?;
    let started_us = r.u64()?;
    let playtime = r.f32()?;
    let time_of_day = r.f32()?;
    let days = r.u32()?;
    let clock_valid = (STARTED_MIN_US..STARTED_MAX_US).contains(&started_us)
        && (0.0..MAX_SECONDS).contains(&playtime)
        && (0.0..=1.0).contains(&time_of_day)
        && days < MAX_DAYS;
    r.skip(CLOCK_TO_IDS)?;
    let ids = count(&mut r, 4)?;
    r.skip(ids.checked_mul(4)?)?;
    r.skip(IDS_TO_LEGENDS)?;
    let character = Character {
        difficulty,
        difficulty_seconds: seconds,
        world,
        character_model,
        horse: (!horse.is_empty()).then(|| snake(&horse)),
        build_config: (!build.is_empty()).then(|| snake(&build)),
        run_started_at_ms: clock_valid
            .then(|| i64::try_from((started_us - UNIX_EPOCH_US) / 1000).ok())
            .flatten(),
        playtime_seconds: clock_valid.then_some(playtime as u64),
        in_game_day: clock_valid.then_some(days + 1),
        time_of_day_minutes: clock_valid.then(|| ((time_of_day * 1440.0) as u32).min(1439)),
        progress_ids: u32::try_from(ids).ok()?,
        new_game_plus: new_game_plus(bytes, at),
    };
    Some((character, r.pos()))
}

/// Distance from the record's marker back to the double marker.
const NG_PLUS_ANCHOR_BEFORE_RECORD: usize = 36;

/// A `u8` flag then two markers start 37 bytes before the record's marker.
/// The flag is 1 in New Game+ runs and 0 otherwise (gotmod research notes,
/// facts only); `at` is just after the record's own marker.
fn new_game_plus(bytes: &[u8], at: usize) -> Option<bool> {
    let anchor = at.checked_sub(MARKER.len() + NG_PLUS_ANCHOR_BEFORE_RECORD)?;
    let pair = bytes.get(anchor..anchor.checked_add(2 * MARKER.len())?)?;
    if pair.get(..4)? != MARKER || pair.get(4..)? != MARKER {
        return None;
    }
    match bytes.get(anchor.checked_sub(1)?)? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

type Tiers = (Vec<LegendsTier>, Vec<(String, u32)>, usize);

/// `u32 n` tiers of `name, u32 m, m x (u64 mission hash, u32 clears)`, then
/// `u32 n` currencies of `name, u32 amount`.
fn read_tiers(bytes: &[u8], at: usize) -> Option<Tiers> {
    let mut r = Reader::at(bytes, at);
    let n = count(&mut r, 8)?;
    if n > 32 {
        return None;
    }
    let mut tiers = Vec::with_capacity(n);
    for _ in 0..n {
        let name = text(&mut r)?;
        let missions = count(&mut r, 12)?;
        let mut clears: u32 = 0;
        for _ in 0..missions {
            r.u64()?;
            clears = clears.saturating_add(r.u32()?);
        }
        tiers.push(LegendsTier {
            id: snake(&name),
            missions: u32::try_from(missions).ok()?,
            clears,
        });
    }
    let n = count(&mut r, 8)?;
    if n > 32 {
        return None;
    }
    let mut currencies = Vec::with_capacity(n);
    for _ in 0..n {
        let name = text(&mut r)?;
        currencies.push((name, r.u32()?));
    }
    Some((tiers, currencies, r.pos()))
}

fn currency(list: &[(String, u32)], name: &str) -> Option<u32> {
    list.iter().find(|(id, _)| id == name).map(|(_, v)| *v)
}

/// The Legends perk list: `u32 n`, then `name, u8 unlocked`.
fn read_perks(bytes: &[u8], from: usize, legends: &mut Legends) -> Option<usize> {
    let hit = find(window(bytes, from), PERKS_FIRST, 0)?.checked_add(from)?;
    let mut r = Reader::at(bytes, hit.checked_sub(4)?);
    let n = count(&mut r, 5)?;
    let mut unlocked: u32 = 0;
    let mut names = Vec::new();
    for _ in 0..n {
        let name = string(&mut r)?;
        if r.u8()? != 0 {
            unlocked += 1;
            names.push(id_text(name));
        }
    }
    legends.perks = Some(u32::try_from(n).ok()?);
    legends.perks_unlocked = Some(unlocked);
    legends.unlocked_perks = names;
    Some(r.pos())
}

/// Legends cosmetics: `u32 n`, then `name, u8 owned, u8 second flag`. The
/// first name also appears in the cosmetic loadout before, so the list is the
/// hit preceded by a plausible count.
fn read_cosmetics(bytes: &[u8], from: usize, legends: &mut Legends) -> Option<usize> {
    let region = window(bytes, from);
    for hit in find_all(region, COSMETICS_FIRST, 0, 16) {
        let Some(start) = (hit + from).checked_sub(4) else {
            continue;
        };
        let n = u32_le(bytes, start)?;
        if !(16..=20_000).contains(&n) {
            continue;
        }
        let mut r = Reader::at(bytes, start);
        let Some(n) = count(&mut r, 6) else {
            continue;
        };
        let mut owned: u32 = 0;
        let mut list = Vec::new();
        let mut ok = true;
        for _ in 0..n {
            let Some(name) = string(&mut r) else {
                ok = false;
                break;
            };
            let (Some(a), Some(flag)) = (r.u8(), r.u8()) else {
                ok = false;
                break;
            };
            if a != 0 {
                owned += 1;
                list.push(LegendsCosmetic {
                    id: id_text(name),
                    flag,
                });
            }
        }
        if ok {
            legends.cosmetics = Some(u32::try_from(n).ok()?);
            legends.cosmetics_owned = Some(owned);
            legends.owned_cosmetics = list;
            return Some(r.pos());
        }
    }
    None
}

/// Legends modes, then the story loadout, gear table, presets, consumables
/// and the item log, all in sequence.
fn read_gear(
    bytes: &[u8],
    from: usize,
    legends: &mut Legends,
) -> Option<(Equipment, Resources, usize)> {
    let hit = find(window(bytes, from), MODES_FIRST, 0)?.checked_add(from)?;
    let mut r = Reader::at(bytes, hit.checked_sub(1)?);
    let modes = usize::from(r.u8()?);
    for _ in 0..modes {
        let id = text(&mut r)?;
        let first = r.u8()?;
        let second = r.u8()?;
        legends.modes.push(LegendsMode {
            id: snake(&id),
            first: (first != u8::MAX).then_some(first),
            second: (second != u8::MAX).then_some(second),
        });
    }
    r.skip(8)?;

    let slots = count(&mut r, 9)?;
    let mut loadout = Vec::with_capacity(slots);
    for _ in 0..slots {
        let slot = text(&mut r)?;
        let item = text(&mut r)?;
        r.u8()?;
        if item != NIL && !item.is_empty() {
            loadout.push(Equipped {
                slot: snake(&slot),
                item,
            });
        }
    }

    let rows = count(&mut r, 22)?;
    let mut gear = Vec::new();
    let mut upgraded: u32 = 0;
    for _ in 0..rows {
        let id = text(&mut r)?;
        let variant = r.u64()?;
        let level = r.u32()?;
        let ammo = text(&mut r)?;
        let flags = [r.u8()?, r.u8()?];
        upgraded += u32::from(level > 0);
        let dyed = variant != u64::MAX;
        let ammo = (ammo != NIL && !ammo.is_empty()).then_some(ammo);
        if level > 0 || dyed || ammo.is_some() || flags != [0, 0] {
            gear.push(Gear {
                id,
                level,
                dyed,
                ammo,
                flags: (flags != [0, 0]).then_some(flags),
            });
        }
    }

    let presets = count(&mut r, 4)?;
    for _ in 0..presets {
        for _ in 0..slots {
            string(&mut r)?;
            string(&mut r)?;
            r.u64()?;
        }
        let weapons = count(&mut r, 12)?;
        for _ in 0..weapons {
            string(&mut r)?;
            r.u64()?;
        }
    }

    let entries = count(&mut r, 24)?;
    let mut resources = Resources {
        supplies: None,
        flowers: None,
        hide: None,
        ngp_flowers: None,
        survival_currency: None,
        materials: Vec::new(),
        ammo: Vec::new(),
        item_log_entries: 0,
        item_log_total: 0,
    };
    for _ in 0..entries {
        let id = text(&mut r)?;
        let values = [r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?];
        let [first, amount, third, fourth, fifth] = values;
        let held = (first != 0).then_some(amount).or(Some(0));
        match id.as_str() {
            "Supplies" => resources.supplies = held,
            "Flowers" => resources.flowers = held,
            "Hide" => resources.hide = held,
            "NGPFlowers" => resources.ngp_flowers = held,
            "SurvivalCurrency" => resources.survival_currency = held,
            "TestItem" => {}
            _ if id.starts_with("Ingred") => {
                if first != 0 && amount > 0 {
                    resources.materials.push(Material { id, amount });
                }
            }
            _ => {
                if first != 0 {
                    resources.ammo.push(Ammo {
                        id,
                        level: first,
                        counts: [amount, third, fourth, fifth],
                    });
                }
            }
        }
    }
    r.u8()?;
    let log = count(&mut r, 12)?;
    let mut total: u64 = 0;
    for _ in 0..log {
        r.u64()?;
        total += u64::from(r.u32()?);
    }
    resources.item_log_entries = u32::try_from(log).ok()?;
    resources.item_log_total = total;
    if r.take(4)? != MARKER {
        return None;
    }

    let equipment = Equipment {
        loadout,
        gear,
        gear_definitions: u32::try_from(rows).ok()?,
        upgraded_items: upgraded,
        presets: u32::try_from(presets).ok()?,
        upgradeable_gear: Vec::new(),
    };
    Some((equipment, resources, r.pos()))
}

/// After the item log's marker: `u8 n` fixed 36-byte records (always default
/// in the corpus), `u32, u8`, then `u32 m` stats of `u64 name hash, u32, u8,
/// u8, u32 value, u8`. Prologue saves have no stat table.
fn read_stats(bytes: &[u8], at: usize) -> Option<Vec<AchievementStat>> {
    let mut r = Reader::at(bytes, at);
    let records = usize::from(r.u8()?);
    r.skip(records.checked_mul(TAIL_RECORD)?)?;
    r.u32()?;
    r.u8()?;
    let n = count(&mut r, 19)?;
    if n > MAX_STATS {
        return None;
    }
    let mut stats = Vec::with_capacity(n);
    for _ in 0..n {
        let hash = r.take(8)?;
        r.skip(4 + 2)?;
        let value = r.u32()?;
        r.u8()?;
        let id: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        let known = <[u8; 8]>::try_from(hash).ok().and_then(|raw| {
            let hash = u64::from_le_bytes(raw);
            KNOWN_STATS.iter().find(|(key, _)| name_hash(key) == hash)
        });
        stats.push(AchievementStat {
            id,
            name: known.map(|(_, name)| (*name).to_owned()),
            key: known.map(|(key, _)| (*key).to_owned()),
            value,
        });
    }
    Some(stats)
}

/// A list entry's name as text; bytes that are not UTF-8 are replaced so a
/// damaged name still shows up (and fails the schema's id pattern).
fn id_text(raw: &[u8]) -> String {
    String::from_utf8_lossy(trim_nul(raw)).into_owned()
}

fn window(bytes: &[u8], from: usize) -> &[u8] {
    let end = from.saturating_add(SEARCH_WINDOW).min(bytes.len());
    bytes.get(from..end).unwrap_or(&[])
}
