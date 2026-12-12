//! The user's collections (`/profile/games/collections`), shared by the
//! library page and the game context menu. The collection context menu and
//! its modals are in collection_modals.rs.

use gpui::{App, AppContext, Entity, Global};
use hydra_core::api::{ApiError, HydraApi, Options};
use serde_json::Value;

use crate::{app, ui_thread};

#[derive(Clone, Default)]
pub struct Collections {
    /// (id, name)
    pub items: Vec<(String, String)>,
    pub loaded: bool,
    pub failed: bool,
    pub loading: bool,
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

/// `GET /profile/games/collections` (authenticated), unparsed. Blocking: a
/// worker. Big Picture's library page keeps its own state over it.
pub fn fetch(api: &HydraApi) -> Result<Value, ApiError> {
    api.get(
        "/profile/games/collections",
        &[],
        Options {
            needs_auth: true,
            ..Default::default()
        },
    )
}

/// GET /profile/games/collections (signed in, one request at a time).
pub fn load(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    if !app::api().is_logged_in() || entity.read(cx).loading {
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
            entity.update(cx, |c, cx| {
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
            });
        },
    );
}
