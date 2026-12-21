use serde_json::Value;

use super::document::{
    Activity, Backtalk, Checkpoint, Choice, ChoiceKind, Counters, Current, DocumentFound, EPISODES,
    Episode, MAX_BIOS, MAX_CHECKPOINTS, MAX_CHOICES, MAX_COUNT, MAX_DOCUMENTS, MAX_ID_LEN,
    MAX_MARKS, MAX_PLAY_TIME_SECONDS, MAX_TEXTS, Mark, Slot, TextMessage, add_capped, count,
    count_len, date, episode_of, is_id,
};
use super::tables::{BACKTALK_OPPONENTS, CHOICE_TOPICS, EPISODE_TITLES};
use crate::games::shared::strip_prefix_ci;

const FINISHED: &str = "kFinished";
const STORY_COMPLETE: &str = "GLOBAL_CODE_STORYCOMPLETE";
const CHOICE: &str = "_STATS_";
const TEXT_SHOWN: &str = "Show_SMS";
const TEXT_READ: &str = "Seen_SMS";
const PAGE: &str = "Show_Page";
const DOCUMENT: &str = "Show_Poster";
const BIOGRAPHY: &str = "Show_Bio";
const MAX_OPTION_VALUE: f64 = 99.0;

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value
        .get(name)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn strings<'a>(value: &'a Value, name: &str) -> impl Iterator<Item = &'a str> {
    list(value, name).iter().filter_map(Value::as_str)
}

fn seconds(value: &Value, name: &str) -> u64 {
    let seconds = value.get(name).and_then(Value::as_f64).unwrap_or(0.0);
    seconds.clamp(0.0, MAX_PLAY_TIME_SECONDS as f64) as u64
}

fn id(value: &Value, name: &str) -> Option<String> {
    let id = value.get(name)?.as_str()?.trim();
    is_id(id).then(|| id.to_owned())
}

fn episode(name: &str) -> Option<u32> {
    episode_of(name, EPISODES)
}

fn float(state: &Value, name: &str) -> Option<f64> {
    state.get("floatValuesDict")?.get(name)?.as_f64()
}

fn option(value: &Value) -> Option<u32> {
    Some(value.as_f64()?.clamp(0.0, MAX_OPTION_VALUE) as u32)
}

impl Counters {
    fn read(state: &Value) -> Self {
        let counter = |name| float(state, name).map_or(0, |value| count(value as i64));
        Self {
            hints: counter("i32_Thints"),
            characters_met: counter("i32_Tnpcs"),
            backtalk_challenges: counter("i32_Tbacktalk"),
            graffiti: counter("i32_Tgraffiti"),
        }
    }

    fn merge(&mut self, other: &Self, join: fn(u32, u32) -> u32) {
        for (value, other) in [
            (&mut self.hints, other.hints),
            (&mut self.characters_met, other.characters_met),
            (&mut self.backtalk_challenges, other.backtalk_challenges),
            (&mut self.graffiti, other.graffiti),
        ] {
            *value = join(*value, other).min(MAX_COUNT);
        }
    }
}

fn checkpoints(state: &Value) -> Vec<Checkpoint> {
    list(state, "checkpoints")
        .iter()
        .filter_map(|checkpoint| {
            let id = id(checkpoint, "pointIdentifier")?;
            Some(Checkpoint {
                episode: episode(&id)?,
                id,
                counters: Counters::read(checkpoint),
            })
        })
        .take(MAX_CHECKPOINTS)
        .collect()
}

fn choices(state: &Value) -> Vec<Choice> {
    let kinds = [
        (ChoiceKind::Major, "majorChoiceVariables"),
        (ChoiceKind::Minor, "minorChoiceVariables"),
    ];
    let mut choices: Vec<Choice> = kinds
        .iter()
        .flat_map(|&(kind, list)| strings(state, list).map(move |id| (kind, id)))
        .filter(|(_, id)| is_id(id) && id.contains(CHOICE))
        .filter_map(|(kind, id)| {
            let topics = CHOICE_TOPICS.rows();
            Some(Choice {
                episode: episode(id)?,
                kind,
                id: id.to_owned(),
                topic: topics
                    .iter()
                    .find(|(name, _)| *name == id)
                    .map(|(_, topic)| *topic),
            })
        })
        .take(MAX_CHOICES)
        .collect();
    choices.sort_by(|a, b| a.id.cmp(&b.id));
    choices
}

fn backtalks(state: &Value) -> Vec<Backtalk> {
    let Some(values) = state.get("floatValuesDict").and_then(Value::as_object) else {
        return Vec::new();
    };
    let first_seen = |key: &str| {
        let checkpoints = list(state, "checkpoints");
        let after = checkpoints.iter().position(|c| float(c, key).is_some())?;
        let before = checkpoints.get(after.checked_sub(1)?)?;
        episode(before.get("pointIdentifier")?.as_str()?)
    };
    BACKTALK_OPPONENTS
        .iter()
        .filter_map(|&(name, opponent)| {
            let (key, value) = values
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))?;
            Some(Backtalk {
                opponent,
                episode: first_seen(key),
                result: option(value)?,
            })
        })
        .collect()
}

fn marks(state: &Value) -> Vec<Mark> {
    let values = state.get("floatValuesDict").and_then(Value::as_object);
    let mut marks: Vec<Mark> = values
        .into_iter()
        .flatten()
        .filter(|(id, _)| is_id(id))
        .filter_map(|(id, value)| {
            Some(Mark {
                episode: episode(id)?,
                id: id.to_owned(),
                option: option(value)?,
            })
        })
        .take(MAX_MARKS)
        .collect();
    marks.sort_by(|a, b| a.id.cmp(&b.id));
    marks
}

fn texts(state: &Value) -> Vec<TextMessage> {
    let mut texts: Vec<TextMessage> = Vec::new();
    for flag in strings(state, "flags") {
        let shown = strip_prefix_ci(flag, TEXT_SHOWN).map(|id| (id, false));
        let read = || strip_prefix_ci(flag, TEXT_READ).map(|id| (id, true));
        let Some((id, read)) = shown.or_else(read).filter(|(id, _)| is_id(id)) else {
            continue;
        };
        let Some(episode) = episode(id) else {
            continue;
        };
        let full = texts.len() >= MAX_TEXTS;
        match texts.iter_mut().find(|t| t.id.eq_ignore_ascii_case(id)) {
            Some(text) => text.read |= read,
            None if !full => texts.push(TextMessage {
                episode,
                id: id.to_owned(),
                read,
            }),
            None => {}
        }
    }
    texts
}

fn document(flag: &str) -> Option<DocumentFound> {
    let path = strip_prefix_ci(flag, DOCUMENT)?;
    let (_, name) = path.rsplit_once('/')?;
    let is_place = |part: &str| part.starts_with(|ch: char| ch.is_ascii_uppercase());
    let place: Vec<&str> = name.split('_').skip_while(|part| !is_place(part)).collect();
    let id: Vec<&str> = name.split('_').take_while(|part| !is_place(part)).collect();
    let id = id.join("_").trim_end_matches('_').to_owned();
    let place = place.join(" ");
    (is_id(&id) && place.len() <= MAX_ID_LEN).then_some(())?;
    Some(DocumentFound {
        episode: episode(&id)?,
        id,
        place: (!place.is_empty()).then_some(place),
    })
}

fn biographies(state: &Value) -> Vec<String> {
    strings(state, "flags")
        .filter_map(|flag| strip_prefix_ci(flag, BIOGRAPHY))
        .filter(|name| !name.is_empty() && name.len() <= MAX_ID_LEN)
        .map(str::to_owned)
        .take(MAX_BIOS)
        .collect()
}

fn activity(
    episode_number: u32,
    state: &Value,
    checkpoints: &[Checkpoint],
    texts: &[TextMessage],
    documents: &[DocumentFound],
) -> Activity {
    let mut counters = Counters::default();
    for checkpoint in checkpoints.iter().filter(|c| c.episode == episode_number) {
        counters.merge(&checkpoint.counters, u32::max);
    }
    let texts = || texts.iter().filter(|text| text.episode == episode_number);
    let pages = strings(state, "flags").filter_map(|flag| strip_prefix_ci(flag, PAGE));
    let found = documents.iter().filter(|d| d.episode == episode_number);
    Activity {
        counters,
        texts_received: count_len(texts().count()),
        texts_read: count_len(texts().filter(|text| text.read).count()),
        journal_pages: count_len(
            pages
                .filter(|id| episode(id) == Some(episode_number))
                .count(),
        ),
        documents_found: count_len(found.count()),
    }
}

fn total(episodes: &[Episode]) -> Activity {
    let mut total = Activity::default();
    for Episode { activity, .. } in episodes {
        total
            .counters
            .merge(&activity.counters, u32::saturating_add);
        for (sum, value) in [
            (&mut total.texts_received, activity.texts_received),
            (&mut total.texts_read, activity.texts_read),
            (&mut total.journal_pages, activity.journal_pages),
            (&mut total.documents_found, activity.documents_found),
        ] {
            add_capped(sum, value, MAX_COUNT);
        }
    }
    total
}

fn finished(state: &Value, episode: usize) -> bool {
    let name = format!("E{episode}");
    list(state, "episodes").iter().any(|episode| {
        episode.get("name").and_then(Value::as_str) == Some(&name)
            && episode.get("episodeState").and_then(Value::as_str) == Some(FINISHED)
    })
}

fn story_complete(header: Option<&Value>) -> bool {
    header
        .and_then(|header| header.get("currentEpisode")?.as_str())
        .is_some_and(|episode| episode == STORY_COMPLETE)
}

fn saved_on(header: Option<&Value>) -> Option<String> {
    let [day, month, year] = list(header?, "saveDate") else {
        return None;
    };
    date(year.as_i64()?, month.as_i64()?, day.as_i64()?)
}

pub fn is_game_state(state: &Value) -> bool {
    ["floatValuesDict", "episodes", "checkpoints", "flags"]
        .iter()
        .all(|name| state.get(name).is_some())
}

pub fn slot(state: &Value, header: Option<&Value>, file: String, at: Option<i64>) -> Slot {
    Slot {
        file,
        saved_at_ms: at,
        saved_on: saved_on(header),
        play_time_seconds: seconds(state, "timeInGame"),
        episodes_finished: count_len((1..=EPISODES).filter(|&n| finished(state, n)).count()),
        story_complete: story_complete(header),
    }
}

pub fn current(state: &Value, header: Option<&Value>) -> Current {
    let checkpoints = checkpoints(state);
    let texts = texts(state);
    let documents: Vec<DocumentFound> = strings(state, "flags")
        .filter_map(document)
        .take(MAX_DOCUMENTS)
        .collect();
    let episodes: Vec<Episode> = (1..=EPISODES)
        .map(|number| Episode {
            episode: number as u32,
            title: EPISODE_TITLES[number - 1],
            finished: finished(state, number),
            activity: activity(number as u32, state, &checkpoints, &texts, &documents),
        })
        .collect();
    let variables = list(state, "variables");
    let set = variables.iter().filter(|variable| {
        let value = variable.get("currentValue").and_then(Value::as_i64);
        value.is_some_and(|value| value != 0)
    });
    Current {
        play_time_seconds: seconds(state, "timeInGame"),
        game_clock_seconds: seconds(state, "gameTime"),
        story_complete: story_complete(header),
        last_checkpoint: checkpoints.last().map(|checkpoint| checkpoint.id.clone()),
        objective: id(state, "currentObjective"),
        totals: total(&episodes),
        episodes,
        choices: choices(state),
        backtalks: backtalks(state),
        marks: marks(state),
        biographies: biographies(state),
        items: count_len(list(state, "items").len()),
        story_variables: count_len(variables.len()),
        story_variables_set: count_len(set.count()),
        checkpoints,
        texts,
        documents,
    }
}
