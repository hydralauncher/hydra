mod container;
mod document;
mod save;
mod tables;

use serde_json::Value;

use crate::games::shared::{
    Budget, Groups, add_slot, fingerprint, finish, folder_key, is_new_set, mask_ids, newest_first,
    parent,
};
use crate::{Game, SaveFile};
#[cfg(feature = "schemas")]
use document::Document;
use document::{SaveSet, Slot};

pub const GAME: Game = Game {
    slug: "life-is-strange-before-the-storm-remastered",
    contract_version: 1,
    steam_app_ids: &["1265930"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const DATA_FILE: &str = "Data.Save";
const HEADER_FILE: &str = "Header.Save";
const MAX_FILES: usize = 1024;
const MAX_DATA_BYTES: u64 = 16 << 20;
const MAX_HEADER_BYTES: u64 = 1 << 20;
const MAX_SNAPSHOT_BYTES: u64 = 64 << 20;

struct ReadSlot {
    slot: Slot,
    state: Value,
    header: Option<Value>,
    print: u64,
}

fn read_slot(file: &SaveFile, files: &[SaveFile], budget: &mut Budget) -> Option<ReadSlot> {
    let bytes = budget.read(file, MAX_DATA_BYTES)?;
    let state = container::open(&bytes).filter(save::is_game_state)?;
    let header = files
        .iter()
        .take(MAX_FILES)
        .find(|other| {
            other.file_name().eq_ignore_ascii_case(HEADER_FILE)
                && folder_key(other, other.parent_dir()) == folder_key(file, file.parent_dir())
        })
        .and_then(|header| budget.read(header, MAX_HEADER_BYTES));
    let print = fingerprint(&[bytes.as_slice(), header.as_deref().unwrap_or_default()].concat());
    let header = header.and_then(|header| container::open(&header));
    let path = mask_ids(&file.relative_path);
    Some(ReadSlot {
        slot: save::slot(&state, header.as_ref(), path, file.modified_at_ms),
        state,
        header,
        print,
    })
}

fn parse(files: &[SaveFile]) -> Option<Value> {
    let mut groups: Groups<&str, &SaveFile> = Vec::new();
    for file in files.iter().take(MAX_FILES) {
        if file.file_name().eq_ignore_ascii_case(DATA_FILE) {
            let folder = file.parent_dir();
            add_slot(&mut groups, folder_key(file, parent(folder)), folder, file);
        }
    }

    let mut budget = Budget(MAX_SNAPSHOT_BYTES);
    let mut seen: Vec<u64> = Vec::new();
    let mut sets = Vec::new();
    for (_, mut slots) in groups {
        slots.sort_by_key(|(folder, _)| *folder);
        let read: Vec<ReadSlot> = slots
            .iter()
            .filter_map(|(_, file)| read_slot(file, files, &mut budget))
            .collect();
        let prints: Vec<u64> = read.iter().map(|s| s.print).collect();
        if read.is_empty() || !is_new_set(&mut seen, &prints) {
            continue;
        }
        let newest = newest_first(read.len(), |i| {
            let slot = &read[i].slot;
            (slot.saved_at_ms, &slot.saved_on, slot.play_time_seconds)
        })[0];
        let newest = &read[newest];
        let current = save::current(&newest.state, newest.header.as_ref());
        let saved_at = newest.slot.saved_at_ms.unwrap_or(0);
        let slots = read.into_iter().map(|s| s.slot).collect();
        sets.push(SaveSet::ranked(Some(current), slots, saved_at));
    }
    finish(sets)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::games::shared::test_bytes::assert_cuts_never_parse;

    const RAW_PATH: &str = "<winLocalAppDataLow>/Square Enix/RemasteredSaves";

    fn file(path: &str, content: &Value) -> SaveFile {
        let bytes = container::seal(content.to_string().as_bytes());
        SaveFile::from_bytes(RAW_PATH, path, bytes)
    }

    fn state() -> Value {
        let point = |id: &str, hints: u32, extra: &str| json!({"pointIdentifier": id, "floatValuesDict": {"i32_Thints": hints, extra: 1}});
        json!({
            "timeInGame": 3600.5,
            "gameTime": 4000,
            "episodes": [{"name": "E1", "episodeState": "kFinished"}, {"name": "E2", "episodeState": "kOther"}],
            "checkpoints": [
                point("E1_S01_A", 2, "f_progress"),
                point("E1_S02", 7, "bouncer"),
                point("Episode1End", 0, "bouncer"),
                point("E2_S01", 1, "bouncer"),
            ],
            "majorChoiceVariables": ["E1_S08_STATS_FRIENDSHIP"],
            "minorChoiceVariables": ["E1_S01B_STATS_UNKNOWN"],
            "floatValuesDict": {"$type": "Dictionary", "bouncer": 1, "E2_S03_RVGRAFFITI": 1},
            "flags": [
                "Show_SMSE1_S01B_01_Mom",
                "Seen_SMSE1_s01b_01_Mom",
                "Show_SMSE2_S03_01_Justin",
                "Show_PageE1_S02A_06",
                "Show_BioRachel Amber",
                "Show_Postere1/s02/e1_s02_mixcd_Price_House",
                "Show_Postere1/s03/e1_s03_familyphoto_",
            ],
            "variables": [{"currentValue": 0}, {"currentValue": 3}],
            "items": [{}],
        })
    }

    #[test]
    fn reads_choices_counters_and_messages() {
        let header =
            json!({"saveDate": [24, 8, 2025], "currentEpisode": "GLOBAL_CODE_STORYCOMPLETE"});
        let files = [
            file("1/Data.Save", &state()),
            file("1/Header.Save", &header),
        ];
        let parsed = parse(&files).expect("save parses");
        let set = &parsed["saveSets"][0];
        assert_eq!(set["slots"][0]["savedOn"], "2025-08-24");
        assert_eq!(set["slots"][0]["storyComplete"], true);
        assert_eq!(set["slots"][0]["episodesFinished"], 1);
        let current = &set["current"];
        assert_eq!(current["playTimeSeconds"], 3600);
        assert_eq!(current["totals"]["hints"], 8);
        assert_eq!(current["totals"]["textsReceived"], 2);
        assert_eq!(current["totals"]["textsRead"], 1);
        assert_eq!(current["lastCheckpoint"], "E2_S01");
        assert!(current["choices"][0].get("topic").is_none());
        assert_eq!(current["choices"][1]["topic"], "Friendship with Rachel");
        assert_eq!(current["backtalks"][0]["episode"], 1);
        assert_eq!(current["marks"][0]["option"], 1);
        assert_eq!(current["documents"][0]["place"], "Price House");
        assert_eq!(current["documents"][1]["id"], "e1_s03_familyphoto");
        assert_eq!(current["biographies"][0], "Rachel Amber");
        assert_eq!(current["storyVariablesSet"], 1);
    }

    #[test]
    fn rejects_tampered_and_cut_files() {
        let reads = |bytes: &[u8]| {
            let file = SaveFile::from_bytes(RAW_PATH, "Data.Save", bytes.to_vec());
            parse(&[file]).is_some()
        };
        let mut save = container::seal(state().to_string().as_bytes());
        assert!(reads(&save));
        assert_cuts_never_parse(&save, save.len(), reads);
        if let Some(last) = save.last_mut() {
            *last ^= 1;
        }
        assert!(!reads(&save));
    }
}
