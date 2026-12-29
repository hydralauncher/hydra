//! The user's game collections as the library page holds them, and the cards
//! of the collection browser. The main window loads them
//! (`services::collections::load`) and hands Big Picture each answer.

use hydra_core::library::compare_titles;
use serde_json::{Value, json};

use crate::events::DataEvent;
use crate::library_page::CONCEALED_TAB;

/// The most collections an account holds.
pub const MAX_COLLECTIONS: usize = 30;
/// The longest collection name.
pub const MAX_NAME_LENGTH: usize = 60;

/// The collections' state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CollectionsState {
    /// The collections as the API sends them.
    pub collections: Vec<Value>,
    pub has_loaded_collections: bool,
    pub has_failed_to_load_collections: bool,
}

impl CollectionsState {
    /// The answer to a load: anything but an array is an empty list. When a
    /// later load fails, the list from before stays.
    pub fn apply<E>(&mut self, result: Result<Value, E>) {
        match result {
            Ok(Value::Array(collections)) => {
                self.collections = collections;
                self.has_loaded_collections = true;
                self.has_failed_to_load_collections = false;
            }
            Ok(_) => {
                self.collections = Vec::new();
                self.has_loaded_collections = true;
                self.has_failed_to_load_collections = false;
            }
            Err(_) => {
                self.has_failed_to_load_collections = !self.has_loaded_collections;
            }
        }
    }

    /// A collection was made or renamed.
    pub fn put(&mut self, id: &str, name: &str) {
        self.remove(id);
        self.collections.push(json!({ "id": id, "name": name }));
    }

    /// A collection was deleted.
    pub fn remove(&mut self, id: &str) {
        self.collections
            .retain(|c| c.get("id").and_then(Value::as_str) != Some(id));
    }

    /// The collections' ids and names, by name.
    pub fn sorted(&self) -> Vec<(String, String)> {
        let text = |c: &Value, key: &str| Some(c.get(key)?.as_str()?.to_string());
        let mut items: Vec<(String, String)> = self
            .collections
            .iter()
            .filter_map(|c| Some((text(c, "id")?, text(c, "name")?)))
            .collect();
        items.sort_by(|a, b| compare_titles(&a.1, &b.1));
        items
    }

    /// Loads again on a library batch and on the window's library update.
    pub fn on_event(event: &DataEvent) -> bool {
        matches!(
            event,
            DataEvent::LibraryBatchComplete | DataEvent::LibraryUpdate
        )
    }
}

/// Another collection than `except` has this name (case doesn't count).
pub fn name_taken(collections: &[(String, String)], name: &str, except: Option<&str>) -> bool {
    let name = name.trim().to_lowercase();
    collections
        .iter()
        .any(|(id, other)| except != Some(id) && other.trim().to_lowercase() == name)
}

/// The number of the name an unnamed collection gets ("Collection 4"): one
/// more than there are collections, past the names in use.
pub fn free_number(collections: &[(String, String)], name: impl Fn(usize) -> String) -> usize {
    (collections.len() + 1..)
        .find(|n| !name_taken(collections, &name(*n), None))
        .unwrap_or(1)
}

/// What the collection browser's cards stand for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Card {
    Create,
    SignIn,
    Retry,
    All,
    Concealed,
    Collection(String),
}

impl Card {
    /// The library tab it opens.
    pub fn tab(&self) -> Option<&str> {
        match self {
            Card::All => Some("all"),
            Card::Concealed => Some(CONCEALED_TAB),
            Card::Collection(id) => Some(id),
            _ => None,
        }
    }

    pub fn key(&self) -> &str {
        match self {
            Card::Create => "create",
            Card::SignIn => "sign-in",
            Card::Retry => "retry",
            card => card.tab().unwrap_or_default(),
        }
    }
}

/// How the account's collections can be used now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Ready,
    SignedOut,
    Failed,
}

/// The browser's cards in order.
pub fn browser_cards(
    access: Access,
    has_concealed: bool,
    collections: &[(String, String)],
) -> Vec<Card> {
    match access {
        Access::SignedOut => vec![Card::SignIn, Card::All],
        Access::Failed => vec![Card::Retry, Card::All],
        Access::Ready => [Card::Create, Card::All]
            .into_iter()
            .chain(has_concealed.then_some(Card::Concealed))
            .chain(
                collections
                    .iter()
                    .map(|(id, _)| Card::Collection(id.clone())),
            )
            .collect(),
    }
}

/// The card focused when the browser opens on `tab`.
pub fn first_card(cards: &[Card], tab: &str, all_from_browser: bool) -> usize {
    let open = cards
        .iter()
        .position(|c| c.tab() == Some(tab) && (*c != Card::All || all_from_browser));
    open.or_else(|| cards.iter().position(|c| matches!(c, Card::Collection(_))))
        .unwrap_or(0)
}

/// The collection that takes the focus once `removed` is gone: the next one,
/// else the one before it.
pub fn after_removal(collections: &[(String, String)], removed: &str) -> Option<String> {
    let index = collections.iter().position(|(id, _)| id == removed)?;
    collections
        .get(index + 1)
        .or_else(|| collections.get(index.checked_sub(1)?))
        .map(|(id, _)| id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collections(names: &[&str]) -> Vec<(String, String)> {
        names
            .iter()
            .enumerate()
            .map(|(i, name)| (format!("c{i}"), name.to_string()))
            .collect()
    }

    fn number(list: &[(String, String)]) -> usize {
        free_number(list, |n| format!("Collection {n}"))
    }

    #[test]
    fn an_unnamed_collection_skips_the_names_in_use() {
        assert_eq!(number(&[]), 1);
        assert_eq!(number(&collections(&["A", "collection 3 "])), 4);
        assert_eq!(number(&collections(&["Collection 1"])), 2);
    }

    #[test]
    fn a_failed_reload_keeps_the_collections() {
        let mut state = CollectionsState::default();
        state.apply::<()>(Err(()));
        assert!(state.has_failed_to_load_collections);
        state.apply::<()>(Ok(json!([{ "id": "a", "name": "A" }])));
        state.apply::<()>(Err(()));
        assert!(!state.has_failed_to_load_collections);
        assert_eq!(state.sorted().len(), 1);
        state.put("a", "B");
        assert_eq!(state.sorted(), [("a".to_string(), "B".to_string())]);
    }

    #[test]
    fn a_renamed_collection_can_keep_its_own_name() {
        let list = collections(&["Trains", "Puzzles"]);
        assert!(name_taken(&list, " trains", None));
        assert!(!name_taken(&list, "TRAINS", Some("c0")));
        assert!(name_taken(&list, "puzzles", Some("c0")));
    }

    #[test]
    fn the_browser_opens_on_the_open_collection() {
        let cards = browser_cards(Access::Ready, true, &collections(&["A", "B"]));
        assert_eq!(cards.len(), 5);
        assert_eq!(first_card(&cards, "c1", false), 4);
        assert_eq!(first_card(&cards, "all", false), 3);
        assert_eq!(first_card(&cards, "all", true), 1);
        assert_eq!(first_card(&cards, CONCEALED_TAB, false), 2);
        let empty = browser_cards(Access::Ready, false, &[]);
        assert_eq!(first_card(&empty, "all", false), 0);
    }

    #[test]
    fn signed_out_or_failed_only_offers_the_way_back() {
        let list = collections(&["A"]);
        assert_eq!(
            browser_cards(Access::SignedOut, true, &list),
            [Card::SignIn, Card::All]
        );
        assert_eq!(
            browser_cards(Access::Failed, true, &list),
            [Card::Retry, Card::All]
        );
    }

    #[test]
    fn the_focus_moves_to_the_next_collection_after_a_removal() {
        let list = collections(&["A", "B", "C"]);
        assert_eq!(after_removal(&list, "c1").as_deref(), Some("c2"));
        assert_eq!(after_removal(&list, "c2").as_deref(), Some("c1"));
        assert_eq!(after_removal(&list[..1], "c0"), None);
    }
}
