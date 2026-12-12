//! Goldberg's `steam_settings/achievements.json` and its icons for a Steam
//! game's emulator, written next to the game before it launches (the runner
//! with its statuses is the app's `services/achievement_export.rs`).
//!
//! Every write stays inside the game's containment root (the real path of
//! its search root): the `steam_settings` folders and each icon folder are
//! resolved through their links and refused when they lead out of it.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::achievement_game_files::{
    ACHIEVEMENTS_FILE_NAME, STEAM_SETTINGS_DIR_NAME, find_steam_settings_directories, real_path,
    resolve_contained_directory, resolve_game_search_root,
};

/// The icon folder a new `achievements.json` points to.
pub const IMAGES_DIR_NAME: &str = "images";
/// The icon folders an existing `steam_settings` folder may already have.
const EXISTING_IMAGES_DIR_NAMES: [&str; 3] = [IMAGES_DIR_NAME, "img", "achievement_images"];
const ALTERNATE_ICON_GRAY_KEY: &str = "icon_gray";
const DEFAULT_ICON_EXTENSION: &str = ".jpg";
const ALLOWED_ICON_EXTENSIONS: [&str; 6] = [".jpg", ".jpeg", ".png", ".gif", ".webp", ".bmp"];
/// The file is always generated in English.
pub const METADATA_LANGUAGE: &str = "en";

/// Icon downloads: how many run at once, each one's timeout, and how often
/// progress is reported.
pub const ICON_CONCURRENCY: usize = 8;
pub const ICON_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const PROGRESS_REPORT_INTERVAL: usize = 10;

const LOG: &str = "achievements";

/// Where an icon goes (relative to its steam_settings folder) and where it
/// comes from (empty when the catalogue has none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    pub relative_path: String,
    pub url: String,
}

/// One achievement in `achievements.json`, fields in the order they are
/// written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub description: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
    pub hidden: u8,
    pub icon: String,
    pub icongray: String,
    pub name: String,
}

/// A generated `achievements.json` and the icons it names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    pub entries: Vec<Entry>,
    pub icons: Vec<Icon>,
}

/// A `steam_settings` folder and the icons it still needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub steam_settings_directory: PathBuf,
    pub icons: Vec<Icon>,
}

/// An export's containment root and the folders that still need icons.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Export {
    pub containment_root: PathBuf,
    pub targets: Vec<Target>,
}

fn text<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    object.get(key).and_then(Value::as_str)
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// The extension of the last `/` segment, dot included (trailing slashes
/// ignored).
fn posix_extname(path: &str) -> &str {
    let base = path.trim_end_matches('/');
    let base = base.rsplit('/').next().unwrap_or_default();
    match base.rfind('.') {
        Some(0) | None => "",
        Some(index) => &base[index..],
    }
}

/// An icon's extension: the URL path's when it's a known image one, else
/// `.jpg` (also for a URL that doesn't parse).
fn icon_extension(url: &str) -> String {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return DEFAULT_ICON_EXTENSION.to_string();
    };
    let extension = posix_extname(parsed.path()).to_lowercase();
    if ALLOWED_ICON_EXTENSIONS.contains(&extension.as_str()) {
        extension
    } else {
        DEFAULT_ICON_EXTENSION.to_string()
    }
}

/// An achievement's icon URLs (colored, gray): a gray icon that is only a
/// folder (ends in `/`) or missing falls back to the colored one.
fn icon_urls(achievement: &Map<String, Value>) -> (String, String) {
    let icon = text(achievement, "icon").unwrap_or_default().to_string();
    let icongray = match text(achievement, "icongray") {
        Some(gray) if gray.ends_with('/') => icon.clone(),
        Some(gray) => gray.to_string(),
        None => String::new(),
    };
    let icongray = if icongray.is_empty() {
        icon.clone()
    } else {
        icongray
    };
    (icon, icongray)
}

/// The catalogue's achievements that have a name.
fn named(achievements: &[Value]) -> impl Iterator<Item = (&Map<String, Value>, &str)> {
    achievements.iter().filter_map(|a| {
        let object = a.as_object()?;
        let name = text(object, "name").filter(|n| !n.is_empty())?;
        Some((object, name))
    })
}

/// One entry per named achievement, its icons at `<images>/<n>.<ext>` and
/// `<images>/<n>_gray.<ext>` (n from 1).
pub fn build(achievements: &[Value], images_dir: &str) -> Metadata {
    let mut metadata = Metadata::default();
    for (achievement, name) in named(achievements) {
        let (icon, icongray) = icon_urls(achievement);
        let position = metadata.entries.len() + 1;
        let icon_path = format!("{images_dir}/{position}{}", icon_extension(&icon));
        let icongray_path = format!("{images_dir}/{position}_gray{}", icon_extension(&icongray));
        let or_name = |key: &str, fallback: &str| {
            text(achievement, key)
                .map(str::to_string)
                .unwrap_or_else(|| fallback.to_string())
        };
        metadata.entries.push(Entry {
            description: or_name("description", ""),
            display_name: or_name("displayName", name),
            hidden: u8::from(truthy(achievement.get("hidden"))),
            icon: icon_path.clone(),
            icongray: icongray_path.clone(),
            name: name.to_string(),
        });
        metadata.icons.push(Icon {
            relative_path: icon_path,
            url: icon,
        });
        metadata.icons.push(Icon {
            relative_path: icongray_path,
            url: icongray,
        });
    }
    metadata
}

/// An icon path from a file as a relative path with `/` separators and no
/// `.`/empty segments; absolute paths, drive letters and `..` are refused.
pub fn sanitize_relative_icon_path(value: Option<&Value>) -> Option<String> {
    let path = value?.as_str()?;
    let normalized = path
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
        .replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') {
        return None;
    }
    let mut chars = normalized.chars();
    if chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.next() == Some(':') {
        return None;
    }
    let segments: Vec<&str> = normalized
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    if segments.is_empty() || segments.contains(&"..") {
        return None;
    }
    Some(segments.join("/"))
}

/// An existing entry's icon paths: `icon`, and `icongray` else the
/// `icon_gray` spelling. A `null` entry has no fields to read: `None`, which
/// ends the whole export.
fn existing_entry_icon_paths(entry: &Value) -> Option<(Option<String>, Option<String>)> {
    if entry.is_null() {
        return None;
    }
    let field = |key: &str| entry.as_object().and_then(|o| o.get(key));
    let icongray = field("icongray")
        .filter(|v| !v.is_null())
        .or_else(|| field(ALTERNATE_ICON_GRAY_KEY));
    Some((
        sanitize_relative_icon_path(field("icon")),
        sanitize_relative_icon_path(icongray),
    ))
}

/// The catalogue's URLs for the icon paths an existing file already names
/// (achievements matched without case).
pub fn icons_for_existing(achievements: &[Value], existing: &[Value]) -> Vec<Icon> {
    let urls: HashMap<String, (String, String)> = named(achievements)
        .map(|(achievement, name)| (name.to_uppercase(), icon_urls(achievement)))
        .collect();
    let mut icons = Vec::new();
    for entry in existing {
        let Some(name) = entry.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some((icon_url, icongray_url)) = urls.get(&name.to_uppercase()) else {
            continue;
        };
        let Some((icon_path, icongray_path)) = existing_entry_icon_paths(entry) else {
            continue;
        };
        for (path, url) in [(icon_path, icon_url), (icongray_path, icongray_url)] {
            if let Some(path) = path
                && !url.is_empty()
            {
                icons.push(Icon {
                    relative_path: path,
                    url: url.clone(),
                });
            }
        }
    }
    icons
}

fn dir_names(path: &Path) -> Option<Vec<String>> {
    Some(
        std::fs::read_dir(path)
            .ok()?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect(),
    )
}

/// The first of images / img / achievement_images that has anything in it.
fn existing_images_dir_name(steam_settings: &Path) -> Option<&'static str> {
    EXISTING_IMAGES_DIR_NAMES.into_iter().find(|name| {
        dir_names(&steam_settings.join(name)).is_some_and(|entries| !entries.is_empty())
    })
}

/// The existing file's array, else `None` (missing, unreadable, not JSON,
/// not an array).
fn read_existing_entries(steam_settings: &Path) -> Option<Vec<Value>> {
    let contents = std::fs::read_to_string(steam_settings.join(ACHIEVEMENTS_FILE_NAME)).ok()?;
    match serde_json::from_str(&contents).ok()? {
        Value::Array(entries) => Some(entries),
        _ => None,
    }
}

/// Every icon path the entries name (`None` when an entry is `null`, see
/// above).
fn referenced_icon_paths(entries: &[Value]) -> Option<Vec<String>> {
    let mut paths = Vec::new();
    for entry in entries {
        let (icon, icongray) = existing_entry_icon_paths(entry)?;
        paths.extend(icon);
        paths.extend(icongray);
    }
    Some(paths)
}

fn posix_split(path: &str) -> (&str, &str) {
    match path.rfind('/') {
        Some(index) => (&path[..index], &path[index + 1..]),
        None => (".", path),
    }
}

/// Every named icon's file is in its folder.
fn has_every_referenced_icon(steam_settings: &Path, paths: &[String]) -> bool {
    let mut by_directory: Vec<(&str, Vec<&str>)> = Vec::new();
    for path in paths {
        let (directory, file) = posix_split(path);
        match by_directory.iter_mut().find(|(d, _)| *d == directory) {
            Some((_, files)) => files.push(file),
            None => by_directory.push((directory, vec![file])),
        }
    }
    by_directory.into_iter().all(|(directory, files)| {
        let folder = if directory == "." {
            steam_settings.to_path_buf()
        } else {
            steam_settings.join(directory)
        };
        dir_names(&folder).is_some_and(|present| {
            let present: HashSet<String> = present.into_iter().collect();
            files.iter().all(|f| present.contains(*f))
        })
    })
}

/// The icons the file names are all there, else (no names) an images folder
/// has something in it.
fn has_complete_images(steam_settings: &Path, existing: Option<&[Value]>) -> Option<bool> {
    let referenced = match existing {
        Some(entries) => referenced_icon_paths(entries)?,
        None => Vec::new(),
    };
    Some(if referenced.is_empty() {
        existing_images_dir_name(steam_settings).is_some()
    } else {
        has_every_referenced_icon(steam_settings, &referenced)
    })
}

/// Writes `achievements.json` through a newly created temporary file and a
/// rename, only inside the containment root.
fn write_achievements_file(
    root: &Path,
    steam_settings: &Path,
    contents: &str,
) -> Result<(), String> {
    let resolved = resolve_contained_directory(root, steam_settings).ok_or_else(|| {
        format!(
            "Refusing to write {ACHIEVEMENTS_FILE_NAME}: {} is outside {}",
            steam_settings.display(),
            root.display()
        )
    })?;
    let file = resolved.join(ACHIEVEMENTS_FILE_NAME);
    let temporary = PathBuf::from(format!("{}.{}.tmp", file.display(), uuid::Uuid::new_v4()));
    let write = || -> std::io::Result<()> {
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        out.write_all(contents.as_bytes())?;
        drop(out);
        std::fs::rename(&temporary, &file)
    };
    write().map_err(|error| {
        let _ = std::fs::remove_file(&temporary);
        error.to_string()
    })
}

/// The containment root: the real path of the game's search root.
pub fn containment_root(executable: &Path) -> Option<PathBuf> {
    real_path(&resolve_game_search_root(executable))
}

/// The metadata export for a Steam game whose executable is `executable`
/// (already resolved): writes the missing `achievements.json` files and
/// returns the icons still to download. `fetch` is
/// `GET /games/:shop/:objectId/achievements?language=en` (its failure counts
/// as no achievements); `aborted` is checked between steps. `Err` means an
/// existing file has a `null` entry.
pub fn generate(
    shop: &str,
    object_id: &str,
    executable: &Path,
    fetch: impl FnOnce() -> Result<Vec<Value>, String>,
    aborted: &dyn Fn() -> bool,
) -> Result<Option<Export>, String> {
    if shop != "steam" {
        return Ok(None);
    }
    let Some(root) = containment_root(executable) else {
        return Ok(None);
    };
    let directories = find_steam_settings_directories(executable);
    if aborted() {
        return Ok(None);
    }
    if directories.is_empty() {
        log::info!(target: LOG,
            "No {STEAM_SETTINGS_DIR_NAME} directory found for {object_id} from {}",
            executable.display()
        );
        return Ok(None);
    }
    let existing: Vec<Option<Vec<Value>>> = directories
        .iter()
        .map(|d| read_existing_entries(d))
        .collect();
    let images_dir_names: Vec<Option<&str>> = directories
        .iter()
        .map(|d| existing_images_dir_name(d))
        .collect();
    let mut missing_images = Vec::new();
    for (index, directory) in directories.iter().enumerate() {
        let complete = has_complete_images(directory, existing[index].as_deref())
            .ok_or_else(|| format!("{} has a null entry", directory.display()))?;
        if !complete {
            missing_images.push(index);
        }
    }
    let missing_achievements: Vec<usize> = (0..directories.len())
        .filter(|&i| existing[i].is_none())
        .collect();
    if missing_achievements.is_empty() && missing_images.is_empty() {
        log::info!(target: LOG,
            "Achievement metadata for {object_id} is already present, nothing to generate"
        );
        return Ok(None);
    }
    let achievements = fetch().unwrap_or_else(|error| {
        if !aborted() {
            log::error!(target: LOG, "Failed to fetch achievement data for {object_id}: {error}");
        }
        Vec::new()
    });
    if aborted() {
        return Ok(None);
    }
    let default_metadata = build(&achievements, IMAGES_DIR_NAME);
    if default_metadata.entries.is_empty() {
        log::info!(target: LOG,
            "The catalogue returned no achievements for {object_id}, nothing to generate"
        );
        return Ok(None);
    }

    // write the missing achievements.json files
    let mut generated_icons: HashMap<usize, Vec<Icon>> = HashMap::new();
    for &index in &missing_achievements {
        if aborted() {
            return Ok(None);
        }
        let directory = &directories[index];
        let metadata = match images_dir_names[index] {
            Some(images_dir) => build(&achievements, images_dir),
            None => default_metadata.clone(),
        };
        generated_icons.insert(index, metadata.icons);
        let contents = serde_json::to_string_pretty(&metadata.entries).unwrap_or_default();
        match write_achievements_file(&root, directory, &contents) {
            Ok(()) => log::info!(target: LOG,
                "Generated {ACHIEVEMENTS_FILE_NAME} for {object_id} at {}",
                directory.display()
            ),
            Err(error) => log::error!(target: LOG,
                "Failed to write {ACHIEVEMENTS_FILE_NAME} at {}: {error}",
                directory.display()
            ),
        }
    }

    let targets = missing_images
        .into_iter()
        .map(|index| {
            let icons = match &existing[index] {
                Some(entries) => icons_for_existing(&achievements, entries),
                None => generated_icons
                    .remove(&index)
                    .unwrap_or_else(|| default_metadata.icons.clone()),
            };
            Target {
                steam_settings_directory: directories[index].clone(),
                icons: icons
                    .into_iter()
                    .filter(|i| i.url.starts_with("http"))
                    .collect(),
            }
        })
        .filter(|t| !t.icons.is_empty())
        .collect();
    Ok(Some(Export {
        containment_root: root,
        targets,
    }))
}

/// An icon to download: the file it becomes and its URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingIcon {
    pub file: PathBuf,
    pub url: String,
}

/// Makes each segment under `root` (non-recursive mkdir, an existing one is
/// fine), refusing any that leads out of it.
fn create_contained_directory(root: &Path, relative: &str) -> Option<PathBuf> {
    let mut current = root.to_path_buf();
    for segment in relative.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return None;
        }
        current = current.join(segment);
        if let Err(error) = std::fs::create_dir(&current)
            && error.kind() != std::io::ErrorKind::AlreadyExists
        {
            return None;
        }
        let resolved = real_path(&current)?;
        if !resolved.starts_with(root) || !resolved.is_dir() {
            return None;
        }
        current = resolved;
    }
    Some(current)
}

/// The icon files of one steam_settings folder that aren't there yet
/// (folders made on the way, each file once).
fn resolve_icon_files(root: &Path, steam_settings: &Path, icons: &[Icon]) -> Vec<PendingIcon> {
    let Some(parent) = resolve_contained_directory(root, steam_settings) else {
        log::error!(target: LOG,
            "Refusing to write achievement icons: {} is outside {}",
            steam_settings.display(),
            root.display()
        );
        return Vec::new();
    };
    // by folder, in first-seen order
    let mut by_directory: Vec<(String, Vec<(String, &str)>)> = Vec::new();
    for icon in icons {
        let Some(relative) =
            sanitize_relative_icon_path(Some(&Value::String(icon.relative_path.clone())))
        else {
            log::error!(target: LOG,
                "Skipping the achievement icon at {}: the path is absolute or escapes its directory",
                icon.relative_path
            );
            continue;
        };
        let (directory, file) = posix_split(&relative);
        let (directory, file) = (directory.to_string(), file.to_string());
        match by_directory.iter_mut().find(|(d, _)| *d == directory) {
            Some((_, files)) => files.push((file, &icon.url)),
            None => by_directory.push((directory, vec![(file, &icon.url)])),
        }
    }
    let mut pending = Vec::new();
    for (directory, files) in by_directory {
        let Some(folder) = create_contained_directory(&parent, &directory) else {
            log::error!(target: LOG,
                "Refusing to write achievement icons: {directory} is outside {}",
                parent.display()
            );
            continue;
        };
        let mut present: HashSet<String> =
            dir_names(&folder).unwrap_or_default().into_iter().collect();
        for (file, url) in files {
            if !present.insert(file.clone()) {
                continue;
            }
            pending.push(PendingIcon {
                file: folder.join(&file),
                url: url.to_string(),
            });
        }
    }
    pending
}

/// Downloads the missing icons of every target, 8 at a time; `fetch` gets
/// one URL (a failure is logged and counted as done), `on_progress(done,
/// total)` every 10 icons and at the end. Stops taking icons once `aborted`,
/// and drops what an aborted request brought.
pub fn download_icons(
    export: &Export,
    fetch: &(dyn Fn(&str) -> Result<Vec<u8>, String> + Sync),
    aborted: &(dyn Fn() -> bool + Sync),
    on_progress: &(dyn Fn(usize, usize) + Sync),
) {
    let mut pending = Vec::new();
    for target in &export.targets {
        if aborted() {
            return;
        }
        pending.extend(resolve_icon_files(
            &export.containment_root,
            &target.steam_settings_directory,
            &target.icons,
        ));
    }
    if pending.is_empty() {
        return;
    }
    let cursor = AtomicUsize::new(0);
    let downloaded = Mutex::new(0usize);
    let total = pending.len();
    let worker = || {
        loop {
            if aborted() {
                return;
            }
            let index = cursor.fetch_add(1, Ordering::SeqCst);
            let Some(icon) = pending.get(index) else {
                return;
            };
            let result = fetch(&icon.url).and_then(|bytes| {
                if aborted() {
                    return Err("aborted".into());
                }
                std::fs::write(&icon.file, bytes).map_err(|e| e.to_string())
            });
            if let Err(error) = result {
                if aborted() {
                    return;
                }
                log::warn!(target: LOG, "Failed to download achievement icon {}: {error}", icon.url);
            }
            let mut done = downloaded.lock().unwrap_or_else(|e| e.into_inner());
            *done += 1;
            if *done % PROGRESS_REPORT_INTERVAL == 0 || *done == total {
                on_progress(*done, total);
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..ICON_CONCURRENCY.min(total) {
            scope.spawn(worker);
        }
    });
}
