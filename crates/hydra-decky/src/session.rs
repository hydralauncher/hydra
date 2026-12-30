//! A game session Steam reported: a Steam game joins the library when it
//! isn't there, its playtime is counted the way the launcher's watcher counts
//! it, and its save is uploaded when it ends. A custom game (a non-Steam
//! shortcut) is in the library already: the player added it
//! ([`crate::custom`]).

use hydra_analytics::Event;
use hydra_core::api::{ApiError, Options};
use hydra_core::{library_actions, library_sync};
use hydra_launch::watcher::{self, PlaytimeScope};
use serde_json::{Value, json};

use crate::app::App;
use crate::game_ref::GameRef;
use crate::library::{self, Obj};
use crate::{Res, cloud, fail, usage};

const MS_PER_SECOND: f64 = 1000.0;
/// Playtime kept locally is sent once this much is waiting (the launcher's
/// interval).
const UPLOAD_EVERY_MS: f64 = 3.0 * 60.0 * 1000.0;
const IMPORT_LOOKUP: std::time::Duration = std::time::Duration::from_millis(3000);

const UNSYNCED: &str = "unsyncedDeltaPlayTimeInMilliseconds";

/// Whether the account imports this game's playtime from Steam: the
/// account's answer (a 404 is "no"), else the cached flag.
fn has_active_steam_import(app: &App, app_id: &str, cached: bool) -> bool {
    let answer = app.api.get(
        &format!("/profile/games/steam/{app_id}"),
        &[],
        Options {
            needs_auth: true,
            timeout: Some(IMPORT_LOOKUP),
        },
    );
    match answer {
        Ok(status) => status.get("hasActiveSteamImport").and_then(Value::as_bool) == Some(true),
        Err(ApiError::Status { status: 404, .. }) => false,
        Err(_) => cached,
    }
}

/// A Steam game played from Steam whose playtime the account imports from
/// Steam counts no Hydra playtime, unless the game asks for it (the
/// launcher's rule for Steam sessions). A shortcut's session is not Steam's
/// playtime of that game, so it counts; so does a custom game's.
fn counts_playtime(app: &App, game: &GameRef, record: &Obj, shortcut: bool) -> bool {
    if !game.is_steam() || shortcut {
        return true;
    }
    let flag = |name: &str| record.get(name).and_then(Value::as_bool) == Some(true);
    !has_active_steam_import(app, &game.object_id, flag("hasActiveSteamImport"))
        || flag("enableHydraPlaytimeTracking")
}

/// The session starts: a Steam game missing from the library is added.
/// `started_at_ms`: when the game started, if before now (a custom game
/// added while it runs); that time counts too.
pub fn start(
    app: &App,
    game: &GameRef,
    title: &str,
    shortcut: bool,
    started_at_ms: Option<f64>,
) -> Res<Value> {
    let mut added = false;
    if library::record(app, game).is_none() {
        if !game.is_steam() {
            return fail("not_in_library", game.db_key());
        }
        if let Err(error) = library_actions::add_to_library(
            &app.db,
            &app.api,
            "steam",
            &game.object_id,
            title,
            None,
        ) {
            return fail("add_failed", format!("{error:?}"));
        }
        added = true;
        hydra_analytics::track(Event::GameAdded {
            shop: usage::shop_of(game),
            via: "played",
            igdb: false,
        });
    }
    let Some(record) = library::record(app, game) else {
        return fail(
            "add_failed",
            "the game is not in the library after adding it",
        );
    };
    let counts = counts_playtime(app, game, &record, shortcut);
    let cloud = cloud::before_session(app, game);
    let key = game.key();
    let now_ms = chrono::Utc::now().timestamp_millis() as f64;
    let earlier = started_at_ms.filter(|at| *at > 0.0 && *at < now_ms);
    let started_at = earlier.and_then(|at| {
        chrono::DateTime::from_timestamp_millis(at as i64)
            .map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    });
    let played = earlier.map(|at| (now_ms - uncounted_since(&record, at)).max(0.0));
    let facts = usage::wanted().then(|| {
        json!({
            "shortcut": shortcut,
            "added": added,
            "cloud": usage::cloud_state(&cloud),
            "playedMs": played.unwrap_or(0.0),
            "user": usage::user(),
        })
    });
    app.state
        .borrow_mut()
        .start_session(&key, counts, started_at, facts);
    app.state.borrow().save();
    if counts {
        match played {
            // the time already played joins the playtime now
            Some(played) => count(app, game, played, false),
            None => {
                let now = library_actions::now_iso();
                let scope = PlaytimeScope::capture(Some(&app.api), &game.db_key());
                watcher::persist_playtime(
                    &app.db,
                    Some(&app.api),
                    &game.db_key(),
                    scope,
                    None,
                    |record| {
                        record.insert("lastTimePlayed".into(), json!(now));
                    },
                );
            }
        }
    }
    let record = library::record(app, game).unwrap_or(record);
    Ok(json!({
        "added": added,
        "countsPlaytime": counts,
        "cloud": cloud,
        "game": library::view(app, &record),
    }))
}

/// From when a run of the game that started at `started_at_ms` isn't counted
/// yet. A session of the same run may have counted a part before the plugin
/// lost sight of it; every count sets `lastTimePlayed`.
fn uncounted_since(record: &Obj, started_at_ms: f64) -> f64 {
    let counted_until = record.get("lastTimePlayed").and_then(library_sync::date_ms);
    counted_until.map_or(started_at_ms, |until| started_at_ms.max(until as f64))
}

/// Adds `delta` to the game's playtime, and sends what is waiting when it is
/// due (or `flush`). A custom game's playtime goes with the account's custom
/// games, once the session ends.
fn count(app: &App, game: &GameRef, delta: f64, flush: bool) {
    let key = game.db_key();
    let now = library_actions::now_iso();
    let scope = PlaytimeScope::capture(Some(&app.api), &key);
    let steam = game.is_steam();
    watcher::persist_playtime(
        &app.db,
        Some(&app.api),
        &key,
        scope,
        Some(delta),
        |record| {
            if steam {
                let waiting = record.get(UNSYNCED).and_then(Value::as_f64).unwrap_or(0.0);
                record.insert(UNSYNCED.into(), json!(waiting + delta));
            }
            record.insert("lastTimePlayed".into(), json!(now));
        },
    );
    if !steam {
        if flush {
            library::sync_custom_games(app);
        }
        return;
    }
    let Some(record) = library::record(app, game) else {
        return;
    };
    let waiting = record.get(UNSYNCED).and_then(Value::as_f64).unwrap_or(0.0);
    if waiting <= 0.0 || !(flush || waiting >= UPLOAD_EVERY_MS) {
        return;
    }
    let sent = if record.get("remoteId").is_some_and(|id| !id.is_null()) {
        watcher::track_playtime(&app.db, &app.api, &record, waiting, &now).is_ok()
    } else {
        // not registered yet: the registration carries the whole playtime
        library_actions::create_game(&app.db, &app.api, &record).is_ok()
            && library::record(app, game)
                .is_some_and(|record| record.get("remoteId").is_some_and(|id| !id.is_null()))
    };
    if sent {
        let scope = PlaytimeScope::capture(Some(&app.api), &key);
        watcher::persist_playtime(&app.db, Some(&app.api), &key, scope, None, |record| {
            record.insert(UNSYNCED.into(), json!(0.0));
        });
    }
}

fn session_counts(app: &App, game: &GameRef) -> Option<bool> {
    let state = app.state.borrow();
    let session = state.session(&game.key())?;
    Some(session.get("countsPlaytime").and_then(Value::as_bool) != Some(false))
}

pub fn tick(app: &App, game: &GameRef, delta: f64) -> Res<Value> {
    match session_counts(app, game) {
        None => return fail("no_session", game.db_key()),
        Some(true) => count(app, game, delta, false),
        Some(false) => {}
    }
    let mut state = app.state.borrow_mut();
    let changed = if usage::wanted() {
        state.add_played(&game.key(), delta)
    } else {
        state.forget_facts(&game.key())
    };
    if changed {
        state.save();
    }
    Ok(json!({}))
}

/// The session as one event, once it is over. One that started while the usage
/// data was switched off isn't told, nor one of another account: the launcher
/// can hold the end up until someone else signed in.
fn track(game: &GameRef, session: &Value, delta: f64, cloud: &Value) {
    let Some(facts) = session.get("facts") else {
        return;
    };
    if facts.get("user").and_then(Value::as_str) != usage::user() {
        return;
    }
    let is = |value: Option<&Value>| value.and_then(Value::as_bool) == Some(true);
    let played = facts.get("playedMs").and_then(Value::as_f64);
    hydra_analytics::track(Event::GameSession {
        shop: usage::shop_of(game),
        shortcut: is(facts.get("shortcut")),
        added: is(facts.get("added")),
        counted: is(session.get("countsPlaytime")),
        seconds: ((played.unwrap_or(0.0) + delta) / MS_PER_SECOND) as u32,
        cloud_before: usage::cloud_word(facts.get("cloud").and_then(Value::as_str)),
        cloud_after: usage::cloud_state(cloud),
        action: usage::cloud_action(cloud),
    });
}

pub fn end(app: &App, game: &GameRef, delta: f64) -> Res<Value> {
    let Some(counts) = session_counts(app, game) else {
        return fail("no_session", game.db_key());
    };
    // Not running any more before anything syncs, or the exit backup skips it.
    let session = app.state.borrow_mut().end_session(&game.key());
    app.state.borrow().save();
    if counts {
        count(app, game, delta, true);
    }
    let cloud = cloud::after_session(app, game);
    if let Some(session) = &session {
        track(game, session, delta, &cloud);
    }
    let record = library::record(app, game)
        .map(|record| library::view(app, &record))
        .unwrap_or(Value::Null);
    Ok(json!({ "cloud": cloud, "game": record }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_a_run_once() {
        let launch = 1_798_588_800_000.0; // 2026-12-30
        let since = |last_played: Value| {
            let record = json!({ "lastTimePlayed": last_played });
            uncounted_since(record.as_object().expect("a record"), launch)
        };
        assert_eq!(since(Value::Null), launch);
        assert_eq!(since(json!("2026-12-29T00:00:00.000Z")), launch);
        assert_eq!(since(json!("2026-12-30T00:10:00.000Z")), launch + 600_000.0);
    }
}
