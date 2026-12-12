//! The Schedule I document: one entry per `SaveGame_N` folder.
//!
//! Money is in cents (the game keeps 32-bit floats of dollars). Game time is
//! in-game days and `HHMM` clock values; `playtimeSeconds` is real time.

use serde::Serialize;

/// Sanity cap on money totals in cents ($100 billion). The game clamps money
/// only at `float.MaxValue`; the Magnate achievement is at $10 million net
/// worth, so this sits four orders of magnitude above anything earned in play.
#[cfg(feature = "schemas")]
pub const MAX_MONEY_CENTS: i64 = 10_000_000_000_000;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub slots: Vec<Slot>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// `N` of `SaveGame_N`; the game has five slots (`SAVE_SLOT_COUNT`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 5)))]
    pub slot: u32,
    /// Copies of this slot folder in the snapshot. More than one when the
    /// snapshot holds several save roots (one per Steam account folder).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 16)))]
    pub copies: u32,
    /// 0 for the copy with the newest `Metadata.json`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub copy_index: u32,
    /// `SaveGame_N/Metadata.json`, or the first file read when it is missing.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000_i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    pub format: Format,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<GameInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<TimeInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub money: Option<Money>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank: Option<Rank>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub law: Option<Law>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cartel: Option<Cartel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sewer: Option<Sewer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub products: Option<Products>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sales: Option<Sales>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quests: Option<Quests>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub npcs: Option<Npcs>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub properties: Vec<Property>,
    pub property_summary: PropertySummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicles: Option<Vehicles>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deliveries: Option<Deliveries>,
    pub world: World,
    /// `Variables.json`: the save-wide counters and flags the game keeps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<GlobalStats>,
    /// Save-wide variables this parser does not name (older versions, mods).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub other_variables: Vec<Variable>,
    /// `Players/Player_0` (the host) first, then co-op players in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub players: Vec<Player>,
    /// Stock of the gas stations (`Shops.json`): item id and units left.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub shops: Vec<Shop>,
    /// Every item the player owns, summed by id, quality and packaging over
    /// players, property storage and stations, vehicles, world stashes and
    /// recruited dealers. Most product units first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub stock: Vec<StockEntry>,
    pub totals: Totals,
    pub integrity: Integrity,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Format {
    /// `current` (one `NPCs.json`, one file per property), `legacy` (one
    /// folder per NPC and business, before 0.4) or `mixed`.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["current", "legacy", "mixed"])))]
    pub layout: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub files_read: u32,
    /// JSON files whose `GameVersion` differs from `LastSaveVersion`: the game
    /// rewrites every file on save, so these were not written by it.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub stale_files: u32,
    /// Copies of the same file from another save root, not used.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub duplicate_files: u32,
    /// Files under `Modded/` (written by mods such as S1API).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub modded_files: u32,
    /// Files the game itself does not write (mod saves outside `Modded/`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub unknown_files: u32,
    /// Known files that did not parse as JSON.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub unreadable_files: u32,
    /// Distinct `GameVersion` values over the files read.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 32), inner(length(min = 1, max = 32)))
    )]
    pub game_versions: Vec<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    /// The organisation name the player typed at the start.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub organisation_name: String,
    /// World seed (`int`).
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub seed: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub console_enabled: Option<bool>,
    /// Random mix maps (0.4.5+ new-game option).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub randomized_mix_maps: Option<bool>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    /// `CreationDate`: local wall-clock time with no zone, as if UTC ms.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_704_067_200_000_i64, max = 7_258_118_400_000_i64))
    )]
    pub created_at_local_ms: Option<i64>,
    /// `LastPlayedDate`, same clock: the game's own save timestamp.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_704_067_200_000_i64, max = 7_258_118_400_000_i64))
    )]
    pub last_played_at_local_ms: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub creation_version: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub last_save_version: String,
    pub play_tutorial: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TimeInfo {
    /// `ElapsedDays`: days passed since the start (day 1 is 0).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub elapsed_days: i64,
    /// `ElapsedDays % 7`; day 1 is a Monday.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"])))]
    pub day_of_week: &'static str,
    /// `TimeOfDay`, a 24-hour `HHMM` clock (700 is 7:00 AM).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2359)))]
    pub time_of_day: i64,
    /// `Playtime`: real seconds spent in this save.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub playtime_seconds: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Money {
    /// Bank (online) balance.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub online_balance_cents: i64,
    /// Net worth at save time: online balance, owned property prices, and
    /// the value of items in storage, vehicles and inventories.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub networth_cents: i64,
    /// Every dollar earned from sales (0.2+).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub lifetime_earnings_cents: Option<i64>,
    /// Cash deposited at ATMs this week; the ATM refuses past $10,000.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub weekly_deposit_sum_cents: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
// Every rank below Kingpin has five tiers; only Kingpin keeps counting.
#[cfg_attr(feature = "schemas", schemars(extend(
    "if" = {"properties": {"rankIndex": {"type": "integer", "maximum": 9}}},
    "then" = {"properties": {"tier": {"type": "integer", "maximum": 5}}}
)))]
pub struct Rank {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["street_rat", "hoodlum", "peddler", "hustler", "bagman", "enforcer", "shot_caller", "block_boss", "underlord", "baron", "kingpin"])))]
    pub rank: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub rank_index: u32,
    /// Tier within the rank, 1 to 5; Kingpin goes on past 5. The bound is
    /// the tier a full `int` of total XP reaches.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 933_664)))]
    pub tier: i64,
    /// XP into the current tier (always below `xpForNextTier`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2299)))]
    pub xp: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub total_xp: i64,
    /// XP one tier of this rank costs: 200 at Street Rat up to 2,300 at Kingpin.
    #[cfg_attr(feature = "schemas", schemars(range(min = 200, max = 2300)))]
    pub xp_for_next_tier: i64,
    /// Total XP the rank, tier and tier XP add up to.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub expected_total_xp: i64,
    /// Regions unlocked by rank (`UnlockedRegions`, 0.4+).
    #[cfg_attr(feature = "schemas", schemars(length(max = 6), extend("uniqueItems" = true, "items" = {"enum": ["northtown", "westville", "downtown", "docks", "suburbia", "uptown"]})))]
    pub unlocked_regions: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Law {
    /// `InternalLawIntensity`, 0 to 1: how hard the police patrol.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub intensity: f64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Cartel {
    /// Benzies cartel standing (0.4+).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["unknown", "truced", "hostile", "defeated"])))]
    pub status: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub hours_since_status_change: Option<i64>,
    /// Cartel influence per region, 0 to 1 (1 is full control).
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub region_influence: Vec<RegionInfluence>,
    /// Regions with a cartel activity running now.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub active_regional_activities: u32,
    /// The product deal the cartel asked for, when one is open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_deal: Option<CartelDeal>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RegionInfluence {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["northtown", "westville", "downtown", "docks", "suburbia", "uptown"])))]
    pub region: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub influence: f64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CartelDeal {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub product_id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub quantity: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub payment_cents: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub due_day: i64,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["pending", "overdue"])))]
    pub status: &'static str,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Sewer {
    pub unlocked: bool,
    pub random_world_key_collected: bool,
    pub sewer_king_defeated: bool,
    /// Wild mushroom spots growing in the sewer now.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub active_mushroom_locations: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Products {
    /// Products the player has made or bought (`DiscoveredProducts`), with
    /// drug type and effects: from `created` for mixes, from the base-product
    /// table for the starting strains, meth, cocaine and shrooms.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub discovered: Vec<DiscoveredProduct>,
    /// Products listed for sale in the phone app.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 4096), inner(length(min = 1, max = 128)))
    )]
    pub listed: Vec<String>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 4096), inner(length(min = 1, max = 128)))
    )]
    pub favourited: Vec<String>,
    /// Mixes the player created and named.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub created: Vec<CreatedProduct>,
    pub created_counts: CreatedCounts,
    /// Distinct effects over every created product.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub distinct_effects: u32,
    /// Most effects on one created product (the game stops at 8).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8)))]
    pub max_effects: u32,
    /// The recipe book: base product + mixer = output.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub mix_recipes: Vec<MixRecipe>,
    /// Asking price per unit, $1 to $999 (`ProductManager.MAX_PRICE`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub prices: Vec<ProductPrice>,
    /// The mix on the mixing station's new-mix screen, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_mix: Option<ActiveMix>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredProduct {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    /// The player's name for a mix, the game's name for a base product.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["marijuana", "methamphetamine", "cocaine", "mdma", "shrooms", "heroin", "unknown"])))]
    pub drug_type: &'static str,
    /// `mix` (in `created`), `base` (a product the game starts with) or
    /// `unknown` (neither; mods).
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["base", "mix", "unknown"])))]
    pub origin: &'static str,
    /// Effect ids, lower case; empty when the product has none.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 8), inner(length(min = 1, max = 64)))
    )]
    pub effects: Vec<String>,
    /// False when the effects are not known (base shroom, mod products).
    pub effects_known: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CreatedProduct {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    /// The name the player gave the mix.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["marijuana", "methamphetamine", "cocaine", "mdma", "shrooms", "heroin", "unknown"])))]
    pub drug_type: &'static str,
    /// Effect ids, lower case (`sedating`, `euphoric`, ...), 1 to 8.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 8), inner(length(min = 1, max = 64)))
    )]
    pub effects: Vec<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CreatedCounts {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub weed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub meth: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub cocaine: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub shrooms: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16384)))]
    pub total: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MixRecipe {
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub product: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub mixer: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub output: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProductPrice {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 999)))]
    pub price: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ActiveMix {
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub product_id: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub ingredient_id: String,
    pub complete: bool,
}

/// Totals over `ContractReceipts`, the game's log of the last 500 deals.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Sales {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 500)))]
    pub receipts: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub by_party: Vec<PartySales>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub revenue_cents: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub units: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub largest_deal_cents: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub first_day: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub last_day: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub products_sold: Vec<ProductSold>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PartySales {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["player", "dealer", "cartel"])))]
    pub party: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 500)))]
    pub deals: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub units: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub revenue_cents: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProductSold {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub units: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 500)))]
    pub deals: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quests {
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub list: Vec<Quest>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub active: u32,
    /// Customer deals the player has accepted and not finished.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub contracts: Vec<Contract>,
    /// Open dead-drop pickups.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub deaddrop_quests: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quest {
    /// The title in snake case (`welcome_to_hyland_point`).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub title: String,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["inactive", "active", "completed", "failed", "expired", "cancelled"])))]
    pub state: &'static str,
    pub tracked: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub entries: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub entries_completed: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Contract {
    /// The customer's NPC id, when the version stores it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub customer: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["inactive", "active", "completed", "failed", "expired", "cancelled"])))]
    pub state: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub payment_cents: i64,
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub products: Vec<ContractProduct>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub accepted_day: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub expiry_day: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ContractProduct {
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["trash", "poor", "standard", "premium", "heavenly"])))]
    pub quality: &'static str,
    /// `Customer.MaxOrderQuantityPerProduct` is 1,000.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub quantity: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Npcs {
    /// Every NPC the save keeps, in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub list: Vec<Npc>,
    pub summary: NpcSummary,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Npc {
    /// The game's NPC id (`benji_coleman`).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    /// `npc`, `dealer`, `supplier`, or the data type for story NPCs.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relationship: Option<Relationship>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub customer: Option<Customer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dealer: Option<Dealer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supplier: Option<Supplier>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<Health>,
    /// Text messages in the phone conversation with this NPC.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub messages: Option<u32>,
    /// Cash the NPC carries (pickpocket loot).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub cash_cents: Option<i64>,
    /// Items the NPC carries (inventory slots; dealers keep product here).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub items: Vec<Item>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Relationship {
    /// `RelationDelta`, 0 (hostile) to 5 (loyal); new NPCs start at 2.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub delta: f64,
    pub unlocked: bool,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["recommendation", "direct_approach", "unknown"])))]
    pub unlock_type: &'static str,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Customer {
    /// Addiction, 0 to 1.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub dependence: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub completed_deals: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub offered_deals: i64,
    pub has_been_recommended: bool,
    pub contract_offered: bool,
    /// Liking per drug type (`EDrugType` order), -1 to 1.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16), inner(range(min = -1, max = 1))))]
    pub product_affinities: Vec<f64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Dealer {
    pub recruited: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub cash_cents: i64,
    /// `Dealer.MAX_CUSTOMERS` is 10 (8 before 0.4).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub customers: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub active_contracts: u32,
    pub has_been_recommended: bool,
    /// Items in the dealer's overflow storage (`OverflowItems`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub overflow: Vec<Item>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Supplier {
    /// Unpaid debt for fronted goods.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub debt_cents: i64,
    /// A dead drop is waiting to be ready.
    pub deaddrop_pending: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Health {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub health: f64,
    pub dead: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub days_since_death: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NpcSummary {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub total: u32,
    /// NPCs whose relationship is unlocked (known to the player).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub unlocked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub customers: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub customers_unlocked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub dealers_recruited: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub suppliers_unlocked: u32,
    /// Sum of `CompletedDeals` over every customer.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub customer_deals_completed: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub customer_deals_offered: i64,
    /// Mean `RelationDelta` over unlocked NPCs, 0 to 5.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub average_relationship: Option<f64>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub dead: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Property {
    /// `PropertyCode` (`motelroom`, `barn`, `tacoticklers`, ...).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub code: String,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["property", "business"])))]
    pub kind: &'static str,
    /// The code is one the base game ships.
    pub vanilla: bool,
    pub owned: bool,
    /// Objects the player placed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub object_count: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub objects: Vec<IdCount>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub employees: Vec<Employee>,
    /// Pots and beds with a plant or mushroom colony growing.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub growing: u32,
    /// Cash being laundered now (businesses).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub laundering: Vec<Laundering>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manor: Option<Manor>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub stored_cash_cents: i64,
    /// Product units in storage (baggie 1, jar 5, brick 20).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub stored_product_units: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub stored_items: i64,
    /// Every item set of every placed object that holds something: storage
    /// racks and shelves, and the inputs and outputs of stations.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub containers: Vec<Container>,
    /// Every pot, grow tent and mushroom bed, empty or planted.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub plants: Vec<Plant>,
    /// What the stations are making now.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub operations: Vec<Operation>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Container {
    /// Item id of the placed object (`largestoragerack`, `mixingstation`).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub object: String,
    /// Which item set of the object: `contents`, `input`, `output`,
    /// `product`, `mixer`, `ingredients`, `liquid`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub cash_cents: Option<i64>,
    /// Non-cash stacks with their slot index.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub items: Vec<Item>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Plant {
    /// Item id of the pot (`plasticpot`, `airpot`, `growtent`,
    /// `moisturepreservingpot`) or `mushroombed`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub container: String,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["pot", "mushroom_bed"])))]
    pub kind: &'static str,
    /// Seed (`ogkushseed`, `cocaseed`) or mushroom spawn (`shroomspawn`)
    /// growing now; missing when empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub seed: Option<String>,
    /// Growth, 0 to 100 (`GrowthProgress` is 0 to 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub growth_percent: Option<f64>,
    /// `PlantData.QualityLevel` or the colony's `Quality` (0 to 1 in play).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub quality_level: Option<f64>,
    /// `PlantData.YieldLevel` (0 to 1 in play).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub yield_level: Option<f64>,
    /// Buds on the plant, or mushrooms in the colony.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub buds: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub soil: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub soil_level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub soil_uses_left: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub water_level: Option<f64>,
    /// Additives applied (`fertilizer`, `speedgrow`, `pgr`).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 16), inner(length(min = 1, max = 128)))
    )]
    pub additives: Vec<String>,
    /// Seed or spawn a botanist is told to plant here.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub assigned_seed: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    /// Item id of the station (`laboven`, `mixingstation`, `dryingrack`).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub station: String,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["mixing", "oven", "chemistry", "cauldron", "drying"])))]
    pub kind: &'static str,
    /// Product going in (mixing) or coming out (oven, drying).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub product_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub ingredient_id: Option<String>,
    /// Chemistry station recipe (`1xliquidmeth`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub recipe_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub quantity: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["trash", "poor", "standard", "premium", "heavenly"])))]
    pub quality: Option<&'static str>,
    /// In-game minutes since the operation started.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub elapsed_minutes: Option<i64>,
    /// In-game minutes left (cauldron).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub remaining_minutes: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IdCount {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub count: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Employee {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["botanist", "handler", "chemist", "cleaner", "other"])))]
    pub kind: &'static str,
    pub paid_today: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Laundering {
    /// Taco Ticklers, the biggest base-game business, takes $8,000 a day.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub amount_cents: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub minutes_since_started: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Manor {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["original", "destroyed", "rebuilt", "unknown"])))]
    pub state: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub days_since_state_change: i64,
    pub tunnel_dug: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PropertySummary {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub owned_properties: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub owned_businesses: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub employees: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub objects: u32,
    /// Cash being laundered over every business.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub laundering_cents: i64,
    /// Pots and beds growing, by seed or spawn id.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub growing_by_seed: Vec<IdCount>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Vehicles {
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub list: Vec<Vehicle>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Vehicle {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub code: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub color: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub stored_items: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub cash_cents: Option<i64>,
    /// The trunk's stacks with their slot index.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub items: Vec<Item>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Deliveries {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub active: u32,
    /// Past deliveries the phone app lists.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1024)))]
    pub history: u32,
    /// Stores ordered from, with order counts, over active and past orders.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub stores: Vec<IdCount>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// Spray-paint surfaces with a drawing (0.4+).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub graffiti_surfaces: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub graffiti_finished: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub cartel_graffiti: Option<u32>,
    /// Loose trash items in the world; the game keeps and saves at most
    /// 2000 (`TrashManager.TRASH_ITEM_LIMIT`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2000)))]
    pub trash_items: Option<u32>,
    /// Trash generators (bins that spawn trash) with saved state.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub trash_generators: Option<u32>,
    /// World objects with saved state (ATMs, vending machines).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub world_objects: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub world_objects_broken: Option<u32>,
    /// World stashes (dead drops and the like) with saved contents.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub storage_entities: Option<u32>,
    /// World stashes (dead drops and the like) that hold something.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub storage: Vec<WorldStash>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WorldStash {
    /// Position of the stash in `WorldStorageEntities.json` (or file order
    /// in the old folder layout).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub index: u32,
    /// In-game day of the last change to the contents.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub last_change_day: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub cash_cents: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub items: Vec<Item>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shop {
    /// `ShopCode` (`gas_mart_west`, `gas_mart_central`).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub code: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub stock: Vec<IdCount>,
}

/// One line of the save-wide stock.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StockEntry {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["trash", "poor", "standard", "premium", "heavenly"])))]
    pub quality: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub packaging: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub quantity: i64,
    /// Product units (quantity times package size); products only.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub units: Option<i64>,
    /// Stacks (slots) holding it.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1_000_000)))]
    pub stacks: u32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GlobalStats {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub completed_contracts: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub harvested_plants: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub packaged_products: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub sown_seeds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub watered_pots: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub successful_samples: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub sample_rejections: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub deaddrops_ordered: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub shirley_deaddrop_orders: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub listed_products: Option<i64>,
    /// Deals completed by Benji, the first dealer.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub benji_completed_deals: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub contained_trash_items: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub trash_containers_bagged: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub mixing_operations_started: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub mixing_operations_completed: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub mixing_operations_collected: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub chemical_operations_started: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub chemical_operations_completed: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub oven_cooks_completed: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub laundering_operations_started: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub laundering_operations_completed: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub lifetime_employees_recruited: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub spray_paints_purchased: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub inoculated_grain_bags: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub applied_shroom_spawn: Option<i64>,
    /// Best score in the arcade cabinet minigame.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000_000)))]
    pub run_game_high_score: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub days_since_tutorial_completed: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub hours_since_loan_sharks_arrived: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub hours_since_cartel_handover: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648_i64, max = 2_147_483_647)))]
    pub hours_until_cartel_contract_due: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub mins_since_first_plants_done: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loan_sharks_arrived: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub second_unique_product_discovered: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ray_intro_sent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warehouse_unlocked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clipboard_acquired: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature_system_enabled: Option<bool>,
    /// Lifetime purchases of key items (`<item>_acquired`), by item id.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub acquired: Vec<IdCount>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Variable {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub value: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Player {
    /// `Player_0`, the player who hosts the save.
    pub host: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intro_completed: Option<bool>,
    /// Cash in the inventory's cash slot (`CashInstance.MAX_BALANCE` is $1e9).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 100_000_000_000_i64))
    )]
    pub cash_cents: Option<i64>,
    /// Non-empty, non-cash inventory slots with their slot index.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub inventory: Vec<Item>,
    /// Worn clothing.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub clothing: Vec<Clothing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<PlayerStats>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub other_variables: Vec<Variable>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Slot index in its item set (empty slots are left out).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1023)))]
    pub slot: u32,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    /// Product name: the player's name for their mixes, the game's name for
    /// base products.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub quantity: i64,
    /// Product, ingredient and seed quality.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["trash", "poor", "standard", "premium", "heavenly"])))]
    pub quality: Option<&'static str>,
    /// Product packaging (`baggie`, `jar`, `brick`; mods add more).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub packaging: Option<String>,
    /// Product units: quantity times the package size (baggie 1, jar 5,
    /// brick 20; unpackaged 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_000_000)))]
    pub units: Option<i64>,
    /// `IntegerItemData.Value`: rounds loaded in a gun or magazine.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub value: Option<i64>,
    /// Water in a watering can (`CurrentFillAmount`; the can holds 15).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub fill: Option<f64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Clothing {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub id: String,
    /// `EClothingColor` (0 white to 26 hot pink).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 26)))]
    pub color: Option<i64>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayerStats {
    /// Nights slept.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub sleep_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub trash_recycled: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub inventory_weed_count: Option<i64>,
    /// Tutorial, hint and greeting flags that are set, by stable id.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64), extend("uniqueItems" = true, "items" = {"enum": ["dan_greeting_done", "body_search_tutorial_done", "baseball_bat_picked_up", "pickup_tutorial_done", "input_hints_tutorial_done", "mixing_hints_shown", "pickpocket_tutorial_done", "item_amount_selection_tutorial_done", "packaging_station_mk2_tutorial_done", "stan_greeted", "oscar_greeted", "fixer_greeted", "ray_greeted", "jeremy_greeted", "marco_greeted", "pawn_shop_angered_today", "mushroom_temperature_hint_shown", "ac_toggle_hint_shown", "has_trimmers", "has_watering_can", "has_grow_tent"]})))]
    pub flags: Vec<&'static str>,
}

/// Cash and product over the whole save.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    /// Cash slots of every player.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub cash_on_hand_cents: i64,
    /// Cash in property storage, vehicles and world stashes.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub stored_cash_cents: i64,
    /// Cash held by recruited dealers.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_MONEY_CENTS)))]
    pub dealer_cash_cents: i64,
    /// Product units anywhere: players, storage, vehicles, dealers, stashes.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub product_units: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// Every file carries the save's `LastSaveVersion`.
    pub files_consistent: bool,
    /// `TotalXP` equals the XP of every finished tier plus `XP`, and `XP`
    /// is below the tier cost; the game keeps both in step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xp_consistent: Option<bool>,
    /// `WeeklyDepositSum` is within the ATM's $10,000 a week.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekly_deposit_within_limit: Option<bool>,
    /// Net worth is at least the online balance (it adds to it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub networth_covers_online_balance: Option<bool>,
}
