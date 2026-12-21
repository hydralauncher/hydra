mod container;
mod document;
mod metrics;
mod save;

use crate::games::shared::{
    Budget, Groups, add_slot, digits, fingerprint, finish, folder_key, is_new_set, mask_ids,
    newest_first, strip_prefix_ci, strip_suffix_ci,
};
use crate::{Game, SaveFile};
#[cfg(feature = "schemas")]
use document::Document;
use document::{Current, MAX_SLOT_NUMBER, SaveSet, Slot};

pub const GAME: Game = Game {
    slug: "life-is-strange-2",
    contract_version: 1,
    steam_app_ids: &["532210"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_FILES: usize = 1024;
const SLOT_DIGITS: usize = 2;
const MAX_SLOT_FILE_BYTES: u64 = 16 << 20;
const MAX_SNAPSHOT_BYTES: u64 = 64 << 20;
const MAX_INFLATED_TOTAL: usize = 256 << 20;

fn slot_number(file: &SaveFile) -> Option<u32> {
    let stem = strip_suffix_ci(file.file_name(), ".sav")?;
    digits(strip_prefix_ci(stem, "GameSave_Slot")?, SLOT_DIGITS).filter(|&n| n <= MAX_SLOT_NUMBER)
}

#[derive(Clone)]
struct ReadSlot {
    slot: Slot,
    current: Current,
    print: u64,
}

struct Limits {
    files: Budget,
    inflated: usize,
}

fn read_slot(
    file: &SaveFile,
    number: u32,
    limits: &mut Limits,
    read: &[ReadSlot],
) -> Option<ReadSlot> {
    let bytes = limits.files.read(file, MAX_SLOT_FILE_BYTES)?;
    let print = fingerprint(&bytes);
    let mut found = match read.iter().find(|slot| slot.print == print) {
        Some(copy) => copy.clone(),
        None => {
            let save = container::open(&bytes, &mut limits.inflated)?;
            let (slot, current) = save::read(&save)?;
            ReadSlot {
                slot,
                current,
                print,
            }
        }
    };
    found.slot.file = mask_ids(&file.relative_path);
    found.slot.slot = number;
    found.slot.saved_at_ms = file.modified_at_ms;
    found.current.slot = number;
    Some(found)
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut groups: Groups<u32, &SaveFile> = Vec::new();
    for file in files.iter().take(MAX_FILES) {
        if let Some(number) = slot_number(file) {
            let key = folder_key(file, file.parent_dir());
            add_slot(&mut groups, key, number, file);
        }
    }

    let mut limits = Limits {
        files: Budget(MAX_SNAPSHOT_BYTES),
        inflated: MAX_INFLATED_TOTAL,
    };
    let mut seen: Vec<u64> = Vec::new();
    let mut sets = Vec::new();
    for (_, mut slots) in groups {
        slots.sort_by_key(|(number, _)| *number);
        let mut read: Vec<ReadSlot> = Vec::new();
        for (number, file) in slots {
            let slot = read_slot(file, number, &mut limits, &read);
            read.extend(slot);
        }
        let prints: Vec<u64> = read.iter().map(|s| s.print).collect();
        if read.is_empty() || !is_new_set(&mut seen, &prints) {
            continue;
        }
        let newest = newest_first(read.len(), |i| {
            let slot = &read[i].slot;
            (slot.saved_at_ms, &slot.saved_on, slot.play_time_seconds)
        })[0];
        let saved_at = read[newest].slot.saved_at_ms.unwrap_or(0);
        let current = read[newest].current.clone();
        let slots = read.into_iter().map(|s| s.slot).collect();
        sets.push(SaveSet::ranked(Some(current), slots, saved_at));
    }
    finish(sets)
}

#[cfg(test)]
mod tests {
    use miniz_oxide::deflate::compress_to_vec_zlib;

    use super::*;
    use crate::games::shared::test_bytes::assert_cuts_never_parse;
    use crate::games::shared::test_gvas::{int, map, name, structs, structure, text};

    const RAW_PATH: &str = "<winDocuments>/My Games/Life is Strange 2/Saved/SaveGames";
    const OBJECT_VERSION: u32 = 513;
    const COMPRESSION: u8 = 6;

    fn file(path: &str, bytes: &[u8]) -> SaveFile {
        SaveFile::from_bytes(RAW_PATH, path, bytes.to_vec())
    }

    fn seal(class: &[u8], properties: &[u8]) -> Vec<u8> {
        let mut content = container::CONTENT_MAGIC.to_vec();
        content.extend([0; container::CONTENT_VERSION_BYTES]);
        content.extend(properties);
        let mut out = container::MAGIC.to_vec();
        out.extend([0; 4]);
        out.extend(OBJECT_VERSION.to_le_bytes());
        out.extend([0; container::ENGINE_BYTES]);
        text(&mut out, "++UE4");
        out.extend((class.len() as u32).to_le_bytes());
        out.extend(class);
        out.extend((content.len() as u32).to_le_bytes());
        out.extend(compress_to_vec_zlib(&content, COMPRESSION));
        out
    }

    fn section(seconds: f32, looked: i32, opened: i32) -> Vec<u8> {
        let mut out = Vec::new();
        let opened = (
            "ELIS2MetricsCounters::OpenDiary",
            opened.to_le_bytes().to_vec(),
        );
        map(&mut out, "Counters", "IntProperty", &[opened]);
        let time = (
            "ELIS2MetricsTimeCounters::PauseExcluded",
            seconds.to_le_bytes().to_vec(),
        );
        map(&mut out, "TimeCounters", "FloatProperty", &[time]);
        let mut look = Vec::new();
        int(&mut look, "Total", 0, looked);
        int(&mut look, "Unique", 0, 1);
        text(&mut look, "None");
        let look = ("Look", look);
        map(&mut out, "InteractionCounters", "StructProperty", &[look]);
        text(&mut out, "None");
        out
    }

    fn state(scene: &str, episode: &str, section: Vec<u8>) -> Vec<u8> {
        let mut out = Vec::new();
        name(&mut out, "SubContextId", scene);
        name(&mut out, "CheckpointName", "StartSubContext");
        let mut metrics = Vec::new();
        let sections = [(episode, section)];
        map(
            &mut metrics,
            "MetricsBySection",
            "StructProperty",
            &sections,
        );
        structure(&mut out, "MetricsSaveData", &metrics);
        let mut inventory = Vec::new();
        let items = ["E5_2A_HDMComics"];
        structs(&mut inventory, "BackPackItems", &items, |out, item| {
            name(out, "PickupID", item);
            int(out, "Quantity", 0, 2);
        });
        let mut player = Vec::new();
        structure(&mut player, "PlayerInventorySaveData", &inventory);
        structure(&mut out, "PlayerSaveData", &player);
        let mut pictures = Vec::new();
        let seen = ["SP_E1_7A_Inside_HalloweenParty"];
        structs(&mut pictures, "AllShowPictureIDSeen", &seen, |out, id| {
            let mut picture = Vec::new();
            name(&mut picture, "Name", id);
            structure(out, "ShowPictureID", &picture);
        });
        structure(&mut out, "ShowPicturesSaveData", &pictures);
        out
    }

    fn slot_save() -> Vec<u8> {
        let mut out = Vec::new();
        let mut header = Vec::new();
        int(&mut header, "EpisodeNumber", 0, 2);
        name(&mut header, "SubContextId", "E2_1A");
        structure(&mut out, "HeaderSaveData", &header);
        let now = state("E2_1A", "E2", section(40.0, 5, 1));
        structure(&mut out, "CurrentSubContextSaveData", &now);
        let past = [
            ("E1_1A", section(10.0, 3, 2)),
            ("E1_2A", section(100.0, 30, 4)),
        ];
        structs(
            &mut out,
            "CheckpointHistory",
            &past,
            |out, (scene, section)| {
                out.extend(state(scene, "E1", section.clone()));
            },
        );
        text(&mut out, "None");
        out.extend([0; 4]);
        seal(container::SAVE_CLASS, &out)
    }

    #[test]
    fn recognises_slot_files() {
        let number = |path: &str| slot_number(&file(path, &[]));
        assert_eq!(number("SaveGames/GameSave_Slot3.sav"), Some(3));
        assert_eq!(number("SettingsSave_Slot3.sav"), None);
    }

    #[test]
    fn adds_up_the_last_counters_of_each_episode() {
        let save = slot_save();
        let files = [
            file("GameSave_Slot0.sav", &save),
            file("GameSave_Slot1.sav", &save),
        ];
        let parsed = parse(&files).expect("save parses");
        let set = &parsed["saveSets"][0];
        assert_eq!(set["slots"].as_array().map(Vec::len), Some(2));
        assert_eq!(set["slots"][1]["slot"], 1);
        let current = &set["current"];
        assert_eq!(current["playTimeSeconds"], 140);
        assert_eq!(current["episodes"][0]["playTimeSeconds"], 100);
        assert_eq!(current["totals"]["looked"]["total"], 35);
        assert_eq!(current["totals"]["journalOpened"], 5);
        assert_eq!(current["checkpoints"].as_array().map(Vec::len), Some(3));
        assert_eq!(current["seanItems"][0]["name"], "HDM Comics");
        assert_eq!(current["documents"][0]["name"], "Inside Halloween Party");
        assert_eq!(current["documents"][0]["episode"], 1);
        assert!(current.get("ending").is_none());
    }

    #[test]
    fn rejects_other_classes_and_cut_files() {
        let reads = |bytes: &[u8]| parse(&[file("GameSave_Slot0.sav", bytes)]).is_some();
        assert!(!reads(&seal(b"LIS2SettingsSaveData\0", &[])));
        let save = slot_save();
        assert!(reads(&save));
        assert_cuts_never_parse(&save, save.len(), reads);
    }
}
