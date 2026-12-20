mod container;
mod document;
mod records;
mod save;
mod tables;

use crate::bytes::{u16_le, u32_le};
use crate::games::atlus::clean_text;
use crate::games::shared::{
    Budget, FolderKey, Groups, add_slot, digits, fingerprint, finish, folder_key, is_new_set,
    mask_ids, newest_first, parent, strip_prefix_ci,
};
use crate::{Game, SaveFile};
#[cfg(feature = "schemas")]
use document::Document;
use document::{
    MAX_LEVEL, MAX_PLAY_TIME_SECONDS, MAX_SAVE_SETS, MAX_SLOT_NUMBER, MAX_TEXT, SaveSet, Slot,
    ThievesDen,
};

pub const GAME: Game = Game {
    slug: "persona-5-royal",
    contract_version: 1,
    steam_app_ids: &["1687950"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_FILES: usize = 1024;
const SLOT_DIGITS: usize = 2;
const MAX_SLOT_FILE_BYTES: u64 = 1 << 20;
const MAX_SNAPSHOT_BYTES: u64 = 64 << 20;
const MAX_CURRENT_TRIES: usize = 3;
const TICKS_PER_SECOND: u32 = 30;
const SYSTEM_FILE: &str = "SYSTEM.DAT";
const MAX_SYSTEM_FILE_BYTES: u64 = 256 << 10;
const MAX_DESCRIPTION_CHARS: usize = 256;

fn slot_number(file: &SaveFile) -> Option<u32> {
    if !file.file_name().eq_ignore_ascii_case("DATA.DAT") {
        return None;
    }
    let dir = file.parent_dir().rsplit('/').next()?;
    digits(strip_prefix_ci(dir, "DATA")?, SLOT_DIGITS).filter(|&n| n <= MAX_SLOT_NUMBER)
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
    let location = clean_text(first_line, MAX_DESCRIPTION_CHARS)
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

fn read_system(raw: &[u8]) -> Option<ThievesDen> {
    let opened = container::open(raw, 0)?;
    let blocks = container::Blocks::read(&opened.data, container::SYSTEM_VERSION)?;
    save::thieves_den(&blocks)
}

fn is_system(file: &SaveFile) -> bool {
    file.file_name().eq_ignore_ascii_case(SYSTEM_FILE)
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut groups: Groups<u32, &SaveFile> = Vec::new();
    let mut systems: Vec<(FolderKey, &SaveFile)> = Vec::new();
    for file in files.iter().take(MAX_FILES) {
        if is_system(file) {
            let key = folder_key(file, parent(file.parent_dir()));
            if systems.len() < MAX_SAVE_SETS && !systems.iter().any(|(k, _)| *k == key) {
                systems.push((key, file));
            }
        } else if let Some(number) = slot_number(file) {
            let key = folder_key(file, parent(file.parent_dir()));
            add_slot(&mut groups, key, number, file);
        }
    }

    let mut budget = Budget(MAX_SNAPSHOT_BYTES);
    let mut seen: Vec<u64> = Vec::new();
    let mut sets = Vec::new();
    for (key, mut slots) in groups {
        slots.sort_by_key(|(n, _)| *n);
        let read: Vec<ReadSlot> = slots
            .iter()
            .filter_map(|(n, file)| read_slot(file, *n, &mut budget))
            .collect();
        let system = systems
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, file)| budget.read(file, MAX_SYSTEM_FILE_BYTES));
        let mut prints: Vec<u64> = read.iter().map(|s| fingerprint(&s.data)).collect();
        prints.extend(system.as_deref().map(fingerprint));
        if read.is_empty() || !is_new_set(&mut seen, &prints) {
            continue;
        }
        let order = newest_first(read.len(), |i| (read[i].timestamp, read[i].play_ticks));
        let newest = i64::from(read[order[0]].timestamp);
        let current = order.iter().take(MAX_CURRENT_TRIES).find_map(|&i| {
            let blocks = container::Blocks::read(&read[i].data, container::PAYLOAD_VERSION)?;
            save::current(&blocks, read[i].slot.slot)
        });
        let thieves_den = system.as_deref().and_then(read_system);
        let set = SaveSet {
            current,
            slots: read.into_iter().map(|s| s.slot).collect(),
            thieves_den,
        };
        let count = set.slots.len();
        sets.push((set, count, newest));
    }
    finish(sets)
}

#[cfg(test)]
mod tests {
    use super::container::fixtures::{blocks, container};
    use super::*;
    use crate::games::shared::test_bytes::{assert_cuts_never_parse, put, put_u16, put_u32};

    const RAW_PATH: &str = "<winDocuments>/SEGA/P5R/Steam/<storeUserId>";
    const UNIT_BLOCK: u32 = 0x10001;
    const MONEY_BLOCK: u32 = 0x10013;
    const POINTS_BLOCK: u32 = 0x60002;
    const AWARD_BLOCK: u32 = 0x60006;
    const AWARD_BYTES: usize = 0x2600;
    const UNIT_BYTES: usize = 0x300;
    const MONK_IN_TRAINING: usize = 33;

    fn slot(level: u8) -> Vec<u8> {
        let mut header = vec![0; container::HEADER_LEN];
        put_u32(&mut header, 0, 30 * 3_600);
        put_u16(&mut header, 4, 10);
        header[8] = 2;
        header[9] = level;
        put(&mut header, 0x10, b"Amamiya");
        put(&mut header, 0x50, b"Ren");
        put(&mut header, 0x90, b"4/12 Tue, Leblanc\n");
        let mut unit = vec![0; UNIT_BYTES];
        put_u16(&mut unit, 0x18, u16::from(level));
        put_u16(&mut unit, 0x20, 1);
        let data = blocks(
            container::PAYLOAD_VERSION,
            &[
                (UNIT_BLOCK, unit),
                (MONEY_BLOCK, 54_321u32.to_le_bytes().to_vec()),
            ],
        );
        container(&header, &data, u32::from(level))
    }

    fn system() -> Vec<u8> {
        let mut awards = vec![0; AWARD_BYTES];
        put_u32(&mut awards, 4 * MONK_IN_TRAINING, 5);
        let data = blocks(
            container::SYSTEM_VERSION,
            &[
                (POINTS_BLOCK, 120u32.to_le_bytes().to_vec()),
                (AWARD_BLOCK, awards),
            ],
        );
        container(&[], &data, 0)
    }

    fn file(path: &str, bytes: &[u8]) -> SaveFile {
        SaveFile::from_bytes(RAW_PATH, path, bytes.to_vec())
    }

    #[test]
    fn reads_a_slot_with_its_thieves_den() {
        let parsed = parse(&[
            file("DATA01/DATA.DAT", &slot(42)),
            file("SYSTEM/SYSTEM.DAT", &system()),
        ])
        .expect("save parses");
        let set = &parsed["saveSets"][0];
        let first = &set["slots"][0];
        assert_eq!(first["firstName"], "Ren");
        assert_eq!(first["lastName"], "Amamiya");
        assert_eq!(first["location"], "Leblanc");
        assert_eq!(first["difficulty"], "normal");
        assert_eq!(first["checksumsMatch"], true);
        assert_eq!(set["current"]["money"], 54_321);
        assert_eq!(set["current"]["party"][0]["level"], 42);
        let den = &set["thievesDen"];
        assert_eq!(den["points"], 120);
        let monk = den["awards"]
            .as_array()
            .expect("awards")
            .iter()
            .find(|award| award["id"] == MONK_IN_TRAINING)
            .expect("Monk in Training is listed");
        assert_eq!(monk["category"], "other");
        assert_eq!(monk["progress"], 5);
    }

    #[test]
    fn keeps_accounts_in_one_location_apart() {
        let parsed = parse(&[
            file("A/DATA01/DATA.DAT", &slot(12)),
            file("B/DATA01/DATA.DAT", &slot(77)),
            file("B/DATA02/DATA.DAT", &slot(80)),
            file("B/SYSTEM/SYSTEM.DAT", &system()),
        ])
        .expect("saves parse");
        let sets = parsed["saveSets"].as_array().expect("save sets");
        assert_eq!(sets.len(), 2);
        assert_eq!(sets[0]["slots"][0]["level"], 77);
        assert_eq!(sets[0]["slots"][1]["level"], 80);
        assert!(sets[0]["thievesDen"].is_object());
        assert_eq!(sets[1]["slots"][0]["level"], 12);
        assert!(sets[1]["thievesDen"].is_null());
    }

    #[test]
    fn a_copied_slot_keeps_the_thieves_den_of_its_folder() {
        let parsed = parse(&[
            file("A/DATA01/DATA.DAT", &slot(42)),
            file("B/DATA01/DATA.DAT", &slot(42)),
            file("B/SYSTEM/SYSTEM.DAT", &system()),
        ])
        .expect("saves parse");
        let sets = parsed["saveSets"].as_array().expect("save sets");
        assert!(sets.iter().any(|set| set["thievesDen"].is_object()));
    }

    #[test]
    fn truncated_saves_are_rejected() {
        let full = slot(42);
        assert_cuts_never_parse(&full, full.len(), |bytes| {
            parse(&[file("DATA01/DATA.DAT", bytes)]).is_some()
        });
    }
}
