use crate::games::shared::table::Table;

pub type ChoiceRow = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    u8,
    &'static str,
    &'static str,
);

pub static CHOICES: Table<ChoiceRow> = Table::new(include_str!("data/choices.tsv"));
pub static SCENES: Table<(&str, &str, &str)> = Table::new(include_str!("data/scenes.tsv"));
pub static MOMENTS: Table<(&str, u8, &str)> = Table::new(include_str!("data/moments.tsv"));
pub static CHARACTERS: Table<(&str, &str)> = Table::new(include_str!("data/characters.tsv"));

pub const EPISODE_TITLES: [&str; 5] = [
    "Chrysalis",
    "Out of Time",
    "Chaos Theory",
    "Dark Room",
    "Polarized",
];

#[cfg(test)]
mod tests {
    use super::{CHARACTERS, CHOICES, MOMENTS, SCENES};

    const CHOICE_OUTCOMES: usize = 140;
    const SCENE_COUNT: usize = 73;

    #[test]
    fn every_row_of_every_table_reads() {
        assert!(CHOICES.is_complete());
        assert!(SCENES.is_complete());
        assert!(MOMENTS.is_complete());
        assert!(CHARACTERS.is_complete());
        assert_eq!(CHOICES.rows().len(), CHOICE_OUTCOMES);
        assert_eq!(SCENES.rows().len(), SCENE_COUNT);
    }
}
