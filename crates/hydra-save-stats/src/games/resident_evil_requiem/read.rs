//! Object tree to document. Every manager is looked up by the type name of
//! its save class (`app.GameClock.SaveData`), so a missing or reordered
//! manager only leaves its fields out.

use super::document::*;
use super::{labels, names};
use crate::formats::re_engine_mandarin::{self as mandarin, Class, Object, Value};

/// .NET ticks at the Unix epoch, and ticks per second.
const TICKS_AT_UNIX_EPOCH: i64 = 621_355_968_000_000_000;
const TICKS_PER_SECOND: i64 = 10_000_000;
/// 2000-01-01 and 2100-01-01: the window a real save time falls in.
const MIN_TIME: i64 = 946_684_800;
const MAX_TIME: i64 = 4_102_444_800;
/// `GameClock` counts microseconds.
const MICROS_PER_SECOND: u64 = 1_000_000;
/// The game's "none" value for every `app.*ID` enum.
const INVALID_ID: u32 = mandarin::name_hash_const("Invalid", true);
/// Caps on lists copied into the document (each below its schema bound).
const MAX_LIST: usize = 4096;
const MAX_SMALL_LIST: usize = 512;

/// The save class of a manager: the `_Data` of its wrapper object, or the
/// object itself.
pub fn manager<'a>(objects: &'a [Object], type_name: &str) -> Option<&'a Class> {
    let want = mandarin::name_hash(type_name);
    objects.iter().find_map(|object| {
        if object.class.hash == want {
            return Some(&object.class);
        }
        object.class.class("_Data").filter(|data| data.hash == want)
    })
}

/// `SaveFileDetail.Slot`, the slot number the game wrote into the file.
pub fn detail_slot(objects: &[Object]) -> Option<i64> {
    manager(objects, "via.storage.saveService.SaveFileDetail")?.int("Slot")
}

pub fn is_game_slot(objects: &[Object]) -> bool {
    manager(objects, "app.GameSaveSlotHeader").is_some()
}

pub fn is_system(objects: &[Object]) -> bool {
    manager(objects, "app.GameDataManager.SystemSavedata").is_some()
}

pub fn is_system_lmdf(objects: &[Object]) -> bool {
    manager(objects, "app.SystemSaveSlotHeader").is_some() && !is_system(objects)
}

fn lookup(table: &'static [(u32, &'static str)], hash: u32) -> Option<&'static str> {
    table
        .binary_search_by_key(&hash, |(h, _)| *h)
        .ok()
        .and_then(|index| table.get(index))
        .map(|(_, name)| *name)
}

fn id_ref(table: &'static [(u32, &'static str)], hash: u32) -> IdRef {
    let name = lookup(table, hash);
    IdRef {
        id: hash,
        name,
        label: name.and_then(label),
    }
}

/// English name of an internal item or character name.
fn label(name: &str) -> Option<&'static str> {
    let table = labels::LABELS;
    table
        .binary_search_by(|(key, _)| (*key).cmp(name))
        .ok()
        .and_then(|index| table.get(index))
        .map(|(_, label)| *label)
}

/// An item named by its internal name (`_ItemIDName`, UTF-16 hashed like
/// `_ItemIDHash`). `None` for the empty name the game writes for "none".
fn item_by_name(name: Option<&str>) -> Option<IdRef> {
    let name = name.filter(|n| !n.is_empty() && n.len() <= 64)?;
    opt_id(names::ITEM, Some(u64::from(utf16_hash(name))))
}

/// Every hash in an id array, named from `table`. Empty values are dropped.
fn id_list(
    class: &Class,
    name: &str,
    table: &'static [(u32, &'static str)],
    max: usize,
) -> Vec<IdRef> {
    class
        .array(name)
        .unwrap_or_default()
        .iter()
        .take(max)
        .filter_map(|value| opt_id(table, value.as_u64().or_else(|| hash_of(value.as_i64()))))
        .collect()
}

/// `None` for the game's empty values (0 and `Invalid`).
fn opt_id(table: &'static [(u32, &'static str)], hash: Option<u64>) -> Option<IdRef> {
    let hash = u32::try_from(hash?).ok()?;
    (hash != 0 && hash != INVALID_ID).then(|| id_ref(table, hash))
}

/// Hashes stored in signed fields (`_PlaceID`) are the same bits.
fn hash_of(value: Option<i64>) -> Option<u64> {
    value.map(|v| u64::from(v as u32))
}

fn uint_hash(class: &Class, name: &str) -> Option<u64> {
    class.uint(name).or_else(|| hash_of(class.int(name)))
}

fn count<T: IntoIterator>(items: T) -> u32 {
    u32::try_from(items.into_iter().count()).unwrap_or(u32::MAX)
}

fn len(class: &Class, name: &str) -> u32 {
    count(class.array(name).unwrap_or_default())
}

fn clamp_i32(value: Option<i64>) -> Option<i32> {
    value.and_then(|v| i32::try_from(v).ok())
}

fn clamp_u32(value: Option<u64>) -> Option<u32> {
    value.and_then(|v| u32::try_from(v).ok())
}

fn ticks_to_unix(ticks: i64) -> Option<i64> {
    let seconds = ticks.checked_sub(TICKS_AT_UNIX_EPOCH)? / TICKS_PER_SECOND;
    (MIN_TIME..=MAX_TIME).contains(&seconds).then_some(seconds)
}

fn micros_to_seconds(value: Option<u64>) -> Option<u32> {
    clamp_u32(value.map(|v| v / MICROS_PER_SECOND))
}

/// murmur3 of the UTF-16LE form, how `app.*ID` values hash their names.
fn utf16_hash(name: &str) -> u32 {
    let bytes: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    mandarin::murmur3_32(&bytes, mandarin::SIGNATURE_SEED)
}

/// Internal names copied into the document must look like enum names.
fn clean_name(text: Option<&str>) -> Option<String> {
    let text = text?;
    let valid = !text.is_empty()
        && text.len() <= 64
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    valid.then(|| text.to_owned())
}

pub fn difficulty_level(id: Option<IdRef>) -> Option<Difficulty> {
    match id?.name? {
        "ID0010" => Some(Difficulty::Casual),
        "ID0020" => Some(Difficulty::StandardModern),
        "ID0030" => Some(Difficulty::StandardClassic),
        "ID0040" => Some(Difficulty::Insanity),
        _ => None,
    }
}

fn board(name: Option<&str>) -> Board {
    match name {
        Some("None") => Board::None,
        Some("Common") => Board::Common,
        Some("User00") => Board::User00,
        Some("User01") => Board::User01,
        Some("User02") => Board::User02,
        Some("User03") => Board::User03,
        _ => Board::Other,
    }
}

fn board_of_hash(hash: Option<u64>) -> Board {
    let Some(hash) = clamp_u32(hash) else {
        return Board::Other;
    };
    ["None", "Common", "User00", "User01", "User02", "User03"]
        .into_iter()
        .find(|name| utf16_hash(name) == hash)
        .map_or(Board::Other, |name| board(Some(name)))
}

fn header(objects: &[Object], type_name: &str) -> SaveHeader {
    let Some(class) = manager(objects, type_name) else {
        return SaveHeader::default();
    };
    SaveHeader {
        saved_at: class.int("_LastUpdatedTimeTicks").and_then(ticks_to_unix),
        serial_number: clamp_u32(class.uint("_SerialNumber")),
        application_version: clamp_u32(class.uint("_ApplicationVersion")),
    }
}

fn timers(objects: &[Object], type_name: &str) -> Vec<(String, Option<u64>)> {
    manager(objects, type_name)
        .map(|clock| {
            clock
                .classes("_Backups")
                .take(64)
                .filter_map(|timer| {
                    Some((
                        timer.string("_TimerTypeName")?.to_owned(),
                        timer.uint("_TimeCount"),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn item_stack(class: &Class) -> Option<ItemStack> {
    Some(ItemStack {
        item: opt_id(names::ITEM, uint_hash(class, "_ItemIDHash"))?,
        stock: clamp_i32(class.int("_Stock")).unwrap_or(0).max(0),
    })
}

// ---------------------------------------------------------------- profile --

pub fn profile(objects: &[Object], file: &str) -> Profile {
    let mut profile = Profile {
        file: file.to_owned(),
        header: header(objects, "app.SystemSaveSlotHeader"),
        ..Profile::default()
    };

    if let Some(data) = manager(objects, "app.GameDataManager.SystemSavedata") {
        profile.total_clear_count = clamp_i32(data.int("TotalClearCount"));
        profile.new_game_count = clamp_i32(data.int("NewGameCount"));
        profile.best_times = data
            .classes("BestTimeBackup")
            .take(4)
            .filter_map(|best| {
                let seconds = u32::try_from(best.int("Time")?).ok().filter(|s| *s > 0)?;
                let difficulty = opt_id(names::DIFFICULTY, uint_hash(best, "IDHash"))?;
                Some(BestTime {
                    difficulty,
                    difficulty_level: difficulty_level(Some(difficulty)),
                    seconds,
                })
            })
            .collect();
    }

    if let Some(data) = manager(objects, "app.AchievementManager.SystemSavedata") {
        profile.clear_points = data.uint("ClearPoint");
        profile.selection_branch_bits = data.uint("SelectionBranchBit");
        let progress: Vec<(u64, u64)> = data
            .classes("AchievementProgressData")
            .take(MAX_SMALL_LIST)
            .filter_map(|p| Some((p.uint("BonusIDHash")?, p.uint("ProgressCount")?)))
            .collect();
        let steps: Vec<(u64, u32)> = data
            .classes("LinkIDTableSavedata")
            .take(MAX_SMALL_LIST)
            .filter_map(|l| Some((l.uint("BonusIDHash")?, len(l, "CompletedIndexes"))))
            .collect();
        profile.challenges = data
            .classes("AchievementSystemData")
            .take(64)
            .filter_map(|entry| {
                let hash = entry.uint("BonusIDHash")?;
                Some(Challenge {
                    id: opt_id(names::BONUS, Some(hash))?,
                    completed: entry.bool("Completed").unwrap_or(false),
                    reward_received: entry.bool("ReceivedClearPoint").unwrap_or(false),
                    hidden: entry.bool("IsHide").unwrap_or(false),
                    progress: progress
                        .iter()
                        .find(|(h, _)| *h == hash)
                        .and_then(|(_, p)| u32::try_from(*p).ok()),
                    steps_completed: steps.iter().find(|(h, _)| *h == hash).map(|(_, s)| *s),
                })
            })
            .collect();
        profile.challenges_completed = count(profile.challenges.iter().filter(|c| c.completed));
    }

    if let Some(bonus) = manager(objects, "app.BonusManager.SaveData") {
        read_bonus(bonus, &mut profile);
    }
    profile.ex_shop = manager(objects, "app.EXShopManager.Savedata").map(ex_shop);

    if let Some(files) = manager(objects, "app.FileManager.SystemSaveData") {
        profile.collected_files = files
            .classes("_InventoryData")
            .take(16)
            .map(|inventory| CollectedFiles {
                user: board(inventory.string("_UserName")),
                files: inventory
                    .classes("_Backups")
                    .take(MAX_SMALL_LIST)
                    .filter_map(|f| opt_id(names::FILE, f.uint("_FileIDHash")))
                    .collect(),
            })
            .collect();
        profile.opened_file_sections = len(files, "_OpenedSectionFileIDHashes");
    }

    profile.system_elapsed_seconds = timers(objects, "app.GameClock.SystemSaveData")
        .into_iter()
        .find(|(name, _)| name == "SystemElapsedTime")
        .and_then(|(_, micros)| micros)
        .map(|micros| micros / MICROS_PER_SECOND);

    if let Some(gimmicks) = manager(objects, "app.GimmickManager.SystemSaveData") {
        profile.mr_raccoons = places(
            gimmicks,
            "_GmFragileSymbolSaveDatas",
            names::FRAGILE_SYMBOL_PLACE,
            26,
        );
        profile.mr_raccoons_destroyed = count(profile.mr_raccoons.iter().filter(|s| s.done));
    }

    if let Some(carry) = manager(objects, "app.ItemCarryOverManager.SystemSaveData") {
        profile.carry_over = carry
            .classes("_InventoryData")
            .take(16)
            .map(|inventory| CarryOverBoard {
                board: clean_name(inventory.string("_BoardType")),
                user: board_of_hash(inventory.uint("_UserHash")),
                level: clamp_i32(inventory.int("_Level")).unwrap_or(-1).max(-1),
                money: clamp_i32(inventory.int("_Moneys")).unwrap_or(-1).max(-1),
                items: carried_items(inventory),
            })
            .collect();
        profile.carry_over_shop_items = carry
            .class("_ShopData")
            .map_or(0, |shop| len(shop, "_Items"));
    }

    if let Some(analysis) = manager(objects, "app.AnalysisLogManagerApp.SystemSavedata") {
        // A nullable i32: a "has value" byte, then the value at offset 4.
        profile.ending_branch = analysis.bytes("_EndingBranch").and_then(|raw| {
            (raw.first() == Some(&1))
                .then(|| crate::bytes::i32_le(raw, 4))
                .flatten()
        });
        profile.wesker_flag = analysis.int("_WeskerFlag");
    }

    if let Some(extra) = manager(objects, "app.ExtraContentsManager.SystemSaveData") {
        profile.extra_content = extra
            .classes("_ActivatedContentElementIDs")
            .take(64)
            .filter_map(|element| {
                let name = element.string("_Name")?;
                opt_id(names::EXTRA_CONTENT, Some(u64::from(utf16_hash(name))))
            })
            .collect();
    }

    if let Some(tips) = manager(objects, "app.TipsManager.SystemSaveObject") {
        profile.tips_opened = len(tips, "OpenedCommonIDArray");
        profile.game_over_tips_opened = len(tips, "OpenedGameoverIDArray");
    }
    profile
}

/// Carried items: plain stacks, and stacks inside a storage item.
fn carried_items(inventory: &Class) -> Vec<ItemStack> {
    let mut items = Vec::new();
    for item in inventory.classes("_Items").take(MAX_SMALL_LIST) {
        if let Some(stack) = item_stack(item) {
            items.push(stack);
        }
        for inner in item.classes("_ContainItems").take(MAX_SMALL_LIST) {
            if items.len() < 1024
                && let Some(stack) = item_stack(inner)
            {
                items.push(stack);
            }
        }
    }
    items.truncate(1024);
    items
}

fn places(
    class: &Class,
    name: &str,
    table: &'static [(u32, &'static str)],
    max: usize,
) -> Vec<PlaceState> {
    class
        .classes(name)
        .take(max)
        .filter_map(|place| {
            Some(PlaceState {
                place: opt_id(table, hash_of(place.int("_PlaceID")))?,
                done: place.bool("_IsAchievement").unwrap_or(false),
            })
        })
        .collect()
}

fn purchasables(class: &Class, name: &str, max: usize) -> Vec<Purchasable> {
    class
        .classes(name)
        .take(max)
        .filter_map(|entry| {
            Some(Purchasable {
                id: opt_id(names::BONUS, entry.uint("BonusIDHash"))?,
                purchase_unlocked: entry.bool("PurchaseUnlocked").unwrap_or(false),
                purchased: entry.bool("Purchased").unwrap_or(false),
            })
        })
        .collect()
}

fn read_bonus(bonus: &Class, profile: &mut Profile) {
    profile.bonus_contents = bonus
        .classes("BonusContentsSavedata")
        .take(64)
        .filter_map(|entry| {
            Some(BonusContent {
                id: opt_id(names::BONUS_CONTENTS, entry.uint("ContentsIDHash"))?,
                completed: entry.bool("Completed").unwrap_or(false),
                unlocked: entry.bool("Unlocked").unwrap_or(false),
            })
        })
        .collect();
    profile.artworks = purchasables(bonus, "ArtworksSavedata", 128);
    profile.figures = purchasables(bonus, "FigureSavedata", 64);
    profile.special_options = bonus
        .classes("SpecialConfigSavedata")
        .take(64)
        .filter_map(|config| {
            Some(SpecialOption {
                option: opt_id(names::SPECIAL_CONFIG, config.uint("ConfigIDHash"))?,
                selected: opt_id(names::BONUS, config.uint("SelectedIDHash")),
                choices: config
                    .classes("ItemSavedataArray")
                    .take(64)
                    .filter_map(|choice| {
                        Some(OptionChoice {
                            id: opt_id(names::BONUS, choice.uint("BonusIDHash"))?,
                            unlocked: choice.bool("Unlocked").unwrap_or(false),
                        })
                    })
                    .collect(),
            })
        })
        .collect();
}

fn ex_shop(shop: &Class) -> ExShop {
    let items: Vec<ExShopItem> = shop
        .classes("ItemData")
        .take(MAX_SMALL_LIST)
        .filter_map(|item| {
            Some(ExShopItem {
                id: opt_id(names::BONUS, item.uint("BonusIDHash"))?,
                purchase_unlocked: item.bool("PurchaseUnlocked").unwrap_or(false),
                acquisition_unlocked: item.bool("AcquisitionUnlocked").unwrap_or(false),
                received: item.bool("Received").unwrap_or(false),
            })
        })
        .collect();
    ExShop {
        items_received: count(items.iter().filter(|i| i.received)),
        items,
        unlock_progress: shop
            .classes("OccurrenceProgressSavedata")
            .take(256)
            .filter_map(|entry| {
                Some(UnlockProgress {
                    id: opt_id(names::BONUS, entry.uint("BonusIDHash"))?,
                    progress: clamp_u32(entry.uint("ProgressCount")).unwrap_or(0),
                    completed: entry.bool("Completed").unwrap_or(false),
                })
            })
            .collect(),
    }
}

// ---------------------------------------------------------- extra profile --

/// Field hashes whose names are not in any public dump (found on the corpus).
const SUB_GAME_STAGES: u32 = 0x8393_10af;
const SUB_GAME_CONFIG: u32 = 0x9aa6_9b2a;

pub fn lmdf_profile(objects: &[Object], file: &str) -> LmdfProfile {
    let mut extra = LmdfProfile {
        file: file.to_owned(),
        header: header(objects, "app.SystemSaveSlotHeader"),
        ..LmdfProfile::default()
    };
    if let Some(bonus) = manager(objects, "app.BonusManager.SaveData") {
        extra.artworks = purchasables(bonus, "ArtworksSavedata", 128);
    }
    extra.ex_shop = manager(objects, "app.EXShopManager.Savedata").map(ex_shop);
    extra.sub_game = manager(objects, "app.SubGame1Manager.SystemSaveData").map(|game| SubGame {
        first_time_title: game.bool("_isFirstTimeTitle"),
        stages: game
            .field(SUB_GAME_STAGES)
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_class)
            .take(64)
            .map(|stage| SubGameStage {
                config: stage
                    .field(SUB_GAME_CONFIG)
                    .and_then(Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(0),
                scores: stage
                    .classes("ScoreData")
                    .take(8)
                    .zip(1..)
                    .map(|(score, rank)| SubGameScore {
                        rank,
                        kill_score: finite(score.float("KillScore")),
                        time_bonus_score: finite(score.float("TimeBonusScore")),
                        best_total_time: score.uint("BestTotalTime").unwrap_or(0),
                    })
                    .collect(),
            })
            .collect(),
    });
    extra
}

fn finite(value: Option<f64>) -> f64 {
    value
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
        .clamp(0.0, 1.0e9)
}

// ------------------------------------------------------------------- slot --

pub fn slot(objects: &[Object], file: &str, number: i32, auto_save: bool) -> Slot {
    let mut slot = Slot {
        file: file.to_owned(),
        slot: number,
        auto_save,
        header: header(objects, "app.GameSaveSlotHeader"),
        ..Slot::default()
    };

    if let Some(head) = manager(objects, "app.GameSaveSlotHeader") {
        slot.save_count = clamp_u32(head.uint("_SaveCount"));
        slot.difficulty = opt_id(names::DIFFICULTY, uint_hash(head, "_DifficultyHash"));
        slot.character = opt_id(
            names::CHARACTER,
            uint_hash(head, "_ControlCharacterKindIdHash"),
        );
        slot.objective = opt_id(names::OBJECTIVE, uint_hash(head, "_ObjectiveIDHash"));
        slot.objective_count = clamp_u32(head.uint("_ObjectiveCount"));
        slot.place = opt_id(names::SAVE_PLACE, uint_hash(head, "_PlaceIDHash"));
        slot.thumbnail = opt_id(names::THUMBNAIL, uint_hash(head, "_ThumbnailIDHash"));
        slot.main_region = clamp_u32(head.uint("_MainRegionHash"));
        slot.new_game_plus = head.bool("_IsNewGamePlus").unwrap_or(false);
        slot.ready_for_new_game_plus = head.bool("_IsReadyNewGamePlus").unwrap_or(false);
    }
    if slot.difficulty.is_none() {
        slot.difficulty = manager(objects, "app.GameDifficultyManager.GameSavedata")
            .and_then(|d| opt_id(names::DIFFICULTY, uint_hash(d, "DifficultyIDNameHash")));
    }
    slot.difficulty_level = difficulty_level(slot.difficulty);
    if slot.character.is_none() {
        slot.character = manager(objects, "app.CharacterManager.SlotSaveObject")
            .and_then(|c| opt_id(names::CHARACTER, uint_hash(c, "_ActivePlayerKindID")));
    }
    slot.clear_count = manager(objects, "app.GameDataManager.GameSavedata")
        .and_then(|d| clamp_i32(d.int("ClearCount")));
    slot.manual_save_count = manager(objects, "app.SaveServiceManagerBehaviorApp.Savedata")
        .and_then(|s| clamp_i32(s.int("_ManualSaveCount")));

    slot.play_time = play_time(objects);
    slot.progress = progress(objects);
    slot.analytics = manager(objects, "app.AnalysisLogManagerApp.GameSavedata").map(analytics);
    read_players(objects, &mut slot);
    slot.inventory = manager(objects, "app.InventoryManager.SaveData")
        .map(inventory)
        .unwrap_or_default();
    slot.items = manager(objects, "app.ItemManager.SaveData").map(|items| ItemRecords {
        picked_up: id_list(items, "_PickedupItemHashes", names::ITEM, 1024),
        acquired: id_list(items, "_AcquiredItemHashes", names::ITEM, 1024),
        force_used: id_list(items, "_ForceUsedItemHashes", names::ITEM, 1024),
        craft_recipes_unlocked: id_list(
            items,
            "_UnlockedCraftRecipeIDHashes",
            names::CRAFT_RECIPE,
            128,
        ),
        craft_recipes_new: id_list(items, "_NewCraftRecipeIDHashes", names::CRAFT_RECIPE, 128),
        craft_sections_opened: id_list(
            items,
            "_OpenedCraftRecipeSectionIDHashes",
            names::CRAFT_SECTION,
            128,
        ),
        world_items: len(items, "_ItemBackups"),
    });
    slot.shop = manager(objects, "app.ShopManager.SaveData").map(|shop| {
        let bought: Vec<i64> = shop
            .classes("_ItemBackups")
            .take(MAX_LIST)
            .filter_map(|item| item.int("_PurchaseCount"))
            .filter(|n| *n > 0)
            .collect();
        ShopTotals {
            shops: len(shop, "_ShopBackups"),
            entries_bought: count(&bought),
            purchases: u32::try_from(bought.iter().sum::<i64>()).unwrap_or(u32::MAX),
        }
    });
    if let Some(objectives) = manager(objects, "app.ObjectiveManager.SlotSaveObject") {
        slot.objectives = objectives
            .classes("_ObjectiveDataList")
            .take(MAX_SMALL_LIST)
            .filter_map(|o| {
                Some(Objective {
                    id: opt_id(names::OBJECTIVE, uint_hash(o, "_IDHash"))?,
                    achieved: o.bool("_IsAchieve").unwrap_or(false),
                    count: clamp_i32(o.int("_Count")).unwrap_or(0).max(0),
                })
            })
            .collect();
    }
    if let Some(quests) = manager(objects, "app.QuestManager.SaveData") {
        slot.quests = quests
            .classes("_QuestBackup")
            .take(256)
            .filter_map(|q| {
                Some(Quest {
                    id: clean_name(q.string("_QuestID"))?,
                    is_new: q.bool("_IsNewArrival").unwrap_or(false),
                })
            })
            .collect();
    }
    slot.map = manager(objects, "app.GuiManager.SlotSaveObjectV00")
        .map(map_states)
        .unwrap_or_default();
    slot.conversations = manager(objects, "app.ConversationManager.SlotSaveData").map(|c| {
        let all: Vec<&Class> = c.classes("_Backups").take(MAX_LIST).collect();
        Conversations {
            known: count(&all),
            started: count(all.iter().filter(|b| b.bool("_IsStarted") == Some(true))),
            finished: count(all.iter().filter(|b| b.bool("_IsFinished") == Some(true))),
        }
    });
    if let Some(gimmicks) = manager(objects, "app.GimmickManager.GameSaveData") {
        slot.safes = places(gimmicks, "_GmSafeSaveDatas", names::SAFE_PLACE, 8);
        slot.containers = places(gimmicks, "_GmContainerSaveDatas", names::CONTAINER_PLACE, 8);
    }
    if let Some(rank) = manager(objects, "app.RankManager.SlotSaveObject") {
        slot.ranks = rank
            .classes("_RankProfileSaves")
            .take(8)
            .filter_map(|profile| {
                let rank_type = profile.int("_RankType")?;
                Some(RankPoints {
                    rank_type,
                    character: rank_character(rank_type),
                    points: clamp_i32(profile.int("_RankPoints"))?.max(0),
                })
            })
            .collect();
    }
    if let Some(tips) = manager(objects, "app.TipsManager.SlotSaveObject") {
        slot.tips_opened = tips.class("_CommonTipsData").map_or(0, |common| {
            count(
                common
                    .classes("_TipsDataArray")
                    .filter(|t| t.bool("_IsPushed") == Some(true)),
            )
        });
    }
    slot.tutorials_seen = manager(objects, "app.TutorialManager.SlotSaveObject")
        .map_or(0, |t| len(t, "_ProgressDataUnits"));
    slot.investigations =
        manager(objects, "app.DetailSearchManager.SaveData").map_or(0, |d| len(d, "_Backups"));
    slot.movies_played = manager(objects, "app.MovieMediator.SlotSaveData")
        .map_or(0, |m| len(m, "_PlayedMovieIDArray"));
    slot
}

/// `RankManager.RankType` is the player character in `cp_A000` order.
fn rank_character(rank_type: i64) -> Option<IdRef> {
    let name = match rank_type {
        0 => "cp_A000",
        1 => "cp_A100",
        2 => "cp_A200",
        _ => return None,
    };
    Some(id_ref(names::CHARACTER, utf16_hash(name)))
}

fn play_time(objects: &[Object]) -> PlayTime {
    let mut time = PlayTime::default();
    for (name, micros) in timers(objects, "app.GameClock.SaveData") {
        let seconds = micros_to_seconds(micros);
        match name.as_str() {
            "GameElapsedTime" => time.game = seconds,
            "GameSystemElapsedTime" => time.game_system = seconds,
            "LoadSpending" => time.loading = seconds,
            "SystemMenuSpending" => time.system_menu = seconds,
            "PauseSpending" => time.pause = seconds,
            "EventSpending" => time.event = seconds,
            "MovieSpending" => time.movie = seconds,
            "SaveLoadSpending" => time.save_load = seconds,
            "PhotoModeSpending" => time.photo_mode = seconds,
            "RichTutorialSpending" => time.tutorial = seconds,
            _ => {}
        }
    }
    time
}

fn progress(objects: &[Object]) -> Progress {
    let mut progress = Progress {
        level_progress: manager(objects, "app.AnalysisLogManagerApp.GameSavedata")
            .and_then(|a| opt_id(names::LEVEL_PROGRESS, uint_hash(a, "_LevelProgressIDHash"))),
        event: manager(objects, "app.AnalysisLogManagerApp.GameSavedata")
            .and_then(|a| clean_name(a.string("_EventIDName"))),
        stage: manager(objects, "app.EnvStageManager.SlotSaveObject")
            .and_then(|e| clean_name(e.string("_CurrentStageName"))),
        scenario_time: manager(objects, "app.ScenarioTimeManager.SlotSaveObject")
            .and_then(|s| clamp_u32(uint_hash(s, "_CurrentKindHash"))),
        file_section: manager(objects, "app.FileManager.SaveData").and_then(|f| {
            opt_id(
                names::FILE_SECTION,
                uint_hash(f, "_CurrentSectionGroupingIDHash"),
            )
        }),
        timeline_events_ended: manager(objects, "app.EventSaveManager.SaveData")
            .map_or(0, |e| len(e, "_EndTimelineEventArray")),
        ..Progress::default()
    };
    if let Some(flow) = manager(objects, "app.MainGameFlowManager.SlotSaveObject") {
        progress.main_game = clamp_u32(uint_hash(flow, "_MainGameNameHash"));
        progress.ending_branch_index = clamp_u32(flow.uint("_BranchIndexForEnding"));
        progress.one_side_mode = flow.bool("_IsOneSideLMode");
    }
    if let Some(level) = manager(objects, "app.LevelFlowManager.SlotSaveObject") {
        let units: Vec<&Class> = level.classes("_FlowUnits").take(65_536).collect();
        progress.flow_units = count(&units);
        progress.flow_units_started = count(
            units
                .iter()
                .filter(|u| u.int("_ProgressiveNumber").unwrap_or(0) > 0),
        );
    }
    progress
}

fn key_ids(record: &Class) -> (Option<IdRef>, Option<&Class>) {
    let key = record.class("_Key");
    (
        key.and_then(|k| opt_id(names::CHARACTER, uint_hash(k, "_PlayerIDHash"))),
        key,
    )
}

fn analytics(log: &Class) -> Analytics {
    let mut analytics = Analytics {
        level_progress: opt_id(
            names::LEVEL_PROGRESS,
            uint_hash(log, "_LevelProgressIDHash"),
        ),
        ..Analytics::default()
    };
    let Some(info) = log.class("_ReInfoData") else {
        return analytics;
    };
    analytics.battles = info
        .classes("_BattleData")
        .take(MAX_LIST)
        .map(|record| {
            let (player, key) = key_ids(record);
            BattleRecord {
                player,
                enemy: key.and_then(|k| opt_id(names::CHARACTER, uint_hash(k, "_EnemyIDHash"))),
                weapon: key.and_then(|k| opt_id(names::WEAPON, uint_hash(k, "_WeaponIDHash"))),
                attacks: clamp_i32(record.int("_AttackCount")).unwrap_or(0).max(0),
                defeats: clamp_i32(record.int("_DefeatCount")).unwrap_or(0).max(0),
            }
        })
        .collect();
    analytics.game_overs = info
        .classes("_GameOverData")
        .take(MAX_LIST)
        .map(|record| {
            let (player, key) = key_ids(record);
            GameOverRecord {
                player,
                enemy: key.and_then(|k| opt_id(names::CHARACTER, uint_hash(k, "_EnemyIDHash"))),
                cause: key
                    .and_then(|k| clamp_u32(uint_hash(k, "_CauseOfDeathHash")))
                    .unwrap_or(0),
                count: clamp_i32(record.int("_GameOverCount")).unwrap_or(0).max(0),
            }
        })
        .collect();
    analytics.deaths = sum(analytics.game_overs.iter().map(|g| g.count));
    analytics.crafts = info
        .classes("_CraftData")
        .take(MAX_LIST)
        .map(|record| {
            let (player, key) = key_ids(record);
            CraftRecord {
                player,
                item: key.and_then(|k| opt_id(names::ITEM, uint_hash(k, "_ItemIDHash"))),
                count: clamp_i32(record.int("_CraftCount")).unwrap_or(0).max(0),
            }
        })
        .collect();
    analytics.items_crafted = sum(analytics.crafts.iter().map(|c| c.count));
    analytics.enemy_counts = info.class("_EnemyCountData").map(|e| {
        let get = |name: &str| clamp_i32(e.int(name)).unwrap_or(0).max(0);
        EnemyCounts {
            double: get("_DoubleCount"),
            switch: get("_SwitchCount"),
            singer: get("_SingerCount"),
            fat: get("_FatCount"),
            irritation: get("_IrritationCount"),
            tyrant: get("_TyrantCount"),
        }
    });
    analytics.item_counts = info.class("_ItemCountData").map(|i| {
        let get = |name: &str| clamp_i32(i.int(name)).unwrap_or(0).max(0);
        ItemCounts {
            save_ink_used: get("_SaveInkCount"),
            credits_spent: get("_UseCredit"),
            credits_earned: get("_GetCredit"),
            blood_collected: get("_BloodCollectCount"),
        }
    });
    analytics
}

fn sum(values: impl Iterator<Item = i32>) -> u32 {
    let total: i64 = values.map(i64::from).sum();
    u32::try_from(total).unwrap_or(u32::MAX)
}

/// Player characters are the backups that carry `PlayerCommonData`.
fn read_players(objects: &[Object], slot: &mut Slot) {
    let Some(characters) = manager(objects, "app.CharacterManager.SlotSaveObject") else {
        return;
    };
    for backup in characters.classes("_CharacterSaves").take(MAX_LIST) {
        let parts: Vec<&Class> = backup.classes("_StructureDatas").take(256).collect();
        let part = |name: &str| parts.iter().copied().find(|p| p.is(name));
        let Some(common) = part("app.structure.PlayerCommonData") else {
            continue;
        };
        let hp = part("app.structure.CharacterHitPointData");
        let ability = part("app.structure.PlayerAbilityStructureData");
        let weapons: Vec<WeaponStats> = common
            .classes("_WeaponDataList")
            .take(256)
            .map(|w| WeaponStats {
                weapon: opt_id(names::WEAPON, uint_hash(w, "_WeaponIDHash")),
                equipped: clamp_i32(w.int("_EquipCount")).unwrap_or(0).max(0),
                shots: clamp_i32(w.int("_ShotCount")).unwrap_or(0).max(0),
                kills: clamp_i32(w.int("_KilledCount")).unwrap_or(0).max(0),
            })
            .collect();
        slot.kills = slot
            .kills
            .saturating_add(sum(weapons.iter().map(|w| w.kills)));
        slot.shots_fired = slot
            .shots_fired
            .saturating_add(sum(weapons.iter().map(|w| w.shots)));
        if slot.players.len() < 16 {
            slot.players.push(PlayerState {
                model: part("app.structure.CharacterMontageBackupData")
                    .and_then(|m| m.class("_BackupData"))
                    .and_then(|b| b.int("_ModelID")),
                hp: hp.and_then(|h| clamp_i32(h.int("_CurrentHP"))),
                max_hp: hp.and_then(|h| clamp_i32(h.int("_CurrentMaxHP"))),
                hp_level: hp.and_then(|h| clamp_i32(h.int("_CurrentHPLevel"))),
                weapons,
                ammo_used: ability.and_then(|a| clamp_u32(a.uint("_ConsumptionAmmoCount"))),
                permanent_abilities: ability.map_or(0, |a| len(a, "_PermanentActiveAbility")),
            });
        }
    }
}

fn inventory(manager: &Class) -> Vec<InventoryBoard> {
    manager
        .classes("_InventoryData")
        .take(32)
        .map(inventory_board)
        .collect()
}

/// Where a panel entry's `_Position` goes in the document.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Placing {
    /// A hand board: a grid cell.
    Grid,
    /// An item box: a list slot.
    List,
    /// `_InternalPanelItems`: neither.
    Internal,
}

/// Most parts one weapon takes: one per socket, `SocketA` to `SocketZ`.
const MAX_ATTACHMENTS: usize = 26;

fn inventory_board(data: &Class) -> InventoryBoard {
    let user = board(data.string("_UserName"));
    let owner = match user {
        Board::User00 => Some(Owner::Grace),
        Board::User01 => Some(Owner::Leon),
        _ => None,
    };
    let board_name = clean_name(data.string("_BoardTypeName"));
    let hand = board_name.as_deref() == Some("Hand");
    let unlock_level = clamp_i32(data.int("_UnlockLevel")).unwrap_or(0).max(0);
    let placing = if hand { Placing::Grid } else { Placing::List };

    let panels: Vec<&Class> = data.classes("_PanelItems").take(MAX_SMALL_LIST).collect();
    let dynamic = |panel: &Class| panel.bool("_IsDynamicInternalPanel").unwrap_or(false);
    let mut items: Vec<InventoryItem> = panels
        .iter()
        .enumerate()
        .filter(|(_, panel)| !dynamic(panel))
        .filter_map(|(index, panel)| panel_item(index, panel, placing))
        .collect();

    // Fit each attachment record's part under its weapon. A part entry used
    // here is not listed again.
    let mut fitted = vec![false; panels.len()];
    for record in data.classes("_PanelAttachments").take(MAX_SMALL_LIST) {
        let Some(target) = record
            .int("_AttachTargetItemIndex")
            .and_then(|i| u32::try_from(i).ok())
        else {
            continue;
        };
        let Ok(at) = items.binary_search_by_key(&target, |item| item.index) else {
            continue;
        };
        let Some(socket) = clean_name(record.string("_AttachTargetSocketName")) else {
            continue;
        };
        let part_index = record
            .int("_ItemIndex")
            .and_then(|i| usize::try_from(i).ok());
        let part = part_index
            .and_then(|i| panels.get(i).copied())
            .filter(|panel| dynamic(panel));
        let Some(item) = part
            .and_then(|panel| opt_id(names::ITEM, uint_hash(panel, "_ItemIDHash")))
            .or_else(|| item_by_name(record.string("_ItemIDName")))
        else {
            continue;
        };
        let Some(weapon) = items.get_mut(at) else {
            continue;
        };
        if weapon.attachments.len() >= MAX_ATTACHMENTS {
            continue;
        }
        if part.is_some()
            && let Some(flag) = part_index.and_then(|i| fitted.get_mut(i))
        {
            *flag = true;
        }
        weapon.attachments.push(Attachment {
            socket,
            level: clamp_i32(record.int("_Level")).unwrap_or(0),
            item,
            index: part.and(part_index).and_then(|i| u32::try_from(i).ok()),
            position: part.and_then(position),
            store_order: part.and_then(|panel| clamp_i32(panel.int("_StoreOrder"))),
        });
    }

    let unlinked_parts = panels
        .iter()
        .enumerate()
        .filter(|(index, panel)| dynamic(panel) && !fitted.get(*index).copied().unwrap_or(true))
        .filter_map(|(index, panel)| {
            Some(Part {
                index: u32::try_from(index).ok()?,
                item: opt_id(names::ITEM, uint_hash(panel, "_ItemIDHash"))?,
                stock: clamp_i32(panel.int("_Stock")).unwrap_or(0).max(0),
                store_order: clamp_i32(panel.int("_StoreOrder")).unwrap_or(0),
                position: position(panel)?,
            })
        })
        .collect();
    let internal_items = data
        .classes("_InternalPanelItems")
        .take(16)
        .enumerate()
        .filter_map(|(index, panel)| panel_item(index, panel, Placing::Internal))
        .collect();
    items.truncate(MAX_SMALL_LIST);

    InventoryBoard {
        user,
        owner,
        case_grid: if hand {
            case_grid(owner, unlock_level)
        } else {
            None
        },
        board: board_name,
        unlock_level,
        money: clamp_i32(data.int("_Moneys")).unwrap_or(0).max(0),
        items,
        internal_items,
        unlinked_parts,
        archive: data
            .classes("_ArchiveItems")
            .take(MAX_SMALL_LIST)
            .filter_map(item_stack)
            .collect(),
        equipped: data
            .classes("_Equips")
            .take(8)
            .filter_map(|equip| {
                let slot = match equip.string("_SlotName")? {
                    "Primary" => EquipSlot::Primary,
                    "Secondary" => EquipSlot::Secondary,
                    _ => return None,
                };
                Some(Equipped {
                    slot,
                    index: u32::try_from(equip.int("_ItemIndex")?).ok()?,
                    item: item_by_name(equip.string("_ItemIDName"))?,
                })
            })
            .collect(),
        shortcuts: data
            .classes("_Shortcuts")
            .take(16)
            .filter_map(|shortcut| {
                let slot = match shortcut.string("_SlotName")? {
                    "Equip_Up" => ShortcutSlot::Up,
                    "Equip_Up2" => ShortcutSlot::Up2,
                    "Equip_Down" => ShortcutSlot::Down,
                    "Equip_Down2" => ShortcutSlot::Down2,
                    "Equip_Left" => ShortcutSlot::Left,
                    "Equip_Left2" => ShortcutSlot::Left2,
                    "Equip_Right" => ShortcutSlot::Right,
                    "Equip_Right2" => ShortcutSlot::Right2,
                    _ => return None,
                };
                Some(Shortcut {
                    slot,
                    index: u32::try_from(shortcut.int("_ItemIndex")?).ok()?,
                    item: item_by_name(shortcut.string("_ItemIDName"))?,
                })
            })
            .collect(),
    }
}

/// The grid of a hand board, from public facts only: Grace has 8 slots plus
/// 2 per hip pouch (four pouches); Leon's upgraded case is 13 by 8. Leon's
/// starting size is not reliably published.
fn case_grid(owner: Option<Owner>, unlock_level: i32) -> Option<CaseGrid> {
    match (owner?, unlock_level) {
        (Owner::Grace, 0..=4) => Some(CaseGrid {
            cells: 8 + 2 * u32::try_from(unlock_level).ok()?,
            columns: None,
            rows: None,
        }),
        (Owner::Leon, 1) => Some(CaseGrid {
            cells: 13 * 8,
            columns: Some(13),
            rows: Some(8),
        }),
        _ => None,
    }
}

fn panel_item(index: usize, panel: &Class, placing: Placing) -> Option<InventoryItem> {
    let place = position(panel);
    Some(InventoryItem {
        index: u32::try_from(index).ok()?,
        item: opt_id(names::ITEM, uint_hash(panel, "_ItemIDHash"))?,
        stock: clamp_i32(panel.int("_Stock")).unwrap_or(0).max(0),
        store_order: clamp_i32(panel.int("_StoreOrder")).unwrap_or(0),
        in_case: placing == Placing::Grid,
        position: place.filter(|_| placing == Placing::Grid),
        list_slot: place
            .filter(|_| placing == Placing::List)
            .map(|place| place.row),
        loaded: panel.classes("_LoadingItems").find_map(|loaded| {
            let amount = loaded.class("_AmountSaveData")?;
            Some(LoadedAmmo {
                item: opt_id(names::ITEM, uint_hash(amount, "_ItemIDHash"))?,
                stock: clamp_i32(amount.int("_Stock")).unwrap_or(0).max(0),
                chamber: clamp_i32(loaded.int("_ChamberStock"))
                    .unwrap_or(0)
                    .clamp(0, 99),
            })
        }),
        attachments: Vec::new(),
        stored: panel
            .classes("_StorageItems")
            .take(MAX_SMALL_LIST)
            .filter_map(|stored| stored.class("_AmountSaveData").and_then(item_stack))
            .collect(),
    })
}

/// `_Position` (`via.Int2`: x, then y) and `_RotateTypeName`.
fn position(panel: &Class) -> Option<CasePosition> {
    let raw = panel.bytes("_Position")?;
    let x = i32::from_le_bytes(raw.get(0..4)?.try_into().ok()?);
    let y = i32::from_le_bytes(raw.get(4..8)?.try_into().ok()?);
    Some(CasePosition {
        column: x,
        row: y,
        rotation: match panel.string("_RotateTypeName") {
            Some("None") => Some(0),
            Some("Rot90") => Some(90),
            Some("Rot180") => Some(180),
            Some("Rot270") => Some(270),
            _ => None,
        },
    })
}

fn map_states(gui: &Class) -> Vec<MapState> {
    gui.classes("_CharacterInfoList")
        .take(16)
        .map(|info| {
            let mut by_status: Vec<StatusCount> = Vec::new();
            let sections: Vec<&Class> = info.classes("_SectionInfoList").take(MAX_LIST).collect();
            for section in &sections {
                let status = section.int("Status").unwrap_or(0);
                if let Some(entry) = by_status.iter_mut().find(|s| s.status == status) {
                    entry.count += 1;
                } else if by_status.len() < 16 {
                    by_status.push(StatusCount { status, count: 1 });
                }
            }
            by_status.sort_by_key(|s| s.status);
            MapState {
                areas_unlocked: len(info, "_UnlockedAreas"),
                floors_unlocked: len(info, "_UnlockedFloors"),
                sections_known: count(&sections),
                sections_by_status: by_status,
                areas_entered: len(info, "_EnteredAreas"),
                floors_entered: len(info, "_EnteredFloors"),
                sections_entered: len(info, "_EnteredSections"),
            }
        })
        .collect()
}
