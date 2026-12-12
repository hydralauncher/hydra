//! Object tree to document. Every manager's save class is found by the
//! murmur3 hash of its type name, every field by the hash of its name (names
//! from the game's RSZ dump).

use crate::formats::re_engine_tree::{Class, Object, Value};

use super::document::*;
use super::tables::{
    self, Campaign, ClearRank, Difficulty, ItemCategory, MercenariesCharacter, MercenariesRank,
    MercenariesStage,
};

const MICROS_PER_MS: u64 = 1_000;
const MICROS_PER_SECOND: u64 = 1_000_000;
/// The game stores -1 for "no value" in id fields.
const NONE_ID: i64 = -1;
/// `chainsaw.ItemConditionFlag.Broken`.
const CONDITION_BROKEN: u64 = 1;
/// `SelectedCharmHashCode` of an empty charm hook.
const NO_CHARM: i64 = 0xFFFF_FFFF;
/// `chainsaw.InventorySlotType.Default`: a cell on the case grid.
const SLOT_ON_GRID: i64 = 0;
/// `chainsaw.ItemDirection.Rot_090`.
const TURNED: i64 = 1;
/// The case has 3 charm hooks.
const CHARM_HOOKS: usize = 3;

/// The manager save classes of a slot or system file, plus the validate data.
pub struct Sections<'a> {
    managers: Vec<&'a Class>,
    validate: Option<&'a Class>,
}

impl<'a> Sections<'a> {
    pub fn new(objects: &'a [Object]) -> Self {
        let root = objects.first().map(|object| &object.class);
        let managers = root
            .map(|root| {
                root.classes("GameSaveDataList")
                    .chain(root.classes("SystemSaveDataList"))
                    .collect()
            })
            .unwrap_or_default();
        let validate = objects.iter().map(|object| &object.class).find(|class| {
            class.is("share.SaveDataManager.GameSaveValidateData")
                || class.is("share.SaveDataManager.SystemSaveValidateData")
        });
        Sections { managers, validate }
    }

    fn get(&self, type_name: &str) -> Option<&'a Class> {
        self.managers
            .iter()
            .copied()
            .find(|class| class.is(type_name))
    }

    pub fn is_system(&self) -> bool {
        self.get("chainsaw.CampaignManager.SystemData").is_some()
    }

    pub fn validate(&self) -> Option<ValidateData> {
        let class = self.validate?;
        Some(ValidateData {
            version: u32_of(class, "Version")?,
            region_type: i32_of(class, "RegionType").unwrap_or(-1),
            cero_type: i32_of(class, "CeroType").unwrap_or(-1),
            over_play_go: class.bool("IsOverPlayGo").unwrap_or(false),
        })
    }
}

// ---- small helpers ---------------------------------------------------------

fn u32_of(class: &Class, name: &str) -> Option<u32> {
    u32::try_from(class.int(name)?).ok()
}

fn i32_of(class: &Class, name: &str) -> Option<i32> {
    i32::try_from(class.int(name)?).ok()
}

fn count_of(class: &Class, name: &str) -> u32 {
    u32_of(class, name).unwrap_or(0)
}

fn micros(class: &Class, name: &str) -> Option<u64> {
    class.uint(name).and_then(crate::safe_u64)
}

fn seconds(class: &Class, name: &str) -> Option<u64> {
    micros(class, name).map(|value| value / MICROS_PER_SECOND)
}

fn millis(class: &Class, name: &str) -> Option<u64> {
    micros(class, name).map(|value| value / MICROS_PER_MS)
}

pub fn chapter_ref(id: i64) -> ChapterRef {
    ChapterRef {
        id,
        name: tables::Chapter::from_id(id),
        number: tables::main_chapter_number(id),
    }
}

fn item_ref(id: i64) -> ItemRef {
    ItemRef {
        id,
        category: tables::item_category(id),
        name: tables::item_name(id),
    }
}

fn difficulty(class: &Class, name: &str) -> Option<Difficulty> {
    Difficulty::from_id(class.int(name)?)
}

fn combat(class: &Class) -> Combat {
    Combat {
        kills: count_of(class, "_KillCount"),
        deaths: count_of(class, "_Death"),
        shots: count_of(class, "_HitAttempt"),
        hits: count_of(class, "_HitSuccess"),
        damage_taken: count_of(class, "_DamageCount"),
        hook_shots: count_of(class, "_HookShotCount"),
    }
}

fn add(total: &mut CombatTotals, part: &Combat) {
    total.kills = total.kills.saturating_add(part.kills);
    total.deaths = total.deaths.saturating_add(part.deaths);
    total.shots = total.shots.saturating_add(part.shots);
    total.hits = total.hits.saturating_add(part.hits);
    total.damage_taken = total.damage_taken.saturating_add(part.damage_taken);
    total.hook_shots = total.hook_shots.saturating_add(part.hook_shots);
}

fn chapter_stats(class: &Class) -> ChapterStats {
    ChapterStats {
        chapter: chapter_ref(class.int("_Chapter").unwrap_or(NONE_ID)),
        difficulty: difficulty(class, "_ProceedDifficulty"),
        lap_time_ms: millis(class, "_ChapterLapTime").unwrap_or(0),
        total_play_time_ms: millis(class, "_TotalPlayTime").unwrap_or(0),
        combat: combat(class),
        saves: u32_of(class, "_SaveCount"),
    }
}

fn run_record(class: &Class) -> RunRecord {
    let chapters: Vec<ChapterStats> = class
        .classes("_ChapterStatsHistory")
        .map(chapter_stats)
        .collect();
    let mut totals = CombatTotals::default();
    for chapter in &chapters {
        add(&mut totals, &chapter.combat);
    }
    RunRecord {
        difficulty: difficulty(class, "_ClearDifficulty"),
        clear_time_ms: millis(class, "_GameClearTime").unwrap_or(0),
        saves: count_of(class, "_Saves"),
        playthrough: count_of(class, "_Playthrough"),
        rank: class.int("_Rank").and_then(ClearRank::from_id),
        total_play_time_ms: millis(class, "_TotalPlayTime").filter(|ms| *ms > 0),
        totals,
        chapters,
    }
}

// ---- system file -----------------------------------------------------------

pub fn system(sections: &Sections, file: String, modified: Option<i64>) -> SystemSave {
    let clock = sections.get("chainsaw.ChainsawGameClock.SystemSaveData");
    let campaign = sections.get("chainsaw.CampaignManager.SystemData");
    let stats = sections.get("chainsaw.GameStatsManager.SystemSaveData");
    let additional = sections
        .get("chainsaw.AdditionalManager.SystemSaveData")
        .and_then(|class| class.class("SaveData"));

    let mode_seconds = clock
        .map(|clock| {
            clock
                .classes("SystemElapsedTimerList")
                .filter_map(|timer| {
                    let mode = match timer.string("ID")? {
                        "Campaign1001" => Campaign::Main,
                        "Campaign1011" => Campaign::SeparateWays,
                        "Campaign1021" => Campaign::Mercenaries,
                        _ => return None,
                    };
                    Some(ModeTime {
                        mode,
                        seconds: seconds(timer, "Time")?,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let main = campaign.map(|campaign| {
        campaign_progress(
            campaign.class("_MainCampaignSystemClearInfo"),
            campaign.class("_MainCampaignCollectData"),
            stats,
            "",
        )
    });
    let separate_ways = campaign
        .filter(|campaign| campaign.get("_Cp1011SystemClearInfo").is_some())
        .map(|campaign| {
            campaign_progress(
                campaign.class("_Cp1011SystemClearInfo"),
                campaign.class("_Cp1011CollectData"),
                stats,
                "Cp1011",
            )
        });

    SystemSave {
        file,
        file_modified_at_ms: modified,
        running_seconds: sections
            .get("share.GameClock.SystemSaveData")
            .and_then(|class| seconds(class, "_SystemElapsedTime")),
        mode_seconds,
        main_real_time_seconds: clock.and_then(|clock| seconds(clock, "MainCampaignRealTimeSave")),
        main,
        separate_ways,
        separate_ways_unlocked: additional
            .and_then(|data| data.class("InfoSaveData1011"))
            .and_then(|info| info.bool("bOpenGame")),
        castellans: castellans(sections, stats),
        challenges: challenges(sections),
        bonus_shop: bonus_shop(sections),
        costumes_unlocked: unlocked_ids(sections, "saveCostumeDatas"),
        accessories_unlocked: unlocked_ids(sections, "saveAccessoryDatas"),
        files_read: sections
            .get("chainsaw.FileManager.SystemSaveData")
            .and_then(|class| class.array("_EverReadIDs"))
            .unwrap_or_default()
            .iter()
            .filter_map(|value| u32::try_from(value.as_i64()?).ok())
            .collect(),
        profile_items: sections
            .get("chainsaw.InventoryManager.SystemSaveData")
            .map(|class| {
                class
                    .classes("ItemGetDatas")
                    .filter(|data| data.bool("IsGet") == Some(true))
                    .filter_map(|data| data.int("ItemID"))
                    .map(item_ref)
                    .collect()
            })
            .unwrap_or_default(),
        shooting_gallery: sections
            .get("chainsaw.ShootingGalleryManager.SystemSaveData")
            .map(|class| {
                class
                    .classes("ScoreDatas")
                    .filter_map(gallery_best)
                    .collect()
            })
            .unwrap_or_default(),
        mercenaries: additional.map(mercenaries),
        load_menu: sections
            .get("chainsaw.gui.SaveLoadMenuGuiManagerSystemSaveData")
            .map(|class| {
                class
                    .classes("SaveSlotInfos")
                    .filter_map(load_menu_entry)
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// One story's clear counts and best records. `suffix` is "" for the main
/// story and "Cp1011" for Separate Ways.
fn campaign_progress(
    clear_info: Option<&Class>,
    collect: Option<&Class>,
    stats: Option<&Class>,
    suffix: &str,
) -> CampaignProgress {
    let mut progress = CampaignProgress::default();
    if let Some(info) = clear_info {
        for (id, difficulty) in Difficulty::ALL {
            let Some(entry) = info.class(&format!("_Rank_{id}ClearNum")) else {
                continue;
            };
            let clears = count_of(entry, "_ClearNum");
            progress.total_clears = progress.total_clears.saturating_add(clears);
            progress
                .clears
                .push(DifficultyClears { difficulty, clears });
        }
        progress.cleared_runs = info
            .array("_ClearedCampaignGuids")
            .map_or(0, |guids| guids.len() as u32);
    }
    if let Some(collect) = collect {
        progress.new_games_started = u32_of(collect, "_CountStartNewGame");
        progress.new_game_plus_started = u32_of(collect, "_CountStartNextRound");
    }
    if let Some(stats) = stats {
        progress.furthest_chapter = stats
            .int(&format!("_MostProceedChapter{suffix}"))
            .filter(|id| *id != NONE_ID)
            .map(chapter_ref);
        progress.best_chapters = stats
            .classes(&format!("_BestChapterStatsHistory{suffix}"))
            .map(chapter_stats)
            .collect();
        progress.best_runs = stats
            .classes(&format!("_BestCampaignStatsHistory{suffix}"))
            .map(run_record)
            .collect();
    }
    progress
}

fn castellans(sections: &Sections, stats: Option<&Class>) -> Option<Castellans> {
    let gimmicks = sections.get("chainsaw.GimmickManager.SystemSaveData");
    if stats.is_none() && gimmicks.is_none() {
        return None;
    }
    let chapters = stats
        .map(|stats| {
            stats
                .classes("_ChapterFigures")
                .filter(|figure| figure.bool("_HasBrokenFigure") == Some(true))
                .filter_map(|figure| figure.int("_Chapter"))
                .map(chapter_ref)
                .collect()
        })
        .unwrap_or_default();
    let destroyed = gimmicks
        .map(|gimmicks| {
            gimmicks
                .classes("Datas")
                .filter(|item| {
                    item.classes("Accessories")
                        .any(|accessory| accessory.bool("IsBroken") == Some(true))
                })
                .count() as u32
        })
        .unwrap_or(0);
    Some(Castellans {
        chapters,
        destroyed,
    })
}

fn challenges(sections: &Sections) -> Option<Challenges> {
    let records = sections.get("chainsaw.GameRecordManager.SaveData")?;
    let list = |name: &str| -> Vec<&Class> {
        records
            .classes(name)
            .filter_map(|entry| entry.class("ElementData"))
            .collect()
    };
    let main = list("SaveRecordList");
    let separate_ways = list("SaveRecordList_Cp11");
    let completed = |entries: &[&Class]| {
        entries
            .iter()
            .filter(|e| e.bool("_IsUnlock") == Some(true))
            .count() as u32
    };
    let records_out = main
        .iter()
        .chain(&separate_ways)
        .filter_map(|entry| {
            let record = ChallengeRecord {
                id: u32_of(entry, "_RecordID")?,
                completed: entry.bool("_IsUnlock").unwrap_or(false),
                count: entry.int("_Count").unwrap_or(0),
                progress_bits: entry
                    .uint("_ProgressBitFlag")
                    .and_then(|bits| u32::try_from(bits).ok())
                    .unwrap_or(0),
            };
            (record.completed || record.count != 0 || record.progress_bits != 0).then_some(record)
        })
        .collect();
    Some(Challenges {
        points: count_of(records, "_ExPoint"),
        main_completed: completed(&main),
        main_total: main.len() as u32,
        separate_ways_completed: completed(&separate_ways),
        separate_ways_total: separate_ways.len() as u32,
        records: records_out,
    })
}

fn bonus_shop(sections: &Sections) -> Option<BonusShop> {
    let records = sections.get("chainsaw.GameRecordManager.SaveData")?;
    let entries: Vec<&Class> = records
        .classes("SaveRecordExShopList")
        .filter_map(|entry| entry.class("ElementData"))
        .collect();
    let purchased_ids: Vec<u32> = entries
        .iter()
        .filter(|entry| entry.bool("_IsBuy") == Some(true))
        .filter_map(|entry| u32_of(entry, "_BonusID"))
        .collect();
    Some(BonusShop {
        available: entries
            .iter()
            .filter(|entry| entry.bool("_IsUnlock") == Some(true))
            .count() as u32,
        purchased: purchased_ids.len() as u32,
        purchased_ids,
    })
}

fn unlocked_ids(sections: &Sections, list: &str) -> Vec<u32> {
    sections
        .get("chainsaw.GuiCostumeManager.SystemSaveData")
        .map(|class| {
            class
                .classes(list)
                .filter(|entry| entry.bool("_IsUnlock") == Some(true))
                .filter_map(|entry| u32_of(entry, "_ID"))
                .collect()
        })
        .unwrap_or_default()
}

fn gallery_best(class: &Class) -> Option<GalleryBest> {
    let place: String = class
        .string("PlaceId")
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(64)
        .collect();
    Some(GalleryBest {
        stage: u32_of(class, "Stage")?,
        place,
        high_score: u64::try_from(class.int("HighScore")?).ok()?,
        cleared: class.bool("IsClear").unwrap_or(false),
        all_coins: class.bool("IsAllCoin").unwrap_or(false),
        best_rank: class
            .string("BestRank")
            .and_then(|rank| rank.trim().parse().ok()),
    })
}

fn mercenaries(data: &Class) -> Mercenaries {
    let info = data.class("InfoSaveData");
    let kinds = |name: &str| -> Vec<i64> {
        info.and_then(|info| info.array(name))
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_i64)
            .collect()
    };
    let high_scores = data
        .class("ResultSaveData")
        .map(|result| {
            result
                .classes("HighScores")
                .filter_map(|score| {
                    Some(MercenariesScore {
                        stage: MercenariesStage::from_id(score.int("Stage")?)?,
                        character: MercenariesCharacter::from_id(score.int("Character")?)?,
                        score: u32_of(score, "Score")?,
                        rank: score.int("Rank").and_then(MercenariesRank::from_id),
                        max_combo: count_of(score, "MaxCombo"),
                        sent_to_ranking: score.bool("SendRanking").unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Mercenaries {
        opened: info
            .and_then(|info| info.bool("bOpenGame"))
            .unwrap_or(false),
        characters_unlocked: kinds("UnlockCharaKinds")
            .into_iter()
            .filter_map(MercenariesCharacter::from_id)
            .collect(),
        stages_unlocked: kinds("UnlockStageKinds")
            .into_iter()
            .filter_map(MercenariesStage::from_id)
            .collect(),
        high_scores,
    }
}

fn load_menu_entry(class: &Class) -> Option<LoadMenuEntry> {
    Some(LoadMenuEntry {
        slot_index: u32_of(class, "SlotIndex")?,
        chapter: chapter_ref(class.int("ChapterID").unwrap_or(NONE_ID)),
        stage: class.int("Stage").unwrap_or(NONE_ID),
        difficulty: difficulty(class, "Difficulty"),
        save_count: count_of(class, "SaveCount"),
        clear_count: count_of(class, "MainCampaignClearCount"),
        just_cleared: class.bool("JustMainCampaignCleared").unwrap_or(false),
        just_chapter_cleared: class.bool("JustChapterCleared").unwrap_or(false),
    })
}

// ---- story slots -----------------------------------------------------------

pub struct SlotFile {
    pub file: String,
    pub modified: Option<i64>,
    pub number: u32,
}

pub fn slot(sections: &Sections, source: SlotFile) -> Slot {
    let campaign_data = sections.get("chainsaw.CampaignManager.GameData");
    let initial = campaign_data.and_then(|data| data.class("_InitialSettings"));
    let stats = sections.get("chainsaw.GameStatsManager.GameSaveData");
    let clock = sections.get("share.GameClock.GameSaveData");
    let start_chapter = initial.and_then(|initial| initial.int("_Chapter"));

    let separate_ways = source.number >= 100
        || start_chapter.is_some_and(|id| tables::SEPARATE_WAYS_CHAPTERS.contains(&id));
    let (campaign, order): (Campaign, &[i64]) = if separate_ways {
        (Campaign::SeparateWays, &tables::SEPARATE_WAYS_CHAPTERS)
    } else {
        (Campaign::Main, &tables::MAIN_CHAPTERS)
    };

    let chapters: Vec<ChapterStats> = stats
        .map(|stats| {
            stats
                .classes("_CurrentChapterStatsHistorySave")
                .map(chapter_stats)
                .collect()
        })
        .unwrap_or_default();
    let current_chapter = stats
        .and_then(|stats| stats.class("_OngoingSave"))
        .map(|ongoing| OngoingChapter {
            started_at_ms: millis(ongoing, "_ChapterStartTime").unwrap_or(0),
            combat: combat(ongoing),
            boss_fights: ongoing
                .classes("_BossLapSaves")
                .map(|lap| BossFight {
                    boss: lap.int("ID").unwrap_or(NONE_ID),
                    started_at_ms: millis(lap, "StartTime").unwrap_or(0),
                    ended_at_ms: millis(lap, "EndTime").filter(|ms| *ms > 0),
                })
                .collect(),
        });
    let mut totals = CombatTotals::default();
    for chapter in &chapters {
        add(&mut totals, &chapter.combat);
    }
    if let Some(current) = &current_chapter {
        add(&mut totals, &current.combat);
    }

    let chapter_saves: Vec<ChapterCount> = campaign_data
        .map(|data| {
            data.classes("_ChapterSaves")
                .filter_map(|entry| {
                    Some(ChapterCount {
                        chapter: chapter_ref(entry.int("ID")?),
                        count: count_of(entry, "Count"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    // The current chapter is the later of the last chapter saved in and the
    // one after the finished chapters (matches the load menu on every corpus
    // save).
    let last_saved = chapter_saves
        .last()
        .and_then(|entry| order.iter().position(|id| *id == entry.chapter.id));
    let after_finished = (chapters.len() < order.len()).then_some(chapters.len());
    let chapter = last_saved
        .max(after_finished)
        .and_then(|index| order.get(index))
        .map(|id| chapter_ref(*id));

    let clears = campaign_data
        .and_then(|data| data.class("_MainCampaignGameClearInfo"))
        .and_then(|info| info.array("_ClearedCampaignGuids"))
        .map_or(0, |guids| guids.len() as u32);

    let clock_out = clock
        .map(|clock| Clock {
            elapsed_seconds: seconds(clock, "_GameElapsedTime").unwrap_or(0),
            cutscene_seconds: seconds(clock, "_DemoSpendingTime").unwrap_or(0),
            inventory_seconds: seconds(clock, "_InventorySpendingTime").unwrap_or(0),
            pause_seconds: seconds(clock, "_PauseSpendingTime").unwrap_or(0),
            playthrough_seconds: stats
                .and_then(|stats| stats.class("_PlaythroughGameSave"))
                .and_then(|save| seconds(save, "_TotalPlaythoughTime"))
                .filter(|seconds| *seconds > 0),
        })
        .unwrap_or_default();
    // The play time the save screen shows (checked against the save detail
    // text on the corpus): elapsed minus cutscenes and pauses.
    let play_time_seconds = clock
        .map(|clock| {
            let value = |name| micros(clock, name).unwrap_or(0);
            value("_GameElapsedTime")
                .saturating_sub(value("_DemoSpendingTime"))
                .saturating_sub(value("_PauseSpendingTime"))
                / MICROS_PER_SECOND
        })
        .unwrap_or(0);

    let inventory = sections.get("chainsaw.InventoryManager.GameSaveData");
    let shop = sections.get("chainsaw.InGameShopManager.GameSaveData");
    let items_obtained: Vec<ItemRef> = inventory
        .map(|inventory| {
            inventory
                .classes("ItemGetDataList")
                .filter(|entry| entry.bool("IsGet") == Some(true))
                .filter_map(|entry| entry.int("ItemID"))
                .filter(|id| *id > 0)
                .map(item_ref)
                .collect()
        })
        .unwrap_or_default();
    let treasures_obtained = items_obtained
        .iter()
        .filter(|item| {
            matches!(
                item.category,
                ItemCategory::Treasure | ItemCategory::CombinableTreasure
            )
        })
        .count() as u32;

    // The storage (`ArmouryManager`): each entry is an item plus how many of
    // it are stacked there.
    let armoury: Vec<(&Class, Option<i32>)> = sections
        .get("chainsaw.ArmouryManager.GameSaveData")
        .map(|armoury| {
            armoury
                .classes("ArmouryItems")
                .filter_map(|entry| {
                    Some((entry.class("Item")?, i32_of(entry, "CurrVirtualStackCount")))
                })
                .collect()
        })
        .unwrap_or_default();

    let requests: Vec<Request> = sections
        .get("chainsaw.QuestManager.GameSaveData")
        .map(|quests| {
            quests
                .classes("QuestOrderSaves")
                .filter_map(request)
                .collect()
        })
        .unwrap_or_default();

    Slot {
        file: source.file,
        file_modified_at_ms: source.modified,
        campaign,
        slot: source.number % 100,
        auto_save: source.number.is_multiple_of(100),
        difficulty: campaign_data.and_then(|data| difficulty(data, "_CurrentDifficulty")),
        chapter,
        start_chapter: start_chapter.map(chapter_ref),
        clears,
        playthrough: clears.saturating_add(1),
        just_cleared: campaign_data
            .and_then(|data| data.class("_JustClear"))
            .and_then(|flag| flag.bool("_MainCampaign"))
            .unwrap_or(false),
        save_count: campaign_data.map_or(0, |data| count_of(data, "_SaveCount")),
        chapter_saves,
        play_time_seconds,
        clock: clock_out,
        accuracy_percent: (totals.shots > 0)
            .then(|| (f64::from(totals.hits) * 100.0 / f64::from(totals.shots)).min(100.0)),
        totals,
        chapters,
        current_chapter,
        pesetas: inventory.and_then(|inventory| u32_of(inventory, "PTAS")),
        spinels: shop.and_then(|shop| u32_of(shop, "SpinelCount")),
        characters: characters(sections),
        inventories: inventory
            .map(|inventory| inventories(inventory, &skin_settings(sections)))
            .unwrap_or_default(),
        stored_weapons: armoury
            .iter()
            .filter(|(item, _)| item.is("chainsaw.WeaponItem"))
            .filter_map(|(item, count)| {
                let mut weapon = weapon(item)?;
                weapon.stored_count = *count;
                Some(weapon)
            })
            .collect(),
        stored_items: armoury
            .iter()
            .filter(|(item, _)| !item.is("chainsaw.WeaponItem"))
            .filter_map(|(item, count)| {
                let mut stack = stack(item)?;
                stack.count = count.unwrap_or(stack.count);
                Some(stack)
            })
            .collect(),
        items_obtained,
        treasures_obtained,
        fully_upgraded_weapons: shop
            .map(|shop| {
                shop.classes("WeaponCustomMaxRecord")
                    .filter_map(|entry| tables::weapon_item(entry.int("WeaponID")?))
                    .map(item_ref)
                    .collect()
            })
            .unwrap_or_default(),
        spinel_rewards_bought: shop.map_or(0, |shop| {
            shop.classes("InGameShopRewardSaveDatas")
                .filter(|entry| entry.int("Progress").is_some_and(|progress| progress > 0))
                .count() as u32
        }),
        treasure_combined: shop.and_then(|shop| shop.bool("IsTreasureCombined")),
        case_charms: sections
            .get("chainsaw.CharmManager.GameSaveData")
            .map(|charms| {
                charms
                    .classes("GameSaveRecordList")
                    .take(CHARM_HOOKS)
                    .enumerate()
                    .filter_map(|(hook, entry)| {
                        let id = entry.int("SelectedCharmHashCode")?;
                        (id != NO_CHARM && id > 0).then(|| CaseCharm {
                            hook: hook as u32,
                            charm: item_ref(id),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
        charm_draws: sections
            .get("chainsaw.CharmManager.GameSaveData")
            .map(|charms| {
                charms
                    .classes("LotteryTable")
                    .map(|table| count_of(table, "_CurrnetCount"))
                    .collect()
            })
            .unwrap_or_default(),
        requests_completed: requests.iter().filter(|request| request.completed).count() as u32,
        requests,
        shooting_gallery: sections
            .get("chainsaw.ShootingGalleryManager.GameSaveData")
            .map(|gallery| {
                gallery
                    .classes("_RecordDataList")
                    .enumerate()
                    .map(|(stage, record)| gallery_stage(stage as u32, record))
                    .collect()
            })
            .unwrap_or_default(),
        challenge_counters: sections
            .get("chainsaw.GameRecordManager.GameSaveData")
            .map(|records| {
                records
                    .classes("GameSaveRecordList")
                    .map(|entry| {
                        let param = entry.int("_RecordParamID").unwrap_or(NONE_ID);
                        ChallengeCounter {
                            challenge: counter_challenge(param),
                            param,
                            count: entry.int("_Count").unwrap_or(0),
                            unattainable_bits: entry
                                .uint("_Unattainable")
                                .and_then(|bits| u32::try_from(bits).ok())
                                .unwrap_or(0),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default(),
        map_areas_revealed: sections
            .get("chainsaw.LevelMapDataManager.SaveData")
            .and_then(|map| map.array("Detected"))
            .map_or(0, |areas| areas.len() as u32),
        dynamic_difficulty: sections
            .get("chainsaw.GameRankSystem.GameSaveData")
            .and_then(|rank| rank.class("GameRankSaveData"))
            .map(|rank| DynamicDifficulty {
                action_point: rank.float("ActionPoint").unwrap_or(0.0),
                item_point: rank.float("ItemPoint").unwrap_or(0.0),
                kill_count: count_of(rank, "RankPointKillCount"),
                infinite_save_points: rank.bool("IsInfiniteSavePoint").unwrap_or(false),
            }),
    }
}

/// `chainsaw.GameRecordGameSaveParamID`: which challenge a per-run counter
/// feeds (`Record_061`, `Record_064`, ...).
fn counter_challenge(param: i64) -> Option<u32> {
    const RECORDS: [u32; 23] = [
        61, 64, 66, 68, 76, 80, 81, 94, 95, 96, 97, 103, 82, 77, 78, 79, 235, 236, 226, 246, 247,
        248, 249,
    ];
    RECORDS.get(usize::try_from(param).ok()?).copied()
}

fn characters(sections: &Sections) -> Vec<CharacterState> {
    let Some(manager) = sections.get("chainsaw.CharacterManager.GameSaveData") else {
        return Vec::new();
    };
    manager
        .classes("_CharacterSaves")
        .filter_map(|backup| {
            let role = if backup.is("chainsaw.PlayerBaseBackup") {
                Role::Player
            } else if backup.is("chainsaw.PartnerBaseBackup") {
                Role::Partner
            } else {
                return None;
            };
            Some(CharacterState {
                role,
                context: backup
                    .class("_ContextID")
                    .and_then(|context| context.int("_Index"))
                    .unwrap_or(NONE_ID),
                hp: i32_of(backup, "_HP")?,
                max_hp: i32_of(backup, "_MaxHP")?,
                stage: backup.int("_CurrentStageID").unwrap_or(NONE_ID),
            })
        })
        .take(16)
        .collect()
}

/// `AttacheCaseGameSaveData.SkinSettingSaveData.Settings`: the skin item
/// each character's case wears, by `chainsaw.CharacterKindID`. Its `Size`
/// and `Skin` fields are -1 on every corpus save; the item id names it.
fn skin_settings(sections: &Sections) -> Vec<(i64, i64)> {
    sections
        .get("chainsaw.AttacheCaseGameSaveData")
        .and_then(|case| case.class("SkinSettingSaveData"))
        .map(|settings| {
            settings
                .classes("Settings")
                .take(16)
                .filter_map(|entry| Some((entry.int("CharacterID")?, entry.int("ItemId")?)))
                .filter(|(_, item)| *item > 0)
                .collect()
        })
        .unwrap_or_default()
}

fn case_skin(id: i64) -> CaseSkin {
    CaseSkin {
        item: item_ref(id),
        perk: tables::case_skin_perk(id),
    }
}

fn footprint(id: i64) -> Option<Footprint> {
    tables::item_footprint(id).map(|(columns, rows)| Footprint { columns, rows })
}

/// `SlotIndex`, a struct of two i32: row, then column.
fn slot_index(entry: &Class) -> Option<(u32, u32)> {
    let bytes = entry.get("SlotIndex")?.as_bytes()?;
    let row = i32::from_le_bytes(bytes.get(0..4)?.try_into().ok()?);
    let column = i32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?);
    Some((u32::try_from(row).ok()?, u32::try_from(column).ok()?))
}

/// An item instance's `_ID` (a GUID): what equip and shortcut entries name.
/// Only compared, never emitted.
fn instance_id(class: &Class) -> Option<&[u8]> {
    class
        .get("_ID")
        .or_else(|| class.get("ID"))
        .and_then(Value::as_bytes)
        .filter(|id| id.iter().any(|byte| *byte != 0))
}

fn shortcut_direction(id: i64) -> Option<ShortcutDirection> {
    Some(match id {
        0 => ShortcutDirection::Left,
        1 => ShortcutDirection::Right,
        2 => ShortcutDirection::Down,
        3 => ShortcutDirection::Up,
        4 => ShortcutDirection::Center,
        5 => ShortcutDirection::OuterLeft,
        6 => ShortcutDirection::OuterRight,
        7 => ShortcutDirection::OuterDown,
        8 => ShortcutDirection::OuterUp,
        _ => return None,
    })
}

/// The grid placement of one `InventoryItemSaveData`.
fn grid_placement(entry: &Class, id: i64) -> Placement {
    let footprint = footprint(id);
    let in_case = entry.int("SlotType") == Some(SLOT_ON_GRID);
    let position = in_case
        .then(|| slot_index(entry))
        .flatten()
        .map(|(row, column)| {
            let turned = entry.int("CurrDirection") == Some(TURNED);
            CasePosition {
                column,
                row,
                rotation: if turned { 90 } else { 0 },
                covers: footprint.map(|size| {
                    if turned {
                        Footprint {
                            columns: size.rows,
                            rows: size.columns,
                        }
                    } else {
                        size
                    }
                }),
            }
        });
    Placement {
        in_case,
        footprint,
        position,
        ..Placement::default()
    }
}

fn list_placement(entry: &Class) -> Placement {
    Placement {
        list_slot: slot_index(entry).map(|(row, column)| ListSlot { row, column }),
        ..Placement::default()
    }
}

/// The attache case grid of one `chainsaw.InventorySaveData`: weapons and
/// items with their cells, plus which are equipped or on a shortcut.
fn case_items(data: &Class, inventory: &mut Inventory) {
    let equips: Vec<(&[u8], EquipSlot)> = data
        .classes("EquipInfos")
        .take(3)
        .enumerate()
        .filter_map(|(index, equip)| {
            let slot = match index {
                0 => EquipSlot::Main,
                1 => EquipSlot::Sub,
                _ => EquipSlot::StealthKill,
            };
            Some((instance_id(equip)?, slot))
        })
        .collect();
    let shortcuts: Vec<(&[u8], u32, ShortcutDirection)> = data
        .classes("ShortcutInfos")
        .take(32)
        .filter_map(|shortcut| {
            Some((
                instance_id(shortcut)?,
                u32::try_from(shortcut.int("ShortcutType")?).ok()?,
                shortcut_direction(shortcut.int("Direction")?)?,
            ))
        })
        .collect();
    let mut cells_used: u32 = 0;
    for entry in data.classes("InventoryItems") {
        let Some(item) = entry.class("Item") else {
            continue;
        };
        let Some(id) = item.int("_ItemId") else {
            continue;
        };
        let mut placement = grid_placement(entry, id);
        if let Some(instance) = instance_id(item) {
            placement.equipped = equips
                .iter()
                .find(|(equip, _)| *equip == instance)
                .map(|(_, slot)| *slot);
            placement.shortcut = shortcuts
                .iter()
                .find(|(shortcut, _, _)| *shortcut == instance)
                .map(|(_, set, direction)| Shortcut {
                    set: *set,
                    direction: *direction,
                });
        }
        if let Some(covers) = placement.position.as_ref().and_then(|at| at.covers) {
            cells_used = cells_used.saturating_add(covers.columns.saturating_mul(covers.rows));
        }
        if item.is("chainsaw.WeaponItem") {
            if let Some(mut weapon) = weapon(item) {
                weapon.placement = placement;
                inventory.weapons.push(weapon);
            }
        } else if let Some(mut stack) = stack(item) {
            stack.placement = placement;
            inventory.items.push(stack);
        }
    }
    inventory.case_grid = inventory
        .case_size
        .and_then(tables::CaseSize::from_id)
        .map(|size| {
            let (columns, rows) = size.grid();
            CaseGrid {
                size,
                columns,
                rows,
                cells_used,
            }
        });
}

fn inventories(manager: &Class, skins: &[(i64, i64)]) -> Vec<Inventory> {
    let mut out: Vec<Inventory> = Vec::new();
    for data in manager.classes("InventorySaveDatas") {
        let Some(context) = data.class("ContextID") else {
            continue;
        };
        let owner_index = context.int("_Index").unwrap_or(NONE_ID);
        let position = match out.iter().position(|inv| inv.owner_index == owner_index) {
            Some(position) => position,
            None => {
                if out.len() >= 16 {
                    continue;
                }
                let (owner, kind) = match owner_index {
                    4000 => (Some(Owner::Leon), tables::LEON_KIND),
                    4100 => (Some(Owner::Ashley), tables::ASHLEY_KIND),
                    4200 => (Some(Owner::Ada), tables::ADA_KIND),
                    _ => (None, NONE_ID),
                };
                out.push(Inventory {
                    owner_index,
                    owner,
                    skin: skins
                        .iter()
                        .find(|(character, _)| *character == kind)
                        .map(|(_, item)| case_skin(*item)),
                    ..Inventory::default()
                });
                out.len() - 1
            }
        };
        let Some(inventory) = out.get_mut(position) else {
            continue;
        };
        if data.is("chainsaw.InventorySaveData") {
            inventory.case_size = data
                .class("InventorySize")
                .and_then(|size| i32_of(size, "CurrInventorySize"));
            case_items(data, inventory);
        } else if data.is("chainsaw.KeyItemInventorySaveData") {
            inventory
                .key_items
                .extend(data.classes("Items").filter_map(|entry| {
                    let mut stack = stack(entry.class("Item")?)?;
                    stack.placement = list_placement(entry);
                    Some(stack)
                }));
        } else if data.is("chainsaw.TreasureInventorySaveData") {
            inventory
                .treasures
                .extend(data.classes("Items").filter_map(|entry| {
                    let item = entry.class("Item")?;
                    let gems = item
                        .class("_TreasureCombineInfo")
                        .map(|info| {
                            info.classes("_Datas")
                                .filter_map(|gem| gem.int("_CombinedItemId"))
                                .filter(|id| *id > 0)
                                .map(item_ref)
                                .collect()
                        })
                        .unwrap_or_default();
                    Some(Treasure {
                        item: item_ref(item.int("_ItemId")?),
                        gems,
                        placement: list_placement(entry),
                    })
                }));
        } else if data.is("chainsaw.UniqueInventorySaveData") {
            inventory.uniques.extend(
                data.classes("Items")
                    .filter_map(|entry| stack(entry.class("Item")?)),
            );
            for unique in &inventory.uniques {
                let id = unique.item.id;
                if tables::case_skin_perk(id).is_some()
                    && !inventory.skins_owned.iter().any(|skin| skin.item.id == id)
                {
                    inventory.skins_owned.push(case_skin(id));
                }
            }
        }
    }
    out.retain(|inventory| {
        !(inventory.weapons.is_empty()
            && inventory.items.is_empty()
            && inventory.key_items.is_empty()
            && inventory.treasures.is_empty()
            && inventory.uniques.is_empty())
    });
    out
}

fn stack(item: &Class) -> Option<ItemStack> {
    Some(ItemStack {
        item: item_ref(item.int("_ItemId")?),
        count: i32_of(item, "_CurrentItemCount").unwrap_or(0),
        placement: Placement::default(),
    })
}

fn weapon(item: &Class) -> Option<Weapon> {
    let custom = item.class("_CustomLevelInWeapon");
    let mut upgrades = Vec::new();
    let mut exclusive_upgrade = None;
    if let Some(custom) = custom {
        for level in custom.classes("_CommonLevelInWeapon") {
            let kind = match level.int("_CommonCustomCategory") {
                Some(0) => UpgradeKind::Firepower,
                Some(1) => UpgradeKind::Stabilization,
                Some(2) => UpgradeKind::AmmoCapacity,
                Some(3) => UpgradeKind::ShotgunSpread,
                _ => UpgradeKind::Other,
            };
            upgrades.push(Upgrade {
                kind,
                level: count_of(level, "_NowLevel"),
            });
        }
        for level in custom.classes("_IndividualLevelInWeapon") {
            let kind = match level.int("_IndividualCustomCategory") {
                Some(0) => UpgradeKind::CriticalRate,
                Some(1) => UpgradeKind::Penetration,
                Some(2) => UpgradeKind::UsableAmmo,
                Some(3) => UpgradeKind::Reload,
                Some(4) => UpgradeKind::Repair,
                Some(5) => UpgradeKind::Polish,
                Some(6) => UpgradeKind::Durability,
                Some(7) => UpgradeKind::ReloadSpeed,
                Some(8) => UpgradeKind::RateOfFire,
                Some(9) => UpgradeKind::AmmoCost,
                Some(10) => UpgradeKind::FlameDistance,
                _ => UpgradeKind::Other,
            };
            upgrades.push(Upgrade {
                kind,
                level: count_of(level, "_NowLevel"),
            });
        }
        exclusive_upgrade = custom
            .classes("_LimitBreakLevelInWeapon")
            .find(|level| level.int("_NowLevel").is_some_and(|now| now > 0))
            .map(|level| match level.int("_LimitBreakCustomCategory") {
                Some(0) => ExclusiveUpgrade::CriticalRate,
                Some(1) => ExclusiveUpgrade::Firepower,
                Some(2) => ExclusiveUpgrade::ShotgunSpread,
                Some(3) => ExclusiveUpgrade::Penetration,
                Some(4) => ExclusiveUpgrade::AmmoCapacity,
                Some(5) => ExclusiveUpgrade::RateOfFire,
                Some(6) => ExclusiveUpgrade::Durability,
                Some(7) => ExclusiveUpgrade::QuickReload,
                Some(8) => ExclusiveUpgrade::CombatSpeed,
                Some(9) => ExclusiveUpgrade::Unbreakable,
                Some(10) => ExclusiveUpgrade::BlastRange,
                _ => ExclusiveUpgrade::Other,
            });
    }
    upgrades.truncate(32);
    Some(Weapon {
        item: item_ref(item.int("_ItemId")?),
        ammo: i32_of(item, "_CurrentAmmoCount").unwrap_or(0),
        ammo_item: item.int("_CurrentAmmo").filter(|id| *id > 0),
        durability: i32_of(item, "_CurrentDurability").unwrap_or(0),
        broken: item
            .uint("_CurrentCondition")
            .is_some_and(|flags| flags & CONDITION_BROKEN != 0),
        tactical_ammo: i32_of(item, "_CurrentTacticalAmmoCount").filter(|count| *count > 0),
        upgrades,
        exclusive_upgrade,
        attachments: item
            .class("_CurrentWeaponPartsCustom")
            .map(|parts| {
                parts
                    .classes("_Datas")
                    .filter_map(|part| part.int("_ItemId"))
                    .filter(|id| *id > 0)
                    .map(item_ref)
                    .take(8)
                    .collect()
            })
            .unwrap_or_default(),
        stored_count: None,
        placement: Placement::default(),
    })
}

fn request(class: &Class) -> Option<Request> {
    let tasks: Vec<bool> = class
        .classes("_SubTaskSaves")
        .map(|task| {
            task.class("_Condition")
                .and_then(|condition| condition.bool("_Completed"))
                .unwrap_or(false)
        })
        .collect();
    let tasks_completed = tasks.iter().filter(|done| **done).count() as u32;
    Some(Request {
        id: u32_of(class, "_ID")?,
        completed: !tasks.is_empty() && tasks_completed as usize == tasks.len(),
        tasks: tasks.len() as u32,
        tasks_completed,
        found_target: class.bool("_HasFoundStrongEnemy").unwrap_or(false),
    })
}

fn gallery_stage(stage: u32, record: &Class) -> GalleryStage {
    GalleryStage {
        stage,
        unlocked: record.bool("_IsUnlock").unwrap_or(false),
        cleared: record.bool("_IsClearStage").unwrap_or(false),
        clear_rank: count_of(record, "_ClearRank"),
        reward_rank: count_of(record, "_RewardRank"),
        high_score: count_of(record, "_HighScore"),
        displayed_high_score: count_of(record, "_DispHighScore"),
        targets_hit: count_of(record, "_DefeatNum"),
        remaining_seconds: record
            .float("_RemainingTime")
            .filter(|seconds| seconds.is_finite())
            .unwrap_or(0.0),
        all_targets: record.bool("_IsMedalAllDefeat").unwrap_or(false),
    }
}
