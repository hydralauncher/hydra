//! Cuphead and The Delicious Last Course (Steam 268910).
//!
//! The game keeps three slots, `cuphead_player_data_v1_slot_{0,1,2}.sav` in
//! `%AppData%/Cuphead`. Each file is Unity `JsonUtility` output of the game's
//! `PlayerData` class: plain UTF-8 JSON, no compression, no encryption, no
//! checksum and no version field. One string inside it, `dialoguerState`, is
//! the Dialoguer plugin's global variables as UTF-16-declared XML.
//!
//! The format knowledge comes from these public sources (facts only, no code
//! copied):
//! - Decompiled game classes `PlayerData`, `Level`, `LevelScoringData`,
//!   `MapDifficultySelectStartUI` and the map NPCs in
//!   github.com/EKQRCalamity/Assemblies-Unity-Games (`Cuphead/`, no license):
//!   field meanings, enum values, how best grade and best time are kept, the
//!   completion formulas and the shop prices.
//! - github.com/GeopJr/DrKahls-Time-Machine (Unlicense) and
//!   github.com/myekul/cuphead-save-editor (no license): field names and item
//!   names.
//! - Steam's public achievement list for app 268910 (community stats page and
//!   `GetGlobalAchievementPercentagesForApp`): achievement API names, titles
//!   and order.
//!
//! Steam emulator installs also carry the game's Steam stats and achievements
//! in the emulator's own files; `emulator.rs` reads those into a separate
//! `steamEmulator` block, because they are not part of the save.
//!
//! The game writes `grade` and `bestTime` together: a win replaces both when
//! its grade beats the stored one, and only the time when the grade ties and
//! the time is faster. So `bestTimeMs` is the fastest clear among the clears
//! that earned the best grade, not the fastest clear overall, and the save
//! never says on which difficulty that clear was played.

mod emulator;
mod tables;

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::Value;

use crate::{Game, SaveFile};
use tables::{Isle, Kind, LevelInfo};

pub const GAME: Game = Game {
    slug: "cuphead",
    contract_version: 1,
    steam_app_ids: &["268910"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Real slots are about 30 to 40 KiB; anything far bigger is not a save.
const MAX_SAVE_BYTES: u64 = 4 * 1024 * 1024;
/// Caps every list we walk so a hostile file cannot blow up the document.
const MAX_LIST: usize = 256;
/// No clear lasts a day; longer stored times are not real.
const MAX_TIME_SECONDS: f64 = 86_400.0;
const MAX_DIALOGUE_VALUES: usize = 256;
const FILE_PREFIX: &str = "cuphead_player_data_v1_slot_";

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 3)))]
    pub slots: Vec<Slot>,
    /// Not from the save: the game's Steam stats and achievements as a Steam
    /// emulator keeps them, one entry per emulator folder. A real Steam install
    /// keeps these on Steam's servers, so only emulator installs have them, and
    /// the player can edit them freely.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub steam_emulator: Vec<emulator::EmulatorFolder>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// 0, 1 or 2, from the file name.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub slot: u8,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// The save holds no timestamp of its own; this is the file's.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// A slot the player never started: nothing played, no coins, no money.
    pub empty: bool,
    pub format: Format,
    pub player_one_is_mugman: bool,
    pub completion: Completion,
    pub progress: Progress,
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub isles: Vec<IsleSummary>,
    /// Only the levels with any state; the rest are untouched defaults.
    #[cfg_attr(feature = "schemas", schemars(length(max = 70)))]
    pub levels: Vec<LevelEntry>,
    pub coins: Coins,
    pub player_one: PlayerState,
    pub player_two: PlayerState,
    pub world: World,
    pub djimmi: Djimmi,
    pub unlocks: Unlocks,
    /// Tutorial pop-ups the game still has queued (`shouldShow*Tooltip`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 8), extend("items" = {"enum": ["shopkeep", "turtle", "canteen", "fork", "king_dice", "mausoleum", "boatman", "chalice"]})))]
    pub pending_tooltips: Vec<&'static str>,
    pub dialogue: Dialogue,
    pub checks: Checks,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Format {
    /// `coinManager.hasMigratedCoins`: false only for a slot that a version
    /// with the coin migration has not loaded yet.
    pub has_migrated_coins: bool,
    /// Whether any field added with The Delicious Last Course is present.
    pub dlc_fields_present: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 70)))]
    pub level_entries: u32,
    /// 43 for every slot written by a current version.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 43)))]
    pub dialogue_float_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub unknown_key_count: u32,
}

/// The game's own completion screen percentages.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Completion {
    /// `PlayerData.GetCompletionPercentage`, 0 to 200 (100 at Regular, 200
    /// with everything on Expert).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200), extend("multipleOf" = 0.5)))]
    pub base_percent: f64,
    /// `PlayerData.GetCompletionPercentageDLC`, 0 to 100.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100), extend("multipleOf" = 0.5)))]
    pub dlc_percent: f64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub tutorial_completed: bool,
    pub plane_tutorial_completed: bool,
    pub chalice_tutorial_completed: bool,
    /// Expert unlocked for the base game (set by beating the Devil).
    pub expert_unlocked: bool,
    /// Expert unlocked for Inkwell Isle IV (set by beating Chef Saltbaker).
    pub dlc_expert_unlocked: bool,
    /// Isle I-III bosses beaten on Regular or Expert, 0 to 17.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 17)))]
    pub soul_contracts: u32,
    /// Inkwell Isle IV bosses beaten on Regular or Expert, 0 to 5.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub dlc_ingredients: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 19)))]
    pub bosses_defeated: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub dlc_bosses_defeated: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 25)))]
    pub expert_bosses_defeated: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub mini_bosses_defeated: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub run_and_guns_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub kings_leap_champions_defeated: u32,
    pub king_dice_defeated: bool,
    pub devil_defeated: bool,
    pub saltbaker_defeated: bool,
    pub angel_and_demon_defeated: bool,
    /// Steam stat `ARanks`: Isle I-III bosses, King Dice, the Devil and the
    /// six run 'n guns with A- or better, 0 to 25.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 25)))]
    pub a_rank_or_better: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 38)))]
    pub s_ranks: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub p_ranks: u32,
    /// Mausoleum rewards Player 1 owns, 0 to 3.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub mausoleums_completed: u32,
    /// Bosses Player 1 beat as Ms. Chalice, 0 to 25.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 25)))]
    pub chalice_bosses_player_one: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 25)))]
    pub chalice_bosses_player_two: u32,
    pub has_made_first_purchase: bool,
    pub has_unlocked_first_super: bool,
    pub has_beaten_any_boss_on_simple: bool,
    pub has_beaten_any_dlc_boss_on_simple: bool,
    pub has_unlocked_boatman: bool,
    pub has_talked_to_chalice_fan: bool,
    pub graveyard_puzzle_complete: bool,
    /// The random answer of the graveyard puzzle, three grave indices 0 to 7.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3), inner(range(min = 0, max = 7)), extend("uniqueItems" = true)))]
    pub graveyard_puzzle_order: Vec<i64>,
    pub relic_player_one: Relic,
    pub relic_player_two: Relic,
    /// Failed tries at the current King's Leap champion; reset on a win.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub kings_leap_attempt_counter: i64,
    pub kings_leap_current_zone: Named,
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub kings_leap_used_zones: Vec<Named>,
}

/// The Broken Relic charm's growth (`CharmCurse`).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Relic {
    /// Points from bosses won with it equipped.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 76)))]
    pub points: i64,
    /// 0 to 4, 4 being the Divine Relic; absent until the Angel and Demon
    /// fight is won.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub level: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IsleSummary {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["inkwell_isle_1", "inkwell_isle_2", "inkwell_isle_3", "inkwell_hell", "inkwell_isle_4"])))]
    pub isle: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub bosses: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub bosses_defeated: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub bosses_regular_or_expert: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub bosses_expert: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub bosses_a_rank_or_better: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub bosses_s_rank: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub run_and_guns: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub run_and_guns_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub run_and_guns_p_rank: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LevelEntry {
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["tutorial", "plane_tutorial", "elder_kettle_house", "the_root_pack", "goopy_le_grande", "hilda_berg", "cagney_carnation", "ribby_and_croaks", "forest_follies", "treetop_trouble", "baroness_von_bon_bon", "beppi_the_clown", "djimmi_the_great", "grim_matchstick", "wally_warbles", "funfair_fever", "funhouse_frazzle", "rumor_honeybottoms", "captain_brineybeard", "sally_stageplay", "werner_werman", "dr_kahls_robot", "cala_maria", "phantom_express", "perilous_piers", "rugged_ridge", "die_house", "king_dice", "tipsy_troop", "chips_bettigan", "mr_wheezy", "pip_and_dot", "hopus_pocus", "phear_lap", "pirouletta", "mangosteen", "mr_chimes", "the_devil", "mausoleum", "chalice_tutorial", "saltbakers_kitchen", "glumstone_the_giant", "moonshine_mob", "the_howling_aces", "mortimer_freeze", "esther_winchester", "chef_saltbaker", "kings_leap", "the_pawns", "the_knight", "the_bishop", "the_rook", "the_queen", "angel_and_demon", "test", "flying_test", "bat", "airship_jelly", "airship_stork", "airship_crab", "airship_clam", "dice_palace_card", "dice_palace_test", "dice_palace_pachinko", "dice_palace_light", "retro_arcade", "tower_of_power", "chess_bold_a", "chess_bold_b", "chess_king"])))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["tutorial", "boss", "run_and_gun", "mini_boss", "mausoleum", "chess", "secret_boss", "hub", "unused"])))]
    pub kind: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["inkwell_isle_1", "inkwell_isle_2", "inkwell_isle_3", "inkwell_hell", "inkwell_isle_4"])))]
    pub isle: Option<&'static str>,
    pub plane: bool,
    pub dlc: bool,
    pub played: bool,
    pub completed: bool,
    pub completed_as_chalice_player_one: bool,
    pub completed_as_chalice_player_two: bool,
    /// Best grade ever earned on the level, over every difficulty.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["d_minus", "d", "d_plus", "c_minus", "c", "c_plus", "b_minus", "b", "b_plus", "a_minus", "a", "a_plus", "s", "p"])))]
    pub grade: Option<&'static str>,
    /// Highest difficulty ever beaten (run 'n guns always play as regular).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["simple", "regular", "expert"])))]
    pub difficulty_beaten: Option<&'static str>,
    /// In-game time of the fastest clear with the best grade, in
    /// milliseconds (the game keeps a float of seconds).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 86400000)))]
    pub best_time_ms: Option<u64>,
    pub relic_player_one: bool,
    pub relic_player_two: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub music_playlist: Option<i64>,
    /// Run 'n gun coins collected (0 to 5), from the game's per-level flags.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 5)))]
    pub coins: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Coins {
    /// Distinct coins collected.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 56)))]
    pub collected: u32,
    /// Base game coins, 0 to 40 (what the completion screen counts).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 40)))]
    pub base: u32,
    /// DLC coins, 0 to 16.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16)))]
    pub dlc: u32,
    /// Base game world-map coins, 0 to 9.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub base_map: u32,
    /// Inkwell Isle IV map coins, 0 to 4.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub dlc_map: u32,
    /// Coins inside levels (run 'n guns, tutorials, King's Leap).
    #[cfg_attr(feature = "schemas", schemars(length(min = 13, max = 13)))]
    pub levels: Vec<LevelCoins>,
    /// Raw `coinManager.coins` entries, duplicates and uncollected included.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub entries: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub duplicates: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LevelCoins {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["tutorial", "plane_tutorial", "elder_kettle_house", "the_root_pack", "goopy_le_grande", "hilda_berg", "cagney_carnation", "ribby_and_croaks", "forest_follies", "treetop_trouble", "baroness_von_bon_bon", "beppi_the_clown", "djimmi_the_great", "grim_matchstick", "wally_warbles", "funfair_fever", "funhouse_frazzle", "rumor_honeybottoms", "captain_brineybeard", "sally_stageplay", "werner_werman", "dr_kahls_robot", "cala_maria", "phantom_express", "perilous_piers", "rugged_ridge", "die_house", "king_dice", "tipsy_troop", "chips_bettigan", "mr_wheezy", "pip_and_dot", "hopus_pocus", "phear_lap", "pirouletta", "mangosteen", "mr_chimes", "the_devil", "mausoleum", "chalice_tutorial", "saltbakers_kitchen", "glumstone_the_giant", "moonshine_mob", "the_howling_aces", "mortimer_freeze", "esther_winchester", "chef_saltbaker", "kings_leap", "the_pawns", "the_knight", "the_bishop", "the_rook", "the_queen", "angel_and_demon", "test", "flying_test", "bat", "airship_jelly", "airship_stork", "airship_crab", "airship_clam", "dice_palace_card", "dice_palace_test", "dice_palace_pachinko", "dice_palace_light", "retro_arcade", "tower_of_power", "chess_bold_a", "chess_bold_b", "chess_king"])))]
    pub level: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub collected: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub total: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    /// Coins in the wallet. Both players get every coin.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 56)))]
    pub money: i64,
    /// Coins spent in the shop, from the items owned and their prices.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 56)))]
    pub coins_spent: i64,
    pub new_purchase: bool,
    #[cfg_attr(feature = "schemas", schemars(length(max = 11)))]
    pub weapons: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub supers: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 9)))]
    pub charms: Vec<Named>,
    pub loadout: Loadout,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub deaths: i64,
    /// Longest parry chain in one jump (`numParriesInRow`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub max_parries_in_one_jump: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Loadout {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_weapon: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary_weapon: Option<Named>,
    #[serde(rename = "super", skip_serializing_if = "Option::is_none")]
    pub super_art: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charm: Option<Named>,
}

/// A game id with its name when we know it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Named {
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    pub current_map: Named,
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub maps: Vec<MapState>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapState {
    pub map: Named,
    pub session_started: bool,
    pub visited_die_house: bool,
    pub king_dice_disappeared: bool,
    pub player_one_position: Position,
    pub player_two_position: Position,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Position {
    #[cfg_attr(feature = "schemas", schemars(range(min = -100000.0, max = 100000.0)))]
    pub x: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -100000.0, max = 100000.0)))]
    pub y: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -100000.0, max = 100000.0)))]
    pub z: f64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Djimmi {
    /// Single-use wishes left, 3 at the start.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub wishes_left: i64,
    pub counted_wish_active: bool,
    pub infinite_wish_active: bool,
    pub infinite_wish_dlc_active: bool,
    /// Infinite wishes: every base game boss and run 'n gun beaten.
    pub infinite_wishes_base: bool,
    /// Infinite wishes: every DLC boss and King's Leap champion beaten.
    pub infinite_wishes_dlc: bool,
    pub freed_flag: bool,
    pub freed_dlc_flag: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Unlocks {
    /// Turtle's reward for P ranks on all six run 'n guns.
    pub black_and_white_filter: bool,
    /// Professional's reward for 15 A- grades.
    pub two_strip_filter: bool,
    /// Chalice fan's reward for all 25 bosses as Ms. Chalice.
    pub chalice_recolor: bool,
    pub vintage_audio: bool,
    pub minimalist_music: bool,
    pub active_filter: Named,
}

/// Dialoguer global variables: NPC conversation states.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Dialogue {
    /// Every float, by index.
    #[cfg_attr(feature = "schemas", schemars(length(max = 43), inner(range(min = -1000000.0, max = 1000000.0))))]
    pub floats: Vec<f64>,
    /// The floats the game's scripts give a meaning, by name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 27)))]
    pub named: Vec<DialogueValue>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub booleans: Vec<bool>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub string_count: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DialogueValue {
    #[cfg_attr(feature = "schemas", schemars(range(min = 3, max = 42)))]
    pub index: u32,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["axeman", "coin_moneyman", "plane_tutorial_bridge", "apple_traveller", "circus_girl", "barbershop_quartet", "quadratus", "fish_girl", "canteen", "mausoleum_wins", "quadratus_square_deaths", "dice_gate_isle_1", "dice_gate_isle_2", "turtle", "professional", "boatman", "saltbaker_kitchen", "newsie_cat", "chalice_fan", "graveyard_puzzle_1", "graveyard_puzzle_2", "graveyard_puzzle_3", "king_of_games", "king_of_games_victories", "newsie_cat_coin", "graveyard_ghost", "king_of_games_victory_state"])))]
    pub name: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1000000.0, max = 1000000.0)))]
    pub value: f64,
}

/// Invariants a game-written save keeps. A false value means the save was
/// edited or written by something other than the game.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    /// Money plus coins spent equals coins collected, for each player.
    pub money_matches_coins: bool,
    /// Grades within what each difficulty can award and P only on run 'n guns.
    pub grades_within_caps: bool,
    /// Unbeaten levels carry no grade, difficulty or time, and beaten ones
    /// are marked played.
    pub level_states_consistent: bool,
    /// Expert clears only where the menu offers Expert. Can also fail through
    /// the "fresh expert" speedrun glitch.
    pub expert_clears_allowed: bool,
    /// Expert flags match the Devil and Saltbaker wins.
    pub expert_unlocks_match: bool,
    /// Per-level coin flags agree with the coin list; tutorial coin matches
    /// the tutorial flag.
    pub coin_records_agree: bool,
    pub coin_counts_within_totals: bool,
    /// Filter and recolor rewards only with the grades they need.
    pub unlocks_earned: bool,
    /// Ids the game does not have or cannot hand out.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 0)))]
    pub unknown_ids: u32,
}

fn parse(files: &[SaveFile]) -> Option<Value> {
    // Keep the newest file per slot when a snapshot carries copies.
    let mut chosen: [Option<&SaveFile>; 3] = [None, None, None];
    for file in files {
        let Some(index) = slot_index(file.file_name()) else {
            continue;
        };
        let Some(entry) = chosen.get_mut(index) else {
            continue;
        };
        let newer = entry.is_none_or(|current| file.modified_at_ms > current.modified_at_ms);
        if newer {
            *entry = Some(file);
        }
    }
    let slots: Vec<Slot> = chosen
        .iter()
        .enumerate()
        .filter_map(|(index, file)| read_slot(index, (*file)?))
        .collect();
    if slots.is_empty() {
        return None;
    }
    let steam_emulator = emulator::read(files, &slots);
    serde_json::to_value(Document {
        slots,
        steam_emulator,
    })
    .ok()
}

fn slot_index(name: &str) -> Option<usize> {
    let name = name.to_ascii_lowercase();
    let digit = name.strip_prefix(FILE_PREFIX)?.strip_suffix(".sav")?;
    match digit {
        "0" => Some(0),
        "1" => Some(1),
        "2" => Some(2),
        _ => None,
    }
}

fn read_slot(index: usize, file: &SaveFile) -> Option<Slot> {
    if file.size > MAX_SAVE_BYTES {
        return None;
    }
    let bytes = file.read_prefix(MAX_SAVE_BYTES + 1).ok()?;
    if bytes.len() as u64 > MAX_SAVE_BYTES {
        return None;
    }
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let root: Value = serde_json::from_slice(text).ok()?;
    root.as_object()?;
    Some(build_slot(index, file, &root))
}

// JSON accessors that treat a missing or mistyped field as the default.

fn field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object()?.get(key)
}

fn flag(value: &Value, key: &str) -> bool {
    field(value, key).and_then(Value::as_bool).unwrap_or(false)
}

fn int(value: &Value, key: &str) -> Option<i64> {
    field(value, key).and_then(Value::as_i64)
}

fn float(value: &Value, key: &str) -> Option<f64> {
    field(value, key).and_then(Value::as_f64)
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    let items = field(value, key)
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    items.get(..MAX_LIST).unwrap_or(items)
}

fn ints(value: &Value, key: &str) -> Vec<i64> {
    list(value, key).iter().filter_map(Value::as_i64).collect()
}

fn count<T>(items: impl Iterator<Item = T>, keep: impl Fn(&T) -> bool) -> u32 {
    let total = items.filter(|item| keep(item)).count();
    u32::try_from(total).unwrap_or(u32::MAX)
}

/// One `levelObjects` entry.
struct RawLevel {
    id: i64,
    played: bool,
    completed: bool,
    chalice_p1: bool,
    chalice_p2: bool,
    grade: i64,
    difficulty: i64,
    best_time: Option<f64>,
    relic_p1: bool,
    relic_p2: bool,
    playlist: i64,
}

impl RawLevel {
    fn read(value: &Value) -> Option<Self> {
        Some(Self {
            id: int(value, "levelID")?,
            played: flag(value, "played"),
            completed: flag(value, "completed"),
            chalice_p1: flag(value, "completedAsChaliceP1"),
            chalice_p2: flag(value, "completedAsChaliceP2"),
            grade: int(value, "grade").unwrap_or(0),
            difficulty: int(value, "difficultyBeaten").unwrap_or(0),
            best_time: float(value, "bestTime"),
            relic_p1: flag(value, "curseCharmP1"),
            relic_p2: flag(value, "curseCharmP2"),
            playlist: int(value, "bgmPlayListCurrent").unwrap_or(0),
        })
    }

    fn has_time(&self) -> bool {
        self.best_time
            .is_some_and(|time| time.is_finite() && time > 0.0 && time < tables::NO_TIME)
    }

    fn time_ms(&self) -> Option<u64> {
        let seconds = self.best_time.filter(|_| self.has_time())?;
        (seconds <= MAX_TIME_SECONDS).then(|| (seconds * 1000.0).round() as u64)
    }

    fn is_default(&self) -> bool {
        !self.played
            && !self.completed
            && !self.chalice_p1
            && !self.chalice_p2
            && self.grade == 0
            && self.difficulty == 0
            && !self.has_time()
            && !self.relic_p1
            && !self.relic_p2
            && self.playlist == 0
    }
}

/// The levels of one slot, looked up the way `GetLevelData` does: first match.
struct Levels(Vec<RawLevel>);

impl Levels {
    fn get(&self, id: i64) -> Option<&RawLevel> {
        self.0.iter().find(|level| level.id == id)
    }

    fn completed(&self, id: i64) -> bool {
        self.get(id).is_some_and(|level| level.completed)
    }

    fn beaten_at_least(&self, id: i64, difficulty: i64) -> bool {
        self.get(id)
            .is_some_and(|level| level.completed && level.difficulty >= difficulty)
    }

    fn beaten_on(&self, id: i64, difficulty: i64) -> bool {
        self.get(id)
            .is_some_and(|level| level.completed && level.difficulty == difficulty)
    }

    fn grade_at_least(&self, id: i64, grade: i64) -> bool {
        self.get(id)
            .is_some_and(|level| level.completed && level.grade >= grade)
    }

    fn count(&self, ids: &[i64], keep: impl Fn(&Self, i64) -> bool) -> u32 {
        count(ids.iter(), |id| keep(self, **id))
    }
}

fn ids_where(keep: impl Fn(&LevelInfo) -> bool) -> Vec<i64> {
    tables::LEVELS
        .iter()
        .filter(|level| keep(level))
        .map(|level| level.id)
        .collect()
}

/// Coin ids sorted into the places the game hands them out.
struct CoinTally {
    entries: u32,
    duplicates: u32,
    /// Collected entries as the game counts them (duplicates included).
    game_base: u32,
    game_dlc: u32,
    distinct: u32,
    base_map: u32,
    dlc_map: u32,
    tutorial: u32,
    chalice_tutorial: u32,
    run_and_gun: [u32; 6],
    chess: [u32; 5],
}

fn tally_coins(coins: &[Value]) -> CoinTally {
    let mut tally = CoinTally {
        entries: u32::try_from(coins.len()).unwrap_or(u32::MAX),
        duplicates: 0,
        game_base: 0,
        game_dlc: 0,
        distinct: 0,
        base_map: 0,
        dlc_map: 0,
        tutorial: 0,
        chalice_tutorial: 0,
        run_and_gun: [0; 6],
        chess: [0; 5],
    };
    let mut seen = BTreeSet::new();
    for coin in coins {
        let Some(id) = field(coin, "coinID").and_then(Value::as_str) else {
            continue;
        };
        if !seen.insert(id) {
            tally.duplicates += 1;
            if flag(coin, "collected") {
                count_game(&mut tally, id);
            }
            continue;
        }
        if !flag(coin, "collected") {
            continue;
        }
        count_game(&mut tally, id);
        tally.distinct += 1;
        let scene = id.split_once("::").map(|(scene, _)| scene);
        if let Some(index) = tables::CHESS_COINS
            .iter()
            .position(|(_, ids)| ids.contains(&id))
        {
            if let Some(slot) = tally.chess.get_mut(index) {
                *slot += 1;
            }
        } else if tables::DLC_MAP_COINS.contains(&id) {
            tally.dlc_map += 1;
        } else if id == tables::CHALICE_TUTORIAL_COIN {
            tally.chalice_tutorial += 1;
        } else if scene == Some(tables::TUTORIAL_COIN_SCENE) {
            tally.tutorial += 1;
        } else if let Some(index) = scene.and_then(|scene| {
            tables::RUN_AND_GUN_COIN_SCENES
                .iter()
                .position(|(name, _)| *name == scene)
        }) {
            if let Some(slot) = tally.run_and_gun.get_mut(index) {
                *slot += 1;
            }
        } else {
            // Map coin ids live in the scene files, not the code, so any
            // other id counts as a base game map coin.
            tally.base_map += 1;
        }
    }
    tally
}

fn count_game(tally: &mut CoinTally, id: &str) {
    let dlc = id == tables::CHALICE_TUTORIAL_COIN
        || tables::DLC_MAP_COINS.contains(&id)
        || tables::CHESS_COINS.iter().any(|(_, ids)| ids.contains(&id));
    if dlc {
        tally.game_dlc += 1;
    } else {
        tally.game_base += 1;
    }
}

impl CoinTally {
    fn dlc_distinct(&self) -> u32 {
        self.dlc_map + self.chalice_tutorial + self.chess.iter().sum::<u32>()
    }

    fn base_distinct(&self) -> u32 {
        self.distinct.saturating_sub(self.dlc_distinct())
    }
}

fn build_slot(index: usize, file: &SaveFile, root: &Value) -> Slot {
    let levels = Levels(
        list(
            field(root, "levelDataManager").unwrap_or(&Value::Null),
            "levelObjects",
        )
        .iter()
        .filter_map(RawLevel::read)
        .collect(),
    );
    let coin_manager = field(root, "coinManager").unwrap_or(&Value::Null);
    let coins = tally_coins(list(coin_manager, "coins"));
    let level_coin_flags = read_level_coin_flags(list(coin_manager, "LevelsAndCoins"));
    let inventories = field(root, "inventories").unwrap_or(&Value::Null);
    let loadouts = field(root, "loadouts").unwrap_or(&Value::Null);
    let statistics = field(root, "statictics").unwrap_or(&Value::Null);
    let mut unknown_ids = 0u32;
    let player_one = read_player(
        field(inventories, "playerOne"),
        field(loadouts, "playerOne"),
        field(statistics, "playerOne"),
        &mut unknown_ids,
    );
    let player_two = read_player(
        field(inventories, "playerTwo"),
        field(loadouts, "playerTwo"),
        field(statistics, "playerTwo"),
        &mut unknown_ids,
    );
    let p1_supers = ints(
        field(inventories, "playerOne").unwrap_or(&Value::Null),
        "_supers",
    );

    let contract_bosses = &tables::CONTRACT_BOSSES[..];
    let hell_bosses = [tables::KING_DICE, tables::DEVIL];
    let dlc_with_saltbaker = ids_where(|level| level.kind == Kind::Boss && level.dlc);
    let base_bosses = ids_where(|level| level.kind == Kind::Boss && !level.dlc);
    let mini_bosses = ids_where(|level| level.kind == Kind::MiniBoss);
    let graded = ids_where(|level| level.kind.graded());

    let relic_player_one = relic(&levels, |level| level.relic_p1);
    let relic_player_two = relic(&levels, |level| level.relic_p2);

    let mut a_rank_ids: Vec<i64> = contract_bosses.to_vec();
    a_rank_ids.extend(hell_bosses);
    a_rank_ids.extend(tables::RUN_AND_GUNS);

    let progress = Progress {
        tutorial_completed: flag(root, "_isTutorialCompleted"),
        plane_tutorial_completed: flag(root, "_isFlyingTutorialCompleted"),
        chalice_tutorial_completed: flag(root, "_isChaliceTutorialCompleted"),
        expert_unlocked: flag(root, "_isHardModeAvailable"),
        dlc_expert_unlocked: flag(root, "_isHardModeAvailableDLC"),
        soul_contracts: levels.count(contract_bosses, |levels, id| {
            levels.beaten_at_least(id, tables::REGULAR)
        }),
        dlc_ingredients: levels.count(&tables::DLC_BOSSES, |levels, id| {
            levels.beaten_at_least(id, tables::REGULAR)
        }),
        bosses_defeated: levels.count(&base_bosses, Levels::completed),
        dlc_bosses_defeated: levels.count(&dlc_with_saltbaker, Levels::completed),
        expert_bosses_defeated: levels.count(
            &ids_where(|level| level.kind == Kind::Boss),
            |levels, id| levels.beaten_on(id, tables::EXPERT),
        ),
        mini_bosses_defeated: levels.count(&mini_bosses, Levels::completed),
        run_and_guns_completed: levels.count(&tables::RUN_AND_GUNS, Levels::completed),
        kings_leap_champions_defeated: levels.count(&tables::CHESS, Levels::completed),
        king_dice_defeated: levels.completed(tables::KING_DICE),
        devil_defeated: levels.completed(tables::DEVIL),
        saltbaker_defeated: levels.completed(tables::SALTBAKER),
        angel_and_demon_defeated: levels.completed(tables::GRAVEYARD),
        a_rank_or_better: levels.count(&a_rank_ids, |levels, id| {
            levels.grade_at_least(id, tables::GRADE_A_MINUS)
        }),
        s_ranks: levels.count(&graded, |levels, id| {
            levels
                .get(id)
                .is_some_and(|level| level.completed && level.grade == tables::GRADE_S)
        }),
        p_ranks: levels.count(&tables::RUN_AND_GUNS, |levels, id| {
            levels
                .get(id)
                .is_some_and(|level| level.completed && level.grade == tables::GRADE_P)
        }),
        mausoleums_completed: count(tables::MAUSOLEUM_SUPERS.iter(), |id| p1_supers.contains(id)),
        chalice_bosses_player_one: count(tables::CHALICE_BOSSES.iter(), |id| {
            levels.get(**id).is_some_and(|level| level.chalice_p1)
        }),
        chalice_bosses_player_two: count(tables::CHALICE_BOSSES.iter(), |id| {
            levels.get(**id).is_some_and(|level| level.chalice_p2)
        }),
        has_made_first_purchase: flag(root, "hasMadeFirstPurchase"),
        has_unlocked_first_super: flag(root, "hasUnlockedFirstSuper"),
        has_beaten_any_boss_on_simple: flag(root, "hasBeatenAnyBossOnEasy"),
        has_beaten_any_dlc_boss_on_simple: flag(root, "hasBeatenAnyDLCBossOnEasy"),
        has_unlocked_boatman: flag(root, "hasUnlockedBoatman"),
        has_talked_to_chalice_fan: flag(root, "hasTalkedToChaliceFan"),
        graveyard_puzzle_complete: flag(root, "curseCharmPuzzleComplete"),
        graveyard_puzzle_order: ints(root, "curseCharmPuzzleOrder")
            .into_iter()
            .take(8)
            .collect(),
        relic_player_one,
        relic_player_two,
        kings_leap_attempt_counter: int(root, "chessBossAttemptCounter").unwrap_or(0),
        kings_leap_current_zone: named(
            int(root, "currentChessBossZone").unwrap_or(0),
            tables::chess_zone_name,
        ),
        kings_leap_used_zones: ints(root, "usedChessBossZones")
            .into_iter()
            .take(16)
            .map(|zone| named(zone, tables::chess_zone_name))
            .collect(),
    };

    let completion = Completion {
        base_percent: base_completion(&levels, coins.game_base, p1_supers.len()),
        dlc_percent: dlc_completion(
            &levels,
            coins.game_dlc,
            progress.graveyard_puzzle_complete,
            [&progress.relic_player_one, &progress.relic_player_two],
        ),
    };

    let isles = tables::Isle::ALL
        .iter()
        .map(|isle| isle_summary(&levels, *isle))
        .collect();

    let entries = level_entries(&levels, &level_coin_flags, &mut unknown_ids);
    let coin_section = coin_section(&coins);

    let map_manager = field(root, "mapDataManager").unwrap_or(&Value::Null);
    let world = World {
        current_map: named(
            int(map_manager, "currentMap").unwrap_or(0),
            tables::map_name,
        ),
        maps: list(map_manager, "mapData")
            .iter()
            .take(64)
            .map(|map| MapState {
                map: named(int(map, "mapId").unwrap_or(0), tables::map_name),
                session_started: flag(map, "sessionStarted"),
                visited_die_house: flag(map, "hasVisitedDieHouse"),
                king_dice_disappeared: flag(map, "hasKingDiceDisappeared"),
                player_one_position: position(field(map, "playerOnePosition")),
                player_two_position: position(field(map, "playerTwoPosition")),
            })
            .collect(),
    };

    let base_bosses_and_levels: Vec<i64> = contract_bosses
        .iter()
        .chain(hell_bosses.iter())
        .chain(tables::RUN_AND_GUNS.iter())
        .copied()
        .collect();
    let mut dlc_djimmi_levels = dlc_with_saltbaker.clone();
    dlc_djimmi_levels.extend(tables::CHESS);
    let djimmi = Djimmi {
        wishes_left: int(root, "djimmiWishes").unwrap_or(0),
        counted_wish_active: flag(root, "djimmiActivatedCountedWish"),
        infinite_wish_active: flag(root, "djimmiActivatedInfiniteWishBaseGame"),
        infinite_wish_dlc_active: flag(root, "djimmiActivatedInfiniteWishDLC"),
        infinite_wishes_base: base_bosses_and_levels
            .iter()
            .all(|id| levels.completed(*id)),
        infinite_wishes_dlc: dlc_djimmi_levels.iter().all(|id| levels.completed(*id)),
        freed_flag: flag(root, "djimmiFreed"),
        freed_dlc_flag: flag(root, "djimmiFreedDLC"),
    };

    let unlocks = Unlocks {
        black_and_white_filter: flag(root, "unlockedBlackAndWhite"),
        two_strip_filter: flag(root, "unlocked2Strip"),
        chalice_recolor: flag(root, "unlockedChaliceRecolor"),
        vintage_audio: flag(root, "vintageAudioEnabled"),
        minimalist_music: flag(root, "pianoAudioEnabled"),
        active_filter: named(int(root, "filter").unwrap_or(0), tables::filter_name),
    };

    let dialogue = read_dialogue(field(root, "dialoguerState").and_then(Value::as_str));

    let checks = Checks {
        money_matches_coins: [&player_one, &player_two].iter().all(|player| {
            player.money.checked_add(player.coins_spent)
                == Some(i64::from(coins.game_base.saturating_add(coins.game_dlc)))
        }),
        grades_within_caps: grades_within_caps(&levels),
        level_states_consistent: levels.0.iter().all(|level| {
            let graded = tables::level_info(level.id).is_some_and(|info| info.kind.graded());
            if level.completed {
                level.played && (!graded || level.time_ms().is_some())
            } else {
                level.grade == 0 && level.difficulty == 0 && !level.has_time()
            }
        }),
        expert_clears_allowed: expert_clears_allowed(&levels, &progress),
        expert_unlocks_match: progress.expert_unlocked == progress.devil_defeated
            && progress.dlc_expert_unlocked == progress.saltbaker_defeated,
        coin_records_agree: coin_records_agree(&coins, &level_coin_flags, &levels, &progress),
        coin_counts_within_totals: coins.duplicates == 0
            && coins.base_distinct() <= tables::BASE_COINS
            && coins.base_map <= tables::BASE_MAP_COINS
            && coins.dlc_distinct() <= tables::DLC_COINS
            && coins.tutorial <= 1
            && coins
                .run_and_gun
                .iter()
                .all(|n| *n <= tables::COINS_PER_RUN_AND_GUN),
        unlocks_earned: (!unlocks.two_strip_filter || progress.a_rank_or_better >= 15)
            && (!unlocks.black_and_white_filter || progress.p_ranks == 6)
            && (!unlocks.chalice_recolor || progress.chalice_bosses_player_one == 25),
        unknown_ids: unknown_ids
            .saturating_add(u32::from(tables::map_name(world.current_map.id).is_none())),
    };

    let empty = !levels.0.iter().any(|level| level.played || level.completed)
        && coins.distinct == 0
        && player_one.money == 0
        && player_two.money == 0;

    Slot {
        slot: u8::try_from(index).unwrap_or(0),
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        empty,
        format: Format {
            has_migrated_coins: flag(coin_manager, "hasMigratedCoins"),
            dlc_fields_present: DLC_KEYS.iter().any(|key| field(root, key).is_some()),
            level_entries: u32::try_from(levels.0.len()).unwrap_or(u32::MAX),
            dialogue_float_count: u32::try_from(dialogue.floats.len()).unwrap_or(u32::MAX),
            unknown_key_count: root.as_object().map_or(0, |object| {
                count(object.keys(), |key| !KNOWN_KEYS.contains(&key.as_str()))
            }),
        },
        player_one_is_mugman: flag(root, "isPlayer1Mugman"),
        completion,
        progress,
        isles,
        levels: entries,
        coins: coin_section,
        player_one,
        player_two,
        world,
        djimmi,
        unlocks,
        pending_tooltips: TOOLTIPS
            .iter()
            .filter(|(key, _)| flag(root, key))
            .map(|(_, name)| *name)
            .collect(),
        dialogue,
        checks,
    }
}

/// Every top-level key `PlayerData` serializes.
const KNOWN_KEYS: &[&str] = &[
    "isPlayer1Mugman",
    "hasMadeFirstPurchase",
    "hasBeatenAnyBossOnEasy",
    "hasBeatenAnyDLCBossOnEasy",
    "hasUnlockedFirstSuper",
    "shouldShowShopkeepTooltip",
    "shouldShowTurtleTooltip",
    "shouldShowCanteenTooltip",
    "shouldShowForkTooltip",
    "shouldShowKineDiceTooltip",
    "shouldShowMausoleumTooltip",
    "hasUnlockedBoatman",
    "shouldShowBoatmanTooltip",
    "shouldShowChaliceTooltip",
    "hasTalkedToChaliceFan",
    "curseCharmPuzzleOrder",
    "curseCharmPuzzleComplete",
    "currentChessBossZone",
    "usedChessBossZones",
    "chessBossAttemptCounter",
    "djimmiActivatedCountedWish",
    "djimmiActivatedInfiniteWishBaseGame",
    "djimmiActivatedInfiniteWishDLC",
    "djimmiWishes",
    "djimmiFreed",
    "djimmiFreedDLC",
    "dummy",
    "loadouts",
    "_isHardModeAvailable",
    "_isHardModeAvailableDLC",
    "_isTutorialCompleted",
    "_isFlyingTutorialCompleted",
    "_isChaliceTutorialCompleted",
    "inventories",
    "dialoguerState",
    "coinManager",
    "unlockedBlackAndWhite",
    "unlocked2Strip",
    "unlockedChaliceRecolor",
    "vintageAudioEnabled",
    "pianoAudioEnabled",
    "filter",
    "mapDataManager",
    "levelDataManager",
    "statictics",
];

/// Keys that arrived with The Delicious Last Course.
const DLC_KEYS: &[&str] = &[
    "hasBeatenAnyDLCBossOnEasy",
    "hasUnlockedBoatman",
    "shouldShowBoatmanTooltip",
    "shouldShowChaliceTooltip",
    "hasTalkedToChaliceFan",
    "curseCharmPuzzleOrder",
    "curseCharmPuzzleComplete",
    "currentChessBossZone",
    "usedChessBossZones",
    "chessBossAttemptCounter",
    "djimmiActivatedInfiniteWishDLC",
    "djimmiFreedDLC",
    "_isHardModeAvailableDLC",
    "_isChaliceTutorialCompleted",
    "unlockedChaliceRecolor",
];

const TOOLTIPS: [(&str, &str); 8] = [
    ("shouldShowShopkeepTooltip", "shopkeep"),
    ("shouldShowTurtleTooltip", "turtle"),
    ("shouldShowCanteenTooltip", "canteen"),
    ("shouldShowForkTooltip", "fork"),
    ("shouldShowKineDiceTooltip", "king_dice"),
    ("shouldShowMausoleumTooltip", "mausoleum"),
    ("shouldShowBoatmanTooltip", "boatman"),
    ("shouldShowChaliceTooltip", "chalice"),
];

fn named(id: i64, name: fn(i64) -> Option<&'static str>) -> Named {
    Named { id, name: name(id) }
}

fn position(value: Option<&Value>) -> Position {
    let value = value.unwrap_or(&Value::Null);
    let read = |key| float(value, key).filter(|n| n.is_finite()).unwrap_or(0.0);
    Position {
        x: read("x"),
        y: read("y"),
        z: read("z"),
    }
}

fn item_list(
    value: &Value,
    key: &str,
    table: &'static [tables::ItemInfo],
    unknown: &mut u32,
) -> Vec<Named> {
    ints(value, key)
        .into_iter()
        .take(64)
        .map(|id| {
            let info = tables::find_item(table, id);
            if !info.is_some_and(|info| info.obtainable) {
                *unknown += 1;
            }
            Named {
                id,
                name: info.map(|info| info.name),
            }
        })
        .collect()
}

fn equipped(value: &Value, key: &str, table: &'static [tables::ItemInfo]) -> Option<Named> {
    let id = int(value, key)?;
    if id == tables::NONE_ITEM {
        return None;
    }
    Some(Named {
        id,
        name: tables::find_item(table, id).map(|info| info.name),
    })
}

fn read_player(
    inventory: Option<&Value>,
    loadout: Option<&Value>,
    stats: Option<&Value>,
    unknown: &mut u32,
) -> PlayerState {
    let inventory = inventory.unwrap_or(&Value::Null);
    let loadout = loadout.unwrap_or(&Value::Null);
    let stats = stats.unwrap_or(&Value::Null);
    let weapons = item_list(inventory, "_weapons", tables::WEAPONS, unknown);
    let supers = item_list(inventory, "_supers", tables::SUPERS, unknown);
    let charms = item_list(inventory, "_charms", tables::CHARMS, unknown);
    let price = |table: &'static [tables::ItemInfo], item: &Named| {
        tables::find_item(table, item.id)
            .and_then(|info| info.price)
            .unwrap_or(0)
    };
    let coins_spent = weapons
        .iter()
        .map(|item| price(tables::WEAPONS, item))
        .chain(charms.iter().map(|item| price(tables::CHARMS, item)))
        .sum();
    PlayerState {
        money: int(inventory, "money").unwrap_or(0),
        coins_spent,
        new_purchase: flag(inventory, "newPurchase"),
        weapons,
        supers,
        charms,
        loadout: Loadout {
            primary_weapon: equipped(loadout, "primaryWeapon", tables::WEAPONS),
            secondary_weapon: equipped(loadout, "secondaryWeapon", tables::WEAPONS),
            super_art: equipped(loadout, "super", tables::SUPERS),
            charm: equipped(loadout, "charm", tables::CHARMS),
        },
        deaths: int(stats, "numDeaths").unwrap_or(0),
        max_parries_in_one_jump: int(stats, "numParriesInRow").unwrap_or(0),
    }
}

/// `coinManager.LevelsAndCoins`: five collected flags per level.
fn read_level_coin_flags(entries: &[Value]) -> Vec<(i64, u32)> {
    let mut flags: Vec<(i64, u32)> = Vec::new();
    for entry in entries {
        let Some(level) = int(entry, "level") else {
            continue;
        };
        if flags.iter().any(|(id, _)| *id == level) {
            continue;
        }
        let collected = count(1..=5, |n| flag(entry, &format!("Coin{n}Collected")));
        flags.push((level, collected));
    }
    flags
}

fn relic(levels: &Levels, equipped: impl Fn(&RawLevel) -> bool) -> Relic {
    let total: f64 = levels
        .0
        .iter()
        .filter(|level| equipped(level))
        .map(|level| tables::curse_charm_value(level.id))
        .sum();
    // The game truncates the float sum to an int before comparing.
    let points = total as i64;
    let level = levels.completed(tables::GRAVEYARD).then(|| {
        let thresholds = tables::CURSE_LEVEL_THRESHOLDS;
        thresholds
            .iter()
            .position(|threshold| points < *threshold)
            .map_or(thresholds.len() as i64 - 1, |index| index as i64 - 1)
    });
    Relic { points, level }
}

fn base_completion(levels: &Levels, base_coins: u32, supers: usize) -> f64 {
    let mut bosses = 0u32;
    let mut regular = 0u32;
    let mut expert = 0u32;
    for id in tables::CONTRACT_BOSSES {
        let Some(level) = levels.get(id).filter(|level| level.completed) else {
            continue;
        };
        bosses += 1;
        match level.difficulty {
            tables::REGULAR => regular += 1,
            tables::EXPERT => {
                regular += 1;
                expert += 1;
            }
            _ => {}
        }
    }
    let run_and_guns = levels.count(&tables::RUN_AND_GUNS, Levels::completed);
    let finale = |id| {
        levels
            .get(id)
            .filter(|level| level.completed)
            .map_or((0.0, 0.0), |level| {
                (1.0, f64::from(u8::from(level.difficulty == tables::EXPERT)))
            })
    };
    let (king_dice, king_dice_expert) = finale(tables::KING_DICE);
    let (devil, devil_expert) = finale(tables::DEVIL);
    f64::from(bosses) * 1.5
        + f64::from(run_and_guns) * 1.5
        + f64::from(base_coins) * 0.5
        + supers.min(MAX_LIST) as f64 * 1.5
        + f64::from(regular) * 2.0
        + king_dice * 3.0
        + devil * 4.0
        + f64::from(expert) * 5.0
        + king_dice_expert * 7.0
        + devil_expert * 8.0
}

fn dlc_completion(levels: &Levels, dlc_coins: u32, puzzle: bool, relics: [&Relic; 2]) -> f64 {
    let mut bosses = 0u32;
    let mut regular = 0u32;
    let mut expert = 0u32;
    for id in tables::DLC_BOSSES {
        let Some(level) = levels.get(id).filter(|level| level.completed) else {
            continue;
        };
        bosses += 1;
        match level.difficulty {
            tables::REGULAR => regular += 1,
            tables::EXPERT => {
                regular += 1;
                expert += 1;
            }
            _ => {}
        }
    }
    let saltbaker = levels
        .get(tables::SALTBAKER)
        .filter(|level| level.completed);
    let saltbaker_won = f64::from(u8::from(saltbaker.is_some()));
    let saltbaker_expert = f64::from(u8::from(
        saltbaker.is_some_and(|level| level.difficulty == tables::EXPERT),
    ));
    let divine = relics.iter().any(|relic| relic.level == Some(4));
    f64::from(bosses) * 3.5
        + f64::from(regular) * 5.0
        + f64::from(expert) * 4.5
        + saltbaker_won * 6.0
        + saltbaker_expert * 6.0
        + f64::from(dlc_coins)
        + f64::from(u8::from(puzzle))
        + f64::from(u8::from(levels.completed(tables::GRAVEYARD))) * 3.0
        + f64::from(u8::from(divine)) * 3.0
}

fn isle_summary(levels: &Levels, isle: Isle) -> IsleSummary {
    let bosses = ids_where(|level| level.kind == Kind::Boss && level.isle == Some(isle));
    let run_and_guns = ids_where(|level| level.kind == Kind::RunAndGun && level.isle == Some(isle));
    let grade_is = |id, grade| {
        levels
            .get(id)
            .is_some_and(|level| level.completed && level.grade == grade)
    };
    IsleSummary {
        isle: isle.id(),
        bosses: count(bosses.iter(), |_| true),
        bosses_defeated: levels.count(&bosses, Levels::completed),
        bosses_regular_or_expert: levels.count(&bosses, |levels, id| {
            levels.beaten_at_least(id, tables::REGULAR)
        }),
        bosses_expert: levels.count(&bosses, |levels, id| levels.beaten_on(id, tables::EXPERT)),
        bosses_a_rank_or_better: levels.count(&bosses, |levels, id| {
            levels.grade_at_least(id, tables::GRADE_A_MINUS)
        }),
        bosses_s_rank: count(bosses.iter(), |id| grade_is(**id, tables::GRADE_S)),
        run_and_guns: count(run_and_guns.iter(), |_| true),
        run_and_guns_completed: levels.count(&run_and_guns, Levels::completed),
        run_and_guns_p_rank: count(run_and_guns.iter(), |id| grade_is(**id, tables::GRADE_P)),
    }
}

fn level_entries(levels: &Levels, coin_flags: &[(i64, u32)], unknown: &mut u32) -> Vec<LevelEntry> {
    let mut seen = BTreeSet::new();
    let mut entries = Vec::new();
    for level in &levels.0 {
        if !seen.insert(level.id) {
            continue;
        }
        let info = tables::level_info(level.id);
        if info.is_none() {
            *unknown += 1;
        }
        // Map coins also set flags, on the entry of level 0 (the tutorial), so
        // only run 'n gun flags mean coins of that level.
        let coins = coin_flags
            .iter()
            .find(|(id, _)| *id == level.id)
            .map(|(_, collected)| *collected)
            .filter(|collected| {
                *collected > 0 && info.is_some_and(|info| info.kind == Kind::RunAndGun)
            });
        if level.is_default() && coins.is_none() {
            continue;
        }
        // The game leaves grade 0 and float.MaxValue on levels it never grades.
        let graded = level.completed && info.is_none_or(|info| info.kind.graded());
        entries.push(LevelEntry {
            id: level.id,
            name: info.map(|info| info.name),
            kind: info.map(|info| info.kind.id()),
            isle: info.and_then(|info| info.isle).map(Isle::id),
            plane: info.is_some_and(|info| info.plane),
            dlc: info.is_some_and(|info| info.dlc),
            played: level.played,
            completed: level.completed,
            completed_as_chalice_player_one: level.chalice_p1,
            completed_as_chalice_player_two: level.chalice_p2,
            grade: graded
                .then(|| enum_name(&tables::GRADES, level.grade))
                .flatten(),
            difficulty_beaten: level
                .completed
                .then(|| enum_name(&tables::DIFFICULTIES, level.difficulty))
                .flatten(),
            best_time_ms: level.time_ms().filter(|_| graded),
            relic_player_one: level.relic_p1,
            relic_player_two: level.relic_p2,
            music_playlist: (level.playlist != 0).then_some(level.playlist),
            coins,
        });
    }
    entries
}

fn enum_name(names: &[&'static str], value: i64) -> Option<&'static str> {
    usize::try_from(value)
        .ok()
        .and_then(|index| names.get(index))
        .copied()
}

fn coin_section(coins: &CoinTally) -> Coins {
    let mut levels: Vec<LevelCoins> = Vec::new();
    let mut push = |id: i64, collected: u32, total: u32| {
        if let Some(info) = tables::level_info(id) {
            levels.push(LevelCoins {
                level: info.name,
                collected,
                total,
            });
        }
    };
    push(tables::TUTORIAL, coins.tutorial, 1);
    for ((_, id), collected) in tables::RUN_AND_GUN_COIN_SCENES
        .iter()
        .zip(coins.run_and_gun)
    {
        push(*id, collected, tables::COINS_PER_RUN_AND_GUN);
    }
    push(tables::CHALICE_TUTORIAL, coins.chalice_tutorial, 1);
    for ((id, ids), collected) in tables::CHESS_COINS.iter().zip(coins.chess) {
        push(*id, collected, u32::try_from(ids.len()).unwrap_or(0));
    }
    Coins {
        collected: coins.distinct,
        base: coins.base_distinct(),
        dlc: coins.dlc_distinct(),
        base_map: coins.base_map,
        dlc_map: coins.dlc_map,
        levels,
        entries: coins.entries,
        duplicates: coins.duplicates,
    }
}

fn grades_within_caps(levels: &Levels) -> bool {
    levels
        .0
        .iter()
        .filter(|level| level.completed)
        .all(|level| {
            let Some(info) = tables::level_info(level.id) else {
                return true;
            };
            if !info.kind.graded() {
                return true;
            }
            if !(0..=tables::EXPERT).contains(&level.difficulty) {
                return false;
            }
            match info.kind {
                // Run 'n guns play as Regular; P is their pacifist grade. S is
                // reported possible there on finished files, so it is allowed.
                Kind::RunAndGun => (0..=tables::GRADE_P).contains(&level.grade),
                _ => {
                    let cap = match level.difficulty {
                        0 => tables::GRADE_B_PLUS,
                        tables::REGULAR => tables::GRADE_A_PLUS,
                        _ => tables::GRADE_S,
                    };
                    (0..=cap).contains(&level.grade)
                }
            }
        })
}

fn expert_clears_allowed(levels: &Levels, progress: &Progress) -> bool {
    levels
        .0
        .iter()
        .filter(|level| level.completed)
        .all(|level| {
            let Some(info) = tables::level_info(level.id) else {
                return true;
            };
            // Mausoleum difficulty comes from the isle, not the menu.
            if info.kind != Kind::Boss {
                return true;
            }
            let no_simple = matches!(
                level.id,
                tables::KING_DICE | tables::DEVIL | tables::SALTBAKER
            );
            if no_simple && level.difficulty == 0 {
                return false;
            }
            if level.difficulty != tables::EXPERT {
                return true;
            }
            if info.dlc {
                progress.dlc_expert_unlocked
            } else {
                progress.expert_unlocked
            }
        })
}

/// Level coins only reach the save when the level is won (`ApplyLevelCoins`
/// runs on completion), and a King's Leap win pays all of its coins at once.
fn coin_records_agree(
    coins: &CoinTally,
    flags: &[(i64, u32)],
    levels: &Levels,
    progress: &Progress,
) -> bool {
    let flags_for = |id: i64| {
        flags
            .iter()
            .find(|(level, _)| *level == id)
            .map_or(0, |(_, collected)| *collected)
    };
    let run_and_guns_agree = tables::RUN_AND_GUN_COIN_SCENES
        .iter()
        .zip(coins.run_and_gun)
        .all(|((_, id), collected)| {
            flags_for(*id) == collected && (collected == 0 || levels.completed(*id))
        });
    let chess_agree = tables::CHESS_COINS
        .iter()
        .zip(coins.chess)
        .all(|((id, ids), collected)| {
            let all = u32::try_from(ids.len()).unwrap_or(0);
            if levels.completed(*id) {
                collected == all
            } else {
                collected == 0
            }
        });
    run_and_guns_agree && chess_agree && (coins.tutorial > 0) == progress.tutorial_completed
}

/// Reads the `<float>` and `<boolean>` values of the Dialoguer XML. The XML is
/// tiny and flat, so a scan is enough.
fn read_dialogue(xml: Option<&str>) -> Dialogue {
    let xml = xml.unwrap_or("");
    let floats: Vec<f64> = tag_values(xml, "float")
        .filter_map(|text| text.trim().parse::<f64>().ok())
        .map(|value| if value.is_finite() { value } else { 0.0 })
        .collect();
    let named = tables::DIALOGUE_FLOATS
        .iter()
        .filter_map(|(index, name)| {
            let value = *floats.get(usize::try_from(*index).ok()?)?;
            Some(DialogueValue {
                index: *index,
                name,
                value,
            })
        })
        .collect();
    let booleans = tag_values(xml, "boolean")
        .map(|text| text.trim().eq_ignore_ascii_case("true"))
        .collect();
    let string_count = u32::try_from(tag_values(xml, "string").count()).unwrap_or(0);
    Dialogue {
        floats,
        named,
        booleans,
        string_count,
    }
}

fn tag_values<'a>(xml: &'a str, tag: &str) -> impl Iterator<Item = &'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut rest = xml;
    std::iter::from_fn(move || {
        let start = rest.find(&open)? + open.len();
        let after = rest.get(start..)?;
        let end = after.find(&close)?;
        let value = after.get(..end)?;
        rest = after.get(end + close.len()..)?;
        Some(value)
    })
    .take(MAX_DIALOGUE_VALUES)
}
