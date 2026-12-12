//! The app's log files, behind the `log` facade.
//!
//! Every crate logs with `log::error!` / `warn!` / `info!` / `debug!`. The
//! target picks the scope:
//!
//! | target | file |
//! |---|---|
//! | `"achievements"` | `achievements.txt` |
//! | `"steam-sync"` | by level, as `main` |
//! | `"network"` | `network.txt` |
//! | `"renderer"` (the UI's own lines) | by level, as `main` |
//! | anything else from a `hydra*` crate (scope `main`) | `error.txt` (error), `info.txt` (info), `logs.txt` (warn, debug) |
//!
//! The files live in `<userData>/logs` (`logs-staging` on staging), lines use
//! electron-log's format (`[2026-11-08 03:04:01.304] [info]  (main)         text`),
//! and a file over 1 MiB is renamed to `<name>.old.txt` before the next line.
//! Records from other crates (reqwest, rustls, ...) are dropped: the files
//! only hold the app's own lines.
//!
//! Writes are unbuffered appends under a lock, so a crash loses nothing
//! already logged. Every line goes through [`redact`] first: tokens,
//! passwords, emails and token-carrying URL parameters never reach the
//! files.
//!
//! [`init`] also logs panics (with a backtrace) and, on Windows, unhandled
//! native exceptions to `error.txt`.
//!
//! [`set_hooks`] tells the analytics where errors, panics and crashes happen:
//! the place in the code, and for an error the code read from its text (an
//! HTTP status, an OS error number, ...), never the text itself. Errors of every
//! scope above count, except the network log's.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use log::{Level, LevelFilter, Log, Metadata, Record};
use regex::Regex;

/// A file over this size is renamed to `<name>.old.txt`.
const MAX_SIZE: u64 = 1024 * 1024;
/// The longest scope label ("achievements"), so labels line up.
const LABEL_LENGTH: usize = 12;

#[cfg(windows)]
const EOL: &str = "\r\n";
#[cfg(not(windows))]
const EOL: &str = "\n";

pub const SCOPE_MAIN: &str = "main";
pub const SCOPE_ACHIEVEMENTS: &str = "achievements";
pub const SCOPE_STEAM_SYNC: &str = "steam-sync";
pub const SCOPE_NETWORK: &str = "network";
pub const SCOPE_RENDERER: &str = "renderer";

/// The logs folder's name: `logs`, or `logs-staging` when the API URL is
/// staging.
pub fn logs_dir_name() -> &'static str {
    if crate::config::is_staging() {
        "logs-staging"
    } else {
        "logs"
    }
}

/// What the analytics are told. The panic hook, the exception filter and the
/// signal handler call theirs while the process may be dying, so these must not
/// wait for anything.
pub struct Hooks {
    /// An error was logged by Hydra's own code: its file, its line and its
    /// text (the analytics only read a code from it).
    pub error: fn(&str, u32, &str),
    /// A panic: its file and line, and the captured backtrace.
    pub panic: fn(&str, u32, &str),
    /// Windows: an unhandled native exception's code.
    pub exception: fn(u32),
    /// Unix: a fatal signal's name.
    pub signal: fn(&'static str),
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();

/// The first call wins.
pub fn set_hooks(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
}

struct OpenFile {
    file: File,
    size: u64,
}

struct Sink {
    dir: PathBuf,
    files: Mutex<HashMap<&'static str, OpenFile>>,
    echo: bool,
}

static SINK: OnceLock<Sink> = OnceLock::new();

/// Installs the logger writing into `logs_dir` (created when missing), the
/// panic hook and, on Windows, the unhandled-exception filter. Lines also go
/// to stderr, except the network log, unless `HYDRA_LOG_QUIET` is set.
/// Calling it twice keeps the first folder.
pub fn init(logs_dir: &Path) {
    let _ = std::fs::create_dir_all(logs_dir);
    let sink = Sink {
        dir: logs_dir.to_path_buf(),
        files: Mutex::new(HashMap::new()),
        echo: std::env::var_os("HYDRA_LOG_QUIET").is_none(),
    };
    if SINK.set(sink).is_err() {
        return;
    }
    static LOGGER: Logger = Logger;
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(LevelFilter::Debug);
    }
    install_panic_hook();
    #[cfg(windows)]
    windows_crash::install();
    #[cfg(unix)]
    unix_crash::install();
}

/// The folder [`init`] writes to.
pub fn logs_dir() -> Option<&'static Path> {
    SINK.get().map(|s| s.dir.as_path())
}

struct Logger;

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        scope_of(metadata.target()).is_some()
    }

    fn log(&self, record: &Record) {
        let Some(scope) = scope_of(record.target()) else {
            return;
        };
        let text = record.args().to_string();
        // Every scope of Hydra's own but the network log: it records each
        // request that failed, and the code that made the request logs the
        // failure itself.
        if record.level() == Level::Error
            && scope != SCOPE_NETWORK
            && let Some(hooks) = HOOKS.get()
            && let (Some(file), Some(line)) = (record.file(), record.line())
        {
            (hooks.error)(file, line, &text);
        }
        let Some(sink) = SINK.get() else {
            return;
        };
        sink.write(scope, record.level(), &text, false);
    }

    fn flush(&self) {}
}

/// The scope for a `log` target, or None for other crates' records.
fn scope_of(target: &str) -> Option<&'static str> {
    match target {
        SCOPE_ACHIEVEMENTS => Some(SCOPE_ACHIEVEMENTS),
        SCOPE_STEAM_SYNC => Some(SCOPE_STEAM_SYNC),
        SCOPE_NETWORK => Some(SCOPE_NETWORK),
        SCOPE_RENDERER => Some(SCOPE_RENDERER),
        SCOPE_MAIN => Some(SCOPE_MAIN),
        t if t.starts_with("hydra") => Some(SCOPE_MAIN),
        _ => None,
    }
}

/// electron-log's level names.
fn level_name(level: Level) -> &'static str {
    match level {
        Level::Error => "error",
        Level::Warn => "warn",
        Level::Info => "info",
        Level::Debug => "debug",
        Level::Trace => "silly",
    }
}

/// The file a line goes to.
fn file_name(scope: &str, level: Level) -> &'static str {
    if scope == SCOPE_NETWORK {
        return "network.txt";
    }
    if scope == SCOPE_ACHIEVEMENTS {
        return "achievements.txt";
    }
    match level {
        Level::Error => "error.txt",
        Level::Info => "info.txt",
        _ => "logs.txt",
    }
}

/// One line in electron-log's file format:
/// `[{y}-{m}-{d} {h}:{i}:{s}.{ms}] [{level}]{scope} {text}`, the level
/// padded to 5 and the scope label to the longest scope. The network log has
/// only its own scope, so its label isn't padded.
pub fn format_line(timestamp: &str, scope: &str, level: Level, text: &str) -> String {
    let level = format!("{}]", level_name(level));
    let label_length = if scope == SCOPE_NETWORK {
        SCOPE_NETWORK.len()
    } else {
        LABEL_LENGTH
    };
    let label = format!(" ({scope})");
    format!(
        "[{timestamp}] [{level:<6}{label:<width$} {text}",
        width = label_length + 3
    )
}

fn timestamp() -> String {
    chrono::Local::now()
        .format("%Y-%m-%d %H:%M:%S%.3f")
        .to_string()
}

impl Sink {
    /// `in_crash`: called from the panic hook or the exception filter, where
    /// the lock may be held by the failing thread; never wait for it there.
    fn write(&self, scope: &'static str, level: Level, text: &str, in_crash: bool) {
        let text = redact(text);
        let line = format_line(&timestamp(), scope, level, &text);
        // The console gets everything but the network log (request and
        // response bodies would drown the dev output; network.txt has them).
        if self.echo && scope != SCOPE_NETWORK {
            let _ = writeln!(std::io::stderr(), "{line}");
        }
        let name = file_name(scope, level);
        let mut files = if in_crash {
            match self.files.try_lock() {
                Ok(files) => files,
                Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    // Another thread is mid-write: append on a handle of our own.
                    if let Ok(mut file) = append(&self.dir.join(name)) {
                        let _ = file.write_all(format!("{line}{EOL}").as_bytes());
                    }
                    return;
                }
            }
        } else {
            self.files.lock().unwrap_or_else(|p| p.into_inner())
        };
        let path = self.dir.join(name);
        let needs_rotation = files.get(name).is_some_and(|f| f.size > MAX_SIZE)
            || (!files.contains_key(name) && file_size(&path) > MAX_SIZE);
        if needs_rotation {
            // Rotate: rename to <name>.old.txt, then start a new file.
            files.remove(name);
            let _ = std::fs::rename(&path, path.with_file_name(old_name(name)));
        }
        if !files.contains_key(name) {
            let Ok(file) = append(&path) else {
                return;
            };
            let size = file_size(&path);
            files.insert(name, OpenFile { file, size });
        }
        if let Some(open) = files.get_mut(name) {
            let bytes = format!("{line}{EOL}");
            if open.file.write_all(bytes.as_bytes()).is_ok() {
                open.size += bytes.len() as u64;
            } else {
                // The file went away (deleted logs folder): reopen next time.
                files.remove(name);
            }
        }
    }
}

fn append(path: &Path) -> std::io::Result<File> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    OpenOptions::new().create(true).append(true).open(path)
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn old_name(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) => format!("{stem}.old.{ext}"),
        None => format!("{name}.old"),
    }
}

/// Writes one line from a crash path (panic hook, exception filter).
fn crash_line(text: &str) {
    if let Some(sink) = SINK.get() {
        sink.write(SCOPE_MAIN, Level::Error, text, true);
    }
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("<unnamed>");
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "Box<dyn Any>".to_string());
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let backtrace = std::backtrace::Backtrace::force_capture();
        crash_line(&format!(
            "Unhandled panic in thread '{name}' at {location}: {message}{EOL}{backtrace}"
        ));
        if let Some(hooks) = HOOKS.get()
            && let Some(at) = info.location()
        {
            (hooks.panic)(at.file(), at.line(), &backtrace.to_string());
        }
        previous(info);
    }));
}

#[cfg(windows)]
mod windows_crash {
    //! SetUnhandledExceptionFilter: a native crash (an access violation in a
    //! C library, a stack overflow) never reaches the panic hook. Log its code
    //! and address, then let Windows Error Reporting continue as before.

    use std::ffi::c_void;

    #[repr(C)]
    struct ExceptionRecord {
        code: u32,
        flags: u32,
        record: *mut ExceptionRecord,
        address: *mut c_void,
    }

    #[repr(C)]
    struct ExceptionPointers {
        record: *mut ExceptionRecord,
        context: *mut c_void,
    }

    type Filter = Option<unsafe extern "system" fn(*const ExceptionPointers) -> i32>;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetUnhandledExceptionFilter(filter: Filter) -> Filter;
    }

    static PREVIOUS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

    /// EXCEPTION_CONTINUE_SEARCH
    const CONTINUE_SEARCH: i32 = 0;

    unsafe extern "system" fn on_exception(pointers: *const ExceptionPointers) -> i32 {
        // SAFETY: Windows passes valid EXCEPTION_POINTERS to the filter.
        let (code, address) = unsafe {
            pointers
                .as_ref()
                .and_then(|p| p.record.as_ref())
                .map(|r| (r.code, r.address as usize))
                .unwrap_or_default()
        };
        if let Some(hooks) = super::HOOKS.get() {
            (hooks.exception)(code);
        }
        super::crash_line(&format!(
            "Unhandled native exception 0x{code:08X} at 0x{address:X}"
        ));
        if let Some(&previous) = PREVIOUS.get()
            && previous != 0
        {
            // SAFETY: the value came from SetUnhandledExceptionFilter.
            let previous: unsafe extern "system" fn(*const ExceptionPointers) -> i32 =
                unsafe { std::mem::transmute(previous) };
            // SAFETY: forwarding the same pointers to the previous filter.
            return unsafe { previous(pointers) };
        }
        CONTINUE_SEARCH
    }

    pub fn install() {
        // SAFETY: installs a process-wide filter with a matching signature.
        let previous = unsafe { SetUnhandledExceptionFilter(Some(on_exception)) };
        let _ = PREVIOUS.set(previous.map(|f| f as usize).unwrap_or(0));
    }
}

#[cfg(unix)]
mod unix_crash {
    //! Fatal signals (SIGSEGV in a C library or the GPU driver, an abort, a
    //! stack overflow) never reach the panic hook. Log the signal and a
    //! backtrace, then die with the default action so the exit status and
    //! core dumps stay the same. Capturing a backtrace here is not
    //! async-signal-safe; the process is going down anyway, and a log line
    //! beats a silent exit.

    use std::sync::atomic::{AtomicBool, Ordering};

    static FIRED: AtomicBool = AtomicBool::new(false);

    const SIGNALS: [libc::c_int; 5] = [
        libc::SIGSEGV,
        libc::SIGBUS,
        libc::SIGILL,
        libc::SIGFPE,
        libc::SIGABRT,
    ];

    fn name(signal: libc::c_int) -> &'static str {
        match signal {
            libc::SIGSEGV => "SIGSEGV",
            libc::SIGBUS => "SIGBUS",
            libc::SIGILL => "SIGILL",
            libc::SIGFPE => "SIGFPE",
            libc::SIGABRT => "SIGABRT",
            _ => "signal",
        }
    }

    extern "C" fn on_signal(signal: libc::c_int) {
        if !FIRED.swap(true, Ordering::SeqCst) {
            if let Some(hooks) = super::HOOKS.get() {
                (hooks.signal)(name(signal));
            }
            let thread = std::thread::current();
            let backtrace = std::backtrace::Backtrace::force_capture();
            super::crash_line(&format!(
                "Fatal {} in thread '{}'{}{backtrace}",
                name(signal),
                thread.name().unwrap_or("<unnamed>"),
                super::EOL
            ));
        }
        // SAFETY: restoring the default action and re-raising is the
        // documented way to end with the original signal.
        unsafe {
            libc::signal(signal, libc::SIG_DFL);
            libc::raise(signal);
        }
    }

    pub fn install() {
        // An alternate stack, so a stack overflow can still run the handler.
        const STACK: usize = 256 * 1024;
        let stack = Box::leak(vec![0u8; STACK].into_boxed_slice());
        // SAFETY: plain sigaltstack/sigaction calls with valid, leaked memory
        // and an extern "C" handler of the right signature.
        unsafe {
            let alt = libc::stack_t {
                ss_sp: stack.as_mut_ptr().cast(),
                ss_flags: 0,
                ss_size: STACK,
            };
            libc::sigaltstack(&alt, std::ptr::null_mut());
            for signal in SIGNALS {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = on_signal as usize;
                action.sa_flags = libc::SA_ONSTACK;
                libc::sigemptyset(&mut action.sa_mask);
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
        }
    }
}

// ---------------------------------------------------------------- redaction

const REDACTED: &str = "[REDACTED]";

/// Query parameter names whose values are secrets: tokens, codes, keys and
/// signatures, and the families they come from (OAuth codes, Steam OpenID
/// signatures, API keys, session ids).
pub fn is_sensitive_query_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    matches!(key.as_str(), "code" | "key" | "sig" | "jwt" | "otp")
        || [
            "token",
            "secret",
            "passw",
            "signature",
            "credential",
            "auth",
            "session",
            "ticket",
            "apikey",
            "api_key",
            "access_key",
            "cookie",
            "openid.sig",
            "assoc_handle",
            "_code",
            "email",
        ]
        .iter()
        .any(|part| key.contains(part))
}

struct Patterns {
    /// Debrid download links carry the account's access in the path
    /// (real-debrid.com/d/<token>/file): keep only the host.
    debrid_url: Regex,
    bearer: Regex,
    jwt: Regex,
    query: Regex,
    json_pair: Regex,
    assignment: Regex,
    email: Regex,
}

fn patterns() -> &'static Patterns {
    static PATTERNS: OnceLock<Patterns> = OnceLock::new();
    PATTERNS.get_or_init(|| Patterns {
        debrid_url: Regex::new(
            r#"(?i)(https?://[^\s/"'<>]*(?:debrid|premiumize|torbox|energycdn|tb-cdn)[^\s/"'<>]*)/[^\s"'<>)]*"#,
        )
        .unwrap(),
        bearer: Regex::new(r"(?i)\b(bearer|basic)\s+[A-Za-z0-9._~+/=-]{8,}").unwrap(),
        jwt: Regex::new(r"\beyJ[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]*").unwrap(),
        query: Regex::new(r#"([?&;#])([^=&#\s"'<>]+)=([^&#\s"'<>]*)"#).unwrap(),
        json_pair: Regex::new(r#""([A-Za-z0-9_.-]+)"\s*:\s*"((?:[^"\\]|\\.)*)""#).unwrap(),
        assignment: Regex::new(
            r#"(?i)\b([A-Za-z_-]*(?:password|passwd|token|secret|api_?key|session_?id)|pwd|cookie|set-cookie|authorization|steamLoginSecure)(\s*[:=]\s*)([^\s,;&"'<>]+)"#,
        )
        .unwrap(),
        email: Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}")
            .unwrap(),
    })
}

/// JSON keys whose values are secrets (credentials, signed URLs, user
/// names), plus emails and any key naming a token, password, secret or
/// cookie.
pub fn is_sensitive_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "token", "password", "secret", "cookie", "email", "apikey", "api_key",
    ]
    .iter()
    .any(|part| key.contains(part))
        || matches!(
            key.as_str(),
            "accesstoken"
                | "access_token"
                | "authorization"
                | "authorizationcode"
                | "authorization_code"
                | "authtoken"
                | "clientsecret"
                | "client_secret"
                | "cookie"
                | "downloadurl"
                | "exchangecode"
                | "exchange_code"
                | "password"
                | "proxy-authorization"
                | "refreshtoken"
                | "refresh_token"
                | "set-cookie"
                | "signedurl"
                | "token"
                | "uploadurl"
                | "username"
                | "workwondersjwt"
                | "x-amz-security-token"
                | "email"
                | "apikey"
                | "api_key"
                | "secret"
        )
}

/// Masks secrets in a log line: bearer/basic credentials, JWTs, sensitive URL
/// query parameters, sensitive `"key": "value"` pairs, `password=...`-style
/// assignments and email addresses.
pub fn redact(text: &str) -> Cow<'_, str> {
    let p = patterns();
    let mut out: Cow<str> = Cow::Borrowed(text);
    if p.debrid_url.is_match(&out) {
        out = Cow::Owned(p.debrid_url.replace_all(&out, "$1/[REDACTED]").into_owned());
    }
    if p.bearer.is_match(&out) {
        out = Cow::Owned(p.bearer.replace_all(&out, "$1 [REDACTED]").into_owned());
    }
    if p.jwt.is_match(&out) {
        out = Cow::Owned(p.jwt.replace_all(&out, REDACTED).into_owned());
    }
    if out.contains('=') && p.query.is_match(&out) {
        let replaced = p.query.replace_all(&out, |c: &regex::Captures| {
            if is_sensitive_query_key(&c[2]) && !c[3].is_empty() {
                format!("{}{}={REDACTED}", &c[1], &c[2])
            } else {
                c[0].to_string()
            }
        });
        out = Cow::Owned(replaced.into_owned());
    }
    if out.contains('"') && p.json_pair.is_match(&out) {
        let replaced = p.json_pair.replace_all(&out, |c: &regex::Captures| {
            if is_sensitive_key(&c[1]) && &c[2] != REDACTED {
                format!("\"{}\":\"{REDACTED}\"", &c[1])
            } else {
                c[0].to_string()
            }
        });
        out = Cow::Owned(replaced.into_owned());
    }
    if p.assignment.is_match(&out) {
        let replaced = p.assignment.replace_all(&out, |c: &regex::Captures| {
            let value = &c[3];
            if value.starts_with('[')
                || value.eq_ignore_ascii_case("bearer")
                || value.eq_ignore_ascii_case("basic")
            {
                c[0].to_string()
            } else {
                format!("{}{}{REDACTED}", &c[1], &c[2])
            }
        });
        out = Cow::Owned(replaced.into_owned());
    }
    if out.contains('@') && p.email.is_match(&out) {
        out = Cow::Owned(p.email.replace_all(&out, REDACTED).into_owned());
    }
    out
}
