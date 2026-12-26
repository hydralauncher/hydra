//! Where each game's Wine prefix lives on Linux, and whether a folder is a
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

use crate::file_notes;

fn text<'a>(map: Option<&'a Map<String, Value>>, key: &str) -> Option<&'a str> {
    map?.get(key)?.as_str().filter(|s| !s.is_empty())
}

/// The built-in root: `<userData>/wine-prefixes` (Linux only).
fn built_in_root(user_data: &Path) -> Option<PathBuf> {
    cfg!(target_os = "linux").then(|| user_data.join("wine-prefixes"))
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
    if file_notes::metadata(&own).is_ok() {
        return Some(own);
    }
    // A prefix the Electron app already made for this game (its saves live
    // there).
    let electron = roots
        .electron_user_data
        .as_deref()
        .and_then(built_in_root)
        .map(|root| root.join(object_id))
        .filter(|p| file_notes::metadata(p).is_ok());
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
    file_notes::path(&absolute);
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
