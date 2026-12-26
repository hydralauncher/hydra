//! The executable picker: the file explorer modal opened on the game's
//! download folder (`services::installer::executable_picker_path`), else
//! the downloads path, with the executables' filters. A pick refuses a path
//! another game uses (an error toast), else saves it
//! (`services::installer::update_executable_path`, then the library reloads
//! and `on_saved` runs). The explorer shows once the initial path is
//! resolved.
//!
//! The opener owns a [`FileExplorerModal`] (its [`Access`]) and draws it as
//! usual; [`open`] fills it.

use std::rc::Rc;

use gpui::App;
use serde_json::Value;

use super::file_explorer::{Access, FileExplorerModal, FileExplorerOptions};
use crate::app::{tr, tr_with};

/// The file filters for this platform's game executables (plus All files
/// on Linux).
pub fn executable_filters() -> Vec<hydra_core::file_explorer::FileFilter> {
    use hydra_core::file_explorer::FileFilter;
    let label = tr("game_details.game_executable").to_string();
    if cfg!(windows) {
        vec![FileFilter {
            name: label,
            extensions: ["exe", "lnk", "bat", "cmd"].map(String::from).to_vec(),
        }]
    } else if cfg!(target_os = "linux") {
        vec![
            FileFilter {
                name: label,
                extensions: [
                    "exe", "lnk", "bat", "cmd", "appimage", "sh", "x86_64", "x86", "run",
                ]
                .map(String::from)
                .to_vec(),
            },
            FileFilter {
                name: tr("game_details.all_files").to_string(),
                extensions: vec!["*".into()],
            },
        ]
    } else {
        vec![FileFilter {
            name: label,
            extensions: vec!["app".into()],
        }]
    }
}

/// Runs after a saved pick.
type OnSaved = Rc<dyn Fn(&mut App)>;

/// Opens the picker for a game: resolves the initial path on a worker,
/// then opens the explorer. `on_saved` runs after a saved pick.
pub fn open(access: Access, shop: &str, object_id: &str, on_saved: Option<OnSaved>, cx: &mut App) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let (worker_shop, worker_id) = (shop.clone(), object_id.clone());
    crate::ui_thread::spawn_local(
        cx,
        move || initial_path(&worker_shop, &worker_id),
        move |path, cx| {
            let Some(root) = crate::big_picture::root() else {
                return;
            };
            let options = FileExplorerOptions {
                title: tr("downloads.select_executable"),
                initial_path: Some(path),
                filters: executable_filters(),
                show_filtered: "Show programs only",
                no_files: "No programs in this folder",
                on_select: Rc::new(move |path, cx| {
                    select(access, &shop, &object_id, path, on_saved.clone(), cx)
                }),
                ..Default::default()
            };
            root.update(cx, |root, cx| {
                access(root).open(options);
                cx.notify();
            });
        },
    );
}

/// The game's download folder (unless an installer ran), else the
/// `downloadsPath` preference, else the default downloads folder.
fn initial_path(shop: &str, object_id: &str) -> String {
    if let Some(path) =
        crate::services::installer::executable_picker_path(&crate::app::db(), shop, object_id)
    {
        return path.to_string_lossy().into_owned();
    }
    crate::services::prefs::get()
        .get("downloadsPath")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .unwrap_or_else(crate::services::prefs::default_downloads_path)
}

/// Why `path` can't be this game's executable: another game uses it.
pub fn path_in_use(shop: &str, object_id: &str, path: &str) -> Option<gpui::SharedString> {
    let key = hydra_db::keys::game(shop, object_id);
    let (_, other) = crate::app::db()
        .entries::<Value>(hydra_db::keys::GAMES)
        .unwrap_or_default()
        .into_iter()
        .find(|(other, game)| {
            *other != key
                && game.get("isDeleted").and_then(Value::as_bool) != Some(true)
                && game.get("executablePath").and_then(Value::as_str) == Some(path)
        })?;
    let title = other
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Some(tr_with(
        "game_details.executable_path_in_use",
        &[("game", title.into())],
    ))
}

fn with_explorer(access: Access, cx: &mut App, f: impl FnOnce(&mut FileExplorerModal)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(access(root));
            cx.notify();
        });
    }
}

/// Refuses a path in use, else closes the explorer and saves it.
fn select(
    access: Access,
    shop: &str,
    object_id: &str,
    path: String,
    on_saved: Option<OnSaved>,
    cx: &mut App,
) {
    if let Some(why) = path_in_use(shop, object_id, &path) {
        with_explorer(access, cx, |explorer| explorer.refuse(&path, why));
        return;
    }
    with_explorer(access, cx, FileExplorerModal::close);
    crate::services::installer::update_executable_path(
        shop,
        object_id,
        Some(path),
        cx,
        move |cx| {
            crate::big_picture::library::reload(cx);
            if let Some(f) = on_saved {
                f(cx);
            }
        },
    );
}
