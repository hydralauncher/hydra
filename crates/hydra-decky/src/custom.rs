//! A non-Steam game the player runs from Steam's Game Mode (a Steam
//! shortcut): the plugin offers to add it to the library, as a custom game
//! (the launcher's own, with cloud saves v2) or as the catalogue game it is.
//! The running session counts from the moment the game started.

use std::path::{Path, PathBuf};
use std::time::Duration;

use hydra_analytics::Event;
use hydra_core::api::{ApiError, Options};
use hydra_core::library_actions;
use hydra_core::scan::{self, CustomGameError};
use hydra_core::steam_link::SteamPaths;
use hydra_db::keys;
use serde_json::{Value, json};

use crate::app::App;
use crate::game_ref::GameRef;
use crate::library::{self, Obj};
use crate::{Res, fail, session, usage};

const IGDB_TIMEOUT: Duration = Duration::from_secs(10);
/// The API answers no IGDB title for a shorter text.
const IGDB_MIN_CHARS: usize = 2;
const IGDB_MAX_CHARS: usize = 100;

/// Folders a game keeps its executable in, under the folder named after it.
const NESTED_DIRS: &[&str] = &[
    "bin", "bin32", "bin64", "binaries", "win32", "win64", "x64", "x86", "game", "runtime",
    "engine", "wingdk", "shipping", "release", "build", "app",
];

/// Folders that name a place, never a game.
const PLACE_DIRS: &[&str] = &[
    "games",
    "game",
    "common",
    "steamapps",
    "downloads",
    "desktop",
    "home",
    "documents",
    "program files",
    "program files (x86)",
    "drive_c",
    "c:",
    "d:",
    "e:",
    "mnt",
    "media",
    "run",
    "var",
    "opt",
    "usr",
    "roms",
    "heroic",
    "lutris",
];

/// Steam's executable of a shortcut is quoted.
fn unquote(path: &str) -> String {
    path.trim().trim_matches('"').trim().to_string()
}

/// Letters and digits only, in lower case.
fn letters(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// The launcher's rule for one game's titles in two places.
pub fn same_title(a: &str, b: &str) -> bool {
    let a = letters(a);
    !a.is_empty() && a == letters(b)
}

/// `CaveStory_v2-final` gives `Cave Story v2 final`.
fn readable(name: &str) -> String {
    let mut out = String::new();
    let mut previous: Option<char> = None;
    for c in name.chars() {
        let c = if matches!(c, '_' | '-' | '.') { ' ' } else { c };
        if previous.is_some_and(|p| p.is_lowercase() && c.is_uppercase()) {
            out.push(' ');
        }
        out.push(c);
        previous = Some(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How many folders up from the executable the game's folder is looked for.
const GAME_FOLDER_LEVELS: usize = 4;

/// The folder named after the game: the executable's, above the folders a
/// game keeps its executable in.
fn game_folder(executable: &str) -> Option<String> {
    let mut dir = Path::new(executable).parent()?;
    for _ in 0..GAME_FOLDER_LEVELS {
        let name = dir.file_name()?.to_string_lossy().into_owned();
        if !NESTED_DIRS.contains(&name.to_lowercase().as_str()) {
            let lower = name.to_lowercase();
            if PLACE_DIRS.contains(&lower.as_str()) || lower.starts_with('.') {
                return None;
            }
            return Some(name);
        }
        dir = dir.parent()?;
    }
    None
}

/// The title the add dialog starts with, and where it comes from:
/// the shortcut's name in Steam when the player renamed it, else the game's
/// folder, else the file.
fn guess_title(executable: &str, shortcut_name: &str) -> (String, &'static str, String) {
    let file = Path::new(executable)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = scan::title_from_executable(executable);
    let name = shortcut_name.trim();
    if !name.is_empty() && !same_title(name, &stem) && !same_title(name, &file) {
        return (name.to_string(), "steam", name.to_string());
    }
    if let Some(folder) = game_folder(executable) {
        let title = readable(&folder);
        if letters(&title).chars().count() >= 2 {
            return (title, "folder", folder);
        }
    }
    (readable(&stem), "file", file)
}

/// Steam's Proton prefix for the shortcut, once Steam made one (the game ran
/// with Proton).
fn shortcut_prefix(shortcut_id: &str) -> Option<String> {
    let paths = SteamPaths::detect();
    let mut roots: Vec<PathBuf> = paths.steam.into_iter().collect();
    roots.extend(paths.libraries);
    roots
        .iter()
        .map(|root| {
            root.join("steamapps")
                .join("compatdata")
                .join(shortcut_id)
                .join("pfx")
        })
        .find(|prefix| prefix.is_dir())
        .map(|prefix| prefix.to_string_lossy().into_owned())
}

fn records(app: &App) -> Res<Vec<Obj>> {
    match app.db.entries::<Obj>(keys::GAMES) {
        Ok(entries) => Ok(entries
            .into_iter()
            .map(|(_, game)| game)
            .filter(|game| !library::is_deleted(game))
            .collect()),
        Err(error) => fail("database", error.to_string()),
    }
}

/// What the plugin knows about a running shortcut: the library's game with
/// this executable, else what the add dialog starts with.
///
/// `{ "game": view }`, or `{ "game": null, "title", "source": "steam" |
/// "folder" | "file", "from", "sameTitle": view | null, "prefix",
/// "hasCloud" }`. `sameTitle`: a custom game of the library with that title
/// (added on another machine, its executable is elsewhere).
pub fn shortcut(app: &App, shortcut_id: &str, executable: &str, name: &str) -> Res<Value> {
    let executable = unquote(executable);
    let games = records(app)?;
    let bound = games.iter().find(|game| {
        library::text(game, "executablePath") == Some(executable.as_str())
            && library::game_ref(game).is_some()
    });
    if let Some((record, game)) =
        bound.and_then(|record| Some((record, library::game_ref(record)?)))
    {
        // Steam makes the prefix on the shortcut's first run with Proton.
        let prefix = shortcut_prefix(shortcut_id);
        if prefix.is_some() && library::text(record, "winePrefixPath") != prefix.as_deref() {
            bind_install(app, &game, shortcut_id, &executable)?;
        }
        let record = library::record(app, &game).unwrap_or_else(|| record.clone());
        return Ok(json!({ "game": library::view(app, &record) }));
    }
    let (title, source, from) = guess_title(&executable, name);
    let same = games.iter().find(|game| {
        library::text(game, "shop") == Some("custom")
            && library::text(game, "title").is_some_and(|other| same_title(other, &title))
    });
    let has_cloud = app.cloud_ctx().has_active_subscription();
    Ok(json!({
        "game": null,
        "title": title,
        "source": source,
        "from": from,
        "sameTitle": same.map(|game| library::view(app, game)),
        "prefix": shortcut_prefix(shortcut_id),
        "hasCloud": has_cloud,
    }))
}

/// The shortcut's executable and Proton prefix into the game's record.
fn bind_install(app: &App, game: &GameRef, shortcut_id: &str, executable: &str) -> Res<()> {
    let prefix = shortcut_prefix(shortcut_id);
    let written = library_actions::update_game_record(&app.db, &game.db_key(), |record| {
        record.insert("executablePath".into(), json!(executable));
        if let Some(prefix) = &prefix {
            record.insert("winePrefixPath".into(), json!(prefix));
        }
    });
    match written {
        Ok(_) => Ok(()),
        Err(error) => fail("database", error.to_string()),
    }
}

/// A new custom game for the shortcut, its session started when the game
/// did (`started_at_ms`), sent to the account. `igdb_id`: the IGDB game the
/// player picked.
pub fn add_custom(
    app: &App,
    shortcut_id: &str,
    executable: &str,
    started_at_ms: f64,
    title: &str,
    igdb_id: Option<i64>,
) -> Res<Value> {
    let executable = unquote(executable);
    let title = title.trim();
    if title.is_empty() {
        return fail("bad_request", "a title is needed");
    }
    let object_id = match scan::add_custom_game(&app.db, title, Some(&executable)) {
        Ok((object_id, _)) => object_id,
        Err(CustomGameError::Duplicate) => {
            return fail("duplicate", "a game with this executable is in the library");
        }
        Err(CustomGameError::Db(error)) => return fail("database", error),
    };
    let game = GameRef::custom(&object_id);
    bind_install(app, &game, shortcut_id, &executable)?;
    if let Some(id) = igdb_id.filter(|id| *id > 0) {
        let _ = library_actions::update_game_record(&app.db, &game.db_key(), |record| {
            record.insert(hydra_core::igdb::FIELD.into(), json!(id));
        });
    }
    track_added(&game, "custom", igdb_id.is_some());
    let started = session::start(app, &game, title, true, Some(started_at_ms))?;
    library::sync_custom_games(app);
    Ok(with_game(app, &game, started))
}

/// The catalogue game the shortcut is (a copy from another store), added to
/// the library with the shortcut's executable, its session started when the
/// game did.
pub fn add_catalogue(
    app: &App,
    shortcut_id: &str,
    executable: &str,
    started_at_ms: f64,
    app_id: &str,
    title: &str,
) -> Res<Value> {
    let executable = unquote(executable);
    let game = GameRef::steam(app_id);
    if library::record(app, &game).is_none()
        && let Err(error) =
            library_actions::add_to_library(&app.db, &app.api, "steam", app_id, title, None)
    {
        return fail("add_failed", format!("{error:?}"));
    }
    bind_install(app, &game, shortcut_id, &executable)?;
    track_added(&game, "catalogue", true);
    let started = session::start(app, &game, title, true, Some(started_at_ms))?;
    Ok(with_game(app, &game, started))
}

/// The shortcut is a game of the library (`sameTitle` of [`shortcut`]):
/// its executable and prefix here go to that game.
pub fn bind(
    app: &App,
    shortcut_id: &str,
    executable: &str,
    started_at_ms: f64,
    game: &GameRef,
) -> Res<Value> {
    let executable = unquote(executable);
    let Some(record) = library::record(app, game) else {
        return fail("not_in_library", game.db_key());
    };
    let title = library::text(&record, "title")
        .unwrap_or_default()
        .to_string();
    bind_install(app, game, shortcut_id, &executable)?;
    track_added(game, "linked", false);
    let started = session::start(app, game, &title, true, Some(started_at_ms))?;
    Ok(with_game(app, game, started))
}

fn track_added(game: &GameRef, via: &'static str, igdb: bool) {
    hydra_analytics::track(Event::GameAdded {
        shop: usage::shop_of(game),
        via,
        igdb,
    });
}

/// A custom game's new title and IGDB game (`0`: none of IGDB's, `None`:
/// as it was), sent to the account. Answers the game as it is now.
pub fn rename(app: &App, game: &GameRef, title: &str, igdb_id: Option<i64>) -> Res<Value> {
    let title = title.trim();
    if game.shop != "custom" {
        return fail(
            "bad_request",
            "only a custom game has a title of the player's",
        );
    }
    if title.is_empty() {
        return fail("bad_request", "a title is needed");
    }
    let key = game.db_key();
    let patched = library_actions::update_game_record(&app.db, &key, |record| {
        record.insert("title".into(), json!(title));
        if let Some(id) = igdb_id.filter(|id| *id >= 0) {
            record.insert(hydra_core::igdb::FIELD.into(), json!(id));
        }
    });
    match patched {
        Ok(Some(_)) => {}
        Ok(None) => return fail("not_found", key),
        Err(error) => return fail("database", error.to_string()),
    }
    // the title the launcher's lists read
    if let Some(mut assets) = app.db.get_in::<Obj>(keys::GAME_SHOP_ASSETS, &key) {
        assets.insert("title".into(), json!(title));
        if let Err(error) = app.db.put_in(keys::GAME_SHOP_ASSETS, &key, &assets) {
            log::warn!("rename assets: {error}");
        }
    }
    library::sync_custom_games(app);
    if let Some(record) = library::record(app, game) {
        library::load_igdb_cover(app, &record);
    }
    library::game(app, game)
}

/// The session's answer, with the game as it is now.
fn with_game(app: &App, game: &GameRef, mut started: Value) -> Value {
    if let Some(record) = library::record(app, game) {
        library::load_igdb_cover(app, &record);
        started["game"] = library::view(app, &record);
    }
    started
}

/// The IGDB games whose title or alternative title matches `text`, best
/// first (the API's `/igdb/games`).
pub fn igdb_titles(app: &App, text: &str) -> Res<Value> {
    let key: String = text
        .trim()
        .chars()
        .take(IGDB_MAX_CHARS)
        .collect::<String>()
        .to_lowercase();
    if key.chars().count() < IGDB_MIN_CHARS {
        return Ok(json!([]));
    }
    let options = Options {
        needs_auth: false,
        timeout: Some(IGDB_TIMEOUT),
    };
    let answer = match app.api.get("/igdb/games", &[("title", key)], options) {
        Ok(answer) => answer,
        Err(ApiError::Status { status: 404, .. }) => {
            return fail("igdb_unavailable", "this API has no IGDB titles");
        }
        Err(error) => return fail("offline", format!("{error:?}")),
    };
    let games = answer.get("games").and_then(Value::as_array);
    let text = |game: &Value, name: &str| {
        game.get(name)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let games: Vec<Value> = games
        .into_iter()
        .flatten()
        .filter_map(|game| {
            let id = game.get("id")?.as_i64().filter(|id| *id > 0)?;
            Some(json!({
                "id": id,
                "title": text(game, "title")?,
                "releaseYear": game.get("releaseYear").and_then(Value::as_i64),
                "publisher": text(game, "publisher"),
                "coverImageUrl": text(game, "coverImageUrl"),
            }))
        })
        .collect();
    Ok(Value::Array(games))
}

/// The Steam catalogue game with exactly this title (the launcher's custom
/// game form asks the same), or null.
pub fn catalogue_match(app: &App, title: &str) -> Res<Value> {
    let query = [
        ("query", title.to_string()),
        ("limit", "3".into()),
        ("shop", "steam".into()),
    ];
    let answer = match app
        .api
        .get("/catalogue/search/suggestions", &query, Options::public())
    {
        Ok(answer) => answer,
        Err(error) => {
            log::warn!("catalogue lookup: {error:?}");
            return Ok(Value::Null);
        }
    };
    let text = |item: &Value, key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    let found = answer.as_array().into_iter().flatten().find_map(|item| {
        let found = text(item, "title")?;
        let shop = text(item, "shop")?;
        let object_id = text(item, "objectId")?;
        (same_title(&found, title) && shop == "steam")
            .then(|| json!({ "objectId": object_id, "title": found }))
    });
    Ok(found.unwrap_or(Value::Null))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_names() {
        assert_eq!(readable("CaveStory"), "Cave Story");
        assert_eq!(readable("hollow_knight"), "hollow knight");
        assert_eq!(readable("Celeste"), "Celeste");
        assert_eq!(readable("Doukutsu"), "Doukutsu");
        assert_eq!(readable("Game.Name-v2"), "Game Name v2");
    }

    #[test]
    fn titles_from_shortcuts() {
        let exe = "/home/deck/Games/CaveStory/Doukutsu.exe";
        assert_eq!(guess_title(exe, "Doukutsu.exe").0, "Cave Story");
        assert_eq!(guess_title(exe, "Doukutsu").1, "folder");
        assert_eq!(guess_title(exe, "Cave Story+").0, "Cave Story+");
        let nested = "/home/deck/Games/HollowKnight/x64/hollow_knight.exe";
        assert_eq!(guess_title(nested, "hollow_knight.exe").0, "Hollow Knight");
        let loose = "/home/deck/Games/game.exe";
        assert_eq!(
            guess_title(loose, "game.exe"),
            ("game".into(), "file", "game.exe".into())
        );
    }
}
