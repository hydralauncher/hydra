mod document;
mod save;
mod tables;

use crate::formats::gvas;
use crate::games::atlus::{
    Budget, Groups, add_slot, digits, fingerprint, finish, folder_key, is_new_set, mask_ids,
    newest_first, strip_prefix_ci, strip_suffix_ci,
};
use crate::{Game, SaveFile};
#[cfg(feature = "schemas")]
use document::Document;
use document::{Current, MAX_PLAY_TIME_SECONDS, MAX_SLOT_NUMBER, SaveSet, Slot};

pub const GAME: Game = Game {
    slug: "persona-3-reload",
    contract_version: 1,
    steam_app_ids: &["2161700"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_FILES: usize = 1024;
const SLOT_DIGITS: usize = 4;
const MAX_SLOT_FILE_BYTES: u64 = 4 << 20;
const MAX_SNAPSHOT_BYTES: u64 = 128 << 20;
const MAX_CURRENT_TRIES: usize = 3;
const TICKS_PER_SECOND: u32 = 30;

fn slot_number(file: &SaveFile) -> Option<u32> {
    let stem = strip_suffix_ci(file.file_name(), ".sav")?;
    digits(strip_prefix_ci(stem, "SaveData")?, SLOT_DIGITS).filter(|&n| n <= MAX_SLOT_NUMBER)
}

struct ReadSlot {
    slot: Slot,
    words: Option<Vec<u32>>,
    play_ticks: u32,
    print: u64,
}

fn read_slot(file: &SaveFile, number: u32, budget: &mut Budget) -> Option<ReadSlot> {
    let mut raw = budget.read(file, MAX_SLOT_FILE_BYTES)?;
    save::decrypt(&mut raw);
    let game = gvas::parse(&raw).filter(|game| game.complete)?;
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
        words: save::words(&game),
        play_ticks: header.play_ticks,
        print: fingerprint(&raw),
    })
}

fn current(read: &ReadSlot) -> Option<Current> {
    let blocks = save::Blocks::read(read.words.as_deref()?)?;
    save::current(&blocks, read.slot.slot, read.slot.story)
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut groups: Groups<u32, &SaveFile> = Vec::new();
    for file in files.iter().take(MAX_FILES) {
        if let Some(number) = slot_number(file) {
            let key = folder_key(file, file.parent_dir());
            add_slot(&mut groups, key, number, file);
        }
    }

    let mut budget = Budget(MAX_SNAPSHOT_BYTES);
    let mut seen: Vec<u64> = Vec::new();
    let mut sets = Vec::new();
    for (_, mut slots) in groups {
        slots.sort_by_key(|(n, _)| *n);
        let read: Vec<ReadSlot> = slots
            .iter()
            .filter_map(|&(n, file)| read_slot(file, n, &mut budget))
            .collect();
        let prints: Vec<u64> = read.iter().map(|s| s.print).collect();
        if read.is_empty() || !is_new_set(&mut seen, &prints) {
            continue;
        }
        let order = newest_first(read.len(), |i| {
            (read[i].slot.saved_at_ms, read[i].play_ticks)
        });
        let newest = read[order[0]].slot.saved_at_ms.unwrap_or(0);
        let current = order
            .iter()
            .take(MAX_CURRENT_TRIES)
            .find_map(|&i| current(&read[i]));
        let slots = read.into_iter().map(|s| s.slot).collect();
        sets.push(SaveSet::ranked(current, slots, newest));
    }
    finish(sets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::atlus::test_bytes::assert_cuts_never_parse;

    const RAW_PATH: &str = "<winAppData>/../Local/Persona3Reload/Saved/SaveGames/<storeUserId>";

    fn file(path: &str, bytes: &[u8]) -> SaveFile {
        SaveFile::from_bytes(RAW_PATH, path, bytes.to_vec())
    }

    #[test]
    fn recognises_slot_files() {
        let number = |path: &str| slot_number(&file(path, &[]));
        assert_eq!(number("SaveData0001.sav"), Some(1));
        assert_eq!(number("SaveData0123.sav"), Some(123));
        assert_eq!(number("SaveData.sav"), None);
        assert_eq!(number("SaveData0001.sav.bak"), None);
        assert_eq!(number("SystemData.sav"), None);
    }

    fn text(out: &mut Vec<u8>, value: &str) {
        out.extend((value.len() as u32 + 1).to_le_bytes());
        out.extend(value.as_bytes());
        out.push(0);
    }

    fn int(out: &mut Vec<u8>, name: &str, index: u32, value: u32) {
        text(out, name);
        text(out, "IntProperty");
        out.extend(4u32.to_le_bytes());
        out.extend(index.to_le_bytes());
        out.push(0);
        out.extend(value.to_le_bytes());
    }

    fn save_file(level: u32, money: u32) -> Vec<u8> {
        let mut out = b"GVAS".to_vec();
        out.extend(2u32.to_le_bytes());
        out.extend(522u32.to_le_bytes());
        out.extend([0; 10]);
        text(&mut out, "++UE4");
        out.extend([0; 8]);
        text(&mut out, "/Script/xrd777.UMyMainSaveGame");
        let mut fields = Vec::new();
        int(&mut fields, "PlayerLevel", 0, level);
        text(&mut fields, "None");
        text(&mut out, "SaveDataHeadder");
        text(&mut out, "StructProperty");
        out.extend((fields.len() as u32).to_le_bytes());
        out.extend(0u32.to_le_bytes());
        text(&mut out, "SaveDataHeadder");
        out.extend([0; 17]);
        out.extend(fields);
        let mut words = vec![0, 0x10052, 0, 4, money, 0x10100, 0, 0x2c0];
        let unit = words.len();
        words.resize(unit + 0x2c0 / 4, 0);
        words[unit + 2] = 1;
        for (index, &word) in words.iter().enumerate().filter(|(_, word)| **word != 0) {
            int(&mut out, "SaveDataArea", index as u32, word);
        }
        int(&mut out, "SaveDataArea", words.len() as u32, 0xf0f0_f0f0);
        text(&mut out, "None");
        out
    }

    #[test]
    fn reads_a_slot_and_its_current_save() {
        let full = save_file(45, 98_765);
        let parsed = parse(&[file("SaveData0001.sav", &full)]).expect("save parses");
        let set = &parsed["saveSets"][0];
        assert_eq!(set["slots"][0]["level"], 45);
        assert_eq!(set["current"]["money"], 98_765);
        assert_eq!(set["current"]["party"][0]["member"], "protagonist");
    }

    #[test]
    fn broken_or_truncated_saves_are_rejected() {
        let mut broken = b"GVAS".to_vec();
        broken.resize(256, 0);
        assert!(parse(&[file("SaveData0001.sav", &broken)]).is_none());
        let full = save_file(45, 98_765);
        assert_cuts_never_parse(&full, full.len(), |bytes| {
            parse(&[file("SaveData0001.sav", bytes)]).is_some()
        });
    }
}
