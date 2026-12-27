//! Game installers of finished downloads and the Downloads page's executable
//! picker: running an installer and tracking it, finding the executable it
//! installed (polled for, rechecked, and recovered after a restart), and
//! setting a game's executable.
//!
//! The blocking parts run on worker threads with the database and the API
//! client captured on the UI thread; results come back through
//! `ui_thread::invoke`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use gpui::App;
use hydra_core::api::HydraApi;
use hydra_core::library_actions;
use hydra_db::{Db, keys};
use hydra_downloads::installer;
use hydra_downloads::layout;
use serde_json::{Map, Value, json};

use crate::app::{self, tr, tr_with};
use crate::components::toast;
use crate::{shell, ui_thread};

const UAC_DECLINED_EXIT_CODE: i32 = 1223;
const SUCCESS_EXIT_CODES: [i32; 3] = [0, 1641, 3010];
#[cfg(windows)]
const INSTALLER_STARTED_MARKER: &str = "HYDRA_INSTALLER_STARTED";
#[cfg(windows)]
const INSTALLER_EXIT_MARKER: &str = "HYDRA_INSTALLER_EXIT=";
/// An installer that exits this soon without an executable found gets no
/// toast.
const QUICK_INSTALLER_EXIT_MS: i64 = 15_000;
/// How long a tracked installer counts as running before it can be
/// launched again.
const MAX_INSTALLER_TRACKING: Duration = Duration::from_secs(2 * 60 * 60);
/// How often and how long the installed executable is polled for.
const POLL_INTERVAL: Duration = Duration::from_secs(30);
const POLL_DURATION_MS: i64 = 10 * 60_000;
/// The gap between rechecks, and how long after the launch they happen.
const RECHECK_INTERVAL_MS: i64 = 30_000;
const RECHECK_MAX_AGE_MS: i64 = 24 * 60 * 60_000;

/// The PowerShell that starts an installer with `runas` and waits for it.
#[cfg(windows)]
const ELEVATED_INSTALLER_COMMAND: &str = "$ErrorActionPreference = 'Stop'; try {; $info = New-Object System.Diagnostics.ProcessStartInfo; $info.FileName = $env:HYDRA_INSTALLER_PATH; $info.WorkingDirectory = [System.IO.Path]::GetDirectoryName($env:HYDRA_INSTALLER_PATH); $info.Verb = 'runas'; $info.UseShellExecute = $true; $installer = [System.Diagnostics.Process]::Start($info); Write-Output 'HYDRA_INSTALLER_STARTED'; if ($installer) { $installer.WaitForExit(); Write-Output ('HYDRA_INSTALLER_EXIT=' + $installer.ExitCode) }; } catch {; $failure = $_.Exception.GetBaseException(); if ($failure.NativeErrorCode -eq 1223) { Write-Output 'HYDRA_INSTALLER_EXIT=1223' } else { Write-Output $failure.Message }; }";

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The installers being launched or tracked, by game: their start time.
static RUNNING: Mutex<Option<HashMap<String, i64>>> = Mutex::new(None);
/// The installer runs Hydra is watching, by game: their start time.
static LIVE: Mutex<Option<HashMap<String, i64>>> = Mutex::new(None);
/// The stop flag of each game's poll.
static POLLERS: Mutex<Option<HashMap<String, Arc<AtomicBool>>>> = Mutex::new(None);
/// When each game was last rechecked.
static LAST_RECHECK: Mutex<Option<HashMap<String, i64>>> = Mutex::new(None);

fn release_running(key: &str, started_at: i64) {
    let mut running = lock(&RUNNING);
    let running = running.get_or_insert_with(HashMap::new);
    if running.get(key) == Some(&started_at) {
        running.remove(key);
    }
}

fn end_installer_run(key: &str, started_at: i64) {
    let mut live = lock(&LIVE);
    let live = live.get_or_insert_with(HashMap::new);
    if live.get(key) == Some(&started_at) {
        live.remove(key);
    }
}

fn is_installer_run_live(key: &str) -> bool {
    lock(&LIVE).as_ref().is_some_and(|l| l.contains_key(key))
}

fn stop_polling(key: &str) {
    if let Some(stop) = lock(&POLLERS).get_or_insert_with(HashMap::new).remove(key) {
        stop.store(true, Ordering::SeqCst);
    }
}

fn is_polling(key: &str) -> bool {
    lock(&POLLERS).as_ref().is_some_and(|p| p.contains_key(key))
}

fn is_successful_exit(code: Option<i32>) -> bool {
    code.is_some_and(|c| SUCCESS_EXIT_CODES.contains(&c))
}

fn describe_exit(code: Option<i32>) -> String {
    match code {
        Some(0) => "completed".into(),
        Some(c) if is_successful_exit(Some(c)) => {
            format!("completed and asked for a restart (exit code {c})")
        }
        Some(UAC_DECLINED_EXIT_CODE) => "UAC prompt declined".into(),
        None => "terminated without an exit code".into(),
        Some(c) => format!("cancelled or failed with exit code {c}"),
    }
}

/// The handles a worker needs (captured on the UI thread).
#[derive(Clone)]
pub struct Handles {
    db: Arc<Db>,
    api: Arc<HydraApi>,
}

impl Handles {
    pub fn current() -> Self {
        Handles {
            db: app::db(),
            api: app::api(),
        }
    }
}

/// The game's effective Wine prefix (none on Windows).
fn wine_prefix(db: &Db, game: Option<&Map<String, Value>>, object_id: &str) -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    let prefs: Option<Map<String, Value>> = db.get(keys::USER_PREFERENCES);
    let roots = hydra_launch::wine::Roots::current()?;
    hydra_launch::wine::effective_prefix(
        &roots,
        prefs.as_ref(),
        game.and_then(|g| g.get("winePrefixPath"))
            .and_then(Value::as_str),
        Some(object_id),
    )
}

/// Merge the installer fields into the download.
fn update_installer_state(db: &Db, key: &str, state: &[(&str, Value)]) {
    let Some(mut download) = layout::get(db, key) else {
        return;
    };
    for (field, value) in state {
        download.insert((*field).to_string(), value.clone());
    }
    layout::put(db, &download);
    ui_thread::invoke(super::downloads::touch);
}

// ---- one installer run ----------------------------------------------------

struct Run {
    handles: Handles,
    shop: String,
    object_id: String,
    key: String,
    started_at: i64,
    wine_prefix: Option<PathBuf>,
    /// The run has ended (its first end wins).
    finished: AtomicBool,
    /// The launch state is in the record.
    recorded: Mutex<bool>,
    recorded_changed: Condvar,
}

impl Run {
    fn mark_recorded(&self) {
        *lock(&self.recorded) = true;
        self.recorded_changed.notify_all();
    }

    fn wait_recorded(&self) {
        let mut recorded = lock(&self.recorded);
        while !*recorded {
            recorded = self
                .recorded_changed
                .wait(recorded)
                .unwrap_or_else(|e| e.into_inner());
        }
    }

    /// The first end of the run wins; its callback runs once the launch
    /// state is in the record.
    fn after_launch_recorded(self: &Arc<Self>, callback: impl FnOnce(&Run) + Send + 'static) {
        if self.finished.swap(true, Ordering::SeqCst) {
            return;
        }
        release_running(&self.key, self.started_at);
        end_installer_run(&self.key, self.started_at);
        let run = self.clone();
        std::thread::spawn(move || {
            run.wait_recorded();
            callback(&run);
        });
    }

    fn on_exit(self: &Arc<Self>, code: Option<i32>) {
        self.after_launch_recorded(move |run| handle_installer_exit(run, code));
    }

    #[cfg(windows)]
    fn on_cancel(self: &Arc<Self>) {
        self.after_launch_recorded(|run| {
            update_installer_state(
                &run.handles.db,
                &run.key,
                &[
                    ("installerLaunched", json!(false)),
                    ("installerRunning", json!(false)),
                ],
            )
        });
    }

    #[cfg(windows)]
    fn on_untracked_launch(self: &Arc<Self>) {
        self.after_launch_recorded(|run| {
            update_installer_state(
                &run.handles.db,
                &run.key,
                &[
                    ("installerLaunched", json!(true)),
                    ("installerRunning", json!(false)),
                ],
            )
        });
    }
}

/// The installer exited: back to Install on a failure, else the installed
/// executable is looked for (and polled for while it isn't found).
fn handle_installer_exit(run: &Run, code: Option<i32>) {
    let object_id = &run.object_id;
    log::info!(
        "[GameInstaller] Installer for {object_id} {}",
        describe_exit(code)
    );
    let db = &run.handles.db;
    let current = layout::get(db, &run.key)
        .and_then(|d| d.get("installerStartedAt").and_then(Value::as_i64))
        == Some(run.started_at);
    if !current {
        log::info!("[GameInstaller] Ignoring the exit of an older installer run for {object_id}");
        return;
    }
    stop_polling(&run.key);
    if !is_successful_exit(code) {
        log::info!("[GameInstaller] Reset {object_id} back to Install");
        update_installer_state(
            db,
            &run.key,
            &[
                ("installerRunning", json!(false)),
                ("installerLaunched", json!(false)),
            ],
        );
        return;
    }
    let found = installer::search_and_bind_installed_executable(
        db,
        &run.handles.api,
        &run.shop,
        object_id,
        run.started_at,
        run.wine_prefix.as_deref(),
    );
    let exited_quickly = now_ms() - run.started_at < QUICK_INSTALLER_EXIT_MS;
    if found {
        log::info!("[GameInstaller] Found the installed executable for {object_id}");
    } else {
        log::info!(
            "[GameInstaller] No installed executable found for {object_id} yet, polling for it"
        );
    }
    update_installer_state(db, &run.key, &[("installerRunning", json!(false))]);
    if !found {
        start_polling(
            run.handles.clone(),
            &run.shop,
            object_id,
            run.started_at,
            run.wine_prefix.clone(),
        );
    }
    ui_thread::invoke(shell::reload_library);
    if !found && exited_quickly {
        return;
    }
    ui_thread::invoke(move |cx| installer_closed(found, cx));
}

/// The installer closed: a toast says what it left behind.
fn installer_closed(executable_found: bool, cx: &mut App) {
    shell::reload_library(cx);
    if executable_found {
        toast::show(
            toast::Kind::Success,
            tr("downloads.game_installed_title"),
            Some(tr("downloads.game_installed_description")),
            toast::DEFAULT_MS,
            cx,
        );
    } else {
        toast::show(
            toast::Kind::Warning,
            tr("downloads.installed_game_not_found_title"),
            Some(tr("downloads.installed_game_not_found_description")),
            toast::DEFAULT_MS,
            cx,
        );
    }
}

/// Every 30 s for 10 minutes, while the download still waits for the
/// installed game.
fn start_polling(
    handles: Handles,
    shop: &str,
    object_id: &str,
    started_at: i64,
    wine_prefix: Option<PathBuf>,
) {
    let key = keys::game(shop, object_id);
    stop_polling(&key);
    let stop = Arc::new(AtomicBool::new(false));
    lock(&POLLERS)
        .get_or_insert_with(HashMap::new)
        .insert(key.clone(), stop.clone());
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let deadline = now_ms() + POLL_DURATION_MS;
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(POLL_INTERVAL);
            if stop.load(Ordering::SeqCst) {
                return;
            }
            let finish = || {
                let mut pollers = lock(&POLLERS);
                let pollers = pollers.get_or_insert_with(HashMap::new);
                if pollers.get(&key).is_some_and(|s| Arc::ptr_eq(s, &stop)) {
                    pollers.remove(&key);
                }
            };
            if now_ms() > deadline {
                return finish();
            }
            // still waiting for the install
            let download = layout::get(&handles.db, &key);
            let game: Option<Map<String, Value>> = handles.db.get_in(keys::GAMES, &key);
            let waiting = download.as_ref().is_some_and(|d| {
                d.get("installerLaunched").and_then(Value::as_bool) == Some(true)
                    && d.get("installerRunning").and_then(Value::as_bool) != Some(true)
                    && d.get("installerStartedAt").and_then(Value::as_i64) == Some(started_at)
            }) && !has_executable(game.as_ref());
            if !waiting {
                return finish();
            }
            if installer::search_and_bind_installed_executable(
                &handles.db,
                &handles.api,
                &shop,
                &object_id,
                started_at,
                wine_prefix.as_deref(),
            ) {
                finish();
                log::info!(
                    "[GameInstaller] Found the installed executable for {object_id} while polling"
                );
                ui_thread::invoke(|cx| installer_closed(true, cx));
                return;
            }
        }
    });
}

fn has_executable(game: Option<&Map<String, Value>>) -> bool {
    game.and_then(|g| g.get("executablePath"))
        .and_then(Value::as_str)
        .is_some_and(|p| !p.is_empty())
}

// ---- launching the installer ---------------------------------------------

/// Open `path` with its default app, checked. Linux waits for xdg-open's
/// exit: a file nothing can open (an installer with neither umu-run nor
/// Wine) fails there, which `components::binary_not_found` reports.
fn open_path_and_check(path: &Path) -> bool {
    if hydra_core::test_mode::block("open path (installer)") {
        let _ = path;
        return true;
    }
    #[cfg(windows)]
    {
        hydra_core::process::command("explorer")
            .arg(path)
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        let mut command = hydra_core::process::command(if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        });
        command
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(dir) = path.parent() {
            command.current_dir(dir);
        }
        command.status().is_ok_and(|status| status.success())
    }
}

/// Open `path` with its default app, without waiting for the answer.
pub(crate) fn open_path(path: &Path) {
    let path = path.to_path_buf();
    std::thread::spawn(move || open_path_and_check(&path));
}

/// `path`, selected in the file manager.
fn show_item_in_folder(path: &Path) {
    crate::game::options::reveal(path);
}

#[cfg(windows)]
fn read_installer_exit_code(output: &str) -> Option<i32> {
    output
        .lines()
        .find_map(|line| line.trim_end().strip_prefix(INSTALLER_EXIT_MARKER))
        .and_then(|code| code.trim().parse().ok())
}

/// The elevated launch's PowerShell exited: the installer's exit code, else
/// an untracked launch, else the installer opened as a file.
#[cfg(windows)]
fn handle_elevated_exit(run: &Arc<Run>, code: Option<i32>, output: &str, path: &Path) {
    log::info!(
        "[GameInstaller] PowerShell exited with code {code:?}: {}",
        if output.is_empty() {
            "no output"
        } else {
            output
        }
    );
    if let Some(installer_code) = read_installer_exit_code(output) {
        return run.on_exit(Some(installer_code));
    }
    if output
        .lines()
        .any(|l| l.trim_end() == INSTALLER_STARTED_MARKER)
    {
        log::info!(
            "[GameInstaller] Started {} with elevation but could not wait for it",
            path.display()
        );
        return run.on_untracked_launch();
    }
    log::error!("Failed to launch game installer with elevation");
    if open_path_and_check(path) {
        log::info!("[GameInstaller] Opened {} untracked", path.display());
        return run.on_untracked_launch();
    }
    log::error!("[GameInstaller] Could not open {}", path.display());
    run.on_cancel();
}

/// (launched, tracked)
type LaunchResult = (bool, bool);

fn tracked_launch(path: &Path, method: &str) -> LaunchResult {
    log::info!("[GameInstaller] Launched {} {method}", path.display());
    (true, true)
}

fn open_untracked(path: &Path) -> LaunchResult {
    let launched = open_path_and_check(path);
    if launched {
        log::info!("[GameInstaller] Opened {} untracked", path.display());
    } else {
        log::error!("[GameInstaller] Could not open {}", path.display());
    }
    (launched, false)
}

/// Spawn `command`; `on_exit` runs once the process closes.
fn spawn_tracked(
    mut command: Command,
    on_exit: impl FnOnce(Option<i32>) + Send + 'static,
) -> std::io::Result<()> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command.spawn()?;
    std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code());
        on_exit(code);
    });
    Ok(())
}

#[cfg(windows)]
fn execute_installer(path: &Path, run: &Arc<Run>) -> LaunchResult {
    if hydra_core::test_mode::block("installer run") {
        let _ = (path, run);
        return (false, false);
    }
    use std::os::windows::process::CommandExt;
    /// DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    const DETACHED: u32 = 0x0000_0008 | 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut direct = hydra_core::process::command(path);
    direct.creation_flags(DETACHED);
    if let Some(dir) = path.parent() {
        direct.current_dir(dir);
    }
    let exit_run = run.clone();
    let error = match spawn_tracked(direct, move |code| exit_run.on_exit(code)) {
        Ok(()) => return tracked_launch(path, "directly"),
        Err(error) => error,
    };
    let elevation_required = error.kind() == std::io::ErrorKind::PermissionDenied
        || matches!(error.raw_os_error(), Some(740 | 5));
    if elevation_required {
        log::info!(
            "[GameInstaller] {} needs elevation: {error}",
            path.display()
        );
    } else {
        log::error!("Failed to execute game installer directly: {error}");
    }
    // elevation required or access denied (740, 5), and any other error
    // that isn't a missing or invalid file
    let elevate = elevation_required
        || !matches!(
            error.kind(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidInput
        );
    if elevate {
        let mut elevated = hydra_core::process::command("powershell.exe");
        elevated
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                ELEVATED_INSTALLER_COMMAND,
            ])
            .env("HYDRA_INSTALLER_PATH", path)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        match elevated.spawn() {
            Ok(child) => {
                let (run, path_owned) = (run.clone(), path.to_path_buf());
                std::thread::spawn(move || {
                    let (code, output) = match child.wait_with_output() {
                        Ok(out) => (
                            out.status.code(),
                            format!(
                                "{}{}",
                                String::from_utf8_lossy(&out.stdout),
                                String::from_utf8_lossy(&out.stderr)
                            )
                            .trim()
                            .to_string(),
                        ),
                        Err(_) => (None, String::new()),
                    };
                    handle_elevated_exit(&run, code, &output, &path_owned);
                });
                return tracked_launch(path, "with elevation");
            }
            Err(error) => log::error!("Failed to execute game installer with elevation: {error}"),
        }
    }
    open_untracked(path)
}

#[cfg(target_os = "linux")]
fn execute_installer(
    path: &Path,
    run: &Arc<Run>,
    proton_path: Option<PathBuf>,
    proton_log: bool,
) -> LaunchResult {
    if hydra_core::test_mode::block("installer run") {
        let _ = (path, run);
        return (false, false);
    }
    let options = hydra_launch::umu::LaunchOptions {
        wine_prefix: run.wine_prefix.clone(),
        proton_path,
        game_id: Some(run.object_id.clone()),
        proton_log,
        ..Default::default()
    };
    let exit_run = run.clone();
    let on_exit: hydra_launch::umu::OnExit = Box::new(move |code| exit_run.on_exit(code));
    match hydra_launch::umu::launch_executable_observed(
        &path.to_string_lossy(),
        &options,
        Some(on_exit),
    ) {
        Ok(_) => return tracked_launch(path, "with umu-run"),
        Err(early) if early.failure_message.is_none() => {
            log::info!(
                "[GameInstaller] Installer exited early under umu-run: {}",
                early.message
            );
            run.on_exit(early.code);
            return tracked_launch(path, "with umu-run");
        }
        Err(error) => {
            log::error!(
                "Failed to execute game installer with umu-run: {}",
                error.message
            )
        }
    }
    let mut wine = hydra_core::process::command("wine");
    wine.arg(path);
    if let Some(dir) = path.parent() {
        wine.current_dir(dir);
    }
    if let Some(prefix) = &run.wine_prefix {
        wine.env("WINEPREFIX", prefix);
    }
    let exit_run = run.clone();
    match spawn_tracked(wine, move |code| exit_run.on_exit(code)) {
        Ok(()) => tracked_launch(path, "with wine"),
        Err(error) => {
            log::error!("Failed to execute game installer with wine: {error}");
            open_untracked(path)
        }
    }
}

/// The installer runs in the game's own prefix.
#[cfg(target_os = "macos")]
fn execute_installer(
    path: &Path,
    run: &Arc<Run>,
    settings: hydra_launch::mac_wine::Settings,
) -> (bool, bool) {
    use hydra_launch::mac_wine;
    let Some(prefix) = run.wine_prefix.as_deref() else {
        return (false, false);
    };
    let exit_run = run.clone();
    let started = mac_wine::install(
        &mac_wine::Program {
            key: &run.key,
            executable: path,
            prefix,
            launch_options: None,
            settings,
        },
        move |code| exit_run.on_exit(code),
    );
    match started {
        Ok(_) => tracked_launch(path, "with Wine"),
        Err(error) => {
            log::error!("Failed to execute game installer: {error}");
            (false, false)
        }
    }
}

/// The installer runs (tracked when Hydra can wait for it); a folder
/// without one opens instead. Returns whether something was
/// opened.
pub(crate) fn open_game_installer(handles: Handles, shop: &str, object_id: &str) -> bool {
    let key = keys::game(shop, object_id);
    let db = handles.db.clone();
    let download = layout::get(&db, &key);
    let game: Option<Map<String, Value>> = db.get_in(keys::GAMES, &key);
    let prefix = wine_prefix(&db, game.as_ref(), object_id);
    let Some(game_path) = download
        .as_ref()
        .and_then(installer::download_folder_path)
        .filter(|p| p.exists())
    else {
        return true;
    };
    if game_path.is_file() {
        show_item_in_folder(&game_path);
        return true;
    }
    let already = lock(&RUNNING)
        .get_or_insert_with(HashMap::new)
        .contains_key(&key)
        || download
            .as_ref()
            .and_then(|d| d.get("installerRunning"))
            .and_then(Value::as_bool)
            == Some(true);
    if already {
        log::info!("[GameInstaller] Installer for {object_id} is already running");
        return true;
    }
    let started_at = now_ms();
    lock(&RUNNING)
        .get_or_insert_with(HashMap::new)
        .insert(key.clone(), started_at);
    stop_polling(&key);
    let Some(installer_path) = installer::find_download_installer(download.as_ref()) else {
        release_running(&key, started_at);
        open_path(&game_path);
        return true;
    };
    // macOS: a message instead, and the Install button stays as it was
    let program = installer_path.to_string_lossy();
    // the first one downloads Wine: the game's launcher window shows how far
    let downloads = hydra_launch::needs_download(&program);
    if downloads {
        let (shop, object_id) = (shop.to_string(), object_id.to_string());
        ui_thread::invoke(move |cx| crate::game_launcher::open(&shop, &object_id, cx));
    }
    let unsupported = hydra_launch::unsupported(&key, &program);
    if downloads {
        ui_thread::invoke(crate::game_launcher::close);
    }
    if let Some(reason) = unsupported {
        release_running(&key, started_at);
        ui_thread::invoke(move |cx| super::games::show_unsupported(reason, cx));
        return true;
    }
    let run = Arc::new(Run {
        handles,
        shop: shop.to_string(),
        object_id: object_id.to_string(),
        key: key.clone(),
        started_at,
        wine_prefix: prefix,
        finished: AtomicBool::new(false),
        recorded: Mutex::new(false),
        recorded_changed: Condvar::new(),
    });
    #[cfg(windows)]
    let (launched, tracked) = execute_installer(&installer_path, &run);
    #[cfg(target_os = "linux")]
    let (launched, tracked) = execute_installer(
        &installer_path,
        &run,
        game.as_ref()
            .and_then(|g| g.get("protonPath"))
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty())
            .map(PathBuf::from),
        hydra_launch::proton_log_enabled(
            game.as_ref(),
            db.get::<Map<String, Value>>(keys::USER_PREFERENCES)
                .as_ref(),
        ),
    );
    #[cfg(target_os = "macos")]
    let (launched, tracked) = {
        let settings = hydra_launch::mac_wine::Settings::of(
            game.as_ref(),
            db.get::<Map<String, Value>>(keys::USER_PREFERENCES)
                .as_ref(),
        );
        execute_installer(&installer_path, &run, settings)
    };
    if !launched || !tracked {
        release_running(&key, started_at);
    }
    if launched && tracked && !run.finished.load(Ordering::SeqCst) {
        lock(&LIVE)
            .get_or_insert_with(HashMap::new)
            .insert(key.clone(), started_at);
        let run = run.clone();
        std::thread::spawn(move || {
            let step = Duration::from_secs(30);
            let mut waited = Duration::ZERO;
            while waited < MAX_INSTALLER_TRACKING {
                std::thread::sleep(step);
                waited += step;
                if run.finished.load(Ordering::SeqCst) {
                    return;
                }
            }
            log::info!(
                "[GameInstaller] Installer for {} is still open after two hours, allowing it to be relaunched",
                run.object_id
            );
            release_running(&run.key, run.started_at);
            run.wait_recorded();
            update_installer_state(
                &run.handles.db,
                &run.key,
                &[("installerRunning", json!(false))],
            );
        });
    }
    if launched {
        let running = tracked && !run.finished.load(Ordering::SeqCst);
        update_installer_state(
            &db,
            &key,
            &[
                ("installerLaunched", json!(true)),
                ("installerRunning", json!(running)),
                ("installerStartedAt", json!(started_at)),
                ("installerPath", json!(installer_path.to_string_lossy())),
            ],
        );
    }
    run.mark_recorded();
    launched
}

/// The hero's Install: the installer, its failure toast, then the library.
pub fn open(shop: &str, object_id: &str, cx: &mut App) {
    open_then(shop, object_id, false, cx);
}

/// The Downloads page's Install: the installer, then the binary-not-found
/// modal on Linux or the failure toast elsewhere.
pub fn open_from_downloads(shop: &str, object_id: &str, cx: &mut App) {
    open_then(shop, object_id, true, cx);
}

fn open_then(shop: &str, object_id: &str, binary_not_found: bool, _cx: &mut App) {
    let handles = Handles::current();
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    ui_thread::spawn(
        "open-game-installer",
        move || open_game_installer(handles, &shop, &object_id),
        move |launched, cx| {
            if !launched && binary_not_found && cfg!(target_os = "linux") {
                crate::components::binary_not_found::show(cx);
            } else if !launched {
                toast::error(tr("downloads.installer_launch_failed"), cx);
            }
            shell::reload_library(cx);
            super::downloads::touch(cx);
        },
    );
}

/// Whether the download has an installer (blocking).
pub fn has_installer(handles: &Handles, shop: &str, object_id: &str) -> bool {
    installer::has_game_installer(&handles.db, shop, object_id)
}

/// Look for the installed executable again (blocking): a launched installer
/// that Hydra lost track of may have put the game somewhere since.
pub fn recheck_installed_executable(handles: &Handles, shop: &str, object_id: &str) -> bool {
    let key = keys::game(shop, object_id);
    let download = layout::get(&handles.db, &key);
    let game: Option<Map<String, Value>> = handles.db.get_in(keys::GAMES, &key);
    let Some(download) = download else {
        return false;
    };
    let started_at = download.get("installerStartedAt").and_then(Value::as_i64);
    if download.get("installerLaunched").and_then(Value::as_bool) != Some(true)
        || download.get("installerRunning").and_then(Value::as_bool) == Some(true)
        || started_at.is_none_or(|at| now_ms() - at > RECHECK_MAX_AGE_MS)
        || has_executable(game.as_ref())
        || is_polling(&key)
        || is_installer_run_live(&key)
    {
        return false;
    }
    let now = now_ms();
    {
        let mut last = lock(&LAST_RECHECK);
        let last = last.get_or_insert_with(HashMap::new);
        if now - last.get(&key).copied().unwrap_or(0) < RECHECK_INTERVAL_MS {
            return false;
        }
        last.insert(key.clone(), now);
    }
    let found = installer::search_and_bind_installed_executable(
        &handles.db,
        &handles.api,
        shop,
        object_id,
        started_at.unwrap_or_default(),
        wine_prefix(&handles.db, game.as_ref(), object_id).as_deref(),
    );
    if found {
        lock(&LAST_RECHECK)
            .get_or_insert_with(HashMap::new)
            .remove(&key);
        log::info!(
            "[GameInstaller] Found the installed executable for {object_id} on a later check"
        );
        ui_thread::invoke(shell::reload_library);
    }
    found
}

/// The download folder, selected in the file manager.
pub fn open_installer_path(shop: &str, object_id: &str) {
    let Some(download) = layout::get(&app::db(), &keys::game(shop, object_id)) else {
        return;
    };
    if download
        .get("downloadPath")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        return;
    }
    if let Some(path) = installer::download_folder_path(&download) {
        std::thread::spawn(move || show_item_in_folder(&path));
    }
}

// ---- the executable picker -------------------------------------------------

/// Where the picker starts: the download folder, unless an installer ran.
pub(crate) fn executable_picker_path(db: &Db, shop: &str, object_id: &str) -> Option<PathBuf> {
    let download = layout::get(db, &keys::game(shop, object_id))?;
    if download.get("installerLaunched").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    installer::download_folder_path(&download).filter(|p| p.is_dir())
}

/// Pick the executable (from the download folder, else the downloads path),
/// refuse one another game uses, then `update_executable_path`.
pub fn pick_executable(shop: &str, object_id: &str, _cx: &mut App) {
    let db = app::db();
    let prefs = super::prefs::get();
    let downloads_path = prefs
        .get("downloadsPath")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(super::prefs::default_downloads_path()));
    let label = tr("game_details.game_executable").to_string();
    let all_files = tr("game_details.all_files").to_string();
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let (worker_shop, worker_id) = (shop.clone(), object_id.clone());
    ui_thread::spawn(
        "pick-game-executable",
        move || {
            // HYDRA_DEV_PICK_FILE answers the dialog in scripted runs
            if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                return Some(path.to_string_lossy().into_owned());
            }
            let start =
                executable_picker_path(&db, &worker_shop, &worker_id).unwrap_or(downloads_path);
            let mut dialog = super::file_dialog::FileDialog::new();
            // the executable types per platform
            dialog = if cfg!(windows) {
                dialog.add_filter(&label, &["exe", "lnk", "bat", "cmd"])
            } else if cfg!(target_os = "linux") {
                dialog
                    .add_filter(
                        &label,
                        &[
                            "exe", "lnk", "bat", "cmd", "AppImage", "sh", "x86_64", "x86", "run",
                        ],
                    )
                    .add_filter(&all_files, &["*"])
            } else {
                dialog.add_filter(&label, &["app", "exe"])
            };
            dialog
                .set_directory(start)
                .pick_file()
                .map(|p| p.to_string_lossy().into_owned())
        },
        move |picked, cx| {
            let Some(path) = picked else { return };
            // another game already uses it
            let key = keys::game(&shop, &object_id);
            let in_use = app::db()
                .entries::<Value>(keys::GAMES)
                .unwrap_or_default()
                .into_iter()
                .find(|(other, game)| {
                    *other != key
                        && game.get("executablePath").and_then(Value::as_str) == Some(path.as_str())
                });
            if let Some((_, game)) = in_use {
                let title = game
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                toast::error(
                    tr_with(
                        "game_details.executable_path_in_use",
                        &[("game", title.as_str().into())],
                    ),
                    cx,
                );
                return;
            }
            update_executable_path(&shop, &object_id, Some(path), cx, |_| {});
        },
    );
}

/// A `.lnk` stands for its target (read on a worker), then the record, the
/// cloud save sync when the path changed, the achievement files, and the
/// installed size from the game root in the background. `None` clears the
/// executable. `done` runs once the record is written (the game options
/// redraw then).
pub fn update_executable_path(
    shop: &str,
    object_id: &str,
    path: Option<String>,
    cx: &mut App,
    done: impl FnOnce(&mut App) + 'static,
) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let Some(path) = path else {
        apply_executable_path(&shop, &object_id, None, cx);
        // never inside the caller's update: the game page's Clear button
        // calls this from its own listener and `done` updates that page
        cx.defer(done);
        return;
    };
    ui_thread::spawn_local(
        cx,
        move || crate::game::option_actions::parse_executable_path(Path::new(&path)),
        move |parsed, cx| {
            apply_executable_path(&shop, &object_id, Some(parsed), cx);
            done(cx);
        },
    );
}

fn apply_executable_path(shop: &str, object_id: &str, path: Option<String>, cx: &mut App) {
    let key = keys::game(shop, object_id);
    let db = app::db();
    let previous: Option<Map<String, Value>> = db.get_in(keys::GAMES, &key);
    let environment_changed = path.as_deref().is_some_and(|parsed| {
        previous
            .as_ref()
            .and_then(|g| g.get("executablePath"))
            .and_then(Value::as_str)
            != Some(parsed)
    });
    let _ = library_actions::update_game_record(&db, &key, |game| {
        let changed = game.get("executablePath").and_then(Value::as_str) != path.as_deref();
        if changed {
            game.insert(
                "executablePath".into(),
                path.as_ref().map_or(Value::Null, |p| json!(p)),
            );
            game.insert(
                "executablePathUpdatedAt".into(),
                if path.is_some() {
                    json!(library_actions::now_iso())
                } else {
                    Value::Null
                },
            );
        }
        match &path {
            Some(p) => {
                game.insert(library_actions::MANUAL_EXECUTABLE_PATH.into(), json!(p));
            }
            None => {
                game.remove(library_actions::MANUAL_EXECUTABLE_PATH);
                game.insert("installedSizeInBytes".into(), Value::Null);
            }
        }
    });
    if environment_changed {
        super::cloud_saves::sync_environment_changed(shop, object_id);
    }
    if let Some(parsed) = path {
        // the game's achievement files are synced
        super::achievements::on_game_opened(&key);
        // the game root's size, stored if the path is still the same
        std::thread::spawn(move || {
            let Some(root) = hydra_cloud_save::game_root::find_game_root_from_exe(&parsed) else {
                log::warn!("Could not determine game root for: {parsed}");
                return;
            };
            log::info!("Game root detected: {root} (exe: {parsed})");
            let size = hydra_downloads::extraction::directory_size(Path::new(&root));
            let _ = library_actions::update_game_record(&db, &key, |game| {
                if game.get("executablePath").and_then(Value::as_str) == Some(parsed.as_str()) {
                    game.insert("installedSizeInBytes".into(), json!(size));
                }
            });
            ui_thread::invoke(shell::reload_library);
        });
    }
    shell::reload_library(cx);
}

// ---- installers interrupted by a restart -----------------------------------

const RECOVERY_POLL_INTERVAL: Duration = Duration::from_secs(15);
const RECOVERY_MAX_DURATION_MS: i64 = 6 * 60 * 60_000;
const RECOVERY_FIRST_CHECK_DELAY: Duration = Duration::from_secs(10);

fn is_installer_process_alive(installer_path: &str) -> bool {
    hydra_launch::processes::list().iter().any(|p| {
        installer::is_installer_process(
            p.exe.as_deref(),
            &p.name,
            p.pe_executable_path.as_deref(),
            installer_path,
        )
    })
}

/// The installer that ran while Hydra was closed is gone; bind what it
/// installed, else back to Install (or Select executable when the
/// catalogue can't tell what to look for).
fn settle_interrupted_install(handles: &Handles, download: &Map<String, Value>) {
    let text = |field: &str| {
        download
            .get(field)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let (shop, object_id) = (text("shop"), text("objectId"));
    let key = keys::game(&shop, &object_id);
    let started_at = download
        .get("installerStartedAt")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let game: Option<Map<String, Value>> = handles.db.get_in(keys::GAMES, &key);
    let can_detect_install =
        hydra_core::executables::fetch_game(&handles.api, &shop, &object_id).is_some();
    let found = installer::search_and_bind_installed_executable(
        &handles.db,
        &handles.api,
        &shop,
        &object_id,
        started_at,
        wine_prefix(&handles.db, game.as_ref(), &object_id).as_deref(),
    );
    if found {
        log::info!(
            "[GameInstaller] Found the executable for {object_id} after an interrupted install"
        );
    } else if can_detect_install {
        log::info!(
            "[GameInstaller] Interrupted install for {object_id} left no executable, back to Install"
        );
    } else {
        log::info!(
            "[GameInstaller] Cannot detect the install for {object_id}, leaving it on Select executable"
        );
    }
    update_installer_state(
        &handles.db,
        &key,
        &[
            ("installerRunning", json!(false)),
            ("installerLaunched", json!(found || !can_detect_install)),
        ],
    );
    // the library reloads, and the installer-closed toast shows when found
    ui_thread::invoke(move |cx| {
        if found {
            installer_closed(true, cx);
        } else {
            shell::reload_library(cx);
        }
    });
}

/// The first check after 10 s, then every 15 s, until the installer is gone
/// or 6 hours have passed.
fn watch_interrupted_install(handles: Handles, download: Map<String, Value>) {
    let object_id = download
        .get("objectId")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let key = keys::game(
        download
            .get("shop")
            .and_then(Value::as_str)
            .unwrap_or_default(),
        &object_id,
    );
    let started_at = download
        .get("installerStartedAt")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let installer_path = download
        .get("installerPath")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(str::to_string);
    let deadline = now_ms() + RECOVERY_MAX_DURATION_MS;
    // the run counts as watched
    lock(&LIVE)
        .get_or_insert_with(HashMap::new)
        .insert(key.clone(), started_at);
    std::thread::Builder::new()
        .name("installer-recovery".into())
        .spawn(move || {
            let waits = [
                RECOVERY_FIRST_CHECK_DELAY,
                RECOVERY_POLL_INTERVAL - RECOVERY_FIRST_CHECK_DELAY,
            ];
            let mut checks = 0usize;
            loop {
                std::thread::sleep(waits.get(checks).copied().unwrap_or(RECOVERY_POLL_INTERVAL));
                checks += 1;
                let still_running = installer_path
                    .as_deref()
                    .is_some_and(|path| now_ms() < deadline && is_installer_process_alive(path));
                if !still_running {
                    break;
                }
            }
            end_installer_run(&key, started_at);
            settle_interrupted_install(&handles, &download);
        })
        .map_err(|e| {
            log::error!("[GameInstaller] Failed to recover the install for {object_id}: {e}")
        })
        .ok();
}

/// At startup: downloads whose installer was still running when Hydra
/// stopped are watched until it ends, then settled; otherwise they would
/// stay "installing" and refuse Install.
pub fn recover_interrupted(handles: Handles) {
    let interrupted: Vec<Map<String, Value>> = layout::all(&handles.db)
        .into_iter()
        .filter(|d| d.get("installerRunning").and_then(Value::as_bool) == Some(true))
        .collect();
    for download in interrupted {
        log::info!(
            "[GameInstaller] Hydra stopped while the installer for {} was running, checking how it ended",
            download
                .get("objectId")
                .and_then(Value::as_str)
                .unwrap_or_default()
        );
        watch_interrupted_install(handles.clone(), download);
    }
}

/// `HYDRA_DEV_INSTALLER_FOLDER=<folder>`: a finished download of a local
/// test game (`custom:dev-installer`, "Installer test") whose files are that
/// folder, so the Downloads page shows its installer step. With
/// `HYDRA_DEV_INSTALLER_OPEN=1` its installer starts 3 s after launch and
/// the download record is logged 10 s later; with
/// `HYDRA_DEV_INSTALLER_INTERRUPTED=1` the record says its `setup.exe` was
/// still running when Hydra stopped. Only for test data copies.
pub fn dev_seed(cx: &mut App) {
    let Some(folder) = std::env::var_os("HYDRA_DEV_INSTALLER_FOLDER").map(PathBuf::from) else {
        return;
    };
    let db = app::db();
    let key = keys::game("custom", "dev-installer");
    let game = json!({
        "title": "Installer test",
        "shop": "custom",
        "objectId": "dev-installer",
        "remoteId": null,
        "isDeleted": false,
        "playTimeInMilliseconds": 0,
        "lastTimePlayed": null,
        "executablePath": null,
        "iconUrl": null,
        "libraryHeroImageUrl": null,
        "logoImageUrl": null,
        "coverImageUrl": null,
    });
    if db.get_in::<Value>(keys::GAMES, &key).is_none() {
        let _ = db.put_in(keys::GAMES, &key, &game);
    }
    let download = json!({
        "shop": "custom",
        "objectId": "dev-installer",
        "uri": "",
        "folderName": folder.file_name().map(|n| n.to_string_lossy().into_owned()),
        "downloadPath": folder.parent().map(|p| p.to_string_lossy().into_owned()),
        "downloader": 1,
        "progress": 1,
        "bytesDownloaded": 1,
        "fileSize": 1,
        "status": "complete",
        "queued": false,
        "timestamp": now_ms(),
        "extracting": false,
        "shouldSeed": false,
        "automaticallyExtract": false,
    });
    if layout::get(&db, &key).is_none()
        && let Some(download) = download.as_object()
    {
        layout::put(&db, download);
    }
    // HYDRA_DEV_INSTALLER_INTERRUPTED=1: its `setup.exe` was running when
    // Hydra stopped (the startup recovery picks it up)
    if std::env::var_os("HYDRA_DEV_INSTALLER_INTERRUPTED").is_some()
        && let Some(mut download) = layout::get(&db, &key)
    {
        download.insert("installerLaunched".into(), json!(true));
        download.insert("installerRunning".into(), json!(true));
        download.insert("installerStartedAt".into(), json!(now_ms() - 60_000));
        download.insert(
            "installerPath".into(),
            json!(folder.join("setup.exe").to_string_lossy()),
        );
        layout::put(&db, &download);
    }
    shell::reload_library(cx);
    if std::env::var_os("HYDRA_DEV_INSTALLER_OPEN").is_none() {
        return;
    }
    ui_thread::spawn(
        "dev-installer",
        || std::thread::sleep(Duration::from_secs(3)),
        move |_, cx| {
            open("custom", "dev-installer", cx);
            ui_thread::spawn(
                "dev-installer-record",
                move || {
                    std::thread::sleep(Duration::from_secs(10));
                    layout::get(&db, &key)
                },
                |record, _| {
                    let record = record.unwrap_or_default();
                    let fields: Map<String, Value> = [
                        "installerLaunched",
                        "installerRunning",
                        "installerStartedAt",
                        "installerPath",
                        "hasInstaller",
                    ]
                    .iter()
                    .filter_map(|k| record.get(*k).map(|v| (k.to_string(), v.clone())))
                    .collect();
                    eprintln!("[GameInstaller] dev record: {}", Value::Object(fields));
                },
            );
        },
    );
}
