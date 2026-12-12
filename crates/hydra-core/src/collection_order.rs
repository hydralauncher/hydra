//! The order of the games inside a collection:
//! - the order saves, one at a time in the order they were asked for, each
//!   pinned to the account it was asked for and given 30 seconds
//! - each game's position in the order, and the order applied to a game
//!
//! The positions live on each game record as `collectionPositions`
//! (`{ [collectionId]: number }`, the same LevelDB key and JSON as the
//! Electron app).
//!
//! `HYDRA_LIBRARY_SYNC_DRY_RUN=1` logs the order PUT instead of sending it
//! (the local positions are still written, so the library shows the new
//! order); `HYDRA_DEV_COLLECTION_ORDER_FAIL=1` fails every save before it
//! is sent, for the "couldn't save" toast.

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use hydra_db::{Batch, Db, keys};
use serde_json::{Map, Value, json};

use crate::api::{ApiError, HydraApi, Options};
use crate::game_requests::AuthScope;
use crate::library_actions::{self, ActionError};

type Obj = Map<String, Value>;

pub const ORDER_SAVE_TIMEOUT: Duration = Duration::from_secs(30);

/// A save waiting for its turn in the queue.
struct OrderSave {
    db: Arc<Db>,
    api: Arc<HydraApi>,
    collection_id: String,
    games: Vec<OrderGame>,
    scope: AuthScope,
    done: Box<dyn FnOnce(Result<(), ActionError>) + Send>,
}

/// Each save is chained on the one asked for before it and starts once that
/// one settled, failed or not. One worker thread takes the saves off a
/// channel, so they run strictly first in, first out: an older order never
/// reaches the server after a newer one.
static ORDER_SAVE_QUEUE: OnceLock<Sender<OrderSave>> = OnceLock::new();

fn order_save_queue() -> &'static Sender<OrderSave> {
    ORDER_SAVE_QUEUE.get_or_init(|| {
        let (queue, saves) = mpsc::channel::<OrderSave>();
        let worker = std::thread::Builder::new()
            .name("collection-order".into())
            .spawn(move || {
                for save in saves {
                    run_order_save(save);
                }
            });
        if let Err(error) = worker {
            // (the saves fail as they are queued)
            log::error!("Couldn't start the collection order queue: {error}");
        }
        queue
    })
}

/// One save on the queue's thread: a panic fails it like an error and the
/// queue goes on with the next one.
fn run_order_save(save: OrderSave) {
    let OrderSave {
        db,
        api,
        collection_id,
        games,
        scope,
        done,
    } = save;
    let result = catch_unwind(AssertUnwindSafe(|| {
        save_collection_game_order(&db, &api, &collection_id, &games, scope)
    }))
    .unwrap_or_else(|_| Err(queue_failure("the save panicked")));
    if let Err(error) = &result {
        log::error!("Failed to set collection game order: {error}");
    }
    let _ = catch_unwind(AssertUnwindSafe(|| done(result)));
}

fn queue_failure(why: &str) -> ActionError {
    ActionError::Api(ApiError::Network(format!("collection order queue: {why}")))
}

/// A game in an order: its shop and object id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderGame {
    pub shop: String,
    pub object_id: String,
}

impl OrderGame {
    pub fn new(shop: impl Into<String>, object_id: impl Into<String>) -> Self {
        OrderGame {
            shop: shop.into(),
            object_id: object_id.into(),
        }
    }

    /// `shop:objectId`
    pub fn key(&self) -> String {
        format!("{}:{}", self.shop, self.object_id)
    }

    fn of_record(game: &Obj) -> Self {
        let part = |key: &str| {
            game.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        OrderGame::new(part("shop"), part("objectId"))
    }
}

/// A number as the Electron app's JSON stores it: integers without a
/// fraction.
fn num(value: f64) -> Value {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 9.0e15 {
        Value::from(value as i64)
    } else {
        serde_json::Number::from_f64(value)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// The collections of a stored record: `collectionIds`, or the single
/// `collectionId` of an older record.
fn record_collection_ids(game: &Obj) -> Vec<String> {
    if let Some(Value::Array(ids)) = game.get("collectionIds") {
        return ids
            .iter()
            .filter_map(|id| id.as_str().map(str::to_string))
            .collect();
    }
    match game.get("collectionId") {
        Some(Value::String(id)) if !id.is_empty() => vec![id.clone()],
        _ => Vec::new(),
    }
}

fn is_deleted(game: &Obj) -> bool {
    match game.get("isDeleted") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// Each game's position in the order. Account games take 0, 1, 2…; custom
/// games (which the account doesn't know) sit between the account games
/// around them, at fractions.
pub fn order_positions(games: &[OrderGame]) -> HashMap<String, f64> {
    let mut positions: HashMap<String, f64> = HashMap::new();
    let mut local_only: Vec<String> = Vec::new();
    let mut synced_index = -1.0;
    let place =
        |positions: &mut HashMap<String, f64>, local_only: &mut Vec<String>, synced: f64| {
            let count = local_only.len() as f64 + 1.0;
            for (index, key) in local_only.drain(..).enumerate() {
                positions.insert(key, synced + (index as f64 + 1.0) / count);
            }
        };
    for game in games {
        let key = game.key();
        if positions.contains_key(&key) || local_only.contains(&key) {
            continue;
        }
        if game.shop == "custom" {
            local_only.push(key);
            continue;
        }
        place(&mut positions, &mut local_only, synced_index);
        synced_index += 1.0;
        positions.insert(key, synced_index);
    }
    place(&mut positions, &mut local_only, synced_index);
    positions
}

/// The game's positions with this collection's replaced (or removed when the
/// order leaves it out); `None` when the game isn't in the collection.
pub fn apply_collection_order(
    game: &Obj,
    collection_id: &str,
    positions: &HashMap<String, f64>,
) -> Option<Obj> {
    if !record_collection_ids(game)
        .iter()
        .any(|id| id == collection_id)
    {
        return None;
    }
    let mut next = game
        .get("collectionPositions")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    next.remove(collection_id);
    if let Some(position) = positions.get(&OrderGame::of_record(game).key()) {
        next.insert(collection_id.to_string(), num(*position));
    }
    Some(next)
}

/// The order route replaces the whole collection's order, so every stored
/// member the request left out (hidden games that weren't loaded yet) goes
/// back after the game it used to follow; members that never had a place
/// follow in title order. An empty request stays empty: it is a reset.
pub fn complete_collection_order(
    collection_id: &str,
    games: &[OrderGame],
    stored: &[Obj],
) -> Vec<OrderGame> {
    if games.is_empty() {
        return Vec::new();
    }
    let listed: HashSet<String> = games.iter().map(OrderGame::key).collect();
    let members: Vec<&Obj> = stored
        .iter()
        .filter(|game| {
            !is_deleted(game)
                && record_collection_ids(game)
                    .iter()
                    .any(|id| id == collection_id)
        })
        .collect();
    let position_of = |game: &Obj| {
        game.get("collectionPositions")
            .and_then(Value::as_object)
            .and_then(|p| p.get(collection_id))
            .cloned()
    };
    let mut placed: Vec<(&Obj, f64)> = members
        .iter()
        .filter_map(|game| {
            position_of(game).map(|position| (*game, position.as_f64().unwrap_or(0.0)))
        })
        .collect();
    placed.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut unplaced: Vec<&Obj> = members
        .iter()
        .filter(|game| {
            position_of(game).is_none() && !listed.contains(&OrderGame::of_record(game).key())
        })
        .copied()
        .collect();
    let title = |game: &Obj| {
        game.get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    unplaced.sort_by(|a, b| crate::library::locale_compare(&title(a), &title(b)));

    let mut completed: Vec<OrderGame> = games.to_vec();
    for (index, (game, _)) in placed.iter().enumerate() {
        let game = OrderGame::of_record(game);
        if listed.contains(&game.key()) {
            continue;
        }
        let insert_at = if index > 0 {
            let previous = OrderGame::of_record(placed[index - 1].0).key();
            completed
                .iter()
                .position(|listed| listed.key() == previous)
                .map_or(0, |at| at + 1)
        } else {
            0
        };
        completed.insert(insert_at, game);
    }
    completed.extend(unplaced.into_iter().map(OrderGame::of_record));
    completed
}

/// `HYDRA_LIBRARY_SYNC_DRY_RUN`, the library sync's switch.
fn dry_run() -> bool {
    crate::library_sync::dry_run()
}

fn dev_failure() -> bool {
    std::env::var_os("HYDRA_DEV_COLLECTION_ORDER_FAIL").is_some_and(|v| !v.is_empty() && v != "0")
}

/// Complete the order from the stored games, PUT it (custom games stay
/// local), then write the positions in one batch under the library write
/// lock, unless the account changed meanwhile.
fn save_collection_game_order(
    db: &Db,
    api: &HydraApi,
    collection_id: &str,
    requested: &[OrderGame],
    scope: AuthScope,
) -> Result<(), ActionError> {
    let stored: Vec<Obj> = db
        .entries::<Obj>(keys::GAMES)?
        .into_iter()
        .map(|(_, game)| game)
        .collect();
    let games = complete_collection_order(collection_id, requested, &stored);
    let path = format!(
        "/profile/games/collections/{}/order",
        crate::library_sync::encode_component(collection_id)
    );
    let body = json!({
        "games": games
            .iter()
            .filter(|game| game.shop != "custom")
            .map(|game| json!({ "shop": game.shop, "objectId": game.object_id }))
            .collect::<Vec<_>>(),
    });
    if dev_failure() {
        eprintln!("[library-sync] HYDRA_DEV_COLLECTION_ORDER_FAIL: PUT {path} not sent");
        return Err(ActionError::Api(ApiError::Network(
            "HYDRA_DEV_COLLECTION_ORDER_FAIL".into(),
        )));
    }
    if dry_run() {
        eprintln!("[library-sync] dry run: PUT {path} {body}");
        log::info!("[library-sync] dry run: skipped PUT {path}");
    } else {
        scope.request(api, || {
            api.put(
                &path,
                &body,
                Options {
                    needs_auth: true,
                    timeout: Some(ORDER_SAVE_TIMEOUT),
                },
            )
        })?;
    }

    let positions = order_positions(&games);
    library_actions::with_write_lock(|| -> Result<(), ActionError> {
        if !scope.is_current(api) {
            return Ok(());
        }
        let mut batch = Batch::default();
        for (key, game) in db.entries::<Obj>(keys::GAMES)? {
            if is_deleted(&game) {
                continue;
            }
            let Some(next) = apply_collection_order(&game, collection_id, &positions) else {
                continue;
            };
            let before = game
                .get("collectionPositions")
                .and_then(|p| p.get(collection_id))
                .and_then(Value::as_f64);
            if next.get(collection_id).and_then(Value::as_f64) == before {
                continue;
            }
            let mut game = game;
            game.insert("collectionPositions".into(), Value::Object(next));
            batch.put_in(keys::GAMES, &key, &game)?;
        }
        db.write(batch)?;
        library_actions::mark_collection_order_changed(collection_id);
        Ok(())
    })
}

/// An empty `games` resets the collection's order. Pins the save to the
/// account signed in as the call arrives and queues it behind the saves
/// asked for before it; returns at once. `done` gets the result on the
/// queue's thread once the save settled. Call it from one thread (the
/// UI's), so the queue's order is the order of the drops.
pub fn set_collection_game_order(
    db: Arc<Db>,
    api: Arc<HydraApi>,
    collection_id: impl Into<String>,
    games: Vec<OrderGame>,
    done: impl FnOnce(Result<(), ActionError>) + Send + 'static,
) {
    let scope = AuthScope::capture(&api);
    let save = OrderSave {
        db,
        api,
        collection_id: collection_id.into(),
        games,
        scope,
        done: Box::new(done),
    };
    if let Err(mpsc::SendError(save)) = order_save_queue().send(save) {
        let error = queue_failure("not running");
        log::error!("Failed to set collection game order: {error}");
        (save.done)(Err(error));
    }
}
