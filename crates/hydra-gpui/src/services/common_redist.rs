//! The common redistributables, Windows only: their installers are
//! downloaded into `<userData>/CommonRedist` at startup, and before a game
//! launches the preflight checks that the runtimes are on the system,
//! installing them with `install.bat` when they aren't (once it passes, the
//! `commonRedistPassed` flag skips it). The launch goes on whatever the
//! preflight answers.
//!
//! `HYDRA_COMMON_REDIST_DRY_RUN=1` (and every test run, through
//! `HYDRA_LIBRARY_SYNC_DRY_RUN`) skips the downloads and never runs
//! `install.bat`; the preflight then only reads the system checks.
//! `HYDRA_COMMON_REDIST_SYSTEM_ROOT=<folder>` stands in for `%SystemRoot%`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hydra_db::{Db, keys};

/// The installer files.
pub const REDISTRIBUTABLES: [&str; 6] = [
    "dotNetFx40_Full_setup.exe",
    "directx_Jun2010_redist.exe",
    "oalinst.exe",
    "install.bat",
    "xnafx40_redist.msi",
    "VisualCppRedist_AIO_x86_x64.exe",
];
const DOWNLOAD_BASE: &str =
    "https://github.com/hydralauncher/hydra-common-redist/raw/refs/heads/main/";
/// How long install.bat gets.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const INSTALL_COMPLETE: &str = "Installation complete";

fn flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty() && v != "0")
}

fn dry_run() -> bool {
    flag("HYDRA_COMMON_REDIST_DRY_RUN") || flag("HYDRA_LIBRARY_SYNC_DRY_RUN")
}

/// The installers' folder.
pub fn directory() -> Option<PathBuf> {
    hydra_db::paths::native_user_data().map(|d| d.join("CommonRedist"))
}

/// Every installer file is there.
pub fn can_install(dir: &Path) -> bool {
    let missing: Vec<&str> = REDISTRIBUTABLES
        .iter()
        .copied()
        .filter(|f| !dir.join(f).exists())
        .collect();
    if missing.is_empty() {
        log::info!("All redistributable installer files present");
        return true;
    }
    log::info!("Missing redistributable installer files: {missing:?}");
    false
}

fn system_root() -> PathBuf {
    std::env::var_os("HYDRA_COMMON_REDIST_SYSTEM_ROOT")
        .or_else(|| std::env::var_os("SystemRoot"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

/// The runtimes missing from the system.
pub fn missing_system_redistributables(system_root: &Path) -> Vec<&'static str> {
    let system32 = system_root.join("System32");
    let net = system_root.join("Microsoft.NET");
    let checks: [(&str, bool); 5] = [
        (
            "Visual C++ Runtime",
            system32.join("vcruntime140.dll").exists() && system32.join("msvcp140.dll").exists(),
        ),
        ("DirectX June 2010", system32.join("d3dx9_43.dll").exists()),
        ("OpenAL", system32.join("OpenAL32.dll").exists()),
        (
            ".NET Framework 4.0",
            net.join("Framework")
                .join("v4.0.30319")
                .join("clr.dll")
                .exists(),
        ),
        (
            "XNA Framework 4.0",
            net.join("assembly")
                .join("GAC_32")
                .join("Microsoft.Xna.Framework")
                .exists()
                || net
                    .join("assembly")
                    .join("GAC_MSIL")
                    .join("Microsoft.Xna.Framework")
                    .exists(),
        ),
    ];
    let mut missing = Vec::new();
    for (name, installed) in checks {
        log::info!(
            "System check: {name} - {}",
            if installed { "installed" } else { "MISSING" }
        );
        if !installed {
            missing.push(name);
        }
    }
    missing
}

/// Downloads every installer that isn't there (install.bat always, it
/// changes with the set).
pub fn download(dir: &Path) -> Result<(), String> {
    log::info!(
        "Starting download of redistributables to: {}",
        dir.display()
    );
    if dry_run() {
        eprintln!("[common-redist] dry run: skipped the installer downloads");
        return Err("dry run".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let http = reqwest::blocking::Client::builder()
        .user_agent(concat!("Hydra/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(10 * 60))
        .build()
        .map_err(|e| e.to_string())?;
    for redist in REDISTRIBUTABLES {
        let path = dir.join(redist);
        if path.exists() && redist != "install.bat" {
            log::info!("Skipping {redist} - already exists");
            continue;
        }
        log::info!("Downloading {redist}...");
        let bytes = http
            .get(format!("{DOWNLOAD_BASE}{redist}"))
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.bytes())
            .map_err(|e| format!("{redist}: {e}"))?;
        std::fs::write(&path, &bytes).map_err(|e| format!("{redist}: {e}"))?;
        log::info!("Downloaded {redist} successfully");
    }
    log::info!("All redistributables downloaded");
    Ok(())
}

/// The installers come down in the background at startup (Windows).
pub fn download_at_startup() {
    if !cfg!(windows) {
        return;
    }
    let Some(dir) = directory() else { return };
    std::thread::Builder::new()
        .name("common-redist".into())
        .spawn(move || {
            if let Err(error) = download(&dir) {
                log::error!("Failed to download the common redistributables: {error}");
            }
        })
        .ok();
}

/// Run install.bat hidden and follow its log until "Installation complete"
/// (true) or the 5 minute timeout.
fn install(dir: &Path) -> bool {
    if hydra_core::test_mode::block("common redistributables install") {
        let _ = dir;
        return false;
    }
    if dry_run() {
        eprintln!("[common-redist] dry run: install.bat not run");
        return false;
    }
    let log = std::env::temp_dir().join("common_redist_install.log");
    if !log.exists() {
        let _ = std::fs::write(&log, "");
    }
    let mut command = hydra_core::process::command("cmd");
    command.arg("/C").arg(dir.join("install.bat"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            log::error!("Failed to run preflight install.bat: {error}");
            return false;
        }
    };
    let started = Instant::now();
    let mut last = String::new();
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        if text != last {
            last = text.clone();
            // the last complete line
            let tail = text.split('\n').rev().nth(1).unwrap_or_default().trim();
            if !tail.is_empty() {
                log::info!("[common-redist] {tail}");
                progress("installing", Some(tail.to_string()));
            }
            if tail.contains(INSTALL_COMPLETE) {
                return true;
            }
        }
        // install.bat failed to run
        if let Ok(Some(status)) = child.try_wait()
            && !status.success()
        {
            log::error!("Failed to run preflight install.bat: {status}");
            return false;
        }
        if started.elapsed() > INSTALL_TIMEOUT {
            log::error!("Preflight installation timed out");
            return false;
        }
    }
}

/// The game launcher window's status line.
fn progress(status: &'static str, detail: Option<String>) {
    crate::game_launcher::preflight_progress(status, detail);
}

/// The preflight (blocking): true when the runtimes are there (or were
/// installed now). The game launches either way.
pub fn run_preflight(db: &Db) -> bool {
    if !cfg!(windows) {
        return true;
    }
    log::info!("Running common redistributables preflight check");
    if db.get::<bool>(keys::COMMON_REDIST_PASSED) == Some(true) {
        log::info!("Preflight already passed, skipping checks");
        progress("complete", None);
        return true;
    }
    let Some(dir) = directory() else {
        return false;
    };
    progress("checking", None);
    if !can_install(&dir) {
        log::info!("Installer files not downloaded, downloading now");
        progress("downloading", None);
        if let Err(error) = download(&dir) {
            log::error!("Failed to download installer files: {error}");
            progress("error", Some("download_failed".into()));
            return false;
        }
    }
    let missing = missing_system_redistributables(&system_root());
    if missing.is_empty() {
        log::info!("All redistributables are installed on the system");
        let _ = db.put(keys::COMMON_REDIST_PASSED, &true);
        progress("complete", None);
        return true;
    }
    log::info!("Some redistributables are missing on the system: {missing:?}");
    log::info!("Installing common redistributables");
    progress("installing", None);
    if install(&dir) {
        let _ = db.put(keys::COMMON_REDIST_PASSED, &true);
        progress("complete", None);
        log::info!("Preflight completed successfully");
        true
    } else {
        log::error!("Preflight installation did not complete successfully");
        progress("error", Some("install_failed".into()));
        false
    }
}
