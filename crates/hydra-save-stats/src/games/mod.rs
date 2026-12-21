//! One module per game, each behind its own Cargo feature. A module exposes
//! `pub const GAME: crate::Game` and its document's `serde` types.

use crate::Game;

#[cfg(feature = "clair-obscur-expedition-33")]
pub mod clair_obscur_expedition_33;

#[cfg(feature = "cuphead")]
pub mod cuphead;

#[cfg(feature = "sekiro")]
pub mod sekiro;

#[cfg(feature = "elden-ring")]
pub mod elden_ring;

#[cfg(feature = "red-dead-redemption-2")]
pub mod red_dead_redemption_2;

#[cfg(feature = "cyberpunk-2077")]
pub mod cyberpunk_2077;

#[cfg(feature = "marvels-spider-man-remastered")]
pub mod marvels_spider_man_remastered;

#[cfg(feature = "marvels-spider-man-2")]
pub mod marvels_spider_man_2;

#[cfg(feature = "ghost-of-tsushima")]
pub mod ghost_of_tsushima;

#[cfg(feature = "black-myth-wukong")]
pub mod black_myth_wukong;

#[cfg(feature = "resident-evil-4-2005")]
pub mod resident_evil_4_2005;

#[cfg(feature = "007-first-light")]
pub mod first_light_007;

#[cfg(feature = "balatro")]
pub mod balatro;

#[cfg(feature = "baldurs-gate-3")]
pub mod baldurs_gate_3;

#[cfg(feature = "dark-souls-3")]
pub mod dark_souls_3;

#[cfg(feature = "dark-souls-remastered")]
pub mod dark_souls_remastered;

#[cfg(feature = "days-gone")]
pub mod days_gone;

#[cfg(feature = "euro-truck-simulator-2")]
pub mod euro_truck_simulator_2;

#[cfg(feature = "geometry-dash")]
pub mod geometry_dash;

#[cfg(feature = "grand-theft-auto-4")]
pub mod grand_theft_auto_4;

#[cfg(feature = "grand-theft-auto-5")]
pub mod grand_theft_auto_5;

#[cfg(feature = "grand-theft-auto-san-andreas-definitive")]
pub mod grand_theft_auto_san_andreas_definitive;

#[cfg(feature = "hollow-knight")]
pub mod hollow_knight;

#[cfg(feature = "hollow-knight-silksong")]
pub mod hollow_knight_silksong;

#[cfg(feature = "lies-of-p")]
pub mod lies_of_p;

#[cfg(feature = "marvels-spider-man-miles-morales")]
pub mod marvels_spider_man_miles_morales;

#[cfg(feature = "repo")]
pub mod repo;

#[cfg(feature = "resident-evil-2-remake")]
pub mod resident_evil_2_remake;

#[cfg(feature = "resident-evil-4-remake")]
pub mod resident_evil_4_remake;

#[cfg(feature = "resident-evil-requiem")]
pub mod resident_evil_requiem;

#[cfg(feature = "schedule-1")]
pub mod schedule_1;

#[cfg(feature = "stardew-valley")]
pub mod stardew_valley;

#[cfg(feature = "stellar-blade")]
pub mod stellar_blade;

#[cfg(feature = "terraria")]
pub mod terraria;

#[cfg(feature = "the-last-of-us-part-1")]
pub mod the_last_of_us_part_1;

#[cfg(feature = "the-witcher-3")]
pub mod the_witcher_3;

#[cfg(feature = "valheim")]
pub mod valheim;

#[cfg(feature = "pragmata")]
pub mod pragmata;

#[cfg(feature = "the-last-of-us-part-2-remastered")]
pub mod the_last_of_us_part_2_remastered;

#[cfg(feature = "onimusha-way-of-the-sword")]
pub mod onimusha_way_of_the_sword;

#[cfg(feature = "mortal-shell-2")]
pub mod mortal_shell_2;
#[cfg(feature = "silent-hill-f")]
pub mod silent_hill_f;
#[cfg(feature = "silent-hill-townfall")]
pub mod silent_hill_townfall;

#[cfg(feature = "god-of-war")]
pub mod god_of_war;

#[cfg(feature = "god-of-war-ragnarok")]
pub mod god_of_war_ragnarok;

#[cfg(feature = "crimson-desert")]
pub mod crimson_desert;

#[cfg(feature = "lego-batman-legacy-of-the-dark-knight")]
pub mod lego_batman_legacy_of_the_dark_knight;

#[cfg(feature = "control-ultimate-edition")]
pub mod control_ultimate_edition;

#[cfg(feature = "control-resonant")]
pub mod control_resonant;

#[cfg(feature = "silent-hill-2")]
pub mod silent_hill_2;

#[cfg(feature = "the-blood-of-dawnwalker")]
pub mod the_blood_of_dawnwalker;

#[cfg(any(
    feature = "persona-5-royal",
    feature = "persona-3-reload",
    feature = "metaphor-refantazio",
    feature = "life-is-strange-remastered",
    feature = "life-is-strange-2",
    feature = "life-is-strange-before-the-storm-remastered"
))]
#[allow(dead_code)]
pub mod shared;

#[cfg(any(
    feature = "persona-5-royal",
    feature = "persona-3-reload",
    feature = "metaphor-refantazio"
))]
#[allow(dead_code)]
pub mod atlus;

#[cfg(feature = "persona-5-royal")]
pub mod persona_5_royal;

#[cfg(feature = "persona-3-reload")]
pub mod persona_3_reload;

#[cfg(feature = "metaphor-refantazio")]
pub mod metaphor_refantazio;

#[cfg(any(
    feature = "life-is-strange-remastered",
    feature = "life-is-strange-2",
    feature = "life-is-strange-before-the-storm-remastered"
))]
#[allow(dead_code)]
pub mod life_is_strange;

#[cfg(feature = "life-is-strange-remastered")]
pub mod life_is_strange_remastered;

#[cfg(feature = "life-is-strange-2")]
pub mod life_is_strange_2;

#[cfg(feature = "life-is-strange-before-the-storm-remastered")]
pub mod life_is_strange_before_the_storm_remastered;

pub const GAMES: &[Game] = &[
    #[cfg(feature = "clair-obscur-expedition-33")]
    clair_obscur_expedition_33::GAME,
    #[cfg(feature = "cuphead")]
    cuphead::GAME,
    #[cfg(feature = "sekiro")]
    sekiro::GAME,
    #[cfg(feature = "elden-ring")]
    elden_ring::GAME,
    #[cfg(feature = "red-dead-redemption-2")]
    red_dead_redemption_2::GAME,
    #[cfg(feature = "cyberpunk-2077")]
    cyberpunk_2077::GAME,
    #[cfg(feature = "marvels-spider-man-remastered")]
    marvels_spider_man_remastered::GAME,
    #[cfg(feature = "marvels-spider-man-2")]
    marvels_spider_man_2::GAME,
    #[cfg(feature = "ghost-of-tsushima")]
    ghost_of_tsushima::GAME,
    #[cfg(feature = "black-myth-wukong")]
    black_myth_wukong::GAME,
    #[cfg(feature = "resident-evil-4-2005")]
    resident_evil_4_2005::GAME,
    #[cfg(feature = "007-first-light")]
    first_light_007::GAME,
    #[cfg(feature = "balatro")]
    balatro::GAME,
    #[cfg(feature = "baldurs-gate-3")]
    baldurs_gate_3::GAME,
    #[cfg(feature = "dark-souls-3")]
    dark_souls_3::GAME,
    #[cfg(feature = "dark-souls-remastered")]
    dark_souls_remastered::GAME,
    #[cfg(feature = "days-gone")]
    days_gone::GAME,
    #[cfg(feature = "euro-truck-simulator-2")]
    euro_truck_simulator_2::GAME,
    #[cfg(feature = "geometry-dash")]
    geometry_dash::GAME,
    #[cfg(feature = "grand-theft-auto-4")]
    grand_theft_auto_4::GAME,
    #[cfg(feature = "grand-theft-auto-5")]
    grand_theft_auto_5::GAME,
    #[cfg(feature = "grand-theft-auto-san-andreas-definitive")]
    grand_theft_auto_san_andreas_definitive::GAME,
    #[cfg(feature = "hollow-knight")]
    hollow_knight::GAME,
    #[cfg(feature = "hollow-knight-silksong")]
    hollow_knight_silksong::GAME,
    #[cfg(feature = "lies-of-p")]
    lies_of_p::GAME,
    #[cfg(feature = "marvels-spider-man-miles-morales")]
    marvels_spider_man_miles_morales::GAME,
    #[cfg(feature = "repo")]
    repo::GAME,
    #[cfg(feature = "resident-evil-2-remake")]
    resident_evil_2_remake::GAME,
    #[cfg(feature = "resident-evil-4-remake")]
    resident_evil_4_remake::GAME,
    #[cfg(feature = "resident-evil-requiem")]
    resident_evil_requiem::GAME,
    #[cfg(feature = "schedule-1")]
    schedule_1::GAME,
    #[cfg(feature = "stardew-valley")]
    stardew_valley::GAME,
    #[cfg(feature = "stellar-blade")]
    stellar_blade::GAME,
    #[cfg(feature = "terraria")]
    terraria::GAME,
    #[cfg(feature = "the-last-of-us-part-1")]
    the_last_of_us_part_1::GAME,
    #[cfg(feature = "the-witcher-3")]
    the_witcher_3::GAME,
    #[cfg(feature = "valheim")]
    valheim::GAME,
    #[cfg(feature = "pragmata")]
    pragmata::GAME,
    #[cfg(feature = "the-last-of-us-part-2-remastered")]
    the_last_of_us_part_2_remastered::GAME,
    #[cfg(feature = "onimusha-way-of-the-sword")]
    onimusha_way_of_the_sword::GAME,
    #[cfg(feature = "mortal-shell-2")]
    mortal_shell_2::GAME,
    #[cfg(feature = "god-of-war")]
    god_of_war::GAME,
    #[cfg(feature = "god-of-war-ragnarok")]
    god_of_war_ragnarok::GAME,
    #[cfg(feature = "crimson-desert")]
    crimson_desert::GAME,
    #[cfg(feature = "lego-batman-legacy-of-the-dark-knight")]
    lego_batman_legacy_of_the_dark_knight::GAME,
    #[cfg(feature = "control-ultimate-edition")]
    control_ultimate_edition::GAME,
    #[cfg(feature = "control-resonant")]
    control_resonant::GAME,
    #[cfg(feature = "silent-hill-f")]
    silent_hill_f::GAME,
    #[cfg(feature = "silent-hill-townfall")]
    silent_hill_townfall::GAME,
    #[cfg(feature = "silent-hill-2")]
    silent_hill_2::GAME,
    #[cfg(feature = "the-blood-of-dawnwalker")]
    the_blood_of_dawnwalker::GAME,
    #[cfg(feature = "persona-5-royal")]
    persona_5_royal::GAME,
    #[cfg(feature = "persona-3-reload")]
    persona_3_reload::GAME,
    #[cfg(feature = "metaphor-refantazio")]
    metaphor_refantazio::GAME,
    #[cfg(feature = "life-is-strange-remastered")]
    life_is_strange_remastered::GAME,
    #[cfg(feature = "life-is-strange-2")]
    life_is_strange_2::GAME,
    #[cfg(feature = "life-is-strange-before-the-storm-remastered")]
    life_is_strange_before_the_storm_remastered::GAME,
];
