//! The optional Linux gaming tools Hydra can wrap a launch with, and
//! winetricks.

use std::path::Path;
use std::process::Stdio;

fn succeeds(program: &str, args: &[&str]) -> bool {
    hydra_core::process::command(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Whether GameMode works: gamemoderun on PATH, both libgamemode libraries in
/// the linker cache, and a trial run that succeeds.
pub fn gamemode_available() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    if !succeeds("/bin/sh", &["-c", "command -v gamemoderun"]) {
        return false;
    }
    let has_libraries = ["/usr/sbin/ldconfig", "/sbin/ldconfig", "ldconfig"]
        .iter()
        .any(|ldconfig| {
            hydra_core::process::command(ldconfig)
                .arg("-p")
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .is_ok_and(|o| {
                    let text = String::from_utf8_lossy(&o.stdout);
                    o.status.success()
                        && text.contains("libgamemode.so")
                        && text.contains("libgamemodeauto.so")
                })
        });
    has_libraries && succeeds("gamemoderun", &["/bin/sh", "-c", "exit 0"])
}

/// Whether `mangohud --version` runs (Linux).
pub fn mangohud_available() -> bool {
    cfg!(target_os = "linux") && succeeds("mangohud", &["--version"])
}

/// Whether `winetricks --version` runs (Linux).
pub fn winetricks_available() -> bool {
    cfg!(target_os = "linux") && succeeds("winetricks", &["--version"])
}

/// Winetricks' own window on the game's prefix, detached.
#[cfg(unix)]
pub fn open_winetricks(prefix: &Path) -> Result<(), String> {
    let mut command = hydra_core::process::command("winetricks");
    command
        .env("WINEPREFIX", prefix)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::detach(&mut command);
    let mut child = command
        .spawn()
        .map_err(|e| format!("Failed to launch winetricks: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(not(unix))]
pub fn open_winetricks(_prefix: &Path) -> Result<(), String> {
    Err("winetricks is Linux only".into())
}
