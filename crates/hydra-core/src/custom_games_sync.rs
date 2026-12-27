//! Custom games in a Hydra Cloud account (`/profile/custom-games`): title,
//! artwork, playtime, favorite and visibility.
//!
//! Each synced record keeps the values of its last sync in [`BASELINE`]. A
//! local value that differs from it goes up; otherwise a remote value that
//! differs comes down. The API never brings a deleted game back, so its id in
//! `removed` deletes the local one. An account without Hydra Cloud still
//! reads and deletes its custom games, but sends no change.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::api::{ApiError, HydraApi, Options};
use crate::game_requests::{self, AuthScope};
use crate::library_sync::{date_ms, dry_run};
use crate::{artwork, library_actions, scan, test_mode};

type Obj = Map<String, Value>;

pub const SHOP: &str = "custom";
/// The record field with the values of the last sync.
pub const BASELINE: &str = "customSync";
/// Set by a manual playtime change: the next sync replaces the total.
const PLAYTIME_REPLACED: &str = "customPlaytimeReplaced";
const TITLE_MAX_CHARS: usize = 200;
const PATH: &str = "/profile/custom-games";
const STEAMGRIDDB_CDN: &str = ".steamgriddb.com/";

/// An asset type of [`artwork`] and the API's field for it.
type Artwork = (&'static str, &'static str);

const ARTWORK: [Artwork; 4] = [
    ("icon", "iconUrl"),
    ("logo", "logoImageUrl"),
    ("hero", "libraryHeroImageUrl"),
    ("grid", "libraryImageUrl"),
];

/// The record fields that sync as they are: (local, remote).
const FLAGS: [(&str, &str); 3] = [
    ("favorite", "isFavorite"),
    ("isHiddenFromOthers", "isHiddenFromOthers"),
    ("isConcealed", "isConcealed"),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub created: usize,
    pub sent: usize,
    pub received: usize,
    pub deleted: usize,
    pub failed: usize,
}

impl Report {
    /// The local library changed.
    pub fn changed_library(&self) -> bool {
        self.received > 0 || self.deleted > 0
    }
}

type Listener = Box<dyn Fn() + Send + Sync>;

static LISTENER: OnceLock<Listener> = OnceLock::new();

/// Who syncs after a custom game changed on this computer.
pub fn on_changed(listener: impl Fn() + Send + Sync + 'static) {
    let _ = LISTENER.set(Box::new(listener));
}

/// A game changed on this computer; only custom games matter here.
pub fn changed(shop: &str) {
    if shop == SHOP
        && let Some(listener) = LISTENER.get()
    {
        listener();
    }
}

/// The next sync replaces the account's playtime instead of adding to it.
pub fn mark_playtime_replaced(game: &mut Obj) {
    if text(game, "shop") == Some(SHOP) {
        game.insert(PLAYTIME_REPLACED.into(), Value::Bool(true));
    }
}

/// Another account signed in: nothing was synced with it yet.
pub fn forget_account(game: &mut Obj) {
    game.remove(BASELINE);
}

pub fn is_synced(game: &Obj) -> bool {
    game.get(BASELINE).is_some_and(Value::is_object)
}

fn text<'a>(obj: &'a Obj, field: &str) -> Option<&'a str> {
    obj.get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
}

fn flag(obj: &Obj, field: &str) -> bool {
    obj.get(field).and_then(Value::as_bool).unwrap_or(false)
}

fn millis(game: &Obj) -> f64 {
    game.get("playTimeInMilliseconds")
        .and_then(Value::as_f64)
        .filter(|ms| ms.is_finite() && *ms > 0.0)
        .unwrap_or(0.0)
}

fn seconds(game: &Obj) -> i64 {
    (millis(game) / 1000.0) as i64
}

fn played_at(obj: &Obj) -> Option<i64> {
    obj.get("lastTimePlayed").and_then(date_ms)
}

/// The title as the API stores it, or None when nothing is left of it.
fn account_title(title: &str) -> Option<String> {
    let clean: String = title.chars().filter(|c| !c.is_control()).collect();
    let short: String = clean.trim().chars().take(TITLE_MAX_CHARS).collect();
    let short = short.trim_end().to_string();
    (!short.is_empty()).then_some(short)
}

fn options() -> Options {
    Options {
        needs_auth: true,
        timeout: Some(game_requests::TIMEOUT),
    }
}

struct Account {
    games: HashMap<String, Obj>,
    removed: HashSet<String>,
}

struct Run<'a> {
    db: &'a Db,
    api: &'a HydraApi,
    http: &'a reqwest::blocking::Client,
    scope: AuthScope,
    can_send: bool,
    report: Report,
    /// Artwork sent in this run, whose account URL is not known yet.
    sent_artwork: Vec<(String, Artwork, Value)>,
}

/// Syncs every custom game with the signed-in account. `has_cloud` allows
/// sending changes.
pub fn sync(
    db: &Db,
    api: &HydraApi,
    http: &reqwest::blocking::Client,
    has_cloud: bool,
) -> Result<Report, ApiError> {
    static RUNNING: Mutex<()> = Mutex::new(());
    let _guard = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let writes = !dry_run() && !test_mode::skip("custom games sync (writes to the account)");
    run(db, api, http, has_cloud && writes, writes)
}

fn run(
    db: &Db,
    api: &HydraApi,
    http: &reqwest::blocking::Client,
    can_send: bool,
    can_delete: bool,
) -> Result<Report, ApiError> {
    let mut sync = Run {
        db,
        api,
        http,
        scope: AuthScope::capture(api),
        can_send,
        report: Report::default(),
        sent_artwork: Vec::new(),
    };
    let mut account = match sync.account() {
        // An API without this feature has no such route.
        Err(ApiError::Status { status: 404, .. }) => return Ok(Report::default()),
        answer => answer?,
    };
    let games: Vec<(String, Obj)> = db
        .entries_where(keys::GAMES, |key, game: &Obj| {
            key.starts_with("custom:")
                && text(game, "objectId").is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
        })
        .map_err(database)?;
    for (key, game) in games {
        if !sync.scope.is_current(api) {
            return Ok(sync.report);
        }
        let id = text(&game, "objectId").unwrap_or_default().to_string();
        let deleted = flag(&game, "isDeleted");
        if account.removed.contains(&id) {
            if !deleted {
                library_actions::remove_from_library(db, api, SHOP, &id)
                    .map_err(|error| ApiError::Network(error.to_string()))?;
                sync.report.deleted += 1;
            }
            sync.forget(&key)?;
            continue;
        }
        let remote = account.games.remove(&id);
        let result = match remote {
            None if deleted => Ok(()),
            Some(_) if deleted && is_synced(&game) => {
                if can_delete {
                    sync.delete(&key, &id)
                } else {
                    Ok(())
                }
            }
            Some(remote) if deleted => sync.receive_new(&key, &remote),
            remote => sync.merge(&key, &game, remote),
        };
        sync.settle(&key, result)?;
    }
    for (id, remote) in account.games {
        let key = keys::game(SHOP, &id);
        let result = sync.receive_new(&key, &remote);
        sync.settle(&key, result)?;
    }
    sync.record_sent_artwork()?;
    Ok(sync.report)
}

fn database(error: hydra_db::Error) -> ApiError {
    ApiError::Network(format!("custom games database: {error}"))
}

impl Run<'_> {
    fn account(&self) -> Result<Account, ApiError> {
        let answer = self
            .scope
            .request(self.api, || self.api.get(PATH, &[], options()))?;
        let list = |field: &str| {
            answer
                .get(field)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        Ok(Account {
            games: list("games")
                .into_iter()
                .filter_map(|game| match game {
                    Value::Object(game) => Some((text(&game, "objectId")?.to_string(), game)),
                    _ => None,
                })
                .collect(),
            removed: list("removed")
                .iter()
                .filter_map(|id| id.as_str().map(str::to_string))
                .collect(),
        })
    }

    /// One refused game does not stop the others; a failed connection does.
    fn settle(&mut self, key: &str, result: Result<(), ApiError>) -> Result<(), ApiError> {
        match result {
            Err(error @ ApiError::Status { .. }) => {
                log::warn!("[custom-games] {key}: {error}");
                self.report.failed += 1;
                Ok(())
            }
            other => other,
        }
    }

    fn forget(&self, key: &str) -> Result<(), ApiError> {
        library_actions::with_write_lock(|| {
            if let Some(mut game) = self.db.get_in::<Obj>(keys::GAMES, key)
                && game.remove(BASELINE).is_some()
            {
                self.db.put_in(keys::GAMES, key, &game)?;
            }
            Ok(())
        })
        .map_err(database)
    }

    fn delete(&mut self, key: &str, id: &str) -> Result<(), ApiError> {
        let answer = self.scope.request(self.api, || {
            self.api.delete(&format!("{PATH}/{id}"), options())
        });
        match answer {
            Ok(_) | Err(ApiError::Status { status: 404, .. }) => {
                self.report.sent += 1;
                self.forget(key)
            }
            Err(error) => Err(error),
        }
    }

    /// A game of the account that this computer does not have.
    fn receive_new(&mut self, key: &str, remote: &Obj) -> Result<(), ApiError> {
        let id = text(remote, "objectId").unwrap_or_default();
        let title = text(remote, "title").unwrap_or_default();
        scan::put_custom_game(self.db, id, title, None, text(remote, "addedAt"))
            .map_err(|error| ApiError::Network(error.to_string()))?;
        let Some(game) = self.db.get_in::<Obj>(keys::GAMES, key) else {
            return Ok(());
        };
        self.merge(key, &game, Some(remote.clone()))
    }

    fn merge(&mut self, key: &str, game: &Obj, remote: Option<Obj>) -> Result<(), ApiError> {
        let known = game.get(BASELINE).and_then(Value::as_object).cloned();
        let existed = remote.is_some();
        let revision = library_actions::hydra_playtime_revision(Some(key));
        let changes = changes(game, known.as_ref(), remote.as_ref(), self.can_send);
        let sends = self.can_send && !changes.is_empty();
        let remote = match (sends, remote) {
            (false, None) => return Ok(()),
            (false, Some(remote)) => remote,
            (true, _) => {
                let id = text(game, "objectId").unwrap_or_default();
                let answer = self.scope.request(self.api, || {
                    self.api.put(
                        &format!("{PATH}/{id}"),
                        &Value::Object(changes.clone()),
                        options(),
                    )
                })?;
                if existed {
                    self.report.sent += 1;
                } else {
                    self.report.created += 1;
                }
                match answer {
                    Value::Object(remote) => remote,
                    _ => return Err(ApiError::Network("unreadable custom game".into())),
                }
            }
        };
        // Without Hydra Cloud a local change waits for the next subscription.
        let waits = |field: &str| !sends && changes.contains_key(field);
        let before = known.clone().unwrap_or_default();
        let mut received = false;
        let mut title = None;
        let updated = library_actions::update_game_record(self.db, key, |latest| {
            let mut baseline = Obj::new();
            let mut keep = |field: &str, value: Value| {
                let value = if waits(field) {
                    before.get(field).cloned().unwrap_or(Value::Null)
                } else {
                    value
                };
                baseline.insert(field.into(), value);
            };

            let account = text(&remote, "title").unwrap_or_default().to_string();
            if !waits("title")
                && latest.get("title") == game.get("title")
                && text(latest, "title").and_then(account_title).as_deref() != Some(&account)
            {
                title = Some(account.clone());
                received = true;
            }
            keep("title", json!(account));

            for (local, field) in FLAGS {
                let value = flag(&remote, field);
                if !waits(field)
                    && flag(latest, local) == flag(game, local)
                    && flag(latest, local) != value
                {
                    latest.insert(local.into(), Value::Bool(value));
                    received = true;
                }
                keep(field, Value::Bool(value));
            }

            let played = remote.get("lastTimePlayed").cloned().unwrap_or(Value::Null);
            if !waits("lastTimePlayed")
                && played_at(latest) == played_at(game)
                && played_at(latest) != date_ms(&played)
            {
                latest.insert("lastTimePlayed".into(), played.clone());
                received = true;
            }
            keep("lastTimePlayed", played);

            let total = remote
                .get("playTimeInSeconds")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let replaced_meanwhile =
                library_actions::hydra_playtime_revision(Some(key)) != revision;
            if !waits("playTimeInSeconds") && !replaced_meanwhile {
                latest.remove(PLAYTIME_REPLACED);
                let manual = flag(&remote, "hasManuallyUpdatedPlaytime");
                if flag(latest, "hasManuallyUpdatedPlaytime") != manual {
                    latest.insert("hasManuallyUpdatedPlaytime".into(), Value::Bool(manual));
                    received = true;
                }
                // The time since the read stays on top of the account's total.
                let difference = total - seconds(game);
                if difference != 0 {
                    let next = millis(latest) + difference as f64 * 1000.0;
                    latest.insert("playTimeInMilliseconds".into(), json!(next.max(0.0)));
                    received = true;
                }
            }
            keep("playTimeInSeconds", json!(total));

            baseline.insert(
                "artwork".into(),
                before.get("artwork").cloned().unwrap_or(json!({})),
            );
            latest.insert(BASELINE.into(), Value::Object(baseline));
        })
        .map_err(database)?;
        let Some(updated) = updated else {
            return Ok(());
        };
        if received {
            self.report.received += 1;
        }
        self.merge_artwork(key, &updated, title, &remote, existed, known.is_some())
    }

    fn merge_artwork(
        &mut self,
        key: &str,
        game: &Obj,
        title: Option<String>,
        remote: &Obj,
        existed: bool,
        known: bool,
    ) -> Result<(), ApiError> {
        let baseline = game
            .get(BASELINE)
            .and_then(|b| b.get("artwork"))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let id = text(game, "objectId").unwrap_or_default().to_string();
        let picks = artwork::selection(self.db, SHOP, &id);
        let mut settled: Vec<(Artwork, Value, Value)> = Vec::new();
        let mut incoming: Vec<(&'static str, Option<String>)> = Vec::new();
        for kind in ARTWORK {
            let (asset_type, field) = kind;
            let local = json!(artwork::custom_game_url(game, picks.as_ref(), asset_type));
            let account = json!(text(remote, field));
            let last = baseline.get(asset_type);
            let was = |side: &str| last.and_then(|l| l.get(side)).cloned().unwrap_or_default();
            let sends = if known && last.is_some() {
                local != was("local")
            } else {
                (!existed || account.is_null()) && !local.is_null()
            };
            if sends {
                if self.can_send {
                    self.send_artwork(&id, asset_type, &local)?;
                    self.sent_artwork.push((key.to_string(), kind, local));
                }
                continue;
            }
            let receives = account != was("remote") || last.is_none();
            if receives && account != local {
                let url = account
                    .as_str()
                    .filter(|url| url.starts_with("https://") || url.starts_with("http://"));
                incoming.push((asset_type, url.map(str::to_string)));
                settled.push((kind, account.clone(), account));
            } else {
                settled.push((kind, local, account));
            }
        }
        if title.is_some() || !incoming.is_empty() {
            self.receive(key, title, &incoming)?;
        }
        self.record_artwork(key, settled)
    }

    fn send_artwork(&self, id: &str, asset_type: &str, local: &Value) -> Result<(), ApiError> {
        let path = format!(
            "/profile/games/{SHOP}/{id}/artwork/{}",
            artwork::kind(asset_type)
        );
        match local.as_str() {
            None => self
                .scope
                .request(self.api, || self.api.delete(&path, options()))
                .map(|_| ()),
            Some(url) if url.starts_with("local:") => {
                artwork::upload_cloud(self.api, self.http, SHOP, id, asset_type, url)
                    .map_err(ApiError::Network)
            }
            Some(url) if url.starts_with("https://") && url.contains(STEAMGRIDDB_CDN) => self
                .scope
                .request(self.api, || {
                    self.api.put(
                        &path,
                        &json!({ "source": "steamgriddb", "url": url }),
                        options(),
                    )
                })
                .map(|_| ()),
            // The account only takes SteamGridDB images and uploads.
            Some(_) => Ok(()),
        }
    }

    /// Writes the account's title and artwork to the record and its assets.
    fn receive(
        &mut self,
        key: &str,
        title: Option<String>,
        incoming: &[(&'static str, Option<String>)],
    ) -> Result<(), ApiError> {
        let id = key.strip_prefix("custom:").unwrap_or_default();
        artwork::store_custom_game(self.db, id, title, incoming).map_err(ApiError::Network)?;
        self.report.received += 1;
        Ok(())
    }

    fn record_artwork(
        &self,
        key: &str,
        settled: Vec<(Artwork, Value, Value)>,
    ) -> Result<(), ApiError> {
        library_actions::update_game_record(self.db, key, |game| {
            let Some(Value::Object(baseline)) = game.get_mut(BASELINE) else {
                return;
            };
            let entry = baseline.entry("artwork").or_insert_with(|| json!({}));
            for (kind, local, remote) in settled {
                entry[kind.0] = json!({ "local": local, "remote": remote });
            }
        })
        .map(|_| ())
        .map_err(database)
    }

    /// The account gives an uploaded image a new URL: read it back, or the
    /// next sync would download this computer's own image.
    fn record_sent_artwork(&mut self) -> Result<(), ApiError> {
        if self.sent_artwork.is_empty() {
            return Ok(());
        }
        let account = self.account()?;
        for (key, kind, local) in std::mem::take(&mut self.sent_artwork) {
            let id = key.strip_prefix("custom:").unwrap_or_default();
            let Some(remote) = account.games.get(id) else {
                continue;
            };
            let url = json!(text(remote, kind.1));
            self.record_artwork(&key, vec![(kind, local, url)])?;
        }
        Ok(())
    }
}

/// The fields to send: all of them for a new game, else the ones that
/// changed since the last sync.
fn changes(game: &Obj, known: Option<&Obj>, remote: Option<&Obj>, can_send: bool) -> Obj {
    let mut body = Obj::new();
    let Some(title) = text(game, "title").and_then(account_title) else {
        return body;
    };
    let total = seconds(game);
    let replaced = flag(game, PLAYTIME_REPLACED);
    let manual = Value::Bool(flag(game, "hasManuallyUpdatedPlaytime"));
    let played = game.get("lastTimePlayed").cloned().unwrap_or(Value::Null);
    let Some(remote) = remote else {
        body.insert("title".into(), json!(title));
        for (local, field) in FLAGS {
            body.insert(field.into(), Value::Bool(flag(game, local)));
        }
        body.insert("playTimeInSeconds".into(), json!(total));
        body.insert("hasManuallyUpdatedPlaytime".into(), manual);
        for (field, value) in [
            ("lastTimePlayed", Some(&played)),
            ("addedAt", game.get("addedToLibraryAt")),
        ] {
            if let Some(at) = value.and_then(date_ms) {
                body.insert(field.into(), iso(at));
            }
        }
        return body;
    };
    let Some(known) = known else {
        // The first sync on this computer: the account's values win, but
        // no playtime is lost.
        let account = remote
            .get("playTimeInSeconds")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        if total > account {
            body.insert("playTimeInSeconds".into(), json!(total));
            if let Some(at) = date_ms(&played) {
                body.insert("lastTimePlayed".into(), iso(at));
            }
        }
        return body;
    };
    if known.get("title").and_then(Value::as_str) != Some(&title) {
        body.insert("title".into(), json!(title));
    }
    for (local, field) in FLAGS {
        if flag(known, field) != flag(game, local) {
            body.insert(field.into(), Value::Bool(flag(game, local)));
        }
    }
    let synced = known
        .get("playTimeInSeconds")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if replaced || total < synced {
        body.insert("playTimeInSeconds".into(), json!(total));
        body.insert("hasManuallyUpdatedPlaytime".into(), manual);
    } else if total > synced {
        body.insert("playTimeDeltaInSeconds".into(), json!(total - synced));
        // [`Run::merge`] looks for one name.
        if !can_send {
            body.insert("playTimeInSeconds".into(), json!(total));
        }
    }
    // The account clears it with a total of 0 that comes without it.
    if let Some(at) = date_ms(&played)
        && (replaced || Some(at) != played_at(known))
    {
        body.insert("lastTimePlayed".into(), iso(at));
    }
    body
}

fn iso(at: i64) -> Value {
    chrono::DateTime::from_timestamp_millis(at).map_or(Value::Null, |date| {
        json!(date.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(value: Value) -> Obj {
        value.as_object().cloned().unwrap()
    }

    fn game(seconds: i64) -> Obj {
        obj(json!({
            "objectId": "0d6f6f0e-6c0b-4d0c-9d55-2f6f0f6b8c11",
            "shop": "custom",
            "title": "Friday Night Funkin",
            "playTimeInMilliseconds": seconds * 1000,
            "lastTimePlayed": "2026-12-20T10:00:00.000Z",
            "addedToLibraryAt": "2026-11-01T10:00:00.000Z",
            "favorite": false,
        }))
    }

    /// The account's copy of [`game`], which is also what a sync remembers.
    fn account(seconds: i64) -> Obj {
        obj(json!({
            "title": "Friday Night Funkin",
            "playTimeInSeconds": seconds,
            "lastTimePlayed": "2026-12-20T10:00:00.000Z",
            "isFavorite": false,
            "isHiddenFromOthers": false,
            "isConcealed": false,
        }))
    }

    fn sent(game: &Obj, known: Option<i64>, remote: Option<i64>) -> Value {
        let (known, remote) = (known.map(account), remote.map(account));
        Value::Object(changes(game, known.as_ref(), remote.as_ref(), true))
    }

    #[test]
    fn a_new_game_sends_everything() {
        assert_eq!(
            sent(&game(3600), None, None),
            json!({
                "title": "Friday Night Funkin",
                "isFavorite": false,
                "isHiddenFromOthers": false,
                "isConcealed": false,
                "playTimeInSeconds": 3600,
                "hasManuallyUpdatedPlaytime": false,
                "lastTimePlayed": "2026-12-20T10:00:00.000Z",
                "addedAt": "2026-11-01T10:00:00.000Z",
            })
        );
    }

    #[test]
    fn an_unchanged_game_sends_nothing() {
        // another computer played: that comes down, nothing goes up
        assert_eq!(sent(&game(3600), Some(3600), Some(9000)), json!({}));
    }

    #[test]
    fn a_session_adds_to_the_account() {
        let mut played = game(3660);
        played.insert("lastTimePlayed".into(), json!("2026-12-27T10:00:00.000Z"));
        assert_eq!(
            sent(&played, Some(3600), Some(9000)),
            json!({
                "playTimeDeltaInSeconds": 60,
                "lastTimePlayed": "2026-12-27T10:00:00.000Z",
            })
        );
    }

    #[test]
    fn a_manual_playtime_replaces_the_account() {
        let mut manual = game(7200);
        manual.insert("hasManuallyUpdatedPlaytime".into(), json!(true));
        mark_playtime_replaced(&mut manual);
        assert_eq!(
            sent(&manual, Some(3600), Some(9000)),
            json!({
                "playTimeInSeconds": 7200,
                "hasManuallyUpdatedPlaytime": true,
                "lastTimePlayed": "2026-12-20T10:00:00.000Z",
            })
        );
    }

    #[test]
    fn a_reset_playtime_also_clears_the_last_session() {
        let mut reset = game(0);
        reset.insert("lastTimePlayed".into(), Value::Null);
        mark_playtime_replaced(&mut reset);
        assert_eq!(
            sent(&reset, Some(3600), Some(3600)),
            json!({ "playTimeInSeconds": 0, "hasManuallyUpdatedPlaytime": false })
        );
    }

    #[test]
    fn the_first_sync_on_a_computer_keeps_the_longer_playtime() {
        assert_eq!(sent(&game(60), None, Some(3600)), json!({}));
        assert_eq!(
            sent(&game(9000), None, Some(3600)),
            json!({
                "playTimeInSeconds": 9000,
                "lastTimePlayed": "2026-12-20T10:00:00.000Z",
            })
        );
    }

    #[test]
    fn titles_are_cut_like_the_account_does() {
        assert_eq!(account_title("  A\u{7}B \n").as_deref(), Some("AB"));
        assert_eq!(account_title(" \t "), None);
        assert_eq!(account_title(&"x".repeat(250)).unwrap().len(), 200);
    }
}
