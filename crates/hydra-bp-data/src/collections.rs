//! The user's game collections: `GET /profile/games/collections` (signed
//! in), again after a library batch and the window's library update.
//!
//! The request is the main window's (`services::collections::fetch`); the
//! state stays here because it differs from the main window's store: a
//! failed load empties the list and clears "loaded" (the page then falls
//! back from a collection tab to All), and it reloads on the window's
//! library events, which the main window's store doesn't follow.

use serde_json::Value;

use crate::events::DataEvent;

/// The collections' state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CollectionsState {
    /// The collections as the API sends them.
    pub collections: Vec<Value>,
    pub has_loaded_collections: bool,
    pub has_failed_to_load_collections: bool,
}

impl CollectionsState {
    /// The result of [`fetch_collections`]: a non-array answer is an empty
    /// list; a failure empties the list and marks it failed.
    pub fn apply(&mut self, result: Result<Value, hydra_core::api::ApiError>) {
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
                self.collections = Vec::new();
                self.has_loaded_collections = false;
                self.has_failed_to_load_collections = true;
            }
        }
    }

    /// Loads again on a library batch and on the window's library update.
    pub fn on_event(event: &DataEvent) -> bool {
        matches!(
            event,
            DataEvent::LibraryBatchComplete | DataEvent::LibraryUpdate
        )
    }
}
