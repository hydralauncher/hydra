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

use super::file_explorer::{Access, FileExplorerOptions};
use crate::app::{tr, tr_with};
use crate::big_picture::components::toast;
use hydra_bp_data::toast::ToastOptions;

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

/// [`open`] over a dialog of the TV's size.
pub fn open_large(
    access: Access,
    shop: &str,
    object_id: &str,
    on_saved: Option<Rc<dyn Fn(&mut App)>>,
    cx: &mut App,
) {
    open_sized(access, shop, object_id, on_saved, true, cx);
}

/// Opens the picker for a game: resolves the initial path on a worker,
/// then opens the explorer. `on_saved` runs after a saved pick.
pub fn open(
    access: Access,
    shop: &str,
    object_id: &str,
    on_saved: Option<Rc<dyn Fn(&mut App)>>,
    cx: &mut App,
) {
    open_sized(access, shop, object_id, on_saved, false, cx);
}

fn open_sized(
    access: Access,
    shop: &str,
    object_id: &str,
    on_saved: Option<Rc<dyn Fn(&mut App)>>,
    large: bool,
    cx: &mut App,
) {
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
                select_directory: false,
                select_file_and_directory: false,
                on_select: Rc::new(move |path, cx| {
                    select(access, &shop, &object_id, path, on_saved.clone(), cx)
                }),
            };
            root.update(cx, |root, cx| {
                if large {
                    access(root).open_large(options, cx);
                } else {
                    access(root).open(options, cx);
                }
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

/// Closes the explorer, refuses a path in use, else saves it.
fn select(
    access: Access,
    shop: &str,
    object_id: &str,
    path: String,
    on_saved: Option<Rc<dyn Fn(&mut App)>>,
    cx: &mut App,
) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            access(root).close();
            cx.notify();
        });
    }
    let key = hydra_db::keys::game(shop, object_id);
    // a path another game already uses
    let in_use = crate::app::db()
        .entries::<Value>(hydra_db::keys::GAMES)
        .unwrap_or_default()
        .into_iter()
        .find(|(other, game)| {
            *other != key
                && game.get("isDeleted").and_then(Value::as_bool) != Some(true)
                && game.get("executablePath").and_then(Value::as_str) == Some(path.as_str())
        });
    if let Some((_, other)) = in_use {
        let title = other
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        toast::show_error(
            tr_with(
                "game_details.executable_path_in_use",
                &[("game", title.as_str().into())],
            ),
            ToastOptions::default(),
            cx,
        );
        return;
    }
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
