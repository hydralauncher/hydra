//! `Worlds/<name>.wld`, version 2 layout (release 88+): a format header with a table of
//! section offsets, then the world header, tiles, chests, signs, NPCs, tile entities, pressure
//! plates, town rooms, bestiary and Journey powers, then a footer that repeats the name and id.
//! Tiles are walked once for counts (`tiles.rs`). Field order and version gates follow
//! `WorldFile.cs` of the decompiled 1.4.5.8 game and TEdit's `World.FileV2.cs`.

use serde::Serialize;

use crate::bytes::Reader;

use super::names;
use super::net::{self, FILE_TYPE_WORLD};
use super::tables::{
    banner_item, coin_value, game_version, invasion_name, logic_sensor_name, npc_name, ore_name,
    tile_entity_name,
};
use super::tiles::{self, TileStats};
use super::{Item, MAX_TEXT, Named};

/// Newest release whose world layout is known.
const KNOWN_RELEASE: u32 = 329;
const MAX_SECTIONS: usize = 32;
const MAX_CHESTS: usize = 8000;
const MAX_CHEST_ITEMS: usize = 200;
const MAX_LIST: usize = 100_000;
/// `ItemID.Count` in 1.4.5/1.4.6: ids 1 to 6195.
const ITEM_COUNT: usize = 6196;
/// Frame-important flags cover every `TileID`; 754 in 1.4.5.
const MAX_TILE_TYPES: usize = 4096;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 88, max = 1000)))]
    pub release: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^1\.[0-9.]{1,12}$")))]
    pub game_version: Option<&'static str>,
    /// `FileMetadata` revision: how many times the game saved this world.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<u32>,
    pub favorite: bool,
    /// Saved by tModLoader (its own folder); progress may come from mods.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tmodloader: bool,
    /// The world name the player typed.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: String,
    /// Seed text, including secret seed codes.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub seed: String,
    /// World generator version, `major.minor.patch.build`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[0-9]{1,5}(\.[0-9]{1,5}){3}$"))
    )]
    pub generator_version: Option<String>,
    /// Game version recorded by the world-generation manifest (1.4.5+).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub generated_with: Option<String>,
    pub world_id: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_300_000_000_000i64, max = 8_640_000_000_000_000i64))
    )]
    pub created_at_ms: Option<i64>,
    /// The game's own last save time (1.4.5+).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_300_000_000_000i64, max = 8_640_000_000_000_000i64))
    )]
    pub last_played_at_ms: Option<i64>,
    pub size: Size,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["classic", "expert", "master", "journey"])))]
    pub game_mode: &'static str,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["corruption", "crimson"])))]
    pub evil: &'static str,
    pub hardmode: bool,
    pub secret_seeds: SecretSeeds,
    pub bosses: Bosses,
    /// Main progression bosses beaten, out of 17 (Wall of Flesh counted by hardmode).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 17)))]
    pub bosses_defeated: u32,
    pub events: Events,
    pub npcs_rescued: Rescued,
    pub town: TownUnlocks,
    pub generation: Generation,
    pub state: State,
    pub angler: Angler,
    pub kill_tally: KillTally,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tiles: Option<TileStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chests: Option<Chests>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32_000)))]
    pub signs: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub npcs: Option<Npcs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile_entities: Option<TileEntities>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub pressure_plates: Option<u32>,
    /// Town NPC id per claimed room.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub rooms: Option<Vec<Named>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bestiary: Option<Bestiary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creative_powers: Option<CreativePowers>,
    pub integrity: WorldIntegrity,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Size {
    /// The game's tile arrays hold at most 8400 x 2400.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8400)))]
    pub width: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 2400)))]
    pub height: i32,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["small", "medium", "large", "custom"])))]
    pub preset: &'static str,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SecretSeeds {
    pub drunk_world: bool,
    pub for_the_worthy: bool,
    pub celebrationmk10: bool,
    pub the_constant: bool,
    pub not_the_bees: bool,
    pub dont_dig_up: bool,
    pub no_traps: bool,
    pub zenith: bool,
    pub skyblock: bool,
    pub vampire: bool,
    pub infected: bool,
    pub team_spawns: bool,
    pub dual_dungeons: bool,
    pub more_lightning: bool,
    pub no_lightning: bool,
    pub no_spiders: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bosses {
    pub king_slime: bool,
    pub eye_of_cthulhu: bool,
    /// Eater of Worlds or Brain of Cthulhu.
    pub evil_boss: bool,
    pub queen_bee: bool,
    pub skeletron: bool,
    pub deerclops: bool,
    pub wall_of_flesh: bool,
    pub queen_slime: bool,
    pub the_destroyer: bool,
    pub the_twins: bool,
    pub skeletron_prime: bool,
    pub any_mechanical_boss: bool,
    pub plantera: bool,
    pub golem: bool,
    pub duke_fishron: bool,
    pub empress_of_light: bool,
    pub lunatic_cultist: bool,
    pub moon_lord: bool,
    pub mourning_wood: bool,
    pub pumpking: bool,
    pub everscream: bool,
    pub santa_nk1: bool,
    pub ice_queen: bool,
    pub solar_pillar: bool,
    pub vortex_pillar: bool,
    pub nebula_pillar: bool,
    pub stardust_pillar: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Events {
    pub goblin_army: bool,
    pub frost_legion: bool,
    pub pirate_invasion: bool,
    pub martian_madness: bool,
    /// The Clown (Blood Moon) was killed.
    pub clown: bool,
    pub old_ones_army_tier1: bool,
    pub old_ones_army_tier2: bool,
    pub old_ones_army_tier3: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Rescued {
    pub goblin_tinkerer: bool,
    pub wizard: bool,
    pub mechanic: bool,
    pub angler: bool,
    pub stylist: bool,
    pub tax_collector: bool,
    pub golfer: bool,
    pub tavernkeep: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TownUnlocks {
    pub bought_cat: bool,
    pub bought_dog: bool,
    pub bought_bunny: bool,
    /// Town NPCs that moved in once and may now respawn without their usual condition.
    pub merchant: bool,
    pub demolitionist: bool,
    pub party_girl: bool,
    pub dye_trader: bool,
    pub truffle: bool,
    pub arms_dealer: bool,
    pub nurse: bool,
    pub princess: bool,
    pub slime_blue: bool,
    pub slime_green: bool,
    pub slime_old: bool,
    pub slime_purple: bool,
    pub slime_rainbow: bool,
    pub slime_red: bool,
    pub slime_yellow: bool,
    pub slime_copper: bool,
    /// Advanced Combat Techniques (world-wide permanent upgrades).
    pub combat_book: bool,
    pub combat_book_volume_two: bool,
    pub peddlers_satchel: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Generation {
    pub shadow_orb_smashed: bool,
    /// Orbs/hearts smashed toward the next event, 0 to 2 (the third resets it).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub shadow_orb_count: u8,
    pub spawn_meteor: bool,
    /// Demon/Crimson altars smashed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub altars_smashed: i32,
    pub ores: Ores,
    /// Moon texture: the game rolls 0 to 8; tModLoader mods add more.
    pub moon_type: u8,
    /// Spawn and dungeon entrance, in tiles.
    pub spawn: Point,
    pub dungeon: Point,
    /// Surface and cavern layer depth, in tiles.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2400)))]
    pub surface_level: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2400)))]
    pub rock_level: f64,
    /// Extra spawn points of the team-spawns seed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub team_spawn_points: u32,
    pub styles: Styles,
}

/// The ore picked for each tier when the world was generated (or hardmode began).
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Ores {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["copper", "tin"])))]
    pub copper: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["iron", "lead"])))]
    pub iron: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["silver", "tungsten"])))]
    pub silver: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["gold", "platinum"])))]
    pub gold: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["cobalt", "palladium"])))]
    pub cobalt: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["mythril", "orichalcum"])))]
    pub mythril: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["adamantite", "titanium"])))]
    pub adamantite: Option<&'static str>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Point {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8400)))]
    pub x: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2400)))]
    pub y: i32,
}

/// Background and tree style picks: cosmetic, kept raw.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Styles {
    /// Tree-style borders in tiles; the world width is a valid end marker.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 3), inner(range(min = 0, max = 8400)))
    )]
    pub tree_x: Vec<i32>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub tree_styles: Vec<i32>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 3), inner(range(min = 0, max = 8400)))
    )]
    pub cave_back_x: Vec<i32>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub cave_back_styles: Vec<i32>,
    pub ice_back: i32,
    pub jungle_back: i32,
    pub hell_back: i32,
    /// Tree, corruption, jungle, snow, hallow, crimson, desert, ocean, mushroom, underworld
    /// and the three extra tree backgrounds.
    #[cfg_attr(feature = "schemas", schemars(length(max = 13)))]
    pub backgrounds: Vec<u8>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub tree_tops: Vec<i32>,
}

/// Transient world state at save time: time, weather and running events.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct State {
    /// Ticks into the day (0-54,000) or night (0-32,400).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 54_000)))]
    pub time: f64,
    pub day_time: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub moon_phase: i32,
    pub blood_moon: bool,
    pub eclipse: bool,
    pub raining: bool,
    pub rain_time: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub max_rain: f32,
    /// Ticks: positive while slime rain runs, negative while waiting for the next one.
    #[cfg_attr(feature = "schemas", schemars(range(min = -604_700, max = 54_000)))]
    pub slime_rain_time: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8)))]
    pub sundial_cooldown: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8)))]
    pub moondial_cooldown: Option<u8>,
    pub fast_forward_to_dawn: bool,
    pub fast_forward_to_dusk: bool,
    pub invasion: Invasion,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 86_400)))]
    pub cultist_delay: i32,
    pub pillars_active: Pillars,
    pub lunar_apocalypse: bool,
    pub party: Party,
    pub sandstorm: Sandstorm,
    pub lantern_night: LanternNight,
    pub after_party_of_doom: bool,
    pub force_halloween_today: bool,
    pub force_xmas_today: bool,
    pub force_halloween_forever: bool,
    pub force_xmas_forever: bool,
    pub meteor_shower_count: i32,
    pub coin_rain: i32,
    pub cloud_background_active: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    pub clouds: i16,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 1)))]
    pub wind_speed_target: f32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Invasion {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["none", "goblin_army", "frost_legion", "pirate_invasion", "martian_madness"])))]
    pub kind: Option<&'static str>,
    pub kind_id: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15_420)))]
    pub size: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15_420)))]
    pub size_start: i32,
    pub delay: i32,
    /// Front position in tiles; the world width is a valid edge value.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8400)))]
    pub x: f64,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Pillars {
    pub solar: bool,
    pub vortex: bool,
    pub nebula: bool,
    pub stardust: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Party {
    pub manual: bool,
    pub genuine: bool,
    pub cooldown: i32,
    /// Town NPC ids celebrating.
    #[cfg_attr(feature = "schemas", schemars(length(max = 200)))]
    pub celebrating: Vec<i32>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Sandstorm {
    pub happening: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 86_400)))]
    pub time_left: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub severity: f32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1.4)))]
    pub intended_severity: f32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LanternNight {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub cooldown: i32,
    pub genuine: bool,
    pub manual: bool,
    pub next_night_is_genuine: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Angler {
    /// Today's quest fish, 0 to 40.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 40)))]
    pub quest: i32,
    /// Players who already turned in today's fish (names left out).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub finished_today: u32,
}

/// `BannerSystem`: kills per banner id, the source of banners and the kill tally.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct KillTally {
    /// Banner kinds with any kill.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    pub kinds_killed: u32,
    pub total_kills: i64,
    #[cfg_attr(feature = "schemas", schemars(length(max = 400)))]
    pub banners: Vec<BannerKills>,
    /// Banners earned but not yet claimed from the Banner Board (1.4.5+).
    #[cfg_attr(feature = "schemas", schemars(length(max = 400)))]
    pub claimable: Vec<BannerClaim>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BannerKills {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 399)))]
    pub banner: u16,
    /// Name of the banner item, such as "Zombie Banner".
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 100)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub kills: i32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BannerClaim {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 399)))]
    pub banner: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 100)))]
    pub name: Option<&'static str>,
    /// The game stops adding claimable banners at 9999.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 9999)))]
    pub count: u16,
}

/// Storage across the world's chests (names typed by players are left out).
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Chests {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8000)))]
    pub count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8000)))]
    pub with_items: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8000)))]
    pub named: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_600_000)))]
    pub item_stacks: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15_998_400_000i64)))]
    pub items: i64,
    /// Coin value stored in chests, in copper.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 15_998_400_000_000_000i64))
    )]
    pub coins_copper: i64,
    /// Every item kind stored, summed over all chests, by id.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6195)))]
    pub contents: Vec<ItemTotal>,
    /// Stacks whose id is not a 1.4.5/1.4.6 item (the game empties them on load).
    #[serde(skip_serializing_if = "is_zero_u32")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_600_000)))]
    pub unknown_stacks: u32,
}

/// One item kind summed over the world's chests.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemTotal {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 6195)))]
    pub id: i32,
    /// English name from the Terraria Wiki item list.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 100)))]
    pub name: Option<&'static str>,
    /// Items of this kind, every stack added up.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 15_998_400_000i64)))]
    pub count: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1_600_000)))]
    pub stacks: u32,
    /// Chests holding at least one.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8000)))]
    pub chests: u32,
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Npcs {
    #[cfg_attr(feature = "schemas", schemars(length(max = 200)))]
    pub town: Vec<TownNpc>,
    /// Town NPC ids turned by Shimmer (1.4.4+).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub shimmered: Vec<i32>,
    /// Other NPCs the world keeps: bound NPCs waiting for rescue and similar.
    #[cfg_attr(feature = "schemas", schemars(length(max = 200)))]
    pub others: Vec<Named>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TownNpc {
    pub id: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
    /// The name the game gave this NPC.
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub given_name: String,
    pub homeless: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variation: Option<i32>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TileEntities {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub by_kind: Vec<EntityCount>,
    /// Every entity in file order, with what it displays or how it is set.
    #[cfg_attr(feature = "schemas", schemars(length(max = 100_000)))]
    pub list: Vec<TileEntity>,
    /// Every entity was walked to the end of the section.
    pub complete: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TileEntity {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["training_dummy", "item_frame", "logic_sensor", "display_doll", "weapon_rack", "hat_rack", "food_platter", "teleportation_pylon", "dead_cells_display_jar", "kite_anchor", "critter_anchor"])))]
    pub kind: &'static str,
    /// Top-left tile of the furniture piece.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8400)))]
    pub x: i16,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2400)))]
    pub y: i16,
    /// Items on display: the frame, rack or platter item, a doll's armor, accessories and
    /// mount (slots 0-8), a hat rack's two hats, or the item a kite or critter is tied with.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 9)))]
    pub items: Vec<Item>,
    /// Dyes for the items above, by the same slot.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 9)))]
    pub dyes: Vec<Item>,
    /// The item a display doll holds (1.4.5+).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<Item>,
    /// `DisplayDollPoseID` (1.4.5+): 0-3 standing poses, higher ones follow the held item.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub pose: Option<u8>,
    /// Logic sensor condition.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["none", "day", "night", "player_above", "water", "lava", "honey", "liquid"])))]
    pub sensor: Option<&'static str>,
    /// Logic sensor output state.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EntityCount {
    pub id: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 100_000)))]
    pub count: u32,
}

/// World bestiary: kills, sightings and chats, keyed by the NPC's persistent id.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bestiary {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5000)))]
    pub kinds_killed: u32,
    pub total_kills: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5000)))]
    pub kinds_seen: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5000)))]
    pub kinds_chatted: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 5000)))]
    pub kills: Vec<BestiaryKills>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 5000), inner(length(min = 1, max = 100)))
    )]
    pub seen: Vec<String>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 5000), inner(length(min = 1, max = 100)))
    )]
    pub chatted: Vec<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BestiaryKills {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 100)))]
    pub npc: String,
    /// The game caps each count at 999,999,999.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999_999_999)))]
    pub kills: i32,
}

/// Journey Mode powers saved with the world.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CreativePowers {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_frozen: Option<bool>,
    /// Time speed slider, 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub time_speed: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rain_frozen: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wind_frozen: Option<bool>,
    /// Enemy difficulty slider, 0 to 1 (0.33 is the world's own mode).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub difficulty: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub biome_spread_frozen: Option<bool>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WorldIntegrity {
    /// The footer repeats the header's name and id, as the game checks on load.
    pub footer_valid: bool,
    /// Every section read ended exactly at the next section's offset.
    pub sections_aligned: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32)))]
    pub section_count: u32,
    /// Header bytes after the last known field (a newer release or an edited file).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16_777_216)))]
    pub unknown_header_bytes: u32,
    /// The whole file was available (very large worlds are read only in part).
    pub whole_file: bool,
    pub newer_than_known: bool,
}

pub fn read(bytes: &[u8], whole_file: bool, file: String, modified: Option<i64>) -> Option<World> {
    let mut r = Reader::new(bytes);
    let release = u32::try_from(r.i32()?)
        .ok()
        .filter(|v| (88..=1000).contains(v))?;
    let mut revision = None;
    let mut favorite = false;
    if release >= 135 {
        let meta = net::metadata(&mut r)?;
        if meta.file_type != FILE_TYPE_WORLD {
            return None;
        }
        revision = Some(meta.revision);
        favorite = meta.favorite;
    }
    let count = usize::try_from(net::i16(&mut r)?)
        .ok()
        .filter(|&n| (2..=MAX_SECTIONS).contains(&n))?;
    let mut pointers = Vec::with_capacity(count);
    for _ in 0..count {
        pointers.push(usize::try_from(r.i32()?).ok()?);
    }
    let frame_bits = usize::try_from(net::i16(&mut r)?)
        .ok()
        .filter(|&n| n <= MAX_TILE_TYPES)?;
    // Which tile types store frame coordinates, low bit first.
    let flags = r.take(frame_bits.div_ceil(8))?;
    let importance: Vec<bool> = (0..frame_bits)
        .map(|bit| {
            flags
                .get(bit / 8)
                .is_some_and(|byte| byte >> (bit % 8) & 1 != 0)
        })
        .collect();
    let header_start = *pointers.first()?;
    let header_end = *pointers.get(1)?;
    let mut aligned = r.pos() == header_start;

    let mut h = Reader::at(bytes, header_start);
    let mut world = header(&mut h, release, header_end)?;
    world.file = file;
    world.file_modified_at_ms = modified;
    world.revision = revision;
    world.favorite = favorite;
    world.integrity.whole_file = whole_file;
    world.integrity.section_count = count as u32;
    world.integrity.unknown_header_bytes =
        u32::try_from(header_end.saturating_sub(h.pos())).unwrap_or(u32::MAX);
    aligned &= h.pos() <= header_end;

    // Each later section starts at the previous one's end offset.
    let section = |index: usize| -> Option<(Reader, usize)> {
        let start = *pointers.get(index)?;
        let end = pointers.get(index + 1).copied().unwrap_or(bytes.len());
        (start <= end && end <= bytes.len()).then(|| (Reader::at(bytes, start), end))
    };
    let mut check = |reader: &Reader, end: usize| aligned &= reader.pos() == end;

    if let Some((mut s, end)) = section(1) {
        let shape = tiles::Shape {
            width: world.size.width,
            height: world.size.height,
            surface: world.generation.surface_level,
            remix: world.secret_seeds.dont_dig_up,
        };
        world.tiles = tiles::read(&mut s, &importance, &shape, end);
        check(&s, end);
    }
    if let Some((mut s, end)) = section(2) {
        world.chests = chests(&mut s, release);
        check(&s, end);
    }
    if let Some((mut s, end)) = section(3) {
        world.signs = signs(&mut s);
        check(&s, end);
    }
    if let Some((mut s, end)) = section(4) {
        world.npcs = npcs(&mut s, release);
        check(&s, end);
    }
    if release >= 122
        && let Some((mut s, end)) = section(5)
    {
        let entities = tile_entities(&mut s, release, end);
        world.tile_entities = Some(entities);
        check(&s, end);
    }
    if release >= 170
        && let Some((mut s, end)) = section(6)
    {
        world.pressure_plates = pressure_plates(&mut s);
        check(&s, end);
    }
    if release >= 189
        && let Some((mut s, end)) = section(7)
    {
        world.rooms = rooms(&mut s);
        check(&s, end);
    }
    if release >= 210
        && let Some((mut s, end)) = section(8)
    {
        world.bestiary = bestiary(&mut s);
        check(&s, end);
    }
    if release >= 220
        && let Some((mut s, end)) = section(9)
    {
        world.creative_powers = creative_powers(&mut s);
        check(&s, end);
    }
    if let Some(&footer) = pointers.last() {
        let mut f = Reader::at(bytes, footer);
        world.integrity.footer_valid = net::bool(&mut f) == Some(true)
            && net::string(&mut f, MAX_TEXT).as_deref() == Some(world.name.as_str())
            && f.i32() == Some(world.world_id);
    }
    world.integrity.sections_aligned = aligned;
    Some(world)
}

fn header(r: &mut Reader, v: u32, end: usize) -> Option<World> {
    let name = net::string(r, MAX_TEXT)?;
    let mut seed = String::new();
    let mut generator_version = None;
    if v >= 179 {
        seed = if v == 179 {
            r.i32()?.to_string()
        } else {
            net::string(r, MAX_TEXT)?
        };
        let packed = r.u64()?;
        generator_version = Some(format!(
            "{}.{}.{}.{}",
            packed >> 48,
            (packed >> 32) & 0xffff,
            (packed >> 16) & 0xffff,
            packed & 0xffff
        ));
    }
    if v >= 181 {
        // The world's GUID; the numeric id below is what other files refer to.
        r.skip(16)?;
    }
    let world_id = r.i32()?;
    // Left, right, top and bottom world edges in pixels.
    r.skip(16)?;
    let height = r.i32()?;
    let width = r.i32()?;
    let preset = match (width, height) {
        (4200, 1200) => "small",
        (6400, 1800) => "medium",
        (8400, 2400) => "large",
        _ => "custom",
    };
    let mut seeds = SecretSeeds::default();
    let mut mode = 0;
    if v >= 209 {
        mode = r.i32()?;
        if v >= 222 {
            seeds.drunk_world = net::bool(r)?;
        }
        if v >= 227 {
            seeds.for_the_worthy = net::bool(r)?;
        }
        if v >= 238 {
            seeds.celebrationmk10 = net::bool(r)?;
        }
        if v >= 239 {
            seeds.the_constant = net::bool(r)?;
        }
        if v >= 241 {
            seeds.not_the_bees = net::bool(r)?;
        }
        if v >= 249 {
            seeds.dont_dig_up = net::bool(r)?;
        }
        if v >= 266 {
            seeds.no_traps = net::bool(r)?;
        }
        seeds.zenith = if v >= 267 {
            net::bool(r)?
        } else {
            seeds.dont_dig_up && seeds.drunk_world
        };
        if v >= 302 {
            seeds.skyblock = net::bool(r)?;
        }
    } else if v >= 112 {
        mode = i32::from(net::bool(r)?);
        if v == 208 && net::bool(r)? {
            mode = 2;
        }
    }
    let game_mode = match mode {
        1 => "expert",
        2 => "master",
        3 => "journey",
        _ => "classic",
    };
    let created_at_ms = if v >= 141 {
        net::date_time_ms(r.i64()?)
    } else {
        None
    };
    let last_played_at_ms = if v >= 284 {
        net::date_time_ms(r.i64()?)
    } else {
        None
    };
    let mut g = Generation {
        moon_type: r.u8()?,
        ..Generation::default()
    };
    let st = &mut g.styles;
    st.tree_x = ints(r, 3)?;
    st.tree_styles = ints(r, 4)?;
    st.cave_back_x = ints(r, 3)?;
    st.cave_back_styles = ints(r, 4)?;
    st.ice_back = r.i32()?;
    st.jungle_back = r.i32()?;
    st.hell_back = r.i32()?;
    g.spawn = Point {
        x: r.i32()?,
        y: r.i32()?,
    };
    g.surface_level = r.f64()?;
    g.rock_level = r.f64()?;
    let mut s = State {
        time: r.f64()?,
        day_time: net::bool(r)?,
        moon_phase: r.i32()?,
        blood_moon: net::bool(r)?,
        eclipse: net::bool(r)?,
        ..State::default()
    };
    g.dungeon = Point {
        x: r.i32()?,
        y: r.i32()?,
    };
    let evil = if net::bool(r)? {
        "crimson"
    } else {
        "corruption"
    };
    let mut b = Bosses {
        eye_of_cthulhu: net::bool(r)?,
        evil_boss: net::bool(r)?,
        skeletron: net::bool(r)?,
        queen_bee: net::bool(r)?,
        the_destroyer: net::bool(r)?,
        the_twins: net::bool(r)?,
        skeletron_prime: net::bool(r)?,
        any_mechanical_boss: net::bool(r)?,
        plantera: net::bool(r)?,
        golem: net::bool(r)?,
        ..Bosses::default()
    };
    if v >= 118 {
        b.king_slime = net::bool(r)?;
    }
    let mut rescued = Rescued {
        goblin_tinkerer: net::bool(r)?,
        wizard: net::bool(r)?,
        mechanic: net::bool(r)?,
        ..Rescued::default()
    };
    let e = Events {
        goblin_army: net::bool(r)?,
        clown: net::bool(r)?,
        frost_legion: net::bool(r)?,
        pirate_invasion: net::bool(r)?,
        ..Events::default()
    };
    g.shadow_orb_smashed = net::bool(r)?;
    g.spawn_meteor = net::bool(r)?;
    g.shadow_orb_count = r.u8()?;
    g.altars_smashed = r.i32()?;
    let hardmode = net::bool(r)?;
    b.wall_of_flesh = hardmode;
    if v >= 257 {
        s.after_party_of_doom = net::bool(r)?;
    }
    s.invasion.delay = r.i32()?;
    s.invasion.size = r.i32()?;
    s.invasion.kind_id = r.i32()?;
    s.invasion.kind = invasion_name(s.invasion.kind_id);
    s.invasion.x = r.f64()?;
    if v >= 118 {
        s.slime_rain_time = r.f64()?;
    }
    if v >= 113 {
        s.sundial_cooldown = r.u8()?;
    }
    s.raining = net::bool(r)?;
    s.rain_time = r.i32()?;
    s.max_rain = r.f32()?;
    g.ores.cobalt = ore_name(r.i32()?);
    g.ores.mythril = ore_name(r.i32()?);
    g.ores.adamantite = ore_name(r.i32()?);
    let mut backgrounds = r.take(8)?.to_vec();
    s.cloud_background_active = r.i32()?;
    s.clouds = net::i16(r)?;
    s.wind_speed_target = r.f32()?;
    let mut world = World {
        file: String::new(),
        file_modified_at_ms: None,
        release: v,
        game_version: game_version(v),
        revision: None,
        favorite: false,
        tmodloader: false,
        name,
        seed,
        generator_version,
        generated_with: None,
        world_id,
        created_at_ms,
        last_played_at_ms,
        size: Size {
            width,
            height,
            preset,
        },
        game_mode,
        evil,
        hardmode,
        secret_seeds: seeds,
        bosses: b,
        bosses_defeated: 0,
        events: e,
        npcs_rescued: Rescued::default(),
        town: TownUnlocks::default(),
        generation: Generation::default(),
        state: State::default(),
        angler: Angler::default(),
        kill_tally: KillTally::default(),
        tiles: None,
        chests: None,
        signs: None,
        npcs: None,
        tile_entities: None,
        pressure_plates: None,
        rooms: None,
        bestiary: None,
        creative_powers: None,
        integrity: WorldIntegrity {
            newer_than_known: v > KNOWN_RELEASE,
            ..WorldIntegrity::default()
        },
    };
    // The rest is optional by release; a cut-short header keeps what was read.
    let _ = header_tail(
        r,
        v,
        end,
        &mut world,
        &mut g,
        &mut s,
        &mut rescued,
        &mut backgrounds,
    );
    g.styles.backgrounds = backgrounds;
    world.generation = g;
    world.state = s;
    world.npcs_rescued = rescued;
    let bosses = &world.bosses;
    world.bosses_defeated = [
        bosses.king_slime,
        bosses.eye_of_cthulhu,
        bosses.evil_boss,
        bosses.queen_bee,
        bosses.skeletron,
        bosses.deerclops,
        bosses.wall_of_flesh,
        bosses.queen_slime,
        bosses.the_destroyer,
        bosses.the_twins,
        bosses.skeletron_prime,
        bosses.plantera,
        bosses.golem,
        bosses.duke_fishron,
        bosses.empress_of_light,
        bosses.lunatic_cultist,
        bosses.moon_lord,
    ]
    .into_iter()
    .filter(|&beaten| beaten)
    .count() as u32;
    Some(world)
}

#[allow(clippy::too_many_arguments)]
fn header_tail(
    r: &mut Reader,
    v: u32,
    end: usize,
    w: &mut World,
    g: &mut Generation,
    s: &mut State,
    rescued: &mut Rescued,
    backgrounds: &mut Vec<u8>,
) -> Option<()> {
    if v < 95 {
        return Some(());
    }
    let anglers = usize::try_from(r.i32()?).ok().filter(|&n| n <= MAX_LIST)?;
    for _ in 0..anglers {
        // Character names of players who finished today's quest: counted, not kept.
        net::string(r, MAX_TEXT)?;
    }
    w.angler.finished_today = anglers as u32;
    if v < 99 {
        return Some(());
    }
    rescued.angler = net::bool(r)?;
    if v < 101 {
        return Some(());
    }
    w.angler.quest = r.i32()?;
    if v < 104 {
        return Some(());
    }
    rescued.stylist = net::bool(r)?;
    if v >= 140 {
        rescued.tax_collector = net::bool(r)?;
    }
    if v >= 201 {
        rescued.golfer = net::bool(r)?;
    }
    if v >= 107 {
        s.invasion.size_start = r.i32()?;
    }
    s.cultist_delay = if v >= 108 { r.i32()? } else { 86_400 };
    if v < 109 {
        return Some(());
    }
    let banners = usize::try_from(net::i16(r)?).ok()?;
    for banner in 0..banners {
        let kills = r.i32()?;
        if kills > 0 {
            w.kill_tally.kinds_killed += 1;
            w.kill_tally.total_kills += i64::from(kills);
            w.kill_tally.banners.push(BannerKills {
                banner: banner as u16,
                name: banner_name(banner),
                kills,
            });
        }
    }
    if v >= 289 {
        let claims = usize::try_from(net::i16(r)?).ok()?;
        for banner in 0..claims {
            let count = r.u16()?;
            if count > 0 {
                w.kill_tally.claimable.push(BannerClaim {
                    banner: banner as u16,
                    name: banner_name(banner),
                    count,
                });
            }
        }
    }
    if v < 128 {
        return Some(());
    }
    if v >= 140 {
        s.fast_forward_to_dawn = net::bool(r)?;
    }
    if v < 131 {
        return Some(());
    }
    let b = &mut w.bosses;
    b.duke_fishron = net::bool(r)?;
    if v >= 140 {
        w.events.martian_madness = net::bool(r)?;
        b.lunatic_cultist = net::bool(r)?;
        b.moon_lord = net::bool(r)?;
    }
    b.pumpking = net::bool(r)?;
    b.mourning_wood = net::bool(r)?;
    b.ice_queen = net::bool(r)?;
    b.santa_nk1 = net::bool(r)?;
    b.everscream = net::bool(r)?;
    if v < 140 {
        return Some(());
    }
    b.solar_pillar = net::bool(r)?;
    b.vortex_pillar = net::bool(r)?;
    b.nebula_pillar = net::bool(r)?;
    b.stardust_pillar = net::bool(r)?;
    s.pillars_active = Pillars {
        solar: net::bool(r)?,
        vortex: net::bool(r)?,
        nebula: net::bool(r)?,
        stardust: net::bool(r)?,
    };
    s.lunar_apocalypse = net::bool(r)?;
    if v >= 170 {
        s.party.manual = net::bool(r)?;
        s.party.genuine = net::bool(r)?;
        s.party.cooldown = r.i32()?;
        let count = usize::try_from(r.i32()?).ok().filter(|&n| n <= MAX_LIST)?;
        s.party.celebrating = ints(r, count)?;
    }
    if v >= 174 {
        s.sandstorm = Sandstorm {
            happening: net::bool(r)?,
            time_left: r.i32()?,
            severity: r.f32()?,
            intended_severity: r.f32()?,
        };
    }
    if v >= 178 {
        rescued.tavernkeep = net::bool(r)?;
        w.events.old_ones_army_tier1 = net::bool(r)?;
        w.events.old_ones_army_tier2 = net::bool(r)?;
        w.events.old_ones_army_tier3 = net::bool(r)?;
    }
    if v > 194 {
        backgrounds.push(r.u8()?);
    }
    if v >= 215 {
        backgrounds.push(r.u8()?);
    }
    if v >= 195 {
        backgrounds.extend_from_slice(r.take(3)?);
    }
    let t = &mut w.town;
    if v >= 204 {
        t.combat_book = net::bool(r)?;
    }
    if v >= 207 {
        s.lantern_night = LanternNight {
            cooldown: r.i32()?,
            genuine: net::bool(r)?,
            manual: net::bool(r)?,
            next_night_is_genuine: net::bool(r)?,
        };
    }
    if v >= 211 {
        let count = usize::try_from(r.i32()?).ok().filter(|&n| n <= 64)?;
        g.styles.tree_tops = ints(r, count)?;
    }
    if v >= 212 {
        s.force_halloween_today = net::bool(r)?;
        s.force_xmas_today = net::bool(r)?;
    }
    if v >= 216 {
        g.ores.copper = ore_name(r.i32()?);
        g.ores.iron = ore_name(r.i32()?);
        g.ores.silver = ore_name(r.i32()?);
        g.ores.gold = ore_name(r.i32()?);
    }
    if v >= 217 {
        t.bought_cat = net::bool(r)?;
        t.bought_dog = net::bool(r)?;
        t.bought_bunny = net::bool(r)?;
    }
    if v >= 223 {
        w.bosses.empress_of_light = net::bool(r)?;
        w.bosses.queen_slime = net::bool(r)?;
    }
    if v >= 240 {
        w.bosses.deerclops = net::bool(r)?;
    }
    if v >= 250 {
        t.slime_blue = net::bool(r)?;
    }
    if v >= 251 {
        t.merchant = net::bool(r)?;
        t.demolitionist = net::bool(r)?;
        t.party_girl = net::bool(r)?;
        t.dye_trader = net::bool(r)?;
        t.truffle = net::bool(r)?;
        t.arms_dealer = net::bool(r)?;
        t.nurse = net::bool(r)?;
        t.princess = net::bool(r)?;
    }
    if v >= 259 {
        t.combat_book_volume_two = net::bool(r)?;
    }
    if v >= 260 {
        t.peddlers_satchel = net::bool(r)?;
    }
    if v >= 261 {
        t.slime_green = net::bool(r)?;
        t.slime_old = net::bool(r)?;
        t.slime_purple = net::bool(r)?;
        t.slime_rainbow = net::bool(r)?;
        t.slime_red = net::bool(r)?;
        t.slime_yellow = net::bool(r)?;
        t.slime_copper = net::bool(r)?;
    }
    if v >= 264 {
        s.fast_forward_to_dusk = net::bool(r)?;
        s.moondial_cooldown = Some(r.u8()?);
    }
    if v >= 287 {
        s.force_halloween_forever = net::bool(r)?;
        s.force_xmas_forever = net::bool(r)?;
    }
    let seeds = &mut w.secret_seeds;
    if v >= 288 {
        seeds.vampire = net::bool(r)?;
    }
    if v >= 296 {
        seeds.infected = net::bool(r)?;
    }
    if v >= 291 {
        s.meteor_shower_count = r.i32()?;
        s.coin_rain = r.i32()?;
    }
    if v >= 297 {
        seeds.team_spawns = net::bool(r)?;
        let count = r.u8()?;
        r.skip(usize::from(count) * 4)?;
        g.team_spawn_points = u32::from(count);
    }
    if v >= 304 {
        seeds.dual_dungeons = net::bool(r)?;
    }
    if v >= 323 {
        seeds.more_lightning = net::bool(r)?;
        seeds.no_lightning = net::bool(r)?;
    }
    if v >= 328 {
        seeds.no_spiders = net::bool(r)?;
    }
    if (299..313).contains(&v) {
        r.u32()?;
    }
    if v >= 299 && r.pos() < end {
        let manifest = net::string(r, 16 * 1024 * 1024)?;
        w.generated_with = manifest_version(&manifest);
    }
    Some(())
}

/// The `Version` field of the world-generation manifest JSON.
fn manifest_version(json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let version = value.get("Version")?.as_str()?;
    (!version.is_empty() && version.len() <= 64).then(|| version.to_owned())
}

fn ints(r: &mut Reader, count: usize) -> Option<Vec<i32>> {
    let mut values = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        values.push(r.i32()?);
    }
    Some(values)
}

fn chests(r: &mut Reader, v: u32) -> Option<Chests> {
    let count = usize::try_from(net::i16(r)?)
        .ok()
        .filter(|&n| n <= MAX_CHESTS)?;
    let mut shared_slots = 40;
    if v < 294 {
        shared_slots = usize::try_from(net::i16(r)?).ok()?;
    }
    let mut out = Chests {
        count: count as u32,
        ..Chests::default()
    };
    // Per item id: items, stacks, chests, and the last chest counted.
    let mut totals = vec![(0i64, 0u32, 0u32, usize::MAX); ITEM_COUNT];
    for chest in 0..count {
        r.skip(8)?;
        if !net::string(r, MAX_TEXT)?.is_empty() {
            out.named += 1;
        }
        let slots = if v >= 294 {
            usize::try_from(r.i32()?).ok()?
        } else {
            shared_slots
        };
        if slots > MAX_CHEST_ITEMS {
            return None;
        }
        let mut any = false;
        for _ in 0..slots {
            let stack = net::i16(r)?;
            if stack == 0 {
                continue;
            }
            let id = r.i32()?;
            r.u8()?;
            // `WorldFile.LoadChests` reads a negative stack as one item.
            let stack = i64::from(stack.max(1));
            any = true;
            out.item_stacks += 1;
            out.items += stack;
            out.coins_copper += coin_value(id, stack);
            let total = usize::try_from(id)
                .ok()
                .filter(|&id| id > 0)
                .and_then(|id| totals.get_mut(id));
            match total {
                Some(total) => {
                    total.0 += stack;
                    total.1 += 1;
                    if total.3 != chest {
                        total.2 += 1;
                        total.3 = chest;
                    }
                }
                None => out.unknown_stacks += 1,
            }
        }
        if any {
            out.with_items += 1;
        }
    }
    out.contents = totals
        .iter()
        .enumerate()
        .filter(|(_, total)| total.1 > 0)
        .map(|(id, &(count, stacks, chests, _))| ItemTotal {
            id: id as i32,
            name: names::item(id as i32),
            count,
            stacks,
            chests,
        })
        .collect();
    Some(out)
}

fn banner_name(banner: usize) -> Option<&'static str> {
    banner_item(u16::try_from(banner).ok()?).and_then(names::item)
}

fn signs(r: &mut Reader) -> Option<u32> {
    let count = usize::try_from(net::i16(r)?).ok()?;
    for _ in 0..count {
        // Sign text is player-written; only counted.
        net::string(r, MAX_TEXT)?;
        r.skip(8)?;
    }
    Some(count as u32)
}

fn npcs(r: &mut Reader, v: u32) -> Option<Npcs> {
    let mut out = Npcs::default();
    if v >= 268 {
        let count = usize::try_from(r.i32()?).ok().filter(|&n| n <= MAX_LIST)?;
        out.shimmered = ints(r, count)?;
    }
    for _ in 0..1000 {
        if !net::bool(r)? {
            break;
        }
        let id = if v >= 190 {
            r.i32()?
        } else {
            net::string(r, MAX_TEXT)?;
            0
        };
        let given_name = net::string(r, MAX_TEXT)?;
        // Position in pixels.
        r.skip(8)?;
        let homeless = net::bool(r)?;
        // Home tile.
        r.skip(8)?;
        let mut variation = None;
        if v >= 213 && r.u8()? & 1 != 0 {
            variation = Some(r.i32()?);
        }
        if v >= 315 {
            // Homeless despawn flag.
            net::bool(r)?;
        }
        out.town.push(TownNpc {
            id,
            name: npc_name(id),
            given_name,
            homeless,
            variation,
        });
    }
    if v >= 140 {
        for _ in 0..1000 {
            if !net::bool(r)? {
                break;
            }
            let id = if v >= 190 {
                r.i32()?
            } else {
                net::string(r, MAX_TEXT)?;
                0
            };
            r.skip(8)?;
            out.others.push(Named {
                id,
                name: npc_name(id),
            });
        }
    }
    Some(out)
}

fn tile_entities(r: &mut Reader, v: u32, end: usize) -> TileEntities {
    let mut out = TileEntities::default();
    let Some(count) = r.i32().and_then(|n| usize::try_from(n).ok()) else {
        return out;
    };
    let mut counts = [0u32; 256];
    while out.list.len() < count.min(MAX_LIST) && r.pos() < end {
        let Some((kind, entity)) = tile_entity(r, v) else {
            break;
        };
        if let Some(slot) = counts.get_mut(usize::from(kind)) {
            *slot += 1;
        }
        out.list.push(entity);
    }
    out.total = out.list.len() as u32;
    out.complete = out.list.len() == count;
    out.by_kind = counts
        .iter()
        .enumerate()
        .filter(|(_, count)| **count > 0)
        .map(|(id, count)| EntityCount {
            id: id as u8,
            name: tile_entity_name(id as u8),
            count: *count,
        })
        .collect();
    out
}

/// Display doll gear slots: three armor pieces, five accessories, then the mount.
const DOLL_KINDS: [&str; 9] = [
    "head",
    "body",
    "legs",
    "accessory",
    "accessory",
    "accessory",
    "accessory",
    "accessory",
    "mount",
];
const DOLL_DYE_KINDS: [&str; 9] = [
    "head_dye",
    "body_dye",
    "legs_dye",
    "accessory_dye",
    "accessory_dye",
    "accessory_dye",
    "accessory_dye",
    "accessory_dye",
    "mount_dye",
];

/// Reads one `TileEntity.Read` record: kind, id, position, then `ReadExtraData`.
fn tile_entity(r: &mut Reader, v: u32) -> Option<(u8, TileEntity)> {
    let kind = r.u8()?;
    // The entity id is a running number the game reassigns.
    r.skip(4)?;
    let mut entity = TileEntity {
        kind: tile_entity_name(kind)?,
        x: net::i16(r)?,
        y: net::i16(r)?,
        items: Vec::new(),
        dyes: Vec::new(),
        held: None,
        pose: None,
        sensor: None,
        on: None,
    };
    let push = |list: &mut Vec<Item>, item: Item| {
        if let Some(item) = item.filter_empty() {
            list.push(item);
        }
    };
    match kind {
        // Training dummy: the index of its live NPC, which is not saved state.
        0 => r.skip(2)?,
        1 | 4 | 6 | 8 => {
            let item = shown_item(r, 0)?;
            push(&mut entity.items, item);
        }
        2 => {
            entity.sensor = logic_sensor_name(r.u8()?);
            entity.on = Some(net::bool(r)?);
        }
        3 => {
            let equip = r.u8()?;
            let dyes = r.u8()?;
            if v >= 307 {
                entity.pose = Some(r.u8()?);
            }
            let mut extra = if v >= 308 { r.u8()? } else { 0 };
            // Release 311 saved the mount bit but wrote the mount after everything else.
            let late_mount = v == 311 && extra & 2 != 0;
            if v == 311 {
                extra &= !2;
            }
            let equip = u16::from(equip) | if extra & 2 != 0 { 256 } else { 0 };
            let dyes = u16::from(dyes) | if extra & 4 != 0 { 256 } else { 0 };
            for slot in 0..9u16 {
                if equip & (1 << slot) != 0 {
                    let item = shown_item(r, slot)?.with_kind(&DOLL_KINDS);
                    push(&mut entity.items, item);
                }
            }
            for slot in 0..9u16 {
                if dyes & (1 << slot) != 0 {
                    let item = shown_item(r, slot)?.with_kind(&DOLL_DYE_KINDS);
                    push(&mut entity.dyes, item);
                }
            }
            if extra & 1 != 0 {
                entity.held = shown_item(r, 0)?.filter_empty();
            }
            if late_mount {
                let item = shown_item(r, 8)?.with_kind(&DOLL_KINDS);
                push(&mut entity.items, item);
            }
        }
        5 => {
            let slots = r.u8()?;
            for slot in 0..2u16 {
                if slots & (1 << slot) != 0 {
                    let item = shown_item(r, slot)?.with_kind(&["head", "head"]);
                    push(&mut entity.items, item);
                }
            }
            for slot in 0..2u16 {
                if slots & (1 << (slot + 2)) != 0 {
                    let item = shown_item(r, slot)?.with_kind(&["head_dye", "head_dye"]);
                    push(&mut entity.dyes, item);
                }
            }
        }
        7 => {}
        9 | 10 => {
            let id = names::net_item(i32::from(net::i16(r)?));
            push(&mut entity.items, Item::new(0, id, None, 0, false));
        }
        _ => return None,
    }
    Some((kind, entity))
}

/// A displayed item: `netID` (i16, negative for pre-1.3 variants), prefix, stack (i16).
fn shown_item(r: &mut Reader, slot: u16) -> Option<Item> {
    let id = names::net_item(i32::from(net::i16(r)?));
    let prefix = r.u8()?;
    let stack = i32::from(net::i16(r)?);
    Some(Item::new(slot, id, Some(stack), prefix, false))
}

fn pressure_plates(r: &mut Reader) -> Option<u32> {
    let count = usize::try_from(r.i32()?).ok()?;
    r.skip(count.checked_mul(8)?)?;
    Some(count as u32)
}

fn rooms(r: &mut Reader) -> Option<Vec<Named>> {
    let count = usize::try_from(r.i32()?).ok().filter(|&n| n <= MAX_LIST)?;
    let mut out = Vec::with_capacity(count.min(1000));
    for _ in 0..count {
        let id = r.i32()?;
        r.skip(8)?;
        out.push(Named {
            id,
            name: npc_name(id),
        });
    }
    Some(out)
}

fn bestiary(r: &mut Reader) -> Option<Bestiary> {
    let mut out = Bestiary::default();
    let kills = usize::try_from(r.i32()?).ok().filter(|&n| n <= MAX_LIST)?;
    for _ in 0..kills {
        let npc = net::string(r, MAX_TEXT)?;
        let count = r.i32()?;
        if count > 0 {
            out.kinds_killed += 1;
            out.total_kills += i64::from(count);
        }
        out.kills.push(BestiaryKills { npc, kills: count });
    }
    for list in [&mut out.seen, &mut out.chatted] {
        let count = usize::try_from(r.i32()?).ok().filter(|&n| n <= MAX_LIST)?;
        for _ in 0..count {
            list.push(net::string(r, MAX_TEXT)?);
        }
    }
    out.kinds_seen = out.seen.len() as u32;
    out.kinds_chatted = out.chatted.len() as u32;
    Some(out)
}

fn creative_powers(r: &mut Reader) -> Option<CreativePowers> {
    let mut out = CreativePowers::default();
    for _ in 0..64 {
        if !net::bool(r)? {
            break;
        }
        match r.u16()? {
            0 => out.time_frozen = Some(net::bool(r)?),
            8 => out.time_speed = Some(r.f32()?),
            9 => out.rain_frozen = Some(net::bool(r)?),
            10 => out.wind_frozen = Some(net::bool(r)?),
            12 => out.difficulty = Some(r.f32()?),
            13 => out.biome_spread_frozen = Some(net::bool(r)?),
            // The game stops reading at a power it does not save per world.
            _ => break,
        }
    }
    Some(out)
}
