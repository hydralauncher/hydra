//! What the UI does with PS4 PKGs.
//!
//! - `has_game_folder`: whether "Apply PS4 update" shows, i.e. a PS4 game
//!   has an extracted folder: a disc's, or a port's (`PortFolders`, which
//!   the PS4 ports register).
//! - `check`: a picked PKG before its job starts.
//! - `apply_update`: an update PKG over every folder it fits.
//! - `extract_game_pkg`: a game PKG extracted next to itself and linked as
//!   the game's disc (`link_extracted_disc`).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use super::info::{Error, Info, Kind, read_info};
use super::install::{self, InstallOptions, assert_update_fits, is_pkg_path, read_folder_param};
use super::job::{self, Failure, Mode, Versions};

/// The PS4 ports' game folders, registered by the ports. Without it a port
/// disc has no folder.
pub trait PortFolders: Send + Sync {
    /// The extracted game folder a port of `object_id` uses.
    fn game_folder(&self, object_id: &str, slug: &str) -> Option<PathBuf>;
    /// Every installed port's game folder for `object_id`, in or out of
    /// the library.
    fn list_game_folders(&self, object_id: &str) -> Vec<PathBuf>;
}

static PORT_FOLDERS: OnceLock<Box<dyn PortFolders>> = OnceLock::new();

/// The PS4 ports register their folders once.
pub fn set_port_folders(folders: Box<dyn PortFolders>) {
    let _ = PORT_FOLDERS.set(folders);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accept {
    Update,
    Dlc,
    Any,
}

pub fn addon_directory(db: &Db) -> PathBuf {
    let config = crate::config::get_emulator_config(db, "ps4");
    crate::shadps4::addon_install_dir(config.executable())
}

fn emulator_game_folders(db: &Db, shop: &str, object_id: &str) -> Vec<PathBuf> {
    let Some(game) = ps4_game(db, shop, object_id) else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    discs_of(&game)
        .into_iter()
        .filter(|d| str_of(d, "recompilationSlug").is_none())
        .filter_map(|d| str_of(&d, "path").map(to_game_folder))
        .filter(|folder| is_game_folder(folder) && seen.insert(path_key(folder)))
        .collect()
}

fn dlc_problem(db: &Db, shop: &str, object_id: &str, info: &Info) -> Option<Failure> {
    let folders = emulator_game_folders(db, shop, object_id);
    if folders.is_empty() {
        return Some(Failure::NoGameFolder);
    }
    let fits = folders.iter().any(|folder| {
        install::same_title_id(
            read_folder_param(folder, "TITLE_ID").as_deref(),
            &info.title_id,
        )
    });
    if !fits {
        return Some(Failure::OtherGame);
    }
    install::is_addon_installed(&addon_directory(db), info).then_some(Failure::DlcInstalled)
}

/// A PKG that passed the check.
#[derive(Clone, Debug)]
pub struct Checked {
    pub mode: Mode,
    pub version: Option<String>,
    pub current_version: Option<String>,
}

fn str_of<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    map.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// A disc that is an `eboot.bin` stands for its folder.
fn to_game_folder(path: &str) -> PathBuf {
    let path = Path::new(path);
    if path
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("eboot.bin"))
    {
        path.parent().unwrap_or(path).to_path_buf()
    } else {
        path.to_path_buf()
    }
}

/// An `eboot.bin` and an `sce_sys/param.sfo`.
fn is_game_folder(directory: &Path) -> bool {
    directory.join("eboot.bin").exists() && directory.join("sce_sys").join("param.sfo").exists()
}

/// The absolute path, lowercased: the same folder however it is spelled.
fn path_key(path: &Path) -> String {
    std::path::absolute(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_lowercase()
}

fn same_path(a: &str, b: &Path) -> bool {
    path_key(Path::new(a)) == path_key(b)
}

/// The game's record, when it is a PS4 game.
fn ps4_game(db: &Db, shop: &str, object_id: &str) -> Option<Map<String, Value>> {
    let game = db.get_in::<Map<String, Value>>(keys::GAMES, &keys::game(shop, object_id))?;
    (crate::known::platform_to_system(str_of(&game, "platform")) == Some("ps4")).then_some(game)
}

fn discs_of(game: &Map<String, Value>) -> Vec<Map<String, Value>> {
    game.get("discs")
        .and_then(Value::as_array)
        .map(|discs| {
            discs
                .iter()
                .filter_map(|d| d.as_object().cloned())
                .collect()
        })
        .unwrap_or_default()
}

/// The extracted folders linked to a PS4 game, shadPS4 discs and ports,
/// each once.
fn game_folders(db: &Db, shop: &str, object_id: &str) -> Vec<PathBuf> {
    let ports = PORT_FOLDERS.get();
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(game) = ps4_game(db, shop, object_id) {
        for disc in discs_of(&game) {
            if let Some(slug) = str_of(&disc, "recompilationSlug") {
                candidates.extend(ports.and_then(|p| p.game_folder(object_id, slug)));
            } else if let Some(path) = str_of(&disc, "path") {
                candidates.push(to_game_folder(path));
            }
        }
    }
    // A port's game is found through the port too, in or out of the library.
    if shop == "launchbox"
        && let Some(ports) = ports
    {
        candidates.extend(ports.list_game_folders(object_id));
    }
    let mut seen = std::collections::HashSet::new();
    candidates
        .into_iter()
        .filter(|folder| is_game_folder(folder) && seen.insert(path_key(folder)))
        .collect()
}

pub fn has_game_folder(db: &Db, shop: &str, object_id: &str) -> bool {
    !game_folders(db, shop, object_id).is_empty()
}

pub fn has_emulator_game_folder(db: &Db, shop: &str, object_id: &str) -> bool {
    !emulator_game_folders(db, shop, object_id).is_empty()
}

/// The folders the update fits, else the first reason.
fn update_targets(
    db: &Db,
    shop: &str,
    object_id: &str,
    info: &Info,
) -> Result<Vec<PathBuf>, Failure> {
    let folders = game_folders(db, shop, object_id);
    if folders.is_empty() {
        return Err(Failure::NoGameFolder);
    }
    let mut first_problem = None;
    let targets: Vec<PathBuf> = folders
        .into_iter()
        .filter(|folder| match assert_update_fits(info, folder) {
            Ok(()) => true,
            Err(error) => {
                first_problem.get_or_insert(job::failure_of(&error));
                false
            }
        })
        .collect();
    if targets.is_empty() {
        return Err(first_problem.unwrap_or(Failure::Failed));
    }
    Ok(targets)
}

/// A PKG that exists and is not a delta update.
fn usable_pkg(pkg: &Path) -> Option<Info> {
    if !is_pkg_path(pkg) || !pkg.exists() {
        return None;
    }
    read_info(pkg).ok().filter(|info| !info.is_delta_patch)
}

/// A running game's files are in use, so updates wait until it closes.
pub fn is_game_running(shop: &str, object_id: &str) -> bool {
    if crate::session::is_running(&keys::game(shop, object_id)) {
        return true;
    }
    shop == "launchbox" && crate::recompilation::find_running(object_id).is_some()
}

pub fn check(
    db: &Db,
    shop: &str,
    object_id: &str,
    pkg: &Path,
    accept: Accept,
) -> Result<Checked, Failure> {
    let wrong_kind = match accept {
        Accept::Update => Failure::NotUpdate,
        Accept::Dlc => Failure::NotDlc,
        Accept::Any => Failure::Unsupported,
    };
    let info = usable_pkg(pkg).ok_or(wrong_kind)?;
    match info.kind {
        Kind::Addon if accept != Accept::Update => {
            if is_game_running(shop, object_id) {
                return Err(Failure::GameRunning);
            }
            if let Some(problem) = dlc_problem(db, shop, object_id, &info) {
                return Err(problem);
            }
            Ok(Checked {
                mode: Mode::Dlc,
                version: None,
                current_version: None,
            })
        }
        Kind::Patch if accept != Accept::Dlc => {
            if is_game_running(shop, object_id) {
                return Err(Failure::GameRunning);
            }
            let targets = update_targets(db, shop, object_id, &info)?;
            Ok(Checked {
                mode: Mode::Update,
                version: job::format_version(info.app_version.as_deref()),
                current_version: job::format_version(
                    read_folder_param(&targets[0], "APP_VER").as_deref(),
                ),
            })
        }
        Kind::Game if accept == Accept::Any => {
            if ps4_game(db, shop, object_id).is_none() {
                return Err(Failure::Failed);
            }
            Ok(Checked {
                mode: Mode::Extract,
                version: job::format_version(info.app_version.as_deref()),
                current_version: None,
            })
        }
        _ => Err(wrong_kind),
    }
}

/// The update PKG over every folder it fits, as a job.
pub fn apply_update(
    db: &Db,
    shop: &str,
    object_id: &str,
    pkg: &Path,
) -> Result<Option<String>, Failure> {
    let info = usable_pkg(pkg)
        .filter(|info| info.kind == Kind::Patch)
        .ok_or(Failure::NotUpdate)?;
    if is_game_running(shop, object_id) {
        return Err(Failure::GameRunning);
    }
    let targets = update_targets(db, shop, object_id, &info)?;
    let versions = Versions {
        version: job::format_version(info.app_version.as_deref()),
        current_version: job::format_version(read_folder_param(&targets[0], "APP_VER").as_deref()),
    };
    let version = versions.version.clone();
    job::run(
        db,
        shop,
        object_id,
        Mode::Update,
        versions,
        |cancel, on_progress| {
            on_progress(0.0);
            let count = targets.len() as f64;
            for (index, target) in targets.iter().enumerate() {
                install::install(InstallOptions {
                    pkg_path: pkg,
                    game_directory: Some(target),
                    on_progress: &|fraction| on_progress((index as f64 + fraction) / count),
                    cancel,
                    delete_pkg: false,
                    addon_directory: None,
                })?;
            }
            on_progress(1.0);
            Ok(version)
        },
    )
}

pub fn apply_dlc(
    db: &Db,
    shop: &str,
    object_id: &str,
    pkg: &Path,
) -> Result<Option<String>, Failure> {
    let info = usable_pkg(pkg)
        .filter(|info| info.kind == Kind::Addon)
        .ok_or(Failure::NotDlc)?;
    if is_game_running(shop, object_id) {
        return Err(Failure::GameRunning);
    }
    if let Some(problem) = dlc_problem(db, shop, object_id, &info) {
        return Err(problem);
    }
    let addons = addon_directory(db);
    job::run(
        db,
        shop,
        object_id,
        Mode::Dlc,
        Versions::default(),
        |cancel, on_progress| {
            on_progress(0.0);
            install::install(InstallOptions {
                pkg_path: pkg,
                game_directory: None,
                on_progress,
                cancel,
                delete_pkg: false,
                addon_directory: Some(&addons),
            })?;
            on_progress(1.0);
            Ok(None)
        },
    )
}

const UPDATE_OVERLAY_SUFFIXES: [&str; 2] = ["-UPDATE", "-patch"];
const MAX_VERSIONED_DISCS: usize = 64;

fn folder_version(disc: &str) -> Option<String> {
    let folder = to_game_folder(disc);
    if is_pkg_path(&folder) {
        return None;
    }
    let text = folder.to_string_lossy().into_owned();
    UPDATE_OVERLAY_SUFFIXES
        .iter()
        .map(|suffix| PathBuf::from(format!("{text}{suffix}")))
        .chain(std::iter::once(folder.clone()))
        .find_map(|candidate| {
            job::format_version(read_folder_param(&candidate, "APP_VER").as_deref())
        })
        .map(|version| {
            let trimmed = version.trim_start_matches('0');
            if trimmed.starts_with(|c: char| c.is_ascii_digit()) {
                trimmed.to_string()
            } else {
                format!("0{trimmed}")
            }
        })
}

pub fn folder_versions(discs: &[String]) -> std::collections::HashMap<String, Option<String>> {
    discs
        .iter()
        .take(MAX_VERSIONED_DISCS)
        .filter(|d| Path::new(d).is_absolute())
        .map(|d| (d.clone(), folder_version(d)))
        .collect()
}

/// The links between discs and an extracted folder are one at a time.
static LINK: Mutex<()> = Mutex::new(());

/// The PKG disc becomes the extracted folder (keeping its label), or the
/// folder is added as a disc; the folder is selected when the PKG was, or
/// nothing usable was.
pub fn link_extracted_disc(
    db: &Db,
    shop: &str,
    object_id: &str,
    pkg: &Path,
    folder: &Path,
    title_id: &str,
) {
    let _link = LINK.lock().unwrap_or_else(|e| e.into_inner());
    let key = keys::game(shop, object_id);
    let folder_text = folder.to_string_lossy().into_owned();
    let result = hydra_core::library_actions::update_game_record(db, &key, |game| {
        let mut discs = discs_of(game);
        let pkg_index = discs.iter().position(|d| {
            str_of(d, "path").is_some_and(|p| path_key(Path::new(p)) == path_key(pkg))
        });
        let has_folder = discs
            .iter()
            .any(|d| str_of(d, "path").is_some_and(|p| same_path(p, folder)));
        let mut folder_disc = Map::new();
        folder_disc.insert("path".into(), json!(folder_text));
        folder_disc.insert("label".into(), json!(crate::discs::next_disc_label(&discs)));
        folder_disc.insert(
            "fileName".into(),
            json!(
                folder
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ),
        );
        folder_disc.insert("sku".into(), json!(crate::sku::normalize(title_id)));
        if let Some(region) = crate::sku::disc_region(folder, "ps4") {
            folder_disc.insert("region".into(), json!(region));
            if let Some(existing) = discs
                .iter_mut()
                .find(|d| str_of(d, "path").is_some_and(|p| same_path(p, folder)))
                && existing.get("region").is_none_or(Value::is_null)
            {
                if existing.get("sku").is_none_or(Value::is_null) {
                    existing.insert("sku".into(), json!(crate::sku::normalize(title_id)));
                }
                existing.insert("region".into(), json!(region));
            }
        }
        match (pkg_index, has_folder) {
            (Some(index), true) => {
                discs.remove(index);
            }
            (Some(index), false) => {
                let label = discs[index].get("label").cloned().unwrap_or(Value::Null);
                folder_disc.insert("label".into(), label);
                discs[index] = folder_disc;
            }
            (None, false) => discs.push(folder_disc),
            (None, true) => {}
        }
        let selected = str_of(game, "selectedDiscPath").map(str::to_string);
        let select_folder = selected.as_deref().is_none_or(|s| {
            path_key(Path::new(s)) == path_key(pkg)
                || !discs.iter().any(|d| str_of(d, "path") == Some(s))
        });
        game.insert(
            "discs".into(),
            Value::Array(discs.into_iter().map(Value::Object).collect()),
        );
        game.insert(
            "selectedDiscPath".into(),
            json!(if select_folder {
                folder_text.clone()
            } else {
                selected.unwrap_or_default()
            }),
        );
    });
    if let Err(error) = result {
        log::error!("Could not link the extracted PS4 game {folder_text}: {error}");
    }
}

/// The PKG disc the game would play (the selected one, else the first).
pub fn selected_pkg_disc(db: &Db, shop: &str, object_id: &str) -> Option<PathBuf> {
    let game = ps4_game(db, shop, object_id)?;
    let selected = str_of(&game, "selectedDiscPath")
        .map(str::to_string)
        .or_else(|| {
            discs_of(&game)
                .first()
                .and_then(|d| str_of(d, "path").map(str::to_string))
        })?;
    let selected = PathBuf::from(selected);
    is_pkg_path(&selected).then_some(selected)
}

/// A game PKG extracted next to itself and linked as the game's disc;
/// without a path, the PKG disc the game would play. `on_extracted` runs
/// after the link, before the job's last event (the extraction complete
/// notification).
pub fn extract_game_pkg(
    db: &Db,
    shop: &str,
    object_id: &str,
    pkg: Option<&Path>,
    on_extracted: impl FnOnce(),
) -> Result<Option<String>, Failure> {
    let source = match pkg {
        Some(pkg) => pkg.to_path_buf(),
        None => selected_pkg_disc(db, shop, object_id).ok_or(Failure::Unsupported)?,
    };
    job::run(
        db,
        shop,
        object_id,
        Mode::Extract,
        Versions::default(),
        |cancel, on_progress| {
            let info = usable_pkg(&source)
                .filter(|info| info.kind == Kind::Game)
                .ok_or_else(|| Error::unsupported("Not a game PKG"))?;
            let folder = source
                .parent()
                .unwrap_or(Path::new(""))
                .join(&info.title_id);
            let already_extracted = is_game_folder(&folder)
                && install::same_title_id(
                    read_folder_param(&folder, "TITLE_ID").as_deref(),
                    &info.title_id,
                );
            if !already_extracted {
                on_progress(0.0);
                install::install(InstallOptions {
                    pkg_path: &source,
                    game_directory: None,
                    on_progress,
                    cancel,
                    delete_pkg: false,
                    addon_directory: None,
                })?;
            }
            on_progress(1.0);
            link_extracted_disc(db, shop, object_id, &source, &folder, &info.title_id);
            if ps4_game(db, shop, object_id).is_some() {
                on_extracted();
            }
            Ok(job::format_version(info.app_version.as_deref()))
        },
    )
}
