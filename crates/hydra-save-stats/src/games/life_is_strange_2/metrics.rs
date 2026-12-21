use super::document::{Activity, EPISODES, Interaction, MAX_COUNT, MAX_PLAY_TIME_SECONDS, count};
use crate::formats::gvas::Value;

const COUNTER: &str = "ELIS2MetricsCounters::";
const TIME_COUNTER: &str = "ELIS2MetricsTimeCounters::";

#[derive(Clone, Copy, Default)]
pub struct Section {
    pub seconds: u64,
    pub seconds_with_pauses: u64,
    pub activity: Activity,
}

fn entries<'a>(section: &'a Value, name: &str) -> impl Iterator<Item = (&'a str, &'a Value)> {
    section
        .get(name)
        .and_then(Value::as_map)
        .unwrap_or_default()
        .iter()
        .filter_map(|(key, value)| Some((key.as_str()?, value)))
}

fn seconds(value: f64) -> u64 {
    value.clamp(0.0, MAX_PLAY_TIME_SECONDS as f64) as u64
}

impl Section {
    fn read(section: &Value) -> Self {
        let mut read = Self::default();
        let activity = &mut read.activity;
        for (key, value) in entries(section, "Counters") {
            let value = value.as_i64().map_or(0, count);
            match key.strip_prefix(COUNTER).unwrap_or(key) {
                "OpenDiary" => activity.journal_opened = value,
                "DynamicDialogAnswers" => activity.dynamic_dialogue_answers = value,
                "DrawingSequence" => activity.drawing_sequences = value,
                "DanielCall" => activity.daniel_called = value,
                _ => {}
            }
        }
        for (key, value) in entries(section, "InteractionCounters") {
            let part = |name| value.get(name).and_then(Value::as_i64).map_or(0, count);
            let value = Interaction {
                total: part("Total"),
                unique: part("Unique"),
            };
            match key {
                "Look" => activity.looked = value,
                "InspectorTool" => activity.inspected = value,
                "Pickup" => activity.picked_up = value,
                "Dialogue" => activity.conversations = value,
                "DanielInteraction" => activity.daniel_interactions = value,
                "Power" => activity.powers_used = value,
                "Collectible" => activity.souvenirs_found = value,
                "ZenSequence" => activity.zen_moments = value,
                "Other" => activity.other_interactions = value,
                _ => {}
            }
        }
        for (key, value) in entries(section, "TimeCounters") {
            let value = value.as_f64().map_or(0, seconds);
            match key.strip_prefix(TIME_COUNTER).unwrap_or(key) {
                "PauseExcluded" => read.seconds = value,
                "PauseIncluded" => read.seconds_with_pauses = value,
                "Zen" => read.activity.zen_seconds = value,
                _ => {}
            }
        }
        read
    }
}

pub fn episodes(checkpoint: &Value) -> [Option<Section>; EPISODES] {
    let sections = checkpoint
        .get("MetricsSaveData")
        .and_then(|metrics| metrics.get("MetricsBySection")?.as_map())
        .unwrap_or_default();
    std::array::from_fn(|index| {
        let name = format!("E{}", index + 1);
        sections
            .iter()
            .find(|(key, _)| key.as_str() == Some(&name))
            .map(|(_, section)| Section::read(section))
    })
}

impl Interaction {
    fn add(&mut self, other: Self) {
        self.total = self.total.saturating_add(other.total).min(MAX_COUNT);
        self.unique = self.unique.saturating_add(other.unique).min(MAX_COUNT);
    }
}

impl Activity {
    pub fn add(&mut self, other: &Self) {
        for (sum, value) in [
            (&mut self.looked, other.looked),
            (&mut self.inspected, other.inspected),
            (&mut self.picked_up, other.picked_up),
            (&mut self.conversations, other.conversations),
            (&mut self.daniel_interactions, other.daniel_interactions),
            (&mut self.powers_used, other.powers_used),
            (&mut self.souvenirs_found, other.souvenirs_found),
            (&mut self.zen_moments, other.zen_moments),
            (&mut self.other_interactions, other.other_interactions),
        ] {
            sum.add(value);
        }
        for (sum, value) in [
            (&mut self.journal_opened, other.journal_opened),
            (
                &mut self.dynamic_dialogue_answers,
                other.dynamic_dialogue_answers,
            ),
            (&mut self.drawing_sequences, other.drawing_sequences),
            (&mut self.daniel_called, other.daniel_called),
        ] {
            *sum = sum.saturating_add(value).min(MAX_COUNT);
        }
        self.zen_seconds = (self.zen_seconds + other.zen_seconds).min(MAX_PLAY_TIME_SECONDS);
    }
}
