//! `CCGameManager.dat`: the player's stats, progress, unlocks and settings.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::catalog;
use super::codec::{Dict, Node, parse_int};
use super::levels::{self, LevelContext, PlayedLevel};
use super::tables;
use crate::SaveFile;

/// Hostile files can hold millions of entries; real ones stay far below.
const MAX_LEVELS: usize = 5000;
const MAX_IDS: usize = 20000;
const MAX_ACHIEVEMENTS: usize = 1000;
const MAX_QUESTS: usize = 16;
const MAX_ITEMS: usize = 2000;
const WEEKLY_ID_OFFSET: i64 = 100_000;
/// The game grants one demon key per 500 orbs collected (`GS_20`).
const ORBS_PER_DEMON_KEY: i64 = 500;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// The save holds no timestamp of its own; this is the file's.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// `binaryVersion`: the game build that wrote the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub binary_version: Option<i64>,
    /// The account login is present (its values are never read).
    pub logged_in: bool,
    pub stats: Stats,
    pub shards: Shards,
    pub paths: Paths,
    pub secret_coins: SecretCoins,
    pub completion: Completion,
    /// `GLM_01` with `GS_10` and the `unique_` coin keys: the 22 classic main
    /// levels, The Challenge, the four Tower levels, the mobile spin-off
    /// levels and the unreleased Explorers when the save holds them.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub official_levels: Vec<OfficialLevelEntry>,
    /// `GLM_03`: online levels kept in the saved list.
    pub online_levels: LevelGroup,
    /// `GLM_10`: daily, weekly and event levels.
    pub timely_levels: LevelGroup,
    /// `GLM_16`: gauntlet levels.
    pub gauntlet_levels: LevelGroup,
    pub user_coins: UserCoins,
    pub map_packs: MapPacks,
    pub gauntlets: Gauntlets,
    pub achievements: Achievements,
    pub icons: Icons,
    pub quests: Quests,
    /// Opened reward chests by group, with what they paid out.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub chests: Vec<ChestGroup>,
    /// `GS_21` four-digit chest ids: one-off chests (The Challenge, Demon
    /// Guardian, social links, treasure room key milestones).
    #[cfg_attr(feature = "schemas", schemars(length(max = 100)))]
    pub special_chests: Vec<SpecialChest>,
    /// `GS_21` `o_secret_<n>`: reward codes redeemed (the index the game
    /// gives each code, not the code text).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub secret_code_ids: Vec<i64>,
    /// `GS_30`: one marker per secret code and timely chest claimed. Its
    /// purpose is not documented; it mirrors `GS_21`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub reward_markers: u32,
    pub list_rewards: ListRewards,
    pub shop: Shop,
    pub secrets: Secrets,
    pub community: Community,
    pub library: Library,
    pub settings: Settings,
    /// `GS_value` stats with ids this parser does not name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub other_stats: Vec<IdValue>,
    pub checks: Checks,
}

/// `GS_value`, the stats page and profile counters.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    /// 1.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub jumps: i64,
    /// 2.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub attempts: i64,
    /// 3: main levels completed in normal mode.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub completed_official_levels: i64,
    /// 4: online levels completed in normal mode.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub completed_online_levels: i64,
    /// 5.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub demons: i64,
    /// 6. Wiki: capped at 16,777,215.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16777215)))]
    pub stars: i64,
    /// 7.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub completed_map_packs: i64,
    /// 8: secret (gold) coins.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub secret_coins: i64,
    /// 9: icons destroyed on the main menu.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub menu_icons_destroyed: i64,
    /// 10.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub liked_levels: i64,
    /// 11: levels the player suggested a star rating for.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub rated_levels: i64,
    /// 12: verified (silver) user coins.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub user_coins: i64,
    /// 13: diamonds earned over the account's life.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub diamonds: i64,
    /// 14: mana orbs on hand.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub orbs: i64,
    /// 15: daily levels completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub completed_daily_levels: i64,
    /// 21: demon keys on hand.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub demon_keys: i64,
    /// 22: mana orbs collected over the account's life.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub total_orbs: i64,
    /// 28.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16777215)))]
    pub moons: i64,
    /// 29: gd-docs calls it diamond shards. It equals stat 13 in most saves
    /// and is lower in a few; its exact use is not confirmed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub diamond_shards: i64,
    /// 40.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub completed_gauntlets: i64,
    /// 41: level list rewards claimed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub list_rewards: i64,
    /// 42: insane-rated levels completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub completed_insane_levels: i64,
    /// 43: gold keys on hand (gd-docs: wraith chest keys).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub gold_keys: i64,
    /// `GS_20` (outside `GS_value`): demon keys earned over the account's
    /// life, one per 500 orbs collected.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub demon_keys_earned: Option<i64>,
}

/// Shards of Power on hand; each kind stops at 100 (Wiki "Collectibles").
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shards {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub fire: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub ice: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub poison: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub shadow: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub lava: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub earth: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub blood: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub metal: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub light: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub soul: i64,
}

/// Paths of Power (2.2): one is active and earns one point per star or moon.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Paths {
    /// `GS_26`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["fire", "ice", "poison", "shadow", "lava", "earth", "blood", "metal", "light", "soul"])))]
    pub active: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 10)))]
    pub list: Vec<PathEntry>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PathEntry {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["fire", "ice", "poison", "shadow", "lava", "earth", "blood", "metal", "light", "soul"])))]
    pub path: &'static str,
    /// `GS_value` 30-39: stars and moons earned while the path was active.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub progress: i64,
    /// Rank 0-10, one per 100 points (Wiki "Paths").
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub rank: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SecretCoins {
    /// `unique_<level>_<n>` keys of official levels (main, Tower and
    /// spin-off levels have three coins each).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 132)))]
    pub official_level_coins: u32,
    /// `unique_secret04`: the coin on the main menu "Coming soon" page.
    pub scroll_coin: bool,
    /// `unique_secret06`: 'sparky' in the Vault.
    pub vault_coin: bool,
    /// `unique_secretB03`: the glubfub puzzle in the Vault of Secrets.
    pub glubfub_coin: bool,
    /// Other `unique_` keys.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub other_keys: u32,
    /// Coins paid by completed map packs: one per pack, two per demon pack.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub map_pack_coins: u32,
}

/// `GS_completed`: one key per completion or reward, by prefix.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Completion {
    /// `n_`: official levels completed in normal mode.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub official_level_ids: Vec<i64>,
    /// `c_`: online levels completed in normal mode.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub online_levels: u32,
    /// `demon_` keys. The game writes one for each rated demon beaten, and
    /// also for every level it marks completed and claimed, so this is not
    /// a demon count (see `checks.demonsFromRecords`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub demon_entries: u32,
    /// `star_`: levels whose stars were paid out.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub star_levels: u32,
    /// `d_`: daily, weekly and event levels completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub timely_levels: u32,
    /// `ddemon_`: the timely version of `demon_`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub timely_demon_entries: u32,
    /// `dstar_` below 100000: dailies whose stars were paid out.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub daily_star_levels: u32,
    /// `dstar_` at 100000 and above: weeklies and events.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub weekly_star_levels: u32,
    /// `g_`: gauntlet levels completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub gauntlet_levels: u32,
    /// `gdemon_`: the gauntlet version of `demon_`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub gauntlet_demon_entries: u32,
    /// `gstar_`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub gauntlet_star_levels: u32,
    /// `e_`: added with 2.2 event levels; meaning not confirmed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub event_entries: u32,
    /// Keys with a prefix this parser does not know.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub other_keys: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OfficialLevelEntry {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 2147483647)))]
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["stereo_madness", "back_on_track", "polargeist", "dry_out", "base_after_base", "cant_let_go", "jumper", "time_machine", "cycles", "xstep", "clutterfunk", "theory_of_everything", "electroman_adventures", "clubstep", "electrodynamix", "hexagon_force", "blast_processing", "theory_of_everything_2", "geometrical_dominator", "deadlocked", "fingerdash", "dash", "explorers", "the_seven_seas", "viking_arena", "airborne_robots", "payload", "beast_mode", "machina", "years", "frontlines", "space_pirates", "striker", "embers", "round_1", "monster_dance_off", "the_challenge", "press_start", "nock_em", "power_trip", "the_tower", "the_sewers", "the_cellar", "the_secret_hollow"])))]
    pub name: Option<&'static str>,
    pub platformer: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub attempts: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub jumps: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub normal_percent: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub practice_percent: i64,
    /// `GS_10`: percent up to which mana orbs were paid out.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub orb_percent: Option<i64>,
    /// `k107`: best Tower time, milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub best_time_ms: Option<i64>,
    /// `unique_<id>_<1..3>` keys.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub coins: u32,
    /// `GS_completed` `n_<id>`.
    pub completed: bool,
    /// `k88`: new best runs that led to the record.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub record_steps: Option<u32>,
    /// `k88` steps add up to `normalPercent` or to the leaderboard record.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_steps_match: Option<bool>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LevelGroup {
    /// Entries in the dict, before the list cap.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub count: u32,
    /// Sum of `attempts` over all entries.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub attempts: i64,
    /// Sum of `jumps` over all entries.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub jumps: i64,
    #[cfg_attr(feature = "schemas", schemars(length(max = 5000)))]
    pub levels: Vec<PlayedLevel>,
}

/// `GS_3` (verified) and `GS_4` (not yet verified) keys `<level>_<n>`.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct UserCoins {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub verified: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub pending: u32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapPacks {
    /// `GS_completed` `pack_<id>`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub completed_ids: Vec<i64>,
    /// `GS_5` stars of the completed packs.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub stars_earned: i64,
    /// `GS_5` entries: star values the game keeps for every pack it has
    /// seen, completed or not.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub known_packs: u32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Gauntlets {
    /// `GS_21` keys `g_<id>`: gauntlets whose chest was opened.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub completed: Vec<GauntletEntry>,
    /// `GS_32`: gauntlets unlocked (some start locked).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub unlocked_ids: Vec<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GauntletEntry {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub id: i64,
    /// gd-docs `gauntlet.md` (MIT); newer gauntlets have no name there.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 32)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievements {
    /// Entries at 100 percent.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub unlocked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub in_progress: u32,
    /// `reportedAchievements`, ids without the `geometry.ach.` prefix.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub list: Vec<Achievement>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9._-]{1,64}$"))
    )]
    pub id: String,
    /// Progress, clamped to 100: counting achievements (stars, user coins)
    /// keep growing past their goal in the save.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub percent: i64,
    /// How it is earned (gd-docs `achievement.md`, MIT).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 200)))]
    pub description: Option<&'static str>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Icons {
    pub selected: SelectedIcons,
    /// `valueKeeper` unlock keys per kind.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub unlocked: Vec<IconUnlocks>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SelectedIcons {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub cube: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub ship: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub ball: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub ufo: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub wave: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub robot: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub spider: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub swing: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub jetpack: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub death_effect: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub trail: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub ship_fire: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub color_1: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub color_2: i64,
    /// -1 when the glow follows the secondary color.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 10000)))]
    pub glow_color: i64,
    pub glow: bool,
    /// `playerIconType`: the form shown on the profile.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub icon_type: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IconUnlocks {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["cube", "ship", "ball", "ufo", "wave", "robot", "spider", "swing", "jetpack", "death_effect", "trail", "ship_fire", "color", "color_2"])))]
    pub kind: &'static str,
    /// Icons of this kind in the current game.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub total: u32,
    /// Icons the save shows as owned. Icons granted by default and icons
    /// the game unlocks from achievement progress alone are not stored.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub count: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 10000)))]
    pub icons: Vec<OwnedIcon>,
}

/// Icons have no names in the game; the kit shows them by number.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OwnedIcon {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub id: u32,
    /// `valueKeeper` unlock key (achievement, path and vault unlocks).
    pub unlock_flag: bool,
    /// Bought in a shop (`GS_6`).
    pub bought: bool,
    /// Paid out by an opened chest.
    pub chest_reward: bool,
    /// How the game hands this icon out, per the Geometry Dash Wiki "Icons"
    /// page.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["achievement", "shop", "chest", "gauntlet", "path", "vault", "default", "not_yet_obtainable"])))]
    pub source: Option<&'static str>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quests {
    /// `GS_12`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub active: Vec<Quest>,
    /// `GS_15`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub upcoming: Vec<Quest>,
    /// `GS_14` keys starting `c`: quest rewards claimed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub claimed: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub claimed_diamonds: i64,
    /// `GS_14` keys starting `d`: daily levels whose diamonds were paid.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub daily_level_rewards: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub daily_level_diamonds: i64,
}

/// `GJChallengeItem` (gd-docs `quests.md`).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quest {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["orbs", "coins", "stars"])))]
    pub kind: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub progress: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub goal: i64,
    /// Diamonds.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub reward: i64,
    /// 1 top, 2 middle, 3 bottom.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub position: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChestGroup {
    /// `GS_11` type 1 (`daily_small`, 4 hour) and 2 (`daily_large`, 24
    /// hour); `GS_19` treasure room; `GS_25` weekly demons; `GS_31` event
    /// levels; `GS_22` Geometry Dash World ad chests (plain orb counts);
    /// `GS_21` split into gauntlet (`g_`), secret code (`o_secret_`), timely
    /// (`d<id>`) and special (four digits) chests.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["daily_small", "daily_large", "treasure_room", "weekly", "event", "world_ad", "gauntlet", "secret_code", "timely", "special"])))]
    pub group: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub opened: u32,
    pub rewards: RewardTotals,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SpecialChest {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["the_challenge", "demon_guardian", "chamber_of_time", "treasure_room_50_keys", "treasure_room_100_keys", "treasure_room_200_keys", "youtube", "twitter", "facebook", "twitch", "discord", "free_version_ad", "zolguroth", "help_button", "reddit"])))]
    pub name: Option<&'static str>,
}

/// What a group of chests paid out (`GJRewardObject` item types).
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RewardTotals {
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub orbs: i64,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub diamonds: i64,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub demon_keys: i64,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub gold_keys: i64,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub shards: i64,
    /// Icons, colors and other unlocks.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub items: u32,
}

/// `GS_27` keys `lr_<list>`: diamonds from level list rewards.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ListRewards {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub claimed: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub diamonds: i64,
}

/// `GS_6`: shop purchases `<item>_<type>` with their price.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shop {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub purchases: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub spent: i64,
    #[cfg_attr(feature = "schemas", schemars(length(max = 2000)))]
    pub items: Vec<Purchase>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Purchase {
    /// `GS_6` key: the shop listing.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65535)))]
    pub listing_id: i64,
    /// Price paid (orbs, or diamond shards in the diamond shop).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub price: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["shopkeeper", "scratch", "potbor", "mechanic", "diamond", "paths"])))]
    pub shop: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["cube", "color", "color_2", "ship", "ball", "ufo", "wave", "robot", "spider", "trail", "death_effect", "special_item", "swing", "jetpack", "ship_fire"])))]
    pub unlock_kind: Option<&'static str>,
    /// Icon number, or special item id.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub unlock_id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["master_emblem", "path_of_fire", "path_of_ice", "path_of_poison", "path_of_shadow", "path_of_lava", "path_of_earth", "path_of_blood", "path_of_metal", "path_of_light", "path_of_souls", "music_unlocker", "robot_animation_slow", "robot_animation_fast", "spider_animation_fast", "music_customizer"])))]
    pub special_item: Option<&'static str>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Secrets {
    /// `unlockValueKeeper` flags that are set.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64), extend("items" = {"enum": ["the_challenge_unlocked", "glubfub_hint_1", "glubfub_hint_2", "the_challenge_completed", "treasure_room_unlocked", "chamber_of_time_unlocked", "chamber_of_time_discovered", "master_emblem_shown", "gatekeeper_dialog", "scratch_dialog", "secret_shop_unlocked", "demon_guardian_dialog", "demon_guardian_freed", "demon_key_1", "demon_key_2", "demon_key_3", "shopkeeper_dialog", "world_online_levels", "demon_guardian_discovered", "community_shop_unlocked", "potbor_dialog", "youtube_chest_unlocked", "facebook_chest_unlocked", "twitter_chest_unlocked", "explorers_unlocked", "twitch_chest_unlocked", "discord_chest_unlocked", "clicked_the_tower", "entered_the_tower", "accepted_terms_of_service", "zolguroth_encountered", "reddit_chest_unlocked", "tower_floor_1_completed", "diamond_shop_unlocked", "mechanic_unlocked", "mechanic_dialog", "diamond_shopkeeper_dialog"]})))]
    pub unlocked: Vec<&'static str>,
    /// Other set `ugv_` ids.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub other_unlock_ids: Vec<i64>,
}

/// Counts only: the entries hold other players' ids.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Community {
    /// `GLM_06`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub followed_creators: u32,
    /// `GLM_12`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub liked_items: u32,
    /// `GLM_13`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub rated_levels: u32,
    /// `GLM_15`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub rated_demons: u32,
    /// `GLM_14`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub reported_levels: u32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Library {
    /// `GLM_18`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub saved_level_folders: u32,
    /// `GLM_19`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub created_level_folders: u32,
    /// `GLM_20`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub smart_templates: u32,
    /// `GLM_22`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub favorite_lists: u32,
    /// `MDLM_001`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub downloaded_songs: u32,
    /// `customObjectDict`: editor custom objects.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub custom_objects: u32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// `bootups`: times the game was started.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub bootups: i64,
    pub rated_game: bool,
    /// `hasRP`: 1 moderator, 2 elder moderator.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub moderator: i64,
    pub clicked_editor: bool,
    pub clicked_practice: bool,
    pub clicked_garage: bool,
    pub show_progress_bar: bool,
    pub show_song_markers: bool,
    /// `resolution`: gd-docs enum, 0 for native.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 64)))]
    pub resolution: Option<i64>,
    /// `resolution` as width x height (gd-docs `enums.md`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[0-9]{3,4}x[0-9]{3,4}$"))
    )]
    pub resolution_size: Option<&'static str>,
    /// `texQuality`: 0 auto, 1 low, 2 medium, 3 high.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub texture_quality: Option<i64>,
    /// `customFPSTarget`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub fps_target: Option<f64>,
    /// `valueKeeper` `gv_<id>` options that are on.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub game_variables: Vec<GameVariable>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameVariable {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub id: u32,
    /// gd-docs `gv.md` (MIT).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IdValue {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub id: i64,
    pub value: i64,
}

/// Invariants a hand edit tends to break. Counts "from records" are rebuilt
/// from the per-level keys that paid them, the way the game adds them up.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    /// Mana orbs on hand never exceed orbs collected in levels (stat 22)
    /// plus orbs paid by chests.
    pub orbs_within_earned: bool,
    /// Stat 22 plus chest orbs minus orbs on hand: what the shops and paths
    /// took. Negative only in edited saves.
    #[cfg_attr(feature = "schemas", schemars(range(min = -9007199254740991i64, max = 9007199254740991i64)))]
    pub orbs_spent: i64,
    /// Every shard count is at most 100.
    pub shards_within_cap: bool,
    /// Stat 3 equals the `n_` keys.
    pub official_levels_match: bool,
    /// Official demons completed plus `demon_`/`gdemon_` keys whose `GS_9`
    /// stars are 10 plus `ddemon_` keys whose `GS_17` stars are 10.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub demons_from_records: i64,
    /// Stat 5 equals `demonsFromRecords`.
    pub demons_match: bool,
    /// Official insane levels completed plus star keys whose recorded stars
    /// are 8 or 9.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub insane_from_records: i64,
    /// Stat 42 equals `insaneFromRecords`.
    pub insane_levels_match: bool,
    /// Stat 7 equals the `pack_` keys.
    pub map_packs_match: bool,
    /// Stat 8 equals the `unique_` coin keys plus map pack coins.
    pub secret_coins_match: bool,
    /// Stat 12 equals the `GS_3` coin keys.
    pub user_coins_match: bool,
    /// Stat 40 equals the `g_` keys in `GS_21`.
    pub gauntlets_match: bool,
    /// Stat 41 equals the `GS_27` keys.
    pub list_rewards_match: bool,
    /// `GS_20` equals stat 22 divided by 500.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub demon_keys_match: Option<bool>,
    /// Stars of `star_`/`gstar_` (`GS_9`, or the official table),
    /// `dstar_` (`GS_17`) and `pack_` (`GS_5`) keys.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub stars_from_records: i64,
    /// Star keys with no recorded value (level deleted from the cache, or a
    /// spin-off level whose payout is not known).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub star_records_missing: u32,
    /// Stats 6 plus 28 (stars and moons) equal `starsFromRecords`; `None`
    /// when records are missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stars_match: Option<bool>,
    /// Levels whose `k87` leaderboard seed does not match its record.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub invalid_leaderboard_seeds: u32,
    /// Official level coin keys for levels or coins that do not exist.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub unknown_official_coins: u32,
}

pub fn read(file: &SaveFile, root: &Dict<'_>) -> Option<Profile> {
    // A dict without any of the game manager's own keys is not a profile.
    let known = [
        "GS_value",
        "valueKeeper",
        "GLM_01",
        "binaryVersion",
        "playerFrame",
    ];
    if !known.iter().any(|key| root.has(key)) {
        return None;
    }
    let empty = Dict::default();
    let stat_dict = root.dict("GS_value").unwrap_or(&empty);
    let completed_dict = root.dict("GS_completed").unwrap_or(&empty);

    let mut raw_stats: BTreeMap<i64, i64> = BTreeMap::new();
    let mut official_coin_keys: BTreeSet<(i64, i64)> = BTreeSet::new();
    let mut secret_coins = SecretCoins {
        official_level_coins: 0,
        scroll_coin: false,
        vault_coin: false,
        glubfub_coin: false,
        other_keys: 0,
        map_pack_coins: 0,
    };
    let mut unknown_official_coins = 0u32;
    let mut coin_keys = 0i64;
    for (key, node) in stat_dict.iter() {
        let Ok(key) = std::str::from_utf8(key) else {
            continue;
        };
        if let Some(rest) = key.strip_prefix("unique_") {
            if !node.as_flag() {
                continue;
            }
            coin_keys += 1;
            match rest {
                "secret04" => secret_coins.scroll_coin = true,
                "secret06" => secret_coins.vault_coin = true,
                "secretB03" => secret_coins.glubfub_coin = true,
                _ => match rest
                    .split_once('_')
                    .map(|(level, coin)| (level.parse(), coin.parse()))
                {
                    Some((Ok(level), Ok(coin))) => {
                        if tables::official_level(level).is_some() && (1..=3).contains(&coin) {
                            official_coin_keys.insert((level, coin));
                        } else {
                            unknown_official_coins += 1;
                        }
                    }
                    _ => secret_coins.other_keys += 1,
                },
            }
            continue;
        }
        if let (Ok(id), Some(value)) = (key.parse::<i64>(), node.as_int()) {
            raw_stats.insert(id, value);
        }
    }
    secret_coins.official_level_coins = official_coin_keys.len() as u32;
    let stat = |id: i64| raw_stats.get(&id).copied().unwrap_or(0);
    let stat_key = |key: &str| key.parse::<i64>().map_or(0, stat);

    let stats = Stats {
        jumps: stat(1),
        attempts: stat(2),
        completed_official_levels: stat(3),
        completed_online_levels: stat(4),
        demons: stat(5),
        stars: stat(6),
        completed_map_packs: stat(7),
        secret_coins: stat(8),
        menu_icons_destroyed: stat(9),
        liked_levels: stat(10),
        rated_levels: stat(11),
        user_coins: stat(12),
        diamonds: stat(13),
        orbs: stat(14),
        completed_daily_levels: stat(15),
        demon_keys: stat(21),
        total_orbs: stat(22),
        moons: stat(28),
        diamond_shards: stat(29),
        completed_gauntlets: stat(40),
        list_rewards: stat(41),
        completed_insane_levels: stat(42),
        gold_keys: stat(43),
        demon_keys_earned: root.int("GS_20"),
    };
    let shard = |slug: &str| {
        tables::ELEMENTS
            .iter()
            .find(|element| element.slug == slug)
            .map_or(0, |element| stat_key(element.shard_stat))
    };
    let shards = Shards {
        fire: shard("fire"),
        ice: shard("ice"),
        poison: shard("poison"),
        shadow: shard("shadow"),
        lava: shard("lava"),
        earth: shard("earth"),
        blood: shard("blood"),
        metal: shard("metal"),
        light: shard("light"),
        soul: shard("soul"),
    };
    let other_stats = raw_stats
        .iter()
        .filter(|(id, _)| {
            !tables::NAMED_STATS
                .iter()
                .any(|named| named.parse() == Ok(**id))
        })
        .take(64)
        .map(|(id, value)| IdValue {
            id: *id,
            value: *value,
        })
        .collect();

    let completion = completion(completed_dict);
    let completed_keys: BTreeSet<&[u8]> = completed_dict.iter().map(|(key, _)| key).collect();

    // `GS_21` mixes gauntlet, secret code, timely and one-off chests.
    let misc = root.dict("GS_21").unwrap_or(&empty);
    let mut gauntlets = Gauntlets::default();
    let mut special_chests = Vec::new();
    let mut secret_code_ids = Vec::new();
    for (key, _) in misc.items() {
        let Ok(key) = std::str::from_utf8(key) else {
            continue;
        };
        if let Some(id) = key.strip_prefix("g_").and_then(|id| id.parse().ok()) {
            push_capped(
                &mut gauntlets.completed,
                GauntletEntry {
                    id,
                    name: catalog::gauntlet(id),
                },
                1000,
            );
        } else if let Some(id) = key.strip_prefix("o_secret_").and_then(|id| id.parse().ok()) {
            push_capped(&mut secret_code_ids, id, 1000);
        } else if key.len() == 4
            && let Ok(id) = key.parse::<i64>()
        {
            push_capped(
                &mut special_chests,
                SpecialChest {
                    id,
                    name: tables::special_chest(id),
                },
                100,
            );
        }
    }
    gauntlets.completed.sort_by_key(|gauntlet| gauntlet.id);
    secret_code_ids.sort_unstable();
    special_chests.sort_by_key(|chest| chest.id);
    if let Some(unlocked) = root.dict("GS_32") {
        gauntlets.unlocked_ids = numeric_keys(unlocked, 1000);
    }

    let active_path = root.int("GS_26");
    let paths = Paths {
        active: tables::ELEMENTS
            .iter()
            .find(|element| Some(element.path_stat) == active_path)
            .map(|element| element.slug),
        list: tables::ELEMENTS
            .iter()
            .map(|element| {
                let progress = stat(element.path_stat);
                PathEntry {
                    path: element.slug,
                    progress,
                    rank: (progress.max(0) / 100).min(10) as u32,
                }
            })
            .collect(),
    };

    let mut chests = Vec::new();
    if let Some(dict) = root.dict("GS_11") {
        chests.push(chest_group("daily_small", dict, |key| {
            key.starts_with(b"1_")
        }));
        chests.push(chest_group("daily_large", dict, |key| {
            key.starts_with(b"2_")
        }));
    }
    for (group, key) in [
        ("treasure_room", "GS_19"),
        ("weekly", "GS_25"),
        ("event", "GS_31"),
        ("world_ad", "GS_22"),
    ] {
        if let Some(dict) = root.dict(key) {
            chests.push(chest_group(group, dict, |_| true));
        }
    }
    if root.has("GS_21") {
        chests.push(chest_group("gauntlet", misc, |key| key.starts_with(b"g_")));
        chests.push(chest_group("secret_code", misc, |key| {
            key.starts_with(b"o_secret_")
        }));
        chests.push(chest_group("timely", misc, |key| {
            key.first() == Some(&b'd')
        }));
        chests.push(chest_group("special", misc, |key| {
            key.len() == 4 && key.iter().all(u8::is_ascii_digit)
        }));
    }
    let chest_orbs: i64 = chests
        .iter()
        .map(|group: &ChestGroup| group.rewards.orbs)
        .sum();

    // Coins of online, timely and gauntlet levels, keyed `<level>_<n>`.
    let verified_coins = root.dict("GS_3").unwrap_or(&empty);
    let pending_coins = root.dict("GS_4").unwrap_or(&empty);
    let mut coins_by_level: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    for dict in [verified_coins, pending_coins] {
        for (key, _) in dict.items() {
            // `<level>_<coin>`, with a third part for timely (`<daily id>`) and
            // gauntlet (`g`) copies of a level.
            let mut parts = key.split(|byte| *byte == b'_');
            if let (Some(level), Some(coin)) = (
                parts.next().and_then(parse_int),
                parts.next().and_then(parse_int),
            ) {
                coins_by_level.entry(level).or_default().insert(coin);
            }
        }
    }
    let user_coins = UserCoins {
        verified: verified_coins.items().count() as u32,
        pending: pending_coins.items().count() as u32,
    };

    let is_completed = |prefix: &str, id: i64| {
        let key = format!("{prefix}{id}");
        completed_keys.contains(key.as_bytes())
    };
    let online_completed = |id: i64| is_completed("c_", id);
    let timely_completed = |id: i64| is_completed("d_", id) || is_completed("c_", id);
    let gauntlet_completed = |id: i64| is_completed("g_", id) || is_completed("c_", id);
    let coins_collected = |id: i64| {
        coins_by_level
            .get(&id)
            .map_or(0, |coins| coins.len().min(3) as u32)
    };
    let mut invalid_seeds = 0u32;
    let mut group = |key: &str, completed: &dyn Fn(i64) -> bool| -> LevelGroup {
        let context = LevelContext {
            completed,
            coins_collected: &coins_collected,
        };
        let group = level_group(root.dict(key), &context);
        for level in &group.levels {
            if let Some(checks) = &level.checks {
                invalid_seeds += u32::from(checks.leaderboard_seed_valid == Some(false));
            }
        }
        group
    };
    let online_levels = group("GLM_03", &online_completed);
    let timely_levels = group("GLM_10", &timely_completed);
    let gauntlet_levels = group("GLM_16", &gauntlet_completed);

    let official_levels = official_levels(root, &official_coin_keys, &completed_keys);

    let records = records(root, completed_dict);
    let map_packs = MapPacks {
        completed_ids: records.pack_ids.clone(),
        stars_earned: records.pack_stars,
        known_packs: count(root.dict("GS_5")),
    };
    secret_coins.map_pack_coins = records.pack_coins;

    let list_dict = root.dict("GS_27").unwrap_or(&empty);
    let list_rewards = ListRewards {
        claimed: list_dict.items().count() as u32,
        diamonds: list_dict
            .items()
            .filter_map(|(_, node)| node.as_int())
            .map(|value| value.max(0))
            .sum(),
    };

    let checks = Checks {
        orbs_within_earned: stats.orbs <= stats.total_orbs.saturating_add(chest_orbs),
        orbs_spent: stats
            .total_orbs
            .saturating_add(chest_orbs)
            .saturating_sub(stats.orbs),
        shards_within_cap: [
            shards.fire,
            shards.ice,
            shards.poison,
            shards.shadow,
            shards.lava,
            shards.earth,
            shards.blood,
            shards.metal,
            shards.light,
            shards.soul,
        ]
        .iter()
        .all(|value| (0..=100).contains(value)),
        official_levels_match: stats.completed_official_levels
            == completion.official_level_ids.len() as i64,
        demons_from_records: records.demons,
        demons_match: stats.demons == records.demons,
        insane_from_records: records.insane,
        insane_levels_match: stats.completed_insane_levels == records.insane,
        map_packs_match: stats.completed_map_packs == map_packs.completed_ids.len() as i64,
        secret_coins_match: stats.secret_coins == coin_keys + i64::from(records.pack_coins),
        user_coins_match: stats.user_coins == i64::from(user_coins.verified),
        gauntlets_match: stats.completed_gauntlets == gauntlets.completed.len() as i64,
        list_rewards_match: stats.list_rewards == i64::from(list_rewards.claimed),
        demon_keys_match: stats
            .demon_keys_earned
            .map(|earned| earned == stats.total_orbs.max(0) / ORBS_PER_DEMON_KEY),
        stars_from_records: records.stars,
        star_records_missing: records.missing,
        stars_match: (records.missing == 0)
            .then(|| stats.stars.saturating_add(stats.moons) == records.stars),
        invalid_leaderboard_seeds: invalid_seeds,
        unknown_official_coins,
    };

    Some(Profile {
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        binary_version: root.int("binaryVersion"),
        logged_in: root.has("GJA_003") || root.has("GJA_005") || root.has("GJA_002"),
        stats,
        shards,
        paths,
        secret_coins,
        completion,
        official_levels,
        online_levels,
        timely_levels,
        gauntlet_levels,
        user_coins,
        map_packs,
        gauntlets,
        achievements: achievements(root.dict("reportedAchievements")),
        icons: icons(root),
        quests: quests(root),
        chests,
        special_chests,
        secret_code_ids,
        reward_markers: count(root.dict("GS_30")),
        list_rewards,
        shop: shop(root.dict("GS_6")),
        secrets: secrets(root.dict("unlockValueKeeper")),
        community: Community {
            followed_creators: count(root.dict("GLM_06")),
            liked_items: count(root.dict("GLM_12")),
            rated_levels: count(root.dict("GLM_13")),
            rated_demons: count(root.dict("GLM_15")),
            reported_levels: count(root.dict("GLM_14")),
        },
        library: Library {
            saved_level_folders: count(root.dict("GLM_18")),
            created_level_folders: count(root.dict("GLM_19")),
            smart_templates: count(root.dict("GLM_20")),
            favorite_lists: count(root.dict("GLM_22")),
            downloaded_songs: count(root.dict("MDLM_001")),
            custom_objects: count(root.dict("customObjectDict")),
        },
        settings: settings(root),
        other_stats,
        checks,
    })
}

fn count(dict: Option<&Dict<'_>>) -> u32 {
    dict.map_or(0, |dict| dict.items().count() as u32)
}

fn push_capped<T>(list: &mut Vec<T>, value: T, cap: usize) {
    if list.len() < cap {
        list.push(value);
    }
}

fn numeric_keys(dict: &Dict<'_>, cap: usize) -> Vec<i64> {
    let mut ids: Vec<i64> = dict
        .items()
        .filter(|(_, node)| node.as_flag() || node.as_dict().is_some())
        .filter_map(|(key, _)| parse_int(key))
        .take(cap)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn completion(dict: &Dict<'_>) -> Completion {
    let mut completion = Completion::default();
    for (key, _) in dict.iter() {
        let Ok(key) = std::str::from_utf8(key) else {
            completion.other_keys += 1;
            continue;
        };
        let Some((prefix, id)) = key.rsplit_once('_') else {
            completion.other_keys += 1;
            continue;
        };
        let Ok(id) = id.parse::<i64>() else {
            completion.other_keys += 1;
            continue;
        };
        match prefix {
            "n" => push_capped(&mut completion.official_level_ids, id, 64),
            "c" => completion.online_levels += 1,
            "demon" => completion.demon_entries += 1,
            "star" => completion.star_levels += 1,
            "d" => completion.timely_levels += 1,
            "ddemon" => completion.timely_demon_entries += 1,
            "dstar" if id >= WEEKLY_ID_OFFSET => completion.weekly_star_levels += 1,
            "dstar" => completion.daily_star_levels += 1,
            "g" => completion.gauntlet_levels += 1,
            "gdemon" => completion.gauntlet_demon_entries += 1,
            "gstar" => completion.gauntlet_star_levels += 1,
            "e" => completion.event_entries += 1,
            // Counted in `MapPacks`.
            "pack" => {}
            _ => completion.other_keys += 1,
        }
    }
    completion.official_level_ids.sort_unstable();
    completion
}

#[derive(Default)]
struct Records {
    stars: i64,
    missing: u32,
    demons: i64,
    insane: i64,
    pack_ids: Vec<i64>,
    pack_stars: i64,
    pack_coins: u32,
}

/// Adds up what the `GS_completed` keys paid, from the star values the game
/// keeps per level (`GS_9`), per timely level (`GS_17`) and per map pack
/// (`GS_5`). The rules follow what `GameStatsManager::completedStarLevel`,
/// `completedDemonLevel` and `completedMapPack` do in the game (read from
/// Geode's bindings and a public decompilation, facts only) and hold on
/// real saves.
fn records(root: &Dict<'_>, completed: &Dict<'_>) -> Records {
    let empty = Dict::default();
    let level_stars = root.dict("GS_9").unwrap_or(&empty);
    let timely_stars = root.dict("GS_17").unwrap_or(&empty);
    let pack_stars = root.dict("GS_5").unwrap_or(&empty);
    let mut records = Records::default();
    for (key, _) in completed.iter().take(MAX_IDS * 10) {
        let Ok(key) = std::str::from_utf8(key) else {
            continue;
        };
        let Some((prefix, id)) = key.rsplit_once('_') else {
            continue;
        };
        let Ok(number) = id.parse::<i64>() else {
            continue;
        };
        match prefix {
            "n" => {
                let difficulty = tables::official_level(number).map(|level| level.difficulty);
                records.demons += i64::from(difficulty == Some("demon"));
                records.insane += i64::from(difficulty == Some("insane"));
            }
            "star" | "gstar" | "dstar" => {
                let recorded = if prefix == "dstar" {
                    timely_stars.int(id)
                } else {
                    level_stars.int(id)
                };
                // Official levels have no `GS_9` entry; their stars are fixed.
                let fixed = (prefix == "star")
                    .then(|| tables::official_level(number).and_then(|level| level.stars))
                    .flatten();
                match (recorded, fixed) {
                    (Some(stars), _) => {
                        records.stars += stars.max(0);
                        records.insane += i64::from((8..=9).contains(&stars));
                    }
                    (None, Some(stars)) => records.stars += i64::from(stars),
                    (None, None) => records.missing += 1,
                }
            }
            "demon" | "gdemon" => {
                records.demons += i64::from(level_stars.int(id).is_some_and(|stars| stars >= 10));
            }
            "ddemon" => {
                records.demons += i64::from(timely_stars.int(id).is_some_and(|stars| stars >= 10));
            }
            "pack" => {
                push_capped(&mut records.pack_ids, number, 1000);
                match pack_stars.int(key) {
                    Some(stars) => {
                        records.stars += stars.max(0);
                        records.pack_stars += stars.max(0);
                        // Demon packs pay 10 stars and two coins.
                        records.pack_coins += if stars >= 10 { 2 } else { 1 };
                    }
                    None => records.missing += 1,
                }
            }
            _ => {}
        }
    }
    records.pack_ids.sort_unstable();
    records
}

fn level_group(dict: Option<&Dict<'_>>, context: &LevelContext<'_>) -> LevelGroup {
    let Some(dict) = dict else {
        return LevelGroup::default();
    };
    let mut group = LevelGroup::default();
    for (_, node) in dict.items() {
        let Some(level) = node.as_dict() else {
            continue;
        };
        group.count += 1;
        let Some(entry) = levels::played_level(level, context) else {
            continue;
        };
        group.attempts += entry.attempts.max(0);
        group.jumps += entry.jumps.max(0);
        push_capped(&mut group.levels, entry, MAX_LEVELS);
    }
    group
        .levels
        .sort_by_key(|level| (level.timely_id.unwrap_or(0), level.id));
    group
}

fn official_levels(
    root: &Dict<'_>,
    coins: &BTreeSet<(i64, i64)>,
    completed: &BTreeSet<&[u8]>,
) -> Vec<OfficialLevelEntry> {
    let empty = Dict::default();
    let saved = root.dict("GLM_01").unwrap_or(&empty);
    let orb_scores = root.dict("GS_10").unwrap_or(&empty);
    let mut by_id: BTreeMap<i64, OfficialLevelEntry> = BTreeMap::new();
    for (_, node) in saved.items().take(64) {
        let Some(level) = node.as_dict() else {
            continue;
        };
        let Some(id) = level.int("k1") else {
            continue;
        };
        let normal_percent = level.int("k19").unwrap_or(0);
        let steps: Option<Vec<i64>> = level.text("k88").map(|text| levels::record_steps(&text));
        let info = tables::official_level(id);
        by_id.insert(
            id,
            OfficialLevelEntry {
                id,
                name: info.map(|info| info.slug),
                platformer: info.is_some_and(|info| info.platformer),
                attempts: level.int("k18").unwrap_or(0),
                jumps: level.int("k36").unwrap_or(0),
                normal_percent,
                practice_percent: level.int("k20").unwrap_or(0),
                orb_percent: None,
                best_time_ms: level.int("k107").filter(|value| *value > 0),
                coins: 0,
                completed: false,
                record_steps: steps.as_ref().map(|steps| steps.len().min(100) as u32),
                record_steps_match: levels::steps_match(
                    steps.as_deref(),
                    normal_percent,
                    level.int("k90"),
                ),
            },
        );
    }
    // Levels with coins or a completion but no saved record still count.
    let extra: BTreeSet<i64> = coins
        .iter()
        .map(|(level, _)| *level)
        .chain(
            tables::OFFICIAL_LEVELS
                .iter()
                .map(|level| level.id)
                .filter(|id| {
                    let key = format!("n_{id}");
                    completed.contains(key.as_bytes())
                }),
        )
        .collect();
    for id in extra {
        by_id.entry(id).or_insert_with(|| {
            let info = tables::official_level(id);
            OfficialLevelEntry {
                id,
                name: info.map(|info| info.slug),
                platformer: info.is_some_and(|info| info.platformer),
                attempts: 0,
                jumps: 0,
                normal_percent: 0,
                practice_percent: 0,
                orb_percent: None,
                best_time_ms: None,
                coins: 0,
                completed: false,
                record_steps: None,
                record_steps_match: None,
            }
        });
    }
    for (id, entry) in &mut by_id {
        entry.coins = coins.iter().filter(|(level, _)| level == id).count() as u32;
        let key = format!("n_{id}");
        entry.completed = completed.contains(key.as_bytes());
        entry.orb_percent = orb_scores.int(&id.to_string());
    }
    by_id.into_values().collect()
}

fn achievements(dict: Option<&Dict<'_>>) -> Achievements {
    let mut result = Achievements::default();
    let Some(dict) = dict else {
        return result;
    };
    for (key, node) in dict.items() {
        let Ok(key) = std::str::from_utf8(key) else {
            continue;
        };
        let id = key.strip_prefix("geometry.ach.").unwrap_or(key);
        if id.is_empty()
            || id.len() > 64
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        {
            continue;
        }
        let percent = node.as_int().unwrap_or(0).clamp(0, 100);
        if percent >= 100 {
            result.unlocked += 1;
        } else {
            result.in_progress += 1;
        }
        push_capped(
            &mut result.list,
            Achievement {
                id: id.to_owned(),
                percent,
                description: catalog::achievement(id),
            },
            MAX_ACHIEVEMENTS,
        );
    }
    result.list.sort_by(|a, b| a.id.cmp(&b.id));
    result
}

fn icons(root: &Dict<'_>) -> Icons {
    let selected = SelectedIcons {
        cube: root.int("playerFrame").unwrap_or(0),
        ship: root.int("playerShip").unwrap_or(0),
        ball: root.int("playerBall").unwrap_or(0),
        ufo: root.int("playerBird").unwrap_or(0),
        wave: root.int("playerDart").unwrap_or(0),
        robot: root.int("playerRobot").unwrap_or(0),
        spider: root.int("playerSpider").unwrap_or(0),
        swing: root.int("playerSwing").unwrap_or(0),
        jetpack: root.int("playerJetpack").unwrap_or(0),
        death_effect: root.int("playerDeathEffect").unwrap_or(0),
        trail: root.int("playerStreak").unwrap_or(0),
        ship_fire: root.int("playerShipStreak").unwrap_or(0),
        color_1: root.int("playerColor").unwrap_or(0),
        color_2: root.int("playerColor2").unwrap_or(0),
        glow_color: root.int("playerColor3").unwrap_or(-1),
        glow: root.flag("playerGlow"),
        icon_type: root.int("playerIconType").unwrap_or(0),
    };
    let mut owned = OwnedIcons::new();
    let empty = Dict::default();
    let keeper = root.dict("valueKeeper").unwrap_or(&empty);
    for (key, node) in keeper.iter() {
        if !node.as_flag() {
            continue;
        }
        let Ok(key) = std::str::from_utf8(key) else {
            continue;
        };
        let found = if let Some(rest) = key.strip_prefix("c1_") {
            Some(("color_2", rest))
        } else {
            tables::ICON_KINDS
                .iter()
                .find(|kind| key.starts_with(kind.prefix))
                .and_then(|kind| Some((kind.slug, key.get(kind.prefix.len()..)?)))
        };
        if let Some((kind, rest)) = found
            && let Ok(id) = rest.parse::<u32>()
        {
            owned.mark(kind, id, |seen| seen.unlock_flag = true);
        }
    }
    // Shop listings that unlock an icon.
    for (key, _) in root.dict("GS_6").unwrap_or(&empty).items() {
        let Some(item) = parse_int(key).and_then(catalog::store_item) else {
            continue;
        };
        if let Some(kind) = tables::unlock_kind(i64::from(item.unlock_type)) {
            owned.mark(kind, item.unlock_id, |seen| seen.bought = true);
        }
    }
    // Icon rewards (`GJRewardObject` item type 9: key 4 the unlock type, key
    // 2 the icon number) in every opened chest.
    for group in ["GS_11", "GS_19", "GS_21", "GS_25", "GS_31"] {
        for (_, chest) in root.dict(group).unwrap_or(&empty).items() {
            let Some(objects) = chest.as_dict().and_then(|chest| chest.dict("3")) else {
                continue;
            };
            for (_, object) in objects.items() {
                let Some(object) = object.as_dict() else {
                    continue;
                };
                if object.int("1") != Some(9) {
                    continue;
                }
                let kind = object.int("4").and_then(tables::unlock_kind);
                let id = object.int("2").and_then(|id| u32::try_from(id).ok());
                if let (Some(kind), Some(id)) = (kind, id) {
                    owned.mark(kind, id, |seen| seen.chest_reward = true);
                }
            }
        }
    }
    Icons {
        selected,
        unlocked: owned.into_list(),
    }
}

/// Owned icons per kind, merged from the three places the save records them.
struct OwnedIcons {
    kinds: Vec<(&'static str, u32, BTreeMap<u32, OwnedIcon>)>,
}

impl OwnedIcons {
    fn new() -> Self {
        let mut kinds: Vec<(&'static str, u32, BTreeMap<u32, OwnedIcon>)> = tables::ICON_KINDS
            .iter()
            .map(|kind| (kind.slug, kind.total, BTreeMap::new()))
            .collect();
        kinds.push(("color_2", 107, BTreeMap::new()));
        OwnedIcons { kinds }
    }

    fn mark(&mut self, kind: &str, id: u32, set: impl Fn(&mut OwnedIcon)) {
        let Some((slug, _, icons)) = self.kinds.iter_mut().find(|(slug, _, _)| *slug == kind)
        else {
            return;
        };
        if icons.len() >= 10000 && !icons.contains_key(&id) {
            return;
        }
        let icon = icons.entry(id).or_insert_with(|| OwnedIcon {
            id,
            unlock_flag: false,
            bought: false,
            chest_reward: false,
            source: catalog::icon_source(slug, id),
        });
        set(icon);
    }

    fn into_list(self) -> Vec<IconUnlocks> {
        self.kinds
            .into_iter()
            .map(|(kind, total, icons)| IconUnlocks {
                kind,
                total,
                count: icons.len() as u32,
                icons: icons.into_values().collect(),
            })
            .collect()
    }
}

fn quest_list(dict: Option<&Dict<'_>>) -> Vec<Quest> {
    let Some(dict) = dict else {
        return Vec::new();
    };
    dict.items()
        .filter_map(|(_, node)| node.as_dict())
        .take(MAX_QUESTS)
        .map(|quest| Quest {
            kind: match quest.int("1") {
                Some(1) => Some("orbs"),
                Some(2) => Some("coins"),
                Some(3) => Some("stars"),
                _ => None,
            },
            progress: quest.int("2").unwrap_or(0),
            goal: quest.int("3").unwrap_or(0),
            reward: quest.int("4").unwrap_or(0),
            position: quest.int("8").unwrap_or(0),
        })
        .collect()
}

fn quests(root: &Dict<'_>) -> Quests {
    let mut quests = Quests {
        active: quest_list(root.dict("GS_12")),
        upcoming: quest_list(root.dict("GS_15")),
        ..Quests::default()
    };
    quests.active.sort_by_key(|quest| quest.position);
    quests.upcoming.sort_by_key(|quest| quest.position);
    if let Some(claimed) = root.dict("GS_14") {
        for (key, node) in claimed.items() {
            let value = node.as_int().unwrap_or(0).max(0);
            match key.first() {
                Some(b'c') => {
                    quests.claimed += 1;
                    quests.claimed_diamonds += value;
                }
                Some(b'd') => {
                    quests.daily_level_rewards += 1;
                    quests.daily_level_diamonds += value;
                }
                _ => {}
            }
        }
    }
    quests
}

/// Counts the chests of one group and sums every `GJRewardObject` (`kCEK` 9)
/// they hold. A chest is a `GJRewardItem` (`kCEK` 8) whose key `3` holds the
/// objects; world ad chests are plain orb counts.
fn chest_group(group: &'static str, dict: &Dict<'_>, wanted: impl Fn(&[u8]) -> bool) -> ChestGroup {
    let mut opened = 0u32;
    let mut totals = RewardTotals::default();
    for (_, node) in dict
        .items()
        .filter(|(key, _)| wanted(key))
        .take(MAX_ITEMS * 10)
    {
        opened += 1;
        match node {
            Node::Dict(chest) => {
                let objects = chest.dict("3");
                for (_, object) in objects.into_iter().flat_map(|objects| objects.items()) {
                    let Some(object) = object.as_dict() else {
                        continue;
                    };
                    let amount = object.int("3").unwrap_or(0).max(0);
                    match object.int("1").and_then(tables::reward_item) {
                        Some("orbs") => totals.orbs += amount,
                        Some("diamonds") => totals.diamonds += amount,
                        Some("demon_key") => totals.demon_keys += amount,
                        Some("gold_key") => totals.gold_keys += amount,
                        Some("icon") => totals.items += 1,
                        Some(kind) if kind.ends_with("_shard") => totals.shards += amount,
                        _ => totals.items += 1,
                    }
                }
            }
            other => totals.orbs += other.as_int().unwrap_or(0).max(0),
        }
    }
    ChestGroup {
        group,
        opened,
        rewards: totals,
    }
}

fn shop(dict: Option<&Dict<'_>>) -> Shop {
    let mut shop = Shop::default();
    let Some(dict) = dict else {
        return shop;
    };
    for (key, node) in dict.items() {
        let price = node.as_int().unwrap_or(0);
        shop.purchases += 1;
        shop.spent += price.max(0);
        let Some(listing_id) = parse_int(key).filter(|id| (0..=65535).contains(id)) else {
            continue;
        };
        let item = catalog::store_item(listing_id);
        let unlock_kind = item
            .as_ref()
            .and_then(|item| tables::unlock_kind(i64::from(item.unlock_type)));
        push_capped(
            &mut shop.items,
            Purchase {
                listing_id,
                price,
                shop: item.as_ref().map(|item| item.shop),
                unlock_kind,
                unlock_id: item.as_ref().map(|item| item.unlock_id),
                special_item: item
                    .as_ref()
                    .filter(|_| unlock_kind == Some("special_item"))
                    .and_then(|item| tables::special_item(item.unlock_id)),
            },
            MAX_ITEMS,
        );
    }
    shop.items.sort_by_key(|item| item.listing_id);
    shop
}

fn secrets(dict: Option<&Dict<'_>>) -> Secrets {
    let mut secrets = Secrets::default();
    let Some(dict) = dict else {
        return secrets;
    };
    for (key, node) in dict.items() {
        if !node.as_flag() {
            continue;
        }
        let Ok(key) = std::str::from_utf8(key) else {
            continue;
        };
        if let Some((_, name)) = tables::UNLOCK_FLAGS.iter().find(|(flag, _)| *flag == key) {
            push_capped(&mut secrets.unlocked, *name, 64);
        } else if let Some(id) = key.strip_prefix("ugv_").and_then(|id| id.parse().ok()) {
            push_capped(&mut secrets.other_unlock_ids, id, 64);
        }
    }
    secrets.other_unlock_ids.sort_unstable();
    secrets
}

fn settings(root: &Dict<'_>) -> Settings {
    let mut ids: Vec<u32> = root
        .dict("valueKeeper")
        .into_iter()
        .flat_map(|keeper| keeper.iter())
        .filter(|(_, node)| node.as_flag())
        .filter_map(|(key, _)| {
            std::str::from_utf8(key)
                .ok()?
                .strip_prefix("gv_")?
                .parse()
                .ok()
        })
        .take(1000)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let game_variables = ids
        .into_iter()
        .map(|id| GameVariable {
            id,
            name: catalog::game_variable(id),
        })
        .collect();
    Settings {
        bootups: root.int("bootups").unwrap_or(0),
        rated_game: root.flag("hasRatedGame"),
        moderator: root.int("hasRP").unwrap_or(0),
        clicked_editor: root.flag("clickedEditor"),
        clicked_practice: root.flag("clickedPractice"),
        clicked_garage: root.flag("clickedGarage"),
        show_progress_bar: root.flag("showProgressBar"),
        show_song_markers: root.flag("showSongMarkers"),
        resolution: root.int("resolution"),
        resolution_size: root.int("resolution").and_then(catalog::resolution),
        texture_quality: root.int("texQuality"),
        fps_target: root.float("customFPSTarget"),
        game_variables,
    }
}
