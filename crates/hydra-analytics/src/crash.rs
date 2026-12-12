//! Panics and crashes: while the process dies they only add a line to
//! `crash.jsonl`, which the next start sends. Nothing here takes a lock of
//! this crate. A native crash also allocates nothing: its path is ready since
//! [`arm`] and its line is written on the stack.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::place::{self, Frame};
use crate::{CRASHES, clock};

/// Different places that panic in one session.
const MAX_PANICS: usize = 5;
/// Lines read back at the next start.
const MAX_LINES: usize = 10;
const MAX_BYTES: u64 = 128 * 1024;
const LINE_LEN: usize = 256;

struct Armed {
    path: std::path::PathBuf,
    /// The path as the system call wants it, zero-terminated.
    #[cfg(windows)]
    raw: Vec<u16>,
    #[cfg(unix)]
    raw: std::ffi::CString,
    app_version: &'static str,
    software_rendering: fn() -> bool,
}

static ARMED: OnceLock<Armed> = OnceLock::new();

/// One line of the crash file.
#[derive(Debug, Serialize, Deserialize)]
pub struct Record {
    /// `Panic` or `Crash`.
    kind: String,
    /// The place, the exception code or the signal.
    value: String,
    pub time: i64,
    pub version: String,
    pub software: bool,
    #[serde(default)]
    frames: Vec<Frame>,
}

impl Record {
    pub fn exception(&self) -> serde_json::Value {
        let crash = self.kind == "Crash";
        place::exception(&self.kind, &self.value, false, crash, &self.frames)
    }

    fn is_valid(&self) -> bool {
        matches!(self.kind.as_str(), "Panic" | "Crash")
    }
}

pub fn arm(path: &Path, app_version: &'static str, software_rendering: fn() -> bool) {
    #[cfg(windows)]
    let raw = {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str().encode_wide().chain(Some(0)).collect()
    };
    #[cfg(unix)]
    let raw = {
        use std::os::unix::ffi::OsStrExt;
        match std::ffi::CString::new(path.as_os_str().as_bytes()) {
            Ok(raw) => raw,
            Err(_) => return,
        }
    };
    let _ = ARMED.set(Armed {
        path: path.to_path_buf(),
        raw,
        app_version,
        software_rendering,
    });
}

fn armed() -> Option<&'static Armed> {
    (crate::flags() & CRASHES != 0)
        .then(|| ARMED.get())
        .flatten()
}

/// FNV-1a, never 0.
fn hash(file: &str, line: u32) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in file.bytes().chain(line.to_le_bytes()) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash.max(1)
}

/// The first time this place panics in this session.
fn first_time(hash: u64) -> bool {
    static SEEN: [AtomicU64; MAX_PANICS] = [const { AtomicU64::new(0) }; MAX_PANICS];
    for slot in &SEEN {
        match slot.compare_exchange(0, hash, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return true,
            Err(seen) if seen == hash => return false,
            Err(_) => {}
        }
    }
    false
}

pub fn panic_at(file: &str, line: u32, backtrace: &str) {
    let Some(armed) = armed() else {
        return;
    };
    let (file, line) = place::public_place(place::clean_file(file), line);
    if !first_time(hash(&file, line)) {
        return;
    }
    let record = Record {
        kind: "Panic".into(),
        value: format!("{file}:{line}"),
        time: clock::wall(clock::up_ms()),
        version: armed.app_version.into(),
        software: (armed.software_rendering)(),
        frames: place::frames(backtrace, &file, line),
    };
    let Ok(text) = serde_json::to_string(&record) else {
        return;
    };
    let size = std::fs::metadata(&armed.path).map_or(0, |m| m.len());
    if size > MAX_BYTES {
        return;
    }
    // one write: it can't mix with another thread's line
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&armed.path)
    {
        use std::io::Write as _;
        let _ = file.write_all(format!("{text}\n").as_bytes());
    }
}

/// A line built without allocating.
struct Line {
    bytes: [u8; LINE_LEN],
    len: usize,
}

impl std::fmt::Write for Line {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        let end = self.len + text.len();
        self.bytes
            .get_mut(self.len..end)
            .ok_or(std::fmt::Error)?
            .copy_from_slice(text.as_bytes());
        self.len = end;
        Ok(())
    }
}

fn crashed(value: std::fmt::Arguments) {
    let Some(armed) = armed() else {
        return;
    };
    let mut line = Line {
        bytes: [0; LINE_LEN],
        len: 0,
    };
    let written = writeln!(
        line,
        r#"{{"kind":"Crash","value":"{value}","time":{},"version":"{}","software":{}}}"#,
        clock::wall(clock::up_ms()),
        armed.app_version,
        (armed.software_rendering)(),
    );
    if written.is_ok() {
        append(armed, &line.bytes[..line.len]);
    }
}

pub fn exception(code: u32) {
    crashed(format_args!("0x{code:08X}"));
}

pub fn signal(name: &'static str) {
    crashed(format_args!("{name}"));
}

#[cfg(windows)]
fn append(armed: &Armed, bytes: &[u8]) {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_ALWAYS, WriteFile,
    };
    // SAFETY: a zero-terminated path and a buffer that outlive the calls; the
    // handle is closed once.
    unsafe {
        let file = CreateFileW(
            armed.raw.as_ptr(),
            FILE_APPEND_DATA,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        );
        if file == INVALID_HANDLE_VALUE {
            return;
        }
        let mut written = 0;
        WriteFile(
            file,
            bytes.as_ptr(),
            bytes.len() as u32,
            &mut written,
            std::ptr::null_mut(),
        );
        CloseHandle(file);
    }
}

#[cfg(unix)]
fn append(armed: &Armed, bytes: &[u8]) {
    // SAFETY: async-signal-safe calls with a zero-terminated path and a buffer
    // that outlive them; the descriptor is closed once.
    unsafe {
        let file = libc::open(
            armed.raw.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_APPEND | libc::O_CLOEXEC,
            0o600,
        );
        if file >= 0 {
            libc::write(file, bytes.as_ptr().cast(), bytes.len());
            libc::close(file);
        }
    }
}

/// The last run's records, each place once.
pub fn parse(text: &str) -> Vec<Record> {
    let mut records: Vec<Record> = Vec::new();
    for line in text.lines().take(MAX_LINES) {
        if let Ok(record) = serde_json::from_str::<Record>(line)
            && record.is_valid()
            && !records
                .iter()
                .any(|r| r.kind == record.kind && r.value == record.value)
        {
            records.push(record);
        }
    }
    records
}

/// Debug mode writes no crash file: the panic as it would be sent.
pub fn debug_panic(file: &str, line: u32, backtrace: &str) -> serde_json::Value {
    let (file, line) = place::public_place(place::clean_file(file), line);
    let frames = place::frames(backtrace, &file, line);
    json!({
        "$exception_list":
            place::exception("Panic", &format!("{file}:{line}"), false, false, &frames)
    })
}
