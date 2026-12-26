//! Big Picture's data side, with no UI dependency.
//!
//! - [`helpers`]: the shared helpers, except the navigation ones (the
//!   shell's `hydra-bp-nav`) and the gamepad ones (`hydra-gamepad`).
//! - The stores' fetching, caching and refreshing as plain services the
//!   pages call.
//!
//! Records stay JSON objects, as in the rest of Hydra: a field this crate
//! does not know about survives untouched.

pub mod achievement_list;
pub mod collections;
pub mod description;
pub mod download_moves;
pub mod downloads;
pub mod events;
pub mod format;
pub mod game_details;
pub mod game_download_options;
pub mod helpers;
pub mod library;
pub mod library_page;
pub mod running_games;
pub mod saves;
pub mod search;
pub mod toast;

/// A JSON record (a library game, shop assets, a repack, preferences).
pub type Obj = serde_json::Map<String, serde_json::Value>;

/// The value at `key`, unless it is missing or null.
pub(crate) fn field<'a>(record: Option<&'a Obj>, key: &str) -> Option<&'a serde_json::Value> {
    record?.get(key).filter(|value| !value.is_null())
}

/// The value at `key` as a string (an empty string is kept).
pub(crate) fn text<'a>(record: Option<&'a Obj>, key: &str) -> Option<&'a str> {
    field(record, key).and_then(serde_json::Value::as_str)
}

/// Whether a value counts as set: null, false, 0, NaN and "" don't.
pub(crate) fn truthy(value: Option<&serde_json::Value>) -> bool {
    use serde_json::Value;
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
