use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Duration;

use hydra_core::steam_launch_options as options;
use hydra_core::steam_link::SteamPaths;
use hydra_core::steam_shortcuts;
use hydra_db::{Db, keys};
use serde_json::{Map, Value};

const PREFIX: &str = "LD_PRELOAD=\"$LD_PRELOAD:\"'";
const LIBRARY: &str = "/hydra-neo/overlay/hydra_overlay_gl/$PLATFORM/libhydra_overlay_gl.so' ";
const COMMAND: &str = "%command%";
const RETRY: Duration = Duration::from_secs(1);

static RUNNING: Mutex<()> = Mutex::new(());
static WORKER: OnceLock<mpsc::Sender<()>> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Settled,
    WaitingForSteam,
}

fn without_overlay(current: &str) -> Option<&str> {
    let (path, rest) = current.strip_prefix(PREFIX)?.split_once("' ")?;
    LIBRARY
        .strip_suffix("' ")
        .is_some_and(|library| path.ends_with(library))
        .then(|| rest.trim())
}

fn with_overlay(library: &Path, current: &str) -> Option<String> {
    let own = without_overlay(current).unwrap_or(current).trim();
    if own.contains("LD_PRELOAD") {
        return None;
    }
    let command = if own.contains(COMMAND) {
        own.to_string()
    } else {
        format!("{COMMAND} {own}").trim().to_string()
    };
    Some(format!("{PREFIX}{}' {command}", library.display()))
}

fn restored(current: &str) -> Option<&str> {
    let own = without_overlay(current)?;
    Some(if own == COMMAND { "" } else { own })
}

fn wanted_games(db: &Db, paths: &SteamPaths) -> BTreeSet<String> {
    let games: Vec<(String, Map<String, Value>)> = db.entries(keys::GAMES).unwrap_or_default();
    games
        .into_iter()
        .filter_map(|(key, game)| {
            let app_id = key.strip_prefix("steam:")?;
            if game.get("isDeleted").and_then(Value::as_bool) == Some(true) {
                return None;
            }
            let executable = game.get("executablePath").and_then(Value::as_str)?;
            if crate::is_windows_executable(executable) || !super::enabled_for(Some(&game)) {
                return None;
            }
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
            && let Some(own) = restored(value)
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
    let _running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    plan(db).map_or(Outcome::Settled, |(steam, wanted, library)| {
        settle(&steam, &wanted, library.as_deref())
    })
}

pub fn sync(db: &Db) -> Outcome {
    if hydra_core::test_mode::block("Steam launch options (hydra-launch)") {
        return Outcome::Settled;
    }
    let outcome = apply(db);
    if outcome == Outcome::WaitingForSteam
        && let Some(worker) = WORKER.get()
    {
        let _ = worker.send(());
    }
    outcome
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
            while receiver.recv().is_ok() {
                while receiver.try_recv().is_ok() {}
                while apply(&db) == Outcome::WaitingForSteam {
                    while steam_is_running() {
                        std::thread::sleep(RETRY);
                    }
                }
            }
        });
    match spawned {
        Ok(_) => {
            let _ = sender.send(());
        }
        Err(error) => log::warn!("The Steam launch options worker did not start: {error}"),
    }
}
