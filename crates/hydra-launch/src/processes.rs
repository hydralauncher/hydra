//! The running processes, keyed by lowercase name and valued by executable
//! path, plus the Linux details the watcher matches on (cwd, AppImage, Wine
//! prefix).

use std::collections::{HashMap, HashSet};
#[cfg(not(windows))]
use std::sync::Arc;

#[cfg(any(not(windows), test))]
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::linux_match::LinuxProcess;

/// The Linux process evidence (bounded /proc reads, an allowlisted
/// environment), shared with hydra-capture.
#[cfg(target_os = "linux")]
use hydra_capture::linux_process;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub name: String,
    pub exe: Option<String>,
    pub cwd: Option<String>,
    /// When it started, in seconds since the Unix epoch.
    pub started_at: u64,
    /// Linux: WINEPREFIX, STEAM_COMPAT_DATA_PATH, APPIMAGE and
    /// HYDRA_EPIC_INVOCATION_ID only (linux_process.rs ENV_ALLOWLIST).
    pub environ: HashMap<String, String>,
    /// Linux process evidence for Epic launches: the kernel start ticks,
    /// the invocation marker, the canonical prefix, the Windows executable
    /// a Wine process runs and whether the inspection completed.
    pub start_time: Option<String>,
    pub invocation_id: Option<String>,
    pub wine_prefix_path: Option<String>,
    pub pe_executable_path: Option<String>,
    pub inspection_complete: Option<bool>,
}

impl ProcessInfo {
    pub fn env(&self, key: &str) -> Option<&str> {
        self.environ
            .get(key)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    /// The program it runs: the Windows executable of a Wine process, else
    /// its own.
    pub fn program(&self) -> Option<&str> {
        self.pe_executable_path
            .as_deref()
            .or(self.exe.as_deref())
            .filter(|path| !path.is_empty())
    }
}

#[cfg(windows)]
pub use crate::process_snapshot::{next_shared_list, shared_list};

#[cfg(not(windows))]
pub fn shared_list() -> Arc<[ProcessInfo]> {
    sysinfo_list().into()
}

#[cfg(not(windows))]
pub fn next_shared_list(timeout: std::time::Duration) -> Arc<[ProcessInfo]> {
    std::thread::sleep(timeout);
    shared_list()
}

pub fn list() -> Vec<ProcessInfo> {
    shared_list().to_vec()
}

#[cfg(any(not(windows), test))]
pub(crate) fn sysinfo_list() -> Vec<ProcessInfo> {
    let mut system = match System::new() {
        Ok(system) => system,
        Err(error) => {
            log::warn!("sysinfo unavailable: {error}");
            return Vec::new();
        }
    };
    // Windows matches on the exe; elsewhere the watcher also needs the cwd.
    let mut kind = ProcessRefreshKind::nothing()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .without_tasks();
    if !cfg!(windows) {
        kind = kind.with_cwd(UpdateKind::Always);
    }
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    let mut processes: Vec<ProcessInfo> = system
        .processes()
        .values()
        .filter(|p| p.thread_kind().is_none())
        .map(|p| {
            let name = p.name().to_string_lossy().into_owned();
            let mut info = ProcessInfo {
                pid: p.pid().as_u32(),
                parent_pid: p.parent().map(|pid| pid.as_u32()),
                exe: p.exe().map(|e| e.to_string_lossy().into_owned()),
                cwd: p.cwd().map(|c| c.to_string_lossy().into_owned()),
                started_at: p.start_time(),
                ..ProcessInfo::default()
            };
            #[cfg(target_os = "linux")]
            {
                let inspection =
                    linux_process::inspect_process(p.pid().as_u32(), p.exe(), &name, p.cwd());
                info.environ = inspection.environment;
                info.start_time = inspection.start_time;
                info.invocation_id = inspection.invocation_id;
                info.wine_prefix_path = inspection.wine_prefix_path;
                info.pe_executable_path = inspection.pe_executable_path;
                info.inspection_complete = Some(inspection.complete);
            }
            info.name = name;
            info
        })
        .collect();
    processes.sort_by(|a, b| a.pid.cmp(&b.pid).then_with(|| a.name.cmp(&b.name)));
    processes
}

/// The path a process is filed under: the exe on Windows, cwd + name
/// elsewhere.
fn map_value(p: &ProcessInfo) -> Option<String> {
    let value = if cfg!(windows) {
        p.exe.clone()
    } else {
        Some(
            std::path::Path::new(p.cwd.as_deref().unwrap_or_default())
                .join(&p.name)
                .to_string_lossy()
                .into_owned(),
        )
    };
    value.filter(|v| !v.is_empty())
}

/// Lowercase name -> paths.
pub fn process_map(processes: &[ProcessInfo]) -> HashMap<String, HashSet<String>> {
    let mut map: HashMap<String, HashSet<String>> = HashMap::new();
    for p in processes {
        let key = p.name.to_lowercase();
        let Some(value) = map_value(p) else {
            continue;
        };
        if key.is_empty() {
            continue;
        }
        map.entry(key).or_default().insert(value);
    }
    map
}

/// Process path -> STEAM_COMPAT_DATA_PATH (Proton games).
pub fn wine_prefix_map(processes: &[ProcessInfo]) -> HashMap<String, String> {
    processes
        .iter()
        .filter(|p| !p.name.is_empty())
        .filter_map(|p| {
            let prefix = p.env("STEAM_COMPAT_DATA_PATH")?;
            Some((map_value(p)?, prefix.to_string()))
        })
        .collect()
}

/// The Linux matching view. AppImage paths are canonicalized
/// and lowercased; the Steam compat path keeps its canonical case.
pub fn linux_processes(processes: &[ProcessInfo]) -> Vec<LinuxProcess> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    let mut app_images: HashMap<&str, String> = HashMap::new();
    let mut compat_prefixes: HashMap<&str, String> = HashMap::new();
    let paths = crate::linux_match::PathCache::global();
    processes
        .iter()
        .filter(|p| !p.name.is_empty() && map_value(p).is_some())
        .map(|p| LinuxProcess {
            name: p.name.to_lowercase(),
            cwd: p.cwd.as_deref().unwrap_or_default().to_lowercase(),
            exe: p.exe.as_deref().unwrap_or_default().to_lowercase(),
            pid: p.pid,
            app_image_path: p.env("APPIMAGE").map(|path| {
                app_images
                    .entry(path)
                    .or_insert_with(|| paths.canonical_executable(path).to_lowercase())
                    .clone()
            }),
            steam_compat_data_path: p.env("STEAM_COMPAT_DATA_PATH").map(|path| {
                compat_prefixes
                    .entry(path)
                    .or_insert_with(|| paths.canonical_directory(path))
                    .clone()
            }),
            wine_prefix_path: p.wine_prefix_path.clone(),
            pe_executable_path: p.pe_executable_path.as_deref().map(str::to_lowercase),
        })
        .collect()
}

/// Closes a process: `taskkill /F` on Windows, SIGTERM elsewhere. When
/// that fails (a game running elevated, or as another user) it asks to
/// close it elevated: `taskkill /PID` behind a UAC prompt, or `kill -9`
/// through pkexec.
pub fn kill(pid: u32) {
    if hydra_core::test_mode::block("process kill") {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let forced = hydra_core::process::command("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        // taskkill's 128: no such process (it has exited since the scan)
        const NOT_FOUND: i32 = 128;
        match forced {
            Ok(output) if output.status.success() => {}
            Ok(output) if output.status.code() == Some(NOT_FOUND) => {}
            result => {
                log::warn!(
                    "Failed to close process {pid} ({}), asking to close it elevated",
                    result.map_or_else(
                        |e| e.to_string(),
                        |o| String::from_utf8_lossy(&o.stderr).trim().to_string()
                    )
                );
                // `taskkill /PID <pid>` run as administrator ("RunAs")
                let script = format!(
                    "Start-Process -FilePath taskkill -ArgumentList '/PID','{pid}' -Verb RunAs -WindowStyle Hidden -Wait"
                );
                std::thread::spawn(move || {
                    let elevated = hydra_core::process::command("powershell")
                        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                        .creation_flags(CREATE_NO_WINDOW)
                        .output();
                    match elevated {
                        Ok(output) if output.status.success() => {}
                        Ok(output) => log::error!(
                            "Failed to close process {pid} elevated: {}",
                            String::from_utf8_lossy(&output.stderr).trim()
                        ),
                        Err(error) => {
                            log::error!("Failed to close process {pid} elevated: {error}")
                        }
                    }
                });
            }
        }
    }
    #[cfg(unix)]
    {
        // SAFETY: kill(2) with a plain pid and signal.
        if unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) } == 0 {
            return;
        }
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::EPERM) {
            log::error!("Failed to close process {pid}: {error}");
            return;
        }
        // `kill -9 <pid>` through pkexec
        log::warn!("Failed to close process {pid} ({error}), asking to close it elevated");
        std::thread::spawn(move || {
            match hydra_core::process::command("pkexec")
                .args(["kill", "-9", &pid.to_string()])
                .output()
            {
                Ok(output) if output.status.success() => {}
                Ok(output) => log::error!(
                    "Failed to close process {pid} elevated: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
                Err(error) => log::error!("Failed to close process {pid} elevated: {error}"),
            }
        });
    }
}

/// SIGKILL, or TerminateProcess on Windows, with no elevated retry (stale
/// Wine processes before a launch, a relaunched shadPS4 core). The error is
/// the caller's to log.
pub fn kill_hard(pid: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        // SAFETY: kill(2) with a plain pid and signal.
        if unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_TERMINATE, TerminateProcess,
        };
        // SAFETY: plain Win32 calls on a handle we own and close.
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if handle.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let terminated = TerminateProcess(handle, 1);
            let error = std::io::Error::last_os_error();
            CloseHandle(handle);
            if terminated == 0 {
                return Err(error);
            }
        }
    }
    Ok(())
}
