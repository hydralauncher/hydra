mod container;
mod document;
mod save;
mod tables;

use std::cmp::Reverse;

use crate::bytes::{u16_le, u32_le};
use crate::games::atlus::{
    Budget, FolderKey, clean_text, digits, fingerprint, folder_key, mask_ids, strip_prefix_ci,
};
use crate::{Game, SaveFile};
use document::*;

pub const GAME: Game = Game {
    slug: "persona-5-royal",
    contract_version: 1,
    steam_app_ids: &["1687950"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_FILES: usize = 1024;
const MAX_SLOT_FILE_BYTES: u64 = 1 << 20;
const MAX_SNAPSHOT_BYTES: u64 = 64 << 20;
const MAX_CURRENT_TRIES: usize = 3;
const TICKS_PER_SECOND: u32 = 30;
const SYSTEM_FILE: &str = "SYSTEM.DAT";
const MAX_SYSTEM_FILE_BYTES: u64 = 256 << 10;

fn slot_number(file: &SaveFile) -> Option<u32> {
    if !file.file_name().eq_ignore_ascii_case("DATA.DAT") {
        return None;
    }
    let dir = file.parent_dir().rsplit('/').next()?;
    digits(strip_prefix_ci(dir, "DATA")?, 2).filter(|&n| n <= MAX_SLOT_NUMBER)
}

struct ReadSlot {
    slot: Slot,
    timestamp: u32,
    play_ticks: u32,
    data: Vec<u8>,
}

fn read_slot(file: &SaveFile, number: u32, budget: &mut Budget) -> Option<ReadSlot> {
    let raw = budget.read(file, MAX_SLOT_FILE_BYTES)?;
    let opened = container::open(&raw, container::HEADER_LEN)?;
    container::Blocks::read(&opened.data, container::PAYLOAD_VERSION)?;
    let h = &opened.header;
    let play_ticks = u32_le(h, 0)?;
    let description = h.get(0x90..0x190)?;
    let first_line = description
        .split(|&b| b == b'\n')
        .next()
        .unwrap_or(description);
    let location = clean_text(first_line, 256)
        .and_then(|line| line.split_once(',').map(|(_, place)| place.to_owned()))
        .map(|place| place.trim().chars().take(MAX_TEXT).collect::<String>())
        .filter(|place| !place.is_empty());
    let slot = Slot {
        file: mask_ids(&file.relative_path),
        slot: number,
        saved_at_ms: (opened.timestamp != 0).then(|| i64::from(opened.timestamp) * 1000),
        play_time_seconds: u64::from(play_ticks / TICKS_PER_SECOND).min(MAX_PLAY_TIME_SECONDS),
        date: save::date(u32::from(u16_le(h, 4)?), h.get(6).copied())?,
        difficulty: save::difficulty(*h.get(8)?),
        level: u32::from(*h.get(9)?).min(MAX_LEVEL),
        new_game_plus: u32::from(*h.get(7)?),
        location,
        first_name: clean_text(h.get(0x50..0x90)?, MAX_TEXT),
        last_name: clean_text(h.get(0x10..0x50)?, MAX_TEXT),
        checksums_match: opened.checksums_match,
    };
    Some(ReadSlot {
        slot,
        timestamp: opened.timestamp,
        play_ticks,
        data: opened.data,
    })
}

fn read_system(file: &SaveFile, budget: &mut Budget) -> Option<ThievesDen> {
    let raw = budget.read(file, MAX_SYSTEM_FILE_BYTES)?;
    let opened = container::open(&raw, 0)?;
    let blocks = container::Blocks::read(&opened.data, container::SYSTEM_VERSION)?;
    save::thieves_den(&blocks)
}

fn is_system(file: &SaveFile) -> bool {
    file.file_name().eq_ignore_ascii_case(SYSTEM_FILE)
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut folders: Vec<(FolderKey, Vec<(u32, &SaveFile)>)> = Vec::new();
    let mut systems: Vec<(FolderKey, &SaveFile)> = Vec::new();
    for file in files.iter().take(MAX_FILES) {
        if is_system(file) {
            let key = folder_key(file);
            if systems.len() < MAX_SAVE_SETS && !systems.iter().any(|(k, _)| *k == key) {
                systems.push((key, file));
            }
            continue;
        }
        let Some(number) = slot_number(file) else {
            continue;
        };
        let key = folder_key(file);
        let index = match folders.iter().position(|(k, _)| *k == key) {
            Some(index) => index,
            None if folders.len() < MAX_SAVE_SETS => {
                folders.push((key, Vec::new()));
                folders.len() - 1
            }
            None => continue,
        };
        let slots = &mut folders[index].1;
        if slots.len() < MAX_SLOTS && !slots.iter().any(|(n, _)| *n == number) {
            slots.push((number, file));
        }
    }

    let mut budget = Budget(MAX_SNAPSHOT_BYTES);
    let mut seen: Vec<u64> = Vec::new();
    let mut sets: Vec<(SaveSet, u32)> = Vec::new();
    for (key, mut slots) in folders {
        slots.sort_by_key(|(n, _)| *n);
        let mut read: Vec<ReadSlot> = slots
            .iter()
            .filter_map(|(n, file)| read_slot(file, *n, &mut budget))
            .collect();
        if read.is_empty() {
            continue;
        }
        let prints: Vec<u64> = read.iter().map(|s| fingerprint(&s.data)).collect();
        if prints.iter().all(|p| seen.contains(p)) {
            continue;
        }
        seen.extend(prints);
        let mut order: Vec<usize> = (0..read.len()).collect();
        order.sort_by_key(|&i| Reverse((read[i].timestamp, read[i].play_ticks)));
        let newest = read[order[0]].timestamp;
        let current = order.iter().take(MAX_CURRENT_TRIES).find_map(|&i| {
            let blocks = container::Blocks::read(&read[i].data, container::PAYLOAD_VERSION)?;
            save::current(&blocks, read[i].slot.slot)
        });
        let thieves_den = systems
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, file)| read_system(file, &mut budget));
        let set = SaveSet {
            current,
            slots: read.drain(..).map(|s| s.slot).collect(),
            thieves_den,
        };
        sets.push((set, newest));
    }
    sets.sort_by_key(|(set, newest)| (Reverse(set.slots.len()), Reverse(*newest)));
    let document = Document {
        save_sets: sets.into_iter().map(|(set, _)| set).collect(),
    };
    if document.save_sets.is_empty() {
        return None;
    }
    serde_json::to_value(document).ok()
}
