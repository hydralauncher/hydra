//! A game's save folders: the ones Hydra found and the ones the player chose
//! (cloud saves v2 custom paths). A custom game has no known save location,
//! so after a session the files it wrote are offered as its saves.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use hydra_analytics::{Event, SaveLocationChange};
use hydra_cloud_save::model::SyncTrigger;
use hydra_cloud_save::{actions, custom_path, details, sync as engine};
use serde_json::{Value, json};

use crate::app::App;
use crate::game_ref::GameRef;
use crate::{Res, cloud, fail, library, usage};

/// A file counts as written in the session from this long before it
/// started (the clock of the start is Steam's) to this long after it ended
/// (a game may write while it closes).
const BEFORE_START: Duration = Duration::from_secs(2);
const AFTER_END: Duration = Duration::from_secs(120);
/// How many written files the plugin offers.
const OFFERED: usize = 4;
const MAX_DEPTH: usize = 8;
/// Entries looked at, at most, in one folder tree.
const MAX_ENTRIES: usize = 40_000;

/// Folders whose files are never saves.
const SKIPPED_DIRS: &[&str] = &[
    "temp",
    "tmp",
    "microsoft",
    "cache",
    "caches",
    "shadercache",
    "shader_cache",
    "gpucache",
    "code cache",
    "crashpad",
    "crashdumps",
    "crashes",
    "logs",
    "log",
    "windows",
    "mesa_shader_cache",
    "nvidia",
    "dxvk",
    "vkd3d",
    "fontconfig",
    "webcache",
    "inetcache",
    "d3dscache",
    "unity",
    "squirreltemp",
];
const SKIPPED_EXTENSIONS: &[&str] = &[
    "exe",
    "dll",
    "so",
    "log",
    "tmp",
    "dmp",
    "lock",
    "pdb",
    "pak",
    "dxvk-cache",
    "etl",
];

/// A place a game writes in, and what the player calls it.
struct Place {
    root: PathBuf,
    label: &'static str,
    /// Files right in it are offered one by one: the place itself holds more
    /// than this game's saves.
    broad: bool,
}

fn places(game_root: Option<&Path>, prefix: Option<&Path>) -> Vec<Place> {
    let mut places = Vec::new();
    if let Some(root) = game_root {
        places.push(Place {
            root: root.to_path_buf(),
            label: "Game folder",
            broad: true,
        });
    }
    match prefix {
        Some(prefix) => {
            let user = prefix.join("drive_c").join("users").join("steamuser");
            let at = |relative: &str| {
                relative
                    .split('/')
                    .fold(user.clone(), |p, part| p.join(part))
            };
            for (relative, label) in [
                ("Documents", "Documents"),
                ("Saved Games", "Saved Games"),
                ("AppData/Roaming", "AppData"),
                ("AppData/LocalLow", "AppData"),
                ("AppData/Local", "AppData"),
            ] {
                places.push(Place {
                    root: at(relative),
                    label,
                    broad: true,
                });
            }
            places.push(Place {
                root: user,
                label: "Proton prefix",
                broad: true,
            });
        }
        None => {
            let home = PathBuf::from(hydra_cloud_save::paths::home_dir());
            for (relative, label) in [(".local/share", "Home"), (".config", "Home")] {
                let root = relative
                    .split('/')
                    .fold(home.clone(), |p, part| p.join(part));
                places.push(Place {
                    root,
                    label,
                    broad: true,
                });
            }
        }
    }
    places
}

/// The most precise place a path is in.
fn place_of<'a>(places: &'a [Place], path: &Path) -> Option<&'a Place> {
    places
        .iter()
        .filter(|place| path.starts_with(&place.root))
        .max_by_key(|place| place.root.components().count())
}

fn skipped_dir(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with('.') || SKIPPED_DIRS.contains(&lower.as_str())
}

fn skipped_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower
        .rsplit_once('.')
        .is_some_and(|(_, extension)| SKIPPED_EXTENSIONS.contains(&extension))
}

/// The files under `root` changed between `from` and `to`. Links aren't
/// followed, and the folders in `walked_alone` are left to their own walk.
fn written(
    root: &Path,
    walked_alone: &[PathBuf],
    from: SystemTime,
    to: SystemTime,
    found: &mut Vec<(SystemTime, PathBuf, u64)>,
) {
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut seen = 0usize;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                let path = entry.path();
                if depth < MAX_DEPTH && !skipped_dir(&name) && !walked_alone.contains(&path) {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            if !kind.is_file() || skipped_file(&name) {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            let Ok(modified) = metadata.modified() else {
                continue;
            };
            if modified >= from && modified <= to {
                found.push((modified, entry.path(), metadata.len()));
            }
        }
    }
}

fn system_time(iso: &str) -> Option<SystemTime> {
    let at = chrono::DateTime::parse_from_rfc3339(iso).ok()?;
    Some(SystemTime::from(at.with_timezone(&chrono::Utc)))
}

fn iso(at: SystemTime) -> String {
    chrono::DateTime::<chrono::Utc>::from(at).to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// The game's folder (its install root, as the cloud saves guess it) and its
/// Proton prefix.
fn roots(app: &App, game: &GameRef) -> Res<(Option<PathBuf>, Option<PathBuf>)> {
    let Some((executable, prefix)) = library::install(app, game) else {
        return fail("not_installed", game.db_key());
    };
    let game_root = hydra_cloud_save::game_root::find_game_root_from_exe(&executable)
        .map(PathBuf::from)
        .or_else(|| Path::new(&executable).parent().map(Path::to_path_buf));
    Ok((game_root, prefix.map(PathBuf::from)))
}

/// The files the game wrote in its last session, newest first, each with
/// the location the plugin adds when the player picks it: its folder, or
/// the file alone when its folder holds more than this game's saves.
///
/// `[{ "name", "path", "where", "modifiedAt", "sizeBytes", "pick": { "path",
/// "kind": "dir" | "file" } }]`
pub fn session_files(app: &App, game: &GameRef) -> Res<Value> {
    let Some((started_at, ended_at)) = app.state.borrow().last_session(&game.key()) else {
        return Ok(json!([]));
    };
    let (Some(start), Some(end)) = (system_time(&started_at), system_time(&ended_at)) else {
        return Ok(json!([]));
    };
    let (game_root, prefix) = roots(app, game)?;
    let places = places(game_root.as_deref(), prefix.as_deref());
    let from = start.checked_sub(BEFORE_START).unwrap_or(start);
    let to = end + AFTER_END;
    let mut found = Vec::new();
    // Each place is walked on its own, so a place that is a link (Proton's
    // Documents can be one) is reached too, and each folder once.
    let roots: Vec<PathBuf> = places.iter().map(|place| place.root.clone()).collect();
    let mut walked: Vec<PathBuf> = Vec::new();
    for place in &places {
        let Ok(real) = place.root.canonicalize() else {
            continue;
        };
        if !real.is_dir() || walked.contains(&real) {
            continue;
        }
        walked.push(real);
        written(&place.root, &roots, from, to, &mut found);
    }
    found.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    found.dedup_by(|a, b| a.1 == b.1);
    let offered: Vec<Value> = found
        .into_iter()
        .take(OFFERED)
        .map(|(modified, path, size)| {
            let place = place_of(&places, &path);
            let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
            let whole_place = place.is_some_and(|place| place.broad && parent == place.root);
            let (pick_path, kind) = if whole_place {
                (path.clone(), "file")
            } else {
                (parent, "dir")
            };
            json!({
                "name": path.file_name().map(|n| n.to_string_lossy().into_owned()),
                "path": path.to_string_lossy(),
                "where": place.map(|place| place.label),
                "modifiedAt": iso(modified),
                "sizeBytes": size,
                "pick": { "path": pick_path.to_string_lossy(), "kind": kind },
            })
        })
        .collect();
    Ok(Value::Array(offered))
}

/// How a location reads in the panel: a file by its name, a folder by its
/// path from the place it is in (`~` for the home folder).
fn display(places: &[Place], path: &Path, kind: &str) -> (String, Option<&'static str>) {
    let place = place_of(places, path);
    if kind == "file" {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        return (name.unwrap_or_default(), place.map(|place| place.label));
    }
    if let Some(place) = place
        && place.label != "Home"
        && let Ok(relative) = path.strip_prefix(&place.root)
    {
        let base = place
            .root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        let shown = if relative.as_os_str().is_empty() {
            base.unwrap_or_default()
        } else if place.label == "Game folder" || place.label == "Proton prefix" {
            relative.to_string_lossy().into_owned()
        } else {
            Path::new(&base.unwrap_or_default())
                .join(relative)
                .to_string_lossy()
                .into_owned()
        };
        return (shown, Some(place.label));
    }
    let home = hydra_cloud_save::paths::home_dir();
    let text = path.to_string_lossy().into_owned();
    let shown = match text.strip_prefix(&home) {
        Some(rest) if !home.is_empty() => format!("~{rest}"),
        _ => text,
    };
    (shown, place.map(|place| place.label))
}

/// The save folders: the ones the player chose (`custom`, with the raw path
/// that removes them) and the ones Hydra found.
///
/// `{ "locations": [{ "name", "path", "kind", "where", "custom", "rawPath"
/// }], "cloud" }`
pub fn locations(app: &App, game: &GameRef) -> Res<Value> {
    let ctx = cloud::require(app, game)?;
    let file_details = match details::file_details(&ctx, &game.id()) {
        Ok(found) => found,
        Err(error) => return fail(&cloud::reason_of(&error), error.message),
    };
    let (game_root, prefix) = roots(app, game).unwrap_or((None, None));
    let places = places(game_root.as_deref(), prefix.as_deref());
    let mut locations = Vec::new();
    for custom in &file_details.custom_paths {
        let kind = custom.kind.clone().unwrap_or_else(|| "dir".into());
        let (name, place) = display(&places, Path::new(&custom.path), &kind);
        locations.push(json!({
            "name": name,
            "path": custom.path,
            "kind": kind,
            "where": place,
            "custom": true,
            "rawPath": custom.raw_path,
        }));
    }
    let mut found: Vec<String> = Vec::new();
    for file in &file_details.local.files {
        if file.raw_path.starts_with(custom_path::PREFIX) {
            continue;
        }
        let Some(absolute) = &file.absolute_path else {
            continue;
        };
        let root = absolute
            .strip_suffix(&file.relative_path)
            .map(|root| root.trim_end_matches(['/', '\\']).to_string())
            .filter(|root| !root.is_empty())
            .unwrap_or_else(|| {
                Path::new(absolute)
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        if !found.contains(&root) {
            found.push(root);
        }
    }
    for root in found {
        let (name, place) = display(&places, Path::new(&root), "dir");
        locations.push(json!({
            "name": name,
            "path": root,
            "kind": "dir",
            "where": place,
            "custom": false,
            "rawPath": null,
        }));
    }
    let start = prefix
        .as_ref()
        .map(|prefix| prefix.join("drive_c").join("users").join("steamuser"))
        .filter(|user| user.is_dir())
        .or(game_root)
        .map(|path| path.to_string_lossy().into_owned());
    Ok(json!({
        "locations": locations,
        "browseFrom": start,
        "cloud": app.state.borrow().cloud(&game.key()).cloned().unwrap_or(Value::Null),
    }))
}

/// The change to a location as a usage event. Never which location.
fn tracked(
    game: &GameRef,
    change: SaveLocationChange,
    file: Option<bool>,
    answer: Res<Value>,
) -> Res<Value> {
    let error = match &answer {
        Ok(answer) => answer.get("syncError").and_then(Value::as_str),
        Err(fail) => Some(fail.code.as_str()),
    };
    hydra_analytics::track(Event::SaveLocation {
        change,
        shop: usage::shop_of(game),
        file,
        error: error.map(usage::code_of),
    });
    answer
}

/// Backs up a folder or a file the player chose, and uploads it.
pub fn add(app: &App, game: &GameRef, path: &str, kind: &str) -> Res<Value> {
    let answer = back_up(app, game, path, kind);
    tracked(
        game,
        SaveLocationChange::Added,
        Some(kind == "file"),
        answer,
    )
}

fn back_up(app: &App, game: &GameRef, path: &str, kind: &str) -> Res<Value> {
    if kind != "dir" && kind != "file" {
        return fail("bad_request", format!("dir or file, not {kind}"));
    }
    let ctx = cloud::require(app, game)?;
    if let Err(error) = actions::add_custom_path_of_kind(&ctx, &game.id(), path, kind) {
        return fail(&cloud::reason_of(&error), error.message);
    }
    let result = engine::sync_game(&ctx, &game.id(), SyncTrigger::Manual, None, None, None);
    let synced = cloud::finished(app, &ctx, game, result);
    let mut answer = locations(app, game)?;
    match synced {
        Ok(cloud) => answer["cloud"] = cloud,
        Err(fail) => {
            log::warn!(
                "sync after adding a save folder: {}: {}",
                fail.code,
                fail.message
            );
            answer["syncError"] = json!(fail.code);
        }
    }
    Ok(answer)
}

/// Stops backing up a location the player chose (the files stay).
pub fn remove(app: &App, game: &GameRef, raw_path: &str) -> Res<Value> {
    let answer = drop_location(app, game, raw_path);
    tracked(game, SaveLocationChange::Removed, None, answer)
}

fn drop_location(app: &App, game: &GameRef, raw_path: &str) -> Res<Value> {
    let ctx = cloud::require(app, game)?;
    if let Err(error) = actions::remove_custom_path(&ctx, &game.id(), raw_path) {
        return fail(&cloud::reason_of(&error), error.message);
    }
    locations(app, game)
}

/// A chosen location moves: the new one is backed up first, then the old one
/// is dropped. The old one stays when the backup fails.
pub fn change(app: &App, game: &GameRef, raw_path: &str, path: &str, kind: &str) -> Res<Value> {
    let moved = back_up(app, game, path, kind).and_then(|added| {
        if added.get("syncError").is_some() {
            return Ok(added);
        }
        drop_location(app, game, raw_path)
    });
    tracked(game, SaveLocationChange::Moved, Some(kind == "file"), moved)
}

/// The entries of a folder the picker lists at first, and each time it asks for more.
const LISTED: usize = 400;

/// A place the picker offers to start from: its label, its group (`game`,
/// `windows` for the folders of the Proton prefix, `device`) and its folder.
fn picker_places(
    game_root: Option<&Path>,
    prefix: Option<&Path>,
) -> Vec<(&'static str, &'static str, PathBuf)> {
    let mut places = Vec::new();
    if let Some(root) = game_root {
        places.push(("Game folder", "game", root.to_path_buf()));
    }
    if let Some(prefix) = prefix {
        let user = prefix.join("drive_c").join("users").join("steamuser");
        for (label, relative) in [
            ("Documents", "Documents"),
            ("Saved Games", "Saved Games"),
            ("AppData / Roaming", "AppData/Roaming"),
            ("AppData / Local", "AppData/Local"),
            ("AppData / LocalLow", "AppData/LocalLow"),
        ] {
            let root = relative
                .split('/')
                .fold(user.clone(), |p, part| p.join(part));
            places.push((label, "windows", root));
        }
    }
    let home = PathBuf::from(hydra_cloud_save::paths::home_dir());
    // native games keep their saves here: a shortcut past the hidden names, which the list puts last
    places.push((".local/share", "device", home.join(".local").join("share")));
    places.push((".config", "device", home.join(".config")));
    places.push(("Home", "device", home));
    places.retain(|(_, _, root)| root.is_dir());
    places
}

/// A path inside a Proton prefix as the game sees it (`C:\users\…`), else as it is.
fn shown_path(prefix: Option<&Path>, path: &Path) -> String {
    let inside = prefix
        .map(|prefix| prefix.join("drive_c"))
        .and_then(|drive| path.strip_prefix(drive).ok().map(Path::to_path_buf));
    match inside {
        Some(rest) => {
            let parts: Vec<String> = rest
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            format!("C:\\{}", parts.join("\\"))
        }
        None => path.to_string_lossy().into_owned(),
    }
}

/// One folder for the save location picker: where the player can jump to,
/// where the folder is, and what it holds. Files the game's last session
/// changed come first; program files (`plain`) are no saves.
///
/// `{ "places": [{ "label", "group", "path" }], "path", "parent", "trail",
/// "shown", "entries": [{ "name", "path", "kind", "sizeBytes", "modifiedAt",
/// "changed", "plain" }], "more" }`
pub fn browse(app: &App, game: &GameRef, path: Option<&str>, listed: Option<usize>) -> Res<Value> {
    let listed = listed.unwrap_or(LISTED).max(LISTED);
    let (game_root, prefix) = roots(app, game).unwrap_or((None, None));
    let places = picker_places(game_root.as_deref(), prefix.as_deref());
    let folder = match path {
        Some(path) => PathBuf::from(path),
        None => match places.first() {
            Some((_, _, root)) => root.clone(),
            None => return fail("not_found", "nowhere to start"),
        },
    };
    let Ok(listing) = std::fs::read_dir(&folder) else {
        return fail("unreadable", folder.to_string_lossy());
    };
    let session = app
        .state
        .borrow()
        .last_session(&game.key())
        .and_then(|(start, end)| Some((system_time(&start)?, system_time(&end)?)))
        .map(|(start, end)| {
            (
                start.checked_sub(BEFORE_START).unwrap_or(start),
                end + AFTER_END,
            )
        });
    // (changed, hidden, is a file, name in lower case) sorts the list: hidden
    // names come last, since a game can keep its saves in one (`~/.game`)
    let mut entries: Vec<((bool, bool, bool, String), Value)> = Vec::new();
    for entry in listing.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let hidden = name.starts_with('.');
        // through links: Proton's Documents can be one
        let Ok(metadata) = std::fs::metadata(entry.path()) else {
            continue;
        };
        let is_dir = metadata.is_dir();
        let modified = metadata.modified().ok();
        let changed = !is_dir
            && matches!((modified, session), (Some(at), Some((from, to))) if at >= from && at <= to);
        entries.push((
            (!changed, hidden, !is_dir, name.to_lowercase()),
            json!({
                "name": name,
                "path": entry.path().to_string_lossy(),
                "kind": if is_dir { "dir" } else { "file" },
                "sizeBytes": if is_dir { Value::Null } else { json!(metadata.len()) },
                "modifiedAt": modified.map(iso),
                "changed": changed,
                "plain": !is_dir && skipped_file(&name),
            }),
        ));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let more = entries.len() > listed;
    let place = places
        .iter()
        .filter(|(_, _, root)| folder.starts_with(root))
        .max_by_key(|(_, _, root)| root.components().count());
    let trail: Vec<String> = match place {
        Some((label, _, root)) => std::iter::once(label.to_string())
            .chain(
                folder
                    .strip_prefix(root)
                    .into_iter()
                    .flat_map(Path::components)
                    .map(|part| part.as_os_str().to_string_lossy().into_owned()),
            )
            .collect(),
        None => vec![folder.to_string_lossy().into_owned()],
    };
    Ok(json!({
        "places": places
            .iter()
            .map(|(label, group, root)| json!({ "label": label, "group": group, "path": root.to_string_lossy() }))
            .collect::<Vec<_>>(),
        "path": folder.to_string_lossy(),
        "parent": folder.parent().map(|parent| parent.to_string_lossy().into_owned()),
        "trail": trail,
        "shown": shown_path(prefix.as_deref(), &folder),
        "entries": entries.into_iter().take(listed).map(|(_, entry)| entry).collect::<Vec<_>>(),
        "more": more,
    }))
}

#[cfg(test)]
mod picker_tests {
    use super::*;

    #[test]
    fn prefix_paths_read_as_windows_paths() {
        let prefix = Path::new("/steam/compatdata/1/pfx");
        let inside = prefix.join("drive_c/users/steamuser/AppData/Roaming");
        assert_eq!(
            shown_path(Some(prefix), &inside),
            "C:\\users\\steamuser\\AppData\\Roaming"
        );
        assert_eq!(
            shown_path(Some(prefix), Path::new("/home/deck/Games")),
            "/home/deck/Games"
        );
        assert_eq!(shown_path(None, &inside), inside.to_string_lossy());
    }
}
