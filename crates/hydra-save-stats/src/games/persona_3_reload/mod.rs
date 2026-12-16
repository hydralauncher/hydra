mod document;
mod save;
mod tables;

use std::cmp::Reverse;

use crate::formats::gvas;
use crate::games::atlus::{
    Budget, FolderKey, digits, fingerprint, folder_key, mask_ids, strip_prefix_ci, strip_suffix_ci,
};
use crate::{Game, SaveFile};
use document::*;

pub const GAME: Game = Game {
    slug: "persona-3-reload",
    contract_version: 1,
    steam_app_ids: &["2161700"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_FILES: usize = 1024;
const MAX_SLOT_FILE_BYTES: u64 = 4 << 20;
const MAX_SNAPSHOT_BYTES: u64 = 128 << 20;
const MAX_CURRENT_TRIES: usize = 3;
const TICKS_PER_SECOND: u32 = 30;

fn slot_number(file: &SaveFile) -> Option<u32> {
    let stem = strip_suffix_ci(file.file_name(), ".sav")?;
    digits(strip_prefix_ci(stem, "SaveData")?, 4).filter(|&n| n <= MAX_SLOT_NUMBER)
}

struct ReadSlot {
    slot: Slot,
    file: usize,
    play_ticks: u32,
    print: u64,
}

fn open(file: &SaveFile, budget: &mut Budget) -> Option<(gvas::SaveGame, u64)> {
    let mut raw = budget.read(file, MAX_SLOT_FILE_BYTES)?;
    save::decrypt(&mut raw);
    let print = fingerprint(&raw);
    Some((gvas::parse(&raw)?, print))
}

fn read_slot(file: &SaveFile, index: usize, number: u32, budget: &mut Budget) -> Option<ReadSlot> {
    let (game, print) = open(file, budget)?;
    let header = save::header(&game)?;
    let slot = Slot {
        file: mask_ids(&file.relative_path),
        slot: number,
        story: header.story,
        saved_at_ms: file.modified_at_ms,
        play_time_seconds: u64::from(header.play_ticks / TICKS_PER_SECOND)
            .min(MAX_PLAY_TIME_SECONDS),
        date: header.date,
        moon_age: header.moon_age,
        difficulty: header.difficulty,
        level: header.level,
        cleared: header.cleared,
        first_name: header.first_name,
        last_name: header.last_name,
    };
    Some(ReadSlot {
        slot,
        file: index,
        play_ticks: header.play_ticks,
        print,
    })
}

fn current(file: &SaveFile, slot: &Slot, budget: &mut Budget) -> Option<Current> {
    let (game, _) = open(file, budget)?;
    let words = save::words(&game)?;
    let blocks = save::Blocks::read(&words)?;
    save::current(&blocks, slot.slot, slot.story)
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut folders: Vec<(FolderKey, Vec<(u32, usize)>)> = Vec::new();
    for (index, file) in files.iter().enumerate().take(MAX_FILES) {
        let Some(number) = slot_number(file) else {
            continue;
        };
        let key = folder_key(file);
        let at = match folders.iter().position(|(k, _)| *k == key) {
            Some(at) => at,
            None if folders.len() < MAX_SAVE_SETS => {
                folders.push((key, Vec::new()));
                folders.len() - 1
            }
            None => continue,
        };
        let slots = &mut folders[at].1;
        if slots.len() < MAX_SLOTS && !slots.iter().any(|(n, _)| *n == number) {
            slots.push((number, index));
        }
    }

    let mut budget = Budget(MAX_SNAPSHOT_BYTES);
    let mut seen: Vec<u64> = Vec::new();
    let mut sets: Vec<(SaveSet, i64)> = Vec::new();
    for (_, mut slots) in folders {
        slots.sort_by_key(|(n, _)| *n);
        let read: Vec<ReadSlot> = slots
            .iter()
            .filter_map(|&(n, i)| read_slot(&files[i], i, n, &mut budget))
            .collect();
        if read.is_empty() {
            continue;
        }
        if read.iter().all(|s| seen.contains(&s.print)) {
            continue;
        }
        seen.extend(read.iter().map(|s| s.print));
        let mut order: Vec<usize> = (0..read.len()).collect();
        order.sort_by_key(|&i| Reverse((read[i].slot.saved_at_ms, read[i].play_ticks)));
        let newest = read[order[0]].slot.saved_at_ms.unwrap_or(0);
        let current = order
            .iter()
            .take(MAX_CURRENT_TRIES)
            .find_map(|&i| current(&files[read[i].file], &read[i].slot, &mut budget));
        let set = SaveSet {
            current,
            slots: read.into_iter().map(|s| s.slot).collect(),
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
