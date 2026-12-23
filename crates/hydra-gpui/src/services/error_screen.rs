//! The error screen: when a page fails to render, a fallback takes the
//! place of the whole app, with Restart (the app again, on "/") and Copy
//! error.
//!
//! A page that fails is a panic on the UI thread, and GPUI isn't
//! unwind-safe: a panic inside an entity update leaves App's pending-update
//! count raised (effects never flush again) and drops the entity's lease, so
//! the process can't catch it and keep drawing. The panic hook (after
//! hydra_core::logger's has logged it) writes the report to a temp file and
//! starts the app again with `--error-report <file>`. That run waits for the
//! crashed one to exit, then shows the fallback
//! (`components::error_fallback`) instead of the window's content until
//! Restart, which opens the app on "/".
//!
//! Real panics stay visible: the default hook still prints them, the log
//! has the message and the backtrace, and the screen shows both. A panic in
//! the first ARM_AFTER of drawing the app (at startup, or right after
//! Restart) keeps the native crash dialog, so a page that fails at once
//! can't restart in a loop.
//!
//! `HYDRA_DEV_PAGE_PANIC=<seconds>`: that long after startup the shell's
//! next render panics (a hidden window never draws: its UI thread panics
//! instead). The restarted run doesn't inherit it.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The argument the restarted run gets.
const ARG: &str = "--error-report";
/// How long the app must have drawn before a panic restarts it.
const ARM_AFTER: Duration = Duration::from_secs(5);
/// How long the restarted run waits for the crashed one to let go of the
/// single-instance lock and the database.
const WAIT_FOR_CRASHED: Duration = Duration::from_secs(15);
const DEV_PANIC: &str = "HYDRA_DEV_PAGE_PANIC";

/// What the error screen shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// The crashed run (the restarted one waits for it).
    pub pid: u32,
    /// The panic's message.
    pub message: String,
    /// Where the panic came from: `file:line:column (function)`.
    pub origin: Option<String>,
    /// The backtrace from the panic down.
    pub stack: String,
}

impl Report {
    fn to_json(&self) -> String {
        json!({
            "pid": self.pid,
            "message": self.message,
            "origin": self.origin,
            "stack": self.stack,
        })
        .to_string()
    }

    fn from_json(text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
        Some(Report {
            pid: u32::try_from(value.get("pid")?.as_u64()?).ok()?,
            message: text("message")?,
            origin: text("origin"),
            stack: text("stack").unwrap_or_default(),
        })
    }

    /// What Copy error puts on the clipboard.
    pub fn copy_text(&self) -> String {
        [
            self.message.clone(),
            self.origin
                .as_ref()
                .map(|o| format!("Origin: {o}"))
                .unwrap_or_default(),
            self.stack.clone(),
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
    }
}

/// This run's report, until Restart.
static REPORT: Mutex<Option<Report>> = Mutex::new(None);
/// When the window started drawing the app (unset while the fallback shows).
static ARMED_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// HYDRA_DEV_PAGE_PANIC's time came: the shell's next render panics.
static DEV_PANIC_DUE: AtomicBool = AtomicBool::new(false);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The reports live in the temp folder, by the crashed run's pid; only such
/// a path is read (and removed).
fn report_path(pid: u32) -> PathBuf {
    std::env::temp_dir().join(format!("hydra-error-report-{pid}.json"))
}

fn is_report_path(path: &Path) -> bool {
    let named = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix("hydra-error-report-"))
        .and_then(|n| n.strip_suffix(".json"))
        .is_some_and(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()));
    named && path.parent() == Some(std::env::temp_dir().as_path())
}

/// `main`, before the single-instance lock: a run started with
/// `--error-report <file>` reads (and removes) the report and waits for the
/// crashed run to exit. Also starts HYDRA_DEV_PAGE_PANIC's clock.
pub fn take_report(args: &[String]) {
    start_dev_panic();
    let Some(path) = args
        .iter()
        .position(|a| a == ARG)
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
    else {
        return;
    };
    if !is_report_path(&path) {
        eprintln!("error screen: ignoring {}", path.display());
        return;
    }
    let report = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| Report::from_json(&text));
    let _ = std::fs::remove_file(&path);
    let Some(report) = report else {
        eprintln!("error screen: no report at {}", path.display());
        return;
    };
    hydra_update::apply::wait_for_exit(report.pid, WAIT_FOR_CRASHED);
    eprintln!(
        "error screen: run {} stopped: {}",
        report.pid, report.message
    );
    *lock(&REPORT) = Some(report);
}

/// The fallback shows (the shell draws it instead of the app).
pub fn report() -> Option<Report> {
    lock(&REPORT).clone()
}

/// The shell drew the app: panics restart it once ARM_AFTER has passed.
/// Also fires HYDRA_DEV_PAGE_PANIC.
pub fn arm() {
    lock(&ARMED_AT).get_or_insert_with(Instant::now);
    if DEV_PANIC_DUE.swap(false, Ordering::SeqCst) {
        panic!("{DEV_PANIC}: a page panicked while it rendered");
    }
}

/// HYDRA_DEV_PAGE_PANIC's clock (from `take_report`): once it runs out the
/// shell's next render panics. A hidden window (`--hidden` test runs on
/// Windows) never draws, so then the UI thread panics right there, as if
/// the app had been drawn long enough.
fn start_dev_panic() {
    let Some(after) = std::env::var(DEV_PANIC)
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|s| s.is_finite() && *s >= 0.0)
    else {
        return;
    };
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs_f32(after));
        DEV_PANIC_DUE.store(true, Ordering::SeqCst);
        crate::ui_thread::invoke(|cx| cx.refresh_windows());
        std::thread::sleep(Duration::from_secs(1));
        crate::ui_thread::invoke(|_| {
            if DEV_PANIC_DUE.load(Ordering::SeqCst) {
                let mut armed = lock(&ARMED_AT);
                *armed = Instant::now().checked_sub(ARM_AFTER);
                drop(armed);
                panic!("{DEV_PANIC}: the UI thread panicked (the window didn't draw)");
            }
        });
    });
}

/// Restart: the app again, on "/"; panics restart it again once it has
/// drawn for ARM_AFTER.
pub fn restart(cx: &mut gpui::App) {
    *lock(&REPORT) = None;
    *lock(&ARMED_AT) = None;
    log::info!("Restarting the app from the error screen");
    crate::shell::reset_to("/", cx);
}

/// The panic hook, on the UI thread: once the app has drawn for
/// ARM_AFTER, writes the report and starts the app again on the
/// error screen. True when it did (the caller exits instead of showing the
/// native crash dialog).
pub fn on_ui_panic(info: &std::panic::PanicHookInfo<'_>, message: &str) -> bool {
    let backtrace = std::backtrace::Backtrace::force_capture().to_string();
    let (stack, function) = trim_stack(&backtrace);
    let origin = info.location().map(|l| {
        format_origin(
            &clean_file(l.file()),
            l.line(),
            l.column(),
            function.as_deref(),
        )
    });
    let message = if message.is_empty() {
        "Unknown error".to_string()
    } else {
        message.to_string()
    };
    // hydra_core::logger's hook has logged it ("Unhandled panic in thread")
    let armed = lock(&ARMED_AT).is_some_and(|at| at.elapsed() >= ARM_AFTER);
    if !armed {
        return false;
    }
    let report = Report {
        pid: std::process::id(),
        message,
        origin,
        stack,
    };
    let path = report_path(report.pid);
    if let Err(error) = std::fs::write(&path, report.to_json()) {
        log::error!("error screen: could not write the report: {error}");
        return false;
    }
    match relaunch(&path) {
        Ok(()) => {
            eprintln!("error screen: restarted the app on the error screen");
            true
        }
        Err(error) => {
            log::error!("error screen: could not restart the app: {error}");
            let _ = std::fs::remove_file(&path);
            false
        }
    }
}

/// The program this run came from (the AppImage, not its mount).
fn current_program() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
}

/// This run's arguments for the restarted one: the route, game and link
/// arguments go (it opens on "/"), and `--hidden` stays only for scripted
/// runs (`--quit-after`): the user should see the error.
fn forwarded_args(args: &[String]) -> Vec<String> {
    let scripted = args.iter().any(|a| a == "--quit-after");
    let mut out = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--path" | "--game" | "--updated-from" | ARG => {
                it.next();
            }
            "--hidden" if !scripted => {}
            link if link.starts_with("hydralauncher://") => {}
            _ => out.push(arg.clone()),
        }
    }
    out
}

fn relaunch(report: &Path) -> std::io::Result<()> {
    if hydra_core::test_mode::block("relaunch after a crash") {
        return Ok(());
    }
    let program = current_program().ok_or_else(|| std::io::Error::other("no program path"))?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut command = hydra_core::process::command(&program);
    command.args(forwarded_args(&args)).arg(ARG).arg(report);
    if let Some(dir) = program.parent() {
        command.current_dir(dir);
    }
    // the AppImage runtime sets these for its own child
    for var in ["APPDIR", "APPIMAGE", "ARGV0", "OWD", DEV_PANIC] {
        command.env_remove(var);
    }
    hydra_update::apply::spawn_detached(&mut command).map(|_| ())
}

/// The path from `src/` on, else the file name.
fn clean_file(raw: &str) -> String {
    let file = raw.replace('\\', "/");
    match file.find("/src/") {
        Some(i) => file[i + 1..].to_string(),
        None => file.rsplit('/').next().unwrap_or(&file).to_string(),
    }
}

fn format_origin(file: &str, line: u32, column: u32, function: Option<&str>) -> String {
    let location = format!("{file}:{line}:{column}");
    match function {
        Some(function) => format!("{location} ({function})"),
        None => location,
    }
}

/// The frames a backtrace's reader skips for the origin: the runtime's own
/// frames.
fn is_runtime_frame(symbol: &str) -> bool {
    const PREFIXES: [&str; 11] = [
        "std::",
        "core::",
        "alloc::",
        "<std::",
        "<core::",
        "<alloc::",
        "backtrace::",
        "rust_begin_unwind",
        "rust_panic",
        "__rust",
        "hydra::startup::install_panic_hook",
    ];
    PREFIXES.iter().any(|p| symbol.starts_with(p)) || symbol.contains("panic_hook")
}

/// A symbol without its `::h0123456789abcdef` hash.
fn strip_hash(symbol: &str) -> &str {
    match symbol.rfind("::h") {
        Some(i)
            if symbol.len() - i == 19 && symbol[i + 3..].bytes().all(|b| b.is_ascii_hexdigit()) =>
        {
            &symbol[..i]
        }
        _ => symbol,
    }
}

/// The backtrace from the panic down (Rust's short backtrace: between
/// `__rust_end_short_backtrace` and `__rust_begin_short_backtrace`), frames
/// numbered from 0, plus the first frame that isn't the runtime's (the
/// origin's function).
fn trim_stack(backtrace: &str) -> (String, Option<String>) {
    // (symbol, its "at file:line" lines)
    let mut frames: Vec<(String, Vec<String>)> = Vec::new();
    for line in backtrace.lines() {
        let trimmed = line.trim_start();
        if let Some((index, symbol)) = trimmed.split_once(": ")
            && !index.is_empty()
            && index.bytes().all(|b| b.is_ascii_digit())
        {
            frames.push((strip_hash(symbol.trim()).to_string(), Vec::new()));
        } else if trimmed.starts_with("at ")
            && let Some((_, at)) = frames.last_mut()
        {
            at.push(trimmed.to_string());
        }
    }
    let start = frames
        .iter()
        .rposition(|(s, _)| s.contains("__rust_end_short_backtrace"))
        .map_or(0, |i| i + 1);
    let end = frames
        .iter()
        .skip(start)
        .position(|(s, _)| s.contains("__rust_begin_short_backtrace"))
        .map_or(frames.len(), |i| start + i);
    let frames = &frames[start..end];
    let function = frames
        .iter()
        .map(|(s, _)| s.as_str())
        .find(|s| !is_runtime_frame(s))
        .map(str::to_string);
    let stack = frames
        .iter()
        .enumerate()
        .map(|(i, (symbol, at))| {
            let mut frame = format!("{i:>4}: {symbol}");
            // the location under its frame, indented less than Rust's 13
            // spaces so fewer paths wrap in the 640px box
            for line in at {
                frame.push_str("\n      ");
                frame.push_str(line);
            }
            frame
        })
        .collect::<Vec<_>>()
        .join("\n");
    (stack, function)
}
