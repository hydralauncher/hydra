use crate::games::shared::table::Table;

pub static ARCANA_NAMES: Table<&str> = Table::new(include_str!("data/arcana_names.tsv"));

pub static PERSONA_ARCANA: Table<(u16, u8)> = Table::new(include_str!("data/persona_arcana.tsv"));
pub static PERSONAS: Table<(u16, &str)> = Table::new(include_str!("data/personas.tsv"));
pub static ITEMS: Table<(u16, &str)> = Table::new(include_str!("data/items.tsv"));
pub static ITEMS_ASTREA: Table<(u16, &str)> = Table::new(include_str!("data/items_astrea.tsv"));
pub static SKILLS: Table<(u16, &str)> = Table::new(include_str!("data/skills.tsv"));
pub static REQUESTS: Table<(u8, u16, &str)> = Table::new(include_str!("data/requests.tsv"));

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_data::test_helpers::assert_sorted_by_key;

    #[test]
    fn tables_parse_whole() {
        assert!(ARCANA_NAMES.is_complete());
        assert!(PERSONA_ARCANA.is_complete());
        assert!(PERSONAS.is_complete());
        assert!(ITEMS.is_complete());
        assert!(ITEMS_ASTREA.is_complete());
        assert!(SKILLS.is_complete());
        assert!(REQUESTS.is_complete());
    }

    #[test]
    fn lookup_tables_are_sorted() {
        assert_sorted_by_key(PERSONA_ARCANA.rows(), |(id, _)| *id);
        assert_sorted_by_key(PERSONAS.rows(), |(id, _)| *id);
        assert_sorted_by_key(ITEMS.rows(), |(id, _)| *id);
        assert_sorted_by_key(ITEMS_ASTREA.rows(), |(id, _)| *id);
        assert_sorted_by_key(SKILLS.rows(), |(id, _)| *id);
    }
}
