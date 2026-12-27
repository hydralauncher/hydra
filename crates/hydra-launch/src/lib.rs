//! Launching games, closing them and the process watcher that tracks
//! playtime.
//!
//! On Linux, native games and AppImages run directly (made executable,
//! wrapped by gamemoderun/mangohud when enabled); Windows executables run
//! through umu-run in the game's Proton prefix, then plain Wine, then
//! directly as a last resort. On macOS they run on Hydra's own Wine
//! (`mac_wine`).
//!
//! The app runs the common redist preflight and the cloud save gate before
//! calling in here.

pub mod achievement_hook;
pub mod anticheat;
pub mod args;
pub mod batch;
#[cfg(windows)]
mod galaxy;
pub mod launcher_status;
pub mod linux_match;
#[cfg(target_os = "macos")]
pub mod mac_wine;
pub mod overlay;
pub mod power_save;
pub mod processes;
pub mod shortcut;
pub mod steam_protocol;
mod store_copies;
pub mod tools;
pub mod umu;
pub mod umu_updater;
pub mod universelan;
pub mod watcher;
pub use hydra_core::wine;
pub mod wine_helper;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use hydra_core::library_actions;
use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

/// An AppImage runtime puts `$APPDIR/usr/lib` on LD_LIBRARY_PATH, and
/// games, Wine and umu-run started from the app must not inherit Hydra's
/// bundled libraries. Call it first thing in `main`, before any thread
/// starts (it edits the process environment).
pub fn remove_appimage_library_path() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let (Some(_), Some(app_dir), Some(paths)) = (
        std::env::var_os("APPIMAGE"),
        std::env::var("APPDIR").ok(),
        std::env::var("LD_LIBRARY_PATH").ok(),
    ) else {
        return;
    };
    let bundled = format!("{app_dir}/usr/lib");
    let remaining: Vec<&str> = paths
        .split(':')
        .filter(|entry| !entry.is_empty() && *entry != bundled)
        .collect();
    // SAFETY: called from main() before any other thread exists.
    unsafe {
        if remaining.is_empty() {
            std::env::remove_var("LD_LIBRARY_PATH");
        } else {
            std::env::set_var("LD_LIBRARY_PATH", remaining.join(":"));
        }
    }
}

/// The variables Hydra sets for itself (`SSL_CERT_FILE`: the bundled
/// FFmpeg's OpenSSL CA bundle).
const HYDRA_OWN_VARIABLES: &[&str] = &["SSL_CERT_FILE"];

static STARTUP_ENVIRONMENT: std::sync::OnceLock<Vec<(&'static str, Option<std::ffi::OsString>)>> =
    std::sync::OnceLock::new();

/// Remember Hydra's own variables as the app got them. Call it first thing
/// in `main`, before anything sets them.
pub fn remember_startup_environment() {
    let _ = STARTUP_ENVIRONMENT.set(
        HYDRA_OWN_VARIABLES
            .iter()
            .map(|name| (*name, std::env::var_os(name)))
            .collect(),
    );
}

/// A game (or the shell, Wine or umu-run starting it) gets the environment
/// Hydra started with: a variable Hydra set for itself is put back as it
/// was (removed when the user had none). Call it before the launch's own
/// variables so launch options can still set them.
pub fn restore_startup_environment(command: &mut Command) {
    #[cfg(target_os = "linux")]
    hydra_core::process::remove_hydra_appimage_environment(command);
    if let Some(startup) = STARTUP_ENVIRONMENT.get() {
        restore_environment(command, startup, |name| std::env::var_os(name));
    }
}

fn restore_environment(
    command: &mut Command,
    startup: &[(&str, Option<std::ffi::OsString>)],
    now: impl Fn(&str) -> Option<std::ffi::OsString>,
) {
    for (name, value) in startup {
        if now(name) == *value {
            continue;
        }
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
}

/// Whether the executable is set and exists.
pub fn has_launchable_executable(executable: &str) -> bool {
    !executable.is_empty() && Path::new(executable).exists()
}

/// Whether the path is a `.exe`.
pub fn is_windows_executable(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

/// Saves the executable path and launch options on the game's record,
/// before the launch.
fn remember_launch(db: &Db, key: &str, executable: &str, launch_options: Option<&str>) {
    let _ = library_actions::update_game_record(db, key, |game| {
        if game.get("executablePath").and_then(Value::as_str) != Some(executable) {
            game.insert("executablePath".into(), json!(executable));
            game.insert(
                "executablePathUpdatedAt".into(),
                json!(library_actions::now_iso()),
            );
        }
        game.insert(
            "launchOptions".into(),
            launch_options.map_or(Value::Null, |o| json!(o)),
        );
    });
}

/// Creates the folder when it is missing, then opens it in the file
/// manager. Big Picture's settings use it for folders that may not exist
/// yet.
pub fn open_folder(path: &str) -> bool {
    if let Err(error) = std::fs::create_dir_all(path) {
        log::error!("openFolder: could not create {path}: {error}");
    }
    open_path(path)
}

/// Opens a path with the desktop's default handler (the tray's recently
/// played games).
#[cfg(windows)]
pub fn open_path(path: &str) -> bool {
    if hydra_core::test_mode::block("open path / URL (shell.openPath)") {
        return true;
    }
    shell_open(path)
}

/// Opens a path with the desktop's default handler (xdg-open on Linux, open
/// on macOS), detached so the app never waits on it.
#[cfg(not(windows))]
pub fn open_path(path: &str) -> bool {
    if hydra_core::test_mode::block("open path / URL (shell.openPath)") {
        return true;
    }
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut command = hydra_core::process::command(opener);
    restore_startup_environment(&mut command);
    command
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    spawn_detached(command).is_ok()
}

/// Detaches the child into its own session, so closing Hydra (or a
/// signal to Hydra's process group) doesn't take the child with it.
#[cfg(unix)]
pub(crate) fn detach(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: setsid is async-signal-safe and touches no Rust state.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

#[cfg(windows)]
pub(crate) fn detach(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

/// Spawn detached and reap the child on a thread, so it never lingers as a
/// zombie. Returns its pid.
fn spawn_detached(mut command: Command) -> std::io::Result<u32> {
    if hydra_core::test_mode::block("detached process spawn (hydra-launch)") {
        drop(command);
        return Err(std::io::Error::other("Big Picture test run"));
    }
    detach(&mut command);
    let mut child = command.spawn()?;
    let pid = child.id();
    std::thread::spawn(move || child.wait());
    Ok(pid)
}

const VERBATIM_PREFIX: &str = r"\\?\";
const VERBATIM_UNC_PREFIX: &str = r"\\?\UNC\";
const UNC_PREFIX: &str = r"\\";

fn strip_prefix_ignore_case<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    path.get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &path[prefix.len()..])
}

fn starts_with_drive_root(path: &str) -> bool {
    matches!(path.as_bytes(), [letter, b':', b'\\', ..] if letter.is_ascii_alphabetic())
}

/// A path for the Windows shell: backslashes and no `\\?\` prefix. URLs
/// (`://`, e.g. `steam://`) pass through unchanged.
pub fn shell_path(path: &str) -> String {
    if !cfg!(windows) || path.contains("://") {
        return path.to_string();
    }
    let path = path.replace('/', "\\");
    if let Some(rest) = strip_prefix_ignore_case(&path, VERBATIM_UNC_PREFIX) {
        return format!("{UNC_PREFIX}{rest}");
    }
    if let Some(rest) = strip_prefix_ignore_case(&path, VERBATIM_PREFIX)
        && starts_with_drive_root(rest)
    {
        return rest.to_string();
    }
    path
}

#[cfg(windows)]
fn shell_open(path: &str) -> bool {
    // ShellExecute "open", like double-clicking the file.
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |text: &std::ffi::OsStr| -> Vec<u16> {
        text.encode_wide().chain(std::iter::once(0)).collect()
    };
    let shell_target = shell_path(path);
    let verb = wide("open".as_ref());
    let target = wide(shell_target.as_ref());
    let directory = wide(
        Path::new(&shell_target)
            .parent()
            .unwrap_or(Path::new("."))
            .as_os_str(),
    );
    let worker = std::thread::Builder::new()
        .name("shell-open".into())
        .spawn(move || unsafe {
            let com = CoInitializeEx(
                std::ptr::null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            );
            let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
            info.fMask = SEE_MASK_NOASYNC;
            info.lpVerb = verb.as_ptr();
            info.lpFile = target.as_ptr();
            info.lpDirectory = directory.as_ptr();
            info.nShow = SW_SHOWNORMAL;
            let opened = ShellExecuteExW(&mut info) != 0;
            if com >= 0 {
                CoUninitialize();
            }
            (opened, info.hInstApp as isize)
        });
    let (opened, code) = match worker.map(|handle| handle.join()) {
        Ok(Ok(outcome)) => outcome,
        _ => (false, 0),
    };
    if !opened {
        log::error!("ShellExecuteEx failed to open {path}: error {code}");
    }
    opened
}

fn working_directory(executable: &str) -> PathBuf {
    Path::new(executable)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// The command wrappers put in front of a launch on Linux.
fn wrappers(use_gamemode: bool, use_mangohud: bool) -> Vec<String> {
    let mut wrappers = Vec::new();
    if use_gamemode {
        wrappers.push("gamemoderun".to_string());
    }
    if use_mangohud {
        wrappers.push("mangohud".to_string());
    }
    wrappers
}

/// Launches the executable itself: the pid of the spawned process, None
/// when the shell opened it. A shortcut's arguments go before the launch
/// options, and its working folder replaces the executable's. With an
/// `overlay` session the game starts suspended with the overlay injected
/// (hydra-overlay-host) and the other paths are only the fallback.
fn launch_natively(
    executable: &str,
    launch_options: Option<&str>,
    wrappers: &[String],
    shortcut: Option<&shortcut::Shortcut>,
    overlay: Option<&overlay::Prepared>,
) -> Result<Option<u32>, String> {
    let base_args = shortcut.map_or(&[][..], |s| s.arguments.as_slice());
    let resolved = args::resolve_launch_command(executable, base_args, launch_options, wrappers);
    let simple =
        resolved.command == executable && resolved.args.is_empty() && resolved.env.is_empty();
    let build = || native_command(&resolved, executable, shortcut, overlay);
    if cfg!(target_os = "linux") {
        ensure_owner_execute(executable);
    } else {
        if let Some(prepared) = overlay.filter(|_| resolved.command == executable)
            && let Some(pid) = prepared.spawn_early(build())
        {
            return Ok(Some(pid));
        }
        if simple {
            // Opened with the desktop's default handler
            #[cfg(windows)]
            let opened = shell_open(executable);
            #[cfg(not(windows))]
            let opened = open_path(executable);
            return if opened {
                Ok(None)
            } else {
                Err("Failed to open the game".into())
            };
        }
    }
    spawn_detached(build())
        .map(Some)
        .map_err(|e| format!("Failed to launch game: {e}"))
}

fn native_command(
    resolved: &args::LaunchCommand,
    executable: &str,
    shortcut: Option<&shortcut::Shortcut>,
    overlay: Option<&overlay::Prepared>,
) -> Command {
    // a batch file goes through the shell, quoted by `batch`
    #[cfg(windows)]
    let mut command = if batch::is_windows_batch_file(&resolved.command) {
        batch::shell_command(&batch::build_windows_batch_command(
            &resolved.command,
            &resolved.args,
        ))
    } else {
        let mut command = hydra_core::process::command(&resolved.command);
        command.args(&resolved.args);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = hydra_core::process::command(&resolved.command);
        command.args(&resolved.args);
        command
    };
    restore_startup_environment(&mut command);
    overlay::configure(&mut command, overlay, &resolved.env);
    command
        .current_dir(
            shortcut
                .and_then(|s| s.working_directory.as_deref())
                .map_or_else(|| working_directory(executable), PathBuf::from),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// Adds the owner execute bit when it is missing.
fn ensure_owner_execute(executable: &str) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(executable) {
            let mode = meta.permissions().mode();
            if mode & 0o100 == 0
                && let Err(error) = std::fs::set_permissions(
                    executable,
                    std::fs::Permissions::from_mode(mode | 0o100),
                )
            {
                log::error!("Failed to ensure executable permission for {executable}: {error}");
            }
        }
    }
    #[cfg(not(unix))]
    let _ = executable;
}

/// What a Windows executable runs with on Linux.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compatibility {
    pub proton_path: Option<PathBuf>,
    pub wine_prefix: Option<PathBuf>,
    pub proton_log: bool,
}

fn text<'a>(map: Option<&'a Map<String, Value>>, key: &str) -> Option<&'a str> {
    map?.get(key)?.as_str().filter(|s| !s.is_empty())
}

fn flag(map: Option<&Map<String, Value>>, key: &str) -> bool {
    map.and_then(|m| m.get(key)).and_then(Value::as_bool) == Some(true)
}

pub fn proton_log_enabled(
    game: Option<&Map<String, Value>>,
    prefs: Option<&Map<String, Value>>,
) -> bool {
    flag(prefs, "protonLogEnabled") || flag(game, "protonLogEnabled")
}

/// The preference for a log of each run of a Windows game on macOS; absent
/// means on in a test version of the Mac engine.
pub const RUN_LOGS_PREFERENCE: &str = "macRunLogs";

pub fn run_logs_enabled(prefs: Option<&Map<String, Value>>) -> bool {
    prefs
        .and_then(|prefs| prefs.get(RUN_LOGS_PREFERENCE)?.as_bool())
        .unwrap_or_else(|| hydra_core::config::mac_test_version().is_some())
}

/// The time now, as records keep it.
#[cfg(target_os = "macos")]
pub(crate) fn library_time() -> String {
    library_actions::now_iso()
}

/// The names of the user's accounts that Hydra knows (macOS), to keep them out
/// of the logs of games.
pub fn account_names(db: &Db) -> Vec<String> {
    #[cfg(target_os = "macos")]
    return [keys::USER, keys::AUTH]
        .iter()
        .filter_map(|key| db.get::<Map<String, Value>>(key))
        .flat_map(|record| mac_wine::run_log::redact::account_names(&record))
        .collect();
    #[cfg(not(target_os = "macos"))]
    {
        let _ = db;
        Vec::new()
    }
}

/// The game's Proton (its own, else the default one, when valid), its
/// effective Wine prefix and whether Proton writes its log.
pub fn compatibility_context(
    game: Option<&Map<String, Value>>,
    prefs: Option<&Map<String, Value>>,
    object_id: &str,
) -> Compatibility {
    let proton_path = [text(game, "protonPath"), text(prefs, "defaultProtonPath")]
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .find(|p| umu::is_valid_proton_path(p));
    let wine_prefix = wine::Roots::current()
        .and_then(|roots| {
            wine::effective_prefix(&roots, prefs, text(game, "winePrefixPath"), Some(object_id))
        })
        .map(|p| wine::resolve_prefix_path(&p.to_string_lossy(), &wine::home()));
    Compatibility {
        proton_path,
        wine_prefix,
        proton_log: proton_log_enabled(game, prefs),
    }
}

/// The Steam launch's record update, ahead of the cloud save gate: a Steam
/// game whose Windows executable is in its Steam install runs in the
/// library's compatdata prefix (Linux), written into the record. Returns
/// that prefix.
pub fn steam_compatibility_prefix(
    db: &Db,
    shop: &str,
    object_id: &str,
    executable: &str,
) -> Option<PathBuf> {
    if shop != "steam" || !cfg!(target_os = "linux") || !is_windows_executable(executable) {
        return None;
    }
    let key = format!("{shop}:{object_id}");
    let game: Option<Value> = db.get_in(keys::GAMES, &key);
    let paths = hydra_core::steam_link::SteamPaths::detect();
    let steam = steam_protocol::resolve(
        object_id,
        executable,
        text(game.as_ref().and_then(Value::as_object), "launchOptions"),
        &paths.libraries,
    )?;
    let prefix = steam.compatibility_prefix_path;
    let value = prefix.to_string_lossy().into_owned();
    let _ = library_actions::update_game_record(db, &key, |game| {
        game.insert("winePrefixPath".into(), json!(value));
    });
    Some(prefix)
}

/// The stale-process cleanup for a game's own launch context (before the
/// cloud save restore).
pub fn cleanup_stale_compatibility_processes_for(db: &Db, shop: &str, object_id: &str) {
    if !cfg!(target_os = "linux") {
        return;
    }
    let game: Option<Value> = db.get_in(keys::GAMES, &format!("{shop}:{object_id}"));
    let prefs: Option<Value> = db.get(keys::USER_PREFERENCES);
    let prefs = prefs.as_ref().and_then(Value::as_object);
    let context = compatibility_context(game.as_ref().and_then(Value::as_object), prefs, object_id);
    cleanup_stale_compatibility_processes(object_id, context.wine_prefix.as_deref(), prefs);
}

/// Wine processes left in the game's default prefix by an earlier run are
/// killed before a new launch.
fn cleanup_stale_compatibility_processes(
    object_id: &str,
    prefix: Option<&Path>,
    prefs: Option<&Map<String, Value>>,
) {
    if !cfg!(target_os = "linux") {
        return;
    }
    let Some(prefix) = prefix else { return };
    let default = wine::Roots::current()
        .and_then(|roots| wine::default_prefix_for_game(&roots, prefs, object_id))
        .map(|p| wine::resolve_prefix_path(&p.to_string_lossy(), &wine::home()));
    if default.as_deref() != Some(prefix) {
        return;
    }
    let prefix_text = prefix.to_string_lossy();
    let stale: Vec<u32> = processes::list()
        .into_iter()
        .filter(|p| {
            p.env("STEAM_COMPAT_DATA_PATH").is_some_and(|path| {
                linux_match::same_directory_or_canonical(path, prefix_text.as_ref())
            }) || p.env("WINEPREFIX").is_some_and(|path| {
                linux_match::same_directory_or_canonical(path, prefix_text.as_ref())
            })
        })
        .filter(|p| {
            let exe = p.exe.as_deref().unwrap_or_default().to_lowercase();
            let name = p.name.to_lowercase();
            exe.contains("wine") || name.ends_with(".exe") || name == "wineserver"
        })
        .map(|p| p.pid)
        .collect();
    if stale.is_empty() {
        return;
    }
    log::info!(
        "Killing stale compatibility processes before game launch: {object_id} {} {stale:?}",
        prefix.display()
    );
    #[cfg(unix)]
    for pid in stale {
        let _ = processes::kill_hard(pid);
    }
}

/// `wine <exe>` with the prefix, the fallback when umu-run fails.
fn launch_with_wine(
    executable: &str,
    launch_options: Option<&str>,
    wrappers: &[String],
    prefix: Option<&Path>,
    overlay: Option<&overlay::Prepared>,
    helper_environment: &[(String, String)],
) -> bool {
    let resolved =
        args::resolve_launch_command("wine", &[executable.to_string()], launch_options, wrappers);
    let mut command = hydra_core::process::command(&resolved.command);
    restore_startup_environment(&mut command);
    command
        .args(&resolved.args)
        .current_dir(working_directory(executable))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(prefix) = prefix {
        command.env("WINEPREFIX", prefix);
    }
    match overlay {
        Some(overlay) => command.envs(overlay.environment()),
        None => command.envs(overlay::disabled_environment()),
    };
    command.envs(&resolved.env);
    command.envs(overlay::preload_environment(
        overlay.and_then(overlay::Prepared::preload),
        &resolved.env,
    ));
    command.envs(helper_environment.iter().cloned());
    match spawn_detached(command) {
        Ok(_) => true,
        Err(error) => {
            log::error!("Failed to launch game with Wine: {error}");
            false
        }
    }
}

/// The outcome of `launch_game`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Launch {
    /// The executable (or the shortcut's target) is missing.
    ExecutableNotFound,
    Started(Option<u32>),
    /// Nothing was started: a Windows game this Mac can't run.
    Unsupported(Unsupported),
}

/// Why a Windows game can't run here (macOS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsupported {
    /// It is a 32-bit program.
    Needs32Bit,
    /// The file isn't a program for Windows NT, or is damaged.
    NotAProgram,
    /// Hydra's Wine isn't installed, and there is none to download.
    NoRuntime,
    /// Hydra's Wine couldn't be downloaded.
    Download(DownloadProblem),
    /// The game runs with Steam, which isn't ready.
    Steam(SteamProblem),
}

/// What keeps a Windows game on macOS from running with Steam.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SteamProblem {
    /// The user installs it in the settings.
    NotInstalled,
    /// Nobody is signed in: the user does that in Steam's own window.
    SignIn,
    /// Another game runs with it. One at a time can.
    Busy,
    /// It started, but nobody was signed in soon enough.
    TooSlow,
    /// The game's prefix has a Steam of its own.
    OwnCopy,
    Network,
    /// Valve's installer isn't the one this Hydra knows.
    Changed,
    /// Bytes that have to be free.
    NoSpace(u64),
    /// Hydra's Wine can't run 32-bit programs.
    Needs32Bit,
    Failed,
    /// Steam started, but not the game.
    NotStarted,
    /// Steam lost the start after its user accepted a licence, or is still
    /// waiting for that.
    Licence,
    /// Some of it is still on the disk.
    NotRemoved,
    Cancelled,
}

/// What kept Hydra's Wine from being installed (macOS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadProblem {
    Network,
    /// What arrived isn't what was published.
    Damaged,
    /// Bytes that have to be free.
    NoSpace(u64),
    /// The macOS version it needs, as (26, 4).
    NeedsMacos(u32, u32),
    /// It doesn't start, or can't be written.
    Failed,
    Cancelled,
}

/// The game record's Direct3D renderer preset on macOS; absent means the
/// default one.
pub const GRAPHICS_FIELD: &str = "macWinePreset";

/// The game record's most frames in a second on macOS; absent for no limit.
pub const FRAME_RATE_FIELD: &str = "macWineFrameRate";
/// What `FRAME_RATE_FIELD` can be. Each divides the refresh rate of some
/// Mac's display.
pub const FRAME_RATES: [u32; 4] = [30, 40, 60, 120];
/// The game record's flag: a Windows game sees every pixel of a Retina
/// display.
pub const RETINA_FIELD: &str = "macWineRetina";
/// The game record's flag: a Windows game from Steam runs with Steam.
pub const STEAM_FIELD: &str = "macWineSteam";
/// The game record's choices among the fixes for the game on macOS: a fix's
/// id and whether it is on. A fix that isn't there goes by its state.
pub const FIXES_FIELD: &str = "macWineFixes";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FixState {
    /// It comes from another project; nobody tried it on a Mac.
    Untested,
    /// It was seen to work on a Mac.
    Tested,
    /// It was seen to do harm on a Mac.
    Harmful,
}

/// A fix for a Windows game on macOS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub id: String,
    /// What it changes, in technical words.
    pub changes: String,
    /// Why, in its author's words.
    pub reason: String,
    /// The project it comes from, with its license and credit.
    pub source: String,
    pub state: FixState,
    pub on: bool,
}

/// The fixes known for the game with this record; none on other systems.
pub fn fixes(game: &Map<String, Value>) -> Vec<Fix> {
    #[cfg(target_os = "macos")]
    return mac_wine::fixes::list(game);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = game;
        Vec::new()
    }
}

/// A way to draw Direct3D on macOS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Graphics {
    pub id: String,
    pub name: String,
    /// The Direct3D versions it covers: "9, 10, 11, 12".
    pub direct3d: String,
    pub limits_frame_rate: bool,
}

/// The Direct3D renderer presets this Mac can use, the default one first;
/// none on other systems.
pub fn graphics() -> Vec<Graphics> {
    #[cfg(target_os = "macos")]
    if let Some(runtime) = mac_wine::Runtime::current() {
        return mac_wine::renderers::presets(&runtime)
            .into_iter()
            .map(|preset| Graphics {
                id: preset.id,
                name: preset.name,
                direct3d: preset.covers,
                limits_frame_rate: preset.limits_frame_rate,
            })
            .collect();
    }
    Vec::new()
}

/// Whether the executable can't run on this machine, known without starting
/// it. The app asks before it restores saves for a launch. The first Windows
/// game on macOS downloads Wine here, with its progress in the launcher window
/// of `key`, so call it from a worker.
pub fn unsupported(key: &str, executable: &str) -> Option<Unsupported> {
    #[cfg(target_os = "macos")]
    if is_windows_executable(executable) {
        let executable = Path::new(executable);
        if !executable.is_file() {
            return None;
        }
        if let Err(failure) = mac_wine::make_ready(key, executable) {
            return Some(Unsupported::Download(download_problem(&failure)));
        }
        return mac_wine::check(executable)
            .err()
            .and_then(unsupported_reason);
    }
    let _ = (key, executable);
    None
}

/// Whether the game runs with Steam on macOS: the user's choice, else yes for
/// a game that Steam or steamcmd installed. Reads a few folders.
pub fn runs_with_steam(game: &Map<String, Value>) -> bool {
    #[cfg(target_os = "macos")]
    return mac_wine::Settings::of(Some(game), None).steam.is_some();
    #[cfg(not(target_os = "macos"))]
    {
        let _ = game;
        false
    }
}

/// Whether Steam or steamcmd installed the game, so that Steam can start it
/// (macOS).
pub fn is_installed_by_steam(executable: &str) -> bool {
    #[cfg(target_os = "macos")]
    return is_windows_executable(executable)
        && mac_wine::steam::play::find(Path::new(executable)).is_some();
    #[cfg(not(target_os = "macos"))]
    {
        let _ = executable;
        false
    }
}

/// What keeps a game that is set to run with Steam from it, on macOS. Asks
/// Wine, so call it from a worker, and before saves are restored for a launch.
pub fn steam_problem(db: &Db, key: &str) -> Option<SteamProblem> {
    #[cfg(target_os = "macos")]
    {
        let game: Option<Map<String, Value>> = db.get_in(keys::GAMES, key);
        mac_wine::Settings::of(game.as_ref(), None).steam?;
        let failure = mac_wine::steam::check_ready().err()?;
        log::warn!("[mac_wine] Steam for {key}: {failure}");
        Some(failure.problem())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (db, key);
        None
    }
}

/// The title of the library game that uses Steam now (macOS); None when that
/// can't be told, as in a prefix of several games. Call it from a worker.
pub fn game_with_steam(db: &Db) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let used = mac_wine::steam::used_by()?;
        let prefs: Option<Map<String, Value>> = db.get(keys::USER_PREFERENCES);
        let games: Vec<(String, Map<String, Value>)> = db.entries(keys::GAMES).ok()?;
        let mut titles = games.iter().filter_map(|(_, game)| {
            let id = text(Some(game), "objectId")?;
            let prefix = game_prefix(prefs.as_ref(), Some(game), id)?;
            (prefix.canonicalize().ok()? == used).then(|| text(Some(game), "title"))?
        });
        let title = titles.next()?.to_string();
        titles.next().is_none().then_some(title)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = db;
        None
    }
}

/// Whether `unsupported` would download Wine first (macOS).
pub fn needs_download(executable: &str) -> bool {
    #[cfg(target_os = "macos")]
    return is_windows_executable(executable) && mac_wine::needs_download(Path::new(executable));
    #[cfg(not(target_os = "macos"))]
    {
        let _ = executable;
        false
    }
}

#[cfg(target_os = "macos")]
pub fn download_problem(failure: &mac_wine::managed::Failure) -> DownloadProblem {
    use mac_wine::managed::Failure;
    match failure {
        Failure::Network(_) => DownloadProblem::Network,
        Failure::Damaged(_) => DownloadProblem::Damaged,
        Failure::NoSpace(bytes) => DownloadProblem::NoSpace(*bytes),
        Failure::NeedsMacos(version) => {
            let mut parts = version.split('.').map(|part| part.parse().unwrap_or(0));
            let mut next = || parts.next().unwrap_or(0);
            DownloadProblem::NeedsMacos(next(), next())
        }
        Failure::DoesNotStart(_) | Failure::Disk(_) => DownloadProblem::Failed,
        Failure::Cancelled => DownloadProblem::Cancelled,
    }
}

#[cfg(target_os = "macos")]
fn unsupported_reason(error: mac_wine::Error) -> Option<Unsupported> {
    match error {
        mac_wine::Error::Needs32Bit => Some(Unsupported::Needs32Bit),
        mac_wine::Error::NoRuntime => Some(Unsupported::NoRuntime),
        mac_wine::Error::NotAProgram => Some(Unsupported::NotAProgram),
        mac_wine::Error::Steam(problem) => Some(Unsupported::Steam(problem)),
        _ => None,
    }
}

/// Remembers the executable and options, then starts it.
pub fn launch_game(
    db: &Db,
    shop: &str,
    object_id: &str,
    executable: &str,
    launch_options: Option<&str>,
) -> Result<Launch, String> {
    launch(db, shop, object_id, executable, launch_options, true)
}

/// `launch_game` for a game that is set to run with Steam (macOS), this once
/// without it.
pub fn launch_game_without_steam(
    db: &Db,
    shop: &str,
    object_id: &str,
    executable: &str,
    launch_options: Option<&str>,
) -> Result<Launch, String> {
    launch(db, shop, object_id, executable, launch_options, false)
}

fn launch(
    db: &Db,
    shop: &str,
    object_id: &str,
    executable: &str,
    launch_options: Option<&str>,
    with_steam: bool,
) -> Result<Launch, String> {
    if hydra_core::test_mode::block("game launch (hydra-launch)") {
        return Ok(Launch::Started(None));
    }
    if !has_launchable_executable(executable) {
        log::warn!("Game executable not found: {shop}:{object_id} {executable}");
        return Ok(Launch::ExecutableNotFound);
    }
    // A shortcut launches its target (which the record keeps from now on)
    let shortcut = shortcut::read(executable);
    let executable = match shortcut.as_ref() {
        Some(link) if has_launchable_executable(&link.target) => link.target.as_str(),
        None if !shortcut::is_shortcut(executable) => executable,
        _ => {
            log::warn!("Game shortcut target not found: {shop}:{object_id} {executable}");
            return Ok(Launch::ExecutableNotFound);
        }
    };
    let key = format!("{shop}:{object_id}");
    remember_launch(db, &key, executable, launch_options);
    #[cfg(target_os = "macos")]
    if is_windows_executable(executable) {
        return launch_windows_binary_on_macos(
            db,
            &key,
            object_id,
            executable,
            launch_options,
            with_steam,
        );
    }
    #[cfg(not(target_os = "macos"))]
    let _ = with_steam;
    // A Steam install's executable goes through Steam
    let steam = (shop == "steam")
        .then(|| {
            let paths = hydra_core::steam_link::SteamPaths::detect();
            steam_protocol::resolve(object_id, executable, launch_options, &paths.libraries)
        })
        .flatten();
    if let Some(steam) = steam.as_ref()
        && cfg!(target_os = "linux")
        && is_windows_executable(executable)
    {
        // Proton's prefix is the library's compatdata folder
        let prefix = steam
            .compatibility_prefix_path
            .to_string_lossy()
            .into_owned();
        let _ = library_actions::update_game_record(db, &key, |game| {
            game.insert("winePrefixPath".into(), json!(prefix));
        });
    }
    let launch_options = launch_options.filter(|o| !o.trim().is_empty());
    let game: Option<Value> = db.get_in(keys::GAMES, &key);
    let game = game.as_ref().and_then(Value::as_object);
    let prefs: Option<Value> = db.get(keys::USER_PREFERENCES);
    let prefs = prefs.as_ref().and_then(Value::as_object);

    let compat_prefix = (cfg!(target_os = "linux") && is_windows_executable(executable))
        .then(|| match steam.as_ref() {
            Some(steam) => Some(steam.compatibility_prefix_path.clone()),
            None => compatibility_context(game, prefs, object_id).wine_prefix,
        })
        .flatten();
    if cfg!(target_os = "linux") {
        let paths = linux_match::PathCache::global();
        paths.prefetch_executable(executable);
        if let Some(tracking) = game
            .and_then(|game| game.get("trackingExecutablePaths"))
            .and_then(Value::as_array)
        {
            for executable in tracking.iter().filter_map(Value::as_str) {
                if !executable.is_empty() {
                    paths.prefetch_executable(executable);
                }
            }
        }
        if let Some(prefix) = game
            .and_then(|game| game.get("winePrefixPath"))
            .and_then(Value::as_str)
        {
            paths.prefetch_prefix(prefix);
        }
        if let Some(prefix) = &compat_prefix {
            paths.prefetch_prefix(&prefix.to_string_lossy());
        }
    }
    let download: Option<Value> = db.get_in(keys::DOWNLOADS, &key);
    let download = download.as_ref().and_then(Value::as_object);
    let detection_roots = overlay::detection_roots(
        executable,
        game,
        download,
        steam
            .as_ref()
            .map(|target| target.install_directory.as_path()),
    );
    let overlay = overlay::wanted(&key, executable, game, &detection_roots)
        .then(|| {
            overlay::begin(
                &key,
                executable,
                game,
                download,
                steam
                    .as_ref()
                    .map(|target| target.install_directory.as_path()),
                steam.as_ref().map(|_| object_id),
                compat_prefix.as_deref(),
            )
        })
        .flatten();
    let hook_root = achievement_hook::eligible(
        &key,
        game,
        &detection_roots,
        steam.is_some(),
        compat_prefix.as_deref(),
    );
    #[cfg(windows)]
    if let Some(root) = hook_root.clone() {
        achievement_hook::start(&key, root);
    }

    // autoRunMangohud / autoRunGamemode, globally or for this game, when installed
    let use_mangohud = (flag(prefs, "autoRunMangohud") || flag(game, "autoRunMangohud"))
        && tools::mangohud_available();
    let use_gamemode = (flag(prefs, "autoRunGamemode") || flag(game, "autoRunGamemode"))
        && tools::gamemode_available();

    if let Some(target) = steam.as_ref() {
        if launch_options.is_some_and(|o| o.contains("%command%")) || use_mangohud || use_gamemode {
            log::warn!(
                "Steam protocol launch delegates command wrappers to Steam settings: {key} mangohud {use_mangohud} gamemode {use_gamemode}"
            );
        }
        #[cfg(target_os = "linux")]
        overlay::steam_options::sync(db);
        match steam_protocol::dispatch(target, steam_protocol::open_external, |prefix| {
            log::warn!(
                "Falling back from Steam protocol launch: {key} {executable} {}",
                prefix.display()
            );
        }) {
            steam_protocol::Dispatch::Steam => {
                // Proton runs it in the Steam compatdata prefix
                if cfg!(target_os = "linux") && is_windows_executable(executable) {
                    power_save::mark_compatibility_launch_started(&key);
                }
                log::info!("Launched {key} through Steam");
                if let Some(overlay) = overlay {
                    overlay.started(None);
                }
                return Ok(Launch::Started(None));
            }
            // The launch below
            steam_protocol::Dispatch::Fallback(()) => {}
        }
    }

    if cfg!(target_os = "linux") && is_windows_executable(executable) {
        // A Steam launch falling back runs in Steam's compatdata prefix with
        // umu's own Proton (no Proton path), without the stale-process
        // cleanup.
        let context = match steam.as_ref() {
            Some(steam) => Compatibility {
                proton_path: None,
                wine_prefix: Some(steam.compatibility_prefix_path.clone()),
                proton_log: proton_log_enabled(game, prefs),
            },
            None => compatibility_context(game, prefs, object_id),
        };
        log::info!(
            "Launching {key} under Proton: prefix {:?}, proton {:?}",
            context.wine_prefix,
            context.proton_path
        );
        if steam.is_none() {
            cleanup_stale_compatibility_processes(object_id, context.wine_prefix.as_deref(), prefs);
        }
        let helper = wine_helper::plan(&key, executable, hook_root.as_deref());
        let started = helper
            .as_ref()
            .map(|plan| plan.helper.to_string_lossy().into_owned());
        if let Some(pid) = launch_windows_binary_on_linux(
            &key,
            object_id,
            started.as_deref().unwrap_or(executable),
            &context,
            launch_options,
            &LinuxExtras {
                use_mangohud,
                use_gamemode,
                overlay: overlay.as_ref(),
                helper_environment: helper
                    .as_ref()
                    .map(|plan| plan.environment.as_slice())
                    .unwrap_or_default(),
            },
        ) {
            if let Some(overlay) = overlay {
                overlay.started(pid);
            }
            if let Some(pid) = pid {
                watcher::remember_launched_pid(&key, pid);
            }
            return Ok(Launch::Started(pid));
        }
        // A direct launch when umu-run and Wine fail.
    }

    universelan::start_server(&key, std::path::Path::new(executable));
    let pid = launch_natively(
        executable,
        launch_options,
        &wrappers(use_gamemode, use_mangohud),
        shortcut.as_ref(),
        overlay.as_ref(),
    )?;
    if let Some(overlay) = overlay {
        overlay.started(pid);
    }
    if let Some(pid) = pid {
        watcher::remember_launched_pid(&key, pid);
    }
    Ok(Launch::Started(pid))
}

/// Runs in the game's own prefix on Hydra's Wine. Steam for Mac can't start
/// a Windows game, so one in a Steam library starts directly too.
#[cfg(target_os = "macos")]
fn launch_windows_binary_on_macos(
    db: &Db,
    key: &str,
    object_id: &str,
    executable: &str,
    launch_options: Option<&str>,
    with_steam: bool,
) -> Result<Launch, String> {
    let game: Option<Map<String, Value>> = db.get_in(keys::GAMES, key);
    let prefs: Option<Map<String, Value>> = db.get(keys::USER_PREFERENCES);
    let prefix = game_prefix(prefs.as_ref(), game.as_ref(), object_id)
        .ok_or("no folder for the Wine prefix")?;
    if let Some(reason) = unsupported(key, executable) {
        return Ok(Launch::Unsupported(reason));
    }
    let mut settings = mac_wine::Settings::of(game.as_ref(), prefs.as_ref());
    settings.names.extend(account_names(db));
    if !with_steam {
        settings.steam = None;
    } else if let Some(problem) = steam_problem(db, key) {
        return Ok(Launch::Unsupported(Unsupported::Steam(problem)));
    }
    let started = mac_wine::launch(&mac_wine::Program {
        key,
        executable: Path::new(executable),
        prefix: &prefix,
        launch_options: launch_options.filter(|o| !o.trim().is_empty()),
        settings,
    });
    match started {
        Ok(pid) => {
            watcher::remember_launched_pid(key, pid);
            power_save::mark_compatibility_launch_started(key);
            Ok(Launch::Started(Some(pid)))
        }
        Err(error) => match unsupported_reason(error.clone()) {
            Some(reason) => {
                log::warn!("Can't launch {key}: {error}");
                Ok(Launch::Unsupported(reason))
            }
            None => {
                let status = launcher_status::UmuStatus::Failed(error.to_string());
                launcher_status::report_umu(key, status);
                Err(error.to_string())
            }
        },
    }
}

/// The prefix a game's record leads to.
#[cfg(target_os = "macos")]
pub fn game_prefix(
    prefs: Option<&Map<String, Value>>,
    game: Option<&Map<String, Value>>,
    object_id: &str,
) -> Option<PathBuf> {
    let roots = wine::Roots::current()?;
    wine::effective_prefix(&roots, prefs, text(game, "winePrefixPath"), Some(object_id))
}

/// How a library game runs through Wine, None for a Mac game.
#[cfg(target_os = "macos")]
pub(crate) fn game_wine(
    prefs: Option<&Map<String, Value>>,
    game: &Map<String, Value>,
) -> Option<mac_wine::GameWine> {
    let executable = text(Some(game), "executablePath")?;
    if !is_windows_executable(executable) {
        return None;
    }
    let tracked: Vec<String> = game
        .get("trackingExecutablePaths")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|path| path.as_str().filter(|p| !p.is_empty()).map(str::to_string))
        .collect();
    let prefix = game_prefix(prefs, Some(game), text(Some(game), "objectId")?)?;
    mac_wine::GameWine::new(executable, &tracked, &prefix)
}

/// Closes a Windows game on macOS; false for a Mac game. Another library
/// game running in the same prefix keeps running.
#[cfg(target_os = "macos")]
fn close_windows_game_on_macos(db: &Db, key: &str, game: &Value) -> bool {
    let prefs: Option<Map<String, Value>> = db.get(keys::USER_PREFERENCES);
    let Some(wine) = game
        .as_object()
        .and_then(|game| game_wine(prefs.as_ref(), game))
    else {
        return false;
    };
    let list = processes::list();
    let shared = db
        .entries::<Value>(keys::GAMES)
        .unwrap_or_default()
        .iter()
        .filter(|(other, _)| other != key)
        .filter_map(|(_, game)| game_wine(prefs.as_ref(), game.as_object()?))
        .any(|other| other.prefix == wine.prefix && other.running_program(&list).is_some());
    wine.close(!shared);
    true
}

struct LinuxExtras<'a> {
    use_mangohud: bool,
    use_gamemode: bool,
    overlay: Option<&'a overlay::Prepared>,
    helper_environment: &'a [(String, String)],
}

#[allow(clippy::option_option)]
/// umu-run first, then plain Wine. Some(pid) when one of them started (the
/// pid only for umu-run), None when both failed.
fn launch_windows_binary_on_linux(
    key: &str,
    object_id: &str,
    executable: &str,
    context: &Compatibility,
    launch_options: Option<&str>,
    extras: &LinuxExtras<'_>,
) -> Option<Option<u32>> {
    let LinuxExtras {
        use_mangohud,
        use_gamemode,
        overlay,
        helper_environment,
    } = *extras;
    umu_updater::check_for_updates();
    #[allow(unused_mut)]
    let mut umu_failure = "umu-run failed to launch the game".to_string();
    #[cfg(unix)]
    {
        let options = umu::LaunchOptions {
            wine_prefix: context.wine_prefix.clone(),
            proton_path: context.proton_path.clone(),
            game_id: Some(object_id.to_string()),
            launch_options: launch_options.map(str::to_string),
            use_mangohud,
            use_gamemode,
            proton_log: context.proton_log,
            status_key: Some(key.to_string()),
            preload: overlay.and_then(overlay::Prepared::preload),
            extra_env: overlay::launch_environment(overlay)
                .into_iter()
                .chain(helper_environment.iter().cloned())
                .collect(),
        };
        match umu::launch_executable(executable, &options) {
            Ok(pid) => {
                power_save::mark_compatibility_launch_started(key);
                return Some(Some(pid));
            }
            Err(error) => {
                log::error!("Failed to launch game with umu-run, falling back: {error}");
                if !error.is_empty() {
                    umu_failure = error;
                }
            }
        }
    }
    #[cfg(not(unix))]
    let _ = object_id;
    if launch_with_wine(
        executable,
        launch_options,
        &wrappers(use_gamemode, use_mangohud),
        context.wine_prefix.as_deref(),
        overlay,
        helper_environment,
    ) {
        launcher_status::report_umu(key, launcher_status::UmuStatus::Ready);
        power_save::mark_compatibility_launch_started(key);
        return Some(None);
    }
    launcher_status::report_umu(key, launcher_status::UmuStatus::Failed(umu_failure));
    None
}

/// Winetricks on the game's effective prefix (Linux).
pub fn open_game_winetricks(db: &Db, shop: &str, object_id: &str) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let key = format!("{shop}:{object_id}");
    let Some(game) = db.get_in::<Value>(keys::GAMES, &key) else {
        return false;
    };
    let prefs: Option<Value> = db.get(keys::USER_PREFERENCES);
    let prefix = wine::Roots::current().and_then(|roots| {
        wine::effective_prefix(
            &roots,
            prefs.as_ref().and_then(Value::as_object),
            text(game.as_object(), "winePrefixPath"),
            Some(object_id),
        )
    });
    let Some(prefix) = prefix else { return false };
    match tools::open_winetricks(&prefix) {
        Ok(()) => true,
        Err(error) => {
            log::error!("{error}");
            false
        }
    }
}

fn expected_game_prefix(db: &Db, game: &Value, object_id: &str) -> Option<String> {
    let prefs: Option<Value> = db.get(keys::USER_PREFERENCES);
    wine::Roots::current()
        .and_then(|roots| {
            wine::effective_prefix(
                &roots,
                prefs.as_ref().and_then(Value::as_object),
                text(game.as_object(), "winePrefixPath"),
                Some(object_id),
            )
        })
        .map(|prefix| {
            wine::resolve_prefix_path(&prefix.to_string_lossy(), &wine::home())
                .to_string_lossy()
                .into_owned()
        })
}

fn process_matches_prefix(process: &processes::ProcessInfo, expected: &str) -> bool {
    let paths = linux_match::PathCache::global();
    let matches = |value: &str| {
        linux_match::steam_compat_matches_prefix_cached(Some(value), Some(expected), paths)
            || linux_match::steam_compat_matches_prefix_cached(Some(expected), Some(value), paths)
    };
    process.env("STEAM_COMPAT_DATA_PATH").is_some_and(matches)
        || process.env("WINEPREFIX").is_some_and(matches)
        || process.wine_prefix_path.as_deref().is_some_and(matches)
}

fn process_prefix_unknown(process: &processes::ProcessInfo) -> bool {
    process.env("STEAM_COMPAT_DATA_PATH").is_none()
        && process.env("WINEPREFIX").is_none()
        && process.wine_prefix_path.is_none()
}

fn process_has_prefix_evidence(process: &processes::ProcessInfo) -> bool {
    process.env("STEAM_COMPAT_DATA_PATH").is_some()
        || process.env("WINEPREFIX").is_some()
        || process.wine_prefix_path.is_some()
}

/// Stops the processes running the game. Windows matches the executable
/// paths; Linux also takes processes in the game's folder, the AppImage, the
/// launched pid, and (for Windows executables) the Wine process in the
/// game's folder and prefix.
pub fn close_game(db: &Db, shop: &str, object_id: &str) {
    let key = format!("{shop}:{object_id}");
    let Some(game) = db.get_in::<Value>(keys::GAMES, &key) else {
        return;
    };
    #[cfg(target_os = "macos")]
    if close_windows_game_on_macos(db, &key, &game) {
        return;
    }
    let executable = game
        .get("executablePath")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let mut targets: Vec<String> = game
        .get("trackingExecutablePaths")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().filter(|s| !s.is_empty()).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if let Some(game_targets) =
        executable.and_then(|executable| windows_launcher_targets(&key, executable, &targets))
    {
        targets = game_targets;
    } else if let Some(executable) = executable
        && !executable.to_lowercase().ends_with(".bat")
        && !executable.to_lowercase().ends_with(".cmd")
    {
        targets.insert(0, executable.to_string());
    }
    let launched_pid = watcher::launched_pid(&key);
    let linux = cfg!(target_os = "linux");
    let list = processes::list();
    let target_paths: Vec<linux_match::ResolvedExecutable> = if linux {
        targets
            .iter()
            .map(|target| linux_match::ResolvedExecutable::new(target))
            .collect()
    } else {
        Vec::new()
    };
    let launched_target = if linux {
        executable.map(linux_match::ResolvedExecutable::new)
    } else {
        None
    };
    let mut strong = HashSet::new();
    if linux {
        for process in &list {
            if target_paths.iter().any(|target| {
                target.matches_raw_process(
                    process.exe.as_deref(),
                    process.env("APPIMAGE"),
                    process.pe_executable_path.as_deref(),
                )
            }) {
                strong.insert(process.pid);
            }
        }
        for pid in &strong {
            processes::kill(*pid);
        }
    }
    let home = if linux {
        linux_match::canonical_path(&wine::home().to_string_lossy()).to_lowercase()
    } else {
        String::new()
    };
    let references =
        |p: &processes::ProcessInfo, target: &linux_match::ResolvedExecutable, match_cwd: bool| {
            linux_match::process_references_executable_resolved(
                p.cwd.as_deref(),
                p.exe.as_deref(),
                p.env("APPIMAGE"),
                target,
                match_cwd,
            )
        };
    let raw_strong = strong.clone();
    let mut to_close: Vec<u32> = list
        .iter()
        .filter(|p| !raw_strong.contains(&p.pid))
        .filter(|p| {
            let strong_match = linux
                && target_paths.iter().any(|target| {
                    target.matches_raw_process(
                        p.exe.as_deref(),
                        p.env("APPIMAGE"),
                        p.pe_executable_path.as_deref(),
                    ) || target.matches_canonical_executable(p.exe.as_deref(), p.env("APPIMAGE"))
                        || p.pe_executable_path
                            .as_deref()
                            .is_some_and(|pe| target.references_pe(pe))
                });
            if strong_match {
                strong.insert(p.pid);
            }
            let matches_target = if linux {
                strong_match
                    || target_paths.iter().any(|target| {
                        let match_cwd = !target.is_broad_directory(home.as_str());
                        references(p, target, match_cwd)
                    })
            } else {
                targets
                    .iter()
                    .any(|target| p.exe.as_deref().is_some_and(|exe| same_path(exe, target)))
            };
            let launched = linux
                && Some(p.pid) == launched_pid
                && launched_target.as_ref().is_some_and(|target| {
                    target.matches_raw_process(
                        p.exe.as_deref(),
                        p.env("APPIMAGE"),
                        p.pe_executable_path.as_deref(),
                    ) || references(p, target, true)
                        || p.pe_executable_path
                            .as_deref()
                            .is_some_and(|pe| target.references_pe(pe))
                });
            matches_target || launched
        })
        .map(|p| p.pid)
        .collect();
    let matched_pids = || to_close.iter().chain(strong.iter());
    let has_prefix_evidence = matched_pids().any(|pid| {
        list.iter()
            .find(|process| process.pid == *pid)
            .is_some_and(process_has_prefix_evidence)
    });
    let expected_prefix = if linux && has_prefix_evidence {
        expected_game_prefix(db, &game, object_id)
            .map(|prefix| linux_match::PathCache::global().canonical_directory(&prefix))
    } else {
        None
    };
    let log_unproven = || {
        log::info!(
            "[ProcessWatcher] close prefix for {key} is not proven; keeping the conservative close set"
        );
    };
    if let Some(expected) = expected_prefix.as_deref() {
        let mut prefix_matches = HashMap::new();
        for pid in matched_pids() {
            if let Some(process) = list.iter().find(|process| process.pid == *pid) {
                prefix_matches.insert(*pid, process_matches_prefix(process, expected));
            }
        }
        let has_match = prefix_matches.values().any(|matches| *matches);
        if has_match {
            to_close.retain(|pid| {
                strong.contains(pid)
                    || Some(*pid) == launched_pid
                    || prefix_matches.get(pid).copied().unwrap_or(false)
                    || list
                        .iter()
                        .find(|process| process.pid == *pid)
                        .is_none_or(process_prefix_unknown)
            });
        } else {
            log_unproven();
        }
    } else if linux && has_prefix_evidence {
        log_unproven();
    }
    if to_close.is_empty() && strong.is_empty() && linux {
        let can_fallback = launched_target
            .as_ref()
            .is_none_or(|target| !target.is_broad_directory(home.as_str()));
        if can_fallback {
            let expected = expected_prefix.or_else(|| expected_game_prefix(db, &game, object_id));
            let linux_processes = processes::linux_processes(&list);
            if let Some(fallback) = linux_match::close_fallback(
                executable.unwrap_or_default(),
                expected.as_deref(),
                &linux_processes,
            ) {
                to_close.push(fallback.pid);
            }
        }
    }
    for pid in to_close {
        processes::kill(pid);
    }
}

fn windows_launcher_targets(
    key: &str,
    executable: &str,
    tracking: &[String],
) -> Option<Vec<String>> {
    if !cfg!(windows) {
        return None;
    }
    let path = Path::new(executable);
    let name = path.file_name()?.to_str()?;
    if !name.eq_ignore_ascii_case("Launcher.exe") {
        return None;
    }
    let targets = tracking
        .iter()
        .filter(|target| !same_path(target, executable))
        .cloned()
        .collect::<Vec<_>>();
    if !targets.is_empty() {
        return Some(targets);
    }
    if key == "steam:1174180"
        && let Some(parent) = path.parent()
    {
        return Some(vec![parent.join("RDR2.exe").to_string_lossy().into_owned()]);
    }
    None
}

/// Paths: case-insensitive on Windows, exact then parent-directory alias on
/// Linux, exact on macOS.
pub fn same_path(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else if cfg!(target_os = "linux") {
        linux_match::same_path_or_canonical(a, b)
    } else {
        a == b
    }
}
