//! The collections of a game and whether it is concealed, on their way to
//! the account (`hydra_bp_data::saves`): the page shows the choices over the
//! library it has. They outlive the page, so a closed window doesn't lose
//! the last one.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;

use gpui::App;
use hydra_bp_data::saves::{Next, Saves};
use hydra_bp_data::toast::ToastOptions;
use hydra_core::api::HydraApi;
use hydra_core::library::{LibraryGame, Presentation};
use hydra_core::library_actions::{self, ActionError, Visibility};
use hydra_db::Db;
use serde_json::json;

use super::actions::failure;
use crate::big_picture::components::toast;
use crate::big_picture::library;

#[derive(Default)]
struct State {
    collections: Saves<Vec<String>>,
    concealed: Saves<bool>,
    /// The key of the row each game was in when a choice was made on it.
    rows: HashMap<String, String>,
    /// Moves with every change of what the page shows.
    revision: u64,
    /// The sign-in the choices were made in (`HydraApi::auth_generation`).
    account: u64,
}

impl State {
    /// Another account, or none: the choices made before are not its own.
    fn follow_account(&mut self, account: u64) {
        if self.account != account {
            *self = State {
                account,
                revision: self.revision + 1,
                ..State::default()
            };
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let account = crate::app::api().auth_generation();
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        state.follow_account(account);
        f(&mut state)
    })
}

/// The row a choice was made on: all its games follow it.
#[derive(Clone)]
struct Row {
    key: String,
    /// (shop, object id)
    members: Vec<(String, String)>,
    title: String,
    icon: Option<String>,
    /// The sign-in the choice was made in.
    account: u64,
}

impl Row {
    fn of(row: &Presentation) -> Self {
        let keys = || row.members.iter().map(LibraryGame::identity_key);
        // the same whichever of the games stands for the row now
        let key = keys().min().unwrap_or_default();
        let account = with(|state| {
            state.rows.extend(keys().map(|game| (game, key.clone())));
            state.account
        });
        Row {
            key,
            members: row
                .members
                .iter()
                .map(|m| (m.shop().to_string(), m.object_id().to_string()))
                .collect(),
            title: row.game.title().to_string(),
            icon: row.game.str("iconUrl").map(str::to_string),
            account,
        }
    }
}

/// Adds the row's games to a collection, or takes them out.
pub fn toggle_member(row: &Presentation, collection: &str) {
    let row_of = Row::of(row);
    let send = with(|state| {
        // the row is as old as the last frame
        let mut ids = state
            .collections
            .wanted(&row_of.key)
            .cloned()
            .unwrap_or_else(|| row.game.collection_ids());
        if ids.iter().any(|id| id == collection) {
            ids.retain(|id| id != collection);
        } else {
            ids.push(collection.to_string());
        }
        state.revision += 1;
        state.collections.choose(&row_of.key, ids)
    });
    if let Some(ids) = send {
        send_collections(row_of, ids);
    }
}

/// Conceals the row's games, or shows them in the library again.
pub fn toggle_concealed(row: &Presentation) {
    let row_of = Row::of(row);
    let send = with(|state| {
        let concealed = state.concealed.wanted(&row_of.key).copied();
        let conceal = !concealed.unwrap_or_else(|| row.game.flag("isConcealed"));
        state.revision += 1;
        state.concealed.choose(&row_of.key, conceal)
    });
    if let Some(conceal) = send {
        send_concealed(row_of, conceal);
    }
}

/// Asks the account for a change of every game of the row, off the UI thread.
/// When the account changes meanwhile, nothing more is sent and `done` doesn't
/// run: the choice went with the account.
fn send<T>(
    name: &str,
    row: Row,
    ask: impl Fn(&Db, &HydraApi, &str, &str) -> Result<T, ActionError> + Send + 'static,
    done: impl FnOnce(Row, bool, &mut App) + Send + 'static,
) {
    let (db, api) = (crate::app::db(), crate::app::api());
    let members = row.members.clone();
    let account = row.account;
    crate::ui_thread::spawn(
        name,
        move || {
            members
                .iter()
                .take_while(|_| api.is_generation_current(account))
                .try_for_each(|(shop, object_id)| ask(&db, &api, shop, object_id).map(|_| ()))
                .map_err(|error| error.to_string())
        },
        move |result, cx| {
            if !crate::app::api().is_generation_current(row.account) {
                return;
            }
            if let Err(error) = &result {
                log::error!("Failed to update the game in the library: {error}");
            }
            done(row, result.is_ok(), cx);
        },
    );
}

fn send_collections(row: Row, ids: Vec<String>) {
    send(
        "bp-assign-collections",
        row,
        move |db, api, shop, object_id| {
            library_actions::assign_collections(db, api, shop, object_id, &ids)
        },
        |row, ok, cx| {
            match answered(|state| &mut state.collections, &row, ok) {
                Next::Send(ids) => return send_collections(row, ids),
                Next::Saved(_) => {}
                Next::Failed => failure(cx, "Failed to update collection"),
            }
            show_library(cx);
        },
    );
}

fn send_concealed(row: Row, conceal: bool) {
    send(
        "bp-conceal",
        row,
        move |db, api, shop, object_id| {
            library_actions::set_visibility(
                db,
                api,
                shop,
                object_id,
                Visibility::Concealed,
                conceal,
            )
        },
        |row, ok, cx| {
            match answered(|state| &mut state.concealed, &row, ok) {
                Next::Send(conceal) => return send_concealed(row, conceal),
                Next::Saved(concealed) => {
                    let key = if concealed {
                        "big_picture.library_game_concealed"
                    } else {
                        "big_picture.library_game_revealed"
                    };
                    let message = crate::app::tr_with(key, &[("game", row.title.into())]);
                    toast::show_success(
                        "Game visibility updated",
                        ToastOptions {
                            message: Some(message.to_string()),
                            image_url: row.icon,
                            ..Default::default()
                        },
                        cx,
                    );
                }
                Next::Failed => failure(cx, "Could not update game visibility"),
            }
            show_library(cx);
        },
    );
}

fn answered<V: Clone + PartialEq>(
    saves: impl FnOnce(&mut State) -> &mut Saves<V>,
    row: &Row,
    ok: bool,
) -> Next<V> {
    let next_load = library::next_load();
    with(|state| {
        state.revision += 1;
        saves(state).answered(&row.key, ok, next_load)
    })
}

/// Reads the library again, and draws what changed meanwhile.
fn show_library(cx: &mut App) {
    crate::shell::reload_library(cx);
    library::reload(cx);
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

pub fn revision() -> u64 {
    with(|state| state.revision)
}

/// The library's games with the choices on their way: the shown ones and
/// the concealed ones. The choices the library has now are done with here,
/// not when it lands: until the page has its rows, a press starts from them.
pub fn with_choices<'a>(
    shown: &'a [LibraryGame],
    concealed: Vec<LibraryGame>,
) -> (Cow<'a, [LibraryGame]>, Vec<LibraryGame>) {
    with(|state| {
        let load = library::landed_load();
        state.collections.library_loaded(load);
        state.concealed.library_loaded(load);
        if state.collections.is_empty() && state.concealed.is_empty() {
            return (Cow::Borrowed(shown), concealed);
        }
        let (concealed, shown) = shown
            .iter()
            .cloned()
            .chain(concealed)
            .map(|mut game| {
                let Some(row) = state.rows.get(&game.identity_key()) else {
                    return game;
                };
                if let Some(ids) = state.collections.wanted(row) {
                    game.set("collectionIds", json!(ids));
                }
                if let Some(concealed) = state.concealed.wanted(row) {
                    game.set("isConcealed", json!(concealed));
                }
                game
            })
            .partition(|game| game.flag("isConcealed"));
        (Cow::Owned(shown), concealed)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_account_does_not_get_the_choices() {
        let mut state = State::default();
        let _ = state.concealed.choose("g", true);
        let _ = state.collections.choose("g", vec!["a".into()]);
        let revision = state.revision;
        state.follow_account(0);
        assert_eq!(state.concealed.wanted("g"), Some(&true));
        state.follow_account(1);
        assert!(state.concealed.is_empty() && state.collections.is_empty());
        assert_ne!(state.revision, revision, "the page draws without them");
    }
}
