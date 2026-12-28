//! Running Windows games on Linux through umu-launcher (umu-run), which
//! downloads the Steam Linux Runtime and UMU-Proton on first use and runs
//! the game in a Proton prefix.

use std::path::{Path, PathBuf};

pub use crate::umu_updater::BUNDLED_VERSION;

// ---- umu's output ---------------------------------------------------------

/// What a line of umu's output says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutputEvent {
    Progress(String),
    Error(String),
    Exception(String),
    Fatal(String),
}

const PROGRESS_PREFIXES: [&str; 7] = [
    "Setting up Unified Launcher",
    "Downloading ",
    "Extracting ",
    "Verifying integrity of ",
    "Updating ",
    "Restoring Runtime Platform",
    "Found '",
];

/// Strips `\x1b[...m` colors.
fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find('\u{1b}') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(sequence) = after.strip_prefix('[') {
            let end = sequence
                .find(|c: char| !(c.is_ascii_digit() || c == ';'))
                .unwrap_or(sequence.len());
            if sequence[end..].starts_with('m') {
                rest = &sequence[end + 1..];
                continue;
            }
        }
        out.push('\u{1b}');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Trailing dots and ", please wait" removed.
fn clean_progress(message: &str) -> String {
    let mut cleaned = message.trim_end_matches('.').to_string();
    if cleaned.to_lowercase().ends_with("please wait") {
        cleaned.truncate(cleaned.len() - "please wait".len());
        cleaned = cleaned.trim_end().to_string();
        if let Some(stripped) = cleaned.strip_suffix(',') {
            cleaned = stripped.to_string();
        }
    }
    cleaned.trim_end().to_string()
}

/// `^name:\s*(\S.*)$` with the message after the colon.
fn after_colon(line: &str) -> Option<(&str, &str)> {
    let (head, rest) = line.split_once(':')?;
    let message = rest.trim_start();
    (!message.is_empty()).then_some((head, message))
}

/// The event in one line of umu's output, if any.
pub fn parse_line(raw: &str) -> Option<OutputEvent> {
    let line = strip_ansi(raw);
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    // A pressure-vessel error: pv-<tool>[pid]: E: message
    if let Some(rest) = line.strip_prefix("pv-")
        && let Some(bracket) = rest.find('[')
        && rest[..bracket]
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
        && bracket > 0
        && let Some(close) = rest[bracket..].find("]:")
        && rest[bracket + 1..bracket + close]
            .chars()
            .all(|c| c.is_ascii_digit())
        && close > 1
    {
        let after = &rest[bracket + close + 2..];
        if after.starts_with(char::is_whitespace)
            && let Some(message) = after.trim_start().strip_prefix("E:")
        {
            let message = message.trim_start();
            if !message.is_empty() {
                return Some(OutputEvent::Fatal(message.to_string()));
            }
        }
    }
    let (head, message) = after_colon(line)?;
    // An exception: ([A-Z]\w*): message, named ...Error or ...Exception
    if head.starts_with(|c: char| c.is_ascii_uppercase())
        && head.chars().all(|c| c.is_alphanumeric() || c == '_')
        && (head.ends_with("Error") || head.ends_with("Exception"))
    {
        return Some(OutputEvent::Exception(format!("{head}: {message}")));
    }
    // A log line: LEVEL: message
    match head {
        "ERROR" | "CRITICAL" => Some(OutputEvent::Error(message.to_string())),
        "INFO" if PROGRESS_PREFIXES.iter().any(|p| message.starts_with(p)) => {
            Some(OutputEvent::Progress(clean_progress(message)))
        }
        _ => None,
    }
}

/// umu's output, read as it comes: lines split across chunks, the last
/// error, the fatal one.
#[derive(Default)]
pub struct OutputMonitor {
    buffer: String,
    last_error: Option<String>,
    fatal: Option<String>,
    /// Without PROTON_LOG the game's own output follows Proton's in the log.
    game_started: bool,
    /// Valve's Proton doesn't say when the game starts: only an exception
    /// after a Python traceback is Proton's or umu's.
    in_traceback: bool,
}

impl OutputMonitor {
    pub fn feed(&mut self, chunk: &str) -> Vec<OutputEvent> {
        self.buffer.push_str(chunk);
        let mut lines: Vec<String> = self
            .buffer
            .split('\n')
            .map(|l| l.trim_end_matches('\r').to_string())
            .collect();
        self.buffer = lines.pop().unwrap_or_default();
        self.parse(lines)
    }

    pub fn flush(&mut self) -> Vec<OutputEvent> {
        let remaining = std::mem::take(&mut self.buffer);
        self.parse(vec![remaining])
    }

    pub fn failure_message(&self) -> Option<&str> {
        self.fatal.as_deref().or(self.last_error.as_deref())
    }

    pub fn has_fatal_error(&self) -> bool {
        self.fatal.is_some()
    }

    fn parse(&mut self, lines: Vec<String>) -> Vec<OutputEvent> {
        let mut events = Vec::new();
        for line in lines {
            self.game_started |= line.starts_with("Proton: Executable ");
            if self.game_started {
                break;
            }
            self.in_traceback |= line.starts_with("Traceback (most recent call last):");
            let Some(event) = parse_line(&line) else {
                continue;
            };
            match &event {
                OutputEvent::Error(m) => self.last_error = Some(m.clone()),
                OutputEvent::Exception(m) => {
                    if std::mem::take(&mut self.in_traceback) {
                        self.fatal = Some(m.clone());
                    }
                }
                OutputEvent::Fatal(m) => self.fatal = Some(m.clone()),
                OutputEvent::Progress(_) => {}
            }
            events.push(event);
        }
        events
    }
}

/// Why umu's setup failed, if it did.
pub fn setup_failure_message(
    exit_code: Option<i32>,
    signal: Option<&str>,
    failure: Option<&str>,
    has_fatal_error: bool,
    game_detected: bool,
) -> Option<String> {
    if game_detected {
        return (exit_code != Some(0) && has_fatal_error)
            .then(|| failure.map(str::to_string))
            .flatten();
    }
    if has_fatal_error && let Some(failure) = failure {
        return Some(failure.to_string());
    }
    if exit_code == Some(0) {
        return None;
    }
    if let Some(failure) = failure {
        return Some(failure.to_string());
    }
    Some(match signal {
        Some(signal) => format!("umu-run was terminated by {signal}"),
        None => format!(
            "umu-run exited with code {}",
            exit_code.map_or("null".to_string(), |c| c.to_string())
        ),
    })
}

// ---- umu-run --------------------------------------------------------------

/// `logs` in Hydra's data folder (`logs-staging` against the staging API).
pub fn logs_dir() -> Option<PathBuf> {
    let user_data = hydra_db::paths::native_user_data()?;
    let staging = hydra_core::config::api_url().contains("staging");
    Some(user_data.join(if staging { "logs-staging" } else { "logs" }))
}

fn shared_log(logs: &Path) -> PathBuf {
    logs.join("umu.log")
}

/// One log per game.
pub fn log_path(logs: &Path, game_id: Option<&str>) -> PathBuf {
    match game_id {
        Some(id) => {
            let safe: String = id
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '_' || c == '.' || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            logs.join(format!("umu-{safe}.log"))
        }
        None => shared_log(logs),
    }
}

#[cfg(unix)]
fn append(path: &Path, text: &str) {
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = file.write_all(text.as_bytes());
    }
}

/// The game's log, plus a pointer in the shared one.
#[cfg(unix)]
fn append_header(logs: &Path, log: &Path, header: &str) {
    append(log, header);
    let shared = shared_log(logs);
    if log != shared {
        append(
            &shared,
            &format!(
                "{}\nOutput: {}\n",
                header.trim_end(),
                log.file_name().unwrap_or_default().to_string_lossy()
            ),
        );
    }
}

/// The umu-run Hydra ships: next to the executable in a package, else
/// `binaries/umu/umu-run` in the repository.
pub fn bundled_binary() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join("umu-run")))
        .filter(|p| p.exists())
        .unwrap_or_else(|| dev_root().join("binaries/umu/umu-run"))
}

/// A newer managed copy (umu updater), else the bundled one.
pub fn binary() -> PathBuf {
    crate::umu_updater::managed_binary().unwrap_or_else(bundled_binary)
}

/// A Python for umu-run, a zipapp that needs 3.10+.
pub fn compatible_python() -> Option<String> {
    let mut candidates: Vec<String> = Vec::new();
    for candidate in [
        std::env::var("HYDRA_UMU_PYTHON").ok(),
        Some("/usr/bin/python3".into()),
        Some("python3".into()),
    ]
    .into_iter()
    .flatten()
    {
        if !candidate.is_empty() && !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    candidates.into_iter().find(|candidate| {
        let Ok(output) = hydra_core::process::command(candidate)
            .args([
                "-c",
                "import sys; print(f'{sys.version_info[0]}.{sys.version_info[1]}')",
            ])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
        else {
            return false;
        };
        if !output.status.success() {
            return false;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let mut parts = text.trim().split('.');
        let (Some(major), Some(minor), None) = (parts.next(), parts.next(), parts.next()) else {
            return false;
        };
        match (major.parse::<u32>(), minor.parse::<u32>()) {
            (Ok(major), Ok(minor)) => major > 3 || (major == 3 && minor >= 10),
            _ => false,
        }
    })
}

/// Makes umu-run 0755 when no execute bit is set.
#[cfg(unix)]
fn ensure_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path)
        && meta.permissions().mode() & 0o111 == 0
    {
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
    }
}

/// Whether a folder holds a Proton (`proton` and `toolmanifest.vdf`).
pub fn is_valid_proton_path(path: &Path) -> bool {
    path.join("proton").exists() && path.join("toolmanifest.vdf").exists()
}

/// Single-quotes a value for the command line written to the log.
#[cfg(unix)]
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// "0" when off: a PROTON_LOG in Hydra's own environment would turn it on.
#[cfg(unix)]
fn proton_log_value(enabled: bool) -> String {
    if enabled { "1" } else { "0" }.into()
}

/// How to launch through umu-run.
#[derive(Clone, Debug, Default)]
pub struct LaunchOptions {
    pub wine_prefix: Option<PathBuf>,
    pub proton_path: Option<PathBuf>,
    pub game_id: Option<String>,
    pub launch_options: Option<String>,
    pub use_mangohud: bool,
    pub use_gamemode: bool,
    pub proton_log: bool,
    /// The game ("shop:objectId") whose launcher window gets the
    /// compatibility layer's statuses.
    pub status_key: Option<String>,
    pub extra_env: Vec<(String, String)>,
    pub preload: Option<String>,
}

/// How often the umu log is read during setup.
#[cfg(unix)]
const LOG_POLL: std::time::Duration = std::time::Duration::from_millis(500);

/// The tail of the umu log during setup: progress lines become statuses
/// until `stop` is set (then the rest is read and flushed).
#[cfg(unix)]
fn watch_setup(
    log: PathBuf,
    offset: u64,
    key: String,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Option<std::thread::JoinHandle<()>> {
    use std::io::{Read, Seek, SeekFrom};
    use std::sync::atomic::Ordering;
    crate::launcher_status::report_umu(&key, crate::launcher_status::UmuStatus::Progress(None));
    std::thread::Builder::new()
        .name("umu-setup".into())
        .spawn(move || {
            let mut monitor = OutputMonitor::default();
            let mut position = offset;
            let mut pending: Vec<u8> = Vec::new();
            let report = |events: Vec<OutputEvent>| {
                for event in events {
                    if let OutputEvent::Progress(message) = event {
                        crate::launcher_status::report_umu(
                            &key,
                            crate::launcher_status::UmuStatus::Progress(Some(message)),
                        );
                    }
                }
            };
            loop {
                let stopping = stop.load(Ordering::SeqCst);
                if file_size(&log) > position
                    && let Ok(mut file) = std::fs::File::open(&log)
                    && file.seek(SeekFrom::Start(position)).is_ok()
                {
                    let mut bytes = Vec::new();
                    if let Ok(read) = file.take(1024 * 1024).read_to_end(&mut bytes) {
                        position += read as u64;
                        pending.extend_from_slice(&bytes);
                        // a character cut off at the end waits for the rest
                        let valid = match std::str::from_utf8(&pending) {
                            Err(e) if e.error_len().is_none() => e.valid_up_to(),
                            _ => pending.len(),
                        };
                        let text = String::from_utf8_lossy(&pending[..valid]).into_owned();
                        pending.drain(..valid);
                        report(monitor.feed(&text));
                    }
                }
                if stopping {
                    report(monitor.flush());
                    return;
                }
                std::thread::sleep(LOG_POLL);
            }
        })
        .ok()
}

/// umu-run exiting sooner than this failed to start.
pub const QUICK_EXIT_MS: u64 = 3000;

#[cfg(unix)]
fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// The output umu-run wrote to its log since `offset`, run through the monitor.
#[cfg(unix)]
fn monitor_from(log: &Path, offset: u64) -> OutputMonitor {
    use std::io::{Read, Seek, SeekFrom};
    let mut monitor = OutputMonitor::default();
    if let Ok(mut file) = std::fs::File::open(log)
        && file.seek(SeekFrom::Start(offset)).is_ok()
    {
        let mut bytes = Vec::new();
        let _ = file.take(8 * 1024 * 1024).read_to_end(&mut bytes);
        monitor.feed(&String::from_utf8_lossy(&bytes));
        monitor.flush();
    }
    monitor
}

#[cfg(unix)]
fn exit_parts(status: std::process::ExitStatus) -> (Option<i32>, Option<String>) {
    use std::os::unix::process::ExitStatusExt;
    (
        status.code(),
        status.signal().map(|s| match s {
            9 => "SIGKILL".to_string(),
            15 => "SIGTERM".to_string(),
            6 => "SIGABRT".to_string(),
            11 => "SIGSEGV".to_string(),
            2 => "SIGINT".to_string(),
            other => format!("signal {other}"),
        }),
    )
}

/// Starts the game through umu-run with its output in the game's umu log.
/// Ok(pid) once umu-run has kept running for 3 seconds; an earlier exit is
/// the launch failure, with the reason umu printed.
#[cfg(unix)]
pub fn launch_executable(executable: &str, options: &LaunchOptions) -> Result<u32, String> {
    launch_executable_observed(executable, options, None).map_err(|e| e.message)
}

/// umu-run exited early, or any other failure to start it (those carry
/// their message as `failure_message` too).
#[derive(Clone, Debug)]
pub struct EarlyExit {
    pub code: Option<i32>,
    /// What umu printed about a setup failure; None for a plain early exit
    /// (the program itself ended within the first 3 seconds).
    pub failure_message: Option<String>,
    pub message: String,
}

#[cfg(unix)]
impl EarlyExit {
    fn failed(message: String) -> Self {
        EarlyExit {
            code: None,
            failure_message: Some(message.clone()),
            message,
        }
    }
}

/// The exit code once umu-run ends.
pub type OnExit = Box<dyn FnOnce(Option<i32>) + Send>;

/// [`launch_executable`] with an `on_exit` callback (game installers wait
/// for it), called when a launch that got past the 3 seconds ends.
#[cfg(unix)]
pub fn launch_executable_observed(
    executable: &str,
    options: &LaunchOptions,
    on_exit: Option<OnExit>,
) -> Result<u32, EarlyExit> {
    if hydra_core::test_mode::block("game launch (umu)") {
        return Err(EarlyExit::failed("Big Picture test run: no launch".into()));
    }
    use std::collections::BTreeMap;
    use std::process::Stdio;
    use std::time::Duration;

    let logs = logs_dir().ok_or_else(|| EarlyExit::failed("no user data folder".into()))?;
    let log = log_path(&logs, options.game_id.as_deref());
    let umu = binary();
    let python = compatible_python();
    let umu_text = umu.to_string_lossy().to_string();
    let (base, base_args) = match &python {
        Some(python) => (
            python.clone(),
            vec![umu_text.clone(), executable.to_string()],
        ),
        None => (umu_text.clone(), vec![executable.to_string()]),
    };
    let wrappers: Vec<String> = if options.use_gamemode {
        vec!["gamemoderun".into()]
    } else {
        Vec::new()
    };
    let resolved = crate::args::resolve_launch_command(
        &base,
        &base_args,
        options.launch_options.as_deref(),
        &wrappers,
    );
    let _ = std::fs::create_dir_all(&logs);
    ensure_executable(&umu);

    let mut env: BTreeMap<String, String> = BTreeMap::new();
    env.insert("PROTON_LOG".into(), proton_log_value(options.proton_log));
    if let Some(id) = &options.game_id {
        env.insert("GAMEID".into(), format!("umu-{id}"));
    }
    if let Some(prefix) = &options.wine_prefix {
        env.insert("WINEPREFIX".into(), prefix.to_string_lossy().into());
    }
    if let Some(proton) = &options.proton_path {
        env.insert("PROTONPATH".into(), proton.to_string_lossy().into());
    }
    if options.use_mangohud {
        env.insert("MANGOHUD".into(), "1".into());
    }
    env.extend(resolved.env.clone());
    env.extend(options.extra_env.iter().cloned());
    if let Some((name, value)) = crate::overlay::preload_environment(options.preload.clone(), &env)
    {
        env.insert(name.into(), value);
    }

    let command_line = format!(
        "{} {}{}",
        env.iter()
            .map(|(k, v)| format!("{k}={}", shell_quote(v)))
            .collect::<Vec<_>>()
            .join(" "),
        shell_quote(&resolved.command),
        if resolved.args.is_empty() {
            String::new()
        } else {
            format!(
                " {}",
                resolved
                    .args
                    .iter()
                    .map(|a| shell_quote(a))
                    .collect::<Vec<_>>()
                    .join(" ")
            )
        }
    );
    append_header(
        &logs,
        &log,
        &format!(
            "\n[{}] Launching with umu-run\nCommand: {command_line}\n",
            hydra_core::library_actions::now_iso()
        ),
    );
    log::info!(
        "Launching game with umu-run: {command_line} (log {})",
        log.display()
    );

    let offset = file_size(&log);
    let output = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .map_err(|e| EarlyExit::failed(format!("umu log: {e}")))?;
    let errors = output
        .try_clone()
        .map_err(|e| EarlyExit::failed(format!("umu log: {e}")))?;
    let working_directory = Path::new(executable)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let mut command = hydra_core::process::command(&resolved.command);
    crate::restore_startup_environment(&mut command);
    command
        .args(&resolved.args)
        .envs(&env)
        .current_dir(working_directory)
        .stdin(Stdio::null())
        .stdout(Stdio::from(output))
        .stderr(Stdio::from(errors));
    crate::detach(&mut command);
    let mut child = command.spawn().map_err(|e| {
        let message = format!("Failed to spawn umu-run ({}): {e}", resolved.command);
        append(
            &log,
            &format!("[{}] {message}\n", hydra_core::library_actions::now_iso()),
        );
        EarlyExit::failed(message)
    })?;
    let pid = child.id();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let setup = options
        .status_key
        .clone()
        .and_then(|key| watch_setup(log.clone(), offset, key, stop.clone()));
    let finish_setup = move |setup: Option<std::thread::JoinHandle<()>>| {
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(setup) = setup {
            let _ = setup.join();
        }
    };

    // An exit within the threshold is a failed launch.
    let deadline = std::time::Instant::now() + Duration::from_millis(QUICK_EXIT_MS);
    while std::time::Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            let (code, signal) = exit_parts(status);
            let monitor = monitor_from(&log, offset);
            let message = format!(
                "umu-run exited early with code={} signal={}{}",
                code.map_or("null".into(), |c| c.to_string()),
                signal.as_deref().unwrap_or("null"),
                monitor
                    .failure_message()
                    .map(|m| format!(": {m}"))
                    .unwrap_or_default()
            );
            append(
                &log,
                &format!("[{}] {message}\n", hydra_core::library_actions::now_iso()),
            );
            finish_setup(setup);
            return Err(EarlyExit {
                code,
                failure_message: monitor.failure_message().map(str::to_string),
                message,
            });
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    // Still running: watch for a late failure (setup that died after the
    // threshold) and reap the process when it ends.
    let log_for_exit = log.clone();
    let status_key = options.status_key.clone();
    std::thread::Builder::new()
        .name("umu-run".into())
        .spawn(move || {
            let Ok(status) = child.wait() else { return };
            finish_setup(setup);
            let (code, signal) = exit_parts(status);
            let monitor = monitor_from(&log_for_exit, offset);
            let detected = status_key
                .as_deref()
                .is_some_and(crate::launcher_status::game_detected);
            match setup_failure_message(
                code,
                signal.as_deref(),
                monitor.failure_message(),
                monitor.has_fatal_error(),
                detected,
            ) {
                Some(message) => {
                    log::error!(
                        "umu-run failed after the game launch started: {message} (log {})",
                        log_for_exit.display()
                    );
                    if let Some(key) = &status_key {
                        crate::launcher_status::report_umu(
                            key,
                            crate::launcher_status::UmuStatus::Failed(message),
                        );
                    }
                }
                // Ready
                None => {
                    if let Some(key) = &status_key {
                        crate::launcher_status::report_umu(
                            key,
                            crate::launcher_status::UmuStatus::Ready,
                        );
                    }
                }
            }
            if let Some(on_exit) = on_exit {
                on_exit(code);
            }
        })
        .ok();
    Ok(pid)
}

// ---- Installed Proton versions --------------------------------------------

/// An installed Proton.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtonVersion {
    pub name: String,
    pub path: PathBuf,
    /// "steam" | "compatibility_tools"
    pub source: &'static str,
}

/// Where Steam installs live under the home folder.
fn steam_roots(home: &Path) -> Vec<PathBuf> {
    [
        ".steam/steam",
        ".local/share/Steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        ".var/app/com.valvesoftware.Steam/data/Steam",
        "snap/steam/common/.local/share/Steam",
    ]
    .iter()
    .map(|segments| home.join(segments))
    .collect()
}

/// The "path" values of steamapps/libraryfolders.vdf.
pub fn library_folder_paths(vdf: &str) -> Vec<String> {
    vdf.lines()
        .filter_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix("\"path\"")?.trim();
            let value = rest.strip_prefix('"')?.strip_suffix('"')?;
            Some(value.replace("\\\\", "\\"))
        })
        .collect()
}

/// On Linux, the first Steam root with a libraryfolders.vdf, plus its
/// libraries.
fn steam_library_folders(home: &Path) -> Vec<PathBuf> {
    for root in steam_roots(home) {
        if !root.exists() {
            continue;
        }
        for manifest in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
            let Ok(text) = std::fs::read_to_string(root.join(manifest)) else {
                continue;
            };
            let mut folders = vec![root.clone()];
            for path in library_folder_paths(&text) {
                let path = PathBuf::from(path);
                if !folders.contains(&path) {
                    folders.push(path);
                }
            }
            return folders;
        }
        return vec![root];
    }
    Vec::new()
}

fn proton_dirs(parent: &Path, name_filter: impl Fn(&str) -> bool) -> Vec<(PathBuf, String)> {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            (name_filter(&name) && is_valid_proton_path(&e.path())).then(|| (e.path(), name))
        })
        .collect()
}

/// Steam compatibility tools installed as Flatpak extensions
/// (com.valvesoftware.Steam.CompatibilityTool.*).
fn flatpak_tools(home: &Path) -> Vec<(PathBuf, String)> {
    const PREFIX: &str = "com.valvesoftware.Steam.CompatibilityTool.";
    let dirs = |p: &Path| -> Vec<String> {
        std::fs::read_dir(p)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut tools = Vec::new();
    for installation in [
        PathBuf::from("/var/lib/flatpak"),
        home.join(".local/share/flatpak"),
    ] {
        let runtime = installation.join("runtime");
        for extension in dirs(&runtime).into_iter().filter(|e| e.starts_with(PREFIX)) {
            let extension_root = runtime.join(&extension);
            for arch in dirs(&extension_root) {
                for branch in dirs(&extension_root.join(&arch)) {
                    let tool = extension_root
                        .join(&arch)
                        .join(&branch)
                        .join("active/files");
                    if !is_valid_proton_path(&tool) {
                        continue;
                    }
                    let Ok(real) = tool.canonicalize() else {
                        continue;
                    };
                    let display = std::fs::read_to_string(real.join("compatibilitytool.vdf"))
                        .ok()
                        .and_then(|text| {
                            let at = text.find("\"display_name\"")?;
                            let rest = text[at + 14..].trim_start().strip_prefix('"')?;
                            Some(rest[..rest.find('"')?].trim().to_string())
                        })
                        .filter(|n| !n.is_empty());
                    let branch_label = if branch == "stable" {
                        String::new()
                    } else {
                        format!(" {branch}")
                    };
                    let name = display.unwrap_or_else(|| {
                        format!("{} (Flatpak{branch_label})", &extension[PREFIX.len()..])
                    });
                    tools.push((real, name));
                }
            }
        }
    }
    tools
}

/// Proton in Steam libraries, custom tools in compatibilitytools.d, and
/// Flatpak tools; unique by real path, by name.
pub fn installed_proton_versions(home: &Path) -> Vec<ProtonVersion> {
    let mut versions: Vec<ProtonVersion> = Vec::new();
    let mut commons: Vec<PathBuf> = Vec::new();
    for root in steam_roots(home)
        .into_iter()
        .chain(steam_library_folders(home))
    {
        let common = root.join("steamapps/common");
        if !commons.contains(&common) {
            commons.push(common);
        }
    }
    for common in commons {
        for (path, _) in proton_dirs(&common, |name| name.starts_with("Proton")) {
            if let Ok(real) = path.canonicalize() {
                versions.push(ProtonVersion {
                    name: real
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into(),
                    path: real,
                    source: "steam",
                });
            }
        }
    }
    let tool_dirs = steam_roots(home)
        .into_iter()
        .map(|root| root.join("compatibilitytools.d"))
        .chain(std::iter::once(PathBuf::from(
            "/usr/share/steam/compatibilitytools.d",
        )));
    for dir in tool_dirs {
        for (path, _) in proton_dirs(&dir, |_| true) {
            if let Ok(real) = path.canonicalize() {
                versions.push(ProtonVersion {
                    name: real
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into(),
                    path: real,
                    source: "compatibility_tools",
                });
            }
        }
    }
    for (path, name) in flatpak_tools(home) {
        versions.push(ProtonVersion {
            name,
            path,
            source: "compatibility_tools",
        });
    }
    // Unique by path (the last one wins), sorted by name with
    // `locale_compare` (proton-cachyos-slr next to Proton-CachyOS, not
    // after every capitalized name)
    let mut unique: Vec<ProtonVersion> = Vec::new();
    for version in versions {
        if let Some(existing) = unique.iter_mut().find(|v| v.path == version.path) {
            *existing = version;
        } else {
            unique.push(version);
        }
    }
    unique.sort_by(|a, b| hydra_core::library::locale_compare(&a.name, &b.name));
    unique
}

/// A valid prefix is a success whatever umu-run exited with (`Ok(true)`: a
/// non-zero exit was accepted); an invalid one is the error.
pub fn evaluate_prefix_preparation(
    code: Option<i32>,
    signal: Option<&str>,
    prefix_valid: bool,
) -> Result<bool, String> {
    if prefix_valid {
        return Ok(code != Some(0) || signal.is_some());
    }
    Err(format!(
        "umu-run prefix preparation left an invalid prefix with code={} signal={}",
        code.map_or("null".to_string(), |c| c.to_string()),
        signal.unwrap_or("null")
    ))
}

/// `umu-run createprefix` for `prefix` (WINEPREFIX, GAMEID=umu-<id>,
/// PROTONPATH, PROTON_LOG from `proton_log`), run from the home folder
/// with its output in the game's umu log; `status_key`'s launcher window
/// gets the setup progress. Ok once the prefix is a valid Wine prefix.
#[cfg(unix)]
pub fn prepare_prefix(
    prefix: &Path,
    proton_path: Option<&Path>,
    game_id: Option<&str>,
    status_key: Option<&str>,
    proton_log: bool,
) -> Result<(), String> {
    use std::process::Stdio;

    let logs = logs_dir().ok_or_else(|| "no user data folder".to_string())?;
    let log = log_path(&logs, game_id);
    let umu = binary();
    let umu_text = umu.to_string_lossy().to_string();
    let (command, args) = match compatible_python() {
        Some(python) => (python, vec![umu_text, "createprefix".to_string()]),
        None => (umu_text, vec!["createprefix".to_string()]),
    };
    let mut env: Vec<(String, String)> = vec![
        ("PROTON_LOG".into(), proton_log_value(proton_log)),
        ("WINEPREFIX".into(), prefix.to_string_lossy().into()),
    ];
    if let Some(id) = game_id {
        env.push(("GAMEID".into(), format!("umu-{id}")));
    }
    if let Some(proton) = proton_path {
        env.push(("PROTONPATH".into(), proton.to_string_lossy().into()));
    }
    let _ = std::fs::create_dir_all(&logs);
    if let Some(parent) = prefix.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    ensure_executable(&umu);
    append_header(
        &logs,
        &log,
        &format!(
            "\n[{}] Preparing Wine prefix with umu-run\n",
            hydra_core::library_actions::now_iso()
        ),
    );
    log::info!(
        "Preparing Wine prefix with umu-run: {command} {args:?} {env:?} (log {})",
        log.display()
    );
    let offset = file_size(&log);
    let output = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .map_err(|e| format!("umu log: {e}"))?;
    let errors = output.try_clone().map_err(|e| format!("umu log: {e}"))?;
    let mut child = hydra_core::process::command(&command)
        .args(&args)
        .envs(env)
        .current_dir(crate::wine::home())
        .stdin(Stdio::null())
        .stdout(Stdio::from(output))
        .stderr(Stdio::from(errors))
        .spawn()
        .map_err(|e| {
            log::error!(
                "Failed to start umu-run prefix preparation: {e} (log {})",
                log.display()
            );
            e.to_string()
        })?;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let setup =
        status_key.and_then(|key| watch_setup(log.clone(), offset, key.to_string(), stop.clone()));
    let status = child.wait();
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    if let Some(setup) = setup {
        let _ = setup.join();
    }
    let status = status.map_err(|e| e.to_string())?;
    let (code, signal) = exit_parts(status);
    let prefix_valid = crate::wine::validate_prefix(prefix);
    match evaluate_prefix_preparation(code, signal.as_deref(), prefix_valid) {
        Ok(accepted_non_zero) => {
            if accepted_non_zero {
                log::warn!(
                    "umu-run returned a non-zero exit after preparing a valid prefix (code {code:?}, signal {signal:?}, log {})",
                    log.display()
                );
            }
            Ok(())
        }
        Err(message) => {
            let monitor = monitor_from(&log, offset);
            let message = match monitor.failure_message() {
                Some(failure) => format!("{message}: {failure}"),
                None => message,
            };
            log::error!(
                "umu-run failed to prepare a valid Wine prefix: {message} (log {})",
                log.display()
            );
            Err(message)
        }
    }
}

#[cfg(not(unix))]
pub fn prepare_prefix(
    _prefix: &Path,
    _proton_path: Option<&Path>,
    _game_id: Option<&str>,
    _status_key: Option<&str>,
    _proton_log: bool,
) -> Result<(), String> {
    Err("umu-run runs on Linux only".into())
}

/// The repository root in debug builds (the sidecars' dev location);
/// release builds look beside the executable only, and carry no source path.
fn dev_root() -> PathBuf {
    #[cfg(debug_assertions)]
    {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }
    #[cfg(not(debug_assertions))]
    {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::OutputMonitor;

    fn failure(output: &str) -> Option<String> {
        let mut monitor = OutputMonitor::default();
        monitor.feed(output);
        monitor.flush();
        monitor.failure_message().map(str::to_string)
    }

    #[test]
    fn tells_setup_failures_from_the_games_own_errors() {
        let crash = "Traceback (most recent call last):\n  File \"proton\", line 1, in <module>\nFileNotFoundError: gone\n";
        let game = "NullReferenceException: Object reference not set\n";
        let started = "Proton: Executable is a unix path, launching with 'umu.exe'.\n";

        assert_eq!(failure(crash).as_deref(), Some("FileNotFoundError: gone"));
        assert_eq!(
            failure("pv-adverb[12]: E: no runtime\n").as_deref(),
            Some("no runtime")
        );
        assert_eq!(failure(game), None);
        assert_eq!(failure(&format!("{started}ERROR: {game}")), None);
        assert_eq!(
            failure(&format!("{crash}{started}{game}")).as_deref(),
            Some("FileNotFoundError: gone")
        );
    }
}
