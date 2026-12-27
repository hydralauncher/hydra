use std::path::Path;

use super::applicability::{path_is_foreign_environment, rule_is_applicable};
use super::types::{PathResolutionContext, ResolveSaveRulesInput};
use crate::cloud_save::manifest::hints::hints_for;
use crate::cloud_save::manifest::types::SaveRuleHints;

pub(crate) fn normalize_separators(value: &str) -> String {
    value.replace('\\', "/").trim_end_matches('/').to_string()
}

fn parent_path(value: &str) -> Option<String> {
    let normalized = normalize_separators(value);
    normalized
        .rsplit_once('/')
        .map(|(parent, _)| parent.to_string())
        .filter(|parent| !parent.is_empty())
}

fn basename(value: &str) -> Option<String> {
    normalize_separators(value)
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .map(ToString::to_string)
}

/// How many folders above the executable's folder an install folder name
/// hint may be, and how far `<base>` probing walks up.
const INSTALL_DIR_HINT_DEPTH: usize = 4;
const PROBE_DEPTH: usize = 3;

/// Unreal Engine puts its executables in `<Project>/Binaries/<platform>/`
/// (or `Engine/Binaries/<platform>/`) under the install folder.
const UNREAL_BINARY_PLATFORMS: [&str; 9] = [
    "win64",
    "win32",
    "wingdk",
    "wingrts",
    "winarm64",
    "linux",
    "linuxarm64",
    "mac",
    "macos",
];

/// The first folder of each manifest rule shaped `<base>/<folder>/…`, when it
/// is a literal name: `<base>` probing looks for it.
fn base_probe_segments(raw_paths: &[&str]) -> Vec<String> {
    let mut segments = Vec::new();
    for raw_path in raw_paths {
        let Some(rest) = normalize_separators(raw_path)
            .strip_prefix("<base>/")
            .map(str::to_string)
        else {
            continue;
        };
        let Some(first) = rest.split('/').next() else {
            continue;
        };
        if first.is_empty()
            || first == "."
            || first == ".."
            || first.contains(['*', '?', '[', ']', '{', '}', '<', '>'])
        {
            continue;
        }
        if !segments
            .iter()
            .any(|known: &String| known.eq_ignore_ascii_case(first))
        {
            segments.push(first.to_string());
        }
    }
    segments
}

/// Ancestors of `folder`, closest first, at most `depth` of them, never a
/// drive or filesystem root.
fn ancestors(folder: &str, depth: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = folder.to_string();
    while out.len() < depth {
        let Some(parent) = parent_path(&current) else {
            break;
        };
        // A drive ("C:") is a root, not an install folder.
        if parent.ends_with(':') {
            break;
        }
        out.push(parent.clone());
        current = parent;
    }
    out
}

/// The install folder from a launch executable relative to it (`steam/pbz.exe`).
fn strip_executable_hint(executable_path: &str, executables: &[String]) -> Option<String> {
    let lower = executable_path.to_ascii_lowercase();
    executables.iter().find_map(|relative| {
        let relative = relative.trim_matches('/').to_ascii_lowercase();
        if relative.is_empty() || !lower.ends_with(&format!("/{relative}")) {
            return None;
        }
        let root = &executable_path[..executable_path.len() - relative.len() - 1];
        (!root.is_empty() && !root.ends_with(':')).then(|| root.to_string())
    })
}

/// The closest ancestor folder named like the game's install folder.
fn install_dir_name_hint(executable_dir: &str, install_dirs: &[String]) -> Option<String> {
    std::iter::once(executable_dir.to_string())
        .chain(ancestors(executable_dir, INSTALL_DIR_HINT_DEPTH))
        .find(|folder| {
            basename(folder).is_some_and(|name| {
                install_dirs
                    .iter()
                    .any(|install_dir| install_dir.trim().eq_ignore_ascii_case(&name))
            })
        })
}

/// `<install>/<Project>/Binaries/Win64/game.exe` gives `<install>`.
fn unreal_install_dir(executable_path: &str) -> Option<String> {
    let segments = executable_path.split('/').collect::<Vec<_>>();
    if segments.len() < 5 {
        return None;
    }
    let platform = segments[segments.len() - 2];
    let binaries = segments[segments.len() - 3];
    if !binaries.eq_ignore_ascii_case("binaries")
        || !UNREAL_BINARY_PLATFORMS.contains(&platform.to_ascii_lowercase().as_str())
    {
        return None;
    }
    let root = segments[..segments.len() - 4].join("/");
    (!root.is_empty() && !root.ends_with(':')).then_some(root)
}

fn is_same_or_inside(folder: &str, root: &str) -> bool {
    let folder = folder.to_ascii_lowercase();
    let root = root.to_ascii_lowercase();
    folder == root || folder.starts_with(&format!("{root}/"))
}

fn probe_score(folder: &str, segments: &[String]) -> usize {
    segments
        .iter()
        .filter(|segment| Path::new(&join_path(folder, segment)).exists())
        .count()
}

/// `<base>`: the game's install folder.
///
/// 1. A Steam library folder (`…/steamapps/common/<dir>`).
/// 2. Candidates from the save rules endpoint's hints and the executable's
///    layout, in this order: the path minus a known launch executable
///    (`steam/pbz.exe`), the closest ancestor named like the install folder,
///    the Unreal Engine layout (`<install>/<Project>/Binaries/Win64/`); then
///    the executable's folder and up to three folders above it that are still
///    inside one of the earlier candidates.
/// 3. Among those, the one holding the most first folders of `<base>/<folder>/…`
///    rules wins; ties go to the earlier candidate. Without any candidate
///    from the hints or the layout, nothing is probed.
/// 4. When no candidate holds any (nothing on disk yet, or no such rules),
///    the first structural candidate from step 2, else the executable's folder.
fn install_directory(
    executable_path: Option<&str>,
    hints: &SaveRuleHints,
    probe_segments: &[String],
) -> Option<String> {
    let executable_path = normalize_separators(executable_path?);
    let marker = "/steamapps/common/";

    if let Some(index) = executable_path.to_ascii_lowercase().find(marker) {
        let game_start = index + marker.len();
        let game_end = executable_path[game_start..]
            .find('/')
            .map(|offset| game_start + offset)
            .unwrap_or(executable_path.len());

        return Some(executable_path[..game_end].to_string());
    }
    let executable_dir = parent_path(&executable_path)?;

    let mut structural = Vec::new();
    for candidate in [
        strip_executable_hint(&executable_path, &hints.executables),
        install_dir_name_hint(&executable_dir, &hints.install_dirs),
        unreal_install_dir(&executable_path),
    ]
    .into_iter()
    .flatten()
    {
        if !structural.contains(&candidate) {
            structural.push(candidate);
        }
    }

    if !probe_segments.is_empty() && !structural.is_empty() {
        let mut candidates = structural.clone();
        for candidate in
            std::iter::once(executable_dir.clone()).chain(ancestors(&executable_dir, PROBE_DEPTH))
        {
            // Above the install folder, a shared folder such as `D:/Games/Saves` could win.
            let inside_install = structural
                .iter()
                .any(|root| is_same_or_inside(&candidate, root));
            if inside_install && !candidates.contains(&candidate) {
                candidates.push(candidate);
            }
        }
        let best = candidates
            .iter()
            .map(|candidate| (probe_score(candidate, probe_segments), candidate))
            .filter(|(score, _)| *score > 0)
            // max_by_key keeps the last of equal scores; reverse so ties go to the earlier one.
            .rev()
            .max_by_key(|(score, _)| *score)
            .map(|(_, candidate)| candidate.clone());
        if let Some(best) = best {
            return Some(best);
        }
    }

    structural.into_iter().next().or(Some(executable_dir))
}

fn join_path(parent: &str, child: &str) -> String {
    format!(
        "{}/{}",
        parent.trim_end_matches('/'),
        child.trim_start_matches('/')
    )
}

type WindowsDirectories = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn fallback_windows_directories(home_dir: &str, app_data_dir: Option<&str>) -> WindowsDirectories {
    let local_app_data = app_data_dir
        .and_then(parent_path)
        .map(|parent| join_path(&parent, "Local"));
    let public = parent_path(home_dir).map(|users| join_path(&users, "Public"));
    let system_drive = home_dir
        .split_once('/')
        .map(|(root, _)| root)
        .filter(|root| root.ends_with(':'));

    (
        local_app_data,
        public,
        system_drive.map(|root| join_path(root, "ProgramData")),
        system_drive.map(|root| join_path(root, "Windows")),
    )
}

#[cfg(windows)]
fn windows_directories(home_dir: &str, app_data_dir: Option<&str>) -> WindowsDirectories {
    let fallback = fallback_windows_directories(home_dir, app_data_dir);
    let known = |folder| {
        known_folders::get_known_folder_path(folder)
            .map(|path| normalize_separators(&path.to_string_lossy()))
    };

    (
        known(known_folders::KnownFolder::LocalAppData).or(fallback.0),
        known(known_folders::KnownFolder::Public).or(fallback.1),
        known(known_folders::KnownFolder::ProgramData).or(fallback.2),
        known(known_folders::KnownFolder::Windows).or(fallback.3),
    )
}

#[cfg(not(windows))]
fn windows_directories(home_dir: &str, app_data_dir: Option<&str>) -> WindowsDirectories {
    fallback_windows_directories(home_dir, app_data_dir)
}

fn derived_steam_root(executable_path: Option<&str>) -> Option<String> {
    let executable_path = normalize_separators(executable_path?);
    let marker = "/steamapps/common/";
    let index = executable_path.to_ascii_lowercase().find(marker)?;

    Some(executable_path[..index].to_string())
}

#[cfg(windows)]
fn windows_saved_games_dir(home_dir: &str) -> Option<String> {
    known_folders::get_known_folder_path(known_folders::KnownFolder::SavedGames)
        .map(|path| normalize_separators(&path.to_string_lossy()))
        .or_else(|| Some(join_path(home_dir, "Saved Games")))
}

#[cfg(not(windows))]
fn windows_saved_games_dir(home_dir: &str) -> Option<String> {
    Some(join_path(home_dir, "Saved Games"))
}

pub fn build_context(input: &ResolveSaveRulesInput) -> Result<PathResolutionContext, String> {
    if !matches!(input.platform.as_str(), "windows" | "linux" | "mac") {
        return Err(format!(
            "Unsupported cloud save path platform: {}",
            input.platform
        ));
    }

    let home_dir = normalize_separators(&input.home_dir);
    let wine_prefix_path = input.wine_prefix_path.as_deref().map(normalize_separators);
    let documents_dir = input.documents_dir.as_deref().map(normalize_separators);
    let app_data_dir = input.app_data_dir.as_deref().map(normalize_separators);
    let os_username = basename(&home_dir).unwrap_or_else(|| "*".to_string());

    let (local_app_data_dir, public_dir, program_data_dir, windows_dir) =
        if input.platform == "windows" {
            windows_directories(&home_dir, app_data_dir.as_deref())
        } else {
            (None, None, None, None)
        };

    let (xdg_data_dir, xdg_config_dir) = match input.platform.as_str() {
        "windows" => (None, None),
        "mac" => (
            app_data_dir
                .clone()
                .or_else(|| Some(join_path(&home_dir, "Library"))),
            Some(join_path(&home_dir, "Library/Preferences")),
        ),
        _ => (
            Some(join_path(&home_dir, ".local/share")),
            app_data_dir
                .clone()
                .or_else(|| Some(join_path(&home_dir, ".config"))),
        ),
    };

    let derived_steam_root = (!input.shop.eq_ignore_ascii_case("epic"))
        .then(|| derived_steam_root(input.executable_path.as_deref()))
        .flatten();
    let configured_steam_root = (!input.shop.eq_ignore_ascii_case("epic"))
        .then(|| input.steam_path.as_deref().map(normalize_separators))
        .flatten()
        .filter(|root| derived_steam_root.as_ref() != Some(root));
    let windows_compatibility = matches!(input.platform.as_str(), "linux" | "mac")
        && input
            .executable_path
            .as_deref()
            .is_some_and(|path| path.to_ascii_lowercase().ends_with(".exe"));

    let mut context = PathResolutionContext {
        shop: input.shop.clone(),
        object_id: input.object_id.clone(),
        platform: input.platform.clone(),
        home_dir: home_dir.clone(),
        os_username,
        documents_dir,
        app_data_dir,
        local_app_data_dir,
        public_dir,
        program_data_dir,
        windows_dir,
        saved_games_dir: (input.platform == "windows")
            .then(|| windows_saved_games_dir(&home_dir))
            .flatten(),
        xdg_data_dir,
        xdg_config_dir,
        install_dir: None,
        wine_prefix_path,
        windows_compatibility,
        derived_steam_root,
        configured_steam_root,
        store_user_id: None,
    };

    // Rules for another OS or store never run here, so they must not pick `<base>`.
    let raw_paths = input
        .rules
        .iter()
        .filter(|rule| {
            rule_is_applicable(&rule.when, &context)
                && !path_is_foreign_environment(&rule.raw_path, &context)
        })
        .map(|rule| rule.raw_path.as_str())
        .collect::<Vec<_>>();
    context.install_dir = install_directory(
        input.executable_path.as_deref(),
        &hints_for(&input.shop, &input.object_id),
        &base_probe_segments(&raw_paths),
    );

    Ok(context)
}
