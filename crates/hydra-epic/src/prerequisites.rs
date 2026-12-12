//! Windows prerequisites of an Epic install: installed.json's
//! `prereq_info` names an installer inside the game folder. It runs directly
//! first; when Windows refuses the spawn (elevation required), it runs through
//! an elevated PowerShell supervisor that owns a kill-on-close Job Object and
//! stops the whole installer tree when the private cancel file appears.
//!
//! (`epic-prerequisite-runner` is the Linux/Proton counterpart and is not
//! used on Windows.)

use std::ffi::OsString;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::cancel::Cancel;
use crate::error::{EpicError, Result, err};
use crate::managed::classify_failure;
use crate::process::{self, Interruption, Spawn};
use crate::runner::EPIC_SYNC_MAX_OUTPUT_BYTES;

pub const PREREQUISITE_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const SUCCESS_CODES: [i32; 3] = [0, 3010, 1641];
const POLL_INTERVAL_MS: u64 = 100;
const JOB_SOURCE: &str = include_str!("prerequisite_job.cs");

/// CommandLineToArgvW quoting.
pub fn quote_windows_argument(value: &str) -> String {
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in value.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            other => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(other);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

/// string-argv: whitespace-separated arguments, quoted groups kept together
/// and a fully quoted argument unquoted.
pub fn parse_arguments(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in input.chars() {
        match quote {
            Some(q) if c == q => {
                quote = None;
                current.push(c);
            }
            Some(_) => current.push(c),
            None if c.is_whitespace() => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                }
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        args.push(current);
    }
    args.into_iter()
        .map(|arg| {
            let bytes = arg.as_bytes();
            if arg.len() >= 2
                && (bytes[0] == b'"' || bytes[0] == b'\'')
                && bytes[arg.len() - 1] == bytes[0]
                && !arg[1..arg.len() - 1].contains(bytes[0] as char)
            {
                arg[1..arg.len() - 1].to_string()
            } else {
                arg
            }
        })
        .collect()
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The elevated PowerShell supervisor's script.
pub fn supervisor_script(executable: &str, args: &[String], cancellation: &str) -> String {
    let command = std::iter::once(executable.to_string())
        .chain(args.iter().cloned())
        .map(|a| quote_windows_argument(&a))
        .collect::<Vec<_>>()
        .join(" ");
    let payload = base64(
        serde_json::json!({
            "executable": executable,
            "command": command,
            "cancellation": cancellation,
            "pollInterval": POLL_INTERVAL_MS,
        })
        .to_string()
        .as_bytes(),
    );
    format!(
        "$ErrorActionPreference = 'Stop'\n$ProgressPreference = 'SilentlyContinue'\ntry {{\n  Add-Type -TypeDefinition @'\n{JOB_SOURCE}\n'@\n  $epicPrerequisite = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{payload}')) | ConvertFrom-Json\n  exit [HydraEpicPrerequisiteJob]::Run($epicPrerequisite.executable, $epicPrerequisite.command, $epicPrerequisite.cancellation, $epicPrerequisite.pollInterval)\n}} catch {{\n  $epicFailure = $_.Exception\n  while ($null -ne $epicFailure.InnerException) {{ $epicFailure = $epicFailure.InnerException }}\n  if ($epicFailure -is [System.ComponentModel.Win32Exception]) {{ [Console]::Error.WriteLine('HYDRA_PROCESS_SPAWN_ERROR:' + $epicFailure.NativeErrorCode) }}\n  exit 1\n}}\n"
    )
}

fn powershell() -> std::path::PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| OsString::from(r"C:\Windows"));
    Path::new(&root)
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe")
}

/// UAC, then the supervisor runs the installer in its own job; cancelling
/// writes the private cancel file it watches.
pub fn run_elevated(executable: &Path, args: &[String], cancel: &Cancel) -> Result<bool> {
    cancel.check()?;
    let directory = std::env::temp_dir().join(format!(
        "hydra-epic-prerequisite-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir(&directory).map_err(|_| EpicError::new("prerequisites-required"))?;
    crate::store::restrict_directory(&directory);
    let result = (|| {
        let cancellation = directory.join("cancel");
        let supervisor = directory.join("supervisor.ps1");
        let script = supervisor_script(
            &executable.to_string_lossy(),
            args,
            &cancellation.to_string_lossy(),
        );
        std::fs::write(&supervisor, script)
            .map_err(|_| EpicError::new("prerequisites-required"))?;
        let shell = powershell();
        let quoted_supervisor =
            quote_windows_argument(&supervisor.to_string_lossy()).replace('\'', "''");
        let launcher = format!(
            "$ErrorActionPreference = 'Stop'\ntry {{\n  $epicSupervisor = Start-Process -FilePath '{}' -ArgumentList '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File {}' -Verb RunAs -PassThru -Wait -WindowStyle Hidden\n  if ($null -eq $epicSupervisor.ExitCode) {{ exit 1 }}\n  exit $epicSupervisor.ExitCode\n}} catch {{ exit 1 }}\n",
            shell.to_string_lossy().replace('\'', "''"),
            quoted_supervisor
        );
        let utf16: Vec<u8> = launcher.encode_utf16().flat_map(u16::to_le_bytes).collect();
        // Killing the unelevated launcher would abandon the UAC-brokered
        // process: cancellation goes through the supervisor's cancel file.
        let reason: std::sync::Arc<std::sync::Mutex<Option<&'static str>>> = Default::default();
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let watcher = {
            let (reason, done, cancel) = (reason.clone(), done.clone(), cancel.clone());
            let cancellation = cancellation.clone();
            std::thread::spawn(move || {
                let deadline = Instant::now() + PREREQUISITE_TIMEOUT;
                while !done.load(std::sync::atomic::Ordering::SeqCst) {
                    let why = if cancel.is_cancelled() {
                        Some("operation-cancelled")
                    } else if Instant::now() >= deadline {
                        Some("timeout")
                    } else {
                        None
                    };
                    if let Some(why) = why {
                        *reason.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
                        let _ = std::fs::write(&cancellation, "cancel");
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
                }
            })
        };
        let finished = process::run(Spawn {
            program: &shell,
            args: vec![
                "-NoProfile".into(),
                "-NonInteractive".into(),
                "-EncodedCommand".into(),
                base64(&utf16).into(),
            ],
            env: Vec::new(),
            timeout: None,
            stall_timeout: None,
            max_output: EPIC_SYNC_MAX_OUTPUT_BYTES,
            cancel: Cancel::new(),
            on_line: None,
        });
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = watcher.join();
        if let Some(reason) = *reason.lock().unwrap_or_else(|e| e.into_inner()) {
            return err(reason);
        }
        if finished.cleanup_failed {
            return err("cleanup-failed");
        }
        if finished.succeeded(&SUCCESS_CODES) {
            Ok(true)
        } else {
            err(classify_failure(&finished.stderr))
        }
    })();
    let _ = std::fs::remove_dir_all(&directory);
    result
}

/// The installer directly, elevated when Windows asks.
pub fn run(executable: &Path, args: &[String], cancel: &Cancel) -> Result<bool> {
    cancel.check()?;
    let finished = process::run(Spawn {
        program: executable,
        args: args.iter().map(OsString::from).collect(),
        env: Vec::new(),
        timeout: Some(PREREQUISITE_TIMEOUT),
        stall_timeout: None,
        max_output: EPIC_SYNC_MAX_OUTPUT_BYTES,
        cancel: cancel.clone(),
        on_line: None,
    });
    if finished.cleanup_failed {
        return err("cleanup-failed");
    }
    if cancel.is_cancelled() || finished.interrupted == Some(Interruption::Cancelled) {
        return Err(EpicError::cancelled());
    }
    match finished.interrupted {
        Some(Interruption::Timeout) => return err("timeout"),
        Some(Interruption::Output) => return err("invalid-response"),
        _ => {}
    }
    if let Some(kind) = finished.spawn_error {
        // EACCES / EPERM / ERROR_ELEVATION_REQUIRED: everything but a missing file.
        if cfg!(windows) && kind != std::io::ErrorKind::NotFound {
            return run_elevated(executable, args, cancel);
        }
        return err("process-failed");
    }
    if finished.succeeded(&SUCCESS_CODES) {
        Ok(true)
    } else {
        err(classify_failure(&finished.stderr))
    }
}
