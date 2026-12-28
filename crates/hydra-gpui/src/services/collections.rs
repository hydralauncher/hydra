//! The user's collections (`/profile/games/collections`), shared by the
//! library page and the game context menu. The collection context menu and
//! its modals are in collection_modals.rs.

use gpui::{App, AppContext, Entity, Global};
use hydra_core::api::{ApiError, HydraApi, Options};
use hydra_core::library_actions;
use hydra_db::Db;
use serde_json::{Value, json};

use crate::{app, ui_thread};

#[derive(Clone, Default)]
pub struct Collections {
    /// (id, name)
    pub items: Vec<(String, String)>,
    pub loaded: bool,
    pub failed: bool,
    pub loading: bool,
    /// Something changed while a load was running: load once more.
    stale: bool,
}

struct CollectionsGlobal(Entity<Collections>);

impl Global for CollectionsGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|_| Collections::default());
    cx.set_global(CollectionsGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<Collections>> {
    cx.try_global::<CollectionsGlobal>().map(|g| g.0.clone())
}

fn auth() -> Options {
    Options {
        needs_auth: true,
        ..Default::default()
    }
}

/// `GET /profile/games/collections` (authenticated), unparsed. Blocking: a
/// worker.
fn fetch(api: &HydraApi) -> Result<Value, ApiError> {
    api.get("/profile/games/collections", &[], auth())
}

/// `POST /profile/games/collections`: the new collection's id. Blocking.
pub fn create(api: &HydraApi, name: &str) -> Result<String, ApiError> {
    let collection = api.post(
        "/profile/games/collections",
        &json!({ "name": name }),
        auth(),
    )?;
    let id = collection.get("id").and_then(Value::as_str);
    Ok(id.unwrap_or_default().to_string())
}

/// `PUT /profile/games/collections/:id`. Blocking.
pub fn rename(api: &HydraApi, id: &str, name: &str) -> Result<(), ApiError> {
    api.put(
        &format!("/profile/games/collections/{id}"),
        &json!({ "name": name }),
        auth(),
    )
    .map(|_| ())
}

/// The custom games in the collection, each with its other collections: the
/// account doesn't hold them, so [`delete`] takes them out here.
pub fn custom_games_in<'a>(
    id: &str,
    games: impl Iterator<Item = &'a hydra_core::library::LibraryGame>,
) -> Vec<(String, Vec<String>)> {
    games
        .filter(|game| game.shop() == "custom")
        .filter_map(|game| {
            let ids = game.collection_ids();
            ids.iter().any(|c| c == id).then(|| {
                (
                    game.object_id().to_string(),
                    ids.into_iter().filter(|c| c != id).collect(),
                )
            })
        })
        .collect()
}

/// `DELETE /profile/games/collections/:id`, then `custom` (see
/// [`custom_games_in`]) leaves it too. Blocking.
pub fn delete(
    api: &HydraApi,
    db: &Db,
    id: &str,
    custom: &[(String, Vec<String>)],
) -> Result<(), ApiError> {
    api.delete(&format!("/profile/games/collections/{id}"), auth())?;
    for (object_id, ids) in custom {
        library_actions::assign_collections(db, api, "custom", object_id, ids)
            .map_err(|error| ApiError::Network(error.to_string()))?;
    }
    Ok(())
}

/// Why the server refused a collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NameTaken,
    NameRequired,
    LimitReached,
}

pub fn refusal(error: &ApiError) -> Option<Refusal> {
    let message = match error {
        ApiError::Status {
            body: Some(body), ..
        } => body.get("message").and_then(Value::as_str),
        _ => None,
    };
    let text = error.to_string() + message.unwrap_or_default();
    [
        ("game/collection-name-already-in-use", Refusal::NameTaken),
        ("game/collection-name-required", Refusal::NameRequired),
        ("game/collection-limit-reached", Refusal::LimitReached),
    ]
    .into_iter()
    .find_map(|(code, refusal)| text.contains(code).then_some(refusal))
}

/// GET /profile/games/collections (signed in, one request at a time). Big
/// Picture's library follows the same answers.
pub fn load(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    if !app::api().is_logged_in() {
        return;
    }
    if entity.read(cx).loading {
        entity.update(cx, |c, _| c.stale = true);
        return;
    }
    entity.update(cx, |c, cx| {
        c.loading = true;
        cx.notify();
    });
    let api = app::api();
    ui_thread::spawn(
        "collections",
        move || fetch(&api),
        move |result, cx| {
            crate::big_picture::collections_loaded(&result, cx);
            let stale = entity.update(cx, |c, cx| {
                c.loading = false;
                match result {
                    Ok(Value::Array(items)) => {
                        c.items = items
                            .iter()
                            .filter_map(|v| {
                                Some((
                                    v.get("id")?.as_str()?.to_string(),
                                    v.get("name")?.as_str()?.to_string(),
                                ))
                            })
                            .collect();
                        c.loaded = true;
                        c.failed = false;
                    }
                    Ok(other) => {
                        log::warn!(
                            target: "renderer",
                            "Expected an array from /profile/games/collections, received {other}"
                        );
                        c.items.clear();
                        c.loaded = true;
                    }
                    Err(error) => {
                        log::error!(target: "renderer", "collections: {error}");
                        c.failed = true;
                    }
                }
                cx.notify();
                std::mem::take(&mut c.stale)
            });
            if stale {
                load(cx);
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_s_reasons_are_told_apart() {
        let error = |message: &str| ApiError::Status {
            status: 400,
            body: Some(json!({ "message": message })),
        };
        assert_eq!(
            refusal(&error("game/collection-name-already-in-use")),
            Some(Refusal::NameTaken)
        );
        assert_eq!(
            refusal(&error("game/collection-limit-reached")),
            Some(Refusal::LimitReached)
        );
        assert_eq!(refusal(&error("other")), None);
        assert_eq!(refusal(&ApiError::Network("down".into())), None);
    }
}
