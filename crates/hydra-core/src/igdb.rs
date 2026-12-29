//! IGDB titles and details for custom games, through the Hydra API
//! (`/igdb/games`). A custom game's record keeps the id of its IGDB game in
//! [`FIELD`]; 0 says that the user found no such game there.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::api::{ApiError, HydraApi, Options};
use crate::{custom_games_sync, library_actions};

pub const FIELD: &str = "igdbId";
/// [`FIELD`] of a game that IGDB does not have.
const UNLISTED: i64 = 0;
const TIMEOUT: Duration = Duration::from_secs(10);
/// The API answers nothing for a shorter title.
pub const TITLE_MIN_CHARS: usize = 2;
const TITLE_MAX_CHARS: usize = 100;
const ANSWERS_KEPT: usize = 200;

/// The answers of [`titles`] in this session, by the title in lower case.
static ANSWERS: LazyLock<Mutex<HashMap<String, Vec<Title>>>> = LazyLock::new(Mutex::default);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Title {
    pub id: i64,
    pub title: String,
    pub release_year: Option<i64>,
}

/// What a custom game's record says about its IGDB game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Nobody chose yet.
    Unknown,
    Unlisted,
    Game(i64),
}

pub fn link(game: &Map<String, Value>) -> Link {
    match game.get(FIELD).and_then(Value::as_i64) {
        Some(UNLISTED) => Link::Unlisted,
        Some(id) if id > 0 => Link::Game(id),
        _ => Link::Unknown,
    }
}

/// Writes the link to the custom game's record; `None` says it is unlisted.
pub fn set_link(db: &Db, object_id: &str, id: Option<i64>) -> Result<(), hydra_db::Error> {
    let key = keys::game(custom_games_sync::SHOP, object_id);
    library_actions::update_game_record(db, &key, |game| {
        game.insert(FIELD.into(), json!(id.unwrap_or(UNLISTED)));
    })?;
    custom_games_sync::changed(custom_games_sync::SHOP);
    Ok(())
}

/// Links the game that the title alone tells, unless the record got an answer
/// meanwhile. Returns the record's link.
pub fn suggest_link(db: &Db, object_id: &str, id: i64) -> Result<Link, hydra_db::Error> {
    let key = keys::game(custom_games_sync::SHOP, object_id);
    let mut current = Link::Unknown;
    library_actions::update_game_record(db, &key, |game| {
        current = link(game);
        if current == Link::Unknown {
            game.insert(FIELD.into(), json!(id));
        }
    })?;
    if current != Link::Unknown {
        return Ok(current);
    }
    custom_games_sync::changed(custom_games_sync::SHOP);
    Ok(Link::Game(id))
}

fn options() -> Options {
    Options {
        needs_auth: false,
        timeout: Some(TIMEOUT),
    }
}

fn title_key(text: &str) -> String {
    text.trim()
        .chars()
        .take(TITLE_MAX_CHARS)
        .collect::<String>()
        .to_lowercase()
}

/// The answer of [`titles`] for a text that was asked before.
pub fn kept_titles(text: &str) -> Option<Vec<Title>> {
    let answers = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);
    answers.get(&title_key(text)).cloned()
}

fn keep_titles(key: String, games: &[Title]) {
    let mut answers = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);
    if answers.len() >= ANSWERS_KEPT {
        answers.clear();
    }
    answers.insert(key, games.to_vec());
}

/// The games whose title or alternative title matches, best first.
pub fn titles(api: &HydraApi, text: &str) -> Result<Vec<Title>, ApiError> {
    let key = title_key(text);
    if key.chars().count() < TITLE_MIN_CHARS {
        return Ok(Vec::new());
    }
    if let Some(games) = kept_titles(text) {
        return Ok(games);
    }
    let answer = api.get("/igdb/games", &[("title", key.clone())], options())?;
    let games = parse_titles(&answer);
    keep_titles(key, &games);
    Ok(games)
}

fn parse_titles(answer: &Value) -> Vec<Title> {
    let games = answer.get("games").and_then(Value::as_array);
    games
        .into_iter()
        .flatten()
        .filter_map(|game| {
            Some(Title {
                id: game.get("id")?.as_i64().filter(|id| *id > 0)?,
                title: game.get("title")?.as_str()?.to_string(),
                release_year: game.get("releaseYear").and_then(Value::as_i64),
            })
        })
        .collect()
}

/// Letters and digits only, in lower case.
fn letters(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

pub fn same_title(a: &str, b: &str) -> bool {
    let a = letters(a);
    !a.is_empty() && a == letters(b)
}

/// The only game with exactly this title. Two of them (a remake keeps its
/// title) need the user's choice.
pub fn only_match<'a>(games: &'a [Title], title: &str) -> Option<&'a Title> {
    let mut same = games.iter().filter(|game| same_title(&game.title, title));
    same.next().filter(|_| same.next().is_none())
}

fn cache_key(id: i64) -> String {
    format!("igdb:{id}")
}

/// The last answer of [`fetch_game`].
pub fn kept_game(db: &Db, id: i64) -> Option<Value> {
    db.get_in(keys::GAME_SHOP_CACHE, &cache_key(id))
}

/// A game's details, times and similar games.
pub fn fetch_game(db: &Db, api: &HydraApi, id: i64) -> Option<Value> {
    match api.get(&format!("/igdb/games/{id}"), &[], options()) {
        Ok(answer) => {
            if let Err(error) = db.put_in(keys::GAME_SHOP_CACHE, &cache_key(id), &answer) {
                log::warn!("[igdb] could not keep game {id}: {error}");
            }
            Some(answer)
        }
        Err(error) => {
            log::warn!("[igdb] game {id}: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(id: i64, title: &str) -> Title {
        Title {
            id,
            title: title.into(),
            release_year: None,
        }
    }

    #[test]
    fn a_record_says_which_game_it_is() {
        let record = |value: Value| link(value.as_object().unwrap());
        assert_eq!(record(json!({})), Link::Unknown);
        assert_eq!(record(json!({ "igdbId": null })), Link::Unknown);
        assert_eq!(record(json!({ "igdbId": 0 })), Link::Unlisted);
        assert_eq!(record(json!({ "igdbId": 52189 })), Link::Game(52189));
    }

    #[test]
    fn titles_without_an_id_are_left_out() {
        let answer = json!({ "games": [
            { "id": 52189, "title": "Grand Theft Auto VI", "releaseYear": 2026 },
            { "id": 251833, "title": "Half-Life 3", "releaseYear": null },
            { "title": "No id" },
        ] });
        let games = parse_titles(&answer);
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].release_year, Some(2026));
        assert_eq!(games[1].release_year, None);
        assert_eq!(parse_titles(&json!([])), Vec::new());
    }

    #[test]
    fn an_answer_is_kept_for_the_same_text() {
        assert_eq!(kept_titles("Kept Game"), None);
        keep_titles(title_key("Kept Game"), &[title(1, "Kept Game")]);
        assert_eq!(kept_titles(" kept game ").map(|games| games.len()), Some(1));
        assert_eq!(kept_titles("kept gam"), None);
    }

    #[test]
    fn only_one_game_with_the_title_links_by_itself() {
        let games = [
            title(1, "Hollow Knight"),
            title(2, "Hollow Knight: Silksong"),
        ];
        assert_eq!(only_match(&games, "hollow knight").map(|g| g.id), Some(1));
        assert_eq!(only_match(&games, "Hollow"), None);
        let remakes = [title(1, "Resident Evil 4"), title(2, "Resident Evil 4")];
        assert_eq!(only_match(&remakes, "Resident Evil 4"), None);
        assert_eq!(only_match(&[title(1, "???")], "???"), None);
    }
}
