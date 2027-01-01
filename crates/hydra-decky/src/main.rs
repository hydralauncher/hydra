//! The backend of Hydra's plugin for Decky Loader (Steam's Game Mode on
//! Linux). The plugin runs it once per request:
//!
//! ```text
//! hydra-decky <state folder> <command> [arguments]
//! ```
//!
//! and reads one JSON line from stdout: `{"ok":true,"data":…}` or
//! `{"ok":false,"error":"<code>","message":"…"}`.
//!
//! It works on the launcher's own data (the same database, session and cloud
//! save state), with the launcher's own code: the API client and library
//! writes of `hydra-core`, the playtime writes of `hydra-launch`, and Hydra
//! Cloud saves v2 of `hydra-cloud-save`. The database takes one process at a
//! time, so every command opens it, works and exits; while the launcher is
//! open the commands answer `launcher_running`.
//!
//! A game is a Steam app id or `custom:<object id>` ([`game_ref::GameRef`]).
//! A non-Steam game the player runs from Steam (a shortcut) is offered for
//! the library ([`custom`]); its save folders are the player's to choose
//! ([`saves`]).
//!
//! Steam tells the plugin about a game only once it is running, so the
//! restore that the launcher does before a launch happens here while no game
//! runs ([`cloud::sweep`]: at start, after a game closes). A session whose
//! save was not in step when the game started uploads nothing when it ends.
//!
//! An answer also carries `"usage"` and `"events"`, for `hydra_plugin.py`
//! alone: the usage data ([`usage`]). The plugin's own updates are
//! [`update`]'s.

mod account;
mod app;
mod cloud;
mod custom;
mod game_ref;
mod library;
mod running;
mod saves;
mod session;
mod state;
mod update;
mod usage;

use game_ref::GameRef;

use serde_json::{Value, json};

/// A failed command: a stable code for the plugin and a line for the log.
pub struct Fail {
    pub code: String,
    pub message: String,
}

pub type Res<T> = Result<T, Fail>;

pub fn fail<T>(code: &str, message: impl Into<String>) -> Res<T> {
    Err(Fail {
        code: code.to_string(),
        message: message.into(),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut answer = match run(&args) {
        Ok(data) => json!({ "ok": true, "data": data }),
        Err(fail) => {
            log::warn!("{}: {}", fail.code, fail.message);
            usage::failed(args.get(1).map_or("", String::as_str), &fail);
            json!({ "ok": false, "error": fail.code, "message": fail.message })
        }
    };
    usage::attach(&mut answer);
    log::logger().flush();
    println!("{answer}");
}

fn argument<'a>(args: &'a [String], index: usize, name: &str) -> Res<&'a str> {
    match args.get(index) {
        Some(value) if !value.is_empty() => Ok(value),
        _ => fail("bad_request", format!("missing argument: {name}")),
    }
}

/// A game: a Steam app id or `custom:<object id>`.
fn game(args: &[String], index: usize) -> Res<GameRef> {
    GameRef::parse(argument(args, index, "game")?)
}

/// A Steam app id (the Hydra object id of a Steam game).
fn app_id(args: &[String], index: usize) -> Res<&str> {
    let id = argument(args, index, "app id")?;
    if !hydra_core::steam_apps::is_valid_app_id(id) {
        return fail("bad_request", format!("not a Steam app id: {id}"));
    }
    Ok(id)
}

/// The app id Steam gave a non-Steam shortcut.
fn shortcut_id(args: &[String], index: usize) -> Res<&str> {
    let id = argument(args, index, "shortcut id")?;
    if id.len() > 10 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return fail("bad_request", format!("not a shortcut id: {id}"));
    }
    Ok(id)
}

fn optional(args: &[String], index: usize) -> Option<&str> {
    args.get(index)
        .map(String::as_str)
        .filter(|value| !value.is_empty())
}

fn millis(args: &[String], index: usize) -> Res<f64> {
    let text = argument(args, index, "milliseconds")?;
    match text.parse::<f64>() {
        Ok(value) if value.is_finite() && value >= 0.0 => Ok(value),
        _ => fail("bad_request", format!("not a duration: {text}")),
    }
}

fn run(args: &[String]) -> Res<Value> {
    let state_dir = std::path::PathBuf::from(argument(args, 0, "state folder")?);
    let command = argument(args, 1, "command")?;
    // These work while no one is signed in, and hold the database only briefly
    // or not at all.
    match command {
        "usage" => return usage::send(&state_dir),
        "usage-keep" => return usage::keep(&state_dir),
        "update-fetch" => return update::fetch(&state_dir),
        "update-install" => return update::install(&state_dir),
        _ => {}
    }
    let app = app::App::open(&state_dir)?;
    match command {
        "status" => app.status(),
        "account" => Ok(account::with_totals(&app)),
        "checkout" => account::checkout(&app),
        "sync-library" => library::sync(&app),
        "recents" => library::recents(&app),
        "game" => library::game(&app, &game(args, 2)?),
        "session-start" => session::start(
            &app,
            &game(args, 2)?,
            argument(args, 3, "title")?,
            optional(args, 4) == Some("shortcut"),
            match optional(args, 5) {
                Some(_) => Some(millis(args, 5)?),
                None => None,
            },
        ),
        "session-tick" => session::tick(&app, &game(args, 2)?, millis(args, 3)?),
        "session-end" => session::end(&app, &game(args, 2)?, millis(args, 3)?),
        "cloud-status" => cloud::status(&app, &game(args, 2)?),
        "cloud-sync" => cloud::sync(&app, &game(args, 2)?),
        "cloud-resolve" => cloud::resolve(&app, &game(args, 2)?, argument(args, 3, "side")?),
        "cloud-automatic" => cloud::set_automatic(
            &app,
            &game(args, 2)?,
            argument(args, 3, "on or off")? == "on",
        ),
        "shortcut" => custom::shortcut(
            &app,
            shortcut_id(args, 2)?,
            argument(args, 3, "executable")?,
            optional(args, 4).unwrap_or_default(),
        ),
        "add-custom" => custom::add_custom(
            &app,
            shortcut_id(args, 2)?,
            argument(args, 3, "executable")?,
            millis(args, 4)?,
            argument(args, 5, "title")?,
            optional(args, 6).and_then(|id| id.parse().ok()),
        ),
        "add-catalogue" => custom::add_catalogue(
            &app,
            shortcut_id(args, 2)?,
            argument(args, 3, "executable")?,
            millis(args, 4)?,
            app_id(args, 5)?,
            argument(args, 6, "title")?,
        ),
        "bind" => custom::bind(
            &app,
            shortcut_id(args, 2)?,
            argument(args, 3, "executable")?,
            millis(args, 4)?,
            &game(args, 5)?,
        ),
        "rename" => custom::rename(
            &app,
            &game(args, 2)?,
            argument(args, 3, "title")?,
            optional(args, 4).and_then(|id| id.parse().ok()),
        ),
        "browse" => saves::browse(
            &app,
            &game(args, 2)?,
            optional(args, 3),
            optional(args, 4).and_then(|listed| listed.parse().ok()),
        ),
        "igdb-titles" => custom::igdb_titles(&app, optional(args, 2).unwrap_or_default()),
        "catalogue-match" => custom::catalogue_match(&app, argument(args, 2, "title")?),
        "session-files" => saves::session_files(&app, &game(args, 2)?),
        "save-locations" => saves::locations(&app, &game(args, 2)?),
        "save-add" => saves::add(
            &app,
            &game(args, 2)?,
            argument(args, 3, "path")?,
            argument(args, 4, "dir or file")?,
        ),
        "save-remove" => saves::remove(&app, &game(args, 2)?, argument(args, 3, "raw path")?),
        "save-change" => saves::change(
            &app,
            &game(args, 2)?,
            argument(args, 3, "raw path")?,
            argument(args, 4, "path")?,
            argument(args, 5, "dir or file")?,
        ),
        "sweep" => cloud::sweep(&app),
        other => fail("bad_request", format!("unknown command: {other}")),
    }
}
