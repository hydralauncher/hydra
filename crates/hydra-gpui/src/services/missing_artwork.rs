//! After the library loads, its games with no icon get their shop assets
//! from the API: a game added from its page or by a download has none, and
//! only a sync with the account would bring them, so signed out its icon
//! never came. When some were found, the library reloads. Epic games have
//! their own queue ([`super::epic_artwork_queue`]).

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use hydra_core::library::{LibraryGame, Presentation};
use hydra_db::keys;
use serde_json::Value;

use crate::{app, shell, ui_thread};

/// A game the API had nothing for is asked about again after this long.
const RETRY: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
struct Queue {
    pending: VecDeque<(String, String)>,
    attempted_at: HashMap<(String, String), Instant>,
    running: bool,
}

static QUEUE: Mutex<Option<Queue>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Queue) -> R) -> R {
    f(QUEUE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Queue::default))
}

fn may_miss_artwork(game: &LibraryGame) -> bool {
    !matches!(game.shop(), "custom" | "epic" | "") && game.str("iconUrl").is_none_or(str::is_empty)
}

/// Queues the library's games that show no icon.
pub fn schedule(groups: &[Presentation]) {
    let games: Vec<(String, String)> = groups
        .iter()
        .flat_map(|g| &g.members)
        .filter(|game| may_miss_artwork(game))
        .map(|game| (game.shop().to_string(), game.object_id().to_string()))
        .collect();
    if games.is_empty() {
        return;
    }
    let start = with(|q| {
        q.attempted_at.retain(|_, at| at.elapsed() < RETRY);
        for game in games {
            if !q.attempted_at.contains_key(&game) {
                q.attempted_at.insert(game.clone(), Instant::now());
                q.pending.push_back(game);
            }
        }
        let start = !q.running && !q.pending.is_empty();
        q.running |= start;
        start
    });
    if start
        && std::thread::Builder::new()
            .name("missing-artwork".into())
            .spawn(drain)
            .is_err()
    {
        with(|q| q.running = false);
    }
}

fn drain() {
    let mut found = false;
    loop {
        let next = with(|q| {
            let next = q.pending.pop_front();
            q.running = next.is_some();
            next
        });
        let Some((shop, object_id)) = next else {
            break;
        };
        found |= fetch(&shop, &object_id);
        // the wait counts from the answer, not from the queueing
        with(|q| q.attempted_at.insert((shop, object_id), Instant::now()));
    }
    if found {
        ui_thread::invoke(shell::reload_library);
    }
}

/// Stores the game's artwork; whether it has an icon now. The stored assets
/// answer while they are fresh, so ones without an icon are asked for again
/// once they expire.
fn fetch(shop: &str, object_id: &str) -> bool {
    let db = app::db();
    let Some(assets) =
        super::game_assets::get_game_assets(&db, &app::api(), shop, object_id, false)
    else {
        return false;
    };
    let key = keys::game(shop, object_id);
    if let Err(error) = hydra_core::library_actions::fill_artwork(&db, &key, &assets) {
        log::warn!("[MissingArtwork] {key}: {error}");
    }
    assets
        .get("iconUrl")
        .and_then(Value::as_str)
        .is_some_and(|url| !url.is_empty())
}
