//! The PKGs of a finished PS4 download, extracted before the download
//! counts as extracted.
//!
//! The download's file (a PKG) or the PKGs in its folder (three levels
//! deep): games first, then updates by version, then add-ons (into
//! shadPS4's add-on folder); delta updates and unreadable PKGs are kept as
//! they are. Each game goes next to its PKG,
//! each update over the game it came with (or one extracted next to it on
//! an earlier run). An update that doesn't fit is kept and skipped; one
//! that can't run (no keys, cancelled) stops the extraction. The installed
//! PKGs go when the download deletes its archives and doesn't seed; when
//! they stay, hydra-downloads asks about them (not while seeding). When the
//! download was the PKG itself, it now points at the extracted folder; when the PKGs
//! stay, the folders are linked as the game's discs here (the disc scan
//! can't use a PKG).
//!
//! hydra-downloads runs this through `hydra_downloads::ps4_pkg` (the app
//! registers it); cancelling or removing the download stops it (`cancel`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use hydra_db::{Db, keys};
use serde_json::{Map, Value};

use super::info::{ErrorCode, Kind, read_info};
use super::install::{self, Cancel, InstallOptions, is_pkg_path};

const PS4_PKG_SEARCH_DEPTH: usize = 3;

/// What the step did.
#[derive(Debug)]
pub enum Outcome {
    /// Not a PS4 download, or no PKG to extract: the extraction goes on.
    Nothing,
    /// The PKGs are extracted; `folder_name` is the download's new folder
    /// name when the download was the PKG itself.
    Extracted {
        folder_name: Option<String>,
        kept_pkgs: Vec<PathBuf>,
    },
    Cancelled,
    /// The extraction failed; `keys_unavailable` is the
    /// `pkg-keys-unavailable` reason.
    Failed {
        error: String,
        target: PathBuf,
        keys_unavailable: bool,
    },
}

/// The extractions in progress by game id, so cancelling or removing the
/// download stops the workers instead of writing the game in the
/// background.
static EXTRACTIONS: Mutex<Option<HashMap<String, Cancel>>> = Mutex::new(None);
static STAGES: Mutex<Option<HashMap<String, &str>>> = Mutex::new(None);

pub fn stage(game_id: &str) -> Option<&'static str> {
    STAGES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|m| m.get(game_id).copied())
}

fn set_stage(game_id: &str, stage: Option<&'static str>) {
    let mut stages = STAGES.lock().unwrap_or_else(PoisonError::into_inner);
    let stages = stages.get_or_insert_with(HashMap::new);
    match stage {
        Some(stage) => stages.insert(game_id.to_string(), stage),
        None => stages.remove(game_id),
    };
}

fn stage_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Game => "install",
        Kind::Patch => "update",
        _ => "dlc",
    }
}

pub fn cancel(game_id: &str) {
    if let Some(cancel) = EXTRACTIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|m| m.get(game_id))
    {
        cancel.cancel();
    }
}

/// Whether a finished download is extracting PKGs into the game with this
/// object id. Its files are being written, so the game must not start (the
/// launch guards ask `job::is_running_for`, which includes this).
pub fn is_extracting_for(object_id: &str) -> bool {
    EXTRACTIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|map| {
            map.keys().any(|game_id| {
                game_id
                    .split_once(':')
                    .is_some_and(|(_, id)| id == object_id)
            })
        })
}

/// A classics (LaunchBox) game on PlayStation 4.
pub fn is_ps4_game(db: &Db, game_id: &str) -> bool {
    db.get_in::<Map<String, Value>>(keys::GAMES, game_id)
        .is_some_and(|game| {
            game.get("shop").and_then(Value::as_str) == Some("launchbox")
                && crate::known::platform_to_system(game.get("platform").and_then(Value::as_str))
                    == Some("ps4")
        })
}

/// The downloaded file is a PKG of a PS4 game.
pub fn is_ps4_pkg_download(db: &Db, game_id: &str, file: &Path) -> bool {
    is_pkg_path(file) && is_ps4_game(db, game_id)
}

/// A folder an earlier run extracted the game to, next to its PKG.
fn find_extracted_game(directory: &Path, title_id: &str, depth: usize) -> Option<PathBuf> {
    let candidate = directory.join(title_id);
    if candidate.join("eboot.bin").exists() && candidate.join("sce_sys").join("param.sfo").exists()
    {
        return Some(candidate);
    }
    if depth >= PS4_PKG_SEARCH_DEPTH || !directory.is_dir() {
        return None;
    }
    let entries = std::fs::read_dir(directory).ok()?;
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .find_map(|entry| find_extracted_game(&entry.path(), title_id, depth + 1))
}

fn find_pkgs(directory: &Path, depth: usize, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_file() && is_pkg_path(&path) {
            found.push(path);
        } else if kind.is_dir() && depth < PS4_PKG_SEARCH_DEPTH {
            find_pkgs(&path, depth + 1, found)?;
        }
    }
    Ok(())
}

struct Pkg {
    path: PathBuf,
    title_id: String,
    kind: Kind,
    app_version: String,
    size: u64,
}

/// The game and update PKGs, games first, then by version.
fn collect_pkgs(source: &Path) -> std::io::Result<Vec<Pkg>> {
    let paths = if std::fs::metadata(source)?.is_file() {
        if is_pkg_path(source) {
            vec![source.to_path_buf()]
        } else {
            Vec::new()
        }
    } else {
        let mut found = Vec::new();
        find_pkgs(source, 0, &mut found)?;
        found
    };
    let mut pkgs = Vec::new();
    for path in paths {
        let info = read_info(&path).ok();
        let Some(info) = info.filter(|i| {
            !i.is_delta_patch && matches!(i.kind, Kind::Game | Kind::Patch | Kind::Addon)
        }) else {
            log::info!(
                "[GameFilesManager] Keeping PS4 PKG as is: {} {}",
                path.display(),
                info_summary(&path)
            );
            continue;
        };
        pkgs.push(Pkg {
            size: std::fs::metadata(&path)?.len(),
            title_id: info.title_id,
            kind: info.kind,
            app_version: info.app_version.unwrap_or_default(),
            path,
        });
    }
    let order = |kind: Kind| match kind {
        Kind::Game => 0,
        Kind::Patch => 1,
        _ => 2,
    };
    pkgs.sort_by(|a, b| {
        order(a.kind)
            .cmp(&order(b.kind))
            .then_with(|| a.app_version.cmp(&b.app_version))
    });
    Ok(pkgs)
}

/// The kind and delta flag the log line shows for a kept PKG.
fn info_summary(path: &Path) -> String {
    match read_info(path) {
        Ok(info) => format!(
            "{{\"kind\":\"{}\",\"isDeltaPatch\":{}}}",
            info.kind.as_str(),
            info.is_delta_patch
        ),
        Err(_) => "null".into(),
    }
}

/// `to` relative to `from`, for a folder under the download path.
fn relative(from: &Path, to: &Path) -> String {
    to.strip_prefix(from)
        .map(|rest| rest.to_string_lossy().into_owned())
        .unwrap_or_else(|_| to.to_string_lossy().into_owned())
}

/// Extracts the PKGs of the download of `game_id` at
/// `<download_path>/<folder_name>`. `progress(value, force)` reports the
/// extraction's progress; `delete_pkg` is whether the download's archives
/// go (it doesn't keep them and doesn't seed).
pub fn extract_download(
    db: &Db,
    game_id: &str,
    download_path: &Path,
    folder_name: &str,
    delete_pkg: bool,
    progress: &(dyn Fn(f64, bool) + Sync),
) -> Outcome {
    if folder_name.is_empty() || !is_ps4_game(db, game_id) {
        return Outcome::Nothing;
    }
    let source = download_path.join(folder_name);
    if !source.exists() {
        return Outcome::Nothing;
    }
    let token = Cancel::new();
    EXTRACTIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(game_id.to_string(), token.clone());
    let mut current_pkg = source.clone();
    let outcome = (|| -> Result<Outcome, super::Error> {
        let pkgs = collect_pkgs(&source)?;
        if pkgs.is_empty() {
            return Ok(Outcome::Nothing);
        }
        let total_size = pkgs.iter().map(|p| p.size).sum::<u64>().max(1) as f64;
        let mut game_directories: Vec<(String, PathBuf)> = Vec::new();
        let search_root = if source.is_dir() {
            source.clone()
        } else {
            source.parent().unwrap_or(Path::new("")).to_path_buf()
        };
        let addon_directory = pkgs
            .iter()
            .any(|p| p.kind == Kind::Addon)
            .then(|| super::actions::addon_directory(db));
        let mut done_size = 0u64;
        let mut installed_pkgs: Vec<PathBuf> = Vec::new();
        progress(0.0, true);
        for pkg in &pkgs {
            current_pkg = pkg.path.clone();
            set_stage(game_id, Some(stage_of(pkg.kind)));
            // A running game has its files in use: an update or add-on waits
            // (its PKG is kept, so "Apply PS4 update/DLC" can install it
            // later), as the manual install refuses to start while it runs.
            let game_running = game_id
                .split_once(':')
                .is_some_and(|(shop, object_id)| super::actions::is_game_running(shop, object_id));
            if matches!(pkg.kind, Kind::Patch | Kind::Addon) && game_running {
                log::warn!(
                    "[GameFilesManager] Kept PS4 PKG {} while the game runs",
                    pkg.path.display()
                );
                done_size += pkg.size;
                progress(done_size as f64 / total_size, true);
                continue;
            }
            let game_directory = game_directories
                .iter()
                .find(|(title, _)| *title == pkg.title_id)
                .map(|(_, dir)| dir.clone())
                .or_else(|| find_extracted_game(&search_root, &pkg.title_id, 0));
            let base = done_size as f64;
            let size = pkg.size as f64;
            let result = install::install(InstallOptions {
                pkg_path: &pkg.path,
                game_directory: game_directory.as_deref(),
                on_progress: &|fraction| progress((base + fraction * size) / total_size, false),
                cancel: &token,
                delete_pkg,
                addon_directory: addon_directory.as_deref(),
            });
            if result.is_ok() {
                installed_pkgs.push(pkg.path.clone());
            }
            match result {
                Ok(installed) if pkg.kind == Kind::Game => {
                    game_directories.push((pkg.title_id.clone(), installed.game_directory));
                }
                Ok(_) => {}
                Err(error) if pkg.kind == Kind::Game => return Err(error),
                // An update that does not fit (wrong game, not newer) is
                // kept, and the game it came with still finishes extracting.
                Err(error)
                    if matches!(
                        error.code,
                        ErrorCode::KeysUnavailable | ErrorCode::Cancelled
                    ) =>
                {
                    return Err(error);
                }
                Err(error) => log::warn!(
                    "[GameFilesManager] Skipped PS4 {} PKG {}: {error}",
                    pkg.kind.as_str(),
                    pkg.path.display()
                ),
            }
            done_size += pkg.size;
            progress(done_size as f64 / total_size, true);
        }
        let kept_pkgs: Vec<PathBuf> = installed_pkgs
            .into_iter()
            .filter(|path| path.exists())
            .collect();
        let source_was_pkg = !source.exists();
        let extracted_game = game_directories.first().map(|(_, dir)| dir.clone());
        if source_was_pkg && let Some(game) = extracted_game {
            return Ok(Outcome::Extracted {
                folder_name: Some(relative(download_path, &game)),
                kept_pkgs,
            });
        }
        if !delete_pkg {
            // The download still points at the kept PKG, which the disc scan
            // cannot use, so the extracted folders are linked as discs here.
            if let Some((shop, object_id)) = game_id.split_once(':') {
                for (title_id, folder) in &game_directories {
                    if let Some(pkg) = pkgs.iter().find(|p| p.title_id == *title_id) {
                        super::actions::link_extracted_disc(
                            db, shop, object_id, &pkg.path, folder, title_id,
                        );
                    }
                }
            }
        }
        Ok(Outcome::Extracted {
            folder_name: None,
            kept_pkgs,
        })
    })();
    set_stage(game_id, None);
    {
        let mut guard = EXTRACTIONS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(map) = guard.as_mut()
            && map.get(game_id).is_some_and(|c| c.same_as(&token))
        {
            map.remove(game_id);
        }
    }
    match outcome {
        Ok(outcome) => outcome,
        Err(error) if error.code == ErrorCode::Cancelled => Outcome::Cancelled,
        Err(error) => Outcome::Failed {
            keys_unavailable: error.code == ErrorCode::KeysUnavailable,
            error: error.to_string(),
            target: current_pkg,
        },
    }
}
