//! Object tree to document. A game save is a few top-level objects (region,
//! version, slot header, `GameSaveData`, `SaveFileDetail`); `GameSaveData`
//! holds one section per manager in `_GameSaveDataList`, and the system save
//! the same in `_SystemSaveDataList`. Sections are found by the type name of
//! their class (`app.GameClock.GameSaveData`), since their order varies
//! between files, so a missing section only leaves its fields out.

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
/// The game's "none" value for every hashed id.
const INVALID_ID: u32 = mandarin::name_hash_const("Invalid", true);
/// Units `DatabaseManager` may hold before the rest are ignored (2,776 on
/// the sample, 2,275 of them conversations).
const MAX_UNITS: usize = 65_536;
/// Lists the document copies (each at most its schema bound).
const MAX_CHAPTERS: usize = 128;
const MAX_CHARACTERS: usize = 128;
const MAX_ITEMS: usize = 256;
const MAX_PERKS: usize = 256;
const MAX_MISSIONS: usize = 64;
const MAX_IDS: usize = 64;
const MAX_SHORT_LIST: usize = 16;
/// Section objects kept from the save's lists; real saves have 30 to 40.
const MAX_SECTIONS: usize = 256;
/// Costumes worn: one per playable character.
const MAX_COSTUMES_WORN: usize = 8;
/// Array lengths counted (not copied) are capped here.
const MAX_COUNTED: usize = 4096;

/// `app.ObjectIDs.Variety` kinds of a `DatabaseManager` unit.
const KIND_CHARACTER: u32 = mandarin::name_hash_const("Character", true);
const KIND_ITEM: u32 = mandarin::name_hash_const("Item", true);
const KIND_MISSION: u32 = mandarin::name_hash_const("Mission", true);

/// The player's character unit. Its `TotalKill` counts the player's deaths to
/// enemies, not kills.
const PLAYER: u32 = mandarin::name_hash_const("Ch01000", true);

/// `GameOccurrenceRecordManager` record type counting the player's deaths.
const RECORD_DEAD_PLAYER: u32 = mandarin::name_hash_const("DeadPlayer", true);

/// `ChapterFlagContext.CurrentStatusHash` values.
const STATUS_START: u32 = mandarin::name_hash_const("Start", true);
const STATUS_CLEARED: u32 = mandarin::name_hash_const("Cleared", true);
const STATUS_END: u32 = mandarin::name_hash_const("End", true);

/// The currency items (see `labels.rs`).
const LUNAFILAMENT: u32 = mandarin::name_hash_const("It00025", true);
const UPGRADE_COMPONENTS: u32 = mandarin::name_hash_const("It00034", true);
const PURE_LUNUM: u32 = mandarin::name_hash_const("It00036", true);

/// Achievements on Steam (see `SystemSave::achievements_total`).
const ACHIEVEMENTS_TOTAL: u32 = 35;

/// The REM items, the Earth items given to Diana: neuro-pragmata (MIT) names
/// `It10010` as one and `It10000` as not one. The game's id list has exactly
/// these 16 after `It10000`, as many as guides count in the sectors.
const REM_ITEMS: [u32; 16] = hash_all([
    "It10010", "It10011", "It10012", "It10013", "It10014", "It10015", "It10016", "It10017",
    "It10018", "It10019", "It10020", "It10021", "It10022", "It10023", "It10024", "It10025",
]);
/// The Training Data items: every `OpenConditionItemID` in
/// `missionuserdata.user.3.json` (each opens three training sims).
const TRAINING_DATA_ITEMS: [u32; 6] = hash_all([
    "It30000", "It30001", "It30002", "It30003", "It30004", "It30005",
]);

const fn hash_all<const N: usize>(names: [&str; N]) -> [u32; N] {
    let mut out = [0u32; N];
    let mut index = 0;
    while index < N {
        out[index] = mandarin::name_hash_const(names[index], true);
        index += 1;
    }
    out
}

/// `app.MissionUserdata.MissionDisplayOrderArray`, the mission menu's order
/// (dzxrly/PRAGMATA-MaximumTimeLimit's `missionuserdata.user.3.json`, MIT).
const MISSION_MENU: [&str; 30] = [
    "Mission00011",
    "Mission00017",
    "Mission00019",
    "Mission00020",
    "Mission00014",
    "Mission00006",
    "Mission00013",
    "Mission00007",
    "Mission00026",
    "Mission00001",
    "Mission00024",
    "Mission00029",
    "Mission00008",
    "Mission00002",
    "Mission00005",
    "Mission00030",
    "Mission00022",
    "Mission00010",
    "Mission00021",
    "Mission00015",
    "Mission00023",
    "Mission00003",
    "Mission00009",
    "Mission00016",
    "Mission00027",
    "Mission00025",
    "Mission00018",
    "Mission00012",
    "Mission00004",
    "Mission00028",
];
/// Missions with `IsExtraMission` set in the same data.
const EXTRA_MISSIONS: [&str; 10] = [
    "Mission00031",
    "Mission00032",
    "Mission00033",
    "Mission00034",
    "Mission00035",
    "Mission00036",
    "Mission00037",
    "Mission00038",
    "Mission00039",
    "Mission00040",
];

/// One decrypted file: its top-level objects and the sections of its
/// `_GameSaveDataList` or `_SystemSaveDataList`.
pub struct Save<'a> {
    objects: &'a [Object],
    sections: Vec<&'a Class>,
}

impl<'a> Save<'a> {
    pub fn new(objects: &'a [Object]) -> Self {
        let lists = [
            mandarin::name_hash("_GameSaveDataList"),
            mandarin::name_hash("_SystemSaveDataList"),
        ];
        let sections = objects
            .iter()
            .flat_map(|object| object.class.fields.iter())
            .filter(|field| lists.contains(&field.hash))
            .filter_map(|field| field.value.as_array())
            .flatten()
            .filter_map(Value::as_class)
            .take(MAX_SECTIONS)
            .collect();
        Self { objects, sections }
    }

    /// A top-level object by its type name.
    fn root(&self, type_name: &str) -> Option<&'a Class> {
        let want = mandarin::name_hash(type_name);
        self.objects
            .iter()
            .map(|object| &object.class)
            .find(|class| class.hash == want)
    }

    /// A manager's section by its type name.
    fn section(&self, type_name: &str) -> Option<&'a Class> {
        let want = mandarin::name_hash(type_name);
        self.sections
            .iter()
            .copied()
            .find(|class| class.hash == want)
    }

    /// `SaveFileDetail.Slot`, the slot number the game wrote into the file.
    pub fn detail_slot(&self) -> Option<i64> {
        self.root("via.storage.saveService.SaveFileDetail")?
            .int("Slot")
    }

    pub fn is_game_slot(&self) -> bool {
        self.root("app.SaveDataManager.GameSaveData").is_some()
            || self
                .root("app.SaveDataManager.SaveSlotHeaderData")
                .is_some()
    }

    pub fn is_system(&self) -> bool {
        self.root("app.SaveDataManager.SystemSaveData").is_some()
    }

    fn region(&self) -> Option<IdRef> {
        self.root("app.SaveDataManager.RegionSaveData")
            .and_then(|r| opt_id(names::REGION, uint_hash(r, "_RegionHash")))
    }

    fn application_version(&self) -> Option<u32> {
        self.root("app.SaveDataManager.SaveApplicationVersionSaveData")
            .and_then(|v| clamp_u32(v.uint("_ApplicationVersion")))
    }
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

/// English name of an internal name.
fn label(name: &str) -> Option<&'static str> {
    let table = labels::LABELS;
    table
        .binary_search_by(|(key, _)| (*key).cmp(name))
        .ok()
        .and_then(|index| table.get(index))
        .map(|(_, label)| *label)
}

/// `None` for the game's empty values (0 and `Invalid`).
fn opt_id(table: &'static [(u32, &'static str)], hash: Option<u64>) -> Option<IdRef> {
    let hash = u32::try_from(hash?).ok()?;
    (hash != 0 && hash != INVALID_ID).then(|| id_ref(table, hash))
}

/// Every id in an id array, named from `table`. Empty values are dropped.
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
        .filter_map(|value| opt_id(table, value.as_u64().or_else(|| hash_of(value.as_i64()))))
        .take(max)
        .collect()
}

/// Hashes stored in signed fields are the same bits.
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
    let items = class.array(name).unwrap_or_default();
    count(items.iter().take(MAX_COUNTED))
}

fn clamp_i32(value: Option<i64>) -> Option<i32> {
    value.and_then(|v| i32::try_from(v).ok())
}

fn clamp_u32(value: Option<u64>) -> Option<u32> {
    value.and_then(|v| u32::try_from(v).ok())
}

/// A count stored signed or unsigned; negative values are dropped.
fn non_negative(class: &Class, name: &str) -> Option<u32> {
    clamp_u32(
        class
            .uint(name)
            .or_else(|| class.int(name).and_then(|v| u64::try_from(v).ok())),
    )
}

/// A counter the game keeps as i32; negative values (unset) read as 0.
fn counter(class: Option<&Class>, name: &str) -> i32 {
    class
        .and_then(|c| clamp_i32(c.int(name)))
        .unwrap_or(0)
        .max(0)
}

fn ticks_to_unix(ticks: i64) -> Option<i64> {
    let seconds = ticks.checked_sub(TICKS_AT_UNIX_EPOCH)? / TICKS_PER_SECOND;
    (MIN_TIME..=MAX_TIME).contains(&seconds).then_some(seconds)
}

fn micros_to_seconds(value: Option<u64>) -> Option<u32> {
    clamp_u32(value.map(|v| v / MICROS_PER_SECOND))
}

// ----------------------------------------------------------------- system --

pub fn system(save: &Save, file: &str) -> SystemSave {
    let mut system = SystemSave {
        file: file.to_owned(),
        region: save.region(),
        application_version: save.application_version(),
        system_elapsed_seconds: save
            .section("app.GameClock.SystemSaveData")
            .and_then(|clock| clock.uint("_SystemElapsedTime"))
            .map(|micros| micros / MICROS_PER_SECOND),
        achievements_total: ACHIEVEMENTS_TOTAL,
        ..SystemSave::default()
    };
    if let Some(campaign) = save.section("app.CampaignManager.SystemSaveData") {
        system.new_game_plus_cleared = campaign.bool("IsNewGamePlusCleared");
        system.continue_plus_cleared = campaign.bool("IsContinuePlusCleared");
        system.campaign_clears = non_negative(campaign, "TotalCampaignPlaythroughCount");
        system.permanent_contents = id_list(
            campaign,
            "_PermanentAcquireContentsHashes",
            names::CONTENTS,
            MAX_IDS,
        );
    }
    if let Some(achievements) = save.section("app.achievement.AchievementManager.SaveData") {
        system.achievements = id_list(
            achievements,
            "_UnlockedAchievementTypeHashes",
            names::ACHIEVEMENT,
            MAX_IDS,
        );
        system.achievements_unlocked = count(&system.achievements);
    }
    if let Some(contents) = save.section("app.ContentsManager.SystemSaveData") {
        system.acquired_contents =
            id_list(contents, "_AcquireContentsHashes", names::CONTENTS, MAX_IDS);
    }
    system
}

// ------------------------------------------------------------------- slot --

pub fn slot(save: &Save, file: &str, number: i32) -> Slot {
    let header = save.root("app.SaveDataManager.SaveSlotHeaderData");
    let campaign = save.section("app.CampaignManager.GameData");
    let difficulty_system = save.section("app.DifficultyLevelSystem.SaveData");
    let from_header = |name: &str, table| header.and_then(|h| opt_id(table, uint_hash(h, name)));
    let from_campaign =
        |name: &str, table| campaign.and_then(|c| opt_id(table, uint_hash(c, name)));

    let difficulty = from_header("_DifficultyHash", names::DIFFICULTY)
        .or_else(|| from_campaign("_CurrentCampaignDifficultyHash", names::DIFFICULTY))
        .or_else(|| {
            difficulty_system
                .and_then(|d| opt_id(names::DIFFICULTY, uint_hash(d, "CampaignDifficultyType")))
        });
    let caption = from_header("_SaveSlotDescriptionHash", names::SLOT_DESCRIPTION).or_else(|| {
        from_campaign(
            "_CurrentSaveSlotHeaderDescriptionHash",
            names::SLOT_DESCRIPTION,
        )
    });
    let play_time = header.and_then(|h| h.uint("_SavePlayActualTime"));

    let units = database(save);
    let missions = missions(&units);
    Slot {
        file: file.to_owned(),
        slot: number,
        region: save.region(),
        application_version: save.application_version(),
        saved_at: header
            .and_then(|h| h.int("_SaveDate"))
            .and_then(ticks_to_unix),
        play_time_seconds: micros_to_seconds(play_time),
        clock: save
            .section("app.GameClock.GameSaveData")
            .map(|clock| read_clock(clock, play_time)),
        difficulty,
        difficulty_level: difficulty_level(difficulty),
        inherit_mode: from_header("_InheritModeHash", names::INHERIT_MODE)
            .or_else(|| from_campaign("_InheritGameMode", names::INHERIT_MODE)),
        cleared_save: header.and_then(|h| h.bool("_ClearedSave")),
        chapter_caption: caption,
        campaign: from_campaign("_CurrentCampaignHash", names::CAMPAIGN),
        progress: progress(save),
        combat: combat(save, &units),
        currencies: currencies(save, &units),
        inventory: inventory(save),
        items: item_records(&units),
        collectibles: save
            .section("app.DatabaseManager.SaveData")
            .map(|_| collectibles(&units)),
        loadout: loadout(save),
        missions_cleared: count(missions.iter().filter(|m| m.clears > 0)),
        missions,
    }
}

fn difficulty_level(id: Option<IdRef>) -> Option<Difficulty> {
    match id?.name? {
        "Easy" => Some(Difficulty::Easy),
        "Normal" => Some(Difficulty::Normal),
        "Hard" => Some(Difficulty::Hard),
        "VeryHard" => Some(Difficulty::VeryHard),
        _ => None,
    }
}

fn read_clock(clock: &Class, play_time: Option<u64>) -> Clock {
    let game = clock.uint("_GameElapsedTime");
    let demo = clock.uint("_DemoSpendingTime");
    let pause = clock.uint("_PauseSpendingTime");
    let all = game.zip(demo).zip(pause);
    let actual = all.and_then(|((game, demo), pause)| game.checked_sub(demo)?.checked_sub(pause));
    Clock {
        game_elapsed: micros_to_seconds(game),
        demo: micros_to_seconds(demo),
        pause: micros_to_seconds(pause),
        matches_header: all.and(play_time).map(|header| actual == Some(header)),
    }
}

fn progress(save: &Save) -> Progress {
    let mut progress = Progress::default();
    if let Some(chapters) = save.section("app.ChapterManager.SaveData") {
        progress.current_chapters =
            id_list(chapters, "CurrentChapters", names::CHAPTER, MAX_SHORT_LIST);
        progress.chapters = chapters
            .classes("Datas")
            .filter_map(chapter_state)
            .take(MAX_CHAPTERS)
            .collect();
    }
    if let Some(gui) = save.section("app.GuiManager.SaveData") {
        progress.areas_released = id_list(gui, "ReleasedAreaId", names::AREA, MAX_IDS);
    }
    progress.checkpoints_released = save
        .section("app.CheckPointManager.SaveData")
        .map_or(0, |c| len(c, "ReleasedCheckPointHashs"));
    progress.objectives = save
        .section("app.ObjectiveManager.SaveData")
        .map(objectives);
    progress
}

fn chapter_state(group: &Class) -> Option<ChapterState> {
    let chapter = opt_id(names::CHAPTER, uint_hash(group, "ChapterIDHash"))?;
    let flags = group.class("FlagSaveData");
    let status = match flags
        .and_then(|f| clamp_u32(uint_hash(f, "CurrentStatusHash")))
        .unwrap_or(0)
    {
        STATUS_START => ChapterStatus::Start,
        STATUS_CLEARED => ChapterStatus::Cleared,
        STATUS_END => ChapterStatus::End,
        _ => ChapterStatus::Other,
    };
    let progress_flags: Vec<&Class> = flags
        .map(|f| f.classes("ProgressFlagDatas").take(MAX_COUNTED).collect())
        .unwrap_or_default();
    Some(ChapterState {
        chapter,
        status,
        started: counter(flags, "StartedCount"),
        cleared: counter(flags, "ClearedCount"),
        progress_flags_set: count(
            progress_flags
                .iter()
                .filter(|flag| flag.bool("_Flag") == Some(true)),
        ),
        progress_flags: count(&progress_flags),
    })
}

/// `app.ObjectiveState`: 0 Wait, 1 Process, 2 End, 3 Stayback, 4 Suspend
/// (kagenocookie/REE-Lib-Resources `il2cpp_cache.json`, MIT).
fn objectives(manager: &Class) -> ObjectiveCounts {
    let mut counts = ObjectiveCounts::default();
    for status in manager.classes("_Statuses").take(MAX_COUNTED) {
        counts.total += 1;
        match status.int("_State") {
            Some(0) => counts.waiting += 1,
            Some(1) => counts.in_progress += 1,
            Some(2) => counts.ended += 1,
            Some(3) => counts.stayback += 1,
            Some(4) => counts.suspended += 1,
            _ => {}
        }
    }
    counts
}

// --------------------------------------------------------------- database --

/// One `DatabaseManager.Unit`: its id, its kind and the data class that
/// kind fills (the other six are null).
struct Unit<'a> {
    id: u32,
    kind: u32,
    class: &'a Class,
}

impl<'a> Unit<'a> {
    fn data(&self, name: &str) -> Option<&'a Class> {
        self.class.class(name).filter(|data| data.hash != 0)
    }
}

fn database<'a>(save: &Save<'a>) -> Vec<Unit<'a>> {
    let Some(database) = save.section("app.DatabaseManager.SaveData") else {
        return Vec::new();
    };
    database
        .classes("Units")
        .take(MAX_UNITS)
        .filter_map(|class| {
            Some(Unit {
                id: clamp_u32(uint_hash(class, "Hash"))
                    .filter(|id| *id != 0 && *id != INVALID_ID)?,
                kind: clamp_u32(uint_hash(class, "KindHash"))?,
                class,
            })
        })
        .collect()
}

fn units_of<'s, 'a>(units: &'s [Unit<'a>], kind: u32) -> impl Iterator<Item = &'s Unit<'a>> {
    units.iter().filter(move |unit| unit.kind == kind)
}

fn combat(save: &Save, units: &[Unit]) -> Combat {
    let mut combat = Combat {
        deaths: deaths(save),
        ..Combat::default()
    };
    for unit in units_of(units, KIND_CHARACTER) {
        let data = unit.data("CharacterData");
        let kills = counter(data, "TotalKill");
        let damage_taken = counter(data, "TotalDamage");
        if unit.id != PLAYER {
            combat.kills = combat.kills.saturating_add(kills.unsigned_abs());
        }
        if (kills > 0 || damage_taken > 0) && combat.characters.len() < MAX_CHARACTERS {
            combat.characters.push(CharacterRecord {
                character: id_ref(names::CHARACTER, unit.id),
                kills,
                damage_taken,
            });
        }
    }
    combat
}

fn item_records(units: &[Unit]) -> Vec<ItemRecord> {
    units_of(units, KIND_ITEM)
        .filter_map(|unit| {
            let data = unit.data("ItemData");
            let record = ItemRecord {
                item: id_ref(names::ITEM, unit.id),
                obtained: counter(data, "TotalGet"),
                used: counter(data, "TotalUse"),
                kills: counter(data, "TotalKill"),
                damage_dealt: counter(data, "TotalDamage"),
            };
            (record.obtained > 0 || record.used > 0 || record.kills > 0 || record.damage_dealt > 0)
                .then_some(record)
        })
        .take(MAX_ITEMS)
        .collect()
}

fn collectibles(units: &[Unit]) -> Collectibles {
    let obtained: Vec<u32> = units_of(units, KIND_ITEM)
        .filter(|unit| counter(unit.data("ItemData"), "TotalGet") > 0)
        .map(|unit| unit.id)
        .collect();
    let found = |items: &[u32]| count(items.iter().filter(|id| obtained.contains(id)));
    Collectibles {
        rems: CollectibleCount {
            found: found(&REM_ITEMS),
            total: None,
        },
        training_data: CollectibleCount {
            found: found(&TRAINING_DATA_ITEMS),
            total: Some(count(TRAINING_DATA_ITEMS)),
        },
    }
}

/// The `DeadPlayer` occurrence record's count.
fn deaths(save: &Save) -> Option<u32> {
    save.section("app.GameOccurrenceRecordManager.SaveData")?
        .classes("_Records")
        .take(MAX_SHORT_LIST)
        .find(|record| clamp_u32(uint_hash(record, "_RecordType")) == Some(RECORD_DEAD_PLAYER))?
        .classes("_Elements")
        .next()
        .and_then(|element| non_negative(element, "_Count"))
}

fn missions(units: &[Unit]) -> Vec<MissionRecord> {
    units_of(units, KIND_MISSION)
        .take(MAX_MISSIONS)
        .map(|unit| {
            let mission = id_ref(names::MISSION, unit.id);
            let data = unit.data("MissionData");
            let name = mission.name.unwrap_or_default();
            MissionRecord {
                mission,
                menu_position: MISSION_MENU
                    .iter()
                    .position(|m| *m == name)
                    .and_then(|i| u32::try_from(i + 1).ok()),
                extra: EXTRA_MISSIONS.contains(&name),
                clears: counter(data, "TotalClear"),
                failures: counter(data, "TotalFail"),
            }
        })
        .collect()
}

// -------------------------------------------------------------- inventory --

/// `_InventoryItems` as (id, quantity).
fn inventory_entries<'a>(save: &Save<'a>) -> impl Iterator<Item = (u32, i32)> + 'a {
    save.section("app.InventoryManager.SaveData")
        .into_iter()
        .flat_map(|inventory| inventory.classes("_InventoryItems"))
        .take(MAX_COUNTED)
        .filter_map(|item| {
            Some((
                clamp_u32(uint_hash(item, "_ID"))?,
                clamp_i32(item.int("_Quantity"))?,
            ))
        })
}

fn inventory(save: &Save) -> Vec<ItemStack> {
    inventory_entries(save)
        .filter(|(id, quantity)| *id != 0 && *id != INVALID_ID && *quantity > 0)
        .map(|(id, quantity)| ItemStack {
            item: id_ref(names::ITEM, id),
            quantity,
        })
        .take(MAX_ITEMS)
        .collect()
}

fn currencies(save: &Save, units: &[Unit]) -> Currencies {
    let currency = |id: u32| {
        let balance = inventory_entries(save).find(|(item, _)| *item == id)?.1;
        let data = units_of(units, KIND_ITEM)
            .find(|unit| unit.id == id)
            .and_then(|unit| unit.data("ItemData"));
        Some(Currency {
            balance: balance.max(0),
            obtained: data.map(|d| counter(Some(d), "TotalGet")),
            spent: data.map(|d| counter(Some(d), "TotalUse")),
        })
    };
    Currencies {
        lunafilament: currency(LUNAFILAMENT),
        upgrade_components: currency(UPGRADE_COMPONENTS),
        pure_lunum: currency(PURE_LUNUM),
    }
}

fn loadout(save: &Save) -> Loadout {
    let mut loadout = Loadout::default();
    if let Some(weapons) = save.section("app.WeaponManager.SaveData") {
        loadout.weapons = weapons
            .classes("_PurchaseWeapons")
            .filter_map(|weapon| {
                Some(WeaponLevel {
                    weapon: opt_id(names::ITEM, uint_hash(weapon, "_ID"))?,
                    level: counter(Some(weapon), "_Level").min(99),
                })
            })
            .take(MAX_IDS)
            .collect();
    }
    if let Some(inventory) = save.section("app.InventoryManager.SaveData") {
        loadout.gadgets = inventory
            .classes("_Gadgets")
            .filter_map(|gadget| {
                Some(Gadget {
                    slot: clamp_i32(gadget.int("_GadgetSlotType"))?.clamp(0, 15),
                    item: opt_id(names::ITEM, uint_hash(gadget, "_ID"))?,
                    rounds: counter(Some(gadget), "_RemainingBulletNum").min(9999),
                })
            })
            .take(MAX_SHORT_LIST)
            .collect();
        loadout.equipped_item = opt_id(names::ITEM, uint_hash(inventory, "_EquippedItem"));
    }
    if let Some(perks) = save
        .section("app.EnhanceManager.SaveData")
        .and_then(|e| e.class("EquipmentPerkSaveData"))
    {
        loadout.perks = perks
            .classes("PossessionPerkUnits")
            .filter_map(|perk| {
                Some(PerkLevel {
                    perk: opt_id(names::PERK, uint_hash(perk, "_ID"))?,
                    level: counter(Some(perk), "_Level").min(99),
                })
            })
            .take(MAX_PERKS)
            .collect();
        loadout.passive_perks =
            id_list(perks, "EquippedPassivePerkIDs", names::PERK, MAX_SHORT_LIST);
        loadout.active_skills = perks
            .classes("EquippedActiveSkills")
            .filter_map(|skill| {
                Some(ActiveSkill {
                    perk: opt_id(names::PERK, uint_hash(skill, "ID"))?,
                    quantity: counter(Some(skill), "Quantity").min(99),
                })
            })
            .take(MAX_SHORT_LIST)
            .collect();
        loadout.hacking_style = opt_id(names::PERK, uint_hash(perks, "EquippedHackingStyle"));
    }
    if let Some(campaign) = save.section("app.CampaignManager.GameData") {
        loadout.costumes = campaign
            .classes("_CurrentCostumeList")
            .filter_map(|worn| {
                Some(CostumeWorn {
                    character: opt_id(names::CHARACTER, uint_hash(worn, "_CostumeOwnerIDHash"))?,
                    costume: opt_id(names::COSTUME, uint_hash(worn, "_CurrentCostumeIDHash"))?,
                })
            })
            .take(MAX_COSTUMES_WORN)
            .collect();
    }
    loadout
}
