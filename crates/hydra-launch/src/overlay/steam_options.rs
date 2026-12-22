use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, mpsc};
use std::time::Duration;

use hydra_core::steam_launch_options as options;
use hydra_core::steam_link::SteamPaths;
use hydra_core::steam_shortcuts;
use hydra_db::{Db, keys};
use serde_json::{Map, Value};

const PREFIX: &str = "LD_PRELOAD=\"$LD_PRELOAD:\"'";
const LIBRARY: &str = "/hydra-neo/overlay/hydra_overlay_gl/$PLATFORM/libhydra_overlay_gl.so";
const ADDED_COMMAND: &str = "HYDRA_ADDED_COMMAND=1 ";
const COMMAND: &str = "%command%";
const RETRY: Duration = Duration::from_secs(1);

static APPLIED: Mutex<Option<BTreeMap<String, Value>>> = Mutex::new(None);
static WORKER: OnceLock<mpsc::Sender<Wake>> = OnceLock::new();

#[derive(Clone, Copy, PartialEq, Eq)]
enum Wake {
    Check,
    LibraryChanged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Settled,
    WaitingForSteam,
}

struct Ours<'a> {
    own: &'a str,
}

fn ours(current: &str) -> Option<Ours<'_>> {
    let (added_command, line) = match current.strip_prefix(ADDED_COMMAND) {
        Some(line) => (true, line),
        None => (false, current),
    };
    let (path, rest) = line.strip_prefix(PREFIX)?.split_once("' ")?;
    let own = if added_command {
        let own = rest.strip_prefix(COMMAND)?;
        own.strip_prefix(' ').unwrap_or(own)
    } else {
        rest
    };
    path.ends_with(LIBRARY).then_some(Ours { own })
}

fn with_overlay(library: &Path, current: &str) -> Option<String> {
    let own = ours(current).map_or(current, |line| line.own);
    if own.contains("LD_PRELOAD") {
        return None;
    }
    let library = library.display();
    Some(if own.contains(COMMAND) {
        format!("{PREFIX}{library}' {own}")
    } else if own.is_empty() {
        format!("{ADDED_COMMAND}{PREFIX}{library}' {COMMAND}")
    } else {
        format!("{ADDED_COMMAND}{PREFIX}{library}' {COMMAND} {own}")
    })
}

fn opted_in(db: &Db) -> BTreeMap<String, Map<String, Value>> {
    let games: Vec<(String, Map<String, Value>)> = db.entries(keys::GAMES).unwrap_or_default();
    games
        .into_iter()
        .filter(|(key, game)| {
            key.starts_with("steam:")
                && game.get("isDeleted").and_then(Value::as_bool) != Some(true)
                && super::enabled_for(Some(game))
                && game
                    .get("executablePath")
                    .and_then(Value::as_str)
                    .is_some_and(|executable| {
                        super::in_steam_library(executable)
                            && !crate::is_windows_executable(executable)
                    })
        })
        .collect()
}

fn executables(db: &Db) -> BTreeMap<String, Value> {
    opted_in(db)
        .into_iter()
        .filter_map(|(key, mut game)| Some((key, game.remove("executablePath")?)))
        .collect()
}

fn wanted_games(db: &Db, paths: &SteamPaths) -> BTreeSet<String> {
    opted_in(db)
        .into_iter()
        .filter_map(|(key, game)| {
            let app_id = key.strip_prefix("steam:")?;
            let executable = game.get("executablePath").and_then(Value::as_str)?;
            let steam = crate::steam_protocol::resolve(app_id, executable, None, &paths.libraries)?;
            let roots = super::detection_roots(
                executable,
                Some(&game),
                None,
                Some(&steam.install_directory),
            );
            super::wanted(&key, executable, Some(&game), &roots).then(|| app_id.to_string())
        })
        .collect()
}

fn sandboxed(steam: &Path) -> bool {
    steam.components().any(|part| {
        part.as_os_str() == OsStr::new("com.valvesoftware.Steam")
            || part.as_os_str() == OsStr::new("snap")
    })
}

fn steam_is_running() -> bool {
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return true;
    };
    processes.flatten().any(|process| {
        std::fs::read_to_string(process.path().join("comm"))
            .is_ok_and(|name| matches!(name.trim(), "steam" | "steam.sh"))
    })
}

fn edited(
    source: &str,
    wanted: &BTreeSet<String>,
    library: Option<&Path>,
    only_user: bool,
) -> Result<String, String> {
    let current = options::list(source)?;
    let mut text = source.to_string();
    for (app_id, value) in &current {
        if !wanted.contains(app_id)
            && let Some(Ours { own }) = ours(value)
            && let Some(next) = options::replace(&text, app_id, own, false)?
        {
            text = next;
        }
    }
    let Some(library) = library else {
        return Ok(text);
    };
    for app_id in wanted {
        let value = current
            .iter()
            .find(|(id, _)| id == app_id)
            .map_or("", |(_, value)| value.as_str());
        let Some(value) = with_overlay(library, value) else {
            log::info!(
                "Overlay not added to Steam for steam:{app_id}: its launch options already set LD_PRELOAD"
            );
            continue;
        };
        if let Some(next) = options::replace(&text, app_id, &value, only_user)? {
            text = next;
        }
    }
    Ok(text)
}

fn save(path: &Path, text: &str) -> std::io::Result<()> {
    let path = path.canonicalize()?;
    let partial = path.with_extension("vdf.hydra");
    let written = std::fs::write(&partial, text)
        .and_then(|()| std::fs::set_permissions(&partial, std::fs::metadata(&path)?.permissions()))
        .and_then(|()| std::fs::rename(&partial, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written
}

fn pending_edits(
    steam: &Path,
    wanted: &BTreeSet<String>,
    library: Option<&Path>,
) -> Vec<(PathBuf, String)> {
    let users = steam_shortcuts::user_ids(steam);
    users
        .iter()
        .filter_map(|user| {
            let path = options::config_path(steam, user);
            let source = std::fs::read_to_string(&path).ok()?;
            match edited(&source, wanted, library, users.len() == 1) {
                Ok(text) => (text != source).then_some((path, text)),
                Err(error) => {
                    log::warn!(
                        "Steam's launch options were left alone, {}: {error}",
                        path.display()
                    );
                    None
                }
            }
        })
        .collect()
}

fn settle(steam: &Path, wanted: &BTreeSet<String>, library: Option<&Path>) -> Outcome {
    let running = steam_is_running();
    let edits = pending_edits(steam, wanted, library);
    if edits.is_empty() {
        return Outcome::Settled;
    }
    if running || steam_is_running() {
        return Outcome::WaitingForSteam;
    }
    for (path, text) in edits {
        match save(&path, &text) {
            Ok(()) => log::info!(
                "Steam's launch options updated for the overlay: {}",
                path.display()
            ),
            Err(error) => log::warn!(
                "Steam's launch options were not saved, {}: {error}",
                path.display()
            ),
        }
    }
    Outcome::Settled
}

fn plan(db: &Db) -> Option<(PathBuf, BTreeSet<String>, Option<PathBuf>)> {
    let paths = SteamPaths::detect();
    let steam = paths.steam.clone()?;
    if sandboxed(&steam) || !steam.join("userdata").is_dir() {
        return None;
    }
    let wanted = wanted_games(db, &paths);
    let library = if wanted.is_empty() {
        None
    } else {
        hydra_overlay_host::gl_preload_for_steam()
            .inspect_err(|error| log::warn!("The Steam overlay library is not ready: {error}"))
            .ok()
    };
    Some((steam, wanted, library))
}

fn apply(db: &Db) -> Outcome {
    let mut applied = APPLIED.lock().unwrap_or_else(PoisonError::into_inner);
    *applied = Some(executables(db));
    plan(db).map_or(Outcome::Settled, |(steam, wanted, library)| {
        settle(&steam, &wanted, library.as_deref())
    })
}

fn changed(db: &Db) -> bool {
    let applied = APPLIED.lock().unwrap_or_else(PoisonError::into_inner);
    applied.as_ref() != Some(&executables(db))
}

pub fn sync(db: &Db) -> Outcome {
    if hydra_core::test_mode::block("Steam launch options (hydra-launch)") {
        return Outcome::Settled;
    }
    let outcome = apply(db);
    if outcome == Outcome::WaitingForSteam {
        wake(Wake::Check);
    }
    outcome
}

fn wake(reason: Wake) {
    if let Some(worker) = WORKER.get() {
        let _ = worker.send(reason);
    }
}

pub fn library_changed() {
    wake(Wake::LibraryChanged);
}

pub fn start(db: Arc<Db>) {
    if hydra_core::test_mode::block("Steam launch options (hydra-launch)") {
        return;
    }
    let (sender, receiver) = mpsc::channel();
    if WORKER.set(sender.clone()).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("overlay-steam-options".into())
        .spawn(move || {
            while let Ok(first) = receiver.recv() {
                let check = receiver
                    .try_iter()
                    .fold(first == Wake::Check, |check, next| {
                        check || next == Wake::Check
                    });
                if !check && !changed(&db) {
                    continue;
                }
                while apply(&db) == Outcome::WaitingForSteam {
                    while steam_is_running() {
                        std::thread::sleep(RETRY);
                    }
                }
            }
        });
    match spawned {
        Ok(_) => {
            let _ = sender.send(Wake::Check);
        }
        Err(error) => log::warn!("The Steam launch options worker did not start: {error}"),
    }
}
