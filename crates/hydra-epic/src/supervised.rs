//! umu-run started for a managed Epic install (the bootstrap probe, path
//! mapping, prerequisites, the game) with a private invocation marker in its
//! environment, so its whole process tree can be followed through `/proc` and
//! stopped, and whether any process still uses a Wine prefix (`WINEPREFIX`,
//! `STEAM_COMPAT_DATA_PATH`).
//!
//! Nothing here logs arguments, output, environments or spawn errors: the
//! game's arguments carry Epic credentials.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::cancel::Cancel;
use crate::error::{EpicError, Result, err};
use crate::linux::{
    INVOCATION_ENV, MAX_LINE_BYTES, MAX_OUTPUT_BYTES, PROCESS_POLL, PROCESS_SNAPSHOT_ATTEMPTS,
    TERMINATE_GRACE, TERMINATE_TIMEOUT,
};

/// A pid with its start time (pids are reused).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub pid: u32,
    pub parent_pid: u32,
    pub start_time: String,
    pub state: String,
}

/// `/proc/<pid>/stat` after the command's `)`.
pub fn parse_identity(pid: u32, stat: &str) -> Result<Identity> {
    let Some(end) = stat.rfind(')') else {
        return err("invalid-response");
    };
    let fields: Vec<&str> = stat
        .get(end + 2..)
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    if fields.len() < 20 || !fields[19].bytes().all(|b| b.is_ascii_digit()) || fields[19].is_empty()
    {
        return err("invalid-response");
    }
    Ok(Identity {
        pid,
        state: fields[0].to_string(),
        parent_pid: fields[1].parse().unwrap_or(0),
        start_time: fields[19].to_string(),
    })
}

/// The `/proc` reads the inspections need (a fake one in tests).
pub trait ProcFs {
    /// The names in `/proc`.
    fn pids(&self) -> std::io::Result<Vec<String>>;
    /// The owner of `/proc/<pid>`.
    fn owner(&self, pid: u32) -> std::io::Result<u32>;
    fn stat(&self, pid: u32) -> std::io::Result<String>;
    fn environ(&self, pid: u32) -> std::io::Result<Vec<u8>>;
    fn realpath(&self, path: &Path) -> std::io::Result<PathBuf>;
    /// The current user's id (`getuid`).
    fn uid(&self) -> u32;
}

/// The real `/proc`.
pub struct Proc;

impl ProcFs for Proc {
    fn pids(&self) -> std::io::Result<Vec<String>> {
        Ok(std::fs::read_dir("/proc")?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect())
    }

    #[cfg(unix)]
    fn owner(&self, pid: u32) -> std::io::Result<u32> {
        use std::os::unix::fs::MetadataExt;
        Ok(std::fs::metadata(format!("/proc/{pid}"))?.uid())
    }

    #[cfg(not(unix))]
    fn owner(&self, _: u32) -> std::io::Result<u32> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn stat(&self, pid: u32) -> std::io::Result<String> {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
    }

    fn environ(&self, pid: u32) -> std::io::Result<Vec<u8>> {
        std::fs::read(format!("/proc/{pid}/environ"))
    }

    fn realpath(&self, path: &Path) -> std::io::Result<PathBuf> {
        std::fs::canonicalize(path)
    }

    #[cfg(unix)]
    fn uid(&self) -> u32 {
        // SAFETY: getuid has no preconditions
        unsafe { libc::getuid() }
    }

    #[cfg(not(unix))]
    fn uid(&self) -> u32 {
        0
    }
}

struct Snapshot {
    pid: u32,
    identity: Option<Identity>,
    environment: Option<Vec<String>>,
    complete: bool,
}

fn gone(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound || error.raw_os_error() == Some(3)
}

/// The identity and environment of one of our processes, read again once when
/// its pid was reused meanwhile.
fn snapshot(pid: u32, fs: &dyn ProcFs) -> Option<Snapshot> {
    use std::io::{Error, ErrorKind};
    for attempt in 0..PROCESS_SNAPSHOT_ATTEMPTS {
        let mut identity: Option<Identity> = None;
        let mut environment: Option<Vec<String>> = None;
        let result: std::io::Result<Option<Snapshot>> = (|| {
            if fs.owner(pid)? != fs.uid() {
                return Ok(None);
            }
            let first = parse_identity(pid, &fs.stat(pid)?).map_err(Error::other)?;
            if first.state == "Z" {
                return Ok(None);
            }
            identity = Some(first.clone());
            match fs.environ(pid) {
                Ok(bytes) => {
                    environment = Some(
                        String::from_utf8_lossy(&bytes)
                            .split('\0')
                            .map(str::to_string)
                            .collect(),
                    )
                }
                Err(e) if gone(&e) => return Ok(None),
                Err(_) => {}
            }
            let after = parse_identity(pid, &fs.stat(pid)?).map_err(Error::other)?;
            if first.start_time != after.start_time {
                if attempt == 0 {
                    return Err(Error::new(ErrorKind::Interrupted, "pid reused"));
                }
                return Ok(Some(Snapshot {
                    pid,
                    identity: Some(after),
                    environment: None,
                    complete: false,
                }));
            }
            Ok(Some(Snapshot {
                pid,
                identity: Some(after),
                complete: environment.is_some(),
                environment: environment.take(),
            }))
        })();
        match result {
            Ok(snapshot) => return snapshot,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) if gone(&e) => return None,
            // a partial observation (a protected process of this user)
            Err(_) => {
                return Some(Snapshot {
                    pid,
                    identity,
                    environment,
                    complete: false,
                });
            }
        }
    }
    None
}

/// Normalizes a POSIX path.
fn posix_normalize(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    if absolute {
        format!("/{joined}")
    } else {
        joined
    }
}

fn snapshots(fs: &dyn ProcFs) -> std::io::Result<Vec<Snapshot>> {
    Ok(fs
        .pids()?
        .into_iter()
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|n| n.parse::<u32>().ok())
        .filter_map(|pid| snapshot(pid, fs))
        .collect())
}

/// The processes carrying the invocation marker, the known ones and all their
/// descendants (remembered in `known`). An incomplete observation of one of
/// them is `cleanup-failed`.
pub fn inspect_invocation(
    invocation_id: &str,
    known: &mut HashMap<u32, String>,
    fs: &dyn ProcFs,
) -> Result<Vec<Identity>> {
    let marker = format!("{INVOCATION_ENV}={invocation_id}");
    let all = snapshots(fs).map_err(|_| EpicError::new("cleanup-failed"))?;
    let mut candidates: Vec<&Snapshot> = Vec::new();
    let mut tagged = std::collections::HashSet::new();
    for s in &all {
        let Some(identity) = &s.identity else {
            if known.contains_key(&s.pid) {
                return err("cleanup-failed");
            }
            continue;
        };
        if known.get(&s.pid).is_some_and(|t| *t != identity.start_time) {
            known.remove(&s.pid);
        }
        candidates.push(s);
        if s.environment.as_ref().is_some_and(|e| e.contains(&marker)) {
            tagged.insert(s.pid);
        }
    }
    let mut selected: HashMap<u32, &Snapshot> = candidates
        .iter()
        .filter(|c| {
            let start = &c.identity.as_ref().expect("identity").start_time;
            tagged.contains(&c.pid) || known.get(&c.pid) == Some(start)
        })
        .map(|c| (c.pid, *c))
        .collect();
    loop {
        let before = selected.len();
        for c in &candidates {
            let parent = c.identity.as_ref().expect("identity").parent_pid;
            if !selected.contains_key(&c.pid) && selected.contains_key(&parent) {
                selected.insert(c.pid, c);
            }
        }
        if selected.len() == before {
            break;
        }
    }
    for c in selected.values() {
        known.insert(
            c.pid,
            c.identity.as_ref().expect("identity").start_time.clone(),
        );
    }
    if selected.values().any(|c| !c.complete) {
        return err("cleanup-failed");
    }
    Ok(selected
        .values()
        .map(|c| c.identity.clone().expect("identity"))
        .collect())
}

/// Any process of this user whose `WINEPREFIX` (or `STEAM_COMPAT_DATA_PATH`
/// and its `pfx`) is the prefix; a process seen using it before keeps
/// counting while its pid lives.
pub fn inspect_prefix(prefix: &Path, fs: &dyn ProcFs, known: &mut HashMap<u32, String>) -> bool {
    let canonical = fs
        .realpath(prefix)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| posix_normalize(&prefix.to_string_lossy()));
    let Ok(all) = snapshots(fs) else {
        return false;
    };
    known.retain(|pid, start| {
        all.iter()
            .find(|s| s.pid == *pid)
            .is_some_and(|s| s.identity.as_ref().is_none_or(|i| i.start_time == *start))
    });
    let mut busy = false;
    for s in &all {
        if known.contains_key(&s.pid) {
            busy = true;
            continue;
        }
        let Some(environment) = &s.environment else {
            continue;
        };
        let matched = environment.iter().any(|variable| {
            let (name, value) = variable.split_once('=').unwrap_or_default();
            if !matches!(name, "WINEPREFIX" | "STEAM_COMPAT_DATA_PATH") || !value.starts_with('/') {
                return false;
            }
            let mut paths = vec![value.to_string()];
            if name == "STEAM_COMPAT_DATA_PATH" {
                paths.push(format!("{value}/pfx"));
            }
            paths.iter().any(|possible| {
                posix_normalize(possible) == canonical
                    || fs
                        .realpath(Path::new(possible))
                        .is_ok_and(|r| r.to_string_lossy() == canonical)
            })
        });
        if matched {
            if let Some(identity) = &s.identity {
                known.insert(s.pid, identity.start_time.clone());
            }
            busy = true;
        }
    }
    busy
}

/// Whether any process uses the prefix (false off Linux).
pub fn has_prefix_processes(prefix: &Path) -> bool {
    static OBSERVED: Mutex<Option<HashMap<PathBuf, HashMap<u32, String>>>> = Mutex::new(None);
    if !cfg!(target_os = "linux") {
        return false;
    }
    let canonical =
        std::fs::canonicalize(prefix).unwrap_or_else(|_| crate::paths::normalize(prefix));
    let mut known = OBSERVED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .remove(&canonical)
        .unwrap_or_default();
    let busy = inspect_prefix(&canonical, &Proc, &mut known);
    if !known.is_empty() {
        OBSERVED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashMap::new)
            .insert(canonical, known);
    }
    busy
}

// ---- spawning ---------------------------------------------------------------

pub struct Options {
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub game_launch: bool,
    /// Added to Hydra's own environment.
    pub environment: Vec<(String, String)>,
    pub cancel: Option<Cancel>,
    pub timeout: Option<Duration>,
    /// Only unauthenticated bootstrap and path requests capture output.
    pub capture_output: bool,
    pub on_line: Option<Box<dyn FnMut(&str) + Send>>,
}

#[derive(Default)]
struct State {
    exit: Option<Option<i32>>,
    stdout: String,
    stderr: String,
    failure: Option<String>,
    terminated: bool,
}

#[derive(Clone)]
pub struct Handle {
    pub pid: u32,
    pub invocation_id: String,
    pub root_start_time: Option<String>,
    state: Arc<(Mutex<State>, Condvar)>,
    known: Arc<Mutex<HashMap<u32, String>>>,
    cancel: Option<Cancel>,
}

fn collect(
    mut stream: impl Read + Send + 'static,
    stdout: bool,
    capture: bool,
    state: Arc<(Mutex<State>, Condvar)>,
    on_line: Arc<Mutex<Option<Box<dyn FnMut(&str) + Send>>>>,
    total: Arc<Mutex<usize>>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        let mut pending = String::new();
        let mut bytes = Vec::new();
        loop {
            let read = match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            // output of authenticated games is drained, never kept
            if !capture {
                continue;
            }
            let over = {
                let mut total = total.lock().unwrap_or_else(|e| e.into_inner());
                *total += read;
                *total > MAX_OUTPUT_BYTES
            };
            let fail = |code: &str| {
                let mut s = state.0.lock().unwrap_or_else(|e| e.into_inner());
                s.failure.get_or_insert_with(|| code.to_string());
            };
            if over {
                fail("invalid-response");
                continue;
            }
            bytes.extend_from_slice(&buffer[..read]);
            // decode whole UTF-8 sequences only
            let valid = match std::str::from_utf8(&bytes) {
                Ok(_) => bytes.len(),
                Err(e) => e.valid_up_to(),
            };
            let text = String::from_utf8_lossy(&bytes[..valid]).into_owned();
            bytes.drain(..valid);
            {
                let mut s = state.0.lock().unwrap_or_else(|e| e.into_inner());
                if stdout {
                    s.stdout.push_str(&text);
                } else {
                    s.stderr.push_str(&text);
                }
            }
            let joined = std::mem::take(&mut pending) + &text;
            let mut lines: Vec<&str> = joined.split(['\r', '\n']).collect();
            pending = lines.pop().unwrap_or_default().to_string();
            if pending.len() > MAX_LINE_BYTES {
                fail("invalid-response");
                continue;
            }
            if let Some(callback) = on_line.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                for line in lines {
                    callback(line);
                }
            }
        }
        if capture {
            let tail = String::from_utf8_lossy(&bytes).into_owned();
            let rest = pending + &tail;
            if !rest.is_empty()
                && let Some(callback) = on_line.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
            {
                callback(&rest);
            }
        }
    })
}

/// Start the tool detached (its own session) with the invocation marker; a
/// watcher thread notes its exit, and cancelling or the timeout terminates
/// the whole tree.
pub fn spawn(options: Options) -> Result<Handle> {
    if hydra_core::test_mode::block("Epic game launch (supervised)") {
        return err("operation-cancelled");
    }
    if options.cancel.as_ref().is_some_and(Cancel::is_cancelled) {
        return err("operation-cancelled");
    }
    let invocation_id = uuid::Uuid::new_v4().to_string();
    let mut command = hydra_core::process::command(&options.executable);
    #[cfg(target_os = "linux")]
    if options.game_launch {
        hydra_core::process::remove_hydra_appimage_environment(&mut command);
    }
    command
        .args(&options.args)
        .current_dir(&options.cwd)
        .envs(options.environment.iter().map(|(k, v)| (k, v)))
        .env(INVOCATION_ENV, &invocation_id)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // detached: its own session and process group
        // SAFETY: setsid is async-signal-safe
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    let mut child: Child = command
        .spawn()
        .map_err(|_| EpicError::new("compatibility-launch-failed"))?;
    let pid = child.id();
    let state: Arc<(Mutex<State>, Condvar)> = Arc::default();
    let known: Arc<Mutex<HashMap<u32, String>>> = Arc::default();
    let root_start_time = if cfg!(target_os = "linux") {
        Proc.stat(pid)
            .ok()
            .and_then(|s| parse_identity(pid, &s).ok())
            .map(|i| i.start_time)
    } else {
        None
    };
    if let Some(start) = &root_start_time {
        known
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(pid, start.clone());
    }
    let on_line = Arc::new(Mutex::new(options.on_line));
    let total = Arc::new(Mutex::new(0usize));
    let readers = [
        child.stdout.take().map(|s| {
            collect(
                s,
                true,
                options.capture_output,
                state.clone(),
                on_line.clone(),
                total.clone(),
            )
        }),
        child.stderr.take().map(|s| {
            collect(
                s,
                false,
                options.capture_output,
                state.clone(),
                on_line.clone(),
                total.clone(),
            )
        }),
    ];
    let handle = Handle {
        pid,
        invocation_id,
        root_start_time,
        state: state.clone(),
        known,
        cancel: options.cancel.clone(),
    };
    {
        let state = state.clone();
        std::thread::spawn(move || {
            let status = child.wait().ok().and_then(|s| s.code());
            for reader in readers.into_iter().flatten() {
                let _ = reader.join();
            }
            let (lock, ready) = &*state;
            lock.lock().unwrap_or_else(|e| e.into_inner()).exit = Some(status);
            ready.notify_all();
        });
    }
    // cancellation and the timeout terminate the tree
    {
        let watcher = handle.clone();
        let (cancel, deadline) = (options.cancel, options.timeout.map(|t| Instant::now() + t));
        if cancel.is_some() || deadline.is_some() {
            std::thread::spawn(move || {
                loop {
                    if watcher.exited().is_some()
                        && watcher.tree_alive().is_ok_and(|a| a.is_empty())
                    {
                        return;
                    }
                    let timed_out = deadline.is_some_and(|d| Instant::now() >= d);
                    if timed_out {
                        watcher.fail("timeout");
                    }
                    if timed_out || cancel.as_ref().is_some_and(Cancel::is_cancelled) {
                        let _ = watcher.terminate();
                        return;
                    }
                    std::thread::sleep(PROCESS_POLL);
                }
            });
        }
    }
    Ok(handle)
}

impl Handle {
    fn fail(&self, code: &str) {
        let mut s = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        s.failure.get_or_insert_with(|| code.to_string());
    }

    /// The wrapper's exit code once it closed (`Some(None)`: a signal).
    pub fn exited(&self) -> Option<Option<i32>> {
        self.state.0.lock().unwrap_or_else(|e| e.into_inner()).exit
    }

    /// exited: wait for the wrapper (up to `timeout`).
    pub fn wait_exit(&self, timeout: Option<Duration>) -> Option<Option<i32>> {
        let (lock, ready) = &*self.state;
        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
        let deadline = timeout.map(|t| Instant::now() + t);
        while s.exit.is_none() {
            match deadline {
                Some(d) => {
                    let now = Instant::now();
                    if now >= d {
                        return None;
                    }
                    s = ready
                        .wait_timeout(s, d - now)
                        .unwrap_or_else(|e| e.into_inner())
                        .0;
                }
                None => s = ready.wait(s).unwrap_or_else(|e| e.into_inner()),
            }
        }
        s.exit
    }

    /// output: (stdout, stderr) after the wrapper closed, or its failure.
    pub fn output(&self) -> Result<(String, String)> {
        self.wait_exit(None);
        let s = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        match &s.failure {
            Some(code) => err(code),
            None => Ok((s.stdout.clone(), s.stderr.clone())),
        }
    }

    fn tree_alive(&self) -> Result<Vec<Identity>> {
        if !cfg!(target_os = "linux") {
            return Ok(Vec::new());
        }
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        inspect_invocation(&self.invocation_id, &mut known, &Proc)
    }

    /// Wait until the wrapper and every process of the invocation are gone.
    /// An unclear observation counts as alive and is read again.
    pub fn wait_tree_exit(&self) -> Result<()> {
        loop {
            {
                let s = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(code) = &s.failure {
                    return err(code);
                }
            }
            if self.cancel.as_ref().is_some_and(Cancel::is_cancelled) {
                return err("operation-cancelled");
            }
            let closed = self.exited().is_some();
            match self.tree_alive() {
                Ok(alive) if closed && self.exited().is_some() && alive.is_empty() => return Ok(()),
                Ok(_) => {}
                Err(e) if e.code() == "cleanup-failed" => {}
                Err(e) => return Err(e),
            }
            std::thread::sleep(PROCESS_POLL);
        }
    }

    /// SIGTERM the invocation's processes (by identity), SIGKILL after 2 s,
    /// `cleanup-failed` after 10 s.
    pub fn terminate(&self) -> Result<()> {
        self.state
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .terminated = true;
        if !cfg!(target_os = "linux") {
            #[cfg(unix)]
            if self.exited().is_none() {
                // SAFETY: plain kill on our own child
                unsafe { libc::kill(self.pid as i32, libc::SIGKILL) };
            }
            self.wait_exit(Some(TERMINATE_TIMEOUT));
            return Ok(());
        }
        let start = Instant::now();
        loop {
            let closed = self.exited().is_some();
            let alive = self.tree_alive()?;
            if alive.is_empty() && closed && self.exited().is_some() {
                return Ok(());
            }
            #[cfg(unix)]
            {
                let signal = if start.elapsed() >= TERMINATE_GRACE {
                    libc::SIGKILL
                } else {
                    libc::SIGTERM
                };
                for identity in &alive {
                    match Proc
                        .stat(identity.pid)
                        .map(|s| parse_identity(identity.pid, &s))
                    {
                        Ok(Ok(current)) if current.start_time == identity.start_time => {
                            // SAFETY: the pid is the same process (same start time)
                            unsafe { libc::kill(identity.pid as i32, signal) };
                        }
                        Ok(_) => {}
                        Err(e) if gone(&e) => {}
                        Err(_) => return err("cleanup-failed"),
                    }
                }
            }
            if start.elapsed() >= TERMINATE_TIMEOUT {
                return err("cleanup-failed");
            }
            std::thread::sleep(PROCESS_POLL);
        }
    }
}
