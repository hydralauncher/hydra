//! After the library loads (signed in), its Epic games get their default
//! artwork (their game assets, with the Epic defaults resolved) one at a
//! time, 6 s apart, at most 128 waiting, each tried again after 5 minutes
//! at the earliest; games whose catalogue entry is Steam's are skipped.
//! When the artwork the library shows changed, the library reloads.
//! Without the queue, Epic tiles would only get their defaults once
//! something opened the game (its page, the launcher window, a shortcut).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use hydra_core::library::{Obj, Presentation, compose_assets_with_artwork};
use hydra_db::keys;
use serde_json::Value;

use crate::{app, shell, ui_thread};

/// A game's next try at the earliest, and the pause between games.
const RETRY: Duration = Duration::from_secs(5 * 60);
const INTERVAL: Duration = Duration::from_secs(6);
const MAX_PENDING_GAMES: usize = 128;

/// A library Epic game: its key and the catalogue identity its assets live
/// under.
#[derive(Clone)]
struct Game {
    key: String,
    identity: (String, String),
}

#[derive(Default)]
struct Queue {
    pending: VecDeque<Game>,
    attempted_at: HashMap<String, Instant>,
    scheduled: HashSet<String>,
    library: Vec<Game>,
    cursor: usize,
    running: bool,
}

static QUEUE: Mutex<Option<Queue>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Queue) -> R) -> R {
    f(QUEUE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Queue::default))
}

impl Queue {
    /// Tops the pending games up from the library (at most
    /// `MAX_PENDING_GAMES`).
    fn fill(&mut self) {
        while self.cursor < self.library.len() && self.pending.len() < MAX_PENDING_GAMES {
            let game = self.library[self.cursor].clone();
            self.cursor += 1;
            if !self.scheduled.insert(game.key.clone()) {
                continue;
            }
            if self
                .attempted_at
                .get(&game.key)
                .is_some_and(|at| at.elapsed() < RETRY)
            {
                continue;
            }
            self.pending.push_back(game);
        }
    }
}

/// The library's Epic games (shop "epic", not a Steam catalogue entry).
fn epic_games(groups: &[Presentation]) -> Vec<Game> {
    groups
        .iter()
        .filter(|g| g.catalogue_shop != "steam")
        .flat_map(|g| {
            g.members
                .iter()
                .filter(|m| m.shop() == "epic")
                .map(|m| Game {
                    key: m.id().to_string(),
                    identity: (g.catalogue_shop.clone(), g.catalogue_object_id.clone()),
                })
        })
        .collect()
}

/// Queues the library's Epic games, when signed in.
pub fn schedule(groups: &[Presentation]) {
    if !app::api().is_logged_in() {
        return;
    }
    let games = epic_games(groups);
    let start = with(|q| {
        // a pass that runs keeps its unvisited games, updated by the newer read
        q.library = if q.running {
            let mut merged: Vec<Game> = q.library.clone();
            for game in &games {
                match merged.iter_mut().find(|g| g.key == game.key) {
                    Some(existing) => *existing = game.clone(),
                    None => merged.push(game.clone()),
                }
            }
            merged
        } else {
            games.clone()
        };
        q.attempted_at.retain(|_, at| at.elapsed() < RETRY);
        q.cursor = 0;
        for game in &games {
            if let Some(pending) = q.pending.iter_mut().find(|p| p.key == game.key) {
                *pending = game.clone();
            }
        }
        q.fill();
        let start = !q.running && !q.pending.is_empty();
        if start {
            q.running = true;
        }
        start
    });
    if start {
        std::thread::Builder::new()
            .name("epic-library-artwork".into())
            .spawn(drain)
            .ok();
    }
}

/// One game at a time, the pause between them.
fn drain() {
    loop {
        let Some(game) = with(|q| q.pending.pop_front()) else {
            break;
        };
        let changed = refresh(&game);
        log::info!(
            "[EpicLibraryArtwork] {} resolved (changed: {changed})",
            game.key
        );
        if changed {
            ui_thread::invoke(shell::reload_library);
        }
        let more = with(|q| {
            q.attempted_at.insert(game.key.clone(), Instant::now());
            q.fill();
            !q.pending.is_empty()
        });
        if !more {
            break;
        }
        std::thread::sleep(INTERVAL);
    }
    with(|q| {
        q.running = false;
        q.library.clear();
        q.cursor = 0;
        q.scheduled.clear();
    });
}

/// The artwork the library shows: icon, cover, library image and hero.
fn displayed(assets: Option<&Obj>) -> [Option<Value>; 4] {
    [
        "iconUrl",
        "coverImageUrl",
        "libraryImageUrl",
        "libraryHeroImageUrl",
    ]
    .map(|field| {
        assets
            .and_then(|a| a.get(field))
            .cloned()
            .filter(|v| !v.is_null())
    })
}

/// The queue's refresh: the game assets of the catalogue identity (the Epic
/// defaults resolved and stored); whether the artwork shown changed.
fn refresh(game: &Game) -> bool {
    let db = app::db();
    let api = app::api();
    // none signed out
    let Some(context) = api.auth_context() else {
        return false;
    };
    let (shop, object_id) = (&game.identity.0, &game.identity.1);
    let key = keys::game(shop, object_id);
    let before: Option<Obj> = db.get_in(keys::GAME_SHOP_ASSETS, &key);
    let selection: Option<Obj> = db.get_in(keys::ARTWORK_SELECTION, &game.key);
    let Some(after) = super::game_assets::get_game_assets(&db, &api, shop, object_id, false) else {
        return false;
    };
    // the account didn't change meanwhile
    if api.auth_context().as_ref() != Some(&context) {
        return false;
    }
    let shown_before = compose_assets_with_artwork(before, selection.as_ref());
    let shown_after = compose_assets_with_artwork(Some(after), selection.as_ref());
    displayed(shown_before.as_ref()) != displayed(shown_after.as_ref())
}
