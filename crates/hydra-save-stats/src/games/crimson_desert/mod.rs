//! Crimson Desert (Pearl Abyss, Steam 3321460).
//!
//! Saves live in `%LOCALAPPDATA%/Pearl Abyss/CD/save/<account id>/`, one
//! folder per slot: `slot0` to `slot99` are autosaves (the game keeps
//! `slot0` to `slot2`), `slot100` up the player's own saves. Each folder
//! holds two files in the same container (see `container.rs`):
//! - `lobby.save` (about 500 bytes): the load menu's summary. Read here for
//!   `_generatedTime`, the slot's save time on the player's local clock.
//! - `save.save` (up to about 3 MB, 9 MB unpacked): the world and character
//!   state, a self-describing reflection body (see `reflect.rs`).
//!
//! `user_engine_option_save.xml`, one level up and shared by the PC's
//! accounts, holds the options. It is read for the difficulty setting only
//! (game 1.04.00 up). Copies of slot folders deeper in the tree (a backup
//! tool's) are read only when the snapshot has no slot folder of its own;
//! the same goes for the options file.
//!
//! The document lists every slot, newest first by its lobby time, and reads
//! the newest `save.save` that passes every check: the container header,
//! its HMAC-SHA256, the LZ4 size, the type and block tables, and a
//! field-by-field walk of each block read. A file that fails any of them
//! gives nothing but its failure; the next newest slot is tried instead.
//!
//! What the save has and the document reads, checked on 40 real snapshots
//! (271 saves, game 1.08 to 2.06.01 and older ones without a version):
//! - The main story: the 39 main quests completed, and the furthest chapter
//!   opened (`tables.rs`).
//! - Coins carried, banked and stored, and gold bars.
//! - Abyss Artifacts (skill points) spent per character, and in 2.00 up the
//!   points earned and unspent.
//! - Knowledge entries learned, and the world clock's day.
//!
//! The options file adds the difficulty (Easy, Normal or Hard), a setting the
//! player can change at any time; the saves do not hold it.
//!
//! Not in the files at all: play time (neither the game nor any save shows
//! or keeps one), a character level (the game has none; `_level` is 1 on
//! every save, in the lobby and the character status) and deaths. Left out
//! because their meaning is not proven: side and regional quest counts (the
//! quest table mixes them with engine entries), mission counts (thousands
//! of rows, most not quests), challenges (a quest or mission row has only
//! its key, state and times; which ones are challenges, and of what kind,
//! is in the game's quest groups, not in the save), the map fog (its codes
//! cover under 1% of the grid even on finished saves), map points,
//! companions and mounts, NPC trust, sub-levels, camp resources, equipped
//! gear (item keys with no name table), and the lobby's slot title (which
//! may be text the player typed).
//!
//! Sources (facts only unless a file says otherwise):
//! - LukeFZ/pycrimson (MIT) and geonuz/crimson-desert-save-editor (CDSE;
//!   MIT, its container and layout files MPL-2.0): the container, the key
//!   derivation, the cipher's counter carry, and the body layout
//!   (`ParcReader.cs`, MIT) that `reflect.rs` follows. CDSE also gave the
//!   world clock's 75,600,000 units a day and the bag numbers.
//! - NattKh/CRIMSON-DESERT-SAVE-EDITOR-AND-GAME-MODS (MPL-2.0, facts only):
//!   the main story quest keys and groups (`quest_database.json`) and item
//!   1's and 53's names (`item_names.json`).
//! - Public walkthroughs: the prologue, twelve chapters and epilogue, and
//!   the chapter titles. Shacknews' main mission list and PowerPyx's main
//!   quest walkthrough give the same 14 titles word for word, and PowerPyx's
//!   quests per chapter fit NattKh's groups (see `tables.rs`). Into Indie
//!   Games and Destructoid were the first sources.
//! - Pearl Abyss's 1.04.00 patch notes (April 2026): Easy, Normal and Hard
//!   in Settings > Play, Normal being the game as it was before.

mod container;
mod document;
mod reflect;
mod tables;

use crate::formats::xml;
use crate::source::SaveFile;
use document::*;
use reflect::{Body, Budget, KIND_ENUM, KIND_FIXED, KIND_LIST, KIND_OBJECT, Object, UNSIZED};

pub const GAME: crate::Game = crate::Game {
    slug: "crimson-desert",
    contract_version: 1,
    steam_app_ids: &["3321460"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Snapshot files looked at.
const MAX_FILES: usize = 4096;
/// A real lobby is about 500 bytes.
const MAX_LOBBY_BYTES: u64 = 64 * 1024;
/// A lobby's unpacked body, in bytes.
const MAX_LOBBY_BODY: usize = 1 << 20;
/// Real saves are at most about 2.7 MB stored and 9 MB unpacked.
const MAX_SAVE_BYTES: u64 = 16 << 20;
/// A save's unpacked body, in bytes.
const MAX_SAVE_BODY: usize = 32 << 20;
/// Saves read before giving up, newest first.
const MAX_SAVES_TRIED: usize = 3;
/// Objects walked per file; the blocks read here hold at most about 75,000
/// on real saves.
const MAX_OBJECTS: usize = 1_000_000;
/// Values built per file (one per declared field of every kept object);
/// real saves build at most about 44,000. A value takes about 32 bytes, so
/// this bounds the built tree near 32 MB whatever types the file declares.
const MAX_VALUES: usize = 1_000_000;
/// Objects walked in the lobby file, which keeps one small object.
const MAX_LOBBY_OBJECTS: usize = 1024;
/// Values built for the lobby file.
const MAX_LOBBY_VALUES: usize = 16_384;
/// Slot folders are `slot` and up to four digits (`MAX_SLOT`).
const SLOT_FOLDER_PREFIX: &str = "slot";
const MAX_SLOT_DIGITS: usize = 4;
/// The first slot number of the player's own saves.
const FIRST_MANUAL_SLOT: u32 = 100;
/// The options file; real ones are 1.4 to 4.8 KB.
const OPTIONS_FILE: &str = "user_engine_option_save.xml";
const MAX_OPTIONS_BYTES: u64 = 256 * 1024;

/// Declared sizes of the integer fields read, in bytes.
const SIZE_U8: u16 = size_of::<u8>() as u16;
const SIZE_U16: u16 = size_of::<u16>() as u16;
const SIZE_U32: u16 = size_of::<u32>() as u16;
const SIZE_U64: u16 = size_of::<u64>() as u16;

/// Quest states (`QuestStateType`, as the community editors name them): 1
/// locked, 2 available, 3 in progress, 4 ready to complete, 5 completed, 6
/// reward received. Real saves hold 1 to 5; main quests only 1, 2 and 5.
const STATE_AVAILABLE: u64 = 2;
const STATE_COMPLETED: u64 = 5;
const STATE_REWARDED: u64 = 6;
/// Inventory bags (`InventoryKey`): the inventory, personal storage and the
/// bank.
const BAG_INVENTORY: u64 = 2;
const BAG_STORAGE: u64 = 8;
const BAG_BANK: u64 = 10;
/// Items: coins (`Money_Copper`) and gold bars (`GoldBar`).
const ITEM_COINS: u64 = 1;
const ITEM_GOLD_BAR: u64 = 53;
/// World clock units in one in-game day.
const UNITS_PER_DAY: u64 = 75_600_000;
/// `_savedGameVersion` is `major << 16 | minor << 8 | patch`.
const VERSION_MAJOR_SHIFT: u32 = 16;
const VERSION_MINOR_SHIFT: u32 = 8;
const VERSION_PART_MASK: u64 = 0xFF;
/// Upper bounds (exclusive) of a version's parts: up to three digits for the
/// major, two for the minor and the patch.
const VERSION_MAJOR_END: u64 = 1000;
const VERSION_PART_END: u64 = 100;

/// Blocks the document reads.
const BLOCKS: &[&str; MAX_BLOCKS_READ] = &[
    "QuestSaveData",
    "InventorySaveData",
    "InventoryItemContentsSaveData",
    "KnowledgeSaveData",
    "TransformSaveData",
];
/// Object and list fields whose contents the document reads; every other one
/// is walked and checked, then dropped.
const KEEP: &[&str] = &[
    "_questStateList",
    "_inventorylist",
    "_itemList",
    "_skillLearnSaveDataList",
    "_skillPointSaveDataList",
    "_fieldSaveDataList",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Save,
    Lobby,
}

struct Slot<'a> {
    account: u32,
    slot: u32,
    top_level: bool,
    save: Option<&'a SaveFile>,
    lobby: Option<&'a SaveFile>,
    saved_at_local: Option<i64>,
    failure: Option<Failure>,
    lobby_failure: Option<Failure>,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut accounts: Vec<(&str, Option<&str>)> = Vec::new();
    let mut slots: Vec<Slot> = Vec::new();
    // The options file and whether it is the save folder's own.
    let mut options: Option<(&SaveFile, bool)> = None;
    for file in files.iter().take(MAX_FILES) {
        if let Some(top_level) = options_file(&file.relative_path) {
            // The save folder's own copy wins over a backup's, then the newer.
            let rank = |(file, top_level): (&SaveFile, bool)| (top_level, file.modified_at_ms);
            if options.is_none_or(|known| rank((file, top_level)) > rank(known)) {
                options = Some((file, top_level));
            }
            continue;
        }
        let Some((slot, role, top_level)) = classify(&file.relative_path) else {
            continue;
        };
        let key = (file.raw_path.as_str(), file.store_user_id.as_deref());
        let account = match accounts.iter().position(|known| *known == key) {
            Some(index) => index,
            None if accounts.len() < MAX_ACCOUNTS => {
                accounts.push(key);
                accounts.len() - 1
            }
            None => continue,
        } as u32;
        let index = match slots.iter().position(|known| {
            (known.account, known.slot, known.top_level) == (account, slot, top_level)
        }) {
            Some(index) => index,
            None if slots.len() < MAX_SLOTS => {
                slots.push(Slot {
                    account,
                    slot,
                    top_level,
                    save: None,
                    lobby: None,
                    saved_at_local: None,
                    failure: None,
                    lobby_failure: None,
                });
                slots.len() - 1
            }
            None => continue,
        };
        let entry = &mut slots[index];
        let place = match role {
            Role::Save => &mut entry.save,
            Role::Lobby => &mut entry.lobby,
        };
        // Two copies of one slot (backup folders): the newer wins.
        if place.is_none_or(|known| file.modified_at_ms > known.modified_at_ms) {
            *place = Some(file);
        }
    }
    if slots.iter().any(|slot| slot.top_level) {
        slots.retain(|slot| slot.top_level);
    }
    if slots.is_empty() {
        return None;
    }

    for slot in &mut slots {
        if let Some(lobby) = slot.lobby {
            match read_lobby(lobby) {
                Ok(time) => slot.saved_at_local = time,
                Err(failure) => slot.lobby_failure = Some(failure),
            }
        }
    }
    // Newest first: the lobby's time, then the save's file time.
    slots.sort_by(|a, b| {
        let mtime = |slot: &Slot| slot.save.and_then(|file| file.modified_at_ms);
        (b.saved_at_local.is_some(), b.saved_at_local, mtime(b))
            .cmp(&(a.saved_at_local.is_some(), a.saved_at_local, mtime(a)))
            .then((a.account, a.slot).cmp(&(b.account, b.slot)))
    });

    let mut current = None;
    let mut tried = 0;
    for slot in &mut slots {
        let Some(file) = slot.save else {
            continue;
        };
        if tried == MAX_SAVES_TRIED {
            break;
        }
        tried += 1;
        match read_save(file) {
            Ok(save) => {
                current = Some(Save {
                    account: slot.account,
                    slot: slot.slot,
                    kind: kind(slot.slot),
                    ..save
                });
                break;
            }
            Err(failure) => slot.failure = Some(failure),
        }
    }

    let document = Document {
        slots: slots
            .iter()
            .map(|slot| SlotInfo {
                account: slot.account,
                slot: slot.slot,
                kind: kind(slot.slot),
                saved_at_local: slot.saved_at_local,
                has_save: slot.save.is_some(),
                failure: slot.failure,
                lobby_failure: slot.lobby_failure,
            })
            .collect(),
        current,
        difficulty: options.and_then(|(file, _)| read_difficulty(file)),
    };
    serde_json::to_value(document).ok()
}

/// `user_engine_option_save.xml`: whether it sits at the top of the
/// snapshot's paths (the save folder's own) rather than in a backup's.
fn options_file(path: &str) -> Option<bool> {
    let mut parts = path.rsplit(['/', '\\']);
    let name = parts.next()?;
    name.eq_ignore_ascii_case(OPTIONS_FILE)
        .then(|| parts.next().is_none())
}

/// The difficulty in the options file. The file is the engine's XML option
/// tree, `<EngineOptionSave>` with one `<EngineOption Name="_option">`; it
/// lists only options that differ from their defaults.
fn read_difficulty(file: &SaveFile) -> Option<Difficulty> {
    if file.size > MAX_OPTIONS_BYTES {
        return None;
    }
    let bytes = file.read_prefix(MAX_OPTIONS_BYTES + 1).ok()?;
    if bytes.len() as u64 > MAX_OPTIONS_BYTES {
        return None;
    }
    let doc = xml::parse(&bytes)?;
    let root = doc.root()?;
    if root.name() != "EngineOptionSave" {
        return None;
    }
    let mut option = root
        .children_named("EngineOption")
        .filter(|option| option.attr("Name").as_deref() == Some("_option"));
    let (Some(option), None) = (option.next(), option.next()) else {
        return None;
    };
    let mut setting = option
        .descendants()
        .filter(|element| element.attr("Name").as_deref() == Some("_gameDifficultyOption"));
    match (setting.next(), setting.next()) {
        // Not changed from the default.
        (None, _) => Some(Difficulty::Normal),
        (Some(setting), None) if setting.name() == "EnumSelectGameDifficultyOption" => {
            match setting.attr("_select")?.as_ref() {
                "Easy" => Some(Difficulty::Easy),
                "Normal" => Some(Difficulty::Normal),
                "Hard" => Some(Difficulty::Hard),
                _ => None,
            }
        }
        _ => None,
    }
}

/// `.../slot<n>/save.save` or `.../slot<n>/lobby.save`: the slot number,
/// the file's role and whether the slot folder is at the top of the save
/// folder.
fn classify(path: &str) -> Option<(u32, Role, bool)> {
    let mut parts = path.rsplit(['/', '\\']);
    let name = parts.next()?;
    let folder = parts.next()?;
    let top_level = parts.next().is_none();
    let role = if name.eq_ignore_ascii_case("save.save") {
        Role::Save
    } else if name.eq_ignore_ascii_case("lobby.save") {
        Role::Lobby
    } else {
        return None;
    };
    let prefix = SLOT_FOLDER_PREFIX.len();
    let digits = folder
        .get(..prefix)
        .filter(|head| head.eq_ignore_ascii_case(SLOT_FOLDER_PREFIX))
        .and(folder.get(prefix..))?;
    if digits.is_empty()
        || digits.len() > MAX_SLOT_DIGITS
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((digits.parse().ok()?, role, top_level))
}

fn kind(slot: u32) -> SlotKind {
    if slot >= FIRST_MANUAL_SLOT {
        SlotKind::Manual
    } else {
        SlotKind::Auto
    }
}

fn failure_of(error: container::Error) -> Failure {
    match error {
        container::Error::NotSave => Failure::NotSave,
        container::Error::Truncated => Failure::Truncated,
        container::Error::Signature => Failure::Signature,
        container::Error::Decompress => Failure::Decompress,
    }
}

fn open(
    file: &SaveFile,
    max_bytes: u64,
    max_body: usize,
) -> Result<(container::Header, Vec<u8>), Failure> {
    if file.size > max_bytes {
        return Err(Failure::Skipped);
    }
    let bytes = file
        .read_prefix(max_bytes.saturating_add(1))
        .map_err(|_| Failure::Unreadable)?;
    if bytes.len() as u64 > max_bytes {
        return Err(Failure::Skipped);
    }
    container::open(&bytes, max_body).map_err(failure_of)
}

/// The lobby's save time, local clock, Unix-style seconds.
fn read_lobby(file: &SaveFile) -> Result<Option<i64>, Failure> {
    let (_, body) = open(file, MAX_LOBBY_BYTES, MAX_LOBBY_BODY)?;
    let body = reflect::parse(&body).ok_or(Failure::Body)?;
    let mut budget = Budget {
        objects: MAX_LOBBY_OBJECTS,
        values: MAX_LOBBY_VALUES,
        damaged_rows: 0,
    };
    let lobby = body
        .read_block("LobbySaveData", &["_slotSaveData"], &mut budget)
        .ok_or(Failure::Body)?
        .ok_or(Failure::Body)?;
    let lobby_type = lobby.ty;
    let slot_data = lobby.value(body.field(lobby_type, "_slotSaveData", KIND_OBJECT, UNSIZED));
    let Some(slot_data) = slot_data.object() else {
        return Ok(None);
    };
    let time = slot_data
        .value(body.field(slot_data.ty, "_generatedTime", KIND_FIXED, SIZE_U64))
        .uint()
        .and_then(|time| i64::try_from(time).ok())
        .filter(|time| (MIN_SAVED_AT..MAX_SAVED_AT).contains(time));
    Ok(time)
}

fn read_save(file: &SaveFile) -> Result<Save, Failure> {
    let (header, bytes) = open(file, MAX_SAVE_BYTES, MAX_SAVE_BODY)?;
    let body = reflect::parse(&bytes).ok_or(Failure::Body)?;
    let mut budget = Budget {
        objects: MAX_OBJECTS,
        values: MAX_VALUES,
        damaged_rows: MAX_DAMAGED_ROWS,
    };
    let mut read: Vec<(&str, Object)> = Vec::with_capacity(BLOCKS.len());
    for name in BLOCKS {
        if let Some(block) = body
            .read_block(name, KEEP, &mut budget)
            .ok_or(Failure::Body)?
        {
            read.push((name, block));
        }
    }
    let blocks_read = read.len() as u32;
    let block = |name: &str| {
        read.iter()
            .find(|(known, _)| *known == name)
            .map(|(_, block)| block)
    };
    // Every real save has its quest block; without it this is not one.
    let quests = block("QuestSaveData").ok_or(Failure::Body)?;
    let knowledge = block("KnowledgeSaveData");
    Ok(Save {
        account: 0,
        slot: 0,
        kind: SlotKind::Auto,
        game_version: block("InventoryItemContentsSaveData")
            .and_then(|contents| game_version(&body, contents)),
        story: story(&body, quests),
        money: block("InventorySaveData")
            .map_or_else(Money::default, |inventory| money(&body, inventory)),
        skills: knowledge.map_or_else(Skills::default, |knowledge| skills(&body, knowledge)),
        knowledge: knowledge.map_or(0, |knowledge| {
            let list = knowledge.value(body.field(knowledge.ty, "_list", KIND_LIST, UNSIZED));
            u32::try_from(list.count())
                .unwrap_or(u32::MAX)
                .min(MAX_KNOWLEDGE)
        }),
        world_days: block("TransformSaveData").and_then(|transform| world_days(&body, transform)),
        integrity: Integrity {
            container_version: header.version,
            blocks: u32::try_from(body.blocks.len()).unwrap_or(u32::MAX),
            blocks_read,
            damaged_rows: MAX_DAMAGED_ROWS - budget.damaged_rows,
        },
    })
}

/// An unsigned field of a row; absent fields hold their default, 0.
fn uint(body: &Body, row: &Object, name: &str, kind: u16, size: u16) -> u64 {
    row.value(body.field(row.ty, name, kind, size))
        .uint()
        .unwrap_or(0)
}

fn story(body: &Body, quests: &Object) -> Story {
    let rows = quests
        .value(body.field(quests.ty, "_questStateList", KIND_LIST, UNSIZED))
        .list();
    let mut completed: Vec<u32> = Vec::new();
    // The prologue is open from the start, before its first quest is.
    let mut furthest = 0;
    for row in rows {
        let Ok(key) = u32::try_from(uint(body, row, "_questKey", KIND_FIXED, SIZE_U32)) else {
            continue;
        };
        let Some(chapter) = tables::chapter_of(key) else {
            continue;
        };
        let state = uint(body, row, "_state", KIND_ENUM, SIZE_U8);
        if (STATE_AVAILABLE..=STATE_REWARDED).contains(&state) {
            furthest = furthest.max(chapter);
        }
        if matches!(state, STATE_COMPLETED | STATE_REWARDED) && !completed.contains(&key) {
            completed.push(key);
        }
    }
    Story {
        chapter: Chapter {
            number: furthest,
            title: tables::chapter_title(furthest),
        },
        quests_completed: completed.len() as u32,
        quests_total: tables::MAIN_QUEST_COUNT as u32,
        finished: completed.contains(&tables::FINAL_QUEST),
    }
}

fn money(body: &Body, inventory: &Object) -> Money {
    let mut money = Money::default();
    for bag in inventory
        .value(body.field(inventory.ty, "_inventorylist", KIND_LIST, UNSIZED))
        .list()
    {
        let bag_key = uint(body, bag, "_inventoryKey", KIND_FIXED, SIZE_U16);
        let items = bag.value(body.field(bag.ty, "_itemList", KIND_LIST, UNSIZED));
        for item in items.list() {
            let count = uint(body, item, "_stackCount", KIND_FIXED, SIZE_U64);
            let key = uint(body, item, "_itemKey", KIND_FIXED, SIZE_U32);
            let total = match (key, bag_key) {
                (ITEM_COINS, BAG_INVENTORY) => &mut money.carried_copper,
                (ITEM_COINS, BAG_BANK) => &mut money.banked_copper,
                (ITEM_COINS, BAG_STORAGE) => &mut money.stored_copper,
                (ITEM_GOLD_BAR, _) => &mut money.gold_bars,
                _ => continue,
            };
            *total = total.saturating_add(count);
        }
    }
    // Far past anything the game can hold: a broken count, not coins.
    Money {
        carried_copper: money.carried_copper.min(MAX_COPPER),
        banked_copper: money.banked_copper.min(MAX_COPPER),
        stored_copper: money.stored_copper.min(MAX_COPPER),
        gold_bars: money.gold_bars.min(MAX_GOLD_BARS),
    }
}

fn skills(body: &Body, knowledge: &Object) -> Skills {
    let mut characters: Vec<CharacterSkills> = Vec::new();
    fn entry(characters: &mut Vec<CharacterSkills>, owner: u64) -> Option<&mut CharacterSkills> {
        let owner = u8::try_from(owner)
            .ok()
            .filter(|&owner| owner <= MAX_OWNER)?;
        let index = match characters.iter().position(|known| known.owner == owner) {
            Some(index) => index,
            None => {
                characters.push(CharacterSkills {
                    owner,
                    ..CharacterSkills::default()
                });
                characters.len() - 1
            }
        };
        characters.get_mut(index)
    }
    for row in knowledge
        .value(body.field(knowledge.ty, "_skillLearnSaveDataList", KIND_LIST, UNSIZED))
        .list()
    {
        let owner = uint(body, row, "_skillPointOwnerType", KIND_ENUM, SIZE_U8);
        let spent = uint(body, row, "_usedArtifactCount", KIND_FIXED, SIZE_U64);
        if let Some(character) = entry(&mut characters, owner) {
            character.nodes = character.nodes.saturating_add(1).min(MAX_SKILL_NODES);
            character.points_spent = character
                .points_spent
                .saturating_add(spent)
                .min(MAX_POINTS_SPENT);
        }
    }
    // The schema has the points list from game 2.00 on.
    let field = body.field(knowledge.ty, "_skillPointSaveDataList", KIND_LIST, UNSIZED);
    let mut earned = field.map(|_| 0u32);
    for row in knowledge.value(field).list() {
        let owner = uint(body, row, "_skillPointOwnerType", KIND_ENUM, SIZE_U8);
        let elapsed = uint(body, row, "_elapsedSkillPoint", KIND_FIXED, SIZE_U16) as u32;
        let current = uint(body, row, "_currentSkillPoint", KIND_FIXED, SIZE_U16) as u32;
        earned = earned.max(Some(elapsed));
        if let Some(character) = entry(&mut characters, owner) {
            character.points_unspent = Some(current);
        }
    }
    characters.sort_by_key(|character| character.owner);
    Skills {
        points_earned: earned,
        characters,
    }
}

fn game_version(body: &Body, contents: &Object) -> Option<String> {
    let version = contents
        .value(body.field(contents.ty, "_savedGameVersion", KIND_FIXED, SIZE_U32))
        .uint()?;
    let major = version >> VERSION_MAJOR_SHIFT;
    let minor = (version >> VERSION_MINOR_SHIFT) & VERSION_PART_MASK;
    let patch = version & VERSION_PART_MASK;
    ((1..VERSION_MAJOR_END).contains(&major)
        && minor < VERSION_PART_END
        && patch < VERSION_PART_END)
        .then(|| format!("{major}.{minor:02}.{patch:02}"))
}

fn world_days(body: &Body, transform: &Object) -> Option<u32> {
    let last = transform
        .value(body.field(transform.ty, "_lastfieldInfoKey", KIND_FIXED, SIZE_U32))
        .uint();
    let rows = transform
        .value(body.field(transform.ty, "_fieldSaveDataList", KIND_LIST, UNSIZED))
        .list();
    let time = |row: &Object| uint(body, row, "_fieldTimeRaw", KIND_FIXED, SIZE_U64);
    let field_key = |row: &Object| uint(body, row, "_fieldInfoKey", KIND_FIXED, SIZE_U32);
    let row = rows
        .iter()
        .find(|row| last.is_some() && Some(field_key(row)) == last)
        .or_else(|| rows.iter().max_by_key(|row| time(row)))?;
    u32::try_from(time(row) / UNITS_PER_DAY)
        .ok()
        .filter(|&days| days <= MAX_WORLD_DAYS)
}
