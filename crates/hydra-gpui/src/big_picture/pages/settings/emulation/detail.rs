//! One system's emulation detail (back, hero, the BIOS note, the
//! executable, ROM folders, the memory cards' header, the library stats).
//! Its text has the normal line height. Blocks, and a row's items, sit 16px
//! apart; in a section header the buttons' text is 13px, 20px high,
//! #8e919b.
//!
//! Wired: Back (B, the breadcrumb), Re-detect (detection with the drive
//! roots, then its outcome toast), the executable picker (the system
//! dialog, then the preview and the save), Add folder (the system folder
//! dialog, the duplicate check, registered and scanned), the folder rows'
//! subfolder toggle and remove (with its confirmation), Rescan, Remove
//! emulator (with its confirmation); the main window's emulator services
//! do the work (`pages::settings::emulator_detail`). The memory cards
//! (`memory_cards.rs`) and the cloud saves (`cloud_saves.rs`) have their
//! own files.

use gpui::{
    AnyElement, App, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement, Rgba,
    SharedString, Styled, StyledImage, Window, div, img, linear_color_stop, linear_gradient,
    prelude::*, px,
};
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_emulators::config::{EmulatorConfig, RetroArchConfig};
use hydra_emulators::retroarch;

use super::{EmulationState, View, binary_label, octicon, system_label, with_state};
use crate::app::{tr, tr_with};
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::{copy_size, fx, outline};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::pages::library::art;
use crate::big_picture::theme;

pub const REGION_ID: &str = "emulation-detail-region";
const EXECUTABLE_REGION_ID: &str = "emulation-detail-executable-region";
const ROM_FOLDERS_REGION_ID: &str = "emulation-detail-rom-folders-region";
const LIBRARY_REGION_ID: &str = "emulation-detail-library-region";
pub const BACK_BUTTON_ID: &str = "emulation-detail-back-button";
const REMOVE_EMULATOR_ID: &str = "emulation-detail-remove-emulator";
pub const EXECUTABLE_BUTTON_ID: &str = "emulation-detail-executable-button";
const REDETECT_BUTTON_ID: &str = "emulation-detail-redetect-button";
/// The save location's Browse button focus id.
const SAVE_LOCATION_BROWSE_ID: &str = "emulation-detail-save-location-browse";
const ADD_FOLDER_ID: &str = "emulation-detail-add-folder";
const RESCAN_ID: &str = "emulation-detail-rescan";
const MEMORY_CARDS_PICK_ID: &str = super::memory_cards::PICK_ID;
const MEMORY_CARDS_DETECT_ID: &str = super::memory_cards::DETECT_ID;
const CORES_REGION_ID: &str = "emulation-detail-cores-region";
const INSTALL_ALL_CORES_ID: &str = "emulation-detail-install-all-cores";
const CORES_FOLDER_CHANGE_ID: &str = "emulation-detail-cores-folder-change";
const CORES_FOLDER_RESET_ID: &str = "emulation-detail-cores-folder-reset";
/// RetroArch's detail shares this view.
const RETROARCH: &str = "retroarch";

fn folder_toggle_id(id: &str) -> String {
    format!("emulation-rom-folder-toggle-{id}")
}

fn folder_remove_id(id: &str) -> String {
    format!("emulation-rom-folder-remove-{id}")
}

pub(super) fn item(id: &str) -> FocusOverrideTarget {
    FocusOverrideTarget::item(id)
}

fn overrides(
    left: FocusOverrideTarget,
    right: FocusOverrideTarget,
    up: Option<FocusOverrideTarget>,
    down: Option<FocusOverrideTarget>,
) -> FocusOverrides {
    let mut o = FocusOverrides::new()
        .with(FocusDirection::Left, left)
        .with(FocusDirection::Right, right);
    if let Some(up) = up {
        o = o.with(FocusDirection::Up, up);
    }
    if let Some(down) = down {
        o = o.with(FocusDirection::Down, down);
    }
    o
}

pub(super) fn muted() -> Rgba {
    theme::rgba8(0x8e, 0x91, 0x9b, 1.)
}

pub(super) fn soft() -> Rgba {
    theme::rgba8(0xc0, 0xc1, 0xc7, 1.)
}

pub(super) fn bright() -> Rgba {
    theme::rgba8(0xfa, 0xfa, 0xfa, 1.)
}

/// Text at `size` with the normal line height
/// (larger on the settings page: labels from 14px, captions below).
pub(super) fn line(size: f32) -> gpui::Div {
    let size = if size < 14. {
        copy_size::note(size)
    } else {
        copy_size::label(size)
    };
    div()
        .text_size(px(size))
        .line_height(theme::normal_line_height(size))
}

/// A byte count with its unit.
pub(super) fn format_bytes(bytes: f64) -> String {
    if bytes <= 0. {
        return "0 B".into();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let index = ((bytes.ln() / 1024f64.ln()).floor() as usize).min(units.len() - 1);
    let value = bytes / 1024f64.powi(index as i32);
    let digits = if value >= 100. || index == 0 { 0 } else { 1 };
    format!("{value:.digits$} {}", units[index])
}

/// A picker's answer in a test run, where no system dialog may open (it
/// would show on the user's screen): only `HYDRA_DEV_PICK_FILE` /
/// `HYDRA_DEV_PICK_FOLDER` answer, and only with a path inside a
/// `hydra-bp-fixtures` folder (an executable there must be empty, as
/// anything handed to Hydra may get run). `None` outside a test run: the real
/// picker opens.
pub(super) fn test_pick(variable: &str) -> Option<Option<std::path::PathBuf>> {
    if !hydra_core::test_mode::account_writes_blocked() {
        return None;
    }
    let picked = std::env::var_os(variable)
        .map(std::path::PathBuf::from)
        .filter(|path| {
            let in_fixtures = path
                .components()
                .any(|c| c.as_os_str().eq_ignore_ascii_case("hydra-bp-fixtures"));
            let executable = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
            let empty = std::fs::metadata(path)
                .map(|m| m.len() == 0)
                .unwrap_or(true);
            in_fixtures && (!executable || empty)
        });
    if picked.is_none() {
        log::info!("test mode: blocked a system picker ({variable} unset or outside the fixtures)");
    }
    Some(picked)
}

/// The executable dialog, guarded in test runs ([`test_pick`]).
fn pick_executable(current: Option<&str>) -> Option<std::path::PathBuf> {
    test_pick("HYDRA_DEV_PICK_FILE")
        .unwrap_or_else(|| crate::pages::settings::emulator_detail::pick_executable(current))
}

/// The folder dialog, guarded in test runs ([`test_pick`]).
fn pick_folder(current: Option<&str>) -> Option<std::path::PathBuf> {
    test_pick("HYDRA_DEV_PICK_FOLDER")
        .unwrap_or_else(|| crate::pages::settings::emulator_detail::pick_folder(current))
}

/// Back: the grid again, focusing this system's card.
pub fn back(cx: &mut App) {
    with_state(cx, |state| {
        if let View::Detail(system) = &state.view {
            state.return_system = Some(system.clone());
        }
        super::memory_cards::unmount(state);
        super::cloud_saves::unmount(state);
        state.view = View::Grid;
        state.focus_due = true;
    });
}

/// RetroArch's config as the shared detail sections read it (hero, the
/// executable, ROM folders, the library stats).
fn retroarch_config(config: &RetroArchConfig) -> EmulatorConfig {
    EmulatorConfig {
        binary: "retroarch".to_string(),
        executable_path: config.executable_path.clone(),
        detected_version: config.detected_version.clone(),
        detected_at: config.detected_at,
        rom_folders: config.rom_folders.clone(),
        last_scan_at: config.last_scan_at,
        total_files: config.total_files,
        total_size_bytes: config.total_size_bytes,
        ..EmulatorConfig::empty("retroarch")
    }
}

/// The detail's config: the system's, or RetroArch's.
fn config_of(state: &EmulationState, system: &str) -> Option<EmulatorConfig> {
    if system == RETROARCH {
        return state.retroarch.as_ref().map(retroarch_config);
    }
    state.configs.as_ref().and_then(|c| c.get(system)).cloned()
}

/// The system's config as the section holds it, and whether it is busy.
fn current(system: &str, cx: &App) -> (Option<EmulatorConfig>, bool) {
    let Some(root) = crate::big_picture::root() else {
        return (None, true);
    };
    let state = &root.read(cx).pages.settings.emulation;
    (config_of(state, system), state.busy)
}

/// Stores RetroArch's new config; not busy any more.
fn store_retroarch(next: Option<RetroArchConfig>, cx: &mut App) {
    with_state(cx, |state| {
        state.busy = false;
        if let Some(next) = next {
            state.retroarch = Some(next);
        }
    });
}

fn user_data() -> std::path::PathBuf {
    hydra_db::paths::native_user_data().unwrap_or_default()
}

/// Stores the system's new config; not busy any more.
fn store(system: &str, next: Option<EmulatorConfig>, cx: &mut App) {
    with_state(cx, |state| {
        state.busy = false;
        if let (Some(next), Some(configs)) = (next, state.configs.as_mut()) {
            configs.insert(system.to_string(), next);
        }
    });
}

/// The settings toasts: the settings picture.
pub(super) fn settings_toast() -> hydra_bp_data::toast::ToastOptions<Handler> {
    let mut options: hydra_bp_data::toast::ToastOptions<Handler> = Default::default();
    options.fallback_visual = Some(hydra_bp_data::toast::FallbackVisual::Settings);
    options
}

fn toast_error(title: &str, cx: &mut App) {
    crate::big_picture::components::toast::show_error(title, settings_toast(), cx);
}

fn toast_success(title: &str, cx: &mut App) {
    crate::big_picture::components::toast::show_success(title, settings_toast(), cx);
}

/// A scan's outcome: the title as a success, or a warning with the PKG
/// note when the scan skipped PS4 PKG files.
fn show_scan_outcome(title: &str, unsupported_packages: usize, cx: &mut App) {
    if unsupported_packages == 0 {
        toast_success(title, cx);
        return;
    }
    let mut options = settings_toast();
    options.message = Some(
        crate::app::tr_count(
            "app.ps4_pkg_not_supported",
            unsupported_packages as f64,
            &[],
        )
        .to_string(),
    );
    crate::big_picture::components::toast::show_warning(title, options, cx);
}

/// A folder add or a rescan answered: the new config (the folders' counts,
/// the totals and the last scan read again), the outcome toast, not busy;
/// a failure's toast otherwise.
fn after_scan(
    system: String,
    title: &'static str,
    failure: &'static str,
) -> crate::services::classics_scan::Settled {
    Box::new(move |result, cx| match result {
        Ok(result) => {
            let unsupported = result.unsupported_packages;
            reload_config(system, move |cx| show_scan_outcome(title, unsupported, cx));
        }
        Err(_) => {
            with_state(cx, |state| state.busy = false);
            toast_error(failure, cx);
        }
    })
}

/// The system's config (or RetroArch's) read again on a worker and stored
/// (not busy any more), then `then`.
fn reload_config(system: String, then: impl FnOnce(&mut App) + Send + 'static) {
    let db = crate::app::db();
    let key = system.clone();
    crate::ui_thread::spawn(
        "bp-settings-emulation-scanned-config",
        move || {
            if key == RETROARCH {
                (None, Some(retroarch::get_config(&db)))
            } else {
                (
                    Some(hydra_emulators::config::get_emulator_config(&db, &key)),
                    None,
                )
            }
        },
        move |(config, retroarch), cx| {
            if system == RETROARCH {
                store_retroarch(retroarch, cx);
            } else {
                store(&system, config, cx);
            }
            then(cx);
        },
    );
}

/// [`crate::services::classics_scan::start_then`] while busy: `settled`
/// clears it. With another scan of this kind already running nothing
/// starts: the config is read back at once (a folder just added shows) and
/// busy clears.
fn scan_while_busy(
    system: &str,
    folders: Vec<(String, bool)>,
    settled: crate::services::classics_scan::Settled,
    cx: &mut App,
) {
    with_state(cx, |state| state.busy = true);
    if !crate::services::classics_scan::start_then(system, folders, false, Some(settled), cx) {
        reload_config(system.to_string(), |_| {});
    }
}

/// Browse: the executable dialog (`.exe` on Windows) from the current
/// path, then the preview and the new path saved while busy.
fn browse_executable(system: String, cx: &mut App) {
    let (config, busy) = current(&system, cx);
    if busy {
        return;
    }
    let path = config.and_then(|c| c.executable_path);
    crate::ui_thread::spawn(
        "bp-settings-emulation-pick-executable",
        move || pick_executable(path.as_deref()),
        move |picked, cx| {
            let Some(picked) = picked else {
                return;
            };
            with_state(cx, |state| state.busy = true);
            let db = crate::app::db();
            if system == RETROARCH {
                // RetroArch: no path for an invalid file
                let path = picked.to_string_lossy().into_owned();
                crate::ui_thread::spawn(
                    "bp-settings-emulation-set-retroarch",
                    move || retroarch::set_executable(&db, Some(&path), &user_data()),
                    move |next, cx| {
                        let ok = next.is_some();
                        store_retroarch(next, cx);
                        if ok {
                            super::check_executables(cx);
                            toast_success("Executable path updated", cx);
                        } else {
                            toast_error("Invalid emulator executable", cx);
                        }
                    },
                );
                return;
            }
            let key = system.clone();
            crate::ui_thread::spawn(
                "bp-settings-emulation-set-executable",
                move || {
                    let path = picked.to_string_lossy().into_owned();
                    let ok = crate::pages::settings::emulator_detail::set_emulator_executable(
                        &db, &key, &path,
                    );
                    ok.then(|| hydra_emulators::config::get_emulator_config(&db, &key))
                },
                move |next, cx| {
                    let ok = next.is_some();
                    store(&system, next, cx);
                    if ok {
                        super::check_executables(cx);
                        toast_success("Executable path updated", cx);
                    } else {
                        toast_error("Invalid emulator executable", cx);
                    }
                },
            );
        },
    );
}

/// Add folder: the system folder dialog, the duplicate check, then the
/// folder registered and scanned.
fn add_folder(system: String, cx: &mut App) {
    let (config, busy) = current(&system, cx);
    if busy {
        return;
    }
    let known: Vec<String> = config
        .map(|c| c.rom_folders.into_iter().map(|f| f.path).collect())
        .unwrap_or_default();
    crate::ui_thread::spawn(
        "bp-settings-emulation-pick-folder",
        || pick_folder(None),
        move |picked, cx| {
            let Some(picked) = picked else {
                return;
            };
            let path = picked.to_string_lossy().into_owned();
            if known.contains(&path) {
                toast_error("Folder already added", cx);
                return;
            }
            with_state(cx, |state| state.busy = true);
            let db = crate::app::db();
            if system == RETROARCH {
                // RetroArch: the folder added, then a rescan: busy until the
                // scan answers, which brings the config
                let folder = path.clone();
                crate::ui_thread::spawn(
                    "bp-settings-emulation-add-retroarch-folder",
                    move || retroarch::add_rom_folder(&db, &folder, true),
                    move |next, cx| {
                        let folders = next
                            .rom_folders
                            .iter()
                            .map(|f| (f.path.clone(), f.scan_subfolders))
                            .collect();
                        scan_while_busy(
                            RETROARCH,
                            folders,
                            after_scan(
                                RETROARCH.to_string(),
                                "ROM folder added",
                                "Failed to add ROM folder",
                            ),
                            cx,
                        );
                    },
                );
                return;
            }
            // the folder registered and scanned; the config (with its
            // counts) once the scan answers
            let key = system.clone();
            let folder = path.clone();
            crate::ui_thread::spawn(
                "bp-settings-emulation-add-folder",
                move || {
                    hydra_emulators::import::ensure_rom_folder_registered(&db, &key, &folder, true);
                },
                move |_, cx| {
                    scan_while_busy(
                        &system,
                        vec![(path, true)],
                        after_scan(
                            system.clone(),
                            "ROM folder added",
                            "Failed to add ROM folder",
                        ),
                        cx,
                    );
                },
            );
        },
    );
}

/// A folder's subfolder toggle: the folder scanned again with the new
/// setting.
fn toggle_subfolders(system: String, folder_id: String, cx: &mut App) {
    let (config, busy) = current(&system, cx);
    if busy {
        return;
    }
    let Some(folder) = config.and_then(|c| c.rom_folders.into_iter().find(|f| f.id == folder_id))
    else {
        return;
    };
    with_state(cx, |state| state.busy = true);
    let db = crate::app::db();
    if system == RETROARCH {
        // RetroArch: the subfolder setting flipped
        crate::ui_thread::spawn(
            "bp-settings-emulation-toggle-retroarch-subfolders",
            move || retroarch::toggle_subfolders(&db, &folder.id, !folder.scan_subfolders),
            move |next, cx| store_retroarch(Some(next), cx),
        );
        return;
    }
    let key = system.clone();
    crate::ui_thread::spawn(
        "bp-settings-emulation-toggle-subfolders",
        move || {
            let value = !folder.scan_subfolders;
            let binary = hydra_emulators::known::known_binary(&key)?;
            let scan = hydra_emulators::scan::scan_rom_folder(
                std::path::Path::new(&folder.path),
                binary,
                value,
                None,
                |_| {},
            );
            Some(hydra_emulators::config::update_emulator_config(
                &db,
                &key,
                |mut c| {
                    for f in c.rom_folders.iter_mut().filter(|f| f.id == folder.id) {
                        f.scan_subfolders = value;
                        f.file_count = scan.file_count;
                        f.size_bytes = scan.size_bytes;
                        f.last_scan_at = Some(hydra_emulators::config::now_ms());
                    }
                    hydra_emulators::config::recompute_totals(c)
                },
            ))
        },
        move |next, cx| {
            let ok = next.is_some();
            store(&system, next, cx);
            if !ok {
                log::error!("Failed to update folder scan options: no emulator for {system}");
                toast_error("Failed to update folder scan options", cx);
            }
        },
    );
}

/// The folder removal confirmed.
fn remove_folder(system: String, cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let state = &root.read(cx).pages.settings.emulation;
    let Some(folder) = state.folder_to_remove.clone() else {
        return;
    };
    if state.busy {
        return;
    }
    with_state(cx, |state| state.busy = true);
    let db = crate::app::db();
    if system == RETROARCH {
        // RetroArch: the folder removed
        crate::ui_thread::spawn(
            "bp-settings-emulation-remove-retroarch-folder",
            move || retroarch::remove_rom_folder(&db, &folder.id),
            move |next, cx| {
                store_retroarch(Some(next), cx);
                set_folder_to_remove(None, cx);
                toast_success("ROM folder removed", cx);
            },
        );
        return;
    }
    let key = system.clone();
    crate::ui_thread::spawn(
        "bp-settings-emulation-remove-folder",
        move || hydra_emulators::emulator_actions::remove_rom_folder(&db, &key, &folder.id),
        move |next, cx| {
            store(&system, Some(next), cx);
            set_folder_to_remove(None, cx);
            toast_success("ROM folder removed", cx);
        },
    );
}

/// Opens or closes the folder removal's confirmation.
fn set_folder_to_remove(folder: Option<hydra_emulators::config::RomFolder>, cx: &mut App) {
    with_state(cx, |state| {
        state
            .remove_folder_motion
            .set_visible(folder.is_some(), std::time::Instant::now());
        if folder.is_some() {
            state.folder_to_remove = folder;
        }
    });
}

/// Opens or closes the Remove emulator confirmation.
fn set_remove_emulator(open: bool, cx: &mut App) {
    with_state(cx, |state| {
        state
            .remove_emulator_motion
            .set_visible(open, std::time::Instant::now())
    });
}

/// Remove emulator confirmed: the setup forgotten, the games kept
/// (RetroArch's own removal), the confirmation closes, the toast, back to
/// the grid. Never pressed in a test.
fn remove_emulator(system: String, cx: &mut App) {
    let (_, busy) = current(&system, cx);
    if busy {
        return;
    }
    with_state(cx, |state| state.busy = true);
    let (db, api) = (crate::app::db(), crate::app::api());
    if system == RETROARCH {
        crate::ui_thread::spawn(
            "bp-settings-emulation-remove-retroarch",
            move || retroarch::remove(&db),
            move |next, cx| {
                store_retroarch(Some(next), cx);
                set_remove_emulator(false, cx);
                toast_success("Emulator configuration removed", cx);
                back(cx);
            },
        );
        return;
    }
    let key = system.clone();
    crate::ui_thread::spawn(
        "bp-settings-emulation-remove-emulator",
        move || hydra_emulators::emulator_actions::remove_emulator(&db, &api, &key, false).0,
        move |next, cx| {
            store(&system, Some(next), cx);
            set_remove_emulator(false, cx);
            toast_success("Emulator configuration removed", cx);
            back(cx);
        },
    );
}

/// Rescan: every folder of the system scanned again, busy until it
/// answers with the config.
fn rescan(system: String, cx: &mut App) {
    let (config, busy) = current(&system, cx);
    if busy {
        return;
    }
    let folders: Vec<(String, bool)> = config
        .map(|c| {
            c.rom_folders
                .into_iter()
                .map(|f| (f.path, f.scan_subfolders))
                .collect()
        })
        .unwrap_or_default();
    scan_while_busy(
        &system,
        folders,
        after_scan(
            system.clone(),
            "Library rescanned",
            "Failed to rescan emulator library",
        ),
        cx,
    );
}

/// The folder removal's confirmation (`remove_rom_folder_title`, danger,
/// Remove / Cancel), in the modal layer.
pub fn render_modals(state: &EmulationState, system: &str, window: &mut Window) {
    use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
    let now = std::time::Instant::now();
    // the Remove emulator confirmation (`remove_emulator_title`, danger)
    if state.remove_emulator_motion.mounted(now) {
        let config = config_of(state, system).unwrap_or_else(|| EmulatorConfig::empty(system));
        let name = binary_label(&config.binary);
        let key = system.to_string();
        let modal = ConfirmationModal {
            layer_id: "emulation-detail-remove-emulator-confirmation".into(),
            title: tr_with(
                "settings.remove_emulator_title",
                &[("name", name.clone().into())],
            ),
            description: tr_with(
                "settings.remove_emulator_description",
                &[("name", name.into())],
            ),
            confirm_label: tr("settings.remove"),
            cancel_label: "Cancel".into(),
            on_close: Handler::new(|_, cx| set_remove_emulator(false, cx)),
            on_confirm: Handler::new(move |_, cx| remove_emulator(key.clone(), cx)),
            loading: false,
            danger: true,
            close_on_backdrop: true,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render(&state.remove_emulator_motion, window);
        if let Some(modal) = modal {
            crate::big_picture::components::modal::layer_portal(modal);
        }
    }
    if !state.remove_folder_motion.mounted(now) {
        return;
    }
    let path = state
        .folder_to_remove
        .as_ref()
        .map(|f| f.path.clone())
        .unwrap_or_default();
    let key = system.to_string();
    let modal = ConfirmationModal {
        layer_id: "emulation-detail-remove-folder-confirmation".into(),
        title: tr("settings.remove_rom_folder_title"),
        description: tr_with(
            "settings.remove_rom_folder_description",
            &[("path", path.into())],
        ),
        confirm_label: tr("settings.remove"),
        // the default Cancel label
        cancel_label: "Cancel".into(),
        on_close: Handler::new(|_, cx| set_folder_to_remove(None, cx)),
        on_confirm: Handler::new(move |_, cx| remove_folder(key.clone(), cx)),
        loading: state.busy,
        danger: true,
        close_on_backdrop: true,
        style: confirmation::style(window),
        power_buttons: false,
    }
    .render(&state.remove_folder_motion, window);
    if let Some(modal) = modal {
        crate::big_picture::components::modal::layer_portal(modal);
    }
}

/// Re-detect: detection with the drive roots, then the toast.
fn redetect(system: String, cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let state = &root.read(cx).pages.settings.emulation;
    if state.busy {
        return;
    }
    let previous = config_of(state, &system)
        .map(|c| (c.executable_path.clone(), c.detected_version.clone()))
        .unwrap_or_default();
    with_state(cx, |state| state.busy = true);
    let db = crate::app::db();
    let downloads = crate::pages::recompilation::downloads_path();
    let key = system.clone();
    crate::ui_thread::spawn(
        "bp-settings-emulation-redetect",
        move || {
            if key == RETROARCH {
                // RetroArch's detection, with the drive roots
                let next = retroarch::detect_and_save(&db, true, Some(&downloads), &user_data());
                (retroarch_config(&next), Some(next))
            } else {
                (super::detect_one(&db, &key, downloads, true), None)
            }
        },
        move |(next, retro), cx| {
            use crate::big_picture::components::toast::{show_error, show_success};
            let outcome = (next.executable_path.clone(), next.detected_version.clone());
            with_state(cx, |state| {
                state.busy = false;
                if let Some(retro) = retro {
                    state.retroarch = Some(retro);
                } else if let Some(configs) = state.configs.as_mut() {
                    configs.insert(system.clone(), next);
                }
            });
            super::check_executables(cx);
            match outcome {
                (None, _) => show_error("Emulator was not found", settings_toast(), cx),
                (path, _) if path != previous.0 => {
                    show_success("Executable path updated", settings_toast(), cx)
                }
                (_, Some(version)) if Some(&version) != previous.1.as_ref() => {
                    let mut options = settings_toast();
                    options.message = Some(format!("v{version}"));
                    show_success("Version updated", options, cx)
                }
                _ => show_success("Detection refreshed", settings_toast(), cx),
            }
        },
    );
}

/// A section header: the title (and badge), the description, the actions
/// on the right.
pub(super) fn section_header(
    title: SharedString,
    badge: Option<AnyElement>,
    description: Option<SharedString>,
    actions: Vec<AnyElement>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            line(21.)
                                .font_weight(FontWeight::SEMIBOLD)
                                .letter_spacing(px(-0.42))
                                .text_color(bright())
                                .child(title),
                        )
                        .children(badge),
                )
                .children(description.map(|d| {
                    div()
                        .text_size(px(copy_size::note(13.)))
                        .line_height(px(copy_size::note(13.) * 20. / 13.))
                        .text_color(muted())
                        .child(d)
                })),
        )
        .when(!actions.is_empty(), |d| {
            d.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .children(actions),
            )
        })
        .into_any_element()
}

/// An emulator's icon at `size`, contained, with rounded corners,
/// downscaled on the CPU.
fn emulator_icon(binary: &str, size: f32, radius: f32, window: &Window) -> Option<AnyElement> {
    let bytes = crate::assets::bytes(&format!("images/emulators/{binary}.png"))?;
    let scale = window.scale_factor();
    let device = (size * scale).round() as u32;
    let key = format!("bp-emulator-icon:{binary}:{device}");
    let picture = art::art(&key, move |_| {
        let image = image::load_from_memory(bytes).ok()?;
        Some(art::contain_fit(&image, device, device).into())
    });
    Some(
        div()
            .flex_none()
            .size(px(size))
            .rounded(px(radius))
            .overflow_hidden()
            .children(picture.image().map(|image| {
                img(ImageSource::Render(image))
                    .size_full()
                    .rounded(px(radius))
                    .object_fit(ObjectFit::Contain)
            }))
            .into_any_element(),
    )
}

fn dot() -> AnyElement {
    div()
        .flex_none()
        .size(px(3.))
        .rounded_full()
        .bg(muted())
        .into_any_element()
}

/// The detail view for `system`.
pub fn render(state: &EmulationState, system: &str, width: f32, window: &mut Window) -> AnyElement {
    let retro = system == RETROARCH;
    let config = config_of(state, system).unwrap_or_else(|| EmulatorConfig::empty(system));
    let configured = config.executable_path.is_some();
    let exists = configured && state.executables.get(system).copied().unwrap_or(true);
    let name = binary_label(&config.binary);
    let label = system_label(system);
    let memory_cards = system == "ps1" || system == "ps2";
    let busy = state.busy;
    let last_folder = config
        .rom_folders
        .last()
        .map(|f| folder_remove_id(&f.id))
        .unwrap_or_else(|| ADD_FOLDER_ID.to_string());
    let rom_down = if memory_cards {
        MEMORY_CARDS_PICK_ID
    } else {
        RESCAN_ID
    };
    let exec_down = if retro {
        INSTALL_ALL_CORES_ID
    } else if hydra_emulators::save_location::key_prefix(system).is_some() && configured {
        // a save location and an executable
        SAVE_LOCATION_BROWSE_ID
    } else {
        ADD_FOLDER_ID
    };

    // B goes back
    let mut actions = ScreenActions::default();
    actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(|_, cx| {
        back(cx)
    })));
    nav::screen_actions("settings-emulation-detail", actions);

    Group::vertical(REGION_ID)
        .navigation_overrides(
            FocusOverrides::new().with(FocusDirection::Up, super::header_return()),
        )
        .scope(|| {
            // the back button
            let back_lit = nav::is_focus_visible(BACK_BUTTON_ID)
                || (nav::pointer_events() && fx::hovered(BACK_BUTTON_ID));
            let back_color = if back_lit { bright() } else { muted() };
            let breadcrumb = FocusItem::new(BACK_BUTTON_ID)
                .label(tr("settings.back_to_emulation").to_string())
                .navigation_overrides(overrides(
                    FocusOverrideTarget::Block,
                    item(REMOVE_EMULATOR_ID),
                    None,
                    Some(item(EXECUTABLE_BUTTON_ID)),
                ))
                .on_click(Handler::new(|_, cx| back(cx)))
                .wrap(
                    fx::track_hover(div().id(BACK_BUTTON_ID), BACK_BUTTON_ID)
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(px(4.))
                        .text_color(back_color)
                        .child(octicon("chevron-left-12", 12., back_color))
                        .child(line(14.).child(tr("settings.back_to_emulation")))
                        .when(nav::is_focus_visible(BACK_BUTTON_ID), |d| {
                            d.child(outline(1., 2., 4., theme::primary()))
                        }),
                );

            // the hero
            let count = tr_with(
                "settings.games_found_other",
                &[("count", config.total_files.into())],
            );
            let hero = div()
                .flex()
                .items_center()
                .p(px(32.))
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(theme::rgba8(250, 250, 250, 0.08), 0.),
                    linear_color_stop(theme::rgba8(250, 250, 250, 0.04), 1.),
                ))
                .border_1()
                .border_color(theme::white(0.06))
                .rounded(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(
                            line(32.)
                                .font_weight(FontWeight::SEMIBOLD)
                                .letter_spacing(px(-0.64))
                                .text_color(bright())
                                .child(label),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(14.))
                                .children(emulator_icon(&config.binary, 18., 4., window))
                                .child(
                                    line(13.)
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(bright())
                                        .child(if configured {
                                            tr_with("settings.detected", &[("name", name.into())])
                                        } else {
                                            tr("settings.not_detected")
                                        }),
                                )
                                .child(dot())
                                .child(
                                    line(13.)
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .text_color(soft())
                                        .child(
                                            div()
                                                .flex_none()
                                                .size(px(6.))
                                                .rounded_full()
                                                .bg(soft()),
                                        )
                                        .child(count),
                                ),
                        ),
                )
                .child(
                    div().flex().flex_none().items_center().gap(px(8.)).child(
                        Button::new(REMOVE_EMULATOR_ID, tr("settings.remove_emulator"))
                            .variant(Variant::Danger)
                            .icon_asset("trash-14", 14.)
                            .disabled(busy || !configured)
                            .navigation_overrides(overrides(
                                item(BACK_BUTTON_ID),
                                FocusOverrideTarget::Block,
                                None,
                                Some(item(REDETECT_BUTTON_ID)),
                            ))
                            .on_click(Handler::new(|_, cx| set_remove_emulator(true, cx)))
                            .render(window),
                    ),
                );

            // the BIOS note (PS1 / PS2)
            let bios = memory_cards.then(|| {
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .text_size(px(copy_size::note(12.)))
                    .line_height(px(22.))
                    .text_color(muted())
                    .child(div().pt(px(4.)).child(octicon("info-14", 14., muted())))
                    .child(
                        div()
                            .min_w_0()
                            .child(tr_with("settings.bios_note", &[("name", name.into())])),
                    )
            });

            // the executable section
            let badge = configured.then(|| {
                let (icon, text) = if exists {
                    ("check-circle-fill-14", tr("settings.synced"))
                } else {
                    ("alert-14", tr("settings.executable_missing"))
                };
                line(12.)
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .pt(px(4.))
                    .pb(px(4.))
                    .pl(px(10.))
                    .pr(px(12.))
                    .rounded(px(8.))
                    .bg(theme::rgba8(0xc0, 0xc1, 0xc7, 0.12))
                    .text_color(soft())
                    .child(octicon(icon, 14., soft()))
                    .child(text)
                    .into_any_element()
            });
            let path_lit = nav::is_focus_visible(EXECUTABLE_BUTTON_ID)
                || (!busy && nav::pointer_events() && fx::hovered(EXECUTABLE_BUTTON_ID));
            let pencil = fx::level(
                &format!("{EXECUTABLE_BUTTON_ID}-pencil"),
                path_lit,
                120.,
                crate::theme::ease,
                window,
            );
            let path_text: SharedString = config
                .executable_path
                .clone()
                .map(Into::into)
                .unwrap_or_else(|| tr("settings.select_executable_placeholder"));
            let path_button = FocusItem::new(EXECUTABLE_BUTTON_ID)
                .navigation_overrides(overrides(
                    FocusOverrideTarget::Block,
                    item(REDETECT_BUTTON_ID),
                    Some(item(BACK_BUTTON_ID)),
                    Some(item(exec_down)),
                ))
                .on_click({
                    let system = system.to_string();
                    Handler::new(move |_, cx| browse_executable(system.clone(), cx))
                })
                .wrap(
                    fx::track_hover(div().id(EXECUTABLE_BUTTON_ID), EXECUTABLE_BUTTON_ID)
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .max_w_full()
                        .rounded(px(2.))
                        .when(busy, |d| d.opacity(0.6))
                        .child(
                            line(13.)
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_color(if path_lit {
                                    bright()
                                } else if configured {
                                    soft()
                                } else {
                                    muted()
                                })
                                .when(path_lit, |d| {
                                    d.underline()
                                        .text_decoration_color(theme::rgba8(250, 250, 250, 0.4))
                                })
                                .child(path_text),
                        )
                        .child(
                            div()
                                .flex_none()
                                .opacity(0.55 + 0.45 * pencil)
                                .child(octicon(
                                    "pencil",
                                    12.,
                                    if path_lit { bright() } else { soft() },
                                )),
                        )
                        .when(nav::is_focus_visible(EXECUTABLE_BUTTON_ID), |d| {
                            d.child(outline(1., 2., 2., theme::primary()))
                        }),
                );
            let exec_row = Group::horizontal(EXECUTABLE_REGION_ID).scope(|| {
                let system = system.to_string();
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .py(px(16.))
                    .px(px(24.))
                    .bg(theme::rgba8(0x0d, 0x0d, 0x0d, 1.))
                    .border_1()
                    .border_color(theme::rgba8(0x1c, 0x1c, 0x1c, 1.))
                    .rounded(px(12.))
                    .child(nav::elements::region_probe(EXECUTABLE_REGION_ID))
                    .child(
                        emulator_icon(&config.binary, 28., 6., window).unwrap_or_else(|| {
                            octicon("package-24", 24., muted()).into_any_element()
                        }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(
                                        line(16.)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(bright())
                                            .child(name),
                                    )
                                    .when_some(config.detected_version.clone(), |d, v| {
                                        d.child(dot()).child(
                                            line(13.).text_color(muted()).child(format!("v{v}")),
                                        )
                                    }),
                            )
                            .child(
                                line(12.)
                                    .font_weight(FontWeight::MEDIUM)
                                    .letter_spacing(px(0.4))
                                    .text_color(muted())
                                    .child(tr("settings.executable_path").to_uppercase()),
                            )
                            .child(div().flex().child(path_button)),
                    )
                    .child(
                        div().flex().flex_none().gap(px(6.)).child(
                            Button::new(REDETECT_BUTTON_ID, tr("settings.re_detect"))
                                .variant(Variant::Secondary)
                                .icon_asset("sync-13", 13.)
                                .disabled(busy)
                                .navigation_overrides(overrides(
                                    item(EXECUTABLE_BUTTON_ID),
                                    FocusOverrideTarget::Block,
                                    Some(item(REMOVE_EMULATOR_ID)),
                                    Some(item(exec_down)),
                                ))
                                .on_click(Handler::new(move |_, cx| redetect(system.clone(), cx)))
                                .render(window),
                        ),
                    )
                    .into_any_element()
            });
            let exec_section = div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(section_header(
                    tr("settings.emulator_section_title"),
                    badge,
                    Some(tr("settings.emulator_section_description")),
                    Vec::new(),
                ))
                .child(exec_row);

            // the save location section, when the system has one
            let save_location_section = hydra_emulators::save_location::key_prefix(system)
                .map(|prefix| render_save_location(state, &config, prefix, window));
            let cores_section = retro
                .then(|| state.retroarch.as_ref())
                .flatten()
                .map(|ra| render_cores(ra, busy, window));

            // the ROM folders section
            let folders = config.rom_folders.clone();
            let rom_section = Group::vertical(ROM_FOLDERS_REGION_ID).scope(|| {
                let first = folders.first().map(|f| folder_toggle_id(&f.id));
                let add = Button::new(ADD_FOLDER_ID, tr("settings.add_folder"))
                    .variant(Variant::Secondary)
                    .icon_asset("plus-14", 14.)
                    .label_style(13., 20., muted())
                    .disabled(busy)
                    .navigation_overrides(overrides(
                        FocusOverrideTarget::Block,
                        FocusOverrideTarget::Block,
                        // Add folder's up target
                        Some(item(if retro {
                            CORES_FOLDER_CHANGE_ID
                        } else {
                            EXECUTABLE_BUTTON_ID
                        })),
                        Some(item(first.as_deref().unwrap_or(rom_down))),
                    ))
                    .on_click({
                        let system = system.to_string();
                        Handler::new(move |_, cx| add_folder(system.clone(), cx))
                    })
                    .render(window);
                let rows: Vec<AnyElement> = folders
                    .iter()
                    .enumerate()
                    .map(|(index, folder)| {
                        render_folder(system, &folders, index, folder, rom_down, window)
                    })
                    .collect();
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(nav::elements::region_probe(ROM_FOLDERS_REGION_ID))
                    .child(section_header(
                        tr("settings.rom_folders_section_title"),
                        None,
                        Some(tr("settings.rom_folders_section_description")),
                        vec![add],
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .when(folders.is_empty(), |d| {
                                d.child(
                                    line(13.)
                                        .text_color(muted())
                                        .child(tr("settings.no_rom_folder")),
                                )
                            })
                            .children(rows),
                    )
                    .into_any_element()
            });

            // the memory cards section
            let memory_section = memory_cards.then(|| {
                super::memory_cards::render_section(
                    state,
                    system,
                    width,
                    super::memory_cards::Targets {
                        up: &last_folder,
                        down: RESCAN_ID,
                    },
                    window,
                )
            });

            // the library stats section
            let rescan_up = if memory_cards {
                MEMORY_CARDS_DETECT_ID.to_string()
            } else {
                last_folder.clone()
            };
            let library_section = Group::vertical(LIBRARY_REGION_ID).scope(|| {
                let rescan = Button::new(RESCAN_ID, tr("settings.rescan"))
                    .variant(Variant::Secondary)
                    .label_style(13., 20., muted())
                    .icon_asset("sync-13", 13.)
                    .disabled(busy)
                    .navigation_overrides(overrides(
                        FocusOverrideTarget::Block,
                        FocusOverrideTarget::Block,
                        Some(item(&rescan_up)),
                        None,
                    ))
                    .on_click({
                        let system = system.to_string();
                        Handler::new(move |_, cx| rescan(system.clone(), cx))
                    })
                    .render(window);
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(nav::elements::region_probe(LIBRARY_REGION_ID))
                    .child(section_header(
                        tr("settings.library_section_title"),
                        None,
                        Some(tr_with(
                            "settings.library_section_description",
                            &[("system", label.into())],
                        )),
                        vec![rescan],
                    ))
                    .child(stats_grid(
                        &config,
                        label,
                        width,
                        f32::from(window.viewport_size().width),
                    ))
                    // RetroArch's children: the per-platform counts (the
                    // dots sit inside inline spans: no box, not drawn)
                    .children(state.retroarch.as_ref().filter(|_| retro).map(|ra| {
                        line(13.)
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_color(muted())
                            .children(hydra_emulators::known::RETROARCH_PLATFORMS.iter().map(
                                |platform| {
                                    let count = ra.per_platform_counts.get(*platform).copied();
                                    div().child(format!(
                                        "{} {}",
                                        hydra_emulators::known::retroarch_platform_label(platform),
                                        count.unwrap_or(0.)
                                    ))
                                },
                            ))
                    }))
                    .into_any_element()
            });

            // the cloud saves section (PS1 / PS2, PSP, Dolphin)
            let cloud_section = (memory_cards || system == "psp" || system == "dolphin")
                .then(|| {
                    super::cloud_saves::render_section(state, system, width, RESCAN_ID, window)
                })
                .flatten();

            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(16.))
                .w_full()
                .text_size(px(copy_size::label(14.)))
                .line_height(theme::normal_line_height(copy_size::label(14.)))
                .text_color(theme::text())
                .child(nav::elements::region_probe(REGION_ID))
                .child(div().flex().child(breadcrumb))
                .child(hero)
                .children(bios)
                .child(exec_section)
                .children(save_location_section)
                .children(cores_section)
                .child(rom_section)
                .children(memory_section)
                .child(library_section)
                .children(cloud_section)
                .into_any_element()
        })
}

// ---- RetroArch's cores ------------------------------------------------------

/// Install all cores: the cores folder rescanned, every core downloaded
/// and installed, the config again; one toast for the outcome. A download:
/// a logged no-op in test runs.
fn install_all_cores(cx: &mut App) {
    if hydra_core::test_mode::block("RetroArch core install") {
        return;
    }
    with_state(cx, |state| state.busy = true);
    let db = crate::app::db();
    crate::ui_thread::spawn(
        "bp-settings-emulation-retroarch-cores",
        move || {
            let user_data = user_data();
            let current = retroarch::get_config(&db);
            retroarch::set_cores_dir(&db, current.cores_dir.as_deref(), &user_data);
            let results = hydra_emulators::emulator_actions::install_all_retroarch_cores(
                &db,
                &hydra_store::http_client(),
                &user_data,
                &std::env::temp_dir(),
                |_| {},
            );
            let failed = results.iter().filter(|r| !r.ok).count();
            if let Some(first) = results.iter().find(|r| !r.ok) {
                log::error!(
                    "Failed to install {failed} RetroArch core(s), first {}: {}",
                    first.core,
                    first.reason.unwrap_or_default()
                );
            }
            (failed, retroarch::get_config(&db))
        },
        move |(failed, next), cx| {
            store_retroarch(Some(next), cx);
            if failed == 0 {
                toast_success("All cores installed", cx);
            } else {
                toast_error(&format!("Failed to install {failed} core(s)"), cx);
            }
        },
    );
}

/// Change folder (`change`), or Use default folder (the default folder
/// again).
fn set_cores_dir(change: bool, cx: &mut App) {
    let current = crate::big_picture::root().and_then(|root| {
        root.read(cx)
            .pages
            .settings
            .emulation
            .retroarch
            .as_ref()
            .and_then(|c| c.cores_dir.clone())
    });
    let save = move |dir: Option<String>, cx: &mut App| {
        with_state(cx, |state| state.busy = true);
        let db = crate::app::db();
        let reset = dir.is_none();
        crate::ui_thread::spawn(
            "bp-settings-emulation-retroarch-cores-dir",
            move || retroarch::set_cores_dir(&db, dir.as_deref(), &user_data()),
            move |next, cx| {
                store_retroarch(Some(next), cx);
                toast_success(
                    if reset {
                        "Cores folder reset"
                    } else {
                        "Cores folder updated"
                    },
                    cx,
                );
            },
        );
    };
    if !change {
        save(None, cx);
        return;
    }
    crate::ui_thread::spawn(
        "bp-settings-emulation-retroarch-pick-cores",
        move || pick_folder(current.as_deref()),
        move |picked, cx| {
            if let Some(picked) = picked {
                save(Some(picked.to_string_lossy().into_owned()), cx);
            }
        },
    );
}

/// The Cores section: Re-detect (install every core), the cores row (the
/// core list, installed count, the folder), Change folder and Use default
/// folder.
fn render_cores(config: &RetroArchConfig, busy: bool, window: &mut Window) -> AnyElement {
    let cores = &hydra_emulators::known::RETROARCH_CORES;
    let total = cores.len();
    let installed = cores
        .iter()
        .filter(|core| config.cores.get(core.name).is_some_and(|c| c.installed))
        .count();
    let all = installed == total;
    let line_text = cores
        .iter()
        .map(|core| core.display_name)
        .collect::<Vec<_>>()
        .join(" \u{b7} ");
    let custom = config.cores_dir.clone();
    Group::vertical(CORES_REGION_ID).scope(|| {
        let install = Button::new(INSTALL_ALL_CORES_ID, tr("settings.re_detect"))
            .variant(Variant::Secondary)
            .icon_asset("sync-14", 14.)
            .label_style(13., 20., muted())
            .disabled(busy)
            .navigation_overrides(overrides(
                FocusOverrideTarget::Block,
                FocusOverrideTarget::Block,
                Some(item(EXECUTABLE_BUTTON_ID)),
                Some(item(CORES_FOLDER_CHANGE_ID)),
            ))
            .on_click(Handler::new(|_, cx| install_all_cores(cx)))
            .render(window);
        let change = Button::new(
            CORES_FOLDER_CHANGE_ID,
            tr("settings.retroarch_cores_folder_change"),
        )
        .variant(Variant::Secondary)
        .disabled(busy)
        .navigation_overrides(overrides(
            FocusOverrideTarget::Block,
            if custom.is_some() {
                item(CORES_FOLDER_RESET_ID)
            } else {
                FocusOverrideTarget::Block
            },
            Some(item(INSTALL_ALL_CORES_ID)),
            Some(item(ADD_FOLDER_ID)),
        ))
        .on_click(Handler::new(|_, cx| set_cores_dir(true, cx)))
        .render(window);
        let reset = custom.is_some().then(|| {
            Button::new(
                CORES_FOLDER_RESET_ID,
                tr("settings.retroarch_cores_folder_reset"),
            )
            .variant(Variant::Secondary)
            .disabled(busy)
            .navigation_overrides(overrides(
                item(CORES_FOLDER_CHANGE_ID),
                FocusOverrideTarget::Block,
                Some(item(INSTALL_ALL_CORES_ID)),
                Some(item(ADD_FOLDER_ID)),
            ))
            .on_click(Handler::new(|_, cx| set_cores_dir(false, cx)))
            .render(window)
        });
        let status = if all {
            tr("settings.retroarch_cores_ready")
        } else {
            tr_with(
                "settings.retroarch_cores_installed_count",
                &[
                    ("installed", (installed as f64).into()),
                    ("total", (total as f64).into()),
                ],
            )
        };
        let folder: SharedString = custom
            .clone()
            .map(Into::into)
            .unwrap_or_else(|| tr("settings.retroarch_cores_folder_default"));
        // the row: 24px between its items
        let row = div()
            .flex()
            .items_center()
            .gap(px(24.))
            .py(px(16.))
            .px(px(24.))
            .bg(theme::rgba8(0x0d, 0x0d, 0x0d, 1.))
            .border_1()
            .border_color(theme::rgba8(0x1c, 0x1c, 0x1c, 1.))
            .rounded(px(12.))
            .child(octicon(
                if all {
                    "check-circle-fill-24"
                } else {
                    "download-24"
                },
                24.,
                theme::text(),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        line(16.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(bright())
                            .child(line_text),
                    )
                    .child(
                        line(13.)
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_color(muted())
                            .child(status)
                            .child(dot())
                            .child(folder),
                    ),
            )
            .child(change)
            .children(reset);
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(nav::elements::region_probe(CORES_REGION_ID))
            .child(section_header(
                tr("settings.retroarch_cores_section_title"),
                None,
                Some(tr_with(
                    "settings.retroarch_cores_section_description",
                    &[
                        ("installed", (installed as f64).into()),
                        ("total", (total as f64).into()),
                    ],
                )),
                vec![install],
            ))
            .child(row)
            .into_any_element()
    })
}

// ---- The save location section ----------------------------------------------

const SAVE_LOCATION_ROOTS_REGION_ID: &str = "emulation-detail-save-location-roots";

fn save_location_root_id(index: usize) -> String {
    format!("emulation-detail-save-location-{index}")
}

/// The effect's dependencies: the executable path, the selected folder and
/// the location (the system stands for the location).
fn save_location_key(config: &EmulatorConfig) -> super::SaveLocationKey {
    (
        config.system.clone(),
        config.executable_path.clone(),
        hydra_emulators::save_location::selected_dir(config),
    )
}

/// The effect: checking, then the location's status ("error" when it
/// fails); an answer for older dependencies is dropped.
fn save_location_load(key: super::SaveLocationKey, cx: &mut App) {
    let mut changed = false;
    with_state(cx, |state| {
        if state.save_location_key.as_ref() != Some(&key) {
            state.save_location_key = Some(key.clone());
            state.save_location_status = None;
            changed = true;
        }
    });
    if !changed {
        return;
    }
    let db = crate::app::db();
    let system = key.0.clone();
    crate::ui_thread::spawn(
        "bp-settings-emulation-save-location-status",
        move || crate::pages::settings::emulator_detail::save_location_status(&db, &system),
        move |status, cx| {
            with_state(cx, |state| {
                if state.save_location_key.as_ref() == Some(&key) {
                    state.save_location_status = Some(status);
                }
            })
        },
    );
}

/// Selects a root: saved, the config stored, the status again; an invalid
/// folder shows the error toast.
fn save_location_select(system: String, prefix: &'static str, root: String, cx: &mut App) {
    with_state(cx, |state| state.save_location_busy = true);
    let db = crate::app::db();
    crate::ui_thread::spawn(
        "bp-settings-emulation-save-location-select",
        move || {
            let config = hydra_emulators::save_location::select(&db, &system, &root).ok();
            let status =
                crate::pages::settings::emulator_detail::save_location_status(&db, &system);
            (system, config, status)
        },
        move |(system, config, status), cx| {
            let failed = config.is_none();
            with_state(cx, |state| {
                state.save_location_busy = false;
                if let (Some(next), Some(configs)) = (config, state.configs.as_mut()) {
                    configs.insert(system, next);
                }
                state.save_location_status = Some(status);
            });
            if failed {
                toast_error(&tr(&format!("settings.{prefix}_invalid_selection")), cx);
            }
        },
    );
}

/// Browse: the folder dialog from the selected or resolved root.
fn save_location_browse(
    system: String,
    prefix: &'static str,
    default: Option<String>,
    _cx: &mut App,
) {
    crate::ui_thread::spawn(
        "bp-settings-emulation-save-location-browse",
        move || pick_folder(default.as_deref()),
        move |picked, cx| {
            if let Some(picked) = picked {
                save_location_select(system, prefix, picked.to_string_lossy().into_owned(), cx);
            }
        },
    );
}

/// The save location section: the status line, one row per candidate (and
/// the selected root when it is not one), Browse.
fn render_save_location(
    state: &EmulationState,
    config: &EmulatorConfig,
    prefix: &'static str,
    window: &mut Window,
) -> AnyElement {
    let key = save_location_key(config);
    if state.save_location_key.as_ref() != Some(&key) {
        window.on_next_frame(move |_, cx| save_location_load(key, cx));
    }
    let text = |suffix: &str| tr(&format!("settings.{prefix}_{suffix}"));
    let status = state.save_location_status.clone().flatten();
    let hydra_emulators::save_location::Choices {
        selected_root: selected,
        roots,
    } = hydra_emulators::save_location::choices(status.as_ref());
    let ready = status.as_ref().is_some_and(|s| s.status == "ready");
    let configured = config.executable_path.is_some();
    let disabled = state.save_location_busy || !configured;
    let status_key = if !configured {
        "not-configured"
    } else {
        match &state.save_location_status {
            None => "checking",
            Some(None) => "error",
            Some(Some(s)) => s.status,
        }
    };
    let default = status
        .as_ref()
        .and_then(|s| s.selected_root.clone().or_else(|| s.resolved_root.clone()));
    let system = config.system.clone();
    let section = Group::vertical(SAVE_LOCATION_ROOTS_REGION_ID).scope(|| {
        let rows: Vec<AnyElement> = roots
            .iter()
            .enumerate()
            .map(|(index, root)| {
                let is_ready = *root == selected && ready;
                let pick = root.clone();
                let system = system.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .py(px(16.))
                    .px(px(24.))
                    .bg(theme::rgba8(0x0d, 0x0d, 0x0d, 1.))
                    .border_1()
                    .border_color(theme::rgba8(0x1c, 0x1c, 0x1c, 1.))
                    .rounded(px(12.))
                    // the path breaks anywhere
                    .child(div().flex_1().min_w_0().child(root.clone()))
                    .child(
                        Button::new(
                            save_location_root_id(index),
                            if is_ready {
                                text("ready")
                            } else {
                                tr("settings.select")
                            },
                        )
                        .variant(Variant::Secondary)
                        .disabled(disabled || is_ready)
                        .on_click(Handler::new(move |_, cx| {
                            save_location_select(system.clone(), prefix, pick.clone(), cx)
                        }))
                        .render(window),
                    )
                    .into_any_element()
            })
            .collect();
        let browse = Button::new(SAVE_LOCATION_BROWSE_ID, text("browse"))
            .variant(Variant::Secondary)
            .icon_asset("file-directory-16", 16.)
            // a flex column's item: stretched to the column's width
            .full_width()
            .disabled(disabled)
            .on_click(Handler::new(move |_, cx| {
                save_location_browse(system.clone(), prefix, default.clone(), cx)
            }))
            .render(window);
        // the roots 16px apart
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(nav::elements::region_probe(SAVE_LOCATION_ROOTS_REGION_ID))
            .children(rows)
            .child(browse)
            .into_any_element()
    });
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(section_header(
            text("title"),
            None,
            Some(text(status_key)),
            Vec::new(),
        ))
        .child(section)
        .into_any_element()
}

/// One ROM folder row (the folder's info, the subfolder toggle, remove).
fn render_folder(
    system: &str,
    folders: &[hydra_emulators::config::RomFolder],
    index: usize,
    folder: &hydra_emulators::config::RomFolder,
    down: &str,
    window: &mut Window,
) -> AnyElement {
    let vw = f32::from(window.viewport_size().width);
    // the path, the meta and the toggle box: 1.4%, 1.1% and 1.3% of the
    // window's width, held to 13-16px, 11-13px and 13-16px
    let path_size = (vw * 0.014).clamp(13., 16.);
    let meta_size = (vw * 0.011).clamp(11., 13.);
    let box_size = (vw * 0.013).clamp(13., 16.);
    let toggle = folder_toggle_id(&folder.id);
    let remove = folder_remove_id(&folder.id);
    let up_of = |f: fn(&str) -> String| match index {
        0 => item(ADD_FOLDER_ID),
        _ => item(&f(&folders[index - 1].id)),
    };
    let down_of = |f: fn(&str) -> String| match folders.get(index + 1) {
        Some(next) => item(&f(&next.id)),
        None => item(down),
    };
    let files = tr_with(
        if folder.file_count == 1. {
            "settings.file_count_one"
        } else {
            "settings.file_count_other"
        },
        &[("count", folder.file_count.into())],
    );
    let scanned = match folder.last_scan_at {
        Some(ts) => tr_with(
            "settings.last_scan_relative",
            &[("value", super::format_relative(Some(ts)).into())],
        ),
        None => tr("settings.last_scan_never"),
    };
    let toggle_lit = nav::is_focus_visible(&toggle);
    let remove_focus = nav::is_focus_visible(&remove);
    let remove_hover = nav::pointer_events() && fx::hovered(&remove);
    let remove_color = if remove_focus {
        bright()
    } else if remove_hover {
        theme::rgba8(0xe1, 0x1d, 0x48, 1.)
    } else {
        muted()
    };
    // the row: 16px 24px padding, 24px between its parts
    div()
        .flex()
        .items_center()
        .gap(px(24.))
        .py(px(16.))
        .px(px(24.))
        .bg(theme::rgba8(0x0d, 0x0d, 0x0d, 1.))
        .border_1()
        .border_color(theme::rgba8(0x1c, 0x1c, 0x1c, 1.))
        .rounded(px(12.))
        .child(octicon("file-directory-24", 24., theme::text()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    line(path_size)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(bright())
                        .child(folder.path.clone()),
                )
                .child(
                    line(meta_size)
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_color(muted())
                        .child(files)
                        .child(dot())
                        .child(scanned),
                ),
        )
        .child(
            FocusItem::new(toggle.clone())
                .navigation_overrides(overrides(
                    FocusOverrideTarget::Block,
                    item(&remove),
                    Some(up_of(folder_toggle_id)),
                    Some(down_of(folder_toggle_id)),
                ))
                .on_click({
                    let (system, id) = (system.to_string(), folder.id.clone());
                    Handler::new(move |_, cx| toggle_subfolders(system.clone(), id.clone(), cx))
                })
                .wrap(
                    div()
                        .id(SharedString::from(toggle.clone()))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(native_checkbox(
                            folder.scan_subfolders,
                            copy_size::check(box_size),
                        ))
                        .child(
                            line(meta_size)
                                .text_color(if toggle_lit { bright() } else { soft() })
                                .child(tr("settings.scan_subfolders")),
                        ),
                ),
        )
        .child(
            FocusItem::new(remove.clone())
                .navigation_overrides(overrides(
                    item(&toggle),
                    FocusOverrideTarget::Block,
                    Some(up_of(folder_remove_id)),
                    Some(down_of(folder_remove_id)),
                ))
                .on_click({
                    let folder = folder.clone();
                    Handler::new(move |_, cx| set_folder_to_remove(Some(folder.clone()), cx))
                })
                .wrap(
                    fx::track_hover(div().id(SharedString::from(remove.clone())), remove.clone())
                        .relative()
                        .p(px(4.))
                        .rounded(px(4.))
                        .child(octicon("x-16", 16., remove_color))
                        .when(remove_focus, |d| {
                            d.child(outline(1., 2., 4., theme::primary()))
                        }),
                ),
        )
        .into_any_element()
}

/// A native checkbox as Windows draws it (the toggle has no styles of its
/// own besides its size): a 3px 3px 3px 4px margin, 2px corners; unchecked
/// white inside a #767676 line, checked the system accent (#0078d4) with a
/// white check.
fn native_checkbox(checked: bool, size: f32) -> AnyElement {
    div()
        .flex_none()
        .ml(px(4.))
        .mr(px(3.))
        .my(px(3.))
        .size(px(size))
        .rounded(px(2.))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| {
            if checked {
                d.bg(theme::rgba8(0x00, 0x78, 0xd4, 1.)).child(octicon(
                    "check-16",
                    size * 0.75,
                    theme::rgba8(255, 255, 255, 1.),
                ))
            } else {
                d.bg(theme::rgba8(255, 255, 255, 1.))
                    .border_1()
                    .border_color(theme::rgba8(0x76, 0x76, 0x76, 1.))
            }
        })
        .into_any_element()
}

/// The library stats grid: games, storage, last scan.
fn stats_grid(config: &EmulatorConfig, label: &str, width: f32, vw: f32) -> AnyElement {
    // 2.4% of the window's width, from 20px to 30px
    let value_size = (vw * 0.024).clamp(20., 30.);
    let folders = config.rom_folders.len();
    let storage_caption = tr_with(
        if config.total_files == 0. {
            "settings.stat_storage_caption_zero"
        } else if config.total_files == 1. {
            "settings.stat_storage_caption_one"
        } else {
            "settings.stat_storage_caption_other"
        },
        &[
            ("count", config.total_files.into()),
            (
                "folders",
                tr_with(
                    if folders == 1 {
                        "settings.folder_count_one"
                    } else {
                        "settings.folder_count_other"
                    },
                    &[("count", (folders as f64).into())],
                )
                .to_string()
                .into(),
            ),
        ],
    );
    let card_w = (width - 24.) / 3.;
    let stat = |icon: &'static str, title: &str, value: String, caption: SharedString| {
        div()
            .w(px(card_w))
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(24.))
            .bg(theme::rgba8(0x0d, 0x0d, 0x0d, 1.))
            .border_1()
            .border_color(theme::white(0.06))
            .rounded(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(octicon(icon, 16., muted()))
                    .child(
                        line(12.)
                            .font_weight(FontWeight::MEDIUM)
                            .letter_spacing(px(0.4))
                            .text_color(muted())
                            .child(tr(title).to_uppercase()),
                    ),
            )
            .child(
                line(value_size)
                    .font_weight(FontWeight::BOLD)
                    .letter_spacing(px(-0.36))
                    .text_color(bright())
                    .child(value),
            )
            .child(
                div()
                    .mt_auto()
                    .text_size(px(copy_size::note(12.)))
                    .line_height(px(copy_size::note(12.) * 1.5))
                    .text_color(muted())
                    .child(caption),
            )
    };
    div()
        .flex()
        .gap(px(12.))
        .child(stat(
            "emulation-gamepad-16",
            "settings.stat_games",
            crate::app::i18n().format_number(config.total_files),
            tr_with("settings.stat_games_caption", &[("system", label.into())]),
        ))
        .child(stat(
            "database-16",
            "settings.stat_storage",
            format_bytes(config.total_size_bytes),
            storage_caption,
        ))
        .child(stat(
            "clock-16",
            "settings.stat_last_scan",
            super::format_relative(config.last_scan_at),
            tr("settings.stat_last_scan_caption"),
        ))
        .into_any_element()
}
