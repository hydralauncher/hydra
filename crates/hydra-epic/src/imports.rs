//! Dropping imported Epic data from the local library when the link (or the
//! Hydra account) changes.
//!
//! An imported game carries `hasActiveEpicImport`, `epicImportScope`
//! (`{ environment, userId, connectionId }`) and `epicPlayTimeInMilliseconds`.
//! Games that exist only because of the import (`source: "epic"`) are hidden.

use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::session::AuthContext;

fn has_import_fields(game: &Map<String, Value>) -> bool {
    game.get("hasActiveEpicImport").and_then(Value::as_bool) == Some(true)
        || game.get("epicImportScope").is_some_and(|s| !s.is_null())
        || game
            .get("epicPlayTimeInMilliseconds")
            .and_then(Value::as_f64)
            .is_some_and(|ms| ms != 0.0)
}

pub fn matches_scope(
    game: &Map<String, Value>,
    environment: &str,
    user_id: &str,
    connection_id: Option<&str>,
) -> bool {
    let Some(scope) = game.get("epicImportScope").filter(|s| s.is_object()) else {
        return false;
    };
    let field = |key: &str| scope.get(key).and_then(Value::as_str);
    field("environment") == Some(environment)
        && field("userId") == Some(user_id)
        && connection_id.is_none_or(|id| field("connectionId") == Some(id))
}

fn cleared(game: &Map<String, Value>, clear_remote_id: bool, exclusive: bool) -> Value {
    let mut game = game.clone();
    game.insert("epicPlayTimeInMilliseconds".into(), json!(0));
    game.insert("hasActiveEpicImport".into(), json!(false));
    game.remove("epicImportScope");
    if clear_remote_id {
        game.insert("remoteId".into(), Value::Null);
    }
    if exclusive {
        game.insert("isDeleted".into(), json!(true));
    }
    Value::Object(game)
}

fn is_exclusive(game: &Map<String, Value>) -> bool {
    // there are no queued Hydra claims to wait for
    game.get("source").and_then(Value::as_str) == Some("epic")
}

/// The imports of one account/link (all when `context` is None). Returns how
/// many games changed.
pub fn clear_imports(
    db: &Db,
    context: Option<(&str, &str)>,
    connection_id: Option<&str>,
    account_changed: bool,
    current: &dyn Fn() -> bool,
) -> usize {
    if !current() {
        return 0;
    }
    let mut updates = Vec::new();
    for (key, game) in db.entries::<Value>(keys::GAMES).unwrap_or_default() {
        let Some(game) = game.as_object() else {
            continue;
        };
        if !has_import_fields(game) {
            continue;
        }
        if let Some((environment, user_id)) = context
            && !matches_scope(game, environment, user_id, connection_id)
        {
            continue;
        }
        let exclusive = is_exclusive(game);
        updates.push((key, cleared(game, account_changed || exclusive, exclusive)));
    }
    if !current() {
        return 0;
    }
    for (key, value) in &updates {
        let _ = db.put_in(keys::GAMES, key, value);
    }
    updates.len()
}

/// The links [`clear_stale_imports`] keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkFilter<'a> {
    /// Any link of the current account is kept.
    Any,
    /// No link is current; every import goes.
    None,
    /// Only this link's imports are kept.
    Only(&'a str),
}

/// Imports that don't belong to the current account (and link). Returns how
/// many games changed.
pub fn clear_stale_imports(
    db: &Db,
    context: Option<&AuthContext>,
    link: LinkFilter,
    current: &dyn Fn() -> bool,
) -> usize {
    if !current() {
        return 0;
    }
    let mut updates = Vec::new();
    for (key, game) in db.entries::<Value>(keys::GAMES).unwrap_or_default() {
        let Some(game) = game.as_object() else {
            continue;
        };
        if !has_import_fields(game) {
            continue;
        }
        let in_account =
            context.is_some_and(|c| matches_scope(game, &c.environment, &c.user_id, None));
        let keep = in_account
            && match link {
                LinkFilter::Any => true,
                LinkFilter::None => false,
                LinkFilter::Only(id) => {
                    game.get("epicImportScope")
                        .and_then(|s| s.get("connectionId"))
                        .and_then(Value::as_str)
                        == Some(id)
                }
            };
        if keep {
            continue;
        }
        let exclusive = is_exclusive(game);
        updates.push((key, cleared(game, !(in_account && !exclusive), exclusive)));
    }
    if !current() {
        return 0;
    }
    for (key, value) in &updates {
        let _ = db.put_in(keys::GAMES, key, value);
    }
    updates.len()
}

/// A game as the current account may see it.
pub fn contextual_game(game: &Value, context: Option<(&str, &str)>) -> Value {
    let Some(map) = game.as_object() else {
        return game.clone();
    };
    if !has_import_fields(map) && map.get("source").and_then(Value::as_str) != Some("epic") {
        return game.clone();
    }
    if let Some((environment, user_id)) = context
        && matches_scope(map, environment, user_id, None)
    {
        return game.clone();
    }
    let mut hidden = map.clone();
    hidden.insert("hasActiveEpicImport".into(), json!(false));
    hidden.insert("epicPlayTimeInMilliseconds".into(), json!(0));
    hidden.remove("epicImportScope");
    if map.get("source").and_then(Value::as_str) == Some("epic") {
        hidden.insert("isDeleted".into(), json!(true));
    }
    Value::Object(hidden)
}
