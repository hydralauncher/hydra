//! Name tables: achievements, story chapters, Steam stats and collectible
//! kinds.

use super::document::CollectibleKind;

/// `KNT_Achievement_NN` by number. Names are the Steam display names as
/// snake_case ids (steamcommunity.com/stats/3768760/achievements). Number 0 is
/// in the game's own list but not on Steam (most likely the console-only
/// platinum trophy), so it stays unnamed.
pub const ACHIEVEMENTS: [Option<&str>; 38] = [
    None,
    Some("icebreaker"),
    Some("from_malta_with_love"),
    Some("shaken_not_stirred"),
    Some("i_expect_you_to_die"),
    Some("skyfall"),
    Some("win_lose_or_die"),
    Some("nobody_lives_forever"),
    Some("trigger_mortis"),
    Some("a_hard_man_to_kill"),
    Some("you_only_live_twice"),
    Some("agent_under_fire"),
    Some("all_time_high"),
    Some("no_time_to_die"),
    Some("double_or_die"),
    Some("you_know_my_name"),
    Some("solo"),
    Some("the_writing_is_on_the_wall"),
    Some("for_king_and_country"),
    Some("the_world_is_not_enough"),
    Some("for_your_eyes_only"),
    Some("recovered_assets"),
    Some("casino_royale"),
    Some("a_collectors_habit"),
    Some("soft_landing"),
    Some("sleight_of_hand"),
    Some("positively_shocking"),
    Some("short_fuse"),
    Some("hell_live"),
    Some("firestarter"),
    Some("damp_squib"),
    Some("disarming_personality"),
    Some("always_have_an_exit_plan"),
    Some("what_if"),
    Some("a_change_of_pace"),
    Some("keep_moving_forward"),
    Some("the_readiness_is_all"),
    Some("a_legacy_of_spycraft"),
];

/// "For king and country: Defend MI6", the last story achievement.
pub const STORY_FINALE_ACHIEVEMENT: u8 = 18;

pub const ACHIEVEMENT_PREFIX: &str = "KNT_Achievement_";

/// `KNT_Achievement_07` to 7.
pub fn achievement_number(key: &str) -> Option<u8> {
    let digits = key.strip_prefix(ACHIEVEMENT_PREFIX)?;
    if digits.is_empty() || digits.len() > 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

pub fn achievement_name(number: u8) -> Option<&'static str> {
    ACHIEVEMENTS.get(usize::from(number)).copied().flatten()
}

/// The 17 story chapters in order (powerpyx.com and beebom.com chapter lists).
pub const CHAPTERS: [&str; 17] = [
    "against_the_odds",
    "in_his_majestys_secret_service",
    "the_needles_eye",
    "the_heart_of_the_matter",
    "a_new_home",
    "a_night_out",
    "a_matter_of_considerable_delicacy",
    "all_the_time_in_the_world",
    "out_of_the_ashes",
    "the_past_never_dies",
    "uninvited",
    "knightfall",
    "going_old_school",
    "time_to_die",
    "man_of_the_hour",
    "wave_of_the_future",
    "for_england",
];

pub fn chapter_name(chapter: u8) -> Option<&'static str> {
    CHAPTERS.get(usize::from(chapter).checked_sub(1)?).copied()
}

/// Checkpoints are named `<MissionCodename>_<Checkpoint>`. Each codename is one
/// level; the MI6 training level `Lotus` spans chapters 2 to 7, told apart by
/// the checkpoint's area prefix. The one-cinematic codenames `Poppy`,
/// `Buttercup` and `Sunflower` open chapters 11, 16 and the epilogue of 17
/// (inferred from story order and the guides' checkpoint numbering).
pub fn chapter_of(checkpoint: &str) -> Option<u8> {
    let (codename, rest) = checkpoint.split_once('_').unwrap_or((checkpoint, ""));
    let chapter = match codename {
        "Clover" => 1,
        "Lotus" => {
            const AREAS: [(&str, u8); 6] = [
                ("Start_Hub", 2),
                ("Basic_Training", 3),
                ("Mid_Hub", 4),
                ("Adv_Training", 5),
                ("Nightclub", 6),
                ("End_Hub", 7),
            ];
            return AREAS
                .iter()
                .find(|(area, _)| rest.starts_with(area))
                .map(|(_, chapter)| *chapter);
        }
        "Rose" => 8,
        "Lily" | "Daisy" => 9,
        "Dahlia" => 10,
        "Poppy" | "Pepper" => 11,
        "Bluebell" => 12,
        "Lavender" => 13,
        "Magnolia" => 14,
        "Iris" => 15,
        "Buttercup" | "Orchid" => 16,
        "Ivy" | "Sunflower" => 17,
        _ => return None,
    };
    Some(chapter)
}

/// The mission codename of a checkpoint id.
pub fn codename(checkpoint: &str) -> Option<&str> {
    let codename = checkpoint.split('_').next()?;
    (!codename.is_empty()).then_some(codename)
}

/// Named Steam stats, keyed by the stat id the game stores in `LocalProfile`.
/// Ids were matched to names by comparing the game's stat list with the
/// emulator `stats.ini` files written alongside the same saves. Ids 9, 20 and
/// 22 hold `NGadgetExplosive`, `TSIM_Level` and `TSIM_MissionsDone` in some
/// order (all zero in every save seen), so they stay unnamed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stat {
    Collectibles,
    CollectiblesCards,
    CollectiblesIntel,
    CollectiblesLegacy,
    CollectiblesMementos,
    CollectiblesPost,
    GadgetBlast,
    GadgetDart,
    GadgetExplosive,
    GadgetLaser,
    GadgetMissile,
    GadgetShockwave,
    GadgetSmoke,
    GadgetTypes,
    GadgetWatch,
    TacSimLevel,
    TacSimMissionsDone,
    /// `TSIM_RoseTigerbeetleSplitTime_01` to `_06`, stored as 0 to 5.
    TacSimSplitTime(u8),
}

pub fn stat_by_id(id: u32) -> Option<Stat> {
    Some(match id {
        6 => Stat::CollectiblesIntel,
        7 => Stat::CollectiblesMementos,
        8 => Stat::CollectiblesCards,
        10 => Stat::Collectibles,
        11 => Stat::CollectiblesLegacy,
        12 => Stat::GadgetWatch,
        13 => Stat::GadgetLaser,
        14 => Stat::GadgetDart,
        15 => Stat::GadgetBlast,
        16 => Stat::GadgetSmoke,
        17 => Stat::GadgetShockwave,
        18 => Stat::GadgetMissile,
        19 => Stat::GadgetTypes,
        21 => Stat::CollectiblesPost,
        23..=28 => Stat::TacSimSplitTime((id - 23) as u8),
        _ => return None,
    })
}

/// Steam stat API names as the emulators write them (`stats.ini` keys, or
/// lower-cased file names under `stats/`).
pub fn stat_by_name(name: &str) -> Option<Stat> {
    const NAMES: [(&str, Stat); 17] = [
        ("collectibles", Stat::Collectibles),
        ("collectiblescards", Stat::CollectiblesCards),
        ("collectiblesintel", Stat::CollectiblesIntel),
        ("collectibleslegacy", Stat::CollectiblesLegacy),
        ("collectiblesmementos", Stat::CollectiblesMementos),
        ("collectiblespost", Stat::CollectiblesPost),
        ("ngadgetblast", Stat::GadgetBlast),
        ("ngadgetdart", Stat::GadgetDart),
        ("ngadgetexplosive", Stat::GadgetExplosive),
        ("ngadgetlaser", Stat::GadgetLaser),
        ("ngadgetmissile", Stat::GadgetMissile),
        ("ngadgetshockwave", Stat::GadgetShockwave),
        ("ngadgetsmoke", Stat::GadgetSmoke),
        ("ngadgettypes", Stat::GadgetTypes),
        ("ngadgetwatch", Stat::GadgetWatch),
        ("tsim_level", Stat::TacSimLevel),
        ("tsim_missionsdone", Stat::TacSimMissionsDone),
    ];
    let lower = name.to_ascii_lowercase();
    if let Some(digits) = lower.strip_prefix("tsim_rosetigerbeetlesplittime_") {
        let index: u8 = digits.parse().ok()?;
        return (1..=6)
            .contains(&index)
            .then(|| Stat::TacSimSplitTime(index - 1));
    }
    NAMES
        .iter()
        .find(|(known, _)| *known == lower)
        .map(|(_, stat)| *stat)
}

/// Collectible totals (powerpyx.com collectible guide: 92 = 36 cards, 23 intel,
/// 14 mementos, 10 postcards, 9 legacy items).
pub const COLLECTIBLES_TOTAL: u32 = 92;

/// Collectible ids (game-wide, the same for every player) whose kind is
/// proven by comparing saves: each save's `UnlockedCollectibles` list must
/// hold exactly as many ids of each kind as its `LocalProfile` category stats
/// say, and no kind may exceed its game total. An id is listed only when every
/// other kind for it makes that system of saves unsolvable (exhaustive
/// search), so the match is unique. Sorted by id.
const COLLECTIBLE_KINDS: [(&str, CollectibleKind); 7] = [
    (
        "19158e19-ed1b-4808-a2d5-bef2618f8cd3",
        CollectibleKind::Memento,
    ),
    (
        "ab61ea5c-8a0f-4528-b9f0-114e31e4e389",
        CollectibleKind::Intel,
    ),
    (
        "ba01f796-cced-4154-857f-552f76b8787d",
        CollectibleKind::Memento,
    ),
    (
        "d60bf9bf-dfb0-460d-b54a-1fdca45b65d7",
        CollectibleKind::PlayingCard,
    ),
    (
        "d86c53b2-6f1f-4bfb-901c-f15022c34a20",
        CollectibleKind::Intel,
    ),
    (
        "e9071d0e-87a6-48e9-80c0-3dd3abd13fe8",
        CollectibleKind::Intel,
    ),
    (
        "f6b4544c-5dd2-45ac-8198-a7fe95272e19",
        CollectibleKind::LegacyItem,
    ),
];

pub fn collectible_kind(id: &str) -> Option<CollectibleKind> {
    COLLECTIBLE_KINDS
        .binary_search_by_key(&id, |(key, _)| *key)
        .ok()
        .and_then(|at| COLLECTIBLE_KINDS.get(at))
        .map(|(_, kind)| *kind)
}
