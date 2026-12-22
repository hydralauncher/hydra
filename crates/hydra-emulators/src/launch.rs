//! Opening a classics game: through the system's emulator (a Flatpak one
//! too) or RetroArch, or as an executable disc; emulators start detached.
//!
//! A game in the library gets its souvenir session first (the emulator
//! signed into RetroAchievements, the achievement log's launch arguments
//! before the emulator's own).
//!
//! The cloud save gate runs before the emulator starts: a conflict opens
//! the game page instead, and a guarded launch uploads when the session
//! ends (`session`). A subscriber's RetroArch launch first puts the ROM's
//! saves in place (`cloud_save_retroarch`); two different local batteries
//! open the game page's battery choice instead.
//!
//! A PS4 game is a folder dump booted from its `eboot.bin` through
//! shadPS4's launcher (`crate::shadps4::launch_arguments`); on Windows the
//! app's helper windows are created before it starts (`set_game_helpers`).

use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use hydra_core::api::HydraApi;
use hydra_core::library_actions;
use hydra_db::{Db, keys};
use hydra_launch::args::{LaunchCommand, resolve_launch_command};
use hydra_launch::overlay;
use serde_json::{Map, Value, json};

use crate::{bios, config, detect, known, paths, session, sku, souvenir_config};

/// The coded errors [`open_classics_game`] returns; the UI keys off
/// `code()`. `Ps4PkgJobRunning`: a PS4 PKG job writes the game's files;
/// `Ps4PkgNeedsExtraction(objectId)`: the disc is a game PKG from the ROM
/// folder, extracted before it plays (the UI asks, then
/// `ps4_pkg::actions::extract_game_pkg`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchError {
    EmulatorNotConfigured {
        system: String,
    },
    BiosNotConfigured {
        system: String,
    },
    RetroArchNotConfigured,
    CoreNotInstalled,
    PlatformUnknown,
    NoDisc,
    DiscMissing,
    PkgInstalling,
    PkgUnreadable,
    EmulatorAlreadyRunning,
    RecompilationNeedsSetup {
        object_id: String,
        slug: String,
    },
    /// The port's game misses the update it requires (rom_update_required).
    RecompilationNeedsUpdate {
        object_id: String,
        slug: String,
    },
    RecompilationAlreadyRunning,
    RecompilationNeedsPortUpdate {
        object_id: String,
        slug: String,
    },
    RecompilationFolderMissing {
        object_id: String,
        slug: String,
    },
    RecompilationProgramMissing {
        object_id: String,
        slug: String,
    },
    Ps4PkgJobRunning,
    Ps4PkgNeedsExtraction(String),
    Failed(String),
}

impl LaunchError {
    pub fn code(&self) -> &'static str {
        match self {
            LaunchError::EmulatorNotConfigured { .. } => "EMULATOR_NOT_CONFIGURED",
            LaunchError::BiosNotConfigured { .. } => "BIOS_NOT_CONFIGURED",
            LaunchError::RetroArchNotConfigured => "RETROARCH_NOT_CONFIGURED",
            LaunchError::CoreNotInstalled => "CORE_NOT_INSTALLED",
            LaunchError::PlatformUnknown => "PLATFORM_UNKNOWN",
            LaunchError::NoDisc => "NO_DISC",
            LaunchError::DiscMissing => "DISC_MISSING",
            LaunchError::PkgInstalling => "PKG_INSTALLING",
            LaunchError::PkgUnreadable => "PKG_UNREADABLE",
            LaunchError::EmulatorAlreadyRunning => "EMULATOR_ALREADY_RUNNING",
            LaunchError::RecompilationNeedsSetup { .. } => "RECOMPILATION_NEEDS_SETUP",
            LaunchError::RecompilationNeedsUpdate { .. } => "RECOMPILATION_NEEDS_UPDATE",
            LaunchError::RecompilationAlreadyRunning => "RECOMPILATION_ALREADY_RUNNING",
            LaunchError::RecompilationNeedsPortUpdate { .. } => "RECOMPILATION_NEEDS_PORT_UPDATE",
            LaunchError::RecompilationFolderMissing { .. } => "RECOMPILATION_FOLDER_MISSING",
            LaunchError::RecompilationProgramMissing { .. } => "RECOMPILATION_PROGRAM_MISSING",
            LaunchError::Ps4PkgJobRunning => "PS4_PKG_JOB_RUNNING",
            LaunchError::Ps4PkgNeedsExtraction(_) => "PS4_PKG_NEEDS_EXTRACTION",
            LaunchError::Failed(_) => "LAUNCH_FAILED",
        }
    }

    /// The `system` the error carries (the settings deep link).
    pub fn system(&self) -> Option<&str> {
        match self {
            LaunchError::EmulatorNotConfigured { system }
            | LaunchError::BiosNotConfigured { system } => Some(system),
            LaunchError::RetroArchNotConfigured | LaunchError::CoreNotInstalled => {
                Some("retroarch")
            }
            _ => None,
        }
    }
}

/// What [`open_classics_game`] did, when it didn't fail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Launched {
    /// The emulator (or RetroArch) started.
    Emulator,
    /// An executable disc went through the regular game launch.
    Executable(hydra_launch::Launch),
    /// A recompilation disc: the caller launches the port.
    Recompilation { slug: String },
    /// The cloud save gate stopped the launch: open the game page with this
    /// search parameter (`openCloudSaveConflict=1`,
    /// `openCloudSaveBatteryConflict=local|legacy`).
    CloudSaveBlocked { param: &'static str },
}

/// The pre-launch outcome's redirect, if any (conflicts and RetroArch's
/// battery save conflicts).
pub fn cloud_save_redirect(conflict: bool, error_code: Option<&str>) -> Option<&'static str> {
    if conflict {
        return Some("openCloudSaveConflict=1");
    }
    match error_code {
        Some("cloud_save_retroarch_battery_local_conflict") => {
            Some("openCloudSaveBatteryConflict=local")
        }
        Some("cloud_save_retroarch_legacy_battery_conflict") => {
            Some("openCloudSaveBatteryConflict=legacy")
        }
        _ => None,
    }
}

/// The app's helper windows around a launch (screenshots): shadPS4 commits
/// close to 9 GB within 100ms of starting, and on a small pagefile every
/// window created after that fails, so the app creates its helper windows
/// (the achievement notification window, the screenshot sound and capture)
/// first and keeps them for the session.
pub struct GameHelpers {
    /// Blocking (5s at most): the helpers are ready.
    pub hold: Box<dyn Fn() + Send + Sync>,
    /// The launch failed: let them go unless a game runs.
    pub release_if_idle: Box<dyn Fn() + Send + Sync>,
}

static GAME_HELPERS: OnceLock<GameHelpers> = OnceLock::new();

/// Plugs in the app's helper windows.
pub fn set_game_helpers(helpers: GameHelpers) {
    let _ = GAME_HELPERS.set(helpers);
}

fn cloud_save_game(object_id: &str) -> hydra_cloud_save::model::GameId {
    hydra_cloud_save::model::GameId::new("launchbox", object_id)
}

/// The pre-launch sync, then the launch guard the session's post-exit
/// upload needs. `Err` carries the redirect.
fn prepare_cloud_save_before_launch(object_id: &str) -> Result<(), &'static str> {
    use hydra_cloud_save::automatic::{self, LaunchGuard};
    use hydra_cloud_save::environment::PrefixIdentityMode;
    use hydra_cloud_save::model::{SyncAction, SyncTrigger};
    let Some(ctx) = hydra_cloud_save::ctx::try_ctx() else {
        return Ok(());
    };
    let game = cloud_save_game(object_id);
    if !automatic::can_run(&ctx, &game) {
        return Ok(());
    }
    let Ok(context) = hydra_cloud_save::context::game_context(&ctx, &game, None) else {
        return Ok(());
    };
    let outcome = automatic::run_detailed(
        &ctx,
        &game,
        SyncTrigger::PreLaunch,
        Some(context.clone()),
        None,
    );
    let conflict = outcome
        .result
        .as_ref()
        .is_some_and(|r| r.action == SyncAction::Conflict);
    if let Some(param) = cloud_save_redirect(conflict, outcome.error_code.as_deref()) {
        return Err(param);
    }
    if let Some(result) = outcome.result.as_ref() {
        automatic::set_launch_guard(
            &game,
            LaunchGuard {
                environment_id: context.environment_id.clone(),
                base_remote_hash: result.remote_hash.clone(),
                upload_allowed: automatic::can_create_upload_guard(
                    context.prefix_identity_mode != PrefixIdentityMode::Session,
                    &context.environment_id,
                    Some(result),
                ),
                created_at: hydra_cloud_save::util::now_iso(),
            },
        );
    }
    Ok(())
}

/// Before a subscriber's RetroArch launch: the ROM's saves in place, or the
/// battery conflict's redirect.
fn materialize_retroarch_saves(game: &Map<String, Value>, rom: &str) -> Result<(), &'static str> {
    let Some(ctx) = hydra_cloud_save::ctx::try_ctx() else {
        return Ok(());
    };
    let Some(saves) = crate::cloud_save_retroarch::provider() else {
        return Ok(());
    };
    if !ctx.can_access() {
        return Ok(());
    }
    let mut record = game.clone();
    record.insert("selectedDiscPath".into(), Value::String(rom.to_string()));
    match saves.materialize_local_saves(&Value::Object(record)) {
        Err(error) if error.message == "cloud_save_retroarch_battery_local_conflict" => {
            Err("openCloudSaveBatteryConflict=local")
        }
        Err(error) if error.message != "cloud_save_user_required" => {
            log::warn!(
                "RetroArch save materialization unavailable ({})",
                error.message
            );
            Ok(())
        }
        _ => Ok(()),
    }
}

/// The launch after the gate; a failed launch drops the guard.
fn gated(
    object_id: &str,
    launch: impl FnOnce() -> Result<(), LaunchError>,
) -> Result<Launched, LaunchError> {
    if let Err(param) = prepare_cloud_save_before_launch(object_id) {
        return Ok(Launched::CloudSaveBlocked { param });
    }
    match launch() {
        Ok(()) => Ok(Launched::Emulator),
        Err(error) => {
            hydra_cloud_save::automatic::clear_launch_guard(&cloud_save_game(object_id));
            Err(error)
        }
    }
}

fn str_of<'a>(game: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    game.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn discs(game: &Map<String, Value>) -> Vec<Map<String, Value>> {
    game.get("discs")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|d| d.as_object().cloned()).collect())
        .unwrap_or_default()
}

/// The requested path, the selected one, then the first.
fn chosen_disc(
    discs: &[Map<String, Value>],
    requested: Option<&str>,
    selected: Option<&str>,
) -> Option<Map<String, Value>> {
    let chosen = requested
        .or(selected)
        .or_else(|| discs.first().and_then(|d| str_of(d, "path")))?;
    discs
        .iter()
        .find(|d| str_of(d, "path") == Some(chosen))
        .cloned()
}

pub fn selected_special_disc(
    game: &Map<String, Value>,
    requested: Option<&str>,
) -> Option<Map<String, Value>> {
    chosen_disc(&discs(game), requested, str_of(game, "selectedDiscPath"))
}

/// A rescan keeps executable and recompilation discs.
pub fn merge_scanned_discs(scanned: Vec<Value>, existing: Option<&Value>) -> Vec<Value> {
    let scanned_paths: Vec<String> = scanned
        .iter()
        .filter_map(|d| d.get("path").and_then(Value::as_str).map(str::to_string))
        .collect();
    let kept: Vec<Value> = existing
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|d| {
                    let special = d.get("isExecutable").and_then(Value::as_bool) == Some(true)
                        || d.get("recompilationSlug")
                            .and_then(Value::as_str)
                            .is_some_and(|s| !s.is_empty());
                    let path = d.get("path").and_then(Value::as_str).unwrap_or_default();
                    special && !scanned_paths.iter().any(|p| p == path)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    scanned.into_iter().chain(kept).collect()
}

fn game_record(db: &Db, key: &str) -> Option<Map<String, Value>> {
    match db.get_in::<Value>(keys::GAMES, key) {
        Some(Value::Object(map)) => Some(map),
        _ => None,
    }
}

/// The emulator's arguments for a disc (shadPS4's need its launcher:
/// `crate::shadps4::launch_arguments`).
pub fn emulator_args(binary: &str, disc: &str) -> Vec<String> {
    let args: &[&str] = match binary {
        "duckstation" | "pcsx2" => &["-batch", "-fullscreen", "--"],
        "rpcs3" => &["--no-gui"],
        "ppsspp" => &["--pause-menu-exit", "--fullscreen"],
        "dolphin" => &["--batch", "--exec"],
        _ => &[],
    };
    args.iter()
        .map(|a| a.to_string())
        .chain([disc.to_string()])
        .collect()
}

fn on_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

/// gamemoderun / mangohud on Linux.
pub fn emulator_wrappers(db: &Db, game: Option<&Map<String, Value>>) -> Vec<String> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    let prefs: Option<Value> = db.get(keys::USER_PREFERENCES);
    let flag = |key: &str| {
        prefs
            .as_ref()
            .and_then(|p| p.get(key))
            .and_then(Value::as_bool)
            == Some(true)
            || game.and_then(|g| g.get(key)).and_then(Value::as_bool) == Some(true)
    };
    let mut wrappers = Vec::new();
    if flag("autoRunGamemode") && on_path("gamemoderun") {
        wrappers.push("gamemoderun".to_string());
    }
    if flag("autoRunMangohud") && on_path("mangohud") {
        wrappers.push("mangohud".to_string());
    }
    wrappers
}

fn flatpak_command() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.push("/usr/bin".into());
    dirs.push("/usr/local/bin".into());
    dirs.into_iter()
        .map(|d| d.join("flatpak"))
        .find(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned())
}

/// An exported flatpak wrapper runs through `flatpak run` with the game's
/// folder shared.
pub fn flatpak_launch(
    target: &str,
    args: &[String],
    accessible: &[&str],
    flatpak: Option<&str>,
    home: &str,
) -> Option<(String, Vec<String>)> {
    let flatpak = flatpak?;
    let exports = Path::new(target)
        .parent()?
        .to_string_lossy()
        .replace('\\', "/");
    let app_id = Path::new(target)
        .file_name()?
        .to_string_lossy()
        .into_owned();
    let valid_id = {
        let parts: Vec<&str> = app_id.split('.').collect();
        parts.len() >= 3
            && parts[0]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && parts.iter().all(|p| {
                !p.is_empty()
                    && p.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            })
    };
    if !exports.ends_with("/flatpak/exports/bin") || !valid_id {
        return None;
    }
    let mut shared: Vec<String> = Vec::new();
    for path in accessible {
        if !path.starts_with('/') {
            continue;
        }
        let dir = Path::new(path)
            .parent()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        if dir == "/" || dir.is_empty() || dir.contains(':') || shared.contains(&dir) {
            continue;
        }
        shared.push(dir);
    }
    if shared.is_empty() {
        return None;
    }
    let flag = if exports == "/var/lib/flatpak/exports/bin" {
        Some("--system")
    } else if exports == format!("{home}/.local/share/flatpak/exports/bin") {
        Some("--user")
    } else {
        None
    };
    let mut out = vec!["run".to_string()];
    out.extend(flag.map(str::to_string));
    out.extend(shared.iter().map(|d| format!("--filesystem={d}")));
    out.push(app_id);
    out.extend(args.iter().cloned());
    Some((flatpak.to_string(), out))
}

fn build_command(
    db: &Db,
    game: Option<&Map<String, Value>>,
    target: &str,
    args: Vec<String>,
    boot: &str,
) -> LaunchCommand {
    let home = paths::home().to_string_lossy().into_owned();
    let flatpak = flatpak_launch(target, &args, &[boot], flatpak_command().as_deref(), &home);
    let (command, args) = flatpak.unwrap_or_else(|| (target.to_string(), args));
    resolve_launch_command(&command, &args, None, &emulator_wrappers(db, game))
}

/// `HYDRA_DEV_STAND_IN_EMULATOR=<executable>`: a test run may start this
/// one executable, a stand-in (any program copied under an emulator's
/// name), so a scripted window can hold an emulator session;
/// every other launch stays blocked.
fn is_dev_stand_in(command: &LaunchCommand) -> bool {
    std::env::var_os("HYDRA_DEV_STAND_IN_EMULATOR")
        .is_some_and(|path| !path.is_empty() && Path::new(&path) == Path::new(&command.command))
}

fn begin_overlay(
    key: &str,
    target: &str,
    game: Option<&Map<String, Value>>,
) -> Option<overlay::Prepared> {
    if Path::new(target)
        .parent()
        .is_some_and(|folder| folder.ends_with("flatpak/exports/bin"))
    {
        log::info!("Overlay skipped for {key}: the emulator runs in a Flatpak sandbox");
        return None;
    }
    let core = crate::shadps4::find_core_path(target).map(PathBuf::from);
    overlay::begin_shared(key, target, game, None, core.as_slice(), None)
}

fn spawn_with_overlay(
    command: &LaunchCommand,
    cwd: &Path,
    overlay: Option<overlay::Prepared>,
) -> std::io::Result<Child> {
    let child = spawn_detached(command, cwd, overlay.as_ref())?;
    if let Some(overlay) = overlay {
        overlay.started(Some(child.id()));
    }
    Ok(child)
}

pub fn spawn_detached(
    command: &LaunchCommand,
    cwd: &Path,
    overlay: Option<&overlay::Prepared>,
) -> std::io::Result<Child> {
    let stand_in = is_dev_stand_in(command);
    if !stand_in && hydra_core::test_mode::block("emulator launch") {
        return Err(std::io::Error::other("Big Picture test run").into());
    }
    let mut cmd = if stand_in {
        std::process::Command::new(&command.command)
    } else {
        hydra_core::process::command(&command.command)
    };
    overlay::configure(&mut cmd, overlay, &command.env);
    cmd.args(&command.args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn()
}

fn parent_dir(path: &str) -> PathBuf {
    Path::new(path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// The running RPCS3 processes.
fn running_rpcs3() -> Vec<u32> {
    hydra_launch::processes::list()
        .into_iter()
        .filter(|p| p.name.to_lowercase().contains("rpcs3"))
        .map(|p| p.pid)
        .collect()
}

/// Signals a process the user agreed to stop.
fn signal_pid(pid: u32, force: bool) {
    #[cfg(windows)]
    {
        let _ = force;
        let _ = hydra_core::process::command("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(unix)]
    {
        let _ = hydra_core::process::command("kill")
            .args([if force { "-KILL" } else { "-TERM" }, &pid.to_string()])
            .status();
    }
}

fn wait_for_exit(pids: &[u32]) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        let alive = running_rpcs3();
        if !pids.iter().any(|p| alive.contains(p)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

fn stop_running_rpcs3(force: bool) -> Result<(), LaunchError> {
    let running = running_rpcs3();
    if running.is_empty() {
        return Ok(());
    }
    if !force {
        return Err(LaunchError::EmulatorAlreadyRunning);
    }
    running.iter().for_each(|p| signal_pid(*p, false));
    let mut exited = wait_for_exit(&running);
    if !exited {
        running.iter().for_each(|p| signal_pid(*p, true));
        exited = wait_for_exit(&running);
    }
    if exited {
        Ok(())
    } else {
        Err(LaunchError::EmulatorAlreadyRunning)
    }
}

pub fn installed_ps3_eboot(executable_path: Option<&str>, title_id: &str) -> Option<String> {
    let id: String = title_id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_uppercase();
    if id.is_empty() {
        return None;
    }
    paths::rpcs3_config_roots(executable_path)
        .into_iter()
        .map(|root| {
            root.join("dev_hdd0")
                .join("game")
                .join(&id)
                .join("USRDIR")
                .join("EBOOT.BIN")
        })
        .find(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned())
}

/// Through the system's emulator.
fn launch_classics(
    db: &Arc<Db>,
    api: Option<&Arc<HydraApi>>,
    key: &str,
    disc_path: &str,
    system: &str,
) -> Result<(), LaunchError> {
    let not_configured = || LaunchError::EmulatorNotConfigured {
        system: system.to_string(),
    };
    let config = config::get_emulator_config(db, system);
    let configured = config
        .executable()
        .filter(|p| Path::new(p).exists())
        .ok_or_else(not_configured)?
        .to_string();
    // DuckStation / PCSX2 crash silently without a BIOS: block the launch.
    if system == "ps1" || system == "ps2" {
        let dir = bios::installed_bios_dir(system, Some(&configured), config.bios_path.as_deref())
            .ok_or_else(|| LaunchError::BiosNotConfigured {
                system: system.to_string(),
            })?;
        if config.bios_path.as_deref() != Some(dir.as_str()) {
            config::update_emulator_config(db, system, |mut c| {
                c.bios_path = Some(dir.clone());
                c
            });
        }
    }
    let game = game_record(db, key);
    let selected = game.as_ref().and_then(|g| {
        discs(g)
            .into_iter()
            .find(|d| str_of(d, "path") == Some(disc_path))
    });
    let target = detect::resolve_executable_target(&configured)
        .filter(|t| Path::new(t).exists())
        .ok_or_else(not_configured)?;
    let lower = disc_path.to_lowercase();
    let boot = if system == "ps3" && lower.ends_with(".pkg") {
        let title =
            sku::title_id_from_pkg(Path::new(disc_path)).ok_or(LaunchError::PkgUnreadable)?;
        match installed_ps3_eboot(Some(&configured), &title) {
            Some(eboot) => eboot,
            None => {
                // RPCS3 installs the PKG
                let install = LaunchCommand {
                    command: target.clone(),
                    args: vec!["--installpkg".into(), disc_path.to_string()],
                    env: Default::default(),
                };
                if let Err(e) = spawn_detached(&install, &parent_dir(&target), None) {
                    log::error!("Failed to spawn RPCS3 for PKG install: {e}");
                }
                return Err(LaunchError::PkgInstalling);
            }
        }
    } else if config.binary == "pcsx2" && lower.ends_with(".mds") {
        match sku::sidecar_with_ext(Path::new(disc_path), ".mdf") {
            Some(mdf) => mdf.to_string_lossy().into_owned(),
            None => disc_path.to_string(),
        }
    } else {
        disc_path.to_string()
    };
    if game.is_some() {
        let _ = library_actions::update_game_record(db, key, |g| {
            g.insert("selectedDiscPath".into(), json!(disc_path));
            g.insert("lastTimePlayed".into(), json!(library_actions::now_iso()));
        });
    }
    let souvenir = game.as_ref().and_then(|game| {
        souvenir_config::prepare_emulator_souvenirs(
            db,
            system,
            Some(&target),
            souvenir_config::PrepareOptions {
                api: api.map(|api| api.as_ref()),
                game: Some(game),
                boot_target: Some(&boot),
            },
        )
    });
    let emulator = if config.binary == "shadps4" {
        crate::shadps4::launch_arguments(&target, &boot)
    } else {
        emulator_args(&config.binary, &boot)
    };
    let args = with_souvenir_arguments(souvenir.as_ref(), emulator);
    let command = build_command(db, game.as_ref(), &target, args, &boot);
    // the shadPS4 processes already running, so a fast restart isn't one
    let ps4 = system == "ps4";
    let existing_emulator_pids = if ps4 {
        crate::shadps4::process_ids()
    } else {
        Vec::new()
    };
    let helpers = GAME_HELPERS
        .get()
        .filter(|_| ps4 && game.is_some() && cfg!(windows));
    if let Some(helpers) = helpers {
        (helpers.hold)();
    }
    let overlay = begin_overlay(key, &target, game.as_ref());
    let child = spawn_with_overlay(&command, &parent_dir(&target), overlay).map_err(|e| {
        souvenir_config::cleanup_session(souvenir.as_ref());
        if let Some(helpers) = helpers {
            (helpers.release_if_idle)();
        }
        log::error!("Failed to spawn classics emulator: {e}");
        not_configured()
    })?;
    let sku = selected
        .as_ref()
        .and_then(|d| str_of(d, "sku"))
        .map(str::to_string);
    if game.is_some() {
        session::start_with(
            db,
            api,
            key,
            system,
            &configured,
            sku,
            child,
            souvenir,
            session::StartOptions {
                existing_emulator_pids,
                disc_path: Some(boot.clone()),
            },
        );
    }
    Ok(())
}

/// The souvenir session's arguments go before the emulator's.
pub fn with_souvenir_arguments(
    souvenir: Option<&souvenir_config::SouvenirSession>,
    args: Vec<String>,
) -> Vec<String> {
    souvenir
        .map(|s| s.launch_arguments.clone())
        .unwrap_or_default()
        .into_iter()
        .chain(args)
        .collect()
}

fn launch_retroarch(
    db: &Arc<Db>,
    api: Option<&Arc<HydraApi>>,
    key: &str,
    rom_path: &str,
    platform: &str,
) -> Result<(), LaunchError> {
    let config = config::get_retroarch_config(db);
    let configured = config
        .executable()
        .filter(|p| Path::new(p).exists())
        .ok_or(LaunchError::RetroArchNotConfigured)?
        .to_string();
    let target = detect::resolve_executable_target(&configured)
        .filter(|t| Path::new(t).exists())
        .ok_or(LaunchError::RetroArchNotConfigured)?;
    let core_name = known::platform_to_core(platform).ok_or(LaunchError::CoreNotInstalled)?;
    let core_path = config
        .cores
        .get(core_name)
        .filter(|c| c.installed)
        .and_then(|c| c.path.clone())
        .filter(|p| Path::new(p).exists())
        .ok_or(LaunchError::CoreNotInstalled)?;
    let game = game_record(db, key);
    if game.is_some() {
        let _ = library_actions::update_game_record(db, key, |g| {
            g.insert("selectedDiscPath".into(), json!(rom_path));
            g.insert("lastTimePlayed".into(), json!(library_actions::now_iso()));
        });
    }
    let souvenir = game.as_ref().and_then(|_| {
        souvenir_config::prepare_emulator_souvenirs(
            db,
            platform,
            Some(&configured),
            souvenir_config::PrepareOptions::default(),
        )
    });
    let args = with_souvenir_arguments(
        souvenir.as_ref(),
        vec![
            "-L".to_string(),
            core_path,
            rom_path.to_string(),
            "-f".to_string(),
        ],
    );
    let command = build_command(db, game.as_ref(), &target, args, rom_path);
    let overlay = begin_overlay(key, &target, game.as_ref());
    let child = spawn_with_overlay(&command, &parent_dir(&target), overlay).map_err(|e| {
        souvenir_config::cleanup_session(souvenir.as_ref());
        log::error!("Failed to spawn RetroArch: {e}");
        LaunchError::RetroArchNotConfigured
    })?;
    if game.is_some() {
        session::start(
            db,
            api,
            key,
            platform,
            &configured,
            None,
            child,
            souvenir,
            None,
        );
    }
    Ok(())
}

pub fn open_classics_game(
    db: &Arc<Db>,
    api: Option<&Arc<HydraApi>>,
    object_id: &str,
    disc_path: Option<&str>,
    force: bool,
) -> Result<Launched, LaunchError> {
    let key = keys::game("launchbox", object_id);
    let game = game_record(db, &key)
        .ok_or_else(|| LaunchError::Failed(format!("Game not found: {key}")))?;
    hydra_cloud_save::automatic::clear_launch_guard(&cloud_save_game(object_id));
    let special = selected_special_disc(&game, disc_path);
    if let Some(slug) = special
        .as_ref()
        .and_then(|d| str_of(d, "recompilationSlug"))
    {
        return Ok(Launched::Recompilation {
            slug: slug.to_string(),
        });
    }
    if let Some(disc) = special
        .as_ref()
        .filter(|d| d.get("isExecutable").and_then(Value::as_bool) == Some(true))
    {
        let path = str_of(disc, "path").unwrap_or_default();
        let options = str_of(&game, "launchOptions");
        return hydra_launch::launch_game(db, "launchbox", object_id, path, options)
            .map(Launched::Executable)
            .map_err(LaunchError::Failed);
    }
    let platform = str_of(&game, "platform");
    let all_discs = discs(&game);
    let first_disc = all_discs.first().and_then(|d| str_of(d, "path"));
    if let Some(retroarch) = known::platform_to_retroarch_platform(platform) {
        // a null `selectedDiscPath` means "no ROM"; a missing one falls back
        // to the first.
        let selected = match game.get("selectedDiscPath") {
            Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.as_str()),
            _ => first_disc,
        };
        let rom = disc_path.or(selected).ok_or(LaunchError::NoDisc)?;
        if !Path::new(rom).exists() {
            return Err(LaunchError::DiscMissing);
        }
        let rom = rom.to_string();
        if let Err(param) = materialize_retroarch_saves(&game, &rom) {
            return Ok(Launched::CloudSaveBlocked { param });
        }
        return gated(object_id, || {
            launch_retroarch(db, api, &key, &rom, retroarch)
        });
    }
    let system = known::platform_to_system(platform).ok_or(LaunchError::PlatformUnknown)?;
    if system == "ps4" {
        if crate::ps4_pkg::job::is_running_for(object_id) {
            return Err(LaunchError::Ps4PkgJobRunning);
        }
        // A PS4 PKG found in the ROM folder has to be extracted before it
        // plays; the UI asks first and then extracts it.
        let resolved = disc_path
            .or_else(|| str_of(&game, "selectedDiscPath"))
            .or(first_disc);
        if let Some(path) = resolved
            && path.to_lowercase().ends_with(".pkg")
            && Path::new(path).exists()
        {
            return Err(LaunchError::Ps4PkgNeedsExtraction(object_id.to_string()));
        }
    }
    // a PS4 folder dump boots from its eboot.bin
    let bootable = |p: &&str| {
        if system == "ps4" {
            crate::shadps4::boot_path(p).exists()
        } else {
            Path::new(p).exists()
        }
    };
    let disc = disc_path
        .or_else(|| str_of(&game, "selectedDiscPath"))
        .or(first_disc)
        .ok_or(LaunchError::NoDisc)?;
    if !bootable(&disc) {
        return Err(LaunchError::DiscMissing);
    }
    let disc = disc.to_string();
    if system == "ps3" {
        stop_running_rpcs3(force)?;
    }
    gated(object_id, || launch_classics(db, api, &key, &disc, system))
}
