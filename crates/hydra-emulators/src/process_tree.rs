//! Closes a Windows process and every process it started (`taskkill /PID
//! <pid> /T /F`), for the shadPS4 sessions (the launcher and its core) and
//! the PS4 ports (some run the game in a child process). Does nothing
//! elsewhere.

/// On its own thread; a failure is logged with `label` ("shadPS4",
/// "recompilation").
pub fn kill_windows_process_tree(pid: u32, label: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::path::PathBuf;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let system_root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let taskkill = system_root.join("System32").join("taskkill.exe");
        let label = label.to_string();
        std::thread::spawn(move || {
            // a test run refuses every process, but may close the one
            // stand-in it was allowed to start (HYDRA_DEV_STAND_IN_EMULATOR)
            // so a scripted Close ends its session
            let stand_in = std::env::var_os("HYDRA_DEV_STAND_IN_EMULATOR")
                .filter(|path| !path.is_empty())
                .is_some_and(|path| {
                    hydra_launch::processes::list().iter().any(|p| {
                        p.pid == pid
                            && p.exe.as_deref().is_some_and(|exe| {
                                std::path::Path::new(exe) == std::path::Path::new(&path)
                            })
                    })
                });
            let mut command = if stand_in {
                std::process::Command::new(&taskkill)
            } else {
                hydra_core::process::command(&taskkill)
            };
            match command
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                Ok(output) if output.status.success() => {}
                // taskkill's 128: no such process (it has exited since)
                Ok(output) if output.status.code() == Some(128) => log::warn!(
                    "Failed to close {label} process tree: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
                Ok(output) => log::error!(
                    "Failed to close {label} process tree: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
                Err(error) => log::error!("Failed to close {label} process tree: {error}"),
            }
        });
    }
    #[cfg(not(windows))]
    let _ = (pid, label);
}
