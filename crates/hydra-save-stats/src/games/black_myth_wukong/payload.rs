//! Decodes the slot payload, the game's `ArchiveB1.FUStBEDArchivesData`
//! protobuf message, into the document. Field numbers come from the game's
//! generated Google.Protobuf classes (`Protobuf.RunTime.dll` namespace
//! `ArchiveB1`, `GSE.ProtobufDB.dll` namespace `GurGsPersistent`), as
//! decompiled in <https://github.com/powerMan4501/wukongSkill> (no license:
//! only field numbers, names and enum values were taken, no code). The paths
//! below use those names.
//!
//! The root message:
//! 1 RoleData { 1 RoleCs, 2 RoleClient }, 2 LevelArchiveData,
//! 3 TaskArchiveData, 4 StateMachineArchiveData, 5 neverPlaySequences,
//! 6 PersistentECSData { 1 BGCData, 2 BPCData, 3 bUCData }.

use std::collections::{BTreeMap, BTreeSet};

use super::doc::*;
use super::names;
use super::tables;
use crate::formats::protobuf::{self, Value};

/// Upper bound on entries kept from any one repeated field; the game's own
/// lists of the kinds kept stay far below it.
const MAX_ENTRIES: usize = 4096;

/// Everything the payload yields; `mod.rs` adds the header and file parts.
#[derive(Debug, Default)]
pub struct Decoded {
    pub complete: bool,
    pub journey: Option<u32>,
    pub playtime: Option<Playtime>,
    pub level: Option<u32>,
    pub experience: Option<Experience>,
    pub will: Option<i64>,
    pub sparks: Option<Sparks>,
    pub talents: Vec<Talent>,
    pub relics: Vec<Relic>,
    pub chapter: Option<Chapter>,
    pub location: Option<Location>,
    pub shrines: Option<Shrines>,
    pub map: Option<MapExploration>,
    pub deaths: Option<Deaths>,
    pub bosses: Option<Bosses>,
    pub spells: Vec<Spell>,
    pub spirits: Option<Spirits>,
    pub equipment: Option<Equipment>,
    pub loadout: Option<Loadout>,
    pub drinks: Vec<Named>,
    pub soaks: Vec<Named>,
    pub meditation_spots: Vec<Named>,
    pub journal: Option<Journal>,
    pub achievements: Option<Achievements>,
    pub endings: Option<Endings>,
    pub unlocks: Option<Unlocks>,
    pub boss_rush: Option<BossRush>,
    pub inventory: Option<Inventory>,
    pub world: Option<World>,
    pub checks: Checks,
}

/// The few numbers compared against game backups.
#[derive(Debug, Clone, Copy, Default)]
pub struct Summary {
    pub playtime_seconds: Option<u64>,
    pub level: Option<u32>,
}

/// Walks only what backups need: lifetime playtime and level.
pub fn summarize(payload: &[u8]) -> Summary {
    let role = msg(payload, 1);
    let base = msg(msg(role, 1), 1);
    let statics = msg(msg(role, 2), 1);
    Summary {
        playtime_seconds: float(msg(statics, 1), 2).map(seconds),
        level: uint(base, 4),
    }
}

pub fn decode(payload: &[u8]) -> Decoded {
    let mut out = Decoded {
        complete: protobuf::is_message(payload),
        ..Decoded::default()
    };
    let role = msg(payload, 1);
    let cs = msg(role, 1);
    let ecs = msg(payload, 6);
    let bgc = msg(ecs, 1);
    let bpc = msg(ecs, 2);
    out.complete &= [role, cs, ecs, bgc, bpc]
        .iter()
        .all(|part| protobuf::is_message(part));

    let base = msg(cs, 1);
    let bag = msg(cs, 2);
    let actor = msg(cs, 3);
    let progress = msg(actor, 2);
    let wear = msg(actor, 1);

    out.journey = uint(actor, 3);
    out.level = uint(base, 4);
    out.will = protobuf::repeated_messages(bag, 1)
        .find(|money| int(money, 1) == Some(MONEY_TYPE_SPIRIT))
        // Protobuf leaves out zero values, so a present entry without a
        // value is 0 Will.
        .map(|money| protobuf::get(money, 2).and_then(Value::as_i64).unwrap_or(0));
    out.experience = experience(progress);
    out.talents = talents(progress);
    out.sparks = sparks(progress, &out.talents);
    out.relics = relics(progress);
    out.spells = spells(progress);
    out.meditation_spots = meditation_spots(progress);
    out.playtime = playtime(msg(msg(role, 2), 1), msg(bpc, 2));
    out.chapter = chapter(msg(cs, 11));
    out.location = location(bpc, msg(payload, 2));
    out.shrines = shrines(msg(bpc, 3));
    out.map = map_exploration(msg(bpc, 6));
    out.deaths = (!ecs.is_empty()).then(|| deaths(msg(bgc, 5)));
    out.bosses = bosses(msg(bpc, 1), msg(payload, 2));

    let achievements_raw = achievement_records(msg(cs, 10));
    out.achievements = achievements(&achievements_raw);
    out.journal = journal(msg(cs, 8), &achievements_raw);
    out.spirits = spirits(bag, wear);
    out.equipment = equipment(bag);
    out.loadout = loadout(wear, bag);
    out.drinks = drinks(bag);
    out.soaks = soaks(bag);
    out.endings = endings(msg(msg(cs, 12), 6));
    out.unlocks = unlocks(msg(msg(cs, 12), 6));
    out.boss_rush = boss_rush(msg(cs, 17));
    out.inventory = inventory(bag);
    out.world = world(cs);
    out.checks = checks(&out, bag, &achievements_raw, msg(cs, 8));
    out
}

// --- small readers -------------------------------------------------------

/// `ResB1.MoneyType.Spirit`: Will.
const MONEY_TYPE_SPIRIT: i32 = 1;

fn msg(bytes: &[u8], number: u32) -> &[u8] {
    protobuf::get(bytes, number)
        .and_then(Value::as_bytes)
        .unwrap_or(&[])
}

fn int(bytes: &[u8], number: u32) -> Option<i32> {
    protobuf::get(bytes, number).and_then(Value::as_i32)
}

/// Non-negative `int32` field; negatives (never written by the game) read
/// as absent.
fn uint(bytes: &[u8], number: u32) -> Option<u32> {
    int(bytes, number).and_then(|value| u32::try_from(value).ok())
}

fn float(bytes: &[u8], number: u32) -> Option<f32> {
    protobuf::get(bytes, number).and_then(Value::as_f32)
}

fn flag(bytes: &[u8], number: u32) -> bool {
    protobuf::get(bytes, number)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Repeated `int32` (packed or not), non-negative entries only, capped.
fn ints(bytes: &[u8], number: u32) -> impl Iterator<Item = u32> + '_ {
    protobuf::repeated_varints(bytes, number)
        .filter_map(|raw| u32::try_from(raw as u32 as i32).ok())
        .take(MAX_ENTRIES)
}

fn msgs(bytes: &[u8], number: u32) -> impl Iterator<Item = &[u8]> {
    protobuf::repeated_messages(bytes, number).take(MAX_ENTRIES)
}

/// `GurGsPersistent.ListDeltaMsgInt` lists: each entry is `{ 1 Value }`.
fn delta_ints(bytes: &[u8], number: u32) -> impl Iterator<Item = u32> + '_ {
    msgs(bytes, number).filter_map(|entry| uint(entry, 1))
}

/// Game timers are float seconds; the document wants whole seconds.
fn seconds(value: f32) -> u64 {
    if value.is_finite() && value > 0.0 {
        value as u64
    } else {
        0
    }
}

fn unique_sorted(values: impl Iterator<Item = u32>) -> Vec<u32> {
    values.collect::<BTreeSet<_>>().into_iter().collect()
}

fn named(table: &'static [(u32, &'static str)], id: u32) -> Named {
    Named {
        id,
        name: names::lookup(table, id),
    }
}

fn item(id: u32) -> Named {
    Named {
        id,
        name: names::item(id),
    }
}

// --- RoleCs.Actor.Progress (ActorProgress) -------------------------------

fn experience(progress: &[u8]) -> Option<Experience> {
    let total = uint(progress, 7).map(u64::from);
    let into_level = uint(progress, 1).map(u64::from);
    (total.is_some() || into_level.is_some()).then_some(Experience { total, into_level })
}

/// `talenList: TalentOne { 1 Id, 2 Level }`.
fn talents(progress: &[u8]) -> Vec<Talent> {
    msgs(progress, 4)
        .filter_map(|entry| {
            let id = uint(entry, 1)?;
            let (tree, name, granted_by) = talent_group(id);
            Some(Talent {
                id,
                level: uint(entry, 2).unwrap_or(0),
                tree,
                name,
                granted_by,
            })
        })
        .collect()
}

/// Sorts a `talenList` id into its tree, or into the relic or gear that
/// grants it. The gear rules were checked on the corpus: every 105/106/108
/// talent matches the worn staff, curio or gourd (id - 90000), every
/// `2001xx..2006xx` one an owned relic, and `90SSxx` ones follow the worn
/// pieces of armor set `SS`.
fn talent_group(id: u32) -> (TalentTree, Option<&'static str>, Option<u32>) {
    let own = names::lookup(tables::TALENTS, id);
    let tree = match id / 100 {
        1001 => TalentTree::Stamina,
        1002 => TalentTree::MartialArts,
        1003 => TalentTree::Survival,
        1005 => TalentTree::AllStances,
        1006 => TalentTree::SmashStance,
        1007 => TalentTree::PillarStance,
        1008 => TalentTree::ThrustStance,
        1009 => TalentTree::Immobilize,
        1010 => TalentTree::CloudStep,
        1011 => TalentTree::RockSolid,
        1012 => TalentTree::APluckOfMany,
        1013 => TalentTree::RingOfFire,
        1014 => TalentTree::LifeSavingStrand,
        1015 => TalentTree::SpellBinder,
        3010 => TalentTree::TransformationUpgrades,
        3011 => TalentTree::TransformationTalents,
        2001..=2006 => {
            let relic = 4090 + id / 100 % 100;
            // `xx04` is the relic's own effect; `xx01..xx03` its nodes.
            let name = if id % 100 == 4 {
                names::item(relic)
            } else {
                own
            };
            return (TalentTree::Relic, name, Some(relic));
        }
        1050..=1069 | 1080..=1089 => {
            let gear = id - 90_000;
            let tree = match id / 1000 {
                105 => TalentTree::WeaponEffect,
                106 => TalentTree::CurioEffect,
                _ => TalentTree::GourdEffect,
            };
            return (tree, names::item(gear), Some(gear));
        }
        9070 => {
            let headgear = 17_000 + id % 100;
            return (
                TalentTree::HeadgearEffect,
                names::armor(headgear),
                Some(headgear),
            );
        }
        9001..=9099 => {
            let set = id / 100 % 100;
            return (
                TalentTree::ArmorSet,
                names::lookup(tables::ARMOR_SETS, set),
                None,
            );
        }
        _ => TalentTree::Other,
    };
    (tree, own, None)
}

fn sparks(progress: &[u8], talents: &[Talent]) -> Option<Sparks> {
    if progress.is_empty() {
        return None;
    }
    Some(Sparks {
        unspent: uint(progress, 2).unwrap_or(0),
        talents_unlocked: talents.iter().filter(|talent| talent.level > 0).count() as u32,
        talent_levels: talents
            .iter()
            .fold(0u32, |sum, talent| sum.saturating_add(talent.level)),
        from_meditation: ints(progress, 12).count() as u32,
    })
}

/// `legacyList: LegacyAbility { 1 LegacyId, 3 TalentPoint, 4 talentList:
/// LegacyTalent { 1 TalentId, 2 IsActive } }`.
fn relics(progress: &[u8]) -> Vec<Relic> {
    msgs(progress, 8)
        .filter_map(|entry| {
            let talents: Vec<&[u8]> = msgs(entry, 4).collect();
            let id = uint(entry, 1)?;
            Some(Relic {
                id,
                name: names::item(id),
                sparks: uint(entry, 3),
                talents_active: talents.iter().filter(|talent| flag(talent, 2)).count() as u32,
                talents: talents.len() as u32,
                nodes: talents
                    .iter()
                    .filter_map(|talent| {
                        let id = uint(talent, 1)?;
                        Some(RelicNode {
                            id,
                            name: names::lookup(tables::TALENTS, id),
                            active: flag(talent, 2),
                        })
                    })
                    .collect(),
            })
        })
        .collect()
}

/// `spellList` holds transformations (50xx), spells (51xx..53xx) and base
/// skills (59xx) that every save has from the start; those are left out.
fn spells(progress: &[u8]) -> Vec<Spell> {
    unique_sorted(ints(progress, 3))
        .into_iter()
        .filter(|id| id / 100 != 59)
        .map(|id| Spell {
            id,
            kind: match id / 100 {
                50 => SpellKind::Transformation,
                51 => SpellKind::Mysticism,
                52 => SpellKind::Body,
                53 => SpellKind::Strand,
                _ => SpellKind::Other,
            },
            name: names::item(id),
        })
        .collect()
}

/// `meditationsList: MeditationOne { 1 Id }`.
fn meditation_spots(progress: &[u8]) -> Vec<Named> {
    unique_sorted(msgs(progress, 11).filter_map(|entry| uint(entry, 1)))
        .into_iter()
        .map(|id| named(tables::MEDITATION_SPOTS, id))
        .collect()
}

// --- RoleClient.StaticsData (RoleStaticsData) ----------------------------

/// `1 SummaryStatics, 2 historyStatics: ArchiveStaticsOne { 1 GamePlusId,
/// 2 GameTotalTime }, 3 NewGameResetStatics { 2 consoleLevelStatics
/// { 1 LevelId, 2 PlayTime }, 3 chapterStatics { 1 ChapterId, 2 PlayTime } }`.
fn playtime(statics: &[u8], role: &[u8]) -> Option<Playtime> {
    let total = float(msg(statics, 1), 2)?;
    let journeys = msgs(statics, 2)
        .filter_map(|entry| {
            Some(JourneyTime {
                journey: uint(entry, 1)?,
                seconds: seconds(float(entry, 2)?),
            })
        })
        .collect();
    let reset = msg(statics, 3);
    let id_seconds = |number, table: &'static [(u32, &'static str)]| {
        msgs(reset, number)
            .filter_map(|entry| {
                let id = uint(entry, 1)?;
                Some(IdSeconds {
                    id,
                    name: names::lookup(table, id),
                    seconds: seconds(float(entry, 2)?),
                })
            })
            .collect()
    };
    Some(Playtime {
        total_seconds: seconds(total),
        journeys,
        chapters: id_seconds(3, &[]),
        maps: id_seconds(2, tables::MAPS),
        area_entered_at: uint(role, 1).map(u64::from),
        last_rest_at: uint(role, 2).map(u64::from),
    })
}

// --- RoleCs.Chapter (RoleChapter) ----------------------------------------

/// `1 CurChapter, 2 chapterList: ChapterData { 1 Id, 2 Stage, 4 surpriseList },
/// 3 GameCompelete: YesNoType`.
fn chapter(chapter: &[u8]) -> Option<Chapter> {
    let current_id = uint(chapter, 1)?;
    let rewarded = msgs(chapter, 2)
        .filter(|entry| int(entry, 2) == Some(CHAPTER_STAGE_AWARDED))
        .filter_map(|entry| uint(entry, 1))
        .filter(|&id| id >= 10)
        .map(|id| id / 10)
        .collect();
    Some(Chapter {
        current: current_id / 10,
        current_id,
        rewarded,
        game_completed: int(chapter, 3) == Some(1),
    })
}

/// `ArchiveB1.ChapterStage.Awarded`.
const CHAPTER_STAGE_AWARDED: i32 = 2;

// --- PersistentECSData.BPCData (PersistentBPCData) -----------------------

/// `2 BPCPlayerRoleData { 3 MapAreaId, 4 MaxMapAreaId, 5 MaxMapId, 6 MapId }`,
/// `3 BPCRebirthPointData { 1 CurrentBirthPoint { 1 PointType, 2 PointID } }`,
/// plus the maps that have a `LevelArchiveBaseData { 1 MapId }`.
fn location(bpc: &[u8], level_archive: &[u8]) -> Option<Location> {
    let role = msg(bpc, 2);
    let shrine_id = uint(msg(msg(bpc, 3), 1), 2).filter(|&id| id > 0);
    let map = |id: Option<u32>| id.and_then(|id| names::lookup(tables::MAPS, id));
    let location = Location {
        map_id: uint(role, 6),
        map_name: map(uint(role, 6)),
        map_area_id: uint(role, 3),
        furthest_map_id: uint(role, 5),
        furthest_map_name: map(uint(role, 5)),
        furthest_map_area_id: uint(role, 4),
        shrine_id,
        shrine_name: shrine_id.and_then(|id| names::lookup(tables::SHRINES, id)),
        shrine_chapter: shrine_id
            .map(|id| id / 1000)
            .filter(|chapter| (1..=6).contains(chapter)),
        maps_visited: unique_sorted(msgs(level_archive, 1).filter_map(|level| uint(level, 1))),
    };
    (location.map_id.is_some() || location.shrine_id.is_some()).then_some(location)
}

/// `BPC_RebirthPointData { 2 activedRebirthPointList, 7 blockedRebirthPointList }`.
fn shrines(rebirth: &[u8]) -> Option<Shrines> {
    if rebirth.is_empty() {
        return None;
    }
    let ids = unique_sorted(delta_ints(rebirth, 2));
    Some(Shrines {
        activated: ids.len() as u32,
        list: ids.iter().map(|&id| named(tables::SHRINES, id)).collect(),
        ids,
        blocked: unique_sorted(delta_ints(rebirth, 7)),
    })
}

/// `BPC_GeoInfoData { 1 areaPointGeoInfoList: ListDeltaMsgGeoInfoAreaData
/// { 1 Value: GeoInfoAreaData { 3 GeoAreaState } } }`.
fn map_exploration(geo: &[u8]) -> Option<MapExploration> {
    let (mut areas, mut explored, mut discovered) = (0u32, 0u32, 0u32);
    for entry in msgs(geo, 1) {
        areas += 1;
        match int(msg(entry, 1), 3) {
            Some(2) => explored += 1,
            Some(1) => discovered += 1,
            _ => {}
        }
    }
    (areas > 0).then(|| MapExploration {
        areas,
        explored,
        discovered,
        explored_percent: (f64::from(explored) * 1000.0 / f64::from(areas)).round() / 10.0,
    })
}

/// `BPC_PlayerAttrData { 6 keyMonsterMeetCount, 7 keyMonsterBattlePlayerDieTimes:
/// DictDeltaMsgString_Int { 1 Key, 2 Value } }` and the per-map
/// `deadUnitData`.
fn bosses(attr: &[u8], level_archive: &[u8]) -> Option<Bosses> {
    let dict = |number| -> Vec<u32> {
        msgs(attr, number)
            .map(|entry| uint(entry, 2).unwrap_or(0))
            .collect()
    };
    let meets = dict(6);
    let deaths = dict(7);
    let dead_units = msgs(level_archive, 1)
        .map(|level| msgs(level, 3).count() as u32)
        .fold(0u32, u32::saturating_add);
    if attr.is_empty() && dead_units == 0 {
        return None;
    }
    Some(Bosses {
        encountered: meets.len() as u32,
        fights: meets.iter().fold(0u32, |sum, &n| sum.saturating_add(n)),
        fight_deaths: deaths.iter().fold(0u32, |sum, &n| sum.saturating_add(n)),
        fatal_bosses: deaths.iter().filter(|&&n| n > 0).count() as u32,
        dead_units,
    })
}

// --- PersistentECSData.BGCData -------------------------------------------

/// `BGC_PlayerDeathData { 1 PlayerDeathCount, 2 chapterDeathDict:
/// DictDeltaMsgInt_Int { 1 Key, 2 Value } }`.
/// Empty (no death yet) reads as zero deaths.
fn deaths(death: &[u8]) -> Deaths {
    let mut by_chapter: BTreeMap<u32, u32> = BTreeMap::new();
    for entry in msgs(death, 2) {
        if let (Some(id), Some(count)) = (uint(entry, 1), uint(entry, 2)) {
            *by_chapter.entry(id).or_default() = count;
        }
    }
    Deaths {
        total: uint(death, 1).unwrap_or(0),
        by_chapter: by_chapter
            .into_iter()
            .map(|(id, count)| IdCount { id, count })
            .collect(),
    }
}

// --- RoleCs.Achievement (RoleAchievement) --------------------------------

/// One `AchievementOne { 1 Config { 1 AchievementId, 2 RequirementType,
/// 4 RequirementCount }, 2 completeRequirementList, 3 IsComplete,
/// 4 completeRequirementGuidList }`.
#[derive(Debug, Clone)]
pub struct AchievementRecord {
    pub id: u32,
    pub required: Option<u32>,
    pub complete: bool,
    pub done: Vec<u32>,
    pub done_guids: u32,
}

/// Real saves stay well below both caps.
const MAX_ACHIEVEMENTS: usize = 512;
const MAX_REQUIREMENTS: usize = 1024;

fn achievement_records(achievement: &[u8]) -> Vec<AchievementRecord> {
    msgs(achievement, 3)
        .take(MAX_ACHIEVEMENTS)
        .filter_map(|entry| {
            let config = msg(entry, 1);
            Some(AchievementRecord {
                id: uint(config, 1)?,
                required: uint(config, 4).filter(|&count| count > 0),
                complete: flag(entry, 3),
                done: unique_sorted(ints(entry, 2).take(MAX_REQUIREMENTS)),
                done_guids: msgs(entry, 4).take(MAX_REQUIREMENTS).count() as u32,
            })
        })
        .collect()
}

const PLATFORM_ACHIEVEMENTS: std::ops::RangeInclusive<u32> = 81001..=81081;

fn achievements(records: &[AchievementRecord]) -> Option<Achievements> {
    let list: Vec<Achievement> = records
        .iter()
        .filter(|record| PLATFORM_ACHIEVEMENTS.contains(&record.id))
        .map(|record| {
            let met = (record.done.len() as u32).saturating_add(record.done_guids);
            Achievement {
                id: record.id,
                name: names::lookup(tables::ACHIEVEMENTS, record.id),
                completed: record.complete,
                progress: record.required.map(|_| met),
                required: record.required,
            }
        })
        .collect();
    if list.is_empty() {
        return None;
    }
    Some(Achievements {
        completed: list.iter().filter(|entry| entry.completed).count() as u32,
        list,
    })
}

fn record(records: &[AchievementRecord], id: u32) -> Option<&AchievementRecord> {
    records.iter().find(|record| record.id == id)
}

// --- RoleCs.Collection (journal) -----------------------------------------

/// Internal achievements whose requirement lists are the journal entries
/// of one category; the totals match the wiki counts 90/55/26/32.
const JOURNAL_LESSER: u32 = 7401;
const JOURNAL_CHIEFS: u32 = 7402;
const JOURNAL_KINGS: u32 = 7403;
const JOURNAL_CHARACTERS: u32 = 7404;

/// `monsterCollectionList: MonsterCollection { 1 Id, 4 StoryStatus
/// { 1 CollectionStage }, 5 PortraitStatus { 1 PortraitStage } }`.
fn journal(collection: &[u8], records: &[AchievementRecord]) -> Option<Journal> {
    if collection.is_empty() {
        return None;
    }
    let entries: Vec<&[u8]> = msgs(collection, 1).collect();
    let ids: BTreeSet<u32> = entries.iter().filter_map(|entry| uint(entry, 1)).collect();
    let tabs = [
        (JOURNAL_LESSER, JournalCategory::LesserYaoguai),
        (JOURNAL_CHIEFS, JournalCategory::YaoguaiChief),
        (JOURNAL_KINGS, JournalCategory::YaoguaiKing),
        (JOURNAL_CHARACTERS, JournalCategory::Character),
    ];
    let category_of = |id: u32| {
        tabs.iter()
            .find(|&&(achievement, _)| {
                record(records, achievement)
                    .is_some_and(|record| record.done.binary_search(&id).is_ok())
            })
            .map(|&(_, category)| category)
    };
    let mut list: Vec<JournalEntry> = entries
        .iter()
        .filter_map(|entry| {
            let id = uint(entry, 1)?;
            Some(JournalEntry {
                id,
                name: names::lookup(tables::JOURNAL, id),
                category: category_of(id),
                story_stage: uint(msg(entry, 4), 1).unwrap_or(0),
                portrait_completed: int(msg(entry, 5), 1).is_some_and(|stage| stage >= 1),
            })
        })
        .collect();
    list.sort_by_key(|entry| entry.id);
    list.dedup_by_key(|entry| entry.id);
    let category = |achievement| {
        let found = record(records, achievement);
        Progress {
            count: found
                .map(|record| record.done.iter().filter(|id| ids.contains(id)).count() as u32)
                .unwrap_or(0),
            total: found.and_then(|record| record.required),
        }
    };
    Some(Journal {
        entries: ids.len() as u32,
        lesser_yaoguai: category(JOURNAL_LESSER),
        yaoguai_chiefs: category(JOURNAL_CHIEFS),
        yaoguai_kings: category(JOURNAL_KINGS),
        characters: category(JOURNAL_CHARACTERS),
        portraits_completed: entries
            .iter()
            .filter(|entry| int(msg(entry, 5), 1).is_some_and(|stage| stage >= 1))
            .count() as u32,
        stories_unlocked: entries
            .iter()
            .filter(|entry| int(msg(entry, 4), 1).is_some_and(|stage| stage >= 1))
            .count() as u32,
        list,
    })
}

// --- RoleCs.Bag (RoleBag) ------------------------------------------------

/// `7 soulSkillList: RoleSoulSkill { 1 SoulSkillId }`; equipped is
/// `ActorWear.9 WearSoulSkill { 1 SoulSkillId }`.
fn spirits(bag: &[u8], wear: &[u8]) -> Option<Spirits> {
    let ids = unique_sorted(msgs(bag, 7).filter_map(|entry| uint(entry, 1)));
    let equipped = uint(msg(wear, 9), 1).filter(|&id| id > 0);
    if bag.is_empty() {
        return None;
    }
    let list: Vec<SpiritEntry> = ids
        .into_iter()
        .map(|id| {
            let base_id = 8000 + id % 100;
            SpiritEntry {
                id,
                base_id,
                rank: id.saturating_sub(8000) / 100 + 1,
                name: names::spirit(id, base_id),
            }
        })
        .collect();
    Some(Spirits {
        collected: list.len() as u32,
        list,
        equipped,
    })
}

/// `3 equipList: RoleEquip { 1 EquipId }`, `6 Info { 3 activatedWeaponIdList }`.
fn equipment(bag: &[u8]) -> Option<Equipment> {
    let all: Vec<u32> = msgs(bag, 3).filter_map(|entry| uint(entry, 1)).collect();
    if all.is_empty() {
        return None;
    }
    let mut out = Equipment {
        pieces: all.len() as u32,
        staffs_unlocked: unique_sorted(ints(msg(bag, 6), 3)),
        ..Equipment::default()
    };
    for id in unique_sorted(all.into_iter()) {
        match id / 1000 {
            10..=12 | 17 => out.armor.push(Named {
                id,
                name: names::armor(id),
            }),
            15 => out.staffs.push(item(id)),
            16 => out.curios.push(item(id)),
            18 => out.gourds.push(item(id)),
            19 => out.vessels.push(item(id)),
            _ => out.other.push(id),
        }
    }
    Some(out)
}

/// `ActorWear { 1 equipList: WearEquip { 1 Id, 2 Position: EquipPosition },
/// 3 spellList: SpellItem { 2 SpellId }, 6 WineId, 7 Stance,
/// 10 WearAccessory { 2 accessorylist: AccessoryProp { 1 Id } } }`. The
/// equipped drink's soaks come from the bag's `RoleWine` of the same id.
fn loadout(wear: &[u8], bag: &[u8]) -> Option<Loadout> {
    if wear.is_empty() {
        return None;
    }
    let mut out = Loadout::default();
    for entry in msgs(wear, 1) {
        let Some(id) = uint(entry, 1).filter(|&id| id > 0) else {
            continue;
        };
        // `BtlB1.EquipPosition`: Head 0 (the default, so often absent) ...
        let slot = match int(entry, 2).unwrap_or(0) {
            0 => &mut out.head,
            1 => &mut out.body,
            2 => &mut out.arms,
            3 => &mut out.legs,
            4 => &mut out.gourd,
            5 => &mut out.weapon,
            6 => &mut out.vessel,
            _ => continue,
        };
        *slot = Some(id);
    }
    out.curios = msgs(msg(wear, 10), 2)
        .filter_map(|entry| uint(entry, 1))
        .filter(|&id| id > 0)
        .collect();
    out.spirit = uint(msg(wear, 9), 1).filter(|&id| id > 0);
    out.drink = uint(wear, 6).filter(|&id| id > 0);
    if let Some(drink) = out.drink {
        out.soaks = msgs(bag, 5)
            .find(|wine| uint(wine, 1) == Some(drink))
            .map(|wine| {
                msgs(wine, 2)
                    .filter_map(|partner| uint(partner, 2))
                    .filter(|&id| id > 0)
                    .collect()
            })
            .unwrap_or_default();
    }
    // `ArchiveB1.Stance`: Heavy (smash) is the default value 0.
    out.stance = match int(wear, 7).unwrap_or(0) {
        0 => Some(Stance::Smash),
        1 => Some(Stance::Pillar),
        2 => Some(Stance::Thrust),
        _ => None,
    };
    out.spells = msgs(wear, 3)
        .filter_map(|entry| uint(entry, 2))
        .filter(|&id| id > 0)
        .collect();
    Some(out)
}

/// `5 wineList: RoleWine { 1 WineId }`.
fn drinks(bag: &[u8]) -> Vec<Named> {
    unique_sorted(msgs(bag, 5).filter_map(|wine| uint(wine, 1)))
        .into_iter()
        .map(item)
        .collect()
}

/// Soaks held: bag items 23xx plus those slotted into any drink.
fn soaks(bag: &[u8]) -> Vec<Named> {
    let held = msgs(bag, 2).filter_map(|item| uint(item, 1));
    let slotted =
        msgs(bag, 5).flat_map(|wine| msgs(wine, 2).filter_map(|partner| uint(partner, 2)));
    unique_sorted(held.chain(slotted).filter(|id| id / 100 == 23))
        .into_iter()
        .map(item)
        .collect()
}

/// `2 itemList: RoleItem { 1 ItemId, 2 Num, 3 StoreNum }`,
/// `4 attrList: AttrItem { 1 Id, 2 Num }`.
fn inventory(bag: &[u8]) -> Option<Inventory> {
    let items: Vec<ItemStack> = msgs(bag, 2)
        .filter_map(|entry| {
            let id = uint(entry, 1)?;
            Some(ItemStack {
                id,
                name: names::item(id),
                count: uint(entry, 2).unwrap_or(0),
                stored: uint(entry, 3).filter(|&count| count > 0),
            })
        })
        .collect();
    let attribute_items: Vec<NamedCount> = msgs(bag, 4)
        .filter_map(|entry| {
            let id = uint(entry, 1)?;
            Some(NamedCount {
                id,
                name: names::item(id),
                count: uint(entry, 2).unwrap_or(0),
            })
        })
        .collect();
    if items.is_empty() && attribute_items.is_empty() {
        return None;
    }
    Some(Inventory {
        stacks: items.len() as u32,
        items,
        attribute_items,
    })
}

// --- RoleCs.Museum, BossRush, misc ---------------------------------------

/// `GlobalData { 10 ReachEndA, 11 ReachEndB }`.
pub fn endings(global: &[u8]) -> Option<Endings> {
    (!global.is_empty()).then(|| Endings {
        reach_end_a: flag(global, 10),
        reach_end_b: flag(global, 11),
    })
}

/// `GlobalData { 5 ShowSoulSkillBtn, 6 ShowFabaoBtn, 7 ShowJinDouYunBtn,
/// 8 ShowPropStanceBtn, 9 ShowPokeStanceBtn }`.
pub fn unlocks(global: &[u8]) -> Option<Unlocks> {
    (!global.is_empty()).then(|| Unlocks {
        spirits: flag(global, 5),
        vessels: flag(global, 6),
        somersault_cloud: flag(global, 7),
        pillar_stance: flag(global, 8),
        thrust_stance: flag(global, 9),
    })
}

/// `RoleBossRush { 1 Refight { 1 bossList: BossRushRefightBoss { 1 BossId,
/// 2 PassedMaxLevel, 4 bestRecords { 2 BattleData { 1 TotalTime, 2 Score } },
/// 6 refightStatisticsList { 2 BattleCount } } }, 2 ContinuousFight
/// { 1 bossGroups { 1 BossGroupId, 2 IsPassed, 4 bestRecords, 6 BattleCount } },
/// 3 BattleCount }`.
fn boss_rush(rush: &[u8]) -> Option<BossRush> {
    if rush.is_empty() {
        return None;
    }
    let fastest = |entry: &[u8]| -> Option<BossRushRecord> {
        msgs(entry, 4)
            .filter_map(|record| battle_record(msg(record, 2)))
            .min_by(|a, b| a.time_seconds.total_cmp(&b.time_seconds))
    };
    let records = |entry: &[u8]| msgs(entry, 4).count() as u32;
    let best = |entry: &[u8], number| -> (Option<f64>, Option<u32>) {
        let mut time: Option<f64> = None;
        let mut score: Option<u32> = None;
        for record in msgs(entry, number) {
            let battle = msg(record, 2);
            if let Some(t) = float(battle, 1).filter(|t| t.is_finite() && *t > 0.0) {
                let t = (f64::from(t) * 1000.0).round() / 1000.0;
                time = Some(time.map_or(t, |old| old.min(t)));
            }
            if let Some(s) = uint(battle, 2) {
                score = Some(score.map_or(s, |old| old.max(s)));
            }
        }
        (time, score)
    };
    let rematches: Vec<Rematch> = msgs(msg(rush, 1), 1)
        .filter_map(|boss| {
            let (best_time_seconds, best_score) = best(boss, 4);
            Some(Rematch {
                boss_id: uint(boss, 1)?,
                highest_level: uint(boss, 2).filter(|&level| level > 0),
                battles: msgs(boss, 6)
                    .map(|stat| uint(stat, 2).unwrap_or(0))
                    .fold(0u32, u32::saturating_add),
                best_time_seconds,
                best_score,
                records: records(boss),
                fastest: fastest(boss),
            })
        })
        .collect();
    let gauntlets: Vec<Gauntlet> = msgs(msg(rush, 2), 1)
        .filter_map(|group| {
            let (best_time_seconds, _) = best(group, 4);
            Some(Gauntlet {
                group_id: uint(group, 1)?,
                passed: flag(group, 2),
                battles: uint(group, 6).unwrap_or(0),
                best_time_seconds,
                records: records(group),
                fastest: fastest(group),
            })
        })
        .collect();
    Some(BossRush {
        battles: protobuf::get(rush, 3).and_then(Value::as_u64).unwrap_or(0),
        rematch_unlocked: rematches.len() as u32,
        rematch_cleared: rematches
            .iter()
            .filter(|boss| boss.highest_level.is_some())
            .count() as u32,
        rematches,
        gauntlets,
    })
}

/// `BossRushBattleData { 1 TotalTime, 2 Score, 5 ArchiveTime, 6 roleBase
/// { 1 Level }, 7 battleStyleInfo { 1 spellList { 2 CastCount }, 4 ItemCount,
/// 5 WineCount, 6 RollCount }, 8 damageInfo { 1 TotalDamage, 2 HightestDamage,
/// 4 TotalBeDamaged } }`. A record without a positive time is skipped.
fn battle_record(battle: &[u8]) -> Option<BossRushRecord> {
    let time = float(battle, 1).filter(|t| t.is_finite() && *t > 0.0)?;
    let style = msg(battle, 7);
    let damage = msg(battle, 8);
    let amount = |number| {
        float(damage, number)
            .filter(|value| value.is_finite() && *value >= 0.0)
            .map(|value| (f64::from(value) * 100.0).round() / 100.0)
    };
    let spell_casts = msgs(style, 1)
        .map(|cast| uint(cast, 2).unwrap_or(0))
        .fold(0u32, u32::saturating_add);
    Some(BossRushRecord {
        time_seconds: (f64::from(time) * 1000.0).round() / 1000.0,
        score: uint(battle, 2),
        level: uint(msg(battle, 6), 1).filter(|&level| level > 0),
        recorded_at: protobuf::get(battle, 5)
            .and_then(Value::as_i64)
            .filter(|&time| time > 0),
        damage_dealt: amount(1),
        highest_hit: amount(2),
        damage_taken: amount(4),
        rolls: (!style.is_empty()).then(|| uint(style, 6).unwrap_or(0)),
        items_used: (!style.is_empty()).then(|| uint(style, 4).unwrap_or(0)),
        drinks: (!style.is_empty()).then(|| uint(style, 5).unwrap_or(0)),
        spell_casts: (!style.is_empty()).then_some(spell_casts),
    })
}

/// Quests (`5 Task { 1 questList { 1 Id, 2 Stage } }`), chapter surprises,
/// garden (`15 Garden { 1 cropList }`), shop (`4 Shop { 2 buyRecords { 2 Num } }`)
/// and the slot's museum animations (`12 Museum { 7 mvIdList }`).
fn world(cs: &[u8]) -> Option<World> {
    if cs.is_empty() {
        return None;
    }
    let mut out = World::default();
    for quest in msgs(msg(cs, 5), 1) {
        let stage = match int(quest, 2) {
            Some(1) => {
                out.quest_stages_active += 1;
                QuestStage::Activated
            }
            Some(2) => {
                out.quest_stages_finished += 1;
                QuestStage::Finished
            }
            _ => continue,
        };
        if let Some(id) = uint(quest, 1).filter(|&id| id > 0) {
            out.quests.push(QuestProgress { id, stage });
        }
    }
    out.quests.sort_by_key(|quest| quest.id);
    out.surprises = msgs(msg(cs, 11), 2)
        .map(|chapter| ints(chapter, 4).count() as u32)
        .fold(0u32, u32::saturating_add);
    out.crops_planted = msgs(msg(cs, 15), 1).count() as u32;
    out.shop_purchases = msgs(msg(cs, 4), 2)
        .map(|record| uint(record, 2).unwrap_or(0))
        .fold(0u32, u32::saturating_add);
    out.chapter_animations = unique_sorted(ints(msg(cs, 12), 7));
    Some(out)
}

// --- invariants ----------------------------------------------------------

/// "With Full Spirit": its requirement list is every base spirit obtained.
const SPIRIT_ACHIEVEMENT: u32 = 81057;

fn checks(out: &Decoded, bag: &[u8], records: &[AchievementRecord], collection: &[u8]) -> Checks {
    let deaths_match_chapters = out.deaths.as_ref().map(|deaths| {
        let sum = deaths
            .by_chapter
            .iter()
            .fold(0u32, |sum, entry| sum.saturating_add(entry.count));
        match out.journey {
            Some(1) => deaths.total == sum,
            _ => deaths.total >= sum,
        }
    });
    let playtime_matches_journeys = out.playtime.as_ref().and_then(|playtime| {
        let journey = out.journey?;
        let current = playtime
            .journeys
            .iter()
            .find(|entry| entry.journey == journey)?
            .seconds;
        let sum = playtime
            .journeys
            .iter()
            .fold(0u64, |sum, entry| sum.saturating_add(entry.seconds));
        // One second of slack: the game rounds each timer separately.
        Some(playtime.total_seconds + 1 >= current && playtime.total_seconds <= sum + 1)
    });
    let game_clock_consistent = out.playtime.as_ref().map(|playtime| {
        [playtime.area_entered_at, playtime.last_rest_at]
            .iter()
            .flatten()
            .all(|&stamp| stamp <= playtime.total_seconds + 1)
    });
    let achievements_consistent = (!records.is_empty()).then(|| {
        records.iter().all(|record| {
            let met = (record.done.len() as u32).saturating_add(record.done_guids);
            !record.complete || record.required.is_none_or(|required| met >= required)
        })
    });
    let spirits_recorded = record(records, SPIRIT_ACHIEVEMENT).map(|record| {
        msgs(bag, 7)
            .filter_map(|entry| uint(entry, 1))
            .filter(|&id| id < 8100)
            .all(|id| record.done.binary_search(&id).is_ok())
    });
    let journal_classified = (!collection.is_empty()).then(|| {
        let classified: BTreeSet<u32> = [
            JOURNAL_LESSER,
            JOURNAL_CHIEFS,
            JOURNAL_KINGS,
            JOURNAL_CHARACTERS,
        ]
        .iter()
        .filter_map(|&id| record(records, id))
        .flat_map(|record| record.done.iter().copied())
        .collect();
        msgs(collection, 1)
            .filter_map(|entry| uint(entry, 1))
            .all(|id| classified.contains(&id))
    });
    let unlocks_consistent = out.unlocks.as_ref().map(|unlocks| {
        let stance_ok = match out.loadout.as_ref().and_then(|loadout| loadout.stance) {
            Some(Stance::Pillar) => unlocks.pillar_stance,
            Some(Stance::Thrust) => unlocks.thrust_stance,
            _ => true,
        };
        let spirits_ok = out
            .spirits
            .as_ref()
            .is_none_or(|spirits| spirits.collected == 0 || unlocks.spirits);
        stance_ok && spirits_ok
    });
    Checks {
        deaths_match_chapters,
        playtime_matches_journeys,
        achievements_consistent,
        spirits_recorded,
        journal_classified,
        not_behind_backups: None,
        playtime_within_wall_clock: None,
        game_clock_consistent,
        unlocks_consistent,
        boss_rush_records_consistent: None,
    }
}
