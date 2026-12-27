//! Playing games: the process watcher (hydra-launch) and the Play / Close
//! actions. Views observe the `Games` entity for the running set.

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use gpui::{App, AppContext, Entity, Global, SharedString};
use hydra_analytics::Shop;
use hydra_db::keys;
use hydra_launch::watcher::{Running, Watcher};
use serde_json::Value;

use crate::app::{self, tr};
use crate::components::toast;
use crate::{shell, ui_thread};

static WATCHER: OnceLock<Arc<Watcher>> = OnceLock::new();

/// The running games, as the process watcher reports them.
#[derive(Default)]
pub struct Games {
    /// "shop:objectId" of the running games
    pub running: HashSet<String>,
    /// The last running library game, and its session (ms)
    pub shown: Option<String>,
    pub session_ms: u64,
}

struct GamesGlobal(Entity<Games>);

impl Global for GamesGlobal {}

pub fn entity(cx: &App) -> Option<Entity<Games>> {
    cx.try_global::<GamesGlobal>().map(|g| g.0.clone())
}

pub fn is_running(id: &str, cx: &App) -> bool {
    entity(cx).is_some_and(|e| e.read(cx).running.contains(id))
}

/// A running session that wasn't counting Hydra playtime starts now. False
/// when the game isn't running.
pub fn enable_hydra_playtime_for_running_session(id: &str) -> bool {
    WATCHER.get().is_some_and(|w| w.enable_hydra_playtime(id))
}

/// After the playtime was changed or reset: the running session counts only
/// the time from now on. From any thread.
pub fn reset_hydra_playtime_ticks(id: &str) {
    if let Some(watcher) = WATCHER.get() {
        watcher.reset_hydra_playtime_ticks(id);
    }
}

/// Whether the game is running, from any thread (the watcher's sessions).
pub fn is_running_now(id: &str) -> bool {
    WATCHER.get().is_some_and(|w| w.is_running(id))
}

/// The running games' keys, from any thread.
pub fn running_keys() -> Vec<String> {
    WATCHER
        .get()
        .map(|w| w.running().into_iter().map(|r| r.id).collect())
        .unwrap_or_default()
}

/// The running games' keys and session lengths (ms), from any thread
/// (Big Picture's running games store).
pub fn running_sessions() -> Vec<(String, u64)> {
    WATCHER
        .get()
        .map(|w| {
            w.running()
                .into_iter()
                .map(|r| (r.id, r.session_millis))
                .collect()
        })
        .unwrap_or_default()
}

/// Start the process watcher.
pub fn init(cx: &mut App) {
    let entity = cx.new(|_| Games::default());
    cx.set_global(GamesGlobal(entity));
    // a test run never starts the process watcher: a game the user plays
    // meanwhile would write lastTimePlayed / playtime (into the data copy
    // and, through track_playtime_in, the account)
    if hydra_core::test_mode::block("process watcher") {
        // HYDRA_DEV_STAND_IN_EMULATOR: the stand-in's emulator session is
        // the one running game a test run reports (no process is scanned),
        // so the game page's Close and the sidebar's playing row show as in
        // a normal run
        if std::env::var_os("HYDRA_DEV_STAND_IN_EMULATOR").is_some() {
            let watcher = Watcher::new(
                app::core().db.clone(),
                None,
                Box::new(|running: Vec<Running>| {
                    ui_thread::invoke(move |cx| on_running(running, cx));
                }),
            );
            let _ = std::thread::Builder::new()
                .name("stand-in-sessions".into())
                .spawn(move || {
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(1));
                        watcher.notify();
                    }
                });
        }
        return;
    }
    let core = app::core();
    let watcher = Watcher::new(
        core.db.clone(),
        Some(core.api.clone()),
        Box::new(|running: Vec<Running>| {
            ui_thread::invoke(move |cx| on_running(running, cx));
        }),
    );
    watcher.spawn();

    let _ = WATCHER.set(watcher);
    // Linux: umu-launcher's update check at startup, not only before a
    // launch (skipped in test runs: it downloads umu-launcher)
    if cfg!(target_os = "linux") {
        if hydra_core::library_sync::dry_run() {
            log::info!("umu-launcher update check skipped (HYDRA_LIBRARY_SYNC_DRY_RUN)");
        } else {
            hydra_launch::umu_updater::check_for_updates();
        }
    }
    // HYDRA_DEV_RUNNING_GAME=<shop:objectId>: the sidebar profile shows that
    // library game as playing (a classic's disc); nothing is launched
    if let Ok(id) = std::env::var("HYDRA_DEV_RUNNING_GAME") {
        ui_thread::invoke(move |cx| {
            let running = [Running {
                id,
                session_millis: 0,
                recompilation_slug: None,
            }];
            if let Some((_, title, icon, disc)) = shown_game(&running) {
                app::session(cx).update(cx, |s, cx| {
                    s.running_game = Some((title, icon));
                    s.running_disc = disc;
                    cx.notify();
                });
            }
        });
    }
}

fn on_running(running: Vec<Running>, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    let session = running.last().map(|r| r.session_millis).unwrap_or(0);
    let shown = shown_game(&running);
    let ids: HashSet<String> = running.into_iter().map(|r| r.id).collect();
    // screenshot capture follows the running games
    crate::screenshots::on_running_games(&ids);
    let (changed, started, shown_changed) = entity.update(cx, |g, cx| {
        g.session_ms = session;
        let shown_changed = g.shown != shown.as_ref().map(|(id, ..)| id.clone());
        g.shown = shown.as_ref().map(|(id, ..)| id.clone());
        let started: Vec<String> = ids.difference(&g.running).cloned().collect();
        let changed = g.running != ids;
        if changed {
            g.running = ids;
        }
        if changed || shown_changed {
            cx.notify();
        }
        (changed, started, shown_changed)
    });
    if changed {
        // the game page's cloud saves (a running game blocks manual syncs)
        crate::cloud_save::page::on_games_running();
    }
    if shown_changed {
        // the sidebar's "playing" row
        let running_disc = shown.as_ref().and_then(|(.., disc)| disc.clone());
        let running_game = shown.map(|(_, title, icon, _)| (title, icon));
        app::session(cx).update(cx, |s, cx| {
            s.running_game = running_game;
            s.running_disc = running_disc;
            cx.notify();
        });
    }
    // hideToTrayOnGameStart hides the main window when the process watcher
    // finds a game; emulator and recompilation sessions don't hide it
    let watcher_session = started
        .iter()
        .any(|id| !hydra_launch::watcher::is_external_running(id));
    for id in started {
        // the achievement files of each game that just started are synced
        super::achievements::on_game_opened(&id);
        // the game launcher window closes (Linux: shows the game started)
        crate::game_launcher::on_game_opened(&id, cx);
    }
    if watcher_session
        && super::prefs::flag(&super::prefs::get(), "hideToTrayOnGameStart")
        && let Some(window) = shell::main_window(cx)
    {
        log::info!("[ProcessWatcher] A game started, hiding Hydra to the tray");
        crate::hydra_cloud::on_main_hidden(cx);
        let _ = window.update(cx, |_, window, _| window.set_visible(false));
        super::main_window::mark_in_tray();
    }
    if changed {
        super::downloads::touch(cx);
        shell::reload_library(cx);
    }
}

/// The last running library game, unless a concealed duplicate that is
/// also running shares its executable. The game under the sidebar profile's
/// name: its id, title and icon, and for a PlayStation / GameCube / Wii
/// classic the disc's art (`customIconUrl`, else `iconUrl`).
type Shown = (String, SharedString, SharedString, Option<SharedString>);

fn shown_game(running: &[Running]) -> Option<Shown> {
    let db = app::db();
    let ids: HashSet<&str> = running.iter().map(|r| r.id.as_str()).collect();
    let last = running.last()?;
    let game = db.get_in::<Value>(keys::GAMES, &last.id)?;
    let executable = game
        .get("executablePath")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_lowercase();
    let concealed_twin = running.iter().any(|r| {
        ids.contains(r.id.as_str())
            && db.get_in::<Value>(keys::GAMES, &r.id).is_some_and(|g| {
                g.get("isConcealed").and_then(Value::as_bool) == Some(true)
                    && g.get("executablePath")
                        .and_then(Value::as_str)
                        .is_some_and(|p| !p.is_empty() && p.to_lowercase() == executable)
            })
    });
    if concealed_twin {
        return None;
    }
    let text = |key: &str| -> SharedString {
        game.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
            .into()
    };
    let disc = (last.id.starts_with("launchbox:")
        && hydra_core::emulation::platform_to_system(game.get("platform").and_then(Value::as_str))
            .is_some())
    .then(|| {
        game.get("customIconUrl")
            .and_then(Value::as_str)
            .map(|url| SharedString::from(url.to_string()))
            .unwrap_or_else(|| text("iconUrl"))
    });
    Some((last.id.clone(), text("title"), text("iconUrl"), disc))
}

/// Between the preflight and the launch.
const LAUNCH_DELAY: std::time::Duration = std::time::Duration::from_millis(2_000);

/// Launch the game's executable with its launch options; the
/// cloud save gate may restore saves first or hold the launch.
pub fn play(shop: &str, object_id: &str, cx: &mut App) {
    play_with(shop, object_id, EpicLaunch::default(), cx);
}

pub use super::epic_launch::EpicLaunch;

/// `play` with Epic's launch options: a managed Epic install launches
/// through Legendary (`epic_launch`), never directly.
pub fn play_with(shop: &str, object_id: &str, epic: EpicLaunch, cx: &mut App) {
    play_member(shop, object_id, epic, None, cx);
}

/// What the game page does with a managed Epic launch that failed: it gets
/// Legendary's / the gate's error code (and toasts itself).
pub type EpicLaunchFailed = Box<dyn FnOnce(String, &mut App) + Send + 'static>;

/// play_with whose managed Epic failure goes to `on_epic_failure` instead of
/// the plain toast.
pub fn play_member(
    shop: &str,
    object_id: &str,
    epic: EpicLaunch,
    on_epic_failure: Option<EpicLaunchFailed>,
    cx: &mut App,
) {
    start(shop, object_id, epic, on_epic_failure, true, cx);
}

/// `play` for a game that is set to run with Steam on macOS, this once
/// without it.
fn play_without_steam(shop: &str, object_id: &str, cx: &mut App) {
    start(shop, object_id, EpicLaunch::default(), None, false, cx);
}

fn start(
    shop: &str,
    object_id: &str,
    epic: EpicLaunch,
    on_epic_failure: Option<EpicLaunchFailed>,
    with_steam: bool,
    cx: &mut App,
) {
    if shop == "launchbox" {
        super::classics::play(object_id, cx);
        return;
    }
    let key = keys::game(shop, object_id);
    let game: Option<Value> = app::db().get_in(keys::GAMES, &key);
    let executable = game
        .as_ref()
        .and_then(|game| game["executablePath"].as_str())
        .unwrap_or_default();
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let start = move |cx: &mut App| {
        start_checked(&shop, &object_id, epic, on_epic_failure, with_steam, cx);
    };
    super::mac_runs::check_anti_cheat(key, game.as_ref(), executable, start, cx);
}

fn start_checked(
    shop: &str,
    object_id: &str,
    epic: EpicLaunch,
    on_epic_failure: Option<EpicLaunchFailed>,
    with_steam: bool,
    cx: &mut App,
) {
    let db = app::db();
    let key = keys::game(shop, object_id);
    let game: Option<Value> = db.get_in(keys::GAMES, &key);
    // on macOS nothing starts a game through Epic, so it starts without
    let managed_epic = shop == "epic"
        && !cfg!(target_os = "macos")
        && game
            .as_ref()
            .and_then(|g| g.get("epicInstallation"))
            .is_some_and(|i| !i.is_null());
    // the game launcher window
    crate::game_launcher::open(shop, object_id, cx);
    if managed_epic {
        play_managed_epic(db, game, object_id, epic, on_epic_failure);
        return;
    }
    let executable = game
        .as_ref()
        .and_then(|g| g.get("executablePath"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let options = game
        .as_ref()
        .and_then(|g| g.get("launchOptions"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let (steam_shop, steam_app_id) = (shop == "steam", object_id.clone());
    let analytics_shop = Shop::from(shop.as_str());
    let retry_shop = shop.clone();
    ui_thread::spawn(
        "launch-game",
        move || {
            let launch = || {
                let launch_game = if with_steam {
                    hydra_launch::launch_game
                } else {
                    hydra_launch::launch_game_without_steam
                };
                let launched = launch_game(&db, &shop, &object_id, &executable, options.as_deref());
                let started = matches!(launched, Ok(hydra_launch::Launch::Started(_)));
                track_launch(analytics_shop, started);
                launched
            };
            // before the cloud save gate restores anything
            if let Some(reason) =
                hydra_launch::unsupported(&keys::game(&shop, &object_id), &executable)
            {
                track_launch(analytics_shop, false);
                return Some(Ok(hydra_launch::Launch::Unsupported(reason)));
            }
            if with_steam
                && let Some(problem) =
                    hydra_launch::steam_problem(&db, &keys::game(&shop, &object_id))
            {
                track_launch(analytics_shop, false);
                let reason = hydra_launch::Unsupported::Steam(problem);
                return Some(Ok(hydra_launch::Launch::Unsupported(reason)));
            }
            if std::path::Path::new(&executable).exists() {
                let mut outcome = None;
                super::cloud_saves::gate_launch(&shop, &object_id, &executable, || {
                    // common redistributables (Windows; the launch goes on either way)
                    super::common_redist::run_preflight(&db);
                    // the achievement metadata export, then LAUNCH_DELAY
                    // (the emulator's achievements.json gets a head start)
                    super::achievement_setup::prepare_for_launch(
                        &db,
                        &keys::game(&shop, &object_id),
                    );
                    super::achievement_export::run_for_launch(&db, &keys::game(&shop, &object_id));
                    std::thread::sleep(LAUNCH_DELAY);
                    outcome = Some(launch());
                });
                outcome
            } else {
                Some(launch())
            }
        },
        move |result, cx| match result {
            // held by the cloud save gate (it opened the game page if needed)
            None => crate::game_launcher::close(cx),
            Some(Ok(hydra_launch::Launch::ExecutableNotFound)) => {
                crate::game_launcher::close(cx);
                // a Steam game Steam moved or uninstalled: its executable is found again
                if steam_shop {
                    super::steam_install_watch::refresh_executable(&steam_app_id);
                }
                // every app window shows it: Big Picture's toast too
                toast::error_with(
                    tr("game_details.executable_not_found_title"),
                    tr("game_details.executable_not_found_description"),
                    toast::DEFAULT_MS,
                    cx,
                );
                crate::big_picture::executable_not_found(cx);
            }
            Some(Ok(hydra_launch::Launch::Unsupported(hydra_launch::Unsupported::Steam(
                problem,
            )))) => {
                crate::game_launcher::close(cx);
                log::warn!("{retry_shop}:{steam_app_id} can't start with Steam: {problem:?}");
                ui_thread::spawn(
                    "game-with-steam",
                    || hydra_launch::game_with_steam(&app::db()),
                    move |other, cx| {
                        let play = move |cx: &mut App| {
                            play_without_steam(&retry_shop, &steam_app_id, cx);
                        };
                        super::mac_steam::offer_to_play_without(
                            problem,
                            other.as_deref(),
                            play,
                            cx,
                        );
                    },
                );
            }
            Some(Ok(hydra_launch::Launch::Unsupported(reason))) => {
                crate::game_launcher::close(cx);
                show_unsupported(reason, cx);
            }
            Some(Ok(hydra_launch::Launch::Started(_))) => refresh_running(),
            Some(Err(error)) => {
                crate::game_launcher::close(cx);
                log::error!("Failed to start game: {error}");
            }
        },
    );
}

/// The title and description of why a Windows game can't run on this Mac.
/// Nothing after a cancelled download, which the user asked for.
pub fn unsupported_text(reason: hydra_launch::Unsupported) -> Option<(SharedString, SharedString)> {
    let (title, description) = match reason {
        hydra_launch::Unsupported::Needs32Bit => (
            "game_details.windows_32_bit_title",
            "game_details.windows_32_bit_description",
        ),
        hydra_launch::Unsupported::NotAProgram => (
            "game_details.not_windows_program_title",
            "game_details.not_windows_program_description",
        ),
        hydra_launch::Unsupported::NoRuntime => (
            "game_details.wine_not_installed_title",
            "game_details.wine_not_installed_description",
        ),
        hydra_launch::Unsupported::Download(problem) => {
            let description = super::mac_wine::problem_text(problem)?;
            return Some((
                super::mac_wine::text("mac_wine.error_title", &[]),
                description,
            ));
        }
        hydra_launch::Unsupported::Steam(problem) => {
            let description = super::mac_steam::problem_text(problem, None)?;
            return Some((tr("mac_steam.error_title"), description));
        }
    };
    Some((tr(title), super::mac_wine::text(description, &[])))
}

/// Long enough to read the two sentences.
const UNSUPPORTED_MS: u64 = 8000;

/// Tells why a Windows game can't run on this Mac, in every app window.
pub fn show_unsupported(reason: hydra_launch::Unsupported, cx: &mut App) {
    log::warn!("A Windows game can't run here: {reason:?}");
    let Some((title, description)) = unsupported_text(reason) else {
        return;
    };
    toast::error_with(title.clone(), description.clone(), UNSUPPORTED_MS, cx);
    crate::big_picture::launch_unsupported(title, description, cx);
}

/// Analytics' `game_launch` (a launch the cloud save gate holds isn't one).
pub fn track_launch(shop: Shop, started: bool) {
    hydra_analytics::track(hydra_analytics::Event::GameLaunch {
        shop,
        result: if started {
            hydra_analytics::LaunchResult::Started
        } else {
            hydra_analytics::LaunchResult::Failed
        },
    });
}

/// A managed Epic install: the launch through Legendary, then the error
/// toast.
fn play_managed_epic(
    db: std::sync::Arc<hydra_db::Db>,
    game: Option<Value>,
    object_id: &str,
    epic: EpicLaunch,
    on_failure: Option<EpicLaunchFailed>,
) {
    let text = |key: &str| {
        game.as_ref()
            .and_then(|g| g.get(key))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let (executable, options) = (
        text("executablePath").unwrap_or_default(),
        text("launchOptions"),
    );
    let object_id = object_id.to_string();
    ui_thread::spawn(
        "launch-epic-game",
        move || super::epic_launch::launch(&db, &object_id, &executable, options.as_deref(), epic),
        move |result, cx| match result {
            Ok(Some(_)) => {
                track_launch(Shop::Epic, true);
                refresh_running();
            }
            // Hydra's cloud save gate held it
            Ok(None) => crate::game_launcher::close(cx),
            Err(code) => {
                track_launch(Shop::Epic, false);
                crate::game_launcher::close(cx);
                // a conflict, an update, a sign-in or a busy prefix: the toast says what to do
                if matches!(
                    code.as_str(),
                    "save-conflict"
                        | "update-required"
                        | "hydra-auth-required"
                        | "session-expired"
                        | "different-account"
                        | "save-operation-active"
                        | "compatibility-prefix-busy"
                        | "game-running"
                ) {
                    log::warn!("[epic] managed launch failed: {code}");
                } else {
                    log::error!("[epic] managed launch failed: {code}");
                }
                match on_failure {
                    Some(on_failure) => on_failure(code, cx),
                    None => toast::error(tr(&super::epic_launch::launch_error_key(&code)), cx),
                }
            }
        },
    );
}

/// Close the game: an emulator session, then the processes running the
/// game's executables.
pub fn close(shop: &str, object_id: &str) {
    let db = app::db();
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    std::thread::spawn(move || {
        if hydra_emulators::session::close(&keys::game(&shop, &object_id)) {
            return;
        }
        if shop == "launchbox" && crate::pages::recompilation::close_running(&object_id) {
            return;
        }
        hydra_launch::close_game(&db, &shop, &object_id)
    });
}

/// Send the running games now instead of on the watcher's next tick.
pub fn refresh_running() {
    if let Some(watcher) = WATCHER.get().cloned() {
        std::thread::spawn(move || watcher.notify());
    }
}

/// At quit: every running session closes as if its game had exited.
pub fn close_all_for_quit(timeout: std::time::Duration) {
    if let Some(watcher) = WATCHER.get() {
        watcher.close_all_for_quit(timeout);
    }
}
