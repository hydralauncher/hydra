//! Windows games on macOS: Hydra's own Wine runtime, one prefix per game.
//!
//! `check` tells before a launch whether the machine can run the executable,
//! `launch` and `install` start a program in the game's prefix, `GameWine`
//! finds and closes its processes. Only prefixes Hydra made are ever written
//! to or stopped: other Wine programs, CrossOver's among them, share nothing
//! with these but the kernel's process list.

pub mod attention;
pub mod desktop;
pub mod direct3d;
pub mod fixes;
pub mod front;
pub mod managed;
pub mod pe;
pub mod prefix;
pub mod processes;
pub mod renderers;
pub mod run_log;
pub mod runtime;
pub mod steam;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::launcher_status::{self, UmuStatus};
use crate::{
    FRAME_RATE_FIELD, FRAME_RATES, GRAPHICS_FIELD, RETINA_FIELD, STEAM_FIELD, SteamProblem, args,
    is_windows_executable, processes as system_processes, wine,
};
use processes::WineProcess;
use renderers::Selection;
pub use runtime::Runtime;

/// How long a closed game may take to end before it is killed.
const CLOSE_GRACE: Duration = Duration::from_secs(5);
/// How long Wine's own programs may take to end after the game.
const SERVER_GRACE: Duration = Duration::from_secs(6);
const POLL: Duration = Duration::from_millis(200);
/// A program that fails this soon never became a game.
const EARLY_EXIT: Duration = Duration::from_secs(5);

/// Variables of the user's shell that would change how Wine or a renderer
/// behaves. Some of them write files with known names to `/tmp`, or name
/// folders with plugins to load.
const FOREIGN_VARIABLES: [&str; 16] = [
    "HYDRA_FRAME_LOG",
    "HYDRA_EXIT_LOG",
    "WINE",
    "DXMT",
    "DXVK",
    "D9MT",
    "MTLD3D",
    "VKD3D",
    "MESA_",
    "MTL_",
    "VK_",
    "MVK_",
    "FEX_",
    "GST_",
    "DYLD_",
    "Steam",
];
/// Installers must not add entries to the user's own menus.
const DLL_OVERRIDES: &str = "winemenubuilder.exe=d";
/// Making a prefix must not ask to download Mono or Gecko.
const BOOT_DLL_OVERRIDES: &str = "winemenubuilder.exe,mscoree,mshtml=d";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// No Wine runtime is installed.
    NoRuntime,
    /// The file is there, but isn't a program for Windows NT.
    NotAProgram,
    /// A 32-bit program, which this runtime can't run.
    Needs32Bit,
    /// The prefix folder holds something Hydra didn't make.
    ForeignPrefix(PathBuf),
    Prefix(String),
    Steam(SteamProblem),
    Start(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NoRuntime => write!(f, "no Wine runtime is installed"),
            Error::NotAProgram => write!(f, "this file isn't a Windows program"),
            Error::Needs32Bit => write!(f, "32-bit programs can't run on this Mac"),
            Error::ForeignPrefix(path) => {
                write!(f, "Hydra didn't make the prefix {}", path.display())
            }
            Error::Steam(problem) => write!(f, "Steam: {problem:?}"),
            Error::Prefix(error) | Error::Start(error) => write!(f, "{error}"),
        }
    }
}

/// Whether the executable can run here, and with what.
pub fn check(executable: &Path) -> Result<Runtime, Error> {
    let arch = pe::arch(executable);
    // one that can't be read may still start
    if arch.is_none() && std::fs::File::open(executable).is_ok() {
        return Err(Error::NotAProgram);
    }
    let runtime = Runtime::current().ok_or(Error::NoRuntime)?;
    if arch == Some(pe::Arch::X86) && !runtime.runs_32_bit() {
        return Err(Error::Needs32Bit);
    }
    Ok(runtime)
}

/// Whether the executable needs a runtime that has yet to be downloaded.
pub fn needs_download(executable: &Path) -> bool {
    managed::is_missing() && matches!(check(executable), Err(Error::NoRuntime | Error::Needs32Bit))
}

/// Downloads the runtime when the executable can't run without it, telling
/// the launcher window of `key` how far it is. Blocks.
pub fn make_ready(key: &str, executable: &Path) -> Result<(), managed::Failure> {
    if !needs_download(executable) {
        return Ok(());
    }
    managed::download_and_wait(|step, percent| {
        let status = match step {
            managed::Step::Download => "downloading_wine",
            managed::Step::Unpack => "installing_wine",
        };
        launcher_status::send(key, status, Some(percent.to_string()));
    })?;
    launcher_status::report_umu(key, UmuStatus::Ready);
    Ok(())
}

/// Wine on one prefix.
#[derive(Clone, Debug)]
pub struct Wine {
    root: PathBuf,
    prefix: PathBuf,
    environment: Vec<(String, String)>,
}

impl Wine {
    fn program(&self) -> PathBuf {
        self.root.join("bin/wine")
    }

    fn configure(&self, command: &mut Command) {
        crate::restore_startup_environment(command);
        for (name, _) in std::env::vars_os() {
            let text = name.to_string_lossy();
            if FOREIGN_VARIABLES.iter().any(|v| text.starts_with(v)) {
                command.env_remove(&name);
            }
        }
        command
            .env("WINEPREFIX", &self.prefix)
            .env("WINEDEBUG", "-all")
            .env("WINEDLLOVERRIDES", DLL_OVERRIDES)
            .envs(self.environment.iter().cloned())
            .envs(run_log::exit_variable(&self.prefix))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        crate::detach(command);
    }

    /// Runs one of Wine's own programs and waits for it.
    fn run_to_end(&self, arguments: &[&str], timeout: Duration) -> Result<(), String> {
        let mut command = hydra_core::process::command(self.program());
        self.configure(&mut command);
        command
            .env("WINEDLLOVERRIDES", BOOT_DLL_OVERRIDES)
            .args(arguments)
            .current_dir(&self.prefix);
        let mut child = command.spawn().map_err(|e| e.to_string())?;
        let deadline = Instant::now() + timeout;
        loop {
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) if status.success() => return Ok(()),
                Some(status) => return Err(status.to_string()),
                None if Instant::now() > deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("timed out".into());
                }
                None => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }
}

/// What a game asks for, from its record and the preferences.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub preset: Option<String>,
    /// Wine's messages go to a file in Hydra's logs folder.
    pub log: bool,
    /// The most frames in a second.
    pub frame_rate: Option<u32>,
    /// Programs see every pixel of a Retina display.
    pub retina: bool,
    /// The App ID of a game that runs with Steam.
    pub steam: Option<String>,
    /// The fixes that are on for the game.
    pub fixes: fixes::Active,
    /// The run gets a log of its own (`run_log`).
    pub record: bool,
    /// Names of the user's accounts, which no log may hold.
    pub names: Vec<String>,
}

impl Settings {
    pub fn of(game: Option<&Map<String, Value>>, prefs: Option<&Map<String, Value>>) -> Settings {
        Settings {
            preset: crate::text(game, GRAPHICS_FIELD).map(str::to_string),
            log: crate::proton_log_enabled(game, prefs),
            frame_rate: game
                .and_then(|g| g.get(FRAME_RATE_FIELD)?.as_u64())
                .and_then(|rate| u32::try_from(rate).ok())
                .filter(|rate| FRAME_RATES.contains(rate)),
            retina: crate::flag(game, RETINA_FIELD),
            steam: steam_app(game),
            fixes: game.map(fixes::Active::of).unwrap_or_default(),
            record: crate::run_logs_enabled(prefs),
            names: game
                .and_then(|game| game.get("epicInstallation")?.get("owner")?.as_object())
                .map(run_log::redact::account_names)
                .unwrap_or_default(),
        }
    }
}

/// The App ID of a game that runs with Steam. Without a choice of the user's
/// that is each game that Steam or steamcmd installed: many of them don't
/// start without.
fn steam_app(game: Option<&Map<String, Value>>) -> Option<String> {
    let chosen = game?.get(STEAM_FIELD).and_then(Value::as_bool);
    if chosen == Some(false) {
        return None;
    }
    let executable = crate::text(game, "executablePath").filter(|e| is_windows_executable(e));
    let installed = || steam::play::find(Path::new(executable?)).map(|found| found.app);
    let of_steam = crate::text(game, "shop") == Some("steam");
    let known = || {
        let id = crate::text(game, "objectId").filter(|_| of_steam && chosen == Some(true));
        id.map(str::to_string)
    };
    known().or_else(installed)
}

/// A game's key as a file name.
fn plain_name(key: &str) -> String {
    key.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Where a game's Wine messages go when its log is on.
pub fn log_file(key: &str) -> Option<PathBuf> {
    Some(
        hydra_db::paths::native_user_data()?
            .join("logs")
            .join(format!("wine-{}.log", plain_name(key))),
    )
}

/// A folder of the game's own in one of Hydra's. The digest keeps two keys
/// apart that make the same plain name.
fn game_folder(parent: &str, key: &str) -> Option<PathBuf> {
    let name = format!("{}-{}", plain_name(key), runtime::digest(&[key.as_bytes()]));
    Some(
        runtime::data_folder(&hydra_db::paths::native_user_data()?)
            .join(parent)
            .join(name),
    )
}

/// The game's shader caches.
fn cache_folder(key: &str) -> Option<PathBuf> {
    game_folder("shader-cache", key)
}

/// The bytes of a game's shader caches. Reads every file's size, so call it
/// from a worker.
pub fn shader_cache_size(key: &str) -> u64 {
    cache_folder(key).map_or(0, |folder| renderers::size_of(&folder))
}

/// Deletes a game's shader caches; the game makes them again. Not while a
/// program runs in its prefix, which can have the files open.
pub fn delete_shader_cache(key: &str, prefix: &Path) -> std::io::Result<()> {
    let _busy = prefix::lock(prefix);
    if !processes::in_prefix(&system_processes::list(), prefix).is_empty() {
        return Err(std::io::ErrorKind::ResourceBusy.into());
    }
    match cache_folder(key).map(std::fs::remove_dir_all) {
        Some(Err(error)) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Deletes the caches that no installed renderer reads: this game's, and
/// everybody's while no other game runs. A game that is never played again
/// would keep its old ones otherwise.
fn tidy_caches(runtime: &Runtime, prefix: &Path, caches: &Path) {
    let list = system_processes::list();
    let running = processes::in_prefix(&list, prefix);
    if !running.iter().all(|p| p.system || steam::is_client(p)) {
        return;
    }
    let kept = renderers::cache_names(runtime);
    let others = list.iter().any(|process| {
        process
            .wine_prefix_path
            .as_deref()
            .is_some_and(|other| Path::new(other) != prefix)
    });
    // a developer's renderers are only for the game that is started
    if others || !runtime::replacements().is_empty() {
        renderers::remove_old_caches(&kept, caches);
        return;
    }
    let games = caches.parent().map(std::fs::read_dir);
    for game in games.into_iter().flatten().flatten().flatten() {
        renderers::remove_old_caches(&kept, &game.path());
    }
}

/// The files that the game's fixes need.
fn fixes_folder(key: &str) -> Option<PathBuf> {
    game_folder("fixes", key)
}

/// A program to start in a prefix.
pub struct Program<'a> {
    /// `shop:objectId`, for the launcher window and the log.
    pub key: &'a str,
    pub executable: &'a Path,
    pub prefix: &'a Path,
    pub launch_options: Option<&'a str>,
    pub settings: Settings,
}

/// Starts a game. The pid is the game's own: Wine becomes the program.
pub fn launch(program: &Program<'_>) -> Result<u32, Error> {
    let key = program.key.to_string();
    let started = Instant::now();
    let settings = &program.settings;
    let run = settings
        .record
        .then(|| run_log::Run::begin(program))
        .flatten();
    // from here on: Steam may run the game's installers first
    let _starting = front::watch(resolved(program.prefix));
    let steam = settings.steam.as_deref();
    let started_as = start(program, steam, &settings.fixes, run.as_ref()).inspect_err(|error| {
        if let Some(run) = &run {
            run.not_started(error);
        }
    })?;
    let child = match started_as {
        Started::Program(child) => child,
        Started::BySteam(playing) => return Ok(follow_steam(program, *playing, run)),
    };
    let pid = child.id();
    if let Some(run) = &run {
        run.follow(pid, watched(program));
    }
    let with_steam = program
        .settings
        .steam
        .is_some()
        .then(|| resolved(program.prefix));
    launcher_status::report_umu(&key, UmuStatus::Ready);
    wait_for(child, move |exit| {
        let code = exit.shell_code();
        log::info!("[mac_wine] {key} (pid {pid}) exited with {code:?}");
        if let Some(run) = &run {
            // it tells the user too
            run.exited(exit);
        } else if code != Some(0)
            && started.elapsed() < EARLY_EXIT
            && !launcher_status::game_detected(&key)
        {
            let detail = format!("exit code {code:?}");
            launcher_status::report_umu(&key, UmuStatus::Failed(detail));
        }
        // the watcher does it for a game it saw
        if let Some(prefix) = with_steam {
            clean_up(&prefix);
        }
    });
    Ok(pid)
}

/// What `start` started.
enum Started {
    Program(Child),
    BySteam(Box<steam::play::Playing>),
}

/// Follows a game that Steam started. The pid is Steam's.
fn follow_steam(
    program: &Program<'_>,
    playing: steam::play::Playing,
    run: Option<run_log::Run>,
) -> u32 {
    let (key, pid) = (program.key.to_string(), playing.pid());
    if let Some(run) = &run {
        run.follow(pid, watched(program));
    }
    launcher_status::report_umu(&key, UmuStatus::Ready);
    if !launcher_status::game_detected(&key) {
        launcher_status::send(&key, "steam_game_runs", None);
    }
    let prefix = resolved(program.prefix);
    std::thread::spawn(move || {
        playing.wait(|| {
            if let Some(run) = &run {
                run.game_ended();
            }
        });
        log::info!("[mac_wine] {key} and its Steam have ended");
        clean_up(&prefix);
    });
    pid
}

/// What tells the program's own processes from others in its prefix.
fn watched(program: &Program<'_>) -> run_log::counters::Game {
    let prefix = resolved(program.prefix);
    let folder = program.executable.parent();
    let folder = folder.filter(|folder| !is_shared_folder(folder, &prefix));
    run_log::counters::Game {
        programs: vec![program.executable.to_path_buf()],
        folder: steam::play::folder_in(&prefix).or(folder.map(Path::to_path_buf)),
        prefix,
    }
}

/// The installers running now, by prefix. They are not the game, even when
/// they lie in its folder.
static INSTALLERS: Mutex<Vec<(PathBuf, PathBuf)>> = Mutex::new(Vec::new());

fn installers_in(prefix: &Path) -> Vec<PathBuf> {
    INSTALLERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(p, _)| p == prefix)
        .map(|(_, installer)| installer.clone())
        .collect()
}

/// Starts an installer; `on_exit` gets its exit code when it ends.
pub fn install(
    program: &Program<'_>,
    on_exit: impl FnOnce(Option<i32>) + Send + 'static,
) -> Result<u32, Error> {
    let entry = (resolved(program.prefix), program.executable.to_path_buf());
    let registered = || INSTALLERS.lock().unwrap_or_else(|e| e.into_inner());
    registered().push(entry.clone());
    let forget = move || {
        let mut installers = INSTALLERS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = installers.iter().position(|other| *other == entry) {
            installers.remove(index);
        }
    };
    let run = program
        .settings
        .record
        .then(|| run_log::Run::begin(program))
        .flatten();
    if let Some(run) = &run {
        run.is_installer();
    }
    let fixes = program.settings.fixes.of_the_prefix();
    let child = match start(program, None, &fixes, run.as_ref()) {
        Ok(Started::Program(child)) => child,
        Ok(Started::BySteam(_)) => unreachable!("an installer has no Steam app"),
        Err(error) => {
            forget();
            if let Some(run) = &run {
                run.not_started(&error);
            }
            return Err(error);
        }
    };
    let pid = child.id();
    if let Some(run) = &run {
        run.follow(pid, watched(program));
    }
    let prefix = resolved(program.prefix);
    wait_for(child, move |exit| {
        forget();
        if let Some(run) = &run {
            run.exited(exit);
        }
        on_exit(exit.shell_code());
        clean_up(&prefix);
    });
    Ok(pid)
}

fn resolved(prefix: &Path) -> PathBuf {
    wine::resolve_prefix_path(&prefix.to_string_lossy(), &wine::home())
}

fn wait_for(mut child: Child, ended: impl FnOnce(run_log::Exit) + Send + 'static) {
    std::thread::spawn(move || ended(child.wait().ok().into()));
}

/// A prefix that is made, up to date and held.
struct Ready {
    wine: Wine,
    runtime: Runtime,
    /// Held until the program runs: a cleanup must see it.
    _busy: prefix::Busy,
}

impl Ready {
    fn new(program: &Program<'_>) -> Result<Ready, Error> {
        let runtime = check(program.executable)?;
        let failed = runtime.clone();
        Ready::with(runtime, program).or_else(|error| {
            // the runtime before a downloaded one, and only if that works
            let Error::Prefix(reason) = &error else {
                return Err(error);
            };
            let Some(previous) = managed::previous(&failed) else {
                return Err(error);
            };
            log::warn!("[mac_wine] trying the previous runtime: {reason}");
            let ready = Ready::with(previous, program).map_err(|_| error)?;
            managed::refuse(&failed);
            Ok(ready)
        })
    }

    fn with(runtime: Runtime, program: &Program<'_>) -> Result<Ready, Error> {
        let mut wine = Wine {
            root: runtime.root.clone(),
            prefix: resolved(program.prefix),
            environment: Vec::new(),
        };
        // the server takes this from the first program of the prefix
        if program.settings.record {
            run_log::make_exit_folder(&wine.prefix);
        }
        let busy = prefix::lock(&wine.prefix);
        prefix::prepare(&wine, &runtime.id, || {
            launcher_status::report_umu(program.key, UmuStatus::Progress(None));
        })?;
        // the real path now exists
        wine.prefix = resolved(program.prefix);
        prefix::set_retina(&wine, program.settings.retina);
        let mut registry = program.settings.fixes.registry();
        registry.push(no_crash_dialog());
        prefix::set_registry(&wine, &registry);
        Ok(Ready {
            wine,
            runtime,
            _busy: busy,
        })
    }
}

/// Hydra tells about a crash itself. Wine then only prints what it knows.
fn no_crash_dialog() -> fixes::RegistryValue {
    fixes::RegistryValue {
        key: r"HKCU\Software\Wine\WineDbg".into(),
        name: "ShowCrashDialog".into(),
        data: "dword:00000000".into(),
    }
}

/// Makes the program's prefix without starting it, so that a cloud save can
/// be restored into it first.
pub fn prepare(program: &Program<'_>) -> Result<(), Error> {
    if hydra_core::test_mode::block("Wine prefix (mac_wine)") {
        return Err(Error::Prefix("test run".into()));
    }
    Ready::new(program).map(|_| ())
}

/// Says in the run's log which renderers draw the game, and why these.
fn explain_renderers(
    run: &run_log::Run,
    executable: &Path,
    wanted: &renderers::Wanted<'_>,
    by_user: bool,
    selection: &Selection,
) {
    let drawing = run_log::facts::drawing(executable);
    let found = if drawing.is_unknown() {
        "The program's files name no Direct3D, Vulkan or OpenGL, so this is the default. \
         If the picture is wrong or missing, another renderer may do."
            .to_string()
    } else {
        format!("The program's files name {}.", drawing.describe())
    };
    let who = match (wanted.preset, by_user) {
        (Some(preset), _) if preset != selection.preset => {
            format!("{preset} was asked for but isn't there. ")
        }
        (Some(_), true) => "The user chose it. ".into(),
        (Some(_), false) => "A fix for this game asks for it. ".into(),
        (None, _) => String::new(),
    };
    let twelve = if wanted.d3d12 {
        " It counts as a Direct3D 12 game."
    } else {
        ""
    };
    let choice = match selection.renderers.as_slice() {
        [] => "Wine's own, over OpenGL".to_string(),
        names => format!("{} ({})", selection.preset, names.join(", ")),
    };
    run.decide("Renderers", &choice, &format!("{who}{found}{twelve}"));
    if drawing.direct3d.contains(&7) {
        let reason = "No renderer here draws DirectDraw, so Wine does it over OpenGL.";
        run.decide("DirectDraw", "Wine's own", reason);
    }
    if let Some(driver) = &selection.vulkan {
        let reason = "For a game that uses Vulkan itself.";
        run.decide("Vulkan driver", driver, reason);
    }
    run.renderers(selection);
}

/// The renderers for the program, with its cache folders made.
fn choose_renderers(
    program: &Program<'_>,
    fixes: &fixes::Active,
    runtime: &Runtime,
    prefix: &Path,
    run: Option<&run_log::Run>,
) -> Selection {
    let caches = cache_folder(program.key);
    let logs = match run {
        Some(run) => Some(run.raw().join("renderer")),
        None => game_folder("renderer-logs", program.key),
    };
    let options = format!(
        "{} {}",
        fixes.arguments().join(" "),
        program.launch_options.unwrap_or_default()
    );
    let wanted = renderers::Wanted {
        preset: program.settings.preset.as_deref().or(fixes.renderer()),
        d3d12: direct3d::uses_12(program.executable, Some(&options)),
        frame_rate: program.settings.frame_rate,
        caches: caches.as_deref(),
        logs: logs.as_deref(),
    };
    let mut selection = renderers::select(runtime, &wanted);
    if let Some(run) = run {
        let by_user = program.settings.preset.is_some();
        explain_renderers(run, program.executable, &wanted, by_user, &selection);
    }
    for folder in &selection.caches {
        if let Err(error) = std::fs::create_dir_all(folder) {
            log::warn!("[mac_wine] {}: {error}", folder.display());
        }
    }
    if let Some(caches) = &caches {
        tidy_caches(runtime, prefix, caches);
        let free = fs2::available_space(caches).unwrap_or(0);
        let limit = renderers::mesa_cache_limit(&selection, free);
        let size = format!("{:.0} MB", renderers::size_of(caches) as f64 / 1e6);
        let reason = match &limit {
            Some((_, most)) => format!("Mesa's part may grow to {most}, by the free space."),
            None => "Its renderers set no limit.".into(),
        };
        log::info!(
            "[mac_wine] {}'s shader cache: {size}. {reason}",
            program.key
        );
        if let Some(run) = run {
            run.decide("Shader cache", &size, &reason);
        }
        selection.environment.extend(limit);
    }
    selection
}

fn start(
    program: &Program<'_>,
    steam_app: Option<&str>,
    fixes: &fixes::Active,
    run: Option<&run_log::Run>,
) -> Result<Started, Error> {
    if hydra_core::test_mode::block("Windows program start (mac_wine)") {
        return Err(Error::Start("test run".into()));
    }
    let mut ready = Ready::new(program)?;
    if let Some(run) = run {
        run.engine(&ready.runtime);
        let replaced = runtime::replacements();
        if !replaced.is_empty() {
            let reason = "Not Hydra's own choice: a developer set these variables.";
            run.decide("Engine", &replaced.join(", "), reason);
        }
        explain_settings(run, program, fixes);
    }
    // not for the prefix itself, which outlives the choice
    let selection = choose_renderers(program, fixes, &ready.runtime, &ready.wine.prefix, run);
    ready.wine.environment.clone_from(&selection.environment);
    ready.wine.environment.extend(fixes.environment());
    if let Some(folder) = fixes_folder(program.key) {
        match fixes.fast_math(&folder) {
            Ok(variable) => ready.wine.environment.extend(variable),
            Err(error) => log::warn!("[mac_wine] {}: {error}", folder.display()),
        }
    }
    let failed = |failure: steam::Failure| {
        log::warn!("[mac_wine] Steam for {}: {failure}", program.key);
        Error::Steam(failure.problem())
    };
    let mut by_steam = None;
    if let Some(app) = steam_app {
        steam::forget_stop(program.key);
        let installed = steam::play::find(program.executable);
        if let Some(run) = run {
            explain_steam(run, installed.as_ref());
        }
        let prefix = &ready.wine.prefix;
        if let Some(installed) = installed {
            launcher_status::send(program.key, "starting_steam", None);
            let start = steam::play::Start::new(&ready.runtime, prefix, installed, program.key);
            let start = start.map_err(failed)?;
            ready.wine.environment = start.environment(ready.wine.environment);
            by_steam = Some(start);
        } else {
            steam::start(&ready.runtime, prefix, program.key).map_err(failed)?;
            for name in ["SteamAppId", "SteamGameId"] {
                ready.wine.environment.push((name.into(), app.into()));
            }
        }
    }
    let wine = &ready.wine;

    let mut arguments = match &by_steam {
        Some(steam) => steam.arguments(),
        None => vec![program.executable.to_string_lossy().into_owned()],
    };
    arguments.extend_from_slice(fixes.arguments());
    let resolved = args::resolve_launch_command(
        &wine.program().to_string_lossy(),
        &arguments,
        program.launch_options,
        &[],
    );
    let mut command = match &by_steam {
        Some(steam) => steam.command(&resolved.command),
        None => hydra_core::process::command(&resolved.command),
    };
    wine.configure(&mut command);
    command.args(&resolved.args);
    if let Some(folder) = program.executable.parent() {
        command.current_dir(folder);
    }
    if let Some(run) = run {
        command.env("WINEDEBUG", messages(program.settings.log));
        command.env(run_log::frames::VARIABLE, run.raw());
        match run.pipe() {
            Ok((out, err)) => {
                command.stdout(out).stderr(err);
            }
            Err(error) => run.note(&format!("Nothing that the game prints is kept: {error}")),
        }
    } else if program.settings.log {
        command.env_remove("WINEDEBUG");
        match log_file(program.key).map(open_log) {
            Some(Ok((out, err))) => {
                command.stdout(out).stderr(err);
            }
            Some(Err(error)) => log::warn!("[mac_wine] no log for {}: {error}", program.key),
            None => {}
        }
    }
    let overrides = resolved.env.get("WINEDLLOVERRIDES").map(String::as_str);
    let base = match &by_steam {
        Some(_) => steam::OVERRIDES,
        None => DLL_OVERRIDES,
    };
    command.env("WINEDLLOVERRIDES", fixes.dll_overrides(base, overrides));
    for (name, value) in &resolved.env {
        if name != "WINEDLLOVERRIDES" && name != "WINEPREFIX" {
            command.env(name, value);
        }
    }
    if let Some(run) = run {
        let set: Vec<(String, String)> = command
            .get_envs()
            .filter_map(|(name, value)| {
                let text = |text: &std::ffi::OsStr| text.to_string_lossy().into_owned();
                Some((text(name), text(value?)))
            })
            .collect();
        run.command(&resolved.args, &set);
    }
    let child = command.spawn().map_err(|e| Error::Start(e.to_string()))?;
    log::info!(
        "[mac_wine] started {} as {} (pid {}, runtime {:?} {}, renderers {:?} {:?}, fixes {:?})",
        program.key,
        program.executable.display(),
        child.id(),
        ready.runtime.source,
        ready.runtime.root.display(),
        selection.preset,
        selection.renderers,
        fixes.ids
    );
    let Some(steam) = by_steam else {
        return Ok(Started::Program(child));
    };
    let starting = steam.began(child);
    // Steam may take long, and a cleanup knows of it now
    drop(ready);
    let tell = |status: &str, words: &str| {
        log::info!("[mac_wine] {}: {words}", program.key);
        launcher_status::send(program.key, status, None);
        if let Some(run) = run {
            run.note(words);
        }
    };
    let playing = starting.wait(&resolved.args, &tell).map_err(failed)?;
    Ok(Started::BySteam(Box::new(playing)))
}

/// Who starts a game that runs with Steam, and why.
fn explain_steam(run: &run_log::Run, installed: Option<&steam::play::Installed>) {
    match installed {
        Some(installed) => run.decide(
            "Steam",
            &format!("Steam starts the game, as app {}", installed.app),
            "Steam's own file about the installed game is there.",
        ),
        None => run.decide(
            "Steam",
            "Steam starts first, then Hydra starts the game",
            "Steam's file about the game (steamapps/appmanifest_*.acf) isn't there or says that \
             the game isn't complete, so Steam can't start it. A game that Steam wrapped ends \
             with \"Application load error\" this way.",
        ),
    }
}

/// The messages of Wine's that a run's log gets: errors, and programs that
/// start, end or crash. A game that is told off for every unfinished function
/// gets slower by it, so that is for the user to turn on. Other channels print
/// whole command lines, with whatever a launcher signs in with.
fn messages(more: bool) -> &'static str {
    if more {
        "+timestamp,+pid,err+all,+report"
    } else {
        "+timestamp,+pid,err+all,fixme-all,+report"
    }
}

/// The settings of the game that aren't the usual ones.
fn explain_settings(run: &run_log::Run, program: &Program<'_>, fixes: &fixes::Active) {
    let settings = &program.settings;
    if !fixes.ids.is_empty() {
        let reason = "They are known to help this game, or the user turned them on.";
        run.decide("Fixes", &fixes.ids.join(", "), reason);
    }
    if let Some(rate) = settings.frame_rate {
        run.decide(
            "Most frames a second",
            &rate.to_string(),
            "The user chose it.",
        );
    }
    if settings.retina {
        run.decide("Retina", "on", "The user chose it.");
    }
}

fn open_log(path: PathBuf) -> std::io::Result<(std::fs::File, std::fs::File)> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let file = std::fs::File::create(path)?;
    Ok((file.try_clone()?, file))
}

/// Steam only stays as long as its game: the next one needs it.
fn quit_steam(prefix: &Path) {
    let server = processes::server_of(&system_processes::list(), prefix);
    // <runtime>/bin/wineserver
    if let Some(root) = server
        .as_ref()
        .and_then(|(_, path)| path.ancestors().nth(2))
    {
        steam::quit(root, prefix);
    }
}

/// Ends the prefix's server and with it every program in the prefix. The
/// server writes the registry first.
fn stop_server(prefix: &Path) {
    let Some((pid, server)) = processes::server_of(&system_processes::list(), prefix) else {
        return;
    };
    if !prefix::is_ours(prefix) || hydra_core::test_mode::block("wineserver stop") {
        return;
    }
    // the running server's own binary: a runtime update may have replaced ours
    let mut command = hydra_core::process::command(&server);
    command
        .arg("-k")
        .env("WINEPREFIX", prefix)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Err(error) = command.status() {
        log::warn!("[mac_wine] {} -k: {error}", server.display());
    }
    let deadline = Instant::now() + CLOSE_GRACE;
    while Instant::now() < deadline {
        let list = system_processes::list();
        if processes::server_of(&list, prefix).is_none()
            && processes::in_prefix(&list, prefix).is_empty()
        {
            log::info!("[mac_wine] stopped the server of {}", prefix.display());
            return;
        }
        std::thread::sleep(POLL);
    }
    log::warn!(
        "[mac_wine] the server of {} (pid {pid}) is still there",
        prefix.display()
    );
}

/// After a game or an installer ended: Wine's own programs end by themselves
/// within seconds, and are stopped when they don't. Any other program that
/// still runs in the prefix keeps it open. Blocks; call it from a worker.
pub fn clean_up(prefix: &Path) {
    if steam::play::is_busy(prefix) {
        // Steam's game may be on its way; who waits for it cleans up
        return;
    }
    let deadline = Instant::now() + SERVER_GRACE;
    loop {
        {
            let _busy = prefix::lock(prefix);
            let list = system_processes::list();
            if processes::server_of(&list, prefix).is_none() {
                return;
            }
            let left = processes::in_prefix(&list, prefix);
            if left.iter().any(|p| !p.system && !steam::is_client(p)) {
                return;
            }
            if Instant::now() > deadline {
                quit_steam(prefix);
                stop_server(prefix);
                return;
            }
        }
        std::thread::sleep(POLL * 2);
    }
}

/// A library game that runs through Wine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameWine {
    pub prefix: PathBuf,
    programs: Vec<PathBuf>,
    folder: Option<PathBuf>,
}

/// Folders that hold more than one game. A program in one of these isn't
/// the game's just because of where it is.
fn is_shared_folder(folder: &Path, prefix: &Path) -> bool {
    let home = wine::home();
    let drive = prefix.join("drive_c");
    let name = folder
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    const SHARED: [&str; 6] = [
        "games",
        "gog games",
        "program files",
        "program files (x86)",
        "downloads",
        "desktop",
    ];
    folder == drive
        || folder.parent().is_none()
        || folder.parent() == Some(Path::new("/Volumes"))
        || folder == home
        || SHARED.contains(&name.as_str())
}

impl GameWine {
    /// None when the game's executable isn't a Windows one.
    pub fn new(executable: &str, tracked: &[String], prefix: &Path) -> Option<GameWine> {
        if !is_windows_executable(executable) {
            return None;
        }
        let prefix = resolved(prefix);
        let executable = PathBuf::from(executable);
        let folder = executable
            .parent()
            .filter(|folder| !is_shared_folder(folder, &prefix))
            .map(Path::to_path_buf);
        Some(GameWine {
            prefix,
            folder,
            programs: std::iter::once(executable)
                .chain(tracked.iter().map(PathBuf::from))
                .collect(),
        })
    }

    fn running(&self, list: &[system_processes::ProcessInfo]) -> Vec<WineProcess> {
        if steam::play::is_preparing(&self.prefix) {
            return Vec::new();
        }
        let all = processes::in_prefix(list, &self.prefix);
        let installers = installers_in(&self.prefix);
        // a game that Steam starts may have other programs than the known one
        let steams = steam::play::folder_in(&self.prefix);
        let folder = steams.as_deref().or(self.folder.as_deref());
        processes::of_game(&all, &self.programs, folder, &installers)
            .into_iter()
            .cloned()
            .collect()
    }

    /// The processes the game runs as now.
    pub fn pids(&self, list: &[system_processes::ProcessInfo]) -> Vec<u32> {
        self.running(list).iter().map(|p| p.pid).collect()
    }

    /// The program the game runs as now.
    pub fn running_program(&self, list: &[system_processes::ProcessInfo]) -> Option<PathBuf> {
        self.running(list).into_iter().next().map(|p| p.program)
    }

    /// Closes the game: asks its programs to end, kills what doesn't, then
    /// stops the prefix's server. Unless `alone` (another game or an
    /// installer uses the prefix too), everything else the game left running
    /// in its prefix ends as well. Blocks; call it from a worker.
    pub fn close(&self, alone: bool) {
        let alone = alone && installers_in(&self.prefix).is_empty();
        run_log::closing(&self.prefix);
        if !prefix::is_ours(&self.prefix) {
            return;
        }
        let _busy = prefix::lock(&self.prefix);
        if steam::ends_hard() {
            // before it sees the game end
            quit_steam(&self.prefix);
        }
        let targets = || -> Vec<WineProcess> {
            let list = system_processes::list();
            if alone {
                let mut all = processes::in_prefix(&list, &self.prefix);
                let game = self.running(&list);
                // Steam is asked to quit below, once the game is gone
                all.retain(|p| {
                    (!p.system && !steam::is_client(p)) || game.iter().any(|g| g.pid == p.pid)
                });
                all
            } else {
                self.running(&list)
            }
        };
        let first = targets();
        log::info!(
            "[mac_wine] closing {:?} in {}",
            first
                .iter()
                .map(|p| (p.pid, p.program.display().to_string()))
                .collect::<Vec<_>>(),
            self.prefix.display()
        );
        for process in &first {
            system_processes::kill(process.pid);
        }
        let deadline = Instant::now() + CLOSE_GRACE;
        let mut left = targets();
        while !left.is_empty() && Instant::now() < deadline {
            std::thread::sleep(POLL);
            left = targets();
        }
        // until nothing is left: a game may start itself again while it ends
        let deadline = Instant::now() + CLOSE_GRACE;
        while !left.is_empty()
            && Instant::now() < deadline
            && !hydra_core::test_mode::block("process kill")
        {
            for process in &left {
                log::warn!("[mac_wine] {} doesn't end, killing it", process.pid);
                if let Err(error) = system_processes::kill_hard(process.pid) {
                    log::warn!("[mac_wine] {}: {error}", process.pid);
                }
            }
            std::thread::sleep(POLL);
            left = targets();
        }
        for process in left {
            log::error!("[mac_wine] {} can't be ended", process.pid);
        }
        if alone {
            quit_steam(&self.prefix);
            stop_server(&self.prefix);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_windows_games_run_through_wine() {
        let prefix = Path::new("/data/wine-prefixes/1");
        assert_eq!(GameWine::new("/Applications/Game.app", &[], prefix), None);
        let game = GameWine::new("/games/Jogo/Game.EXE", &[], prefix).unwrap();
        assert_eq!(game.folder.as_deref(), Some(Path::new("/games/Jogo")));
    }

    #[test]
    fn a_shared_folder_does_not_mark_a_game() {
        let prefix = Path::new("/data/wine-prefixes/1");
        for folder in [
            "/data/wine-prefixes/1/drive_c",
            "/data/wine-prefixes/1/drive_c/Program Files",
            "/data/wine-prefixes/1/drive_c/Games",
            "/Volumes/Disk",
            "/Users/me/Downloads",
        ] {
            let game = GameWine::new(&format!("{folder}/game.exe"), &[], prefix).unwrap();
            assert_eq!(game.folder, None, "{folder}");
        }
    }

    #[test]
    fn a_shells_wine_variables_do_not_reach_the_game() {
        let wine = Wine {
            root: "/r".into(),
            prefix: "/p".into(),
            environment: vec![("DXMT_X".into(), "1".into())],
        };
        let mut command = Command::new("true");
        wine.configure(&mut command);
        let set: std::collections::HashMap<_, _> = command.get_envs().collect();
        let get = |name: &str| set.get(std::ffi::OsStr::new(name)).copied().flatten();
        assert_eq!(get("WINEPREFIX"), Some("/p".as_ref()));
        assert_eq!(get("DXMT_X"), Some("1".as_ref()));
        assert_eq!(get("WINEDLLOVERRIDES"), Some(DLL_OVERRIDES.as_ref()));
    }

    #[test]
    fn log_files_have_plain_names() {
        let name = |key: &str| {
            log_file(key).map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        };
        if let Some(found) = name("custom:../a b") {
            assert_eq!(found, "wine-custom____a_b.log");
        }
    }
}
