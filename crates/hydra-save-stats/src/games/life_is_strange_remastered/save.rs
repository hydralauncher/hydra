use super::document::{
    Activity, Current, Day, DocumentRead, EPISODES, Episode, MAX_COUNT, MAX_DOCUMENTS, MAX_PAGES,
    MAX_PERCENT, MAX_PHOTOS, MAX_PLAY_TIME_SECONDS, Photo, Scene, add_capped, count, date, is_id,
};
use super::facts::{Facts, Tally, choices, episode_of, moments};
use super::tables::{EPISODE_TITLES, SCENES};
use crate::formats::gvas::{self, Property, SaveGame, Value, field};

const SLOT_CLASS: &str = "/Script/LiS.LiSSaveData";
const SCENE_TITLE: &str = "Menus_Journal_";
const PHOTO: &str = "_Collectible";
const EPISODE_TOTAL: u32 = 0;

pub fn slot(bytes: &[u8]) -> Option<SaveGame> {
    let save = gvas::parse(bytes)?;
    (save.complete && save.header.save_class == SLOT_CLASS && save.get("PlayerProgress").is_some())
        .then_some(save)
}

pub fn sessions(bytes: &[u8]) -> Option<u32> {
    let save = gvas::parse(bytes)?;
    if !save.complete {
        return None;
    }
    let sessions = save.get("SequenceNumberSession")?.as_i64()?;
    Some(count(sessions))
}

fn seconds(value: Option<&Value>) -> u64 {
    value.and_then(Value::as_f64).map_or(0, |value| {
        value.clamp(0.0, MAX_PLAY_TIME_SECONDS as f64) as u64
    })
}

fn element<'a>(properties: &'a [Property], name: &str, index: u32) -> Option<&'a Value> {
    properties
        .iter()
        .find(|property| property.array_index == index && property.name == name)
        .map(|property| &property.value)
}

fn strings(value: Option<&Value>) -> impl Iterator<Item = &str> {
    value
        .and_then(Value::as_list)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_str)
}

fn progress(save: &SaveGame) -> &[Property] {
    save.get("PlayerProgress")
        .and_then(Value::as_struct)
        .unwrap_or_default()
}

pub fn play_time_seconds(save: &SaveGame) -> u64 {
    seconds(save.get("fTotalGameTimePauseExcluded"))
}

pub fn episode(save: &SaveGame) -> Option<u32> {
    let episode = u32::try_from(save.get("CurrentEpisode")?.as_i64()?).ok()?;
    (1..=EPISODES as u32).contains(&episode).then_some(episode)
}

pub fn scene(save: &SaveGame) -> Option<&'static str> {
    let title = save.get("LevelNameLocId")?.as_str()?;
    let (_, key) = title.rsplit_once(SCENE_TITLE)?;
    scene_row(key).map(|(_, _, name)| *name)
}

pub fn saved_on(save: &SaveGame) -> Option<String> {
    let time = save.get("SaveTime")?;
    let part = |name: &str| time.get(name)?.as_i64();
    date(part("Year")?, part("Month")?, part("Day")?)
}

pub fn episodes_finished(save: &SaveGame) -> u32 {
    let facts = Facts::read(progress(save));
    (1..=EPISODES).filter(|&n| finished(&facts, n)).count() as u32
}

fn finished(facts: &Facts, episode: usize) -> bool {
    facts.is_set(&format!("Episode{episode:02}_Finished"))
}

fn scene_row(key: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    SCENES.rows().iter().find(|(row, _, _)| *row == key)
}

#[derive(Clone, Copy)]
struct Point {
    seconds: u64,
    rewinds: u32,
    hints: u32,
}

impl Point {
    fn read(progress: &[Property], episode: u32) -> Self {
        let index = episode.saturating_sub(1);
        let totals = element(progress, "EpisodeBoundaryStats", index)
            .and_then(Value::as_struct)
            .and_then(|stats| element(stats, "BoundaryStats", EPISODE_TOTAL));
        let total = |name: &str| {
            totals
                .and_then(|totals| totals.get(name)?.as_i64())
                .map_or(0, count)
        };
        Self {
            seconds: seconds(element(progress, "fEpisodePlayTimePauseExcluded", index)),
            rewinds: total("NbRewinds"),
            hints: total("NbHints"),
        }
    }
}

fn scenes(save: &SaveGame, progress: &[Property]) -> Vec<Scene> {
    let states = save.get("SLevelStartStates").and_then(Value::as_list);
    let mut reached: Vec<(usize, u32, Point)> = states
        .unwrap_or_default()
        .iter()
        .filter_map(|state| {
            let title = state.get("SubLevelTitle")?.as_str()?;
            let (_, key) = title.rsplit_once(SCENE_TITLE)?;
            let at = SCENES.rows().iter().position(|(row, _, _)| *row == key)?;
            let episode = episode_of(SCENES.rows()[at].1)?;
            let progress = state.get("PlayerProgress")?.as_struct()?;
            Some((at, episode, Point::read(progress, episode)))
        })
        .collect();
    reached.sort_by_key(|(at, _, _)| *at);
    reached.dedup_by_key(|(at, _, _)| *at);
    (0..reached.len())
        .map(|i| {
            let (at, episode, start) = reached[i];
            let end = reached
                .get(i + 1)
                .filter(|(_, next, _)| *next == episode)
                .map_or_else(|| Point::read(progress, episode), |(_, _, point)| *point);
            let (_, id, name) = SCENES.rows()[at];
            Scene {
                episode,
                id,
                name,
                reached_at_seconds: start.seconds,
                seconds_spent: end.seconds.checked_sub(start.seconds),
                rewinds: end.rewinds.checked_sub(start.rewinds),
                hints: end.hints.checked_sub(start.hints),
            }
        })
        .collect()
}

fn photos(progress: &[Property]) -> Vec<Photo> {
    let mut photos: Vec<Photo> = Vec::new();
    for fact in strings(field(progress, "CollectibleFoundFactNames")) {
        let Some(id) = fact.strip_suffix(PHOTO).filter(|id| is_id(id)) else {
            continue;
        };
        let Some(episode) = episode_of(id) else {
            continue;
        };
        if photos.len() < MAX_PHOTOS && !photos.iter().any(|photo| photo.id == id) {
            photos.push(Photo {
                episode,
                id: id.to_owned(),
            });
        }
    }
    photos
}

fn documents(progress: &[Property]) -> Vec<DocumentRead> {
    field(progress, "FileSelects")
        .and_then(Value::as_list)
        .unwrap_or_default()
        .iter()
        .filter_map(|file| {
            let id = file.get("objectName")?.as_str().filter(|id| is_id(id))?;
            let pages = file
                .get("Pages")
                .and_then(Value::as_list)
                .map_or(0, <[_]>::len);
            Some(DocumentRead {
                episode: episode_of(id)?,
                id: id.to_owned(),
                pages: u32::try_from(pages).unwrap_or(MAX_PAGES).min(MAX_PAGES),
            })
        })
        .take(MAX_DOCUMENTS)
        .collect()
}

fn day(progress: &[Property]) -> Option<Day> {
    let day = field(progress, "CurrentDay").and_then(Value::as_i64);
    match day.unwrap_or(0) {
        0 => Some(Day::Monday),
        1 => Some(Day::Tuesday),
        2 => Some(Day::Wednesday),
        3 => Some(Day::Thursday),
        4 => Some(Day::Friday),
        _ => None,
    }
}

fn list_number(save: &SaveGame, name: &str, index: usize) -> f64 {
    save.get(name)
        .and_then(Value::as_list)
        .and_then(|list| list.get(index)?.as_f64())
        .filter(|value| value.is_finite())
        .unwrap_or(0.0)
}

fn total(episodes: &[Activity]) -> Activity {
    let mut total = Activity::default();
    for episode in episodes {
        for (sum, value) in [
            (&mut total.rewinds, episode.rewinds),
            (&mut total.hints, episode.hints),
            (&mut total.interactions.looked, episode.interactions.looked),
            (&mut total.interactions.used, episode.interactions.used),
            (&mut total.interactions.talked, episode.interactions.talked),
            (&mut total.interactions.taken, episode.interactions.taken),
            (
                &mut total.interactions.photographed,
                episode.interactions.photographed,
            ),
            (&mut total.conversation_lines, episode.conversation_lines),
            (&mut total.texts_received, episode.texts_received),
            (&mut total.texts_read, episode.texts_read),
            (&mut total.journal_entries, episode.journal_entries),
            (&mut total.pages_read, episode.pages_read),
        ] {
            add_capped(sum, value, MAX_COUNT);
        }
        add_capped(
            &mut total.photos_found,
            episode.photos_found,
            MAX_PHOTOS as u32,
        );
        add_capped(
            &mut total.documents_read,
            episode.documents_read,
            MAX_DOCUMENTS as u32,
        );
    }
    total
}

pub fn current(save: &SaveGame, slot: u32, play_sessions: Option<u32>) -> Current {
    let progress = progress(save);
    let facts = Facts::read(progress);
    let mut tally = Tally::read(&facts);
    let photos = photos(progress);
    let documents = documents(progress);
    for (index, activity) in tally.episodes.iter_mut().enumerate() {
        let episode = index as u32 + 1;
        let point = Point::read(progress, episode);
        activity.rewinds = point.rewinds;
        activity.hints = point.hints;
        activity.photos_found = photos.iter().filter(|p| p.episode == episode).count() as u32;
        let read = documents.iter().filter(|d| d.episode == episode);
        activity.documents_read = read.clone().count() as u32;
        activity.pages_read = read.map(|d| d.pages).sum();
    }
    let episodes = (0..EPISODES)
        .map(|index| Episode {
            episode: index as u32 + 1,
            title: EPISODE_TITLES[index],
            finished: finished(&facts, index + 1),
            percent: list_number(save, "PercentageCompleted", index).clamp(0.0, MAX_PERCENT),
            playthroughs: count(list_number(save, "NbPlaythrough", index) as i64),
            play_time_seconds: seconds(element(
                progress,
                "fEpisodePlayTimePauseExcluded",
                index as u32,
            )),
            play_time_with_pauses_seconds: seconds(element(
                progress,
                "fEpisodePlayTimePauseIncluded",
                index as u32,
            )),
            activity: tally.episodes[index].clone(),
        })
        .collect();
    Current {
        slot,
        play_time_seconds: play_time_seconds(save),
        episode: episode(save),
        scene: scene(save).map(str::to_owned),
        checkpoint: save
            .get("CheckPointID")
            .and_then(Value::as_str)
            .filter(|id| is_id(id))
            .map(str::to_owned),
        day: day(progress),
        play_sessions,
        checkpoints_reached: count(strings(save.get("CheckpointReached")).count() as i64),
        events_recorded: count(facts.len() as i64),
        totals: total(&tally.episodes),
        episodes,
        scenes: scenes(save, progress),
        choices: choices(&facts),
        moments: moments(&facts),
        photos,
        characters: tally.characters(),
        places: tally.places(),
        documents,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_stay_within_their_limits() {
        let episode = Activity {
            rewinds: 600_000,
            photos_found: MAX_PHOTOS as u32,
            ..Activity::default()
        };
        let totals = total(&[episode.clone(), episode]);
        assert_eq!(totals.rewinds, MAX_COUNT);
        assert_eq!(totals.photos_found, MAX_PHOTOS as u32);
    }
}
