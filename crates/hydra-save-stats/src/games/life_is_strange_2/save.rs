use super::document::{
    Activity, Checkpoint, Current, DocumentRead, Drawing, EPISODES, Ending, Episode, Item, Look,
    MAX_CHARACTERS, MAX_CHECKPOINTS, MAX_DOCUMENTS, MAX_DRAWINGS, MAX_ITEMS, MAX_LOOK_PARTS,
    MAX_PLAY_TIME_SECONDS, MAX_SCENES, Scene, Slot, Souvenirs, count, count_len, date_of_days,
    episode_of, is_id, words,
};
use super::metrics::{self, Section};
use crate::formats::gvas::{PropertyList, Text, Value, field};

const TITLES: [&str; EPISODES] = ["Roads", "Rules", "Wastelands", "Faith", "Wolves"];
const CHAPTER: &str = "_Subcontext_";
const ENDING_SCENE: &str = "E5_9A";
const NO_NAME: &str = "None";
const DOCUMENT: &str = "SP_";
const DRAWING: &str = "_DrawSequence";
const WORN_SOUVENIR: &str = "Collectible";
const MAIN_OUTFIT: &str = "Main";
const GUID_BYTES: usize = 16;
const SET_COUNTS_BYTES: usize = 8;
const TICKS_PER_DAY: i64 = 864_000_000_000;
const UNIX_EPOCH_DAY: i64 = 719_162;

fn at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(value, |value, name| value.get(name))
}

fn list<'a>(value: &'a Value, path: &[&str]) -> &'a [Value] {
    at(value, path).and_then(Value::as_list).unwrap_or_default()
}

fn text<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name)?.as_str().filter(|text| is_id(text))
}

fn flag(value: &Value, name: &str) -> bool {
    value.get(name).and_then(Value::as_bool).unwrap_or(false)
}

fn number(value: &Value, name: &str) -> i64 {
    value.get(name).and_then(Value::as_i64).unwrap_or(0)
}

fn episode(name: &str) -> Option<u32> {
    episode_of(name, EPISODES)
}

fn day(ticks: Option<&Value>) -> Option<String> {
    let ticks = ticks?.as_ticks().filter(|&ticks| ticks > 0)?;
    date_of_days(ticks / TICKS_PER_DAY - UNIX_EPOCH_DAY)
}

fn len(value: &Value, path: &[&str]) -> u32 {
    count_len(match at(value, path) {
        Some(Value::Set(items) | Value::Array(items)) => items.len(),
        Some(Value::Map(entries)) => entries.len(),
        Some(Value::Unknown(size)) => size.saturating_sub(SET_COUNTS_BYTES) / GUID_BYTES,
        _ => 0,
    })
}

fn chapter(header: &Value) -> Option<&str> {
    let Value::Text(Text::StringTable { key, .. }) = header.get("SubContextName")? else {
        return None;
    };
    let (_, rest) = key.split_once(CHAPTER)?;
    let (_, name) = rest.split_once('_')?;
    is_id(name).then_some(name)
}

fn ending(scene: Option<&str>, chapter: Option<&str>) -> Option<Ending> {
    if scene != Some(ENDING_SCENE) {
        return None;
    }
    match chapter?.replace('_', "").to_ascii_lowercase().as_str() {
        "redemption" => Some(Ending::Redemption),
        "bloodbrothers" => Some(Ending::BloodBrothers),
        "lonewolf" => Some(Ending::LoneWolf),
        "partingways" => Some(Ending::PartingWays),
        _ => None,
    }
}

fn items(owner: Option<&Value>, inventory: &str) -> Vec<Item> {
    let Some(inventory) = owner.and_then(|owner| owner.get(inventory)) else {
        return Vec::new();
    };
    ["InventoryItems", "BackPackItems", "PocketsItems"]
        .iter()
        .flat_map(|bag| list(inventory, &[bag]))
        .filter_map(|item| {
            let id = text(item, "PickupID")?;
            Some(Item {
                id: id.to_owned(),
                name: words(id),
                quantity: count(number(item, "Quantity")),
                is_new: flag(item, "bIsNew"),
            })
        })
        .take(MAX_ITEMS)
        .collect()
}

fn sean_items(state: &Value) -> Vec<Item> {
    items(state.get("PlayerSaveData"), "PlayerInventorySaveData")
}

fn drawings(state: &Value) -> Vec<Drawing> {
    let path = [
        "PlayerSaveData",
        "DrawSequenceSaveData",
        "DrawSequenceItemSaveDatas",
    ];
    list(state, &path)
        .iter()
        .filter_map(|drawing| {
            let id = text(drawing.get("DrawSequenceID")?, "Name")?;
            let areas = list(drawing, &["LandscapeItemSaveDatas"]);
            let finished = areas.iter().filter(|area| {
                number(area, "DrawingCurrentPhase") >= number(area, "DrawingEndPhase")
            });
            Some(Drawing {
                episode: episode(id),
                id: id.strip_suffix(DRAWING).unwrap_or(id).to_owned(),
                areas: count_len(areas.len()),
                areas_finished: count_len(finished.count()),
            })
        })
        .take(MAX_DRAWINGS)
        .collect()
}

fn souvenirs(state: &Value) -> Souvenirs {
    let items = list(state, &["CollectiblesSaveData", "Items"]);
    let tally = |test: fn(&Value) -> bool| count_len(items.iter().filter(|s| test(s)).count());
    Souvenirs {
        collected: count_len(items.len()),
        collected_in_collectible_mode: tally(|s| flag(s, "bWasCollectedDuringCollectibleMode")),
        equipped: tally(|s| number(s, "EquipedSlotIndex") >= 0),
        not_viewed: tally(|s| flag(s, "bIsNew")),
    }
}

fn documents(state: &Value) -> Vec<DocumentRead> {
    list(state, &["ShowPicturesSaveData", "AllShowPictureIDSeen"])
        .iter()
        .filter_map(|picture| {
            let id = text(picture.get("ShowPictureID")?, "Name")?;
            let id = id.strip_prefix(DOCUMENT).unwrap_or(id);
            Some(DocumentRead {
                episode: episode(id),
                id: id.to_owned(),
                name: words(id),
            })
        })
        .take(MAX_DOCUMENTS)
        .collect()
}

fn look_parts(outfit: &Value) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for item in list(outfit, &["Items"]) {
        let Some(part) = text(item, "Slot") else {
            continue;
        };
        if part == MAIN_OUTFIT || part == NO_NAME || part.starts_with(WORN_SOUVENIR) {
            continue;
        }
        let part = words(part);
        if parts.len() < MAX_LOOK_PARTS && !parts.contains(&part) {
            parts.push(part);
        }
    }
    parts.sort();
    parts
}

fn looks(state: &Value) -> Vec<Look> {
    state
        .get("Outfits")
        .and_then(Value::as_map)
        .unwrap_or_default()
        .iter()
        .filter_map(|(character, outfit)| {
            let character = character.as_str().filter(|name| is_id(name))?;
            let parts = look_parts(outfit);
            (!parts.is_empty()).then(|| Look {
                character: character.to_owned(),
                parts,
            })
        })
        .take(MAX_CHARACTERS)
        .collect()
}

fn scenes(save: &PropertyList) -> Vec<Scene> {
    field(&save.properties, "CinematicHistorySaveData")
        .and_then(|history| history.get("SubcontextCinematicHistorySaveData")?.as_map())
        .unwrap_or_default()
        .iter()
        .filter_map(|(scene, history)| {
            let id = scene.as_str().filter(|id| is_id(id))?;
            Some(Scene {
                episode: episode(id)?,
                id: id.to_owned(),
                cinematics_watched: len(history, &["PlayedCinematics"]),
            })
        })
        .take(MAX_SCENES)
        .collect()
}

fn checkpoint(state: &Value, sections: &[Option<Section>; EPISODES]) -> Option<Checkpoint> {
    let scene = text(state, "SubContextId")?;
    let episode = episode(scene)?;
    let section = sections[episode as usize - 1].unwrap_or_default();
    Some(Checkpoint {
        episode,
        scene: scene.to_owned(),
        id: text(state, "CheckpointName")?.to_owned(),
        reached_at_seconds: section.seconds,
        documents_read: len(state, &["ShowPicturesSaveData", "AllShowPictureIDSeen"]),
        souvenirs: len(state, &["CollectiblesSaveData", "Items"]),
        items_carried: count_len(sean_items(state).len()),
        powers_used: section.activity.powers_used.total,
    })
}

fn facts_set(state: &Value) -> u32 {
    let facts = list(state, &["FactsAssetsSaveData", "BoolFacts"]);
    count_len(facts.iter().filter(|fact| flag(fact, "FactValue")).count())
}

fn history(save: &PropertyList, state: &Value) -> ([Section; EPISODES], Vec<Checkpoint>) {
    let mut latest: [Section; EPISODES] = Default::default();
    let mut checkpoints = Vec::new();
    let past = field(&save.properties, "CheckpointHistory").and_then(Value::as_list);
    for state in past.unwrap_or_default().iter().chain([state]) {
        let sections = metrics::episodes(state);
        for (latest, section) in latest.iter_mut().zip(&sections) {
            *latest = section.unwrap_or(*latest);
        }
        if checkpoints.len() < MAX_CHECKPOINTS {
            checkpoints.extend(checkpoint(state, &sections));
        }
    }
    (latest, checkpoints)
}

fn total_seconds(sections: &[Section], part: fn(&Section) -> u64) -> u64 {
    let total: u64 = sections.iter().map(part).sum();
    total.min(MAX_PLAY_TIME_SECONDS)
}

pub fn read(save: &PropertyList) -> Option<(Slot, Current)> {
    let header = field(&save.properties, "HeaderSaveData")?;
    let state = field(&save.properties, "CurrentSubContextSaveData")?;
    let (sections, checkpoints) = history(save, state);
    let completion = field(&save.properties, "StatsSaveData")
        .map(|stats| list(stats, &["EpisodeCompletion"]))
        .unwrap_or_default();
    let mut totals = Activity::default();
    for section in &sections {
        totals.add(&section.activity);
    }
    let episodes: Vec<Episode> = sections
        .iter()
        .enumerate()
        .map(|(index, section)| Episode {
            episode: index as u32 + 1,
            title: TITLES[index],
            finished: completion.get(index).and_then(Value::as_bool) == Some(true),
            play_time_seconds: section.seconds,
            play_time_with_pauses_seconds: section.seconds_with_pauses,
            activity: section.activity,
        })
        .collect();
    let play_time_seconds = total_seconds(&sections, |section| section.seconds);
    let scene = text(header, "SubContextId");
    let chapter_key = chapter(header);
    let chapter = chapter_key.map(words);
    let episode = u32::try_from(number(header, "EpisodeNumber"))
        .ok()
        .filter(|episode| (1..=EPISODES as u32).contains(episode));

    let slot = Slot {
        file: String::new(),
        slot: 0,
        saved_at_ms: None,
        saved_on: day(field(&save.properties, "SaveTime")),
        play_time_seconds,
        episode,
        chapter: chapter.clone(),
        episodes_finished: count_len(episodes.iter().filter(|e| e.finished).count()),
    };
    let current = Current {
        slot: 0,
        play_time_seconds,
        play_time_with_pauses_seconds: total_seconds(&sections, |s| s.seconds_with_pauses),
        episode,
        chapter,
        scene: scene.map(str::to_owned),
        ending: ending(scene, chapter_key),
        playthrough: state
            .get("MetricsSaveData")
            .map_or(0, |metrics| count(number(metrics, "PlaythroughCounter"))),
        captain_spirit_save_from: day(field(&save.properties, "CaptainSpiritImportSaveData")
            .and_then(|import| import.get("ImportedCaptainSpiritSaveTime"))),
        totals,
        episodes,
        checkpoints,
        scenes: scenes(save),
        sean_items: sean_items(state),
        daniel_items: items(state.get("BrotherAISaveData"), "AIInventorySaveData"),
        drawings: drawings(state),
        souvenirs: souvenirs(state),
        documents: documents(state),
        looks: looks(state),
        texts_read: len(state, &["PhoneSaveData", "ReadedMessages"]),
        journal_pages_seen: len(state, &["JournalSaveData", "SeenPages"]),
        tutorials_seen: len(state, &["PlayerSaveData", "AlreadySeenTutorials"]),
        map_places_seen: len(state, &["MetaInventoryMapSaveData", "SeenSubcontexts"]),
        story_facts_set: facts_set(state),
    };
    Some((slot, current))
}
