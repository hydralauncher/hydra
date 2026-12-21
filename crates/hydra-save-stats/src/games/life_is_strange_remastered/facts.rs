use std::collections::{BTreeMap, HashMap};

use super::document::{
    Activity, Character, Choice, ChoiceKind, EPISODES, Interactions, MAX_COUNT, MAX_ID_LEN,
    MAX_PLACES, Moment, Place,
};
use super::tables::{CHARACTERS, CHOICES, MOMENTS};
use crate::formats::gvas::{Property, Value, field};
use crate::games::life_is_strange;
use crate::games::shared::strip_prefix_ci;

const TRIGGERED: &str = "_Triggered";
const SPOKEN: &str = "Internal_";
const CUE: &str = "_Cue_";
const TEXT: &str = "_SMS_";
const TEXT_RECEIVED: &str = "_Received";
const TEXT_READ: &str = "_Read";
const JOURNAL: &str = "Diary_";
const CHARACTER_OBJECT: &str = "CH";
const MAJOR: &str = "major";
const SCENE_CODE_LEN: usize = 5;

pub struct Facts<'a>(HashMap<&'a str, bool>);

impl<'a> Facts<'a> {
    pub fn read(progress: &'a [Property]) -> Self {
        let facts = field(progress, "ActiveFacts").and_then(Value::as_list);
        Self(
            facts
                .unwrap_or_default()
                .iter()
                .filter_map(|fact| {
                    let name = fact.get("FactName")?.as_str()?;
                    let level = fact.get("FactLevel").and_then(Value::as_i64).unwrap_or(0);
                    Some((name, level > 0))
                })
                .collect(),
        )
    }

    pub fn len(&self) -> usize {
        self.0.values().filter(|&&set| set).count()
    }

    pub fn is_set(&self, name: &str) -> bool {
        self.0.get(name).copied().unwrap_or(false)
    }

    fn set_names(&self) -> impl Iterator<Item = &'a str> {
        self.0
            .iter()
            .filter(|(_, set)| **set)
            .map(|(name, _)| *name)
    }
}

pub fn episode_of(name: &str) -> Option<u32> {
    life_is_strange::episode_of(name, EPISODES)
}

fn scene_code(name: &str) -> Option<(u32, &str)> {
    let episode = episode_of(name)?;
    let code = name.get(..SCENE_CODE_LEN)?;
    let rest = name.get(SCENE_CODE_LEN..)?.strip_prefix('_')?;
    let bytes = code.as_bytes();
    (bytes[2] == b'_' && bytes[3].is_ascii_digit() && bytes[4].is_ascii_uppercase())
        .then_some((episode, rest))
}

fn bump(count: &mut u32) {
    *count = count.saturating_add(1).min(MAX_COUNT);
}

impl Interactions {
    fn counter(&mut self, kind: &str) -> Option<&mut u32> {
        match kind.trim_end_matches(|ch: char| ch.is_ascii_digit()) {
            "Look" => Some(&mut self.looked),
            "Interact" => Some(&mut self.used),
            "Speak" => Some(&mut self.talked),
            "Take" => Some(&mut self.taken),
            "Photo" => Some(&mut self.photographed),
            _ => None,
        }
    }
}

fn character(name: &str) -> Option<&'static str> {
    CHARACTERS
        .rows()
        .iter()
        .filter(|(prefix, _)| strip_prefix_ci(name, prefix).is_some())
        .max_by_key(|(prefix, _)| prefix.len())
        .map(|(_, name)| *name)
}

fn speaker(line: &str) -> Option<&str> {
    let (rest, number) = line.rsplit_once('_')?;
    number
        .starts_with(|ch: char| ch.is_ascii_digit())
        .then(|| rest.rsplit_once('_').map_or(rest, |(_, speaker)| speaker))
}

#[derive(Default)]
pub struct Tally {
    pub episodes: [Activity; EPISODES],
    characters: BTreeMap<&'static str, Character>,
    places: BTreeMap<String, (u32, Interactions)>,
}

impl Tally {
    pub fn read(facts: &Facts) -> Self {
        let mut tally = Self::default();
        for name in facts.set_names() {
            if let Some(line) = name.strip_prefix(SPOKEN) {
                tally.conversation_line(line);
            } else if let Some(entry) = name.strip_prefix(JOURNAL) {
                tally.journal(entry);
            } else if let Some(object) = name.strip_suffix(TRIGGERED) {
                tally.interaction(object);
            } else if let Some((scene, text)) = name.split_once(TEXT) {
                tally.text(scene, text);
            }
        }
        tally
    }

    fn episode(&mut self, name: &str) -> Option<&mut Activity> {
        self.episodes.get_mut(episode_of(name)? as usize - 1)
    }

    fn character(&mut self, id: &str) -> Option<&mut Character> {
        let name = character(id)?;
        Some(self.characters.entry(name).or_insert_with(|| Character {
            name,
            ..Character::default()
        }))
    }

    fn conversation_line(&mut self, line: &str) {
        if !line.contains(CUE) {
            return;
        }
        if let Some(activity) = self.episode(line) {
            bump(&mut activity.conversation_lines);
        }
        if let Some(character) = speaker(line).and_then(|id| self.character(id)) {
            bump(&mut character.conversation_lines);
        }
    }

    fn journal(&mut self, entry: &str) {
        if let Some(activity) = self.episode(entry) {
            bump(&mut activity.journal_entries);
        } else if let Some(character) = self.character(entry) {
            character.in_journal = true;
        }
    }

    fn interaction(&mut self, object: &str) {
        let Some((object, kind)) = object.rsplit_once('_') else {
            return;
        };
        let Some((episode, rest)) = scene_code(object) else {
            return;
        };
        let Some(count) = self.episodes[episode as usize - 1]
            .interactions
            .counter(kind)
        else {
            return;
        };
        bump(count);
        let (place, target) = rest.split_once('_').unwrap_or((rest, ""));
        let id = object[..SCENE_CODE_LEN + 1 + place.len()].to_owned();
        if id.len() <= MAX_ID_LEN
            && (self.places.len() < MAX_PLACES || self.places.contains_key(&id))
        {
            let (_, interactions) = self
                .places
                .entry(id)
                .or_insert_with(|| (episode, Interactions::default()));
            if let Some(count) = interactions.counter(kind) {
                bump(count);
            }
        }
        if let Some(character) = target
            .strip_prefix(CHARACTER_OBJECT)
            .and_then(|id| self.character(id))
        {
            if kind.starts_with("Look") {
                bump(&mut character.looked);
            } else if kind.starts_with("Speak") {
                bump(&mut character.talked);
            }
        }
    }

    fn text(&mut self, scene: &str, text: &str) {
        let (sender, read) = match text.strip_suffix(TEXT_READ) {
            Some(sender) => (sender, true),
            None => match text.strip_suffix(TEXT_RECEIVED) {
                Some(sender) => (sender, false),
                None => return,
            },
        };
        if let Some(activity) = self.episode(scene) {
            bump(if read {
                &mut activity.texts_read
            } else {
                &mut activity.texts_received
            });
        }
        let sender = scene_code(sender).map_or(sender, |(_, sender)| sender);
        if let Some(character) = self.character(sender) {
            bump(if read {
                &mut character.texts_read
            } else {
                &mut character.texts_received
            });
        }
    }

    pub fn characters(&mut self) -> Vec<Character> {
        std::mem::take(&mut self.characters).into_values().collect()
    }

    pub fn places(&mut self) -> Vec<Place> {
        std::mem::take(&mut self.places)
            .into_iter()
            .map(|(id, (episode, interactions))| Place {
                episode,
                id,
                interactions,
            })
            .collect()
    }
}

pub fn choices(facts: &Facts) -> Vec<Choice> {
    let mut choices: Vec<Choice> = Vec::new();
    for &(id, kind, start, fact, set, outcome, text) in CHOICES.rows() {
        let made = start.is_empty() || facts.is_set(start);
        if !made || facts.is_set(fact) != (set != 0) || choices.iter().any(|c| c.id == id) {
            continue;
        }
        let Some(episode) = episode_of(id) else {
            continue;
        };
        choices.push(Choice {
            episode,
            kind: if kind == MAJOR {
                ChoiceKind::Major
            } else {
                ChoiceKind::Minor
            },
            id,
            outcome,
            text,
        });
    }
    choices
}

pub fn moments(facts: &Facts) -> Vec<Moment> {
    MOMENTS
        .rows()
        .iter()
        .filter(|(fact, _, _)| facts.is_set(fact))
        .map(|&(id, episode, text)| Moment {
            episode: u32::from(episode),
            id,
            text,
        })
        .collect()
}
