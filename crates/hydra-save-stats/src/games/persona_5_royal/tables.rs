use crate::games::shared::table::Table;

pub static ARCANA_NAMES: Table<&str> = Table::new(include_str!("data/arcana_names.tsv"));

pub static PERSONA_ARCANA: Table<(u16, u8)> = Table::new(include_str!("data/persona_arcana.tsv"));
pub static PERSONAS: Table<(u16, &str)> = Table::new(include_str!("data/personas.tsv"));
pub static SKILLS: Table<(u16, &str)> = Table::new(include_str!("data/skills.tsv"));
pub static TRAITS: Table<(u16, &str)> = Table::new(include_str!("data/traits.tsv"));
pub static ITEMS: Table<(u16, &str)> = Table::new(include_str!("data/items.tsv"));
pub static AWARDS: Table<(&str, u8, u32, u32)> = Table::new(include_str!("data/awards.tsv"));
pub static PLACES: Table<(u8, u8, &str, &str)> = Table::new(include_str!("data/places.tsv"));
pub static ACTIVITIES: Table<&str> = Table::new(include_str!("data/activities.tsv"));
pub static BOOKS: Table<u16> = Table::new(include_str!("data/books.tsv"));
pub static CONFIDANT_ABILITIES: Table<(u8, u8, &str)> =
    Table::new(include_str!("data/confidant_abilities.tsv"));

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_data::test_helpers::assert_sorted_by_key;

    #[test]
    fn tables_parse_whole() {
        assert!(ARCANA_NAMES.is_complete());
        assert!(PERSONA_ARCANA.is_complete());
        assert!(PERSONAS.is_complete());
        assert!(SKILLS.is_complete());
        assert!(TRAITS.is_complete());
        assert!(ITEMS.is_complete());
        assert!(AWARDS.is_complete());
        assert!(PLACES.is_complete());
        assert!(ACTIVITIES.is_complete());
        assert!(BOOKS.is_complete());
        assert!(CONFIDANT_ABILITIES.is_complete());
    }

    #[test]
    fn lookup_tables_are_sorted() {
        assert_sorted_by_key(PERSONA_ARCANA.rows(), |(id, _)| *id);
        assert_sorted_by_key(PERSONAS.rows(), |(id, _)| *id);
        assert_sorted_by_key(SKILLS.rows(), |(id, _)| *id);
        assert_sorted_by_key(TRAITS.rows(), |(id, _)| *id);
        assert_sorted_by_key(ITEMS.rows(), |(id, _)| *id);
        assert_sorted_by_key(CONFIDANT_ABILITIES.rows(), |(id, rank, _)| (*id, *rank));
        assert_sorted_by_key(PLACES.rows(), |(major, minor, _, _)| (*major, *minor));
        assert_eq!(AWARDS.rows().len(), 53);
        assert_eq!(ACTIVITIES.rows().len(), 224);
    }
}
