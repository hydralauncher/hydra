//! The plugin's usage and error events, to Hydra's PostHog like the
//! launcher's (`hydra-analytics`), with `app` = `decky`.
//!
//! There is one switch, the launcher's "Share usage data". It is in the
//! launcher's database, which every command opens: the answer says how it
//! stands and who is signed in (`"usage"`) and carries the command's own events
//! (`"events"`), and `hydra_plugin.py` holds those together with what the
//! player did in the panel, each marked with that user. The `usage` command
//! sends them. It reads the switch again first, so nothing leaves while the
//! launcher holds the database, or before Hydra ever ran.
//!
//! A command that reads the switch as off deletes the folder: a `usage` run on
//! its way sends nothing after that (the two share a lock), and
//! `hydra_plugin.py` ends it.
//!
//! No event names a game, a title the player typed, a file or a folder.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use hydra_analytics::once::{self, Delivered};
use hydra_analytics::{ErrorCode, Event, Options, PcSpecs, Shop, Version, one_of};
use hydra_cloud_save::automatic::{self, Mode};
use hydra_core::api::HydraApi;
use hydra_core::{config, logger, test_mode, usage_switch};
use hydra_db::{Db, keys};
use serde_json::{Value, json};

use crate::library::{self, Obj};
use crate::state::State;
use crate::{Fail, Res, app, fail};

/// A send is never urgent: it doesn't wait long for the database.
const SEND_ATTEMPTS: u32 = 8;
/// The entries `hydra_plugin.py` hands over are far smaller.
const MAX_INPUT: u64 = 1024 * 1024;
const BYTES_PER_KILOBYTE: u64 = 1024;

/// The commands, as the names of `command_failed`.
const COMMANDS: &[&str] = &[
    "status",
    "account",
    "checkout",
    "sync_library",
    "recents",
    "game",
    "session_start",
    "session_tick",
    "session_end",
    "cloud_status",
    "cloud_sync",
    "cloud_resolve",
    "cloud_automatic",
    "shortcut",
    "add_custom",
    "add_catalogue",
    "bind",
    "rename",
    "browse",
    "igdb_titles",
    "catalogue_match",
    "session_files",
    "save_locations",
    "save_add",
    "save_remove",
    "save_change",
    "sweep",
];

/// The failures named in this crate. The cloud saves' own codes, and what a
/// message says of the network, come from `ErrorCode::of_text`.
const FAILURES: &[&str] = &[
    "add_failed",
    "bad_request",
    "checkout_failed",
    "database",
    "duplicate",
    "igdb_unavailable",
    "library_sync_failed",
    "no_session",
    "no_subscription",
    "not_in_library",
    "not_installed",
    "offline",
    "signed_out",
    "unavailable",
];

/// The states of a save (`cloud.rs`) and the reasons it has none.
const CLOUD_STATES: &[&str] = &[
    "synced",
    "partial",
    "local_ahead",
    "remote_ahead",
    "conflict",
    "untracked",
    "no_subscription",
    "not_installed",
    "offline",
];
const ACTIONS: &[&str] = &["none", "upload", "restore", "merge", "conflict"];

/// `HYDRA_ANALYTICS_DEBUG=1`: events are printed instead of sent.
fn debug() -> bool {
    std::env::var("HYDRA_ANALYTICS_DEBUG").is_ok_and(|v| v == "1")
}

/// The plugin's version, which `hydra_plugin.py` knows from Decky.
fn plugin_version() -> &'static str {
    static VERSION: OnceLock<String> = OnceLock::new();
    VERSION.get_or_init(|| std::env::var("HYDRA_DECKY_VERSION").unwrap_or_default())
}

fn folder(state_dir: &Path) -> PathBuf {
    state_dir.join("analytics")
}

fn options(state_dir: &Path, prefs: &Value) -> Options {
    let language = prefs.get("language").and_then(Value::as_str);
    Options {
        app: hydra_analytics::App::Decky,
        dir: folder(state_dir),
        enabled: true,
        debug: debug(),
        host: config::runtime_or("HYDRA_POSTHOG_HOST", hydra_analytics::HOST),
        token: config::runtime_or(
            "HYDRA_POSTHOG_TOKEN",
            env!("HYDRA_BUILD_HYDRA_POSTHOG_TOKEN"),
        ),
        settings_url: config::runtime_or(
            "HYDRA_ANALYTICS_CONFIG_URL",
            env!("HYDRA_BUILD_HYDRA_ANALYTICS_CONFIG_URL"),
        ),
        app_version: plugin_version(),
        locale: language.unwrap_or("en").to_string(),
        software_rendering: || false,
        pc: pc_specs,
        window: || None,
        http_client: hydra_store::http_client,
        usage_changed: || {},
    }
}

/// The builds that send: the launcher's rule.
fn build_sends(options: &Options) -> bool {
    let off = test_mode::account_writes_blocked()
        || cfg!(debug_assertions)
        || config::is_staging()
        || options.token.is_empty()
        || options.settings_url.is_empty();
    options.debug || !off
}

/// The options to collect or send with, or `None` when nothing may be.
fn allowed(db: &Db, state_dir: &Path) -> Option<Options> {
    let prefs: Value = db.get(keys::USER_PREFERENCES).unwrap_or(Value::Null);
    let options = options(state_dir, &prefs);
    (usage_switch::starts_on(db, &prefs) && build_sends(&options)).then_some(options)
}

/// The signed-in user, as the launcher stored it.
fn signed_in(db: &Db, api: &HydraApi) -> Option<Value> {
    api.is_logged_in().then(|| db.get(keys::USER)).flatten()
}

fn id_of(user: Option<&Value>) -> Option<&str> {
    once::owner(user?.get("id")?.as_str())
}

/// Switched off: nothing stays, of the sessions that run either. The caller
/// has the database, so no other command uses the state file.
fn forget(state_dir: &Path) {
    once::forget(folder(state_dir));
    let mut state = State::load(state_dir);
    if state.forget_facts() {
        state.save();
    }
}

// ---- every command --------------------------------------------------------

/// What the database says, once it was read.
struct Sharing {
    /// Events are wanted.
    on: bool,
    /// Whose they are.
    user: Option<String>,
}

static SHARING: OnceLock<Sharing> = OnceLock::new();

/// This command's events go somewhere: what only they need may be stored.
pub fn wanted() -> bool {
    SHARING.get().is_some_and(|sharing| sharing.on)
}

/// Whose this command's events are.
pub fn user() -> Option<&'static str> {
    SHARING.get()?.user.as_deref()
}

/// From now on this command's events are kept for its answer.
pub fn collect(db: &Db, api: &HydraApi, state_dir: &Path) {
    let options = allowed(db, state_dir);
    let user = options.as_ref().and_then(|_| signed_in(db, api));
    let _ = SHARING.set(Sharing {
        on: options.is_some(),
        user: id_of(user.as_ref()).map(str::to_string),
    });
    let Some(options) = options else {
        forget(state_dir);
        return;
    };
    once::collect(options);
    hydra_analytics::set_known_codes(hydra_cloud_save::ERROR_CODES.iter().copied());
    logger::set_hooks(logger::Hooks {
        error: hydra_analytics::error_at,
        panic: hydra_analytics::panic_at,
        exception: hydra_analytics::crashed_with_exception,
        signal: hydra_analytics::crashed_with_signal,
    });
}

/// The command failed.
pub fn failed(command: &str, fail: &Fail) {
    hydra_analytics::track(Event::CommandFailed {
        command: one_of(&command.replace('-', "_"), COMMANDS),
        error: code_of(&fail.code),
    });
}

pub fn code_of(code: &str) -> ErrorCode {
    ErrorCode::of_text(code).unwrap_or_else(|| ErrorCode::named(one_of(code, FAILURES)))
}

/// Puts the switch, the user and the events in the command's answer, for
/// `hydra_plugin.py`: the panel never gets them.
pub fn attach(answer: &mut Value) {
    let Some(sharing) = SHARING.get() else {
        return;
    };
    answer["usage"] = json!({ "on": sharing.on, "user": sharing.user });
    let events = once::collected();
    if !events.is_empty() {
        answer["events"] = Value::Array(events);
    }
}

pub fn shop_of(game: &crate::game_ref::GameRef) -> Shop {
    Shop::from(game.shop.as_str())
}

/// The state of a save, or the reason it has none, from a command's `cloud`.
pub fn cloud_state(cloud: &Value) -> &'static str {
    let text = |name: &str| cloud.get(name).and_then(Value::as_str);
    cloud_word(text("state").or_else(|| text("reason")))
}

pub fn cloud_word(state: Option<&str>) -> &'static str {
    match state {
        Some(state) => one_of(&state.replace('-', "_"), CLOUD_STATES),
        None => "unknown",
    }
}

pub fn cloud_action(cloud: &Value) -> &'static str {
    let action = cloud.get("action").and_then(Value::as_str);
    one_of(action.unwrap_or("none"), ACTIONS)
}

// ---- the `usage` command --------------------------------------------------

fn entries() -> Res<Vec<Value>> {
    let mut text = String::new();
    if let Err(error) = std::io::stdin().take(MAX_INPUT).read_to_string(&mut text) {
        return fail("bad_request", format!("stdin: {error}"));
    }
    match serde_json::from_str(&text) {
        Ok(entries) => Ok(entries),
        Err(error) => fail("bad_request", format!("the events: {error}")),
    }
}

/// Sends the entries `hydra_plugin.py` gives on stdin, if the switch is on.
///
/// `{ "on": bool, "again": seconds | null }`: `again` asks for another run by
/// then, even without anything new. The answer is printed twice, first when the
/// entries are in the folder: `hydra_plugin.py` reads the last line there is,
/// so it doesn't hand them over again when this run is killed while it sends.
pub fn send(state_dir: &Path) -> Res<Value> {
    logger::init(&state_dir.join("logs"));
    hydra_store::init_tls();
    let entries = entries()?;
    let (db, _) = app::open_database(SEND_ATTEMPTS)?;
    let off = json!({ "on": false, "again": null });
    let Some(options) = allowed(&db, state_dir) else {
        forget(state_dir);
        return Ok(off);
    };
    let api = HydraApi::new(db.clone(), hydra_store::http_client());
    let user = signed_in(&db, &api);
    let daily = active(&db, state_dir, api.is_logged_in(), user.as_ref());
    let sent = |again: Option<u64>| json!({ "on": true, "again": again });
    let id = id_of(user.as_ref());
    let delivered = once::deliver(options, id, entries, daily, move |again| {
        // the next command needs it, and the network can be slow
        drop((db, api));
        let answer = json!({ "ok": true, "data": sent(Some(again)) });
        // no one may listen any more
        let _ = writeln!(std::io::stdout(), "{answer}");
    });
    match delivered {
        Delivered::Again(again) => Ok(sent(again)),
        Delivered::SwitchedOff => Ok(off),
        Delivered::NotStored => fail("not_stored", "the usage data can't be written"),
    }
}

/// Keeps the entries for the next [`send`]: the plugin unloads. The switch is
/// read again here too. While the launcher holds the database it can't be, and
/// the entries go: it may be off by now.
pub fn keep(state_dir: &Path) -> Res<Value> {
    logger::init(&state_dir.join("logs"));
    hydra_store::init_tls();
    let entries = entries()?;
    let (db, _) = app::open_database(SEND_ATTEMPTS)?;
    if allowed(&db, state_dir).is_some() {
        let api = HydraApi::new(db.clone(), hydra_store::http_client());
        let user = signed_in(&db, &api);
        once::keep(folder(state_dir), id_of(user.as_ref()), entries);
    } else {
        forget(state_dir);
    }
    Ok(json!({}))
}

fn active(db: &Db, state_dir: &Path, signed_in: bool, user: Option<&Value>) -> Event {
    let has_cloud = user
        .and_then(|user| user.pointer("/subscription/expiresAt"))
        .and_then(Value::as_str)
        .and_then(hydra_core::library::parse_iso_millis)
        .is_some_and(|expires| expires > chrono::Utc::now().timestamp_millis());
    let records: Vec<(String, Obj)> = db.entries(keys::GAMES).unwrap_or_default();
    let (mut steam_games, mut custom_games, mut manual_games) = (0, 0, 0);
    for (_, record) in &records {
        let Some(game) = library::game_ref(record).filter(|_| !library::is_deleted(record)) else {
            continue;
        };
        if game.is_steam() {
            steam_games += 1;
        } else {
            custom_games += 1;
        }
        if has_cloud && automatic::read_mode(db, &game.object_id, &game.shop) != Mode::V2 {
            manual_games += 1;
        }
    }
    let loader = std::env::var("HYDRA_DECKY_LOADER_VERSION").unwrap_or_default();
    Event::PluginActive {
        signed_in,
        has_cloud,
        steam_games,
        custom_games,
        manual_games,
        saved_games: State::load(state_dir).saved_games(),
        loader: Version::from(loader.trim_start_matches('v')),
    }
}

// ---- the device -----------------------------------------------------------

/// A `NAME=value` line of a system file.
fn value_of(text: &str, name: &str, separator: char) -> Option<String> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once(separator)?;
        (key.trim() == name).then(|| value.trim().trim_matches('"').to_string())
    })
}

fn pc_specs() -> PcSpecs {
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    let release = read("/etc/os-release");
    let os_version = value_of(&release, "NAME", '=').map(|name| {
        let version = value_of(&release, "VERSION_ID", '=').unwrap_or_default();
        format!("{name} {version}")
    });
    let kilobytes = value_of(&read("/proc/meminfo"), "MemTotal", ':')
        .and_then(|total| total.split_whitespace().next()?.parse::<u64>().ok());
    let product = |name: &str| read(&format!("/sys/devices/virtual/dmi/id/{name}"));
    PcSpecs {
        os_version,
        cpu: value_of(&read("/proc/cpuinfo"), "model name", ':'),
        device: Some(format!(
            "{} {}",
            product("sys_vendor"),
            product("product_name")
        )),
        memory_bytes: kilobytes.unwrap_or(0) * BYTES_PER_KILOBYTE,
    }
}
