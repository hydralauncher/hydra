//! The document types: one `Save` per farm, plus emulator achievements.

use serde::Serialize;

pub use super::emulator::EmulatorAchievements;
pub use super::farmer::Player;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Every farm in the snapshot (one per `Saves/<Farmer>_<gameId>` folder).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub saves: Vec<Save>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emulator_achievements: Option<EmulatorAchievements>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Save {
    /// Relative path of the file read.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// `save`: the full save. `previous_day`: the folder lacked it, so the
    /// `_old` copy was read. `quicksave`: the Quick Save mod's mid-day copy.
    /// `save_game_info`: only the load-menu copy of the host was there.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["save", "previous_day", "quicksave", "save_game_info"])))]
    pub source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// The game's own save time (host `saveTime`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_340_323_200_000i64, max = 8_640_000_000_000_000i64))
    )]
    pub saved_at_ms: Option<i64>,
    /// `gameVersion` (1.4 and newer).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub game_version: Option<String>,
    pub format: Format,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub farm: Option<Farm>,
    /// The host first, then every farmhand (1.6 `farmhands`, older cabins).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub players: Vec<Player>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<World>,
    /// Chests, fridges, auto-grabbers and the shipping bin, with contents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storage: Option<super::storage::Storage>,
    /// Crops, trees, fish ponds and machines.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub production: Option<super::production::Production>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub perfection: Option<Perfection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grandpa: Option<Grandpa>,
    /// The previous day's save (`<Farmer>_<gameId>_old`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup: Option<Backup>,
    pub checks: SaveChecks,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Format {
    /// Save layout: `1.6`, `1.5`, `1.4`, `1.3` or `pre_1.3`.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["1.6", "1.5", "1.4", "1.3", "pre_1.3"])))]
    pub era: &'static str,
    pub file_bytes: u64,
    pub element_count: u32,
    pub has_save_game_info: bool,
    /// `SaveGameInfo` agrees with the host in the full save (name, money,
    /// earnings, playtime, farm name).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_game_info_matches: Option<bool>,
    /// Location classes (`xsi:type`) the base game does not have: a sign of mods.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub unknown_location_types: Vec<String>,
}

/// An in-game date. A year has 4 seasons of 28 days.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameDate {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub year: u32,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["spring", "summer", "fall", "winter"])))]
    pub season: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 28)))]
    pub day: u32,
    /// Days since spring 1 of year 1, counting that day as 1.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub total_days: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Farm {
    /// The farm name the player typed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub name: Option<String>,
    /// `whichFarm`: 0 standard .. 6 beach, 7 a custom map such as Meadowlands.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub type_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["standard", "riverland", "forest", "hill_top", "wilderness", "four_corners", "beach", "custom"])))]
    pub farm_type: Option<&'static str>,
    /// `whichModFarm` id for custom farm maps (Meadowlands is `MeadowlandsFarm`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub mod_farm: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<GameDate>,
    /// Host stat `daysPlayed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days_played: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 1)))]
    pub daily_luck: Option<f64>,
    pub weather: Weather,
    /// Candles lit on grandpa's shrine (`grandpaScore`), 0 before the evaluation.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub grandpa_candles: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub farm_cave_ready: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub hay: Option<i64>,
    /// Buildings by type on every location (farm and island).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub buildings: Vec<BuildingCount>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub building_total: u32,
    /// Obelisks built (Earth, Water, Desert, Island).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4), extend("uniqueItems" = true), extend("items" = {"enum": ["Earth Obelisk", "Water Obelisk", "Desert Obelisk", "Island Obelisk"]})))]
    pub obelisks: Vec<&'static str>,
    pub gold_clock: bool,
    /// Farm animals by type.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub animals: Vec<AnimalGroup>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub animal_total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub pets: Vec<Pet>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 256)))]
    pub horses: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub children: Vec<Child>,
    /// `constructedBuildings`: building types ever finished.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub constructed_buildings: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Weather {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raining: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snowing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lightning: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debris: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub green_rain: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub tomorrow: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BuildingCount {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub building_type: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100_000)))]
    pub count: u32,
    /// Still being built or upgraded.
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub under_construction: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AnimalGroup {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub animal_type: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100_000)))]
    pub count: u32,
    /// `friendshipTowardFarmer`, 0 to 1000 (5 hearts).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub average_friendship: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub max_hearts: u32,
    /// Animals that ate a Golden Animal Cracker.
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub golden_crackers: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub average_happiness: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Pet {
    /// `Cat`, `Dog`, or a mod pet type.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub breed: Option<String>,
    /// `friendshipTowardFarmer`, 0 to 1000.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub friendship: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub times_pet: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Child {
    /// The name the player typed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub name: Option<String>,
    /// 0 newborn, 1 baby, 2 crawler, 3 toddler.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub age: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub days_old: Option<i64>,
    /// Index of the parent in `players`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub parent: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    pub community_center: CommunityCenter,
    pub museum: Museum,
    pub walnuts: Walnuts,
    pub island: Island,
    pub special_orders: SpecialOrders,
    pub mines: WorldMines,
    pub raccoons: Raccoons,
    /// `perfectionWaivers` bought from Fizz, 1 % each.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub perfection_waivers: Option<i64>,
    /// `farmPerfect`: the perfection statue event has run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub farm_perfect: Option<bool>,
    /// `lostBooksFound`, of 21.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 21)))]
    pub lost_books_found: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub mini_shipping_bins_obtained: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub treasure_totems_used: Option<i64>,
    /// Trash cans searched today (`checkedGarbage`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub garbage_checked_today: u32,
    /// `worldStateIDs`: world changes such as repaired stumps.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub world_state_ids: Vec<String>,
    /// `broadcastedMail`: farm-wide mail flags.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub broadcasted_mail: Vec<String>,
    /// Junimo Kart high scores (names left out).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub junimo_kart_scores: Vec<i64>,
    /// Minecart high score kept by saves before 1.3.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minecart_high_score: Option<i64>,
    /// `highestPlayerLimit`: farmhand cabins the host allowed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 2_147_483_647)))]
    pub highest_player_limit: Option<i64>,
    /// `useSeparateWallets` on the host.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub separate_wallets: Option<bool>,
    /// Friendships between farmers, by player index.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub farmer_friendships: Vec<FarmerFriendship>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub sam_band_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub elliott_book_name: Option<String>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CommunityCenter {
    /// `community_center`, `joja`, `mixed` (rooms first, then Joja) or `none`.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["community_center", "joja", "mixed", "none"])))]
    pub route: &'static str,
    pub joja_member: bool,
    /// The six rooms in game order with how each was finished.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub rooms: Vec<CcRoom>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 6)))]
    pub rooms_completed: u32,
    /// Every bundle of `bundleData` with its donated slots.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub bundles: Vec<Bundle>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 256)))]
    pub bundles_completed: u32,
    /// Re-opening ceremony seen (event 191393) / Joja warehouse ceremony (502261).
    pub ceremony_seen: bool,
    pub joja_ceremony_seen: bool,
    /// Movie theater built (mail `ccMovieTheater` / `ccMovieTheaterJoja`).
    pub movie_theater: bool,
    /// `numberOfStarsOnPlaque`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub stars_on_plaque: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CcRoom {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["pantry", "crafts_room", "fish_tank", "boiler_room", "vault", "bulletin_board"])))]
    pub id: &'static str,
    /// Restored: `areasComplete[i]` or the room's `cc*` mail flag. Joja
    /// purchases set these too.
    pub complete: bool,
    /// Bought through the Joja Community Development form (`joja*` flag).
    pub joja: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bundle {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub id: i64,
    /// Room and bundle name from `bundleData` (1.5 and newer only).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub room: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub name: Option<String>,
    /// Item slots marked donated. The game marks every slot once the bundle
    /// is complete, so this can exceed `slotsRequired`.
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub slots_filled: u32,
    /// Items the bundle needs (field 4 of `bundleData`, else every item).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub slots_required: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub complete: Option<bool>,
    /// Every item slot (field 2 of `bundleData`) and whether it is marked
    /// donated (1.5 and newer only).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub items: Vec<BundleItem>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BundleItem {
    #[cfg_attr(feature = "schemas", schemars(range(max = 63)))]
    pub slot: u32,
    /// Object id; `-1` is gold (the Vault bundles).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    /// English name; `Gold` for `-1`, absent for ids added by mods.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub name: Option<&'static str>,
    /// Count asked for (gold amount for `-1`).
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub quantity: i64,
    /// Lowest quality accepted: 0 any, 1 silver, 2 gold, 4 iridium.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 4)))]
    pub quality: i64,
    pub donated: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Museum {
    /// Items on display (`museumPieces`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 4096)))]
    pub donated: u32,
    /// Items on display in file order, with the display tile.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub items: Vec<MuseumPiece>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MuseumPiece {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    /// English name; absent for ids added by mods.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<super::storage::Tile>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Walnuts {
    /// `goldenWalnutsFound`, 0 to 130.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 130)))]
    pub found: Option<i64>,
    /// `goldenWalnuts` in hand, 0 to 130.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 130)))]
    pub in_hand: Option<i64>,
    /// `collectedNutTracker`: one-time walnut sources taken.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub collected: Vec<String>,
    /// `limitedNutDrops`: walnuts from repeatable sources so far.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub limited_drops: Vec<super::farmer::NameCount>,
    /// `foundBuriedNuts`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub buried_found: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub golden_coconut_cracked: Option<bool>,
    /// `activatedGoldenParrot`: the parrot that hands out every walnut left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub golden_parrot_activated: Option<bool>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Island {
    /// Walnut upgrades bought (host mail flags).
    #[cfg_attr(feature = "schemas", schemars(length(max = 11), extend("uniqueItems" = true), extend("items" = {"enum": ["first_parrot", "turtle", "farmhouse", "resort", "trader", "dig_site_bridge", "parrot_express", "mailbox", "farm_obelisk", "volcano_bridge", "volcano_exit"]})))]
    pub upgrades: Vec<&'static str>,
    /// Walnuts spent on those upgrades.
    #[cfg_attr(feature = "schemas", schemars(range(max = 116)))]
    pub walnuts_spent: u32,
    /// Field office collections donated (`piecesDonated`), of 11.
    #[cfg_attr(feature = "schemas", schemars(range(max = 11)))]
    pub field_office_pieces: u32,
    /// Gourmand frog requests fulfilled, 0 to 3.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub gourmand_requests: Option<i64>,
    /// One-time island puzzles and repairs (`true` fields of the island locations).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub flags: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SpecialOrders {
    /// `completedSpecialOrders`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub completed: Vec<String>,
    /// Town orders done of the 18.
    #[cfg_attr(feature = "schemas", schemars(range(max = 18)))]
    pub town_completed: u32,
    /// Qi's walnut room orders done of the 10.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub qi_completed: u32,
    /// Orders in progress.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub active: Vec<ActiveOrder>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ActiveOrder {
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub order_type: Option<String>,
    /// `dueDate` in total days.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_day: Option<i64>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WorldMines {
    /// `mine_lowestLevelReached`, farm-wide deepest floor.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub lowest_level_reached: Option<i64>,
    /// Deepest floor during the current special order, -1 outside one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 2_147_483_647)))]
    pub lowest_level_reached_for_order: Option<i64>,
    /// Shrine of Challenge (`minesDifficulty`) and Skull Cavern Invasion
    /// (`skullCavesDifficulty`) levels.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub mines_difficulty: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub skull_caves_difficulty: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mine_shrine_activated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skull_shrine_activated: Option<bool>,
    /// Mine floors with a lasting change (`mine_permanentMineChanges`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 100_000)))]
    pub floors_changed: u32,
    /// The `MineInfo` counters of those floors summed, as written
    /// (`chestsLeft`, `coalCartsLeft`, `elevator`, `platformContainersLeft`).
    pub chests_left_total: i64,
    pub coal_carts_left_total: i64,
    pub elevator_total: i64,
    pub platform_containers_left_total: i64,
    /// Each changed floor in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub floors: Vec<MineFloor>,
}

/// One `mine_permanentMineChanges` entry (`MineInfo`).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MineFloor {
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub floor: i64,
    /// Treasure chests not yet opened.
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub chests_left: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub coal_carts_left: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub elevator: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub platform_containers_left: i64,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Raccoons {
    /// `timesFedRaccoons`: raccoon bundles finished.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub times_fed: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub last_bundle_day: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stump_fixed: Option<bool>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FarmerFriendship {
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub a: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub b: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3749)))]
    pub points: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["friendly", "dating", "engaged", "married", "divorced", "roommate"])))]
    pub status: Option<&'static str>,
}

/// `Utility.percentGameComplete` rebuilt from the save: each part in
/// percentage points, the best farmer counting for per-farmer goals.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Perfection {
    /// 0 to 100, waivers included and capped at 100.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub percent: f64,
    /// Without waivers, 0 to 100.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub earned_percent: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub shipped: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub obelisks: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub gold_clock: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub monster_slayer: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 11)))]
    pub great_friends: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub farmer_level: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub stardrops: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub cooking: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub crafting: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub fish: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub walnuts: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub waivers: f64,
}

/// Grandpa's evaluation (`Utility.getGrandpaScore`) for the host, 0 to 21
/// points, and the candles it would light.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Grandpa {
    #[cfg_attr(feature = "schemas", schemars(range(max = 21)))]
    pub score: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4)))]
    pub candles: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<GameDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days_played: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub money: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_money_earned: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 4_294_967)))]
    pub play_time_seconds: Option<u64>,
}

/// Consistency checks a hand-edited save tends to break.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SaveChecks {
    /// The farm date equals the host's `daysPlayed` (spring 1, year 1 is day 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_matches_days_played: Option<bool>,
    /// The `_old` copy is not ahead of the save.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_is_older: Option<bool>,
    /// The folder name ends in the save's `uniqueIDForThisGame`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_matches_game_id: Option<bool>,
    /// Golden walnuts in hand do not exceed walnuts found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub walnuts_in_hand_fit_found: Option<bool>,
    /// Host `money <= totalMoneyEarned + 500` (the starting gold). Quest and
    /// mail rewards are not earnings, so a small excess is possible; saves
    /// before 1.4 often fail it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub money_within_earnings: Option<bool>,
    /// Host play time is at least 10 seconds per day played.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub play_time_fits_days: Option<bool>,
}
