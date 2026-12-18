//! Favorite toggles, shown at once (toggleGameFavorite): the library (the
//! sidebar, the library page, the game page) takes the new state before
//! the write, which runs in the background (the profile's PUT, then the
//! game record).
//!
//! Each toggle is a choice with a version. The writes go one at a time and
//! each writes a game's latest choice, so quick toggles settle on the last
//! one whatever order the threads run in; a choice is dropped only by the
//! write of its own version (a newer toggle keeps it pending). While a
//! choice is pending every library the shell applies shows it, so a reload
//! for another game can't undo it. A failed write drops its choice and the
//! library reloads from the database with an error toast; a success has no
//! toast and no reload: the library already shows it. A saved choice stays
//! over the reloads that were still reading when it landed (one may have
//! read the game before the write) and goes once a newer reload is shown.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

use gpui::App;
use hydra_core::library::Presentation;
use hydra_core::library_actions;
use serde_json::Value;

use crate::app::{self, tr};
use crate::components::toast;

/// A game's latest choice until the write of that version lands (and the
/// reloads that may have read before it are shown).
#[derive(Clone, Copy)]
struct Choice {
    favorite: bool,
    version: u64,
    /// Written: the newest library reload that was still reading then.
    saved: Option<u64>,
}

/// The pending choices, by `shop:objectId`.
static INTENT: LazyLock<Mutex<HashMap<String, Choice>>> = LazyLock::new(Default::default);
static NEXT_VERSION: AtomicU64 = AtomicU64::new(1);
/// One write at a time.
static WRITES: Mutex<()> = Mutex::new(());

fn key(shop: &str, object_id: &str) -> String {
    format!("{shop}:{object_id}")
}

fn intent() -> MutexGuard<'static, HashMap<String, Choice>> {
    INTENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Favorites (or not) every member of a grouped game.
pub fn set(members: Vec<(String, String)>, favorite: bool, cx: &mut App) {
    if members.is_empty() {
        return;
    }
    let versions: Vec<(String, u64)> = {
        let mut intent = intent();
        members
            .iter()
            .map(|(shop, object_id)| {
                let version = NEXT_VERSION.fetch_add(1, Ordering::Relaxed);
                let key = key(shop, object_id);
                intent.insert(
                    key.clone(),
                    Choice {
                        favorite,
                        version,
                        saved: None,
                    },
                );
                (key, version)
            })
            .collect()
    };
    // after the caller's update: a view's click handler holds its entity,
    // and the shell redraws that view with the pending choices
    cx.defer(crate::shell::apply_pending_favorites);
    let (db, api) = (app::db(), app::api());
    crate::ui_thread::spawn(
        "favorite",
        move || {
            let _one = WRITES.lock().unwrap_or_else(|e| e.into_inner());
            // the latest choice per game, and the version it was
            let mut written = Vec::new();
            for (shop, object_id) in &members {
                let key = key(shop, object_id);
                // no choice left to write: a later write already saved the
                // last one
                let Some(choice) = intent().get(&key).copied().filter(|c| c.saved.is_none()) else {
                    continue;
                };
                library_actions::set_favorite(&db, &api, shop, object_id, choice.favorite)
                    .map_err(|error| format!("{error:?}"))?;
                written.push((key, choice.version));
            }
            Ok(written)
        },
        move |result: Result<Vec<(String, u64)>, String>, cx| {
            // a choice settles when it's still the one that was written (or,
            // for a failure, the one this toggle made): a newer toggle keeps
            // it. A saved one stays over the reloads up to `saved`.
            let settle = |settled: &[(String, u64)], saved: Option<u64>| {
                let mut intent = intent();
                for (key, version) in settled {
                    let Entry::Occupied(mut entry) = intent.entry(key.clone()) else {
                        continue;
                    };
                    if entry.get().version != *version {
                        continue;
                    }
                    match saved {
                        Some(through) => entry.get_mut().saved = Some(through),
                        None => {
                            entry.remove();
                        }
                    }
                }
            };
            match result {
                // the library already shows what was saved: reloading it
                // would only redo that work (mid-way through the sidebar's
                // motion). A reload still reading may hold the old flag.
                Ok(written) => {
                    settle(&written, crate::shell::reload_in_flight());
                    crate::web_profile::library_changed(cx);
                }
                Err(error) => {
                    log::error!("Failed to toggle favorite: {error}");
                    settle(&versions, None);
                    toast::error(tr("game_details.failed_update_favorites"), cx);
                    // what's saved, with the choices still pending shown over it
                    crate::shell::reload_library(cx);
                }
            }
        },
    );
}

/// A library reload is shown: the saved choices kept for older reloads go
/// (those are dropped from now on); the ones kept for this one stay over it.
pub fn reload_shown(asked: u64) {
    intent().retain(|_, c| c.saved.is_none_or(|through| through >= asked));
}

/// The pending (and still kept) choices, for the library the shell applies.
pub fn pending() -> HashMap<String, bool> {
    intent()
        .iter()
        .map(|(key, choice)| (key.clone(), choice.favorite))
        .collect()
}

/// `groups` with the pending choices: the members' flags, and their row's,
/// set when any member is a favorite (library.rs' grouping).
pub fn with_pending(groups: &[Presentation], pending: &HashMap<String, bool>) -> Vec<Presentation> {
    let choice = |game: &hydra_core::library::LibraryGame| {
        pending.get(&key(game.shop(), game.object_id())).copied()
    };
    groups
        .iter()
        .map(|group| {
            let differs = group
                .members
                .iter()
                .any(|m| choice(m).is_some_and(|favorite| favorite != m.flag("favorite")));
            if !differs {
                return group.clone();
            }
            let mut group = group.clone();
            for member in &mut group.members {
                if let Some(favorite) = choice(member) {
                    member.set("favorite", Value::Bool(favorite));
                }
            }
            let any = group.members.iter().any(|m| m.flag("favorite"));
            group.game.set("favorite", Value::Bool(any));
            group
        })
        .collect()
}
