//! Sample collections for the test runs: `HYDRA_DEV_COLLECTIONS` answers the
//! collection, conceal and hide calls from memory, so the screens can be
//! exercised without a request. Test mode only, and only on a copy of the
//! data (`HYDRA_USER_DATA`): the samples are written to the local games.
//!
//! The value is a comma-separated list: how many collections (`none`, `one`,
//! `few`, `many`), then any of `concealed` (two concealed games),
//! `all-concealed` (every game is), `fail` (writes fail), `offline` (every call fails), `retry` (only the first load
//! fails), `slow` (answers take a second), `signed-out`, `gone` (the library
//! remembers a collection that no longer exists) and `last` (it remembers the
//! last collection).

use std::sync::{Mutex, Once, OnceLock};
use std::time::Duration;

use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::api::ApiError;

const NAMES: [&str; 30] = [
    "Couch nights",
    "Finish this year",
    "Short ones",
    "Autumn mood",
    "Big worlds",
    "Boss fights",
    "Bullet storms",
    "Card games",
    "Cosy evenings",
    "Cyber cities",
    "Deep space",
    "Detective work",
    "Fast cars",
    "First playthrough",
    "Good stories",
    "Hard ones",
    "Horror week",
    "Long journeys",
    "Made by two people",
    "Metroidvania",
    "Music games",
    "Old favorites",
    "One more turn",
    "Pixel art",
    "Puzzles",
    "Rainy days",
    "Replay soon",
    "Speedruns",
    "Trains",
    "Weekend",
];

/// How many of the games played last the smaller collections pick from.
const RECENT_GAMES: usize = 40;
const SLOW_ANSWER: Duration = Duration::from_secs(1);
const TAB_KEY: &str = "hydra:big-picture:library-tab";

struct Samples {
    options: Vec<String>,
    collections: Vec<(String, String)>,
    created: usize,
    loads: usize,
}

impl Samples {
    fn new(value: &str) -> Self {
        let options: Vec<String> = value.split(',').map(|o| o.trim().to_string()).collect();
        let count = match options.first().map(String::as_str) {
            Some("many") => NAMES.len(),
            Some("few") => 4,
            Some("one") => 1,
            _ => 0,
        };
        Samples {
            options,
            collections: (0..count)
                .map(|i| (format!("sample-{i}"), NAMES[i].to_string()))
                .collect(),
            created: 0,
            loads: 0,
        }
    }

    fn has(&self, option: &str) -> bool {
        self.options.iter().any(|o| o == option)
    }

    /// The sample collections of the `index`th game: the first one is large,
    /// the others hold recent games, the last one stays empty.
    fn ids_for(&self, index: usize) -> Vec<String> {
        let last = self.collections.len().saturating_sub(1);
        self.collections
            .iter()
            .enumerate()
            .filter(|(k, _)| last == 0 || *k != last)
            .filter(|(k, _)| *k == 0 || index < RECENT_GAMES)
            .filter(|(k, _)| (index * 7 + k * 3) % 11 < k % 4 + 2)
            .map(|(_, (id, _))| id.clone())
            .collect()
    }

    fn answer(
        &mut self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Option<Result<Value, ApiError>> {
        let path = path.split('?').next().unwrap_or(path);
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let get = method.eq_ignore_ascii_case("get");
        let failed = || Some(Err(ApiError::Network("sample failure".into())));
        let fails = self.has("offline") || (!get && self.has("fail"));
        match parts.as_slice() {
            // the account's library would put its own collections back
            ["profile", "games"] | ["profile", "games", "hidden" | "delta"] if get => failed(),
            ["profile", "games", "collections"] if get => {
                self.loads += 1;
                if fails || (self.has("retry") && self.loads == 1) {
                    return failed();
                }
                Some(Ok(self
                    .collections
                    .iter()
                    .map(|(id, name)| json!({ "id": id, "name": name }))
                    .collect()))
            }
            ["profile", "games", "collections", ..]
            | ["profile", "games", _, _, "collection" | "conceal" | "hide"]
                if !get && fails =>
            {
                failed()
            }
            ["profile", "games", "collections"] => {
                self.created += 1;
                let id = format!("sample-new-{}", self.created);
                let name = body?.get("name")?.as_str()?.to_string();
                self.collections.push((id.clone(), name.clone()));
                Some(Ok(json!({ "id": id, "name": name })))
            }
            ["profile", "games", "collections", id] if method.eq_ignore_ascii_case("put") => {
                let name = body?.get("name")?.as_str()?.to_string();
                let entry = self.collections.iter_mut().find(|(i, _)| i == id)?;
                entry.1 = name;
                Some(Ok(Value::Null))
            }
            ["profile", "games", "collections", id] if method.eq_ignore_ascii_case("delete") => {
                self.collections.retain(|(i, _)| i != id);
                Some(Ok(Value::Null))
            }
            ["profile", "games", _, _, "collection"] if !get => Some(Ok(Value::Null)),
            ["profile", "games", _, _, "conceal"] if !get => Some(Ok(
                json!({ "isHiddenFromOthers": false, "isConcealed": method.eq_ignore_ascii_case("put") }),
            )),
            _ => None,
        }
    }
}

fn samples() -> Option<&'static Mutex<Samples>> {
    static SAMPLES: OnceLock<Option<Mutex<Samples>>> = OnceLock::new();
    SAMPLES
        .get_or_init(|| {
            let value = std::env::var("HYDRA_DEV_COLLECTIONS").ok()?;
            let safe = crate::test_mode::account_writes_blocked()
                && std::env::var_os("HYDRA_USER_DATA").is_some();
            safe.then(|| Mutex::new(Samples::new(&value)))
        })
        .as_ref()
}

fn with<R>(f: impl FnOnce(&mut Samples) -> R) -> Option<R> {
    samples().map(|s| f(&mut s.lock().unwrap_or_else(|e| e.into_inner())))
}

/// The sample answer to an API call (None: not one of theirs).
pub(crate) fn answer(
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Option<Result<Value, ApiError>> {
    let (answer, slow) = with(|s| (s.answer(method, path, body), s.has("slow")))?;
    let answer = answer?;
    log::info!("sample collections: answered {method} {path}, nothing was sent");
    if slow {
        std::thread::sleep(SLOW_ANSWER);
    }
    Some(answer)
}

/// The samples ask for a signed-out app.
pub(crate) fn signed_out() -> bool {
    static SIGNED_OUT: OnceLock<bool> = OnceLock::new();
    *SIGNED_OUT.get_or_init(|| with(|s| s.has("signed-out")).unwrap_or(false))
}

/// Puts the data copy's games in the samples, once.
pub fn seed(db: &Db) {
    static SEEDED: Once = Once::new();
    SEEDED.call_once(|| {
        with(|samples| seed_games(db, samples));
    });
}

fn seed_games(db: &Db, samples: &Samples) {
    let Ok(mut games) = db.entries::<Map<String, Value>>(keys::GAMES) else {
        return;
    };
    let played = |game: &Map<String, Value>| {
        game.get("lastTimePlayed")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    games.sort_by(|(ka, a), (kb, b)| played(b).cmp(&played(a)).then(ka.cmp(kb)));
    for (index, (key, game)) in games.iter_mut().enumerate() {
        game.insert("collectionIds".into(), json!(samples.ids_for(index)));
        game.remove("collectionId");
        let concealed =
            samples.has("all-concealed") || (samples.has("concealed") && matches!(index, 4 | 9));
        game.insert("isConcealed".into(), Value::Bool(concealed));
        let _ = db.put_in(keys::GAMES, key, game);
    }
    let tab = if samples.has("gone") {
        Some("sample-gone".to_string())
    } else if samples.has("last") {
        samples.collections.last().map(|(id, _)| id.clone())
    } else {
        None
    };
    if let Some(tab) = tab {
        let _ = db.put_in(keys::LOCAL_STORAGE, TAB_KEY, &tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_change_the_next_answer() {
        let mut samples = Samples::new("one");
        let created = samples
            .answer(
                "post",
                "/profile/games/collections",
                Some(&json!({ "name": "New" })),
            )
            .unwrap()
            .unwrap();
        let id = created["id"].as_str().unwrap().to_string();
        let path = format!("/profile/games/collections/{id}");
        assert!(
            samples
                .answer("put", &path, Some(&json!({ "name": "Renamed" })))
                .unwrap()
                .is_ok()
        );
        let list = samples.answer("get", "/profile/games/collections", None);
        assert_eq!(list.unwrap().unwrap()[1]["name"], "Renamed");
        assert!(samples.answer("delete", &path, None).unwrap().is_ok());
        assert_eq!(samples.collections.len(), 1);
    }

    #[test]
    fn a_failing_write_changes_nothing() {
        let mut samples = Samples::new("few,fail");
        let path = "/profile/games/collections/sample-0";
        assert!(samples.answer("delete", path, None).unwrap().is_err());
        assert_eq!(samples.collections.len(), 4);
    }
}
