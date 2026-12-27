//! Where each game's Wine prefix lives on Linux and macOS, and whether a folder is a
//! usable prefix.
//!
//! Prefixes live in `<userData>/wine-prefixes/<objectId>` unless the user
//! picked another root (`defaultWinePrefixPath`) or a prefix per game
//! (`game.winePrefixPath`). Hydra has its own userData folder, so a game whose
//! prefix only exists in the Electron app's folder keeps using that one: the
//! prefix holds the game's saves, and the game files themselves are shared by
//! both apps too.

use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value};

/// Folders of `drive_c/users` that are nobody's, whatever their case.
const NOBODY: [&str; 5] = [
    "all users",
    "default",
    "default user",
    "defaultuser0",
    "public",
];

/// The users' folders of a prefix, sorted, without those that Windows keeps
/// beside them.
pub fn user_folders(prefix: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(prefix.join("drive_c/users"));
    let mut names: Vec<String> = entries
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !NOBODY.contains(&name.to_lowercase().as_str()))
        .collect();
    names.sort();
    names
}

/// The folder of the user that Hydra's Wine runs as: the one with the login's
/// name, else the first. For macOS: Proton's user is always `steamuser`.
pub fn own_user_folder(prefix: &Path) -> Option<String> {
    own_among(user_folders(prefix), login_name().as_deref())
}

fn own_among(mut names: Vec<String>, login: Option<&str>) -> Option<String> {
    let own = login.and_then(|login| {
        let login = login.to_lowercase();
        names.iter().position(|name| name.to_lowercase() == login)
    });
    (!names.is_empty()).then(|| names.swap_remove(own.unwrap_or(0)))
}

/// As Wine finds it: `USER`, else the system's name for who runs this.
fn login_name() -> Option<String> {
    let name = std::env::var("USER").ok().or_else(system_login)?;
    let name = name.rsplit(['/', '\\']).next()?;
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(unix)]
fn system_login() -> Option<String> {
    // SAFETY: getpwuid_r fills `entry`, whose texts lie in `buffer`, which
    // outlives their use here.
    unsafe {
        let mut entry: libc::passwd = std::mem::zeroed();
        let mut buffer = vec![0 as libc::c_char; 4096];
        let mut found = std::ptr::null_mut();
        let failed = libc::getpwuid_r(
            libc::getuid(),
            &mut entry,
            buffer.as_mut_ptr(),
            buffer.len(),
            &mut found,
        );
        if failed != 0 || found.is_null() || entry.pw_name.is_null() {
            return None;
        }
        let name = std::ffi::CStr::from_ptr(entry.pw_name);
        Some(name.to_string_lossy().into_owned())
    }
}

#[cfg(not(unix))]
fn system_login() -> Option<String> {
    None
}

fn text<'a>(map: Option<&'a Map<String, Value>>, key: &str) -> Option<&'a str> {
    map?.get(key)?.as_str().filter(|s| !s.is_empty())
}

/// The built-in root: `<userData>/wine-prefixes` (Linux and macOS).
fn built_in_root(user_data: &Path) -> Option<PathBuf> {
    cfg!(any(target_os = "linux", target_os = "macos")).then(|| user_data.join("wine-prefixes"))
}

/// The folders a prefix may be found in, in order: Hydra's own userData, then
/// the Electron app's (read for migration, never created there).
#[derive(Clone, Debug)]
pub struct Roots {
    pub user_data: PathBuf,
    pub electron_user_data: Option<PathBuf>,
}

impl Roots {
    /// The app's folders (HYDRA_USER_DATA / HYDRA_ELECTRON_USER_DATA apply).
    pub fn current() -> Option<Roots> {
        Some(Roots {
            user_data: hydra_db::paths::native_user_data()?,
            electron_user_data: hydra_db::paths::electron_user_data(),
        })
    }
}

/// The prefixes' root: the configured one, else the built-in one.
pub fn default_root(roots: &Roots, prefs: Option<&Map<String, Value>>) -> Option<PathBuf> {
    text(prefs, "defaultWinePrefixPath")
        .map(PathBuf::from)
        .or_else(|| built_in_root(&roots.user_data))
}

/// The game's prefix under the configured root, else Hydra's built-in one,
/// else one the Electron app already made for it.
pub fn default_prefix_for_game(
    roots: &Roots,
    prefs: Option<&Map<String, Value>>,
    object_id: &str,
) -> Option<PathBuf> {
    if let Some(root) = text(prefs, "defaultWinePrefixPath") {
        return Some(Path::new(root).join(object_id));
    }
    let own = built_in_root(&roots.user_data)?.join(object_id);
    if own.exists() {
        return Some(own);
    }
    // A prefix the Electron app already made for this game (its saves live
    // there). It never made one on macOS.
    let electron = roots
        .electron_user_data
        .as_deref()
        .filter(|_| cfg!(target_os = "linux"))
        .and_then(built_in_root)
        .map(|root| root.join(object_id))
        .filter(|p| p.exists());
    Some(electron.unwrap_or(own))
}

/// The legacy `<userData>/wine-prefix` (one shared prefix).
fn legacy_prefix(roots: &Roots) -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    std::iter::once(roots.user_data.join("wine-prefix"))
        .chain(
            roots
                .electron_user_data
                .as_ref()
                .map(|d| d.join("wine-prefix")),
        )
        .find(|p| p.exists())
}

/// The game's own prefix, else the default one for its id, else (no id) the
/// legacy shared prefix when it exists.
pub fn effective_prefix(
    roots: &Roots,
    prefs: Option<&Map<String, Value>>,
    game_prefix: Option<&str>,
    object_id: Option<&str>,
) -> Option<PathBuf> {
    if let Some(prefix) = game_prefix.filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(prefix));
    }
    match object_id.filter(|id| !id.is_empty()) {
        Some(id) => default_prefix_for_game(roots, prefs, id),
        None => legacy_prefix(roots),
    }
}

/// The absolute path, `.` and `..` folded, without touching the disk.
fn lexical_absolute(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `~` expanded, then the real path; a prefix that doesn't exist yet keeps
/// its missing tail under the real path of the deepest folder that does.
pub fn resolve_prefix_path(prefix: &str, home: &Path) -> PathBuf {
    let expanded = if prefix == "~" {
        home.to_path_buf()
    } else if let Some(rest) = prefix.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(prefix)
    };
    let absolute = lexical_absolute(&expanded);
    if let Ok(real) = absolute.canonicalize() {
        return real;
    }
    let mut missing = Vec::new();
    let mut existing = absolute.clone();
    while !existing.exists() {
        let Some(parent) = existing.parent().map(Path::to_path_buf) else {
            break;
        };
        if let Some(name) = existing.file_name() {
            missing.push(name.to_os_string());
        }
        existing = parent;
    }
    let mut base = existing.canonicalize().unwrap_or(existing);
    for segment in missing.into_iter().rev() {
        base.push(segment);
    }
    base
}

/// The files and folders `wineboot` creates (the folders checked with lstat,
/// so a symlink doesn't count).
pub fn validate_prefix(prefix: &Path) -> bool {
    ["system.reg", "user.reg", "userdef.reg"]
        .iter()
        .all(|f| prefix.join(f).exists())
        && ["dosdevices", "drive_c"]
            .iter()
            .all(|d| std::fs::symlink_metadata(prefix.join(d)).is_ok_and(|m| m.is_dir()))
}

/// The user's home folder.
pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

#[cfg(test)]
mod user_tests {
    use super::*;

    #[test]
    fn the_user_is_never_a_folder_of_windows() {
        // sorted before and after "Default"
        for user in ["ana", "Ana", "zoe", "default2", "publica"] {
            let folder =
                std::env::temp_dir().join(format!("hydra-wine-users-{}", uuid::Uuid::new_v4()));
            let users = folder.join("drive_c/users");
            for nobody in ["Default", "PUBLIC", "Default User", "All Users"] {
                std::fs::create_dir_all(users.join(nobody)).unwrap();
            }
            assert_eq!(own_user_folder(&folder), None);
            std::fs::create_dir(users.join(user)).unwrap();
            assert_eq!(own_user_folder(&folder).as_deref(), Some(user));
            std::fs::remove_dir_all(&folder).unwrap();
        }
    }

    #[test]
    fn the_login_decides_between_users() {
        let names = || vec!["ana".to_string(), "Bia".into(), "steamuser".into()];
        assert_eq!(own_among(names(), Some("bia")).as_deref(), Some("Bia"));
        assert_eq!(own_among(names(), Some("carla")).as_deref(), Some("ana"));
        assert_eq!(own_among(names(), None).as_deref(), Some("ana"));
        assert_eq!(own_among(Vec::new(), Some("ana")), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_system_knows_the_login() {
        assert!(system_login().is_some_and(|name| !name.is_empty()));
    }
}
