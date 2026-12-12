//! The document. Bounds are game limits where one is known (sources in the
//! module docs of `mod.rs`), otherwise generous sanity bounds.

#[cfg(feature = "schemas")]
use schemars::JsonSchema;
use serde::Serialize;

use super::stats::Stats;

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One entry per `GTASAsf<N>.sav`, in slot order.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 99)))]
    pub slots: Vec<Slot>,
    /// Gameplay options from `GameUserSettings.ini` that change difficulty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// The number in `GTASAsf<N>.sav`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub slot: u32,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// Save format revision from the header (33 and 41 seen).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10_000)))]
    pub save_revision: u32,
    /// Hash of the game build that wrote the save (SIMPLE_VARIABLES).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub build_version_id: Option<u32>,
    /// Save time from the header (Unreal `FDateTime`), Unix seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 946_684_800, max = 4_102_444_800_i64))
    )]
    pub saved_at: Option<i64>,
    /// GXT key of the last mission passed, as the save menu shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[A-Z0-9_]{1,15}$")))]
    pub last_mission_passed_key: Option<String>,
    pub integrity: Integrity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock: Option<Clock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<World>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<Player>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story: Option<Story>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collectibles: Option<Collectibles>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activities: Option<Activities>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub safehouses: Option<Safehouses>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub territories: Option<Territories>,
    /// Cars parked in safehouse garages.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 80)))]
    pub garage_cars: Option<Vec<GarageCar>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shopping: Option<Shopping>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wardrobe: Option<Wardrobe>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<Stats>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The header's MD5 seal matches the file.
    pub checksum_valid: bool,
    /// Which form of the seal matched: revision 33 stores the digest,
    /// revision 41 stores it byte-inverted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seal_variant: Option<SealVariant>,
    /// The revision is repeated where expected and the header's mission key
    /// equals the one in SIMPLE_VARIABLES.
    pub header_consistent: bool,
    /// `MAIN.ONE_SIXTEENTH` reads 0.0625, so script globals were located.
    pub globals_located: bool,
    /// Named sections found, out of 28 (29 from revision 41).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 29)))]
    pub sections_found: u32,
    /// Float stats that were NaN or infinite (reported as 0).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 82)))]
    pub non_finite_stats: u32,
    /// The game's own "player has cheated" flag (SIMPLE_VARIABLES), set
    /// when a cheat code is entered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cheats_used: Option<bool>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SealVariant {
    Plain,
    Inverted,
}

/// The in-game clock and calendar.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Clock {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 12)))]
    pub month: u8,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 31)))]
    pub day: u8,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 23)))]
    pub hour: u8,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 59)))]
    pub minute: u8,
    /// 1 = Sunday .. 7 = Saturday.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub weekday: u8,
    /// Real milliseconds per game minute (1000 by default).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub ms_per_game_minute: u32,
    /// Game timer (`CTimer::m_snTimeInMilliseconds`) in seconds: play time
    /// of this story since the new game, pauses excluded.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub game_time_seconds: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// Island the player was on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<&'static str>,
    /// Interior id (0 = outside).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub area: i32,
    /// `eWeatherType` ids 0-22; forced is absent when not forced.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 22)))]
    pub old_weather: i16,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 22)))]
    pub new_weather: i16,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 22)))]
    pub forced_weather: Option<i16>,
    /// Highest wanted level allowed right now (0-6).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6)))]
    pub max_wanted_level: i32,
    /// The Los Santos riot is on (between Riot and End of the Line).
    pub riot_active: bool,
    /// Cells of the 10x10 map grid the player has explored.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub map_cells_visited: Option<u32>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Player {
    /// Cash in whole dollars.
    #[cfg_attr(feature = "schemas", schemars(range(min = -999_999_999, max = 999_999_999)))]
    pub money: i64,
    /// The HUD's rolling counter; equals `money` once it catches up.
    #[cfg_attr(feature = "schemas", schemars(range(min = -999_999_999, max = 999_999_999)))]
    pub display_money: i64,
    /// Health bar maximum (`m_nMaxHealth`).
    pub max_health: u8,
    /// Armour maximum: 100, 150 after vigilante level 12.
    pub max_armour: u8,
    /// Hours since CJ last ate.
    pub hours_without_eating: u8,
    /// Infinite sprint perk (a side-job reward).
    pub infinite_sprint: bool,
    /// Fast reload perk.
    pub fast_reload: bool,
    /// Firefighter level 12 reward.
    pub fireproof: bool,
    /// Girlfriend perk: keep weapons when busted.
    pub get_out_of_jail_free: bool,
    /// Girlfriend perk: keep weapons when wasted.
    pub free_health_care: bool,
    pub can_do_drive_by: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ped: Option<PlayerPed>,
}

/// The player ped record from POOLS.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayerPed {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub health: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub armour: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 12)))]
    pub active_weapon_slot: i8,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub fighting_style_id: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fighting_style: Option<&'static str>,
    /// Non-empty weapon slots.
    #[cfg_attr(feature = "schemas", schemars(length(max = 13)))]
    pub weapons: Vec<Weapon>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Weapon {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 12)))]
    pub slot: u8,
    /// `eWeaponType` id.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 46)))]
    pub weapon_id: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99_999)))]
    pub ammo_in_clip: i32,
    /// `CWeapon` caps total ammo at 99999.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99_999)))]
    pub total_ammo: i32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// The pause-menu completion: progress made / total progress * 100.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100.0)))]
    pub percent: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub progress_made: f64,
    /// 187 in every known build.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub total_progress: f64,
    /// The script's own copy of the percentage.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100.0)))]
    pub script_percent: Option<f64>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub missions_passed: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub total_missions: i64,
    /// Islands unlocked: 0 Los Santos only .. 4 the whole state.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub cities_unlocked: i64,
    /// End of the Line passed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_complete: Option<bool>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Story {
    /// Story missions passed, in strand order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 100)))]
    pub missions_passed: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub missions_passed_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub missions_total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 25)))]
    pub strands: Vec<Strand>,
    /// Catalina robberies passed.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub catalina_robberies: Vec<&'static str>,
    /// `CAT_COUNTER`: robberies done, 5 once all four are.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub catalina_counter: Option<i64>,
    /// King in Exile played (`FLAG_TRIGGER_TRAILOR_CUT` reached 2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub king_in_exile: Option<bool>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Strand {
    pub id: &'static str,
    /// The raw `FLAG_*_MISSION_COUNTER` value.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 100)))]
    pub counter: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub passed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub total: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    /// Gang tags sprayed (TAGS section, alpha above 228).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Counted>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshots: Option<Counted>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horseshoes: Option<Counted>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oysters: Option<Counted>,
    /// Indexes (TAGS order, 0-99) of the tags not sprayed yet. The save
    /// holds no tag positions.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 100), inner(range(max = 99)))
    )]
    pub tags_unsprayed: Option<Vec<u16>>,
    /// From the STUNTJUMPS section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unique_stunt_jumps: Option<StuntJumps>,
    /// What the 100% script has counted (`RETURNED_*` globals).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script_counted: Option<ScriptCounted>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Counted {
    /// 100 tags, 50 of each other kind.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub collected: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub total: i64,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StuntJumps {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 70)))]
    pub found: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 70)))]
    pub done: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 70)))]
    pub total: u32,
    /// Every jump in save order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 70)))]
    pub jumps: Vec<StuntJump>,
}

/// One `CStuntJump` record.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StuntJump {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 69)))]
    pub index: u8,
    /// Centre of the take-off box, world units, rounded to 0.1.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -4000.0, max = 4000.0)))]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -4000.0, max = 4000.0)))]
    pub y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1000.0, max = 2000.0)))]
    pub z: Option<f64>,
    /// Cash paid for the jump ($500 for every stock jump).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000)))]
    pub reward: i32,
    pub found: bool,
    pub done: bool,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ScriptCounted {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub tags: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    pub snapshots: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    pub horseshoes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    pub oysters: Option<i64>,
    /// Meaning unclear; 7 in finished saves.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub respect: Option<i64>,
    /// `RETURN_CITIES_PASSED`, 0-4.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub cities_passed: Option<i64>,
}

/// Side activities that count toward 100%, from script globals. Each is
/// absent when the save's symbol table lacks the global.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Activities {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taxi_driver: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paramedic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vigilante: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firefighter: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burglary: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pimping: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trucking: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quarry: Option<bool>,
    /// Freight train levels passed (0-2).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub freight_train_levels: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valet_parking: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub courier_los_santos: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub courier_san_fierro: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub courier_las_venturas: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driving_school: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pilot_school: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pilot_licence: Option<bool>,
    /// Pilot school reward cars unlocked: bronze, silver, gold.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub pilot_school_rewards: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bike_school: Option<bool>,
    /// Bike school tests with a gold medal.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub bike_school_golds: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boat_school: Option<bool>,
    /// Boat school tests with a gold medal.
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub boat_school_golds: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub race_tournament: Option<bool>,
    /// Street races with progress (`GOT_RACE_MADE_PROGRESS`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 30)))]
    pub races_won: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bmx_challenge: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nrg500_challenge: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kickstart: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blood_bowl: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chiliad_challenge: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub triathlons: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dirt_bike_challenge: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lowrider_challenge_unlocked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub export_lists_complete: Option<bool>,
    /// Ammu-Nation challenge rounds finished (level 4 each), 0-3.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub shooting_range_rounds: Option<u32>,
    /// Gym bosses beaten, which teaches their fighting style.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub gyms_beaten: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub basketball_unlocked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valet_unlocked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keycard_from_millie: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zero_rc_shop_bought: Option<bool>,
    /// Outfits unlocked (girlfriends and jobs).
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub outfits: Vec<&'static str>,
    /// Clothes shops bought from.
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub clothes_shops_visited: Vec<&'static str>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Safehouses {
    /// Bought safehouses (`ALREADY_BOUGHT_HOUSE`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 29)))]
    pub owned: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 29)))]
    pub owned_count: u32,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Territories {
    /// Zones each gang controls, counted like
    /// `CGangWars::UpdateTerritoryUnderControlPercentage` (ZONES section).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 380)))]
    pub grove_street: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 380)))]
    pub ballas: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 380)))]
    pub vagos: u32,
    /// The game's own share of gang zones held, 0-100 (GANGWARS section).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100.0)))]
    pub control_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gang_wars_active: Option<bool>,
    /// `PLAYER_TERRITORY_OWNED`: the script's percentage (35 needed for 100%).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub script_owned_percent: Option<i64>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GarageCar {
    /// Safehouse garage index (0-19) and parking place (0-3).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 19)))]
    pub garage: u8,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub place: u8,
    /// The safehouse of the garage, where known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub safehouse: Option<&'static str>,
    /// Where the car is parked, world units rounded to 0.1.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -4000.0, max = 4000.0)))]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -4000.0, max = 4000.0)))]
    pub y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1000.0, max = 2000.0)))]
    pub z: Option<f64>,
    /// Vehicle model id (400-611).
    #[cfg_attr(feature = "schemas", schemars(range(min = 400, max = 611)))]
    pub model_id: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<&'static str>,
    pub primary_color: CarColor,
    pub secondary_color: CarColor,
    /// Third and fourth colours, used by a few models only.
    pub tertiary_color: CarColor,
    pub quaternary_color: CarColor,
    /// Paint job index, 255 for none.
    pub paint_job: u8,
    /// Nitro charges left.
    pub nitro_boosts: u8,
    /// `eRadioID` the car radio is tuned to (13 is off).
    pub radio_station_id: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radio_station: Option<&'static str>,
    /// A 3-bit field in the game (`m_nBombOnBoard`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub bomb_type_id: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bomb_type: Option<&'static str>,
    /// Tuning parts fitted.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub mod_count: u8,
    #[cfg_attr(feature = "schemas", schemars(length(max = 15)))]
    pub mods: Vec<CarMod>,
    /// `CStoredCar` flag bits (GTAMods "Saves (GTA SA)"; the stereo,
    /// hydraulics and nitro bits match the fitted parts on the samples).
    pub bulletproof: bool,
    pub fireproof: bool,
    pub explosion_proof: bool,
    pub collision_proof: bool,
    pub melee_proof: bool,
    pub bass_boost: bool,
    pub hydraulics: bool,
    pub nitro: bool,
    /// The raw flag byte.
    pub flags: u8,
}

/// A `carcols.dat` colour.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CarColor {
    pub id: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'static str>,
    /// `#rrggbb`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rgb: Option<&'static str>,
}

/// A fitted tuning part.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CarMod {
    /// Component model id (1000-1193 in the stock game).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 32_767)))]
    pub id: u16,
    /// Shop category, such as `Spoiler` or `Wheels`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<&'static str>,
    /// Shop name, such as `Pro` or `Offroad`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'static str>,
    /// Model file name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<&'static str>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shopping {
    /// Shop items (clothes, haircuts, tattoos, food, mods) bought at least once.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub items_bought: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub buyable_items: u32,
    /// Script price changes in force.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10_000)))]
    pub price_modifiers: u32,
    /// The price changes themselves (`CShopping::AddPriceModifier`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 10_000)))]
    pub price_changes: Vec<PriceChange>,
    /// Car mods, food and weapons bought at least once, in `shopping.dat`
    /// order. Clothes, haircuts and tattoos are in `wardrobe.owned`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 10_000)))]
    pub bought: Vec<ShopItem>,
}

/// A script-set shop price. The key is the clothes key of a clothes,
/// haircut or tattoo item, or the model id of a car part
/// (`CShopping::GetKey`).
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PriceChange {
    pub key: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<&'static str>,
    pub price: i32,
}

/// One SHOPPING bought flag that is set.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ShopItem {
    /// Flag index (`shopping.dat` order).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9_999)))]
    pub index: u16,
    /// `car_mod`, `clothes`, `haircut`, `tattoo`, `food` or `weapon`; absent
    /// past the stock list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<&'static str>,
}

/// CJ's clothes. The job and girlfriend outfits and the clothes shops used
/// are in `activities` (`outfits`, `clothesShopsVisited`).
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Wardrobe {
    /// What CJ wears now, one entry per filled slot (the player's
    /// `CPedClothesDesc` in POOLS).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 19)))]
    pub worn: Option<Vec<WornClothing>>,
    /// Clothes, haircuts and tattoos bought (SHOPPING bought flags); bought
    /// clothes stay in the safehouse wardrobe.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 10_000)))]
    pub owned: Option<Vec<ShopItem>>,
}

/// One worn clothes slot. Item and model are the texture and model file
/// names the shops use; a key without a name (a modded item) is given raw.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WornClothing {
    pub slot: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_key: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_key: Option<u32>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Race {
    pub id: &'static str,
    /// Best finishing position, 0 when never finished.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32)))]
    pub best_position: Option<i64>,
    /// Best time in seconds, 0 when never finished.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 86_400)))]
    pub best_time_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 86_400)))]
    pub best_lap_seconds: Option<i64>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PedKills {
    pub ped_type: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub kills: i64,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RadioListen {
    pub station: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4_294_967)))]
    pub seconds: i64,
}

#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FlagStat {
    #[cfg_attr(feature = "schemas", schemars(range(min = 302, max = 343)))]
    pub id: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'static str>,
    pub value: i64,
}

/// Gameplay options from `GameUserSettings.ini`. Graphics, audio and
/// account fields are not read.
#[derive(Serialize)]
#[cfg_attr(feature = "schemas", derive(JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// Accessibility option that keeps CJ from dying.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invincible_mode: Option<bool>,
    /// Game speed, percent (100 = normal).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 1000.0)))]
    pub simulation_speed_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0.0, max = 100.0)))]
    pub aim_assist_sensitivity: Option<f64>,
    /// Raw option index.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub targeting: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub traffic: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classic_radar: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_limiter: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_target_outline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reduced_fov: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub color_blind_mode: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitles: Option<bool>,
    /// Raw language index.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub language: Option<u32>,
}
