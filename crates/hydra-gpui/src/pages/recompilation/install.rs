//! The install modal: the steps to a playable port. The
//! install location (with the free space), the ROM (the library's copy or
//! a picked file), the preparation some ports run on the ROM, and done.

use std::path::{Path, PathBuf};
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, img, millis,
    prelude::*, px, svg,
};
use hydra_emulators::recompilation as recomp;
use serde_json::Value;

use super::{
    RecompilationPage, downloads_on_worker, handles, install_error_key, split_rom_requirement, t,
    tw, with_ctx,
};
use crate::app;
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame_setup};
use crate::components::toast;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

pub(super) struct Install {
    anim: ModalAnim,
    pub(super) step: &'static str,
    has_location: bool,
    parent: String,
    pub(super) picked: Option<String>,
    skip_library: bool,
    /// The preparation's phase and step, from its progress events.
    pub(super) prepare: Option<(&'static str, recomp::PrepareStep)>,
    /// Free bytes at the location; None while unknown.
    free: Option<u64>,
    title: SharedString,
    started: Instant,
    bar: theme::Tween,
    /// A ROM download was just started from the sources step (held until its
    /// first packet, or `rom_sources::START_TIMEOUT_MS`).
    pub(super) rom_starting: Option<Instant>,
    /// The choice's `rom.choose` runs (a PKG may extract meanwhile);
    /// Continue waits for it.
    saving: bool,
    /// Opened on the update step (Play or `?rom=update`), without Back.
    pub(super) open_on_update: bool,
    /// The game version the port requires (rom_update_required): the
    /// update step is in the steps.
    pub(super) required_version: Option<String>,
    /// The update step saw the game's PKG job run.
    pub(super) was_updating: bool,
    /// The ROM state's (source, path) last seen, so a PKG extracted in the
    /// background is picked once when it lands.
    pub(super) seen_rom: Option<(Option<String>, Option<String>)>,
    /// The port downloaded or extracted while the modal was open (then
    /// "extracting" stays until it's installed).
    pub(super) seen_port_progress: bool,
    /// The port's, the ROM's and the preparation's status lines' bars.
    reveals: [Reveal; 3],
}

/// A status line's bar (`recompilation-install__status-progress`): it opens
/// while there is progress (grid-template-rows 0.18s ease, opacity 0.12s
/// ease) and keeps its last progress while it closes.
#[derive(Clone, Copy)]
struct Reveal {
    rows: theme::Tween,
    opacity: theme::Tween,
    last: f32,
    /// the line is shown: a line that appears with progress starts open
    shown: bool,
}

impl Reveal {
    fn new() -> Self {
        Self {
            rows: theme::Tween::new(0.0, 180.0, ease),
            opacity: theme::Tween::new(0.0, 120.0, ease),
            last: -2.0,
            shown: false,
        }
    }

    /// This frame's line: `None` when there is none; else its progress (-2
    /// none, -1 indeterminate, 0..1) gives (open rows, opacity, the bar's
    /// value).
    fn update(&mut self, line: Option<f32>, now: Instant) -> (f32, f32, f32) {
        let Some(value) = line else {
            *self = Self::new();
            return (0.0, 0.0, -2.0);
        };
        let open = value > -2.0;
        let target = if open { 1.0 } else { 0.0 };
        if self.shown {
            self.rows.set(target, now);
            self.opacity.set(target, now);
        } else {
            self.rows.jump(target);
            self.opacity.jump(target);
            self.shown = true;
        }
        if open {
            self.last = value;
        }
        (self.rows.value(now), self.opacity.value(now), self.last)
    }
}

/// `HYDRA_DEV_PICK_FILE` answers the ROM and update pickers in scripted
/// runs: `;`-separated, one path per pick in order (the last one again
/// once they run out).
fn dev_pick() -> Option<PathBuf> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let value = std::env::var("HYDRA_DEV_PICK_FILE").ok()?;
    let paths: Vec<&str> = value.split(';').filter(|p| !p.is_empty()).collect();
    let index = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    paths.get(index).or(paths.last()).map(|p| PathBuf::from(*p))
}

/// Intl.ListFormat(language, { type: "disjunction" }).
fn or_list(items: &[String]) -> String {
    let language = app::i18n().language().to_string();
    let or = if language.starts_with("pt") {
        " ou "
    } else if language.starts_with("es") {
        " o "
    } else if language.starts_with("ru") {
        " или "
    } else {
        " or "
    };
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        n => format!("{}{or}{}", items[..n - 1].join(", "), items[n - 1]),
    }
}

/// The extensions as a disjunction (".z64 or .n64").
fn extension_list(extensions: &[String]) -> String {
    or_list(
        &extensions
            .iter()
            .map(|e| format!(".{e}"))
            .collect::<Vec<_>>(),
    )
}

fn is_pkg(path: &str) -> bool {
    path.to_lowercase().ends_with(".pkg")
}

/// A ROM or PKG the port refused (the user picks another or frees space),
/// or a cancelled extraction: not a failure to log.
fn rom_refused(reason: Option<&str>) -> bool {
    matches!(
        reason,
        Some(
            "rom_wrong_format"
                | "rom_other_game"
                | "rom_not_full_game"
                | "rom_update_needs_game"
                | "rom_pkg_no_space"
                | "rom_pkg_not_newer"
                | "rom_game_running"
                | "rom_pkg_keys_unavailable"
                | "rom_pkg_busy"
                | "rom_pkg_cancelled"
                | "rom_not_found"
                | "invalid_rom"
        )
    )
}

/// The folder ROM choices: a PS4 port's game is its eboot.bin or a PKG.
fn folder_rom_choices() -> String {
    or_list(&["eboot.bin".to_string(), ".pkg".to_string()])
}

/// The 6px bar: the value eased in 150ms, or the 1.1s indeterminate sweep.
pub(super) fn bar(value: f32, shown: f32, started: Instant) -> AnyElement {
    let fill = if value >= 0.0 {
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(gpui::relative(shown.clamp(0.0, 1.0)))
    } else {
        let t = (started.elapsed().as_secs_f32() / 1.1).fract();
        let eased = if t < 0.5 {
            2.0 * t * t
        } else {
            1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
        };
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(gpui::relative(0.35))
            .left(gpui::relative(0.35 * (-1.1 + 4.4 * eased)))
    };
    div()
        .relative()
        .h(px(6.))
        .rounded(px(3.))
        .bg(hex(0x323237))
        .overflow_hidden()
        .child(fill.rounded(px(3.)).bg(hex(theme::MUTED)))
        .into_any_element()
}

fn waiting_note(text: SharedString) -> AnyElement {
    div()
        .mt(px(4.))
        .line_height(px(22.))
        .text_color(hex(theme::SUBTLE))
        .child(text)
        .into_any_element()
}

/// A status line (`recompilation-install__status`): a box (16px padding,
/// radius 8, a 1px rgba(255,255,255,.06) border on $background-color) with
/// the 18px spinner (0.8s a turn) or check, the label (600) and the detail
/// (`setup-modal__progress-meta`: 13px, #c0c1c7, space-between), and under
/// them the bar while there is progress (`reveal`: open rows, opacity, its
/// value; `shown` the eased value).
fn status_line(
    label: SharedString,
    detail: String,
    done: bool,
    reveal: (f32, f32, f32),
    shown: f32,
    started: Instant,
) -> AnyElement {
    let (rows, opacity, value) = reveal;
    let icon_el: AnyElement = if done {
        div()
            .size(px(18.))
            .flex_none()
            .rounded_full()
            .bg(hex(theme::MUTED))
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(icon("check"))
                    .size(px(12.))
                    .text_color(hex(theme::DARK_BACKGROUND)),
            )
            .into_any_element()
    } else {
        // 2px rgba(255,255,255,.15) ring, its top in $muted-color, turning
        let turn = (started.elapsed().as_secs_f32() / 0.8).fract() * std::f32::consts::TAU;
        let spin = gpui::Transformation::rotate(gpui::radians(turn));
        div()
            .relative()
            .size(px(18.))
            .flex_none()
            .child(
                svg()
                    .absolute()
                    .inset_0()
                    .path(icon("status-spinner-ring"))
                    .size(px(18.))
                    .text_color(white(0.15)),
            )
            .child(
                svg()
                    .absolute()
                    .inset_0()
                    .path(icon("status-spinner-arc"))
                    .size(px(18.))
                    .text_color(hex(theme::MUTED))
                    .with_transformation(spin),
            )
            .into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .p(px(16.))
        .rounded(px(8.))
        .border_1()
        .border_color(white(0.06))
        .bg(hex(theme::BACKGROUND))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(theme::HINT_SIZE))
                .text_color(hex(0xc0c1c7))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::MUTED))
                        .child(icon_el)
                        .child(label),
                )
                .when(!detail.is_empty(), |d| d.child(detail)),
        )
        // the bar 8px under the meta, in rows that open and close
        .child(
            div()
                .h(px(14. * rows))
                .opacity(opacity)
                .overflow_hidden()
                .when(value > -2.0, |d| {
                    d.child(div().pt(px(8.)).child(bar(value, shown, started)))
                }),
        )
        .into_any_element()
}

fn step_title(text: SharedString) -> AnyElement {
    div()
        .text_size(px(20.))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(theme::MUTED))
        .child(text)
        .into_any_element()
}

fn card() -> gpui::Div {
    div()
        .rounded(px(8.))
        .border_1()
        .border_color(white(0.05))
        .bg(white(0.04))
}

impl RecompilationPage {
    /// The location step while not installed, else the ROM (or the running
    /// preparation); `on_update` opens it on the game update step.
    pub(super) fn open_install_modal(&mut self, on_update: bool, cx: &mut Context<Self>) {
        // busy: installing, or a download
        let busy = self.progress.is_some() || self.state.is_installing;
        let has_location = !self.state.installed && !busy;
        let step = if on_update {
            "update"
        } else if has_location {
            "location"
        } else if self.is_preparing() {
            "prepare"
        } else {
            "rom"
        };
        let picked = self
            .rom
            .rom_path
            .clone()
            .filter(|_| self.rom.source.as_deref() == Some("file"));
        let prepare = self
            .install
            .as_ref()
            .and_then(|i| i.prepare.clone())
            .filter(|_| self.is_preparing())
            // preparing, before any event: "running"
            .or_else(|| {
                self.is_preparing()
                    .then(|| ("running", recomp::PrepareStep::default()))
            });
        self.install = Some(Install {
            anim: ModalAnim::opening(),
            step,
            has_location,
            parent: self.state.install_parent_path.clone(),
            picked,
            skip_library: false,
            prepare,
            free: None,
            title: tw("install_title", &[("name", self.detail("/name").into())]),
            started: Instant::now(),
            bar: theme::Tween::new(0.0, 150.0, ease),
            rom_starting: None,
            saving: false,
            open_on_update: on_update,
            required_version: None,
            was_updating: false,
            seen_rom: Some((self.rom.source.clone(), self.rom.rom_path.clone())),
            seen_port_progress: false,
            reveals: [Reveal::new(); 3],
        });
        self.refresh_state(cx);
        self.update_free_space(cx);
        // the ROM's download options
        self.fetch_rom_sources(cx);
        if on_update {
            self.check_update_needed(false, cx);
        }
        cx.notify();
    }

    /// The chosen game saved again (with the current source): the
    /// version a port that requires one needs; with `advance`, the update
    /// step moves on once the game has it (the update was applied).
    pub(super) fn check_update_needed(&mut self, advance: bool, cx: &mut Context<Self>) {
        let (Some(r), Some(path)) = (self.current.clone(), self.rom.rom_path.clone()) else {
            return;
        };
        let library = self.rom.source.as_deref() == Some("library");
        let needs_preparation = self.rom.needs_preparation;
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-update-check",
            move || {
                let (source, path) = if library {
                    ("library", None)
                } else {
                    ("file", Some(path))
                };
                recomp::set_rom(&db, &r, source, path.as_deref(), &downloads_on_worker())
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let needs_update = result.warning.as_deref() == Some("rom_update_required");
                    if let Some(install) = page.install.as_mut() {
                        if needs_update {
                            install.required_version = result.required_version.clone();
                        } else if advance && result.ok && install.step == "update" {
                            install.step = if needs_preparation { "prepare" } else { "done" };
                        }
                    }
                    page.refresh_state(cx);
                    cx.notify();
                });
            },
        );
    }

    /// The sources step started a download: back to the ROM step, the
    /// library ROM (the download) chosen.
    pub(super) fn rom_download_started(&mut self, cx: &mut Context<Self>) {
        if let Some(install) = self.install.as_mut() {
            install.picked = None;
            install.skip_library = false;
            install.rom_starting = Some(Instant::now());
            install.step = "rom";
        }
        cx.notify();
    }

    pub(super) fn close_install_modal(&mut self, cx: &mut Context<Self>) {
        if let Some(install) = self.install.as_mut() {
            install.anim.close();
        }
        cx.notify();
    }

    fn update_free_space(&mut self, cx: &mut Context<Self>) {
        let Some(install) = &self.install else { return };
        // the free space (the modal's description) only with the location
        // step
        if !install.has_location || install.parent.is_empty() {
            return;
        }
        let dir = PathBuf::from(&install.parent);
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-free-space",
            move || {
                dir.ancestors()
                    .find(|p| !p.as_os_str().is_empty() && p.exists())
                    .and_then(|p| fs2::available_space(p).ok())
            },
            move |free, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(install) = page.install.as_mut() {
                        install.free = free;
                        cx.notify();
                    }
                });
            },
        );
    }

    fn change_location(&mut self, cx: &mut Context<Self>) {
        let Some(current) = self.install.as_ref().map(|i| i.parent.clone()) else {
            return;
        };
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-pick-folder",
            move || {
                crate::services::file_dialog::FileDialog::new()
                    .set_directory(&current)
                    .pick_folder()
            },
            move |picked, cx| {
                let Some(picked) = picked else { return };
                let _ = weak.update(cx, |page, cx| {
                    if let Some(install) = page.install.as_mut() {
                        install.parent = picked.to_string_lossy().into_owned();
                    }
                    page.update_free_space(cx);
                    cx.notify();
                });
            },
        );
    }

    /// A ROM file, or for a PS4 port the game's eboot.bin (the
    /// folder picker would hide it) or a PKG, checked right away so another
    /// game's is never left selected; a PKG extracts as the PKG job.
    fn pick_rom_file(&mut self, cx: &mut Context<Self>) {
        let is_folder = self.rom.is_folder;
        let (label, extensions) = if is_folder {
            (
                folder_rom_choices(),
                vec!["bin".to_string(), "pkg".to_string()],
            )
        } else {
            (
                t("rom_file_filter").to_string(),
                self.rom.extensions.clone(),
            )
        };
        let current = self.current.clone();
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-pick-rom",
            move || {
                let picked = match dev_pick() {
                    Some(path) => Some(path),
                    None => crate::services::file_dialog::FileDialog::new()
                        .add_filter(&label, &extensions)
                        .pick_file(),
                }?;
                let picked = picked.to_string_lossy().into_owned();
                let check = match (&current, is_folder) {
                    (Some(r), true) => {
                        Some(recomp::check_rom(&db, r, &picked, &downloads_on_worker()))
                    }
                    _ => None,
                };
                Some((picked, check))
            },
            move |picked, cx| {
                let Some((picked, check)) = picked else {
                    return;
                };
                let is_pkg = is_pkg(&picked);
                let _ = weak.update(cx, |page, cx| {
                    let chosen = match check {
                        Some(check) if !check.ok => {
                            toast::error(
                                page.rom_choice_error(check.reason.as_deref(), is_pkg),
                                cx,
                            );
                            None
                        }
                        Some(_) if is_pkg => {
                            page.extract_pkg(picked, cx);
                            None
                        }
                        Some(check) => Some(check.path.unwrap_or(picked)),
                        None => Some(picked),
                    };
                    if let Some(install) = page.install.as_mut() {
                        install.picked = chosen;
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The PKG extracts as the PKG job; its progress shows as the ROM's
    /// extraction.
    fn extract_pkg(&mut self, pkg: String, cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-extract-pkg",
            move || recomp::extract_rom_pkg(&db, &r, &pkg, &downloads_on_worker()),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if !result.ok {
                        if !rom_refused(result.reason.as_deref()) {
                            log::error!(
                                "Failed to extract the recompilation PKG: {}",
                                result.reason.as_deref().unwrap_or_default()
                            );
                        }
                        toast::error(page.rom_choice_error(result.reason.as_deref(), true), cx);
                    }
                    page.update_rom_download(cx);
                });
            },
        );
    }

    /// The update step's PKG, checked (an update for this
    /// game's folder), then extracted over it.
    fn pick_update_pkg(&mut self, cx: &mut Context<Self>) {
        let current = self.current.clone();
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-pick-update",
            move || {
                let picked = match dev_pick() {
                    Some(path) => Some(path),
                    None => crate::services::file_dialog::FileDialog::new()
                        .add_filter("PKG", &["pkg"])
                        .pick_file(),
                }?;
                let picked = picked.to_string_lossy().into_owned();
                let check =
                    recomp::check_rom(&db, current.as_ref()?, &picked, &downloads_on_worker());
                Some((picked, check))
            },
            move |picked, cx| {
                let Some((picked, check)) = picked else {
                    return;
                };
                let _ = weak.update(cx, |page, cx| {
                    if !check.ok {
                        toast::error(page.rom_choice_error(check.reason.as_deref(), true), cx);
                    } else if !check.is_update {
                        toast::error(app::tr("game_details.ps4_update_not_update"), cx);
                    } else {
                        page.extract_pkg(picked, cx);
                    }
                });
            },
        );
    }

    /// The message for a choice the port refused (a PKG's own
    /// wording when `is_pkg`).
    fn rom_choice_error(&self, reason: Option<&str>, is_pkg: bool) -> SharedString {
        let (rom_name, _) = split_rom_requirement(
            self.details
                .as_ref()
                .and_then(|d| d.get("romRequirement"))
                .and_then(Value::as_str),
        );
        let name = || -> hydra_i18n::Arg { rom_name.clone().unwrap_or_default().into() };
        match reason {
            Some("rom_wrong_format") if is_pkg => t("rom_pkg_wrong_format"),
            Some("rom_wrong_format") if self.rom.is_folder => {
                crate::app::tr("game_details.ps4_folder_missing_eboot")
            }
            Some("rom_wrong_format") => tw(
                "rom_wrong_format",
                &[("extensions", extension_list(&self.rom.extensions).into())],
            ),
            Some("rom_other_game") if is_pkg => tw("rom_pkg_other_game", &[("name", name())]),
            Some("rom_other_game") => tw("rom_other_game", &[("name", name())]),
            Some("rom_not_full_game") => tw("rom_not_full_game", &[("name", name())]),
            Some("rom_update_needs_game") => tw("rom_update_needs_game", &[("name", name())]),
            Some("rom_pkg_no_space") => t("rom_pkg_no_space"),
            Some("rom_pkg_not_newer") => t("rom_pkg_not_newer"),
            Some("rom_game_running") => crate::app::tr("game_details.ps4_update_game_running"),
            Some("rom_pkg_keys_unavailable") => t("rom_pkg_keys_unavailable"),
            Some("rom_pkg_failed" | "rom_pkg_busy") => t("rom_pkg_failed"),
            Some("rom_not_found") => t("rom_not_found"),
            _ => t("rom_save_failed"),
        }
    }

    fn modal_continue(&mut self, cx: &mut Context<Self>) {
        match self.install.as_ref().map(|i| i.step) {
            Some("location") => self.start_install(cx),
            Some("rom") => self.save_choice(cx),
            _ => {}
        }
    }

    /// The base game joins the library, the port installs.
    fn start_install(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        let Some(install) = self.install.as_mut() else {
            return;
        };
        install.step = if self.rom.handles_rom { "rom" } else { "done" };
        let parent = install.parent.clone();
        self.progress = Some(("downloading".into(), Some(0), None));
        cx.notify();
        let details = self.details.clone().unwrap_or_default();
        let h = handles();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-start-install",
            move || {
                // the base game joins the library
                let key = r.base_key();
                let existing: Option<Value> = h.db.get_in(hydra_db::keys::GAMES, &key);
                let added = existing
                    .is_none_or(|g| g.get("isDeleted").and_then(Value::as_bool) == Some(true));
                if added {
                    let game = details.get("game").cloned().unwrap_or_default();
                    if hydra_emulators::dry_run() {
                        log::info!("[dry-run] addGameToLibrary launchbox:{}", r.object_id);
                    } else {
                        let _ = hydra_core::library_actions::add_to_library(
                            &h.db,
                            &h.api,
                            "launchbox",
                            &r.object_id,
                            game.get("title")
                                .and_then(Value::as_str)
                                .unwrap_or_default(),
                            game.get("platform").and_then(Value::as_str),
                        );
                    }
                }
                let parent = (!parent.is_empty()).then_some(parent);
                (
                    added,
                    with_ctx(&h, |ctx| recomp::install(ctx, &r, parent.as_deref())),
                )
            },
            move |(added, result), cx| {
                if added {
                    crate::shell::reload_library(cx);
                }
                let _ = weak.update(cx, |page, cx| {
                    if !result.ok && result.reason.as_deref() != Some("already_installing") {
                        page.progress = None;
                        if let Some(install) = page.install.as_mut() {
                            install.seen_port_progress = false;
                        }
                        if result.reason.as_deref() != Some("running") {
                            log::error!(
                                "Failed to install recompilation: {}",
                                result.reason.as_deref().unwrap_or_default()
                            );
                        }
                        toast::error(t(install_error_key(result.reason.as_deref())), cx);
                    }
                    page.refresh_state(cx);
                });
            },
        );
    }

    /// Saves the ROM source, then prepare or done.
    fn save_choice(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        let Some(install) = self.install.as_mut() else {
            return;
        };
        if install.saving {
            return;
        }
        // Continue waits for the choice
        install.saving = true;
        cx.notify();
        let picked = install.picked.clone();
        let needs_preparation = self.rom.needs_preparation;
        let source = if picked.is_some() { "file" } else { "library" };
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-set-rom",
            move || recomp::set_rom(&db, &r, source, picked.as_deref(), &downloads_on_worker()),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(install) = page.install.as_mut() {
                        install.saving = false;
                    }
                    cx.notify();
                    if !result.ok {
                        if !rom_refused(result.reason.as_deref()) {
                            log::error!(
                                "Failed to save the recompilation ROM choice: {}",
                                result.reason.as_deref().unwrap_or_default()
                            );
                        }
                        toast::error(page.rom_choice_error(result.reason.as_deref(), false), cx);
                        return;
                    }
                    // The game is kept, so its update can be applied over
                    // it: the update step.
                    if result.warning.as_deref() == Some("rom_update_required") {
                        if let Some(install) = page.install.as_mut() {
                            install.required_version = result.required_version.clone();
                            install.step = "update";
                        }
                        page.refresh_state(cx);
                        cx.notify();
                        return;
                    }
                    if result.warning.as_deref() == Some("rom_version") {
                        toast::warning(
                            tw(
                                "rom_version_warning",
                                &[("name", page.detail("/name").into())],
                            ),
                            cx,
                        );
                    }
                    if let Some(install) = page.install.as_mut() {
                        install.step = if needs_preparation { "prepare" } else { "done" };
                    }
                    page.refresh_state(cx);
                    cx.notify();
                });
            },
        );
    }

    pub(super) fn start_preparing(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        if let Some(install) = self.install.as_mut() {
            install.prepare = Some(("running", recomp::PrepareStep::default()));
        }
        cx.notify();
        let (db, api) = (app::db(), app::api());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-prepare",
            move || recomp::prepare(&db, &api, &r, &downloads_on_worker()),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(install) = page.install.as_mut() {
                        if result.ok {
                            install.step = "done";
                        } else if result.reason.as_deref() != Some("running") {
                            install.prepare = Some(("error", recomp::PrepareStep::default()));
                        }
                    }
                    page.refresh_state(cx);
                });
            },
        );
    }

    pub(super) fn rom_needs_line(&self) -> Option<AnyElement> {
        let (rom_name, rom_details) = split_rom_requirement(
            self.details
                .as_ref()
                .and_then(|d| d.get("romRequirement"))
                .and_then(Value::as_str),
        );
        rom_name.map(|n| {
            let lead = format!("{} ", t("rom_needs"));
            let rest = rom_details
                .as_ref()
                .map(|d| format!(" ({d})"))
                .unwrap_or_default();
            let text = format!("{lead}{n}{rest}");
            let strong = lead.len()..lead.len() + n.len();
            div()
                .line_height(px(22.))
                .text_color(hex(theme::SUBTLE))
                .child(gpui::StyledText::new(text).with_highlights([(
                    strong,
                    gpui::HighlightStyle {
                        color: Some(theme::hsla(hex(theme::MUTED))),
                        font_weight: Some(FontWeight::SEMIBOLD),
                        ..Default::default()
                    },
                )]))
                .into_any_element()
        })
    }

    pub(super) fn render_install_modal(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.install.as_ref().is_some_and(|i| i.anim.done(now)) {
            self.install = None;
        }
        // a port that doesn't take the ROM skips the ROM step
        let handles_rom = self.rom.handles_rom;
        if let Some(install) = self.install.as_mut()
            && install.step == "rom"
            && !handles_rom
        {
            install.step = "done";
        }
        let install = self.install.as_ref()?;
        let step = install.step;
        let needs_preparation = self.rom.needs_preparation;
        let mut order: Vec<&str> = Vec::new();
        if install.has_location {
            order.push("location");
        }
        if handles_rom {
            order.push("rom");
        }
        if install.required_version.is_some() {
            order.push("update");
        }
        if needs_preparation {
            order.push("prepare");
        }
        order.push("done");
        // the sources step is the ROM step's
        let step_index = order
            .iter()
            .position(|s| *s == if step == "sources" { "rom" } else { step })
            .unwrap_or(0);
        let asset_size = self
            .latest_asset()
            .and_then(|a| a.get("size").and_then(Value::as_f64));
        let enough = install
            .free
            .is_none_or(|f| asset_size.is_none_or(|s| f as f64 >= s));
        let (rom_name, rom_details) = split_rom_requirement(
            self.details
                .as_ref()
                .and_then(|d| d.get("romRequirement"))
                .and_then(Value::as_str),
        );
        let extensions = extension_list(&self.rom.extensions);
        // a PS4 port's game is picked by its eboot.bin or a PKG
        let choice_info = if self.rom.is_folder {
            folder_rom_choices()
        } else {
            extensions.clone()
        };
        let library = (!install.skip_library && install.picked.is_none())
            .then(|| self.rom.library_rom_path.clone())
            .flatten();
        let shown = install.picked.clone().or(library.clone());
        // the ROM download runs, or was just started
        let rom_download = self.rom_download;
        let rom_downloading = rom_download.phase.is_some()
            || install
                .rom_starting
                .is_some_and(|at| at.elapsed().as_millis() < super::rom_sources::START_TIMEOUT_MS);
        let source = if install.picked.is_some() {
            "file"
        } else if rom_downloading || library.is_some() {
            "library"
        } else {
            ""
        };
        let rom_sources_count = self.rom_sources.as_ref().map_or(0, |r| r.list.len());
        // Continue needs a ROM source, no save running and no ROM download
        let continue_enabled = match step {
            "location" => !install.parent.is_empty() && enough,
            _ => !source.is_empty() && !install.saving && !rom_downloading,
        };
        let open_on_update = install.open_on_update;
        let required_version = install.required_version.clone().unwrap_or_default();
        // the port's status line
        let identifying = self.state.is_identifying_version
            || self.progress.as_ref().is_some_and(|p| p.0 == "identifying");
        let installed =
            self.state.installed && self.progress.as_ref().is_none_or(|p| p.0 == "identifying");
        let (port_label, port_detail, port_value, port_done): (SharedString, String, f32, bool) =
            if installed && identifying {
                (
                    t("install_port_installed"),
                    t("version_checking").to_string(),
                    -1.0,
                    false,
                )
            } else if installed {
                (
                    t("install_port_installed"),
                    match self.state.version.as_deref().filter(|v| !v.is_empty()) {
                        Some(version) => super::format_version(Some(version)),
                        None => t("version_unknown").to_string(),
                    },
                    -2.0,
                    true,
                )
            } else if let Some((phase, loaded, total)) = &self.progress {
                if phase == "extracting" {
                    match (loaded, total) {
                        (Some(l), Some(tt)) if *tt > 0 => {
                            let percent = ((*l as f64 / *tt as f64) * 100.0).round().min(100.0);
                            (
                                t("install_port_extracting"),
                                format!("{percent}%"),
                                (percent / 100.0) as f32,
                                false,
                            )
                        }
                        _ => (t("install_port_extracting"), String::new(), -1.0, false),
                    }
                } else {
                    let percent = match (loaded, total) {
                        (Some(l), Some(t)) if *t > 0 => {
                            ((*l as f64 / *t as f64) * 100.0).round().min(100.0)
                        }
                        _ => 0.0,
                    };
                    let fmt = crate::data::format_bytes;
                    let detail = match (loaded, total) {
                        (Some(l), Some(tt)) => tw(
                            "downloading_value",
                            &[
                                ("loaded", fmt(*l as f64).into()),
                                ("total", fmt(*tt as f64).into()),
                                ("percent", percent.into()),
                            ],
                        )
                        .to_string(),
                        _ => format!("{percent}%"),
                    };
                    (
                        t("install_port_downloading"),
                        detail,
                        (percent / 100.0) as f32,
                        false,
                    )
                }
            } else if self.install.as_ref().is_some_and(|i| i.seen_port_progress) {
                // the port's progress was seen: extracting until the install
                // state says installed
                (t("install_port_extracting"), String::new(), -2.0, false)
            } else {
                (SharedString::default(), String::new(), -2.0, false)
            };
        // the preparation's line
        let (prepare_label, prepare_detail, prepare_value, prepare_error, prepare_started) =
            match &install.prepare {
                Some(("error", _)) => (SharedString::default(), String::new(), -1.0, true, true),
                Some((_, s)) => {
                    let key = s.title.as_deref().and_then(|title| match title {
                        "Disc image" | "Validate" => Some("prepare_step_disc"),
                        "Game data" | "Recompile" | "Compile" | "Game" | "Done" => {
                            Some("prepare_step_data")
                        }
                        "Self-test" => Some("prepare_step_test"),
                        "European languages" => Some("prepare_step_languages"),
                        _ => None,
                    });
                    let label = key
                        .map(t)
                        .or(s.title.clone().map(SharedString::from))
                        .unwrap_or_else(|| t("prepare_starting"));
                    let mut detail = Vec::new();
                    if let (Some(a), Some(n)) = (s.step, s.steps) {
                        detail.push(
                            tw(
                                "prepare_step_count",
                                &[("step", (a as f64).into()), ("steps", (n as f64).into())],
                            )
                            .to_string(),
                        );
                    }
                    if let Some(p) = s.percent {
                        detail.push(format!("{p}%"));
                    }
                    (
                        label,
                        detail.join(" · "),
                        s.percent.map_or(-1.0, |p| p as f32 / 100.0),
                        false,
                        true,
                    )
                }
                None => (SharedString::default(), String::new(), -1.0, false, false),
            };
        let needs_port_update = self.state.installed && self.state.linked && !self.state.verified;
        let can_play = self.state.installed
            && !needs_port_update
            && self.progress.is_none()
            && (!handles_rom
                || self.rom.is_ready
                || (!needs_preparation && self.rom.rom_path.is_some()));
        // a ready port prepares on its own once the prepare step shows
        let ready_to_prepare =
            self.state.installed && self.progress.is_none() && self.rom.rom_path.is_some();
        if step == "prepare" && install.prepare.is_none() && ready_to_prepare {
            let weak = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = weak.update(cx, |page, cx| page.start_preparing(cx));
            });
        }
        // the bars ease toward their values
        let target = if step == "prepare" && prepare_value >= 0.0 {
            prepare_value
        } else {
            port_value
        };
        let install = self.install.as_mut()?;
        if target >= 0.0 {
            install.bar.set(target, now);
        }
        let shown_value = install.bar.value(now);
        if self.progress.is_some() {
            install.seen_port_progress = true;
        }
        let rom_line = rom_downloading.then(|| rom_download.percent() as f32 / 100.0);
        let port_reveal =
            install.reveals[0].update((!port_label.is_empty()).then_some(port_value), now);
        let rom_reveal = install.reveals[1].update(rom_line, now);
        let prepare_reveal = install.reveals[2].update(
            (step == "prepare" && !prepare_error && prepare_started).then_some(prepare_value),
            now,
        );
        let started = install.started;
        let title = install.title.clone();
        let parent = install.parent.clone();
        let free = install.free;
        window.request_animation_frame();
        crate::shell::animating();
        // the ROM's status line
        let rom_status = rom_downloading.then(|| {
            if rom_download.phase == Some("extracting") {
                let percent = rom_download.percent();
                status_line(
                    t("rom_extracting"),
                    format!("{percent}%"),
                    false,
                    rom_reveal,
                    percent as f32 / 100.0,
                    started,
                )
            } else {
                let percent = rom_download.percent();
                let value = percent as f32 / 100.0;
                status_line(
                    t("rom_downloading"),
                    if percent > 0 {
                        format!("{percent}%")
                    } else {
                        String::new()
                    },
                    false,
                    rom_reveal,
                    value,
                    started,
                )
            }
        });
        let status = |shown_value: f32| {
            (!port_label.is_empty()).then(|| {
                status_line(
                    port_label.clone(),
                    port_detail.clone(),
                    port_done,
                    port_reveal,
                    shown_value,
                    started,
                )
            })
        };
        let body: AnyElement = match step {
            "location" => {
                let name = self.detail("/name");
                let author = self.detail("/author");
                let version = self.detail("/version");
                let tested_level = Some(self.detail("/tested/level"))
                    .filter(|l| !l.is_empty())
                    .unwrap_or_else(|| "untested".into());
                let mut rows: Vec<(SharedString, String)> = vec![(t("version"), version)];
                if let Some(size) = asset_size {
                    rows.push((t("row_size"), crate::data::format_bytes(size)));
                }
                if self.is_proton_asset() {
                    rows.push((t("row_build"), t("windows_via_proton").to_string()));
                }
                rows.push((
                    t("downloads"),
                    app::i18n().format_number(
                        self.details
                            .as_ref()
                            .and_then(|d| d.get("downloadCount"))
                            .and_then(Value::as_f64)
                            .unwrap_or(0.0),
                    ),
                ));
                if handles_rom && let Some(name) = &rom_name {
                    rows.push((
                        t("rom_group"),
                        rom_details
                            .as_ref()
                            .map(|d| format!("{name} ({d})"))
                            .unwrap_or_else(|| name.clone()),
                    ));
                }
                if handles_rom && !extensions.is_empty() {
                    rows.push((t("rom_format"), extensions.clone()));
                }
                let n = rows.len();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(step_title(t("install_step_location")))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                card()
                                    .p(px(16.))
                                    .flex()
                                    .items_center()
                                    .gap(px(12.))
                                    // __port-icon: a light backdrop (0.14) and
                                    // a 1px border (0.08), so dark transparent
                                    // icons stand out; the picture inside it
                                    .child(
                                        div()
                                            .size(px(48.))
                                            .flex_none()
                                            .rounded(px(8.))
                                            .border_1()
                                            .border_color(white(0.08))
                                            .overflow_hidden()
                                            .bg(white(0.14))
                                            .children(
                                                self.icon
                                                    .clone()
                                                    .map(|i| img(i).rounded(px(7.)).size_full()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .text_size(px(16.))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(hex(theme::MUTED))
                                                    .child(name),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(theme::SMALL_SIZE))
                                                    .text_color(hex(theme::SUBTLE))
                                                    .child(author),
                                            ),
                                    )
                                    // __port-tested: the medal (16) and the
                                    // level in a pill (4px 12px, gap 4,
                                    // rgba(255,255,255,.06), 12px semibold)
                                    .child(
                                        div()
                                            .flex_none()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.))
                                            .py(px(4.))
                                            .px(px(12.))
                                            .rounded_full()
                                            .bg(white(0.06))
                                            .text_size(px(theme::SMALL_SIZE))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(super::tested_medal(&tested_level, 16.))
                                            .child(t(&format!("tested_level_{tested_level}"))),
                                    ),
                            )
                            .child(div().px(px(4.)).flex().flex_col().children(
                                rows.into_iter().enumerate().map(|(i, (label, value))| {
                                    div()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .py(px(8.))
                                                .flex()
                                                .gap(px(24.))
                                                .text_size(px(theme::SMALL_SIZE))
                                                .child(
                                                    div()
                                                        .flex_none()
                                                        .text_color(hex(theme::SUBTLE))
                                                        .child(label),
                                                )
                                                // dd: right-aligned, wrapping
                                                // (the PS4 ports' long ROM
                                                // requirements)
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_right()
                                                        .text_color(hex(theme::MUTED))
                                                        .child(value),
                                                ),
                                        )
                                        .when(i + 1 < n, |d| {
                                            d.child(div().h(px(1.)).bg(white(0.05)))
                                        })
                                }),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_color(hex(theme::BODY))
                                    .child(t("install_location_label")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .h(px(40.))
                                            .px(px(8.))
                                            .rounded(px(8.))
                                            .border_1()
                                            .border_color(if enough {
                                                theme::border()
                                            } else {
                                                hex(theme::DANGER)
                                            })
                                            .bg(hex(theme::DARK_BACKGROUND))
                                            .flex()
                                            .items_center()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(theme::BUTTON_SIZE))
                                            .text_color(hex(0xdadbe1))
                                            .child(parent),
                                    )
                                    .child(
                                        button("recomp-change-location", ButtonTheme::Outline)
                                            .label(t("install_location_change"))
                                            .on_click(cx.listener(|page, _, _, cx| {
                                                page.change_location(cx)
                                            })),
                                    ),
                            )
                            .when(!enough, |d| {
                                d.child(
                                    div()
                                        .text_size(px(11.67))
                                        .text_color(hex(theme::ERROR))
                                        .child(t("install_not_enough_space")),
                                )
                            }),
                    )
                    .into_any_element()
            }
            "rom" => {
                let needs = self.rom_needs_line();
                let file = shown
                    .as_ref()
                    .and_then(|f| Path::new(f).file_name())
                    .map(|n| n.to_string_lossy().into_owned());
                let folder = shown
                    .as_ref()
                    .and_then(|f| Path::new(f).parent())
                    .map(|p| p.to_string_lossy().into_owned());
                let choice =
                    |id: &'static str, title: SharedString, info: SharedString, enabled: bool| {
                        card()
                            .id(id)
                            .p(px(16.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .transitions(|t| t.bg(millis(200).with_easing(ease)))
                            .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(white(0.06))))
                            .when(!enabled, |d| {
                                d.opacity(0.5)
                                    .cursor(gpui::CursorStyle::OperationNotAllowed)
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(theme::SMALL_SIZE))
                                            .text_color(hex(theme::SUBTLE))
                                            .child(info),
                                    ),
                            )
                            .child(
                                svg()
                                    .path(icon("chevron-right"))
                                    .size(px(16.))
                                    .text_color(hex(theme::SUBTLE)),
                            )
                    };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(step_title(t("install_step_rom")))
                    .children(needs)
                    .child(match file.filter(|_| !rom_downloading) {
                        _ if rom_downloading => div().into_any_element(),
                        Some(file) => card()
                            .p(px(16.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(file),
                                    )
                                    .child(
                                        div()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(theme::SMALL_SIZE))
                                            .text_color(hex(theme::SUBTLE))
                                            .child(folder.unwrap_or_default()),
                                    ),
                            )
                            .child(
                                button("recomp-change-file", ButtonTheme::Outline)
                                    .label(t("rom_change_file"))
                                    .on_click(cx.listener(|page, _, _, cx| {
                                        if let Some(install) = page.install.as_mut() {
                                            install.picked = None;
                                            install.skip_library = true;
                                        }
                                        cx.notify();
                                    })),
                            )
                            .into_any_element(),
                        None => div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                choice(
                                    "recomp-rom-download",
                                    t("rom_choice_download"),
                                    app::i18n()
                                        .t_count(
                                            "recompilation.rom_sources_count",
                                            rom_sources_count as f64,
                                            &[],
                                        )
                                        .into(),
                                    true,
                                )
                                .on_click(cx.listener(
                                    |page, _, _, cx| {
                                        if let Some(install) = page.install.as_mut() {
                                            install.step = "sources";
                                        }
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                choice(
                                    "recomp-rom-file",
                                    t("rom_choice_file"),
                                    choice_info.clone().into(),
                                    true,
                                )
                                .on_click(cx.listener(|page, _, _, cx| page.pick_rom_file(cx))),
                            )
                            .into_any_element(),
                    })
                    .children(rom_status)
                    .children(status(shown_value))
                    .when(rom_downloading, |d| {
                        d.child(waiting_note(t("install_waiting")))
                    })
                    .into_any_element()
            }
            // the update step: the game update a port requires, as a PKG
            "update" => div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(step_title(t("install_step_update")))
                .child(
                    div()
                        .line_height(px(22.))
                        .text_color(hex(theme::SUBTLE))
                        .child(tw(
                            "rom_update_step_intro",
                            &[
                                ("name", self.detail("/name").into()),
                                ("version", required_version.clone().into()),
                            ],
                        )),
                )
                .when(!rom_downloading, |d| {
                    d.child(
                        card()
                            .id("recomp-update-pkg")
                            .p(px(16.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .cursor_pointer()
                            .transitions(|t| t.bg(millis(200).with_easing(ease)))
                            .hover(|s| s.bg(white(0.06)))
                            .on_click(cx.listener(|page, _, _, cx| page.pick_update_pkg(cx)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(t("rom_update_choose")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(theme::SMALL_SIZE))
                                            .text_color(hex(theme::SUBTLE))
                                            .child(".pkg"),
                                    ),
                            )
                            .child(
                                svg()
                                    .path(icon("chevron-right"))
                                    .size(px(16.))
                                    .text_color(hex(theme::SUBTLE)),
                            ),
                    )
                })
                .children(rom_status)
                .children(status(shown_value))
                .into_any_element(),
            // the sources step: the ROM sources panel
            "sources" => div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(step_title(t("rom_choice_download")))
                .child(self.render_rom_sources(false, cx))
                .into_any_element(),
            "prepare" => div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(step_title(t("prepare_title")))
                .child(
                    div()
                        .line_height(px(22.))
                        .text_color(hex(theme::SUBTLE))
                        .child(t("prepare_intro")),
                )
                // the ROM's status, then the port's
                .children(rom_status)
                .children(status(shown_value))
                // recompilation-install__prepare-error: a box like a status
                // line's, the message and Try again apart
                .when(prepare_error, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(16.))
                            .p(px(16.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(white(0.06))
                            .bg(hex(theme::BACKGROUND))
                            .text_size(px(theme::HINT_SIZE))
                            .text_color(hex(theme::MUTED))
                            .child(div().min_w_0().child(t("prepare_failed")))
                            .child(
                                button("recomp-prepare-retry", ButtonTheme::Outline)
                                    .label(t("prepare_retry"))
                                    .on_click(
                                        cx.listener(|page, _, _, cx| page.start_preparing(cx)),
                                    ),
                            ),
                    )
                })
                .when(!prepare_error && prepare_started, |d| {
                    d.child(status_line(
                        prepare_label.clone(),
                        prepare_detail.clone(),
                        false,
                        prepare_reveal,
                        shown_value,
                        started,
                    ))
                })
                .when(!prepare_error, |d| {
                    d.child(waiting_note(if prepare_started {
                        t("prepare_can_close")
                    } else {
                        t("install_waiting")
                    }))
                })
                .into_any_element(),
            _ => {
                let name = self.detail("/name");
                // setup-modal__done: flex 1, centered both ways
                div()
                    .flex_1()
                    .py(px(24.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(16.))
                    .child(
                        // setup-modal__done-check with
                        // recompilation-install__done-check's #424244 under
                        // the 3px inset disc (not the classics rainbow)
                        div()
                            .relative()
                            .size(px(72.))
                            .rounded_full()
                            .bg(hex(0x424244))
                            .child(
                                div()
                                    .absolute()
                                    .top(px(3.))
                                    .left(px(3.))
                                    .size(px(66.))
                                    .rounded_full()
                                    .bg(hex(theme::BACKGROUND)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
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
                            .child(if can_play {
                                t("install_done_title")
                            } else {
                                t("install_wait_title")
                            }),
                    )
                    // setup-modal__done-body: max-width 440px, line-height 22px
                    .child(
                        div()
                            .max_w(px(440.))
                            .line_height(px(22.))
                            .text_color(hex(theme::SUBTLE))
                            .text_center()
                            .child(if can_play {
                                tw("install_ready", &[("name", name.into())])
                            } else if needs_port_update {
                                t("link_folder_update_first")
                            } else {
                                t("install_waiting")
                            }),
                    )
                    .when(!handles_rom, |d| {
                        d.child(
                            div()
                                .max_w(px(440.))
                                .line_height(px(22.))
                                .text_color(hex(theme::SUBTLE))
                                .text_center()
                                .child(t("install_port_asks_rom")),
                        )
                    })
                    // recompilation-install__waiting: a column, 8px apart
                    .when(!can_play, |d| {
                        d.child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .children(rom_status)
                                .children(status(shown_value)),
                        )
                    })
                    .into_any_element()
            }
        };
        let can_close = step == "done"
            || (step == "rom" && rom_downloading)
            || (step == "prepare" && !prepare_error);
        let launching = self.launching;
        // the footer: the step dashes, Close and Continue (Play when done)
        let footer =
            div()
                .pt(px(24.))
                .flex()
                .flex_col()
                .child(div().h(px(1.)).bg(white(0.06)))
                .child(
                    div()
                        .pt(px(16.))
                        .pb(px(4.))
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .items_center()
                                // Back: the sources step, and the update step
                                // when Continue led there (not Play)
                                .when(
                                    step == "sources" || (step == "update" && !open_on_update),
                                    |d| {
                                        d.child(
                                            button("recomp-sources-back", ButtonTheme::Outline)
                                                .label(app::tr("settings.setup_back"))
                                                .on_click(cx.listener(|page, _, _, cx| {
                                                    if let Some(install) = page.install.as_mut() {
                                                        install.step = "rom";
                                                    }
                                                    cx.notify();
                                                })),
                                        )
                                    },
                                ),
                        )
                        .child(div().flex().items_center().gap(px(8.)).children(
                            (0..order.len()).map(|i| {
                                div()
                                    .w(px(24.))
                                    .h(px(4.))
                                    .rounded(px(2.))
                                    .bg(if i <= step_index {
                                        hex(0xc0c1c7)
                                    } else {
                                        hex(0x424244)
                                    })
                            }),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .justify_end()
                                .gap(px(8.))
                                .when(can_close, |d| {
                                    d.child(
                                        button("recomp-close-modal", ButtonTheme::Outline)
                                            .label(t("close"))
                                            .on_click(cx.listener(|page, _, _, cx| {
                                                page.close_install_modal(cx)
                                            })),
                                    )
                                })
                                .when(matches!(step, "location" | "rom"), |d| {
                                    d.child(
                                        button("recomp-continue", ButtonTheme::Primary)
                                            .label(app::tr("settings.setup_continue"))
                                            .disabled(!continue_enabled)
                                            .on_click(cx.listener(|page, _, _, cx| {
                                                page.modal_continue(cx)
                                            })),
                                    )
                                })
                                .when(step == "done", |d| {
                                    d.child(
                                        button("recomp-done-play", ButtonTheme::Primary)
                                            .glyph("play", 16.)
                                            .label(t("play"))
                                            .disabled(!can_play || launching)
                                            .on_click(cx.listener(|page, _, _, cx| {
                                                page.close_install_modal(cx);
                                                page.run_play(cx);
                                            })),
                                    )
                                }),
                        ),
                );
        // .setup-modal.recompilation-install: 560px wide; its min-height is
        // recompilation-install's 0 (setup-modal's 480px doesn't apply)
        let content = div()
            .w(px(560.))
            .flex()
            .flex_col()
            .child(div().flex_1().flex().flex_col().gap(px(16.)).child(body))
            .child(footer);
        let description = free.map(|f| {
            tw(
                "install_free_space",
                &[("size", crate::data::format_bytes(f as f64).into())],
            )
        });
        let anim = &self.install.as_ref()?.anim;
        let weak = cx.entity().downgrade();
        let frame = modal_frame_setup(
            "recompilation-install",
            ModalSpec {
                title,
                description,
                large: false,
                no_padding: false,
                count: None,
            },
            anim,
            now,
            content.into_any_element(),
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.close_install_modal(cx));
            },
        );
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            frame,
        ))
    }
}
