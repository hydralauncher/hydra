//! Every child process the app starts goes through here.
//!
//! In a test run (`test_mode::account_writes_blocked`) [`command`] refuses
//! the program: the `Command` it gives back can't start (its program name
//! holds a nul byte, so `spawn`, `output` and `status` fail with
//! `InvalidInput` before any path search), and the refusal is logged once
//! per program ("test mode: blocked process <name>"). That covers game and
//! emulator executables, installers, version probes, `--help` calls,
//! scanners, Wine / umu / Proton queries, shells, openers and anything
//! else found in the user's folders or on PATH. A normal run gets the plain
//! `Command`.
//!
//! [`shipped`] is for the programs the app itself ships and runs headless
//! (7-Zip), and [`system`] for the operating system's
//! own read-only tools at an absolute path (Windows' `reg.exe` and
//! `attrib.exe`): neither is refused.

use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

/// The program name a refused command carries: never a file.
const REFUSED: &str = "hydra-test-mode-blocked\0";

/// True when `program` must not run in this process (test mode), logged
/// once per program name.
pub fn refused(program: &OsStr) -> bool {
    refused_in(crate::test_mode::account_writes_blocked(), program)
}

fn refused_in(test_mode: bool, program: &OsStr) -> bool {
    if !test_mode {
        return false;
    }
    let name = Path::new(program)
        .file_name()
        .unwrap_or(program)
        .to_string_lossy()
        .into_owned();
    crate::test_mode::block(&format!("process {name}"));
    true
}

/// `Command::new(program)`, refused in test mode (see the module header).
pub fn command(program: impl AsRef<OsStr>) -> Command {
    command_in(crate::test_mode::account_writes_blocked(), program.as_ref())
}

fn command_in(test_mode: bool, program: &OsStr) -> Command {
    if refused_in(test_mode, program) {
        Command::new(REFUSED)
    } else {
        Command::new(program)
    }
}

#[cfg(target_os = "linux")]
pub fn remove_hydra_appimage_environment(command: &mut Command) {
    let Some(app_dir) = std::env::var_os("APPDIR").filter(|dir| Path::new(dir).is_absolute())
    else {
        return;
    };
    let Ok(app_dir) = std::fs::canonicalize(app_dir) else {
        return;
    };
    if !std::env::current_exe().is_ok_and(|exe| exe.starts_with(&app_dir))
        || !app_dir.join("hydra-neo.desktop").is_file()
    {
        return;
    }
    for name in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
        command.env_remove(name);
    }
    if let Some(paths) = std::env::var_os("LD_LIBRARY_PATH") {
        let kept: Vec<_> = std::env::split_paths(&paths)
            .filter(|path| !path.as_os_str().is_empty() && !path.starts_with(&app_dir))
            .collect();
        match std::env::join_paths(&kept) {
            Ok(joined) if !kept.is_empty() => {
                command.env("LD_LIBRARY_PATH", joined);
            }
            _ => {
                command.env_remove("LD_LIBRARY_PATH");
            }
        }
    }
}

/// A program the app ships and runs headless (7-Zip): runs in
/// test mode too.
pub fn shipped(program: impl AsRef<OsStr>) -> Command {
    Command::new(program)
}

/// One of the operating system's own read-only tools, at an absolute
/// path (`%SystemRoot%\System32\reg.exe`): runs in test mode too.
pub fn system(program: impl AsRef<Path>) -> Command {
    debug_assert!(program.as_ref().is_absolute());
    Command::new(program.as_ref())
}

/// `%SystemRoot%\System32\<name>` (Windows).
pub fn system32(name: &str) -> std::path::PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    Path::new(&root).join("System32").join(name)
}
