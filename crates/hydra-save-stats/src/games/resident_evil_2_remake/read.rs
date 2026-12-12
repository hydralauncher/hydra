//! Builds the document from the decrypted object trees.

use std::collections::BTreeMap;

use super::document::{
    AccessoryChoice, Accuracy, Chapter, CharacterState, CostumeChoice, Difficulty, Document,
    DynamicDifficulty, Enemies, ExtraClear, FileCheck, FileKind, GhostRecord, GhostStory,
    GhostSurvivors, Integrity, Inventory, ItemBox, KindCount, MAX_UNIX_MS, MIN_UNIX_MS,
    MapProgress, PlayTime, PlayerStats, Rank, RawId, RecordEntry, RewardEntry, RewardKind,
    RunRecords, Scenario, ScenarioClear, Slot, Stack, SystemSave, TofuClear, TofuType, WeaponState,
};
use super::key::KEY;
use super::names;
use crate::SaveFile;
use crate::formats::re_engine_dsss::{self, Class, Object, Value};

const SYSTEM_DATA: &str = "app.ropeway.gamemastering.SaveDataManager.SystemSaveData";
const ROGUE_DATA: &str = "app.ropeway.gamemastering.SaveDataManager.RogueSystemSaveData";
const GAME_DATA: &str = "app.ropeway.gamemastering.SaveDataManager.GameSaveData";
const KEY_DATA: &str = "app.ropeway.gamemastering.SaveDataManager.GameSaveKeyData";
const FILE_DETAIL: &str = "via.storage.saveService.SaveFileDetail";

/// .NET `DateTime` ticks at 1970-01-01.
const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
const TICKS_PER_MS: i64 = 10_000;
/// `GameClock` counts microseconds.
const MICROS: u64 = 1_000_000;

/// The slot a file name stands for: -1 system, 0 auto save, 1-20 manual
/// slots, 21 The Ghost Survivors. The case of "Slot" varies between copies.
fn slot_of_name(name: &str) -> Option<i32> {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "data00-1.bin" => return Some(-1),
        "data000.bin" => return Some(0),
        _ => {}
    }
    let digits = lower.strip_prefix("data0")?.strip_suffix("slot.bin")?;
    if digits.len() != 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let slot: i32 = digits.parse().ok()?;
    (1..=21).contains(&slot).then_some(slot)
}

pub fn document(files: &[SaveFile]) -> Option<Document> {
    // A snapshot can hold several save folders (Steam and an emulator's);
    // read the one written last.
    let mut folders: BTreeMap<(&str, &str), Vec<(i32, &SaveFile)>> = BTreeMap::new();
    for file in files {
        if let Some(slot) = slot_of_name(file.file_name()) {
            folders
                .entry((file.raw_path.as_str(), file.parent_dir()))
                .or_default()
                .push((slot, file));
        }
    }
    let other_save_folders = u32::try_from(folders.len().saturating_sub(1)).unwrap_or(u32::MAX);
    let (_, mut chosen) = folders.into_iter().max_by_key(|(_, list)| {
        let newest = list.iter().filter_map(|(_, f)| f.modified_at_ms).max();
        (newest, list.len())
    })?;
    chosen.sort_by_key(|(slot, _)| *slot);
    chosen.dedup_by_key(|(slot, _)| *slot);

    let mut checks = Vec::new();
    let mut system = None;
    let mut ghost_survivors = None;
    let mut slots = Vec::new();
    for (name_slot, file) in chosen {
        let Ok(bytes) = file.read() else { continue };
        let Some(plain) = re_engine_dsss::decrypt(&bytes, &KEY) else {
            continue;
        };
        let objects = if plain.key_valid {
            re_engine_dsss::parse_objects(&plain.body)
        } else {
            None
        };
        let root = objects.as_deref().and_then(|o| o.first());
        let kind = match root {
            Some(o) if o.class.is(SYSTEM_DATA) => FileKind::System,
            Some(o) if o.class.is(ROGUE_DATA) => FileKind::GhostSurvivors,
            Some(o) if o.class.is(GAME_DATA) && name_slot == 0 => FileKind::AutoSave,
            Some(o) if o.class.is(GAME_DATA) => FileKind::ManualSave,
            _ => match name_slot {
                -1 => FileKind::System,
                0 => FileKind::AutoSave,
                21 => FileKind::GhostSurvivors,
                _ => FileKind::ManualSave,
            },
        };
        checks.push(FileCheck {
            file: file.relative_path.clone(),
            kind,
            signature_valid: plain.signature_valid,
            key_valid: plain.key_valid,
            tree_valid: objects.is_some(),
            container_version: plain.header.version,
            file_modified_at_ms: file.modified_at_ms,
        });
        let Some(objects) = objects else { continue };
        match kind {
            FileKind::System if system.is_none() => system = Some(read_system(&objects, file)),
            FileKind::GhostSurvivors if ghost_survivors.is_none() => {
                ghost_survivors = Some(read_ghost(&objects, file));
            }
            FileKind::AutoSave | FileKind::ManualSave => {
                slots.push(read_slot(&objects, file, kind, name_slot));
            }
            _ => {}
        }
    }
    if system.is_none() && ghost_survivors.is_none() && slots.is_empty() {
        return None;
    }
    let files_checked = count(checks.len());
    let files_valid = count(checks.iter().filter(|c| c.signature_valid).count());
    Some(Document {
        integrity: Integrity {
            checksum_valid: files_checked > 0 && files_valid == files_checked,
            files_checked,
            files_valid,
            files: checks,
        },
        other_save_folders,
        system,
        ghost_survivors,
        slots,
    })
}

// ------------------------------------------------------------------ helpers

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The manager save classes listed under the file's root object.
fn managers<'a>(objects: &'a [Object], list: &str) -> Vec<&'a Class> {
    objects
        .first()
        .and_then(|root| root.class.array(list))
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_class)
        .collect()
}

fn find<'a>(list: &[&'a Class], type_name: &str) -> Option<&'a Class> {
    let hash = re_engine_dsss::name_hash(type_name);
    list.iter().copied().find(|c| c.hash == hash)
}

fn top<'a>(objects: &'a [Object], type_name: &str) -> Option<&'a Class> {
    objects.iter().map(|o| &o.class).find(|c| c.is(type_name))
}

/// A flag stored as a bool, a number or a one-byte struct.
fn flag(value: &Value) -> bool {
    match value {
        Value::Bytes(bytes) => bytes.iter().any(|b| *b != 0),
        other => other.as_bool().unwrap_or(false),
    }
}

fn flags(class: &Class, name: &str) -> Vec<bool> {
    class
        .array(name)
        .unwrap_or_default()
        .iter()
        .map(flag)
        .collect()
}

fn set_indices(class: &Class, name: &str) -> Vec<usize> {
    flags(class, name)
        .iter()
        .enumerate()
        .filter_map(|(i, on)| on.then_some(i))
        .collect()
}

fn ints(class: &Class, name: &str) -> Vec<i64> {
    class
        .array(name)
        .unwrap_or_default()
        .iter()
        .map(|v| v.as_i64().unwrap_or(0))
        .collect()
}

fn u32_field(class: &Class, name: &str) -> Option<u32> {
    u32::try_from(class.int(name)?.max(0)).ok()
}

fn seconds(micros: u64) -> u64 {
    micros / MICROS
}

/// A positive stored time, in seconds.
fn some_seconds(micros: i64) -> Option<u64> {
    u64::try_from(micros).ok().filter(|v| *v > 0).map(seconds)
}

fn ticks_to_unix_ms(ticks: i64) -> Option<i64> {
    let ms = ticks.checked_sub(UNIX_EPOCH_TICKS)? / TICKS_PER_MS;
    (MIN_UNIX_MS..MAX_UNIX_MS).contains(&ms).then_some(ms)
}

/// Ticks of a local-time `DateTime`, as `YYYY-MM-DDTHH:MM:SS`.
fn ticks_to_local(ticks: i64) -> Option<String> {
    let secs = ticks_to_unix_ms(ticks)?.div_euclid(1000);
    let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
    let time = secs.rem_euclid(86_400);
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
        time / 3600,
        time % 3600 / 60,
        time % 60
    ))
}

/// Days since 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's
/// `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn lookup(table: &[(i64, &'static str)], id: i64) -> Option<&'static str> {
    table
        .binary_search_by_key(&id, |(k, _)| *k)
        .ok()
        .and_then(|i| table.get(i))
        .map(|(_, name)| *name)
}

fn item(id: i64) -> RawId {
    RawId {
        id,
        name: lookup(names::ITEM_NAMES, id),
    }
}

fn weapon(id: i64) -> RawId {
    RawId {
        id,
        name: lookup(names::WEAPON_NAMES, id),
    }
}

/// `SurvivorDefine.SurvivorType`; only the four playable story characters
/// are named (PL0000 Leon, PL1000 Claire, PL2000 Ada, PL3000 Sherry).
fn survivor(id: i64) -> RawId {
    let name = match id {
        0 => Some("Leon"),
        1 => Some("Claire"),
        2 => Some("Ada"),
        3 => Some("Sherry"),
        _ => None,
    };
    RawId { id, name }
}

/// `Location.ID`, named after its enum.
fn location(id: i64) -> RawId {
    const NAMES: [&str; 34] = [
        "Invalid",
        "City Area",
        "Factory",
        "Laboratory",
        "Mountain",
        "Opening",
        "Orphanage",
        "Police",
        "Sewage Plant",
        "Sewer",
        "Playground",
        "DLC Laboratory",
        "DLC Ada",
        "DLC HUNK",
        "Opening 2",
        "Gas Station",
        "Police Station",
        "Wastewater",
        "Water Plant",
        "EV011",
        "EV050",
        "Laboratory Lowest Floor",
        "Transportation",
        "Gas Station 2",
        "Orphan Asylum",
        "Orphanage Approach",
        "Crocodilia Area",
        "Title",
        "Movie",
        "Police Station B1",
        "Opening 3",
        "Game Over",
        "Result",
        "Ending",
    ];
    let name = usize::try_from(id)
        .ok()
        .filter(|i| *i > 0)
        .and_then(|i| NAMES.get(i).copied());
    RawId { id, name }
}

/// `SurvivorDefine.Costume`.
fn costume(id: i64) -> RawId {
    const NAMES: [&str; 18] = [
        "Default",
        "Costume 1",
        "Costume 2",
        "Costume 3",
        "Costume 4",
        "Costume 5",
        "Costume 6",
        "Costume 7",
        "Costume 8",
        "Costume 9",
        "Costume A",
        "Costume B",
        "Costume C",
        "Costume D",
        "Costume E",
        "Costume F",
        "Scenario",
        "Classic",
    ];
    let name = usize::try_from(id).ok().and_then(|i| NAMES.get(i).copied());
    RawId { id, name }
}

/// `RegionType`.
fn region(id: i64) -> RawId {
    let name = match id {
        1 => Some("Japan"),
        2 => Some("USA"),
        3 => Some("Europe"),
        4 => Some("Asia"),
        _ => None,
    };
    RawId { id, name }
}

fn scenario(id: i64) -> Option<Scenario> {
    Some(match id {
        0 => Scenario::LeonA,
        1 => Scenario::ClaireA,
        2 => Scenario::LeonB,
        3 => Scenario::ClaireB,
        4 => Scenario::Hunk,
        5 => Scenario::Tofu,
        6 => Scenario::GhostSurvivors,
        7 => Scenario::ForgottenSoldier,
        8 => Scenario::Runaway,
        9 => Scenario::NoTimeToMourn,
        10 => Scenario::NoWayOut,
        _ => return None,
    })
}

fn difficulty(id: i64) -> Option<Difficulty> {
    Some(match id {
        0 => Difficulty::Assisted,
        1 => Difficulty::Standard,
        2 => Difficulty::Hardcore,
        _ => return None,
    })
}

fn rank(id: i64) -> Option<Rank> {
    Some(match id {
        1 => Rank::SPlus,
        2 => Rank::S,
        3 => Rank::A,
        4 => Rank::B,
        5 => Rank::C,
        _ => return None,
    })
}

// -------------------------------------------------------------- system save

fn read_system(objects: &[Object], file: &SaveFile) -> SystemSave {
    let list = managers(objects, "SystemSaveDataList");
    let root = objects.first().map(|o| &o.class);
    let clock = find(&list, "app.ropeway.GameClock.SystemSaveData");
    let option = find(&list, "app.ropeway.OptionManager.SystemSaveData");
    let records = find(
        &list,
        "app.ropeway.gamemastering.RecordManager.SystemSaveData",
    );
    let items = find(
        &list,
        "app.ropeway.gamemastering.ItemManager.SystemSaveData",
    );
    let ui_files = find(
        &list,
        "app.ropeway.gamemastering.UIFileManager.SystemSaveData",
    );
    let raccoons = find(
        &list,
        "app.ropeway.GimmickRaccoonFigureManager.SystemSaveData",
    );
    let locks = find(&list, "app.ropeway.GimmickDialLockManager.SystemSaveData");
    let costumes = find(&list, "app.ropeway.CostumeManager.SystemSaveData");

    let mut doc = SystemSave {
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        game_running_seconds: clock
            .and_then(|c| c.uint("_SystemElapsedTime"))
            .map(seconds),
        region: root.and_then(|r| r.int("RegionType")).map(region),
        first_play_leon: records.and_then(|r| r.bool("IsFirstPlayLeon")),
        latest_game_id: records.and_then(|r| r.int("LatestGameId")),
        cleared_game_immediately: records.and_then(|r| r.bool("IsClearedGameImmediately")),
        last_re_net_on_at_ms: option
            .and_then(|o| o.int("LastReNetOnTicks"))
            .and_then(ticks_to_unix_ms),
        clears: Vec::new(),
        main_campaigns_cleared: 0,
        the_4th_survivor: ExtraClear {
            cleared: false,
            best_time_seconds: None,
        },
        tofu: Vec::new(),
        records: Vec::new(),
        records_cleared: 0,
        rewards: Vec::new(),
        rewards_unlocked: 0,
        items_obtained: Vec::new(),
        weapons_obtained: Vec::new(),
        files_obtained: Vec::new(),
        mr_raccoons_destroyed: Vec::new(),
        locks_opened: Vec::new(),
        treasures_found: None,
        costumes_selected: Vec::new(),
        costumes_seen: None,
    };

    if let Some(records) = records {
        read_clears(records, &mut doc);
        read_records(records, &mut doc);
        // Bit per hidden item found from the photo hints.
        doc.treasures_found = records
            .int("HuntedTreasureOfRecord059")
            .map(|mask| (mask as u64).count_ones());
    }
    if let Some(items) = items {
        doc.items_obtained = set_indices(items, "GetItemList")
            .into_iter()
            .map(|i| item(i as i64))
            .collect();
        doc.weapons_obtained = set_indices(items, "GetWeaponList")
            .into_iter()
            .map(|i| weapon(i as i64))
            .collect();
    }
    if let Some(ui_files) = ui_files {
        doc.files_obtained = set_indices(ui_files, "GetFileList")
            .into_iter()
            .map(count)
            .collect();
    }
    if let Some(raccoons) = raccoons {
        doc.mr_raccoons_destroyed = set_indices(raccoons, "RaccoonFigureDataList")
            .into_iter()
            .map(count)
            .collect();
    }
    if let Some(locks) = locks {
        doc.locks_opened = set_indices(locks, "LockRecordList")
            .into_iter()
            .map(|i| RawId {
                id: i as i64,
                name: LOCK_NAMES.get(i).copied(),
            })
            .collect();
    }
    if let Some(costumes) = costumes {
        doc.costumes_selected = costume_list(costumes.array("UserCostumeDataList"));
        doc.costumes_seen = costumes
            .array("CheckedCostumeDataList")
            .map(|list| count(list.len()));
    }
    doc
}

/// `GimmickDialLockManager.RecordDialLock`, the locks "Master of Unlocking" counts.
const LOCK_NAMES: [&str; 8] = [
    "Police Station 1F Safe",
    "Police Station 2F Safe",
    "Wastewater Safe",
    "Police Station 2F Dial Lock",
    "Police Station 3F Dial Lock",
    "Wastewater Dial Lock",
    "Leon's Desk Dial A",
    "Leon's Desk Dial B",
];

fn costume_list(list: Option<&[Value]>) -> Vec<CostumeChoice> {
    list.unwrap_or_default()
        .iter()
        .filter_map(Value::as_class)
        .filter_map(|c| {
            Some(CostumeChoice {
                survivor: survivor(c.int("SurvivorType")?),
                costume: costume(c.int("CostumeID")?),
            })
        })
        .collect()
}

fn read_clears(records: &Class, doc: &mut SystemSave) {
    let cleared = flags(records, "IsClearedGame");
    let times = ints(records, "ClearTime");
    let saves = ints(records, "SaveCount");
    let ranks = ints(records, "ClearRank");
    // Indexed by ScenarioType * 3 + Difficulty for the first 7 scenario types.
    let mut main = [false; 4];
    for index in 0..cleared.len().max(times.len()).min(21) {
        let is_cleared = cleared.get(index).copied().unwrap_or(false);
        let time = times.get(index).copied().unwrap_or(0);
        let save_count = saves.get(index).copied().unwrap_or(0);
        let rank_id = ranks.get(index).copied().unwrap_or(0);
        if !is_cleared && time == 0 && save_count == 0 && rank_id == 0 {
            continue;
        }
        let (Some(scenario), Some(difficulty)) =
            (scenario((index / 3) as i64), difficulty((index % 3) as i64))
        else {
            continue;
        };
        if is_cleared && let Some(slot) = main.get_mut(index / 3) {
            *slot = true;
        }
        doc.clears.push(ScenarioClear {
            scenario,
            difficulty,
            cleared: is_cleared,
            best_time_seconds: some_seconds(time),
            save_count: u32::try_from(save_count).ok().filter(|_| save_count > 0),
            rank: rank(rank_id),
        });
    }
    doc.main_campaigns_cleared = count(main.iter().filter(|c| **c).count());

    let hunk = records.int("The4thClearPlayTime").unwrap_or(0);
    let hunk_flag = (12..15).any(|i| cleared.get(i).copied().unwrap_or(false));
    doc.the_4th_survivor = ExtraClear {
        cleared: hunk > 0 || hunk_flag,
        best_time_seconds: some_seconds(hunk),
    };
    const TOFU: [TofuType; 5] = [
        TofuType::Tofu,
        TofuType::Konjac,
        TofuType::UiroMochi,
        TofuType::Flan,
        TofuType::Annin,
    ];
    let tofu_times = ints(records, "TofuClearPlayTime");
    doc.tofu = TOFU
        .iter()
        .enumerate()
        .map(|(i, tofu)| {
            let time = tofu_times.get(i).copied().unwrap_or(0);
            TofuClear {
                tofu: *tofu,
                cleared: time > 0,
                best_time_seconds: some_seconds(time),
            }
        })
        .collect();
}

fn read_records(records: &Class, doc: &mut SystemSave) {
    let progress = ints(records, "RecordProgressNumber");
    let cleared = flags(records, "IsClearedRecord");
    let new = flags(records, "IsNewClearedRecord");
    for (id, name) in names::RECORD_NAMES.iter().enumerate() {
        let is_cleared = cleared.get(id).copied().unwrap_or(false);
        doc.records.push(RecordEntry {
            id: count(id),
            name: *name,
            progress: progress.get(id).copied().unwrap_or(0),
            cleared: is_cleared,
            is_new: is_cleared && new.get(id).copied().unwrap_or(false),
        });
    }
    doc.records_cleared = count(doc.records.iter().filter(|r| r.cleared).count());

    const MODES: [&str; 10] = [
        "Hardcore",
        "Leon 2nd Run",
        "Claire 2nd Run",
        "S Completion Rank",
        "The 4th Survivor",
        "The Tofu Survivor",
        "Konjac",
        "Uiro-Mochi",
        "Flan",
        "Annin",
    ];
    let opened = flags(records, "IsOpenedReward");
    let reward_new = flags(records, "IsNewReward");
    for (id, is_open) in opened.iter().enumerate().take(133).skip(1) {
        if !is_open {
            continue;
        }
        let (kind, index, name) = match id {
            1..=10 => (RewardKind::Mode, id - 1, MODES.get(id - 1).copied()),
            11..=19 => (RewardKind::Costume, id - 11, None),
            20..=24 => (RewardKind::Weapon, id - 20, reward_weapon(id - 20)),
            25..=54 => (RewardKind::ConceptArt, id - 25, None),
            _ => (RewardKind::Figure, id - 55, None),
        };
        doc.rewards.push(RewardEntry {
            id: count(id),
            kind,
            index: count(index),
            name,
            is_new: reward_new.get(id).copied().unwrap_or(false),
        });
    }
    doc.rewards_unlocked = count(doc.rewards.len());
}

/// WEAPON_00..04: the bonus weapons, as their `WeaponType` names them.
fn reward_weapon(index: usize) -> Option<&'static str> {
    const IDS: [i64; 5] = [47, 82, 23, 222, 252];
    lookup(names::WEAPON_NAMES, *IDS.get(index)?)
}

// ------------------------------------------------------- the ghost survivors

fn read_ghost(objects: &[Object], file: &SaveFile) -> GhostSurvivors {
    let list = managers(objects, "RogueSystemSaveDataList");
    let records = find(
        &list,
        "app.ropeway.gamemastering.RogueRecordManager.RogueSystemSaveData",
    );
    let accessories = find(
        &list,
        "app.ropeway.gamemastering.RogueAccessoryManager.RogueSystemSaveData",
    );
    let raccoons = find(
        &list,
        "app.ropeway.rogue.GimmickRogueRaccoonFigureManager.RogueSystemSaveData",
    );
    let mut doc = GhostSurvivors {
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        play_count: records.and_then(|r| u32_field(r, "RoguePlayCount")),
        stories: Vec::new(),
        no_time_to_mourn_routes_cleared: records
            .map(|r| count(set_indices(r, "IsClearedTypeScenarioC").len())),
        enemies_defeated: records.and_then(|r| u32_field(r, "DefeatEnemyCount_Normal")),
        enemies_defeated_training: records.and_then(|r| u32_field(r, "DefeatEnemyCount_Training")),
        handgun_shots: records.and_then(|r| u32_field(r, "UseHandGunBulletCount_Normal")),
        handgun_shots_training: records
            .and_then(|r| u32_field(r, "UseHandGunBulletCount_Training")),
        mr_raccoons_count: records.and_then(|r| u32_field(r, "RogueRaccoonFigureCount")),
        mr_raccoons_destroyed: raccoons
            .map(|r| {
                set_indices(r, "RaccoonFigureDataList")
                    .into_iter()
                    .map(count)
                    .collect()
            })
            .unwrap_or_default(),
        records: Vec::new(),
        records_cleared: 0,
        accessories_unlocked: Vec::new(),
        accessories_equipped: Vec::new(),
    };
    if let Some(records) = records {
        // LostType A-D, the order the records list the stories in.
        const STORIES: [Scenario; 4] = [
            Scenario::ForgottenSoldier,
            Scenario::Runaway,
            Scenario::NoTimeToMourn,
            Scenario::NoWayOut,
        ];
        let normal = flags(records, "IsClearedRogueGame_Normal");
        let training = flags(records, "IsClearedRogueGame_Training");
        let normal_times = ints(records, "RogueClearTime_Normal");
        let training_times = ints(records, "RogueClearTime_Training");
        let special = flags(records, "IsSpecialClearedRogue");
        for (i, story) in STORIES.iter().enumerate() {
            doc.stories.push(GhostStory {
                story: *story,
                cleared: normal.get(i).copied().unwrap_or(false),
                cleared_training: training.get(i).copied().unwrap_or(false),
                best_time_seconds: some_seconds(normal_times.get(i).copied().unwrap_or(0)),
                best_time_training_seconds: some_seconds(
                    training_times.get(i).copied().unwrap_or(0),
                ),
                special_cleared: special.get(i).copied().unwrap_or(false),
            });
        }
        let cleared = flags(records, "IsClearedRogueRecord");
        let new = flags(records, "IsNewClearedRogueRecord");
        for (id, name) in names::ROGUE_RECORD_NAMES.iter().enumerate() {
            let is_cleared = cleared.get(id).copied().unwrap_or(false);
            doc.records.push(GhostRecord {
                id: count(id),
                name,
                cleared: is_cleared,
                is_new: is_cleared && new.get(id).copied().unwrap_or(false),
            });
        }
        doc.records_cleared = count(doc.records.iter().filter(|r| r.cleared).count());
        doc.accessories_unlocked = set_indices(records, "IsOpenedRogueReward")
            .into_iter()
            .take(names::ACCESSORY_NAMES.len())
            .map(|i| RawId {
                id: i as i64,
                name: names::ACCESSORY_NAMES.get(i).copied(),
            })
            .collect();
    }
    if let Some(accessories) = accessories {
        doc.accessories_equipped = accessories
            .array("AccessoryEquipSettings")
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_class)
            .filter_map(|c| {
                Some(AccessoryChoice {
                    survivor: survivor(c.int("SurvivorType")?),
                    accessory: c.int("AccessoryID")?,
                })
            })
            .collect();
    }
    doc
}

// ---------------------------------------------------------------- game slot

fn read_slot(objects: &[Object], file: &SaveFile, kind: FileKind, name_slot: i32) -> Slot {
    let list = managers(objects, "GameSaveDataList");
    let detail = top(objects, FILE_DETAIL);
    let key_data = top(objects, KEY_DATA);
    let header = find(
        &list,
        "app.ropeway.gamemastering.MainFlowManager.GameHeaderSaveData",
    );
    let util = find(&list, "app.ropeway.gimmick.GimmickUtilManager.SaveData");
    let sequence = find(
        &list,
        "app.ropeway.gamemastering.ScenarioSequenceManager.GameSaveData",
    );
    let detail_slot = detail
        .and_then(|d| d.int("Slot"))
        .filter(|s| (0..=20).contains(s));
    let slot = detail_slot.unwrap_or(i64::from(name_slot.clamp(0, 20)));
    let details: Vec<String> = detail
        .and_then(|d| d.string("Detail"))
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.is_empty())
        .take(16)
        .map(|line| line.chars().take(256).collect())
        .collect();

    Slot {
        file: file.relative_path.clone(),
        slot: u32::try_from(slot).unwrap_or(0),
        kind,
        file_modified_at_ms: file.modified_at_ms,
        saved_at_local: util
            .and_then(|u| u.int("HeightExpand"))
            .and_then(ticks_to_local),
        first_saved_at_local: util
            .and_then(|u| u.int("FirstSavedTimeStamp"))
            .and_then(ticks_to_local),
        game_started_at_ms: header
            .and_then(|h| h.int("GameStartTicks"))
            .and_then(ticks_to_unix_ms),
        first_save_at_ms: header
            .and_then(|h| h.int("FirstSaveTicks"))
            .and_then(ticks_to_unix_ms),
        language: details.last().and_then(|line| language(line)),
        menu_title: detail
            .and_then(|d| d.string("SubTitle"))
            .filter(|t| !t.is_empty())
            .map(|t| t.chars().take(256).collect()),
        menu_details: details,
        scenario: header
            .and_then(|h| h.int("ScenarioTypeValue"))
            .and_then(scenario),
        survivor: header
            .and_then(|h| h.int("SurvivorTypeValue"))
            .map(survivor),
        difficulty: header
            .and_then(|h| h.int("CurrentDifficulty"))
            .and_then(difficulty),
        save_count: header.and_then(|h| u32_field(h, "SaveTimes")),
        game_id: header.and_then(|h| h.int("GameId")),
        location: header
            .and_then(|h| h.int("LocationId"))
            .filter(|id| *id > 0)
            .map(location),
        area_id: header.and_then(|h| h.int("AreaId")).filter(|id| *id > 0),
        chapter: sequence.and_then(|s| s.int("ScenarioNo")).and_then(|id| {
            let code = names::CHAPTER_CODES.get(usize::try_from(id).ok()?)?;
            Some(Chapter { id, code })
        }),
        play_time: find(&list, "app.ropeway.GameClock.GameSaveData").and_then(play_time),
        accuracy: header.and_then(|h| h.class("Accuracy")).and_then(accuracy),
        dynamic_difficulty: find(&list, "app.ropeway.GameRankSystem.GameSaveData").and_then(|r| {
            Some(DynamicDifficulty {
                rank: u32_field(r, "GameRank")?,
                rank_points: (r.float("RankPoint")? * 100.0).round() / 100.0,
            })
        }),
        run_records: find(
            &list,
            "app.ropeway.gamemastering.RecordManager.GameSaveData",
        )
        .and_then(run_records),
        player: find(&list, "app.ropeway.PlayerManager.GameSaveData").and_then(player),
        characters: find(&list, "app.ropeway.PlayerManager.GameSaveData")
            .map(characters)
            .unwrap_or_default(),
        inventories: find(&list, "app.ropeway.gamemastering.InventoryManager.SaveData")
            .map(inventories)
            .unwrap_or_default(),
        item_box: find(
            &list,
            "app.ropeway.gamemastering.ItemLockerManager.GameSaveData",
        )
        .map(|locker| {
            item_box(
                locker,
                find(&list, "app.ropeway.gamemastering.InventoryManager.SaveData"),
            )
        }),
        item_pickups: find(&list, "app.ropeway.gamemastering.InventoryManager.SaveData")
            .and_then(|i| u32_field(i, "GetItemCount")),
        costumes: find(&list, "app.ropeway.CostumeManager.GameSaveData")
            .map(|c| costume_list(c.array("ScenarioCostumeDataList")))
            .unwrap_or_default(),
        enemies: find(&list, "app.ropeway.EnemyManager.GameSaveData").and_then(enemies),
        map: map_progress(&list),
        partner: find(&list, "app.ropeway.gamemastering.NpcManager.GameSaveData")
            .and_then(|n| n.int("ActivePartner"))
            .and_then(|id| match id {
                0 => Some(survivor(2)),
                1 => Some(survivor(3)),
                _ => None,
            }),
        tutorials_shown: find(
            &list,
            "app.ropeway.gamemastering.TutorialManager.GameSaveData",
        )
        .map(|t| count(set_indices(t, "IsDispTutorial").len())),
        last_read_file_id: find(&list, "app.ropeway.gamemastering.UIFileManager.SaveData")
            .and_then(|u| u.int("readFileId")),
        region: key_data.and_then(|k| k.int("RegionType")).map(region),
    }
}

/// The language code the save menu text ends with ("... [es]").
fn language(line: &str) -> Option<String> {
    let start = line.rfind('[')?;
    let code = line.get(start + 1..)?.strip_suffix(']')?;
    let (lang, rest) = code.split_once(['-', '_']).unwrap_or((code, ""));
    let lang_ok = (2..=3).contains(&lang.len()) && lang.bytes().all(|b| b.is_ascii_alphabetic());
    let rest_ok = rest.is_empty()
        || ((2..=8).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_alphanumeric()));
    (lang_ok && rest_ok).then(|| code.to_owned())
}

fn play_time(clock: &Class) -> Option<PlayTime> {
    let elapsed = clock.uint("_GameElapsedTime")?;
    let cutscene = clock.uint("_DemoSpendingTime").unwrap_or(0);
    let inventory = clock.uint("_InventorySpendingTime").unwrap_or(0);
    let pause = clock.uint("_PauseSpendingTime").unwrap_or(0);
    let record = elapsed.saturating_sub(cutscene.saturating_add(pause));
    Some(PlayTime {
        record_seconds: seconds(record),
        playing_seconds: seconds(record.saturating_sub(inventory)),
        elapsed_seconds: seconds(elapsed),
        cutscene_seconds: seconds(cutscene),
        inventory_seconds: seconds(inventory),
        pause_seconds: seconds(pause),
    })
}

fn accuracy(accuracy: &Class) -> Option<Accuracy> {
    let shots = u32_field(accuracy, "FireCount")?;
    let hits = u32_field(accuracy, "ContactCount")?;
    Some(Accuracy {
        shots_fired: shots,
        hits,
        hit_percent: (shots > 0)
            .then(|| (f64::from(hits) * 10_000.0 / f64::from(shots)).round() / 100.0),
    })
}

fn run_records(records: &Class) -> Option<RunRecords> {
    Some(RunRecords {
        item_box_openings: u32_field(records, "OpenItemBox")?,
        healing_items_used: u32_field(records, "UseHealItem")?,
        ada_weapon_uses: u32_field(records, "NumberOfRecord053").unwrap_or(0),
        used_special_weapon: records.bool("UseSpecialWeapon").unwrap_or(false),
        used_aim_assist: records.bool("UseAimAssist").unwrap_or(false),
    })
}

fn player(player: &Class) -> Option<PlayerStats> {
    Some(PlayerStats {
        player_type: player.int("PlayerType")?,
        distance_meters: (player.float("TotalMovingDistance").unwrap_or(0.0) * 100.0).round()
            / 100.0,
        steps: u32_field(player, "Pedometer").unwrap_or(0),
        times_damaged: u32_field(player, "DamagedNumber").unwrap_or(0),
        counterattacks: u32_field(player, "CounterAttackNumber").unwrap_or(0),
        weapons_used: ints(player, "UseWeapons")
            .into_iter()
            .take(383)
            .map(weapon)
            .collect(),
    })
}

/// `PlayerList` is indexed by survivor type + 1; empty entries are null classes.
fn characters(player: &Class) -> Vec<CharacterState> {
    player
        .array("PlayerList")
        .unwrap_or_default()
        .iter()
        .enumerate()
        .filter_map(|(i, v)| {
            let c = v.as_class()?;
            let hp = c.int("HP")?;
            Some(CharacterState {
                survivor: survivor(i as i64 - 1),
                hp,
                poisoned: c.bool("Poison").unwrap_or(false),
                owned_weapons: c
                    .array("OwnedWeapons")
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Value::as_class)
                    .take(32)
                    .filter_map(|w| {
                        let id = w.get_any(&["_Type", "Type"])?.as_i64()?;
                        let parts = w.get_any(&["_Parts", "Parts"])?.as_i64()?;
                        Some(WeaponState {
                            weapon: weapon(id),
                            parts: u32::try_from(parts).unwrap_or(0),
                        })
                    })
                    .collect(),
            })
        })
        .collect()
}

/// Knives, grenades and the EMF Visualizer: their `BulletId` is a leftover default.
const NO_AMMO: [i64; 5] = [41, 46, 47, 65, 66];

/// One `PrimitiveItem` (or item box `ItemData`) as a stack; `None` when empty.
fn stack(slot: u32, entry: &Class) -> Option<Stack> {
    let main = entry.class("DefaultItem")?;
    let item_id = main.int("ItemId").unwrap_or(0);
    let weapon_id = main.int("WeaponId").unwrap_or(-1);
    if item_id <= 0 && weapon_id <= 0 {
        return None;
    }
    let is_weapon = weapon_id > 0;
    let ammo = main.int("BulletId").unwrap_or(0);
    let additional = entry
        .class("AdditionalItem")
        .and_then(|a| a.int("ItemId"))
        .filter(|id| *id > 0);
    Some(Stack {
        slot,
        item: (item_id > 0).then(|| item(item_id)),
        weapon: is_weapon.then(|| weapon(weapon_id)),
        count: main.int("Count").unwrap_or(0),
        parts: is_weapon
            .then(|| main.int("WeaponParts"))
            .flatten()
            .and_then(|p| u32::try_from(p).ok()),
        ammo: (is_weapon && ammo > 0 && !NO_AMMO.contains(&weapon_id)).then(|| item(ammo)),
        additional_item: additional.map(item),
    })
}

fn inventories(inventory: &Class) -> Vec<Inventory> {
    inventory
        .array("DataLists")
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_class)
        .take(14)
        .filter_map(|data| {
            let survivor_id = data.int("_SurvivorType")?;
            let slot_count = data
                .get_any(&["_CurrentSlotSize", "CurrentSlotSize"])
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let stocks = data
                .get_any(&["_Stocks", "Stocks"])
                .and_then(Value::as_array)
                .unwrap_or_default();
            let mut items: Vec<Stack> = stocks
                .iter()
                .filter_map(Value::as_class)
                .filter_map(|s| {
                    let slot = u32::try_from(s.int("Index")?).ok()?;
                    stack(slot, s)
                })
                .collect();
            items.sort_by_key(|s| s.slot);
            let last_weapon = |name: &str| {
                data.class(name)
                    .and_then(|c| c.int("_LastWeaponType"))
                    .filter(|id| *id > 0)
                    .map(weapon)
            };
            Some(Inventory {
                survivor: survivor(survivor_id),
                slot_count: u32::try_from(slot_count).unwrap_or(0),
                items,
                main_weapon: last_weapon("_MainData"),
                sub_weapon: last_weapon("_SubData"),
                shortcut_weapons: data
                    .array("_ShortcutDataList")
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Value::as_class)
                    .take(4)
                    .filter_map(|c| c.int("_LastWeaponType"))
                    .filter(|id| *id > 0)
                    .map(weapon)
                    .collect(),
            })
        })
        .collect()
}

fn item_box(locker: &Class, inventory: Option<&Class>) -> ItemBox {
    let items: Vec<Stack> = locker
        .class("SaveData")
        .and_then(|s| s.array("_Items"))
        .unwrap_or_default()
        .iter()
        .take(400)
        .enumerate()
        .filter_map(|(i, v)| stack(count(i), v.as_class()?))
        .collect();
    ItemBox {
        used: count(items.len()),
        items,
        sort_order: inventory.and_then(|i| i.int("ItemBoxSortOrder")),
    }
}

fn enemies(manager: &Class) -> Option<Enemies> {
    let killed = u32_field(manager, "TotalEnemyKillCount")?;
    // Kind id to (tracked, dead).
    let mut by_kind: BTreeMap<i64, (u32, u32)> = BTreeMap::new();
    let list = manager.array("EnemySaveData").unwrap_or_default();
    for enemy in list.iter().filter_map(Value::as_class) {
        let Some(kind) = enemy.int("KindID") else {
            continue;
        };
        // HitPointData is [default, current, wince]. An enemy whose default is 0 was
        // never set up, so it is not counted as dead.
        let hp = ints(enemy, "HitPointData");
        let dead = matches!(hp.as_slice(), [default, current, ..] if *default > 0 && *current <= 0);
        let entry = by_kind.entry(kind).or_default();
        entry.0 = entry.0.saturating_add(1);
        entry.1 = entry.1.saturating_add(u32::from(dead));
    }
    Some(Enemies {
        killed,
        tracked: count(list.len()),
        tracked_by_kind: by_kind
            .into_iter()
            .take(64)
            .map(|(kind, (tracked, dead))| {
                let known = usize::try_from(kind)
                    .ok()
                    .and_then(|i| names::ENEMY_KINDS.get(i));
                KindCount {
                    kind,
                    code: known.map(|(code, _)| *code),
                    name: known.and_then(|(_, name)| *name),
                    tracked,
                    dead,
                }
            })
            .collect(),
    })
}

fn map_progress(list: &[&Class]) -> Option<MapProgress> {
    let ui = find(list, "app.ropeway.gamemastering.UIMapManager.SaveData");
    let clearing = find(
        list,
        "app.ropeway.gui.MapClearingResultManager.GameSaveData",
    );
    if ui.is_none() && clearing.is_none() {
        return None;
    }
    let marked = |name: &str| -> Vec<&Class> {
        ui.and_then(|u| u.class(name))
            .and_then(|d| d.array("_Data"))
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_class)
            .collect()
    };
    let mut progress = MapProgress {
        rooms_visited: 0,
        rooms_tracked: 0,
        rooms_cleared: 0,
        pickups_taken: 0,
        pickups_tracked: 0,
        floors_opened: ui.map_or(0, |u| count(set_indices(u, "openedFloor").len())),
        typewriters_found: count(marked("typewriterData").len()),
        item_boxes_found: count(marked("itemLockerData").len()),
        maps_found: count(marked("mapData").len()),
        windows_found: count(marked("windowData").len()),
        windows_boarded: count(
            marked("windowData")
                .iter()
                .filter(|w| w.bool("_IsBarricade").unwrap_or(false))
                .count(),
        ),
        objects_marked: count(marked("gimmickData").len()),
    };
    let rooms = clearing
        .and_then(|c| c.array("Maps"))
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_class);
    for room in rooms {
        progress.rooms_tracked += 1;
        let units: Vec<bool> = room
            .array("Units")
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_class)
            .map(|u| u.bool("HasCleared").unwrap_or(false))
            .collect();
        let taken = count(units.iter().filter(|t| **t).count());
        progress.pickups_tracked += count(units.len());
        progress.pickups_taken += taken;
        if room.bool("Arrived").unwrap_or(false) {
            progress.rooms_visited += 1;
            if taken == count(units.len()) {
                progress.rooms_cleared += 1;
            }
        }
    }
    Some(progress)
}
