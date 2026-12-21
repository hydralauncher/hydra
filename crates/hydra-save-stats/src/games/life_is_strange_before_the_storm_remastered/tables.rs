use super::document::EPISODES;
use crate::games::shared::table::Table;

pub static CHOICE_TOPICS: Table<(&str, &str)> = Table::new(include_str!("data/choices.tsv"));

pub const EPISODE_TITLES: [&str; EPISODES] =
    ["Awake", "Brave New World", "Hell Is Empty", "Farewell"];

pub const BACKTALK_OPPONENTS: [(&str, &str); 8] = [
    ("bouncer", "Bouncer"),
    ("david", "David Madsen"),
    ("drew", "Drew North"),
    ("picnickers", "Picnickers"),
    ("wells", "Principal Wells"),
    ("frank", "Frank Bowers"),
    ("skip", "Skip Matthews"),
    ("eliot", "Eliot Hampden"),
];

#[cfg(test)]
mod tests {
    use super::CHOICE_TOPICS;

    const CHOICES: usize = 37;

    #[test]
    fn every_row_reads() {
        assert!(CHOICE_TOPICS.is_complete());
        assert_eq!(CHOICE_TOPICS.rows().len(), CHOICES);
    }
}
