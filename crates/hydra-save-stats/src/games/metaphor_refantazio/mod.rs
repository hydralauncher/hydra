mod document;
mod save;
mod tables;

use std::cmp::Reverse;

use crate::games::atlus::{
    Budget, FolderKey, digits, fingerprint, folder_key, mask_ids, strip_prefix_ci, strip_suffix_ci,
};
use crate::{Game, SaveFile};
use document::*;

pub const GAME: Game = Game {
    slug: "metaphor-refantazio",
    contract_version: 1,
    steam_app_ids: &["2679460"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_FILES: usize = 1024;
const MAX_HEAD_BYTES: u64 = 1 << 20;
const MAX_SNAPSHOT_BYTES: u64 = 128 << 20;
const MAX_CURRENT_TRIES: usize = 3;

fn slot_number(file: &SaveFile) -> Option<(u32, bool)> {
    let stem = strip_suffix_ci(file.file_name(), ".sav")?;
    let stem = strip_prefix_ci(stem, "save")?;
    let (number, demo) = match strip_prefix_ci(stem, "_demo") {
        Some(number) => (number, true),
        None => (stem, false),
    };
    digits(number, 4)
        .filter(|&n| n <= MAX_SLOT_NUMBER)
        .map(|n| (n, demo))
}

type Candidate<'a> = (u32, bool, &'a SaveFile);

struct ReadSlot {
    slot: Slot,
    bytes: Vec<u8>,
}

fn read_slot(file: &SaveFile, number: u32, demo: bool, budget: &mut Budget) -> Option<ReadSlot> {
    let bytes = budget.read_head(file, MAX_HEAD_BYTES)?;
    let header = save::header(&bytes)?;
    let blocks = save::Blocks::read(&bytes)?;
    let slot = Slot {
        file: mask_ids(&file.relative_path),
        slot: number,
        demo,
        saved_at_ms: file.modified_at_ms,
        play_time_seconds: u64::from(header.play_seconds).min(MAX_PLAY_TIME_SECONDS),
        date: header.date,
        name: header.name,
        level: save::protagonist_level(&blocks),
    };
    Some(ReadSlot { slot, bytes })
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut folders: Vec<(FolderKey, Vec<Candidate>)> = Vec::new();
    for file in files.iter().take(MAX_FILES) {
        let Some((number, demo)) = slot_number(file) else {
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
        if slots.len() < MAX_SLOTS && !slots.iter().any(|(n, d, _)| *n == number && *d == demo) {
            slots.push((number, demo, file));
        }
    }

    let mut budget = Budget(MAX_SNAPSHOT_BYTES);
    let mut seen: Vec<u64> = Vec::new();
    let mut sets: Vec<(SaveSet, i64)> = Vec::new();
    for (_, mut slots) in folders {
        slots.sort_by_key(|(n, demo, _)| (*demo, *n));
        let read: Vec<ReadSlot> = slots
            .iter()
            .filter_map(|&(n, demo, file)| read_slot(file, n, demo, &mut budget))
            .collect();
        if read.is_empty() {
            continue;
        }
        let prints: Vec<u64> = read.iter().map(|s| fingerprint(&s.bytes)).collect();
        if prints.iter().all(|p| seen.contains(p)) {
            continue;
        }
        seen.extend(prints);
        let mut order: Vec<usize> = (0..read.len()).collect();
        order.sort_by_key(|&i| {
            let s = &read[i].slot;
            Reverse((!s.demo, s.saved_at_ms, s.play_time_seconds))
        });
        let newest = read[order[0]].slot.saved_at_ms.unwrap_or(0);
        let current = order.iter().take(MAX_CURRENT_TRIES).find_map(|&i| {
            let blocks = save::Blocks::read(&read[i].bytes)?;
            save::current(&blocks, read[i].slot.slot, read[i].slot.demo)
        });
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
