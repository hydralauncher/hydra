//! The setup wizard behind Start setup on a console card. The steps: find
//! the emulator (detected, picked, or the download help), the PS3 firmware
//! or the PS1/PS2 BIOS, the ROM folders, the scan and done. The shell: the
//! step body, then the footer with Back, the step dots, Skip and Continue.
//!
//! The RetroArch card's own wizard (find RetroArch, its cores, the ROM
//! folders, the scan, done) runs in the same shell; what differs is in
//! `emulator_setup/retroarch.rs`.
//!
//! The download help is in `emulator_setup/download.rs`. The ROM step
//! starts from the folders the emulator already searches (RPCS3's games
//! folder and games.yml), and a folder added for DuckStation or PCSX2 is
//! written into its settings too.

use std::path::Path;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px, svg,
};
use hydra_emulators::config::{self, EmulatorConfig, RetroArchConfig};
use hydra_emulators::{bios, detect, known, rom_paths, scan};
use serde_json::Value;

use super::SettingsPage;
use super::emulator_detail::{
    firmware_guide_url, pick_executable, pick_folder, set_emulator_executable,
};
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::components::checkbox::checkbox;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame_pinned};
use crate::components::toast;
use crate::nav::NavEvent;
use crate::theme::{self, hex, white};
use crate::ui_thread;

mod download;
mod retroarch;

use retroarch::{retroarch_folder_count, retroarch_preview};

fn t(key: &str) -> SharedString {
    tr(&format!("settings.{key}"))
}

fn tw(key: &str, args: &[(&str, hydra_i18n::Arg)]) -> SharedString {
    tr_with(&format!("settings.{key}"), args)
}

fn tc(key: &str, count: usize, args: &[(&str, hydra_i18n::Arg)]) -> SharedString {
    app::i18n()
        .t_count(&format!("settings.{key}"), count as f64, args)
        .into()
}

/// One ROM folder picked in the wizard.
struct Folder {
    path: String,
    subfolders: bool,
    /// The ROMs the folder holds; None while counting.
    count: Option<usize>,
    /// The newest preview asked for this folder (older answers are dropped).
    request: u64,
}

pub(super) struct Setup {
    anim: ModalAnim,
    system: String,
    steps: Vec<&'static str>,
    index: usize,
    config: EmulatorConfig,
    /// The executable when the wizard opened (restored when it is abandoned).
    opened_executable: Option<String>,
    /// The wizard saved a new executable (an abandoned setup undoes it).
    persisted_executable: bool,
    detecting: bool,
    download_help: bool,
    /// The download help's options and installs.
    download: download::Download,
    /// RetroArch's config (its wizard only).
    retroarch: Option<RetroArchConfig>,
    /// The cores step (RetroArch's wizard).
    cores: retroarch::Cores,
    firmware: Option<bool>,
    /// The folder the firmware check looked in (PS4's modules folder).
    firmware_path: Option<String>,
    firmware_checking: bool,
    bios: Option<bool>,
    bios_detected: Option<String>,
    bios_checking: bool,
    folders: Vec<Folder>,
    requests: u64,
    /// The ROM step was prefilled.
    prefilled: bool,
    /// The title ids RPCS3's games.yml already registers.
    yml_entries: usize,
    scan_started: bool,
    games_added: Option<usize>,
    /// Bumped on every open: answers for an earlier wizard are dropped.
    generation: u64,
}

/// The wizard's steps for the system (RetroArch has its own).
fn steps_for(system: &str) -> Vec<&'static str> {
    match system {
        "retroarch" => retroarch::STEPS.to_vec(),
        "ps3" | "ps4" => vec![
            "find_emulator",
            "firmware",
            "rom_folder",
            "scanning",
            "done",
        ],
        "psp" | "dolphin" => vec!["find_emulator", "rom_folder", "scanning", "done"],
        _ => vec!["find_emulator", "bios", "rom_folder", "scanning", "done"],
    }
}

/// The preferred path when it is a valid executable for the system's
/// emulator, else a detected install.
fn preview_executable(
    system: &str,
    preferred: Option<&str>,
    downloads: std::path::PathBuf,
) -> Option<(String, Option<String>)> {
    let binary = known::known_binary(system)?;
    if let Some(path) = preferred {
        let resolved = detect::find_mac_app_bundle_root(path).unwrap_or_else(|| path.to_string());
        if detect::is_valid_for_binary(&resolved, binary.binary) {
            let version = detect::emulator_version(&resolved, binary);
            return Some((resolved, version));
        }
    }
    detect::detect(
        binary,
        &detect::DetectOptions {
            resolve_version: true,
            include_drive_roots: true,
            download_directories: detect::download_directories(Some(downloads)),
        },
    )
    .map(|found| (found.executable_path, found.detected_version))
}

/// The ROMs a folder holds for the system's emulator.
fn preview_folder(system: &str, path: &str, subfolders: bool) -> usize {
    let Some(binary) = known::known_binary(system) else {
        return 0;
    };
    scan::scan_rom_folder(Path::new(path), binary, subfolders, None, |_| {}).file_count as usize
}

/// $classics-rainbow for the done check's ring (a conic texture).
fn rainbow_ring() -> std::sync::Arc<gpui::RenderImage> {
    thread_local! {
        static CACHE: std::cell::RefCell<crate::gradients::GradientCache> =
            std::cell::RefCell::new(Default::default());
    }
    CACHE.with(|c| c.borrow_mut().rainbow(144, 144))
}

// ---- the shell --------------------------------------------------------------

fn body_title(text: SharedString) -> AnyElement {
    div()
        .text_size(px(20.))
        // weight 600: the renderer has Noto Sans 400, 500 and 700 only
        .font_weight(FontWeight::BOLD)
        .letter_spacing(px(-0.21))
        .text_color(hex(theme::MUTED))
        .child(text)
        .into_any_element()
}

fn body_intro(text: SharedString) -> gpui::Div {
    div()
        .text_size(px(theme::BODY_SIZE))
        .line_height(px(22.))
        .text_color(hex(theme::SUBTLE))
        .child(text)
}

/// The face for `"JetBrains Mono", monospace`: JetBrains Mono isn't
/// bundled, so the platform's default fixed font.
fn mono() -> &'static str {
    theme::monospace()
}

/// `line-height: normal` for [`mono`] at `size`: the face's rounded ascent
/// and descent (Consolas: 1884 and 514 of 2048 units), so an 11px path line
/// is 13px tall, not the app's 1.362.
pub(crate) fn mono_line_height(size: f32) -> f32 {
    (size * 1884.0 / 2048.0).round() + (size * 514.0 / 2048.0).round()
}

/// __row-icon's (background, color): --warn, --found, --neutral
fn row_icon_colors(kind: &str) -> (gpui::Rgba, gpui::Rgba) {
    match kind {
        "warn" => (
            theme::with_alpha(hex(theme::WARNING), 0.18),
            hex(theme::WARNING),
        ),
        "neutral" => (white(0.06), hex(theme::SUBTLE)),
        _ => (white(0.0), hex(0xc0c1c7)),
    }
}

/// __row-icon: the 36px circle
fn row_icon_frame(kind: &str) -> gpui::Div {
    div()
        .size(px(36.))
        .flex_none()
        .rounded_full()
        .bg(row_icon_colors(kind).0)
        .flex()
        .items_center()
        .justify_center()
}

/// __row-icon with its glyph
fn row_icon(kind: &str, glyph: &str, size: f32) -> gpui::Div {
    row_icon_frame(kind).child(
        svg()
            .path(icon(glyph))
            .size(px(size))
            .text_color(row_icon_colors(kind).1),
    )
}

/// __numbered-list with two items
fn numbered(items: [SharedString; 2]) -> AnyElement {
    let item = |n: &str, text: SharedString| {
        div()
            .py(px(8.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .size(px(24.))
                    .flex_none()
                    .rounded_full()
                    .bg(hex(0x323237))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(theme::TINY_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::SUBTLE))
                    .child(n.to_string()),
            )
            .child(
                div()
                    .text_size(px(theme::HINT_SIZE))
                    .line_height(px(18.))
                    .text_color(hex(theme::MUTED))
                    .child(text),
            )
    };
    let [a, b] = items;
    div()
        .p(px(16.))
        .rounded(px(8.))
        .border_1()
        .border_color(white(0.06))
        .bg(hex(theme::BACKGROUND))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(item("1", a))
        .child(item("2", b))
        .into_any_element()
}

/// __alert--neutral: the found / not yet line with Check again
fn status_alert(
    found: bool,
    title: SharedString,
    note: Option<SharedString>,
    action: Option<AnyElement>,
) -> AnyElement {
    div()
        .mt_auto()
        .p(px(16.))
        .rounded(px(8.))
        .border_1()
        .border_color(white(0.06))
        .bg(hex(0x151515))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(if found {
            row_icon("found", "check-circle-fill-14", 16.)
        } else {
            row_icon("neutral", "clock-16", 16.)
        })
        .child(
            // __alert-text: min-width 0, so the note wraps beside the button
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    // __alert-title: 13px, weight 500
                    div()
                        .text_size(px(theme::HINT_SIZE))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hex(theme::MUTED))
                        .child(title),
                )
                .children(note.map(|n| {
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .child(n)
                })),
        )
        .children(action)
        .into_any_element()
}

/// __link-button / __website-link
fn link(
    id: &str,
    glyph: Option<&str>,
    label: SharedString,
    external: bool,
) -> gpui::Stateful<gpui::Div> {
    let group: SharedString = format!("{id}-group").into();
    div()
        .id(SharedString::from(id.to_string()))
        .group(group.clone())
        .flex()
        .items_center()
        .gap(px(4.))
        .cursor_pointer()
        .text_size(px(theme::SMALL_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(hex(theme::BODY))
        .children(glyph.map(|g| {
            svg()
                .path(icon(g))
                .size(px(13.))
                .text_color(hex(theme::BODY))
        }))
        .child(
            div()
                .group_hover(group.clone(), |s| s.underline())
                .child(label),
        )
        .when(external, |d| {
            d.child(
                svg()
                    .path(icon("link-external-12"))
                    .size(px(12.))
                    .text_color(hex(theme::SUBTLE)),
            )
        })
}

/// __hint > __website-link: 13px, weight 600, subtle, muted under the
/// pointer, the glyph (14px) and the external mark (12px) with it, 4px
/// apart. The label ends with an ellipsis when a long folder path would
/// leave the modal.
fn website_link(
    id: &'static str,
    glyph: &'static str,
    label: SharedString,
    external: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .group(id)
        .mt(px(-4.))
        .mb(px(4.))
        .max_w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(4.))
        .cursor_pointer()
        .text_size(px(theme::HINT_SIZE))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(theme::SUBTLE))
        .hover(|s| s.text_color(hex(theme::MUTED)))
        .child(
            svg()
                .path(icon(glyph))
                .size(px(14.))
                .flex_none()
                .text_color(hex(theme::SUBTLE))
                .group_hover(id, |s| s.text_color(hex(theme::MUTED))),
        )
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label),
        )
        .when(external, |d| {
            d.child(
                svg()
                    .path(icon("link-external-12"))
                    .size(px(12.))
                    .flex_none()
                    .text_color(hex(theme::SUBTLE))
                    .group_hover(id, |s| s.text_color(hex(theme::MUTED))),
            )
        })
}

/// __hint: the row a website link sits in (8px above it).
fn hint_row(child: impl IntoElement) -> gpui::Div {
    div()
        .pt(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::SUBTLE))
        .child(child)
}

impl SettingsPage {
    /// Start setup on a console card.
    pub(super) fn open_setup(&mut self, system: &str, cx: &mut Context<Self>) {
        // RetroArch's config, its executable shown like an emulator's
        let retroarch =
            (system == "retroarch").then(|| self.emulation.retroarch.clone().unwrap_or_default());
        let config = match &retroarch {
            Some(ra) => EmulatorConfig {
                executable_path: ra.executable().map(str::to_string),
                detected_version: ra.detected_version.clone(),
                ..EmulatorConfig::empty(system)
            },
            None => self
                .emulation
                .configs
                .get(system)
                .cloned()
                .unwrap_or_else(|| EmulatorConfig::empty(system)),
        };
        // RetroArch looks for an install only when none is set
        let detect = retroarch.is_none() || config.executable_path.is_none();
        let generation = self.emulation.setup.as_ref().map_or(0, |s| s.generation) + 1;
        self.emulation.setup = Some(Setup {
            anim: ModalAnim::opening(),
            system: system.to_string(),
            steps: steps_for(system),
            index: 0,
            opened_executable: config.executable_path.clone(),
            config,
            persisted_executable: false,
            detecting: detect,
            download_help: false,
            download: Default::default(),
            retroarch,
            cores: Default::default(),
            firmware: None,
            firmware_path: None,
            firmware_checking: false,
            bios: None,
            bios_detected: None,
            bios_checking: false,
            folders: Vec::new(),
            requests: 0,
            prefilled: false,
            yml_entries: 0,
            scan_started: false,
            games_added: None,
            generation,
        });
        if detect {
            self.setup_detect(cx);
        }
        cx.notify();
    }

    fn setup_step(&self) -> &'static str {
        self.emulation
            .setup
            .as_ref()
            .and_then(|s| s.steps.get(s.index).copied())
            .unwrap_or("done")
    }

    /// The auto-detect on open (and when the preview refreshes): the
    /// configured executable when still valid, else a detected one.
    fn setup_detect(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_mut() else {
            return;
        };
        s.detecting = true;
        let (system, preferred, generation) = (
            s.system.clone(),
            s.config.executable_path.clone(),
            s.generation,
        );
        // read on this thread: the app core lives on the UI thread
        let downloads = crate::pages::recompilation::downloads_path();
        let weak = cx.entity().downgrade();
        if system == "retroarch" {
            // RetroArch: a found install fills an empty one
            let user_data = hydra_db::paths::native_user_data().unwrap_or_default();
            ui_thread::spawn(
                "retroarch-setup-detect",
                move || retroarch_preview(None, &downloads, &user_data),
                move |found, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        let Some(s) = page.emulation.setup.as_mut() else {
                            return;
                        };
                        if s.generation != generation {
                            return;
                        }
                        s.detecting = false;
                        if let Some((path, version)) = found
                            && s.config.executable_path.is_none()
                        {
                            s.config.executable_path = Some(path);
                            s.config.detected_version = version;
                        }
                        cx.notify();
                    });
                },
            );
            return;
        }
        ui_thread::spawn(
            "emulator-setup-detect",
            move || preview_executable(&system, preferred.as_deref(), downloads),
            move |found, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(s) = page.emulation.setup.as_mut() else {
                        return;
                    };
                    if s.generation != generation {
                        return;
                    }
                    s.detecting = false;
                    s.config.executable_path = found.as_ref().map(|f| f.0.clone());
                    s.config.detected_version = found.and_then(|f| f.1);
                    cx.notify();
                });
            },
        );
    }

    fn setup_browse_executable(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_ref() else {
            return;
        };
        let (system, current, generation) = (
            s.system.clone(),
            s.config.executable_path.clone(),
            s.generation,
        );
        let downloads = crate::pages::recompilation::downloads_path();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-setup-browse",
            move || {
                let picked = pick_executable(current.as_deref())?;
                let picked = picked.to_string_lossy().into_owned();
                if system == "retroarch" {
                    let user_data = hydra_db::paths::native_user_data().unwrap_or_default();
                    return Some(retroarch_preview(Some(&picked), &downloads, &user_data));
                }
                Some(
                    preview_executable(&system, Some(&picked), downloads).filter(|(path, _)| {
                        // the picked file itself, not another detected install
                        Path::new(path) == Path::new(&picked)
                            || detect::find_mac_app_bundle_root(&picked).as_deref() == Some(path)
                    }),
                )
            },
            move |picked, cx| {
                let Some(found) = picked else { return };
                let _ = weak.update(cx, |page, cx| {
                    let Some(s) = page.emulation.setup.as_mut() else {
                        return;
                    };
                    if s.generation != generation {
                        return;
                    }
                    match found {
                        Some((path, version)) => {
                            s.config.executable_path = Some(path);
                            s.config.detected_version = version;
                        }
                        None => toast::error(t("emulator_invalid_executable"), cx),
                    }
                    cx.notify();
                });
            },
        );
    }

    fn setup_check_firmware(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_mut() else {
            return;
        };
        s.firmware_checking = true;
        let (system, exe, generation) = (
            s.system.clone(),
            s.config.executable_path.clone(),
            s.generation,
        );
        let weak = cx.entity().downgrade();
        cx.notify();
        ui_thread::spawn(
            "emulator-setup-firmware",
            move || bios::firmware_status(&system, exe.as_deref()),
            move |(installed, path), cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(s) = page.emulation.setup.as_mut() else {
                        return;
                    };
                    if s.generation != generation {
                        return;
                    }
                    s.firmware_checking = false;
                    s.firmware = Some(installed);
                    s.firmware_path = path;
                    cx.notify();
                });
            },
        );
    }

    /// The BIOS check: a detected folder is remembered as the BIOS path.
    fn setup_check_bios(&mut self, override_path: Option<String>, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_mut() else {
            return;
        };
        s.bios_checking = true;
        let manual = override_path.or(s.config.bios_path.clone());
        let (system, exe, generation) = (
            s.system.clone(),
            s.config.executable_path.clone(),
            s.generation,
        );
        let db = app::db();
        let weak = cx.entity().downgrade();
        cx.notify();
        ui_thread::spawn(
            "emulator-setup-bios",
            move || {
                let found = bios::installed_bios_dir(&system, exe.as_deref(), manual.as_deref());
                if let Some(found) = &found
                    && manual.as_deref() != Some(found.as_str())
                {
                    let found = found.clone();
                    config::update_emulator_config(&db, &system, |mut c| {
                        c.bios_path = Some(found);
                        c
                    });
                }
                found
            },
            move |found, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(s) = page.emulation.setup.as_mut() else {
                        return;
                    };
                    if s.generation != generation {
                        return;
                    }
                    s.bios_checking = false;
                    s.bios = Some(found.is_some());
                    if let Some(found) = &found {
                        s.config.bios_path = Some(found.clone());
                    }
                    s.bios_detected = found;
                    cx.notify();
                });
            },
        );
    }

    /// A picked BIOS folder is saved, then the check runs again.
    fn setup_pick_bios(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_ref() else {
            return;
        };
        let (system, current) = (s.system.clone(), s.config.bios_path.clone());
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-setup-pick-bios",
            move || {
                let picked = pick_folder(current.as_deref())?;
                let resolved = picked
                    .is_dir()
                    .then(|| picked.to_string_lossy().into_owned());
                Some(
                    config::update_emulator_config(&db, &system, |mut c| {
                        c.bios_path = resolved.clone();
                        c
                    })
                    .bios_path,
                )
            },
            move |next, cx| {
                let Some(next) = next else { return };
                let _ = weak.update(cx, |page, cx| {
                    if let Some(s) = page.emulation.setup.as_mut() {
                        s.config.bios_path = next.clone();
                    }
                    page.setup_check_bios(next, cx);
                });
            },
        );
    }

    /// The ROM count for the folder at `index`.
    fn setup_preview_folder(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_mut() else {
            return;
        };
        s.requests += 1;
        let request = s.requests;
        let Some(folder) = s.folders.get_mut(index) else {
            return;
        };
        folder.count = None;
        folder.request = request;
        let (system, path, subfolders, generation) = (
            s.system.clone(),
            folder.path.clone(),
            folder.subfolders,
            s.generation,
        );
        let weak = cx.entity().downgrade();
        cx.notify();
        ui_thread::spawn(
            "emulator-setup-preview-folder",
            move || {
                if system == "retroarch" {
                    retroarch_folder_count(&path, subfolders)
                } else {
                    preview_folder(&system, &path, subfolders)
                }
            },
            move |count, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(s) = page.emulation.setup.as_mut() else {
                        return;
                    };
                    if s.generation != generation {
                        return;
                    }
                    if let Some(folder) = s.folders.iter_mut().find(|f| f.request == request) {
                        folder.count = Some(count);
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Adds or changes a folder: `index` None adds one.
    fn setup_pick_folder(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_ref() else {
            return;
        };
        let current = index.and_then(|i| s.folders.get(i)).map(|f| f.path.clone());
        let generation = s.generation;
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-setup-pick-folder",
            move || pick_folder(current.as_deref()).map(|p| p.to_string_lossy().into_owned()),
            move |picked, cx| {
                let Some(path) = picked else { return };
                let _ = weak.update(cx, |page, cx| {
                    let Some(s) = page.emulation.setup.as_mut() else {
                        return;
                    };
                    if s.generation != generation {
                        return;
                    }
                    // the same folder twice keeps one
                    if s.folders
                        .iter()
                        .enumerate()
                        .any(|(i, f)| f.path == path && Some(i) != index)
                    {
                        return;
                    }
                    let at = match index.filter(|i| *i < s.folders.len()) {
                        Some(i) => {
                            s.folders[i].path = path;
                            i
                        }
                        None => {
                            // a new folder: DuckStation and PCSX2 search it too
                            if s.system == "ps1" || s.system == "ps2" {
                                let (system, folder) = (s.system.clone(), path.clone());
                                let db = app::db();
                                ui_thread::spawn(
                                    "emulator-add-rom-path",
                                    move || {
                                        let config = config::get_emulator_config(&db, &system);
                                        rom_paths::add_recursive_path(
                                            &system,
                                            config.executable_path.as_deref(),
                                            &folder,
                                        )
                                    },
                                    |_, _| {},
                                );
                            }
                            s.folders.push(Folder {
                                path,
                                subfolders: true,
                                count: None,
                                request: 0,
                            });
                            s.folders.len() - 1
                        }
                    };
                    page.setup_preview_folder(at, cx);
                });
            },
        );
    }

    /// The ROM step's prefill: RPCS3's games folder (and the games.yml
    /// count), the folders DuckStation / PCSX2 already search, or
    /// shadPS4's game folders.
    fn setup_prefill_folders(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_mut() else {
            return;
        };
        s.prefilled = true;
        let (system, generation) = (s.system.clone(), s.generation);
        if !matches!(system.as_str(), "ps1" | "ps2" | "ps3" | "ps4") {
            return;
        }
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-setup-prefill",
            move || {
                let config = config::get_emulator_config(&db, &system);
                let exe = config.executable_path.as_deref();
                if system == "ps3" {
                    let sources = rom_paths::rpcs3_default_sources(exe);
                    let folders = sources
                        .games_dir
                        .map(|dir| vec![dir.to_string_lossy().into_owned()])
                        .unwrap_or_default();
                    (Some(sources.games_yml_entries.len()), folders)
                } else {
                    (None, rom_paths::emulator_rom_paths(&system, exe))
                }
            },
            move |(yml_entries, paths), cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(s) = page.emulation.setup.as_mut() else {
                        return;
                    };
                    if s.generation != generation {
                        return;
                    }
                    if let Some(count) = yml_entries {
                        s.yml_entries = count;
                    }
                    // a folder picked meanwhile wins
                    if !s.folders.is_empty() || paths.is_empty() {
                        cx.notify();
                        return;
                    }
                    s.folders = paths
                        .into_iter()
                        .map(|path| Folder {
                            path,
                            subfolders: true,
                            count: None,
                            request: 0,
                        })
                        .collect();
                    for index in 0..s.folders.len() {
                        page.setup_preview_folder(index, cx);
                    }
                });
            },
        );
    }

    fn setup_go(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_mut() else {
            return;
        };
        s.index = index.min(s.steps.len().saturating_sub(1));
        let step = s.steps[s.index];
        match step {
            // the firmware and BIOS steps probe each time they show (back to
            // the step, or on to it again)
            "firmware" => self.setup_check_firmware(cx),
            "bios" => self.setup_check_bios(None, cx),
            "rom_folder" if !s.prefilled && s.folders.is_empty() => self.setup_prefill_folders(cx),
            // one scan of a kind at a time (an emulator's, RetroArch's): with
            // another of this kind running, the step waits for it (render
            // starts this one once it settles); the other kind's runs beside
            "scanning"
                if !s.scan_started
                    && !crate::services::classics_scan::is_active_kind(
                        s.system == "retroarch",
                        cx,
                    ) =>
            {
                s.scan_started = true;
                let folders: Vec<(String, bool)> = s
                    .folders
                    .iter()
                    .map(|f| (f.path.clone(), f.subfolders))
                    .collect();
                let system = s.system.clone();
                crate::services::classics_scan::start(&system, folders, false, cx);
            }
            "done" => {
                // the setup_emulator_success toast as done shows
                let name = known::known_binary(&s.system)
                    .map(|b| known::binary_label(b.binary))
                    .unwrap_or(retroarch::LABEL)
                    .to_string();
                let added = s.games_added.unwrap_or(0);
                toast::show(
                    toast::Kind::Success,
                    tw("setup_emulator_success", &[("name", name.into())]),
                    (added > 0).then(|| tc("setup_emulator_games_added", added, &[])),
                    toast::DEFAULT_MS,
                    cx,
                );
            }
            _ => {}
        }
        cx.notify();
    }

    /// Continue: the find step saves the executable first.
    fn setup_continue(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_ref() else {
            return;
        };
        let next = s.index + 1;
        if self.setup_step() != "find_emulator" {
            self.setup_go(next, cx);
            return;
        }
        let Some(path) = s.config.executable_path.clone() else {
            return;
        };
        let changed = Some(&path) != s.opened_executable.as_ref();
        let (system, generation) = (s.system.clone(), s.generation);
        let db = app::db();
        let weak = cx.entity().downgrade();
        if system == "retroarch" {
            // RetroArch's executable is saved, only a new one
            if !changed {
                self.setup_go(next, cx);
                return;
            }
            let user_data = hydra_db::paths::native_user_data().unwrap_or_default();
            ui_thread::spawn(
                "retroarch-setup-save-executable",
                move || hydra_emulators::retroarch::set_executable(&db, Some(&path), &user_data),
                move |saved, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        let Some(s) = page.emulation.setup.as_mut() else {
                            return;
                        };
                        if s.generation != generation {
                            return;
                        }
                        match saved {
                            Some(next_config) => {
                                s.config.executable_path = next_config.executable_path.clone();
                                s.config.detected_version = next_config.detected_version.clone();
                                s.retroarch = Some(next_config);
                                s.persisted_executable = true;
                                page.setup_go(next, cx);
                            }
                            None => {
                                toast::error(t("emulator_invalid_executable"), cx);
                                cx.notify();
                            }
                        }
                    });
                },
            );
            return;
        }
        ui_thread::spawn(
            "emulator-setup-save-executable",
            move || {
                set_emulator_executable(&db, &system, &path)
                    .then(|| config::get_emulator_config(&db, &system))
            },
            move |saved, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(s) = page.emulation.setup.as_mut() else {
                        return;
                    };
                    if s.generation != generation {
                        return;
                    }
                    match saved {
                        Some(config) => {
                            s.config = config;
                            s.persisted_executable = changed;
                            page.setup_go(next, cx);
                        }
                        None => {
                            s.config.executable_path = None;
                            s.config.detected_version = None;
                            toast::error(t("emulator_invalid_executable"), cx);
                            cx.notify();
                        }
                    }
                });
            },
        );
    }

    fn setup_back(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_ref() else {
            return;
        };
        let previous = s.index.saturating_sub(1);
        let to_find = s.steps.get(previous) == Some(&"find_emulator") && s.system != "retroarch";
        self.setup_go(previous, cx);
        if to_find {
            self.setup_detect(cx);
        }
    }

    /// Skip: past the firmware / BIOS, or from the ROM folders to done.
    fn setup_skip(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_ref() else {
            return;
        };
        match self.setup_step() {
            "rom_folder" => {
                let done = s.steps.iter().position(|k| *k == "done").unwrap_or(s.index);
                self.setup_go(done, cx);
            }
            _ => {
                let next = s.index + 1;
                self.setup_go(next, cx);
            }
        }
    }

    /// Close: an abandoned wizard (before the scan) puts the executable
    /// back; the grid reloads.
    pub(super) fn close_setup(&mut self, cx: &mut Context<Self>) {
        let step = self.setup_step();
        let Some(s) = self.emulation.setup.as_mut() else {
            return;
        };
        s.anim.close();
        if s.persisted_executable && step != "scanning" && step != "done" {
            s.persisted_executable = false;
            let (system, opened) = (s.system.clone(), s.opened_executable.clone());
            let db = app::db();
            let user_data = hydra_db::paths::native_user_data().unwrap_or_default();
            ui_thread::spawn(
                "emulator-setup-revert",
                move || {
                    if system == "retroarch" {
                        hydra_emulators::retroarch::set_executable(
                            &db,
                            opened.as_deref(),
                            &user_data,
                        );
                        return;
                    }
                    // the old executable with its own version probed again,
                    // or none with no version
                    match opened {
                        Some(path) => {
                            super::emulator_detail::set_emulator_executable(&db, &system, &path);
                        }
                        None => {
                            config::update_emulator_config(&db, &system, |c| EmulatorConfig {
                                executable_path: None,
                                detected_version: None,
                                detected_at: None,
                                ..c
                            });
                        }
                    }
                },
                |_, _| {},
            );
        }
        self.refresh_emulation(cx);
        cx.notify();
    }

    /// Done: the Classics library on this emulator's platforms.
    fn setup_browse_library(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_ref() else {
            return;
        };
        let system = s.system.clone();
        self.close_setup(cx);
        let platforms: Vec<String> = {
            let mut set = std::collections::BTreeSet::new();
            for game in app::db()
                .values::<Value>(hydra_db::keys::GAMES)
                .unwrap_or_default()
            {
                if game.get("isDeleted").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                let platform = game.get("platform").and_then(Value::as_str);
                let shop = game.get("shop").and_then(Value::as_str).unwrap_or_default();
                if known::is_classics_game_for(platform, shop, &system)
                    && let Some(p) = platform
                {
                    set.insert(p.to_string());
                }
            }
            set.into_iter().collect()
        };
        app::storage_set("library-category", "classics");
        app::storage_set(
            "library-platforms",
            &serde_json::to_string(&platforms).unwrap_or_default(),
        );
        cx.emit(NavEvent::Navigate("/library".into()));
    }

    /// `HYDRA_DEV_EMULATOR_SETUP=<system>[:download|:<step>]` opens a wizard
    /// once the Emulation tab has loaded (on the download help, or on a step,
    /// which runs that step's checks), for screenshots. `:scanning` scans the
    /// folders the ROM step would prefill.
    pub(super) fn dev_open_setup(&mut self, cx: &mut Context<Self>) {
        static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let Ok(value) = std::env::var("HYDRA_DEV_EMULATOR_SETUP") else {
            return;
        };
        if DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let (system, at) = value.split_once(':').unwrap_or((value.as_str(), ""));
        self.open_setup(system, cx);
        match at {
            "" => {}
            "download" => self.setup_show_download(cx),
            step => {
                if step == "scanning"
                    && let Some(s) = self.emulation.setup.as_mut()
                {
                    let exe = s.config.executable_path.clone();
                    s.prefilled = true;
                    s.folders = rom_paths::emulator_rom_paths(&s.system, exe.as_deref())
                        .into_iter()
                        .map(|path| Folder {
                            path,
                            subfolders: true,
                            count: Some(0),
                            request: 0,
                        })
                        .collect();
                }
                if let Some(index) = self
                    .emulation
                    .setup
                    .as_ref()
                    .and_then(|s| s.steps.iter().position(|k| *k == step))
                {
                    self.setup_go(index, cx);
                }
            }
        }
    }

    /// Manage: the emulator's page.
    fn setup_manage(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_ref() else {
            return;
        };
        let system = s.system.clone();
        self.close_setup(cx);
        self.open_detail(&system, cx);
    }

    // ---- render ---------------------------------------------------------------

    pub(super) fn render_setup(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self
            .emulation
            .setup
            .as_ref()
            .is_some_and(|s| s.anim.done(now))
        {
            self.emulation.setup = None;
        }
        let step = self.setup_step();
        // the scan's outcome moves the wizard on (games added, Continue)
        if step == "scanning"
            && let Some(s) = self.emulation.setup.as_mut()
            && s.games_added.is_none()
            && let Some(matched) = crate::services::classics_scan::finished(&s.system, cx)
        {
            s.games_added = Some(matched);
        }
        // RetroArch's scan failed: the error toast, back to the ROM folders
        if step == "scanning"
            && let Some(s) = self.emulation.setup.as_mut()
            && s.system == "retroarch"
            && s.scan_started
            && let Some(message) = crate::services::classics_scan::take_error(&s.system, cx)
        {
            s.scan_started = false;
            crate::components::toast::error(message, cx);
            if let Some(index) = s.steps.iter().position(|k| *k == "rom_folder") {
                s.index = index;
            }
        }
        let s = self.emulation.setup.as_ref()?;
        if s.anim.running(now) {
            window.request_animation_frame();
        }
        let system = s.system.clone();
        // RetroArch's wizard says RetroArch everywhere
        let short: SharedString = if system == "retroarch" {
            retroarch::LABEL.into()
        } else {
            system.to_uppercase().into()
        };
        let label = known::system_label(&system);
        let name = known::known_binary(&system)
            .map(|b| known::binary_label(b.binary))
            .unwrap_or(retroarch::LABEL)
            .to_string();
        let body = match (step, s.download_help) {
            ("find_emulator", false) => self.setup_find_step(&name, cx),
            ("find_emulator", true) => self.setup_download_step(&name, now, window, cx),
            ("firmware", _) => self.setup_firmware_step(&short, cx),
            ("cores", _) => self.setup_cores_step(window, cx),
            ("bios", _) => self.setup_bios_step(&short, cx),
            ("rom_folder", _) => self.setup_rom_step(&short, cx),
            ("scanning", _) if !s.scan_started => {
                // another scan of this kind holds the importer: its
                // indicator, then this wizard's scan as soon as it settles
                window.request_animation_frame();
                let retroarch = system == "retroarch";
                if !crate::services::classics_scan::is_active_kind(retroarch, cx) {
                    let index = s.index;
                    cx.defer_in(window, move |page, _, cx| {
                        if page
                            .emulation
                            .setup
                            .as_ref()
                            .is_some_and(|s| !s.scan_started && s.index == index)
                        {
                            page.setup_go(index, cx);
                        }
                    });
                }
                crate::services::classics_scan::indicator(retroarch, window, cx)
                    .unwrap_or_else(|| div().into_any_element())
            }
            ("scanning", _) => crate::services::classics_scan::embedded(&system, now, cx)
                .unwrap_or_else(|| div().into_any_element()),
            _ => self.setup_done_step(label, cx),
        };
        let footer = self.setup_footer(step, cx);
        // .setup-modal is width 100% up to 560px of a modal that fits its
        // content (400px at least with its 16px sides): most intros fill the
        // 560px, while PS3's firmware step, the scan (its one-line intro)
        // and the done step (its body stops at 440px) are narrower
        let content = div()
            .max_w(px(560.))
            .min_w(px(366.))
            .min_h(px(480.))
            .flex()
            .flex_col()
            .child(div().flex_1().flex().flex_col().gap(px(16.)).child(body))
            .child(footer)
            .into_any_element();
        let s = self.emulation.setup.as_ref()?;
        let weak = cx.entity().downgrade();
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            modal_frame_pinned(
                "emulator-setup",
                ModalSpec {
                    title: tw("setup_modal_title", &[("system", label.into())]),
                    description: None,
                    large: false,
                    no_padding: false,
                    count: None,
                },
                &s.anim,
                now,
                content,
                move |_, cx| {
                    let _ = weak.update(cx, |page, cx| page.close_setup(cx));
                },
            ),
        ))
    }

    fn setup_footer(&self, step: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let Some(s) = self.emulation.setup.as_ref() else {
            return div().into_any_element();
        };
        let bar = || {
            div()
                .mt(px(24.))
                .pt(px(16.))
                .pb(px(4.))
                .border_t_1()
                .border_color(white(0.06))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.))
        };
        let side = || div().flex_1().flex().items_center().gap(px(8.));
        if s.download_help {
            // the download help's own footer: Back and I've installed it
            return bar()
                .child(
                    side().child(
                        button("setup-download-back", ButtonTheme::Outline)
                            .label(t("setup_back"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                if let Some(s) = page.emulation.setup.as_mut() {
                                    s.download_help = false;
                                }
                                cx.notify();
                            })),
                    ),
                )
                .child(
                    side().justify_end().child(
                        button("setup-download-ready", ButtonTheme::Primary)
                            .label(t("setup_download_ready"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.setup_download_ready(cx)
                            })),
                    ),
                )
                .into_any_element();
        }
        let scan_done = s.games_added.is_some();
        let is_retroarch = s.system == "retroarch";
        // shadPS4's modules are optional, any answer will do
        let firmware_ok = if s.system == "ps4" {
            s.firmware.is_some()
        } else {
            s.firmware == Some(true)
        };
        let continue_disabled = match step {
            // RetroArch's wizard waits only for a path
            "find_emulator" if is_retroarch => s.config.executable_path.is_none(),
            "find_emulator" => s.detecting || s.config.executable_path.is_none(),
            "firmware" => !firmware_ok,
            "bios" => s.bios != Some(true),
            "cores" => !retroarch::all_cores_installed(s.retroarch.as_ref()),
            "rom_folder" if is_retroarch => s.folders.is_empty(),
            "rom_folder" => s.folders.is_empty() || s.folders.iter().any(|f| f.count.is_none()),
            "scanning" => !scan_done,
            _ => true,
        };
        let show_back = s.index > 0 && step != "scanning" && step != "done";
        let show_skip = step == "rom_folder"
            || step == "cores"
            || (step == "bios" && s.bios != Some(true))
            || (step == "firmware" && !firmware_ok);
        let leading = if step == "scanning" && !scan_done {
            Some(
                button("setup-cancel-scan", ButtonTheme::Outline)
                    .label(t("setup_cancel_scan"))
                    .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                        if let Some(s) = page.emulation.setup.as_ref() {
                            crate::services::classics_scan::cancel(&s.system.clone(), cx);
                        }
                        page.close_setup(cx);
                    }))
                    .into_any_element(),
            )
        } else if show_back {
            Some(
                button("setup-back", ButtonTheme::Outline)
                    .label(t("setup_back"))
                    .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| page.setup_back(cx)))
                    .into_any_element(),
            )
        } else {
            None
        };
        // __dots: 24x4px, #c0c1c7 up to the step, #424244 after
        let dots = div()
            .flex()
            .flex_none()
            .gap(px(8.))
            .children((0..s.steps.len()).map(|i| {
                div()
                    .w(px(24.))
                    .h(px(4.))
                    .rounded_full()
                    .bg(hex(if i <= s.index { 0xc0c1c7 } else { 0x424244 }))
            }));
        bar()
            .child(side().children(leading))
            .child(dots)
            .child(
                side()
                    .justify_end()
                    .when(show_skip, |d| {
                        d.child(
                            button("setup-skip", ButtonTheme::Outline)
                                .label(t("setup_skip"))
                                .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                    page.setup_skip(cx)
                                })),
                        )
                    })
                    .when(step != "done", |d| {
                        d.child(
                            button("setup-continue", ButtonTheme::Primary)
                                .label(t("setup_continue"))
                                .disabled(continue_disabled)
                                .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                                    if !continue_disabled {
                                        page.setup_continue(cx);
                                    }
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    fn setup_find_step(&self, name: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some(s) = self.emulation.setup.as_ref() else {
            return div().into_any_element();
        };
        let found = s.config.executable_path.is_some();
        let n = || [("name", hydra_i18n::Arg::from(name.to_string()))];
        let (kind, glyph, size) = if s.detecting || !found {
            (
                "warn",
                if s.detecting { "sync-16" } else { "alert-16" },
                18.,
            )
        } else {
            ("found", "check-circle-fill-18", 20.)
        };
        let title = if s.detecting {
            tw("setup_emulator_detecting", &n())
        } else if found {
            tw("setup_emulator_found", &n())
        } else {
            tw("setup_emulator_not_found", &n())
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(body_title(tw("setup_step_find_emulator", &n())))
            .child(body_intro(tw("setup_step_find_intro", &n())))
            // __row-card
            .child(
                div()
                    .px(px(20.))
                    .py(px(16.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(white(0.06))
                    .bg(hex(theme::BACKGROUND))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(row_icon(kind, glyph, size))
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
                                    .items_baseline()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(theme::BODY_SIZE))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(title),
                                    )
                                    .children(s.config.detected_version.clone().map(|v| {
                                        div()
                                            .font_family(mono())
                                            .text_size(px(theme::TINY_SIZE))
                                            .line_height(px(mono_line_height(theme::TINY_SIZE)))
                                            .text_color(hex(theme::SUBTLE))
                                            .child(format!("v{v}"))
                                    })),
                            )
                            .child(
                                div()
                                    .font_family(mono())
                                    .text_size(px(theme::TINY_SIZE))
                                    .line_height(px(mono_line_height(theme::TINY_SIZE)))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(
                                        s.config
                                            .executable_path
                                            .clone()
                                            .map(SharedString::from)
                                            .unwrap_or_else(|| t("setup_emulator_not_found_hint")),
                                    ),
                            ),
                    ),
            )
            // __hint: browse manually, or the download help
            .child(
                div()
                    .pt(px(8.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(t("setup_browse_manually_q"))
                            .child(
                                link("setup-browse", None, t("setup_browse_manually"), false)
                                    .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                        page.setup_browse_executable(cx)
                                    })),
                            ),
                    )
                    .child(
                        link(
                            "setup-no-emulator",
                            Some("download-16"),
                            tw("setup_no_emulator_q", &n()),
                            false,
                        )
                        .on_click(cx.listener(
                            |page: &mut SettingsPage, _, _, cx| page.setup_show_download(cx),
                        )),
                    ),
            )
            .into_any_element()
    }

    /// The firmware step (PS4: the optional firmware modules, their folder)
    fn setup_firmware_step(&self, short: &SharedString, cx: &mut Context<Self>) -> AnyElement {
        let Some(s) = self.emulation.setup.as_ref() else {
            return div().into_any_element();
        };
        let sys = || [("system", hydra_i18n::Arg::from(short.to_string()))];
        let ps4 = s.system == "ps4";
        // the copy's keys: setup_firmware_ps4_* for PS4
        let copy = |name: &str| {
            if ps4 {
                t(&format!("setup_firmware_ps4_{name}"))
            } else {
                t(&format!("setup_firmware_{name}"))
            }
        };
        let url = firmware_guide_url(&s.system, app::i18n().language());
        let alert = s.firmware.map(|installed| {
            status_alert(
                installed,
                if installed {
                    t("setup_firmware_found")
                } else if ps4 {
                    t("setup_firmware_ps4_not_found")
                } else {
                    t("setup_firmware_not_yet")
                },
                Some(if installed {
                    copy("found_note")
                } else {
                    copy("recheck_note")
                }),
                (!installed).then(|| {
                    button("setup-firmware-check", ButtonTheme::Primary)
                        .glyph("sync-14", 14.)
                        .label(t("setup_firmware_check_again"))
                        .disabled(s.firmware_checking)
                        .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                            page.setup_check_firmware(cx)
                        }))
                        .into_any_element()
                }),
            )
        });
        div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(body_title(if ps4 {
                t("setup_firmware_ps4_title")
            } else {
                tw("setup_step_firmware", &sys())
            }))
            .child(
                div()
                    .child(body_intro(copy("intro_1")))
                    .child(body_intro(copy("intro_2"))),
            )
            .child(numbered([copy("step_1"), copy("step_2")]))
            // the modules folder, opened (made when missing)
            .children(s.firmware_path.clone().filter(|_| ps4).map(|folder| {
                hint_row(
                    website_link(
                        "setup-firmware-folder",
                        "file-directory-14",
                        folder.clone().into(),
                        false,
                    )
                    .on_click(move |_, _, _| {
                        let folder = folder.clone();
                        std::thread::spawn(move || hydra_launch::open_folder(&folder));
                    }),
                )
            }))
            .child(hint_row(
                website_link("setup-firmware-guide", "globe", copy("guide"), true)
                    .on_click(move |_, _, _| crate::services::checkout::open_external(&url)),
            ))
            .children(alert)
            .into_any_element()
    }

    fn setup_bios_step(&self, short: &SharedString, cx: &mut Context<Self>) -> AnyElement {
        let Some(s) = self.emulation.setup.as_ref() else {
            return div().into_any_element();
        };
        let sys = || [("system", hydra_i18n::Arg::from(short.to_string()))];
        let step_two = if s.system == "ps1" {
            t("setup_bios_step_2_ps1")
        } else {
            t("setup_bios_step_2_ps2")
        };
        let shown = s.bios_detected.clone().or(s.config.bios_path.clone());
        let alert = s.bios.map(|installed| {
            status_alert(
                installed,
                if installed {
                    t("setup_bios_found")
                } else {
                    t("setup_bios_not_yet")
                },
                None,
                (!installed).then(|| {
                    button("setup-bios-check", ButtonTheme::Primary)
                        .glyph("sync-14", 14.)
                        .label(t("setup_bios_check_again"))
                        .disabled(s.bios_checking)
                        .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                            page.setup_check_bios(None, cx)
                        }))
                        .into_any_element()
                }),
            )
        });
        div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(body_title(tw("setup_step_bios", &sys())))
            .child(
                div()
                    .child(body_intro(tw("setup_bios_intro_1", &sys())))
                    .child(body_intro(t("setup_bios_intro_2"))),
            )
            .child(numbered([t("setup_bios_step_1"), step_two]))
            // __bios-picker
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(theme::border())
                            .bg(hex(theme::BACKGROUND))
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(if shown.is_some() {
                                theme::MUTED
                            } else {
                                theme::SUBTLE
                            }))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(
                                shown
                                    .map(SharedString::from)
                                    .unwrap_or_else(|| t("bios_folder_none")),
                            ),
                    )
                    .child(
                        button("setup-bios-folder", ButtonTheme::Outline)
                            .glyph("file-directory-14", 14.)
                            .label(t("setup_bios_select_folder"))
                            .disabled(s.bios_checking)
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.setup_pick_bios(cx)
                            })),
                    ),
            )
            .when(s.bios == Some(false), |d| {
                d.child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .line_height(px(17.))
                        .text_color(hex(theme::SUBTLE))
                        .child(t("setup_bios_recheck_note")),
                )
            })
            .children(alert)
            .into_any_element()
    }

    fn setup_rom_step(&self, short: &SharedString, cx: &mut Context<Self>) -> AnyElement {
        let Some(s) = self.emulation.setup.as_ref() else {
            return div().into_any_element();
        };
        let sys = || [("system", hydra_i18n::Arg::from(short.to_string()))];
        // __rom-card: the folder (or the empty prompt), Browse, the subfolder toggle
        let rom_card = |top: AnyElement, subfolder: AnyElement| {
            div()
                .p(px(16.))
                .rounded(px(8.))
                .border_1()
                .border_color(white(0.06))
                .bg(hex(theme::BACKGROUND))
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(top)
                .child(subfolder)
        };
        // __rom-card-subfolder: the checkbox, and its hint under it (26px in)
        let subfolder_block = |toggle: AnyElement| {
            div().flex().flex_col().gap(px(2.)).child(toggle).child(
                div()
                    .pl(px(26.))
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .child(t("setup_rom_subfolder_hint")),
            )
        };
        let text = |title: SharedString, subtitle: Option<SharedString>| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(theme::BODY_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::MUTED))
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(title),
                )
                .children(subtitle.map(|st| {
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .child(st)
                }))
        };
        let mut cards: Vec<AnyElement> = Vec::new();
        if s.folders.is_empty() {
            cards.push(
                rom_card(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(text(
                            t("setup_rom_none_yet"),
                            Some(tw("setup_rom_choose_hint", &sys())),
                        ))
                        .child(
                            button("setup-rom-browse", ButtonTheme::Primary)
                                .glyph("file-directory-14", 14.)
                                .label(t("setup_rom_browse"))
                                .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                    page.setup_pick_folder(None, cx)
                                })),
                        )
                        .into_any_element(),
                    // --disabled: the whole block at 0.45
                    subfolder_block(
                        div()
                            .flex()
                            .child(checkbox(
                                "setup-rom-sub-empty",
                                false,
                                t("scan_subfolders"),
                                true,
                            ))
                            .into_any_element(),
                    )
                    .opacity(0.45)
                    .into_any_element(),
                )
                .into_any_element(),
            );
        }
        let many = s.folders.len() > 1;
        for (index, folder) in s.folders.iter().enumerate() {
            let subtitle = folder.count.map(|count| {
                tc(
                    "setup_rom_files_found",
                    count,
                    &[
                        ("count", (count as f64).into()),
                        ("system", short.to_string().into()),
                    ],
                )
            });
            let checked = folder.subfolders;
            cards.push(
                rom_card(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(text(folder.path.clone().into(), subtitle))
                        .child(
                            button(("setup-rom-change", index), ButtonTheme::Primary)
                                .glyph("file-directory-14", 14.)
                                .label(t("setup_rom_browse"))
                                .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                                    page.setup_pick_folder(Some(index), cx)
                                })),
                        )
                        .when(many, |d| {
                            d.child(
                                div()
                                    .id(("setup-rom-remove", index))
                                    .px(px(16.))
                                    .py(px(8.))
                                    .rounded(px(8.))
                                    .cursor_pointer()
                                    .text_color(hex(theme::SUBTLE))
                                    .hover(|st| st.text_color(hex(theme::MUTED)))
                                    .on_click(cx.listener(
                                        move |page: &mut SettingsPage, _, _, cx| {
                                            if let Some(s) = page.emulation.setup.as_mut()
                                                && index < s.folders.len()
                                            {
                                                s.folders.remove(index);
                                            }
                                            cx.notify();
                                        },
                                    ))
                                    .child(
                                        svg()
                                            .path(icon("x-14"))
                                            .size(px(14.))
                                            .text_color(hex(theme::SUBTLE)),
                                    ),
                            )
                        })
                        .into_any_element(),
                    subfolder_block(
                        // the checkbox field takes the press, not its hint
                        div()
                            .flex()
                            .child(
                                checkbox(
                                    SharedString::from(format!("setup-rom-sub-{index}")),
                                    checked,
                                    t("scan_subfolders"),
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |page: &mut SettingsPage, _, _, cx| {
                                        if let Some(folder) = page
                                            .emulation
                                            .setup
                                            .as_mut()
                                            .and_then(|s| s.folders.get_mut(index))
                                        {
                                            folder.subfolders = !folder.subfolders;
                                        }
                                        page.setup_preview_folder(index, cx);
                                    },
                                )),
                            )
                            .into_any_element(),
                    )
                    .into_any_element(),
                )
                .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(body_title(tw("setup_step_rom_folder", &sys())))
            .child(body_intro(tw(
                if s.system == "ps4" {
                    "setup_rom_intro_ps4"
                } else {
                    "setup_rom_intro"
                },
                &sys(),
            )))
            .when(s.yml_entries > 0, |d| {
                let key = if s.yml_entries == 1 {
                    "setup_rom_yml_registered_one"
                } else {
                    "setup_rom_yml_registered_other"
                };
                d.child(body_intro(tw(
                    key,
                    &[("count", (s.yml_entries as f64).into())],
                )))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .children(cards)
                    // __add-folder: 13px, subtle (muted under the pointer),
                    // the plus 14px and 8px before the label, 4px above and below
                    .child(
                        div().flex().child(
                            div()
                                .id("setup-rom-add")
                                .group("setup-rom-add")
                                .py(px(4.))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .cursor_pointer()
                                .text_size(px(theme::HINT_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .hover(|s| s.text_color(hex(theme::MUTED)))
                                .child(
                                    svg()
                                        .path(icon("plus-14"))
                                        .size(px(14.))
                                        .text_color(hex(theme::SUBTLE))
                                        .group_hover("setup-rom-add", |s| {
                                            s.text_color(hex(theme::MUTED))
                                        }),
                                )
                                .child(t("setup_rom_add_another"))
                                .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                    page.setup_pick_folder(None, cx)
                                })),
                        ),
                    ),
            )
            .into_any_element()
    }

    fn setup_done_step(&self, label: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some(s) = self.emulation.setup.as_ref() else {
            return div().into_any_element();
        };
        let added = s.games_added.unwrap_or(0);
        let title_key = if s.system == "dolphin" {
            "setup_done_title_plural"
        } else {
            "setup_done_title"
        };
        div()
            .flex_1()
            .py(px(24.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(16.))
            // __done-check: the classics rainbow ring around the check
            .child(
                div()
                    .relative()
                    .size(px(72.))
                    .child(div().absolute().inset_0().child(
                        crate::components::cover::cover_rounded(rainbow_ring(), 36.0),
                    ))
                    .child(
                        div()
                            .absolute()
                            .inset(px(3.))
                            .rounded_full()
                            .bg(hex(theme::BACKGROUND))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(icon("check"))
                                    .size(px(28.))
                                    .text_color(hex(theme::MUTED)),
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .child(tw(title_key, &[("system", label.to_string().into())])),
            )
            .child(
                div()
                    .max_w(px(440.))
                    .text_center()
                    .text_size(px(theme::BODY_SIZE))
                    .line_height(px(22.))
                    .text_color(hex(theme::SUBTLE))
                    .child(tc(
                        "setup_done_body",
                        added,
                        &[("count", (added as f64).into())],
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(12.))
                    .child(
                        button("setup-done-browse", ButtonTheme::Primary)
                            .label(t("setup_done_browse"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.setup_browse_library(cx)
                            })),
                    )
                    .child(
                        button("setup-done-manage", ButtonTheme::Outline)
                            .label(t("setup_done_manage"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.setup_manage(cx)
                            })),
                    ),
            )
            .into_any_element()
    }
}
