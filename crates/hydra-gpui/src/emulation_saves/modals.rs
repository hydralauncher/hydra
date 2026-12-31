//! The emulation save modals: restore, rename, and the memory card scan (on
//! the setup modal's styles).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight, Global,
    InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, actions, div, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_emulators::emulation_saves::{self as cloud, CloudSave, RestoreTarget};
use hydra_emulators::memcard::{
    Console, FormatState,
    scan::{self, Progress, ScanInput},
};

use super::{Origin, t, tw, with};
use crate::app;
use crate::assets::icon;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame, modal_frame_pinned};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button, toast};
use crate::theme::{self, Tween, hex, white};
use crate::ui_thread;

actions!(emulation_saves, [CloseEmulationSaveModal]);

pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    vec![
        gpui::KeyBinding::new(
            "escape",
            CloseEmulationSaveModal,
            Some("EmulationSaveModals > EditableText"),
        ),
        gpui::KeyBinding::new(
            "escape",
            CloseEmulationSaveModal,
            Some("EmulationSaveModals"),
        ),
    ]
}

pub(super) struct Restore {
    anim: ModalAnim,
    origin: Origin,
    platform: String,
    save: CloudSave,
    targets: Vec<RestoreTarget>,
    selected: Option<String>,
    format: Option<FormatState>,
    busy: bool,
    /// bumped per opening, so a late target list is dropped
    generation: u64,
}

pub(super) struct Rename {
    anim: ModalAnim,
    origin: Origin,
    save: CloudSave,
    busy: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Scanning,
    Matching,
    Done,
    Error,
}

pub(super) struct Scan {
    anim: ModalAnim,
    phase: Phase,
    processed: usize,
    total: usize,
    current: Option<String>,
    matched: usize,
    /// (saves, matched) once done
    summary: Option<(usize, usize)>,
    error: Option<String>,
    cancel: Arc<AtomicBool>,
    run: u64,
    shown: Tween,
    started: Instant,
}

#[derive(Default)]
pub(super) struct ModalState {
    restore: Option<Restore>,
    rename: Option<Rename>,
    scan: Option<Scan>,
    runs: u64,
}

pub struct Layers {
    focus: FocusHandle,
    rename_field: Entity<EditableTextState>,
    /// the memory cards section's search
    pub(super) search: Entity<EditableTextState>,
    _subs: [gpui::Subscription; 2],
}

struct LayersGlobal(Entity<Layers>);

impl Global for LayersGlobal {}

/// `HYDRA_DEV_MEMCARD_SCAN=<ps1|ps2>:<card file>` scans a card at startup
/// (no modal), so the stored records exist for screenshots of the game
/// options modal.
fn dev_scan() {
    let Ok(value) = std::env::var("HYDRA_DEV_MEMCARD_SCAN") else {
        return;
    };
    let Some((Some(console), path)) = value
        .split_once(':')
        .map(|(p, path)| (Console::from_platform(p), path.to_string()))
    else {
        return;
    };
    ui_thread::invoke(move |_| {
        let (api, db) = (app::api(), app::db());
        let language = app::i18n().language().to_string();
        ui_thread::spawn(
            "memcard-dev-scan",
            move || {
                let cancel = AtomicBool::new(false);
                let lookup = scan::api_lookup(&api, &language, &cancel);
                let input = ScanInput {
                    auto_detect: false,
                    manual_paths: vec![PathBuf::from(path)],
                };
                scan::run(&db, console, &input, &cancel, &lookup, &mut |_| {});
            },
            |(), cx| cx.refresh_windows(),
        );
    });
}

/// `HYDRA_DEV_EMULATOR_EXE=<system>=<executable>[;...]` sets emulators'
/// executables at startup (fixture emulators for the Saves tab's
/// screenshots; the current user data only).
fn dev_executables() {
    let Ok(value) = std::env::var("HYDRA_DEV_EMULATOR_EXE") else {
        return;
    };
    let db = app::db();
    for pair in value.split(';') {
        let Some((system, executable)) = pair.split_once('=') else {
            continue;
        };
        hydra_emulators::config::update_emulator_config(&db, system, |mut config| {
            config.executable_path = Some(executable.to_string());
            config
        });
    }
}

pub fn install(cx: &mut App) {
    dev_executables();
    dev_scan();
    let entity = cx.new(|cx| {
        let rename_field = text_state(cx);
        // the rename button follows the text
        let sub = cx.observe(&rename_field, |_: &mut Layers, _, cx| cx.notify());
        let search = text_state(cx);
        // the query resets every card's page
        let search_sub = cx.subscribe(&search, |_: &mut Layers, state, _: &TextChanged, cx| {
            let query = state.read(cx).as_str().to_string();
            crate::services::analytics::searched("emulator_saves", &query);
            with(|s| {
                s.detail.query = query;
                s.detail.pages.clear();
            });
            cx.refresh_windows();
        });
        Layers {
            focus: cx.focus_handle(),
            rename_field,
            search,
            _subs: [sub, search_sub],
        }
    });
    cx.set_global(LayersGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<Layers>> {
    cx.try_global::<LayersGlobal>().map(|g| g.0.clone())
}

fn notify(cx: &mut App) {
    if let Some(e) = entity(cx) {
        e.update(cx, |_, cx| cx.notify());
    }
    cx.refresh_windows();
}

/// The search starts empty for another emulator.
pub(super) fn clear_search(cx: &mut App) {
    if let Some(e) = entity(cx) {
        let field = e.read(cx).search.clone();
        field.update(cx, |f, cx| f.emplace("", cx));
    }
}

pub(super) fn open_restore(origin: Origin, platform: String, save: CloudSave, cx: &mut App) {
    let generation = with(|s| {
        s.modals.runs += 1;
        let generation = s.modals.runs;
        s.modals.restore = Some(Restore {
            anim: ModalAnim::opening(),
            origin,
            platform: platform.clone(),
            save,
            targets: Vec::new(),
            selected: None,
            format: None,
            busy: false,
            generation,
        });
        generation
    });
    notify(cx);
    let db = app::db();
    let metadata = with(|s| {
        s.modals
            .restore
            .as_ref()
            .and_then(|r| r.save.metadata.clone())
    });
    let downloads = super::downloads_path();
    ui_thread::spawn(
        "emulation-save-restore-targets",
        move || cloud::restore_targets(&db, &platform, metadata.as_ref(), &downloads),
        move |targets, cx| {
            let selected = with(|s| {
                let r = s.modals.restore.as_mut()?;
                if r.generation != generation {
                    return None;
                }
                r.selected = targets.first().map(|t| t.card_file_path.clone());
                r.targets = targets;
                r.selected.clone()
            });
            if let Some(selected) = selected {
                select_target(selected, cx);
            }
            notify(cx);
        },
    );
}

/// The selected card's format (formatted / unformatted / unreadable).
fn select_target(card: String, cx: &mut App) {
    let Some((platform, generation)) = with(|s| {
        let r = s.modals.restore.as_mut()?;
        r.selected = Some(card.clone());
        r.format = None;
        Some((r.platform.clone(), r.generation))
    }) else {
        return;
    };
    notify(cx);
    let target = card.clone();
    ui_thread::spawn(
        "emulation-save-inspect",
        move || cloud::inspect(&platform, &target),
        move |format, cx| {
            with(|s| {
                if let Some(r) = s.modals.restore.as_mut()
                    && r.generation == generation
                    && r.selected.as_deref() == Some(card.as_str())
                {
                    r.format = Some(format);
                }
            });
            notify(cx);
        },
    );
}

/// A picked card file joins the targets, selected.
fn pick_restore_file(_cx: &mut App) {
    let Some(console) = with(|s| {
        s.modals
            .restore
            .as_ref()
            .and_then(|r| Console::from_platform(&r.platform))
    }) else {
        return;
    };
    ui_thread::spawn(
        "emulation-save-pick-card",
        move || {
            if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                return Some(PathBuf::from(path));
            }
            crate::services::file_dialog::FileDialog::new()
                .add_filter(console.pick_filter_name(), console.pick_extensions())
                .pick_file()
        },
        move |picked, cx| {
            let Some(picked) = picked else { return };
            let chosen = picked.to_string_lossy().into_owned();
            with(|s| {
                if let Some(r) = s.modals.restore.as_mut()
                    && !r.targets.iter().any(|t| t.card_file_path == chosen)
                {
                    r.targets.push(RestoreTarget {
                        card_label: picked
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| chosen.clone()),
                        card_file_path: chosen.clone(),
                    });
                }
            });
            select_target(chosen, cx);
        },
    );
}

/// Restore the save to the selected target.
fn restore(cx: &mut App) {
    let Some((origin, platform, save, target)) = with(|s| {
        let r = s.modals.restore.as_mut()?;
        r.busy = true;
        Some((
            r.origin,
            r.platform.clone(),
            r.save.clone(),
            r.selected.clone()?,
        ))
    }) else {
        return;
    };
    notify(cx);
    let unformatted_key = if platform == "ps2" {
        "cloud_restore_unformatted_ps2"
    } else {
        "cloud_restore_unformatted"
    };
    let h = super::handles();
    let downloads = super::downloads_path();
    ui_thread::spawn(
        "emulation-save-restore",
        move || {
            let result = cloud::restore(
                &h.api,
                &h.db,
                super::http(),
                &cloud::RestoreRequest {
                    platform: &platform,
                    save_id: &save.id,
                    object_id: save.object_id.as_deref(),
                    label: save.label.as_deref(),
                    target: &target,
                    metadata: save.metadata.as_ref(),
                    source_file_name: Some(save.file_name.as_str()),
                    downloads: &downloads,
                },
            );
            // show the exported data.bin in its folder
            if let Some(location) = &result.location {
                crate::game::options::reveal(std::path::Path::new(location));
            }
            result
        },
        move |result, cx| {
            with(|s| {
                if let Some(r) = s.modals.restore.as_mut() {
                    r.busy = false;
                }
            });
            if result.ok {
                toast::success(
                    t(if result.reason == Some("manual-import-required") {
                        "cloud_restore_wii_downloaded"
                    } else {
                        "cloud_restore_success"
                    }),
                    cx,
                );
                super::reload(origin, cx);
                close_restore();
            } else {
                toast::error(
                    t(if result.reason == Some("unformatted") {
                        unformatted_key
                    } else {
                        "cloud_restore_failed"
                    }),
                    cx,
                );
            }
            notify(cx);
        },
    );
}

fn close_restore() {
    with(|s| {
        if let Some(r) = s.modals.restore.as_mut() {
            r.anim.close();
        }
    });
}

pub(super) fn open_rename(origin: Origin, save: CloudSave, cx: &mut App) {
    let text = save.name().to_string();
    with(|s| {
        s.modals.rename = Some(Rename {
            anim: ModalAnim::opening(),
            origin,
            save,
            busy: false,
        })
    });
    if let Some(e) = entity(cx) {
        let field = e.read(cx).rename_field.clone();
        field.update(cx, |f, cx| f.emplace(&text, cx));
    }
    notify(cx);
}

fn close_rename() {
    with(|s| {
        if let Some(r) = s.modals.rename.as_mut() {
            r.anim.close();
        }
    });
}

/// Save the trimmed label; the modal stays open when it fails.
fn save_rename(label: String, cx: &mut App) {
    let Some((origin, id)) = with(|s| {
        let r = s.modals.rename.as_mut()?;
        r.busy = true;
        Some((r.origin, r.save.id.clone()))
    }) else {
        return;
    };
    notify(cx);
    let h = super::handles();
    ui_thread::spawn(
        "emulation-save-rename",
        move || cloud::update_label(&h.api, &h.db, &id, &label),
        move |result, cx| {
            with(|s| {
                if let Some(r) = s.modals.rename.as_mut() {
                    r.busy = false;
                }
            });
            match result {
                Ok(_) => {
                    super::reload(origin, cx);
                    close_rename();
                }
                Err(e) => log::error!("Failed to rename emulation save: {e}"),
            }
            notify(cx);
        },
    );
}

pub(super) fn open_scan(console: Console, manual: Option<Vec<PathBuf>>, cx: &mut App) {
    let cancel = Arc::new(AtomicBool::new(false));
    let run = with(|s| {
        if let Some(old) = s.modals.scan.as_ref() {
            old.cancel.store(true, Ordering::Relaxed);
        }
        s.modals.runs += 1;
        let run = s.modals.runs;
        s.modals.scan = Some(Scan {
            anim: ModalAnim::opening(),
            phase: Phase::Scanning,
            processed: 0,
            total: 0,
            current: None,
            matched: 0,
            summary: None,
            error: None,
            cancel: cancel.clone(),
            run,
            shown: Tween::new(0.0, 150.0, theme::ease),
            started: Instant::now(),
        });
        run
    });
    notify(cx);
    run_scan(console, manual, cancel, move |p, cx| {
        scan_progress(run, p);
        notify(cx);
    });
}

/// The memory card scan on a worker thread (auto-detect, or the
/// picked files), each progress event handed to `on_progress` on the UI
/// thread; a panic ends it with `Progress::Error`. Shared by this modal and
/// Big Picture's memory card scan modal.
pub fn run_scan(
    console: Console,
    manual: Option<Vec<PathBuf>>,
    cancel: Arc<AtomicBool>,
    on_progress: impl Fn(Progress, &mut App) + Send + Sync + 'static,
) {
    let input = ScanInput {
        auto_detect: manual.is_none(),
        manual_paths: manual.unwrap_or_default(),
    };
    let language = app::i18n().language().to_string();
    let (api, db) = (app::api(), app::db());
    let on_progress = Arc::new(on_progress);
    let _ = std::thread::Builder::new()
        .name("memcard-scan".into())
        .spawn(move || {
            let lookup = scan::api_lookup(&api, &language, &cancel);
            let emit = |p: Progress| {
                let on_progress = on_progress.clone();
                ui_thread::invoke(move |cx| on_progress(p, cx))
            };
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                scan::run(&db, console, &input, &cancel, &lookup, &mut |p| emit(p))
            }));
            if let Err(panic) = outcome {
                let message = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "The memory card scan failed".into());
                log::error!("Memory card scan failed: {message}");
                emit(Progress::Error(message));
            }
        });
}

fn scan_progress(run: u64, progress: Progress) {
    with(|s| {
        let Some(scan) = s.modals.scan.as_mut().filter(|s| s.run == run) else {
            return;
        };
        match progress {
            Progress::Scan {
                processed,
                total,
                current_card,
            } => {
                scan.phase = Phase::Scanning;
                scan.processed = processed;
                scan.total = total;
                scan.current = current_card;
            }
            Progress::Match {
                processed,
                total,
                current_save,
                matched,
                ..
            } => {
                scan.phase = Phase::Matching;
                scan.processed = processed;
                scan.total = total;
                scan.current = Some(current_save);
                scan.matched = matched;
            }
            Progress::Done {
                save_count,
                matched,
                ..
            } => {
                scan.phase = Phase::Done;
                scan.matched = matched;
                scan.summary = Some((save_count, matched));
            }
            Progress::Cancelled { .. } => {}
            Progress::Error(message) => {
                scan.phase = Phase::Error;
                scan.error = Some(message);
            }
        }
    });
}

/// The X, Cancel, or Continue after an error: the scan stops.
fn close_scan() {
    with(|s| {
        if let Some(scan) = s.modals.scan.as_mut() {
            scan.cancel.store(true, Ordering::Relaxed);
            scan.anim.close();
        }
    });
}

/// Continue: close the scan and report its result.
fn continue_scan(cx: &mut App) {
    let summary = with(|s| s.modals.scan.as_ref().and_then(|s| s.summary));
    if let Some((saves, matched)) = summary {
        close_scan();
        super::scan_complete(saves, matched, cx);
    }
}

fn escape() {
    let top = with(|s| {
        if s.modals.rename.as_ref().is_some_and(|r| !r.anim.closing) {
            Some(1)
        } else if s.modals.restore.as_ref().is_some_and(|r| !r.anim.closing) {
            Some(0)
        } else if s.modals.scan.as_ref().is_some_and(|r| !r.anim.closing) {
            Some(2)
        } else {
            None
        }
    });
    match top {
        Some(1) => close_rename(),
        Some(0) => close_restore(),
        Some(2) => close_scan(),
        _ => {}
    }
}

/// The monospace font.
fn mono() -> &'static str {
    theme::monospace()
}

fn copy_keys(platform: &str) -> (&'static str, &'static str, &'static str) {
    match platform {
        "ps1" | "ps2" => (
            "cloud_restore_title",
            "cloud_restore_description",
            "cloud_restore_confirm",
        ),
        "wii" => (
            "cloud_restore_wii_title",
            "cloud_restore_wii_description",
            "cloud_restore_wii_confirm",
        ),
        _ => (
            "cloud_restore_emulator_title",
            "cloud_restore_emulator_description",
            "cloud_restore_emulator_confirm",
        ),
    }
}

fn restore_body(r: &Restore) -> AnyElement {
    let memory_card = matches!(r.platform.as_str(), "ps1" | "ps2");
    let unformatted_key = if r.platform == "ps2" {
        "cloud_restore_unformatted_ps2"
    } else {
        "cloud_restore_unformatted"
    };
    let (_, _, confirm) = copy_keys(&r.platform);
    let targets = r.targets.iter().map(|target| {
        let selected = r.selected.as_deref() == Some(target.card_file_path.as_str());
        let path = target.card_file_path.clone();
        div()
            .id(SharedString::from(format!("emu-restore-target-{path}")))
            .w_full()
            .flex()
            .flex_col()
            .gap(px(2.))
            .bg(hex(theme::DARK_BACKGROUND))
            .border_1()
            .border_color(if selected {
                hex(theme::MUTED)
            } else {
                theme::border()
            })
            .rounded(px(8.))
            .p(px(12.))
            .cursor_pointer()
            .on_click(move |_, _, cx| select_target(path.clone(), cx))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(theme::MUTED))
                    .child(target.card_label.clone()),
            )
            .child(
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .child(target.card_file_path.clone()),
            )
    });
    let disabled = r.busy
        || r.selected.is_none()
        || r.format.is_none()
        || r.format == Some(FormatState::Unformatted);
    div()
        .min_w(px(420.))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .id("emu-restore-targets")
                .max_h(px(280.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(targets)
                .when(r.targets.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(px(theme::HINT_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(t(if memory_card {
                                "cloud_restore_no_cards"
                            } else {
                                "cloud_restore_no_destination"
                            })),
                    )
                }),
        )
        .when(r.format == Some(FormatState::Unformatted), |d| {
            d.child(
                div()
                    .text_size(px(theme::HINT_SIZE))
                    .line_height(px(theme::HINT_SIZE * 1.4))
                    .text_color(hex(theme::WARNING))
                    .child(t(unformatted_key)),
            )
        })
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .when(memory_card, |d| {
                    d.child(
                        button("emu-restore-pick", ButtonTheme::Outline)
                            .label(t("cloud_restore_pick_file"))
                            .disabled(r.busy)
                            .on_click(|_, _, cx| pick_restore_file(cx)),
                    )
                })
                .child(
                    button("emu-restore-confirm", ButtonTheme::Primary)
                        .label(t(if r.busy { "cloud_restoring" } else { confirm }))
                        .disabled(disabled)
                        .on_click(|_, _, cx| restore(cx)),
                ),
        )
        .into_any_element()
}

fn scan_body(scan: &mut Scan, now: Instant, window: &mut Window) -> AnyElement {
    let done = scan.phase == Phase::Done;
    let error = scan.phase == Phase::Error;
    let percent = if scan.total > 0 {
        ((scan.processed as f32 / scan.total as f32) * 100.0)
            .round()
            .min(100.0)
    } else {
        0.0
    };
    let indeterminate = !done && !error && (scan.total == 0 || scan.processed >= scan.total);
    let phase_label = t(match scan.phase {
        Phase::Error => "memcard_scan_failed",
        Phase::Done => "memcard_scan_complete",
        Phase::Scanning => "memcard_scanning",
        Phase::Matching => "memcard_matching",
    });
    scan.shown.set(percent / 100.0, now);
    let shown = scan.shown.value(now);
    let bar_fill = if indeterminate {
        // setup-progress-indeterminate: 35% wide, -110% to 330% of its
        // width, 1.1s ease-in-out
        let p = (scan.started.elapsed().as_secs_f32() / 1.1).fract();
        let eased = if p < 0.5 {
            2.0 * p * p
        } else {
            1.0 - (-2.0 * p + 2.0).powi(2) / 2.0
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
    let stat = |glyph: &'static str, label: String, value: String| {
        div()
            .flex_1()
            .bg(hex(theme::DARK_BACKGROUND))
            .border_1()
            .border_color(white(0.06))
            .rounded(px(8.))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                svg()
                    .path(icon(glyph))
                    .size(px(16.))
                    .flex_none()
                    .text_color(hex(theme::SUBTLE)),
            )
            .child(
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(hex(theme::SUBTLE))
                    .child(label),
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
    let progress = if error {
        div()
            .line_height(px(22.))
            .text_color(hex(theme::SUBTLE))
            .child(scan.error.clone().unwrap_or_default())
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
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
                            .when(!done, |d| {
                                d.child(super::spinner(
                                    "sync-14",
                                    14.,
                                    hex(0xc0c1c7),
                                    1000.,
                                    window,
                                ))
                            })
                            .child(phase_label),
                    )
                    .child(tw(
                        "setup_scan_count",
                        &[
                            ("processed", (scan.processed as i64).into()),
                            ("total", (scan.total.max(scan.processed) as i64).into()),
                        ],
                    )),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(6.))
                    .rounded(px(999.))
                    .bg(hex(0x323237))
                    .overflow_hidden()
                    .child(bar_fill.rounded(px(999.)).bg(hex(theme::MUTED))),
            )
            .children(
                (!done)
                    .then(|| scan.current.clone())
                    .flatten()
                    .map(|label| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(theme::HINT_SIZE))
                            .font_family(mono())
                            .child(
                                svg()
                                    .path(icon("file-directory-14"))
                                    .size(px(14.))
                                    .flex_none()
                                    .text_color(hex(theme::SUBTLE)),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_color(hex(theme::MUTED))
                                    .child(label),
                            )
                    }),
            )
            .child(
                div()
                    .flex()
                    .gap(px(12.))
                    .child(stat(
                        "gamepad-2",
                        t("memcard_stat_matched"),
                        scan.matched.to_string(),
                    ))
                    .child(stat(
                        "database-16",
                        t("memcard_stat_saves"),
                        scan.summary
                            .map(|(saves, _)| saves)
                            .unwrap_or(scan.processed)
                            .to_string(),
                    )),
            )
            .into_any_element()
    };
    let running = !done && !error;
    div()
        .w(px(560.))
        .min_h(px(480.))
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
                        .font_weight(FontWeight::SEMIBOLD)
                        .letter_spacing(px(-0.21))
                        .text_color(hex(theme::MUTED))
                        .child(t("memcard_scan_title")),
                )
                .child(
                    div()
                        .line_height(px(22.))
                        .text_color(hex(theme::SUBTLE))
                        .child(t("memcard_scan_intro")),
                )
                .child(progress),
        )
        // setup-modal__footer: the right side's buttons
        .child(
            div()
                .mt(px(24.))
                .pt(px(16.))
                .pb(px(4.))
                .border_t_1()
                .border_color(white(0.06))
                .flex()
                .justify_end()
                .gap(px(8.))
                .when(running, |d| {
                    d.child(
                        button("memcard-scan-cancel", ButtonTheme::Outline)
                            .label(t("setup_cancel_scan"))
                            .on_click(|_, _, _| close_scan()),
                    )
                })
                .child(
                    button("memcard-scan-continue", ButtonTheme::Primary)
                        .label(t("setup_continue"))
                        .disabled(running)
                        .on_click(move |_, _, cx| {
                            if error {
                                close_scan();
                            } else {
                                continue_scan(cx);
                            }
                        }),
                ),
        )
        .into_any_element()
}

impl Render for Layers {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let any = with(|s| {
            let m = &mut s.modals;
            if m.restore.as_ref().is_some_and(|r| r.anim.done(now)) {
                m.restore = None;
            }
            if m.rename.as_ref().is_some_and(|r| r.anim.done(now)) {
                m.rename = None;
            }
            if m.scan.as_ref().is_some_and(|r| r.anim.done(now)) {
                m.scan = None;
            }
            if m.restore.as_ref().is_some_and(|r| r.anim.running(now))
                || m.rename.as_ref().is_some_and(|r| r.anim.running(now))
                || m.scan.is_some()
            {
                window.request_animation_frame();
            }
            m.restore.is_some() || m.rename.is_some() || m.scan.is_some()
        });
        if !any {
            return div().into_any_element();
        }
        let field_focus = self.rename_field.read(cx).focus_handle(cx);
        if !self.focus.contains_focused(window, cx) && !field_focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        let mut stack = div().absolute().inset_0();
        if let Some(scan) = with(|s| {
            s.modals
                .scan
                .as_mut()
                .map(|scan| (scan.anim.clone(), scan_body(scan, now, window)))
        }) {
            let (anim, body) = scan;
            stack = stack.child(modal_frame_pinned(
                "memcard-scan-modal",
                ModalSpec {
                    title: t("memcard_scan_title").into(),
                    description: None,
                    large: false,
                    no_padding: false,
                    count: None,
                },
                &anim,
                now,
                body,
                |_, _| close_scan(),
            ));
        }
        if let Some((anim, platform, body)) = with(|s| {
            s.modals
                .restore
                .as_ref()
                .map(|r| (r.anim.clone(), r.platform.clone(), restore_body(r)))
        }) {
            let (title, description, _) = copy_keys(&platform);
            let spec = ModalSpec {
                title: t(title).into(),
                description: Some(t(description).into()),
                large: false,
                no_padding: false,
                count: None,
            };
            stack = stack.child(if platform == "wii" {
                // Wii's description is a guide link to the guide
                let guide = crate::components::guide_link::guide_link_inline(
                    "restore-wii-saves",
                    t(description).into(),
                    "wii-saves",
                    theme::BODY_SIZE,
                    hex(theme::BODY),
                    Some(t("wii_saves_guide").into()),
                    window,
                );
                crate::components::modal::modal_frame_described(
                    "emulation-restore-modal",
                    spec,
                    guide,
                    &anim,
                    now,
                    body,
                    |_, _| close_restore(),
                )
            } else {
                modal_frame("emulation-restore-modal", spec, &anim, now, body, |_, _| {
                    close_restore()
                })
            });
        }
        if let Some((anim, busy)) =
            with(|s| s.modals.rename.as_ref().map(|r| (r.anim.clone(), r.busy)))
        {
            let value = self.rename_field.read(cx).as_str().trim().to_string();
            let body = div()
                .min_w(px(360.))
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_color(hex(theme::BODY))
                                .child(t("cloud_rename_label")),
                        )
                        .child(text_field(
                            "emulation-rename-field",
                            &self.rename_field,
                            "",
                            FieldTheme::Primary,
                        )),
                )
                .child(
                    button("emulation-rename-save", ButtonTheme::Primary)
                        .label(t("cloud_rename_confirm"))
                        .disabled(busy || value.is_empty())
                        .on_click(move |_, _, cx| save_rename(value.clone(), cx)),
                )
                .into_any_element();
            stack = stack.child(modal_frame(
                "emulation-rename-modal",
                ModalSpec {
                    title: t("cloud_rename_title").into(),
                    description: Some(t("cloud_rename_description").into()),
                    large: false,
                    no_padding: false,
                    count: None,
                },
                &anim,
                now,
                body,
                |_, _| close_rename(),
            ));
        }
        div()
            .absolute()
            .inset_0()
            .key_context("EmulationSaveModals")
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &CloseEmulationSaveModal, _, cx| {
                escape();
                cx.notify();
            }))
            .child(stack)
            .into_any_element()
    }
}
