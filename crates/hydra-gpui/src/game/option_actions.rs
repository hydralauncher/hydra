//! The game options modal's remaining actions: desktop and Start Menu
//! shortcuts, tracking executables, the save folder lookup (the cloud save
//! v2 scanner, `hydra_cloud_save::save_folder`), reset achievements and
//! Steam's uninstall as the "Remove files" target.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*, px,
};
use hydra_core::{library_actions, steam_apps};
use hydra_db::keys;
use serde_json::{Map, Value, json};

use super::GamePage;
use crate::app::{self, tr, tr_with};
use crate::components::modal::{self, Confirm};
use crate::components::{ButtonTheme, button, toast};
use crate::services::game_shortcuts::{self, Location};
use crate::services::steam_shortcuts;
use crate::theme::{self, hex};
use crate::ui_thread;

const RETRO_ACHIEVEMENTS_SETTINGS_URL: &str =
    "https://retroachievements.org/settings#resettable-game-select";

#[derive(Default)]
struct State {
    shop: String,
    object_id: String,
    /// Bumped every time the modal opens, so late lookups are dropped.
    generation: u64,
    save_folder: Option<String>,
    save_folder_loading: bool,
    /// The Steam member's app id and title when Steam's uninstall is the
    /// remove-files target.
    steam_target: Option<(String, String)>,
    resetting: bool,
    /// Whether the open game has a Steam shortcut.
    steam_shortcut_exists: bool,
    /// A Steam shortcut create or delete is in flight.
    steam_shortcut_busy: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn record(shop: &str, object_id: &str) -> Map<String, Value> {
    app::db()
        .get_in(keys::GAMES, &keys::game(shop, object_id))
        .unwrap_or_default()
}

fn text(game: &Map<String, Value>, key: &str) -> String {
    game.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn tracking_paths(game: &Map<String, Value>) -> Vec<String> {
    game.get("trackingExecutablePaths")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// The modal opened: the lookups that run while it is open.
pub(crate) fn opened(shop: &str, object_id: &str) {
    let generation = with(|s| {
        s.shop = shop.to_string();
        s.object_id = object_id.to_string();
        s.generation += 1;
        s.save_folder = None;
        s.save_folder_loading = false;
        s.steam_target = None;
        s.steam_shortcut_exists = false;
        s.generation
    });
    if shop != "custom" {
        refresh_steam_shortcut(shop, object_id, generation);
    }
    // the game's save folder (Windows, not custom games)
    if cfg!(windows) && shop != "custom" {
        with(|s| s.save_folder_loading = true);
        let game = hydra_cloud_save::model::GameId::new(shop, object_id);
        ui_thread::spawn(
            "save-folder",
            move || {
                let ctx = hydra_cloud_save::ctx::try_ctx()?;
                hydra_cloud_save::save_folder::first_save_folder(&ctx, &game)
            },
            move |folder: Option<String>, cx| {
                if with(|s| s.generation) != generation {
                    return;
                }
                with(|s| {
                    s.save_folder = folder;
                    s.save_folder_loading = false;
                });
                cx.refresh_windows();
            },
        );
    }
    probe_steam_target(shop, object_id, generation);
}

/// Steam as the "Remove files" target: no Hydra download on any member, and
/// the Steam member's executable inside its Steam install.
fn probe_steam_target(shop: &str, object_id: &str, generation: u64) {
    let Some(group) = app::find_library_game(shop, object_id) else {
        return;
    };
    if group.members.iter().any(|m| m.download().is_some()) {
        return;
    }
    // the group's Steam member: an active Steam import
    let Some(steam) = group
        .members
        .iter()
        .find(|m| m.shop() == "steam" && m.flag("hasActiveSteamImport"))
    else {
        return;
    };
    let (app_id, title) = (steam.object_id().to_string(), steam.title().to_string());
    let Some(executable) = steam.executable_path().map(PathBuf::from) else {
        return;
    };
    if !steam_apps::is_valid_app_id(&app_id) {
        return;
    }
    ui_thread::spawn(
        "steam-target",
        {
            let app_id = app_id.clone();
            move || {
                steam_location()
                    .map(|steam| steam_apps::library_folders(&steam))
                    .is_some_and(|libraries| {
                        steam_apps::is_steam_app_executable(&app_id, &executable, &libraries)
                    })
            }
        },
        move |found: bool, cx| {
            if with(|s| s.generation) != generation || !found {
                return;
            }
            with(|s| s.steam_target = Some((app_id, title)));
            cx.refresh_windows();
        },
    );
}

/// Steam's install folder.
fn steam_location() -> Option<PathBuf> {
    hydra_core::steam_apps::steam_location()
}

/// Steam is the remove-files target (the button is enabled for it).
pub(crate) fn has_steam_target() -> bool {
    with(|s| s.steam_target.is_some())
}

/// "Remove files" with Steam as the target: the Steam uninstall confirmation.
pub(crate) fn steam_target_remove_files(cx: &mut App) -> bool {
    let Some((_, title)) = with(|s| s.steam_target.clone()) else {
        return false;
    };
    let mut confirm = Confirm::new(
        tr("game_details.steam_uninstall_title"),
        tr_with(
            "game_details.steam_uninstall_description",
            &[("game", title.into())],
        ),
        tr("game_details.steam_uninstall_confirm"),
        tr("game_details.cancel"),
        true,
        |_, cx| steam_uninstall(cx),
    );
    confirm.delete_layout = true;
    modal::confirm(confirm, cx);
    true
}

/// steam://uninstall/<appid> after re-checking the target.
fn steam_uninstall(cx: &mut App) {
    let Some((app_id, _)) = with(|s| s.steam_target.take()) else {
        toast::error(tr("game_details.remove_files_target_changed"), cx);
        return;
    };
    request_steam_uninstall(&app_id, cx);
}

/// Asks Steam to uninstall the app (steam://uninstall/<appid>), then the
/// success toast.
pub(crate) fn request_steam_uninstall(app_id: &str, cx: &mut App) {
    let app_id = app_id.to_string();
    let url = format!("steam://uninstall/{app_id}");
    ui_thread::spawn(
        "steam-uninstall",
        move || crate::services::checkout::open_external_checked(&url),
        move |opened: Result<(), String>, cx| {
            if let Err(error) = opened {
                // the URL didn't open (no steam:// handler)
                log::error!("[steam] uninstall of {app_id} didn't open: {error}");
                toast::error(tr("game_details.steam_uninstall_failed"), cx);
                return;
            }
            // the library refreshes once Steam finishes
            crate::services::steam_install_watch::watch_app_install(&app_id);
            toast::show(
                toast::Kind::Success,
                tr("game_details.steam_uninstall_requested"),
                Some(tr("game_details.steam_uninstall_requested_description")),
                toast::DEFAULT_MS,
                cx,
            );
            cx.refresh_windows();
        },
    );
}

/// Whether the open game has a Steam shortcut (errors read as "none").
fn refresh_steam_shortcut(shop: &str, object_id: &str, generation: u64) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let handles = steam_shortcuts::Handles::take();
    ui_thread::spawn(
        "steam-shortcut-check",
        move || steam_shortcuts::check_blocking(handles.as_ref(), &shop, &object_id),
        move |exists: bool, cx| {
            if with(|s| s.generation) != generation {
                return;
            }
            with(|s| s.steam_shortcut_exists = exists);
            cx.refresh_windows();
        },
    );
}

/// The create Steam shortcut dialog: the VR flag, then the shortcut is
/// created while the dialog stays busy.
fn open_create_steam_shortcut(shop: String, object_id: String, cx: &mut App) {
    let mut confirm = Confirm::new(
        tr("game_details.create_steam_shortcut"),
        SharedString::default(),
        tr("game_details.create_steam_shortcut_modal_create_button"),
        tr("game_details.create_steam_shortcut_modal_cancel_button"),
        false,
        |_, _| {},
    )
    .keep_open();
    confirm.delete_layout = true;
    confirm.checkbox = Some(tr("game_details.create_steam_shortcut_modal_vr_flag"));
    confirm.on_confirm = Box::new(move |open_vr, _, _| {
        with(|s| s.steam_shortcut_busy = true);
        let generation = with(|s| s.generation);
        let handles = steam_shortcuts::Handles::take();
        ui_thread::spawn(
            "create-steam-shortcut",
            {
                let (shop, object_id) = (shop.clone(), object_id.clone());
                move || {
                    steam_shortcuts::create_blocking(handles.as_ref(), &shop, &object_id, open_vr)
                }
            },
            move |result, cx| {
                match result {
                    Ok(()) => toast::show(
                        toast::Kind::Success,
                        tr("game_details.create_shortcut_success"),
                        Some(tr("game_details.you_might_need_to_restart_steam")),
                        toast::DEFAULT_MS,
                        cx,
                    ),
                    Err(error) => {
                        log::error!("Failed to create Steam shortcut: {error}");
                        toast::error(tr("game_details.create_shortcut_error"), cx);
                    }
                }
                with(|s| s.steam_shortcut_busy = false);
                modal::finish_confirm(cx);
                refresh_steam_shortcut(&shop, &object_id, generation);
                crate::shell::reload_library(cx);
                cx.refresh_windows();
            },
        );
    });
    modal::confirm(confirm, cx);
}

/// Deletes the game's Steam shortcut.
fn delete_steam_shortcut(shop: String, object_id: String, cx: &mut App) {
    if with(|s| std::mem::replace(&mut s.steam_shortcut_busy, true)) {
        return;
    }
    cx.refresh_windows();
    let generation = with(|s| s.generation);
    let handles = steam_shortcuts::Handles::take();
    ui_thread::spawn(
        "delete-steam-shortcut",
        {
            let (shop, object_id) = (shop.clone(), object_id.clone());
            move || steam_shortcuts::delete_blocking(handles.as_ref(), &shop, &object_id)
        },
        move |result, cx| {
            match result {
                Ok(_) => toast::show(
                    toast::Kind::Success,
                    tr("game_details.delete_shortcut_success"),
                    Some(tr("game_details.you_might_need_to_restart_steam")),
                    toast::DEFAULT_MS,
                    cx,
                ),
                Err(error) => {
                    log::error!("Failed to delete Steam shortcut: {error}");
                    toast::error(tr("game_details.delete_shortcut_error"), cx);
                }
            }
            with(|s| s.steam_shortcut_busy = false);
            refresh_steam_shortcut(&shop, &object_id, generation);
            crate::shell::reload_library(cx);
            cx.refresh_windows();
        },
    );
}

/// Saves the tracking executables on the game record.
fn save_tracking(shop: &str, object_id: &str, paths: Vec<String>, cx: &mut App) {
    let _ = library_actions::update_game_record(&app::db(), &keys::game(shop, object_id), |game| {
        game.insert(
            "trackingExecutablePathsUpdatedAt".into(),
            if paths.is_empty() {
                Value::Null
            } else {
                json!(library_actions::now_iso())
            },
        );
        game.insert("trackingExecutablePaths".into(), json!(paths));
    });
    crate::shell::reload_library(cx);
    cx.refresh_windows();
}

/// Adds a tracking executable: at most two, no duplicates.
fn add_tracking_executable(shop: String, object_id: String) {
    let game = record(&shop, &object_id);
    if tracking_paths(&game).len() >= 2 {
        return;
    }
    let label = tr("game_details.game_executable").to_string();
    let all = tr("game_details.all_files").to_string();
    let executable = text(&game, "executablePath");
    ui_thread::spawn(
        "pick-tracking-executable",
        move || {
            if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                return Some(PathBuf::from(path));
            }
            let mut dialog = crate::services::file_dialog::FileDialog::new();
            dialog = if cfg!(windows) {
                dialog.add_filter(&label, &["exe", "lnk", "bat", "cmd"])
            } else if cfg!(target_os = "linux") {
                dialog
                    .add_filter(
                        &label,
                        &[
                            "exe", "lnk", "bat", "cmd", "AppImage", "sh", "x86_64", "x86", "run",
                        ],
                    )
                    .add_filter(&all, &["*"])
            } else {
                dialog.add_filter(&label, &["app", "exe"])
            };
            if let Some(dir) = Path::new(&executable).parent().filter(|d| d.is_dir()) {
                dialog = dialog.set_directory(dir);
            }
            dialog
                .pick_file()
                .map(|p| PathBuf::from(parse_executable_path(&p)))
        },
        move |picked: Option<PathBuf>, cx| {
            let Some(picked) = picked else { return };
            let path = picked.to_string_lossy().to_string();
            let mut current = tracking_paths(&record(&shop, &object_id));
            if current.len() >= 2 || current.contains(&path) {
                return;
            }
            current.push(path);
            save_tracking(&shop, &object_id, current, cx);
        },
    );
}

/// Resets a game's achievements, blocking (a worker): the pending souvenirs
/// cancelled, the local achievement files in the shared folders (and
/// RPCS3's, shadPS4's and the PS4 ports' trophy files) removed and
/// forgotten, the reported count dropped, then
/// `DELETE /profile/games/achievements/{remoteId}` and the local souvenir
/// assets. Both windows' Reset button. A PS3 game RPCS3 runs is refused
/// first (`reset_achievements_game_running`: it would write its trophy file
/// back). A test run refuses it before anything is removed
/// (`test_mode::block`).
pub(crate) fn reset_game_achievements(
    db: &hydra_db::Db,
    api: &hydra_core::api::HydraApi,
    shop: &str,
    object_id: &str,
) -> Result<(), String> {
    let key = keys::game(shop, object_id);
    if hydra_emulators::session::system(&key).as_deref() == Some("ps3") {
        return Err(RESET_GAME_RUNNING.into());
    }
    if hydra_core::test_mode::block("reset achievements") {
        return Err("test mode: blocked reset achievements".into());
    }
    let Some(game) = db.get_in::<Map<String, Value>>(keys::GAMES, &key) else {
        return Ok(());
    };
    // the game's pending souvenirs are cancelled
    if let Some(worker) = hydra_core::souvenir_worker::get() {
        worker.cancel_for_game(&key);
    }
    // the game's achievement files, without Steam's cache: the shared
    // folders' files (Windows', or the game's Wine prefix's), the nested
    // Goldberg / GSE folders and the game directory's; each removed
    // (forced, recursive), then forgotten by the watcher
    let files = crate::services::achievements::reset_files(shop, object_id).unwrap_or_default();
    for file in &files {
        log::info!(target: "achievements", "deleting {}", file.path.display());
        let removed = if file.path.is_dir() {
            std::fs::remove_dir_all(&file.path)
        } else {
            std::fs::remove_file(&file.path)
        };
        // force: a file already gone is fine; any other failure stops the
        // reset there
        if let Err(error) = removed
            && error.kind() != std::io::ErrorKind::NotFound
        {
            log::error!(target: "achievements", "{error}");
            return Err(error.to_string());
        }
    }
    // a PS4 game's shadPS4 trophy files; a file that can't be removed fails
    // the reset (logged to the achievements log) before anything remote is
    // deleted
    hydra_emulators::shadps4_trophies::remove_trophy_files(db, &game).map_err(|e| {
        log::error!(target: "achievements", "{e}");
        e.to_string()
    })?;
    // a PS3 game's RPCS3 trophy files
    hydra_emulators::rpcs3_trophies::remove_files(db, Some(api), &Value::Object(game.clone()))
        .map_err(|e| {
            log::error!(target: "achievements", "{e}");
            e.to_string()
        })?;
    let paths: Vec<std::path::PathBuf> = files.into_iter().map(|f| f.path).collect();
    // and its PS4 ports' trophies (a running port's are left alone and
    // cleaned once it closes)
    hydra_emulators::recompilation_trophy_reset::reset(
        &hydra_emulators::recompilation_trophy_watcher::Context {
            db: crate::app::db(),
            downloads: crate::pages::recompilation::downloads_path(),
        },
        &game,
    );
    crate::services::achievements::forget_files(&key, &paths);
    if game.contains_key("reportedUnlockedAchievementCount")
        || game.contains_key("unlockedAchievementCount")
    {
        let _ = library_actions::update_game_record(db, &key, |g| {
            g.remove("reportedUnlockedAchievementCount");
            if g.contains_key("unlockedAchievementCount") {
                g.insert("unlockedAchievementCount".into(), serde_json::json!(0));
            }
        });
    }
    let remote_id = text(&game, "remoteId");
    crate::services::achievements::reset_game(shop, object_id, || {
        api.delete(
            &format!("/profile/games/achievements/{remote_id}"),
            hydra_core::api::Options {
                needs_auth: true,
                timeout: Some(hydra_core::achievement_watcher::SYNC_REQUEST_TIMEOUT),
            },
        )
        .map(|_| ())
    })
    .map_err(|e| e.to_string())?;
    // the game's local souvenir assets
    if let Some(worker) = hydra_core::souvenir_worker::get() {
        worker.delete_local_assets_for_game(&key);
    }
    Ok(())
}

/// The reset's error while RPCS3 runs the game.
const RESET_GAME_RUNNING: &str = "reset_achievements_game_running";

/// A `.lnk` stands for its target on Windows.
pub(crate) fn parse_executable_path(path: &Path) -> String {
    let text = path.to_string_lossy().to_string();
    #[cfg(windows)]
    if text.to_lowercase().ends_with(".lnk")
        && let Some(target) = read_shortcut_target(path)
    {
        return target;
    }
    text
}

/// A shortcut's target, read through WScript.Shell.
#[cfg(windows)]
fn read_shortcut_target(path: &Path) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let output = hydra_core::process::command("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(New-Object -ComObject WScript.Shell).CreateShortcut($env:HYDRA_LNK).TargetPath",
        ])
        .env("HYDRA_LNK", path)
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    let target = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!target.is_empty()).then_some(target)
}

/// Opens the save folder in the file manager, only when it exists.
fn open_save_folder() {
    if hydra_core::test_mode::block("open the save folder") {
        return;
    }
    let Some(folder) = with(|s| s.save_folder.clone()) else {
        return;
    };
    if !Path::new(&folder).exists() {
        return;
    }
    let path = hydra_launch::shell_path(&folder);
    #[cfg(windows)]
    let _ = hydra_core::process::command("explorer").arg(&path).spawn();
    #[cfg(target_os = "macos")]
    let _ = hydra_core::process::command("open").arg(&path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = hydra_core::process::command("xdg-open").arg(&path).spawn();
}

/// A text field that can't be edited (the tracking paths).
fn read_only_field(value: String) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .h(px(40.))
        .px(px(8.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::DARK_BACKGROUND))
        .flex()
        .items_center()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(px(theme::BUTTON_SIZE))
        .text_color(hex(0xdadbe1))
        .child(value)
        .into_any_element()
}

impl GamePage {
    /// General's shortcuts: desktop, Steam, Start Menu (the row wraps).
    pub(crate) fn option_shortcuts(
        &self,
        shop: &str,
        object_id: &str,
        game: &Map<String, Value>,
        header: impl Fn(SharedString, Option<SharedString>) -> gpui::Div,
        window: &mut Window,
    ) -> Option<AnyElement> {
        // a shortcut needs something to launch: the executable or a disc
        let has_target = !text(game, "executablePath").is_empty()
            || (shop == "launchbox"
                && game
                    .get("discs")
                    .and_then(Value::as_array)
                    .is_some_and(|d| d.iter().any(|disc| disc.get("path").is_some())));
        let (steam_exists, steam_busy) = with(|s| (s.steam_shortcut_exists, s.steam_shortcut_busy));
        if !has_target && !steam_exists {
            return None;
        }
        let show_steam = shop != "custom" && (steam_exists || has_target);
        let (s1, o1) = (shop.to_string(), object_id.to_string());
        let (s2, o2) = (shop.to_string(), object_id.to_string());
        let (s3, o3) = (shop.to_string(), object_id.to_string());
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(header(
                    tr("game_details.shortcuts_section_title"),
                    Some(tr("game_details.shortcuts_section_description")),
                ))
                // Desktop / Steam / Start Menu in one line, long labels cut with "…"
                .child(
                    div()
                        .flex()
                        .flex_nowrap()
                        .gap(px(8.))
                        .when(has_target, |d| {
                            let label = tr("game_details.create_shortcut");
                            d.child(super::options::row_button(
                                button("options-shortcut-desktop", ButtonTheme::Outline)
                                    .label_truncated(label.clone())
                                    .on_click(move |_, _, cx| {
                                        game_shortcuts::create_with_toast(
                                            &s1,
                                            &o1,
                                            Location::Desktop,
                                            cx,
                                        )
                                    }),
                                label,
                                None,
                                window,
                            ))
                        })
                        .when(show_steam, |d| {
                            let label = tr(if steam_exists {
                                "game_details.delete_steam_shortcut"
                            } else {
                                "game_details.steam_shortcut_short"
                            });
                            d.child(super::options::row_button(
                                button(
                                    "options-shortcut-steam",
                                    if steam_exists {
                                        ButtonTheme::Danger
                                    } else {
                                        ButtonTheme::Outline
                                    },
                                )
                                .glyph("steam-logo", 16.)
                                .label_truncated(label.clone())
                                .disabled(steam_busy)
                                .on_click(move |_, _, cx| {
                                    if steam_exists {
                                        delete_steam_shortcut(s2.clone(), o2.clone(), cx);
                                    } else {
                                        open_create_steam_shortcut(s2.clone(), o2.clone(), cx);
                                    }
                                }),
                                label,
                                Some(16.),
                                window,
                            ))
                        })
                        .when(has_target && cfg!(windows), |d| {
                            let label = tr("game_details.create_start_menu_shortcut");
                            d.child(super::options::row_button(
                                button("options-shortcut-start-menu", ButtonTheme::Outline)
                                    .label_truncated(label.clone())
                                    .on_click(move |_, _, cx| {
                                        game_shortcuts::create_with_toast(
                                            &s3,
                                            &o3,
                                            Location::StartMenu,
                                            cx,
                                        )
                                    }),
                                label,
                                None,
                                window,
                            ))
                        }),
                )
                .into_any_element(),
        )
    }

    /// Locations' save folder button (Windows, not custom games).
    pub(crate) fn option_save_folder(&self, shop: &str) -> Option<AnyElement> {
        if !cfg!(windows) || shop == "custom" {
            return None;
        }
        let (loading, found) = with(|s| (s.save_folder_loading, s.save_folder.is_some()));
        Some(
            button("options-save-folder", ButtonTheme::Outline)
                .glyph("hard-drive-14", 14.)
                .label(tr(if loading {
                    "game_details.searching_save_folder"
                } else if found {
                    "game_details.open_save_folder"
                } else {
                    "game_details.no_save_folder_found"
                }))
                .disabled(loading || !found)
                .on_click(|_, _, _| open_save_folder())
                .into_any_element(),
        )
    }

    /// The tracking executables: the .bat warning, the paths with Clear, and
    /// Add (at most two).
    pub(crate) fn option_tracking(
        &self,
        shop: &str,
        object_id: &str,
        game: &Map<String, Value>,
    ) -> Option<AnyElement> {
        let lower = text(game, "executablePath").to_lowercase();
        let supports =
            lower.ends_with(".exe") || lower.ends_with(".bat") || lower.ends_with(".cmd");
        if !supports {
            return None;
        }
        let bat = lower.ends_with(".bat") || lower.ends_with(".cmd");
        let paths = tracking_paths(game);
        let count = paths.len();
        let (shop, object_id) = (shop.to_string(), object_id.to_string());
        Some(
            div()
                .pt(px(8.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .when(bat, |d| {
                    d.child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::WARNING))
                            .child(tr("game_details.bat_tracking_warning")),
                    )
                })
                .children(paths.into_iter().enumerate().map(|(index, path)| {
                    let (shop, object_id) = (shop.clone(), object_id.clone());
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(read_only_field(path))
                        .child(
                            button(
                                SharedString::from(format!("options-tracking-clear-{index}")),
                                ButtonTheme::Outline,
                            )
                            .label(tr("game_details.clear"))
                            .on_click(move |_, _, cx| {
                                let next: Vec<String> = tracking_paths(&record(&shop, &object_id))
                                    .into_iter()
                                    .enumerate()
                                    .filter(|(i, _)| *i != index)
                                    .map(|(_, p)| p)
                                    .collect();
                                save_tracking(&shop, &object_id, next, cx);
                            }),
                        )
                }))
                .when(count < 2, |d| {
                    d.child(
                        div().pt(px(4.)).flex().child(
                            button("options-tracking-add", ButtonTheme::Outline)
                                .glyph("file", 16.)
                                .label(tr("game_details.add_tracking_executable"))
                                .on_click(move |_, _, _| {
                                    add_tracking_executable(shop.clone(), object_id.clone())
                                }),
                        ),
                    )
                })
                .into_any_element(),
        )
    }

    /// Signed in, with an unlocked achievement, and no reset or delete
    /// running.
    pub(crate) fn can_reset_achievements(&self, deleting: bool) -> bool {
        app::api().is_logged_in()
            && self
                .achievements
                .as_ref()
                .is_some_and(|list| list.iter().any(|a| a.unlocked))
            && !with(|s| s.resetting)
            && !deleting
    }

    /// The danger zone's "Reset achievements": its confirmation.
    pub(crate) fn open_reset_achievements(&mut self, cx: &mut Context<Self>) {
        let (shop, object_id) = self.achievement_target.clone();
        let game = record(&shop, &object_id);
        let title = {
            let title = text(&game, "title");
            if title.is_empty() {
                self.title.to_string()
            } else {
                title
            }
        };
        let description = tr_with(
            if shop == "steam" {
                "game_details.reset_achievements_hydra_souvenirs_description"
            } else {
                "game_details.reset_achievements_souvenirs_description"
            },
            &[("game", title.into())],
        );
        // classics use RetroAchievements, but PS3 and PS4 classics have
        // emulator trophies
        let launchbox = shop == "launchbox"
            && !matches!(
                hydra_emulators::known::platform_to_system(
                    game.get("platform").and_then(Value::as_str)
                ),
                Some("ps3" | "ps4")
            );
        let target = (shop.clone(), object_id.clone());
        let weak = cx.entity().downgrade();
        let mut confirm = Confirm::new(
            tr("game_details.reset_achievements_title"),
            description,
            tr("game_details.reset_achievements"),
            tr("game_details.cancel"),
            true,
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.reset_achievements(target.clone(), cx));
            },
        );
        confirm.delete_layout = true;
        if launchbox {
            // Classics: reset on RetroAchievements first, then confirm it here.
            confirm.note = Some(tr("game_details.reset_achievements_retroachievements_note"));
            confirm.link = Some((
                tr("game_details.reset_achievements_retroachievements_link"),
                RETRO_ACHIEVEMENTS_SETTINGS_URL,
            ));
            confirm.checkbox = Some(tr(
                "game_details.reset_achievements_retroachievements_confirm",
            ));
            confirm.require_checkbox = true;
        } else if shop == "steam" {
            confirm.note = Some(tr("game_details.reset_achievements_steam_note"));
        }
        modal::confirm(confirm, cx);
    }

    /// Resets the achievements: the local achievement files in the shared
    /// folders, then the account's unlocks.
    fn reset_achievements(&mut self, target: (String, String), cx: &mut Context<Self>) {
        let (shop, object_id) = target;
        let (db, api) = (app::db(), app::api());
        if !api.is_logged_in() {
            return;
        }
        with(|s| s.resetting = true);
        cx.notify();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "reset-achievements",
            move || reset_game_achievements(&db, &api, &shop, &object_id),
            move |result, cx| {
                with(|s| s.resetting = false);
                match result {
                    Ok(()) => {
                        toast::success(tr("game_details.reset_achievements_success"), cx);
                        let _ = weak.update(cx, |page, cx| {
                            page.refetch_achievements();
                            cx.notify();
                        });
                    }
                    Err(error) => {
                        log::error!("Failed to reset achievements: {error}");
                        toast::error(
                            tr(if error.contains(RESET_GAME_RUNNING) {
                                "game_details.reset_achievements_game_running"
                            } else {
                                "game_details.reset_achievements_error"
                            }),
                            cx,
                        );
                    }
                }
                cx.refresh_windows();
            },
        );
    }

    /// The page's achievements again (after a reset).
    pub(super) fn refetch_achievements(&self) {
        super::data::fetch_achievements(
            self.api.clone(),
            app::db(),
            self.achievement_target.0.clone(),
            self.achievement_target.1.clone(),
            self.tx.clone(),
        );
    }
}
