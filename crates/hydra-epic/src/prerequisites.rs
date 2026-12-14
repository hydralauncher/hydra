//! Windows prerequisites of an Epic install: installed.json's
//! `prereq_info` names an installer inside the game folder. It runs directly
//! first; when Windows refuses the spawn (elevation required), it runs through
//! an elevated PowerShell supervisor that owns a kill-on-close Job Object and
//! stops the whole installer tree when the private cancel file appears.
//!
//! The supervisor starts through `ShellExecuteExW` ("runas") with a
//! plain-text command: no `-EncodedCommand`, no `-ExecutionPolicy Bypass`,
//! both behaviors antivirus heuristics look for (LBX-1723).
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
/// The supervisor's files, in its private directory: the job's C# source
/// and the installer to run.
const JOB_FILE: &str = "job.cs";
const PAYLOAD_FILE: &str = "job.json";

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

/// The installer the supervisor runs, for `job.json`.
fn supervisor_payload(executable: &str, args: &[String], cancellation: &str) -> String {
    let command = std::iter::once(executable.to_string())
        .chain(args.iter().cloned())
        .map(|a| quote_windows_argument(&a))
        .collect::<Vec<_>>()
        .join(" ");
    serde_json::json!({
        "executable": executable,
        "command": command,
        "cancellation": cancellation,
        "pollInterval": POLL_INTERVAL_MS,
    })
    .to_string()
}

/// The elevated supervisor's command: it compiles `job.cs` and runs the
/// installer `job.json` names, both in `directory`. Neither is a PowerShell
/// script, so no execution policy applies. Single quotes only, so the
/// command fits in one double-quoted argument.
fn supervisor_command(directory: &Path) -> String {
    let file = |name: &str| directory.join(name).to_string_lossy().replace('\'', "''");
    format!(
        "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; \
         try {{ Add-Type -LiteralPath '{source}'; \
         $epicPrerequisite = [IO.File]::ReadAllText('{payload}') | ConvertFrom-Json; \
         exit [HydraEpicPrerequisiteJob]::Run($epicPrerequisite.executable, \
         $epicPrerequisite.command, $epicPrerequisite.cancellation, \
         $epicPrerequisite.pollInterval) }} catch {{ exit 1 }}",
        source = file(JOB_FILE),
        payload = file(PAYLOAD_FILE),
    )
}

/// The arguments of `powershell.exe` for the supervisor.
fn supervisor_parameters(directory: &Path) -> String {
    format!(
        "-NoProfile -NonInteractive -Command \"{}\"",
        supervisor_command(directory)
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
        let payload = supervisor_payload(
            &executable.to_string_lossy(),
            args,
            &cancellation.to_string_lossy(),
        );
        std::fs::write(directory.join(JOB_FILE), JOB_SOURCE)
            .and_then(|()| std::fs::write(directory.join(PAYLOAD_FILE), payload))
            .map_err(|_| EpicError::new("prerequisites-required"))?;
        // The elevated supervisor can't be killed from here: cancellation
        // goes through its cancel file.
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
        let exit_code = run_as_administrator(&powershell(), &supervisor_parameters(&directory));
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = watcher.join();
        if let Some(reason) = *reason.lock().unwrap_or_else(|e| e.into_inner()) {
            return err(reason);
        }
        match exit_code {
            Some(code) if SUCCESS_CODES.contains(&(code as i32)) => Ok(true),
            _ => err("process-failed"),
        }
    })();
    let _ = std::fs::remove_dir_all(&directory);
    result
}

/// Runs `program` as administrator (the UAC prompt) with its window hidden,
/// and waits for it. Its exit code, or `None` when it didn't start: the user
/// declined the prompt, for one.
#[cfg(windows)]
fn run_as_administrator(program: &Path, parameters: &str) -> Option<u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, INFINITE, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
        ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;
    let wide = |text: &std::ffi::OsStr| -> Vec<u16> {
        text.encode_wide().chain(std::iter::once(0)).collect()
    };
    let verb = wide("runas".as_ref());
    let file = wide(program.as_os_str());
    let parameters = wide(parameters.as_ref());
    // SAFETY: the strings outlive the call, and the process handle is
    // closed once, after the wait.
    unsafe {
        let com = CoInitializeEx(
            std::ptr::null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = parameters.as_ptr();
        info.nShow = SW_HIDE;
        let started = ShellExecuteExW(&mut info) != 0;
        if com >= 0 {
            CoUninitialize();
        }
        if !started || info.hProcess.is_null() {
            return None;
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 0u32;
        let read = GetExitCodeProcess(info.hProcess, &mut code) != 0;
        CloseHandle(info.hProcess);
        read.then_some(code)
    }
}

#[cfg(not(windows))]
fn run_as_administrator(_program: &Path, _parameters: &str) -> Option<u32> {
    None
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

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;

    /// How long a supervisor may run before the test stops it and fails.
    const SUPERVISOR_DEADLINE: Duration = Duration::from_secs(60);
    /// How long the stand-in installer sleeps when nothing cancels it.
    const INSTALLER_SECONDS: u64 = 60;
    /// When the cancel test writes the cancel file: after the supervisor
    /// compiled the job and started the installer.
    const CANCEL_AFTER: Duration = Duration::from_secs(8);
    /// How soon after the cancel the supervisor must have exited.
    const STOP_WITHIN: Duration = Duration::from_secs(22);

    /// Runs the supervisor without elevation on `executable` and `args`;
    /// `cancel_after` writes the cancel file. Its exit code.
    fn supervise(executable: &str, args: &[&str], cancel_after: Option<Duration>) -> i32 {
        let directory = std::env::temp_dir().join(format!(
            "hydra-epic-prerequisite-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir(&directory).unwrap();
        let cancellation = directory.join("cancel");
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let payload = supervisor_payload(executable, &args, &cancellation.to_string_lossy());
        std::fs::write(directory.join(JOB_FILE), JOB_SOURCE).unwrap();
        std::fs::write(directory.join(PAYLOAD_FILE), payload).unwrap();
        let mut child = std::process::Command::new(powershell())
            .raw_arg(supervisor_parameters(&directory))
            .spawn()
            .unwrap();
        if let Some(after) = cancel_after {
            std::thread::sleep(after);
            assert!(
                child.try_wait().unwrap().is_none(),
                "exited before the cancel"
            );
            std::fs::write(&cancellation, "cancel").unwrap();
        }
        // A stuck supervisor fails the test instead of hanging the run.
        let deadline = Instant::now() + SUPERVISOR_DEADLINE;
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
        };
        let _ = std::fs::remove_dir_all(&directory);
        status
            .expect("the supervisor didn't exit before the deadline")
            .code()
            .unwrap()
    }

    /// A stand-in installer: PowerShell running `script` (cmd.exe doesn't
    /// read quoted switches like `"/c"`, and every argument is quoted).
    fn installer(script: &str) -> i32 {
        installer_cancelled_after(script, None)
    }

    fn installer_cancelled_after(script: &str, cancel_after: Option<Duration>) -> i32 {
        supervise(
            &powershell().to_string_lossy(),
            &["-NoProfile", "-NonInteractive", "-Command", script],
            cancel_after,
        )
    }

    #[test]
    fn supervisor_returns_the_installer_exit_code() {
        assert_eq!(installer("exit 3010"), 3010);
    }

    #[test]
    fn supervisor_stops_the_installer_on_cancel() {
        let started = Instant::now();
        let code = installer_cancelled_after(
            &format!("Start-Sleep {INSTALLER_SECONDS}"),
            Some(CANCEL_AFTER),
        );
        assert_eq!(code, 1);
        assert!(started.elapsed() < CANCEL_AFTER + STOP_WITHIN);
    }

    /// Shows a UAC prompt: run it with `--ignored` and approve the prompt.
    #[test]
    #[ignore]
    fn elevated_run_returns_the_installer_result() {
        let args = ["-NoProfile", "-NonInteractive", "-Command", "exit 3010"].map(String::from);
        assert!(run_elevated(&powershell(), &args, &Cancel::new()).unwrap());
    }

    #[test]
    fn supervisor_command_has_no_double_quotes() {
        let directory = Path::new(r"C:\Users\O'Brien\AppData\Local\Temp\hydra");
        let command = supervisor_command(directory);
        assert!(!command.contains('"'));
        assert!(command.contains(r"'C:\Users\O''Brien\AppData\Local\Temp\hydra\job.cs'"));
    }
}
