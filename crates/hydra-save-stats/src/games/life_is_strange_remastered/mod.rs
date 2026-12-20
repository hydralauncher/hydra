mod document;
mod facts;
mod save;
mod tables;

use crate::formats::gvas::SaveGame;
use crate::games::shared::{
    Budget, FolderKey, Groups, add_slot, digits, fingerprint, finish, folder_key, is_new_set,
    mask_ids, newest_first, strip_prefix_ci, strip_suffix_ci,
};
use crate::{Game, SaveFile};
#[cfg(feature = "schemas")]
use document::Document;
use document::{MAX_SLOT_NUMBER, SaveSet, Slot};

pub const GAME: Game = Game {
    slug: "life-is-strange-remastered",
    contract_version: 1,
    steam_app_ids: &["1265920"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_FILES: usize = 1024;
const SLOT_DIGITS: usize = 2;
const MAX_SLOT_FILE_BYTES: u64 = 32 << 20;
const MAX_ANALYTICS_BYTES: u64 = 1 << 20;
const MAX_SNAPSHOT_BYTES: u64 = 128 << 20;
const ANALYTICS_FILE: &str = "Analytics.sav";

fn slot_number(file: &SaveFile) -> Option<u32> {
    let stem = strip_suffix_ci(file.file_name(), ".sav")?;
    digits(strip_prefix_ci(stem, "Save Slot ")?, SLOT_DIGITS).filter(|&n| n <= MAX_SLOT_NUMBER)
}

struct ReadSlot {
    slot: Slot,
    save: SaveGame,
    print: u64,
}

fn read_slot(file: &SaveFile, number: u32, budget: &mut Budget) -> Option<ReadSlot> {
    let bytes = budget.read(file, MAX_SLOT_FILE_BYTES)?;
    let save = save::slot(&bytes)?;
    let slot = Slot {
        file: mask_ids(&file.relative_path),
        slot: number,
        saved_at_ms: file.modified_at_ms,
        saved_on: save::saved_on(&save),
        play_time_seconds: save::play_time_seconds(&save),
        episode: save::episode(&save),
        scene: save::scene(&save).map(str::to_owned),
        episodes_finished: save::episodes_finished(&save),
    };
    Some(ReadSlot {
        slot,
        save,
        print: fingerprint(&bytes),
    })
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut groups: Groups<u32, &SaveFile> = Vec::new();
    let mut analytics: Vec<(FolderKey, &SaveFile)> = Vec::new();
    for file in files.iter().take(MAX_FILES) {
        let key = folder_key(file, file.parent_dir());
        if let Some(number) = slot_number(file) {
            add_slot(&mut groups, key, number, file);
        } else if file.file_name().eq_ignore_ascii_case(ANALYTICS_FILE) {
            analytics.push((key, file));
        }
    }

    let mut budget = Budget(MAX_SNAPSHOT_BYTES);
    let mut seen: Vec<u64> = Vec::new();
    let mut sets = Vec::new();
    for (key, mut slots) in groups {
        slots.sort_by_key(|(number, _)| *number);
        let read: Vec<ReadSlot> = slots
            .iter()
            .filter_map(|&(number, file)| read_slot(file, number, &mut budget))
            .collect();
        let analytics_bytes = analytics
            .iter()
            .find(|(folder, _)| *folder == key)
            .and_then(|(_, file)| budget.read(file, MAX_ANALYTICS_BYTES));
        let mut prints: Vec<u64> = read.iter().map(|s| s.print).collect();
        prints.extend(analytics_bytes.as_deref().map(fingerprint));
        if read.is_empty() || !is_new_set(&mut seen, &prints) {
            continue;
        }
        let newest = newest_first(read.len(), |i| {
            let slot = &read[i].slot;
            (slot.saved_at_ms, &slot.saved_on, slot.play_time_seconds)
        })[0];
        let sessions = analytics_bytes.as_deref().and_then(save::sessions);
        let newest = &read[newest];
        let current = save::current(&newest.save, newest.slot.slot, sessions);
        let newest = newest.slot.saved_at_ms.unwrap_or(0);
        let slots = read.into_iter().map(|s| s.slot).collect();
        sets.push(SaveSet::ranked(Some(current), slots, newest));
    }
    finish(sets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::shared::test_bytes::assert_cuts_never_parse;
    use crate::games::shared::test_gvas::{
        float, header, int, name, name_list, structs, structure, text,
    };

    const RAW_PATH: &str = "<winLocalAppData>/LiS/Saved/SaveGames";
    const SLOT: &str = "Save Slot 0.sav";
    const ACTIVE: i32 = 2;
    const CLEARED: i32 = -3;

    fn file(path: &str, bytes: &[u8]) -> SaveFile {
        SaveFile::from_bytes(RAW_PATH, path, bytes.to_vec())
    }

    fn progress(seconds: f32, rewinds: i32, facts: &[(&str, i32)]) -> Vec<u8> {
        let mut out = Vec::new();
        structs(&mut out, "ActiveFacts", facts, |out, (fact, level)| {
            name(out, "FactName", fact);
            int(out, "FactLevel", 0, *level);
        });
        name_list(
            &mut out,
            "CollectibleFoundFactNames",
            &["E1_3A_CampusA_Statue_Collectible"],
        );
        float(&mut out, "fEpisodePlayTimePauseExcluded", 0, seconds);
        let mut totals = Vec::new();
        int(&mut totals, "NbRewinds", 0, rewinds);
        let mut stats = Vec::new();
        structure(&mut stats, "BoundaryStats", &totals);
        structure(&mut out, "EpisodeBoundaryStats", &stats);
        out
    }

    fn save_file(class: &str, facts: &[(&str, i32)]) -> Vec<u8> {
        let mut out = header(class);
        structure(&mut out, "PlayerProgress", &progress(900.5, 7, facts));
        int(&mut out, "CurrentEpisode", 0, 1);
        float(&mut out, "fTotalGameTimePauseExcluded", 0, 1_000.0);
        structs(
            &mut out,
            "SLevelStartStates",
            &[("Episode1Sub1", 1.0, 0), ("Episode1Sub2", 150.0, 3)],
            |out, (scene, seconds, rewinds)| {
                name(out, "SubLevelTitle", &format!("Menus_Journal_{scene}"));
                structure(out, "PlayerProgress", &progress(*seconds, *rewinds, &[]));
            },
        );
        text(&mut out, "None");
        out
    }

    fn slot_save(facts: &[(&str, i32)]) -> Vec<u8> {
        save_file("/Script/LiS.LiSSaveData", facts)
    }

    #[test]
    fn recognises_slot_files() {
        let number = |path: &str| slot_number(&file(path, &[]));
        assert_eq!(number("Save Slot 0.sav"), Some(0));
        assert_eq!(number("SaveGames/save slot 12.SAV"), Some(12));
        assert_eq!(number("Save Slot.sav"), None);
        assert_eq!(number("Options.sav"), None);
    }

    #[test]
    fn reads_choices_activity_and_the_scene_timeline() {
        let save = slot_save(&[
            ("E1_2A_DenounceNathan", ACTIVE),
            ("E1_2A_ProtectNathan", CLEARED),
            ("E1_3A_MIN_Petition_START", ACTIVE),
            ("E1_3A_MIN_Petition", CLEARED),
            ("E1_3A_CampusA_CHStella_Look01_Triggered", ACTIVE),
            ("E1_3A_CampusA_CHStella_Speak01_Triggered", ACTIVE),
            (
                "Internal_E1_2A_ArtClass_CHKate_Phase01_Cue_E1_2A_Talk_Kate_005",
                ACTIVE,
            ),
            ("E1_3A_SMS_Warren_Received", ACTIVE),
            ("E1_3A_SMS_Warren_Read", CLEARED),
            ("Diary_Kate", ACTIVE),
            ("Diary_E1_2A_CP02", ACTIVE),
            ("Episode01_Finished", ACTIVE),
        ]);
        let parsed = parse(&[file(SLOT, &save)]).expect("save parses");
        let set = &parsed["saveSets"][0];
        assert_eq!(set["slots"][0]["episodesFinished"], 1);
        let current = &set["current"];
        assert_eq!(current["playTimeSeconds"], 1_000);
        assert_eq!(current["choices"].as_array().map(Vec::len), Some(2));
        assert_eq!(current["choices"][0]["text"], "You reported Nathan.");
        assert_eq!(
            current["choices"][1]["text"],
            "You didn't sign Ms. Grant's petition."
        );
        let episode = &current["episodes"][0];
        assert_eq!(episode["rewinds"], 7);
        assert_eq!(episode["photosFound"], 1);
        assert_eq!(episode["conversationLines"], 1);
        assert_eq!(episode["journalEntries"], 1);
        assert_eq!(episode["textsReceived"], 1);
        assert_eq!(episode["textsRead"], 0);
        assert_eq!(current["places"][0]["id"], "E1_3A_CampusA");
        assert_eq!(current["places"][0]["interactions"]["looked"], 1);
        assert_eq!(current["scenes"][0]["secondsSpent"], 149);
        assert_eq!(current["scenes"][0]["rewinds"], 3);
        assert_eq!(current["scenes"][1]["secondsSpent"], 750);
        assert_eq!(current["scenes"][1]["rewinds"], 4);
        let names: Vec<&str> = current["characters"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|character| character["name"].as_str())
            .collect();
        assert_eq!(names, ["Kate", "Stella", "Warren"]);
    }

    #[test]
    fn other_classes_and_truncated_saves_are_rejected() {
        let other = save_file("/Script/LiS.LiSOptions", &[]);
        assert!(parse(&[file(SLOT, &other)]).is_none());
        let full = slot_save(&[("E1_2A_DenounceNathan", ACTIVE)]);
        assert_cuts_never_parse(&full, full.len(), |bytes| {
            parse(&[file(SLOT, bytes)]).is_some()
        });
    }
}
