mod document;
mod save;
mod tables;

use crate::games::shared::{
    Budget, Groups, add_slot, digits, fingerprint, finish, folder_key, is_new_set, mask_ids,
    newest_first, strip_prefix_ci, strip_suffix_ci,
};
use crate::{Game, SaveFile};
#[cfg(feature = "schemas")]
use document::Document;
use document::{MAX_PLAY_TIME_SECONDS, MAX_SLOT_NUMBER, SaveSet, Slot};

pub const GAME: Game = Game {
    slug: "metaphor-refantazio",
    contract_version: 1,
    steam_app_ids: &["2679460"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_FILES: usize = 1024;
const SLOT_DIGITS: usize = 4;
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
    digits(number, SLOT_DIGITS)
        .filter(|&n| n <= MAX_SLOT_NUMBER)
        .map(|n| (n, demo))
}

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
    let mut groups: Groups<(bool, u32), &SaveFile> = Vec::new();
    for file in files.iter().take(MAX_FILES) {
        if let Some((number, demo)) = slot_number(file) {
            let key = folder_key(file, file.parent_dir());
            add_slot(&mut groups, key, (demo, number), file);
        }
    }

    let mut budget = Budget(MAX_SNAPSHOT_BYTES);
    let mut seen: Vec<u64> = Vec::new();
    let mut sets = Vec::new();
    for (_, mut slots) in groups {
        slots.sort_by_key(|(key, _)| *key);
        let read: Vec<ReadSlot> = slots
            .iter()
            .filter_map(|&((demo, n), file)| read_slot(file, n, demo, &mut budget))
            .collect();
        let prints: Vec<u64> = read.iter().map(|s| fingerprint(&s.bytes)).collect();
        if read.is_empty() || !is_new_set(&mut seen, &prints) {
            continue;
        }
        let order = newest_first(read.len(), |i| {
            let s = &read[i].slot;
            (!s.demo, s.saved_at_ms, s.play_time_seconds)
        });
        let newest = read[order[0]].slot.saved_at_ms.unwrap_or(0);
        let current = order.iter().take(MAX_CURRENT_TRIES).find_map(|&i| {
            let blocks = save::Blocks::read(&read[i].bytes)?;
            save::current(&blocks, read[i].slot.slot, read[i].slot.demo)
        });
        let slots = read.into_iter().map(|s| s.slot).collect();
        sets.push(SaveSet::ranked(current, slots, newest));
    }
    finish(sets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::shared::test_bytes::{assert_cuts_never_parse, put, put_u16, put_u32};

    const RAW_PATH: &str = "<winAppData>/SEGA/METAPHOR/Steam/<storeUserId>";
    const BLOCKS_START: usize = 0x228;
    const CHARACTER_SIZE: usize = 5800;
    const ARCHETYPE_LIST: usize = 0x94;
    const ARCHETYPE_SIZE: usize = 0x5c;
    const SEEKER: u32 = 1;
    const MAGIC_SEEKER: u32 = 2;
    const QUEST_SIZE: usize = 24;
    const QUESTS: usize = 135;
    const COUNTERS: usize = 256;
    const BOUNTY_QUEST: usize = 10;
    const QUEST_COMPLETED: u16 = 4;
    const DIFFICULTY_NORMAL: u32 = 2;
    const FLAG_BYTES: usize = 0x798;
    const ENEMIES: usize = 800;
    const GOBORN: usize = 16;
    const GELATINOS: usize = 188;
    const UNKNOWN_ENEMY: usize = 799;

    fn block(out: &mut Vec<u8>, tag: u16, data: &[u8]) {
        let at = out.len();
        put_u16(out, at, tag);
        put_u16(out, at + 2, 1);
        put_u32(out, at + 4, data.len() as u32);
        out.extend_from_slice(data);
    }

    fn save(level: u32) -> Vec<u8> {
        let mut out = vec![0; BLOCKS_START];
        put_u32(&mut out, 0x08, 10);
        put_u32(&mut out, 0x54, 3_600);
        for (i, ch) in "Will".chars().enumerate() {
            put_u32(&mut out, 0x5c + 4 * i, ch as u32);
        }
        let mut characters = vec![0; 2 * CHARACTER_SIZE];
        put_u32(&mut characters, CHARACTER_SIZE + 0x08, 1);
        put_u32(&mut characters, CHARACTER_SIZE + 0x20, level);
        put(
            &mut characters,
            CHARACTER_SIZE + 0x2a,
            &[10, 11, 12, 13, 14],
        );
        let list = CHARACTER_SIZE + ARCHETYPE_LIST;
        for (i, (id, rank)) in [(SEEKER, 20), (MAGIC_SEEKER, 1)].into_iter().enumerate() {
            put_u32(&mut characters, list + ARCHETYPE_SIZE * i + 8, id);
            put_u32(&mut characters, list + ARCHETYPE_SIZE * i + 12, rank);
        }
        put_u32(&mut characters, list, 1);
        block(&mut out, 2, &characters);
        block(&mut out, 5, &12_345u32.to_le_bytes());
        let mut counters = vec![0; 4 * COUNTERS];
        put_u32(&mut counters, 4 * 2, 500);
        put_u32(&mut counters, 4 * 44, DIFFICULTY_NORMAL);
        block(&mut out, 1, &counters);
        let mut quests = vec![0; QUEST_SIZE * QUESTS];
        put_u16(&mut quests, QUEST_SIZE * BOUNTY_QUEST, QUEST_COMPLETED);
        block(&mut out, 13, &quests);
        let mut flags = vec![0; FLAG_BYTES];
        for index in [2366, 7030, 7043] {
            flags[index / 8] |= 1 << (index % 8);
        }
        block(&mut out, 0, &flags);
        let mut kills = vec![0; ENEMIES];
        kills[GOBORN] = 3;
        kills[GELATINOS] = 70;
        kills[UNKNOWN_ENEMY] = 9;
        block(&mut out, 8, &kills);
        out
    }

    fn file(path: &str, bytes: &[u8]) -> SaveFile {
        SaveFile::from_bytes(RAW_PATH, path, bytes.to_vec())
    }

    #[test]
    fn reads_a_slot_and_its_progress() {
        let parsed = parse(&[file("save0001.sav", &save(30))]).expect("save parses");
        let set = &parsed["saveSets"][0];
        assert_eq!(set["slots"][0]["name"], "Will");
        assert_eq!(set["slots"][0]["level"], 30);
        assert_eq!(set["slots"][0]["date"]["dayIndex"], 10);
        let current = &set["current"];
        assert_eq!(current["money"], 12_345);
        assert_eq!(current["mag"], 500);
        assert_eq!(current["difficulty"], "normal");
        assert_eq!(current["party"][0]["stats"]["luck"], 14);
        assert_eq!(
            current["party"][0]["equippedArchetype"],
            serde_json::json!({ "id": MAGIC_SEEKER, "name": "Magic Seeker", "rank": 1 })
        );
        let bounty = &current["quests"][0];
        assert_eq!(bounty["id"], BOUNTY_QUEST);
        assert_eq!(bounty["kind"], "bounty");
        assert_eq!(bounty["status"], "completed");
        assert!(bounty["bountyTarget"].is_string());
        assert_eq!(current["openingElement"], "ice");
        assert_eq!(current["milestones"]["scenicViewsSeen"], 2);
        assert_eq!(
            current["enemyKills"],
            serde_json::json!([
                { "id": GELATINOS, "name": "Gelatinos", "count": 70 },
                { "id": GOBORN, "name": "Goborn", "count": 3 },
            ])
        );
    }

    #[test]
    fn keeps_accounts_in_one_location_apart() {
        let parsed = parse(&[
            file("A/save0001.sav", &save(12)),
            file("B/save0001.sav", &save(77)),
            file("B/save0002.sav", &save(80)),
        ])
        .expect("saves parse");
        let sets = parsed["saveSets"].as_array().expect("save sets");
        assert_eq!(sets.len(), 2);
        let levels = |set: &serde_json::Value| -> Vec<u64> {
            set["slots"]
                .as_array()
                .expect("slots")
                .iter()
                .filter_map(|slot| slot["level"].as_u64())
                .collect()
        };
        assert_eq!(levels(&sets[0]), [77, 80]);
        assert_eq!(levels(&sets[1]), [12]);
    }

    #[test]
    fn truncated_saves_are_rejected() {
        let full = save(30);
        assert_cuts_never_parse(&full, BLOCKS_START + 8 + 2 * CHARACTER_SIZE, |bytes| {
            parse(&[file("save0001.sav", bytes)]).is_some()
        });
    }
}
