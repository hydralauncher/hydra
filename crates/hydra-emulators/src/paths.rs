//! The user folders emulators keep their settings in (the home folder,
//! %APPDATA%, %LOCALAPPDATA%, Documents) and the emulators' config
//! candidates.
//!
//! `HYDRA_TEST_EMULATOR_HOME` points all of them at a test folder (home,
//! `<home>\AppData\Roaming`, `<home>\AppData\Local`, `<home>\Documents`) and
//! limits detection to it, so a dev run never reads or launches the user's
//! real emulators.

use std::path::{Path, PathBuf};

/// The test override, when set.
pub fn test_home() -> Option<PathBuf> {
    std::env::var_os("HYDRA_TEST_EMULATOR_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The home folder.
pub fn home() -> PathBuf {
    if let Some(home) = test_home() {
        return home;
    }
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn env_dir(key: &str, fallback: impl FnOnce(PathBuf) -> PathBuf) -> PathBuf {
    if let Some(home) = test_home() {
        return fallback(home);
    }
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| fallback(home()))
}

/// %APPDATA%, else <home>/AppData/Roaming
pub fn app_data() -> PathBuf {
    env_dir("APPDATA", |h| h.join("AppData").join("Roaming"))
}

/// %LOCALAPPDATA%, else <home>/AppData/Local
pub fn local_app_data() -> PathBuf {
    env_dir("LOCALAPPDATA", |h| h.join("AppData").join("Local"))
}

/// <home>/Documents plus the OneDrive Documents folders.
pub fn windows_documents_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![home().join("Documents")];
    if test_home().is_none() {
        for key in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
            if let Some(root) = std::env::var_os(key).filter(|v| !v.is_empty()) {
                let docs = PathBuf::from(root).join("Documents");
                if !dirs.contains(&docs) {
                    dirs.push(docs);
                }
            }
        }
    }
    dirs
}

fn join(base: &Path, parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(base.to_path_buf(), |p, part| p.join(part))
}

pub fn duckstation_config_candidates() -> Vec<PathBuf> {
    let home = home();
    if cfg!(windows) {
        let mut out = vec![join(&local_app_data(), &["DuckStation", "settings.ini"])];
        out.extend(
            windows_documents_dirs()
                .iter()
                .map(|docs| join(docs, &["DuckStation", "settings.ini"])),
        );
        return out;
    }
    vec![
        join(&home, &[".local", "share", "duckstation", "settings.ini"]),
        join(
            &home,
            &[
                ".var",
                "app",
                "org.duckstation.DuckStation",
                "data",
                "duckstation",
                "settings.ini",
            ],
        ),
    ]
}

pub fn pcsx2_config_candidates(executable_path: Option<&str>) -> Vec<PathBuf> {
    let home = home();
    let beside = executable_path.map(|exe| {
        join(
            Path::new(exe).parent().unwrap_or(Path::new("")),
            &["inis", "PCSX2.ini"],
        )
    });
    let mut out = if cfg!(windows) {
        let mut out: Vec<PathBuf> = windows_documents_dirs()
            .iter()
            .map(|docs| join(docs, &["PCSX2", "inis", "PCSX2.ini"]))
            .collect();
        out.push(join(&local_app_data(), &["PCSX2", "inis", "PCSX2.ini"]));
        out
    } else {
        vec![
            join(&home, &[".config", "PCSX2", "inis", "PCSX2.ini"]),
            join(
                &home,
                &[
                    ".var",
                    "app",
                    "net.pcsx2.PCSX2",
                    "config",
                    "PCSX2",
                    "inis",
                    "PCSX2.ini",
                ],
            ),
        ]
    };
    out.extend(beside);
    out
}

pub fn rpcs3_gui_configs_candidates(executable_path: Option<&str>) -> Vec<PathBuf> {
    let home = home();
    let file = ["GuiConfigs", "persistent_settings.dat"];
    let beside =
        executable_path.map(|exe| join(Path::new(exe).parent().unwrap_or(Path::new("")), &file));
    let mut out = Vec::new();
    if cfg!(windows) {
        out.push(join(&app_data(), &["rpcs3", file[0], file[1]]));
    } else {
        if cfg!(target_os = "macos") {
            out.push(join(
                &home,
                &["Library", "Application Support", "rpcs3", file[0], file[1]],
            ));
        }
        out.push(join(&home, &[".config", "rpcs3", file[0], file[1]]));
        if cfg!(target_os = "linux")
            && let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|_| test_home().is_none())
        {
            let xdg = PathBuf::from(xdg);
            if xdg.is_absolute() {
                out.push(join(&xdg, &["rpcs3", file[0], file[1]]));
            }
        }
        out.push(join(
            &home,
            &[
                ".var",
                "app",
                "net.rpcs3.RPCS3",
                "config",
                "rpcs3",
                file[0],
                file[1],
            ],
        ));
    }
    out.extend(beside);
    out
}

/// The parents of GuiConfigs/.
pub fn rpcs3_config_roots(executable_path: Option<&str>) -> Vec<PathBuf> {
    rpcs3_gui_configs_candidates(executable_path)
        .into_iter()
        .filter_map(|p| p.parent().and_then(Path::parent).map(Path::to_path_buf))
        .collect()
}

pub fn find_existing(paths: &[PathBuf]) -> Option<PathBuf> {
    paths.iter().find(|p| p.exists()).cloned()
}

pub fn retroarch_config_roots(executable_path: &str) -> Vec<PathBuf> {
    let home = home();
    if executable_path.contains("org.libretro.RetroArch") {
        return vec![join(
            &home,
            &[
                ".var",
                "app",
                "org.libretro.RetroArch",
                "config",
                "retroarch",
            ],
        )];
    }
    let mut roots = vec![
        Path::new(executable_path)
            .parent()
            .unwrap_or(Path::new(""))
            .to_path_buf(),
    ];
    if cfg!(windows) {
        if test_home().is_some() || std::env::var_os("APPDATA").is_some() {
            roots.push(app_data().join("RetroArch"));
        }
    } else if cfg!(target_os = "macos") {
        roots.push(join(
            &home,
            &["Library", "Application Support", "RetroArch"],
        ));
    } else {
        roots.push(join(&home, &[".config", "retroarch"]));
    }
    roots
}

pub fn retroarch_config_candidates(executable_path: &str) -> Vec<PathBuf> {
    retroarch_config_roots(executable_path)
        .into_iter()
        .flat_map(|root| {
            [
                root.join("retroarch.cfg"),
                root.join("config").join("retroarch.cfg"),
            ]
        })
        .collect()
}
