//! The library's custom order and the order of the games inside a
//! collection.
//!
//! The local order is a list of `shop:objectId` keys in localStorage
//! (`library-custom-order:<accountId>`, or `library-custom-order` signed
//! out): a grouped card's place is the earliest of its copies' keys, and the
//! games the list doesn't have follow in title order. A collection's order
//! comes from its games' `collectionPositions` (saved through the API), its
//! unplaced games following the local order.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use hydra_core::collection_order::OrderGame;
use hydra_core::library::{self, LibraryGame, Presentation, SortBy};
use serde_json::Value;

/// The local order's localStorage key (`:<accountId>` follows it when
/// signed in).
pub const STORAGE_KEY: &str = "library-custom-order";

/// A game's key in the order.
pub fn game_key(game: &LibraryGame) -> String {
    game.identity_key()
}

/// A card's keys: the card's key, then each copy's.
pub fn group_keys(group: &Presentation) -> Vec<String> {
    std::iter::once(game_key(&group.game))
        .chain(group.members.iter().map(game_key))
        .collect()
}

fn storage_key(account: Option<&str>) -> String {
    match account {
        Some(account) => format!("{STORAGE_KEY}:{account}"),
        None => STORAGE_KEY.to_string(),
    }
}

/// The account's local order (empty when there is none).
pub fn read(account: Option<&str>) -> Vec<String> {
    crate::app::storage_get(&storage_key(account))
        .and_then(|saved| serde_json::from_str::<Value>(&saved).ok())
        .and_then(|parsed| match parsed {
            Value::Array(items) => Some(
                items
                    .into_iter()
                    .filter_map(|item| match item {
                        Value::String(key) => Some(key),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default()
}

/// Saves the account's local order.
pub fn write(account: Option<&str>, order: &[String]) {
    crate::app::storage_set(
        &storage_key(account),
        &serde_json::to_string(order).unwrap_or_else(|_| "[]".into()),
    );
}

/// Each key's first place.
fn index_order(order: &[String]) -> HashMap<&str, usize> {
    let mut positions = HashMap::with_capacity(order.len());
    for (index, key) in order.iter().enumerate() {
        positions.entry(key.as_str()).or_insert(index);
    }
    positions
}

/// The earliest place of any of the keys.
fn find_position(keys: &[String], positions: &HashMap<&str, usize>) -> Option<usize> {
    keys.iter()
        .filter_map(|key| positions.get(key.as_str()))
        .min()
        .copied()
}

/// The placed items by their place, then `sort_unplaced` of the rest.
pub fn sort_by_order<T>(
    items: Vec<T>,
    order: &[String],
    keys: impl Fn(&T) -> Vec<String>,
    sort_unplaced: impl FnOnce(Vec<T>) -> Vec<T>,
) -> Vec<T> {
    let positions = index_order(order);
    let mut placed: Vec<(T, usize)> = Vec::new();
    let mut unplaced: Vec<T> = Vec::new();
    for item in items {
        match find_position(&keys(&item), &positions) {
            Some(position) => placed.push((item, position)),
            None => unplaced.push(item),
        }
    }
    placed.sort_by_key(|(_, position)| *position);
    let mut out: Vec<T> = placed.into_iter().map(|(item, _)| item).collect();
    out.extend(sort_unplaced(unplaced));
    out
}

/// The cards by title.
pub fn title_sorted(mut groups: Vec<Rc<Presentation>>) -> Vec<Rc<Presentation>> {
    groups.sort_by(|a, b| library::compare_presentations(a, b, SortBy::TitleAsc));
    groups
}

/// The cards in the custom order.
pub fn sort_groups(groups: Vec<Rc<Presentation>>, order: &[String]) -> Vec<Rc<Presentation>> {
    sort_by_order(groups, order, |g| group_keys(g), title_sorted)
}

/// The order with the dragged card's keys (all its copies) moved before or
/// after the target card. The displayed cards the order doesn't know yet
/// join it at the end first, in their displayed order.
pub fn move_in_order(
    order: &[String],
    displayed: &[Rc<Presentation>],
    source_key: &str,
    target_key: &str,
    after: bool,
) -> Vec<String> {
    if source_key == target_key {
        return order.to_vec();
    }
    let find = |key: &str| displayed.iter().find(|g| game_key(&g.game) == key);
    let (Some(source), Some(target)) = (find(source_key), find(target_key)) else {
        return order.to_vec();
    };
    let mut next: Vec<String> = Vec::with_capacity(order.len() + displayed.len());
    let mut known: HashSet<String> = HashSet::with_capacity(order.len() + displayed.len());
    for key in order {
        if known.insert(key.clone()) {
            next.push(key.clone());
        }
    }
    for game in displayed {
        if group_keys(game).iter().any(|key| known.contains(key)) {
            continue;
        }
        let key = game_key(&game.game);
        known.insert(key.clone());
        next.push(key);
    }
    let mut source_keys: Vec<String> = Vec::new();
    for key in group_keys(source) {
        if !source_keys.contains(&key) {
            source_keys.push(key);
        }
    }
    let mut without: Vec<String> = next
        .into_iter()
        .filter(|key| !source_keys.contains(key))
        .collect();
    let Some(target_position) = find_position(&group_keys(target), &index_order(&without)) else {
        return order.to_vec();
    };
    let at = if after {
        target_position + 1
    } else {
        target_position
    };
    without.splice(at..at, source_keys);
    without
}

pub fn same_order(a: &[String], b: &[String]) -> bool {
    a == b
}

// ---- a collection's order -----------------------------------------------------

fn collection_position(game: &LibraryGame, collection_id: &str) -> Option<f64> {
    game.0
        .get("collectionPositions")
        .and_then(|p| p.get(collection_id))
        .and_then(Value::as_f64)
}

/// The games in the collection, once each.
pub fn collection_games<'a>(
    games: impl Iterator<Item = &'a LibraryGame>,
    collection_id: &str,
) -> Vec<LibraryGame> {
    let mut seen = HashSet::new();
    games
        .filter(|game| {
            game.collection_ids().iter().any(|id| id == collection_id)
                && seen.insert(game_key(game))
        })
        .cloned()
        .collect()
}

/// The collection's unplaced games: by the local order, then by title.
pub fn sort_unplaced_games(games: Vec<LibraryGame>, custom_order: &[String]) -> Vec<LibraryGame> {
    sort_by_order(
        games,
        custom_order,
        |g| vec![game_key(g)],
        |mut rest| {
            rest.sort_by(|a, b| library::compare_titles(a.title(), b.title()));
            rest
        },
    )
}

/// The games with a position by it, then the others (`sort_unplaced`), as
/// keys.
pub fn build_collection_order(
    games: &[LibraryGame],
    collection_id: &str,
    custom_order: &[String],
) -> Vec<String> {
    let mut placed: Vec<(&LibraryGame, f64)> = Vec::new();
    let mut unplaced: Vec<LibraryGame> = Vec::new();
    for game in games {
        match collection_position(game, collection_id) {
            Some(position) => placed.push((game, position)),
            None => unplaced.push(game.clone()),
        }
    }
    placed.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal));
    placed
        .into_iter()
        .map(|(game, _)| game_key(game))
        .chain(
            sort_unplaced_games(unplaced, custom_order)
                .iter()
                .map(game_key),
        )
        .collect()
}

/// A pending save's order for the collection's games (the custom order's
/// sort over them), as keys.
pub fn pending_collection_order(
    games: &[LibraryGame],
    pending: &[String],
    custom_order: &[String],
) -> Vec<String> {
    sort_by_order(
        games.to_vec(),
        pending,
        |g| vec![game_key(g)],
        |rest| sort_unplaced_games(rest, custom_order),
    )
    .iter()
    .map(game_key)
    .collect()
}

/// Some game in the collection has a position.
pub fn has_collection_order(games: &[LibraryGame], collection_id: &str) -> bool {
    games
        .iter()
        .any(|game| collection_position(game, collection_id).is_some())
}

/// The collection's games in `order`, each card followed by its other
/// copies, then the games the order left out.
pub fn expand_collection_order(
    order: &[String],
    games: &[LibraryGame],
    groups: &[Rc<Presentation>],
) -> Vec<OrderGame> {
    let by_key: HashMap<String, &LibraryGame> = games.iter().map(|g| (game_key(g), g)).collect();
    let mut group_of: HashMap<String, Rc<Vec<String>>> = HashMap::new();
    for group in groups {
        let keys = Rc::new(group_keys(group));
        for key in keys.iter() {
            group_of.insert(key.clone(), keys.clone());
        }
    }
    let mut expanded: Vec<OrderGame> = Vec::new();
    let mut emitted: HashSet<String> = HashSet::new();
    let mut emit = |key: &str, expanded: &mut Vec<OrderGame>| {
        let Some(game) = by_key.get(key) else {
            return;
        };
        if !emitted.insert(key.to_string()) {
            return;
        }
        expanded.push(OrderGame::new(game.shop(), game.object_id()));
    };
    let rest = games.iter().map(game_key);
    for key in order.iter().cloned().chain(rest) {
        emit(&key, &mut expanded);
        if let Some(members) = group_of.get(&key) {
            for member in members.iter() {
                emit(member, &mut expanded);
            }
        }
    }
    expanded
}
