//! Start setup on the RetroArch card, in the same shell (find RetroArch,
//! the cores, the ROM folders, the scan, done). This file holds what
//! differs: the executable preview, the ROM folder count and the cores
//! step.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*, px, svg,
};
use hydra_emulators::config::RetroArchConfig;
use hydra_emulators::import::FolderInput;
use hydra_emulators::{detect, known, retroarch, retroarch_import};

use super::super::emulator_detail::pick_folder;
use super::{
    SettingsPage, body_intro, body_title, mono, row_icon, row_icon_colors, row_icon_frame, t, tw,
};
use crate::app;
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::theme::{self, hex, white};
use crate::ui_thread;

/// STEPS
pub(super) const STEPS: [&str; 5] = ["find_emulator", "cores", "rom_folder", "scanning", "done"];

pub(super) const LABEL: &str = "RetroArch";

/// RetroArch's cores: (name, label, platforms)
const CORES: [(&str, &str, &str); 5] = [
    ("fceumm", "FCEUmm", "NES"),
    ("snes9x", "Snes9x", "SNES"),
    ("mupen64plus_next", "Mupen64Plus-Next", "N64"),
    ("gambatte", "Gambatte", "GB / GBC"),
    ("mgba", "mGBA", "GBA"),
];

/// The path when it is a valid RetroArch, else (no path) a detected
/// install.
pub(super) fn retroarch_preview(
    path: Option<&str>,
    downloads: &Path,
    user_data: &Path,
) -> Option<(String, Option<String>)> {
    if let Some(path) = path {
        let resolved = detect::find_mac_app_bundle_root(path).unwrap_or_else(|| path.to_string());
        if !detect::is_valid_executable(&resolved) || !detect::is_likely_retroarch(&resolved) {
            return None;
        }
        let version = detect::emulator_version(&resolved, &known::RETROARCH);
        return Some((resolved, version));
    }
    detect::detect_retroarch(
        &detect::DetectOptions {
            resolve_version: true,
            include_drive_roots: true,
            download_directories: Vec::new(),
        },
        Some(downloads),
        user_data,
    )
    .map(|found| (found.executable_path, found.detected_version))
}

/// The ROMs RetroArch's cores take in a folder.
pub(super) fn retroarch_folder_count(path: &str, subfolders: bool) -> usize {
    retroarch_import::scan_folder(
        &FolderInput {
            path: path.to_string(),
            scan_subfolders: subfolders,
        },
        &AtomicBool::new(false),
    )
    .len()
}

/// A core's install date in the UI locale derived from the OS one (not
/// Hydra's language), in local time.
fn locale_date(ms: f64) -> String {
    use chrono::TimeZone;
    let Some(date) = chrono::Local.timestamp_millis_opt(ms as i64).single() else {
        return String::new();
    };
    let local_ms = ms as i64 + i64::from(date.offset().local_minus_utc()) * 1000;
    let locale = hydra_i18n::intl::ui_locale(&sys_locale::get_locale().unwrap_or_default());
    hydra_i18n::intl::date_numeric(&locale, local_ms)
}

/// One core's install progress.
#[derive(Clone)]
struct CoreProgress {
    phase: &'static str,
    loaded: u64,
    total: Option<u64>,
}

/// The cores step's state.
#[derive(Default)]
pub(super) struct Cores {
    progress: HashMap<String, CoreProgress>,
    /// Every core is being installed.
    installing: bool,
}

impl Cores {
    pub(super) fn animating(&self) -> bool {
        self.progress
            .values()
            .any(|p| p.phase == "downloading" || p.phase == "extracting")
    }
}

pub(super) fn all_cores_installed(config: Option<&RetroArchConfig>) -> bool {
    config.is_some_and(|c| c.cores.values().all(|core| core.installed))
}

impl SettingsPage {
    /// Every core in turn, then the config again.
    fn setup_install_all_cores(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_mut() else {
            return;
        };
        if s.cores.installing {
            return;
        }
        s.cores.installing = true;
        let generation = s.generation;
        let db = app::db();
        let user_data = hydra_db::paths::native_user_data().unwrap_or_default();
        let temp = std::env::temp_dir();
        let weak = cx.entity().downgrade();
        let progress_weak = weak.clone();
        cx.notify();
        ui_thread::spawn(
            "retroarch-setup-cores",
            move || {
                let client = hydra_store::http_client();
                for core in &known::RETROARCH_CORES {
                    let weak = progress_weak.clone();
                    let mut emitted = 0u64;
                    let installed =
                        retroarch::install_core(&db, &client, core.name, &user_data, &temp, {
                            move |p| {
                                // a progress event every 512 KiB
                                if p.phase == "downloading"
                                    && p.loaded > 0
                                    && p.loaded - emitted < 512 * 1024
                                    && p.total.is_none_or(|t| p.loaded < t)
                                {
                                    return;
                                }
                                emitted = p.loaded;
                                let progress = CoreProgress {
                                    phase: p.phase,
                                    loaded: p.loaded,
                                    total: p.total,
                                };
                                let (weak, core) = (weak.clone(), p.core.clone());
                                ui_thread::invoke(move |cx| {
                                    let _ = weak.update(cx, |page, cx| {
                                        if let Some(s) = page.emulation.setup.as_mut()
                                            && s.generation == generation
                                        {
                                            s.cores.progress.insert(core, progress);
                                            cx.notify();
                                        }
                                    });
                                });
                            }
                        });
                    if let Err(error) = installed {
                        log::error!(
                            "Failed to install the RetroArch core {}: {error}",
                            core.name
                        );
                    }
                }
                retroarch::get_config(&db)
            },
            move |next, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(s) = page.emulation.setup.as_mut()
                        && s.generation == generation
                    {
                        s.cores.installing = false;
                        s.retroarch = Some(next);
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Changes the cores folder (`change`) or resets it.
    fn setup_cores_dir(&mut self, change: bool, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_ref() else {
            return;
        };
        let current = s.retroarch.as_ref().and_then(|c| c.cores_dir.clone());
        let generation = s.generation;
        let db = app::db();
        let user_data = hydra_db::paths::native_user_data().unwrap_or_default();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "retroarch-setup-cores-dir",
            move || {
                let dir = if change {
                    Some(
                        pick_folder(current.as_deref())?
                            .to_string_lossy()
                            .into_owned(),
                    )
                } else {
                    None
                };
                Some(retroarch::set_cores_dir(&db, dir.as_deref(), &user_data))
            },
            move |next, cx| {
                let Some(next) = next else { return };
                let _ = weak.update(cx, |page, cx| {
                    if let Some(s) = page.emulation.setup.as_mut()
                        && s.generation == generation
                    {
                        s.retroarch = Some(next);
                    }
                    cx.notify();
                });
            },
        );
    }

    pub(super) fn setup_cores_step(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(s) = self.emulation.setup.as_ref() else {
            return div().into_any_element();
        };
        if s.cores.animating() {
            window.request_animation_frame();
        }
        let config = s.retroarch.clone().unwrap_or_default();
        let installing = s.cores.installing;
        // __row-card
        let row_card = || {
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
        };
        // __row-text: the title (and version), the path line
        let row_text = |title: SharedString, version: Option<&str>, line: SharedString| {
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
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hex(theme::MUTED))
                                .child(title),
                        )
                        // __row-version
                        .children(version.map(|v| {
                            div()
                                .font_family(mono())
                                .text_size(px(theme::TINY_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .child(v.to_string())
                        })),
                )
                // __row-path (overflow-wrap: anywhere)
                .child(
                    div()
                        .font_family(mono())
                        .text_size(px(theme::TINY_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .child(line),
                )
        };
        let folder = row_card()
            .child(row_icon("found", "file-directory-16", 18.))
            .child(row_text(
                t("retroarch_cores_folder_label"),
                None,
                config
                    .cores_dir
                    .clone()
                    .map(SharedString::from)
                    .unwrap_or_else(|| t("retroarch_cores_folder_default")),
            ))
            .when(config.cores_dir.is_some(), |d| {
                d.child(
                    button("setup-cores-reset", ButtonTheme::Outline)
                        .label(t("retroarch_cores_folder_reset"))
                        .disabled(installing)
                        .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                            if !installing {
                                page.setup_cores_dir(false, cx);
                            }
                        })),
                )
            })
            .child(
                button("setup-cores-change", ButtonTheme::Outline)
                    .label(t("retroarch_cores_folder_change"))
                    .disabled(installing)
                    .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                        if !installing {
                            page.setup_cores_dir(true, cx);
                        }
                    })),
            );
        let turn = (app::now_ms() % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
        let cores = CORES.iter().map(|(name, label, platforms)| {
            let state = config.cores.get(*name);
            let installed = state.is_some_and(|c| c.installed);
            let progress = s.cores.progress.get(*name);
            let phase = progress.map(|p| p.phase);
            // the core's icon, in the found / warn circle
            let kind = if installed { "found" } else { "warn" };
            let icon_el = match phase {
                // setup-modal__spin: 1s linear
                Some("downloading" | "extracting") => row_icon_frame(kind).child(
                    svg()
                        .path(icon("sync-16"))
                        .size(px(18.))
                        .text_color(row_icon_colors(kind).1)
                        .with_transformation(gpui::Transformation::rotate(gpui::radians(turn))),
                ),
                Some("error") => row_icon(kind, "alert-16", 18.),
                _ if installed => row_icon(kind, "check-circle-fill-18", 20.),
                _ => row_icon(kind, "download-16", 18.),
            };
            // the core's status text
            let status: SharedString = match progress {
                Some(p) if p.phase == "downloading" => tw(
                    "setup_install_downloading",
                    &[(
                        "percent",
                        (hydra_emulators::install::percent(p.loaded, p.total) as f64).into(),
                    )],
                ),
                Some(p) if p.phase == "extracting" => t("setup_install_extracting"),
                Some(p) if p.phase == "error" => t("setup_install_failed"),
                _ => match state.filter(|c| c.installed) {
                    Some(c) => match c.installed_at {
                        Some(at) => tw(
                            "retroarch_core_installed_at",
                            &[("date", locale_date(at).into())],
                        ),
                        None => t("retroarch_core_installed"),
                    },
                    None => t("retroarch_core_not_installed"),
                },
            };
            row_card()
                .child(icon_el)
                .child(row_text((*label).into(), Some(platforms), status))
                .into_any_element()
        });
        let all_installed = CORES
            .iter()
            .all(|(name, _, _)| config.cores.get(*name).is_some_and(|c| c.installed));
        // __hint: ready, or Download all cores
        let hint = div()
            .pt(px(8.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::SUBTLE))
            .child(if all_installed {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        svg()
                            .path(icon("check-circle-fill-14"))
                            .size(px(14.))
                            .text_color(hex(theme::SUBTLE)),
                    )
                    .child(t("retroarch_cores_ready"))
                    .into_any_element()
            } else {
                button("setup-cores-install", ButtonTheme::Primary)
                    .glyph("download-16", 14.)
                    .label(if installing {
                        t("retroarch_downloading_cores")
                    } else {
                        t("retroarch_download_all_cores")
                    })
                    .disabled(installing)
                    .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                        if !installing {
                            page.setup_install_all_cores(cx);
                        }
                    }))
                    .into_any_element()
            });
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(body_title(t("retroarch_setup_cores_title")))
            .child(body_intro(t("retroarch_setup_cores_intro")))
            .child(body_intro(t("retroarch_cores_folder_hint")))
            // __folder-list (12px apart)
            .child(div().flex().flex_col().gap(px(12.)).child(folder))
            .child(div().flex().flex_col().gap(px(12.)).children(cores))
            .child(hint)
            .into_any_element()
    }
}
