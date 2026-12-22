//! The classics ROM scans: the progress in the scan modal, run in the
//! background or cancelled. There are two slots: an emulator's scan (one
//! system at a time) and RetroArch's, which run side by side.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FontWeight, Global, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
    div, img, prelude::*, px, svg,
};
use hydra_emulators::import::{self, FolderInput, ImportResult, Progress};
use hydra_emulators::retroarch_import;

use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::modal::{ModalAnim, ModalSpec};
use crate::components::{ButtonTheme, button, toast};
use crate::theme::{self, hex, white};
use crate::ui_thread;

fn t(key: &str) -> SharedString {
    tr(&format!("settings.{key}"))
}

#[derive(Default)]
struct Run {
    /// "scanning" | "matching" | "done"
    phase: &'static str,
    processed: usize,
    total: usize,
    percent: f32,
    file: Option<String>,
    status: Option<&'static str>,
    games: String,
    storage: String,
    unmatched: Vec<(String, &'static str)>,
}

pub struct Scan {
    active: bool,
    done: bool,
    system: String,
    signal: Option<Arc<AtomicBool>>,
    run: Run,
    modal: Option<ModalAnim>,
    unmatched_open: bool,
    started: Instant,
    shown_percent: theme::Tween,
    /// Bumped when a scan settles (the views that list ROMs reload).
    pub settled: u64,
    /// The finished scan's matched games.
    matched: usize,
    /// The failed scan's message, until a view takes it.
    error: Option<String>,
}

/// The two scan slots: the emulators' and RetroArch's.
struct ScanGlobal {
    emulators: Entity<Scan>,
    retroarch: Entity<Scan>,
}

impl Global for ScanGlobal {}

fn new_scan() -> Scan {
    Scan {
        active: false,
        done: false,
        system: String::new(),
        signal: None,
        run: Run::default(),
        modal: None,
        unmatched_open: false,
        started: Instant::now(),
        shown_percent: theme::Tween::new(0.0, 150.0, theme::ease),
        settled: 0,
        matched: 0,
        error: None,
    }
}

pub fn install(cx: &mut App) {
    let emulators = cx.new(|_| new_scan());
    let retroarch = cx.new(|_| new_scan());
    cx.set_global(ScanGlobal {
        emulators,
        retroarch,
    });
    // HYDRA_DEV_SCAN_BOTH=<system>: that emulator's scan and RetroArch's
    // start side by side, their modals open, without ROM folders (pair it
    // with HYDRA_DEV_SCAN_HOLD to see them running)
    if let Ok(system) = std::env::var("HYDRA_DEV_SCAN_BOTH") {
        cx.defer(move |cx| {
            start(&system, Vec::new(), true, cx);
            start("retroarch", Vec::new(), true, cx);
        });
    }
}

/// Both scans (the shell draws their modals at window level; views that
/// follow any scan observe both).
pub fn entities(cx: &App) -> Vec<Entity<Scan>> {
    cx.try_global::<ScanGlobal>()
        .map(|g| vec![g.emulators.clone(), g.retroarch.clone()])
        .unwrap_or_default()
}

/// The RetroArch scan's slot, or the emulators' one.
pub fn slot(retroarch: bool, cx: &App) -> Option<Entity<Scan>> {
    cx.try_global::<ScanGlobal>().map(|g| {
        if retroarch {
            g.retroarch.clone()
        } else {
            g.emulators.clone()
        }
    })
}

fn slot_for(system: &str, cx: &App) -> Option<Entity<Scan>> {
    slot(system == "retroarch", cx)
}

/// Both scans' settle counts together (a view reloads when either settles).
pub fn settled(cx: &App) -> u64 {
    entities(cx).iter().map(|e| e.read(cx).settled).sum()
}

/// An emulator's import is running (the RetroArch import doesn't count).
/// HYDRA_DEV_CLASSICS_IMPORTING=1 holds it on (no scan runs).
pub fn is_importing(cx: &App) -> bool {
    static DEV: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DEV.get_or_init(|| std::env::var_os("HYDRA_DEV_CLASSICS_IMPORTING").is_some())
        || is_active_kind(false, cx)
}

/// A scan is running: the RetroArch scan, or an emulator's (any system).
pub fn is_active_kind(retroarch: bool, cx: &App) -> bool {
    slot(retroarch, cx).is_some_and(|e| e.read(cx).active)
}

/// A scan is running for this system.
pub fn is_active_for(system: &str, cx: &App) -> bool {
    slot_for(system, cx).is_some_and(|e| {
        let s = e.read(cx);
        s.active && s.system == system
    })
}

fn format_number(n: f64) -> String {
    app::i18n().format_number(n)
}

/// The scan's own byte format: a whole number from 100 up (and for bytes),
/// else one decimal, rounded, not the shared helper's truncation.
fn scan_bytes(bytes: f64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes.is_nan() || bytes <= 0.0 {
        return "0 B".into();
    }
    let i = ((bytes.ln() / 1024f64.ln()).floor().max(0.0) as usize).min(UNITS.len() - 1);
    let value = bytes / 1024f64.powi(i as i32);
    if value >= 100.0 || i == 0 {
        format!("{value:.0} {}", UNITS[i])
    } else {
        format!("{value:.1} {}", UNITS[i])
    }
}

/// The emulator's import (or the RetroArch import) on a worker.
/// Its own kind's running scan keeps it from starting (the controls that
/// start one are held meanwhile); the other kind's scan runs on beside it.
pub fn start(system: &str, folders: Vec<(String, bool)>, open: bool, cx: &mut App) {
    start_then(system, folders, open, None, cx);
}

/// What a caller does once its scan settles (Big Picture's answers to an
/// added ROM folder or a rescan): the import's result, or the failure's
/// message.
pub type Settled = Box<dyn FnOnce(Result<&ImportResult, &str>, &mut App) + Send>;

/// `start`, then `settled` once this scan finished or failed (not when
/// another scan of its kind was running: nothing starts then). Returns
/// whether it started.
pub fn start_then(
    system: &str,
    folders: Vec<(String, bool)>,
    open: bool,
    settled: Option<Settled>,
    cx: &mut App,
) -> bool {
    let Some(entity) = slot_for(system, cx) else {
        return false;
    };
    if entity.read(cx).active {
        return false;
    }
    let signal = Arc::new(AtomicBool::new(false));
    entity.update(cx, |s, cx| {
        s.active = true;
        s.done = false;
        s.error = None;
        s.system = system.to_string();
        s.signal = Some(signal.clone());
        s.run = Run {
            phase: "scanning",
            games: "0".into(),
            storage: scan_bytes(0.0),
            ..Default::default()
        };
        // HYDRA_DEV_SCAN_UNMATCHED_OPEN=1: the unmatched list starts open
        // (screenshots of the done step)
        s.unmatched_open = std::env::var_os("HYDRA_DEV_SCAN_UNMATCHED_OPEN").is_some();
        s.started = Instant::now();
        s.shown_percent.jump(0.0);
        if open {
            s.modal = Some(ModalAnim::opening());
        }
        cx.notify();
    });
    let language = app::i18n()
        .language()
        .split('-')
        .next()
        .unwrap_or("en")
        .to_string();
    let (db, api) = (app::db(), app::api());
    let system = system.to_string();
    let weak = entity.downgrade();
    let progress_weak = weak.clone();
    ui_thread::spawn(
        "classics-scan",
        move || {
            let inputs: Vec<FolderInput> = folders
                .into_iter()
                .map(|(path, scan_subfolders)| FolderInput {
                    path,
                    scan_subfolders,
                })
                .collect();
            let progress = move |p: Progress| {
                let weak = progress_weak.clone();
                ui_thread::invoke(move |cx| {
                    let _ = weak.update(cx, |s, cx| s.on_progress(p, cx));
                });
            };
            // HYDRA_DEV_SCAN_FAIL=<message>: the scan fails at once (screenshots)
            if let Ok(message) = std::env::var("HYDRA_DEV_SCAN_FAIL") {
                return Err(message);
            }
            // HYDRA_DEV_SCAN_HOLD=<seconds>: the scan holds at 42% first
            // (screenshots of a running scan)
            if let Some(seconds) = std::env::var("HYDRA_DEV_SCAN_HOLD")
                .ok()
                .and_then(|s| s.parse::<u64>().ok())
            {
                progress(Progress {
                    phase: "scanning",
                    processed: 42,
                    total: 100,
                    percent: 42.0,
                    current_file: Some("Held Game.iso".into()),
                    status: None,
                    discovered: 42,
                    matched: 0,
                    size_bytes: 0.0,
                });
                std::thread::sleep(std::time::Duration::from_secs(seconds));
            }
            // a panic in the import fails the scan with its message
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> ImportResult {
                if system == "retroarch" {
                    retroarch_import::run_retroarch_import(
                        &db, &api, &inputs, &language, &signal, progress,
                    )
                } else {
                    import::run_launchbox_import(
                        &db, &api, &system, &inputs, &language, &signal, progress,
                    )
                }
            }))
            .map_err(|panic| {
                panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "The scan failed".into())
            })
        },
        move |result, cx| {
            let _ = weak.update(cx, |s, cx| match &result {
                Ok(result) => s.on_done(result.clone(), cx),
                Err(message) => s.on_error(message.clone(), cx),
            });
            // the library reloads
            crate::shell::reload_library(cx);
            if let Some(settled) = settled {
                settled(result.as_ref().map_err(String::as_str), cx);
            }
        },
    );
    true
}

impl Scan {
    /// (system, done, matched)
    fn clone_outcome(&self) -> (String, bool, usize) {
        (self.system.clone(), self.done, self.matched)
    }

    fn on_progress(&mut self, p: Progress, cx: &mut Context<Self>) {
        self.run.phase = p.phase;
        self.run.processed = p.processed;
        self.run.total = p.total;
        self.run.percent = p.percent as f32;
        self.run.file = p.current_file;
        self.run.status = p.status;
        // the games count: matched once there are matches, else discovered
        let games = if p.matched > 0 {
            p.matched
        } else {
            p.discovered
        };
        self.run.games = format_number(games as f64);
        self.run.storage = scan_bytes(p.size_bytes);
        cx.notify();
    }

    fn on_done(&mut self, result: ImportResult, cx: &mut Context<Self>) {
        self.active = false;
        self.signal = None;
        self.settled += 1;
        self.matched = result.matched;
        if result.cancelled {
            // a cancelled scan closes the modal
            if let Some(anim) = self.modal.as_mut() {
                anim.close();
            }
        } else {
            self.done = true;
            self.run.phase = "done";
            self.run.percent = 100.0;
            self.run.games = format_number(result.matched as f64);
            self.run.storage = scan_bytes(result.size_bytes);
            self.run.unmatched = result
                .unmatched_files
                .iter()
                .map(|f| (f.name.clone(), f.reason))
                .collect();
            // the PS4 PKG files the scan skipped
            let pkg_note = (result.unsupported_packages > 0).then(|| {
                crate::app::tr_count(
                    "app.ps4_pkg_not_supported",
                    result.unsupported_packages as f64,
                    &[],
                )
            });
            // the scan-complete toast while that system's emulator page is
            // open (emulation_detail::current_target), a warning with the
            // PKG note when PKGs were skipped (both share one toast slot)
            if detail_shows(&self.system, cx) {
                let summary = tr_with(
                    "settings.scan_complete_toast",
                    &[
                        ("matched", (result.matched as f64).into()),
                        ("unmatched", (result.unmatched as f64).into()),
                    ],
                );
                match pkg_note {
                    Some(note) => toast::show(
                        toast::Kind::Warning,
                        summary,
                        Some(note),
                        toast::DEFAULT_MS,
                        cx,
                    ),
                    None => toast::success(summary, cx),
                }
            } else if let Some(note) = pkg_note {
                toast::warning(note, cx);
            }
        }
        cx.notify();
    }

    /// The scan state resets (the modal goes) and keeps the message.
    fn on_error(&mut self, message: String, cx: &mut Context<Self>) {
        log::error!("Classics scan failed: {message}");
        self.active = false;
        self.done = false;
        self.signal = None;
        self.settled += 1;
        self.matched = 0;
        self.run = Run::default();
        if let Some(anim) = self.modal.as_mut() {
            anim.close();
        }
        self.error = Some(message);
        cx.notify();
    }

    fn cancel(&mut self) {
        if let Some(signal) = &self.signal {
            signal.store(true, Ordering::Relaxed);
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(anim) = self.modal.as_mut() {
            anim.close();
        }
        cx.notify();
    }

    /// The scan's status line, the bar and the counts; `footer` adds the
    /// scan modal's own buttons (the setup wizard has its footer).
    fn body(&mut self, now: Instant, footer: bool, cx: &mut Context<Self>) -> AnyElement {
        let system = if self.system == "retroarch" {
            "RetroArch".to_string()
        } else {
            self.system.to_uppercase()
        };
        let done = self.done;
        let r = &self.run;
        let phase_label = if done {
            t("setup_scan_complete")
        } else if r.phase == "scanning" {
            t("setup_scanning")
        } else {
            t("setup_matching")
        };
        let count = tr_with(
            "settings.setup_scan_count",
            &[
                ("processed", r.processed.to_string().into()),
                ("total", r.total.max(r.processed).to_string().into()),
            ],
        );
        let indeterminate = !done && r.total == 0;
        self.shown_percent
            .set((r.percent / 100.0).clamp(0.0, 1.0), now);
        let shown = self.shown_percent.value(now);
        let bar_fill = if indeterminate {
            let t = (self.started.elapsed().as_secs_f32() / 1.1).fract();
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
        } else {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .w(gpui::relative(shown))
        };
        let spinner_step =
            ((self.started.elapsed().as_secs_f32() / 0.9).fract() * 8.0).floor() as usize % 8;
        let r = &self.run;
        let file_line = (!done).then(|| r.file.clone()).flatten().map(|file| {
            let (label, color) = match r.status {
                Some("matched") => (Some(t("setup_match_matched")), hex(theme::MUTED)),
                Some("wrong_platform") => (Some(t("setup_match_wrong_platform")), hex(0xf6746b)),
                Some(_) => (Some(t("setup_match_unmatched")), hex(theme::SUBTLE)),
                None => (None, hex(theme::SUBTLE)),
            };
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(theme::HINT_SIZE))
                .font_family(theme::monospace())
                // the monospace font's own normal line height (Consolas at
                // 13px: a 15px row), not Noto Sans' inherited one
                .line_height(px(15.))
                .child(
                    svg()
                        .path(icon("file-directory-14"))
                        .size(px(14.))
                        .flex_none()
                        .text_color(hex(theme::SUBTLE)),
                )
                .child(
                    // shrinks but never grows: the status follows the name
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(hex(theme::MUTED))
                        .child(file),
                )
                .children(label.map(|l| {
                    div()
                        .flex_none()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color)
                        .child(format!("→ {l}"))
                }))
        });
        let stat = |glyph: &'static str, label: SharedString, value: String| {
            div()
                .flex_1()
                .rounded(px(8.))
                .border_1()
                .border_color(white(0.06))
                .bg(hex(theme::DARK_BACKGROUND))
                // a 17px inset: the 1px border, then 16px of padding
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            svg()
                                .path(icon(glyph))
                                .size(px(16.))
                                .text_color(hex(theme::SUBTLE)),
                        )
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(hex(theme::SUBTLE))
                                .child(label),
                        ),
                )
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::BOLD)
                        .letter_spacing(px(-0.21))
                        .text_color(hex(theme::MUTED))
                        .child(value),
                )
        };
        let unmatched = (done && !r.unmatched.is_empty()).then(|| {
            let open = self.unmatched_open;
            let rows = div()
                .px(px(17.))
                .pb(px(13.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(r.unmatched.iter().map(|(name, reason)| {
                    // washed out for the wrong platform and skipped PKGs
                    let wrong = matches!(
                        *reason,
                        "wrong_platform" | "unsupported_package" | "update_package" | "dlc_package"
                    );
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .font_family(theme::monospace())
                        .child(
                            svg()
                                .path(icon("file-directory-14"))
                                .size(px(14.))
                                .flex_none()
                                .text_color(hex(theme::SUBTLE)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(theme::SMALL_SIZE))
                                // Consolas' normal line height at 12px
                                .line_height(px(14.))
                                .text_color(hex(theme::BODY))
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(theme::TINY_SIZE))
                                .line_height(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if wrong {
                                    hex(0xf6746b)
                                } else {
                                    hex(theme::SUBTLE)
                                })
                                .child(match *reason {
                                    "wrong_platform" => t("setup_match_wrong_platform"),
                                    "unsupported_package" => t("setup_match_unsupported_package"),
                                    "update_package" => t("setup_match_update_package"),
                                    "dlc_package" => t("setup_match_dlc_package"),
                                    _ => t("setup_match_unmatched"),
                                }),
                        )
                }));
            let count = r.unmatched.len();
            div()
                .rounded(px(8.))
                .border_1()
                .border_color(white(0.06))
                .bg(hex(theme::BACKGROUND))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("scan-unmatched-header")
                        .group("scan-unmatched-header")
                        .px(px(16.))
                        .py(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .cursor_pointer()
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.unmatched_open = !s.unmatched_open;
                            cx.notify();
                        }))
                        .child(
                            svg()
                                .path(icon(if open {
                                    "chevron-down-14"
                                } else {
                                    "chevron-right-12"
                                }))
                                .size(px(14.))
                                .text_color(hex(theme::SUBTLE))
                                .group_hover("scan-unmatched-header", |s| {
                                    s.text_color(hex(theme::MUTED))
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(theme::HINT_SIZE))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::SUBTLE))
                                .group_hover("scan-unmatched-header", |s| {
                                    s.text_color(hex(theme::MUTED))
                                })
                                .child(app::i18n().t_count(
                                    "settings.setup_unmatched_title",
                                    count as f64,
                                    &[],
                                )),
                        ),
                )
                .when(open, |d| {
                    d.child(
                        div()
                            .id("scan-unmatched-list")
                            .max_h(px(180.))
                            .overflow_y_scroll()
                            .child(rows),
                    )
                })
        });
        div()
            // the setup modal: up to 560px of a modal that fits its content
            // (the one-line intro makes it ~545px)
            .max_w(px(560.))
            .min_w(px(366.))
            // the scan modal is 480px tall with its buttons; inside the setup
            // wizard, the wizard's own body, which has the 480px
            .when(footer, |d| d.min_h(px(480.)))
            .when(!footer, |d| d.flex_1())
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .letter_spacing(px(-0.21))
                            .text_color(hex(theme::MUTED))
                            .child(tr_with(
                                "settings.setup_scan_title",
                                &[("system", system.into())],
                            )),
                    )
                    .child(
                        div()
                            .line_height(px(22.))
                            .text_color(hex(theme::SUBTLE))
                            .child(t("setup_scan_intro")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .text_size(px(theme::HINT_SIZE))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(if done {
                                        svg()
                                            .path(icon("check-circle-fill-14"))
                                            .size(px(14.))
                                            .text_color(hex(theme::SUBTLE))
                                            .into_any_element()
                                    } else {
                                        img(spinner(spinner_step)).size(px(14.)).into_any_element()
                                    })
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(phase_label),
                                    ),
                            )
                            .child(div().text_color(hex(0xc0c1c7)).child(count)),
                    )
                    .child(
                        div()
                            .relative()
                            .h(px(6.))
                            .rounded(px(3.))
                            .bg(hex(0x323237))
                            .overflow_hidden()
                            .child(bar_fill.rounded(px(3.)).bg(hex(theme::MUTED))),
                    )
                    .children(file_line)
                    .child(
                        div()
                            .flex()
                            .gap(px(12.))
                            .child(stat(
                                "emulation-gamepad-16",
                                t("stat_games"),
                                r.games.clone(),
                            ))
                            .child(stat("database-16", t("stat_storage"), r.storage.clone())),
                    )
                    .children(unmatched)
                    .child(div().flex_1())
                    .when(!done, |d| {
                        d.child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .text_center()
                                .child(t("setup_scan_keep_open")),
                        )
                    }),
            )
            .when(footer, |d| {
                d.child(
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
                                .justify_end()
                                .gap(px(8.))
                                .when(self.active, |d| {
                                    d.child(
                                        button("scan-cancel", ButtonTheme::Outline)
                                            .label(t("setup_cancel_scan"))
                                            .on_click(cx.listener(|s, _, _, _| s.cancel())),
                                    )
                                    .child(
                                        button("scan-background", ButtonTheme::Outline)
                                            .label(t("setup_run_in_background"))
                                            .on_click(cx.listener(|s, _, _, cx| s.close(cx))),
                                    )
                                })
                                .when(done, |d| {
                                    d.child(
                                        button("scan-continue", ButtonTheme::Primary)
                                            .label(t("setup_continue"))
                                            .on_click(cx.listener(|s, _, _, cx| s.close(cx))),
                                    )
                                }),
                        ),
                )
            })
            .into_any_element()
    }
}

/// The running or finished scan for `system`, drawn inside the setup
/// wizard: its content without the modal's buttons.
pub fn embedded(system: &str, now: Instant, cx: &mut App) -> Option<AnyElement> {
    let entity = slot_for(system, cx)?;
    if entity.read(cx).system != system {
        return None;
    }
    Some(entity.update(cx, |s, cx| s.body(now, false, cx)))
}

/// The indicator of a scan run in the background: "Scanning PS2" and its
/// percent; a click shows the scan modal again. `retroarch` picks the
/// RetroArch scan, else an emulator's.
pub fn indicator(retroarch: bool, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let entity = slot(retroarch, cx)?;
    let s = entity.read(cx);
    let modal_visible = s.modal.as_ref().is_some_and(|a| !a.closing);
    if !s.active || modal_visible || (s.system == "retroarch") != retroarch || s.system.is_empty() {
        return None;
    }
    // the spinner turns
    window.request_animation_frame();
    let system: SharedString = if retroarch {
        "RetroArch".into()
    } else {
        s.system.to_uppercase().into()
    };
    let percent = s.run.percent.round() as i64;
    let step = (s.started.elapsed().as_millis() / (900 / 8)) as usize;
    let weak = entity.downgrade();
    Some(
        div()
            .id("classics-scan-indicator")
            .group("classics-scan-indicator")
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.))
            .py(px(12.))
            .px(px(16.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .text_size(px(theme::HINT_SIZE))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                let _ = weak.update(cx, |s, cx| {
                    s.modal = Some(ModalAnim::opening());
                    cx.notify();
                });
            })
            .child(img(spinner(step)).size(px(13.)).flex_none())
            .child(
                div()
                    .id("classics-scan-indicator-label")
                    .whitespace_nowrap()
                    .text_color(hex(theme::BODY))
                    .group_hover("classics-scan-indicator", |s| {
                        s.text_color(hex(theme::MUTED))
                    })
                    .child(tr_with(
                        "settings.scanning_system_label",
                        &[("system", system.to_string().into())],
                    )),
            )
            .child(
                div()
                    .ml_auto()
                    .text_color(hex(theme::MUTED))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{percent}%")),
            )
            .into_any_element(),
    )
}

/// `system`'s scan outcome: Some(matched) once it finished, None while it
/// runs (or after a cancel).
pub fn finished(system: &str, cx: &App) -> Option<usize> {
    let s = slot_for(system, cx)?.read(cx).clone_outcome();
    (s.0 == system && s.1).then_some(s.2)
}

/// `system`'s failed scan message, taken (a view shows it once).
pub fn take_error(system: &str, cx: &mut App) -> Option<String> {
    let entity = slot_for(system, cx)?;
    if entity.read(cx).system != system || entity.read(cx).error.is_none() {
        return None;
    }
    entity.update(cx, |s, _| s.error.take())
}

/// Cancel `system`'s running scan (setup_cancel_scan).
pub fn cancel(system: &str, cx: &mut App) {
    if let Some(entity) = slot_for(system, cx) {
        entity.update(cx, |s, _| {
            if s.system == system {
                s.cancel();
            }
        });
    }
}

/// The spinner: the eight-colour wheel turning in 45deg steps every
/// 900ms / 8 (GPUI can't turn images, so each step is its own SVG).
fn spinner(step: usize) -> Arc<gpui::Image> {
    thread_local! {
        static FRAMES: Vec<Arc<gpui::Image>> = {
            let source = std::str::from_utf8(crate::assets::bytes("images/classics-spinner.svg").unwrap_or_default())
                .unwrap_or_default()
                .to_string();
            (0..8)
                .map(|i| {
                    let open = source.find('>').map(|i| i + 1).unwrap_or(0);
                    let close = source.rfind("</svg>").unwrap_or(source.len());
                    let svg = format!(
                        "{}<g transform=\"rotate({} 12 12)\">{}</g></svg>",
                        &source[..open],
                        i * 45,
                        &source[open..close]
                    );
                    Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Svg, svg.into_bytes()))
                })
                .collect()
        };
    }
    FRAMES.with(|f| f[step % f.len().max(1)].clone())
}

impl Render for Scan {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.modal.as_ref().is_some_and(|a| a.done(now)) {
            self.modal = None;
        }
        if self.modal.is_none() {
            return div().into_any_element();
        }
        // the spinner, the bar and the modal's own animation
        window.request_animation_frame();
        let system = if self.system == "retroarch" {
            "RetroArch".to_string()
        } else {
            self.system.to_uppercase()
        };
        let body = self.body(now, true, cx);
        let anim = self.modal.as_ref().expect("checked");
        let weak = cx.entity().downgrade();
        // a click outside doesn't close it
        crate::components::modal::modal_frame_pinned(
            if self.system == "retroarch" {
                "retroarch-scan"
            } else {
                "classics-scan"
            },
            ModalSpec {
                title: tr_with("settings.setup_modal_title", &[("system", system.into())]),
                description: None,
                large: false,
                no_padding: false,
                count: None,
            },
            anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |s, cx| s.close(cx));
            },
        )
        .into_any_element()
    }
}

thread_local! {
    /// The emulator the settings' detail view shows (none when it's closed).
    static DETAIL_TARGET: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The settings page reports its open emulator detail (or none).
pub fn note_detail_target(target: Option<String>) {
    DETAIL_TARGET.with(|t| *t.borrow_mut() = target);
}

/// The settings page is the route, on its Emulation tab, with `system`'s
/// emulator detail open (for its scan-complete toast; elsewhere only the
/// skipped PKGs get a warning).
fn detail_shows(system: &str, cx: &App) -> bool {
    crate::shell::on_settings(cx) && DETAIL_TARGET.with(|t| t.borrow().as_deref() == Some(system))
}
