//! The install hints of each game whose save rules were last loaded.
//!
//! Every flow loads a game's rules before it resolves paths (discovery,
//! the save folder, custom path checks, restore), so path resolution reads
//! the hints from here and all of them agree on `<base>`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use super::types::SaveRuleHints;

type Registry = Mutex<HashMap<(String, String), SaveRuleHints>>;

static HINTS: OnceLock<Registry> = OnceLock::new();

fn key(shop: &str, object_id: &str) -> (String, String) {
    (shop.to_ascii_lowercase(), object_id.to_string())
}

pub(crate) fn remember(shop: &str, object_id: &str, hints: &SaveRuleHints) {
    let registry = HINTS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut registry = registry.lock().unwrap_or_else(|error| error.into_inner());
    if hints.is_empty() {
        registry.remove(&key(shop, object_id));
    } else {
        registry.insert(key(shop, object_id), hints.clone());
    }
}

pub(crate) fn hints_for(shop: &str, object_id: &str) -> SaveRuleHints {
    HINTS
        .get()
        .and_then(|registry| {
            registry
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(&key(shop, object_id))
                .cloned()
        })
        .unwrap_or_default()
}
