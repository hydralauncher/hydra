//! The Stats block: 253 float stats (ids 0-252), 343 int stats (253-595) and 27 text stats
//! of 128 bytes each (ids 473-499 in the scripting enum, stored after the int stats, so the
//! int slots 473-595 are other counters that no source names). Ids
//! come from the scripting enum (`STAT_*` in DK22Pac/plugin-sdk `CStats.h`) and the GTAMods
//! "List of statistics (GTA4)" page, which also has the episode columns: The Lost and Damned
//! and The Ballad of Gay Tony reuse the story ids (0-39, 121-252) and TBoGT reuses some
//! IV-only ids for its mission stats.
//!
//! Times are stored in milliseconds, money in dollars, distances in world units (metres) and
//! the story stats as 0-100 percentages; float-stored counts are rounded.

use serde::Serialize;

use crate::bytes::{f32_le, i32_le};

use super::container::{Block, STATS_V1, STATS_V2};
use super::tables::{EPISODIC_WEAPONS, gxt_text};
use super::text::gxt_key;

/// Ids below this are floats, the rest ints.
const FLOAT_STATS: u16 = 253;
/// Float and int stats; the text stats follow them.
const VALUE_STATS: usize = 596;
const TEXT_STATS: usize = 27;
const TEXT_BYTES: usize = 128;
/// Every stat, in dwords: 596 values plus 27 texts of 32 dwords.
const STAT_DWORDS: usize = VALUE_STATS + TEXT_STATS * TEXT_BYTES / 4;
/// Script id of the first text stat (`STAT_ADDICTION_LEVEL`).
const FIRST_TEXT_ID: u16 = 473;

pub struct StatTable<'a> {
    values: &'a [u8],
    radio: Vec<f64>,
}

impl<'a> StatTable<'a> {
    pub fn read(block: &Block<'a>) -> Option<Self> {
        let payload = block.payload;
        let start = payload.len().checked_sub(STAT_DWORDS * 4)?;
        // The radio listening floats sit between the size dword and the stats; the newer
        // layout puts three constant dwords first.
        let (radio_at, stations) = match block.size {
            STATS_V1 => (4, 20),
            STATS_V2 => (0x10, 23),
            _ => (start, 0),
        };
        let radio = (0..stations)
            .map(|index| {
                let value = f32_le(payload, radio_at + index * 4).map_or(0.0, f64::from);
                round(if value.is_finite() { value } else { 0.0 }, 1)
            })
            .collect();
        Some(Self {
            values: payload.get(start..)?,
            radio,
        })
    }

    fn raw(&self, id: u16) -> f64 {
        let at = usize::from(id) * 4;
        if id < FLOAT_STATS {
            f32_le(self.values, at)
                .map(f64::from)
                .filter(|value| value.is_finite())
                .unwrap_or(0.0)
        } else {
            i32_le(self.values, at).map_or(0.0, f64::from)
        }
    }

    pub fn count(&self, id: u16) -> i64 {
        self.raw(id).round() as i64
    }

    pub fn seconds(&self, id: u16) -> i64 {
        (self.raw(id) / 1000.0).trunc() as i64
    }

    pub fn millis(&self, id: u16) -> i64 {
        self.raw(id).round() as i64
    }

    pub fn money(&self, id: u16) -> i64 {
        self.raw(id).round() as i64
    }

    pub fn percent(&self, id: u16) -> f64 {
        round(self.raw(id), 2)
    }

    pub fn meters(&self, id: u16) -> f64 {
        round(self.raw(id), 2)
    }

    pub fn number(&self, id: u16) -> f64 {
        round(self.raw(id), 3)
    }

    /// NaN or infinite float stats; `raw` reads them as 0.
    pub fn non_finite(&self) -> u32 {
        (0..FLOAT_STATS)
            .filter(|&id| {
                f32_le(self.values, usize::from(id) * 4).is_some_and(|value| !value.is_finite())
            })
            .count() as u32
    }

    /// The text stat at `index` (0-26): `Ok(None)` when empty, `Err(())` when it is not a
    /// plain GXT key.
    fn text(&self, index: usize) -> Result<Option<String>, ()> {
        let at = (VALUE_STATS + index * TEXT_BYTES / 4) * 4;
        let Some(bytes) = self.values.get(at..at + TEXT_BYTES) else {
            return Ok(None);
        };
        let Some(end) = bytes.iter().position(|&byte| byte == 0) else {
            return Err(());
        };
        if end == 0 {
            return Ok(None);
        }
        gxt_key(bytes.get(..end).unwrap_or_default())
            .map(Some)
            .ok_or(())
    }

    /// Every id that holds a non-zero value, with the value as stored.
    fn non_zero(&self) -> impl Iterator<Item = (u16, f64)> + '_ {
        (0..VALUE_STATS as u16)
            .map(|id| (id, self.raw(id)))
            .filter(|&(_, value)| value != 0.0)
    }
}

fn round(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (value * scale).round() / scale
}

/// A struct of stats read by id. Every field is non-negative; `max` adds the game's cap.
macro_rules! stat_group {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $(
                $(#[$field_meta:meta])*
                $field:ident: $ty:ty = $kind:ident($id:literal) $(max $max:literal)?,
            )*
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Serialize)]
        #[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            $(
                $(#[$field_meta])*
                #[cfg_attr(feature = "schemas", schemars(range(min = 0 $(, max = $max)?)))]
                pub $field: $ty,
            )*
        }

        impl $name {
            pub const IDS: &'static [u16] = &[$($id),*];

            pub fn read(table: &StatTable) -> Self {
                Self {
                    $($field: table.$kind($id),)*
                }
            }
        }
    };
}

stat_group! {
    /// Durations, whole seconds (stored as milliseconds).
    pub struct TimeStats {
        /// STAT_PLAYING_TIME: in-game play time of this save.
        playing_time_seconds: i64 = seconds(44),
        longest_non_stop_session_seconds: i64 = seconds(118),
        longest_cop_chase_seconds: i64 = seconds(45),
        last_cop_chase_seconds: i64 = seconds(47),
        six_star_wanted_seconds: i64 = seconds(46),
        in_water_seconds: i64 = seconds(49),
        shopping_seconds: i64 = seconds(50),
        in_cover_seconds: i64 = seconds(51),
        pool_seconds: i64 = seconds(52),
        darts_seconds: i64 = seconds(53),
        bowling_seconds: i64 = seconds(54),
        racing_seconds: i64 = seconds(55),
        qub3d_seconds: i64 = seconds(65),
        boat_ride_seconds: i64 = seconds(66),
        helicopter_ride_seconds: i64 = seconds(67),
        internet_seconds: i64 = seconds(68),
        phone_call_seconds: i64 = seconds(69),
        walking_seconds: i64 = seconds(70),
        driving_car_seconds: i64 = seconds(71),
        flying_helicopter_seconds: i64 = seconds(72),
        riding_bike_seconds: i64 = seconds(73),
        driving_boat_seconds: i64 = seconds(74),
        swimming_seconds: i64 = seconds(75),
        flight_seconds: i64 = seconds(114),
        telescope_seconds: i64 = seconds(467),
    }
}

stat_group! {
    /// Distances in metres and vehicle stunt records.
    pub struct TravelStats {
        by_helicopter_meters: f64 = meters(76),
        by_car_meters: f64 = meters(77),
        by_bike_meters: f64 = meters(78),
        by_boat_meters: f64 = meters(79),
        on_foot_meters: f64 = meters(80),
        swum_meters: f64 = meters(81),
        by_train_meters: f64 = meters(85),
        as_taxi_passenger_meters: f64 = meters(86),
        longest_two_wheel_meters: f64 = meters(82),
        longest_stoppie_meters: f64 = meters(83),
        longest_wheelie_meters: f64 = meters(84),
        farthest_jump_meters: f64 = meters(87),
        highest_jump_meters: f64 = meters(88),
        longest_free_fall_meters: f64 = meters(89),
        longest_stoppie_ms: i64 = millis(111),
        longest_wheelie_ms: i64 = millis(112),
        longest_two_wheel_ms: i64 = millis(113),
        /// STAT_BIKE_OR_CAR_AVERAGE_SPEED as stored; its unit is not documented.
        average_vehicle_speed: f64 = number(42),
        flips: i64 = count(264),
        most_air_spins: i64 = count(265),
        air_launches: i64 = count(266),
        bridges_flown_under: i64 = count(281),
        helicopter_tours: i64 = count(267),
        taxis_hailed: i64 = count(268),
        taxi_fares_completed: i64 = count(258),
        /// Stunt jumps; IV has 50, the episodes none.
        stunt_jumps_found: i64 = count(269) max 50,
        stunt_jumps_completed: i64 = count(270) max 50,
    }
}

stat_group! {
    /// Dollars earned and spent.
    pub struct MoneyStats {
        made_from_missions: i64 = money(93),
        made_from_vigilante: i64 = money(100),
        made_from_street_races: i64 = money(109),
        made_from_stunt_jumps: i64 = money(116),
        picked_up_on_street: i64 = money(117),
        made_from_vehicle_thefts: i64 = money(119),
        made_from_random_peds: i64 = money(120),
        spent_on_pay_n_spray: i64 = money(90),
        spent_on_dates: i64 = money(91),
        spent_on_clothes: i64 = money(92),
        spent_in_bars_and_clubs: i64 = money(94),
        spent_on_prostitutes: i64 = money(95),
        spent_in_strip_clubs: i64 = money(96),
        spent_on_food: i64 = money(97),
        spent_on_taxis: i64 = money(98),
        lost_on_street_races: i64 = money(99),
        spent_on_police_bribes: i64 = money(101),
        spent_on_health_care: i64 = money(102),
        given_to_tramps: i64 = money(103),
        spent_on_vendors: i64 = money(104),
        spent_on_binoculars: i64 = money(105),
        spent_in_gun_shops: i64 = money(106),
        most_spent_on_a_date: i64 = money(107),
        /// STAT_CURRENT_MONEY; lags the player's cash between updates.
        current_money: i64 = money(108) max 2147483647,
    }
}

stat_group! {
    pub struct MissionStats {
        passed: i64 = count(253),
        failed: i64 = count(254),
        attempted: i64 = count(255),
        replays_used: i64 = count(256),
        saves_made: i64 = count(420),
        mocap_cutscenes_watched: i64 = count(371),
        mocap_cutscenes_skipped: i64 = count(370),
        cutscenes_watched: i64 = count(373),
        cutscenes_skipped: i64 = count(372),
        /// STAT_RESPECT_TOTAL as stored.
        respect_total: f64 = number(115),
    }
}

stat_group! {
    pub struct CombatStats {
        people_killed: i64 = count(257),
        legitimate_kills: i64 = count(421),
        kills_since_last_save: i64 = count(271),
        criminals_killed: i64 = count(273),
        people_run_down: i64 = count(262),
        headshot_kills: i64 = count(289),
        melee_kills: i64 = count(290),
        armed_kills: i64 = count(291),
        /// Kills while free aiming (the stats screen shows it as a share of all kills).
        free_aim_kills: i64 = count(41),
        successful_counters: i64 = count(292),
        bullets_fired: i64 = count(287),
        bullets_hit: i64 = count(288),
        shooting_accuracy_percent: f64 = percent(40) max 100,
        people_wasted_by_others: i64 = count(461),
        enemy_gang_members_killed: i64 = count(464),
        friendly_gang_members_killed: i64 = count(465),
        explosions: i64 = count(293),
        cars_exploded: i64 = count(294),
        bikes_exploded: i64 = count(295),
        boats_exploded: i64 = count(296),
        helicopters_exploded: i64 = count(297),
        planes_exploded: i64 = count(468),
        tires_popped: i64 = count(298),
        weapons_picked_up: i64 = count(299),
        fires_started: i64 = count(272),
        /// STAT_FIRES_STARTED_INT, a second fire counter.
        fires_started_total: i64 = count(449),
        explosives_used_kg: i64 = count(447),
        times_died: i64 = count(261),
        times_busted: i64 = count(419),
        died_by_melee: i64 = count(311),
        shot_to_death: i64 = count(312),
        blown_up: i64 = count(313),
        run_over: i64 = count(314),
    }
}

stat_group! {
    /// Kills per weapon (STAT_KILLS_WITH_*).
    pub struct WeaponKills {
        unarmed: i64 = count(375),
        baseball_bat: i64 = count(376),
        pool_cue: i64 = count(377),
        knife: i64 = count(378),
        grenade: i64 = count(379),
        molotov: i64 = count(380),
        rocket: i64 = count(381),
        pistol: i64 = count(382),
        combat_pistol: i64 = count(383),
        pump_shotgun: i64 = count(384),
        combat_shotgun: i64 = count(385),
        micro_smg: i64 = count(386),
        smg: i64 = count(387),
        assault_rifle: i64 = count(388),
        carbine_rifle: i64 = count(389),
        combat_sniper: i64 = count(390),
        sniper_rifle: i64 = count(391),
        rpg: i64 = count(392),
        flame_thrower: i64 = count(393),
        minigun: i64 = count(394),
    }
}

/// STAT_KILLS_WITH_EPISODIC_1..24: weapons 21-44, the episodes' own guns.
const EPISODIC_KILLS: std::ops::Range<u16> = 395..419;
const FIRST_EPISODIC_WEAPON: u8 = 21;

stat_group! {
    pub struct CrimeStats {
        stars_attained: i64 = count(278),
        stars_evaded: i64 = count(279),
        cars_stolen: i64 = count(274),
        bikes_stolen: i64 = count(275),
        boats_stolen: i64 = count(276),
        helicopters_stolen: i64 = count(277),
        vehicles_exported: i64 = count(280),
        vehicles_imported: i64 = count(462),
        exotic_exports: i64 = count(469),
        cars_sold_to_stevie: i64 = count(285),
        drug_packages_delivered: i64 = count(284),
        pay_n_spray_visits: i64 = count(282),
        times_cheated: i64 = count(259),
        /// Police computer Most Wanted targets: 30 in IV.
        most_wanted_completed: i64 = count(360) max 30,
        vigilante_missions: i64 = count(359),
    }
}

stat_group! {
    pub struct LifeStats {
        days_passed: i64 = count(260),
        /// Islands opened by the story: 1 (Broker, Dukes, Bohan) to 3.
        islands_unlocked: i64 = count(363) max 3,
        random_characters_met: i64 = count(286),
        /// Flying rats; IV has 200.
        pigeons_exterminated: i64 = count(361) max 200,
        first_aid_collected: i64 = count(362),
        texts_received: i64 = count(300),
        calls_made: i64 = count(301),
        calls_received: i64 = count(302),
        emails_sent: i64 = count(305),
        emails_received: i64 = count(368),
        photos_taken: i64 = count(369),
        prostitute_visits: i64 = count(303),
        tramps_given_money: i64 = count(304),
        meals_eaten: i64 = count(306),
        hotdogs_eaten: i64 = count(307),
        burgers_eaten: i64 = count(308),
        nuts_eaten: i64 = count(309),
        sodas_drunk: i64 = count(374),
        binoculars_used: i64 = count(310),
        times_got_drunk: i64 = count(283),
        scored_with_girl: i64 = count(315),
        dates: i64 = count(364),
        successful_dates: i64 = count(365),
        bad_dates: i64 = count(366),
        girls_dumped: i64 = count(367),
    }
}

stat_group! {
    pub struct MinigameStats {
        pool_wins: i64 = count(316),
        pool_defeats: i64 = count(317),
        pool_break_clearances: i64 = count(318),
        darts_wins: i64 = count(319),
        darts_defeats: i64 = count(320),
        darts_180s: i64 = count(321),
        darts_bullseyes: i64 = count(322),
        darts_shortest_checkout: i64 = count(323),
        /// Ten-pin bowling: 300 is a perfect game.
        bowling_high_score: i64 = count(324) max 300,
        bowling_wins: i64 = count(325),
        bowling_draws: i64 = count(326),
        bowling_defeats: i64 = count(327),
        bowling_spares: i64 = count(328),
        bowling_perfects: i64 = count(329),
        bowling_strikes: i64 = count(330),
        races_won: i64 = count(332),
        races_lost: i64 = count(331),
        qub3d_high_score: i64 = count(351),
    }
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EpisodicWeaponKills {
    #[cfg_attr(feature = "schemas", schemars(range(min = 21, max = 44)))]
    pub weapon_id: u8,
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub weapon: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub kills: i64,
}

/// Stats every episode keeps under the same ids.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GeneralStats {
    pub time: TimeStats,
    pub travel: TravelStats,
    pub money: MoneyStats,
    pub missions: MissionStats,
    pub combat: CombatStats,
    pub weapon_kills: WeaponKills,
    /// Kills with the episodes' weapons (EPISODIC_1-24, weapon ids 21-44), in id order.
    #[cfg_attr(feature = "schemas", schemars(length(min = 24, max = 24)))]
    pub episodic_weapon_kills: Vec<EpisodicWeaponKills>,
    pub crime: CrimeStats,
    pub life: LifeStats,
    pub minigames: MinigameStats,
}

impl GeneralStats {
    fn read(table: &StatTable) -> Self {
        Self {
            time: TimeStats::read(table),
            travel: TravelStats::read(table),
            money: MoneyStats::read(table),
            missions: MissionStats::read(table),
            combat: CombatStats::read(table),
            weapon_kills: WeaponKills::read(table),
            episodic_weapon_kills: EPISODIC_KILLS
                .zip(EPISODIC_WEAPONS)
                .zip(FIRST_EPISODIC_WEAPON..)
                .map(|((id, weapon), weapon_id)| EpisodicWeaponKills {
                    weapon_id,
                    weapon,
                    kills: table.count(id),
                })
                .collect(),
            crime: CrimeStats::read(table),
            life: LifeStats::read(table),
            minigames: MinigameStats::read(table),
        }
    }

    fn covers(id: u16) -> bool {
        EPISODIC_KILLS.contains(&id)
            || [
                TimeStats::IDS,
                TravelStats::IDS,
                MoneyStats::IDS,
                MissionStats::IDS,
                CombatStats::IDS,
                WeaponKills::IDS,
                CrimeStats::IDS,
                LifeStats::IDS,
                MinigameStats::IDS,
            ]
            .iter()
            .any(|ids| ids.contains(&id))
    }
}

stat_group! {
    /// Friends' like and respect (0-100) and hangouts.
    pub struct IvFriends {
        roman_like_percent: f64 = percent(1) max 100,
        roman_respect_percent: f64 = percent(2) max 100,
        jacob_like_percent: f64 = percent(5) max 100,
        jacob_respect_percent: f64 = percent(6) max 100,
        dwayne_like_percent: f64 = percent(11) max 100,
        dwayne_respect_percent: f64 = percent(12) max 100,
        brucie_like_percent: f64 = percent(14) max 100,
        brucie_respect_percent: f64 = percent(15) max 100,
        packie_like_percent: f64 = percent(20) max 100,
        packie_respect_percent: f64 = percent(21) max 100,
        activities_with_roman: i64 = count(354),
        activities_with_jacob: i64 = count(355),
        activities_with_brucie: i64 = count(356),
        activities_with_dwayne: i64 = count(357),
        activities_with_packie: i64 = count(358),
    }
}

stat_group! {
    /// Each mission giver's strand, 0-100.
    pub struct IvMissionProgress {
        roman_percent: f64 = percent(3) max 100,
        vlad_percent: f64 = percent(4) max 100,
        jacob_percent: f64 = percent(7) max 100,
        faustin_percent: f64 = percent(8) max 100,
        manny_percent: f64 = percent(9) max 100,
        elizabeta_percent: f64 = percent(10) max 100,
        dwayne_percent: f64 = percent(13) max 100,
        brucie_percent: f64 = percent(16) max 100,
        playboy_x_percent: f64 = percent(17) max 100,
        francis_percent: f64 = percent(18) max 100,
        ulpc_percent: f64 = percent(19) max 100,
        packie_percent: f64 = percent(22) max 100,
        ray_percent: f64 = percent(23) max 100,
        gerry_percent: f64 = percent(24) max 100,
        derrick_percent: f64 = percent(25) max 100,
        bernie_percent: f64 = percent(26) max 100,
        bell_percent: f64 = percent(27) max 100,
        gambetti_percent: f64 = percent(28) max 100,
        jimmy_percent: f64 = percent(29) max 100,
    }
}

stat_group! {
    /// Girlfriends' fondness and trust, 0-100.
    pub struct IvGirlfriends {
        michelle_fondness_percent: f64 = percent(36) max 100,
        michelle_trust_percent: f64 = percent(37) max 100,
        kate_fondness_percent: f64 = percent(38) max 100,
        kate_trust_percent: f64 = percent(39) max 100,
        carmen_fondness_percent: f64 = percent(30) max 100,
        carmen_trust_percent: f64 = percent(31) max 100,
        alex_fondness_percent: f64 = percent(32) max 100,
        alex_trust_percent: f64 = percent(33) max 100,
        kiki_fondness_percent: f64 = percent(34) max 100,
        kiki_trust_percent: f64 = percent(35) max 100,
    }
}

stat_group! {
    /// Brucie's street races: best lap times (milliseconds), wins and races run.
    pub struct IvStreetRaces {
        south_broker_record_ms: i64 = millis(56),
        airport_run_record_ms: i64 = millis(57),
        dukes_boulevard_record_ms: i64 = millis(58),
        south_algonquin_record_ms: i64 = millis(59),
        star_junction_record_ms: i64 = millis(60),
        road_to_bohan_record_ms: i64 = millis(61),
        north_alderney_record_ms: i64 = millis(62),
        elevated_record_ms: i64 = millis(63),
        south_alderney_record_ms: i64 = millis(64),
        south_broker_wins: i64 = count(333),
        south_broker_races: i64 = count(334),
        airport_run_wins: i64 = count(335),
        airport_run_races: i64 = count(336),
        dukes_boulevard_wins: i64 = count(337),
        dukes_boulevard_races: i64 = count(338),
        south_algonquin_wins: i64 = count(339),
        south_algonquin_races: i64 = count(340),
        star_junction_wins: i64 = count(341),
        star_junction_races: i64 = count(342),
        road_to_bohan_wins: i64 = count(343),
        road_to_bohan_races: i64 = count(344),
        north_alderney_wins: i64 = count(345),
        north_alderney_races: i64 = count(346),
        elevated_wins: i64 = count(347),
        elevated_races: i64 = count(348),
        south_alderney_wins: i64 = count(349),
        south_alderney_races: i64 = count(350),
    }
}

stat_group! {
    pub struct IvProgress {
        /// STAT_GAME_PROGRESS: the stats screen's completion percent.
        game_progress_percent: f64 = percent(0) max 100,
        boat_tour_destinations: i64 = count(352),
        helicopter_tour_destinations: i64 = count(353),
    }
}

/// Niko's story stats (ids the episodes reuse for their own).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IvStats {
    #[serde(flatten)]
    pub progress: IvProgress,
    pub mission_progress: IvMissionProgress,
    pub friends: IvFriends,
    pub girlfriends: IvGirlfriends,
    pub street_races: IvStreetRaces,
}

impl IvStats {
    fn read(table: &StatTable) -> Self {
        Self {
            progress: IvProgress::read(table),
            mission_progress: IvMissionProgress::read(table),
            friends: IvFriends::read(table),
            girlfriends: IvGirlfriends::read(table),
            street_races: IvStreetRaces::read(table),
        }
    }

    fn covers(id: u16) -> bool {
        [
            IvProgress::IDS,
            IvMissionProgress::IDS,
            IvFriends::IDS,
            IvGirlfriends::IDS,
            IvStreetRaces::IDS,
        ]
        .iter()
        .any(|ids| ids.contains(&id))
    }
}

stat_group! {
    /// Johnny's stats in The Lost and Damned.
    pub struct TladStats {
        game_progress_percent: f64 = percent(133) max 100,
        billy_progress_percent: f64 = percent(121) max 100,
        jim_progress_percent: f64 = percent(122) max 100,
        jim_respect_percent: f64 = percent(123) max 100,
        jim_like_percent: f64 = percent(124) max 100,
        stubbs_progress_percent: f64 = percent(125) max 100,
        ashley_progress_percent: f64 = percent(126) max 100,
        elizabeta_progress_percent: f64 = percent(127) max 100,
        ray_progress_percent: f64 = percent(128) max 100,
        terry_respect_percent: f64 = percent(129) max 100,
        terry_like_percent: f64 = percent(130) max 100,
        clay_respect_percent: f64 = percent(131) max 100,
        clay_like_percent: f64 = percent(132) max 100,
        terry_toughness: f64 = number(168),
        clay_toughness: f64 = number(169),
        times_backup_called: i64 = count(167),
        /// TLAD has 50 seagulls.
        seagulls_exterminated: i64 = count(143) max 50,
        gang_wars_completed: i64 = count(177),
        bike_race_wins: i64 = count(142),
        racers_knocked_off_bikes: i64 = count(138),
        bikes_delivered: i64 = count(144),
        stubbs_laundry_washed: i64 = count(145),
        air_hockey_played: i64 = count(136),
        air_hockey_won: i64 = count(137),
        hi_lo_played: i64 = count(178),
        hi_lo_won: i64 = count(179),
        arm_wrestling_played: i64 = count(180),
        arm_wrestling_won: i64 = count(181),
    }
}

stat_group! {
    /// Luis's stats in The Ballad of Gay Tony.
    pub struct TbogtGeneral {
        game_progress_percent: f64 = percent(187) max 100,
        tony_progress_percent: f64 = percent(188) max 100,
        yusuf_progress_percent: f64 = percent(191) max 100,
        mori_progress_percent: f64 = percent(192) max 100,
        henrique_like_percent: f64 = percent(195) max 100,
        henrique_respect_percent: f64 = percent(196) max 100,
        /// The wiki lists id 198 twice; 197 is the gap left for Armando's progress.
        armando_progress_percent: f64 = percent(197) max 100,
        armando_like_percent: f64 = percent(198) max 100,
        armando_respect_percent: f64 = percent(199) max 100,
        ray_bulgarin_progress_percent: f64 = percent(200) max 100,
        rocco_progress_percent: f64 = percent(201) max 100,
        /// TBoGT has 50 seagulls.
        seagulls_exterminated: i64 = count(211) max 50,
        base_jumps_completed: i64 = count(207),
        chute_open_height_meters: f64 = meters(208),
        drug_wars_completed: i64 = count(243),
        club_missions_completed: i64 = count(244),
        cage_fights_won: i64 = count(209),
        cage_fighter_money_won: i64 = money(229),
        cage_fighter_money_spent: i64 = money(236),
        base_jump_money: i64 = money(235),
        races_won: i64 = count(210),
        golf_played: i64 = count(245),
        golf_won: i64 = count(246),
        golf_flags_hit: i64 = count(212),
        champagne_downed: i64 = count(203),
        times_thrown_up: i64 = count(204),
        drinking_wins: i64 = count(205),
        people_impressed_dancing: i64 = count(206),
        air_hockey_played: i64 = count(136),
        air_hockey_won: i64 = count(137),
    }
}

/// TBoGT mission stats from the GTAMods list (not seen in the corpus): each mission's overall
/// rating and its per-objective stats, keyed by snake_case names.
const TBOGT_MISSION_STATS: &[(u16, &str)] = &[
    (189, "i_luv_lc_rating"),
    (190, "chinese_takeout_rating"),
    (193, "practice_swing_rating"),
    (194, "blog_this_1_rating"),
    (202, "mommas_boy_rating"),
    (213, "sexy_time_rating"),
    (214, "high_dive_rating"),
    (215, "caught_with_your_pants_down_rating"),
    (216, "kibbutz_number_one_rating"),
    (217, "this_aint_checkers_rating"),
    (218, "corner_kids_rating"),
    (219, "clocking_off_rating"),
    (220, "bang_bang_rating"),
    (221, "blog_this_2_rating"),
    (222, "boulevard_baby_rating"),
    (223, "not_so_fast_rating"),
    (224, "ladies_night_rating"),
    (225, "no_3_rating"),
    (226, "going_deep_rating"),
    (227, "dropping_in_rating"),
    (230, "in_the_crosshairs_rating"),
    (231, "for_the_man_who_has_everything_rating"),
    (232, "ladies_half_price_rating"),
    (233, "partys_over_rating"),
    (234, "departure_time_rating"),
    (237, "frosting_on_the_cake_rating"),
    (1, "departure_time_headshots"),
    (2, "departure_time_accuracy"),
    (3, "kibbutz_number_one_completion"),
    (4, "kibbutz_number_one_time"),
    (5, "kibbutz_number_one_player_damage"),
    (6, "kibbutz_number_one_boat_damage"),
    (7, "kibbutz_number_one_headshots"),
    (8, "kibbutz_number_one_accuracy"),
    (9, "kibbutz_number_one_quickdraw_rpg"),
    (10, "kibbutz_number_one_top_boat_speed"),
    (11, "this_aint_checkers_completion"),
    (12, "this_aint_checkers_time"),
    (13, "this_aint_checkers_player_damage"),
    (14, "this_aint_checkers_perfect_landing"),
    (15, "this_aint_checkers_always_first"),
    (16, "no_3_completion"),
    (17, "no_3_time"),
    (19, "no_3_top_speed"),
    (20, "no_3_car_damage"),
    (21, "no_3_followed_close"),
    (22, "sexy_time_completion"),
    (23, "sexy_time_time"),
    (24, "sexy_time_player_damage"),
    (27, "sexy_time_boats_destroyed"),
    (28, "high_dive_completion"),
    (29, "high_dive_time"),
    (30, "high_dive_player_damage"),
    (31, "high_dive_headshots"),
    (32, "high_dive_accuracy"),
    (33, "high_dive_helicopters_destroyed"),
    (34, "high_dive_freefall_time"),
    (35, "caught_with_your_pants_down_completion"),
    (36, "caught_with_your_pants_down_time"),
    (37, "caught_with_your_pants_down_player_damage"),
    (38, "caught_with_your_pants_down_cop_cars_destroyed"),
    (39, "caught_with_your_pants_down_tank_damage"),
    (121, "i_luv_lc_completion"),
    (122, "i_luv_lc_time"),
    (123, "departure_time_player_damage"),
    (124, "caught_with_your_pants_down_sharpshooter"),
    (125, "for_the_man_who_has_everything_completion"),
    (126, "for_the_man_who_has_everything_player_damage"),
    (127, "for_the_man_who_has_everything_time"),
    (128, "for_the_man_who_has_everything_duck_chopper"),
    (129, "for_the_man_who_has_everything_helicopters_destroyed"),
    (130, "corner_kids_completion"),
    (131, "corner_kids_time"),
    (132, "corner_kids_player_damage"),
    (133, "corner_kids_headshots"),
    (134, "corner_kids_accuracy"),
    (135, "clocking_off_completion"),
    (138, "clocking_off_time"),
    (139, "clocking_off_player_damage"),
    (140, "clocking_off_headshots"),
    (141, "clocking_off_accuracy"),
    (142, "mommas_boy_completion"),
    (143, "mommas_boy_time"),
    (144, "mommas_boy_player_damage"),
    (145, "mommas_boy_crowd_helped"),
    (146, "mommas_boy_counter_finish"),
    (147, "going_deep_completion"),
    (148, "going_deep_time"),
    (149, "going_deep_player_damage"),
    (150, "going_deep_headshots"),
    (151, "going_deep_accuracy"),
    (152, "going_deep_vehicles_destroyed"),
    (153, "going_deep_bomb_hidden"),
    (154, "going_deep_sticky_bomb_carnage"),
    (155, "dropping_in_completion"),
    (156, "dropping_in_time"),
    (157, "dropping_in_player_damage"),
    (159, "dropping_in_accuracy"),
    (160, "dropping_in_landing_distance"),
    (161, "dropping_in_ashvilli_plummet"),
    (162, "dropping_in_truck_landing"),
    (163, "in_the_crosshairs_completion"),
    (164, "in_the_crosshairs_time"),
    (165, "in_the_crosshairs_player_damage"),
    (166, "in_the_crosshairs_headshots"),
    (167, "in_the_crosshairs_accuracy"),
    (168, "in_the_crosshairs_four_shots_four_snipers"),
    (169, "partys_over_completion"),
    (170, "partys_over_time"),
    (171, "partys_over_player_damage"),
    (172, "partys_over_headshots"),
    (173, "partys_over_accuracy"),
    (174, "partys_over_enemy_cars_destroyed"),
    (175, "ladies_night_completion"),
    (176, "ladies_night_time"),
    (177, "ladies_night_helicopter_damage"),
    (178, "ladies_night_low_fly"),
    (179, "ladies_night_close_pursuit"),
    (238, "bang_bang_completion"),
    (239, "bang_bang_time"),
    (240, "bang_bang_player_damage"),
    (241, "bang_bang_no_bombs_wasted"),
    (242, "frosting_on_the_cake_completion"),
    (335, "chinese_takeout_completion"),
    (336, "chinese_takeout_time"),
    (337, "chinese_takeout_player_damage"),
    (338, "chinese_takeout_accuracy"),
    (339, "chinese_takeout_all_headshots"),
    (340, "practice_swing_completion"),
    (341, "practice_swing_time"),
    (342, "practice_swing_player_damage"),
    (343, "practice_swing_headshots"),
    (344, "practice_swing_accuracy"),
    (345, "practice_swing_golf_accuracy"),
    (346, "blog_this_1_completion"),
    (347, "blog_this_1_time"),
    (348, "blog_this_1_car_damage"),
    (349, "boulevard_baby_completion"),
    (350, "boulevard_baby_time"),
    (352, "boulevard_baby_player_damage"),
    (353, "boulevard_baby_groove_on"),
    (354, "boulevard_baby_good_guy"),
    (355, "blog_this_2_completion"),
    (356, "blog_this_2_time"),
    (357, "blog_this_2_player_damage"),
    (358, "blog_this_2_time_to_catch_blogger"),
    (423, "ladies_half_price_completion"),
    (424, "ladies_half_price_time"),
    (426, "ladies_half_price_hanger_on_time"),
    (427, "departure_time_completion"),
    (428, "departure_time_time"),
    (460, "not_so_fast_helicopter_damage"),
    (470, "not_so_fast_time"),
    (471, "not_so_fast_player_damage"),
];

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NamedStat {
    #[cfg_attr(feature = "schemas", schemars(range(max = 595)))]
    pub id: u16,
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub key: &'static str,
    /// As stored: percentages, milliseconds or counts depending on the stat.
    pub value: f64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TbogtStats {
    #[serde(flatten)]
    pub general: TbogtGeneral,
    /// Mission ratings and objectives with a non-zero value.
    #[cfg_attr(feature = "schemas", schemars(length(max = 160)))]
    pub missions: Vec<NamedStat>,
}

impl TbogtStats {
    fn read(table: &StatTable) -> Self {
        Self {
            general: TbogtGeneral::read(table),
            missions: TBOGT_MISSION_STATS
                .iter()
                .map(|&(id, key)| NamedStat {
                    id,
                    key,
                    value: table.number(id),
                })
                .filter(|stat| stat.value != 0.0)
                .collect(),
        }
    }

    fn covers(id: u16) -> bool {
        TbogtGeneral::IDS.contains(&id)
            || TBOGT_MISSION_STATS
                .iter()
                .any(|&(stat_id, _)| stat_id == id)
    }
}

/// A GXT key the game resolves through its text tables, with the English text where the
/// public text dump has it (radio stations, activities, addiction levels, distance bands,
/// player images, transport types and colour groups; not vehicles, places or shops).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GxtText {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub text: Option<&'static str>,
}

impl GxtText {
    fn new(key: String) -> Self {
        let text = gxt_text(&key);
        Self { key, text }
    }
}

/// The text stats: GXT keys of the stats screen's "favourite" lines (`RADIO_13`, `ALBANY`,
/// `statAct_4`, ...). Keys are language independent.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Favorites {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub addiction_level: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radio_station: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub least_favorite_radio_station: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transport: Option<GxtText>,
    /// Vehicle model names (`ALBANY`, `PCJ`, `SQUALO`, `MAVERICK`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub car: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bike: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boat: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub helicopter: Option<GxtText>,
    /// STAT_MILES_TRAVELLED: a distance band key (`distan_0` to `distan_8`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance_travelled_band: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player_image: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub car_color: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_vehicle_speed: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_place: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roman_hangout: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jacob_hangout: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brucie_hangout: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dwayne_hangout: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub packie_hangout: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shop: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub website: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jim_activity: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terry_activity: Option<GxtText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clay_activity: Option<GxtText>,
}

/// Text stat slot (id - 473) of STAT_LAST_MISSION_NAME.
const LAST_MISSION_TEXT: usize = 21;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RawStat {
    #[cfg_attr(feature = "schemas", schemars(range(max = 595)))]
    pub id: u16,
    pub value: f64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RawText {
    #[cfg_attr(feature = "schemas", schemars(range(min = 473, max = 499)))]
    pub id: u16,
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[A-Za-z0-9_]{1,64}$"))
    )]
    pub value: String,
}

/// Which story the save belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Episode {
    /// Grand Theft Auto IV (Niko).
    Iv,
    /// The Lost and Damned (Johnny).
    Tlad,
    /// The Ballad of Gay Tony (Luis).
    Tbogt,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub general: GeneralStats,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iv: Option<IvStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tlad: Option<TladStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tbogt: Option<TbogtStats>,
    pub favorites: Favorites,
    /// Listening time per radio station in the game's internal station order (20 stations
    /// before CE 1.2.0.43, 23 after). Seconds, judging by totals against driving time.
    #[cfg_attr(feature = "schemas", schemars(length(max = 23), inner(range(min = 0))))]
    pub radio_listening_seconds: Vec<f64>,
    /// Non-zero stats this document does not name, value as stored.
    #[cfg_attr(feature = "schemas", schemars(length(max = 596)))]
    pub other: Vec<RawStat>,
    /// Text stats this document does not name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 27)))]
    pub other_texts: Vec<RawText>,
}

pub struct StatsRead {
    pub stats: Stats,
    pub non_finite: u32,
    pub invalid_texts: u32,
}

/// The last-mission GXT key alone, which episode detection needs before the rest is read.
pub fn last_mission_key(table: &StatTable) -> Option<String> {
    table.text(LAST_MISSION_TEXT).ok().flatten()
}

pub fn read(table: &StatTable, episode: Episode) -> StatsRead {
    let mut invalid_texts = 0;
    let mut texts: Vec<Option<String>> = (0..TEXT_STATS)
        .map(|index| {
            table.text(index).unwrap_or_else(|()| {
                invalid_texts += 1;
                None
            })
        })
        .collect();
    let mut take = |index: usize| texts.get_mut(index).and_then(Option::take);
    let favorites = Favorites {
        addiction_level: take(0).map(GxtText::new),
        radio_station: take(1).map(GxtText::new),
        least_favorite_radio_station: take(2).map(GxtText::new),
        transport: take(3).map(GxtText::new),
        car: take(4).map(GxtText::new),
        bike: take(5).map(GxtText::new),
        boat: take(6).map(GxtText::new),
        helicopter: take(7).map(GxtText::new),
        distance_travelled_band: take(8).map(GxtText::new),
        player_image: take(9).map(GxtText::new),
        car_color: take(10).map(GxtText::new),
        top_vehicle_speed: take(11).map(GxtText::new),
        date_place: take(12).map(GxtText::new),
        activity: take(13).map(GxtText::new),
        roman_hangout: take(14).map(GxtText::new),
        jacob_hangout: take(15).map(GxtText::new),
        brucie_hangout: take(16).map(GxtText::new),
        dwayne_hangout: take(17).map(GxtText::new),
        packie_hangout: take(18).map(GxtText::new),
        shop: take(19).map(GxtText::new),
        website: take(20).map(GxtText::new),
        jim_activity: take(22).map(GxtText::new),
        terry_activity: take(23).map(GxtText::new),
        clay_activity: take(24).map(GxtText::new),
    };
    // The slot reports it as `lastMission.gxtKey`.
    take(LAST_MISSION_TEXT);
    let other_texts = texts
        .into_iter()
        .enumerate()
        .filter_map(|(index, text)| {
            Some(RawText {
                id: FIRST_TEXT_ID + index as u16,
                value: text?,
            })
        })
        .collect();

    let covered = |id: u16| {
        GeneralStats::covers(id)
            || match episode {
                Episode::Iv => IvStats::covers(id),
                Episode::Tlad => TladStats::IDS.contains(&id),
                Episode::Tbogt => TbogtStats::covers(id),
            }
    };
    let other = table
        .non_zero()
        .filter(|&(id, _)| !covered(id))
        .map(|(id, value)| RawStat {
            id,
            value: round(value, 3),
        })
        .collect();

    StatsRead {
        stats: Stats {
            general: GeneralStats::read(table),
            iv: (episode == Episode::Iv).then(|| IvStats::read(table)),
            tlad: (episode == Episode::Tlad).then(|| TladStats::read(table)),
            tbogt: (episode == Episode::Tbogt).then(|| TbogtStats::read(table)),
            favorites,
            radio_listening_seconds: table.radio.clone(),
            other,
            other_texts,
        },
        non_finite: table.non_finite(),
        invalid_texts,
    }
}
