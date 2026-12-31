//! The account's games the plugin knows: Steam games and custom games. The
//! list the plugin shows, one game's record, and the install on this machine
//! that cloud saves need.

use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, Instant};

use hydra_core::library_sync::{self, MergeContext};
use hydra_core::steam_link::SteamPaths;
use hydra_core::{executables, igdb, steam_apps};
use hydra_db::keys;
use serde_json::{Map, Value, json};

use crate::app::App;
use crate::game_ref::GameRef;
use crate::{Res, fail};

/// How many games the plugin lists.
const RECENT_GAMES: usize = 12;

pub type Obj = Map<String, Value>;

pub fn record(app: &App, game: &GameRef) -> Option<Obj> {
    app.db
        .get_in::<Obj>(keys::GAMES, &game.db_key())
        .filter(|record| !is_deleted(record))
}

pub fn is_deleted(game: &Obj) -> bool {
    game.get("isDeleted").and_then(Value::as_bool) == Some(true)
}

pub fn text<'a>(game: &'a Obj, name: &str) -> Option<&'a str> {
    game.get(name)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// The game a record is of.
pub fn game_ref(game: &Obj) -> Option<GameRef> {
    let object_id = text(game, "objectId")?;
    match text(game, "shop")? {
        "steam" => Some(GameRef::steam(object_id)),
        "custom" => Some(GameRef::custom(object_id)),
        _ => None,
    }
}

/// What the plugin shows of a game: the record's own fields, else the shop
/// assets the library sync stored.
pub fn view(app: &App, game: &Obj) -> Value {
    let Some(reference) = game_ref(game) else {
        return Value::Null;
    };
    let key = reference.key();
    let assets: Option<Obj> = app.db.get_in(keys::GAME_SHOP_ASSETS, &reference.db_key());
    let field = |name: &str| {
        text(game, name)
            .or_else(|| assets.as_ref().and_then(|a| text(a, name)))
            .map(str::to_string)
    };
    let state = app.state.borrow();
    json!({
        "key": key,
        "shop": reference.shop,
        "objectId": reference.object_id,
        "title": field("title"),
        "iconUrl": field("iconUrl"),
        "libraryHeroImageUrl": field("libraryHeroImageUrl"),
        "coverImageUrl": field("coverImageUrl").or_else(|| igdb_cover(app, game)),
        "igdbId": game.get(igdb::FIELD).and_then(Value::as_i64),
        "executablePath": text(game, "executablePath"),
        "playTimeInMilliseconds": game.get("playTimeInMilliseconds").and_then(Value::as_f64).unwrap_or(0.0),
        "lastTimePlayed": game.get("lastTimePlayed").cloned().unwrap_or(Value::Null),
        "running": state.session(&key).is_some(),
        "cloud": state.cloud(&key).cloned().unwrap_or(Value::Null),
    })
}

/// The field of IGDB's answer with the game's cover.
const IGDB_COVER: &str = "coverImageUrl";
/// How many covers one run asks IGDB for: each is a request.
const IGDB_COVERS_PER_RUN: usize = 6;
/// No cover is asked for after a run took this long: the other commands wait
/// for it.
const IGDB_COVERS_TIME: Duration = Duration::from_secs(8);

fn has_art(game: &Obj) -> bool {
    text(game, "coverImageUrl").is_some() || text(game, "iconUrl").is_some()
}

/// The IGDB game of a custom game that has no art of its own.
fn igdb_game_without_art(game: &Obj) -> Option<i64> {
    if text(game, "shop") != Some("custom") || has_art(game) {
        return None;
    }
    match igdb::link(game) {
        igdb::Link::Game(id) => Some(id),
        _ => None,
    }
}

/// The cover of a custom game's IGDB game, from the answer kept last.
fn igdb_cover(app: &App, game: &Obj) -> Option<String> {
    let kept = igdb::kept_game(&app.db, igdb_game_without_art(game)?)?;
    kept.get(IGDB_COVER)
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
}

/// What [`load_igdb_cover`] did.
#[derive(PartialEq, Eq)]
pub enum CoverLoad {
    /// The game needs no cover, or the answer kept says whether it has one.
    NotNeeded,
    Asked,
    Failed,
}

/// Asks IGDB for the cover of a custom game that has no art, unless the
/// answer kept already says whether there is one.
pub fn load_igdb_cover(app: &App, game: &Obj) -> CoverLoad {
    let Some(id) = igdb_game_without_art(game) else {
        return CoverLoad::NotNeeded;
    };
    if igdb::kept_game(&app.db, id).is_some_and(|kept| kept.get(IGDB_COVER).is_some()) {
        return CoverLoad::NotNeeded;
    }
    match igdb::fetch_game(&app.db, &app.api, id) {
        Some(_) => CoverLoad::Asked,
        None => CoverLoad::Failed,
    }
}

/// The covers of the custom games played last, until [`IGDB_COVERS_TIME`]
/// passed or a request failed. The next run asks for the rest.
fn load_igdb_covers(app: &App) {
    let Ok(games) = app.db.entries::<Obj>(keys::GAMES) else {
        return;
    };
    let mut games: Vec<Obj> = games
        .into_iter()
        .map(|(_, game)| game)
        .filter(|game| !is_deleted(game) && igdb_game_without_art(game).is_some())
        .collect();
    games.sort_by_key(|game| {
        std::cmp::Reverse(game.get("lastTimePlayed").and_then(library_sync::date_ms))
    });
    let started = Instant::now();
    let mut asked = 0;
    for game in &games {
        if asked == IGDB_COVERS_PER_RUN || started.elapsed() >= IGDB_COVERS_TIME {
            break;
        }
        match load_igdb_cover(app, game) {
            CoverLoad::NotNeeded => {}
            CoverLoad::Asked => asked += 1,
            CoverLoad::Failed => break,
        }
    }
}

/// The remote library into the local one (the launcher's own merge), so
/// playtime from other machines and games added there show here. Custom
/// games come from the account's own list of them.
pub fn sync(app: &App) -> Res<Value> {
    let current = || true;
    let context = MergeContext {
        can_reconcile_custom_artwork: false,
        auth: library_sync::auth_context(&app.db),
        current: &current,
        progress: None,
        epic_connection_id: None,
    };
    if let Err(stop) = library_sync::merge_with_remote_games(&app.db, &app.api, &context) {
        return fail("library_sync_failed", format!("{stop:?}"));
    }
    sync_custom_games(app);
    load_igdb_covers(app);
    Ok(json!({}))
}

/// The custom games with the account (new ones, playtime, titles). Sending
/// changes takes Hydra Cloud; an API without the route answers nothing.
pub fn sync_custom_games(app: &App) {
    let has_cloud = app.cloud_ctx().has_active_subscription();
    let http = hydra_store::http_client();
    match hydra_core::custom_games_sync::sync(&app.db, &app.api, &http, has_cloud) {
        Ok(report) if report.failed > 0 => log::warn!("custom games sync: {report:?}"),
        Ok(_) => {}
        Err(error) => log::warn!("custom games sync: {error:?}"),
    }
}

/// The games played most recently.
pub fn recents(app: &App) -> Res<Value> {
    let games: Vec<(String, Obj)> = match app.db.entries(keys::GAMES) {
        Ok(games) => games,
        Err(error) => return fail("database", error.to_string()),
    };
    let mut played: Vec<(i64, Obj)> = games
        .into_iter()
        .map(|(_, game)| game)
        .filter(|game| matches!(text(game, "shop"), Some("steam" | "custom")))
        .filter(|game| !is_deleted(game))
        .filter_map(|game| {
            let at = game.get("lastTimePlayed").and_then(library_sync::date_ms)?;
            Some((at, game))
        })
        .collect();
    played.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    played.truncate(RECENT_GAMES);
    Ok(Value::Array(
        played.iter().map(|(_, game)| view(app, game)).collect(),
    ))
}

pub fn game(app: &App, game: &GameRef) -> Res<Value> {
    match record(app, game) {
        Some(record) => Ok(view(app, &record)),
        None => fail("not_in_library", game.db_key()),
    }
}

fn stored_executable(app: &App, game: &GameRef) -> Option<String> {
    record(app, game)
        .as_ref()
        .and_then(|record| text(record, "executablePath").map(str::to_string))
        .filter(|path| Path::new(path).is_file())
}

/// Installed here: the record's executable exists, or Steam installed it.
pub fn is_installed(app: &App, game: &GameRef) -> bool {
    stored_executable(app, game).is_some()
        || (game.is_steam()
            && steam_apps::find_installed_app(&game.object_id, &SteamPaths::detect().libraries)
                .is_some())
}

/// The game's executable: the record's, else (a Steam game) the one in its
/// Steam install, bound to the record (a game added on another machine has
/// none here). The cloud save services need it to find the saves.
pub fn executable(app: &App, game: &GameRef) -> Option<String> {
    if let Some(stored) = stored_executable(app, game) {
        return Some(stored);
    }
    if !game.is_steam() {
        return None;
    }
    let app_id = game.object_id.as_str();
    let key = game.db_key();
    let paths = SteamPaths::detect();
    let installed = steam_apps::find_installed_app(app_id, &paths.libraries)?;
    let infos = steam_apps::read_steam_app_info(
        paths.steam.as_deref()?,
        &HashSet::from([app_id.to_string()]),
    )
    .ok()?;
    let found = steam_apps::resolve_executable(infos.get(app_id)?, &installed.install_directory)?;
    let found = found.to_string_lossy().into_owned();
    // a stale path (another machine's, a moved install) gives way first
    let _ = hydra_core::library_actions::update_game_record(&app.db, &key, |record| {
        let stale = record
            .get("executablePath")
            .and_then(Value::as_str)
            .is_some_and(|path| !path.is_empty() && !Path::new(path).is_file());
        if stale {
            record.remove("executablePath");
        }
    });
    executables::bind(&app.db, &key, &found).or(Some(found))
}

/// The executable, and the Proton prefix a Windows one runs in: Steam's own
/// for a Steam install (written to the record by the launcher's lookup),
/// else the one the record keeps (a shortcut's, see [`crate::custom`]).
pub fn install(app: &App, game: &GameRef) -> Option<(String, Option<String>)> {
    let executable = executable(app, game)?;
    let prefix =
        hydra_launch::steam_compatibility_prefix(&app.db, &game.shop, &game.object_id, &executable)
            .map(|prefix| prefix.to_string_lossy().into_owned())
            .or_else(|| {
                record(app, game)
                    .as_ref()
                    .and_then(|record| text(record, "winePrefixPath").map(str::to_string))
                    .filter(|prefix| Path::new(prefix).is_dir())
            });
    Some((executable, prefix))
}
