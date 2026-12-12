use std::collections::HashMap;
use std::hash::Hash;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use serde_json::Value;

use crate::achievement_hook::ROCKSTAR_UNINSTALLER;

const INSTALL_MANIFEST: &str = "installed.json";
const HEROIC_FLATPAK: &str = "com.heroicgameslauncher.hgl";
const WINE_DRIVE: &str = "drive_c";
const WINE_REGISTRY: &str = "system.reg";
const GALAXY_DATABASE: [&str; 5] = [
    "ProgramData",
    "GOG.com",
    "Galaxy",
    "storage",
    "galaxy-2.0.db",
];
const GOG_INFO_PREFIX: &str = "goggame-";
const GOG_INFO_SUFFIX: &str = ".info";
const WINE_UNINSTALL_SECTION: &str = r"microsoft\windows\currentversion\uninstall\";

static LAUNCHER_INSTALLS: LazyLock<Mutex<HashMap<PathBuf, bool>>> = LazyLock::new(Default::default);
static GOG_GAMES: LazyLock<Mutex<HashMap<PathBuf, bool>>> = LazyLock::new(Default::default);
static ROCKSTAR_PREFIXES: LazyLock<Mutex<HashMap<(PathBuf, PathBuf), bool>>> =
    LazyLock::new(Default::default);

fn cached<K: Eq + Hash>(
    cache: &Mutex<HashMap<K, bool>>,
    key: K,
    check: impl FnOnce(&K) -> bool,
) -> bool {
    if let Some(known) = cache
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(&key)
    {
        return *known;
    }
    let found = check(&key);
    cache
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(key, found);
    found
}

pub(crate) fn launcher_install(executable: &Path) -> bool {
    cached(&LAUNCHER_INSTALLS, executable.to_path_buf(), |executable| {
        let Ok(executable) = std::fs::canonicalize(executable) else {
            return false;
        };
        install_manifests().iter().any(|manifest| {
            let Ok(text) = std::fs::read_to_string(manifest) else {
                return false;
            };
            let Ok(manifest) = serde_json::from_str::<Value>(&text) else {
                return false;
            };
            install_paths(&manifest)
                .filter(|folder| !folder.is_empty())
                .filter_map(|folder| std::fs::canonicalize(folder).ok())
                .any(|folder| executable.starts_with(folder))
        })
    })
}

fn install_paths(manifest: &Value) -> Box<dyn Iterator<Item = &str> + '_> {
    let games: Box<dyn Iterator<Item = &Value>> = match manifest {
        Value::Object(map) => match map.get("installed") {
            Some(Value::Array(installed)) => Box::new(installed.iter()),
            _ => Box::new(map.values()),
        },
        Value::Array(installed) => Box::new(installed.iter()),
        _ => Box::new(std::iter::empty()),
    };
    Box::new(games.filter_map(|game| game.get("install_path").and_then(Value::as_str)))
}

fn install_manifests() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".config")));
    let mut heroic_roots = Vec::new();
    let mut folders = Vec::new();
    if let Some(config) = config {
        folders.push(config.join("legendary"));
        heroic_roots.push(config.join("heroic"));
    }
    if let Some(home) = home {
        heroic_roots.push(
            home.join(".var")
                .join("app")
                .join(HEROIC_FLATPAK)
                .join("config")
                .join("heroic"),
        );
    }
    if let Some(app_data) = std::env::var_os("APPDATA") {
        heroic_roots.push(PathBuf::from(app_data).join("heroic"));
    }
    for root in heroic_roots {
        folders.push(root.join("legendaryConfig").join("legendary"));
        folders.push(root.join("gog_store"));
    }
    folders
        .into_iter()
        .map(|folder| folder.join(INSTALL_MANIFEST))
        .collect()
}

pub(crate) fn gog_game(executable: &Path) -> bool {
    cached(&GOG_GAMES, executable.to_path_buf(), |executable| {
        hydra_core::achievement_game_files::collect_emulator_directories(executable)
            .iter()
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flat_map(|entries| entries.flatten())
            .any(|entry| {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                name.starts_with(GOG_INFO_PREFIX) && name.ends_with(GOG_INFO_SUFFIX)
            })
    })
}

pub(crate) fn galaxy_in_prefix(executable: &Path, prefix: Option<&Path>) -> bool {
    let found = prefixes(executable, prefix).iter().any(|prefix| {
        GALAXY_DATABASE
            .iter()
            .fold(prefix.join(WINE_DRIVE), |path, part| path.join(part))
            .is_file()
    }) && gog_game(executable);
    if found {
        log::info!(
            "{} is a GOG game in a Wine prefix with GOG Galaxy installed",
            executable.display()
        );
    }
    found
}

fn prefixes(executable: &Path, prefix: Option<&Path>) -> Vec<PathBuf> {
    let mut prefixes: Vec<PathBuf> = prefix.map(Path::to_path_buf).into_iter().collect();
    if let Some(own) = prefix_of(executable)
        && !prefixes.contains(&own)
    {
        prefixes.push(own);
    }
    prefixes
}

pub(crate) fn rockstar_install(executable: &Path, prefix: Option<&Path>) -> bool {
    prefixes(executable, prefix).into_iter().any(|prefix| {
        cached(
            &ROCKSTAR_PREFIXES,
            (executable.to_path_buf(), prefix),
            |(executable, prefix)| rockstar_in_prefix(executable, prefix),
        )
    })
}

fn prefix_of(executable: &Path) -> Option<PathBuf> {
    executable
        .ancestors()
        .find(|folder| {
            folder
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(WINE_DRIVE))
        })
        .and_then(Path::parent)
        .filter(|prefix| prefix.join(WINE_REGISTRY).is_file())
        .map(Path::to_path_buf)
}

fn rockstar_in_prefix(executable: &Path, prefix: &Path) -> bool {
    let Ok(bytes) = std::fs::read(prefix.join(WINE_REGISTRY)) else {
        return false;
    };
    let Ok(executable) = std::fs::canonicalize(executable) else {
        return false;
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut in_uninstall = false;
    let mut from_launcher = false;
    let mut location: Option<String> = None;
    for line in text.lines().chain(std::iter::once("[")) {
        if line.starts_with('[') {
            let found = in_uninstall
                && from_launcher
                && location
                    .take()
                    .and_then(|location| unix_path(prefix, &location))
                    .is_some_and(|folder| executable.starts_with(folder));
            if found {
                log::info!(
                    "Achievement hook: {} belongs to a Rockstar Games Launcher install in {}",
                    executable.display(),
                    prefix.display()
                );
                return true;
            }
            in_uninstall = unescape(line)
                .to_ascii_lowercase()
                .contains(WINE_UNINSTALL_SECTION);
            from_launcher = false;
            location = None;
            continue;
        }
        if !in_uninstall {
            continue;
        }
        if let Some(value) = value_of(line, "InstallLocation") {
            location = Some(value);
        } else if let Some(value) = value_of(line, "UninstallString") {
            from_launcher = value.to_ascii_lowercase().contains(ROCKSTAR_UNINSTALLER);
        }
    }
    false
}

fn value_of(line: &str, name: &str) -> Option<String> {
    let (key, rest) = line.strip_prefix('"')?.split_once("\"=")?;
    if !key.eq_ignore_ascii_case(name) {
        return None;
    }
    let quoted = &rest[rest.find('"')?..];
    let inner = quoted.strip_prefix('"')?.strip_suffix('"')?;
    Some(unescape(inner))
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if character == '\\' {
            out.extend(chars.next());
        } else {
            out.push(character);
        }
    }
    out
}

fn unix_path(prefix: &Path, windows: &str) -> Option<PathBuf> {
    let (drive, rest) = windows.trim().trim_matches('"').split_once(':')?;
    if drive.len() != 1 || !drive.chars().all(|letter| letter.is_ascii_alphabetic()) {
        return None;
    }
    let root = prefix
        .join("dosdevices")
        .join(format!("{}:", drive.to_ascii_lowercase()));
    let path = rest
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .fold(root, |path, part| path.join(part));
    std::fs::canonicalize(path).ok()
}
